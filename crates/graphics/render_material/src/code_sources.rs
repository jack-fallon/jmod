use std::sync::Arc;

use crate::RuntimeImageId;

#[derive(Clone, Debug, Default)]
pub struct RuntimeCodeSources {
    constants: Vec<CodeConstantSlot>,

    textures: Vec<Option<u8>>,

    texture_images: Vec<Option<RuntimeImageId>>,

    overlay_mode: bool,
    written_const: Vec<u16>,
    written_tex: Vec<u32>,
    /// Every code-constant write this source has taken. See [`const_writes`].
    ///
    /// [`const_writes`]: RuntimeCodeSources::const_writes
    const_writes: u64,
    /// See [`Self::expose_light`].
    light_exposure: Option<f32>,
}

/// Light constants with a BO2 map's exposure already in them, for the
/// materials of other games drawn on it. BO2's maps keep their light in raw
/// HDR units (a sun of 30 is normal) and only BO2's own shaders bring it down.
pub const CODE_EXPOSED_LIGHT_DIFFUSE: u16 = 0x320;
pub const CODE_EXPOSED_LIGHT_SPECULAR: u16 = 0x321;
pub const CODE_EXPOSED_LIGHT_PROBE_AMBIENT: u16 = 0x322;
/// What a colour read from a BO2 map's light tile is multiplied by (`x`), and
/// the exposure of its reflections (`y`).
pub const CODE_EXPOSED_TILE_SCALE: u16 = 0x323;

/// BO2's light tiles hold the root of the light in 32nds; other games'
/// shaders read the square as quarters.
const T6_TILE_RANGE: f32 = 8.0;

/// The exposed form of a code constant that carries light.
pub fn exposed_light_constant(index: u16) -> Option<u16> {
    match index {
        lighting_iw4::CONST_SRC_CODE_LIGHT_DIFFUSE => Some(CODE_EXPOSED_LIGHT_DIFFUSE),
        lighting_iw4::CONST_SRC_CODE_LIGHT_SPECULAR => Some(CODE_EXPOSED_LIGHT_SPECULAR),
        i if i == u16::from(lighting_iw4::CONST_SRC_CODE_LIGHT_PROBE_AMBIENT) => {
            Some(CODE_EXPOSED_LIGHT_PROBE_AMBIENT)
        }
        _ => None,
    }
}

#[derive(Clone, Debug, Default)]
struct CodeConstantSlot {
    rows: Option<Arc<[[u32; 4]]>>,
    live: bool,
}

impl CodeConstantSlot {
    fn live_rows(&self) -> Option<&Arc<[[u32; 4]]>> {
        self.live.then_some(self.rows.as_ref()).flatten()
    }
}

impl PartialEq for RuntimeCodeSources {
    fn eq(&self, other: &Self) -> bool {
        fn live(bank: &RuntimeCodeSources) -> Vec<Option<&Arc<[[u32; 4]]>>> {
            bank.constants
                .iter()
                .map(CodeConstantSlot::live_rows)
                .collect()
        }
        live(self) == live(other)
            && self.textures == other.textures
            && self.texture_images == other.texture_images
    }
}

impl Eq for RuntimeCodeSources {}

pub trait CodeSourceLookup {
    fn constant_arc(&self, index: u16) -> Option<Arc<[[u32; 4]]>>;
    fn texture(&self, index: u32) -> Option<u8>;
    fn texture_image(&self, index: u32) -> Option<RuntimeImageId>;
}

pub struct LayeredCodeSources<'a> {
    pub base: &'a RuntimeCodeSources,
    pub overlay: &'a RuntimeCodeSources,
}

impl CodeSourceLookup for RuntimeCodeSources {
    fn constant_arc(&self, index: u16) -> Option<Arc<[[u32; 4]]>> {
        RuntimeCodeSources::constant_arc(self, index)
    }

    fn texture(&self, index: u32) -> Option<u8> {
        RuntimeCodeSources::texture(self, index)
    }

    fn texture_image(&self, index: u32) -> Option<RuntimeImageId> {
        RuntimeCodeSources::texture_image(self, index)
    }
}

impl CodeSourceLookup for LayeredCodeSources<'_> {
    fn constant_arc(&self, index: u16) -> Option<Arc<[[u32; 4]]>> {
        self.overlay
            .constant_arc(index)
            .or_else(|| self.base.constant_arc(index))
    }

    fn texture(&self, index: u32) -> Option<u8> {
        self.overlay
            .texture(index)
            .or_else(|| self.base.texture(index))
    }

    fn texture_image(&self, index: u32) -> Option<RuntimeImageId> {
        if self.overlay.texture(index).is_some() {
            self.overlay.texture_image(index)
        } else {
            self.base.texture_image(index)
        }
    }
}

impl RuntimeCodeSources {
    pub fn begin_overlay(&mut self) {
        self.clear_overlay_slots();
        self.overlay_mode = true;
    }

    pub fn reset_overlay(&mut self) {
        self.clear_overlay_slots();
        self.overlay_mode = false;
    }

    fn clear_overlay_slots(&mut self) {
        for index in self.written_const.drain(..) {
            if let Some(slot) = self.constants.get_mut(usize::from(index)) {
                slot.live = false;
            }
        }
        for index in self.written_tex.drain(..) {
            let index = index as usize;
            if let Some(slot) = self.textures.get_mut(index) {
                *slot = None;
            }
            if let Some(slot) = self.texture_images.get_mut(index) {
                *slot = None;
            }
        }
    }

    fn note_const_write(&mut self, index: u16) {
        if !self.overlay_mode {
            return;
        }
        let occupied = self
            .constants
            .get(usize::from(index))
            .is_some_and(|slot| slot.live);
        if !occupied {
            self.written_const.push(index);
        }
    }

    fn note_tex_write(&mut self, index: u32) {
        if !self.overlay_mode {
            return;
        }
        let occupied = usize::try_from(index)
            .ok()
            .and_then(|i| self.textures.get(i))
            .copied()
            .flatten()
            .is_some();
        if !occupied {
            self.written_tex.push(index);
        }
    }

    pub fn set_constant(&mut self, index: u16, rows: Vec<[u32; 4]>) {
        self.set_constant_rows(index, &rows);
    }

    /// Code-constant writes since this source was created.
    ///
    /// Monotonic and never reset, so a caller measures a stretch of work by
    /// the difference across it. It counts writes, not live slots: writing the
    /// same constant twice is two, which is the number a caller trying to stop
    /// computing values nobody reads is asking about.
    pub fn const_writes(&self) -> u64 {
        self.const_writes
    }

    /// Keeps an exposed copy ([`exposed_light_constant`]) of every light
    /// written from here on; `None` off BO2's maps.
    pub fn expose_light(&mut self, exposure: Option<f32>) {
        self.light_exposure = exposure;
        if let Some(exposure) = exposure {
            let scale = (T6_TILE_RANGE * exposure).sqrt();
            self.set_constant_rows(CODE_EXPOSED_TILE_SCALE, &[[scale.to_bits(), exposure.to_bits(), 0, 0]]);
        }
    }

    pub fn light_exposure(&self) -> Option<f32> {
        self.light_exposure
    }

    pub fn set_constant_rows(&mut self, index: u16, rows: &[[u32; 4]]) {
        if let Some(exposure) = self.light_exposure
            && let Some(exposed) = exposed_light_constant(index)
            && let [[r, g, b, a]] = *rows
        {
            let scale = if exposed == CODE_EXPOSED_LIGHT_PROBE_AMBIENT {
                exposure * T6_TILE_RANGE
            } else {
                exposure
            };
            let lit = |c: u32| (f32::from_bits(c) * scale).to_bits();
            self.set_constant_rows(exposed, &[[lit(r), lit(g), lit(b), a]]);
        }
        self.const_writes += 1;
        self.note_const_write(index);
        let index = usize::from(index);
        if self.constants.len() <= index {
            self.constants
                .resize_with(index + 1, CodeConstantSlot::default);
        }
        let slot = &mut self.constants[index];
        slot.live = true;
        if let Some(existing) = slot.rows.as_mut()
            && existing.len() == rows.len()
            && let Some(unique) = Arc::get_mut(existing)
        {
            unique.copy_from_slice(rows);
            return;
        }
        slot.rows = Some(Arc::from(rows));
    }

    pub fn set_texture(&mut self, index: u32, sampler_state: u8) -> Result<(), CodeSourceError> {
        self.note_tex_write(index);
        let index = usize::try_from(index).map_err(|_| CodeSourceError::TextureIndexOverflow)?;
        if self.textures.len() <= index {
            self.textures.resize(index + 1, None);
        }
        self.textures[index] = Some(sampler_state);
        if self.texture_images.len() <= index {
            self.texture_images.resize(index + 1, None);
        }
        self.texture_images[index] = None;
        Ok(())
    }

    pub fn set_texture_with_image(
        &mut self,
        index: u32,
        sampler_state: u8,
        image: RuntimeImageId,
    ) -> Result<(), CodeSourceError> {
        self.set_texture(index, sampler_state)?;
        let slot = usize::try_from(index).map_err(|_| CodeSourceError::TextureIndexOverflow)?;
        if self.texture_images.len() <= slot {
            self.texture_images.resize(slot + 1, None);
        }
        self.texture_images[slot] = Some(image);
        Ok(())
    }

    fn constant_rows(&self, index: u16) -> Option<&[[u32; 4]]> {
        self.constants
            .get(usize::from(index))
            .and_then(CodeConstantSlot::live_rows)
            .map(|rows| &rows[..])
    }

    pub fn constant_arc(&self, index: u16) -> Option<Arc<[[u32; 4]]>> {
        self.constants
            .get(usize::from(index))
            .and_then(CodeConstantSlot::live_rows)
            .cloned()
    }

    pub fn has_constant(&self, index: u16) -> bool {
        self.constant_rows(index).is_some()
    }

    pub fn texture(&self, index: u32) -> Option<u8> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.textures.get(index))
            .copied()
            .flatten()
    }

    pub fn texture_image(&self, index: u32) -> Option<RuntimeImageId> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.texture_images.get(index))
            .copied()
            .flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeSourceError {
    TextureIndexOverflow,
}

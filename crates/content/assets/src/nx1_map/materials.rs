use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use asset_material::{
    AssetRef, AuthoredImage, AuthoredMaterial, TS_2D, TS_COLOR_MAP, TS_NORMAL_MAP, TS_SPECULAR_MAP,
    ZoneOwner,
};
use asset_transport::Nx1StreamSource;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::{asset::RenderAssetUsages, image::ImageSampler, prelude::Image};
use fastfile_nx1::{
    GfxWorldGeometry, ImageGeometry, MaterialGeometry, MaterialSink, Ptr, StreamResult,
    XModelGeometry, ZoneStream,
};

use crate::MatchMaterials;

/// Some NX1 d-pad icons are a white mask whose alpha carries the picture,
/// drawn additively so the shading glows. Drawn like MW2's shaded d-pad art,
/// that alpha becomes the grey shading of a solid icon.
fn mask_to_shaded(rgba: &mut [u8]) {
    let white = rgba
        .chunks(4)
        .filter(|p| p[3] > 16)
        .all(|p| p[0] > 200 && p[1] > 200 && p[2] > 200);
    if !white {
        return;
    }
    for p in rgba.chunks_mut(4) {
        let a = p[3];
        p[..3].fill(96 + (u16::from(a) * 159 / 255) as u8);
        p[3] = a.saturating_mul(3);
    }
}

pub(super) struct CapturedImage {
    pub name: String,
    pub geometry: ImageGeometry,
    pub fetch: [u32; 6],
    pub embedded: Option<Vec<u8>>,
    pub external_ordinal: Option<usize>,
}

struct CapturedMaterial {
    name: String,
    color_image: Option<usize>,
    hud_image: Option<usize>,
    colour_state: Result<u32, String>,
    camera_state: Option<[u32; 3]>,
    shadow_state: Option<u32>,
    technique: String,
    constants: Vec<asset_material::MaterialConstant>,
    sort_key: u8,
    camera_region: u8,
    unlit_state: Option<[u32; 3]>,
}

fn capture_shadow_state(stream: &ZoneStream<'_>, g: MaterialGeometry) -> StreamResult<Option<u32>> {
    // NX1 camera-region NONE is 6 (IW4 uses 4). Only an authored shadow
    // technique is sufficient evidence; zero-state external stubs stay gaps.
    if g.values.camera_region != 6 {
        return Ok(None);
    }
    let Some(base) = g.state_bits else {
        return Ok(None);
    };
    let mut agreed = None;
    for slot in [2, 3] {
        let entry = usize::from(g.values.state_bits_entry[slot]);
        if entry == 255 {
            continue;
        }
        if entry >= g.state_bits_count {
            return Ok(None);
        }
        let fields = stream.u32_at(base.at(entry * 12), 0)? & 0xffff;
        if fields & 0xc000 == 0
            || (fields & 0x0800 == 0 && fields & 0x3000 == 0)
            || agreed.is_some_and(|prior| prior != fields)
        {
            return Ok(None);
        }
        agreed = Some(fields);
    }
    Ok(agreed)
}

fn primary_shadow_state(material: &AuthoredMaterial) -> Option<u32> {
    let entries = material.state_bits_entry.as_ref()?;
    [2, 3].into_iter().find_map(|slot| {
        material
            .state_bits
            .get(usize::from(entries[slot]))
            .map(|words| words[0])
    })
}

fn apply_shadow_state(material: &mut AuthoredMaterial, fields: u32) {
    if let Some(entries) = material.state_bits_entry {
        for slot in [2, 3, 4, 44] {
            if let Some(words) = material.state_bits.get_mut(usize::from(entries[slot])) {
                words[0] = (words[0] & !0xf800) | (fields & 0xf800);
            }
        }
    }
}

fn capture_colour_state(
    stream: &ZoneStream<'_>,
    g: MaterialGeometry,
) -> StreamResult<Result<u32, String>> {
    if g.values.camera_region == 6 || g.state_bits_count == 0 {
        return Ok(Err("no camera colour state".into()));
    }
    let Some(base) = g.state_bits else {
        return Ok(Err("camera state table missing".into()));
    };
    let mut words = Vec::with_capacity(g.state_bits_count);
    for index in 0..g.state_bits_count {
        words.push(stream.u32_at(base.at(index * 12), 0)?);
    }
    let mut agreed = None;
    for &entry in &g.values.state_bits_entry[4..31] {
        if entry == 255 {
            continue;
        }
        let Some(&word) = words.get(usize::from(entry)) else {
            return Ok(Err("camera state entry out of range".into()));
        };
        if word & 0x0800_0000 == 0 {
            continue;
        }
        let fields = word & 0xf800;
        if fields & 0xc000 == 0 || (fields & 0x0800 == 0 && fields & 0x3000 == 0) {
            return Ok(Err("unsupported camera alpha/cull fields".into()));
        }
        if agreed.is_some_and(|prior| prior != fields) {
            return Ok(Err("camera alpha/cull states disagree".into()));
        }
        agreed = Some(fields);
    }
    let word = [9, 5, 4].into_iter().find_map(|slot| {
        words
            .get(usize::from(g.values.state_bits_entry[slot]))
            .copied()
            .filter(|word| word & 0x0800_0000 != 0)
    });
    Ok(match word {
        Some(word) if agreed == Some(word & 0xf800) => Ok(word & 0xffff),
        _ => Err("no supported primary camera state".into()),
    })
}

fn primary_colour_state(material: &AuthoredMaterial) -> Option<u32> {
    let entries = material.state_bits_entry.as_ref()?;
    [9, 5, 4].into_iter().find_map(|slot| {
        material
            .state_bits
            .get(usize::from(entries[slot]))
            .map(|words| words[0])
            .filter(|word| word & 0x0800_0000 != 0)
    })
}

fn capture_camera_state(
    stream: &ZoneStream<'_>,
    g: MaterialGeometry,
) -> StreamResult<Option<[u32; 3]>> {
    if g.values.camera_region == 6 {
        return Ok(None);
    }
    let Some(base) = g.state_bits else {
        return Ok(None);
    };
    for slot in [9, 5, 4] {
        let entry = usize::from(g.values.state_bits_entry[slot]);
        if entry < g.state_bits_count {
            let row = base.at(entry * 12);
            return Ok(Some(fastfile_nx1::read_material_state_bits(stream, row)?));
        }
    }
    Ok(None)
}

fn apply_weapon_camera_state(material: &mut AuthoredMaterial, state: [u32; 3]) {
    material.stencil_ref_mask = Some([
        state[2] as u8,
        (state[2] >> 8) as u8,
        (state[2] >> 16) as u8,
    ]);
    if let Some(entries) = material.state_bits_entry {
        for &entry in &entries[4..40] {
            if let Some(words) = material.state_bits.get_mut(usize::from(entry)) {
                words[0] = state[0];
                words[1] = state[1];
            }
        }
    }
}

/// Blended NX1 prop materials are unlit effects (light cards, stains, screen
/// glows); a donor unlit prop material with the same blend can carry them.
fn unlit_blend_template(
    materials: &MatchMaterials,
    base: &AuthoredMaterial,
    fields: u32,
) -> Option<(usize, AuthoredMaterial)> {
    materials
        .population
        .materials
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            candidate.namespace == base.namespace
                && candidate
                    .route
                    .is_some_and(|route| route.pass == asset_iw4::MaterialPass::Unlit)
                && materials.population.takes_model_lighting(candidate) == Some(false)
                // Particle cloud shaders read per-particle code constants a
                // surface never has; on Skyscraper's cloud layer every draw was
                // refused and drawn as a checker.
                && !candidate.technique_set.as_str().contains("cloud")
                && candidate
                    .textures
                    .iter()
                    .any(|t| t.semantic == TS_COLOR_MAP && t.image.is_some())
                && primary_colour_state(candidate)
                    .is_some_and(|word| word & 0x0fff == fields & 0x0fff)
        })
        .min_by_key(|(index, candidate)| {
            (candidate.textures.len(), candidate.constants.len(), *index)
        })
        .map(|(index, candidate)| (index, candidate.clone()))
}

fn apply_colour_state(material: &mut AuthoredMaterial, fields: u32) {
    if let Some(entries) = material.state_bits_entry {
        for &entry in &entries[4..40] {
            if let Some(words) = material.state_bits.get_mut(usize::from(entry)) {
                if words[0] & 0x0800_0000 != 0 {
                    words[0] = (words[0] & !0xf800) | (fields & 0xf800);
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct MapCapture {
    pub effects: super::effects::Effects,
    pub capture_effects: bool,
    strings: Option<fastfile_nx1::ScriptStrings>,
    pub characters: Vec<asset_model::Nx1FpvCapture>,
    pub character_gaps: Vec<String>,
    surfaces: HashMap<Ptr, Ptr>,
    materials: Vec<CapturedMaterial>,
    slots: HashMap<Ptr, usize>,
    images: Vec<CapturedImage>,
    image_slots: HashMap<Ptr, usize>,
    external_count: usize,
    embedded_bytes: usize,
    pending_color: Option<usize>,
    pending_hud: Option<usize>,
    techniques: HashMap<Ptr, String>,
    models: Vec<XModelGeometry>,
    model_slots: HashMap<Ptr, usize>,
}

impl MapCapture {
    pub(super) fn weapon_hud(
        &self,
        names: &HashSet<String>,
        source: &impl Nx1StreamSource,
    ) -> Result<asset_game::MenuCatalog, String> {
        let mut catalog = asset_game::MenuCatalog::default();
        let mut bytes = 0usize;
        for material in &self.materials {
            if !names.contains(material.name.trim_start_matches(',')) {
                continue;
            }
            let key = format!("nx1/{}", material.name.trim_start_matches(',')).to_ascii_lowercase();
            if catalog.zone_images.contains_key(&key) {
                continue;
            }
            let Some(image) = material.hud_image.or(material.color_image) else {
                continue;
            };
            let pixels = super::textures::decode_weapon(
                source,
                &self.images[image],
                16 * 1024 * 1024 - bytes,
            )
            .map_err(|e| format!("NX1 weapon HUD {}: {e}", material.name))?;
            let mut pixels = pixels;
            if material.name.starts_with("dpad_") {
                mask_to_shaded(&mut pixels.rgba);
            }
            bytes += pixels.rgba.len();
            let image_key = format!("nx1/{}", self.images[image].name).to_ascii_lowercase();
            if let Some(state) = material.unlit_state {
                catalog.material_state_bits.insert(
                    key.clone(),
                    asset_iw4::ColorPassAgreement::Agreed([state[0], state[1]]),
                );
            }
            let record = asset_game::ZoneUiImage {
                material: key.clone(),
                image: image_key.clone(),
                width: u32::from(pixels.width),
                height: u32::from(pixels.height),
                rgba: Arc::new(pixels.rgba),
                source: "NX1 weapon",
            };
            catalog.zone_images.insert(image_key, record.clone());
            catalog.zone_images.insert(key.clone(), record);
        }
        Ok(catalog)
    }

    pub(super) fn material_name(&self, slot: Ptr) -> Option<&str> {
        self.slots
            .get(&slot)
            .map(|&index| self.materials[index].name.as_str())
    }

    /// Character surfaces: the source colour image on a native lit model
    /// shader, one material per source material name. Images take the map's
    /// compressed levels, which keeps every suit within budget.
    pub(super) fn install_character_materials(
        &self,
        materials: &mut MatchMaterials,
        names: &HashSet<String>,
        source: &impl Nx1StreamSource,
        mut shared: HashMap<String, super::textures::MapPixels>,
        stem: &str,
        origin: Option<&str>,
    ) -> Result<
        (
            HashMap<String, (usize, asset_core::MaterialKey)>,
            Vec<String>,
        ),
        String,
    > {
        // Image and material names carry the zone they come from, as each
        // zone numbers its images from zero; the map still owns them.
        let names_root = match origin {
            Some(zone) => format!("{stem}/{zone}"),
            None => stem.to_owned(),
        };
        let MatchMaterials {
            population,
            map_ids,
            ..
        } = materials;
        let population = Arc::make_mut(population);
        let template = population
            .materials
            .iter()
            .filter(|m| {
                m.namespace == asset_core::AssetNamespace::Iw4
                    && population.takes_model_lighting(m) == Some(true)
                    && primary_colour_state(m).is_some_and(|w| w & 0x700 == 0 && w & 0x800 != 0)
                    && m.route
                        .is_some_and(|r| r.pass == asset_iw4::MaterialPass::Lit)
                    && m.textures
                        .iter()
                        .filter(|t| t.semantic == TS_COLOR_MAP && t.image.is_some())
                        .count()
                        == 1
                    && m.textures.iter().all(|t| {
                        matches!(t.semantic, TS_COLOR_MAP | TS_NORMAL_MAP | TS_SPECULAR_MAP)
                    })
            })
            .min_by_key(|m| (m.textures.len(), m.constants.len(), m.name.as_str()))
            .cloned()
            .ok_or("NX1 characters: no native lit model shader template")?;
        let mut neutral = HashMap::new();
        for (semantic, name, rgba) in [
            (TS_NORMAL_MAP, "normal", [255, 130, 255, 130]),
            (TS_SPECULAR_MAP, "specular", [0, 0, 0, 255]),
        ] {
            let pixels = super::textures::Pixels {
                width: 1,
                height: 1,
                rgba: rgba.to_vec(),
            };
            neutral.insert(semantic, population.images.len());
            population.images.push(weapon_image(
                &template,
                format!("nx1/{names_root}/character_neutral_{name}"),
                semantic,
                pixels,
            ));
        }
        let mut out = HashMap::new();
        let mut gaps = Vec::new();
        let mut decoded = HashMap::new();
        let mut bytes = 0;
        for material in &self.materials {
            if !names.contains(&material.name) || out.contains_key(&material.name) {
                continue;
            }
            let image_global = if let Some(pixels) = shared.remove(&material.name) {
                let global = population.images.len();
                population.images.push(map_colour_image(
                    template.namespace,
                    format!(
                        "nx1/{names_root}/character_shared_{}",
                        material.name.trim_start_matches(',')
                    ),
                    pixels,
                ));
                global
            } else {
                let Some(image) = material.color_image else {
                    gaps.push(format!("{}: no colour image", material.name));
                    continue;
                };
                if let Some(&global) = decoded.get(&image) {
                    global
                } else {
                    match super::textures::decode_map(
                        source,
                        &self.images[image],
                        (64 * 1024 * 1024usize).saturating_sub(bytes),
                    ) {
                        Ok(pixels) => {
                            bytes += pixels.byte_len();
                            let global = population.images.len();
                            population.images.push(map_colour_image(
                                template.namespace,
                                format!("nx1/{names_root}/character_image_{image}"),
                                pixels,
                            ));
                            decoded.insert(image, global);
                            global
                        }
                        Err(error) => {
                            gaps.push(format!("{}: {error}", material.name));
                            continue;
                        }
                    }
                }
            };
            let mut imported = template.clone();
            imported.name = AssetRef::Real(format!(
                "nx1/{names_root}/character/{}",
                material.name.trim_start_matches(',')
            ));
            imported.zone = ZoneOwner::intern(stem);
            for binding in &mut imported.textures {
                if binding.semantic == TS_COLOR_MAP {
                    binding.image = Some(image_global);
                } else if let Some(&image) = neutral.get(&binding.semantic) {
                    binding.image = Some(image);
                }
            }
            let key = asset_core::MaterialKey {
                namespace: imported.namespace,
                name: imported.name.as_str().to_owned(),
            };
            let global = population.materials.len();
            population.materials.push(imported);
            map_ids.push(Some(global));
            out.insert(material.name.clone(), (global, key));
        }
        Ok((out, gaps))
    }

    pub(super) fn install_weapon_materials(
        &self,
        materials: &mut asset_material::MaterialCatalog,
        names: &HashSet<String>,
        source: &impl Nx1StreamSource,
    ) -> Result<HashMap<String, asset_core::WalkLocalMaterialIndex>, String> {
        let template = materials
            .materials
            .iter()
            .filter(|m| {
                m.namespace == asset_core::AssetNamespace::Iw4
                    && materials.takes_model_lighting(m) == Some(true)
                    && primary_colour_state(m).is_some_and(|w| w & 0x700 == 0 && w & 0x800 != 0)
                    && m.route
                        .is_some_and(|r| r.pass == asset_iw4::MaterialPass::Lit)
                    && m.textures
                        .iter()
                        .filter(|t| t.semantic == TS_COLOR_MAP && t.image.is_some())
                        .count()
                        == 1
                    && m.textures.iter().all(|t| {
                        matches!(t.semantic, TS_COLOR_MAP | TS_NORMAL_MAP | TS_SPECULAR_MAP)
                    })
            })
            .min_by_key(|m| (m.textures.len(), m.constants.len(), m.name.as_str()))
            .cloned()
            .ok_or("NX1 weapon: no native lit model shader template")?;
        let display_template = |technique: &str| {
            materials
                .materials
                .iter()
                .find(|m| {
                    m.namespace == asset_core::AssetNamespace::Iw4
                        && m.technique_set.as_str() == technique
                        && m.textures.len() == 1
                        && m.textures[0].semantic == TS_COLOR_MAP
                })
                .cloned()
                .ok_or_else(|| format!("NX1 weapon: missing native {technique} display shader"))
        };
        let display = display_template("mc_unlit_blend_lin")?;
        let animated_display = display_template("mc_unlit_blend_lin_ua")?;
        let additive_display = display_template("mc_unlit_add_lin")?;
        let mut neutral = HashMap::new();
        for (semantic, name, rgba) in [
            (TS_NORMAL_MAP, "normal", [255, 130, 255, 130]),
            (TS_SPECULAR_MAP, "specular", [0, 0, 0, 255]),
        ] {
            let pixels = super::textures::Pixels {
                width: 1,
                height: 1,
                rgba: rgba.to_vec(),
            };
            let image = weapon_image(
                &template,
                format!("nx1/weapon/neutral_{name}"),
                semantic,
                pixels,
            );
            neutral.insert(semantic, materials.link_image(image));
        }
        let mut bound = HashMap::new();
        let mut images = HashMap::new();
        let mut bytes = 0;
        for material in &self.materials {
            if !names.contains(&material.name) || bound.contains_key(&material.name) {
                continue;
            }
            let image = material.color_image.ok_or_else(|| {
                format!(
                    "NX1 weapon material {} has no source colour image",
                    material.name
                )
            })?;
            let image = if let Some(&image) = images.get(&image) {
                image
            } else {
                let pixels = super::textures::decode_weapon(
                    source,
                    &self.images[image],
                    192 * 1024 * 1024 - bytes,
                )
                .map_err(|e| format!("NX1 weapon material {}: {e}", material.name))?;
                bytes += pixels.rgba.len();
                let id = materials.link_image(weapon_image(
                    &template,
                    format!("nx1/weapon/image_{image}"),
                    TS_COLOR_MAP,
                    pixels,
                ));
                images.insert(image, id);
                id
            };
            // Native opaque model shaders do not implement NX1's premultiplied
            // glass output. Use the native straight-alpha display program for
            // those authored blended layers, not an opaque grey screen cover.
            let unlit = material.technique.starts_with("mc_unlit_")
                || material.camera_state.is_some_and(|s| s[0] & 0x700 != 0);
            let reflex_dot = material.technique == "mc_reflexsight";
            let premultiplied_add = !material.technique.starts_with("mc_unlit_")
                && material.unlit_state.is_some_and(|s| s[0] & 0x7ff == 0x122);
            let mut converted = if unlit {
                if premultiplied_add || reflex_dot {
                    additive_display.clone()
                } else if material.technique.ends_with("_ua")
                    || material
                        .constants
                        .iter()
                        .any(|c| c.name_hash == 0x70ebaf95 && c.literal != [0.0; 4])
                {
                    animated_display.clone()
                } else {
                    display.clone()
                }
            } else {
                template.clone()
            };
            converted.name = AssetRef::Real(format!("nx1/weapon/{}", material.name));
            converted.zone = ZoneOwner::intern("nx1_weapon");
            converted.sort_key = material.sort_key;
            converted.camera_region = match material.name.as_str() {
                // These optic layers use the native unlit program after import,
                // so draw them after the lens in the camera colour pass.
                "mc/mtl_weapon_acog_2_reticle"
                | "mc/mtl_weapon_acog_2_reticle_base"
                | "mc/mtl_weapon_red_dot3" => {
                    asset_iw4::CAMERA_REGION_LIT_TRANS
                }
                _ => material.camera_region,
            };
            // The source's unlit state uses straight-alpha colour output; the lit
            // path can instead request premultiplied output from its own shader.
            let mut state = (if unlit {
                material.unlit_state
            } else {
                material.camera_state
            })
            .ok_or_else(|| format!("NX1 weapon material {} has no camera state", material.name))?;
            if reflex_dot {
                // The source reflex program masks the black around the dot.
                // Additive colour preserves that transparency with the donor.
                state[0] = (state[0] & !0x7ff) | 0x122;
            }
            apply_weapon_camera_state(&mut converted, state);
            for constant in &material.constants {
                if let Some(native) = converted
                    .constants
                    .iter_mut()
                    .find(|c| c.name_hash == constant.name_hash)
                {
                    native.literal = constant.literal;
                } else if unlit && constant.name_hash == 0x70ebaf95 {
                    converted.constants.push(constant.clone());
                }
            }
            for texture in &mut converted.textures {
                texture.image = if texture.semantic == TS_COLOR_MAP {
                    Some(image)
                } else {
                    neutral.get(&texture.semantic).copied()
                };
            }
            let index = materials.link_material(converted);
            bound.insert(
                material.name.clone(),
                asset_core::WalkLocalMaterialIndex::from_walk(index),
            );
        }
        for name in names {
            if !bound.contains_key(name) {
                return Err(format!("NX1 weapon material {name} not captured"));
            }
        }
        Ok(bound)
    }
    pub(super) fn exposure_surfaces(&self, world: GfxWorldGeometry) -> HashSet<usize> {
        let Some(surfaces) = world.surfaces else {
            return HashSet::new();
        };
        (0..world.surface_count)
            .filter(|&index| {
                self.slots
                    .get(&surfaces.at(index * 24 + 16))
                    .is_some_and(|&material| {
                        self.materials[material].name.starts_with("wc/hdrportal_")
                    })
            })
            .collect()
    }

    pub(super) fn model_named(
        &self,
        stream: &ZoneStream<'_>,
        name: &str,
    ) -> Option<XModelGeometry> {
        self.models
            .iter()
            .copied()
            .find(|model| model.name.and_then(|p| stream.cstr(p).ok()) == Some(name))
    }

    pub(super) fn script_material_slots(
        &self,
        stream: &ZoneStream<'_>,
        placements: &[asset_world::ScriptModelPlacement],
    ) -> HashSet<Ptr> {
        let mut slots = HashSet::new();
        for placement in placements {
            if let Some(model) = self.model_named(stream, &placement.model) {
                if let Some(handles) = model.material_handles {
                    slots.extend((0..model.material_handle_count).map(|i| handles.at(i * 4)));
                }
            }
        }
        slots
    }

    pub(super) fn compass_image(&self, name: &str) -> Option<&CapturedImage> {
        self.materials
            .iter()
            .find(|material| material.name == name)
            .and_then(|material| material.hud_image.or(material.color_image))
            .and_then(|index| self.images.get(index))
    }

    pub(super) fn matching_sky(
        &self,
        stream: &ZoneStream<'_>,
        materials: &MatchMaterials,
        skies: &HashSet<Ptr>,
    ) -> Option<usize> {
        let mut selected = None;
        for slot in skies {
            let material = self.materials.get(*self.slots.get(slot)?)?;
            let source_image = self.images.get(material.color_image?)?.geometry;
            if source_image.map_type != 5 {
                return None;
            }
            let image_name = stream.cstr(source_image.name?).ok()?;
            let global = materials
                .population
                .materials
                .iter()
                .position(|candidate| {
                    candidate.name.as_str() == material.name
                        && candidate.technique_set.as_str() == "wc_sky"
                        && materials.population.is_sky(candidate)
                        && candidate.textures.iter().any(|binding| {
                            binding.semantic == TS_COLOR_MAP
                                && binding
                                    .image
                                    .and_then(|index| materials.population.images.get(index))
                                    .is_some_and(|image| {
                                        image.map_type == 5 && image.name.as_str() == image_name
                                    })
                        })
                })?;
            if selected.is_some_and(|prior| prior != global) {
                return None;
            }
            selected = Some(global);
        }
        selected
    }

    /// The level's own sky: its cubemap on a copy of the donor's sky
    /// material, so a moon level is not drawn under the donor's Earth sky.
    pub(super) fn install_own_sky(
        &self,
        materials: &mut MatchMaterials,
        skies: &HashSet<Ptr>,
        source: &impl Nx1StreamSource,
        stem: &str,
    ) -> Result<usize, String> {
        let captured = skies
            .iter()
            .filter_map(|slot| self.materials.get(*self.slots.get(slot)?))
            .filter_map(|material| self.images.get(material.color_image?))
            .find(|image| image.geometry.map_type == 5)
            .ok_or("no NX1 sky cubemap")?;
        let (size, faces) = super::textures::decode_cube(source, captured)?;
        let population = Arc::make_mut(&mut materials.population);
        let (donor, donor_image) = population
            .materials
            .iter()
            .enumerate()
            .find_map(|(index, material)| {
                if material.technique_set.as_str() != "wc_sky" || !population.is_sky(material) {
                    return None;
                }
                let image = material.textures.iter().find_map(|binding| {
                    (binding.semantic == TS_COLOR_MAP)
                        .then_some(binding.image)
                        .flatten()
                        .filter(|&image| population.images[image].map_type == 5)
                })?;
                Some((index, image))
            })
            .ok_or("donor has no sky material to carry the NX1 cubemap")?;
        let srgb = population.images[donor_image].use_srgb_reads;
        let mut cube = Image::new(
            Extent3d {
                width: u32::from(size),
                height: u32::from(size) * 6,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            faces,
            if srgb {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        cube.reinterpret_stacked_2d_as_array(6)
            .map_err(|e| format!("sky cubemap layers: {e:?}"))?;
        cube.texture_view_descriptor = Some(bevy::render::render_resource::TextureViewDescriptor {
            dimension: Some(bevy::render::render_resource::TextureViewDimension::Cube),
            ..Default::default()
        });
        cube.sampler = population.images[donor_image]
            .decoded
            .as_ref()
            .map(|image| image.sampler().clone())
            .unwrap_or(ImageSampler::linear());
        let mut image = population.images[donor_image].clone();
        image.name = AssetRef::Real(format!("nx1/{stem}/{}", captured.name));
        image.width = size;
        image.height = size;
        image.depth = 1;
        image.level_count = 1;
        image.format = 0;
        image.payload = Arc::new(Vec::new());
        image.decoded = Some(Arc::new(cube.into()));
        image.common_owned = false;
        image.decoded_variant = None;
        image.decoded_by = None;
        image.pending_decode = None;
        let image_index = population.images.len();
        population.images.push(image);
        let mut sky = population.materials[donor].clone();
        sky.name = AssetRef::Real(format!("nx1/{stem}/sky"));
        for binding in &mut sky.textures {
            if binding.semantic == TS_COLOR_MAP {
                binding.image = Some(image_index);
            }
        }
        let global = population.materials.len();
        population.materials.push(sky);
        Ok(global)
    }

    pub(super) fn image_at(&self, slot: Ptr) -> Option<&CapturedImage> {
        self.image_slots
            .get(&slot)
            .map(|&index| &self.images[index])
    }
    pub(super) fn model(&self, slot: Ptr) -> Option<(usize, XModelGeometry)> {
        self.model_slots
            .get(&slot)
            .map(|&index| (index, self.models[index]))
    }

    pub(super) fn static_material_slots(
        &self,
        stream: &ZoneStream<'_>,
        world: GfxWorldGeometry,
    ) -> Result<HashSet<Ptr>, String> {
        let mut wanted = HashSet::new();
        if let Some(draws) = world.static_model_draw_instances {
            stream
                .slice_at(
                    draws,
                    0,
                    world
                        .static_model_count
                        .checked_mul(48)
                        .ok_or("NX1 model count overflow")?,
                )
                .map_err(|e| format!("NX1 model table: {e:?}"))?;
            for index in 0..world.static_model_count {
                if let Some(&model) = self.model_slots.get(&draws.at(index * 48 + 28)) {
                    wanted.insert(model);
                }
            }
        }
        let mut slots = HashSet::new();
        for index in wanted {
            let model = self.models[index];
            if let Some(handles) = model.material_handles {
                stream
                    .slice_at(
                        handles,
                        0,
                        model
                            .material_handle_count
                            .checked_mul(4)
                            .ok_or("NX1 model material count overflow")?,
                    )
                    .map_err(|e| format!("NX1 model materials: {e:?}"))?;
                slots.extend((0..model.material_handle_count).map(|i| handles.at(i * 4)));
            }
        }
        Ok(slots)
    }
}

fn map_colour_image(
    namespace: asset_core::AssetNamespace,
    name: String,
    pixels: super::textures::MapPixels,
) -> AuthoredImage {
    let (width, height) = pixels.size();
    let mut image = pixels.into_image();
    image.sampler = ImageSampler::Descriptor(asset_material::sampler_from_iw4(0, 1, false));
    AuthoredImage {
        namespace,
        name: AssetRef::Real(name),
        map_type: 3,
        semantic: TS_COLOR_MAP,
        category: 0,
        use_srgb_reads: false,
        width,
        height,
        depth: 1,
        level_count: 1,
        format: 0,
        payload: Arc::new(Vec::new()),
        decoded: Some(Arc::new(image.into())),
        common_owned: false,
        decoded_variant: None,
        decoded_by: None,
        pending_decode: None,
    }
}

fn weapon_image(
    template: &AuthoredMaterial,
    name: String,
    semantic: u8,
    pixels: super::textures::Pixels,
) -> AuthoredImage {
    let mut image = Image::new(
        Extent3d {
            width: u32::from(pixels.width),
            height: u32::from(pixels.height),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels.rgba,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(asset_material::sampler_from_iw4(0, 1, false));
    AuthoredImage {
        namespace: template.namespace,
        name: AssetRef::Real(name),
        map_type: 3,
        semantic,
        category: 0,
        use_srgb_reads: false,
        width: pixels.width,
        height: pixels.height,
        depth: 1,
        level_count: 1,
        format: 0,
        payload: Arc::new(Vec::new()),
        decoded: Some(Arc::new(image.into())),
        common_owned: true,
        decoded_variant: None,
        decoded_by: None,
        pending_decode: None,
    }
}

impl MaterialSink for MapCapture {
    fn technique_set_asset(
        &mut self,
        stream: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        header: Ptr,
    ) -> StreamResult<()> {
        if let fastfile_nx1::ZonePtr::Offset(name) = stream.ptr_at(header, 0)? {
            let name = stream.cstr(stream.resolve_alias(name))?.to_owned();
            self.techniques.insert(slot, name.clone());
            self.techniques.insert(header, name.clone());
            if let Some(insert) = insert {
                self.techniques.insert(insert, name);
            }
        }
        Ok(())
    }

    fn technique_set_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(name) = self.techniques.get(&target).cloned() {
            self.techniques.insert(slot, name);
        }
        Ok(())
    }

    fn effect(
        &mut self,
        stream: &ZoneStream<'_>,
        geometry: fastfile_nx1::FxEffectGeometry,
    ) -> StreamResult<()> {
        if self.capture_effects {
            self.effects.capture(stream, geometry);
        }
        Ok(())
    }
    fn script_strings(&mut self, strings: fastfile_nx1::ScriptStrings) {
        self.strings = Some(strings);
    }

    fn xmodel_asset(
        &mut self,
        stream: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        geometry: XModelGeometry,
    ) -> StreamResult<()> {
        // Skinned arrays live in the reused temporary block; capture now.
        if let (Some(strings), Some(name)) = (
            self.strings,
            geometry.name.and_then(|p| stream.cstr(p).ok()),
        ) {
            if super::characters::wanted(name) {
                let name = name.to_owned();
                match asset_model::capture_nx1_skinned_model(
                    stream,
                    geometry,
                    strings,
                    |p| self.material_name(p).map(str::to_owned),
                    64 * 1024 * 1024,
                ) {
                    Ok(model) => self.characters.push(model),
                    Err(error) => self.character_gaps.push(format!("{name}: {error:?}")),
                }
            }
        }
        let index = self.models.len();
        self.models.push(geometry);
        self.model_slots.insert(slot, index);
        if let Some(header) = geometry.header {
            self.model_slots.insert(header, index);
        }
        if let Some(insert) = insert {
            self.model_slots.insert(insert, index);
        }
        Ok(())
    }

    fn xmodel_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(index) = self.model_slots.get(&target).copied() {
            self.model_slots.insert(slot, index);
        } else {
            self.model_slots.remove(&slot);
        }
        Ok(())
    }
    fn remember_xmodel_surfaces(&mut self, slot: Ptr, surfaces: Ptr) {
        self.surfaces.insert(slot, surfaces);
    }

    fn xmodel_surfaces(&self, slot: Ptr) -> Option<Ptr> {
        self.surfaces.get(&slot).copied()
    }

    fn material_texture(
        &mut self,
        stream: &ZoneStream<'_>,
        texture: Ptr,
        _: Option<ImageGeometry>,
    ) -> StreamResult<()> {
        if stream.u8_at(texture, 7)? == TS_COLOR_MAP && self.pending_color.is_none() {
            self.pending_color = self.image_slots.get(&texture.at(8)).copied();
        }
        if stream.u8_at(texture, 7)? == TS_2D && self.pending_hud.is_none() {
            self.pending_hud = self.image_slots.get(&texture.at(8)).copied();
        }
        Ok(())
    }

    fn material_asset(
        &mut self,
        stream: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        g: MaterialGeometry,
    ) -> StreamResult<()> {
        let index = self.materials.len();
        let constants = if let Some(base) = g.constants {
            (0..g.constant_count)
                .map(|i| {
                    let c = fastfile_nx1::MaterialConstantValues::read(stream, base.at(i * 32))?;
                    Ok(asset_material::MaterialConstant {
                        name_hash: c.name_hash,
                        name: c.name,
                        literal: c.literal,
                    })
                })
                .collect::<StreamResult<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let unlit_entry = usize::from(g.values.state_bits_entry[4]);
        let unlit_state = g
            .state_bits
            .filter(|_| unlit_entry < g.state_bits_count)
            .map(|base| {
                let row = base.at(unlit_entry * 12);
                fastfile_nx1::read_material_state_bits(stream, row)
            })
            .transpose()?;
        self.materials.push(CapturedMaterial {
            name: g
                .name
                .map(|p| stream.cstr(p).map(str::to_owned))
                .transpose()?
                .unwrap_or_default(),
            color_image: self.pending_color.take(),
            hud_image: self.pending_hud.take(),
            colour_state: capture_colour_state(stream, g)?,
            camera_state: capture_camera_state(stream, g)?,
            shadow_state: capture_shadow_state(stream, g)?,
            technique: g
                .technique_set
                .and_then(|p| self.techniques.get(&p))
                .cloned()
                .unwrap_or_default(),
            constants,
            sort_key: g.values.sort_key,
            camera_region: g.values.camera_region,
            unlit_state,
        });
        self.slots.insert(slot, index);
        if let Some(insert) = insert {
            self.slots.insert(insert, index);
        }
        Ok(())
    }

    fn material_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(index) = self.slots.get(&target).copied() {
            self.slots.insert(slot, index);
        }
        Ok(())
    }

    fn image(&mut self, stream: &ZoneStream<'_>, g: ImageGeometry) -> StreamResult<()> {
        let external_ordinal = (g.pixels.is_none() && g.streams.iter().any(|s| s.pixel_bytes != 0))
            .then(|| {
                let ordinal = self.external_count;
                self.external_count += 1;
                ordinal
            });
        let embedded = if let Some(pixels) = g.pixels.filter(|_| {
            // Campaign levels embed several large lightmap pages (Harbor).
            g.pixel_bytes <= 32 * 1024 * 1024
                && self.embedded_bytes + g.pixel_bytes <= 256 * 1024 * 1024
        }) {
            self.embedded_bytes += g.pixel_bytes;
            Some(stream.slice_at(pixels, 0, g.pixel_bytes)?.to_vec())
        } else {
            None
        };
        self.images.push(CapturedImage {
            name: g
                .name
                .map(|p| stream.cstr(p).map(str::to_owned))
                .transpose()?
                .unwrap_or_default(),
            geometry: g,
            fetch: [
                stream.u32_at(g.header, 28)?.swap_bytes(),
                stream.u32_at(g.header, 32)?.swap_bytes(),
                stream.u32_at(g.header, 36)?.swap_bytes(),
                stream.u32_at(g.header, 40)?.swap_bytes(),
                stream.u32_at(g.header, 44)?.swap_bytes(),
                stream.u32_at(g.header, 48)?.swap_bytes(),
            ],
            embedded,
            external_ordinal,
        });
        Ok(())
    }

    fn image_asset(
        &mut self,
        _: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        g: ImageGeometry,
    ) -> StreamResult<()> {
        let index = self.images.len() - 1;
        self.image_slots.insert(slot, index);
        self.image_slots.insert(g.header, index);
        if let Some(insert) = insert {
            self.image_slots.insert(insert, index);
        }
        Ok(())
    }

    fn image_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(index) = self.image_slots.get(&target).copied() {
            self.image_slots.insert(slot, index);
        }
        Ok(())
    }
}

pub(super) struct Imported {
    pub slots: HashMap<Ptr, usize>,
    pub model_slots: HashMap<Ptr, usize>,
    pub hidden_slots: HashSet<Ptr>,
    pub hidden_model_slots: HashSet<Ptr>,
    pub report: String,
}

pub(super) struct SharedZone {
    capture: MapCapture,
    source: asset_transport::Nx1StreamIndex,
    images: HashMap<String, usize>,
}

impl SharedZone {
    pub(super) fn open(path: &std::path::Path) -> Result<Self, String> {
        Self::open_within(path, 384 * 1024 * 1024)
    }

    /// Opens a zone whose blocks may take up to `budget` bytes.
    pub(super) fn open_within(path: &std::path::Path, budget: usize) -> Result<Self, String> {
        let file = asset_transport::open_nx1_zone(path).map_err(|e| e.to_string())?;
        let mut memory = asset_transport::Nx1ZoneMemory::for_header(
            &file.header().map_err(|e| e.to_string())?,
            budget,
        )
        .map_err(|e| e.to_string())?;
        let mut stream = memory
            .stream(&file.bytes)
            .map_err(|e| format!("shared zone stream: {e:?}"))?;
        let mut capture = MapCapture::default();
        fastfile_nx1::load_shared_prefix(&mut stream, &mut capture)
            .map_err(|e| format!("shared zone walk: {e:?}"))?;
        let source = asset_transport::open_nx1_stream_index(path).map_err(|e| e.to_string())?;
        let images = capture
            .images
            .iter()
            .enumerate()
            .filter(|(_, image)| !image.name.starts_with(','))
            .map(|(index, image)| (image.name.clone(), index))
            .collect();
        Ok(Self {
            capture,
            source,
            images,
        })
    }

    /// The soldier models this zone's walk captured, those that failed, and
    /// the colour images of their `,` materials from `common` (the
    /// multiplayer shared zone), decoded while the models are still here.
    pub(super) fn take_characters(
        &mut self,
        common: Option<&SharedZone>,
    ) -> (
        Vec<asset_model::Nx1FpvCapture>,
        Vec<String>,
        HashMap<String, super::textures::MapPixels>,
    ) {
        let shared = common
            .map(|common| shared_character_images(common, &self.capture))
            .unwrap_or_default();
        (
            std::mem::take(&mut self.capture.characters),
            std::mem::take(&mut self.capture.character_gaps),
            shared,
        )
    }

    /// The soldier models `wanted` names, and the colour map of each of their
    /// materials: this zone's, or `common`'s (opened only when one needs it)
    /// for those the multiplayer shared zone holds.
    pub(super) fn take_guests(
        &mut self,
        wanted: impl Fn(&str) -> bool,
        common: &dyn Fn() -> Option<SharedZone>,
    ) -> (Vec<asset_model::Nx1FpvCapture>, HashMap<String, super::textures::MapPixels>) {
        self.capture.characters.retain(|model| wanted(&model.model.name));
        let names: HashSet<String> = self
            .capture
            .characters
            .iter()
            .flat_map(|m| m.material_names.iter().flatten().cloned())
            .collect();
        let mut out = HashMap::new();
        for material in &self.capture.materials {
            if !names.contains(&material.name) || out.contains_key(&material.name) {
                continue;
            }
            if let Some(Ok(pixels)) = material.color_image.map(|image| {
                super::textures::decode_map(&self.source, &self.capture.images[image], 32 * 1024 * 1024)
            }) {
                out.insert(material.name.clone(), pixels);
            }
        }
        if names.iter().any(|name| !out.contains_key(name))
            && let Some(common) = common()
        {
            for (name, pixels) in shared_character_images(&common, &self.capture) {
                out.entry(name).or_insert(pixels);
            }
        }
        (std::mem::take(&mut self.capture.characters), out)
    }

    /// Installs this zone's materials named `names` for soldiers borrowed
    /// from it, decoding their colour images from this zone, or taking them
    /// from `shared` for `,` materials.
    pub(super) fn install_character_materials(
        &self,
        materials: &mut MatchMaterials,
        names: &HashSet<String>,
        shared: HashMap<String, super::textures::MapPixels>,
        stem: &str,
        zone: &str,
    ) -> Result<
        (
            HashMap<String, (usize, asset_core::MaterialKey)>,
            Vec<String>,
        ),
        String,
    > {
        self.capture
            .install_character_materials(materials, names, &self.source, shared, stem, Some(zone))
    }

    fn decode_reference(
        &self,
        image: &CapturedImage,
        budget: usize,
    ) -> Option<Result<super::textures::MapPixels, String>> {
        let name = image
            .name
            .strip_prefix(',')
            .filter(|_| image.geometry.map_type == 0)?;
        let index = *self.images.get(name)?;
        Some(super::textures::decode_map(
            &self.source,
            &self.capture.images[index],
            budget,
        ))
    }
}

pub(super) fn shared_particle_materials(
    shared: &SharedZone,
    capture: &MapCapture,
    extra_materials: &[(Ptr, String)],
) -> HashMap<String, (u32, super::textures::Pixels)> {
    let wanted: HashSet<_> = capture
        .effects
        .materials()
        .iter()
        .filter_map(|p| capture.slots.get(p).copied())
        .filter_map(|i| {
            let m = &capture.materials[i];
            (m.name.starts_with(',') && m.colour_state.is_err())
                .then(|| m.name.trim_start_matches(',').to_owned())
        })
        .chain(
            extra_materials
                .iter()
                .filter_map(|(_, name)| name.strip_prefix(',').map(str::to_owned)),
        )
        .collect();
    let mut out = HashMap::new();
    if wanted.is_empty() {
        return out;
    }
    let mut bytes = 0;
    for material in &shared.capture.materials {
        if !wanted.contains(&material.name) || out.contains_key(&material.name) {
            continue;
        }
        let (Ok(fields), Some(image)) = (&material.colour_state, material.color_image) else {
            continue;
        };
        if let Ok(pixels) = super::textures::decode(
            &shared.source,
            &shared.capture.images[image],
            16 * 1024 * 1024 - bytes,
        ) {
            bytes += pixels.rgba.len();
            out.insert(material.name.clone(), (*fields, pixels));
        }
    }
    out
}

/// Colour levels of the shared-zone (`,`-named) materials NX1 soldiers use,
/// decoded while the shared zone is open.
pub(super) fn shared_character_images(
    shared: &SharedZone,
    capture: &MapCapture,
) -> HashMap<String, super::textures::MapPixels> {
    let wanted: HashSet<&str> = capture
        .characters
        .iter()
        .flat_map(|m| m.material_names.iter().flatten())
        .filter_map(|name| name.strip_prefix(','))
        .collect();
    let mut out = HashMap::new();
    let mut bytes = 0;
    for material in &shared.capture.materials {
        if !wanted.contains(material.name.as_str()) || out.contains_key(&material.name) {
            continue;
        }
        let Some(image) = material.color_image else {
            continue;
        };
        if let Ok(pixels) = super::textures::decode_map(
            &shared.source,
            &shared.capture.images[image],
            (16 * 1024 * 1024usize).saturating_sub(bytes),
        ) {
            bytes += pixels.byte_len();
            out.insert(format!(",{}", material.name), pixels);
        }
    }
    // The map's own soldier materials whose colour image lives in the shared
    // zone (the Ares Juggernaut's, for one).
    let names: HashSet<&str> = capture
        .characters
        .iter()
        .flat_map(|m| m.material_names.iter().flatten())
        .map(String::as_str)
        .collect();
    for material in &capture.materials {
        if !names.contains(material.name.as_str()) || out.contains_key(&material.name) {
            continue;
        }
        let Some(image) = material.color_image else {
            continue;
        };
        let budget = (32 * 1024 * 1024usize).saturating_sub(bytes);
        if let Some(Ok(pixels)) = shared.decode_reference(&capture.images[image], budget) {
            bytes += pixels.byte_len();
            out.insert(material.name.clone(), pixels);
        }
    }
    out
}

pub(super) fn install_effect_materials(
    materials: &mut asset_material::MaterialDefinitions,
    capture: &MapCapture,
    fx: &crate::FxDefinitions,
    source: &impl Nx1StreamSource,
    stem: &str,
    shared: &HashMap<String, (u32, super::textures::Pixels)>,
    weapon_images: bool,
    extra_materials: &[(Ptr, String)],
) -> (HashMap<Ptr, usize>, String) {
    let mut source_slots: HashMap<_, _> = capture
        .effects
        .materials()
        .iter()
        .filter_map(|p| capture.slots.get(p).copied().map(|i| (*p, i)))
        .collect();
    for (slot, name) in extra_materials {
        if let Some(index) = capture.materials.iter().position(|m| m.name == *name) {
            source_slots.insert(*slot, index);
        }
    }
    let wanted: BTreeSet<_> = source_slots.values().copied().collect();
    let templates: HashSet<_> = fx
        .effects()
        .flat_map(|d| &d.elems)
        .filter(|e| e.view.elem_type <= crate::fx_elem_type::SPARK_CLOUD)
        .flat_map(|e| &e.visuals)
        .filter_map(|v| v.bound_index())
        .collect();
    let mut converted = HashMap::new();
    let mut images = HashMap::new();
    let mut bytes = 0;
    let mut gaps = Vec::new();
    for index in wanted {
        let material = &capture.materials[index];
        let result = (|| -> Result<usize, String> {
            let shared = shared.get(material.name.trim_start_matches(','));
            let fields = match shared {
                Some((fields, _)) => *fields,
                None => *material.colour_state.as_ref().map_err(Clone::clone)?,
            };
            let candidates = templates
                .iter()
                .filter_map(|&i| materials.materials.get(i).map(|m| (i, m)))
                .filter(|(_, m)| {
                    m.camera_region == asset_iw4::CAMERA_REGION_EMISSIVE
                        && primary_colour_state(m).is_some_and(|w| w & 0x0fff == fields & 0x0fff)
                        && m.textures
                            .iter()
                            .filter(|t| t.semantic == TS_COLOR_MAP && t.image.is_some())
                            .count()
                            == 1
                });
            let (template_index, template) = candidates
                .min_by_key(|(i, m)| {
                    (
                        m.name.as_str() != material.name.trim_start_matches(','),
                        m.textures.len(),
                        m.constants.len(),
                        *i,
                    )
                })
                .ok_or("no compatible particle shader")?;
            let mut imported = template.clone();
            let image_key = match shared {
                Some(_) => (true, index),
                None => (
                    false,
                    material.color_image.ok_or("particle image unresolved")?,
                ),
            };
            let image = if let Some(&global) = images.get(&image_key) {
                global
            } else {
                let pixels = match shared {
                    Some((_, pixels)) if pixels.rgba.len() <= 16 * 1024 * 1024 - bytes => {
                        super::textures::Pixels {
                            width: pixels.width,
                            height: pixels.height,
                            rgba: pixels.rgba.clone(),
                        }
                    }
                    Some(_) => return Err("shared particle image budget exceeded".into()),
                    None => {
                        let image = &capture.images
                            [material.color_image.ok_or("particle image unresolved")?];
                        if weapon_images {
                            super::textures::decode_weapon(source, image, 16 * 1024 * 1024 - bytes)?
                        } else {
                            super::textures::decode(source, image, 16 * 1024 * 1024 - bytes)?
                        }
                    }
                };
                bytes += pixels.rgba.len();
                let mut image = Image::new(
                    Extent3d {
                        width: u32::from(pixels.width),
                        height: u32::from(pixels.height),
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    pixels.rgba,
                    TextureFormat::Rgba8Unorm,
                    RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
                );
                image.sampler =
                    ImageSampler::Descriptor(asset_material::sampler_from_iw4(0, 1, false));
                let global = materials.images.len();
                materials.images.push(AuthoredImage {
                    namespace: imported.namespace,
                    name: AssetRef::Real(format!("nx1/{stem}/fx_image_{index}")),
                    map_type: 3,
                    semantic: TS_COLOR_MAP,
                    category: 0,
                    use_srgb_reads: false,
                    width: pixels.width,
                    height: pixels.height,
                    depth: 1,
                    level_count: 1,
                    format: 0,
                    payload: Arc::new(Vec::new()),
                    decoded: Some(Arc::new(image.into())),
                    common_owned: false,
                    decoded_variant: None,
                    decoded_by: None,
                    pending_decode: None,
                });
                images.insert(image_key, global);
                global
            };
            imported.name =
                AssetRef::Real(format!("nx1/{stem}/fx_material_{index}_{template_index}"));
            imported.zone = ZoneOwner::intern(stem);
            apply_colour_state(&mut imported, fields);
            for binding in &mut imported.textures {
                if binding.semantic == TS_COLOR_MAP {
                    binding.image = Some(image);
                }
            }
            let global = materials.materials.len();
            materials.materials.push(imported);
            Ok(global)
        })();
        match result {
            Ok(global) => {
                converted.insert(index, global);
            }
            Err(e) => gaps.push(format!("{}: {e}", material.name)),
        }
    }
    let mapped = source_slots
        .iter()
        .filter_map(|(p, i)| converted.get(i).map(|&g| (*p, g)))
        .collect::<HashMap<_, _>>();
    let report = format!(
        "NX1 particle materials: {}/{} bindings, {} images, {}KiB RGBA; {} gaps ({})",
        mapped.len(),
        source_slots.len(),
        images.len(),
        bytes / 1024,
        gaps.len(),
        gaps.iter().take(8).cloned().collect::<Vec<_>>().join("; ")
    );
    (mapped, report)
}

pub(super) fn install(
    materials: &mut MatchMaterials,
    capture: &MapCapture,
    surfaces: &HashSet<Ptr>,
    skies: &HashSet<Ptr>,
    model_surfaces: &HashSet<Ptr>,
    source: &impl Nx1StreamSource,
    shared: Option<&SharedZone>,
    stem: &str,
    floor_global: usize,
    model_global: usize,
) -> Imported {
    let world_wanted: HashSet<_> = surfaces
        .iter()
        .filter(|p| !skies.contains(p))
        .filter_map(|p| capture.slots.get(p).copied())
        .collect();
    let model_wanted: HashSet<_> = model_surfaces
        .iter()
        .filter_map(|p| capture.slots.get(p).copied())
        .collect();
    let mut by_material = HashMap::new();
    let mut by_image = HashMap::new();
    let mut decoded: HashMap<usize, Result<usize, String>> = HashMap::new();
    let mut bytes = 0;
    let mut fallback = 0;
    // Materials whose colour image would not decode (Rocket's damaged streams).
    let mut image_failed = HashSet::new();
    let mut reasons = Vec::new();
    let mut state_fallback = 0;
    let mut shadow_bindings = 0;
    let mut shared_images = 0;
    let mut compressed_images = 0;
    let template = materials.population.materials[floor_global].clone();
    let model_template = materials.population.materials[model_global].clone();
    let mut templates = HashMap::new();
    let mut shadow_templates = HashMap::new();
    for (is_model, wanted, base) in [
        (false, &world_wanted, &template),
        (true, &model_wanted, &model_template),
    ] {
        for &index in wanted {
            if let Some(fields) = capture.materials[index].shadow_state {
                let prefix = if is_model {
                    "mc_shadowcaster"
                } else {
                    "wc_shadowcaster"
                };
                if let Some((global, candidate)) = materials
                    .population
                    .materials
                    .iter()
                    .enumerate()
                    .filter(|(_, candidate)| {
                        candidate.namespace == base.namespace
                            && candidate.technique_set.as_str().starts_with(prefix)
                            && candidate.route.is_some_and(|route| {
                                route.pass == asset_iw4::MaterialPass::ShadowOnly
                                    && route.technique_slots & 12 != 0
                            })
                            && primary_shadow_state(candidate)
                                .is_some_and(|word| word & 0x0fff == fields & 0x0fff)
                    })
                    .min_by_key(|(global, candidate)| (candidate.textures.len(), *global))
                {
                    shadow_templates.insert((index, is_model), (global, fields, candidate.clone()));
                }
                continue;
            }
            let Ok(fields) = capture.materials[index].colour_state else {
                continue;
            };
            if templates.contains_key(&(is_model, fields)) {
                continue;
            }
            let selected = if primary_colour_state(base)
                .is_some_and(|word| word & 0x0fff == fields & 0x0fff)
            {
                Some(if is_model { model_global } else { floor_global })
            } else {
                materials
                    .population
                    .materials
                    .iter()
                    .enumerate()
                    .filter(|(_, candidate)| {
                        candidate.namespace == base.namespace
                            && (candidate.route.map(|route| route.pass)
                                == base.route.map(|route| route.pass)
                                || (!is_model
                                    && candidate.technique_set.as_str().starts_with("wc_")
                                    && candidate.route.is_some_and(|route| {
                                        route.pass == asset_iw4::MaterialPass::Unlit
                                    })))
                            && materials.population.takes_model_lighting(candidate)
                                == Some(is_model)
                            && candidate
                                .textures
                                .iter()
                                .any(|t| t.semantic == TS_COLOR_MAP && t.image.is_some())
                            && primary_colour_state(candidate)
                                .is_some_and(|word| word & 0x0fff == fields & 0x0fff)
                    })
                    .min_by_key(|(index, candidate)| {
                        (candidate.textures.len(), candidate.constants.len(), *index)
                    })
                    .map(|(index, _)| index)
            };
            if let Some(global) = selected {
                templates
                    .entry((is_model, fields))
                    .or_insert_with(|| (global, materials.population.materials[global].clone()));
            } else if is_model && fields & 0x700 != 0 {
                if let Some((global, template)) = unlit_blend_template(materials, base, fields) {
                    templates.insert((is_model, fields), (global, template));
                }
            }
        }
    }
    let population = Arc::make_mut(&mut materials.population);
    let neutral_maps = [
        (TS_NORMAL_MAP, "normal", [255, 130, 255, 130]),
        (TS_SPECULAR_MAP, "specular", [0, 0, 0, 255]),
    ]
    .map(|(semantic, name, rgba)| {
        let global = population.images.len();
        population.images.push(AuthoredImage {
            namespace: template.namespace,
            name: AssetRef::Real(format!("nx1/{stem}/neutral_{name}")),
            map_type: 3,
            semantic,
            category: 0,
            use_srgb_reads: false,
            width: 1,
            height: 1,
            depth: 1,
            level_count: 1,
            format: 0,
            payload: Arc::new(Vec::new()),
            decoded: Some(Arc::new(Image::new(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                rgba.to_vec(),
                TextureFormat::Rgba8Unorm,
                RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
            ).into())),
            common_owned: false,
            decoded_variant: None,
            decoded_by: None,
            pending_decode: None,
        });
        (semantic, global)
    });
    for (index, material) in capture
        .materials
        .iter()
        .enumerate()
        .filter(|(i, _)| world_wanted.contains(i) || model_wanted.contains(i))
    {
        let result = if material.shadow_state.is_some_and(|word| word & 0x800 != 0) {
            // Opaque depth-only shaders have no colour sampler dependency.
            // A source debug image must not prevent their admission.
            Ok(None)
        } else {
            match material.color_image {
                Some(image_index) => decoded
                    .entry(image_index)
                    .or_insert_with(|| {
                        let captured = &capture.images[image_index];
                        let budget = 128 * 1024 * 1024 - bytes;
                        let pixels = match shared
                            .and_then(|shared| shared.decode_reference(captured, budget))
                        {
                            Some(result) => {
                                shared_images += 1;
                                result?
                            }
                            None => super::textures::decode_map(source, captured, budget)?,
                        };
                        bytes += pixels.byte_len();
                        compressed_images += usize::from(matches!(
                            pixels,
                            super::textures::MapPixels::Blocks { .. }
                        ));
                        let global = population.images.len();
                        population.images.push(map_colour_image(
                            template.namespace,
                            format!("nx1/{stem}/image_{image_index}"),
                            pixels,
                        ));
                        Ok(global)
                    })
                    .clone()
                    .map(Some),
                None => Err("material has no resolved colour image".into()),
            }
        };
        let image = match result {
            Ok(image) => image,
            Err(error) => {
                fallback += 1;
                image_failed.insert(index);
                if reasons.len() < 8 {
                    reasons.push(format!("{}: {error}", material.name));
                }
                continue;
            }
        };
        for (is_model, needed, template) in [
            (false, world_wanted.contains(&index), &template),
            (true, model_wanted.contains(&index), &model_template),
        ] {
            if !needed {
                continue;
            }
            let shadow = shadow_templates.get(&(index, is_model));
            if image.is_none() && shadow.is_none() {
                state_fallback += 1;
                continue;
            }
            let selected = shadow
                .map(|(global, fields, template)| (*global, *fields, template))
                .or_else(|| {
                    material.colour_state.as_ref().ok().and_then(|fields| {
                        templates
                            .get(&(is_model, *fields))
                            .map(|(global, template)| (*global, *fields, template))
                    })
                });
            let (template_id, fields, template) = match selected {
                Some(selected) => selected,
                None => {
                    state_fallback += 1;
                    if reasons.len() < 8 {
                        reasons.push(format!(
                            "{}: {}",
                            material.name,
                            material
                                .colour_state
                                .as_ref()
                                .err()
                                .map(String::as_str)
                                .unwrap_or("no compatible donor colour shader")
                        ));
                    }
                    (
                        if is_model { model_global } else { floor_global },
                        primary_colour_state(template).unwrap_or(0) & 0xffff,
                        template,
                    )
                }
            };
            let global = *by_image
                .entry((image, is_model, template_id, fields & 0xf800))
                .or_insert_with(|| {
                    let mut imported = template.clone();
                    if shadow.is_some() {
                        apply_shadow_state(&mut imported, fields);
                    } else {
                        apply_colour_state(&mut imported, fields);
                    }
                    imported.name = AssetRef::Real(format!(
                        "nx1/{stem}/colour_{image:?}_{}_{template_id}_{fields}",
                        if is_model { "model" } else { "world" }
                    ));
                    imported.zone = ZoneOwner::intern(stem);
                    for binding in &mut imported.textures {
                        if binding.semantic == TS_COLOR_MAP {
                            binding.image = image;
                        } else if let Some((_, image)) = neutral_maps
                            .iter()
                            .find(|(semantic, _)| *semantic == binding.semantic)
                        {
                            binding.image = Some(*image);
                        }
                    }
                    let global = population.materials.len();
                    population.materials.push(imported);
                    materials.map_ids.push(Some(global));
                    global
                });
            by_material.insert((index, is_model), global);
            shadow_bindings += usize::from(shadow.is_some());
        }
    }
    let slots = surfaces
        .iter()
        .filter_map(|slot| {
            capture
                .slots
                .get(slot)
                .and_then(|index| by_material.get(&(*index, false)))
                .map(|&global| (*slot, global))
        })
        .collect::<HashMap<_, _>>();
    let model_slots = model_surfaces
        .iter()
        .filter_map(|slot| {
            capture
                .slots
                .get(slot)
                .and_then(|index| by_material.get(&(*index, true)))
                .map(|&global| (*slot, global))
        })
        .collect::<HashMap<_, _>>();
    let covered = slots.keys().filter(|slot| !skies.contains(slot)).count();
    let hidden_index = |index: usize, is_model: bool| {
        let material = &capture.materials[index];
        // Engine placeholders (`$default3d`, `$opaque`) are no level's art:
        // drawn with a fallback they were Skyscraper's checkered sheet.
        if material.name.contains('$') {
            return true;
        }
        // A cutout (leaves, grass, fences) without its image would draw as a
        // solid card in the donor's floor texture.
        if image_failed.contains(&index)
            && material
                .colour_state
                .as_ref()
                .is_ok_and(|&fields| fields & 0x0800 == 0 && fields & 0x3000 != 0)
        {
            return true;
        }
        // Soft-edged light beams and flares need depth-feathered shaders the
        // donor families do not have.
        if material.technique.contains("falloff") || material.technique.contains("zfeather") {
            return true;
        }
        if material.camera_region == 6 {
            return !shadow_templates.contains_key(&(index, is_model));
        }
        is_model
            && material.colour_state.as_ref().is_ok_and(|&fields| {
                fields & 0x700 != 0 && !templates.contains_key(&(is_model, fields))
            })
    };
    let hidden_slots: HashSet<Ptr> = surfaces
        .iter()
        .filter(|slot| !skies.contains(slot))
        .filter(|slot| {
            capture
                .slots
                .get(slot)
                .is_some_and(|&index| hidden_index(index, false))
        })
        .copied()
        .collect();
    let hidden_model_slots: HashSet<Ptr> = model_surfaces
        .iter()
        .filter(|slot| {
            capture
                .slots
                .get(slot)
                .is_some_and(|&index| hidden_index(index, true))
        })
        .copied()
        .collect();
    let mut hidden_names: Vec<&str> = hidden_slots
        .iter()
        .chain(&hidden_model_slots)
        .filter_map(|slot| capture.slots.get(slot))
        .map(|&index| capture.materials[index].name.as_str())
        .collect();
    hidden_names.sort_unstable();
    hidden_names.dedup();
    let report = format!(
        "NX1 colour textures: {} images, {} runtime materials/{} source bindings, {covered}/{} world bindings, {}/{} model bindings, {} KiB RGBA; {shadow_bindings} shadow-only materials; {fallback} image and {state_fallback} colour-state fallbacks ({})",
        decoded.values().filter(|v| v.is_ok()).count(),
        by_image.len(),
        by_material.len(),
        surfaces.len() - skies.len(),
        model_slots.len(),
        model_surfaces.len(),
        bytes / 1024,
        reasons.join("; "),
    );
    let report = format!(
        "{report}; {shared_images} images from the shared zone; {compressed_images} kept block-compressed; {} unmatched invisible or blended-prop materials hidden ({})",
        hidden_names.len(),
        hidden_names
            .iter()
            .take(8)
            .copied()
            .collect::<Vec<_>>()
            .join(", ")
    );
    Imported {
        slots,
        model_slots,
        hidden_slots,
        hidden_model_slots,
        report,
    }
}

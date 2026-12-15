//! IW3 asset loaders: each walks one asset's stream in the order the retail
//! `Load_*` functions read it, so the zone cursor lands where the next asset
//! starts. Layouts and load order follow OpenAssetTools' IW3 zone code.

use crate::asset_type::AssetType;
use crate::zone::{
    Ptr, Result, XFILE_BLOCK_TEMP, XFILE_BLOCK_VIRTUAL, ZoneError, ZonePtr, ZoneStream,
};

mod fx;
mod t4;
mod material;
mod menu;
mod model;
mod simple;
mod sound;
mod weapon;
mod world;
mod xanim;

pub fn load_asset_body(s: &mut ZoneStream<'_>, ty: AssetType) -> Result<()> {
    load_asset_body_observed(s, ty, &mut IgnoreAssetLinks)
}

fn load_asset_body_observed(
    s: &mut ZoneStream<'_>,
    ty: AssetType,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    if s.shape() == crate::ZoneShape::T4 {
        return t4::load_asset_body(s, ty, links);
    }
    use AssetType::*;
    match ty {
        XModelPieces => model::load_xmodel_pieces(s, links),
        PhysPreset => simple::load_phys_preset(s),
        Weapon => weapon::load_weapon(s, links),
        XModel => model::load_xmodel(s, links),
        XAnimParts => xanim::load_xanim_parts(s, links),
        Material => material::load_material(s, links),
        TechniqueSet => material::load_technique_set(s, links),
        Image => material::load_image(s, links),
        Sound => sound::load_sound(s, links),
        SoundCurve => sound::load_snd_curve(s, links),
        LoadedSound => sound::load_loaded_sound(s, links),
        ClipMap | ClipMapPvs => world::load_clip_map(s, links),
        ComWorld => world::load_com_world(s, links),
        GameWorldSp => world::load_game_world_sp(s),
        GameWorldMp => world::load_game_world(s),
        MapEnts => world::load_map_ents(s, links),
        GfxWorld => world::load_gfx_world(s, links),
        LightDef => world::load_light_def(s, links),
        Fx => fx::load_fx(s, links),
        ImpactFx => fx::load_impact_fx(s, links),
        Localize => simple::load_localize(s, links),
        Font => simple::load_font(s, links),
        MenuList => menu::load_menu_list(s, links),
        Menu => menu::load_menu(s, links),
        RawFile => simple::load_raw_file(s, links),
        StringTable => simple::load_string_table(s),
        other => Err(ZoneError::NoAssetLoader(other)),
    }
}

pub trait AssetLinkSink {
    fn loaded(
        &mut self,
        s: &ZoneStream<'_>,
        ty: AssetType,
        slot: Ptr,
        insert_slot: Option<Ptr>,
    ) -> Result<()>;

    fn alias(&mut self, ty: AssetType, slot: Ptr, target: Ptr) -> Result<()>;

    /// A `Font` header once its materials and glyph table have loaded;
    /// `glyphs` is the table of `glyph_count` 24-byte rows.
    fn capture_font(&mut self, s: &ZoneStream<'_>, header: Ptr, glyphs: Option<Ptr>) -> Result<()> {
        let _ = (s, header, glyphs);
        Ok(())
    }

    fn capture_raw_file(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let _ = (name, data);
        Ok(())
    }

    /// A localized string: its key and its raw (game-encoded) text.
    fn capture_localize(&mut self, name: &str, value: &[u8]) -> Result<()> {
        let _ = (name, value);
        Ok(())
    }

    fn capture_map_ents(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_gfx_world(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_xmodel(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_material(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_technique_set(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    /// A `GfxLightDef` (name, attenuation image and sampler, lookup start),
    /// once its image has loaded.
    /// A `WeaponDef` once all it points at has loaded (2168-byte header).
    fn capture_weapon(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    /// An `XAnimParts` once all its arrays have loaded (88-byte header).
    fn capture_xanim(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_light_def(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_com_world(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_clip_map(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_image(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        load_def: Option<Ptr>,
    ) -> Result<()> {
        let _ = (s, header, load_def);
        Ok(())
    }

    fn capture_loaded_sound(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        data: Ptr,
        len: usize,
    ) -> Result<()> {
        let _ = (s, header, data, len);
        Ok(())
    }

    /// A `snd_alias_list_t` once all its rows are walked; `head` is the
    /// first of `count` 92-byte `snd_alias_t` rows.
    fn capture_sound(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        head: Option<Ptr>,
        count: usize,
    ) -> Result<()> {
        let _ = (s, header, head, count);
        Ok(())
    }

    /// An `FxEffectDef` once its elements are walked.
    fn capture_fx(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }

    fn capture_snd_curve(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let _ = (s, header);
        Ok(())
    }
}

struct IgnoreAssetLinks;

impl AssetLinkSink for IgnoreAssetLinks {
    fn loaded(
        &mut self,
        _s: &ZoneStream<'_>,
        _ty: AssetType,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
    ) -> Result<()> {
        Ok(())
    }

    fn alias(&mut self, _ty: AssetType, _slot: Ptr, _target: Ptr) -> Result<()> {
        Ok(())
    }
}

pub fn load_asset_at(s: &mut ZoneStream<'_>, ty: AssetType, slot: Ptr) -> Result<()> {
    load_asset_at_observed(s, ty, slot, &mut IgnoreAssetLinks).map(|_| ())
}

/// An asset reference: the asset's header goes to the temp block, its
/// contents to the virtual block, and an already-loaded asset is an alias.
pub fn load_asset_at_observed(
    s: &mut ZoneStream<'_>,
    ty: AssetType,
    slot: Ptr,
    links: &mut dyn AssetLinkSink,
) -> Result<bool> {
    let pointer = s.ptr_at(slot, 0)?;
    s.push(XFILE_BLOCK_TEMP)?;
    let result = match pointer {
        ZonePtr::Null => Ok(false),
        ZonePtr::Offset(target) => {
            s.note_offset(target);
            links.alias(ty, slot, target)?;
            Ok(false)
        }
        ZonePtr::Following | ZonePtr::Insert => {
            let (load, insert_slot) = s.begin_body_with_insert(slot)?;
            debug_assert!(load);
            load_asset_body_observed(s, ty, links)?;
            links.loaded(s, ty, slot, insert_slot)?;
            Ok(true)
        }
    };
    s.pop()?;
    result
}

pub(crate) fn asset_ptr_at(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
    ty: AssetType,
    slot: Ptr,
) -> Result<()> {
    load_asset_at_observed(s, ty, slot, links).map(|_| ())
}

/// Allocates an asset's header and switches to the virtual block for what it
/// points at. Pair with `s.pop()`.
pub(crate) fn asset_header(s: &mut ZoneStream<'_>, align: usize, size: usize) -> Result<Ptr> {
    let p = s.alloc_load(align, size)?;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    Ok(p)
}

pub(crate) fn follow_name(s: &mut ZoneStream<'_>, p: Ptr, field: usize) -> Result<()> {
    s.follow_string(p, field)?;
    Ok(())
}

/// A pointer the game always loads in place when it is set.
pub(crate) fn always_array(
    s: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> Result<Option<Ptr>> {
    match s.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(None),
        _ => {
            let body = s.alloc_load(align, bytes)?;
            s.fixup_slot(slot, body)?;
            Ok(Some(body))
        }
    }
}

/// `always_array` into another block.
pub(crate) fn always_array_in(
    s: &mut ZoneStream<'_>,
    block: usize,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> Result<Option<Ptr>> {
    s.push(block)?;
    let body = always_array(s, slot, align, bytes);
    s.pop()?;
    body
}

/// A reusable pointer: loaded in place the first time, an alias after that.
/// The flag says whether this call loaded it, so its own pointers follow.
pub(crate) fn reusable(
    s: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> Result<Option<(Ptr, bool)>> {
    match s.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(p) => {
            s.note_offset(p);
            let body = s.resolve_alias(p);
            s.fixup_slot(slot, body)?;
            Ok(Some((body, false)))
        }
        ZonePtr::Following | ZonePtr::Insert => {
            s.begin_body(slot)?;
            let body = s.alloc_load(align, bytes)?;
            s.fixup_slot(slot, body)?;
            Ok(Some((body, true)))
        }
    }
}

/// `reusable` into another block.
pub(crate) fn reusable_in(
    s: &mut ZoneStream<'_>,
    block: usize,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> Result<Option<(Ptr, bool)>> {
    s.push(block)?;
    let body = reusable(s, slot, align, bytes);
    s.pop()?;
    body
}

pub(crate) fn count_u8(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Result<usize> {
    Ok(s.u8_at(p, off)? as usize)
}

pub(crate) fn count_u16(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Result<usize> {
    Ok(s.u16_at(p, off)? as usize)
}

pub(crate) fn count_i32(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Result<usize> {
    Ok(s.i32_at(p, off)?.max(0) as usize)
}

//! World at War (T4) asset walks: each walks one asset's stream in the order
//! the retail `Load_*` functions read it, so the cursor lands where the next
//! asset starts. Layouts and load order follow OpenAssetTools' T4 zone code.
//! WaW zones share COD4's stream; these replace the COD4 walks when the
//! stream's shape is `ZoneShape::T4`, and report through the same hooks.

use super::{
    AssetLinkSink, always_array, always_array_in, asset_header, asset_ptr_at, count_i32, count_u8,
    count_u16, follow_name, reusable,
};
use crate::asset_type::AssetType;
use crate::zone::{Result, ZoneError, ZoneStream};

mod fx;
mod material;
mod menu;
mod model;
mod simple;
mod sound;
mod weapon;
mod world;
mod xanim;

pub(super) fn load_asset_body(
    s: &mut ZoneStream<'_>,
    ty: AssetType,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    use AssetType::*;
    match ty {
        XModelPieces => model::load_xmodel_pieces(s, links),
        PhysPreset => simple::load_phys_preset(s),
        PhysConstraints => weapon::load_phys_constraints(s, links),
        DestructibleDef => weapon::load_destructible_def(s, links),
        Weapon => weapon::load_weapon(s, links),
        XModel => model::load_xmodel(s, links),
        XAnimParts => xanim::load_xanim_parts(s, links),
        Material => material::load_material(s, links),
        TechniqueSet => material::load_technique_set(s, links),
        Image => material::load_image(s, links),
        Sound => sound::load_sound(s, links),
        LoadedSound => sound::load_loaded_sound(s, links),
        ClipMap | ClipMapPvs => world::load_clip_map(s, links),
        ComWorld => world::load_com_world(s, links),
        GameWorldSp | GameWorldMp => world::load_game_world(s),
        MapEnts => world::load_map_ents(s, links),
        GfxWorld => world::load_gfx_world(s, links),
        LightDef => world::load_light_def(s, links),
        Fx => fx::load_fx(s, links),
        ImpactFx => fx::load_impact_fx(s, links),
        Localize => simple::load_localize(s, links),
        MenuList => menu::load_menu_list(s, links),
        Menu => menu::load_menu(s, links),
        SndDriverGlobals => simple::load_snd_driver_globals(s),
        Font => crate::load::simple::load_font(s, links),
        RawFile => simple::load_raw_file(s, links),
        StringTable => simple::load_string_table(s),
        other => Err(ZoneError::NoAssetLoader(other)),
    }
}

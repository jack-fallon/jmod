use asset_anim::{ClipScheduler, ClipSchedulerError, XAnimCatalog};
use asset_audio::{SoundCatalog, game_nested_string_assignment};
use asset_core::*;
use asset_material::{MaterialCatalog, MaterialDefinitions, decode_ui_image};
use asset_model::{
    FpvMeshCatalog, ModelSkel, ProjectileMeshCatalog, WorldWeaponCatalog, WorldWeaponEntry,
    capture_xmodel_skel,
};
use asset_transport::{
    GamesRoot, Iw5ZoneMemory, T5ZoneMemory, ZoneMemory, find_zone_file, find_zone_for_tree,
    open_zone,
};
use asset_world::decode_rawfile_text;
pub mod arena;
mod attachment_hide;
mod cac_stats;
mod codol_items;
mod fpv_assembly;
mod fx_catalog;
mod fx_model_catalog;
mod graph_support;
mod impact_fx_catalog;
mod localize;
mod codol_perks;
mod nx1_perks;
mod lochit;
mod menu_catalog;
mod nx1_weapon;
mod nx1_weapon_catalog;
mod penetration;
mod tracer_catalog;
mod weapon_anim_dispatch;
mod weapon_animations;
mod weapon_camo;
mod weapon_catalog;
mod weapon_families;
mod team_t6;
pub use team_t6::t6_team_properties;
mod weapon_t6;
pub use weapon_t6::{
    MELEE_WEAPON as T6_MELEE_WEAPON, capture_t6_string_table, is_taken as t6_is_taken, stand_in_for as t6_stand_in_for,
    taking_all_zombies as taking_all_t6_zombies,
};

pub use arena::*;
pub use attachment_hide::*;
pub use codol_items::*;
pub use cac_stats::*;
pub use codol_perks::{
    CODOL_PERKS, CodolPerk, CodolPerkSlot, codol_perk, codol_perk_row, codol_perks_from_mw2, codol_slot_references, mw2_wildcard_desc,
};
pub use nx1_perks::*;
pub use fpv_assembly::*;
pub use fx_catalog::*;
pub use fx_model_catalog::*;
pub use graph_support::AuthoredRef;
pub use impact_fx_catalog::*;
pub use localize::*;
pub use lochit::*;
pub use menu_catalog::*;
pub use nx1_weapon::*;
pub use nx1_weapon_catalog::*;
pub use penetration::*;
pub use tracer_catalog::*;
pub use weapon_anim_dispatch::*;
pub use weapon_animations::*;
pub use weapon_camo::{Bo2Camo, bo1_camo_images, bo2_camo, camo_material, camo_material_namespace, Camo, CamoModels, CamoSwap, camo_by_key, camo_by_number, camo_by_reference, camo_number, camos_of, camo_games, camo_wire, camo_slot_place, CAMO_SLOTS, CamoTable, NO_CAMO};
pub use weapon_catalog::*;
pub use weapon_families::*;

pub mod asset_graph {
    pub(crate) use crate::graph_support::*;
    pub use asset_core::*;
    pub use asset_model::link::*;
}
pub mod discover {
    pub use asset_transport::*;
}
pub mod material_catalog {
    pub use asset_material::*;
}
pub mod material_images {
    pub use asset_material::*;
}
pub mod model_skel {
    pub use asset_model::*;
}
pub mod zone {
    pub use asset_transport::*;
}

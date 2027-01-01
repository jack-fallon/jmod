use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::tasks::{TaskPool, TaskPoolBuilder};

use crate::{
    BodyMeshCatalog, ClipCollision, FpvMeshBuild, FpvMeshCatalog, FxCatalog, IntermissionView,
    LocalizeCatalog, MP_LOCALIZED_ZONES, MaterialCatalog, PreparedGaps, PreparedMap,
    ProjectileMeshBuild, WeaponBuild, WeaponRegistry, WorldDraw, WorldWeaponBuild,
    WorldWeaponCatalog, XAnimBuild, XAnimCatalog, find_common_mp_for_envelope,
    find_common_mp_for_zone, find_runtime_common_mp, find_runtime_zone, find_zone_file_version,
    find_zone_for_tree, games_root_from_env,
    lane::{LoadedWorld, lane},
    lane_capability::PreparedCapability,
    load_localize_catalog_in_lane,
    material_images::ImageDemandPlan,
    open_zone_shared, peek_zone_version,
    progress::{LoadProgress, StageHandle, StageId},
};
use asset_transport::load_jobs::{self, JobKind};

pub use asset_world::WorldDrawPolicy;

mod common_cache;
mod common_walks;
mod match_walk;
mod resident_map;

use common_cache::*;
use common_walks::*;
use match_walk::*;

pub use common_cache::{CommonKey, CommonSet, ShellCommon, load_shell_common};
pub use common_walks::{
    MatchMaterialSeed, apply_match_material_map, load_match_material_catalog,
    load_match_material_seed,
};
pub use resident_map::load_prepared_match;

static PROCESS_CPUS: std::sync::OnceLock<Vec<usize>> = std::sync::OnceLock::new();

pub fn publish_process_cpus(cpus: Vec<usize>) {
    let _ = PROCESS_CPUS.set(cpus);
}

pub fn load_workers() -> usize {
    // `JMOD_LOAD_WORKERS` overrides the pool size, for measuring loads.
    if let Some(n) = std::env::var("JMOD_LOAD_WORKERS")
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
    {
        return n;
    }
    PROCESS_CPUS
        .get()
        .map(Vec::len)
        .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get()))
        // Two cores are left for the main and render threads, but never at
        // the cost of a small machine's load: on a 4-core Mac that rule left
        // two workers, and pipeline building alone took twice as long.
        .map_or(1, |n| n.saturating_sub(2).max(n.min(4)).max(1))
}

pub fn load_pool() -> &'static TaskPool {
    static POOL: std::sync::OnceLock<TaskPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(load_workers())
            .thread_name("jmod load".to_owned())
            .on_thread_spawn(|| {
                if let Some(cpus) = PROCESS_CPUS.get() {
                    set_thread_cpus(cpus);
                }
            })
            .build()
    })
}

#[cfg(target_os = "linux")]
fn set_thread_cpus(cpus: &[usize]) {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for cpu in cpus {
            if *cpu >= libc::CPU_SETSIZE as usize {
                return;
            }
            libc::CPU_SET(*cpu, &mut set);
        }
        libc::sched_setaffinity(0, size_of::<libc::cpu_set_t>(), &raw const set);
    }
}

#[cfg(not(target_os = "linux"))]
fn set_thread_cpus(_cpus: &[usize]) {}

/// A brush model of the map that moves while it is played.
#[derive(Clone, Debug)]
pub struct MovingBrush {
    pub model: u16,
    /// Its place in the map's entity list.
    pub ordinal: u32,
    /// Its vertices in order: which of the world's, its bytes, and where it
    /// is on the brush itself.
    pub vertices: Vec<(u32, [u8; asset_iw4::size::GFX_WORLD_VERTEX], [f32; 3])>,
}

#[derive(Default, Clone)]
pub struct PreparedWorld {
    pub draw: Option<WorldDraw>,
    pub dynamic_light: Option<crate::ResolvedLightDef>,
    pub static_model_meshes: Vec<crate::ModelMesh>,

    pub static_model_instances: Vec<Option<crate::StaticModelPlacement>>,

    /// Script models submitted through the static geometry path, keyed by DPVS slot.
    pub static_script_models: Vec<(usize, crate::ScriptModelPlacement)>,

    pub map_xmodel_scene_assets: crate::MapXModelSceneCatalog,

    pub script_model_instances: Vec<crate::ScriptModelSceneInstance>,

    pub script_brush_models: Vec<crate::ScriptBrushModelPlacement>,

    pub map_use_triggers: Vec<crate::MapUseTrigger>,

    /// The entity text of a map with zombies in it, for the Zombies mode.
    pub zombies_text: Option<Arc<str>>,

    /// The brush models a match moves about.
    pub moving_brushes: std::sync::Arc<Vec<crate::MovingBrush>>,

    pub flag_descriptors: Vec<crate::FlagDescriptor>,

    pub script_structs: Vec<crate::MapScriptStruct>,

    pub dyn_ents: crate::DynEntCatalog,

    pub smodel_lighting_samples: Vec<crate::SmodelLightingSample>,

    pub light_grid: Option<crate::OwnedLightGrid>,

    pub fx: crate::FxCatalog,

    pub fx_models: crate::FxModelCatalog,

    pub fx_glass: Option<crate::FxGlassReset>,

    pub impact_fx: Option<crate::OwnedFxImpactTable>,
    pub reflection_probe_images: Vec<Option<bevy::prelude::Image>>,
    pub intermission_view: Option<IntermissionView>,

    pub exp_fog: Option<crate::ExpFog>,

    pub film_vision: Option<crate::FilmVision>,
    pub t6_film_grade: Option<asset_world::T6FilmGrade>,
    /// What a ghost of Mob of the Dead sees by instead.
    pub t6_ghost_grade: Option<asset_world::T6FilmGrade>,
    pub film_visions:
        std::collections::BTreeMap<String, Result<crate::FilmVision, crate::FilmVisionParseError>>,

    pub createart_name: Option<String>,
    pub min: [f32; 3],
    pub max: [f32; 3],

    pub world_bounds: Option<[f32; 6]>,
    pub policy: WorldDrawPolicy,

    pub sandbox_props: Vec<crate::sandbox::PropDef>,

    pub sandbox_source: Option<crate::sandbox::SandboxSource>,

    /// The care package crate's collision cmodel in this match's clip.
    pub care_package_cmodel: Option<u32>,
}

#[derive(Default, Clone)]
pub struct PreparedMatch {
    pub world: PreparedWorld,

    pub fx: crate::FxDefinitions,
    pub materials: crate::MatchMaterials,
    pub clip: Option<Arc<ClipCollision>>,
    pub weapons: Arc<WeaponRegistry>,
    pub fpv_meshes: FpvMeshCatalog,
    pub bodies: Arc<BodyMeshCatalog>,
    pub world_weapons: WorldWeaponCatalog,

    pub projectile_meshes: crate::ProjectileMeshCatalog,
    pub xanims: XAnimCatalog,
    pub destructible_death: Vec<crate::DestructibleDeathRow>,
    pub player_anim_sources: crate::PlayerAnimSources,

    pub tracers: crate::TracerDefinitions,

    pub strings: LocalizeCatalog,
    pub weapon_hud: crate::MenuCatalog,
    pub report: Vec<String>,

    pub prepared_map: PreparedMap,

    pub pen_table: weapon_iw4::PenetrationDepthTable,
    pub pen_table_loaded: bool,
    pub lochit_table: Option<[f32; weapon_iw4::HITLOC_COUNT]>,

    pub xmodel_walk: crate::PreparedXModelWalkCensus,

    pub sound: Option<Result<asset_audio::SoundCatalog, String>>,

    /// The common zones' light defs, for a map imported after the walk (NX1)
    /// to resolve its primary lights' falloff images by name.
    pub common_light_defs: Vec<crate::CapturedLightDef>,
}

pub enum MatchLoadOutcome {
    Ready(PreparedMatch),
    Canceled,
}

use crate::*;

#[derive(Clone, Copy, Debug)]
pub struct SceneGeometry {
    pub world: GfxWorldGeometry,
    pub collision: Option<ClipMapGeometry>,
    pub com_world: Option<ComWorldGeometry>,
    pub fx_world: Option<FxWorldGeometry>,
    pub path_nodes: Option<PathNodes>,
    pub assets_read: usize,
    pub assets_total: usize,
}

#[derive(Clone, Copy, Debug)]
pub enum SceneError {
    Stream {
        asset_index: usize,
        source: StreamError,
    },
    UnsupportedAsset {
        asset_index: usize,
        kind: AssetType,
    },
    MissingWorld,
}

pub fn load_scene_prefix(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
) -> Result<SceneGeometry, SceneError> {
    let mut raw_sink = IgnoreRawFiles;
    load_scene(stream, sink, &mut raw_sink, false)
}

pub fn load_scene_with_raw_files(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
    raw_sink: &mut dyn RawFileSink,
) -> Result<SceneGeometry, SceneError> {
    load_scene(stream, sink, raw_sink, true)
}

pub fn load_shared_prefix(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
) -> Result<(usize, usize), SceneError> {
    load_shared(stream, sink, false)
}

/// The shared prefix walked on through surface effects and raw files to the
/// zone's string tables, which reach `sink.string_table`.
pub fn load_shared_with_tables(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
) -> Result<(usize, usize), SceneError> {
    load_shared(stream, sink, true)
}

fn load_shared(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
    tables: bool,
) -> Result<(usize, usize), SceneError> {
    let table = open_stream_asset_table(stream).map_err(|source| SceneError::Stream {
        asset_index: 0,
        source,
    })?;
    // Skinned models name their bones by script string.
    sink.script_strings(table.strings);
    let mut index = 0;
    while index < table.count {
        let error = |source| SceneError::Stream {
            asset_index: index,
            source,
        };
        let read = match table.kind(stream, index).map_err(error)? {
            AssetType::Localize => {
                load_localize_run_with_sink(stream, &table, index, sink).map_err(error)?
            }
            AssetType::PhysPreset => {
                load_phys_preset_run(stream, &table, index)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::XAnimParts => {
                load_xanim_run_with_sink(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::XModel => {
                load_xmodel_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Material => {
                load_material_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::TechniqueSet => {
                load_technique_set_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Image => {
                load_image_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Sound => {
                load_sound_run_with_sink(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::SndVolumeFalloffCurve => {
                load_sound_curve_run_with_sink(stream, &table, index, sink).map_err(error)?
            }
            AssetType::LightDef => {
                load_light_def_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Font => {
                load_font_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::MenuList | AssetType::Menu => {
                load_menu_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Weapon => {
                load_weapon_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Fx => {
                load_fx_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::ImpactFx => {
                load_impact_fx_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::SndDriverGlobals if tables => {
                load_snd_driver_globals_run(stream, &table, index).map_err(error)?
            }
            AssetType::SurfaceFx if tables => {
                load_surface_fx_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::RawFile if tables => {
                load_raw_file_run(stream, &table, index, &mut IgnoreRawFiles)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::StringTable if tables => {
                load_string_table_run(stream, &table, index, sink).map_err(error)?
            }
            _ => break,
        };
        if read == 0 {
            return Err(SceneError::UnsupportedAsset {
                asset_index: index,
                kind: table.kind(stream, index).map_err(error)?,
            });
        }
        index += read;
    }
    Ok((index, table.count))
}

fn load_scene(
    stream: &mut ZoneStream<'_>,
    sink: &mut dyn MaterialSink,
    raw_sink: &mut dyn RawFileSink,
    read_tail: bool,
) -> Result<SceneGeometry, SceneError> {
    let table = open_stream_asset_table(stream).map_err(|source| SceneError::Stream {
        asset_index: 0,
        source,
    })?;
    sink.script_strings(table.strings);
    let mut index = 0;
    let mut collision = None;
    let mut com_world = None;
    let mut fx_world = None;
    let mut path_nodes = None;
    let mut world = None;
    while index < table.count {
        let error = |source| SceneError::Stream {
            asset_index: index,
            source,
        };
        let kind = table.kind(stream, index).map_err(error)?;
        let read = match kind {
            AssetType::Material => {
                load_material_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::XAnimParts => {
                load_xanim_run_with_sink(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::XModel => {
                load_xmodel_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::TechniqueSet => {
                load_technique_set_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Sound => {
                load_sound_run_with_sink(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Localize => {
                load_localize_run_with_sink(stream, &table, index, sink).map_err(error)?
            }
            AssetType::ClipMapMp | AssetType::ClipMapSp => {
                let (stats, geometry) =
                    load_clipmap_run(stream, &table, index, sink).map_err(error)?;
                collision = geometry;
                stats.root_assets
            }
            AssetType::ComWorld => {
                let (stats, geometry) = load_comworld_run(stream, &table, index).map_err(error)?;
                com_world = geometry;
                stats.root_assets
            }
            AssetType::GameWorldMp => {
                load_gameworld_mp_run(stream, &table, index)
                    .map_err(error)?
                    .0
                    .root_assets
            }
            AssetType::GameWorldSp => {
                let (stats, nodes) = load_gameworld_sp_run(stream, &table, index).map_err(error)?;
                path_nodes = nodes;
                stats.root_assets
            }
            AssetType::FxWorld => {
                let (stats, geometry) =
                    load_fxworld_run(stream, &table, index, sink).map_err(error)?;
                fx_world = geometry;
                stats.root_assets
            }
            AssetType::GfxWorld => {
                let (stats, loaded_world) =
                    load_gfxworld_run(stream, &table, index, sink).map_err(error)?;
                world = loaded_world;
                if !read_tail {
                    return Ok(SceneGeometry {
                        world: world.ok_or(SceneError::MissingWorld)?,
                        collision,
                        com_world,
                        fx_world,
                        path_nodes,
                        assets_read: index + stats.root_assets,
                        assets_total: table.count,
                    });
                }
                stats.root_assets
            }
            AssetType::LightDef if read_tail => {
                load_light_def_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Fx if read_tail => {
                load_fx_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::ImpactFx if read_tail => {
                load_impact_fx_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Weapon if read_tail => {
                load_weapon_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::Vehicle if read_tail => {
                load_vehicle_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            AssetType::ShockFile if read_tail => {
                load_shock_file_run(stream, &table, index).map_err(error)?
            }
            AssetType::VolumeSetting if read_tail => {
                load_volume_setting_run(stream, &table, index).map_err(error)?
            }
            AssetType::MenuList | AssetType::Menu if read_tail => {
                load_menu_run(stream, &table, index, sink)
                    .map_err(error)?
                    .root_assets
            }
            // NX1's own Load_XAssetHeader dispatcher has no loader branch for
            // asset types 0x20 through 0x23. Their table entries carry no
            // streamed body; advancing the root slot is the complete action.
            AssetType::AiType
            | AssetType::MpType
            | AssetType::Character
            | AssetType::XModelAlias
                if read_tail =>
            {
                1
            }
            AssetType::RawFile if read_tail => {
                load_raw_file_run(stream, &table, index, raw_sink)
                    .map_err(error)?
                    .root_assets
            }
            _ => {
                return Err(SceneError::UnsupportedAsset {
                    asset_index: index,
                    kind,
                });
            }
        };
        index += read;
    }
    Ok(SceneGeometry {
        world: world.ok_or(SceneError::MissingWorld)?,
        collision,
        com_world,
        fx_world,
        path_nodes,
        assets_read: index,
        assets_total: table.count,
    })
}

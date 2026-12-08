use crate::{
    AssetType, Ptr, StreamAssetTable, StreamResult, XFILE_BLOCK_LARGE, XFILE_BLOCK_PHYSICAL,
    XFILE_BLOCK_RUNTIME, XFILE_BLOCK_TEMP, XFILE_BLOCK_VIRTUAL, ZonePtr, ZoneStream,
};

#[path = "menu.rs"]
mod menu;
pub use menu::load_menu_run;

use crate::material::{
    MATERIAL_CONSTANT_SIZE, MATERIAL_PASS_SIZE, MATERIAL_SIZE, MATERIAL_STATE_BITS_SIZE,
    MATERIAL_TEXTURE_SIZE, MaterialValues, SHADER_ARGUMENT_SIZE, SHADER_SIZE, ShaderGeometry,
    ShaderStage, TECHNIQUE_SET_SIZE, TECHNIQUE_SLOT_COUNT, VERTEX_DECL_SIZE, VERTEX_VARIANT_COUNT,
};
const TECHNIQUE_HEAD_SIZE: usize = 8;
const IMAGE_SIZE: usize = 112;
const WATER_SIZE: usize = 72;
const XANIM_PARTS_SIZE: usize = 88;
const XANIM_NOTIFY_SIZE: usize = 8;
const XANIM_DELTA_PART_SIZE: usize = 12;
const XMODEL_SIZE: usize = 288;
const XMODEL_LOD_SIZE: usize = 40;
const XMODEL_SURFS_SIZE: usize = 36;
const XSURFACE_SIZE: usize = 132;
const RIGID_VERT_LIST_SIZE: usize = 12;
const COLLISION_TREE_SIZE: usize = 64;
const COLLISION_NODE_SIZE: usize = 16;
const COLLISION_LEAF_SIZE: usize = 2;
const XMODEL_COLL_SURF_SIZE: usize = 36;
const XBONE_INFO_SIZE: usize = 28;
const PHYS_PRESET_SIZE: usize = 68;
const PHYS_COLLMAP_SIZE: usize = 72;
const PHYS_GEOM_INFO_SIZE: usize = 68;
const BRUSH_WRAPPER_SIZE: usize = 68;
const CBRUSH_SIDE_SIZE: usize = 8;
const CPLANE_SIZE: usize = 20;
const SND_ALIAS_LIST_SIZE: usize = 12;
const SND_ALIAS_SIZE: usize = 116;
const SOUND_FILE_SIZE: usize = 24;
const LOADED_SOUND_SIZE: usize = 100;
const STREAMED_SOUND_SIZE: usize = 20;
const SND_CURVE_SIZE: usize = 136;
const SPEAKER_MAP_SIZE: usize = 408;
const SND_DUCK_MAP_SIZE: usize = 32;
const RAW_FILE_SIZE: usize = 16;
const LIGHT_DEF_SIZE: usize = 16;
const FX_IMPACT_ENTRY_SIZE: usize = 140;
const FX_IMPACT_ENTRY_COUNT: usize = 48;
/// SurfaceFxTable: six entries of one effect per surface type.
const FX_SURFACE_ENTRY_COUNT: usize = 6;
const SURF_TYPE_COUNT: usize = 31;
const STRING_TABLE_SIZE: usize = 16;
// SndDriverGlobals and its lists, from the NX1 MP symbols.
const SND_DRIVER_GLOBALS_SIZE: usize = 0x44;
const REVERB_PRESET_SIZE: usize = 0x34;
const ADSR_SETTING_SIZE: usize = 0x1c;
/// The weapon/area mapping grid is a fixed 128 by 128, whatever the counts.
const WEAPON_AREA_MAPPING_COUNT: usize = 128 * 128;
const WEAPON_AREA_MAPPING_SIZE: usize = 6;
const AREA_MAPPING_SIZE: usize = 0x2c;
const WEAPON_MAPPING_SIZE: usize = 0x10;
const REVERB_NAME_SIZE: usize = 0x20;
const OCCLUSION_TABLE_SIZE: usize = 0xc;
const OCCLUSION_ENTRY_SIZE: usize = 8;
const ENT_CHANNEL_INFO_SIZE: usize = 0x20;
/// A string table cell: the string and its hash.
const STRING_TABLE_CELL_SIZE: usize = 8;
const TRACER_DEF_SIZE: usize = 0x90;
const LASER_DEF_SIZE: usize = 0x3c;
const VEHICLE_DEF_SIZE: usize = 0x304;
const SHELLSHOCK_PARAMS_SIZE: usize = 0x70;
const AUDIO_VOLUME_SETTING_SIZE: usize = 0x104;
const CLIP_MAP_SIZE: usize = 256;
const C_STATIC_MODEL_SIZE: usize = 76;
const CLIP_MATERIAL_SIZE: usize = 12;
const C_NODE_SIZE: usize = 8;
const C_LEAF_SIZE: usize = 40;
const C_LEAF_BRUSH_NODE_SIZE: usize = 20;
const COLLISION_BORDER_SIZE: usize = 28;
const COLLISION_PARTITION_SIZE: usize = 12;
const COLLISION_AABB_TREE_SIZE: usize = 32;
const CMODEL_SIZE: usize = 68;
const CBRUSH_SIZE: usize = 36;
const BOUNDS_SIZE: usize = 24;
const SMODEL_AABB_NODE_SIZE: usize = 28;
const DYN_ENTITY_DEF_SIZE: usize = 96;
const DYN_ENTITY_POSE_SIZE: usize = 32;
const DYN_ENTITY_CLIENT_SIZE: usize = 16;
const DYN_ENTITY_COLL_SIZE: usize = 20;
const MAP_ENTS_SIZE: usize = 44;
const TRIGGER_MODEL_SIZE: usize = 8;
const TRIGGER_HULL_SIZE: usize = 32;
const TRIGGER_SLAB_SIZE: usize = 20;
const STAGE_SIZE: usize = 20;
const COM_WORLD_SIZE: usize = 16;
const COM_PRIMARY_LIGHT_SIZE: usize = 72;
const GAME_WORLD_MP_SIZE: usize = 8;
const G_GLASS_DATA_SIZE: usize = 128;
const G_GLASS_PIECE_SIZE: usize = 12;
const G_GLASS_NAME_SIZE: usize = 12;
const GAME_WORLD_SP_SIZE: usize = 56;
const PATH_NODE_SIZE: usize = 136;
const PATH_LINK_SIZE: usize = 12;
const PATH_BASENODE_SIZE: usize = 16;
const PATHNODE_TREE_SIZE: usize = 16;
const VEHICLE_SEGMENT_SIZE: usize = 44;
const VEHICLE_SECTOR_SIZE: usize = 60;
const VEHICLE_OBSTACLE_SIZE: usize = 12;
const FX_WORLD_SIZE: usize = 116;
const FX_GLASS_DEF_SIZE: usize = 44;
const FX_GLASS_PIECE_PLACE_SIZE: usize = 48;
const FX_GLASS_PIECE_STATE_SIZE: usize = 32;
const FX_GLASS_PIECE_DYNAMICS_SIZE: usize = 36;
const FX_GLASS_GEOMETRY_DATA_SIZE: usize = 4;
const FX_GLASS_INIT_PIECE_STATE_SIZE: usize = 64;
const FX_EFFECT_DEF_SIZE: usize = 32;
const FX_ELEM_DEF_SIZE: usize = 348;
const FX_ELEM_VEL_STATE_SAMPLE_SIZE: usize = 96;
const FX_ELEM_VIS_STATE_SAMPLE_SIZE: usize = 48;
const FX_ELEM_MARK_VISUALS_SIZE: usize = 8;
const FX_TRAIL_DEF_SIZE: usize = 36;
const FX_TRAIL_VERTEX_SIZE: usize = 20;
const FX_SPARK_FOUNTAIN_DEF_SIZE: usize = 52;
const GFX_WORLD_SIZE: usize = 812;
const GFX_SKY_SIZE: usize = 16;
const GFX_AABB_TREE_SIZE: usize = 40;
const GFX_CELL_SIZE: usize = 40;
const GFX_PORTAL_SIZE: usize = 60;
const GFX_WORLD_VERTEX_SIZE: usize = 44;
const GFX_LIGHT_GRID_COLOR_SIZE: usize = 168;
const GFX_BRUSH_MODEL_SIZE: usize = 56;
const MATERIAL_MEMORY_SIZE: usize = 8;
const GFX_SHADOW_GEOMETRY_SIZE: usize = 12;
const GFX_LIGHT_REGION_SIZE: usize = 8;
const GFX_LIGHT_REGION_HULL_SIZE: usize = 80;
const GFX_STATIC_MODEL_INST_SIZE: usize = 36;
const GFX_SURFACE_SIZE: usize = 24;
const GFX_SURFACE_BOUNDS_SIZE: usize = 32;
const GFX_STATIC_MODEL_DRAW_INST_SIZE: usize = 48;
const GFX_HERO_ONLY_LIGHT_SIZE: usize = 56;
const DISK_GFX_LIGHT_GRID_SH_SIZE: usize = 54;

const FX_ELEM_TRAIL: u8 = 3;
const FX_ELEM_SPARK_FOUNTAIN: u8 = 8;
const FX_ELEM_MODEL: u8 = 9;
const FX_ELEM_SOUND: u8 = 12;
const FX_ELEM_DECAL: u8 = 13;
const FX_ELEM_RUNNER: u8 = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialGeometry {
    pub header: Option<Ptr>,
    pub values: MaterialValues,
    pub name: Option<Ptr>,
    pub technique_set: Option<Ptr>,
    pub textures: Option<Ptr>,
    pub texture_count: usize,
    pub constants: Option<Ptr>,
    pub constant_count: usize,
    pub state_bits: Option<Ptr>,
    pub state_bits_count: usize,
    pub sub_materials: Option<Ptr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageGeometry {
    pub header: Ptr,
    pub name: Option<Ptr>,
    pub format: u32,
    pub map_type: u8,
    pub semantic: u8,
    pub category: u8,
    pub width: u16,
    pub height: u16,
    pub depth: u16,
    pub level_count: u8,
    pub pixels: Option<Ptr>,
    pub pixel_bytes: usize,
    pub streams: [ImageStreamGeometry; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageStreamGeometry {
    pub width: u16,
    pub height: u16,
    pub packed_size: u32,
    pub pixel_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialWalkStats {
    pub root_assets: usize,
    pub materials: usize,
    pub technique_sets: usize,
    pub techniques: usize,
    pub passes: usize,
    pub vertex_shaders: usize,
    pub pixel_shaders: usize,
    pub images: usize,
    pub waters: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XAnimWalkStats {
    pub root_assets: usize,
    pub animations: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XModelWalkStats {
    pub root_assets: usize,
    pub models: usize,
    pub model_surfs: usize,
    pub surfaces: usize,
    pub phys_presets: usize,
    pub phys_collmaps: usize,
    pub nested_materials: MaterialWalkStats,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XModelGeometry {
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub material_handles: Option<Ptr>,
    pub material_handle_count: usize,
    pub lod_surfaces: [Option<Ptr>; 4],
    pub lod_surface_links: [Option<Ptr>; 4],
    pub lod_surface_counts: [u16; 4],
    pub lod_surface_indices: [u16; 4],
    pub coll_surfs: Option<Ptr>,
    pub coll_surf_count: usize,
    pub coll_lod: i8,
    pub contents: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FxEffectGeometry {
    pub name: Option<Ptr>,
    pub flags: i32,
    pub looping_life: i32,
    pub counts: [usize; 3],
    pub elements: Option<Ptr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoundWalkStats {
    pub root_assets: usize,
    pub alias_lists: usize,
    pub aliases: usize,
    pub sound_files: usize,
    pub loaded_sounds: usize,
    pub streamed_sounds: usize,
    pub volume_curves: usize,
    pub lpf_curves: usize,
    pub speaker_maps: usize,
    pub duck_maps: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawFileGeometry {
    pub header: Ptr,
    pub name: Option<Ptr>,
    pub data: Option<Ptr>,
    pub stored_bytes: usize,
    pub logical_bytes: usize,
    pub zlib_compressed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawFileWalkStats {
    pub root_assets: usize,
    pub raw_files: usize,
    pub stored_bytes: usize,
    pub logical_bytes: usize,
}

pub trait RawFileSink {
    fn raw_file(
        &mut self,
        _stream: &ZoneStream<'_>,
        _geometry: RawFileGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }
}

pub struct IgnoreRawFiles;

impl RawFileSink for IgnoreRawFiles {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapTriggerArrays {
    pub model_count: usize,
    pub models: Option<Ptr>,
    pub hull_count: usize,
    pub hulls: Option<Ptr>,
    pub slab_count: usize,
    pub slabs: Option<Ptr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipMapGeometry {
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub entity_text: Option<Ptr>,
    pub entity_text_len: usize,
    /// MapEnts trigger volumes, laid out as IW4's: `models` of 8 bytes
    /// (hull count u16 @4, first hull @6), `hulls` of 32, `slabs` of 20.
    pub triggers: MapTriggerArrays,
    pub plane_count: usize,
    pub planes: Option<Ptr>,
    pub static_model_count: usize,
    pub static_models: Option<Ptr>,
    pub material_count: usize,
    pub materials: Option<Ptr>,
    pub brush_side_count: usize,
    pub brush_sides: Option<Ptr>,
    pub node_count: usize,
    pub nodes: Option<Ptr>,
    pub leaf_count: usize,
    pub leaves: Option<Ptr>,
    pub leafbrush_node_count: usize,
    pub leafbrush_nodes: Option<Ptr>,
    pub leafbrush_count: usize,
    pub leafbrushes: Option<Ptr>,
    pub vert_count: usize,
    pub verts: Option<Ptr>,
    pub tri_count: usize,
    pub tri_indices: Option<Ptr>,
    pub tri_edge_is_walkable: Option<Ptr>,
    pub partition_count: usize,
    pub partitions: Option<Ptr>,
    pub aabb_tree_count: usize,
    pub aabb_trees: Option<Ptr>,
    pub cmodel_count: usize,
    pub cmodels: Option<Ptr>,
    pub brush_count: usize,
    pub brushes: Option<Ptr>,
    pub brush_bounds: Option<Ptr>,
    pub brush_contents: Option<Ptr>,
    pub dyn_ent_count: [usize; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipMapWalkStats {
    pub root_assets: usize,
    pub clip_maps: usize,
    pub nested_models: XModelWalkStats,
    pub map_ents: usize,
    pub dyn_entity_defs: usize,
    pub fresh_fx_handles: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComWorldGeometry {
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub primary_light_count: usize,
    pub primary_lights: Option<Ptr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameWorldMpGeometry {
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub glass_data: Option<Ptr>,
    pub piece_count: usize,
    pub pieces: Option<Ptr>,
    pub name_count: usize,
    pub names: Option<Ptr>,
}

/// A campaign map's path nodes: `count` records of `PATH_NODE_SIZE` bytes,
/// each `{ u32 type; ...; f32 origin[3] @ 20; ... }`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PathNodes {
    pub nodes: Option<Ptr>,
    pub count: usize,
}

impl PathNodes {
    pub const STRIDE: usize = PATH_NODE_SIZE;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FxWorldGeometry {
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub def_count: usize,
    pub defs: Option<Ptr>,
    pub piece_limit: usize,
    pub piece_word_count: usize,
    pub init_piece_count: usize,
    pub cell_count: usize,
    pub geo_data_limit: usize,
    pub init_geo_data_count: usize,
    pub init_piece_indices: Option<Ptr>,
    pub init_piece_states: Option<Ptr>,
    pub init_geo_data: Option<Ptr>,
    pub debug_cursors: [usize; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GfxWorldGeometry {
    pub light_volume: crate::LightGridVolumeGeometry,
    pub header: Option<Ptr>,
    pub name: Option<Ptr>,
    pub bounds: [u32; 6],
    pub sort_key_distortion: u32,
    pub static_surface_count: usize,
    pub sorted_surfaces: Option<Ptr>,
    pub surface_bounds: Option<Ptr>,
    pub camera_surface_ranges: [[u32; 2]; 3],
    pub plane_count: usize,
    pub node_count: usize,
    pub surface_count: usize,
    pub sky_count: usize,
    pub skies: Option<Ptr>,
    pub cell_count: usize,
    pub primary_light_count: usize,
    pub sun_primary_light_count: usize,
    pub lightmap_count: usize,
    pub lightmaps: Option<Ptr>,
    pub vertex_count: usize,
    pub vertex_layer_bytes: usize,
    pub vertex_layer: Option<Ptr>,
    pub index_count: usize,
    pub static_model_count: usize,
    pub static_model_instances: Option<Ptr>,
    pub static_model_draw_instances: Option<Ptr>,
    pub model_count: usize,
    pub models: Option<Ptr>,
    pub hero_light_count: usize,
    pub vertices: Option<Ptr>,
    pub indices: Option<Ptr>,
    pub surfaces: Option<Ptr>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorldWalkStats {
    pub root_assets: usize,
    pub com_worlds: usize,
    pub game_worlds_mp: usize,
    pub game_worlds_sp: usize,
    pub path_nodes: usize,
    pub fx_worlds: usize,
    pub gfx_worlds: usize,
    pub nested_assets: XModelWalkStats,
}

#[derive(Clone, Copy, Debug)]
pub struct MenuGeometry {
    pub data: Option<Ptr>,
    pub window: Ptr,
    pub items: Option<Ptr>,
    pub item_count: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct FontGeometry {
    pub header: Ptr,
    pub glyph_count: usize,
}

pub trait MaterialSink {
    fn script_strings(&mut self, _strings: crate::ScriptStrings) {}
    fn localize(&mut self, _name: &str, _value: &[u8]) -> StreamResult<()> {
        Ok(())
    }
    fn sound_curve_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert: Option<Ptr>,
        _body: Ptr,
    ) -> StreamResult<()> {
        Ok(())
    }
    fn sound_curve_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }
    fn sound_alias(&mut self, _stream: &ZoneStream<'_>, _alias: Ptr) -> StreamResult<()> {
        Ok(())
    }
    fn loaded_sound(
        &mut self,
        _stream: &ZoneStream<'_>,
        _alias: Ptr,
        _file: Ptr,
        _loaded: Ptr,
    ) -> StreamResult<()> {
        Ok(())
    }
    fn animation(&mut self, _stream: &ZoneStream<'_>, _header: Ptr) -> StreamResult<()> {
        Ok(())
    }
    fn menu(&mut self, _stream: &ZoneStream<'_>, _geometry: MenuGeometry) -> StreamResult<()> {
        Ok(())
    }

    fn font(&mut self, _stream: &ZoneStream<'_>, _geometry: FontGeometry) -> StreamResult<()> {
        Ok(())
    }
    fn shader_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _stage: ShaderStage,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _geometry: ShaderGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn shader_alias(&mut self, _stage: ShaderStage, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn technique_set_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _header: Ptr,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn technique_set_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn weapon(
        &mut self,
        _stream: &ZoneStream<'_>,
        _geometry: crate::WeaponGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    /// A loaded StringTable; [`StringTableView`] reads it.
    fn string_table(&mut self, _stream: &ZoneStream<'_>, _header: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn effect(
        &mut self,
        _stream: &ZoneStream<'_>,
        _geometry: FxEffectGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn effect_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _geometry: FxEffectGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn effect_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn tracer_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _header: Ptr,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn tracer_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn remember_xmodel_surfaces(&mut self, _slot: Ptr, _surfaces: Ptr) {}

    fn xmodel_surfaces(&self, _slot: Ptr) -> Option<Ptr> {
        None
    }

    fn xmodel_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _geometry: XModelGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn xmodel_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn material_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _geometry: MaterialGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn material_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }

    fn material_texture(
        &mut self,
        _stream: &ZoneStream<'_>,
        _texture: Ptr,
        _image: Option<ImageGeometry>,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn material(
        &mut self,
        _stream: &ZoneStream<'_>,
        _geometry: MaterialGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn image(&mut self, _stream: &ZoneStream<'_>, _geometry: ImageGeometry) -> StreamResult<()> {
        Ok(())
    }

    fn image_asset(
        &mut self,
        _stream: &ZoneStream<'_>,
        _slot: Ptr,
        _insert_slot: Option<Ptr>,
        _geometry: ImageGeometry,
    ) -> StreamResult<()> {
        Ok(())
    }

    fn image_alias(&mut self, _slot: Ptr, _target: Ptr) -> StreamResult<()> {
        Ok(())
    }
}

pub struct IgnoreMaterials;

impl MaterialSink for IgnoreMaterials {}

pub fn load_localize_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<usize> {
    load_localize_run_with_sink(stream, table, start, &mut IgnoreMaterials)
}

pub fn load_localize_run_with_sink(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<usize> {
    let mut root_assets = 0;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Localize {
            break;
        }
        root_assets += 1;
        let slot = table.slot(index).unwrap();
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(slot)? {
            let body = stream.alloc_load(4, 8)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            let value = stream.follow_string(body, 0)?;
            let name = stream.follow_string(body, 4)?;
            if let (Some(name), Some(value)) = (name, value) {
                sink.localize(stream.cstr(name)?, stream.cstr_bytes(value)?)?;
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(root_assets)
}

pub fn load_material_prefix(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    load_material_run(stream, table, 0, sink)
}

pub fn load_material_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let mut stats = MaterialWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Material {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        if let Some(geometry) = load_material_asset(stream, slot, &mut stats, sink)? {
            stats.materials += 1;
            sink.material(stream, geometry)?;
        }
    }
    Ok(stats)
}

pub fn load_image_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let mut stats = MaterialWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Image {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        let _ = load_image_asset(stream, slot, &mut stats, sink)?;
    }
    Ok(stats)
}

pub fn load_phys_preset_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::PhysPreset {
            break;
        }
        stats.root_assets += 1;
        load_phys_preset_asset(stream, table.slot(index).unwrap(), &mut stats)?;
    }
    Ok(stats)
}

pub fn load_xanim_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<XAnimWalkStats> {
    load_xanim_run_with_sink(stream, table, start, &mut IgnoreMaterials)
}

pub fn load_xanim_run_with_sink(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XAnimWalkStats> {
    let mut stats = XAnimWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::XAnimParts {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(slot)? {
            let header = load_xanim(stream)?;
            sink.animation(stream, header)?;
            stats.animations += 1;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_xmodel_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::XModel {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        if load_xmodel_asset(stream, slot, &mut stats, sink)? {
            stats.models += 1;
        }
    }
    Ok(stats)
}

fn load_xmodel_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<bool> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (loaded, insert_slot) = stream.begin_body_with_insert(slot)?;
    if loaded {
        let geometry = load_xmodel(stream, stats, sink)?;
        sink.xmodel_asset(stream, slot, insert_slot, geometry)?;
    } else if let ZonePtr::Offset(target) = original {
        sink.xmodel_alias(slot, target)?;
    }
    stream.pop()?;
    Ok(loaded)
}

pub fn load_technique_set_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let mut stats = MaterialWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::TechniqueSet {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        let _ = load_technique_set_asset(stream, slot, &mut stats, sink)?;
    }
    Ok(stats)
}

pub fn load_sound_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<SoundWalkStats> {
    load_sound_run_with_sink(stream, table, start, &mut IgnoreMaterials)
}

pub fn load_sound_run_with_sink(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<SoundWalkStats> {
    let mut stats = SoundWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Sound {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(slot)? {
            load_snd_alias_list(stream, &mut stats, sink)?;
            stats.alias_lists += 1;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_raw_file_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn RawFileSink,
) -> StreamResult<RawFileWalkStats> {
    let mut stats = RawFileWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::RawFile {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(slot)? {
            let body = stream.alloc_load(4, RAW_FILE_SIZE)?;
            let compressed_bytes = stream.i32_at(body, 4)?.max(0) as usize;
            let logical_bytes = stream.i32_at(body, 8)?.max(0) as usize;
            let zlib_compressed = compressed_bytes != 0;
            let stored_bytes = if zlib_compressed {
                compressed_bytes
            } else {
                logical_bytes.saturating_add(1)
            };
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            let name = stream.follow_string(body, 0)?;
            let data = stream.plain_array(body, 12, 1, 1, stored_bytes)?;
            let geometry = RawFileGeometry {
                header: body,
                name,
                data,
                stored_bytes,
                logical_bytes,
                zlib_compressed,
            };
            sink.raw_file(stream, geometry)?;
            stream.pop()?;
            stats.raw_files += 1;
            stats.stored_bytes = stats.stored_bytes.saturating_add(stored_bytes);
            stats.logical_bytes = stats.logical_bytes.saturating_add(logical_bytes);
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_sound_curve_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<usize> {
    load_sound_curve_run_with_sink(stream, table, start, &mut IgnoreMaterials)
}

pub fn load_sound_curve_run_with_sink(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<usize> {
    let mut read = 0;
    let mut stats = SoundWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::SndVolumeFalloffCurve {
            break;
        }
        load_snd_curve_pointer(stream, table.slot(index).unwrap(), &mut stats, true, sink)?;
        read += 1;
    }
    Ok(read)
}

pub fn load_font_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let mut stats = MaterialWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Font {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, 24)?;
            let glyph_count = stream.u32_at(body, 8)? as usize;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            load_material_asset(stream, body.at(12), &mut stats, sink)?;
            load_material_asset(stream, body.at(16), &mut stats, sink)?;
            stream.plain_array(body, 20, 4, 24, glyph_count)?;
            sink.font(
                stream,
                FontGeometry {
                    header: body,
                    glyph_count,
                },
            )?;
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_light_def_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialWalkStats> {
    let mut stats = MaterialWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::LightDef {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, LIGHT_DEF_SIZE)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            load_image_asset(stream, body.at(4), &mut stats, sink)?;
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_fx_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Fx {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        let slot = table.slot(index).unwrap();
        let original = stream.ptr_at(slot, 0)?;
        let (following, insert) = stream.begin_body_with_insert(slot)?;
        if following {
            let geometry = load_fx_effect(stream, &mut stats, sink)?;
            sink.effect_asset(stream, slot, insert, geometry)?;
        } else if let ZonePtr::Offset(target) = original {
            sink.effect_alias(slot, target)?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_impact_fx_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::ImpactFx {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, 8)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            if stream.begin_body(body.at(4))? {
                let entries = stream.alloc_load(4, FX_IMPACT_ENTRY_COUNT * FX_IMPACT_ENTRY_SIZE)?;
                for entry_index in 0..FX_IMPACT_ENTRY_COUNT {
                    let entry = entries.at(entry_index * FX_IMPACT_ENTRY_SIZE);
                    for effect_index in 0..31 {
                        load_fx_effect_asset(stream, entry.at(effect_index * 4), &mut stats, sink)?;
                    }
                    for effect_index in 0..4 {
                        load_fx_effect_asset(
                            stream,
                            entry.at(124 + effect_index * 4),
                            &mut stats,
                            sink,
                        )?;
                    }
                }
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_snd_driver_globals_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<usize> {
    let mut read = 0;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::SndDriverGlobals {
            break;
        }
        read += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, SND_DRIVER_GLOBALS_SIZE)?;
            let count = |stream: &ZoneStream<'_>, field| -> StreamResult<usize> {
                Ok(stream.i32_at(body, field)?.max(0) as usize)
            };
            let presets = count(stream, 0x04)?;
            let adsr = count(stream, 0x10)?;
            let areas = count(stream, 0x1c)?;
            let weapons = count(stream, 0x18)?;
            let reverbs = count(stream, 0x20)?;
            let occlusion = count(stream, 0x34)?;
            let channels = count(stream, 0x3c)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            stream.follow_array(body, 0x08, 4, REVERB_PRESET_SIZE, presets)?;
            if let Some(names) = stream.follow_array(body, 0x0c, 4, 4, presets)? {
                for name in 0..presets {
                    stream.follow_string(names, name * 4)?;
                }
            }
            stream.follow_array(body, 0x14, 4, ADSR_SETTING_SIZE, adsr)?;
            stream.follow_array(
                body,
                0x24,
                2,
                WEAPON_AREA_MAPPING_SIZE,
                WEAPON_AREA_MAPPING_COUNT,
            )?;
            stream.follow_array(body, 0x28, 4, AREA_MAPPING_SIZE, areas)?;
            stream.follow_array(body, 0x2c, 1, WEAPON_MAPPING_SIZE, weapons)?;
            stream.follow_array(body, 0x30, 1, REVERB_NAME_SIZE, reverbs)?;
            if let Some(tables) =
                stream.follow_array(body, 0x38, 4, OCCLUSION_TABLE_SIZE, occlusion)?
            {
                for table in 0..occlusion {
                    let table = tables.at(table * OCCLUSION_TABLE_SIZE);
                    let entries = stream.i32_at(table, 4)?.max(0) as usize;
                    stream.follow_array(table, 8, 4, OCCLUSION_ENTRY_SIZE, entries)?;
                }
            }
            if let Some(list) =
                stream.follow_array(body, 0x40, 4, ENT_CHANNEL_INFO_SIZE, channels)?
            {
                for channel in 0..channels {
                    stream.follow_string(list, channel * ENT_CHANNEL_INFO_SIZE)?;
                }
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(read)
}

pub fn load_surface_fx_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::SurfaceFx {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, 8)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            if stream.begin_body(body.at(4))? {
                let entries = stream.alloc_load(4, FX_SURFACE_ENTRY_COUNT * SURF_TYPE_COUNT * 4)?;
                for effect_index in 0..FX_SURFACE_ENTRY_COUNT * SURF_TYPE_COUNT {
                    load_fx_effect_asset(stream, entries.at(effect_index * 4), &mut stats, sink)?;
                }
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_string_table_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<usize> {
    let mut read = 0;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::StringTable {
            break;
        }
        read += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, STRING_TABLE_SIZE)?;
            let columns = stream.i32_at(body, 4)?.max(0) as usize;
            let rows = stream.i32_at(body, 8)?.max(0) as usize;
            let cells = columns.saturating_mul(rows);
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            if let Some(array) = stream.follow_array(body, 12, 4, STRING_TABLE_CELL_SIZE, cells)? {
                for cell in 0..cells {
                    stream.follow_string(array, cell * STRING_TABLE_CELL_SIZE)?;
                }
            }
            sink.string_table(stream, body)?;
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(read)
}

/// A loaded StringTable's shape; [`StringTableView::cell`] reads its
/// row-major cells.
#[derive(Clone, Copy, Debug)]
pub struct StringTableView {
    header: Ptr,
    pub columns: usize,
    pub rows: usize,
}

impl StringTableView {
    pub fn read(stream: &ZoneStream<'_>, header: Ptr) -> StreamResult<Self> {
        Ok(Self {
            header,
            columns: stream.i32_at(header, 4)?.max(0) as usize,
            rows: stream.i32_at(header, 8)?.max(0) as usize,
        })
    }

    pub fn name<'a>(&self, stream: &'a ZoneStream<'_>) -> StreamResult<&'a str> {
        string_at(stream, self.header)
    }

    pub fn cell<'a>(
        &self,
        stream: &'a ZoneStream<'_>,
        row: usize,
        column: usize,
    ) -> StreamResult<&'a str> {
        let ZonePtr::Offset(array) = stream.ptr_at(self.header, 12)? else {
            return Ok("");
        };
        let index = row * self.columns + column;
        string_at(
            stream,
            stream
                .resolve_alias(array)
                .at(index * STRING_TABLE_CELL_SIZE),
        )
    }
}

fn string_at<'a>(stream: &'a ZoneStream<'_>, slot: Ptr) -> StreamResult<&'a str> {
    match stream.ptr_at(slot, 0)? {
        ZonePtr::Offset(pointer) => stream.cstr(stream.resolve_alias(pointer)),
        _ => Ok(""),
    }
}

pub fn load_weapon_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Weapon {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            load_weapon_complete_def(stream, &mut stats, sink)?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_vehicle_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelWalkStats> {
    let mut stats = XModelWalkStats::default();
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::Vehicle {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, VEHICLE_DEF_SIZE)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            stream.follow_string(body, 8)?;
            let physics = body.at(0xbc);
            stream.follow_string(physics, 4)?;
            load_phys_preset_asset(stream, physics.at(8), &mut stats)?;
            stream.follow_string(physics, 0xc)?;
            stream.follow_string(body, 0x1ac)?;
            load_weapon_complete_asset(stream, body.at(0x1b0), &mut stats, sink)?;
            load_snd_alias_custom(stream, body.at(0x1c8))?;
            load_snd_alias_custom(stream, body.at(0x1cc))?;
            // Four script strings at 0x1ec and the 31 sound handles at 0x270
            // are inline arrays inside VehicleDef, not pointer-owned arrays.
            for field in [0x1f4, 0x1f8, 0x204, 0x208] {
                load_weapon_material(stream, body.at(field), &mut stats, sink)?;
            }
            for field in [
                0x214, 0x218, 0x21c, 0x220, 0x228, 0x230, 0x234, 0x238, 0x23c, 0x244, 0x24c, 0x254,
                0x25c, 0x264,
            ] {
                load_snd_alias_custom(stream, body.at(field))?;
            }
            stream.follow_string(body, 0x26c)?;
            for sound_index in 0..31 {
                load_snd_alias_custom(stream, body.at(0x270 + sound_index * 4))?;
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(stats)
}

pub fn load_shock_file_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<usize> {
    let mut root_assets = 0;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::ShockFile {
            break;
        }
        root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, SHELLSHOCK_PARAMS_SIZE)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            for field in [0, 0x3c, 0x44, 0x48, 0x4c, 0x60] {
                stream.follow_string(body, field)?;
            }
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(root_assets)
}

pub fn load_volume_setting_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<usize> {
    let mut root_assets = 0;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::VolumeSetting {
            break;
        }
        root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let body = stream.alloc_load(4, AUDIO_VOLUME_SETTING_SIZE)?;
            stream.push(XFILE_BLOCK_VIRTUAL)?;
            stream.follow_string(body, 0)?;
            stream.pop()?;
        }
        stream.pop()?;
    }
    Ok(root_assets)
}

fn load_weapon_complete_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        load_weapon_complete_def(stream, stats, sink)?;
    }
    stream.pop()
}

fn load_weapon_complete_def(
    stream: &mut ZoneStream<'_>,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    let body = stream.alloc_load(4, crate::WEAPON_COMPLETE_SIZE)?;
    let first_graph_count = stream.u16_at(body, 0x68)? as usize;
    let second_graph_count = stream.u16_at(body, 0x6a)? as usize;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;
    let definition = if stream.begin_body(body.at(4))? {
        Some(load_weapon_def(
            stream,
            first_graph_count,
            second_graph_count,
            stats,
            sink,
        )?)
    } else {
        match stream.ptr_at(body, 4)? {
            ZonePtr::Offset(target) => Some(stream.resolve_alias(target)),
            _ => None,
        }
    };
    stream.follow_string(body, 8)?;
    load_plain_pointer_array(stream, body.at(0xc), 2, 32 * 2)?;
    load_string_pointer_array(stream, body.at(0x10), 47)?;
    stream.follow_string(body, 0x40)?;
    load_weapon_material(stream, body.at(0x4c), stats, sink)?;
    load_weapon_material(stream, body.at(0x50), stats, sink)?;
    load_plain_pointer_array(stream, body.at(0x6c), 4, first_graph_count * 8)?;
    load_plain_pointer_array(stream, body.at(0x70), 4, second_graph_count * 8)?;
    sink.weapon(
        stream,
        crate::WeaponGeometry {
            header: body,
            definition,
        },
    )?;
    stream.pop()
}

fn load_weapon_def(
    stream: &mut ZoneStream<'_>,
    first_graph_count: usize,
    second_graph_count: usize,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<Ptr> {
    let body = stream.alloc_load(4, crate::WEAPON_DEFINITION_SIZE)?;
    stream.follow_string(body, 0)?;
    load_xmodel_pointer_array(stream, body.at(4), 16, stats, sink)?;
    load_weapon_xmodel(stream, body.at(8), stats, sink)?;
    load_string_pointer_array(stream, body.at(0xc), 47)?;
    load_string_pointer_array(stream, body.at(0x10), 47)?;
    stream.follow_string(body, 0x14)?;
    for field in [0x18, 0x1c, 0x20, 0x24] {
        load_plain_pointer_array(stream, body.at(field), 2, 16 * 2)?;
    }
    for field in [0x48, 0x4c] {
        load_fx_effect_asset(stream, body.at(field), stats, sink)?;
    }
    for field in (0x50..=0x15c).step_by(4) {
        load_snd_alias_custom(stream, body.at(field))?;
    }
    if let Some(sounds) = load_weapon_pointer_array(stream, body.at(0x160), 31 * 4)? {
        for index in 0..31 {
            load_snd_alias_custom(stream, sounds.at(index * 4))?;
        }
    }
    for field in [0x164, 0x168, 0x16c, 0x170] {
        load_fx_effect_asset(stream, body.at(field), stats, sink)?;
    }
    for field in [0x174, 0x178, 0x17c, 0x180, 0x194, 0x198, 0x19c] {
        load_weapon_material(stream, body.at(field), stats, sink)?;
    }
    load_xmodel_pointer_array(stream, body.at(0x27c), 16, stats, sink)?;
    for field in [0x280, 0x284, 0x288, 0x28c] {
        load_weapon_xmodel(stream, body.at(field), stats, sink)?;
    }
    for field in [0x290, 0x298, 0x2a0] {
        load_weapon_material(stream, body.at(field), stats, sink)?;
    }
    for field in [0x2b0, 0x2b8, 0x2c8] {
        stream.follow_string(body, field)?;
    }
    for field in [0x3b8, 0x3bc, 0x3c0, 0x3c4] {
        load_weapon_material(stream, body.at(field), stats, sink)?;
    }
    load_phys_collmap_asset(stream, body.at(0x480), stats)?;
    load_weapon_xmodel(stream, body.at(0x4e4), stats, sink)?;
    for field in [0x4ec, 0x4f0] {
        load_fx_effect_asset(stream, body.at(field), stats, sink)?;
    }
    for field in [0x4f4, 0x4f8, 0x4fc, 0x500] {
        load_snd_alias_custom(stream, body.at(field))?;
    }
    load_plain_pointer_array(stream, body.at(0x51c), 4, 31 * 4)?;
    load_plain_pointer_array(stream, body.at(0x520), 4, 31 * 4)?;
    for field in [0x524, 0x528, 0x544] {
        load_fx_effect_asset(stream, body.at(field), stats, sink)?;
    }
    load_snd_alias_custom(stream, body.at(0x548))?;
    stream.follow_string(body, 0x5e4)?;
    // The named loader uses the complete definition's two graph counts here,
    // not the similarly named counts stored in the WeaponDef body.
    load_plain_pointer_array(stream, body.at(0x5ec), 4, first_graph_count * 8)?;
    stream.follow_string(body, 0x5e8)?;
    load_plain_pointer_array(stream, body.at(0x5f0), 4, second_graph_count * 8)?;
    for field in [0x644, 0x648, 0x668, 0x66c] {
        stream.follow_string(body, field)?;
    }
    load_plain_pointer_array(stream, body.at(0x6a0), 4, 0x50)?;
    stream.follow_string(body, 0x6a4)?;
    stream.follow_string(body, 0x6a8)?;
    load_tracer_asset(stream, body.at(0x6ac), stats, sink)?;
    load_laser_asset(stream, body.at(0x6b0), stats, sink)?;
    load_snd_alias_custom(stream, body.at(0x6cc))?;
    load_fx_effect_asset(stream, body.at(0x6d0), stats, sink)?;
    stream.follow_string(body, 0x6d4)?;
    load_snd_alias_custom(stream, body.at(0x6e8))?;
    for field in (0x6ec..=0x708).step_by(4) {
        load_snd_alias_custom(stream, body.at(field))?;
    }
    load_snd_alias_custom(stream, body.at(0x70c))?;
    load_snd_alias_custom(stream, body.at(0x710))?;
    Ok(body)
}

fn load_snd_alias_custom(stream: &mut ZoneStream<'_>, slot: Ptr) -> StreamResult<()> {
    if stream.u32_at(slot, 0)? == 0 {
        return Ok(());
    }
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    if stream.begin_body(slot)? {
        let name_pointer = stream.alloc_load(4, 4)?;
        stream.follow_string(name_pointer, 0)?;
        stream.fixup_slot(slot, name_pointer)?;
    }
    stream.pop()
}

fn load_string_pointer_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    count: usize,
) -> StreamResult<()> {
    if let Some(strings) = load_weapon_pointer_array(stream, slot, count * 4)? {
        for index in 0..count {
            stream.follow_string(strings.at(index * 4), 0)?;
        }
    }
    Ok(())
}

fn load_xmodel_pointer_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    count: usize,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if let Some(models) = load_weapon_pointer_array(stream, slot, count * 4)? {
        for index in 0..count {
            load_weapon_xmodel(stream, models.at(index * 4), stats, sink)?;
        }
    }
    Ok(())
}

fn load_weapon_pointer_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    bytes: usize,
) -> StreamResult<Option<Ptr>> {
    match stream.ptr_at(slot, 0)? {
        ZonePtr::Null | ZonePtr::Offset(_) => Ok(None),
        ZonePtr::Following | ZonePtr::Insert => load_plain_pointer_array(stream, slot, 4, bytes),
    }
}

fn load_weapon_xmodel(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if load_xmodel_asset(stream, slot, stats, sink)? {
        stats.models += 1;
    }
    Ok(())
}

fn load_weapon_material(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if let Some(material) = load_material_asset(stream, slot, &mut stats.nested_materials, sink)? {
        stats.nested_materials.materials += 1;
        sink.material(stream, material)?;
    }
    Ok(())
}

fn load_tracer_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (following, insert) = stream.begin_body_with_insert(slot)?;
    if following {
        let body = stream.alloc_load(4, TRACER_DEF_SIZE)?;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        load_weapon_material(stream, body.at(4), stats, sink)?;
        sink.tracer_asset(stream, slot, insert, body)?;
        stream.pop()?;
    } else if let ZonePtr::Offset(target) = original {
        sink.tracer_alias(slot, target)?;
    }
    stream.pop()
}

fn load_laser_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let body = stream.alloc_load(4, LASER_DEF_SIZE)?;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        load_weapon_material(stream, body.at(4), stats, sink)?;
        stream.pop()?;
    }
    stream.pop()
}

pub fn load_clipmap_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(ClipMapWalkStats, Option<ClipMapGeometry>)> {
    let mut stats = ClipMapWalkStats::default();
    let mut geometry = None;
    for index in start..table.count {
        if !matches!(
            table.kind(stream, index)?,
            AssetType::ClipMapMp | AssetType::ClipMapSp
        ) {
            break;
        }
        stats.root_assets += 1;
        let slot = table.slot(index).unwrap();
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(slot)? {
            geometry = Some(load_clipmap(stream, &mut stats, sink)?);
            stats.clip_maps += 1;
        }
        stream.pop()?;
    }
    Ok((stats, geometry))
}

pub fn load_comworld_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<(WorldWalkStats, Option<ComWorldGeometry>)> {
    let mut stats = WorldWalkStats::default();
    let mut geometry = None;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::ComWorld {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            geometry = Some(load_comworld(stream)?);
            stats.com_worlds += 1;
        }
        stream.pop()?;
    }
    Ok((stats, geometry))
}

pub fn load_gameworld_mp_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<(WorldWalkStats, Option<GameWorldMpGeometry>)> {
    let mut stats = WorldWalkStats::default();
    let mut geometry = None;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::GameWorldMp {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            geometry = Some(load_gameworld_mp(stream)?);
            stats.game_worlds_mp += 1;
        }
        stream.pop()?;
    }
    Ok((stats, geometry))
}

/// Campaign `GameWorldSp`: walked only so the stream lands past its path
/// nodes, vehicle tracks and glass; none of it reaches the runtime.
pub fn load_gameworld_sp_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
) -> StreamResult<(WorldWalkStats, Option<PathNodes>)> {
    let mut stats = WorldWalkStats::default();
    let mut path_nodes = None;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::GameWorldSp {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            let nodes = load_gameworld_sp(stream)?;
            stats.path_nodes += nodes.count;
            stats.game_worlds_sp += 1;
            path_nodes = Some(nodes);
        }
        stream.pop()?;
    }
    Ok((stats, path_nodes))
}

pub fn load_fxworld_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(WorldWalkStats, Option<FxWorldGeometry>)> {
    let mut stats = WorldWalkStats::default();
    let mut geometry = None;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::FxWorld {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            geometry = Some(load_fxworld(stream, &mut stats, sink)?);
            stats.fx_worlds += 1;
        }
        stream.pop()?;
    }
    Ok((stats, geometry))
}

pub fn load_gfxworld_run(
    stream: &mut ZoneStream<'_>,
    table: &StreamAssetTable,
    start: usize,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(WorldWalkStats, Option<GfxWorldGeometry>)> {
    let mut stats = WorldWalkStats::default();
    let mut geometry = None;
    for index in start..table.count {
        if table.kind(stream, index)? != AssetType::GfxWorld {
            break;
        }
        stats.root_assets += 1;
        stream.push(XFILE_BLOCK_TEMP)?;
        if stream.begin_body(table.slot(index).unwrap())? {
            geometry = Some(load_gfxworld(stream, &mut stats, sink)?);
            stats.gfx_worlds += 1;
        }
        stream.pop()?;
    }
    Ok((stats, geometry))
}

fn load_gfxworld(
    stream: &mut ZoneStream<'_>,
    stats: &mut WorldWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<GfxWorldGeometry> {
    let body = stream.alloc_load(4, GFX_WORLD_SIZE)?;
    let plane_count = stream.i32_at(body, 8)?.max(0) as usize;
    let node_count = stream.i32_at(body, 12)?.max(0) as usize;
    let surface_count = stream.u32_at(body, 16)? as usize;
    let sky_count = stream.i32_at(body, 20)?.max(0) as usize;
    let primary_light_count = stream.u32_at(body, 36)? as usize;
    let cell_count = stream.i32_at(body, 56)?.max(0) as usize;

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    stream.follow_string(body, 4)?;
    let skies = load_inline_array(stream, body.at(24), 4, sky_count * GFX_SKY_SIZE)
        .map_err(|_| crate::StreamError::Stage(1_900_000))?;
    if let Some(skies) = skies {
        for index in 0..sky_count {
            let sky = skies.at(index * GFX_SKY_SIZE);
            load_inline_array(
                stream,
                sky.at(4),
                4,
                stream.i32_at(sky, 0)?.max(0) as usize * 4,
            )
            .map_err(|_| crate::StreamError::Stage(1_901_000 + index as u32))?;
            load_image_asset(
                stream,
                sky.at(8),
                &mut stats.nested_assets.nested_materials,
                sink,
            )
            .map_err(|_| crate::StreamError::Stage(1_902_000 + index as u32))?;
        }
    }

    stream.follow_string(body, 28)?;
    let dpvs_planes = body.at(56);
    load_plain_pointer_array(stream, dpvs_planes.at(4), 4, plane_count * CPLANE_SIZE)
        .map_err(|_| crate::StreamError::Stage(1_910_000))?;
    load_inline_array(stream, dpvs_planes.at(8), 2, node_count * 2)
        .map_err(|_| crate::StreamError::Stage(1_910_001))?;
    load_runtime_array(stream, dpvs_planes.at(12), 4, cell_count * 512 * 4)
        .map_err(|_| crate::StreamError::Stage(1_910_002))?;

    let aabb_counts = load_inline_array(stream, body.at(72), 4, cell_count * 4)
        .map_err(|_| crate::StreamError::Stage(1_920_000))?;
    if let Some(trees) = load_inline_array(stream, body.at(76), 128, cell_count * 4)
        .map_err(|_| crate::StreamError::Stage(1_920_001))?
    {
        for index in 0..cell_count {
            let count = aabb_counts
                .map(|counts| stream.i32_at(counts, index * 4).unwrap_or(0).max(0) as usize)
                .unwrap_or(0);
            if let Some(nodes) =
                load_inline_array(stream, trees.at(index * 4), 4, count * GFX_AABB_TREE_SIZE)
                    .map_err(|_| crate::StreamError::Stage(1_921_000 + index as u32))?
            {
                for node_index in 0..count {
                    let node = nodes.at(node_index * GFX_AABB_TREE_SIZE);
                    load_plain_pointer_array(
                        stream,
                        node.at(32),
                        2,
                        stream.u16_at(node, 30)? as usize * 2,
                    )
                    .map_err(|_| crate::StreamError::Stage(1_922_000 + index as u32))?;
                }
            }
        }
    }

    if let Some(cells) = load_inline_array(stream, body.at(80), 4, cell_count * GFX_CELL_SIZE)
        .map_err(|_| crate::StreamError::Stage(1_930_000))?
    {
        for index in 0..cell_count {
            let cell = cells.at(index * GFX_CELL_SIZE);
            let portal_count = stream.i32_at(cell, 24)?.max(0) as usize;
            if let Some(portals) =
                load_inline_array(stream, cell.at(28), 4, portal_count * GFX_PORTAL_SIZE)
                    .map_err(|_| crate::StreamError::Stage(1_931_000 + index as u32))?
            {
                for portal_index in 0..portal_count {
                    let portal = portals.at(portal_index * GFX_PORTAL_SIZE);
                    load_inline_array(
                        stream,
                        portal.at(28),
                        4,
                        stream.u8_at(portal, 34)? as usize * 12,
                    )
                    .map_err(|_| crate::StreamError::Stage(1_932_000 + index as u32))?;
                }
            }
            load_inline_array(stream, cell.at(36), 1, stream.u8_at(cell, 32)? as usize)
                .map_err(|_| crate::StreamError::Stage(1_933_000 + index as u32))?;
        }
    }

    let (lightmap_count, lightmaps, vertex_count, vertices, index_count, indices) =
        load_gfxworld_draw(stream, body.at(84), stats, sink)
            .map_err(|_| crate::StreamError::Stage(2_000_000))?;
    load_gfx_light_grid(stream, body.at(260)).map_err(|_| crate::StreamError::Stage(2_100_000))?;
    let light_volume = crate::LightGridVolumeGeometry::read(stream, body.at(260))?;
    let model_count = stream.i32_at(body, 376)?.max(0) as usize;
    let models = load_inline_array(stream, body.at(380), 4, model_count * GFX_BRUSH_MODEL_SIZE)
        .map_err(|_| crate::StreamError::Stage(2_110_000))?;
    let material_memory_count = stream.i32_at(body, 412)?.max(0) as usize;
    if let Some(memories) = load_inline_array(
        stream,
        body.at(416),
        4,
        material_memory_count * MATERIAL_MEMORY_SIZE,
    )
    .map_err(|_| crate::StreamError::Stage(2_120_000))?
    {
        for index in 0..material_memory_count {
            load_fx_material(
                stream,
                memories.at(index * MATERIAL_MEMORY_SIZE),
                &mut stats.nested_assets,
                sink,
            )
            .map_err(|_| crate::StreamError::Stage(2_121_000 + index as u32))?;
        }
    }
    load_fx_material(stream, body.at(424), &mut stats.nested_assets, sink)
        .map_err(|_| crate::StreamError::Stage(2_130_000))?;
    load_fx_material(stream, body.at(428), &mut stats.nested_assets, sink)
        .map_err(|_| crate::StreamError::Stage(2_130_001))?;
    load_image_asset(
        stream,
        body.at(580),
        &mut stats.nested_assets.nested_materials,
        sink,
    )
    .map_err(|_| crate::StreamError::Stage(2_140_000))?;

    let dyn_dpvs = body.at(748);
    let dyn_model_count = stream.u32_at(dyn_dpvs, 8)? as usize;
    let dyn_brush_count = stream.u32_at(dyn_dpvs, 12)? as usize;
    let last_sun = stream.u32_at(body, 32)? as usize;
    let non_sun_lights = primary_light_count.saturating_sub(last_sun.saturating_add(1));
    for (slot, align, bytes) in [
        (body.at(584), 4, cell_count * cell_count.div_ceil(32) * 4),
        (body.at(588), 4, cell_count.div_ceil(32) * 4),
        (body.at(592), 4, dyn_model_count * 6),
        (body.at(596), 4, dyn_brush_count * 4),
        (body.at(600), 4, non_sun_lights * 8192 * 4),
        (body.at(604), 4, dyn_model_count * non_sun_lights * 4),
        (body.at(608), 4, dyn_brush_count * non_sun_lights * 4),
        (body.at(612), 1, dyn_model_count),
    ] {
        load_runtime_array(stream, slot, align, bytes)
            .map_err(|_| crate::StreamError::Stage(2_150_000))?;
    }

    if let Some(shadows) = load_inline_array(
        stream,
        body.at(616),
        4,
        primary_light_count * GFX_SHADOW_GEOMETRY_SIZE,
    )
    .map_err(|_| crate::StreamError::Stage(2_160_000))?
    {
        for index in 0..primary_light_count {
            let shadow = shadows.at(index * GFX_SHADOW_GEOMETRY_SIZE);
            load_plain_pointer_array(
                stream,
                shadow.at(4),
                2,
                stream.u16_at(shadow, 0)? as usize * 2,
            )
            .map_err(|_| crate::StreamError::Stage(2_161_000 + index as u32))?;
            load_plain_pointer_array(
                stream,
                shadow.at(8),
                2,
                stream.u16_at(shadow, 2)? as usize * 2,
            )
            .map_err(|_| crate::StreamError::Stage(2_162_000 + index as u32))?;
        }
    }
    if let Some(regions) = load_inline_array(
        stream,
        body.at(620),
        4,
        primary_light_count * GFX_LIGHT_REGION_SIZE,
    )
    .map_err(|_| crate::StreamError::Stage(2_170_000))?
    {
        for index in 0..primary_light_count {
            let region = regions.at(index * GFX_LIGHT_REGION_SIZE);
            let count = stream.u32_at(region, 0)? as usize;
            if let Some(hulls) = load_plain_pointer_array(
                stream,
                region.at(4),
                4,
                count * GFX_LIGHT_REGION_HULL_SIZE,
            )
            .map_err(|_| crate::StreamError::Stage(2_171_000 + index as u32))?
            {
                for hull_index in 0..count {
                    let hull = hulls.at(hull_index * GFX_LIGHT_REGION_HULL_SIZE);
                    load_plain_pointer_array(
                        stream,
                        hull.at(76),
                        4,
                        stream.u32_at(hull, 72)? as usize * 20,
                    )
                    .map_err(|_| crate::StreamError::Stage(2_172_000 + index as u32))?;
                }
            }
        }
    }

    let (static_model_count, static_model_instances, static_model_draw_instances, surfaces) =
        load_gfx_dpvs_static(stream, body.at(624), surface_count, stats, sink)
            .map_err(|_| crate::StreamError::Stage(2_200_000))?;
    load_gfx_dpvs_dynamic(stream, dyn_dpvs, cell_count)?;
    let hero_light_count = stream.u32_at(body, 800)? as usize;
    load_inline_array(
        stream,
        body.at(804),
        4,
        hero_light_count * GFX_HERO_ONLY_LIGHT_SIZE,
    )?;
    stream.pop()?;

    Ok(GfxWorldGeometry {
        light_volume,
        header: Some(body),
        name,
        bounds: [
            stream.u32_at(body, 384)?,
            stream.u32_at(body, 388)?,
            stream.u32_at(body, 392)?,
            stream.u32_at(body, 396)?,
            stream.u32_at(body, 400)?,
            stream.u32_at(body, 404)?,
        ],
        sort_key_distortion: stream.u32_at(body, 52)?,
        static_surface_count: stream.u32_at(body, 628)? as usize,
        sorted_surfaces: offset_pointer(stream, body.at(696)),
        surface_bounds: offset_pointer(stream, body.at(708)),
        camera_surface_ranges: [
            [stream.u32_at(body, 632)?, stream.u32_at(body, 636)?],
            [stream.u32_at(body, 640)?, stream.u32_at(body, 644)?],
            [stream.u32_at(body, 656)?, stream.u32_at(body, 660)?],
        ],
        plane_count,
        node_count,
        surface_count,
        sky_count,
        skies,
        cell_count,
        primary_light_count,
        sun_primary_light_count: last_sun.saturating_add(1),
        lightmap_count,
        lightmaps,
        vertex_count,
        vertex_layer_bytes: stream.u32_at(body, 180)? as usize,
        vertex_layer: offset_pointer(stream, body.at(184)),
        index_count,
        static_model_count,
        static_model_instances,
        static_model_draw_instances,
        model_count,
        models,
        hero_light_count,
        vertices,
        indices,
        surfaces,
    })
}

fn load_comworld(stream: &mut ZoneStream<'_>) -> StreamResult<ComWorldGeometry> {
    let body = stream.alloc_load(4, COM_WORLD_SIZE)?;
    let primary_light_count = stream.i32_at(body, 8)?.max(0) as usize;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    let primary_lights = load_inline_array(
        stream,
        body.at(12),
        4,
        primary_light_count * COM_PRIMARY_LIGHT_SIZE,
    )?;
    if let Some(lights) = primary_lights {
        for index in 0..primary_light_count {
            stream.follow_string(lights.at(index * COM_PRIMARY_LIGHT_SIZE), 68)?;
        }
    }
    stream.pop()?;
    Ok(ComWorldGeometry {
        header: Some(body),
        name,
        primary_light_count,
        primary_lights,
    })
}

fn load_gfxworld_draw(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    stats: &mut WorldWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(usize, Option<Ptr>, usize, Option<Ptr>, usize, Option<Ptr>)> {
    let probe_count = stream.i32_at(body, 0)?.max(0) as usize;
    if let Some(probes) = load_inline_array(stream, body.at(4), 4, probe_count * 4)? {
        for index in 0..probe_count {
            load_image_asset(
                stream,
                probes.at(index * 4),
                &mut stats.nested_assets.nested_materials,
                sink,
            )?;
        }
    }
    load_inline_array(stream, body.at(8), 4, probe_count * 12)?;
    load_runtime_array(stream, body.at(12), 4, probe_count * 52)?;

    let lightmap_count = stream.i32_at(body, 16)?.max(0) as usize;
    let lightmaps = load_inline_array(stream, body.at(20), 4, lightmap_count * 8)?;
    if let Some(lightmaps) = lightmaps {
        for index in 0..lightmap_count {
            let lightmap = lightmaps.at(index * 8);
            load_image_asset(
                stream,
                lightmap,
                &mut stats.nested_assets.nested_materials,
                sink,
            )?;
            load_image_asset(
                stream,
                lightmap.at(4),
                &mut stats.nested_assets.nested_materials,
                sink,
            )?;
        }
    }
    load_runtime_array(stream, body.at(24), 4, lightmap_count * 52)?;
    load_runtime_array(stream, body.at(28), 4, lightmap_count * 52)?;
    for field in [32, 36] {
        load_image_asset(
            stream,
            body.at(field),
            &mut stats.nested_assets.nested_materials,
            sink,
        )?;
    }
    load_image_asset(
        stream,
        body.at(40),
        &mut stats.nested_assets.nested_materials,
        sink,
    )?;

    let vertex_count = stream.u32_at(body, 56)? as usize;
    let vertices = load_inline_array(stream, body.at(60), 4, vertex_count * GFX_WORLD_VERTEX_SIZE)?;
    load_inline_array(stream, body.at(100), 1, stream.u32_at(body, 96)? as usize)?;
    let index_count = stream.u32_at(body, 136)? as usize;
    let indices = load_inline_array(stream, body.at(140), 2, index_count * 2)?;
    Ok((
        lightmap_count,
        lightmaps,
        vertex_count,
        vertices,
        index_count,
        indices,
    ))
}

fn load_gfx_light_grid(stream: &mut ZoneStream<'_>, body: Ptr) -> StreamResult<()> {
    let mins = [
        stream.u16_at(body, 8)?,
        stream.u16_at(body, 10)?,
        stream.u16_at(body, 12)?,
    ];
    let maxs = [
        stream.u16_at(body, 14)?,
        stream.u16_at(body, 16)?,
        stream.u16_at(body, 18)?,
    ];
    let row_axis = stream.u32_at(body, 20)? as usize;
    let row_count = mins
        .get(row_axis)
        .zip(maxs.get(row_axis))
        .map(|(min, max)| usize::from(*max).saturating_sub(usize::from(*min)) + 1)
        .unwrap_or(0);
    load_inline_array(stream, body.at(28), 2, row_count * 2)?;
    load_inline_array(stream, body.at(36), 1, stream.u32_at(body, 32)? as usize)?;
    load_inline_array(
        stream,
        body.at(44),
        4,
        stream.u32_at(body, 40)? as usize * 4,
    )?;
    load_inline_array(
        stream,
        body.at(52),
        4,
        stream.u32_at(body, 48)? as usize * GFX_LIGHT_GRID_COLOR_SIZE,
    )?;
    load_inline_array(
        stream,
        body.at(88),
        4,
        stream.u32_at(body, 84)? as usize * 4,
    )?;
    load_inline_array(
        stream,
        body.at(96),
        2,
        stream.u32_at(body, 92)? as usize * 4,
    )?;
    load_inline_array(stream, body.at(104), 4, stream.u32_at(body, 100)? as usize)?;
    load_inline_array(
        stream,
        body.at(112),
        4,
        stream.u32_at(body, 108)? as usize * DISK_GFX_LIGHT_GRID_SH_SIZE,
    )?;
    Ok(())
}

fn load_gfx_dpvs_static(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    surface_count: usize,
    stats: &mut WorldWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(usize, Option<Ptr>, Option<Ptr>, Option<Ptr>)> {
    let smodel_count = stream.u32_at(body, 0)? as usize;
    let static_surface_count = stream.u32_at(body, 4)? as usize;
    let surface_vis_count = stream.u32_at(body, 44)? as usize;
    for field in [48, 52, 56] {
        load_runtime_array(stream, body.at(field), 1, smodel_count)?;
    }
    for field in [60, 64, 68] {
        load_runtime_array(stream, body.at(field), 1, static_surface_count)?;
    }
    load_inline_array(stream, body.at(72), 2, static_surface_count * 2)?;
    let static_model_instances = load_inline_array(
        stream,
        body.at(76),
        4,
        smodel_count * GFX_STATIC_MODEL_INST_SIZE,
    )?;
    let surfaces = load_inline_array(stream, body.at(80), 4, surface_count * GFX_SURFACE_SIZE)?;
    if let Some(surfaces) = surfaces {
        for index in 0..surface_count {
            load_fx_material(
                stream,
                surfaces.at(index * GFX_SURFACE_SIZE + 16),
                &mut stats.nested_assets,
                sink,
            )?;
        }
    }
    load_inline_array(
        stream,
        body.at(84),
        4,
        surface_count * GFX_SURFACE_BOUNDS_SIZE,
    )?;
    let static_model_draw_instances = load_inline_array(
        stream,
        body.at(88),
        4,
        smodel_count * GFX_STATIC_MODEL_DRAW_INST_SIZE,
    )?;
    if let Some(instances) = static_model_draw_instances {
        for index in 0..smodel_count {
            if load_xmodel_asset(
                stream,
                instances.at(index * GFX_STATIC_MODEL_DRAW_INST_SIZE + 28),
                &mut stats.nested_assets,
                sink,
            )? {
                stats.nested_assets.models += 1;
            }
        }
    }
    load_runtime_array(stream, body.at(92), 8, surface_count * 8)?;
    load_runtime_array(stream, body.at(96), 128, surface_vis_count * 4)?;
    let light_count = stream.u32_at(body, 104)? as usize;
    load_inline_array(stream, body.at(108), 4, light_count * 8)?;
    let element_count = stream.u32_at(body, 112)? as usize;
    let caster_count = stream.u32_at(body, 116)? as usize;
    if let Some(casters) = load_inline_array(stream, body.at(120), 4, caster_count * 8)? {
        for index in 0..caster_count {
            let caster = casters.at(index * 8);
            load_inline_array(stream, caster, 4, element_count * 4)?;
            load_runtime_array(stream, caster.at(4), 128, element_count * 4)?;
        }
    }
    Ok((
        smodel_count,
        static_model_instances,
        static_model_draw_instances,
        surfaces,
    ))
}

fn load_gfx_dpvs_dynamic(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    cell_count: usize,
) -> StreamResult<()> {
    let word_counts = [
        stream.u32_at(body, 0)? as usize,
        stream.u32_at(body, 4)? as usize,
    ];
    for (index, count) in word_counts.into_iter().enumerate() {
        load_runtime_array(stream, body.at(16 + index * 4), 4, count * cell_count * 4)?;
    }
    // The retail loader walks visibility channels first, interleaving the two
    // word-count types: [type0-vis0, type1-vis0, type0-vis1, ...]. The order
    // matters because these are sequential runtime allocations.
    for (field, count) in [
        (0, word_counts[0]),
        (3, word_counts[1]),
        (1, word_counts[0]),
        (4, word_counts[1]),
        (2, word_counts[0]),
        (5, word_counts[1]),
    ] {
        load_runtime_array(stream, body.at(24 + field * 4), 16, 32 * count)?;
    }
    Ok(())
}

fn load_gameworld_mp(stream: &mut ZoneStream<'_>) -> StreamResult<GameWorldMpGeometry> {
    let body = stream.alloc_load(4, GAME_WORLD_MP_SIZE)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    let mut geometry = GameWorldMpGeometry {
        header: Some(body),
        name,
        ..GameWorldMpGeometry::default()
    };
    if stream.begin_body(body.at(4))? {
        let glass = stream.alloc_load(4, G_GLASS_DATA_SIZE)?;
        stream.fixup_slot(body.at(4), glass)?;
        let piece_count = stream.u32_at(glass, 4)? as usize;
        let name_count = stream.u32_at(glass, 12)? as usize;
        let pieces = load_inline_array(stream, glass, 4, piece_count * G_GLASS_PIECE_SIZE)?;
        let names = load_inline_array(stream, glass.at(16), 4, name_count * G_GLASS_NAME_SIZE)?;
        if let Some(names) = names {
            for index in 0..name_count {
                let glass_name = names.at(index * G_GLASS_NAME_SIZE);
                stream.follow_string(glass_name, 0)?;
                let index_count = stream.u16_at(glass_name, 6)? as usize;
                load_inline_array(stream, glass_name.at(8), 2, index_count * 2)?;
            }
        }
        geometry.glass_data = Some(glass);
        geometry.piece_count = piece_count;
        geometry.pieces = pieces;
        geometry.name_count = name_count;
        geometry.names = names;
    } else if let Some(glass) = offset_pointer(stream, body.at(4)) {
        geometry.glass_data = Some(glass);
        geometry.piece_count = stream.u32_at(glass, 4)? as usize;
        geometry.name_count = stream.u32_at(glass, 12)? as usize;
        geometry.pieces = offset_pointer(stream, glass);
        geometry.names = offset_pointer(stream, glass.at(16));
    }
    stream.pop()?;
    Ok(geometry)
}

/// `{ name; PathData path; VehicleTrack vehicleTrack; G_GlassData* }`.
fn load_gameworld_sp(stream: &mut ZoneStream<'_>) -> StreamResult<PathNodes> {
    let body = stream.alloc_load(4, GAME_WORLD_SP_SIZE)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;
    let nodes = load_path_data(stream, body.at(4))?;
    load_vehicle_track(stream, body.at(44))?;
    if stream.begin_body(body.at(52))? {
        let glass = stream.alloc_load(4, G_GLASS_DATA_SIZE)?;
        stream.fixup_slot(body.at(52), glass)?;
        let piece_count = stream.u32_at(glass, 4)? as usize;
        let name_count = stream.u32_at(glass, 12)? as usize;
        load_following(stream, glass, 4, piece_count * G_GLASS_PIECE_SIZE)?;
        if let Some(names) =
            load_following(stream, glass.at(16), 4, name_count * G_GLASS_NAME_SIZE)?
        {
            for index in 0..name_count {
                let glass_name = names.at(index * G_GLASS_NAME_SIZE);
                stream.follow_string(glass_name, 0)?;
                let index_count = stream.u16_at(glass_name, 6)? as usize;
                load_following(stream, glass_name.at(8), 2, index_count * 2)?;
            }
        }
    }
    stream.pop()?;
    Ok(nodes)
}

/// Node links and tree leaves follow their owners; base nodes live in the
/// runtime block. Script strings in the nodes are u16 indices.
fn load_path_data(stream: &mut ZoneStream<'_>, path: Ptr) -> StreamResult<PathNodes> {
    let node_count = stream.u32_at(path, 0)? as usize;
    let vis_bytes = stream.i32_at(path, 24)?.max(0) as usize;
    let tree_count = stream.i32_at(path, 32)?.max(0) as usize;
    let nodes = load_following(stream, path.at(4), 4, node_count * PATH_NODE_SIZE)?;
    if let Some(nodes) = nodes {
        for index in 0..node_count {
            let node = nodes.at(index * PATH_NODE_SIZE);
            let link_count = stream.u16_at(node, 56)? as usize;
            load_following(stream, node.at(60), 4, link_count * PATH_LINK_SIZE)?;
        }
    }
    load_runtime_array(stream, path.at(8), 16, node_count * PATH_BASENODE_SIZE)?;
    load_following(stream, path.at(16), 2, node_count * 2)?;
    load_following(stream, path.at(20), 2, node_count * 2)?;
    load_following(stream, path.at(28), 1, vis_bytes)?;
    if let Some(trees) = load_following(stream, path.at(36), 4, tree_count * PATHNODE_TREE_SIZE)? {
        for index in 0..tree_count {
            load_pathnode_tree(stream, trees.at(index * PATHNODE_TREE_SIZE))?;
        }
    }
    Ok(PathNodes {
        nodes,
        count: if nodes.is_some() { node_count } else { 0 },
    })
}

fn load_pathnode_tree(stream: &mut ZoneStream<'_>, tree: Ptr) -> StreamResult<()> {
    if stream.i32_at(tree, 0)? >= 0 {
        for child in [8, 12] {
            if let Some(child) = load_following(stream, tree.at(child), 4, PATHNODE_TREE_SIZE)? {
                load_pathnode_tree(stream, child)?;
            }
        }
    } else {
        let count = stream.i32_at(tree, 8)?.max(0) as usize;
        load_following(stream, tree.at(12), 2, count * 2)?;
    }
    Ok(())
}

fn load_vehicle_track(stream: &mut ZoneStream<'_>, track: Ptr) -> StreamResult<()> {
    let count = stream.u32_at(track, 4)? as usize;
    if let Some(segments) = load_following(stream, track, 4, count * VEHICLE_SEGMENT_SIZE)? {
        for index in 0..count {
            load_vehicle_segment(stream, segments.at(index * VEHICLE_SEGMENT_SIZE))?;
        }
    }
    Ok(())
}

fn load_vehicle_segment(stream: &mut ZoneStream<'_>, segment: Ptr) -> StreamResult<()> {
    stream.follow_string(segment, 0)?;
    let sector_count = stream.u32_at(segment, 8)? as usize;
    if let Some(sectors) =
        load_following(stream, segment.at(4), 4, sector_count * VEHICLE_SECTOR_SIZE)?
    {
        for index in 0..sector_count {
            let sector = sectors.at(index * VEHICLE_SECTOR_SIZE);
            let obstacle_count = stream.u32_at(sector, 56)? as usize;
            load_following(
                stream,
                sector.at(52),
                4,
                obstacle_count * VEHICLE_OBSTACLE_SIZE,
            )?;
        }
    }
    // Branch lists point at fellow segments, usually by offset.
    for (field, count_field) in [(12, 16), (20, 24)] {
        let count = stream.u32_at(segment, count_field)? as usize;
        if let Some(branches) = load_following(stream, segment.at(field), 4, count * 4)? {
            for index in 0..count {
                if let Some(target) =
                    load_following(stream, branches.at(index * 4), 4, VEHICLE_SEGMENT_SIZE)?
                {
                    load_vehicle_segment(stream, target)?;
                }
            }
        }
    }
    Ok(())
}

/// A following body at `slot`: `None` when the slot is null or an offset.
fn load_following(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> StreamResult<Option<Ptr>> {
    if !stream.begin_body(slot)? {
        return Ok(None);
    }
    let body = stream.alloc_load(align, bytes)?;
    stream.fixup_slot(slot, body)?;
    Ok(Some(body))
}

fn load_fxworld(
    stream: &mut ZoneStream<'_>,
    stats: &mut WorldWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<FxWorldGeometry> {
    let body = stream.alloc_load(4, FX_WORLD_SIZE)?;
    let glass = body.at(4);
    let def_count = stream.i32_at(glass, 8)?.max(0) as usize;
    let piece_limit = stream.i32_at(glass, 12)?.max(0) as usize;
    let piece_word_count = stream.i32_at(glass, 16)?.max(0) as usize;
    let init_piece_count = stream.i32_at(glass, 20)?.max(0) as usize;
    let cell_count = stream.i32_at(glass, 24)?.max(0) as usize;
    let geo_data_limit = stream.i32_at(glass, 36)?.max(0) as usize;
    let init_geo_data_count = stream.i32_at(glass, 44)?.max(0) as usize;

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    let defs = load_inline_array(stream, glass.at(48), 4, def_count * FX_GLASS_DEF_SIZE)?;
    if let Some(defs) = defs {
        for index in 0..def_count {
            let def = defs.at(index * FX_GLASS_DEF_SIZE);
            load_phys_preset_asset(stream, def.at(32), &mut stats.nested_assets)?;
            for field in [24, 28] {
                if let Some(material) = load_material_asset(
                    stream,
                    def.at(field),
                    &mut stats.nested_assets.nested_materials,
                    sink,
                )? {
                    stats.nested_assets.nested_materials.materials += 1;
                    sink.material(stream, material)?;
                }
            }
        }
    }
    let after_defs = stream.cursor();

    for (field, align, bytes) in [
        (52, 16, piece_limit * FX_GLASS_PIECE_PLACE_SIZE),
        (56, 4, piece_limit * FX_GLASS_PIECE_STATE_SIZE),
        (60, 4, piece_limit * FX_GLASS_PIECE_DYNAMICS_SIZE),
        (64, 4, geo_data_limit * FX_GLASS_GEOMETRY_DATA_SIZE),
        (68, 4, piece_word_count * 4),
        (72, 4, piece_word_count * cell_count * 4),
        (76, 16, piece_limit.div_ceil(16) * 16),
        (80, 4, piece_limit * 12),
        (84, 16, piece_limit.div_ceil(4) * 16),
    ] {
        load_runtime_array(stream, glass.at(field), align, bytes)?;
    }
    let init_piece_indices = load_inline_array(stream, glass.at(88), 2, init_piece_count * 2)?;
    let after_indices = stream.cursor();
    let init_piece_states = load_inline_array(
        stream,
        glass.at(92),
        16,
        init_piece_count * FX_GLASS_INIT_PIECE_STATE_SIZE,
    )?;
    let after_states = stream.cursor();
    let init_geo_data = load_inline_array(
        stream,
        glass.at(96),
        4,
        init_geo_data_count * FX_GLASS_GEOMETRY_DATA_SIZE,
    )?;
    let after_geo = stream.cursor();
    stream.pop()?;

    Ok(FxWorldGeometry {
        header: Some(body),
        name,
        def_count,
        defs,
        piece_limit,
        piece_word_count,
        init_piece_count,
        cell_count,
        geo_data_limit,
        init_geo_data_count,
        init_piece_indices,
        init_piece_states,
        init_geo_data,
        debug_cursors: [after_defs, after_indices, after_states, after_geo],
    })
}

fn load_clipmap(
    stream: &mut ZoneStream<'_>,
    stats: &mut ClipMapWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<ClipMapGeometry> {
    let body = stream.alloc_load(4, CLIP_MAP_SIZE)?;
    let plane_count = stream.i32_at(body, 8)?.max(0) as usize;
    let static_model_count = stream.u32_at(body, 16)? as usize;
    let material_count = stream.u32_at(body, 24)? as usize;
    let brush_side_count = stream.u32_at(body, 32)? as usize;
    let node_count = stream.u32_at(body, 48)? as usize;
    let leaf_count = stream.u32_at(body, 56)? as usize;
    let leafbrush_node_count = stream.u32_at(body, 64)? as usize;
    let leafbrush_count = stream.u32_at(body, 72)? as usize;
    let vert_count = stream.u32_at(body, 88)? as usize;
    let tri_count = stream.i32_at(body, 96)?.max(0) as usize;
    let partition_count = stream.i32_at(body, 116)?.max(0) as usize;
    let aabb_tree_count = stream.i32_at(body, 124)?.max(0) as usize;
    let cmodel_count = stream.u32_at(body, 132)? as usize;
    let brush_count = stream.u16_at(body, 140)? as usize;
    let dyn_ent_count = [
        stream.u16_at(body, 170)? as usize,
        stream.u16_at(body, 172)? as usize,
    ];

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    let planes = load_inline_array(stream, body.at(12), 4, plane_count * CPLANE_SIZE)?;
    let static_models = load_inline_array(
        stream,
        body.at(20),
        4,
        static_model_count * C_STATIC_MODEL_SIZE,
    )?;
    if let Some(models) = static_models {
        for index in 0..static_model_count {
            let slot = models.at(index * C_STATIC_MODEL_SIZE);
            if load_xmodel_asset(stream, slot, &mut stats.nested_models, sink)? {
                stats.nested_models.models += 1;
            }
        }
    }

    let materials = load_inline_array(stream, body.at(28), 4, material_count * CLIP_MATERIAL_SIZE)?;
    if let Some(materials) = materials {
        for index in 0..material_count {
            stream.follow_string(materials.at(index * CLIP_MATERIAL_SIZE), 0)?;
        }
    }

    let brush_sides =
        load_inline_array(stream, body.at(36), 4, brush_side_count * CBRUSH_SIDE_SIZE)?;
    if let Some(sides) = brush_sides {
        for index in 0..brush_side_count {
            load_plain_pointer_array(stream, sides.at(index * CBRUSH_SIDE_SIZE), 4, CPLANE_SIZE)
                .map_err(|_| crate::StreamError::Stage(100_000 + index as u32))?;
        }
    }
    load_inline_array(stream, body.at(44), 1, stream.u32_at(body, 40)? as usize)?;

    let nodes = load_inline_array(stream, body.at(52), 4, node_count * C_NODE_SIZE)?;
    if let Some(nodes) = nodes {
        for index in 0..node_count {
            load_plain_pointer_array(stream, nodes.at(index * C_NODE_SIZE), 4, CPLANE_SIZE)
                .map_err(|_| crate::StreamError::Stage(200_000 + index as u32))?;
        }
    }
    let leaves = load_inline_array(stream, body.at(60), 4, leaf_count * C_LEAF_SIZE)?;
    let leafbrushes = load_inline_array(stream, body.at(76), 2, leafbrush_count * 2)?;
    let leafbrush_nodes = load_inline_array(
        stream,
        body.at(68),
        4,
        leafbrush_node_count * C_LEAF_BRUSH_NODE_SIZE,
    )?;
    if let Some(nodes) = leafbrush_nodes {
        for index in 0..leafbrush_node_count {
            let node = nodes.at(index * C_LEAF_BRUSH_NODE_SIZE);
            let count = stream.i16_at(node, 2)?;
            if count > 0 {
                load_plain_pointer_array(stream, node.at(8), 2, count as usize * 2)
                    .map_err(|_| crate::StreamError::Stage(300_000 + index as u32))?;
            }
        }
    }
    load_inline_array(
        stream,
        body.at(84),
        4,
        stream.u32_at(body, 80)? as usize * 4,
    )?;
    let verts = load_inline_array(stream, body.at(92), 4, vert_count * 12)?;
    let tri_indices = load_inline_array(stream, body.at(100), 2, tri_count * 6)?;
    let tri_edge_is_walkable =
        load_inline_array(stream, body.at(104), 1, (tri_count * 3).div_ceil(32) * 4)?;
    load_inline_array(
        stream,
        body.at(112),
        4,
        stream.i32_at(body, 108)?.max(0) as usize * COLLISION_BORDER_SIZE,
    )?;

    let partitions = load_inline_array(
        stream,
        body.at(120),
        4,
        partition_count * COLLISION_PARTITION_SIZE,
    )?;
    if let Some(partitions) = partitions {
        for index in 0..partition_count {
            load_plain_pointer_array(
                stream,
                partitions.at(index * COLLISION_PARTITION_SIZE + 8),
                4,
                COLLISION_BORDER_SIZE,
            )
            .map_err(|_| crate::StreamError::Stage(400_000 + index as u32))?;
        }
    }
    let aabb_trees = load_inline_array(
        stream,
        body.at(128),
        16,
        aabb_tree_count * COLLISION_AABB_TREE_SIZE,
    )?;
    let cmodels = load_inline_array(stream, body.at(136), 4, cmodel_count * CMODEL_SIZE)?;

    let brushes = load_inline_array(stream, body.at(144), 128, brush_count * CBRUSH_SIZE)?;
    if let Some(brushes) = brushes {
        for index in 0..brush_count {
            let brush = brushes.at(index * CBRUSH_SIZE);
            load_plain_pointer_array(stream, brush.at(4), 4, CBRUSH_SIDE_SIZE)
                .map_err(|_| crate::StreamError::Stage(500_000 + index as u32))?;
            load_plain_pointer_array(stream, brush.at(8), 1, 1)
                .map_err(|_| crate::StreamError::Stage(600_000 + index as u32))?;
        }
    }
    let brush_bounds = load_inline_array(stream, body.at(148), 128, brush_count * BOUNDS_SIZE)?;
    let brush_contents = load_inline_array(stream, body.at(152), 4, brush_count * 4)?;

    load_inline_array(
        stream,
        body.at(164),
        4,
        stream.u16_at(body, 160)? as usize * SMODEL_AABB_NODE_SIZE,
    )
    .map_err(|_| crate::StreamError::Stage(700_000))?;
    let (entity_text, entity_text_len, triggers) =
        load_map_ents_pointer(stream, body.at(156), stats)
            .map_err(|_| crate::StreamError::Stage(800_000))?;

    for ty in 0..2 {
        load_dyn_entity_defs(
            stream,
            body.at(176 + ty * 4),
            dyn_ent_count[ty],
            stats,
            sink,
        )?;
    }
    for ty in 0..2 {
        load_runtime_array(
            stream,
            body.at(184 + ty * 4),
            4,
            dyn_ent_count[ty] * DYN_ENTITY_POSE_SIZE,
        )?;
        load_runtime_array(
            stream,
            body.at(192 + ty * 4),
            4,
            dyn_ent_count[ty] * DYN_ENTITY_CLIENT_SIZE,
        )?;
        load_runtime_array(
            stream,
            body.at(200 + ty * 4),
            4,
            dyn_ent_count[ty] * DYN_ENTITY_COLL_SIZE,
        )?;
    }
    stream.pop()?;

    Ok(ClipMapGeometry {
        header: Some(body),
        name,
        entity_text,
        entity_text_len,
        triggers,
        plane_count,
        planes,
        static_model_count,
        static_models,
        material_count,
        materials,
        brush_side_count,
        brush_sides,
        node_count,
        nodes,
        leaf_count,
        leaves,
        leafbrush_node_count,
        leafbrush_nodes,
        leafbrush_count,
        leafbrushes,
        vert_count,
        verts,
        tri_count,
        tri_indices,
        tri_edge_is_walkable,
        partition_count,
        partitions,
        aabb_tree_count,
        aabb_trees,
        cmodel_count,
        cmodels,
        brush_count,
        brushes,
        brush_bounds,
        brush_contents,
        dyn_ent_count,
    })
}

fn load_map_ents_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut ClipMapWalkStats,
) -> StreamResult<(Option<Ptr>, usize, MapTriggerArrays)> {
    let mut entities = (None, 0, MapTriggerArrays::default());
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let body = stream.alloc_load(4, MAP_ENTS_SIZE)?;
        let entity_chars = stream.i32_at(body, 8)?.max(0) as usize;
        let stage_count = stream.u8_at(body, 40)? as usize;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        let text = load_inline_array(stream, body.at(4), 1, entity_chars)?;
        let triggers = body.at(12);
        let model_count = stream.u32_at(triggers, 0)? as usize;
        let models =
            load_inline_array(stream, triggers.at(4), 4, model_count * TRIGGER_MODEL_SIZE)?;
        let hull_count = stream.u32_at(triggers, 8)? as usize;
        let hulls = load_inline_array(stream, triggers.at(12), 4, hull_count * TRIGGER_HULL_SIZE)?;
        let slab_count = stream.u32_at(triggers, 16)? as usize;
        let slabs = load_inline_array(stream, triggers.at(20), 4, slab_count * TRIGGER_SLAB_SIZE)?;
        entities = (
            text,
            entity_chars,
            MapTriggerArrays {
                model_count,
                models,
                hull_count,
                hulls,
                slab_count,
                slabs,
            },
        );
        if stream.begin_body(body.at(36))? {
            let stages = stream.alloc_load(4, stage_count * STAGE_SIZE)?;
            for index in 0..stage_count {
                stream.follow_string(stages.at(index * STAGE_SIZE), 0)?;
            }
        }
        stream.pop()?;
        stats.map_ents += 1;
    }
    stream.pop()?;
    Ok(entities)
}

fn load_dyn_entity_defs(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    count: usize,
    stats: &mut ClipMapWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if !stream.begin_body(slot)? {
        return Ok(());
    }
    let defs = stream.alloc_load(4, count * DYN_ENTITY_DEF_SIZE)?;
    for index in 0..count {
        let def = defs.at(index * DYN_ENTITY_DEF_SIZE);
        if load_xmodel_asset(stream, def.at(32), &mut stats.nested_models, sink)
            .map_err(|_| crate::StreamError::Stage(1_000_000 + index as u32))?
        {
            stats.nested_models.models += 1;
        }
        if load_fx_effect_asset(stream, def.at(40), &mut stats.nested_models, sink)? {
            stats.fresh_fx_handles += 1;
        }
        load_phys_preset_asset(stream, def.at(44), &mut stats.nested_models)
            .map_err(|_| crate::StreamError::Stage(1_200_000 + index as u32))?;
    }
    stats.dyn_entity_defs += count;
    Ok(())
}

fn load_fx_effect_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<bool> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (loaded, insert) = stream.begin_body_with_insert(slot)?;
    if loaded {
        let geometry = load_fx_effect(stream, stats, sink)?;
        sink.effect_asset(stream, slot, insert, geometry)?;
    } else if let ZonePtr::Offset(target) = original {
        sink.effect_alias(slot, target)?;
    }
    stream.pop()?;
    Ok(loaded)
}

fn load_fx_effect(
    stream: &mut ZoneStream<'_>,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<FxEffectGeometry> {
    let body = stream.alloc_load(4, FX_EFFECT_DEF_SIZE)?;
    let counts = [16, 20, 24].map(|o| stream.i32_at(body, o));
    let [Ok(looping), Ok(oneshot), Ok(emission)] = counts else {
        return Err(crate::StreamError::MissingGeometry);
    };
    if [looping, oneshot, emission].iter().any(|&v| v < 0) {
        return Err(crate::StreamError::MissingGeometry);
    }
    let counts = [looping, oneshot, emission].map(|v| v as usize);
    let count = counts
        .iter()
        .try_fold(0usize, |n, &v| n.checked_add(v))
        .filter(|&n| n <= 4096)
        .ok_or(crate::StreamError::MissingGeometry)?;
    let flags = stream.i32_at(body, 4)?;
    let looping_life = stream.i32_at(body, 12)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    let elements = load_inline_array(stream, body.at(28), 4, count * FX_ELEM_DEF_SIZE)?;
    if let Some(elements) = elements {
        for index in 0..count {
            load_fx_element(stream, elements.at(index * FX_ELEM_DEF_SIZE), stats, sink)?;
        }
    }
    let geometry = FxEffectGeometry {
        name,
        flags,
        looping_life,
        counts,
        elements,
    };
    sink.effect(stream, geometry)?;
    stream.pop()?;
    Ok(geometry)
}

fn load_fx_element(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    let element_type = stream.u8_at(body, 184)?;
    let visual_count = stream.u8_at(body, 185)? as usize;
    let velocity_count = stream.u8_at(body, 186)? as usize + 1;
    let visual_state_count = stream.u8_at(body, 187)? as usize + 1;
    load_inline_array(
        stream,
        body.at(188),
        4,
        velocity_count * FX_ELEM_VEL_STATE_SAMPLE_SIZE,
    )?;
    load_inline_array(
        stream,
        body.at(192),
        4,
        visual_state_count * FX_ELEM_VIS_STATE_SAMPLE_SIZE,
    )?;

    if element_type == FX_ELEM_DECAL {
        if let Some(visuals) = load_inline_array(
            stream,
            body.at(196),
            4,
            visual_count * FX_ELEM_MARK_VISUALS_SIZE,
        )? {
            for index in 0..visual_count {
                let visual = visuals.at(index * FX_ELEM_MARK_VISUALS_SIZE);
                load_fx_material(stream, visual, stats, sink)?;
                load_fx_material(stream, visual.at(4), stats, sink)?;
            }
        }
    } else if visual_count > 1 {
        if let Some(visuals) = load_inline_array(stream, body.at(196), 4, visual_count * 4)? {
            for index in 0..visual_count {
                load_fx_visual(stream, visuals.at(index * 4), element_type, stats, sink)?;
            }
        }
    } else {
        load_fx_visual(stream, body.at(196), element_type, stats, sink)?;
    }

    for field in [224, 228, 232] {
        stream.follow_string(body, field)?;
    }
    match element_type {
        FX_ELEM_TRAIL => {
            if stream.u32_at(body, 252)? != 0 {
                let trail = stream.alloc_load(4, FX_TRAIL_DEF_SIZE)?;
                stream.fixup_slot(body.at(252), trail)?;
                load_inline_array(
                    stream,
                    trail.at(24),
                    4,
                    stream.i32_at(trail, 20)?.max(0) as usize * FX_TRAIL_VERTEX_SIZE,
                )?;
                load_inline_array(
                    stream,
                    trail.at(32),
                    2,
                    stream.i32_at(trail, 28)?.max(0) as usize * 2,
                )?;
            }
        }
        FX_ELEM_SPARK_FOUNTAIN => {
            if stream.u32_at(body, 252)? != 0 {
                let extended = stream.alloc_load(4, FX_SPARK_FOUNTAIN_DEF_SIZE)?;
                stream.fixup_slot(body.at(252), extended)?;
            }
        }
        _ => {
            if stream.u32_at(body, 252)? != 0 {
                let extended = stream.alloc_load(1, 1)?;
                stream.fixup_slot(body.at(252), extended)?;
            }
        }
    }
    Ok(())
}

fn load_fx_visual(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    element_type: u8,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if matches!(
        element_type,
        0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | FX_ELEM_SPARK_FOUNTAIN
    ) {
        load_fx_material(stream, slot, stats, sink)
    } else if element_type == FX_ELEM_MODEL {
        if load_xmodel_asset(stream, slot, stats, sink)? {
            stats.models += 1;
        }
        Ok(())
    } else if element_type == FX_ELEM_RUNNER || element_type == FX_ELEM_SOUND {
        stream.follow_string(slot, 0).map(|_| ())
    } else if matches!(element_type, 10 | 11) {
        Ok(())
    } else {
        Ok(())
    }
}

fn load_fx_material(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if let Some(material) = load_material_asset(stream, slot, &mut stats.nested_materials, sink)? {
        stats.nested_materials.materials += 1;
        sink.material(stream, material)?;
    }
    Ok(())
}

fn load_runtime_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> StreamResult<()> {
    if stream.begin_body(slot)? {
        stream.push(XFILE_BLOCK_RUNTIME)?;
        stream.alloc_load(align, bytes)?;
        stream.pop()?;
    }
    Ok(())
}

fn load_snd_alias_list(
    stream: &mut ZoneStream<'_>,
    stats: &mut SoundWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    let body = stream.alloc_load(4, SND_ALIAS_LIST_SIZE)?;
    let count = stream.i32_at(body, 8)?.max(0) as usize;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;
    if stream.begin_body(body.at(4))? {
        let aliases = stream.alloc_load(4, SND_ALIAS_SIZE.saturating_mul(count))?;
        for index in 0..count {
            load_snd_alias(stream, aliases.at(index * SND_ALIAS_SIZE), stats, sink)?;
        }
        stats.aliases += count;
    }
    stream.pop()
}

fn load_snd_alias(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    stats: &mut SoundWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    for field in [0, 4, 8, 12, 16] {
        stream.follow_string(body, field)?;
    }
    load_sound_file_pointer(stream, body.at(20), body, stats, sink)?;
    load_snd_curve_pointer(stream, body.at(80), stats, true, sink)?;
    load_snd_curve_pointer(stream, body.at(84), stats, false, sink)?;

    if stream.begin_body(body.at(100))? {
        let speaker_map = stream.alloc_load(4, SPEAKER_MAP_SIZE)?;
        stream.follow_string(speaker_map, 4)?;
        stats.speaker_maps += 1;
    }
    if stream.begin_body(body.at(112))? {
        let duck_map = stream.alloc_load(4, SND_DUCK_MAP_SIZE)?;
        stream.follow_string(duck_map, 0)?;
        stats.duck_maps += 1;
    }
    sink.sound_alias(stream, body)?;
    Ok(())
}

fn load_sound_file_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    alias: Ptr,
    stats: &mut SoundWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let body = stream.alloc_load(4, SOUND_FILE_SIZE)?;
        load_sound_file(stream, body, alias, stats, sink)?;
        stats.sound_files += 1;
    }
    stream.pop()
}

fn load_sound_file(
    stream: &mut ZoneStream<'_>,
    body: Ptr,
    alias: Ptr,
    stats: &mut SoundWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    match stream.u8_at(body, 0)? {
        1 | 3 => load_loaded_sound_pointer(stream, body.at(4), alias, body, stats, sink)?,
        2 => {
            load_streamed_sound(stream, body.at(4))?;
            stats.streamed_sounds += 1;
        }
        _ => {}
    }
    stream.pop()
}

fn load_loaded_sound_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    alias: Ptr,
    file: Ptr,
    stats: &mut SoundWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let loaded = load_loaded_sound(stream)?;
        sink.loaded_sound(stream, alias, file, loaded)?;
        stats.loaded_sounds += 1;
    }
    stream.pop()
}

fn load_loaded_sound(stream: &mut ZoneStream<'_>) -> StreamResult<Ptr> {
    let body = stream.alloc_load(4, LOADED_SOUND_SIZE)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;

    let audio = body.at(4);
    if stream.u32_at(audio, 0)? != 0 {
        let bytes = stream.u32_at(audio, 4)? as usize;
        stream.push(XFILE_BLOCK_LARGE)?;
        let data = stream.alloc_load(2048, bytes)?;
        stream.fixup_slot(audio, data)?;
        stream.pop()?;
    }

    let seek_table = body.at(64);
    if stream.u32_at(seek_table, 0)? != 0 {
        let bytes = (stream.u32_at(seek_table, 4)? as usize) & !3;
        let data = stream.alloc_load(4, bytes)?;
        stream.fixup_slot(seek_table, data)?;
    }
    load_stream_filename(stream, body.at(88))?;
    stream.pop()?;
    Ok(body)
}

fn load_streamed_sound(stream: &mut ZoneStream<'_>, body: Ptr) -> StreamResult<()> {
    let _ = STREAMED_SOUND_SIZE;
    load_stream_filename(stream, body)
}

fn load_stream_filename(stream: &mut ZoneStream<'_>, body: Ptr) -> StreamResult<()> {
    if stream.u32_at(body, 0)? == 0 {
        stream.follow_string(body, 4)?;
        stream.follow_string(body, 8)?;
    }
    Ok(())
}

fn load_snd_curve_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut SoundWalkStats,
    volume: bool,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (following, insert) = stream.begin_body_with_insert(slot)?;
    if following {
        let body = stream.alloc_load(4, SND_CURVE_SIZE)?;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        stream.pop()?;
        if volume {
            stats.volume_curves += 1;
            sink.sound_curve_asset(stream, slot, insert, body)?;
        } else {
            stats.lpf_curves += 1;
        }
    } else if volume && let ZonePtr::Offset(target) = original {
        sink.sound_curve_alias(slot, target)?;
    }
    stream.pop()
}

fn load_material_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<Option<MaterialGeometry>> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (following, insert_slot) = stream.begin_body_with_insert(slot)?;
    let result = if following {
        let geometry = load_material(stream, stats, sink)?;
        sink.material_asset(stream, slot, insert_slot, geometry)?;
        Some(geometry)
    } else {
        if let ZonePtr::Offset(target) = original {
            sink.material_alias(slot, target)?;
        }
        None
    };
    stream.pop()?;
    Ok(result)
}

fn load_material(
    stream: &mut ZoneStream<'_>,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<MaterialGeometry> {
    let header = stream.alloc_load(4, MATERIAL_SIZE)?;
    let values = MaterialValues::read(stream, header)?;
    let texture_count = usize::from(values.texture_count);
    let constant_count = usize::from(values.constant_count);
    let state_bits_count = usize::from(values.state_bits_count);
    let layer_count = usize::from(values.layer_count);

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(header, 0)?;
    let technique_set = load_technique_set_asset(stream, header.at(92), stats, sink)?;

    let textures = if stream.begin_body(header.at(96))? {
        let textures = stream.alloc_load(4, MATERIAL_TEXTURE_SIZE * texture_count)?;
        for index in 0..texture_count {
            load_material_texture(
                stream,
                textures.at(index * MATERIAL_TEXTURE_SIZE),
                stats,
                sink,
            )?;
        }
        Some(textures)
    } else {
        offset_pointer(stream, header.at(96))
    };

    let constants = load_plain_pointer_array(
        stream,
        header.at(100),
        16,
        MATERIAL_CONSTANT_SIZE * constant_count,
    )?;
    let state_bits = load_plain_pointer_array(
        stream,
        header.at(104),
        4,
        MATERIAL_STATE_BITS_SIZE * state_bits_count,
    )?;
    let sub_materials = if stream.begin_body(header.at(108))? {
        let sub_materials = stream.alloc_load(4, layer_count * 4)?;
        stream.fixup_slot(header.at(108), sub_materials)?;
        for index in 0..layer_count {
            stream.follow_string(sub_materials.at(index * 4), 0)?;
        }
        Some(sub_materials)
    } else {
        offset_pointer(stream, header.at(108))
    };
    stream.pop()?;

    Ok(MaterialGeometry {
        header: Some(header),
        values,
        name,
        technique_set,
        textures,
        texture_count,
        constants,
        constant_count,
        state_bits,
        state_bits_count,
        sub_materials,
    })
}

fn load_material_texture(
    stream: &mut ZoneStream<'_>,
    texture: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if stream.u8_at(texture, 7)? == 11 {
        load_water_pointer(stream, texture.at(8), stats, sink)?;
        sink.material_texture(stream, texture, None)
    } else {
        let image = load_image_asset(stream, texture.at(8), stats, sink)?;
        sink.material_texture(stream, texture, image)
    }
}

fn load_technique_set_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<Option<Ptr>> {
    let existing = offset_pointer(stream, slot);
    let original = stream.ptr_at(slot, 0)?;
    stream.push(XFILE_BLOCK_TEMP)?;
    let (following, insert_slot) = stream.begin_body_with_insert(slot)?;
    let result = if following {
        let body = load_technique_set(stream, stats, sink)?;
        sink.technique_set_asset(stream, slot, insert_slot, body)?;
        stats.technique_sets += 1;
        Some(body)
    } else {
        if let ZonePtr::Offset(target) = original {
            sink.technique_set_alias(slot, target)?;
        }
        existing
    };
    stream.pop()?;
    Ok(result)
}

fn load_technique_set(
    stream: &mut ZoneStream<'_>,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<Ptr> {
    let body = stream.alloc_load(4, TECHNIQUE_SET_SIZE)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;
    for index in 0..TECHNIQUE_SLOT_COUNT {
        load_technique_pointer(stream, body.at(12 + index * 4), stats, sink)?;
    }
    stream.pop()?;
    Ok(body)
}

fn load_technique_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if !stream.begin_body(slot)? {
        return Ok(());
    }
    let body = stream.alloc_load(4, TECHNIQUE_HEAD_SIZE)?;
    stream.fixup_slot(slot, body)?;
    let pass_count = stream.u16_at(body, 6)? as usize;
    let passes = stream.alloc_load(1, MATERIAL_PASS_SIZE * pass_count)?;
    for index in 0..pass_count {
        load_material_pass(stream, passes.at(index * MATERIAL_PASS_SIZE), stats, sink)?;
    }
    stream.follow_string(body, 0)?;
    stats.techniques += 1;
    stats.passes += pass_count;
    Ok(())
}

fn load_material_pass(
    stream: &mut ZoneStream<'_>,
    pass: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if stream.ptr_at(pass, 0)? == ZonePtr::Insert {
        return Err(crate::StreamError::InvalidPointer {
            table: "vertex declaration",
            value: ZonePtr::Insert,
        });
    }
    if stream.begin_body(pass)? {
        let body = stream.alloc_load(4, VERTEX_DECL_SIZE)?;
        stream.fixup_slot(pass, body)?;
    }
    for index in 0..VERTEX_VARIANT_COUNT {
        load_vertex_shader_pointer(stream, pass.at(4 + index * 4), stats, sink)?;
    }
    load_vertex_shader_pointer(stream, pass.at(72), stats, sink)?;
    load_pixel_shader_pointer(stream, pass.at(76), stats, sink)?;

    let argument_count = stream.u8_at(pass, 80)? as usize
        + stream.u8_at(pass, 81)? as usize
        + stream.u8_at(pass, 82)? as usize;
    if let Some(arguments) = load_inline_array(
        stream,
        pass.at(88),
        4,
        SHADER_ARGUMENT_SIZE * argument_count,
    )? {
        for index in 0..argument_count {
            let argument = arguments.at(index * SHADER_ARGUMENT_SIZE);
            if matches!(stream.u8_at(argument, 0)?, 1 | 7) {
                load_plain_pointer_array(stream, argument.at(4), 4, 16)?;
            }
        }
    }
    Ok(())
}

fn load_vertex_shader_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    let original = stream.ptr_at(slot, 0)?;
    if original == ZonePtr::Insert {
        return Err(crate::StreamError::InvalidPointer {
            table: "vertex shader",
            value: original,
        });
    }
    if stream.begin_body(slot)? {
        let geometry = load_shader(stream)?;
        stream.fixup_slot(slot, geometry.header)?;
        sink.shader_asset(stream, ShaderStage::Vertex, slot, None, geometry)?;
        stats.vertex_shaders += 1;
    } else if let ZonePtr::Offset(target) = original {
        sink.shader_alias(ShaderStage::Vertex, slot, target)?;
    }
    Ok(())
}

fn load_pixel_shader_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (following, insert_slot) = stream.begin_body_with_insert(slot)?;
    if following {
        let geometry = load_shader(stream)?;
        stream.fixup_slot(slot, geometry.header)?;
        sink.shader_asset(stream, ShaderStage::Pixel, slot, insert_slot, geometry)?;
        stats.pixel_shaders += 1;
    } else if let ZonePtr::Offset(target) = original {
        sink.shader_alias(ShaderStage::Pixel, slot, target)?;
    }
    stream.pop()
}

fn load_shader(stream: &mut ZoneStream<'_>) -> StreamResult<ShaderGeometry> {
    let shader = stream.alloc_load(4, SHADER_SIZE)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream
        .follow_string(shader, 0)?
        .ok_or(crate::StreamError::MissingGeometry)?;
    let definition = shader.at(4);
    let cached_bytes = stream.u16_at(definition, 8)?;
    let physical_bytes = stream.u16_at(definition, 10)?;
    stream.push(XFILE_BLOCK_PHYSICAL)?;
    let mut physical = None;
    if stream.u32_at(definition, 4)? != 0 {
        let bytes = stream.u16_at(definition, 10)? as usize;
        let body = stream.alloc_load(32, bytes)?;
        stream.fixup_slot(definition.at(4), body)?;
        physical = Some(body);
    }
    stream.pop()?;
    let mut cached = None;
    if stream.u32_at(definition, 0)? != 0 {
        let bytes = stream.u16_at(definition, 8)? as usize;
        let body = stream.alloc_load(4, bytes)?;
        stream.fixup_slot(definition, body)?;
        cached = Some(body);
    }
    stream.pop()?;
    Ok(ShaderGeometry {
        header: shader,
        name,
        cached,
        physical,
        cached_bytes,
        physical_bytes,
    })
}

fn load_image_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<Option<ImageGeometry>> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (following, insert_slot) = stream.begin_body_with_insert(slot)?;
    let result = if following {
        let image = load_image(stream)?;
        stats.images += 1;
        sink.image(stream, image)?;
        sink.image_asset(stream, slot, insert_slot, image)?;
        Some(image)
    } else {
        if let ZonePtr::Offset(target) = original {
            sink.image_alias(slot, target)?;
        }
        None
    };
    stream.pop()?;
    Ok(result)
}

fn load_image(stream: &mut ZoneStream<'_>) -> StreamResult<ImageGeometry> {
    let header = stream.alloc_load(4, IMAGE_SIZE)?;
    let semantic = stream.u8_at(header, 57)?;
    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(header, 108)?;
    let pixel_bytes = stream.u32_at(header, 60)? as usize;
    let pixel_block = if semantic == 11 {
        XFILE_BLOCK_RUNTIME
    } else {
        XFILE_BLOCK_PHYSICAL
    };
    stream.push(pixel_block)?;
    let pixels = if stream.u32_at(header, 72)? != 0 {
        let body = stream.alloc_load(4096, pixel_bytes)?;
        stream.fixup_slot(header.at(72), body)?;
        Some(body)
    } else {
        None
    };
    stream.pop()?;
    stream.pop()?;
    let mut streams = [ImageStreamGeometry::default(); 4];
    for (index, output) in streams.iter_mut().enumerate() {
        let stream_data = header.at(76 + index * 8);
        let packed_size = stream.u32_at(stream_data, 4)?;
        *output = ImageStreamGeometry {
            width: stream.u16_at(stream_data, 0)?,
            height: stream.u16_at(stream_data, 2)?,
            packed_size,
            pixel_bytes: (packed_size & 0x00ff_ffff) as usize,
        };
    }
    Ok(ImageGeometry {
        header,
        name,
        format: stream.u32_at(header, 52)?,
        map_type: stream.u8_at(header, 56)?,
        semantic,
        category: stream.u8_at(header, 58)?,
        width: stream.u16_at(header, 64)?,
        height: stream.u16_at(header, 66)?,
        depth: stream.u16_at(header, 68)?,
        level_count: stream.u8_at(header, 70)?,
        pixels,
        pixel_bytes,
        streams,
    })
}

fn load_water_pointer(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut MaterialWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<()> {
    if !stream.begin_body(slot)? {
        return Ok(());
    }
    let water = stream.alloc_load(4, WATER_SIZE)?;
    let count = (stream.i32_at(water, 16)?.max(0) as usize)
        .saturating_mul(stream.i32_at(water, 20)?.max(0) as usize);
    for field in [4, 8, 12] {
        load_plain_pointer_array(stream, water.at(field), 4, count.saturating_mul(4))?;
    }
    let _ = load_image_asset(stream, water.at(68), stats, sink)?;
    stats.waters += 1;
    Ok(())
}

fn load_plain_pointer_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> StreamResult<Option<Ptr>> {
    match stream.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(pointer) => Ok(Some(stream.resolve_alias(pointer))),
        ZonePtr::Following | ZonePtr::Insert => {
            stream.begin_body(slot)?;
            let body = stream.alloc_load(align, bytes)?;
            stream.fixup_slot(slot, body)?;
            Ok(Some(body))
        }
    }
}

fn load_inline_array(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    align: usize,
    bytes: usize,
) -> StreamResult<Option<Ptr>> {
    if stream.u32_at(slot, 0)? == 0 {
        return Ok(None);
    }
    let body = stream.alloc_load(align, bytes)?;
    stream.fixup_slot(slot, body)?;
    Ok(Some(body))
}

fn load_xanim(stream: &mut ZoneStream<'_>) -> StreamResult<Ptr> {
    let body = stream.alloc_load(4, XANIM_PARTS_SIZE)?;
    let data_byte_count = stream.u16_at(body, 4)? as usize;
    let data_short_count = stream.u16_at(body, 6)? as usize;
    let data_int_count = stream.u16_at(body, 8)? as usize;
    let random_data_byte_count = stream.u16_at(body, 10)? as usize;
    let random_data_int_count = stream.u16_at(body, 12)? as usize;
    let numframes = stream.u16_at(body, 14)?;
    let name_count = stream.u8_at(body, 28)? as usize;
    let notify_count = stream.u8_at(body, 29)? as usize;
    let random_data_short_count = stream.u32_at(body, 32)? as usize;
    let index_count = stream.u32_at(body, 36)? as usize;

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    stream.follow_string(body, 0)?;
    load_plain_pointer_array(stream, body.at(48), 2, name_count * 2)?;
    load_plain_pointer_array(stream, body.at(80), 4, XANIM_NOTIFY_SIZE * notify_count)?;
    if stream.begin_body(body.at(84))? {
        load_xanim_delta_part(stream, numframes)?;
    }
    load_plain_pointer_array(stream, body.at(52), 1, data_byte_count)?;
    load_plain_pointer_array(stream, body.at(56), 2, data_short_count * 2)?;
    load_plain_pointer_array(stream, body.at(60), 4, data_int_count * 4)?;
    load_plain_pointer_array(stream, body.at(64), 2, random_data_short_count * 2)?;
    load_plain_pointer_array(stream, body.at(68), 1, random_data_byte_count)?;
    load_plain_pointer_array(stream, body.at(72), 4, random_data_int_count * 4)?;
    let (index_align, index_width) = if numframes < 256 { (1, 1) } else { (2, 2) };
    load_plain_pointer_array(stream, body.at(76), index_align, index_width * index_count)?;
    stream.pop()?;
    Ok(body)
}

fn load_xanim_delta_part(stream: &mut ZoneStream<'_>, numframes: u16) -> StreamResult<()> {
    let body = stream.alloc_load(4, XANIM_DELTA_PART_SIZE)?;
    if stream.begin_body(body)? {
        load_xanim_trans(stream, numframes)?;
    }
    if stream.begin_body(body.at(4))? {
        load_xanim_quat(stream, numframes, 4)?;
    }
    if stream.begin_body(body.at(8))? {
        load_xanim_quat(stream, numframes, 8)?;
    }
    Ok(())
}

fn load_xanim_trans(stream: &mut ZoneStream<'_>, numframes: u16) -> StreamResult<()> {
    let head = stream.alloc_load(4, 4)?;
    let size = stream.u16_at(head, 0)? as usize;
    let small = stream.u8_at(head, 2)? != 0;
    if size == 0 {
        stream.alloc_load(4, 12)?;
        return Ok(());
    }
    let count = size + 1;
    let frames = stream.alloc_load(4, 28)?;
    load_dynamic_indices(stream, numframes, count)?;
    if stream.begin_body(frames.at(24))? {
        let bytes = if small { 3 * count } else { 6 * count };
        stream.alloc_load(if small { 1 } else { 4 }, bytes)?;
    }
    Ok(())
}

fn load_xanim_quat(
    stream: &mut ZoneStream<'_>,
    numframes: u16,
    bytes_per_frame: usize,
) -> StreamResult<()> {
    let head = stream.alloc_load(4, 4)?;
    let size = stream.u16_at(head, 0)? as usize;
    if size == 0 {
        stream.alloc_load(2, bytes_per_frame)?;
        return Ok(());
    }
    let count = size + 1;
    let frames = stream.alloc_load(4, 4)?;
    load_dynamic_indices(stream, numframes, count)?;
    if stream.begin_body(frames)? {
        stream.alloc_load(4, bytes_per_frame * count)?;
    }
    Ok(())
}

fn load_dynamic_indices(
    stream: &mut ZoneStream<'_>,
    numframes: u16,
    count: usize,
) -> StreamResult<Ptr> {
    if numframes < 256 {
        stream.alloc_load(1, count)
    } else {
        stream.alloc_load(2, count * 2)
    }
}

fn load_xmodel(
    stream: &mut ZoneStream<'_>,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<XModelGeometry> {
    let body = stream.alloc_load(4, XMODEL_SIZE)?;
    let num_bones = stream.u8_at(body, 4)? as usize;
    let num_root_bones = stream.u8_at(body, 5)? as usize;
    let num_surfs = stream.u8_at(body, 6)? as usize;
    let num_coll_surfs = stream.i32_at(body, 232)?.max(0) as usize;
    let num_children = num_bones.saturating_sub(num_root_bones);

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let name = stream.follow_string(body, 0)?;
    load_plain_pointer_array(stream, body.at(36), 2, num_bones * 2)?;
    load_plain_pointer_array(stream, body.at(40), 1, num_children)?;
    load_plain_pointer_array(stream, body.at(44), 2, num_children * 8)?;
    load_plain_pointer_array(stream, body.at(48), 4, num_children * 12)?;
    load_plain_pointer_array(stream, body.at(52), 1, num_bones)?;
    load_plain_pointer_array(stream, body.at(56), 16, num_bones * 32)?;

    let material_handles = if stream.begin_body(body.at(60))? {
        let handles = stream.alloc_load(4, num_surfs * 4)?;
        for index in 0..num_surfs {
            if let Some(geometry) = load_material_asset(
                stream,
                handles.at(index * 4),
                &mut stats.nested_materials,
                sink,
            )? {
                stats.nested_materials.materials += 1;
                sink.material(stream, geometry)?;
            }
        }
        Some(handles)
    } else {
        offset_pointer(stream, body.at(60))
    };

    let mut lod_surfaces = [None; 4];
    let mut lod_surface_links = [None; 4];
    let mut lod_surface_counts = [0; 4];
    let mut lod_surface_indices = [0; 4];
    for lod in 0..4 {
        let info = body.at(64 + lod * XMODEL_LOD_SIZE);
        let surface_count = stream.u16_at(info, 4)? as usize;
        lod_surface_counts[lod] = surface_count as u16;
        lod_surface_indices[lod] = stream.u16_at(info, 6)?;
        (lod_surfaces[lod], lod_surface_links[lod]) =
            load_xmodel_surfs_asset(stream, info.at(8), surface_count, stats, sink)?;
    }

    let coll_lod = stream.u8_at(body, 226)? as i8;
    let contents = stream.u32_at(body, 236)?;
    let coll_surfs = load_plain_pointer_array(
        stream,
        body.at(228),
        4,
        num_coll_surfs * XMODEL_COLL_SURF_SIZE,
    )?;
    load_plain_pointer_array(stream, body.at(240), 4, num_bones * XBONE_INFO_SIZE)?;
    load_plain_pointer_array(stream, body.at(272), 2, num_surfs * 2)?;
    load_phys_preset_asset(stream, body.at(280), stats)?;
    load_phys_collmap_asset(stream, body.at(284), stats)?;
    stream.pop()?;
    Ok(XModelGeometry {
        header: Some(body),
        name,
        material_handles,
        material_handle_count: num_surfs,
        lod_surfaces,
        lod_surface_links,
        lod_surface_counts,
        lod_surface_indices,
        coll_surfs,
        coll_surf_count: num_coll_surfs,
        coll_lod,
        contents,
    })
}

fn load_xmodel_surfs_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    surface_count: usize,
    stats: &mut XModelWalkStats,
    sink: &mut dyn MaterialSink,
) -> StreamResult<(Option<Ptr>, Option<Ptr>)> {
    stream.push(XFILE_BLOCK_TEMP)?;
    let original = stream.ptr_at(slot, 0)?;
    let (loaded, insert_slot) = stream.begin_body_with_insert(slot)?;
    let (resolved, link) = if loaded {
        let body = stream.alloc_load(4, XMODEL_SURFS_SIZE)?;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        let resolved = if stream.begin_body(body.at(4))? {
            let surfaces = stream.alloc_load(4, surface_count * XSURFACE_SIZE)?;
            for index in 0..surface_count {
                load_xsurface(stream, surfaces.at(index * XSURFACE_SIZE))?;
            }
            stats.surfaces += surface_count;
            Some(surfaces)
        } else {
            offset_pointer(stream, body.at(4))
        };
        stream.pop()?;
        stats.model_surfs += 1;
        if let (Some(insert), Some(surfaces)) = (insert_slot, resolved) {
            sink.remember_xmodel_surfaces(insert, surfaces);
        }
        (resolved, insert_slot.or(Some(body)))
    } else {
        let link = match original {
            ZonePtr::Offset(target) => Some(target),
            _ => None,
        };
        let resolved = link
            .and_then(|target| sink.xmodel_surfaces(target))
            .or_else(|| {
                offset_pointer(stream, slot).and_then(|body| offset_pointer(stream, body.at(4)))
            });
        (resolved, link)
    };
    stream.pop()?;
    Ok((resolved, link))
}

fn load_xsurface(stream: &mut ZoneStream<'_>, surface: Ptr) -> StreamResult<()> {
    let vertex_count = stream.u16_at(surface, 2)? as usize;
    let vertex_info = surface.at(12);
    let counts = [
        stream.u16_at(vertex_info, 0)? as usize,
        stream.u16_at(vertex_info, 2)? as usize,
        stream.u16_at(vertex_info, 4)? as usize,
        stream.u16_at(vertex_info, 6)? as usize,
    ];
    let blend_count = counts[0]
        + counts[1].saturating_mul(3)
        + counts[2].saturating_mul(5)
        + counts[3].saturating_mul(7);
    load_plain_pointer_array(stream, vertex_info.at(8), 2, blend_count * 2)?;
    let tension_count = counts.iter().copied().sum::<usize>();
    load_plain_pointer_array(stream, vertex_info.at(12), 4, tension_count * 48)?;
    load_plain_pointer_array(stream, surface.at(32), 16, vertex_count * 32)?;

    let rigid_count = stream.u32_at(surface, 68)? as usize;
    if stream.begin_body(surface.at(72))? {
        let rigid = stream.alloc_load(4, rigid_count * RIGID_VERT_LIST_SIZE)?;
        stream.fixup_slot(surface.at(72), rigid)?;
        for index in 0..rigid_count {
            load_collision_tree_pointer(stream, rigid.at(index * RIGID_VERT_LIST_SIZE + 8))?;
        }
    }
    let triangle_count = stream.u16_at(surface, 4)? as usize;
    load_plain_pointer_array(stream, surface.at(8), 16, triangle_count * 6)?;
    Ok(())
}

fn load_collision_tree_pointer(stream: &mut ZoneStream<'_>, slot: Ptr) -> StreamResult<()> {
    if !stream.begin_body(slot)? {
        return Ok(());
    }
    let tree = stream.alloc_load(16, COLLISION_TREE_SIZE)?;
    let node_count = stream.u32_at(tree, 12)? as usize;
    let leaf_count = stream.u32_at(tree, 44)? as usize;
    load_plain_pointer_array(stream, tree.at(28), 16, node_count * COLLISION_NODE_SIZE)?;
    load_plain_pointer_array(stream, tree.at(48), 2, leaf_count * COLLISION_LEAF_SIZE)?;
    Ok(())
}

fn load_phys_preset_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let body = stream.alloc_load(4, PHYS_PRESET_SIZE)?;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        stream.follow_string(body, 28)?;
        stream.pop()?;
        stats.phys_presets += 1;
    }
    stream.pop()
}

fn load_phys_collmap_asset(
    stream: &mut ZoneStream<'_>,
    slot: Ptr,
    stats: &mut XModelWalkStats,
) -> StreamResult<()> {
    stream.push(XFILE_BLOCK_TEMP)?;
    if stream.begin_body(slot)? {
        let body = stream.alloc_load(4, PHYS_COLLMAP_SIZE)?;
        let count = stream.u32_at(body, 4)? as usize;
        stream.push(XFILE_BLOCK_VIRTUAL)?;
        stream.follow_string(body, 0)?;
        if stream.begin_body(body.at(8))? {
            let geoms = stream.alloc_load(4, count * PHYS_GEOM_INFO_SIZE)?;
            for index in 0..count {
                let geom = geoms.at(index * PHYS_GEOM_INFO_SIZE);
                if stream.begin_body(geom)? {
                    load_brush_wrapper(stream)?;
                }
            }
        }
        stream.pop()?;
        stats.phys_collmaps += 1;
    }
    stream.pop()
}

fn load_brush_wrapper(stream: &mut ZoneStream<'_>) -> StreamResult<()> {
    let body = stream.alloc_load(4, BRUSH_WRAPPER_SIZE)?;
    let side_count = stream.u16_at(body, 24)? as usize;
    let total_edge_count = stream.i32_at(body, 60)?.max(0) as usize;
    if stream.begin_body(body.at(28))? {
        let sides = stream.alloc_load(4, side_count * CBRUSH_SIDE_SIZE)?;
        for index in 0..side_count {
            load_plain_pointer_array(stream, sides.at(index * CBRUSH_SIDE_SIZE), 4, CPLANE_SIZE)?;
        }
    }
    load_plain_pointer_array(stream, body.at(32), 1, total_edge_count)?;
    load_plain_pointer_array(stream, body.at(64), 4, side_count * CPLANE_SIZE)?;
    Ok(())
}

fn offset_pointer(stream: &ZoneStream<'_>, slot: Ptr) -> Option<Ptr> {
    match stream.ptr_at(slot, 0).ok()? {
        ZonePtr::Offset(pointer) if stream.is_loaded_pointer(pointer) => {
            Some(stream.resolve_alias(pointer))
        }
        _ => None,
    }
}

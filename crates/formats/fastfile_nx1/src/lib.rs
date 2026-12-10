#![no_std]
#![forbid(unsafe_code)]

mod asset_type;
mod content;
mod envelope;
mod fog;
mod light_grid;
mod load;
mod material;
mod scene;
mod shader;
mod shader_declarations;
mod shader_definitions;
mod shader_instructions;
mod stream;
mod weapon;
mod world;
mod zone;

pub use asset_type::AssetType;
pub use content::{
    AssetEntry, RootAssetTable, RootTableError, ScriptStrings, StreamAssetTable, XASSET_ENTRY_LEN,
    XASSET_LIST_LEN, open_stream_asset_table, parse_root_asset_table,
};
pub use envelope::{
    AUTH_BLOCK_LEN, AUTH_DATA_BLOCKS_PER_MASTER, AuthenticatedDataChunks, FILE_PREAMBLE_LEN,
    FileHeader, FileHeaderError, MAGIC_AUTH_HEADER, MAGIC_SIGNED, MAGIC_UNSIGNED,
    STREAM_FILE_ENTRY_LEN, Signing, StreamFileEntries, StreamFileEntry, ZONE_VERSION_XBOX,
    parse_file_header, stream_file_entries,
};
pub use fog::{FOG_DEFINITION_SIZE, FogValues};
pub use light_grid::{LightGridVolume, LightGridVolumeGeometry, VolumeError, VolumeSample};
pub use load::{
    ClipMapGeometry, ClipMapWalkStats, ComWorldGeometry, FontGeometry, FxEffectGeometry,
    FxWorldGeometry, GameWorldMpGeometry, GfxWorldGeometry, IgnoreMaterials, IgnoreRawFiles,
    ImageGeometry, ImageStreamGeometry, MapTriggerArrays, MaterialGeometry, MaterialSink,
    MaterialWalkStats, MenuGeometry, PathNodes, RawFileGeometry, RawFileSink, RawFileWalkStats,
    SoundWalkStats, StringTableView, WorldWalkStats, XAnimWalkStats, XModelGeometry,
    XModelWalkStats, load_clipmap_run, load_comworld_run, load_font_run, load_fx_run,
    load_fxworld_run, load_gameworld_mp_run, load_gameworld_sp_run, load_gfxworld_run,
    load_image_run, load_impact_fx_run, load_light_def_run, load_localize_run,
    load_localize_run_with_sink, load_material_prefix, load_material_run, load_menu_run,
    load_phys_preset_run, load_raw_file_run, load_shock_file_run, load_snd_driver_globals_run,
    load_sound_curve_run, load_sound_curve_run_with_sink, load_sound_run, load_sound_run_with_sink,
    load_string_table_run, load_surface_fx_run, load_technique_set_run, load_vehicle_run,
    load_volume_setting_run, load_weapon_run, load_xanim_run, load_xanim_run_with_sink,
    load_xmodel_run,
};
pub use material::{
    MATERIAL_CONSTANT_SIZE, MATERIAL_PASS_SIZE, MATERIAL_SIZE, MATERIAL_STATE_BITS_SIZE,
    MATERIAL_TEXTURE_SIZE, MaterialConstantValues, MaterialPassValues, MaterialTextureValues,
    MaterialValues, SHADER_ARGUMENT_SIZE, SHADER_SIZE, ShaderGeometry, ShaderStage,
    TECHNIQUE_SET_SIZE, TECHNIQUE_SLOT_COUNT, TechniqueSetValues, TechniqueValues,
    VERTEX_DECL_SIZE, VERTEX_VARIANT_COUNT, read_material_state_bits,
};
pub use scene::{
    SceneError, SceneGeometry, load_scene_prefix, load_scene_with_raw_files, load_shared_prefix,
    load_shared_with_tables,
};
pub use shader::{
    ShaderProgram, ShaderProgramError, ShaderPrograms, ShaderStageMetadata, read_shader_programs,
};
pub use shader_declarations::{
    ShaderDeclarations, ShaderInterpolator, ShaderInterpolatorLink, ShaderInterpolatorLinks,
    ShaderLinkError, ShaderVertexInput, link_shader_interpolators,
};
pub use shader_definitions::{ShaderConstantRange, ShaderDefinitions};
pub use shader_instructions::{
    ShaderInstruction, ShaderInstructionError, ShaderInstructionKind, ShaderInstructions,
    read_shader_instructions,
};
pub use stream::{BLOCK_STACK_CAP, StreamError, StreamResult, ZoneStream};
pub use weapon::{
    WEAPON_COMPLETE_SIZE, WEAPON_DEFINITION_SIZE, WeaponCompleteValues, WeaponDefValues,
    WeaponGeometry,
};
pub use world::{WorldSurface, WorldVertex};
pub use zone::{
    MAX_XFILE_COUNT, PTR_SIZE, Ptr, XFILE_BLOCK_CALLBACK, XFILE_BLOCK_LARGE, XFILE_BLOCK_PHYSICAL,
    XFILE_BLOCK_RUNTIME, XFILE_BLOCK_TEMP, XFILE_BLOCK_VIRTUAL, XFILE_HEADER_LEN, ZoneError,
    ZoneHeader, ZonePtr, parse_zone_header,
};

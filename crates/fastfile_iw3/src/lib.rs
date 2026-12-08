#![no_std]
#![forbid(unsafe_code)]

mod asset_type;
mod content;
mod envelope;
mod load;
mod zone;

pub use asset_type::AssetType;
pub use content::{
    AssetSink, AssetTable, ScriptStrings, XASSET_ENTRY_LEN, XASSET_LIST_LEN, load_zone,
    open_asset_table,
};
pub use envelope::{
    FILE_PREAMBLE_LEN, FileHeader, FileHeaderError, MAGIC_SIGNED, MAGIC_UNSIGNED, Signing,
    ZONE_VERSION_PC, ZONE_VERSION_T4, parse_file_header, parse_file_header_t4,
};
pub use load::{AssetLinkSink, load_asset_at, load_asset_at_observed, load_asset_body};
pub use zone::{
    BLOCK_STACK_CAP, BlockType, MAX_XFILE_COUNT, PTR_SIZE, Ptr, Result, XFILE_BLOCK_INDEX,
    XFILE_BLOCK_LARGE, XFILE_BLOCK_LARGE_RUNTIME, XFILE_BLOCK_PHYSICAL,
    XFILE_BLOCK_PHYSICAL_RUNTIME, XFILE_BLOCK_RUNTIME, XFILE_BLOCK_TEMP, XFILE_BLOCK_VERTEX,
    XFILE_BLOCK_VIRTUAL, XFILE_HEADER_LEN, ZoneError, XSurfaceLayout, ZoneHeader, ZonePtr, ZoneShape, ZoneStream,
    block_is_aliasable, parse_zone_header, parse_zone_header_shaped,
};

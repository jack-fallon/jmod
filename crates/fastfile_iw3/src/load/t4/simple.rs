use super::{AssetLinkSink, always_array, asset_header, count_i32, follow_name};
use crate::zone::{Result, ZoneStream};

const PHYS_PRESET: usize = 48;
const RAW_FILE: usize = 12;
const LOCALIZE_ENTRY: usize = 8;
const STRING_TABLE: usize = 16;

pub(super) fn load_phys_preset(s: &mut ZoneStream<'_>) -> Result<()> {
    let p = asset_header(s, 4, PHYS_PRESET)?;
    follow_name(s, p, 0)?;
    follow_name(s, p, 28)?;
    s.pop()
}

pub(super) fn load_raw_file(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, RAW_FILE)?;
    follow_name(s, p, 0)?;
    let len = count_i32(s, p, 4)?;
    if let Some(buffer) = always_array(s, p.at(8), 1, len + 1)? {
        let name = match s.ptr_at(p, 0)? {
            crate::zone::ZonePtr::Offset(n) => s.cstr(s.resolve_alias(n)).unwrap_or(""),
            _ => "",
        };
        if !name.is_empty() {
            let data = s.slice_at(buffer, 0, len)?;
            links.capture_raw_file(name, data)?;
        }
    }
    s.pop()
}

pub(super) fn load_localize(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    // `LocalizeEntry { const char* value; const char* name; }`
    let p = asset_header(s, 4, LOCALIZE_ENTRY)?;
    follow_name(s, p, 0)?;
    follow_name(s, p, 4)?;
    if let (Some(value), Some(name)) = (loaded_text(s, p, 0), loaded_text(s, p, 4))
        && let Ok(name) = core::str::from_utf8(name)
    {
        links.capture_localize(name, value)?;
    }
    s.pop()
}

pub(super) fn load_string_table(s: &mut ZoneStream<'_>) -> Result<()> {
    let p = asset_header(s, 4, STRING_TABLE)?;
    follow_name(s, p, 0)?;
    let cells = count_i32(s, p, 4)? * count_i32(s, p, 8)?;
    if let Some(values) = always_array(s, p.at(12), 4, 4 * cells)? {
        for i in 0..cells {
            follow_name(s, values, i * 4)?;
        }
    }
    s.pop()
}

/// `SndDriverGlobals`: a name and fixed tables (23556 bytes in all).
pub(super) fn load_snd_driver_globals(s: &mut ZoneStream<'_>) -> Result<()> {
    let p = asset_header(s, 4, 23556)?;
    follow_name(s, p, 0)?;
    s.pop()
}

/// The string a header field points at once loaded.
fn loaded_text<'a>(s: &'a ZoneStream<'_>, p: crate::zone::Ptr, field: usize) -> Option<&'a [u8]> {
    match s.ptr_at(p, field).ok()? {
        crate::zone::ZonePtr::Offset(at) => s.cstr_bytes(s.resolve_alias(at)).ok(),
        _ => None,
    }
}

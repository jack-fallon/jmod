use super::{
    AssetLinkSink, always_array, always_array_in, asset_header, asset_ptr_at, count_i32,
    follow_name, reusable,
};
use crate::asset_type::AssetType;
use crate::zone::{Result, XFILE_BLOCK_LARGE, ZoneStream};

const SND_ALIAS_LIST: usize = 12;
const SND_ALIAS: usize = 184;
const SOUND_FILE: usize = 20;
const PRIMED_SOUND: usize = 12;
pub(crate) const LOADED_SOUND: usize = 12;
const SAT_LOADED: u8 = 1;

pub(super) fn load_sound(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, SND_ALIAS_LIST)?;
    follow_name(s, p, 0)?;
    let count = count_i32(s, p, 8)?;
    let rows = reusable(s, p.at(4), 4, SND_ALIAS * count)?;
    if let Some((head, true)) = rows {
        for i in 0..count {
            let alias = head.at(i * SND_ALIAS);
            for field in [0, 8, 12, 16] {
                follow_name(s, alias, field)?;
            }
            if let Some((file, true)) = reusable(s, alias.at(20), 4, SOUND_FILE)? {
                if s.u8_at(file, 0)? == SAT_LOADED {
                    asset_ptr_at(s, links, AssetType::LoadedSound, file.at(4))?;
                } else {
                    // StreamedSound: StreamFileName { hash, dir, name }, then the primed head.
                    follow_name(s, file, 8)?;
                    follow_name(s, file, 12)?;
                    if let Some((primed, true)) = reusable(s, file.at(16), 4, PRIMED_SOUND)? {
                        follow_name(s, primed, 0)?;
                        let size = s.u32_at(primed, 8)? as usize;
                        always_array_in(s, XFILE_BLOCK_LARGE, primed.at(4), 2048, size)?;
                    }
                }
            }
        }
    }
    links.capture_sound(s, p, rows.map(|(head, _)| head), count)?;
    s.pop()
}

pub(super) fn load_loaded_sound(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, LOADED_SOUND)?;
    follow_name(s, p, 0)?;
    let len = count_i32(s, p, 8)?;
    if let Some(data) = always_array(s, p.at(4), 1, len)? {
        links.capture_loaded_sound(s, p, data, len)?;
    }
    s.pop()
}

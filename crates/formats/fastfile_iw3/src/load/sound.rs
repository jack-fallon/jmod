use super::{
    AssetLinkSink, asset_header, asset_ptr_at, count_i32, follow_name, reusable, reusable_in,
};
use crate::asset_type::AssetType;
use crate::zone::{Result, XFILE_BLOCK_TEMP, ZoneStream};

const SND_ALIAS_LIST: usize = 12;
const SND_ALIAS: usize = 92;
const SOUND_FILE: usize = 12;
const SPEAKER_MAP: usize = 408;
const SND_CURVE: usize = 72;
pub(crate) const LOADED_SOUND: usize = 44;
const SAT_LOADED: u8 = 1;

pub(super) fn load_sound(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, SND_ALIAS_LIST)?;
    follow_name(s, p, 0)?;
    let count = count_i32(s, p, 8)?;
    let rows = reusable(s, p.at(4), 4, SND_ALIAS * count)?;
    if let Some((head, true)) = rows {
        for i in 0..count {
            let alias = head.at(i * SND_ALIAS);
            for field in [0, 4, 8, 12] {
                follow_name(s, alias, field)?;
            }
            if let Some((file, true)) = reusable(s, alias.at(16), 4, SOUND_FILE)? {
                if s.u8_at(file, 0)? == SAT_LOADED {
                    asset_ptr_at(s, links, AssetType::LoadedSound, file.at(4))?;
                } else {
                    follow_name(s, file, 4)?;
                    follow_name(s, file, 8)?;
                }
            }
            asset_ptr_at(s, links, AssetType::SoundCurve, alias.at(72))?;
            if let Some((map, true)) = reusable(s, alias.at(88), 4, SPEAKER_MAP)? {
                follow_name(s, map, 4)?;
            }
        }
    }
    links.capture_sound(s, p, rows.map(|(head, _)| head), count)?;
    s.pop()
}

pub(super) fn load_snd_curve(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, SND_CURVE)?;
    follow_name(s, p, 0)?;
    links.capture_snd_curve(s, p)?;
    s.pop()
}

pub(super) fn load_loaded_sound(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, LOADED_SOUND)?;
    follow_name(s, p, 0)?;
    let len = s.u32_at(p, 12)? as usize;
    if let Some((data, _)) = reusable_in(s, XFILE_BLOCK_TEMP, p.at(40), 1, len)? {
        links.capture_loaded_sound(s, p, data, len)?;
    }
    s.pop()
}

//! COD4 weapon definitions (vehicle and mounted guns ship inside some map
//! zones). Offsets from OpenAssetTools' IW3 headers; load order is member
//! order with the AI accuracy graphs regrouped as the zone code reorders them.

use super::{AssetLinkSink, asset_header, asset_ptr_at, count_i32, follow_name, reusable};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, ZoneStream};

const WEAPON_DEF: usize = 2168;
const BOUNCE_SOUNDS: usize = 29;

/// A `SndAliasCustom`: a pointer to a one-string `snd_alias_list_name`.
fn sound_name(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<()> {
    if let Some((name, true)) = reusable(s, slot, 4, 4)? {
        follow_name(s, name, 0)?;
    }
    Ok(())
}

fn knots(s: &mut ZoneStream<'_>, p: Ptr, field: usize, count_off: usize) -> Result<()> {
    let n = count_i32(s, p, count_off)?;
    reusable(s, p.at(field), 4, 8 * n)?;
    Ok(())
}

pub(super) fn load_weapon(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    use AssetType::{Fx, Material, XModel};
    let p = asset_header(s, 4, WEAPON_DEF)?;
    for field in [0, 4, 8] {
        follow_name(s, p, field)?;
    }
    for i in 0..16 {
        asset_ptr_at(s, links, XModel, p.at(12 + 4 * i))?;
    }
    asset_ptr_at(s, links, XModel, p.at(76))?;
    for i in 0..33 {
        follow_name(s, p, 80 + 4 * i)?;
    }
    follow_name(s, p, 212)?;
    asset_ptr_at(s, links, Fx, p.at(332))?;
    asset_ptr_at(s, links, Fx, p.at(336))?;
    for field in (340..=516).step_by(4) {
        sound_name(s, p.at(field))?;
    }
    if let Some((bounce, true)) = reusable(s, p.at(520), 4, 4 * BOUNCE_SOUNDS)? {
        for i in 0..BOUNCE_SOUNDS {
            sound_name(s, bounce.at(4 * i))?;
        }
    }
    for field in [524, 528, 532, 536] {
        asset_ptr_at(s, links, Fx, p.at(field))?;
    }
    asset_ptr_at(s, links, Material, p.at(540))?;
    asset_ptr_at(s, links, Material, p.at(544))?;
    for i in 0..16 {
        asset_ptr_at(s, links, XModel, p.at(700 + 4 * i))?;
    }
    for field in [764, 768, 772, 776] {
        asset_ptr_at(s, links, XModel, p.at(field))?;
    }
    asset_ptr_at(s, links, Material, p.at(780))?;
    asset_ptr_at(s, links, Material, p.at(788))?;
    for field in [804, 812, 832] {
        follow_name(s, p, field)?;
    }
    for field in [1072, 1076, 1304, 1316] {
        asset_ptr_at(s, links, Material, p.at(field))?;
    }
    follow_name(s, p, 1340)?;
    asset_ptr_at(s, links, XModel, p.at(1412))?;
    asset_ptr_at(s, links, Fx, p.at(1420))?;
    asset_ptr_at(s, links, Fx, p.at(1428))?;
    sound_name(s, p.at(1432))?;
    sound_name(s, p.at(1436))?;
    asset_ptr_at(s, links, Fx, p.at(1704))?;
    asset_ptr_at(s, links, Fx, p.at(1732))?;
    sound_name(s, p.at(1736))?;

    follow_name(s, p, 1900)?;
    knots(s, p, 1908, 1924)?;
    knots(s, p, 1916, 1924)?;
    follow_name(s, p, 1904)?;
    knots(s, p, 1912, 1928)?;
    knots(s, p, 1920, 1928)?;

    for field in [2012, 2016, 2036, 2152, 2156] {
        follow_name(s, p, field)?;
    }
    links.capture_weapon(s, p)?;
    s.pop()
}

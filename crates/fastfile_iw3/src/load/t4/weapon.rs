//! WaW weapons, destructibles and physics constraints. Field offsets come
//! from OpenAssetTools' T4 headers; the load order is member order, with the
//! AI accuracy graphs regrouped as T4's zone code reorders them.

use super::world::load_phys_constraint;
use super::{AssetLinkSink, asset_header, asset_ptr_at, count_i32, follow_name, reusable};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, ZoneStream};

const WEAPON_DEF: usize = 2476;
const FLAME_TABLE: usize = 476;
const DESTRUCTIBLE_DEF: usize = 20;
const DESTRUCTIBLE_PIECE: usize = 248;
const DESTRUCTIBLE_MODEL: usize = 40;
const PHYS_CONSTRAINTS: usize = 2440;
const PHYS_CONSTRAINT: usize = 152;
const PHYS_CONSTRAINT_SLOTS: usize = 16;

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
    for i in 0..35 {
        follow_name(s, p, 80 + 4 * i)?;
    }
    follow_name(s, p, 220)?;
    asset_ptr_at(s, links, Fx, p.at(380))?;
    asset_ptr_at(s, links, Fx, p.at(384))?;
    for field in (388..=620).step_by(4) {
        sound_name(s, p.at(field))?;
    }
    if let Some((bounce, true)) = reusable(s, p.at(624), 4, 4 * 31)? {
        for i in 0..31 {
            sound_name(s, bounce.at(4 * i))?;
        }
    }
    for field in [628, 632, 636] {
        follow_name(s, p, field)?;
    }
    for field in [652, 656, 660, 664] {
        asset_ptr_at(s, links, Fx, p.at(field))?;
    }
    asset_ptr_at(s, links, Material, p.at(668))?;
    asset_ptr_at(s, links, Material, p.at(672))?;
    for i in 0..16 {
        asset_ptr_at(s, links, XModel, p.at(900 + 4 * i))?;
    }
    for field in [964, 968, 972, 976, 980] {
        asset_ptr_at(s, links, XModel, p.at(field))?;
    }
    asset_ptr_at(s, links, Material, p.at(984))?;
    asset_ptr_at(s, links, Material, p.at(992))?;
    for field in [1008, 1016, 1040] {
        follow_name(s, p, field)?;
    }
    for field in [1308, 1312, 1552, 1564] {
        asset_ptr_at(s, links, Material, p.at(field))?;
    }
    follow_name(s, p, 1592)?;
    asset_ptr_at(s, links, XModel, p.at(1664))?;
    asset_ptr_at(s, links, Fx, p.at(1672))?;
    asset_ptr_at(s, links, Fx, p.at(1680))?;
    for field in [1684, 1688, 1692, 1696] {
        sound_name(s, p.at(field))?;
    }
    asset_ptr_at(s, links, Fx, p.at(1980))?;
    asset_ptr_at(s, links, Fx, p.at(2008))?;
    sound_name(s, p.at(2012))?;

    follow_name(s, p, 2176)?;
    knots(s, p, 2184, 2200)?;
    knots(s, p, 2192, 2200)?;
    follow_name(s, p, 2180)?;
    knots(s, p, 2188, 2204)?;
    knots(s, p, 2196, 2204)?;

    for field in [2288, 2292, 2312, 2428, 2432, 2452, 2456] {
        follow_name(s, p, field)?;
    }
    for field in [2460, 2464] {
        if let Some((table, true)) = reusable(s, p.at(field), 4, FLAME_TABLE)? {
            follow_name(s, table, 424)?;
            for m in (428..=456).step_by(4) {
                asset_ptr_at(s, links, Material, table.at(m))?;
            }
            // Flame off-loop, ignite, on-loop and cooldown sounds.
            for field in (460..=472).step_by(4) {
                sound_name(s, table.at(field))?;
            }
        }
    }
    asset_ptr_at(s, links, Fx, p.at(2468))?;
    asset_ptr_at(s, links, Fx, p.at(2472))?;
    links.capture_weapon(s, p)?;
    s.pop()
}

pub(super) fn load_destructible_def(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, DESTRUCTIBLE_DEF)?;
    follow_name(s, p, 0)?;
    asset_ptr_at(s, links, AssetType::XModel, p.at(4))?;
    let pieces = count_i32(s, p, 8)?;
    if let Some(arr) = super::always_array(s, p.at(12), 4, DESTRUCTIBLE_PIECE * pieces)? {
        for i in 0..pieces {
            let piece = arr.at(i * DESTRUCTIBLE_PIECE);
            for m in 0..5 {
                let model = piece.at(m * DESTRUCTIBLE_MODEL);
                asset_ptr_at(s, links, AssetType::XModel, model)?;
                asset_ptr_at(s, links, AssetType::Fx, model.at(12))?;
                sound_name(s, model.at(16))?;
                follow_name(s, model, 20)?;
                follow_name(s, model, 24)?;
                for k in 0..3 {
                    asset_ptr_at(s, links, AssetType::XModel, model.at(28 + 4 * k))?;
                }
            }
            follow_name(s, piece, 200)?;
            asset_ptr_at(s, links, AssetType::PhysConstraints, piece.at(224))?;
            sound_name(s, piece.at(232))?;
            asset_ptr_at(s, links, AssetType::Fx, piece.at(236))?;
            sound_name(s, piece.at(240))?;
        }
    }
    s.pop()
}

pub(super) fn load_phys_constraints(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, PHYS_CONSTRAINTS)?;
    follow_name(s, p, 0)?;
    for i in 0..PHYS_CONSTRAINT_SLOTS {
        load_phys_constraint(s, links, p.at(8 + i * PHYS_CONSTRAINT))?;
    }
    s.pop()
}

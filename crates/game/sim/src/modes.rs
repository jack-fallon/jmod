//! Custom game modes beyond the retail playlists, layered on the running match
//! from the mod menu: rules at spawn, on damage and on each kill.

use crate::frame::FrameWorld;
use crate::world::{ClientId, Tick};
use crate::{ClientLifecycle, CustomMode, DamageSource};

/// The built-in Gun Game ladder, in MW2 script names; missing entries are
/// skipped. A host can set its own (`SimState::set_gun_game_ladder`).
pub const GUN_GAME_LADDER: [&str; 18] = [
    "ak47_mp",
    "m4_mp",
    "scar_mp",
    "fal_mp",
    "famas_mp",
    "tavor_mp",
    "ump45_mp",
    "p90_mp",
    "kriss_mp",
    "mp5k_mp",
    "rpd_mp",
    "spas12_mp",
    "aa12_mp",
    "cheytac_mp",
    "barrett_mp",
    "deserteagle_mp",
    "usp_mp",
    "rpg_mp",
];


fn ladder(world: &FrameWorld) -> Vec<u32> {
    let custom = world.gun_game_ladder();
    if !custom.is_empty() {
        return custom.to_vec();
    }
    GUN_GAME_LADDER
        .iter()
        .filter_map(|name| world.weapon_index_by_script_name(name))
        .collect()
}

/// The primary this mode hands out at spawn, if it overrides the class.
pub(crate) fn spawn_primary(world: &FrameWorld, id: ClientId) -> Option<u32> {
    match world.mode() {
        CustomMode::GunGame => {
            let ladder = ladder(world);
            let tier = world.client_meta(id).map_or(0, |meta| meta.gun_game_tier);
            ladder
                .get(tier.min(ladder.len().saturating_sub(1)))
                .copied()
        }
        _ => None,
    }
}

/// Damage rule for the active mode: `None` refuses the hit, otherwise the
/// (possibly raised) amount.
pub(crate) fn filter_damage(
    world: &FrameWorld,
    source: DamageSource,
    headshot: bool,
    amount: i32,
) -> Option<i32> {
    match world.mode() {
        // A fall hurts whatever the mode.
        _ if matches!(source, DamageSource::Fall) => Some(amount),
        CustomMode::HeadshotsOnly => {
            (matches!(source, DamageSource::Shot(_)) && headshot).then_some(amount)
        }
        CustomMode::KnifeOnly => matches!(source, DamageSource::Melee).then_some(amount),
        _ => Some(amount),
    }
}

/// After a kill: One in the Chamber refunds a round; Gun Game promotes the
/// killer and, on a knife kill, demotes the victim.
pub(crate) fn on_kill(
    world: &mut FrameWorld,
    tick: Tick,
    victim: ClientId,
    attacker: ClientId,
    source: DamageSource,
) {
    if attacker == victim {
        return;
    }
    match world.mode() {
        CustomMode::GunGame => {
            let ladder = ladder(world);
            if ladder.is_empty() {
                return;
            }
            if matches!(source, DamageSource::Melee) {
                let meta = world.client_meta_mut(victim);
                meta.gun_game_tier = meta.gun_game_tier.saturating_sub(1);
            }
            let meta = world.client_meta_mut(attacker);
            meta.gun_game_tier += 1;
            if meta.gun_game_tier >= ladder.len() {
                diag::info!(Sim, "gun game: client {} finished the ladder and wins", attacker.0);
                // The match is theirs: first on the scoreboard, then over.
                let best = world
                    .client_ids_sorted()
                    .into_iter()
                    .filter(|&id| id != attacker)
                    .filter_map(|id| world.client_meta(id).map(|m| m.score))
                    .max()
                    .unwrap_or(0);
                let meta = world.client_meta_mut(attacker);
                meta.score = meta.score.max(best + 100);
                meta.gun_game_tier = ladder.len() - 1;
                crate::score::end_match_now(world, tick);
                return;
            }
            let weapon = ladder[meta.gun_game_tier];
            crate::step::give_weapon_now(world, tick, attacker, weapon);
        }
        _ => {}
    }
}

/// Search and Destroy, and Sabotage's overtime, have no respawns at all.
pub(crate) fn out_of_lives(world: &FrameWorld, _id: ClientId) -> bool {
    crate::objectives::respawn_blocked(world)
}

/// Re-arm everyone alive when the mode changes, so it applies without dying.
pub(crate) fn arm_all(world: &mut FrameWorld, tick: Tick) {
    for id in world.client_ids_sorted() {
        if !world
            .client_meta(id)
            .is_some_and(|meta| meta.lifecycle == ClientLifecycle::Alive)
        {
            continue;
        }
        world.client_meta_mut(id).gun_game_tier = 0;
        if let Some(weapon) = spawn_primary(world, id) {
            crate::step::give_weapon_now(world, tick, id, weapon);
        }
    }
}

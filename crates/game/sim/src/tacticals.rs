//! Nova Gas and the EMP Grenade: the two CoD Online tacticals whose work is
//! done by script rather than by their weapon file.
//!
//! Nova Gas follows Black Ops' `maps/mp/_tabun.gsc`, whose helper weapons
//! CoD Online still carries. The EMP Grenade follows Modern Warfare 3's
//! timing: 3 to 10 seconds without electronics, by distance.
use crate::damage::{DamageAttempt, apply_damage_attempt, player_radius_vis_scale, radius_player_candidates};
use crate::equipment::ProjectileState;
use crate::frame::FrameWorld;
use crate::identities::{DamageSource, LifeSequence, PelletId, ProjectileId};
use crate::match_state::{ClientLifecycle, EventAudience, PERK1_HARDWIRED, PERK1_TACTICALMASK};
use crate::{ClientId, Tick, level_time_ms};

const NOVA_GAS: &str = "tabun_gas_mp";
const EMP_GRENADE: &str = "emp_grenade_mp";

/// `scr_tabunGasDuration`.
const GAS_MS: i32 = 8_000;
/// `scr_poisonDamage`, dealt once a second to whoever stands in it.
const GAS_DAMAGE: i32 = 13;
const GAS_TICK_MS: i32 = 1_000;
/// `scr_tabun_effect_radius` and `scr_tabun_shock_height`: the one big cloud
/// of an open spot.
const OPEN_RADIUS: f32 = 185.0;
const OPEN_HEIGHT: f32 = 20.0;
/// `scr_defaultDistanceTabun`: how far the gas feels for walls.
const PROBE_DISTANCE: f32 = 220.0;
const ONE_FOOT: f32 = 12.0;
/// The clouds of a confined spot (`scr_fx_tabun_radius0..3`), and the helper
/// weapon that draws each.
const PIECES: [(&str, f32); 4] = [
    ("tabun_tiny_mp", 55.0),
    ("tabun_small_mp", 55.0),
    ("tabun_medium_mp", 50.0),
    ("tabun_large_mp", 25.0),
];
const CENTER: &str = "tabun_center_mp";
const PLAYER_HALF_WIDTH: f32 = 15.0;

const EMP_BASE_MS: f32 = 4_000.0;
const EMP_NEAR_MS: f32 = 6_000.0;
const EMP_MIN_MS: i32 = 3_000;
const EMP_MAX_MS: i32 = 10_000;
const EMP_FLASH_MS: i32 = 250;

/// One cylinder of gas: its base, radius and height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GasSpot {
    base: [f32; 3],
    radius: f32,
    height: f32,
}

impl GasSpot {
    /// Whether a player standing at `feet`, `tall` high, touches it.
    fn touches(&self, feet: [f32; 3], tall: f32) -> bool {
        let flat = (feet[0] - self.base[0]).hypot(feet[1] - self.base[1]);
        flat <= self.radius + PLAYER_HALF_WIDTH
            && feet[2] <= self.base[2] + self.height
            && feet[2] + tall >= self.base[2]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GasCloud {
    id: ProjectileId,
    owner: ClientId,
    owner_life: LifeSequence,
    owner_team: i32,
    weapon: u32,
    born_ms: i32,
    until_ms: i32,
    spots: Vec<GasSpot>,
}

/// The host's book on who gas and EMP grenades have hold of.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tacticals {
    clouds: Vec<GasCloud>,
    /// (client, when the gas may hurt them again).
    poisoned: Vec<(ClientId, i32)>,
    /// (client, the life it hit, until when).
    emp: Vec<(ClientId, LifeSequence, i32)>,
}

/// How long an EMP Grenade `share` of its reach away (1 at its centre) keeps
/// a player's electronics down.
fn emp_ms(share: f32, own: bool) -> i32 {
    let ms = ((EMP_BASE_MS + EMP_NEAR_MS * share.clamp(0.0, 1.0)) as i32).clamp(EMP_MIN_MS, EMP_MAX_MS);
    if own { ms / 3 } else { ms }
}

/// `setUpTabunFx`: the piece for one of the eight ways out of the grenade,
/// from how far the gas gets that way and its two neighbours'.
fn piece_for(reach: f32, before: f32, after: f32) -> Option<usize> {
    let r = [PIECES[0].1, PIECES[1].1, PIECES[2].1, PIECES[3].1];
    let side = |limit: f32| before > limit && after > limit;
    if reach > r[0] && side(r[1]) {
        Some(0)
    } else if reach > r[1] && side(r[2]) {
        Some(1)
    } else if reach > r[2] && side(r[3]) {
        Some(2)
    } else if reach > r[3] && side(r[3].sqrt()) {
        Some(3)
    } else {
        None
    }
}

/// The gas's cylinders and what draws them, for a grenade at `origin` whose
/// eight ways out are `reach` long.
fn lay_gas(origin: [f32; 3], reach: [f32; 8]) -> (Vec<GasSpot>, Vec<(&'static str, [f32; 3])>) {
    let pieces: [Option<usize>; 8] =
        core::array::from_fn(|i| piece_for(reach[i], reach[(i + 7) % 8], reach[(i + 1) % 8]));
    // Open ground, or with one side a little short: one big cloud. (The two
    // widest pieces share a radius, so the script's own test passes both.)
    if pieces.iter().all(|piece| matches!(piece, Some(0 | 1))) {
        let spot = GasSpot { base: origin, radius: OPEN_RADIUS, height: OPEN_HEIGHT };
        return (vec![spot], vec![(CENTER, origin)]);
    }
    let mut spots = Vec::new();
    let mut fx = vec![(PIECES[3].0, origin)];
    for (i, piece) in pieces.into_iter().enumerate() {
        let Some(piece) = piece else {
            continue;
        };
        let (name, radius) = PIECES[piece];
        let way = direction(i);
        let base = [
            origin[0] + way[0] * reach[i] * 0.5,
            origin[1] + way[1] * reach[i] * 0.5,
            origin[2],
        ];
        spots.push(GasSpot { base, radius, height: radius });
        fx.push((name, base));
    }
    // A hole too tight for any piece still holds the grenade's own puff.
    if spots.is_empty() {
        let (_, radius) = PIECES[3];
        spots.push(GasSpot { base: origin, radius, height: radius });
    }
    (spots, fx)
}

fn direction(i: usize) -> [f32; 2] {
    let (sin, cos) = (i as f32 * core::f32::consts::FRAC_PI_4).sin_cos();
    [cos, sin]
}

fn clear_between(world: &FrameWorld, from: [f32; 3], to: [f32; 3]) -> bool {
    world
        .trace_world(from, to, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK)
        .fraction
        >= 1.0
}

/// The row of `name` from the same game as `beside`: several games' weapons
/// share script names, and each game's rows sit together.
fn helper_weapon(world: &FrameWorld, name: &str, beside: u32) -> Option<u32> {
    world.weapon_indices_by_script_name(name).min_by_key(|index| index.abs_diff(beside))
}

/// Whether `weapon` hurts by its gas.
pub(crate) fn is_gas(world: &FrameWorld, weapon: u32) -> bool {
    world.weapon_script_name(weapon) == NOVA_GAS
}

/// A gas or EMP grenade that just went off.
pub(crate) fn on_detonate(world: &mut FrameWorld, tick: Tick, projectile: &ProjectileState, origin: [f32; 3]) {
    if !world.publishes_snapshot() {
        return;
    }
    match world.weapon_script_name(projectile.weapon) {
        NOVA_GAS => release_gas(world, tick, projectile, origin),
        EMP_GRENADE => emp_blast(world, tick, projectile, origin),
        _ => {}
    }
}

fn release_gas(world: &mut FrameWorld, tick: Tick, projectile: &ProjectileState, origin: [f32; 3]) {
    let now = level_time_ms(tick);
    let from = [origin[0], origin[1], origin[2] + ONE_FOOT];
    let reach = core::array::from_fn(|i| {
        let way = direction(i);
        let to = [from[0] + way[0] * PROBE_DISTANCE, from[1] + way[1] * PROBE_DISTANCE, from[2]];
        let trace = world.trace_world(from, to, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
        trace.fraction * PROBE_DISTANCE
    });
    let (spots, fx) = lay_gas(origin, reach);
    diag::info!(Sim, "nova gas: client {} at {origin:?}, {} clouds", projectile.owner.0, spots.len());
    for (name, at) in fx {
        let Some(weapon) = helper_weapon(world, name, projectile.weapon) else {
            continue;
        };
        world.push_entity_event(
            tick,
            EventAudience::All,
            entity_iw4::EntityEventKind::GRENADE_EXPLODE,
            crate::EntityEventPayload {
                number: projectile.entnum,
                attacker_entity_num: projectile.owner.0 as i32,
                weapon,
                correlation: projectile.id.0,
                origin: at,
                direction: [0.0, 0.0, 1.0],
                ..Default::default()
            },
        );
    }
    let owner_team = world.client_meta(projectile.owner).map_or(0, |m| m.client_state_team);
    world.tacticals.clouds.push(GasCloud {
        id: projectile.id,
        owner: projectile.owner,
        owner_life: projectile.owner_life,
        owner_team,
        weapon: projectile.weapon,
        born_ms: projectile.spawn_time_ms,
        until_ms: now.saturating_add(GAS_MS),
        spots,
    });
}

/// Whether `target`'s gear can be harmed by something of `owner`'s: their
/// own is, a teammate's is not.
fn hostile_or_own(world: &FrameWorld, owner: ClientId, team: i32, target: ClientId) -> bool {
    target == owner || crate::killstreaks_mw2::is_enemy(world, owner, team, target)
}

fn emp_blast(world: &mut FrameWorld, tick: Tick, projectile: &ProjectileState, origin: [f32; 3]) {
    let now = level_time_ms(tick);
    let radius = world
        .equipment_facts_for(projectile.weapon)
        .map_or(0, |facts| facts.explosion_radius)
        .max(1) as f32;
    let owner = projectile.owner;
    let team = world.client_meta(owner).map_or(0, |m| m.client_state_team);
    for id in radius_player_candidates(world, origin, radius) {
        let Some(meta) = world.client_meta(id) else {
            continue;
        };
        let life = meta.life_sequence;
        if meta.lifecycle != ClientLifecycle::Alive || !hostile_or_own(world, owner, team, id) {
            continue;
        }
        let Some(ps) = world.player(id).copied() else {
            continue;
        };
        // CoD Online's Hard Wired shrugs it off.
        if ps.perks[1] & PERK1_HARDWIRED != 0 || player_radius_vis_scale(world, origin, id) <= 0.0 {
            continue;
        }
        let middle = [ps.origin[0], ps.origin[1], ps.origin[2] + ps.view_height_current * 0.5];
        let away = (0..3).map(|i| (middle[i] - origin[i]).powi(2)).sum::<f32>().sqrt();
        if away > radius {
            continue;
        }
        let until = now.saturating_add(emp_ms(1.0 - away / radius, id == owner));
        diag::info!(Sim, "emp grenade: client {} loses electronics for {} ms", id.0, until - now);
        match world.tacticals.emp.iter_mut().find(|(client, held, _)| *client == id && *held == life) {
            Some(row) => row.2 = row.2.max(until),
            None => world.tacticals.emp.push((id, life, until)),
        }
        shock(world, id, now, hud_iw4::HOST_SHOCK_FLASHBANG_MP, EMP_FLASH_MS);
    }
    crate::equipment::destroy_enemy_placed(world, tick, owner, team, origin, radius);
}

/// Gives a player a shellshock without cutting a longer one short.
fn shock(world: &mut FrameWorld, id: ClientId, now: i32, index: i32, duration_ms: i32) {
    let Some(ps) = world.player_mut(id) else {
        return;
    };
    let left = ps.shellshock_time.saturating_add(ps.shellshock_duration).saturating_sub(now);
    if ps.shellshock_time != 0 && ps.shellshock_index != index && left > duration_ms {
        return;
    }
    ps.shellshock_index = index;
    ps.shellshock_time = now;
    ps.shellshock_duration = duration_ms;
    ps.pm_flags |= playerstate_iw4::pm_flags::SHELLSHOCKED;
}

/// Each tick: hurts whoever stands in gas, and ends EMPs that wore off.
pub(crate) fn advance(world: &mut FrameWorld, tick: Tick) {
    let now = level_time_ms(tick);
    let mut state = std::mem::take(&mut world.tacticals);
    state.clouds.retain(|cloud| now < cloud.until_ms);
    state.poisoned.retain(|&(_, next)| now < next);
    let mut hits = Vec::new();
    if !state.clouds.is_empty() {
        for id in world.client_ids_sorted() {
            if state.poisoned.iter().any(|&(client, _)| client == id) {
                continue;
            }
            let Some((ps, life)) = world.player(id).copied().zip(world.client_meta(id).and_then(|m| {
                (m.lifecycle == ClientLifecycle::Alive).then_some(m.life_sequence)
            })) else {
                continue;
            };
            // Tactical Mask keeps the gas out (Black Ops `specialty_gas_mask`).
            if ps.perks[1] & PERK1_TACTICALMASK != 0 {
                continue;
            }
            let ankle = [ps.origin[0], ps.origin[1], ps.origin[2] + ONE_FOOT];
            let hit = state.clouds.iter().find_map(|cloud| {
                if !hostile_or_own(world, cloud.owner, cloud.owner_team, id) {
                    return None;
                }
                let spot = cloud.spots.iter().find(|spot| {
                    let mouth = [spot.base[0], spot.base[1], spot.base[2] + 2.0];
                    spot.touches(ps.origin, ps.view_height_current) && clear_between(world, mouth, ankle)
                })?;
                Some((cloud.clone(), spot.base))
            });
            if let Some((cloud, at)) = hit {
                state.poisoned.push((id, now.saturating_add(GAS_TICK_MS)));
                hits.push((id, life, cloud, at));
            }
        }
    }
    state.emp.retain(|&(id, life, until)| {
        now < until && world.client_meta(id).is_some_and(|m| m.life_sequence == life)
    });
    for id in world.client_ids_sorted() {
        let held = state.emp.iter().any(|&(client, _, _)| client == id);
        if let Some(ps) = world.player_mut(id) {
            if held {
                ps.e_flags |= playerstate_iw4::eflags::EMP_JAM;
            } else {
                ps.e_flags &= !playerstate_iw4::eflags::EMP_JAM;
            }
        }
    }
    world.tacticals = state;
    for (target, target_life, cloud, at) in hits {
        shock(world, target, now, hud_iw4::HOST_SHOCK_TABUN_GAS_MP, GAS_TICK_MS);
        let attempt = DamageAttempt {
            source: DamageSource::Projectile(cloud.id),
            pellet: PelletId(0),
            attacker: cloud.owner,
            attacker_life: cloud.owner_life,
            target,
            target_life,
            weapon: cloud.weapon,
            amount: GAS_DAMAGE,
            killcam_entity_start_time: cloud.born_ms,
            inflictor_origin: Some(at),
            hitloc: 0,
        };
        let _ = apply_damage_attempt(world, tick, &attempt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_ground_gets_one_big_cloud() {
        let (spots, fx) = lay_gas([10.0, 20.0, 30.0], [PROBE_DISTANCE; 8]);
        assert_eq!(spots, [GasSpot { base: [10.0, 20.0, 30.0], radius: 185.0, height: 20.0 }]);
        assert_eq!(fx, [(CENTER, [10.0, 20.0, 30.0])]);
    }

    #[test]
    fn a_wall_breaks_the_cloud_up_and_gets_no_gas_behind_it() {
        // A wall ten units to the east, open everywhere else.
        let mut reach = [PROBE_DISTANCE; 8];
        reach[0] = 10.0;
        let (spots, fx) = lay_gas([0.0; 3], reach);
        assert_eq!(fx[0].0, "tabun_large_mp");
        assert_eq!(spots.len(), fx.len() - 1);
        assert!(!spots.is_empty() && spots.iter().all(|spot| spot.base[0] < 100.0));
        assert!(!spots.iter().any(|spot| spot.base[0] > 0.0 && spot.base[1].abs() < 1.0));
        // Boxed in on all sides, it still fills its hole.
        assert_eq!(lay_gas([0.0; 3], [1.0; 8]).0.len(), 1);
    }

    #[test]
    fn gas_reaches_feet_in_it_and_not_a_floor_above() {
        let spot = GasSpot { base: [0.0; 3], radius: 185.0, height: 20.0 };
        assert!(spot.touches([190.0, 0.0, 0.0], 60.0));
        assert!(!spot.touches([201.0, 0.0, 0.0], 60.0));
        assert!(!spot.touches([0.0, 0.0, 21.0], 60.0));
        assert!(spot.touches([0.0, 0.0, -40.0], 60.0), "head in it from below");
        assert!(!spot.touches([0.0, 0.0, -90.0], 60.0));
    }

    #[test]
    fn an_emp_lasts_by_distance_and_less_on_its_thrower() {
        assert_eq!(emp_ms(1.0, false), 10_000);
        assert_eq!(emp_ms(0.0, false), 4_000);
        assert_eq!(emp_ms(1.0, true), 3_333);
    }
}

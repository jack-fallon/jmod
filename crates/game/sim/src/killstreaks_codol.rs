//! CoD Online's killstreaks MW2 has nothing like: the SAM turret's missiles
//! and the Juggernaut. (Dogs, the RC-XD and the Hunter Killer are creatures.)

use gamemode_iw4::killstreaks::{self, AirSupport};

use crate::creatures::CreatureKind;
use crate::frame::FrameWorld;
use crate::killstreaks_mw2::is_enemy;
use crate::world::{ClientId, Tick};

/// What a SAM missile is after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SamTarget {
    Gunship(u32),
    Uav(u32),
    /// A Chopper Gunner or AC-130, by who rides it.
    Ride(ClientId),
    Drone(u32),
}

fn target_at(world: &FrameWorld, target: SamTarget) -> Option<[f32; 3]> {
    match target {
        SamTarget::Gunship(id) => world
            .pave_lows
            .iter()
            .find(|h| h.id == id && h.health > 0)
            .map(|h| h.origin),
        SamTarget::Uav(id) => world.uavs.iter().find(|u| u.id == id).map(|u| u.origin),
        SamTarget::Ride(id) => {
            let meta = world.client_meta(id)?;
            meta.gunner?;
            world.projectile_by_number(meta.remote_missile?.entnum).map(|p| p.origin)
        }
        SamTarget::Drone(id) => world
            .creatures
            .list
            .iter()
            .find(|c| c.view.id == id && c.alive())
            .map(|c| c.view.origin),
    }
}

/// Each turret fires a missile every few seconds at the nearest enemy
/// aircraft with open sky between; each missile chases what it was fired at.
pub(crate) fn advance_sams(world: &mut FrameWorld, tick: Tick) {
    let now = crate::level_time_ms(tick);
    chase(world, tick, now);
    let ready: Vec<_> = world
        .pave_lows
        .iter()
        .filter(|h| h.kind == AirSupport::SamTurret && now >= h.next_shot_ms)
        .cloned()
        .collect();
    for sam in ready {
        let enemy = |world: &FrameWorld, owner| is_enemy(world, sam.owner, sam.team, owner);
        let mut seen = Vec::new();
        for h in world.pave_lows.iter().filter(|h| h.kind.flies() && enemy(world, h.owner)) {
            seen.push(SamTarget::Gunship(h.id));
        }
        for u in world.uavs.iter().filter(|u| enemy(world, u.owner)) {
            seen.push(SamTarget::Uav(u.id));
        }
        for id in world.client_ids_sorted() {
            if enemy(world, id) && world.client_meta(id).is_some_and(|m| m.gunner.is_some()) {
                seen.push(SamTarget::Ride(id));
            }
        }
        for c in &world.creatures.list {
            if c.alive() && c.view.kind == CreatureKind::HunterKiller && enemy(world, c.view.owner) {
                seen.push(SamTarget::Drone(c.view.id));
            }
        }
        let muzzle = [sam.origin[0], sam.origin[1], sam.origin[2] + 70.0];
        let best = seen
            .into_iter()
            .filter(|t| !world.sam_missiles.iter().any(|(_, _, chased)| chased == t))
            .filter_map(|t| {
                let at = target_at(world, t)?;
                let d = [at[0] - muzzle[0], at[1] - muzzle[1], at[2] - muzzle[2]];
                // Sky, or whatever is right by the target, may end the trace.
                let hit = world.trace_world(muzzle, at, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
                let open = hit.fraction >= 0.95 || hit.surface_flags & 0x4 != 0;
                open.then_some((t, d, math_iw4::vec3_length(d)))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let Some((target, d, length)) = best else {
            continue;
        };
        let length = length.max(1.0);
        let dir = [d[0] / length, d[1] / length, d[2] / length];
        if let Some((projectile, entnum)) = crate::killstreaks_mw2::fire_round(
            world,
            tick,
            sam.owner,
            muzzle,
            dir,
            killstreaks::SAM_MISSILE_SPEED,
            200.0,
            [60.0, 10.0],
        ) {
            world.sam_missiles.push((projectile, entnum, target));
            if let Some(h) = world.pave_lows.iter_mut().find(|h| h.id == sam.id) {
                h.next_shot_ms = now + killstreaks::SAM_RELOAD_MS;
            }
            diag::info!(Sim, "killstreak: SAM turret of client {} fires at {target:?}", sam.owner.0);
        }
    }
}

fn chase(world: &mut FrameWorld, tick: Tick, now: i32) {
    let mut missiles = std::mem::take(&mut world.sam_missiles);
    missiles.retain(|&(id, entnum, target)| {
        let Some(here) = world
            .projectile_by_number(entnum)
            .filter(|p| p.id == id && p.live)
            .map(|p| p.origin_at(now))
        else {
            return false;
        };
        let Some(goal) = target_at(world, target) else {
            return false;
        };
        let d = [goal[0] - here[0], goal[1] - here[1], goal[2] - here[2]];
        let length = math_iw4::vec3_length(d).max(1.0);
        let speed = killstreaks::SAM_MISSILE_SPEED;
        if length < speed * crate::MATCH_TICK_MS as f32 * 0.001 + 60.0 {
            if let Some(p) = world.projectile_mut_by_number(entnum) {
                p.detonate_at_ms = Some(now);
            }
            strike(world, tick, target);
            return false;
        }
        let velocity =
            entity_iw4::truncated_tr_delta([d[0] / length * speed, d[1] / length * speed, d[2] / length * speed]);
        if let Some(p) = world.projectile_mut_by_number(entnum) {
            p.velocity = velocity;
            p.pos = entity_iw4::Trajectory {
                tr_time: now,
                tr_type: entity_iw4::TR_LINEAR,
                tr_duration: 0,
                tr_delta: velocity,
                tr_base: here,
            };
            p.apos = entity_iw4::g_fire_missile_apos([d[0] / length, d[1] / length, d[2] / length]);
        }
        true
    });
    world.sam_missiles = missiles;
}

/// A missile reached its aircraft.
fn strike(world: &mut FrameWorld, tick: Tick, target: SamTarget) {
    let now = crate::level_time_ms(tick);
    match target {
        SamTarget::Gunship(id) => {
            if let Some(h) = world.pave_lows.iter_mut().find(|h| h.id == id) {
                h.health = h.health.saturating_sub(killstreaks::SAM_DAMAGE);
            }
        }
        SamTarget::Uav(id) => {
            let Some(at) = world.uavs.iter().position(|u| u.id == id) else {
                return;
            };
            world.uavs[at].expires_at_ms = now;
            let down = world.uavs[at].clone();
            let team_based = world.bootstrap_ref().kind.is_team();
            let side = |world: &FrameWorld, id: ClientId| {
                id == down.owner
                    || (team_based && world.client_meta(id).is_some_and(|m| m.client_state_team == down.team))
            };
            let another = world
                .uavs
                .iter()
                .any(|u| u.id != id && !u.counter && u.expires_at_ms > now && side(world, u.owner));
            if !down.counter && !another {
                for id in world.client_ids_sorted() {
                    if side(world, id) {
                        world.client_meta_mut(id).radar_until_ms = now;
                    }
                }
            }
        }
        // The Chopper Gunner goes down; the AC-130 spends its flares and
        // half its time.
        SamTarget::Ride(id) => {
            if let Some(ride) = world.client_meta_mut(id).gunner.as_mut() {
                let left = ride.ends_at_ms.saturating_sub(now);
                let heavy = ride.streak == killstreaks::Killstreak::Ac130 && left > 20_000;
                ride.ends_at_ms = if heavy { ride.ends_at_ms - 20_000 } else { now };
            }
        }
        SamTarget::Drone(id) => {
            if let Some(c) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
                c.expires_at_ms = now;
            }
        }
    }
}

/// CoD Online's Juggernaut: the Exosuit's armor with MW2's machine gun.
pub(crate) fn wear_juggernaut(world: &mut FrameWorld, id: ClientId) -> bool {
    crate::killstreaks::wear_suit(world, id, killstreaks::JUGGERNAUT_LOADOUT, killstreaks::JUGGERNAUT_MOVE_SPEED_SCALE)
}

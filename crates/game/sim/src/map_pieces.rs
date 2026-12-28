//! A sandbox map's own pieces that act on players: volumes that kill,
//! teleport or throw whoever walks in, and weapons lying in the map that come
//! back a while after they are taken. The server runs them; clients see the
//! results (moved players, dropped weapons) through the snapshot.

use crate::frame::FrameWorld;
use crate::world::Tick;
use crate::{ClientId, ClientLifecycle, PLAYER_MAXS, PLAYER_MINS};

/// What a volume does to a player inside it.
#[derive(Clone, Debug, PartialEq)]
pub enum MapVolumeKind {
    Kill,
    /// To `to`, facing `yaw`.
    Teleport { to: [f32; 3], yaw: f32 },
    /// Launched with `velocity`.
    Push { velocity: [f32; 3] },
    /// Once each time a player walks in: a weapon given, health filled, the
    /// moving props of a folder (by [`group_hash`]) set going.
    Trigger { give: String, heal: bool, moves: u32 },
    /// Use pressed inside it sets a folder's moving props going
    /// ([`crate::movers`]).
    Button { moves: u32 },
    /// `per_second` damage a second while inside, dealt every half second.
    Hurt { per_second: i32 },
}

/// A prop folder's name as the sim knows it (0 for none).
pub fn group_hash(name: &str) -> u32 {
    if name.is_empty() {
        return 0;
    }
    name.bytes().fold(2166136261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16777619)).max(1)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapVolume {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub kind: MapVolumeKind,
}

/// A weapon lying at `origin`, back `respawn_ms` after it is taken.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPickup {
    pub weapon: String,
    pub origin: [f32; 3],
    pub yaw: f32,
    pub respawn_ms: i32,
}

/// The most pickups a map keeps out at once: dropped weapons share a pool of
/// `G_MAX_DROPPED_WEAPONS`, and players' drops need room too.
pub const MAX_MAP_PICKUPS: usize = 10;

/// How far a jump pad lifts a player before throwing them.
const LAUNCH_LIFT: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PickupState {
    /// The dropped item standing for it, while it lies there.
    item: Option<i32>,
    /// When it comes back, once taken.
    ready_ms: i32,
}

pub(crate) fn touching(min: [f32; 3], max: [f32; 3], origin: [f32; 3]) -> bool {
    (0..3).all(|i| origin[i] + PLAYER_MAXS[i] >= min[i] && origin[i] + PLAYER_MINS[i] <= max[i])
}

pub(crate) fn advance(world: &mut FrameWorld, tick: Tick) {
    if !world.publishes_snapshot() {
        return;
    }
    if !world.map_volumes.is_empty() {
        advance_volumes(world, tick);
    }
    if !world.map_pickups.is_empty() {
        advance_pickups(world, tick);
    }
}

fn advance_volumes(world: &mut FrameWorld, tick: Tick) {
    let volumes = world.map_volumes.clone();
    let was_inside = std::mem::take(&mut world.map_volume_inside);
    let mut inside = Vec::new();
    for id in world.client_ids_sorted() {
        let Some(meta) = world.client_meta(id) else {
            continue;
        };
        if meta.lifecycle != ClientLifecycle::Alive {
            continue;
        }
        let life = meta.life_sequence;
        let Some(origin) = world.player(id).map(|ps| ps.origin) else {
            continue;
        };
        let touching: Vec<_> = volumes.iter().enumerate()
            .filter(|(_, volume)| touching(volume.min, volume.max, origin))
            .collect();
        if touching.iter().any(|(_, volume)| matches!(volume.kind, MapVolumeKind::Kill)) {
            kill(world, tick, id, life);
            continue;
        }

        // Hurt volumes stack. If one kills the player, skip the remaining effects.
        let every = (500 / crate::score::MATCH_TICK_MS).max(1);
        if tick.0.is_multiple_of(every) {
            for (_, volume) in &touching {
                if let MapVolumeKind::Hurt { per_second } = volume.kind && per_second > 0 {
                    hurt(world, tick, id, life, (per_second / 2).max(1));
                }
            }
        }
        if !world.client_meta(id).is_some_and(|meta| meta.lifecycle == ClientLifecycle::Alive) {
            continue;
        }

        for (index, volume) in &touching {
            let MapVolumeKind::Trigger { give, heal, moves } = &volume.kind else { continue };
            let entry = (*index, id, life);
            inside.push(entry);
            if was_inside.contains(&entry) {
                continue;
            }
            if let Some(weapon) = world.weapon_index_by_script_name(give) {
                crate::step::give_weapon_now(world, tick, id, weapon);
            }
            if *heal && let Some(ps) = world.player_mut(id) {
                ps.health = ps.max_health.max(ps.health);
            }
            if *moves != 0 {
                crate::movers::set_going(world, *moves);
            }
        }

        // Teleports take precedence over jump pads. Use file order within each kind.
        let destination = touching.iter().find_map(|(_, volume)| match volume.kind {
            MapVolumeKind::Teleport { to, yaw } => Some((to, yaw)),
            _ => None,
        });
        if let Some((to, yaw)) = destination {
            teleport(world, id, to, yaw);
            continue;
        }
        if let Some(velocity) = touching.iter().find_map(|(_, volume)| match volume.kind {
            MapVolumeKind::Push { velocity } => Some(velocity),
            _ => None,
        }) {
            let lifted = [origin[0], origin[1], origin[2] + LAUNCH_LIFT];
            if velocity[2] > 0.0 && !world.set_origin(id, lifted) {
                continue;
            }
            if let Some(ps) = world.player_mut(id) {
                ps.velocity = velocity;
                ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
            }
        }
    }
    world.map_volume_inside = inside;
}

fn kill(world: &mut FrameWorld, tick: Tick, id: ClientId, life: crate::identities::LifeSequence) {
    hurt(world, tick, id, life, 100_000);
}

/// The same for a trap, from outside.
pub(crate) fn burn(world: &mut FrameWorld, tick: Tick, id: ClientId, amount: i32) {
    if let Some(life) = world.client_meta(id).map(|meta| meta.life_sequence) {
        hurt(world, tick, id, life, amount);
    }
}

fn hurt(world: &mut FrameWorld, tick: Tick, id: ClientId, life: crate::identities::LifeSequence, amount: i32) {
    let attempt = crate::damage::DamageAttempt {
        source: crate::identities::DamageSource::Fall,
        pellet: crate::identities::PelletId(0),
        attacker: id,
        attacker_life: life,
        target: id,
        target_life: life,
        weapon: 0,
        amount,
        killcam_entity_start_time: 0,
        inflictor_origin: None,
        hitloc: 0,
    };
    let _ = crate::damage::apply_damage_attempt(world, tick, &attempt);
}

pub(crate) fn teleport(world: &mut FrameWorld, id: ClientId, to: [f32; 3], yaw: f32) {
    if !world.teleport(id, to) {
        return;
    }
    let cmd = world.old_cmd_angles(id);
    if let Some(ps) = world.player_mut(id) {
        let angles = [0.0, yaw, 0.0];
        ps.viewangles = angles;
        if let Some(cmd) = cmd {
            ps.delta_angles = std::array::from_fn(|axis| {
                angles[axis] - cmd[axis] as f32 * movement_iw4::SHORT2ANGLE
            });
        }
    }
}

fn advance_pickups(world: &mut FrameWorld, tick: Tick) {
    let now = crate::corpse::level_time_ms(tick);
    let pickups = world.map_pickups.clone();
    if world.map_pickup_state.len() != pickups.len() {
        world.map_pickup_state = vec![PickupState::default(); pickups.len()];
    }
    for (index, pickup) in pickups.iter().enumerate().take(MAX_MAP_PICKUPS) {
        let state = world.map_pickup_state[index];
        let Some(weapon) = world.weapon_index_by_script_name(&pickup.weapon) else {
            continue;
        };
        if let Some(number) = state.item {
            let still_there = world.dropped_item_by_number(number).is_some_and(|item| {
                item.state.index == weapon as i32 && !item.falling && item.origin == pickup.origin
            });
            if !still_there {
                world.map_pickup_state[index] = PickupState { item: None, ready_ms: now + pickup.respawn_ms };
            }
            continue;
        }
        if now < state.ready_ms {
            continue;
        }
        let number = crate::item::place_map_weapon(world, weapon, pickup.origin, pickup.yaw);
        world.map_pickup_state[index] = PickupState { item: number, ready_ms: now };
    }
}

//! Five's portals under way, and the alert that opens the Pack-a-Punch.

use super::*;
use crate::zombies_map::PACK_ZONE;

/// One cannot be used again by the same player for this long.
const COOLS_MS: i32 = 20_000;
/// How long the portals lead to the Pack-a-Punch, and how long the machine
/// stays out.
const ALERT_MS: i32 = 30_000;
const MACHINE_MS: i32 = 40_000;
const WALL_MS: i32 = 2_500;
/// Every switch thrown.
const FULL_ALERT: u8 = 5;

#[derive(Clone, Debug, Default)]
pub(super) struct GatewayHost {
    /// Zones someone has been in.
    reached: Vec<bool>,
    /// Who came out where, and when that ends.
    cooling: Vec<(ClientId, usize, i32)>,
    thrown: Vec<bool>,
    /// The first one through starts the clock.
    alert_until_ms: Option<i32>,
    /// The wall is turned from, until.
    wall: Option<(i32, i32)>,
    door_open: bool,
    /// A sale threw the switches, and they go back with it.
    sale: bool,
    glowing: bool,
}

/// Whether the Pack-a-Punch can be reached; always on maps that do not hide
/// it.
pub(super) fn pack_out(z: &Zombies) -> bool {
    z.map.gateways.is_none()
        || z.host
            .gateways
            .wall
            .is_some_and(|(from, _)| z.host.now_ms >= from + WALL_MS)
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], usize)> {
    let host = &z.host.gateways;
    z.map
        .gateways
        .iter()
        .filter(|_| z.view.power)
        .flat_map(|g| g.switches.iter().enumerate())
        .filter(|(i, _)| !host.thrown.get(*i).copied().unwrap_or(false))
        .map(|(i, s)| (s.origin, i))
        .collect()
}

fn turn(z: &mut Zombies, i: usize, down: bool, now: i32) {
    let handle = z
        .map
        .gateways
        .as_ref()
        .and_then(|g| g.switches.get(i)?.handle.clone());
    if let Some(piece) = handle {
        z.host.moves.push(Move {
            piece,
            start_ms: now,
            lasts_ms: 500,
            kind: if down { MoveKind::Open } else { MoveKind::Shut },
        });
    }
}

pub(super) fn throw(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(gates) = &map.gateways else {
        return;
    };
    z.host.gateways.thrown.resize(gates.switches.len(), false);
    if std::mem::replace(&mut z.host.gateways.thrown[i], true) {
        return;
    }
    play(
        world,
        tick,
        "zmb_defcon_switch",
        2046,
        gates.switches[i].origin,
    );
    turn(z, i, true, now);
    let thrown = z.host.gateways.thrown.iter().filter(|t| **t).count();
    z.view.alert = if thrown == gates.switches.len() {
        FULL_ALERT
    } else {
        thrown as u8 + 1
    };
    diag::info!(Sim, "zombies: alert {}", z.view.alert);
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.gateways = GatewayHost {
        reached: vec![false; map.zones.len()],
        ..GatewayHost::default()
    };
    z.view.alert = 1;
    if let Some(gates) = &map.gateways {
        for piece in gates
            .wall
            .iter()
            .chain(gates.switches.iter().filter_map(|s| s.handle.as_ref()))
        {
            place(world, piece, piece.origin, piece.angles);
        }
    }
}

/// Every switch at once, and the way there held open for as long as it takes.
pub(super) fn throw_all(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let Some(gates) = Arc::clone(&z.map).gateways.clone() else {
        return;
    };
    if z.host.gateways.alert_until_ms.is_some() {
        z.host.gateways.alert_until_ms = Some(now + ALERT_MS);
        return;
    }
    z.host.gateways.sale = z.view.alert < FULL_ALERT;
    for i in 0..gates.switches.len() {
        throw(world, tick, z, i, now);
    }
}

/// Turns everything on the wall by `yaw` about its pivot.
fn turn_wall(world: &mut FrameWorld, gates: &plan::Gateways, yaw: f32) {
    let (sin, cos) = yaw.to_radians().sin_cos();
    for piece in &gates.wall {
        let (x, y) = (
            piece.origin[0] - gates.pivot[0],
            piece.origin[1] - gates.pivot[1],
        );
        let to = [
            gates.pivot[0] + x * cos - y * sin,
            gates.pivot[1] + x * sin + y * cos,
            piece.origin[2],
        ];
        place(
            world,
            piece,
            to,
            [piece.angles[0], piece.angles[1] + yaw, piece.angles[2]],
        );
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(gates) = &map.gateways else {
        return;
    };
    let mut host = std::mem::take(&mut z.host.gateways);
    let players = world.players_on_foot();
    for (_, at) in &players {
        if let Some(zone) = map.zone_at(*at) {
            host.reached[zone] = true;
        }
    }
    host.cooling.retain(|c| now < c.2);
    let pack = map.zones.iter().position(|zone| zone.name == PACK_ZONE);
    let full = z.view.alert >= FULL_ALERT || host.alert_until_ms.is_some();
    if z.view.power && !std::mem::replace(&mut host.glowing, true) {
        for gate in &gates.all {
            let yaw = gate.lands.1.to_radians();
            let out = [yaw.cos(), yaw.sin(), 0.0];
            effect_facing(
                world,
                tick,
                "maps/zombie/fx_zombie_portal_nix_num",
                gate.mouth.origin,
                out,
            );
        }
    }
    if z.view.power {
        for (id, at) in &players {
            let Some(from) = gates.all.iter().position(|g| inside(g, *at)) else {
                continue;
            };
            if host.cooling.iter().any(|c| c.0 == *id && c.1 == from) {
                continue;
            }
            let to_pack = full && gates.all[from].zone != PACK_ZONE;
            let ways: Vec<usize> = (0..gates.all.len())
                .filter(|&i| {
                    let zone = gates.all[i].zone.as_str();
                    match () {
                        () if to_pack => zone == PACK_ZONE,
                        () if i == from || zone == PACK_ZONE => false,
                        () if gates.all[from].short => {
                            matches!(zone, "war_room_zone_north" | "conference_level1")
                        }
                        () => map
                            .zones
                            .iter()
                            .position(|z| z.name == zone)
                            .is_some_and(|z| host.reached[z]),
                    }
                })
                .collect();
            if ways.is_empty() {
                continue;
            }
            let to = ways[world.combat_rng_mut().next_index(ways.len())];
            effect(world, tick, "maps/zombie/fx_transporter_start", *at);
            play(world, tick, "evt_teleporter_out", 2046, *at);
            let (spot, yaw) = gates.all[to].lands;
            let spot = standing_room(world, spot).unwrap_or(spot);
            crate::map_pieces::teleport(world, *id, spot, yaw);
            effect(world, tick, "maps/zombie/fx_transporter_beam", spot);
            play(world, tick, "evt_teleporter_go", 2046, spot);
            host.cooling.push((*id, to, now + COOLS_MS));
            diag::info!(
                Sim,
                "zombies: client {} goes from portal {from} to {to}, at {spot:?}",
                id.0
            );
            if to_pack && host.alert_until_ms.is_none() {
                host.alert_until_ms = Some(now + ALERT_MS);
            }
            if to_pack && host.wall.is_none() {
                host.wall = Some((now, now + ALERT_MS + MACHINE_MS));
                play(
                    world,
                    tick,
                    "evt_packapunch_revolve_start",
                    2046,
                    gates.pivot,
                );
            }
        }
    }
    if host.sale && now >= z.view.bonfire_until_ms {
        host.sale = false;
        if host.alert_until_ms.is_none() {
            for i in 0..gates.switches.len() {
                if std::mem::take(&mut host.thrown[i]) {
                    turn(z, i, false, now);
                }
            }
            z.view.alert = 1;
        }
    }
    if let Some(until) = host.alert_until_ms {
        let left = (until - now).max(0);
        z.view.alert =
            1 + (left * i32::from(FULL_ALERT - 1) + ALERT_MS - 1).div_euclid(ALERT_MS) as u8;
        if left == 0 {
            host.alert_until_ms = None;
            for i in 0..gates.switches.len() {
                if std::mem::take(&mut host.thrown[i]) {
                    turn(z, i, false, now);
                }
            }
            if let Some(door) = gates.way_out {
                open_door(world, tick, z, door, now);
                host.door_open = true;
            }
        }
    }
    // Its room shuts behind the last one out.
    if host.door_open
        && host.alert_until_ms.is_none()
        && let Some(door) = gates.way_out
        && !players
            .iter()
            .any(|(_, at)| map.zone_at(*at) == pack || near_door(&map.doors[door], *at))
    {
        host.door_open = false;
        shut_door(world, tick, z, door, now);
    }
    if let Some((from, until)) = host.wall {
        let shut = until + WALL_MS;
        if now < from + WALL_MS + 100 {
            turn_wall(
                world,
                gates,
                180.0 * ((now - from) as f32 / WALL_MS as f32).min(1.0),
            );
        } else if now >= until && !matches!(z.host.pack, PackState::Idle) {
            host.wall = Some((from, now + 200));
        } else if now >= until {
            turn_wall(
                world,
                gates,
                180.0 + 180.0 * ((now - until) as f32 / WALL_MS as f32).min(1.0),
            );
            if now >= shut {
                host.wall = None;
            }
        }
    }
    z.host.gateways = host;
}

fn near_door(door: &plan::Door, at: [f32; 3]) -> bool {
    door.pieces
        .iter()
        .any(|p| dist2(p.origin, at) < 110.0 * 110.0)
}

fn inside(gate: &plan::Gateway, at: [f32; 3]) -> bool {
    match gate.bounds {
        Some((lo, hi)) => {
            (0..2).all(|i| at[i] + 15.0 >= lo[i] && at[i] - 15.0 <= hi[i])
                && at[2] + 70.0 >= lo[2]
                && at[2] <= hi[2]
        }
        None => dist2(gate.mouth.origin, at) < 40.0 * 40.0,
    }
}

/// Opened once, a door is shut again.
fn shut_door(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, index: usize, now: i32) {
    z.view.open[index] = false;
    let map = Arc::clone(&z.map);
    for piece in &map.doors[index].pieces {
        solid(world, piece, true);
        z.host.moves.push(Move {
            piece: piece.clone(),
            start_ms: now,
            lasts_ms: 250,
            kind: MoveKind::Shut,
        });
        play(world, tick, "door_rotate_open", 2046, piece.origin);
    }
}

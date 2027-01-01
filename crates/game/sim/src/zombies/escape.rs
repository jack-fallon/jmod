//! Mob of the Dead's way off the island. A ghost brings the warden's key
//! down; the key opens five locks, behind which the plane's parts are; the
//! plane takes everyone aboard to the bridge, and the chairs there bring
//! them back. Every flight after the first takes five cans of fuel.

use super::plan::{Escape, THINGS};
use super::*;

const KEY: &str = "quest_key1_p6_zm_al_key";
const CLOTH: &str = "plane_cloth";
const STEERING: &str = "plane_steering";
const RIGGING: &str = "plane_rigging";
const FUEL: &str = "refuelable_plane_fuel";
/// Where the laundry leaves the cloth.
const CLOTH_LIES: [f32; 3] = [1586.0, 10598.0, 1192.0];
const STEERING_RISES: f32 = 512.0;
const DRYER_BOX: &str = "laundry_power_switch_afterlife";
const DRYER_MS: i32 = 30_000;
/// The least the laundry has to send.
const DRYER_SENDS: u32 = 20;
const ELEVATOR_FALLS: f32 = 768.0;
const COUNTDOWN_MS: i32 = 10_000;
const LAST_MS: i32 = 3_000;
const FALLS_MS: i32 = 2_250;
const CHAIRS_MS: i32 = 60_000;
const ELECTRIC_MS: i32 = 8_150;
const FENCE_HURTS: i32 = 4;
/// Codes that mean something else, and so are never the elevator's.
const TAKEN: [[u8; 3]; 6] = [
    [1, 1, 5],
    [9, 3, 5],
    [3, 8, 6],
    [4, 8, 1],
    [1, 0, 1],
    [8, 7, 2],
];
/// Below this is only the bridge.
const BRIDGE_BELOW: f32 = -5_000.0;
const SEATS: [[f32; 3]; 4] = [
    [-8.0, -47.0, 5.0],
    [-8.0, 47.0, 5.0],
    [-8.0, -94.0, 5.0],
    [-8.0, 94.0, 5.0],
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// On the ground, for parts or for fuel.
    #[default]
    Grounded,
    Ready,
    /// Someone is aboard: it leaves then.
    Counting(i32),
    Climbs(f32),
    Nears(f32),
    Falls(i32),
    /// Everyone is at the bridge, since then.
    Bridge(i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct EscapeHost {
    stage: Stage,
    flights: u32,
    riders: Vec<(ClientId, usize)>,
    key_side: usize,
    /// When the key is all the way down.
    key_ms: Option<i32>,
    opened: [bool; 5],
    dryer_until_ms: Option<i32>,
    dried: bool,
    /// The digits the clues give, and those the tubes show.
    code: [u8; 3],
    tubes: [u8; 3],
    solved: bool,
    swapped: bool,
    chairs: bool,
    sat: Vec<(ClientId, usize, i32)>,
    fence_ms: i32,
    ticked: i32,
    /// How many wardens are still to come at the bridge.
    wardens: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EscapeUse {
    Unlock(usize),
    /// It has a lock, and they no key.
    Locked,
    Laundry,
    Board,
    Chair(usize),
    /// A ghost's, and nobody comes back from it.
    Last,
}

impl EscapeUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Unlock(_) => 15,
            Self::Locked => 16,
            Self::Laundry => 17,
            Self::Board | Self::Last => 18,
            Self::Chair(_) => 19,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn show(world: &mut FrameWorld, piece: &Piece, here: bool) {
    let at = if here { piece.origin } else { sunk(piece) };
    place(world, piece, at, piece.angles);
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(escape) = &map.second.escape else {
        return;
    };
    let rng = world.combat_rng_mut();
    let key_side = rng.next_index(2);
    let code = loop {
        let code: [u8; 3] = std::array::from_fn(|_| rng.next_index(10) as u8);
        let apart = code[0] != code[1] && code[1] != code[2] && code[0] != code[2];
        if apart && !TAKEN.contains(&code) && code != [0; 3] {
            break code;
        }
    };
    z.host.escape = EscapeHost {
        key_side,
        code,
        ..EscapeHost::default()
    };
    for name in [KEY, CLOTH, STEERING] {
        benches::put_away(world, z, name);
    }
    for i in 1..=5 {
        benches::put_away(world, z, &format!("{FUEL}{i}"));
    }
    if let Some(decoy) = &escape.decoy {
        show(world, decoy, false);
    }
    for (i, digits) in escape.tubes.iter().enumerate() {
        show_digit(world, digits, z.host.escape.tubes[i]);
    }
    for (i, digits) in escape.clues.iter().enumerate() {
        show_digit(world, digits, code[i]);
    }
    for plane in escape.plane.iter().chain(&escape.falling) {
        show(world, plane, false);
    }
    for (_, chair) in &escape.chairs {
        show(world, chair, false);
    }
    diag::info!(
        Sim,
        "zombies: the key hangs {}, the elevator's code is {code:?}",
        ["west", "east"][key_side]
    );
}

fn show_digit(world: &mut FrameWorld, digits: &[Piece], which: u8) {
    for (d, piece) in digits.iter().enumerate() {
        show(world, piece, d == usize::from(which));
    }
}

/// Whether the plane's own bench has anything to do now: `fuel`, or parts.
pub(super) fn wants(z: &Zombies, fuel: bool) -> bool {
    z.host.escape.stage == Stage::Grounded && fuel == (z.host.escape.flights > 0)
}

/// The plane has all it needs.
pub(super) fn is_whole(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(escape) = &map.second.escape else {
        return;
    };
    z.host.escape.stage = Stage::Ready;
    if let Some(bare) = &escape.bare {
        show(world, bare, false);
    }
    if let Some(plane) = &escape.plane {
        show(world, plane, true);
    }
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], EscapeUse)> {
    let mut out = Vec::new();
    let Some(escape) = &z.map.second.escape else {
        return out;
    };
    let host = &z.host.escape;
    if z.player(id).is_none_or(|p| p.spirit > 0) {
        let ready = matches!(host.stage, Stage::Grounded | Stage::Ready);
        if ready && reckoning::boards(z) && z.view.players.iter().all(|p| !p.down) {
            out.push((escape.board, EscapeUse::Last));
        }
        return out;
    }
    let key = benches::is_found(z, KEY);
    for (i, door) in escape.doors.iter().enumerate() {
        if !host.opened[i] {
            let what = if key {
                EscapeUse::Unlock(i)
            } else {
                EscapeUse::Locked
            };
            out.push((door.origin, what));
        }
    }
    if !host.dried && host.dryer_until_ms.is_none() && afterlife::is_lit(z, DRYER_BOX) {
        out.push((escape.dryer, EscapeUse::Laundry));
    }
    let room = host.riders.len() < SEATS.len() && !host.riders.iter().any(|r| r.0 == id);
    if room && matches!(host.stage, Stage::Ready | Stage::Counting(_)) {
        out.push((escape.board, EscapeUse::Board));
    }
    if host.chairs && !host.sat.iter().any(|s| s.0 == id) {
        for (i, (at, _)) in escape.chairs.iter().enumerate() {
            if !host.sat.iter().any(|s| s.1 == i) {
                out.push((*at, EscapeUse::Chair(i)));
            }
        }
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: EscapeUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(escape) = &map.second.escape else {
        return;
    };
    match what {
        EscapeUse::Locked => {}
        EscapeUse::Unlock(i) => unlock(world, tick, z, escape, i, now),
        EscapeUse::Laundry => {
            z.host.escape.dryer_until_ms = Some(now + DRYER_MS);
            if let Some(clip) = &escape.dryer_clip {
                solid(world, clip, false);
            }
            floors::cue(z, "fxanim_dryer_start");
            play(world, tick, "evt_dryer_start", 2046, escape.dryer);
            z.host.to_spawn = z.host.to_spawn.max(DRYER_SENDS);
            diag::info!(Sim, "zombies: the laundry runs");
        }
        EscapeUse::Board => {
            let taken = |s: usize| z.host.escape.riders.iter().any(|r| r.1 == s);
            let Some(seat) = (0..SEATS.len()).find(|s| !taken(*s)) else {
                return;
            };
            z.host.escape.riders.push((id, seat));
            world.carried.push(id);
            if z.host.escape.stage == Stage::Ready {
                z.host.escape.stage = Stage::Counting(now + COUNTDOWN_MS);
            }
            diag::info!(Sim, "zombies: client {} boards the plane", id.0);
        }
        EscapeUse::Last => {
            afterlife::all_back(world, tick, z);
            for (seat, (id, _)) in world.players_on_foot().into_iter().enumerate() {
                z.host.escape.riders.push((id, seat % SEATS.len()));
                world.carried.push(id);
            }
            is_whole(world, z);
            z.host.escape.stage = Stage::Counting(now + LAST_MS);
            reckoning::departs(z);
            diag::info!(Sim, "zombies: the last flight");
        }
        EscapeUse::Chair(i) => {
            z.host.escape.sat.push((id, i, now + ELECTRIC_MS));
            world.carried.push(id);
            if let Some(ps) = world.player_mut(id) {
                ps.delta_angles[1] += escape.chairs[i].1.angles[1] - ps.viewangles[1];
            }
            let at = escape.chairs[i].0;
            play(world, tick, "zmb_electric_chair_2d", id.0 as i32, at);
            diag::info!(Sim, "zombies: client {} takes chair {i}", id.0);
        }
    }
}

fn unlock(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    escape: &Escape,
    i: usize,
    now: i32,
) {
    let door = &escape.doors[i];
    z.host.escape.opened[i] = true;
    if let Some(lock) = &door.lock {
        show(world, lock, false);
        effect(
            world,
            tick,
            "maps/zombie_alcatraz/fx_alcatraz_unlock_door",
            lock.origin,
        );
    }
    play(world, tick, "zmb_quest_key_unlock", 2046, door.origin);
    let sound = if i == 4 {
        "zmb_cabinet_door"
    } else {
        "zmb_chainlink_open"
    };
    play(world, tick, sound, 2046, door.origin);
    for piece in &door.pieces {
        slide(world, z, piece, true, now);
    }
    if i == 4 {
        benches::release(world, z, STEERING, |at| {
            [at[0], at[1], at[2] + STEERING_RISES]
        });
    }
    // Zombies find their ways again.
    z.host.recheck_doors_ms = Some(now + 600);
    diag::info!(Sim, "zombies: lock {} is open", i + 1);
}

fn slide(world: &mut FrameWorld, z: &mut Zombies, piece: &Piece, open: bool, now: i32) {
    solid(world, piece, !open);
    z.host.moves.push(Move {
        piece: piece.clone(),
        start_ms: now,
        lasts_ms: if piece.motion == Motion::Vanish {
            0
        } else {
            500
        },
        kind: if open { MoveKind::Open } else { MoveKind::Shut },
    });
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(escape) = &map.second.escape else {
        return;
    };
    advance_key(world, tick, z, escape, now);
    advance_tubes(world, tick, z, escape, now);
    // The docks' two gates trade places when a ghost asks.
    if afterlife::is_lit(z, "cable_puzzle_gate_afterlife") {
        afterlife::darken(world, z, "cable_puzzle_gate_afterlife");
        z.host.escape.swapped ^= true;
        let swapped = z.host.escape.swapped;
        if let Some(gate) = &escape.gate {
            slide(world, z, gate, swapped, now);
        }
        if z.host.escape.opened[3] {
            for gate in &escape.doors[3].pieces {
                slide(world, z, gate, !swapped, now);
            }
        }
        let at = escape.doors[3].origin;
        play(world, tick, "zmb_chainlink_open", 2046, at);
    }
    if let Some(until) = z.host.escape.dryer_until_ms {
        if now >= until - DRYER_MS + 1_000 {
            floors::cue(z, "fxanim_dryer_idle_start");
        }
        if now >= until {
            z.host.escape.dryer_until_ms = None;
            z.host.escape.dried = true;
            floors::cue(z, "fxanim_dryer_end_start");
            play(world, tick, "evt_dryer_stop", 2046, escape.dryer);
            benches::release(world, z, CLOTH, |_| CLOTH_LIES);
            diag::info!(Sim, "zombies: the laundry is done");
        }
    }
    // The fence is live while any of its generators runs.
    let runs = (1..=3).any(|i| !afterlife::is_lit(z, &format!("generator_panel_{i}_afterlife")));
    if runs && now >= z.host.escape.fence_ms {
        z.host.escape.fence_ms = now + 250;
        for (id, at) in world.players_on_foot() {
            let whole = z.player(id).is_some_and(|p| p.spirit == 0 && !p.down);
            if whole && escape.fence.holds(at) {
                z.host.harm.push((id, FENCE_HURTS, at));
            }
        }
    }
    fly(world, tick, z, escape, now);
    advance_bridge(world, tick, z, escape, now);
}

fn advance_key(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    let side = z.host.escape.key_side;
    let name = ["west", "east"][side];
    match z.host.escape.key_ms {
        None if afterlife::is_lit(z, &format!("master_key_pulley_{name}")) => {
            z.host.escape.key_ms = Some(now + 3_000);
            floors::cue(
                z,
                [
                    "fxanim_west_pulley_down_start",
                    "fxanim_east_pulley_down_start",
                ][side],
            );
            let at = escape.key.get(side).copied().unwrap_or_default();
            play(world, tick, "zmb_quest_generator_panel_spark", 2046, at);
        }
        Some(when) if now >= when && when > 0 => {
            z.host.escape.key_ms = Some(0);
            let at = escape.key.get(side).copied().unwrap_or_default();
            benches::release(world, z, KEY, |_| at);
            diag::info!(Sim, "zombies: the warden's key is down at {at:?}");
        }
        _ => {}
    }
}

fn advance_tubes(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    for i in 0..3 {
        let name = format!("nixie_tube_trigger_{}", i + 1);
        if !afterlife::is_lit(z, &name) {
            continue;
        }
        afterlife::darken(world, z, &name);
        if reckoning::tube(world, tick, z, i, now) {
            continue;
        }
        if z.host.escape.solved || !z.host.escape.opened[2] {
            continue;
        }
        let digit = (z.host.escape.tubes[i] + 1) % 10;
        z.host.escape.tubes[i] = digit;
        if let Some(digits) = escape.tubes.get(i) {
            show_digit(world, digits, digit);
        }
        play(
            world,
            tick,
            "zmb_quest_nixie_count",
            2046,
            escape.doors[2].origin,
        );
        if z.host.escape.tubes == z.host.escape.code {
            solve(world, tick, z, escape, now);
        }
    }
}

/// Tube `i` shows `digit`, or its next one; what all three show then.
pub(super) fn turn(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    i: usize,
    digit: Option<u8>,
) -> [u8; 3] {
    let map = Arc::clone(&z.map);
    let digit = digit.unwrap_or((z.host.escape.tubes[i] + 1) % 10);
    z.host.escape.tubes[i] = digit;
    if let Some(escape) = &map.second.escape {
        if let Some(digits) = escape.tubes.get(i) {
            show_digit(world, digits, digit);
        }
        let at = escape.doors[2].origin;
        play(world, tick, "zmb_quest_nixie_count", 2046, at);
    }
    z.host.escape.tubes
}

pub(super) fn flights(z: &Zombies) -> u32 {
    z.host.escape.flights
}

/// No warden is still to come at the bridge.
pub(super) fn calm(z: &Zombies) -> bool {
    z.host.escape.wardens == 0
}

pub(super) fn board_at(z: &Zombies) -> [f32; 3] {
    z.map.second.escape.as_ref().map_or([0.0; 3], |e| e.board)
}

/// The elevator comes down with what stands on it.
fn solve(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    z.host.escape.solved = true;
    play(
        world,
        tick,
        "zmb_quest_nixie_success",
        2046,
        escape.doors[2].origin,
    );
    if let Some(car) = &escape.elevator {
        play(world, tick, "zmb_quest_elevator_move", 2046, car.origin);
        z.host.moves.push(Move {
            piece: car.clone(),
            start_ms: now,
            lasts_ms: 3_000,
            kind: MoveKind::Shift(0.0, -ELEVATOR_FALLS),
        });
        for cap in world.entity_collision_capabilities_mut() {
            for brush in &mut cap.linked_brushes {
                if brush.cmodel_handle == car.cmodel {
                    brush.origin[2] = car.origin[2] - ELEVATOR_FALLS;
                }
            }
        }
    }
    for gate in &escape.elevator_shut {
        slide(world, z, gate, true, now + 3_000);
    }
    benches::release(world, z, RIGGING, |at| {
        [at[0], at[1], at[2] - ELEVATOR_FALLS]
    });
    diag::info!(Sim, "zombies: the elevator comes down");
}

pub(super) fn at_bridge(world: &FrameWorld) -> bool {
    let mut there = world.players_on_foot().into_iter();
    there.any(|p| p.1[2] < BRIDGE_BELOW)
}

/// Another warden joins them there.
pub(super) fn another(z: &mut Zombies) {
    z.host.escape.wardens += 1;
}

fn seated(world: &mut FrameWorld, id: ClientId, at: [f32; 3], speed: [f32; 3]) {
    if let Some(ps) = world.player_mut(id) {
        ps.origin = at;
        ps.velocity = speed;
        ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
    }
}

fn fly(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    let Some(plane) = &escape.plane else { return };
    let here: Vec<ClientId> = world.players_on_foot().iter().map(|p| p.0).collect();
    let (left, rode): (Vec<_>, Vec<_>) = std::mem::take(&mut z.host.escape.riders)
        .into_iter()
        .partition(|(id, _)| !here.contains(id));
    for (id, _) in left {
        world.carried.retain(|c| *c != id);
    }
    z.host.escape.riders = rode;
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    let (at, angles, ahead) = match z.host.escape.stage {
        Stage::Grounded | Stage::Ready | Stage::Bridge(_) => return,
        Stage::Counting(when) => {
            if now >= when {
                z.host.escape.stage = Stage::Climbs(0.0);
                play(world, tick, "zmb_plane_takeoff", 2046, plane.origin);
                diag::info!(
                    Sim,
                    "zombies: the plane leaves with {} aboard",
                    z.host.escape.riders.len()
                );
            } else if (when - now) / 1_000 != z.host.escape.ticked {
                z.host.escape.ticked = (when - now) / 1_000;
                play(world, tick, "zmb_plane_countdown_tick", 2046, plane.origin);
            }
            (plane.origin, plane.angles, 0.0)
        }
        Stage::Climbs(far) | Stage::Nears(far) => {
            let climbs = matches!(z.host.escape.stage, Stage::Climbs(_));
            let track = if climbs {
                &escape.climb
            } else {
                &escape.approach
            };
            match minecart::along(track, far) {
                Some((at, _, speed)) => {
                    let far = far + speed.max(90.0) * step;
                    z.host.escape.stage = if climbs {
                        Stage::Climbs(far)
                    } else {
                        Stage::Nears(far)
                    };
                    let [pitch, yaw] = minecart::heading(track, far, [0.0, plane.angles[1]]);
                    (at, [pitch * 0.4, yaw, 0.0], speed)
                }
                None if climbs => {
                    z.host.escape.stage = Stage::Nears(0.0);
                    return;
                }
                None => {
                    z.host.escape.stage = Stage::Falls(now);
                    for (id, _) in &z.host.escape.riders {
                        play(world, tick, "zmb_plane_fall", id.0 as i32, plane.origin);
                    }
                    return;
                }
            }
        }
        Stage::Falls(since) => {
            let [from, to] = [0, 1].map(|i| escape.crash.get(i).copied().unwrap_or_default());
            let t = (now - since) as f32 / FALLS_MS as f32;
            if t >= 1.0 {
                land(world, tick, z, escape, now);
                return;
            }
            let at = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
            (at, [80.0, 180.0 + (now - since) as f32 * 0.04, 0.0], 0.0)
        }
    };
    place(world, plane, at, angles);
    for (id, seat) in z.host.escape.riders.clone() {
        let to = minecart::aboard(at, [angles[0], angles[1]], SEATS[seat]);
        let speed = minecart::aboard([0.0; 3], [angles[0], angles[1]], [ahead, 0.0, 0.0]);
        seated(world, id, to, speed);
    }
}

fn land(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    let Some(plane) = &escape.plane else { return };
    show(world, plane, false);
    for (id, seat) in std::mem::take(&mut z.host.escape.riders) {
        world.carried.retain(|c| *c != id);
        let Some((at, yaw)) = escape.lands.get(seat).copied() else {
            continue;
        };
        if let Some(ps) = world.player_mut(id) {
            ps.velocity = [0.0; 3];
        }
        world.teleport(id, [at[0], at[1], at[2] + 2.0]);
        if let Some(ps) = world.player_mut(id) {
            ps.delta_angles[1] += yaw - ps.viewangles[1];
        }
        if let Some(host) = z.host_mut(id) {
            host.safe_until_ms = now + 5_000;
        }
        diag::info!(Sim, "zombies: client {} is at the bridge", id.0);
    }
    let crash = escape.crash.last().copied().unwrap_or_default();
    play(world, tick, "zmb_plane_crash", 2046, crash);
    let last = reckoning::lands(z, now);
    let host = &mut z.host.escape;
    host.stage = Stage::Bridge(now);
    host.flights += 1;
    host.wardens = last.unwrap_or(host.flights.min(4));
}

fn advance_bridge(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, escape: &Escape, now: i32) {
    let Stage::Bridge(since) = z.host.escape.stage else {
        return;
    };
    if z.host.escape.wardens > 0 && now - since > 1_500 {
        z.host.escape.wardens -= 1;
        let spots: Vec<[f32; 3]> = z
            .map
            .second
            .wardens
            .iter()
            .copied()
            .filter(|at| at[2] < BRIDGE_BELOW)
            .collect();
        if !spots.is_empty() {
            let at = spots[world.combat_rng_mut().next_index(spots.len())];
            brutus::send(world, tick, z, Some(at), now);
        }
    }
    if !z.host.escape.chairs && !reckoning::is_last(z) && now - since >= CHAIRS_MS {
        z.host.escape.chairs = true;
        for (at, chair) in &escape.chairs {
            show(world, chair, true);
            effect(
                world,
                tick,
                "maps/zombie_alcatraz/fx_alcatraz_elec_chair_electrode",
                *at,
            );
        }
        diag::info!(Sim, "zombies: the chairs are there");
    }
    let sat = std::mem::take(&mut z.host.escape.sat);
    for (id, i, until) in sat {
        let chair = &escape.chairs[i].1;
        if now < until {
            let at = [
                chair.origin[0] + 14.0,
                chair.origin[1],
                chair.origin[2] - 12.0,
            ];
            seated(world, id, at, [0.0; 3]);
            z.host.escape.sat.push((id, i, until));
            continue;
        }
        world.carried.retain(|c| *c != id);
        let bodies = &z.map.second.afterlife.bodies;
        let home = bodies.get(i % bodies.len().max(1)).copied();
        if let Some((at, _)) = home {
            world.teleport(id, at);
        }
        // Back in the cells, and out of their body.
        afterlife::sent_back(world, tick, z, id, home);
        diag::info!(Sim, "zombies: client {} is back from the bridge", id.0);
    }
    let deep = |at: [f32; 3]| at[2] < BRIDGE_BELOW;
    let any = world.players_on_foot().iter().any(|p| deep(p.1));
    if any || !z.host.escape.sat.is_empty() || now - since < 5_000 {
        return;
    }
    // Nobody is left there: it stands on the roof again, dry.
    for (_, chair) in &escape.chairs {
        show(world, chair, false);
    }
    if let Some(bare) = &escape.bare {
        show(world, bare, true);
    }
    z.host.escape.chairs = false;
    z.host.escape.stage = Stage::Grounded;
    if let Some(fuel) = THINGS
        .iter()
        .position(|t| t.parts.first().is_some_and(|p| p.0.starts_with(FUEL)))
    {
        benches::again(world, z, fuel);
    }
    crate::creatures::take_all_where(world, deep);
    diag::info!(Sim, "zombies: the plane wants fuel");
}

/// Testing: whatever the way out waits for next is done.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(escape) = &map.second.escape else {
        return;
    };
    match z.host.escape.stage {
        Stage::Grounded => {
            for i in 0..5 {
                if !z.host.escape.opened[i] {
                    unlock(world, tick, z, escape, i, now);
                }
            }
            if !z.host.escape.solved {
                solve(world, tick, z, escape, now);
            }
        }
        Stage::Counting(when) => z.host.escape.stage = Stage::Counting(when.min(now + 1_000)),
        Stage::Bridge(_) => z.host.escape.stage = Stage::Bridge(now - CHAIRS_MS),
        _ => {}
    }
}

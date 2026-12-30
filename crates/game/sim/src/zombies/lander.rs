//! Ascension's lander under way, and the launch it authorizes.

use super::lifts::{plus, solid_at};
use super::*;
use crate::zombies_map::{Lander, LanderPad};

const COST: i32 = 250;
const GATES_MS: i32 = 1_000;
const RISES_MS: i32 = 3_500;
const ROUND_MS: i32 = 2_000;
const FLIES_MS: i32 = 7_000;
/// It hangs there before the match's own way down begins, and how long that
/// takes.
const HANGS_MS: i32 = 1_500;
const DOWN_MS: i32 = 8_000;
const RESTS_MS: i32 = 30_000;
/// How near its middle someone rides along.
const HOLDS: f32 = 96.0;
const CRUSHES: f32 = 80.0;
/// Where the four it takes stand.
const SEATS: [[f32; 3]; 4] = [
    [-36.0, -36.0, 1.0],
    [36.0, 36.0, 1.0],
    [36.0, -36.0, 1.0],
    [-36.0, 36.0, 1.0],
];
/// The gates sink this far into the floor.
const GATE_SINKS: f32 = -44.0;

/// The launch: arms off, a count of five, up, and the door.
const COUNT_MS: i32 = 5_000;
const LIFTOFF_MS: i32 = 10_000;
const CLEAR_MS: i32 = 21_000;
/// The floor its flames strike.
const PIT_FLOOR: f32 = -325.0;
const GONE_MS: i32 = 60_000;

/// The lander as everyone sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LanderView {
    /// The pad it stands on, or leaves.
    pub pad: u8,
    /// Where it is going, while it does.
    pub to: u8,
    pub moving: bool,
}

#[derive(Clone, Copy, Debug)]
struct Flight {
    since: i32,
    to: usize,
    aboard: bool,
    landing: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct LanderHost {
    flight: Option<Flight>,
    ready_ms: i32,
    riders: Vec<(ClientId, [f32; 3])>,
    /// It is ridden only once someone has called it.
    called: bool,
    /// Pads whose zone someone has been in.
    reached: Vec<bool>,
    /// Pads it was ridden from.
    ridden: Vec<bool>,
    launched_ms: Option<i32>,
    counted: i32,
    opened: bool,
    hums_ms: i32,
    comes_in: ComesIn,
}

/// The match begins aboard it, on its way down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum ComesIn {
    #[default]
    Waits,
    Since(i32),
    Done,
}

/// What can be done about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LanderUse {
    Ride,
    Call(usize),
    Launch,
    /// The button before all three pads were flown from.
    Waits,
}

/// The way it flies because someone called it, and whether anybody is on it.
pub(super) fn called(z: &Zombies) -> Option<(usize, usize, bool)> {
    let (flight, view) = (z.host.lander.flight.as_ref()?, z.view.lander?);
    let ridden = !z.host.lander.riders.is_empty();
    (!flight.aboard).then_some((usize::from(view.pad), flight.to, ridden))
}

/// Slow at both ends.
fn eased(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where it is `ms` after its gates shut, and whether it is there.
fn way(from: &LanderPad, to: &LanderPad, ms: i32) -> ([f32; 3], bool) {
    let mut stops = vec![(from.hub, RISES_MS)];
    stops.extend(from.via.map(|v| (v, ROUND_MS)));
    stops.extend(to.via.map(|v| (v, FLIES_MS - ROUND_MS)));
    stops.push((to.hub, if to.via.is_some() { ROUND_MS } else { FLIES_MS }));
    stops.push((to.at, to.sets_down_ms));
    let (mut left, mut last) = (ms.max(0), from.at);
    for (stop, lasts) in stops {
        if left < lasts {
            let t = eased(left as f32 / lasts as f32);
            return (
                std::array::from_fn(|i| last[i] + (stop[i] - last[i]) * t),
                false,
            );
        }
        left -= lasts;
        last = stop;
    }
    (to.at, true)
}

fn sets_down_at(from: &LanderPad) -> i32 {
    RISES_MS + FLIES_MS + from.via.map_or(0, |_| ROUND_MS)
}

fn off(lander: &Lander, at: [f32; 3]) -> [f32; 3] {
    let home = lander.cab[0].origin;
    std::array::from_fn(|i| at[i] - home[i])
}

fn solids(state: &mut crate::world::SimState, lander: &Lander, view: LanderView) {
    let off = off(lander, lander.pads[usize::from(view.pad)].at);
    for piece in lander.cab.iter().filter(|p| p.cmodel != 0) {
        // Riders hang on, and nothing must catch them.
        let at = if view.moving {
            sunk(piece)
        } else {
            plus(piece.origin, off)
        };
        solid_at(state, piece.cmodel, at);
    }
    for gate in lander.gates.iter().filter(|p| p.cmodel != 0) {
        solid_at(state, gate.cmodel, sunk(gate));
    }
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some((map, view)) = state
        .zombies
        .as_ref()
        .and_then(|z| Some((Arc::clone(&z.map), z.view.lander?)))
    else {
        return;
    };
    if let Some(lander) = map
        .lander
        .as_ref()
        .filter(|l| usize::from(view.pad) < l.pads.len())
    {
        solids(state, lander, view);
    }
}

/// `shut` is how far its gates are up.
fn pose(world: &mut FrameWorld, lander: &Lander, at: [f32; 3], shut: f32, speed: [f32; 3]) {
    let by = off(lander, at);
    let sink = [0.0, 0.0, GATE_SINKS * (1.0 - shut)];
    let parts = lander.cab.iter().map(|p| (p, by));
    let gates = lander.gates.iter().map(|p| (p, plus(by, sink)));
    for (piece, by) in parts.chain(gates) {
        place(world, piece, plus(piece.origin, by), piece.angles);
        if let Some(mover) = mover_of(world, piece) {
            mover.state.tr_delta = speed;
        }
    }
}

/// `open` is how far its halves are apart and its lid up.
fn pose_pad(world: &mut FrameWorld, pad: &LanderPad, open: f32) {
    for (piece, by) in pad.leaves.iter().chain(&pad.cap) {
        place(
            world,
            piece,
            plus(piece.origin, by.map(|d| d * open)),
            piece.angles,
        );
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(lander) = &map.lander else {
        return;
    };
    let view = LanderView {
        pad: lander.hub as u8,
        to: lander.hub as u8,
        moving: false,
    };
    z.view.lander = Some(view);
    z.host.lander = LanderHost {
        reached: vec![false; lander.pads.len()],
        ridden: vec![z.host.hurried; lander.pads.len()],
        ..LanderHost::default()
    };
    pose(world, lander, lander.pads[lander.hub].at, 0.0, [0.0; 3]);
    solids(world, lander, view);
    for (i, pad) in lander.pads.iter().enumerate() {
        pose_pad(world, pad, f32::from(i != lander.hub));
    }
    for piece in lander.rocket.iter().chain(&lander.gantry) {
        place(world, piece, piece.origin, piece.angles);
    }
}

/// Testing: as if every pad had been flown from.
pub(super) fn authorize(z: &mut Zombies) {
    z.host.lander.ridden.fill(true);
}

fn authorized(z: &Zombies, lander: &Lander) -> bool {
    z.host
        .lander
        .ridden
        .iter()
        .enumerate()
        .all(|(i, ridden)| *ridden || i == lander.hub)
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], Option<LanderUse>)> {
    let (Some(lander), Some(view)) = (&z.map.lander, z.view.lander) else {
        return Vec::new();
    };
    let host = &z.host.lander;
    let pad = &lander.pads[usize::from(view.pad)];
    let rides = plus(pad.at, [0.0, 0.0, 32.0]);
    let calls = lander
        .pads
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != usize::from(view.pad));
    let mut out = Vec::new();
    // `None` is a thing that wants power first.
    if !z.view.power {
        out.push((rides, None));
        out.extend(calls.map(|(_, p)| (p.call, None)));
        out.push((lander.launch, None));
        return out;
    }
    if !view.moving && z.host.now_ms >= host.ready_ms {
        if host.called {
            out.push((rides, Some(LanderUse::Ride)));
        }
        out.extend(calls.map(|(i, p)| (p.call, Some(LanderUse::Call(i)))));
    }
    if host.launched_ms.is_none() {
        let what = if authorized(z, lander) {
            LanderUse::Launch
        } else {
            LanderUse::Waits
        };
        out.push((lander.launch, Some(what)));
    }
    out
}

pub(super) fn hint(what: LanderUse) -> ZombieHint {
    match what {
        LanderUse::Ride => ZombieHint::Lift {
            cost: COST,
            what: 4,
        },
        LanderUse::Call(_) => ZombieHint::Lift { cost: 0, what: 5 },
        LanderUse::Launch => ZombieHint::Lift { cost: 0, what: 6 },
        LanderUse::Waits => ZombieHint::Lift { cost: 0, what: 7 },
    }
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: LanderUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let (Some(lander), Some(view)) = (&map.lander, z.view.lander) else {
        return;
    };
    let from = usize::from(view.pad);
    match what {
        LanderUse::Waits => {}
        LanderUse::Launch => {
            diag::info!(Sim, "zombies: the rocket is launched");
            z.host.lander.launched_ms = Some(now);
            play(world, tick, "zmb_comp_activate", 2046, lander.launch);
            let base = lander.rocket.first().map_or(lander.launch, |p| p.origin);
            let ground = [base[0], base[1], 0.0];
            play(world, tick, "zmb_rocket_disengage", 2046, ground);
            play(world, tick, "zmb_rocket_start", 2046, ground);
            for piece in &lander.gantry {
                z.host.moves.push(Move {
                    piece: piece.clone(),
                    start_ms: now,
                    lasts_ms: 6_000,
                    kind: MoveKind::Open,
                });
            }
        }
        LanderUse::Call(to) => {
            z.host.lander.called = true;
            set_off(world, tick, z, lander, from, to, false, now);
        }
        LanderUse::Ride => {
            let to = if from == lander.hub {
                let open: Vec<usize> = (0..lander.pads.len())
                    .filter(|i| *i != from && z.host.lander.reached[*i])
                    .collect();
                if open.is_empty() {
                    return;
                }
                open[world.combat_rng_mut().next_index(open.len())]
            } else {
                lander.hub
            };
            if pay(world, tick, z, id, COST) {
                z.host.lander.ridden[from] = true;
                set_off(world, tick, z, lander, from, to, true, now);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn set_off(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    lander: &Lander,
    from: usize,
    to: usize,
    aboard: bool,
    now: i32,
) {
    diag::info!(Sim, "zombies: the lander goes from pad {from} to {to}");
    z.host.lander.flight = Some(Flight {
        since: now,
        to,
        aboard,
        landing: false,
    });
    z.view.lander = Some(LanderView {
        pad: from as u8,
        to: to as u8,
        moving: true,
    });
    let at = lander.pads[from].at;
    play(world, tick, "zmb_lander_gate", 2046, at);
    play(world, tick, "zmb_lander_launch", 2046, at);
}

/// Whoever is where it goes: zombies die, players are put `aside`.
fn clear(world: &mut FrameWorld, tick: Tick, now: i32, at: [f32; 3], aside: Option<[f32; 3]>) {
    crate::creatures::kill_where(world, tick, now, |c| {
        flat(c.origin, at) < CRUSHES && (c.origin[2] - at[2]).abs() < 136.0
    });
    let Some(aside) = aside else {
        return;
    };
    for (id, stood) in world.players_on_foot() {
        if !world.carried.contains(&id)
            && flat(stood, at) < CRUSHES
            && (stood[2] - at[2]).abs() < 136.0
        {
            world.set_origin(id, plus(aside, [0.0, 0.0, 1.0]));
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let (Some(lander), Some(view)) = (&map.lander, z.view.lander) else {
        return;
    };
    for (_, at) in world.players_on_foot() {
        let zone = map.zone_at(at).map(|i| map.zones[i].name.as_str());
        if let Some(i) = lander
            .pads
            .iter()
            .position(|p| Some(p.zone.as_str()) == zone)
        {
            z.host.lander.reached[i] = true;
        }
    }
    let flown = z.host.lander.ridden.iter().enumerate();
    z.view.signs = flown.filter(|(i, r)| **r && *i != lander.hub).count() as u8;
    if comes_in(world, tick, z, lander, now) {
        return;
    }
    launch(world, tick, z, lander, now);
    let Some(mut flight) = z.host.lander.flight else {
        return;
    };
    let (from, to) = (&lander.pads[usize::from(view.pad)], &lander.pads[flight.to]);
    let shutting = now - flight.since;
    if shutting < GATES_MS {
        pose(
            world,
            lander,
            from.at,
            shutting as f32 / GATES_MS as f32,
            [0.0; 3],
        );
        return;
    }
    // Testing: an empty one flies past the wait.
    let pace = if z.host.hurried && !flight.aboard {
        4
    } else {
        1
    };
    let ms = (shutting - GATES_MS) * pace;
    let step = crate::MATCH_TICK_MS as i32 * pace;
    if ms < step {
        let mut host = std::mem::take(&mut z.host.lander.riders);
        host.clear();
        for (id, at) in world.players_on_foot() {
            let up = at[2] - from.at[2];
            // Called away under someone, it takes them along.
            if host.len() < SEATS.len() && flat(at, from.at) < HOLDS && (-24.0..136.0).contains(&up)
            {
                host.push((id, SEATS[host.len()]));
            }
        }
        world.carried.extend(host.iter().map(|(id, _)| *id));
        z.host.lander.riders = host;
        clear(world, tick, now, from.at, None);
        solids(
            world,
            lander,
            LanderView {
                moving: true,
                ..view
            },
        );
        effect(
            world,
            tick,
            "maps/zombie/fx_zombie_lunar_lander_dust",
            from.at,
        );
    }
    let (at, there) = way(from, to, ms);
    let next = way(from, to, ms + step).0;
    let speed: [f32; 3] =
        std::array::from_fn(|a| (next[a] - at[a]) * 1000.0 * pace as f32 / step as f32);
    let sink = sets_down_at(from);
    // The pad it left closes over, the one it comes to makes way.
    pose_pad(world, from, eased((ms - 1_500) as f32 / 1_500.0));
    pose_pad(world, to, 1.0 - eased((ms - sink) as f32 / 1_000.0));
    let falls = ms >= sink + to.sets_down_ms - 900;
    if falls && !flight.landing {
        flight.landing = true;
        z.host.lander.flight = Some(flight);
        clear(world, tick, now, to.at, Some(to.aside));
        effect(
            world,
            tick,
            "maps/zombie/fx_zombie_lunar_lander_dust",
            to.at,
        );
    }
    if now >= z.host.lander.hums_ms {
        z.host.lander.hums_ms = now + 900;
        play(world, tick, "zmb_lander_exhaust_loop", 2046, at);
    }
    for (id, seat) in &z.host.lander.riders {
        if let Some(ps) = world.player_mut(*id) {
            ps.origin = plus(at, *seat);
            ps.velocity = if there { [0.0; 3] } else { speed };
        }
    }
    if !there {
        pose(world, lander, at, 1.0, speed);
        return;
    }
    diag::info!(Sim, "zombies: the lander is at pad {}", flight.to);
    let landed = LanderView {
        pad: flight.to as u8,
        to: flight.to as u8,
        moving: false,
    };
    pose(world, lander, to.at, 0.0, [0.0; 3]);
    solids(world, lander, landed);
    pose_pad(world, to, 0.0);
    pose_pad(world, from, 1.0);
    play(world, tick, "zmb_lander_land", 2046, to.at);
    z.view.lander = Some(landed);
    z.host.lander.flight = None;
    for (id, seat) in std::mem::take(&mut z.host.lander.riders) {
        world.carried.retain(|c| *c != id);
        let stands = standing_room(world, plus(to.at, seat));
        diag::info!(Sim, "zombies: client {} gets off at {stands:?}", id.0);
        world.set_origin(id, stands.unwrap_or(to.aside));
    }
    let rests = if z.host.hurried { 1_000 } else { RESTS_MS };
    z.host.lander.ready_ms = now + if flight.aboard { rests } else { 1_000 };
}

/// The way down at the start; whether it is still under way.
fn comes_in(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    lander: &Lander,
    now: i32,
) -> bool {
    let pad = &lander.pads[lander.hub];
    let mut view = LanderView {
        pad: lander.hub as u8,
        to: lander.hub as u8,
        moving: true,
    };
    let since = match z.host.lander.comes_in {
        ComesIn::Done => return false,
        ComesIn::Since(since) => since,
        ComesIn::Waits => {
            let players = world.players_on_foot();
            if z.view.round > 0 || z.host.hurried {
                z.host.lander.comes_in = ComesIn::Done;
                return false;
            }
            if players.is_empty() {
                return false;
            }
            let aboard = players.iter().zip(SEATS);
            z.host.lander.riders = aboard.map(|((id, _), seat)| (*id, seat)).collect();
            let riders = z.host.lander.riders.iter().map(|r| r.0);
            world.carried.extend(riders);
            z.view.lander = Some(view);
            solids(world, lander, view);
            z.host.lander.comes_in = ComesIn::Since(now);
            play(world, tick, "zmb_lander_launch", 2046, pad.hub);
            diag::info!(Sim, "zombies: down with the lander");
            now
        }
    };
    let high = lander.cab[0].origin;
    let way = |ms: i32| -> [f32; 3] {
        let left = 1.0 - ((ms - HANGS_MS) as f32 / DOWN_MS as f32).clamp(0.0, 1.0);
        std::array::from_fn(|i| pad.at[i] + (high[i] - pad.at[i]) * left * left)
    };
    let step = crate::MATCH_TICK_MS as i32;
    let ms = now - since;
    let (at, next) = (way(ms), way(ms + step));
    let there = ms >= HANGS_MS + DOWN_MS;
    let speed: [f32; 3] = std::array::from_fn(|a| (next[a] - at[a]) * 1000.0 / step as f32);
    if now >= z.host.lander.hums_ms {
        z.host.lander.hums_ms = now + 900;
        play(world, tick, "zmb_lander_exhaust_loop", 2046, at);
    }
    for (id, seat) in &z.host.lander.riders {
        if let Some(ps) = world.player_mut(*id) {
            ps.origin = plus(at, *seat);
            ps.velocity = if there { [0.0; 3] } else { speed };
        }
    }
    if !there {
        pose(world, lander, at, 1.0, speed);
        return true;
    }
    pose(world, lander, pad.at, 0.0, [0.0; 3]);
    view.moving = false;
    solids(world, lander, view);
    z.view.lander = Some(view);
    z.host.lander.comes_in = ComesIn::Done;
    let dust = "maps/zombie/fx_zombie_lunar_lander_dust";
    effect(world, tick, dust, pad.at);
    play(world, tick, "zmb_lander_land", 2046, pad.at);
    play(world, tick, "vox_ann_startup", 2046, pad.at);
    for (id, seat) in std::mem::take(&mut z.host.lander.riders) {
        world.carried.retain(|c| *c != id);
        let stands = standing_room(world, plus(pad.at, seat));
        world.set_origin(id, stands.unwrap_or(pad.aside));
    }
    diag::info!(Sim, "zombies: the lander has set down");
    false
}

fn launch(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, lander: &Lander, now: i32) {
    let Some(since) = z.host.lander.launched_ms.map(|at| now - at) else {
        return;
    };
    let base = lander.rocket.first().map_or(lander.launch, |p| p.origin);
    let ground = [base[0], base[1], 0.0];
    let count = (since - COUNT_MS).div_euclid(1_000);
    if (0..5).contains(&count) && z.host.lander.counted == count {
        z.host.lander.counted += 1;
        let name = format!("vox_ann_launch_countdown_{}", 5 - count);
        play(world, tick, &name, 2046, lander.launch);
    }
    if z.host.lander.counted == 5 && since >= LIFTOFF_MS {
        z.host.lander.counted = 6;
        play(world, tick, "zmb_rocket_launch", 2046, ground);
        play(world, tick, "vox_ann_engines_firing", 2046, lander.launch);
        let pit = [base[0], base[1], PIT_FLOOR];
        effect(world, tick, "maps/zombie/fx_zmb_russian_rocket_smk", pit);
        for (x, y) in [
            (85.0, 115.0),
            (85.0, -115.0),
            (-85.0, -115.0),
            (-85.0, 115.0),
        ] {
            let vent = plus(pit, [x, y, -15.0]);
            effect(
                world,
                tick,
                "maps/zombie/fx_zombie_rocket_trap_heat_glow",
                vent,
            );
        }
        for piece in &lander.rocket {
            z.host.moves.push(Move {
                piece: piece.clone(),
                start_ms: now,
                lasts_ms: GONE_MS - LIFTOFF_MS,
                kind: MoveKind::Launch,
            });
        }
    }
    if since >= CLEAR_MS && !std::mem::replace(&mut z.host.lander.opened, true) {
        open_door(world, tick, z, lander.blast_door, now);
        play(world, tick, "vox_ann_after_launch", 2046, lander.launch);
    }
}

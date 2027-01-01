//! TranZit's bus. It pulls up at the depot as the match begins, waits for
//! somebody to come out, and then goes its round from stop to stop on its
//! own, with whoever is aboard. The dead run after it and climb in by the
//! windows, and by the doors while those are open.

use super::*;
use crate::zombies_map::{Bus, Entry, LEAVES_AT, STOPS, Way};

/// Units a second in a mile an hour.
const MPH: f32 = 17.6;
const GATHERS: f32 = 10.0;
/// Away from a stop it gathers speed slowly.
const GATHERS_LEAVING: f32 = 2.5;
const BRAKES: f32 = 30.0;
/// What he says of each stop, how long a line takes, and how long he is
/// quiet on the way.
const NEAR: [&str; 5] = [
    "near_station",
    "near_diner",
    "near_farm",
    "near_power",
    "near_town",
];
const TALKS_MS: i32 = 5_000;
const QUIET_MS: i32 = 25_000;
const SLOWS: f32 = 5.0;
const RESTS_MS: [i32; 2] = [40_000, 180_000];
const WARNS_MS: i32 = 10_000;
/// From the back axle, which the way is for, to the front one.
const AXLES: f32 = 290.0;
/// Of the back axle over the way's own spots.
const WAY_UP: f32 = 28.0;
const DOOR_REACH: f32 = 90.0;
const BOARDS_WITHIN: f32 = 60.0;
const AT_ONCE: usize = 8;
/// Nobody can hop on at more than this.
const BOARDS_BELOW: f32 = 10.0;
/// Out of sight in this fog, the dead start over nearer to somebody.
const LOST: f32 = 3_200.0;
const NEAR_STOP: f32 = 3_500.0;
pub(super) const DOORS_CUE: &str = "bus_doors_open";
pub(super) const HATCH_CUE: &str = "bus_hatch_open";
pub(super) const DINER_CUE: &str = "diner_hatch_open";
/// Now and then one comes in by the roof, if the hatch is open.
const BY_ROOF_MS: [i32; 2] = [10_000, 20_000];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// On its way to the depot.
    #[default]
    Comes,
    /// Until a door of the depot opens.
    Waits,
    Rests(i32),
    /// Its horn has sounded.
    Warns(i32),
    Drives,
}

/// One of the dead on the way in or out, as the bus is at rest.
#[derive(Clone, Copy, Debug)]
struct Climber {
    id: u32,
    from: [f32; 3],
    to: [f32; 3],
    until_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BusHost {
    deck: usize,
    stage: Stage,
    stop: u8,
    along: f32,
    /// Miles an hour: now, and what it is after.
    speed: f32,
    wanted: f32,
    gathers: f32,
    open: bool,
    door_ms: i32,
    hums_ms: i32,
    /// The driver holds his tongue until then.
    talks_ms: i32,
    swept_ms: i32,
    /// Without power until then.
    halted_ms: i32,
    climbers: Vec<Climber>,
    by_roof_ms: i32,
}

fn rest(bus: &Bus) -> decks::DeckView {
    decks::DeckView {
        at: bus.pieces[0].origin,
        ..decks::DeckView::default()
    }
}

/// As far from the bus as it is at rest.
fn inside(bus: &Bus, at: [f32; 3]) -> bool {
    let of = bus.pieces[0].origin;
    let d: [f32; 3] = std::array::from_fn(|a| at[a] - of[a]);
    let [lo, hi] = bus.hold;
    (0..3).all(|a| (lo[a]..hi[a]).contains(&d[a]))
}

fn now_deck(z: &Zombies) -> Option<(&Bus, decks::DeckView)> {
    let bus = z.map.second.bus.as_ref()?;
    Some((bus, *z.view.decks.get(z.host.bus.deck)?))
}

/// Where something the map has in the bus at `p` is now.
pub(super) fn now_at(z: &Zombies, p: [f32; 3]) -> [f32; 3] {
    match now_deck(z) {
        Some((bus, now)) if inside(bus, p) => rest(bus).carry(&now, p),
        _ => p,
    }
}

/// Whether `id` can get at what the map has at `p`: not through the roof.
pub(super) fn within(world: &FrameWorld, z: &Zombies, id: ClientId, p: [f32; 3]) -> bool {
    let (Some((bus, now)), Some(ps)) = (now_deck(z), world.player(id)) else {
        return true;
    };
    !inside(bus, p) || level(bus, now.carry(&rest(bus), ps.origin)) != Level::Roof
}

/// Where its front is now, which is at `p` at rest.
pub(super) fn front(z: &Zombies, p: [f32; 3]) -> [f32; 3] {
    now_deck(z).map_or(p, |(bus, now)| rest(bus).carry(&now, p))
}

fn plowed(z: &Zombies) -> bool {
    benches::stands(z, plan::Gives::Plow)
}

/// Its hatch is open, or else the diner's is.
fn hatched(z: &Zombies) -> Option<bool> {
    let at = benches::done_at(z, plan::Gives::Hatch)?;
    let (bus, _) = now_deck(z)?;
    Some(inside(bus, at))
}

fn laddered(z: &Zombies) -> bool {
    benches::done_at(z, plan::Gives::Ladder).is_some()
}

/// What was built onto the bus where that is now, or out of sight.
pub(super) fn show_built(world: &mut FrameWorld, z: &Zombies) {
    let Some((bus, now)) = now_deck(z) else {
        return;
    };
    let open = hatched(z) == Some(true);
    let shown = (bus.plow.iter().map(|p| (p, plowed(z))))
        .chain(bus.hatch.iter().map(|p| (p, !open)))
        .chain(bus.hatch_open.iter().map(|p| (p, open)))
        .chain(bus.ladder.iter().map(|p| (p, laddered(z))));
    for (piece, there) in shown {
        let at = if there {
            rest(bus).carry(&now, piece.origin)
        } else {
            sunk(piece)
        };
        place(world, piece, at, now.turned(piece.angles));
    }
    set_lid(world, bus, now, open);
}

fn set_lid(state: &mut crate::world::SimState, bus: &Bus, deck: decks::DeckView, open: bool) {
    if open {
        take_solid(state, &bus.hatch);
    } else {
        decks::set_solids(state, &bus.hatch, rest(bus), deck);
    }
}

/// Nothing keeps anyone from where `pieces` are.
fn take_solid(state: &mut crate::world::SimState, pieces: &[Piece]) {
    for cap in state.entity_collision_capabilities_mut() {
        for brush in &mut cap.linked_brushes {
            let of = |p: &&Piece| p.cmodel != 0 && p.cmodel == brush.cmodel_handle;
            if let Some(piece) = pieces.iter().find(of) {
                brush.origin[2] = piece.origin[2] + AWAY;
            }
        }
    }
}

/// The ladder or a hatch has just been put in.
pub(super) fn is_built(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let which = hatched(z);
    floors::set_cue(z, HATCH_CUE, which == Some(true));
    floors::set_cue(z, DINER_CUE, which == Some(false));
    if let Some(bus) = &map.second.bus {
        for piece in &bus.diner {
            let there = which == Some(false);
            let at = if there { piece.origin } else { sunk(piece) };
            place(world, piece, at, piece.angles);
            // Whoever climbs is helped up.
            solid(world, piece, false);
        }
        if let Some(cover) = &bus.diner_shut {
            solid(world, cover, which != Some(false));
        }
    }
    show_built(world, z);
}

/// Whether the bench at `at`, for `gives`, is on the bus, and if so whether
/// it is of use now: nobody climbs about outside of one that drives.
pub(super) fn builds(z: &Zombies, at: [f32; 3], gives: plan::Gives) -> Option<bool> {
    use plan::Gives;
    let (bus, _) = now_deck(z)?;
    match gives {
        Gives::Plow | Gives::Ladder => Some(z.host.bus.speed < 1.0),
        Gives::Hatch if inside(bus, at) => Some(true),
        _ => None,
    }
}

/// A way for players up onto a roof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Up {
    Ladder,
    Hatch,
    Diner,
}

/// From its middle: the foot of the ladder and its top, below the hatch, and
/// on the roof beside it.
const LADDER_FOOT: [f32; 3] = [-52.0, 92.0, 20.0];
const LADDER_TOP: [f32; 3] = [-40.0, 38.0, ROOF];
const UNDER_HATCH: [f32; 3] = [226.0, 0.0, 42.0];
const BY_HATCH: [f32; 3] = [172.0, 0.0, ROOF];
/// A little over its roof.
const ROOF: f32 = 151.0;
const ON_ROOF: f32 = 110.0;

fn spot(z: &Zombies, [x, y, up]: [f32; 3]) -> Option<[f32; 3]> {
    let (bus, now) = now_deck(z)?;
    let of = bus.pieces[0].origin;
    Some(rest(bus).carry(&now, [of[0] + x, of[1] + y, of[2] + up]))
}

pub(super) fn ways_up(world: &FrameWorld, z: &Zombies, id: ClientId) -> Vec<([f32; 3], f32, Up)> {
    let mut out = Vec::new();
    let (Some((bus, now)), Some(ps)) = (now_deck(z), world.player(id)) else {
        return out;
    };
    if bus.tank.is_some() {
        return out;
    }
    let on = level(bus, now.carry(&rest(bus), ps.origin));
    if laddered(z) && on == Level::Outside && z.host.bus.speed < BOARDS_BELOW {
        out.extend(spot(z, LADDER_FOOT).map(|at| (at, 60.0, Up::Ladder)));
    }
    match hatched(z) {
        Some(true) if on == Level::Inside => {
            out.extend(spot(z, UNDER_HATCH).map(|at| (at, 50.0, Up::Hatch)));
        }
        Some(false) => {
            if let Some(lid) = bus.diner.first()
                && ps.origin[2] < lid.origin[2] - 40.0
            {
                let [x, y, _] = lid.origin;
                out.push(([x, y, ps.origin[2]], 60.0, Up::Diner));
            }
        }
        _ => {}
    }
    out
}

pub(super) fn climb_up(world: &mut FrameWorld, tick: Tick, z: &Zombies, id: ClientId, way: Up) {
    let to = match way {
        Up::Ladder => spot(z, LADDER_TOP),
        Up::Hatch => spot(z, BY_HATCH),
        Up::Diner => {
            let lid = now_deck(z).and_then(|(bus, _)| bus.diner.first());
            lid.map(|lid| [lid.origin[0] - 52.0, lid.origin[1], lid.origin[2] + 8.0])
        }
    };
    let Some(to) = to else { return };
    let to = standing_room(world, to).unwrap_or(to);
    play(world, tick, "zmb_bus_climb_roof", 2046, to);
    if let Some(ps) = world.player_mut(id) {
        ps.origin = to;
        ps.velocity = [0.0; 3];
        ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
    }
}

/// Where of the bus somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Outside,
    Inside,
    Roof,
}

/// The same of a spot told as the bus is at rest.
fn level(bus: &Bus, at: [f32; 3]) -> Level {
    if !inside(bus, at) {
        Level::Outside
    } else if bus.tank.is_none() && at[2] - bus.pieces[0].origin[2] > ON_ROOF {
        Level::Roof
    } else {
        Level::Inside
    }
}

/// What a moving bus with a plow goes into falls.
fn plows(world: &mut FrameWorld, tick: Tick, bus: &Bus, to: decks::DeckView, now: i32) {
    let rest = rest(bus);
    let ahead = |at: [f32; 3]| {
        let p = to.carry(&rest, at);
        let d: [f32; 3] = std::array::from_fn(|a| p[a] - rest.at[a]);
        (340.0..455.0).contains(&d[0]) && d[1].abs() < 80.0 && (-70.0..90.0).contains(&d[2])
    };
    let fell = crate::creatures::kill_where(world, tick, now, |c| {
        c.kind != CreatureKind::Panzer && ahead(c.origin)
    });
    if fell > 0 {
        diag::info!(Sim, "zombies: the plow fells {fell}");
    }
}

/// Its doors, and whether they stand open.
pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], bool)> {
    let Some((bus, now)) = now_deck(z) else {
        return Vec::new();
    };
    bus.doors
        .iter()
        .map(|d| {
            let [x, y, up] = rest(bus).carry(&now, d.origin);
            ([x, y, up - 10.0], z.host.bus.open)
        })
        .collect()
}

pub(super) const REACH: f32 = DOOR_REACH;

pub(super) fn work_doors(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if now < z.host.bus.door_ms {
        return;
    }
    z.host.bus.door_ms = now + 1_000;
    z.host.bus.open = !z.host.bus.open;
    let open = z.host.bus.open;
    floors::set_cue(z, DOORS_CUE, open);
    if let Some((_, deck)) = now_deck(z) {
        let alias = if open {
            "zmb_bus_door_open"
        } else {
            "zmb_bus_door_close"
        };
        play(world, tick, alias, 2046, deck.at);
    }
    settle_doors(world, z);
}

fn settle_doors(world: &mut FrameWorld, z: &Zombies) {
    if let Some((bus, deck)) = now_deck(z) {
        set_doors(world, bus, deck, z.host.bus.open);
    }
}

fn set_doors(state: &mut crate::world::SimState, bus: &Bus, deck: decks::DeckView, open: bool) {
    if !open {
        decks::set_solids(state, &bus.doors, rest(bus), deck);
        return;
    }
    take_solid(state, &bus.doors);
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some(z) = &state.zombies else { return };
    let map = Arc::clone(&z.map);
    let (Some(bus), Some(deck)) = (&map.second.bus, z.view.decks.last().copied()) else {
        return;
    };
    let open = floors::is_given(&z.view, DOORS_CUE);
    let hatch = floors::is_given(&z.view, HATCH_CUE);
    let diner = floors::is_given(&z.view, DINER_CUE);
    decks::set_solids(state, &bus.pieces, rest(bus), deck);
    set_doors(state, bus, deck, open);
    set_lid(state, bus, deck, hatch);
    take_solid(state, &bus.diner);
    if diner && let Some(cover) = &bus.diner_shut {
        take_solid(state, std::slice::from_ref(cover));
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(bus) = &map.second.bus else {
        return;
    };
    z.host.bus = BusHost {
        deck: z.view.decks.len(),
        ..BusHost::default()
    };
    let at = match bus.tank {
        Some(_) => {
            let along = tank::first(z);
            stands(world, bus, &bus.round, along, rest(bus))
        }
        None => stands(world, bus, &bus.way_in, 0.0, rest(bus)),
    };
    z.view.decks.push(at);
    floors::set_cue(z, DOORS_CUE, false);
    pose(world, bus, at);
    settle_doors(world, z);
    is_built(world, z);
}

fn pose(world: &mut FrameWorld, bus: &Bus, to: decks::DeckView) {
    let rest = rest(bus);
    decks::set_solids(world, &bus.pieces, rest, to);
    for piece in &bus.pieces {
        place(
            world,
            piece,
            rest.carry(&to, piece.origin),
            to.turned(piece.angles),
        );
    }
}

/// The ground under a spot of the way.
fn ground(world: &FrameWorld, p: [f32; 3]) -> f32 {
    let hit = world.trace_static_world(
        [p[0], p[1], p[2] + 40.0],
        [p[0], p[1], p[2] - 120.0],
        [0.0; 3],
        [0.0; 3],
        WALK_SOLID,
    );
    if hit.fraction < 1.0 && hit.startsolid == 0 {
        // It stands over holes and does not dip into them.
        let under = p[2] + 40.0 - 160.0 * hit.fraction;
        under.max(p[2] - WAY_UP - 10.0)
    } else {
        p[2] - WAY_UP
    }
}

/// How the bus stands with its back axle `along` the way.
fn stands(
    world: &FrameWorld,
    bus: &Bus,
    way: &Way,
    along: f32,
    was: decks::DeckView,
) -> decks::DeckView {
    let [axles, behind] = bus.axles;
    let back = way.spot(along);
    let front = way.spot(along + axles);
    let d = [front[0] - back[0], front[1] - back[1]];
    let far = d[0].hypot(d[1]);
    let yaw = if far < axles * 0.3 {
        was.yaw
    } else {
        d[1].atan2(d[0]).to_degrees()
    };
    let (sin, cos) = yaw.to_radians().sin_cos();
    let under = ground(world, back);
    let ahead = [
        back[0] + cos * axles,
        back[1] + sin * axles,
        if far < axles * 0.3 { back[2] } else { front[2] },
    ];
    let rise = ground(world, ahead) - under;
    let pitch = -rise.clamp(-90.0, 90.0).atan2(axles).to_degrees();
    decks::DeckView {
        at: [
            back[0] + cos * behind,
            back[1] + sin * behind,
            under + rise * behind / axles,
        ],
        yaw,
        pitch,
    }
}

fn eased(was: decks::DeckView, to: decks::DeckView) -> decks::DeckView {
    // Bumps of the ground are felt less than they are.
    let share = 0.25;
    decks::DeckView {
        at: [
            to.at[0],
            to.at[1],
            was.at[2] + (to.at[2] - was.at[2]) * share,
        ],
        yaw: was.toward(&to, 0.35).yaw,
        pitch: was.pitch + (to.pitch - was.pitch) * share,
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(bus) = &map.second.bus else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    let Some((_, was)) = now_deck(z) else {
        return;
    };
    if bus.tank.is_some() {
        let along = tank::drives(world, tick, z, now);
        let to = stands(world, bus, &bus.round, along, was);
        let moves = flat(to.at, was.at) > 0.01;
        let to = if moves { eased(was, to) } else { was };
        let deck = z.host.bus.deck;
        decks::go(world, z, deck, rest(bus), to, &|at| inside(bus, at));
        if to != was {
            pose(world, bus, to);
            runs_over(world, z, bus, to, now);
        }
        climb_about(world, tick, z, bus, to, (false, 0.0), now);
        return;
    }
    let mut host = std::mem::take(&mut z.host.bus);
    let dt = crate::MATCH_TICK_MS as f32 * 0.001;
    match host.stage {
        Stage::Comes | Stage::Drives => drive(world, tick, bus, &mut host, was.at, dt, now),
        Stage::Waits => {
            if bus
                .waits_for
                .iter()
                .any(|d| z.view.open.get(*d).copied().unwrap_or(false))
            {
                host.stage = Stage::Rests(now + rests(world));
            }
        }
        Stage::Rests(until) => {
            if now >= until {
                host.stage = Stage::Warns(now + WARNS_MS);
                play(world, tick, "zmb_bus_horn_warn", 2046, was.at);
                diag::info!(
                    Sim,
                    "zombies: the bus will leave {}",
                    STOPS[usize::from(host.stop)]
                );
            }
        }
        Stage::Warns(until) => {
            if now >= until {
                host.stage = Stage::Drives;
                host.wanted = LEAVES_AT[usize::from(host.stop)];
                host.gathers = GATHERS_LEAVING;
                play(world, tick, "zmb_bus_horn_leave", 2046, was.at);
                play(world, tick, "zmb_bus_start_move", 2046, was.at);
                speaks(world, tick, &mut host, was.at, "doors_close", now);
            }
        }
    }
    let way = if host.stage == Stage::Comes {
        &bus.way_in
    } else {
        &bus.round
    };
    let to = if host.speed > 0.0 {
        eased(was, stands(world, bus, way, host.along, was))
    } else {
        was
    };
    let (deck, open, speed) = (host.deck, host.open, host.speed);
    z.host.bus = host;
    decks::go(world, z, deck, rest(bus), to, &|at| inside(bus, at));
    if to != was {
        pose(world, bus, to);
        set_doors(world, bus, to, open);
        show_built(world, z);
        if plowed(z) {
            plows(world, tick, bus, to, now);
        }
        shove(world, bus, to);
    }
    climb_about(world, tick, z, bus, to, (open, speed), now);
    sweep(world, z, now);
}

fn rests(world: &mut FrameWorld) -> i32 {
    RESTS_MS[0]
        + world
            .combat_rng_mut()
            .next_index((RESTS_MS[1] - RESTS_MS[0]) as usize) as i32
}

fn drive(
    world: &mut FrameWorld,
    tick: Tick,
    bus: &Bus,
    host: &mut BusHost,
    at: [f32; 3],
    dt: f32,
    now: i32,
) {
    let way = if host.stage == Stage::Comes {
        if host.along == 0.0 {
            host.wanted = 12.0;
            host.gathers = GATHERS;
        }
        &bus.way_in
    } else {
        &bus.round
    };
    let halted = now < host.halted_ms;
    let wanted = if halted { 0.0 } else { host.wanted };
    let step = if host.speed < wanted {
        host.gathers * dt
    } else if halted {
        -BRAKES * dt
    } else {
        -SLOWS * dt
    };
    host.speed = if (wanted - host.speed).abs() <= step.abs() {
        wanted
    } else {
        host.speed + step
    };
    let before = host.along;
    host.along += host.speed * MPH * dt;
    let passed = way
        .nodes
        .iter()
        .filter(|n| n.along > before && n.along <= host.along);
    for node in passed {
        if let Some(speed) = node.speed {
            host.wanted = speed;
            host.gathers = GATHERS;
        }
        if node.scrapes {
            play(world, tick, "zmb_bus_car_scrape", 2046, at);
        }
        if node.arrives {
            play(world, tick, "zmb_bus_horn_leave", 2046, at);
        }
        let Some(stop) = node.stop else { continue };
        let near = |p: &(ClientId, [f32; 3])| dist2(p.1, node.at) < NEAR_STOP * NEAR_STOP;
        if !world.players_on_foot().iter().any(near) {
            // Nobody to wait for.
            host.stop = stop;
            host.wanted = LEAVES_AT[usize::from(stop)];
            host.gathers = GATHERS;
            continue;
        }
        host.along = node.along;
        host.stop = stop;
        host.speed = 0.0;
        host.stage = Stage::Rests(now + rests(world));
        play(world, tick, "zmb_bus_stop_move", 2046, at);
        speaks(world, tick, host, at, NEAR[usize::from(stop)], now);
        diag::info!(
            Sim,
            "zombies: the bus stops at {}",
            STOPS[usize::from(stop)]
        );
        return;
    }
    if host.along >= way.long {
        host.along -= way.long;
        host.speed = 0.0;
        host.stop = 0;
        // The round begins at the depot, as the way in ends there.
        host.stage = if host.stage == Stage::Comes {
            Stage::Waits
        } else {
            Stage::Rests(now + rests(world))
        };
        host.along = 0.0;
        play(world, tick, "zmb_bus_stop_move", 2046, at);
        speaks(world, tick, host, at, NEAR[0], now);
        diag::info!(Sim, "zombies: the bus is at the depot");
        return;
    }
    if now >= host.hums_ms {
        host.hums_ms = now + 2_000;
        play(world, tick, "zmb_bus_exterior_loop", 2046, at);
        if now - host.talks_ms > QUIET_MS {
            speaks(world, tick, host, at, "ride_generic", now);
        }
    }
}

/// The driver says something, if he is not at it already.
fn speaks(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut BusHost,
    at: [f32; 3],
    line: &str,
    now: i32,
) {
    if now >= host.talks_ms {
        host.talks_ms = now + TALKS_MS;
        play(
            world,
            tick,
            &format!("vox_bus_{line}"),
            2046,
            [at[0], at[1], at[2] + 60.0],
        );
    }
}

/// The tank does not stop for anybody: whoever is before it goes down, and
/// lies beside it.
fn runs_over(world: &mut FrameWorld, z: &mut Zombies, bus: &Bus, to: decks::DeckView, now: i32) {
    let rest = rest(bus);
    let hits = |d: [f32; 3]| {
        (-165.0..279.0).contains(&d[0]) && d[1].abs() < 122.0 && (-40.0..40.0).contains(&d[2])
    };
    let off = |p: [f32; 3]| -> [f32; 3] { std::array::from_fn(|a| p[a] - rest.at[a]) };
    panzer::knocks(
        world,
        z,
        |at| hits(off(to.carry(&rest, at))),
        now,
        now + 5_000,
    );
    let mut under = Vec::new();
    for (id, at) in world.players_on_foot() {
        let p = to.carry(&rest, at);
        let d = off(p);
        if hits(d) {
            let side = if d[1] < 0.0 { -140.0 } else { 140.0 };
            let beside = rest.carry(&to, [p[0], rest.at[1] + side, p[2]]);
            under.push((id, at, beside, d[0] > 129.0));
        }
    }
    for (id, at, beside, before) in under {
        let beside = standing_room(world, beside).unwrap_or(beside);
        if let Some(ps) = world.player_mut(id) {
            ps.origin = beside;
        }
        if before {
            z.host.harm.push((id, 1_000, at));
        }
    }
}

/// On its roof, as near as may be to `at`.
pub(super) fn onto(z: &Zombies, at: [f32; 3], up: f32) -> Option<[f32; 3]> {
    let (bus, now) = now_deck(z)?;
    let rest = rest(bus);
    let p = now.carry(&rest, at);
    let [lo, hi] = bus.hold;
    let on = [
        p[0].clamp(rest.at[0] + lo[0] + 70.0, rest.at[0] + hi[0] - 60.0),
        p[1].clamp(rest.at[1] + lo[1] + 35.0, rest.at[1] + hi[1] - 35.0),
        rest.at[2] + up,
    ];
    Some(rest.carry(&now, on))
}

pub(super) fn middle(z: &Zombies) -> [f32; 3] {
    now_deck(z).map_or([0.0; 3], |(_, now)| now.at)
}

/// Whoever stands in its way is moved aside.
fn shove(world: &mut FrameWorld, bus: &Bus, to: decks::DeckView) {
    let rest = rest(bus);
    let aside = |at: [f32; 3]| -> Option<[f32; 3]> {
        let mut p = to.carry(&rest, at);
        let d: [f32; 3] = std::array::from_fn(|a| p[a] - rest.at[a]);
        let hit =
            (-115.0..425.0).contains(&d[0]) && d[1].abs() < 78.0 && (-50.0..18.0).contains(&d[2]);
        if !hit {
            return None;
        }
        p[1] = rest.at[1] + if d[1] < 0.0 { -80.0 } else { 80.0 };
        Some(rest.carry(&to, p))
    };
    for (id, at) in world.players_on_foot() {
        if let Some(spot) = aside(at)
            && let Some(ps) = world.player_mut(id)
        {
            ps.origin = [spot[0], spot[1], at[2]];
        }
    }
    for c in &mut world.creatures.list {
        if c.climb.is_none()
            && c.view.kind != CreatureKind::PowerUp
            && let Some(spot) = aside(c.view.origin)
        {
            c.view.origin = [spot[0], spot[1], c.view.origin[2]];
        }
    }
}

/// The dead get in after whoever is aboard, and out after whoever is not.
fn climb_about(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    bus: &Bus,
    to: decks::DeckView,
    (open, speed): (bool, f32),
    now: i32,
) {
    let rest = rest(bus);
    let riders: Vec<(ClientId, Level)> = z
        .view
        .players
        .iter()
        .filter(|p| usize::from(p.deck) == z.host.bus.deck + 1)
        .filter_map(|p| {
            let at = to.carry(&rest, world.player(p.id)?.origin);
            Some((p.id, level(bus, at)))
        })
        .collect();
    let hatch = hatched(z) == Some(true);
    let mid = rest.at;
    let of = |[x, y, up]: [f32; 3]| [mid[0] + x, mid[1] + y, mid[2] + up];
    // Onto the roof over one of its windows.
    let over = |e: &Entry| {
        let side = if e.outside[1] < mid[1] { -40.0 } else { 40.0 };
        let x = (e.outside[0] - mid[0]).clamp(-30.0, 340.0);
        // Not through the hatch.
        let x = if (165.0..265.0).contains(&x) {
            160.0
        } else {
            x
        };
        of([x, side, ROOF])
    };
    let roof_next = z.host.bus.by_roof_ms;
    let chance = match z.view.round {
        ..=5 => 5,
        ..=10 => 20,
        ..=20 => 30,
        ..=25 => 40,
        _ => 50,
    };
    let by_roof = hatch && now >= roof_next && world.combat_rng_mut().next_index(100) < chance;
    let mut went_by_roof = false;
    let mut climbers = std::mem::take(&mut z.host.bus.climbers);
    climbers.retain(|c| now < c.until_ms);
    for c in &climbers {
        crate::creatures::climb_goes(world, c.id, rest.carry(&to, c.from), rest.carry(&to, c.to));
    }
    let mut starts: Vec<(u32, Climber)> = Vec::new();
    let mut sends: Vec<(u32, Option<[f32; 3]>)> = Vec::new();
    for c in &world.creatures.list {
        if !c.alive()
            || c.view.owner != NO_OWNER
            || c.view.kind != CreatureKind::Zombie
            || c.climb.is_some()
            || now < c.busy_until_ms
        {
            continue;
        }
        let at = to.carry(&rest, c.view.origin);
        let here = level(bus, at);
        let aboard = here != Level::Outside;
        let rider = c
            .target
            .and_then(|t| riders.iter().find(|(id, _)| *id == t));
        let there = rider.map_or(Level::Outside, |(_, on)| *on);
        if here == there || c.target.is_none() {
            if c.heads_for.is_some() && aboard {
                sends.push((c.view.id, None));
            }
            continue;
        }
        let free = climbers.len() + starts.len() < AT_ONCE;
        // Down through the hatch.
        if here == Level::Roof && there == Level::Inside && hatch {
            let by = of(BY_HATCH);
            if flat(by, at) > 60.0 {
                sends.push((c.view.id, Some(rest.carry(&to, by))));
            } else if free {
                let climber = Climber {
                    id: c.view.id,
                    from: at,
                    to: of(UNDER_HATCH),
                    until_ms: now + 700,
                };
                starts.push((c.view.id, climber));
            }
            continue;
        }
        let side = |e: &Entry| if aboard { e.inside } else { e.outside };
        let to_roof = there == Level::Roof;
        let ways = bus
            .entries
            .iter()
            .filter(|e| !e.door || open && !to_roof && here != Level::Roof);
        let Some(entry) = ways.min_by(|a, b| dist2(side(a), at).total_cmp(&dist2(side(b), at)))
        else {
            continue;
        };
        let far = flat(side(entry), at);
        let near = far < if aboard { 200.0 } else { BOARDS_WITHIN };
        let slow = speed < BOARDS_BELOW || aboard && there != Level::Outside;
        if near && slow && free {
            let [x, y, _] = entry.outside;
            let roof = to_roof || by_roof && !went_by_roof && !aboard && !entry.door;
            went_by_roof |= roof && !to_roof;
            let (goal, lasts) = match (here, roof) {
                (_, true) => (over(entry), 2_000),
                (Level::Outside, _) => (entry.inside, if entry.door { 700 } else { 1_600 }),
                _ => (
                    [x, y, at[2].min(rest.at[2] + 4.0)],
                    if entry.door { 700 } else { 1_600 },
                ),
            };
            let climber = Climber {
                id: c.view.id,
                from: at,
                to: goal,
                until_ms: now + lasts,
            };
            starts.push((c.view.id, climber));
        } else if !aboard && far < 900.0 && speed < 1.0 {
            sends.push((c.view.id, Some(rest.carry(&to, entry.outside))));
        } else if c.heads_for.is_some() {
            sends.push((c.view.id, None));
        }
    }
    if went_by_roof {
        let span = (BY_ROOF_MS[1] - BY_ROOF_MS[0]) as usize;
        let waits = world.combat_rng_mut().next_index(span) as i32;
        z.host.bus.by_roof_ms = now + BY_ROOF_MS[0] + waits;
        diag::info!(Sim, "zombies: one comes in by the roof");
    }
    for (id, goal) in sends {
        crate::creatures::head_for(world, id, goal);
    }
    if !starts.is_empty() && bus.tank.is_none() {
        let mut host = std::mem::take(&mut z.host.bus);
        speaks(world, tick, &mut host, to.at, "zombie_enter", now);
        z.host.bus = host;
    }
    for (id, climber) in starts {
        crate::creatures::head_for(world, id, None);
        crate::creatures::climbs(
            world,
            id,
            rest.carry(&to, climber.from),
            rest.carry(&to, climber.to),
            now,
            climber.until_ms - now,
        );
        climbers.push(climber);
    }
    z.host.bus.climbers = climbers;
}

/// The map is long: whoever of the dead is left far behind starts over.
fn sweep(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    if now < z.host.bus.swept_ms {
        return;
    }
    z.host.bus.swept_ms = now + 1_000;
    let up: Vec<[f32; 3]> = world.players_on_foot().into_iter().map(|p| p.1).collect();
    if up.is_empty() {
        return;
    }
    let lost = |at: [f32; 3]| up.iter().all(|p| dist2(*p, at) > LOST * LOST);
    let list = world.creatures.list.iter();
    let gone: Vec<u32> = list
        .filter(|c| {
            c.alive()
                && c.view.owner == NO_OWNER
                && c.view.kind == CreatureKind::Zombie
                && lost(c.view.origin)
        })
        .map(|c| c.view.id)
        .collect();
    for id in gone {
        crate::creatures::take_away(world, id);
        z.host.to_spawn += 1;
    }
}

/// For trying it out: it leaves now, or is at its next stop already.
pub(super) fn hurry(z: &mut Zombies, now: i32) -> bool {
    let map = Arc::clone(&z.map);
    let Some(bus) = &map.second.bus else {
        return false;
    };
    let host = &mut z.host.bus;
    match host.stage {
        Stage::Waits | Stage::Rests(_) | Stage::Warns(_) => host.stage = Stage::Warns(now),
        Stage::Drives => {
            let next = bus
                .round
                .nodes
                .iter()
                .find(|n| n.stop.is_some() && n.along > host.along);
            let stop = next.map_or(bus.round.long, |n| n.along);
            host.along = (stop - 900.0).max(host.along);
        }
        Stage::Comes => host.along = (bus.way_in.long - 300.0).max(host.along),
    }
    true
}

pub(super) fn report(world: &FrameWorld, z: &Zombies, id: ClientId) {
    let Some((bus, now)) = now_deck(z) else {
        return;
    };
    let me = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let rest = rest(bus);
    let on: [f32; 3] = std::array::from_fn(|a| now.carry(&rest, me)[a] - rest.at[a]);
    diag::info!(
        Sim,
        "zombies: the bus is at {:.0?} facing {:.0} tilt {:.1}, {:?} at {:.0} mph, {:.0} along; you are at {me:.0?}, {on:.0?} of it, aboard {:?}",
        now.at,
        now.yaw,
        now.pitch,
        z.host.bus.stage,
        z.host.bus.speed,
        z.host.bus.along,
        z.view.players.iter().find(|p| p.id == id).map(|p| p.deck)
    );
}

pub(super) fn is_aboard(z: &Zombies, id: ClientId) -> bool {
    z.map.second.bus.is_some()
        && z.player(id)
            .is_some_and(|p| usize::from(p.deck) == z.host.bus.deck + 1)
}

pub(super) fn is_empty(z: &Zombies) -> bool {
    !z.view.players.iter().any(|p| is_aboard(z, p.id))
}

/// Within `reach` of its sides.
pub(super) fn is_near(z: &Zombies, at: [f32; 3], reach: f32) -> bool {
    let Some((bus, now)) = now_deck(z) else {
        return false;
    };
    let p = now.carry(&rest(bus), at);
    let of = bus.pieces[0].origin;
    let d: [f32; 3] = std::array::from_fn(|a| p[a] - of[a]);
    let [lo, hi] = bus.hold;
    (lo[0] - 10.0 - reach..hi[0] + reach).contains(&d[0]) && d[1].abs() < hi[1] + 13.0 + reach
}

/// Outside its back window, and which way that looks in.
pub(super) fn back(z: &Zombies) -> Option<([f32; 3], f32)> {
    let (bus, now) = now_deck(z)?;
    let [x, y, up] = bus.pieces[0].origin;
    let spot = rest(bus).carry(&now, [x - 108.0, y, up + 34.0]);
    Some((spot, now.yaw))
}

pub(super) fn halts(z: &mut Zombies, until: i32) {
    z.host.bus.halted_ms = until;
}

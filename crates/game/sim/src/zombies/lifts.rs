//! Lifts and the zip line under way.

use super::*;
use crate::zombies_map::{Lift, LiftKind};

/// How long doors take, and a lever.
const DOORS_MS: i32 = 700;
/// How near the cage of a zip line kills.
const CAGE_KILLS: f32 = 60.0;

/// One lift as everyone sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiftView {
    /// Where it stands, or leaves from.
    pub end: u8,
    pub moving: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Still,
    /// The doors shut, or the lever comes down.
    Shutting(i32),
    Under(i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct LiftHost {
    stage: Stage,
    /// As its lights have it.
    ready: bool,
    ready_ms: i32,
    /// Its lever has been thrown the first time.
    runs: bool,
    /// Who rides, and where they stood.
    riders: Vec<(ClientId, [f32; 3])>,
    /// How far each door is open.
    doors: Vec<f32>,
    hums_ms: i32,
}

pub(super) fn plus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Slow at both ends.
fn eased(t: f32) -> f32 {
    t - (t * std::f32::consts::TAU).sin() * 0.06
}

pub(super) fn solid_at(state: &mut crate::world::SimState, cmodel: u32, at: [f32; 3]) {
    for cap in state.entity_collision_capabilities_mut() {
        for brush in cap
            .linked_brushes
            .iter_mut()
            .filter(|b| b.cmodel_handle == cmodel)
        {
            brush.origin = at;
        }
    }
}

/// Where everything solid of a lift is: in `view`, with its doors open while
/// it stands.
fn solids(
    state: &mut crate::world::SimState,
    lift: &Lift,
    view: LiftView,
    off: [f32; 3],
    works: bool,
) {
    // Riders hang on to a moving cage, and nothing must catch them.
    let hangs = lift.kind == LiftKind::Zip && view.moving;
    for piece in lift.cab.iter().filter(|p| p.cmodel != 0) {
        solid_at(
            state,
            piece.cmodel,
            if hangs {
                sunk(piece)
            } else {
                plus(piece.origin, off)
            },
        );
    }
    for door in lift.doors.iter().filter(|d| d.piece.cmodel != 0) {
        let open = works && !view.moving && door.end.is_none_or(|end| end == view.end);
        let shut = if door.aboard {
            plus(door.piece.origin, off)
        } else {
            door.piece.origin
        };
        solid_at(
            state,
            door.piece.cmodel,
            if open { sunk(&door.piece) } else { shut },
        );
    }
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some((map, view)) = state
        .zombies
        .as_ref()
        .map(|z| (Arc::clone(&z.map), z.view.clone()))
    else {
        return;
    };
    for (lift, of) in map.lifts.iter().zip(&view.lifts) {
        let (off, works) = match lift.kind {
            LiftKind::Deck(i) => (
                view.decks
                    .get(usize::from(i))
                    .map_or([0.0; 3], |d| minus(d.at, lift.cab[0].origin)),
                view.flags & plan::CABLE_CAR_RUNS != 0,
            ),
            _ => (lift.end(of.end), true),
        };
        solids(state, lift, *of, off, works);
    }
}

fn pose(world: &mut FrameWorld, lift: &Lift, off: [f32; 3], doors: &[f32], speed: [f32; 3]) {
    for piece in &lift.cab {
        place(world, piece, plus(piece.origin, off), piece.angles);
        // Standing still for the trajectory, but known to be under way.
        if let Some(mover) = mover_of(world, piece) {
            mover.state.tr_delta = speed;
        }
    }
    for (door, open) in lift.doors.iter().zip(doors) {
        let slid = plus(door.piece.origin, door.by.map(|d| d * open));
        place(
            world,
            &door.piece,
            if door.aboard { plus(slid, off) } else { slid },
            door.piece.angles,
        );
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.lifts = map
        .lifts
        .iter()
        .map(|lift| LiftHost {
            ready: false,
            runs: lift.lever.is_none() && !matches!(lift.kind, LiftKind::Deck(_)),
            doors: lift
                .doors
                .iter()
                .map(|d| {
                    let shut = matches!(lift.kind, LiftKind::Deck(_));
                    f32::from(!shut && d.end.is_none_or(|end| end == 0))
                })
                .collect(),
            ..LiftHost::default()
        })
        .collect();
    z.view.lifts = vec![LiftView::default(); map.lifts.len()];
    world.carried.clear();
    for lift in &map.lifts {
        light(world, lift, false);
    }
    z.view.decks = map.lifts.iter().filter_map(deck_at_rest).collect();
    for (lift, host) in map.lifts.iter().zip(&z.host.lifts) {
        pose(world, lift, [0.0; 3], &host.doors, [0.0; 3]);
        solids(world, lift, LiftView::default(), [0.0; 3], host.runs);
        if let Some(lever) = &lift.lever {
            place(world, lever, lever.origin, lever.angles);
        }
    }
}

/// What can be done at lift `i`: from where, and whether that is a call.
pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], usize, bool)> {
    let mut out = Vec::new();
    for (i, lift) in z.map.lifts.iter().enumerate() {
        let (Some(host), Some(view)) = (z.host.lifts.get(i), z.view.lifts.get(i)) else {
            continue;
        };
        if view.moving || z.host.now_ms < host.ready_ms {
            continue;
        }
        if host.runs {
            out.push((plus(lift.buy, lift.end(view.end)), i, false));
        }
        let deck = matches!(lift.kind, LiftKind::Deck(_));
        if let Some(at) = lift.calls[usize::from(1 - view.end)].filter(|_| host.runs || !deck) {
            out.push((at, i, true));
        }
    }
    out
}

pub(super) fn cost(z: &Zombies, i: usize, call: bool) -> i32 {
    let lift = &z.map.lifts[i];
    match () {
        () if !z.host.lifts[i].runs => 0,
        () if call => lift.call_cost,
        () => lift.cost,
    }
}

/// Whether `at` is in the cab, which stands at `off`.
fn aboard(lift: &Lift, off: [f32; 3], at: [f32; 3]) -> bool {
    let (mid, half) = lift
        .bounds
        .unwrap_or((lift.hold.origin, [64.0, 64.0, 80.0]));
    (0..3).all(|a| (at[a] - mid[a] - off[a]).abs() <= half[a] + if a == 2 { 24.0 } else { 0.0 })
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    i: usize,
    call: bool,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let lift = &map.lifts[i];
    let off = lift.end(z.view.lifts[i].end);
    // Nobody may stand in its doors.
    let blocked = lift
        .doors
        .iter()
        .filter(|d| d.aboard && d.piece.cmodel != 0)
        .filter(|d| d.end.is_none_or(|end| end == z.view.lifts[i].end))
        .any(|d| {
            let door = plus(d.piece.origin, off);
            world
                .players_on_foot()
                .iter()
                .any(|(_, at)| flat(*at, door) < 34.0 && (at[2] - door[2]).abs() < 90.0)
        });
    if blocked {
        if let Some(at) = world.player(id).map(|ps| ps.origin) {
            play(world, tick, "no_purchase", 2046, at);
        }
        return;
    }
    if !pay(world, tick, z, id, cost(z, i, call)) {
        return;
    }
    diag::info!(
        Sim,
        "zombies: lift {i} sets off from end {}",
        z.view.lifts[i].end
    );
    // Nothing shuts on the zip line.
    z.host.lifts[i].stage = Stage::Shutting(if lift.kind == LiftKind::Zip {
        now
    } else {
        now + DOORS_MS
    });
    z.view.lifts[i].moving = true;
    if let Some(lever) = lift.lever.as_ref().filter(|_| call) {
        play(world, tick, "zmb_switch_flip", 2046, lever.origin);
        turn_lever(z, lever, true, now);
    }
    if lift.kind == LiftKind::Cab {
        play(
            world,
            tick,
            "zmb_elevator_door_close",
            2046,
            plus(lift.cab[0].origin, off),
        );
    }
}

/// Where a moving floor is before it has gone anywhere.
fn deck_at_rest(lift: &Lift) -> Option<decks::DeckView> {
    let at = lift.cab.first()?.origin;
    matches!(lift.kind, LiftKind::Deck(_)).then_some(decks::DeckView {
        at,
        ..Default::default()
    })
}

/// The cable car has power, from `end`: its doors open there, or it comes.
pub(super) fn power_deck(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, end: u8, now: i32) {
    let map = Arc::clone(&z.map);
    let deck = |l: &Lift| matches!(l.kind, LiftKind::Deck(_));
    let Some(i) = map.lifts.iter().position(deck) else {
        return;
    };
    if z.host.lifts[i].runs {
        return;
    }
    z.host.lifts[i].runs = true;
    z.view.flags |= plan::CABLE_CAR_RUNS;
    let lift = &map.lifts[i];
    let view = z.view.lifts[i];
    if end == view.end {
        solids(world, lift, view, lift.end(view.end), true);
    } else {
        z.host.lifts[i].stage = Stage::Shutting(now);
        z.view.lifts[i].moving = true;
    }
    play(
        world,
        tick,
        "zmb_gondola_door",
        2046,
        plus(lift.cab[0].origin, lift.end(view.end)),
    );
}

fn light(world: &mut FrameWorld, lift: &Lift, ready: bool) {
    for (i, lights) in lift.lights.iter().enumerate() {
        for lamp in lights {
            let at = if ready == (i == 1) {
                lamp.origin
            } else {
                sunk(lamp)
            };
            place(world, lamp, at, lamp.angles);
        }
    }
}

fn turn_lever(z: &mut Zombies, lever: &Piece, down: bool, now: i32) {
    z.host.moves.retain(|m| m.piece != *lever);
    z.host.moves.push(Move {
        piece: lever.clone(),
        start_ms: now,
        lasts_ms: 500,
        kind: if down { MoveKind::Open } else { MoveKind::Shut },
    });
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let step = crate::MATCH_TICK_MS as i32;
    for (i, lift) in map.lifts.iter().enumerate() {
        let (Some(mut host), Some(mut view)) =
            (z.host.lifts.get(i).cloned(), z.view.lifts.get(i).copied())
        else {
            continue;
        };
        let stood = view;
        let from = lift.end(view.end);
        let zip = lift.kind == LiftKind::Zip;
        let deck = match lift.kind {
            LiftKind::Deck(i) => Some(usize::from(i)),
            _ => None,
        };
        // The way back is the same path the other way.
        let way = |t: f32| {
            lift.along(if view.end == 0 {
                eased(t)
            } else {
                1.0 - eased(t)
            })
        };
        let mut off = from;
        let mut going = [0.0; 3];
        match host.stage {
            Stage::Still => {}
            Stage::Shutting(until) => {
                if now >= until {
                    // They walk about on a floor of their own.
                    host.riders = world
                        .players_on_foot()
                        .into_iter()
                        .filter(|(_, at)| deck.is_none() && aboard(lift, from, *at))
                        .collect();
                    if deck.is_some() {
                        play(
                            world,
                            tick,
                            "zmb_gondola_start",
                            2046,
                            plus(lift.cab[0].origin, from),
                        );
                    } else if zip {
                        world.carried.extend(host.riders.iter().map(|(id, _)| *id));
                        play(
                            world,
                            tick,
                            "motor_start_left",
                            2046,
                            lift.calls[1].unwrap_or(lift.buy),
                        );
                    } else {
                        play(
                            world,
                            tick,
                            "zmb_elevator_start",
                            2046,
                            plus(lift.cab[0].origin, from),
                        );
                    }
                    host.stage = Stage::Under(now);
                }
            }
            Stage::Under(since) => {
                let t = ((now - since) as f32 / lift.takes_ms.max(1) as f32).min(1.0);
                if deck.is_some() {
                    off = way(t);
                    if now >= host.hums_ms {
                        host.hums_ms = now + 3_000;
                        play(
                            world,
                            tick,
                            "zmb_gondola_loop",
                            2046,
                            plus(lift.cab[0].origin, off),
                        );
                    }
                }
                if zip {
                    off = way(t);
                    let next =
                        way(((now + step - since) as f32 / lift.takes_ms.max(1) as f32).min(1.0));
                    let speed: [f32; 3] =
                        std::array::from_fn(|a| (next[a] - off[a]) * 1000.0 / step as f32);
                    going = speed;
                    for (id, stood) in &host.riders {
                        if let Some(ps) = world.player_mut(*id) {
                            ps.origin = std::array::from_fn(|a| stood[a] + off[a] - from[a]);
                            ps.origin[2] += 1.0;
                            ps.velocity = if t < 1.0 { speed } else { [0.0; 3] };
                        }
                    }
                    if let Some((mid, _)) = lift.bounds {
                        let cage = plus(mid, off);
                        crate::creatures::kill_where(world, tick, now, |c| {
                            flat(c.origin, cage) < CAGE_KILLS
                                && (c.origin[2] - cage[2]).abs() < 90.0
                        });
                    }
                    if now >= host.hums_ms {
                        host.hums_ms = now + 450;
                        play(
                            world,
                            tick,
                            "rope_creak",
                            2046,
                            plus(lift.cab[0].origin, off),
                        );
                    }
                }
                if t >= 1.0 {
                    going = [0.0; 3];
                    view.end = 1 - view.end;
                    off = lift.end(view.end);
                    let by: [f32; 3] = std::array::from_fn(|a| off[a] - from[a]);
                    if !zip && deck.is_none() {
                        shift(world, lift, from, by);
                    }
                    for (id, _) in host.riders.drain(..) {
                        world.carried.retain(|c| *c != id);
                    }
                    view.moving = false;
                    host.stage = Stage::Still;
                    host.ready_ms = now + if z.host.hurried { 1_000 } else { lift.rests_ms };
                    diag::info!(Sim, "zombies: lift {i} is at end {}", view.end);
                    let at = plus(lift.cab[0].origin, off);
                    play(
                        world,
                        tick,
                        if deck.is_some() {
                            "zmb_gondola_stop"
                        } else if zip {
                            "platform_bang"
                        } else {
                            "zmb_elevator_door_open"
                        },
                        2046,
                        at,
                    );
                    if let Some(lever) = &lift.lever {
                        turn_lever(z, lever, false, now);
                    }
                    if let Some(door) = lift.opens.filter(|_| view.end == 1) {
                        open_door(world, tick, z, door, now);
                    }
                    host.runs = true;
                }
            }
        }
        let ready = host.runs && !view.moving && now >= host.ready_ms;
        if ready != host.ready {
            host.ready = ready;
            light(world, lift, ready);
        }
        let mut turning = view != stood || (zip && view.moving);
        for (door, open) in lift.doors.iter().zip(&mut host.doors) {
            let works = host.runs || deck.is_none();
            let wanted =
                f32::from(works && !view.moving && door.end.is_none_or(|end| end == view.end));
            if *open != wanted {
                let most = step as f32 / DOORS_MS as f32;
                *open += (wanted - *open).clamp(-most, most);
                turning = true;
            }
        }
        if let Some((deck, rest)) = deck.zip(deck_at_rest(lift)) {
            let to = decks::DeckView {
                at: plus(rest.at, off),
                ..Default::default()
            };
            turning |= to != z.view.decks[deck];
            decks::go(world, z, deck, rest, to, &|at| aboard(lift, [0.0; 3], at));
        }
        let works = host.runs || deck.is_none();
        if turning || matches!(host.stage, Stage::Shutting(until) if until == now + DOORS_MS) {
            solids(world, lift, view, off, works);
        }
        if turning {
            pose(world, lift, off, &host.doors, going);
        }
        z.host.lifts[i] = host;
        z.view.lifts[i] = view;
    }
}

/// Everyone in the cab comes along: nothing can be seen out of it, so it and
/// they change places at once.
fn shift(world: &mut FrameWorld, lift: &Lift, from: [f32; 3], by: [f32; 3]) {
    for (id, at) in world.players_on_foot() {
        if aboard(lift, from, at) {
            world.set_origin(id, plus(at, by));
        }
    }
    for c in &mut world.creatures.list {
        if c.alive() && aboard(lift, from, c.view.origin) {
            c.view.origin = plus(c.view.origin, by);
        }
    }
}

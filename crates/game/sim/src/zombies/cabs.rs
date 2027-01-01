//! Die Rise's lifts go from floor to floor by themselves, whoever is in
//! them or on them, and take their machines along.

use super::*;
use crate::zombies_map::Cab;

const SPEED: f32 = 100.0;
const RESTS_MS: [i32; 2] = [5_000, 20_000];
const REVIVE_RESTS_MS: [i32; 2] = [15_000, 25_000];
const TELLS_MS: i32 = 5_000;
const HELD_MS: i32 = 5_000;
const ALARM_MS: i32 = 3_000;
/// Half as wide as the shaft.
const HALF: f32 = 64.0;
const FLOOR: f32 = 8.0;
const ROOF: f32 = 151.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Waits,
    Rests(i32),
    /// The doors bang; it leaves then.
    Tells(i32),
    /// Back up to the top, with a bell first.
    Alarm(i32),
    Goes {
        from: [f32; 3],
        start_ms: i32,
        lasts_ms: i32,
    },
}

#[derive(Clone, Copy, Debug)]
struct CabHost {
    stage: Stage,
    stop: usize,
    next: usize,
    held_since: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CabsHost {
    cabs: Vec<CabHost>,
}

fn rest(cab: &Cab) -> decks::DeckView {
    decks::DeckView {
        at: cab.pieces[0].origin,
        ..Default::default()
    }
}

fn first_deck(z: &Zombies) -> usize {
    z.view.decks.len().saturating_sub(z.map.second.cabs.len())
}

fn within(cab: &Cab, p: [f32; 3]) -> bool {
    let of = &cab.pieces[0];
    let (sin, cos) = of.angles[1].to_radians().sin_cos();
    let d = [p[0] - of.origin[0], p[1] - of.origin[1]];
    (d[0] * cos + d[1] * sin).abs() < HALF && (d[1] * cos - d[0] * sin).abs() < HALF
}

/// Where a machine that the map has at `p` is now.
pub(super) fn now_at(z: &Zombies, p: [f32; 3]) -> [f32; 3] {
    let first = first_deck(z);
    let mut cabs = z.map.second.cabs.iter().enumerate();
    cabs.find(|(_, cab)| cab.machine.is_some_and(|at| dist2(at, p) < 1.0))
        .and_then(|(i, cab)| Some(rest(cab).carry(z.view.decks.get(first + i)?, p)))
        .unwrap_or(p)
}

/// Where `p`, that goes with that lift, is now.
pub(super) fn carried(z: &Zombies, cab: usize, p: [f32; 3]) -> [f32; 3] {
    let deck = z.view.decks.get(first_deck(z) + cab);
    let of = z.map.second.cabs.get(cab);
    of.zip(deck).map_or(p, |(of, deck)| rest(of).carry(deck, p))
}

/// Whether `p` is in the shaft of a lift, where no path is.
pub(super) fn in_shaft(z: &Zombies, p: [f32; 3]) -> bool {
    z.map.second.cabs.iter().any(|cab| {
        let low = cab.stops.iter().map(|s| s[2]).fold(f32::MAX, f32::min);
        let high = cab.stops.iter().map(|s| s[2]).fold(f32::MIN, f32::max);
        within(cab, p) && (low - 40.0..high + 200.0).contains(&p[2])
    })
}

/// Whether stepping from `a` to `b` would lead into a shaft with no lift to
/// step into.
pub(super) fn shut_between(z: &Zombies, a: [f32; 3], b: [f32; 3]) -> bool {
    let first = first_deck(z);
    z.map.second.cabs.iter().enumerate().any(|(i, cab)| {
        if !within(cab, b) || within(cab, a) {
            return false;
        }
        let Some(now) = z.view.decks.get(first + i) else {
            return false;
        };
        let up = b[2] - now.at[2];
        in_shaft(z, b) && (up - FLOOR).abs() > 24.0 && (up - ROOF).abs() > 30.0
    })
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let cabs = map.second.cabs.iter();
    z.view.decks.extend(cabs.clone().map(rest));
    z.host.cabs.cabs = cabs
        .map(|cab| CabHost {
            stage: Stage::Waits,
            stop: cab.start,
            next: cab.start,
            held_since: None,
        })
        .collect();
    for piece in map.second.cabs.iter().flat_map(|c| &c.pieces) {
        place(world, piece, piece.origin, piece.angles);
    }
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some(z) = &state.zombies else { return };
    let (map, decks) = (Arc::clone(&z.map), z.view.decks.clone());
    let first = first_deck(z);
    for (cab, now) in map.second.cabs.iter().zip(decks.iter().skip(first)) {
        decks::set_solids(state, &cab.pieces, rest(cab), *now);
    }
}

fn between(world: &mut FrameWorld, [least, most]: [i32; 2]) -> i32 {
    least + world.combat_rng_mut().next_index((most - least) as usize) as i32
}

/// A quarter of the time to gather speed and a quarter to lose it.
fn eased(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let whole = 0.75;
    if t < 0.25 {
        2.0 * t * t / whole
    } else if t > 0.75 {
        1.0 - 2.0 * (1.0 - t).powi(2) / whole
    } else {
        (t - 0.125) / whole
    }
}

/// Those a cab coming down lands on.
fn crush(world: &mut FrameWorld, z: &mut Zombies, cab: &Cab, bottom: f32) {
    let under = |at: [f32; 3], tall: f32| {
        within(cab, at) && at[2] < bottom - 4.0 && at[2] + tall > bottom - 4.0
    };
    for (id, at) in world.players_on_foot() {
        if under(at, 60.0) {
            z.host.harm.push((id, 1_000, at));
        }
    }
    let list = world.creatures.list.iter();
    let flat = list.filter(|c| c.alive() && under(c.view.origin, 50.0));
    let flat: Vec<u32> = flat.map(|c| c.view.id).collect();
    for id in flat {
        z.host.turned.hits.push((id, NO_OWNER, i32::MAX / 4));
    }
}

/// Has the lift that calls nearest `at` come there. Whether one will.
pub(super) fn call(z: &mut Zombies, at: [f32; 3], now: i32) -> bool {
    let map = Arc::clone(&z.map);
    let mut best: Option<(f32, usize, usize)> = None;
    for (i, cab) in map.second.cabs.iter().enumerate() {
        for (stop, spot) in cab.stops.iter().enumerate() {
            let far = dist2(*spot, at);
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, i, stop));
            }
        }
    }
    let Some((far, i, stop)) = best else {
        return false;
    };
    let host = &mut z.host.cabs.cabs[i];
    if far > 400.0 * 400.0 || matches!(host.stage, Stage::Goes { .. }) {
        return false;
    }
    host.next = stop;
    host.stage = Stage::Tells(now + 500);
    true
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    if map.second.cabs.is_empty() || z.view.phase == ZombiesPhase::Over {
        return;
    }
    let first = first_deck(z);
    let mut leaving = 0;
    for (i, cab) in map.second.cabs.iter().enumerate() {
        let Some(mut host) = z.host.cabs.cabs.get(i).copied() else {
            continue;
        };
        let Some(deck) = z.view.decks.get(first + i).copied() else {
            continue;
        };
        let lone = cab.perk == "specialty_quickrevive" && z.view.players.len() == 1;
        let rests = if cab.perk == "specialty_quickrevive" {
            REVIVE_RESTS_MS
        } else {
            RESTS_MS
        };
        let packs = cab.perk == "specialty_weapupgrade";
        let mut to = deck;
        match host.stage {
            Stage::Waits => {
                if z.view.power || lone {
                    host.stage = Stage::Rests(now + between(world, rests));
                }
            }
            Stage::Rests(until) => {
                // It leaves sooner with somebody in it.
                let mut riders = z.view.players.iter();
                let held = riders.any(|p| usize::from(p.deck) == first + i + 1);
                host.held_since = held.then(|| host.held_since.unwrap_or(now));
                let early = host.held_since.is_some_and(|t| now - t >= HELD_MS);
                if now >= until || early {
                    host.held_since = None;
                    host.next = (host.stop + 1) % cab.stops.len().max(1);
                    host.stage = Stage::Tells(now + if early { 1_500 } else { TELLS_MS });
                }
            }
            Stage::Tells(until) => {
                leaving |= 1 << i;
                let busy = packs && !matches!(z.host.pack, PackState::Idle);
                if now >= until && !busy {
                    if host.stop == cab.last && host.next == 0 {
                        play(world, tick, "amb_alarm_bell", 2046, deck.at);
                        host.stage = Stage::Alarm(now + ALARM_MS);
                    } else {
                        host.stage = Stage::Alarm(now);
                    }
                }
            }
            Stage::Alarm(until) => {
                if now >= until {
                    let far = (cab.stops[host.next][2] - deck.at[2]).abs();
                    let lasts_ms = (far / SPEED * 1_000.0) as i32;
                    play(world, tick, "zmb_elevator_ding", 2046, deck.at);
                    play(world, tick, "zmb_elevator_run_start", 2046, deck.at);
                    host.stage = Stage::Goes {
                        from: deck.at,
                        start_ms: now,
                        lasts_ms: lasts_ms.max(1),
                    };
                }
            }
            Stage::Goes {
                from,
                start_ms,
                lasts_ms,
            } => {
                let t = (now - start_ms) as f32 / lasts_ms as f32;
                let goal = cab.stops[host.next];
                to.at[2] = from[2] + (goal[2] - from[2]) * eased(t);
                if to.at[2] < deck.at[2] {
                    crush(world, z, cab, to.at[2]);
                }
                if t >= 1.0 {
                    to.at = goal;
                    host.stop = host.next;
                    host.stage = Stage::Rests(now + between(world, rests));
                    play(world, tick, "zmb_elevator_run_stop", 2046, goal);
                    play(world, tick, "zmb_elevator_ding", 2046, goal);
                }
            }
        }
        z.host.cabs.cabs[i] = host;
        let rest = rest(cab);
        let aboard = |at: [f32; 3]| {
            let up = at[2] - rest.at[2];
            within(cab, at) && (-6.0..230.0).contains(&up)
        };
        decks::go(world, z, first + i, rest, to, &aboard);
        if to != deck {
            decks::set_solids(world, &cab.pieces, rest, to);
            for piece in &cab.pieces {
                place(world, piece, rest.carry(&to, piece.origin), piece.angles);
            }
        }
    }
    z.view.leaving = leaving;
}

/// A console by a lift that is elsewhere, for whoever has the key.
pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<[f32; 3]> {
    if !z.view.power || !benches::holds(z, id, plan::KEY) {
        return Vec::new();
    }
    let first = first_deck(z);
    let away = |at: &[f32; 3]| {
        let decks = z.view.decks.get(first..).unwrap_or_default();
        let cabs = z.map.second.cabs.iter().zip(decks);
        let stops = cabs.flat_map(|(cab, deck)| cab.stops.iter().map(move |s| (*s, deck)));
        let near = stops.min_by(|a, b| dist2(a.0, *at).total_cmp(&dist2(b.0, *at)));
        near.is_some_and(|(stop, deck)| (stop[2] - deck.at[2]).abs() > 20.0)
    };
    let consoles = z.map.second.consoles.iter();
    consoles.copied().filter(|at| away(at)).collect()
}

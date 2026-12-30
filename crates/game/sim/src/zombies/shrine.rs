//! Shangri-La's temple under way.

use super::lifts::{plus, solid_at};
use super::*;
use crate::zombies_map::Shrine;

const PLATE_RISES: f32 = 10.0;
const PLATE_MS: i32 = 2_000;
const STAIRS_MS: i32 = 3_000;
const CLIP_RISES: f32 = 72.0;
const OPEN_MS: i32 = 60_000;
const TIMER_BACK_MS: i32 = 4_000;
/// How fast the water carries someone.
const FLOW: f32 = 400.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Shut,
    Rising(i32),
    Open(i32),
    /// The water is down and the stairs with it.
    Resets(i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ShrineHost {
    stage: Stage,
    /// Which plates count for how many players: the first for one, and so on.
    order: Vec<usize>,
    /// How far each plate and flight is up.
    plates: Vec<f32>,
    flights: Vec<f32>,
    washed: Vec<(ClientId, [f32; 3])>,
}

fn clip(state: &mut crate::world::SimState, shrine: &Shrine, open: bool) {
    let up = if open { CLIP_RISES } else { 0.0 };
    let at = plus(shrine.clip.origin, [0.0, 0.0, up]);
    solid_at(state, shrine.clip.cmodel, at);
    let barrier = &shrine.barrier;
    let at = if open { sunk(barrier) } else { barrier.origin };
    solid_at(state, barrier.cmodel, at);
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some((map, open)) = state
        .zombies
        .as_ref()
        .map(|z| (Arc::clone(&z.map), z.view.stairs))
    else {
        return;
    };
    if let Some(shrine) = &map.shrine {
        clip(state, shrine, open);
    }
}

fn draw_lots(world: &mut FrameWorld, z: &mut Zombies) {
    let order = &mut z.host.shrine.order;
    for i in (1..order.len()).rev() {
        order.swap(i, world.combat_rng_mut().next_index(i + 1));
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(shrine) = &map.shrine else {
        return;
    };
    z.host.shrine = ShrineHost {
        order: (0..shrine.plates.len()).collect(),
        plates: vec![0.0; shrine.plates.len()],
        flights: vec![0.0; shrine.flights.len()],
        ..ShrineHost::default()
    };
    z.view.stairs = false;
    draw_lots(world, z);
    for flight in &shrine.flights {
        let at = plus(flight.stone.origin, [0.0, 0.0, flight.down]);
        place(world, &flight.stone, at, flight.stone.angles);
    }
    for plate in &shrine.plates {
        place(world, &plate.stone, plate.stone.origin, plate.stone.angles);
    }
    clip(world, shrine, false);
}

/// Along the points of `path`, `t` of the way.
fn along(path: &[[f32; 3]], t: f32) -> [f32; 3] {
    let legs = path.len().saturating_sub(1).max(1) as f32;
    let at = t.clamp(0.0, 1.0) * legs;
    let i = (at as usize).min(path.len().saturating_sub(2));
    let (a, b) = (path[i], path[(i + 1).min(path.len() - 1)]);
    let part = at - i as f32;
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * part)
}

fn step_to(now: &mut f32, wanted: f32, lasts: i32) -> bool {
    if *now == wanted {
        return false;
    }
    let most = crate::MATCH_TICK_MS as f32 / lasts as f32;
    *now += (wanted - *now).clamp(-most, most);
    true
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(shrine) = &map.shrine else {
        return;
    };
    let players = world.players_on_foot();
    let needed = players.len().clamp(1, shrine.plates.len());
    let mut host = std::mem::take(&mut z.host.shrine);
    let ready = z.view.power && host.stage == Stage::Shut;
    let mut pressed = 0;
    for (i, plate) in shrine.plates.iter().enumerate() {
        let wanted = ready && host.order.iter().position(|p| *p == i) < Some(needed);
        let under = wanted && players.iter().any(|(_, at)| plate.over.holds(*at));
        let up = &mut host.plates[i];
        if under && *up == 0.0 {
            pressed += 1;
        }
        let was = *up;
        if step_to(up, f32::from(wanted && !under), PLATE_MS) {
            let at = plus(plate.stone.origin, [0.0, 0.0, PLATE_RISES * *up]);
            place(world, &plate.stone, at, plate.stone.angles);
            if *up == 0.0 || was == 0.0 {
                play(
                    world,
                    tick,
                    "zmb_pressure_plate_lock",
                    2046,
                    plate.stone.origin,
                );
            }
        }
    }
    let dial = |k: usize| {
        k >= needed
            || host.order.get(k).is_some_and(|&p| {
                let plate = &shrine.plates[p];
                players.iter().any(|(_, at)| plate.over.holds(*at))
            })
    };
    z.view.signs = match host.stage {
        Stage::Shut if ready => (0..4).filter(|k| dial(*k)).map(|k| 1 << k).sum(),
        Stage::Rising(_) => 15,
        _ => 0,
    };
    let raised = match host.stage {
        // One flight for each plate someone stands on.
        Stage::Shut => pressed,
        Stage::Rising(_) | Stage::Open(_) => shrine.flights.len(),
        Stage::Resets(_) => 0,
    };
    for (i, flight) in shrine.flights.iter().enumerate() {
        let up = &mut host.flights[i];
        let was = *up;
        if step_to(up, f32::from(i < raised), STAIRS_MS) {
            let by = flight.down + (flight.up - flight.down) * *up;
            let at = plus(flight.stone.origin, [0.0, 0.0, by]);
            place(world, &flight.stone, at, flight.stone.angles);
            if matches!(*up, 0.0 | 1.0) || matches!(was, 0.0 | 1.0) {
                play(world, tick, "zmb_staircase_lock", 2046, at);
            }
        }
    }
    let gears = |world: &mut FrameWorld, t: f32| {
        for (gear, path) in &shrine.timers {
            if path.len() > 1 {
                let turned = [gear.angles[0], gear.angles[1], gear.angles[2] - t * 1_440.0];
                place(world, gear, along(path, t), turned);
            }
        }
    };
    match host.stage {
        Stage::Shut => {
            if ready && pressed >= needed {
                diag::info!(Sim, "zombies: the temple's stairs rise");
                host.stage = Stage::Rising(now);
            }
        }
        Stage::Rising(since) => {
            if now >= since + STAIRS_MS {
                clip(world, shrine, true);
                z.view.stairs = true;
                host.stage = Stage::Open(now);
                play(world, tick, "evt_pap_timer_start", 2046, shrine.clip.origin);
            }
        }
        Stage::Open(since) => {
            gears(world, (now - since) as f32 / OPEN_MS as f32);
            if now >= since + OPEN_MS {
                diag::info!(Sim, "zombies: the water comes down the temple");
                let top = shrine.flow[0];
                play(world, tick, "evt_pap_water", 2046, top);
                effect(world, tick, "maps/zombie_temple/fx_ztem_pap", top);
                let inside = |at| shrine.rooms.iter().any(|room| room.holds(at));
                host.washed = players
                    .iter()
                    .copied()
                    .filter(|(_, at)| shrine.rooms[0].holds(*at))
                    .collect();
                world.carried.extend(host.washed.iter().map(|(id, _)| *id));
                let fell = crate::creatures::kill_where(world, tick, now, |c| inside(c.origin));
                z.host.to_spawn += fell as u32;
                host.stage = Stage::Resets(now);
            }
        }
        Stage::Resets(since) => {
            gears(world, 1.0 - (now - since) as f32 / TIMER_BACK_MS as f32);
            let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
            let end = shrine.flow.last().copied().unwrap_or_default();
            host.washed.retain_mut(|(id, at)| {
                // The water runs one way: along the second axis, and as high
                // as its path is there.
                let y = at[1] - FLOW * step;
                let there = y <= end[1];
                let height = shrine
                    .flow
                    .windows(2)
                    .find(|leg| y <= leg[0][1] && y >= leg[1][1])
                    .map_or(at[2], |leg| {
                        let t = (leg[0][1] - y) / (leg[0][1] - leg[1][1]).max(1.0);
                        leg[0][2] + (leg[1][2] - leg[0][2]) * t
                    });
                let to = [at[0], y, height + 1.0];
                if let Some(ps) = world.player_mut(*id) {
                    ps.velocity = std::array::from_fn(|k| (to[k] - at[k]) / step);
                    ps.origin = to;
                }
                *at = to;
                if there {
                    world.carried.retain(|c| c != id);
                    let stands = standing_room(world, to).unwrap_or(to);
                    world.set_origin(*id, stands);
                }
                !there
            });
            // Nobody who came late is shut in.
            let empty = !players.iter().any(|(_, at)| shrine.rooms[0].holds(*at));
            if now >= since + TIMER_BACK_MS && host.washed.is_empty() && empty {
                clip(world, shrine, false);
                z.view.stairs = false;
                host.stage = Stage::Shut;
                z.host.shrine = host;
                draw_lots(world, z);
                return;
            }
        }
    }
    z.host.shrine = host;
}

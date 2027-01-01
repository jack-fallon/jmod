//! Buried's hedge maze, which grows another way while nobody looks, and the
//! two fountains: once the giant has broken the town's and a blast the
//! maze's, the water in the maze takes people back to where they began.

use super::lifts::{plus, solid_at};
use super::plan::{Hedges, Stand};
use super::*;

/// Which gates stand at once, one group after the other.
const WAYS: [&[usize]; 6] = [
    &[1, 2, 3, 4],
    &[5, 6, 7, 8, 9],
    &[1, 10, 6, 4, 11],
    &[1, 3, 4, 12],
    &[5, 6, 12, 13],
    &[4, 6, 14],
];
const CHANGES_MS: i32 = 10_000;
const RISES_MS: i32 = 650;
const SINKS_MS: i32 = 1_000;
/// Between one gate and the next.
const APART_MS: i32 = 250;
/// Down here nothing of one shows.
const LOW: f32 = -168.0;
/// A gate's half, across its way and along it, and how high it stands.
const WIDE: f32 = 72.0;
const THICK: f32 = 7.0;
const TALL: f32 = 160.0;

/// The maze's fountain takes this much from what explodes, and nothing from
/// what does less than that at a time.
const STONE: i32 = 1_000;
const TELLS: i32 = 50;
/// The water comes up this far from where it waits.
const WATER_RISES: f32 = -77.0;
/// Nobody goes twice within this.
const DRY_MS: i32 = 1_000;
/// Two of them do not come out in one place.
const ROOM: f32 = 36.0;

#[derive(Clone, Debug, Default)]
pub(super) struct HedgesHost {
    /// The groups in the order they come, and which is next.
    order: Vec<usize>,
    next: usize,
    change_ms: i32,
    /// Gates still to begin, and when.
    begins: Vec<(usize, bool, i32)>,
    /// How far up each is, by its number.
    up: Vec<f32>,
    stone: i32,
    /// The town's fountain and the maze's.
    broken: [bool; 2],
    spray_ms: i32,
    end: usize,
    went: Vec<(ClientId, i32)>,
}

fn stands(bits: u32, number: usize) -> bool {
    bits & 1 << number != 0
}

fn solids(state: &mut crate::world::SimState, hedges: &Hedges, bits: u32) {
    for gate in &hedges.gates {
        let to = if stands(bits, gate.number) {
            gate.solid.origin
        } else {
            sunk(&gate.solid)
        };
        solid_at(state, gate.solid.cmodel, to);
    }
    // The bit no gate has: the maze's fountain is gone.
    for piece in hedges.stone.iter().filter(|p| p.cmodel != 0) {
        let to = if stands(bits, 0) {
            sunk(piece)
        } else {
            piece.origin
        };
        solid_at(state, piece.cmodel, to);
    }
}

/// A client's copy, for its own walking.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some((map, bits)) = state
        .zombies
        .as_ref()
        .map(|z| (Arc::clone(&z.map), z.view.hazards))
    else {
        return;
    };
    if let Some(hedges) = &map.second.hedges {
        solids(state, hedges, bits);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(hedges) = &map.second.hedges else {
        return;
    };
    let most = hedges.gates.iter().map(|g| g.number).max().unwrap_or(0);
    z.host.hedges = HedgesHost {
        next: WAYS.len(),
        up: vec![0.0; most + 1],
        ..HedgesHost::default()
    };
    z.view.hazards = 0;
    for gate in &hedges.gates {
        let to = plus(gate.seen.origin, [0.0, 0.0, LOW]);
        place(world, &gate.seen, to, gate.seen.angles);
    }
    solids(world, hedges, 0);
    diag::info!(
        Sim,
        "zombies: {} gates in the maze, {} places in its leaves, the fountain's barrier {:?}, water {:?}",
        hedges.gates.len(),
        hedges.leaves.len(),
        hedges.barrier,
        hedges.water.bounds
    );
}

/// Whether a gate that stands is between `a` and `b`.
pub(super) fn shut_between(z: &Zombies, a: [f32; 3], b: [f32; 3]) -> bool {
    let bits = z.view.hazards;
    let Some(hedges) = z.map.second.hedges.as_ref().filter(|_| bits != 0) else {
        return false;
    };
    hedges
        .gates
        .iter()
        .filter(|g| stands(bits, g.number))
        .any(|gate| {
            let at = gate.seen.origin;
            let turned = (gate.seen.angles[1].rem_euclid(180.0) - 90.0).abs() < 45.0;
            let half = if turned { [THICK, WIDE] } else { [WIDE, THICK] };
            let lo = [at[0] - half[0], at[1] - half[1], at[2]];
            let hi = [at[0] + half[0], at[1] + half[1], at[2] + TALL];
            hazards::enters((lo, hi), a, b)
        })
}

/// Out of which leaves one comes that belongs to the maze: those near
/// somebody in there, and sooner behind them than before them.
pub(super) fn leaves(world: &mut FrameWorld, z: &Zombies, from: [f32; 3]) -> Option<Stand> {
    let hedges = z.map.second.hedges.as_ref()?;
    hedges.leaves.iter().find(|l| l.0 == from)?;
    let mut inside = world.players_on_foot();
    inside.retain(|(_, at)| hedges.inside.holds(*at));
    let mut near: Vec<Stand> = Vec::new();
    if !inside.is_empty() {
        let at = inside[world.combat_rng_mut().next_index(inside.len())].1;
        let reach = match world.combat_rng_mut().next_index(100) {
            0..=75 => 256.0,
            _ => 512.0,
        };
        let free = |l: &&Stand| (ROOM..reach).contains(&flat(l.0, at));
        near = hedges.leaves.iter().filter(free).copied().collect();
        let towards = |l: &Stand| {
            let way = (at[1] - l.0[1]).atan2(at[0] - l.0[0]).to_degrees();
            (way - l.1).to_radians().cos() > -0.75
        };
        if near.iter().any(towards) {
            near.retain(towards);
        }
    }
    let among = if near.is_empty() {
        &hedges.leaves
    } else {
        &near
    };
    Some(among[world.combat_rng_mut().next_index(among.len())])
}

/// What explodes wears the maze's fountain down.
pub(crate) fn blown(world: &mut FrameWorld, blast: &crate::damage::ExplosionBlast) {
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    let Some(hedges) = &z.map.second.hedges else {
        return;
    };
    let Some((lo, hi)) = hedges.target.bounds.filter(|_| !z.host.hedges.broken[1]) else {
        return;
    };
    let at = blast.origin;
    let near: [f32; 3] = std::array::from_fn(|i| at[i].clamp(lo[i], hi[i]));
    let far = dist2(near, at).sqrt() / blast.radius.max(1.0);
    if far >= 1.0 {
        return;
    }
    let harm = blast.outer_damage + (blast.inner_damage - blast.outer_damage) * (1.0 - far);
    if harm as i32 >= TELLS {
        z.host.hedges.stone += harm as i32;
        diag::info!(
            Sim,
            "zombies: the maze's fountain takes {harm:.0}, {} of {STONE}",
            z.host.hedges.stone
        );
    }
}

fn may_change(world: &FrameWorld, hedges: &Hedges) -> bool {
    let middle = hedges.inside.bounds.map_or([0.0; 3], |(lo, hi)| {
        std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5)
    });
    world.players_on_foot().into_iter().all(|(id, at)| {
        if hedges.inside.holds(at) {
            return false;
        }
        let looks = world.player(id).is_some_and(|ps| {
            let yaw = ps.viewangles[1].to_radians();
            let to = [middle[0] - at[0], middle[1] - at[1]];
            let far = to[0].hypot(to[1]).max(1.0);
            (to[0] * yaw.cos() + to[1] * yaw.sin()) / far > 0.5
        });
        !(looks && hedges.sight.holds(at))
    })
}

fn change(world: &mut FrameWorld, z: &mut Zombies, hedges: &Hedges, now: i32) {
    let host = &mut z.host.hedges;
    if host.next >= host.order.len() {
        host.order = (0..WAYS.len()).collect();
        for i in (1..host.order.len()).rev() {
            let other = world.combat_rng_mut().next_index(i + 1);
            host.order.swap(i, other);
        }
        host.next = 0;
    }
    let way = WAYS[host.order[host.next]];
    host.next += 1;
    host.change_ms = now + CHANGES_MS;
    host.begins.clear();
    let (mut up, mut down) = (0, 0);
    for gate in &hedges.gates {
        let wanted = way.contains(&gate.number);
        if wanted == stands(z.view.hazards, gate.number) {
            continue;
        }
        let count = if wanted { &mut up } else { &mut down };
        host.begins
            .push((gate.number, wanted, now + *count * APART_MS));
        *count += 1;
    }
    diag::info!(Sim, "zombies: the maze grows another way, {way:?}");
}

fn grow(world: &mut FrameWorld, z: &mut Zombies, hedges: &Hedges, now: i32) {
    let mut bits = z.view.hazards;
    z.host.hedges.begins.retain(|(number, up, at)| {
        if now < *at {
            return true;
        }
        let bit = 1 << number;
        bits = if *up { bits | bit } else { bits & !bit };
        false
    });
    for gate in &hedges.gates {
        let up = &mut z.host.hedges.up[gate.number];
        let wanted = stands(bits, gate.number);
        let lasts = if wanted { RISES_MS } else { SINKS_MS };
        if hazards::step_to(up, f32::from(wanted), lasts) {
            let to = plus(gate.seen.origin, [0.0, 0.0, LOW * (1.0 - *up)]);
            place(world, &gate.seen, to, gate.seen.angles);
        }
    }
    settle(world, z, hedges, bits);
}

fn settle(world: &mut FrameWorld, z: &mut Zombies, hedges: &Hedges, bits: u32) {
    if bits == z.view.hazards {
        return;
    }
    z.view.hazards = bits;
    solids(world, hedges, bits);
    if z.host.nav_ready {
        publish_paths(world, z);
    }
}

fn breaks(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, hedges: &Hedges, which: usize) {
    z.host.hedges.broken[which] = true;
    let at = hedges.fountains[which];
    let cue = ["sloth_fountain_start", "maze_fountain_start"][which];
    floors::cue(z, cue);
    let burst = "maps/zombie_buried/fx_buried_fountain_break";
    effect(world, tick, burst, at);
    play(world, tick, "zmb_sloth_barrier_break", 2046, at);
    if which == 1 {
        let bits = z.view.hazards | 1;
        settle(world, z, hedges, bits);
    }
    diag::info!(Sim, "zombies: {cue}");
}

fn goes(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, hedges: &Hedges, now: i32) {
    let Some((lo, hi)) = hedges.water.bounds else {
        return;
    };
    let wet = |at: [f32; 3]| {
        (0..2).all(|i| (lo[i]..hi[i]).contains(&at[i])) && at[2] < hi[2] + WATER_RISES
    };
    let here: Vec<(ClientId, [f32; 3])> = world
        .players_on_foot()
        .into_iter()
        .filter(|(id, at)| wet(*at) && z.host.hedges.went.iter().all(|w| w.0 != *id))
        .collect();
    for (id, at) in here {
        let people = world.players_on_foot();
        let clear = |end: &Stand| people.iter().all(|p| dist2(p.1, end.0) > ROOM * ROOM);
        let count = hedges.ends.len().max(1);
        let first = z.host.hedges.end;
        let mut ways = (0..count).map(|i| (first + i) % count);
        let Some(end) = ways.find(|i| hedges.ends.get(*i).is_some_and(clear)) else {
            continue;
        };
        z.host.hedges.end = (end + 1) % count;
        z.host.hedges.went.push((id, now + DRY_MS));
        let (to, yaw) = hedges.ends[end];
        let flash = "maps/zombie_buried/fx_buried_teleport_flash";
        play(world, tick, "zmb_buried_teleport", id.0 as i32, at);
        effect(world, tick, flash, plus(at, [0.0, 0.0, 40.0]));
        crate::map_pieces::teleport(world, id, to, yaw);
        effect(world, tick, flash, plus(to, [0.0, 0.0, 40.0]));
        play(world, tick, "zmb_buried_teleport", 2046, to);
        diag::info!(
            Sim,
            "zombies: the fountain takes client {} to {to:.0?}",
            id.0
        );
    }
}

/// Testing: both fountains break.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.host.hedges.stone = STONE;
    let barrier = z.map.second.hedges.as_ref().and_then(|h| h.barrier);
    if let Some(door) = barrier {
        open_door(world, tick, z, door, now);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(hedges) = &map.second.hedges else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    if now >= z.host.hedges.change_ms && may_change(world, hedges) {
        change(world, z, hedges, now);
    }
    grow(world, z, hedges, now);
    let fallen = hedges.barrier.is_some_and(|door| z.view.open[door]);
    if fallen && !z.host.hedges.broken[0] {
        breaks(world, tick, z, hedges, 0);
    }
    if z.host.hedges.stone >= STONE && !z.host.hedges.broken[1] {
        breaks(world, tick, z, hedges, 1);
    }
    if z.host.hedges.broken[0] && now >= z.host.hedges.spray_ms {
        z.host.hedges.spray_ms = now + 2_000;
        let at = hedges.fountains[0];
        let spray = "maps/zombie_buried/fx_buried_fountain_spray";
        effect(world, tick, spray, at);
        play(world, tick, "zmb_fountain_spray", 2046, at);
    }
    z.host.hedges.went.retain(|w| now < w.1);
    if z.host.hedges.broken == [true; 2] {
        goes(world, tick, z, hedges, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_way_takes_the_bit_of_the_fountain_or_a_gate_twice() {
        for way in WAYS {
            let bits = way.iter().fold(0u32, |bits, n| bits | 1 << n);
            assert_eq!(bits.count_ones() as usize, way.len());
            assert!(!stands(bits, 0) && way.iter().all(|n| (1..=14).contains(n)));
        }
    }
}

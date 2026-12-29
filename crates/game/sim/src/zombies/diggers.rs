//! Moon's excavators under way: each comes in its time, and breaks through
//! to where the air is unless somebody hacks its panel.

use super::*;
use crate::zombies_map::Digger;

/// From setting out to being there.
const COMES_MS: i32 = 240_000;
const LEAVES_MS: i32 = 120_000;
const LOWERS_MS: i32 = 11_000;
/// Through the roof this long after its arm starts down.
const BREAKS_MS: i32 = 8_000;
/// No sooner after the power comes on.
const FIRST_MS: i32 = 20_000;
/// A turn of its wheel.
const TURN_MS: i32 = 3_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Away,
    Coming,
    Lowering(i32),
    Digging,
    Raising(i32),
    Leaving,
}

#[derive(Clone, Copy, Debug, Default)]
struct Rig {
    stage: Stage,
    /// How much of its way it has come.
    share: f32,
    /// How much of its arm's way down.
    low: f32,
    spin: f32,
    broken: bool,
    /// How many of the computer's warnings are out.
    warned: usize,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DiggersHost {
    rigs: Vec<Rig>,
    /// Zones without air since one broke in.
    pub breached: Vec<usize>,
    powered_ms: Option<i32>,
    last_round: u16,
    /// Rounds that ended before the first came.
    waited: u16,
    sent: bool,
    /// Alarms and lines still to be played.
    due: Vec<(i32, String)>,
}

type Axes = [[f32; 3]; 3];

fn turned(axes: Axes, by: Axes) -> Axes {
    math_iw4::matrix_multiply(axes, by)
}

fn back(axes: Axes) -> Axes {
    std::array::from_fn(|i| std::array::from_fn(|j| axes[j][i]))
}

/// `v` as something with these axes has it, in the world.
fn out_of(axes: Axes, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (0..3).map(|k| v[k] * axes[k][i]).sum())
}

fn less(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Along its path.
fn stands(digger: &Digger, share: f32) -> ([f32; 3], [f32; 3]) {
    let long = |a: [f32; 3], b: [f32; 3]| less(a, b).iter().map(|d| d * d).sum::<f32>().sqrt();
    let whole: f32 = digger.path.windows(2).map(|p| long(p[0].0, p[1].0)).sum();
    let mut left = whole * share.clamp(0.0, 1.0);
    for leg in digger.path.windows(2) {
        let far = long(leg[0].0, leg[1].0);
        if left <= far {
            let t = left / far.max(0.001);
            let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            return (mix(leg[0].0, leg[1].0), mix(leg[0].1, leg[1].1));
        }
        left -= far;
    }
    digger.path.last().copied().unwrap_or_default()
}

fn pose(world: &mut FrameWorld, digger: &Digger, rig: &Rig, shown: bool) {
    let (origin, angles) = stands(digger, rig.share);
    // As the map has it, turned and moved with its tracks.
    let was = math_iw4::angles_to_axis(digger.tracks.angles);
    let turn = turned(back(was), math_iw4::angles_to_axis(angles));
    let moved = |at: [f32; 3]| {
        let d = out_of(turn, less(at, digger.tracks.origin));
        std::array::from_fn(|i| origin[i] + d[i])
    };
    let put = |world: &mut FrameWorld, piece: &Piece, at: [f32; 3], axes: Axes| {
        let mut at = at;
        if !shown {
            at[2] += AWAY;
        }
        place(world, piece, at, math_iw4::axis_to_angles(axes));
    };
    for piece in [&digger.tracks, &digger.cab] {
        let axes = turned(math_iw4::angles_to_axis(piece.angles), turn);
        put(world, piece, moved(piece.origin), axes);
    }
    let lies = digger.arm.angles;
    let lowered = [lies[0] + digger.lowers * rig.low, lies[1], lies[2]];
    let arm = turned(math_iw4::angles_to_axis(lowered), turn);
    let hinge = moved(digger.arm.origin);
    put(world, &digger.arm, hinge, arm);
    // Its wheel hangs on the arm and turns there.
    let own = back(math_iw4::angles_to_axis(lies));
    let reach = out_of(own, less(digger.wheel.origin, digger.arm.origin));
    let hub = out_of(arm, reach);
    let sits = turned(math_iw4::angles_to_axis(digger.wheel.angles), own);
    let wheel = turned(
        turned(math_iw4::angles_to_axis([rig.spin, 0.0, 0.0]), sits),
        arm,
    );
    put(
        world,
        &digger.wheel,
        std::array::from_fn(|i| hinge[i] + hub[i]),
        wheel,
    );
}

fn block(world: &mut FrameWorld, digger: &Digger, down: bool) {
    if let Some((volume, by)) = &digger.blocks {
        let mut piece = volume.brush.clone();
        if down {
            piece.origin = std::array::from_fn(|i| piece.origin[i] + by[i]);
        }
        place(world, &piece, piece.origin, piece.angles);
        solid(world, &piece, true);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(diggers) = &map.diggers else { return };
    z.host.diggers = DiggersHost {
        rigs: vec![Rig::default(); diggers.all.len()],
        ..DiggersHost::default()
    };
    for digger in &diggers.all {
        pose(world, digger, &Rig::default(), !outpost::earthly(z));
        block(world, digger, false);
    }
}

/// What the base's computer has to say, for everyone there.
fn tells(z: &mut Zombies, at_ms: i32, line: &str, digger: &Digger) {
    z.host
        .diggers
        .due
        .push((at_ms, format!("vox_mcomp_digger_{line}_{}", digger.line)));
}

fn send(z: &mut Zombies, which: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(digger) = map.diggers.as_ref().and_then(|d| d.all.get(which)) else {
        return;
    };
    let host = &mut z.host.diggers;
    host.rigs[which] = Rig {
        stage: Stage::Coming,
        broken: host.rigs[which].broken,
        ..Rig::default()
    };
    host.sent = true;
    host.last_round = z.view.round;
    tells(z, now, "start", digger);
    diag::info!(Sim, "zombies: the {} excavator sets out", digger.name);
}

/// Sends one that is away; with one on its way, that one is there at once.
pub(super) fn hurry(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    if let Some(rig) = z
        .host
        .diggers
        .rigs
        .iter_mut()
        .find(|r| r.stage == Stage::Coming)
    {
        rig.share = 1.0;
        return;
    }
    let away = idle(z);
    if !away.is_empty() {
        send(z, away[world.combat_rng_mut().next_index(away.len())], now);
    }
}

fn idle(z: &Zombies) -> Vec<usize> {
    let rigs = z.host.diggers.rigs.iter().enumerate();
    rigs.filter(|(_, r)| r.stage == Stage::Away)
        .map(|(i, _)| i)
        .collect()
}

/// Whether the one over the way to the teleporter has broken in, and is out of
/// the way again.
pub(super) fn has_dug_tunnel(z: &Zombies) -> bool {
    let all = z.map.diggers.iter().flat_map(|d| &d.all);
    all.zip(&z.host.diggers.rigs).any(|(digger, rig)| {
        let dug = digger.zones.iter().any(|zone| z.host.diggers.breached.contains(zone));
        digger.name == "teleporter" && dug && !rig.broken
    })
}

/// The panels that can be hacked: those of diggers under way.
pub(super) fn panels(z: &Zombies) -> impl Iterator<Item = (usize, [f32; 3])> + '_ {
    let all = z.map.diggers.iter().flat_map(|d| &d.all);
    all.zip(&z.host.diggers.rigs)
        .enumerate()
        .filter(|(_, (_, rig))| {
            !matches!(rig.stage, Stage::Away | Stage::Raising(_) | Stage::Leaving)
        })
        .map(|(i, (digger, _))| (i, digger.panel))
}

pub(super) fn turn_away(z: &mut Zombies, which: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(digger) = map.diggers.as_ref().and_then(|d| d.all.get(which)) else {
        return;
    };
    let rig = &mut z.host.diggers.rigs[which];
    rig.stage = if rig.stage == Stage::Coming {
        Stage::Leaving
    } else {
        Stage::Raising(now)
    };
    tells(z, now + 4_000, "hacked", digger);
    diag::info!(Sim, "zombies: the {} excavator is turned away", digger.name);
}

fn round_logic(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    if !z.view.power {
        return;
    }
    let round = z.view.round;
    let mut chance = |percent: usize| world.combat_rng_mut().next_index(100) < percent;
    let host = &mut z.host.diggers;
    let Some(powered) = host.powered_ms else {
        host.powered_ms = Some(now);
        host.last_round = round;
        return;
    };
    // Once each time a round has passed.
    if round <= host.last_round + host.waited || now - powered < FIRST_MS {
        return;
    }
    host.waited = round - host.last_round;
    let waited = host.waited;
    if z.host.outpost.on_earth || z.host.diggers.rigs.iter().any(|r| r.stage == Stage::Coming) {
        return;
    }
    let goes = if z.host.diggers.sent {
        let soonest = if round < 10 { 3 } else { 2 };
        waited >= 8 || (waited >= soonest && chance(20))
    } else {
        waited > 2 || chance(10)
    };
    let away = idle(z);
    if goes && !away.is_empty() {
        send(z, away[world.combat_rng_mut().next_index(away.len())], now);
        z.host.diggers.waited = 0;
    }
}

fn break_in(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, digger: &Digger, now: i32) {
    let host = &mut z.host.diggers;
    for zone in &digger.zones {
        if !host.breached.contains(zone) {
            host.breached.push(*zone);
        }
    }
    for wait in [0, 1_500, 3_000] {
        host.due.push((now + wait, "evt_breach_alarm".to_owned()));
    }
    tells(z, now + 5_000, "breach", digger);
    block(world, digger, true);
    if let Some(wreck) = &digger.wreck {
        place(world, wreck, wreck.origin, wreck.angles);
    }
    let falls = if digger.name == "biodome" {
        "maps/zombie_moon/fx_moon_biodome_ceiling_breach"
    } else {
        "maps/zombie_moon/fx_moon_ceiling_cave_collapse"
    };
    for at in &digger.dust {
        effect(world, tick, falls, *at);
    }
    if let Some((volume, by)) = &digger.blocks {
        // Whoever stands there is under it.
        let under = |at: [f32; 3]| volume.holds(less(at, *by));
        for (id, at) in world.players_on_foot() {
            if under(at) {
                z.host.harm.push((id, 100_000, at));
            }
        }
        let crushed = crate::creatures::kill_where(world, tick, now, |c| under(c.origin));
        z.host.to_spawn += crushed as u32;
    }
    z.host.recheck_doors_ms = Some(now + 100);
    diag::info!(Sim, "zombies: the {} excavator breaks in", digger.name);
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(diggers) = &map.diggers else { return };
    if z.view.phase == ZombiesPhase::Over || z.host.diggers.rigs.len() != diggers.all.len() {
        return;
    }
    round_logic(world, z, now);
    // Nobody sees or hears them from Earth.
    let here = world
        .players_on_foot()
        .iter()
        .any(|(_, at)| !crate::zombies_map::on_earth(*at));
    let mut due = std::mem::take(&mut z.host.diggers.due);
    due.retain(|(when, alias)| {
        if now < *when {
            return true;
        }
        for (id, at) in world.players_on_foot() {
            if here {
                play(world, tick, alias, id.0 as i32, at);
            }
        }
        false
    });
    z.host.diggers.due.extend(due);
    let step = crate::MATCH_TICK_MS as i32;
    let part = |of: i32| step as f32 / of as f32;
    for (which, digger) in diggers.all.iter().enumerate() {
        let mut rig = z.host.diggers.rigs[which];
        let hub = digger.arm.origin;
        match rig.stage {
            Stage::Away => {}
            Stage::Coming => {
                rig.share += part(COMES_MS);
                let left = ((1.0 - rig.share) * COMES_MS as f32) as i32;
                for (i, (at, line)) in [
                    (180_000, "start"),
                    (120_000, "start"),
                    (60_000, "time_60"),
                    (30_000, "time_30"),
                ]
                .into_iter()
                .enumerate()
                {
                    if left <= at && rig.warned == i {
                        rig.warned = i + 1;
                        if left > at - 1_000 {
                            tells(z, now, line, digger);
                        }
                    }
                }
                if rig.share >= 1.0 {
                    rig.share = 1.0;
                    rig.stage = Stage::Lowering(now);
                    play(world, tick, "evt_dig_arm_move", 2046, hub);
                }
            }
            Stage::Lowering(since) => {
                rig.low = ((now - since) as f32 / LOWERS_MS as f32).min(1.0);
                if now - since >= BREAKS_MS && !rig.broken {
                    rig.broken = true;
                    break_in(world, tick, z, digger, now);
                }
                if rig.low >= 1.0 {
                    rig.stage = Stage::Digging;
                }
            }
            Stage::Digging => {
                rig.spin = (rig.spin + 360.0 * part(TURN_MS)) % 360.0;
            }
            Stage::Raising(since) => {
                rig.low = (rig.low - part(LOWERS_MS)).max(0.0);
                if now - since >= 2_000 && rig.broken {
                    // The way is clear again; the air is gone for good.
                    rig.broken = false;
                    block(world, digger, false);
                    z.host.recheck_doors_ms = Some(now + 100);
                }
                if rig.low <= 0.0 {
                    rig.stage = Stage::Leaving;
                }
            }
            Stage::Leaving => {
                rig.share -= part(LEAVES_MS);
                if rig.share <= 0.0 {
                    rig = Rig::default();
                }
            }
        }
        z.host.diggers.rigs[which] = rig;
        pose(world, digger, &rig, here);
    }
}

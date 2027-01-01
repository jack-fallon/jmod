//! Shangri-La's spears, geysers and maze under way.

use super::lifts::{plus, solid_at};
use super::*;
use crate::zombies_map::{Hazards, Maze};

/// Each time they are set off they come out three times.
const THRUSTS: i32 = 3;
const THRUST_MS: i32 = 2_400;
const THRUST_WAITS_MS: i32 = 500;
const OUT_MS: i32 = 2_000;
const OUT_FAR: f32 = 105.0;
const OUT_IN_MS: i32 = 150;
const STAB: i32 = 5;
/// Whoever they strike is held up this long, and then safe for a moment.
const HELD_MS: i32 = 1_000;
const SPARED_MS: i32 = 1_500;
const HELD_PACE: f32 = 0.2;
/// The maze's mud.
const MUD_PACE: f32 = 0.35;

const BUILDS_MS: i32 = 1_800;
const SPOUTS_MS: i32 = 10_000;
const SPOUT_RESTS_MS: i32 = 5_000;
/// What it gives on the way out, towards firm ground.
const ASIDE: f32 = 175.0;
const GRAVITY: f32 = 800.0;
/// How far over its rim it carries, whatever ledge they stood on.
const CLEARS_BY: f32 = 100.0;

const FLOOR_RISES: f32 = 16.0;
const GATE_FALLS: f32 = -128.0;
const PATH_MS: i32 = 10_000;
const SHAKES_MS: i32 = 3_000;
const MAZE_RESTS_MS: i32 = 3_000;
/// The ways through, by square; the last of each group turn back on
/// themselves and are rarer.
const WAYS: [(&[usize], bool); 24] = [
    (&[5, 4, 3], false),
    (&[5, 4, 1, 0, 3], false),
    (&[5, 4, 7, 6, 3], false),
    (&[5, 4, 3, 6, 9, 12], false),
    (&[5, 4, 7, 10, 11, 14, 13, 12], false),
    (&[5, 4, 1, 0, 3, 6, 9, 12], false),
    (&[5, 4, 7, 8], true),
    (&[5, 4, 1, 0, 3, 6, 7, 8], true),
    (&[3, 4, 7, 10, 13, 12], false),
    (&[3, 4, 5, 8, 7, 6, 9, 12], false),
    (&[3, 4, 1, 2, 5, 8, 11, 10, 9, 12], false),
    (&[3, 4, 5], false),
    (&[3, 4, 7, 6, 9, 10, 11, 8, 5], false),
    (&[3, 4, 1, 2, 5], false),
    (&[3, 4, 7, 6], true),
    (&[3, 4, 1, 2, 5, 8, 7, 6], true),
    (&[12, 9, 6, 3], false),
    (&[12, 9, 10, 7, 4, 3], false),
    (&[12, 9, 10, 13, 14, 11, 8, 5, 4, 3], false),
    (&[12, 9, 6, 3, 4, 5], false),
    (&[12, 9, 10, 11, 8, 7, 4, 5], false),
    (&[12, 9, 6, 3, 0, 1, 2, 5], false),
    (&[12, 9, 10, 13], true),
    (&[12, 9, 6, 7, 10, 13], true),
];

/// Where the covers begin in `ZombiesView::hazards`, after the gates.
const COVERS: usize = 28;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Spout {
    #[default]
    Covered,
    Still,
    /// Someone stands in it since.
    Builds(i32),
    Up(i32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    #[default]
    Waits,
    Open(i32),
    Rests(i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct HazardsHost {
    /// Since when each strip thrusts, and how often it has struck.
    thrusts: Vec<Option<(i32, i32)>>,
    out: Vec<f32>,
    spouts: Vec<Spout>,
    /// Thrown up: who, when they leave the water, and to which side.
    pub flung: Vec<(ClientId, i32, f32)>,
    way: Way,
    path: Vec<usize>,
    paths: usize,
    shakes: bool,
    floors: Vec<f32>,
    gates: Vec<f32>,
    /// Who was struck, and when.
    struck: Vec<(ClientId, i32)>,
    /// The dead that go slowly here, until when, and how they went before.
    slowed: Vec<(u32, i32, CreatureAnim)>,
}

fn solids(state: &mut crate::world::SimState, hazards: &Hazards, bits: u32) {
    for (i, wall) in hazards.maze.walls.iter().enumerate() {
        let brush = &wall.clip.brush;
        let shut = bits & 1 << i != 0;
        solid_at(
            state,
            brush.cmodel,
            if shut { brush.origin } else { sunk(brush) },
        );
    }
    for (i, geyser) in hazards.geysers.iter().enumerate() {
        let open = bits & 1 << (COVERS + i) != 0;
        for clip in geyser.cover.iter().filter(|p| p.cmodel != 0) {
            solid_at(
                state,
                clip.cmodel,
                if open { sunk(clip) } else { clip.origin },
            );
        }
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
    if let Some(hazards) = &map.hazards {
        solids(state, hazards, bits);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(hazards) = &map.hazards else { return };
    z.host.hazards = HazardsHost {
        thrusts: vec![None; hazards.spears.len()],
        out: vec![0.0; hazards.spears.len()],
        spouts: vec![Spout::default(); hazards.geysers.len()],
        floors: vec![0.0; hazards.maze.cells.len()],
        gates: vec![0.0; hazards.maze.walls.len()],
        ..HazardsHost::default()
    };
    z.view.hazards = 0;
    for piece in hazards
        .spears
        .iter()
        .flat_map(|s| &s.blades)
        .chain(hazards.geysers.iter().flat_map(|g| &g.cover))
        .chain(hazards.maze.cells.iter().map(|c| &c.floor))
        .chain(hazards.maze.walls.iter().flat_map(|w| &w.gate))
    {
        place(world, piece, piece.origin, piece.angles);
    }
    solids(world, hazards, 0);
}

/// Moves `now` to `wanted`, the whole way in `lasts`.
pub(super) fn step_to(now: &mut f32, wanted: f32, lasts: i32) -> bool {
    let most = crate::MATCH_TICK_MS as f32 / lasts as f32;
    let before = *now;
    *now += (wanted - *now).clamp(-most, most);
    *now != before
}

fn slow_down(
    world: &mut FrameWorld,
    host: &mut HazardsHost,
    until: i32,
    pick: impl Fn([f32; 3]) -> bool,
) {
    for body in &mut world.creatures.list {
        if !body.alive() || body.view.kind != CreatureKind::Zombie || !pick(body.view.origin) {
            continue;
        }
        if let Some(known) = host.slowed.iter_mut().find(|s| s.0 == body.view.id) {
            known.1 = known.1.max(until);
        } else if matches!(body.gait, CreatureAnim::Run | CreatureAnim::Sprint) {
            host.slowed.push((body.view.id, until, body.gait));
            body.gait = CreatureAnim::Walk;
            set_gait(body);
        }
    }
}

fn speed_up(world: &mut FrameWorld, host: &mut HazardsHost, now: i32) {
    host.slowed.retain(|(id, until, gait)| {
        let Some(body) = world.creatures.list.iter_mut().find(|b| b.view.id == *id) else {
            return false;
        };
        if now < *until {
            return true;
        }
        if body.alive() {
            body.gait = *gait;
            set_gait(body);
        }
        false
    });
}

fn spears(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut HazardsHost,
    hazards: &Hazards,
    now: i32,
) {
    let players = world.players_on_foot();
    for (i, strip) in hazards.spears.iter().enumerate() {
        let Some(at) = strip.over.brush_middle() else {
            continue;
        };
        if host.thrusts[i].is_none() && players.iter().any(|(_, at)| strip.over.holds(*at)) {
            host.thrusts[i] = Some((now, 0));
        }
        let mut out = false;
        if let Some((since, struck)) = host.thrusts[i] {
            let turn = (now - since) / THRUST_MS;
            let into = (now - since) % THRUST_MS - THRUST_WAITS_MS;
            out = turn < THRUSTS && (0..OUT_MS).contains(&into);
            if turn >= THRUSTS {
                // The last ones are still on their way back.
                host.thrusts[i] = None;
            } else if out && struck <= turn {
                host.thrusts[i] = Some((since, turn + 1));
                play(world, tick, "evt_spiketrap_warn", 2046, at);
                play(world, tick, "evt_spiketrap", 2046, at);
                for blade in &strip.blades {
                    let way = math_iw4::angles_to_axis(blade.angles)[1];
                    let tip = std::array::from_fn(|k| blade.origin[k] + way[k] * OUT_FAR);
                    effect(world, tick, "maps/zombie_temple/fx_ztem_dust_punji", tip);
                }
                for (id, feet) in &players {
                    if !strip.over.holds(*feet) {
                        if turn == 0 && flat(*feet, at) < 120.0 {
                            say(world, tick, *id, "spikes_close", 10);
                        }
                        continue;
                    }
                    if host.struck.iter().any(|s| s.0 == *id) {
                        continue;
                    }
                    host.struck.push((*id, now));
                    z.host.harm.push((*id, STAB, at));
                    if let Some(ps) = world.player_mut(*id) {
                        ps.velocity = [0.0; 3];
                    }
                    say(world, tick, *id, "spikes_damage", 100);
                }
                slow_down(world, host, now + HELD_MS, |spot| strip.over.holds(spot));
            }
        }
        let was = host.out[i];
        if step_to(&mut host.out[i], f32::from(out), OUT_IN_MS) {
            if was == 1.0 {
                play(world, tick, "evt_spiketrap_retract", 2046, at);
            }
            for blade in &strip.blades {
                let way = math_iw4::angles_to_axis(blade.angles)[1];
                let far = OUT_FAR * host.out[i];
                let to = std::array::from_fn(|k| blade.origin[k] + way[k] * far);
                place(world, blade, to, blade.angles);
            }
        }
    }
    host.struck.retain(|s| now - s.1 < SPARED_MS);
}

fn geysers(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut HazardsHost,
    hazards: &Hazards,
    now: i32,
) {
    let players = world.players_on_foot();
    for (i, geyser) in hazards.geysers.iter().enumerate() {
        let inside: Vec<ClientId> = players
            .iter()
            .filter(|(_, at)| geyser.over.holds(*at))
            .map(|(id, _)| *id)
            .collect();
        // On its floor, or caught on a ledge on the way down.
        let stands = inside.iter().any(|id| {
            world
                .player(*id)
                .is_some_and(|ps| ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE)
        });
        host.spouts[i] = match host.spouts[i] {
            Spout::Covered => {
                let start = z.map.starts.first().map(|s| s.0).unwrap_or_default();
                let open = z.map.reachable(start, &z.view.open, z.view.power);
                let foot = plus(geyser.foot, [0.0, 0.0, 10.0]);
                if !z.map.zone_at(foot).is_some_and(|zone| open[zone]) {
                    continue;
                }
                z.view.hazards |= 1 << (COVERS + i);
                for piece in &geyser.cover {
                    place(world, piece, sunk(piece), piece.angles);
                }
                solids(world, hazards, z.view.hazards);
                let gush = ["evt_water_spout02", "evt_water_spout01"][i.min(1)];
                play(world, tick, gush, 2046, geyser.top);
                diag::info!(Sim, "zombies: geyser {i} is open");
                Spout::Still
            }
            Spout::Still if stands => {
                play(world, tick, "evt_geyser_buildup", 2046, geyser.foot);
                let bubbles = "env/water/fx_water_temple_geyser_ready";
                effect(world, tick, bubbles, geyser.foot);
                Spout::Builds(now)
            }
            Spout::Builds(_) if inside.is_empty() => Spout::Still,
            Spout::Builds(since) if now - since > BUILDS_MS => {
                diag::info!(Sim, "zombies: geyser {i} goes up");
                play(world, tick, "evt_geyser_blast", 2046, geyser.foot);
                let jet = "maps/zombie_temple/fx_ztem_geyser_os";
                effect(world, tick, jet, geyser.foot);
                if let Some(id) = inside.first() {
                    say(world, tick, *id, "geyser", 100);
                }
                Spout::Up(now)
            }
            Spout::Up(since) if now - since >= SPOUTS_MS + SPOUT_RESTS_MS => Spout::Still,
            same => same,
        };
        let Spout::Up(since) = host.spouts[i] else {
            continue;
        };
        if now - since >= SPOUTS_MS {
            continue;
        }
        for (id, at) in &players {
            if !geyser.over.holds(*at) || host.flung.iter().any(|f| f.0 == *id) {
                continue;
            }
            // Less the higher up they get into it, but always out of it.
            let up = geyser.top[2] - at[2];
            let deep = up / (geyser.top[2] - geyser.foot[2]).max(1.0);
            let clears = (2.0 * GRAVITY * (up + CLEARS_BY).max(0.0)).sqrt() / geyser.push[2];
            let share = deep.max(clears).clamp(0.4, 1.0);
            let Some(ps) = world.player_mut(*id) else {
                continue;
            };
            ps.origin[2] += 4.0;
            ps.velocity = [geyser.push[0], geyser.push[1], geyser.push[2] * share];
            ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
            let leaves = now + (geyser.lasts * share * 1_000.0) as i32;
            host.flung
                .push((*id, leaves, ASIDE * geyser.push[1].signum()));
            play(world, tick, "zmb_player_flinger_airrush", 2046, *at);
        }
    }
    host.flung.retain_mut(|(id, leaves, aside)| {
        let Some(ps) = world.player_mut(*id) else {
            return false;
        };
        if now >= *leaves && *aside != 0.0 {
            ps.velocity[1] += *aside;
            *aside = 0.0;
        }
        let flies = ps.ground_entity_num == playerstate_iw4::ENTITYNUM_NONE;
        now < *leaves + 300 || (flies && now < *leaves + 6_000)
    });
}

/// A way through from `cell`, not the one just gone.
fn pick_way(world: &mut FrameWorld, host: &HazardsHost, cell: usize) -> Vec<usize> {
    let ends = |path: &[usize]| (path.first().copied(), path.last().copied());
    let mut fit = Vec::new();
    for (path, back) in WAYS {
        let rare = back && (host.paths < 3 || world.combat_rng_mut().next_index(100) > 40);
        if path[0] == cell && !rare && ends(path) != ends(&host.path) {
            fit.push(path);
        }
    }
    if fit.is_empty() {
        return Vec::new();
    }
    fit[world.combat_rng_mut().next_index(fit.len())].to_vec()
}

/// The gates that are down while someone is on each of `on` along `path`.
fn shut_gates(maze: &Maze, path: &[usize], on: &[usize]) -> u32 {
    let mut shut = 0;
    let mut kept = 0;
    let shared = |a: usize, b: usize| {
        maze.walls
            .iter()
            .position(|w| w.cells.contains(&a) && w.cells.contains(&b))
    };
    for &i in on {
        for step in i.saturating_sub(1)..=(i + 1).min(path.len() - 1) {
            let cell = path[step];
            let at_end = step == 0 || step + 1 == path.len();
            for (w, wall) in maze.walls.iter().enumerate() {
                if wall.cells.contains(&cell) {
                    if at_end && wall.cells.len() == 1 {
                        kept |= 1 << w;
                    } else {
                        shut |= 1 << w;
                    }
                }
            }
        }
    }
    for pair in path.windows(2) {
        if let Some(w) = shared(pair[0], pair[1]) {
            kept |= 1 << w;
        }
    }
    shut & !kept
}

fn maze(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut HazardsHost,
    hazards: &Hazards,
    now: i32,
) {
    let maze = &hazards.maze;
    if maze.cells.is_empty() {
        return;
    }
    let players = world.players_on_foot();
    let up: Vec<bool> = host.floors.iter().map(|f| *f > 0.0).collect();
    let treads = |cell: usize| {
        players
            .iter()
            .any(|(_, at)| maze.cells[cell].over.holds(*at))
    };
    let mut on: Vec<usize> = Vec::new();
    match host.way {
        Way::Waits => {
            let entered = (0..maze.cells.len()).find(|c| maze.cells[*c].starts && treads(*c));
            if let Some(cell) = entered {
                let path = pick_way(world, host, cell);
                if !path.is_empty() {
                    diag::info!(Sim, "zombies: the maze opens a way: {path:?}");
                    host.path = path;
                    host.paths += 1;
                    host.shakes = false;
                    host.way = Way::Open(now);
                    on.push(0);
                }
            }
        }
        Way::Open(since) => {
            on = (0..host.path.len())
                .filter(|i| up[host.path[*i]] && treads(host.path[*i]))
                .collect();
            if on.is_empty() || now - since >= PATH_MS {
                on.clear();
                host.way = Way::Rests(now);
            } else if !host.shakes && now - since >= PATH_MS - SHAKES_MS {
                host.shakes = true;
                let at = maze.cells[host.path[on[0]]].floor.origin;
                play(world, tick, "evt_maze_floor_collapse", 2046, at);
            }
        }
        Way::Rests(since) => {
            if now - since >= MAZE_RESTS_MS {
                host.way = Way::Waits;
            }
        }
    }
    let waits = host.way == Way::Waits;
    let mut wanted = vec![false; maze.cells.len()];
    for (cell, up) in maze.cells.iter().zip(&mut wanted) {
        *up = waits && cell.starts;
    }
    for i in &on {
        for step in i.saturating_sub(1)..=(i + 1).min(host.path.len() - 1) {
            wanted[host.path[step]] = true;
        }
    }
    for (i, cell) in maze.cells.iter().enumerate() {
        let floor = &cell.floor;
        let was = host.floors[i];
        let lasts = if wanted[i] { 250 } else { 500 };
        let moved = step_to(&mut host.floors[i], f32::from(wanted[i]), lasts);
        if moved && matches!(was, 0.0 | 1.0) {
            play(world, tick, "evt_maze_floor_up", 2046, floor.origin);
        }
        let shakes = host.shakes && wanted[i];
        if moved || shakes {
            let mut to = plus(floor.origin, [0.0, 0.0, FLOOR_RISES * host.floors[i]]);
            if shakes {
                to[0] += (now as f32 * 0.09).sin() * 0.7;
                to[1] += (now as f32 * 0.07).cos() * 0.7;
            }
            place(world, floor, to, floor.angles);
        }
    }
    let shut = if on.is_empty() {
        0
    } else {
        shut_gates(maze, &host.path, &on)
    };
    let mut bits = z.view.hazards;
    for (i, wall) in maze.walls.iter().enumerate() {
        let bit = 1 << i;
        let down = shut & bit != 0;
        // Never onto someone.
        let blocked = bits & bit == 0 && players.iter().any(|(_, at)| wall.clip.holds(*at));
        let down = down && !blocked;
        let changed = down != (bits & bit != 0);
        bits = if down { bits | bit } else { bits & !bit };
        let middle = wall.clip.brush.origin;
        if changed {
            let sound = if down {
                "evt_maze_wall_down"
            } else {
                "evt_maze_wall_up"
            };
            play(world, tick, sound, 2046, middle);
        }
        let lasts = if down { 250 } else { 1_000 };
        let was = host.gates[i];
        if step_to(&mut host.gates[i], f32::from(down), lasts)
            && let Some(gate) = &wall.gate
        {
            let to = plus(gate.origin, [0.0, 0.0, GATE_FALLS * host.gates[i]]);
            place(world, gate, to, gate.angles);
            if host.gates[i] == 1.0 && was < 1.0 {
                let dust = "maps/zombie_temple/fx_ztem_dust_impact_maze";
                effect(world, tick, dust, plus(to, [0.0, 0.0, -60.0]));
            }
        }
    }
    if bits != z.view.hazards {
        z.view.hazards = bits;
        solids(world, hazards, bits);
        // The dead look for another way round.
        if z.host.nav_ready {
            publish_paths(world, z);
        }
    }
    let mud = |at: [f32; 3]| {
        let mut under = maze.cells.iter().zip(&host.floors);
        let mut wet = false;
        let dry = under.any(|(cell, up)| {
            let here = cell.over.holds(at);
            wet |= here && *up == 0.0;
            here && *up > 0.0
        });
        wet && !dry
    };
    let wades: Vec<ClientId> = players
        .iter()
        .filter(|(_, at)| mud(*at))
        .map(|(id, _)| *id)
        .collect();
    let wet: Vec<usize> = (0..maze.cells.len())
        .filter(|c| host.floors[*c] == 0.0)
        .collect();
    slow_down(world, host, now + 200, |at| {
        wet.iter().any(|c| maze.cells[*c].over.holds(at))
    });
    for (id, _) in &players {
        let own = if z.has(*id, ZombiePerk::StaminUp) {
            1.07
        } else {
            1.0
        };
        let held = host
            .struck
            .iter()
            .any(|s| s.0 == *id && now - s.1 < HELD_MS);
        let pace = match (held, wades.contains(id)) {
            (true, _) => HELD_PACE,
            (_, true) => MUD_PACE,
            _ => 1.0,
        };
        if let Some(ps) = world.player_mut(*id) {
            ps.move_speed_scale_multiplier = own * pace;
        }
    }
}

/// Whether the straight way from `a` to `b` goes into `box_` from outside it.
pub(super) fn enters((lo, hi): ([f32; 3], [f32; 3]), a: [f32; 3], b: [f32; 3]) -> bool {
    if (0..2).all(|i| (lo[i]..=hi[i]).contains(&a[i])) {
        return false;
    }
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for i in 0..2 {
        let way = b[i] - a[i];
        if way.abs() < 0.001 {
            if !(lo[i]..=hi[i]).contains(&a[i]) {
                return false;
            }
            continue;
        }
        let (t0, t1) = ((lo[i] - a[i]) / way, (hi[i] - a[i]) / way);
        from = from.max(t0.min(t1));
        to = to.min(t0.max(t1));
    }
    from <= to && a[2].max(b[2]) + 60.0 > lo[2] && a[2].min(b[2]) < hi[2]
}

/// Whether a gate that is down stands between `a` and `b`.
pub(super) fn shut_between(z: &Zombies, a: [f32; 3], b: [f32; 3]) -> bool {
    let bits = z.view.hazards & ((1 << COVERS) - 1);
    if bits == 0 {
        return false;
    }
    z.map.hazards.as_ref().is_some_and(|hazards| {
        let walls = hazards.maze.walls.iter().enumerate();
        walls
            .filter(|(i, _)| bits & 1 << i != 0)
            .any(|(_, wall)| wall.clip.bounds.is_some_and(|bounds| enters(bounds, a, b)))
    })
}

pub(super) fn lands_softly(z: &Zombies, id: ClientId) -> bool {
    z.host.hazards.flung.iter().any(|f| f.0 == id)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(hazards) = &map.hazards else { return };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    let mut host = std::mem::take(&mut z.host.hazards);
    spears(world, tick, z, &mut host, hazards, now);
    geysers(world, tick, z, &mut host, hazards, now);
    maze(world, tick, z, &mut host, hazards, now);
    speed_up(world, &mut host, now);
    z.host.hazards = host;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zombies_map::{Maze, MazeWall};

    #[test]
    fn the_way_stays_open_and_its_sides_shut() {
        // Three squares in a row, each with one gate to the outside.
        let wall = |cells: &[usize]| MazeWall {
            cells: cells.to_vec(),
            ..MazeWall::default()
        };
        let maze = Maze {
            cells: Vec::new(),
            walls: vec![
                wall(&[0, 1]),
                wall(&[1, 2]),
                wall(&[0]),
                wall(&[1]),
                wall(&[2]),
                wall(&[1, 3]),
            ],
        };
        let shut = shut_gates(&maze, &[0, 1, 2], &[1]);
        assert_eq!(shut, 1 << 3 | 1 << 5);
    }

    #[test]
    fn a_gate_is_only_in_the_way_of_what_goes_through_it() {
        let gate = ([0.0, -40.0, 0.0], [8.0, 40.0, 100.0]);
        assert!(enters(gate, [-50.0, 0.0, 0.0], [50.0, 0.0, 0.0]));
        assert!(!enters(gate, [-50.0, 0.0, 0.0], [-10.0, 0.0, 0.0]));
        assert!(!enters(gate, [-50.0, 60.0, 0.0], [50.0, 60.0, 0.0]));
        assert!(!enters(gate, [4.0, 0.0, 0.0], [50.0, 0.0, 0.0]));
        assert!(!enters(gate, [-50.0, 0.0, 200.0], [50.0, 0.0, 200.0]));
    }

    #[test]
    fn every_way_goes_from_square_to_neighbour() {
        for (path, _) in WAYS {
            for leg in path.windows(2) {
                let (a, b) = (leg[0], leg[1]);
                let near = (a / 3).abs_diff(b / 3) + (a % 3).abs_diff(b % 3);
                assert_eq!(near, 1, "{path:?}");
            }
        }
    }
}

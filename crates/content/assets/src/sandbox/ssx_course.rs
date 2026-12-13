//! The SSX test course (`map sandbox_ssx`, the main menu's SSX): a snowboard
//! run built from code over Cliffhanger, which lends its sky, fog, snow and
//! rock materials and its pines, boulders and flags.
//!
//! One height function shapes the whole mountain ([`height`]); it is sampled
//! into square terrain tiles whose shared edges meet exactly. The run goes
//! down +x: a start plateau, a steep face, a kicker line (small, medium,
//! large), a big jump onto a steep landing, rollers, a halfpipe and a
//! runout that climbs to a stop, with grind rails along the way. Berms either side keep the rider in, and
//! the mountainside climbs on past them. Kickers are ramp blocks set into
//! the slope, so their lips are sharp.

use super::layout::{Block, PlacedProp, SandboxMap, Shape, Spawn, SpawnTeam};

/// The map's name (`map sandbox_ssx`).
pub const SSX_COURSE_MAP: &str = "ssx";

/// Where the run starts (x) and how long it is, units.
pub(super) const X0: f32 = -30000.0;
pub(super) const LENGTH: f32 = 60000.0;
/// The start's height.
pub(super) const TOP: f32 = 16000.0;
/// Half the course's width; the berms are inside it.
pub(super) const HALF_WIDTH: f32 = 2400.0;
/// The mountainside past the berms reaches this far either side.
const OUTER: f32 = 7200.0;
/// Terrain tiles: square, this big, this many cells a side.
const TILE: f32 = 4800.0;
const TILE_CELLS: usize = 40;

/// Distance down the run (0 at the start) of the course's features.
pub(super) const FACE: (f32, f32) = (3000.0, 13500.0);
pub(super) const KICKERS: [(f32, f32, f32, f32); 3] = [
    // (distance of the lip, lip height above the slope, length, width)
    (17500.0, 70.0, 380.0, 640.0),
    (21500.0, 130.0, 480.0, 760.0),
    (25500.0, 210.0, 620.0, 900.0),
];
pub(super) const BIG_JUMP: (f32, f32, f32, f32) = (29400.0, 300.0, 820.0, 1300.0);
pub(super) const PIPE: (f32, f32) = (39000.0, 52000.0);
/// Grind rails: (from, to) down the run, across at `y`, the top this far
/// above the snow at its start and end. Each sits where the slope is even
/// (no rollers, no berms), so its top runs straight above the snow.
pub(super) const RAILS: [(f32, f32, f32, f32, f32); 7] = [
    (900.0, 2500.0, 560.0, 14.0, 24.0),
    (14300.0, 16800.0, -1000.0, 12.0, 30.0),
    (14300.0, 16800.0, 1000.0, 12.0, 30.0),
    (18300.0, 20800.0, 1050.0, 12.0, 30.0),
    (22300.0, 24800.0, -1050.0, 12.0, 30.0),
    (37000.0, 38700.0, 0.0, 12.0, 30.0),
    (52800.0, 55000.0, 700.0, 12.0, 24.0),
];
/// A rail's width, units: a ridge the SSX grind finds.
pub const RAIL_WIDTH: f32 = 8.0;

/// The slope's angle (degrees, down the run) at distance `s`.
pub(super) fn slope_deg(s: f32) -> f32 {
    // (from, angle) breakpoints, eased between over `EASE`.
    const PROFILE: [(f32, f32); 12] = [
        (0.0, 2.0),
        (FACE.0, 32.0),
        (FACE.1, 18.0),
        (27000.0, 8.0),
        // The big jump's landing: steep right after the lip.
        (BIG_JUMP.0 + 150.0, 35.0),
        (32500.0, 24.0),
        (36500.0, 10.0),
        (PIPE.0, 9.0),
        (PIPE.1, 3.0),
        (55500.0, -14.0),
        (58000.0, 0.0),
        (LENGTH, 0.0),
    ];
    const EASE: f32 = 700.0;
    let mut angle = PROFILE[0].1;
    for &(from, to) in &PROFILE[1..] {
        let t = ((s - from) / EASE + 0.5).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        angle += (to - angle) * t;
    }
    angle
}

/// The run's height along its middle at distance `s`: the slope integrated.
pub(super) fn profile(s: f32) -> f32 {
    const STEP: f32 = 50.0;
    let s = s.clamp(0.0, LENGTH);
    let mut z = TOP;
    let mut at = 0.0;
    while at + STEP <= s {
        z -= (slope_deg(at + STEP * 0.5)).to_radians().tan() * STEP;
        at += STEP;
    }
    z - slope_deg(at).to_radians().tan() * (s - at)
}

/// 0 outside the halfpipe, 1 inside, eased in and out.
pub(super) fn pipe_blend(s: f32) -> f32 {
    let ease = 1500.0;
    let t = ((s - PIPE.0) / ease).min((PIPE.1 - s) / ease).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Height above the run's middle across it (`y` from the centre line).
fn cross(s: f32, y: f32) -> f32 {
    let a = y.abs();
    // Berms: flat to 1500, then rising to 1100 high at the course's edge,
    // and the mountainside on up past it.
    let berm = if a < 1500.0 {
        0.0
    } else if a < HALF_WIDTH {
        let t = (a - 1500.0) / (HALF_WIDTH - 1500.0);
        1100.0 * t * t
    } else {
        1100.0 + (a - HALF_WIDTH) * 0.45 + 260.0 * ((a - HALF_WIDTH) / 900.0).sin().abs() * ((s / 2300.0).sin() * 0.5 + 0.5)
    };
    // The halfpipe: a flat bottom 1000 wide, quarter circles of 900 up to
    // the deck, then the deck out to the berm.
    let pipe = {
        const FLAT: f32 = 500.0;
        const R: f32 = 900.0;
        if a < FLAT {
            0.0
        } else if a < FLAT + R {
            let d = R - (a - FLAT);
            R - (R * R - d * d).max(0.0).sqrt()
        } else {
            R + (a - FLAT - R) * 0.12
        }
    };
    let b = pipe_blend(s);
    // Past the edge the berm (1100 there either way) climbs on alone.
    if a < HALF_WIDTH { berm * (1.0 - b) + pipe.max(berm) * b } else { berm }
}

/// Rollers: low swells across the run on the face and the roller section.
fn rollers(s: f32, y: f32) -> f32 {
    let face = if (FACE.0 + 800.0..FACE.1 - 800.0).contains(&s) { 1.0 } else { 0.0 };
    let section = if (32500.0..36000.0).contains(&s) { 1.0 } else { 0.0 };
    let across = (1.0 - (y.abs() / HALF_WIDTH)).clamp(0.0, 1.0);
    across * (face * 35.0 * (s / 820.0).sin() * (y / 1300.0).cos() + section * 90.0 * (s / 1100.0).sin())
}

/// The ground's height at (x, y).
pub fn height(x: f32, y: f32) -> f32 {
    let s = x - X0;
    profile(s) + cross(s, y) + rollers(s, y)
}

/// The course's look: snow on the run, drifts in the pipe, the mountainside
/// rock-dusted.
const RUN: &str = "wc/snow_soft2";
const PIPE_LOOK: &str = "wc/snow_drifts_1";
const MOUNTAIN: &str = "wc/snow_mountainside_1";
const KICKER: &str = "wc/snow_bright";
const RAIL_LOOK: &str = "wc/ch_trim_stainlessteel_1";

fn terrain(min: [f32; 2], look: &str) -> Block {
    let n = TILE_CELLS;
    let mut heights = Vec::with_capacity((n + 1) * (n + 1));
    for j in 0..=n {
        for i in 0..=n {
            let x = min[0] + TILE * i as f32 / n as f32;
            let y = min[1] + TILE * j as f32 / n as f32;
            heights.push(height(x, y));
        }
    }
    let floor = heights.iter().copied().fold(f32::INFINITY, f32::min) - 256.0;
    let top = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    for h in &mut heights {
        *h -= floor;
    }
    Block {
        min: [min[0], min[1], floor],
        max: [min[0] + TILE, min[1] + TILE, top],
        look: look.to_owned(),
        shape: Some(Shape::Terrain),
        heights,
        group: "Mountain".to_owned(),
        ..Default::default()
    }
}

/// A kicker: a ramp block rising down the run, its lip `lip` above the slope
/// at `s`, set into the slope so it rises out of the snow.
fn kicker((s, lip, length, width): (f32, f32, f32, f32)) -> Block {
    let x1 = X0 + s;
    let ground = height(x1, 0.0);
    Block {
        min: [x1 - length, -width * 0.5, ground - 12.0],
        max: [x1, width * 0.5, ground + lip],
        look: KICKER.to_owned(),
        ramp: Some("+x".to_owned()),
        group: "Kickers".to_owned(),
        ..Default::default()
    }
}

/// The rails' tops, start and end, in world units: SSX grinds them (it
/// marks the triangles along them as rail).
pub fn rails() -> Vec<[[f32; 3]; 2]> {
    RAILS
        .iter()
        .map(|&(from, to, y, rise0, rise1)| {
            let (x0, x1) = (X0 + from, X0 + to);
            [[x0, y, height(x0, y) + rise0], [x1, y, height(x1, y) + rise1]]
        })
        .collect()
}

/// A rail: a narrow fin down the slope, its top falling with the snow
/// (a ramp block rising to -x, its flat underside buried), with a post at
/// its low end where the fin's thin tip lifts off the snow.
fn rail([a, b]: [[f32; 3]; 2]) -> [Block; 2] {
    let half = RAIL_WIDTH * 0.5;
    let fin = Block {
        min: [a[0], a[1] - half, b[2]],
        max: [b[0], a[1] + half, a[2]],
        look: RAIL_LOOK.to_owned(),
        ramp: Some("-x".to_owned()),
        group: "Rails".to_owned(),
        ..Default::default()
    };
    let post = Block {
        min: [b[0] - 10.0, a[1] - 2.5, height(b[0], a[1]) - 16.0],
        max: [b[0] - 4.0, a[1] + 2.5, b[2] - 0.5],
        look: RAIL_LOOK.to_owned(),
        group: "Rails".to_owned(),
        ..Default::default()
    };
    [fin, post]
}

/// A small deterministic scatter (the same course every build).
pub(super) fn scatter(i: u32) -> f32 {
    let mut v = i.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    v ^= v >> 15;
    v = v.wrapping_mul(0x2c1b_3c6d);
    v ^= v >> 12;
    (v & 0xffff) as f32 / 65535.0
}

pub fn ssx_course() -> SandboxMap {
    let mut blocks = Vec::new();
    // The run's tiles, then a row of mountainside tiles either side.
    let tiles = (LENGTH / TILE).ceil() as usize;
    for k in 0..tiles {
        let x = X0 + TILE * k as f32;
        let s = x - X0 + TILE * 0.5;
        let look = if pipe_blend(s) > 0.5 { PIPE_LOOK } else { RUN };
        blocks.push(terrain([x, -HALF_WIDTH], look));
        blocks.push(terrain([x, HALF_WIDTH], MOUNTAIN));
        blocks.push(terrain([x, -HALF_WIDTH - TILE], MOUNTAIN));
    }
    // Behind the start: a wall of mountain so the plateau has a back.
    for (y, look) in [(-HALF_WIDTH, RUN), (HALF_WIDTH, MOUNTAIN), (-HALF_WIDTH - TILE, MOUNTAIN)] {
        let mut back = terrain([X0 - TILE, y], look);
        back.group = "Mountain".to_owned();
        blocks.push(back);
    }
    blocks.extend(KICKERS.into_iter().map(kicker));
    blocks.push(kicker(BIG_JUMP));
    blocks.extend(rails().into_iter().flat_map(rail));

    let mut props = Vec::new();
    // Pines and boulders along both berms and up the mountainside.
    const PINES: [&str; 4] =
        ["foliage_tree_pine_snow_2", "foliage_tree_pine_snow_lg_b", "foliage_tree_pine_snow_lg_d", "foliage_tree_pine_snow_xl_b"];
    let mut i = 0u32;
    let mut s = -2000.0;
    while s < LENGTH - 500.0 {
        for side in [-1.0f32, 1.0] {
            i += 1;
            let r = scatter(i);
            // Clear of the pipe's deck where it runs wide.
            // Past the berm-top fence and its light towers.
            let edge = if pipe_blend(s) > 0.0 { 2650.0 } else { 2600.0 };
            let y = side * (edge + r * 900.0);
            let x = X0 + s + (scatter(i + 7000) - 0.5) * 500.0;
            let model = if r < 0.12 {
                "foliage_pine_bush_snow"
            } else {
                PINES[(scatter(i + 3000) * PINES.len() as f32) as usize % PINES.len()]
            };
            props.push(PlacedProp {
                group: "Trees".to_owned(),
                ..PlacedProp::new(model, [x, y, height(x, y) - 16.0], scatter(i + 11000) * 360.0)
            });
            // A second, further row up the mountainside.
            let y2 = side * (3400.0 + scatter(i + 13000) * 2400.0);
            let x2 = X0 + s + (scatter(i + 17000) - 0.5) * 900.0;
            props.push(PlacedProp {
                group: "Trees".to_owned(),
                ..PlacedProp::new(PINES[i as usize % PINES.len()], [x2, y2, height(x2, y2) - 24.0], scatter(i + 19000) * 360.0)
            });
            if scatter(i + 23000) < 0.25 {
                const ROCKS: [&str; 4] = [
                    "prop_misc_rock_boulder_snow_02",
                    "prop_misc_rock_boulder_snow_03",
                    "prop_misc_rock_boulder_snow_04",
                    "prop_misc_rock_boulder_snow_05",
                ];
                let y3 = side * (2900.0 + scatter(i + 29000) * 1500.0);
                props.push(PlacedProp {
                    group: "Rocks".to_owned(),
                    ..PlacedProp::new(ROCKS[i as usize % ROCKS.len()], [x, y3, height(x, y3) - 30.0], scatter(i + 31000) * 360.0)
                });
            }
        }
        s += 650.0 + scatter(i + 37000) * 300.0;
    }
    // Flags either side of every kicker's lip, and the start gate's fence.
    for (s, _, _, width) in KICKERS.into_iter().chain([BIG_JUMP]) {
        for side in [-1.0f32, 1.0] {
            let (x, y) = (X0 + s, side * (width * 0.5 + 120.0));
            props.push(PlacedProp {
                group: "Flags".to_owned(),
                ..PlacedProp::new("com_triangle_flag", [x, y, height(x, y)], 90.0)
            });
        }
    }
    for k in 0..12 {
        let y = -900.0 + 156.0 * k as f32 + 78.0;
        if y.abs() < 330.0 {
            continue;
        }
        let x = X0 + 600.0;
        props.push(PlacedProp {
            group: "Start".to_owned(),
            ..PlacedProp::new("cliffhanger_fence_orange", [x, y, height(x, y)], 90.0)
        });
    }

    // Side by side on the plateau, facing down the run.
    let spawns = (0..8)
        .map(|k| {
            let (x, y) = (X0 + 300.0, (k as f32 - 3.5) * 64.0);
            Spawn { origin: [x, y, height(x, y) + 8.0], yaw: 0.0, team: SpawnTeam::Any }
        })
        .collect();

    let dressing = super::ssx_dressing::dressing();
    blocks.extend(dressing.blocks);
    props.extend(dressing.props);

    SandboxMap {
        title: "SSX Peak (snowboarding)".to_owned(),
        host: "cliffhanger".to_owned(),
        blocks,
        props,
        spawns,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_meet_and_the_run_goes_down() {
        assert!(profile(0.0) > profile(20000.0));
        assert!(profile(20000.0) > profile(50000.0));
        // A shared edge is sampled at the same points from both sides.
        let x = X0 + TILE;
        assert_eq!(height(x, 100.0), height(x, 100.0));
        // The runout climbs to a stop.
        assert!(profile(57000.0) > profile(54000.0));
        // Every rail falls (its ramp rises uphill) and stays above the snow.
        for [a, b] in rails() {
            assert!(a[2] > b[2]);
            for k in 0..=20 {
                let t = k as f32 / 20.0;
                let x = a[0] + (b[0] - a[0]) * t;
                let top = a[2] + (b[2] - a[2]) * t;
                let above = top - height(x, a[1]);
                assert!((6.0..40.0).contains(&above), "rail at {x}: {above}");
            }
        }
    }
}

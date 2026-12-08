//! "Rooftops": a longer run across a block of buildings, with choices.
//!
//! Runs toward −Z. Every roof is a building rising from the street 30 m
//! below (falling off is fatal and respawns you at the last checkpoint).
//!
//! ```text
//!  R1 Start (y 0)      AC units + rail, skylight, pipe   gap 4 m, drop 1.5 m
//!  R2 Billboards (-1.5) low wall | rail, then the billboard: wallrun over an 8 m gap
//!                       (or balance across the girder on the left)
//!  R3 Tanks (-1.5)     water tank, then climb the 3.3 m wall (or crate + grab on the left)
//!  R4 Upper (1.8)      AC slalom, then a 12 m girder over the drop
//!  R5 Ledge (1.8)      6 m drop: roll it
//!  R6 Plaza (-4.2)     slide the duct, hop the vents, climb to the finish roof
//!  R7 Finish (-0.9)    the orange marker
//! ```
//!
//! Routes are checked by `course_tests.rs`. [`city`] dresses the course with
//! streets and towers, all clear of the roofs and the gaps between them.

use glam::Vec3;

use crate::greybox::{Level, Look};
use crate::world::Aabb;

pub const STREET_Y: f32 = -30.0;
pub const R1_Y: f32 = 0.0;
pub const R2_Y: f32 = -1.5;
pub const R3_Y: f32 = -1.5;
pub const R4_Y: f32 = 1.8;
pub const R6_Y: f32 = -4.2;
pub const R7_Y: f32 = -0.9;

/// Key z positions (the run goes toward −Z).
pub mod z {
    pub const R1_END: f32 = -28.0;
    pub const RAIL: f32 = -6.0;
    pub const SKYLIGHT: f32 = -14.0;
    pub const PIPE: f32 = -22.0;
    pub const R2_START: f32 = -32.0;
    pub const LOW_WALL: f32 = -40.0;
    pub const R2_END: f32 = -58.0;
    pub const R3_START: f32 = -66.0;
    pub const CLIMB: f32 = -92.0;
    pub const SLALOM_A: f32 = -104.0;
    pub const SLALOM_B: f32 = -110.0;
    pub const R4_END: f32 = -118.0;
    pub const R5_START: f32 = -130.0;
    pub const R5_END: f32 = -142.0;
    pub const DUCT: f32 = -152.0;
    pub const VENT_A: f32 = -158.0;
    pub const VENT_B: f32 = -163.0;
    pub const FINISH_WALL: f32 = -172.0;
    pub const FINISH: f32 = -186.0;
}

/// x of the billboard face you wallrun along (right side).
pub const BILLBOARD_X: f32 = 8.0;

pub fn rooftops() -> Level {
    use Look::*;
    let mut l = Level { name: "Rooftops", ..Level::default() };
    let building = |l: &mut Level, x0: f32, x1: f32, z0: f32, z1: f32, top: f32| {
        l.add(Roof, [x0, STREET_Y, z1.min(z0)], [x1, top, z0.max(z1)]);
    };
    let parapets = |l: &mut Level, x0: f32, x1: f32, z0: f32, z1: f32, top: f32| {
        l.add(Wall, [x0, top, z1], [x0 + 0.3, top + 0.9, z0]);
        l.add(Wall, [x1 - 0.3, top, z1], [x1, top + 0.9, z0]);
    };

    // ---- R1: start ------------------------------------------------------
    building(&mut l, -8.0, 8.0, 6.0, z::R1_END, R1_Y);
    parapets(&mut l, -8.0, 8.0, 6.0, z::R1_END, R1_Y);
    // Back wall, with the way out to the district's bridge in the middle.
    l.add(Wall, [-8.0, R1_Y, 5.5], [-district::RAMP_HALF, R1_Y + 3.5, 6.0]);
    l.add(Wall, [district::RAMP_HALF, R1_Y, 5.5], [8.0, R1_Y + 3.5, 6.0]);
    // AC units with a rail between them: vault the rail.
    l.add(Prop, [-7.7, R1_Y, z::RAIL - 1.0], [-2.0, R1_Y + 1.7, z::RAIL + 1.0]);
    l.add(Prop, [2.0, R1_Y, z::RAIL - 1.0], [7.7, R1_Y + 1.7, z::RAIL + 1.0]);
    l.add(Runner, [-2.0, R1_Y, z::RAIL - 0.12], [2.0, R1_Y + 1.0, z::RAIL + 0.12]);
    // Skylight frame: mantle onto it and run across, or go round.
    l.add(Runner, [-3.5, R1_Y, z::SKYLIGHT - 3.0], [3.5, R1_Y + 1.1, z::SKYLIGHT]);
    l.add(Prop, [-3.3, R1_Y + 1.1, z::SKYLIGHT - 2.8], [3.3, R1_Y + 1.15, z::SKYLIGHT - 0.2]);
    // Pipe across the roof: slide under it (or coil-jump over).
    l.add(Runner, [-7.7, R1_Y + 1.3, z::PIPE - 0.35], [7.7, R1_Y + 1.6, z::PIPE]);
    l.add(Prop, [-7.7, R1_Y, z::PIPE - 0.35], [-7.2, R1_Y + 1.3, z::PIPE]);
    l.add(Prop, [7.2, R1_Y, z::PIPE - 0.35], [7.7, R1_Y + 1.3, z::PIPE]);
    l.paint(Runner, [-7.7, R1_Y - 0.02, z::R1_END], [7.7, R1_Y + 0.004, z::R1_END + 0.4]);

    // ---- R2: billboards -------------------------------------------------
    building(&mut l, -8.0, BILLBOARD_X, z::R2_START, z::R2_END, R2_Y);
    l.add(Wall, [-8.0, R2_Y, z::R2_END], [-7.7, R2_Y + 0.9, z::R2_START]);
    // Low wall on the left (vault), open on the right.
    l.add(Runner, [-7.7, R2_Y, z::LOW_WALL - 0.4], [0.0, R2_Y + 1.05, z::LOW_WALL]);
    // Billboard on the right, spanning the gap: wallrun across.
    l.add(Runner, [BILLBOARD_X, -12.0, -72.0], [BILLBOARD_X + 0.4, R2_Y + 4.5, -46.0]);
    l.add(Wall, [BILLBOARD_X + 0.4, -12.0, -71.0], [BILLBOARD_X + 0.6, R2_Y + 6.5, -47.0]);
    l.paint(Runner, [3.0, R2_Y - 0.02, -50.4], [BILLBOARD_X, R2_Y + 0.004, -50.0]);
    // Girder across the gap on the left: walk it.
    l.add(Runner, [-6.4, R2_Y - 0.4, z::R3_START - 0.5], [-5.6, R2_Y, z::R2_END + 0.5]);

    // ---- R3: tanks --------------------------------------------------------
    building(&mut l, -8.0, BILLBOARD_X, z::R3_START, z::CLIMB, R3_Y);
    l.add(Wall, [-8.0, R3_Y, z::CLIMB], [-7.7, R3_Y + 0.9, z::R3_START]);
    // Water tank (scenery you go round) on stilts-high base.
    l.add(Prop, [3.5, R3_Y, -82.0], [7.5, R3_Y + 3.2, -74.0]);
    // Crate against the climb wall on the left: mantle it, then grab the roof.
    l.add(Prop, [-7.7, R3_Y, z::CLIMB], [-4.5, R3_Y + 1.3, z::CLIMB + 3.0]);

    // ---- R4: upper roof (its front face is the climb wall) ---------------
    building(&mut l, -8.0, 8.0, z::CLIMB, z::R4_END, R4_Y);
    l.paint(Runner, [-2.0, R4_Y - 0.25, z::CLIMB - 0.01], [2.0, R4_Y + 0.004, z::CLIMB + 0.004]);
    parapets(&mut l, -8.0, 8.0, z::CLIMB, z::R4_END, R4_Y);
    // AC slalom: boxes alternate sides, a lane stays open down the middle.
    l.add(Prop, [-7.7, R4_Y, z::SLALOM_A - 0.8], [-1.1, R4_Y + 0.9, z::SLALOM_A]);
    l.add(Prop, [1.1, R4_Y, z::SLALOM_B - 0.8], [7.7, R4_Y + 0.9, z::SLALOM_B]);
    // Girder over the drop to R5.
    l.add(Runner, [-0.4, R4_Y - 0.5, z::R5_START], [0.4, R4_Y, z::R4_END]);

    // ---- R5: ledge, then the drop ------------------------------------
    building(&mut l, -8.0, 8.0, z::R5_START, z::R5_END, R4_Y);
    parapets(&mut l, -8.0, 8.0, z::R5_START, z::R5_END, R4_Y);
    l.paint(Runner, [-7.7, R4_Y - 0.02, z::R5_END], [7.7, R4_Y + 0.004, z::R5_END + 0.4]);

    // ---- R6: plaza roof ------------------------------------------------
    building(&mut l, -12.0, 12.0, z::R5_END, z::FINISH_WALL, R6_Y);
    // Duct: slide under (solid above it, so no going over).
    l.add(Runner, [-12.0, R6_Y + 1.3, z::DUCT - 0.5], [12.0, R6_Y + 1.6, z::DUCT]);
    l.add(Prop, [-12.0, R6_Y + 1.6, z::DUCT - 0.5], [12.0, R6_Y + 3.5, z::DUCT]);
    // Vents to hop over.
    l.add(Runner, [-4.0, R6_Y, z::VENT_A - 0.5], [4.0, R6_Y + 0.8, z::VENT_A]);
    l.add(Runner, [-4.0, R6_Y, z::VENT_B - 0.5], [4.0, R6_Y + 0.9, z::VENT_B]);
    // Side walls of the plaza.
    l.add(Wall, [-12.0, R6_Y, z::FINISH_WALL], [-11.7, R6_Y + 1.0, z::R5_END]);
    l.add(Wall, [11.7, R6_Y, z::FINISH_WALL], [12.0, R6_Y + 1.0, z::R5_END]);

    // ---- R7: finish roof (its front face is the 3.3 m climb) -------------
    building(&mut l, -12.0, 12.0, z::FINISH_WALL, -200.0, R7_Y);
    l.paint(Runner, [-3.0, R7_Y - 0.25, z::FINISH_WALL - 0.01], [3.0, R7_Y + 0.004, z::FINISH_WALL + 0.004]);
    l.add(Finish, [-0.5, R7_Y, z::FINISH - 0.5], [0.5, R7_Y + 3.0, z::FINISH + 0.5]);
    l.finish = Some(Aabb::new(
        Vec3::new(-6.0, R7_Y - 0.5, z::FINISH - 2.0),
        Vec3::new(6.0, R7_Y + 3.0, z::FINISH + 2.0),
    ));

    // ---- R7 dressing, behind the finish -----------------------------------
    water_tank(&mut l, [7.0, 11.0], [-198.0, -193.0], R7_Y);
    l.add(Trim, [-10.8, R7_Y, -197.8], [-10.4, R7_Y + 9.0, -197.4]);
    l.add(Runner, [-10.9, R7_Y + 9.0, -197.9], [-10.3, R7_Y + 9.3, -197.3]);

    city(&mut l);

    // ---- checkpoints -------------------------------------------------------
    l.checkpoint("R1 Start", [-8.0, -1.0, -4.0], [8.0, 3.0, 5.5], [0.0, R1_Y, 3.0]);
    l.checkpoint("R2 Billboards", [-8.0, R2_Y - 1.0, z::R2_END], [BILLBOARD_X, R2_Y + 3.0, z::R2_START], [0.0, R2_Y, -34.0]);
    l.checkpoint("R3 Tanks", [-8.0, R3_Y - 1.0, z::CLIMB], [BILLBOARD_X, R3_Y + 3.0, z::R3_START], [0.0, R3_Y, -70.0]);
    l.checkpoint("R4 Upper", [-8.0, R4_Y - 1.0, z::R4_END], [8.0, R4_Y + 3.0, z::CLIMB], [0.0, R4_Y, -95.0]);
    l.checkpoint("R6 Plaza", [-12.0, R6_Y - 1.0, z::FINISH_WALL], [12.0, R6_Y + 3.0, z::R5_END], [0.0, R6_Y, -146.0]);
    l.checkpoint("R7 Finish", [-12.0, R7_Y - 1.0, -200.0], [12.0, R7_Y + 4.0, z::FINISH_WALL], [0.0, R7_Y, -175.0]);
    l
}

/// A small xorshift, so the city is the same every time.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    fn chance(&mut self, p: f32) -> bool {
        self.next() < p
    }
}

#[derive(Clone, Copy, PartialEq)]
enum TowerStyle {
    /// White walls with window bands (Mirror's Edge's city).
    White,
    /// Panelled walls with window bands.
    Panelled,
    /// A glass curtain wall with steel floor lines.
    Curtain,
}

/// The city around the course. Roads run beside it (x ±14..26) with a row of
/// towers past each, a second row further out and a ring of skyscrapers on
/// the horizon. Nothing solid is within reach of the route; window bands,
/// road lines and the crane's cable are painted on.
fn city(l: &mut Level) {
    use Look::*;
    let s = STREET_Y;
    let mut rng = Rng(0x2545_f491);
    // What would stand in the district is still drawn from `rng` (so the rest
    // of the city stays as it was) but goes here, unused.
    let mut gone = Level::default();

    // Street, and the pavement under the course's own block.
    l.add(Street, [-360.0, s - 1.0, -460.0], [360.0, s, 260.0]);
    l.add(Roof, [-14.0, s, -214.0], [14.0, s + 0.2, 30.0]);
    // The course's buildings: windows below every roof.
    for (x0, x1, z0, z1) in [
        (-8.0, 8.0, z::R1_END, 6.0),
        (-8.0, BILLBOARD_X, z::R2_END, z::R2_START),
        (-8.0, BILLBOARD_X, z::CLIMB, z::R3_START),
        (-8.0, 8.0, z::R4_END, z::CLIMB),
        (-8.0, 8.0, z::R5_END, z::R5_START),
        (-12.0, 12.0, z::FINISH_WALL, z::R5_END),
        (-12.0, 12.0, -200.0, z::FINISH_WALL),
    ] {
        bands(l, [x0, x1], [z0, z1], [s + 4.5, -7.0], 3.5, 1.5, Glass);
    }

    for side in [-1.0_f32, 1.0] {
        // Far pavement and road lines.
        let (a, b) = (side * 26.0, side * 30.0);
        l.add(Roof, [a.min(b), s, -460.0], [a.max(b), s + 0.2, 260.0]);
        let centre = side * 20.0;
        for offset in [-0.2, 0.1] {
            l.paint(Wall, [centre + offset, s - 0.01, -460.0], [centre + offset + 0.1, s + 0.006, district::Z0]);
        }
        // Lamps along both pavements, leaning over the road.
        for kerb in [14.0, 26.0] {
            let x = side * (kerb - 0.4);
            let reach = if kerb == 14.0 { side * 1.6 } else { -side * 1.6 };
            let mut z = district::Z0 - 8.0;
            while z > -280.0 {
                l.add(Trim, [x - 0.1, s + 0.2, z - 0.1], [x + 0.1, s + 7.0, z + 0.1]);
                let (a, b) = (x, x + reach);
                l.add(Trim, [a.min(b), s + 6.85, z - 0.07], [a.max(b), s + 7.0, z + 0.07]);
                let tip = x + reach;
                l.add(Wall, [tip - 0.3, s + 6.7, z - 0.18], [tip + 0.3, s + 6.85, z + 0.18]);
                z -= 26.0;
            }
        }
        // Traffic: parked by the kerbs and stopped in the lanes.
        for _ in 0..14 {
            let lane = [-4.6, -1.6, 1.6, 4.6][(rng.next() * 3.99) as usize];
            let z = rng.range(-300.0, 120.0);
            let bus = rng.chance(0.12);
            car(if z > district::Z0 - 8.0 { &mut gone } else { &mut *l }, &mut rng, centre + lane, z, bus);
        }

        // Inner row (past the road) and outer row.
        for (near, depth, heights) in [(30.0, [14.0, 24.0], [14.0, 90.0]), (64.0, [18.0, 30.0], [25.0, 125.0])] {
            let mut z1 = rng.range(140.0, 170.0);
            while z1 > -360.0 {
                let z0 = z1 - rng.range(18.0, 36.0);
                // The building site beside R4/R5.
                let site = side < 0.0 && near == 30.0 && z1 > -146.0 && z0 < -102.0;
                if !site {
                    let (a, b) = (side * near, side * (near + rng.range(depth[0], depth[1])));
                    let top = s + rng.range(heights[0], heights[1]);
                    let into = if z1 > district::Z0 - 4.0 { &mut gone } else { &mut *l };
                    tower(into, &mut rng, [a.min(b), a.max(b)], [z0, z1], top, None);
                }
                z1 = z0 - rng.range(8.0, 12.0);
            }
        }
    }
    building_site(l, [-52.0, -30.0], [-142.0, -106.0]);
    district::build(l, &mut rng);
    crane(l);

    // Across the course's own street, behind the start and past the finish.
    tower(&mut gone, &mut rng, [-12.0, 12.0], [44.0, 70.0], s + 26.0, Some(TowerStyle::White));
    tower(&mut gone, &mut rng, [-12.0, 12.0], [80.0, 112.0], s + 55.0, Some(TowerStyle::Panelled));
    tower(l, &mut rng, [-12.0, 12.0], [-300.0, -272.0], s + 40.0, Some(TowerStyle::White));
    // The landmark you run toward: a glass tower with a spire.
    tower(l, &mut rng, [-16.0, 16.0], [-262.0, -230.0], s + 128.0, Some(TowerStyle::Curtain));
    l.add(Trim, [-6.0, s + 128.0, -252.0], [6.0, s + 136.0, -240.0]);
    l.add(Trim, [-0.6, s + 136.0, -246.6], [0.6, s + 168.0, -245.4]);
    l.add(Runner, [-0.8, s + 168.0, -246.8], [0.8, s + 168.6, -245.2]);

    // Skyscrapers on the horizon.
    for i in 0..34 {
        let angle = (i as f32 + rng.range(-0.3, 0.3)) / 34.0 * std::f32::consts::TAU;
        let r = rng.range(230.0, 330.0);
        let (x, z) = (r * angle.sin(), -100.0 + r * angle.cos());
        let (w, d) = (rng.range(22.0, 46.0), rng.range(22.0, 46.0));
        let top = s + rng.range(50.0, 185.0);
        let style = if rng.chance(0.5) { TowerStyle::Panelled } else { TowerStyle::Curtain };
        let into = if district::overlaps([x - w / 2.0, x + w / 2.0], [z - d / 2.0, z + d / 2.0]) { &mut gone } else { &mut *l };
        tower(into, &mut rng, [x - w / 2.0, x + w / 2.0], [z - d / 2.0, z + d / 2.0], top, Some(style));
    }
}

/// Painted window bands all round a box, from `y0` up to `y1`.
fn bands(l: &mut Level, [x0, x1]: [f32; 2], [z0, z1]: [f32; 2], [y0, y1]: [f32; 2], step: f32, height: f32, look: Look) {
    let mut y = y0;
    while y + height <= y1 {
        l.paint(look, [x0 - 0.06, y, z0 - 0.06], [x1 + 0.06, y + height, z1 + 0.06]);
        y += step;
    }
}

/// A tower from the street up to `top`, dressed by `style` (random if
/// `None`): window bands, a cornice, and on the roof a plant room, an
/// antenna, a water tank or AC units.
fn tower(l: &mut Level, rng: &mut Rng, [x0, x1]: [f32; 2], [z0, z1]: [f32; 2], top: f32, style: Option<TowerStyle>) {
    use Look::*;
    let s = STREET_Y;
    let style = style.unwrap_or_else(|| match rng.next() {
        p if p < 0.45 => TowerStyle::White,
        p if p < 0.75 => TowerStyle::Panelled,
        _ => TowerStyle::Curtain,
    });
    let body = match style {
        TowerStyle::White => Wall,
        TowerStyle::Panelled => Facade,
        TowerStyle::Curtain => Glass,
    };
    // The body, a concrete roof on it, and a ledge round it below the roof.
    l.add(body, [x0, s, z0], [x1, top - 0.4, z1]);
    l.add(Roof, [x0, top - 0.4, z0], [x1, top, z1]);
    l.add(Trim, [x0 - 0.3, top - 1.0, z0 - 0.3], [x1 + 0.3, top - 0.6, z1 + 0.3]);
    // Painted windows on the walls (glass towers have their own); far towers
    // get taller floors, nobody can count them from the course.
    let far = x0.abs().min(x1.abs()) > 120.0 || z0.min(z1) < -360.0 || z0.max(z1) > 200.0;
    let step = if far { 7.0 } else { 3.5 };
    if style != TowerStyle::Curtain {
        bands(l, [x0, x1], [z0, z1], [s + 4.5, top - 1.6], step, step * 0.43, Glass);
    }
    // Shopfront glass.
    l.paint(Glass, [x0 - 0.06, s + 0.2, z0 - 0.06], [x1 + 0.06, s + 3.4, z1 + 0.06]);

    let (w, d) = (x1 - x0, z1 - z0);
    let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
    if rng.chance(0.7) {
        let (pw, pd, ph) = (w * rng.range(0.3, 0.5), d * rng.range(0.3, 0.5), rng.range(3.0, 6.0));
        let (px, pz) = (cx + rng.range(-0.2, 0.2) * w, cz + rng.range(-0.2, 0.2) * d);
        let room = if body == Glass { Facade } else { body };
        l.add(room, [px - pw / 2.0, top, pz - pd / 2.0], [px + pw / 2.0, top + ph, pz + pd / 2.0]);
        if top > s + 70.0 && rng.chance(0.7) {
            let height = rng.range(8.0, 24.0);
            let base = top + ph;
            l.add(Trim, [px - 0.25, base, pz - 0.25], [px + 0.25, base + height, pz + 0.25]);
            l.add(Runner, [px - 0.4, base + height, pz - 0.4], [px + 0.4, base + height + 0.4, pz + 0.4]);
        }
    }
    if top < s + 50.0 && w > 12.0 && d > 12.0 && rng.chance(0.5) {
        let (tx, tz) = (x0 + w * rng.range(0.15, 0.4), z0 + d * rng.range(0.6, 0.85));
        water_tank(l, [tx - 2.0, tx + 2.0], [tz - 2.0, tz + 2.0], top);
    }
    for _ in 0..(rng.range(1.0, 4.0) as usize) {
        let (ax, az) = (rng.range(x0 + 2.0, x1 - 2.0), rng.range(z0 + 2.0, z1 - 2.0));
        l.add(Prop, [ax - 1.1, top, az - 0.8], [ax + 1.1, top + 1.3, az + 0.8]);
    }
}

/// A rooftop water tank on four legs.
fn water_tank(l: &mut Level, [x0, x1]: [f32; 2], [z0, z1]: [f32; 2], floor: f32) {
    use Look::*;
    for (x, z) in [(x0 + 0.3, z0 + 0.3), (x1 - 0.3, z0 + 0.3), (x0 + 0.3, z1 - 0.3), (x1 - 0.3, z1 - 0.3)] {
        l.add(Trim, [x - 0.12, floor, z - 0.12], [x + 0.12, floor + 2.5, z + 0.12]);
    }
    l.add(Prop, [x0, floor + 2.5, z0], [x1, floor + 6.0, z1]);
    l.add(Trim, [x0 + 0.4, floor + 6.0, z0 + 0.4], [x1 - 0.4, floor + 6.5, z1 - 0.4]);
}

/// A car (or a bus) on the street, pointing along the road.
fn car(l: &mut Level, rng: &mut Rng, x: f32, z: f32, bus: bool) {
    use Look::*;
    let s = STREET_Y;
    let paint = [Wall, Facade, Prop, Runner][(rng.next() * 3.99) as usize];
    if bus {
        l.add(Wall, [x - 1.25, s + 0.3, z - 6.0], [x + 1.25, s + 3.2, z + 6.0]);
        l.paint(Glass, [x - 1.31, s + 1.6, z - 5.6], [x + 1.31, s + 2.7, z + 5.6]);
        return;
    }
    l.add(paint, [x - 0.9, s + 0.3, z - 2.2], [x + 0.9, s + 1.05, z + 2.2]);
    l.add(Glass, [x - 0.8, s + 1.05, z - 1.1], [x + 0.8, s + 1.6, z + 1.0]);
}

/// A tower going up beside R4/R5: bare floors on columns, the top one open.
fn building_site(l: &mut Level, [x0, x1]: [f32; 2], [z0, z1]: [f32; 2]) {
    use Look::*;
    let s = STREET_Y;
    let floors = 7;
    for floor in 1..=floors {
        let y = s + floor as f32 * 4.0;
        l.add(Roof, [x0, y - 0.35, z0], [x1, y, z1]);
    }
    let top = s + floors as f32 * 4.0;
    let mut x = x0;
    while x <= x1 + 0.01 {
        let mut z = z0;
        while z <= z1 + 0.01 {
            let (cx, cz) = (x.clamp(x0 + 0.3, x1 - 0.3), z.clamp(z0 + 0.3, z1 - 0.3));
            l.add(Roof, [cx - 0.3, s, cz - 0.3], [cx + 0.3, top - 0.35, cz + 0.3]);
            z += (z1 - z0) / 4.0;
        }
        x += (x1 - x0) / 3.0;
    }
    // Hoarding round the site at street level.
    l.add(Facade, [x0 - 1.0, s, z0 - 1.0], [x1 + 1.0, s + 2.4, z0 - 0.8]);
    l.add(Facade, [x0 - 1.0, s, z1 + 0.8], [x1 + 1.0, s + 2.4, z1 + 1.0]);
    l.add(Facade, [x1 + 0.8, s, z0 - 1.0], [x1 + 1.0, s + 2.4, z1 + 1.0]);
}

/// A tower crane on the building site; its jib crosses high over the gap
/// between R4 and R5, where a beam hangs on the hook.
fn crane(l: &mut Level) {
    use Look::*;
    let s = STREET_Y;
    let (mx, mz) = (-36.0, -124.0);
    let jib = 72.0;
    l.add(Trim, [mx - 1.0, s, mz - 1.0], [mx + 1.0, jib, mz + 1.0]);
    // Cab, jib, counter-jib with its weights, and the peak.
    l.add(Glass, [mx + 1.0, jib - 3.0, mz - 1.0], [mx + 3.0, jib, mz + 1.0]);
    l.add(Runner, [mx - 14.0, jib, mz - 0.7], [mx + 62.0, jib + 1.4, mz + 0.7]);
    l.add(Roof, [mx - 14.0, jib - 3.0, mz - 1.2], [mx - 9.0, jib, mz + 1.2]);
    l.add(Trim, [mx - 0.5, jib + 1.4, mz - 0.5], [mx + 0.5, jib + 9.0, mz + 0.5]);
    // Tie lines from the peak, painted (no collision).
    l.paint(Trim, [mx - 13.0, jib + 1.4, mz - 0.03], [mx, jib + 1.46, mz + 0.03]);
    l.paint(Trim, [mx, jib + 8.9, mz - 0.03], [mx + 40.0, jib + 8.96, mz + 0.03]);
    // Trolley, cable and load: a steel beam well above the girder walk.
    let hook = 0.0;
    l.add(Trim, [hook - 1.0, jib - 0.6, mz - 0.9], [hook + 1.0, jib, mz + 0.9]);
    l.paint(Trim, [hook - 0.04, 21.0, mz - 0.04], [hook + 0.04, jib - 0.6, mz + 0.04]);
    l.add(Runner, [hook - 4.0, 20.0, mz - 0.3], [hook + 4.0, 21.0, mz + 0.3]);
}

/// The open district behind the start: a plaza over the street with a
/// fountain, planters and benches, a walled lot to build in, low buildings
/// round it, and a bridge off R1's back wall onto a ramp down into it (the
/// ramp itself is a sloped block, added by the host: `ramp_deck`).
pub mod district {
    use super::{tower, Level, Look, Rng, TowerStyle, R1_Y, STREET_Y};

    /// The plaza's extent (x, then z).
    pub const X: f32 = 96.0;
    pub const Z0: f32 = 36.0;
    pub const Z1: f32 = 250.0;
    /// Its paving's top.
    pub const PLAZA_Y: f32 = STREET_Y + 0.2;
    /// The bridge leaves R1's back wall (z 6) and the ramp starts at
    /// `RAMP_TOP_Z`, falling to the plaza at `RAMP_FOOT_Z`.
    pub const RAMP_HALF: f32 = 4.0;
    pub const RAMP_TOP_Z: f32 = 14.0;
    pub const RAMP_FOOT_Z: f32 = 96.0;
    /// The fountain's centre and half size; its water is the host's.
    pub const FOUNTAIN: [f32; 2] = [0.0, 140.0];
    pub const FOUNTAIN_HALF: f32 = 9.0;
    /// The skate stadium past the district's back row (half width in x, then
    /// z): the host places its park there, its floor level with the plaza.
    pub const STADIUM_X: f32 = 74.0;
    pub const STADIUM_Z: [f32; 2] = [266.0, 550.0];
    /// The gap in the back row, and the walk through it to the stadium.
    pub const GATE_X: f32 = 24.0;
    /// The lot to build in (x, then z), walled by a low kerb.
    pub const LOT_X: [f32; 2] = [20.0, 90.0];
    pub const LOT_Z: [f32; 2] = [56.0, 240.0];

    /// Whether a footprint reaches into the district or its buildings.
    pub fn overlaps([x0, x1]: [f32; 2], [z0, z1]: [f32; 2]) -> bool {
        x1 > -X - 34.0 && x0 < X + 34.0 && z1 > Z0 - 8.0 && z0 < Z1 + 40.0
    }

    /// The ramp's deck height at `z`.
    pub fn ramp_y(z: f32) -> f32 {
        let t = ((z - RAMP_TOP_Z) / (RAMP_FOOT_Z - RAMP_TOP_Z)).clamp(0.0, 1.0);
        R1_Y + (PLAZA_Y - R1_Y) * t
    }

    pub(super) fn build(l: &mut Level, rng: &mut Rng) {
        use Look::*;
        let s = STREET_Y;
        // Paving over the street, kerbed where the road meets it.
        l.add(Tile, [-X, s, Z0], [X, PLAZA_Y, Z1]);
        l.add(Trim, [-X, s, Z0], [X, PLAZA_Y + 0.15, Z0 + 0.3]);

        // Bridge off R1 (its deck level with the roof), on a pier.
        let (h, top) = (RAMP_HALF, R1_Y);
        l.add(Roof, [-h, top - 0.5, 6.0], [h, top, RAMP_TOP_Z]);
        l.add(Roof, [-1.2, s, RAMP_TOP_Z - 3.0], [1.2, top - 0.5, RAMP_TOP_Z]);
        for side in [-1.0_f32, 1.0] {
            let (a, b) = (side * h, side * (h + 0.3));
            l.add(Wall, [a.min(b), top - 0.5, 6.0], [a.max(b), top + 1.0, RAMP_TOP_Z]);
            // The ramp's parapet, stepped down with it in 2 m lengths.
            let mut z = RAMP_TOP_Z;
            while z < RAMP_FOOT_Z - 0.01 {
                let next = (z + 2.0).min(RAMP_FOOT_Z);
                l.add(Wall, [a.min(b), ramp_y(next) - 0.4, z], [a.max(b), ramp_y(z) + 1.0, next]);
                z = next;
            }
        }

        // Fountain: a basin, its water (the host's), a plinth with a spout.
        let [fx, fz] = FOUNTAIN;
        let r = FOUNTAIN_HALF;
        let rim = |l: &mut Level, x0: f32, x1: f32, z0: f32, z1: f32| {
            l.add(Wall, [x0, PLAZA_Y, z0], [x1, PLAZA_Y + 0.7, z1]);
        };
        rim(l, fx - r, fx + r, fz - r, fz - r + 0.6);
        rim(l, fx - r, fx + r, fz + r - 0.6, fz + r);
        rim(l, fx - r, fx - r + 0.6, fz - r, fz + r);
        rim(l, fx + r - 0.6, fx + r, fz - r, fz + r);
        l.add(Wall, [fx - 1.5, PLAZA_Y, fz - 1.5], [fx + 1.5, PLAZA_Y + 1.6, fz + 1.5]);
        l.add(Trim, [fx - 0.25, PLAZA_Y + 1.6, fz - 0.25], [fx + 0.25, PLAZA_Y + 4.0, fz + 0.25]);

        // The plaza's west half: planters with benches beside them, and lamps.
        let mut z = Z0 + 14.0;
        while z < Z1 - 10.0 {
            let mut x = -X + 12.0;
            while x < -14.0 {
                let fountain = (x - fx).abs() < r + 6.0 && (z - fz).abs() < r + 6.0;
                if !fountain {
                    l.add(Wall, [x - 2.0, PLAZA_Y, z - 2.0], [x + 2.0, PLAZA_Y + 0.6, z + 2.0]);
                    l.add(Grass, [x - 1.8, PLAZA_Y + 0.6, z - 1.8], [x + 1.8, PLAZA_Y + 0.65, z + 1.8]);
                    l.add(Finish, [x + 2.6, PLAZA_Y + 0.4, z - 1.6], [x + 3.2, PLAZA_Y + 0.5, z + 1.6]);
                    l.add(Trim, [x + 2.7, PLAZA_Y, z - 1.4], [x + 3.1, PLAZA_Y + 0.4, z - 1.2]);
                    l.add(Trim, [x + 2.7, PLAZA_Y, z + 1.2], [x + 3.1, PLAZA_Y + 0.4, z + 1.4]);
                }
                if rng.chance(0.35) {
                    let (lx, lz) = (x + 6.0, z + 6.0);
                    l.add(Trim, [lx - 0.1, PLAZA_Y, lz - 0.1], [lx + 0.1, PLAZA_Y + 5.0, lz + 0.1]);
                    l.add(Wall, [lx - 0.3, PLAZA_Y + 5.0, lz - 0.3], [lx + 0.3, PLAZA_Y + 5.3, lz + 0.3]);
                }
                x += 16.0;
            }
            z += 18.0;
        }

        // The lot: open concrete inside a knee-high kerb, gaps to walk in by.
        let ([x0, x1], [z0, z1]) = (LOT_X, LOT_Z);
        l.add(Roof, [x0, PLAZA_Y, z0], [x1, PLAZA_Y + 0.05, z1]);
        let kerb = |l: &mut Level, a: [f32; 2], b: [f32; 2]| {
            l.add(Trim, [a[0], PLAZA_Y, a[1]], [b[0], PLAZA_Y + 0.45, b[1]]);
        };
        let mid = (z0 + z1) / 2.0;
        kerb(l, [x0, z0], [x0 + 0.3, mid - 4.0]);
        kerb(l, [x0, mid + 4.0], [x0 + 0.3, z1]);
        kerb(l, [x1 - 0.3, z0], [x1, z1]);
        kerb(l, [x0, z0], [(x0 + x1) / 2.0 - 4.0, z0 + 0.3]);
        kerb(l, [(x0 + x1) / 2.0 + 4.0, z0], [x1, z0 + 0.3]);
        kerb(l, [x0, z1 - 0.3], [x1, z1]);
        // Painted grid on the lot every 10 m, to line builds up by.
        let mut gx = x0 + 10.0;
        while gx < x1 - 1.0 {
            l.paint(Wall, [gx - 0.05, PLAZA_Y + 0.05, z0 + 0.3], [gx + 0.05, PLAZA_Y + 0.056, z1 - 0.3]);
            gx += 10.0;
        }
        let mut gz = z0 + 10.0;
        while gz < z1 - 1.0 {
            l.paint(Wall, [x0 + 0.3, PLAZA_Y + 0.05, gz - 0.05], [x1 - 0.3, PLAZA_Y + 0.056, gz + 0.05]);
            gz += 10.0;
        }

        // Low buildings round the edges, the city's towers behind them.
        for side in [-1.0_f32, 1.0] {
            let mut z = Z0 + 2.0;
            while z < Z1 - 6.0 {
                let len = rng.range(18.0, 30.0).min(Z1 - z);
                let (a, b) = (side * (X + 4.0), side * (X + 4.0 + rng.range(16.0, 26.0)));
                let top = s + rng.range(10.0, 30.0);
                tower(l, rng, [a.min(b), a.max(b)], [z, z + len], top, None);
                z += len + rng.range(4.0, 8.0);
            }
        }
        // The back row, open in the middle onto the walk to the stadium.
        let mut gone = Level::default();
        let mut x = -X - 4.0;
        while x < X + 4.0 {
            let w = rng.range(20.0, 34.0).min(X + 4.0 - x);
            let top = s + rng.range(14.0, 40.0);
            let style = if rng.chance(0.5) { TowerStyle::White } else { TowerStyle::Panelled };
            let depth = rng.range(18.0, 28.0);
            let gate = x < GATE_X && x + w > -GATE_X;
            tower(if gate { &mut gone } else { &mut *l }, rng, [x, x + w], [Z1 + 4.0, Z1 + depth], top, Some(style));
            x += w + rng.range(4.0, 8.0);
        }
        let [sz0, sz1] = STADIUM_Z;
        l.add(Tile, [-GATE_X, s, Z1], [GATE_X, PLAZA_Y, sz0 + 4.0]);
        // Street round the stadium; under it, ground well below its bowls.
        let far = 620.0;
        l.add(Street, [-360.0, s - 1.0, 260.0], [-STADIUM_X, s, far]);
        l.add(Street, [STADIUM_X, s - 1.0, 260.0], [360.0, s, far]);
        l.add(Street, [-STADIUM_X, s - 1.0, 260.0], [STADIUM_X, s, sz0]);
        l.add(Street, [-STADIUM_X, s - 1.0, sz1], [STADIUM_X, s, far]);
        l.add(Street, [-STADIUM_X, s - 6.0, sz0], [STADIUM_X, s - 5.0, sz1]);
    }
}

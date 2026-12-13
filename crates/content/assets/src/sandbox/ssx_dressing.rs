//! The SSX course's dressing: everything that makes the run read as an
//! event on a real mountain rather than a test slope. All of it stays off
//! the riding line, the rails and the kickers; whatever stands near the line
//! (arches, banners) is drawn only, never solid.
//!
//! - The summit: a start village (booths, a start arch, floodlights, tents,
//!   a campfire, a snowcat, snowmobiles), a helipad with a Chinook, a comm
//!   tower and a big dish.
//! - The course: orange safety fencing along the berm tops through the face,
//!   the kicker line and the finish, light towers, and sponsor boards in
//!   bright colours facing the riders coming down.
//! - The big jump: a judges' tower on the berm (deck, roof, rails, table,
//!   speakers, dish, ladder) and a spectator camp across the landing.
//! - The mountainside: a crashed Hind with its debris and broken trees, a
//!   downed MiG, a crashed satellite, fallen trees, stumps, an abandoned
//!   truck, snow chunks.
//! - The sky: a TV helicopter over the halfpipe, a gunship over the face, a
//!   Pave Low over the finish.
//! - The halfpipe: an entrance arch, deck lights and boards along the decks.
//! - The finish: an arch, a base camp (containers, trucks, tents, lights, a
//!   fuel tank) and barriers closing the run.
//! - Cliffhanger's own distant mountains around it all.

use super::layout::{Block, PlacedProp};
use super::ssx_course::{BIG_JUMP, FACE, HALF_WIDTH, KICKERS, LENGTH, PIPE, RAILS, TOP, X0, height, profile, scatter, slope_deg};

/// The dressing's blocks and props.
pub(super) struct Dressing {
    pub blocks: Vec<Block>,
    pub props: Vec<PlacedProp>,
}

/// SSX-bright banner colours: orange, cyan, magenta, lime, yellow.
const COLOURS: [[f32; 3]; 5] = [[1.0, 0.42, 0.04], [0.0, 0.72, 1.0], [1.0, 0.1, 0.58], [0.55, 1.0, 0.08], [1.0, 0.84, 0.0]];

const METAL: &str = "wc/ch_trim_stainlessteel_1";
const BLACK: &str = "wc/com_black";
const WHITE: &str = "wc/snow_bright";
const STRIPES: &str = "wc/icbm_hazardstripe";
const WOOD: &str = "wc/me_woodboard_01";
const TARMAC: &str = "wc/kh_tarmac_wet1";

/// (side look, roof look) of the cargo containers.
const CONTAINERS: [(&str, &str); 4] = [
    ("wc/me_cargocontainerwhite_ext_wall", "wc/me_cargocontainerwhite_roof"),
    ("wc/me_cargocontainergreen_extwall_snow", "wc/me_cargocontainergreen_roof"),
    ("wc/me_cargocontainer_usmc_extwall_snow", "wc/me_cargocontainer_top"),
    ("wc/me_cargocontainer_exteriorwall_snow", "wc/me_cargocontainer_top"),
];

struct Builder {
    out: Dressing,
    group: &'static str,
    seed: u32,
}

impl Builder {
    fn rand(&mut self) -> f32 {
        self.seed += 1;
        scatter(self.seed + 50_000)
    }

    /// A prop at a fixed height.
    fn at(&mut self, model: &str, origin: [f32; 3], yaw: f32) -> &mut PlacedProp {
        self.out.props.push(PlacedProp { group: self.group.to_owned(), ..PlacedProp::new(model, origin, yaw) });
        self.out.props.last_mut().expect("pushed")
    }

    /// A prop standing on the snow at (x, y), `sink` into it, tilted to the
    /// ground under it.
    fn ground(&mut self, model: &str, x: f32, y: f32, yaw: f32, sink: f32) -> &mut PlacedProp {
        let (pitch, roll) = settle(x, y, yaw);
        let prop = self.at(model, [x, y, height(x, y) - sink], yaw);
        prop.pitch = pitch;
        prop.roll = roll;
        prop
    }

    /// A prop standing upright on the snow (posts, towers, trees).
    fn upright(&mut self, model: &str, x: f32, y: f32, yaw: f32, sink: f32) -> &mut PlacedProp {
        self.at(model, [x, y, height(x, y) - sink], yaw)
    }

    fn block(&mut self, min: [f32; 3], max: [f32; 3], look: &str) -> &mut Block {
        self.out.blocks.push(Block { min, max, look: look.to_owned(), group: self.group.to_owned(), ..Default::default() });
        self.out.blocks.last_mut().expect("pushed")
    }

    /// Drawn only: nothing to ride into.
    fn ghost(&mut self, min: [f32; 3], max: [f32; 3], look: &str) -> &mut Block {
        let block = self.block(min, max, look);
        block.ghost = true;
        block
    }

    fn banner(&mut self, min: [f32; 3], max: [f32; 3], colour: [f32; 3]) {
        self.ghost(min, max, WHITE).tint = Some(colour);
    }

    /// A cargo container (a solid block) on the snow, `look` from
    /// [`CONTAINERS`], `levels` stacked.
    fn container(&mut self, min: [f32; 2], max: [f32; 2], look: usize, levels: usize) {
        let base = corners_low(min, max) - 12.0;
        for level in 0..levels {
            let (side, roof) = CONTAINERS[(look + level) % CONTAINERS.len()];
            let z = base + 260.0 * level as f32;
            let block = self.block([min[0], min[1], z], [max[0], max[1], z + 260.0], side);
            block.sides.insert("top".to_owned(), roof.to_owned());
        }
    }

    /// Icicles along a roof edge from `a` to `b` (x or y line) at height `z`.
    fn icicles(&mut self, a: [f32; 2], b: [f32; 2], z: f32) {
        const KINDS: [&str; 4] = ["icicle_mid", "icicle_end", "icicle_tall", "icicle_small"];
        let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let yaw = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees() + 90.0;
        let n = (length / 34.0) as usize;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            let kind = KINDS[(self.rand() * 4.0) as usize % 4];
            self.at(kind, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, z], yaw);
        }
    }

    /// An arch over the run at `x`: posts at ±`half` (beyond it by 34),
    /// `tall` above the snow at the middle, a beam and a banner; drawn only.
    fn arch(&mut self, x: f32, half: f32, tall: f32, colour: [f32; 3]) {
        let top = height(x, 0.0).max(height(x, half)).max(height(x, -half)) + tall;
        for side in [-1.0f32, 1.0] {
            let (y0, y1) = if side > 0.0 { (half, half + 34.0) } else { (-half - 34.0, -half) };
            let foot = height(x, (y0 + y1) * 0.5) - 30.0;
            self.ghost([x - 17.0, y0, foot], [x + 17.0, y1, top], STRIPES);
        }
        self.ghost([x - 20.0, -half - 34.0, top - 36.0], [x + 20.0, half + 34.0, top + 4.0], BLACK);
        let deep = (tall * 0.22).clamp(70.0, 200.0);
        self.banner([x - 6.0, -half, top - 36.0 - deep], [x + 6.0, half, top - 36.0], colour);
        // A white stripe along the banner's foot.
        self.ghost([x - 7.0, -half, top - 36.0 - deep], [x + 7.0, half, top - 36.0 - deep + deep * 0.16], WHITE);
    }

    /// A sponsor board facing up the run, on two legs, at (x, y).
    fn board(&mut self, x: f32, y: f32, colour: [f32; 3]) {
        const HALF: f32 = 240.0;
        let feet = [height(x, y - HALF + 20.0), height(x, y + HALF - 20.0)];
        let base = feet[0].max(feet[1]) + 70.0;
        for (k, foot) in feet.into_iter().enumerate() {
            let ly = y + if k == 0 { -HALF + 20.0 } else { HALF - 20.0 };
            self.ghost([x + 6.0, ly - 5.0, foot - 30.0], [x + 16.0, ly + 5.0, base + 10.0], METAL);
        }
        self.ghost([x + 4.0, y - HALF - 8.0, base - 8.0], [x + 10.0, y + HALF + 8.0, base + 188.0], BLACK);
        self.banner([x - 2.0, y - HALF, base + 52.0], [x + 4.0, y + HALF, base + 180.0], colour);
        self.ghost([x - 2.0, y - HALF, base], [x + 4.0, y + HALF, base + 52.0], WHITE);
    }
}

/// The lowest snow under a footprint's corners.
fn corners_low(min: [f32; 2], max: [f32; 2]) -> f32 {
    [height(min[0], min[1]), height(min[0], max[1]), height(max[0], min[1]), height(max[0], max[1])]
        .into_iter()
        .fold(f32::INFINITY, f32::min)
}

/// IW4 pitch and roll (degrees) setting a prop facing `yaw` flat on the
/// snow at (x, y): nose down for a positive pitch, right side down for a
/// positive roll.
fn settle(x: f32, y: f32, yaw: f32) -> (f32, f32) {
    const E: f32 = 40.0;
    let gx = (height(x + E, y) - height(x - E, y)) / (2.0 * E);
    let gy = (height(x, y + E) - height(x, y - E)) / (2.0 * E);
    let (sy, cy) = yaw.to_radians().sin_cos();
    let along = gx * cy + gy * sy;
    let right = gx * sy - gy * cy;
    ((-along).atan().to_degrees(), (-right).atan().to_degrees())
}

pub(super) fn dressing() -> Dressing {
    let mut b = Builder { out: Dressing { blocks: Vec::new(), props: Vec::new() }, group: "", seed: 0 };
    summit(&mut b);
    course(&mut b);
    big_jump(&mut b);
    mountainside(&mut b);
    sky(&mut b);
    halfpipe(&mut b);
    finish(&mut b);
    backdrop(&mut b);
    b.out
}

/// The start village on the plateau, behind and beside the spawns (which
/// face +x at X0 + 300, |y| < 230), and the gate the run starts through.
fn summit(b: &mut Builder) {
    b.group = "Summit";
    let g = TOP;
    // Booths either side of the start line, icicles on their run-side eaves.
    b.container([X0 - 380.0, 450.0], [X0 + 230.0, 700.0], 0, 1);
    b.container([X0 - 380.0, -700.0], [X0 + 230.0, -450.0], 1, 1);
    b.icicles([X0 - 370.0, 448.0], [X0 + 220.0, 448.0], g + 236.0);
    b.icicles([X0 - 370.0, -448.0], [X0 + 220.0, -448.0], g + 236.0);
    b.at("me_satellitedish", [X0 - 200.0, 600.0, g + 248.0], 200.0);
    b.at("com_square_flag", [X0 + 150.0, 690.0, g + 248.0], 0.0);
    b.at("com_square_flag", [X0 + 150.0, -690.0, g + 248.0], 0.0);
    b.at("com_public_speaker_01", [X0 + 210.0, 460.0, g + 248.0], 300.0);
    b.at("com_public_speaker_01", [X0 + 210.0, -460.0, g + 248.0], 60.0);
    // The start arch over the gate's gap, lights either side.
    b.arch(X0 + 650.0, 340.0, 430.0, COLOURS[0]);
    b.upright("me_streetlight_on", X0 + 560.0, 480.0, 270.0, 8.0);
    b.upright("me_streetlight_on", X0 + 560.0, -480.0, 90.0, 8.0);
    b.upright("com_floodlight_on", X0 - 520.0, 860.0, 340.0, 2.0);
    b.upright("com_floodlight_on", X0 - 520.0, -860.0, 20.0, 2.0);
    // Snowmobiles lined up by the right-hand booth; the snowcat behind.
    for k in 0..4 {
        let x = X0 - 320.0 + 140.0 * k as f32;
        b.ground("vehicle_snowmobile_static", x, -850.0 - 20.0 * (k % 2) as f32, 8.0 + 6.0 * k as f32, 2.0);
    }
    b.ground("snowcat", X0 - 950.0, 1250.0, 205.0, 4.0);
    // Tents, the campfire and its chairs, a barrel fire.
    b.ground("tent_snow_1", X0 - 1700.0, 1050.0, 90.0, 6.0);
    b.ground("tent_snow_vestibule_open", X0 - 1700.0, 780.0, 90.0, 4.0);
    b.ground("tent_snow_1", X0 - 1700.0, -1050.0, 270.0, 6.0);
    b.ground("tent_snow_vestibule_open", X0 - 1700.0, -780.0, 270.0, 4.0);
    b.upright("tent_snow_ventpipe", X0 - 1560.0, 1180.0, 0.0, 4.0);
    b.ground("ch_campfire_equipment", X0 - 1150.0, -1180.0, 30.0, 2.0);
    b.upright("com_barrel_fire", X0 - 1000.0, -1000.0, 0.0, 2.0);
    for k in 0..4 {
        let a = (k as f32 * 90.0 + 20.0).to_radians();
        b.upright("com_folding_chair", X0 - 1000.0 + a.cos() * 80.0, -1000.0 + a.sin() * 80.0, k as f32 * 90.0 + 200.0, 0.0);
    }
    b.upright("com_folding_table", X0 - 1250.0, 760.0, 0.0, 0.0);
    b.at("intel_item_laptop", [X0 - 1250.0, 760.0, g + 34.0], 180.0);
    b.at("com_hand_radio", [X0 - 1250.0, 790.0, g + 34.0], 40.0);
    // Supplies: crates, cases, pallets, a generator and propane.
    for (x, y, model) in [
        (X0 - 520.0, -1150.0, "ch_crate64x64_snow"),
        (X0 - 520.0, -1150.0 + 70.0, "ch_crate32x48_snow"),
        (X0 - 450.0, -1220.0, "ch_crate24x24_snow"),
        (X0 - 620.0, 1050.0, "ch_crate64x64_snow"),
        (X0 - 700.0, 1060.0, "com_plasticcase_green_big_snow"),
        (X0 - 560.0, 980.0, "com_pallet_2_snow"),
        (X0 - 300.0, 1000.0, "com_barrel_blue_rust_snow"),
        (X0 - 270.0, 1035.0, "com_barrel_tan_snow"),
        (X0 - 330.0, 1040.0, "com_barrel_blue_rust_snow"),
        (X0 - 450.0, 820.0, "machinery_generator"),
        (X0 - 400.0, 790.0, "com_propane_tank"),
        (X0 - 820.0, -820.0, "utility_wooden_spool"),
    ] {
        let yaw = b.rand() * 360.0;
        b.upright(model, x, y, yaw, 1.0);
    }
    b.at("ch_crate32x48_snow", [X0 - 520.0, -1150.0, g + 64.0], 15.0);
    // The helipad behind the start, a Chinook on it.
    let (px, py) = (X0 - 2750.0, -450.0);
    b.block([px - 600.0, py - 600.0, g - 6.0], [px + 600.0, py + 600.0, g + 3.0], TARMAC);
    for (min, max) in [
        ([px - 600.0, py - 600.0], [px + 600.0, py - 570.0]),
        ([px - 600.0, py + 570.0], [px + 600.0, py + 600.0]),
        ([px - 600.0, py - 600.0], [px - 570.0, py + 600.0]),
        ([px + 570.0, py - 600.0], [px + 600.0, py + 600.0]),
    ] {
        b.ghost([min[0], min[1], g + 3.0], [max[0], max[1], g + 3.6], STRIPES);
    }
    // The H.
    for (min, max) in [
        ([px - 160.0, py - 120.0], [px + 160.0, py - 80.0]),
        ([px - 160.0, py + 80.0], [px + 160.0, py + 120.0]),
        ([px - 20.0, py - 80.0], [px + 20.0, py + 80.0]),
    ] {
        b.ghost([min[0], min[1], g + 3.0], [max[0], max[1], g + 3.6], WHITE);
    }
    b.at("vehicle_ch46e", [px + 40.0, py - 40.0, g + 3.0], 25.0);
    for k in 0..4 {
        let a = (45.0 + 90.0 * k as f32).to_radians();
        b.upright("cliffhanger_light_post_blue", px + a.cos() * 640.0, py + a.sin() * 640.0, 0.0, 2.0);
    }
    // Landmarks over the camp: the comm tower and the big dish.
    b.upright("bc_military_comm_tower", X0 - 3900.0, 1250.0, 30.0, 20.0);
    b.upright("com_satellite_dish_big", X0 - 2100.0, 1250.0, 215.0, 6.0);
    b.upright("com_electrical_transformer", X0 - 2350.0, 1150.0, 0.0, 2.0);
    // Snow chunks kicked up round the camp.
    ground_scatter(b, X0 - 3400.0, X0 - 300.0, 750.0, 1450.0, 26);
}

/// Snow chunks scattered over x0..x1 and |y| in y0..y1 (both sides).
fn ground_scatter(b: &mut Builder, x0: f32, x1: f32, y0: f32, y1: f32, n: usize) {
    const CHUNKS: [&str; 6] = ["snow_chunk_01", "snow_chunk_02", "snow_chunk_03", "snow_chunk_05", "snow_chunk_06", "rock_snow1"];
    for k in 0..n {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let x = x0 + (x1 - x0) * b.rand();
        let y = side * (y0 + (y1 - y0) * b.rand());
        let model = CHUNKS[(b.rand() * CHUNKS.len() as f32) as usize % CHUNKS.len()];
        let yaw = b.rand() * 360.0;
        b.ground(model, x, y, yaw, 2.0);
    }
}

/// Fencing, light towers and boards along the run's berm tops.
fn course(b: &mut Builder) {
    b.group = "Course";
    // Orange safety fence along both berm tops (past the run's edge, where
    // the berm is already a wall), following the slope down.
    const FENCE_Y: f32 = HALF_WIDTH - 10.0;
    for (from, to) in [(FACE.0 + 300.0, 6500.0), (13600.0, 31800.0), (53200.0, 58200.0)] {
        let mut s = from;
        while s < to {
            for side in [-1.0f32, 1.0] {
                let (x, y) = (X0 + s, side * FENCE_Y);
                b.at("cliffhanger_fence_orange", [x, y, height(x, y) - 6.0], 0.0).pitch = slope_deg(s);
            }
            s += 152.0;
        }
    }
    // Light towers along the berm tops (the halfpipe has its own).
    let mut s = 3500.0;
    let mut k = 0;
    while s < 57500.0 {
        if !(PIPE.0 - 500.0..PIPE.1 + 500.0).contains(&s) {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            b.upright("me_streetlightdual_on", X0 + s, side * 2540.0, if side > 0.0 { 270.0 } else { 90.0 }, 12.0);
        }
        s += 2600.0;
        k += 1;
    }
    // Sponsor boards facing up the run, behind the fence.
    let mut s = 4200.0;
    let mut k = 0;
    while s < 37000.0 {
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        b.board(X0 + s, side * 2780.0, COLOURS[k % COLOURS.len()]);
        s += 3300.0;
        k += 1;
    }
    // A painted lip on each kicker.
    for (s, lip, length, width) in KICKERS.into_iter().chain([BIG_JUMP]) {
        let x1 = X0 + s;
        let top = height(x1, 0.0) + lip;
        let drop = lip / length * 26.0;
        b.banner([x1 - 26.0, -width * 0.5 - 0.5, top - drop - 1.0], [x1 + 0.5, width * 0.5 + 0.5, top + 0.6], COLOURS[0]);
    }
    // Rail starts marked with a pair of thin posts (drawn only).
    for (k, (from, _, y, _, _)) in RAILS.into_iter().enumerate() {
        let x = X0 + from - 40.0;
        for side in [-1.0f32, 1.0] {
            let py = y + side * 70.0;
            let foot = height(x, py);
            b.banner([x - 2.5, py - 2.5, foot - 10.0], [x + 2.5, py + 2.5, foot + 70.0], COLOURS[(k + 1) % COLOURS.len()]);
        }
    }
    // Snow chunks along the outside of the berms.
    ground_scatter(b, X0 + 2000.0, X0 + 57000.0, 2620.0, 3300.0, 140);
}

/// The judges' tower on the berm by the big jump's lip, and the
/// spectators' camp across the landing.
fn big_jump(b: &mut Builder) {
    b.group = "Big jump";
    let (cx, cy) = (X0 + BIG_JUMP.0 + 200.0, 2950.0);
    const H: f32 = 170.0;
    let deck = [[cx - H, cy - H], [cx + H, cy + H]];
    let floor = corners_low(deck[0], deck[1]).max(height(cx + H, cy + H).max(height(cx - H, cy + H))) + 280.0;
    for (lx, ly) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (x, y) = (cx + lx * (H - 12.0), cy + ly * (H - 12.0));
        b.block([x - 9.0, y - 9.0, height(x, y) - 40.0], [x + 9.0, y + 9.0, floor + 240.0], METAL);
    }
    b.block([cx - H, cy - H, floor - 14.0], [cx + H, cy + H, floor], WOOD);
    let roof = b.block([cx - H - 20.0, cy - H - 20.0, floor + 240.0], [cx + H + 20.0, cy + H + 20.0, floor + 252.0], "wc/metal_corrugated_panel_snow");
    roof.sides.insert("top".to_owned(), WHITE.to_owned());
    b.icicles([cx - H - 18.0, cy - H - 22.0], [cx + H + 18.0, cy - H - 22.0], floor + 236.0);
    // Cross braces under the deck.
    b.block([cx - H, cy - H - 4.0, floor - 120.0], [cx + H, cy - H + 4.0, floor - 106.0], METAL);
    b.block([cx - H, cy + H - 4.0, floor - 120.0], [cx + H, cy + H + 4.0, floor - 106.0], METAL);
    // Rails round the deck's front, the judges' table and chairs.
    for k in 0..3 {
        let x = cx - H + 64.0 + 128.0 * k as f32;
        b.at("cs_handrail_128_double", [x, cy - H + 4.0, floor], 90.0);
    }
    b.at("com_folding_table", [cx, cy - H + 70.0, floor], 90.0);
    b.at("intel_item_laptop", [cx - 20.0, cy - H + 70.0, floor + 34.0], 270.0);
    b.at("com_hand_radio", [cx + 25.0, cy - H + 62.0, floor + 34.0], 80.0);
    for k in 0..3 {
        b.at("com_folding_chair", [cx - 60.0 + 60.0 * k as f32, cy - H + 125.0, floor], 270.0);
    }
    b.at("com_floodlight_on", [cx + H - 30.0, cy + H - 30.0, floor], 230.0);
    b.at("me_satellitedish", [cx + 60.0, cy + 60.0, floor + 252.0], 220.0);
    b.at("com_public_speaker_01", [cx - H, cy - H, floor + 230.0], 315.0);
    b.at("com_public_speaker_01", [cx + H, cy - H, floor + 230.0], 225.0);
    b.at("com_square_flag", [cx - H + 10.0, cy + H - 10.0, floor + 252.0], 90.0);
    b.at("com_steel_ladder", [cx + H + 6.0, cy + 40.0, height(cx + H, cy + 40.0) - 10.0], 0.0);
    b.at("com_steel_ladder", [cx + H + 6.0, cy + 40.0, height(cx + H, cy + 40.0) + 180.0], 0.0);
    // A banner under the deck, facing the run.
    b.banner([cx - H + 10.0, cy - H - 10.0, floor - 100.0], [cx + H - 10.0, cy - H - 4.0, floor - 20.0], COLOURS[2]);
    b.upright("machinery_generator", cx + 220.0, cy + 120.0, 30.0, 2.0);
    b.upright("com_propane_tank", cx + 260.0, cy + 60.0, 0.0, 2.0);

    // Spectators' camp across the landing.
    let (sx, sy) = (X0 + BIG_JUMP.0 + 1400.0, -3050.0);
    b.ground("tent_snow_1", sx, sy - 250.0, 0.0, 8.0);
    b.ground("tent_snow_1", sx + 650.0, sy - 200.0, 10.0, 8.0);
    for k in 0..3 {
        b.upright("com_barrel_fire", sx - 300.0 + 420.0 * k as f32, sy + 180.0, 0.0, 4.0);
    }
    for k in 0..5 {
        let x = sx - 450.0 + 260.0 * k as f32;
        b.ground("vehicle_snowmobile_static", x, sy + 330.0 + 30.0 * (k % 2) as f32, 160.0 + 12.0 * k as f32, 3.0);
    }
    b.ground("vehicle_uaz_hardtop", sx + 1200.0, sy - 50.0, 120.0, 6.0);
    b.upright("com_folding_table", sx + 320.0, sy + 60.0, 0.0, 0.0);
    b.upright("ch_crate64x64_snow", sx - 650.0, sy - 50.0, 12.0, 2.0);
    b.upright("ch_crate32x48_snow", sx - 560.0, sy - 90.0, 40.0, 2.0);
    b.upright("com_floodlight_on", sx + 900.0, sy + 260.0, 150.0, 2.0);
    b.board(sx - 900.0, sy + 120.0, COLOURS[1]);
}

/// Wrecks, debris and fallen trees out on the mountainside.
fn mountainside(b: &mut Builder) {
    b.group = "Mountainside";
    // A Hind down on the left of the face, nose in the snow, its pieces
    // and the trees it broke on the way.
    let (hx, hy) = (X0 + 19500.0, -4500.0);
    let hind = b.ground("vehicle_mi24p_hind_chernobyl_static", hx, hy, 40.0, 60.0);
    hind.pitch += 14.0;
    hind.roll += 18.0;
    for (k, piece) in ["vehicle_mi24p_hind_chernobyl_d_piece01", "vehicle_mi24p_hind_chernobyl_d_piece02", "vehicle_mi24p_hind_chernobyl_d_piece03"]
        .into_iter()
        .enumerate()
    {
        let a = (k as f32 * 110.0 + 30.0).to_radians();
        let r = 500.0 + 250.0 * k as f32;
        let yaw = b.rand() * 360.0;
        b.ground(piece, hx - a.cos() * r, hy + a.sin() * r, yaw, 10.0);
    }
    for k in 0..4 {
        let yaw = b.rand() * 360.0;
        b.upright("foliage_tree_destroyed_trunk_a", hx - 900.0 - 300.0 * k as f32, hy + 250.0 - 180.0 * k as f32, yaw, 20.0);
    }
    ground_scatter_around(b, hx, hy, 700.0, 14);
    // A MiG down on the right, by the halfpipe.
    let (mx, my) = (X0 + 46500.0, 4800.0);
    b.ground("vehicle_mig29_v2_dest", mx, my, 150.0, 30.0).roll += 9.0;
    for (k, piece) in ["vehicle_mig29_destroyed_piece2", "vehicle_mig29_destroyed_piece3", "vehicle_mig29_destroyed_piece5", "vehicle_mig29_destroyed_tire"]
        .into_iter()
        .enumerate()
    {
        let a = (k as f32 * 80.0 + 200.0).to_radians();
        let yaw = b.rand() * 360.0;
        b.ground(piece, mx + a.cos() * (400.0 + 120.0 * k as f32), my + a.sin() * 300.0, yaw, 2.0);
    }
    ground_scatter_around(b, mx, my, 600.0, 10);
    // A crashed satellite high on the right of the face.
    let (cx, cy) = (X0 + 9200.0, 4100.0);
    b.ground("crashed_satellite", cx, cy, 70.0, 30.0).pitch += 20.0;
    b.ground("crashed_satellite_solar_panel", cx + 300.0, cy - 150.0, 40.0, 10.0).roll += 25.0;
    for k in 1..=9 {
        let a = (k as f32 * 40.0).to_radians();
        let r = 150.0 + 60.0 * k as f32;
        let yaw = b.rand() * 360.0;
        b.ground(&format!("crashed_satellite_brokenpiece{k}"), cx + a.cos() * r, cy + a.sin() * r * 0.6, yaw, 3.0);
    }
    // An abandoned truck on the left, below the kicker line.
    b.ground("vehicle_uaz_winter_destroy", X0 + 27000.0, -4300.0, 200.0, 20.0);
    // Fallen trees and stumps.
    for k in 0..14 {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let x = X0 + 1500.0 + (LENGTH - 4000.0) * b.rand();
        let y = side * (3500.0 + 3000.0 * b.rand());
        let yaw = b.rand() * 360.0;
        b.ground("snow_fallen_tree_1", x, y, yaw, 30.0);
    }
    for k in 0..30 {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let x = X0 + (LENGTH - 1000.0) * b.rand();
        let y = side * (2700.0 + 3800.0 * b.rand());
        let yaw = b.rand() * 360.0;
        b.upright("foliage_tree_pine_snow_stump", x, y, yaw, 6.0);
    }
}

/// Debris scattered round a wreck.
fn ground_scatter_around(b: &mut Builder, x: f32, y: f32, r: f32, n: usize) {
    const BITS: [&str; 5] = ["snow_chunk_01", "snow_chunk_04", "vehicle_bmp_d_piece01", "vehicle_bmp_d_piece03", "rock_snow1"];
    for _ in 0..n {
        let a = b.rand() * std::f32::consts::TAU;
        let d = r * b.rand().sqrt();
        let model = BITS[(b.rand() * BITS.len() as f32) as usize % BITS.len()];
        let yaw = b.rand() * 360.0;
        b.ground(model, x + a.cos() * d, y + a.sin() * d, yaw, 2.0);
    }
}

/// Helicopters: a TV helicopter over the halfpipe filming up it, a gunship
/// over the face, a Pave Low over the finish.
fn sky(b: &mut Builder) {
    b.group = "Sky";
    let s = PIPE.0 + 6500.0;
    let tv = b.at("vehicle_little_bird_armed", [X0 + s, -2100.0, profile(s) + 1900.0], 170.0);
    tv.pitch = -6.0;
    tv.roll = 10.0;
    let gunship = b.at("vehicle_cobra_helicopter_fly", [X0 + 11000.0, 5600.0, profile(11000.0) + 2600.0], 200.0);
    gunship.pitch = 8.0;
    gunship.roll = -14.0;
    let pave = b.at("vehicle_pavelow", [X0 + LENGTH + 2500.0, -3800.0, profile(LENGTH) + 3200.0], 120.0);
    pave.roll = 6.0;
}

/// The halfpipe's entrance arch, deck lights and deck boards.
fn halfpipe(b: &mut Builder) {
    b.group = "Halfpipe";
    // Over the pipe where it is fully formed; its posts on the decks.
    b.arch(X0 + PIPE.0 + 1600.0, 1480.0, 1250.0, COLOURS[1]);
    let mut s = PIPE.0 + 1800.0;
    let mut k = 0;
    while s < PIPE.1 - 1200.0 {
        for side in [-1.0f32, 1.0] {
            b.upright("me_streetlight_on", X0 + s + if side > 0.0 { 0.0 } else { 900.0 }, side * 2460.0, if side > 0.0 { 270.0 } else { 90.0 }, 8.0);
        }
        // Low boards along the decks' far edge.
        for side in [-1.0f32, 1.0] {
            let (x0, x1) = (X0 + s + 200.0, X0 + s + 1300.0);
            let y = side * 2150.0;
            let foot = height(x0, y).min(height(x1, y));
            let top = height(x0, y).max(height(x1, y)) + 70.0;
            b.banner([x0, y - 4.0, foot - 10.0], [x1, y + 4.0, top], COLOURS[(k + if side > 0.0 { 2 } else { 0 }) % COLOURS.len()]);
        }
        s += 1800.0;
        k += 1;
    }
}

/// The finish arch, the base camp past it and barriers closing the run.
fn finish(b: &mut Builder) {
    b.group = "Finish";
    b.arch(X0 + 55700.0, 1320.0, 520.0, COLOURS[2]);
    b.upright("me_streetlightdual_on", X0 + 55760.0, 2540.0, 270.0, 10.0);
    b.upright("me_streetlightdual_on", X0 + 55760.0, -2540.0, 90.0, 10.0);
    // The camp on the flat past the runout's climb.
    let x0 = X0 + 58300.0;
    b.container([x0, 900.0], [x0 + 600.0, 1160.0], 2, 2);
    b.container([x0 + 700.0, 950.0], [x0 + 1300.0, 1210.0], 1, 1);
    b.container([x0 + 200.0, -1200.0], [x0 + 800.0, -940.0], 3, 1);
    let roof = corners_low([x0, 900.0], [x0 + 600.0, 1160.0]) - 12.0 + 520.0;
    b.icicles([x0 + 10.0, 898.0], [x0 + 590.0, 898.0], roof - 22.0);
    b.at("me_satellitedish", [x0 + 300.0, 1030.0, roof], 230.0);
    b.at("com_square_flag", [x0 + 560.0, 1120.0, roof], 0.0);
    b.ground("vehicle_mack_truck_short_snow_destructible", x0 + 1000.0, -1150.0, 95.0, 4.0);
    b.ground("vehicle_uaz_winter_destructible", x0 + 1400.0, 1300.0, 250.0, 4.0);
    b.ground("snowcat", x0 + 300.0, -1350.0, 180.0, 4.0);
    b.ground("tent_snow_1", x0 + 1250.0, 1350.0, 0.0, 6.0);
    b.ground("com_propane_tank02", x0 + 1300.0, -1350.0, 0.0, 4.0);
    for k in 0..3 {
        b.ground("vehicle_snowmobile_static", x0 - 100.0 + 150.0 * k as f32, -900.0 + 30.0 * k as f32, 300.0, 2.0);
    }
    for (x, y, model) in [
        (x0 - 150.0, 1200.0, "com_barrel_fire"),
        (x0 + 700.0, -820.0, "com_barrel_fire"),
        (x0 + 650.0, 830.0, "machinery_generator"),
        (x0 + 900.0, 860.0, "ch_crate64x64_snow"),
        (x0 + 960.0, 830.0, "ch_crate32x48_snow"),
        (x0 + 860.0, 800.0, "com_plasticcase_green_big_snow"),
        (x0 + 1100.0, 820.0, "com_pallet_2_snow"),
        (x0 + 1100.0, 820.0, "com_barrel_blue_rust_snow"),
        (x0 + 500.0, -800.0, "utility_wooden_spool"),
        (x0 + 1500.0, -900.0, "com_barrel_tan_snow"),
    ] {
        let yaw = b.rand() * 360.0;
        b.upright(model, x, y, yaw, 1.0);
    }
    b.upright("com_floodlight_on", x0 - 200.0, 800.0, 200.0, 2.0);
    b.upright("com_floodlight_on", x0 - 200.0, -800.0, 160.0, 2.0);
    b.upright("bc_military_comm_tower", X0 + LENGTH - 250.0, 1600.0, 0.0, 20.0);
    // Barriers closing the run.
    let mut y = -1500.0;
    while y < 1500.0 {
        let yaw = 90.0 + (b.rand() - 0.5) * 8.0;
        b.upright("snow_barrier_tall_1", X0 + LENGTH - 160.0, y, yaw, 6.0);
        y += 90.0;
    }
    ground_scatter(b, x0 - 300.0, X0 + LENGTH - 300.0, 750.0, 1450.0, 30);
}

/// Cliffhanger's distant mountains, round the course's far end and sides.
/// Each model's face is its +x side, the rest of it stretching back along
/// -x from its origin; turned to face the course and scaled up to stand
/// over a run this size.
fn backdrop(b: &mut Builder) {
    b.group = "Backdrop";
    let end = profile(LENGTH);
    // Past the finish: a peak standing higher than the start.
    b.at("cont_bg_mount03", [X0 + LENGTH + 20000.0, 0.0, end - 4000.0], 180.0).scale = 3.0;
    // Ranges either side.
    let s = LENGTH * 0.65;
    b.at("cont_bg_mount02", [X0 + s, 24000.0, profile(s) - 2500.0], 270.0).scale = 2.0;
    let s = LENGTH * 0.35;
    b.at("cont_bg_mount01", [X0 + s, -22000.0, profile(s) - 3000.0], 90.0).scale = 2.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing solid on the run between the start gate and the finish camp:
    /// only drawn-only blocks and the sky's helicopters stand over it.
    #[test]
    fn the_riding_line_stays_clear() {
        let d = dressing();
        let on_run = |x: f32, y: f32| (700.0..58000.0).contains(&(x - X0)) && y.abs() < HALF_WIDTH - 80.0;
        for block in d.blocks.iter().filter(|b| !b.ghost) {
            let (x, y) = ((block.min[0] + block.max[0]) * 0.5, (block.min[1] + block.max[1]) * 0.5);
            assert!(!on_run(x, y), "solid block on the run at ({x}, {y}): {}", block.look);
        }
        for prop in d.props.iter().filter(|p| p.group != "Sky") {
            assert!(!on_run(prop.origin[0], prop.origin[1]), "{} on the run at {:?}", prop.model, prop.origin);
        }
    }
}

//! Origins' trials, by which a staff is finished: two for each, then its orb
//! is woken in the crypt and sent through the rings there, and the staff
//! takes in the souls of twenty on its plinth.

use super::plan::{FIRST_RELAY, LAST_RELAY, RELAYS, Trials};
use super::secrets::Heard;
use super::staffs::{Element, STAFFS};
use super::*;

/// How many the fire wants, and a staff.
const GIVEN: u32 = 32;
const SOULS: u8 = 20;
const SOULS_FROM: f32 = 3_000.0;
const FLAME_MS: i32 = 6_000;
const TORCH_MS: i32 = 15_000;
const TORCHES_LAST_MS: i32 = 30_000;
const CHORD_MS: i32 = 4_000;
const TILES_MS: i32 = 2_000;
/// An orb's way to the crypt, and back to its plinth.
const LEAVES_MS: i32 = 3_000;
const RETURNS_MS: i32 = 9_000;
/// Degrees each second.
const TURNS: f32 = 180.0;
/// The ring over the wind's chamber begins that far out, and above it.
const RING: f32 = 60.0;
const RINGS_UP: f32 = 471.0;

const GLOWS: u8 = 83;
const TORCH: u8 = 88;
const SMOKE: u8 = 87;
const CHARGE: u8 = 90;
const ORBS: u8 = 103;
const STONE: u8 = 107;
const NOTE: u8 = 108;
const SPARKS: u8 = 109;

const CHORDS: [[&str; 3]; 3] = [["a", "c", "e"], ["e", "g", "b"], ["d", "f", "a"]];
/// What the ice's digits say for each tile; one in three is never lit.
const DIGITS: [[i8; 3]; 12] = [
    [-1, 0, -1],
    [-1, 1, -1],
    [-1, 2, -1],
    [1, -1, 0],
    [1, -1, 1],
    [1, -1, 2],
    [2, -1, 0],
    [2, -1, 1],
    [2, -1, 2],
    [1, 0, 0],
    [1, 0, 1],
    [1, 0, 2],
];
/// The quarter all rings must stand in for each orb.
const WAYS: [i32; 4] = [2, 3, 1, 0];
/// What Samantha says after the first trial, the second, and at the end.
const PRAISE: [[&str; 3]; 4] = [
    [
        "vox_sam_fire_puz_solve_0",
        "vox_sam_fire_puz_solve_1",
        "vox_sam_fire_puz_solve_2",
    ],
    [
        "vox_sam_wind_puz_solve_1",
        "vox_sam_wind_puz_solve_0",
        "vox_sam_wind_puz_solve_2",
    ],
    [
        "vox_sam_lightning_puz_solve_0",
        "vox_sam_lightning_puz_solve_1",
        "vox_sam_lightning_puz_solve_2",
    ],
    [
        "vox_sam_ice_puz_solve_0",
        "vox_sam_ice_puz_solve_1",
        "vox_sam_ice_puz_solve_2",
    ],
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    #[default]
    First,
    Second,
    /// Its orb is in the crypt; awake; on its way back; on its plinth.
    Orb,
    Lit,
    Rises,
    Open,
    Done,
}

/// Something turned by quarters: how far it is to be, and is, in degrees.
#[derive(Clone, Copy, Debug, Default)]
struct Turned {
    quarters: i32,
    now: f32,
}

impl Turned {
    const fn at(quarters: i32) -> Self {
        Self {
            quarters,
            now: quarters as f32 * 90.0,
        }
    }

    const fn quarter(self) -> i32 {
        self.quarters.rem_euclid(4)
    }

    /// Goes on turning; whether it moved.
    fn goes_on(&mut self) -> bool {
        let to = self.quarters as f32 * 90.0;
        let step = TURNS * crate::MATCH_TICK_MS as f32 / 1_000.0;
        let was = self.now;
        self.now += (to - self.now).clamp(-step, step);
        was != self.now
    }
}

/// What a staff did: shot that way from there, or came down there.
#[derive(Clone, Copy, Debug)]
enum Did {
    Shot([f32; 3], [f32; 3]),
    Landed([f32; 3]),
}

#[derive(Clone, Copy, Debug)]
struct Tiled {
    tile: usize,
    place: usize,
    turned: Turned,
}

impl Tiled {
    /// Turned to its picture, it is still to be found.
    const fn waits(self) -> bool {
        self.turned.quarters != 0
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct TrialHost {
    did: Vec<(Element, Did)>,
    stage: [Stage; 4],
    since_ms: [i32; 4],
    rings: Vec<Turned>,
    discs: Vec<Turned>,
    relays: Vec<Turned>,
    sparks: Vec<Option<u32>>,
    /// Each wind's light, which way it blows, and whether that is right.
    smokes: Vec<(u32, bool)>,
    notes: Vec<(usize, u32)>,
    chord: usize,
    rings_until_ms: i32,
    /// Those who wait for the fire, and how many it had.
    wait: Vec<[f32; 3]>,
    given: u32,
    flame: Option<(u32, i32)>,
    /// The number of each group that counts.
    numbers: Vec<usize>,
    /// Lit torches, and until when.
    torches: Vec<(usize, u32, i32)>,
    tiles: Vec<Tiled>,
    value: Option<u8>,
    tiles_wait_ms: i32,
    /// The stones above ground, and whether each is frozen.
    stones: Vec<(usize, u32, Option<u32>)>,
    orbs: [Option<(u32, Option<u32>)>; 4],
    souls: [u8; 4],
    charge: [Option<u32>; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrialUse {
    Lever(usize),
    Relay(usize),
    Rest(usize),
    Take(usize),
}

impl TrialUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Lever(_) => 63,
            Self::Relay(_) => 64,
            Self::Rest(_) => 65,
            Self::Take(_) => 66,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.trials = TrialHost::default();
    let Some(t) = &map.second.trials else {
        return;
    };
    let mut roll = |n: usize| world.combat_rng_mut().next_index(n.max(1));
    let mut host = TrialHost {
        // None is right at first.
        rings: t
            .rings
            .iter()
            .map(|(_, home)| Turned::at(i32::from(*home) + 1 + roll(3) as i32))
            .collect(),
        relays: RELAYS.iter().map(|r| Turned::at(i32::from(r.3))).collect(),
        sparks: vec![None; t.relays.len()],
        numbers: t.numbers.iter().map(|group| roll(group.len())).collect(),
        ..TrialHost::default()
    };
    host.discs = vec![Turned::default(); t.discs.len()];
    let mut left: Vec<usize> = (0..t.tiles.len()).collect();
    for place in 0..t.places.len().min(t.tiles.len()) {
        host.tiles.push(Tiled {
            tile: left.remove(roll(left.len())),
            place,
            turned: Turned::at(2),
        });
    }
    for tile in left {
        let piece = &t.tiles[tile].piece;
        place(world, piece, sunk(piece), piece.angles);
        solid(world, piece, false);
    }
    for tiled in &host.tiles {
        shows_tile(world, t, tiled);
    }
    for (piece, ..) in t.numbers.iter().flatten() {
        place(world, piece, sunk(piece), piece.angles);
        solid(world, piece, false);
    }
    for (i, turned) in host.rings.iter().enumerate() {
        turns(world, &t.rings[i].0, 1, turned.now);
    }
    for (piece, turned) in t.relays.iter().zip(&host.relays) {
        turns(world, piece, 0, turned.now);
    }
    mixes_discs(world, &mut host);
    asks_for(world, t, &mut host);
    z.host.trials = host;
}

fn turns(world: &mut FrameWorld, piece: &Piece, axis: usize, by: f32) {
    let mut angles = piece.angles;
    angles[axis] = if axis == 2 { angles[axis] + by } else { by };
    place(world, piece, piece.origin, angles);
}

fn shows_tile(world: &mut FrameWorld, t: &Trials, tiled: &Tiled) {
    let piece = &t.tiles[tiled.tile].piece;
    let mut angles = piece.angles;
    angles[2] += tiled.turned.now;
    place(world, piece, t.places[tiled.place], angles);
}

/// The rings in the crypt stand anyhow, neighbours never alike.
fn mixes_discs(world: &mut FrameWorld, host: &mut TrialHost) {
    let mut before = 0;
    for disc in &mut host.discs {
        let to = before + 1 + world.combat_rng_mut().next_index(2) as i32;
        disc.quarters += (to - disc.quarters).rem_euclid(4);
        before = disc.quarter();
    }
}

/// Shows the number of a tile still to be found.
fn asks_for(world: &mut FrameWorld, t: &Trials, host: &mut TrialHost) {
    let waits: Vec<usize> = host
        .tiles
        .iter()
        .filter(|tiled| tiled.waits())
        .map(|tiled| tiled.tile)
        .collect();
    let first = host.stage[3] == Stage::First && !waits.is_empty();
    host.value =
        first.then(|| t.tiles[waits[world.combat_rng_mut().next_index(waits.len())]].value);
    for (piece, digit, says) in &t.digits {
        let value = host.value.and_then(|v| DIGITS.get(usize::from(v)));
        let shown = value.is_some_and(|all| all.get(*digit) == Some(says));
        let at = if shown { piece.origin } else { sunk(piece) };
        place(world, piece, at, piece.angles);
        solid(world, piece, false);
    }
}

/// A staff was shot or what it threw came down.
pub(super) fn shot(host: &mut TrialHost, what: Element, from: [f32; 3], dir: [f32; 3]) {
    if host.did.len() < 32 {
        host.did.push((what, Did::Shot(from, dir)));
    }
}

pub(super) fn landed(host: &mut TrialHost, what: Element, at: [f32; 3]) {
    if host.did.len() < 32 {
        host.did.push((what, Did::Landed(at)));
    }
}

/// Somebody fell: to the fire, or to a staff on its plinth.
pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) {
    let map = Arc::clone(&z.map);
    let Some(t) = &map.second.trials else {
        return;
    };
    let host = &mut z.host.trials;
    let altar = t.altars.first().filter(|a| a.over.holds(at));
    if altar.is_some() && host.stage[0] == Stage::First && host.wait.len() < 15 {
        host.wait.push(at);
    }
    let rests = z.host.staffs.rests;
    let near = (0..4)
        .filter(|i| rests[*i])
        .map(|i| (i, flat(t.chargers[i].0, at)))
        .filter(|(_, off)| *off < SOULS_FROM)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = near {
        host.souls[i] = host.souls[i].saturating_add(1);
        z.host.staffs.souls.push((i, at));
        diag::info!(Sim, "zombies: {} has {} souls", STAFFS[i], host.souls[i]);
    }
}

pub(super) fn offers(
    world: &FrameWorld,
    z: &Zombies,
    id: ClientId,
) -> Vec<([f32; 3], f32, TrialUse)> {
    let Some(t) = &z.map.second.trials else {
        return Vec::new();
    };
    let host = &z.host.trials;
    let mut out = Vec::new();
    let still = host.discs.iter().all(|d| d.now == d.quarters as f32 * 90.0);
    if still && !host.stage.contains(&Stage::Rises) {
        for (i, (_, lever)) in t.discs.iter().enumerate() {
            let [x, y, up] = lever.origin;
            out.push(([x, y, up + 40.0], 100.0, TrialUse::Lever(i)));
        }
    }
    if host.stage[2] == Stage::Second {
        for (i, relay) in t.relays.iter().enumerate() {
            out.push((relay.origin, 70.0, TrialUse::Relay(i)));
        }
    }
    let mine = staffs::carried(world, id);
    for (i, (at, _)) in t.chargers.iter().enumerate() {
        let at = [at[0], at[1], at[2] - 30.0];
        if z.host.staffs.rests[i] {
            if host.stage[i] == Stage::Done && mine.is_none() {
                out.push((at, 120.0, TrialUse::Take(i)));
            }
        } else if host.stage[i] >= Stage::Open && mine == Some(STAFFS[i]) {
            out.push((at, 120.0, TrialUse::Rest(i)));
        }
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: TrialUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(t) = &map.second.trials else {
        return;
    };
    match what {
        TrialUse::Lever(i) => {
            let (disc, lever) = &t.discs[i];
            play(world, tick, "zmb_crypt_lever", 2046, lever.origin);
            play(world, tick, "zmb_crypt_disc_turn", 2046, disc.origin);
            let sparks = "env/electrical/fx_elec_wire_spark_burst";
            effect(world, tick, sparks, lever.origin);
            z.host.trials.discs[i].quarters -= 1;
        }
        TrialUse::Relay(i) => {
            play(
                world,
                tick,
                "zmb_squest_elec_switch",
                2046,
                t.relays[i].origin,
            );
            z.host.trials.relays[i].quarters += 1;
        }
        TrialUse::Rest(i) => {
            staffs::rests(world, tick, z, id, i);
            portals::makes_room(z, i, now);
            let at = t.chargers[i].0;
            play(world, tick, "zmb_squest_charge_place_staff", 2046, at);
            diag::info!(Sim, "zombies: {} rests on its plinth", STAFFS[i]);
        }
        TrialUse::Take(i) => {
            z.host.staffs.rests[i] = false;
            staffs::hand(world, tick, z, id, STAFFS[i]);
        }
    }
}

/// Testing: whatever is furthest behind is a step on.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let Some(least) = z.host.trials.stage.iter().min().copied() else {
        return;
    };
    for i in 0..4 {
        if z.host.trials.stage[i] != least {
            continue;
        }
        match least {
            Stage::First | Stage::Second => solves(world, tick, z, i, now),
            Stage::Orb => wakes(world, tick, z, i, now),
            Stage::Lit => {
                z.host.trials.stage[i] = Stage::Rises;
                z.host.trials.since_ms[i] = now;
            }
            Stage::Open if z.host.staffs.rests[i] => z.host.trials.souls[i] = SOULS,
            _ => {}
        }
    }
}

fn says(world: &mut FrameWorld, tick: Tick, z: &Zombies, i: usize, n: usize) {
    let at = z.map.starts.first().map_or([0.0; 3], |s| s.0);
    play(world, tick, PRAISE[i][n], 2046, at);
}

/// One of the two trials of staff `i` is passed.
fn solves(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(t) = &map.second.trials else {
        return;
    };
    let first = z.host.trials.stage[i] == Stage::First;
    let at = z.map.starts.first().map_or([0.0; 3], |s| s.0);
    let sound = if first {
        "zmb_squest_step1_finished"
    } else {
        "zmb_squest_step2_finished"
    };
    play(world, tick, sound, 2046, at);
    says(world, tick, z, i, usize::from(!first));
    diag::info!(
        Sim,
        "zombies: {} trial of {} passed",
        if first { "first" } else { "second" },
        STAFFS[i]
    );
    let mut host = std::mem::take(&mut z.host.trials);
    host.stage[i] = if first { Stage::Second } else { Stage::Orb };
    host.since_ms[i] = now;
    match (i, first) {
        (0, true) => {
            let altars = t.altars.iter().flat_map(|a| &a.torches);
            for at in altars {
                let light = staffs::stands(world, TORCH, *at, 0.0, now);
                let until = now + TORCHES_LAST_MS;
                host.torches.push((usize::MAX, light, until));
                play(world, tick, "zmb_squest_fire_torch_ignite", 2046, *at);
            }
            for (group, which) in t.numbers.iter().zip(&host.numbers) {
                if let Some((piece, _)) = group.get(*which) {
                    place(world, piece, piece.origin, piece.angles);
                }
            }
        }
        (0, false) => {
            for (_, light, _) in host.torches.drain(..) {
                crate::creatures::take_away(world, light);
            }
            for (n, at) in t.torches.iter().enumerate() {
                let light = staffs::stands(world, TORCH, *at, 0.0, now);
                host.torches.push((n, light, now + TORCHES_LAST_MS));
            }
        }
        (1, true) => {
            let at = t.rings.first().map_or([0.0; 3], |r| r.0.origin);
            let up = [at[0], at[1], at[2] + RINGS_UP];
            play(world, tick, "zmb_squest_wind_ring_disappear", 2046, up);
            for (ring, home) in host.rings.iter_mut().zip(&t.rings) {
                ring.quarters += (i32::from(home.1) - ring.quarters).rem_euclid(4) + 4;
            }
            for smoke in &t.smokes {
                let light = staffs::stands(world, SMOKE, smoke.at, 240.0, now);
                host.smokes.push((light, false));
            }
        }
        (1, false) => {
            for (light, _) in host.smokes.drain(..) {
                crate::creatures::take_away(world, light);
            }
        }
        (2, true) => hushes(world, &mut host),
        (2, false) => {
            for light in host.sparks.iter_mut().filter_map(Option::take) {
                crate::creatures::take_away(world, light);
            }
        }
        (3, true) => {
            for tiled in &mut host.tiles {
                tiled.turned.quarters = 0;
            }
            asks_for(world, t, &mut host);
            for (n, (at, yaw)) in t.stones.iter().enumerate() {
                let body = staffs::stands(world, STONE, *at, *yaw, now);
                effect(world, tick, "maps/zombie_tomb/fx_tomb_shovel_dig", *at);
                host.stones.push((n, body, None));
            }
        }
        _ => {
            for (_, body, ice) in host.stones.drain(..) {
                crate::creatures::take_away(world, body);
                if let Some(ice) = ice {
                    crate::creatures::take_away(world, ice);
                }
            }
        }
    }
    if !first {
        let from = t.orbs[i].1;
        let body = staffs::stands(world, ORBS + i as u8, from, 0.0, now);
        host.orbs[i] = Some((body, None));
        play(world, tick, "zmb_squest_crystal_leave", 2046, from);
    }
    z.host.trials = host;
}

/// The orb in the crypt was hit with its own.
fn wakes(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let (Some(t), Some((body, _))) = (&map.second.trials, z.host.trials.orbs[i]) else {
        return;
    };
    let at = t.orbs[i].0;
    let glow = staffs::stands(world, GLOWS + i as u8, at, 0.0, now);
    z.host.trials.orbs[i] = Some((body, Some(glow)));
    z.host.trials.stage[i] = Stage::Lit;
    play(world, tick, "zmb_squest_crystal_charge", 2046, at);
    diag::info!(Sim, "zombies: the orb of {} wakes", STAFFS[i]);
}

fn hushes(world: &mut FrameWorld, host: &mut TrialHost) {
    for (_, light) in host.notes.drain(..) {
        crate::creatures::take_away(world, light);
    }
}

fn box_around(at: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (
        std::array::from_fn(|a| at[a] + lo[a]),
        std::array::from_fn(|a| at[a] + hi[a]),
    )
}

/// Which of the wind's rings a shot goes into.
fn ring_hit(middle: [f32; 3], from: [f32; 3], dir: [f32; 3]) -> Option<usize> {
    let share = (middle[2] + RINGS_UP - from[2]) / dir[2];
    if dir[2] < 0.05 || share < 0.0 {
        return None;
    }
    let off = (from[0] + dir[0] * share - middle[0]).hypot(from[1] + dir[1] * share - middle[1]);
    let ring = (off / RING) as usize;
    (1..=4).contains(&ring).then(|| ring - 1)
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    heard: &[(String, Heard)],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(t) = &map.second.trials else {
        return;
    };
    let mut passed = [false; 4];
    let mut host = std::mem::take(&mut z.host.trials);
    let stage = host.stage;
    for (what, did) in std::mem::take(&mut host.did) {
        let i = what as usize;
        match (what, did, stage[i]) {
            (_, Did::Shot(from, dir), Stage::Orb) if now - host.since_ms[i] > LEAVES_MS => {
                let orb = box_around(t.orbs[i].0, [-16.0; 3], [16.0; 3]);
                if secrets::enters(from, dir, orb).is_some() {
                    z.host.trials = host;
                    wakes(world, tick, z, i, now);
                    host = std::mem::take(&mut z.host.trials);
                }
            }
            (_, Did::Landed(at), Stage::Orb) if now - host.since_ms[i] > LEAVES_MS => {
                if dist2(at, t.orbs[i].0) < 48.0 * 48.0 {
                    z.host.trials = host;
                    wakes(world, tick, z, i, now);
                    host = std::mem::take(&mut z.host.trials);
                }
            }
            (Element::Fire, Did::Landed(at), _) => burns(world, tick, t, &mut host, at, now),
            (Element::Lightning, Did::Landed(at), Stage::First) => {
                sounds(world, tick, t, &mut host, at, now);
            }
            (Element::Air, Did::Shot(from, dir), Stage::First) => {
                let middle = t.rings.first().map(|r| r.0.origin);
                let hit = middle
                    .filter(|m| flat(*m, from) < 800.0)
                    .and_then(|m| ring_hit(m, from, dir));
                if let Some((ring, m)) = hit.zip(middle) {
                    host.rings[ring].quarters += 1;
                    let up = [m[0], m[1], m[2] + RINGS_UP];
                    play(world, tick, "zmb_squest_wind_ring_turn", 2046, up);
                }
            }
            (Element::Air, Did::Shot(from, dir), Stage::Second) => {
                for (smoke, now_blows) in t.smokes.iter().zip(&mut host.smokes) {
                    let hit = smoke
                        .over
                        .bounds
                        .and_then(|b| secrets::enters(from, dir, b));
                    if hit.is_none_or(|far| far > 1_000.0) {
                        continue;
                    }
                    let to: [f32; 3] = std::array::from_fn(|a| t.smoke_to[a] - smoke.at[a]);
                    let far = math_iw4::vec3_length(to).max(1.0);
                    let along: f32 = (0..3).map(|a| to[a] / far * dir[a]).sum();
                    now_blows.1 = along > smoke.within.to_radians().cos();
                    let way = [smoke.at[0] + dir[0], smoke.at[1] + dir[1], smoke.at[2]];
                    crate::creatures::faces(world, now_blows.0, way);
                    diag::info!(Sim, "zombies: a wind blows, right {}", now_blows.1);
                }
            }
            (Element::Ice, Did::Shot(from, dir), Stage::First) if now >= host.tiles_wait_ms => {
                tiles(world, tick, t, &mut host, (from, dir), now);
            }
            (Element::Ice, Did::Shot(from, dir), Stage::Second) => {
                for (n, _, ice) in host.stones.iter_mut().filter(|s| s.2.is_none()) {
                    let at = t.stones[*n].0;
                    let stone = box_around(at, [-30.0, -30.0, -20.0], [30.0, 30.0, 60.0]);
                    if secrets::enters(from, dir, stone).is_some_and(|far| far < 1_500.0) {
                        play(world, tick, "zmb_squest_ice_stone_freeze", 2046, at);
                        *ice = Some(staffs::stands(world, GLOWS + 3, at, 0.0, now));
                    }
                }
            }
            _ => {}
        }
    }
    if stage[3] == Stage::Second {
        breaks(world, tick, t, &mut host, heard);
        passed[3] = host.stones.is_empty();
    } else {
        passed[3] = stage[3] == Stage::First && host.tiles.iter().all(|tiled| !tiled.waits());
    }
    passed[0] = match stage[0] {
        Stage::First => host.given >= GIVEN,
        Stage::Second => {
            let lit = |torch: usize| host.torches.iter().any(|l| l.0 == torch);
            let mut all = t.numbers.iter().zip(&host.numbers);
            all.all(|(group, which)| group.get(*which).is_none_or(|(_, torch)| lit(*torch)))
        }
        _ => false,
    };
    passed[1] = match stage[1] {
        Stage::First => {
            let mut all = host.rings.iter().zip(&t.rings);
            all.all(|(ring, home)| ring.quarter() == i32::from(home.1))
        }
        Stage::Second => host.smokes.iter().all(|s| s.1),
        _ => false,
    };
    passed[2] = match stage[2] {
        Stage::First => chords(world, &mut host, now),
        Stage::Second => leads(world, t, &mut host, now),
        _ => false,
    };
    gives(world, tick, t, &mut host, now);
    moves(world, tick, t, &mut host);
    z.host.trials = host;
    for (i, passed) in passed.into_iter().enumerate() {
        if passed {
            solves(world, tick, z, i, now);
        }
    }
    for i in 0..4 {
        travels(world, tick, z, t, i, now);
    }
}

/// The staff of fire's: on the altar and at the church's torches.
fn burns(
    world: &mut FrameWorld,
    tick: Tick,
    t: &Trials,
    host: &mut TrialHost,
    at: [f32; 3],
    now: i32,
) {
    if host.stage[0] == Stage::First {
        let over = t.altars.first().filter(|a| {
            a.over.bounds.is_some_and(|(lo, hi)| {
                (0..3).all(|k| at[k] > lo[k] - 24.0 && at[k] < hi[k] + 24.0)
            })
        });
        if let Some(altar) = over.filter(|_| host.flame.is_none()) {
            let light = staffs::stands(world, TORCH, altar.fire, 0.0, now);
            host.flame = Some((light, now + FLAME_MS));
            play(
                world,
                tick,
                "zmb_squest_fire_torch_ignite",
                2046,
                altar.fire,
            );
        }
    }
    if host.stage[0] != Stage::Second {
        return;
    }
    for (n, torch) in t.torches.iter().enumerate() {
        if dist2(*torch, at) > 64.0 * 64.0 {
            continue;
        }
        if let Some(lit) = host.torches.iter_mut().find(|l| l.0 == n) {
            lit.2 = now + TORCH_MS;
            continue;
        }
        let light = staffs::stands(world, TORCH, *torch, 0.0, now);
        host.torches.push((n, light, now + TORCH_MS));
        play(world, tick, "zmb_squest_fire_torch_ignite", 2046, *torch);
        diag::info!(Sim, "zombies: torch {n} is lit");
    }
}

/// The fire takes who waits for it; torches go out.
fn gives(world: &mut FrameWorld, tick: Tick, t: &Trials, host: &mut TrialHost, now: i32) {
    if let Some((light, until)) = host.flame {
        for at in std::mem::take(&mut host.wait) {
            effect(
                world,
                tick,
                "maps/zombie_tomb/fx_tomb_puzzle_fire_exp_ash",
                at,
            );
            play(world, tick, "zmb_squest_fire_zombie_ash", 2046, at);
            host.given += 1;
            diag::info!(Sim, "zombies: the fire has {} of {GIVEN}", host.given);
        }
        if now >= until {
            crate::creatures::take_away(world, light);
            host.flame = None;
        }
    }
    host.torches.retain(|(n, light, until)| {
        if now >= *until {
            crate::creatures::take_away(world, *light);
            if let Some(at) = t.torches.get(*n) {
                play(world, tick, "zmb_squest_fire_torch_out", 2046, *at);
            }
        }
        now < *until
    });
}

/// A bolt on the organ's keys.
fn sounds(
    world: &mut FrameWorld,
    tick: Tick,
    t: &Trials,
    host: &mut TrialHost,
    at: [f32; 3],
    now: i32,
) {
    if now < host.rings_until_ms {
        return;
    }
    let near = t.keys.iter().enumerate();
    let near = near
        .map(|(n, (_, key))| (n, dist2(*key, at)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((key, _)) = near.filter(|(_, off)| *off < 30.0 * 30.0) else {
        return;
    };
    if host.notes.len() >= 3 {
        hushes(world, host);
    }
    if host.notes.iter().any(|(n, _)| *n == key) {
        return;
    }
    let (note, at) = &t.keys[key];
    play(world, tick, &format!("zmb_kbd_{note}"), 2046, *at);
    host.notes
        .push((key, staffs::stands(world, NOTE, *at, 0.0, now)));
    let chord = CHORDS[host.chord.min(2)];
    let right = |(n, _): &(usize, u32)| chord.contains(&t.keys[*n].0.as_str());
    diag::info!(Sim, "zombies: the organ plays {note}");
    if host.notes.len() == 3 && host.notes.iter().all(right) {
        host.chord += 1;
        host.rings_until_ms = now + CHORD_MS;
        diag::info!(Sim, "zombies: chord {} is right", host.chord);
    }
}

/// A right chord rings out; whether all three have.
fn chords(world: &mut FrameWorld, host: &mut TrialHost, now: i32) -> bool {
    if host.rings_until_ms != 0 && now >= host.rings_until_ms {
        host.rings_until_ms = 0;
        hushes(world, host);
        return host.chord >= CHORDS.len();
    }
    false
}

/// How far the lightning is led by boxes that stand so, and whether all the
/// way.
fn led(quarters: &[i32]) -> (Vec<usize>, bool) {
    let mut been = vec![FIRST_RELAY];
    loop {
        let here = been[been.len() - 1];
        let (_, leads, next, _) = RELAYS[here];
        if quarters.get(here) != Some(&(leads as i32)) {
            return (been, false);
        }
        match next {
            Some(next) if !been.contains(&next) => been.push(next),
            _ => return (been, here == LAST_RELAY),
        }
    }
}

/// Sparks show where the lightning is stuck.
fn leads(world: &mut FrameWorld, t: &Trials, host: &mut TrialHost, now: i32) -> bool {
    let quarters: Vec<i32> = host.relays.iter().map(|r| r.quarter()).collect();
    let (been, whole) = led(&quarters);
    let stuck = been[been.len() - 1];
    for (i, light) in host.sparks.iter_mut().enumerate() {
        match (*light, i == stuck) {
            (None, true) => {
                let at = t.relays[i].origin;
                *light = Some(staffs::stands(world, SPARKS, at, 0.0, now));
            }
            (Some(was), false) => {
                crate::creatures::take_away(world, was);
                *light = None;
            }
            _ => {}
        }
    }
    whole
}

/// The staff of ice's first: the tile whose number it shows.
fn tiles(
    world: &mut FrameWorld,
    tick: Tick,
    t: &Trials,
    host: &mut TrialHost,
    (from, dir): ([f32; 3], [f32; 3]),
    now: i32,
) {
    let gem = box_around(t.ice_gem, [-31.0; 3], [31.0; 3]);
    if secrets::enters(from, dir, gem).is_some_and(|far| far < 1_500.0) {
        host.tiles_wait_ms = now + 500;
        asks_for(world, t, host);
        return;
    }
    let hit = host.tiles.iter().enumerate().filter_map(|(n, tiled)| {
        let Tiled { tile, place, .. } = *tiled;
        let (lo, hi) = t.tiles[tile].over.bounds?;
        let home = t.tiles[tile].piece.origin;
        let off: [f32; 3] = std::array::from_fn(|a| t.places[place][a] - home[a]);
        let here = (
            std::array::from_fn(|a| lo[a] + off[a]),
            std::array::from_fn(|a| hi[a] + off[a]),
        );
        Some((n, secrets::enters(from, dir, here)?))
    });
    let Some((n, _)) = hit
        .filter(|(_, far)| *far < 1_500.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return;
    };
    host.tiles_wait_ms = now + TILES_MS;
    let Tiled { tile, place, .. } = host.tiles[n];
    let right = Some(t.tiles[tile].value) == host.value;
    diag::info!(Sim, "zombies: an ice tile is hit, right {right}");
    play(
        world,
        tick,
        "zmb_squest_ice_tile_flip",
        2046,
        t.places[place],
    );
    if right {
        host.tiles[n].turned.quarters = 0;
    } else {
        for tiled in &mut host.tiles {
            tiled.turned.quarters = 2;
        }
    }
    asks_for(world, t, host);
}

/// A bullet into a frozen stone.
fn breaks(
    world: &mut FrameWorld,
    tick: Tick,
    t: &Trials,
    host: &mut TrialHost,
    heard: &[(String, Heard)],
) {
    let shots = heard.iter().filter(|(name, _)| !name.starts_with("staff_"));
    for (_, what) in shots {
        host.stones.retain(|(n, body, ice)| {
            let at = t.stones[*n].0;
            let stone = box_around(at, [-30.0, -30.0, -20.0], [30.0, 30.0, 60.0]);
            let Some(ice) = ice.filter(|_| secrets::strikes_high(world, what, stone)) else {
                return true;
            };
            crate::creatures::take_away(world, *body);
            crate::creatures::take_away(world, ice);
            effect(
                world,
                tick,
                "maps/zombie_tomb/fx_tomb_puzzle_ice_pipe_burst",
                at,
            );
            play(world, tick, "zmb_squest_ice_stone_shatter", 2046, at);
            diag::info!(Sim, "zombies: a stone breaks");
            false
        });
    }
}

/// All that turns.
fn moves(world: &mut FrameWorld, tick: Tick, t: &Trials, host: &mut TrialHost) {
    for (ring, (piece, _)) in host.rings.iter_mut().zip(&t.rings) {
        if ring.goes_on() {
            turns(world, piece, 1, ring.now);
        }
    }
    for (disc, (piece, _)) in host.discs.iter_mut().zip(&t.discs) {
        if disc.goes_on() {
            turns(world, piece, 1, disc.now);
            if disc.now == disc.quarters as f32 * 90.0 {
                play(world, tick, "zmb_crypt_disc_stop", 2046, piece.origin);
            }
        }
    }
    for (relay, piece) in host.relays.iter_mut().zip(&t.relays) {
        if relay.goes_on() {
            turns(world, piece, 0, relay.now);
        }
    }
    for tiled in &mut host.tiles {
        if tiled.turned.goes_on() {
            shows_tile(world, t, tiled);
        }
    }
}

/// An orb's way down, through the rings, and home; then the staff's souls.
fn travels(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, t: &Trials, i: usize, now: i32) {
    let host = &mut z.host.trials;
    let since = now - host.since_ms[i];
    let (crypt, home) = t.orbs[i];
    let share = |from: i32, lasts: i32| ((since - from) as f32 / lasts as f32).clamp(0.0, 1.0);
    let at = match host.stage[i] {
        Stage::Orb if since <= LEAVES_MS => {
            let up = share(0, LEAVES_MS - 200);
            if up < 1.0 {
                [home[0], home[1], home[2] + 400.0 * up]
            } else {
                crypt
            }
        }
        Stage::Lit => {
            let free = host
                .discs
                .iter()
                .all(|d| d.quarter() == WAYS[i] && d.now == d.quarters as f32 * 90.0);
            if !free || host.stage.contains(&Stage::Rises) {
                return;
            }
            host.stage[i] = Stage::Rises;
            host.since_ms[i] = now;
            play(world, tick, "zmb_squest_crystal_leave", 2046, crypt);
            diag::info!(Sim, "zombies: the orb of {} rises", STAFFS[i]);
            return;
        }
        Stage::Rises if since < RETURNS_MS / 2 => {
            let up = share(0, RETURNS_MS / 2);
            [crypt[0], crypt[1], crypt[2] + 1_400.0 * up * up]
        }
        Stage::Rises => {
            let down = 1.0 - share(RETURNS_MS / 2, RETURNS_MS / 2);
            if down <= 0.0 {
                host.stage[i] = Stage::Open;
                mixes_discs(world, host);
                play(world, tick, "zmb_squest_crystal_arrive", 2046, home);
                diag::info!(Sim, "zombies: {} can be finished", STAFFS[i]);
            }
            [home[0], home[1], home[2] + 700.0 * down * down]
        }
        Stage::Open => {
            gathers(world, tick, z, t, i, now);
            return;
        }
        _ => return,
    };
    if let Some((body, glow)) = host.orbs[i] {
        crate::creatures::moves_to(world, body, at);
        if let Some(glow) = glow {
            crate::creatures::moves_to(world, glow, at);
        }
    }
}

fn gathers(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, t: &Trials, i: usize, now: i32) {
    if !z.host.staffs.rests[i] {
        return;
    }
    let at = t.chargers[i].0;
    let host = &mut z.host.trials;
    if let Some((body, glow)) = host.orbs[i].take() {
        crate::creatures::take_away(world, body);
        if let Some(glow) = glow {
            crate::creatures::take_away(world, glow);
        }
        host.charge[i] = Some(staffs::stands(world, CHARGE, at, 0.0, now));
        host.souls[i] = 0;
    }
    if host.souls[i] < SOULS {
        return;
    }
    host.stage[i] = Stage::Done;
    if let Some(light) = host.charge[i].take() {
        crate::creatures::take_away(world, light);
    }
    staffs::finishes(z, i);
    play(world, tick, "zmb_squest_charge_soul_full", 2046, at);
    says(world, tick, z, i, 2);
    diag::info!(Sim, "zombies: {} is finished", STAFFS[i]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_goes_as_far_as_its_boxes_let_it() {
        let at_first: Vec<i32> = RELAYS.iter().map(|r| i32::from(r.3)).collect();
        assert_eq!(led(&at_first), (vec![FIRST_RELAY], false));
        let right: Vec<i32> = RELAYS.iter().map(|r| r.1 as i32).collect();
        let (been, whole) = led(&right);
        assert!(whole);
        assert_eq!(been.last(), Some(&LAST_RELAY));
    }

    #[test]
    fn a_shot_finds_its_ring() {
        let middle = [0.0, 0.0, -500.0];
        let up = [0.0, 0.0, 1.0];
        assert_eq!(ring_hit(middle, [30.0, 0.0, -400.0], up), None);
        assert_eq!(ring_hit(middle, [70.0, 0.0, -400.0], up), Some(0));
        assert_eq!(ring_hit(middle, [0.0, 290.0, -400.0], up), Some(3));
        assert_eq!(ring_hit(middle, [0.0, 310.0, -400.0], up), None);
        assert_eq!(
            ring_hit(middle, [70.0, 0.0, -400.0], [0.0, 0.0, -1.0]),
            None
        );
    }
}

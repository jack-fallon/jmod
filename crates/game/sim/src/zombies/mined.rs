//! Mined Games: Buried's two towers and the long way round each asks for,
//! Maxis's from the gallows and Richtofen's from the guillotine.

use super::plan::{Gives, Hop, Mined};
use super::*;

/// Of these looks, those of the signs and of their codes are in the order
/// of the map's signs, those of the levers as the map has them.
const GALLOWS: u8 = 125;
const GUILLOTINE: u8 = 126;
const AMPLIFIER: u8 = 127;
const BROKEN: u8 = 128;
const LANTERN: u8 = 129;
const SIGN: u8 = 130;
const CODE: u8 = 135;
const BOARD: u8 = 140;
const BELL: u8 = 141;
const LEVER: u8 = 142;
const TARGET: u8 = 146;

const MAXIS: usize = 0;
const RICHTOFEN: usize = 1;

/// The parts both towers take, which decide whose is built.
const SHARED: [&str; 2] = [
    "buried_sq_bt_m_tower_p6_zm_bu_sq_antenna",
    "buried_sq_bt_m_tower_p6_zm_bu_sq_wire_spool",
];

const FULL: i32 = 25;
const FLIES: f32 = 130.0;
const LIES_MS: i32 = 30_000;
const SOULS: usize = 10;
const SOUL_REACH: f32 = 256.0;
const RAIL: f32 = 176.0;
const HOPS: f32 = 400.0;
const STRENGTH: i32 = 30;
const ORB_WAITS_MS: i32 = 12_000;
/// Farther than this from everybody the orb is lost.
const LEASH: f32 = 512.0;
const DARK_MS: i32 = 60_000;
/// In how many of a hundred bodies the lever is, one after another.
const CHANCES: [usize; 4] = [1, 15, 33, 100];
const BELL_MS: i32 = 10_000;
/// Too few to watch the board as well have longer, and see the bell shine.
const BELL_ALONE_MS: i32 = 25_000;
const SHOOT_S: i32 = 40;
const STANDS_MS: i32 = 4_000;
const TALK_MS: i32 = 8_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    /// A tower is to be built.
    #[default]
    Tower,
    Amplifiers,
    Lantern,
    Fill,
    Signs,
    Orb,
    /// Richtofen's dark minute.
    Dark,
    /// Maxis's bells or Richtofen's levers.
    Puzzle,
    Coin,
    Targets,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Lantern {
    #[default]
    None,
    /// On its way to that one of its places.
    Flies(u32, [f32; 3], usize),
    Lies(u32, [f32; 3], i32),
    Held(ClientId),
}

#[derive(Clone, Debug, Default)]
struct Orb {
    at: [f32; 3],
    /// Where it goes: how far along the rail, or which hop.
    next: usize,
    waits_ms: i32,
    left: i32,
    /// It is in the guillotine, or in that zombie, for the so manieth time.
    within: Option<(Option<u32>, usize)>,
    powered: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
struct Up {
    body: u32,
    target: usize,
    since_ms: i32,
}

impl Up {
    /// Some slide to another's place while they stand.
    fn at(&self, quest: &Mined, now: i32) -> [f32; 3] {
        let target = &quest.targets[self.target];
        let share = ((now - self.since_ms) as f32 / STANDS_MS as f32).min(1.0);
        target.to.map_or(target.at, |to| {
            std::array::from_fn(|i| target.at[i] + (to[i] - target.at[i]) * share)
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct MinedHost {
    step: Step,
    side: usize,
    since_ms: i32,
    lines: std::collections::VecDeque<&'static str>,
    talks_ms: i32,
    /// At which tower each shared part is.
    shared: [Option<usize>; 2],
    /// What is out for the step under way.
    props: Vec<u32>,
    amplifiers: Vec<(u32, i32)>,
    lantern: Lantern,
    souls: usize,
    /// The dead since the last tick, and whether each was a ghost.
    fallen: Vec<([f32; 3], bool)>,
    blasts: Vec<([f32; 3], f32)>,
    signs: Vec<usize>,
    lit: Vec<usize>,
    orb: Orb,
    led: u32,
    bodies: Vec<([f32; 3], bool)>,
    searched: usize,
    lever: bool,
    /// The bells or levers in their order, how many are done, and when the
    /// time for the next is up.
    order: Vec<usize>,
    pulled: Vec<usize>,
    until_ms: i32,
    up: Vec<Up>,
    sent: i32,
    missed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MinedUse {
    Adds(usize, usize),
    Lantern,
    Hangs,
    Dark,
    Search(usize),
    Board,
    Bell(usize),
    Lever(usize),
    Coin,
}

impl MinedUse {
    pub(super) const fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Adds(..) => 82,
            Self::Lantern => 83,
            Self::Hangs => 84,
            Self::Dark => 85,
            Self::Search(_) => 86,
            Self::Board | Self::Lever(_) => 87,
            Self::Bell(_) => 88,
            Self::Coin => 89,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn every(now: i32, ms: i32) -> bool {
    now % ms < crate::MATCH_TICK_MS as i32
}

fn around(at: [f32; 3], reach: f32) -> ([f32; 3], [f32; 3]) {
    (at.map(|a| a - reach), at.map(|a| a + reach))
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    z.host.mined = MinedHost::default();
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.mined else {
        return;
    };
    for (look, (at, yaw)) in [GALLOWS, GUILLOTINE].into_iter().zip(quest.towers) {
        staffs::stands(world, look, at, yaw, now);
    }
    for at in &quest.amplifiers {
        let body = staffs::stands(world, AMPLIFIER, *at, 0.0, now);
        z.host.mined.amplifiers.push((body, 0));
    }
    for sign in &quest.signs {
        staffs::stands(world, SIGN + sign.which as u8, sign.at, sign.yaw, now);
    }
    staffs::stands(world, BOARD, quest.board.0, quest.board.1, now);
    for at in &quest.bells {
        staffs::stands(world, BELL, *at, 0.0, now);
    }
    for (i, (at, yaw)) in quest.levers.iter().enumerate() {
        staffs::stands(world, LEVER + i as u8, *at, *yaw, now);
    }
    diag::info!(
        Sim,
        "zombies: two towers, {} signs, {} hops, {} targets",
        quest.signs.len(),
        quest.hops.len(),
        quest.targets.len()
    );
}

/// Maxis's and Richtofen's own words, which have the same names.
macro_rules! words {
    ($($name:literal)*) => {
        &[$(($name, concat!("vox_maxi_sidequest_", $name), concat!("vox_zmba_sidequest_", $name))),*]
    };
}

const WORDS: &[(&str, &str, &str)] = words!(
    "amp_0" "amp_1" "amp_2" "amp_3" "amp_4" "amp_5" "gl_0" "gl_1" "gl_2"
    "pl_0" "pl_1" "pl_2" "pl_3" "ll_0" "ll_1" "signs_0" "signs_1" "signs_2"
    "ctw_0" "ctw_1" "ctw_3" "ctw_4" "ctw_8" "step8_0" "step8_1" "step8_2"
    "step8_3" "step8_6" "ip_0" "ip_1" "ip_2" "ip_3" "ip_4" "ip_5" "ip_6" "ip_7"
);

fn says(z: &mut Zombies, line: &str) {
    let Some(words) = WORDS.iter().find(|w| w.0 == line) else {
        return;
    };
    let maxis = z.host.mined.side == MAXIS;
    let line = if maxis { words.1 } else { words.2 };
    z.host.mined.lines.push_back(line);
}

pub(super) fn offers(
    world: &FrameWorld,
    z: &Zombies,
    id: ClientId,
) -> Vec<([f32; 3], f32, MinedUse)> {
    let (Some(quest), host) = (&z.map.second.mined, &z.host.mined) else {
        return Vec::new();
    };
    let Some(feet) = world.player(id).map(|ps| ps.origin) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match host.step {
        Step::Tower => {
            let other = host.shared.iter().flatten().next().copied();
            for (k, name) in SHARED.iter().enumerate() {
                if host.shared[k].is_some() || !benches::holds(z, id, name) {
                    continue;
                }
                for (side, tower) in quest.towers.iter().enumerate() {
                    // Before the tower's own bench, which wants other parts.
                    if flat(feet, tower.0) < 100.0 && other.is_none_or(|o| o == side) {
                        out.push((feet, USE_REACH, MinedUse::Adds(side, k)));
                    }
                }
            }
        }
        Step::Lantern => {
            if let Lantern::Lies(_, at, _) = host.lantern {
                out.push((at, USE_REACH, MinedUse::Lantern));
            }
        }
        Step::Fill if host.souls >= SOULS && host.lantern == Lantern::Held(id) => {
            out.push((quest.marker, 110.0, MinedUse::Hangs));
        }
        Step::Dark if host.lever || now_dark(z).is_none() => {
            out.push((quest.towers[RICHTOFEN].0, 120.0, MinedUse::Dark));
        }
        Step::Dark => {
            let left = host.bodies.iter().enumerate().filter(|(_, b)| !b.1);
            out.extend(left.map(|(i, b)| (b.0, USE_REACH, MinedUse::Search(i))));
        }
        Step::Puzzle if host.side == MAXIS => {
            if host.order.is_empty() {
                out.push((quest.board.0, USE_REACH, MinedUse::Board));
            }
            for (i, at) in quest.bells.iter().enumerate() {
                out.push((*at, USE_REACH, MinedUse::Bell(i)));
            }
        }
        Step::Puzzle => {
            let left = (0..quest.levers.len()).filter(|i| !host.pulled.contains(i));
            out.extend(left.map(|i| (quest.levers[i].0, USE_REACH, MinedUse::Lever(i))));
        }
        Step::Coin => out.push((quest.fountain, 150.0, MinedUse::Coin)),
        _ => {}
    }
    out
}

/// Until when it is dark.
fn now_dark(z: &Zombies) -> Option<i32> {
    Some(z.host.mined.until_ms).filter(|until| z.host.now_ms < *until)
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: MinedUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.mined else {
        return;
    };
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    match what {
        MinedUse::Adds(side, k) => {
            benches::spend(world, z, SHARED[k]);
            z.host.mined.shared[k] = Some(side);
            play(world, tick, "zmb_buildable_piece_add", 2046, at);
            diag::info!(Sim, "zombies: a part goes into tower {side}");
        }
        MinedUse::Lantern => {
            if let Lantern::Lies(body, ..) = z.host.mined.lantern {
                crate::creatures::take_away(world, body);
                takes_lantern(world, tick, z, id, now);
            }
        }
        MinedUse::Hangs => {
            z.host.mined.lantern = Lantern::None;
            let hung = staffs::stands(world, LANTERN, quest.marker, 0.0, now);
            z.host.mined.props.push(hung);
            play(world, tick, "zmb_sq_glantern_impact", 2046, quest.marker);
            goes_on(world, tick, z, Step::Signs, now);
        }
        MinedUse::Dark if z.host.mined.lever => {
            z.host.mined.lever = false;
            z.host.mined.until_ms = 0;
            z.host.mined.bodies.clear();
            goes_on(world, tick, z, Step::Puzzle, now);
        }
        MinedUse::Dark => {
            // Everybody has to be there.
            let mut all = world.players_on_foot().into_iter();
            if all.any(|(_, feet)| flat(feet, quest.towers[RICHTOFEN].0) > 260.0) {
                play(world, tick, "zmb_sq_bell_no", 2046, at);
                return;
            }
            let bodies = shuffled(world, quest.bodies.len());
            let some = bodies.iter().take(CHANCES.len());
            z.host.mined.bodies = some.map(|i| (quest.bodies[*i], false)).collect();
            z.host.mined.searched = 0;
            z.host.mined.until_ms = now + DARK_MS;
            announce(world, tick, "zmb_timebomb_timechange_2d_sq");
            announce(world, tick, "mus_sidequest_noir");
            says(z, "step8_3");
            diag::info!(Sim, "zombies: the dark minute, {:?}", z.host.mined.bodies);
        }
        MinedUse::Search(i) => {
            z.host.mined.bodies[i].1 = true;
            let chance = CHANCES[z.host.mined.searched.min(CHANCES.len() - 1)];
            z.host.mined.searched += 1;
            if world.combat_rng_mut().next_index(100) < chance {
                z.host.mined.lever = true;
                play(world, tick, "zmb_buildable_pickup", 2046, at);
                says(z, "step8_6");
                diag::info!(Sim, "zombies: the lever was on a body");
            } else {
                play(world, tick, "zmb_sq_bell_no", 2046, at);
            }
        }
        MinedUse::Board => {
            z.host.mined.order = shuffled(world, quest.bells.len());
            z.host.mined.pulled.clear();
            z.host.mined.until_ms = now + bell_time(z);
            play(world, tick, "zmb_sq_maze_switch", 2046, at);
            diag::info!(Sim, "zombies: bells {:?}", z.host.mined.order);
        }
        MinedUse::Bell(i) => rings(world, tick, z, quest, i, now),
        MinedUse::Lever(i) => {
            play(world, tick, "zmb_sq_maze_switch", 2046, at);
            z.host.mined.pulled.push(i);
            if z.host.mined.pulled.len() == quest.levers.len() {
                levers_tell(world, tick, z, quest, now);
            }
        }
        MinedUse::Coin => {
            play(world, tick, "zmb_sq_coin_toss", 2046, quest.fountain);
            announce(world, tick, "mus_sidequest_ows");
            (z.host.mined.sent, z.host.mined.missed) = (-1, false);
            goes_on(world, tick, z, Step::Targets, now);
        }
    }
}

fn shuffled(world: &mut FrameWorld, count: usize) -> Vec<usize> {
    let mut all: Vec<usize> = (0..count).collect();
    for i in (1..count).rev() {
        all.swap(i, world.combat_rng_mut().next_index(i + 1));
    }
    all
}

fn bell_time(z: &Zombies) -> i32 {
    if z.view.players.len() > 2 {
        BELL_MS
    } else {
        BELL_ALONE_MS
    }
}

fn rings(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Mined, i: usize, now: i32) {
    let host = &mut z.host.mined;
    if host.order.get(host.pulled.len()) != Some(&i) {
        play(world, tick, "zmb_sq_bell_no", 2046, quest.bells[i]);
        host.order.clear();
        host.pulled.clear();
        return;
    }
    play(world, tick, "zmb_sq_bell_yes", 2046, quest.bells[i]);
    host.pulled.push(i);
    diag::info!(
        Sim,
        "zombies: {} of {} bells",
        host.pulled.len(),
        host.order.len()
    );
    if host.pulled.len() == host.order.len() {
        goes_on(world, tick, z, Step::Coin, now);
    } else {
        z.host.mined.until_ms = now + bell_time(z);
    }
}

/// All are down: those pulled in their turn spark.
fn levers_tell(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Mined, now: i32) {
    let (order, pulled) = (z.host.mined.order.clone(), z.host.mined.pulled.clone());
    let right = || (0..order.len()).filter(|n| pulled.get(*n) == Some(&order[*n]));
    for n in right() {
        let at = quest.levers[order[n]].0;
        effect(world, tick, "maps/zombie_buried/fx_buried_spark_gen", at);
        play(world, tick, "zmb_sq_maze_correct_spark", 2046, at);
    }
    diag::info!(Sim, "zombies: {} levers in their turn", right().count());
    if right().count() == order.len() {
        goes_on(world, tick, z, Step::Coin, now);
    } else {
        z.host.mined.until_ms = now + 3_000;
    }
}

fn takes_lantern(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    z.host.mined.lantern = Lantern::Held(id);
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    play(world, tick, "zmb_buildable_pickup", 2046, at);
    goes_on(world, tick, z, Step::Fill, now);
}

fn goes_on(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, step: Step, now: i32) {
    if step != Step::Signs {
        for body in std::mem::take(&mut z.host.mined.props) {
            crate::creatures::take_away(world, body);
        }
    }
    z.host.mined.step = step;
    z.host.mined.since_ms = now;
    z.host.mined.fallen.clear();
    let side = z.host.mined.side;
    let maxis = side == MAXIS;
    diag::info!(Sim, "zombies: Mined Games, side {side}: {step:?}");
    let (lines, music): (&[&str], &str) = match step {
        Step::Tower | Step::Targets => (&[], ""),
        Step::Amplifiers => (&["amp_0", "amp_1"], "mus_sidequest_1"),
        Step::Lantern if maxis => (&["gl_0", "gl_1"], "mus_sidequest_2"),
        Step::Lantern => (&["gl_0"], "mus_sidequest_2"),
        Step::Fill if maxis => (&["pl_0", "pl_1", "pl_3"], ""),
        Step::Fill => (&["pl_0"], ""),
        Step::Signs if z.host.mined.led == 0 && maxis => {
            (&["ll_0", "signs_0", "signs_1"], "mus_sidequest_3")
        }
        Step::Signs if z.host.mined.led == 0 => (
            &["ll_0", "ll_1", "signs_0", "signs_1", "signs_2"],
            "mus_sidequest_3",
        ),
        Step::Signs => (&[], ""),
        Step::Orb => (&["ctw_0", "ctw_1"], "mus_sidequest_4"),
        Step::Dark => (
            &["ctw_4", "step8_0", "step8_1", "step8_2"],
            "mus_sidequest_5",
        ),
        Step::Puzzle => (&["ip_0", "ip_1", "ip_2", "ip_3"], "mus_sidequest_6"),
        Step::Coin if maxis => (&["ip_4"], "mus_sidequest_7"),
        Step::Coin => (&["ip_5", "ip_6", "ip_7"], "mus_sidequest_7"),
        Step::Done => (&[], "mus_sidequest_0"),
    };
    z.host.mined.lines.clear();
    for line in lines {
        says(z, line);
    }
    if !music.is_empty() {
        announce(world, tick, music);
    }
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.mined else {
        return;
    };
    match step {
        Step::Signs if z.host.mined.signs.is_empty() => {
            let picked = shuffled(world, quest.signs.len());
            z.host.mined.signs = picked.into_iter().take(3).collect();
            let codes = z.host.mined.signs.clone();
            for (sign, (at, yaw)) in codes.iter().zip(&quest.codes) {
                let look = CODE + quest.signs[*sign].which as u8;
                // They stay for who comes back to them.
                staffs::stands(world, look, *at, *yaw, now);
            }
            diag::info!(Sim, "zombies: signs {codes:?}");
        }
        Step::Puzzle => {
            z.host.mined.pulled.clear();
            z.host.mined.until_ms = 0;
            z.host.mined.order = match maxis {
                true => Vec::new(),
                false => shuffled(world, quest.levers.len()),
            };
        }
        Step::Dark => {
            z.host.mined.until_ms = 0;
            z.host.mined.lever = false;
        }
        Step::Done => {
            for player in &mut z.view.players {
                player.perks = ZombiePerk::ALL.iter().fold(0, |bits, p| bits | p.bit());
            }
            for id in z.view.players.iter().map(|p| p.id).collect::<Vec<_>>() {
                wear_perks(world, z, id, true);
            }
        }
        _ => {}
    }
}

/// Everybody keeps every perk once it is done.
pub(super) fn keeps_perks(z: &Zombies) -> bool {
    z.host.mined.step == Step::Done
}

/// The side it was done for.
pub(super) fn done_for(z: &Zombies) -> Option<u8> {
    let side = match z.host.mined.side {
        MAXIS => cards::MAXIS,
        _ => cards::RICHTOFEN,
    };
    (z.host.mined.step == Step::Done).then_some(side)
}

/// Whether it has begun and is not done.
pub(super) fn is_under_way(z: &Zombies) -> bool {
    !matches!(z.host.mined.step, Step::Tower | Step::Done)
}

/// A zombie, or one of the lady's ghosts, fell there.
pub(super) fn fell(z: &mut Zombies, at: [f32; 3], ghost: bool) {
    if z.host.mined.step == Step::Fill {
        z.host.mined.fallen.push((at, ghost));
    }
}

/// A subwoofer went off there, that way.
pub(super) fn blasted(z: &mut Zombies, at: [f32; 3], yaw: f32) {
    if z.host.mined.step == Step::Amplifiers {
        z.host.mined.blasts.push((at, yaw));
    }
}

fn amplifiers(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Mined,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let blasts = std::mem::take(&mut z.host.mined.blasts);
    let trail = "maps/zombie_buried/fx_buried_ether_amp_trail";
    let mut done = 0;
    for (i, at) in quest.amplifiers.iter().enumerate() {
        let (body, full) = z.host.mined.amplifiers[i];
        if full >= FULL {
            done += 1;
            if full == FULL && every(now, 1_000) {
                effect(world, tick, trail, [at[0], at[1], at[2] + 46.0]);
            }
            continue;
        }
        let blown = blasts.iter().any(|(from, yaw)| {
            let (sin, cos) = yaw.to_radians().sin_cos();
            let d = [at[0] - from[0], at[1] - from[1]];
            let far = d[0].hypot(d[1]);
            far < 480.0 && (at[2] - from[2]).abs() < 150.0 && d[0] * cos + d[1] * sin > far * 0.6
        });
        if blown {
            crate::creatures::look(world, body, BROKEN);
            z.host.mined.amplifiers[i].1 = i32::MAX;
            play(world, tick, "zmb_sq_amplifier_destroy", 2046, *at);
            says(z, ["amp_2", "amp_3", "amp_4", "amp_5"][done.min(3)]);
            diag::info!(Sim, "zombies: amplifier {i} breaks");
            continue;
        }
        let bounds = around([at[0], at[1], at[2] + 30.0], 34.0);
        let hits = heard.iter().filter(|(name, what)| {
            name.starts_with("slowgun_upgraded") && secrets::strikes(world, what, bounds)
        });
        let full = (full + hits.count() as i32).min(FULL);
        z.host.mined.amplifiers[i].1 = full;
        if full == FULL {
            play(world, tick, "zmb_sq_amplifier_fill", 2046, *at);
            says(z, "amp_2");
            diag::info!(Sim, "zombies: amplifier {i} is full");
        }
    }
    if done == quest.amplifiers.len() {
        goes_on(world, tick, z, Step::Lantern, now);
    }
}

/// A place that comes after `from`, or the first of all.
fn after(world: &mut FrameWorld, hops: &[Hop], from: usize) -> Option<usize> {
    let next = &hops.get(from)?.1;
    (!next.is_empty()).then(|| next[world.combat_rng_mut().next_index(next.len())])
}

fn step_to(from: [f32; 3], to: [f32; 3], most: f32) -> [f32; 3] {
    let far = dist2(from, to).sqrt();
    let share = (most / far.max(0.01)).min(1.0);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

fn lantern(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Mined,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let most = FLIES * crate::MATCH_TICK_MS as f32 / 1_000.0;
    match z.host.mined.lantern {
        Lantern::None | Lantern::Held(_) => {
            let Some((at, _)) = quest.lantern.first() else {
                return;
            };
            let body = staffs::stands(world, LANTERN, *at, 0.0, now);
            z.host.mined.lantern = Lantern::Flies(body, *at, 0);
        }
        Lantern::Flies(body, at, to) => {
            let goal = quest.lantern[to].0;
            let on = step_to(at, goal, most);
            crate::creatures::moves_to(world, body, on);
            let to = match on == goal {
                true => after(world, &quest.lantern, to).unwrap_or(0),
                false => to,
            };
            z.host.mined.lantern = Lantern::Flies(body, on, to);
            if every(now, 3_000) {
                play(world, tick, "zmb_sq_glantern_full_loop_3d", 2046, on);
            }
            let mut blasts = heard.iter();
            let hit = blasts.any(|(_, what)| {
                matches!(what, secrets::Heard::Blast(from) if dist2(*from, on) < 220.0 * 220.0)
            });
            if hit {
                let low = [on[0], on[1], on[2] - 900.0];
                let half = [4.0; 3];
                let hit = world.trace_static_world(
                    on,
                    low,
                    half.map(|h| -h),
                    half,
                    crate::MASK_PLAYER_SOLID,
                );
                let down = [on[0], on[1], on[2] - 900.0 * hit.fraction];
                crate::creatures::moves_to(world, body, down);
                play(world, tick, "zmb_sq_glantern_impact", 2046, on);
                says(
                    z,
                    if z.host.mined.side == MAXIS {
                        "gl_2"
                    } else {
                        "gl_1"
                    },
                );
                z.host.mined.lantern = Lantern::Lies(body, down, now + LIES_MS);
                diag::info!(Sim, "zombies: the lantern falls at {down:.0?}");
            }
        }
        Lantern::Lies(body, at, until) if now >= until => {
            let wisp = "maps/zombie_buried/fx_buried_maxis_whisp_lg_os";
            effect(world, tick, wisp, at);
            crate::creatures::take_away(world, body);
            z.host.mined.lantern = Lantern::None;
        }
        Lantern::Lies(..) => {}
    }
}

fn fill(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Mined, now: i32) {
    let Lantern::Held(id) = z.host.mined.lantern else {
        return;
    };
    let Some(at) = world.player(id).map(|ps| ps.origin) else {
        // It left with them, and flies again.
        z.host.mined.lantern = Lantern::None;
        goes_on(world, tick, z, Step::Lantern, now);
        return;
    };
    let ghosts = z.host.mined.side == RICHTOFEN;
    for (from, ghost) in std::mem::take(&mut z.host.mined.fallen) {
        let counts = ghost == ghosts && dist2(from, at) < SOUL_REACH * SOUL_REACH;
        if !counts || z.host.mined.souls >= SOULS {
            continue;
        }
        z.host.mined.souls += 1;
        let n = z.host.mined.souls;
        play(world, tick, &format!("zmb_lantern_fill_{n}"), 2046, at);
        diag::info!(Sim, "zombies: {n} of {SOULS} in the lantern");
        if n == 1 {
            says(z, if ghosts { "pl_1" } else { "pl_2" });
        }
        if n == SOULS {
            play(world, tick, "zmb_lantern_fill_done", 2046, at);
        }
    }
    if z.host.mined.souls >= SOULS && every(now, 1_000) {
        let glow = "maps/zombie_buried/fx_buried_glow_lantern_ghost";
        effect(world, tick, glow, quest.marker);
    }
}

fn signs(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Mined,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    for (i, sign) in quest.signs.iter().enumerate() {
        if z.host.mined.lit.contains(&i) && every(now, 500) {
            let trail = "maps/zombie_buried/fx_buried_ether_amp_trail";
            effect(
                world,
                tick,
                trail,
                [sign.at[0], sign.at[1], sign.at[2] - 20.0],
            );
        }
        let mut stabs = heard.iter();
        let hit = stabs.any(|(_, what)| {
            let secrets::Heard::Stab(.., who) = what else {
                return false;
            };
            let mut all = z.host.players.iter();
            all.any(|p| p.id == *who && p.tazer)
                && secrets::strikes(world, what, around(sign.at, 24.0))
        });
        if !hit {
            continue;
        }
        play(world, tick, "zmb_sq_wisp_spawn", 2046, sign.at);
        let host = &mut z.host.mined;
        match host.lit.iter().position(|l| *l == i) {
            Some(at) => drop(host.lit.remove(at)),
            None => host.lit.push(i),
        }
        let right = host.lit.len() == 3 && host.lit.iter().all(|l| host.signs.contains(l));
        diag::info!(Sim, "zombies: signs lit: {:?}", host.lit);
        if right {
            orb_leaves(world, tick, z, quest, i, now);
            return;
        }
    }
}

fn orb_leaves(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Mined,
    sign: usize,
    now: i32,
) {
    let next = if z.host.mined.side == MAXIS {
        0
    } else {
        quest.signs[sign].hop
    };
    z.host.mined.lit.clear();
    z.host.mined.orb = Orb {
        at: quest.signs[sign].at,
        next,
        waits_ms: 0,
        left: STRENGTH,
        ..Orb::default()
    };
    // The rail is that of the sign touched last.
    z.host.mined.pulled = vec![sign];
    goes_on(world, tick, z, Step::Orb, now);
}

fn orb_fails(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    diag::info!(
        Sim,
        "zombies: the orb is lost at {:.0?}",
        z.host.mined.orb.at
    );
    play(world, tick, "zmb_sq_wisp_spawn", 2046, z.host.mined.orb.at);
    goes_on(world, tick, z, Step::Signs, now);
    if z.host.mined.side == MAXIS {
        says(z, "ctw_8");
    }
}

fn zombies_by(world: &FrameWorld, z: &Zombies, at: [f32; 3], reach: f32) -> Vec<(u32, [f32; 3])> {
    let mut all = crate::creatures::standing(world);
    all.retain(|(id, o)| {
        dist2(*o, at) < reach * reach
            && !z.host.mined.orb.powered.contains(id)
            && crate::creatures::clear_line(world, at, middle_of(*o), 0.0)
    });
    all
}

fn powers(world: &mut FrameWorld, z: &mut Zombies, id: u32) {
    z.host.mined.orb.powered.push(id);
    if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
        body.health = body.health.saturating_mul(2);
    }
    crate::creatures::goes_by(world, id, CreatureAnim::Sprint);
}

fn orb(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Mined, now: i32) {
    let maxis = z.host.mined.side == MAXIS;
    let glow = match maxis {
        true => "maps/zombie_buried/fx_buried_maxis_whisp_os",
        false => "maps/zombie_buried/fx_buried_richt_whisp_center",
    };
    let mut orb = std::mem::take(&mut z.host.mined.orb);
    let second = crate::MATCH_TICK_MS as f32 / 1_000.0;
    if every(now, 300) {
        let weak = maxis && orb.left < 10;
        let large = "maps/zombie_buried/fx_buried_maxis_whisp_lg_os";
        effect(
            world,
            tick,
            if maxis && !weak { large } else { glow },
            orb.at,
        );
        for id in &orb.powered {
            if let Some((at, _)) = crate::creatures::whole(world, *id) {
                effect(world, tick, glow, middle_of(at));
            }
        }
    }
    if every(now, 2_000) {
        play(world, tick, "zmb_sq_wisp_loop", 2046, orb.at);
    }
    let near = |reach: f32, at: [f32; 3]| {
        let feet = world.players_on_foot().into_iter();
        feet.filter(move |(_, o)| dist2(*o, at) < reach * reach)
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    if maxis {
        let rail = &quest.signs[z.host.mined.pulled[0]].rail;
        let Some(to) = rail.get(orb.next) else {
            z.host.mined.led += 1;
            diag::info!(Sim, "zombies: {} of 2 orbs led", z.host.mined.led);
            let step = if z.host.mined.led < 2 {
                Step::Signs
            } else {
                Step::Puzzle
            };
            goes_on(world, tick, z, step, now);
            return;
        };
        orb.at = step_to(orb.at, *to, RAIL * second);
        if dist2(orb.at, *to) < 1.0 {
            orb.next += 1;
        }
        let alone = near(LEASH, orb.at).is_empty() && now - z.host.mined.since_ms > 5_000;
        if every(now, 1_000) {
            z.host.mined.orb = orb.clone();
            let by = zombies_by(world, z, orb.at, 256.0);
            for (id, _) in &by {
                powers(world, z, *id);
            }
            orb.powered = std::mem::take(&mut z.host.mined.orb.powered);
            orb.left = match by.is_empty() {
                true => orb.left - 1,
                false => (orb.left + 10).min(STRENGTH),
            };
        }
        let lost = alone || orb.left <= 0;
        z.host.mined.orb = orb;
        if lost {
            orb_fails(world, tick, z, now);
        }
        return;
    }
    if let Some((within, fallen)) = orb.within {
        let home = quest.towers[RICHTOFEN].0;
        let home = [home[0], home[1] + 58.0, home[2] + 36.0];
        let whole = within.and_then(|id| crate::creatures::whole(world, id));
        orb.within = match (within, whole) {
            (Some(id), Some((at, _))) => {
                orb.at = middle_of(at);
                Some((Some(id), fallen))
            }
            // It fell, and the orb goes back.
            (Some(_), None) => {
                diag::info!(Sim, "zombies: {} of 5 possessed fell", fallen + 1);
                orb.waits_ms = now + 3_000;
                Some((None, fallen + 1))
            }
            (None, _) => {
                orb.at = step_to(orb.at, home, HOPS * second);
                z.host.mined.orb = orb.clone();
                let by = zombies_by(world, z, home, LEASH);
                let found = by.first().filter(|_| now >= orb.waits_ms).map(|b| b.0);
                if let Some(id) = found {
                    powers(world, z, id);
                    orb.powered = z.host.mined.orb.powered.clone();
                    play(world, tick, "zmb_sq_wisp_possess", 2046, orb.at);
                }
                Some((found, fallen))
            }
        };
        if orb.within.is_some_and(|w| w.1 >= 5) {
            goes_on(world, tick, z, Step::Dark, now);
            return;
        }
        z.host.mined.orb = orb;
        return;
    }
    let to = quest.hops[orb.next].0;
    if dist2(orb.at, to) > 1.0 {
        orb.at = step_to(orb.at, to, HOPS * second);
        orb.waits_ms = now + ORB_WAITS_MS;
    } else {
        // Only who smells more than others can lead it.
        let mut by = near(90.0, orb.at).into_iter();
        if by.any(|id| z.has(id, ZombiePerk::VultureAid)) {
            match after(world, &quest.hops, orb.next) {
                Some(next) => orb.next = next,
                None => {
                    orb.within = Some((None, 0));
                    orb.waits_ms = now + 3_000;
                    says(z, "ctw_3");
                }
            }
        } else if now >= orb.waits_ms {
            z.host.mined.orb = orb;
            orb_fails(world, tick, z, now);
            return;
        }
    }
    z.host.mined.orb = orb;
}

fn dark(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if now_dark(z).is_none() {
        z.host.mined.bodies.clear();
        return;
    }
    if every(now, 1_000) {
        for (at, searched) in &z.host.mined.bodies {
            if !searched {
                let glow = "maps/zombie_buried/fx_buried_ghost_drain";
                effect(world, tick, glow, [at[0], at[1], at[2] + 12.0]);
            }
        }
    }
}

fn puzzle(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Mined, now: i32) {
    let host = &mut z.host.mined;
    if host.side == RICHTOFEN {
        if host.until_ms > 0 && now >= host.until_ms {
            host.until_ms = 0;
            host.pulled.clear();
        }
        return;
    }
    let Some(next) = host.order.get(host.pulled.len()).copied() else {
        return;
    };
    if now >= host.until_ms {
        play(world, tick, "zmb_sq_bell_no", 2046, quest.bells[next]);
        host.order.clear();
        host.pulled.clear();
        return;
    }
    if !every(now, 1_000) {
        return;
    }
    // The board's bulbs are in three rows, the first uppermost.
    let (sin, cos) = quest.board.1.to_radians().sin_cos();
    let bulb = |i: usize| {
        let (x, y) = ((i % 3) as f32 * 6.6 - 6.6, 22.6 - (i / 3) as f32 * 8.6);
        let at = quest.board.0;
        [
            at[0] + x * cos - y * sin,
            at[1] + x * sin + y * cos,
            at[2] + 6.0,
        ]
    };
    let yellow = "maps/zombie_buried/fx_buried_sq_bulb_yellow";
    for i in &host.pulled {
        let green = "maps/zombie_buried/fx_buried_sq_bulb_green";
        effect(world, tick, green, bulb(*i));
    }
    effect(world, tick, yellow, bulb(next));
    if z.view.players.len() < 3 {
        effect(world, tick, yellow, quest.bells[next]);
    }
}

/// Which of the town's four corners a target is in, the fountain's first.
fn corner(at: [f32; 3]) -> usize {
    match at {
        [x, ..] if x > 2_000.0 => 3,
        [x, ..] if x < 0.0 => 1,
        [_, y, _] if y < -1_000.0 => 2,
        _ => 0,
    }
}

fn targets(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Mined,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let second = (now - z.host.mined.since_ms) / 1_000;
    // One alone cannot be everywhere.
    let corners = z.view.players.len().clamp(1, 4);
    if second > z.host.mined.sent && second < SHOOT_S {
        z.host.mined.sent = second;
        for (i, target) in quest.targets.iter().enumerate() {
            if corner(target.at) >= corners || !target.seconds.contains(&(second as u8)) {
                continue;
            }
            let body = staffs::stands(world, TARGET, target.at, target.yaw, now);
            let puff = "maps/zombie_buried/fx_buried_time_bomb_spawn";
            effect(world, tick, puff, target.at);
            play(world, tick, "zmb_sq_target_spawn", 2046, target.at);
            z.host.mined.up.push(Up {
                body,
                target: i,
                since_ms: now,
            });
        }
    }
    let mut up = std::mem::take(&mut z.host.mined.up);
    up.retain(|u| {
        let target = &quest.targets[u.target];
        let share = (now - u.since_ms) as f32 / STANDS_MS as f32;
        let at = u.at(quest, now);
        if target.to.is_some() {
            crate::creatures::moves_to(world, u.body, at);
        }
        let mut shots = heard.iter();
        let hit = shots.any(|(_, what)| secrets::strikes(world, what, around(at, 18.0)));
        let late = share >= 1.0;
        if hit || late {
            let sound = if hit {
                "zmb_sq_target_hit"
            } else {
                "zmb_sq_target_flip"
            };
            play(world, tick, sound, 2046, at);
            crate::creatures::take_away(world, u.body);
            z.host.mined.missed |= !hit;
            let how = if hit { "hit" } else { "missed" };
            diag::info!(Sim, "zombies: target {} {how} at {at:.0?}", u.target);
        }
        !(hit || late)
    });
    let over = second >= SHOOT_S && up.is_empty();
    z.host.mined.up = up;
    if !over {
        return;
    }
    diag::info!(
        Sim,
        "zombies: the targets are over, missed: {}",
        z.host.mined.missed
    );
    if z.host.mined.missed {
        announce(world, tick, "zmb_sq_target_fail");
        goes_on(world, tick, z, Step::Coin, now);
    } else {
        announce(world, tick, "zmb_sq_target_success");
        goes_on(world, tick, z, Step::Done, now);
    }
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.mined else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    if now >= z.host.mined.talks_ms
        && let Some(line) = z.host.mined.lines.pop_front()
    {
        announce(world, tick, line);
        z.host.mined.talks_ms = now + TALK_MS;
    }
    match z.host.mined.step {
        Step::Tower => {
            for side in [MAXIS, RICHTOFEN] {
                if z.host.mined.shared == [Some(side); 2]
                    && benches::stands(z, Gives::Tower(side as u8))
                {
                    z.host.mined.side = side;
                    goes_on(world, tick, z, Step::Amplifiers, now);
                    return;
                }
            }
        }
        Step::Amplifiers => amplifiers(world, tick, z, quest, heard, now),
        Step::Lantern => lantern(world, tick, z, quest, heard, now),
        Step::Fill => fill(world, tick, z, quest, now),
        Step::Signs => signs(world, tick, z, quest, heard, now),
        Step::Orb => orb(world, tick, z, quest, now),
        Step::Dark => dark(world, tick, z, now),
        Step::Puzzle => puzzle(world, tick, z, quest, now),
        Step::Coin => {}
        Step::Targets => targets(world, tick, z, quest, heard, now),
        Step::Done if every(now, 3_000) => {
            let glow = match z.host.mined.side {
                MAXIS => "maps/zombie_buried/fx_buried_tower_power_orange",
                _ => "maps/zombie_buried/fx_buried_tower_power_blue",
            };
            effect(world, tick, glow, quest.sky);
        }
        Step::Done => {}
    }
}

/// Testing: `id` is put where the step under way goes on next, looking at it;
/// what is to be done there is still theirs.
pub(super) fn goes_there(world: &mut FrameWorld, z: &Zombies, id: ClientId) {
    let Some(quest) = &z.map.second.mined else {
        return;
    };
    let host = &z.host.mined;
    let Some(feet) = world.player(id).map(|ps| ps.origin) else {
        return;
    };
    let eye = |feet: [f32; 3]| [feet[0], feet[1], feet[2] + 60.0];
    let sees = |world: &FrameWorld, feet: [f32; 3], at: [f32; 3]| {
        crate::creatures::clear_line(world, eye(feet), at, 0.0)
    };
    let to = match host.step {
        Step::Orb => host.orb.at,
        Step::Puzzle if host.side == MAXIS => match host.order.get(host.pulled.len()) {
            Some(bell) => quest.bells[*bell],
            None => quest.board.0,
        },
        Step::Targets => match host.up.first() {
            Some(up) => up.at(quest, z.host.now_ms),
            None => return,
        },
        _ => return,
    };
    let mut from = feet;
    let far_off = dist2(feet, to) > 350.0 * 350.0;
    if host.step != Step::Targets || far_off || !sees(world, feet, to) {
        let half = [15.0, 15.0];
        let (lo, hi) = ([-half[0], -half[1], 0.0], [half[0], half[1], 70.0]);
        // The orb goes under a floor here and there: then from above it.
        for turn in 0..96 {
            let far = [44.0, 64.0, 100.0, 150.0, 220.0, 300.0][turn % 48 / 8];
            let under = turn >= 48;
            let (sin, cos) = (turn as f32 * 45.0_f32).to_radians().sin_cos();
            let over = [
                to[0] + cos * far,
                to[1] + sin * far,
                to[2] + if under { 110.0 } else { 8.0 },
            ];
            let low = [over[0], over[1], over[2] - 260.0];
            let hit = world.trace_static_world(over, low, lo, hi, crate::MASK_PLAYER_SOLID);
            let down = [over[0], over[1], over[2] - 260.0 * hit.fraction];
            let fits = hit.startsolid == 0 && hit.fraction < 1.0;
            if fits && (under || sees(world, down, to)) {
                from = down;
                break;
            }
        }
    }
    let d: [f32; 3] = std::array::from_fn(|i| to[i] - eye(from)[i]);
    let yaw = d[1].atan2(d[0]).to_degrees();
    let pitch = -d[2].atan2(d[0].hypot(d[1])).to_degrees();
    diag::info!(
        Sim,
        "zombies: the quest goes on at {to:.0?}, seen from {from:.0?}"
    );
    if from != feet {
        robots::sends(world, id, from, Some(yaw));
    }
    if let Some(ps) = world.player_mut(id) {
        ps.delta_angles[0] += pitch - ps.viewangles[0];
        if from == feet {
            ps.delta_angles[1] += yaw - ps.viewangles[1];
        }
    }
}

/// Testing: what the step under way asks for is done. The first
/// time that is the nearer tower.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.mined else {
        return;
    };
    match z.host.mined.step {
        Step::Tower => {
            let feet = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            let to = |side: usize| dist2(feet, quest.towers[side].0);
            z.host.mined.side = usize::from(to(RICHTOFEN) < to(MAXIS));
            goes_on(world, tick, z, Step::Amplifiers, now);
        }
        Step::Amplifiers => z.host.mined.amplifiers.iter_mut().for_each(|a| a.1 = FULL),
        Step::Lantern => match z.host.mined.lantern {
            Lantern::Lies(body, ..) | Lantern::Flies(body, ..) => {
                crate::creatures::take_away(world, body);
                takes_lantern(world, tick, z, id, now);
            }
            _ => {}
        },
        Step::Fill if z.host.mined.souls < SOULS => z.host.mined.souls = SOULS,
        Step::Fill => use_it(world, tick, z, id, MinedUse::Hangs, now),
        Step::Signs => {
            let sign = z.host.mined.signs[0];
            orb_leaves(world, tick, z, quest, sign, now);
        }
        Step::Orb if z.host.mined.side == MAXIS => z.host.mined.orb.next = usize::MAX,
        Step::Orb => match z.host.mined.orb.within {
            None => z.host.mined.orb.within = Some((None, 0)),
            Some(_) => goes_on(world, tick, z, Step::Dark, now),
        },
        Step::Dark => z.host.mined.lever = true,
        Step::Puzzle => goes_on(world, tick, z, Step::Coin, now),
        Step::Coin => use_it(world, tick, z, id, MinedUse::Coin, now),
        Step::Targets => {
            for up in std::mem::take(&mut z.host.mined.up) {
                crate::creatures::take_away(world, up.body);
            }
            (z.host.mined.missed, z.host.mined.sent) = (false, i32::MAX);
            z.host.mined.since_ms = now - SHOOT_S * 1_000;
        }
        Step::Done => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_alone_shoots_by_the_fountain() {
        assert_eq!(corner([740.7, 145.3, 25.5]), 0);
        assert_eq!(corner([-463.2, 649.2, 177.5]), 1);
        assert_eq!(corner([805.0, -1572.0, 68.0]), 2);
        assert_eq!(corner([2366.2, 985.8, 128.5]), 3);
    }

    #[test]
    fn a_step_ends_where_it_is_going() {
        assert_eq!(step_to([0.0; 3], [3.0, 4.0, 0.0], 50.0), [3.0, 4.0, 0.0]);
        assert_eq!(step_to([0.0; 3], [30.0, 40.0, 0.0], 5.0), [3.0, 4.0, 0.0]);
    }
}

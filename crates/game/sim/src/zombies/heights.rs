//! High Maintenance: Die Rise's dragons, its lions and their balls, and the
//! tower that either Richtofen or Maxis wants lit.

use super::plan::{Emblem, Heights};
use super::*;

const BALL: u8 = 150;
/// What stays of a steam trample that was put where it belongs.
const PAD: u8 = 151;
/// The tower's legs for each side, and then the whole of it.
const LEG: u8 = 152;
const WHOLE: u8 = 154;

const RICHTOFEN: usize = 0;
const MAXIS: usize = 1;

/// How near the middle of a mark counts as on it.
const ON_MARK: f32 = 48.0;
const MELTS: u32 = 20;
const FLINGS: usize = 16;
const BODIES: usize = 15;
const PAD_REACH: f32 = 48.0;
const PAD_TURN: f32 = 45.0;
const THROWN_MS: i32 = 4_000;
const THROWN_UP: f32 = 320.0;
const TALK_MS: i32 = 8_000;
const SNIPERS: [&str; 3] = ["dsr50", "barretm82", "svu"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Roofs,
    Floors,
    Mouths,
    /// Each side asks for something else; who is done first has the tower.
    Sides,
    Tower,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Ball {
    #[default]
    Away,
    Lies,
    Held(ClientId),
    /// Its body, the two places it goes between, and since when.
    Thrown(u32, [usize; 2], i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct HeightsHost {
    step: Step,
    roofs: [bool; 4],
    /// The floors' marks in their order, and how many are lit.
    order: Vec<usize>,
    lit: usize,
    /// Who still stands on a mark that has been counted.
    stood: Vec<(ClientId, usize)>,
    balls: [Ball; 2],
    melted: [u32; 2],
    /// Where tramples have been put, for zombies and for balls.
    flings: Vec<bool>,
    throws: Vec<bool>,
    flung: usize,
    /// How many in a row fell in the room, and whether they rose again.
    bodies: usize,
    risen: bool,
    fallen: Vec<[f32; 3]>,
    side: usize,
    /// The winds in their order, and how many legs are on.
    winds: Vec<usize>,
    legs: usize,
    rests_round: Option<u16>,
    punched_ms: i32,
    glowing: bool,
    /// Sparks still to come along each dragon, and how many have been.
    sparks: [(usize, usize); 2],
    lines: std::collections::VecDeque<&'static str>,
    talks_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HeightsUse {
    Takes(usize),
    PutsBack(usize),
    Throws(usize),
}

impl HeightsUse {
    pub(super) const fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Takes(_) => 90,
            Self::PutsBack(_) => 91,
            Self::Throws(_) => 92,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn every(now: i32, ms: i32) -> bool {
    now % ms < crate::MATCH_TICK_MS as i32
}

fn says(z: &mut Zombies, lines: &[&'static str]) {
    z.host.heights.lines.extend(lines);
}

fn shuffled(world: &mut FrameWorld, count: usize) -> Vec<usize> {
    let mut all: Vec<usize> = (0..count).collect();
    for i in (1..count).rev() {
        all.swap(i, world.combat_rng_mut().next_index(i + 1));
    }
    all
}

/// Shows the sign as it is or lit, this far from where it belongs.
fn show(world: &mut FrameWorld, emblem: &Emblem, at: [f32; 3], lit: bool) {
    for (piece, here) in [(&emblem.plain, !lit), (&emblem.lit, lit)] {
        let to = if here { at } else { sunk(piece) };
        place(world, piece, to, piece.angles);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    z.host.heights = HeightsHost::default();
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.heights else {
        return;
    };
    for emblem in quest.roofs.iter().map(|r| &r.1).chain(&quest.floors) {
        solid(world, &emblem.plain, false);
        solid(world, &emblem.lit, false);
        show(world, emblem, emblem.at, false);
    }
    for ball in &quest.balls {
        solid(world, ball, false);
        place(world, ball, sunk(ball), ball.angles);
    }
    let order = shuffled(world, quest.floors.len());
    let (winds, colours) = (shuffled(world, 4), shuffled(world, 4));
    // The first wall is the north's own.
    let walls = shuffled(world, quest.walls.len().saturating_sub(1));
    for tile in &quest.tiles {
        let here = |order: usize| colours[order] == tile.colour;
        let spot = if tile.is_wind {
            let order = winds.iter().position(|w| *w == tile.what);
            let order = order.filter(|o| here(*o));
            order.map(|o| if tile.what == 0 { 0 } else { walls[o] + 1 })
        } else {
            here(tile.what).then(|| walls[tile.what + 4] + 1)
        };
        match spot.and_then(|s| quest.walls.get(s)) {
            Some((at, angles)) => place(world, &tile.piece, *at, *angles),
            None => place(world, &tile.piece, sunk(&tile.piece), tile.piece.angles),
        }
    }
    diag::info!(
        Sim,
        "zombies: {} marks on roofs, {} on floors, order {order:?}, winds {winds:?}",
        quest.roofs.len(),
        quest.floors.len()
    );
    let host = &mut z.host.heights;
    (host.order, host.winds) = (order, winds);
    host.flings = vec![false; quest.flings.len()];
    host.throws = vec![false; quest.throws.len()];
}

pub(super) fn keeps_perks(z: &Zombies) -> bool {
    z.host.heights.step == Step::Done
}

/// The side it was done for.
pub(super) fn done_for(z: &Zombies) -> Option<u8> {
    let side = match z.host.heights.side {
        MAXIS => cards::MAXIS,
        _ => cards::RICHTOFEN,
    };
    (z.host.heights.step == Step::Done).then_some(side)
}

pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) {
    let host = &mut z.host.heights;
    if host.step == Step::Sides && host.bodies < BODIES {
        host.fallen.push(at);
    }
}

/// A steam trample there sent that many off.
pub(super) fn flung(z: &mut Zombies, at: [f32; 3], many: usize) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.heights else {
        return;
    };
    let mut spots = quest.flings.iter().zip(&z.host.heights.flings);
    let counts = spots.any(|(spot, put)| *put && dist2(spot.0, at) < 64.0 * 64.0);
    if counts && is_melted(z) {
        z.host.heights.flung += many;
    }
}

fn is_melted(z: &Zombies) -> bool {
    z.host.heights.melted.iter().all(|m| *m >= MELTS)
}

fn sparks(z: &mut Zombies, side: usize, many: usize) {
    z.host.heights.sparks[side].0 += many;
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], f32, HeightsUse)> {
    let Some(quest) = &z.map.second.heights else {
        return Vec::new();
    };
    let host = &z.host.heights;
    if host.step != Step::Sides {
        return Vec::new();
    }
    let mine = host.balls.iter().position(|b| *b == Ball::Held(id));
    let mut out = Vec::new();
    for (i, ball) in host.balls.iter().enumerate() {
        let at = quest.balls[i].origin;
        if *ball == Ball::Lies && mine.is_none() && host.melted[i] < MELTS {
            out.push((at, 95.0, HeightsUse::Takes(i)));
        } else if mine == Some(i) {
            out.push((at, 95.0, HeightsUse::PutsBack(i)));
        }
    }
    if mine.is_some() && host.risen {
        for (i, (pad, other)) in quest.throws.iter().enumerate() {
            let used = |b: &Ball| matches!(b, Ball::Thrown(_, way, _) if way.contains(&i));
            if host.throws[i] && host.throws[*other] && !host.balls.iter().any(used) {
                out.push((pad.0, 80.0, HeightsUse::Throws(i)));
            }
        }
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: HeightsUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.heights else {
        return;
    };
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    match what {
        HeightsUse::Takes(i) => {
            z.host.heights.balls[i] = Ball::Held(id);
            let ball = &quest.balls[i];
            place(world, ball, sunk(ball), ball.angles);
            play(world, tick, "zmb_buildable_pickup", 2046, at);
        }
        HeightsUse::PutsBack(i) => {
            lies(world, tick, z, quest, i);
        }
        HeightsUse::Throws(pad) => {
            let mut all = z.host.heights.balls.iter();
            let Some(i) = all.position(|b| *b == Ball::Held(id)) else {
                return;
            };
            let (from, other) = quest.throws[pad];
            let body = staffs::stands(world, BALL, from.0, 0.0, now);
            z.host.heights.balls[i] = Ball::Thrown(body, [pad, other], now);
            play(world, tick, "zmb_highrise_launcher_launch", 2046, from.0);
            sparks(z, MAXIS, 2);
            diag::info!(Sim, "zombies: ball {i} goes between {pad} and {other}");
            let thrown = |b: &Ball| matches!(b, Ball::Thrown(..));
            if z.host.heights.balls.iter().all(thrown) {
                says(z, &["vox_maxi_sidequest_create_trample_4"]);
                breathes(world, tick, z, MAXIS);
            }
        }
    }
}

fn lies(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights, i: usize) {
    z.host.heights.balls[i] = Ball::Lies;
    let ball = &quest.balls[i];
    place(world, ball, ball.origin, ball.angles);
    let flash = "maps/zombie_highrise/fx_highrise_sq_flash";
    effect(world, tick, flash, ball.origin);
}

fn goes_on(z: &mut Zombies, step: Step) {
    diag::info!(Sim, "zombies: High Maintenance: {step:?}");
    z.host.heights.step = step;
    let lines: &[&'static str] = match step {
        Step::Roofs | Step::Tower | Step::Done => &[],
        Step::Floors => &[
            "vox_zmba_sidequest_activ_dragons_0",
            "vox_maxi_sidequest_activ_dragons_0",
        ],
        Step::Mouths => &[
            "vox_maxi_sidequest_sec_symbols_1",
            "vox_maxi_sidequest_lion_balls_0",
        ],
        Step::Sides => &[
            "vox_zmba_sidequest_sliquif_balls_0",
            "vox_zmba_sidequest_sliquif_balls_1",
            "vox_maxi_sidequest_lion_balls_3",
            "vox_maxi_sidequest_lion_balls_4",
        ],
    };
    z.host.heights.lines.clear();
    says(z, lines);
}

/// One side has all it asked for: its dragon breathes on the tower.
fn breathes(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, side: usize) {
    let (at, yaw, breath) = match side {
        RICHTOFEN => ([1_918.9, 532.5, 3_321.0], 39.2_f32, "max"),
        _ => ([1_147.2, -1_392.9, 3_322.0], 117.8, "ric"),
    };
    let breath = format!("maps/zombie_highrise/fx_highrise_dragon_breath_{breath}");
    let (sin, cos) = yaw.to_radians().sin_cos();
    effect_facing(world, tick, &breath, at, [cos, sin, 0.2]);
    play(world, tick, "zmb_sq_fireball_start", 2046, at);
    z.host.heights.side = side;
    goes_on(z, Step::Tower);
    let lines: &[&'static str] = match side {
        RICHTOFEN => &[
            "vox_zmba_sidequest_punch_tower_0",
            "vox_zmba_sidequest_punch_tower_1",
            "vox_zmba_sidequest_punch_tower_2",
            "vox_zmba_sidequest_punch_tower_3",
        ],
        _ => &["vox_maxi_sidequest_punch_tower_0"],
    };
    says(z, lines);
}

/// A glow that looks up.
fn glows(world: &mut FrameWorld, look: u8, at: [f32; 3], now: i32) {
    let body = staffs::stands(world, look, at, 0.0, now);
    let mut all = world.creatures.list.iter_mut();
    if let Some(body) = all.find(|c| c.view.id == body) {
        body.view.angles = [270.0, 0.0];
    }
}

fn roofs(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights) {
    let alone = z.view.players.len() < quest.roofs.len();
    let feet = world.players_on_foot();
    for (i, (cab, emblem)) in quest.roofs.iter().enumerate() {
        let at = cabs::carried(z, *cab, emblem.at);
        let on = feet
            .iter()
            .any(|(_, o)| flat(*o, at) < 64.0 && (-10.0..60.0).contains(&(o[2] - at[2])));
        let was = z.host.heights.roofs[i];
        // Fewer than there are lifts take them one after another.
        let lit = on || was && (alone || z.host.heights.step != Step::Roofs);
        if lit && !was {
            play(world, tick, "zmb_sq_symbol_light", 2046, at);
            diag::info!(Sim, "zombies: the mark on roof {i} lights");
        }
        z.host.heights.roofs[i] = lit;
        show(world, emblem, at, lit);
    }
    if z.host.heights.step == Step::Roofs && z.host.heights.roofs == [true; 4] {
        goes_on(z, Step::Floors);
    }
}

fn floors(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights) {
    let feet = world.players_on_foot();
    let on = |who: ClientId, mark: usize| {
        let at = quest.floors[mark].at;
        let mut all = feet.iter();
        all.any(|(id, o)| {
            *id == who && flat(*o, at) < ON_MARK && (-30.0..50.0).contains(&(o[2] - at[2]))
        })
    };
    z.host.heights.stood.retain(|(who, mark)| on(*who, *mark));
    for (who, _) in &feet {
        for mark in (0..quest.floors.len()).filter(|m| on(*who, *m)) {
            let host = &mut z.host.heights;
            if host.stood.contains(&(*who, mark)) {
                continue;
            }
            host.stood.push((*who, mark));
            if host.order[..host.lit].contains(&mark) {
                continue;
            }
            let at = quest.floors[mark].at;
            if host.order[host.lit] == mark {
                show(world, &quest.floors[mark], at, true);
                play(world, tick, "zmb_sq_symbol_light", 2046, at);
                const TOLD: [&str; 4] = [
                    "vox_zmba_sidequest_sec_symbols_0",
                    "vox_zmba_sidequest_sec_symbols_1",
                    "vox_zmba_sidequest_sec_symbols_2",
                    "vox_zmba_sidequest_sec_symbols_3",
                ];
                let told = TOLD[host.lit.min(3)];
                host.lit += 1;
                diag::info!(Sim, "zombies: {} marks in their order", host.lit);
                says(z, &[told]);
            } else {
                host.lit = 0;
                for emblem in &quest.floors {
                    show(world, emblem, emblem.at, false);
                }
                play(world, tick, "zmb_sq_symbol_fade", 2046, at);
                diag::info!(Sim, "zombies: the wrong mark");
                says(z, &["vox_maxi_sidequest_sec_symbols_0"]);
            }
        }
    }
    if z.host.heights.lit == quest.floors.len() {
        goes_on(z, Step::Mouths);
    }
}

fn box_around(at: [f32; 3], wide: f32, tall: f32) -> ([f32; 3], [f32; 3]) {
    let by = [wide, wide, tall];
    (
        std::array::from_fn(|i| at[i] - by[i]),
        std::array::from_fn(|i| at[i] + by[i]),
    )
}

fn falls_out(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights, i: usize) {
    let tail = &quest.tails[i];
    play(world, tick, "zmb_sq_ball_ding", 2046, tail.origin);
    let flash = "maps/zombie_highrise/fx_highrise_sq_flash";
    effect(world, tick, flash, tail.origin);
    place(world, tail, sunk(tail), tail.angles);
    solid(world, tail, false);
    lies(world, tick, z, quest, i);
    // The dragon's tail catches fire.
    z.host.heights.sparks[i].1 = 0;
    sparks(z, i, 1);
    diag::info!(Sim, "zombies: ball {i} falls out of a dragon");
    if z.host.heights.balls.contains(&Ball::Away) {
        let lines = [
            "vox_zmba_sidequest_sec_symbols_4",
            "vox_maxi_sidequest_lion_balls_1",
            "vox_maxi_sidequest_lion_balls_2",
        ];
        says(z, &lines);
    } else {
        goes_on(z, Step::Sides);
    }
}

fn mouths(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Heights,
    heard: &[(String, secrets::Heard)],
) {
    for (i, tail) in quest.tails.iter().enumerate() {
        if z.host.heights.balls[i] != Ball::Away {
            continue;
        }
        let around = box_around(tail.origin, 14.0, 14.0);
        let hit = heard.iter().any(|(gun, what)| {
            SNIPERS.iter().any(|s| gun.starts_with(s))
                && matches!(what, secrets::Heard::Shot(..))
                && secrets::strikes_high(world, what, around)
        });
        if hit {
            falls_out(world, tick, z, quest, i);
        }
    }
}

/// Tramples put where they belong.
fn pads(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights, now: i32) {
    let all = gear::tramples(z);
    let on = |(spot, yaw): ([f32; 3], f32)| {
        all.iter().any(|(at, turned)| {
            let off = (turned - yaw + 180.0).rem_euclid(360.0) - 180.0;
            flat(*at, spot) < PAD_REACH && (at[2] - spot[2]).abs() < 60.0 && off.abs() < PAD_TURN
        })
    };
    let few = z.view.players.len() < 4;
    let wanted = [is_melted(z), z.host.heights.risen];
    let spots = [
        quest.flings.clone(),
        quest.throws.iter().map(|t| t.0).collect::<Vec<_>>(),
    ];
    for side in [RICHTOFEN, MAXIS] {
        if !wanted[side] {
            continue;
        }
        for (i, spot) in spots[side].iter().enumerate() {
            let host = &mut z.host.heights;
            let put = if side == RICHTOFEN {
                &mut host.flings
            } else {
                &mut host.throws
            };
            let here = on(*spot);
            if put[i] && !here && !few {
                put[i] = false;
            }
            if put[i] || !here {
                continue;
            }
            put[i] = true;
            let many = put.iter().filter(|p| **p).count();
            diag::info!(Sim, "zombies: {many} tramples in place for side {side}");
            play(world, tick, "zmb_sq_symbol_light", 2046, spot.0);
            // Whoever is too few to have four leaves one behind.
            if few {
                staffs::stands(world, PAD, spot.0, spot.1, now);
            }
            const RICHTOFENS: [&str; 4] = [
                "vox_zmba_sidequest_place_trample_1",
                "vox_zmba_sidequest_place_trample_2",
                "vox_zmba_sidequest_place_trample_3",
                "vox_zmba_sidequest_place_trample_4",
            ];
            const MAXISES: [&str; 4] = [
                "vox_maxi_sidequest_create_trample_1",
                "vox_maxi_sidequest_create_trample_2",
                "",
                "vox_maxi_sidequest_create_trample_3",
            ];
            let lines = [RICHTOFENS, MAXISES][side];
            if let Some(line) = lines.get(many - 1).filter(|l| !l.is_empty()) {
                says(z, &[line]);
            }
            if side == RICHTOFEN && many == quest.flings.len() {
                sparks(z, RICHTOFEN, 1);
            }
        }
    }
}

fn richtofens(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Heights,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    for (i, ball) in quest.balls.iter().enumerate() {
        let melted = z.host.heights.melted[i];
        if melted >= MELTS {
            if every(now, 900) {
                play(world, tick, "zmb_sq_ball_rotate_loop", 2046, ball.origin);
            }
            let turn = (now % 1_000) as f32 * 0.36;
            place(
                world,
                ball,
                ball.origin,
                [ball.angles[0], turn, ball.angles[2]],
            );
            continue;
        }
        if z.host.heights.balls[i] != Ball::Lies {
            continue;
        }
        let around = box_around(ball.origin, 24.0, 24.0);
        let hits = heard.iter().filter(|(gun, what)| {
            gun.starts_with("slipgun")
                && matches!(what, secrets::Heard::Shot(..))
                && secrets::strikes(world, what, around)
        });
        let hits = hits.count() as u32;
        if hits == 0 {
            continue;
        }
        let first = z.host.heights.melted == [0; 2];
        z.host.heights.melted[i] = (melted + hits).min(MELTS);
        if first {
            says(z, &["vox_zmba_sidequest_sliquif_balls_2"]);
        } else if melted < MELTS / 2 && melted + hits >= MELTS / 2 {
            says(z, &["vox_zmba_sidequest_sliquif_balls_3"]);
        }
        if melted + hits >= MELTS {
            turns(z, i);
        }
    }
    if z.host.heights.flung >= FLINGS {
        sparks(z, RICHTOFEN, 2);
        breathes(world, tick, z, RICHTOFEN);
    }
}

/// A ball has had enough and turns by itself.
fn turns(z: &mut Zombies, i: usize) {
    z.host.heights.melted[i] = MELTS;
    diag::info!(Sim, "zombies: ball {i} turns by itself");
    sparks(z, RICHTOFEN, 2);
    if is_melted(z) {
        let lines = [
            "vox_zmba_sidequest_sliquif_balls_4",
            "vox_zmba_sidequest_sliquif_balls_5",
            "vox_zmba_sidequest_place_trample_0",
        ];
        says(z, &lines);
    } else {
        says(z, &["vox_maxi_sidequest_fail_3"]);
    }
}

fn rise(z: &mut Zombies) {
    z.host.heights.risen = true;
    diag::info!(Sim, "zombies: the dead of the room are brought back");
    sparks(z, MAXIS, 2);
    let lines = [
        "vox_maxi_sidequest_reincar_zombie_3",
        "vox_maxi_sidequest_reincar_zombie_6",
        "vox_maxi_sidequest_create_trample_0",
    ];
    says(z, &lines);
}

fn lie_ready(z: &mut Zombies) {
    z.host.heights.bodies = BODIES;
    diag::info!(Sim, "zombies: enough of the dead lie in the room");
    sparks(z, MAXIS, 1);
    says(z, &["vox_maxi_sidequest_reincar_zombie_1"]);
}

fn maxises(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Heights,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    for at in std::mem::take(&mut z.host.heights.fallen) {
        let host = &mut z.host.heights;
        if host.bodies >= BODIES {
            break;
        }
        host.bodies = if quest.room.holds(at) {
            host.bodies + 1
        } else {
            0
        };
        match host.bodies {
            1 => says(z, &["vox_maxi_sidequest_reincar_zombie_0"]),
            BODIES => lie_ready(z),
            _ => {}
        }
    }
    if z.host.heights.bodies >= BODIES
        && !z.host.heights.risen
        && let Some(room) = quest.room.bounds
        && heard.iter().any(|(gun, what)| {
            let secrets::Heard::Shot(from, _) = what else {
                return false;
            };
            gun.starts_with("knife_ballistic")
                && gun.contains("_upgraded")
                && (quest.room.holds(*from) || secrets::strikes_high(world, what, room))
        })
    {
        play(
            world,
            tick,
            "zmb_sq_symbol_light",
            2046,
            quest.room.brush_middle().unwrap_or(quest.top),
        );
        rise(z);
    }
    for i in 0..z.host.heights.balls.len() {
        match z.host.heights.balls[i] {
            // Whoever had it is down or gone.
            Ball::Held(id) if !world.players_on_foot().iter().any(|p| p.0 == id) => {
                lies(world, tick, z, quest, i);
            }
            Ball::Thrown(body, way, since) => {
                let gone = now - since;
                let (leg, t) = (
                    gone / THROWN_MS,
                    (gone % THROWN_MS) as f32 / THROWN_MS as f32,
                );
                let way = if leg % 2 == 0 { way } else { [way[1], way[0]] };
                let [a, b] = way.map(|w| quest.throws[w].0.0);
                let up = THROWN_UP * 4.0 * t * (1.0 - t) + 24.0;
                let at = std::array::from_fn(|k| {
                    a[k] + (b[k] - a[k]) * t + if k == 2 { up } else { 0.0 }
                });
                crate::creatures::moves_to(world, body, at);
                if gone % THROWN_MS < crate::MATCH_TICK_MS as i32 {
                    play(world, tick, "zmb_highrise_launcher_launch", 2046, a);
                }
            }
            _ => {}
        }
    }
}

fn tower(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Heights,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let round = z.view.round;
    if let Some(since) = z.host.heights.rests_round {
        if round == since {
            return;
        }
        z.host.heights.rests_round = None;
    }
    if every(now, 2_000) {
        let hum = "zmb_sq_tower_powerup_loop_1";
        play(world, tick, hum, 2046, quest.top);
    }
    if now < z.host.heights.punched_ms {
        return;
    }
    let hit = (0..quest.legs.len()).find(|leg| {
        let around = box_around(quest.legs[*leg], 22.0, 60.0);
        heard.iter().any(|(_, what)| {
            let secrets::Heard::Stab(.., who) = what else {
                return false;
            };
            z.host.players.iter().any(|p| p.id == *who && p.tazer)
                && secrets::strikes(world, what, around)
        })
    });
    let Some(leg) = hit else {
        return;
    };
    let at = quest.legs[leg];
    let host = &mut z.host.heights;
    host.punched_ms = now + 700;
    if host.winds[host.legs] != leg {
        (host.legs, host.rests_round) = (0, Some(round));
        play(world, tick, "zmb_sq_leg_powerdown", 2046, at);
        diag::info!(Sim, "zombies: the wrong leg, until the next round");
        return;
    }
    host.legs += 1;
    let on = host.legs;
    play(world, tick, &format!("zmb_sq_leg_powerup_{on}"), 2046, at);
    diag::info!(Sim, "zombies: {on} legs on");
    if on == quest.legs.len() {
        ends(world, tick, z, quest, now);
    }
}

fn ends(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights, now: i32) {
    goes_on(z, Step::Done);
    let side = z.host.heights.side;
    let top = quest.top;
    play(world, tick, "zmb_sq_tower_powerup_start_2", 2046, top);
    let bolts = "maps/zombie_highrise/fx_highrise_sidequest_tower_bolts";
    effect(world, tick, bolts, [top[0], top[1], top[2] - 88.0]);
    let middle = [top[0], top[1], top[2] - 334.0];
    glows(world, WHOLE + side as u8, middle, now);
    for player in &mut z.view.players {
        player.perks = ZombiePerk::ALL.iter().fold(0, |bits, p| bits | p.bit());
    }
    for id in z.view.players.iter().map(|p| p.id).collect::<Vec<_>>() {
        wear_perks(world, z, id, true);
        if let Some(at) = world.player(id).map(|ps| ps.origin) {
            let flash = "maps/zombie_highrise/fx_highrise_sq_flash";
            effect(world, tick, flash, [at[0], at[1], at[2] + 40.0]);
            play(world, tick, "zmb_sq_fireball_end", 2046, at);
        }
    }
    let lines: &[&'static str] = match side {
        RICHTOFEN => &[
            "vox_zmba_sidequest_congratulate_0",
            "vox_zmba_sidequest_congratulate_1",
        ],
        _ => &["vox_maxi_sidequest_congratulate_0"],
    };
    says(z, lines);
}

/// One more spark along each dragon that has some to come.
fn burn(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Heights) {
    for (side, name) in ["ric", "max"].into_iter().enumerate() {
        let (left, next) = z.host.heights.sparks[side];
        if left == 0 {
            continue;
        }
        z.host.heights.sparks[side] = (left - 1, next + 1);
        if let Some((at, dir)) = quest.sparks[side].get(next) {
            let spark = format!("maps/zombie_highrise/fx_highrise_dragon_spark_{name}");
            effect_facing(world, tick, &spark, *at, *dir);
            play(world, tick, "zmb_sq_fireworks_start", 2046, *at);
        }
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
    let Some(quest) = &map.second.heights else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    if now >= z.host.heights.talks_ms
        && let Some(line) = z.host.heights.lines.pop_front()
    {
        announce(world, tick, line);
        z.host.heights.talks_ms = now + TALK_MS;
    }
    if every(now, 2_000) {
        burn(world, tick, z, quest);
    }
    roofs(world, tick, z, quest);
    let was = z.host.heights.step;
    match was {
        Step::Roofs | Step::Done => {}
        Step::Floors => floors(world, tick, z, quest),
        Step::Mouths => mouths(world, tick, z, quest, heard),
        Step::Sides => {
            pads(world, tick, z, quest, now);
            maxises(world, tick, z, quest, heard, now);
            if z.host.heights.step == Step::Sides {
                richtofens(world, tick, z, quest, heard, now);
            }
        }
        Step::Tower => tower(world, tick, z, quest, heard, now),
    }
    if z.host.heights.step == Step::Tower && !z.host.heights.glowing {
        z.host.heights.glowing = true;
        for [x, y, _] in quest.legs {
            glows(world, LEG + z.host.heights.side as u8, [x, y, 3_146.0], now);
        }
    }
}

/// Testing: what the step under way asks for is done. Of the two sides it
/// is Richtofen's for whoever stands by the balls, or Maxis's.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.heights else {
        return;
    };
    match z.host.heights.step {
        Step::Roofs => z.host.heights.roofs = [true; 4],
        Step::Floors => {
            z.host.heights.lit = quest.floors.len();
            for emblem in &quest.floors {
                show(world, emblem, emblem.at, true);
            }
        }
        Step::Mouths => {
            for i in 0..2 {
                if z.host.heights.balls[i] == Ball::Away {
                    falls_out(world, tick, z, quest, i);
                }
            }
        }
        Step::Sides => {
            let feet = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            if flat(feet, quest.balls[0].origin) < 250.0 {
                if let Some(i) = z.host.heights.melted.iter().position(|m| *m < MELTS) {
                    turns(z, i);
                } else if z.host.heights.flings.contains(&false) {
                    z.host.heights.flings.fill(true);
                } else {
                    z.host.heights.flung = FLINGS;
                }
            } else if z.host.heights.bodies < BODIES {
                lie_ready(z);
            } else if !z.host.heights.risen {
                rise(z);
            } else if z.host.heights.throws.contains(&false) {
                z.host.heights.throws.fill(true);
                for (spot, yaw) in quest.throws.iter().map(|t| t.0) {
                    staffs::stands(world, PAD, spot, yaw, now);
                }
            } else {
                let mut free = quest.throws.iter().enumerate().filter(|(i, _)| {
                    let used = |b: &Ball| matches!(b, Ball::Thrown(_, way, _) if way.contains(i));
                    !z.host.heights.balls.iter().any(used)
                });
                let pad = free.next().map(|f| f.0);
                let thrown = |b: &Ball| matches!(b, Ball::Thrown(..));
                let ball = z.host.heights.balls.iter().position(|b| !thrown(b));
                if let (Some(pad), Some(ball)) = (pad, ball) {
                    use_it(world, tick, z, id, HeightsUse::Takes(ball), now);
                    use_it(world, tick, z, id, HeightsUse::Throws(pad), now);
                }
            }
        }
        Step::Tower => ends(world, tick, z, quest, now),
        Step::Done => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_as_tall_as_asked() {
        let (lo, hi) = box_around([10.0, 20.0, 30.0], 5.0, 20.0);
        assert_eq!((lo, hi), ([5.0, 15.0, 10.0], [15.0, 25.0, 50.0]));
    }
}

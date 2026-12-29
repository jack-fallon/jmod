//! Moon's big quest: the four computers' game, the console behind its lids,
//! the black egg on its way to the pyramid, the tubes that take in souls, the
//! device put together in the bridge, and the rockets that go to Earth.

use std::collections::BTreeMap;

use super::secrets::{Heard, Prop, Props, strikes};
use super::*;
use crate::zombies_map::{Countdown, Push};

/// A map's speeds are miles an hour.
const MPH: f32 = 17.6;
const EGG_SPEED: f32 = 12.0 * MPH;
const ATTRACT_MS: i32 = 600;
const SOUNDS: [&str; 4] = ["evt_ss_e", "evt_ss_d", "evt_ss_c", "evt_ss_lo_g"];
/// Where the computers' own sounds come from.
const COMPUTERS: [f32; 3] = [-1006.3, 294.2, -93.7];
/// How long each game is and how many colours it starts with: the first
/// stage's, then the second's three.
const GAMES: [(usize, usize); 4] = [(6, 1), (6, 3), (7, 4), (8, 5)];
const RED: u8 = 0;
const GREEN: u8 = 1;
/// The lids are shut to whoever stands within the first of these.
const LIDS: [f32; 2] = [180.0, 512.0];
const PANELS_MS: i32 = 70_000;
/// All four buttons in this time.
const PRESSES_MS: i32 = 3_500;
const TUBE_RISES: f32 = 57.156;
const CAP_DROPS: f32 = 18.0;
const SOUL_MS: i32 = 500;
/// The minigun behind the pyramid's walls.
const ARMED_MS: i32 = 90_000;
/// About how long a line is.
const LINE_MS: i32 = 4_500;
const TYPES_MS: i32 = 150;
/// How often the terminal must be typed on, and what is said after; a `*` is
/// for whoever has the device.
const TYPING: [(i32, &[&str]); 6] = [
    (1, &["5_12*"]),
    (15, &["mcomp 5_13", "5_14*"]),
    (15, &["mcomp 5_15", "xcomp 5_16", "5_17*"]),
    (10, &["xcomp 5_18", "5_19*"]),
    (15, &["xcomp 5_20", "5_21*", "xcomp 5_22", "5_23*"]),
    (10, &["xcomp 5_24", "5_25*", "mcomp 5_26"]),
];
/// What Samantha says as the tubes fill, from how full on.
const PLEADS: [(f32, &str); 8] = [
    (0.1, "1"),
    (0.2, "1a"),
    (0.3, "2"),
    (0.4, "2a"),
    (0.5, "3"),
    (0.6, "3a"),
    (0.7, "4"),
    (0.9, "5"),
];
const REELS_MS: [i32; 6] = [40_000, 28_000, 29_000, 52_000, 37_000, 138_000];

const COMPUTER: u16 = 0;
const CONSOLE: u16 = 4;
const SWITCH: u16 = 8;
const WIRE: u16 = 9;
const WIRE_LAST: u16 = 10;
const DEVICE: u16 = 11;
const KEYS: u16 = 12;
const CHARGED: u16 = 13;
const DEVICE_LAST: u16 = 14;
const REEL: u16 = 15;
const PLAYER: u16 = 16;

/// What the computers are doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Screens {
    #[default]
    Off,
    /// About to show themselves.
    Pause,
    Attract,
    Show,
    Listen,
    Next,
    Wrong,
    Right,
}

#[derive(Clone, Debug, Default)]
struct Game {
    screens: Screens,
    since: i32,
    colours: Vec<u8>,
    /// How many of them are up now.
    count: usize,
    pressed: Vec<u8>,
    fails: u8,
    /// The last one that sounded.
    cued: Option<usize>,
    /// Lit by a hand, until then.
    lit: [i32; 4],
    /// Games won, the second stage's as well.
    won: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Lids {
    #[default]
    Shut,
    /// They go by who is near, and can be hacked.
    Wary,
    /// These must be hacked by then.
    Panels(Vec<usize>, i32),
    Open,
    /// All four pressed, then.
    Done(i32),
}

#[derive(Clone, Copy, Debug, Default)]
struct Egg {
    stone: usize,
    /// How far it is on its way to the next.
    far: f32,
    pushed: bool,
    waits: bool,
    turned: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum EggLast {
    #[default]
    No,
    /// Where it came to rest, for a bomb nobody knows about.
    Rests,
    Flung,
    /// Into a hole, since then.
    Pulled(i32, [f32; 3]),
    Gone(i32),
    There,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Tubes {
    #[default]
    Down,
    /// So many of them, since then.
    Up(usize, i32),
    Drains(usize, i32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Plates {
    #[default]
    Hang,
    Fall(i32),
    Lie,
    Pulled(i32, [f32; 3]),
    Gone(i32),
    /// Where the hole brought them, until this round is over.
    There(u16),
    Moon,
    Built,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Thing {
    Lies(usize),
    Held(ClientId),
    Placed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Device {
    /// The one who brought it still has it.
    #[default]
    Brought,
    /// In its place, with this much typed.
    Charging(usize, i32),
    Charged,
    Taken(ClientId),
    Last,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CountdownHost {
    game: Game,
    lids: Lids,
    /// How far they stand open.
    open: f32,
    hit: Vec<bool>,
    hit_ms: i32,
    egg: Option<Egg>,
    egg_home_ms: Option<i32>,
    egg_last: EggLast,
    /// Where the dead fell since last time.
    pub fallen: Vec<[f32; 3]>,
    tubes: Tubes,
    souls: Vec<i32>,
    /// On their way: from where, to which tube, since when.
    flying: Vec<([f32; 3], usize, i32, u16)>,
    flown: u16,
    /// Both sets have been full.
    full: usize,
    drained: usize,
    pleaded: usize,
    thrown_ms: Option<i32>,
    walls_ms: Option<i32>,
    walls_did: usize,
    plates: Plates,
    wire: Option<Thing>,
    device: Device,
    speaks_ms: i32,
    green: bool,
    swap: Option<(ClientId, i32)>,
    told: bool,
    /// When each rocket was raised.
    raised: Vec<i32>,
    raise_ms: Option<i32>,
    launch_ms: Option<i32>,
    launch_did: usize,
    over: bool,
    /// Who loses no perks any more.
    pub kept: Vec<ClientId>,
    /// Who speaks for the device: Richtofen where there is one.
    one: Option<ClientId>,
    order: Vec<usize>,
    reel: Option<Thing>,
    reels: usize,
    reel_ms: i32,
    lines: Vec<(i32, String, [f32; 3])>,
    out: BTreeMap<u16, ([f32; 3], [f32; 3])>,
    props: Props,
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn above(at: [f32; 3], up: f32) -> [f32; 3] {
    [at[0], at[1], at[2] + up]
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    math_iw4::vec3_length(std::array::from_fn(|i| a[i] - b[i]))
}

fn share(since: i32, now: i32, lasts: i32) -> f32 {
    ((now - since) as f32 / lasts as f32).clamp(0.0, 1.0)
}

fn around(at: [f32; 3], wide: f32) -> crate::zombies_map::Corners {
    (at.map(|v| v - wide), at.map(|v| v + wide))
}

/// A bomb of that name went off within `reach`: where.
fn went_off(heard: &[(String, Heard)], bomb: &str, at: [f32; 3], reach: f32) -> Option<[f32; 3]> {
    heard.iter().find_map(|(name, what)| match what {
        Heard::Blast(b) if name.contains(bomb) && apart(*b, at) < reach => Some(*b),
        _ => None,
    })
}

/// Whether something that was heard sends the egg on.
fn pushes(world: &FrameWorld, heard: &[(String, Heard)], push: Push, at: [f32; 3]) -> bool {
    let light = |name: &str| {
        first_of(world, &[name])
            .and_then(|w| world.weapon_combat_facts(w))
            .is_some_and(|f| matches!(f.weap_class, 3..=5))
    };
    heard.iter().any(|(name, what)| {
        let suits = match (push, what) {
            (Push::WaveGun, Heard::Shot(from, dir)) => {
                // It takes everything in front of it.
                let to: [f32; 3] = std::array::from_fn(|i| at[i] - from[i]);
                let far = math_iw4::vec3_length(to).max(1.0);
                let ahead = (0..3).map(|i| to[i] * dir[i]).sum::<f32>() / far;
                return name.starts_with("microwavegun_") && far < 1_500.0 && ahead > 0.97;
            }
            (Push::Knife, Heard::Stab(..)) => true,
            (Push::Grenade, Heard::Blast(_)) => ["grenade", "semtex", "frag"]
                .iter()
                .any(|n| name.contains(n)),
            (Push::Blast | Push::Light | Push::Heavy, Heard::Blast(_)) => {
                !name.contains("quantum") && !name.contains("black_hole")
            }
            (Push::Light, Heard::Shot(..)) => light(name),
            (Push::Heavy, Heard::Shot(..)) => !light(name),
            _ => false,
        };
        suits && strikes(world, what, around(at, 30.0))
    })
}

impl CountdownHost {
    fn say(&mut self, at_ms: i32, line: impl Into<String>, at: [f32; 3]) {
        self.lines.push((at_ms, line.into(), at));
    }

    /// Puts a thing somewhere, or away.
    fn show(
        &mut self,
        world: &mut FrameWorld,
        key: u16,
        piece: &Piece,
        to: Option<([f32; 3], [f32; 3])>,
    ) {
        let to = to.unwrap_or((sunk(piece), piece.angles));
        if self.out.insert(key, to) != Some(to) {
            place(world, piece, to.0, to.1);
        }
    }

    fn egg_at(&self, quest: &Countdown) -> Option<[f32; 3]> {
        match self.egg_last {
            EggLast::Flung => return Some(quest.flung),
            EggLast::Pulled(..) | EggLast::Gone(_) | EggLast::There => return None,
            EggLast::No | EggLast::Rests => {}
        }
        let egg = self.egg?;
        let from = quest.way.get(egg.stone)?.at;
        let Some(to) = quest.way.get(egg.stone + 1).map(|s| s.at) else {
            return Some(from);
        };
        Some(mix(from, to, (egg.far / apart(from, to).max(1.0)).min(1.0)))
    }

    /// How many souls each tube takes.
    fn holds(z: &Zombies, quest: &Countdown, tube: usize) -> i32 {
        let more = z.view.players.len().saturating_sub(1) as f32;
        (quest.tubes[tube].holds as f32 * (1.0 + more * 0.33)) as i32
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, quest: &Countdown) {
    let rng = world.combat_rng_mut();
    let wire = rng.next_index(quest.wires.len());
    let mut order: Vec<usize> = (0..quest.reels.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.next_index(i + 1));
    }
    let mut host = CountdownHost {
        hit: vec![false; quest.console.len()],
        souls: vec![0; quest.tubes.len()],
        wire: Some(Thing::Lies(wire)),
        reel: Some(Thing::Lies(order[0])),
        order,
        ..CountdownHost::default()
    };
    dress(world, z, &mut host, quest, 0);
    diag::info!(Sim, "zombies: the wire lies at {:.0?}", quest.wires[wire].0);
    z.host.secrets.countdown = host;
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], u16)> {
    let Some(quest) = &z.map.secrets.countdown else {
        return Vec::new();
    };
    let host = &z.host.secrets.countdown;
    let mut out = Vec::new();
    if host.game.screens != Screens::Off || host.game.won > 0 {
        out.extend((COMPUTER..).zip(&quest.buttons).map(|(i, at)| (*at, i)));
    }
    if host.lids == Lids::Open {
        let left = (CONSOLE..).zip(&quest.console).zip(&host.hit);
        out.extend(left.filter(|(_, hit)| !**hit).map(|((i, at), _)| (*at, i)));
    }
    if host.full >= 1 && host.thrown_ms.is_none() {
        out.push((quest.switch.origin, SWITCH));
    }
    match host.wire {
        Some(Thing::Lies(i)) => out.push((quest.wires[i].0, WIRE)),
        Some(Thing::Held(_)) if host.plates == Plates::Built => {
            out.push((above(quest.wire.origin, 30.0), WIRE_LAST));
        }
        _ => {}
    }
    match host.device {
        Device::Brought if host.wire == Some(Thing::Placed) && host.plates == Plates::Built => {
            out.push((quest.device.origin, DEVICE));
        }
        Device::Charging(..) if host.speaks_ms <= z.host.now_ms => out.push((quest.keys, KEYS)),
        Device::Charged if host.speaks_ms <= z.host.now_ms => {
            out.push((quest.device.origin, CHARGED));
        }
        Device::Taken(_) if host.full >= 2 => out.push((quest.device_last.0, DEVICE_LAST)),
        _ => {}
    }
    match host.reel {
        Some(Thing::Lies(i)) => out.push((quest.reels[i].0, REEL)),
        Some(Thing::Held(_)) if z.host.now_ms >= host.reel_ms => out.push((quest.player, PLAYER)),
        _ => {}
    }
    out
}

/// Whether `which` goes on for as long as it is held.
pub(super) fn is_typed(which: u16) -> bool {
    which == KEYS
}

/// The console's lids and the terminals that stand for them.
pub(super) fn hacks(z: &Zombies) -> Vec<([f32; 3], hacker::Hack)> {
    let Some(quest) = &z.map.secrets.countdown else {
        return Vec::new();
    };
    match &z.host.secrets.countdown.lids {
        Lids::Wary => quest
            .console
            .iter()
            .map(|at| (*at, hacker::Hack::Lids))
            .collect(),
        Lids::Panels(left, _) => left
            .iter()
            .map(|i| (quest.panels[*i].0, hacker::Hack::Panel(*i)))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn hacked(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    panel: Option<usize>,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.secrets.countdown else {
        return;
    };
    let host = &mut z.host.secrets.countdown;
    let feet = world
        .player(id)
        .map_or(quest.console_middle, |ps| ps.origin);
    let voice = who(world, id);
    match (panel, &mut host.lids) {
        (None, Lids::Wary) => {
            let rng = world.combat_rng_mut();
            let mut all: Vec<usize> = (0..quest.panels.len()).collect();
            let mut left = Vec::new();
            while left.len() < 4 && !all.is_empty() {
                left.push(all.swap_remove(rng.next_index(all.len())));
            }
            for i in &left {
                play(world, tick, "evt_sq_rbs_light_on", 2046, quest.panels[*i].1);
            }
            diag::info!(Sim, "zombies: the lids are hacked, terminals {left:?}");
            host.lids = Lids::Panels(left, now + PANELS_MS);
            host.say(now, "vox_mcomp_quest_step3_1", quest.console_middle);
            host.say(
                now + LINE_MS,
                format!("vox_plr_{voice}_quest_step3_9"),
                feet,
            );
        }
        (Some(i), Lids::Panels(left, _)) => {
            left.retain(|l| *l != i);
            let done = left.is_empty();
            play(world, tick, "evt_sq_rbs_light_off", 2046, quest.panels[i].1);
            let line = if done {
                12
            } else {
                10 + world.combat_rng_mut().next_index(2)
            };
            host.say(
                now + if done { LINE_MS } else { 500 },
                format!("vox_plr_{voice}_quest_step3_{line}"),
                feet,
            );
            if done {
                host.lids = Lids::Open;
                host.say(now, "vox_mcomp_quest_step5_26", quest.console_middle);
                diag::info!(Sim, "zombies: the console stays open");
            }
        }
        _ => {}
    }
}

/// Which of `these` somebody looks at most.
fn looked_at(ps: &playerstate_iw4::PlayerState, these: &[[f32; 3]]) -> Option<usize> {
    let eye = above(ps.origin, ps.view_height_current);
    let [pitch, yaw] = [ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians()];
    let dir = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ];
    let ahead = |at: &[f32; 3]| {
        let far = apart(*at, eye).max(1.0);
        (0..3).map(|i| (at[i] - eye[i]) * dir[i]).sum::<f32>() / far
    };
    (0..these.len()).max_by(|a, b| ahead(&these[*a]).total_cmp(&ahead(&these[*b])))
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    which: u16,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.secrets.countdown else {
        return;
    };
    let mut host = std::mem::take(&mut z.host.secrets.countdown);
    let feet = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let voice = who(world, id);
    let own = |line: &str| format!("vox_plr_{voice}_quest_step{line}");
    match which {
        COMPUTER..CONSOLE => {
            // They are close together: the one that is looked at.
            let i = world
                .player(id)
                .and_then(|ps| looked_at(ps, &quest.buttons))
                .unwrap_or(0);
            press(world, tick, &mut host.game, quest, i, now);
        }
        CONSOLE..SWITCH => {
            let i = usize::from(which - CONSOLE);
            if host.hit.iter().all(|hit| !hit) {
                host.hit_ms = now;
            }
            host.hit[i] = true;
            play(world, tick, "evt_sq_rbs_button", 2046, quest.console[i]);
            if host.hit.iter().all(|hit| *hit) {
                console_done(&mut host, now);
            }
        }
        SWITCH => throw(world, tick, &mut host, quest, now),
        WIRE => {
            host.wire = Some(Thing::Held(id));
            play(world, tick, "evt_grab_wire", 2046, feet);
            host.say(now + 500, own("5_7"), feet);
            diag::info!(Sim, "zombies: client {} has the wire", id.0);
        }
        WIRE_LAST => {
            host.wire = Some(Thing::Placed);
            for alias in [
                "evt_casimir_charge",
                "evt_sq_rbs_light_on",
                "evt_start_old_computer",
            ] {
                play(world, tick, alias, 2046, quest.wire.origin);
            }
            host.say(now + 500, own("5_8"), feet);
        }
        DEVICE => {
            host.device = Device::Charging(0, 0);
            play(world, tick, "evt_vril_connect", 2046, quest.device.origin);
            host.say(now + 500, own("5_9"), feet);
            diag::info!(Sim, "zombies: the device is in its place");
        }
        KEYS => type_on(world, tick, &mut host, quest, 1, now),
        CHARGED => {
            host.device = Device::Taken(id);
            play(world, tick, "evt_vril_remove", 2046, quest.device.origin);
            host.say(now + 500, own("5_27"), feet);
            diag::info!(Sim, "zombies: client {} has the charged device", id.0);
        }
        DEVICE_LAST => put_last(world, tick, z, &mut host, quest, id, now),
        REEL => {
            host.reel = Some(Thing::Held(id));
            play(world, tick, "zmb_powerup_grabbed", 2046, feet);
        }
        PLAYER => {
            let log = host.reels.min(REELS_MS.len() - 1);
            play(
                world,
                tick,
                &format!("vox_story_2_log_{}", log + 1),
                2046,
                quest.player,
            );
            host.reel_ms = now + REELS_MS[log];
            host.reels += 1;
            host.reel = (host.reels < REELS_MS.len())
                .then(|| Thing::Lies(host.order[host.reels % host.order.len()]));
            diag::info!(Sim, "zombies: log {} plays", log + 1);
        }
        _ => {}
    }
    z.host.secrets.countdown = host;
}

/// What `id` carries, counted from 1 in `CARRIED_PICTURES`.
pub(super) fn carries(z: &Zombies, id: ClientId) -> u8 {
    let host = &z.host.secrets.countdown;
    let held = Some(Thing::Held(id));
    match host.device {
        Device::Taken(by) if by == id => 6,
        _ if host.wire == held => 7,
        _ if host.reel == held => 8,
        Device::Brought if host.one == Some(id) => 5,
        _ => 0,
    }
}

fn press(
    world: &mut FrameWorld,
    tick: Tick,
    game: &mut Game,
    quest: &Countdown,
    i: usize,
    now: i32,
) {
    let idle = matches!(game.screens, Screens::Off | Screens::Listen);
    if !idle || game.lit[i] > now {
        return;
    }
    game.lit[i] = now + 300;
    play(world, tick, SOUNDS[i], 2046, quest.screens[i].origin);
    if game.screens == Screens::Listen {
        game.pressed.push(i as u8);
    }
}

fn console_done(host: &mut CountdownHost, now: i32) {
    host.lids = Lids::Done(now);
    host.hit.fill(false);
    diag::info!(Sim, "zombies: the way into the pyramid is open");
}

fn throw(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    host.thrown_ms = Some(now);
    play(world, tick, "zmb_switch_flip", 2046, quest.switch.origin);
    diag::info!(Sim, "zombies: the pyramid's switch is thrown");
}

fn type_on(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    presses: i32,
    now: i32,
) {
    let Device::Charging(stage, typed) = host.device else {
        return;
    };
    play(world, tick, "evt_typing_loop", 2046, quest.keys);
    let (wanted, lines) = TYPING[stage];
    if typed + presses < wanted {
        host.device = Device::Charging(stage, typed + presses);
        return;
    }
    let (who_says, feet) = speaker(world, host.one, quest.keys);
    let mut then = now;
    for line in lines {
        if let Some(own) = line.strip_suffix('*') {
            host.say(then, format!("vox_plr_{who_says}_quest_step{own}"), feet);
        } else if let Some((by, line)) = line.split_once(' ') {
            host.say(then, format!("vox_{by}_quest_step{line}"), quest.keys);
        }
        then += LINE_MS;
    }
    host.speaks_ms = then;
    // It turns green for a while in the middle, and for good at the end.
    host.green = matches!(stage, 2 | 5);
    host.device = if stage + 1 < TYPING.len() {
        Device::Charging(stage + 1, 0)
    } else {
        play(world, tick, "evt_extra_charge", 2046, quest.device.origin);
        Device::Charged
    };
    diag::info!(Sim, "zombies: part {} of the charging is done", stage + 1);
}

/// Whose voice, and where from.
fn speaker(world: &mut FrameWorld, one: Option<ClientId>, or: [f32; 3]) -> (u8, [f32; 3]) {
    match one.and_then(|id| Some((id, world.player(id)?.origin))) {
        Some((id, feet)) => (who(world, id), feet),
        None => (3, or),
    }
}

fn put_last(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    id: ClientId,
    now: i32,
) {
    host.device = Device::Last;
    host.tubes = Tubes::Drains(quest.tubes.len(), now);
    host.swap = Some((id, now + 4_000));
    z.view.blue_eyes = true;
    play(world, tick, "evt_vril_connect", 2046, quest.device_last.0);
    flush(world, tick, quest, quest.tubes.len());
    let feet = world.player(id).map_or(quest.device_last.0, |ps| ps.origin);
    let voice = who(world, id);
    host.say(now, format!("vox_plr_{voice}_quest_step6_7"), feet);
    host.say(now + LINE_MS, "vox_plr_4_quest_step6_10", quest.girl_up);
    diag::info!(Sim, "zombies: the device is at the pyramid");
}

fn flush(world: &mut FrameWorld, tick: Tick, quest: &Countdown, tubes: usize) {
    for tube in &quest.tubes[..tubes] {
        play(world, tick, "evt_souls_flush", 2046, tube.fill.origin);
        play(world, tick, "evt_tube_move_down", 2046, tube.fill.origin);
    }
}

fn begin_game(world: &mut FrameWorld, game: &mut Game, now: i32) {
    let (long, _) = GAMES[game.won.min(GAMES.len() - 1)];
    let rng = world.combat_rng_mut();
    game.colours.clear();
    while game.colours.len() < long {
        let next = rng.next_index(4) as u8;
        // None comes three times running.
        if !game.colours.ends_with(&[next, next]) {
            game.colours.push(next);
        }
    }
    game.fails = 0;
    turn(game, Screens::Pause, now);
}

fn turn(game: &mut Game, to: Screens, now: i32) {
    game.screens = to;
    game.since = now;
    game.cued = None;
    game.pressed.clear();
}

/// Which colour each computer is, and which cue that is.
fn screens_now(game: &Game, now: i32) -> ([Option<u8>; 4], Option<usize>) {
    let t = now - game.since;
    let mut out = [None; 4];
    let mut cue = None;
    match game.screens {
        Screens::Attract => {
            let k = (t / ATTRACT_MS) as usize;
            if k < 8 {
                let i = if k < 4 { k } else { 7 - k };
                out[i] = Some(i as u8);
                cue = Some(k);
            }
        }
        Screens::Show => {
            let last = game.count - 1;
            let k = ((t / 700) as usize).min(last);
            let lasts = if k == last { 1_000 } else { 500 };
            if t - k as i32 * 700 < lasts {
                out = [Some(game.colours[k]); 4];
                cue = Some(k);
            }
        }
        Screens::Wrong | Screens::Right if t % 250 < 200 => {
            out = [Some(if game.screens == Screens::Right {
                GREEN
            } else {
                RED
            }); 4];
        }
        Screens::Listen | Screens::Off => {
            out = std::array::from_fn(|i| (game.lit[i] > now).then_some(i as u8));
        }
        _ => {}
    }
    (out, cue)
}

/// Runs the computers' game; true once one is won.
fn play_game(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) -> bool {
    let near = world
        .players_on_foot()
        .into_iter()
        .find(|(_, at)| apart(*at, quest.screens[1].origin) < 500.0);
    let (voice, feet) = near.map_or((0, COMPUTERS), |(id, at)| (who(world, id), at));
    let game = &mut host.game;
    let t = now - game.since;
    let (_, cue) = screens_now(game, now);
    if let Some(k) = cue.filter(|_| cue != game.cued) {
        let colour = match game.screens {
            Screens::Attract => {
                if k < 4 {
                    k
                } else {
                    7 - k
                }
            }
            _ => usize::from(game.colours[k]),
        };
        play(world, tick, SOUNDS[colour], 2046, COMPUTERS);
    }
    game.cued = cue;
    let first = game.won == 0;
    let mut lines: Vec<(i32, String, [f32; 3])> = Vec::new();
    let mut says = |wait: i32, line: String, at: [f32; 3]| lines.push((now + wait, line, at));
    let own = |line: &str| format!("vox_plr_{voice}_quest_step{line}");
    let mut won = false;
    match game.screens {
        Screens::Off => {}
        Screens::Pause => {
            if t >= 500 {
                turn(game, Screens::Attract, now);
                game.count = GAMES[game.won].1;
                if first && near.is_some() {
                    says(2_400, "vox_mcomp_quest_step1_0".into(), COMPUTERS);
                    says(2_400 + LINE_MS, own("1_0"), feet);
                } else if game.won == 1 {
                    says(2_400, "vox_mcomp_quest_step7_0".into(), COMPUTERS);
                }
            }
        }
        Screens::Attract => {
            if t >= ATTRACT_MS * 8 + 500 {
                turn(game, Screens::Show, now);
            }
        }
        Screens::Show => {
            if t >= (game.count as i32 - 1) * 700 + 1_400 {
                turn(game, Screens::Listen, now);
            }
        }
        Screens::Listen => {
            let right = game.pressed.iter().zip(&game.colours).all(|(a, b)| a == b);
            if !right || t > game.count as i32 * 4_000 + 1_000 {
                turn(game, Screens::Wrong, now);
                game.lit = [0; 4];
                play(world, tick, "evt_ss_wrong", 2046, COMPUTERS);
                if first {
                    says(0, "vox_mcomp_quest_step1_1".into(), COMPUTERS);
                }
                says(LINE_MS, own(if first { "1_1" } else { "7_1" }), feet);
            } else if game.pressed.len() >= game.count {
                turn(game, Screens::Next, now);
            }
        }
        Screens::Next => {
            if t >= 1_000 {
                game.count += 1;
                let all = game.count > game.colours.len();
                turn(game, if all { Screens::Right } else { Screens::Show }, now);
                if all {
                    for (i, colour) in game.colours.iter().enumerate() {
                        says(
                            i as i32 * 200,
                            SOUNDS[usize::from(*colour)].to_owned(),
                            COMPUTERS,
                        );
                    }
                    let line = ["step1_2", "step7_2", "", "step7_4"][game.won];
                    if line.is_empty() {
                        says(0, "vox_mcomp_hack_success".into(), COMPUTERS);
                    } else {
                        says(0, format!("vox_mcomp_quest_{line}"), COMPUTERS);
                    }
                    match game.won {
                        0 => says(LINE_MS, own("1_2"), feet),
                        3 => says(LINE_MS, "vox_xcomp_quest_step7_5".into(), COMPUTERS),
                        _ => {}
                    }
                }
            }
        }
        Screens::Wrong => {
            if t >= 1_250 {
                game.fails += 1;
                if game.fails >= 4 {
                    begin_game(world, game, now);
                } else {
                    turn(game, Screens::Pause, now);
                }
            }
        }
        Screens::Right => {
            if t >= 1_250 {
                won = true;
            }
        }
    }
    host.lines.extend(lines);
    won
}

fn win_game(host: &mut CountdownHost, now: i32) {
    host.game.won += 1;
    turn(&mut host.game, Screens::Off, now);
    diag::info!(
        Sim,
        "zombies: game {} at the computers is won",
        host.game.won
    );
    if host.game.won == 1 {
        host.lids = Lids::Wary;
    } else {
        host.raise_ms = Some(now + 2_000);
    }
}

fn console(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    let nearest = world
        .players_on_foot()
        .iter()
        .map(|(_, at)| apart(*at, quest.console_middle))
        .fold(f32::MAX, f32::min);
    let wary = ((nearest - LIDS[0]) / (LIDS[1] - LIDS[0])).clamp(0.0, 1.0);
    let open = match &host.lids {
        Lids::Shut | Lids::Done(_) => 0.0,
        Lids::Wary | Lids::Panels(..) => wary,
        Lids::Open => 1.0,
    };
    if open == 0.0 && host.open > 0.0 {
        play(world, tick, "evt_sq_rbs_close", 2046, quest.console_middle);
        if host.lids == Lids::Wary {
            host.say(now, "vox_mcomp_quest_step3_0", quest.console_middle);
        }
    }
    host.open = open;
    if let Lids::Panels(left, until) = &host.lids {
        let step = crate::MATCH_TICK_MS as i32;
        let calls = [(50, 2), (40, 3), (30, 4), (20, 5), (10, 6), (5, 7)];
        if let Some((_, line)) = calls
            .iter()
            .find(|(s, _)| (0..step).contains(&(until - s * 1_000 - now + step - 1)))
        {
            for i in left {
                play(
                    world,
                    tick,
                    &format!("vox_mcomp_quest_step3_{line}"),
                    2046,
                    quest.panels[*i].1,
                );
            }
        }
        if now >= *until {
            diag::info!(Sim, "zombies: too late for the terminals");
            host.lids = Lids::Wary;
            host.say(now, "vox_mcomp_quest_step5_8", quest.console_middle);
        }
    }
    if host.lids == Lids::Open && host.hit.iter().any(|hit| *hit) && now - host.hit_ms > PRESSES_MS
    {
        host.hit.fill(false);
    }
}

fn door_open(z: &Zombies, at: [f32; 3]) -> bool {
    let far = |door: &crate::zombies_map::Door| {
        door.triggers
            .iter()
            .map(|t| flat(*t, at))
            .fold(f32::MAX, f32::min)
    };
    (0..z.map.doors.len())
        .min_by(|a, b| far(&z.map.doors[*a]).total_cmp(&far(&z.map.doors[*b])))
        .is_none_or(|i| z.view.open[i])
}

fn egg(
    world: &mut FrameWorld,
    tick: Tick,
    z: &Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    heard: &[(String, Heard)],
    now: i32,
) {
    let Some(mut egg) = host.egg else {
        if diggers::has_dug_tunnel(z) {
            host.egg = Some(Egg::default());
            diag::info!(
                Sim,
                "zombies: the black egg lies at {:.0?}",
                quest.way[0].at
            );
        }
        return;
    };
    if host.egg_home_ms.is_some() {
        return;
    }
    let mut left = EGG_SPEED * crate::MATCH_TICK_MS as f32 / 1_000.0;
    while left > 0.0 {
        let stone = &quest.way[egg.stone];
        if egg.far == 0.0 {
            if let Some(push) = stone.push.filter(|_| !egg.pushed) {
                if !pushes(world, heard, push, stone.at) {
                    break;
                }
                egg.pushed = true;
                play(world, tick, "evt_sq_blackegg_activate", 2046, stone.at);
                diag::info!(
                    Sim,
                    "zombies: {push:?} sends the egg on from {:.0?}",
                    stone.at
                );
            }
            let held = stone.door && !door_open(z, stone.at)
                || stone.console && !matches!(host.lids, Lids::Done(at) if now - at >= 1_000);
            if held {
                if !egg.waits {
                    play(world, tick, "evt_sq_blackegg_wait", 2046, stone.at);
                }
                egg.waits = true;
                break;
            }
            if egg.waits {
                egg.waits = false;
                play(world, tick, "evt_sq_blackegg_accel", 2046, stone.at);
            }
        }
        let Some(next) = quest.way.get(egg.stone + 1) else {
            break;
        };
        let long = apart(stone.at, next.at);
        let goes = left.min(long - egg.far);
        egg.far += goes.max(0.0);
        egg.turned += goes * 2.0;
        left -= goes.max(0.01);
        if egg.far >= long - 0.01 {
            egg = Egg {
                stone: egg.stone + 1,
                turned: egg.turned,
                ..Egg::default()
            };
            if next.push.is_some() {
                play(world, tick, "evt_sq_blackegg_stop", 2046, next.at);
            } else if next.bounces {
                play(world, tick, "evt_sq_blackegg_bounce", 2046, next.at);
            }
            if egg.stone + 1 == quest.way.len() {
                egg_home(world, tick, host, quest, now);
                break;
            }
        }
    }
    host.egg = Some(egg);
}

fn egg_home(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    host.egg_home_ms = Some(now);
    let at = quest.way[quest.way.len() - 1].at;
    play(world, tick, "evt_be_insert", 2046, at);
    effect(world, tick, "maps/zombie_moon/fx_moon_pyramid_egg", at);
    diag::info!(Sim, "zombies: the egg is in the pyramid");
}

fn raise_tubes(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    count: usize,
    now: i32,
) {
    host.tubes = Tubes::Up(count, now);
    host.souls.fill(0);
    for tube in &quest.tubes[..count] {
        play(world, tick, "evt_tube_move_up", 2046, tube.body.origin);
    }
    diag::info!(Sim, "zombies: {count} tubes rise");
}

/// Catches the souls of those who fell by a tube.
fn souls(
    world: &mut FrameWorld,
    tick: Tick,
    z: &Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    let fallen = std::mem::take(&mut host.fallen);
    let Tubes::Up(count, _) = host.tubes else {
        host.flying.clear();
        return;
    };
    let was_full = (0..count).all(|i| host.souls[i] >= CountdownHost::holds(z, quest, i));
    for at in fallen {
        let near = quest.tubes[..count].iter().position(|t| {
            flat(t.foot, at) < t.reach && (-24.0..t.high).contains(&(at[2] - t.foot[2]))
        });
        if let Some(i) = near.filter(|i| host.souls[*i] < CountdownHost::holds(z, quest, *i)) {
            host.flown = host.flown.wrapping_add(1) % 512;
            host.flying.push((above(at, 24.0), i, now, host.flown));
            play(world, tick, "evt_soul_release", 2046, at);
        }
    }
    let mut landed = Vec::new();
    host.flying.retain(|(_, i, since, _)| {
        let there = now - since >= SOUL_MS;
        if there {
            landed.push(*i);
        }
        !there
    });
    for i in landed {
        host.souls[i] = (host.souls[i] + 1).min(CountdownHost::holds(z, quest, i));
        play(
            world,
            tick,
            "evt_soul_impact",
            2046,
            quest.tubes[i].cap.origin,
        );
    }
    let all: i32 = (0..count).map(|i| CountdownHost::holds(z, quest, i)).sum();
    let have: i32 = host.souls[..count].iter().sum();
    if count > 1
        && let Some((from, line)) = PLEADS.get(host.pleaded)
        && have as f32 >= all as f32 * from
    {
        host.pleaded += 1;
        host.say(now, format!("vox_plr_4_quest_step6_{line}"), quest.girl_up);
    }
    let is_full = (0..count).all(|i| host.souls[i] >= CountdownHost::holds(z, quest, i));
    if is_full && !was_full {
        play(
            world,
            tick,
            "evt_souls_full",
            2046,
            quest.tubes[0].fill.origin,
        );
        host.full = if count > 1 { 2 } else { 1 };
        diag::info!(Sim, "zombies: the tubes are full");
    }
}

/// The pyramid comes apart, once its first tube is drained.
fn walls(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    let Some(since) = host.walls_ms else {
        return;
    };
    let middle = above(quest.girl.origin, 8.0);
    const WHEN: [i32; 4] = [0, 100, 3_600, 4_600];
    while let Some(at) = WHEN.get(host.walls_did)
        && now - since >= *at
    {
        match host.walls_did {
            0 => {
                effect(world, tick, "maps/zombie_moon/fx_moon_pyramid_drop", middle);
                play(world, tick, "evt_pyramid_open", 2046, middle);
            }
            1 => effect(
                world,
                tick,
                "maps/zombie_moon/fx_moon_pyramid_opening",
                middle,
            ),
            2 => {
                effect(
                    world,
                    tick,
                    "maps/zombie/fx_zmb_blackhole_flare_marker",
                    quest.girl.origin,
                );
                let (voice, feet) = speaker(world, host.one, middle);
                host.say(
                    now + LINE_MS,
                    format!("vox_plr_{voice}_quest_step4_3"),
                    feet,
                );
            }
            _ => {
                let up: Vec<ClientId> = z
                    .view
                    .players
                    .iter()
                    .filter(|p| !p.down)
                    .map(|p| p.id)
                    .collect();
                for id in up {
                    hand_minigun(world, z, id, now);
                    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.as_mut()) {
                        busy.until_ms = now + ARMED_MS;
                    }
                }
                diag::info!(Sim, "zombies: she is found");
            }
        }
        host.walls_did += 1;
    }
}

fn fall_lasts(quest: &Countdown) -> i32 {
    let long = |f: &Vec<(([f32; 3], [f32; 3]), f32)>| f.iter().map(|p| p.1).sum::<f32>();
    (quest.falls.iter().map(long).fold(0.0, f32::max) * 1_000.0) as i32
}

fn plates(
    world: &mut FrameWorld,
    tick: Tick,
    z: &Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    heard: &[(String, Heard)],
    now: i32,
) {
    let lie = quest.falls[0]
        .last()
        .map_or(quest.plates[0].origin, |l| l.0.0);
    host.plates = match host.plates {
        Plates::Hang => {
            let middle = above(quest.plates[0].origin, -20.0);
            let hit = heard.iter().any(|(name, what)| {
                matches!(what, Heard::Blast(_))
                    && !name.contains("black_hole")
                    && strikes(world, what, around(middle, 40.0))
            });
            if !hit {
                return;
            }
            let (voice, feet) = speaker(world, host.one, middle);
            host.say(now + 1_000, format!("vox_plr_{voice}_quest_step5_0"), feet);
            diag::info!(Sim, "zombies: the plates come down");
            Plates::Fall(now)
        }
        Plates::Fall(since) if now - since >= fall_lasts(quest) => {
            play(world, tick, "evt_clank", 2046, lie);
            Plates::Lie
        }
        Plates::Lie => match went_off(heard, "black_hole_bomb", lie, 140.0) {
            Some(at) => Plates::Pulled(now, above(at, 50.0)),
            None => return,
        },
        Plates::Pulled(since, to) if now - since >= 4_000 => {
            play(world, tick, "zmb_gersh_teleporter_out", 2046, to);
            Plates::Gone(now)
        }
        Plates::Gone(since) if now - since >= 1_000 => {
            let there = quest.plates_at[0][0].0;
            play(world, tick, "zmb_gersh_teleporter_go", 2046, there);
            play(world, tick, "evt_clank", 2046, there);
            effect(world, tick, "maps/zombie/fx_zmb_blackhole_implode", there);
            Plates::There(z.view.round)
        }
        Plates::There(round) if z.view.round > round => {
            diag::info!(Sim, "zombies: the plates are on the Moon");
            Plates::Moon
        }
        Plates::Moon
            if went_off(heard, "quantum_bomb", quest.plates_at[1][0].0, 128.0).is_some() =>
        {
            build(world, tick, host, quest, now);
            Plates::Built
        }
        same => same,
    };
}

fn build(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    host.plates = Plates::Built;
    let at = quest.plates_at[2][0].0;
    play(world, tick, "evt_clank", 2046, at);
    let (voice, feet) = speaker(world, host.one, at);
    host.say(now + 1_000, format!("vox_plr_{voice}_quest_step5_4"), feet);
    diag::info!(Sim, "zombies: the plates are at the terminal");
}

fn egg_after(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    heard: &[(String, Heard)],
    now: i32,
) {
    let rests = quest.way[quest.way.len() - 1].at;
    host.egg_last = match host.egg_last {
        EggLast::Rests if went_off(heard, "quantum_bomb", rests, 164.0).is_some() => {
            diag::info!(Sim, "zombies: the egg is flung to the computers");
            EggLast::Flung
        }
        EggLast::Flung => match went_off(heard, "black_hole_bomb", quest.flung, 140.0) {
            Some(at) => EggLast::Pulled(now, above(at, 50.0)),
            None => return,
        },
        EggLast::Pulled(since, to) if now - since >= 4_000 => {
            play(world, tick, "zmb_gersh_teleporter_out", 2046, to);
            EggLast::Gone(now)
        }
        EggLast::Gone(since) if now - since >= 1_000 => {
            egg_aboard(world, tick, host, quest, now);
            return;
        }
        same => same,
    };
}

fn egg_aboard(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    host.egg_last = EggLast::There;
    for rocket in &quest.rockets {
        let at = above(rocket.body.origin, 2_500.0);
        effect(world, tick, "maps/zombie/fx_zmb_blackhole_implode", at);
    }
    play(world, tick, "zmb_gersh_teleporter_go", 2046, quest.flung);
    let (voice, feet) = speaker(world, host.one, quest.flung);
    host.say(now + 2_000, format!("vox_plr_{voice}_quest_step8_2"), feet);
    diag::info!(Sim, "zombies: the egg is aboard");
}

/// Every perk the map sells, for good.
fn give_all(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut CountdownHost,
    id: ClientId,
) {
    let sold = z
        .map
        .perks
        .iter()
        .fold(0, |all, machine| all | machine.perk.bit());
    let Some(player) = z.player_mut(id) else {
        return;
    };
    player.perks |= sold;
    wear_perks(world, z, id, true);
    if !host.kept.contains(&id) {
        host.kept.push(id);
    }
    if let Some(feet) = world.player(id).map(|ps| ps.origin) {
        play(world, tick, "evt_sq_bag_gain_perks", id.0 as i32, feet);
    }
}

fn launch(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, host: &mut CountdownHost, now: i32) {
    let Some(since) = host.launch_ms else {
        return;
    };
    let when = if z.host.hurried {
        [0, 4_000, 6_000, 8_000, 10_000]
    } else {
        [0, 10_000, 40_000, 70_000, 72_000]
    };
    while let Some(at) = when.get(host.launch_did)
        && now - since >= *at
    {
        match host.launch_did {
            0 => announce(world, tick, "vox_xcomp_quest_step8_4"),
            1 => {
                diag::info!(Sim, "zombies: the rockets are off");
                announce(world, tick, "evt_rocket_launch");
            }
            2 => announce(world, tick, "vox_xcomp_quest_step8_5"),
            3 => {
                announce(world, tick, "evt_earth_explode");
                let earth = z.map.secrets.countdown.as_ref().map(|q| q.earths[0].origin);
                if let Some(at) = earth {
                    effect(world, tick, "maps/zombie_moon/fx_earth_destroyed", at);
                }
            }
            _ => {
                announce(world, tick, "vox_xcomp_quest_laugh");
                host.over = true;
                let ids: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
                for (i, id) in ids.iter().enumerate() {
                    give_all(world, tick, z, host, *id);
                    let voice = who(world, *id);
                    let feet = world.player(*id).map_or([0.0; 3], |ps| ps.origin);
                    let wait = 12_000 + i as i32 * 5_000;
                    host.say(now + wait, format!("vox_plr_{voice}_quest_step8_9"), feet);
                }
                diag::info!(Sim, "zombies: Moon's quest is done");
            }
        }
        host.launch_did += 1;
    }
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Countdown,
    heard: &[(String, Heard)],
    now: i32,
) {
    let mut host = std::mem::take(&mut z.host.secrets.countdown);
    let due: Vec<_> = host.lines.extract_if(.., |l| now >= l.0).collect();
    for (_, line, at) in due {
        play(world, tick, &line, 2046, at);
    }
    let ids: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
    host.one = ids
        .iter()
        .copied()
        .find(|id| who(world, *id) == 3)
        .or(ids.first().copied());
    // What somebody took with them turns up again.
    let gone = |thing: &Option<Thing>| matches!(thing, Some(Thing::Held(id)) if !ids.contains(id));
    if gone(&host.wire) {
        host.wire = Some(Thing::Lies(
            world.combat_rng_mut().next_index(quest.wires.len()),
        ));
    }
    if gone(&host.reel) {
        host.reel = Some(Thing::Lies(host.order[host.reels % host.order.len()]));
    }
    if let Device::Taken(id) = host.device
        && !ids.contains(&id)
        && let Some(one) = host.one
    {
        host.device = Device::Taken(one);
    }

    if z.view.power && host.game.won == 0 && host.game.screens == Screens::Off {
        begin_game(world, &mut host.game, now);
    }
    if play_game(world, tick, &mut host, quest, now) {
        win_game(&mut host, now);
        if (2..GAMES.len()).contains(&host.game.won) {
            begin_game(world, &mut host.game, now + 2_000);
        }
    }
    console(world, tick, &mut host, quest, now);
    egg(world, tick, z, &mut host, quest, heard, now);
    plates(world, tick, z, &mut host, quest, heard, now);

    if host.egg_home_ms.is_some_and(|at| now - at >= 4_000)
        && host.tubes == Tubes::Down
        && host.drained == 0
    {
        raise_tubes(world, tick, &mut host, quest, 1, now);
    }
    let taken = matches!(host.device, Device::Taken(_));
    let near = world
        .players_on_foot()
        .iter()
        .any(|(_, at)| apart(*at, quest.device_last.0) < 240.0);
    if taken && near && host.walls_did == 4 && host.tubes == Tubes::Down && host.drained == 1 {
        raise_tubes(world, tick, &mut host, quest, quest.tubes.len(), now);
        let (voice, feet) = speaker(world, host.one, quest.device_last.0);
        host.say(now, format!("vox_plr_{voice}_quest_step6_0"), feet);
    }
    souls(world, tick, z, &mut host, quest, now);
    if let Some(thrown) = host.thrown_ms
        && now - thrown >= 1_300
        && matches!(host.tubes, Tubes::Up(1, _))
    {
        effect(
            world,
            tick,
            "env/electrical/fx_elec_wire_spark_burst",
            quest.sparks,
        );
        host.tubes = Tubes::Drains(1, now);
        flush(world, tick, quest, 1);
    }
    if let Tubes::Drains(count, since) = host.tubes
        && now - since >= 4_000
    {
        host.tubes = Tubes::Down;
        host.drained = if count > 1 { 2 } else { 1 };
        for tube in &quest.tubes[..count] {
            play(world, tick, "evt_tube_stop", 2046, tube.body.origin);
        }
        if count == 1 {
            host.walls_ms = Some(now);
        }
    }
    walls(world, tick, z, &mut host, quest, now);

    if let Some((id, at)) = host.swap {
        if host.drained == 2 && !host.kept.contains(&id) && now >= at {
            play(world, tick, "evt_soul_release", 2046, quest.girl_up);
            give_all(world, tick, z, &mut host, id);
            host.say(now + 1_000, "vox_plr_4_quest_step6_12", quest.device_last.0);
            diag::info!(Sim, "zombies: she and client {} have changed places", id.0);
        }
        if host.egg_last == EggLast::No && now - at >= 3_000 && host.egg_home_ms.is_some() {
            host.egg_last = EggLast::Rests;
            let rests = quest.way[quest.way.len() - 1].at;
            play(world, tick, "evt_be_insert", 2046, rests);
            effect(world, tick, "maps/zombie_moon/fx_moon_pyramid_egg", rests);
        }
        if !host.told && now - at >= 6_000 {
            host.told = true;
            let near = quest.device_last.0;
            host.say(now, "vox_plr_3_quest_step6_9", near);
            host.say(now + 2_300, "vox_plr_3_quest_step6_11", near);
            host.say(now + 12_800, "vox_xcomp_quest_step6_14", near);
            begin_game(world, &mut host.game, now + 15_000);
        }
    }
    egg_after(world, tick, &mut host, quest, heard, now);
    if host.raise_ms.is_some_and(|at| now >= at) {
        host.raise_ms = None;
        raise(world, tick, &mut host, quest, now);
    }
    if host.raised.len() == quest.rockets.len()
        && host.egg_last == EggLast::There
        && host.launch_ms.is_none()
        && host.raised.iter().all(|at| now - at >= 5_000)
    {
        host.launch_ms = Some(now);
    }
    launch(world, tick, z, &mut host, now);
    dress(world, z, &mut host, quest, now);
    z.host.secrets.countdown = host;
}

fn raise(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    if let Some(rocket) = quest.rockets.get(host.raised.len()) {
        play(world, tick, "evt_rocket_move_up", 2046, rocket.raised);
        host.raised.push(now);
        diag::info!(Sim, "zombies: rocket {} rises", host.raised.len());
    }
}

/// Where a rocket is, and whether it burns; none once it is out of sight.
fn rocket_at(
    z: &Zombies,
    host: &CountdownHost,
    quest: &Countdown,
    i: usize,
    now: i32,
) -> Option<([f32; 3], bool)> {
    let rocket = &quest.rockets[i];
    let Some(raised) = host.raised.get(i) else {
        return Some((rocket.body.origin, false));
    };
    let stands = mix(
        rocket.body.origin,
        rocket.raised,
        share(*raised, now, 4_000),
    );
    let wait = if z.host.hurried { 4_000 } else { 10_000 };
    let Some(t) = host
        .launch_ms
        .map(|at| (now - at - wait - 300 * i as i32) as f32 / 1_000.0)
        .filter(|t| *t > 0.0)
    else {
        return Some((stands, false));
    };
    let mut left = t;
    for leg in rocket.way.windows(2) {
        let speed = ((leg[0].1 + leg[1].1) / 2.0 * MPH).max(10.0);
        let lasts = apart(leg[0].0, leg[1].0) / speed;
        if left < lasts {
            return Some((mix(leg[0].0, leg[1].0, left / lasts), true));
        }
        left -= lasts;
    }
    None
}

/// Testing: whatever comes next is done.
pub(super) fn hurry(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Countdown,
    now: i32,
) {
    if !z.view.power {
        diag::info!(Sim, "zombies: nothing of it happens without power");
        return;
    }
    z.host.hurried = true;
    let id = z.view.players.first().map(|p| p.id);
    let mut host = std::mem::take(&mut z.host.secrets.countdown);
    let fill = |host: &mut CountdownHost, z: &Zombies| {
        if let Tubes::Up(count, _) = host.tubes {
            for i in 0..count {
                // One short, so that one of the dead must still go in.
                host.souls[i] = CountdownHost::holds(z, quest, i) - 1;
                host.fallen.push(quest.tubes[i].foot);
            }
        }
    };
    let plates_left = host.plates != Plates::Built;
    if host.game.won == 0 {
        win_game(&mut host, now);
    } else if !matches!(host.lids, Lids::Done(_)) {
        match (&host.lids, id) {
            (Lids::Open, _) => console_done(&mut host, now),
            (Lids::Panels(left, _), Some(id)) => {
                let panel = left.first().copied();
                z.host.secrets.countdown = host;
                return hacked(world, tick, z, id, panel, now);
            }
            (_, Some(id)) => {
                z.host.secrets.countdown = host;
                return hacked(world, tick, z, id, None, now);
            }
            _ => {}
        }
    } else if host.egg_home_ms.is_none() {
        // It turns up, then goes from one wait for a push to the next.
        let stone = host.egg.map_or(0, |egg| {
            let next = quest
                .way
                .iter()
                .skip(egg.stone + 1)
                .position(|s| s.push.is_some());
            next.map_or(quest.way.len() - 2, |n| egg.stone + 1 + n)
        });
        host.egg = Some(Egg {
            stone,
            ..Egg::default()
        });
    } else if host.full == 0 {
        fill(&mut host, z);
    } else if host.thrown_ms.is_none() {
        throw(world, tick, &mut host, quest, now);
    } else if host.walls_did < 4 {
        // Still coming apart.
    } else if plates_left {
        build(world, tick, &mut host, quest, now);
    } else if host.wire != Some(Thing::Placed) {
        host.wire = Some(Thing::Placed);
    } else if host.device == Device::Brought {
        host.device = Device::Charging(0, 0);
    } else if matches!(host.device, Device::Charging(..)) {
        type_on(world, tick, &mut host, quest, 20, now);
    } else if let (Device::Charged, Some(id)) = (host.device, id) {
        host.device = Device::Taken(id);
    } else if host.full == 1 {
        if host.tubes == Tubes::Down {
            raise_tubes(world, tick, &mut host, quest, quest.tubes.len(), now);
        } else {
            fill(&mut host, z);
        }
    } else if let (Device::Taken(_), Some(id)) = (host.device, id) {
        put_last(world, tick, z, &mut host, quest, id, now);
    } else if host.egg_last == EggLast::Rests {
        host.egg_last = EggLast::Flung;
    } else if host.egg_last == EggLast::Flung {
        egg_aboard(world, tick, &mut host, quest, now);
    } else if host.told && host.game.won < GAMES.len() {
        win_game(&mut host, now);
        host.raise_ms = Some(now);
        if host.game.won < GAMES.len() {
            begin_game(world, &mut host.game, now + 2_000);
        }
    }
    z.host.secrets.countdown = host;
}

/// What there is to see of it now.
fn dress(
    world: &mut FrameWorld,
    z: &Zombies,
    host: &mut CountdownHost,
    quest: &Countdown,
    now: i32,
) {
    let lies = |piece: &Piece| (piece.origin, piece.angles);
    let mut lights: Vec<Prop> = Vec::new();

    let (lit, _) = screens_now(&host.game, now);
    for (i, screen) in quest.screens.iter().enumerate() {
        let key = i as u16 * 5;
        host.show(world, key, screen, lit[i].is_none().then(|| lies(screen)));
        for (c, model) in quest.lit[i].iter().enumerate() {
            let on = lit[i] == Some(c as u8);
            host.show(world, key + 1 + c as u16, model, on.then(|| lies(model)));
        }
    }

    for (i, lid) in quest.lids.iter().enumerate() {
        let mut angles = lid.angles;
        angles[2] -= 180.0 * host.open;
        host.show(world, 20 + i as u16, lid, Some((lid.origin, angles)));
        if host.hit[i] {
            lights.push((i as u16, CONSOLE_GLOW, quest.console[i], [0.0; 2]));
        }
    }
    if let Lids::Panels(left, _) = &host.lids {
        lights.extend(
            left.iter()
                .map(|i| (8 + *i as u16, LAMP_GREEN, quest.panels[*i].1, [0.0; 2])),
        );
    }
    let turned = match host.lids {
        Lids::Done(at) => 180.0 * share(at, now, 1_000),
        _ => 0.0,
    };
    let mut angles = quest.cover.angles;
    angles[2] += turned;
    host.show(world, 24, &quest.cover, Some((quest.cover.origin, angles)));

    let egg = match host.egg_last {
        EggLast::Pulled(since, to) => Some(mix(quest.flung, to, share(since + 1_000, now, 3_000))),
        _ => host.egg_at(quest),
    };
    let spun = host.egg.map_or(0.0, |e| e.turned);
    host.show(
        world,
        25,
        &quest.egg,
        egg.map(|at| {
            (
                at,
                [quest.egg.angles[0], quest.egg.angles[1] + spun % 360.0, 0.0],
            )
        }),
    );

    for (i, tube) in quest.tubes.iter().enumerate() {
        let key = 30 + i as u16 * 3;
        let (up, full, there) = match host.tubes {
            Tubes::Up(count, since) if i < count => (share(since, now, 1_000), 1.0, true),
            Tubes::Drains(count, since) if i < count => (
                1.0 - share(since + 2_000, now, 2_000),
                1.0 - share(since, now, 1_500),
                true,
            ),
            _ => (0.0, 0.0, false),
        };
        let body = above(tube.body.origin, TUBE_RISES * up);
        host.show(world, key, &tube.body, Some((body, tube.body.angles)));
        let cap = above(tube.cap.origin, CAP_DROPS * (1.0 - up));
        host.show(
            world,
            key + 1,
            &tube.cap,
            there.then_some((cap, tube.cap.angles)),
        );
        let have = host.souls[i] as f32 / CountdownHost::holds(z, quest, i).max(1) as f32 * full;
        let bottom = [
            tube.fill.origin[0],
            tube.fill.origin[1],
            tube.body.origin[2] + 56.0,
        ];
        let level = mix(bottom, tube.fill.origin, have);
        host.show(
            world,
            key + 2,
            &tube.fill,
            (there && have > 0.0).then_some((level, tube.fill.angles)),
        );
    }
    for (from, tube, since, key) in &host.flying {
        let to = above(quest.tubes[*tube].cap.origin, -12.0);
        lights.push((
            1_000 + key,
            RAY_WEAK,
            mix(*from, to, share(*since, now, SOUL_MS)),
            [0.0; 2],
        ));
    }

    let mut angles = quest.switch.angles;
    angles[2] -= 90.0 * host.thrown_ms.map_or(0.0, |at| share(at, now, 300));
    host.show(
        world,
        45,
        &quest.switch,
        Some((quest.switch.origin, angles)),
    );
    for (i, (wall, to)) in quest.walls.iter().enumerate() {
        let (mut at, mut angles) = lies(wall);
        if let Some(since) = host.walls_ms {
            at[2] -= 4.0 * share(since, now, 100);
            angles = mix(angles, *to, share(since + 100, now, 3_500));
            let sink = above(quest.sinks_to, 48.0);
            let far = apart(sink, at).max(1.0);
            at = mix(at, sink, 200.0 / far * share(since + 3_600, now, 2_000));
        }
        host.show(world, 46 + i as u16, wall, Some((at, angles)));
    }
    let found = host.walls_ms.filter(|at| now - at >= 3_600).map(|at| {
        let t = now - at - 3_600;
        let mut up = mix(quest.girl.origin, quest.girl_up, share(0, t, 3_000));
        if t > 3_000 {
            up[2] += 7.0 * ((t - 3_000) as f32 * 0.075).to_radians().sin();
        }
        (up, quest.girl.angles)
    });
    host.show(world, 50, &quest.girl, found);
    if let Some((id, at)) = host.swap.filter(|s| (0..500).contains(&(now - s.1)))
        && let Some(feet) = world.player(id).map(|ps| above(ps.origin, 24.0))
    {
        let t = share(at, now, 500);
        let her = above(quest.girl_up, 24.0);
        lights.push((900, SOUL_TRAIL, mix(feet, her, t), [0.0; 2]));
        lights.push((901, SOUL_TRAIL, mix(her, feet, t), [0.0; 2]));
    }

    for (i, plate) in quest.plates.iter().enumerate() {
        let down = quest.falls[i].last().map_or(lies(plate), |l| l.0);
        let at = match host.plates {
            Plates::Hang => Some(lies(plate)),
            Plates::Fall(since) => {
                let mut left = (now - since) as f32 / 1_000.0;
                let mut from = lies(plate);
                let mut at = None;
                for (to, lasts) in &quest.falls[i] {
                    if left < *lasts {
                        let t = left / lasts;
                        at = Some((mix(from.0, to.0, t), mix(from.1, to.1, t)));
                        break;
                    }
                    left -= lasts;
                    from = *to;
                }
                at.or(Some(down))
            }
            Plates::Lie => Some(down),
            Plates::Pulled(since, to) => {
                Some((mix(down.0, to, share(since + 1_000, now, 3_000)), down.1))
            }
            Plates::Gone(_) => None,
            Plates::There(_) => Some(quest.plates_at[0][i]),
            Plates::Moon => Some(quest.plates_at[1][i]),
            Plates::Built => Some(quest.plates_at[2][i]),
        };
        host.show(world, 51 + i as u16, plate, at);
    }
    let wire = match host.wire {
        Some(Thing::Lies(i)) => Some(quest.wires[i]),
        Some(Thing::Placed) => Some(lies(&quest.wire)),
        _ => None,
    };
    host.show(world, 53, &quest.wire, wire);
    let bob = 2.0 * (now as f32 * 0.1).to_radians().sin();
    let device = match host.device {
        Device::Charging(..) | Device::Charged => {
            Some((above(quest.device.origin, bob), quest.device.angles))
        }
        Device::Last => Some(quest.device_last),
        _ => None,
    };
    host.show(world, 54, &quest.device, device);
    if let Some((at, _)) = device.filter(|_| !matches!(host.device, Device::Charging(..))) {
        lights.push((902, VRIL_GLOW, at, [0.0; 2]));
    }
    let on = host.device != Device::Brought;
    host.show(
        world,
        55,
        &quest.terminal,
        (!on).then(|| lies(&quest.terminal)),
    );
    for (i, model) in quest.terminal_lit.iter().enumerate() {
        let shown = on && (i == 1) == host.green;
        host.show(world, 56 + i as u16, model, shown.then(|| lies(model)));
    }

    for (i, rocket) in quest.rockets.iter().enumerate() {
        let at = rocket_at(z, host, quest, i, now);
        host.show(
            world,
            60 + i as u16,
            &rocket.body,
            at.map(|(at, _)| (at, rocket.body.angles)),
        );
        if let Some((at, true)) = at {
            lights.push((910 + i as u16, BOOSTER, at, [0.0; 2]));
        }
    }
    let reel = match host.reel {
        Some(Thing::Lies(i)) if now >= host.reel_ms => Some(quest.reels[i]),
        _ => None,
    };
    host.show(world, 63, &quest.reel, reel);
    // Nobody sees the Earth from the Earth.
    let up = world
        .players_on_foot()
        .iter()
        .any(|(_, at)| !crate::zombies_map::on_earth(*at));
    for (i, earth) in quest.earths.iter().enumerate() {
        let shown = up && (i == 1) == host.over;
        // As wide as a sky: put away like the rest it would still show.
        let away = ([0.0, 0.0, -900_000.0], earth.angles);
        host.show(
            world,
            64 + i as u16,
            earth,
            Some(if shown { lies(earth) } else { away }),
        );
    }
    host.props.set(world, now, &lights);
}

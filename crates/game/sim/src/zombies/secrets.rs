//! Finding what a map hides.

use super::*;
use crate::zombies_map::{Casimir, Corners, Secrets};

const HIDDEN_REACH: f32 = 64.0;
/// How near a blast sets something off.
const BLAST_REACH: f32 = 90.0;
const LINE_GAP_MS: i32 = 7_000;
/// Everyone must stay on the plate this long.
const PLATE_MS: i32 = 120_000;
const PLATE_REACH: f32 = 300.0;
const LETTER_TAKEN_MS: i32 = 4_500;
const PASSWORD: &str = "luna";
/// The soul's way up before the reward.
const FREED_MS: i32 = 12_500;

#[derive(Clone, Debug)]
pub(super) enum Heard {
    /// Fired from here, that way.
    Shot([f32; 3], [f32; 3]),
    /// Went off here.
    Blast([f32; 3]),
    /// A knife swung from here, that way, by whom.
    Stab([f32; 3], [f32; 3], ClientId),
}

/// A thing a quest puts out: a number of its own, its look, where it is, and
/// its pitch and yaw.
pub(super) type Prop = (u16, usize, [f32; 3], [f32; 2]);

/// The things out for a quest now, and the creature each is.
#[derive(Clone, Debug, Default)]
pub(super) struct Props(Vec<(u16, usize, u32)>);

impl Props {
    /// Puts out what is wanted, moves what is out already and takes the
    /// rest away.
    pub fn set(&mut self, world: &mut FrameWorld, now: i32, wanted: &[Prop]) {
        self.0.retain(|(key, look, id)| {
            let stays = wanted.iter().any(|w| w.0 == *key && w.1 == *look);
            if !stays {
                crate::creatures::take_away(world, *id);
            }
            stays
        });
        for &(key, look, at, angles) in wanted {
            let id = match self.0.iter().find(|p| p.0 == key) {
                Some(out) => out.2,
                None => {
                    let Some(id) = prop(world, look, at, angles[1], now) else {
                        continue;
                    };
                    self.0.push((key, look, id));
                    id
                }
            };
            if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
                body.view.origin = at;
                body.view.angles = angles;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct SecretsHost {
    /// What the guns did since last time, and which.
    pub heard: Vec<(String, Heard)>,
    /// Which finds are made, by song.
    found: Vec<Vec<bool>>,
    /// Until when a song keeps the rounds' own music away.
    song_until_ms: i32,
    /// Said later: when, and what.
    lines: Vec<(i32, &'static str)>,
    /// The fly trap: when it was sprung, and who of the hidden is found.
    sprung_ms: Option<i32>,
    seen: Vec<bool>,
    shown: bool,
    casimir: CasimirHost,
    pub lighthouse: lighthouse::LighthouseHost,
    pub sundial: sundial::SundialHost,
    pub countdown: countdown::CountdownHost,
}

#[derive(Clone, Debug, Default)]
struct CasimirHost {
    /// How many of its six steps are done.
    step: u8,
    /// Things out for the step under way, by their number.
    props: Vec<u32>,
    dressed: Option<u8>,
    /// The machine on its way into the hole: when, and to where.
    pulled: Option<(i32, [f32; 3])>,
    pressed: Vec<Option<i32>>,
    plate_ms: i32,
    ticked: i32,
    /// The hand of the clock.
    hand: Option<u32>,
    spelled: usize,
    /// The letter over the lander's way, and when it is taken.
    letter: Option<(char, i32, bool)>,
    /// The hole at the focus is open until then; what has gone into it.
    hole_ms: i32,
    ray: bool,
    doll: bool,
    thunder: bool,
    freed_ms: Option<i32>,
}

/// Whether `id` keeps every perk, whatever happens.
pub(super) fn keeps_perks(z: &Zombies, id: ClientId) -> bool {
    let host = &z.host.secrets;
    host.sundial.keeps
        || host.countdown.kept.contains(&id)
        || mined::keeps_perks(z)
        || heights::keeps_perks(z)
}

/// Somebody shot one of the dead here.
pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) {
    if z.map.secrets.countdown.is_some() {
        z.host.secrets.countdown.fallen.push(at);
    }
}

/// Whether `which` goes on for as long as it is held.
pub(super) fn is_typed(z: &Zombies, which: u16) -> bool {
    z.map.secrets.countdown.is_some()
        && which & 0xff00 == QUEST
        && countdown::is_typed(which & 0xff)
}

/// A song has the ear: the rounds' music waits.
pub(super) fn sings(z: &Zombies, now: i32) -> bool {
    now < z.host.secrets.song_until_ms
}

/// What a gun did, for whatever listens.
pub(crate) fn heard(world: &mut FrameWorld, weapon: u32, what: ([f32; 3], Option<[f32; 3]>)) {
    let name = world.weapon_script_name(weapon).to_owned();
    note(world, &name, what);
}

pub(crate) fn note(world: &mut FrameWorld, name: &str, (from, dir): ([f32; 3], Option<[f32; 3]>)) {
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    let secrets = &z.map.secrets;
    let listens = !secrets.songs.is_empty()
        || secrets.trap.is_some()
        || secrets.has_quest()
        || z.map.second.robots.is_some()
        || z.map.second.mined.is_some()
        || z.map.second.heights.is_some()
        || z.map.second.spire.is_some();
    if listens && z.host.secrets.heard.len() < 64 {
        let what = dir.map_or(Heard::Blast(from), |dir| Heard::Shot(from, dir));
        z.host.secrets.heard.push((name.to_owned(), what));
    }
}

/// A knife swung at whatever is there.
pub(crate) fn stabbed(world: &mut FrameWorld, by: ClientId, from: [f32; 3], dir: [f32; 3]) {
    if let Some(z) = world.zombies.as_mut()
        && (z.map.secrets.has_quest()
            || z.map.second.mined.is_some()
            || z.map.second.heights.is_some())
        && z.host.secrets.heard.len() < 64
    {
        let what = Heard::Stab(from, dir, by);
        z.host.secrets.heard.push(("knife".to_owned(), what));
    }
}

/// How far along `dir` it enters the box.
pub(super) fn enters(from: [f32; 3], dir: [f32; 3], (lo, hi): Corners) -> Option<f32> {
    // As far as a bullet goes.
    let (mut near, mut far) = (0.0_f32, 10_000.0_f32);
    for i in 0..3 {
        if dir[i].abs() < 1e-5 {
            if from[i] < lo[i] || from[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[i] - from[i]) / dir[i], (hi[i] - from[i]) / dir[i]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

/// The same for what is up in the sky, past the map's own lid.
pub(super) fn strikes_high(world: &FrameWorld, what: &Heard, bounds: Corners) -> bool {
    let Heard::Shot(from, dir) = what else {
        return strikes(world, what, bounds);
    };
    enters(*from, *dir, bounds).is_some_and(|far| {
        let at = std::array::from_fn(|i| from[i] + dir[i] * far.min(1_000.0));
        crate::creatures::clear_line(world, *from, at, 0.0)
    })
}

pub(super) fn strikes(world: &FrameWorld, what: &Heard, bounds: Corners) -> bool {
    match what {
        Heard::Shot(from, dir) => enters(*from, *dir, bounds).is_some_and(|far| {
            let at = std::array::from_fn(|i| from[i] + dir[i] * (far - 6.0).max(0.0));
            crate::creatures::clear_line(world, *from, at, 0.0)
        }),
        Heard::Stab(from, dir, _) => enters(*from, *dir, bounds).is_some_and(|far| far < 100.0),
        Heard::Blast(at) => {
            (0..3).all(|i| at[i] > bounds.0[i] - BLAST_REACH && at[i] < bounds.1[i] + BLAST_REACH)
        }
    }
}

/// Things to press, and which.
pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], u16)> {
    let host = &z.host.secrets;
    let mut out = Vec::new();
    for (s, song) in z.map.secrets.songs.iter().enumerate() {
        let made = host.found.get(s);
        let mut taken: Vec<[f32; 3]> = Vec::new();
        for (f, find) in song.finds.iter().enumerate() {
            let done = made.is_some_and(|m| m.get(f) == Some(&true));
            let off = find.needs_power && !z.view.power;
            // Only the first of those in one spot.
            if done || off || find.target.is_some() || taken.contains(&find.at) {
                continue;
            }
            taken.push(find.at);
            out.push((find.at, (s as u16) << 4 | f as u16));
        }
    }
    if let Some(quest) = &z.map.secrets.casimir {
        match host.casimir.step {
            1 if z.view.power => out.push((quest.console, u16::MAX)),
            2 if z.host.monkey.round => {
                for (i, spot) in quest.buttons.iter().enumerate() {
                    if host.casimir.pressed.get(i).is_some_and(Option::is_none) {
                        out.push((spot.0, 0xff00 | i as u16));
                    }
                }
            }
            _ => {}
        }
    }
    let quest = lighthouse::offers(z)
        .into_iter()
        .chain(sundial::offers(z))
        .chain(countdown::offers(z));
    out.extend(quest.map(|(at, which)| (at, QUEST | which)));
    out
}

const QUEST: u16 = 0xfe00;

pub(super) const REACH: f32 = HIDDEN_REACH;

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    which: u16,
    now: i32,
) {
    if which & 0xff00 == QUEST {
        if z.map.secrets.sundial.is_some() {
            return sundial::use_it(world, tick, z, id, which & 0xff, now);
        }
        if z.map.secrets.countdown.is_some() {
            return countdown::use_it(world, tick, z, id, which & 0xff, now);
        }
        return lighthouse::use_it(world, tick, z, id, which & 0xff, now);
    }
    let map = Arc::clone(&z.map);
    if which >= 0xff00 {
        let Some(quest) = &map.secrets.casimir else {
            return;
        };
        if which == u16::MAX {
            play(world, tick, "zmb_comp_activate", 2046, quest.console);
            finish_step(world, tick, z, quest, now);
        } else {
            let i = usize::from(which & 0xff);
            play(world, tick, "zmb_push_button", 2046, quest.buttons[i].0);
            z.host.secrets.casimir.pressed[i] = Some(now);
        }
        return;
    }
    found(
        world,
        tick,
        z,
        usize::from(which >> 4),
        usize::from(which & 15),
        now,
    );
}

fn found(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, s: usize, f: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let song = &map.secrets.songs[s];
    let host = &mut z.host.secrets;
    host.found[s][f] = true;
    let find = &song.finds[f];
    if !find.sound.is_empty() {
        play(world, tick, &find.sound, 2046, find.at);
    }
    let left = host.found[s].iter().filter(|made| !**made).count();
    diag::info!(
        Sim,
        "zombies: found {} of {} ({left} to go)",
        find.sound,
        song.sound
    );
    if left == 0 && !song.sound.is_empty() {
        host.song_until_ms = now + song.lasts_ms;
        let at = map.starts.first().map_or([0.0; 3], |s| s.0);
        play(world, tick, &song.sound, 2046, at);
    }
}

fn prop(world: &mut FrameWorld, look: usize, at: [f32; 3], yaw: f32, now: i32) -> Option<u32> {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            angles: [0.0, yaw],
            look: look as u8,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body)
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Secrets {
        songs,
        trap,
        casimir,
        lighthouse,
        sundial,
        countdown,
    } = &map.secrets;
    let host = &mut z.host.secrets;
    host.found = songs.iter().map(|s| vec![false; s.finds.len()]).collect();
    if let Some(trap) = trap {
        host.seen = vec![false; trap.hiding.len()];
        for (thing, _) in &trap.hiding {
            place(world, thing, sunk(thing), thing.angles);
        }
    }
    if let Some(quest) = casimir {
        host.casimir.pressed = vec![None; quest.buttons.len()];
        for (_, letter) in &quest.letters {
            solid(world, letter, false);
            place(world, letter, sunk(letter), letter.angles);
        }
    }
    if let Some(quest) = lighthouse {
        lighthouse::place_all(world, z, quest);
    }
    if let Some(quest) = sundial {
        sundial::place_all(world, z, quest);
    }
    if let Some(quest) = countdown {
        countdown::place_all(world, z, quest);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let heard = std::mem::take(&mut z.host.secrets.heard);
    let due: Vec<&'static str> = {
        let lines = &mut z.host.secrets.lines;
        let due = lines.iter().filter(|l| now >= l.0).map(|l| l.1).collect();
        lines.retain(|l| now < l.0);
        due
    };
    for line in due {
        announce(world, tick, line);
    }
    for (s, song) in map.secrets.songs.iter().enumerate() {
        for (f, find) in song.finds.iter().enumerate() {
            let Some(bounds) = find.target.as_ref().and_then(|t| t.bounds) else {
                continue;
            };
            let made = z.host.secrets.found[s][f];
            if !made && heard.iter().any(|(_, what)| strikes(world, what, bounds)) {
                found(world, tick, z, s, f, now);
            }
        }
    }
    if let Some(trap) = &map.secrets.trap {
        fly_trap(world, tick, z, trap, &heard, now);
    }
    if let Some(quest) = &map.secrets.casimir {
        casimir(world, tick, z, quest, &heard, now);
    }
    if let Some(quest) = &map.secrets.lighthouse {
        lighthouse::advance(world, tick, z, quest, &heard, now);
        for i in 0..z.view.players.len() {
            z.view.players[i].carries = lighthouse::carries(z, z.view.players[i].id);
        }
    }
    if let Some(quest) = &map.secrets.sundial {
        sundial::advance(world, tick, z, quest, &heard, now);
        for i in 0..z.view.players.len() {
            z.view.players[i].carries = sundial::carries(z, z.view.players[i].id);
        }
    }
    if let Some(quest) = &map.secrets.countdown {
        countdown::advance(world, tick, z, quest, &heard, now);
        for i in 0..z.view.players.len() {
            z.view.players[i].carries = countdown::carries(z, z.view.players[i].id);
        }
    }
}

fn fly_trap(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    trap: &crate::zombies_map::FlyTrap,
    heard: &[(String, Heard)],
    now: i32,
) {
    let host = &mut z.host.secrets;
    let Some(since) = host.sprung_ms else {
        // Only an upgraded gun does it.
        let hit = trap.panel.bounds.is_some_and(|bounds| {
            heard
                .iter()
                .any(|(name, what)| name.contains("_upgraded") && strikes(world, what, bounds))
        });
        if hit {
            spring(world, tick, host, trap, now);
        }
        return;
    };
    for (i, thing) in trap.floats.iter().enumerate() {
        let t = (now - since) as f32 / 1000.0;
        let up = (t * 12.0).min(34.0) + (t * 1.3 + i as f32).sin() * 5.0;
        let o = thing.origin;
        let turned = [thing.angles[0], thing.angles[1] + t * 20.0, thing.angles[2]];
        place(world, thing, [o[0], o[1], o[2] + up], turned);
    }
    if now - since < 15_000 {
        return;
    }
    if !host.shown {
        host.shown = true;
        for (thing, _) in &trap.hiding {
            place(world, thing, thing.origin, thing.angles);
        }
    }
    for (i, (thing, over)) in trap.hiding.iter().enumerate() {
        let hit = !host.seen[i]
            && over
                .bounds
                .is_some_and(|b| heard.iter().any(|(_, what)| strikes(world, what, b)));
        if !hit {
            continue;
        }
        host.seen[i] = true;
        play(world, tick, "object_hit", 2046, thing.origin);
        place(world, thing, sunk(thing), thing.angles);
        let count = host.seen.iter().filter(|s| **s).count();
        diag::info!(Sim, "zombies: {} is found, {count} so far", thing.model);
        announce(
            world,
            tick,
            ["sam_fly_first", "sam_fly_second", "sam_fly_last"][count.clamp(1, 3) - 1],
        );
    }
}

fn spring(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SecretsHost,
    trap: &crate::zombies_map::FlyTrap,
    now: i32,
) {
    diag::info!(Sim, "zombies: the fly trap is sprung");
    host.sprung_ms = Some(now);
    let at = trap.panel.brush.origin;
    play(world, tick, "flytrap_hit", 2046, at);
    play(world, tick, "flytrap_creeper", 2046, at);
    announce(world, tick, "sam_fly_laugh");
    host.lines.push((now + 9_000, "sam_fly_act_0"));
    host.lines.push((now + 15_000, "sam_fly_act_1"));
}

const SAID: [[&str; 2]; 6] = [
    ["vox_ann_egg1_success", "vox_gersh_egg1"],
    ["vox_ann_egg2_success", "vox_gersh_egg2"],
    ["vox_ann_egg3_success", "vox_gersh_egg3"],
    ["vox_ann_egg4_success", "vox_gersh_egg4"],
    ["vox_ann_egg5_success", "vox_gersh_egg5"],
    ["vox_ann_egg6_success", "vox_gersh_egg6_success"],
];

fn finish_step(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Casimir, now: i32) {
    let host = &mut z.host.secrets;
    let step = usize::from(host.casimir.step);
    let Some(said) = SAID.get(step) else {
        return;
    };
    diag::info!(
        Sim,
        "zombies: step {} of Ascension's secret is done",
        step + 1
    );
    host.lines.push((now, said[0]));
    host.lines.push((now + LINE_GAP_MS, said[1]));
    host.casimir.step += 1;
    // Its lamps come on one by one, from the console on.
    if let Some(at) = step.checked_sub(1).and_then(|i| quest.lights.get(i)) {
        effect(
            world,
            tick,
            "maps/zombie/fx_zmb_light_floodlight_bright",
            *at,
        );
    }
    match step {
        3 => {
            play(world, tick, "zmb_perks_packa_ready", 2046, quest.clock.0);
            effect(world, tick, "maps/zombie/fx_zmb_nuke", quest.plate);
            nuke_marks(world, now);
        }
        5 => {
            play(world, tick, "zmb_egg_soul", 2046, quest.focus);
            z.host.secrets.casimir.freed_ms = Some(now + FREED_MS);
        }
        _ => {}
    }
}

/// Testing: whatever is to be done next is done.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let next = map.secrets.songs.iter().enumerate().find_map(|(s, song)| {
        let f = z.host.secrets.found[s].iter().position(|made| !made)?;
        (!song.sound.is_empty()).then_some((s, f))
    });
    if let Some((s, f)) = next {
        return found(world, tick, z, s, f, now);
    }
    if let Some(trap) = map
        .secrets
        .trap
        .as_ref()
        .filter(|_| z.host.secrets.sprung_ms.is_none())
    {
        return spring(world, tick, &mut z.host.secrets, trap, now);
    }
    if let Some(quest) = &map.secrets.casimir {
        finish_step(world, tick, z, quest, now);
    }
    if let Some(quest) = &map.secrets.lighthouse {
        lighthouse::hurry(world, tick, z, quest, now);
    }
    if let Some(quest) = &map.secrets.sundial {
        sundial::hurry(world, tick, z, quest, now);
    }
    if let Some(quest) = &map.secrets.countdown {
        countdown::hurry(world, tick, z, quest, now);
    }
}

fn casimir(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Casimir,
    heard: &[(String, Heard)],
    now: i32,
) {
    let players = z.view.players.len();
    let lone = players <= 1;
    dress(world, z, quest, now);
    // Testing: nobody stands about for two minutes.
    let plate_ms = if z.host.hurried { 10_000 } else { PLATE_MS };
    let host = &mut z.host.secrets.casimir;
    let hole = heard.iter().find_map(|(name, what)| match what {
        Heard::Blast(at) if name.contains("black_hole_bomb") => Some(*at),
        _ => None,
    });
    let mut done = false;
    match host.step {
        0 => {
            let from = quest.machine.0;
            if let Some(at) = hole
                .filter(|at| flat(*at, from) < 125.0 && (-75.0..60.0).contains(&(at[2] - from[2])))
                && host.pulled.is_none()
            {
                host.pulled = Some((now, [at[0], at[1], at[2] + 50.0]));
            }
            if let Some((since, to)) = host.pulled {
                let t = ((now - since - 1_000) as f32 / 3_000.0).clamp(0.0, 1.0);
                if let Some(body) = host
                    .props
                    .first()
                    .and_then(|id| world.creatures.list.iter_mut().find(|c| c.view.id == *id))
                {
                    body.view.origin = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
                }
                if t >= 1.0 {
                    play(world, tick, "zmb_gersh_teleporter_out", 2046, to);
                    play(
                        world,
                        tick,
                        "zmb_gersh_teleporter_go",
                        2046,
                        quest.machine_goes.0,
                    );
                    effect(
                        world,
                        tick,
                        "maps/zombie/fx_zmb_blackhole_zombie_death",
                        quest.machine_goes.0,
                    );
                    done = true;
                }
            }
        }
        2 => {
            // Four press them in one go; fewer are given longer, and one alone
            // has until the round is over.
            let within = match players {
                4.. => 1_000,
                2 | 3 => 30_000,
                _ => i32::MAX,
            };
            let first = host.pressed.iter().flatten().min().copied();
            if host.pressed.iter().all(Option::is_some) && !host.pressed.is_empty() {
                for spot in &quest.buttons {
                    play(world, tick, "zmb_misc_activate", 2046, spot.0);
                }
                done = true;
            } else if let Some(first) = first
                && (!z.host.monkey.round || now - first > within)
            {
                host.pressed.fill(None);
                for spot in &quest.buttons {
                    play(world, tick, "zmb_deny", 2046, spot.0);
                }
            }
        }
        3 => {
            let on = world
                .players_on_foot()
                .into_iter()
                .filter(|(_, at)| {
                    flat(*at, quest.plate) < PLATE_REACH
                        && (-40.0..100.0).contains(&(at[2] - quest.plate[2]))
                })
                .count();
            if on >= players.max(1) {
                if host.plate_ms == 0 {
                    diag::info!(Sim, "zombies: everyone is on the plate");
                    play(world, tick, "zmb_pressure_plate_trigger", 2046, quest.plate);
                }
                host.plate_ms += crate::MATCH_TICK_MS as i32;
                let second = host.plate_ms / 1_000;
                if second != host.ticked {
                    host.ticked = second;
                    play(world, tick, "zmb_egg_timer_oneshot", 2046, quest.clock.0);
                }
                done = host.plate_ms >= plate_ms;
            } else if host.plate_ms > 0 {
                host.plate_ms = 0;
                play(world, tick, "zmb_deny", 2046, quest.clock.0);
            }
            let round = 360.0 * host.plate_ms as f32 / plate_ms as f32;
            let hand = world
                .creatures
                .list
                .iter_mut()
                .find(|c| Some(c.view.id) == host.hand);
            if let Some(hand) = hand {
                hand.view.angles[0] = (270.0 + round) % 360.0;
            }
        }
        4 => done = letters(world, tick, z, quest, lone, now),
        5 => {
            if hole.is_some_and(|at| {
                flat(at, quest.focus) < 90.0 && (at[2] - quest.focus[2]).abs() < 80.0
            }) {
                host.hole_ms = now + 9_000;
                (host.ray, host.doll, host.thunder) = (false, false, false);
            }
            if now < host.hole_ms {
                for (name, what) in heard {
                    match what {
                        Heard::Blast(at)
                            if math_iw4::vec3_length(std::array::from_fn(|i| {
                                at[i] - quest.focus[i]
                            })) < 180.0 =>
                        {
                            host.ray |= name.starts_with("ray_gun_upgraded");
                            host.doll |= name.contains("nesting_doll");
                        }
                        Heard::Shot(from, dir) if name.starts_with("thundergun_upgraded") => {
                            let to: [f32; 3] = std::array::from_fn(|i| quest.focus[i] - from[i]);
                            let far = math_iw4::vec3_length(to).max(1.0);
                            let ahead = (0..3).map(|i| to[i] * dir[i]).sum::<f32>() / far;
                            host.thunder |= far < 300.0 && ahead > 0.97;
                        }
                        _ => {}
                    }
                }
                // One alone cannot carry all of it.
                done = host.thunder && (lone || host.ray && host.doll);
            } else if host.hole_ms != 0 {
                host.hole_ms = 0;
                let line = if host.thunder {
                    "vox_gersh_egg6_fail2"
                } else {
                    "vox_gersh_egg6_fail1"
                };
                z.host.secrets.lines.push((now + 500, line));
            }
        }
        _ => {
            if host.freed_ms.is_some_and(|at| now >= at) {
                host.freed_ms = None;
                let ids: Vec<ClientId> = z
                    .view
                    .players
                    .iter()
                    .filter(|p| !p.down)
                    .map(|p| p.id)
                    .collect();
                for id in ids {
                    hand_minigun(world, z, id, now);
                    // Three times as long as one that is picked up.
                    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.as_mut()) {
                        busy.until_ms = now + 90_000;
                    }
                }
                play(world, tick, "zmb_samantha_earthquake", 2046, quest.focus);
                play(world, tick, "zmb_samantha_whispers", 2046, quest.focus);
                z.host
                    .secrets
                    .lines
                    .push((now + 6_000, "zmb_samantha_scream"));
            }
        }
    }
    if done {
        finish_step(world, tick, z, quest, now);
    }
}

/// The letter for the way from one pad to another.
fn letter_of(from: usize, to: usize) -> Option<char> {
    // The pads are the centrifuge's, the base entry's, the catwalk's and the
    // storage area's.
    const WAYS: [[char; 4]; 4] = [
        [' ', 't', 'n', 'l'],
        ['e', ' ', 's', 'r'],
        ['i', 'y', ' ', 'a'],
        ['u', 'm', 'h', ' '],
    ];
    WAYS.get(from)?.get(to).copied().filter(|c| *c != ' ')
}

fn letters(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Casimir,
    lone: bool,
    now: i32,
) -> bool {
    let way = lander::called(z);
    let hang_ms = if z.host.hurried {
        1_000
    } else {
        LETTER_TAKEN_MS
    };
    let host = &mut z.host.secrets.casimir;
    let piece = |c: char| quest.letters.iter().find(|l| l.0 == c).map(|l| &l.1);
    let Some((letter, since, taken)) = host.letter else {
        if let Some(c) = way.and_then(|(from, to, _)| letter_of(from, to))
            && let Some(model) = piece(c)
        {
            host.letter = Some((c, now, false));
            play(world, tick, "zmb_spawn_powerup", 2046, model.origin);
        }
        return false;
    };
    let Some(model) = piece(letter) else {
        host.letter = None;
        return false;
    };
    if way.is_none() {
        // It is down again, and nobody took this one.
        if !taken {
            host.spelled = 0;
        }
        host.letter = None;
        place(world, model, sunk(model), model.angles);
        return false;
    }
    if taken {
        return false;
    }
    let turned = [
        model.angles[0],
        model.angles[1] + (now - since) as f32 * 0.018,
        model.angles[2],
    ];
    place(world, model, model.origin, turned);
    // One alone has done enough by calling it.
    if now - since < hang_ms || !(lone || way.is_some_and(|w| w.2)) {
        return false;
    }
    host.letter = Some((letter, since, true));
    play(world, tick, "zmb_powerup_grabbed", 2046, model.origin);
    place(world, model, sunk(model), model.angles);
    let wanted = PASSWORD.chars().nth(host.spelled);
    host.spelled = if wanted == Some(letter) {
        host.spelled + 1
    } else {
        usize::from(PASSWORD.starts_with(letter))
    };
    diag::info!(
        Sim,
        "zombies: the letter {letter} is taken, {} right so far",
        host.spelled
    );
    host.spelled == PASSWORD.len()
}

/// Puts out what belongs to the step under way, once.
fn dress(world: &mut FrameWorld, z: &mut Zombies, quest: &Casimir, now: i32) {
    let key = match z.host.secrets.casimir.step {
        1 if z.view.power => 10,
        2 if z.host.monkey.round => 11,
        step => step,
    };
    let host = &mut z.host.secrets.casimir;
    if host.dressed == Some(key) {
        return;
    }
    host.dressed = Some(key);
    for id in std::mem::take(&mut host.props) {
        crate::creatures::take_away(world, id);
    }
    let mut out: Vec<(usize, [f32; 3], f32)> = Vec::new();
    let machine = if host.step == 0 {
        quest.machine
    } else {
        quest.machine_goes
    };
    out.push((MACHINE, machine.0, machine.1));
    let screen = &quest.monitor;
    let lit = match (key, host.step) {
        (10, _) => Some(SCREEN_ON),
        (_, 2..=5) => Some(SCREEN_LOGO),
        _ => None,
    };
    let at = if lit.is_some() {
        sunk(screen)
    } else {
        screen.origin
    };
    place(world, screen, at, screen.angles);
    out.extend(lit.map(|look| (look, screen.origin, screen.angles[1])));
    if key == 11 {
        for (at, yaw) in &quest.buttons {
            // Out of the wall they are hidden in.
            let (sin, cos) = yaw.to_radians().sin_cos();
            out.push((
                BUTTON,
                [at[0] + cos * 8.0, at[1] + sin * 8.0, at[2]],
                yaw + 90.0,
            ));
        }
    }
    if host.step == 3 {
        out.push((CLOCK, quest.clock.0, quest.clock.1));
    }
    for (look, at, yaw) in out {
        host.props.extend(prop(world, look, at, yaw, now));
    }
    host.hand = None;
    if host.step == 3 {
        let at = quest.clock.0;
        let middle = [at[0] - 1.0, at[1], at[2] + 12.0];
        host.hand = prop(world, CLOCK_HAND, middle, 90.0, now);
        host.props.extend(host.hand);
    }
}

//! Call of the Dead's side quest: the four behind the door want a fuse, their
//! generators, a course steered, somebody sent up the light, and a knock on
//! the box. With company there is also a bottle, a word, horns and dials.

use super::secrets::{Heard, strikes};
use super::*;
use crate::zombies_map::Lighthouse;

/// The people behind the door talk this long before the generators glow.
const STARTS_MS: i32 = 21_500;
const FALLS_MS: i32 = 1_400;
const CATCH: f32 = 48.0;
const SUB_RISE: f32 = 325.0;
const SUB_RISES_MS: i32 = 5_000;
const HORN_MS: i32 = 2_000;
const TO_LIGHT_MS: i32 = 2_000;
const UP_MS: i32 = 25_000;
const DOWN_MS: i32 = 5_000;
/// How much must be shot into whoever goes up, for every player.
const ESSENCE: i32 = 5_000;
/// Added to it, so that it never dies of that.
const SPARE: i32 = 1_000_000;
const REWARD_MS: i32 = 90_000;
/// What is flashed from the far lighthouse, letter by letter.
const SIGNAL: &str =
    ".-.. . ..-. -  ... .-.. --- .--  --..--  .-. .. --. .... -  ..-. ..- .-.. .-..  --..--";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Step {
    #[default]
    Knock,
    Fuse,
    Generators,
    /// Knocks for what comes next, once they glow no more.
    Thirst,
    Bottle,
    /// Alone, this knock gives the course at once.
    Listen,
    Radios,
    Helm,
    Horns,
    Dials,
    Light,
    Deliver,
    Mend,
    Done,
}

#[derive(Clone, Copy, Debug)]
enum Sent {
    /// Whom, since when and from where.
    In(u32, i32, [f32; 3]),
    Up(u32, i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct LighthouseHost {
    pub step: Step,
    /// Whether more than one took part when it was decided.
    company: bool,
    /// Which of the places the fuse lies in, and the ice stands at.
    fuse: usize,
    ice: usize,
    /// The bottle on its way down: since when, and to where.
    falls: Option<(i32, f32)>,
    holder: Option<ClientId>,
    /// When the generators can be blown, and which are.
    ready_ms: i32,
    blown: Vec<bool>,
    heard: Vec<String>,
    horns: Vec<u8>,
    /// Quarter-turns and the like: how far each has been pressed, and how
    /// far it has turned.
    wheel: i32,
    levers: [u8; 2],
    dials: Vec<i32>,
    turned: Vec<f32>,
    /// The boat is up since then; negative while it is away.
    sub_ms: Option<i32>,
    called: usize,
    /// Comes back in the round after this.
    away_round: Option<u16>,
    sent: Option<Sent>,
    accepted: bool,
    /// The gift on its way down since then.
    gift_ms: Option<i32>,
    drop: bool,
    tubes: Option<(i32, usize)>,
    sparks_ms: i32,
    talk_ms: i32,
    murmurs: usize,
    lines: Vec<(i32, String, [f32; 3])>,
    props: secrets::Props,
}

/// Where a man the V-R11 made is wanted.
pub(super) fn calls_men(z: &Zombies) -> Option<[f32; 3]> {
    let quest = z.map.secrets.lighthouse.as_ref()?;
    let host = &z.host.secrets.lighthouse;
    (host.step == Step::Light && host.sent.is_none() && host.gift_ms.is_none())
        .then_some(quest.foot)
}

const FUSE: u16 = 0;
const BOX: u16 = 1;
const LEFT: u16 = 2;
const RIGHT: u16 = 3;
const LEVER: u16 = 4;
const TUBE: u16 = 6;
const GIFT: u16 = 7;
const RADIO: u16 = 8;
const HORN: u16 = 16;
const DIAL: u16 = 24;

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], u16)> {
    let Some(quest) = z.map.secrets.lighthouse.as_ref().filter(|_| z.view.power) else {
        return Vec::new();
    };
    let host = &z.host.secrets.lighthouse;
    let mut out = Vec::new();
    let carried = host.holder.is_some();
    match host.step {
        Step::Fuse if carried => out.push((quest.fuse_press, BOX)),
        Step::Fuse => out.extend(quest.fuses.get(host.fuse).map(|f| (f.1, FUSE))),
        Step::Bottle | Step::Deliver if carried => out.push((quest.tube, TUBE)),
        Step::Light if host.gift_ms.is_some() => out.push((quest.taken, GIFT)),
        Step::Deliver => out.push((quest.taken, GIFT)),
        _ => {}
    }
    if host.step < Step::Horns {
        out.push((quest.wheel_press[0], LEFT));
        out.push((quest.wheel_press[1], RIGHT));
        let levers = quest.levers.iter().enumerate();
        out.extend(levers.map(|(i, l)| (l.0, LEVER + i as u16)));
    }
    let radios = quest.radios.iter().enumerate();
    out.extend(radios.map(|(i, r)| (r.0, RADIO + i as u16)));
    let horns = quest.horns.iter().enumerate();
    out.extend(horns.map(|(i, h)| (h.0, HORN + i as u16)));
    let dials = quest.dials.iter().enumerate();
    out.extend(dials.map(|(i, d)| (d.press, DIAL + i as u16)));
    out
}

fn speak(world: &mut FrameWorld, tick: Tick, id: ClientId, line: u8) {
    let Some(at) = world.player(id).map(|ps| ps.origin) else {
        return;
    };
    let who = who(world, id);
    play(
        world,
        tick,
        &format!("vox_plr_{who}_egg_response_{line}"),
        id.0 as i32,
        at,
    );
}

/// One of those behind the door.
fn answer(world: &mut FrameWorld, line: u8) -> String {
    let who = world.combat_rng_mut().next_index(3);
    format!("vox_chr_{who}_egg_response_{line}")
}

/// A knock's talk: the player, the scene behind the door, the player again.
fn scene(
    world: &mut FrameWorld,
    host: &mut LighthouseHost,
    door: [f32; 3],
    by: ClientId,
    (before, skit, after): (Option<u8>, (&str, i32), u8),
    now: i32,
) {
    let at = world.player(by).map_or(door, |ps| ps.origin);
    let who = who(world, by);
    let starts = now + if before.is_some() { 3_000 } else { 0 };
    if let Some(line) = before {
        host.lines
            .push((now, format!("vox_plr_{who}_egg_response_{line}"), at));
    }
    host.lines
        .push((starts, format!("vox_egg_skit_{}", skit.0), door));
    let ends = starts + skit.1;
    host.lines
        .push((ends, format!("vox_plr_{who}_egg_response_{after}"), at));
    host.talk_ms = ends + 3_000;
}

fn knock(world: &mut FrameWorld, z: &mut Zombies, quest: &Lighthouse, by: ClientId, now: i32) {
    let door = quest.door.brush.origin;
    let company = z.view.players.len() > 1;
    let host = &mut z.host.secrets.lighthouse;
    if now < host.talk_ms {
        return;
    }
    diag::info!(Sim, "zombies: client {} knocks, at {:?}", by.0, host.step);
    let says = match host.step {
        Step::Knock => {
            scene(world, host, door, by, (None, ("1", 19_000), 0), now);
            host.step = Step::Fuse;
            return;
        }
        Step::Thirst => {
            host.company = company;
            if company {
                scene(world, host, door, by, (Some(4), ("3", 19_500), 5), now);
                host.step = Step::Bottle;
            } else {
                scene(world, host, door, by, (Some(4), ("3b", 16_000), 9), now);
                host.step = Step::Helm;
            }
            return;
        }
        Step::Listen => {
            scene(world, host, door, by, (Some(8), ("4", 25_000), 9), now);
            host.step = Step::Radios;
            return;
        }
        Step::Fuse => 1,
        Step::Generators => 2,
        Step::Bottle if host.holder.is_some() => 4,
        Step::Bottle => 3,
        Step::Radios => 5,
        Step::Helm if !host.company => 3,
        Step::Helm | Step::Horns => 6,
        Step::Dials => 7,
        Step::Light | Step::Deliver => 8,
        Step::Mend => 9,
        Step::Done => return,
    };
    host.talk_ms = now + 5_000;
    let line = answer(world, says);
    z.host.secrets.lighthouse.lines.push((now, line, door));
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
    let Some(quest) = &map.secrets.lighthouse else {
        return;
    };
    let host = &mut z.host.secrets.lighthouse;
    match which {
        FUSE => {
            host.holder = Some(id);
            speak(world, tick, id, 1);
        }
        BOX if host.holder == Some(id) => fuse_in(world, tick, z, quest, id, now),
        LEFT | RIGHT => {
            host.wheel += if which == RIGHT { 1 } else { -1 };
            play(world, tick, "zmb_galactic_rose", 2046, quest.wheel.origin);
        }
        TUBE if host.holder == Some(id) => delivered(world, tick, z, quest, id, now),
        GIFT => {
            host.holder = Some(id);
            host.gift_ms = None;
            host.step = Step::Deliver;
            play(world, tick, "zmb_tingling_sensation", 2046, quest.taken);
            speak(world, tick, id, 12);
        }
        RADIO..HORN => {
            let (at, letter) = &quest.radios[usize::from(which - RADIO)];
            play(world, tick, "zmb_radio_morse_static", 2046, *at);
            play(world, tick, &format!("zmb_radio_morse_{letter}"), 2046, *at);
            if host.step == Step::Radios {
                host.heard.push(letter.clone());
                if host.heard.len() == quest.word.len() {
                    if host.heard == quest.word {
                        host.step = Step::Helm;
                        diag::info!(Sim, "zombies: the radios are heard in order");
                    }
                    host.heard.clear();
                }
            }
        }
        HORN..DIAL => {
            let (at, tone) = quest.horns[usize::from(which - HORN)];
            play(world, tick, &format!("zmb_sub_tone_{tone}"), 2046, at);
            let up = host.step == Step::Horns && host.called >= quest.course.len();
            if up {
                host.horns.push(tone);
                if host.horns.len() == quest.course.len() {
                    if host.horns == quest.course {
                        host.step = Step::Dials;
                        diag::info!(Sim, "zombies: the horns are answered");
                    } else {
                        host.sub_ms = None;
                        host.away_round = Some(z.view.round);
                    }
                    host.horns.clear();
                }
            }
        }
        DIAL.. => {
            let i = usize::from(which - DIAL);
            play(world, tick, "zmb_galactic_rose", 2046, quest.dials[i].press);
            for dial in std::iter::once(i).chain(quest.dials[i].with.iter().copied()) {
                if let Some(pressed) = host.dials.get_mut(dial) {
                    *pressed += 1;
                }
            }
            let right = host
                .dials
                .iter()
                .zip(&quest.balance)
                .all(|(at, wanted)| at.rem_euclid(10) == i32::from(*wanted));
            if right && host.step == Step::Dials {
                light_on(world, tick, host, quest);
            }
        }
        _ => {
            let lever = usize::from(which - LEVER);
            if let Some(at) = host.levers.get_mut(lever) {
                *at = (*at + 1) % 5;
                play(
                    world,
                    tick,
                    "zmb_transatlantic_rose",
                    2046,
                    quest.levers[lever].0,
                );
            }
        }
    }
}

fn fuse_in(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    id: ClientId,
    now: i32,
) {
    let host = &mut z.host.secrets.lighthouse;
    host.holder = None;
    host.step = Step::Generators;
    host.ready_ms = now + if z.host.hurried { 0 } else { STARTS_MS };
    play(world, tick, "zmb_jumping_jacks", 2046, quest.fuse_box);
    effect(
        world,
        tick,
        "maps/zombie/fx_zmb_coast_dest_fuse_box",
        quest.fuse_box,
    );
    diag::info!(Sim, "zombies: the fuse is in");
    let door = quest.door.brush.origin;
    scene(
        world,
        &mut z.host.secrets.lighthouse,
        door,
        id,
        (Some(2), ("2", 24_000), 3),
        now,
    );
}

fn delivered(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    id: ClientId,
    now: i32,
) {
    let host = &mut z.host.secrets.lighthouse;
    host.holder = None;
    play(world, tick, "zmb_whooooosh", 2046, quest.tube);
    if host.step == Step::Bottle {
        host.tubes = Some((now, BOTTLE));
        host.step = Step::Listen;
        return;
    }
    host.tubes = Some((now, VRIL));
    host.step = Step::Mend;
    scene(
        world,
        host,
        quest.door.brush.origin,
        id,
        (Some(13), ("5", 17_300), 14),
        now,
    );
    diag::info!(Sim, "zombies: the device is delivered");
}

fn light_on(world: &mut FrameWorld, tick: Tick, host: &mut LighthouseHost, quest: &Lighthouse) {
    host.step = Step::Light;
    play(world, tick, "zmb_varoooooom", 2046, quest.foot);
    diag::info!(Sim, "zombies: the light stands in the lighthouse");
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, quest: &Lighthouse) {
    let rng = world.combat_rng_mut();
    z.host.secrets.lighthouse = LighthouseHost {
        fuse: rng.next_index(quest.fuses.len().max(1)),
        ice: rng.next_index(quest.ice.len().max(1)),
        blown: vec![false; quest.generators.len()],
        dials: quest
            .dials
            .iter()
            .map(|_| rng.next_index(9) as i32)
            .collect(),
        turned: vec![0.0; 3 + quest.dials.len()],
        ..LighthouseHost::default()
    };
}

/// What `id` carries for it, as the corner of the screen shows.
pub(super) fn carries(z: &Zombies, id: ClientId) -> u8 {
    let host = &z.host.secrets.lighthouse;
    if host.holder != Some(id) {
        return 0;
    }
    match host.step {
        Step::Fuse => 1,
        Step::Bottle => 2,
        _ => 3,
    }
}

/// Turns the helm and the dials the rest of the way.
fn turn_all(world: &mut FrameWorld, host: &mut LighthouseHost, quest: &Lighthouse) {
    let wanted = [
        host.wheel as f32 * -60.0,
        f32::from(host.levers[0]) * 25.0,
        f32::from(host.levers[1]) * 25.0,
    ];
    let dials = host.dials.iter().map(|d| *d as f32 * 36.0);
    let step = 300.0 * crate::MATCH_TICK_MS as f32 / 1_000.0;
    let wanted: Vec<f32> = wanted.into_iter().chain(dials).collect();
    for (i, to) in wanted.into_iter().enumerate() {
        let from = host.turned[i];
        if from == to {
            continue;
        }
        let at = from + (to - from).clamp(-step, step);
        host.turned[i] = at;
        let (thing, axis) = match i {
            0 => (&quest.wheel, 2),
            1 | 2 => (&quest.levers[i - 1].1, 2),
            _ => (&quest.dials[i - 3].knob, 0),
        };
        let mut angles = thing.angles;
        angles[axis] += at;
        place(world, thing, thing.origin, angles);
    }
}

/// Whether the far light is lit just now.
fn signals(now: i32) -> bool {
    let long = |c: char| match c {
        '.' => (1, 1),
        '-' => (3, 1),
        _ => (0, 3),
    };
    let units: i32 = SIGNAL.chars().map(|c| long(c).0 + long(c).1).sum();
    let mut left = (now / 200).rem_euclid(units + 7);
    for c in SIGNAL.chars() {
        let (on, off) = long(c);
        if left < on {
            return true;
        }
        left -= on + off;
        if left < 0 {
            return false;
        }
    }
    false
}

fn floor_under(world: &FrameWorld, at: [f32; 3]) -> f32 {
    let to = [at[0], at[1], at[2] - 500.0];
    let hit = world.trace_world(at, to, [-1.0; 3], [1.0; 3], crate::MASK_PLAYER_SOLID);
    at[2] - 500.0 * hit.fraction
}

fn bottle(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    heard: &[(String, Heard)],
    now: i32,
) {
    let host = &mut z.host.secrets.lighthouse;
    let Some((ice, bottle)) = quest.ice.get(host.ice).filter(|_| host.holder.is_none()) else {
        return;
    };
    if let Some((since, floor)) = host.falls {
        let t = ((now - since) as f32 / FALLS_MS as f32).min(1.0);
        let z_now = bottle.0[2] + (floor - bottle.0[2]) * t;
        let caught = world.players_on_foot().into_iter().find(|(_, feet)| {
            flat(*feet, bottle.0) < CATCH && (-10.0..85.0).contains(&(z_now - feet[2]))
        });
        if let Some((id, _)) = caught {
            host.falls = None;
            host.holder = Some(id);
            play(world, tick, "zmb_worf_speed", 2046, bottle.0);
            speak(world, tick, id, 7);
        } else if t >= 1.0 {
            host.falls = None;
            host.ice = (host.ice + 1) % quest.ice.len();
            play(world, tick, "zmb_worf_speed_fail", 2046, bottle.0);
        }
        return;
    }
    let block = (
        std::array::from_fn(|i| ice.0[i] - if i == 2 { 4.0 } else { 14.0 }),
        std::array::from_fn(|i| ice.0[i] + if i == 2 { 18.0 } else { 14.0 }),
    );
    let struck = heard
        .iter()
        .any(|(_, what)| matches!(what, Heard::Stab(..)) && strikes(world, what, block));
    if struck {
        host.falls = Some((now, floor_under(world, bottle.0)));
        play(world, tick, "zmb_ice_shatter", 2046, ice.0);
    }
}

fn boat(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Lighthouse, now: i32) {
    let round = z.view.round;
    let host = &mut z.host.secrets.lighthouse;
    if host.away_round.is_some_and(|was| round > was) {
        host.away_round = None;
        host.sub_ms = Some(now + 5_000);
        host.called = 0;
    }
    let Some(since) = host.sub_ms else {
        return;
    };
    let due = since + SUB_RISES_MS + host.called as i32 * HORN_MS;
    let Some(tone) = quest.course.get(host.called).filter(|_| now >= due) else {
        return;
    };
    // Loud enough to be heard ashore.
    announce_at(world, tick, &format!("zmb_sub_tone_{tone}"), quest.sub.0);
    host.called += 1;
    if host.called == quest.course.len() && !host.company {
        light_on(world, tick, host, quest);
    }
}

/// Heard by everyone wherever they are.
fn announce_at(world: &mut FrameWorld, tick: Tick, line: &str, at: [f32; 3]) {
    let near: Vec<(ClientId, [f32; 3])> = world.players_on_foot();
    let at = near.first().map_or(at, |(_, own)| {
        let d: [f32; 3] = std::array::from_fn(|i| at[i] - own[i]);
        let far = math_iw4::vec3_length(d).max(1.0);
        std::array::from_fn(|i| own[i] + d[i] / far * far.min(300.0))
    });
    play(world, tick, line, 2046, at);
}

fn light(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Lighthouse, now: i32) {
    let up_ms = if z.host.hurried { 5_000 } else { UP_MS };
    let players = z.view.players.len().max(1) as i32;
    if z.host.secrets.lighthouse.gift_ms.is_some() {
        return;
    }
    let sent = z.host.secrets.lighthouse.sent;
    let Some(sent) = sent else {
        let comes = world.creatures.list.iter_mut().find(|c| {
            c.alive()
                && c.view.kind == CreatureKind::Turned
                && flat(c.view.origin, quest.foot) < 70.0
                && (c.view.origin[2] - quest.foot[2]).abs() < 100.0
        });
        if let Some(body) = comes {
            body.heads_for = None;
            body.busy_until_ms = i32::MAX;
            body.lunge = 0.0;
            body.strike_ms = None;
            body.health = SPARE + ESSENCE * players;
            body.view.anim = CreatureAnim::Reach;
            body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
            let (id, at) = (body.view.id, body.view.origin);
            turned::let_go(z, id);
            z.host.secrets.lighthouse.sent = Some(Sent::In(id, now, at));
            z.host.secrets.lighthouse.accepted = false;
            play(world, tick, "zmb_grabit_wontyou", 2046, at);
            diag::info!(Sim, "zombies: the light has somebody");
        }
        return;
    };
    let host = &mut z.host.secrets.lighthouse;
    let (id, to, ends) = match sent {
        Sent::In(id, since, from) => {
            let t = ((now - since) as f32 / TO_LIGHT_MS as f32).min(1.0);
            let to = std::array::from_fn(|i| from[i] + (quest.middle[i] - from[i]) * t);
            if t >= 1.0 {
                host.sent = Some(Sent::Up(id, now));
            }
            (id, to, false)
        }
        Sent::Up(id, since) => {
            let t = ((now - since) as f32 / up_ms as f32).min(1.0);
            let to =
                std::array::from_fn(|i| quest.middle[i] + (quest.top[i] - quest.middle[i]) * t);
            (id, to, t >= 1.0)
        }
    };
    let body = world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.id == id && c.alive());
    if let Some(body) = body {
        body.view.origin = to;
        body.view.angles[1] += 90.0 * crate::MATCH_TICK_MS as f32 / 1_000.0;
        body.busy_until_ms = i32::MAX;
        if body.health <= SPARE && !host.accepted {
            host.accepted = true;
            body.view.anim = CreatureAnim::Idle;
            body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
            diag::info!(Sim, "zombies: the light accepts");
        }
    } else {
        host.accepted = true;
    }
    if ends {
        host.sent = None;
        effect(
            world,
            tick,
            "maps/zombie/fx_zmb_coast_sacrifice_flash",
            quest.top,
        );
        announce_at(world, tick, "zmb_northern_lights", quest.top);
        if host.accepted {
            host.gift_ms = Some(now);
            play(world, tick, "zmb_tingling_sensation", 2046, quest.middle);
        }
        diag::info!(
            Sim,
            "zombies: gone up the light, accepted {}",
            host.accepted
        );
        crate::creatures::kill_where(world, tick, now, |c| c.id == id);
    }
}

fn mend(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    by: Option<ClientId>,
    now: i32,
) {
    let host = &mut z.host.secrets.lighthouse;
    if now >= host.sparks_ms {
        host.sparks_ms = now + 500 + world.combat_rng_mut().next_index(700) as i32;
        effect(
            world,
            tick,
            "maps/zombie/fx_zmb_coast_dest_fuse_box",
            quest.fuse_box,
        );
    }
    let Some(by) = by else {
        return;
    };
    host.step = Step::Done;
    host.drop = true;
    play(world, tick, "zmb_haxorz_suxorz", 2046, quest.fuse_box);
    announce_at(
        world,
        tick,
        "zmb_craziness_supreme",
        quest.door.brush.origin,
    );
    let who = who(world, by);
    let (door, box_at) = (quest.door.brush.origin, quest.fuse_box);
    let host = &mut z.host.secrets.lighthouse;
    host.lines
        .push((now + 500, format!("vox_plr_{who}_egg_response_15"), box_at));
    host.lines
        .push((now + 4_000, "vox_egg_skit_6".to_owned(), door));
    diag::info!(Sim, "zombies: Call of the Dead's quest is done");
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    heard: &[(String, Heard)],
    now: i32,
) {
    let players = world.players_on_foot();
    let host = &mut z.host.secrets.lighthouse;
    turn_all(world, host, quest);
    let due: Vec<_> = host.lines.extract_if(.., |l| now >= l.0).collect();
    for (_, line, at) in due {
        play(world, tick, &line, 2046, at);
    }
    // Whoever dies loses what they had.
    if host
        .holder
        .is_some_and(|id| !players.iter().any(|p| p.0 == id))
    {
        host.holder = None;
        host.fuse = (host.fuse + 1) % quest.fuses.len().max(1);
        host.ice = (host.ice + 1) % quest.ice.len().max(1);
    }
    if !z.view.power {
        return;
    }
    let door = quest.door.brush.origin;
    if host.step == Step::Knock
        && host.murmurs < 3
        && now >= host.talk_ms
        && players
            .iter()
            .any(|(_, at)| flat(*at, door) < 160.0 && (at[2] - door[2]).abs() < 90.0)
    {
        let line = format!("vox_chr_{}_egg_response_0", host.murmurs);
        host.murmurs += 1;
        host.talk_ms = now + 4_000;
        play(world, tick, &line, 2046, door);
    }
    let stabs = |bounds: Option<crate::zombies_map::Corners>| {
        heard.iter().find_map(|(_, what)| match what {
            Heard::Stab(_, _, by) => bounds.filter(|b| strikes(world, what, *b)).map(|_| *by),
            _ => None,
        })
    };
    let (knocks, fixes) = (stabs(quest.door.bounds), stabs(quest.fix.bounds));
    if let Some(by) =
        knocks.filter(|_| fixes.is_none() || z.host.secrets.lighthouse.step != Step::Mend)
    {
        knock(world, z, quest, by, now);
    }
    let host = &mut z.host.secrets.lighthouse;
    match host.step {
        Step::Generators if now >= host.ready_ms => {
            for (i, (over, glow)) in quest.generators.iter().enumerate() {
                let hit = !host.blown[i]
                    && over.bounds.is_some_and(|b| {
                        heard.iter().any(|(name, what)| {
                            let thrown = ["grenade", "doll", "semtex", "gl_"];
                            matches!(what, Heard::Blast(_))
                                && thrown.iter().any(|t| name.contains(t))
                                && strikes(world, what, b)
                        })
                    });
                if hit {
                    host.blown[i] = true;
                    play(world, tick, "zmb_wizzybizzy_explo", 2046, *glow);
                    diag::info!(Sim, "zombies: generator {i} is blown");
                }
            }
            if host.blown.iter().all(|b| *b) {
                host.step = Step::Thirst;
                diag::info!(Sim, "zombies: all generators are blown");
            }
        }
        Step::Bottle => bottle(world, tick, z, quest, heard, now),
        Step::Helm => {
            let at = [
                host.wheel.rem_euclid(6) as u8,
                host.levers[1],
                host.levers[0],
            ];
            if at[..] == quest.course[..3] {
                host.step = Step::Horns;
                host.sub_ms = Some(now + 2_000);
                diag::info!(Sim, "zombies: the course is set");
                announce_at(world, tick, "zmb_ship_horn_poweron", quest.wheel.origin);
                announce_at(world, tick, "zmb_forward_march", quest.sub.0);
            }
        }
        Step::Horns => boat(world, tick, z, quest, now),
        Step::Light => light(world, tick, z, quest, now),
        Step::Mend => mend(world, tick, z, quest, fixes, now),
        _ => {}
    }
    if z.host.secrets.lighthouse.drop {
        let taker = players.iter().find(|(_, at)| {
            flat(*at, quest.reward) < 50.0 && (at[2] - quest.reward[2]).abs() < 80.0
        });
        if let Some((id, _)) = taker
            && z.host_mut(*id).is_some_and(|h| h.busy.is_none())
        {
            z.host.secrets.lighthouse.drop = false;
            occupy(world, z, *id, "tesla_gun_zm", None, now);
            if let Some(busy) = z.host_mut(*id).and_then(|h| h.busy.as_mut()) {
                busy.until_ms = now + REWARD_MS;
            }
            fill_ammo(world, *id, None);
            play(world, tick, "zmb_powerup_grabbed", 2046, quest.reward);
        }
    }
    dress(world, z, quest, now);
}

/// What there is to see of it now.
fn dress(world: &mut FrameWorld, z: &mut Zombies, quest: &Lighthouse, now: i32) {
    let host = &mut z.host.secrets.lighthouse;
    let mut out: Vec<secrets::Prop> = Vec::new();
    let turn = (now as f32 * 0.09) % 360.0;
    let above = |at: [f32; 3], up: f32| [at[0], at[1], at[2] + up];
    let free = host.holder.is_none();
    match host.step {
        Step::Fuse if free => {
            out.extend(
                quest
                    .fuses
                    .get(host.fuse)
                    .map(|f| (0, FUSE_LOOK, f.0.0, f.0.1)),
            );
        }
        Step::Generators if now >= host.ready_ms => {
            for (i, (_, glow)) in quest.generators.iter().enumerate() {
                if !host.blown[i] {
                    out.push((10 + i as u16, GENERATOR_GLOW, *glow, [0.0; 2]));
                }
            }
            let door = quest.door.brush.origin;
            out.push((
                20,
                DOOR_GLOW,
                [door[0] - 37.0, 1200.7, door[2]],
                [0.0, 246.0],
            ));
            out.push((
                21,
                DOOR_GLOW,
                [door[0] + 30.0, 1200.7, door[2] - 3.0],
                [0.0, 312.0],
            ));
        }
        Step::Bottle if free => {
            if let Some((ice, bottle)) = quest.ice.get(host.ice) {
                let mut at = bottle.0;
                if let Some((since, floor)) = host.falls {
                    let t = ((now - since) as f32 / FALLS_MS as f32).min(1.0);
                    at[2] += (floor - at[2]) * t;
                } else {
                    out.push((1, ICE, ice.0, ice.1));
                }
                out.push((2, BOTTLE, at, bottle.1));
            }
        }
        // Alone or not, the course is flashed from afar.
        Step::Helm if signals(now) => out.push((3, SIGNAL_FLASH, quest.signal, [0.0; 2])),
        Step::Deliver if free => out.push((4, VRIL, quest.taken, [0.0, turn])),
        _ => {}
    }
    if host.step > Step::Fuse {
        out.push((9, FUSE_LOOK, above(quest.fuse_box, 16.0), [0.0; 2]));
    }
    if let Some(since) = host.gift_ms {
        let t = ((now - since) as f32 / DOWN_MS as f32).min(1.0);
        let low = above(quest.middle, 45.0);
        let at = above(low, (quest.top[2] - low[2]) * (1.0 - t));
        out.push((4, VRIL, at, [0.0, turn]));
    }
    if let Some((since, look)) = host.tubes {
        let t = (now - since) as f32 / 1_000.0;
        if t < 1.0 {
            out.push((5, look, above(quest.tube, 4.0 + 40.0 * t), [0.0; 2]));
        } else {
            host.tubes = None;
        }
    }
    if let Some(since) = host.sub_ms.filter(|_| host.step < Step::Deliver) {
        let t = ((now - since) as f32 / SUB_RISES_MS as f32).clamp(0.0, 1.0);
        out.push((6, SUB, above(quest.sub.0, SUB_RISE * t), quest.sub.1));
        if host.step > Step::Horns {
            out.push((7, SUB_BEAM, [3409.9, -848.5, 169.0], [333.4, 147.4]));
        }
    }
    if host.step == Step::Light {
        out.push((8, LIGHT_SHAFT, above(quest.top, 67.0), [90.0, 0.0]));
    }
    if host.drop {
        out.push((22, TESLA, above(quest.reward, 40.0), [0.0, turn]));
    }
    host.props.set(world, now, &out);
}

/// Testing: whatever is to be done next is done.
pub(super) fn hurry(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Lighthouse,
    now: i32,
) {
    let Some(&(id, _)) = world.players_on_foot().first() else {
        return;
    };
    let host = &mut z.host.secrets.lighthouse;
    host.talk_ms = now;
    diag::info!(Sim, "zombies: hurries on from {:?}", host.step);
    match host.step {
        Step::Knock | Step::Thirst | Step::Listen => knock(world, z, quest, id, now),
        Step::Fuse => fuse_in(world, tick, z, quest, id, now),
        Step::Generators => {
            host.ready_ms = now;
            host.blown.fill(true);
        }
        Step::Bottle | Step::Deliver => delivered(world, tick, z, quest, id, now),
        Step::Radios => host.step = Step::Helm,
        Step::Helm => {
            host.wheel = i32::from(quest.course[0]);
            host.levers = [quest.course[2], quest.course[1]];
        }
        Step::Horns => host.step = Step::Dials,
        Step::Dials => light_on(world, tick, host, quest),
        Step::Light if host.gift_ms.is_some() => use_it(world, tick, z, id, GIFT, now),
        Step::Light => host.gift_ms = Some(now),
        Step::Mend => mend(world, tick, z, quest, Some(id), now),
        Step::Done => {}
    }
}

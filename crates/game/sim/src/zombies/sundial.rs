//! Shangri-La's side quest: four buttons turn day to an eclipse, and in it
//! is one thing to be done for each of six crystals, for the glyphs between
//! them, and for what lies behind the wall at the top.

use std::collections::BTreeMap;

use super::secrets::{Heard, Prop, Props, strikes};
use super::*;
use crate::zombies_map::Sundial;

const STAGES: usize = 8;
const STAGE_MS: i32 = 300_000;
/// The dials' time, for those who have not heard the seventh radio.
const DIALS_MS: i32 = 60_000;
/// How long a button stays pressed alone, and with company.
const PRESSED_MS: [i32; 2] = [10_000, 1_000];
const RISES: f32 = 34.0;
const REACH: f32 = 22.0;
/// The eclipse lasts this long after a stage is done.
const ENDS_MS: i32 = 5_000;
const RINGS_MS: i32 = 60_000;
/// The crystal over its holder, and how far under the ground one waits.
const OVER_HOLDER: f32 = 134.0;
const UNDER: f32 = 170.0;
const FALLS_MS: i32 = 1_400;
const LEG_MS: i32 = 1_000;
const FLIES_MS: i32 = 4_000;
/// A map's speeds are miles an hour.
const MPH: f32 = 17.6;
const WATER_MS: i32 = 6_000;
const WATER_RESTS_MS: i32 = 30_000;
/// The least anyone does down the slide.
const SLIDES: f32 = 340.0;

/// Which crystals the ray goes to from each; 0 is anywhere, 9 the meteorite.
const BOUNCES: [&[u8]; 6] = [
    &[2, 4, 3, 5, 6, 0],
    &[1, 2, 3, 4, 1, 0],
    &[4, 3, 1, 3, 5, 0],
    &[1, 3, 2, 6, 5, 0],
    &[6, 5, 6, 1, 3, 5, 0],
    &[5, 6, 1, 4, 2, 1, 3, 9],
];

/// What the four say as each stage begins, and how long each line is.
const SKITS: [&[(&str, i32)]; STAGES] = [
    &[
        ("1_0", 772),
        ("1_1", 608),
        ("1_2", 466),
        ("1_3", 1752),
        ("1_4", 1088),
    ],
    &[
        ("2_0", 644),
        ("2_1", 1146),
        ("2_2", 826),
        ("2_3", 843),
        ("2_4", 1626),
    ],
    &[
        ("3_0", 1094),
        ("3_1", 398),
        ("3_2", 212),
        ("3_3", 1162),
        ("3_3a", 619),
        ("3_4", 635),
    ],
    &[
        ("4a_0", 698),
        ("4a_1", 1350),
        ("4a_2", 971),
        ("4a_3", 447),
        ("4a_4", 594),
        ("4a_5", 349),
        ("4a_6", 357),
        ("4a_7", 734),
    ],
    &[
        ("5_0", 936),
        ("5_1", 412),
        ("5_2", 854),
        ("5_3", 1372),
        ("5_4", 755),
    ],
    &[
        ("6_0", 758),
        ("6_1", 679),
        ("6_2", 1091),
        ("6_3", 387),
        ("6_4", 1042),
        ("6_5", 660),
        ("6_6", 477),
    ],
    &[
        ("7a_0", 1389),
        ("7a_1", 2303),
        ("7a_2", 289),
        ("7a_3", 938),
        ("7a_4", 723),
    ],
    &[
        ("8_0", 854),
        ("8_1", 996),
        ("8_2", 384),
        ("8_3", 611),
        ("8_4", 2338),
    ],
];
/// The map counts its voices' lengths in packets of so many milliseconds.
const PACKET_MS: i32 = 2;

/// The story told in a stage: its first part as it begins, the rest once it
/// is done. A `*` is the player's own.
fn story(stage: usize) -> (&'static [&'static str], &'static [&'static str]) {
    match stage {
        0 => (
            &["1_0", "1_1*", "1_2", "1_3", "1_4", "1_5*"],
            &["1_6", "1_7"],
        ),
        1 => (&["2_0*", "2_1", "2_2*"], &["2_3"]),
        3 => (&["3_0", "3_1", "3_2", "3_3*"], &["3_8", "3_9"]),
        4 => (&["4_0", "4_1*"], &["4_2", "4_3"]),
        7 => (
            &["5_0", "5_1", "5_2", "5_3*"],
            &["5_4", "5_5", "5_6", "5_7", "5_8"],
        ),
        _ => (&[], &[]),
    }
}

/// The third stage's crystal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Crystal {
    /// Stuck where the meteor left it.
    #[default]
    Stuck,
    Falls(i32),
    Lies,
    /// Small enough to be knifed on.
    Small,
    Rolls(f32),
    /// At the slide's foot, until the geyser goes.
    Waits,
    Flies(i32),
}

/// How the stage under way stands.
#[derive(Clone, Debug, Default)]
struct Now {
    /// The button, the lever, the valve, the spikes: whatever comes first.
    begun: bool,
    done_ms: Option<i32>,
    /// Which glyph lies on which place, in both rooms.
    order: [Vec<usize>; 2],
    matched: Vec<bool>,
    picked: [Option<usize>; 2],
    /// After a mistake both must be left again.
    left: bool,
    out: f32,
    on_plate: bool,
    crystal: Crystal,
    valve: u8,
    burned: Vec<bool>,
    wet: Vec<bool>,
    carved: Vec<bool>,
    turns: Vec<i32>,
    right: Vec<usize>,
    ringing: Vec<usize>,
    /// All four sound until then.
    rings_ms: i32,
    shrunk: bool,
    /// The dynamite on its way down since then, or gone.
    falls: Option<i32>,
    dropped: bool,
    given: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SundialHost {
    /// How many stages are done.
    pub stage: usize,
    since: Option<i32>,
    now: Now,
    pressed: Vec<i32>,
    up: f32,
    turned: f32,
    /// How far each crystal has come up.
    risen: Vec<f32>,
    holder: Option<ClientId>,
    seventh: bool,
    radio_ms: i32,
    /// Where burners went up since last time.
    pub burned: Vec<[f32; 3]>,
    /// The ray between the crystals: from which, the next leg, whether it is
    /// the strong one, and since when it is under way.
    ray: Option<(usize, usize, bool, i32)>,
    from: [f32; 3],
    to: [f32; 3],
    swings: Vec<i32>,
    water_ms: Option<i32>,
    slide: bool,
    prize: bool,
    /// Nobody's perks are lost any more.
    pub keeps: bool,
    lines: Vec<(i32, String, [f32; 3])>,
    out: BTreeMap<u16, ([f32; 3], [f32; 3])>,
    props: Props,
}

const BUTTONS: u16 = 0;
const SWITCH: u16 = 4;
const LEVER: u16 = 5;
const VALVE: u16 = 6;
const PULL: u16 = 7;
const WALL: u16 = 8;
const PRIZE: u16 = 9;
const WATER: u16 = 10;
const DIALS: u16 = 16;
const RADIOS: u16 = 32;

fn above(at: [f32; 3], up: f32) -> [f32; 3] {
    [at[0], at[1], at[2] + up]
}

/// Which way is up for something that lies at `angles`.
fn up_of(angles: [f32; 3]) -> [f32; 3] {
    let [(sp, cp), (sy, cy), (sr, cr)] = angles.map(|a| a.to_radians().sin_cos());
    [cr * sp * cy + sr * sy, cr * sp * sy - sr * cy, cr * cp]
}

fn along(piece: &Piece, by: f32) -> [f32; 3] {
    let up = up_of(piece.angles);
    std::array::from_fn(|i| piece.origin[i] + up[i] * by)
}

fn around(at: [f32; 3], wide: f32, high: f32) -> crate::zombies_map::Corners {
    (
        std::array::from_fn(|i| at[i] - if i == 2 { high } else { wide }),
        std::array::from_fn(|i| at[i] + if i == 2 { high } else { wide }),
    )
}

fn hit(world: &FrameWorld, heard: &[(String, Heard)], gun: &str, at: [f32; 3], wide: f32) -> bool {
    heard
        .iter()
        .any(|(name, what)| name.contains(gun) && strikes(world, what, around(at, wide, wide)))
}

fn blasted(heard: &[(String, Heard)], gun: &str, at: [f32; 3], reach: f32) -> bool {
    heard.iter().any(|(name, what)| {
        matches!(what, Heard::Blast(b) if name.contains(gun)
            && flat(*b, at).hypot(b[2] - at[2]) < reach)
    })
}

impl SundialHost {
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

    fn tell(&mut self, world: &mut FrameWorld, quest: &Sundial, lines: &[&str], from: i32) {
        let at = quest.told[self.stage.min(STAGES - 1)];
        let speaker = world.players_on_foot().first().copied();
        let mut then = from;
        for line in lines {
            let own = line.strip_suffix('*');
            let (name, place) = match (own, speaker) {
                (Some(line), Some((id, feet))) => {
                    let variant = ["a", "b", "c", "d"][usize::from(who(world, id)).min(3)];
                    (format!("vox_egg_story_{line}{variant}"), feet)
                }
                _ => (format!("vox_egg_story_{}", own.unwrap_or(line)), at),
            };
            self.lines.push((then, name, place));
            then += 3_200;
        }
    }

    fn begin(
        &mut self,
        world: &mut FrameWorld,
        tick: Tick,
        z: &mut Zombies,
        quest: &Sundial,
        now: i32,
    ) {
        let rng = world.combat_rng_mut();
        let mut shuffled = |n: usize| {
            let mut order: Vec<usize> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, rng.next_index(i + 1));
            }
            order
        };
        let mut right = shuffled(quest.gongs.len());
        right.truncate(4);
        self.now = Now {
            order: [shuffled(12), shuffled(12)],
            matched: vec![false; 12],
            burned: vec![false; quest.leaks.len()],
            wet: vec![false; quest.spots.len()],
            carved: vec![false; quest.rough.len()],
            right,
            ..Now::default()
        };
        self.now.turns = quest
            .dials
            .iter()
            .map(|_| 1 + rng.next_index(3) as i32)
            .collect();
        self.since = Some(now);
        self.pressed.fill(0);
        z.view.eclipse = true;
        diag::info!(Sim, "zombies: the eclipse begins, stage {}", self.stage + 1);
        play(
            world,
            tick,
            "evt_sq_gen_transition_start",
            2046,
            quest.dial.origin,
        );
        play(
            world,
            tick,
            "evt_sq_gen_sundial_emerge",
            2046,
            quest.dial.origin,
        );
        let mut then = now + 1_000;
        for (line, long) in SKITS[self.stage] {
            self.lines.push((
                then,
                format!("vox_egg_skit_travel_{line}"),
                quest.dial.origin,
            ));
            then += long * PACKET_MS + 250;
        }
        match self.stage {
            2 => {
                let at = quest.falls[0];
                play(
                    world,
                    tick,
                    "evt_sq_lgs_meteor_incoming",
                    2046,
                    above(at, 60.0),
                );
                self.lines
                    .push((now + 3_300, "evt_sq_lgs_meteor_impact".to_owned(), at));
            }
            // These wait for their button, or their company.
            0 | 1 => {}
            stage => self.tell(world, quest, story(stage).0, then),
        }
    }

    /// Day again. Another try must be made for what is not done.
    fn end(
        &mut self,
        world: &mut FrameWorld,
        tick: Tick,
        z: &mut Zombies,
        quest: &Sundial,
        done: bool,
        now: i32,
    ) {
        self.since = None;
        self.now = Now::default();
        self.holder = None;
        z.view.eclipse = false;
        play(
            world,
            tick,
            "evt_sq_gen_transition_end",
            2046,
            quest.dial.origin,
        );
        if !done {
            diag::info!(
                Sim,
                "zombies: the eclipse is over, stage {} fails",
                self.stage + 1
            );
            let try_n = world.combat_rng_mut().next_index(2);
            let lines = ["0_0", "0_1", "0_2", "0_3", "1_0", "1_1", "2_2", "3_3"];
            for (i, line) in lines[try_n * 4..][..4].iter().enumerate() {
                let when = now + 1_000 + i as i32 * 3_000;
                self.lines
                    .push((when, format!("vox_egg_skit_fail_{line}"), quest.dial.origin));
            }
            return;
        }
        self.stage += 1;
        diag::info!(Sim, "zombies: stage {} of the eclipse is done", self.stage);
        if self.stage == STAGES {
            self.prize = true;
        }
    }

    /// How many crystals are up, counted from the stages done.
    fn raised(&self, crystal: usize) -> bool {
        // The sixth comes with the dials, after two stages for it.
        self.stage > if crystal == 5 { 6 } else { crystal }
    }
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], u16)> {
    let Some(quest) = z.map.secrets.sundial.as_ref().filter(|_| z.view.power) else {
        return Vec::new();
    };
    let host = &z.host.secrets.sundial;
    let mut out: Vec<([f32; 3], u16)> = quest
        .radios
        .iter()
        .enumerate()
        .map(|(i, r)| (r.0.origin, RADIOS + i as u16))
        .collect();
    if host.water_ms.is_none() {
        out.push((quest.waterfall.press, WATER));
    }
    if host.prize {
        out.push((quest.prize.origin, PRIZE));
    }
    if host.since.is_none() {
        if host.stage < STAGES {
            out.extend(
                quest
                    .buttons
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (b.origin, BUTTONS + i as u16)),
            );
        }
        return out;
    }
    let now = &host.now;
    match host.stage {
        0 if !now.begun => out.push((quest.switch.origin, SWITCH)),
        1 if now.on_plate && now.done_ms.is_none() => out.push((quest.lever.origin, LEVER)),
        3 if now.valve < 4 => out.push((quest.valve.origin, VALVE)),
        3 if now.burned.iter().all(|b| *b) && now.done_ms.is_none() => {
            out.push((quest.pull.origin, PULL));
        }
        6 => out.extend(
            quest
                .dials
                .iter()
                .enumerate()
                .map(|(i, d)| (d.origin, DIALS + i as u16)),
        ),
        7 if now.shrunk && !now.given && host.holder.is_some() => {
            out.push((quest.wall.origin, WALL));
        }
        _ => {}
    }
    out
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
    let Some(quest) = &map.secrets.sundial else {
        return;
    };
    let mut host = std::mem::take(&mut z.host.secrets.sundial);
    match which {
        SWITCH => {
            host.now.begun = true;
            play(world, tick, "evt_sq_gen_button", 2046, quest.switch.origin);
            host.tell(world, quest, story(0).0, now + 1_000);
        }
        LEVER => {
            host.now.done_ms = Some(now);
            play(
                world,
                tick,
                "evt_sq_dgcwf_lever_success",
                2046,
                quest.lever.origin,
            );
            play(world, tick, "evt_sq_dgcwf_gears", 2046, quest.lever.origin);
        }
        VALVE => {
            host.now.valve += 1;
            play(world, tick, "evt_sq_ptt_valve", 2046, quest.valve.origin);
            if host.now.valve == 4 {
                play(
                    world,
                    tick,
                    "evt_sq_ptt_gas_release",
                    2046,
                    quest.valve.origin,
                );
                diag::info!(Sim, "zombies: the gas is on");
            }
        }
        PULL => {
            host.now.done_ms = Some(now);
            play(
                world,
                tick,
                "evt_sq_ptt_lever_pull",
                2046,
                quest.pull.origin,
            );
            play(world, tick, "evt_sq_ptt_trash_end", 2046, quest.pull.origin);
        }
        WALL if host.holder == Some(id) => {
            host.holder = None;
            host.now.given = true;
            host.tell(world, quest, story(7).1, now);
            diag::info!(Sim, "zombies: the dynamite is handed over");
        }
        PRIZE => {
            host.prize = false;
            host.keeps = true;
            play(
                world,
                tick,
                "evt_sq_bag_gain_perks",
                2046,
                quest.prize.origin,
            );
            for (id, _) in world.players_on_foot() {
                for _ in 0..map.perks.len() {
                    free_perk(world, z, id);
                }
            }
            diag::info!(Sim, "zombies: Shangri-La's quest is done");
        }
        WATER => {
            host.water_ms = Some(now);
            play(
                world,
                tick,
                "evt_waterfall_trap",
                2046,
                quest.waterfall.sound,
            );
            diag::info!(Sim, "zombies: the waterfall comes down");
        }
        RADIOS.. => {
            let (radio, number) = &quest.radios[usize::from(which - RADIOS)];
            if now >= host.radio_ms {
                host.radio_ms = now + 20_000;
                host.seventh |= *number == 7;
                let own = if *number == 2 {
                    ["a", "b", "c", "d"][usize::from(who(world, id)).min(3)]
                } else {
                    ""
                };
                let line = format!("vox_radio_egg_{}{own}", number.saturating_sub(1));
                play(world, tick, &line, 2046, radio.origin);
            }
        }
        DIALS.. => {
            let i = usize::from(which - DIALS);
            if let Some(turns) = host
                .now
                .turns
                .get_mut(i)
                .filter(|_| host.now.done_ms.is_none())
            {
                *turns += 1;
                play(
                    world,
                    tick,
                    "evt_sq_bttp2_wheel_turn",
                    2046,
                    quest.dials[i].origin,
                );
            }
        }
        _ => {
            let i = usize::from(which - BUTTONS);
            let company = usize::from(z.view.players.len() > 1);
            if let Some(until) = host.pressed.get_mut(i).filter(|until| **until <= now) {
                *until = now + PRESSED_MS[company];
                play(
                    world,
                    tick,
                    "evt_sq_gen_button",
                    2046,
                    quest.buttons[i].origin,
                );
            }
        }
    }
    z.host.secrets.sundial = host;
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, quest: &Sundial) {
    z.host.secrets.sundial = SundialHost {
        pressed: vec![0; 4],
        risen: vec![0.0; 6],
        swings: vec![i32::MIN / 2; quest.gongs.len()],
        ..SundialHost::default()
    };
    z.view.eclipse = false;
    if let Some(blocker) = &quest.blocker {
        solid(world, blocker, true);
        place(world, blocker, blocker.origin, blocker.angles);
    }
}

/// Whether `id` carries the dynamite.
pub(super) fn carries(z: &Zombies, id: ClientId) -> u8 {
    if z.host.secrets.sundial.holder == Some(id) {
        4
    } else {
        0
    }
}

fn tiles(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SundialHost,
    quest: &Sundial,
    players: &[(ClientId, [f32; 3])],
) {
    let stage = &mut host.now;
    let mut stands = [None; 2];
    for (k, stand) in stands.iter_mut().enumerate() {
        *stand = quest.blanks[k].iter().enumerate().position(|(at, blank)| {
            !stage.matched[stage.order[k][at]]
                && players.iter().any(|(_, feet)| {
                    flat(*feet, blank.origin) < REACH && (feet[2] - blank.origin[2]).abs() < 40.0
                })
        });
    }
    if stage.left {
        // Both are left before anything counts again.
        if stands == [None; 2] {
            stage.left = false;
        }
        return;
    }
    let alone = players.len() < 2;
    for k in 0..2 {
        if stands[k] != stage.picked[k] && (stands[k].is_some() || !alone) {
            stage.picked[k] = stands[k];
            if let Some(at) = stands[k] {
                play(
                    world,
                    tick,
                    "evt_sq_oafc_glyph_activate",
                    2046,
                    quest.blanks[k][at].origin,
                );
            }
        }
    }
    let [Some(a), Some(b)] = stage.picked else {
        return;
    };
    let glyph = stage.order[0][a];
    let same = glyph == stage.order[1][b];
    let sound = if same {
        "evt_sq_oafc_glyph_correct"
    } else {
        "evt_sq_oafc_glyph_wrong"
    };
    play(world, tick, sound, 2046, quest.blanks[0][a].origin);
    play(world, tick, sound, 2046, quest.blanks[1][b].origin);
    stage.picked = [None; 2];
    if same {
        stage.matched[glyph] = true;
        let left = stage.matched.iter().filter(|m| !**m).count();
        diag::info!(Sim, "zombies: two glyphs match, {left} to go");
        return;
    }
    diag::info!(Sim, "zombies: the glyphs do not match");
    stage.matched.fill(false);
    stage.left = true;
}

/// Where on its way down the slide the crystal is, `far` along.
fn rolled(quest: &Sundial, far: f32) -> Option<([f32; 3], f32, usize)> {
    let mut left = far;
    for (i, leg) in quest.rolls.windows(2).enumerate() {
        let d: [f32; 3] = std::array::from_fn(|k| leg[1].0[k] - leg[0].0[k]);
        let long = math_iw4::vec3_length(d);
        if left <= long {
            let t = left / long.max(0.001);
            return Some((std::array::from_fn(|k| leg[0].0[k] + d[k] * t), leg[0].1, i));
        }
        left -= long;
    }
    None
}

fn meteor(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SundialHost,
    quest: &Sundial,
    heard: &[(String, Heard)],
    landed: bool,
    now: i32,
) {
    let lies = quest.falls[quest.falls.len() - 1];
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    host.now.crystal = match host.now.crystal {
        Crystal::Stuck => {
            if blasted(heard, "", quest.falls[0], 130.0) {
                play(world, tick, "evt_sq_lgs_crystal_pry", 2046, quest.falls[0]);
                Crystal::Falls(now)
            } else {
                Crystal::Stuck
            }
        }
        Crystal::Falls(since) if now >= since + FALLS_MS => {
            play(world, tick, "evt_sq_lgs_crystal_land", 2046, lies);
            Crystal::Lies
        }
        Crystal::Lies if hit(world, heard, "shrink_ray", lies, 30.0) => {
            play(world, tick, "evt_sq_lgs_crystal_shrink", 2046, lies);
            Crystal::Small
        }
        Crystal::Small if hit(world, heard, "knife", lies, 24.0) => {
            play(world, tick, "evt_sq_lgs_crystal_knife", 2046, lies);
            play(world, tick, "evt_sq_lgs_crystal_roll", 2046, lies);
            Crystal::Rolls(0.0)
        }
        Crystal::Rolls(far) => match rolled(quest, far) {
            Some((_, _, leg)) if leg >= quest.gate && !host.slide => Crystal::Rolls(far),
            Some((_, speed, _)) => Crystal::Rolls(far + speed * MPH * step),
            None => {
                diag::info!(Sim, "zombies: the crystal waits for the geyser");
                Crystal::Waits
            }
        },
        // The minecart sets the geyser off as it comes down.
        Crystal::Waits if landed => {
            let at = quest.rolls[quest.rolls.len() - 1].0;
            effect(world, tick, "maps/zombie_temple/fx_ztem_geyser_os", at);
            play(world, tick, "evt_geyser_blast", 2046, at);
            host.lines.push((
                now + 2_000,
                "evt_sq_lgs_crystal_incoming".to_owned(),
                quest.holder.origin,
            ));
            Crystal::Flies(now)
        }
        Crystal::Flies(since) if now >= since + FLIES_MS && host.now.done_ms.is_none() => {
            play(
                world,
                tick,
                "evt_sq_lgs_crystal_landinholder",
                2046,
                quest.holder.origin,
            );
            host.now.done_ms = Some(now);
            Crystal::Flies(since)
        }
        stays => stays,
    };
}

fn gongs(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SundialHost,
    quest: &Sundial,
    heard: &[(String, Heard)],
    now: i32,
) {
    let struck = quest.gongs.iter().position(|gong| {
        let middle = above(gong.origin, 36.0);
        heard.iter().any(|(_, what)| {
            matches!(what, Heard::Stab(..)) && strikes(world, what, around(middle, 34.0, 40.0))
        })
    });
    let Some(i) = struck.filter(|i| now > host.swings[*i] + 800) else {
        return;
    };
    host.swings[i] = now;
    let at = quest.gongs[i].origin;
    play(world, tick, "evt_sq_bag_gong_hit", 2046, at);
    if host.stage != 7
        || host.since.is_none()
        || now < host.now.rings_ms
        || host.now.ringing.contains(&i)
    {
        return;
    }
    if !host.now.right.contains(&i) {
        play(world, tick, "evt_sq_bag_gong_incorrect", 2046, at);
        host.now.ringing.clear();
        diag::info!(Sim, "zombies: the wrong gong");
        return;
    }
    host.now.ringing.push(i);
    let rung = host.now.ringing.len();
    play(
        world,
        tick,
        &format!("evt_sq_bag_gong_correct_loop_{rung}"),
        2046,
        at,
    );
    diag::info!(Sim, "zombies: {rung} gongs sound");
    if rung == 4 {
        host.now.ringing.clear();
        host.now.rings_ms = now + RINGS_MS;
    }
}

/// The shrink ray sent from crystal to crystal.
fn bounce(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SundialHost,
    quest: &Sundial,
    heard: &[(String, Heard)],
    now: i32,
) {
    let over = |i: usize| above(quest.crystals[i].origin, OVER_HOLDER);
    let Some((first, leg, strong, since)) = host.ray else {
        let struck =
            (0..6).find(|&i| host.raised(i) && hit(world, heard, "shrink_ray", over(i), 26.0));
        if let Some(i) = struck {
            let strong =
                now < host.now.rings_ms && hit(world, heard, "shrink_ray_upgraded", over(i), 26.0);
            host.from = over(i);
            host.ray = Some((i, 0, strong, now - LEG_MS));
        }
        return;
    };
    if now < since + LEG_MS {
        return;
    }
    if leg > 0 {
        host.from = host.to;
    }
    let from = host.from;
    let path = BOUNCES[first];
    let sound = |world: &mut FrameWorld, name: &str| play(world, tick, name, 2046, from);
    let next = path.get(leg).copied().unwrap_or(0);
    let stage = host.stage == 7 && host.since.is_some();
    match next {
        9 => {
            host.ray = None;
            host.to = quest.meteor.origin;
            if strong && stage && !host.now.shrunk {
                host.now.shrunk = true;
                sound(world, "evt_sq_bag_crystal_bounce_correct");
                effect(
                    world,
                    tick,
                    "maps/zombie_temple/fx_ztem_meteor_shrink",
                    quest.meteor.origin,
                );
                play(
                    world,
                    tick,
                    "evt_sq_bag_shrink_meteor",
                    2046,
                    quest.meteor.origin,
                );
                play(
                    world,
                    tick,
                    "evt_sq_bag_meteor_fall",
                    2046,
                    quest.wall.origin,
                );
                diag::info!(Sim, "zombies: the meteorite shrinks");
            } else {
                sound(world, "evt_sq_bag_crystal_bounce_fail");
            }
        }
        n if n > 0 && host.raised(usize::from(n) - 1) => {
            let to = usize::from(n) - 1;
            sound(world, "evt_sq_bag_crystal_bounce_correct");
            host.to = over(to);
            host.lines
                .push((now + 500, format!("evt_sq_bag_crystal_hit_{leg}"), host.to));
            host.ray = Some((first, leg + 1, strong, now));
            if to == 1 && strong && stage && !host.now.dropped {
                host.now.dropped = true;
                host.now.falls = Some(now + 500);
                diag::info!(Sim, "zombies: the dynamite falls");
            }
        }
        _ => {
            sound(world, "evt_sq_bag_crystal_bounce_fail");
            host.ray = None;
        }
    }
}

/// The end of the eighth stage; whether the dynamite went off.
fn wall(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut SundialHost,
    quest: &Sundial,
    players: &[(ClientId, [f32; 3])],
    now: i32,
) -> bool {
    if let Some(since) = host.now.falls {
        let at = falling(quest, since, now);
        let caught = players
            .iter()
            .find(|(_, feet)| flat(*feet, at) < 40.0 && (-10.0..85.0).contains(&(at[2] - feet[2])));
        if let Some((id, feet)) = caught {
            host.now.falls = None;
            host.holder = Some(*id);
            play(world, tick, "evt_sq_bag_dynamite_catch", 2046, *feet);
            diag::info!(Sim, "zombies: client {} catches the dynamite", id.0);
        } else if now >= since + FALLS_MS {
            play(
                world,
                tick,
                "evt_sq_bag_dynamite_explosion",
                2046,
                quest.lands,
            );
            effect(world, tick, "explosions/fx_default_explosion", quest.lands);
            return true;
        }
    }
    // Whoever carried it is gone.
    if host
        .holder
        .is_some_and(|id| !players.iter().any(|p| p.0 == id))
    {
        host.holder = None;
        return true;
    }
    let away = players
        .iter()
        .all(|(_, feet)| flat(*feet, quest.wall.origin) > 360.0);
    if host.now.given && away && host.now.done_ms.is_none() && !players.is_empty() {
        host.now.done_ms = Some(now);
        play(
            world,
            tick,
            "evt_sq_bag_dynamite_explosion",
            2046,
            quest.wall.origin,
        );
        effect(
            world,
            tick,
            "explosions/fx_default_explosion",
            above(quest.wall.origin, 40.0),
        );
    }
    false
}

fn falling(quest: &Sundial, since: i32, now: i32) -> [f32; 3] {
    let t = ((now - since) as f32 / FALLS_MS as f32).clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        quest.dynamite.origin[i] + (quest.lands[i] - quest.dynamite.origin[i]) * t
    })
}

/// The slide's gate, whoever is on it, and the waterfall.
fn water(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    host: &mut SundialHost,
    quest: &Sundial,
    now: i32,
) {
    if !host.slide
        && z.map
            .doors
            .iter()
            .enumerate()
            .any(|(i, door)| z.view.open[i] && door.leads_to_slide())
    {
        host.slide = true;
        if let Some(blocker) = &quest.blocker {
            solid(world, blocker, false);
            place(world, blocker, sunk(blocker), blocker.angles);
        }
        diag::info!(Sim, "zombies: the slide is open");
    }
    if host.slide {
        let legs = &quest.rolls[quest.gate.min(quest.rolls.len() - 2)..];
        // The last few are the crystal's own way through the pool.
        for (id, feet) in world.players_on_foot() {
            let on = legs.windows(2).take(8).find_map(|leg| {
                let d: [f32; 3] = std::array::from_fn(|k| leg[1].0[k] - leg[0].0[k]);
                let long = d[0].hypot(d[1]).max(1.0);
                let far = ((feet[0] - leg[0].0[0]) * d[0] + (feet[1] - leg[0].0[1]) * d[1]) / long;
                let t = far / long;
                let at: [f32; 3] = std::array::from_fn(|k| leg[0].0[k] + d[k] * t);
                ((0.0..1.0).contains(&t) && flat(at, feet) < 90.0 && (feet[2] - at[2]).abs() < 60.0)
                    .then_some([d[0] / long, d[1] / long])
            });
            if let (Some(way), Some(ps)) = (on, world.player_mut(id)) {
                let speed = ps.velocity[0] * way[0] + ps.velocity[1] * way[1];
                if speed < SLIDES {
                    let more = (SLIDES - speed).min(60.0);
                    ps.velocity[0] += way[0] * more;
                    ps.velocity[1] += way[1] * more;
                }
            }
        }
    }
    let Some(since) = host.water_ms else {
        return;
    };
    if now >= since + WATER_MS + WATER_RESTS_MS {
        host.water_ms = None;
    } else if (since + 500..since + WATER_MS).contains(&now) {
        let under = |at: [f32; 3]| quest.waterfall.under.iter().any(|v| v.holds(at));
        crate::creatures::kill_where(world, tick, now, |c| under(c.origin));
    }
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Sundial,
    heard: &[(String, Heard)],
    now: i32,
) {
    let mut host = std::mem::take(&mut z.host.secrets.sundial);
    let players = world.players_on_foot();
    let due: Vec<_> = host.lines.extract_if(.., |l| now >= l.0).collect();
    for (_, line, at) in due {
        play(world, tick, &line, 2046, at);
    }
    water(world, tick, z, &mut host, quest, now);
    gongs(world, tick, &mut host, quest, heard, now);
    bounce(world, tick, &mut host, quest, heard, now);
    let burned = std::mem::take(&mut host.burned);
    if let Some(since) = host.since {
        let stage = host.stage;
        let was_done = host.now.done_ms.is_some();
        let mut fails = false;
        match stage {
            0 if host.now.begun && !was_done => {
                tiles(world, tick, &mut host, quest, &players);
                if host.now.matched.iter().all(|m| *m) {
                    play(
                        world,
                        tick,
                        "evt_sq_oafc_glyph_complete",
                        2046,
                        quest.told[0],
                    );
                    play(world, tick, "evt_sq_oafc_kachunk", 2046, quest.told[0]);
                    host.now.done_ms = Some(now);
                }
            }
            1 => {
                let on = players
                    .iter()
                    .filter(|(_, at)| quest.plate.holds(*at))
                    .count();
                // Three hold it down; one alone need not.
                let held = players.len() < 2 || on >= players.len().min(3);
                if held != host.now.on_plate {
                    host.now.on_plate = held;
                    let sound = if held {
                        "evt_sq_dgcwf_lever_kachunk"
                    } else {
                        "evt_sq_dgcwf_lever_dechunk"
                    };
                    play(world, tick, sound, 2046, quest.lever.origin);
                }
                if on > 0 && !host.now.begun {
                    host.now.begun = true;
                    host.tell(world, quest, story(1).0, now);
                }
            }
            2 if now > since + 3_300 => {
                let landed = minecart::landed(z, now);
                meteor(world, tick, &mut host, quest, heard, landed, now);
            }
            3 if host.now.valve == 4 => {
                for (i, leak) in quest.leaks.iter().enumerate() {
                    let near = |at: &[f32; 3]| {
                        flat(*at, leak.foot) < 140.0
                            && (-70.0..135.0).contains(&(at[2] - leak.foot[2]))
                    };
                    if !host.now.burned[i] && burned.iter().any(near) {
                        host.now.burned[i] = true;
                        play(world, tick, "evt_sq_ptt_gas_ignite", 2046, leak.mouth);
                        let lit = host.now.burned.iter().filter(|b| **b).count();
                        host.lines.push((
                            now + 1_500,
                            format!("vox_egg_story_3_{}", 3 + lit),
                            quest.told[3],
                        ));
                        diag::info!(Sim, "zombies: {lit} gas leaks burn");
                    }
                }
            }
            4 if !was_done => {
                for (i, spot) in quest.spots.iter().enumerate() {
                    if !host.now.wet[i] && blasted(heard, "spikemore", spot.0, 210.0) {
                        host.now.wet[i] = true;
                        play(world, tick, "evt_sq_std_spray_start", 2046, spot.0);
                        diag::info!(Sim, "zombies: water comes out of spot {i}");
                    }
                }
                let falls = host.water_ms.is_some_and(|at| now - at < 1_000);
                if falls && host.now.wet.iter().all(|w| *w) {
                    host.now.done_ms = Some(now);
                }
            }
            5 if !was_done => {
                if !host.now.begun && blasted(heard, "", quest.spikes.origin, 150.0) {
                    host.now.begun = true;
                    play(
                        world,
                        tick,
                        "evt_sq_bttp_wood_explo",
                        2046,
                        quest.spikes.origin,
                    );
                    effect(
                        world,
                        tick,
                        "maps/zombie_temple/fx_ztem_dest_wood_barrier",
                        quest.spikes.origin,
                    );
                }
                for (i, glyph) in quest.rough.iter().enumerate() {
                    if !host.now.carved[i] && hit(world, heard, "knife", glyph.origin, 26.0) {
                        host.now.carved[i] = true;
                        play(world, tick, "evt_sq_bttp_carve", 2046, glyph.origin);
                        let left = host.now.carved.iter().filter(|c| !**c).count();
                        diag::info!(Sim, "zombies: a glyph is carved, {left} to go");
                    }
                }
                if host.now.begun && host.now.carved.iter().all(|c| *c) {
                    host.now.done_ms = Some(now);
                }
            }
            6 if !was_done && host.now.turns.iter().all(|t| t.rem_euclid(4) == 0) => {
                host.now.done_ms = Some(now);
            }
            7 => fails = wall(world, tick, &mut host, quest, &players, now),
            _ => {}
        }
        if !was_done && host.now.done_ms.is_some() && stage != 7 {
            host.tell(world, quest, story(stage).1, now + 500);
        }
        let limit = if stage == 6 && !host.seventh {
            DIALS_MS
        } else {
            STAGE_MS
        };
        let late = host.now.done_ms.is_none() && !host.now.given && now >= since + limit;
        // Down a quarter at a time.
        let part = (now - since) as f32 / limit as f32;
        let wanted = if part > 1.0 {
            0.0
        } else {
            1.0 - (part * 4.0).floor() / 4.0
        };
        if (wanted - host.up).abs() > 0.2 && host.up > wanted {
            play(
                world,
                tick,
                "evt_sq_gen_sundial_timer",
                2046,
                quest.dial.origin,
            );
        }
        host.up += (wanted - host.up).clamp(-0.05, 0.2);
        host.turned += if wanted == host.up { 0.0 } else { 18.0 };
        if fails || late {
            host.end(world, tick, z, quest, false, now);
        } else if host.now.done_ms.is_some_and(|at| now >= at + ENDS_MS) {
            host.end(world, tick, z, quest, true, now);
        }
    } else {
        host.up = (host.up - 0.05).max(0.0);
        if z.view.power && host.stage < STAGES && host.pressed.iter().all(|until| *until > now) {
            host.begin(world, tick, z, quest, now);
        }
    }
    dress(world, &mut host, quest, now);
    z.host.secrets.sundial = host;
}

/// What there is to see of it now.
fn dress(world: &mut FrameWorld, host: &mut SundialHost, quest: &Sundial, now: i32) {
    let stage = host.since.map(|_| host.stage);
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    let at = |piece: &Piece| (piece.origin, piece.angles);
    let state = host.now.clone();

    let mut dial = quest.dial.angles;
    dial[1] += host.turned;
    host.show(
        world,
        0,
        &quest.dial,
        Some((along(&quest.dial, -1.0 - RISES * (1.0 - host.up)), dial)),
    );
    for (i, button) in quest.buttons.iter().enumerate() {
        let down = host.pressed[i] > now || stage.is_some();
        host.show(
            world,
            1 + i as u16,
            button,
            Some((along(button, if down { -2.0 } else { 0.0 }), button.angles)),
        );
    }

    let switch = (stage == Some(0)).then(|| {
        (
            along(&quest.switch, if state.begun { -2.0 } else { 0.0 }),
            quest.switch.angles,
        )
    });
    host.show(world, 5, &quest.switch, switch);
    for k in 0..2 {
        for place_of in 0..12 {
            let blank = &quest.blanks[k][place_of];
            let glyph = state.order[k].get(place_of).copied();
            let out = stage == Some(0) && state.begun;
            let done = glyph.is_some_and(|g| state.matched[g]);
            let picked = out && !done && state.picked[k] == Some(place_of);
            host.show(
                world,
                100 + (k * 12 + place_of) as u16,
                blank,
                (out && !done && !picked).then(|| at(blank)),
            );
            if let Some(glyph) = glyph {
                let tile = &quest.tiles[k][glyph];
                host.show(
                    world,
                    130 + (k * 12 + glyph) as u16,
                    tile,
                    picked.then(|| at(blank)),
                );
            } else {
                let tile = &quest.tiles[k][place_of];
                host.show(world, 130 + (k * 12 + place_of) as u16, tile, None);
            }
        }
    }

    let out = if stage == Some(1) && state.on_plate {
        36.0
    } else {
        0.0
    };
    let slid = state.out + (out - state.out).clamp(-7.2, 7.2);
    host.now.out = slid;
    host.show(
        world,
        6,
        &quest.lever,
        (slid > 0.0).then(|| (along(&quest.lever, slid - 36.0), quest.lever.angles)),
    );

    let mut whole = None;
    let mut small = None;
    if stage == Some(2) {
        let lies = quest.falls[quest.falls.len() - 1];
        match state.crystal {
            Crystal::Stuck => whole = Some(quest.falls[0]),
            Crystal::Falls(since) => {
                let t = ((now - since) as f32 / FALLS_MS as f32).clamp(0.0, 1.0);
                whole = Some(std::array::from_fn(|i| {
                    quest.falls[0][i] + (lies[i] - quest.falls[0][i]) * t * t
                }));
            }
            Crystal::Lies => whole = Some(lies),
            Crystal::Small => small = Some(lies),
            Crystal::Rolls(far) => small = rolled(quest, far).map(|r| r.0),
            Crystal::Waits => small = quest.rolls.last().map(|r| r.0),
            Crystal::Flies(since) => {
                let t = (now - since) as f32 / FLIES_MS as f32;
                let home = above(quest.holder.origin, OVER_HOLDER);
                if t < 0.5 {
                    small = quest.rolls.last().map(|r| above(r.0, 4_000.0 * t * 2.0));
                } else {
                    whole = Some(above(home, 4_000.0 * (1.0 - t.min(1.0)) * 2.0));
                }
            }
        }
    }
    let turn = [0.0, (now as f32 * 0.12) % 360.0, 0.0];
    host.show(
        world,
        7,
        &quest.fallen,
        whole.map(|o| (o, quest.fallen.angles)),
    );
    let rolls = matches!(state.crystal, Crystal::Rolls(_));
    host.show(
        world,
        8,
        &quest.small,
        small.map(|o| {
            (
                o,
                if rolls {
                    [turn[1] * 3.0, 0.0, 0.0]
                } else {
                    [0.0; 3]
                },
            )
        }),
    );

    let mut valve = quest.valve.angles;
    valve[2] += f32::from(state.valve) * 90.0;
    host.show(world, 9, &quest.valve, Some((quest.valve.origin, valve)));
    let mut pull = quest.pull.angles;
    pull[2] += if stage == Some(3) && state.done_ms.is_some() {
        75.0
    } else {
        0.0
    };
    host.show(world, 10, &quest.pull, Some((quest.pull.origin, pull)));

    host.show(
        world,
        11,
        &quest.spikes,
        (stage == Some(5) && !state.begun).then(|| at(&quest.spikes)),
    );
    for i in 0..quest.rough.len() {
        let carved = host.stage > 5 || state.carved.get(i) == Some(&true);
        let rough = stage == Some(5) && !carved;
        host.show(
            world,
            160 + i as u16,
            &quest.rough[i],
            rough.then(|| at(&quest.rough[i])),
        );
        host.show(
            world,
            180 + i as u16,
            &quest.cut[i],
            carved.then(|| at(&quest.cut[i])),
        );
    }
    for (i, knob) in quest.dials.iter().enumerate() {
        let mut angles = knob.angles;
        angles[2] += state.turns.get(i).copied().unwrap_or(0) as f32 * 90.0;
        host.show(world, 200 + i as u16, knob, Some((knob.origin, angles)));
    }
    for (i, gong) in quest.gongs.iter().enumerate() {
        let t = (now - host.swings[i]) as f32 / 1_000.0;
        let mut angles = gong.angles;
        if (0.0..3.0).contains(&t) {
            angles[0] += (t * 9.0).sin() * 7.0 * (-t).exp();
        }
        host.show(world, 210 + i as u16, gong, Some((gong.origin, angles)));
    }

    for (i, crystal) in quest.crystals.iter().enumerate() {
        let up = host.raised(i);
        let risen = &mut host.risen[i];
        if up {
            // The third fell into its holder.
            *risen = if i == 2 {
                1.0
            } else {
                (*risen + step / 2.0).min(1.0)
            };
        }
        let risen = *risen;
        let shown = up.then(|| (above(crystal.origin, UNDER * (risen - 1.0)), crystal.angles));
        host.show(world, 220 + i as u16, crystal, shown);
    }
    let waits = stage == Some(2);
    host.show(world, 12, &quest.holder, waits.then(|| at(&quest.holder)));

    host.show(
        world,
        13,
        &quest.meteor,
        (!state.shrunk && host.stage < STAGES).then(|| at(&quest.meteor)),
    );
    let stick = (host.stage >= 1 && host.stage < STAGES && !state.dropped)
        .then(|| at(&quest.dynamite))
        .or_else(|| {
            state
                .falls
                .map(|since| (falling(quest, since, now), quest.dynamite.angles))
        });
    host.show(world, 14, &quest.dynamite, stick);
    let broken = host.stage == STAGES || (state.given && state.done_ms.is_some());
    host.show(world, 15, &quest.wall, (!broken).then(|| at(&quest.wall)));
    host.show(world, 16, &quest.broken, broken.then(|| at(&quest.broken)));
    host.show(
        world,
        17,
        &quest.prize,
        host.prize.then(|| (quest.prize.origin, turn)),
    );

    let mut props: Vec<Prop> = Vec::new();
    if stage == Some(3) && state.valve == 4 && state.done_ms.is_none() {
        for (i, leak) in quest.leaks.iter().enumerate() {
            let look = if state.burned[i] { GAS_FLAME } else { GAS };
            props.push((i as u16, look, leak.mouth, leak.angles));
        }
    }
    if stage == Some(4) {
        for (i, spot) in quest
            .spots
            .iter()
            .enumerate()
            .filter(|(i, _)| state.wet[*i])
        {
            props.push((10 + i as u16, SPRAY, spot.0, [0.0, spot.1]));
        }
    }
    if let Some((_, leg, strong, since)) = host.ray.filter(|r| r.1 > 0) {
        let t = ((now - since) as f32 / 500.0).clamp(0.0, 1.0);
        let spot = std::array::from_fn(|i| host.from[i] + (host.to[i] - host.from[i]) * t);
        props.push((
            20 + (leg % 2) as u16,
            if strong { RAY_STRONG } else { RAY_WEAK },
            spot,
            [0.0; 2],
        ));
    }
    if host.prize {
        props.push((30, PRIZE_GLOW, quest.prize.origin, [0.0; 2]));
    }
    let mut out = std::mem::take(&mut host.props);
    out.set(world, now, &props);
    host.props = out;
}

/// Testing: whatever is to be done next is done.
pub(super) fn hurry(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Sundial,
    now: i32,
) {
    let mut host = std::mem::take(&mut z.host.secrets.sundial);
    let begun = host.since.is_some();
    diag::info!(
        Sim,
        "zombies: hurries stage {} on, begun {begun}",
        host.stage + 1
    );
    if !begun && host.stage < STAGES {
        host.begin(world, tick, z, quest, now);
        host.now.begun = host.stage != 5;
        host.now.valve = 4;
        host.now.burned.fill(true);
        host.now.wet.fill(true);
    } else if let Some(at) = host.now.done_ms.as_mut().filter(|_| begun) {
        *at = now - ENDS_MS;
    } else if begun && host.stage == 7 && !host.now.shrunk {
        host.now.shrunk = true;
        host.now.dropped = true;
        host.holder = world.players_on_foot().first().map(|p| p.0);
    } else if begun && host.stage == 7 && !host.now.given {
        host.now.given = true;
    } else if begun {
        host.now.matched.fill(true);
        host.now.carved.fill(true);
        host.now.crystal = Crystal::Flies(now);
        host.now.done_ms = Some(now);
    }
    z.host.secrets.sundial = host;
}

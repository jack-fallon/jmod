//! Little Lost Girl: what Samantha asks for on Origins once the four staffs
//! are built and every generator runs, from the staffs in the giants' heads
//! to the way out above the Crazy Place.

use super::plan::{Ascent, Gives};
use super::*;

const HOLDER: u8 = 122;
const BUTTON: u8 = 123;
const PLANE: u8 = 124;
const TABLET: u8 = 120;
const LIGHT: u8 = 118;

/// The giants listen that long for a beacon; longer to one who has to get
/// out of the head alone.
const LISTENS_MS: i32 = 25_000;
const LISTENS_ALONE_MS: i32 = 45_000;
const BREAKS_MS: i32 = 3_000;
const BEASTS: usize = 8;
const AT_ONCE: usize = 4;
const NEAR: f32 = 700.0;
const FLIES: f32 = 900.0;
/// How strong the pilot is for a round, and how many blows wake the fists.
const PILOT: i32 = 10;
const FISTS: u32 = 20;
const SOULS: u32 = 100;
const WHITE_MS: i32 = 3_000;
const NORTH: [f32; 3] = [0.0, 1.0, 0.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    /// The staffs are to be built, and the generators to run.
    #[default]
    Waits,
    Staffs,
    Holders,
    Seal,
    Hole,
    Beasts,
    Pilot,
    Fists,
    Souls,
    Portal,
    Open,
    Leaves,
    Over,
}

/// Said, and played, when each begins.
const SAYS: [(Step, &str, &str); 8] = [
    (Step::Staffs, "vox_sam_all_staff_upgrade_key_0", ""),
    (
        Step::Holders,
        "vox_sam_all_staff_ascend_darkness_0",
        "mus_event_ee_step2",
    ),
    (
        Step::Seal,
        "vox_sam_all_staff_rain_fire_0",
        "mus_event_ee_step3",
    ),
    (
        Step::Hole,
        "vox_sam_all_staff_unleash_hoard_0",
        "mus_event_ee_step4",
    ),
    (
        Step::Pilot,
        "vox_sam_all_staff_skewer_beast_0",
        "mus_event_ee_step5",
    ),
    (
        Step::Fists,
        "vox_sam_all_staff_fist_iron_0",
        "mus_event_ee_step6",
    ),
    (
        Step::Souls,
        "vox_sam_all_staff_raise_hell_0",
        "mus_event_ee_step7",
    ),
    (Step::Portal, "vox_sam_all_staff_freedom_0", ""),
];

#[derive(Clone, Debug, Default)]
pub(super) struct AscentHost {
    step: Step,
    since_ms: i32,
    stands: Vec<u32>,
    /// The giants listen until then.
    listens_ms: i32,
    hits: usize,
    breaks_ms: Option<i32>,
    sent: usize,
    fallen: usize,
    next_ms: i32,
    plane: Option<u32>,
    along: f32,
    /// The pilot: who, where to, and what strength is left.
    pilot: Option<(u32, usize, i32)>,
    /// What the drone is lying as, and where.
    lies: Option<(u32, [f32; 3])>,
    punched: Vec<u32>,
    tablet: Option<(u32, [f32; 3])>,
    souls: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AscentUse {
    Holder(usize),
    Button,
    Drone,
    Tablet,
    Leave,
}

impl AscentUse {
    pub(super) const fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Holder(_) => 65,
            Self::Button => 79,
            Self::Drone => 80,
            Self::Tablet => 76,
            Self::Leave => 81,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

pub(super) fn place_all(z: &mut Zombies) {
    z.host.ascent = AscentHost::default();
}

pub(super) fn offers(
    world: &FrameWorld,
    z: &Zombies,
    id: ClientId,
) -> Vec<([f32; 3], f32, AscentUse)> {
    let (Some(quest), host) = (&z.map.second.ascent, &z.host.ascent) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match host.step {
        Step::Holders => {
            let own = staffs::carried(world, id)
                .and_then(|name| staffs::STAFFS.iter().position(|s| *s == name));
            if let Some(i) = own.filter(|i| staffs::is_finished(z, *i)) {
                out.push((quest.holders[i].0, 90.0, AscentUse::Holder(i)));
            }
        }
        Step::Seal if z.host.now_ms >= host.listens_ms && robots::are_all_out(z) => {
            let all = quest.buttons.iter();
            out.extend(all.map(|b| (b.0, USE_REACH, AscentUse::Button)));
        }
        Step::Open => out.push((quest.last, 120.0, AscentUse::Leave)),
        _ => {}
    }
    if let Some((_, at)) = host.lies {
        out.push((at, USE_REACH, AscentUse::Drone));
    }
    if let Some((_, at)) = host.tablet
        && boxes::fist_of(z, id) != Some(boxes::Fist::Better)
    {
        out.push((at, USE_REACH, AscentUse::Tablet));
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: AscentUse,
    now: i32,
) {
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    match what {
        AscentUse::Holder(i) => {
            staffs::held(world, tick, z, id, i);
            play(world, tick, "zmb_squest_robot_place_staff", 2046, at);
            diag::info!(Sim, "zombies: staff {i} is in its holder");
        }
        AscentUse::Button => {
            let alone = z.view.players.len() == 1;
            z.host.ascent.listens_ms = now + if alone { LISTENS_ALONE_MS } else { LISTENS_MS };
            play(world, tick, "zmb_squest_robot_button", 2046, at);
            play(world, tick, "zmb_squest_robot_button_activate", 2046, at);
            announce(world, tick, "vox_maxi_robot_activated_0");
            diag::info!(Sim, "zombies: the giants listen");
        }
        AscentUse::Drone => {
            let Some((body, _)) = z.host.ascent.lies.take() else {
                return;
            };
            crate::creatures::take_away(world, body);
            drone::found(z, id);
            play(world, tick, "vox_maxi_drone_upgraded_0", 2046, at);
            goes_on(world, tick, z, Step::Fists, now);
        }
        AscentUse::Tablet => {
            boxes::teaches(z, id, boxes::Fist::Better);
            play(world, tick, "zmb_squest_punchtime_tablet_pickup", 2046, at);
            say(world, tick, id, "perk_one_inch", 100);
        }
        AscentUse::Leave => {
            announce(world, tick, "zmb_squest_whiteout");
            goes_on(world, tick, z, Step::Leaves, now);
        }
    }
}

fn goes_on(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, step: Step, now: i32) {
    z.host.ascent.step = step;
    z.host.ascent.since_ms = now;
    diag::info!(Sim, "zombies: Little Lost Girl: {step:?}");
    if let Some((_, line, music)) = SAYS.iter().find(|s| s.0 == step) {
        announce(world, tick, line);
        if !music.is_empty() {
            announce(world, tick, music);
        }
    }
}

/// A Panzersoldat fell there: the fourth and the eighth leave something.
pub(super) fn beast_fell(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3]) {
    if z.host.ascent.step != Step::Beasts {
        return;
    }
    z.host.ascent.fallen += 1;
    diag::info!(
        Sim,
        "zombies: {} of {BEASTS} beasts fell",
        z.host.ascent.fallen
    );
    match z.host.ascent.fallen {
        4 => drop_power_up(world, tick, PowerUp::MaxAmmo, at),
        BEASTS => drop_power_up(world, tick, PowerUp::Nuke, at),
        _ => {}
    }
}

/// Somebody fell: to the way out, if it asks for souls.
pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) {
    let here = z
        .map
        .zone_at(at)
        .is_some_and(|i| z.map.zones[i].name.starts_with("zone_chamber"));
    if z.host.ascent.step == Step::Souls && here && z.host.staffs.rests == [true; 4] {
        z.host.ascent.souls += 1;
    }
}

/// How many no round waits for: the pilot.
pub(super) fn apart(z: &Zombies) -> usize {
    usize::from(z.host.ascent.pilot.is_some())
}

/// The plane only blood shows, flown as the other is, until it is shot down.
fn plane(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(flight) = map.second.portals.as_ref().map(|p| &p.flight) else {
        return;
    };
    if flight.len() < 4 || z.host.ascent.pilot.is_some() || z.host.ascent.lies.is_some() {
        return;
    }
    let whole = relics::round_trip(flight);
    z.host.ascent.along =
        (z.host.ascent.along + FLIES * crate::MATCH_TICK_MS as f32 / 1_000.0).rem_euclid(whole);
    let along = z.host.ascent.along;
    let (at, on) = (
        relics::flown(flight, along),
        relics::flown(flight, (along + 60.0) % whole),
    );
    // Only blood shows it.
    if !boxes::blood_is_on(z) {
        if let Some(body) = z.host.ascent.plane.take() {
            crate::creatures::take_away(world, body);
        }
        return;
    }
    let body = match z.host.ascent.plane {
        Some(body) => body,
        None => staffs::stands(world, PLANE, at, 0.0, now),
    };
    z.host.ascent.plane = Some(body);
    crate::creatures::moves_to(world, body, at);
    crate::creatures::faces(world, body, on);
    if now % 5_000 < crate::MATCH_TICK_MS as i32 {
        play(world, tick, "zmb_zombieblood_3rd_plane_loop_add", 2046, at);
    }
    let bounds = (at.map(|a| a - 190.0), at.map(|a| a + 190.0));
    let mut shots = heard.iter();
    if !shots.any(|(_, what)| secrets::strikes_high(world, what, bounds)) {
        return;
    }
    crate::creatures::take_away(world, body);
    z.host.ascent.plane = None;
    effect(world, tick, "maps/zombie_tomb/fx_tomb_explo_airplane", at);
    play(world, tick, "zmb_zombieblood_3rd_plane_explode", 2046, at);
    bails_out(world, z, at, now);
}

/// The pilot is on the ground at once, and runs.
fn bails_out(world: &mut FrameWorld, z: &mut Zombies, from: [f32; 3], now: i32) {
    let map = Arc::clone(&z.map);
    let Some(rounds) = map.second.ascent.as_ref().map(|a| &a.rounds) else {
        return;
    };
    let near = |a: &[f32; 3]| dist2(*a, from);
    let first = (0..rounds.len()).min_by(|a, b| near(&rounds[*a]).total_cmp(&near(&rounds[*b])));
    let Some(first) = first else {
        return;
    };
    let at = rounds[first];
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Zombie,
            owner: NO_OWNER,
            origin: standing_room(world, at).unwrap_or(at),
            ..Creature::default()
        },
        health: i32::MAX / 2,
        damage: 0,
        gait: CreatureAnim::Sprint,
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    set_gait_in(&mut body, true);
    let strength = plan::zombie_health(u32::from(z.view.round)) * PILOT;
    if let Some(id) = crate::creatures::spawn(world, body) {
        z.host.ascent.pilot = Some((id, (first + 1) % rounds.len(), strength));
        diag::info!(Sim, "zombies: the pilot runs");
    }
}

fn pilot(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Ascent, now: i32) {
    let Some((id, mut to, mut left)) = z.host.ascent.pilot else {
        return;
    };
    let body = world.creatures.list.iter_mut().find(|c| c.view.id == id);
    let Some(body) = body.filter(|c| c.alive()) else {
        // Something took him that takes anyone: he comes round again.
        z.host.ascent.pilot = None;
        return;
    };
    let (at, lost) = (body.view.origin, i32::MAX / 2 - body.health);
    body.health = i32::MAX / 2;
    if lost > 0 && boxes::blood_is_on(z) {
        left -= lost;
    }
    if flat(at, quest.rounds[to]) < 90.0 {
        to = (to + 1) % quest.rounds.len();
    }
    crate::creatures::head_for(world, id, Some(quest.rounds[to]));
    if now % 1_000 < crate::MATCH_TICK_MS as i32 {
        let blood = "maps/zombie_tomb/fx_tomb_pwr_up_zmb_blood";
        effect(world, tick, blood, middle_of(at));
    }
    z.host.ascent.pilot = Some((id, to, left));
    if left <= 0 {
        z.host.ascent.pilot = None;
        crate::creatures::kill_where(world, tick, now, |c| c.id == id);
        let at = [at[0], at[1], at[2] + 30.0];
        let drone = staffs::stands(world, 110, at, 0.0, now);
        z.host.ascent.lies = Some((drone, at));
        play(world, tick, "vox_maxi_drone_standby_0", 2046, at);
        diag::info!(Sim, "zombies: the pilot drops the drone at {at:.0?}");
    }
}

fn beasts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Ascent, now: i32) {
    let about = panzer::about(world, z);
    let host = &z.host.ascent;
    if host.sent < BEASTS && about < AT_ONCE && now >= host.next_ms {
        let at = quest.landings[host.sent % quest.landings.len().max(1)];
        z.host.ascent.sent += 1;
        z.host.ascent.next_ms = now + 3_000;
        panzer::send(z, Some(at), now);
        effect(
            world,
            tick,
            "maps/zombie_tomb/fx_tomb_robot_dust",
            quest.seal,
        );
    } else if host.sent >= BEASTS && about == 0 && now >= host.next_ms {
        goes_on(world, tick, z, Step::Pilot, now);
    }
}

fn fists(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let in_crypt = |z: &Zombies, at: [f32; 3]| {
        let zone = z.map.zone_at(at);
        zone.is_some_and(|i| z.map.zones[i].name == "ug_bottom_zone")
    };
    if z.host.ascent.tablet.is_none() {
        let glows = now % 1_000 < crate::MATCH_TICK_MS as i32;
        for (body, at) in crate::creatures::standing(world) {
            if z.host.ascent.punched.contains(&body) || !in_crypt(z, at) {
                continue;
            }
            if glows {
                effect(
                    world,
                    tick,
                    "maps/zombie_tomb/fx_tomb_ee_fists",
                    middle_of(at),
                );
            }
        }
        for (body, at) in boxes::punches_of(z) {
            if z.host.ascent.punched.contains(&body) || !in_crypt(z, at) {
                continue;
            }
            z.host.ascent.punched.push(body);
            play(world, tick, "zmb_squest_punchtime_punched", 2046, at);
            let n = z.host.ascent.punched.len() as u32;
            diag::info!(Sim, "zombies: {n} of {FISTS} fists");
            if n == FISTS {
                drops_tablet(world, z, at, now);
                break;
            }
        }
    } else {
        let all = z.view.players.iter().filter(|p| !p.down);
        let taught = |p: &ZombiePlayer| boxes::fist_of(z, p.id) == Some(boxes::Fist::Better);
        if all.clone().count() > 0 && all.clone().all(taught) {
            if let Some((body, _)) = z.host.ascent.tablet.take() {
                crate::creatures::take_away(world, body);
            }
            goes_on(world, tick, z, Step::Souls, now);
        }
    }
}

fn drops_tablet(world: &mut FrameWorld, z: &mut Zombies, at: [f32; 3], now: i32) {
    let at = [at[0], at[1], at[2] + 40.0];
    z.host.ascent.tablet = Some((staffs::stands(world, TABLET, at, 0.0, now), at));
}

fn gives_way(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Ascent, now: i32) {
    if let Some(floor) = &quest.floor {
        place(world, floor, sunk(floor), floor.angles);
        solid(world, floor, false);
    }
    let boom = "maps/zombie_tomb/fx_tomb_beacon_exp";
    effect(world, tick, boom, quest.seal);
    play(
        world,
        tick,
        "zmb_squest_robot_floor_collapse",
        2046,
        quest.seal,
    );
    z.host.beacons.seal = None;
    goes_on(world, tick, z, Step::Hole, now);
}

fn seal(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Ascent, now: i32) {
    if let Some(at) = z.host.ascent.breaks_ms {
        if now >= at {
            gives_way(world, tick, z, quest, now);
        }
        return;
    }
    let was = z.host.beacons.seal.is_some();
    let listens = now < z.host.ascent.listens_ms;
    // Once they have answered they finish.
    if listens {
        z.host.beacons.seal = Some(quest.seal);
        if now % 1_000 < crate::MATCH_TICK_MS as i32 {
            play(
                world,
                tick,
                "zmb_squest_robot_button_timer",
                2046,
                quest.seal,
            );
        }
    } else if was && !beacons::is_answered(z) {
        z.host.beacons.seal = None;
        z.host.ascent.hits = 0;
        announce(world, tick, "vox_maxi_robot_deactivated_0");
    }
    let near = |s: &&[f32; 3]| flat(**s, quest.seal) < 260.0;
    if was {
        z.host.ascent.hits += z.host.beacons.struck.iter().filter(near).count();
    }
    if z.host.ascent.hits >= 15 {
        z.host.ascent.breaks_ms = Some(now + BREAKS_MS);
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
    let Some(quest) = &map.second.ascent else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    let owns = |p: &[f32; 3]| [p[0], p[1], p[2]];
    match z.host.ascent.step {
        Step::Waits => {
            let built = |name: &&'static str| benches::stands(z, Gives::Staff(name));
            if staffs::STAFFS.iter().all(built) && generators::all_ours(z) {
                goes_on(world, tick, z, Step::Staffs, now);
            }
        }
        Step::Staffs => {
            if (0..4).all(|i| staffs::is_finished(z, i)) {
                for (at, yaw) in &quest.holders {
                    let body = staffs::stands(world, HOLDER, *at, *yaw, now);
                    z.host.ascent.stands.push(body);
                }
                goes_on(world, tick, z, Step::Holders, now);
            }
        }
        Step::Holders => {
            if z.host.staffs.held == [true; 4] {
                announce(world, tick, "zmb_squest_robot_alarm_high");
                z.host.staffs.held = [false; 4];
                for body in std::mem::take(&mut z.host.ascent.stands) {
                    crate::creatures::take_away(world, body);
                }
                for (at, yaw) in &quest.buttons {
                    let body = staffs::stands(world, BUTTON, *at, *yaw, now);
                    z.host.ascent.stands.push(body);
                }
                goes_on(world, tick, z, Step::Seal, now);
            }
        }
        Step::Seal => seal(world, tick, z, quest, now),
        Step::Hole => {
            if drone::is_near(z, quest.hole[0], NEAR) {
                drone::sent(z, quest.hole.iter().map(owns).collect());
            } else if drone::is_lost(z) {
                announce(world, tick, "mus_mechz_fight_loop");
                goes_on(world, tick, z, Step::Beasts, now);
            }
        }
        Step::Beasts => beasts(world, tick, z, quest, now),
        Step::Pilot => {
            plane(world, tick, z, heard, now);
            pilot(world, tick, z, quest, now);
        }
        Step::Fists => fists(world, tick, z, now),
        Step::Souls => {
            let cheer = match z.host.ascent.souls {
                1 => "vox_sam_generic_encourage_3",
                33 => "vox_sam_generic_encourage_4",
                66 => "vox_sam_generic_encourage_5",
                _ => "",
            };
            if !cheer.is_empty() && z.host.ascent.sent != z.host.ascent.souls as usize {
                z.host.ascent.sent = z.host.ascent.souls as usize;
                announce(world, tick, cheer);
                diag::info!(Sim, "zombies: {} of {SOULS} souls", z.host.ascent.souls);
            }
            if now % 1_000 < crate::MATCH_TICK_MS as i32 {
                let glow = "maps/zombie_tomb/fx_tomb_challenge_fire";
                effect(world, tick, glow, quest.portal);
            }
            if z.host.ascent.souls >= SOULS {
                play(
                    world,
                    tick,
                    "zmb_squest_sam_portal_open",
                    2046,
                    quest.portal,
                );
                goes_on(world, tick, z, Step::Portal, now);
            }
        }
        Step::Portal => {
            vortex(world, tick, quest, now);
            if drone::is_near(z, quest.drone_to, NEAR) {
                let [x, y, up] = quest.drone_to;
                play(
                    world,
                    tick,
                    "vox_maxi_drone_upgraded_1",
                    2046,
                    quest.drone_to,
                );
                let over = [x, y, up + 560.0];
                drone::sent(z, vec![quest.drone_to, over]);
            } else if drone::is_lost(z) {
                let low = [quest.last[0], quest.last[1], quest.last[2] + 20.0];
                let body = staffs::stands(world, LIGHT, low, 0.0, now);
                z.host.ascent.stands.push(body);
                let sound = "zmb_squest_crystal_sky_pillar_start";
                play(world, tick, sound, 2046, quest.last);
                goes_on(world, tick, z, Step::Open, now);
            }
        }
        Step::Open => {
            vortex(world, tick, quest, now);
            if now % 1_000 < crate::MATCH_TICK_MS as i32 {
                let beam = "maps/zombie_tomb/fx_tomb_ee_beam";
                let [x, y, up] = quest.last;
                effect_facing(world, tick, beam, [x, y, up - 300.0], NORTH);
            }
        }
        Step::Leaves if now - z.host.ascent.since_ms > WHITE_MS => {
            z.view.ending = 3;
            z.view.phase = ZombiesPhase::Over;
            z.host.phase_until_ms = now + GAME_OVER_MS;
            goes_on(world, tick, z, Step::Over, now);
        }
        Step::Leaves | Step::Over => {}
    }
}

fn vortex(world: &mut FrameWorld, tick: Tick, quest: &Ascent, now: i32) {
    if now % 3_000 < crate::MATCH_TICK_MS as i32 {
        let name = "maps/zombie_tomb/fx_tomb_ee_vortex";
        effect_facing(world, tick, name, quest.portal, NORTH);
    }
}

/// Testing: what the step under way asks for is done.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.ascent else {
        return;
    };
    match z.host.ascent.step {
        Step::Waits => {
            benches::try_out(world, tick, z);
            generators::take_all(z);
        }
        Step::Staffs => (0..4).for_each(|i| staffs::finishes(z, i)),
        Step::Holders => z.host.staffs.held = [true; 4],
        Step::Seal => gives_way(world, tick, z, quest, now),
        Step::Hole | Step::Portal => drone::gone(world, z),
        Step::Beasts => {
            z.host.ascent.sent = BEASTS;
            panzer::all_fall(world, tick, z, now);
        }
        Step::Pilot if z.host.ascent.lies.is_some() => {
            use_it(world, tick, z, id, AscentUse::Drone, now);
        }
        Step::Pilot if z.host.ascent.pilot.is_some() => {
            z.host.ascent.pilot = z.host.ascent.pilot.map(|p| (p.0, p.1, 0));
        }
        Step::Pilot => bails_out(world, z, quest.seal, now),
        Step::Fists if z.host.ascent.tablet.is_some() => {
            use_it(world, tick, z, id, AscentUse::Tablet, now);
        }
        Step::Fists => {
            let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            drops_tablet(world, z, at, now);
        }
        Step::Souls => z.host.ascent.souls = SOULS,
        Step::Open => use_it(world, tick, z, id, AscentUse::Leave, now),
        Step::Leaves | Step::Over => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_is_told_once_and_in_order() {
        assert!(SAYS.windows(2).all(|two| two[0].0 < two[1].0));
    }
}

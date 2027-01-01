//! Tower of Babble: what Richtofen asks for under TranZit's tower while the
//! power is on, and Maxis while it has been turned off again.

use super::plan::Spire;
use super::*;

/// The storm around the top, and the two voices' sparks and lights.
const STORM: u8 = 156;
const SPARKS: u8 = 157;
const LIGHTS: u8 = 159;

const RICHTOFEN: usize = 0;
const MAXIS: usize = 1;

const JAM_REACH: f32 = 600.0;
const LIGHT_REACH: f32 = 420.0;
const DARK_MS: i32 = 90_000;
/// How many times over the dead shake.
const SHAKES: i32 = 10;
const BLOWN: usize = 25;
const BLAST_REACH: f32 = 320.0;
const DARK_LIGHTS: usize = 4;
const LIGHT: f32 = 128.0;
const FALLS_MS: i32 = 10_000;
const GIFTS_MS: [i32; 2] = [240_000, 720_000];
const TALK_MS: i32 = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Rich {
    /// The Jet Gun under the tower, until it boils over.
    #[default]
    Jet,
    Blow,
    Lights,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Max {
    #[default]
    Tower,
    /// The Avogadro there, and a jammer to throw at him.
    Storm,
    Lights,
    Done,
}

/// What falls from the tower now and then for who has helped.
#[derive(Clone, Copy, Debug)]
struct Gift {
    side: usize,
    at_ms: i32,
    body: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SpireHost {
    rich: Rich,
    max: Max,
    /// The power has been on, so that it can be off again.
    was_on: bool,
    is_on: bool,
    bursts: Vec<[f32; 3]>,
    blasts: Vec<([f32; 3], i32)>,
    fallen: Vec<([f32; 3], i32)>,
    blown: usize,
    dark: Vec<(usize, i32)>,
    fed: Vec<usize>,
    gifts: Vec<Gift>,
    lines: std::collections::VecDeque<&'static str>,
    talks_ms: i32,
}

fn every(now: i32, ms: i32) -> bool {
    now % ms < crate::MATCH_TICK_MS as i32
}

fn says(z: &mut Zombies, lines: &[&'static str]) {
    z.host.spire.lines.extend(lines);
}

pub(super) fn place_all(z: &mut Zombies) {
    z.host.spire = SpireHost::default();
}

pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) {
    let now = z.host.now_ms;
    if z.map.second.spire.is_some() {
        z.host.spire.fallen.push((at, now));
    }
}

/// A jammer went off there.
pub(super) fn burst(z: &mut Zombies, at: [f32; 3]) {
    z.host.spire.bursts.push(at);
}

/// Whether the power can be turned off here once it is on.
pub(super) fn turns_off(z: &Zombies) -> bool {
    z.map.second.spire.is_some()
}

/// How many of a thing that each player has but one of.
fn many(z: &Zombies) -> usize {
    z.view.players.len().clamp(1, 2)
}

fn rich_goes(z: &mut Zombies, to: Rich) {
    diag::info!(Sim, "zombies: Tower of Babble, Richtofen: {to:?}");
    z.host.spire.rich = to;
    z.host.spire.dark.clear();
}

fn max_goes(z: &mut Zombies, to: Max) {
    diag::info!(Sim, "zombies: Tower of Babble, Maxis: {to:?}");
    z.host.spire.max = to;
    z.host.spire.fed.clear();
}

fn jams(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Spire, now: i32) {
    for at in std::mem::take(&mut z.host.spire.bursts) {
        play(world, tick, "wpn_emp_explode", 2046, at);
        effect(world, tick, "weapon/emp/fx_emp_explosion_equip", at);
        let all = crate::creatures::standing(world).into_iter();
        let near: Vec<u32> = all
            .filter(|(_, o)| dist2(*o, at) < JAM_REACH * JAM_REACH)
            .map(|c| c.0)
            .collect();
        for id in near {
            afterlife::stun(world, id, SHAKES, now);
        }
        if let Some(hit) = avogadro::jammed(world, tick, z, at, JAM_REACH, now) {
            let fed = gear::turbines(z);
            let fed = fed.iter().any(|t| quest.area.holds(*t));
            if z.host.spire.max == Max::Storm && !z.view.power && fed && quest.area.holds(hit) {
                says(z, &["vox_maxi_avogadro_emp_0"]);
                max_goes(z, Max::Lights);
            }
        }
        let lights = z.map.second.lights.clone();
        for (i, light) in lights.iter().enumerate() {
            if dist2(*light, at) < LIGHT_REACH * LIGHT_REACH {
                let off = "maps/zombie/fx_zmb_tranzit_light_safety_off";
                effect(world, tick, off, [light[0], light[1], light[2] + 120.0]);
                darkens(z, i, now);
            }
        }
    }
}

/// The sides it has been done for.
pub(super) fn done_for(z: &Zombies) -> Vec<u8> {
    let (rich, max) = (
        z.host.spire.rich == Rich::Done,
        z.host.spire.max == Max::Done,
    );
    let all = [(rich, cards::RICHTOFEN), (max, cards::MAXIS)];
    all.into_iter().filter(|d| d.0).map(|d| d.1).collect()
}

fn darkens(z: &mut Zombies, light: usize, now: i32) {
    if z.host.spire.rich != Rich::Lights || !z.view.power {
        if z.host.spire.rich != Rich::Done {
            says(z, &["vox_zmba_sidequest_emp_nomag_0"]);
        }
        return;
    }
    // Fewer than there are lights to see to have all the time they need.
    let lasts = match z.view.players.len() {
        0..4 => i32::MAX / 2,
        _ => DARK_MS,
    };
    let dark = &mut z.host.spire.dark;
    dark.retain(|d| d.0 != light);
    dark.push((light, now.saturating_add(lasts)));
    diag::info!(Sim, "zombies: {} lights out", dark.len());
}

fn richtofens(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Spire,
    boiled: &[[f32; 3]],
    now: i32,
) {
    match z.host.spire.rich {
        Rich::Jet => {
            if boiled.iter().any(|at| quest.area.holds(*at)) {
                boils(world, tick, z, quest);
            } else if !boiled.is_empty() {
                says(z, &["vox_zmba_sidequest_jet_low_0"]);
            }
        }
        Rich::Blow => {
            let host = &z.host.spire;
            let (blown, left) = blown_up(&quest.area, &host.fallen, &host.blasts);
            if blown.is_empty() {
                return;
            }
            z.host.spire.fallen = left;
            let before = z.host.spire.blown;
            z.host.spire.blown += blown.len();
            diag::info!(Sim, "zombies: {} blown up there", z.host.spire.blown);
            if before == 0 {
                says(z, &["vox_zmba_sidequest_blow_mag_0"]);
            }
            if z.host.spire.blown >= BLOWN {
                rich_goes(z, Rich::Lights);
            }
        }
        Rich::Lights => {
            let dark = z.host.spire.dark.len();
            z.host.spire.dark.retain(|d| now < d.1);
            if z.host.spire.dark.len() < dark {
                says(z, &["vox_zmba_sidequest_3emp_mag_0"]);
            }
            if dark >= DARK_LIGHTS {
                says(z, &["vox_zmba_sidequest_4emp_mag_0"]);
                let lights: Vec<usize> = z.host.spire.dark.iter().map(|d| d.0).collect();
                rich_goes(z, Rich::Done);
                ends(world, tick, z, quest, RICHTOFEN, &lights, now);
            }
        }
        Rich::Done => {}
    }
}

type When = ([f32; 3], i32);

/// Who of the fallen was blown up under the tower, and who was not.
fn blown_up(area: &plan::BoxVolume, fallen: &[When], blasts: &[When]) -> (Vec<When>, Vec<When>) {
    let near = |at: [f32; 3]| {
        let mut all = blasts.iter();
        all.any(|(b, _)| dist2(*b, at) < BLAST_REACH * BLAST_REACH)
    };
    fallen
        .iter()
        .partition(|(at, _)| area.holds(*at) && near(*at))
}

fn boils(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Spire) {
    if let Some(at) = quest.area.brush_middle() {
        effect(
            world,
            tick,
            "maps/zombie/fx_zmb_tranzit_transformer_on_os",
            at,
        );
    }
    let lines = [
        "vox_zmba_sidequest_jet_empty_0",
        "vox_zmba_sidequest_zom_lure_0",
    ];
    says(z, &lines);
    rich_goes(z, Rich::Blow);
}

fn maxises(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Spire, now: i32) {
    if !every(now, 500) {
        return;
    }
    let turbines = gear::turbines(z);
    match z.host.spire.max {
        Max::Tower | Max::Storm => {
            let here = turbines.iter().filter(|t| quest.area.holds(**t)).count();
            let needs = many(z);
            if z.host.spire.max == Max::Tower && here >= needs {
                says(z, &["vox_maxi_turbine_2tower_0"]);
                max_goes(z, Max::Storm);
            } else if z.host.spire.max == Max::Storm && here == 0 {
                says(z, &["vox_maxi_turbines_out_0"]);
                max_goes(z, Max::Tower);
            }
        }
        Max::Lights => {
            let by = |light: &[f32; 3]| {
                let mut all = turbines.iter();
                all.any(|t| flat(*t, *light) < LIGHT && (t[2] - light[2]).abs() < 200.0)
            };
            let lights = z.map.second.lights.iter();
            let fed: Vec<usize> = lights
                .enumerate()
                .filter(|l| by(l.1))
                .map(|l| l.0)
                .collect();
            // One alone goes from one to the other.
            if z.view.players.len() > 1 {
                z.host.spire.fed.retain(|f| fed.contains(f));
            }
            for light in fed {
                if z.host.spire.fed.contains(&light) {
                    continue;
                }
                z.host.spire.fed.push(light);
                let done = z.host.spire.fed.len();
                diag::info!(Sim, "zombies: {done} lights fed");
                if done >= 2 {
                    says(
                        z,
                        &["vox_maxi_turbine_2light_on_0", "vox_maxi_turbine_final_0"],
                    );
                    let lights = z.host.spire.fed.clone();
                    max_goes(z, Max::Done);
                    ends(world, tick, z, quest, MAXIS, &lights, now);
                    return;
                }
                says(z, &["vox_maxi_turbine_1light_0"]);
            }
        }
        Max::Done => {}
    }
}

fn ends(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Spire,
    side: usize,
    lights: &[usize],
    now: i32,
) {
    if z.host.spire.gifts.is_empty() {
        staffs::stands(world, STORM, quest.top, 0.0, now);
    }
    for light in lights {
        let [x, y, up] = z.map.second.lights[*light];
        staffs::stands(world, LIGHTS + side as u8, [x, y, up + 120.0], 0.0, now);
    }
    play(world, tick, "zmb_avogadro_spawn_3d", 2046, quest.top);
    z.host.spire.gifts.push(Gift {
        side,
        at_ms: now + 2_000,
        body: None,
    });
}

/// Sparks come down from the tower, and where they land is a power-up.
fn gives(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Spire, now: i32) {
    let Some(middle) = quest.area.brush_middle() else {
        return;
    };
    let (from, to) = (
        [quest.top[0], quest.top[1], middle[2] + 100.0],
        [quest.top[0], quest.top[1], middle[2] - 600.0],
    );
    for i in 0..z.host.spire.gifts.len() {
        let gift = z.host.spire.gifts[i];
        if now < gift.at_ms {
            continue;
        }
        let Some(body) = gift.body else {
            let look = SPARKS + gift.side as u8;
            let body = staffs::stands(world, look, quest.top, 0.0, now);
            z.host.spire.gifts[i].body = Some(body);
            continue;
        };
        let hit = world.trace_world(from, to, [0.0; 3], [0.0; 3], crate::creatures::SOLID);
        let ground = from[2] + (to[2] - from[2]) * hit.fraction;
        let t = ((now - gift.at_ms) as f32 / FALLS_MS as f32).min(1.0);
        let up = quest.top[2] + (ground + 30.0 - quest.top[2]) * t;
        crate::creatures::moves_to(world, body, [from[0], from[1], up]);
        if t < 1.0 {
            continue;
        }
        crate::creatures::take_away(world, body);
        const KINDS: [PowerUp; 4] = [
            PowerUp::InstaKill,
            PowerUp::Nuke,
            PowerUp::DoublePoints,
            PowerUp::Carpenter,
        ];
        let kind = KINDS[world.combat_rng_mut().next_index(KINDS.len())];
        drop_power_up(world, tick, kind, [from[0], from[1], ground]);
        let [least, most] = GIFTS_MS;
        let rests = least + world.combat_rng_mut().next_index((most - least) as usize) as i32;
        z.host.spire.gifts[i] = Gift {
            at_ms: now + rests,
            body: None,
            ..gift
        };
        diag::info!(Sim, "zombies: the tower gives {kind:?}");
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
    let Some(quest) = &map.second.spire else {
        return;
    };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    if now >= z.host.spire.talks_ms
        && let Some(line) = z.host.spire.lines.pop_front()
    {
        announce(world, tick, line);
        z.host.spire.talks_ms = now + TALK_MS;
    }
    if z.view.power != z.host.spire.is_on {
        z.host.spire.is_on = z.view.power;
        z.host.spire.lines.clear();
        let first = !z.host.spire.was_on;
        z.host.spire.was_on = true;
        let lines: &[&'static str] = match (z.view.power, first) {
            (true, true) => &["vox_zmba_sidequest_power_on_0", "vox_maxi_power_on_0"],
            (true, false) => &["vox_zmba_sidequest_emp_off_0"],
            (false, _) => &["vox_maxi_power_off_0", "vox_zmba_sidequest_power_off_0"],
        };
        says(z, lines);
    }
    for (_, what) in heard {
        if let secrets::Heard::Blast(at) = what {
            z.host.spire.blasts.push((*at, now));
        }
    }
    z.host.spire.blasts.retain(|b| now - b.1 < 400);
    z.host.spire.fallen.retain(|f| now - f.1 < 400);
    jams(world, tick, z, quest, now);
    let boiled = std::mem::take(&mut z.host.jet.boiled);
    if z.view.power {
        richtofens(world, tick, z, quest, &boiled, now);
    } else if z.host.spire.was_on {
        maxises(world, tick, z, quest, now);
    }
    gives(world, tick, z, quest, now);
}

/// Testing: what the one who speaks now asks for is done.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.spire else {
        return;
    };
    if z.view.power {
        match z.host.spire.rich {
            Rich::Jet => boils(world, tick, z, quest),
            Rich::Blow => rich_goes(z, Rich::Lights),
            Rich::Lights => {
                let dark = z.host.spire.dark.len();
                darkens(z, dark, now);
            }
            Rich::Done => {}
        }
    } else {
        match z.host.spire.max {
            Max::Tower => max_goes(z, Max::Storm),
            Max::Storm => max_goes(z, Max::Lights),
            Max::Lights => {
                max_goes(z, Max::Done);
                ends(world, tick, z, quest, MAXIS, &[0, 1], now);
            }
            Max::Done => {}
        }
    }
}

#[test]
fn only_blasts_under_the_tower_count() {
    let bounds = Some(([-200.0, -200.0, -80.0], [200.0, 200.0, 100.0]));
    let area = plan::BoxVolume {
        bounds,
        ..plan::BoxVolume::default()
    };
    let (inside, outside) = (([50.0, 0.0, 0.0], 0), ([0.0, 500.0, 0.0], 0));
    let count = |blasts: &[When]| blown_up(&area, &[inside, outside], blasts).0;
    assert_eq!(count(&[inside]), [inside]);
    assert_eq!(count(&[outside]), []);
    assert_eq!(count(&[]), []);
}

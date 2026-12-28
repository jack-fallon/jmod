//! Call of the Dead's director: he wanders about after whoever is near and
//! does little until something hits him, then comes for them at a run until
//! the water cools him down. Enough of it sends him off, and he leaves a
//! present.

use super::*;
use crate::zombies_map::Coast;

const TOUGH: i32 = 250_000;
const FIRST_COMES_MS: i32 = 6_000;
const DAMAGE: i32 = 50;
const SLAM_DAMAGE: i32 = 90;
const SLAM_REACH: f32 = 256.0;
const SLAM_EVERY_MS: i32 = 5_000;
const SPEED_REACH: f32 = 300.0;
const SHOCK_REACH: f32 = 1_024.0;
/// From this round on the dead near him are driven on.
const DRIVES_ROUND: u16 = 6;
const DRIVEN: usize = 2;
const BLUR_MS: i32 = 2_500;
/// The V-R11 calms him this long.
const SOOTHED_MS: i32 = 10_000;
/// Gives up looking for the water after this.
const LEAVES_MS: i32 = 60_000;
/// Rounds until he is back.
const GONE_ROUNDS: u16 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mood {
    #[default]
    Calm,
    /// Shouting before he sets off: the ground shakes then.
    Raging(i32),
    Angry,
    /// Coming to himself until then.
    Cooling(i32),
    /// Beaten, until then.
    Reeling(i32),
    /// Off to the water, for no longer than that.
    Leaving(i32),
    /// Going under until then.
    Sinking(i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct DirectorHost {
    /// When he first comes, and the round he is next due.
    first_ms: Option<i32>,
    next_round: u16,
    mood: Mood,
    slam_ms: i32,
    /// The slam under way lands then.
    lands_ms: Option<i32>,
    screams_ms: Option<i32>,
    /// Calmed by the V-R11 until then, whatever else happens.
    soothed_ms: Option<i32>,
    exit: Option<usize>,
    /// The thirds of his strength already shot off him.
    thirds: u8,
    /// Who made him angry has been paid.
    paid: bool,
    struck: Vec<(ClientId, i32)>,
    /// The dead with current in them, and when each next crackles.
    pub live_wires: Vec<(u32, i32)>,
}

fn find<'a>(world: &'a mut FrameWorld<'_>) -> Option<&'a mut CreatureBody> {
    world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.kind == CreatureKind::Director)
}

/// Has him do `anim` once; how long that takes.
fn act(world: &mut FrameWorld, anim: CreatureAnim, now: i32) -> [i32; 3] {
    let Some(body) = find(world) else {
        return [0; 3];
    };
    body.view.anim = anim;
    body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
    let v = body.view;
    let clip = crate::zombie_clips::clip(v.kind, anim, v.look, v.anim_seq);
    let (ms, hits) = clip.map_or((0, [0, 0]), |c| (c.ms, c.hits));
    body.busy_until_ms = now + ms;
    body.strike_ms = None;
    body.strike_again_ms = None;
    body.lunge = 0.0;
    [ms, hits[0], hits[1]]
}

fn pace(world: &mut FrameWorld, angry: bool, gait: CreatureAnim) {
    if let Some(body) = find(world) {
        body.view.look = u8::from(angry);
        body.gait = gait;
        body.damage = DAMAGE;
        set_gait(body);
    }
}

/// Brings him up out of the water nearest whoever is about.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    here: Option<plan::Spot>,
    now: i32,
) -> bool {
    let map = Arc::clone(&z.map);
    let Some(coast) = &map.coast else {
        return false;
    };
    if find(world).is_some() {
        return false;
    }
    let players: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let apart = |at: [f32; 3]| {
        players
            .iter()
            .map(|p| flat(*p, at))
            .fold(f32::MAX, f32::min)
    };
    let open = map.reachable(
        players.first().copied().unwrap_or_default(),
        &z.view.open,
        z.view.power,
    );
    let exit = coast
        .water
        .iter()
        .filter_map(|w| w.1)
        .filter(|(at, _)| {
            map.zone_at([at[0], at[1], at[2] + 40.0])
                .is_none_or(|zone| open[zone])
        })
        .min_by(|a, b| apart(a.0).total_cmp(&apart(b.0)));
    let Some((spot, yaw)) = here.or(exit) else {
        return false;
    };
    let origin = standing_room(world, spot).unwrap_or(spot);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Director,
            owner: NO_OWNER,
            origin,
            angles: [0.0, yaw],
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: TOUGH * players.len().max(1) as i32,
        ..CreatureBody::default()
    };
    if crate::creatures::spawn(world, body).is_none() {
        return false;
    }
    pace(world, false, CreatureAnim::Walk);
    act(world, CreatureAnim::Rise, now);
    let host = &mut z.host.director;
    host.mood = Mood::Calm;
    host.thirds = 0;
    host.paid = false;
    host.exit = None;
    host.soothed_ms = None;
    host.lands_ms = None;
    host.screams_ms = None;
    host.slam_ms = now + SLAM_EVERY_MS;
    effect(
        world,
        tick,
        "maps/zombie/fx_zmb_coast_director_water_burst",
        origin,
    );
    play(world, tick, "zmb_director_exit_water", 2046, origin);
    diag::info!(Sim, "zombies: the director comes up at {origin:?}");
    true
}

/// How much of a gun's damage gets through to him.
fn bites(name: &str) -> f32 {
    let is = |gun: &str| name.starts_with(gun);
    if name.starts_with("zombie_nesting") {
        0.05
    } else if !name.contains("_upgraded") {
        1.0
    } else if is("famas") {
        9.25
    } else if is("aug") || is("commando") {
        4.75
    } else if is("galil") || is("fnfal") {
        3.5
    } else {
        1.0
    }
}

/// Something hit him, for `damage` before anything that kills at one blow.
pub(crate) fn struck(
    world: &mut FrameWorld,
    tick: Tick,
    attacker: ClientId,
    damage: i32,
    hit: plan::Hit,
) {
    let held = world.player(attacker).map_or(0, |ps| ps.weapon);
    let name = world.weapon_script_name(held).to_owned();
    let scale = if hit == plan::Hit::Head {
        1.0
    } else {
        bites(&name)
    };
    let damage = (damage.min(20_000) as f32 * scale) as i32;
    let now = crate::level_time_ms(tick);
    let Some(body) = find(world) else { return };
    let at = body.view.origin;
    body.health -= damage;
    world.record_damage_feedback(
        attacker,
        attacker,
        gamemode_iw4::TypeHit::Standard,
        damage,
        now,
    );
    if let Some(z) = world.zombies.as_mut() {
        z.host.director.struck.push((attacker, now));
    }
    if world.combat_rng_mut().next_index(6) == 0 {
        let chest = [at[0], at[1], at[2] + 50.0];
        effect(world, tick, "maps/zombie/fx_zmb_director_impact", chest);
        play(world, tick, "zmb_director_damage_zort", 2046, at);
    }
}

/// Testing: he has had enough.
pub(super) fn beat(world: &mut FrameWorld) {
    if let Some(body) = find(world) {
        body.health = 0;
    }
}

/// The V-R11 has hit him.
pub(super) fn soothe(z: &mut Zombies, now: i32) {
    if matches!(z.host.director.mood, Mood::Angry | Mood::Raging(_)) {
        z.host.director.soothed_ms = Some(now + SOOTHED_MS);
    }
}

fn chest(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[1], p[2] + 40.0]
}

fn blur(z: &mut Zombies, id: ClientId, until: i32) {
    z.host.special.blurred.retain(|b| b.0 != id);
    z.host.special.blurred.push((id, until));
}

fn grounded(world: &FrameWorld, id: ClientId) -> bool {
    world
        .player(id)
        .is_some_and(|ps| ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE)
}

/// His club comes down after a shout: current for the dead around him, a
/// shock for the rest.
fn shake(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    effect(world, tick, "maps/zombie/fx_zombie_boss_grnd_hit", at);
    play(world, tick, "zmb_director_ground_hit", 2046, at);
    let wired: Vec<u32> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.kind == CreatureKind::Zombie)
        .filter(|c| flat(c.view.origin, at) < SLAM_REACH)
        .map(|c| c.view.id)
        .collect();
    for id in wired {
        if !z.host.director.live_wires.iter().any(|w| w.0 == id) {
            z.host.director.live_wires.push((id, now));
        }
    }
    for (id, feet) in world.players_on_foot() {
        if flat(feet, at) < SHOCK_REACH
            && (feet[2] - at[2]).abs() < 72.0
            && grounded(world, id)
            && crate::creatures::clear_line(world, chest(at), chest(feet), 0.0)
        {
            blur(z, id, now + BLUR_MS);
        }
    }
}

/// Drives on a couple of the dead near him.
fn drive(world: &mut FrameWorld, z: &Zombies, at: [f32; 3]) -> usize {
    if z.view.round < DRIVES_ROUND {
        return 0;
    }
    let mut driven = 0;
    for body in &mut world.creatures.list {
        if driven < DRIVEN
            && body.alive()
            && body.view.kind == CreatureKind::Zombie
            && body.climb.is_none()
            && flat(body.view.origin, at) < SPEED_REACH
        {
            body.gait = CreatureAnim::Sprint;
            set_gait(body);
            body.speed *= 1.3;
            driven += 1;
        }
    }
    driven
}

/// The dead with current in them crackle, and shock whoever knifes them.
fn wires(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let mut wired = std::mem::take(&mut z.host.director.live_wires);
    wired.retain_mut(|(id, next)| {
        let at = world
            .creatures
            .list
            .iter()
            .find(|c| c.view.id == *id && c.alive())
            .map(|c| c.view.origin);
        let Some(at) = at else { return false };
        if now >= *next {
            *next = now + 1_500;
            effect(
                world,
                tick,
                "maps/zombie/fx_zmb_coast_electrified_torso",
                [at[0], at[1], at[2] + 45.0],
            );
        }
        true
    });
    z.host.director.live_wires = wired;
}

fn beaten(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let [ms, ..] = act(world, CreatureAnim::Stumble, now);
    z.host.director.mood = Mood::Reeling(now + ms);
    z.host.director.next_round = z.view.round + GONE_ROUNDS;
    play(world, tick, "vox_director_die", 2046, at);
    announce(world, tick, "zmb_director_die_2d");
    effect(
        world,
        tick,
        "maps/zombie/fx_zombie_boss_weapon_defeat",
        chest(at),
    );
    drop_power_up(
        world,
        tick,
        PowerUp::DeathMachine,
        [at[0] + 40.0, at[1], at[2]],
    );
    drop_power_up(world, tick, PowerUp::FreePerk, [at[0] - 40.0, at[1], at[2]]);
    diag::info!(Sim, "zombies: the director has had enough");
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    coast: &Coast,
    now: i32,
) {
    wires(world, tick, z, now);
    let struck = std::mem::take(&mut z.host.director.struck);
    let Some((view, health, whole)) =
        find(world).map(|b| (b.view, b.health, b.busy_until_ms <= now))
    else {
        let first = *z
            .host
            .director
            .first_ms
            .get_or_insert(now + FIRST_COMES_MS + BREAK_MS);
        if z.view.phase == ZombiesPhase::Fight
            && now >= first
            && z.view.round >= z.host.director.next_round
        {
            send(world, tick, z, None, now);
        }
        return;
    };
    let at = view.origin;
    let players = world.players_on_foot();
    let most = TOUGH * z.view.players.len().max(1) as i32;
    if let Some(when) = z.host.director.screams_ms.filter(|when| now >= *when) {
        z.host.director.screams_ms = None;
        let _ = when;
        let driven = drive(world, z, at);
        let line = if driven > 0 {
            "vox_director_speed_buff"
        } else {
            "vox_director_angered"
        };
        play(world, tick, line, 2046, at);
        for (id, feet) in &players {
            if flat(*feet, at) < SPEED_REACH {
                blur(z, *id, now + BLUR_MS);
            }
        }
    }
    let up = matches!(
        z.host.director.mood,
        Mood::Calm | Mood::Raging(_) | Mood::Angry | Mood::Cooling(_)
    );
    if up && health <= 0 {
        z.host.director.lands_ms = None;
        beaten(world, tick, z, at, now);
        return;
    }
    let lost = ((most - health) * 3 / most.max(1)).clamp(0, 2) as u8;
    if up && lost > z.host.director.thirds {
        z.host.director.thirds = lost;
        play(world, tick, "vox_director_pain_yell", 2046, at);
    }
    let wet = coast.is_wet(at);
    let soothed = z.host.director.soothed_ms.is_some_and(|until| now < until);
    match z.host.director.mood {
        Mood::Calm if whole => {
            let kept = z.host.director.soothed_ms.is_some_and(|until| now >= until);
            let by = struck.first().map(|s| s.0);
            if (by.is_some() || kept) && !soothed && !wet {
                z.host.director.soothed_ms = None;
                let [ms, screams, slams] = act(world, CreatureAnim::Reach, now);
                z.host.director.mood = Mood::Raging(now + ms);
                z.host.director.screams_ms = Some(now + screams);
                z.host.director.lands_ms = Some(now + slams);
                announce(world, tick, "zmb_director_angered_2d");
                if let Some(body) = find(world) {
                    body.view.look = 1;
                }
                if let Some(id) = by.filter(|_| !z.host.director.paid) {
                    z.host.director.paid = true;
                    if let Some(player) = z.player_mut(id) {
                        player.points += 10;
                    }
                }
                diag::info!(Sim, "zombies: the director is angry");
            }
        }
        Mood::Calm => {}
        Mood::Raging(until) => {
            if z.host.director.lands_ms.is_some_and(|when| now >= when) {
                z.host.director.lands_ms = None;
                shake(world, tick, z, at, now);
            }
            if now >= until {
                z.host.director.mood = Mood::Angry;
                z.host.director.slam_ms = now + SLAM_EVERY_MS;
                pace(world, true, CreatureAnim::Sprint);
            }
        }
        Mood::Angry => {
            if z.host.director.lands_ms.is_some_and(|when| now >= when) {
                z.host.director.lands_ms = None;
                effect(world, tick, "maps/zombie/fx_zombie_boss_grnd_hit", at);
                play(world, tick, "zmb_director_ground_hit", 2046, at);
                for (id, feet) in &players {
                    if flat(*feet, at) < SLAM_REACH
                        && (feet[2] - at[2]).abs() < 72.0
                        && grounded(world, *id)
                        && crate::creatures::clear_line(world, chest(at), chest(*feet), 0.0)
                    {
                        z.host.harm.push((*id, SLAM_DAMAGE, at));
                        blur(z, *id, now + BLUR_MS);
                    }
                }
            } else if whole && (wet || soothed) {
                let [ms, ..] = act(world, CreatureAnim::Calm, now);
                z.host.director.mood = Mood::Cooling(now + ms);
                play(world, tick, "zmb_director_effect_zort", 2046, at);
                diag::info!(Sim, "zombies: the director calms down");
            } else if whole
                && now >= z.host.director.slam_ms
                && players.iter().any(|(id, feet)| {
                    flat(*feet, at) < SLAM_REACH * 0.8
                        && (feet[2] - at[2]).abs() < 72.0
                        && !z.player(*id).is_some_and(|p| p.down)
                })
            {
                let [_, lands, _] = act(world, CreatureAnim::Slam, now);
                z.host.director.lands_ms = Some(now + lands);
                z.host.director.slam_ms = now + SLAM_EVERY_MS;
                play(world, tick, "vox_director_slam", 2046, at);
            }
        }
        Mood::Cooling(until) => {
            if now >= until {
                z.host.director.mood = Mood::Calm;
                z.host.director.paid = false;
                pace(world, false, CreatureAnim::Walk);
            }
        }
        Mood::Reeling(until) => {
            if now >= until {
                let exits = coast
                    .water
                    .iter()
                    .enumerate()
                    .filter_map(|(i, w)| Some((i, w.1?.0)));
                let exit = exits.min_by(|a, b| flat(a.1, at).total_cmp(&flat(b.1, at)));
                z.host.director.exit = exit.map(|e| e.0);
                z.host.director.mood = Mood::Leaving(now + LEAVES_MS);
                pace(world, false, CreatureAnim::Run);
                if let (Some(body), Some((_, to))) = (find(world), exit) {
                    body.heads_for = Some(to);
                    body.node = None;
                }
            }
        }
        Mood::Leaving(until) => {
            let exit = z.host.director.exit.and_then(|i| coast.water[i].1);
            let there = exit.is_none_or(|(to, _)| flat(at, to) < 50.0);
            if there || now >= until {
                if let (Some(body), Some((_, yaw))) = (find(world), exit) {
                    body.heads_for = None;
                    body.view.angles[1] = yaw + 180.0;
                }
                let [ms, ..] = act(world, CreatureAnim::Sink, now);
                z.host.director.mood = Mood::Sinking(now + ms);
                play(world, tick, "zmb_director_enter_water", 2046, at);
            }
        }
        Mood::Sinking(until) => {
            if now >= until - 100 {
                effect(
                    world,
                    tick,
                    "maps/zombie/fx_zmb_coast_director_water_burst_sm",
                    at,
                );
                crate::creatures::take_away(world, view.id);
                diag::info!(
                    Sim,
                    "zombies: the director is gone until round {}",
                    z.host.director.next_round
                );
            }
        }
    }
}

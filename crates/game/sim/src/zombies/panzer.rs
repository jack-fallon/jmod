//! Origins' Panzersoldat. He drops in from the sky every few rounds from the
//! eighth on, burns whoever is near, and hauls whoever is not to him with
//! his claw. His faceplate and the cap of his engine have to come off before
//! shots count in full; hitting his arm has him let go.

use super::haunt::step_to;
use super::*;

const FIRST_ROUND: u16 = 8;
const GAP_ALONE: [u16; 2] = [4, 6];
const GAP: [u16; 2] = [3, 4];
const STRENGTH: [f32; 3] = [5_000.0, 1_000.0, 22_500.0];
const COMES_MS: i32 = 10_000;
const COMES_WITHIN_MS: usize = 5_000;
/// Between the first and the next of the same round.
const APART_MS: i32 = 9_000;

const RUNS_BEYOND: f32 = 360.0;
const FLIES_BEYOND: f32 = 2_100.0;
const HOVERS_MS: i32 = 3_000;

const BURNS: [f32; 2] = [100.0, 224.0];
const FLAME_REACH: f32 = 260.0;
const FLAME_ARC: f32 = 30.0;
const FLAME_RESTS_MS: i32 = 5_000;
const BURN_MS: i32 = 500;
/// To whoever drinks Juggernog it is 45.
const BURN: [i32; 2] = [30, 45];

const HAULS: [f32; 2] = [300.0, 1_000.0];
const HAUL_ARC: f32 = 45.0;
const HAUL_RESTS_MS: i32 = 7_000;
const CLAW_OUT: f32 = 1_200.0;
const CLAW_BACK: f32 = 1_000.0;
const CLAW_REACH: f32 = 48.0;
const CLAW_TICK: f32 = 0.05;
const HOLDS_AT: f32 = 62.0;

/// Shares of his strength the faceplate, the cap and the engine under it
/// can take.
const FACE: f32 = 0.1;
const CAP: f32 = 0.05;
const ENGINE: f32 = 0.025;
const STUNNED_MS: i32 = 4_000;
/// What is off him, as his look says it.
const NO_FACE: u8 = 1;
const NO_CAP: u8 = 2;
const PIECES: [u8; 4] = [4, 8, 16, 32];
const NO_CLAW: u8 = 64;
/// How the claw looks on its own.
const CLAW: u8 = 45;

#[derive(Clone, Copy, Debug, Default)]
enum Doing {
    #[default]
    Hunts,
    /// The flame is on from then until then.
    Burns(i32, i32),
    Aims(ClientId, i32),
    /// The claw flies there.
    Throws(ClientId, [f32; 3], u32),
    /// And comes back, with somebody or not.
    Hauls(Option<ClientId>, u32),
    /// Up and away.
    Leaves(i32),
}

#[derive(Clone, Debug, Default)]
struct Panzer {
    id: u32,
    whole: f32,
    off: u8,
    face: f32,
    cap: f32,
    engine: f32,
    engine_out: bool,
    doing: Doing,
    burnt_ms: i32,
    hauled_ms: i32,
    stunned_ms: i32,
    /// Whom he burns while he holds them.
    holds: Option<ClientId>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PanzerHost {
    next_round: Option<u16>,
    seen_round: u16,
    count: u16,
    /// When the next arrive, and with what of their strength.
    coming: Vec<(i32, Option<(i32, Panzer)>)>,
    here: Vec<Panzer>,
    /// Where the next is to land, if somebody asked.
    lands_at: Option<[f32; 3]>,
    struck: Vec<(u32, ClientId, i32, plan::Hit)>,
    burning: Vec<(ClientId, i32)>,
    bursts: Vec<(i32, [f32; 3])>,
}

pub(crate) fn struck(world: &mut FrameWorld, id: u32, by: ClientId, damage: i32, hit: plan::Hit) {
    if let Some(z) = world.zombies.as_mut() {
        z.host.panzer.struck.push((id, by, damage, hit));
    }
}

fn near_ones(world: &FrameWorld, z: &Zombies) -> Vec<(ClientId, [f32; 3])> {
    let on_foot = world.players_on_foot().into_iter();
    on_foot
        .filter(|p| z.player(p.0).is_some_and(|p| !p.down) && is_prey_in(z, p.0))
        .collect()
}

fn is_prey_in(z: &Zombies, id: ClientId) -> bool {
    !z.host.ignored.contains(&id) && !soda::is_hidden(z, id)
}

fn angle_off(yaw: f32, from: [f32; 3], to: [f32; 3]) -> f32 {
    let toward = (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees();
    ((toward - yaw + 540.0).rem_euclid(360.0) - 180.0).abs()
}

fn yaw_of(world: &FrameWorld, id: u32) -> f32 {
    let mut list = world.creatures.list.iter();
    list.find(|c| c.view.id == id)
        .map_or(0.0, |c| c.view.angles[1])
}

/// The best of his places: near somebody, but not on top of them.
fn place_for(world: &mut FrameWorld, z: &Zombies) -> Option<[f32; 3]> {
    let all: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let open = z.map.live_zones(&all, &z.view.open, z.view.power);
    let far = |at: &[f32; 3]| all.iter().map(|p| flat(*p, *at)).fold(f32::MAX, f32::min);
    let spots = z.map.second.panzers.iter().filter(|at| {
        let zone = z.map.zone_at([at[0], at[1], at[2] + 40.0]);
        zone.is_some_and(|zone| open[zone]) && far(at) > 120.0
    });
    let mut spots: Vec<[f32; 3]> = spots.copied().collect();
    if spots.is_empty() {
        spots = z.map.second.panzers.clone();
    }
    spots.sort_by(|a, b| far(a).total_cmp(&far(b)));
    spots.truncate(3);
    let n = spots.len();
    (n > 0).then(|| spots[world.combat_rng_mut().next_index(n)])
}

/// How many are about, or about to be.
pub(super) fn about(world: &FrameWorld, z: &Zombies) -> usize {
    let list = world.creatures.list.iter();
    let here = list.filter(|c| c.alive() && c.view.kind == CreatureKind::Panzer);
    here.count() + z.host.panzer.coming.len()
}

/// Testing: all that are about fall, and none is on its way.
pub(super) fn all_fall(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.host.panzer.coming.clear();
    for mut this in std::mem::take(&mut z.host.panzer.here) {
        lets_go(world, &mut this);
        let id = this.id;
        let found = world.creatures.list.iter().find(|c| c.view.id == id);
        let at = found.map_or([0.0; 3], |c| c.view.origin);
        crate::creatures::falls(world, id, now);
        ascent::beast_fell(world, tick, z, at);
    }
}

/// Has one come now.
pub(super) fn send(z: &mut Zombies, at: Option<[f32; 3]>, now: i32) {
    z.host.panzer.count += 1;
    z.host.panzer.lands_at = at;
    z.host.panzer.coming.push((now + 500, None));
}

fn appear(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    before: Option<(i32, Panzer)>,
    now: i32,
) {
    let asked = z.host.panzer.lands_at.take();
    let Some(at) = asked.or_else(|| place_for(world, z)) else {
        return;
    };
    let origin = standing_room(world, at).unwrap_or(at);
    let [base, more, most] = STRENGTH;
    let players = z.view.players.len();
    let share = if players > 1 {
        players as f32 * 0.75
    } else {
        1.0
    };
    let whole = (base + more * f32::from(z.host.panzer.count.max(1))).min(most) * share;
    let (health, mut this) = before.unwrap_or((
        whole as i32,
        Panzer {
            whole,
            ..Panzer::default()
        },
    ));
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Panzer,
            owner: NO_OWNER,
            origin,
            look: this.off,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health,
        damage: 75,
        gait: CreatureAnim::Walk,
        ..CreatureBody::default()
    };
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    crate::creatures::goes_by(world, id, CreatureAnim::Walk);
    if let Some((_, to)) = near_ones(world, z).first() {
        crate::creatures::faces(world, id, *to);
    }
    crate::creatures::does(world, id, CreatureAnim::Rise, now);
    play(world, tick, "zmb_ai_mechz_incoming_alarm", 2046, origin);
    effect(
        world,
        tick,
        "maps/zombie_tomb/fx_tomb_mech_jump_landing",
        origin,
    );
    this.id = id;
    this.doing = Doing::Hunts;
    this.holds = None;
    this.burnt_ms = now;
    this.hauled_ms = now;
    z.host.panzer.here.push(this);
    diag::info!(
        Sim,
        "zombies: the Panzersoldat lands at {origin:.0?}, {health} strong"
    );
}

/// A piece of him comes off.
fn loses(world: &mut FrameWorld, tick: Tick, this: &mut Panzer, bit: u8, at: [f32; 3]) {
    this.off |= bit;
    crate::creatures::look(world, this.id, this.off);
    let up = [
        at[0],
        at[1],
        at[2] + if bit == NO_FACE { 80.0 } else { 50.0 },
    ];
    let name = if bit == NO_FACE {
        "maps/zombie_tomb/fx_tomb_mech_dmg_armor_face"
    } else {
        "maps/zombie_tomb/fx_tomb_mech_dmg_armor"
    };
    effect(world, tick, name, up);
    play(world, tick, "zmb_ai_mechz_destruction", 2046, at);
}

/// He drops whatever he was at, and whomever he holds.
fn lets_go(world: &mut FrameWorld, this: &mut Panzer) {
    if let Doing::Throws(_, _, claw) | Doing::Hauls(_, claw) = this.doing {
        crate::creatures::take_away(world, claw);
        this.off &= !NO_CLAW;
        crate::creatures::look(world, this.id, this.off);
    }
    if let Some(id) = this.holds.take()
        && let Some(ps) = world.player(id).copied()
    {
        let [x, y, h] = ps.origin;
        let to = standing_room(world, [x, y, h + 8.0]).unwrap_or([x, y, h]);
        world.set_origin(id, to);
    }
    this.doing = Doing::Hunts;
}

fn hurt(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (id, by, damage, hit): (u32, ClientId, i32, plan::Hit),
    now: i32,
) {
    let Some(i) = z.host.panzer.here.iter().position(|p| p.id == id) else {
        return;
    };
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        return;
    };
    let mut this = z.host.panzer.here[i].clone();
    let covered = this.off & NO_FACE == 0;
    let head = hit == plan::Hit::Head;
    let from = world.player(by).map_or(at, |ps| ps.origin);
    let behind = angle_off(yaw_of(world, id), at, from) > 120.0;
    let mut felt = damage.min(20_000) as f32
        * match (covered, head) {
            (true, false) => 0.1,
            (true, true) | (false, false) => 1.0,
            (false, true) => 2.0,
        };
    if z.host.one_shot {
        felt = this.whole;
    }
    let times = z.doubled(now);
    let mut earned = 0;
    let mut pain = None;
    if head && covered {
        this.face += felt;
        if this.face >= this.whole * FACE {
            loses(world, tick, &mut this, NO_FACE, at);
            play(world, tick, "zmb_ai_mechz_vox_angry", 2046, at);
            earned = 100;
            pain = Some(CreatureAnim::Stumble);
        }
    } else if behind && !head && hit != plan::Hit::Limb && !this.engine_out {
        if this.off & NO_CAP == 0 {
            this.cap += felt;
            if this.cap >= this.whole * CAP {
                loses(world, tick, &mut this, NO_CAP, at);
                earned = 100;
                pain = Some(CreatureAnim::Stumble);
            }
        } else {
            this.engine += felt;
            if this.engine >= this.whole * ENGINE {
                this.engine_out = true;
                effect(
                    world,
                    tick,
                    "maps/zombie_tomb/fx_tomb_mech_dmg_steam",
                    [at[0], at[1], at[2] + 60.0],
                );
                play(world, tick, "zmb_ai_mechz_destruction", 2046, at);
                earned = 100;
                pain = Some(CreatureAnim::Calm);
            }
        }
    }
    let held = this.holds.is_some() || matches!(this.doing, Doing::Hauls(Some(_), _));
    if held && (pain.is_some() || hit == plan::Hit::Limb) {
        lets_go(world, &mut this);
        pain = pain.or(Some(CreatureAnim::Stumble));
        diag::info!(Sim, "zombies: the Panzersoldat lets go");
    }
    if let Some(anim) = pain.filter(|_| !matches!(this.doing, Doing::Leaves(_))) {
        lets_go(world, &mut this);
        crate::creatures::does(world, id, anim, now);
        if anim == CreatureAnim::Calm {
            crate::creatures::busy_until(world, id, now + STUNNED_MS);
        }
    }
    if earned > 0
        && let Some(player) = z.player_mut(by)
    {
        player.points = player.points.saturating_add(earned * times);
    }
    let left = crate::creatures::wear_down(world, id, (felt as i32).max(1));
    // An armour plate goes with every fifth of his strength.
    let gone = 5
        - (left.max(0) as f32 * 5.0 / this.whole)
            .ceil()
            .clamp(0.0, 5.0) as usize;
    for bit in PIECES.iter().take(gone) {
        if this.off & bit == 0 {
            loses(world, tick, &mut this, *bit, at);
        }
    }
    if left > 0 {
        z.host.panzer.here[i] = this;
        return;
    }
    lets_go(world, &mut this);
    z.host.panzer.here.remove(i);
    crate::creatures::falls(world, id, now);
    z.host.panzer.bursts.push((now + 1_800, at));
    for player in z.view.players.iter_mut().filter(|p| !p.down) {
        let more = if player.id == by { 250 } else { 0 };
        player.points = player.points.saturating_add((500 + more) * times);
    }
    world.client_meta_mut(by).kills += 1;
    let kind = PowerUp::COMMON[world.combat_rng_mut().next_index(PowerUp::COMMON.len())];
    drop_power_up(world, tick, kind, at);
    relics::panzer_falls(world, z, at);
    ascent::beast_fell(world, tick, z, at);
    diag::info!(Sim, "zombies: the Panzersoldat is beaten");
}

/// The claw, flying by itself.
fn claw_at(world: &mut FrameWorld, at: [f32; 3], yaw: f32, now: i32) -> u32 {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            angles: [0.0, yaw],
            look: CLAW,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body).unwrap_or(u32::MAX)
}

fn burn(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, this: &Panzer, now: i32) {
    let Some((at, _)) = crate::creatures::whole(world, this.id) else {
        return;
    };
    let yaw = yaw_of(world, this.id);
    for (id, feet) in near_ones(world, z) {
        let holds = this.holds == Some(id);
        let within = flat(at, feet) < FLAME_REACH
            && (feet[2] - at[2]).abs() < 90.0
            && angle_off(yaw, at, feet) < FLAME_ARC;
        let burning = z.host.panzer.burning.iter().any(|b| b.0 == id && now < b.1);
        if burning || !(holds || within) {
            continue;
        }
        z.host.panzer.burning.retain(|b| b.0 != id);
        z.host.panzer.burning.push((id, now + BURN_MS));
        let jug = usize::from(z.has(id, ZombiePerk::Juggernog));
        z.host.harm.push((id, BURN[jug], at));
    }
    let _ = tick;
}

fn act(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, this: &mut Panzer, now: i32) -> bool {
    let id = this.id;
    let Some((at, health)) = crate::creatures::whole(world, id) else {
        return false;
    };
    let yaw = yaw_of(world, id);
    let hand = |yaw: f32| {
        let (s, c) = yaw.to_radians().sin_cos();
        [at[0] + c * 40.0, at[1] + s * 40.0, at[2] + 60.0]
    };
    match this.doing {
        Doing::Burns(from, until) => {
            if now >= from {
                burn(world, tick, z, this, now);
            }
            if now >= until {
                lets_go(world, this);
                this.burnt_ms = now;
            }
        }
        Doing::Aims(who, when) if now >= when => {
            let Some(ps) = world.player(who).copied() else {
                this.doing = Doing::Hunts;
                return true;
            };
            let to = [ps.origin[0], ps.origin[1], ps.origin[2] + 36.0];
            let claw = claw_at(world, hand(yaw), yaw, now);
            this.off |= NO_CLAW;
            crate::creatures::look(world, id, this.off);
            play(world, tick, "zmb_ai_mechz_claw_fire", 2046, at);
            this.doing = Doing::Throws(who, to, claw);
        }
        Doing::Throws(who, to, claw) => {
            crate::creatures::busy_until(world, id, now + 200);
            let Some((flies, _)) = crate::creatures::whole(world, claw) else {
                lets_go(world, this);
                return true;
            };
            let (next, there) = step_to(flies, to, CLAW_OUT * CLAW_TICK);
            crate::creatures::moves_to(world, claw, next);
            let near = near_ones(world, z).into_iter().find(|(_, feet)| {
                let chest = [feet[0], feet[1], feet[2] + 36.0];
                dist2(chest, next) < CLAW_REACH * CLAW_REACH
            });
            let _ = who;
            if near.is_some() || there {
                let caught = near.map(|n| n.0);
                if let Some(id) = caught {
                    diag::info!(Sim, "zombies: the claw has client {}", id.0);
                }
                this.doing = Doing::Hauls(caught, claw);
            }
        }
        Doing::Hauls(caught, claw) => {
            crate::creatures::busy_until(world, id, now + 200);
            let Some((flies, _)) = crate::creatures::whole(world, claw) else {
                lets_go(world, this);
                return true;
            };
            let (s, c) = yaw.to_radians().sin_cos();
            let home = [at[0] + c * HOLDS_AT, at[1] + s * HOLDS_AT, at[2] + 50.0];
            let (next, there) = step_to(flies, home, CLAW_BACK * CLAW_TICK);
            crate::creatures::moves_to(world, claw, next);
            let caught = caught.filter(|id| z.player(*id).is_some_and(|p| !p.down));
            if let Some(id) = caught {
                world.set_origin(id, [next[0], next[1], next[2] - 36.0]);
                if let Some(ps) = world.player_mut(id) {
                    ps.velocity = [0.0; 3];
                }
            }
            this.doing = Doing::Hauls(caught, claw);
            if there {
                play(world, tick, "zmb_ai_mechz_claw_back", 2046, at);
                this.hauled_ms = now;
                lets_go(world, this);
                if let Some(who) = caught {
                    this.holds = Some(who);
                    let ms = crate::creatures::does(world, id, CreatureAnim::Slam, now);
                    this.doing = Doing::Burns(now + 167, now + ms.min(2_833));
                }
            }
        }
        Doing::Leaves(until) => {
            if now >= until {
                crate::creatures::take_away(world, id);
                let kept = Panzer {
                    doing: Doing::Hunts,
                    ..this.clone()
                };
                let back = (now + HOVERS_MS, Some((health, kept)));
                z.host.panzer.coming.push(back);
                return false;
            }
        }
        Doing::Hunts | Doing::Aims(..) => {}
    }
    // Whoever he holds hangs before him.
    if let Some(who) = this.holds {
        let up = z.player(who).is_some_and(|p| !p.down);
        if up {
            let (s, c) = yaw.to_radians().sin_cos();
            let to = [at[0] + c * HOLDS_AT, at[1] + s * HOLDS_AT, at[2] + 14.0];
            world.set_origin(who, to);
            if let Some(ps) = world.player_mut(who) {
                ps.velocity = [0.0; 3];
            }
        } else {
            lets_go(world, this);
        }
    }
    if !matches!(this.doing, Doing::Hunts) || crate::creatures::is_busy(world, id, now) {
        return true;
    }
    let mut prey = near_ones(world, z);
    prey.sort_by(|a, b| flat(a.1, at).total_cmp(&flat(b.1, at)));
    let Some(&(who, feet)) = prey.first() else {
        return true;
    };
    let far = dist2(at, feet).sqrt();
    let off = angle_off(yaw, at, feet);
    let eye = |of: [f32; 3]| [of[0], of[1], of[2] + 48.0];
    let sees = || crate::creatures::clear_line(world, eye(at), eye(feet), 8.0);
    if far > FLIES_BEYOND {
        let ms = crate::creatures::does(world, id, CreatureAnim::Sink, now);
        play(world, tick, "zmb_mechz_rocket_boost", 2046, at);
        this.doing = Doing::Leaves(now + ms);
        diag::info!(Sim, "zombies: the Panzersoldat takes off after them");
    } else if (BURNS[0]..BURNS[1]).contains(&far)
        && off < FLAME_ARC
        && now - this.burnt_ms > FLAME_RESTS_MS
        && sees()
    {
        let ms = crate::creatures::does(world, id, CreatureAnim::Slam, now);
        play(world, tick, "zmb_ai_mechz_flame_start", 2046, at);
        this.doing = Doing::Burns(now + 167, now + ms.min(2_833));
        diag::info!(Sim, "zombies: the Panzersoldat burns, {far:.0} away");
    } else if (HAULS[0]..HAULS[1]).contains(&far)
        && !this.engine_out
        && off < HAUL_ARC
        && now - this.hauled_ms > HAUL_RESTS_MS
        && sees()
    {
        crate::creatures::faces(world, id, feet);
        let ms = crate::creatures::does(world, id, CreatureAnim::Reach, now);
        this.hauled_ms = now;
        this.doing = Doing::Aims(who, now + ms.min(400));
        diag::info!(
            Sim,
            "zombies: the Panzersoldat throws his claw, {far:.0} away"
        );
    } else {
        let gait = if far > RUNS_BEYOND {
            CreatureAnim::Run
        } else {
            CreatureAnim::Walk
        };
        crate::creatures::goes_by(world, id, gait);
    }
    true
}

/// What is far too heavy comes down on those at `under`: they are only
/// stunned, until then.
pub(super) fn knocks(
    world: &mut FrameWorld,
    z: &mut Zombies,
    under: impl Fn([f32; 3]) -> bool,
    now: i32,
    until: i32,
) -> usize {
    let mut here = std::mem::take(&mut z.host.panzer.here);
    let mut many = 0;
    for this in &mut here {
        let Some((at, _)) = crate::creatures::whole(world, this.id) else {
            continue;
        };
        if now >= this.stunned_ms && under(at) && !matches!(this.doing, Doing::Leaves(_)) {
            this.stunned_ms = until;
            lets_go(world, this);
            crate::creatures::does(world, this.id, CreatureAnim::Calm, now);
            crate::creatures::busy_until(world, this.id, until);
            many += 1;
        }
    }
    z.host.panzer.here = here;
    many
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.panzers.is_empty() {
        return;
    }
    let round = z.view.round;
    let alone = z.view.players.len() <= 1;
    if round != z.host.panzer.seen_round {
        z.host.panzer.seen_round = round;
        let next = *z.host.panzer.next_round.get_or_insert(FIRST_ROUND);
        if round >= next && z.view.phase != ZombiesPhase::Over {
            let many = match z.host.panzer.count {
                _ if alone => 1,
                0..=1 => 1,
                2..=4 => 2,
                _ => 3,
            };
            z.host.panzer.count += 1;
            let wait = COMES_MS + world.combat_rng_mut().next_index(COMES_WITHIN_MS) as i32;
            for i in 0..many {
                z.host.panzer.coming.push((now + wait + i * APART_MS, None));
            }
            let [least, most] = if alone { GAP_ALONE } else { GAP };
            let gap = world.combat_rng_mut().next_index(usize::from(most - least));
            z.host.panzer.next_round = Some(round + least + gap as u16);
        }
    }
    for (when, before) in std::mem::take(&mut z.host.panzer.coming) {
        if now < when {
            z.host.panzer.coming.push((when, before));
        } else {
            appear(world, tick, z, before, now);
        }
    }
    for hit in std::mem::take(&mut z.host.panzer.struck) {
        hurt(world, tick, z, hit, now);
    }
    let mut here = std::mem::take(&mut z.host.panzer.here);
    here.retain_mut(|this| act(world, tick, z, this, now));
    z.host.panzer.here = here;
    let bursts = std::mem::take(&mut z.host.panzer.bursts);
    for (when, at) in bursts {
        if now < when {
            z.host.panzer.bursts.push((when, at));
            continue;
        }
        let up = [at[0], at[1], at[2] + 30.0];
        effect(world, tick, "maps/zombie_tomb/fx_tomb_mech_death", up);
        play(world, tick, "zmb_ai_mechz_death_explode", 2046, at);
        for (id, feet) in world.players_on_foot() {
            let far = dist2(feet, at).sqrt();
            if far < 128.0 {
                let harm = 100.0 - 75.0 * far / 128.0;
                z.host.harm.push((id, harm as i32, at));
            }
        }
    }
}

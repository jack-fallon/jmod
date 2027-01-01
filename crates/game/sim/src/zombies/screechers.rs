//! TranZit's screechers, the small ones that live in the fog. Whoever walks
//! between the stops has them come up out of the ground, leap onto their
//! head and claw at it: three times, and it is over. A knife gets them off,
//! and they want nothing to do with a stop or the bus.

use super::*;

const AT_ONCE: usize = 2;
const FIRST_AFTER_MS: i32 = 5_000;
const NEXT_AFTER_MS: i32 = 2_000;
const COMES_WITHIN: f32 = 1_500.0;
const LEAPS_WITHIN: f32 = 240.0;
const LEAP_MS: i32 = 500;
const HEALTH_MOST: i32 = 450;
const GIVES_UP_BEYOND: f32 = 2_000.0;
/// It keeps this far from the bus.
const BUS_KEEPS: f32 = 250.0;

const CLAWS_MS: [i32; 2] = [1_000, 500];
const CLAWS: i32 = 5;
const CLAWS_KILL: i32 = 15;
/// What a knife is worth, alone and with others, and a better one.
const STABS: [[i32; 2]; 2] = [[15, 6], [30, 10]];
const STABS_KILL: i32 = 30;
const SLOWED: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    Rises(i32),
    Chases,
    Leaps(ClientId, i32),
    Clings(ClientId),
    /// Back into the ground.
    Runs,
    Digs(i32),
}

#[derive(Clone, Copy, Debug)]
struct Screecher {
    id: u32,
    home: [f32; 3],
    doing: Doing,
    claws_ms: i32,
    clawed: i32,
    stabbed: i32,
    pulls_ms: i32,
    /// The green light it is led to.
    light: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ScreecherHost {
    here: Vec<Screecher>,
    /// Since when somebody has been in the fog.
    fog_ms: Option<i32>,
    next_ms: i32,
    stabs: Vec<ClientId>,
    slowed: Vec<ClientId>,
    last: Option<usize>,
    holes: Vec<Hole>,
    /// Who was off the ground.
    aloft: Vec<ClientId>,
}

/// Whom one clings to.
pub(super) fn held(z: &Zombies, id: ClientId) -> bool {
    let mut here = z.host.screechers.here.iter();
    here.any(|s| s.doing == Doing::Clings(id))
}

pub(super) fn pace(z: &Zombies, id: ClientId) -> f32 {
    if held(z, id) { SLOWED } else { 1.0 }
}

/// A knife swung by somebody with one on their head goes into that.
pub(crate) fn fights_off(world: &mut FrameWorld, id: ClientId) -> bool {
    let Some(z) = world.zombies.as_mut().filter(|z| held(z, id)) else {
        return false;
    };
    z.host.screechers.stabs.push(id);
    true
}

/// Out in the fog, away from every stop and the bus.
fn is_in_fog(z: &Zombies, id: ClientId, at: [f32; 3]) -> bool {
    if bus::is_aboard(z, id) || bus::is_near(z, at, BUS_KEEPS) {
        return false;
    }
    if z.map.second.havens.iter().any(|haven| haven.holds(at)) {
        return false;
    }
    z.map.zone_at(at).is_none_or(|zone| {
        let name = &z.map.zones[zone].name;
        name.contains("_trans_") || name.contains("_amb_")
    })
}

fn out_there(world: &FrameWorld, z: &Zombies) -> Vec<(ClientId, [f32; 3])> {
    let on_foot = world.players_on_foot().into_iter();
    on_foot
        .filter(|(id, at)| {
            z.player(*id).is_some_and(|p| !p.down)
                && !z.host.ignored.contains(id)
                && is_in_fog(z, *id, *at)
        })
        .collect()
}

fn is_taken(z: &Zombies, id: ClientId) -> bool {
    let mut here = z.host.screechers.here.iter();
    here.any(|s| matches!(s.doing, Doing::Clings(of) | Doing::Leaps(of, _) if of == id))
}

/// Has one come now, there.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: Option<[f32; 3]>,
    now: i32,
) {
    let near = world.players_on_foot().first().map(|p| p.1);
    let Some(at) = at.or_else(|| near.and_then(|p| place_for(z, p))) else {
        return;
    };
    let origin = standing_room(world, at).unwrap_or(at);
    let health = plan::zombie_health(u32::from(z.view.round)).min(HEALTH_MOST);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Screecher,
            owner: NO_OWNER,
            origin,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health,
        gait: CreatureAnim::Run,
        ..CreatureBody::default()
    };
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    crate::creatures::goes_by(world, id, CreatureAnim::Run);
    let lasts = crate::creatures::does(world, id, CreatureAnim::Rise, now);
    for name in [
        "maps/zombie/fx_zmb_screech_hand_dirt_burst",
        "maps/zombie/fx_zmb_screech_body_dirt_billowing",
    ] {
        effect(world, tick, name, origin);
    }
    play(world, tick, "zmb_vocals_screecher_spawn", 2046, origin);
    z.host.screechers.here.push(Screecher {
        id,
        home: origin,
        doing: Doing::Rises(now + lasts),
        claws_ms: 0,
        clawed: 0,
        stabbed: 0,
        pulls_ms: 0,
        light: None,
    });
    diag::info!(Sim, "zombies: a screecher comes up at {origin:.0?}");
}

/// The nearest of their places, but not the last one again.
fn place_for(z: &mut Zombies, to: [f32; 3]) -> Option<[f32; 3]> {
    let last = z.host.screechers.last;
    let (i, at) = z
        .map
        .second
        .burrows
        .iter()
        .copied()
        .enumerate()
        .filter(|(i, at)| Some(*i) != last && flat(*at, to) < COMES_WITHIN)
        .min_by(|a, b| dist2(a.1, to).total_cmp(&dist2(b.1, to)))?;
    z.host.screechers.last = Some(i);
    Some(at)
}

fn head_of(world: &FrameWorld, id: ClientId) -> Option<([f32; 3], f32)> {
    let ps = world.player(id)?;
    let yaw = ps.viewangles[1];
    let (s, c) = yaw.to_radians().sin_cos();
    let [x, y, h] = ps.origin;
    // At the back of it, where it is not in its own host's eyes.
    Some(([x - c * 13.0, y - s * 13.0, h + 50.0], yaw))
}

/// It goes to `light`, unless there is a hole already.
fn leads(world: &FrameWorld, z: &Zombies, this: &mut Screecher, light: usize, now: i32) {
    this.doing = Doing::Runs;
    this.claws_ms = now;
    if !z.host.screechers.holes.iter().any(|h| h.light == light) {
        this.light = Some(light);
        this.home = on_ground(world, z.map.second.lights[light]);
        diag::info!(
            Sim,
            "zombies: a screecher digs under light {light}, {:.0?}",
            this.home
        );
    }
}

/// Off their head, and away.
fn lets_go(world: &mut FrameWorld, this: &mut Screecher, now: i32) {
    crate::creatures::unhangs(world, this.id);
    if let Doing::Clings(of) | Doing::Leaps(of, _) = this.doing
        && let Some(feet) = world.player(of).map(|ps| ps.origin)
    {
        let to = standing_room(world, feet).unwrap_or(feet);
        crate::creatures::moves_to(world, this.id, to);
    }
    crate::creatures::does(world, this.id, CreatureAnim::Stumble, now);
    this.doing = Doing::Runs;
}

fn digs(world: &mut FrameWorld, tick: Tick, this: &mut Screecher, at: [f32; 3], now: i32) {
    crate::creatures::head_for(world, this.id, None);
    let lasts = crate::creatures::does(world, this.id, CreatureAnim::Sink, now);
    effect(
        world,
        tick,
        "maps/zombie/fx_zmb_screech_body_dirt_billowing",
        at,
    );
    play(world, tick, "zmb_screecher_dig", 2046, at);
    this.doing = Doing::Digs(now + lasts);
}

fn beaten(world: &mut FrameWorld, tick: Tick, id: u32, at: [f32; 3]) {
    effect(world, tick, "maps/zombie/fx_zmb_screech_death_ash", at);
    play(world, tick, "zmb_vocals_screecher_death", 2046, at);
    crate::creatures::take_away(world, id);
}

/// Whether it is still there.
fn act(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    this: &mut Screecher,
    now: i32,
) -> bool {
    let id = this.id;
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        // Gone under for good.
        if let (Doing::Digs(_), Some(light)) = (this.doing, this.light) {
            opens(world, tick, z, light, now);
        }
        return false;
    };
    let prey = out_there(world, z);
    // Light drives it off whoever it is after, and under it.
    if let Doing::Clings(whom) | Doing::Leaps(whom, _) = this.doing
        && let Some(light) = world.player(whom).and_then(|ps| lit_by(z, ps.origin))
    {
        lets_go(world, this, now);
        leads(world, z, this, light, now);
        return true;
    }
    match this.doing {
        Doing::Rises(until) => {
            if now >= until {
                effect(
                    world,
                    tick,
                    "maps/zombie/fx_zmb_screech_body_dirt_falling",
                    at,
                );
                this.doing = Doing::Chases;
            }
        }
        Doing::Chases => {
            let free = prey.iter().filter(|p| !is_taken(z, p.0));
            let Some(&(whom, feet)) = free.min_by(|a, b| dist2(a.1, at).total_cmp(&dist2(b.1, at)))
            else {
                this.doing = Doing::Runs;
                return true;
            };
            if let Some(light) = lit_by(z, feet) {
                leads(world, z, this, light, now);
                return true;
            }
            if flat(feet, at) > GIVES_UP_BEYOND {
                crate::creatures::take_away(world, id);
                return false;
            }
            crate::creatures::head_for(world, id, Some(feet));
            if dist2(feet, at) < LEAPS_WITHIN * LEAPS_WITHIN
                && let Some((head, _)) = head_of(world, whom)
            {
                play(world, tick, "zmb_vocals_screecher_jump", 2046, at);
                crate::creatures::head_for(world, id, None);
                crate::creatures::climbs(world, id, at, head, now, LEAP_MS);
                this.doing = Doing::Leaps(whom, now + LEAP_MS);
            }
        }
        Doing::Leaps(whom, lands) => {
            let up = prey.iter().any(|p| p.0 == whom);
            let Some((head, _)) = head_of(world, whom).filter(|_| up) else {
                lets_go(world, this, now);
                return true;
            };
            let from = [at[0], at[1], at[2]];
            crate::creatures::climbs(world, id, from, head, now, (lands - now).max(50));
            if now >= lands {
                play(world, tick, "zmb_screecher_impact", 2046, head);
                this.doing = Doing::Clings(whom);
                this.claws_ms = now + CLAWS_MS[0] / 2;
                this.pulls_ms = now;
                diag::info!(Sim, "zombies: a screecher has client {}", whom.0);
            }
        }
        Doing::Clings(whom) => {
            let up = z.player(whom).is_some_and(|p| !p.down);
            let in_fog = prey.iter().any(|p| p.0 == whom);
            let Some((head, yaw)) = head_of(world, whom).filter(|_| up && in_fog) else {
                lets_go(world, this, now);
                return true;
            };
            crate::creatures::hangs(world, id, head, yaw, now);
            if now >= this.pulls_ms {
                let lasts = crate::creatures::does(world, id, CreatureAnim::Reach, now);
                this.pulls_ms = now + lasts.max(500);
            }
            z.host.special.blurred.retain(|b| b.0 != whom);
            z.host.special.blurred.push((whom, now + 300));
            let stabs = z.host.screechers.stabs.iter().filter(|s| **s == whom);
            for _ in 0..stabs.count() {
                let alone = z.view.players.len() <= 1;
                let keen = z.host.players.iter().any(|p| p.id == whom && p.bowie);
                this.stabbed += STABS[usize::from(keen)][usize::from(!alone)];
                if !alone {
                    this.clawed = (this.clawed - STABS[usize::from(keen)][1]).max(0);
                }
                play(world, tick, "zmb_vocals_screecher_pain", 2046, head);
            }
            if this.stabbed >= STABS_KILL || this.stabbed > 0 && now < z.view.insta_kill_until_ms {
                beaten(world, tick, id, head);
                diag::info!(Sim, "zombies: client {} gets a screecher off", whom.0);
                return false;
            }
            if now >= this.claws_ms {
                this.clawed += CLAWS;
                let more = world.combat_rng_mut().next_index(CLAWS_MS[1] as usize) as i32;
                this.claws_ms = now + CLAWS_MS[0] + more;
                play(world, tick, "zmb_vocals_screecher_attack", 2046, head);
                play(world, tick, "zmb_screecher_scratch", 2046, head);
                let harm = if this.clawed >= CLAWS_KILL { 1_000 } else { 1 };
                z.host.harm.push((whom, harm, at));
                if harm > 1 {
                    lets_go(world, this, now);
                }
            }
        }
        Doing::Runs => {
            if crate::creatures::is_busy(world, id, now) {
                return true;
            }
            if flat(at, this.home) < 60.0 || now - this.claws_ms > 12_000 {
                digs(world, tick, this, at, now);
            } else {
                crate::creatures::head_for(world, id, Some(this.home));
            }
        }
        Doing::Digs(until) => {
            if now >= until {
                crate::creatures::take_away(world, id);
                if let Some(light) = this.light {
                    opens(world, tick, z, light, now);
                }
                return false;
            }
        }
    }
    true
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.burrows.is_empty() {
        return;
    }
    ways(world, tick, z, now);
    let free: Vec<[f32; 3]> = out_there(world, z)
        .into_iter()
        .filter(|p| !is_taken(z, p.0))
        .map(|p| p.1)
        .collect();
    if free.is_empty() || z.view.phase != ZombiesPhase::Fight {
        z.host.screechers.fog_ms = None;
    } else {
        let since = *z.host.screechers.fog_ms.get_or_insert(now);
        if now - since > FIRST_AFTER_MS
            && now >= z.host.screechers.next_ms
            && z.host.screechers.here.len() < AT_ONCE
        {
            z.host.screechers.next_ms = now + NEXT_AFTER_MS;
            let to = free[world.combat_rng_mut().next_index(free.len())];
            if let Some(at) = place_for(z, to) {
                send(world, tick, z, Some(at), now);
            }
        }
    }
    let mut kept = Vec::new();
    for i in 0..z.host.screechers.here.len() {
        let mut this = z.host.screechers.here[i];
        let stays = act(world, tick, z, &mut this, now);
        z.host.screechers.here[i] = this;
        kept.push(stays);
    }
    let mut kept = kept.into_iter();
    z.host
        .screechers
        .here
        .retain(|_| kept.next().unwrap_or(true));
    z.host.screechers.stabs.clear();
    // Whoever has one on them walks slower.
    let slowed: Vec<ClientId> = z
        .view
        .players
        .iter()
        .map(|p| p.id)
        .filter(|id| held(z, *id))
        .collect();
    let before = std::mem::replace(&mut z.host.screechers.slowed, slowed.clone());
    for id in before.iter().chain(&slowed) {
        if before.contains(id) != slowed.contains(id) {
            wear_perks(world, z, *id, false);
        }
    }
}

/// TranZit's green lights: a screecher that is led under one digs there, and
/// if a turbine feeds it, leaves a hole to another.
const LIT: f32 = 128.0;
const HOLE: f32 = 64.0;
const HOLE_LOOK: u8 = 53;
const HOLE_HUMS_MS: i32 = 5_250;

#[derive(Clone, Copy, Debug)]
struct Hole {
    light: usize,
    body: u32,
    at: [f32; 3],
    hums_ms: i32,
}

/// The light `at` stands under.
fn lit_by(z: &Zombies, at: [f32; 3]) -> Option<usize> {
    let mut lights = z.map.second.lights.iter();
    lights.position(|light| flat(*light, at) < LIT && (light[2] - at[2]).abs() < 200.0)
}

fn on_ground(world: &FrameWorld, at: [f32; 3]) -> [f32; 3] {
    let (from, to) = ([at[0], at[1], at[2] + 40.0], [at[0], at[1], at[2] - 300.0]);
    let hit = world.trace_world(from, to, [0.0; 3], [0.0; 3], crate::creatures::SOLID);
    [at[0], at[1], from[2] + (to[2] - from[2]) * hit.fraction]
}

/// A screecher has dug under `light`.
fn opens(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, light: usize, now: i32) {
    let Some(at) = z.map.second.lights.get(light).copied() else {
        return;
    };
    let fed = gear::powers(z, at);
    diag::info!(
        Sim,
        "zombies: light {light} has a screecher under it, fed {fed}"
    );
    if !fed || z.host.screechers.holes.iter().any(|h| h.light == light) {
        return;
    }
    let at = on_ground(world, at);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            look: HOLE_LOOK,
            anim: CreatureAnim::Calm,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    if let Some(body) = crate::creatures::spawn(world, body) {
        play(world, tick, "zmb_screecher_portal_spawn", 2046, at);
        z.host.screechers.holes.push(Hole {
            light,
            body,
            at,
            hums_ms: now,
        });
        diag::info!(Sim, "zombies: a screecher opens a way at {at:.0?}");
    }
}

/// Whoever jumps into a hole comes out at another light, and it is gone.
fn ways(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    for i in 0..z.host.screechers.holes.len() {
        let hole = &mut z.host.screechers.holes[i];
        if now >= hole.hums_ms {
            hole.hums_ms = now + HOLE_HUMS_MS;
            let at = hole.at;
            play(world, tick, "zmb_screecher_portal_loop", 2046, at);
        }
    }
    let feet = world.players_on_foot();
    let aloft = |world: &FrameWorld, id: ClientId| {
        world
            .player(id)
            .is_some_and(|ps| ps.ground_entity_num == playerstate_iw4::ENTITYNUM_NONE)
    };
    let was = std::mem::take(&mut z.host.screechers.aloft);
    for (id, at) in &feet {
        if aloft(world, *id) {
            z.host.screechers.aloft.push(*id);
            continue;
        }
        if !was.contains(id) {
            continue;
        }
        let holes = &z.host.screechers.holes;
        let Some(i) = holes
            .iter()
            .position(|h| flat(h.at, *at) < HOLE && (h.at[2] - at[2]).abs() < 60.0)
        else {
            continue;
        };
        let hole = z.host.screechers.holes.remove(i);
        crate::creatures::take_away(world, hole.body);
        play(world, tick, "zmb_screecher_portal_end", 2046, hole.at);
        play(
            world,
            tick,
            "zmb_screecher_portal_warp_2d",
            id.0 as i32,
            *at,
        );
        let lights = &z.map.second.lights;
        let others: Vec<[f32; 3]> = lights
            .iter()
            .enumerate()
            .filter(|(l, _)| *l != hole.light)
            .map(|(_, light)| *light)
            .filter(|light| !feet.iter().any(|f| f.0 != *id && flat(f.1, *light) < 120.0))
            .collect();
        if others.is_empty() {
            continue;
        }
        let to = others[world.combat_rng_mut().next_index(others.len())];
        let to = on_ground(world, to);
        let to = standing_room(world, to).unwrap_or(to);
        if let Some(ps) = world.player_mut(*id) {
            ps.origin = to;
            ps.velocity = [0.0; 3];
            ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
        }
        play(world, tick, "zmb_screecher_portal_arrive", 2046, to);
        diag::info!(Sim, "zombies: client {} goes through to {to:.0?}", id.0);
    }
}

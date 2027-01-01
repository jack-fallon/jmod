//! TranZit's Avogadro: a man made of current. He comes down out of a storm
//! near somebody every few rounds, throws bolts at them, and hops about in
//! between. Shots do nothing to him; he can be stabbed while he throws, and
//! has enough of it after four. Whoever rides the bus he follows there, and
//! stops it.

use super::*;

const FIRST_ROUND: u16 = 4;
const AWAY_ROUNDS: [u16; 2] = [2, 5];
const COMES_NEAR: [f32; 2] = [250.0, 1_600.0];
const STAYS_MS: i32 = 30_000;
const LEFT_BEHIND: f32 = 2_200.0;

const THROWS: [f32; 2] = [120.0, 600.0];
const THROW_RESTS_MS: i32 = 1_500;
const LETS_GO_MS: i32 = 467;
const BOLT_TICKS: f32 = 4.0;
const BOLT_HARM: i32 = 60;
const BOLT_REACH: f32 = 64.0;
pub(super) const BOLT_LOOK: u8 = 46;

const HOPS_EVERY_MS: i32 = 2_000;
const HOPS_AHEAD: [f32; 3] = [195.0, 310.0, 537.0];
const HOPS_ASIDE: [f32; 3] = [138.0, 254.0, 440.0];

const STABS: u8 = 4;
/// So much from guns makes one stab good again.
const SOAKS: i32 = 1_000;
const SHOCKS_MS: i32 = 1_000;

const BOARDS_WITHIN: f32 = 1_500.0;
const HANGS_MS: i32 = 10_000;
const HALTS_MS: i32 = 30_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Doing {
    #[default]
    Hunts,
    /// His hand is up; the bolt leaves it then, for them.
    Aims(ClientId, i32),
    /// He can be stabbed until then, and through one more clip.
    Stands(i32),
    Ends(i32),
    Hurts(i32),
    /// On the back of the bus.
    Hangs(i32),
    Leaves(i32),
}

#[derive(Clone, Copy, Debug)]
struct Bolt {
    id: u32,
    at: [f32; 3],
    step: [f32; 3],
    left: u8,
    for_whom: ClientId,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AvogadroHost {
    next_round: Option<u16>,
    here: Option<u32>,
    doing: Doing,
    stabs: u8,
    soaked: i32,
    hops_ms: i32,
    throws_ms: i32,
    alone_ms: i32,
    shocks_ms: i32,
    rode_ms: i32,
    hums_ms: i32,
    bolts: Vec<Bolt>,
    struck: Vec<(ClientId, i32, plan::Hit)>,
}

pub(crate) fn struck(world: &mut FrameWorld, by: ClientId, damage: i32, hit: plan::Hit) {
    if let Some(z) = world.zombies.as_mut() {
        z.host.avogadro.struck.push((by, damage, hit));
    }
}

fn eye(feet: [f32; 3]) -> [f32; 3] {
    [feet[0], feet[1], feet[2] + 56.0]
}

fn up_ones(world: &FrameWorld, z: &Zombies) -> Vec<(ClientId, [f32; 3])> {
    let on_foot = world.players_on_foot().into_iter();
    on_foot
        .filter(|p| z.player(p.0).is_some_and(|p| !p.down) && !z.host.ignored.contains(&p.0))
        .collect()
}

fn shocks(z: &mut Zombies, id: ClientId, now: i32) {
    z.host.special.blurred.retain(|b| b.0 != id);
    z.host.special.blurred.push((id, now + SHOCKS_MS));
}

/// Has him come now.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: Option<[f32; 3]>,
    now: i32,
) {
    if z.host.avogadro.here.is_none()
        && let Some(at) = at.or_else(|| place_for(world, z))
    {
        appear(world, tick, z, at, now);
    }
}

fn place_for(world: &mut FrameWorld, z: &Zombies) -> Option<[f32; 3]> {
    let up = up_ones(world, z);
    let all: Vec<[f32; 3]> = up.iter().map(|p| p.1).collect();
    let open = z.map.live_zones(&all, &z.view.open, z.view.power);
    let near = |at: &[f32; 3]| all.iter().map(|p| flat(*p, *at)).fold(f32::MAX, f32::min);
    let spots: Vec<[f32; 3]> = z
        .map
        .second
        .storms
        .iter()
        .filter(|at| {
            let zone = z.map.zone_at([at[0], at[1], at[2] + 40.0]);
            (COMES_NEAR[0]..COMES_NEAR[1]).contains(&near(at)) && zone.is_none_or(|zone| open[zone])
        })
        .copied()
        .collect();
    (!spots.is_empty()).then(|| spots[world.combat_rng_mut().next_index(spots.len())])
}

fn appear(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let origin = standing_room(world, at).unwrap_or(at);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Avogadro,
            owner: NO_OWNER,
            origin,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: i32::MAX / 2,
        damage: 5,
        gait: CreatureAnim::Run,
        ..CreatureBody::default()
    };
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    crate::creatures::goes_by(world, id, CreatureAnim::Run);
    let lasts = crate::creatures::does(world, id, CreatureAnim::Rise, now);
    effect(world, tick, "maps/zombie/fx_zmb_avog_descend", origin);
    play(world, tick, "zmb_avogadro_spawn_3d", 2046, origin);
    let host = &mut z.host.avogadro;
    *host = AvogadroHost {
        next_round: host.next_round,
        here: Some(id),
        hops_ms: now + lasts + HOPS_EVERY_MS,
        throws_ms: now + lasts,
        alone_ms: now,
        ..AvogadroHost::default()
    };
    diag::info!(Sim, "zombies: the Avogadro comes down at {origin:.0?}");
}

fn leaves(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: u32, at: [f32; 3], now: i32) {
    crate::creatures::unhangs(world, id);
    let lasts = crate::creatures::does(world, id, CreatureAnim::Sink, now);
    effect(world, tick, "maps/zombie/fx_zmb_avog_ascend", at);
    play(world, tick, "zmb_avogadro_death", 2046, at);
    let [least, most] = AWAY_ROUNDS;
    let more = world.combat_rng_mut().next_index(usize::from(most - least)) as u16;
    z.host.avogadro.next_round = Some(z.view.round + least + more);
    z.host.avogadro.doing = Doing::Leaves(now + lasts);
    diag::info!(
        Sim,
        "zombies: the Avogadro leaves, until round {}",
        z.view.round + least + more
    );
}

/// A jammer that went off at `from` sends him away from where he was.
pub(super) fn jammed(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    from: [f32; 3],
    reach: f32,
    now: i32,
) -> Option<[f32; 3]> {
    let id = z.host.avogadro.here?;
    let (at, _) = crate::creatures::whole(world, id)?;
    let leaving = matches!(z.host.avogadro.doing, Doing::Leaves(_));
    if leaving || dist2(at, from) > reach * reach {
        return None;
    }
    play(world, tick, "zmb_avogadro_pain", 2046, at);
    leaves(world, tick, z, id, at, now);
    Some(at)
}

fn hops(world: &mut FrameWorld, tick: Tick, id: u32, from: [f32; 3], to: [f32; 3]) {
    effect(world, tick, "maps/zombie/fx_zmb_avog_phasing", eye(from));
    play(world, tick, "zmb_avogadro_warp_out", 2046, from);
    crate::creatures::moves_to(world, id, to);
    effect(world, tick, "maps/zombie/fx_zmb_avog_phasing", eye(to));
    play(world, tick, "zmb_avogadro_warp_in", 2046, to);
}

/// Somewhere a hop takes him, if there is room.
fn hop_from(world: &mut FrameWorld, at: [f32; 3], prey: [f32; 3], sees: bool) -> Option<[f32; 3]> {
    let toward = (prey[1] - at[1]).atan2(prey[0] - at[0]);
    let far = flat(at, prey);
    for _ in 0..4 {
        let which = if sees {
            world.combat_rng_mut().next_index(4)
        } else {
            0
        };
        let long = world.combat_rng_mut().next_index(3);
        let (turn, reach) = match which {
            0 => (0.0, HOPS_AHEAD[long]),
            1 => (90.0_f32, HOPS_ASIDE[long]),
            2 => (-90.0, HOPS_ASIDE[long]),
            _ => (180.0, HOPS_ASIDE[long]),
        };
        if which == 0 && reach > far - 100.0 {
            continue;
        }
        let (sin, cos) = (toward + turn.to_radians()).sin_cos();
        let to = [at[0] + cos * reach, at[1] + sin * reach, at[2] + 24.0];
        let from = [at[0], at[1], at[2] + 24.0];
        if !crate::creatures::clear_line(world, from, to, 12.0) {
            continue;
        }
        let down = [to[0], to[1], to[2] - 90.0];
        let hit = world.trace_world(
            to,
            down,
            [-12.0, -12.0, 0.0],
            [12.0, 12.0, 40.0],
            WALK_SOLID,
        );
        if hit.fraction < 1.0 && hit.startsolid == 0 {
            return Some([to[0], to[1], to[2] - 90.0 * hit.fraction]);
        }
    }
    None
}

fn throws(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: [f32; 3],
    whom: ClientId,
    now: i32,
) {
    let Some(feet) = world.player(whom).map(|ps| ps.origin) else {
        return;
    };
    let from = [at[0], at[1], at[2] + 60.0];
    let to = eye(feet);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: from,
            look: BOLT_LOOK,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    play(world, tick, "zmb_avogadro_attack", 2046, at);
    if let Some(id) = crate::creatures::spawn(world, body) {
        z.host.avogadro.bolts.push(Bolt {
            id,
            at: from,
            step: std::array::from_fn(|a| (to[a] - from[a]) / BOLT_TICKS),
            left: BOLT_TICKS as u8,
            for_whom: whom,
        });
    }
}

fn bolts_fly(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    for mut bolt in std::mem::take(&mut z.host.avogadro.bolts) {
        bolt.left -= 1;
        bolt.at = std::array::from_fn(|a| bolt.at[a] + bolt.step[a]);
        crate::creatures::moves_to(world, bolt.id, bolt.at);
        if bolt.left > 0 {
            z.host.avogadro.bolts.push(bolt);
            continue;
        }
        crate::creatures::take_away(world, bolt.id);
        let up = z.player(bolt.for_whom).is_some_and(|p| !p.down);
        let Some(feet) = world.player(bolt.for_whom).map(|ps| ps.origin) else {
            continue;
        };
        if up
            && dist2(eye(feet), bolt.at) < BOLT_REACH * BOLT_REACH
            && crate::creatures::clear_line(world, bolt.at, eye(feet), 0.0)
        {
            z.host.harm.push((bolt.for_whom, BOLT_HARM, bolt.at));
            shocks(z, bolt.for_whom, now);
            play(world, tick, "zmb_avogadro_electrified", 2046, feet);
        }
    }
}

fn is_open(doing: Doing) -> bool {
    matches!(doing, Doing::Stands(_) | Doing::Ends(_) | Doing::Hangs(_))
}

fn hurt(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: u32,
    at: [f32; 3],
    hit: (ClientId, i32, plan::Hit),
    now: i32,
) {
    let (by, damage, how) = hit;
    let host = &mut z.host.avogadro;
    if matches!(host.doing, Doing::Leaves(_)) {
        return;
    }
    if how != plan::Hit::Knife {
        host.soaked += damage.clamp(0, SOAKS);
        if host.stabs > 0 && host.soaked >= SOAKS {
            host.soaked = 0;
            host.stabs -= 1;
            crate::creatures::look(world, id, looks(host.stabs));
        }
        return;
    }
    if !is_open(host.doing) {
        shocks(z, by, now - SHOCKS_MS * 3 / 4);
        return;
    }
    host.stabs += 1;
    let stabs = host.stabs;
    crate::creatures::look(world, id, looks(stabs));
    play(world, tick, "zmb_avogadro_pain", 2046, at);
    diag::info!(Sim, "zombies: the Avogadro is stabbed, {stabs} of {STABS}");
    if stabs >= STABS {
        leaves(world, tick, z, id, at, now);
        return;
    }
    if !matches!(host.doing, Doing::Hangs(_)) {
        let lasts = crate::creatures::does(world, id, CreatureAnim::Stumble, now);
        z.host.avogadro.doing = Doing::Hurts(now + lasts);
        z.host.avogadro.hops_ms = now + lasts;
    }
}

fn looks(stabs: u8) -> u8 {
    match stabs {
        0 => 0,
        1 | 2 => 1,
        _ => 2,
    }
}

fn acts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: u32, at: [f32; 3], now: i32) {
    match z.host.avogadro.doing {
        Doing::Leaves(until) => {
            if now >= until {
                crate::creatures::take_away(world, id);
                z.host.avogadro.here = None;
            }
            return;
        }
        Doing::Aims(whom, when) => {
            if now >= when {
                throws(world, tick, z, at, whom, now);
                let lasts = crate::creatures::does(world, id, CreatureAnim::Calm, now);
                z.host.avogadro.doing = Doing::Stands(now + lasts);
            }
            return;
        }
        Doing::Stands(until) => {
            if now >= until {
                let lasts = crate::creatures::does(world, id, CreatureAnim::Slam, now);
                z.host.avogadro.doing = Doing::Ends(now + lasts);
            }
            return;
        }
        Doing::Ends(until) | Doing::Hurts(until) => {
            if now >= until {
                z.host.avogadro.doing = Doing::Hunts;
                z.host.avogadro.throws_ms = now + THROW_RESTS_MS;
            }
            return;
        }
        Doing::Hangs(until) => {
            let Some((spot, yaw)) = bus::back(z) else {
                z.host.avogadro.doing = Doing::Hunts;
                return;
            };
            crate::creatures::hangs(world, id, spot, yaw, now);
            if now >= z.host.avogadro.shocks_ms {
                z.host.avogadro.shocks_ms = now + 1_333;
                crate::creatures::does(world, id, CreatureAnim::Attack, now);
                play(world, tick, "zmb_avogadro_attack", 2046, spot);
                bus::halts(z, now + HALTS_MS);
                for (who, _) in up_ones(world, z) {
                    if bus::is_aboard(z, who) {
                        shocks(z, who, now);
                    }
                }
            }
            if now >= until || bus::is_empty(z) {
                crate::creatures::unhangs(world, id);
                let (s, c) = yaw.to_radians().sin_cos();
                let off = [spot[0] - c * 90.0, spot[1] - s * 90.0, spot[2] - 10.0];
                let off = standing_room(world, off).unwrap_or(off);
                hops(world, tick, id, spot, off);
                z.host.avogadro.doing = Doing::Hunts;
                z.host.avogadro.rode_ms = now + STAYS_MS;
            }
            return;
        }
        Doing::Hunts => {}
    }
    let mut prey = up_ones(world, z);
    prey.sort_by(|a, b| dist2(a.1, at).total_cmp(&dist2(b.1, at)));
    let Some(&(whom, feet)) = prey.first() else {
        return;
    };
    let far = dist2(feet, at).sqrt();
    if far < LEFT_BEHIND {
        z.host.avogadro.alone_ms = now;
    } else if now - z.host.avogadro.alone_ms > STAYS_MS {
        leaves(world, tick, z, id, at, now);
        return;
    }
    // He does not stay to trade blows.
    let close = far < 160.0 && now >= z.host.avogadro.hops_ms + 1_000;
    if close {
        crate::creatures::leaves_off(world, id);
    }
    if crate::creatures::is_busy(world, id, now) {
        return;
    }
    if bus::is_aboard(z, whom)
        && now >= z.host.avogadro.rode_ms
        && far < BOARDS_WITHIN
        && let Some((spot, yaw)) = bus::back(z)
    {
        hops(world, tick, id, at, spot);
        crate::creatures::hangs(world, id, spot, yaw, now);
        z.host.avogadro.doing = Doing::Hangs(now + HANGS_MS);
        z.host.avogadro.shocks_ms = now;
        diag::info!(Sim, "zombies: the Avogadro is on the bus");
        return;
    }
    let sees = crate::creatures::clear_line(world, eye(at), eye(feet), 2.0);
    if sees && (THROWS[0]..THROWS[1]).contains(&far) && now >= z.host.avogadro.throws_ms {
        crate::creatures::faces(world, id, feet);
        crate::creatures::does(world, id, CreatureAnim::Reach, now);
        z.host.avogadro.doing = Doing::Aims(whom, now + LETS_GO_MS);
        return;
    }
    if now >= z.host.avogadro.hops_ms {
        z.host.avogadro.hops_ms = now + HOPS_EVERY_MS;
        if let Some(to) = hop_from(world, at, feet, sees) {
            hops(world, tick, id, at, to);
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.storms.is_empty() {
        return;
    }
    bolts_fly(world, tick, z, now);
    let struck = std::mem::take(&mut z.host.avogadro.struck);
    let Some(id) = z.host.avogadro.here else {
        // He stays in the reactor until somebody turns it on.
        if !z.view.power || z.view.phase != ZombiesPhase::Fight {
            return;
        }
        let round = z.view.round;
        let next = *z
            .host
            .avogadro
            .next_round
            .get_or_insert((round + 1).max(FIRST_ROUND));
        if round >= next && now >= z.host.avogadro.hums_ms {
            z.host.avogadro.hums_ms = now + 2_000;
            send(world, tick, z, None, now);
        }
        return;
    };
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        z.host.avogadro.here = None;
        return;
    };
    for hit in struck {
        hurt(world, tick, z, id, at, hit, now);
    }
    if now >= z.host.avogadro.hums_ms {
        z.host.avogadro.hums_ms = now + 3_000;
        play(world, tick, "zmb_avogadro_loop", 2046, at);
    }
    acts(world, tick, z, id, at, now);
}

//! Moon's astronaut: slow and hard to kill, it takes hold of someone, butts
//! them out of a perk and all but their last breath, and sends them elsewhere.

use super::*;
use crate::zombies_map::on_earth;

const TOUGH: i32 = 4;
const HOLD_REACH: f32 = 64.0;
const HOLD_APART: f32 = 40.0;
const SLIPS_AWAY: f32 = 59.0;
const AGAIN_MS: i32 = 2_000;
const BLAST_REACH: f32 = 400.0;
const PUSH: [f32; 2] = [100.0, 300.0];

#[derive(Clone, Copy, Debug)]
struct Hold {
    by: u32,
    whom: ClientId,
    butts_ms: i32,
    ends_ms: i32,
    done: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AstronautHost {
    next_round: Option<u16>,
    hold: Option<Hold>,
    again_ms: i32,
}

/// Brings it in, at `here` if that is given.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    here: Option<plan::Spot>,
    now: i32,
) -> bool {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else {
        return false;
    };
    let players: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let live = map.live_zones(&players, &z.view.open, z.view.power);
    let apart = |at: [f32; 3]| {
        players
            .iter()
            .map(|p| flat(*p, at))
            .fold(f32::MAX, f32::min)
    };
    let mut spots: Vec<plan::Spot> = post
        .astronaut
        .iter()
        .copied()
        .filter(|(at, _)| {
            map.zone_at([at[0], at[1], at[2] + 40.0])
                .is_some_and(|zone| live[zone])
                && apart(*at) > 200.0
        })
        .collect();
    spots.sort_by(|a, b| apart(a.0).total_cmp(&apart(b.0)));
    spots.truncate(3);
    if let Some(here) = here {
        spots = vec![here];
    }
    if spots.is_empty() {
        return false;
    }
    let (spot, yaw) = spots[world.combat_rng_mut().next_index(spots.len())];
    let origin = standing_room(world, spot).unwrap_or(spot);
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Astronaut,
            owner: NO_OWNER,
            origin,
            angles: [0.0, yaw],
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: plan::zombie_health(u32::from(z.view.round)) * TOUGH * players.len().max(1) as i32,
        gait: CreatureAnim::Walk,
        ..CreatureBody::default()
    };
    set_gait(&mut body);
    if crate::creatures::spawn(world, body).is_none() {
        return false;
    }
    effect(world, tick, "maps/zombie/fx_zombie_boss_spawn", origin);
    play(world, tick, "zmb_bolt", 2046, origin);
    diag::info!(Sim, "zombies: the astronaut comes in at {origin:?}");
    true
}

fn let_go(world: &mut FrameWorld, hold: &Hold) {
    world.carried.retain(|c| *c != hold.whom);
}

fn butt(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, hold: &Hold, from: [f32; 3]) {
    let map = Arc::clone(&z.map);
    let id = hold.whom;
    let worn: Vec<ZombiePerk> = ZombiePerk::ALL
        .into_iter()
        .filter(|p| z.has(id, *p))
        .collect();
    if !worn.is_empty() {
        let lost = worn[world.combat_rng_mut().next_index(worn.len())];
        if let Some(player) = z.player_mut(id) {
            player.perks &= !lost.bit();
        }
        wear_perks(world, z, id, false);
        diag::info!(
            Sim,
            "zombies: the astronaut takes {} from client {}",
            lost.title(),
            id.0
        );
    }
    let Some((at, health)) = world.player(id).map(|ps| (ps.origin, ps.health)) else {
        return;
    };
    if health > 1 {
        z.host.harm.push((id, health - 1, from));
    }
    let open = map.reachable(at, &z.view.open, z.view.power);
    let zone = |at: [f32; 3]| map.zone_at([at[0], at[1], at[2] + 40.0]);
    let spots: Vec<plan::Spot> = map
        .outpost
        .iter()
        .flat_map(|post| post.away.iter().copied())
        .filter(|s| zone(s.0).is_some_and(|there| open[there] && Some(there) != zone(at)))
        .collect();
    if !spots.is_empty() {
        effect(world, tick, "maps/zombie/fx_transporter_start", at);
        set_down(world, &[id], &spots);
        if let Some(there) = world.player(id).map(|ps| ps.origin) {
            play(world, tick, "zmb_gersh_teleporter_go_2d", 2046, there);
            diag::info!(Sim, "zombies: client {} ends up at {there:?}", id.0);
        }
    }
}

fn burst(world: &mut FrameWorld, tick: Tick, at: [f32; 3]) {
    effect(
        world,
        tick,
        "maps/zombie_moon/fx_moon_qbomb_explo_distort",
        [at[0], at[1], at[2] + 40.0],
    );
    play(world, tick, "evt_astro_zombie_explo", 2046, at);
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 40.0];
    for (id, feet) in world.players_on_foot() {
        let away = flat(feet, at).hypot(feet[2] - at[2]);
        if away > BLAST_REACH || !crate::creatures::clear_line(world, chest(at), chest(feet), 0.0) {
            continue;
        }
        let push = PUSH[0] + (PUSH[1] - PUSH[0]) * (1.0 - away / BLAST_REACH);
        let side = flat(feet, at).max(1.0);
        if let Some(ps) = world.player_mut(id) {
            ps.origin[2] += 1.0;
            ps.velocity = [
                (feet[0] - at[0]) / side * push,
                (feet[1] - at[1]) / side * push,
                push,
            ];
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.outpost.is_none() {
        return;
    }
    let body = world
        .creatures
        .list
        .iter()
        .find(|c| c.view.kind == CreatureKind::Astronaut)
        .map(|c| (c.view, c.alive()));
    if let Some(hold) = z.host.astronaut.hold {
        let astronaut = body.filter(|(view, alive)| *alive && view.id == hold.by);
        let held = world.players_on_foot().iter().any(|p| p.0 == hold.whom);
        let over = z.view.phase == ZombiesPhase::Over;
        match astronaut.filter(|_| held && !over) {
            Some((view, _)) if now < hold.ends_ms => {
                if !hold.done && now >= hold.butts_ms {
                    let_go(world, &hold);
                    butt(world, tick, z, &hold, view.origin);
                    if let Some(hold) = &mut z.host.astronaut.hold {
                        hold.done = true;
                    }
                }
            }
            _ => {
                let_go(world, &hold);
                z.host.astronaut.hold = None;
                z.host.astronaut.again_ms = now + AGAIN_MS;
            }
        }
    }
    let Some((view, alive)) = body else {
        come(world, tick, z, now);
        return;
    };
    if !alive {
        crate::creatures::take_away(world, view.id);
        burst(world, tick, view.origin);
        let round = z.view.round + 1 + world.combat_rng_mut().next_index(2) as u16;
        z.host.astronaut.next_round = Some(round);
        return;
    }
    if z.host.astronaut.hold.is_some()
        || now < z.host.astronaut.again_ms
        || z.view.phase == ZombiesPhase::Over
    {
        return;
    }
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 40.0];
    let near = world.players_on_foot().into_iter().find(|(id, at)| {
        flat(*at, view.origin) < HOLD_REACH
            && (at[2] - view.origin[2]).abs() < 50.0
            && !z.player(*id).is_some_and(|p| p.down)
            && crate::creatures::clear_line(world, chest(view.origin), chest(*at), 0.0)
    });
    let Some((whom, at)) = near else { return };
    let Some(clip) = crate::zombie_clips::clip(view.kind, CreatureAnim::Reach, 0, 0) else {
        return;
    };
    let apart = flat(at, view.origin).max(1.0);
    let hold = |i: usize| view.origin[i] + (at[i] - view.origin[i]) / apart * HOLD_APART;
    let to = [hold(0), hold(1), at[2]];
    let reach = crate::creatures::clear_line(world, chest(at), chest(to), 10.0);
    if reach && apart < SLIPS_AWAY + 10.0 {
        world.set_origin(whom, to);
    }
    if let Some(ps) = world.player_mut(whom) {
        ps.velocity = [0.0; 3];
    }
    world.carried.push(whom);
    if let Some(body) = world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.id == view.id)
    {
        body.play(CreatureAnim::Reach);
        body.busy_until_ms = now + clip.ms;
        body.strike_ms = None;
        body.strike_again_ms = None;
        body.lunge = 0.0;
    }
    diag::info!(Sim, "zombies: the astronaut has client {}", whom.0);
    z.host.astronaut.hold = Some(Hold {
        by: view.id,
        whom,
        butts_ms: now + clip.hits[1],
        ends_ms: now + clip.ms,
        done: false,
    });
}

fn come(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let players = world.players_on_foot();
    if z.view.phase != ZombiesPhase::Fight
        || z.host.dog_round
        || outpost::earthly(z)
        || players.is_empty()
        || players.iter().any(|p| on_earth(p.1))
    {
        return;
    }
    let next = match z.host.astronaut.next_round {
        Some(round) => round,
        None => {
            let round = z.view.round + world.combat_rng_mut().next_index(3) as u16;
            z.host.astronaut.next_round = Some(round);
            round
        }
    };
    let whole = plan::zombies_in_round(u32::from(z.view.round), players.len() as u32);
    if z.view.round >= next && z.host.to_spawn * 2 <= whole {
        send(world, tick, z, None, now);
    }
}

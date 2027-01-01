//! Buried's haunted house. One of the lady's ghosts comes for whoever walks
//! into it, takes 2000 points at a touch and fades when they leave. Every
//! few rounds walking in has all the round's dead turn into ghosts; the last
//! to go leaves a free perk behind.

use super::*;

const TAKES: i32 = 2_000;
/// From whoever has nothing left to take.
const HARMS: i32 = 25;
const TOUCH: f32 = 60.0;
const EVERY_MS: i32 = 2_000;
/// Held up by their cold hands.
const HELD_UP: f32 = 0.5;
const NEAR: f32 = 1_400.0;
const MOST: f32 = 1_600.0;
/// Between two of them for the same visitor.
const NEXT_MS: i32 = 1_500;
const STUCK_MS: i32 = 900;
const LEAVES_MS: i32 = 2_000;
const AT_ONCE_HERE: usize = 20;

#[derive(Clone, Copy, Debug)]
struct Ghost {
    id: u32,
    /// Came for one inside, not with a round of them.
    of_house: bool,
    drained_ms: i32,
    /// Where it was then, and whether it floats through what is in its way.
    was: ([f32; 3], i32),
    floats: bool,
    /// Nobody has been inside since.
    left_ms: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct HauntHost {
    here: Vec<Ghost>,
    struck: Vec<(u32, ClientId, i32)>,
    pub round: bool,
    rounds: u16,
    next_round: u16,
    health: f32,
    next_ms: i32,
    /// Where the dead stood who turn into them.
    turning: Vec<[f32; 3]>,
    /// Whom one of them has by the throat.
    held: Vec<ClientId>,
    last_at: [f32; 3],
}

fn is_here(z: &Zombies) -> bool {
    !z.map.second.haunts.is_empty()
}

pub(crate) fn struck(world: &mut FrameWorld, id: u32, by: ClientId, damage: i32) {
    if let Some(z) = world.zombies.as_mut() {
        z.host.haunt.struck.push((id, by, damage));
    }
}

/// How much slower they go.
pub(super) fn pace(z: &Zombies, id: ClientId) -> f32 {
    if z.host.haunt.held.contains(&id) {
        HELD_UP
    } else {
        1.0
    }
}

fn inside(z: &Zombies, at: [f32; 3]) -> bool {
    let zone = z.map.zone_at(at);
    zone.is_some_and(|zone| z.map.zones[zone].name == "zone_mansion")
}

fn appear(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: [f32; 3],
    of_house: bool,
    now: i32,
) {
    let origin = standing_room(world, at).unwrap_or(at);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Ghost,
            owner: NO_OWNER,
            origin,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: z.host.haunt.health.max(100.0) as i32,
        damage: 0,
        gait: CreatureAnim::Sprint,
        ..CreatureBody::default()
    };
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    crate::creatures::goes_by(world, id, CreatureAnim::Sprint);
    crate::creatures::does(world, id, CreatureAnim::Rise, now);
    effect(
        world,
        tick,
        "maps/zombie_buried/fx_buried_ghost_spawn",
        origin,
    );
    play(world, tick, "zmb_ai_ghost_apparate", 2046, origin);
    z.host.haunt.here.push(Ghost {
        id,
        of_house,
        drained_ms: 0,
        was: (origin, now + 2_000),
        floats: false,
        left_ms: None,
    });
}

/// A spot of the house out of their sight, but not far.
fn spot_for(world: &mut FrameWorld, z: &Zombies, feet: [f32; 3]) -> Option<[f32; 3]> {
    let eye = |p: [f32; 3]| [p[0], p[1], p[2] + 60.0];
    let spots: Vec<[f32; 3]> = z
        .map
        .second
        .haunts
        .iter()
        .copied()
        .filter(|at| {
            let far = dist2(*at, feet).sqrt();
            (200.0..NEAR).contains(&far)
                && !crate::creatures::clear_line(world, eye(feet), eye(*at), 0.0)
        })
        .collect();
    let n = spots.len();
    (n > 0).then(|| spots[world.combat_rng_mut().next_index(n)])
}

fn begins(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let host = &mut z.host.haunt;
    host.round = true;
    host.rounds += 1;
    host.health = match host.rounds {
        1 if z.view.round > 5 => 1_600.0 * f32::from(z.view.round) / 20.0,
        1 => 400.0,
        2 => host.health + 500.0,
        3 => host.health + 400.0,
        _ => MOST,
    }
    .min(MOST);
    let dead: Vec<(u32, [f32; 3])> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind == CreatureKind::Zombie)
        .map(|c| (c.view.id, c.view.origin))
        .collect();
    for (id, at) in &dead {
        crate::creatures::take_away(world, *id);
        effect(world, tick, "maps/zombie_buried/fx_buried_ghost_spawn", *at);
    }
    // The round goes on where it was once they are gone.
    z.host.to_spawn += dead.len() as u32;
    let mut turning: Vec<[f32; 3]> = dead.into_iter().map(|d| d.1).collect();
    turning.truncate(AT_ONCE_HERE);
    diag::info!(
        Sim,
        "zombies: {} of the dead turn into ghosts",
        turning.len()
    );
    z.host.haunt.turning = turning;
    z.host.haunt.next_ms = now + 500;
}

fn ends(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    z.host.haunt.round = false;
    let wait = 4 + world.combat_rng_mut().next_index(2) as u16;
    z.host.haunt.next_round = z.view.round + wait;
    let at = z.host.haunt.last_at;
    if at != [0.0; 3] {
        drop_power_up(world, tick, PowerUp::FreePerk, at);
    }
    diag::info!(Sim, "zombies: the ghosts are gone");
}

fn drain(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, at: [f32; 3]) {
    let took = z.player_mut(id).map_or(0, |p| {
        let took = p.points.min(TAKES);
        p.points -= took;
        took
    });
    if took > 0 {
        play(world, tick, "zmb_ai_ghost_money_drain", 2046, at);
    } else {
        z.host.harm.push((id, HARMS, at));
    }
}

/// One held up by a wall goes through it, until it sees whom it is after.
fn floats_on(
    world: &mut FrameWorld,
    ghost: &mut Ghost,
    at: [f32; 3],
    up: &[(ClientId, [f32; 3])],
    now: i32,
) {
    let near = up
        .iter()
        .map(|p| p.1)
        .min_by(|a, b| dist2(*a, at).total_cmp(&dist2(*b, at)));
    let Some(to) = near else {
        return;
    };
    if now - ghost.was.1 >= STUCK_MS {
        ghost.floats |= dist2(ghost.was.0, at) < 30.0 * 30.0 && dist2(at, to) > TOUCH * TOUCH;
        ghost.was = (at, now);
    }
    if !ghost.floats || crate::creatures::is_busy(world, ghost.id, now) {
        return;
    }
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 40.0];
    if (at[2] - to[2]).abs() < 24.0
        && crate::creatures::clear_line(world, chest(at), chest(to), 12.0)
    {
        ghost.floats = false;
        return;
    }
    let (step, _) = step_to(at, to, 100.0);
    crate::creatures::floats(world, ghost.id, step, now);
}

/// `by` of the way from one to the other, and whether that is all of it.
pub(super) fn step_to(from: [f32; 3], to: [f32; 3], by: f32) -> ([f32; 3], bool) {
    let far = dist2(from, to).sqrt();
    if far <= by {
        return (to, true);
    }
    let share = by / far;
    let at = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share);
    (at, false)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if !is_here(z) || z.view.phase == ZombiesPhase::Over {
        return;
    }
    let up: Vec<(ClientId, [f32; 3])> = world
        .players_on_foot()
        .into_iter()
        .filter(|p| z.player(p.0).is_some_and(|q| !q.down))
        .collect();
    let within: Vec<(ClientId, [f32; 3])> = up.iter().copied().filter(|p| inside(z, p.1)).collect();
    if !within.is_empty()
        && !z.host.haunt.round
        && z.view.phase == ZombiesPhase::Fight
        && !z.host.dog_round
        && z.view.round >= z.host.haunt.next_round
    {
        begins(world, tick, z, now);
    }
    if now >= z.host.haunt.next_ms {
        if let Some(at) = z.host.haunt.turning.pop() {
            z.host.haunt.next_ms = now + 150;
            appear(world, tick, z, at, false, now);
        } else if z.host.haunt.here.iter().filter(|g| g.of_house).count() < within.len().min(4) {
            z.host.haunt.next_ms = now + NEXT_MS;
            let who = world.combat_rng_mut().next_index(within.len());
            if let Some(at) = spot_for(world, z, within[who].1) {
                appear(world, tick, z, at, true, now);
            }
        }
    }
    for (id, by, damage) in std::mem::take(&mut z.host.haunt.struck) {
        let Some((at, _)) = crate::creatures::whole(world, id) else {
            continue;
        };
        let up = [at[0], at[1], at[2] + 45.0];
        effect(world, tick, "maps/zombie_buried/fx_buried_ghost_impact", up);
        let damage = if z.host.one_shot { i32::MAX } else { damage };
        if crate::creatures::wear_down(world, id, damage) > 0 {
            continue;
        }
        crate::creatures::falls(world, id, now);
        effect(world, tick, "maps/zombie_buried/fx_buried_ghost_death", up);
        play(world, tick, "zmb_ai_ghost_death", 2046, at);
        z.host.haunt.here.retain(|g| g.id != id);
        z.host.haunt.last_at = at;
        mined::fell(z, at, true);
        world.client_meta_mut(by).kills += 1;
        crate::item::find_grenade(world, by);
    }
    let before = std::mem::take(&mut z.host.haunt.held);
    let mut here = std::mem::take(&mut z.host.haunt.here);
    here.retain_mut(|ghost| {
        let Some((at, _)) = crate::creatures::whole(world, ghost.id) else {
            return false;
        };
        for (id, feet) in &up {
            if dist2(at, *feet) >= TOUCH * TOUCH {
                continue;
            }
            z.host.haunt.held.push(*id);
            if now - ghost.drained_ms >= EVERY_MS {
                ghost.drained_ms = now;
                drain(world, tick, z, *id, *feet);
            }
        }
        floats_on(world, ghost, at, &up, now);
        // With nobody left to haunt, those of the house fade.
        if !ghost.of_house || !within.is_empty() || z.host.haunt.round {
            ghost.left_ms = None;
            return true;
        }
        if now - *ghost.left_ms.get_or_insert(now) < LEAVES_MS {
            return true;
        }
        let mid = [at[0], at[1], at[2] + 45.0];
        effect(
            world,
            tick,
            "maps/zombie_buried/fx_buried_ghost_evaporation",
            mid,
        );
        play(world, tick, "zmb_ai_ghost_disapparate", 2046, at);
        crate::creatures::take_away(world, ghost.id);
        false
    });
    z.host.haunt.here = here;
    for (id, _) in &up {
        if before.contains(id) != z.host.haunt.held.contains(id) {
            wear_perks(world, z, *id, false);
        }
    }
    let host = &z.host.haunt;
    if host.round && host.here.is_empty() && host.turning.is_empty() && within.is_empty() {
        ends(world, tick, z);
    }
}

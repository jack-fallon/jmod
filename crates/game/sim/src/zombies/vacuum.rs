//! Living on the Moon: air and the space suits, the plates that throw one
//! across the dome, and how the dead walk where nothing weighs much.

use super::*;
use crate::zombies_map::on_earth;

/// How long one lasts without air, and with Juggernog.
const AIR_MS: i32 = 15_000;
const AIR_JUGGERNOG_MS: i32 = 17_000;
/// Between one gasp and the next, and how long each dims the eyes.
const GASPS: [(i32, i32); 8] = [
    (1_000, 200),
    (1_250, 250),
    (1_250, 250),
    (1_500, 500),
    (1_500, 500),
    (1_750, 750),
    (2_250, 750),
    (2_500, 1_000),
];
/// How far over the higher end a throw goes.
const ARC: f32 = 110.0;
const HEAVY: f32 = 800.0;

#[derive(Clone, Copy, Debug)]
struct Breath {
    id: ClientId,
    since_ms: i32,
    gasps: usize,
    next_ms: i32,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    id: ClientId,
    plate: usize,
    since_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct VacuumHost {
    /// Who has a suit; it goes on by itself where there is no air.
    suits: Vec<ClientId>,
    breaths: Vec<Breath>,
    pub dimmed: Vec<(ClientId, i32)>,
    steps: Vec<Step>,
    /// In the air by a plate, since when.
    flung: Vec<(ClientId, i32)>,
    /// Which way across the dome each is going.
    ways: Vec<(ClientId, String)>,
}

impl VacuumHost {
    pub fn no_suit(&mut self, id: ClientId) {
        self.suits.retain(|s| *s != id);
    }
}

pub(super) fn suit_offers(z: &Zombies, id: ClientId) -> impl Iterator<Item = [f32; 3]> + '_ {
    let bare = !z.host.vacuum.suits.contains(&id);
    z.map
        .outpost
        .iter()
        .filter(move |_| bare)
        .flat_map(|post| post.suits.iter().copied())
}

pub(super) fn put_on(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    // One or the other.
    if hacker::has(z, id) {
        hacker::drop(world, z);
    }
    if !z.host.vacuum.suits.contains(&id) {
        z.host.vacuum.suits.push(id);
    }
    if let Some(at) = world.player(id).map(|ps| ps.origin) {
        play(world, tick, "evt_gasmask_suit_on", 2046, at);
    }
    diag::info!(Sim, "zombies: client {} takes a space suit", id.0);
}

/// Whether a plate threw them: they land softly.
pub(super) fn lands_softly(z: &Zombies, id: ClientId) -> bool {
    z.host.vacuum.flung.iter().any(|f| f.0 == id)
}

/// A place one weighs little in has no air.
fn airless(world: &FrameWorld, id: ClientId) -> bool {
    world.light.iter().any(|l| l.0 == id)
}

fn breathe(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    players: &[(ClientId, [f32; 3])],
    now: i32,
) {
    let mut host = std::mem::take(&mut z.host.vacuum);
    host.suits.retain(|id| {
        world
            .client_meta(*id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
    });
    let gasping = |id: ClientId, host: &VacuumHost| {
        airless(world, id)
            && !host.suits.contains(&id)
            && !z.view.players.iter().any(|p| p.id == id && p.down)
    };
    let without: Vec<(ClientId, [f32; 3])> = players
        .iter()
        .copied()
        .filter(|p| gasping(p.0, &host))
        .collect();
    host.breaths.retain(|b| without.iter().any(|p| p.0 == b.id));
    for (id, at) in without {
        let index = host.breaths.iter().position(|b| b.id == id);
        let index = index.unwrap_or_else(|| {
            host.breaths.push(Breath {
                id,
                since_ms: now,
                gasps: 0,
                next_ms: now + GASPS[0].0,
            });
            host.breaths.len() - 1
        });
        let breath = &mut host.breaths[index];
        let lasts = if z.has(id, ZombiePerk::Juggernog) {
            AIR_JUGGERNOG_MS
        } else {
            AIR_MS
        };
        if now - breath.since_ms > lasts {
            play(world, tick, "evt_suffocate_whump", id.0 as i32, at);
            z.host.harm.push((id, 100_000, at));
            diag::info!(Sim, "zombies: client {} ran out of air", id.0);
            // Down, or dead: a new breath either way.
            breath.since_ms = now;
            breath.gasps = 0;
            breath.next_ms = now + GASPS[0].0;
        } else if now >= breath.next_ms && breath.gasps < GASPS.len() {
            play(world, tick, "evt_suffocate_whump", id.0 as i32, at);
            host.dimmed.push((id, now + GASPS[breath.gasps].1));
            breath.gasps += 1;
            breath.next_ms = GASPS
                .get(breath.gasps)
                .map_or(i32::MAX, |(gap, _)| now + gap);
        }
    }
    host.dimmed.retain(|d| now < d.1);
    for player in &mut z.view.players {
        player.suit = match (host.suits.contains(&player.id), airless(world, player.id)) {
            (false, false) => Suit::None,
            (false, true) => Suit::Needed,
            (true, false) => Suit::Off,
            (true, true) => Suit::On,
        };
    }
    z.host.vacuum = host;
}

/// The way to set off so as to come down at `to`.
pub(super) fn throw(from: [f32; 3], to: [f32; 3], weight: f32) -> [f32; 3] {
    let top = from[2].max(to[2]) + ARC;
    let rise = (2.0 * weight * (top - from[2])).sqrt();
    let flight = rise / weight + (2.0 * (top - to[2]) / weight).sqrt();
    [(to[0] - from[0]) / flight, (to[1] - from[1]) / flight, rise]
}

fn plates(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    players: &[(ClientId, [f32; 3])],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    let mut host = std::mem::take(&mut z.host.vacuum);
    let grounded = |world: &FrameWorld, id: ClientId| {
        world
            .player(id)
            .is_some_and(|ps| ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE)
    };
    host.flung
        .retain(|(id, since)| now - since < 300 || !grounded(world, *id));
    // One weight all the way, whatever they fly through.
    world
        .light
        .retain(|l| !host.flung.iter().any(|f| f.0 == l.0));
    if !z.view.power {
        z.host.vacuum = host;
        return;
    }
    let on = |id: ClientId, at: [f32; 3]| {
        post.flingers
            .iter()
            .position(|f| f.over.holds(at))
            .filter(|_| grounded(world, id))
            .map(|plate| (id, plate))
    };
    let here: Vec<(ClientId, usize)> = players.iter().filter_map(|(id, at)| on(*id, *at)).collect();
    host.steps.retain(|s| here.contains(&(s.id, s.plate)));
    for (id, plate) in here {
        let flinger = &post.flingers[plate];
        let mouth = flinger.over.brush.origin;
        let Some(step) = host.steps.iter().find(|s| s.id == id).copied() else {
            host.steps.push(Step {
                id,
                plate,
                since_ms: now,
            });
            let charge = if flinger.wait_ms < 1_000 {
                "evt_jump_pad_charge_short"
            } else {
                "evt_jump_pad_charge"
            };
            play(world, tick, charge, 2046, mouth);
            continue;
        };
        if now - step.since_ms < flinger.wait_ms {
            continue;
        }
        host.steps.retain(|s| s.id != id);
        if !flinger.way.is_empty() {
            host.ways.retain(|w| w.0 != id);
            host.ways.push((id, flinger.way.clone()));
        }
        let way = host.ways.iter().find(|w| w.0 == id).map(|w| w.1.as_str());
        let onward: Vec<[f32; 3]> = flinger
            .ends
            .iter()
            .filter(|(_, along)| way == Some(along.as_str()))
            .map(|e| e.0)
            .collect();
        let ends: Vec<[f32; 3]> = if onward.is_empty() {
            flinger.ends.iter().map(|e| e.0).collect()
        } else {
            onward
        };
        if ends.is_empty() {
            continue;
        }
        let to = ends[world.combat_rng_mut().next_index(ends.len())];
        if let Some(ps) = world.player_mut(id) {
            ps.velocity = throw(ps.origin, to, HEAVY);
            ps.origin[2] += 1.0;
            ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
        }
        host.flung.retain(|f| f.0 != id);
        host.flung.push((id, now));
        play(world, tick, "evt_jump_pad_launch", 2046, mouth);
        diag::info!(
            Sim,
            "zombies: plate {plate} throws client {} to {to:?}",
            id.0
        );
    }
    z.host.vacuum = host;
}

/// The dead bound along where things weigh little.
fn float(world: &mut FrameWorld, z: &Zombies) {
    use CreatureAnim as A;
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    for body in &mut world.creatures.list {
        if !body.alive() || body.view.kind != CreatureKind::Zombie || body.view.owner != NO_OWNER {
            continue;
        }
        let at = body.view.origin;
        let light = !on_earth(at)
            && (!z.view.power
                || map
                    .zone_at(at)
                    .is_some_and(|zone| post.light.contains(&zone) || z.host.diggers.breached.contains(&zone)));
        let gait = match (body.gait, light) {
            (A::Walk, true) => A::LightWalk,
            (A::Run, true) => A::LightRun,
            (A::Sprint, true) => A::LightSprint,
            (A::LightWalk, false) => A::Walk,
            (A::LightRun, false) => A::Run,
            (A::LightSprint, false) => A::Sprint,
            _ => continue,
        };
        body.gait = gait;
        set_gait(body);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.outpost.is_none() || z.view.phase == ZombiesPhase::Over {
        return;
    }
    let players = world.players_on_foot();
    breathe(world, tick, z, &players, now);
    plates(world, tick, z, &players, now);
    float(world, z);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_throw_comes_down_where_it_should() {
        let (from, to) = ([38.0, 5282.0, 72.0], [-616.0, 5944.0, 256.0]);
        for weight in [HEAVY, 136.0] {
            let v = throw(from, to, weight);
            let (a, b, c) = (-weight / 2.0, v[2], from[2] - to[2]);
            let t = (-b - (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
            assert!((from[0] + v[0] * t - to[0]).abs() < 0.5);
            assert!((from[1] + v[1] * t - to[1]).abs() < 0.5);
        }
    }
}

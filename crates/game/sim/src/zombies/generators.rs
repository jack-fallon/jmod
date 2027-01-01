//! Origins' generators. One pays, stays by it while it fills, and fights off
//! the crusaders who dig themselves out around it; then the machines around it
//! run. From the tenth round on they come back to put one out again.

use super::*;

/// Percent a second.
const FILLS: f32 = 10.0;
const FILLS_ALONE: f32 = 100.0 / 12.0;
const DRAINS: f32 = 5.0;
const BREAKS: f32 = 2.5;
const REACH: f32 = 220.0;
/// What each player adds to the price, and what those there get.
const COST: i32 = 200;
const REWARD: i32 = 100;
/// They start coming back in this round, for whoever holds this many.
const RAIDS_FROM: u16 = 10;
const RAIDS_OVER: usize = 4;

/// What `Creature::look` a crusader has.
pub const CRUSADER: u8 = 255;

/// One as everyone sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneratorView {
    /// Percent.
    pub full: u8,
    pub ours: bool,
    /// Filling, or losing what it had.
    pub busy: bool,
    pub falling: bool,
    pub raided: bool,
}

#[derive(Clone, Copy, Debug)]
struct Soldier {
    id: u32,
    /// Comes to put it out, and strikes it from there.
    slot: Option<usize>,
    at: [f32; 3],
    strikes: bool,
}

#[derive(Clone, Debug)]
struct Raid {
    target: usize,
    /// Where they dig themselves out.
    from: usize,
    to_come: usize,
    struck: bool,
    /// Any of them got to work at all.
    ever_struck: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct GeneratorHost {
    full: Vec<f32>,
    payer: Option<(ClientId, i32)>,
    soldiers: Vec<Soldier>,
    raid: Option<Raid>,
    next_raid: u16,
    next_ms: i32,
    hurry: bool,
}

pub(super) fn all_ours(z: &Zombies) -> bool {
    z.view.generators.iter().all(|g| g.ours)
}

/// Whether what the generator `index` feeds runs.
pub(super) fn feeds(z: &Zombies, index: Option<usize>) -> bool {
    index
        .and_then(|i| z.view.generators.get(i))
        .is_none_or(|g| g.ours)
}

pub(super) fn feeds_chest(z: &Zombies, chest: usize) -> bool {
    feeds(
        z,
        z.map
            .second
            .generators
            .iter()
            .position(|g| g.chest == Some(chest)),
    )
}

/// Those the round does not wait for.
pub(super) fn apart(z: &Zombies) -> usize {
    let host = &z.host.generators;
    if host.raid.is_some() {
        0
    } else {
        host.soldiers.len()
    }
}

pub(super) fn is_soldier(z: &Zombies, id: u32) -> bool {
    z.host.generators.soldiers.iter().any(|s| s.id == id)
}

pub(super) fn cost(z: &Zombies) -> i32 {
    COST * z.view.players.len().max(1) as i32
}

/// Those that can be started, and whether another is being fought for.
pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], usize)> {
    if z.view.generators.iter().any(|g| g.busy) {
        return Vec::new();
    }
    z.map
        .second
        .generators
        .iter()
        .enumerate()
        .filter(|(i, _)| !z.view.generators[*i].ours)
        .map(|(i, g)| ([g.origin[0], g.origin[1], g.origin[2] + 40.0], i))
        .collect()
}

pub(super) fn start(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    index: usize,
    now: i32,
) {
    let cost = cost(z);
    if z.view.generators.iter().any(|g| g.busy) || !pay(world, tick, z, id, cost) {
        return;
    }
    diag::info!(
        Sim,
        "zombies: client {} starts generator {}",
        id.0,
        index + 1
    );
    z.view.generators[index].busy = true;
    let host = &mut z.host.generators;
    host.payer = Some((id, cost));
    host.full[index] = 0.5;
    host.next_ms = now + 1_000;
    let at = z.map.second.generators[index].origin;
    play(world, tick, "zmb_capturezone_donut_start", 2046, at);
}

/// Testing: all of them run.
pub(super) fn take_all(z: &mut Zombies) {
    for view in &mut z.view.generators {
        *view = GeneratorView {
            full: 100,
            ours: true,
            ..GeneratorView::default()
        };
    }
    z.host.generators.full.fill(100.0);
}

/// Testing: they come for one next round.
pub(super) fn hurry(z: &mut Zombies) {
    z.host.generators.hurry = true;
}

/// A round begins: whether they come for one of them.
pub(super) fn round_starts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let round = z.view.round;
    let ours: Vec<usize> = (0..z.view.generators.len())
        .filter(|&i| z.view.generators[i].ours)
        .collect();
    let host = &mut z.host.generators;
    let due = round >= host.next_raid.max(RAIDS_FROM) && ours.len() >= RAIDS_OVER;
    if ours.is_empty()
        || host.raid.is_some()
        || z.view.generators.iter().any(|g| g.busy)
        || !(due || std::mem::take(&mut host.hurry))
    {
        return;
    }
    host.next_raid = round + 3 + world.combat_rng_mut().next_index(3) as u16;
    let target = ours[world.combat_rng_mut().next_index(ours.len())];
    host.raid = Some(Raid {
        target,
        from: target,
        to_come: if z.view.players.len() == 1 { 4 } else { 6 },
        struck: false,
        ever_struck: false,
    });
    host.next_ms = now + 3_000;
    diag::info!(Sim, "zombies: they come for generator {}", target + 1);
    let view = &mut z.view.generators[target];
    (view.busy, view.raided) = (true, true);
    let at = z.map.second.generators[target].origin;
    play(world, tick, "zmb_capturezone_generator_alarm", 2046, at);
}

/// One more digs himself out beside `from`.
fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    from: usize,
    slot: Option<usize>,
    now: i32,
) {
    let holes = &z.map.second.generators[from].holes;
    if holes.is_empty() {
        return;
    }
    let hole = holes[world.combat_rng_mut().next_index(holes.len())];
    let origin = standing_room(world, hole).unwrap_or(hole);
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Zombie,
            owner: NO_OWNER,
            origin,
            look: CRUSADER,
            ..Creature::default()
        },
        health: plan::zombie_health(u32::from(z.view.round)),
        damage: z.map.rules.zombie_damage(),
        gait: if slot.is_some() {
            CreatureAnim::Sprint
        } else {
            CreatureAnim::Run
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    set_gait_in(&mut body, true);
    body.play(CreatureAnim::Rise);
    body.busy_until_ms = now + RISE_MS;
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    play(world, tick, "zmb_vocals_capzomb_spawn", 2046, origin);
    effect(
        world,
        tick,
        "maps/zombie_tomb/fx_tomb_emergence_spawn",
        origin,
    );
    z.host.generators.soldiers.push(Soldier {
        id,
        slot,
        at: origin,
        strikes: false,
    });
}

/// What the soldiers do this tick; the place where the last of them fell.
fn command(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) -> Option<[f32; 3]> {
    let map = Arc::clone(&z.map);
    let mut soldiers = std::mem::take(&mut z.host.generators.soldiers);
    let target = z.host.generators.raid.as_ref().map(|r| r.target);
    let mut last = None;
    soldiers.retain_mut(|soldier| {
        let Some(body) = world
            .creatures
            .list
            .iter_mut()
            .find(|c| c.view.id == soldier.id && c.alive())
        else {
            last = Some(soldier.at);
            return false;
        };
        soldier.at = body.view.origin;
        soldier.strikes = false;
        let (Some(slot), Some(target)) = (soldier.slot, target) else {
            return true;
        };
        let generator = &map.second.generators[target];
        let stand = generator.stand(slot);
        body.heads_for = Some(stand);
        let apart = flat(stand, soldier.at);
        let close = flat(generator.origin, soldier.at) < 260.0;
        if now < body.busy_until_ms {
            soldier.strikes = body.view.anim == CreatureAnim::Attack;
        } else if apart < 50.0 || (close && body.stuck > 10) {
            let to = [
                generator.origin[0] - soldier.at[0],
                generator.origin[1] - soldier.at[1],
            ];
            body.view.angles[1] = to[1].atan2(to[0]).to_degrees();
            body.play(CreatureAnim::Attack);
            body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
            body.busy_until_ms = now + 1_200;
            body.strike_ms = None;
            soldier.strikes = true;
            let view = body.view;
            attack_sound(world, tick, &view);
        }
        true
    });
    let empty = soldiers.is_empty();
    z.host.generators.soldiers = soldiers;
    last.filter(|_| empty)
}

/// They crumble once there is nothing left to fight for.
fn dismiss(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let gone: Vec<u32> = std::mem::take(&mut z.host.generators.soldiers)
        .iter()
        .map(|s| s.id)
        .collect();
    crate::creatures::kill_where(world, tick, now, |c| gone.contains(&c.id));
}

/// Whom it takes for `index` to fill: those on their feet beside it.
fn beside(world: &FrameWorld, z: &Zombies, index: usize) -> Vec<ClientId> {
    let at = z.map.second.generators[index].origin;
    world
        .players_on_foot()
        .iter()
        .filter(|(_, own)| flat(*own, at) < REACH && own[2] > at[2] - 20.0)
        .map(|(id, _)| *id)
        .collect()
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let count = z.map.second.generators.len();
    if count == 0 || z.view.phase == ZombiesPhase::Over {
        return;
    }
    z.view.generators.resize(count, GeneratorView::default());
    z.host.generators.full.resize(count, 0.0);
    let last = command(world, tick, z, now);
    let Some(index) = z.view.generators.iter().position(|g| g.busy) else {
        return;
    };
    let origin = z.map.second.generators[index].origin;
    let there = beside(world, z, index);
    let working = z.host.generators.soldiers.iter().any(|s| s.strikes);
    let sent = z.host.generators.soldiers.len();
    let mut wants: Option<(usize, Option<usize>)> = None;
    let mut over = false;
    let mut spoils = false;
    let rate = if let Some(raid) = &mut z.host.generators.raid {
        if raid.to_come > 0 {
            wants = Some((raid.from, Some(raid.to_come - 1)));
        }
        over = raid.to_come == 0 && sent == 0;
        spoils = over && raid.ever_struck && last.is_some();
        raid.struck |= working;
        raid.ever_struck |= working;
        match (working, raid.struck) {
            (true, _) => -BREAKS,
            (false, true) => FILLS,
            _ => 0.0,
        }
    } else {
        if sent < 4 {
            wants = Some((index, None));
        }
        match (there.len(), z.view.players.len()) {
            (0, _) => -DRAINS,
            (_, 0 | 1) => FILLS_ALONE,
            (here, all) => FILLS * here as f32 / all as f32,
        }
    };
    if let Some((from, slot)) = wants
        && now >= z.host.generators.next_ms
    {
        z.host.generators.next_ms = now + 500;
        if let Some(raid) = &mut z.host.generators.raid {
            raid.to_come -= 1;
        }
        send(world, tick, z, from, slot, now);
    }
    if spoils && let Some(at) = last {
        drop_power_up(world, tick, PowerUp::MaxAmmo, at);
    }
    let full = &mut z.host.generators.full[index];
    *full = (*full + rate * 0.05).clamp(0.0, 100.0);
    let full = *full;
    let view = &mut z.view.generators[index];
    view.full = full.round() as u8;
    view.falling = rate < 0.0;
    let raided = view.raided;
    if full <= 0.0 {
        *view = GeneratorView::default();
        diag::info!(Sim, "zombies: generator {} is out", index + 1);
        play(world, tick, "zmb_capturezone_donut_stop", 2046, origin);
        if raided {
            next_target(z, index);
        }
    } else if full >= 100.0 && (!raided || over) {
        *view = GeneratorView {
            full: 100,
            ours: true,
            ..GeneratorView::default()
        };
        play(world, tick, "zmb_capturezone_success", 2046, origin);
        effect(
            world,
            tick,
            "maps/zombie_tomb/fx_tomb_capture_complete",
            origin,
        );
        diag::info!(Sim, "zombies: generator {} runs", index + 1);
        if !raided {
            for id in &there {
                award(world, *id, REWARD);
                boxes::captured(z, *id);
                let paid = z.host.generators.payer.filter(|p| p.0 == *id);
                let points = REWARD * z.doubled(now) + paid.map_or(0, |p| p.1);
                if let Some(player) = z.player_mut(*id) {
                    player.points += points;
                }
            }
        }
        z.host.generators.raid = None;
    }
    if !z.view.generators.iter().any(|g| g.busy) {
        z.host.generators.raid = None;
        dismiss(world, tick, z, now);
    }
}

/// One is out: on to the nearest that still runs.
fn next_target(z: &mut Zombies, lost: usize) {
    let map = Arc::clone(&z.map);
    let at = |i: usize| map.second.generators[i].origin;
    let next = (0..z.view.generators.len())
        .filter(|&i| z.view.generators[i].ours)
        .min_by(|a, b| dist2(at(*a), at(lost)).total_cmp(&dist2(at(*b), at(lost))));
    let Some(next) = next else {
        return;
    };
    if let Some(raid) = &mut z.host.generators.raid {
        (raid.target, raid.struck) = (next, false);
        let view = &mut z.view.generators[next];
        (view.busy, view.raided) = (true, true);
        diag::info!(Sim, "zombies: on to generator {}", next + 1);
    }
}

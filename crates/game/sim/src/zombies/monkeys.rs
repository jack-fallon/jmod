//! Ascension's monkey rounds and Shangri-La's thief.

use super::*;

/// Which of the kind steals, by `Creature::look`.
const THIEF: u8 = 1;
const IN_A_PACK: usize = 3;
const DAMAGE: i32 = 40;
const MACHINE: i32 = 100;
/// What a blow does to a machine with nobody about, and with somebody.
const BLOWS: [i32; 2] = [1, 8];
/// From the first sound of a capsule until it lands, and then until the
/// monkey climbs out.
const FALLS_MS: i32 = 2_500;
const FALL_MS: i32 = 600;
const CLIMBS_OUT_MS: i32 = 2_000;
const FALLS_FROM: f32 = 2_000.0;
const CAPSULE_MS: i32 = 9_000;
const POUND_NEAR: f32 = 96.0;
const POUND_REACH: f32 = 280.0;
const THIEF_FROM: f32 = 700.0;
const THIEF_MS: i32 = 60_000;
/// How often what the thief holds turns into something else.
const TURNS_MS: i32 = 1_000;

#[derive(Clone, Copy, Debug)]
struct Capsule {
    at: [f32; 3],
    lands_ms: i32,
    fell: bool,
}

#[derive(Clone, Copy, Debug)]
struct Raider {
    id: u32,
    /// The machine it is after and where it stands before it.
    raid: Option<(usize, usize)>,
    full: i32,
    pound_ms: i32,
    lands_ms: Option<i32>,
}

#[derive(Clone, Copy, Debug)]
struct Thief {
    id: u32,
    drop: u32,
    holds: bool,
    leaves_ms: i32,
    turns_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MonkeyHost {
    next_round: u16,
    rounds: u16,
    sent: usize,
    /// Under way now.
    pub round: bool,
    capsules: Vec<Capsule>,
    raiders: Vec<Raider>,
    /// How much of each machine is left.
    machines: Vec<i32>,
    /// No machine has been touched this round.
    untouched: bool,
    last_fell: [f32; 3],
    thief: Option<Thief>,
}

fn find<'a>(world: &'a mut FrameWorld<'_>, id: u32) -> Option<&'a mut CreatureBody> {
    world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.id == id && c.alive())
}

pub(super) fn is_thief(c: &Creature) -> bool {
    c.kind == CreatureKind::Monkey && c.look == THIEF
}

/// Still to climb out of their capsules.
pub(super) fn coming(z: &Zombies) -> usize {
    z.host.monkey.capsules.len()
}

/// Whether the round about to start is theirs; how many come then.
pub(super) fn takes_round(world: &mut FrameWorld, z: &mut Zombies) -> Option<u32> {
    let raids = z.map.monkeys.as_ref().is_some_and(|m| m.raid());
    let round = z.view.round;
    let host = &mut z.host.monkey;
    host.round = false;
    let owned = z.view.players.iter().any(|p| p.perks != 0);
    if !raids || !z.view.power || !owned {
        return None;
    }
    if host.next_round == 0 {
        host.next_round = round + world.combat_rng_mut().next_index(3) as u16;
    }
    if round < host.next_round {
        return None;
    }
    host.next_round = round + 4 + world.combat_rng_mut().next_index(2) as u16;
    host.rounds += 1;
    host.round = true;
    host.sent = 0;
    host.untouched = true;
    host.raiders.clear();
    host.machines = vec![MACHINE; z.map.perks.len()];
    let players = z.view.players.len().max(1);
    let before = usize::from(host.rounds);
    let packs = if players > before {
        players + before
    } else {
        players * 2
    };
    Some((packs * IN_A_PACK) as u32)
}

/// Testing: they come next round.
pub(super) fn hurry(z: &mut Zombies) {
    z.host.monkey.next_round = z.view.round + 1;
}

/// Sends the next capsule down; how long until another may come.
pub(super) fn send(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) -> Option<i32> {
    let map = Arc::clone(&z.map);
    let lands = &map.monkeys.as_ref()?.lands;
    let players: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let live = map.live_zones(&players, &z.view.open, z.view.power);
    let mut near: Vec<[f32; 3]> = lands
        .iter()
        .filter(|(_, zone)| zone.is_some_and(|zone| live[zone]))
        .map(|l| l.0)
        .collect();
    if near.is_empty() {
        let apart = |at: [f32; 3]| {
            players
                .iter()
                .map(|p| dist2(*p, at))
                .fold(f32::MAX, f32::min)
        };
        let open = map.reachable(players.first().copied()?, &z.view.open, z.view.power);
        near = lands
            .iter()
            .filter(|(_, zone)| zone.is_none_or(|zone| open[zone]))
            .map(|l| l.0)
            .min_by(|a, b| apart(*a).total_cmp(&apart(*b)))
            .into_iter()
            .collect();
    }
    if near.is_empty() {
        return None;
    }
    let at = near[world.combat_rng_mut().next_index(near.len())];
    z.host.monkey.capsules.push(Capsule {
        at,
        lands_ms: now + FALLS_MS + FALL_MS,
        fell: false,
    });
    play(world, tick, "zmb_ape_intro_whoosh", 2046, at);
    let host = &mut z.host.monkey;
    host.sent += 1;
    let rolled = world.combat_rng_mut().next_index(2_200) as i32;
    Some(if host.sent.is_multiple_of(IN_A_PACK) {
        3_200 + rolled / 2
    } else {
        2_200 + rolled
    })
}

/// What the capsule at `body` does this tick, shown as a power-up is.
pub(super) fn fall(world: &mut FrameWorld, body: &CreatureBody, now: i32) {
    let left = (body.started_ms + FALL_MS - now).max(0) as f32 / FALL_MS as f32;
    let sinks = (now - body.expires_at_ms + 500).max(0) as f32 / 500.0;
    let floor = body.heads_for.unwrap_or(body.view.origin);
    let up = FALLS_FROM * left - 100.0 * sinks;
    if let Some(own) = find(world, body.view.id) {
        own.view.origin = [floor[0], floor[1], floor[2] + up];
    }
}

fn drop_capsule(world: &mut FrameWorld, at: [f32; 3], now: i32) {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: [at[0], at[1], at[2] + FALLS_FROM],
            look: CAPSULE as u8,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: now + CAPSULE_MS,
        heads_for: Some(at),
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body);
}

fn hatch(
    world: &mut FrameWorld,
    z: &mut Zombies,
    at: [f32; 3],
    thief: bool,
    now: i32,
) -> Option<u32> {
    let round = plan::zombie_health(u32::from(z.view.round));
    let health = if thief {
        plan::zombie_health(1)
    } else {
        (round * i32::from(z.host.monkey.rounds.min(4)) / 4).clamp(1, 1_600)
    };
    let origin = standing_room(world, at).unwrap_or(at);
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Monkey,
            owner: NO_OWNER,
            origin,
            look: if thief { THIEF } else { 0 },
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health,
        damage: if thief { 10 } else { DAMAGE },
        gait: CreatureAnim::Run,
        ..CreatureBody::default()
    };
    set_gait(&mut body);
    crate::creatures::spawn(world, body)
}

/// The machine most worth taking: one somebody has drunk from, not yet empty
/// and where somebody can get to it.
fn pick(world: &FrameWorld, z: &Zombies) -> Option<usize> {
    let monkeys = z.map.monkeys.as_ref()?;
    let here = world.players_on_foot().first()?.1;
    let open = z.map.reachable(here, &z.view.open, z.view.power);
    (0..z.map.perks.len())
        .filter(|&i| {
            let machine = &z.map.perks[i];
            z.view
                .players
                .iter()
                .any(|p| p.perks & machine.perk.bit() != 0)
                && z.host.monkey.machines.get(i).is_some_and(|left| *left > 0)
                && z.map.zone_at(machine.origin).is_none_or(|zone| open[zone])
                && spots(monkeys, machine.perk).is_some()
        })
        .max_by_key(|&i| MACHINE - z.host.monkey.machines[i])
}

fn spots(monkeys: &plan::Monkeys, perk: ZombiePerk) -> Option<&[plan::Spot]> {
    monkeys
        .raids
        .iter()
        .find(|r| r.perk == Some(perk) && !r.spots.is_empty())
        .map(|r| r.spots.as_slice())
}

/// The machine gives out: everyone loses what they drank from it.
fn take_perk(world: &mut FrameWorld, z: &mut Zombies, machine: usize) {
    let perk = z.map.perks[machine].perk;
    diag::info!(Sim, "zombies: monkeys take {}", perk.title());
    let ids: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
    for id in ids {
        if let Some(player) = z.player_mut(id) {
            player.perks &= !perk.bit();
        }
        if perk == ZombiePerk::QuickRevive
            && let Some(host) = z.host_mut(id)
        {
            host.self_revive = false;
        }
        wear_perks(world, z, id, false);
    }
}

fn act(world: &mut FrameWorld, id: u32, anim: CreatureAnim, now: i32) -> [i32; 2] {
    let Some(body) = find(world, id) else {
        return [0; 2];
    };
    body.view.anim = anim;
    body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
    let v = body.view;
    let (ms, hit) = crate::zombie_clips::clip(v.kind, anim, v.look, v.anim_seq)
        .map_or((0, 0), |c| (c.ms, c.hits[0]));
    body.busy_until_ms = now + ms;
    body.strike_ms = None;
    body.strike_again_ms = None;
    body.lunge = 0.0;
    [ms, hit]
}

/// Both fists on the ground: whoever stands near is hurt and dazed.
fn pound(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    effect(world, tick, "maps/zombie/fx_zmb_monkey_ground_hit", at);
    play(world, tick, "zmb_monkey_groundpound", 2046, at);
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 40.0];
    for (id, feet) in world.players_on_foot() {
        let Some(ps) = world.player(id) else { continue };
        let grounded = ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE;
        let half = ps.max_health / 2;
        if dist2(feet, at) < POUND_REACH * POUND_REACH
            && grounded
            && crate::creatures::clear_line(world, chest(at), chest(feet), 0.0)
        {
            z.host.harm.push((id, half, at));
            z.host.special.blurred.retain(|b| b.0 != id);
            z.host.special.blurred.push((id, now + 1_500));
        }
    }
}

fn raid(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    raider: &mut Raider,
    now: i32,
) -> bool {
    let map = Arc::clone(&z.map);
    let Some(monkeys) = &map.monkeys else {
        return false;
    };
    let Some(body) = find(world, raider.id) else {
        return false;
    };
    let (at, health, busy, stuck) = (
        body.view.origin,
        body.health,
        now < body.busy_until_ms,
        body.stuck,
    );
    z.host.monkey.last_fell = at;
    if let Some(lands) = raider.lands_ms
        && now >= lands
    {
        raider.lands_ms = None;
        pound(world, tick, z, at, now);
    }
    if health < raider.full
        && let Some(body) = find(world, raider.id)
        && body.gait != CreatureAnim::Sprint
    {
        body.gait = CreatureAnim::Sprint;
        set_gait(body);
    }
    // Hurt enough, it forgets the machine and goes for whoever did it.
    let angry = health * 4 <= raider.full * 3;
    let done = raider
        .raid
        .is_some_and(|(m, _)| z.host.monkey.machines[m] <= 0);
    if angry || done {
        raider.raid = None;
    }
    if raider.raid.is_none() && !angry {
        raider.raid = pick(world, z).map(|m| (m, raider.id as usize % IN_A_PACK));
    }
    let place = raider.raid.and_then(|(m, slot)| {
        let spots = spots(monkeys, map.perks[m].perk)?;
        Some((m, spots[slot % spots.len()]))
    });
    if let Some(body) = find(world, raider.id) {
        body.heads_for = place.map(|p| p.1.0);
    }
    if busy {
        return true;
    }
    if let Some((machine, (spot, yaw))) = place {
        let apart = flat(at, spot);
        if apart < 26.0 || (stuck > 10 && apart < 90.0) {
            let near = world
                .players_on_foot()
                .iter()
                .any(|p| dist2(p.1, at) < 600.0 * 600.0);
            let blow = BLOWS[usize::from(near || health < raider.full)];
            z.host.monkey.untouched = false;
            z.host.monkey.machines[machine] -= blow;
            if let Some(body) = find(world, raider.id) {
                body.view.origin = [spot[0], spot[1], at[2]];
                body.view.angles[1] = yaw;
            }
            act(world, raider.id, CreatureAnim::Reach, now);
            play(world, tick, "zmb_monkey_attack_machine", 2046, spot);
            if z.host.monkey.machines[machine] <= 0 {
                take_perk(world, z, machine);
            }
        }
        return true;
    }
    let close = world
        .players_on_foot()
        .iter()
        .any(|p| dist2(p.1, at) < POUND_NEAR * POUND_NEAR);
    if close && now >= raider.pound_ms {
        raider.pound_ms = now + 4_500 + world.combat_rng_mut().next_index(2_000) as i32;
        let [_, hit] = act(world, raider.id, CreatureAnim::Slam, now);
        raider.lands_ms = Some(now + hit);
        play(world, tick, "zmb_monkey_jump", 2046, at);
    }
    true
}

/// A power-up fell: on Shangri-La somebody else wants it too.
pub(super) fn tempt(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    drop: u32,
    at: [f32; 3],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    if map.monkeys.as_ref().is_none_or(|m| m.raid()) || z.host.monkey.thief.is_some() {
        return;
    }
    let open = map.reachable(at, &z.view.open, z.view.power);
    let from = map
        .windows
        .iter()
        .map(|w| w.inside)
        .filter(|w| map.zone_at(*w).is_some_and(|zone| open[zone]))
        .filter(|w| flat(*w, at) > THIEF_FROM)
        .min_by(|a, b| flat(*a, at).total_cmp(&flat(*b, at)));
    let Some(from) = from else { return };
    let Some(id) = hatch(world, z, from, true, now) else {
        return;
    };
    if let Some(body) = find(world, id) {
        body.heads_for = Some([at[0], at[1], at[2] - 40.0]);
        body.gait = CreatureAnim::Sprint;
        set_gait(body);
    }
    effect(world, tick, "maps/zombie/fx_zmb_monkey_death", from);
    play(world, tick, "zmb_stealer_spawn", 2046, from);
    diag::info!(
        Sim,
        "zombies: a thief comes from {from:?} for what lies at {at:?}"
    );
    z.host.monkey.thief = Some(Thief {
        id,
        drop,
        holds: false,
        leaves_ms: now + THIEF_MS,
        turns_ms: 0,
    });
}

/// The furthest way out that leads somewhere.
fn way_out(world: &FrameWorld, z: &Zombies, at: [f32; 3]) -> Option<[f32; 3]> {
    let open = z.map.reachable(at, &z.view.open, z.view.power);
    z.map
        .windows
        .iter()
        .map(|w| w.inside)
        .filter(|w| z.map.zone_at(*w).is_some_and(|zone| open[zone]))
        .max_by(|a, b| flat(*a, at).total_cmp(&flat(*b, at)))
        .map(|w| standing_room(world, w).unwrap_or(w))
}

fn steal(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    mut thief: Thief,
    now: i32,
) -> Option<Thief> {
    let loot = find(world, thief.drop).map(|c| c.view.origin);
    let me = find(world, thief.id).map(|c| (c.view.origin, c.heads_for, c.stuck));
    let Some((at, goal, stuck)) = me else {
        // Shot: it lets go.
        let mut fell = z.host.monkey.last_fell;
        fell[2] += 40.0;
        if let Some(loot) = find(world, thief.drop) {
            loot.heads_for = None;
            if thief.holds {
                loot.view.origin = fell;
            }
            loot.expires_at_ms = now + DROP_MS;
        }
        effect(world, tick, "maps/zombie/fx_zmb_monkey_death", fell);
        play(world, tick, "zmb_stealer_death", 2046, fell);
        diag::info!(
            Sim,
            "zombies: the thief is shot{}",
            if thief.holds { " and lets go" } else { "" }
        );
        return None;
    };
    z.host.monkey.last_fell = at;
    let there =
        goal.is_none_or(|goal| flat(goal, at) < 30.0 || (stuck > 10 && flat(goal, at) < 100.0));
    let gone = if thief.holds { there } else { loot.is_none() } || now >= thief.leaves_ms;
    if gone {
        crate::creatures::take_away(world, thief.id);
        effect(world, tick, "maps/zombie/fx_zmb_monkey_death", at);
        if thief.holds {
            crate::creatures::take_away(world, thief.drop);
            diag::info!(Sim, "zombies: the thief gets away");
        }
        return None;
    }
    if !thief.holds && loot.is_some_and(|loot| flat(loot, at) < 40.0) {
        thief.holds = true;
        thief.leaves_ms = now + THIEF_MS;
        let out = way_out(world, z, at);
        if let Some(body) = find(world, thief.id) {
            body.heads_for = out.or(Some(at));
        }
        diag::info!(Sim, "zombies: the thief has it and runs for {out:?}");
        if let Some(id) = z.view.players.first().map(|p| p.id) {
            say(world, tick, id, "thief_steal", 100);
        }
    }
    if thief.holds {
        let turn = now >= thief.turns_ms;
        if turn {
            thief.turns_ms = now + TURNS_MS;
            play(world, tick, "zmb_stealer_stolen", 2046, at);
        }
        if let Some(loot) = find(world, thief.drop) {
            // Marked as somebody's, it is not for taking.
            loot.heads_for = Some(at);
            loot.view.origin = [at[0], at[1], at[2] + 50.0];
            loot.expires_at_ms = now + DROP_MS;
            if turn {
                loot.view.look = (loot.view.look + 1) % PowerUp::COMMON.len() as u8;
            }
        }
    }
    Some(thief)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.monkeys.is_none() {
        return;
    }
    let mut capsules = std::mem::take(&mut z.host.monkey.capsules);
    capsules.retain_mut(|c| {
        if !c.fell && now >= c.lands_ms - FALL_MS {
            c.fell = true;
            drop_capsule(world, c.at, now);
            play(world, tick, "zmb_ape_intro_sonicboom_rear", 2046, c.at);
        }
        if (c.lands_ms..c.lands_ms + crate::MATCH_TICK_MS as i32).contains(&now) {
            effect(world, tick, "maps/zombie/fx_zombie_ape_spawn_dust", c.at);
            play(world, tick, "zmb_ape_intro_land", 2046, c.at);
        }
        if now < c.lands_ms + CLIMBS_OUT_MS {
            return true;
        }
        if let Some(id) = hatch(world, z, c.at, false, now) {
            let full = find(world, id).map_or(1, |b| b.health);
            z.host.monkey.raiders.push(Raider {
                id,
                raid: None,
                full,
                pound_ms: now + 3_000,
                lands_ms: None,
            });
        }
        false
    });
    z.host.monkey.capsules = capsules;
    let mut raiders = std::mem::take(&mut z.host.monkey.raiders);
    let had = !raiders.is_empty();
    raiders.retain_mut(|r| raid(world, tick, z, r, now));
    let last =
        had && raiders.is_empty() && z.host.monkey.capsules.is_empty() && z.host.to_spawn == 0;
    z.host.monkey.raiders = raiders;
    if last && z.host.monkey.round {
        let at = z.host.monkey.last_fell;
        drop_power_up(world, tick, PowerUp::MaxAmmo, at);
        if z.host.monkey.untouched {
            drop_power_up(world, tick, PowerUp::FreePerk, [at[0] + 32.0, at[1], at[2]]);
        }
    }
    if let Some(thief) = z.host.monkey.thief.take() {
        z.host.monkey.thief = steal(world, tick, z, thief, now);
    } else if let Some((id, at)) = world.creatures.fallen.take() {
        tempt(world, tick, z, id, at, now);
    }
}

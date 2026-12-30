//! Five's thief: once in a few rounds he comes alone, takes the gun out of
//! everyone's hands in turn, and makes off through the portals. Whoever fells
//! him first gets it all back, and a sale besides.

use super::*;
use crate::zombies_map::PACK_ZONE;

const REACH: f32 = 64.0;
/// He sees someone this near and in front of him, after this long.
const SEES: f32 = 900.0;
const SEES_COS: f32 = 0.77;
const SEES_MS: i32 = 500;
/// He runs this long before he sprints.
const SPRINTS_MS: i32 = 5_000;
/// This share of his health gone has him sprint as well.
const HURT_SHARE: f32 = 0.15;
const MOST_HEALTH: i32 = 60_000;
/// What he has left at most once he makes off, against four.
const LEAVES_HEALTH: i32 = 15_000;
/// So much damage slows a fleeing thief by a step.
const SLOWS: i32 = 2_000;
/// Longer than this he does not look for a way to anyone.
const PATIENCE_MS: i32 = 40_000;
const QUIET_MS: i32 = 6_000;
const ALARM_MS: i32 = 7_000;
/// How long the alarm's sound lasts before it starts over.
const ALARM_EVERY_MS: i32 = 4_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Doing {
    #[default]
    Stalks,
    /// Since then.
    Chases(i32),
    Sprints,
    /// Has the gun at one time, is off with its owner at the other.
    Grabs(i32, i32),
    /// Which way out he runs to next.
    Leaves(usize),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ThiefHost {
    next_round: Option<u16>,
    pub round: bool,
    id: Option<u32>,
    victims: Vec<ClientId>,
    loot: Vec<(ClientId, u32)>,
    doing: Doing,
    whole: i32,
    /// He has someone before him since.
    sees_ms: Option<i32>,
    since_ms: i32,
    /// Close to a portal since.
    near_ms: Option<i32>,
    slowed_at: i32,
    slowed: u8,
    alarm_ms: i32,
    robbed: bool,
}

/// Whether the round about to start is his alone.
pub(super) fn takes_round(world: &mut FrameWorld, z: &mut Zombies) -> bool {
    z.host.thief.round = false;
    if z.map.gateways.as_ref().is_none_or(|g| g.thief.is_none()) || !z.view.power {
        return false;
    }
    let round = z.view.round;
    let rng = world.combat_rng_mut();
    let next = *z
        .host
        .thief
        .next_round
        .get_or_insert_with(|| round + rng.next_index(3) as u16);
    if round < next {
        return false;
    }
    z.host.thief = ThiefHost {
        next_round: Some(round + 4 + rng.next_index(2) as u16),
        round: true,
        ..ThiefHost::default()
    };
    true
}

pub(super) const fn quiet_ms() -> i32 {
    QUIET_MS
}

/// Testing: he comes next round.
pub(super) fn hurry(z: &mut Zombies) {
    z.host.thief.next_round = Some(z.view.round + 1);
}

fn find<'a>(world: &'a mut FrameWorld<'_>, id: u32) -> Option<&'a mut CreatureBody> {
    world.creatures.list.iter_mut().find(|c| c.view.id == id)
}

/// Lets him in.
pub(super) fn send(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) -> bool {
    let map = Arc::clone(&z.map);
    let Some(way) = map.gateways.as_ref().and_then(|g| g.thief.as_ref()) else {
        return false;
    };
    let mut victims: Vec<ClientId> = world.players_on_foot().iter().map(|p| p.0).collect();
    if victims.is_empty() {
        return false;
    }
    for i in (1..victims.len()).rev() {
        let other = world.combat_rng_mut().next_index(i + 1);
        victims.swap(i, other);
    }
    let share = [0.3, 0.6, 0.8, 1.0][victims.len().min(4) - 1];
    let whole = (i32::from(z.view.round) * 2_000).min(MOST_HEALTH) as f32 * share;
    let origin = standing_room(world, way.enters.0).unwrap_or(way.enters.0);
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Thief,
            owner: NO_OWNER,
            origin,
            angles: [0.0, way.enters.1],
            ..Creature::default()
        },
        health: whole as i32,
        gait: CreatureAnim::Walk,
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    set_gait(&mut body);
    let Some(id) = crate::creatures::spawn(world, body) else {
        return false;
    };
    appears(world, tick, origin);
    let host = &mut z.host.thief;
    host.id = Some(id);
    host.victims = victims;
    host.whole = whole as i32;
    host.since_ms = now;
    host.alarm_ms = now + ALARM_MS;
    diag::info!(Sim, "zombies: the thief comes, {} health", host.whole);
    true
}

fn appears(world: &mut FrameWorld, tick: Tick, at: [f32; 3]) {
    effect(world, tick, "maps/zombie/fx_transporter_beam", at);
    play(world, tick, "evt_teleporter_go", 2046, at);
}

fn shift(world: &mut FrameWorld, tick: Tick, id: u32, to: plan::Spot) {
    let spot = standing_room(world, to.0).unwrap_or(to.0);
    let Some(from) = find(world, id).map(|b| b.view.origin) else {
        return;
    };
    effect(world, tick, "maps/zombie/fx_transporter_start", from);
    play(world, tick, "evt_teleporter_out", 2046, from);
    if let Some(body) = find(world, id) {
        body.view.origin = spot;
        body.view.angles[1] = to.1;
        body.node = None;
        body.heads_for = None;
        body.stuck = 0;
        body.think_at_ms = 0;
    }
    appears(world, tick, spot);
}

/// Five's floors, from the top.
fn floor(at: [f32; 3]) -> u8 {
    match at[2] {
        z if z > -100.0 => 0,
        z if z > -620.0 => 1,
        _ => 2,
    }
}

/// The gate of `level` nearest to `at`.
fn gate(gates: &plan::Gateways, level: u8, at: [f32; 3], pack: bool) -> Option<plan::Spot> {
    gates
        .all
        .iter()
        .filter(|g| floor(g.lands.0) == level && (g.zone == PACK_ZONE) == pack)
        .map(|g| g.lands)
        .min_by(|a, b| dist2(a.0, at).total_cmp(&dist2(b.0, at)))
}

fn once(world: &mut FrameWorld, id: u32, anim: CreatureAnim, now: i32) -> [i32; 3] {
    let Some(body) = find(world, id) else {
        return [0; 3];
    };
    body.view.anim = anim;
    body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
    let v = body.view;
    let clip = crate::zombie_clips::clip(v.kind, anim, v.look, v.anim_seq);
    let (ms, hits) = clip.map_or((0, [0, 0]), |c| (c.ms, c.hits));
    body.busy_until_ms = now + ms;
    [ms, hits[0], hits[1]]
}

fn goes(world: &mut FrameWorld, id: u32, gait: CreatureAnim) {
    if let Some(body) = find(world, id)
        && body.gait != gait
    {
        body.gait = gait;
        set_gait(body);
    }
}

/// The gun `id` holds, or any other they have.
fn robs(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    // Whatever keeps their hands for the moment goes first.
    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.take())
        && let Some(before) = &busy.before
    {
        crate::item::put_away(world, id, before);
    }
    let held = world.player(id).map(|ps| ps.weapon).filter(|&w| {
        !is_mine(world.weapon_script_name(w))
            && world
                .combat_facts_for(w)
                .is_some_and(|f| f.inventory_type == 0 && f.clip_size > 0)
    });
    let Some(weapon) = held else {
        diag::info!(Sim, "zombies: client {} has nothing to steal", id.0);
        return;
    };
    crate::item::take_held_weapon(world, tick, id);
    let gone = world
        .player(id)
        .is_some_and(|ps| !ps.weapons.contains(&(weapon as i32)));
    diag::info!(
        Sim,
        "zombies: the thief takes {} from client {}{}",
        world.weapon_script_name(weapon),
        id.0,
        if gone { "" } else { ", who still has it" }
    );
    if gone {
        z.host.thief.loot.push((id, weapon));
        occupy(world, z, id, "zombie_gunstolen", None, now);
    }
}

fn frees(world: &mut FrameWorld, id: ClientId) {
    world.carried.retain(|c| *c != id);
}

/// He is dead, at `at`.
fn falls(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let host = std::mem::take(&mut z.host.thief);
    if matches!(host.doing, Doing::Grabs(..))
        && let Some(id) = host.victims.first()
    {
        frees(world, *id);
    }
    // Neither a nuke nor an insta-kill earns the better sale.
    let cheap =
        host.robbed || now < z.view.insta_kill_until_ms || !world.creatures.doomed.is_empty();
    let sale = if cheap {
        PowerUp::FireSale
    } else {
        PowerUp::BonfireSale
    };
    drop_power_up(world, tick, sale, at);
    drop_power_up(world, tick, PowerUp::MaxAmmo, [at[0] - 32.0, at[1], at[2]]);
    for (id, weapon) in host.loot {
        if world
            .client_meta(id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
        {
            hand_gun(world, tick, id, weapon, z.room(id));
        }
    }
    announce(world, tick, "zmb_vox_pentann_thiefend_good");
    diag::info!(Sim, "zombies: the thief falls");
    z.host.thief.next_round = host.next_round;
    z.host.thief.round = true;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let Some(id) = z.host.thief.id else { return };
    let map = Arc::clone(&z.map);
    let Some(gates) = &map.gateways else { return };
    let Some(way) = &gates.thief else { return };
    let Some(body) = find(world, id).cloned() else {
        z.host.thief.id = None;
        return;
    };
    let at = body.view.origin;
    if !body.alive() {
        falls(world, tick, z, at, now);
        return;
    }
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    if now >= z.host.thief.alarm_ms {
        z.host.thief.alarm_ms = now + ALARM_EVERY_MS;
        for alarm in &way.alarms {
            play(world, tick, "evt_thief_alarm_single", 2046, *alarm);
        }
    }
    if let Doing::Leaves(leg) = z.host.thief.doing {
        leaves(world, tick, z, gates, way, (id, &body, leg), now);
        return;
    }
    let on_foot = world.players_on_foot();
    let feet = |who: ClientId| on_foot.iter().find(|p| p.0 == who).map(|p| p.1);
    if let Doing::Grabs(takes, ends) = z.host.thief.doing {
        let whom = z.host.thief.victims[0];
        if let Some(ps) = world.player_mut(whom) {
            ps.velocity = [0.0; 3];
        }
        if takes != 0 && now >= takes {
            robs(world, tick, z, whom, now);
            z.host.thief.robbed = true;
            z.host.thief.doing = Doing::Grabs(0, ends);
        }
        if now >= ends {
            frees(world, whom);
            z.host.thief.victims.remove(0);
            z.host.thief.since_ms = now;
            z.host.thief.sees_ms = None;
            z.host.thief.doing = Doing::Stalks;
            goes(world, id, CreatureAnim::Walk);
            if let Some(from) = feet(whom) {
                effect(world, tick, "maps/zombie/fx_transporter_start", from);
                let spot = standing_room(world, way.leaves_them.0).unwrap_or(way.leaves_them.0);
                crate::map_pieces::teleport(world, whom, spot, way.leaves_them.1);
                appears(world, tick, spot);
            }
            shift(world, tick, id, way.enters);
        }
        return;
    }
    // Those who are down or gone are left alone.
    while let Some(first) = z.host.thief.victims.first()
        && feet(*first).is_none()
    {
        z.host.thief.victims.remove(0);
        z.host.thief.since_ms = now;
    }
    let Some(whom) = z.host.thief.victims.first().copied() else {
        let most = LEAVES_HEALTH * on_foot.len().clamp(1, 4) as i32 / 4;
        if let Some(body) = find(world, id) {
            body.health = body.health.min(most);
            z.host.thief.slowed_at = body.health;
        }
        goes(world, id, CreatureAnim::Run);
        z.host.thief.doing = Doing::Leaves(0);
        z.host.thief.since_ms = now;
        diag::info!(Sim, "zombies: the thief makes off");
        return;
    };
    let Some(them) = feet(whom) else { return };
    let host = &mut z.host.thief;
    let ahead = body.view.angles[1].to_radians();
    let to = [them[0] - at[0], them[1] - at[1]];
    let apart = to[0].hypot(to[1]);
    let before = to[0] * ahead.cos() + to[1] * ahead.sin() > apart * SEES_COS;
    let level = (them[2] - at[2]).abs() < 72.0;
    let sees = apart < SEES && before && {
        let eye = |p: [f32; 3]| [p[0], p[1], p[2] + 50.0];
        crate::creatures::clear_line(world, eye(at), eye(them), 0.0)
    };
    host.sees_ms = sees.then(|| host.sees_ms.unwrap_or(now));
    let hurt = host.whole - body.health;
    match host.doing {
        Doing::Stalks if hurt > 0 || host.sees_ms.is_some_and(|since| now - since > SEES_MS) => {
            host.doing = Doing::Chases(now);
            once(world, id, CreatureAnim::Reach, now);
            goes(world, id, CreatureAnim::Run);
            diag::info!(Sim, "zombies: the thief is after client {}", whom.0);
        }
        Doing::Chases(since)
            if now - since > SPRINTS_MS || hurt as f32 > host.whole as f32 * HURT_SHARE =>
        {
            host.doing = Doing::Sprints;
            goes(world, id, CreatureAnim::Sprint);
        }
        _ => {}
    }
    if apart < REACH && level && now >= body.busy_until_ms {
        let yaw = to[1].atan2(to[0]).to_degrees();
        if let Some(body) = find(world, id) {
            body.view.angles[1] = yaw;
            body.heads_for = None;
        }
        let [lasts, takes, _] = once(world, id, CreatureAnim::Attack, now);
        crate::map_pieces::teleport(world, whom, them, yaw + 180.0);
        world.carried.push(whom);
        z.host.thief.doing = Doing::Grabs(now + takes, now + lasts);
        return;
    }
    // Another floor is reached by portal.
    let packed = map
        .zone_at(them)
        .is_some_and(|zone| map.zones[zone].name == PACK_ZONE);
    let mine = map
        .zone_at(at)
        .is_some_and(|zone| map.zones[zone].name == PACK_ZONE);
    let far = floor(at) != floor(them) || packed != mine;
    let tired = now - z.host.thief.since_ms > PATIENCE_MS;
    let mut heads = None;
    if far || tired {
        let near = gate(gates, floor(at), at, mine);
        let out = gate(gates, floor(them), them, packed);
        if let (Some(near), Some(out)) = (near, out) {
            if tired || at_portal(z, near.0, at, now) {
                z.host.thief.since_ms = now;
                shift(world, tick, id, out);
                return;
            }
            heads = Some(near.0);
        }
    }
    if let Some(body) = find(world, id) {
        body.heads_for = heads;
        body.target = Some(whom);
        body.think_at_ms = now + 1_000;
    }
}

/// Whether he goes through the portal at `gate` now. The last steps up to some
/// are on no path, and he is not kept waiting there.
fn at_portal(z: &mut Zombies, gate: [f32; 3], at: [f32; 3], now: i32) -> bool {
    let near = &mut z.host.thief.near_ms;
    let apart = flat(gate, at);
    *near = (apart < 320.0).then(|| near.unwrap_or(now));
    let there = apart < 60.0 || near.is_some_and(|since| now - since > 2_000);
    if there {
        *near = None;
    }
    there
}

/// From one portal to the next below, and away by the one of the power room.
fn leaves(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    gates: &plan::Gateways,
    way: &plan::ThiefWay,
    (id, body, leg): (u32, &CreatureBody, usize),
    now: i32,
) {
    let at = body.view.origin;
    let below: Vec<plan::Spot> = gates
        .all
        .iter()
        .filter(|g| floor(g.lands.0) == 2 && !g.short)
        .map(|g| g.lands)
        .collect();
    let last = leg >= below.len();
    let goal = if last {
        way.enters
    } else {
        below[below.len() - 1 - leg]
    };
    let host = &mut z.host.thief;
    if host.slowed_at - body.health > SLOWS {
        host.slowed_at = body.health;
        host.slowed = (host.slowed + 1).min(2);
    }
    let gait = match host.slowed {
        0 => CreatureAnim::Run,
        1 => CreatureAnim::LightRun,
        _ if flat(goal.0, at) < 128.0 => CreatureAnim::Walk,
        _ => CreatureAnim::LightRun,
    };
    goes(world, id, gait);
    if floor(at) != 2 {
        shift(world, tick, id, way.enters);
        return;
    }
    let there = at_portal(z, goal.0, at, now);
    if !there && now - z.host.thief.since_ms < PATIENCE_MS {
        if let Some(body) = find(world, id) {
            body.heads_for = Some(goal.0);
        }
        return;
    }
    z.host.thief.since_ms = now;
    if !last {
        // He never comes out where he went in.
        let on = world.combat_rng_mut().next_index(below.len().max(2) - 1) + 1;
        let out = below[(below.len() - 1 - leg + on) % below.len()];
        shift(world, tick, id, out);
        z.host.thief.doing = Doing::Leaves(leg + 1);
        return;
    }
    effect(world, tick, "maps/zombie/fx_transporter_start", at);
    play(world, tick, "evt_teleporter_out", 2046, at);
    crate::creatures::take_away(world, id);
    drop_power_up(world, tick, PowerUp::MaxAmmo, way.enters.0);
    announce(world, tick, "zmb_vox_pentann_thiefend_bad");
    z.host.thief.id = None;
    z.host.thief.loot.clear();
    diag::info!(Sim, "zombies: the thief is away");
}

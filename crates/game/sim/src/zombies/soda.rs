//! The drinks only Black Ops 2 has. Electric Cherry shocks who is near as
//! its drinker reloads, the emptier the gun the harder. Vulture Aid finds
//! points and rounds on the dead, and hides its drinker in their stench.
//! Tombstone leaves what its drinker carried where they died. Who's Who has
//! them go on beside their own body, which they can bring back.

use super::*;

/// How what the vulture finds looks, and what else lies there.
const ROUNDS: u8 = 41;
const COINS: u8 = 42;
const STONE: u8 = 43;
const STENCH: u8 = 44;

const LIES_MS: i32 = 12_000;
const STINKS_MS: i32 = 16_000;
const FINDS: usize = 65;
const MOST_FINDS: usize = 20;
const FIND_REACH: f32 = 32.0;
const STINK_REACH: f32 = 70.0;
const MOST_STINKERS: usize = 4;
const STINKERS_APART_MS: i32 = 12_000;
/// Out of the cloud, they are after its drinker again.
const SMELLS_ON_MS: i32 = 500;

const CHERRY_REACH: [f32; 2] = [32.0, 128.0];
const CHERRY_HARM: [f32; 2] = [1.0, 1_045.0];
const CHERRY_FALL: (f32, i32) = (500.0, 1_000);
const CHERRY_RESTS_MS: i32 = 3_000;

const STONE_MS: i32 = 60_000;
const STONE_REACH: f32 = 64.0;
const BODY_MS: i32 = 45_000;
const BODY_FAR: [f32; 2] = [500.0, 700.0];

#[derive(Clone, Debug)]
struct Twin {
    id: ClientId,
    held: playerstate_iw4::PlayerState,
    perks: u16,
    packed: Vec<u32>,
    at: [f32; 3],
    yaw: f32,
    lies: i32,
    until_ms: i32,
    warned: bool,
}

#[derive(Clone, Debug)]
struct Grave {
    id: ClientId,
    held: playerstate_iw4::PlayerState,
    perks: u16,
    packed: Vec<u32>,
    at: [f32; 3],
    /// Its owner has died; until when it stands once they are back.
    dug: bool,
    until_ms: Option<i32>,
    shown: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct Cherry {
    id: ClientId,
    was: bool,
    many: u8,
    rests_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SodaHost {
    twins: Vec<Twin>,
    graves: Vec<Grave>,
    cherries: Vec<Cherry>,
    /// Drinkers of the cherry who just fell.
    fell: Vec<(ClientId, [f32; 3])>,
    finds: Vec<(ClientId, [f32; 3], u8)>,
    found: Vec<(u32, ClientId, u8)>,
    stinkers: Vec<u32>,
    stinker_ms: i32,
    seen: u32,
    clouds: Vec<([f32; 3], i32)>,
    smells: Vec<(ClientId, i32)>,
}

/// Whom the dead do not notice for the stench.
pub(super) fn is_hidden(z: &Zombies, id: ClientId) -> bool {
    let mut smells = z.host.soda.smells.iter();
    smells.any(|s| s.0 == id && z.host.now_ms < s.1)
}

fn lies_here(world: &mut FrameWorld, look: u8, owner: ClientId, at: [f32; 3], now: i32) -> u32 {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner,
            origin: at,
            look,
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

/// One of the dead has fallen to `by`.
pub(super) fn fell(z: &mut Zombies, by: ClientId, victim: &Creature, roll: usize) {
    if victim.kind != CreatureKind::Zombie {
        return;
    }
    let stinks = z.host.soda.stinkers.contains(&victim.id);
    if stinks {
        z.host.soda.finds.push((by, victim.origin, STENCH));
    } else if z.has(by, ZombiePerk::VultureAid)
        && roll < FINDS
        && z.host.soda.found.len() < MOST_FINDS
        && z.map.zone_at(victim.origin).is_some()
    {
        let what = if roll % 2 == 0 { ROUNDS } else { COINS };
        z.host.soda.finds.push((by, victim.origin, what));
    }
}

fn pistol(world: &FrameWorld) -> Option<u32> {
    first_of(world, &["m1911_zm", "c96_zm", "fiveseven_zm"])
}

/// Somewhere out of the way, but not far.
fn elsewhere(world: &mut FrameWorld, z: &Zombies, from: [f32; 3]) -> [f32; 3] {
    let live = z.map.live_zones(&[from], &z.view.open, z.view.power);
    let nav = Arc::clone(&world.creatures.nav);
    let nodes = |least: f32, most: f32| {
        let spots = nav.nodes.iter().copied().filter(|n| {
            (least..most).contains(&flat(*n, from))
                && (n[2] - from[2]).abs() < 120.0
                && z.map
                    .zone_at([n[0], n[1], n[2] + 20.0])
                    .is_some_and(|zone| live[zone])
        });
        spots.collect::<Vec<_>>()
    };
    let mut spots = nodes(BODY_FAR[0], BODY_FAR[1]);
    if spots.is_empty() {
        spots = nodes(200.0, 1_500.0);
    }
    spots.sort_by(|a, b| flat(*b, from).total_cmp(&flat(*a, from)));
    spots
        .into_iter()
        .find_map(|spot| standing_room(world, spot))
        .unwrap_or(from)
}

/// `id` is about to fall: whether Who's Who has them go on instead.
fn go_on(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) -> bool {
    let Some(me) = z.player(id).copied() else {
        return false;
    };
    if !z.has(id, ZombiePerk::WhosWho) || me.down {
        return false;
    }
    let now = crate::level_time_ms(tick);
    lose_twin(world, tick, z, id);
    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.take())
        && let Some(before) = busy.before
    {
        crate::item::put_away(world, id, &before);
    }
    let Some(held) = world.player(id).copied() else {
        return false;
    };
    let (at, yaw) = (held.origin, held.viewangles[1]);
    let lies = afterlife::lie_down(world, tick, id, at, yaw);
    let packed = z.host_mut(id).map(|h| std::mem::take(&mut h.packed));
    z.host.soda.twins.push(Twin {
        id,
        held,
        perks: me.perks & !ZombiePerk::WhosWho.bit(),
        packed: packed.unwrap_or_default(),
        at,
        yaw,
        lies,
        until_ms: now + BODY_MS,
        warned: false,
    });
    if let Some(player) = z.player_mut(id) {
        player.perks = 0;
    }
    if let Some(weapon) = pistol(world) {
        let _ = crate::item::hold_for_now(world, id, weapon);
        let keeps = |w: i32| {
            w == weapon as i32
                || world
                    .equipment_facts_for(w as u32)
                    .is_some_and(|e| e.is_offhand())
        };
        let keep: Vec<bool> = held.weapons.iter().map(|w| *w > 0 && keeps(*w)).collect();
        if let Some(ps) = world.player_mut(id) {
            for (slot, keep) in ps.weapons.iter_mut().zip(keep) {
                if !keep && *slot != weapon as i32 {
                    *slot = 0;
                }
            }
        }
        crate::item::refill_held_weapon(world, id);
    }
    if let Some(host) = z.host_mut(id) {
        host.safe_until_ms = now + 3_000;
    }
    let to = elsewhere(world, z, at);
    effect(
        world,
        tick,
        "weapon/quantum_bomb/fx_player_position_effect",
        at,
    );
    play(world, tick, "evt_ww_disappear", 2046, at);
    let turn = (at[1] - to[1]).atan2(at[0] - to[0]).to_degrees();
    crate::map_pieces::teleport(world, id, to, turn);
    play(world, tick, "evt_ww_appear", 2046, to);
    wear_perks(world, z, id, true);
    diag::info!(
        Sim,
        "zombies: client {} goes on beside their body, at {to:.0?}",
        id.0
    );
    true
}

/// Whether the blow that would fell `id` does not after all.
pub(crate) fn outlives(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    let Some(mut z) = world.zombies.take() else {
        return false;
    };
    if z.has(id, ZombiePerk::ElectricCherry)
        && let Some(at) = world.player(id).map(|ps| ps.origin)
    {
        z.host.soda.fell.push((id, at));
    }
    let goes_on = z.view.phase != ZombiesPhase::Over && go_on(world, tick, &mut z, id);
    if !goes_on
        && z.has(id, ZombiePerk::Tombstone)
        && let Some(held) = world.player(id).copied()
        && let Some(me) = z.player(id).copied()
    {
        z.host.soda.graves.retain(|g| g.id != id);
        let kept = ZombiePerk::Tombstone.bit() | ZombiePerk::QuickRevive.bit();
        let mine = z.host.players.iter().find(|p| p.id == id);
        z.host.soda.graves.push(Grave {
            id,
            held,
            perks: me.perks & !kept,
            packed: mine.map(|p| p.packed.clone()).unwrap_or_default(),
            at: held.origin,
            dug: false,
            until_ms: None,
            shown: None,
        });
    }
    world.zombies = Some(z);
    goes_on
}

/// The bodies left behind, for whoever would bring them back.
pub(super) fn offers(z: &Zombies) -> impl Iterator<Item = ([f32; 3], Use)> + '_ {
    let twins = z.host.soda.twins.iter();
    twins.map(|t| ([t.at[0], t.at[1], t.at[2] + 24.0], Use::Body(t.id)))
}

pub(super) fn has_twin(z: &Zombies, id: ClientId) -> bool {
    z.host.soda.twins.iter().any(|t| t.id == id)
}

/// Where bodies lie, for the marks over them.
pub(super) fn bodies(z: &Zombies) -> impl Iterator<Item = [f32; 3]> + '_ {
    z.host.soda.twins.iter().map(|t| t.at)
}

/// Gives back everything somebody carried.
fn give_back(
    world: &mut FrameWorld,
    z: &mut Zombies,
    id: ClientId,
    held: &playerstate_iw4::PlayerState,
    perks: u16,
    packed: &[u32],
) {
    crate::item::carry_again(world, id, held);
    if let Some(player) = z.player_mut(id) {
        player.perks |= perks;
    }
    if let Some(host) = z.host_mut(id) {
        host.packed = packed.to_vec();
    }
    wear_perks(world, z, id, true);
}

/// The body gets up, and they are one again.
pub(super) fn bring_back(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    let Some(i) = z.host.soda.twins.iter().position(|t| t.id == id) else {
        return;
    };
    let twin = z.host.soda.twins.remove(i);
    let now = crate::level_time_ms(tick);
    world.corpses_mut().clear_entnum(twin.lies);
    let from = world.player(id).map_or(twin.at, |ps| ps.origin);
    play(world, tick, "evt_ww_disappear", 2046, from);
    let [x, y, h] = twin.at;
    crate::map_pieces::teleport(world, id, [x, y, h + 1.0], twin.yaw);
    if let Some(player) = z.player_mut(id) {
        player.perks = 0;
        player.reviving = 0;
    }
    give_back(world, z, id, &twin.held, twin.perks, &twin.packed);
    if let Some(host) = z.host_mut(id) {
        host.safe_until_ms = now + 3_000;
    }
    play(world, tick, "evt_ww_appear", 2046, twin.at);
    diag::info!(Sim, "zombies: client {} is back in one piece", id.0);
}

/// The body is gone for good.
fn lose_twin(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    let Some(i) = z.host.soda.twins.iter().position(|t| t.id == id) else {
        return;
    };
    let twin = z.host.soda.twins.remove(i);
    world.corpses_mut().clear_entnum(twin.lies);
    play(world, tick, "evt_ww_disappear", 2046, twin.at);
    diag::info!(Sim, "zombies: client {} has lost their body", id.0);
}

fn twins(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    for twin in z.host.soda.twins.clone() {
        let lives = world
            .client_meta(twin.id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        // Alone with a Quick Revive in them, they get up by themselves.
        let alone = z.view.players.len() == 1 && twin.perks & ZombiePerk::QuickRevive.bit() != 0;
        if !lives || (now >= twin.until_ms && !alone) {
            lose_twin(world, tick, z, twin.id);
        } else if now >= twin.until_ms {
            if let Some(own) = z.host.soda.twins.iter_mut().find(|t| t.id == twin.id) {
                own.perks &= !ZombiePerk::QuickRevive.bit();
            }
            bring_back(world, tick, z, twin.id);
        } else if !twin.warned && twin.until_ms - now < 10_000 {
            if let Some(own) = z.host.soda.twins.iter_mut().find(|t| t.id == twin.id) {
                own.warned = true;
            }
            play(world, tick, "zmb_chugabud_timer_count", 2046, twin.at);
        }
    }
}

fn graves(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let mut graves = std::mem::take(&mut z.host.soda.graves);
    graves.retain_mut(|grave| {
        let lives = world
            .client_meta(grave.id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        let down = z.player(grave.id).is_some_and(|p| p.down);
        if !grave.dug {
            if lives && !down {
                // Somebody got to them in time.
                return false;
            }
            if !lives {
                grave.dug = true;
                grave.until_ms = None;
                let [x, y, h] = grave.at;
                grave.shown = Some(lies_here(world, STONE, NO_OWNER, [x, y, h + 40.0], now));
                play(world, tick, "zmb_tombstone_spawn", 2046, grave.at);
            }
            return true;
        }
        let near = lives
            && world
                .player(grave.id)
                .is_some_and(|ps| dist2(ps.origin, grave.at) < STONE_REACH * STONE_REACH);
        if near {
            give_back(world, z, grave.id, &grave.held, grave.perks, &grave.packed);
            effect(world, tick, "misc/fx_zombie_powerup_grab", grave.at);
            play(world, tick, "zmb_tombstone_grab", 2046, grave.at);
            diag::info!(
                Sim,
                "zombies: client {} has what they carried again",
                grave.id.0
            );
        }
        let until = if lives {
            *grave.until_ms.get_or_insert(now + STONE_MS)
        } else {
            i32::MAX
        };
        if near || now >= until {
            if !near {
                play(world, tick, "zmb_tombstone_timer_out", 2046, grave.at);
            }
            if let Some(shown) = grave.shown {
                crate::creatures::take_away(world, shown);
            }
            return false;
        }
        true
    });
    z.host.soda.graves = graves;
}

/// A burst from `at`: kills who has less than `harm` left, stuns the rest.
fn burst(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    by: ClientId,
    (at, reach, harm): ([f32; 3], f32, i32),
    most: usize,
    now: i32,
) {
    play(world, tick, "zmb_cherry_explode", 2046, at);
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_electric_cherry_player",
        at,
    );
    let list = world.creatures.list.iter();
    let mut near: Vec<(f32, u32, [f32; 3])> = list
        .filter(|c| {
            c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks() && !c.view.kind.boss()
        })
        .map(|c| (dist2(c.view.origin, at), c.view.id, c.view.origin))
        .filter(|c| c.0 < reach * reach)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let times = z.doubled(now);
    for (_, id, spot) in near.into_iter().take(most) {
        effect(
            world,
            tick,
            "maps/zombie_alcatraz/fx_alcatraz_electric_cherry_sm",
            [spot[0], spot[1], spot[2] + 40.0],
        );
        if crate::creatures::whole(world, id).is_some_and(|w| w.1 <= harm) {
            world.creatures.doomed.push((now, id));
            world.client_meta_mut(by).kills += 1;
            if let Some(player) = z.player_mut(by) {
                player.points += 40 * times;
            }
        } else {
            crate::creatures::wear_down(world, id, harm);
            afterlife::stun(world, id, 1, now);
        }
    }
}

fn cherries(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    use weapon_iw4::WeaponState as W;
    for (id, at) in std::mem::take(&mut z.host.soda.fell) {
        burst(
            world,
            tick,
            z,
            id,
            (at, CHERRY_FALL.0, CHERRY_FALL.1),
            usize::MAX,
            now,
        );
    }
    let drinkers = z.view.players.iter().filter(|p| !p.down && p.spirit == 0);
    let drinkers: Vec<ClientId> = drinkers.map(|p| p.id).collect();
    for id in drinkers {
        let has = z.has(id, ZombiePerk::ElectricCherry);
        let list = &mut z.host.soda.cherries;
        if !has {
            list.retain(|c| c.id != id);
            continue;
        }
        let i = list.iter().position(|c| c.id == id).unwrap_or_else(|| {
            list.push(Cherry {
                id,
                was: false,
                many: 0,
                rests_ms: 0,
            });
            list.len() - 1
        });
        let Some(ps) = world.player(id).copied() else {
            continue;
        };
        let state = ps.weaponstate_primary;
        let loads = [W::Reloading, W::ReloadStart]
            .iter()
            .any(|s| *s as i32 == state);
        let mine = &mut list[i];
        let starts = loads && !mine.was;
        mine.was = loads;
        if now >= mine.rests_ms {
            mine.many = 0;
        }
        if !starts {
            continue;
        }
        let Some(facts) = world.combat_facts_for(ps.weapon) else {
            continue;
        };
        mine.many = mine.many.saturating_add(1);
        mine.rests_ms = now + facts.reload_time_ms.max(1_000) + CHERRY_RESTS_MS;
        let most = match mine.many {
            0..=2 => usize::MAX,
            3 => 8,
            4 => 4,
            5 => 2,
            _ => continue,
        };
        let clip = crate::item::clip_of(world, &ps, ps.weapon);
        let empty = 1.0 - (clip as f32 / facts.clip_size.max(1) as f32).clamp(0.0, 1.0);
        let of = |[least, most]: [f32; 2]| least + (most - least) * empty;
        let this = (ps.origin, of(CHERRY_REACH), of(CHERRY_HARM) as i32);
        burst(world, tick, z, id, this, most, now);
    }
}

fn vultures(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let any = z
        .view
        .players
        .iter()
        .any(|p| p.perks & ZombiePerk::VultureAid.bit() != 0);
    // Some of the dead come in stinking.
    let list = &world.creatures.list;
    z.host
        .soda
        .stinkers
        .retain(|id| list.iter().any(|c| c.view.id == *id && c.alive()));
    let newest = list.iter().map(|c| c.view.id).max().unwrap_or(0);
    if any {
        let seen = z.host.soda.seen;
        let fresh = |c: &&CreatureBody| {
            c.view.id > seen
                && c.alive()
                && c.view.kind == CreatureKind::Zombie
                && c.view.owner == NO_OWNER
        };
        let fresh: Vec<u32> = list.iter().filter(fresh).map(|c| c.view.id).collect();
        for id in fresh {
            let ready = now >= z.host.soda.stinker_ms && z.host.soda.stinkers.len() < MOST_STINKERS;
            if ready && world.combat_rng_mut().next_index(2) == 0 {
                z.host.soda.stinkers.push(id);
                z.host.soda.stinker_ms = now + STINKERS_APART_MS;
                if let Some(c) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
                    c.view.wired = true;
                }
            }
        }
    }
    z.host.soda.seen = z.host.soda.seen.max(newest);
    for (by, at, look) in std::mem::take(&mut z.host.soda.finds) {
        let stench = look == STENCH;
        let owner = if stench { NO_OWNER } else { by };
        let up = if stench { 0.0 } else { 15.0 };
        let shown = lies_here(world, look, owner, [at[0], at[1], at[2] + up], now);
        z.host.soda.found.push((shown, by, look));
        if stench {
            z.host.soda.clouds.push((at, now + STINKS_MS));
        }
    }
    z.host.soda.clouds.retain(|c| now < c.1);
    let all = world.client_ids_sorted().into_iter();
    let players: Vec<(ClientId, [f32; 3])> = all
        .filter(|id| {
            world
                .client_meta(*id)
                .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
        })
        .filter_map(|id| Some((id, world.player(id)?.origin)))
        .collect();
    for (id, feet) in &players {
        let clouds = &z.host.soda.clouds;
        let within = z.has(*id, ZombiePerk::VultureAid)
            && clouds
                .iter()
                .any(|c| dist2(c.0, *feet) < STINK_REACH * STINK_REACH);
        if within {
            z.host.soda.smells.retain(|s| s.0 != *id);
            z.host.soda.smells.push((*id, now + SMELLS_ON_MS));
        }
    }
    let mut found = std::mem::take(&mut z.host.soda.found);
    found.retain(|(shown, by, look)| {
        let Some(body) = world.creatures.list.iter().find(|c| c.view.id == *shown) else {
            return false;
        };
        let (at, age) = (body.view.origin, now - body.started_ms);
        let lasts = if *look == STENCH { STINKS_MS } else { LIES_MS };
        let mut takes = players.iter().filter(|_| *look != STENCH);
        let taken = takes.any(|(id, feet)| {
            id == by && flat(*feet, at) < FIND_REACH && (feet[2] - at[2]).abs() < 60.0
        });
        if taken && *look == COINS {
            let more = 5 * (1 + world.combat_rng_mut().next_index(4) as i32);
            let times = z.doubled(now);
            if let Some(player) = z.player_mut(*by) {
                player.points += more * times;
            }
            play(world, tick, "zmb_vulture_drop_pickup_money", 2046, at);
        } else if taken {
            let share = world.combat_rng_mut().next_index(26) as f32 / 1_000.0;
            crate::item::find_rounds(world, *by, share);
            play(world, tick, "zmb_vulture_drop_pickup_ammo", 2046, at);
        }
        if taken || age >= lasts || (*look != STENCH && !z.has(*by, ZombiePerk::VultureAid)) {
            crate::creatures::take_away(world, *shown);
            return false;
        }
        true
    });
    z.host.soda.found = found;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if !z.map.rules.black_ops_2() {
        return;
    }
    twins(world, tick, z, now);
    graves(world, tick, z, now);
    cherries(world, tick, z, now);
    vultures(world, tick, z, now);
    z.view.bodies = bodies(z).chain(afterlife::bodies(z)).collect();
}

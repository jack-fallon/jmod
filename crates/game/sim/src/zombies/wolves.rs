//! Mob of the Dead's dogs: heads in the wall that eat whoever falls before
//! them. Six each, and the tomahawk behind the cells is anybody's; fifteen
//! killed with that, and the pit under the cell block makes a better one.

use super::*;

const EATS: u8 = 6;
const ARRIVES_MS: i32 = 2_000;
const LEAVES_MS: i32 = 2_000;
/// The body drifts up, then rushes in.
const RISES_MS: i32 = 1_500;
const RUSHES_MS: i32 = 500;
/// How long it chews, by the side it took it from: ahead, right, left.
const CHEWS_MS: [i32; 3] = [3_630, 4_670, 3_830];

/// `ZombiesView::wolves`, one for each.
pub mod stage {
    pub const HIDDEN: u8 = 0;
    pub const ARRIVES: u8 = 1;
    pub const WAITS: u8 = 2;
    /// And the next two: from ahead, its right and its left.
    pub const PULLS: u8 = 3;
    pub const CHEWS: u8 = 6;
    pub const LEAVES: u8 = 9;
    pub const GONE: u8 = 10;
}

const KILLS_FOR_BETTER: u8 = 15;
const BETTER_FROM: u16 = 10;
const AXE_REACH: f32 = 300.0;
const AXE_FLIES_MS: i32 = 500;
const AXE_SPEED: f32 = 1_300.0;
const AXE_RESTS_MS: i32 = 5_000;
const AXE: &str = "bouncing_tomahawk_zm";
const BETTER_AXE: &str = "upgraded_tomahawk_zm";
const CERTAIN: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, Default)]
struct WolfHost {
    eaten: u8,
    until_ms: i32,
    /// Who is next: where they lie, facing where.
    body: Option<([f32; 3], f32)>,
    glow_ms: i32,
}

/// A tomahawk on its way.
#[derive(Clone, Debug)]
struct Flight {
    number: i32,
    by: ClientId,
    better: bool,
    /// Whom it goes for next.
    after: Vec<u32>,
    turns_ms: i32,
    turned: bool,
}

#[derive(Clone, Copy, Debug)]
struct Holder {
    id: ClientId,
    kills: u8,
    /// It lies in the pit until this round is over; then it is a better one.
    given: Option<u16>,
    better: bool,
    back_ms: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct WolvesHost {
    wolves: Vec<WolfHost>,
    flights: Vec<Flight>,
    holders: Vec<Holder>,
    /// Fell before one of them: taken away.
    taken: Vec<u32>,
    /// Whom a tomahawk reached, whose it is, and how hard.
    struck: Vec<(u32, ClientId, i32)>,
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let wolves = &map.second.wolves;
    for wolf in &wolves.wolves {
        place(world, &wolf.head, sunk(&wolf.head), wolf.head.angles);
        place(world, &wolf.body, sunk(&wolf.body), wolf.body.angles);
        if let Some(clip) = &wolf.clip {
            solid(world, clip, false);
        }
    }
    if let Some(axe) = &wolves.axe {
        place(world, axe, sunk(axe), axe.angles);
    }
    z.view.wolves = vec![stage::HIDDEN; wolves.wolves.len()];
    z.host.wolves.wolves = vec![WolfHost::default(); wolves.wolves.len()];
}

fn ready(z: &Zombies) -> bool {
    !z.view.wolves.is_empty() && z.view.wolves.iter().all(|s| *s == stage::GONE)
}

/// Where the tomahawk can be had by `id`.
pub(super) fn offers(world: &FrameWorld, z: &Zombies, id: ClientId) -> Option<[f32; 3]> {
    let holder = z.host.wolves.holders.iter().find(|h| h.id == id);
    if !ready(z) || holder.is_some_and(|h| h.given.is_some()) || axe_of(world, id).is_some() {
        return None;
    }
    Some(z.map.second.wolves.take)
}

/// Whether anybody ever had it.
pub(super) fn is_held(z: &Zombies) -> bool {
    !z.host.wolves.holders.is_empty()
}

fn axe_of(world: &FrameWorld, id: ClientId) -> Option<u32> {
    let guns = world.player(id)?.weapons;
    let mut guns = guns.iter().filter(|w| **w > 0).map(|w| *w as u32);
    guns.find(|w| world.weapon_script_name(*w).contains("tomahawk_zm"))
}

pub(super) fn take(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    let better = z.host.wolves.holders.iter().any(|h| h.id == id && h.better);
    let name = if better { BETTER_AXE } else { AXE };
    let Some(weapon) = first_of(world, &[name]) else {
        diag::info!(Sim, "zombies: {name} is not loaded");
        return;
    };
    hand_gun(world, tick, id, weapon, z.room(id));
    if !z.host.wolves.holders.iter().any(|h| h.id == id) {
        z.host.wolves.holders.push(Holder {
            id,
            kills: 0,
            given: None,
            better: false,
            back_ms: None,
        });
    }
    play(
        world,
        tick,
        "zmb_easteregg_laugh",
        2046,
        z.map.second.wolves.take,
    );
}

/// Somebody fell to a player.
pub(super) fn fell(z: &mut Zombies, victim: &Creature) {
    if victim.kind != CreatureKind::Zombie {
        return;
    }
    let map = Arc::clone(&z.map);
    for (i, wolf) in map.second.wolves.wolves.iter().enumerate() {
        let free = matches!(z.view.wolves.get(i), Some(&(stage::HIDDEN | stage::WAITS)));
        let host = &mut z.host.wolves.wolves[i];
        if free && host.body.is_none() && host.eaten < EATS && wolf.near.holds(victim.origin) {
            host.body = Some((victim.origin, victim.angles[1]));
            z.host.wolves.taken.push(victim.id);
            return;
        }
    }
}

/// Testing: the next one that is hungry has all it wants.
pub(super) fn feed(z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    for (i, wolf) in map.second.wolves.wolves.iter().enumerate() {
        let host = &mut z.host.wolves.wolves[i];
        if host.eaten < EATS && host.body.is_none() {
            host.eaten = EATS - 1;
            let (sin, cos) = wolf.yaw.to_radians().sin_cos();
            let at = [
                wolf.origin[0] + cos * 150.0,
                wolf.origin[1] + sin * 150.0,
                wolf.origin[2] - 60.0,
            ];
            host.body = Some((at, wolf.yaw));
            return;
        }
    }
}

fn hungry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    for (i, wolf) in map.second.wolves.wolves.iter().enumerate() {
        let mut host = z.host.wolves.wolves[i];
        let was = z.view.wolves[i];
        let mut is = was;
        let (sin, cos) = wolf.yaw.to_radians().sin_cos();
        let ahead = |by: f32, up: f32| {
            [
                wolf.origin[0] + cos * by,
                wolf.origin[1] + sin * by,
                wolf.origin[2] + up,
            ]
        };
        let over = now >= host.until_ms;
        match was {
            stage::HIDDEN if host.body.is_some() => {
                place(world, &wolf.head, wolf.head.origin, wolf.head.angles);
                if let Some(clip) = &wolf.clip {
                    solid(world, clip, true);
                }
                if let Some((at, yaw)) = host.body {
                    place(world, &wolf.body, at, [0.0, yaw, 0.0]);
                }
                play(world, tick, "evt_wolfhead_spawn", 2046, wolf.origin);
                diag::info!(Sim, "zombies: dog {} comes out", i + 1);
                (is, host.until_ms) = (stage::ARRIVES, now + ARRIVES_MS);
            }
            stage::ARRIVES | stage::WAITS if over && host.body.is_some() => {
                let to = host.body.map_or([0.0; 3], |b| {
                    std::array::from_fn(|i| b.0[i] - wolf.origin[i])
                });
                let long = math_iw4::vec3_length(to).max(1.0);
                let side = match () {
                    () if (to[0] * cos + to[1] * sin) / long > 0.85 => 0,
                    () if to[0] * sin - to[1] * cos > 0.0 => 1,
                    () => 2,
                };
                play(world, tick, "evt_soulsuck_body", 2046, wolf.origin);
                (is, host.until_ms) = (stage::PULLS + side, now + RISES_MS + RUSHES_MS);
            }
            stage::ARRIVES if over => is = stage::WAITS,
            stage::PULLS..stage::CHEWS => {
                if let Some((from, yaw)) = host.body {
                    let gone = RISES_MS + RUSHES_MS - (host.until_ms - now);
                    let mouth = ahead(36.0, -30.0);
                    let rises = (gone as f32 / RISES_MS as f32).clamp(0.0, 1.0);
                    let rushes = ((gone - RISES_MS) as f32 / RUSHES_MS as f32).clamp(0.0, 1.0);
                    let share = 0.2 * rises * rises + 0.8 * rushes * rushes;
                    let at = std::array::from_fn(|i| from[i] + (mouth[i] - from[i]) * share);
                    place(world, &wolf.body, at, [0.0, yaw, 0.0]);
                }
                if over {
                    place(world, &wolf.body, sunk(&wolf.body), wolf.body.angles);
                    play(world, tick, "evt_wolfhead_eat", 2046, wolf.origin);
                    effect(
                        world,
                        tick,
                        "maps/zombie_alcatraz/fx_alcatraz_soul_charge_impact",
                        ahead(30.0, 0.0),
                    );
                    let side = was - stage::PULLS;
                    is = stage::CHEWS + side;
                    host.until_ms = now + CHEWS_MS[usize::from(side)];
                }
            }
            stage::CHEWS..stage::LEAVES if over => {
                host.body = None;
                host.eaten += 1;
                diag::info!(Sim, "zombies: dog {} had {} of {EATS}", i + 1, host.eaten);
                if host.eaten < EATS {
                    is = stage::WAITS;
                } else {
                    play(world, tick, "evt_wolfhead_depart", 2046, wolf.origin);
                    (is, host.until_ms) = (stage::LEAVES, now + LEAVES_MS);
                    host.glow_ms = now;
                }
            }
            stage::LEAVES if over => {
                is = stage::GONE;
                place(world, &wolf.head, sunk(&wolf.head), wolf.head.angles);
                if let Some(clip) = &wolf.clip {
                    solid(world, clip, false);
                }
                if let Some(sign) = &wolf.sign {
                    place(world, sign, sunk(sign), sign.angles);
                }
            }
            _ => {}
        }
        // The hole it looks out of burns.
        if (stage::ARRIVES..stage::GONE).contains(&is) && now >= host.glow_ms {
            host.glow_ms = now + 4_500;
            let name = match is {
                stage::ARRIVES => "maps/zombie_alcatraz/fx_alcatraz_portal_hell",
                stage::LEAVES => "maps/zombie_alcatraz/fx_alcatraz_portal_hell_close",
                _ => "maps/zombie_alcatraz/fx_alcatraz_portal_hell_loop",
            };
            let facing = [cos, sin, 0.0];
            effect_facing(world, tick, name, ahead(-2.5, -24.0), facing);
        }
        z.host.wolves.wolves[i] = host;
        z.view.wolves[i] = is;
        if was == stage::LEAVES && ready(z) {
            diag::info!(Sim, "zombies: the tomahawk is out");
            if let Some(door) = &map.second.wolves.door {
                solid(world, door, false);
            }
            if let Some(axe) = &map.second.wolves.axe {
                place(world, axe, axe.origin, axe.angles);
            }
            z.host.recheck_doors_ms = Some(now + 100);
        }
    }
}

/// Damage of one hit in `round`; the first ones thrown always kill.
fn bite(round: u16, better: bool) -> i32 {
    if better || round < 15 { CERTAIN } else { 1_000 }
}

fn fly(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let round = z.view.round;
    let mut flights = std::mem::take(&mut z.host.wolves.flights);
    for number in world.projectile_numbers() {
        if flights.iter().any(|f| f.number == number) {
            continue;
        }
        let Some(p) = world.projectile_by_number(number) else {
            continue;
        };
        let name = world.weapon_script_name(p.weapon);
        if name.contains("tomahawk_zm") {
            flights.push(Flight {
                number,
                by: p.owner,
                better: name == BETTER_AXE,
                after: Vec::new(),
                turns_ms: now + AXE_FLIES_MS,
                turned: false,
            });
        }
    }
    flights.retain_mut(|flight| {
        let Some(p) = world.projectile_by_number(flight.number) else {
            // Lost, or picked up where it lay.
            let holders = &mut z.host.wolves.holders;
            if let Some(holder) = holders.iter_mut().find(|h| h.id == flight.by) {
                holder.back_ms = Some(now + AXE_RESTS_MS);
            }
            return false;
        };
        let at = p.origin_at(now);
        let (still, flies) = (
            math_iw4::vec3_length(p.velocity_at(now)) < 40.0,
            flight.by,
        );
        reckoning::axe_at(world, tick, z, flies, at);
        let holder = z.host.wolves.holders.iter_mut().find(|h| h.id == flight.by);
        // Into the pit with it.
        if let Some(holder) = holder.filter(|h| {
            h.kills >= KILLS_FOR_BETTER && !flight.better && z.map.second.wolves.pit.holds(at)
        }) && round >= BETTER_FROM
        {
            holder.given = Some(round);
            world.remove_projectile_by_number(flight.number);
            play(world, tick, "zmb_easteregg_scream", 2046, at);
            diag::info!(Sim, "zombies: a tomahawk goes into the pit");
            if let Some(axe) = axe_of(world, flight.by)
                && let Some(ps) = world.player_mut(flight.by)
            {
                for gun in &mut ps.weapons {
                    if *gun as u32 == axe {
                        *gun = 0;
                    }
                }
            }
            return false;
        }
        let list = world.creatures.list.iter();
        let mut dead: Vec<(u32, f32)> = list
            .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
            .map(|c| (c.view.id, c.view.origin))
            .map(|(id, o)| (id, dist2([o[0], o[1], o[2] + 40.0], at)))
            .collect();
        dead.sort_by(|a, b| a.1.total_cmp(&b.1));
        if !flight.turned {
            let hit = dead.first().is_some_and(|d| d.1 < 70.0 * 70.0);
            if !hit && !still && now < flight.turns_ms {
                return true;
            }
            flight.turned = true;
            flight.turns_ms = now + 4_000;
            if hit {
                let near = dead.iter().filter(|d| d.1 < AXE_REACH * AXE_REACH);
                flight.after = near.take(5).map(|d| d.0).collect();
            }
        }
        // Whatever lies near by comes along.
        let home = world.player(flight.by).map(|ps| ps.origin);
        for gift in &mut world.creatures.list {
            if gift.view.kind == CreatureKind::PowerUp
                && usize::from(gift.view.look) < PowerUp::ALL.len()
                && dist2(gift.view.origin, at) < 130.0 * 130.0
            {
                gift.view.origin = at;
            }
        }
        let next = flight.after.first().copied();
        let head = next.and_then(|id| {
            let c = world.creatures.list.iter().find(|c| c.view.id == id)?;
            let o = c.view.origin;
            c.alive().then_some([o[0], o[1], o[2] + 58.0])
        });
        if next.is_some() && head.is_none() {
            flight.after.remove(0);
            return true;
        }
        let Some(to) = head.or(home.map(|o| [o[0], o[1], o[2] + 48.0])) else {
            world.remove_projectile_by_number(flight.number);
            return false;
        };
        let way: [f32; 3] = std::array::from_fn(|i| to[i] - at[i]);
        let long = math_iw4::vec3_length(way);
        if long < AXE_SPEED * 0.05 || now > flight.turns_ms {
            if let Some(id) = next.filter(|_| now <= flight.turns_ms) {
                flight.after.remove(0);
                let name = if flight.better {
                    "weapon/tomahawk/fx_tomahawk_impact_ug"
                } else {
                    "weapon/tomahawk/fx_tomahawk_impact"
                };
                effect(world, tick, name, to);
                play(world, tick, "wpn_tomahawk_imp_zombie", 2046, to);
                diag::info!(Sim, "zombies: a tomahawk strikes {id}");
                z.host
                    .wolves
                    .struck
                    .push((id, flight.by, bite(round, flight.better)));
                return true;
            }
            world.remove_projectile_by_number(flight.number);
            play(
                world,
                tick,
                "wpn_tomahawk_catch_plr",
                flight.by.0 as i32,
                to,
            );
            let holders = &mut z.host.wolves.holders;
            if let Some(holder) = holders.iter_mut().find(|h| h.id == flight.by) {
                holder.back_ms = Some(now + AXE_RESTS_MS);
            }
            return false;
        }
        if let Some(p) = world.projectile_mut_by_number(flight.number) {
            p.velocity = std::array::from_fn(|i| way[i] / long * AXE_SPEED);
            p.origin = at;
            p.live = false;
            p.pos.tr_type = entity_iw4::TR_LINEAR;
            p.pos.tr_time = now;
            p.pos.tr_base = at;
            p.pos.tr_delta = p.velocity;
        }
        true
    });
    z.host.wolves.flights = flights;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.host.wolves.wolves.is_empty() {
        return;
    }
    for id in std::mem::take(&mut z.host.wolves.taken) {
        crate::creatures::take_away(world, id);
    }
    hungry(world, tick, z, now);
    fly(world, tick, z, now);
    let (round, resting) = (z.view.round, z.view.phase == ZombiesPhase::Break);
    let mut ready_again = Vec::new();
    for holder in &mut z.host.wolves.holders {
        if holder.given.is_some_and(|r| round > r || resting) {
            (holder.given, holder.better) = (None, true);
            diag::info!(
                Sim,
                "zombies: client {} can have the better one",
                holder.id.0
            );
        }
        if holder.back_ms.is_some_and(|at| now >= at) {
            holder.back_ms = None;
            ready_again.push(holder.id);
        }
    }
    for id in ready_again {
        if let Some(axe) = axe_of(world, id) {
            fill_ammo(world, id, Some(axe));
            play(
                world,
                tick,
                "wpn_tomahawk_cooldown_done",
                id.0 as i32,
                [0.0; 3],
            );
        }
    }
}

/// The blows of this tick, dealt with the match's state in the world.
pub(super) fn strike(world: &mut FrameWorld, tick: Tick) {
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    for (id, by, damage) in std::mem::take(&mut z.host.wolves.struck) {
        crate::creatures::struck(world, tick, id, by, damage);
        let dead = !world
            .creatures
            .list
            .iter()
            .any(|c| c.view.id == id && c.alive());
        let Some(z) = world.zombies.as_mut().filter(|_| dead) else {
            continue;
        };
        if let Some(holder) = z.host.wolves.holders.iter_mut().find(|h| h.id == by) {
            holder.kills = holder.kills.saturating_add(1);
            if holder.kills == KILLS_FOR_BETTER {
                play(world, tick, "zmb_easteregg_scream", by.0 as i32, [0.0; 3]);
            }
        }
    }
}

/// Testing: enough kills for the pit.
pub(super) fn enough(z: &mut Zombies) {
    for holder in &mut z.host.wolves.holders {
        holder.kills = KILLS_FOR_BETTER;
    }
}

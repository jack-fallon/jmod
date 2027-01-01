//! Where Origins hides the parts of its staffs: with the first
//! Panzersoldat, in a plane, behind a generator, and under the ground. And
//! what else digging turns up.

use super::plan::{Portals, Stand};
use super::*;

const PLANE: u8 = 91;
const SHOVEL: u8 = 92;
const MOUND: u8 = 93;
/// The guns that come out of the ground, in this order.
const GUNS: [&str; 9] = [
    "ballista_zm",
    "c96_zm",
    "870mcs_zm",
    "dsr50_zm",
    "srm1216_zm",
    "ak74u_zm",
    "ksg_zm",
    "mp40_zm",
    "mp44_zm",
];
const GUN_LOOKS: u8 = 94;
/// The first three are common; the last four take a golden shovel.
const COMMON: usize = 3;
const PLAIN: usize = 5;
const GUN_LIES_MS: i32 = 12_000;
const GOLDEN_AFTER: u16 = 30;
const MOST_MOUNDS: usize = 15;
const FLIES: f32 = 1_500.0;
const GROWS_MS: i32 = 3_000;

const FROM_PANZER: &str = "elemental_staff_fire_lower_staff";
const FROM_PLANE: &str = "elemental_staff_fire_middle_staff";
const FROM_CHURCH: &str = "elemental_staff_fire_upper_staff";
/// From the ground of the bunkers, the field and the village.
const DUG: [(&str, &str); 3] = [
    ("elemental_staff_water_upper_staff", "zone_bunker"),
    ("elemental_staff_water_middle_staff", "zone_nml"),
    ("elemental_staff_water_lower_staff", "zone_village"),
];

#[derive(Clone, Copy, Debug)]
struct Mound {
    spot: usize,
    body: u32,
    since_ms: i32,
}

#[derive(Clone, Copy, Debug)]
struct Find {
    weapon: u32,
    body: u32,
    at: [f32; 3],
    until_ms: i32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Digger {
    id: ClientId,
    dug: u16,
    /// Bad finds one after another.
    unlucky: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Plane {
    Waits(u16),
    Flies {
        body: u32,
        along: f32,
    },
    /// Its part comes down: the light it is, from where, since when.
    Falls(u32, [f32; 3], i32),
    Gone,
}

#[derive(Clone, Debug)]
pub(super) struct RelicHost {
    shovels: Vec<([f32; 3], u32)>,
    mounds: Vec<Mound>,
    finds: Vec<Find>,
    diggers: Vec<Digger>,
    plane: Plane,
    round: u16,
    misses: [u8; 3],
    rare: bool,
}

impl Default for RelicHost {
    fn default() -> Self {
        Self {
            shovels: Vec::new(),
            mounds: Vec::new(),
            finds: Vec::new(),
            diggers: Vec::new(),
            plane: Plane::Waits(0),
            round: 0,
            misses: [0, 0, 2],
            rare: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RelicUse {
    Shovel(usize),
    Dig(usize),
    /// There is something, but no shovel.
    NoShovel,
    Gun(usize, u32),
}

impl RelicUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Shovel(_) => 60,
            Self::Dig(_) | Self::Gun(..) => 61,
            Self::NoShovel => 62,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    z.host.relics = RelicHost::default();
    let Some(portals) = &map.second.portals else {
        return;
    };
    for part in [FROM_PANZER, FROM_PLANE, FROM_CHURCH]
        .into_iter()
        .chain(DUG.map(|d| d.0))
    {
        benches::put_away(world, z, part);
    }
    for group in &portals.shovels {
        let (at, yaw) = group[world.combat_rng_mut().next_index(group.len())];
        let body = staffs::stands(world, SHOVEL, at, yaw, now);
        z.host.relics.shovels.push((at, body));
    }
    for (i, (_, first)) in portals.mounds.iter().enumerate() {
        if *first {
            heaps(world, z, portals, i, now);
        }
    }
}

fn heaps(world: &mut FrameWorld, z: &mut Zombies, portals: &Portals, spot: usize, now: i32) {
    let ([x, y, up], yaw) = portals.mounds[spot].0;
    let body = staffs::stands(world, MOUND, [x, y, up - 40.0], yaw, now);
    z.host.relics.mounds.push(Mound {
        spot,
        body,
        since_ms: now,
    });
}

fn digger(z: &Zombies, id: ClientId) -> Option<&Digger> {
    z.host.relics.diggers.iter().find(|d| d.id == id)
}

/// A shovel, and a golden one, as the corner of the screen shows them.
pub(super) fn shovel_bits(z: &Zombies, id: ClientId) -> u32 {
    match digger(z, id) {
        Some(d) if d.dug >= GOLDEN_AFTER => 1 << 30,
        Some(_) => 1 << 31,
        None => 0,
    }
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], f32, RelicUse)> {
    let Some(portals) = &z.map.second.portals else {
        return Vec::new();
    };
    let host = &z.host.relics;
    let digs = digger(z, id).is_some();
    let mut out = Vec::new();
    for (i, (at, _)) in host.shovels.iter().enumerate().filter(|_| !digs) {
        out.push((*at, 76.0, RelicUse::Shovel(i)));
    }
    for (i, mound) in host.mounds.iter().enumerate() {
        let what = if digs {
            RelicUse::Dig(i)
        } else {
            RelicUse::NoShovel
        };
        out.push((portals.mounds[mound.spot].0.0, 90.0, what));
    }
    for (i, find) in host.finds.iter().enumerate() {
        out.push((find.at, 90.0, RelicUse::Gun(i, find.body)));
    }
    out
}

/// The gun the find on `body` is.
pub(super) fn gun_of(z: &Zombies, body: u32) -> u32 {
    let find = z.host.relics.finds.iter().find(|f| f.body == body);
    find.map_or(0, |f| f.weapon)
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: RelicUse,
    now: i32,
) {
    match what {
        RelicUse::NoShovel => {}
        RelicUse::Shovel(i) => {
            if i >= z.host.relics.shovels.len() {
                return;
            }
            let (at, body) = z.host.relics.shovels.remove(i);
            crate::creatures::take_away(world, body);
            z.host.relics.diggers.push(Digger {
                id,
                ..Digger::default()
            });
            play(world, tick, "zmb_craftable_pickup", 2046, at);
            say(world, tick, id, "pickup_shovel", 100);
            diag::info!(Sim, "zombies: client {} has a shovel", id.0);
        }
        RelicUse::Dig(i) => {
            if i < z.host.relics.mounds.len() {
                let mound = z.host.relics.mounds.remove(i);
                crate::creatures::take_away(world, mound.body);
                digs(world, tick, z, id, mound.spot, now);
            }
        }
        RelicUse::Gun(i, body) => {
            if z.host.relics.finds.get(i).is_none_or(|f| f.body != body) {
                return;
            }
            let weapon = gun_of(z, body);
            z.host.relics.finds.remove(i);
            crate::creatures::take_away(world, body);
            if weapon != 0 {
                hand_gun(world, tick, id, weapon, z.room(id));
            }
        }
    }
}

/// The part of the ice staff that comes up at `at`, if any does.
fn part_here(world: &mut FrameWorld, z: &mut Zombies, at: [f32; 3]) -> Option<&'static str> {
    let zone = z.map.zone_at([at[0], at[1], at[2] + 32.0])?;
    let zone = z.map.zones[zone].name.clone();
    let i = DUG
        .iter()
        .position(|(_, in_zone)| zone.starts_with(in_zone))?;
    if !weather::snows(z) || !benches::is_away(z, DUG[i].0) {
        return None;
    }
    // One in one, one in two, one in three: backwards, so that it gets
    // likelier with every miss.
    let misses = &mut z.host.relics.misses[i];
    let chance = 100 - 100 / (usize::from(*misses) + 1);
    let roll = world.combat_rng_mut().next_index(100);
    if roll < chance || *misses > 3 {
        return Some(DUG[i].0);
    }
    *misses += 1;
    None
}

fn digs(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, spot: usize, now: i32) {
    let map = Arc::clone(&z.map);
    let Some((at, _)) = map.second.portals.as_ref().map(|p| p.mounds[spot].0) else {
        return;
    };
    play(world, tick, "evt_dig", 2046, at);
    effect(world, tick, "maps/zombie_tomb/fx_tomb_shovel_dig", at);
    let Some(d) = z.host.relics.diggers.iter().position(|d| d.id == id) else {
        return;
    };
    let was = z.host.relics.diggers[d];
    let golden = was.dug >= GOLDEN_AFTER;
    z.host.relics.diggers[d].dug = was.dug.saturating_add(1);
    if was.dug + 1 == GOLDEN_AFTER {
        play(world, tick, "zmb_squest_golden_anything", id.0 as i32, at);
    }
    if let Some(part) = part_here(world, z, at) {
        benches::release(world, z, part, |_| [at[0], at[1], at[2] + 32.0]);
        play(world, tick, "evt_staff_digup", 2046, at);
        say(world, tick, id, "dig_staff_part", 100);
        diag::info!(Sim, "zombies: {part} comes out of the ground");
        return;
    }
    let mut roll = |n: usize| world.combat_rng_mut().next_index(n);
    let sure = was.dug == 0 || was.unlucky >= 3;
    let good = match (sure, golden) {
        (true, _) => 100,
        (_, true) => 70,
        _ => 50,
    };
    let (is_good, coin) = (roll(100) <= good, roll(2) == 0);
    z.host.relics.diggers[d].unlucky = if sure {
        0
    } else {
        was.unlucky + u8::from(!is_good)
    };
    match (is_good, coin) {
        (false, true) => {
            say(world, tick, id, "dig_grenade", 50);
            tosses(world, tick, id, at);
        }
        (false, false) => {
            say(world, tick, id, "dig_zombie", 50);
            climbs_out(world, tick, z, at, now);
        }
        (true, true) => pays(world, tick, z, id, at, golden),
        (true, false) => {
            let gun = match (roll(100) < 90, golden) {
                (true, _) => roll(COMMON),
                (_, true) => COMMON + roll(GUNS.len() - COMMON),
                _ => COMMON + roll(PLAIN - COMMON),
            };
            let at = [at[0], at[1], at[2] + 40.0];
            let yaw = world.player(id).map_or(0.0, |ps| ps.viewangles[1] + 90.0);
            let body = staffs::stands(world, GUN_LOOKS + gun as u8, at, yaw, now);
            play(world, tick, "evt_weapon_digup", 2046, at);
            say(world, tick, id, "dig_gun", 50);
            z.host.relics.finds.push(Find {
                weapon: first_of(world, &[GUNS[gun]]).unwrap_or(0),
                body,
                at,
                until_ms: now + GUN_LIES_MS,
            });
            diag::info!(Sim, "zombies: {} comes out of the ground", GUNS[gun]);
        }
    }
}

fn tosses(world: &mut FrameWorld, tick: Tick, id: ClientId, at: [f32; 3]) {
    let frag = spawn_frag(world);
    play(world, tick, "evt_grenade_digup", 2046, at);
    let up = [at[0], at[1], at[2] + 12.0];
    crate::equipment::spawn_grenade_projectile(
        world,
        id,
        frag,
        tick,
        up,
        [-90.0, 0.0, 0.0],
        [0.0; 3],
        crate::equipment::GrenadeLaunchKind::Dropped,
    );
    diag::info!(Sim, "zombies: a grenade comes out of the ground");
}

fn climbs_out(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Zombie,
            owner: NO_OWNER,
            origin: standing_room(world, at).unwrap_or(at),
            ..Creature::default()
        },
        health: plan::zombie_health(u32::from(z.view.round)),
        damage: z.map.rules.zombie_damage(),
        gait: CreatureAnim::Run,
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    set_gait_in(&mut body, true);
    body.play(CreatureAnim::Rise);
    body.busy_until_ms = now + RISE_MS;
    play(world, tick, "evt_zombie_dig_dirt", 2046, at);
    crate::creatures::spawn(world, body);
    diag::info!(Sim, "zombies: one comes out of the ground");
}

fn pays(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    at: [f32; 3],
    golden: bool,
) {
    let rare = world.combat_rng_mut().next_index(100) >= 80 && !z.host.relics.rare;
    z.host.relics.rare = rare;
    if rare && world.combat_rng_mut().next_index(3) == 0 {
        say(world, tick, id, "dig_powerup", 50);
        let now = z.host.now_ms;
        boxes::bleeds(world, tick, z, at, now);
        return;
    }
    if rare {
        let most = if golden { 4 } else { 2 };
        let what = [
            PowerUp::Nuke,
            PowerUp::DoublePoints,
            PowerUp::InstaKill,
            PowerUp::MaxAmmo,
        ][world.combat_rng_mut().next_index(most)];
        say(world, tick, id, "dig_powerup", 50);
        drop_power_up(world, tick, what, at);
        return;
    }
    let points = (1 + world.combat_rng_mut().next_index(5) as i32) * 50;
    if let Some(player) = z.player_mut(id) {
        player.points = player.points.saturating_add(points);
    }
    play(world, tick, "zmb_cha_ching", 2046, at);
    say(world, tick, id, "dig_cash", 50);
    diag::info!(Sim, "zombies: {points} points come out of the ground");
}

/// The first Panzersoldat to fall leaves a part.
pub(super) fn panzer_falls(world: &mut FrameWorld, z: &mut Zombies, at: [f32; 3]) {
    benches::release(world, z, FROM_PANZER, |_| [at[0], at[1], at[2] + 32.0]);
}

/// Testing: a shovel, then the plane, then the gems.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    if digger(z, id).is_none() && !z.host.relics.shovels.is_empty() {
        use_it(world, tick, z, id, RelicUse::Shovel(0), now);
        return;
    }
    if z.host.relics.plane == Plane::Waits(0) {
        z.host.relics.plane = Plane::Waits(1);
        return;
    }
    portals::hurry(world, tick, z, now);
}

/// How far round each leg of the flight is, and altogether.
pub(super) fn round_trip(flight: &[[f32; 3]]) -> f32 {
    (0..flight.len())
        .map(|i| dist2(flight[i], flight[(i + 1) % flight.len()]).sqrt())
        .sum()
}

/// Where the plane is that far along, in a smooth line by its marks.
pub(super) fn flown(flight: &[[f32; 3]], mut along: f32) -> [f32; 3] {
    let n = flight.len();
    let mut i = 0;
    loop {
        let leg = dist2(flight[i], flight[(i + 1) % n]).sqrt().max(1.0);
        if along < leg || i + 1 == n {
            let t = (along / leg).min(1.0);
            let p = |k: usize, a: usize| flight[(i + n + k - 1) % n][a];
            return std::array::from_fn(|a| {
                let (p0, p1, p2, p3) = (p(0, a), p(1, a), p(2, a), p(3, a));
                0.5 * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t)
            });
        }
        along -= leg;
        i += 1;
    }
}

fn flies(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    portals: &Portals,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let flight = &portals.flight;
    if flight.len() < 4 {
        return;
    }
    z.host.relics.plane = match z.host.relics.plane {
        Plane::Waits(0) => {
            // It comes the round after the village is open.
            let mut doors = z.map.doors.iter().zip(&z.view.open);
            let village = doors.any(|(d, open)| *open && d.opens("activate_zone_village_0"));
            Plane::Waits(if village { z.view.round + 1 } else { 0 })
        }
        Plane::Waits(round) if z.view.round < round => Plane::Waits(round),
        Plane::Waits(_) => {
            diag::info!(Sim, "zombies: a plane with something aboard is up");
            Plane::Flies {
                body: staffs::stands(world, PLANE, flight[0], 0.0, now),
                along: 0.0,
            }
        }
        Plane::Flies { body, along } => {
            let along =
                (along + FLIES * crate::MATCH_TICK_MS as f32 / 1_000.0) % round_trip(flight);
            let at = flown(flight, along);
            let on = flown(flight, (along + 60.0) % round_trip(flight));
            crate::creatures::moves_to(world, body, at);
            crate::creatures::faces(world, body, on);
            let bounds = (at.map(|a| a - 190.0), at.map(|a| a + 190.0));
            if heard
                .iter()
                .any(|(_, what)| secrets::strikes_high(world, what, bounds))
            {
                crate::creatures::take_away(world, body);
                effect(world, tick, "maps/zombie_tomb/fx_tomb_explo_airplane", at);
                play(world, tick, "zmb_zombieblood_3rd_plane_explode", 2046, at);
                diag::info!(Sim, "zombies: the plane is shot down");
                Plane::Falls(staffs::stands(world, 83, at, 0.0, now), at, now)
            } else {
                Plane::Flies { body, along }
            }
        }
        Plane::Falls(body, from, since) => {
            let to = benches::home_of(z, FROM_PLANE).unwrap_or(from);
            let share = ((now - since) as f32 / 5_000.0).min(1.0);
            let at = std::array::from_fn(|a| from[a] + (to[a] - from[a]) * share);
            crate::creatures::moves_to(world, body, at);
            if share < 1.0 {
                Plane::Falls(body, from, since)
            } else {
                crate::creatures::take_away(world, body);
                benches::release(world, z, FROM_PLANE, |home| home);
                Plane::Gone
            }
        }
        Plane::Gone => Plane::Gone,
    };
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    heard: &[(String, secrets::Heard)],
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(portals) = &map.second.portals else {
        return;
    };
    flies(world, tick, z, portals, heard, now);
    // The church's generator gives up its part.
    if benches::is_away(z, FROM_CHURCH)
        && let Some(home) = benches::home_of(z, FROM_CHURCH)
    {
        let generators = map.second.generators.iter().enumerate();
        let church = generators
            .min_by(|a, b| flat(a.1.origin, home).total_cmp(&flat(b.1.origin, home)))
            .map(|(i, _)| i);
        let ours = |i: usize| z.view.generators.get(i).is_some_and(|g| g.ours);
        if church.is_some_and(ours) {
            benches::release(world, z, FROM_CHURCH, |home| home);
            diag::info!(Sim, "zombies: the church gives up a part");
        }
    }
    for mound in z.host.relics.mounds.clone() {
        let ([x, y, up], _) = portals.mounds[mound.spot].0;
        let share = ((now - mound.since_ms) as f32 / GROWS_MS as f32).min(1.0);
        if share < 1.0 || now - mound.since_ms < GROWS_MS + 100 {
            let at = [x, y, up - 40.0 * (1.0 - share)];
            crate::creatures::moves_to(world, mound.body, at);
        }
    }
    let mut finds = std::mem::take(&mut z.host.relics.finds);
    finds.retain(|f| {
        if now >= f.until_ms {
            crate::creatures::take_away(world, f.body);
        } else {
            let left = (f.until_ms - now) as f32 / GUN_LIES_MS as f32;
            let at = [f.at[0], f.at[1], f.at[2] - 40.0 * (1.0 - left)];
            crate::creatures::moves_to(world, f.body, at);
        }
        now < f.until_ms
    });
    z.host.relics.finds = finds;
    if z.view.round != z.host.relics.round {
        let first = std::mem::replace(&mut z.host.relics.round, z.view.round) == 0;
        if !first {
            more_mounds(world, z, portals, now);
        }
    }
}

/// A round's end heaps up some more.
fn more_mounds(world: &mut FrameWorld, z: &mut Zombies, portals: &Portals, now: i32) {
    let snows = weather::snows(z);
    let most = match (snows, weather::rains(z)) {
        (true, _) => 0,
        (_, true) => 5,
        _ => 3,
    };
    let taken = |z: &Zombies, i: usize| z.host.relics.mounds.iter().any(|m| m.spot == i);
    let mut free: Vec<usize> = (0..portals.mounds.len()).collect();
    for i in (1..free.len()).rev() {
        free.swap(i, world.combat_rng_mut().next_index(i + 1));
    }
    free.retain(|i| !taken(z, *i));
    for spot in free.iter().take(most) {
        if z.host.relics.mounds.len() <= MOST_MOUNDS {
            heaps(world, z, portals, *spot, now);
        }
    }
    // With snow there are two where a part of the ice staff may be.
    for (part, in_zone) in DUG {
        if !snows || !benches::is_away(z, part) {
            continue;
        }
        let here = |z: &Zombies, i: usize| {
            let ([x, y, up], _): Stand = portals.mounds[i].0;
            let zone = z.map.zone_at([x, y, up + 32.0]);
            zone.is_some_and(|zone| z.map.zones[zone].name.starts_with(in_zone))
        };
        let there = z.host.relics.mounds.iter().filter(|m| here(z, m.spot));
        let lacks = 2_usize.saturating_sub(there.count());
        let spots: Vec<usize> = free
            .iter()
            .copied()
            .filter(|i| !taken(z, *i) && here(z, *i))
            .take(lacks)
            .collect();
        for spot in spots {
            heaps(world, z, portals, spot, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plane_flies_by_its_marks() {
        let flight = [
            [0.0, 0.0, 10.0],
            [100.0, 0.0, 10.0],
            [100.0, 100.0, 10.0],
            [0.0, 100.0, 10.0],
        ];
        assert_eq!(round_trip(&flight), 400.0);
        assert_eq!(flown(&flight, 0.0), flight[0]);
        assert_eq!(flown(&flight, 200.0), flight[2]);
        assert_eq!(flown(&flight, 400.0), flight[0]);
    }
}

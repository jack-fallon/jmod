//! Mob of the Dead's warden. He comes every few rounds, hunts whoever is
//! near, and else locks up the machines around them, which it then costs to
//! open again. His helmet takes five shots to knock off, and he answers
//! with gas; only his bare head feels a shot in full.

use super::*;

const HEALTH_STEP: f32 = 1_000.0;
const HEALTH_MOST: f32 = 5_000.0;
const HELMET_SHOTS: u8 = 5;
/// How much of a shot he feels, and of a shotgun's.
const FEELS: f32 = 0.1;
const FEELS_SHOT: f32 = 0.15;
const STRIKES_FOR: i32 = 99;
const FIRST_ROUNDS: [usize; 2] = [4, 7];
const COMES_MS: [i32; 2] = [10_000, 60_000];
const TELLS_MS: i32 = 3_000;
const SENT_OFF_MS: i32 = 5_000;
/// Nearer than this he goes for whoever it is.
const PROVOKED: f32 = 128.0;
const LOCK_COST: i32 = 2_000;
const LOCK_TIMES: i32 = 3;
const GAS_MS: i32 = 7_000;
const GAS_REACH: f32 = 64.0;
const GAS_BLURS_MS: i32 = 1_500;
const SEES_EVERY_MS: i32 = 1_000;
/// On the bridge there are more of him each time.
const MOST: usize = 4;

/// What he shuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shut {
    Perk(usize),
    Chest(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Doing {
    #[default]
    Hunts,
    /// On his way to shut that.
    Goes(Shut, [f32; 3]),
    Shuts(Shut, i32),
    /// The gas falls from his hands then.
    Gas(i32),
}

#[derive(Clone, Debug, Default)]
struct Warden {
    id: u32,
    helmet: bool,
    hits: u8,
    doing: Doing,
    looks_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BrutusHost {
    next_round: Option<u16>,
    seen_round: u16,
    /// Rounds he has come in, for his strength.
    count: u16,
    count_round: u16,
    /// When and where he appears, and with what of his strength.
    coming: Vec<(i32, [f32; 3], Option<(i32, bool, u8)>)>,
    due_ms: Option<i32>,
    here: Vec<Warden>,
    gas: Vec<([f32; 3], i32)>,
    shut: Vec<(Shut, i32)>,
    times: Vec<(Shut, i32)>,
    glows_ms: i32,
    struck: Vec<(u32, ClientId, i32, plan::Hit)>,
}

fn is_here(z: &Zombies) -> bool {
    !z.map.second.wardens.is_empty()
}

/// Nobody of his kind is here or on his way.
pub(super) fn are_gone(z: &Zombies) -> bool {
    z.host.brutus.here.is_empty() && z.host.brutus.coming.is_empty()
}

pub(super) fn cost(z: &Zombies, what: Shut) -> Option<i32> {
    let mut shut = z.host.brutus.shut.iter();
    shut.find(|s| s.0 == what).map(|s| s.1)
}

fn spot_of(z: &Zombies, what: Shut) -> ([f32; 3], bool) {
    match what {
        Shut::Perk(i) => (z.map.perks[i].origin, true),
        Shut::Chest(i) => (z.map.chests[i].origin, false),
    }
}

pub(super) fn offers(z: &Zombies) -> impl Iterator<Item = ([f32; 3], Shut)> + '_ {
    let shut = z.host.brutus.shut.iter();
    shut.map(|(what, _)| (spot_of(z, *what).0, *what))
}

pub(super) fn open(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, what: Shut) {
    let Some(cost) = cost(z, what) else { return };
    if pay(world, tick, z, id, cost) {
        z.host.brutus.shut.retain(|s| s.0 != what);
        let at = spot_of(z, what).0;
        play(world, tick, "zmb_cha_ching", 2046, at);
    }
}

fn strength(z: &mut Zombies) -> i32 {
    let players = z.view.players.len();
    let share = if players > 1 {
        players as f32 * 0.75
    } else {
        1.0
    };
    let round = z.view.round;
    let host = &mut z.host.brutus;
    if host.count == 0 || round > host.count_round {
        host.count += 1;
        host.count_round = round;
    }
    ((HEALTH_STEP * f32::from(host.count)).min(HEALTH_MOST) * share) as i32
}

/// The best of his places: near whoever it is he comes for.
fn place_for(world: &mut FrameWorld, z: &Zombies) -> Option<[f32; 3]> {
    let players: Vec<[f32; 3]> = world
        .players_on_foot()
        .iter()
        .filter(|p| z.player(p.0).is_some_and(|p| !p.down && p.spirit == 0))
        .map(|p| p.1)
        .collect();
    if players.is_empty() {
        return None;
    }
    let open = z.map.live_zones(&players, &z.view.open, z.view.power);
    let mut spots: Vec<([f32; 3], f32)> = z
        .map
        .second
        .wardens
        .iter()
        .filter(|at| {
            z.map
                .zone_at([at[0], at[1], at[2] + 40.0])
                .is_some_and(|zone| open[zone])
        })
        .filter_map(|at| {
            let near = players
                .iter()
                .filter(|p| (p[2] - at[2]).abs() < 200.0)
                .map(|p| flat(*p, *at));
            let near = near.min_by(f32::total_cmp)?;
            (near > 160.0).then_some((*at, near))
        })
        .collect();
    spots.sort_by(|a, b| a.1.total_cmp(&b.1));
    spots.truncate(2);
    let n = spots.len();
    (n > 0).then(|| spots[world.combat_rng_mut().next_index(n)].0)
}

/// He is on his way; whether there is anywhere for him to come.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: Option<[f32; 3]>,
    now: i32,
) -> bool {
    if !is_here(z) {
        return false;
    }
    let Some(at) = at.or_else(|| place_for(world, z)) else {
        return false;
    };
    play(world, tick, "zmb_ai_brutus_prespawn", 2046, at);
    z.host.brutus.coming.push((now + TELLS_MS, at, None));
    true
}

fn appear(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    at: [f32; 3],
    before: Option<(i32, bool, u8)>,
    now: i32,
) {
    let whole = strength(z);
    let (health, helmet, hits) = before.unwrap_or((whole, true, 0));
    let origin = standing_room(world, at).unwrap_or(at);
    let toward = world
        .players_on_foot()
        .iter()
        .map(|p| p.1)
        .min_by(|a, b| flat(*a, origin).total_cmp(&flat(*b, origin)))
        .unwrap_or(origin);
    let yaw = (toward[1] - origin[1])
        .atan2(toward[0] - origin[0])
        .to_degrees();
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Brutus,
            owner: NO_OWNER,
            origin,
            angles: [0.0, yaw],
            look: u8::from(!helmet),
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health,
        damage: STRIKES_FOR,
        gait: CreatureAnim::Run,
        ..CreatureBody::default()
    };
    set_gait_in(&mut body, true);
    let Some(id) = crate::creatures::spawn(world, body) else {
        return;
    };
    crate::creatures::does(world, id, CreatureAnim::Rise, now);
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_brut_spawn",
        origin,
    );
    play(world, tick, "zmb_ai_brutus_spawn", 2046, origin);
    announce(world, tick, "zmb_ai_brutus_spawn_2d");
    z.host.brutus.here.push(Warden {
        id,
        helmet,
        hits,
        looks_ms: now + 1_000,
        ..Warden::default()
    });
    diag::info!(
        Sim,
        "zombies: the warden is here at {origin:.0?}, {health} strong"
    );
}

pub(crate) fn struck(
    world: &mut FrameWorld,
    id: u32,
    attacker: ClientId,
    damage: i32,
    hit: plan::Hit,
) {
    if let Some(z) = world.zombies.as_mut() {
        z.host.brutus.struck.push((id, attacker, damage, hit));
    }
}

/// A ghost's lightning sends him elsewhere for a while.
pub(super) fn shoo(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: u32, now: i32) -> bool {
    let Some(i) = z.host.brutus.here.iter().position(|w| w.id == id) else {
        return false;
    };
    let warden = z.host.brutus.here.remove(i);
    let Some((at, health)) = crate::creatures::whole(world, id) else {
        return true;
    };
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_afterlife_zmb_tport",
        at,
    );
    crate::creatures::take_away(world, id);
    let next = place_for(world, z).unwrap_or(at);
    let keeps = Some((health, warden.helmet, warden.hits));
    z.host.brutus.coming.push((now + SENT_OFF_MS, next, keeps));
    true
}

fn hurt(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (id, by, damage, hit): (u32, ClientId, i32, plan::Hit),
    now: i32,
) {
    let Some(i) = z.host.brutus.here.iter().position(|w| w.id == id) else {
        return;
    };
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        return;
    };
    let certain = now < z.view.insta_kill_until_ms || z.host.one_shot;
    let held = world.player(by).map_or(0, |ps| ps.weapon);
    let shot = {
        let name = world.weapon_script_name(held);
        [
            "870mcs",
            "ksg",
            "srm1216",
            "saiga",
            "rottweil",
            "blundergat",
        ]
        .iter()
        .any(|gun| name.starts_with(gun))
    };
    let head = hit == plan::Hit::Head;
    let mut feels = match (certain, shot) {
        (true, _) => 1.0,
        (_, true) => FEELS_SHOT,
        _ => FEELS,
    };
    let warden = &mut z.host.brutus.here[i];
    if head && !warden.helmet {
        feels = 1.0;
    } else if head {
        warden.hits += 1;
        if warden.hits >= HELMET_SHOTS || certain {
            warden.helmet = false;
            crate::creatures::look(world, id, 1);
            crate::creatures::does(world, id, CreatureAnim::Reach, now);
            warden.doing = Doing::Gas(now + 800);
            play(world, tick, "evt_brutus_helmet", 2046, at);
            play(world, tick, "vox_brutus_enraged", 2046, at);
            let times = z.doubled(now);
            if let Some(player) = z.player_mut(by) {
                player.points = player.points.saturating_add(250 * times);
            }
            diag::info!(Sim, "zombies: the warden loses his helmet");
        }
    }
    let damage = ((damage.min(20_000) as f32 * feels) as i32).max(1);
    if crate::creatures::wear_down(world, id, damage) > 0 {
        return;
    }
    crate::creatures::falls(world, id, now);
    z.host.brutus.here.remove(i);
    play(world, tick, "zmb_ai_brutus_death", 2046, at);
    play(world, tick, "vox_brutus_brutus_defeated", 2046, at);
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_brut_spawn",
        at,
    );
    let times = z.doubled(now);
    for player in z.view.players.iter_mut().filter(|p| !p.down) {
        let more = if player.id == by { 250 } else { 0 };
        player.points = player.points.saturating_add((500 + more) * times);
    }
    world.client_meta_mut(by).kills += 1;
    let kind = PowerUp::COMMON[world.combat_rng_mut().next_index(PowerUp::COMMON.len())];
    drop_power_up(world, tick, kind, at);
    diag::info!(Sim, "zombies: the warden is beaten");
}

/// What he could shut in the zone they are in, and where he stands to.
fn shuttable(world: &FrameWorld, z: &Zombies, at: [f32; 3]) -> Option<(Shut, [f32; 3])> {
    let zone = z.map.zone_at([at[0], at[1], at[2] + 40.0])?;
    let chest = matches!(z.host.box_state, BoxState::Shut).then_some(Shut::Chest(z.host.chest));
    let perks = (0..z.map.perks.len()).filter(|i| afterlife::feeds(z, z.map.perks[*i].perk));
    // Where the paths come nearest to it.
    let nav = &world.creatures.nav;
    let stands = |what: Shut| {
        let (spot, _) = spot_of(z, what);
        let near = nav.nodes.iter().copied().filter(|n| {
            flat(*n, spot) < 110.0
                && (n[2] - spot[2]).abs() < 60.0
                && z.map.zone_at([n[0], n[1], n[2] + 40.0]) == Some(zone)
        });
        near.min_by(|a, b| flat(*a, spot).total_cmp(&flat(*b, spot)))
    };
    chest
        .into_iter()
        .chain(perks.map(Shut::Perk))
        .filter(|what| cost(z, *what).is_none())
        .filter_map(|what| stands(what).map(|to| (what, to)))
        .min_by(|a, b| flat(a.1, at).total_cmp(&flat(b.1, at)))
}

fn act(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, now: i32) {
    let id = z.host.brutus.here[i].id;
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        return;
    };
    match z.host.brutus.here[i].doing {
        Doing::Gas(when) => {
            if now >= when {
                z.host.brutus.gas.push((at, now + GAS_MS));
                effect(world, tick, "maps/zombie_alcatraz/fx_alcatraz_brut_gas", at);
                play(world, tick, "zmb_ai_brutus_gas_drop_1", 2046, at);
                z.host.brutus.here[i].doing = Doing::Hunts;
            }
            return;
        }
        Doing::Shuts(what, when) => {
            if now >= when {
                let times = &mut z.host.brutus.times;
                let nth = match times.iter_mut().find(|t| t.0 == what) {
                    Some(t) => {
                        t.1 += 1;
                        t.1
                    }
                    None => {
                        times.push((what, 1));
                        1
                    }
                };
                let most = if matches!(what, Shut::Perk(_)) {
                    LOCK_TIMES
                } else {
                    1
                };
                let price = LOCK_COST * nth.min(most);
                z.host.brutus.shut.push((what, price));
                z.host.brutus.glows_ms = now;
                let to = spot_of(z, what).0;
                play(world, tick, "zmb_ai_brutus_clang", 2046, to);
                z.host.brutus.here[i].doing = Doing::Hunts;
                diag::info!(Sim, "zombies: the warden shuts {what:?} for {price}");
            }
            return;
        }
        Doing::Goes(what, to) => {
            let gone = cost(z, what).is_some()
                || (matches!(what, Shut::Chest(_)) && !matches!(z.host.box_state, BoxState::Shut));
            if gone {
                z.host.brutus.here[i].doing = Doing::Hunts;
                crate::creatures::head_for(world, id, None);
            } else if flat(at, to) < 46.0 {
                crate::creatures::head_for(world, id, None);
                let spot = spot_of(z, what).0;
                crate::creatures::faces(world, id, spot);
                crate::creatures::does(world, id, CreatureAnim::Slam, now);
                z.host.brutus.here[i].doing = Doing::Shuts(what, now + 633);
                return;
            }
        }
        Doing::Hunts => {}
    }
    if now < z.host.brutus.here[i].looks_ms {
        return;
    }
    z.host.brutus.here[i].looks_ms = now + SEES_EVERY_MS;
    let prey: Vec<[f32; 3]> = world
        .players_on_foot()
        .iter()
        .filter(|p| z.player(p.0).is_some_and(|p| !p.down && p.spirit == 0))
        .map(|p| p.1)
        .collect();
    let near = prey.iter().map(|p| flat(*p, at)).fold(f32::MAX, f32::min);
    if near < PROVOKED {
        z.host.brutus.here[i].doing = Doing::Hunts;
        crate::creatures::head_for(world, id, None);
        return;
    }
    if !matches!(z.host.brutus.here[i].doing, Doing::Hunts) {
        return;
    }
    let from = prey
        .iter()
        .min_by(|a, b| flat(**a, at).total_cmp(&flat(**b, at)))
        .copied()
        .unwrap_or(at);
    if let Some((what, to)) = shuttable(world, z, from) {
        diag::info!(Sim, "zombies: the warden goes for {what:?}");
        crate::creatures::head_for(world, id, Some(to));
        z.host.brutus.here[i].doing = Doing::Goes(what, to);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if !is_here(z) {
        return;
    }
    let round = z.view.round;
    let bridge = escape::at_bridge(world);
    if round != z.host.brutus.seen_round {
        z.host.brutus.seen_round = round;
        let [least, most] = FIRST_ROUNDS;
        let wait = (least + world.combat_rng_mut().next_index(most - least)) as u16;
        let next = *z.host.brutus.next_round.get_or_insert(round + wait);
        let waits = z.view.players.len() <= 1 && round < 9;
        if bridge {
            // One more of him for every round spent there.
            z.host.brutus.next_round = Some(next.max(round + 1));
            escape::another(z);
        } else if next <= round && !waits {
            let more = world
                .combat_rng_mut()
                .next_index((COMES_MS[1] - COMES_MS[0]) as usize);
            z.host.brutus.due_ms = Some(now + COMES_MS[0] + more as i32);
        }
    }
    if z.host.brutus.due_ms.is_some_and(|at| now >= at) {
        z.host.brutus.due_ms = None;
        let none = z.host.brutus.here.is_empty() && z.host.brutus.coming.is_empty();
        if none && send(world, tick, z, None, now) {
            let [least, most] = FIRST_ROUNDS;
            let wait = (least + world.combat_rng_mut().next_index(most - least)) as u16;
            z.host.brutus.next_round = Some(round + wait);
        } else if none {
            z.host.brutus.due_ms = Some(now + 5_000);
        }
    }
    let coming = std::mem::take(&mut z.host.brutus.coming);
    for (when, at, before) in coming {
        if now < when {
            z.host.brutus.coming.push((when, at, before));
        } else if z.host.brutus.here.len() < MOST {
            appear(world, tick, z, at, before, now);
        }
    }
    for hit in std::mem::take(&mut z.host.brutus.struck) {
        hurt(world, tick, z, hit, now);
    }
    // Taken off the map by something else.
    let mut here = std::mem::take(&mut z.host.brutus.here);
    here.retain(|w| crate::creatures::whole(world, w.id).is_some());
    z.host.brutus.here = here;
    for i in 0..z.host.brutus.here.len() {
        act(world, tick, z, i, now);
    }
    z.host.brutus.gas.retain(|g| now < g.1);
    for (id, feet) in world.players_on_foot() {
        let clouds = &z.host.brutus.gas;
        let within = clouds
            .iter()
            .any(|(at, _)| flat(feet, *at) < GAS_REACH && (feet[2] - at[2]).abs() < 80.0);
        if within {
            z.host.special.blurred.retain(|b| b.0 != id);
            z.host.special.blurred.push((id, now + GAS_BLURS_MS));
        }
    }
    if now >= z.host.brutus.glows_ms && !z.host.brutus.shut.is_empty() {
        z.host.brutus.glows_ms = now + 2_000;
        for (what, _) in z.host.brutus.shut.clone() {
            let (at, _) = spot_of(z, what);
            effect(
                world,
                tick,
                "maps/zombie_alcatraz/fx_alcatraz_perk_lock",
                at,
            );
        }
    }
}

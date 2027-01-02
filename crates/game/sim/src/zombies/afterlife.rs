//! Mob of the Dead's other side. Whoever would fall leaves their body
//! instead, once for every life they have: a ghost cannot be hurt, shocks what
//! has no power, walks through doors shut to the living, and has until its
//! strength runs out to get back to its body.

use super::*;
use crate::zombies_map::Wakes;

/// All the strength a ghost has.
const STRENGTH: f32 = 200.0;
/// Lost a second, times how often they have died this round.
const FADES: f32 = 3.0;
const SHOT_COSTS: f32 = 1.0;
const LEAP_COSTS: f32 = 6.0;
const BLOW_COSTS: f32 = 10.0;
/// A ghost is back in its body in one second, the living take three.
const OWN_HANDS_MS: i32 = 1_000;
const HELD_MS: i32 = 3_000;
const SHOCK_REACH: f32 = 256.0;
const SHOTS_APART_MS: i32 = 150;
/// How a ghost gets about.
const PACE: f32 = 1.35;
const PULL: i32 = playerstate_iw4::GHOST_GRAVITY;
const HANDS: &str = "lightning_hands_zm";
/// Stunned this many times over.
const STUNS: i32 = 3;
const FAR: f32 = 700.0;
/// Whoever falls lies there, then all turns white, and under it they are out
/// of their body; the white wears off again before they can move.
const LIES_MS: i32 = 4_000;
const WHITENS_MS: i32 = 500;
const DAZED_MS: i32 = 1_500;
const BLACKENS_MS: i32 = 500;
const WANDERS: f32 = 1_200.0;
const WANDERS_MS: i32 = 9_000;
/// A ghost comes to no farther from its body than this, where it can.
const WAKES_WITHIN: f32 = 500.0;

/// On the floor, and not yet out of their body.
#[derive(Clone, Debug)]
struct Fall {
    id: ClientId,
    /// As they were, guns and all.
    held: playerstate_iw4::PlayerState,
    since_ms: i32,
    keeps: bool,
}

#[derive(Clone, Debug)]
struct Ghost {
    id: ClientId,
    before: Option<crate::item::Before>,
    body: [f32; 3],
    yaw: f32,
    strength: f32,
    /// How often they died this round; the first of a match costs nothing.
    fades: f32,
    lies: i32,
    since_ms: i32,
    shot_ms: i32,
    /// Cannot move until then.
    dazed_ms: i32,
    /// Its strength is spent, and it goes then.
    ends_ms: Option<i32>,
    /// Where the dead wander while nobody living is left to hunt.
    around: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AfterlifeHost {
    ghosts: Vec<Ghost>,
    falls: Vec<Fall>,
    /// Who the match has let begin, and everyone's deaths of this round.
    begun: Vec<ClientId>,
    deaths: Vec<(ClientId, u8)>,
    /// Exits used this round.
    used: Vec<(ClientId, usize)>,
    handed: bool,
    /// Which boxes were shocked.
    lit: u64,
    /// The cells' power-ups, and whether the first has been filled again.
    waits: Vec<Option<u32>>,
    /// Shots that wait for the state to be back in the world.
    shots: Vec<(ClientId, [f32; 3], [f32; 3])>,
    blows: Vec<ClientId>,
}

fn is_here(z: &Zombies) -> bool {
    z.map.second.afterlife.is_here()
}

pub(crate) fn is_ghost(world: &FrameWorld, id: ClientId) -> bool {
    world
        .zombies
        .as_ref()
        .is_some_and(|z| z.player(id).is_some_and(ZombiePlayer::is_ghost))
}

/// The brushes `id` walks through.
pub(crate) fn passes(world: &FrameWorld, id: ClientId) -> Vec<u32> {
    match &world.zombies {
        Some(z) if z.player(id).is_some_and(ZombiePlayer::is_ghost) => {
            let walls = z.map.second.afterlife.walls.iter();
            let walls = walls.map(|w| w.cmodel).filter(|c| *c != 0);
            walls.chain(reckoning::nook(z)).collect()
        }
        _ => Vec::new(),
    }
}

fn most_lives(z: &Zombies) -> u8 {
    if z.view.players.len() <= 1 { 3 } else { 1 }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let after = &map.second.afterlife;
    z.host.after = AfterlifeHost {
        waits: vec![None; after.cells.len()],
        ..AfterlifeHost::default()
    };
    z.view.shocked = 0;
    world.light.clear();
    for lit in after.boxes.iter().filter_map(|b| b.shown[1].as_ref()) {
        place(world, lit, sunk(lit), lit.angles);
    }
}

/// Whether the machine for `perk` has been given its power.
pub(super) fn feeds(z: &Zombies, perk: ZombiePerk) -> bool {
    let boxes = &z.map.second.afterlife.boxes;
    boxes
        .iter()
        .position(|b| b.wakes == Wakes::Perk(perk))
        .is_none_or(|i| shocked(z, i))
}

fn bare(z: &Zombies, this: &crate::zombies_map::ShockBox) -> bool {
    (!named(this, jail_traps::TOWER_BOX) || jail_traps::panel_open(z))
        && (!named(this, reckoning::SEEN) || reckoning::is_bared(z))
}

fn named(this: &crate::zombies_map::ShockBox, name: &str) -> bool {
    matches!(&this.wakes, Wakes::Other(cue) if cue == name)
}

/// Whether the box the map calls `name` has its power.
pub(super) fn is_lit(z: &Zombies, name: &str) -> bool {
    let boxes = &z.map.second.afterlife.boxes;
    boxes
        .iter()
        .position(|b| named(b, name))
        .is_some_and(|i| shocked(z, i))
}

/// Takes that box's power away again.
pub(super) fn darken(world: &mut FrameWorld, z: &mut Zombies, name: &str) {
    let map = Arc::clone(&z.map);
    let boxes = &map.second.afterlife.boxes;
    let Some(i) = boxes.iter().position(|b| named(b, name)) else {
        return;
    };
    z.host.after.lit &= !(1 << i);
    if let [Some(dark), Some(lit)] = &boxes[i].shown {
        place(world, dark, dark.origin, dark.angles);
        place(world, lit, sunk(lit), lit.angles);
    }
}

pub(super) fn shocked(z: &Zombies, i: usize) -> bool {
    z.host.after.lit & (1 << i) != 0
}

/// Where bodies lie.
pub(super) fn bodies(z: &Zombies) -> impl Iterator<Item = [f32; 3]> + '_ {
    z.host.after.ghosts.iter().map(|g| g.body)
}

/// The match has not begun while anybody is still out of their body.
pub(super) fn holds_up(z: &Zombies) -> bool {
    is_here(z) && !z.host.after.handed
}

/// Everybody has a life more, up to what they can have.
pub(super) fn new_round(z: &mut Zombies) {
    if !is_here(z) {
        return;
    }
    let most = most_lives(z);
    for player in &mut z.view.players {
        player.lives = (player.lives + 1).min(most);
    }
    z.host.after.deaths.clear();
    z.host.after.used.clear();
}

/// The body stays behind, as if it had fallen.
pub(super) fn lie_down(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    at: [f32; 3],
    yaw: f32,
) -> i32 {
    let Some(mut ps) = world.player(id).copied() else {
        return 0;
    };
    ps.origin = at;
    ps.viewangles = [0.0, yaw, 0.0];
    ps.velocity = [0.0; 3];
    let facts = world.combat_facts_for(ps.weapon);
    let conds = crate::anim_conditions_from_pmove(&ps, facts, facts);
    let mut seed = world.anim_event_seed();
    if let Some(script) = world.player_anim_script() {
        let _ = script.apply_event(&mut ps, anim_iw4::ANIM_ET_DEATH, &conds, &mut seed);
    }
    world.set_anim_event_seed(seed);
    let slot =
        crate::corpse::occupy_player_clone(world, id, &ps, crate::corpse::level_time_ms(tick));
    let lies = &mut world.corpses_mut().slots[usize::from(slot)];
    // It lies there for as long as they are out of it.
    lies.spawned_ms = 0;
    lies.entnum
}

/// `id` falls where they are, and will be out of their body once they have
/// lain there.
fn fall(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, keeps: bool) {
    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.take())
        && let Some(before) = busy.before
    {
        crate::item::put_away(world, id, &before);
    }
    let Some(ps) = world.player_mut(id) else {
        return;
    };
    let held = *ps;
    ps.weapons = Default::default();
    ps.weapon = 0;
    ps.velocity = [0.0, 0.0, ps.velocity[2].min(0.0)];
    ps.pm_type = playerstate_iw4::PM_TYPE_LAST_STAND;
    ps.view_height_target = movement_iw4::view_height::LAST_STAND;
    ps.pm_flags |= playerstate_iw4::pm_flags::LAST_STAND;
    ps.move_speed_scale_multiplier = 0.0;
    ps.health = ps.max_health.max(1);
    if let Some(player) = z.player_mut(id) {
        player.spirit = SPIRIT_FALLS;
    }
    let since_ms = crate::level_time_ms(tick);
    z.host.after.falls.push(Fall {
        id,
        held,
        since_ms,
        keeps,
    });
    let at = held.origin;
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_afterlife_start",
        at,
    );
    play(world, tick, "zmb_afterlife_death", 2046, at);
}

/// Up again, with all they had.
fn stand_up(world: &mut FrameWorld, z: &mut Zombies, fell: &Fall) {
    if let Some(player) = z.player_mut(fell.id) {
        player.spirit = 0;
    }
    if let Some(ps) = world.player_mut(fell.id) {
        ps.pm_type = 0;
        ps.pm_flags &= !(playerstate_iw4::pm_flags::LAST_STAND | movement_iw4::PMF_PRONE);
        ps.view_height_target = movement_iw4::view_height::STAND;
        ps.view_height_lerp_time = 0;
        ps.move_speed_scale_multiplier = 1.0;
        ps.weapons = fell.held.weapons;
        ps.weapon_data = fell.held.weapon_data;
        ps.weapon = fell.held.weapon;
        ps.ammo = fell.held.ammo;
        ps.ammoclip = fell.held.ammoclip;
    }
}

/// Those who have lain long enough leave their bodies.
fn rise(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let here = world.client_ids_sorted();
    z.host.after.falls.retain(|f| here.contains(&f.id));
    for fell in z.host.after.falls.clone() {
        let lain = now - fell.since_ms;
        if lain >= LIES_MS
            && let Some(player) = z.player_mut(fell.id)
        {
            player.spirit = SPIRIT_WHITE;
        }
        if lain < LIES_MS + WHITENS_MS {
            continue;
        }
        z.host.after.falls.retain(|f| f.id != fell.id);
        stand_up(world, z, &fell);
        let Some(body) = world.player(fell.id).map(|ps| ps.origin) else {
            continue;
        };
        step_out(world, tick, z, fell.id, None, fell.keeps);
        if let Some(to) = comes_to(world, z, fell.id, body) {
            world.set_origin(fell.id, [to[0], to[1], to[2] + 4.0]);
        }
        if let Some(ghost) = z.host.after.ghosts.iter_mut().find(|g| g.id == fell.id) {
            ghost.dazed_ms = now + DAZED_MS;
        }
        if let Some(ps) = world.player_mut(fell.id) {
            ps.pm_type = playerstate_iw4::PM_TYPE_NORMAL_LINKED;
        }
        if let Some(player) = z.player_mut(fell.id) {
            player.spirit = 101;
        }
    }
}

/// The spot by `body` where its ghost comes to: the nearest of its room, or
/// the farthest when none is near. On a moving floor it stays.
fn comes_to(world: &FrameWorld, z: &Zombies, id: ClientId, body: [f32; 3]) -> Option<[f32; 3]> {
    if z.player(id).is_some_and(|p| p.deck != 0) {
        return None;
    }
    let room = z.map.zone_at(body)?;
    let taken = world.alive_origins();
    let free = |at: &[f32; 3]| taken.iter().all(|t| flat(*t, *at) > 40.0);
    let mut spots: Vec<(f32, [f32; 3])> = z
        .map
        .second
        .afterlife
        .wakes_at
        .iter()
        .filter(|at| z.map.zone_at(**at) == Some(room) && free(at))
        .map(|at| (dist2(*at, body).sqrt(), *at))
        .collect();
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let near = spots.first().filter(|s| s.0 < WAKES_WITHIN);
    near.or(spots.last()).map(|s| s.1)
}

/// `id` steps out of their body, which lies at `body`.
fn step_out(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    body: Option<([f32; 3], f32)>,
    keeps: bool,
) {
    let Some((at, yaw)) = world.player(id).map(|ps| (ps.origin, ps.viewangles[1])) else {
        return;
    };
    let now = crate::level_time_ms(tick);
    let (lies_at, faces) = body.unwrap_or((at, yaw));
    let lies = lie_down(world, tick, id, lies_at, faces);
    let deaths = &mut z.host.after.deaths;
    let fades = match deaths.iter_mut().find(|d| d.0 == id) {
        _ if body.is_some() => 0.0,
        Some(d) => {
            d.1 += u8::from(!keeps);
            f32::from(d.1.max(1))
        }
        None => {
            deaths.push((id, 1));
            1.0
        }
    };
    let hands = first_of(world, &[HANDS]);
    if hands.is_none() {
        diag::info!(Sim, "zombies: {HANDS} is not loaded");
    }
    if let Some(busy) = z.host_mut(id).and_then(|h| h.busy.take())
        && let Some(before) = busy.before
    {
        crate::item::put_away(world, id, &before);
    }
    let before = hands
        .and_then(|weapon| {
            crate::item::hold_for_now(world, id, weapon).map(|held| (weapon, held.0))
        })
        .inspect(|_| crate::item::refill_held_weapon(world, id))
        .map(|(weapon, before)| {
            // Nothing else can be drawn.
            if let Some(ps) = world.player_mut(id) {
                for w in &mut ps.weapons {
                    if *w != weapon as i32 {
                        *w = 0;
                    }
                }
            }
            before
        });
    if let Some(player) = z.player_mut(id) {
        player.lives = player.lives.saturating_sub(1);
        player.spirit = 101;
        player.down = false;
        let kept = ZombiePerk::QuickRevive.bit() | ZombiePerk::WhosWho.bit();
        player.perks = if keeps { player.perks & !kept } else { 0 };
    }
    if let Some(ps) = world.player_mut(id) {
        ps.health = ps.max_health.max(1);
        ps.move_speed_scale_multiplier = PACE;
    }
    if !world.light.iter().any(|l| l.0 == id) {
        world.light.push((id, PULL));
    }
    z.host.after.ghosts.push(Ghost {
        id,
        before,
        body: lies_at,
        yaw: faces,
        strength: STRENGTH,
        fades,
        lies,
        since_ms: now,
        shot_ms: 0,
        dazed_ms: 0,
        ends_ms: None,
        around: places_by(world, lies_at),
    });
    play(world, tick, "zmb_afterlife_spawn_enter", 2046, at);
    diag::info!(Sim, "zombies: client {} leaves their body", id.0);
}

/// Up to two dozen places the dead can walk to about a body.
fn places_by(world: &mut FrameWorld, body: [f32; 3]) -> Vec<[f32; 3]> {
    let nav = Arc::clone(&world.creatures.nav);
    let Some(goal) = nav.nearest_led_to(body) else {
        return Vec::new();
    };
    let far = nav.distances(goal);
    let mut near: Vec<[f32; 3]> = nav
        .nodes
        .iter()
        .zip(&far)
        .filter(|(at, far)| **far != u32::MAX && dist2(**at, body) < WANDERS * WANDERS)
        .map(|(at, _)| *at)
        .collect();
    while near.len() > 24 {
        let i = world.combat_rng_mut().next_index(near.len());
        near.swap_remove(i);
    }
    near
}

/// Where one of the dead goes with only ghosts about, which it cannot see.
pub(crate) fn wanders_to(world: &FrameWorld, who: u32, now: i32) -> Option<[f32; 3]> {
    let ghosts = &world.zombies.as_ref()?.host.after.ghosts;
    let places = &ghosts.get(who as usize % ghosts.len().max(1))?.around;
    let turn = (now / WANDERS_MS) as usize;
    places
        .get((who as usize * 7 + turn * 5) % places.len().max(1))
        .copied()
}

/// Whether the blow that would fell `id` only drives them out of their body.
pub(crate) fn outlives(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    let Some(mut z) = world.zombies.take() else {
        return false;
    };
    let can = is_here(&z)
        && z.view.phase != ZombiesPhase::Over
        && z.player(id)
            .is_some_and(|p| p.lives > 0 && p.spirit == 0 && !p.down);
    if can {
        fall(world, tick, &mut z, id, false);
    }
    world.zombies = Some(z);
    can
}

/// A ghost feels a blow only as strength lost.
pub(crate) fn drains(world: &mut FrameWorld, id: ClientId) {
    if let Some(z) = world.zombies.as_mut()
        && z.host.after.ghosts.iter().any(|g| g.id == id)
    {
        z.host.after.blows.push(id);
    }
}

/// Lightning leaves `id`'s hands.
pub(crate) fn fires(
    world: &mut FrameWorld,
    id: ClientId,
    weapon: u32,
    from: [f32; 3],
    dir: [f32; 3],
) {
    if world.zombies.is_some()
        && world.weapon_script_name(weapon).starts_with(HANDS)
        && let Some(z) = world.zombies.as_mut()
    {
        z.host.after.shots.push((id, from, dir));
    }
}

/// Bodies left lying on a moving floor go where it goes.
pub(super) fn carry_bodies(
    world: &mut FrameWorld,
    z: &mut Zombies,
    on: &dyn Fn([f32; 3]) -> bool,
    to: &dyn Fn([f32; 3]) -> [f32; 3],
) {
    for ghost in &mut z.host.after.ghosts {
        if !on(ghost.body) {
            continue;
        }
        ghost.body = to(ghost.body);
        let slots = &mut world.corpses_mut().slots;
        if let Some(lies) = slots.iter_mut().find(|s| s.entnum == ghost.lies) {
            lies.origin = to(lies.origin);
        }
    }
}

/// Back in the body; `whole` unless their strength ran out.
fn step_back(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, whole: bool) {
    let Some(i) = z.host.after.ghosts.iter().position(|g| g.id == id) else {
        return;
    };
    let ghost = z.host.after.ghosts.remove(i);
    let now = crate::level_time_ms(tick);
    world.corpses_mut().clear_entnum(ghost.lies);
    world.light.retain(|l| l.0 != id);
    world.set_origin(id, [ghost.body[0], ghost.body[1], ghost.body[2] + 1.0]);
    if let Some(before) = &ghost.before {
        crate::item::put_away(world, id, before);
    }
    if let Some(ps) = world.player_mut(id) {
        ps.velocity = [0.0; 3];
        ps.move_speed_scale_multiplier = 1.0;
        ps.pm_type = 0;
    }
    if let Some(player) = z.player_mut(id) {
        player.spirit = 0;
        player.reviving = 0;
        if !whole {
            player.lives = 0;
        }
    }
    wear_perks(world, z, id, true);
    if whole {
        if let Some(host) = z.host_mut(id) {
            host.safe_until_ms = now + 2_000;
        }
    } else {
        z.host.harm.push((id, 1_000, ghost.body));
    }
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_player_revive",
        ghost.body,
    );
    play(world, tick, "zmb_afterlife_spawn_leave", 2046, ghost.body);
    diag::info!(
        Sim,
        "zombies: client {} is back in their body{}",
        id.0,
        if whole { "" } else { ", too late" }
    );
}

/// `id`, brought back from elsewhere, is out of their body again.
pub(super) fn sent_back(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    body: Option<([f32; 3], f32)>,
) {
    step_out(world, tick, z, id, body, true);
}

/// Testing: everybody is themselves again.
pub(super) fn all_back(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    for fell in std::mem::take(&mut z.host.after.falls) {
        stand_up(world, z, &fell);
    }
    for ghost in z.host.after.ghosts.clone() {
        step_back(world, tick, z, ghost.id, true);
    }
}

/// Testing: `id` leaves their body where they stand, a life or not.
pub(super) fn try_out(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    if is_here(z) && z.player(id).is_some_and(|p| p.spirit == 0) {
        fall(world, tick, z, id, true);
    }
}

/// Testing: every box is lit.
pub(super) fn light_all(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    for i in 0..z.map.second.afterlife.boxes.len() {
        shock(world, tick, z, i, now);
    }
}

/// What `id` can do here that has to do with bodies.
pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], Use)> {
    if !is_here(z) {
        return Vec::new();
    }
    let me = z.player(id).copied();
    let ghost = me.is_some_and(|p| p.is_ghost());
    if me.is_some_and(|p| p.spirit > 101) {
        return Vec::new();
    }
    let mut out: Vec<([f32; 3], Use)> = z
        .host
        .after
        .ghosts
        .iter()
        .filter(|g| {
            z.host.now_ms - g.since_ms > 1_000 && g.ends_ms.is_none() && (!ghost || g.id == id)
        })
        .map(|g| ([g.body[0], g.body[1], g.body[2] + 24.0], Use::Body(g.id)))
        .collect();
    if !ghost && me.is_some_and(|p| p.lives > 0) {
        let used = &z.host.after.used;
        let exits = z.map.second.afterlife.exits.iter().enumerate();
        out.extend(
            exits
                .filter(|(i, _)| !used.contains(&(id, *i)))
                .map(|(i, at)| (*at, Use::Exit(i))),
        );
    }
    // Something dark in reach of its lightning.
    if ghost {
        let boxes = z.map.second.afterlife.boxes.iter().enumerate();
        out.extend(
            boxes
                .filter(|(i, b)| !shocked(z, *i) && bare(z, b))
                .map(|(_, b)| ([b.origin[0], b.origin[1], b.origin[2] + 46.0], Use::Shock)),
        );
    }
    out
}

pub(super) fn leave_by(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    exit: usize,
) {
    z.host.after.used.push((id, exit));
    let at = z.map.second.afterlife.exits[exit];
    effect(
        world,
        tick,
        "maps/zombie_alcatraz/fx_alcatraz_suicide_area",
        at,
    );
    play(world, tick, "zmb_afterlife_trigger_activate", 2046, at);
    fall(world, tick, z, id, true);
}

/// How long `id` has to hold on to that body.
pub(super) fn takes_ms(z: &Zombies, id: ClientId) -> i32 {
    if z.player(id).is_some_and(|p| p.spirit > 0) {
        OWN_HANDS_MS
    } else {
        HELD_MS
    }
}

pub(super) fn bring_back(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    step_back(world, tick, z, id, true);
}

fn shock(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, now: i32) {
    if shocked(z, i) {
        return;
    }
    let map = Arc::clone(&z.map);
    let after = &map.second.afterlife;
    let this = &after.boxes[i];
    z.host.after.lit |= 1 << i;
    if let Wakes::Perk(perk) = this.wakes {
        z.view.shocked |= perk.bit();
    }
    diag::info!(Sim, "zombies: box {i} is shocked: {:?}", this.wakes);
    if let [Some(dark), Some(lit)] = &this.shown {
        place(world, dark, sunk(dark), dark.angles);
        place(world, lit, lit.origin, lit.angles);
    }
    play(world, tick, "zmb_powerpanel_activate", 2046, this.origin);
    match &this.wakes {
        Wakes::Door(door) => open_door(world, tick, z, *door, now),
        Wakes::Cell(cell) => {
            let door = &after.cells[*cell].door;
            solid(world, door, false);
            z.host.moves.push(Move {
                piece: door.clone(),
                start_ms: now,
                lasts_ms: 2_000,
                kind: MoveKind::Open,
            });
            play(world, tick, "zmb_jail_door", 2046, door.origin);
        }
        // Whichever end it is shocked from, both know.
        Wakes::Gondola(end) => {
            lifts::power_deck(world, tick, z, *end, now);
            for (j, other) in after.boxes.iter().enumerate() {
                if matches!(other.wakes, Wakes::Gondola(_)) && !shocked(z, j) {
                    shock(world, tick, z, j, now);
                }
            }
        }
        Wakes::Perk(_) | Wakes::Other(_) => {}
    }
}

/// What a cell holds waits there for as long as it takes.
fn fill_cells(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let after = &map.second.afterlife;
    let lone = z.view.players.len() <= 1;
    for (i, cell) in after.cells.iter().enumerate() {
        if z.host.after.waits[i].is_none() {
            let kind = match i {
                1 if !lone => PowerUp::InstaKill,
                2 if !lone => PowerUp::MaxAmmo,
                _ => PowerUp::DoublePoints,
            };
            let before = world.creatures.list.len();
            drop_power_up(world, tick, kind, cell.waits);
            let made = world.creatures.list.get(before).map(|c| c.view.id);
            z.host.after.waits[i] = Some(made.unwrap_or(u32::MAX));
        }
        let open = after
            .boxes
            .iter()
            .position(|b| b.wakes == Wakes::Cell(i))
            .is_none_or(|b| shocked(z, b));
        let id = z.host.after.waits[i];
        if let Some(body) = world
            .creatures
            .list
            .iter_mut()
            .find(|c| Some(c.view.id) == id)
        {
            // Out of reach behind its bars.
            body.shut_in = !open;
            body.expires_at_ms = now + 60_000;
        }
    }
}

/// Lightning strikes the box it is aimed at, or whoever is in its way.
fn strike(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    for (id, from, dir) in std::mem::take(&mut z.host.after.shots) {
        let Some(ghost) = z.host.after.ghosts.iter_mut().find(|g| g.id == id) else {
            continue;
        };
        if now - ghost.shot_ms < SHOTS_APART_MS {
            continue;
        }
        ghost.shot_ms = now;
        ghost.strength -= SHOT_COSTS;
        lightning(world, tick, from, dir);
        let aimed = |at: [f32; 3], wide: f32| {
            let to: [f32; 3] = std::array::from_fn(|a| at[a] - from[a]);
            let along = (0..3).map(|a| to[a] * dir[a]).sum::<f32>();
            let off = (0..3)
                .map(|a| (to[a] - dir[a] * along).powi(2))
                .sum::<f32>()
                .sqrt();
            (along > -8.0 && along < SHOCK_REACH && off < wide).then_some(along)
        };
        let lights = map
            .second
            .afterlife
            .boxes
            .iter()
            .enumerate()
            .filter(|(i, b)| !shocked(z, *i) && bare(z, b))
            .filter_map(|(i, b)| {
                Some((
                    i,
                    aimed([b.origin[0], b.origin[1], b.origin[2] + 46.0], 30.0)?,
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = lights {
            shock(world, tick, z, i, now);
            continue;
        }
        let first = world
            .creatures
            .list
            .iter()
            .filter(|c| c.view.kind == CreatureKind::Zombie && c.alive())
            .filter_map(|c| {
                let at = c.view.origin;
                Some((at, aimed([at[0], at[1], at[2] + 36.0], 40.0)?))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((at, _)) = first {
            zap(world, tick, z, at, now);
        }
    }
}

/// A bolt from each hand, and where they meet something, a burst.
fn lightning(world: &mut FrameWorld, tick: Tick, from: [f32; 3], dir: [f32; 3]) {
    let side = [dir[1], -dir[0], 0.0];
    for hand in [-1.0, 1.0] {
        let palm: [f32; 3] =
            std::array::from_fn(|a| from[a] + dir[a] * 26.0 + side[a] * hand * 9.0);
        let palm = [palm[0], palm[1], palm[2] - 5.0];
        super::effect_facing(
            world,
            tick,
            "weapon/lightning_hands/lightning_hands_muzzleflash",
            palm,
            dir,
        );
    }
    play(world, tick, "zmb_elec_jib_zombie", 2046, from);
    let end: [f32; 3] = std::array::from_fn(|a| from[a] + dir[a] * SHOCK_REACH);
    let hit = world.trace_world(from, end, [0.0; 3], [0.0; 3], crate::MASK_SHOT);
    if hit.fraction < 1.0 {
        let at =
            std::array::from_fn(|a| from[a] + (end[a] - from[a]) * hit.fraction - dir[a] * 2.0);
        super::effect_facing(
            world,
            tick,
            "weapon/lightning_hands/lightning_hands_impact",
            at,
            dir.map(|d| -d),
        );
    }
}

/// Up to five around `at` are gone, to turn up dazed somewhere else.
fn zap(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let prey: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let live = z.map.live_zones(&prey, &z.view.open, z.view.power);
    let nav = Arc::clone(&world.creatures.nav);
    let open = |n: &[f32; 3]| z.map.zone_at(*n).is_some_and(|zone| live[zone]);
    let nodes: Vec<[f32; 3]> = nav.nodes.iter().copied().filter(open).collect();
    let hit: Vec<(u32, [f32; 3])> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.view.kind == CreatureKind::Zombie && c.alive() && c.climb.is_none())
        .filter(|c| dist2(c.view.origin, at) < 80.0 * 80.0 && now >= c.busy_until_ms)
        .map(|c| (c.view.id, c.view.origin))
        .take(5)
        .collect();
    let warden = world
        .creatures
        .list
        .iter()
        .find(|c| {
            c.view.kind == CreatureKind::Brutus
                && c.alive()
                && dist2(c.view.origin, at) < 80.0 * 80.0
        })
        .map(|c| c.view.id);
    if let Some(id) = warden {
        brutus::shoo(world, tick, z, id, now);
    }
    for (id, from) in hit {
        let far = |least: f32| -> Vec<[f32; 3]> {
            let reach = least..1_200.0;
            nodes
                .iter()
                .copied()
                .filter(|n| reach.contains(&flat(*n, from)))
                .collect()
        };
        let mut spots = far(FAR);
        if spots.is_empty() {
            spots = far(100.0);
        }
        effect(
            world,
            tick,
            "maps/zombie_alcatraz/fx_alcatraz_afterlife_zmb_tport",
            from,
        );
        play(world, tick, "zmb_afterlife_zombie_warp_out", 2046, from);
        if !spots.is_empty() {
            let to = spots[world.combat_rng_mut().next_index(spots.len())];
            if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
                body.view.origin = to;
                body.node = None;
            }
            effect(
                world,
                tick,
                "maps/zombie_alcatraz/fx_alcatraz_afterlife_zmb_tport",
                to,
            );
            play(world, tick, "zmb_afterlife_zombie_warp_in", 2046, to);
        }
        stun(world, id, STUNS, now);
    }
}

/// Shaken by a current, `times` over.
pub(super) fn stun(world: &mut FrameWorld, id: u32, times: i32, now: i32) {
    let Some(i) = world
        .creatures
        .list
        .iter()
        .position(|c| c.view.id == id && c.alive())
    else {
        return;
    };
    let view = &mut world.creatures.list[i].view;
    view.anim = CreatureAnim::Stumble;
    view.anim_seq = view.anim_seq.wrapping_add(1);
    let lasts = world.creatures.list[i].clip(world).map_or(1_500, |c| c.ms);
    let body = &mut world.creatures.list[i];
    body.busy_until_ms = now + lasts * times;
    body.strike_ms = None;
    body.strike_again_ms = None;
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    if !is_here(z) {
        return;
    }
    let map = Arc::clone(&z.map);
    let after = &map.second.afterlife;
    let lone = z.view.players.len() <= 1;
    fill_cells(world, tick, z, now);
    // The match starts out of the body, which lies in a cell.
    if z.view.round == 0 {
        let ids: Vec<ClientId> = world.players_on_foot().iter().map(|p| p.0).collect();
        for id in ids {
            if z.host.after.begun.contains(&id) || z.player(id).is_none() {
                continue;
            }
            let nth = z.host.after.begun.len();
            z.host.after.begun.push(id);
            if let Some(player) = z.player_mut(id) {
                player.lives = if lone { 3 } else { 1 };
            }
            let body = after.bodies.get(nth % after.bodies.len().max(1)).copied();
            step_out(world, tick, z, id, body, false);
        }
    }
    let begun = !z.host.after.begun.is_empty();
    if begun && !z.host.after.handed && z.host.after.ghosts.is_empty() {
        z.host.after.handed = true;
        new_round(z);
    }
    for id in z.host.after.shots.iter().map(|s| s.0).collect::<Vec<_>>() {
        crate::item::refill_held_weapon(world, id);
    }
    strike(world, tick, z, now);
    rise(world, tick, z, now);
    for id in std::mem::take(&mut z.host.after.blows) {
        if let Some(ghost) = z.host.after.ghosts.iter_mut().find(|g| g.id == id) {
            ghost.strength -= BLOW_COSTS;
            if let Some(at) = world.player(id).map(|ps| ps.origin) {
                effect(
                    world,
                    tick,
                    "maps/zombie_alcatraz/fx_alcatraz_afterlife_damage",
                    at,
                );
            }
        }
    }
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    let mut spent = Vec::new();
    for i in 0..z.host.after.ghosts.len() {
        let id = z.host.after.ghosts[i].id;
        let held = z.player(id).is_some_and(|p| p.reviving > 0);
        let leaps = cmds
            .iter()
            .any(|(c, cmd)| *c == id && cmd.buttons & buttons::JUMP != 0);
        let ghost = &mut z.host.after.ghosts[i];
        let dazed = now < ghost.dazed_ms;
        if !dazed
            && ghost.dazed_ms != 0
            && let Some(ps) = world.player_mut(id)
        {
            ghost.dazed_ms = 0;
            ps.pm_type = 0;
        }
        if !held && !dazed && ghost.fades > 0.0 {
            ghost.strength -= step * (FADES * ghost.fades + if leaps { LEAP_COSTS } else { 0.0 });
        }
        let left = (ghost.strength / STRENGTH * 100.0).ceil().clamp(0.0, 100.0) as u8;
        if ghost.strength <= 0.0 && ghost.fades > 0.0 && !held {
            ghost.ends_ms.get_or_insert(now + BLACKENS_MS);
        }
        let ends = ghost.ends_ms;
        if ends.is_some_and(|at| now >= at) {
            spent.push(id);
        }
        if let Some(player) = z.player_mut(id) {
            player.spirit = if ends.is_some() {
                SPIRIT_BLACK
            } else {
                left + 1
            };
        }
        if let Some(ps) = world.player_mut(id) {
            ps.health = ps.max_health;
            ps.move_speed_scale_multiplier = PACE;
        }
    }
    // Whoever left takes their body along.
    let here = world.client_ids_sorted();
    let gone: Vec<i32> = z
        .host
        .after
        .ghosts
        .iter()
        .filter(|g| !here.contains(&g.id))
        .map(|g| g.lies)
        .collect();
    for lies in gone {
        world.corpses_mut().clear_entnum(lies);
    }
    z.host.after.ghosts.retain(|g| here.contains(&g.id));
    for id in spent {
        step_back(world, tick, z, id, false);
    }
}

//! What players build and carry on TranZit, Die Rise and Buried: the turbine
//! that powers what stands near it, the turret and the electric trap it
//! feeds, the steam trample, the subwoofer and the head chopper. One button
//! puts it down ahead of its owner; they pick it up again like anything else.

use super::plan::Gear;
use super::*;

/// How far a turbine's power goes.
const POWERS: f32 = 335.0;
/// A turbine's strength, gone by one a second and more for what it feeds.
const TURBINE: i32 = 1_200;
const FEEDS: i32 = 10;
/// Below these it falters, first a little and then a lot.
const TIRED: i32 = 600;
const DYING: i32 = 200;
/// What the others do before they fall apart.
const FLINGS: i32 = 28;
const BLASTS: i32 = 45;
const CHOPS: i32 = 42;
/// The looks of these things among the power-ups'.
const LOOKS: u8 = 47;
const PICKS_UP: f32 = 80.0;
const TRAP_REACH: f32 = 45.0;
const TRAP_WAITS_MS: i32 = 2_000;
const TURRET_REACH: f32 = 1_200.0;
const TURRET_DAMAGE: i32 = 60;
const TURRET_SHOT_MS: i32 = 100;
const BLAST_MS: i32 = 2_250;
/// Within these the subwoofer bursts, throws and knocks over.
const BLAST_REACH: [f32; 3] = [180.0, 480.0, 1_200.0];
const KNOCK_DAMAGE: i32 = 15;
const RESET_MS: i32 = 7_967;
const QUICK_RESET_MS: i32 = 233;
const LAUNCH_MS: i32 = 467;
const LAUNCH_SPEED: f32 = 1_024.0;
/// When in its swing the chopper's blade is out, and how long it swings.
const SLICES_MS: [i32; 7] = [100, 600, 1_133, 1_767, 2_367, 3_200, 3_767];
const SWING_MS: i32 = 6_567;
/// What the dead and grenades do to one before it goes to pieces.
const HOLDS: i32 = 1_500;
const SWIPE: i32 = 100;
/// How far off they stand when they turn on it, and how far up or down.
const SWIPES_WITHIN: std::ops::Range<f32> = 45.0..64.0;
const SWIPES_UP: f32 = 36.0;
/// A chopper is let be until it has felled this many.
const FEARED: i32 = 10;
/// Over these doors nobody is caught.
const DOORWAY: f32 = 70.0;

#[derive(Clone, Copy, Debug)]
struct Placed {
    body: u32,
    at: [f32; 3],
    yaw: f32,
    /// Running, or for a turbine giving power.
    on: bool,
    on_ms: i32,
    /// When it next does something, and when it next changes its mind.
    next_ms: i32,
    turns_ms: i32,
    hums_ms: i32,
    /// The steam trample is down and ready; the chopper swings since then.
    armed: bool,
    swings: Option<(i32, usize)>,
    /// How battered it is.
    harm: i32,
}

#[derive(Clone, Copy, Debug)]
struct Own {
    id: ClientId,
    what: Gear,
    /// Strength left, or kills.
    left: i32,
    placed: Option<Placed>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct GearHost {
    own: Vec<Own>,
    /// Who holds the button down.
    pressed: Vec<ClientId>,
    /// The local doors that stand open.
    open: Vec<usize>,
    /// Who of the dead swung at something, and when they may again.
    swiped: Vec<(u32, i32)>,
}

const fn strength(what: Gear) -> i32 {
    match what {
        Gear::Turbine => TURBINE,
        Gear::Turret | Gear::Trap => i32::MAX,
        Gear::Trample => FLINGS,
        Gear::Subwoofer => BLASTS,
        Gear::Chopper => CHOPS,
    }
}

const fn needs_power(what: Gear) -> bool {
    matches!(what, Gear::Turret | Gear::Trap | Gear::Subwoofer)
}

pub(super) fn has(z: &Zombies, id: ClientId, what: Gear) -> bool {
    z.host.gear.own.iter().any(|o| o.id == id && o.what == what)
}

/// A turbine nearby gives power.
pub(super) fn powers(z: &Zombies, at: [f32; 3]) -> bool {
    z.host.gear.own.iter().any(|o| {
        o.what == Gear::Turbine
            && o.placed
                .is_some_and(|p| p.on && dist2(p.at, at) < POWERS * POWERS)
    })
}

/// `id` takes a new one, and what they had is gone.
pub(super) fn hand(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, what: Gear) {
    lose(world, z, id);
    give(world, tick, z, id, what);
}

/// The same beside what they have.
pub(super) fn give(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, what: Gear) {
    z.host.gear.own.push(Own {
        id,
        what,
        left: strength(what),
        placed: None,
    });
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    play(world, tick, "zmb_buildable_pickup_complete", 2046, at);
    diag::info!(Sim, "zombies: client {} carries the {what:?}", id.0);
}

fn lose(world: &mut FrameWorld, z: &mut Zombies, id: ClientId) {
    for own in z.host.gear.own.iter().filter(|o| o.id == id) {
        if let Some(placed) = own.placed {
            crate::creatures::take_away(world, placed.body);
        }
    }
    z.host.gear.own.retain(|o| o.id != id);
}

/// What `id` may pick up again.
pub(super) fn offers(z: &Zombies, id: ClientId) -> Option<([f32; 3], f32, Gear)> {
    let own = z.host.gear.own.iter().find(|o| o.id == id)?;
    own.placed.map(|p| (p.at, PICKS_UP, own.what))
}

pub(super) fn pick_up(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    let Some(own) = z.host.gear.own.iter_mut().find(|o| o.id == id) else {
        return;
    };
    if let Some(placed) = own.placed.take() {
        crate::creatures::take_away(world, placed.body);
        play(world, tick, "zmb_buildable_pickup", 2046, placed.at);
    }
}

/// The button: whoever carries something puts it down.
pub(super) fn buttons(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    for (id, cmd) in cmds {
        let down = cmd.buttons & buttons::EQUIPMENT != 0;
        let was = z.host.gear.pressed.contains(id);
        if !down {
            z.host.gear.pressed.retain(|p| p != id);
        } else if !was {
            z.host.gear.pressed.push(*id);
            put_down(world, tick, z, *id, now);
        }
    }
}

fn put_down(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let up = z
        .player(id)
        .is_some_and(|p| !p.down && p.spirit == 0 && p.deck == 0);
    let Some(i) = z
        .host
        .gear
        .own
        .iter()
        .position(|o| o.id == id && o.placed.is_none())
    else {
        return;
    };
    let what = z.host.gear.own[i].what;
    let spot = if what == Gear::Chopper {
        on_wall(world, id)
    } else {
        // A step further for what throws whoever stands on it.
        ahead(world, id, if what == Gear::Trample { 66.0 } else { 48.0 })
    };
    let Some((at, angles)) = spot.filter(|_| up) else {
        let here = world.player(id).map_or([0.0; 3], |ps| ps.origin);
        play(world, tick, "zmb_no_cha_ching", id.0 as i32, here);
        diag::info!(
            Sim,
            "zombies: no room for client {}'s {what:?} at {here:.0?}",
            id.0
        );
        return;
    };
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            angles: [angles[0], angles[1]],
            look: LOOKS + what as u8,
            anim: CreatureAnim::Calm,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    let Some(body) = crate::creatures::spawn(world, body) else {
        return;
    };
    turn_to(world, body, angles);
    let mut placed = Placed {
        body,
        at,
        yaw: angles[1],
        on: what == Gear::Turbine,
        on_ms: now,
        next_ms: now,
        turns_ms: now,
        hums_ms: now,
        armed: false,
        swings: None,
        harm: 0,
    };
    match what {
        Gear::Trample => {
            crate::creatures::does(world, body, CreatureAnim::Rise, now);
            play(world, tick, "zmb_highrise_launcher_reset_loop", 2046, at);
            placed.next_ms = now + RESET_MS;
        }
        Gear::Turbine => {
            crate::creatures::does(world, body, CreatureAnim::Idle, now);
        }
        _ => {}
    }
    z.host.gear.own[i].placed = Some(placed);
    play(world, tick, "zmb_buildable_piece_add", 2046, at);
    diag::info!(
        Sim,
        "zombies: client {} puts the {what:?} at {at:.0?}",
        id.0
    );
}

/// Where a turbine runs.
pub(super) fn turbines(z: &Zombies) -> Vec<[f32; 3]> {
    let all = z.host.gear.own.iter().filter(|o| o.what == Gear::Turbine);
    all.filter_map(|o| o.placed.filter(|p| p.on).map(|p| p.at))
        .collect()
}

/// The steam tramples that are down, and the way they face.
pub(super) fn tramples(z: &Zombies) -> Vec<([f32; 3], f32)> {
    let all = z.host.gear.own.iter().filter(|o| o.what == Gear::Trample);
    all.filter_map(|o| o.placed.map(|p| (p.at, p.yaw)))
        .collect()
}

/// A wall's has its own way to lie, which spawning leaves out.
fn turn_to(world: &mut FrameWorld, body: u32, angles: [f32; 3]) {
    if let Some(c) = world.creatures.list.iter_mut().find(|c| c.view.id == body) {
        c.view.angles = [angles[0], angles[1]];
    }
}

/// The floor in front of `id`.
fn ahead(world: &FrameWorld, id: ClientId, far: f32) -> Option<([f32; 3], [f32; 3])> {
    let ps = world.player(id)?;
    let yaw = ps.viewangles[1];
    let (sin, cos) = yaw.to_radians().sin_cos();
    let [x, y, z] = ps.origin;
    let (from, over) = ([x, y, z + 30.0], [x + cos * far, y + sin * far, z + 30.0]);
    if !crate::creatures::clear_line(world, from, over, 8.0) {
        return None;
    }
    let under = [over[0], over[1], z - 40.0];
    let hit = world.trace_world(over, under, [0.0; 3], [0.0; 3], crate::creatures::SOLID);
    if hit.fraction >= 1.0 || hit.startsolid != 0 {
        return None;
    }
    let down = over[2] + (under[2] - over[2]) * hit.fraction;
    Some(([over[0], over[1], down], [0.0, yaw, 0.0]))
}

/// The wall `id` looks at: the blade lies flat, and comes out of it.
fn on_wall(world: &FrameWorld, id: ClientId) -> Option<([f32; 3], [f32; 3])> {
    let ps = world.player(id)?;
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    let way = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ];
    let [x, y, z] = ps.origin;
    let eye = [x, y, z + 58.0];
    let to: [f32; 3] = std::array::from_fn(|i| eye[i] + way[i] * 100.0);
    let hit = world.trace_world(eye, to, [0.0; 3], [0.0; 3], crate::creatures::SOLID);
    let normal = hit.normal;
    if hit.fraction >= 1.0 || hit.startsolid != 0 || normal[2].abs() > 0.3 {
        return None;
    }
    let at = std::array::from_fn(|i| eye[i] + (to[i] - eye[i]) * hit.fraction + normal[i]);
    let out = normal[1].atan2(normal[0]).to_degrees();
    Some((at, [-90.0, out + 180.0, 0.0]))
}

fn flicker(world: &mut FrameWorld, own: &mut Own, now: i32) {
    let Some(placed) = own.placed.as_mut() else {
        return;
    };
    let mut between = |a: i32, b: i32| {
        now + 1_000 * a
            + world
                .combat_rng_mut()
                .next_index(((b - a) * 1_000) as usize) as i32
    };
    if own.left >= TIRED {
        placed.on = true;
        placed.turns_ms = now;
    } else if now >= placed.turns_ms {
        let weak = own.left < DYING;
        // It has just begun to falter, or changes again.
        placed.on = !placed.on || placed.turns_ms == 0;
        placed.turns_ms = match (placed.on, weak) {
            (true, false) => between(12, 20),
            (false, false) => between(3, 8),
            (true, true) => between(3, 7),
            (false, true) => between(6, 12),
        };
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let here: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
    let gone: Vec<ClientId> = z.host.gear.own.iter().map(|o| o.id).collect();
    for id in gone.into_iter().filter(|id| !here.contains(id)) {
        lose(world, z, id);
    }
    let mut all = std::mem::take(&mut z.host.gear.own);
    let fed = |all: &[Own], at: [f32; 3]| {
        all.iter().any(|o| {
            o.what == Gear::Turbine
                && o.placed
                    .is_some_and(|p| p.on && dist2(p.at, at) < POWERS * POWERS)
        })
    };
    let eaters: Vec<[f32; 3]> = all
        .iter()
        .filter(|o| needs_power(o.what))
        .filter_map(|o| o.placed.map(|p| p.at))
        .collect();
    let second = now % 1_000 < crate::MATCH_TICK_MS as i32;
    for own in all.iter_mut().filter(|o| o.what == Gear::Turbine) {
        let Some(placed) = own.placed else {
            continue;
        };
        if second && placed.on {
            let near = eaters
                .iter()
                .filter(|at| dist2(**at, placed.at) < POWERS * POWERS);
            own.left -= 1 + FEEDS * near.count() as i32;
        }
        flicker(world, own, now);
        let Some(placed) = own.placed else {
            continue;
        };
        let gait = match own.left {
            left if left < DYING => CreatureAnim::Run,
            left if left < TIRED => CreatureAnim::Walk,
            _ => CreatureAnim::Idle,
        };
        let body = world
            .creatures
            .list
            .iter()
            .find(|c| c.view.id == placed.body);
        if body.is_some_and(|c| c.view.anim != gait) {
            crate::creatures::does(world, placed.body, gait, now);
        }
    }
    let powered: Vec<bool> = all
        .iter()
        .map(|o| !needs_power(o.what) || o.placed.is_some_and(|p| fed(&all, p.at)))
        .collect();
    for (own, powered) in all.iter_mut().zip(powered) {
        if own.what != Gear::Turbine {
            let had = own.left;
            run(world, tick, own, powered, now);
            if let Some(placed) = own.placed
                && own.what == Gear::Trample
                && own.left < had
            {
                heights::flung(z, placed.at, (had - own.left) as usize);
            }
            if let Some(placed) = own.placed
                && own.what == Gear::Subwoofer
                && placed.next_ms == now + BLAST_MS
            {
                mined::blasted(z, placed.at, placed.yaw);
            }
        } else if let Some(placed) = own.placed.as_mut().filter(|p| p.on && now >= p.hums_ms) {
            placed.hums_ms = now + 2_500;
            play(world, tick, "zmb_turbine_pulse", 2046, placed.at);
        }
        if own.placed.is_some_and(|p| p.harm > HOLDS) {
            diag::info!(
                Sim,
                "zombies: client {} has the {:?} broken",
                own.id.0,
                own.what
            );
            own.left = 0;
        }
        // Used up, it goes to pieces, and another can be had at its bench.
        if own.left <= 0
            && let Some(placed) = own.placed.take()
        {
            crate::creatures::take_away(world, placed.body);
            effect(
                world,
                tick,
                "maps/zombie/fx_zmb_tranzit_turbine_explo",
                placed.at,
            );
            play(world, tick, "zmb_turbine_explo", 2046, placed.at);
            diag::info!(
                Sim,
                "zombies: client {}'s {:?} is used up",
                own.id.0,
                own.what
            );
        }
    }
    all.retain(|o| o.left > 0);
    swipes(world, tick, &mut all, &mut z.host.gear.swiped, now);
    z.host.gear.own = all;
    doors(world, tick, z, now);
    for i in 0..z.view.players.len() {
        let id = z.view.players[i].id;
        let own = z.host.gear.own.iter().find(|o| o.id == id);
        z.view.players[i].gear = own.map_or(0, |o| {
            (o.what as u8 + 1) | u8::from(o.placed.is_some()) << 4
        });
    }
}

fn run(world: &mut FrameWorld, tick: Tick, own: &mut Own, powered: bool, now: i32) {
    let Some(placed) = own.placed.as_mut() else {
        return;
    };
    let at = placed.at;
    if needs_power(own.what) && placed.on != powered {
        (placed.on, placed.on_ms) = (powered, now);
        let anim = if powered {
            CreatureAnim::Slam
        } else {
            CreatureAnim::Calm
        };
        crate::creatures::does(world, placed.body, anim, now);
        let sound = match (own.what, powered) {
            (Gear::Turret, true) => "wpn_zmb_turret_start",
            (Gear::Turret, false) => "wpn_zmb_turret_stop",
            (Gear::Subwoofer, true) => "zmb_subwoofer_layer2",
            (Gear::Subwoofer, false) => "zmb_headchopper_back",
            (_, true) => "wpn_zmb_electrap_start",
            (_, false) => "wpn_zmb_electrap_stop",
        };
        play(world, tick, sound, 2046, at);
    }
    let had = own.left;
    match own.what {
        Gear::Turbine => {}
        Gear::Trap if placed.on && now - placed.on_ms > TRAP_WAITS_MS => {
            if now >= placed.hums_ms {
                placed.hums_ms = now + 4_750;
                play(world, tick, "wpn_zmb_electrap_loop", 2046, at);
            }
            let within = |o: [f32; 3]| dist2(o, at) < TRAP_REACH * TRAP_REACH;
            if crate::creatures::kill_where(world, tick, now, |c| within(c.origin)) > 0 {
                play(world, tick, "wpn_zmb_electrap_zap", 2046, at);
            }
            if now >= placed.next_ms {
                placed.next_ms = now + 1_000;
                for (id, _) in world.players_on_foot().into_iter().filter(|p| within(p.1)) {
                    crate::map_pieces::burn(world, tick, id, 25);
                }
            }
        }
        Gear::Turret if placed.on && now >= placed.next_ms => {
            placed.next_ms = now + TURRET_SHOT_MS;
            shoot(world, tick, placed, now);
        }
        Gear::Subwoofer if placed.on && now >= placed.next_ms.max(placed.on_ms + 2_000) => {
            placed.next_ms = now + BLAST_MS;
            own.left -= blast(world, tick, placed, now);
        }
        Gear::Trample => {
            own.left -= trample(world, tick, placed, now);
        }
        Gear::Chopper => own.left -= chop(world, tick, placed, now),
        _ => {}
    }
    if own.left < had {
        diag::info!(
            Sim,
            "zombies: the {:?} fells {}, {} left in it",
            own.what,
            had - own.left,
            own.left
        );
    }
}

/// The dead who pass one turn on it.
fn swipes(
    world: &mut FrameWorld,
    tick: Tick,
    all: &mut [Own],
    swiped: &mut Vec<(u32, i32)>,
    now: i32,
) {
    swiped.retain(|s| s.1 > now);
    for own in all.iter_mut() {
        let Some(placed) = own.placed.as_mut() else {
            continue;
        };
        let let_be = match own.what {
            // Whoever comes near a ready one is thrown.
            Gear::Trample => placed.armed,
            Gear::Chopper => own.left > CHOPS - FEARED,
            _ => false,
        };
        if let_be {
            continue;
        }
        let dead = world.creatures.list.iter().filter(|c| {
            c.alive()
                && c.view.kind == CreatureKind::Zombie
                && c.view.owner == NO_OWNER
                && c.heads_for.is_none()
                && c.climb.is_none()
                && now >= c.busy_until_ms
                && SWIPES_WITHIN.contains(&flat(c.view.origin, placed.at))
                && (c.view.origin[2] - placed.at[2]).abs() < SWIPES_UP
        });
        let near: Vec<Creature> = dead
            .map(|c| c.view)
            .filter(|c| swiped.iter().all(|s| s.0 != c.id))
            .collect();
        for view in near {
            let ms = crate::creatures::swipes_at(world, view.id, placed.at, now);
            let rest = world.combat_rng_mut().next_index(1_000) as i32;
            swiped.push((view.id, now + ms + rest));
            attack_sound(world, tick, &view);
            play(
                world,
                tick,
                "fly_riotshield_zm_impact_flesh",
                2046,
                placed.at,
            );
            placed.harm += SWIPE;
            diag::info!(
                Sim,
                "zombies: one of the dead swings at the {:?}, {} of {HOLDS}",
                own.what,
                placed.harm
            );
        }
    }
}

/// Grenades batter what stands near them.
pub(crate) fn blown(world: &mut FrameWorld, blast: &crate::damage::ExplosionBlast) {
    let name = world.weapon_script_name(blast.weapon);
    if !["grenade", "semtex", "bomb"]
        .iter()
        .any(|n| name.contains(n))
    {
        return;
    }
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    for placed in z.host.gear.own.iter_mut().filter_map(|o| o.placed.as_mut()) {
        let far = dist2(placed.at, blast.origin).sqrt() / blast.radius.max(1.0);
        if far < 1.0 {
            let most = blast.inner_damage - blast.outer_damage;
            placed.harm += ((blast.outer_damage + most * (1.0 - far)) * 5.0) as i32;
        }
    }
}

/// How far off the way it faces `to` is, as a cosine.
fn faced(placed: &Placed, to: [f32; 3]) -> f32 {
    let (sin, cos) = placed.yaw.to_radians().sin_cos();
    let d = [to[0] - placed.at[0], to[1] - placed.at[1]];
    (d[0] * cos + d[1] * sin) / d[0].hypot(d[1]).max(1.0)
}

fn sees(world: &FrameWorld, placed: &Placed, to: [f32; 3]) -> bool {
    let from = [placed.at[0], placed.at[1], placed.at[2] + 40.0];
    let chest = [to[0], to[1], to[2] + 45.0];
    crate::creatures::clear_line(world, from, chest, 1.0)
}

fn shoot(world: &mut FrameWorld, tick: Tick, placed: &Placed, now: i32) {
    let near = crate::creatures::standing(world)
        .into_iter()
        .filter(|(_, o)| flat(*o, placed.at) < TURRET_REACH && faced(placed, *o) > 0.5)
        .filter(|(_, o)| sees(world, placed, *o))
        .min_by(|a, b| dist2(a.1, placed.at).total_cmp(&dist2(b.1, placed.at)));
    let Some((mark, at)) = near else {
        return;
    };
    let d: [f32; 3] = std::array::from_fn(|i| at[i] - placed.at[i]);
    let far = math_iw4::vec3_length(d).max(1.0);
    let way = d.map(|d| d / far);
    let muzzle = [
        placed.at[0] + way[0] * 30.0,
        placed.at[1] + way[1] * 30.0,
        placed.at[2] + 42.0,
    ];
    effect_facing(
        world,
        tick,
        "weapon/muzzleflashes/fx_muz_smg_flash_3p",
        muzzle,
        way,
    );
    if now / TURRET_SHOT_MS % 2 == 0 {
        play(world, tick, "wpn_zmb_turret_fire_loop_npc", 2046, placed.at);
    }
    if crate::creatures::wear_down(world, mark, TURRET_DAMAGE) <= 0 {
        crate::creatures::kill_where(world, tick, now, |c| c.id == mark);
    }
}

fn blast(world: &mut FrameWorld, tick: Tick, placed: &Placed, now: i32) -> i32 {
    let (sin, cos) = placed.yaw.to_radians().sin_cos();
    let mouth = [placed.at[0], placed.at[1], placed.at[2] + 30.0];
    effect_facing(
        world,
        tick,
        "maps/zombie_buried/fx_buried_subwoofer_blast",
        mouth,
        [cos, sin, 0.0],
    );
    play(world, tick, "zmb_subwoofer_layer1", 2046, mouth);
    let [_, throws, knocks] = BLAST_REACH;
    let hit: Vec<(u32, f32)> = crate::creatures::standing(world)
        .into_iter()
        .map(|(id, o)| (id, o, flat(o, placed.at)))
        .filter(|(_, o, far)| *far < knocks && faced(placed, *o) > 0.707 && sees(world, placed, *o))
        .map(|(id, _, far)| (id, far))
        .collect();
    let mut fell = crate::creatures::kill_where(world, tick, now, |c| {
        hit.iter().any(|(id, far)| *id == c.id && *far < throws)
    });
    for (id, _) in hit.iter().filter(|(_, far)| *far >= throws) {
        if crate::creatures::wear_down(world, *id, KNOCK_DAMAGE) <= 0 {
            fell += crate::creatures::kill_where(world, tick, now, |c| c.id == *id);
        } else {
            afterlife::stun(world, *id, 1, now);
        }
    }
    fell as i32
}

fn trample(world: &mut FrameWorld, tick: Tick, placed: &mut Placed, now: i32) -> i32 {
    if now < placed.next_ms {
        return 0;
    }
    if !placed.armed {
        placed.armed = true;
        crate::creatures::does(world, placed.body, CreatureAnim::Idle, now);
    }
    let (sin, cos) = placed.yaw.to_radians().sin_cos();
    let on = |o: [f32; 3]| {
        let d = [o[0] - placed.at[0], o[1] - placed.at[1]];
        let (ahead, side) = (d[0] * cos + d[1] * sin, d[1] * cos - d[0] * sin);
        (-54.0..24.0).contains(&ahead)
            && side.abs() < 39.0
            && (-20.0..40.0).contains(&(o[2] - placed.at[2]))
    };
    let riders: Vec<ClientId> = world
        .players_on_foot()
        .into_iter()
        .filter(|p| on(p.1))
        .map(|p| p.0)
        .collect();
    let fell = crate::creatures::kill_where(world, tick, now, |c| on(c.origin));
    if riders.is_empty() && fell == 0 {
        return 0;
    }
    for id in &riders {
        if let Some(ps) = world.player_mut(*id) {
            ps.origin[2] += 8.0;
            ps.velocity = [
                cos * LAUNCH_SPEED * 0.5,
                sin * LAUNCH_SPEED * 0.5,
                LAUNCH_SPEED * 0.866,
            ];
        }
    }
    placed.armed = false;
    let rests = if riders.is_empty() {
        QUICK_RESET_MS
    } else {
        RESET_MS
    };
    placed.next_ms = now + LAUNCH_MS + rests;
    crate::creatures::does(world, placed.body, CreatureAnim::Attack, now);
    play(world, tick, "zmb_highrise_launcher_launch", 2046, placed.at);
    effect(
        world,
        tick,
        "maps/zombie_highrise/fx_highrise_trmpl_steam_os",
        placed.at,
    );
    fell as i32
}

fn chop(world: &mut FrameWorld, tick: Tick, placed: &mut Placed, now: i32) -> i32 {
    // Up to a blade's width to either side of it, and as far out of the wall.
    let out = (placed.yaw + 180.0).to_radians();
    let under = |o: [f32; 3], high: f32| {
        let d = [o[0] - placed.at[0], o[1] - placed.at[1]];
        let (away, side) = (
            d[0] * out.cos() + d[1] * out.sin(),
            d[1] * out.cos() - d[0] * out.sin(),
        );
        (-10.0..79.0).contains(&away)
            && side.abs() < 79.0
            && (o[2]..o[2] + high).contains(&placed.at[2])
    };
    let Some((since, done)) = placed.swings else {
        let standing = crate::creatures::standing(world);
        if standing.iter().any(|(_, o)| under(*o, 72.0)) {
            placed.swings = Some((now, 0));
            crate::creatures::does(world, placed.body, CreatureAnim::Attack, now);
        }
        return 0;
    };
    let gone = now - since;
    if gone >= SWING_MS {
        placed.swings = None;
        crate::creatures::does(world, placed.body, CreatureAnim::Calm, now);
        return 0;
    }
    if SLICES_MS.get(done).is_none_or(|at| gone < *at) {
        return 0;
    }
    placed.swings = Some((since, done + 1));
    play(world, tick, "zmb_headchopper_swing", 2046, placed.at);
    let fell = crate::creatures::kill_where(world, tick, now, |c| under(c.origin, 72.0));
    if fell > 0 {
        effect(
            world,
            tick,
            "maps/zombie_buried/fx_buried_headchopper_os",
            placed.at,
        );
    }
    let people = world.players_on_foot();
    for (id, o) in people {
        let high = world
            .player(id)
            .map_or(0.0, |ps| ps.view_height_current + 8.0);
        if under(o, high) {
            crate::map_pieces::burn(world, tick, id, 50);
        }
    }
    fell as i32
}

/// The doors only a turbine opens: they shut again without one, though not
/// on anybody.
fn doors(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    for (i, door) in map.doors.iter().enumerate().filter(|(_, d)| d.local) {
        let fed = door.triggers.iter().any(|at| powers(z, *at));
        let open = z.host.gear.open.contains(&i);
        if fed && !open && !z.view.open[i] {
            z.host.gear.open.push(i);
            open_door(world, tick, z, i, now);
        } else if !fed && open {
            let near = |o: [f32; 3]| {
                let mut parts = door.pieces.iter();
                parts.any(|p| flat(p.origin, o) < DOORWAY)
            };
            let people = world.players_on_foot();
            if people.iter().any(|p| near(p.1)) {
                continue;
            }
            z.host.gear.open.retain(|o| *o != i);
            shut_door(world, tick, z, i, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_follows_the_last_one_before_it() {
        assert_eq!(LOOKS + Gear::Turbine as u8, 47);
        assert_eq!(LOOKS + Gear::Chopper as u8, 52);
        assert!(needs_power(Gear::Turret) && !needs_power(Gear::Trample));
    }
}

//! Origins' tank: for a price it drives half its round, from the church to
//! the bunkers or back, with whoever is on its roof. It burns the dead
//! before it, runs over who stands there, and has to cool after each ride.
//! It rides as TranZit's bus does, whose ways of carrying people it shares.

use super::*;

const COST: i32 = 500;
/// Units a second, and how soon it has them.
const SPEED: f32 = 140.0;
const GATHERS: f32 = 60.0;
const BRAKES_WITHIN: f32 = 160.0;
const COOLS_MS: [i32; 2] = [2_000, 120_000];
/// From its middle: the box at its front that starts it.
const CONTROLS: [f32; 3] = [205.0, 40.0, 100.0];
const CONTROLS_REACH: f32 = 80.0;
const ROOF: f32 = 96.0;
/// Its three flames: where from, and which way.
const FLAMES: [([f32; 3], f32); 3] = [
    ([270.0, 0.0, 70.0], 0.0),
    ([124.0, -92.0, 70.0], 0.0),
    ([124.0, 92.0, 70.0], 0.0),
];
const FLAME_REACH: f32 = 80.0;
const FLAME_MS: i32 = 6_000;
const IDLE_FLAME_MS: i32 = 3_000;
const FLAME: &str = "maps/zombie_tomb/fx_tomb_mech_wpn_flamethrower";
/// The drops along the way, a round apart to begin with.
const DROPS_WITHIN: f32 = 500.0;
const DROP_ROUNDS: [usize; 2] = [8, 4];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Ready,
    Goes,
    Cools(i32),
}

#[derive(Clone, Copy, Debug, Default)]
struct Flame {
    until_ms: i32,
    next_ms: i32,
    shown_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct TankHost {
    stage: Stage,
    /// Which of its stops it is at, or makes for.
    stop: usize,
    speed: f32,
    along: f32,
    /// Seconds of riding, each rider's.
    warm: f32,
    /// Somebody has started it once; it was called, and the way back is free.
    known: bool,
    called: bool,
    free: bool,
    hums_ms: i32,
    flames: [Flame; 3],
    /// By drop: the round from which there is one.
    drops: Vec<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TankUse {
    Mount,
    Start(bool),
    Cools,
    Call,
}

impl TankUse {
    pub(super) fn hint(self) -> ZombieHint {
        let (cost, what) = match self {
            Self::Mount => (0, 51),
            Self::Start(free) => (if free { 0 } else { COST }, 52),
            Self::Cools => (0, 53),
            Self::Call => (COST, 54),
        };
        ZombieHint::Lift { cost, what }
    }
}

fn tank(z: &Zombies) -> Option<(&plan::Bus, &plan::Tank)> {
    let bus = z.map.second.bus.as_ref()?;
    Some((bus, bus.tank.as_ref()?))
}

/// How it stands at the start.
pub(super) fn first(z: &mut Zombies) -> f32 {
    let map = Arc::clone(&z.map);
    z.host.tank = TankHost::default();
    let Some(tank) = map.second.bus.as_ref().and_then(|b| b.tank.as_ref()) else {
        return 0.0;
    };
    z.host.tank.drops = (0..tank.drops.len()).map(|i| 1 + i as u16).collect();
    z.host.tank.along = tank.stops.first().copied().unwrap_or(0.0);
    z.host.tank.along
}

pub(super) fn offers(
    world: &FrameWorld,
    z: &Zombies,
    id: ClientId,
) -> Vec<([f32; 3], f32, TankUse)> {
    let Some((bus, tank)) = tank(z) else {
        return Vec::new();
    };
    let host = &z.host.tank;
    let mut out = Vec::new();
    let aboard = bus::is_aboard(z, id);
    let mid = bus.pieces[0].origin;
    let spot = |p: [f32; 3]| bus::front(z, std::array::from_fn(|a| mid[a] + p[a]));
    if !aboard {
        if let Some(ps) = world.player(id)
            && bus::is_near(z, ps.origin, 60.0)
            && host.speed < 1.0
        {
            out.push((ps.origin, USE_REACH, TankUse::Mount));
        }
    } else {
        let what = match host.stage {
            Stage::Ready => Some(TankUse::Start(host.free)),
            Stage::Cools(_) => Some(TankUse::Cools),
            Stage::Goes => None,
        };
        out.extend(what.map(|what| (spot(CONTROLS), CONTROLS_REACH, what)));
    }
    if host.known && host.stage != Stage::Goes {
        for (i, at) in tank
            .calls
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != host.stop)
        {
            let what = match host.stage {
                Stage::Ready => TankUse::Call,
                _ => TankUse::Cools,
            };
            let _ = i;
            out.push((*at, USE_REACH, what));
        }
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: TankUse,
) {
    match what {
        TankUse::Mount => {
            let Some(at) = world.player(id).map(|ps| ps.origin) else {
                return;
            };
            let Some(to) = bus::onto(z, at, ROOF) else {
                return;
            };
            if let Some(ps) = world.player_mut(id) {
                ps.origin = to;
                ps.velocity = [0.0; 3];
                ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
            }
        }
        TankUse::Start(free) => {
            if free || pay(world, tick, z, id, COST) {
                starts(world, tick, z, false);
            }
        }
        TankUse::Call => {
            if pay(world, tick, z, id, COST) {
                starts(world, tick, z, true);
            }
        }
        TankUse::Cools => {}
    }
}

fn starts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, called: bool) {
    let stops = tank(z).map_or(1, |(_, t)| t.stops.len().max(1));
    let host = &mut z.host.tank;
    host.stage = Stage::Goes;
    host.stop = (host.stop + 1) % stops;
    (host.known, host.called, host.free) = (true, called, false);
    host.warm = 0.0;
    let at = bus::middle(z);
    play(world, tick, "zmb_tank_start", 2046, at);
    diag::info!(Sim, "zombies: the tank leaves, called {called}");
}

/// Testing: it goes now.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) -> bool {
    if tank(z).is_none() {
        return false;
    }
    match z.host.tank.stage {
        Stage::Goes => {
            // Nearly there.
            let long = tank(z).map_or(1.0, |(b, _)| b.round.long);
            let goal = tank(z).map_or(0.0, |(_, t)| t.stops[z.host.tank.stop]);
            z.host.tank.along = (goal - 700.0).rem_euclid(long);
        }
        _ => starts(world, tick, z, false),
    }
    true
}

/// Drives it on, and says how far along its way it is.
pub(super) fn drives(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) -> f32 {
    let map = Arc::clone(&z.map);
    let Some((bus, tank)) = map
        .second
        .bus
        .as_ref()
        .and_then(|b| Some((b, b.tank.as_ref()?)))
    else {
        return 0.0;
    };
    let dt = crate::MATCH_TICK_MS as f32 * 0.001;
    let at = bus::middle(z);
    let riders = z
        .view
        .players
        .iter()
        .filter(|p| bus::is_aboard(z, p.id))
        .count();
    match z.host.tank.stage {
        Stage::Ready => {
            if now >= z.host.tank.hums_ms {
                z.host.tank.hums_ms = now + 7_400;
                play(world, tick, "zmb_tank_idle", 2046, at);
            }
        }
        Stage::Cools(until) => {
            if now >= z.host.tank.hums_ms {
                z.host.tank.hums_ms = now + 4_400;
                play(world, tick, "zmb_tank_fuel_loop", 2046, at);
            }
            if now >= until {
                z.host.tank.stage = Stage::Ready;
                play(world, tick, "zmb_tank_ready", 2046, at);
            }
        }
        Stage::Goes => {
            let host = &mut z.host.tank;
            host.warm += riders as f32 * dt;
            let goal = tank.stops[host.stop];
            let left = (goal - host.along).rem_euclid(bus.round.long.max(1.0));
            let most = if left < BRAKES_WITHIN {
                (left / BRAKES_WITHIN * SPEED).max(20.0)
            } else {
                SPEED
            };
            host.speed = (host.speed + GATHERS * dt).min(most);
            let step = host.speed * dt;
            if now >= host.hums_ms {
                host.hums_ms = now + 13_900;
                play(world, tick, "zmb_tank_loop", 2046, at);
            }
            if step >= left {
                let host = &mut z.host.tank;
                host.along = goal;
                host.speed = 0.0;
                let cools = (host.warm * 1_000.0) as i32;
                host.stage = Stage::Cools(now + cools.clamp(COOLS_MS[0], COOLS_MS[1]));
                host.free = host.called;
                host.hums_ms = now;
                play(world, tick, "zmb_tank_stop", 2046, at);
                diag::info!(
                    Sim,
                    "zombies: the tank is at its stop {}, {:.0} s warm",
                    host.stop,
                    host.warm
                );
            } else {
                host.along = (host.along + step).rem_euclid(bus.round.long.max(1.0));
            }
            burns(world, tick, z, bus, now);
            if riders > 0 {
                drops(world, tick, z, tank, at);
            }
        }
    }
    z.host.tank.along
}

fn drops(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, tank: &plan::Tank, at: [f32; 3]) {
    use PowerUp as P;
    const MAY: [PowerUp; 4] = [P::Nuke, P::MaxAmmo, P::InstaKill, P::DoublePoints];
    for (i, (node, lands)) in tank.drops.iter().enumerate() {
        if z.view.round < z.host.tank.drops[i] || flat(*node, at) > DROPS_WITHIN {
            continue;
        }
        let rng = world.combat_rng_mut();
        let waits = DROP_ROUNDS[0] + rng.next_index(DROP_ROUNDS[1]);
        let what = MAY[rng.next_index(MAY.len())];
        z.host.tank.drops[i] = z.view.round + waits as u16;
        drop_power_up(world, tick, what, *lands);
    }
}

fn burns(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, bus: &plan::Bus, now: i32) {
    let mid = bus.pieces[0].origin;
    for (i, (from, side)) in FLAMES.into_iter().enumerate() {
        let spot = |p: [f32; 3]| bus::front(z, std::array::from_fn(|a| mid[a] + p[a]));
        let (sin, cos) = side.to_radians().sin_cos();
        let tip = spot(from);
        let reach = spot([
            from[0] + cos * FLAME_REACH,
            from[1] + sin * FLAME_REACH,
            from[2],
        ]);
        let way = std::array::from_fn(|a| (reach[a] - tip[a]) / FLAME_REACH);
        let within = |c: &Creature| {
            c.kind != CreatureKind::PowerUp
                && flat(c.origin, reach) < FLAME_REACH
                && (c.origin[2] - reach[2]).abs() < 110.0
        };
        let mut flame = z.host.tank.flames[i];
        if now >= flame.until_ms && now >= flame.next_ms {
            let any = world
                .creatures
                .list
                .iter()
                .any(|c| c.alive() && within(&c.view));
            let idle = flame.next_ms != 0;
            if any || idle {
                flame.until_ms = now + if any { FLAME_MS } else { IDLE_FLAME_MS };
                play(world, tick, "zmb_tank_flame_start", 2046, tip);
            }
            let rest = world.combat_rng_mut().next_index(3_000) as i32;
            flame.next_ms = now.max(flame.until_ms) + 3_000 + rest;
        }
        if now < flame.until_ms {
            if now >= flame.shown_ms {
                flame.shown_ms = now + 250;
                effect_facing(world, tick, FLAME, tip, way);
            }
            crate::creatures::kill_where(world, tick, now, |c| {
                c.kind != CreatureKind::Panzer && within(c)
            });
        }
        z.host.tank.flames[i] = flame;
    }
}

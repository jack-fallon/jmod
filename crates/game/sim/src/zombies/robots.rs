//! Origins' giant robots. One after the other they come over the hills and
//! cross the map, every fourth round all three, and whatever is under a foot
//! as it comes down is dead. One sole of each has a hatch: shot open, it
//! takes whoever stands under it up to the head, for a while, and a tube
//! blows them out again.

use super::secrets::strikes;
use super::*;
use crate::zombies_map::{Robot, Robots, Tread};

/// Its looks, five for each: no hatch, one left or right, and those open.
const LOOKS: u8 = 60;
/// Over the hills, across the map, and off again.
const COMES_MS: i32 = 18_333;
const CROSSES_MS: i32 = 67_167;
const GOES_MS: i32 = 21_100;
const WAITS_MS: i32 = 10_000;
const RESTS_MS: i32 = 5_000;
/// A foot stays down this long, and is then in the air until the next fall.
const STANDS_MS: i32 = 4_700;
const SWINGS_MS: i32 = 2_800;
const STRIDE: f32 = 1_790.0;
const SWINGS_UP: f32 = 330.0;
const SOLE: [f32; 3] = [300.0, 150.0, 60.0];
/// What the map's own marks have under them.
const MARK: f32 = 55.0;
/// All three come in such a round.
const ALL_ROUNDS: u16 = 4;
/// Nobody is stepped on here.
const NICHE: ([f32; 3], [f32; 3]) = ([-493.0, -198.0, 389.0], [40.0, 32.0, 75.0]);
const HEAD_MS: i32 = 25_000;
const WARNS_MS: i32 = 10_000;
const BLOWS_MS: i32 = 3_000;
const FALLS_MS: i32 = 3_000;
const FALL: f32 = 3_000.0;
const LAMPS_NEAR: f32 = 620.0;

#[derive(Clone, Debug)]
struct Walk {
    robot: usize,
    since_ms: i32,
    body: Option<u32>,
    stage: u8,
    /// The foot with a hatch: the left one, or not.
    hatch: Option<bool>,
    open: bool,
    /// Counts what has been done of its steps.
    done: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seat {
    Head,
    Tube(i32, usize),
    Falls(i32),
}

#[derive(Clone, Copy, Debug)]
struct Rider {
    id: ClientId,
    robot: usize,
    since_ms: i32,
    /// Where the foot took them.
    from: [f32; 3],
    seat: Seat,
    warned_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct RobotsHost {
    walks: Vec<Walk>,
    next_ms: i32,
    last: Option<usize>,
    all_round: u16,
    riders: Vec<Rider>,
    /// Feet on the ground, and until when.
    down: Vec<(usize, usize, i32)>,
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.robots = RobotsHost::default();
    let Some(robots) = &map.second.robots else {
        return;
    };
    for robot in &robots.robots {
        for foot in robot.feet.iter().flatten() {
            solid(world, foot, false);
        }
    }
    for (_, _, lid) in &robots.lids {
        solid(world, lid, false);
    }
}

/// Whether `id` is in a head, or on the way down from it.
pub(super) fn is_away(z: &Zombies, id: ClientId) -> bool {
    z.host.robots.riders.iter().any(|r| r.id == id)
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], usize)> {
    let Some(robots) = &z.map.second.robots else {
        return Vec::new();
    };
    let sits = |r: &&Rider| r.id == id && r.seat == Seat::Head;
    let Some(rider) = z.host.robots.riders.iter().find(sits) else {
        return Vec::new();
    };
    let tubes = robots.robots[rider.robot].tubes.iter().enumerate();
    tubes.map(|(i, (asks, ..))| (*asks, i)).collect()
}

pub(super) fn leaves(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    tube: usize,
    now: i32,
) {
    if let Some(rider) = z.host.robots.riders.iter_mut().find(|r| r.id == id)
        && rider.seat == Seat::Head
    {
        rider.seat = Seat::Tube(now + BLOWS_MS, tube);
        if let Some(at) = world.player(id).map(|ps| ps.origin) {
            play(world, tick, "zmb_bot_timeout_steam", 2046, at);
            effect(
                world,
                tick,
                "maps/zombie_tomb/fx_tomb_robot_eject_steam",
                at,
            );
        }
    }
}

/// Where each giant that is about stands.
pub(super) fn walking(world: &FrameWorld, z: &Zombies) -> Vec<[f32; 3]> {
    let bodies = z.host.robots.walks.iter().filter_map(|w| w.body);
    let at = |id: u32| {
        world
            .creatures
            .list
            .iter()
            .find(|c| c.view.id == id)
            .map(|c| c.view.origin)
    };
    bodies.filter_map(at).collect()
}

/// Whether this is a round of all three, and one is still about.
pub(super) fn are_all_out(z: &Zombies) -> bool {
    z.host.robots.all_round == z.view.round && !z.host.robots.walks.is_empty()
}

/// Testing: the next one is at the map's edge now.
pub(super) fn hurry(z: &mut Zombies, now: i32) -> bool {
    if z.map.second.robots.is_none() {
        return false;
    }
    let robot = z.host.robots.last.map_or(0, |last| (last + 1) % 3);
    z.host.robots.last = Some(robot);
    sets_out(z, robot, Some(true), now - WAITS_MS - COMES_MS);
    true
}

fn look(walk: &Walk) -> u8 {
    let state = match (walk.hatch, walk.open) {
        (None, _) => 0,
        (Some(left), open) => 1 + u8::from(!left) + 2 * u8::from(open),
    };
    LOOKS + walk.robot as u8 * 5 + state
}

/// Where the sole of that foot is `t` into the walk.
fn sole(robot: &Robot, left: bool, t: i32) -> Option<[f32; 3]> {
    let mut before: Option<&Tread> = None;
    for tread in robot.treads.iter().filter(|tread| tread.left == left) {
        if t < tread.at_ms {
            let lifts = tread.at_ms - SWINGS_MS;
            let s = (t - lifts) as f32 / SWINGS_MS as f32;
            if s < 0.0 {
                return before.map(|b| b.spot).filter(|_| t >= 0);
            }
            let from = before.map_or(
                [tread.spot[0] - STRIDE, tread.spot[1], tread.spot[2]],
                |b| b.spot,
            );
            let even = s * s * (3.0 - 2.0 * s);
            let mut at: [f32; 3] =
                std::array::from_fn(|a| from[a] + (tread.spot[a] - from[a]) * even);
            at[2] += (s * std::f32::consts::PI).sin() * SWINGS_UP;
            return Some(at);
        }
        before = Some(tread);
    }
    before
        .map(|b| b.spot)
        .filter(|_| before.is_some_and(|b| t < b.at_ms + STANDS_MS))
}

/// Whether `at` is under a foot that comes down on `spot`.
fn is_under(robot: &Robot, spot: [f32; 3], at: [f32; 3]) -> bool {
    let half = robot
        .under
        .as_ref()
        .and_then(|u| u.bounds)
        .map_or([330.0, 150.0], |(lo, hi)| {
            [(hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5]
        });
    let ground = spot[2] - MARK;
    (at[0] - spot[0]).abs() < half[0]
        && (at[1] - spot[1]).abs() < half[1]
        && (-70.0..110.0).contains(&(at[2] - ground))
}

fn sets_out(z: &mut Zombies, robot: usize, hatch: Option<bool>, now: i32) {
    let steps = z
        .map
        .second
        .robots
        .as_ref()
        .map_or(0, |r| r.robots[robot].treads.len());
    z.host.robots.walks.push(Walk {
        robot,
        since_ms: now + WAITS_MS,
        body: None,
        stage: 0,
        hatch,
        open: false,
        done: vec![0; steps],
    });
}

fn choose(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let round = z.view.round;
    let rng = world.combat_rng_mut();
    let left = rng.next_index(2) == 0;
    if round > 0 && round % ALL_ROUNDS == 0 && z.host.robots.all_round != round {
        z.host.robots.all_round = round;
        z.host.robots.last = None;
        let own = rng.next_index(3);
        for (i, robot) in [2, 0, 1].into_iter().enumerate() {
            let hatch = (robot == own).then_some(left);
            sets_out(z, robot, hatch, now + i as i32 * 5_000);
        }
        diag::info!(Sim, "zombies: all three robots set out");
        return;
    }
    let last = z.host.robots.last;
    let mut robot = rng.next_index(3);
    if Some(robot) == last {
        robot = (robot + 1 + rng.next_index(2)) % 3;
    }
    z.host.robots.last = Some(robot);
    sets_out(z, robot, Some(left), now);
    diag::info!(Sim, "zombies: robot {robot} sets out, hatch left {left}");
}

/// Its body: over the hills, across, and off.
fn shows(
    world: &mut FrameWorld,
    tick: Tick,
    walk: &mut Walk,
    robot: &Robot,
    t: i32,
    now: i32,
) -> bool {
    if t >= COMES_MS + CROSSES_MS + GOES_MS {
        if let Some(body) = walk.body {
            crate::creatures::take_away(world, body);
        }
        return false;
    }
    if walk.body.is_none() {
        let body = CreatureBody {
            view: Creature {
                kind: CreatureKind::PowerUp,
                owner: NO_OWNER,
                origin: robot.origin,
                look: look(walk),
                anim: CreatureAnim::Rise,
                ..Creature::default()
            },
            health: 1,
            started_ms: now,
            expires_at_ms: i32::MAX,
            shut_in: true,
            ..CreatureBody::default()
        };
        walk.body = crate::creatures::spawn(world, body);
    }
    let Some(body) = walk.body else {
        return true;
    };
    let stage = match t {
        ..COMES_MS => 0,
        COMES_MS.. if t < COMES_MS + CROSSES_MS => 1,
        _ => 2,
    };
    if stage != walk.stage {
        walk.stage = stage;
        if stage == 1 {
            let first = world.players_on_foot().first().map(|p| p.0);
            if let Some(id) = first {
                say(world, tick, id, "see_robots", 50);
            }
        }
        let anim = [CreatureAnim::Rise, CreatureAnim::Climb, CreatureAnim::Leap];
        crate::creatures::look(world, body, look(walk));
        crate::creatures::does(world, body, anim[usize::from(stage)], now);
    }
    true
}

/// What a step does before it falls, as it falls, and after.
fn steps(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (walk, robots): (&mut Walk, &Robots),
    t: i32,
    now: i32,
) {
    let robot = &robots.robots[walk.robot];
    for (i, tread) in robot.treads.iter().enumerate() {
        let left = tread.at_ms - t;
        let hatch = walk.hatch == Some(tread.left);
        // By when: the leg, the alarm, the whistle, the fall.
        let reached = match left {
            ..=0 => 5,
            1..=100 => 4,
            101..=400 => 3,
            401..=1_100 => 2,
            1_101..=2_800 => 1,
            _ => 0,
        };
        while walk.done[i] < reached {
            walk.done[i] += 1;
            let high = [tread.spot[0], tread.spot[1], tread.spot[2] + 150.0];
            match walk.done[i] {
                1 => {
                    let leg = if tread.left {
                        "zmb_robot_leg_move_left"
                    } else {
                        "zmb_robot_leg_move_right"
                    };
                    play(world, tick, leg, 2046, high);
                    play(world, tick, "zmb_robot_foot_alarm", 2046, high);
                    for (id, at) in world.players_on_foot() {
                        if is_under(robot, tread.spot, at) {
                            say(world, tick, id, "warn_robot_foot", 60);
                        }
                    }
                    for lamp in robot
                        .lamps
                        .iter()
                        .filter(|l| flat(**l, tread.spot) < LAMPS_NEAR)
                    {
                        effect(
                            world,
                            tick,
                            "maps/zombie_tomb/fx_tomb_foot_warning_light_red",
                            *lamp,
                        );
                    }
                }
                2 => play(world, tick, "zmb_robot_pre_stomp_a", 2046, high),
                3 => play(world, tick, "zmb_robot_leg_whoosh", 2046, high),
                4 => falls_on(world, tick, z, (walk, robot), tread, hatch, now),
                _ => {
                    let ground = [tread.spot[0], tread.spot[1], tread.spot[2] - MARK];
                    effect(world, tick, "maps/zombie_tomb/fx_tomb_robot_dust", ground);
                    play(world, tick, "zmb_robot_foot_impact", 2046, tread.spot);
                    rest_foot(world, z, robots, walk, tread, hatch, now);
                }
            }
        }
    }
}

fn rest_foot(
    world: &mut FrameWorld,
    z: &mut Zombies,
    robots: &Robots,
    walk: &Walk,
    tread: &Tread,
    hatch: bool,
    now: i32,
) {
    let side = usize::from(!tread.left);
    if !(hatch && walk.open)
        && let Some(foot) = &robots.robots[walk.robot].feet[side]
    {
        place(world, foot, tread.spot, foot.angles);
        solid(world, foot, true);
        z.host.robots.down.push((walk.robot, side, now + STANDS_MS));
    }
    for (_, _, lid) in robots
        .lids
        .iter()
        .filter(|l| l.0 == walk.robot && l.1 == tread.spot)
    {
        solid(world, lid, true);
    }
}

fn falls_on(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (walk, robot): (&Walk, &Robot),
    tread: &Tread,
    hatch: bool,
    now: i32,
) {
    let killed = crate::creatures::kill_where(world, tick, now, |c| {
        !matches!(c.kind, CreatureKind::PowerUp | CreatureKind::Panzer)
            && is_under(robot, tread.spot, c.origin)
    });
    let under = |at: [f32; 3]| is_under(robot, tread.spot, at);
    if panzer::knocks(world, z, under, now, now + 10_000) > 0
        && let Some((id, _)) = world.players_on_foot().first()
    {
        say(world, tick, *id, "robot_crush_mech", 100);
    }
    boxes::trodden(world, tick, z, |at| is_under(robot, tread.spot, at), now);
    for (id, at) in world.players_on_foot() {
        let (mid, half) = NICHE;
        let niche = (0..3).all(|a| (at[a] - mid[a]).abs() < half[a] + 20.0);
        if !is_under(robot, tread.spot, at) || niche || is_away(z, id) {
            continue;
        }
        let stands = z.player(id).is_some_and(|p| !p.down);
        if hatch && walk.open && stands {
            takes(world, tick, z, (walk.robot, robot), id, at, now);
        } else {
            z.host.harm.push((id, 10_000, tread.spot));
            say(world, tick, id, "robot_crush_player", 100);
            diag::info!(
                Sim,
                "zombies: robot {} steps on client {}",
                walk.robot,
                id.0
            );
        }
    }
    if killed > 0 {
        let near = world
            .players_on_foot()
            .into_iter()
            .filter(|p| dist2(p.1, tread.spot) < 1_500.0 * 1_500.0);
        if let Some((id, _)) = near.collect::<Vec<_>>().first() {
            say(world, tick, *id, "robot_crush_zombie", 40);
        }
        diag::info!(Sim, "zombies: robot {} steps on {killed}", walk.robot);
    }
}

pub(super) fn sends(world: &mut FrameWorld, id: ClientId, at: [f32; 3], yaw: Option<f32>) {
    if let Some(ps) = world.player_mut(id) {
        ps.origin = at;
        ps.velocity = [0.0; 3];
        ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
        if let Some(yaw) = yaw {
            ps.delta_angles[1] += yaw - ps.viewangles[1];
        }
    }
}

fn takes(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (i, robot): (usize, &Robot),
    id: ClientId,
    from: [f32; 3],
    now: i32,
) {
    let taken = z.host.robots.riders.iter().filter(|r| r.robot == i).count();
    let Some((seat, yaw)) = robot.seats.get(taken % robot.seats.len().max(1)).copied() else {
        return;
    };
    sends(
        world,
        id,
        standing_room(world, seat).unwrap_or(seat),
        Some(yaw),
    );
    play(world, tick, "zmb_bot_elevator_ride_up", 2046, seat);
    say(world, tick, id, "enter_robot", 100);
    z.host.robots.riders.push(Rider {
        id,
        robot: i,
        since_ms: now,
        from,
        seat: Seat::Head,
        warned_ms: 0,
    });
    diag::info!(Sim, "zombies: client {} goes up into robot {i}", id.0);
}

/// Where whoever went up at `from` comes down again.
fn landing(robots: &Robots, from: [f32; 3]) -> [f32; 3] {
    // Out of the tank's bunker it is the platform beside it.
    let under_ground = from[2] < -180.0;
    let spots = if under_ground {
        &robots.ledges
    } else {
        &robots.landings
    };
    spots
        .iter()
        .copied()
        .min_by(|a, b| dist2(*a, from).total_cmp(&dist2(*b, from)))
        .unwrap_or(from)
}

fn carries(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, robots: &Robots, now: i32) {
    let mut riders = std::mem::take(&mut z.host.robots.riders);
    riders.retain_mut(|rider| {
        if !world.players_on_foot().iter().any(|p| p.0 == rider.id) {
            return false;
        }
        let robot = &robots.robots[rider.robot];
        match rider.seat {
            Seat::Head => {
                let over = rider.since_ms + HEAD_MS + WARNS_MS - now;
                let at = world.player(rider.id).map_or([0.0; 3], |ps| ps.origin);
                if over < WARNS_MS && now >= rider.warned_ms {
                    rider.warned_ms = now + 1_000;
                    play(world, tick, "zmb_bot_timeout_alarm", 2046, at);
                }
                if over <= 0 {
                    let far = |t: &([f32; 3], [f32; 3], f32)| dist2(t.0, at);
                    let tubes = robot.tubes.iter().enumerate();
                    let near = tubes.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
                    rider.seat = Seat::Tube(now + BLOWS_MS, near.map_or(0, |t| t.0));
                    play(world, tick, "zmb_bot_timeout_steam", 2046, at);
                    effect(
                        world,
                        tick,
                        "maps/zombie_tomb/fx_tomb_robot_eject_steam",
                        at,
                    );
                }
            }
            Seat::Tube(until, tube) => {
                if let Some((_, at, _)) = robot.tubes.get(tube) {
                    sends(world, rider.id, [at[0], at[1], at[2] + 4.0], None);
                }
                if now >= until {
                    rider.seat = Seat::Falls(now);
                    let at = landing(robots, rider.from);
                    play(world, tick, "zmb_giantrobot_exit", 2046, at);
                    say(world, tick, rider.id, "exit_robot", 100);
                    play(world, tick, "zmb_giantrobot_fall", 2046, at);
                }
            }
            Seat::Falls(since) => {
                let to = landing(robots, rider.from);
                let t = ((now - since) as f32 / FALLS_MS as f32).min(1.0);
                let high = FALL * (1.0 - t * t);
                let spot = standing_room(world, to).unwrap_or(to);
                sends(world, rider.id, [spot[0], spot[1], spot[2] + high], None);
                if t >= 1.0 {
                    effect(
                        world,
                        tick,
                        "maps/zombie_tomb/fx_tomb_mech_jump_landing",
                        to,
                    );
                    play(world, tick, "zmb_robot_foot_impact", 2046, to);
                    say(world, tick, rider.id, "air_chute_landing", 100);
                    diag::info!(
                        Sim,
                        "zombies: client {} is down from robot {}",
                        rider.id.0,
                        rider.robot
                    );
                    return false;
                }
            }
        }
        true
    });
    z.host.robots.riders = riders;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(robots) = &map.second.robots else {
        return;
    };
    let heard = std::mem::take(&mut z.host.secrets.heard);
    if z.view.round == 0 || z.view.phase == ZombiesPhase::Over {
        return;
    }
    carries(world, tick, z, robots, now);
    let lifted: Vec<_> = z
        .host
        .robots
        .down
        .iter()
        .filter(|d| now >= d.2)
        .copied()
        .collect();
    z.host.robots.down.retain(|d| now < d.2);
    for (robot, side, _) in lifted {
        if let Some(foot) = &robots.robots[robot].feet[side] {
            solid(world, foot, false);
        }
        for (_, _, lid) in robots.lids.iter().filter(|l| l.0 == robot) {
            solid(world, lid, false);
        }
    }
    if z.host.robots.walks.is_empty() {
        if z.host.robots.next_ms == 0 {
            z.host.robots.next_ms = now + RESTS_MS;
        } else if now >= z.host.robots.next_ms {
            z.host.robots.next_ms = 0;
            choose(world, z, now);
        }
    }
    let mut walks = std::mem::take(&mut z.host.robots.walks);
    walks.retain_mut(|walk| {
        let t = now - walk.since_ms;
        if t < 0 {
            return true;
        }
        let robot = &robots.robots[walk.robot];
        if !shows(world, tick, walk, robot, t, now) {
            return false;
        }
        if let Some(left) = walk.hatch.filter(|_| !walk.open)
            && let Some(sole) = sole(robot, left, t)
        {
            let box_ = (
                std::array::from_fn(|a| sole[a] - SOLE[a]),
                std::array::from_fn(|a| sole[a] + SOLE[a]),
            );
            if heard.iter().any(|(_, what)| strikes(world, what, box_)) {
                walk.open = true;
                effect(world, tick, "maps/zombie_tomb/fx_tomb_mech_death", sole);
                play(world, tick, "zmb_squest_robot_button_activate", 2046, sole);
                if let Some(body) = walk.body {
                    crate::creatures::look(world, body, look(walk));
                }
                diag::info!(Sim, "zombies: the hatch of robot {} is open", walk.robot);
            }
        }
        steps(world, tick, z, (walk, robots), t, now);
        true
    });
    z.host.robots.walks = walks;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn robot() -> Robot {
        let tread = |left, at_ms, x| Tread {
            left,
            at_ms,
            spot: [x, 0.0, 100.0],
        };
        Robot {
            treads: vec![
                tread(true, 50_000, 0.0),
                tread(false, 53_700, 900.0),
                tread(true, 57_500, 1_800.0),
            ],
            ..Robot::default()
        }
    }

    #[test]
    fn a_foot_swings_from_print_to_print() {
        let robot = robot();
        assert_eq!(sole(&robot, true, 51_000), Some([0.0, 0.0, 100.0]));
        let mid = sole(&robot, true, 57_500 - SWINGS_MS / 2).unwrap();
        assert!((mid[0] - 900.0).abs() < 1.0 && mid[2] > 400.0);
        assert_eq!(sole(&robot, true, 57_500).unwrap()[0], 1_800.0);
        assert_eq!(sole(&robot, true, 57_500 + STANDS_MS), None);
    }
}

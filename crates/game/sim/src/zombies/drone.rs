//! Origins' Maxis Drone: taken from its bench, let go with the equipment
//! button, it keeps near its owner for a minute and a half, shoots, helps
//! the fallen up and brings power-ups. Then it goes home and cools down.

use super::plan::Gives;
use super::*;

const DRONE: u8 = 110;
const STAND: u8 = 111;
/// What the HUD shows for it, after the other things one carries.
const GEAR: u8 = 7;
const FLIES_MS: i32 = 90_000;
const WARNS_MS: i32 = 80_000;
const COOLS_MS: i32 = 60_000;
const SPEED: f32 = 360.0;
const HIGH: f32 = 96.0;
const AHEAD: f32 = 128.0;
/// Farther off than this it has lost its owner, who went by a portal.
const LOST: f32 = 2_500.0;
const SIGHT: f32 = 1_200.0;
/// Too near to shoot.
const CLOSE: f32 = 96.0;
const DAMAGE: i32 = 3_000;
const BETTER: i32 = 10_000;
/// The gun fires faster than this, at one zombie after another.
const SHOT_MS: i32 = 150;
const SEES_TO: f32 = 500.0;
const REVIVES_MS: i32 = 2_000;
const LEAVES_MS: i32 = 1_500;
const KILLS: &str = "maps/zombie/fx_zombie_tesla_shock";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Home,
    Carried(ClientId),
    Flies(Flight),
    Cools(i32),
    /// The quest has it.
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Flight {
    owner: ClientId,
    body: u32,
    at: [f32; 3],
    since_ms: i32,
    warned: bool,
    /// It fires until the first and rests until the second.
    fires_ms: i32,
    rests_ms: i32,
    shot_ms: i32,
    hums_ms: i32,
    speaks_ms: i32,
    /// Where beside its owner it hovers, until when.
    hovers: [f32; 3],
    moves_ms: i32,
    /// Whom it helps up, and by when.
    helps: Option<(ClientId, i32)>,
    leaves_ms: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DroneHost {
    state: State,
    /// Where its owner went, for when they are out of sight.
    trail: Vec<[f32; 3]>,
    /// The power-up it brings them.
    brings: Option<u32>,
    pressed: Vec<ClientId>,
    stand: Option<u32>,
    /// Where the quest has it fly, one after another.
    errand: Vec<[f32; 3]>,
    /// As it comes back from that it shoots harder.
    better: bool,
}

pub(super) fn is_near(z: &Zombies, at: [f32; 3], reach: f32) -> bool {
    z.host.drone.errand.is_empty()
        && matches!(z.host.drone.state, State::Flies(f) if f.leaves_ms.is_none() && dist2(f.at, at) < reach * reach)
}

/// It leaves its owner, by these places, and does not come back.
pub(super) fn sent(z: &mut Zombies, by: Vec<[f32; 3]>) {
    z.host.drone.errand = by;
    diag::info!(Sim, "zombies: the drone goes its own way");
}

pub(super) fn is_lost(z: &Zombies) -> bool {
    z.host.drone.state == State::Lost
}

/// `id` has it back, better than it was.
pub(super) fn found(z: &mut Zombies, id: ClientId) {
    (z.host.drone.state, z.host.drone.better) = (State::Carried(id), true);
}

/// Testing: as if it had gone where it was sent.
pub(super) fn gone(world: &mut FrameWorld, z: &mut Zombies) {
    if let State::Flies(f) = z.host.drone.state {
        crate::creatures::take_away(world, f.body);
    }
    z.host.drone.errand.clear();
    z.host.drone.state = State::Lost;
    benches::shows(world, z, Gives::Drone, false);
}

/// Whether it waits on its bench, ready to go.
pub(super) fn is_home(z: &Zombies) -> bool {
    z.host.drone.state == State::Home
}

/// Who gets the power-up `body`, which the drone has reached.
pub(super) fn brings(z: &Zombies, body: u32) -> Option<ClientId> {
    match z.host.drone.state {
        State::Flies(f) if z.host.drone.brings == Some(body) => Some(f.owner),
        _ => None,
    }
}

pub(super) fn hand(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    z.host.drone.state = State::Carried(id);
    benches::shows(world, z, Gives::Drone, false);
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    play(world, tick, "zmb_buildable_pickup_complete", 2046, at);
    diag::info!(Sim, "zombies: client {} carries the drone", id.0);
}

/// The button lets it go, and calls it off again.
pub(super) fn buttons(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    for (id, cmd) in cmds {
        let down = cmd.buttons & buttons::EQUIPMENT != 0;
        let was = z.host.drone.pressed.contains(id);
        if !down {
            z.host.drone.pressed.retain(|p| p != id);
        } else if !was {
            z.host.drone.pressed.push(*id);
            let up = z
                .player(*id)
                .is_some_and(|p| !p.down && p.spirit == 0 && p.deck == 0);
            match &mut z.host.drone.state {
                State::Carried(owner) if owner == id && up => launch(world, tick, z, *id, now),
                State::Flies(f) if f.owner == *id && now - f.since_ms > 1_000 => {
                    f.leaves_ms.get_or_insert(now + LEAVES_MS);
                }
                _ => {}
            }
        }
    }
}

fn launch(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let Some(ps) = world.player(id) else {
        return;
    };
    let (feet, yaw) = (ps.origin, ps.viewangles[1]);
    // As high as the ceiling lets it.
    let over = [feet[0], feet[1], feet[2] + HIGH];
    let hit = world.trace_static_world(
        [feet[0], feet[1], feet[2] + 40.0],
        over,
        [-10.0, -10.0, 0.0],
        [10.0, 10.0, 12.0],
        WALK_SOLID,
    );
    let at = [
        feet[0],
        feet[1],
        feet[2] + 40.0 + (HIGH - 40.0) * hit.fraction,
    ];
    let body = staffs::stands(world, DRONE, at, yaw, now);
    z.host.drone.trail.clear();
    z.host.drone.brings = None;
    z.host.drone.state = State::Flies(Flight {
        owner: id,
        body,
        at,
        since_ms: now,
        warned: false,
        fires_ms: 0,
        rests_ms: now + 1_000,
        shot_ms: 0,
        hums_ms: now + 2_000,
        speaks_ms: now + 15_000,
        hovers: at,
        moves_ms: now,
        helps: None,
        leaves_ms: None,
    });
    play(world, tick, "veh_qrdrone_takeoff", 2046, at);
    play(world, tick, "vox_maxi_drone_standby_0", 2046, at);
    diag::info!(Sim, "zombies: client {} lets the drone go", id.0);
}

/// Toward `to` from `from`, no more than `most`.
fn step(from: [f32; 3], to: [f32; 3], most: f32) -> [f32; 3] {
    let d: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let far = math_iw4::vec3_length(d);
    if far <= most {
        return to;
    }
    std::array::from_fn(|i| from[i] + d[i] / far * most)
}

/// Ahead of its owner, or wherever else around them there is room, but not
/// before their eyes.
fn beside(world: &FrameWorld, feet: [f32; 3], yaw: f32) -> Option<[f32; 3]> {
    let eyes = [feet[0], feet[1], feet[2] + 50.0];
    let around = [0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0];
    let spots = [(AHEAD, HIGH), (80.0, HIGH), (80.0, 76.0)];
    spots.into_iter().find_map(|(far, up)| {
        around.into_iter().find_map(|turned: f32| {
            // What is straight ahead and near is in the way.
            if far < AHEAD && turned == 0.0 {
                return None;
            }
            let (sin, cos) = (yaw + turned).to_radians().sin_cos();
            let at = [feet[0] + cos * far, feet[1] + sin * far, feet[2] + up];
            crate::creatures::clear_line(world, eyes, at, 16.0).then_some(at)
        })
    })
}

/// The power-up nearest its owner that lies there for anyone.
fn lies_near(world: &FrameWorld, at: [f32; 3]) -> Option<(u32, [f32; 3])> {
    let all = world.creatures.list.iter().filter(|c| {
        c.view.kind == CreatureKind::PowerUp
            && usize::from(c.view.look) < PowerUp::ALL.len()
            && !c.shut_in
            && c.heads_for.is_none()
            && dist2(c.view.origin, at) < SEES_TO * SEES_TO
    });
    all.min_by(|a, b| dist2(a.view.origin, at).total_cmp(&dist2(b.view.origin, at)))
        .map(|c| (c.view.id, c.view.origin))
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.host.drone.stand.is_none()
        && let Some(at) = benches::where_done(z, Gives::Drone)
    {
        let body = staffs::stands(world, STAND, [at.0[0], at.0[1], at.0[2] - 10.0], at.1, now);
        z.host.drone.stand = Some(body);
    }
    match z.host.drone.state {
        State::Home | State::Lost => {}
        State::Carried(id) => {
            if z.player(id).is_none() {
                comes_home(world, tick, z, now);
            }
        }
        State::Flies(flight) => {
            if let Some(to) = z.host.drone.errand.first().copied() {
                let mut f = flight;
                let most = SPEED * crate::MATCH_TICK_MS as f32 / 1_000.0;
                f.at = step(f.at, to, most);
                crate::creatures::moves_to(world, f.body, f.at);
                crate::creatures::faces(world, f.body, to);
                z.host.drone.state = State::Flies(f);
                if f.at == to {
                    z.host.drone.errand.remove(0);
                }
                if z.host.drone.errand.is_empty() {
                    crate::creatures::take_away(world, f.body);
                    effect(world, tick, KILLS, f.at);
                    play(world, tick, "zmb_qrdrone_leave", 2046, f.at);
                    z.host.drone.state = State::Lost;
                }
                return;
            }
            let on = flies(world, tick, z, flight, now);
            match on {
                Some(on) => z.host.drone.state = State::Flies(on),
                None => {
                    crate::creatures::take_away(world, flight.body);
                    effect(world, tick, KILLS, flight.at);
                    play(world, tick, "zmb_qrdrone_leave", 2046, flight.at);
                    comes_home(world, tick, z, now);
                }
            }
        }
        State::Cools(until) if now >= until => {
            z.host.drone.state = State::Home;
            if let Some((at, _)) = benches::where_done(z, Gives::Drone) {
                play(world, tick, "vox_maxi_drone_cool_down_4", 2046, at);
            }
            diag::info!(Sim, "zombies: the drone can be taken again");
        }
        State::Cools(until) => {
            if (until - now) % 2_000 < crate::MATCH_TICK_MS as i32
                && let Some((at, _)) = benches::where_done(z, Gives::Drone)
            {
                effect(world, tick, "maps/zombie_tomb/fx_tomb_steam_md", at);
            }
        }
    }
    let (owner, out) = match z.host.drone.state {
        State::Carried(id) => (id, 0),
        State::Flies(f) => (f.owner, 1 << 4),
        _ => return,
    };
    if let Some(player) = z.view.players.iter_mut().find(|p| p.id == owner) {
        player.gear = GEAR | out;
    }
}

fn comes_home(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.host.drone.state = State::Cools(now + COOLS_MS);
    z.host.drone.brings = None;
    benches::shows(world, z, Gives::Drone, true);
    if let Some((at, _)) = benches::where_done(z, Gives::Drone) {
        effect(world, tick, KILLS, at);
        play(world, tick, "zmb_qrdrone_leave", 2046, at);
        play(world, tick, "vox_maxi_drone_cool_down_3", 2046, at);
    }
    diag::info!(Sim, "zombies: the drone is home and cools down");
}

/// One tick in the air; nothing once it is gone.
fn flies(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    mut f: Flight,
    now: i32,
) -> Option<Flight> {
    let most = SPEED * crate::MATCH_TICK_MS as f32 / 1_000.0;
    let owner = world
        .client_meta(f.owner)
        .filter(|m| m.lifecycle == ClientLifecycle::Alive)
        .and_then(|_| world.player(f.owner))
        .map(|ps| (ps.origin, ps.viewangles[1]));
    let old = now - f.since_ms;
    if old >= WARNS_MS && !f.warned {
        f.warned = true;
        play(world, tick, "vox_maxi_drone_cool_down_0", 2046, f.at);
    }
    if (old >= FLIES_MS || owner.is_none()) && f.leaves_ms.is_none() {
        f.leaves_ms = Some(now + LEAVES_MS);
        play(world, tick, "vox_maxi_drone_cool_down_2", 2046, f.at);
    }
    if let Some(until) = f.leaves_ms {
        if now >= until {
            return None;
        }
        let up = [f.at[0], f.at[1], f.at[2] + most];
        if crate::creatures::clear_line(world, f.at, [up[0], up[1], up[2] + 20.0], 10.0) {
            f.at = up;
            crate::creatures::moves_to(world, f.body, f.at);
        }
        return Some(f);
    }
    let (feet, yaw) = owner?;
    if now >= f.hums_ms {
        f.hums_ms = now + 5_000;
        play(world, tick, "veh_qrdrone_turbine_moving", 2046, f.at);
    }
    if now >= f.speaks_ms {
        f.speaks_ms = now + 20_000 + world.combat_rng_mut().next_index(10_000) as i32;
        play(world, tick, "vox_maxi_drone_ambient", 2046, f.at);
    }

    // What it is after: the fallen, then power-ups, then its owner's side.
    let trail = &mut z.host.drone.trail;
    let crumb = [feet[0], feet[1], feet[2] + 50.0];
    if trail.last().is_none_or(|l| dist2(*l, crumb) > 60.0 * 60.0) {
        trail.push(crumb);
    }
    let (sin, cos) = yaw.to_radians().sin_cos();
    if now >= f.moves_ms {
        f.moves_ms = now + 1_000 + world.combat_rng_mut().next_index(1_000) as i32;
        if let Some(at) = beside(world, feet, yaw) {
            f.hovers = at;
        }
    }
    let fallen = z
        .view
        .players
        .iter()
        .filter(|p| p.down && z.view.players.len() > 1)
        .filter_map(|p| Some((p.id, world.player(p.id)?.origin)))
        .find(|(_, at)| dist2(*at, f.at) < SEES_TO * SEES_TO);
    let find = lies_near(world, feet);
    let bob = (now as f32 / 400.0).sin() * 5.0;
    let mut goal = [f.hovers[0], f.hovers[1], f.hovers[2] + bob];
    z.host.drone.brings = None;
    if let Some((id, at)) = fallen {
        goal = [at[0], at[1], at[2] + 90.0];
        match f.helps {
            Some((whom, until)) if whom == id => {
                if now >= until {
                    f.helps = None;
                    play(world, tick, "zmb_drone_revive_revive_3d", 2046, at);
                    get_up(world, tick, z, id);
                    diag::info!(Sim, "zombies: the drone helps client {} up", id.0);
                }
            }
            _ if dist2(f.at, goal) < 60.0 * 60.0 => {
                f.helps = Some((id, now + REVIVES_MS));
                play(world, tick, "vox_maxi_drone_revive", 2046, f.at);
                play(world, tick, "zmb_drone_revive_fire", 2046, f.at);
                let glow = "maps/zombie_tomb/fx_tomb_veh_quadrotor_revive_health";
                effect(world, tick, glow, [at[0], at[1], at[2] + 20.0]);
            }
            _ => {}
        }
    } else {
        f.helps = None;
        if let Some((body, at)) = find {
            goal = [at[0], at[1], at[2] + 15.0];
            if dist2(f.at, goal) < 40.0 * 40.0 {
                z.host.drone.brings = Some(body);
                play(world, tick, "vox_maxi_drone_pickups", 2046, f.at);
            }
        }
    }

    // Straight there, or the way its owner went, or at once beside them.
    let clear = |to| crate::creatures::clear_line(world, f.at, to, 8.0);
    let over = [feet[0], feet[1], feet[2] + 60.0];
    let to = if clear(goal) {
        Some(goal)
    } else if clear(over) {
        Some(over)
    } else {
        z.host.drone.trail.iter().rev().copied().find(|c| clear(*c))
    };
    let lost = dist2(f.at, feet) > LOST * LOST;
    match to.filter(|_| !lost) {
        Some(to) => {
            if to == goal || to == over {
                let trail = &mut z.host.drone.trail;
                trail.drain(..trail.len().saturating_sub(1));
            }
            f.at = step(f.at, to, most);
        }
        None => {
            effect(world, tick, KILLS, f.at);
            f.at = over;
            z.host.drone.trail.clear();
        }
    }
    crate::creatures::moves_to(world, f.body, f.at);
    let harm = if z.host.drone.better { BETTER } else { DAMAGE };
    let mark = shoots(world, tick, &mut f, harm, now);
    let looks = mark.unwrap_or([feet[0] + cos * 600.0, feet[1] + sin * 600.0, feet[2]]);
    crate::creatures::faces(world, f.body, looks);
    Some(f)
}

/// In bursts, at the nearest it sees. Where that stands.
fn shoots(
    world: &mut FrameWorld,
    tick: Tick,
    f: &mut Flight,
    harm: i32,
    now: i32,
) -> Option<[f32; 3]> {
    let (mark, at) = crate::creatures::standing(world)
        .into_iter()
        .map(|(id, o)| (id, [o[0], o[1], o[2] + 45.0]))
        .filter(|(_, o)| (CLOSE * CLOSE..SIGHT * SIGHT).contains(&dist2(*o, f.at)))
        .filter(|(_, o)| crate::creatures::clear_line(world, f.at, *o, 1.0))
        .min_by(|a, b| dist2(a.1, f.at).total_cmp(&dist2(b.1, f.at)))?;
    if now < f.rests_ms && now >= f.fires_ms {
        return Some(at);
    }
    if now >= f.fires_ms {
        let rng = world.combat_rng_mut();
        f.fires_ms = now + 1_500 + rng.next_index(1_500) as i32;
        f.rests_ms = f.fires_ms + 500 + rng.next_index(1_000) as i32;
        if rng.next_index(5) == 0 {
            play(world, tick, "vox_maxi_drone_attacking", 2046, f.at);
        }
    }
    if now < f.shot_ms {
        return Some(at);
    }
    f.shot_ms = now + SHOT_MS;
    let d: [f32; 3] = std::array::from_fn(|i| at[i] - f.at[i]);
    let far = math_iw4::vec3_length(d).max(1.0);
    let way = d.map(|d| d / far);
    let muzzle = std::array::from_fn(|i| f.at[i] + way[i] * 20.0);
    let flash = "weapon/muzzleflashes/fx_muz_smg_flash_3p";
    effect_facing(world, tick, flash, muzzle, way);
    play(world, tick, "wpn_qrdrone_fire_loop", 2046, f.at);
    if crate::creatures::wear_down(world, mark, harm) <= 0 {
        crate::creatures::kill_where(world, tick, now, |c| c.id == mark);
        diag::info!(Sim, "zombies: the drone fells one");
    }
    Some(at)
}

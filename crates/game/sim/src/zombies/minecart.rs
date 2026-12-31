//! Shangri-La's minecart under way.

use super::*;
use crate::zombies_map::Minecart;

const DOOR_SINKS: f32 = 130.0;
/// Off after its gates have opened.
const LEAVES_MS: i32 = 500;
const FLOOR: f32 = 24.0;
/// Where everyone sits, from the middle of the cart.
const SEATS: [[f32; 2]; 5] = [
    [-8.0, 0.0],
    [50.0, 20.0],
    [50.0, -20.0],
    [-66.0, 20.0],
    [-66.0, -20.0],
];
/// Off the end of the track: ahead and up.
const THROWN: [f32; 2] = [500.0, 110.0];
/// How soon it is as fast as its track asks, in units a second each second.
const GATHERS: f32 = 260.0;
const RESTS_MS: i32 = 2_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Home,
    Leaving(i32),
    Down,
    /// At the bottom until then.
    Rests(i32),
    Back,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MinecartHost {
    stage: Stage,
    far: f32,
    speed: f32,
    body: Option<u32>,
    riders: Vec<(ClientId, usize)>,
    pub flung: Vec<(ClientId, i32)>,
    hums_ms: i32,
}

/// It has just come to the end of its track.
pub(super) fn landed(z: &Zombies, now: i32) -> bool {
    matches!(z.host.minecart.stage, Stage::Rests(until) if now < until)
}

/// `far` along `track`: where that is, which way it runs, and how fast.
pub(super) fn along(track: &plan::Track, far: f32) -> Option<([f32; 3], [f32; 2], f32)> {
    let mut left = far;
    for leg in track.windows(2) {
        let ((a, slow), (b, fast)) = (leg[0], leg[1]);
        let d: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let across = d[0].hypot(d[1]);
        let long = across.hypot(d[2]);
        if left <= long {
            let t = left / long.max(0.001);
            return Some((
                std::array::from_fn(|i| a[i] + d[i] * t),
                [
                    (-d[2]).atan2(across).to_degrees(),
                    d[1].atan2(d[0]).to_degrees(),
                ],
                slow + (fast - slow) * t,
            ));
        }
        left -= long;
    }
    None
}

/// The way it points there, turned over some of its own length.
pub(super) fn heading(track: &plan::Track, far: f32, last: [f32; 2]) -> [f32; 2] {
    let ends = [(far - 50.0).max(0.0), far + 50.0].map(|at| along(track, at).map(|p| p.0));
    let [Some(a), Some(b)] = ends else {
        return last;
    };
    let across = (b[0] - a[0]).hypot(b[1] - a[1]);
    [
        (a[2] - b[2]).atan2(across).to_degrees(),
        (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees(),
    ]
}

/// `[ahead, left, up]` of a cart at `at` pointing along `angles`.
pub(super) fn aboard(at: [f32; 3], angles: [f32; 2], seat: [f32; 3]) -> [f32; 3] {
    let axis = math_iw4::angles_to_axis([angles[0], angles[1], 0.0]);
    std::array::from_fn(|i| at[i] + (0..3).map(|k| axis[k][i] * seat[k]).sum::<f32>())
}

fn show(world: &mut FrameWorld, z: &Zombies, at: [f32; 3], angles: [f32; 2]) {
    let id = z.host.minecart.body;
    if let Some(body) = world
        .creatures
        .list
        .iter_mut()
        .find(|c| Some(c.view.id) == id)
    {
        body.view.origin = at;
        body.view.angles = angles;
    }
}

fn lower_door(world: &mut FrameWorld, cart: &Minecart, down: bool) {
    for piece in &cart.door {
        let mut at = piece.origin;
        at[2] -= if down { DOOR_SINKS } else { 0.0 };
        place(world, piece, at, piece.angles);
        solid(world, piece, !down);
    }
}

/// A client's copy, for its own walking: the way in stands open.
pub(super) fn adopt(state: &mut crate::world::SimState) {
    let Some(map) = state.zombies.as_ref().map(|z| Arc::clone(&z.map)) else {
        return;
    };
    for piece in map.minecart.iter().flat_map(|c| &c.door) {
        lifts::solid_at(state, piece.cmodel, sunk(piece));
    }
}

fn open_gates(world: &mut FrameWorld, cart: &Minecart, open: bool) {
    for (gate, swing) in &cart.gates {
        let turn = if open { *swing } else { 0.0 };
        place(
            world,
            gate,
            gate.origin,
            [gate.angles[0], gate.angles[1] + turn, gate.angles[2]],
        );
        solid(world, gate, !open);
    }
    if let Some(clip) = &cart.gate_clip {
        solid(world, clip, !open);
    }
}

/// The parts one stands in: there with the cart, or out of the way.
fn stand(world: &mut FrameWorld, cart: &Minecart, here: bool) {
    for piece in &cart.parts {
        place(
            world,
            piece,
            if here { piece.origin } else { sunk(piece) },
            piece.angles,
        );
        solid(world, piece, here);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(cart) = &map.minecart else { return };
    z.host.minecart = MinecartHost::default();
    lower_door(world, cart, true);
    open_gates(world, cart, false);
    stand(world, cart, true);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: cart.home.0,
            angles: [0.0, cart.home.1],
            look: CART as u8,
            ..Creature::default()
        },
        health: 1,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    z.host.minecart.body = crate::creatures::spawn(world, body);
}

/// Its lever, and what that does: `None` without power.
pub(super) fn offer(z: &Zombies) -> Option<([f32; 3], Option<i32>)> {
    let cart = z.map.minecart.as_ref()?;
    if z.host.minecart.stage != Stage::Home {
        return None;
    }
    if !z.view.power {
        return Some((cart.lever, None));
    }
    let open = z.map.reachable(z.map.starts.first()?.0, &z.view.open, true);
    cart.needs
        .iter()
        .any(|zone| open[*zone])
        .then_some((cart.lever, Some(cart.cost)))
}

pub(super) fn use_it(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(cart) = &map.minecart else { return };
    if offer(z).is_none_or(|o| o.1.is_none()) || !pay(world, tick, z, id, cart.cost) {
        return;
    }
    z.host.minecart.stage = Stage::Leaving(now + LEAVES_MS);
    lower_door(world, cart, false);
    open_gates(world, cart, true);
    play(world, tick, "evt_minecart_l", 2046, cart.home.0);
}

fn set_off(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, cart: &Minecart, now: i32) {
    let inside = |at: [f32; 3]| cart.inside.holds(at) || flat(at, cart.home.0) < 80.0;
    let riders: Vec<(ClientId, usize)> = world
        .players_on_foot()
        .into_iter()
        .filter(|(_, at)| inside(*at))
        .take(SEATS.len())
        .enumerate()
        .map(|(seat, (id, _))| (id, seat))
        .collect();
    diag::info!(
        Sim,
        "zombies: the minecart leaves with {} aboard",
        riders.len()
    );
    for (id, _) in &riders {
        world.carried.push(*id);
    }
    let crushed = crate::creatures::kill_where(world, tick, now, |c| inside(c.origin));
    z.host.to_spawn += crushed as u32;
    stand(world, cart, false);
    let host = &mut z.host.minecart;
    host.riders = riders;
    host.stage = Stage::Down;
    host.far = 0.0;
    host.speed = 0.0;
}

fn crash(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], yaw: f32, now: i32) {
    let (sin, cos) = yaw.to_radians().sin_cos();
    for (id, _) in std::mem::take(&mut z.host.minecart.riders) {
        world.carried.retain(|c| *c != id);
        if let Some(ps) = world.player_mut(id) {
            ps.velocity = [cos * THROWN[0], sin * THROWN[0], THROWN[1]];
            ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
        }
        z.host.minecart.flung.push((id, now));
    }
    play(world, tick, "evt_minecart_barrier", 2046, at);
    diag::info!(Sim, "zombies: the minecart throws everyone out at {at:?}");
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(cart) = &map.minecart else { return };
    let mut flung = std::mem::take(&mut z.host.minecart.flung);
    flung.retain(|(id, since)| {
        let falling = world
            .player(*id)
            .is_some_and(|ps| ps.ground_entity_num == playerstate_iw4::ENTITYNUM_NONE);
        now - since < 300 || falling
    });
    z.host.minecart.flung = flung;
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    match z.host.minecart.stage {
        Stage::Home => {}
        Stage::Leaving(when) => {
            if now >= when {
                set_off(world, tick, z, cart, now);
            }
        }
        Stage::Down => {
            let host = &mut z.host.minecart;
            let wanted = along(&cart.down, host.far).map_or(0.0, |p| p.2);
            host.speed = (host.speed + GATHERS * step).min(wanted.max(60.0));
            // Rolls faster downhill than its track asks at the start.
            host.far += host.speed * step;
            let far = host.far;
            if let Some((at, _, _)) = along(&cart.down, far) {
                let angles = heading(&cart.down, far, [0.0, cart.home.1]);
                show(world, z, at, angles);
                let host = &mut z.host.minecart;
                let hums = now >= host.hums_ms;
                if hums {
                    host.hums_ms = now + 1_200;
                }
                let on_foot = world.players_on_foot();
                host.riders
                    .retain(|(id, _)| on_foot.iter().any(|p| p.0 == *id));
                let speed = host.speed;
                for (id, seat) in host.riders.clone() {
                    let [ahead, left] = SEATS[seat];
                    let to = aboard(at, angles, [ahead, left, FLOOR]);
                    let toward = aboard([0.0; 3], angles, [speed, 0.0, 0.0]);
                    if let Some(ps) = world.player_mut(id) {
                        ps.origin = to;
                        ps.velocity = toward;
                        ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
                    }
                }
                if hums {
                    play(world, tick, "evt_minecart_r", 2046, at);
                }
                if far > 500.0 {
                    // The way in shuts, and the way to it opens again.
                    open_gates(world, cart, false);
                    lower_door(world, cart, true);
                }
            } else {
                let end = cart.down[cart.down.len() - 1].0;
                let from = cart.down[cart.down.len() - 2].0;
                let yaw = (end[1] - from[1]).atan2(end[0] - from[0]).to_degrees();
                crash(world, tick, z, end, yaw, now);
                z.host.minecart.stage = Stage::Rests(now + RESTS_MS);
            }
        }
        Stage::Rests(until) => {
            if now >= until {
                z.host.minecart.far = 0.0;
                z.host.minecart.stage = Stage::Back;
            }
        }
        Stage::Back => {
            let host = &mut z.host.minecart;
            host.far += along(&cart.back, host.far).map_or(0.0, |p| p.2) * step;
            let far = host.far;
            if let Some((at, _, _)) = along(&cart.back, far) {
                // Drawn up backwards.
                let [pitch, yaw] = heading(&cart.back, far, [0.0, cart.home.1]);
                let angles = if far < 60.0 {
                    [0.0, cart.home.1 + 180.0]
                } else {
                    [-pitch, yaw + 180.0]
                };
                show(world, z, at, angles);
            } else {
                show(world, z, cart.home.0, [0.0, cart.home.1]);
                stand(world, cart, true);
                z.host.minecart.stage = Stage::Home;
                play(world, tick, "evt_spiketrap_warn", 2046, cart.home.0);
            }
        }
    }
}

/// Nothing reaches them on the way.
pub(super) fn is_out_of_reach(z: &Zombies, id: ClientId) -> bool {
    z.host.minecart.riders.iter().any(|r| r.0 == id) || lands_softly(z, id)
}

pub(super) fn lands_softly(z: &Zombies, id: ClientId) -> bool {
    z.host.minecart.flung.iter().any(|f| f.0 == id)
}

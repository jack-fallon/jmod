//! Call of the Dead's ropes, its thrower and its icy water under way.

use super::*;
use crate::zombies_map::{Coast, Thrower};

/// Someone who jumped this lately takes hold.
const THROW_IN_MS: i32 = 2_000;
const SWING_MS: i32 = 200;
const UP_MS: i32 = 2_200;
const REST_MS: i32 = 1_500;
/// No slide takes longer.
const SKID_MS: i32 = 6_000;
/// How long one lasts in the water, and frozen through at most.
const COLD_MS: i32 = 30_000;
const FROZEN_MS: i32 = 10_000;
/// The dead that stand in it this long and have little left freeze.
const CHILL_MS: i32 = 3_000;

#[derive(Clone, Copy, Debug)]
struct Slide {
    id: ClientId,
    rope: usize,
    far: f32,
    hums_ms: i32,
}

#[derive(Clone, Copy, Debug, Default)]
enum Plate {
    /// Up, until there is power and a way to it.
    #[default]
    Unready,
    Down,
    /// Someone stepped on it: goes off then.
    Armed(i32),
    /// Went up then.
    Up(i32),
}

#[derive(Clone, Copy, Debug)]
struct Cold {
    id: ClientId,
    ms: i32,
    /// Frozen solid since.
    frozen_ms: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CoastHost {
    slides: Vec<Slide>,
    plate: Plate,
    lean: f32,
    /// In the air by the thrower, since when.
    pub flung: Vec<(ClientId, i32)>,
    cold: Vec<Cold>,
    /// The dead in the water since when, slowed.
    chilled: Vec<(u32, i32)>,
    /// Who slides down the ice: how it went before, and until when at most.
    skids: Vec<(u32, CreatureAnim, i32)>,
}

/// The plate swung `t` of the way up about its hinge.
fn swing(world: &mut FrameWorld, thrower: &Thrower, t: f32) {
    let (hinge, angles) = thrower.hinge;
    let still = math_iw4::angles_to_axis(angles);
    let swung = math_iw4::angles_to_axis([angles[0] + thrower.swing * t, angles[1], angles[2]]);
    let back: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| still[j][i]));
    let turn = math_iw4::matrix_multiply(back, swung);
    let plate = &thrower.plate;
    let arm: [f32; 3] = std::array::from_fn(|i| plate.origin[i] - hinge[i]);
    let origin =
        std::array::from_fn(|i| hinge[i] + (0..3).map(|k| arm[k] * turn[k][i]).sum::<f32>());
    let own = math_iw4::angles_to_axis(plate.angles);
    let angles = math_iw4::axis_to_angles(math_iw4::matrix_multiply(own, turn));
    place(world, plate, origin, angles);
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.coast = CoastHost::default();
    if let Some(thrower) = map.coast.as_ref().and_then(|c| c.thrower.as_ref()) {
        z.host.coast.lean = 1.0;
        swing(world, thrower, 1.0);
    }
}

fn open_to(z: &Zombies, needs: &[usize]) -> bool {
    let Some(start) = z.map.starts.first() else {
        return false;
    };
    let open = z.map.reachable(start.0, &z.view.open, z.view.power);
    needs.iter().all(|zone| open[*zone])
}

/// `far` along `path`: where that is and how fast one goes there.
fn along(path: &[([f32; 3], f32)], far: f32) -> Option<([f32; 3], f32)> {
    let mut left = far;
    for leg in path.windows(2) {
        let ((a, slow), (b, fast)) = (leg[0], leg[1]);
        let long = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f32>().sqrt();
        if left <= long {
            let t = left / long.max(0.001);
            return Some((
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t),
                slow + (fast - slow) * t,
            ));
        }
        left -= long;
    }
    None
}

fn airborne(world: &FrameWorld, id: ClientId) -> bool {
    world
        .player(id)
        .is_some_and(|ps| ps.ground_entity_num == playerstate_iw4::ENTITYNUM_NONE)
}

fn ropes(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, coast: &Coast, now: i32) {
    for rope in &coast.ropes {
        if let Some(gate) = rope.gate.filter(|gate| !z.view.open[*gate])
            && open_to(z, &rope.needs)
        {
            open_door(world, tick, z, gate, now);
        }
    }
    let players = world.players_on_foot();
    for (id, at) in &players {
        let free = !z.host.coast.slides.iter().any(|s| s.id == *id)
            && !z.player(*id).is_some_and(|p| p.down)
            && airborne(world, *id);
        let rope = coast.ropes.iter().position(|rope| {
            rope.gate.is_none_or(|gate| z.view.open[gate]) && rope.grab.holds(*at)
        });
        if let Some(rope) = rope.filter(|_| free) {
            z.host.coast.slides.push(Slide {
                id: *id,
                rope,
                far: 0.0,
                hums_ms: now,
            });
            world.carried.push(*id);
            diag::info!(Sim, "zombies: client {} slides down rope {rope}", id.0);
        }
    }
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    let mut slides = std::mem::take(&mut z.host.coast.slides);
    slides.retain_mut(|slide| {
        let rope = &coast.ropes[slide.rope];
        let rides = players.iter().any(|(id, _)| *id == slide.id);
        let here = along(&rope.path, slide.far).filter(|_| rides);
        let next = here.and_then(|(at, speed)| {
            slide.far += speed * step;
            along(&rope.path, slide.far).map(|(to, _)| (at, to))
        });
        if let Some((at, to)) = next {
            if let Some(ps) = world.player_mut(slide.id) {
                ps.origin = to;
                ps.velocity = std::array::from_fn(|i| (to[i] - at[i]) / step);
                ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
            }
            if now >= slide.hums_ms {
                slide.hums_ms = now + 900;
                play(world, tick, "evt_zipline_slide", 2046, to);
            }
            return true;
        }
        world.carried.retain(|c| *c != slide.id);
        if rides {
            let taken = |spot: [f32; 3]| {
                players
                    .iter()
                    .any(|(id, at)| *id != slide.id && flat(*at, spot) < 60.0)
            };
            let spot = rope
                .lands
                .iter()
                .copied()
                .find(|s| !taken(*s))
                .or(rope.lands.first().copied())
                .unwrap_or(rope.path[rope.path.len() - 1].0);
            let stands = standing_room(world, spot).unwrap_or(spot);
            world.set_origin(slide.id, stands);
            if let Some(ps) = world.player_mut(slide.id) {
                ps.velocity = [0.0; 3];
            }
            z.host.coast.flung.push((slide.id, now));
            diag::info!(Sim, "zombies: client {} lands at {stands:?}", slide.id.0);
        }
        false
    });
    z.host.coast.slides = slides;
}

fn thrower(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, plate: &Thrower, now: i32) {
    let players = world.players_on_foot();
    let at = plate.plate.origin;
    let on = |at: [f32; 3]| plate.over.holds(at) || plate.edge.holds(at);
    let clear = !players.iter().any(|(_, at)| on(*at));
    let mut wanted = 0.0;
    match z.host.coast.plate {
        Plate::Unready => {
            wanted = 1.0;
            if z.view.power && clear && open_to(z, &plate.needs) {
                z.host.coast.plate = Plate::Down;
                play(world, tick, "zmb_flinger_close", 2046, at);
                diag::info!(Sim, "zombies: the thrower is ready");
            }
        }
        Plate::Down => {
            if players.iter().any(|(_, at)| plate.over.holds(*at)) {
                z.host.coast.plate = Plate::Armed(now + THROW_IN_MS);
                play(world, tick, "zmb_flinger_activate", 2046, at);
            }
        }
        Plate::Armed(when) if now >= when => {
            z.host.coast.plate = Plate::Up(now);
            wanted = 1.0;
            play(world, tick, "zmb_flinger_fling_add", 2046, at);
            for (i, (id, feet)) in players.iter().filter(|(_, at)| on(*at)).enumerate() {
                let to = plate.lands[i % plate.lands.len().max(1)];
                if let Some(ps) = world.player_mut(*id) {
                    ps.origin[2] += 4.0;
                    ps.velocity = vacuum::throw(*feet, to, 800.0);
                    ps.ground_entity_num = playerstate_iw4::ENTITYNUM_NONE;
                }
                z.host.coast.flung.push((*id, now));
                play(world, tick, "zmb_player_flinger_airrush", 2046, *feet);
                diag::info!(Sim, "zombies: the thrower sends client {} to {to:?}", id.0);
            }
            let thrown = crate::creatures::kill_where(world, tick, now, |c| on(c.origin));
            z.host.to_spawn += thrown as u32;
        }
        Plate::Armed(_) => {}
        Plate::Up(since) => {
            wanted = 1.0;
            if now >= since + UP_MS && clear {
                wanted = 0.0;
                if now >= since + UP_MS + REST_MS {
                    z.host.coast.plate = Plate::Down;
                }
            }
        }
    }
    let lean = z.host.coast.lean;
    if lean != wanted {
        let most = crate::MATCH_TICK_MS as f32 / SWING_MS as f32;
        z.host.coast.lean = lean + (wanted - lean).clamp(-most, most);
        swing(world, plate, z.host.coast.lean);
    }
}

fn slower(gait: CreatureAnim) -> CreatureAnim {
    match gait {
        CreatureAnim::Sprint => CreatureAnim::Run,
        _ => CreatureAnim::Walk,
    }
}

fn water(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, coast: &Coast, now: i32) {
    // The dead slow down in it, and the weak ones freeze.
    let mut chilled = std::mem::take(&mut z.host.coast.chilled);
    let mut froze = Vec::new();
    // Later rounds stand it better.
    let share = (0.5 - 0.05 * f32::from(z.view.round.saturating_sub(1))).max(0.05);
    let weak = (plan::zombie_health(u32::from(z.view.round)) as f32 * share) as i32;
    for body in &mut world.creatures.list {
        if !body.alive() || body.view.kind != CreatureKind::Zombie {
            continue;
        }
        let wet = coast.is_wet(body.view.origin);
        let known = chilled.iter().position(|c| c.0 == body.view.id);
        match (wet, known) {
            (true, None) => {
                chilled.push((body.view.id, now));
                body.gait = slower(body.gait);
                set_gait(body);
            }
            (true, Some(i)) if now - chilled[i].1 >= CHILL_MS => {
                chilled[i].1 = now;
                if body.health <= weak {
                    froze.push(body.view.id);
                }
            }
            (false, Some(i)) => {
                chilled.swap_remove(i);
            }
            _ => {}
        }
    }
    chilled.retain(|c| world.creatures.list.iter().any(|b| b.view.id == c.0));
    z.host.coast.chilled = chilled;
    crate::creatures::kill_where(world, tick, now, |c| froze.contains(&c.id));
    // Players freeze through after a while, until something strikes them.
    let step = crate::MATCH_TICK_MS as i32;
    let mut cold = std::mem::take(&mut z.host.coast.cold);
    for (id, at) in world.players_on_foot() {
        let index = cold.iter().position(|c| c.id == id).unwrap_or_else(|| {
            cold.push(Cold {
                id,
                ms: 0,
                frozen_ms: None,
            });
            cold.len() - 1
        });
        let own = &mut cold[index];
        if let Some(since) = own.frozen_ms {
            let struck = world.creatures.list.iter().any(|c| {
                c.strike_ms.is_some_and(|at| now >= at - step && now <= at)
                    && flat(c.view.origin, at) < 80.0
            });
            if let Some(ps) = world.player_mut(id) {
                ps.velocity = [0.0; 3];
            }
            if struck || now - since > FROZEN_MS {
                own.frozen_ms = None;
                own.ms = 0;
                world.carried.retain(|c| *c != id);
                play(world, tick, "zmb_ice_shatter", 2046, at);
            }
            continue;
        }
        own.ms = if coast.is_wet(at) {
            own.ms + step
        } else {
            (own.ms - step).max(0)
        };
        if own.ms > COLD_MS {
            own.frozen_ms = Some(now);
            world.carried.push(id);
            say(world, tick, id, "water_frozen", 100);
            diag::info!(Sim, "zombies: client {} freezes in the water", id.0);
        }
    }
    z.host.coast.cold = cold;
}

/// The dead slide down the ice and heed nothing until they are at its foot.
fn ice(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, coast: &Coast, now: i32) {
    let mut skids = std::mem::take(&mut z.host.coast.skids);
    let mut heard = Vec::new();
    for body in &mut world.creatures.list {
        if !body.alive() || body.view.kind != CreatureKind::Zombie {
            continue;
        }
        let at = body.view.origin;
        if let Some(i) = skids.iter().position(|s| s.0 == body.view.id) {
            let there = body.heads_for.is_none_or(|to| flat(to, at) < 60.0);
            if there || now >= skids[i].2 {
                body.gait = skids.swap_remove(i).1;
                body.heads_for = None;
                set_gait(body);
            }
        } else if body.heads_for.is_none()
            && let Some((_, foot)) = coast.ice.iter().find(|(ice, _)| ice.holds(at))
        {
            skids.push((body.view.id, body.gait, now + SKID_MS));
            body.gait = CreatureAnim::Skid;
            body.heads_for = Some(*foot);
            set_gait(body);
            heard.push(body.view);
        }
    }
    for view in heard {
        crate::creatures::sound(world, tick, &view, "fly_dtp_slide_loop_npc_snow");
        diag::info!(Sim, "zombies: {} slides down the ice", view.id);
    }
    skids.retain(|s| world.creatures.list.iter().any(|b| b.view.id == s.0));
    z.host.coast.skids = skids;
}

/// On a rope nothing reaches them.
pub(super) fn is_out_of_reach(z: &Zombies, id: ClientId) -> bool {
    z.host.coast.slides.iter().any(|s| s.id == id)
}

pub(super) fn lands_softly(z: &Zombies, id: ClientId) -> bool {
    z.host.coast.flung.iter().any(|f| f.0 == id)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(coast) = &map.coast else { return };
    if z.view.phase == ZombiesPhase::Over {
        return;
    }
    let mut flung = std::mem::take(&mut z.host.coast.flung);
    flung.retain(|(id, since)| now - since < 300 || airborne(world, *id));
    z.host.coast.flung = flung;
    ropes(world, tick, z, coast, now);
    if let Some(plate) = &coast.thrower {
        thrower(world, tick, z, plate, now);
    }
    water(world, tick, z, coast, now);
    ice(world, tick, z, coast, now);
    director::advance(world, tick, z, coast, now);
}

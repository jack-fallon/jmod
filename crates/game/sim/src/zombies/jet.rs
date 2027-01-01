//! TranZit's Jet Gun: it draws in the dead before it and grinds up whoever
//! gets there, until it runs too hot and flies apart.

use super::*;

const PULLS: f32 = 2_048.0;
const PULLS_DROPS: f32 = 500.0;
const GRINDS: f32 = 128.0;
/// How far to the side it reaches, as a cosine.
const WIDE: f32 = 0.7;
/// Within these they sprint to it, and run.
const HURRY: [f32; 2] = [256.0, 1_024.0];
const AT_ONCE: usize = 3;
const BOILS_MS: i32 = 10_000;
const COOLS_MS: i32 = 12_000;
const HUMS_MS: i32 = 2_226;
const PUFFS_MS: i32 = 1_000;
const DROP_STEP: f32 = 10.0;
const CERTAIN: i32 = 1_000_000;
const STEP_MS: i32 = crate::MATCH_TICK_MS as i32;

#[derive(Clone, Copy, Debug)]
struct Engine {
    id: ClientId,
    /// From nothing to one, when it flies apart.
    heat: f32,
    runs: bool,
    hums_ms: i32,
    puffs_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct JetHost {
    engines: Vec<Engine>,
    /// The dead it has drawn in, how they went before, and until when.
    drawn: Vec<(u32, CreatureAnim, i32)>,
    caught: Vec<(u32, ClientId)>,
    /// Where one has flown apart since the last look.
    pub boiled: Vec<[f32; 3]>,
}

fn holds(world: &FrameWorld, z: &Zombies, id: ClientId) -> bool {
    let up = z.player(id).is_some_and(|p| !p.down && p.spirit == 0);
    up && world
        .player(id)
        .is_some_and(|ps| world.weapon_script_name(ps.weapon).contains("jetgun_"))
}

/// Where the eyes of `id` are, and which way they look.
fn sight(world: &FrameWorld, id: ClientId) -> Option<([f32; 3], [f32; 3])> {
    let ps = world.player(id)?;
    let [x, y, up] = ps.origin;
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    let dir = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ];
    Some(([x, y, up + ps.view_height_current], dir))
}

/// How far `at` is from the gun, if that is before it.
fn before(from: [f32; 3], dir: [f32; 3], at: [f32; 3], reach: f32) -> Option<f32> {
    let to: [f32; 3] = std::array::from_fn(|i| at[i] - from[i]);
    let far = math_iw4::vec3_length(to);
    let ahead = (0..3).map(|i| to[i] * dir[i]).sum::<f32>();
    (far < reach && ahead >= far * WIDE).then_some(far)
}

fn draws(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    (from, dir): ([f32; 3], [f32; 3]),
    now: i32,
) {
    let mut near: Vec<(u32, [f32; 3], f32, CreatureAnim)> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind == CreatureKind::Zombie)
        .filter_map(|c| {
            let [x, y, up] = c.view.origin;
            let chest = [x, y, up + 40.0];
            let far = before(from, dir, chest, PULLS)?;
            Some((c.view.id, chest, far, c.gait))
        })
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    near.truncate(AT_ONCE);
    for (body, chest, far, gait) in near {
        if !crate::creatures::clear_line(world, from, chest, 0.0) {
            continue;
        }
        if far < GRINDS {
            effect(world, tick, "weapon/jet_gun/fx_jetgun_kill", chest);
            play(world, tick, "evt_jetgun_zmb_suck", 2046, chest);
            play(world, tick, "evt_jetgun_zmb_grind", 2046, chest);
            z.host.jet.caught.push((body, id));
            continue;
        }
        let Some(goes) = [CreatureAnim::Sprint, CreatureAnim::Run]
            .into_iter()
            .zip(HURRY)
            .find(|(_, reach)| far < *reach)
            .map(|(goes, _)| goes)
        else {
            continue;
        };
        let drawn = &mut z.host.jet.drawn;
        match drawn.iter_mut().find(|d| d.0 == body) {
            Some(known) => known.2 = now + 300,
            None => drawn.push((body, gait, now + 300)),
        }
        // Nobody goes slower for it.
        if gait != CreatureAnim::Sprint {
            crate::creatures::goes_by(world, body, goes);
        }
    }
    let drops: Vec<(u32, [f32; 3])> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.view.kind == CreatureKind::PowerUp && c.view.owner == NO_OWNER)
        .filter(|c| usize::from(c.view.look) < PowerUp::ALL.len())
        .map(|c| (c.view.id, c.view.origin))
        .collect();
    for (body, at) in drops {
        if let Some(far) = before(from, dir, at, PULLS_DROPS).filter(|far| *far > DROP_STEP) {
            let to = std::array::from_fn(|i| at[i] + (from[i] - at[i]) * DROP_STEP / far);
            crate::creatures::moves_to(world, body, to);
        }
    }
}

/// Whoever it has caught is ground up, to the credit of who holds it.
pub(super) fn grinds(world: &mut FrameWorld, tick: Tick) {
    let host = world.zombies.as_mut().map(|z| &mut z.host.jet);
    let caught = host.map_or_default(|jet| std::mem::take(&mut jet.caught));
    for (body, id) in caught {
        crate::creatures::struck(world, tick, body, id, CERTAIN);
    }
}

fn lets_go(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let (over, still): (Vec<_>, Vec<_>) = std::mem::take(&mut z.host.jet.drawn)
        .into_iter()
        .partition(|d| now >= d.2);
    z.host.jet.drawn = still;
    for (body, gait, _) in over {
        if crate::creatures::whole(world, body).is_some() {
            crate::creatures::goes_by(world, body, gait);
        }
    }
}

pub(super) fn advance(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    lets_go(world, z, now);
    for (id, cmd) in cmds {
        let runs = cmd.buttons & buttons::ATTACK != 0 && holds(world, z, *id);
        let known = z.host.jet.engines.iter().position(|e| e.id == *id);
        let Some(i) = known.or_else(|| {
            runs.then(|| {
                z.host.jet.engines.push(Engine {
                    id: *id,
                    heat: 0.0,
                    runs: false,
                    hums_ms: now,
                    puffs_ms: now,
                });
                z.host.jet.engines.len() - 1
            })
        }) else {
            continue;
        };
        let Some((from, dir)) = sight(world, *id) else {
            continue;
        };
        let who = id.0 as i32;
        let mut engine = z.host.jet.engines[i];
        if runs && !engine.runs {
            play(world, tick, "wpn_jetgun_effect_plr_start", who, from);
            engine.hums_ms = now + 400;
        } else if engine.runs && !runs {
            play(world, tick, "wpn_jetgun_effect_plr_end", who, from);
        }
        engine.runs = runs;
        let change = if runs { BOILS_MS } else { -COOLS_MS };
        engine.heat = (engine.heat + STEP_MS as f32 / change as f32).max(0.0);
        let muzzle = std::array::from_fn(|k| from[k] + dir[k] * 40.0);
        if runs && now >= engine.hums_ms {
            engine.hums_ms = now + HUMS_MS;
            play(world, tick, "wpn_jetgun_effect_plr_loop", who, from);
        }
        if engine.heat > 0.75 && now >= engine.puffs_ms {
            engine.puffs_ms = now + PUFFS_MS;
            effect(world, tick, "weapon/jet_gun/fx_jetgun_overheat_os", muzzle);
        }
        let boils = engine.heat >= 1.0;
        if boils {
            engine.heat = 0.0;
            engine.runs = false;
        }
        z.host.jet.engines[i] = engine;
        if boils {
            play(world, tick, "wpn_jetgun_explo", 2046, from);
            effect(world, tick, "weapon/jet_gun/fx_jetgun_overheat_os", muzzle);
            if let Some(held) = world.player(*id).map(|ps| ps.weapon) {
                crate::item::lose_weapon(world, *id, held);
            }
            z.host.jet.boiled.push(from);
            diag::info!(Sim, "zombies: client {}'s Jet Gun flies apart", id.0);
        } else if runs {
            draws(world, tick, z, *id, (from, dir), now);
        }
    }
}

#[test]
fn it_draws_only_what_is_before_it() {
    let (from, dir) = ([0.0; 3], [1.0, 0.0, 0.0]);
    assert_eq!(before(from, dir, [100.0, 0.0, 0.0], 128.0), Some(100.0));
    assert_eq!(before(from, dir, [200.0, 0.0, 0.0], 128.0), None);
    assert_eq!(before(from, dir, [10.0, 100.0, 0.0], 128.0), None);
    assert_eq!(before(from, dir, [-50.0, 0.0, 0.0], 128.0), None);
}

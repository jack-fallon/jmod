//! What Black Ops' three stranger bombs do once they lie still: the Gersh
//! device pulls everything in, the nesting dolls hop on from one blast to the
//! next, and nobody knows about the QED.

use super::*;

const CERTAIN: i32 = 1_000_000;
const HOLE_MS: i32 = 9_000;
/// The dead this near to it are gone.
const SWALLOWS: f32 = 90.0;
/// Whoever steps this near comes out elsewhere.
const TAKES: f32 = 45.0;
const DOLLS: u8 = 3;
const DOLL_MS: i32 = 550;
const DOLL_REACH: f32 = 180.0;
const DOLL_HOP: f32 = 420.0;
const QED_REACH: f32 = 300.0;

#[derive(Clone, Copy, Debug)]
struct Hole {
    by: ClientId,
    at: [f32; 3],
    until_ms: i32,
}

#[derive(Clone, Copy, Debug)]
struct Doll {
    by: ClientId,
    at: [f32; 3],
    left: u8,
    at_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BombsHost {
    holes: Vec<Hole>,
    dolls: Vec<Doll>,
    /// Those in the air or on the ground, and since when each has been there.
    lying: Vec<(i32, [f32; 3], i32)>,
    /// Came out of a hole, until when they may not go in again.
    came_out: Vec<(ClientId, i32)>,
}

fn dead_near(world: &FrameWorld, at: [f32; 3], reach: f32) -> Vec<(u32, [f32; 3])> {
    let list = world.creatures.list.iter();
    list.filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
        .map(|c| (c.view.id, c.view.origin))
        .filter(|(_, o)| flat(*o, at) < reach && (o[2] - at[2]).abs() < 120.0)
        .collect()
}

/// Somewhere else one could have walked to by now.
fn elsewhere(world: &mut FrameWorld, z: &Zombies, from: [f32; 3]) -> Option<plan::Spot> {
    let start = z.map.starts.first()?.0;
    let open = z.map.reachable(start, &z.view.open, z.view.power);
    let fits = |spot: &plan::Spot| {
        flat(spot.0, from) > 500.0 && z.map.zone_at(spot.0).is_some_and(|zone| open[zone])
    };
    let mut spots: Vec<plan::Spot> = z.map.exits.iter().copied().filter(fits).collect();
    if spots.is_empty() {
        spots = z.map.starts.clone();
    }
    let index = world.combat_rng_mut().next_index(spots.len().max(1));
    spots.get(index).copied()
}

fn holes(world: &mut FrameWorld, tick: Tick, host: &mut BombsHost, now: i32) {
    host.came_out.retain(|c| now < c.1);
    let mut holes = std::mem::take(&mut host.holes);
    holes.retain(|hole| {
        if now >= hole.until_ms {
            effect(world, tick, "maps/zombie/fx_zmb_blackhole_implode", hole.at);
            play(world, tick, "wpn_gersh_device_implode", 2046, hole.at);
            return false;
        }
        world.creatures.lure = Some(hole.at);
        for (id, at) in dead_near(world, hole.at, SWALLOWS) {
            let mid = [at[0], at[1], at[2] + 40.0];
            effect(
                world,
                tick,
                "maps/zombie/fx_zmb_blackhole_zombie_death",
                mid,
            );
            play(world, tick, "wpn_gersh_device_kill", 2046, at);
            crate::creatures::struck(world, tick, id, hole.by, CERTAIN);
            crate::creatures::take_away(world, id);
        }
        for (id, at) in world.players_on_foot() {
            let near = flat(at, hole.at) < TAKES && (at[2] - hole.at[2]).abs() < 60.0;
            if !near || host.came_out.iter().any(|c| c.0 == id) {
                continue;
            }
            let Some(z) = world.zombies.take() else {
                continue;
            };
            let spot = elsewhere(world, &z, at);
            world.zombies = Some(z);
            if let Some(spot) = spot {
                effect(world, tick, "maps/zombie/fx_transporter_start", at);
                set_down(world, &[id], &[spot]);
                play(world, tick, "zmb_gersh_teleporter_out", 2046, spot.0);
                host.came_out.push((id, now + 2_000));
                diag::info!(
                    Sim,
                    "zombies: client {} goes through the hole to {:?}",
                    id.0,
                    spot.0
                );
            }
        }
        true
    });
    host.holes = holes;
}

fn dolls(world: &mut FrameWorld, tick: Tick, host: &mut BombsHost, now: i32) {
    let mut dolls = std::mem::take(&mut host.dolls);
    dolls.retain_mut(|doll| {
        if now < doll.at_ms {
            return true;
        }
        let hit = dead_near(world, doll.at, DOLL_REACH);
        secrets::note(world, "nesting_doll", (doll.at, None));
        effect(world, tick, "explosions/fx_default_explosion", doll.at);
        play(world, tick, "wpn_grenade_explode", 2046, doll.at);
        for (id, _) in &hit {
            crate::creatures::struck(world, tick, *id, doll.by, 95_000);
        }
        diag::info!(
            Sim,
            "zombies: a doll goes off at {:.0?}, {} hit",
            doll.at,
            hit.len()
        );
        if doll.left == 0 {
            return false;
        }
        doll.left -= 1;
        doll.at_ms = now + DOLL_MS;
        // The next jumps at whoever is left near by, or just on.
        let next = dead_near(world, doll.at, DOLL_HOP);
        doll.at = if next.is_empty() {
            let turn = world.combat_rng_mut().next_index(360) as f32;
            let (sin, cos) = turn.to_radians().sin_cos();
            let to = [
                doll.at[0] + cos * 120.0,
                doll.at[1] + sin * 120.0,
                doll.at[2],
            ];
            standing_room(world, to).unwrap_or(doll.at)
        } else {
            next[world.combat_rng_mut().next_index(next.len())].1
        };
        play(world, tick, "wpn_nesting_pop_npc", 2046, doll.at);
        true
    });
    host.dolls = dolls;
}

fn qed(world: &mut FrameWorld, tick: Tick, by: ClientId, at: [f32; 3]) {
    play(world, tick, "wpn_quantum_exp", 2046, at);
    let downed: Vec<ClientId> = world
        .zombies
        .iter()
        .flat_map(|z| z.view.players.iter().filter(|p| p.down).map(|p| p.id))
        .collect();
    let mut chance = |percent: usize| world.combat_rng_mut().next_index(100) < percent;
    let what = if !downed.is_empty() && chance(60) {
        "revives everyone"
    } else if chance(15) {
        "sends its thrower elsewhere"
    } else if chance(20) {
        "leaves a power-up"
    } else if chance(5) {
        "angers the dead"
    } else {
        "flings the dead away"
    };
    diag::info!(Sim, "zombies: the QED {what}");
    match what {
        "revives everyone" => {
            let Some(mut z) = world.zombies.take() else {
                return;
            };
            for id in downed {
                get_up(world, tick, &mut z, id);
            }
            world.zombies = Some(z);
        }
        "sends its thrower elsewhere" => {
            let Some(from) = world.player(by).map(|ps| ps.origin) else {
                return;
            };
            let Some(z) = world.zombies.take() else {
                return;
            };
            let spot = elsewhere(world, &z, from);
            world.zombies = Some(z);
            if let Some(spot) = spot {
                effect(world, tick, "maps/zombie/fx_transporter_start", from);
                set_down(world, &[by], &[spot]);
                play(world, tick, "zmb_gersh_teleporter_out", 2046, spot.0);
            }
        }
        "leaves a power-up" => {
            use PowerUp::*;
            let all = [MaxAmmo, InstaKill, DoublePoints, Nuke, Carpenter, FireSale];
            let kind = all[world.combat_rng_mut().next_index(all.len())];
            drop_power_up(world, tick, kind, at);
        }
        "angers the dead" => {
            for body in &mut world.creatures.list {
                if body.alive() && body.view.kind == CreatureKind::Zombie {
                    body.gait = CreatureAnim::Sprint;
                    set_gait(body);
                }
            }
        }
        _ => {
            effect(
                world,
                tick,
                "maps/zombie_moon/fx_moon_qbomb_explo_distort",
                at,
            );
            for (id, _) in dead_near(world, at, QED_REACH) {
                crate::creatures::struck(world, tick, id, by, CERTAIN);
            }
        }
    }
}

/// One of them has gone off at `at`.
pub(super) fn went_off(world: &mut FrameWorld, tick: Tick, by: ClientId, name: &str, at: [f32; 3]) {
    let now = crate::level_time_ms(tick);
    if name.contains("black_hole_bomb") {
        let up = [at[0], at[1], at[2] + 40.0];
        // The light around it lasts as long as this does.
        let hole = CreatureBody {
            view: Creature {
                kind: CreatureKind::PowerUp,
                owner: NO_OWNER,
                origin: up,
                look: HOLE as u8,
                ..Creature::default()
            },
            health: 1,
            started_ms: now,
            expires_at_ms: now + HOLE_MS,
            ..CreatureBody::default()
        };
        crate::creatures::spawn(world, hole);
        play(world, tick, "wpn_gersh_device_exp", 2046, at);
        play(world, tick, "wpn_gersh_device_loop_close", 2046, at);
        if let Some(z) = world.zombies.as_mut() {
            z.host.bombs.holes.push(Hole {
                by,
                at,
                until_ms: now + HOLE_MS,
            });
        }
    } else if name.contains("nesting_doll") {
        if let Some(z) = world.zombies.as_mut() {
            z.host.bombs.dolls.push(Doll {
                by,
                at,
                left: DOLLS,
                at_ms: now,
            });
        }
    } else if name.contains("emp_grenade") {
        if let Some(z) = world.zombies.as_mut() {
            spire::burst(z, at);
        }
    } else if name.contains("quantum_bomb") {
        qed(world, tick, by, at);
    }
}

/// Runs with the match's state in the world, since the dead may fall.
pub(super) fn advance(world: &mut FrameWorld, tick: Tick, now: i32) {
    if !world.creatures.black_ops {
        return;
    }
    let Some(mut host) = world
        .zombies
        .as_mut()
        .map(|z| std::mem::take(&mut z.host.bombs))
    else {
        return;
    };
    // Each goes off once it has lain still a moment.
    let mut lying = Vec::new();
    for number in world.projectile_numbers() {
        let Some((entnum, at)) = world.projectile_by_number(number).and_then(|p| {
            let name = world.weapon_script_name(p.weapon);
            let kinds = ["black_hole_bomb", "nesting_doll", "quantum_bomb"];
            kinds
                .iter()
                .any(|k| name.contains(k))
                .then(|| (p.entnum, p.origin_at(now)))
        }) else {
            continue;
        };
        let since = host
            .lying
            .iter()
            .find(|l| {
                l.0 == entnum
                    && math_iw4::vec3_length(std::array::from_fn(|i| l.1[i] - at[i])) < 1.0
            })
            .map_or(now, |l| l.2);
        lying.push((entnum, at, since));
        if now - since >= 200
            && let Some(p) = world.projectile_mut_by_number(number)
        {
            p.detonate_at_ms = Some(p.detonate_at_ms.map_or(now, |at| at.min(now)));
        }
    }
    host.lying = lying;
    holes(world, tick, &mut host, now);
    dolls(world, tick, &mut host, now);
    if let Some(z) = world.zombies.as_mut() {
        z.host.bombs = host;
    }
}

//! What the wonder weapons do to the dead: their weapon files say next to
//! nothing of it.

use super::*;

const CERTAIN: i32 = 1_000_000;

/// The dead in a tube along `dir`: how far each is, nearest first.
fn in_tube(
    world: &FrameWorld,
    from: [f32; 3],
    dir: [f32; 3],
    wide: f32,
    range: f32,
) -> Vec<(u32, f32)> {
    let mut found: Vec<(u32, f32)> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
        .filter_map(|c| {
            let o = c.view.origin;
            let to = [o[0] - from[0], o[1] - from[1], o[2] + 40.0 - from[2]];
            let far = math_iw4::vec3_length(to);
            let ahead = (0..3).map(|i| to[i] * dir[i]).sum::<f32>();
            let aside = (far * far - ahead * ahead).max(0.0).sqrt();
            (ahead > 0.0
                && far < range
                && aside < wide
                && crate::creatures::clear_line(world, from, [o[0], o[1], o[2] + 40.0], 0.0))
            .then_some((c.view.id, far))
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

fn strike(world: &mut FrameWorld, tick: Tick, id: u32, by: ClientId, damage: i32) {
    crate::creatures::struck(world, tick, id, by, damage);
}

/// `name` goes off in `by`'s hands.
pub(crate) fn fired(
    world: &mut FrameWorld,
    tick: Tick,
    by: ClientId,
    name: &str,
    from: [f32; 3],
    dir: [f32; 3],
) {
    if !on(world) {
        return;
    }
    if name.starts_with("lightning_hands_zm")
        && let Some(weapon) = first_of(world, &[name])
    {
        afterlife::fires(world, by, weapon, from, dir);
    }
    let upgraded = name.contains("_upgraded");
    secrets::note(world, name, (from, Some(dir)));
    let now = crate::level_time_ms(tick);
    diag::info!(Sim, "zombies: {name} fired from {from:.0?} along {dir:.2?}");
    if name.starts_with("staff_") {
        staffs::fired(world, tick, (by, name), from, dir, now);
    } else if name.starts_with("thundergun") {
        for (id, far) in in_tube(world, from, dir, 180.0, 1_200.0) {
            // Close by it sends them flying, farther off it only shoves.
            let damage = if far < 480.0 {
                CERTAIN
            } else if far < 900.0 {
                75
            } else {
                15
            };
            strike(world, tick, id, by, damage);
        }
    } else if name.starts_with("freezegun") {
        let (wide, near, reach, most, least) = if upgraded {
            (180.0, 120.0, 900.0, 1_500.0, 750.0)
        } else {
            (120.0, 60.0, 600.0, 1_000.0, 500.0)
        };
        for (id, far) in in_tube(world, from, dir, wide, reach) {
            let share = ((far - near) / (reach - near)).clamp(0.0, 1.0);
            strike(world, tick, id, by, (most + (least - most) * share) as i32);
        }
    } else if name.starts_with("microwavegun_") {
        for (id, _) in in_tube(world, from, dir, 180.0, 480.0) {
            strike(world, tick, id, by, CERTAIN);
        }
    } else if name.starts_with("shrink_ray") {
        let (wide, reach) = if upgraded {
            (84.0, 1_200.0)
        } else {
            (60.0, 480.0)
        };
        let hit = in_tube(world, from, dir, wide, reach);
        let Some(mut z) = world.zombies.take() else {
            return;
        };
        for (id, _) in hit {
            turned::shrink(world, tick, &mut z, id, by, upgraded, now);
        }
        world.zombies = Some(z);
    }
}

/// The nearest of the dead to `at`, none of `but`.
fn nearest(world: &FrameWorld, at: [f32; 3], reach: f32, but: &[u32]) -> Option<(u32, [f32; 3])> {
    world
        .creatures
        .list
        .iter()
        .filter(|c| {
            c.alive()
                && c.view.owner == NO_OWNER
                && c.view.kind.walks()
                && !but.contains(&c.view.id)
        })
        .map(|c| {
            (
                c.view.id,
                [c.view.origin[0], c.view.origin[1], c.view.origin[2] + 40.0],
            )
        })
        .map(|(id, mid)| {
            (
                id,
                mid,
                math_iw4::vec3_length([mid[0] - at[0], mid[1] - at[1], mid[2] - at[2]]),
            )
        })
        .filter(|(_, _, far)| *far < reach)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(id, mid, _)| (id, mid))
}

/// What `name` threw comes down at `at`.
pub(crate) fn landed(world: &mut FrameWorld, tick: Tick, by: ClientId, name: &str, at: [f32; 3]) {
    if !on(world) {
        return;
    }
    let now = crate::level_time_ms(tick);
    diag::info!(Sim, "zombies: {name} comes down at {at:.0?}");
    bombs::went_off(world, tick, by, name, at);
    secrets::note(world, name, (at, None));
    if name.starts_with("staff_") {
        staffs::landed(world, tick, (by, name), at, now);
    } else if name.starts_with("tesla_gun") {
        const MOST: usize = 10;
        let mut hit: Vec<u32> = Vec::new();
        let (mut from, mut reach) = (at, 100.0);
        while let Some((id, mid)) = nearest(world, from, reach, &hit).filter(|_| hit.len() < MOST) {
            hit.push(id);
            effect(world, tick, "maps/zombie/fx_zombie_tesla_shock", mid);
            play(world, tick, "wpn_imp_tesla", 2046, mid);
            strike(world, tick, id, by, CERTAIN);
            from = mid;
            reach = 300.0 - 20.0 * hit.len() as f32;
        }
    } else if name.starts_with("humangun") {
        let Some((id, _)) = nearest(world, at, 60.0, &[]) else {
            return;
        };
        let Some(mut z) = world.zombies.take() else {
            return;
        };
        turned::turn(world, tick, &mut z, id, by, name.contains("_upgraded"), now);
        world.zombies = Some(z);
    }
}

//! The Acid Gat's darts. Each of a shot's three finds one of the dead ahead,
//! who writhes until it bursts; the others stick in a wall and draw them.

use super::*;

const GUN: &str = "blundersplat";
const DARTS: usize = 3;
const REACH: f32 = 1_500.0;
/// Half the cone it looks in: 30 degrees.
const CONE: f32 = 0.866;
/// Right in front of one, wider.
const CLOSE: f32 = 130.0;
const CONE_CLOSE: f32 = 0.6;
/// How long none looks for the same one again.
const MARKED_MS: i32 = 1_000;
const BURST_REACH: f32 = 110.0;
const CERTAIN: i32 = 1_000_000;

#[derive(Clone, Copy, Debug)]
struct Dart {
    by: ClientId,
    /// In whom, or nobody.
    of: Option<u32>,
    at: [f32; 3],
    bursts_ms: i32,
    blinks_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DartHost {
    shots: Vec<(ClientId, bool, [f32; 3], [f32; 3])>,
    darts: Vec<Dart>,
    marked: Vec<(u32, i32)>,
}

/// Its shots do no harm of their own, so they are not traced as others are.
pub(crate) fn fires(
    world: &mut FrameWorld,
    id: ClientId,
    weapon: u32,
    from: [f32; 3],
    angles: [f32; 3],
) {
    let dir = math_iw4::angle_vectors(angles).0;
    let name = world.weapon_script_name(weapon);
    if !name.starts_with(GUN) {
        return;
    }
    let better = name.contains("_upgraded");
    if let Some(z) = world.zombies.as_mut()
        && !z.host.darts.shots.iter().any(|s| s.0 == id)
    {
        z.host.darts.shots.push((id, better, from, dir));
    }
}

/// Where a dart that finds nobody ends.
pub(super) fn bait(z: &Zombies) -> Option<[f32; 3]> {
    let mut darts = z.host.darts.darts.iter();
    darts.find(|d| d.of.is_none()).map(|d| d.at)
}

fn shoot(
    world: &mut FrameWorld,
    z: &mut Zombies,
    (by, better, from, dir): (ClientId, bool, [f32; 3], [f32; 3]),
    now: i32,
) {
    let (least, most) = if better {
        (3_000, 4_000)
    } else {
        (1_000, 2_500)
    };
    let mut ahead: Vec<(u32, [f32; 3], f32)> = crate::creatures::standing(world)
        .into_iter()
        .filter_map(|(id, at)| {
            let to: [f32; 3] = [at[0] - from[0], at[1] - from[1], at[2] + 40.0 - from[2]];
            let far = math_iw4::vec3_length(to);
            let along = (0..3).map(|i| to[i] * dir[i]).sum::<f32>();
            (far < REACH && along > far * if far < CLOSE { CONE_CLOSE } else { CONE })
                .then_some((id, at, far))
        })
        .collect();
    ahead.sort_by(|a, b| a.2.total_cmp(&b.2));
    for _ in 0..DARTS {
        let bursts_ms =
            now + least + world.combat_rng_mut().next_index((most - least) as usize) as i32;
        let found = ahead.iter().copied().find(|(id, at, _)| {
            !z.host.darts.marked.iter().any(|m| m.0 == *id)
                && crate::creatures::clear_line(world, from, [at[0], at[1], at[2] + 40.0], 0.0)
        });
        let dart = |of, at| Dart {
            by,
            of,
            at,
            bursts_ms,
            blinks_ms: now,
        };
        if let Some((id, at, _)) = found {
            z.host.darts.marked.push((id, now + MARKED_MS));
            z.host.darts.darts.push(dart(Some(id), at));
            afterlife::stun(world, id, 1, now);
            continue;
        }
        let mut aim = dir;
        for a in &mut aim {
            *a += (world.combat_rng_mut().next_index(101) as f32 - 50.0) * 0.0012;
        }
        let far = [2_000.0, 1_000.0, 500.0, 250.0, 120.0, 60.0]
            .into_iter()
            .map(|far| std::array::from_fn(|i| from[i] + aim[i] * far))
            .find(|to| crate::creatures::clear_line(world, from, *to, 0.0));
        z.host.darts.darts.push(dart(None, far.unwrap_or(from)));
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.host.darts.marked.retain(|m| m.1 > now);
    for shot in std::mem::take(&mut z.host.darts.shots) {
        shoot(world, z, shot, now);
        let of: Vec<Option<u32>> = z
            .host
            .darts
            .darts
            .iter()
            .rev()
            .take(DARTS)
            .map(|d| d.of)
            .collect();
        diag::info!(Sim, "zombies: the Acid Gat's darts are in {of:?}");
    }
    let mut left = Vec::new();
    let mut burst = Vec::new();
    for mut dart in std::mem::take(&mut z.host.darts.darts) {
        let mut due = now >= dart.bursts_ms;
        if let Some(id) = dart.of {
            let mut dead = crate::creatures::standing(world).into_iter();
            match dead.find(|d| d.0 == id) {
                Some((_, at)) => dart.at = [at[0], at[1], at[2] + 44.0],
                // It goes off with whoever has it.
                None => due = true,
            }
        }
        if due {
            burst.push(dart);
            continue;
        }
        if now >= dart.blinks_ms {
            dart.blinks_ms = now + 300;
            effect(
                world,
                tick,
                "weapon/crossbow/fx_trail_crossbow_blink_grn_os",
                dart.at,
            );
        }
        left.push(dart);
    }
    z.host.darts.darts = left;
    for dart in burst {
        effect(
            world,
            tick,
            "weapon/blundersplat/fx_blundersplat_exp",
            dart.at,
        );
        play(world, tick, "wpn_blundersplat_explode", 2046, dart.at);
        for (id, o) in crate::creatures::standing(world) {
            let at = dart.at;
            let far = math_iw4::vec3_length([o[0] - at[0], o[1] - at[1], o[2] + 40.0 - at[2]]);
            if Some(id) == dart.of {
                z.host.turned.hits.push((id, dart.by, CERTAIN));
                reckoning::melts(world, tick, z, o);
            } else if far < BURST_REACH {
                let damage = 1_000.0 * (1.0 - far / BURST_REACH);
                z.host.turned.hits.push((id, dart.by, damage as i32));
            }
        }
    }
}

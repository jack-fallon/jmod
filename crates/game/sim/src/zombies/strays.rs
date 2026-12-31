//! Black Ops 2's maps are open over canyons and streets far below. Whoever
//! falls out of one, where the first game's maps have walls, comes back to
//! where they last stood.

use super::*;

/// Drops shorter than this are part of the maps.
const DEEP: f32 = 250.0;
const OUTSIDE_MS: i32 = 5_000;
/// Wedged between unseen walls.
const HANGING_MS: i32 = 2_000;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stray {
    stood: Option<[f32; 3]>,
    outside_since_ms: Option<i32>,
    hung: [f32; 3],
    hanging_since_ms: Option<i32>,
}

pub(super) fn advance(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    if !z.map.rules.black_ops_2() {
        return;
    }
    let map = Arc::clone(&z.map);
    for host in &mut z.host.players {
        let Some(ps) = world.player(host.id) else {
            continue;
        };
        let (at, grounded) = (
            ps.origin,
            ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE,
        );
        let inside = map.zone_at(at).is_some();
        let carried = |p: &ZombiePlayer| p.id == host.id && p.deck != 0;
        if z.view.players.iter().any(carried) {
            host.stray = Stray::default();
            continue;
        }
        // In the air on purpose.
        if world.carried.contains(&host.id) {
            host.stray = Stray::default();
            continue;
        }
        let stray = &mut host.stray;
        if grounded && inside {
            *stray = Stray {
                stood: Some(at),
                ..Stray::default()
            };
            continue;
        }
        let Some(home) = stray.stood.filter(|home| home[2] - at[2] > DEEP) else {
            stray.outside_since_ms = None;
            stray.hanging_since_ms = None;
            continue;
        };
        if inside {
            stray.outside_since_ms = None;
        }
        let still = (0..3).all(|i| (at[i] - stray.hung[i]).abs() < 1.0);
        if grounded || !still {
            stray.hanging_since_ms = None;
        }
        stray.hung = at;
        let outside = !inside && now - *stray.outside_since_ms.get_or_insert(now) >= OUTSIDE_MS;
        let hanging = !grounded && now - *stray.hanging_since_ms.get_or_insert(now) >= HANGING_MS;
        if outside || hanging {
            diag::info!(
                Sim,
                "zombies: player {:?} fell out at {at:?}, back to {home:?}",
                host.id
            );
            world.teleport(host.id, home);
            host.stray = Stray::default();
        }
    }
}

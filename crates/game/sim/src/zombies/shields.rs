//! The shields players build on Black Ops 2's maps: held, one stops what
//! comes from the front; worn on the back, what comes from behind. A bash
//! kills, and both wear it down until it breaks.

use super::*;

const HOLDS: i32 = 1_500;
/// What a zombie felled with it takes off it.
const BASH: i32 = 100;
pub(crate) const BASH_DAMAGE: i32 = 2_500;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shield {
    id: ClientId,
    name: &'static str,
    left: i32,
}

/// `id` has a new one.
pub(super) fn fresh(z: &mut Zombies, id: ClientId, name: &'static str) {
    if !name.contains("shield") {
        return;
    }
    z.host.shields.retain(|s| s.id != id);
    z.host.shields.push(Shield {
        id,
        name,
        left: HOLDS,
    });
}

fn wear(world: &mut FrameWorld, tick: Tick, id: ClientId, by: i32) {
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    let Some(shield) = z.host.shields.iter_mut().find(|s| s.id == id) else {
        return;
    };
    shield.left -= by;
    let (left, name) = (shield.left, shield.name);
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    if left > 0 {
        play(world, tick, "fly_riotshield_zm_impact_zombies", 2046, at);
        return;
    }
    if let Some(z) = world.zombies.as_mut() {
        z.host.shields.retain(|s| s.id != id);
    }
    diag::info!(Sim, "zombies: client {} has their shield broken", id.0);
    play(world, tick, "wpn_riotshield_zm_destroy", 2046, at);
    if let Some(weapon) = first_of(world, &[name]) {
        crate::item::lose_weapon(world, id, weapon);
    }
}

fn holds(world: &FrameWorld, id: ClientId) -> Option<bool> {
    let shield = world
        .zombies
        .as_ref()?
        .host
        .shields
        .iter()
        .find(|s| s.id == id)?;
    let weapon = first_of(world, &[shield.name])?;
    let ps = world.player(id)?;
    ps.weapons
        .contains(&(weapon as i32))
        .then_some(ps.weapon == weapon)
}

/// Whether a blow from `from` for `amount` lands on `id`'s shield.
pub(crate) fn stops(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    from: [f32; 3],
    amount: i32,
) -> bool {
    let Some(held) = holds(world, id) else {
        return false;
    };
    let Some(ps) = world.player(id) else {
        return false;
    };
    let yaw = ps.viewangles[1].to_radians();
    let to = [from[0] - ps.origin[0], from[1] - ps.origin[1]];
    let ahead = (to[0] * yaw.cos() + to[1] * yaw.sin()) / to[0].hypot(to[1]).max(1.0);
    let stopped = if held { ahead > 0.3 } else { ahead < -0.3 };
    if stopped {
        wear(world, tick, id, amount);
    }
    stopped
}

/// `id` swings what they hold: whether that is a shield.
pub(crate) fn bashes(world: &FrameWorld, id: ClientId) -> bool {
    holds(world, id) == Some(true)
}

pub(crate) fn bashed(world: &mut FrameWorld, tick: Tick, id: ClientId) {
    wear(world, tick, id, BASH);
}

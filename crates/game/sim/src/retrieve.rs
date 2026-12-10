//! BO2 retrievable throws: a tomahawk or ballistic knife blade that has come
//! to rest is taken back by walking over it, as BO2's retrieve triggers do.
//! Anyone carrying that weapon who is short of it picks it up: one round
//! back into the offhand clip (tomahawk) or the reserve (ballistic knife).

use crate::ClientLifecycle;
use crate::equipment::ProjectileState;
use crate::frame::FrameWorld;
use crate::world::{ClientId, Tick};
use entity_iw4::TR_STATIONARY;
use weapon_iw4::{
    bg_ammo_table_key, bg_clip_table_key, bg_get_ammo_not_in_clip, bg_get_clip_for_hand,
    bg_set_ammo_not_in_clip, bg_set_clip_for_hand,
};

/// How far from a player's origin, across the floor, the item is reached.
const RETRIEVE_RADIUS: f32 = 40.0;
/// The item may sit this far below the player's feet or above them (a
/// blade in a wall at chest height).
const RETRIEVE_BELOW: f32 = 24.0;
const RETRIEVE_ABOVE: f32 = 72.0;
/// Below this speed a sliding tomahawk counts as lying still.
const RESTING_SPEED: f32 = 5.0;

pub(crate) fn phase_retrieve(world: &mut FrameWorld, tick: Tick) {
    // Prediction replays throws; only the host hands items back.
    if !world.publishes_snapshot() {
        return;
    }
    let mut lying = Vec::new();
    world.visit_projectiles(|p| lying.push(*p));
    lying.sort_unstable_by_key(|p| p.entnum);
    for projectile in lying {
        if !is_retrievable_at_rest(world, &projectile) {
            continue;
        }
        let Some(picker) = picker_for(world, &projectile) else {
            continue;
        };
        if world
            .remove_projectile_by_number(projectile.entnum)
            .is_none()
        {
            continue;
        }
        give_one_back(world, picker, projectile.weapon);
        diag::info!(
            Sim,
            "retrieve: client {} took back {} at {:?}",
            picker.0,
            world.weapon_script_name(projectile.weapon),
            projectile.origin
        );
        let origin = world.player(picker).map_or(projectile.origin, |ps| ps.origin);
        world.push_entity_event(
            tick,
            crate::EventAudience::All,
            entity_iw4::EntityEventKind::ITEM_PICKUP,
            crate::EntityEventPayload {
                number: picker.0 as i32,
                event_parm: projectile.weapon as i32,
                weapon: projectile.weapon,
                origin,
                ..Default::default()
            },
        );
    }
}

fn is_retrievable_at_rest(world: &FrameWorld, projectile: &ProjectileState) -> bool {
    if !world
        .equipment_facts_for(projectile.weapon)
        .is_some_and(|facts| facts.retrievable)
    {
        return false;
    }
    // A blade in a living player stays there until that life ends.
    if let Some(attached) = projectile.stuck_player
        && world.client_meta(attached.client).is_some_and(|meta| {
            meta.lifecycle == ClientLifecycle::Alive && meta.life_sequence == attached.life
        })
    {
        return false;
    }
    let v = projectile.velocity;
    projectile.pos.tr_type == TR_STATIONARY
        || (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() < RESTING_SPEED
}

fn within_reach(player: [f32; 3], item: [f32; 3]) -> bool {
    let dx = item[0] - player[0];
    let dy = item[1] - player[1];
    let dz = item[2] - player[2];
    dx * dx + dy * dy <= RETRIEVE_RADIUS * RETRIEVE_RADIUS
        && (-RETRIEVE_BELOW..=RETRIEVE_ABOVE).contains(&dz)
}

/// The lowest-numbered living player in reach who carries the weapon and
/// has room for one more.
fn picker_for(world: &FrameWorld, projectile: &ProjectileState) -> Option<ClientId> {
    world.client_ids_sorted().into_iter().find(|&id| {
        let Some(ps) = world.player(id) else {
            return false;
        };
        world
            .client_meta(id)
            .is_some_and(|meta| meta.lifecycle == ClientLifecycle::Alive)
            && ps.health > 0
            && ps.weapons.contains(&(projectile.weapon as i32))
            && within_reach(ps.origin, projectile.origin)
            && room_for_one(world, ps, projectile.weapon)
    })
}

/// (clip, reserve, clip limit, reserve limit) for `weapon` on `ps`.
fn ammo_and_limits(
    world: &FrameWorld,
    ps: &playerstate_iw4::PlayerState,
    weapon: u32,
) -> Option<(i32, i32, i32, i32, bool)> {
    let combat = world.combat_facts_for(weapon)?;
    let equipment = world.equipment_facts_for(weapon)?;
    let clip_key = bg_clip_table_key(combat.clip_index, weapon);
    let ammo_key = bg_ammo_table_key(combat.ammo_index, weapon);
    let clip = bg_get_clip_for_hand(&ps.ammoclip, clip_key, 0);
    let stock = bg_get_ammo_not_in_clip(&ps.ammo, ammo_key);
    let offhand = equipment.is_offhand();
    let clip_limit = if offhand {
        equipment.spawn_clip_count()
    } else {
        combat.clip_size
    };
    Some((clip, stock, clip_limit, combat.max_ammo, offhand))
}

fn room_for_one(world: &FrameWorld, ps: &playerstate_iw4::PlayerState, weapon: u32) -> bool {
    ammo_and_limits(world, ps, weapon).is_some_and(|(clip, stock, clip_limit, stock_limit, offhand)| {
        if offhand {
            clip < clip_limit
        } else {
            stock < stock_limit
        }
    })
}

fn give_one_back(world: &mut FrameWorld, picker: ClientId, weapon: u32) {
    let Some(mut ps) = world.player(picker).copied() else {
        return;
    };
    let Some((clip, stock, _, _, offhand)) = ammo_and_limits(world, &ps, weapon) else {
        return;
    };
    let Some(combat) = world.combat_facts_for(weapon) else {
        return;
    };
    let (clip, stock) = if offhand { (clip + 1, stock) } else { (clip, stock + 1) };
    let clip_key = bg_clip_table_key(combat.clip_index, weapon);
    let ammo_key = bg_ammo_table_key(combat.ammo_index, weapon);
    if clip_key != 0 {
        let _ = bg_set_clip_for_hand(&mut ps.ammoclip, clip_key, 0, clip);
    }
    if ammo_key != 0 {
        let _ = bg_set_ammo_not_in_clip(&mut ps.ammo, ammo_key, stock);
    }
    let held = ps.weapon;
    if let Some(slot) = world.player_mut(picker) {
        *slot = ps;
    }
    let meta = world.client_meta_mut(picker);
    meta.set_ammo(weapon, clip, stock);
    meta.mirror_held_ammo(held);
}

#[cfg(test)]
mod tests {
    use super::within_reach;

    #[test]
    fn reach_is_a_short_cylinder_round_the_feet() {
        let feet = [0.0, 0.0, 0.0];
        assert!(within_reach(feet, [30.0, 20.0, -10.0]));
        assert!(within_reach(feet, [0.0, 0.0, 60.0]));
        assert!(!within_reach(feet, [45.0, 0.0, 0.0]));
        assert!(!within_reach(feet, [0.0, 0.0, -40.0]));
    }
}

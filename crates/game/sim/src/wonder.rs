//! BO1's zombies wonder weapons, whose effects BO1 runs from script
//! (`_zombiemode_tesla.gsc`, `_zombiemode_weap_thundergun.gsc`), so their
//! weapon files give them next to no damage: the Wunderwaffe DG-2's bolt
//! arcs from the player it hits to the players near them, and the Thunder
//! Gun's blast hits everyone in a short cone in front of the shooter, the
//! Winter's Howl freezes a shorter cone, and the Wave Gun cooks the one
//! player it points at. A Pack-a-Punched one hits exactly as hard as the
//! plain one.
use crate::damage::{DamageAttempt, apply_damage_attempt, player_radius_vis_scale, radius_player_candidates};
use crate::frame::FrameWorld;
use crate::identities::{DamageSource, LifeSequence, PelletId};
use crate::match_state::ClientLifecycle;
use crate::world::{ClientId, Tick};

/// Damage of a hit: more than any player's health.
const WONDER_DAMAGE: i32 = 300;
/// A bolt hits whoever it lands within this far of.
const TESLA_HIT_RADIUS: f32 = 96.0;
/// Each arc jumps to the nearest player this close to the last one.
const TESLA_ARC_RADIUS: f32 = 300.0;
const TESLA_ARCS: usize = 4;

/// A cone weapon: reach, cosine of the cone's half-angle, damage, whether
/// it throws its victims back, and whether it hits only the nearest one.
struct Cone {
    range: f32,
    cos: f32,
    damage: i32,
    knockback: bool,
    single: bool,
}

fn cone_of(name: &str) -> Option<Cone> {
    if name.starts_with("thundergun") {
        return Some(Cone { range: 1050.0, cos: 0.82, damage: WONDER_DAMAGE, knockback: true, single: false });
    }
    // Winter's Howl: two blasts freeze a player.
    if name.starts_with("freezegun") {
        return Some(Cone { range: 600.0, cos: 0.9, damage: 55, knockback: false, single: false });
    }
    // Wave Gun (the rifle; its pistols, the Zap Guns, fire bolts).
    if name.starts_with("microwavegun_") {
        return Some(Cone { range: 1500.0, cos: 0.985, damage: WONDER_DAMAGE, knockback: false, single: true });
    }
    None
}

fn is_tesla(name: &str) -> bool {
    name.starts_with("tesla_gun")
}

fn living(world: &FrameWorld, id: ClientId) -> Option<([f32; 3], LifeSequence)> {
    let meta = world.client_meta(id)?;
    if meta.lifecycle != ClientLifecycle::Alive {
        return None;
    }
    let ps = world.player(id)?;
    Some(([ps.origin[0], ps.origin[1], ps.origin[2] + 40.0], meta.life_sequence))
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn hit(
    world: &mut FrameWorld,
    tick: Tick,
    source: DamageSource,
    attacker: ClientId,
    attacker_life: LifeSequence,
    weapon: u32,
    target: ClientId,
    target_life: LifeSequence,
    from: [f32; 3],
    killcam_ms: i32,
    amount: i32,
) {
    let attempt = DamageAttempt {
        source,
        pellet: PelletId(0),
        attacker,
        attacker_life,
        target,
        target_life,
        weapon,
        amount,
        killcam_entity_start_time: killcam_ms,
        inflictor_origin: Some(from),
        hitloc: 0,
    };
    let _ = apply_damage_attempt(world, tick, &attempt);
}

/// A Wunderwaffe bolt that came down at `origin`: the player it hit, then
/// up to four more, each the nearest to the last.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_detonate(
    world: &mut FrameWorld,
    tick: Tick,
    source: DamageSource,
    owner: ClientId,
    owner_life: LifeSequence,
    weapon: u32,
    origin: [f32; 3],
    killcam_ms: i32,
) {
    let name = world.weapon_script_name(weapon).to_owned();
    crate::zombies::wonders::landed(world, tick, owner, &name, origin);
    if !is_tesla(&name) {
        return;
    }
    let arcs = TESLA_ARCS;
    let mut hit_ids: Vec<ClientId> = Vec::new();
    let mut at = origin;
    let mut reach = TESLA_HIT_RADIUS;
    for _ in 0..=arcs {
        let next = radius_player_candidates(world, at, reach)
            .into_iter()
            .filter(|&id| id != owner && !hit_ids.contains(&id))
            .filter_map(|id| living(world, id).map(|(pos, life)| (id, pos, life)))
            .filter(|&(id, pos, _)| dist(at, pos) <= reach + 40.0 && player_radius_vis_scale(world, at, id) > 0.0)
            .min_by(|a, b| dist(at, a.1).total_cmp(&dist(at, b.1)));
        let Some((id, pos, life)) = next else {
            break;
        };
        hit(world, tick, source, owner, owner_life, weapon, id, life, at, killcam_ms, WONDER_DAMAGE);
        hit_ids.push(id);
        at = pos;
        reach = TESLA_ARC_RADIUS;
    }
}

/// A cone weapon's shot from `origin` along `dir`: everyone in the cone in
/// reach and in sight is hit (the Wave Gun: only the nearest).
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_fire(
    world: &mut FrameWorld,
    tick: Tick,
    source: DamageSource,
    owner: ClientId,
    owner_life: LifeSequence,
    weapon: u32,
    origin: [f32; 3],
    dir: [f32; 3],
    killcam_ms: i32,
) {
    let name = world.weapon_script_name(weapon).to_owned();
    crate::zombies::wonders::fired(world, tick, owner, &name, origin, dir);
    let Some(cone) = cone_of(&name) else {
        return;
    };
    let range = cone.range;
    let mut victims: Vec<(ClientId, LifeSequence, f32)> = radius_player_candidates(world, origin, range)
        .into_iter()
        .filter(|&id| id != owner)
        .filter_map(|id| living(world, id).map(|(pos, life)| (id, pos, life)))
        .filter(|&(id, pos, _)| {
            let to = [pos[0] - origin[0], pos[1] - origin[1], pos[2] - origin[2]];
            let d = dist(origin, pos);
            d <= range
                && (d < 48.0 || (to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2]) / d >= cone.cos)
                && player_radius_vis_scale(world, origin, id) > 0.0
        })
        .map(|(id, pos, life)| (id, life, dist(origin, pos)))
        .collect();
    if cone.single {
        victims.sort_by(|a, b| a.2.total_cmp(&b.2));
        victims.truncate(1);
    }
    for (id, life, _) in victims {
        hit(world, tick, source, owner, owner_life, weapon, id, life, origin, killcam_ms, cone.damage);
        if !cone.knockback {
            continue;
        }
        // The blast throws them back.
        if let Some(ps) = world.player_mut(id) {
            ps.velocity[0] += dir[0] * 900.0;
            ps.velocity[1] += dir[1] * 900.0;
            ps.velocity[2] += 300.0;
        }
    }
}

//! Draws the attack dogs, RC-XDs, Hunter Killers and zombies of the snapshot
//! as placed models, each playing the clip of what it is doing.

use bevy::prelude::*;
use render_scene::WorldScriptModelInstance;
use sim::{Creature, CreatureAnim, CreatureKind};

use super::script_model::{KILLSTREAK_TARGETNAME, scene_clip};

/// How quickly a drawn creature catches up with its snapshot.
const EASE_SECS: f32 = 0.06;
/// The same for the RC-XD: its driver's camera would run it over.
const CAR_EASE_SECS: f32 = 0.015;
/// Farther than this from its snapshot, it is placed, not eased.
const SNAP_DISTANCE: f32 = 200.0;
/// Poses a second: enough to look smooth, and creatures in step share one.
const POSE_RATE: f32 = 60.0;

#[derive(Component)]
pub(crate) struct CreatureModel {
    source: u32,
    seq: u8,
    clip: &'static str,
    /// Seconds into the clip.
    at: f32,
}

struct Look {
    body: &'static str,
    head: Option<&'static str>,
    scale: f32,
}

/// The models a kind can wear, best first.
fn looks(kind: CreatureKind) -> &'static [Look] {
    const fn plain(body: &'static str) -> Look {
        Look { body, head: None, scale: 1.0 }
    }
    const DOG: &[Look] = &[plain("german_shepherd")];
    const HOUND: &[Look] = &[plain("zombie_wolf"), plain("german_shepherd")];
    const CAR: &[Look] = &[
        plain("t5_veh_rcbomb_axis"),
        plain("t5_veh_rcbomb_allies"),
        plain("veh_t6_drone_rcxd"),
    ];
    // A Little Bird no longer than an arm stands in for BO2's drone.
    const DRONE: &[Look] = &[
        plain("veh_t6_drone_hunterkiller"),
        Look { body: "vehicle_little_bird_armed", head: None, scale: 0.12 },
    ];
    const ZOMBIE: &[Look] = &[
        Look { body: "c_zom_garbageman_body", head: Some("c_zom_garbageman_head"), scale: 1.0 },
        Look { body: "c_zom_ger_body1", head: Some("c_zom_ger_head"), scale: 1.0 },
        Look { body: "c_zom_secunityguard_body", head: Some("c_zom_secunityguard_head"), scale: 1.0 },
        Look { body: "c_zom_worker_body", head: Some("c_zom_worker_head"), scale: 1.0 },
    ];
    // In `sim::PowerUp`'s order.
    const POWER_UP: &[Look] = &[
        plain("zombie_ammocan"),
        plain("zombie_skull"),
        plain("zombie_x2_icon"),
        plain("zombie_bomb"),
        plain("zombie_carpenter"),
    ];
    match kind {
        CreatureKind::Dog => DOG,
        CreatureKind::HellHound => HOUND,
        CreatureKind::RcXd => CAR,
        CreatureKind::HunterKiller => DRONE,
        CreatureKind::Zombie => ZOMBIE,
        CreatureKind::PowerUp => POWER_UP,
    }
}

fn clips(kind: CreatureKind, anim: CreatureAnim) -> &'static [&'static str] {
    match kind {
        CreatureKind::Dog | CreatureKind::HellHound => match anim {
            CreatureAnim::Attack => &["german_shepherd_run_attack"],
            CreatureAnim::Death => &["german_shepherd_death_front"],
            CreatureAnim::Idle | CreatureAnim::Rise => &["german_shepherd_attackidle_bark"],
            _ => &["german_shepherd_run"],
        },
        CreatureKind::Zombie => match anim {
            // The idle clips only add to another; these stand on their own.
            CreatureAnim::Idle => &["ai_zombie_taunts_4", "ai_zombie_taunts_7", "ai_zombie_taunts_9"],
            CreatureAnim::Walk => &[
                "ai_zombie_walk_v1",
                "ai_zombie_walk_v2",
                "ai_zombie_walk_v3",
                "ai_zombie_walk_v4",
                "ai_zombie_walk_v6",
                "ai_zombie_walk_v7",
            ],
            CreatureAnim::Run => &["ai_zombie_run_v1", "ai_zombie_run_v2", "ai_zombie_run_v3"],
            CreatureAnim::Sprint => &["ai_zombie_sprint_v1", "ai_zombie_sprint_v2"],
            CreatureAnim::Attack => &["ai_zombie_attack_v1", "ai_zombie_attack_v2", "ai_zombie_attack_v4"],
            CreatureAnim::Death => &["ai_zombie_death_v1", "ai_zombie_death_v2"],
            CreatureAnim::Rise => &["ai_zombie_traverse_ground_v1_walk", "ai_zombie_traverse_ground_v2_walk"],
            CreatureAnim::Tear => &["ai_zombie_boardtear_m_1", "ai_zombie_boardtear_l_2", "ai_zombie_boardtear_r_3"],
            CreatureAnim::Climb => &["ai_zombie_traverse_v1", "ai_zombie_traverse_v2"],
        },
        CreatureKind::RcXd | CreatureKind::HunterKiller | CreatureKind::PowerUp => &[],
    }
}

fn loops(anim: CreatureAnim) -> bool {
    !matches!(
        anim,
        CreatureAnim::Attack | CreatureAnim::Death | CreatureAnim::Rise | CreatureAnim::Tear | CreatureAnim::Climb
    )
}

fn loaded(assets: &assets::MapXModelSceneCatalog, name: &str) -> bool {
    matches!(
        assets.get_name(name),
        Some(
            assets::MapXModelSceneAsset::Iw4(_)
                | assets::MapXModelSceneAsset::Iw5(_)
                | assets::MapXModelSceneAsset::T5(_)
        )
    )
}

/// The body for `creature` among those this match has.
fn look_of(assets: &assets::MapXModelSceneCatalog, creature: &Creature) -> Option<(&'static Look, bool)> {
    if creature.kind == CreatureKind::PowerUp {
        let look = looks(creature.kind).get(usize::from(creature.look))?;
        return loaded(assets, look.body).then_some((look, false));
    }
    let have: Vec<_> = looks(creature.kind).iter().filter(|look| loaded(assets, look.body)).collect();
    // Zombies mix; the rest take the best.
    let pick = if creature.kind == CreatureKind::Zombie {
        usize::from(creature.look) % have.len().max(1)
    } else {
        0
    };
    let look = have.get(pick).copied()?;
    Some((look, look.head.is_some_and(|head| loaded(assets, head))))
}

fn state_of(
    look: &Look,
    with_head: bool,
    clip: Option<(&'static str, f32)>,
    revision: u32,
) -> assets::dobj::DObjSemanticState {
    use assets::dobj::{DObjModelDescriptor, DObjSemanticState};
    let mut state = match clip {
        Some((clip, time)) => {
            DObjSemanticState::one_leaf(look.body.to_owned(), clip.to_owned(), revision, 1, time)
        }
        None => DObjSemanticState::bind_pose(look.body.to_owned(), revision, 1),
    };
    if let Some(head) = look.head.filter(|_| with_head) {
        state.composition.models.push(DObjModelDescriptor {
            model: head.to_owned(),
            parent_model: Some(0),
            attach_tag: Some("j_spine4".to_owned()),
            ignore_collision: true,
        });
    }
    state
}

#[allow(clippy::type_complexity)]
pub(crate) fn sync_creatures(
    mut commands: Commands,
    presented: Option<Res<net::PresentedSnapshot>>,
    assets: Option<Res<assets::MapXModelSceneCatalog>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    time: Res<Time>,
    mut existing: Query<(Entity, &mut CreatureModel, &mut WorldScriptModelInstance, &mut Transform)>,
) {
    let snapshot = presented.as_ref().and_then(|p| p.snapshot());
    let (Some(snapshot), Some(assets)) = (snapshot, assets) else {
        for (entity, ..) in &existing {
            commands.entity(entity).despawn();
        }
        return;
    };
    let creatures = &snapshot.meta.creatures;
    let source_of = |c: &Creature| sim::killstreak_model_source(sim::CREATURE_MODEL_KIND, c.id);
    for (entity, model, ..) in &existing {
        if !creatures.iter().any(|c| source_of(c) == model.source) {
            commands.entity(entity).despawn();
        }
    }
    for creature in creatures {
        let source = source_of(creature);
        let entnum = snapshot
            .meta
            .script_movers
            .iter()
            .find(|m| m.id.to_wire() == source)
            .and_then(|m| u16::try_from(m.state.number).ok());
        let Some(entnum) = entnum else {
            continue;
        };
        let Some((look, with_head)) = look_of(&assets, creature) else {
            static MISSING: std::sync::Once = std::sync::Once::new();
            MISSING.call_once(|| {
                diag::warn!(World, "creatures: no model loaded for {:?}; not drawn", creature.kind);
            });
            continue;
        };
        let options = clips(creature.kind, creature.anim);
        let clip = options.get(usize::from(creature.look) % options.len().max(1)).copied().unwrap_or("");
        let info = (!clip.is_empty())
            .then(|| scene_clip(&xanims.as_ref()?.0, clip))
            .flatten();
        let pose = |at: f32| {
            let duration = info.as_ref()?.duration().max(0.01);
            let at = (at * POSE_RATE).round() / POSE_RATE;
            let share = at / duration;
            Some((clip, if loops(creature.anim) { share.fract() } else { share.min(0.999) }))
        };
        let pos = Vec3::from_array(creature.origin);
        // A power-up turns on the spot.
        let spin = if creature.kind == CreatureKind::PowerUp { time.elapsed_secs_wrapped() * 2.0 } else { 0.0 };
        let rotation = Quat::from_rotation_z(creature.angles[1].to_radians() + spin)
            * Quat::from_rotation_y(creature.angles[0].to_radians());
        let scale = Vec3::splat(look.scale);
        let held = existing.iter_mut().find(|(_, model, ..)| model.source == source);
        if let Some((_, mut model, mut owner, mut transform)) = held {
            if model.clip != clip || model.seq != creature.anim_seq {
                model.clip = clip;
                model.seq = creature.anim_seq;
                model.at = 0.0;
            } else {
                model.at += time.delta_secs();
            }
            owner.dobj_state = state_of(look, with_head, pose(model.at), source);
            owner.gentity_number = Some(entnum);
            owner.lighting_origin = [creature.origin[0], creature.origin[1], creature.origin[2] + 24.0];
            if transform.translation.distance(pos) < SNAP_DISTANCE {
                let ease = if creature.kind == CreatureKind::RcXd { CAR_EASE_SECS } else { EASE_SECS };
                let k = 1.0 - (-time.delta_secs() / ease).exp();
                transform.translation = transform.translation.lerp(pos, k);
                transform.rotation = transform.rotation.slerp(rotation, k);
            } else {
                transform.translation = pos;
                transform.rotation = rotation;
            }
            continue;
        }
        // Everyone starts somewhere else in their walk.
        let at = if loops(creature.anim) { (creature.id % 16) as f32 * 0.11 } else { 0.0 };
        let transform = Transform::from_translation(pos).with_rotation(rotation).with_scale(scale);
        commands.spawn((
            CreatureModel { source, seq: creature.anim_seq, clip, at },
            transform,
            Visibility::Inherited,
            WorldScriptModelInstance {
                id: assets::ScriptModelId::from_source_ordinal(source),
                authority_owner: None,
                current_model: assets::MapXModelAssetKey(look.body.to_owned()),
                transform,
                lighting_origin: creature.origin,
                dobj_state: state_of(look, with_head, pose(at), source),
                metadata: assets::ScriptModelMetadata {
                    targetname: KILLSTREAK_TARGETNAME.to_owned(),
                    ..Default::default()
                },
                gentity_number: Some(entnum),
            },
        ));
    }
}

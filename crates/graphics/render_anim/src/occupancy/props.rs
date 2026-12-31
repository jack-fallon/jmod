//! What moves by itself on Black Ops 2's Zombies maps: signs, fans, the
//! planes overhead, and the boards of a window as they go up and come off.

use std::collections::HashMap;

use assets::dobj::DObjSemanticState;
use assets::{MapProp, map_prop};
use bevy::prelude::*;
use render_scene::WorldScriptModelInstance;

use super::creatures::CreatureModel;
use super::script_model::scene_clip;

/// Farther than this only what is made to be seen from afar still moves.
const NEAR: f32 = 3_500.0;
const FAR_SEEN: [&str; 3] = ["dogfights", "rock_crusher", "dragon"];
/// Rocks come loose this often.
const ROCKS_SECS: f32 = 45.0;
/// A hand is on the board this long before it gives.
const GRIP_SECS: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Playing {
    /// Which scene, counted from 1, or whether a board is up.
    which: usize,
    since: f32,
}

pub(crate) fn map_props(
    presented: Option<Res<net::PresentedSnapshot>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    time: Res<Time>,
    mut playing: Local<HashMap<Entity, Playing>>,
    mut fixtures: Query<(Entity, &mut WorldScriptModelInstance), Without<CreatureModel>>,
) {
    let view = presented
        .as_ref()
        .and_then(|p| p.snapshot())
        .and_then(|s| s.meta.zombies.as_ref())
        .filter(|z| z.black_ops_2);
    let (Some(xanims), Some(view)) = (xanims, view) else {
        playing.clear();
        return;
    };
    let now = time.elapsed_secs();
    let eye = cameras.iter().next().map(GlobalTransform::translation);
    let given = |cue: &str| match cue {
        "" => true,
        "power_on" => view.power,
        cue => sim::PROP_CUES
            .iter()
            .position(|name| *name == cue)
            .is_some_and(|bit| view.cues & (1 << bit) != 0),
    };
    for (entity, mut fixture) in &mut fixtures {
        let Some(prop) = map_prop(&fixture.metadata.script_fxid) else {
            continue;
        };
        let (name, share) = match prop {
            MapProp::Board {
                window,
                board,
                up,
                off,
            } => {
                let stands = view
                    .boards
                    .get(window)
                    .is_some_and(|b| b & (1 << board) != 0);
                // Up from the start; what happens after is seen to happen.
                let state = playing.entry(entity).or_insert(Playing {
                    which: 1,
                    since: f32::NEG_INFINITY,
                });
                if state.which != usize::from(stands) {
                    *state = Playing {
                        which: usize::from(stands),
                        since: now,
                    };
                }
                let name = if stands { up } else { off };
                let Some(clip) = scene_clip(&xanims.0, name) else {
                    continue;
                };
                let grip = if stands { 0.0 } else { GRIP_SECS };
                let share = (now - state.since - grip) / clip.duration().max(0.01);
                (name, share)
            }
            MapProp::Scenes(scenes) => {
                let rocks = scenes[0].cue.starts_with("rocks_fall");
                let Some(which) = scenes.iter().rposition(|s| rocks || given(s.cue)) else {
                    playing.remove(&entity);
                    continue;
                };
                let scene = &scenes[which];
                let near = eye.is_none_or(|eye| {
                    fixture.transform.translation.distance(eye) < NEAR
                        || FAR_SEEN.iter().any(|name| scene.clip.contains(name))
                });
                let state = playing.entry(entity).or_default();
                if state.which != which + 1 {
                    *state = Playing {
                        which: which + 1,
                        since: now + scene.wait,
                    };
                }
                let Some(clip) = scene_clip(&xanims.0, scene.clip).filter(|_| near) else {
                    continue;
                };
                let mut gone = (now - state.since).max(0.0);
                if rocks {
                    gone %= ROCKS_SECS;
                }
                let share = gone / clip.duration().max(0.01);
                (scene.clip, if clip.looping { share.fract() } else { share })
            }
        };
        fixture.dobj_state = DObjSemanticState::one_leaf(
            fixture.current_model.0.clone(),
            name.to_owned(),
            2,
            1,
            share.clamp(0.0, 0.999),
        );
    }
}

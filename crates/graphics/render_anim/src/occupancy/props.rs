//! What moves by itself on Black Ops 2's Zombies maps: signs, fans, the
//! planes overhead, and the boards of a window as they go up and come off.

use std::collections::HashMap;

use assets::dobj::DObjSemanticState;
use assets::{MapProp, map_prop};
use bevy::prelude::*;
use render_scene::WorldScriptModelInstance;

use super::creatures::CreatureModel;
use super::script_model::{collect_presented_models, scene_clip};

/// Farther than this only what is made to be seen from afar still moves.
const NEAR: f32 = 3_500.0;
const FAR_SEEN: [&str; 3] = ["dogfights", "rock_crusher", "dragon"];
/// Rocks come loose this often.
const ROCKS_SECS: f32 = 45.0;
/// What a dog does while it waits, each for so long.
const WAITS: [&str; 6] = [
    "idle",
    "idle_twitch_scan",
    "idle",
    "idle_twitch_yawn",
    "idle",
    "idle_twitch_shake",
];
const WAIT_SECS: f32 = 4.0;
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
            MapProp::Wolf(which) => {
                use sim::wolf_stage as stage;
                let at = view.wolves.get(which).copied().unwrap_or(stage::HIDDEN);
                let state = playing.entry(entity).or_default();
                if state.which != usize::from(at) {
                    *state = Playing {
                        which: usize::from(at),
                        since: now,
                    };
                }
                let gone = now - state.since;
                let side = |from: u8| ["f", "r", "l"][usize::from(at - from) % 3];
                let clip = match at {
                    stage::ARRIVES => "intro".to_owned(),
                    stage::PULLS..stage::CHEWS => {
                        format!("wallconsume_pre_eat_{}", side(stage::PULLS))
                    }
                    stage::CHEWS..stage::LEAVES => {
                        format!("wallconsume_align_{}", side(stage::CHEWS))
                    }
                    stage::LEAVES => "outtro".to_owned(),
                    _ => WAITS[(gone / WAIT_SECS) as usize % WAITS.len()].to_owned(),
                };
                let name = format!("o_zombie_dreamcatcher_{clip}");
                let Some(clip) = scene_clip(&xanims.0, &name) else {
                    continue;
                };
                let long = clip.duration().max(0.01);
                let gone = if at == stage::WAITS {
                    gone % WAIT_SECS
                } else {
                    gone
                };
                let share = (gone / long).min(0.999);
                let model = fixture.current_model.0.clone();
                fixture.dobj_state = DObjSemanticState::layered(model, &[(&name, share, 1.0)], 2);
                continue;
            }
            MapProp::Eaten(which) => {
                use sim::wolf_stage as stage;
                let at = view.wolves.get(which).copied().unwrap_or(stage::HIDDEN);
                let state = playing.entry(entity).or_default();
                if state.which != usize::from(at) {
                    *state = Playing {
                        which: usize::from(at),
                        since: now,
                    };
                }
                let gone = now - state.since;
                let pulled = (stage::PULLS..stage::CHEWS).contains(&at);
                match () {
                    () if !pulled => ("ai_zombie_dreamcatch_impact", gone / 0.9),
                    () if gone < 1.5 => ("ai_zombie_dreamcatch_rise", gone / 2.0),
                    () => ("ai_zombie_dreamcatch_shrink", (gone - 1.5) / 1.5),
                }
            }
            MapProp::Generator(which) => {
                let own = view.generators.get(which).copied().unwrap_or_default();
                // Which way it runs, and since when.
                let runs = match own {
                    _ if own.busy && own.falling => 3,
                    _ if own.busy => 2,
                    _ if own.ours => 4,
                    _ => 1,
                };
                let state = playing.entry(entity).or_insert(Playing {
                    which: 1,
                    since: f32::NEG_INFINITY,
                });
                if state.which != runs {
                    *state = Playing {
                        which: runs,
                        since: now,
                    };
                }
                let pump = ["end", "up_idle", "down_idle", "up_idle"][runs - 1];
                let pump = format!("fxanim_zom_tomb_generator_{pump}_anim");
                let Some(clip) = scene_clip(&xanims.0, &pump) else {
                    continue;
                };
                let gone = (now - state.since) / clip.duration().max(0.01);
                let share = if runs == 1 {
                    gone.min(0.999)
                } else {
                    gone.fract()
                };
                let level = f32::from(own.full) / 100.0;
                fixture.dobj_state = DObjSemanticState::layered(
                    fixture.current_model.0.clone(),
                    &[
                        (&pump, share, 1.0),
                        ("fxanim_zom_tomb_generator_fluid_up_anim", 0.0, level),
                        (
                            "fxanim_zom_tomb_generator_fluid_down_anim",
                            0.0,
                            1.0 - level,
                        ),
                    ],
                    2,
                );
                continue;
            }
            MapProp::Pack => {
                let held = view.generators.iter().filter(|g| g.ours).count();
                let state = playing.entry(entity).or_insert(Playing {
                    which: held,
                    since: f32::NEG_INFINITY,
                });
                if state.which != held {
                    // The piece on its way: the one that came, or that left.
                    *state = Playing {
                        which: held,
                        since: now,
                    };
                }
                let names: Vec<String> = (1..=6)
                    .map(|n| format!("fxanim_zom_tomb_packapunch_pc{n}_anim"))
                    .collect();
                let clips: Vec<(&str, f32, f32)> = names
                    .iter()
                    .enumerate()
                    .filter_map(|(n, name)| {
                        let long = scene_clip(&xanims.0, name)?.duration().max(0.01);
                        let share = match () {
                            () if n + 1 == held => (now - state.since) / long,
                            () if n < held => 1.0,
                            () => 0.0,
                        };
                        Some((name.as_str(), share.clamp(0.0, 0.999), 1.0))
                    })
                    .collect();
                if !clips.is_empty() {
                    fixture.dobj_state =
                        DObjSemanticState::layered(fixture.current_model.0.clone(), &clips, 2);
                }
                continue;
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

/// Hangs whoever a dog is eating from its jaws, moving as they shake.
pub(crate) fn in_their_jaws(
    presented: Option<Res<net::PresentedSnapshot>>,
    assets: Option<Res<assets::MapXModelSceneCatalog>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    mut fixtures: Query<(&mut WorldScriptModelInstance, &mut Transform), Without<CreatureModel>>,
) {
    use sim::wolf_stage as stage;
    let wolves = presented
        .as_ref()
        .and_then(|p| p.snapshot())
        .and_then(|s| s.meta.zombies.as_ref())
        .map(|z| z.wolves.as_slice())
        .unwrap_or_default();
    let chews = |which: usize| {
        wolves
            .get(which)
            .is_some_and(|at| (stage::CHEWS..stage::LEAVES).contains(at))
    };
    let (Some(assets), Some(xanims), true) =
        (assets, xanims, (0..wolves.len()).any(|which| chews(which)))
    else {
        return;
    };
    let mouth = |dog: &WorldScriptModelInstance| {
        let leaf = &dog.dobj_state.tree.as_ref()?.nodes.get(1)?;
        let (name, time) = (leaf.clip.as_deref()?, leaf.state.time);
        let clip = scene_clip(&xanims.0, name)?;
        let (models, _) = collect_presented_models(&assets, &dog.dobj_state)?;
        let dobj = assets::DObj::build(&models).ok()?;
        let plays = assets::AnimInstance {
            clip: &clip,
            tracks: &dobj.tracks_for(&clip),
            time,
            weight: 1.0,
            parts: None,
        };
        let bones = dobj.pose(&[plays], &dobj.all_parts(), dog.transform.to_matrix());
        let at = Transform::from_matrix(bones[dobj.find("tag_mouth_fx")?]);
        Some((at, name.replacen("o_", "ai_", 1), time))
    };
    let mut mouths = HashMap::new();
    for (fixture, _) in &fixtures {
        if let Some(MapProp::Wolf(which)) = map_prop(&fixture.metadata.script_fxid)
            && chews(which)
        {
            mouths.extend(mouth(fixture).map(|m| (which, m)));
        }
    }
    for (mut fixture, mut place) in &mut fixtures {
        if let Some(MapProp::Eaten(which)) = map_prop(&fixture.metadata.script_fxid)
            && let Some((at, clip, time)) = mouths.remove(&which)
        {
            let model = fixture.current_model.0.clone();
            fixture.dobj_state = DObjSemanticState::layered(model, &[(&clip, time, 1.0)], 2);
            fixture.transform = at;
            *place = at;
        }
    }
}

/// Mob of the Dead has pieces only the living see, and others only a ghost
/// does: the rest are out of sight.
pub(crate) fn other_side(
    presented: Option<Res<net::PresentedSnapshot>>,
    local: Option<Res<net::LocalPresentClient>>,
    mut fixtures: Query<(&WorldScriptModelInstance, &mut Transform), Without<CreatureModel>>,
) {
    let zombies = presented
        .as_ref()
        .and_then(|p| p.snapshot())
        .and_then(|s| s.meta.zombies.as_ref())
        .filter(|z| !z.wolves.is_empty());
    let (Some(view), Some(local)) = (zombies, local) else {
        return;
    };
    let ghost = view.players.iter().any(|p| p.id == local.0 && p.spirit > 0);
    for (fixture, mut place) in &mut fixtures {
        if !sim::zombies_map::is_shown(fixture.id.source_ordinal(), ghost) {
            place.translation.z = -50_000.0;
        }
    }
}

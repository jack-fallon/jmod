//! The sandbox physics gun's beam, as Garry's Mod draws it: a glowing blue
//! line from the holder's hand to the prop they hold, swaying in the middle,
//! for every player holding one. Drawn over the scene (projected to the
//! screen) so it reads on any background.

use bevy::prelude::*;
use ui::UiLayer;

/// Segments per beam and how many beams are drawn at once.
const SEGMENTS: usize = 28;
const MAX_BEAMS: usize = 6;
/// Core thickness (px) at the hand and at the prop, and the glow around it.
const HAND_WIDTH: f32 = 5.0;
const PROP_WIDTH: f32 = 3.0;
const GLOW: f32 = 7.0;
/// How far the middle sways (fraction of the beam's screen length, at most
/// `MAX_SWAY` px) and how fast.
const SWAY: f32 = 0.06;
const MAX_SWAY: f32 = 26.0;
const SWAY_SPEED: f32 = 3.0;
/// Closest a beam end may come to the camera before it is cut there.
const NEAR: f32 = 4.0;

const CORE: Color = Color::srgba(0.75, 0.92, 1.0, 0.95);
const GLOW_COLOUR: Color = Color::srgba(0.2, 0.55, 1.0, 0.75);

#[derive(Component)]
pub(crate) struct BeamRoot;
/// Segment `1` of beam `0`.
#[derive(Component)]
pub(crate) struct BeamSegment(usize, usize);
/// The glow where beam `0` meets its prop.
#[derive(Component)]
pub(crate) struct BeamTip(usize);
/// The controls line shown while the physics gun is out.
#[derive(Component)]
pub(crate) struct PhysgunHint;

#[derive(Component)]
pub(crate) struct PhysgunReticle;

pub(crate) fn spawn_physgun_beams(commands: &mut Commands, font: Handle<Font>) {
    commands
        .spawn((
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                top: px(25),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(18600),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            bar.spawn((
                PhysgunHint,
                Visibility::Hidden,
                Node {
                    padding: UiRect::axes(px(10), px(5)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.55)),
                Text::new(PHYSGUN_KEYS_HINT),
                TextFont {
                    font: font.into(),
                    font_size: FontSize::Px(14.),
                    ..default()
                },
                TextColor(Color::srgb(0.75, 0.9, 1.0)),
            ));
        });
    commands.spawn((
        PhysgunReticle,
        UiLayer::Overlay,
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            margin: UiRect { left: px(-2), top: px(-2), ..default() },
            width: px(4),
            height: px(4),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgb(0.75, 0.94, 1.0)),
        BorderColor::all(Color::srgb(0.04, 0.08, 0.12)),
        Visibility::Hidden,
        GlobalZIndex(18601),
        Pickable::IGNORE,
    ));
    let segment = || {
        (
            Node {
                position_type: PositionType::Absolute,
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(CORE),
            BoxShadow::new(GLOW_COLOUR, px(0), px(0), px(GLOW * 0.4), px(GLOW)),
            UiTransform::IDENTITY,
            Visibility::Hidden,
        )
    };
    commands
        .spawn((
            BeamRoot,
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(18500),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            for beam in 0..MAX_BEAMS {
                for i in 0..SEGMENTS {
                    root.spawn((BeamSegment(beam, i), segment()));
                }
                root.spawn((
                    BeamTip(beam),
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(10),
                        height: px(10),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(CORE),
                    BoxShadow::new(GLOW_COLOUR, px(0), px(0), px(6), px(14)),
                    Visibility::Hidden,
                ));
            }
        });
}

/// A beam on screen: its points in window pixels.
struct ScreenBeam {
    points: Vec<Vec2>,
}

/// Shows the controls line while the local player is alive in Sandbox with
/// the physics gun out and neither skating nor in a menu.
const PHYSGUN_KEYS_HINT: &str = "PHYSICS GUN  |  LMB grab  |  R unfreeze";

pub(crate) fn update_physgun_hint(
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    (skate, faith): (Res<frame::SkateMode>, Option<Res<frame::FaithMode>>),
    menu: Res<crate::sandbox_menu::SpawnMenu>,
    mut hint: Query<(&mut Visibility, &mut Text), With<PhysgunHint>>,
    mut reticle: Query<&mut Visibility, (With<PhysgunReticle>, Without<PhysgunHint>)>,
    (paused, console, screen): (Res<ui::MenuEnabled>, Res<crate::ConsoleState>, Res<frame::AppScreen>),
    (native, gamepads): (Res<frame::NativeGamepadInput>, Query<&Gamepad>),
) {
    let snapshot = presented.snapshot();
    let holding = snapshot.is_some_and(|s| s.meta.sandbox_props.iter().any(|p| p.held_by == Some(local.0)));
    let pad = native.connected || !gamepads.is_empty();
    let line = match (pad, holding) {
        (true, true) => "PHYSICS GUN  |  RT release  |  LT freeze  |  D-pad adjust",
        (true, false) => "PHYSICS GUN  |  RT grab  |  X unfreeze",
        (false, true) => "Wheel distance  |  Alt+wheel resize  |  E+mouse rotate  |  RMB freeze",
        (false, false) => PHYSGUN_KEYS_HINT,
    };
    let shown = snapshot.is_some_and(|s| {
        s.meta.kind == gamemode_iw4::GameModeKind::Sandbox && s.meta.sandbox_physgun.contains(&local.0)
    })
        && presented.player(local.0).is_some_and(|ps| ps.pm_type == 0 && ps.weapon == 0)
        && !skate.active
        && !faith.is_some_and(|f| f.active)
        && !menu.open
        && *screen == frame::AppScreen::InGame
        && !paused.0
        && !console.open;
    let first_person = !render_frontend::adapters::anim::third_person::presented_is_third_person(&presented, local.0, false);
    let visibility = if shown && first_person { Visibility::Inherited } else { Visibility::Hidden };
    for mut current in &mut reticle {
        *current = visibility;
    }
    for (mut visibility, mut text) in &mut hint {
        *visibility = if shown { Visibility::Inherited } else { Visibility::Hidden };
        if text.0 != line {
            text.0 = line.to_owned();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_physgun_beams(
    time: Res<Time>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    catalog: Option<Res<assets::sandbox::SandboxPropCatalog>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    guns: Res<render_anim::physgun_model::PhysgunModelView>,
    mut segments: Query<(&BeamSegment, &mut Node, &mut UiTransform, &mut Visibility), Without<BeamTip>>,
    mut tips: Query<(&BeamTip, &mut Node, &mut Visibility), Without<BeamSegment>>,
) {
    let mut beams: Vec<ScreenBeam> = Vec::new();
    if let (Some(snapshot), Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) = (
        presented.snapshot(),
        windows.single(),
        cameras.single(),
        lenses.single(),
    ) {
        let (w, h) = (window.width().max(1.0), window.height().max(1.0));
        let tan_v = (lens.fov * 0.5).tan();
        let tan_h = tan_v * if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { w / h };
        let (eye, fwd, right, up) = (camera.translation, *camera.forward(), *camera.right(), *camera.up());
        let depth = |p: Vec3| (p - eye).dot(fwd);
        let project = |p: Vec3| {
            let d = p - eye;
            let z = d.dot(fwd).max(NEAR);
            let nx = d.dot(right) / (z * tan_h);
            let ny = d.dot(up) / (z * tan_v);
            Vec2::new((nx + 1.0) * 0.5 * w, (1.0 - ny) * 0.5 * h)
        };
        let t = time.elapsed_secs();
        for prop in &snapshot.meta.sandbox_props {
            let Some(holder) = prop.held_by.filter(|holder| snapshot.meta.sandbox_physgun.contains(holder)) else {
                continue;
            };
            if beams.len() >= MAX_BEAMS {
                break;
            }
            // From the gun's claws: the local player's view model on screen,
            // anyone else's gun in the world; low right of the view without
            // a gun model.
            let local_tip = (holder == local.0)
                .then_some(guns.local_muzzle_ndc)
                .flatten()
                .map(|ndc| Vec2::new((ndc.x + 1.0) * 0.5 * w, (1.0 - ndc.y) * 0.5 * h));
            let begin = if let Some((_, tip)) = guns.muzzles.iter().find(|(id, _)| *id == holder) {
                *tip
            } else if holder == local.0 {
                eye + fwd * 18.0 + right * 7.0 - up * 7.0
            } else {
                let Some(ps) = presented.player(holder) else {
                    continue;
                };
                let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
                let f = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin());
                let r = Vec3::new(yaw.sin(), -yaw.cos(), 0.0);
                Vec3::from_array(ps.origin) + Vec3::Z * (ps.view_height_current - 8.0) + f * 18.0 + r * 7.0
            };
            // To the middle of the prop's box, turned by its yaw.
            let centre = catalog
                .as_deref()
                .and_then(|c| c.0.get(usize::from(prop.def)))
                .map(|def| (Vec3::from_array(def.mins) + Vec3::from_array(def.maxs)) * 0.5)
                .unwrap_or(Vec3::Z * 16.0);
            let turn = Quat::from_array(sim::sandbox_prop_rotation(prop).to_array());
            let size = sim::SANDBOX_PROP_SCALES[usize::from(prop.scale).min(sim::SANDBOX_PROP_SCALES.len() - 1)];
            let mut end = Vec3::from_array(prop.origin) + turn * (centre * size);
            let mut begin = begin;
            // Cut the beam where it passes behind the camera.
            let (db, de) = (depth(begin), depth(end));
            if db < NEAR && de < NEAR {
                continue;
            }
            if db < NEAR {
                begin = begin + (end - begin) * ((NEAR - db) / (de - db));
            } else if de < NEAR {
                end = end + (begin - end) * ((NEAR - de) / (db - de));
            }
            let (a, b) = (local_tip.unwrap_or_else(|| project(begin)), project(end));
            let length = a.distance(b);
            if length < 2.0 {
                continue;
            }
            let normal = Vec2::new(-(b - a).y, (b - a).x) / length;
            let amplitude = (length * SWAY).min(MAX_SWAY);
            let phase = prop.id as f32;
            let points = (0..=SEGMENTS)
                .map(|i| {
                    let s = i as f32 / SEGMENTS as f32;
                    // Fixed at both ends, swaying most in the middle.
                    let sway = (s * std::f32::consts::PI).sin()
                        * ((t * SWAY_SPEED + phase + s * 5.0).sin() * 0.7 + (t * SWAY_SPEED * 1.7 - s * 9.0).sin() * 0.3);
                    a.lerp(b, s) + normal * sway * amplitude
                })
                .collect();
            beams.push(ScreenBeam { points });
        }
    }
    for (BeamSegment(beam, i), mut node, mut transform, mut visibility) in &mut segments {
        let Some(screen) = beams.get(*beam) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let (a, b) = (screen.points[*i], screen.points[*i + 1]);
        let width = HAND_WIDTH + (PROP_WIDTH - HAND_WIDTH) * (*i as f32 / SEGMENTS as f32);
        let length = a.distance(b) + width;
        let mid = (a + b) * 0.5;
        node.left = px(mid.x - length * 0.5);
        node.top = px(mid.y - width * 0.5);
        node.width = px(length);
        node.height = px(width);
        transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
        *visibility = Visibility::Inherited;
    }
    for (BeamTip(beam), mut node, mut visibility) in &mut tips {
        let Some(screen) = beams.get(*beam) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let end = *screen.points.last().unwrap_or(&Vec2::ZERO);
        node.left = px(end.x - 5.0);
        node.top = px(end.y - 5.0);
        *visibility = Visibility::Inherited;
    }
}

//! The web while swinging (`swing`): a thin white line from the hand to where
//! it stuck, drawn over the scene like the physics gun's beam
//! (`physgun_beam`), tapering away and with a little give while it is new.

use bevy::prelude::*;
use ui::UiLayer;

const SEGMENTS: usize = 18;
/// Thickness (px) at the hand and at the anchor.
const HAND_WIDTH: f32 = 3.0;
const ANCHOR_WIDTH: f32 = 1.4;
/// Closest the web may come to the camera before it is cut there.
const NEAR: f32 = 4.0;

const CORE: Color = Color::srgba(0.97, 0.97, 0.95, 0.95);
const EDGE: Color = Color::srgba(0.55, 0.6, 0.7, 0.45);

#[derive(Component)]
pub(crate) struct WebSegment(usize);

pub(crate) fn spawn_web_line(commands: &mut Commands) {
    commands
        .spawn((
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(18400),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            for i in 0..SEGMENTS {
                root.spawn((
                    WebSegment(i),
                    Node {
                        position_type: PositionType::Absolute,
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(CORE),
                    BoxShadow::new(EDGE, px(0), px(0), px(0.5), px(1.5)),
                    UiTransform::IDENTITY,
                    Visibility::Hidden,
                ));
            }
        });
}

pub(crate) fn update_web_line(
    faith: Res<frame::FaithMode>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    mut segments: Query<(&WebSegment, &mut Node, &mut UiTransform, &mut Visibility)>,
) {
    let mut points: Option<Vec<Vec2>> = None;
    if let (Some((hand, anchor)), Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) =
        (faith.web, windows.single(), cameras.single(), lenses.single())
    {
        let (w, h) = (window.width().max(1.0), window.height().max(1.0));
        let tan_v = (lens.fov * 0.5).tan();
        let tan_h = tan_v * if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { w / h };
        let (eye, fwd, right, up) = (camera.translation, *camera.forward(), *camera.right(), *camera.up());
        let depth = |p: Vec3| (p - eye).dot(fwd);
        let project = |p: Vec3| {
            let d = p - eye;
            let z = d.dot(fwd).max(NEAR);
            Vec2::new(
                (d.dot(right) / (z * tan_h) + 1.0) * 0.5 * w,
                (1.0 - d.dot(up) / (z * tan_v)) * 0.5 * h,
            )
        };
        let (mut a, mut b) = (Vec3::from_array(hand), Vec3::from_array(anchor));
        let (da, db) = (depth(a), depth(b));
        if da >= NEAR || db >= NEAR {
            if da < NEAR {
                a += (b - a) * ((NEAR - da) / (db - da));
            } else if db < NEAR {
                b += (a - b) * ((NEAR - db) / (da - db));
            }
            // Many points along the 3D line, so the projection stays right
            // when it runs past the camera.
            points = Some((0..=SEGMENTS).map(|i| project(a.lerp(b, i as f32 / SEGMENTS as f32))).collect());
        }
    }
    for (WebSegment(i), mut node, mut transform, mut visibility) in &mut segments {
        let Some(points) = points.as_ref() else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let (a, b) = (points[*i], points[*i + 1]);
        let width = HAND_WIDTH + (ANCHOR_WIDTH - HAND_WIDTH) * (*i as f32 / SEGMENTS as f32);
        let length = a.distance(b) + width;
        let mid = (a + b) * 0.5;
        node.left = px(mid.x - length * 0.5);
        node.top = px(mid.y - width * 0.5);
        node.width = px(length);
        node.height = px(width);
        transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
        *visibility = Visibility::Inherited;
    }
}

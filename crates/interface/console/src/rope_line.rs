//! The grappling hook's rope (`grapple`): a dark steel cable from the hand
//! to a three-pronged hook, as thick on screen as a real cable would be at
//! that distance. It shoots out from the hand when fired and hangs with a
//! little slack for a moment before it pulls tight.

use bevy::prelude::*;
use ui::UiLayer;

const SEGMENTS: usize = 20;
/// The hook's prongs, drawn as short strokes at the anchor.
const PRONGS: usize = 3;
const NODES: usize = SEGMENTS + PRONGS;
/// Cable thickness (IW4 units) and the thinnest it may draw (px).
const CABLE: f32 = 2.0;
const MIN_PX: f32 = 2.4;
const NEAR: f32 = 4.0;
/// How long the rope takes to reach the hook, and to pull tight.
const SHOOT_TIME: f32 = 0.12;
const SLACK_TIME: f32 = 0.35;

const STEEL: Color = Color::srgba(0.16, 0.17, 0.18, 0.98);
const SHINE: Color = Color::srgba(0.62, 0.64, 0.66, 0.9);
const HOOK: Color = Color::srgba(0.32, 0.33, 0.34, 1.0);

#[derive(Component)]
pub(crate) struct RopeSegment(usize);

#[derive(Default)]
pub(crate) struct RopeAge {
    anchor: Option<[f32; 3]>,
    age: f32,
}

pub(crate) fn spawn_rope_line(commands: &mut Commands) {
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
            GlobalZIndex(18395),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            for i in 0..NODES {
                root.spawn((
                    RopeSegment(i),
                    Node {
                        position_type: PositionType::Absolute,
                        border_radius: BorderRadius::MAX,
                        border: UiRect::top(px(0.0)),
                        ..default()
                    },
                    BackgroundColor(if i < SEGMENTS { STEEL } else { HOOK }),
                    BorderColor::all(SHINE),
                    UiTransform::IDENTITY,
                    Visibility::Hidden,
                ));
            }
        });
}

/// Points along the rope (IW4 units): out to `reach` of the way, sagging by
/// `slack` units in the middle.
fn rope_points(hand: Vec3, anchor: Vec3, reach: f32, slack: f32) -> Vec<Vec3> {
    let end = hand.lerp(anchor, reach);
    (0..=SEGMENTS)
        .map(|i| {
            let t = i as f32 / SEGMENTS as f32;
            hand.lerp(end, t) - Vec3::Z * slack * 4.0 * t * (1.0 - t)
        })
        .collect()
}

pub(crate) fn update_rope_line(
    time: Res<Time>,
    gear: Option<Res<frame::GearInput>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    mut age: Local<RopeAge>,
    mut segments: Query<(&RopeSegment, &mut Node, &mut UiTransform, &mut Visibility)>,
) {
    let rope = gear.as_ref().and_then(|g| g.rope);
    match rope {
        Some((_, anchor)) if age.anchor == Some(anchor) => age.age += time.delta_secs(),
        Some((_, anchor)) => {
            age.anchor = Some(anchor);
            age.age = 0.0;
        }
        None => age.anchor = None,
    }
    let mut drawn: Vec<Option<(Vec2, Vec2, f32)>> = vec![None; NODES];
    if let (Some((hand, anchor)), Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) =
        (rope, windows.single(), cameras.single(), lenses.single())
    {
        let (w, h) = (window.width().max(1.0), window.height().max(1.0));
        let tan_v = (lens.fov * 0.5).tan();
        let tan_h = tan_v * if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { w / h };
        let (eye, fwd, right, up) = (camera.translation, *camera.forward(), *camera.right(), *camera.up());
        let depth = |p: Vec3| (p - eye).dot(fwd);
        let project = |p: Vec3| {
            let d = p - eye;
            let z = d.dot(fwd).max(NEAR);
            Vec2::new((d.dot(right) / (z * tan_h) + 1.0) * 0.5 * w, (1.0 - d.dot(up) / (z * tan_v)) * 0.5 * h)
        };
        // Pixels a thing `size` units across covers at depth `z`.
        let px_at = |size: f32, z: f32| size / (z.max(NEAR) * tan_v) * 0.5 * h;
        let (hand, anchor) = (Vec3::from_array(hand), Vec3::from_array(anchor));
        let reach = (age.age / SHOOT_TIME).min(1.0);
        let slack = hand.distance(anchor) * 0.04 * (1.0 - ((age.age - SHOOT_TIME) / SLACK_TIME).clamp(0.0, 1.0));
        let points = rope_points(hand, anchor, reach, slack);
        let mut cut = |mut a: Vec3, mut b: Vec3| -> Option<(Vec2, Vec2, f32)> {
            let (da, db) = (depth(a), depth(b));
            if da < NEAR && db < NEAR {
                return None;
            }
            if da < NEAR {
                a += (b - a) * ((NEAR - da) / (db - da));
            } else if db < NEAR {
                b += (a - b) * ((NEAR - db) / (da - db));
            }
            let z = (depth(a) + depth(b)) * 0.5;
            Some((project(a), project(b), z))
        };
        for i in 0..SEGMENTS {
            drawn[i] = cut(points[i], points[i + 1]).map(|(a, b, z)| (a, b, px_at(CABLE, z).max(MIN_PX)));
        }
        // The hook: three prongs swept back from the tip, once it's there.
        if reach >= 1.0 {
            let along = (anchor - hand).normalize_or_zero();
            let side = along.cross(Vec3::Z).normalize_or(Vec3::X);
            let lift = side.cross(along).normalize_or(Vec3::Z);
            for k in 0..PRONGS {
                let a = k as f32 / PRONGS as f32 * std::f32::consts::TAU;
                let out = side * a.cos() + lift * a.sin();
                let tip = anchor - along * 14.0 + out * 9.0;
                drawn[SEGMENTS + k] = cut(anchor, tip).map(|(a, b, z)| (a, b, px_at(2.4, z).max(2.6)));
            }
        }
    }
    for (RopeSegment(i), mut node, mut transform, mut visibility) in &mut segments {
        let Some((a, b, width)) = drawn[*i] else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let width = width.min(14.0);
        let length = a.distance(b) + width;
        let mid = (a + b) * 0.5;
        node.left = px(mid.x - length * 0.5);
        node.top = px(mid.y - width * 0.5);
        node.width = px(length);
        node.height = px(width);
        // A thin shine along the cable's top edge.
        node.border = UiRect::top(px(if *i < SEGMENTS && width >= 3.0 { (width * 0.25).max(1.0) } else { 0.0 }));
        transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
        *visibility = Visibility::Inherited;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rope_shoots_out_and_sags() {
        let (hand, anchor) = (Vec3::ZERO, Vec3::new(1000.0, 0.0, 0.0));
        let half = rope_points(hand, anchor, 0.5, 0.0);
        assert!((half[SEGMENTS].x - 500.0).abs() < 0.01);
        let slack = rope_points(hand, anchor, 1.0, 40.0);
        assert!((slack[SEGMENTS / 2].z + 40.0).abs() < 0.01);
        assert!(slack[0].z.abs() < 0.01 && slack[SEGMENTS].z.abs() < 0.01);
    }
}

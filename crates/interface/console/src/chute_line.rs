//! The parachute while it is open (`grapple`): a Just Cause-style ram-air
//! canopy over the player, red and white cells curving down at the tips,
//! with risers down to the hands. It is drawn over the scene like the rope
//! (`rope_line`): rows of strokes along the span, each as thick on screen as
//! its share of the chord, so together they read as one solid wing. Seen in
//! the third-person camera the parachute switches to.

use bevy::prelude::*;
use ui::UiLayer;

/// Cells across the span, rows front to back, risers.
const CELLS: usize = 24;
const ROWS: usize = 6;
const RISERS: usize = 6;
const STROKES: usize = CELLS * ROWS + RISERS;
const NEAR: f32 = 4.0;
/// Canopy size (IW4 units): half the span, the chord, how far the tips curl
/// down, and where the risers meet over the head.
const HALF_SPAN: f32 = 120.0;
const CHORD: f32 = 70.0;
const CURL: f32 = 46.0;
const RISER_DROP: f32 = 60.0;

const RED: Color = Color::srgba(0.78, 0.08, 0.07, 0.97);
const WHITE: Color = Color::srgba(0.93, 0.92, 0.88, 0.97);
const SHADE: f32 = 0.82;
const CORD: Color = Color::srgba(0.85, 0.85, 0.82, 0.85);

#[derive(Component)]
pub(crate) struct ChuteSegment(usize);

pub(crate) fn spawn_chute_line(commands: &mut Commands) {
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
            GlobalZIndex(18390),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            for i in 0..STROKES {
                root.spawn((
                    ChuteSegment(i),
                    Node { position_type: PositionType::Absolute, ..default() },
                    BackgroundColor(stroke_color(i)),
                    UiTransform::IDENTITY,
                    Visibility::Hidden,
                ));
            }
        });
}

fn stroke_color(i: usize) -> Color {
    if i >= CELLS * ROWS {
        return CORD;
    }
    let (row, cell) = (i / CELLS, i % CELLS);
    let base = if (cell / 4) % 2 == 0 { RED } else { WHITE };
    // The back rows a shade darker: the wing's curve away from the light.
    let k = 1.0 - (1.0 - SHADE) * row as f32 / (ROWS - 1) as f32;
    let c = base.to_srgba();
    Color::srgba(c.red * k, c.green * k, c.blue * k, c.alpha)
}

/// The canopy's strokes in IW4 units: (from, to, thickness in units), over
/// `top` facing `yaw` (degrees).
fn chute_strokes(top: [f32; 3], yaw: f32) -> Vec<(Vec3, Vec3, f32)> {
    let (s, c) = yaw.to_radians().sin_cos();
    let fwd = Vec3::new(c, s, 0.0);
    let right = Vec3::new(s, -c, 0.0);
    let top = Vec3::from_array(top);
    // A point on the wing: `t` across the span (-1..1), `u` along the chord
    // (0 front .. 1 back).
    let wing = |t: f32, u: f32| {
        let arc = t * std::f32::consts::FRAC_PI_2 * 0.85;
        top + right * (arc.sin() * HALF_SPAN) - Vec3::Z * ((1.0 - arc.cos()) * CURL * 1.6)
            + fwd * ((0.5 - u) * CHORD)
            // A thicker leading edge.
            + Vec3::Z * (6.0 * (1.0 - u) * (1.0 - u))
    };
    let mut out = Vec::with_capacity(STROKES);
    let band = CHORD / ROWS as f32 * 1.12;
    for row in 0..ROWS {
        let u = (row as f32 + 0.5) / ROWS as f32;
        for cell in 0..CELLS {
            let t0 = cell as f32 / CELLS as f32 * 2.0 - 1.0;
            let t1 = (cell + 1) as f32 / CELLS as f32 * 2.0 - 1.0;
            out.push((wing(t0, u), wing(t1, u), band));
        }
    }
    let hands = top - Vec3::Z * RISER_DROP;
    for k in 0..RISERS {
        let t = k as f32 / (RISERS - 1) as f32 * 2.0 - 1.0;
        let side = if t < 0.0 { -1.0 } else { 1.0 };
        out.push((wing(t, 0.6), hands + right * (side * 10.0), 0.8));
    }
    out
}

pub(crate) fn update_chute_line(
    gear: Option<Res<frame::GearInput>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    mut segments: Query<(&ChuteSegment, &mut Node, &mut UiTransform, &mut Visibility)>,
) {
    let mut drawn: Vec<Option<(Vec2, Vec2, f32)>> = vec![None; STROKES];
    if let (Some((top, yaw)), Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) =
        (gear.as_ref().and_then(|g| g.chute), windows.single(), cameras.single(), lenses.single())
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
        let px_at = |size: f32, z: f32| size / (z.max(NEAR) * tan_v) * 0.5 * h;
        for (i, (mut a, mut b, size)) in chute_strokes(top, yaw).into_iter().enumerate().take(STROKES) {
            let (da, db) = (depth(a), depth(b));
            if da < NEAR && db < NEAR {
                continue;
            }
            if da < NEAR {
                a += (b - a) * ((NEAR - da) / (db - da));
            } else if db < NEAR {
                b += (a - b) * ((NEAR - db) / (da - db));
            }
            let z = (depth(a) + depth(b)) * 0.5;
            drawn[i] = Some((project(a), project(b), px_at(size, z).clamp(1.0, 400.0)));
        }
    }
    for (ChuteSegment(i), mut node, mut transform, mut visibility) in &mut segments {
        let Some((a, b, width)) = drawn[*i] else {
            *visibility = Visibility::Hidden;
            continue;
        };
        // Strokes overlap a little end to end so the cells join.
        let length = a.distance(b) + width.min(a.distance(b) * 0.3);
        let mid = (a + b) * 0.5;
        node.left = px(mid.x - length * 0.5);
        node.top = px(mid.y - width * 0.5);
        node.width = px(length);
        node.height = px(width);
        transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
        *visibility = Visibility::Inherited;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canopy_spans_over_the_head_and_risers_come_down() {
        let strokes = chute_strokes([0.0, 0.0, 200.0], 0.0);
        assert_eq!(strokes.len(), STROKES);
        // The middle of the wing is the top; the tips curl down.
        let middle = strokes[CELLS / 2].0;
        let tip = strokes[0].0;
        assert!(middle.z > tip.z + 20.0);
        assert!(tip.y.abs() > 90.0, "spans wide: {tip:?}");
        for (_, to, _) in &strokes[CELLS * ROWS..] {
            assert!((to.z - (200.0 - RISER_DROP)).abs() < 0.01);
        }
    }
}

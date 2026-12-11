//! Speed lines for the Titanfall pilot (`movestyle pilot`): thin white
//! streaks around the edge of the screen, pointing at the middle, that come
//! in as you go fast (`frame::ViewExtras::speed_lines`) and flicker as they
//! rush past.

use bevy::prelude::*;
use ui::UiLayer;

const LINES: usize = 36;
/// Where a streak starts and how long it is, as fractions of the screen's
/// half-diagonal.
const INNER: f32 = 0.62;
const LENGTH: f32 = 0.38;

#[derive(Component)]
pub(crate) struct SpeedLine(usize);

pub(crate) fn spawn_speed_lines(commands: &mut Commands) {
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
            GlobalZIndex(18300),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            for i in 0..LINES {
                root.spawn((
                    SpeedLine(i),
                    Node { position_type: PositionType::Absolute, ..default() },
                    BackgroundColor(Color::NONE),
                    UiTransform::IDENTITY,
                    Visibility::Hidden,
                ));
            }
        });
}

/// A small fixed hash, so each streak has its own angle and rhythm.
fn hash(i: usize, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

pub(crate) fn update_speed_lines(
    time: Res<Time>,
    extras: Option<Res<frame::ViewExtras>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut lines: Query<(&SpeedLine, &mut Node, &mut UiTransform, &mut BackgroundColor, &mut Visibility)>,
) {
    let strength = extras.as_ref().map_or(0.0, |e| e.speed_lines);
    let Ok(window) = windows.single() else {
        return;
    };
    let (w, h) = (window.width(), window.height());
    let center = Vec2::new(w * 0.5, h * 0.5);
    let reach = center.length();
    let t = time.elapsed_secs();
    for (SpeedLine(i), mut node, mut transform, mut color, mut visibility) in &mut lines {
        if strength < 0.02 {
            *visibility = Visibility::Hidden;
            continue;
        }
        // Each streak rushes outward on its own cycle and is replaced at a
        // new angle each time round.
        let rate = 2.2 + hash(*i, 1) * 1.6;
        let phase = t * rate + hash(*i, 2);
        let cycle = phase.floor() as u32;
        let along = phase.fract();
        let angle = (hash(*i, 3 + cycle) + *i as f32 / LINES as f32) * std::f32::consts::TAU;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let start = INNER + along * 0.25;
        let length = LENGTH * (0.4 + 0.6 * hash(*i, 7 + cycle)) * (0.6 + 0.4 * strength);
        let a = center + dir * reach * start;
        let b = center + dir * reach * (start + length);
        let thickness = 1.0 + 1.5 * hash(*i, 11);
        let mid = (a + b) * 0.5;
        let len = a.distance(b);
        node.left = px(mid.x - len * 0.5);
        node.top = px(mid.y - thickness * 0.5);
        node.width = px(len);
        node.height = px(thickness);
        transform.rotation = Rot2::radians(dir.y.atan2(dir.x));
        // Fade in as it leaves, out as it goes off the edge.
        let fade = (along * 4.0).min(1.0) * (1.0 - along);
        color.0 = Color::srgba(1.0, 1.0, 1.0, 0.35 * strength * fade);
        *visibility = Visibility::Inherited;
    }
}

//! The portal gun's look (`portalgun`): each portal as a glowing ring on its
//! surface (blue, orange), drawn over the scene where the eye can see it; the
//! crosshair's two halves, lit for the portals that are open; and the
//! controls line with what just happened ("NO PORTAL SURFACE").

use bevy::prelude::*;
use frame::{PORTAL_HALF_HEIGHT, PORTAL_HALF_WIDTH, PortalMode};
use ui::UiLayer;

/// Segments round each ring, and the rings per portal (outer glow to inner
/// edge), as fractions of the portal's size.
const SEGMENTS: usize = 32;
const RINGS: [(f32, f32); 3] = [(1.0, 7.0), (0.93, 3.5), (0.86, 2.0)];
const NEAR: f32 = 4.0;

const COLOURS: [[Color; 2]; 2] = [
    [Color::srgba(0.25, 0.6, 1.0, 0.95), Color::srgba(0.1, 0.4, 1.0, 0.7)],
    [Color::srgba(1.0, 0.62, 0.15, 0.95), Color::srgba(1.0, 0.4, 0.05, 0.7)],
];

#[derive(Component)]
pub(crate) struct RingSegment {
    portal: usize,
    ring: usize,
    index: usize,
}
#[derive(Component)]
pub(crate) struct PortalCrosshair(usize);
#[derive(Component)]
pub(crate) struct PortalHint;

pub(crate) fn spawn_portal_overlay(commands: &mut Commands, font: Handle<Font>) {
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
            for portal in 0..2 {
                for (ring, &(_, width)) in RINGS.iter().enumerate() {
                    for index in 0..SEGMENTS {
                        root.spawn((
                            RingSegment { portal, ring, index },
                            Node { position_type: PositionType::Absolute, border_radius: BorderRadius::MAX, ..default() },
                            BackgroundColor(COLOURS[portal][usize::from(ring > 0)]),
                            BoxShadow::new(COLOURS[portal][1], px(0), px(0), px(width * 0.3), px(width)),
                            UiTransform::IDENTITY,
                            Visibility::Hidden,
                        ));
                    }
                }
            }
            // The crosshair: a blue bracket left, an orange one right.
            for (portal, glyph) in [(0, "("), (1, ")")] {
                root.spawn((
                    PortalCrosshair(portal),
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        top: percent(50),
                        margin: UiRect { left: px(if portal == 0 { -16.0 } else { 7.0 }), top: px(-15.0), ..default() },
                        ..default()
                    },
                    Text::new(glyph),
                    TextFont { font: font.clone().into(), font_size: FontSize::Px(22.), ..default() },
                    TextColor(COLOURS[portal][0]),
                    Visibility::Hidden,
                ));
            }
        });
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
                PortalHint,
                Visibility::Hidden,
                Node { padding: UiRect::axes(px(10), px(5)), border_radius: BorderRadius::all(px(6)), ..default() },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.55)),
                Text::new(""),
                TextFont { font: font.into(), font_size: FontSize::Px(14.), ..default() },
                TextColor(Color::srgb(0.85, 0.9, 1.0)),
            ));
        });
}

#[allow(clippy::type_complexity)]
pub(crate) fn update_portal_overlay(
    mode: Res<PortalMode>,
    pad: Res<frame::NativeGamepadInput>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    mut segments: Query<(&RingSegment, &mut Node, &mut UiTransform, &mut Visibility), (Without<PortalCrosshair>, Without<PortalHint>)>,
    mut crosshairs: Query<(&PortalCrosshair, &mut TextColor, &mut Visibility), (Without<RingSegment>, Without<PortalHint>)>,
    mut hint: Query<(&mut Text, &mut Visibility), (With<PortalHint>, Without<RingSegment>, Without<PortalCrosshair>)>,
) {
    // A frame drawing a portal's far side borrows the camera: keep last
    // frame's rings, which match the picture on screen.
    if mode.virtual_frame {
        return;
    }
    // Each portal's rings in window pixels, when it shows.
    let mut rings: [Option<Vec<Vec<Vec2>>>; 2] = [None, None];
    if let (true, Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) =
        (mode.active, windows.single(), cameras.single(), lenses.single())
    {
        let (w, h) = (window.width().max(1.0), window.height().max(1.0));
        let tan_v = (lens.fov * 0.5).tan();
        let tan_h = tan_v * if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { w / h };
        let (eye, fwd, right, up) = (camera.translation, *camera.forward(), *camera.right(), *camera.up());
        for (i, portal) in mode.portals.iter().enumerate() {
            let Some(p) = portal.filter(|_| mode.visible[i]) else {
                continue;
            };
            let (o, n, pu) = (Vec3::from_array(p.origin), Vec3::from_array(p.normal), Vec3::from_array(p.up));
            let pr = pu.cross(n);
            let points: Vec<Vec<Vec3>> = RINGS
                .iter()
                .map(|&(scale, _)| {
                    (0..=SEGMENTS)
                        .map(|k| {
                            let a = k as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                            o + n * 0.6 + pr * (a.cos() * PORTAL_HALF_WIDTH * scale) + pu * (a.sin() * PORTAL_HALF_HEIGHT * scale)
                        })
                        .collect()
                })
                .collect();
            // Only whole rings in front of the camera.
            if points.iter().flatten().any(|q| (*q - eye).dot(fwd) < NEAR) {
                continue;
            }
            let project = |q: Vec3| {
                let d = q - eye;
                let z = d.dot(fwd);
                Vec2::new((d.dot(right) / (z * tan_h) + 1.0) * 0.5 * w, (1.0 - d.dot(up) / (z * tan_v)) * 0.5 * h)
            };
            rings[i] = Some(points.iter().map(|ring| ring.iter().map(|&q| project(q)).collect()).collect());
        }
    }
    for (segment, mut node, mut transform, mut visibility) in &mut segments {
        let Some(points) = rings[segment.portal].as_ref().map(|r| &r[segment.ring]) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let (a, b) = (points[segment.index], points[segment.index + 1]);
        let width = RINGS[segment.ring].1 * 0.6;
        let length = a.distance(b) + width;
        let mid = (a + b) * 0.5;
        node.left = px(mid.x - length * 0.5);
        node.top = px(mid.y - width * 0.5);
        node.width = px(length);
        node.height = px(width);
        transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
        *visibility = Visibility::Inherited;
    }
    for (PortalCrosshair(i), mut colour, mut visibility) in &mut crosshairs {
        *visibility = if mode.active { Visibility::Inherited } else { Visibility::Hidden };
        let open = mode.portals[*i].is_some();
        colour.0 = COLOURS[*i][0].with_alpha(if open { 1.0 } else { 0.35 });
    }
    for (mut text, mut visibility) in &mut hint {
        *visibility = if mode.active { Visibility::Inherited } else { Visibility::Hidden };
        let controls = if pad.connected {
            "PORTAL GUN  |  RT blue  |  LT orange"
        } else {
            "PORTAL GUN  |  LMB blue  |  RMB orange"
        };
        let flash = mode.flash.as_ref().filter(|(_, age)| *age < 1.5).map_or(String::new(), |(label, _)| format!("  -  {label}"));
        **text = format!("{controls}{flash}");
    }
}

//! The camera overlay drawn while riding a killstreak camera: the Predator
//! missile's corner brackets and centre box, and the gunships' crosshair and
//! frame. MW2 draws these from its `ac130_overlay_*` / missile-cam hud
//! materials; here they are plain rectangles in the same layout, so the view
//! reads as a weapon camera rather than the player's own crosshair.
//!
//! In every ride camera (Predator, Chopper Gunner, AC-130) each living enemy
//! also gets a red target square, as MW2 marks them with `Target_Set`.

use bevy::prelude::*;
use bevy::ui::Display;
use net::{CEntity, CEntityRuntime, LocalPresentClient, PresentedSnapshot};

use crate::ui_write::adopt_display;

/// One rectangle of the overlay: which camera it belongs to, and its place in
/// percent of the screen (left, top, width, height).
#[derive(Component, Clone, Copy)]
pub(crate) struct RideOverlayRect {
    predator: bool,
    rect: [f32; 4],
}

/// Thickness of an overlay line in percent of the screen height (and its
/// width equivalent at 16:9).
const LINE_H: f32 = 0.35;
const LINE_W: f32 = LINE_H * 9.0 / 16.0;

fn hline(predator: bool, left: f32, top: f32, width: f32) -> RideOverlayRect {
    RideOverlayRect { predator, rect: [left, top - LINE_H / 2.0, width, LINE_H] }
}

fn vline(predator: bool, left: f32, top: f32, height: f32) -> RideOverlayRect {
    RideOverlayRect { predator, rect: [left - LINE_W / 2.0, top, LINE_W, height] }
}

/// Four L-shaped corners of a box centred on the screen.
fn brackets(predator: bool, half_w: f32, half_h: f32, arm_w: f32, arm_h: f32) -> Vec<RideOverlayRect> {
    let (l, r, t, b) = (50.0 - half_w, 50.0 + half_w, 50.0 - half_h, 50.0 + half_h);
    vec![
        hline(predator, l, t, arm_w),
        vline(predator, l, t, arm_h),
        hline(predator, r - arm_w, t, arm_w),
        vline(predator, r, t, arm_h),
        hline(predator, l, b, arm_w),
        vline(predator, l, b - arm_h, arm_h),
        hline(predator, r - arm_w, b, arm_w),
        vline(predator, r, b - arm_h, arm_h),
    ]
}

fn layout() -> Vec<RideOverlayRect> {
    let mut rects = Vec::new();
    // Predator: wide corner brackets and a small centre box.
    rects.extend(brackets(true, 22.0, 30.0, 6.0, 8.0));
    let (bw, bh) = (2.2, 3.9);
    rects.push(hline(true, 50.0 - bw, 50.0 - bh, bw * 2.0));
    rects.push(hline(true, 50.0 - bw, 50.0 + bh, bw * 2.0));
    rects.push(vline(true, 50.0 - bw, 50.0 - bh, bh * 2.0));
    rects.push(vline(true, 50.0 + bw, 50.0 - bh, bh * 2.0));
    // Gunships: a crosshair with an open centre, and a frame of brackets.
    let gap = 1.6;
    let arm = 9.0;
    rects.push(hline(false, 50.0 - gap * 9.0 / 16.0 - arm * 9.0 / 16.0, 50.0, arm * 9.0 / 16.0));
    rects.push(hline(false, 50.0 + gap * 9.0 / 16.0, 50.0, arm * 9.0 / 16.0));
    rects.push(vline(false, 50.0, 50.0 - gap - arm, arm));
    rects.push(vline(false, 50.0, 50.0 + gap, arm));
    rects.extend(brackets(false, 30.0, 38.0, 4.0, 6.0));
    rects
}

/// One pooled red target square; `update_ride_targets` places and shows it.
#[derive(Component, Clone, Copy)]
pub(crate) struct RideTargetBox(usize);

/// Enough squares for a full lobby.
const TARGET_BOXES: usize = 18;
/// A target square's side, in fractions of the screen height (MW2 draws its
/// targets at a fixed size on screen, whatever the distance).
const TARGET_SIZE: f32 = 0.034;
/// The square sits on the chest, this far above the player's origin.
const TARGET_CHEST_Z: f32 = 40.0;
const TARGET_RED: Color = Color::srgba(1.0, 0.12, 0.08, 0.95);

pub(crate) fn spawn_ride_overlay(root: &mut ChildSpawnerCommands) {
    for index in 0..TARGET_BOXES {
        root.spawn((
            RideTargetBox(index),
            Node {
                position_type: PositionType::Absolute,
                border: UiRect::all(Val::Px(2.0)),
                display: Display::None,
                ..default()
            },
            BorderColor::all(TARGET_RED),
            BackgroundColor(Color::NONE),
            Pickable::IGNORE,
        ));
    }
    for rect in layout() {
        root.spawn((
            rect,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(rect.rect[0]),
                top: Val::Percent(rect.rect[1]),
                width: Val::Percent(rect.rect[2]),
                height: Val::Percent(rect.rect[3]),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.92, 0.95, 0.92, 0.85)),
            Pickable::IGNORE,
        ));
    }
}

/// The local player's ride camera, if riding one.
pub(crate) fn local_ride_view(presented: &PresentedSnapshot, local: &LocalPresentClient) -> Option<u8> {
    presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .and_then(|meta| meta.remote_missile)
        .map(|link| link.view)
}

pub(crate) fn update_ride_overlay(
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut rects: Query<(&RideOverlayRect, &mut Node), Without<RideTargetBox>>,
) {
    let view = local_ride_view(&presented, &local);
    let show_predator = view == Some(sim::RIDE_VIEW_PREDATOR);
    let show_gunner = matches!(view, Some(sim::RIDE_VIEW_CHOPPER_GUNNER | sim::RIDE_VIEW_AC130));
    for (rect, mut node) in rects.iter_mut() {
        let shown = if rect.predator { show_predator } else { show_gunner };
        adopt_display(&mut node, if shown { Display::Flex } else { Display::None });
    }
}

/// Red squares over the living enemies while riding a killstreak camera.
#[allow(clippy::type_complexity)]
pub(crate) fn update_ride_targets(
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    surface: Res<crate::surface::Hud2dSurface>,
    players: Query<(&CEntity, &CEntityRuntime)>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut boxes: Query<(&RideTargetBox, &mut Node), Without<RideOverlayRect>>,
) {
    let mut spots = Vec::new();
    let riding = local_ride_view(&presented, &local).is_some();
    if let (true, Some(snapshot), Some((camera, transform))) = (
        riding && surface.is_ready(),
        presented.snapshot(),
        cameras.iter().find(|(c, _)| c.is_active),
    ) {
        let local_team = snapshot
            .meta
            .for_client(local.0)
            .map_or(entity_iw4::TEAM_FREE, |m| m.client_state_team);
        for (identity, runtime) in &players {
            if !runtime.in_next_snap() || runtime.next_state.e_type != entity_iw4::ET_PLAYER {
                continue;
            }
            let Some(client) = identity.client().filter(|c| *c != local.0) else {
                continue;
            };
            let Some(meta) = snapshot.meta.for_client(client) else {
                continue;
            };
            let friendly = local_team != entity_iw4::TEAM_FREE && meta.client_state_team == local_team;
            if friendly || meta.lifecycle != sim::ClientLifecycle::Alive {
                continue;
            }
            let chest = Vec3::from_array(runtime.origin) + Vec3::Z * TARGET_CHEST_Z;
            if let Some(pixel) = surface.world_to_hud(camera, transform, chest)
                && pixel.is_finite()
                && (0.0..=surface.width()).contains(&pixel.x)
                && (0.0..=surface.height()).contains(&pixel.y)
            {
                spots.push(pixel);
            }
        }
    }
    let side = surface.height() * TARGET_SIZE;
    for (target, mut node) in boxes.iter_mut() {
        match spots.get(target.0) {
            Some(pixel) => {
                node.left = Val::Px(pixel.x - side / 2.0);
                node.top = Val::Px(pixel.y - side / 2.0);
                node.width = Val::Px(side);
                node.height = Val::Px(side);
                adopt_display(&mut node, Display::Flex);
            }
            None => adopt_display(&mut node, Display::None),
        }
    }
}

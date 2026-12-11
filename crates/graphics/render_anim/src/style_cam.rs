//! The movement style's client side: a Titanfall pilot's view tilts away
//! from the wall it runs on (camera only; the aim stays level), and the
//! grappling hook's key, rope and parachute for drawing.

use bevy::prelude::*;

/// The movement style's view and gear state are up to date.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Gear;

pub fn register(app: &mut App) {
    app.init_resource::<frame::GearInput>().add_systems(
        Update,
        update
            .in_set(Gear)
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .in_set(frame::ClientSet::Present),
    );
}

/// Degrees of tilt on a wall.
const WALL_ROLL: f32 = 14.0;
/// Degrees of tilt in a slide.
const SLIDE_ROLL: f32 = 4.0;
/// The pilot's speed FOV: from this speed up to `FOV_FULL_SPEED` the view
/// widens by up to `FOV_SPEED_ADD` degrees.
const FOV_START_SPEED: f32 = 260.0;
const FOV_FULL_SPEED: f32 = 480.0;
const FOV_SPEED_ADD: f32 = 10.0;
/// A quick widening on a double jump, wall jump or slide (half on a mantle).
const FOV_PUNCH: f32 = 6.0;
/// Speed lines from this speed, full at `FOV_FULL_SPEED`.
const LINES_START_SPEED: f32 = 330.0;

/// What the pilot did last frame, to catch the moment of a jump or slide.
#[derive(Default)]
struct PilotSeen {
    double_jump_used: bool,
    mantling: bool,
    wall: bool,
    sliding: bool,
    punch: f32,
}
/// How fast the tilt eases (per second).
const EASE: f32 = 9.0;

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    screen: Res<frame::AppScreen>,
    local: Res<net::LocalPresentClient>,
    authority: Option<Res<net::AuthorityWorld>>,
    (keys, mouse, pad): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>, Res<frame::NativeGamepadInput>),
    mut extras: ResMut<frame::ViewExtras>,
    mut gear: ResMut<frame::GearInput>,
    mut seen: Local<PilotSeen>,
) {
    let world = authority.as_deref().map(|a| &a.0);
    let meta = world.and_then(|w| w.client_meta(local.0));
    let ps = world.and_then(|w| w.player(local.0));
    let gear_on = world.is_some_and(|w| w.physics().gear);
    extras.cs_view = world.is_some_and(|w| {
        matches!(w.physics().style, movement_iw4::MoveStyle::Kz | movement_iw4::MoveStyle::Bhop)
    });

    // The grapple key: Q, mouse 4, or the right stick click.
    gear.held = gear_on
        && *screen == frame::AppScreen::InGame
        && !extras.gear_blocked
        && (keys.pressed(KeyCode::KeyQ)
            || mouse.pressed(MouseButton::Back)
            || pad.buttons & frame::GAMEPAD_RIGHT_THUMB != 0);

    // The rope and the chute, for the overlay.
    let state = meta.map(|m| m.move_style);
    gear.rope = match (state.and_then(|s| s.grapple), ps) {
        (Some(hook), Some(ps)) => {
            let yaw = ps.viewangles[1].to_radians();
            let (s, c) = yaw.sin_cos();
            // From the right hand: a little forward and to the right of the chest.
            let hand = movement_iw4::grapple_grip(ps);
            let hand = [hand[0] + c * 14.0 + s * 8.0, hand[1] + s * 14.0 - c * 8.0, hand[2] + 6.0];
            Some((hand, hook.anchor))
        }
        _ => None,
    };
    gear.chute = match (state.is_some_and(|s| s.chute), ps) {
        (true, Some(ps)) => Some(([ps.origin[0], ps.origin[1], ps.origin[2] + 70.0], ps.viewangles[1])),
        _ => None,
    };

    // The wall-run tilt.
    let target = meta
        .and_then(|m| m.move_style.wall)
        .zip(ps)
        .map(|(wall, ps)| {
            // Away from the wall, as Faith Runner's camera tilts on its
            // wallruns (`faith_move::camera`: roll = normal . right): a wall
            // on the right (normal pointing left) gives a negative roll.
            let yaw = ps.viewangles[1].to_radians();
            let right = [yaw.sin(), -yaw.cos()];
            let side = wall.normal[0] * right[0] + wall.normal[1] * right[1];
            WALL_ROLL * side.clamp(-1.0, 1.0)
        })
        .unwrap_or(0.0);
    let pilot = world.is_some_and(|w| w.physics().style == movement_iw4::MoveStyle::Pilot);
    let st = meta.map(|m| m.move_style).filter(|_| pilot);
    let sliding = st.is_some_and(|s| s.sliding());
    let target = if target == 0.0 && sliding { -SLIDE_ROLL } else { target };

    // Punches: the moment a double jump, wall jump or slide starts.
    if let Some(st) = st {
        let wall = st.wall.is_some();
        if (st.double_jump_used && !seen.double_jump_used) || (seen.wall && !wall && !st.double_jump_used) || (sliding && !seen.sliding) {
            seen.punch = FOV_PUNCH;
        } else if st.mantling() && !seen.mantling {
            seen.punch = FOV_PUNCH * 0.5;
        }
        seen.double_jump_used = st.double_jump_used;
        seen.mantling = st.mantling();
        seen.wall = wall;
        seen.sliding = sliding;
    } else {
        *seen = PilotSeen::default();
    }
    let dt = time.delta_secs();
    seen.punch *= (-5.0 * dt).exp();
    let hspeed = ps.map_or(0.0, |ps| ps.velocity[0].hypot(ps.velocity[1]));
    let speed_t = ((hspeed - FOV_START_SPEED) / (FOV_FULL_SPEED - FOV_START_SPEED)).clamp(0.0, 1.0);
    let fov_target = if pilot { FOV_SPEED_ADD * speed_t + seen.punch } else { 0.0 };
    extras.style_fov_add += (fov_target - extras.style_fov_add) * (1.0 - (-6.0 * dt).exp());
    let lines_target = if pilot {
        ((hspeed - LINES_START_SPEED) / (FOV_FULL_SPEED - LINES_START_SPEED)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    extras.speed_lines += (lines_target - extras.speed_lines) * (1.0 - (-8.0 * dt).exp());

    let k = 1.0 - (-EASE * time.delta_secs()).exp();
    extras.style_roll += (target - extras.style_roll) * k;
    if extras.style_roll.abs() < 0.01 && target == 0.0 {
        extras.style_roll = 0.0;
    }
}

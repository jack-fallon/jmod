//! Just Cause's look for the grappling hook and parachute (`grapple`): the
//! camera goes over the shoulder while either is in use, and the soldier's
//! body is posed for it ([`crate::ExternalBodyPose`]): the right arm thrown
//! at the hook and the body stretched toward it while reeling; under the
//! canopy both hands up on the risers, legs hanging. The rope and canopy are
//! drawn by `console::rope_line` and `console::chute_line` from
//! [`frame::GearInput`].

use bevy::prelude::*;

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        update
            .after(crate::style_cam::Gear)
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .before(render_scene::GfxSceneAdd)
            .in_set(frame::ClientSet::Present)
            .in_set(GearCamera),
    );
}

/// The grapple's camera and pose: SSX runs after it and takes over both.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GearCamera;

/// Metres to IW4 units.
const M: f32 = 1.0 / 0.0254;
/// The camera stays out this long after the rope or chute is gone, so it
/// doesn't flick in and out between grapples.
const HOLD: f32 = 0.8;
/// Third-person camera distance while reeling, and under the canopy (far
/// enough back to see all of it).
const CAMERA_RANGE: f32 = 150.0;
const CHUTE_CAMERA_RANGE: f32 = 260.0;

#[derive(Default)]
struct GearView {
    /// Seconds left of the over-the-shoulder camera.
    hold: f32,
    camera_set: bool,
    pose_set: bool,
    /// Eased body lean (unit up vector) and arm blend.
    up: Vec3,
    reach: f32,
    /// Eased camera distance.
    range: f32,
}

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    local: Res<net::LocalPresentClient>,
    authority: Option<Res<net::AuthorityWorld>>,
    faith: Option<Res<frame::FaithMode>>,
    skate: Option<Res<frame::SkateMode>>,
    ssx: Option<Res<frame::SsxMode>>,
    mut extras: ResMut<frame::ViewExtras>,
    mut gear: ResMut<frame::GearInput>,
    mut view: Local<GearView>,
) {
    let dt = time.delta_secs().min(0.1);
    // Riding SSX: its camera and pose are SSX's. Writing
    // `force_third_person = false` here, even for the moment before SSX sets
    // it again, let `console::sync_extras` (not ordered against either) see
    // first person.
    if ssx.is_some_and(|s| s.active) {
        view.hold = 0.0;
        view.camera_set = false;
        view.pose_set = false;
        return;
    }
    let world = authority.as_deref().map(|a| &a.0);
    let ps = world.and_then(|w| w.player(local.0)).copied();
    let st = world.and_then(|w| w.client_meta(local.0)).map(|m| m.move_style);
    let other_mode = faith.is_some_and(|f| f.active) || skate.is_some_and(|s| s.active);
    let alive = ps.is_some_and(|ps| ps.pm_type == 0);
    let hook = st.and_then(|s| s.grapple).filter(|_| alive && !other_mode);
    let chute = st.is_some_and(|s| s.chute) && alive && !other_mode;

    view.hold = if hook.is_some() || chute { HOLD } else { (view.hold - dt).max(0.0) };
    let third = view.hold > 0.0;
    extras.force_third_person = third;
    if third {
        let range = if chute { CHUTE_CAMERA_RANGE } else { CAMERA_RANGE };
        view.range = if view.camera_set { view.range + (range - view.range) * (1.0 - (-4.0 * dt).exp()) } else { range };
        crate::occupancy::third_person::set_third_person_camera(Some((
            view.range,
            crate::occupancy::third_person::CG_THIRD_PERSON_ANGLE_MP,
        )));
        view.camera_set = true;
    } else if view.camera_set {
        crate::occupancy::third_person::set_third_person_camera(None);
        view.camera_set = false;
    }

    let Some(ps) = ps.filter(|_| hook.is_some() || chute) else {
        if view.pose_set {
            crate::set_external_body_pose(None);
            view.pose_set = false;
        }
        view.up = Vec3::Z;
        view.reach = 0.0;
        return;
    };
    let feet = Vec3::from_array(ps.origin);
    let vel = Vec3::from_array(ps.velocity);
    let yaw = ps.viewangles[1].to_radians();
    let level = Vec3::new(yaw.cos(), yaw.sin(), 0.0);

    // Lean toward the hook (stretched along the rope), or hang straight
    // under the canopy leaning a little into the glide.
    let shoulder_height = 56.0;
    let want_up = match hook {
        Some(hook) => {
            let to = (Vec3::from_array(hook.anchor) - (feet + Vec3::Z * shoulder_height)).normalize_or_zero();
            (Vec3::Z * 0.6 + to).normalize_or_zero()
        }
        None => (Vec3::Z - vel.with_z(0.0) * 0.0004).normalize_or_zero(),
    };
    if view.up == Vec3::ZERO {
        view.up = Vec3::Z;
    }
    view.up = view.up.lerp(want_up, 1.0 - (-8.0 * dt).exp()).normalize_or_zero();
    let facing = match hook {
        // Face the hook while reeling.
        Some(hook) => {
            let flat = (Vec3::from_array(hook.anchor) - feet).with_z(0.0);
            if flat.length() > 1.0 { flat.y.atan2(flat.x) } else { yaw }
        }
        None => yaw,
    };
    let rotation = Quat::from_rotation_arc(Vec3::Z, view.up) * Quat::from_rotation_z(facing);
    let placement = Transform::from_translation(feet).with_rotation(rotation);
    let to_model = rotation.inverse();
    view.reach += (1.0 - view.reach) * (1.0 - (-10.0 * dt).exp());

    // Off the shoulder in body space (x forward, y left, z up), metres.
    let shoulder = |fwd: f32, left: f32, up: f32| Vec3::new(fwd, left, up) * M;
    let arm = |offset: Vec3, pole: Vec3| crate::ArmReach {
        wrist: Vec3::ZERO,
        offset,
        relative: 1.0,
        pole,
        weight: view.reach,
    };
    let (arms, legs, hand) = match hook {
        Some(hook) => {
            // Right arm straight out at the hook, left tucked in.
            let shoulder_world = feet + rotation * Vec3::new(0.0, -0.18 * M, shoulder_height);
            let to = (Vec3::from_array(hook.anchor) - shoulder_world).normalize_or_zero();
            let reach = to_model * to * 0.62 * M;
            let right = arm(reach, Vec3::new(-0.3, -1.0, -0.6));
            let left = arm(shoulder(0.2, 0.18, -0.25), Vec3::new(-1.0, 0.6, -0.4));
            // Legs trailing behind.
            let leg = |left: f32| crate::ArmReach {
                wrist: Vec3::ZERO,
                offset: Vec3::new(-0.25 * M, left * 0.1 * M, -0.82 * M),
                relative: 1.0,
                pole: Vec3::new(1.0, 0.0, 0.2),
                weight: view.reach * 0.7,
            };
            let hand = shoulder_world + to * 0.62 * M;
            ([Some(left), Some(right)], [Some(leg(1.0)), Some(leg(-1.0))], Some(hand))
        }
        None => {
            // Both hands up on the risers, elbows out; legs hanging a little
            // forward, swinging with the glide.
            let sway = (time.elapsed_secs() * 1.7).sin() * 0.06;
            let up_arm = |left: f32| arm(shoulder(0.04, left * 0.16, 0.48), Vec3::new(0.0, left, -0.2));
            let leg = |left: f32| crate::ArmReach {
                wrist: Vec3::ZERO,
                offset: Vec3::new((0.18 + sway * left) * M, left * 0.09 * M, -0.84 * M),
                relative: 1.0,
                pole: Vec3::new(1.0, 0.0, 0.0),
                weight: view.reach * 0.8,
            };
            ([Some(up_arm(1.0)), Some(up_arm(-1.0))], [Some(leg(1.0)), Some(leg(-1.0))], None)
        }
    };
    crate::set_external_body_pose(Some(crate::ExternalBodyPose {
        entity: local.0.0,
        placement,
        arms,
        legs,
        fists: [1.0, 1.0],
        hide_weapon: true,
        ..default()
    }));
    view.pose_set = true;

    // The rope leaves the right hand.
    if let (Some(hook), Some(hand)) = (hook, hand) {
        gear.rope = Some((hand.to_array(), hook.anchor));
    }
    // The canopy rides over the hands, leaning with the body.
    if chute {
        let top = feet + view.up * 130.0 + level * 10.0;
        gear.chute = Some((top.to_array(), ps.viewangles[1]));
    }
    let _ = to_model;
}

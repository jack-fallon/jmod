//! Driving Sandbox vehicles: any `vehicle_*` prop (MW2's cars, trucks,
//! Humvees, snowmobiles) becomes a car. Use beside one gets in and out. Like
//! Skate and Faith Runner, it runs on the client that hosts the match: the
//! player is under external motion and rides in the car, the car is its prop
//! placed every frame (so everyone sees it drive), and the camera chases it,
//! turned by the mouse.
//!
//! The car is a weighted body on four sprung wheels ([`physics`]), tuned per
//! car from Vice City's handling.cfg when the player has it ([`handling`]),
//! moving through IW4's player collision. A car left rolling keeps going
//! until it stops.
//!
//! A snowmobile drives as one ([`handling::Handling::snowmobile`]), leans
//! into its turns, and carries its driver on top: the soldier is drawn
//! seated, hands on the bars and feet on the boards
//! ([`crate::ExternalBodyPose`]).

mod handling;
mod physics;

use bevy::prelude::*;
use frame::{AppScreen, VehicleMode};
use physics::{Body, Collide, Controls, Hit, UNITS};

pub fn register(app: &mut App) {
    app.init_resource::<VehicleMode>().add_systems(
        Update,
        update
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .before(render_scene::GfxSceneAdd)
            .in_set(frame::ClientSet::Present),
    );
}

/// How far from a vehicle E still gets in (units, to its nearest side).
const REACH: f32 = 96.0;
/// A car left rolling is driven on (handbrake on) for at most this long.
const ROLL_ON: f32 = 10.0;
/// Seconds the mouse is left alone before the camera follows the car, and
/// how quickly it swings round (per second, at speed).
const FOLLOW_AFTER: f32 = 0.8;
const FOLLOW_RATE: f32 = 3.0;
const ANGLE2SHORT: f32 = 65536.0 / 360.0;

/// The car being driven, or one left rolling.
struct Car {
    prop: u32,
    body: Body,
    /// Where the prop is this frame: origin (units), pitch, yaw, roll.
    origin: [f32; 3],
    angles: [f32; 3],
    /// Half its length and width, and its height (units).
    half_length: f32,
    half_width: f32,
    height: f32,
    /// Seconds since it was left (rolling cars only).
    left_for: f32,
    /// Where the player was last put; anywhere else means death or a
    /// teleport, which ends the drive.
    placed: [f32; 3],
    /// The look as last written, and how long the mouse has left it alone:
    /// after a moment the camera swings back behind the car.
    look_written: [i32; 3],
    look_idle: f32,
    /// A snowmobile: rides open and leans into turns.
    snowmobile: bool,
    /// Degrees of lean into the turn (snowmobiles).
    lean: f32,
}

/// Metres to IW4 units.
const M: f32 = 1.0 / 0.0254;
/// A snowmobile's most lean into a turn (degrees), and how quickly it gets
/// there (per second).
const LEAN_MAX: f32 = 16.0;
const LEAN_RATE: f32 = 6.0;
/// The seat on a snowmobile: back from the middle and up, as parts of its
/// half length and height.
const SEAT_BACK: f32 = 0.18;
const SEAT_UP: f32 = 0.62;
/// The soldier's hips above the feet standing (units).
const HIP_HEIGHT: f32 = 37.0;

#[derive(Default)]
struct Host {
    car: Option<Car>,
    /// Cars got out of while moving: they roll on until they stop.
    rolling: Vec<Car>,
    /// The rider's pose is set (a snowmobile): cleared on getting off.
    pose_set: bool,
    /// Use was already down last frame.
    use_was_held: bool,
}

/// IW4's player collision as the car's world, in metres.
struct Clip<'a>(&'a sim::PlayerClip);

impl Collide for Clip<'_> {
    fn sweep(&self, start: Vec3, end: Vec3, mins: Vec3, maxs: Vec3) -> Hit {
        let [start, end, mins, maxs] = [start, end, mins, maxs].map(|v| (v * UNITS).to_array());
        let trace = self.0.trace_exact(start, end, mins, maxs);
        Hit {
            fraction: trace.fraction,
            point: Vec3::from(trace.endpos) / UNITS,
            normal: Vec3::from(trace.normal),
            start_solid: trace.startsolid != 0 || trace.allsolid != 0,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    screen: Res<AppScreen>,
    local: Res<net::LocalPresentClient>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    mut look: ResMut<net::LookState>,
    keys: Res<ButtonInput<KeyCode>>,
    pad: Res<frame::NativeGamepadInput>,
    settings: Res<frame::GameSettings>,
    mut mode: ResMut<VehicleMode>,
    (skate, faith): (Res<frame::SkateMode>, Option<Res<frame::FaithMode>>),
    mut host: Local<Host>,
) {
    let riding = host.car.as_ref().is_some_and(|car| car.snowmobile);
    if host.pose_set && !riding {
        crate::set_external_body_pose(None);
        host.pose_set = false;
    }
    let Some(authority) = authority.as_deref_mut() else {
        host.car = None;
        host.rolling.clear();
        mode.rolling.clear();
        mode.active = false;
        mode.camera = None;
        return;
    };
    let id = local.0;
    let ps = authority.0.player(id).copied();
    let alive = ps.is_some_and(|p| p.pm_type == 0) && *screen == AppScreen::InGame;
    let other_mode = skate.active || faith.as_deref().is_some_and(|f| f.active);
    let use_was_held = std::mem::replace(&mut host.use_was_held, mode.use_held);
    let use_pressed = mode.use_held && !use_was_held;
    let toggle = std::mem::take(&mut mode.toggle_requested)
        || (!mode.input_blocked
            && (use_pressed || pad.just_pressed(frame::GAMEPAD_NORTH)));

    let dt = time.delta_secs().min(0.05);
    roll_on(&mut host.rolling, authority, id, dt);
    mode.rolling = host.rolling.iter().map(|car| (car.prop, (car.origin, car.angles))).collect();

    // Out: asked to, dead, moved elsewhere, or the car is gone.
    let gone = host.car.as_ref().is_some_and(|car| {
        !authority.0.sandbox_props().iter().any(|p| p.id == car.prop)
            || ps.is_none_or(|ps| distance(ps.origin, car.placed) > 64.0)
    });
    if host.car.is_some() && (toggle || !alive || gone) {
        let car = host.car.take().expect("checked");
        authority.0.spend_use(id);
        authority.0.set_external_motion(id, false);
        if alive && !gone {
            let clip = authority.0.player_clip_without_prop(id, Some(car.prop));
            let spot = exit_point(&car, &clip);
            diag::info!(
                World,
                "vehicle: out at {:?} (car at {:?})",
                spot.map(f32::round),
                car.origin.map(f32::round)
            );
            authority.0.set_origin(id, spot);
            authority.0.set_velocity(id, [0.0; 3]);
        }
        if !gone && !car.body.at_rest() {
            mode.rolling.push((car.prop, (car.origin, car.angles)));
            host.rolling.push(car);
        }
        mode.status = "Out of the vehicle".into();
        mode.speed_kmh = 0.0;
        diag::info!(World, "vehicle: out of prop {}", mode.prop.unwrap_or_default());
        mode.active = false;
        mode.rider_visible = false;
        mode.camera = None;
        mode.prop = None;
        mode.pose = None;
        if host.pose_set {
            crate::set_external_body_pose(None);
            host.pose_set = false;
        }
        return;
    }
    let Some(ps) = ps.filter(|_| alive && !other_mode) else {
        mode.active = false;
        mode.camera = None;
        return;
    };

    // In: the nearest vehicle in reach.
    if host.car.is_none() {
        if !toggle {
            mode.active = false;
            mode.camera = None;
            return;
        }
        let wanted = mode.handling_request.clone();
        let Some(car) = nearest_vehicle(authority, ps.origin, &mut host.rolling, wanted.as_deref())
        else {
            // Use does other things too: say nothing when no car is near.
            return;
        };
        diag::info!(
            World,
            "vehicle: in prop {} at {:?} ({})",
            car.prop,
            car.origin.map(f32::round),
            car.body.handling.id
        );
        mode.handling = car.body.handling.id.clone();
        mode.status = "Driving: W/S gas and brake, A/D steer, Space handbrake, Use get out".into();
        mode.rider_visible = car.snowmobile;
        // The camera starts behind the car.
        look.angles[1] = ((car.angles[1] - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
        look.angles[0] = ((12.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
        host.car = Some(car);
        authority.0.set_external_motion(id, true);
        authority.0.spend_use(id);
    }
    let Host { car, pose_set, .. } = &mut *host;
    let car = car.as_mut().expect("in a car");
    authority.0.holster(id);

    // Controls.
    let script = |name: &str| mode.script_keys.iter().any(|k| k == name);
    let free = !mode.input_blocked;
    let key = |k: KeyCode| free && keys.pressed(k);
    let stick = pad.move_axis;
    let throttle = (f32::from(u8::from(key(KeyCode::KeyW) || script("forward")))
        - f32::from(u8::from(key(KeyCode::KeyS) || script("back")))
        + if free { stick[1] } else { 0.0 })
    .clamp(-1.0, 1.0);
    let steer = (f32::from(u8::from(key(KeyCode::KeyA) || script("left")))
        - f32::from(u8::from(key(KeyCode::KeyD) || script("right")))
        - if free { stick[0] } else { 0.0 })
    .clamp(-1.0, 1.0);
    let handbrake =
        key(KeyCode::Space) || script("brake") || (free && pad.buttons & frame::GAMEPAD_SOUTH != 0);

    let clip = authority.0.player_clip_without_prop(id, Some(car.prop));
    car.step(Controls { throttle, steer, handbrake }, &Clip(&clip), dt);
    if car.snowmobile {
        // Lean into the turn, more with speed; upright in the air.
        let speed = (car.body.forward_speed().abs() / 12.0).min(1.0);
        let target = if car.body.wheels_down() > 0 { -steer * LEAN_MAX * speed } else { 0.0 };
        car.lean += (target - car.lean) * (1.0 - (-LEAN_RATE * dt).exp());
        car.angles[2] += car.lean;
    }
    authority
        .0
        .set_sandbox_prop_pose(car.prop, car.origin, car.angles);
    let seat = [
        car.origin[0],
        car.origin[1],
        car.origin[2] + car.height * 0.35,
    ];
    authority.0.set_origin(id, seat);
    authority.0.set_viewangles(id, [0.0, car.angles[1], 0.0]);
    authority.0.set_velocity(id, car.body.velocity());
    car.placed = seat;
    mode.rider_visible = car.snowmobile;
    if car.snowmobile {
        crate::set_external_body_pose(Some(rider_pose(id.0, car, time.elapsed_secs())));
        *pose_set = true;
    }
    let speed_kmh = car.body.forward_speed() * 3.6;
    let gear = match car.body.gear() {
        -1 => "R".to_owned(),
        g => g.to_string(),
    };
    mode.active = true;
    mode.prop = Some(car.prop);
    mode.pose = Some((car.origin, car.angles));
    mode.speed_kmh = speed_kmh;
    mode.status = format!(
        "{} gear {gear} at {:?} pitch {:.0} yaw {:.0} roll {:.0} wheels down {} sliding {}{}",
        car.body.handling.id,
        car.origin.map(f32::round),
        car.angles[0],
        car.angles[1],
        car.angles[2],
        car.body.wheels_down(),
        car.body.wheels_sliding(),
        if car.body.wheels_down() == 0 { " (in the air)" } else { "" }
    );

    // The chase camera: behind and above, where the mouse turns it, pulled
    // in where a wall is in the way. Left alone a moment while the car
    // moves, it swings back behind the car.
    if look.angles == car.look_written {
        car.look_idle += dt;
    } else {
        car.look_idle = 0.0;
    }
    let speed = car.body.forward_speed() * UNITS;
    if car.look_idle > FOLLOW_AFTER && speed.abs() > 60.0 {
        let current = look.angles[1] as f32 / ANGLE2SHORT + ps.delta_angles[1];
        let behind = car.angles[1];
        let diff = (behind - current + 540.0).rem_euclid(360.0) - 180.0;
        let k = (dt * FOLLOW_RATE * (speed.abs() / 400.0).min(1.0)).min(1.0);
        look.angles[1] = ((current + diff * k - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
    }
    car.look_written = look.angles;
    let view_yaw = look.angles[1] as f32 / ANGLE2SHORT + ps.delta_angles[1];
    let view_pitch = (look.angles[0] as f32 / ANGLE2SHORT + ps.delta_angles[0]).clamp(-30.0, 60.0);
    let (vsy, vcy) = view_yaw.to_radians().sin_cos();
    let (vsp, vcp) = view_pitch.to_radians().sin_cos();
    let forward = [vcp * vcy, vcp * vsy, -vsp];
    let pivot = [
        car.origin[0],
        car.origin[1],
        car.origin[2] + car.height + 24.0,
    ];
    let back = car.half_length * 2.6 + 90.0;
    let wanted = [0, 1, 2].map(|k| pivot[k] - forward[k] * back);
    let hit = clip.trace(pivot, wanted, [-6.0; 3], [6.0; 3]);
    let eye = if hit.fraction < 1.0 {
        hit.endpos
    } else {
        wanted
    };
    let top_speed = car.body.handling.top_speed_kmh / 3.6 * UNITS;
    let fov = hud_iw4::fov::cg_horizontal_to_vertical_fov_deg(settings.fov)
        + (speed.abs() / top_speed).min(1.2) * 8.0;
    mode.camera = Some((
        render_scene::transform_from_iw_view(render_scene::WorldCameraPose {
            origin: eye,
            angles: [view_pitch, view_yaw, 0.0],
        }),
        fov,
    ));
}

/// IW4 angles (pitch down, yaw left, roll right side down; degrees) as a
/// rotation in IW4's world (x forward, y left, z up).
fn iw_rotation(angles: [f32; 3]) -> Quat {
    let [pitch, yaw, roll] = angles.map(f32::to_radians);
    Quat::from_rotation_z(yaw) * Quat::from_rotation_y(pitch) * Quat::from_rotation_x(roll)
}

/// The driver seated on a snowmobile: hips on the seat leaning a little
/// forward with the machine, hands on the handlebars (elbows out), knees up
/// and feet on the running boards; a little bounce with the engine.
fn rider_pose(entity: u32, car: &Car, time: f32) -> crate::ExternalBodyPose {
    let rotation = iw_rotation(car.angles);
    let seat = Vec3::from_array(car.origin)
        + rotation * Vec3::new(-car.half_length * SEAT_BACK, 0.0, car.height * SEAT_UP);
    let tuck = Quat::from_rotation_y(12f32.to_radians());
    let body = rotation * tuck;
    let bounce = (time * 23.0).sin() * 0.4;
    let feet = seat - body * Vec3::new(0.0, 0.0, HIP_HEIGHT - bounce);
    let limb = |offset: Vec3, pole: Vec3| crate::ArmReach {
        wrist: Vec3::ZERO,
        offset: offset * M,
        relative: 1.0,
        pole,
        weight: 1.0,
    };
    // Off the shoulders (x forward, y left, z up), metres; then off the hips.
    let arm = |left: f32| limb(Vec3::new(0.46, left * 0.26, -0.3), Vec3::new(-0.2, left, -0.6));
    let leg = |left: f32| limb(Vec3::new(0.36, left * 0.2, -0.44), Vec3::new(1.0, left * 0.3, 0.7));
    crate::ExternalBodyPose {
        entity,
        placement: Transform::from_translation(feet).with_rotation(body),
        arms: [Some(arm(1.0)), Some(arm(-1.0))],
        legs: [Some(leg(1.0)), Some(leg(-1.0))],
        fists: [1.0, 1.0],
        hide_weapon: true,
        ..default()
    }
}

impl Car {
    /// One frame of physics, then where the prop goes.
    fn step(&mut self, controls: Controls, world: &impl Collide, dt: f32) {
        self.body.step(dt, controls, world);
        self.origin = self.body.origin();
        self.angles = self.body.angles();
    }
}

/// Cars got out of while moving roll on, handbrake on, until they stop (or
/// are got back into, or removed).
fn roll_on(rolling: &mut Vec<Car>, authority: &mut net::AuthorityWorld, id: sim::ClientId, dt: f32) {
    rolling.retain_mut(|car| {
        if !authority.0.sandbox_props().iter().any(|p| p.id == car.prop) {
            return false;
        }
        let clip = authority.0.player_clip_without_prop(id, Some(car.prop));
        let parked = Controls { handbrake: true, ..Default::default() };
        car.step(parked, &Clip(&clip), dt);
        authority
            .0
            .set_sandbox_prop_pose(car.prop, car.origin, car.angles);
        car.left_for += dt;
        !car.body.at_rest() && car.left_for < ROLL_ON
    });
}

/// The vehicle prop nearest the player and within [`REACH`] of its side:
/// one still rolling carries on as it was, else it is tuned (`wanted`, or its
/// handling.cfg match) and set on its wheels where it stands.
fn nearest_vehicle(
    authority: &net::AuthorityWorld,
    at: [f32; 3],
    rolling: &mut Vec<Car>,
    wanted: Option<&str>,
) -> Option<Car> {
    let content = authority.0.content();
    let defs = content.sandbox_prop_defs();
    let (_, prop, def, scale) = authority
        .0
        .sandbox_props()
        .iter()
        .filter_map(|prop| {
            let def = defs.get(usize::from(prop.def))?;
            if !assets::sandbox::drivable_vehicle(&def.name) {
                return None;
            }
            let scale = sim::SANDBOX_PROP_SCALES
                .get(usize::from(prop.scale))
                .copied()
                .unwrap_or(1.0);
            let half_length = (def.maxs[0] - def.mins[0]) * 0.5 * scale;
            let half_width = (def.maxs[1] - def.mins[1]) * 0.5 * scale;
            let height = (def.maxs[2] - def.mins[2]) * scale;
            // A whole vehicle, not a wheel or a door of one.
            if half_length.max(half_width) < 40.0 {
                return None;
            }
            let gap = distance([at[0], at[1], 0.0], [prop.origin[0], prop.origin[1], 0.0])
                - half_length.max(half_width);
            (gap <= REACH && (at[2] - prop.origin[2]).abs() < height + 72.0)
                .then_some((gap, *prop, def, scale))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    if let Some(index) = rolling.iter().position(|car| car.prop == prop.id)
        && wanted.is_none_or(|id| id.eq_ignore_ascii_case(&rolling[index].body.handling.id))
    {
        let mut car = rolling.swap_remove(index);
        car.placed = at;
        car.left_for = 0.0;
        return Some(car);
    }
    rolling.retain(|car| car.prop != prop.id);
    let mins = def.mins.map(|v| v * scale);
    let maxs = def.maxs.map(|v| v * scale);
    let size = [0, 1, 2].map(|k| (maxs[k] - mins[k]) / UNITS);
    let (handling, note) = handling::for_car(&def.name, wanted, size);
    let snowmobile = handling::is_snowmobile(&def.name);
    diag::info!(World, "vehicle: {note}");
    let angles = [prop.pitch, prop.yaw, prop.roll];
    let body = Body::new(handling, prop.origin, angles, mins, maxs);
    Some(Car {
        prop: prop.id,
        origin: prop.origin,
        angles,
        body,
        half_length: ((maxs[0] - mins[0]) * 0.5).max(16.0),
        half_width: ((maxs[1] - mins[1]) * 0.5).max(16.0),
        height: (maxs[2] - mins[2]).max(24.0),
        left_for: 0.0,
        placed: at,
        look_written: [0; 3],
        look_idle: 0.0,
        snowmobile,
        lean: 0.0,
    })
}

/// Where the driver steps out: beside the driver's door (left), else the
/// other side, else on the roof.
fn exit_point(car: &Car, clip: &sim::PlayerClip) -> [f32; 3] {
    let (sy, cy) = car.angles[1].to_radians().sin_cos();
    let (mins, maxs) = ([-16.0, -16.0, 0.0], [16.0, 16.0, 72.0]);
    for side in [1.0, -1.0] {
        let out = car.half_width + 32.0;
        let spot = [
            car.origin[0] - sy * out * side,
            car.origin[1] + cy * out * side,
            car.origin[2] + 4.0,
        ];
        let trace = clip.trace(spot, spot, mins, maxs);
        if trace.startsolid == 0 && trace.allsolid == 0 {
            return spot;
        }
    }
    [
        car.origin[0],
        car.origin[1],
        car.origin[2] + car.height + 8.0,
    ]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

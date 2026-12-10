//! A car as a weighted rigid body on four suspension wheels.
//!
//! The body has the car's mass, an inertia from its size and a centre of
//! mass set low in it (moved by the handling's offset). Each wheel is a
//! spring and damper along the body's down axis, ending at a ray to the
//! ground; its tyre pushes along and across the ground, up to its grip (the
//! load on it times the traction), and keeps less once it slides. The engine
//! pulls through the driven wheels and an automatic gearbox; the brakes and
//! the handbrake (rear wheels locked) slow it.
//!
//! The ground under the wheels and the corners of the body are traced once a
//! frame and stepped as planes at 240 Hz in between. Walls are swept boxes
//! along the car, as the arcade car had: the car stops at them and bounces
//! off with a turn from where it hit.
//!
//! Everything here is metres, seconds and kilograms; IW4's units are inches.

use super::handling::{Drive, Engine, Handling};
use bevy::math::{EulerRot, Quat, Vec3};

/// IW4 units per metre.
pub const UNITS: f32 = 39.37;
/// IW4's 800 units/s², about twice Earth's: the world is built for it.
const GRAVITY: f32 = 800.0 / UNITS;
/// Tyre grip at traction 1.0, per newton of load.
const BASE_GRIP: f32 = 0.7;
/// The slip angle at which a tyre gives all its grip (radians).
const PEAK_SLIP: f32 = 0.14;
/// handling.cfg's engine acceleration to m/s².
const ENGINE_SCALE: f32 = 0.22;
/// A locked rear wheel on the handbrake keeps this much of its sliding grip.
const HANDBRAKE_GRIP: f32 = 0.7;
/// Power cut while changing up.
const SHIFT_TIME: f32 = 0.12;
const SUBSTEP: f32 = 1.0 / 240.0;
/// Rolling resistance (m/s²), and a little more per m/s.
const ROLLING: f32 = 0.35;
const ROLLING_PER_SPEED: f32 = 0.012;
/// Anti-roll bar stiffness, as a share of a spring's at rest.
const ANTI_ROLL: f32 = 0.6;
/// Bump stop past full compression (times the static load, per metre).
const BUMP: f32 = 40.0;
/// The deepest a wheel or a corner counts as sunk in (metres): a car put
/// inside a wall is eased out, not fired out.
const MAX_DEPTH: f32 = 0.1;
/// The body's corners on the ground or a wall: stiffness and damping (per
/// kilogram), sliding friction.
const BODY_STIFFNESS: f32 = 1500.0;
const BODY_DAMPING: f32 = 30.0;
const BODY_FRICTION: f32 = 0.5;
/// Walls: how much a hit bounces back, and the rub along them.
const WALL_BOUNCE: f32 = 0.2;
const WALL_FRICTION: f32 = 0.25;
/// A wall swept into with a normal this upright is ground: the wheels have it.
const FLOOR: f32 = 0.7;
/// Spin lost per second (air and the tyres' scrub not modelled).
const ANGULAR_DAMPING: f32 = 0.4;
/// Half size of the box traced for wheel and corner rays (1 unit).
const RAY: f32 = 1.0 / UNITS;
/// Upside down and still this long: put back on its wheels.
const RIGHT_AFTER: f32 = 2.5;

/// Gas (positive) or brake/reverse (negative), steering (positive left),
/// and the handbrake.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub throttle: f32,
    pub steer: f32,
    pub handbrake: bool,
}

/// A box moved through the world: how far it got, where it stopped (its
/// centre), the surface it hit.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub fraction: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub start_solid: bool,
}

/// The world the car drives in: box sweeps, in metres.
pub trait Collide {
    fn sweep(&self, start: Vec3, end: Vec3, mins: Vec3, maxs: Vec3) -> Hit;
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    point: Vec3,
    normal: Vec3,
}

#[derive(Clone, Debug)]
struct Wheel {
    /// Top of the spring, from the centre of mass in the car's frame.
    mount: Vec3,
    front: bool,
    /// The share of the engine's pull (0: not driven).
    drive: f32,
    /// The share of the brakes.
    brake: f32,
    /// Grip per newton of load.
    grip: f32,
    /// Spring length free, and compressed at rest.
    travel: f32,
    rest: f32,
    /// Its share of the car's weight at rest (N), the spring's curve
    /// (load × (compression / rest) ^ power) and damping (N per m/s).
    load: f32,
    power: f32,
    damping: f32,
    /// The ground under it this frame.
    plane: Option<Plane>,
    /// This step: on the ground, how far the spring is compressed and how
    /// long it is, sliding.
    on_ground: bool,
    compression: f32,
    length: f32,
    sliding: bool,
}

/// A car: its tuning, its shape and how it is moving.
pub struct Body {
    pub handling: Handling,
    mass: f32,
    /// The inertia's inverse about the car's own axes.
    inv_inertia: Vec3,
    /// The centre of mass from the prop's origin, in the car's frame.
    com: Vec3,
    com_height: f32,
    wheels: [Wheel; 4],
    anti_roll: [f32; 2],
    /// Body corners (from the centre of mass), and the surface near each.
    points: Vec<Vec3>,
    point_planes: Vec<Option<Plane>>,
    /// Wall boxes along the car (from the centre of mass) and their extent.
    probes: [Vec3; 3],
    probe_mins: Vec3,
    probe_maxs: Vec3,
    probe_radius: f32,
    /// Air drag (N per (m/s)²).
    drag: f32,
    // Moving: the centre of mass (world), the turn, velocity and spin.
    pos: Vec3,
    rot: Quat,
    vel: Vec3,
    spin: Vec3,
    /// -1 reverse, else 1..=gears.
    gear: i8,
    shift_left: f32,
    /// Steering as turned so far (-1..1): the wheel takes a moment.
    steer: f32,
    upside_down_for: f32,
}

impl Body {
    /// A car at a prop's pose (IW4 units and angles), the prop's bounds as
    /// its body.
    pub fn new(handling: Handling, origin: [f32; 3], angles: [f32; 3], mins: [f32; 3], maxs: [f32; 3]) -> Self {
        let mins = Vec3::from(mins) / UNITS;
        let maxs = Vec3::from(maxs) / UNITS;
        let size = (maxs - mins).max(Vec3::new(1.0, 0.8, 0.8));
        let centre = (mins + maxs) * 0.5;
        let (length, width, height) = (size.x, size.y, size.z);
        let h = &handling;
        let axle = 0.31 * length;
        let track = 0.42 * width;
        let (front_x, rear_x) = (centre.x + axle, centre.x - axle);
        // Low in the body, moved by the handling, and never so high it tips
        // over before it slides.
        let com_height =
            (0.33 * height + h.centre_of_mass[2]).clamp(0.15 * height, (0.5 * height).min(track / 1.25));
        let com = Vec3::new(
            centre.x + h.centre_of_mass[1].clamp(-0.25 * length, 0.25 * length),
            centre.y - h.centre_of_mass[0].clamp(-0.2 * width, 0.2 * width),
            mins.z + com_height,
        );
        let mass = h.mass;
        let front_share = ((com.x - rear_x) / (front_x - rear_x)).clamp(0.2, 0.8);
        let weight = mass * GRAVITY;
        let upper = h.suspension_upper.min(0.3 * height);
        let rest = -h.suspension_lower;
        let damping_ratio = (h.suspension_damping * 5.0).clamp(0.2, 1.0);
        let driven = |front: bool| match h.drive {
            Drive::Front => front,
            Drive::Rear => !front,
            Drive::All => true,
        };
        let drive_count = [true, false].iter().filter(|&&f| driven(f)).count() as f32 * 2.0;
        let wheels = [(true, 1.0), (true, -1.0), (false, 1.0), (false, -1.0)].map(|(front, side)| {
            let axle_share = if front { front_share } else { 1.0 - front_share };
            let load = weight * axle_share * 0.5;
            let bias = if front { h.suspension_bias } else { 1.0 - h.suspension_bias };
            let power = (h.suspension_force / 1.6 * bias * 2.0).clamp(0.5, 2.2);
            let stiffness = power * load / rest;
            let mount = Vec3::new(
                if front { front_x } else { rear_x },
                centre.y + side * track,
                mins.z + upper,
            ) - com;
            Wheel {
                mount,
                front,
                drive: if driven(front) { 1.0 / drive_count } else { 0.0 },
                brake: if front { h.brake_bias } else { 1.0 - h.brake_bias } * 0.5,
                grip: BASE_GRIP
                    * h.traction
                    * 2.0
                    * if front { h.traction_bias } else { 1.0 - h.traction_bias },
                travel: upper + rest,
                rest,
                load,
                power,
                damping: damping_ratio * 2.0 * (stiffness * load / GRAVITY).sqrt(),
                plane: None,
                on_ground: false,
                compression: 0.0,
                length: upper + rest,
                sliding: false,
            }
        });
        let anti_roll = [0, 2].map(|i: usize| ANTI_ROLL * wheels[i].power * wheels[i].load / rest);
        let inertia = Vec3::new(
            width * width + height * height,
            length * length + height * height,
            length * length + width * width,
        ) * (mass / 12.0);

        let mut points = Vec::new();
        for x in [mins.x + 0.03 * length, maxs.x - 0.03 * length] {
            for y in [mins.y + 0.04 * width, maxs.y - 0.04 * width] {
                for z in [mins.z + 0.22 * height, mins.z + 0.95 * height] {
                    points.push(Vec3::new(x, y, z) - com);
                }
            }
            // The middle of each bumper.
            points.push(Vec3::new(x, centre.y, mins.z + 0.45 * height) - com);
        }
        let probe_radius = (0.45 * width).min(0.45 * length);
        let bottom = mins.z + (0.3 * height).max(0.45).min(0.6 * height);
        let top = maxs.z - 0.03;
        let mid = (bottom + top) * 0.5;
        let probes = [maxs.x - probe_radius, centre.x, mins.x + probe_radius]
            .map(|x| Vec3::new(x, centre.y, mid) - com);
        let accel = h.engine_accel * ENGINE_SCALE;
        let top_speed = h.top_speed_kmh / 3.6;
        let rot = Quat::from_euler(
            EulerRot::ZYX,
            angles[1].to_radians(),
            angles[0].to_radians(),
            angles[2].to_radians(),
        );
        let pos = Vec3::from(origin) / UNITS + rot * com;
        let point_count = points.len();
        Self {
            mass,
            inv_inertia: inertia.recip(),
            com,
            com_height,
            wheels,
            anti_roll,
            points,
            point_planes: vec![None; point_count],
            probes,
            probe_mins: Vec3::new(-probe_radius, -probe_radius, bottom - mid),
            probe_maxs: Vec3::new(probe_radius, probe_radius, top - mid),
            probe_radius,
            drag: mass * 0.2 * accel / (top_speed * top_speed),
            pos,
            rot,
            vel: Vec3::ZERO,
            spin: Vec3::ZERO,
            gear: 1,
            shift_left: 0.0,
            steer: 0.0,
            upside_down_for: 0.0,
            handling,
        }
    }

    /// Where the prop goes: its origin (IW4 units).
    pub fn origin(&self) -> [f32; 3] {
        ((self.pos - self.rot * self.com) * UNITS).into()
    }

    /// The prop's IW4 angles: pitch (nose down), yaw, roll (right side down).
    pub fn angles(&self) -> [f32; 3] {
        let (yaw, pitch, roll) = self.rot.to_euler(EulerRot::ZYX);
        [pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()]
    }

    /// Velocity in IW4 units/s.
    pub fn velocity(&self) -> [f32; 3] {
        (self.vel * UNITS).into()
    }

    /// Speed along the car (m/s; negative reversing).
    pub fn forward_speed(&self) -> f32 {
        self.vel.dot(self.rot * Vec3::X)
    }

    /// The gear: -1 reverse, else 1 up.
    pub fn gear(&self) -> i8 {
        self.gear
    }

    pub fn wheels_down(&self) -> usize {
        self.wheels.iter().filter(|w| w.on_ground).count()
    }

    pub fn wheels_sliding(&self) -> usize {
        self.wheels.iter().filter(|w| w.on_ground && w.sliding).count()
    }

    /// Settled: still, on the ground, for a car nobody drives any more.
    pub fn at_rest(&self) -> bool {
        self.vel.length() < 0.15 && self.spin.length() < 0.1 && self.wheels_down() > 0
    }

    /// One frame.
    pub fn step(&mut self, dt: f32, controls: Controls, world: &impl Collide) {
        if dt <= 0.0 {
            return;
        }
        let (old_pos, old_rot) = (self.pos, self.rot);
        self.find_ground(world);
        let speed = self.forward_speed();
        // The wheel turns over a quarter of a second, back faster, and less
        // the faster the car goes.
        let target = controls.steer.clamp(-1.0, 1.0);
        let rate = if target == 0.0 || target * self.steer < 0.0 { 6.0 } else { 3.5 };
        self.steer += (target - self.steer).clamp(-rate * dt, rate * dt);
        let steer_angle =
            self.steer * self.handling.steering_lock.to_radians() / (1.0 + speed.abs() / 15.0);
        let (drive, brake) = self.engine(controls.throttle, speed, dt);
        let steps = (dt / SUBSTEP).ceil().clamp(1.0, 16.0);
        let h = dt / steps;
        for _ in 0..steps as usize {
            self.substep(h, steer_angle, drive, brake, controls);
        }
        self.hit_walls(old_pos, old_rot, world);
        self.right_if_overturned(dt);
    }

    /// The engine's pull along the car (N) and how hard the brakes are on.
    fn engine(&mut self, throttle: f32, speed: f32, dt: f32) -> (f32, f32) {
        let h = &self.handling;
        let top = h.top_speed_kmh / 3.6;
        let gears = h.gears.max(1);
        let accel = h.engine_accel * ENGINE_SCALE;
        self.shift_left = (self.shift_left - dt).max(0.0);
        // W while rolling back brakes, then drives; S the other way round.
        let (gas, brake, reverse) = if throttle > 0.05 {
            if speed < -1.0 { (0.0, throttle, false) } else { (throttle, 0.0, false) }
        } else if throttle < -0.05 {
            if speed > 1.0 { (0.0, -throttle, false) } else { (-throttle, 0.0, true) }
        } else {
            (0.0, 0.0, false)
        };
        let gear_top = |gear: i8| top * f32::from(gear) / f32::from(gears);
        if reverse {
            self.gear = -1;
        } else if self.gear < 1 {
            self.gear = 1;
        } else if self.gear < gears as i8 && speed > 0.97 * gear_top(self.gear) {
            self.gear += 1;
            self.shift_left = SHIFT_TIME;
        } else if self.gear > 1 && speed < 0.8 * gear_top(self.gear - 1) {
            self.gear -= 1;
        }
        if gas == 0.0 || self.shift_left > 0.0 {
            return (0.0, brake);
        }
        if reverse {
            let top_reverse = (top * 0.3).min(14.0);
            let limiter = ((top_reverse + speed) / (0.1 * top_reverse)).clamp(0.0, 1.0);
            return (-self.mass * accel * 0.8 * gas * limiter, brake);
        }
        let x = (speed.max(0.0) / gear_top(self.gear)).clamp(0.0, 1.0);
        let torque = match h.engine {
            Engine::Petrol => 1.0 - 0.3 * x * x,
            Engine::Diesel => 1.15 - 0.5 * x,
            Engine::Electric => 1.0,
        };
        // Low gears pull harder.
        let ratio = if gears > 1 {
            1.35 - 0.7 * f32::from(self.gear - 1) / f32::from(gears - 1)
        } else {
            1.0
        };
        let limiter = ((top - speed) / (0.04 * top)).clamp(0.0, 1.0);
        (self.mass * accel * ratio * torque * gas * limiter, brake)
    }

    /// The ground under each wheel and anything at the body's corners, for
    /// this frame's steps.
    fn find_ground(&mut self, world: &impl Collide) {
        let up = self.rot * Vec3::Z;
        let ray = (Vec3::splat(-RAY), Vec3::splat(RAY));
        for w in &mut self.wheels {
            let mount = self.pos + self.rot * w.mount;
            let hit = world.sweep(mount + up * 0.3, mount - up * (w.travel + 0.35), ray.0, ray.1);
            w.plane = (!hit.start_solid && hit.fraction < 1.0 && hit.normal.dot(up) > 0.3).then(|| Plane {
                point: hit.point - hit.normal * RAY,
                normal: hit.normal,
            });
        }
        for (point, plane) in self.points.iter().zip(&mut self.point_planes) {
            let offset = self.rot * *point;
            let end = self.pos + offset + offset.normalize_or_zero() * 0.12;
            let hit = world.sweep(self.pos, end, ray.0, ray.1);
            *plane = (!hit.start_solid && hit.fraction < 1.0).then(|| Plane {
                point: hit.point - hit.normal * RAY,
                normal: hit.normal,
            });
        }
    }

    fn substep(&mut self, h: f32, steer_angle: f32, drive: f32, brake: f32, controls: Controls) {
        let rot = self.rot;
        let (forward, left, up) = (rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z);
        let quarter = self.mass * 0.25;
        let mut force = Vec3::new(0.0, 0.0, -GRAVITY * self.mass);
        let mut torque = Vec3::ZERO;

        // Springs: how far each is pushed in.
        for w in &mut self.wheels {
            w.on_ground = false;
            let Some(plane) = w.plane else { continue };
            let cos = up.dot(plane.normal);
            if cos < 0.3 {
                continue;
            }
            let mount = self.pos + rot * w.mount;
            w.length = (mount - plane.point).dot(plane.normal) / cos;
            w.compression = w.travel - w.length;
            w.on_ground = w.compression > 0.0;
        }
        let mut spring = [0.0f32; 4];
        for (i, w) in self.wheels.iter().enumerate() {
            let Some(plane) = w.plane.filter(|_| w.on_ground) else { continue };
            let contact = self.pos + rot * w.mount - up * w.length;
            let v = self.vel + self.spin.cross(contact - self.pos);
            let closing = -v.dot(plane.normal);
            let pushed_in = w.compression.min(w.travel + MAX_DEPTH);
            let mut f = w.load * (pushed_in / w.rest).powf(w.power) + w.damping * closing;
            if w.length < 0.0 {
                f += w.load * BUMP * (-w.length).min(MAX_DEPTH) + w.damping * closing.max(0.0);
            }
            spring[i] = f;
        }
        for (axle, (a, b)) in [(0usize, 1usize), (2, 3)].into_iter().enumerate() {
            if self.wheels[a].on_ground && self.wheels[b].on_ground {
                let lean = (self.wheels[a].compression - self.wheels[b].compression) * self.anti_roll[axle];
                spring[a] += lean;
                spring[b] -= lean;
            }
        }

        // Tyres.
        let abs = self.handling.abs;
        let loss = self.handling.traction_loss;
        let full_brake = brake * self.mass * self.handling.brake_decel;
        let coasting = controls.throttle == 0.0;
        for (i, w) in self.wheels.iter_mut().enumerate() {
            let Some(plane) = w.plane.filter(|_| w.on_ground) else {
                w.sliding = false;
                continue;
            };
            let n = plane.normal;
            let load = spring[i].max(0.0);
            let contact = self.pos + rot * w.mount - up * w.length;
            let r = contact - self.pos;
            force += n * load;
            torque += r.cross(n * load);

            let heading = if w.front {
                forward * steer_angle.cos() + left * steer_angle.sin()
            } else {
                forward
            };
            let along = (heading - n * heading.dot(n)).normalize_or_zero();
            if along == Vec3::ZERO {
                continue;
            }
            let side = n.cross(along);
            let v = self.vel + self.spin.cross(r);
            let (vf, vs) = (v.dot(along), v.dot(side));
            let grip = w.grip * load;
            // The force that would stop this corner of the car in one step.
            let stop = |speed: f32| -speed * quarter / h;
            let wheel_brake = full_brake * w.brake;
            let handbrake = controls.handbrake && !w.front;
            let locked = handbrake || (!abs && wheel_brake > grip * 1.05);
            let (long, lat) = if locked {
                // Sliding on locked wheels: friction against the slide.
                let slide = along * vf + side * vs;
                let kinetic = grip * loss * if handbrake { HANDBRAKE_GRIP } else { 1.0 };
                let speed = slide.length();
                w.sliding = speed > 0.3;
                let f = if w.sliding {
                    -slide / speed * kinetic
                } else {
                    (slide * (-quarter / h)).clamp_length_max(kinetic)
                };
                (f.dot(along), f.dot(side))
            } else {
                let braking = if abs { wheel_brake.min(grip * 0.95) } else { wheel_brake };
                let mut long = drive * w.drive + stop(vf).clamp(-braking, braking);
                if drive == 0.0 && brake == 0.0 {
                    let rolling = quarter * (ROLLING + ROLLING_PER_SPEED * vf.abs());
                    long += stop(vf).clamp(-rolling, rolling);
                    // Parked: held where it stands, even on a slope.
                    if coasting && vf.abs() < 0.4 {
                        long = stop(vf).clamp(-grip, grip);
                    }
                }
                let slip = vs.atan2(vf.abs().max(2.0));
                let lat = -grip * slip / PEAK_SLIP;
                // Past its grip a tyre slides, and a sliding tyre grips less.
                let demand = long.hypot(lat);
                let over = ((demand / grip.max(1e-3) - 1.0) * 2.0).clamp(0.0, 1.0);
                let limit = grip * (1.0 + (loss - 1.0) * over);
                let k = if demand > limit { limit / demand } else { 1.0 };
                w.sliding = demand > grip;
                (long * k, lat * k)
            };
            let tyre = along * long + side * lat;
            force += tyre;
            torque += r.cross(tyre);
        }
        if brake > 0.0 && self.wheels.iter().any(|w| w.on_ground) {
            // Anti-dive holds the nose up a little under braking.
            torque -= left * (self.handling.anti_dive * full_brake * self.com_height);
        }

        // The body on the ground (on its roof, its side, a bad landing).
        for (point, plane) in self.points.iter().zip(&self.point_planes) {
            let Some(plane) = plane else { continue };
            let at = self.pos + rot * *point;
            let depth = (plane.point - at).dot(plane.normal);
            if depth <= 0.0 {
                continue;
            }
            let r = at - self.pos;
            let v = self.vel + self.spin.cross(r);
            let vn = v.dot(plane.normal);
            let push = (self.mass * (BODY_STIFFNESS * depth.min(MAX_DEPTH) - BODY_DAMPING * vn)).max(0.0);
            let slide = v - plane.normal * vn;
            let rub = if slide.length() > 1e-3 {
                -slide.normalize() * (BODY_FRICTION * push).min(slide.length() * quarter / h)
            } else {
                Vec3::ZERO
            };
            let f = plane.normal * push + rub;
            force += f;
            torque += r.cross(f);
        }

        force -= self.vel * self.vel.length() * self.drag;
        self.vel += force / self.mass * h;
        self.spin += self.world_inv_inertia(torque) * h;
        self.spin *= 1.0 - (ANGULAR_DAMPING * h).min(1.0);
        self.pos += self.vel * h;
        self.rot = (Quat::from_scaled_axis(self.spin * h) * self.rot).normalize();
    }

    fn world_inv_inertia(&self, v: Vec3) -> Vec3 {
        self.rot * ((self.rot.inverse() * v) * self.inv_inertia)
    }

    /// Walls: the frame's move swept as boxes along the car, stopping and
    /// sliding at what they hit, which pushes the car back and turns it.
    fn hit_walls(&mut self, old_pos: Vec3, old_rot: Quat, world: &impl Collide) {
        let (mins, maxs) = (self.probe_mins, self.probe_maxs);
        let solid = |pos: Vec3, rot: Quat| {
            self.probes.iter().any(|probe| {
                let at = pos + rot * *probe;
                world.sweep(at, at, mins, maxs).start_solid
            })
        };
        // Turned into a wall: the turn is undone and bounces back a little.
        if solid(old_pos, self.rot) && !solid(old_pos, old_rot) {
            self.rot = old_rot;
            self.spin *= -0.2;
        }
        let mut delta = self.pos - old_pos;
        self.pos = old_pos;
        for _ in 0..3 {
            if delta.length_squared() < 1e-10 {
                break;
            }
            let nearest = self
                .probes
                .iter()
                .map(|probe| {
                    let at = self.pos + self.rot * *probe;
                    (at, world.sweep(at, at + delta, mins, maxs))
                })
                // Started inside something (spawned in it): drives out freely.
                .filter(|(_, hit)| !hit.start_solid && hit.fraction < 1.0 && hit.normal.z < FLOOR)
                .min_by(|a, b| a.1.fraction.total_cmp(&b.1.fraction));
            let Some((at, hit)) = nearest else {
                self.pos += delta;
                break;
            };
            self.pos += delta * hit.fraction;
            let n = hit.normal;
            let flat = Vec3::new(n.x, n.y, 0.0).normalize_or_zero();
            self.impulse(at + delta * hit.fraction - flat * self.probe_radius, n);
            let rest = delta * (1.0 - hit.fraction);
            delta = rest - n * rest.dot(n);
        }
        // Whatever the springs and corners missed (spawned into another car,
        // say), the centre of the car never goes through a floor or a wall.
        let ray = (Vec3::splat(-RAY), Vec3::splat(RAY));
        let hit = world.sweep(old_pos, self.pos, ray.0, ray.1);
        if !hit.start_solid && hit.fraction < 1.0 {
            self.pos = hit.point + hit.normal * RAY;
            let into = self.vel.dot(hit.normal);
            if into < 0.0 {
                self.vel -= hit.normal * into;
            }
        }
    }

    /// A hit at `at` against a surface facing `n`.
    fn impulse(&mut self, at: Vec3, n: Vec3) {
        let r = at - self.pos;
        let v = self.vel + self.spin.cross(r);
        let vn = v.dot(n);
        if vn >= 0.0 {
            return;
        }
        let reach = |dir: Vec3| 1.0 / self.mass + dir.dot(self.world_inv_inertia(r.cross(dir)).cross(r));
        let j = -(1.0 + WALL_BOUNCE) * vn / reach(n);
        let slide = v - n * vn;
        let t = slide.normalize_or_zero();
        let jt = if t == Vec3::ZERO { 0.0 } else { (slide.length() / reach(t)).min(WALL_FRICTION * j) };
        let p = n * j - t * jt;
        self.vel += p / self.mass;
        self.spin += self.world_inv_inertia(r.cross(p));
    }

    /// On its roof or side, or hung up on something off its wheels, and
    /// stopped: back on its wheels after a moment.
    fn right_if_overturned(&mut self, dt: f32) {
        let up = self.rot * Vec3::Z;
        let stuck = up.z < 0.3 || self.wheels_down() == 0;
        if stuck && self.vel.length() < 1.5 && self.spin.length() < 1.0 {
            self.upside_down_for += dt;
        } else {
            self.upside_down_for = 0.0;
        }
        if self.upside_down_for > RIGHT_AFTER {
            let (yaw, _, _) = self.rot.to_euler(EulerRot::ZYX);
            self.rot = Quat::from_rotation_z(yaw);
            self.pos.z += self.com.length() + 0.5;
            self.vel = Vec3::ZERO;
            self.spin = Vec3::ZERO;
            self.upside_down_for = 0.0;
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat ground at z = 0, and a wall at x = `wall` if any.
    struct Ground {
        wall: Option<f32>,
    }

    impl Collide for Ground {
        fn sweep(&self, start: Vec3, end: Vec3, mins: Vec3, maxs: Vec3) -> Hit {
            let inside = |p: Vec3| p.z + mins.z < 0.0 || self.wall.is_some_and(|x| p.x + maxs.x > x);
            if inside(start) {
                return Hit { fraction: 0.0, point: start, normal: Vec3::Z, start_solid: true };
            }
            let mut best = (1.0f32, Vec3::Z);
            let d = end - start;
            if d.z < 0.0 {
                let t = (start.z + mins.z) / -d.z;
                if t < best.0 {
                    best = (t, Vec3::Z);
                }
            }
            if let Some(x) = self.wall
                && d.x > 0.0
            {
                let t = (x - (start.x + maxs.x)) / d.x;
                if t < best.0 {
                    best = (t, Vec3::NEG_X);
                }
            }
            let fraction = best.0.clamp(0.0, 1.0);
            Hit { fraction, point: start + d * fraction, normal: best.1, start_solid: false }
        }
    }

    fn car(handling: Handling) -> Body {
        // A Suburban-sized box: 200 × 80 × 75 units.
        Body::new(handling, [0.0; 3], [0.0; 3], [-100.0, -40.0, 0.0], [100.0, 40.0, 75.0])
    }

    fn run(body: &mut Body, world: &Ground, seconds: f32, controls: Controls) {
        for _ in 0..(seconds * 60.0) as usize {
            body.step(1.0 / 60.0, controls, world);
        }
    }

    #[test]
    fn settles_on_its_wheels() {
        let world = Ground { wall: None };
        let mut body = car(Handling::plain([5.0, 2.0, 1.9]));
        run(&mut body, &world, 3.0, Controls::default());
        let origin = body.origin();
        assert!(origin[2].abs() < 2.0, "rests at its modelled height, got {origin:?}");
        assert!(body.angles()[0].abs() < 1.0 && body.angles()[2].abs() < 1.0);
        assert_eq!(body.wheels_down(), 4);
        assert!(body.at_rest());
    }

    #[test]
    fn accelerates_shifts_and_reaches_top_speed() {
        let world = Ground { wall: None };
        let handling = Handling::plain([5.0, 2.0, 1.9]);
        let top = handling.top_speed_kmh / 3.6;
        let mut body = car(handling);
        let gas = Controls { throttle: 1.0, ..Default::default() };
        run(&mut body, &world, 4.0, gas);
        assert!(body.forward_speed() > 12.0, "quick off the line: {}", body.forward_speed());
        assert!(body.gear() > 1);
        run(&mut body, &world, 40.0, gas);
        let speed = body.forward_speed();
        assert!(speed > top * 0.85 && speed < top * 1.03, "{speed} vs top {top}");
    }

    #[test]
    fn steers_left_and_handbrake_swings_the_tail() {
        let world = Ground { wall: None };
        let mut body = car(Handling::plain([5.0, 2.0, 1.9]));
        run(&mut body, &world, 4.0, Controls { throttle: 1.0, ..Default::default() });
        let yaw0 = body.angles()[1];
        run(&mut body, &world, 0.5, Controls { throttle: 1.0, steer: 1.0, handbrake: false });
        let turned = (body.angles()[1] - yaw0).rem_euclid(360.0);
        assert!(turned > 3.0 && turned < 180.0, "turned left {turned}");
        // Handbrake turn: the car rotates past where it is going.
        run(&mut body, &world, 0.8, Controls { throttle: 0.0, steer: 1.0, handbrake: true });
        let v = body.vel.normalize_or_zero();
        let facing = body.rot * Vec3::X;
        let drift = v.cross(facing).z.asin().to_degrees().abs();
        assert!(drift > 10.0, "slides sideways: {drift}°");
    }

    #[test]
    fn brakes_to_a_stop_and_reverses() {
        let world = Ground { wall: None };
        let mut body = car(Handling::plain([5.0, 2.0, 1.9]));
        run(&mut body, &world, 3.0, Controls { throttle: 1.0, ..Default::default() });
        run(&mut body, &world, 4.0, Controls { throttle: -1.0, ..Default::default() });
        assert!(body.forward_speed() < -1.0, "backing up: {}", body.forward_speed());
        assert_eq!(body.gear(), -1);
    }

    #[test]
    fn put_inside_a_wall_is_eased_out() {
        // The nose 1.5 m into a wall.
        let world = Ground { wall: Some(1.0) };
        let mut body = car(Handling::plain([5.0, 2.0, 1.9]));
        let mut fastest = 0.0f32;
        for _ in 0..180 {
            body.step(1.0 / 60.0, Controls::default(), &world);
            fastest = fastest.max(body.vel.length());
        }
        assert!(fastest < 8.0, "pushed out at {fastest} m/s");
        assert!(body.origin()[2].abs() < 40.0, "stays on the ground: {:?}", body.origin());
    }

    #[test]
    fn stops_at_a_wall() {
        let world = Ground { wall: Some(12.0) };
        let mut body = car(Handling::plain([5.0, 2.0, 1.9]));
        run(&mut body, &world, 5.0, Controls { throttle: 1.0, ..Default::default() });
        let nose = body.origin()[0] / UNITS + 100.0 / UNITS;
        assert!(nose < 12.2, "nose at {nose}");
        assert!(body.forward_speed().abs() < 2.0);
    }
}


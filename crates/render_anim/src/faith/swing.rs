//! Web swinging (`swing`): Faith Runner's body on a web, after Ultimate
//! Spider-Man's swing (openusm: `src/ai_state_swing.cpp`,
//! `src/ai_find_best_swing_anchor.cpp`, `src/sweet_cone.cpp`). That code is
//! GPL, so this takes its behaviour and numbers, not its code:
//!
//! - The anchor is the building point nearest a "sweet spot" 30 m out along
//!   the heading and up (`sweet_spot_distance` 30.01), on a web 9 to 75 m
//!   long (`min/max_swing_web_length_squared` 81.18 / 5626.5).
//! - The web reels in toward a target length that keeps the bottom of the
//!   arc off the ground, at `clamp(length - target, 0.1, 20) * 4.5` per
//!   second (`update_pendulums`, ground avoidance).
//! - A web fired more than 120 degrees from the way you are moving cancels
//!   that motion first (`magic_velocity_cancelling_angle_in_degrees`).
//! - Hitting something on the way breaks the web (`swing_collision_break`).
//!
//! Where no building is in reach the web takes the sweet spot itself, as
//! the newer games do, so open streets still swing. Space is Faith's: metres,
//! y up.

use faith_move::{SweepHit, World};
use bevy::math::{Vec2, Vec3};

/// Shortest and longest web (metres).
pub const WEB_MIN: f32 = 9.0;
pub const WEB_MAX: f32 = 75.0;
/// How far out the sweet spot is, and how steeply up from the heading.
const SWEET_SPOT: f32 = 30.0;
const SWEET_PITCH_DEG: f32 = 42.0;
/// A fired web more than this far from the motion stops it first.
const CANCEL_ANGLE_DEG: f32 = 120.0;
/// Heavier than real gravity: swinging reads as fast and weighty.
const GRAVITY: f32 = 19.0;
/// Pumping: how hard the move keys push along the arc (m/s²).
const STEER: f32 = 14.0;
/// Speed along the heading a web gives as it catches.
const CATCH_SPEED: f32 = 14.0;
/// Air drag, quadratic (per metre): about 55 m/s at most in a dive.
const DRAG: f32 = 0.006;
/// Reel-in: `clamp(length - target, 0.1, 20) * REEL` metres a second.
const REEL: f32 = 4.5;
/// Room left under the bottom of the arc.
const GROUND_CLEARANCE: f32 = 3.5;
/// Where the web holds the body: hands above the head, this high over the feet.
pub const GRIP_HEIGHT: f32 = 2.1;
/// Let go: up and along the way you are going.
const RELEASE_UP: f32 = 5.5;
const RELEASE_ALONG: f32 = 0.12;
/// How far out from its wall a web's pivot sits.
const ANCHOR_OFFSET: f32 = 4.5;
/// Ray count across the sweet cone: yaw by pitch.
const FAN_YAW: [f32; 9] = [-48.0, -36.0, -24.0, -12.0, 0.0, 12.0, 24.0, 36.0, 48.0];
const FAN_PITCH: [f32; 6] = [18.0, 30.0, 42.0, 54.0, 66.0, 78.0];

#[derive(Clone, Copy, Debug)]
pub struct Web {
    /// The pivot the body swings about: out from the wall the web hit, as
    /// USM's `find_best_offset_anchor` does, so the arc keeps off the wall.
    pub anchor: Vec3,
    /// Where the web is stuck (drawn there).
    pub visual: Vec3,
    /// The web's length now; it only ever reels in.
    pub length: f32,
    /// What it reels in to.
    pub target: f32,
    /// Seconds on this web.
    pub age: f32,
}

/// How a step of the swing ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Swinging,
    /// Hit something: the web broke there (`normal` is what was hit).
    Hit { normal: Vec3 },
    /// Came up over the anchor: let go.
    OverTheTop,
}

/// Where the web would stick: the building point nearest the sweet spot, or
/// the sweet spot. `heading` is horizontal (where the player looks or moves).
pub fn find_anchor(world: &dyn World, grip: Vec3, heading: Vec3) -> Option<Web> {
    let heading = Vec3::new(heading.x, 0.0, heading.z).try_normalize()?;
    let (sp, cp) = SWEET_PITCH_DEG.to_radians().sin_cos();
    let sweet = grip + (heading * cp + Vec3::Y * sp) * SWEET_SPOT;
    let side = heading.cross(Vec3::Y);
    let mut best: Option<(f32, Vec3, Vec3)> = None;
    for yaw in FAN_YAW {
        let (sy, cy) = yaw.to_radians().sin_cos();
        let flat = heading * cy + side * sy;
        for pitch in FAN_PITCH {
            let (spp, cpp) = pitch.to_radians().sin_cos();
            let dir = flat * cpp + Vec3::Y * spp;
            let Some(hit) = ray(world, grip, dir * WEB_MAX) else {
                continue;
            };
            let point = grip + dir * WEB_MAX * hit.t;
            let length = point.distance(grip);
            // Something to swing under: well above the hands, not right at them.
            if length < WEB_MIN || point.y - grip.y < 6.0 {
                continue;
            }
            let score = point.distance(sweet);
            if best.is_none_or(|(s, _, _)| score < s) {
                best = Some((score, point, hit.normal));
            }
        }
    }
    let (anchor, visual) = match best {
        Some((_, point, normal)) => {
            let out = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
            (point + out * ANCHOR_OFFSET, point)
        }
        // Open air: the sweet spot itself, if nothing stands in the way.
        None if ray(world, grip, sweet - grip).is_none() => (sweet, sweet),
        None => return None,
    };
    let length = anchor.distance(grip);
    // Keep the bottom of the arc off the highest ground it passes over: under
    // the hands, under the anchor (just out from its wall) and between.
    let ground = |at: Vec3| {
        ray(world, at, Vec3::new(0.0, -200.0, 0.0)).map_or(at.y - 200.0, |hit| at.y - 200.0 * hit.t)
    };
    let under_anchor = Vec3::new(anchor.x, anchor.y.min(grip.y + 1.0), anchor.z) - heading * 0.6;
    let middle = (grip + under_anchor) * 0.5;
    let floor = ground(grip).max(ground(under_anchor)).max(ground(middle));
    let room = anchor.y - floor - GROUND_CLEARANCE - GRIP_HEIGHT;
    let target = room.min(length).max(WEB_MIN.min(length));
    Some(Web { anchor, visual, length, target, age: 0.0 })
}

/// A thin ray through IW4's collision.
fn ray(world: &dyn World, from: Vec3, delta: Vec3) -> Option<SweepHit> {
    world.sweep(Vec3::splat(0.02), from, delta)
}

/// Velocity as the web catches: motion more than 120 degrees from the web's
/// pull (it sticks behind you) is cancelled, as USM's `fire_new_web` does.
pub fn catch_velocity(vel: Vec3, grip: Vec3, web: &Web) -> Vec3 {
    let to = Vec2::new(web.anchor.x - grip.x, web.anchor.z - grip.z);
    let moving = Vec2::new(vel.x, vel.z);
    if to.length() > 0.5 && moving.length() > 0.5 {
        let angle = to.normalize().dot(moving.normalize()).clamp(-1.0, 1.0).acos().to_degrees();
        if angle > CANCEL_ANGLE_DEG {
            return Vec3::new(0.0, vel.y.min(0.0) - 1.0, 0.0);
        }
    }
    vel
}

/// The web's tug as it catches: at least `CATCH_SPEED` along the heading, as
/// Spider-Man throws himself into a swing; never into a wall just ahead.
pub fn catch_pull(world: &dyn World, vel: Vec3, heading: Vec3, centre: Vec3) -> Vec3 {
    let mut heading = heading;
    if let Some(hit) = ray(world, centre, heading * 4.0) {
        let n = Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
        heading = (heading - n * heading.dot(n).min(0.0)).normalize_or_zero();
    }
    let along = vel.dot(heading);
    if along < CATCH_SPEED { vel + heading * (CATCH_SPEED - along) } else { vel }
}

/// One step on the web: gravity, the move keys pumping along the arc, drag,
/// the reel-in, the web's pull, and the body swept through IW4's collision.
/// `feet` and `vel` are the body's; `push` is the move keys in world space.
pub fn step(
    world: &dyn World,
    web: &mut Web,
    feet: &mut Vec3,
    vel: &mut Vec3,
    push: Vec3,
    body_half: Vec3,
    dt: f32,
) -> Outcome {
    let steps = (dt / (1.0 / 120.0)).ceil().clamp(1.0, 8.0) as usize;
    let h = dt / steps as f32;
    for _ in 0..steps {
        web.age += h;
        let grip = *feet + Vec3::Y * GRIP_HEIGHT;
        let out = (grip - web.anchor).normalize_or_zero();
        // Gravity, pumping across the web (never along it), drag.
        vel.y -= GRAVITY * h;
        let along = push - out * push.dot(out);
        *vel += along * STEER * h;
        *vel -= *vel * vel.length() * DRAG * h;
        // Reel in toward the target.
        if web.length > web.target {
            web.length -= ((web.length - web.target).clamp(0.1, 20.0) * REEL * h).min(web.length - web.target);
        }
        // Move, then the web pulls the grip back onto its sphere.
        let mut next_grip = grip + *vel * h;
        let off = next_grip - web.anchor;
        if off.length() > web.length {
            let dir = off / off.length();
            next_grip = web.anchor + dir * web.length;
            let outward = vel.dot(dir);
            if outward > 0.0 {
                *vel -= dir * outward;
            }
        }
        let delta = next_grip - grip;
        let centre = *feet + Vec3::Y * body_half.y;
        if let Some(hit) = world.sweep(body_half, centre, delta) {
            *feet += delta * hit.t;
            // Slide off it, and let the web go.
            let into = vel.dot(hit.normal);
            if into < 0.0 {
                *vel -= hit.normal * into;
            }
            return Outcome::Hit { normal: hit.normal };
        }
        *feet += delta;
        if web.age > 0.25 && grip.y > web.anchor.y - 1.0 {
            return Outcome::OverTheTop;
        }
    }
    Outcome::Swinging
}

/// Letting go: a lift and a push along the way you are going.
pub fn release_velocity(vel: Vec3) -> Vec3 {
    let flat = Vec3::new(vel.x, 0.0, vel.z);
    vel + flat * RELEASE_ALONG + Vec3::Y * RELEASE_UP * if vel.y > -12.0 { 1.0 } else { 0.4 }
}

// ---- web-zip -----------------------------------------------------------

/// Web-zip (USM `ai_state_web_zip`): a web shot where you look pulls you
/// along it, fast. Onto a wall it ends crawling there; onto a roof or a
/// ledge it pops you up and on; into open air it is a short burst.
pub const ZIP_RANGE: f32 = 60.0;
const ZIP_SPEED: f32 = 38.0;
const ZIP_ACCEL: f32 = 140.0;
const ZIP_MAX_TIME: f32 = 2.2;
const ZIP_BURST_TIME: f32 = 0.28;

#[derive(Clone, Copy, Debug)]
pub struct Zip {
    /// Where the body's centre is pulled to, and where the web is stuck.
    pub target: Vec3,
    pub visual: Vec3,
    /// The surface hit (zero for open air).
    pub normal: Vec3,
    pub t: f32,
}

pub enum ZipOutcome {
    Zipping,
    /// Arrived against a wall (its normal, flattened).
    Wall(Vec3),
    /// Arrived on top of something, or the burst ran out.
    Done,
}

pub fn find_zip(world: &dyn World, eye: Vec3, look: Vec3, half: Vec3) -> Zip {
    match ray(world, eye, look * ZIP_RANGE) {
        Some(hit) => {
            let point = eye + look * ZIP_RANGE * hit.t;
            let wall = hit.normal.y.abs() < 0.5;
            // Stop with the body against a wall, or standing on a top.
            let target = if wall {
                point + Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero() * (half.x + 0.05)
            } else {
                point + Vec3::Y * (half.y + 0.05)
            };
            Zip { target, visual: point, normal: hit.normal, t: 0.0 }
        }
        None => {
            let point = eye + look * 22.0;
            Zip { target: point, visual: point, normal: Vec3::ZERO, t: 0.0 }
        }
    }
}

/// One step of a zip: the body's centre straight at the target, speeding up
/// to `ZIP_SPEED`, swept through IW4's collision.
pub fn zip_step(world: &dyn World, zip: &mut Zip, feet: &mut Vec3, vel: &mut Vec3, half: Vec3, dt: f32) -> ZipOutcome {
    zip.t += dt;
    let centre = *feet + Vec3::Y * half.y;
    let to = zip.target - centre;
    let distance = to.length();
    let open_air = zip.normal == Vec3::ZERO;
    let dir = if open_air { (zip.target - centre).normalize_or(*vel) } else { to / distance.max(1e-3) };
    let speed = (vel.dot(dir).max(0.0) + ZIP_ACCEL * dt).min(ZIP_SPEED);
    *vel = dir * speed;
    let mut delta = *vel * dt;
    if !open_air && delta.length() > distance {
        delta = to;
    }
    if let Some(hit) = world.sweep(half, centre, delta) {
        *feet += delta * hit.t;
        return if hit.normal.y.abs() < 0.5 {
            ZipOutcome::Wall(Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero())
        } else {
            ZipOutcome::Done
        };
    }
    *feet += delta;
    if open_air && zip.t > ZIP_BURST_TIME {
        return ZipOutcome::Done;
    }
    if !open_air && (distance < 0.6 || zip.t > ZIP_MAX_TIME) {
        return if zip.normal.y.abs() < 0.5 {
            ZipOutcome::Wall(Vec3::new(zip.normal.x, 0.0, zip.normal.z).normalize_or_zero())
        } else {
            ZipOutcome::Done
        };
    }
    ZipOutcome::Zipping
}

/// Off the end of a zip onto a top: up and on, the way it was going.
pub fn zip_pop(vel: Vec3) -> Vec3 {
    let flat = Vec3::new(vel.x, 0.0, vel.z).normalize_or_zero();
    flat * 9.0 + Vec3::Y * 6.5
}

// ---- wall crawl --------------------------------------------------------

/// Wall crawling (USM `ai_plr_loco_crawling`): stuck to a wall, the move
/// keys climb it (forward up, back down, sideways along it), an inside
/// corner turns onto the next wall, the top climbs over onto the roof and
/// the bottom puts you on your feet.
pub const CRAWL_SPEED: f32 = 4.8;
/// Running on a wall (sprint held, or run into it at speed).
pub const WALL_RUN_SPEED: f32 = 9.0;
/// How far off the wall the body's box is kept.
const CRAWL_GAP: f32 = 0.04;

pub enum CrawlOutcome {
    Crawling,
    /// Over the top, standing on it.
    Topped,
    /// Down onto the ground.
    Ground,
    /// The wall ran out sideways or below.
    Fell,
}

/// Can a crawl start here: a wall right in front of the body's centre, and
/// its normal.
pub fn wall_ahead(world: &dyn World, centre: Vec3, toward: Vec3, half: Vec3) -> Option<Vec3> {
    let toward = Vec3::new(toward.x, 0.0, toward.z).normalize_or_zero();
    let hit = ray(world, centre, toward * (half.x + 0.45))?;
    (hit.normal.y.abs() < 0.5).then(|| Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero())
}

pub fn crawl_step(world: &dyn World, normal: &mut Vec3, feet: &mut Vec3, mv: Vec2, speed: f32, half: Vec3, dt: f32) -> CrawlOutcome {
    let n = *normal;
    let right = (-n).cross(Vec3::Y).normalize_or_zero();
    let step = (Vec3::Y * mv.y + right * mv.x).clamp_length_max(1.0) * speed * dt;
    let centre = *feet + Vec3::Y * half.y;
    // Over the top: a floor just above and in, past a cornice if need be.
    let top = |feet: &mut Vec3, centre: Vec3| {
        for (up, inward) in [(0.7, 0.7), (1.6, 0.9)] {
            let probe = centre + Vec3::Y * (half.y + up) - n * (half.x + inward);
            if let Some(hit) = ray(world, probe, Vec3::new(0.0, -(2.0 + up), 0.0))
                && hit.normal.y > 0.7
                && hit.t > 0.0
            {
                *feet = Vec3::new(probe.x, probe.y - (2.0 + up) * hit.t + 0.02, probe.z);
                return true;
            }
        }
        false
    };
    match world.sweep(half, centre, step) {
        Some(hit) => {
            *feet += step * hit.t;
            if hit.normal.y > 0.7 {
                return CrawlOutcome::Ground;
            }
            // An overhang above: climb round it onto the roof.
            if hit.normal.y < -0.5 {
                let centre = *feet + Vec3::Y * half.y;
                return if mv.y > 0.0 && top(feet, centre) { CrawlOutcome::Topped } else { CrawlOutcome::Crawling };
            }
            // An inside corner: onto the next wall.
            if hit.normal.y.abs() < 0.5 && hit.normal.dot(n) < 0.9 {
                *normal = Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
            }
        }
        None => *feet += step,
    }
    let n = *normal;
    let centre = *feet + Vec3::Y * half.y;
    let reach = half.x + 0.8;
    match ray(world, centre, -n * reach) {
        Some(hit) if hit.normal.y.abs() < 0.6 => {
            *normal = Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
            // Keep the box just off the wall.
            let gap = reach * hit.t - half.x;
            *feet -= *normal * (gap - CRAWL_GAP);
        }
        _ => {
            return if top(feet, centre) { CrawlOutcome::Topped } else { CrawlOutcome::Fell };
        }
    }
    if mv.y < 0.0 && ray(world, *feet + Vec3::Y * 0.1, Vec3::new(0.0, -0.2, 0.0)).is_some() {
        return CrawlOutcome::Ground;
    }
    CrawlOutcome::Crawling
}

/// Off the top of a wall at a run: up and over onto the roof.
pub fn wall_run_launch(normal: Vec3) -> Vec3 {
    Vec3::Y * 7.0 - normal * 5.5
}

/// The way a crawl or run along a wall goes for the move keys (x right,
/// y up), up the wall when idle.
pub fn wall_direction(normal: Vec3, mv: Vec2) -> Vec3 {
    let up = (Vec3::Y - normal * normal.y).normalize_or(Vec3::Y);
    let right = (-normal).cross(Vec3::Y).normalize_or_zero();
    (up * mv.y + right * mv.x).try_normalize().unwrap_or(up)
}

/// Jumping off a wall: away from it, up, and toward where you look.
pub fn crawl_jump(normal: Vec3, look_flat: Vec3) -> Vec3 {
    normal * 7.0 + Vec3::Y * 6.0 + look_flat * 3.0
}

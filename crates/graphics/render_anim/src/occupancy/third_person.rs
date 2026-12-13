use assets::ClipCollision;
use net::PresentedSnapshot;
use playerstate_iw4::{
    CG_CAMERA_PULLBACK_BOX_HALF, CG_CAMERA_PULLBACK_CLIPMASK, CG_THIRD_PERSON_RANGE_DEFAULT,
    CgIsThirdPersonViewInputs, KillCamMode, OffsetThirdPersonViewInputs, cg_is_third_person_view,
    offset_third_person_view,
};
use sim::ClientId;

use render_scene::WorldCameraPose;

pub const CG_THIRD_PERSON_ANGLE_MP: f32 = 356.0;

/// `cg_thirdperson`: the player's over-the-shoulder camera option. Read by
/// every system that asks whether the local view is third person.
static CG_THIRD_PERSON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_cg_third_person(on: bool) {
    CG_THIRD_PERSON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// (`cg_thirdPersonRange`, `cg_thirdPersonAngle`) override, for modes that
/// want a wider or orbiting camera (Skate). `None` restores the defaults.
static CAMERA_OVERRIDE: std::sync::RwLock<Option<(f32, f32)>> = std::sync::RwLock::new(None);

pub fn set_third_person_camera(range_and_angle: Option<(f32, f32)>) {
    if let Ok(mut slot) = CAMERA_OVERRIDE.write() {
        *slot = range_and_angle;
    }
}

/// (origin, view angles) the third-person camera orbits instead of the
/// presented player's, for modes that move the body themselves (Skate) and
/// hand over a smoothed pose each frame. `None` restores the player's.
static VIEW_OVERRIDE: std::sync::RwLock<Option<([f32; 3], [f32; 3])>> =
    std::sync::RwLock::new(None);

pub fn set_third_person_view(origin_and_angles: Option<([f32; 3], [f32; 3])>) {
    if let Ok(mut slot) = VIEW_OVERRIDE.write() {
        *slot = origin_and_angles;
    }
}

/// A chase camera for modes that ride steep ground (SSX). MW2's
/// third-person camera sits behind the player at half the view pitch, at
/// most 22 degrees up: on a 30-45 degree slope that is inside the hill, so
/// the pullback drags it into the rider's head and the body is clipped
/// away. This one sits `elevation` degrees above the ground behind the
/// rider, `range` units from `target`, and looks at `aim`.
#[derive(Clone, Copy, Debug)]
pub struct ChaseCamera {
    pub target: [f32; 3],
    pub aim: [f32; 3],
    /// Degrees: the direction the camera looks along, level.
    pub yaw: f32,
    /// Degrees above level, behind the target.
    pub elevation: f32,
    pub range: f32,
}

static CHASE_OVERRIDE: std::sync::RwLock<Option<ChaseCamera>> = std::sync::RwLock::new(None);

pub fn set_chase_camera(chase: Option<ChaseCamera>) {
    if let Ok(mut slot) = CHASE_OVERRIDE.write() {
        *slot = chase;
    }
}

/// The chase camera's pose: back and up from the target, pulled in front
/// of anything solid between, looking at the aim point.
fn chase_camera_pose(
    chase: ChaseCamera,
    free_look: [f32; 2],
    trace: impl FnMut([f32; 3], [f32; 3]) -> f32,
) -> WorldCameraPose {
    let yaw = (chase.yaw + free_look[0]).to_radians();
    let elevation = (chase.elevation + free_look[1]).clamp(-10.0, 80.0).to_radians();
    let back = [-yaw.cos() * elevation.cos(), -yaw.sin() * elevation.cos(), elevation.sin()];
    let t = chase.target;
    let end = std::array::from_fn(|i| t[i] + back[i] * chase.range);
    let pulled = playerstate_iw4::pull_back_camera_through_brush(t, end, trace);
    // Pulled in by the ground behind: in at once (never inside the snow),
    // back out over a moment, so a bump does not jerk it in and out.
    let reach = (0..3).map(|i| (pulled[i] - t[i]).powi(2)).sum::<f32>().sqrt();
    let distance = {
        static LAST: std::sync::Mutex<Option<(f32, std::time::Instant)>> = std::sync::Mutex::new(None);
        let now = std::time::Instant::now();
        let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = match *last {
            Some((d, at)) if now.duration_since(at).as_secs_f32() < 0.25 => {
                let dt = now.duration_since(at).as_secs_f32();
                if reach < d { reach } else { d + (reach - d) * (1.0 - (-2.5 * dt).exp()) }
            }
            _ => reach,
        };
        *last = Some((d, now));
        d
    };
    let dir = if reach > 1.0 { [0, 1, 2].map(|i| (pulled[i] - t[i]) / reach) } else { back };
    let origin = [0, 1, 2].map(|i| t[i] + dir[i] * distance);
    let d = [chase.aim[0] - origin[0], chase.aim[1] - origin[1], chase.aim[2] - origin[2]];
    let flat = d[0].hypot(d[1]).max(1.0);
    let pitch = -d[2].atan2(flat).to_degrees();
    let look_yaw = if d[0].hypot(d[1]) > 1.0 { d[1].atan2(d[0]).to_degrees() } else { yaw.to_degrees() };
    WorldCameraPose { origin, angles: [pitch, look_yaw, 0.0] }
}

pub fn presented_is_third_person(
    presented: &PresentedSnapshot,
    local: ClientId,
    in_killcam: bool,
) -> bool {
    let Some(ps) = presented.player(local) else {
        return false;
    };
    if in_killcam && ps.kill_cam_entity != playerstate_iw4::ENTITYNUM_NONE {
        return true;
    }
    // The killer saw themselves in third person at that moment (the
    // setting, skateboard, web swing): replay it that way.
    if in_killcam && ps.link_flags & playerstate_iw4::LINK_FLAGS_JMOD_THIRD_PERSON != 0 {
        return true;
    }
    if remote_missile_camera(presented, local, 0).is_some() {
        return true;
    }
    cg_is_third_person_view(CgIsThirdPersonViewInputs {
        pm_type: ps.pm_type,
        other_flags: ps.other_flags,
        link_flags: ps.link_flags,
        cg_third_person: CG_THIRD_PERSON.load(std::sync::atomic::Ordering::Relaxed),
        in_killcam,
        killcam_mode: KillCamMode::Mode0,
    })
}

pub fn remote_missile_camera(
    presented: &PresentedSnapshot,
    local: ClientId,
    at_time: i32,
) -> Option<WorldCameraPose> {
    let link = presented
        .snapshot()?
        .meta
        .for_client(local)?
        .remote_missile
        .filter(|link| link.unlink_at_ms.is_none())?;
    let missile = presented
        .presented_projectiles()
        .iter()
        .find(|p| p.authoritative_id() == Some(link.projectile))?;
    Some(WorldCameraPose {
        origin: missile.origin_at(at_time),
        angles: link.angles,
    })
}

const TURN_SAMPLES: usize = 4;

/// Smooths the remote view's turn (upstream iw4L 73315a0): the authority
/// steers once a tick, so link angles arrive in 20 Hz steps. Keeps the last
/// few snapshots' angles and shows them a tick behind, interpolated along the
/// shortest arc, never past the newest.
#[derive(Default)]
pub struct RemoteViewTurn {
    missile: Option<sim::ProjectileId>,
    samples: Vec<(i32, [f32; 3])>,
}

impl RemoteViewTurn {
    fn record(&mut self, missile: sim::ProjectileId, snapshot_ms: i32, angles: [f32; 3]) {
        if self.missile != Some(missile) {
            self.missile = Some(missile);
            self.samples.clear();
        }
        match self.samples.last_mut() {
            Some(last) if last.0 == snapshot_ms => last.1 = angles,
            Some(last) if last.0 > snapshot_ms => {
                self.samples.clear();
                self.samples.push((snapshot_ms, angles));
            }
            _ => {
                if self.samples.len() == TURN_SAMPLES {
                    self.samples.remove(0);
                }
                self.samples.push((snapshot_ms, angles));
            }
        }
    }

    fn angles_at(&self, at_time: i32) -> Option<[f32; 3]> {
        let shown = at_time.saturating_sub(sim::MATCH_TICK_MS as i32);
        let &(first_ms, first) = self.samples.first()?;
        if shown <= first_ms {
            return Some(first);
        }
        let Some(pair) = self.samples.windows(2).find(|pair| shown < pair[1].0) else {
            return self.samples.last().map(|&(_, newest)| newest);
        };
        let ((from_ms, from), (to_ms, to)) = (pair[0], pair[1]);
        let fraction = (shown - from_ms) as f32 / (to_ms - from_ms) as f32;
        Some(std::array::from_fn(|i| {
            let mut delta = (to[i] - from[i]) % 360.0;
            if delta > 180.0 {
                delta -= 360.0;
            } else if delta < -180.0 {
                delta += 360.0;
            }
            from[i] + delta * fraction
        }))
    }
}

/// `remote_missile_camera` with the turn smoothed by `turn`.
pub fn smoothed_remote_missile_camera(
    presented: &PresentedSnapshot,
    local: ClientId,
    at_time: i32,
    turn: &mut RemoteViewTurn,
) -> Option<WorldCameraPose> {
    let Some(mut pose) = remote_missile_camera(presented, local, at_time) else {
        *turn = RemoteViewTurn::default();
        return None;
    };
    let link = presented.snapshot()?.meta.for_client(local)?.remote_missile?;
    let snapshot_ms = presented.tick().map(sim::level_time_ms)?;
    turn.record(link.projectile, snapshot_ms, link.angles);
    if let Some(angles) = turn.angles_at(at_time) {
        pose.angles = angles;
    }
    Some(pose)
}

/// `free_look` (yaw, pitch degrees; hold Left Alt) turns the camera round the
/// player beyond where they face.
pub fn death_watch_camera(
    presented: &PresentedSnapshot,
    local: ClientId,
    clip: Option<&ClipCollision>,
    free_look: [f32; 2],
) -> Option<WorldCameraPose> {
    let ps = presented.player(local)?;
    let clip = clip?;
    if let Some(chase) = CHASE_OVERRIDE.read().ok().and_then(|c| *c) {
        let half = CG_CAMERA_PULLBACK_BOX_HALF;
        let trace = |start: [f32; 3], end: [f32; 3]| {
            clip.sweep_box(start, end, [-half, -half, -half], [half, half, half], CG_CAMERA_PULLBACK_CLIPMASK)
                .fraction
        };
        return Some(chase_camera_pose(chase, free_look, trace));
    }
    let mut offset = presented.view_offset();
    let mut yaw = presented
        .snapshot()?
        .meta
        .for_client(local)
        .map(|meta| meta.look_at_killer_yaw as f32)
        .unwrap_or(ps.viewangles[1]);
    let mut ps = *ps;
    if let Some((origin, angles)) = VIEW_OVERRIDE.read().ok().and_then(|v| *v) {
        ps.origin = origin;
        ps.viewangles = angles;
        offset = [0.0; 3];
        yaw = angles[1];
    }
    ps.viewangles[0] = (ps.viewangles[0] + free_look[1]).clamp(-85.0, 85.0);
    ps.viewangles[1] += free_look[0];

    let half = CG_CAMERA_PULLBACK_BOX_HALF;
    let trace = |start: [f32; 3], end: [f32; 3]| {
        clip.sweep_box(
            start,
            end,
            [-half, -half, -half],
            [half, half, half],
            CG_CAMERA_PULLBACK_CLIPMASK,
        )
        .fraction
    };
    let camera = CAMERA_OVERRIDE.read().ok().and_then(|c| *c);
    let view = offset_third_person_view(
        OffsetThirdPersonViewInputs {
            origin: [
                ps.origin[0] + offset[0],
                ps.origin[1] + offset[1],
                ps.origin[2] + offset[2],
            ],
            view_height_current: ps.view_height_current,
            viewangles: ps.viewangles,
            pm_type: ps.pm_type,
            look_at_killer_yaw: yaw,

            corpse_j_mainroot: None,
            other_flags: ps.other_flags,
            delta_time: ps.delta_time,
            cg_third_person_angle: camera.map_or(CG_THIRD_PERSON_ANGLE_MP, |c| c.1),
            cg_third_person_range: camera.map_or(CG_THIRD_PERSON_RANGE_DEFAULT, |c| c.0),
        },
        trace,
    );
    Some(WorldCameraPose {
        origin: view.origin,
        angles: view.angles,
    })
}

//! jmod gear: a grappling hook and a parachute in the style of Just Cause 2,
//! for every movement style (`grapple on`).
//!
//! - Grapple (the GRAPPLE button, Q by default): fires where you aim. It
//!   reels you in fast; reaching it on a roof or floor sets you down, on a
//!   wall pops you up over the top. Press it again to let go and keep the
//!   speed (the slingshot), or jump off.
//! - Parachute: jump in the air while falling opens it (a pilot's double
//!   jump comes first). It glides forward where you look and comes down
//!   slowly; crouch cuts it away, landing packs it. The grapple still tows
//!   you while it is open.
//!
//! The numbers are our own, chosen for the feel at MW2's scale.

use playerstate_iw4::{ENTITYNUM_NONE, PlayerState, UserCmd, buttons};

use crate::{CollisionBackend, GroundTraceInput, MoveBounds, MoveStyle, Pml, StyleState, pm_step_slide_move};

/// How far the hook reaches (units).
pub const GRAPPLE_RANGE: f32 = 4000.0;
/// Reeling speed (u/s).
pub const GRAPPLE_PULL_SPEED: f32 = 1150.0;
/// How quickly the reel gets up to speed (u/s²).
pub const GRAPPLE_PULL_ACCEL: f32 = 4200.0;
/// Close enough to the hook to arrive.
pub const GRAPPLE_ARRIVE: f32 = 72.0;
/// Up when arriving at a wall: over a ledge.
pub const GRAPPLE_WALL_POP: f32 = 330.0;
/// A reel stopped short this long (blocked) lets go.
pub const GRAPPLE_STUCK_MS: i32 = 350;
/// Falling speed under the chute (u/s).
pub const CHUTE_SINK: f32 = 170.0;
/// Forward glide under the chute (u/s), more with forward held.
pub const CHUTE_GLIDE: f32 = 330.0;
pub const CHUTE_GLIDE_FORWARD: f32 = 520.0;
/// Fall speed before a jump opens the chute.
pub const CHUTE_OPEN_FALL: f32 = -40.0;

/// A hook stuck in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grapple {
    pub anchor: [f32; 3],
    /// The surface's normal there.
    pub normal: [f32; 3],
    pub stuck_ms: i32,
}

fn pressed(cmd: &UserCmd, old: u32, bits: u32) -> bool {
    (cmd.buttons & bits) != 0 && (old & bits) == 0
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(v: [f32; 3]) -> f32 {
    libm::sqrtf(dot(v, v))
}

fn flat_unit(v: [f32; 3]) -> [f32; 3] {
    let l = libm::sqrtf(v[0] * v[0] + v[1] * v[1]);
    if l <= 1e-6 { [0.0; 3] } else { [v[0] / l, v[1] / l, 0.0] }
}

/// Where the rope is held (chest height).
pub fn grip(ps: &PlayerState) -> [f32; 3] {
    [ps.origin[0], ps.origin[1], ps.origin[2] + 44.0]
}

/// The gear's move this tick: `true` if it moved the player (the style and
/// retail moves are skipped).
#[allow(clippy::too_many_arguments)]
pub fn gear_move<C: CollisionBackend>(
    style: MoveStyle,
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &UserCmd,
    old_buttons: u32,
    bounds: MoveBounds,
    collision: &C,
    st: &mut StyleState,
) -> bool {
    let fire = pressed(cmd, old_buttons, buttons::GRAPPLE);
    let jump = pressed(cmd, old_buttons, buttons::JUMP);
    let crouch = pressed(cmd, old_buttons, buttons::CROUCH | buttons::PRONE);

    if fire {
        if st.grapple.is_some() {
            // Let go: keep the speed.
            st.grapple = None;
        } else {
            st.grapple = fire_hook(ps, pml, bounds, collision);
        }
    }
    if st.grapple.is_some() && jump {
        // Jump off the rope.
        st.grapple = None;
        ps.velocity[2] = ps.velocity[2].max(0.0) + 260.0;
        leave_ground(ps, pml);
        return false;
    }

    if pml.walking != 0 && st.grapple.is_none() {
        st.chute = false;
        return false;
    }
    if st.chute && crouch {
        st.chute = false;
    }
    // Open the chute: a jump while falling, once the style has nothing else
    // for it (a pilot's double jump and wall run come first).
    let style_wants_jump = style == MoveStyle::Pilot && (!st.double_jump_used || st.wall.is_some());
    if !st.chute && jump && pml.walking == 0 && ps.velocity[2] < CHUTE_OPEN_FALL && !style_wants_jump {
        st.chute = true;
        st.wall = None;
    }

    if let Some(mut hook) = st.grapple {
        reel(ps, pml, cmd, bounds, collision, st, &mut hook);
        return true;
    }
    if st.chute {
        st.wall = None;
        st.slide_ms = 0;
        glide(ps, pml, cmd, bounds, collision);
        return true;
    }
    false
}

fn leave_ground(ps: &mut PlayerState, pml: &mut Pml) {
    pml.walking = 0;
    pml.ground_plane = 0;
    pml.almost_ground_plane = 0;
    ps.ground_entity_num = ENTITYNUM_NONE;
}

fn fire_hook<C: CollisionBackend>(
    ps: &PlayerState,
    pml: &Pml,
    bounds: MoveBounds,
    collision: &C,
) -> Option<Grapple> {
    let eye = [ps.origin[0], ps.origin[1], ps.origin[2] + ps.view_height_current.max(10.0)];
    let f = pml.forward;
    let end = [eye[0] + f[0] * GRAPPLE_RANGE, eye[1] + f[1] * GRAPPLE_RANGE, eye[2] + f[2] * GRAPPLE_RANGE];
    let t = collision.trace(GroundTraceInput { start: eye, end, mins: [0.0; 3], maxs: [0.0; 3], tracemask: bounds.tracemask });
    if t.startsolid != 0 || t.allsolid != 0 || t.fraction >= 1.0 {
        return None;
    }
    let anchor = [eye[0] + (end[0] - eye[0]) * t.fraction, eye[1] + (end[1] - eye[1]) * t.fraction, eye[2] + (end[2] - eye[2]) * t.fraction];
    // Too close to bother.
    if t.fraction * GRAPPLE_RANGE < GRAPPLE_ARRIVE {
        return None;
    }
    Some(Grapple { anchor, normal: t.normal, stuck_ms: 0 })
}

#[allow(clippy::too_many_arguments)]
fn reel<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &UserCmd,
    bounds: MoveBounds,
    collision: &C,
    st: &mut StyleState,
    hook: &mut Grapple,
) {
    let dt = pml.frametime;
    let from = grip(ps);
    let to = [hook.anchor[0] - from[0], hook.anchor[1] - from[1], hook.anchor[2] - from[2]];
    let dist = length(to);
    if dist < GRAPPLE_ARRIVE {
        arrive(ps, st, hook);
        // Move on it this tick: the end of pmove keeps only the speed that
        // was really moved.
        leave_ground(ps, pml);
        pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, Some(ps.gravity as f32));
        return;
    }
    let dir = [to[0] / dist, to[1] / dist, to[2] / dist];
    // Toward the hook at reel speed; what is across the rope dies away.
    let along = dot(ps.velocity, dir);
    let target = GRAPPLE_PULL_SPEED.min(dist / dt.max(1e-3));
    let new_along = if along < target { (along + GRAPPLE_PULL_ACCEL * dt).min(target) } else { along };
    let across = [ps.velocity[0] - dir[0] * along, ps.velocity[1] - dir[1] * along, ps.velocity[2] - dir[2] * along];
    let damp = (1.0 - 4.0 * dt).max(0.0);
    for i in 0..3 {
        ps.velocity[i] = dir[i] * new_along + across[i] * damp;
    }
    // A little sideways swing from the sticks.
    let right = flat_unit(pml.right);
    let rm = f32::from(cmd.rightmove) / 127.0;
    ps.velocity[0] += right[0] * rm * 600.0 * dt;
    ps.velocity[1] += right[1] * rm * 600.0 * dt;
    if st.chute {
        // Towed under the chute: it still holds you up.
        ps.velocity[2] = ps.velocity[2].max(-CHUTE_SINK);
    }
    leave_ground(ps, pml);
    let before = ps.origin;
    pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, None);
    let moved = length([ps.origin[0] - before[0], ps.origin[1] - before[1], ps.origin[2] - before[2]]);
    if moved < GRAPPLE_PULL_SPEED * dt * 0.15 {
        // Held up against what the hook is in: that's arriving.
        if dist < GRAPPLE_ARRIVE * 3.0 {
            arrive(ps, st, hook);
            pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, Some(ps.gravity as f32));
            return;
        }
        hook.stuck_ms += pml.msec;
    } else {
        hook.stuck_ms = 0;
    }
    if hook.stuck_ms >= GRAPPLE_STUCK_MS {
        // Something is in the way: let go.
        st.grapple = None;
        return;
    }
    st.grapple = Some(*hook);
}

fn arrive(ps: &mut PlayerState, st: &mut StyleState, hook: &Grapple) {
    st.grapple = None;
    if hook.normal[2] > 0.7 {
        // Onto a floor or a roof.
        ps.velocity = [ps.velocity[0] * 0.15, ps.velocity[1] * 0.15, ps.velocity[2].min(0.0) * 0.15];
    } else if hook.normal[2] < -0.7 {
        // A ceiling: hang there a moment and drop.
        ps.velocity = [0.0; 3];
    } else {
        // A wall: up over the top.
        let n = flat_unit(hook.normal);
        ps.velocity = [-n[0] * 120.0, -n[1] * 120.0, GRAPPLE_WALL_POP];
    }
}

fn glide<C: CollisionBackend>(ps: &mut PlayerState, pml: &Pml, cmd: &UserCmd, bounds: MoveBounds, collision: &C) {
    let dt = pml.frametime;
    let forward = flat_unit(pml.forward);
    let right = flat_unit(pml.right);
    let fm = f32::from(cmd.forwardmove) / 127.0;
    let rm = f32::from(cmd.rightmove) / 127.0;
    let speed = if fm > 0.0 { CHUTE_GLIDE + (CHUTE_GLIDE_FORWARD - CHUTE_GLIDE) * fm } else { CHUTE_GLIDE * (1.0 + fm * 0.7) };
    let want = [forward[0] * speed + right[0] * rm * 200.0, forward[1] * speed + right[1] * rm * 200.0];
    let k = (1.6 * dt).min(1.0);
    ps.velocity[0] += (want[0] - ps.velocity[0]) * k;
    ps.velocity[1] += (want[1] - ps.velocity[1]) * k;
    // The canopy catches the fall quickly, then it sinks steadily.
    let target = -CHUTE_SINK;
    let k = (2.5 * dt).min(1.0);
    ps.velocity[2] += (target - ps.velocity[2]) * k;
    pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, None);
}

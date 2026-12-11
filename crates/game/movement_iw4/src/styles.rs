//! jmod movement styles: other games' movement on IW4's player, picked for the
//! whole match (Sandbox menu, mod menu or `movestyle`).
//!
//! `Mw2` is retail pmove. The others take over the walk and air moves only:
//! IW4's collision, stance, ladders, weapons, footsteps and animations stay.
//!
//! - `Pilot`: Titanfall-style. Faster running, a double jump, wall-running
//!   along walls you jump beside (jump off for a wall jump), and a slide from
//!   a sprint (crouch) that can be jumped out of with its speed, and a
//!   mantle: in the air, pushing forward into a ledge up to a little above
//!   the head pulls you up onto it, on any surface, keeping your speed.
//!   (MW2's own mantle stays on too, where a map marks a ledge.) The numbers are our own, tuned to the feel of Titanfall 2 at
//!   MW2's scale (both games count in inches).
//! - `Kz` / `Bhop`: Counter-Strike movement (Quake-style acceleration and
//!   friction, 250 u/s, a 57-unit jump, air strafing with KZ servers' air
//!   acceleration of 100, so surfing works on steep slopes). `Kz` jumps on a
//!   fresh press only; `Bhop` keeps hopping while jump is held. Sprint and
//!   mantle are off, as CS has neither; the sprint key walks instead (130
//!   u/s and silent, CS's shift).
//!
//! None of the code comes from the games or from other projects.

use playerstate_iw4::{ENTITYNUM_NONE, PlayerState, UserCmd, buttons};

use crate::{
    CollisionBackend, GroundTraceInput, MoveBounds, PMF_CROUCH, PMF_PRONE, Pml, WalkMoveContext,
    pm_jump_event, pm_jump_start, pm_step_slide_move, pm_walk_move,
};

/// How the player moves: one for the whole match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MoveStyle {
    #[default]
    Mw2,
    Pilot,
    Kz,
    Bhop,
}

impl MoveStyle {
    pub const ALL: [Self; 4] = [Self::Mw2, Self::Pilot, Self::Kz, Self::Bhop];

    pub fn tag(self) -> u8 {
        match self {
            Self::Mw2 => 0,
            Self::Pilot => 1,
            Self::Kz => 2,
            Self::Bhop => 3,
        }
    }

    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.get(usize::from(tag)).copied()
    }

    /// The name `movestyle` takes.
    pub fn command(self) -> &'static str {
        match self {
            Self::Mw2 => "mw2",
            Self::Pilot => "pilot",
            Self::Kz => "kz",
            Self::Bhop => "bhop",
        }
    }

    pub fn from_command(name: &str) -> Option<Self> {
        const ALIASES: [(&str, MoveStyle); 10] = [
            ("default", MoveStyle::Mw2),
            ("retail", MoveStyle::Mw2),
            ("iw4", MoveStyle::Mw2),
            ("titanfall", MoveStyle::Pilot),
            ("tf", MoveStyle::Pilot),
            ("tf2", MoveStyle::Pilot),
            ("cs", MoveStyle::Kz),
            ("csgo", MoveStyle::Kz),
            ("autobhop", MoveStyle::Bhop),
            ("surf", MoveStyle::Bhop),
        ];
        let name = name.trim();
        Self::ALL
            .into_iter()
            .find(|s| s.command().eq_ignore_ascii_case(name))
            .or_else(|| ALIASES.iter().find(|(alias, _)| alias.eq_ignore_ascii_case(name)).map(|(_, s)| *s))
    }

    /// The name menus show.
    pub fn title(self) -> &'static str {
        match self {
            Self::Mw2 => "MW2",
            Self::Pilot => "Titanfall Pilot",
            Self::Kz => "CS / KZ",
            Self::Bhop => "CS Auto-Bhop",
        }
    }

    pub fn allows_mantle(self) -> bool {
        matches!(self, Self::Mw2 | Self::Pilot)
    }

    pub fn allows_sprint(self) -> bool {
        matches!(self, Self::Mw2 | Self::Pilot)
    }

    /// Landing keeps its speed (no MW2 hard-landing slow-down).
    pub fn keeps_landing_speed(self) -> bool {
        self != Self::Mw2
    }

    /// Falls hurt (MW2 only: a wall-runner or a bhopper lands hard all the time).
    /// Aiming down sights (Counter-Strike has none, except a scope).
    pub fn allows_ads(self) -> bool {
        !matches!(self, MoveStyle::Kz | MoveStyle::Bhop)
    }

    /// Holding sprint walks instead (Counter-Strike's walk key: slower and
    /// silent).
    pub fn walks_on_sprint(self) -> bool {
        matches!(self, Self::Kz | Self::Bhop)
    }

    pub fn fall_damage(self) -> bool {
        self == Self::Mw2
    }
}

/// What a style remembers between ticks, per player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StyleState {
    pub double_jump_used: bool,
    pub wall: Option<WallRun>,
    /// The wall last run on: it can't be run again before the ground or
    /// another wall.
    pub last_wall: Option<[f32; 3]>,
    /// Milliseconds of slide left (0: not sliding).
    pub slide_ms: i32,
    /// Milliseconds before a slide boosts again.
    pub slide_boost_cooldown_ms: i32,
    /// The grappling hook, while it is stuck in something (`grapple on`).
    pub grapple: Option<crate::Grapple>,
    /// The parachute is open.
    pub chute: bool,
    /// A pilot mantle under way.
    pub mantle: Option<PilotMantle>,
    /// Counter-Strike's walk key held this tick (the sprint key).
    pub walk_key: bool,
}

/// A pilot mantle: rise to the ledge's top, then out over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotMantle {
    /// The top to rise to (feet height).
    pub top: f32,
    /// The flat direction onto the ledge.
    pub dir: [f32; 3],
    /// Speed to leave the mantle with, along `dir`.
    pub exit_speed: f32,
    pub elapsed_ms: i32,
}

impl StyleState {
    /// Off the style's moves (a ladder, a mantle, noclip, a vehicle).
    pub fn interrupt(&mut self) {
        self.wall = None;
        self.slide_ms = 0;
        self.grapple = None;
        self.chute = false;
        self.mantle = None;
    }

    pub fn mantling(&self) -> bool {
        self.mantle.is_some()
    }

    pub fn wall_running(&self) -> bool {
        self.wall.is_some()
    }

    pub fn sliding(&self) -> bool {
        self.slide_ms > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallRun {
    /// The wall's normal (flat: z is 0).
    pub normal: [f32; 3],
    pub elapsed_ms: i32,
}

// --- Pilot ------------------------------------------------------------------

/// The jump sound event (as `jump.rs` raises it).
const EV_JUMP: i32 = 0x6f;
/// Surface types for the pilot's sounds: the jump kit's push (metal) and a
/// foot off a wall (concrete).
const PILOT_KIT_SURFACE: i32 = 13;
const PILOT_WALL_SURFACE: i32 = 5;
/// Footsteps along a wall sound like concrete.
pub const WALL_RUN_SURFACE_FLAGS: u32 = (PILOT_WALL_SURFACE as u32) << 20;

/// Running and sprinting speed against MW2's.
pub const PILOT_SPEED_SCALE: f32 = 1.3;
/// Jump height against MW2's (a pilot's jump is higher).
pub const PILOT_JUMP_SCALE: f32 = 1.4;
/// How hard the air steers (MW2's is 1).
pub const PILOT_AIR_ACCEL: f32 = 3.0;
/// Speed a wall run builds to (u/s).
pub const WALL_RUN_SPEED: f32 = 360.0;
/// A wall run never starts slower than this.
pub const WALL_RUN_MIN_SPEED: f32 = 250.0;
/// Horizontal speed needed to catch a wall.
pub const WALL_RUN_ENTRY_SPEED: f32 = 140.0;
/// How far to either side a wall is caught (units past the player's box).
pub const WALL_REACH: f32 = 24.0;
/// Longest wall run before it gives out.
pub const WALL_RUN_MAX_MS: i32 = 1800;
/// Lift when a wall run starts.
pub const WALL_RUN_LIFT: f32 = 110.0;
/// Pushed off the wall by a wall jump.
pub const WALL_JUMP_OUT: f32 = 270.0;
/// No wall run this close to the ground (units below the feet).
pub const WALL_RUN_MIN_HEIGHT: f32 = 16.0;
pub const SLIDE_MS: i32 = 1100;
pub const SLIDE_START_SPEED: f32 = 200.0;
pub const SLIDE_END_SPEED: f32 = 130.0;
pub const SLIDE_BOOST: f32 = 1.25;
pub const SLIDE_BOOST_CAP: f32 = 420.0;
pub const SLIDE_BOOST_COOLDOWN_MS: i32 = 2000;
/// Speed a slide loses each second on the flat.
pub const SLIDE_DECEL: f32 = 170.0;
/// Most a wall can lean and still be run on (|normal z|).
const WALL_MAX_NORMAL_Z: f32 = 0.35;
/// How far above the head a ledge can be caught (the hands' reach).
pub const MANTLE_REACH_ABOVE_HEAD: f32 = 28.0;
/// The lowest ledge worth mantling (lower is a step).
pub const MANTLE_MIN_HEIGHT: f32 = 20.0;
/// How far in front a ledge is caught.
pub const MANTLE_REACH: f32 = 20.0;
/// Rise speed while pulling up.
pub const MANTLE_RISE_SPEED: f32 = 620.0;
/// The slowest speed a mantle leaves with (onto the ledge).
pub const MANTLE_EXIT_SPEED: f32 = 240.0;
/// A mantle that hasn't finished by then gives up.
pub const MANTLE_MAX_MS: i32 = 450;

// --- Counter-Strike ---------------------------------------------------------

pub const CS_MAX_SPEED: f32 = 250.0;
pub const CS_ACCELERATE: f32 = 5.5;
pub const CS_AIR_ACCELERATE: f32 = 100.0;
pub const CS_AIR_WISH_CAP: f32 = 30.0;
pub const CS_FRICTION: f32 = 5.2;
pub const CS_STOP_SPEED: f32 = 80.0;
/// CS's jump: 301.993 u/s at 800 gravity.
pub const CS_JUMP_HEIGHT: f32 = 57.0;
pub const CS_DUCK_SCALE: f32 = 0.34;
/// Walking (shift): 130 of 250 u/s, as in Counter-Strike.
pub const CS_WALK_SCALE: f32 = 0.52;

/// Runs the style's move for this tick. `false`: retail pmove moves instead
/// (MW2, prone, and anything the style leaves alone).
#[allow(clippy::too_many_arguments)]
pub fn style_move<C: CollisionBackend>(
    style: MoveStyle,
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &mut UserCmd,
    walk: WalkMoveContext,
    bounds: MoveBounds,
    collision: &C,
    state: &mut StyleState,
) -> bool {
    if (ps.pm_flags & PMF_PRONE) != 0 {
        state.interrupt();
        return false;
    }
    match style {
        MoveStyle::Mw2 => false,
        MoveStyle::Pilot => {
            pilot_move(ps, pml, cmd, walk, bounds, collision, state);
            true
        }
        MoveStyle::Kz | MoveStyle::Bhop => {
            state.wall = None;
            state.slide_ms = 0;
            let walk_key = state.walk_key;
            cs_move(ps, pml, cmd, walk, bounds, collision, style == MoveStyle::Bhop, walk_key);
            true
        }
    }
}

fn pressed(cmd: &UserCmd, old: u32, bits: u32) -> bool {
    (cmd.buttons & bits) != 0 && (old & bits) == 0
}

fn hlen(v: [f32; 3]) -> f32 {
    libm::sqrtf(v[0] * v[0] + v[1] * v[1])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn flat_unit(v: [f32; 3]) -> [f32; 3] {
    let l = hlen(v);
    if l <= 1e-6 { [0.0; 3] } else { [v[0] / l, v[1] / l, 0.0] }
}

/// The flat direction the sticks ask for, and how far (0..1).
fn wish(pml: &Pml, cmd: &UserCmd) -> ([f32; 3], f32) {
    let f = flat_unit(pml.forward);
    let r = flat_unit(pml.right);
    let fm = f32::from(cmd.forwardmove) / 127.0;
    let rm = f32::from(cmd.rightmove) / 127.0;
    let w = [f[0] * fm + r[0] * rm, f[1] * fm + r[1] * rm, 0.0];
    let len = hlen(w);
    if len <= 1e-6 {
        ([0.0; 3], 0.0)
    } else {
        ([w[0] / len, w[1] / len, 0.0], len.min(1.0))
    }
}

fn jump_speed(ps: &PlayerState, height: f32) -> f32 {
    libm::sqrtf(2.0 * (ps.gravity.max(1) as f32) * height)
}

/// Quake's accelerate: speed added along `dir` up to `wishspeed`.
fn accelerate(vel: &mut [f32; 3], dir: [f32; 3], wishspeed: f32, accel: f32, dt: f32) {
    accelerate_capped(vel, dir, wishspeed, wishspeed, accel, dt);
}

/// Accelerate with the add capped at `cap` (air strafing) while the rate uses
/// the full `wishspeed`.
fn accelerate_capped(vel: &mut [f32; 3], dir: [f32; 3], wishspeed: f32, cap: f32, accel: f32, dt: f32) {
    let add = cap.min(wishspeed) - dot(*vel, dir);
    if add <= 0.0 || add.is_nan() {
        return;
    }
    let step = (accel * wishspeed * dt).min(add);
    for i in 0..3 {
        vel[i] += step * dir[i];
    }
}

fn ground_normal(pml: &Pml) -> [f32; 3] {
    [
        f32::from_bits(pml.ground_trace[1]),
        f32::from_bits(pml.ground_trace[2]),
        f32::from_bits(pml.ground_trace[3]),
    ]
}

fn clip_to(v: &mut [f32; 3], n: [f32; 3]) {
    let d = dot(*v, n);
    let back = d - d.abs() * 0.001;
    for i in 0..3 {
        v[i] -= back * n[i];
    }
}

fn leave_ground(ps: &mut PlayerState, pml: &mut Pml) {
    pml.walking = 0;
    pml.ground_plane = 0;
    pml.almost_ground_plane = 0;
    ps.ground_entity_num = ENTITYNUM_NONE;
}

/// An air step: steer, then fall and slide.
#[allow(clippy::too_many_arguments)]
fn air_step<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &Pml,
    dir: [f32; 3],
    wishspeed: f32,
    cap: f32,
    accel: f32,
    bounds: MoveBounds,
    collision: &C,
) {
    accelerate_capped(&mut ps.velocity, dir, wishspeed, cap, accel, pml.frametime);
    if pml.ground_plane != 0 {
        // A slope too steep to stand on: slide along it (surfing).
        let n = ground_normal(pml);
        clip_to(&mut ps.velocity, n);
    }
    pm_step_slide_move(
        ps,
        pml,
        collision,
        bounds.mins,
        bounds.maxs,
        bounds.tracemask,
        Some(ps.gravity as f32),
    );
}

// --- Pilot ------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn pilot_move<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &mut UserCmd,
    walk: WalkMoveContext,
    bounds: MoveBounds,
    collision: &C,
    st: &mut StyleState,
) {
    let mut walk = walk;
    walk.jump.jump_height *= PILOT_JUMP_SCALE;
    let old = walk.old_buttons;
    let jump_pressed = pressed(cmd, old, buttons::JUMP);
    let crouch_pressed = pressed(cmd, old, buttons::CROUCH | buttons::PRONE);
    st.slide_boost_cooldown_ms = (st.slide_boost_cooldown_ms - pml.msec).max(0);
    let run_speed = ps.speed as f32 * PILOT_SPEED_SCALE;
    let (dir, amount) = wish(pml, cmd);

    if pml.walking != 0 {
        st.double_jump_used = false;
        st.mantle = None;
        st.wall = None;
        st.last_wall = None;
        let speed = hlen(ps.velocity);
        if st.slide_ms <= 0 && crouch_pressed && speed > SLIDE_START_SPEED {
            st.slide_ms = SLIDE_MS;
            if st.slide_boost_cooldown_ms == 0 {
                let boosted = (speed * SLIDE_BOOST).min(SLIDE_BOOST_CAP.max(speed));
                let k = boosted / speed;
                ps.velocity[0] *= k;
                ps.velocity[1] *= k;
                st.slide_boost_cooldown_ms = SLIDE_BOOST_COOLDOWN_MS;
            }
        }
        if st.slide_ms > 0 {
            st.slide_ms -= pml.msec;
            if jump_pressed {
                // Out of the slide with its speed.
                st.slide_ms = 0;
                let keep = [ps.velocity[0], ps.velocity[1]];
                pm_jump_start(ps, pml, cmd, walk.jump);
                pm_jump_event(ps, pml.ground_trace[4]);
                ps.velocity[0] = keep[0];
                ps.velocity[1] = keep[1];
                air_step(ps, pml, dir, run_speed * amount, run_speed * amount, PILOT_AIR_ACCEL, bounds, collision);
                return;
            }
            slide_step(ps, pml, dir, amount, bounds, collision);
            if hlen(ps.velocity) < SLIDE_END_SPEED || st.slide_ms <= 0 {
                st.slide_ms = 0;
            }
            return;
        }
        // Retail walking, faster.
        let speed = ps.speed;
        ps.speed = run_speed as i32;
        pm_walk_move(ps, pml, cmd, walk, bounds, collision);
        ps.speed = speed;
        return;
    }

    // In the air.
    st.slide_ms = 0;
    if let Some(m) = st.mantle {
        mantle_step(ps, pml, bounds, collision, st, m);
        return;
    }
    if st.wall.is_none()
        && cmd.forwardmove > 0
        && let Some(m) = find_mantle(ps, pml, run_speed, bounds, collision)
    {
        st.mantle = Some(m);
        st.double_jump_used = false;
        mantle_step(ps, pml, bounds, collision, st, m);
        return;
    }
    if let Some(wall) = st.wall {
        wall_run_step(ps, pml, cmd, walk, bounds, collision, st, wall, jump_pressed, crouch_pressed);
        return;
    }
    if !jump_pressed
        && cmd.forwardmove > 0
        && hlen(ps.velocity) > WALL_RUN_ENTRY_SPEED
        && ps.velocity[2] > -600.0
        && let Some(normal) = find_side_wall(ps, pml, bounds, collision)
        && st.last_wall.is_none_or(|w| dot(w, normal) < 0.9)
        && high_enough(ps, bounds, collision)
    {
        start_wall_run(ps, st, normal);
        wall_run_step(ps, pml, cmd, walk, bounds, collision, st, st.wall.expect("just started"), false, false);
        return;
    }
    if jump_pressed && !st.double_jump_used {
        st.double_jump_used = true;
        // The jump's sound (a jump off metal: the jump kit).
        crate::add_predictable_event(ps, EV_JUMP, PILOT_KIT_SURFACE);
        ps.velocity[2] = jump_speed(ps, walk.jump.jump_height) * 1.05;
        if amount > 0.1 {
            // Turn the speed toward the sticks (at least running speed).
            let s = hlen(ps.velocity).max(run_speed * amount);
            ps.velocity[0] = dir[0] * s;
            ps.velocity[1] = dir[1] * s;
        }
        ps.jump_time = cmd.server_time;
        ps.jump_origin_z = ps.origin[2];
    }
    air_step(ps, pml, dir, run_speed * amount, run_speed * amount, PILOT_AIR_ACCEL, bounds, collision);
}

fn slide_step<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &Pml,
    dir: [f32; 3],
    amount: f32,
    bounds: MoveBounds,
    collision: &C,
) {
    let dt = pml.frametime;
    let n = ground_normal(pml);
    // Downhill speeds up, uphill slows: gravity along the ground.
    let g = ps.gravity as f32 * dt;
    ps.velocity[0] -= g * -n[0] * n[2];
    ps.velocity[1] -= g * -n[1] * n[2];
    let speed = hlen(ps.velocity);
    if speed > 0.0 {
        let k = ((speed - SLIDE_DECEL * dt) / speed).max(0.0);
        ps.velocity[0] *= k;
        ps.velocity[1] *= k;
    }
    // A little steering.
    if amount > 0.1 {
        let s = hlen(ps.velocity);
        let v = flat_unit(ps.velocity);
        let t = (2.0 * dt).min(1.0);
        let mixed = flat_unit([v[0] + (dir[0] - v[0]) * t, v[1] + (dir[1] - v[1]) * t, 0.0]);
        ps.velocity[0] = mixed[0] * s;
        ps.velocity[1] = mixed[1] * s;
    }
    ps.velocity[2] = 0.0;
    clip_to(&mut ps.velocity, n);
    pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, None);
}

/// A runnable wall beside the player (left or right of the view), the
/// nearer if both.
fn find_side_wall<C: CollisionBackend>(
    ps: &PlayerState,
    pml: &Pml,
    bounds: MoveBounds,
    collision: &C,
) -> Option<[f32; 3]> {
    let right = flat_unit(pml.right);
    let vel = flat_unit(ps.velocity);
    let mut best: Option<(f32, [f32; 3])> = None;
    for side in [1.0f32, -1.0] {
        let d = [right[0] * side, right[1] * side, 0.0];
        if let Some((fraction, n)) = wall_trace(ps.origin, d, WALL_REACH, bounds, collision) {
            // Running along it, not straight into or away from it.
            if dot(vel, n).abs() > 0.85 {
                continue;
            }
            if best.is_none_or(|(f, _)| fraction < f) {
                best = Some((fraction, n));
            }
        }
    }
    best.map(|(_, n)| n)
}

/// Traces the body (feet lifted off steps) `reach` units along `dir`: the
/// wall's flat normal if it hits one standing up straight enough.
fn wall_trace<C: CollisionBackend>(
    origin: [f32; 3],
    dir: [f32; 3],
    reach: f32,
    bounds: MoveBounds,
    collision: &C,
) -> Option<(f32, [f32; 3])> {
    let mut mins = bounds.mins;
    mins[2] += 18.0;
    let maxs = bounds.maxs;
    if maxs[2] <= mins[2] {
        return None;
    }
    let t = collision.trace(GroundTraceInput {
        start: origin,
        end: [origin[0] + dir[0] * reach, origin[1] + dir[1] * reach, origin[2]],
        mins,
        maxs,
        tracemask: bounds.tracemask,
    });
    if t.startsolid != 0 || t.allsolid != 0 || t.fraction >= 1.0 || t.normal[2].abs() > WALL_MAX_NORMAL_Z {
        return None;
    }
    let n = flat_unit(t.normal);
    (hlen(n) > 0.5).then_some((t.fraction, n))
}

fn trace_box<C: CollisionBackend>(
    start: [f32; 3],
    end: [f32; 3],
    bounds: MoveBounds,
    collision: &C,
) -> trace_iw4::Trace {
    collision.trace(GroundTraceInput { start, end, mins: bounds.mins, maxs: bounds.maxs, tracemask: bounds.tracemask })
}

/// A ledge in front of the view to mantle onto: a wall straight ahead whose
/// top is between a step and a little above the head, with room to stand
/// on it and a clear way up and over.
fn find_mantle<C: CollisionBackend>(
    ps: &PlayerState,
    pml: &Pml,
    run_speed: f32,
    bounds: MoveBounds,
    collision: &C,
) -> Option<PilotMantle> {
    let fwd = flat_unit(pml.forward);
    if hlen(fwd) < 0.5 || ps.velocity[2] > 420.0 {
        return None;
    }
    let (fraction, n) = wall_trace(ps.origin, fwd, MANTLE_REACH, bounds, collision)?;
    if dot(fwd, n) > -0.5 {
        return None;
    }
    let o = ps.origin;
    let into = fraction * MANTLE_REACH + 24.0;
    let over = [o[0] + fwd[0] * into, o[1] + fwd[1] * into];
    let high = o[2] + bounds.maxs[2] + MANTLE_REACH_ABOVE_HEAD;
    let low = o[2] + MANTLE_MIN_HEIGHT;
    let down = trace_box([over[0], over[1], high], [over[0], over[1], low], bounds, collision);
    if down.startsolid != 0 || down.allsolid != 0 || down.fraction >= 1.0 || down.normal[2] < 0.7 {
        return None;
    }
    let top = down.endpos[2] + 1.0;
    // Room straight up, then across the top.
    let up = trace_box(o, [o[0], o[1], top], bounds, collision);
    if up.startsolid != 0 || up.fraction < 1.0 {
        return None;
    }
    let across = trace_box([o[0], o[1], top], [over[0], over[1], top], bounds, collision);
    if across.startsolid != 0 || across.fraction < 1.0 {
        return None;
    }
    let exit_speed = hlen(ps.velocity).max(MANTLE_EXIT_SPEED).min(run_speed * 1.2);
    Some(PilotMantle { top, dir: fwd, exit_speed, elapsed_ms: 0 })
}

/// One tick of a mantle: up to the top (gravity off), then out over the
/// ledge with the speed kept.
fn mantle_step<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &Pml,
    bounds: MoveBounds,
    collision: &C,
    st: &mut StyleState,
    mut m: PilotMantle,
) {
    m.elapsed_ms += pml.msec;
    let left = m.top - ps.origin[2];
    if left > 0.0 && m.elapsed_ms < MANTLE_MAX_MS {
        let rise = (MANTLE_RISE_SPEED * pml.frametime).min(left);
        let o = ps.origin;
        let t = trace_box(o, [o[0], o[1], o[2] + rise], bounds, collision);
        if t.startsolid != 0 || t.fraction < 1.0 {
            st.mantle = None;
            return;
        }
        ps.origin = t.endpos;
        ps.velocity = [m.dir[0] * 40.0, m.dir[1] * 40.0, rise / pml.frametime.max(1e-3)];
        st.mantle = Some(m);
        return;
    }
    // Over the top.
    st.mantle = None;
    if left > 0.0 {
        return;
    }
    ps.velocity = [m.dir[0] * m.exit_speed, m.dir[1] * m.exit_speed, 60.0];
    pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, Some(ps.gravity as f32));
}

fn high_enough<C: CollisionBackend>(ps: &PlayerState, bounds: MoveBounds, collision: &C) -> bool {
    let o = ps.origin;
    let t = collision.trace(GroundTraceInput {
        start: o,
        end: [o[0], o[1], o[2] - WALL_RUN_MIN_HEIGHT],
        mins: bounds.mins,
        maxs: bounds.maxs,
        tracemask: bounds.tracemask,
    });
    t.fraction >= 1.0 && t.startsolid == 0
}

fn start_wall_run(ps: &mut PlayerState, st: &mut StyleState, normal: [f32; 3]) {
    st.wall = Some(WallRun { normal, elapsed_ms: 0 });
    st.double_jump_used = false;
    let into = dot(ps.velocity, normal);
    for i in 0..2 {
        ps.velocity[i] -= into * normal[i];
    }
    let s = hlen(ps.velocity);
    if s < WALL_RUN_MIN_SPEED && s > 1e-3 {
        let k = WALL_RUN_MIN_SPEED / s;
        ps.velocity[0] *= k;
        ps.velocity[1] *= k;
    }
    ps.velocity[2] = (ps.velocity[2] * 0.5).max(WALL_RUN_LIFT);
}

fn end_wall_run(ps: &mut PlayerState, st: &mut StyleState, normal: [f32; 3], push: f32) {
    st.wall = None;
    st.last_wall = Some(normal);
    ps.velocity[0] += normal[0] * push;
    ps.velocity[1] += normal[1] * push;
}

#[allow(clippy::too_many_arguments)]
fn wall_run_step<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &UserCmd,
    walk: WalkMoveContext,
    bounds: MoveBounds,
    collision: &C,
    st: &mut StyleState,
    mut wall: WallRun,
    jump_pressed: bool,
    crouch_pressed: bool,
) {
    let dt = pml.frametime;
    let n = wall.normal;
    let run_speed = ps.speed as f32 * PILOT_SPEED_SCALE;
    let (dir, amount) = wish(pml, cmd);

    if jump_pressed {
        // Off the wall: out from it, up, and toward where you look if that's
        // away from the wall.
        let look = flat_unit(pml.forward);
        let along = [ps.velocity[0], ps.velocity[1], 0.0];
        let away = dot(look, n).max(0.0);
        for i in 0..2 {
            ps.velocity[i] = along[i] * 0.95 + n[i] * WALL_JUMP_OUT + look[i] * 120.0 * away;
        }
        ps.velocity[2] = jump_speed(ps, walk.jump.jump_height) * 1.1;
        crate::add_predictable_event(ps, EV_JUMP, PILOT_WALL_SURFACE);
        st.wall = None;
        st.last_wall = Some(n);
        st.double_jump_used = false;
        ps.jump_time = cmd.server_time;
        ps.jump_origin_z = ps.origin[2];
        leave_ground(ps, pml);
        air_step(ps, pml, dir, run_speed * amount, run_speed * amount, PILOT_AIR_ACCEL, bounds, collision);
        return;
    }
    let let_go = crouch_pressed || (cmd.forwardmove <= 0 && cmd.rightmove == 0);
    if let_go || wall.elapsed_ms >= WALL_RUN_MAX_MS {
        end_wall_run(ps, st, n, 60.0);
        air_step(ps, pml, dir, run_speed * amount, run_speed * amount, PILOT_AIR_ACCEL, bounds, collision);
        return;
    }
    // Still beside a wall? (It may curve.)
    match wall_trace(ps.origin, [-n[0], -n[1], 0.0], WALL_REACH + 6.0, bounds, collision) {
        Some((_, now)) if dot(now, n) > 0.7 => wall.normal = now,
        _ => {
            // Ran off its end.
            end_wall_run(ps, st, n, 0.0);
            air_step(ps, pml, dir, run_speed * amount, run_speed * amount, PILOT_AIR_ACCEL, bounds, collision);
            return;
        }
    }
    let n = wall.normal;
    wall.elapsed_ms += pml.msec;

    // Along the wall only, building to wall-run speed.
    let into = dot(ps.velocity, n);
    for i in 0..2 {
        ps.velocity[i] -= into * n[i];
    }
    let mut ahead = [dir[0] - n[0] * dot(dir, n), dir[1] - n[1] * dot(dir, n), 0.0];
    if hlen(ahead) < 0.2 {
        ahead = flat_unit(ps.velocity);
    } else {
        ahead = flat_unit(ahead);
    }
    // Steering only along the wall: the stick's way if it has one.
    if dot(ahead, flat_unit(ps.velocity)) < -0.2 {
        ahead = flat_unit(ps.velocity);
    }
    accelerate(&mut ps.velocity, ahead, WALL_RUN_SPEED, 4.0, dt);
    // Held up at first, sinking more the longer it lasts.
    let t = wall.elapsed_ms as f32 / WALL_RUN_MAX_MS as f32;
    let gravity = ps.gravity as f32 * (0.12 + 0.5 * t * t);
    ps.velocity[2] -= gravity * dt;
    let floor = -60.0 - 260.0 * t;
    if ps.velocity[2] < floor {
        ps.velocity[2] = floor;
    }
    // Hug the wall.
    ps.velocity[0] -= n[0] * 30.0;
    ps.velocity[1] -= n[1] * 30.0;
    st.wall = Some(wall);
    leave_ground(ps, pml);
    pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, None);
    // The hug isn't speed.
    let into = dot(ps.velocity, n);
    if into < 0.0 {
        ps.velocity[0] -= into * n[0];
        ps.velocity[1] -= into * n[1];
    }
}

// --- Counter-Strike ---------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn cs_move<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &mut Pml,
    cmd: &mut UserCmd,
    walk: WalkMoveContext,
    bounds: MoveBounds,
    collision: &C,
    auto_hop: bool,
    walk_key: bool,
) {
    let dt = pml.frametime;
    let (dir, amount) = wish(pml, cmd);
    let mut wishspeed = CS_MAX_SPEED * amount * walk.weapon_move_scale.clamp(0.5, 1.2);
    if (ps.pm_flags & PMF_CROUCH) != 0 {
        wishspeed *= CS_DUCK_SCALE;
    } else if walk_key {
        wishspeed *= CS_WALK_SCALE;
    }
    let jump_held = (cmd.buttons & buttons::JUMP) != 0;
    let jump = if auto_hop { jump_held } else { pressed(cmd, walk.old_buttons, buttons::JUMP) };

    if pml.walking != 0 {
        if jump {
            // The jump comes before friction: that's the hop.
            pm_jump_event(ps, pml.ground_trace[4]);
            ps.velocity[2] = jump_speed(ps, CS_JUMP_HEIGHT);
            ps.jump_time = cmd.server_time;
            ps.jump_origin_z = ps.origin[2];
            leave_ground(ps, pml);
            air_step(ps, pml, dir, wishspeed, CS_AIR_WISH_CAP, CS_AIR_ACCELERATE, bounds, collision);
            return;
        }
        let speed = libm::sqrtf(dot(ps.velocity, ps.velocity));
        if speed < 1.0 {
            ps.velocity = [0.0; 3];
        } else {
            let control = speed.max(CS_STOP_SPEED);
            let k = ((speed - control * CS_FRICTION * dt) / speed).max(0.0);
            for v in &mut ps.velocity {
                *v *= k;
            }
        }
        accelerate(&mut ps.velocity, dir, wishspeed, CS_ACCELERATE, dt);
        ps.velocity[2] = 0.0;
        clip_to(&mut ps.velocity, ground_normal(pml));
        if ps.velocity[0] != 0.0 || ps.velocity[1] != 0.0 {
            pm_step_slide_move(ps, pml, collision, bounds.mins, bounds.maxs, bounds.tracemask, None);
        }
        return;
    }
    air_step(ps, pml, dir, wishspeed, CS_AIR_WISH_CAP, CS_AIR_ACCELERATE, bounds, collision);
}

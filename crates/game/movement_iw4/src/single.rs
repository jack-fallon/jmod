use playerstate_iw4::{
    ENTITYNUM_NONE, PM_TYPE_NOCLIP, PM_TYPE_NORMAL_LINKED, PlayerState, UserCmd, buttons,
};

use crate::{
    AdsFracContext, AdsIntentContext, AirMoveContext, CheckLadderContext, CollisionBackend,
    LadderAttachBackend, LadderMoveContext, LadderTraceHit, MantleCapViewContext,
    MantleCapsuleTrace, MantleCheckContext, MantleFindLedgeContext, MantleMoveContext,
    MantleRootDelta, MantleXAnimLength, MeleeChargeWeaponDelays, PMF_LADDER, PMF_MANTLE, Pml,
    MoveStyle, SprintContext, StyleState, ViewAngleClamp, WalkMoveContext, complete_ground_trace, mantle_cap_view,
    mantle_check, mantle_clear_hint, mantle_move, pm_air_move, pm_calc_melee_charge_time,
    pm_check_ladder_move, pm_drop_timers, pm_end_tick_velocity, pm_footstep_event,
    pm_footsteps_bob_cycle, pm_ladder_footsteps, pm_ladder_move, pm_melee_charge_move,
    pm_should_make_footsteps, pm_sync_stance_tail, pm_update_ads_frac, pm_update_ads_intent,
    pm_update_sprint, pm_update_stance_flags, pm_update_stance_target, pm_update_view_angles,
    pm_update_view_height, pm_walk_move, style_move, gear_move,
};
use playerstate_iw4::pm_flags;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundTraceInput {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
    pub tracemask: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveBounds {
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
    pub tracemask: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct PmoveResult {
    pub pml: Pml,

    pub bounds: MoveBounds,
}

#[derive(Clone, Copy, Debug)]
pub struct PmoveSingleContext {
    pub walk: WalkMoveContext,

    pub air: AirMoveContext,

    pub bounds: MoveBounds,

    pub view_angles: ViewAngleClamp,

    pub sprint: SprintContext,

    pub ads_intent: AdsIntentContext,

    pub ads_frac: AdsFracContext,

    pub melee_charge: MeleeChargeWeaponDelays,

    pub player_melee_range: f32,

    pub old_buttons: u32,

    pub weapon_blocks_prone: bool,

    /// Units per second at full deflection in noclip; sprint doubles it.
    pub noclip_speed: f32,

    /// jmod: the match's movement style (retail MW2 unless picked).
    pub style: MoveStyle,

    /// jmod: the grappling hook and parachute are on (`grapple`).
    pub gear: bool,
}

#[allow(clippy::too_many_lines)]
pub fn pm_move<C: CollisionBackend, L: MantleXAnimLength, R: MantleRootDelta>(
    ps: &mut PlayerState,
    cmd: &mut UserCmd,
    context: PmoveSingleContext,
    collision: &C,
    lengths: &L,
    root: &R,
    style_state: &mut StyleState,
) -> PmoveResult {
    let style = context.style;
    // Counter-Strike's walk key is the sprint key here (CS has no sprint).
    style_state.walk_key = style.walks_on_sprint() && (cmd.buttons & buttons::SPRINT) != 0;
    if !style.allows_sprint() {
        cmd.buttons &= !buttons::SPRINT;
    }
    if !context.gear {
        style_state.grapple = None;
        style_state.chute = false;
    }
    let msec = clamped_msec(cmd.server_time.wrapping_sub(ps.command_time));
    ps.command_time = cmd.server_time;

    let mut pml = Pml {
        forward: [0.0; 3],
        right: [0.0; 3],
        up: [0.0; 3],
        frametime: (msec as f32) * 0.001_f32,
        msec,
        walking: 0,
        ground_plane: 0,
        almost_ground_plane: 0,
        ground_trace: [0; 11],
        previous_origin: ps.origin,
        previous_velocity: ps.velocity,
        holdrand: holdrand(ps.viewangles[1], cmd.server_time),
    };

    pm_update_view_angles(ps, cmd, context.view_angles);

    let (forward, right, up) = math_iw4::angle_vectors(ps.viewangles);
    pml.forward = forward;
    pml.right = right;
    pml.up = up;

    mantle_clear_hint(ps);

    let _ads = pm_update_ads_intent(ps, cmd, context.old_buttons, context.ads_intent);
    pm_update_sprint(ps, cmd, context.old_buttons, context.sprint);
    pm_update_stance_flags(
        ps,
        cmd,
        collision,
        context.bounds,
        context.weapon_blocks_prone,
    );
    let _stance = pm_update_stance_target(ps);
    pm_update_view_height(ps, &pml, cmd);
    let mut bounds = context.bounds;
    bounds.maxs[2] = pm_sync_stance_tail(ps);

    pm_update_ads_frac(ps, pml.msec, context.ads_frac);

    if ps.pm_type == PM_TYPE_NORMAL_LINKED || cmd.external.is_some() || ps.pm_type == PM_TYPE_NOCLIP {
        style_state.interrupt();
    }

    if ps.pm_type == PM_TYPE_NORMAL_LINKED {
        // The trigger link owns the origin: no walk, no air move, no jump, and
        // velocity zeroed every pmove. Viewangles and stance stay live above,
        // and the weapon ticks separately.
        ps.pm_flags &= !PMF_LADDER;
        ps.ground_entity_num = ENTITYNUM_NONE;
        ps.velocity = [0.0; 3];
        pm_drop_timers(ps, &pml);
        return PmoveResult { pml, bounds };
    }

    if let Some(pose) = cmd.external {
        // An outside system (such as a Skate mode) owns the body this tick.
        ps.pm_flags &= !PMF_LADDER;
        ps.origin = pose.origin;
        ps.velocity = pose.velocity;
        ps.ground_entity_num = if pose.on_ground {
            i32::from(trace_iw4::ENTITYNUM_WORLD)
        } else {
            ENTITYNUM_NONE
        };
        pm_drop_timers(ps, &pml);
        return PmoveResult { pml, bounds };
    }

    if ps.pm_type == PM_TYPE_NOCLIP {
        pm_noclip_move(ps, &pml, cmd, context.noclip_speed);
        pm_drop_timers(ps, &pml);
        return PmoveResult { pml, bounds };
    }

    ground_trace(ps, &mut pml, bounds, collision, style);

    if (ps.pm_flags & PMF_MANTLE) == 0 && style.allows_mantle() && !style_state.wall_running() {
        let mut mantle_tracer = CollisionMantleTrace { collision, bounds };
        let _ = mantle_check(
            ps,
            MantleCheckContext {
                find: MantleFindLedgeContext::default(),
                buttons: cmd.buttons,
                forwardmove: cmd.forwardmove,
                facing_xy: [pml.forward[0], pml.forward[1]],
                tracemask: bounds.tracemask,
            },
            &mut mantle_tracer,
            lengths,
            root,
        );
    }

    if (ps.pm_flags & PMF_MANTLE) != 0 {
        style_state.interrupt();
        mantle_cap_view(ps, MantleCapViewContext::default());
        mantle_move(ps, pml.msec, MantleMoveContext::default(), lengths, root);
        return PmoveResult { pml, bounds };
    }

    pm_drop_timers(ps, &pml);

    {
        let mut ladder_backend = CollisionLadderBackend { collision, bounds };
        pm_check_ladder_move(
            ps,
            CheckLadderContext {
                server_time: cmd.server_time,
                walking: pml.walking != 0,
                forward_xy: [pml.forward[0], pml.forward[1]],
                forwardmove: cmd.forwardmove,
            },
            &mut ladder_backend,
        );
    }

    if (ps.pm_flags & PMF_LADDER) != 0 {
        style_state.interrupt();
        pm_ladder_move(
            ps,
            &mut pml,
            cmd,
            LadderMoveContext {
                jump: context.walk.jump,
                old_buttons: context.old_buttons,
                player_spectate_speed_scale: context.air.player_spectate_speed_scale,
            },
            bounds,
            collision,
        );
    } else {
        pm_calc_melee_charge_time(ps, context.melee_charge, context.player_melee_range);
        if (ps.pm_flags & pm_flags::MELEE_CHARGE) != 0 {
            pm_melee_charge_move(
                ps,
                &pml,
                bounds.mins,
                bounds.maxs,
                bounds.tracemask,
                collision,
            );
        } else if (context.gear
            && gear_move(style, ps, &mut pml, cmd, context.old_buttons, bounds, collision, style_state))
            || style_move(style, ps, &mut pml, cmd, context.walk, bounds, collision, style_state)
        {
            // jmod: the gear or the movement style moved the player.
        } else if pml.walking == 0 {
            pm_air_move(ps, &pml, cmd, context.air, bounds, collision);
        } else {
            pm_walk_move(ps, &mut pml, cmd, context.walk, bounds, collision);
        }
    }

    ground_trace(ps, &mut pml, bounds, collision, style);

    if (ps.pm_flags & PMF_LADDER) != 0 {
        pm_ladder_footsteps(ps, pml.msec, cmd.server_time);
    } else {
        let old_bob = ps.bob_cycle as u8;
        pm_footsteps_bob_cycle(
            ps,
            pml.msec,
            cmd.forwardmove,
            cmd.rightmove,
            // jmod: retail bobs on a slope too steep to stand on; the
            // movement styles surf those, and the hands stay still.
            // A pilot's wall run steps like running (hands and footsteps).
            (pml.almost_ground_plane != 0 && style == MoveStyle::Mw2) || style_state.wall_running(),
            cmd.server_time,
            context.walk.cmd_scale,
        );
        if style_state.wall_running() {
            // Footsteps on the wall: counted as standing on it for the step.
            let ground = ps.ground_entity_num;
            ps.ground_entity_num = 0x7fe; // ENTITYNUM_WORLD
            pm_footstep_event(ps, old_bob, ps.bob_cycle as u8, crate::styles::WALL_RUN_SURFACE_FLAGS, true);
            ps.ground_entity_num = ground;
        } else {
            pm_footstep_event(
                ps,
                old_bob,
                ps.bob_cycle as u8,
                pml.ground_trace[4],
                // Walking in Counter-Strike is silent.
                pm_should_make_footsteps(ps) && !style_state.walk_key,
            );
        }
    }

    pm_end_tick_velocity(ps, &pml);
    PmoveResult { pml, bounds }
}

struct CollisionMantleTrace<'a, C: CollisionBackend> {
    collision: &'a C,
    bounds: MoveBounds,
}

impl<C: CollisionBackend> MantleCapsuleTrace for CollisionMantleTrace<'_, C> {
    fn mantle_trace(
        &mut self,
        start: [f32; 3],
        end: [f32; 3],
        mins: [f32; 3],
        maxs: [f32; 3],
        contentmask: u32,
    ) -> trace_iw4::Trace {
        let _ = self.bounds;
        self.collision.trace(GroundTraceInput {
            start,
            end,
            mins,
            maxs,
            tracemask: contentmask,
        })
    }
}

struct CollisionLadderBackend<'a, C: CollisionBackend> {
    collision: &'a C,
    bounds: MoveBounds,
}

impl<C: CollisionBackend> LadderAttachBackend for CollisionLadderBackend<'_, C> {
    fn ladder_trace(
        &mut self,
        origin: [f32; 3],
        dir: [f32; 3],
        dist: f32,
    ) -> Option<LadderTraceHit> {
        let end = [
            origin[0] + dir[0] * dist,
            origin[1] + dir[1] * dist,
            origin[2] + dir[2] * dist,
        ];
        let mut mins = self.bounds.mins;
        let mut maxs = self.bounds.maxs;
        mins[0] += 6.0;
        mins[1] += 6.0;
        mins[2] = 8.0;
        maxs[0] -= 6.0;
        maxs[1] -= 6.0;
        if maxs[2] < 8.0 {
            maxs[2] = mins[2];
        }
        let hit = self.collision.trace(GroundTraceInput {
            start: origin,
            end,
            mins,
            maxs,
            tracemask: self.bounds.tracemask,
        });
        if hit.fraction >= 1.0 {
            return None;
        }
        Some(LadderTraceHit {
            fraction: hit.fraction,
            normal: hit.normal,
            surface_flags: hit.surface_flags,
        })
    }
}

pub use pm_move as PmoveSingle;

/// The ground trace; a style that keeps its speed on landing undoes MW2's
/// hard-landing slow-down.
fn ground_trace<C: CollisionBackend>(
    ps: &mut PlayerState,
    pml: &mut Pml,
    bounds: MoveBounds,
    collision: &C,
    style: MoveStyle,
) {
    let airborne = ps.ground_entity_num == ENTITYNUM_NONE;
    let before = ps.velocity;
    complete_ground_trace(ps, pml, bounds, collision);
    if style.keeps_landing_speed() && airborne && ps.ground_entity_num != ENTITYNUM_NONE {
        ps.velocity[0] = before[0];
        ps.velocity[1] = before[1];
        ps.pm_flags &= !pm_flags::TIME_HARDLANDING;
    }
}

fn clamped_msec(delta: i32) -> i32 {
    delta.clamp(1, 200)
}

fn holdrand(view_yaw: f32, server_time: i32) -> i32 {
    let mut value = view_yaw.to_bits().wrapping_add(server_time as u32);

    for _ in 0..4 {
        value = value.wrapping_mul(0x343fdu32).wrapping_add(0x269ec3u32);
    }
    value as i32
}

/// Fly along the view (pitch included) with no collision or gravity. Jump
/// rises straight up; sprint doubles `speed`.
fn pm_noclip_move(ps: &mut PlayerState, pml: &Pml, cmd: &UserCmd, speed: f32) {
    ps.pm_flags &= !PMF_LADDER;
    ps.ground_entity_num = ENTITYNUM_NONE;
    let forward = f32::from(cmd.forwardmove) / 127.0;
    let right = f32::from(cmd.rightmove) / 127.0;
    let up = if cmd.buttons & buttons::JUMP != 0 {
        1.0
    } else {
        0.0
    };
    let mut wish = [0.0f32; 3];
    for axis in 0..3 {
        wish[axis] = pml.forward[axis] * forward + pml.right[axis] * right;
    }
    wish[2] += up;
    let length = libm::sqrtf(wish[0] * wish[0] + wish[1] * wish[1] + wish[2] * wish[2]);
    let speed = if cmd.buttons & buttons::SPRINT != 0 {
        speed * 2.0
    } else {
        speed
    };
    let scale = if length > 1.0 { speed / length } else { speed };
    for axis in 0..3 {
        ps.velocity[axis] = wish[axis] * scale;
        ps.origin[axis] += ps.velocity[axis] * pml.frametime;
    }
}

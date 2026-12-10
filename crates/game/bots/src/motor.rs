use math_iw4::{angle_normalize_360, angle_subtract, yaw_vectors_2d};
use movement_iw4::ANGLE2SHORT;
use playerstate_iw4::{UserCmd, buttons};

use crate::intent::{BotIntent, MotorReport, MoveMode, PathOutcome};
use crate::observation::BotObservation;
use crate::skill::{Skill, SkillRng};

/// Pitch turns at two thirds of the yaw rate, as the BO1 pitch limits imply.
const PITCH_RATE_SHARE: f32 = 0.66;
/// Reaching full turn rate takes about this long.
const TURN_SPINUP_MS: f32 = 24.0;
const FIRE_CONE_DEG: f32 = 8.0;
const ARRIVE_IN: f32 = 24.0;
const PITCH_LIMIT: f32 = 70.0;

#[derive(Clone, Debug)]
pub struct Motor {
    yaw: f32,
    pitch: f32,
    yaw_vel: f32,
    pitch_vel: f32,
    /// Where a fresh aim lands off the target, in world units; it settles
    /// toward zero while the bot keeps tracking.
    aim_error: [f32; 3],
    last_look: Option<[f32; 3]>,
    armed: Option<sim::LifeSequence>,
    skill: Skill,
    rng: SkillRng,
}

impl Motor {
    pub fn new(seed: u64, skill: Skill) -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            yaw_vel: 0.0,
            pitch_vel: 0.0,
            aim_error: [0.0; 3],
            last_look: None,
            armed: None,
            skill,
            rng: SkillRng::new(seed.rotate_left(17) ^ 0x5bd1_e995),
        }
    }

    pub fn report(&self, obs: &BotObservation, intent: &BotIntent, cmd: &UserCmd) -> MotorReport {
        if matches!(intent.move_mode, MoveMode::Mantle | MoveMode::Ladder) {
            return MotorReport::Unsupported;
        }
        if intent.path == PathOutcome::BudgetExhausted || intent.path == PathOutcome::ProgressLost {
            return MotorReport::Executing;
        }
        if intent.path == PathOutcome::Blocked || intent.path == PathOutcome::Unreachable {
            return MotorReport::Blocked;
        }
        if intent.move_mode == MoveMode::Drop {
            let Some(goal) = intent.move_goal else {
                return MotorReport::Executing;
            };
            if obs.self_state.origin[2] - goal[2] > crate::nav::STEP_Z_IN {
                return MotorReport::Executing;
            }
            if dist2(obs.self_state.origin, goal) <= ARRIVE_IN * ARRIVE_IN {
                return MotorReport::Arrived;
            }
            return MotorReport::Executing;
        }
        if intent.move_mode == MoveMode::Hold || (cmd.forwardmove == 0 && cmd.rightmove == 0) {
            if let Some(goal) = intent.move_goal
                && dist2(obs.self_state.origin, goal) <= ARRIVE_IN * ARRIVE_IN
            {
                return MotorReport::Arrived;
            }
            return MotorReport::Executing;
        }
        MotorReport::Executing
    }

    pub fn drive(&mut self, obs: &BotObservation, intent: &BotIntent, dt_ms: i32) -> UserCmd {
        if self.armed != Some(obs.self_state.life_sequence) {
            self.yaw = obs.self_state.viewangles[1];
            self.pitch = angle_subtract(obs.self_state.viewangles[0], 0.0);
            self.armed = Some(obs.self_state.life_sequence);
        }
        let dt = dt_ms.max(1) as f32;
        if let Some(at) = intent.look_at {
            // A new aim point lands off target by the difficulty's pitch
            // error (below to above the chest) and a sideways share of it.
            if self
                .last_look
                .is_none_or(|old| dist2(old, at) > 48.0 * 48.0)
            {
                let vertical = self.rng.range_f32(self.skill.pitch_error);
                let span = self.skill.pitch_error.1 - self.skill.pitch_error.0;
                let sideways = (self.rng.next_f32() - 0.5) * span;
                let (_, right) = yaw_vectors_2d(self.yaw);
                self.aim_error = [right[0] * sideways, right[1] * sideways, vertical];
            }
            self.last_look = Some(at);
            let settle = (-dt / self.skill.settle_ms()).exp();
            for axis in &mut self.aim_error {
                *axis *= settle;
            }
            let point = std::array::from_fn(|i| at[i] + self.aim_error[i]);
            let desire = look_angles(obs.eye(), point);
            let rate = self.skill.yaw_deg_per_ms();
            let (yaw, yaw_vel) = slew_yaw(self.yaw, desire[1], self.yaw_vel, dt, rate);
            self.yaw = yaw;
            self.yaw_vel = yaw_vel;
            let (pitch, pitch_vel) = slew_pitch(
                self.pitch,
                desire[0],
                self.pitch_vel,
                dt,
                rate * PITCH_RATE_SHARE,
            );
            self.pitch = pitch;
            self.pitch_vel = pitch_vel;
        } else {
            self.yaw_vel = 0.0;
            self.pitch_vel = 0.0;
            self.last_look = None;
        }
        let unsupported = matches!(intent.move_mode, MoveMode::Mantle | MoveMode::Ladder);
        let walking = matches!(intent.move_mode, MoveMode::Walk | MoveMode::Drop)
            && matches!(intent.path, PathOutcome::Clear | PathOutcome::ProgressLost);
        let (mut forwardmove, mut rightmove) = (0i8, 0i8);
        if !unsupported
            && walking
            && let Some(goal) = intent.move_goal
        {
            let wish = [
                goal[0] - obs.self_state.origin[0],
                goal[1] - obs.self_state.origin[1],
            ];
            (forwardmove, rightmove) = wish_to_move(self.yaw, wish);
        }
        // Strafing in a fight runs across the line of fire, on top of any
        // walk toward a firing position.
        if !unsupported && intent.strafe != 0 {
            rightmove = intent.strafe.signum().saturating_mul(127);
        }
        // A requested weapon has to survive the whole change: the simulator
        // settles a dropping hand back to ready when the command asks for the
        // weapon it is already lowering.
        let weapon = intent.weapon.unwrap_or(obs.self_state.weapon);
        let delta = obs.self_state.delta_angles;
        let mut cmd = UserCmd {
            server_time: obs.time_ms,
            angles: [
                ((self.pitch - delta[0]) * ANGLE2SHORT) as i32,
                ((self.yaw - delta[1]) * ANGLE2SHORT) as i32,
                0,
            ],
            forwardmove,
            rightmove,
            weapon,
            weapon_mapped: weapon,
            ..UserCmd::default()
        };
        if intent.fire && self.weapon_on_target(obs, intent) {
            cmd.buttons |= buttons::ATTACK;
        }
        if intent.use_button {
            cmd.buttons |= buttons::USE;
        }
        if intent.reload {
            cmd.buttons |= buttons::RELOAD;
        }
        if intent.sprint
            && walking
            && intent.move_mode == MoveMode::Walk
            && forwardmove > 110
            && rightmove.abs() < 45
            && !intent.fire
            && !intent.use_button
            && !intent.reload
            && !intent.crouch
        {
            cmd.buttons |= buttons::SPRINT;
        }
        if intent.crouch {
            cmd.buttons |= buttons::CROUCH;
        }
        if intent.ads && cmd.buttons & buttons::SPRINT == 0 {
            cmd.buttons |= buttons::ADS;
        }
        if intent.melee {
            cmd.buttons |= buttons::MELEE_CHARGE;
        }
        if intent.jump {
            cmd.buttons |= buttons::JUMP;
        }
        if intent.frag {
            cmd.buttons |= buttons::FRAG;
        } else if intent.tactical {
            cmd.buttons |= buttons::SMOKE;
        }
        cmd
    }

    fn weapon_on_target(&self, obs: &BotObservation, intent: &BotIntent) -> bool {
        let Some(at) = intent.look_at else {
            return false;
        };
        let desire = look_angles(obs.eye(), at);
        angle_subtract(desire[1], self.yaw).abs() <= FIRE_CONE_DEG
            && (desire[0] - self.pitch).abs() <= FIRE_CONE_DEG
    }
}

fn look_angles(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let mut angles = math_iw4::vect_to_angles([to[0] - from[0], to[1] - from[1], to[2] - from[2]]);
    // vect_to_angles wraps upward pitch into [0, 360); the motor clamps
    // and compares pitch in the signed range.
    angles[0] = angle_subtract(angles[0], 0.0);
    angles
}

fn slew_yaw(current: f32, desire: f32, vel: f32, dt: f32, rate: f32) -> (f32, f32) {
    let err = angle_subtract(desire, current);
    let (delta, vel) = slew_vel(err, vel, rate, rate / TURN_SPINUP_MS, dt);
    (angle_normalize_360(current + delta), vel)
}

fn slew_pitch(current: f32, desire: f32, vel: f32, dt: f32, rate: f32) -> (f32, f32) {
    let desire = desire.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    let err = desire - current;
    let (delta, vel) = slew_vel(err, vel, rate, rate / TURN_SPINUP_MS, dt);
    ((current + delta).clamp(-PITCH_LIMIT, PITCH_LIMIT), vel)
}

fn slew_vel(err: f32, vel: f32, max_rate: f32, max_accel: f32, dt: f32) -> (f32, f32) {
    let want = (err / dt).clamp(-max_rate, max_rate);
    let vel =
        (vel + (want - vel).clamp(-max_accel * dt, max_accel * dt)).clamp(-max_rate, max_rate);
    (vel * dt, vel)
}

fn wish_to_move(yaw_deg: f32, wish: [f32; 2]) -> (i8, i8) {
    let len = (wish[0] * wish[0] + wish[1] * wish[1]).sqrt();
    if len < 1.0 {
        return (0, 0);
    }
    let (forward, right) = yaw_vectors_2d(yaw_deg);
    let f = (wish[0] * forward[0] + wish[1] * forward[1]) / len;
    let r = (wish[0] * right[0] + wish[1] * right[1]) / len;
    (
        (f * 127.0).round().clamp(-127.0, 127.0) as i8,
        (r * 127.0).round().clamp(-127.0, 127.0) as i8,
    )
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

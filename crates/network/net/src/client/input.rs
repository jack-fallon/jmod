use bevy::prelude::Resource;
use input_iw4::{
    ANGLE2SHORT, AdjustAnglesInput, CL_ANGLESPEEDKEY_DEFAULT, CL_PITCHSPEED_DEFAULT,
    CL_YAWSPEED_DEFAULT, ClientInput, CreateCmdInput, axis_to_move, cl_adjust_angles, create_cmd,
    mouse_move_angles, sample_move,
};
use playerstate_iw4::UserCmd;
use playerstate_iw4::buttons;
use std::collections::BTreeSet;

pub const KEY_FRAME_MSEC_MAX: u32 = 200;
pub const GAMEPAD_YAW_SPEED_DEG: f32 = 240.0;
pub const GAMEPAD_PITCH_SPEED_DEG: f32 = 180.0;

pub fn com_frame_time_msec(elapsed_secs: f32) -> i32 {
    (elapsed_secs * 1000.0).max(1.0) as i32
}

pub fn key_frame_msec(delta_secs: f32) -> u32 {
    let ms = (delta_secs.max(0.0) * 1000.0).round() as i32;
    ms.clamp(1, KEY_FRAME_MSEC_MAX as i32) as u32
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct LookState {
    pub angles: [i32; 3],
}

#[derive(Resource, Clone, Debug)]
pub struct ClientActionInput {
    pub client: ClientInput,

    pub scripted_ids: BTreeSet<u32>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub gamepad_move: [f32; 2],
    /// Right and up, after the stick layout, deadzone, response curve and
    /// inversion.
    pub gamepad_look: [f32; 2],
    /// How far the look stick is pushed, 0..1.
    pub pad_deflection: f32,
    pub pad_sensitivity: f32,
    pub pad_acceleration: bool,
    pub pad_ads_sensitivity: f32,
    pub pad_turn_rate: [f32; 2],
    /// Pitch and yaw, degrees, for this frame; `None` until the stick aim
    /// has run, which leaves the fixed turn rate below.
    pub pad_look_delta: Option<[f32; 2]>,
    /// 0 off, 1 slowdown and lock-on, 2 also a pull onto a target as the
    /// sight comes up.
    pub pad_aim_assist: u8,
    /// Aim assist strength, 0..1 (`frame::PAD_AIM_ASSIST_STRENGTH_SCALE`).
    pub pad_aim_strength: f32,
    pub pad_lockon: Option<u64>,
    pub pad_autoaim: Option<(u64, f32)>,
    pub pad_was_ads: bool,
    /// The controller pressed a button more recently than the keyboard or
    /// mouse did.
    pub pad_in_use: bool,
    pub sensitivity: f32,
    /// Ride look (Chopper Gunner, AC-130, Predator) not yet sent: the part of
    /// a frame's pitch and yaw finer than one command unit carries over.
    pub ride_look_carry: [f32; 2],
    pub mouse_accel: f32,
    pub fov_scale: f32,

    pub shellshock_look_scale: f32,

    pub cgame_max_pitch_speed: f32,

    pub cgame_max_yaw_speed: f32,
    pub m_yaw: f32,
    pub m_pitch: f32,

    pub cl_yawspeed: f32,
    pub now_msec: i32,
    pub frame_msec: u32,
    /// Pose an outside movement mode (such as Skate) supplies for this
    /// command; pmove takes it instead of walking.
    pub external_pose: Option<playerstate_iw4::ExternalPose>,
    /// The map selector of a location killstreak (Airstrike, Harrier,
    /// Stealth Bomber).
    pub location: LocationSelectCursor,
}

/// Where the player is pointing on the killstreak map. The HUD draws it
/// and writes back the map's north, so the mouse moves the cursor the way
/// the picture is drawn.
#[derive(Clone, Copy, Debug)]
pub struct LocationSelectCursor {
    /// `sim::LOCATION_SELECT_*` the server is waiting on; 0 when closed.
    pub kind: u8,
    /// 0 choosing the spot, 1 choosing the heading (the bombers).
    pub step: u8,
    /// The spot, as world units off the player's feet.
    pub offset: [f32; 2],
    /// The run's heading, degrees (IW yaw).
    pub yaw: f32,
    /// The map picture's north, as a world direction (from the HUD).
    pub north: [f32; 2],
    pub attack_was_down: bool,
    /// Fire held until the server takes the spot.
    pub confirmed: bool,
}

impl Default for LocationSelectCursor {
    fn default() -> Self {
        Self {
            kind: 0,
            step: 0,
            offset: [0.0; 2],
            yaw: 0.0,
            north: [0.0, 1.0],
            attack_was_down: false,
            confirmed: false,
        }
    }
}

/// How far the spot moves per mouse count, in world units.
const LOCATION_MOUSE_UNITS: f32 = 6.0;
/// How fast the stick moves the spot, in world units a second.
const LOCATION_PAD_UNITS_PER_SEC: f32 = 3_000.0;

impl LocationSelectCursor {
    /// One frame of the selector: moves the spot (or turns the heading) with
    /// the mouse or stick, and returns `selected_location` and whether fire
    /// goes to the server this frame. `kind` is what the server waits on.
    pub fn frame(
        &mut self,
        kind: u8,
        view_yaw: f32,
        mouse: [f32; 2],
        pad: [f32; 2],
        frame_secs: f32,
        attack_down: bool,
    ) -> ([u8; 3], bool) {
        if kind == 0 {
            *self = Self { north: self.north, ..Self::default() };
            return ([0; 3], false);
        }
        if self.kind != kind {
            // Opens on the spot 1,000 units ahead, flying the way you face.
            let yaw = view_yaw.to_radians();
            *self = Self {
                kind,
                offset: [yaw.cos() * 1_000.0, yaw.sin() * 1_000.0],
                yaw: view_yaw,
                north: self.north,
                // A fire already held when the laptop opened does not count.
                attack_was_down: attack_down,
                ..Self::default()
            };
        }
        let north = self.north;
        let east = [north[1], -north[0]];
        // Screen right is east and screen down is south.
        let right = mouse[0] * LOCATION_MOUSE_UNITS + pad[0] * LOCATION_PAD_UNITS_PER_SEC * frame_secs;
        let down = mouse[1] * LOCATION_MOUSE_UNITS - pad[1] * LOCATION_PAD_UNITS_PER_SEC * frame_secs;
        if !self.confirmed {
            if self.step == 0 {
                self.offset[0] += east[0] * right - north[0] * down;
                self.offset[1] += east[1] * right - north[1] * down;
                let limit = 127.0 * sim::LOCATION_SELECT_STEP;
                self.offset = self.offset.map(|v| v.clamp(-limit, limit));
            } else {
                self.yaw = (self.yaw - mouse[0] * 0.4 - pad[0] * 180.0 * frame_secs).rem_euclid(360.0);
            }
            if attack_down && !self.attack_was_down {
                let heading = matches!(
                    kind,
                    sim::LOCATION_SELECT_AIRSTRIKE | sim::LOCATION_SELECT_STEALTH_BOMBER
                );
                if self.step == 0 && heading {
                    self.step = 1;
                } else {
                    self.confirmed = true;
                }
            }
        }
        self.attack_was_down = attack_down;
        let step = sim::LOCATION_SELECT_STEP;
        let cell = |v: f32| (v / step).round().clamp(-127.0, 127.0) as i8 as u8;
        let yaw = ((self.yaw.rem_euclid(360.0) / 360.0 * 256.0).round() as u32 % 256) as u8;
        ([cell(self.offset[0]), cell(self.offset[1]), yaw], self.confirmed)
    }
}

impl Default for ClientActionInput {
    fn default() -> Self {
        Self {
            client: ClientInput::default(),
            scripted_ids: BTreeSet::new(),
            mouse_x: 0.0,
            mouse_y: 0.0,
            gamepad_move: [0.0; 2],
            gamepad_look: [0.0; 2],
            pad_deflection: 0.0,
            pad_sensitivity: 1.0,
            pad_acceleration: true,
            pad_ads_sensitivity: 1.0,
            pad_turn_rate: [0.0; 2],
            pad_look_delta: None,
            pad_aim_assist: 0,
            pad_aim_strength: 1.0,
            pad_lockon: None,
            pad_autoaim: None,
            pad_was_ads: false,
            pad_in_use: false,
            ride_look_carry: [0.0; 2],
            sensitivity: 5.0,
            mouse_accel: 0.0,
            fov_scale: 1.0,
            shellshock_look_scale: 1.0,
            cgame_max_pitch_speed: 0.0,
            cgame_max_yaw_speed: 0.0,
            m_yaw: 0.022,
            m_pitch: 0.022,
            cl_yawspeed: CL_YAWSPEED_DEFAULT,
            now_msec: 16,
            frame_msec: 16,
            external_pose: None,
            location: LocationSelectCursor::default(),
        }
    }
}

impl ClientActionInput {
    pub fn consume_edges(&mut self) {
        self.client.kb.clear_was_pressed();
    }
}

pub fn look_angles_from_degrees(viewangles: [f32; 3]) -> [i32; 3] {
    [
        (viewangles[0] * ANGLE2SHORT) as i32,
        (viewangles[1] * ANGLE2SHORT) as i32,
        (viewangles[2] * ANGLE2SHORT) as i32,
    ]
}

pub fn accumulate_look(
    dt: f32,
    now_msec: i32,
    frame_msec: u32,
    client: &mut ClientInput,
    look: &mut LookState,
    cl_yawspeed: f32,
    frozen: bool,
    cgame_max_pitch_speed: f32,
    cgame_max_yaw_speed: f32,
) {
    let (pitch_deg, yaw_deg) = cl_adjust_angles(
        &mut client.kb,
        AdjustAnglesInput {
            dt,
            now_msec,
            frame_msec,
            cl_yawspeed,
            cl_pitchspeed: CL_PITCHSPEED_DEFAULT,
            cl_anglespeedkey: CL_ANGLESPEEDKEY_DEFAULT,
            cgame_max_yaw_speed,
            cgame_max_pitch_speed,
            frozen,
        },
    );
    look.angles[0] = look.angles[0].wrapping_add((pitch_deg * ANGLE2SHORT) as i32);
    look.angles[1] = look.angles[1].wrapping_add((yaw_deg * ANGLE2SHORT) as i32);
}

pub fn build_usercmd(input: &mut ClientActionInput, look: &LookState, server_time: i32) -> UserCmd {
    let now = input.now_msec.max(1);
    let frame = input.frame_msec.max(1);
    let (bits, mut axes) = sample_move(&mut input.client, now, frame);
    axes.right = stronger_axis(axes.right, input.gamepad_move[0]);
    axes.forward = stronger_axis(axes.forward, input.gamepad_move[1]);
    let bits = if input.client.offhand_hold_cancel {
        input.client.offhand_hold_cancel = false;
        bits | buttons::OFFHAND_HOLD_CANCEL
    } else {
        bits
    };

    // Consume all relative motion published since the previous command. This
    // prevents sub-millisecond/skipped simulation frames from dropping mouse
    // input and presenting it as intermittent latency.
    let mouse_x = std::mem::take(&mut input.mouse_x);
    let mouse_y = std::mem::take(&mut input.mouse_y);
    let mouse_counts = mouse_x.abs() + mouse_y.abs();
    let frame_f = frame as f32;
    let (mx, my) = input_iw4::apply_mouse_sensitivity(
        mouse_x,
        mouse_y,
        mouse_counts,
        frame_f,
        input.sensitivity,
        input.mouse_accel,
        input.fov_scale,
    );
    let (mouse_pitch, mouse_yaw) = mouse_move_angles(mx, my, input.m_yaw, input.m_pitch);
    let look_seconds = frame_f / 1000.0;
    let [gamepad_pitch, gamepad_yaw] = match input.pad_look_delta.take() {
        Some([pitch, yaw]) => [(pitch * ANGLE2SHORT) as i32, (yaw * ANGLE2SHORT) as i32],
        None => [
            (-input.gamepad_look[1]
                * GAMEPAD_PITCH_SPEED_DEG
                * look_seconds
                * input.fov_scale
                * ANGLE2SHORT) as i32,
            (-input.gamepad_look[0]
                * GAMEPAD_YAW_SPEED_DEG
                * look_seconds
                * input.fov_scale
                * ANGLE2SHORT) as i32,
        ],
    };

    let mut cmd = create_cmd(&CreateCmdInput {
        server_time,
        angles: look.angles,
        buttons: bits,
        forwardmove: axis_to_move(axes.forward),
        rightmove: axis_to_move(axes.right),
        mouse_pitch_delta: mouse_pitch.wrapping_add(gamepad_pitch),
        mouse_yaw_delta: mouse_yaw.wrapping_add(gamepad_yaw),
        key_pitch_delta: 0,
        key_yaw_delta: 0,
        frozen: false,
    });
    cmd.external = input.external_pose;
    if cmd.external.is_some() {
        // No firing, aiming, grenades, melee or stance while another
        // movement mode drives the player.
        cmd.buttons = 0;
    }
    cmd
}

fn stronger_axis(digital: f32, analog: f32) -> f32 {
    if analog.abs() > digital.abs() {
        analog
    } else {
        digital
    }
}

/// A ride's look for this command, in [`sim::RIDE_LOOK_UNIT_DEG`] steps:
/// the same turn the mouse and stick give the normal view (sensitivity,
/// `m_yaw`/`m_pitch`, the pad's turn speeds), as MW2's gunner and missile
/// cameras look with the player's own sensitivity.
pub fn remote_control_axes(
    input: &mut ClientActionInput,
    mouse_x: f32,
    mouse_y: f32,
    gamepad_look: [f32; 2],
) -> [u8; 2] {
    let (mx, my) = input_iw4::apply_mouse_sensitivity(
        mouse_x,
        mouse_y,
        mouse_x.abs() + mouse_y.abs(),
        input.frame_msec.max(1) as f32,
        input.sensitivity,
        input.mouse_accel,
        input.fov_scale,
    );
    let seconds = input.frame_msec.max(1) as f32 / 1000.0;
    // The sim applies these as the inverse rotation, so each term carries
    // the opposite sign of normal look: mouse up is nose up and mouse right
    // turns right, and the stick steers as it looks (stick up nose up,
    // stick right turns right), as in MW2.
    let pitch = -input.m_pitch * my
        + gamepad_look[1] * GAMEPAD_PITCH_SPEED_DEG * seconds * input.fov_scale;
    let yaw = input.m_yaw * mx
        + gamepad_look[0] * GAMEPAD_YAW_SPEED_DEG * seconds * input.fov_scale;
    let mut out = [0u8; 2];
    for (i, degrees) in [pitch, yaw].into_iter().enumerate() {
        let wanted = (input.ride_look_carry[i] + degrees) / sim::RIDE_LOOK_UNIT_DEG;
        let steps = wanted.round().clamp(-127.0, 127.0);
        input.ride_look_carry[i] = (wanted - steps) * sim::RIDE_LOOK_UNIT_DEG;
        out[i] = steps as i8 as u8;
    }
    out
}

pub fn idle_usercmd(server_time: i32) -> UserCmd {
    UserCmd {
        server_time,
        ..UserCmd::default()
    }
}

#[cfg(test)]
mod location_select_tests {
    use super::LocationSelectCursor;

    #[test]
    fn mouse_moves_the_spot_on_the_map_and_two_clicks_confirm_a_bomber() {
        let mut cursor = LocationSelectCursor::default();
        // North up the picture is world +X.
        cursor.north = [1.0, 0.0];
        let kind = sim::LOCATION_SELECT_STEALTH_BOMBER;
        // Opens 1,000 units ahead (facing +X).
        let (_, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, false);
        assert!(!fire);
        assert!((cursor.offset[0] - 1_000.0).abs() < 0.01);
        // Mouse up (negative y) moves north, mouse right moves east (-Y).
        cursor.frame(kind, 0.0, [10.0, -10.0], [0.0; 2], 0.016, false);
        assert!((cursor.offset[0] - 1_060.0).abs() < 0.01);
        assert!((cursor.offset[1] + 60.0).abs() < 0.01);
        // First click picks the spot, then the mouse turns the heading.
        let (_, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, true);
        assert!(!fire);
        assert_eq!(cursor.step, 1);
        cursor.frame(kind, 0.0, [-225.0, 0.0], [0.0; 2], 0.016, false);
        assert!((cursor.yaw - 90.0).abs() < 0.01);
        let (selected, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, true);
        assert!(fire);
        assert_eq!(selected, [17, (-1i8) as u8, 64]);
        // The server closing the selector resets it.
        cursor.frame(0, 0.0, [0.0; 2], [0.0; 2], 0.016, false);
        assert_eq!(cursor.kind, 0);
        assert!(!cursor.confirmed);
    }

    #[test]
    fn a_fire_held_when_the_map_opens_does_not_confirm_the_harrier() {
        let mut cursor = LocationSelectCursor::default();
        let kind = sim::LOCATION_SELECT_HARRIER;
        let (_, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, true);
        assert!(!fire);
        let (_, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, false);
        assert!(!fire);
        let (_, fire) = cursor.frame(kind, 0.0, [0.0; 2], [0.0; 2], 0.016, true);
        assert!(fire, "the Harrier needs no heading");
    }
}

#[cfg(test)]
mod ride_look_tests {
    use super::{ClientActionInput, remote_control_axes};

    /// A ride turns by what the same mouse move turns the normal view
    /// (m_yaw * counts * sensitivity), not by a capped rate.
    #[test]
    fn a_ride_turns_like_the_normal_view_and_keeps_the_remainder() {
        let mut input = ClientActionInput::default();
        input.frame_msec = 16;
        input.mouse_accel = 0.0;
        input.fov_scale = 1.0;
        let (mx, _) = input_iw4::apply_mouse_sensitivity(
            40.0, 0.0, 40.0, 16.0, input.sensitivity, 0.0, 1.0,
        );
        let normal_yaw = input.m_yaw * mx;
        let mut sent = 0.0;
        for _ in 0..10 {
            let [_, yaw] = remote_control_axes(&mut input, 40.0, 0.0, [0.0; 2]);
            sent += f32::from(yaw as i8) * sim::RIDE_LOOK_UNIT_DEG;
        }
        assert!(normal_yaw > 1.0, "a 40-count move is a real turn: {normal_yaw}");
        assert!((sent - normal_yaw * 10.0).abs() <= sim::RIDE_LOOK_UNIT_DEG, "{sent} vs {}", normal_yaw * 10.0);
    }
}

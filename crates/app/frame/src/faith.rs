use bevy::prelude::*;

/// Faith Runner: Mirror's Edge movement for the local player. Toggled from the
/// Sandbox spawn menu, the N menu or the `faith` command; `render_anim::faith`
/// drives the player and the camera while it is active.
#[derive(Resource, Default)]
pub struct FaithMode {
    /// Wanted on. Kept across deaths: the movement restarts at each spawn.
    pub enabled: bool,
    pub toggle_requested: bool,
    /// The movement drives the local player this frame (`enabled`, alive and
    /// hosting the match).
    pub active: bool,
    /// Console or a menu open: the movement keys are not ours.
    pub input_blocked: bool,
    /// The camera while active.
    pub view: Option<FaithView>,
    /// A course milestone or mode warning, and seconds since, for the HUD.
    pub flash: Option<(String, f32)>,
    /// The Rooftops course's time trial: running time, and the best this run
    /// of the game.
    pub timer: Option<f32>,
    pub best: Option<f32>,
    /// The movement state's name, for `faith status`.
    pub state: &'static str,
    pub status: String,
    /// Feet, speed and whether her box sits in anything, for `faith status`.
    pub detail: String,
    /// `faith_key` for scripts: keys held as if pressed, until released.
    pub script_keys: Vec<String>,
    /// `faith check`: compare IW4's collision with Faith's own boxes on the
    /// Rooftops course, once.
    pub check_requested: bool,
    /// `faith third`: the camera behind the body instead of at the eye,
    /// turned this many degrees round it (`faith third 90`: from the right).
    pub third_person: bool,
    pub third_person_orbit: f32,
    /// `swing`: web swinging on (right button, E or the right trigger in the
    /// air), with falls never lethal.
    pub webs: bool,
    /// The web while swinging: from the hand to where it stuck (IW4 units).
    pub web: Option<([f32; 3], [f32; 3])>,
}

/// The first-person view, in IW4 terms.
#[derive(Clone, Copy, Debug)]
pub struct FaithView {
    pub origin: [f32; 3],
    /// Pitch, yaw, roll in degrees.
    pub angles: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_y_deg: f32,
}

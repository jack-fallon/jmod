use bevy::prelude::*;

/// SSX snowboarding (`ssx`): SSX (2012)'s own rider physics, from Project
/// Avalanche, riding the map's collision. `render_anim::ssx` runs it on the
/// client that hosts the match, like Skate and the vehicles.
#[derive(Resource)]
pub struct SsxMode {
    /// Riding this frame.
    pub active: bool,
    /// Get on or off (the `ssx` command, the menus).
    pub toggle_requested: bool,
    /// Console or a menu open: the riding keys are not ours.
    pub input_blocked: bool,
    /// Why it isn't riding, or what it is doing, for the HUD and `ssx status`.
    pub status: String,
    /// Speed, km/h, for the HUD.
    pub speed_kmh: f32,
    /// In the air.
    pub airborne: bool,
    /// `ssx_key` for scripts: keys held as if pressed (`tuck`, `brake`,
    /// `left`, `right`, `jump`, `boost`).
    pub script_keys: Vec<String>,
    /// The line at the bottom of the screen: speed and controls while
    /// riding, loading, or why it can't ride. Empty hides it.
    pub hud: String,
    /// Get on at the map's run (`SSX_RUNS`) once the next map is in: the
    /// main menu's SSX.
    pub launch: bool,
    /// `ssx debug`: the rider's state and input under the controls line.
    pub debug: bool,
    /// The trick being done in the air ("540 · BACKFLIP · INDY") and its
    /// points so far; empty on the ground.
    pub trick: String,
    pub trick_points: u32,
    /// The last landing's callout, seconds shown, and whether it was big.
    pub landed: Option<(String, f32, bool)>,
    /// Points this ride.
    pub score: u32,
}

/// The main menu's SSX: the SSX course (`assets::sandbox::ssx_course`, over
/// Cliffhanger), loaded as Sandbox. Its spawns are the run's top.
pub const SSX_MENU_ZONE: &str = "sandbox_ssx";

/// A run's top on a map: the zone (as the menus name it, without `iw4:`),
/// where to stand and which way is downhill (yaw, degrees).
pub struct SsxRun {
    pub zone: &'static str,
    pub origin: [f32; 3],
    pub yaw: f32,
}

/// Where the main menu's SSX starts you. Cliffhanger: the top of the long
/// open face north of the cliffs, looking down it (30-45 degrees at first,
/// then on into the valley).
pub const SSX_RUNS: &[SsxRun] = &[SsxRun { zone: "cliffhanger", origin: [-58180.0, -7100.0, -3060.0], yaw: 90.0 }];

impl Default for SsxMode {
    fn default() -> Self {
        Self {
            active: false,
            toggle_requested: false,
            input_blocked: false,
            status: String::new(),
            speed_kmh: 0.0,
            airborne: false,
            script_keys: Vec::new(),
            hud: String::new(),
            launch: false,
            // Off for players; `ssx debug` shows it.
            debug: false,
            trick: String::new(),
            trick_points: 0,
            landed: None,
            score: 0,
        }
    }
}

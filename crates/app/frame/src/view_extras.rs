use bevy::prelude::Resource;

/// Client-only view features beyond the retail game, written by input and the
/// mod menu, read by the camera and viewmodel placement.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct ViewExtras {
    /// Temporary Sandbox skin preview, independent of the camera setting.
    pub skin_preview: bool,
    /// Free look: camera-only yaw/pitch offset in degrees. The aim (and the
    /// gun) stay where they were; the offset springs back on release.
    pub free_look: [f32; 2],
    /// Bumped each time the player asks to inspect the held weapon.
    pub inspect_seq: u32,
    /// 0 picks an inspect at random; 1.. plays that one (`inspect <name>`).
    pub inspect_pick: u8,
    /// Skip the camera's view kick when firing.
    pub no_recoil: bool,
    /// `freelook <yaw> <pitch>`: hold a free-look offset without the key.
    pub free_look_pinned: Option<[f32; 2]>,
    /// Camera-only roll in degrees from the movement style (a pilot's wall
    /// run tilts the view away from the wall).
    pub style_roll: f32,
    /// A menu or the console has the keys: the grapple key does nothing.
    pub gear_blocked: bool,
    /// Counter-Strike movement: the camera neither bobs nor dips on landing,
    /// and the hands bob only on the ground (not while surfing or hopping).
    pub cs_view: bool,
    /// Titanfall feel: degrees added to the field of view (speed and jump
    /// punches), and how strong the speed lines are (0..1).
    pub style_fov_add: f32,
    /// The grapple or parachute is in use: the camera goes over the shoulder.
    pub force_third_person: bool,
    pub speed_lines: f32,
}

/// The grappling hook's key (Q, mouse 4, or the pad's right stick click),
/// and its state for drawing: the rope and the parachute.
#[derive(bevy::prelude::Resource, Default, Clone, Debug)]
pub struct GearInput {
    /// Held this frame from the keyboard, mouse or pad.
    pub held: bool,
    /// `gear_key grapple 1|0` for scripts.
    pub script_held: bool,
    /// The rope for the overlay: from the hand to the hook (IW4 units).
    pub rope: Option<([f32; 3], [f32; 3])>,
    /// The parachute is open, over this point (the player's head), facing
    /// this yaw (degrees).
    pub chute: Option<([f32; 3], f32)>,
}

impl GearInput {
    pub fn grapple_held(&self) -> bool {
        self.held || self.script_held
    }
}

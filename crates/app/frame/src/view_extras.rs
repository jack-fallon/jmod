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
}

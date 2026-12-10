use bevy::prelude::*;

/// Local skating presentation. Physics remains owned by the optional Skate host.
#[derive(Resource, Default)]
pub struct SkateMode {
    pub active: bool,
    pub entering: bool,
    pub preloaded: bool,
    pub preload_pending: bool,
    pub controller: Option<usize>,
    pub pause_requested: bool,
    pub toggle_requested: bool,
    pub input_blocked: bool,
    pub client: u32,
    pub root: Mat4,
    pub bones: Vec<Mat4>,
    pub names: Vec<String>,
    pub camera: Option<(Transform, f32)>,
    pub tick: u64,
    pub status: String,
    /// `skate_pad` override for scripts: XInput buttons, then left and right
    /// stick x/y (-32767..32767), held until cleared.
    pub script_pad: Option<(u16, [i16; 4])>,
    /// Left and right stick as Skate receives them, -1..1 with y up, for
    /// the stick display.
    pub sticks: [[f32; 2]; 2],
}

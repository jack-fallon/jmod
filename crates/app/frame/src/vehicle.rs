use bevy::prelude::*;

/// Driving a Sandbox vehicle: any `vehicle_*` prop. Use beside one gets in
/// (and out again), or the `vehicle` command; `render_anim::vehicle` drives
/// the car, the player in it and the chase camera while it is active.
#[derive(Resource, Default)]
pub struct VehicleMode {
    /// Driving this frame (in a car, alive, hosting the match).
    pub active: bool,
    /// The vehicle rides open (a snowmobile): the driver is drawn on it.
    pub rider_visible: bool,
    /// The Sandbox prop being driven.
    pub prop: Option<u32>,
    /// Where the driven car is this frame (origin, IW4 angles): drawn from
    /// here rather than the network snapshot, which steps at the server's
    /// tick rate under a camera that moves every frame.
    pub pose: Option<([f32; 3], [f32; 3])>,
    /// Cars got out of while moving, rolling on: prop and pose, drawn from
    /// here like the driven one.
    pub rolling: Vec<(u32, ([f32; 3], [f32; 3]))>,
    /// Get in (the nearest vehicle) or out, as Use does.
    pub toggle_requested: bool,
    /// The key bound to Use is down.
    pub use_held: bool,
    /// Console or a menu open: the driving keys are not ours.
    pub input_blocked: bool,
    /// The chase camera while active, and its vertical field of view in
    /// degrees.
    pub camera: Option<(Transform, f32)>,
    /// `vehicle handling <name>`: the handling.cfg car the next one entered
    /// drives as (None: each car's own match).
    pub handling_request: Option<String>,
    /// The handling the car drives with (`plain` without a match).
    pub handling: String,
    /// Speed along the car, km/h, for the HUD.
    pub speed_kmh: f32,
    /// What happened last, for the HUD and `vehicle status`.
    pub status: String,
    /// `vehicle_key` for scripts: keys held as if pressed (`forward`,
    /// `back`, `left`, `right`, `brake`).
    pub script_keys: Vec<String>,
}

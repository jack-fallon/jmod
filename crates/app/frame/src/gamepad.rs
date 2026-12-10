use bevy::prelude::Resource;

pub const GAMEPAD_SOUTH: u32 = 1 << 0;
pub const GAMEPAD_EAST: u32 = 1 << 1;
pub const GAMEPAD_WEST: u32 = 1 << 2;
pub const GAMEPAD_NORTH: u32 = 1 << 3;
pub const GAMEPAD_LEFT_SHOULDER: u32 = 1 << 4;
pub const GAMEPAD_RIGHT_SHOULDER: u32 = 1 << 5;
pub const GAMEPAD_LEFT_TRIGGER: u32 = 1 << 6;
pub const GAMEPAD_RIGHT_TRIGGER: u32 = 1 << 7;
pub const GAMEPAD_SELECT: u32 = 1 << 8;
pub const GAMEPAD_START: u32 = 1 << 9;
pub const GAMEPAD_LEFT_THUMB: u32 = 1 << 10;
pub const GAMEPAD_RIGHT_THUMB: u32 = 1 << 11;
pub const GAMEPAD_DPAD_UP: u32 = 1 << 12;
pub const GAMEPAD_DPAD_DOWN: u32 = 1 << 13;
pub const GAMEPAD_DPAD_LEFT: u32 = 1 << 14;
pub const GAMEPAD_DPAD_RIGHT: u32 = 1 << 15;

/// Native-controller fallback for platforms where gilrs sees a device but its
/// HID descriptor exposes no mappable controls (notably wired Xbox pads on
/// macOS). The console plugin refreshes this once per frame.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct NativeGamepadInput {
    pub connected: bool,
    pub move_axis: [f32; 2],
    pub look_axis: [f32; 2],
    pub buttons: u32,
    previous_buttons: u32,
}

impl NativeGamepadInput {
    pub fn update(
        &mut self,
        connected: bool,
        move_axis: [f32; 2],
        look_axis: [f32; 2],
        buttons: u32,
    ) {
        self.previous_buttons = self.buttons;
        self.connected = connected;
        self.move_axis = move_axis;
        self.look_axis = look_axis;
        self.buttons = buttons;
    }

    /// Holds `buttons` this frame as a connected pad would (console test
    /// input). Called after the device poll, so the next poll's `update`
    /// keeps the edges right.
    pub fn inject(&mut self, buttons: u32) {
        self.connected = true;
        self.buttons |= buttons;
    }

    pub fn pressed(&self, button: u32) -> bool {
        self.connected && self.buttons & button != 0
    }

    pub fn just_pressed(&self, button: u32) -> bool {
        self.pressed(button) && self.previous_buttons & button == 0
    }
}

/// Mouse read through Apple's GameController framework on macOS. Unlike the
/// window-server event stream, it is not delayed by event-tap utilities
/// (window snappers such as Magnet hold every left mouse-down). `delta` is the
/// movement since the last frame, +x right and +y down like winit.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct NativeMouseInput {
    pub available: bool,
    /// Sticky: some device has reported movement or a click. Until then the
    /// framework may be connected yet silent, so gameplay must not rely on it.
    pub delivering: bool,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
    pub delta: [f32; 2],
}

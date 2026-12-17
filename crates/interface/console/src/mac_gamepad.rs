#[cfg(target_os = "macos")]
use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
#[cfg(target_os = "macos")]
use block2::RcBlock;
#[cfg(target_os = "macos")]
use frame::NativeMouseInput;
#[cfg(target_os = "macos")]
use frame::{
    GAMEPAD_DPAD_DOWN, GAMEPAD_DPAD_LEFT, GAMEPAD_DPAD_RIGHT, GAMEPAD_DPAD_UP, GAMEPAD_EAST,
    GAMEPAD_LEFT_SHOULDER, GAMEPAD_LEFT_THUMB, GAMEPAD_LEFT_TRIGGER, GAMEPAD_NORTH,
    GAMEPAD_RIGHT_SHOULDER, GAMEPAD_RIGHT_THUMB, GAMEPAD_RIGHT_TRIGGER, GAMEPAD_SELECT,
    GAMEPAD_SOUTH, GAMEPAD_START, GAMEPAD_WEST, NativeGamepadInput,
};
#[cfg(target_os = "macos")]
use objc2::{
    msg_send,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject},
};
#[cfg(target_os = "macos")]
use std::cell::{Cell, RefCell};

#[cfg(target_os = "macos")]
#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {}

/// `NonSendMarker` pins this to the main thread: GameController delivers its
/// state there, and the autorelease pool below is drained per poll instead of
/// accumulating on a worker thread that never drains one.
#[cfg(target_os = "macos")]
pub(crate) fn poll_native_gamepad(
    _main_thread: NonSendMarker,
    mut out: ResMut<NativeGamepadInput>,
) {
    let Some(sample) = autoreleasepool(|_| sample_controller()) else {
        out.update(false, [0.0; 2], [0.0; 2], 0);
        return;
    };
    if !out.connected {
        diag::info!(Input, "native macOS GameController fallback active");
    }
    out.update(true, sample.move_axis, sample.look_axis, sample.buttons);
}

#[cfg(target_os = "macos")]
type MouseMovedBlock = RcBlock<dyn Fn(*mut AnyObject, f32, f32)>;

#[cfg(target_os = "macos")]
thread_local! {
    /// Movement the `mouseMovedHandler` blocks have delivered since the last
    /// poll. GameController calls them on the main queue, i.e. this thread.
    static MOUSE_DELTA: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    /// Every `GCMouse` a handler is installed on, with the block kept alive.
    static MOUSE_HOOKS: RefCell<Vec<(usize, MouseMovedBlock)>> = const { RefCell::new(Vec::new()) };
}

#[cfg(target_os = "macos")]
pub(crate) fn poll_native_mouse(_main_thread: NonSendMarker, mut out: ResMut<NativeMouseInput>) {
    let buttons = autoreleasepool(|_| sample_mice());
    let delta = MOUSE_DELTA.with(|delta| delta.replace([0.0; 2]));
    let Some((left, right, middle)) = buttons else {
        *out = NativeMouseInput::default();
        return;
    };
    if !out.available {
        diag::info!(Input, "native macOS GCMouse present");
    }
    let delivered = delta != [0.0; 2] || left || right || middle;
    if delivered && !out.delivering {
        diag::info!(Input, "native macOS GCMouse delivering input");
    }
    *out = NativeMouseInput {
        available: true,
        delivering: out.delivering || delivered,
        left,
        right,
        middle,
        delta,
    };
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn poll_native_mouse(mut out: ResMut<frame::NativeMouseInput>) {
    *out = frame::NativeMouseInput::default();
}

/// Every connected mouse, not just `GCMouse.current`: that is the most recently
/// *connected* device (often the built-in trackpad), while the player may be
/// using another one. Buttons are OR-ed across devices.
#[cfg(target_os = "macos")]
fn sample_mice() -> Option<(bool, bool, bool)> {
    // SAFETY: called only from `poll_native_mouse`, pinned to the main thread
    // inside an autorelease pool. Every nullable result is checked.
    unsafe {
        let class = AnyClass::get(c"GCMouse")?;
        let mice: *mut AnyObject = msg_send![class, mice];
        let mice = mice.as_ref()?;
        let count: usize = msg_send![mice, count];
        if count == 0 {
            return None;
        }
        let mut live = Vec::with_capacity(count);
        let (mut left, mut right, mut middle) = (false, false, false);
        let button = |input: *mut AnyObject| input.as_ref().is_some_and(|input| pressed(input));
        for index in 0..count {
            let mouse: *mut AnyObject = msg_send![mice, objectAtIndex: index];
            let Some(mouse) = mouse.as_ref() else {
                continue;
            };
            let input: *mut AnyObject = msg_send![mouse, mouseInput];
            let Some(input) = input.as_ref() else {
                continue;
            };
            live.push(mouse as *const AnyObject as usize);
            install_mouse_moved_handler(mouse, input);
            let l: *mut AnyObject = msg_send![input, leftButton];
            let r: *mut AnyObject = msg_send![input, rightButton];
            let m: *mut AnyObject = msg_send![input, middleButton];
            left |= button(l);
            right |= button(r);
            middle |= button(m);
        }
        MOUSE_HOOKS.with(|hooks| hooks.borrow_mut().retain(|(id, _)| live.contains(id)));
        Some((left, right, middle))
    }
}

/// GCMouse reports movement only through a block; install one per mouse and
/// accumulate its deltas until the next poll. Its +y is up, so flip it.
#[cfg(target_os = "macos")]
unsafe fn install_mouse_moved_handler(mouse: &AnyObject, input: &AnyObject) {
    let id = mouse as *const AnyObject as usize;
    MOUSE_HOOKS.with(|hooks| {
        let mut hooks = hooks.borrow_mut();
        if hooks.iter().any(|(current, _)| *current == id) {
            return;
        }
        let block: MouseMovedBlock = RcBlock::new(|_input: *mut AnyObject, dx: f32, dy: f32| {
            MOUSE_DELTA.with(|delta| {
                let [x, y] = delta.get();
                delta.set([x + dx, y - dy]);
            });
        });
        // SAFETY: `input` is a live GCMouseInput and the block matches
        // `void (^)(GCMouseInput *, float, float)`.
        let _: () = unsafe { msg_send![input, setMouseMovedHandler: &*block] };
        hooks.push((id, block));
    });
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn poll_native_gamepad(mut out: ResMut<frame::NativeGamepadInput>) {
    out.update(false, [0.0; 2], [0.0; 2], 0);
}

#[cfg(target_os = "macos")]
struct Sample {
    move_axis: [f32; 2],
    look_axis: [f32; 2],
    buttons: u32,
}

#[cfg(target_os = "macos")]
fn sample_controller() -> Option<Sample> {
    // SAFETY: called only from `poll_native_gamepad`, which is pinned to the
    // main thread inside an autorelease pool. Every nullable Objective-C result
    // is checked before messaging.
    unsafe {
        let class = AnyClass::get(c"GCController")?;
        let controllers: *mut AnyObject = msg_send![class, controllers];
        let controllers = controllers.as_ref()?;
        let count: usize = msg_send![controllers, count];
        let mut profile = None;
        for index in 0..count {
            let controller: *mut AnyObject = msg_send![controllers, objectAtIndex: index];
            let Some(controller) = controller.as_ref() else {
                continue;
            };
            let extended: *mut AnyObject = msg_send![controller, extendedGamepad];
            if let Some(extended) = extended.as_ref() {
                profile = Some(extended);
                break;
            }
        }
        let profile = profile?;

        let left: *mut AnyObject = msg_send![profile, leftThumbstick];
        let right: *mut AnyObject = msg_send![profile, rightThumbstick];
        let move_axis = stick(left.as_ref()?)?;
        let look_axis = stick(right.as_ref()?)?;

        let mut buttons = 0;
        macro_rules! button {
            ($selector:ident, $bit:expr) => {{
                let input: *mut AnyObject = msg_send![profile, $selector];
                if input.as_ref().is_some_and(|input| pressed(input)) {
                    buttons |= $bit;
                }
            }};
        }
        button!(buttonA, GAMEPAD_SOUTH);
        button!(buttonB, GAMEPAD_EAST);
        button!(buttonX, GAMEPAD_WEST);
        button!(buttonY, GAMEPAD_NORTH);
        button!(leftShoulder, GAMEPAD_LEFT_SHOULDER);
        button!(rightShoulder, GAMEPAD_RIGHT_SHOULDER);
        button!(leftTrigger, GAMEPAD_LEFT_TRIGGER);
        button!(rightTrigger, GAMEPAD_RIGHT_TRIGGER);
        button!(leftThumbstickButton, GAMEPAD_LEFT_THUMB);
        button!(rightThumbstickButton, GAMEPAD_RIGHT_THUMB);
        // Back/View/Options and Start/Menu can be bound to a macOS system
        // gesture (screenshot, recording, Game Center); while that gesture
        // is enabled GameController holds the press back until it knows the
        // gesture was not meant, so the scoreboard opened late on a pad.
        // Opt these two out so a press arrives at once, as a key does.
        for selector in [objc2::sel!(buttonOptions), objc2::sel!(buttonMenu)] {
            let responds: bool = msg_send![profile, respondsToSelector: selector];
            if responds {
                let input: *mut AnyObject = msg_send![profile, performSelector: selector];
                if let Some(input) = input.as_ref() {
                    disable_system_gesture(input);
                }
            }
        }
        button!(buttonOptions, GAMEPAD_SELECT);
        button!(buttonMenu, GAMEPAD_START);
        // DualSense / DualShock: a touchpad click is Back too (scoreboard),
        // as Share is. Other profiles have no `touchpadButton`.
        let touchpad_sel = objc2::sel!(touchpadButton);
        let has_touchpad: bool = msg_send![profile, respondsToSelector: touchpad_sel];
        if has_touchpad {
            let input: *mut AnyObject = msg_send![profile, performSelector: touchpad_sel];
            if input.as_ref().is_some_and(|input| pressed(input)) {
                buttons |= GAMEPAD_SELECT;
            }
        }

        let dpad: *mut AnyObject = msg_send![profile, dpad];
        if let Some(dpad) = dpad.as_ref() {
            macro_rules! direction {
                ($selector:ident, $bit:expr) => {{
                    let input: *mut AnyObject = msg_send![dpad, $selector];
                    if input.as_ref().is_some_and(|input| pressed(input)) {
                        buttons |= $bit;
                    }
                }};
            }
            direction!(up, GAMEPAD_DPAD_UP);
            direction!(down, GAMEPAD_DPAD_DOWN);
            direction!(left, GAMEPAD_DPAD_LEFT);
            direction!(right, GAMEPAD_DPAD_RIGHT);
        }

        Some(Sample {
            move_axis,
            look_axis,
            buttons,
        })
    }
}

/// `GCSystemGestureStateDisabled`: the element's system gesture is off, so
/// its presses are delivered at once (macOS 11+).
#[cfg(target_os = "macos")]
const GC_SYSTEM_GESTURE_STATE_DISABLED: isize = 2;

#[cfg(target_os = "macos")]
unsafe fn disable_system_gesture(input: &AnyObject) {
    // SAFETY: `input` is a live GCControllerElement; both selectors are
    // checked before they are sent (older macOS has neither).
    unsafe {
        let bound_sel = objc2::sel!(isBoundToSystemGesture);
        let set_sel = objc2::sel!(setPreferredSystemGestureState:);
        let has_bound: bool = msg_send![input, respondsToSelector: bound_sel];
        let has_set: bool = msg_send![input, respondsToSelector: set_sel];
        if !has_bound || !has_set {
            return;
        }
        let bound: bool = msg_send![input, isBoundToSystemGesture];
        if !bound {
            return;
        }
        let state: isize = msg_send![input, preferredSystemGestureState];
        if state != GC_SYSTEM_GESTURE_STATE_DISABLED {
            let _: () = msg_send![input, setPreferredSystemGestureState: GC_SYSTEM_GESTURE_STATE_DISABLED];
            diag::info!(Input, "pad: system gesture disabled on a menu button (no press delay)");
        }
    }
}

#[cfg(target_os = "macos")]
unsafe fn stick(stick: &AnyObject) -> Option<[f32; 2]> {
    let x: *mut AnyObject = unsafe { msg_send![stick, xAxis] };
    let y: *mut AnyObject = unsafe { msg_send![stick, yAxis] };
    Some([unsafe { axis_value(x.as_ref()?) }, unsafe {
        axis_value(y.as_ref()?)
    }])
}

#[cfg(target_os = "macos")]
unsafe fn axis_value(axis: &AnyObject) -> f32 {
    unsafe { msg_send![axis, value] }
}

#[cfg(target_os = "macos")]
unsafe fn pressed(button: &AnyObject) -> bool {
    unsafe { msg_send![button, isPressed] }
}

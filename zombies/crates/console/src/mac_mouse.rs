//! The mouse read straight from the device through Apple's GameController
//! framework (jmod's `mac_gamepad.rs`). macOS hands its own mouse events to the
//! window unevenly, some frames none and the next two frames' worth, which
//! shows as a jittery view however high the frame rate is.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use block2::RcBlock;
use objc2::{
    msg_send,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject},
};
use std::cell::{Cell, RefCell};

#[link(name = "GameController", kind = "framework")]
unsafe extern "C" {}

/// Movement since the last frame, +x right and +y down as the window's events.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct NativeMouse {
    available: bool,
    /// Sticky: some mouse has reported movement. Until then the framework may
    /// be there yet silent.
    delivering: bool,
    delta: [f32; 2],
}

/// Tells when the device goes silent while the window still sees movement.
#[derive(Default)]
pub(crate) struct MouseWatch {
    silent_frames: u32,
    disabled: bool,
}

impl MouseWatch {
    const SILENT_LIMIT: u32 = 20;

    /// This frame's movement: the device's, or the window's when the device
    /// cannot be trusted.
    pub(crate) fn motion(&mut self, window: Vec2, native: &NativeMouse) -> Vec2 {
        if !native.available || !native.delivering {
            *self = Self::default();
            return window;
        }
        if native.delta != [0.0; 2] {
            *self = Self::default();
        } else if !self.disabled && window != Vec2::ZERO {
            self.silent_frames += 1;
            if self.silent_frames >= Self::SILENT_LIMIT {
                self.disabled = true;
                diag::warn!(Input, "GCMouse silent; using the window's mouse events");
            }
        }
        if self.disabled {
            window
        } else {
            Vec2::from_array(native.delta)
        }
    }
}

type MouseMovedBlock = RcBlock<dyn Fn(*mut AnyObject, f32, f32)>;

thread_local! {
    /// Movement the `mouseMovedHandler` blocks have delivered since the last
    /// poll. GameController calls them on the main queue, i.e. this thread.
    static MOUSE_DELTA: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    /// Every `GCMouse` a handler is installed on, with the block kept alive.
    static MOUSE_HOOKS: RefCell<Vec<(usize, MouseMovedBlock)>> = const { RefCell::new(Vec::new()) };
}

/// `NonSendMarker` pins this to the main thread, where GameController delivers.
pub(crate) fn poll(_main_thread: NonSendMarker, mut out: ResMut<NativeMouse>) {
    let available = autoreleasepool(|_| hook_mice());
    let delta = MOUSE_DELTA.with(|delta| delta.replace([0.0; 2]));
    let delivering = available && (out.delivering || delta != [0.0; 2]);
    if delivering && !out.delivering {
        diag::info!(Input, "mouse read straight from the device");
    }
    *out = NativeMouse {
        available,
        delivering,
        delta,
    };
}

/// Every connected mouse, not just `GCMouse.current`: that is the most recently
/// *connected* device (often the built-in trackpad), while the player may be
/// using another one.
fn hook_mice() -> bool {
    // SAFETY: called only from `poll`, pinned to the main thread inside an
    // autorelease pool. Every nullable result is checked.
    unsafe {
        let Some(class) = AnyClass::get(c"GCMouse") else {
            return false;
        };
        let mice: *mut AnyObject = msg_send![class, mice];
        let Some(mice) = mice.as_ref() else {
            return false;
        };
        let count: usize = msg_send![mice, count];
        let mut live = Vec::with_capacity(count);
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
        }
        MOUSE_HOOKS.with(|hooks| hooks.borrow_mut().retain(|(id, _)| live.contains(id)));
        !live.is_empty()
    }
}

/// GCMouse reports movement only through a block; install one per mouse and
/// accumulate its deltas until the next poll. Its +y is up, so flip it.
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

#[cfg(test)]
#[test]
fn window_events_take_over_while_the_device_is_silent() {
    let mut watch = MouseWatch::default();
    let quiet = NativeMouse {
        available: true,
        delivering: true,
        delta: [0.0; 2],
    };
    assert_eq!(watch.motion(Vec2::X, &quiet), Vec2::ZERO);
    for _ in 0..MouseWatch::SILENT_LIMIT {
        watch.motion(Vec2::X, &quiet);
    }
    assert_eq!(watch.motion(Vec2::X, &quiet), Vec2::X);
    let moving = NativeMouse {
        delta: [3.0, 0.0],
        ..quiet
    };
    assert_eq!(watch.motion(Vec2::X, &moving), Vec2::new(3.0, 0.0));
    assert_eq!(watch.motion(Vec2::X, &NativeMouse::default()), Vec2::X);
}

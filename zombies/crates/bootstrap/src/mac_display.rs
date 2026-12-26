//! Opens the window on the monitor chosen in jmod's launcher
//! (`JMOD_MONITOR_ID`).

use bevy::{ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::{NSNumber, NSPoint, ns_string};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn native_window(window: &winit::window::Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // The Winit handle borrows the live AppKit view for this call, on the
    // AppKit main thread. NSView::window returns a retained NSWindow.
    unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()
}

fn display_id(screen: &NSScreen) -> Option<u32> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    Some(number.downcast::<NSNumber>().ok()?.unsignedIntValue())
}

fn move_to_display(window: &winit::window::Window, id: u32) -> bool {
    let Some(window) = native_window(window) else {
        return false;
    };
    let Some(main) = MainThreadMarker::new() else {
        return false;
    };
    let screens = NSScreen::screens(main);
    let Some(screen) = screens.iter().find(|screen| display_id(screen) == Some(id)) else {
        return false;
    };
    let visible = screen.visibleFrame();
    let size = window.frame().size;
    window.setFrameOrigin(NSPoint::new(
        visible.origin.x + ((visible.size.width - size.width) / 2.0).max(0.0),
        visible.origin.y + ((visible.size.height - size.height) / 2.0).max(0.0),
    ));
    true
}

pub(crate) fn open_on_chosen_display(
    _main_thread: NonSendMarker,
    window: Query<Entity, With<PrimaryWindow>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let Ok(entity) = window.single() else { return };
    bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(entity) else {
            return;
        };
        *done = true;
        let Some(id) = std::env::var("JMOD_MONITOR_ID")
            .ok()
            .and_then(|id| id.parse().ok())
        else {
            return;
        };
        if move_to_display(window, id) {
            diag::info!(Launch, "window opened on display {id}");
        } else {
            diag::warn!(Launch, "display {id} is not connected; keeping this one");
        }
    });
}

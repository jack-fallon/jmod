//! Selects the launch display and refreshes the Metal surface when the
//! window changes screens, including between equal-sized displays.

use bevy::{
    ecs::system::NonSendMarker,
    prelude::*,
    render::{Extract, view::ExtractedWindows},
    window::PrimaryWindow,
};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::{NSNumber, NSPoint, ns_string};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Resource, Default)]
pub(crate) struct DisplayState {
    current: Option<u32>,
}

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

pub(crate) fn track_display(
    _main_thread: NonSendMarker,
    window: Query<Entity, With<PrimaryWindow>>,
    mut display: ResMut<DisplayState>,
    mut launch_positioned: Local<bool>,
) {
    let Ok(entity) = window.single() else { return };
    bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(entity) else {
            return;
        };
        if !*launch_positioned {
            *launch_positioned = true;
            if let Some(id) = std::env::var("JMOD_MONITOR_ID")
                .ok()
                .and_then(|id| id.parse().ok())
            {
                if !move_to_display(window, id) {
                    diag::warn!(
                        Launch,
                        "startup display {id} unavailable; keeping the current display"
                    );
                }
            }
        }
        // Use the actual NSScreen ID. Winit round-trips through a display
        // UUID, which can collapse two displays with the same reported UUID.
        if let Some(id) = native_window(window)
            .and_then(|window| window.screen())
            .and_then(|screen| display_id(&screen))
        {
            if display.current != Some(id) {
                diag::info!(Launch, "window is on display {id}");
                display.current = Some(id);
            }
        }
    });
}

pub(crate) fn refresh_display_surface(
    display: Extract<Res<DisplayState>>,
    mut windows: ResMut<ExtractedWindows>,
    mut observed: Local<Option<(Entity, u32)>>,
) {
    let Some((entity, id)) = windows.primary.zip(display.current) else {
        return;
    };
    let Some(window) = windows.windows.get_mut(&entity) else {
        return;
    };
    if observed.is_some_and(|old| old != (entity, id)) {
        // A drag between monitors can preserve both the backbuffer size and
        // the user's present mode. Reapply that mode to the destination layer.
        window.present_mode_changed = true;
    }
    *observed = Some((entity, id));
}

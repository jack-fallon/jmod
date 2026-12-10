use bevy::prelude::*;

/// The portal gun: two portals on flat surfaces that carry the local player
/// from one to the other. Toggled from the Sandbox spawn menu, the N menu or
/// the `portalgun` command; `render_anim::portal` places them and moves the
/// player, the console overlay draws them.
#[derive(Resource, Default)]
pub struct PortalMode {
    /// Wanted on (the gun out); kept across deaths.
    pub enabled: bool,
    pub toggle_requested: bool,
    /// Placing and carrying this frame (enabled, alive, hosting).
    pub active: bool,
    /// Blue (0) and orange (1).
    pub portals: [Option<PortalPlacement>; 2],
    /// `portalgun clear`: both closed.
    pub clear_requested: bool,
    /// What just happened ("NO SURFACE"), and seconds since.
    pub flash: Option<(String, f32)>,
    /// The last shot, for `portalgun status`.
    pub status: String,
    /// `portalgun fire 0|1`: a shot for scripts, as if clicked.
    pub script_fire: Option<usize>,
    /// Each portal's front can be seen from the eye (nothing in between).
    pub visible: [bool; 2],
    /// This frame draws the view through a portal instead of the player's:
    /// overlays keep last frame's picture.
    pub virtual_frame: bool,
}

/// A portal, in IW4 units: its centre, the way out of its surface, and its
/// up (the long axis).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalPlacement {
    pub origin: [f32; 3],
    pub normal: [f32; 3],
    pub up: [f32; 3],
}

/// Half a portal's width and height (Portal's 64 x 112 units, near enough).
pub const PORTAL_HALF_WIDTH: f32 = 32.0;
pub const PORTAL_HALF_HEIGHT: f32 = 54.0;

impl PortalPlacement {
    pub fn centre(&self) -> Vec3 {
        Vec3::from_array(self.origin)
    }

    pub fn normal_vec(&self) -> Vec3 {
        Vec3::from_array(self.normal)
    }

    pub fn up_vec(&self) -> Vec3 {
        Vec3::from_array(self.up)
    }

    /// Right-handed with the normal: right = up x normal.
    pub fn right_vec(&self) -> Vec3 {
        self.up_vec().cross(self.normal_vec())
    }
}

/// A direction carried from one portal to the other: going into `from` comes
/// out of `to`, turned half round the portal's up axis (Portal64 `portal.c`).
pub fn carry_direction(from: &PortalPlacement, to: &PortalPlacement, v: Vec3) -> Vec3 {
    -to.normal_vec() * v.dot(from.normal_vec()) - to.right_vec() * v.dot(from.right_vec()) + to.up_vec() * v.dot(from.up_vec())
}

/// A point carried the same way.
pub fn carry_point(from: &PortalPlacement, to: &PortalPlacement, p: Vec3) -> Vec3 {
    to.centre() + carry_direction(from, to, p - from.centre())
}

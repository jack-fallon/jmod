use bevy::prelude::*;
use hud_iw4::{AppliedRect, ScreenPlacement};

const SQUARE_PIXELS: f32 = 1.0;

#[derive(Resource, Clone, Copy, Debug)]
pub struct Hud2dSurface {
    width: f32,
    height: f32,
    /// Screen pixels to a HUD pixel (2 on a Retina display).
    density: f32,
    place: ScreenPlacement,
}

impl Default for Hud2dSurface {
    fn default() -> Self {
        Self::new(0.0, 0.0)
    }
}

impl Hud2dSurface {
    pub fn new(width: f32, height: f32) -> Self {
        let (width_px, height_px) = (width.max(1.0), height.max(1.0));
        // Elements anchored to the user area keep to the HUD Style's safe
        // area: the whole screen on PC, the title-safe area on console.
        let safe = crate::presentation_scale::hud_safe_area();
        let mut place = ScreenPlacement::setup(
            0.0,
            0.0,
            width_px,
            height_px,
            width_px,
            height_px,
            hud_iw4::SAFE_AREA_DEFAULT,
            hud_iw4::SAFE_AREA_DEFAULT,
            safe,
            safe,
            SQUARE_PIXELS,
        );
        // HUD Scale: anchored elements keep their anchor and scale their offset
        // and size from it.
        let scale = crate::presentation_scale::hud_scale();
        for axis in 0..2 {
            place.scale_virtual_to_real[axis] *= scale;
            place.scale_real_to_virtual[axis] /= scale;
        }
        Self {
            width,
            height,
            density: 1.0,
            place,
        }
    }

    pub fn density(&self) -> f32 {
        self.density
    }

    pub fn is_ready(&self) -> bool {
        self.width > 1.0 && self.height > 1.0
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn apply_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        horz_align: i32,
        vert_align: i32,
    ) -> AppliedRect {
        self.place.apply_rect(x, y, w, h, horz_align, vert_align)
    }

    /// Projects a world point to HUD pixels. `Camera::world_to_viewport`
    /// answers in the camera's own viewport, which is the 3D render target
    /// (its size follows the render-scale setting), not the window the HUD
    /// draws in; a point is moved by its fraction across that viewport.
    pub fn world_to_hud(
        &self,
        camera: &Camera,
        transform: &GlobalTransform,
        point: Vec3,
    ) -> Option<Vec2> {
        let pixel = camera.world_to_viewport(transform, point).ok()?;
        let viewport = camera.logical_viewport_size()?;
        if viewport.x <= 0.0 || viewport.y <= 0.0 {
            return None;
        }
        Some(pixel / viewport * Vec2::new(self.width, self.height))
    }

    pub fn scale_virtual_to_real(&self) -> [f32; 2] {
        self.place.scale_virtual_to_real
    }

    pub fn placement(&self) -> &ScreenPlacement {
        &self.place
    }
}

pub(crate) fn update_hud_surface(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut surface: ResMut<Hud2dSurface>,
    settings: Res<frame::GameSettings>,
) {
    crate::presentation_scale::set_hud_scale(settings.hud_scale);
    crate::presentation_scale::set_hud_safe_area(settings.hud_safe_area());
    let next = match windows.single() {
        Ok(window) => Hud2dSurface {
            density: window.scale_factor().max(0.1),
            ..Hud2dSurface::new(window.width(), window.height())
        },
        Err(_) => Hud2dSurface::new(0.0, 0.0),
    };
    *surface = next;
}

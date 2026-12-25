//! `JMOD_OFFSCREEN=1`, for test runs: macOS gives a window nobody can see (screen locked, covered
//! by another app) nothing to draw into, so the game's own `screenshot` comes out black. With the
//! switch on, such a frame is drawn into a texture of ours instead. Nothing appears on screen.

use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::view::{ExtractedWindows, prepare_view_attachments, prepare_windows};
use bevy::render::{Render, RenderSystems};

pub fn register(render_app: &mut SubApp) {
    if std::env::var("JMOD_OFFSCREEN").is_ok_and(|v| v == "1") {
        render_app.add_systems(
            Render,
            draw_unseen_windows_offscreen
                .after(prepare_windows)
                .before(prepare_view_attachments)
                .in_set(RenderSystems::PrepareViews),
        );
    }
}

fn draw_unseen_windows_offscreen(
    device: Res<RenderDevice>,
    mut windows: ResMut<ExtractedWindows>,
    mut kept: Local<Option<(u32, u32, TextureFormat, TextureView)>>,
) {
    for window in windows.windows.values_mut() {
        if window.swap_chain_texture_view.is_some() {
            continue;
        }
        let format = window
            .swap_chain_texture_format
            .unwrap_or(TextureFormat::Bgra8UnormSrgb)
            .add_srgb_suffix();
        let (width, height) = (window.physical_width, window.physical_height);
        if !matches!(&*kept, Some((w, h, f, _)) if (*w, *h, *f) == (width, height, format)) {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some("offscreen window"),
                size: Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&TextureViewDescriptor::default());
            *kept = Some((width, height, format, view));
        }
        window.swap_chain_texture_view = kept.as_ref().map(|(.., view)| view.clone());
        window.swap_chain_texture_view_format = Some(format);
    }
}

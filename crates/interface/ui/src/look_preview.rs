//! The outfit preview in the Appearance menu: the outfit under focus
//! (or the mouse), drawn by [`assets::outfit_preview`] into one menu image
//! that turns on its own, or by right-drag and Q / E. A newer pick never
//! waits for an older one: each outfit loads once and is cached, and the
//! picture keeps the last outfit it had until the new one is ready.

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};

use assets::outfit_preview::{PreviewMesh, PreviewState};

use crate::class_setup::ClassSetupScratch;

/// The menu image stem the Appearance popups draw.
pub(crate) const LOOK_PREVIEW_STEM: &str = "outfit_preview";
pub(crate) const WIDTH: u32 = 300;
pub(crate) const HEIGHT: u32 = 400;
/// Degrees a second while nobody turns it.
const SPIN: f32 = 24.0;

#[derive(Resource, Default)]
pub(crate) struct LookPreview {
    handle: Option<Handle<Image>>,
    /// The outfit drawn and its mesh (kept while a newer one loads).
    mesh: Option<(String, Arc<PreviewMesh>)>,
    yaw: f32,
    /// Seconds since the user last turned it.
    idle: f32,
    /// What the image shows: outfit and yaw in whole degrees.
    shown: Option<(String, i32)>,
    rendering: Option<(Task<Vec<u8>>, String, i32)>,
}

/// Which outfit the row under the mouse, else under focus, previews.
fn wanted_key(
    scratch: &ClassSetupScratch,
    focus: Option<&str>,
    hover: Option<&str>,
    catalog: &assets::outfit_catalog::OutfitCatalog,
) -> String {
    use crate::appearance::{LOOK_PAGE, families, visible};
    let Some(edit) = scratch.appearance.as_ref() else {
        return String::new();
    };
    let current = |side: usize| scratch.look[side.min(3)].clone();
    let id = hover
        .filter(|id| id.starts_with("appearance/"))
        .or(focus)
        .unwrap_or_default();
    let index = |prefix: &str| id.strip_prefix(prefix).and_then(|n| n.parse::<usize>().ok());
    // CoD Online: the side's look, its team soldier when it has none (FFA
    // wears Task Force's items).
    if diag::edition::is_cod_online() {
        let side = index("appearance/side/").or(edit.side).unwrap_or(0).min(2);
        let team = if side == 1 { "sc" } else { "tf" };
        let look = current(side);
        return match assets::codol_characters::Look::parse(&look) {
            Some(parsed) if parsed.side == team => look,
            _ => format!("codol:{team}:"),
        };
    }
    if let Some(side) = index("appearance/side/") {
        return current(side);
    }
    let shown = visible(edit, catalog);
    if let Some(item) = index("appearance/item/")
        && let Some((section, name)) = &edit.family
    {
        return shown
            .iter()
            .filter(|outfit| outfit.naming.section == *section && outfit.naming.family == *name)
            .nth(edit.page * LOOK_PAGE + item)
            .map(|outfit| outfit.key.clone())
            .unwrap_or_default();
    }
    if let Some(family) = index("appearance/family/") {
        return families(&shown)
            .get(family)
            .and_then(|family| family.outfits.first())
            .map(|outfit| outfit.key.clone())
            .unwrap_or_default();
    }
    if id == "appearance/default" {
        return String::new();
    }
    edit.side.map(current).unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_look_preview(
    scratch: Res<ClassSetupScratch>,
    focus: Res<crate::nav::Focus>,
    hover: Res<crate::nav::Hover>,
    mut cache: ResMut<crate::retail_menu::MenuImageCache>,
    mut images: ResMut<Assets<Image>>,
    mut preview: ResMut<LookPreview>,
    // It turns while the pause menu holds the match still.
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
) {
    let preview = &mut *preview;
    let handle = preview
        .handle
        .get_or_insert_with(|| images.add(blank_image()))
        .clone();
    if !cache.handles.contains_key(LOOK_PREVIEW_STEM) {
        cache.handles.insert(LOOK_PREVIEW_STEM.to_owned(), handle.clone());
        cache.sizes.insert(LOOK_PREVIEW_STEM.to_owned(), (WIDTH, HEIGHT));
    }
    let Some(edit) = scratch.appearance.as_ref() else {
        preview.rendering = None;
        return;
    };
    let catalog = assets::outfit_catalog::catalog();
    let key = wanted_key(&scratch, focus.widget.as_deref(), hover.widget.as_deref(), &catalog);
    if key.is_empty() {
        preview.mesh = None;
    } else if preview.mesh.as_ref().is_none_or(|(shown, _)| *shown != key) {
        match assets::outfit_preview::request(&key) {
            PreviewState::Ready(mesh) => preview.mesh = Some((key.clone(), mesh)),
            // Keep the last picture while this one loads.
            PreviewState::Loading => {}
            PreviewState::Failed(_) => preview.mesh = None,
        }
    }

    // Turning: right-drag, or Q / E when not typing; else it spins.
    let dt = time.delta_secs();
    let mut turned = false;
    if mouse.pressed(MouseButton::Right) && motion.delta.x != 0.0 {
        preview.yaw += motion.delta.x * 0.5;
        turned = true;
    }
    if !edit.typing {
        let turn = f32::from(keys.pressed(KeyCode::KeyE)) - f32::from(keys.pressed(KeyCode::KeyQ));
        if turn != 0.0 {
            preview.yaw += turn * 120.0 * dt;
            turned = true;
        }
    }
    if turned {
        preview.idle = 0.0;
    } else {
        preview.idle += dt;
        if preview.idle > 2.0 && !scratch.look_still {
            preview.yaw += SPIN * dt;
        }
    }
    preview.yaw = preview.yaw.rem_euclid(360.0);

    // Collect a finished picture.
    if let Some((task, key, yaw)) = preview.rendering.as_mut()
        && let Some(rgba) = future::block_on(future::poll_once(task))
    {
        if let Some(mut image) = images.get_mut(&handle) {
            image.data = Some(rgba);
        }
        preview.shown = Some((key.clone(), *yaw));
        preview.rendering = None;
    }
    if preview.rendering.is_some() {
        return;
    }
    let yaw = preview.yaw.round() as i32;
    match &preview.mesh {
        None => {
            if preview.shown.as_ref().is_some_and(|(shown, _)| !shown.is_empty()) {
                if let Some(mut image) = images.get_mut(&handle) {
                    image.data = Some(vec![0; (WIDTH * HEIGHT * 4) as usize]);
                }
                preview.shown = Some((String::new(), 0));
            }
        }
        Some((key, mesh)) => {
            if preview.shown.as_ref() == Some(&(key.clone(), yaw)) {
                return;
            }
            let mesh = Arc::clone(mesh);
            let task = AsyncComputeTaskPool::get()
                .spawn(async move { assets::outfit_preview::render(&mesh, yaw as f32, WIDTH, HEIGHT) });
            preview.rendering = Some((task, key.clone(), yaw));
        }
    }
}

fn blank_image() -> Image {
    Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (WIDTH * HEIGHT * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}

//! Asset browser thumbnails: each prop photographed in the game's own
//! renderer. "Make thumbnails" places the props one by one high above the
//! map, points the editor camera at each, captures the frame, and keeps the
//! middle of the view as a small PNG in `iw4l-artifacts/sandbox/thumbs/`.
//! The browser shows a prop's picture once it has one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy_egui::egui;

use assets::sandbox::layout;
use assets::sandbox::SandboxPropCatalog;

use super::{Editor, PropOp, PropState};

/// Thumbnail side, pixels.
pub(crate) const SIZE: u32 = 96;
/// Seconds to wait once a placed prop shows before taking its picture (it
/// has to reach the scene and settle; the match ticks 20 times a second).
const SETTLE: f64 = 0.35;
/// Seconds to wait for a prop to show up before skipping it.
const GIVE_UP: f64 = 4.0;
/// Height above the camera's start where the props pose.
const LIFT: f32 = 3000.0;
/// How much of the view's shorter side the picture keeps.
const CROP: f32 = 0.9;
/// Longest an every-map run waits for a map to load.
const LOAD_LIMIT_SECS: f64 = 150.0;
/// A prop this near where one was placed is that one.
const NEAR_SPOT: f32 = 4.0;

pub(crate) fn thumbs_dir() -> PathBuf {
    layout::sandbox_maps_dir().parent().map_or_else(|| "thumbs".into(), |dir| dir.join("thumbs"))
}

fn thumb_path(model: &str) -> PathBuf {
    thumbs_dir().join(format!("{}.png", model.replace(['/', '\\', ':'], "_")))
}

/// What the browser has loaded: a texture per model, or `None` when there is
/// no picture yet.
#[derive(Default)]
pub(crate) struct ThumbCache {
    textures: HashMap<String, Option<egui::TextureHandle>>,
}

impl ThumbCache {
    pub(crate) fn get(&mut self, ctx: &egui::Context, model: &str) -> Option<egui::TextureHandle> {
        self.get_file(ctx, model, &thumb_path(model))
    }

    /// A picture by its own key and file (a prefab's).
    pub(crate) fn get_file(&mut self, ctx: &egui::Context, key: &str, path: &std::path::Path) -> Option<egui::TextureHandle> {
        if let Some(found) = self.textures.get(key) {
            return found.clone();
        }
        let texture = read_png(path).map(|(w, h, rgba)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            ctx.load_texture(format!("thumb:{key}"), image, egui::TextureOptions::LINEAR)
        });
        self.textures.insert(key.to_owned(), texture.clone());
        texture
    }

    /// Forget one model, so its new picture is read.
    pub(crate) fn refresh(&mut self, model: &str) {
        self.textures.remove(model);
    }
}

fn read_png(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()].chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

/// What a picture of a covered or hidden window comes out as: all but black
/// (macOS gives a covered window nothing to draw into).
pub(crate) const BLANK: &str = "blank picture (the game window was covered or hidden)";

fn write_png(path: &std::path::Path, size: u32, rgb: &[u8]) -> Result<(), String> {
    // Every picture has sky behind it; one this dark caught no frame.
    let mean = rgb.iter().map(|&v| u64::from(v)).sum::<u64>() / rgb.len().max(1) as u64;
    if mean < 10 {
        return Err(BLANK.into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size, size);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgb).map_err(|e| e.to_string())
}

/// The middle of the viewport (a square), shrunk to [`SIZE`] by averaging.
fn crop(rgba: &[u8], width: u32, height: u32, centre: [f32; 2], side: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((SIZE * SIZE * 3) as usize);
    let x0 = centre[0] - side * 0.5;
    let y0 = centre[1] - side * 0.5;
    let step = side / SIZE as f32;
    let taps = (step.ceil() as u32).clamp(1, 4);
    for ty in 0..SIZE {
        for tx in 0..SIZE {
            let mut sum = [0u32; 3];
            let mut n = 0;
            for sy in 0..taps {
                for sx in 0..taps {
                    let x = (x0 + (tx as f32 + (sx as f32 + 0.5) / taps as f32) * step) as i64;
                    let y = (y0 + (ty as f32 + (sy as f32 + 0.5) / taps as f32) * step) as i64;
                    if x < 0 || y < 0 || x >= i64::from(width) || y >= i64::from(height) {
                        continue;
                    }
                    let i = ((y as u32 * width + x as u32) * 4) as usize;
                    for c in 0..3 {
                        sum[c] += u32::from(rgba[i + c]);
                    }
                    n += 1;
                }
            }
            for c in sum {
                out.push(c.checked_div(n).unwrap_or(0) as u8);
            }
        }
    }
    out
}

/// The square the picture keeps (points): around the window's middle, where
/// the view is projected from, and inside the 3D view between the panels.
fn picture_square(editor: &Editor) -> (egui::Pos2, f32) {
    let middle = editor.screen.center();
    let view = editor.viewport;
    let room = (middle.x - view.left())
        .min(view.right() - middle.x)
        .min(middle.y - view.top())
        .min(view.bottom() - middle.y)
        .max(16.0);
    (middle, (room * 2.0 * CROP).min(view.width().min(view.height())))
}

#[derive(Clone, Debug)]
enum Stage {
    /// Open the next map of an every-map run.
    NextMap,
    /// Waiting for a map to load (zone, since when it was in the game).
    Loading { zone: String, since: Option<f64>, opened: f64 },
    /// Place the next prop.
    Next,
    /// Waiting for the placed prop to arrive and settle.
    Waiting { def: u16, since: f64, seen: Option<(u32, f64)> },
    /// Its picture is being taken.
    Capturing { def: u16, id: u32 },
}

/// A thumbnail run in progress.
#[derive(Resource, Default)]
pub(crate) struct ThumbBake {
    /// Props still to photograph, by definition.
    pub queue: Vec<u16>,
    pub total: usize,
    stage: Option<Stage>,
    /// Where the camera was before, to put it back.
    camera: Option<super::EditorCamera>,
    spot: Vec3,
    /// Where the last prop was placed: the next waits until it is gone.
    posed: Option<Vec3>,
    /// Filled by the capture observer: done once set.
    done: Arc<Mutex<Option<Result<String, String>>>>,
    /// Pictures written this run (their models), for the browser to reload.
    pub written: Vec<String>,
    /// An every-map run: the maps still to open.
    pub maps: Vec<String>,
    /// Maps done in an every-map run, and how many there were.
    pub maps_total: usize,
    /// Blank pictures per prop, and no picture before this time (the window
    /// is covered: wait for it).
    blank: HashMap<u16, u8>,
    paused_until: f64,
    /// When the prop list last changed as the next map was opened: the new
    /// map's list is one that changed since.
    catalog_tick: Option<u32>,
}

impl ThumbBake {
    pub(crate) fn running(&self) -> bool {
        self.stage.is_some()
    }

    /// Queues every prop without a picture (or all of them, `again`).
    pub(crate) fn start(&mut self, editor: &Editor, catalog: &SandboxPropCatalog, again: bool) {
        self.queue = catalog
            .0
            .iter()
            .enumerate()
            .filter(|(_, d)| again || !thumb_path(&d.name).exists())
            .map(|(i, _)| i as u16)
            .rev()
            .collect();
        self.total = self.queue.len();
        self.camera = Some(editor.camera);
        self.spot = editor.camera.position + Vec3::Z * LIFT;
        self.stage = (!self.queue.is_empty()).then_some(Stage::Next);
        self.written.clear();
        if self.queue.is_empty() {
            diag::info!(Console, "thumbnails: no props without a picture");
        }
    }

    /// Opens every map in turn and photographs the props it has that have no
    /// picture yet.
    pub(crate) fn start_every_map(&mut self, zones: Vec<String>) {
        self.maps = zones;
        self.maps.reverse();
        self.maps_total = self.maps.len();
        self.queue.clear();
        self.camera = None;
        self.written.clear();
        self.stage = (!self.maps.is_empty()).then_some(Stage::NextMap);
    }

    pub(crate) fn stop(&mut self, editor: &mut Editor) {
        self.maps.clear();
        self.queue.clear();
        self.stage = None;
        if let Some(camera) = self.camera.take() {
            editor.camera = camera;
        }
    }
}

/// Points the camera at a box so it fills the square a picture keeps,
/// looking down at it from a front corner.
pub(crate) fn aim_at(editor: &mut Editor, lo: [f32; 3], hi: [f32; 3]) {
    let centre = Vec3::from_array(std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5));
    let radius = (Vec3::from_array(hi) - Vec3::from_array(lo)).length().max(16.0) * 0.5;
    let (_, side) = picture_square(editor);
    let fov = editor.fov.to_radians().clamp(0.4, 2.4);
    let kept = (side / editor.screen.width().max(1.0)).clamp(0.05, 1.0);
    let half_tan = (fov * 0.5).tan() * kept;
    let distance = radius / half_tan.atan().sin() * 1.05;
    let dir = Vec3::new(-0.75, -0.45, 0.5).normalize();
    let eye = centre + dir * distance;
    let look = (centre - eye).normalize();
    editor.camera.position = eye;
    editor.camera.yaw = look.y.atan2(look.x);
    editor.camera.pitch = look.z.clamp(-1.0, 1.0).asin();
}

/// A picture of a prefab just saved: the view framed on it, taken once it
/// has drawn.
pub(crate) struct PrefabShot {
    pub name: String,
    /// Where it goes (a prefab's own picture when none).
    pub path: Option<PathBuf>,
    pub since: Option<f64>,
    /// The selection, put back after (its outlines stay out of the picture).
    pub selection: Vec<super::Sel>,
    pub done: Arc<Mutex<Option<Result<String, String>>>>,
    pub taken: bool,
}

/// Takes a saved prefab's picture.
pub(crate) fn shoot_prefab(
    mut commands: Commands,
    mut editor: ResMut<Editor>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    time: Res<Time<Real>>,
) {
    let now = time.elapsed_secs_f64();
    let Some(mut shot) = editor.prefab_shot.take() else { return };
    let since = *shot.since.get_or_insert(now);
    if !shot.taken {
        if now - since < 0.5 {
            editor.prefab_shot = Some(shot);
            return;
        }
        let Ok(window) = windows.single() else { return };
        let scale = window.scale_factor();
        let (middle, side) = picture_square(&editor);
        let centre = [middle.x * scale, middle.y * scale];
        let side = side * scale;
        let path = shot.path.clone().unwrap_or_else(|| layout::prefab_picture_path(&shot.name));
        let done = shot.done.clone();
        let key = format!("prefab:{}", shot.name);
        commands.spawn(Screenshot::primary_window()).observe(move |captured: On<ScreenshotCaptured>| {
            let result = captured
                .event()
                .image
                .clone()
                .try_into_dynamic()
                .map_err(|e| e.to_string())
                .and_then(|image| {
                    let rgba = image.to_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    write_png(&path, SIZE, &crop(rgba.as_raw(), w, h, centre, side)).map(|_| key.clone())
                });
            *done.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
        });
        shot.taken = true;
        editor.prefab_shot = Some(shot);
        return;
    }
    let result = shot.done.lock().unwrap_or_else(|p| p.into_inner()).take();
    match result {
        None => editor.prefab_shot = Some(shot),
        Some(result) => {
            editor.selection = shot.selection;
            match result {
                Ok(key) => editor.thumbs.refresh(&key),
                Err(e) => diag::warn!(Console, "prefab picture not saved — {e}"),
            }
        }
    }
}

/// Runs a thumbnail run a step a frame.
pub(crate) fn bake_thumbnails(
    mut commands: Commands,
    mut bake: ResMut<ThumbBake>,
    mut editor: ResMut<Editor>,
    catalog: Option<Res<SandboxPropCatalog>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    time: Res<Time<Real>>,
    (identity, screen, mut queue, mut failed): (
        Option<Res<frame::LaunchIdentity>>,
        Option<Res<frame::AppScreen>>,
        ResMut<crate::ConsoleQueue>,
        MessageReader<frame::MapLoadFailed>,
    ),
) {
    // A load that failed (no drawable world…) since the last frame.
    let load_failed = failed.read().last().map(|f| f.zone.clone());
    let Some(stage) = bake.stage.clone() else { return };
    let now = time.elapsed_secs_f64();
    match &stage {
        Stage::NextMap => {
            let Some(zone) = bake.maps.pop() else {
                let n = bake.maps_total;
                bake.stop(&mut editor);
                editor.status = format!("pictures done for all {n} maps");
                diag::info!(Console, "thumbnails: pictures done for all {n} maps");
                return;
            };
            let done = bake.maps_total - bake.maps.len();
            editor.status = format!("photographing every map: opening {zone} ({done} of {}) — Esc stops after this map", bake.maps_total);
            diag::info!(Console, "thumbnails: every map — opening {zone}");
            queue.push_line(&format!("map {zone}"));
            bake.catalog_tick = catalog.as_ref().map(|c| c.last_changed().get());
            bake.stage = Some(Stage::Loading { zone, since: None, opened: now });
            return;
        }
        Stage::Loading { zone, since, opened } => {
            // An NX1 map answers to `nx1:mp_nx_x` or its stem.
            let bare = |z: &str| z.trim_start_matches("nx1:").to_ascii_lowercase();
            let here = identity.as_deref().is_some_and(|id| bare(&id.zone) == bare(zone))
                && screen.as_deref().is_some_and(|s| matches!(s, frame::AppScreen::InGame | frame::AppScreen::ClassSelect))
                // This map's props, not the last map's still standing.
                && catalog.as_ref().is_some_and(|c| Some(c.last_changed().get()) != bake.catalog_tick);
            match (here, since) {
                (true, None) => bake.stage = Some(Stage::Loading { zone: zone.clone(), since: Some(now), opened: *opened }),
                // A map whose load failed (no drawable world…) is left out at
                // once.
                (false, _) if load_failed.is_some() => {
                    diag::warn!(Console, "thumbnails: {zone} failed to load; skipped");
                    bake.stage = Some(Stage::NextMap);
                }
                // A map that never finishes loading is left out.
                (false, _) if now - opened > LOAD_LIMIT_SECS => {
                    diag::warn!(Console, "thumbnails: {zone} did not load in {LOAD_LIMIT_SECS:.0}s; skipped");
                    bake.stage = Some(Stage::NextMap);
                }
                // Settled: the props have arrived.
                (true, Some(at)) if now - at > 4.0 => {
                    editor.active = true;
                    let Some(catalog) = catalog else { return };
                    bake.start(&editor, &catalog, false);
                    let left = bake.total;
                    if bake.stage.is_none() {
                        bake.stage = Some(Stage::NextMap);
                    }
                    diag::info!(Console, "thumbnails: {zone}: {left} props without a picture");
                }
                _ => {}
            }
            return;
        }
        _ => {}
    }
    if !editor.active {
        bake.stop(&mut editor);
        return;
    }
    let Some(catalog) = catalog else { return };
    let spot = bake.spot;
    // Nothing selected or being placed: no outlines over the picture.
    editor.selection.clear();
    editor.placing = None;
    match stage {
        Stage::NextMap | Stage::Loading { .. } => {}
        Stage::Next => {
            // Waiting for a covered window to come back.
            if now < bake.paused_until {
                return;
            }
            // The last one must be gone from the view first.
            if let Some(posed) = bake.posed
                && editor.props.iter().any(|p| (Vec3::from_array(p.origin) - posed).length() < NEAR_SPOT)
            {
                return;
            }
            let Some(def) = bake.queue.pop() else {
                if !bake.maps.is_empty() {
                    bake.stage = Some(Stage::NextMap);
                    return;
                }
                let total = bake.total;
                let every = bake.maps_total > 0;
                bake.stop(&mut editor);
                editor.status = if every { "pictures done for every map".into() } else { format!("thumbnails done ({total})") };
                diag::info!(Console, "thumbnails done ({total})");
                return;
            };
            let Some(d) = catalog.0.get(usize::from(def)) else { return };
            // Stand it on the spot, its middle at the spot.
            let mid = [0, 1, 2].map(|a| (d.mins[a] + d.maxs[a]) * 0.5);
            let origin = [spot.x - mid[0], spot.y - mid[1], spot.z - mid[2]];
            let prop = PropState { id: 0, def, origin, angles: [0.0, 0.0, 0.0], scale: sim::SANDBOX_PROP_SCALE_ONE };
            editor.ops.push(PropOp::Place { prop, select: false, replaces: None });
            bake.posed = Some(Vec3::from_array(origin));
            // Back far enough to fit it, a little below it looking up, so the
            // sky is all that is behind it.
            // Its bounding sphere fits the square the picture keeps.
            let half = Vec3::from_array([0, 1, 2].map(|a| (d.maxs[a] - d.mins[a]) * 0.5));
            let radius = half.length().max(8.0);
            let (_, side) = picture_square(&editor);
            let fov = editor.fov.to_radians().clamp(0.4, 2.4);
            let kept = (side / editor.screen.width().max(1.0)).clamp(0.05, 1.0);
            let half_tan = (fov * 0.5).tan() * kept;
            let distance = radius / half_tan.atan().sin() * 1.05;
            let dir = Vec3::new(-0.85, -0.4, -0.3).normalize();
            let eye = spot + dir * distance;
            let look = (spot - eye).normalize();
            editor.camera.position = eye;
            editor.camera.yaw = look.y.atan2(look.x);
            editor.camera.pitch = look.z.clamp(-1.0, 1.0).asin();
            bake.stage = Some(Stage::Waiting { def, since: now, seen: None });
        }
        Stage::Waiting { def, since, seen } => {
            let posed = bake.posed.unwrap_or(spot);
            let found = editor
                .props
                .iter()
                .find(|p| p.def == def && (Vec3::from_array(p.origin) - posed).length() < NEAR_SPOT)
                .map(|p| p.id);
            match (found, seen) {
                (Some(id), None) => bake.stage = Some(Stage::Waiting { def, since, seen: Some((id, now)) }),
                (Some(id), Some((_, at))) if now - at >= SETTLE => {
                    let Ok(window) = windows.single() else { return };
                    let scale = window.scale_factor();
                    let (middle, side) = picture_square(&editor);
                    let centre = [middle.x * scale, middle.y * scale];
                    let side = side * scale;
                    let done = bake.done.clone();
                    let model = catalog.0[usize::from(def)].name.clone();
                    *done.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    commands.spawn(Screenshot::primary_window()).observe(move |captured: On<ScreenshotCaptured>| {
                        let result = captured
                            .event()
                            .image
                            .clone()
                            .try_into_dynamic()
                            .map_err(|e| e.to_string())
                            .and_then(|image| {
                                let rgba = image.to_rgba8();
                                let (w, h) = (rgba.width(), rgba.height());
                                let rgb = crop(rgba.as_raw(), w, h, centre, side);
                                write_png(&thumb_path(&model), SIZE, &rgb).map(|_| model.clone())
                            });
                        *done.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
                    });
                    bake.stage = Some(Stage::Capturing { def, id });
                }
                (None, _) if now - since > GIVE_UP => {
                    diag::warn!(Console, "thumbnails: prop {def} never showed; skipped");
                    bake.stage = Some(Stage::Next);
                }
                _ => {}
            }
        }
        Stage::Capturing { def, id } => {
            let result = bake.done.lock().unwrap_or_else(|p| p.into_inner()).take();
            let Some(result) = result else { return };
            match result {
                Ok(model) => {
                    bake.blank.remove(&def);
                    bake.written.push(model);
                }
                // Tried again after a pause, three times at most.
                Err(e) if e == BLANK => {
                    let tries = bake.blank.entry(def).or_insert(0);
                    *tries += 1;
                    if *tries < 3 {
                        bake.queue.push(def);
                        bake.paused_until = now + 5.0;
                        editor.status = "pictures paused: the game window is covered or hidden — uncover it".into();
                    } else {
                        diag::warn!(Console, "thumbnails: prop {def} came out blank 3 times; skipped");
                    }
                }
                Err(e) => diag::warn!(Console, "thumbnails: prop {def} not saved — {e}"),
            }
            editor.ops.push(PropOp::Remove(id));
            let left = bake.queue.len();
            editor.status = format!("making thumbnails: {} of {} (Esc stops)", bake.total - left, bake.total);
            bake.stage = Some(Stage::Next);
        }
    }
}

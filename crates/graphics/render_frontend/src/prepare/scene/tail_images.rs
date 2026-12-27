//! Textures nobody has seen yet stay small. A match holds the guns and outfits
//! of every game, and their textures came to four gigabytes on the GPU though a
//! match shows a few dozen. So all but the map's own arrive by their small mips
//! (`world_images`), and get the rest here the first time one is drawn.

use std::sync::{Arc, Mutex, mpsc};

use bevy::prelude::*;

use super::world_images::ResidentGpuImages;
use crate::assemble::drawsurf::RuntimeImageHandles;

/// The widest an unseen texture is.
pub(super) const TAIL: u32 = 64;
/// How much is put on the GPU in one frame.
const FRAME_BYTES: usize = 48 << 20;
/// Frames a map may show without a report of what it draws before every texture is
/// filled in: some maps are not drawn by the pass that reports.
const UNREPORTED_FRAMES: u32 = 120;

/// `JMOD_WHOLE_TEXTURES=1` loads every texture whole, to compare pictures.
pub(super) fn off() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var_os("JMOD_WHOLE_TEXTURES").is_some())
}

type Whole = (AssetId<Image>, Image);

pub(crate) struct Filling {
    send: mpsc::Sender<Whole>,
    ready: Mutex<mpsc::Receiver<Whole>>,
    generation: u64,
    reported: bool,
    unreported: u32,
}

impl Default for Filling {
    fn default() -> Self {
        let (send, ready) = mpsc::channel();
        Self { send, ready: Mutex::new(ready), generation: 0, reported: false, unreported: 0 }
    }
}

pub(crate) fn fill_drawn_images(
    mut state: Local<Filling>,
    handles: Option<Res<RuntimeImageHandles>>,
    load: Option<Res<assets::MapLoadProcess>>,
    mut resident: ResMut<ResidentGpuImages>,
    mut images: ResMut<Assets<Image>>,
) {
    let drawn = assets::image_handles::take_drawn();
    let Some(handles) = handles else {
        return;
    };
    let any_drawn = !drawn.is_empty();
    let send = state.send.clone();
    let fetch = |id: AssetId<Image>, picture: Arc<assets::Picture>| {
        let send = send.clone();
        assets::load_pool()
            .spawn(async move {
                let _ = send.send((id, picture.to_image()));
            })
            .detach();
    };
    if !resident.tails.is_empty() {
        for slot in drawn {
            if let Some(Some(handle)) = handles.material_images.get(slot as usize)
                && let Some(picture) = resident.tails.remove(&handle.id())
            {
                fetch(handle.id(), picture);
            }
        }
    }
    if state.generation != handles.generation_id.0 {
        (state.generation, state.reported, state.unreported) = (handles.generation_id.0, false, 0);
    }
    state.reported |= any_drawn;
    let loading = load.is_some_and(|process| !process.is_complete());
    state.unreported = if state.reported || loading { 0 } else { state.unreported + 1 };
    if state.unreported > UNREPORTED_FRAMES && !resident.tails.is_empty() {
        let ids: Vec<_> = resident.tails.keys().take(16).copied().collect();
        for id in ids {
            if let Some(picture) = resident.tails.remove(&id) {
                fetch(id, picture);
            }
        }
    }
    let mut bytes = 0;
    while bytes < FRAME_BYTES {
        let next = state.ready.get_mut().ok().and_then(|ready| ready.try_recv().ok());
        let Some((id, image)) = next else {
            break;
        };
        // Its map may have gone meanwhile.
        if images.contains(id) {
            bytes += image.data.as_ref().map_or(0, Vec::len);
            let _ = images.insert(id, image);
        }
    }
}

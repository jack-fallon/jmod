//! Shows another game's camos on guns: puts the picture of each camo being
//! worn into the slot the gun's spare materials read (see
//! `assets::cross_camos`).

use assets::cross_camos::{PICTURES, SLOTS, UNDERCOATS};
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct CamoSlots {
    generation: Option<u64>,
    /// Each camo's picture, by its number.
    pictures: HashMap<u8, usize>,
    /// Each slot's picture and flat colour.
    slots: Vec<[Option<usize>; 2]>,
    shown: [u8; assets::CAMO_SLOTS],
}

/// The images a listing material names, by their hashes.
pub(crate) fn images_of(
    catalog: &crate::assemble::drawsurf::RuntimeMaterialCatalog,
    name: &str,
) -> impl Iterator<Item = (u32, usize)> {
    catalog
        .materials
        .iter()
        .find(|material| material.name == name)
        .into_iter()
        .flat_map(|material| &material.textures)
        .filter_map(|(hash, texture)| Some((*hash, texture.as_ref()?.image.0 as usize)))
}

/// Paints the grey undercoats from the gun colour maps they are for.
pub(crate) fn undercoat(
    catalog: &crate::assemble::drawsurf::RuntimeMaterialCatalog,
    images: &mut [Option<Arc<assets::Picture>>],
) {
    let started = std::time::Instant::now();
    let pairs: Vec<(usize, usize)> = catalog
        .materials
        .iter()
        .filter(|material| material.name.starts_with(UNDERCOATS))
        .flat_map(|material| {
            let at = |hash: u32| {
                let (_, texture) = material.textures.iter().find(|(h, _)| *h == hash)?;
                Some(texture.as_ref()?.image.0 as usize)
            };
            (0..material.textures.len() as u32 / 2)
                .filter_map(move |pair| Some((at(pair * 2)?, at(pair * 2 + 1)?)))
                .collect::<Vec<_>>()
        })
        .collect();
    if pairs.is_empty() {
        return;
    }
    let sources: Vec<Option<Arc<assets::Picture>>> = pairs
        .iter()
        .map(|(colour, _)| images.get(*colour).cloned().flatten())
        .collect();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let painted = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(source) = sources.get(at) else {
                        break;
                    };
                    if let Some(grey) = source.as_ref().and_then(|source| assets::grey_undercoat(&source.to_image()))
                        && let Ok(mut painted) = painted.lock()
                    {
                        painted.push((pairs[at].1, grey));
                    }
                }
            });
        }
    });
    let painted: Vec<(usize, Image)> = painted.into_inner().unwrap_or_default();
    let count = painted.len();
    for (place, grey) in painted {
        if let Some(image) = images.get_mut(place) {
            *image = Some(Arc::new(grey.into()));
        }
    }
    diag::info!(
        World,
        "camo undercoats: {count} of {} painted in {:.0}ms",
        pairs.len(),
        started.elapsed().as_secs_f32() * 1000.0
    );
}

pub(crate) fn fill_camo_slots(
    mut state: Local<CamoSlots>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    handles: Option<ResMut<crate::assemble::drawsurf::RuntimeImageHandles>>,
    tess: Res<render_scene::TessMaterials>,
    scene: Res<super::world::WorldScene>,
    mut images: ResMut<Assets<Image>>,
) {
    let (Some(weapons), Some(mut handles)) = (weapons, handles) else {
        return;
    };
    if tess.material_images.is_empty() {
        return;
    }
    let generation = handles.generation_id.0;
    if state.generation != Some(generation) {
        let mut slots = vec![[None; 2]; assets::CAMO_SLOTS];
        for (hash, image) in images_of(&tess.catalog, SLOTS) {
            if let Some(slot) = slots.get_mut(hash as usize / 2) {
                slot[hash as usize % 2] = Some(image);
            }
        }
        *state = CamoSlots {
            generation: Some(generation),
            pictures: images_of(&tess.catalog, PICTURES)
                .filter_map(|(hash, image)| Some((u8::try_from(hash).ok()?, image)))
                .collect(),
            slots,
            shown: [0; assets::CAMO_SLOTS],
        };
    }
    let wanted = weapons.0.camo_slots();
    if wanted == state.shown {
        return;
    }
    let live = handles.make_mut();
    for (slot, number) in wanted.into_iter().enumerate() {
        if number == state.shown[slot] {
            continue;
        }
        state.shown[slot] = number;
        let found = state
            .pictures
            .get(&number)
            .and_then(|image| Some((*image, tess.material_images.get(*image)?.clone()?)));
        let Some((image, picture)) = found else {
            diag::warn!(World, "camo slot {slot}: camo {number} has no picture");
            continue;
        };
        let flat = scene
            .camo_flats
            .get(&image)
            .map(|flat| images.add(flat.clone()));
        let [shown, plain] = state.slots[slot];
        for (place, handle) in [(shown, Some(picture)), (plain, flat)] {
            if let (Some(place), Some(handle)) = (place, handle)
                && let Some(live) = live.material_images.get_mut(place)
            {
                *live = Some(handle);
            }
        }
        diag::debug!(World, "camo slot {slot}: shows camo {number}");
    }
}

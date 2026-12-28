//! NX1's soldiers worn on other games' maps, picked in Create a Class →
//! Appearance (`outfits::guests`). Each is read from the one NX1 zone its
//! record names and joins the match once its map is prepared.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use outfits::guests::{Guest, guest};

use super::materials::SharedZone;
use super::textures::MapPixels;
use crate::session_load::PreparedMatch;

/// The soldiers of one zone and the colour map of each material they use.
struct Read {
    zone: SharedZone,
    models: Vec<asset_model::Nx1FpvCapture>,
    colours: HashMap<String, MapPixels>,
}

fn read(zone: &str, wanted: &[&Guest]) -> Result<Read, String> {
    let root = asset_transport::nx1_maps::assets_root()
        .map(PathBuf::from)
        .ok_or("NX1 is not installed")?;
    let path = asset_transport::nx1_maps::zone_path(&root, zone)?;
    let mut zone = SharedZone::open_within(&path, 1024 * 1024 * 1024)?;
    let (models, colours) = zone.take_guests(
        |name| wanted.iter().any(|guest| guest.model == name || guest.head == name),
        &|| SharedZone::open(&asset_transport::nx1_maps::zone_path(&root, "common_mp").ok()?).ok(),
    );
    Ok(Read { zone, models, colours })
}

/// Adds the NX1 outfits this load borrows to `prepared`, each as the kit of
/// its outfit. A map of NX1's own already has some of the bodies.
pub(crate) fn dress(prepared: &mut PreparedMatch) {
    let mut zones: BTreeMap<&str, Vec<&Guest>> = BTreeMap::new();
    for name in crate::outfit_catalog::appearance_wardrobe() {
        if let Some(guest) = name.strip_prefix("nx1:").and_then(|model| guest("nx1", model)) {
            zones.entry(guest.zone).or_default().push(guest);
        }
    }
    for (zone, wanted) in zones {
        let started = std::time::Instant::now();
        let line = match dress_from(prepared, zone, &wanted) {
            Ok(line) => format!(
                "skin donor nx1:{zone}: {line}, {:.0}ms",
                started.elapsed().as_secs_f64() * 1000.0
            ),
            Err(error) => format!("skin donor nx1:{zone}: {error}"),
        };
        diag::info!(World, "{line}");
        prepared.report.push(line);
    }
}

fn dress_from(prepared: &mut PreparedMatch, zone: &str, wanted: &[&Guest]) -> Result<String, String> {
    let missing: Vec<&Guest> = wanted
        .iter()
        .copied()
        .filter(|guest| prepared.bodies.get(guest.model).is_none())
        .collect();
    let mut gaps = Vec::new();
    if !missing.is_empty() {
        let Read { zone: source, models, colours } = read(zone, &missing)?;
        let names: HashSet<String> = models
            .iter()
            .flat_map(|model| model.material_names.iter().flatten().cloned())
            .collect();
        let (bound, material_gaps) =
            source.install_character_materials(&mut prepared.materials, &names, colours, "guest", zone)?;
        gaps.extend(material_gaps);
        let bodies = Arc::make_mut(&mut prepared.bodies);
        for capture in models {
            let name = capture.model.name.clone();
            let keys = capture
                .material_names
                .iter()
                .map(|name| Some(bound.get(name.as_ref()?)?.1.clone()))
                .collect();
            match capture.bind_materials(|name| {
                bound.get(name).map(|(global, _)| asset_core::WalkLocalMaterialIndex::from_walk(*global))
            }) {
                Ok(model) => {
                    let entry = asset_model::BodyMeshEntry::keyed(model, keys, &prepared.materials.population);
                    bodies.insert_guest(name, entry);
                }
                Err(error) => gaps.push(format!("{name}: {error:?}")),
            }
        }
    }
    let bodies = Arc::make_mut(&mut prepared.bodies);
    let mut dressed = 0;
    for guest in wanted {
        if bodies.get(guest.model).is_none() {
            gaps.push(format!("{} not built", guest.model));
            continue;
        }
        let kit = asset_model::SoldierKit {
            body: guest.model.to_owned(),
            head: bodies.get(guest.head).is_some().then(|| guest.head.to_owned()),
            arms: None,
            nx1_arms: None,
        };
        bodies.set_outfit_kit(outfits::outfit_id("nx1", guest.model), kit);
        dressed += 1;
    }
    Ok(format!("{dressed} outfits; gaps: {}", gaps.join("; ")))
}

/// The body and head of the outfit `model`, and each material's colour map,
/// for its picture in the menu.
pub(crate) fn preview(
    model: &str,
) -> Result<(Vec<asset_model::Nx1FpvCapture>, HashMap<String, Arc<bevy::image::Image>>), String> {
    let guest = guest("nx1", model).ok_or("not an NX1 outfit")?;
    let Read { mut models, colours, .. } = read(guest.zone, &[guest])?;
    models.sort_by_key(|capture| capture.model.name != model);
    let images = colours
        .into_iter()
        .map(|(name, pixels)| (name, Arc::new(pixels.into_image())))
        .collect();
    Ok((models, images))
}

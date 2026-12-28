//! CoD Online: a look put on during a match.
//!
//! A CoD Online map's materials include the whole wardrobe's, the ones no
//! look uses yet with their images left undecoded. Putting a look on then
//! needs no new load: [`build`] (on a worker) merges its body and
//! first-person arms, binds them to the materials the match installed and
//! decodes their images; the renderer fills those images' places and swaps
//! the model tables in. In jmod the same looks are borrowed for other games'
//! maps as they load ([`guests`]).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};


use crate::codol_characters as characters;

/// A material as the match installed it.
struct Row {
    order: usize,
    zone: crate::ZoneOwner,
    /// The image each texture names, in the material's order.
    images: Vec<Option<usize>>,
}

/// The materials of the match under way, by name.
pub struct Installed {
    generation: u64,
    rows: HashMap<(crate::AssetNamespace, String), Row>,
}

static INSTALLED: Mutex<Option<Arc<Installed>>> = Mutex::new(None);

/// Notes where the match's materials ended up, when it holds a deferred
/// wardrobe (CoD Online's maps alone do).
pub fn note_installed(generation: u64, materials: &crate::MaterialDefinitions) {
    let installed = materials
        .materials
        .iter()
        .any(|material| material.deferred)
        .then(|| {
            let mut rows = HashMap::new();
            for (order, material) in materials.materials.iter().enumerate() {
                if !material.name.is_real() {
                    continue;
                }
                rows.entry((material.namespace, material.name.as_str().to_owned()))
                    .or_insert_with(|| Row {
                        order,
                        zone: materials.zone_of(order),
                        images: material
                            .textures
                            .iter()
                            .map(|texture| texture.image)
                            .collect(),
                    });
            }
            Arc::new(Installed { generation, rows })
        });
    *INSTALLED.lock().unwrap_or_else(|e| e.into_inner()) = installed;
}

/// The installed materials, when they are `generation`'s.
pub fn installed(generation: u64) -> Option<Arc<Installed>> {
    INSTALLED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .filter(|installed| installed.generation == generation)
}

/// Whether this player is dressed as a woman on Axis (`axis`) or Allies.
pub fn is_woman(axis: bool) -> bool {
    let Some(worn) = characters::local_looks()[usize::from(axis)] else {
        return false;
    };
    characters::looks()
        .iter()
        .any(|(id, look)| *id == worn && look.is_woman())
}

/// What this player should be wearing: the looks they may show, and the
/// ones whose arms first person wears on Allies and Axis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub looks: Vec<u32>,
    pub hands: [Option<u32>; 2],
}

impl Wanted {
    pub fn now() -> Self {
        let mut looks: Vec<u32> = characters::local_picks().into_iter().flatten().collect();
        looks.sort_unstable();
        looks.dedup();
        Self {
            looks,
            hands: characters::local_looks(),
        }
    }

    /// Whether `bodies` has every look, and the arms asked for.
    pub fn met_by(&self, bodies: &crate::BodyMeshCatalog) -> bool {
        self.looks.iter().all(|id| bodies.outfit_kit(*id).is_some())
            && [false, true].into_iter().all(|axis| {
                let worn = bodies.hands_kit(axis).map(|kit| kit.body.as_str());
                let wanted = self.hands[usize::from(axis)].map(characters::look_body_name);
                worn == wanted.as_deref()
            })
    }
}

/// What the match changes to put the looks on.
pub struct Change {
    pub generation: u64,
    /// Images by their place among the match's material images.
    pub images: Vec<(usize, Arc<crate::Picture>)>,
    pub bodies: Arc<crate::BodyMeshCatalog>,
    pub fpv: crate::FpvMeshCatalog,
    pub weapons: Arc<crate::WeaponRegistry>,
    pub report: String,
}

/// The match's model tables, as [`build`] starts from them.
pub struct Tables {
    pub bodies: Arc<crate::BodyMeshCatalog>,
    pub fpv: crate::FpvMeshCatalog,
    pub weapons: Arc<crate::WeaponRegistry>,
    pub xanims: Arc<crate::XAnimCatalog>,
}

/// Builds `wanted` for the match `installed` describes. Takes a second or
/// so: run it on a worker.
pub fn build(wanted: &Wanted, installed: &Installed, tables: Tables) -> Result<Change, String> {
    let started = std::time::Instant::now();
    let (wardrobe, materials) = characters::read_wardrobe().ok_or("the wardrobe is not read")?;
    let environment = tables
        .bodies
        .kits()
        .kit(false)
        .and_then(|kit| characters::environment_of(&kit.body))
        .ok_or("this map's soldiers are not CoD Online's")?;
    let missing: Vec<(u32, characters::Look)> = characters::looks()
        .into_iter()
        .filter(|(id, _)| wanted.looks.contains(id) && tables.bodies.outfit_kit(*id).is_none())
        .collect();
    let mut report = Vec::new();
    let built = characters::build_these(&wardrobe, environment, &missing, &mut report);
    if built.len() < missing.len() {
        return Err(report.join("; "));
    }

    let mut bodies = asset_model::BodyMeshBuild::reopen((*tables.bodies).clone());
    let mut fpv = asset_model::FpvMeshBuild::reopen(tables.fpv);
    let mut names: HashSet<String> = HashSet::new();
    let mut unbound = 0;
    let mut edges = |keys: &[Option<crate::MaterialKey>]| {
        keys.iter()
            .map(|key| {
                let Some(key) = key else {
                    return crate::AssetEdge::Absent;
                };
                names.insert(key.name.clone());
                match installed.rows.get(&(key.namespace, key.name.clone())) {
                    Some(row) => crate::AssetEdge::bind_order(row.order, row.zone),
                    None => {
                        unbound += 1;
                        crate::AssetEdge::Unresolved(asset_core::AssetEdgeReason::CatalogMiss)
                    }
                }
            })
            .collect::<Vec<_>>()
    };
    let looks = built.len();
    for (id, _, (skel, keys), arms) in built {
        let kit = asset_model::SoldierKit {
            body: skel.name.clone(),
            head: None,
            arms: arms.as_ref().map(|(skel, _)| skel.name.clone()),
            nx1_arms: None,
        };
        bodies.insert_bound(asset_model::BodyMeshEntry {
            material_edges: edges(&keys),
            material_keys: keys,
            skel,
        });
        if let Some((skel, keys)) = arms {
            fpv.insert_bound(asset_model::FpvMeshEntry {
                namespace: crate::AssetNamespace::Codol,
                material_edges: edges(&keys),
                material_keys: keys,
                skel: Arc::new(skel),
            });
        }
        bodies.set_outfit_kit(id, kit);
    }
    for axis in [false, true] {
        let kit = wanted.hands[usize::from(axis)].and_then(|id| bodies.outfit_kit(id).cloned());
        match kit {
            Some(kit) => bodies.set_hands_kit(axis, kit),
            None => bodies.clear_hands_kit(axis),
        }
    }
    let (bodies, fpv) = (bodies.publish(), fpv.publish());
    let mut weapons = (*tables.weapons).clone();
    weapons.reresolve_fpv_hands_worn(
        &fpv,
        &bodies,
        &tables.xanims,
        &[None, None],
    );

    let images = decode(&names, &materials, installed)?;
    Ok(Change {
        generation: installed.generation,
        report: format!(
            "{looks} looks built for {environment}, {} materials ({unbound} unbound), {} images, {:.0}ms",
            names.len(),
            images.len(),
            started.elapsed().as_secs_f64() * 1000.0
        ),
        images,
        bodies: Arc::new(bodies),
        fpv,
        weapons: Arc::new(weapons),
    })
}

/// `keys`' looks (`tf:hea_ghost,...`) for another game's map `stem`: their
/// bodies and first-person arms, and the materials they use with their images
/// decoded. Reads the wardrobe if nothing has yet.
pub(crate) fn guests(keys: &[String], stem: &str) -> Result<crate::lane::iw4::SoldierDonor, String> {
    let started = std::time::Instant::now();
    if characters::read_wardrobe().is_none() {
        crate::lane::iw4::codol_prewarm_donor();
    }
    let (wardrobe, all) = characters::read_wardrobe().ok_or("the wardrobe is not read")?;
    let wanted: Vec<(u32, characters::Look)> = keys
        .iter()
        .filter_map(|key| {
            let key = format!("codol:{key}");
            Some((outfits::key_id(&key)?, characters::Look::parse(&key)?))
        })
        .collect();
    let mut report = Vec::new();
    let environment = characters::map_environment(stem);
    let built = characters::build_these(&wardrobe, environment, &wanted, &mut report);
    let names: HashSet<String> = built
        .iter()
        .flat_map(|(_, _, (_, keys), arms)| keys.iter().chain(arms.iter().flat_map(|(_, keys)| keys)))
        .flatten()
        .map(|key| key.name.clone())
        .collect();
    let mut materials = (*all).clone();
    materials.retain_materials(|material| names.contains(material.name.as_str()));
    decode_from_codol(&mut materials)?;
    let bind = |skel: &mut asset_model::ModelSkel, keys: &[Option<crate::MaterialKey>]| {
        for (slot, key) in skel.surface_materials.iter_mut().zip(keys) {
            *slot = key
                .as_ref()
                .and_then(|key| materials.material_index_by_key(key))
                .map(|index| asset_model::WalkLocalMaterialIndex::from_walk(index.order()));
        }
    };
    let mut bodies = Vec::new();
    let mut fpv = asset_model::FpvMeshBuild::default();
    let mut outfit_kits = Vec::new();
    for (id, _, (mut skel, keys), arms) in built {
        bind(&mut skel, &keys);
        let body = skel.name.clone();
        bodies.push((body.clone(), crate::BodyMeshEntry::keyed(skel, keys, &materials)));
        let arms = arms.map(|(mut skel, keys)| {
            bind(&mut skel, &keys);
            let name = skel.name.clone();
            fpv.insert_in(crate::AssetNamespace::Codol, skel, Some(&materials));
            name
        });
        outfit_kits.push((id, asset_model::SoldierKit { body, head: None, arms, nx1_arms: None }));
    }
    report.push(format!(
        "{} looks for {environment}, {} materials, {:.0}ms",
        outfit_kits.len(),
        materials.materials.len(),
        started.elapsed().as_secs_f64() * 1000.0
    ));
    Ok(crate::lane::iw4::SoldierDonor {
        bodies,
        materials,
        names: Vec::new(),
        vehicles: Vec::new(),
        props: Vec::new(),
        models: Vec::new(),
        arms: fpv,
        arm_names: Vec::new(),
        outfit_kits,
        report,
    })
}

/// Decodes `materials`' images from CoD Online's image archives.
fn decode_from_codol(materials: &mut crate::MaterialCatalog) -> Result<(), String> {
    let root = crate::games_root_from_env().map_err(|error| error.to_string())?;
    let zone = crate::find_zone_file(&root, "codol:common_gametype_mp")
        .map_err(|error| format!("{error:?}"))?;
    let progress = crate::LoadProgress::default();
    let stage = progress.begin_scoped(crate::StageId::Images, "look change", None);
    crate::decode_material_color_maps(
        &zone.path,
        materials,
        &stage,
        crate::session_load::load_pool(),
    )?;
    stage.done();
    Ok(())
}

/// The images of the materials `names`, decoded as a map load decodes them,
/// by their place in the match.
fn decode(
    names: &HashSet<String>,
    wardrobe: &crate::MaterialCatalog,
    installed: &Installed,
) -> Result<Vec<(usize, Arc<crate::Picture>)>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut materials = wardrobe.clone();
    materials.retain_materials(|material| names.contains(material.name.as_str()));
    decode_from_codol(&mut materials)?;
    let mut out: HashMap<usize, Arc<crate::Picture>> = HashMap::new();
    for material in &materials.materials {
        let key = (material.namespace, material.name.as_str().to_owned());
        let Some(row) = installed.rows.get(&key) else {
            continue;
        };
        for (texture, place) in material.textures.iter().zip(&row.images) {
            if let Some(place) = place
                && let Some(image) = texture
                    .image
                    .and_then(|image| materials.images.get(image)?.decoded.clone())
            {
                out.entry(*place).or_insert(image);
            }
        }
    }
    Ok(out.into_iter().collect())
}

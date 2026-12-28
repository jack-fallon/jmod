use std::collections::{HashMap, HashSet};

use asset_anim::{CapturedXAnim, XAnimBuild};
use asset_core::{AssetNamespace, ZoneOwner};
use asset_game::{CapturedStringTable, CatalogWeapon, Nx1WeaponAssetKind, WeaponBuild};
use asset_material::MaterialCatalog;
use asset_model::{FpvMeshBuild, Nx1FpvCapture, ProjectileMeshBuild, WorldWeaponBuild};
use fastfile_nx1::*;

use super::materials::MapCapture;

const BASE_WEAPONS: &[&str] = &[
    "ecr_mp",
    "scar2_mp",
    "type104_mp",
    "xm108_mp",
    "glo_mp",
    "fal_mp",
    "srm1216_mp",
    "ksg_mp",
    "asmk27_mp",
    "augks_mp",
    "aresminigun_mp",
    "beretta393_mp",
    "scar_mp",
    "p90_mp",
    "ump45_mp",
    "glock_mp",
    "beretta_mp",
    "coltanaconda_mp",
    "barrett_mp",
    "cheytac_mp",
    "m21_mp",
    "aa12_mp",
    "m1014_mp",
    "spas12_mp",
    "rpd_mp",
    "m240_mp",
    "pulserifle_mp",
    "lasersniper_mp",
    "m320_mp",
    "cd2b_mp",
    "xm25_mp",
    "xm25ks_mp",
    "needler_mp",
    "rpg_mp",
    "laserrifle_mp",
    "ajax_mp",
    // Its launcher, `gl_g3_abg_mp`, comes in as the gun's alternate mode.
    "g3_grenadier_abg_mp",
];

/// NX1's carry-overs from MW2 whose model is MW2's own, vertex for vertex,
/// with next to the same numbers. (Its FAL is another gun.) Future Warfare
/// carries them; jmod already has MW2's.
const SAME_AS_MW2: &[&str] = &[
    "beretta393_mp",
    "scar_mp",
    "p90_mp",
    "ump45_mp",
    "glock_mp",
    "beretta_mp",
    "coltanaconda_mp",
    "barrett_mp",
    "cheytac_mp",
    "m21_mp",
    "aa12_mp",
    "m1014_mp",
    "spas12_mp",
    "rpd_mp",
    "m240_mp",
    "rpg_mp",
];

/// The MW2 gun that stands in for a saved NX1 one this edition leaves out.
pub fn mw2_twin(key: &str) -> Option<String> {
    let base = key.strip_prefix("nx1:weapon/")?;
    (!diag::edition::is_future_warfare() && SAME_AS_MW2.contains(&base)).then(|| format!("iw4:weapon/{base}"))
}

/// The guns this edition brings in.
fn base_weapons() -> impl Iterator<Item = &'static str> {
    let all = diag::edition::is_future_warfare();
    BASE_WEAPONS
        .iter()
        .copied()
        .filter(move |name| all || !SAME_AS_MW2.contains(name))
}

pub(crate) struct WeaponBundle {
    pub materials: MaterialCatalog,
    pub weapons: WeaponBuild,
    pub fpv: FpvMeshBuild,
    pub world: WorldWeaponBuild,
    pub projectiles: ProjectileMeshBuild,
    pub xanims: XAnimBuild,
    /// The class menu's tables: stats, and NX1's attachment and combo tables
    /// when they load.
    pub table: Vec<CapturedStringTable>,
    pub sound: asset_audio::SoundCatalog,
    pub strings: asset_game::LocalizeCatalog,
    pub hud: asset_game::MenuCatalog,
    pub fx: asset_game::FxCatalog,
    pub tracers: Vec<asset_game::OwnedTracerDef>,
    pub report: String,
}

pub(crate) fn load(
    seed: &MaterialCatalog,
    fx_seed: &asset_game::FxDefinitions,
) -> Result<Option<WeaponBundle>, String> {
    let Some(root) = asset_transport::nx1_maps::assets_root() else {
        return Ok(None);
    };
    let started = std::time::Instant::now();
    let root = std::path::PathBuf::from(root);
    let tables = load_tables(&root);
    let path = root.join("common_mp.ffm");
    let image = asset_transport::open_nx1_zone(&path).map_err(|e| e.to_string())?;
    let header = image.header().map_err(|e| e.to_string())?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 256 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
    let table = open_stream_asset_table(&mut stream).map_err(|e| format!("{e:?}"))?;
    let mut capture = Capture {
        strings: table.strings,
        wanted_variants: tables
            .as_ref()
            .map(|tables| tables.offered_variants())
            .unwrap_or_default(),
        ..Default::default()
    };
    let mut index = 0;
    while index < table.count {
        let kind = table.kind(&stream, index).map_err(|e| format!("{e:?}"))?;
        let run = match kind {
            AssetType::Localize => load_localize_run(&mut stream, &table, index),
            AssetType::PhysPreset => {
                load_phys_preset_run(&mut stream, &table, index).map(|r| r.root_assets)
            }
            AssetType::XAnimParts => {
                load_xanim_run_with_sink(&mut stream, &table, index, &mut capture)
                    .map(|r| r.root_assets)
            }
            AssetType::XModel => {
                load_xmodel_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::Material => {
                load_material_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::TechniqueSet => {
                load_technique_set_run(&mut stream, &table, index, &mut capture)
                    .map(|r| r.root_assets)
            }
            AssetType::Image => {
                load_image_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::Sound => load_sound_run(&mut stream, &table, index).map(|r| r.root_assets),
            AssetType::SndVolumeFalloffCurve => load_sound_curve_run(&mut stream, &table, index),
            AssetType::LightDef => {
                load_light_def_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::Font => {
                load_font_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::MenuList | AssetType::Menu => {
                load_menu_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::Weapon => {
                load_weapon_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            AssetType::Fx => {
                load_fx_run(&mut stream, &table, index, &mut capture).map(|r| r.root_assets)
            }
            _ => break,
        };
        let count = run.map_err(|e| format!("NX1 weapon source root {index} {kind:?}: {e:?}"))?;
        if count == 0 {
            return Err("NX1 weapon source walk made no progress".into());
        }
        index += count;
    }
    if let Some(error) = capture.error {
        return Err(error);
    }
    let mut variant_gaps = std::mem::take(&mut capture.variant_gaps);
    let check = |weapon: &CatalogWeapon| -> Result<(), String> {
        let name = &weapon.name;
        for clip in weapon
            .sz_xanims
            .iter()
            .chain(&weapon.sz_xanims_right)
            .chain(&weapon.sz_xanims_left)
            .flatten()
        {
            if !capture.clips.contains_key(&clip.to_ascii_lowercase()) {
                return Err(format!("NX1 {name} animation not captured: {clip}"));
            }
        }
        for model in [
            weapon.gun_xmodel.as_deref(),
            weapon.hand_xmodel.as_deref(),
            weapon.world_model.as_deref(),
        ] {
            let model = model.ok_or_else(|| format!("NX1 {name} model reference missing"))?;
            if !capture.models.contains_key(model) {
                return Err(format!("NX1 {name} model not captured: {model}"));
            }
        }
        if let Some(model) = weapon.rocket_model.as_deref()
            && !capture.models.contains_key(model)
        {
            return Err(format!("NX1 {name} viewmodel rocket not captured: {model}"));
        }
        if weapon.facts.weap_type == weapon_iw4::WEAPTYPE_PROJECTILE {
            let model = weapon
                .projectile_model
                .as_deref()
                .ok_or_else(|| format!("NX1 {name} projectile model missing"))?;
            if !capture.models.contains_key(model) {
                return Err(format!("NX1 {name} projectile model not captured: {model}"));
            }
        }
        Ok(())
    };
    let mut weapons = Vec::new();
    for name in base_weapons() {
        let weapon = capture
            .weapons
            .get(name)
            .ok_or_else(|| format!("NX1 weapon definition not captured: {name}"))?;
        check(weapon)?;
        weapons.push(weapon.clone());
    }
    // Attachment variants share their gun's models; one that misses an
    // animation or model is left out of the menu.
    let mut variant_names: Vec<_> = capture.wanted_variants.iter().cloned().collect();
    variant_names.sort();
    // NX1 does not ship every pair its combos table allows; those pairs
    // stay unpickable in the menu.
    let mut unshipped_pairs = Vec::new();
    for name in variant_names {
        let Some(weapon) = capture.weapons.get(&name) else {
            // Base names have no underscores, so a pair has three.
            if name.matches('_').count() == 3 {
                unshipped_pairs.push(name);
                continue;
            }
            if !variant_gaps
                .iter()
                .any(|gap| gap.starts_with(&format!("{name}:")))
            {
                variant_gaps.push(format!("{name}: not in common_mp"));
            }
            continue;
        };
        match check(weapon) {
            Ok(()) => weapons.push(weapon.clone()),
            Err(error) => variant_gaps.push(error),
        }
    }
    // The alternates (underbarrel launchers) the loaded guns switch to.
    let alternates: std::collections::BTreeSet<String> = weapons
        .iter()
        .filter_map(|w| w.alternate_weapon.clone())
        .collect();
    for name in &alternates {
        match capture.weapons.get(&name.to_ascii_lowercase()) {
            Some(weapon) => match check(weapon) {
                Ok(()) => weapons.push(weapon.clone()),
                Err(error) => variant_gaps.push(error),
            },
            None => variant_gaps.push(format!("{name}: alternate not captured")),
        }
    }
    capture.weapons.clear();
    let required_clips: HashSet<_> = weapons
        .iter()
        .flat_map(|weapon| {
            weapon
                .sz_xanims
                .iter()
                .chain(&weapon.sz_xanims_right)
                .chain(&weapon.sz_xanims_left)
                .flatten()
        })
        .map(|name| name.to_ascii_lowercase())
        .collect();
    capture
        .clips
        .retain(|name, _| required_clips.contains(name));
    let mut names = HashSet::new();
    let mut hidden = HashMap::new();
    for (name, model) in &capture.models {
        let mut bits = [u32::MAX; 6];
        for weapon in weapons.iter().filter(|w| {
            [
                w.gun_xmodel.as_deref(),
                w.hand_xmodel.as_deref(),
                w.world_model.as_deref(),
                w.projectile_model.as_deref(),
                w.rocket_model.as_deref(),
            ]
            .contains(&Some(name.as_str()))
        }) {
            let mut weapon_bits = [0; 6];
            for bone in 0..model.model.bone_names.len() {
                if asset_game::bone_has_hidden_ancestor(
                    &model.model.bone_names,
                    |b| model.model.parent_of(b),
                    bone,
                    &weapon.hide_tags,
                ) {
                    anim_iw4::set_hide_part_bit(&mut weapon_bits, bone);
                }
            }
            for (common, own) in bits.iter_mut().zip(weapon_bits) {
                *common &= own;
            }
        }
        for (i, material) in model.material_names.iter().enumerate() {
            if !model
                .model
                .surface_part_bits
                .get(i)
                .is_some_and(|parts| anim_iw4::dobj_surface_hidden(parts, &bits, 0))
            {
                names.insert(
                    material
                        .clone()
                        .ok_or("NX1 weapon visible surface has no material")?,
                );
            }
        }
        hidden.insert(name.clone(), bits);
    }
    let mut materials = seed.clone();
    let mut hud_names: HashSet<String> = weapons
        .iter()
        .flat_map(|weapon| {
            [
                weapon.hud_icon.as_deref(),
                weapon.pickup_icon.as_deref(),
                weapon.kill_icon.as_deref(),
                weapon.dpad_icon.as_deref(),
                weapon.reticle.center_material.as_deref(),
                weapon.reticle.side_material.as_deref(),
                weapon.overlay_material.as_deref(),
            ]
            .into_iter()
            .flatten()
        })
        .map(|n| n.trim_start_matches(',').to_owned())
        .collect();
    if let Ok(tables) = &tables {
        hud_names.extend(tables.menu_images().map(str::to_owned));
    }
    hud_names.extend(
        capture
            .hud_menus
            .iter()
            .flat_map(|menu| &menu.items)
            .filter_map(|item| item.background.strip_prefix("nx1/").map(str::to_owned)),
    );
    let mut hud = capture.map.weapon_hud(&hud_names, &image)?;
    for menu in capture.hud_menus {
        hud.menus.insert(menu.name.clone(), menu);
    }
    let hud_image = |material: &Option<String>| {
        material.as_ref().and_then(|name| {
            hud.zone_image(&format!("nx1/{}", name.trim_start_matches(',')))
                .map(|image| image.image.clone())
        })
    };
    for weapon in &mut weapons {
        weapon.reticle.center_image = hud_image(&weapon.reticle.center_material);
        weapon.reticle.side_image = hud_image(&weapon.reticle.side_material);
        weapon.overlay_image = hud_image(&weapon.overlay_material);
        weapon.kill_icon_image = hud_image(&weapon.kill_icon);
        weapon.hud_icon_image = hud_image(&weapon.hud_icon);
        weapon.pickup_icon_image = hud_image(&weapon.pickup_icon);
        weapon.dpad_icon_image = hud_image(&weapon.dpad_icon);
    }
    let bindings = capture
        .map
        .install_weapon_materials(&mut materials, &names, &image)?;
    let mut tracer_materials = capture
        .tracers
        .iter()
        .filter_map(|(slot, tracer)| tracer.material_hint.clone().map(|name| (*slot, name)))
        .collect::<Vec<_>>();
    for (name, slots) in &capture.beam_materials {
        let beam = weapons
            .iter()
            .find(|w| w.name == *name)
            .and_then(|w| w.combat_fx.beam.as_ref())
            .ok_or("NX1 beam definition missing")?;
        for (slot, hint) in slots
            .iter()
            .zip([&beam.material_hint, &beam.end_material_hint])
        {
            tracer_materials.push((*slot, hint.clone().ok_or("NX1 beam material missing")?));
        }
    }
    let shared_particles = super::materials::shared_particle_materials(
        &super::materials::SharedZone::open(&root.join("code_post_gfx_mp.ffm"))?,
        &capture.map,
        &tracer_materials,
    );
    let (effect_materials, effect_material_report) = super::materials::install_effect_materials(
        &mut materials,
        &capture.map,
        fx_seed,
        &image,
        "nx1_weapon",
        &shared_particles,
        true,
        &tracer_materials,
    );
    let mut tracers = Vec::new();
    for (name, slots) in &capture.beam_materials {
        let beam = weapons
            .iter_mut()
            .find(|w| w.name == *name)
            .and_then(|w| w.combat_fx.beam.as_mut())
            .ok_or("NX1 beam definition missing")?;
        for (slot, (hint, namespace)) in slots.iter().zip([
            (&mut beam.material_hint, &mut beam.material_namespace),
            (
                &mut beam.end_material_hint,
                &mut beam.end_material_namespace,
            ),
        ]) {
            let index = effect_materials.get(slot).copied().ok_or_else(|| {
                format!("NX1 {name} beam material unresolved: {effect_material_report}")
            })?;
            let material = &materials.materials[index];
            *hint = Some(material.name.to_string());
            *namespace = material.namespace;
        }
    }
    for (slot, mut tracer) in capture.tracers {
        let index = effect_materials.get(&slot).copied().ok_or_else(|| {
            format!(
                "NX1 tracer {} material {:?} unresolved: {effect_material_report}",
                tracer.name, tracer.material_hint
            )
        })?;
        let material = &materials.materials[index];
        tracer.material_namespace = material.namespace;
        tracer.material_hint = Some(material.name.to_string());
        tracers.push(tracer);
    }
    let mut fx = asset_game::FxCatalog::default();
    let effect_report = std::mem::take(&mut capture.map.effects).install(
        &mut fx,
        &materials,
        &effect_materials,
        "nx1_weapon",
        AssetNamespace::Nx1,
    );
    let mut fpv = FpvMeshBuild::default();
    let mut world = WorldWeaponBuild::default();
    let mut projectiles = ProjectileMeshBuild::default();
    projectiles.set_capture_ns(AssetNamespace::Nx1);
    let mut xanims = XAnimBuild::default();
    let owner = ZoneOwner::intern("nx1_weapon");
    fpv.set_capture_zone(owner);
    world.set_capture_zone(owner);
    xanims.set_capture_zone(owner);
    let world_models: HashSet<_> = weapons
        .iter()
        .filter_map(|w| w.world_model.as_deref())
        .collect();
    let projectile_models: HashSet<_> = weapons
        .iter()
        .filter_map(|w| w.projectile_model.as_deref())
        .collect();
    for (name, model) in capture.models {
        let model = model
            .bind_visible_materials(|name| bindings.get(name).copied(), hidden.get(&name))
            .map_err(|e| format!("NX1 weapon material binding {name}: {e:?}"))?;
        if projectile_models.contains(name.as_str()) {
            projectiles.insert_captured(model, Some(&materials));
        } else if world_models.contains(name.as_str()) {
            world.insert_in(AssetNamespace::Nx1, model, Some(&materials));
        } else {
            fpv.insert_in(AssetNamespace::Nx1, model, Some(&materials));
        }
    }
    let clip_count = capture.clips.len();
    for clip in capture.clips.into_values() {
        xanims.insert_in(AssetNamespace::Nx1, clip);
    }
    let report = format!(
        "NX1 weapons [{}]: source definitions, gun/hands/world, {clip_count} source clips, {} source-colour native materials; prefix {index}/{}; native shader approximation",
        weapons
            .iter()
            .map(|w| w.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        bindings.len(),
        table.count
    );
    drop(stream);
    drop(memory);
    drop(image);
    let wanted = weapons
        .iter()
        .flat_map(|weapon| {
            weapon
                .sounds
                .reachable_aliases()
                .into_iter()
                .map(str::to_owned)
        })
        .collect();
    let (sound, audio_report) = super::weapon_audio::load(&root, wanted)?;
    let (strings, table, table_report) = match &tables {
        Ok(tables) => {
            let (table, pruned) = tables.class_tables(&weapons);
            (
                tables.strings(&weapons, &table)?,
                table,
                format!(
                    "NX1 attachments: {} variants loaded; gaps [{}]; offers dropped [{}]; pairs NX1 ships no variant for [{}]",
                    weapons.len() - base_weapons().count(),
                    variant_gaps.join("; "),
                    pruned.join(", "),
                    unshipped_pairs.join(", ")
                ),
            )
        }
        Err(error) => (
            load_strings(&root, &weapons)?,
            vec![class_table(&weapons)],
            format!("NX1 attachment tables unavailable, bare guns only: {error}"),
        ),
    };
    let mut catalog = asset_game::WeaponCatalog::default();
    for weapon in weapons {
        catalog.push(weapon);
    }
    Ok(Some(WeaponBundle {
        materials,
        weapons: catalog.into_build(),
        fpv,
        world,
        projectiles,
        xanims,
        table,
        sound,
        strings,
        hud,
        fx,
        tracers,
        report: format!(
            "{report}; {audio_report}; {effect_material_report}; {effect_report}; {table_report}; source HUD gaps: {}; loaded in {}ms",
            capture.hud_gaps.join("; "),
            started.elapsed().as_millis()
        ),
    }))
}

fn description_key(weapon: &CatalogWeapon) -> &'static str {
    match weapon.name.as_str() {
        "ecr_mp" => "PERKS_ECR",
        "scar2_mp" => "PERKS_SCAR2",
        "type104_mp" => "PERKS_TYPE104",
        "xm108_mp" => "PERKS_XM108",
        "glo_mp" => "PERKS_GLO",
        "srm1216_mp" => "PERKS_SRM1216",
        "ksg_mp" => "PERKS_KSG",
        "asmk27_mp" => "PERKS_ASMK27",
        "aresminigun_mp" => "PERKS_ARESMINIGUN",
        _ => "",
    }
}

/// Weapons only a killstreak hands out, kept out of the class menu.
const KILLSTREAK_WEAPONS: &[&str] = &["aresminigun_mp"];

fn class_table(weapons: &[CatalogWeapon]) -> CapturedStringTable {
    let columns = 22;
    let offered: Vec<_> = weapons
        .iter()
        .filter(|w| !KILLSTREAK_WEAPONS.contains(&w.name.as_str()))
        .collect();
    let rows = offered.len() + 1;
    let mut cells = vec![String::new(); columns * rows];
    for (index, weapon) in offered.into_iter().enumerate() {
        let row = (index + 1) * columns;
        cells[row + 2] = asset_game::iw4_fallback_item_group(&weapon.name)
            .unwrap_or(match weapon.facts.weap_class {
                1 => "weapon_sniper",
                2 => "weapon_lmg",
                3 => "weapon_smg",
                4 => "weapon_shotgun",
                5 => "weapon_pistol",
                6 | 7 => "weapon_projectile",
                _ => "weapon_assault",
            })
            .into();
        cells[row + 3] = weapon.display_name_key.clone().unwrap_or_default();
        cells[row + 4] = weapon.name.clone();
        cells[row + 7] = description_key(weapon).into();
    }
    CapturedStringTable {
        name: "nx1/statstable.csv".into(),
        columns,
        rows,
        cells,
    }
}

/// NX1's create-a-class tables from code_post_gfx_mp, and its localize
/// strings, which come earlier in the same walk.
struct Nx1Tables {
    stats: CapturedStringTable,
    attachments: CapturedStringTable,
    combos: CapturedStringTable,
    localize: HashMap<String, Vec<u8>>,
}

/// `mp/statstable.csv` columns: display name, weapon, description and the
/// offered attachments.
const STATS_NAME: i32 = 3;
const STATS_WEAPON: i32 = 4;
const STATS_DESCRIPTION: i32 = 7;
const STATS_ATTACHMENTS: std::ops::RangeInclusive<i32> = 11..=21;
/// `mp/attachmenttable.csv` columns: caption, icon and description.
const ATTACHMENT_CAPTION: i32 = 3;
const ATTACHMENT_ICON: i32 = 6;
const ATTACHMENT_DESCRIPTION: i32 = 7;

fn load_tables(root: &std::path::Path) -> Result<Nx1Tables, String> {
    #[derive(Default)]
    struct Capture {
        tables: Vec<CapturedStringTable>,
        localize: HashMap<String, Vec<u8>>,
    }
    impl MaterialSink for Capture {
        fn localize(&mut self, name: &str, value: &[u8]) -> StreamResult<()> {
            self.localize.insert(name.to_owned(), value.to_vec());
            Ok(())
        }
        fn string_table(&mut self, s: &ZoneStream<'_>, header: Ptr) -> StreamResult<()> {
            let view = StringTableView::read(s, header)?;
            let name = view.name(s)?;
            if !matches!(
                name,
                "mp/statstable.csv"
                    | "mp/attachmenttable.csv"
                    | "mp/attachmentcombos.csv"
                    | "mp/factiontable.csv"
            ) {
                return Ok(());
            }
            let mut cells = Vec::with_capacity(view.columns * view.rows);
            for row in 0..view.rows {
                for column in 0..view.columns {
                    cells.push(view.cell(s, row, column)?.to_owned());
                }
            }
            self.tables.push(CapturedStringTable {
                name: name.to_owned(),
                columns: view.columns,
                rows: view.rows,
                cells,
            });
            Ok(())
        }
    }
    let image = asset_transport::open_nx1_zone(root.join("code_post_gfx_mp.ffm"))
        .map_err(|e| e.to_string())?;
    let header = image.header().map_err(|e| e.to_string())?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 64 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
    let mut capture = Capture::default();
    load_shared_with_tables(&mut stream, &mut capture)
        .map_err(|e| format!("NX1 class tables: {e:?}"))?;
    let mut take = |name: &str| {
        capture
            .tables
            .iter()
            .position(|table| table.name == name)
            .map(|at| capture.tables.swap_remove(at))
            .ok_or_else(|| format!("NX1 {name} not found"))
    };
    // Team names and icons for the maps; a map loads without them if absent.
    if let Ok(factions) = take("mp/factiontable.csv") {
        super::characters::set_faction_table(factions);
    }
    Ok(Nx1Tables {
        stats: take("mp/statstable.csv")?,
        attachments: take("mp/attachmenttable.csv")?,
        combos: take("mp/attachmentcombos.csv")?,
        localize: capture.localize,
    })
}

impl Nx1Tables {
    /// The class menu's attachment icons (`weapon_attachment_*`).
    fn menu_images(&self) -> impl Iterator<Item = &str> {
        (1..self.attachments.rows as i32)
            .map(|row| self.attachments.cell(row, ATTACHMENT_ICON))
            .filter(|icon| icon.starts_with("weapon_attachment_"))
    }

    /// The stats row of each imported gun, by base name without `_mp`.
    fn rows(&self) -> impl Iterator<Item = (i32, &str)> {
        (1..self.stats.rows as i32).filter_map(|row| {
            let base = self.stats.cell(row, STATS_WEAPON);
            base_weapons()
                .any(|name| name.strip_suffix("_mp") == Some(base))
                .then_some((row, base))
        })
    }

    fn offered(&self, row: i32) -> impl Iterator<Item = &str> {
        STATS_ATTACHMENTS
            .map(move |column| self.stats.cell(row, column))
            .filter(|name| !name.is_empty())
    }

    /// The variants a class can pick: each offered attachment alone, and
    /// each pair the combos table allows, since NX1 lets every gun carry two.
    /// Variant names list their attachments in alphabetical order.
    fn offered_variants(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for (row, base) in self.rows() {
            let mut offered: Vec<&str> = self.offered(row).collect();
            offered.sort_unstable();
            for (i, a) in offered.iter().enumerate() {
                out.insert(format!("{base}_{a}_mp"));
                for b in &offered[i + 1..] {
                    if self.combinable(a, b) {
                        out.insert(format!("{base}_{a}_{b}_mp"));
                    }
                }
            }
        }
        out
    }

    /// `mp/attachmentcombos.csv` marks a pair that cannot go together `no`.
    fn combinable(&self, a: &str, b: &str) -> bool {
        let find = |name: &str| {
            (1..self.combos.rows as i32).find(|&row| self.combos.cell(row, 0) == name)
        };
        let column = |name: &str| {
            (1..self.combos.columns as i32).find(|&column| self.combos.cell(0, column) == name)
        };
        let blocked = |x: &str, y: &str| {
            find(x)
                .zip(column(y))
                .is_some_and(|(row, column)| self.combos.cell(row, column) == "no")
        };
        !blocked(a, b) && !blocked(b, a)
    }

    /// NX1's stats table cut to the imported guns that a class can carry,
    /// each offering only the attachments whose variant loaded, plus its
    /// attachment and combo tables. Also names the offers dropped.
    fn class_tables(&self, weapons: &[CatalogWeapon]) -> (Vec<CapturedStringTable>, Vec<String>) {
        let loaded: HashSet<&str> = weapons.iter().map(|w| w.name.as_str()).collect();
        let columns = self.stats.columns;
        let mut cells: Vec<String> = (0..columns as i32)
            .map(|column| self.stats.cell(0, column).to_owned())
            .collect();
        let mut dropped = Vec::new();
        let mut rows = 1;
        for (row, base) in self.rows() {
            if KILLSTREAK_WEAPONS.contains(&format!("{base}_mp").as_str()) {
                continue;
            }
            let start = cells.len();
            cells.extend((0..columns as i32).map(|column| self.stats.cell(row, column).to_owned()));
            for column in STATS_ATTACHMENTS {
                cells[start + column as usize].clear();
            }
            let mut column = *STATS_ATTACHMENTS.start() as usize;
            for attachment in self.offered(row) {
                if loaded.contains(format!("{base}_{attachment}_mp").as_str()) {
                    cells[start + column] = attachment.to_owned();
                    column += 1;
                } else {
                    dropped.push(format!("{base} {attachment}"));
                }
            }
            rows += 1;
        }
        let stats = CapturedStringTable {
            name: self.stats.name.clone(),
            columns,
            rows,
            cells,
        };
        (
            vec![stats, self.attachments.clone(), self.combos.clone()],
            dropped,
        )
    }

    /// The localize strings the guns, their menu rows and the attachments
    /// name. Only a gun's own display name is required.
    fn strings(
        &self,
        weapons: &[CatalogWeapon],
        tables: &[CapturedStringTable],
    ) -> Result<asset_game::LocalizeCatalog, String> {
        let mut catalog = asset_game::LocalizeCatalog::default();
        let mut ingest = |name: &str| match self.localize.get(name) {
            Some(value) => {
                catalog.ingest(AssetNamespace::Nx1, name, value);
                true
            }
            None => false,
        };
        for weapon in weapons {
            let name = weapon
                .display_name_key
                .as_deref()
                .ok_or_else(|| format!("NX1 {} display name missing", weapon.name))?;
            if !ingest(name) && base_weapons().any(|base| base == weapon.name) {
                return Err(format!("NX1 weapon string {name} not captured"));
            }
        }
        for table in tables {
            let columns: &[i32] = if table.name == self.stats.name {
                &[STATS_NAME, STATS_DESCRIPTION]
            } else if table.name == self.attachments.name {
                &[ATTACHMENT_CAPTION, ATTACHMENT_DESCRIPTION]
            } else {
                &[]
            };
            for row in 1..table.rows as i32 {
                for &column in columns {
                    ingest(table.cell(row, column));
                }
            }
        }
        // Team names: NX1's own, and those of factions NX1 never had.
        for key in super::characters::faction_name_keys() {
            ingest(&key);
        }
        for (key, text) in super::characters::FACTION_NAMES {
            catalog.ingest(AssetNamespace::Nx1, key, text.as_bytes());
        }
        Ok(catalog)
    }
}

fn load_strings(
    root: &std::path::Path,
    weapons: &[CatalogWeapon],
) -> Result<asset_game::LocalizeCatalog, String> {
    struct Capture<'a> {
        names: HashSet<&'a str>,
        catalog: asset_game::LocalizeCatalog,
    }
    impl MaterialSink for Capture<'_> {
        fn localize(&mut self, name: &str, value: &[u8]) -> StreamResult<()> {
            if self.names.contains(name) {
                self.catalog.ingest(AssetNamespace::Nx1, name, value);
            }
            Ok(())
        }
    }
    let mut names = HashSet::new();
    for weapon in weapons {
        names.insert(
            weapon
                .display_name_key
                .as_deref()
                .ok_or("NX1 weapon display name missing")?,
        );
        let description = description_key(weapon);
        if !description.is_empty() {
            names.insert(description);
        }
    }
    let image = asset_transport::open_nx1_zone(root.join("code_post_gfx_mp.ffm"))
        .map_err(|e| e.to_string())?;
    let header = image.header().map_err(|e| e.to_string())?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 64 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
    let mut capture = Capture {
        names,
        catalog: Default::default(),
    };
    load_shared_prefix(&mut stream, &mut capture)
        .map_err(|e| format!("NX1 weapon strings: {e:?}"))?;
    for name in capture.names {
        if capture.catalog.text(name).is_none() {
            return Err(format!("NX1 weapon string {name} not captured"));
        }
    }
    Ok(capture.catalog)
}

#[derive(Default)]
struct Capture {
    map: MapCapture,
    strings: ScriptStrings,
    model_names: HashMap<Ptr, String>,
    models: HashMap<String, Nx1FpvCapture>,
    clips: HashMap<String, CapturedXAnim>,
    weapons: HashMap<String, CatalogWeapon>,
    error: Option<String>,
    effects: HashMap<Ptr, String>,
    tracer_names: HashMap<Ptr, String>,
    tracers: Vec<(Ptr, asset_game::OwnedTracerDef)>,
    beam_materials: HashMap<String, [Ptr; 2]>,
    hud_menus: Vec<asset_game::MenuDef>,
    hud_gaps: Vec<String>,
    /// `{base}_{attachment}_mp` names the stats table offers.
    wanted_variants: HashSet<String>,
    /// Lowercase alternate-mode weapons the captured guns name.
    wanted_alternates: HashSet<String>,
    variant_gaps: Vec<String>,
}

impl MaterialSink for Capture {
    fn menu(&mut self, s: &ZoneStream<'_>, g: MenuGeometry) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(g.window, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?;
        if matches!(name, "scorebar_hd" | "weaponbar_hd" | "minimap_fullscreen") {
            match super::hud::capture(s, g, |p| {
                self.map
                    .material_name(p)
                    .map(|n| format!("nx1/{}", n.trim_start_matches(',')))
            }) {
                Ok(menu) => self.hud_menus.push(menu),
                Err(error) => self.hud_gaps.push(format!("{name}: {error}")),
            }
        }
        Ok(())
    }
    fn tracer_asset(
        &mut self,
        s: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        header: Ptr,
    ) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(header, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?.to_owned();
        self.tracer_names.insert(slot, name.clone());
        if let Some(insert) = insert {
            self.tracer_names.insert(insert, name.clone());
        }
        if !matches!(
            name.as_str(),
            "ecr_tracer"
                | "assaultrifle"
                | "smg"
                | "lmg"
                | "shotgun"
                | "fmj_tracer"
                | "defaulttracer"
                | "pistol"
                | "sniper"
                | "perun_tracer"
                | "pulse_tracer"
        ) {
            return Ok(());
        }
        let mut colors = [[0.0; 4]; 5];
        for (i, row) in colors.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = s.f32_at(header, 64 + i * 16 + j * 4)?;
            }
        }
        let floats = [
            s.f32_at(header, 12)?,
            s.f32_at(header, 16)?,
            s.f32_at(header, 20)?,
            s.f32_at(header, 24)?,
            s.f32_at(header, 28)?,
        ];
        if floats
            .iter()
            .chain(colors.iter().flatten())
            .any(|v| !v.is_finite())
            || floats.iter().any(|&v| v < 0.0)
            || floats[..3].contains(&0.0)
            || (32..64)
                .step_by(4)
                .any(|o| s.u32_at(header, o).is_ok_and(|v| v != 0))
        {
            self.error
                .get_or_insert_with(|| format!("NX1 tracer shape unsupported: {name}"));
            return Ok(());
        }
        let material_hint = self.map.material_name(header.at(4)).map(str::to_owned);
        self.tracers.push((
            slot,
            asset_game::OwnedTracerDef {
                namespace: AssetNamespace::Nx1,
                name: format!("nx1/{name}"),
                material_hint,
                material: asset_core::AssetEdge::unresolved_presence(true, false),
                material_authored: asset_game::AuthoredRef {
                    slot: true,
                    alias: false,
                },
                draw_interval: s.u32_at(header, 8)?,
                speed: floats[0],
                beam_length: floats[1],
                beam_width: floats[2],
                screw_radius: floats[3],
                screw_dist: floats[4],
                colors,
                ..Default::default()
            },
        ));
        Ok(())
    }
    fn tracer_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(name) = self.tracer_names.get(&target).cloned() {
            self.tracer_names.insert(slot, name);
        }
        Ok(())
    }
    fn effect_asset(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        insert: Option<Ptr>,
        g: FxEffectGeometry,
    ) -> StreamResult<()> {
        if let Some(name) = g.name {
            let name = s.cstr(name)?.to_owned();
            self.effects.insert(p, name.clone());
            if let Some(insert) = insert {
                self.effects.insert(insert, name);
            }
        }
        Ok(())
    }
    fn effect_alias(&mut self, p: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(name) = self.effects.get(&target).cloned() {
            self.effects.insert(p, name);
        }
        Ok(())
    }
    fn effect(&mut self, s: &ZoneStream<'_>, g: FxEffectGeometry) -> StreamResult<()> {
        if g.name.and_then(|p| s.cstr(p).ok()).is_some_and(|n| {
            n.starts_with("muzzleflashes/ecr_")
                || matches!(
                    n,
                    "muzzleflashes/mp16_flash_view"
                        | "muzzleflashes/m16_flash_wv"
                        | "muzzleflashes/mp5_flash_view"
                        | "muzzleflashes/ak47_flash_wv"
                        | "muzzleflashes/ak47_flash_view"
                        | "muzzleflashes/saw_flash_view"
                        | "muzzleflashes/saw_flash_wv"
                        | "muzzleflashes/shotgunflash_view"
                        | "muzzleflashes/shotgunflash"
                        | "muzzleflashes/beretta_flash_view"
                        | "muzzleflashes/beretta_flash_wv"
                        | "muzzleflashes/aa12_flash_view"
                        | "muzzleflashes/pistolflash"
                        | "muzzleflashes/pistolflash_view"
                        | "muzzleflashes/rifle_flash_view"
                        | "muzzleflashes/rifle_flash_wv"
                        | "muzzleflashes/uzi_flash_view"
                        | "muzzleflashes/m203_flshview"
                        | "muzzleflashes/heavy"
                        | "muzzleflashes/at4_flash"
                        | "smoke/smoke_geotrail_rpg"
                        | "explosions/grenadeexp_default"
                        | "smoke/smoke_geotrail_m203"
                        | "misc/light_semtex_geotrail"
                        | "muzzleflashes/perun_flash_view"
                        | "muzzleflashes/perun_flash"
                        | "nx/muzzleflashes/nx_pulse_flash_view"
                        | "nx/muzzleflashes/nx_laser_rifle_view"
                        | "nx/misc/nx_rpgx_trail"
                        | "nx/muzzleflashes/nx_pulse_flash_wv"
                )
        }) {
            self.map.effects.capture(s, g);
        }
        Ok(())
    }
    fn technique_set_asset(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        insert: Option<Ptr>,
        header: Ptr,
    ) -> StreamResult<()> {
        self.map.technique_set_asset(s, p, insert, header)
    }
    fn technique_set_alias(&mut self, p: Ptr, target: Ptr) -> StreamResult<()> {
        self.map.technique_set_alias(p, target)
    }
    fn remember_xmodel_surfaces(&mut self, slot: Ptr, surfaces: Ptr) {
        self.map.remember_xmodel_surfaces(slot, surfaces);
    }
    fn xmodel_surfaces(&self, slot: Ptr) -> Option<Ptr> {
        self.map.xmodel_surfaces(slot)
    }
    fn material_texture(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        g: Option<ImageGeometry>,
    ) -> StreamResult<()> {
        self.map.material_texture(s, p, g)
    }
    fn material_asset(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        insert: Option<Ptr>,
        g: MaterialGeometry,
    ) -> StreamResult<()> {
        self.map.material_asset(s, p, insert, g)
    }
    fn material_alias(&mut self, p: Ptr, target: Ptr) -> StreamResult<()> {
        self.map.material_alias(p, target)
    }
    fn image(&mut self, s: &ZoneStream<'_>, g: ImageGeometry) -> StreamResult<()> {
        self.map.image(s, g)
    }
    fn image_asset(
        &mut self,
        s: &ZoneStream<'_>,
        p: Ptr,
        insert: Option<Ptr>,
        g: ImageGeometry,
    ) -> StreamResult<()> {
        self.map.image_asset(s, p, insert, g)
    }
    fn image_alias(&mut self, p: Ptr, target: Ptr) -> StreamResult<()> {
        self.map.image_alias(p, target)
    }
    fn xmodel_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(name) = self.model_names.get(&target).cloned() {
            self.model_names.insert(slot, name);
        }
        Ok(())
    }
    fn xmodel_asset(
        &mut self,
        s: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        g: XModelGeometry,
    ) -> StreamResult<()> {
        let Some(name) = g.name else {
            return Ok(());
        };
        let name = s.cstr(name)?.to_owned();
        self.model_names.insert(slot, name.clone());
        if let Some(insert) = insert {
            self.model_names.insert(insert, name.clone());
        }
        if matches!(
            name.as_str(),
            "viewmodel_ecr"
                | "viewmodel_base_viewhands"
                | "weapon_ecr"
                | "viewmodel_scar2"
                | "weapon_scar2"
                | "viewmodel_type104"
                | "weapon_type104"
                // Its astock variant swaps in a world model with the stock,
                // and its stock mode a viewmodel.
                | "weapon_type104_astock"
                | "viewmodel_type104_astock"
                | "viewmodel_xm108"
                | "weapon_xm108"
                | "viewmodel_glo"
                | "weapon_glo"
                | "viewmodel_xcr"
                | "weapon_xcr"
                | "viewmodel_srm1216"
                | "weapon_srm1216"
                | "viewmodel_lunar_srm1216"
                | "weapon_lunar_srm1216"
                | "viewmodel_as_mk27"
                | "weapon_as_mk27"
                | "weapon_as_mk27_atacs"
                | "viewmodel_ares_minigun"
                | "weapon_ares_minigun"
                | "viewmodel_beretta_393"
                | "weapon_beretta_393"
                | "viewmodel_perun"
                | "viewmodel_m240"
                | "weapon_m240"
                | "viewmodel_rpd"
                | "weapon_rpd"
                | "viewmodel_aa12"
                | "viewmodel_barrett"
                | "viewmodel_benelli_m4"
                | "viewmodel_beretta"
                | "viewmodel_cheytac"
                | "viewmodel_colt_anaconda"
                | "viewmodel_glock"
                | "viewmodel_m14_ebr"
                | "viewmodel_p90"
                | "viewmodel_scar_h"
                | "viewmodel_spas12"
                | "viewmodel_ump45"
                | "weapon_aa12"
                | "weapon_benelli_super_90"
                | "weapon_beretta"
                | "weapon_cheytac"
                | "weapon_colt_anaconda"
                | "weapon_glock_green"
                | "weapon_m14ebr_tan"
                | "weapon_m82"
                | "weapon_p90"
                | "weapon_scar_h"
                | "weapon_spas12"
                | "weapon_ump45"
                | "projectile_m203grenade"
                | "projectile_needler"
                | "viewmodel_rpg7"
                | "viewmodel_m16"
                | "weapon_m16"
                | "viewmodel_rpg7_rocket"
                | "weapon_rpg7"
                | "projectile_rpg7"
                | "viewmodel_ajax"
                | "viewmodel_ajax_missile"
                | "weapon_ajax"
                | "weapon_ajax_missile"
                | "viewmodel_g3"
                | "weapon_g3"
                | "viewmodel_g3m203_mp"
                | "weapon_g3m203"
                | "viewmodel_cd2b"
                | "weapon_cd2b"
                | "viewmodel_striker"
                | "weapon_striker"
                | "viewmodel_taser"
                | "weapon_taser_ks"
        ) {
            let capture_model = if matches!(
                name.as_str(),
                "projectile_m203grenade"
                    | "projectile_needler"
                    | "projectile_rpg7"
                    | "weapon_ajax_missile"
            ) {
                asset_model::capture_nx1_skinned_model
            } else {
                asset_model::capture_nx1_weapon_model
            };
            match capture_model(
                s,
                g,
                self.strings,
                |p| self.map.material_name(p).map(str::to_owned),
                64 * 1024 * 1024,
            ) {
                Ok(model) => {
                    self.models.insert(name, model);
                }
                Err(e) => {
                    self.error
                        .get_or_insert_with(|| format!("NX1 weapon model {name}: {e:?}"));
                }
            }
        }
        Ok(())
    }
    fn animation(&mut self, s: &ZoneStream<'_>, header: Ptr) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(header, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?;
        if name.starts_with("fp_ecr_")
            || name.starts_with("fp_nx_scar_")
            || name.starts_with("fp_type104_")
            || name.starts_with("fp_xm108_")
            || name.starts_with("fp_glo_")
            || name.starts_with("viewmodel_xcr_")
            || name.starts_with("fp_xcr_")
            || name.starts_with("viewmodel_ranger_")
            || name.starts_with("viewmodel_striker_")
            || name.starts_with("fp_taser_")
            || name.starts_with("fp_srm1216_")
            || name.starts_with("fp_as_mk27_")
            || name.starts_with("fp_ares_minigun_")
            || name.starts_with("fp_perun_")
            || name.starts_with("viewmodel_m240_")
            || name.starts_with("viewmodel_rpd_")
            || name.starts_with("viewmodel_rpg_")
            || name.starts_with("viewmodel_m16_")
            || name.starts_with("fp_ajax_")
            || name.starts_with("viewmodel_g3")
            || name.starts_with("viewmodel_beretta393_")
            || name.starts_with("viewmodel_scar_h_")
            || matches!(
                name,
                "viewmodel_famas_d2p_in" | "viewmodel_famas_d2p_loop" | "viewmodel_famas_d2p_out"
            )
            || name.starts_with("viewmodel_aa12_")
            || name.starts_with("viewmodel_barrett_")
            || name.starts_with("viewmodel_benellim4_")
            || name.starts_with("viewmodel_beretta_")
            || name.starts_with("viewmodel_cheytac_")
            || name.starts_with("viewmodel_coltanaconda_")
            || name.starts_with("viewmodel_glock_")
            || name.starts_with("viewmodel_m14ebr_")
            || name.starts_with("viewmodel_p90_")
            || name.starts_with("viewmodel_spas12_")
            || name.starts_with("viewmodel_ump45_")
            // The Type 104's akimbo variant borrows MW2's MP5 akimbo hands.
            || name.starts_with("viewmodel_mp5_")
            // The FAL's underbarrel launcher uses MW2's FAL M203 clips.
            || name.starts_with("viewmodel_fal_")
            || matches!(
                name,
                "viewmodel_knife_melee_slice" | "viewmodel_knife_melee_stab"
            )
        {
            if let Ok(clip) =
                asset_anim::capture_nx1_animation(s, header, self.strings, 16 * 1024 * 1024)
            {
                self.clips.insert(name.to_ascii_lowercase(), clip);
            }
        }
        Ok(())
    }
    fn weapon(&mut self, s: &ZoneStream<'_>, g: WeaponGeometry) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(g.header, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?;
        // A gun's alternate mode (underbarrel launcher, adjustable stock, KSG
        // slugs, SRM 1216 distance mode) is kept if a loaded gun names it.
        // Launchers are named up front; other alternates as their gun is met.
        let lower = name.to_ascii_lowercase();
        let variant = self.wanted_variants.contains(name)
            || lower.starts_with("gl_")
            || self.wanted_alternates.contains(&lower);
        if base_weapons().any(|base| base == name) || variant {
            match asset_game::capture_nx1_weapon(s, g, self.strings, |kind, p| match kind {
                Nx1WeaponAssetKind::Model => self.model_names.get(&p).cloned(),
                Nx1WeaponAssetKind::Material => self.map.material_name(p).map(str::to_owned),
                Nx1WeaponAssetKind::Effect => self.effects.get(&p).cloned(),
                Nx1WeaponAssetKind::Tracer => self.tracer_names.get(&p).cloned(),
            }) {
                Ok(capture) => {
                    if capture.weapon.combat_fx.beam.is_some()
                        && let Some(body) = g.definition
                    {
                        self.beam_materials
                            .insert(name.to_owned(), [body.at(0x174), body.at(0x178)]);
                    }
                    if let Some(alternate) = capture.weapon.alternate_weapon.as_deref() {
                        self.wanted_alternates.insert(alternate.to_ascii_lowercase());
                    }
                    self.weapons.insert(lower.clone(), capture.weapon);
                }
                // An attachment variant that does not convert is left out of
                // its gun's menu.
                Err(e) if variant => self.variant_gaps.push(format!("{name}: {e:?}")),
                Err(e) => {
                    self.error
                        .get_or_insert_with(|| format!("NX1 {name} definition: {e:?}"));
                }
            }
        }
        Ok(())
    }
}

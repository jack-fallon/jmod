use std::collections::HashMap;
use std::path::PathBuf;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};

use crate::class_presets::default_presets;
use crate::class_setup::picker_icon_stems;

#[derive(Resource, Clone, Debug, Default)]
pub struct UiAssetRoot(pub Option<PathBuf>);

#[derive(Resource, Default)]
pub struct ClassSelectIconCache {
    pub images: HashMap<String, Handle<Image>>,

    pub warmed: bool,
}

impl ClassSelectIconCache {
    pub fn get(&self, stem: &str) -> Option<Handle<Image>> {
        self.images.get(stem).cloned()
    }
}

type DecodedClassIcons = Vec<(String, Image)>;

pub fn warm_class_select_icons(
    root: Res<UiAssetRoot>,
    mut cache: ResMut<ClassSelectIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut pending: Local<Option<Task<DecodedClassIcons>>>,
) {
    if cache.warmed {
        return;
    }
    if let Some(task) = pending.as_mut() {
        if let Some(decoded) = future::block_on(future::poll_once(task)) {
            for (stem, image) in decoded {
                cache.images.insert(stem, images.add(image));
            }
            // Publish completion only with the images so the open menu rebuilds.
            cache.warmed = true;
            *pending = None;
        }
        return;
    }
    let Some(games) = root.0.clone() else {
        return;
    };
    // Archive discovery and decoding must not hold up window event processing.
    *pending =
        Some(AsyncComputeTaskPool::get().spawn(async move { decode_class_select_icons(&games) }));
}

fn decode_class_select_icons(games: &std::path::Path) -> DecodedClassIcons {
    let started = std::time::Instant::now();
    let mut stems = Vec::new();
    for preset in default_presets() {
        if let Some(stem) = cac_weapon_image(preset.primary) {
            stems.push(stem);
        }
        if let Some(stem) = cac_weapon_image(preset.secondary) {
            stems.push(stem);
        }
        if let Some(stem) = cac_weapon_image(preset.lethal) {
            stems.push(stem);
        }
        if let Some(stem) = cac_weapon_image(preset.tactical) {
            stems.push(stem);
        }
        for attach in preset.primary_attachments {
            if let Some(stem) = cac_attachment_image(attach) {
                stems.push(stem);
            }
        }
        for attach in preset.secondary_attachments {
            if let Some(stem) = cac_attachment_image(attach) {
                stems.push(stem);
            }
        }
        for perk in preset.perks {
            stems.push(cac_material_iwd_stem(perk.reference));
        }
        stems.push(cac_material_iwd_stem(preset.deathstreak));
    }
    stems.sort_unstable();
    stems.dedup();
    for stem in picker_icon_stems() {
        if !stems.contains(&stem) {
            stems.push(stem);
        }
    }

    let mut decoded = Vec::new();
    let mut missing = 0usize;
    for stem in stems {
        match assets::decode_ui_image(games, stem) {
            Ok(Some((width, height, pixels))) => {
                decoded.push((stem.to_owned(), rgba_ui_image(width, height, pixels)));
            }
            Ok(None) => {
                missing += 1;
            }
            Err(error) => {
                diag::warn!(Ui, "class icons: {stem}: {error}");
                missing += 1;
            }
        }
    }
    diag::info!(
        Ui,
        "class icons: decoded {} from IWD ({missing} missing) in {:.1}ms on worker",
        decoded.len(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    decoded
}

pub(crate) fn rgba_ui_image(width: u32, height: u32, pixels: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

pub fn cac_weapon_image(weapon_name: &str) -> Option<&'static str> {
    let weapon_name = weapon_name.rsplit('/').next().unwrap_or(weapon_name);
    let stem = weapon_name
        .strip_suffix("_mp")
        .unwrap_or(weapon_name)
        .to_ascii_lowercase();
    Some(match stem.as_str() {
        "ak47" => "weapon_ak47",
        "m4" => "weapon_m4carbine",
        "famas" => "weapon_famas",
        "scar" => "weapon_scar_h",
        "tar21" => "weapon_tavor",
        "fal" => "weapon_fnfal",
        "m16" => "weapon_m16a4",
        "masada" => "weapon_masada",
        "fn2000" => "weapon_fn2000",
        "ump45" => "weapon_ump45_iron",
        "mp5k" => "weapon_mp5k",
        "uzi" => "weapon_mini_uzi",
        "p90" => "weapon_p90",
        "kriss" => "weapon_kriss",
        "rpd" => "weapon_rpd",
        "sa80" => "weapon_sa80",
        "mg4" => "weapon_mg4",
        "m240" => "weapon_m240",
        "aug" => "weapon_steyraug",
        "barrett" => "weapon_barrett50cal",
        "cheytac" => "weapon_cheytac_scope",
        "wa2000" => "weapon_wa2000",
        "m21" => "weapon_m14ebr",
        "ranger" => "weapon_ranger",
        "model1887" => "weapon_model1887",
        "striker" => "weapon_striker",
        "aa12" => "weapon_aa12",
        "m1014" => "weapon_benelli_m4",
        "spas12" => "weapon_spas12",
        "usp" => "weapon_usp_45",
        "beretta" => "weapon_m9beretta",
        "deserteagle" => "weapon_desert_eagle",
        "coltanaconda" => "weapon_colt_anaconda",
        "glock" => "weapon_glock",
        "beretta393" => "weapon_beretta393",
        "pp2000" => "weapon_pp2000",
        "tmp" => "weapon_tmp",
        "at4" => "weapon_at4",
        "rpg" => "weapon_rpg7",
        "stinger" => "weapon_stinger",
        "javelin" => "weapon_javelin",
        "riotshield" => "weapon_riot_shield",
        "semtex" => "cardicon_semtex",
        "frag_grenade" => "weapon_fraggrenade",
        "throwingknife" => "cardicon_throwing_knive",
        "claymore" => "weapon_claymore",
        "c4" => "weapon_c4",
        "flash_grenade" => "weapon_flashbang",
        "smoke_grenade" => "weapon_smokegrenade",
        "concussion_grenade" => "weapon_concgrenade",
        "flare" => "specialty_tactical_insert",
        _ => return None,
    })
}

pub fn cac_material_iwd_stem(material: &str) -> &str {
    match material {
        "specialty_onemanarmy" => "specialty_one_man_army",
        "specialty_coldblooded" => "specialty_cold_blooded",
        "specialty_dangerclose" => "specialty_danger_close",
        "specialty_localjammer" => "specialty_scrambler",
        "equipment_frag" => "weapon_fraggrenade",
        "equipment_semtex" => "cardicon_semtex",
        "equipment_c4" => "weapon_c4",
        "equipment_claymore" => "weapon_claymore",
        "equipment_throwing_knife" => "cardicon_throwing_knive",
        "equipment_flare" => "specialty_tactical_insert",
        "weapon_semtex" => "cardicon_semtex",
        "weapon_cheytac" => "weapon_cheytac_scope",
        "killiconmelee" => "cardicon_throwing_knive",
        other => other,
    }
}

/// The menu image stem for a Create a Class offer's picture. `key` is the
/// offer (`t5:weapon/ak47_mp`, or `…+attachment` for an attachment) and
/// `image` the material its tables name. MW2's pictures are found by bare
/// name in MW2's IWDs; every other game's picture is that game's material
/// (`t5:material/menu_mp_weapons_ak47`), which the menu image cache reads
/// from that game's IWDs or, for Black Ops II, from the icons its zones
/// gave at startup. A bare name from another game would be looked for in
/// MW2's IWDs only and come back blank.
pub fn cac_icon_stem(key: &str, image: &str) -> String {
    let image = image.trim();
    if image.is_empty() || image.contains(':') || image.starts_with("nx1/") {
        return image.to_owned();
    }
    match key.split_once(':').map(|(namespace, _)| namespace) {
        Some(namespace) if namespace != "iw4" && namespace != "nx1" && !namespace.is_empty() => {
            format!("{namespace}:material/{image}")
        }
        _ => cac_material_iwd_stem(image).to_owned(),
    }
}

/// COD4's Create a Class picture (in its IWDs) for one of its guns, e.g.
/// `m16_mp` → `weapon_m16a4`. COD4's statsTable, which names these, is in
/// its zones, so the few dozen guns are listed here.
pub fn cod4_cac_picture(weapon: &str) -> Option<&'static str> {
    let weapon = weapon.rsplit('/').next().unwrap_or(weapon);
    Some(match weapon.strip_suffix("_mp").unwrap_or(weapon) {
        "ak47" => "weapon_ak47",
        "ak74u" => "weapon_aks74u",
        "m16" => "weapon_m16a4",
        "m4" => "weapon_m4carbine",
        "g3" => "weapon_g3",
        "g36c" => "weapon_g36c",
        "m14" => "weapon_m14",
        "mp44" => "weapon_mp44",
        "mp5" => "weapon_mp5",
        "skorpion" => "weapon_skorpion",
        "uzi" => "weapon_mini_uzi",
        "p90" => "weapon_p90",
        "saw" => "weapon_m249saw",
        "rpd" => "weapon_rpd",
        "m60e4" => "weapon_m60e4",
        "dragunov" => "weapon_dragunovsvd",
        "m40a3" => "weapon_m40a3",
        "barrett" => "weapon_barrett50cal",
        "remington700" => "weapon_remington700",
        "m21" => "weapon_m14_scoped",
        "winchester1200" => "weapon_winchester1200",
        "m1014" => "weapon_benelli_m4",
        "beretta" => "weapon_m9beretta",
        "colt45" => "weapon_colt_45",
        "usp" => "weapon_usp_45",
        "deserteagle" | "deserteaglegold" => "weapon_desert_eagle",
        "rpg" => "weapon_rpg7",
        "at4" => "weapon_at4",
        "c4" => "weapon_c4",
        "claymore" => "weapon_claymore",
        "frag_grenade" | "frag_grenade_short" => "weapon_fraggrenade",
        "flash_grenade" => "weapon_flashbang",
        "concussion_grenade" => "weapon_concgrenade",
        "smoke_grenade" => "weapon_smokegrenade",
        _ => return None,
    })
}

/// The picture for an offer whose tables name none: MW2's picture of the
/// same gun (`cac_weapon_image`), or for an attachment (`weapon+name`) MW2's
/// picture of that attachment.
pub fn cac_fallback_image(key: &str) -> Option<String> {
    match key.split_once('+') {
        // An attachment with no picture of its own shows its gun's.
        Some((weapon, attachment)) => cac_attachment_image(attachment)
            .map(str::to_owned)
            .or_else(|| cac_weapon_image(weapon).map(str::to_owned)),
        None => cac_weapon_image(key).map(str::to_owned),
    }
}

pub fn cac_attachment_image(token: &str) -> Option<&'static str> {
    let token = token.rsplit('/').next().unwrap_or(token);
    let normalized = token
        .trim()
        .strip_suffix("_mp")
        .unwrap_or(token.trim())
        .to_ascii_lowercase();
    let token = normalized
        .split('_')
        .rev()
        .find(|part| attachment_material(part).is_some())
        .unwrap_or(normalized.as_str());
    attachment_material(token)
}

fn attachment_material(token: &str) -> Option<&'static str> {
    Some(match token {
        "acog" => "weapon_attachment_acog",
        "eotech" => "weapon_attachment_eotech",
        "reflex" => "weapon_attachment_reflex",
        "thermal" => "weapon_attachment_thermal",
        "silencer" | "suppressor" => "weapon_attachment_suppressor",
        "grip" => "weapon_attachment_grip",
        "fmj" => "weapon_attachment_fmj",
        "xmags" | "mags" => "weapon_attachment_mags",
        "gl" | "m203" | "gp25" => "weapon_attachment_m203",
        "shotgun" => "weapon_attachment_shotgun",
        "heartbeat" => "weapon_attachment_heartbeat",
        "akimbo" => "weapon_attachment_akimbo",
        "tactical" => "weapon_attachment_tactical",
        // WaW ships no attachment pictures: MW2's of the nearest kind.
        "silenced" => "weapon_attachment_suppressor",
        "bigammo" => "weapon_attachment_mags",
        "telescopic" => "weapon_attachment_acog",
        "aperture" => "weapon_attachment_reflex",
        "bipod" => "weapon_attachment_grip",
        "bayonet" => "t4:material/hud_bayonet",
        _ => return None,
    })
}

pub fn pretty_weapon_name(weapon: &str) -> String {
    // An attachment variant (`gun+att`) with no name text of its own: WaW's
    // attachments are named only in its menus, so name them as WaW does.
    if let Some((_, attachment)) = weapon.split_once('+') {
        return attachment_caption(attachment);
    }
    let weapon = weapon.rsplit('/').next().unwrap_or(weapon);
    weapon
        .strip_suffix("_mp")
        .unwrap_or(weapon)
        .replace('_', " ")
        .to_ascii_uppercase()
}

fn attachment_caption(attachment: &str) -> String {
    match attachment {
        "aperture" => "Aperture Sight",
        "telescopic" => "Telescopic Sight",
        "silenced" => "Suppressor",
        "gl" => "Rifle Grenade",
        "bayonet" => "Bayonet",
        "bipod" => "Bipod",
        "bigammo" => "Drum Magazine",
        "flash" => "Flash Hider",
        "scoped" => "Sniper Scope",
        "grip" => "Grip",
        "sawoff" => "Sawed Off",
        "reflex" => "Red Dot Sight",
        "acog" => "ACOG Scope",
        other => return other.replace('_', " ").to_ascii_uppercase(),
    }
    .to_owned()
}

/// Test hook (`JMOD_CAC_ICON_AUDIT=1`): once every game's weapons are in,
/// resolve the picture of every weapon and attachment Create a Class offers
/// the way the menu does, and log each row's offers and every picture that
/// comes back blank (`cac audit:` lines).
pub fn audit_cac_icons(
    catalog: Res<crate::ClassLoadoutCatalog>,
    root: Res<UiAssetRoot>,
    identity: Option<Res<frame::LaunchIdentity>>,
    menus: Option<Res<assets::MenuCatalog>>,
    mut pending: Local<Option<Task<()>>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    if let Some(task) = pending.as_mut() {
        if future::block_on(future::poll_once(task)).is_some() {
            *done = true;
            *pending = None;
        }
        return;
    }
    if !catalog.loaded || std::env::var_os("JMOD_CAC_ICON_AUDIT").is_none() {
        return;
    }
    let mw2_root = root.0.clone();
    let installed = identity.map(|identity| identity.games_root.clone());
    let mut jobs: Vec<(String, String)> = Vec::new();
    let rows = [
        ("primary", &catalog.primary),
        ("secondary", &catalog.secondary),
        ("lethal", &catalog.lethal),
        ("tactical", &catalog.tactical),
        ("equipment", &catalog.equipment),
    ];
    let own_icon = |key: &str| {
        catalog
            .previews
            .get(key)
            .map(|preview| preview.image.clone())
            .filter(|image| !image.is_empty())
            .map(|image| cac_icon_stem(key, &image))
            .or_else(|| cac_fallback_image(key))
            .unwrap_or_default()
    };
    let icon = |key: &str| {
        let stem = own_icon(key);
        match key.split_once('+') {
            Some((gun, _)) if stem.is_empty() => own_icon(gun),
            _ => stem,
        }
    };
    // MW2's pictures: the menu zone's own images first, then the IWD image
    // the material names, as the menu image cache looks them up.
    let mw2_image = |stem: &str| -> Option<String> {
        let menus = menus.as_deref()?;
        if menus.zone_image(stem).is_some() {
            return None;
        }
        Some(menus.material_image(stem).unwrap_or(stem).to_owned())
    };
    for (row, offers) in rows {
        let keys: Vec<&str> = offers.iter().map(|offer| offer.key.as_str()).collect();
        diag::info!(Ui, "cac audit: {row} offers {}: {}", keys.len(), keys.join(" "));
        for offer in offers.iter() {
            let mut push = |key: String| {
                let stem = icon(&key);
                // A bare MW2 stem the menu zone holds is found; otherwise
                // the IWD image its material names is looked for.
                let lookup = if stem.is_empty() || stem.contains(':') {
                    Some(stem.clone())
                } else {
                    mw2_image(&stem)
                };
                if let Some(lookup) = lookup {
                    jobs.push((key, lookup));
                }
            };
            push(offer.key.clone());
            for attachment in &offer.attachments {
                push(crate::class_setup::attachment_preview_key(&offer.key, attachment));
            }
        }
    }
    *pending = Some(AsyncComputeTaskPool::get().spawn(async move {
        let mut cache: HashMap<String, bool> = HashMap::new();
        let mut blank = Vec::new();
        let mut missing = Vec::new();
        let total = jobs.len();
        for (key, stem) in jobs {
            if stem.is_empty() {
                blank.push(key);
                continue;
            }
            let found = *cache.entry(stem.clone()).or_insert_with(|| {
                let source = if stem.contains(":material/") {
                    installed.as_deref().or(mw2_root.as_deref())
                } else {
                    mw2_root.as_deref()
                };
                source.is_some_and(|games| {
                    matches!(assets::decode_ui_image(games, &stem), Ok(Some(_)))
                })
            });
            if !found {
                missing.push(format!("{key}={stem}"));
            }
        }
        diag::info!(
            Ui,
            "cac audit: {total} pictures, {} with no image named, {} named but not found",
            blank.len(),
            missing.len()
        );
        for key in &blank {
            diag::info!(Ui, "cac audit: no image named: {key}");
        }
        for entry in &missing {
            diag::info!(Ui, "cac audit: not found: {entry}");
        }
    }));
}

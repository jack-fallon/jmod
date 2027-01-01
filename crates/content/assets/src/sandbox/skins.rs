//! Sandbox skins and vehicles from other maps. Each MW2 map ships only its own two
//! factions' soldiers, and campaign levels their own cast, so a skin worn from
//! elsewhere is borrowed at load: its source zone is walked beside the map
//! for that body and head alone (`lane::iw4::walk_soldier_donor`), and the
//! models join the map's catalog as extras (never a team's kit) with their
//! materials and images.
//!
//! Which zone has which soldiers is the index, built once in the background
//! (every MW2 multiplayer, campaign and Spec Ops zone walked for names) and
//! kept in `Data/sandbox/skin_index.json`; it lists each zone's
//! intact, drivable vehicles too. The wardrobe (soldiers) and the garage
//! (vehicles) are the borrowed models a Sandbox load fetches, set by the game
//! before it loads ([`set_wardrobe`], [`set_garage`]); a borrowed vehicle
//! joins the map's static models, so it is a prop like the map's own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};

const INDEX_VERSION: u32 = 4;
/// Zones walked at once while indexing (each holds its inflated zone).
const INDEX_WORKERS: usize = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkinIndex {
    pub version: u32,
    pub zones: Vec<IndexedZone>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexedZone {
    /// `iw4:<stem>`.
    pub zone: String,
    pub bytes: u64,
    pub campaign: bool,
    /// Wearable bodies, then heads.
    pub names: Vec<String>,
    /// Intact, drivable vehicle models.
    #[serde(default)]
    pub vehicles: Vec<String>,
    /// Every model that can be a Sandbox prop (the editor's library).
    #[serde(default)]
    pub props: Vec<String>,
    /// First-person sleeves a worn body can borrow from here.
    #[serde(default)]
    pub arms: Vec<String>,
}

impl SkinIndex {
    /// The smallest zone holding `name` (quickest to borrow from).
    pub fn source_of(&self, name: &str) -> Option<&IndexedZone> {
        self.zones
            .iter()
            .filter(|zone| zone.names.iter().chain(&zone.vehicles).any(|n| n == name))
            .min_by_key(|zone| zone.bytes)
    }

    /// The smallest zone with a prop of this model.
    pub fn source_of_prop(&self, name: &str) -> Option<&IndexedZone> {
        self.zones.iter().filter(|zone| zone.props.iter().any(|n| n == name)).min_by_key(|zone| zone.bytes)
    }

    /// Every prop model of every multiplayer map, each once, with the map it
    /// comes from (the smallest that has it).
    /// Each multiplayer map with props, and its props (for browsing one map).
    pub fn zone_props(&self) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = self
            .zones
            .iter()
            .filter(|z| !z.campaign && !z.props.is_empty())
            .map(|z| {
                let mut props = z.props.clone();
                props.sort();
                (z.zone.clone(), props)
            })
            .collect();
        out.sort();
        out
    }

    pub fn library(&self) -> Vec<(String, String)> {
        let mut seen = std::collections::HashMap::<&str, (&str, u64)>::new();
        for zone in self.zones.iter().filter(|z| !z.campaign) {
            for name in &zone.props {
                let entry = seen.entry(name.as_str()).or_insert((zone.zone.as_str(), zone.bytes));
                if zone.bytes < entry.1 {
                    *entry = (zone.zone.as_str(), zone.bytes);
                }
            }
        }
        let mut out: Vec<(String, String)> = seen.into_iter().map(|(n, (z, _))| (n.to_owned(), z.to_owned())).collect();
        out.sort();
        out
    }

    /// Every drivable vehicle, each once.
    pub fn vehicles(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .zones
            .iter()
            .flat_map(|zone| zone.vehicles.iter().map(String::as_str))
            .filter(|name| crate::sandbox::drivable_vehicle(name))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Every wearable body, each once, with whether it is a campaign one.
    pub fn bodies(&self) -> Vec<(&str, bool)> {
        let mut out: Vec<(&str, bool)> = Vec::new();
        for zone in &self.zones {
            for name in &zone.names {
                if asset_model::is_wearable_body(name) && !out.iter().any(|(n, _)| n == name) {
                    out.push((name, zone.campaign));
                }
            }
        }
        out.sort_unstable();
        out
    }

    pub fn heads(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .zones
            .iter()
            .flat_map(|zone| zone.names.iter().map(String::as_str))
            .filter(|name| asset_model::is_soldier_head(name))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

static INDEX: RwLock<Option<Arc<SkinIndex>>> = RwLock::new(None);
static BUILDING: Mutex<Option<(usize, usize)>> = Mutex::new(None);
static WARDROBE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static GARAGE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LIBRARY: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The models from other maps the next load borrows as props (the map's
/// props whose models the host has not).
pub fn set_library(names: Vec<String>) {
    *LIBRARY.lock().unwrap_or_else(|poison| poison.into_inner()) = names;
}

pub fn library() -> Vec<String> {
    LIBRARY.lock().unwrap_or_else(|poison| poison.into_inner()).clone()
}

fn index_path() -> PathBuf {
    crate::sandbox::layout::sandbox_data_dir().join("skin_index.json")
}

/// The index, read from disk the first time; None until one is built.
pub fn index() -> Option<Arc<SkinIndex>> {
    if let Some(index) = INDEX.read().ok()?.as_ref() {
        return Some(Arc::clone(index));
    }
    let text = std::fs::read_to_string(index_path()).ok()?;
    let index: SkinIndex = serde_json::from_str(&text).ok()?;
    if index.version != INDEX_VERSION {
        return None;
    }
    let index = Arc::new(index);
    *INDEX.write().ok()? = Some(Arc::clone(&index));
    Some(index)
}

/// Zones walked so far and in all, while the index is being built.
pub fn index_progress() -> Option<(usize, usize)> {
    *BUILDING.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Every MW2 zone with soldiers worth indexing: multiplayer maps (DLC too),
/// campaign levels and Spec Ops missions.
fn indexed_zones(root: &crate::GamesRoot) -> Vec<(String, PathBuf, bool)> {
    let mut out = Vec::new();
    for map in crate::list_mp_maps(root) {
        if !map.starts_with("iw4:") {
            continue;
        }
        if let Ok(found) = crate::find_zone_file(root, &map) {
            out.push((map, found.path, false));
        }
    }
    // Campaign zones share a language folder; list it whole (Spec Ops
    // missions are addons the map list leaves out).
    let folder = crate::list_sp_maps(root)
        .first()
        .and_then(|map| crate::find_zone_file(root, map).ok())
        .and_then(|found| found.path.parent().map(Path::to_path_buf));
    if let Some(folder) = folder {
        const NOT_MAPS: &[&str] = &[
            "localized_", "code_", "common", "patch", "ui", "dlc", "iw4_credits", "mp_",
        ];
        let mut stems: Vec<(String, PathBuf)> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ff")))
            .filter_map(|path| {
                let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
                (!stem.ends_with("_load") && !NOT_MAPS.iter().any(|p| stem.starts_with(p)))
                    .then_some((stem, path))
            })
            .collect();
        stems.sort();
        out.extend(stems.into_iter().map(|(stem, path)| (format!("iw4:{stem}"), path, true)));
    }
    out
}

/// Builds the index on background threads unless it exists or is being
/// built. Walks every zone once (a few seconds each; minutes in all).
pub fn build_index_in_background() {
    if index().is_some() {
        return;
    }
    {
        let mut building = BUILDING.lock().unwrap_or_else(|poison| poison.into_inner());
        if building.is_some() {
            return;
        }
        *building = Some((0, 0));
    }
    std::thread::Builder::new()
        .name("skin index".into())
        .spawn(|| {
            let zones = match crate::games_root_from_env() {
                Ok(root) => indexed_zones(&root),
                Err(error) => {
                    diag::warn!(World, "skin index: {error}");
                    Vec::new()
                }
            };
            let index = walk_index(zones, INDEX_VERSION, &BUILDING, "skin index");
            save_index(&index, &index_path(), "skin index");
            if let Ok(mut slot) = INDEX.write() {
                *slot = Some(Arc::new(index));
            }
            *BUILDING.lock().unwrap_or_else(|poison| poison.into_inner()) = None;
        })
        .map_err(|error| diag::warn!(World, "skin index: no thread — {error}"))
        .ok();
}

/// Builds whichever prop index is missing and waits for both, so a Sandbox
/// map's props from other maps are found on a player's first load too
/// (about 30 s, once; later loads read the saved index). Stops waiting
/// when `canceled` says so.
pub fn wait_for_indexes(canceled: impl Fn() -> bool) {
    build_index_in_background();
    build_other_index_in_background();
    let pending = || {
        (index().is_none() && index_progress().is_some())
            || (other_index().is_none() && other_index_progress().is_some())
    };
    if !pending() {
        return;
    }
    let started = std::time::Instant::now();
    diag::info!(World, "sandbox: building the prop index before placing props (first run)");
    while pending() && !canceled() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    diag::info!(World, "sandbox: prop index ready after {:.1}s", started.elapsed().as_secs_f32());
}

/// Walks each zone for its soldiers, vehicles and props, a few at once,
/// counting progress in `building`.
fn walk_index(
    zones: Vec<(String, PathBuf, bool)>,
    version: u32,
    building: &Mutex<Option<(usize, usize)>>,
    what: &str,
) -> SkinIndex {
    let started = std::time::Instant::now();
    let total = zones.len();
    *building.lock().unwrap_or_else(|poison| poison.into_inner()) = Some((0, total));
    let queue = Mutex::new(zones.into_iter());
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..INDEX_WORKERS {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().unwrap_or_else(|p| p.into_inner()).next();
                    let Some((zone, path, campaign)) = next else {
                        break;
                    };
                    let bytes = std::fs::metadata(&path).map_or(0, |meta| meta.len());
                    let walked = std::panic::catch_unwind(|| {
                        crate::lane::iw4::walk_soldier_donor(&path, crate::MaterialCatalog::default(), &|_| false)
                    })
                    .unwrap_or_else(|_| Err("walk panicked".to_owned()));
                    match walked {
                        Ok(donor) => {
                            diag::info!(World, "{what}: {zone}: {} soldier models", donor.names.len());
                            if !donor.names.is_empty()
                                || !donor.vehicles.is_empty()
                                || !donor.props.is_empty()
                                || !donor.arm_names.is_empty()
                            {
                                found.lock().unwrap_or_else(|p| p.into_inner()).push(IndexedZone {
                                    zone,
                                    bytes,
                                    campaign,
                                    names: donor.names,
                                    vehicles: donor.vehicles,
                                    props: donor.props,
                                    arms: donor.arm_names,
                                });
                            }
                        }
                        Err(error) => diag::warn!(World, "{what}: {zone}: {error}"),
                    }
                    if let Some((done, _)) = building.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
                        *done += 1;
                    }
                }
            });
        }
    });
    let mut zones = found.into_inner().unwrap_or_else(|p| p.into_inner());
    zones.sort_by(|a, b| a.zone.cmp(&b.zone));
    let index = SkinIndex { version, zones };
    diag::info!(
        World,
        "{what}: {} zones with soldiers, {} bodies, in {:.1}s",
        index.zones.len(),
        index.bodies().len(),
        started.elapsed().as_secs_f32()
    );
    index
}

fn save_index(index: &SkinIndex, path: &Path, what: &str) {
    match serde_json::to_string_pretty(index) {
        Ok(text) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(error) = std::fs::write(path, text) {
                diag::warn!(World, "{what}: not saved to {} — {error}", path.display());
            }
        }
        Err(error) => diag::warn!(World, "{what}: {error}"),
    }
}

// Every other game's soldiers (MW3, Black Ops, COD4, World at War, Black
// Ops II): a second index beside MW2's (whose file and version stay as they
// are), keyed `iw5:<stem>`, `t5:<stem>`, `iw3:<stem>`, `t4:<stem>`,
// `t6:<stem>`, for the outfits those games add to Create a Class.
/// 3: zones list their first-person sleeves (`arms`).
/// 4: WaW's `localized_mp_*` (its multiplayer teams) and Black Ops'
/// `common_zombie`; COD4's multiplayer sleeves.
/// 6: Black Ops II's campaign levels, read to their end.
/// 7: only sleeves whose textures are in the zone.
const OTHER_INDEX_VERSION: u32 = 7;
static OTHER_INDEX: RwLock<Option<Arc<SkinIndex>>> = RwLock::new(None);
static OTHER_BUILDING: Mutex<Option<(usize, usize)>> = Mutex::new(None);

fn other_index_path() -> PathBuf {
    crate::sandbox::layout::sandbox_data_dir().join("outfit_index_other.json")
}

/// The MW3 and Black Ops soldier index; None until one is built.
pub fn other_index() -> Option<Arc<SkinIndex>> {
    if let Some(index) = OTHER_INDEX.read().ok()?.as_ref() {
        return Some(Arc::clone(index));
    }
    let text = std::fs::read_to_string(other_index_path()).ok()?;
    let index: SkinIndex = serde_json::from_str(&text).ok()?;
    // An older index is served until its rebuild is done, so the outfits
    // stay offered meanwhile.
    if !(2..=OTHER_INDEX_VERSION).contains(&index.version) {
        return None;
    }
    let index = Arc::new(index);
    *OTHER_INDEX.write().ok()? = Some(Arc::clone(&index));
    Some(index)
}

pub fn other_index_progress() -> Option<(usize, usize)> {
    *OTHER_BUILDING.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The installed zone that lends `game:model` (`iw4` from MW2's index, `iw5`
/// and `t5` from the other one): the smallest that has it.
pub fn source_in(game: &str, name: &str) -> Option<IndexedZone> {
    let index = if game == "iw4" { index() } else { other_index() }?;
    let prefix = format!("{game}:");
    index
        .zones
        .iter()
        .filter(|zone| zone.zone.starts_with(&prefix))
        .filter(|zone| zone.names.iter().chain(&zone.vehicles).any(|n| n == name))
        .min_by_key(|zone| zone.lending_order(name))
        .cloned()
}

impl IndexedZone {
    /// Which zone lends `name` first, lowest: one with a head for it, a whole
    /// zone before a part of a level (which needs its level's too), then the
    /// smallest.
    pub fn lending_order(&self, name: &str) -> (bool, bool, u64) {
        (!self.lends_head_for(name), self.zone.contains("_gump_"), self.bytes)
    }

    /// Whether a body worn from this zone comes with a head: it has its own,
    /// or the zone has one that goes with it (a World at War honor guard
    /// is in Nacht der Untoten with only Marine heads).
    pub fn lends_head_for(&self, body: &str) -> bool {
        if !asset_model::is_wearable_body(body) || asset_model::body_has_own_head(body) {
            return true;
        }
        let heads: Vec<&str> = self
            .names
            .iter()
            .map(String::as_str)
            .filter(|name| asset_model::is_soldier_head(name))
            .collect();
        asset_model::head_for_body(body, &heads).is_some()
    }
}

/// Every other game's zone that can hold characters: multiplayer maps,
/// campaign levels, Spec Ops and Zombies, each stem once per game. Black Ops
/// II keeps its multiplayer soldiers in faction zones (`faction_seals_mp`),
/// so its maps are left out; its Zombies maps carry their own cast. WaW
/// keeps each multiplayer map's two teams, bodies and sleeves, in its
/// `localized_mp_*` zone, and Black Ops its POW sleeves in `common_zombie`;
/// those are walked too.
fn other_indexed_zones(root: &crate::GamesRoot) -> Vec<(String, PathBuf, bool)> {
    const NOT_MAPS: &[&str] = &[
        "localized_", "code_", "common", "patch", "ui", "frontend", "en_", "dlc", "terminal",
    ];
    let mut out: Vec<(String, PathBuf, bool)> = Vec::new();
    let mut stack = vec![(root.0.clone(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 4 {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ff")) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_ascii_lowercase) else {
                continue;
            };
            let shared_cast = stem == "common_zombie" || stem.starts_with("localized_mp_");
            if stem.ends_with("_load") || (!shared_cast && NOT_MAPS.iter().any(|p| stem.starts_with(p))) {
                continue;
            }
            let game = match crate::zone_game_for_path(&path) {
                Some(crate::ZoneGame::Iw5) => "iw5",
                Some(crate::ZoneGame::T5) => "t5",
                Some(crate::ZoneGame::Iw3) => "iw3",
                Some(crate::ZoneGame::T4) => "t4",
                Some(crate::ZoneGame::T6) if t6_soldier_zone(&stem) => "t6",
                _ => continue,
            };
            if shared_cast && !matches!((game, stem.as_str()), ("t5", "common_zombie") | ("t4", _)) {
                continue;
            }
            let key = format!("{game}:{stem}");
            if !out.iter().any(|(k, _, _)| *k == key) {
                let campaign = !stem.starts_with("mp_") && !stem.starts_with("faction_");
                out.push((key, path, campaign));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A Black Ops II zone with soldiers of its own: a faction zone, a Zombies
/// map (not its patch, streaming `gump` or preallocation zones), a
/// Zombies mode zone (`so_zclassic_zm_transit`: Transit's and Buried's
/// cast live there, not in the map), or a campaign level or one of its
/// `gump` parts (`la_1_gump_1a`), which bring in much of its cast.
fn t6_soldier_zone(stem: &str) -> bool {
    let campaign = !["faction_", "mp_", "zm_", "so_", "su_", "weapon"]
        .iter()
        .any(|other| stem.starts_with(other));
    if campaign {
        return true;
    }
    (stem.starts_with("faction_") && stem.ends_with("_mp"))
        || stem.starts_with("so_z")
        || (stem.starts_with("zm_")
            && !["_patch", "_gump", "prealloc"].iter().any(|part| stem.contains(part)))
}

/// Builds the other games' index on background threads unless it
/// exists or is being built.
pub fn build_other_index_in_background() {
    if other_index().is_some_and(|index| index.version == OTHER_INDEX_VERSION) {
        return;
    }
    {
        let mut building = OTHER_BUILDING.lock().unwrap_or_else(|poison| poison.into_inner());
        if building.is_some() {
            return;
        }
        *building = Some((0, 0));
    }
    std::thread::Builder::new()
        .name("outfit index".into())
        .spawn(|| {
            let zones = match crate::games_root_from_env() {
                Ok(root) => other_indexed_zones(&root),
                Err(error) => {
                    diag::warn!(World, "outfit index: {error}");
                    Vec::new()
                }
            };
            let index = walk_index(zones, OTHER_INDEX_VERSION, &OTHER_BUILDING, "outfit index");
            save_index(&index, &other_index_path(), "outfit index");
            if let Ok(mut slot) = OTHER_INDEX.write() {
                *slot = Some(Arc::new(index));
            }
            *OTHER_BUILDING.lock().unwrap_or_else(|poison| poison.into_inner()) = None;
        })
        .map_err(|error| diag::warn!(World, "outfit index: no thread — {error}"))
        .ok();
}

/// The models the next load borrows (empty outside Sandbox).
pub fn set_wardrobe(names: Vec<String>) {
    *WARDROBE.lock().unwrap_or_else(|poison| poison.into_inner()) = names;
}

pub fn wardrobe() -> Vec<String> {
    WARDROBE.lock().unwrap_or_else(|poison| poison.into_inner()).clone()
}

static WORN: Mutex<Option<String>> = Mutex::new(None);
static OUTFITS_WORN: Mutex<[Option<String>; 2]> = Mutex::new([None, None]);

/// A body somebody wears: its game and its name there.
pub type WornBody = (crate::AssetNamespace, String);

/// The body this player wears in Sandbox (None: the team's), so the next
/// load holds its guns in that body's sleeves. Another game's body is named
/// `game:body`.
pub fn set_worn(body: Option<String>) {
    *WORN.lock().unwrap_or_else(|poison| poison.into_inner()) = body;
}

/// The bodies of the outfits this player picked in Appearance for each side
/// (allies, axis), named as [`set_worn`]'s: every match holds its guns in
/// their sleeves.
pub fn set_outfits_worn(bodies: [Option<String>; 2]) {
    *OUTFITS_WORN.lock().unwrap_or_else(|poison| poison.into_inner()) = bodies;
}

fn parse_worn(name: &str) -> WornBody {
    name.split_once(':')
        .and_then(|(game, body)| Some((crate::AssetNamespace::parse(game)?, body.to_owned())))
        .unwrap_or_else(|| (crate::AssetNamespace::Iw4, name.to_owned()))
}

/// The body this player wears on each side (allies, axis): Sandbox's pick on
/// both, else the side's outfit. None: the team's.
pub fn worn() -> [Option<WornBody>; 2] {
    let sandbox = WORN.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    let outfits = OUTFITS_WORN.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    outfits.map(|outfit| sandbox.clone().or(outfit).as_deref().map(parse_worn))
}

/// The sleeves the last load held guns in for the body Sandbox wore
/// (None: the team's).
static LOADED_SLEEVES: Mutex<Option<String>> = Mutex::new(None);
/// Bodies the last loads found no sleeves for, so wearing one again needs no
/// load for them.
static NO_SLEEVES: Mutex<Vec<WornBody>> = Mutex::new(Vec::new());

/// Whether the match about to load is Zombies.
static ZOMBIES_MATCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Which of a Zombies map's four characters this player is.
static ZOMBIES_CHARACTER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_zombies_match(on: bool) {
    ZOMBIES_MATCH.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the zone at `path` is about to be played as Black Ops 2 Zombies.
pub(crate) fn is_bo2_zombies(path: &std::path::Path) -> bool {
    ZOMBIES_MATCH.load(std::sync::atomic::Ordering::Relaxed)
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|zone| zone.starts_with("zm_") && asset_transport::plays_zombies(&crate::match_load::bo2_level(zone)))
}

pub fn zombies_character() -> u8 {
    ZOMBIES_CHARACTER.load(std::sync::atomic::Ordering::Relaxed)
}

/// Another of the four characters than the last match's.
fn roll_character() -> u8 {
    use std::sync::atomic::Ordering::Relaxed;
    let roll = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| (t.as_millis() / 7 % 3) as u8 + 1);
    let who = (ZOMBIES_CHARACTER.load(Relaxed) + roll) % 4;
    ZOMBIES_CHARACTER.store(who, Relaxed);
    who
}

/// The zone with the hands of a Black Ops 2 Zombies map's four characters,
/// and those hands in the order their voices are numbered, when the map at `path` is about to be played.
fn bo2_cast(path: &std::path::Path) -> Option<(&'static str, [&'static str; 4])> {
    const FOUR: [&str; 4] = [
        "c_zom_oldman_viewhands",
        "c_zom_reporter_viewhands",
        "c_zom_farmgirl_viewhands",
        "c_zom_engineer_viewhands",
    ];
    if !is_bo2_zombies(path) {
        return None;
    }
    let zone = path.file_stem()?.to_str()?;
    Some(match zone {
        "zm_tomb" => (
            "t6:zm_tomb",
            [
                "c_zom_dempsey_viewhands",
                "c_zom_nikolai_viewhands",
                "c_zom_richtofen_viewhands",
                "c_zom_takeo_viewhands",
            ],
        ),
        "zm_prison" => (
            "t6:so_zclassic_zm_prison",
            [
                "c_zom_oleary_shortsleeve_viewhands",
                "c_zom_deluca_longsleeve_viewhands",
                "c_zom_handsome_sleeveless_viewhands",
                "c_zom_arlington_coat_viewhands",
            ],
        ),
        "zm_buried" => ("t6:so_zclassic_zm_buried", FOUR),
        "zm_highrise" => ("t6:so_zclassic_zm_transit", FOUR),
        "zm_transit"
            if asset_world::bo2_zombies_place(&crate::match_load::bo2_level(zone))
                .is_some_and(|place| place.zone == Some("so_zclassic_zm_transit")) =>
        {
            ("t6:so_zclassic_zm_transit", FOUR)
        }
        // The CDC's and the CIA's.
        _ => (
            "t6:so_zsurvival_zm_transit",
            [
                "c_zom_hazmat_viewhands",
                "c_zom_suit_viewhands",
                "c_zom_hazmat_viewhands",
                "c_zom_suit_viewhands",
            ],
        ),
    })
}

/// The arms of the character picked for a match on Black Ops' Zombies map
/// `zone`: another one each load.
pub fn zombies_arms(zone: &str, fpv: &asset_model::FpvMeshCatalog) -> Option<WornBody> {
    use std::sync::atomic::Ordering::Relaxed;
    const FOUR: [&str; 4] = [
        "viewmodel_usa_pow_arms",
        "viewmodel_rus_prisoner_arms",
        "viewmodel_vtn_nva_standard_arms",
        "viewmodel_usa_hazmat_arms",
    ];
    const COAST: [&str; 4] = [
        "viewmodel_zom_gellar_arms",
        "viewmodel_zom_englund_arms",
        "viewmodel_zom_rooker_arms",
        "viewmodel_zom_trejo_arms",
    ];
    if let Some((_, arms)) = bo2_cast(std::path::Path::new(zone)) {
        let (game, name) = (crate::AssetNamespace::T6, arms[usize::from(zombies_character())]);
        return fpv.contains(game, name).then(|| (game, name.to_owned()));
    }
    if !ZOMBIES_MATCH.load(Relaxed) || !asset_transport::plays_zombies(&format!("t5:{zone}")) {
        return None;
    }
    let who = roll_character();
    let game = crate::AssetNamespace::T5;
    let name = if zone == "zombie_coast" { COAST } else { FOUR }[usize::from(who)];
    // Five gives all four the same pair.
    let name = if zone == "zombie_pentagon" { FOUR[0] } else { name };
    fpv.contains(game, name).then(|| (game, name.to_owned()))
}

/// The sleeves (game and name) each side's worn body gets from the ones a
/// load holds: the pair picked across its game, else the closest there is.
pub fn loaded_sleeves(fpv: &asset_model::FpvMeshCatalog) -> [Option<WornBody>; 2] {
    worn().map(|worn| {
        let worn = worn?;
        let game = worn.0;
        let picked = sleeves_for(&worn).filter(|sleeves| fpv.contains(sleeves.game, &sleeves.name));
        if let Some(sleeves) = picked {
            return Some((sleeves.game, sleeves.name));
        }
        let here: Vec<&str> = fpv
            .names_in(game)
            .filter(|name| asset_model::is_arms_model(name))
            .filter(|name| game != crate::AssetNamespace::Iw3 || !asset_model::cod4_sleeves_break(name))
            .collect();
        let name = asset_model::arms_for_body(&worn.1, &here)?;
        Some((game, name))
    })
}

/// What the last load made of the bodies worn: the sleeves each side got.
pub fn set_loaded_sleeves(worn: &[Option<WornBody>; 2], sleeves: &[Option<WornBody>; 2]) {
    let mut none = NO_SLEEVES.lock().unwrap_or_else(|poison| poison.into_inner());
    for (body, got) in worn.iter().zip(sleeves) {
        if let Some(body) = body
            && got.is_none()
            && !none.contains(body)
        {
            none.push(body.clone());
        }
    }
    *LOADED_SLEEVES.lock().unwrap_or_else(|poison| poison.into_inner()) =
        sleeves[0].as_ref().map(|(_, name)| name.clone());
}

/// Whether wearing `body` in Sandbox needs a load for its sleeves: they
/// differ from the ones the loaded map holds guns in now.
pub fn body_changes_arms(body: Option<&str>) -> bool {
    let loaded = LOADED_SLEEVES.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    // Off the Sandbox body: back to the outfits' or the team's.
    let Some(body) = body.map(parse_worn) else {
        return loaded.is_some();
    };
    let none = NO_SLEEVES.lock().unwrap_or_else(|poison| poison.into_inner()).contains(&body);
    let wanted = if none {
        None
    } else {
        sleeves_for(&body)
            .map(|sleeves| asset_model::own_arms_name(&body.1).unwrap_or(sleeves.name))
    };
    wanted != loaded
}

/// The vehicles the next load borrows (empty outside Sandbox).
pub fn set_garage(names: Vec<String>) {
    *GARAGE.lock().unwrap_or_else(|poison| poison.into_inner()) = names;
}

/// The car every Sandbox map without an intact one of its own borrows, and
/// the zone it comes from.
pub const DEFAULT_VEHICLE: &str = "vehicle_suburban_destructible_dull";
const DEFAULT_VEHICLE_ZONE: &str = "iw4:mp_estate";

/// The soldiers a map without any of its own (COD4 and WaW play on MW2's
/// content) borrows in every mode, so its players are drawn: a body and its
/// head for each team, from the smallest base-game zone that has both.
pub const DEFAULT_SOLDIERS: [&str; 4] = asset_model::MW2_FALLBACK_SOLDIERS;
const DEFAULT_SOLDIERS_ZONE: &str = "iw4:mp_showdown";

pub fn garage() -> Vec<String> {
    GARAGE.lock().unwrap_or_else(|poison| poison.into_inner()).clone()
}

type DonorResult = (String, Result<crate::lane::iw4::SoldierDonor, String>);

/// The zone CoD Online's looks are borrowed from.
const CODOL_WARDROBE: &str = "codol:common_gametype_mp";

/// First-person sleeves to fetch: the game they are from, their name there,
/// and the smallest installed zone that has them.
pub struct Sleeves {
    pub game: crate::AssetNamespace,
    pub name: String,
    pub zone: String,
}

/// The first-person sleeves that go with a body among every pair its game
/// has; without one there, MW2's of the same unit (COD4's Marines and MW3's
/// SEAL divers, whose own pairs lack their textures). None when neither has
/// any, or no index is built yet.
pub fn sleeves_for(worn: &WornBody) -> Option<Sleeves> {
    if worn.0 == crate::AssetNamespace::Codol {
        // A look's arms are built with it.
        return Some(Sleeves {
            game: worn.0,
            name: crate::codol_characters::look_arms_name(outfits::key_id(&format!("codol:{}", worn.1))?),
            zone: CODOL_WARDROBE.to_owned(),
        });
    }
    sleeves_in(worn.0, &worn.1).or_else(|| {
        (worn.0 != crate::AssetNamespace::Iw4)
            .then(|| sleeves_in(crate::AssetNamespace::Iw4, &worn.1))
            .flatten()
    })
}

fn sleeves_in(game: crate::AssetNamespace, body: &str) -> Option<Sleeves> {
    let index = if game == crate::AssetNamespace::Iw4 { index() } else { other_index() }?;
    let prefix = format!("{}:", game.as_str());
    let zones = || index.zones.iter().filter(|zone| zone.zone.starts_with(&prefix));
    let mut arms: Vec<&str> = zones()
        .flat_map(|zone| zone.arms.iter().map(String::as_str))
        .filter(|name| game != crate::AssetNamespace::Iw3 || !asset_model::cod4_sleeves_break(name))
        .collect();
    arms.sort_unstable();
    arms.dedup();
    let name = asset_model::arms_for_body(body, &arms)?;
    let zone = zones()
        .filter(|zone| zone.arms.contains(&name))
        .min_by_key(|zone| (zone.zone.contains("_gump_"), zone.bytes))?;
    Some(Sleeves { game, zone: zone.zone.clone(), name })
}

/// Donor walks running beside a map walk ([`start_donors`]), one zone after
/// another on one thread: each walk holds a whole zone and everything its
/// sink captures until it is done, and six at once took gigabytes.
pub(crate) struct DonorJobs {
    handle: std::thread::JoinHandle<Vec<DonorResult>>,
}

/// Starts walking the zones the wardrobe borrows from, for a load of
/// `zone_ff`; `no_soldiers` (a map with none of its own) and `mw2_fallback`
/// (a map not from MW2, which draws players whose outfit it lacks in MW2's
/// soldiers) also borrow [`DEFAULT_SOLDIERS`]. None when nothing needs
/// borrowing.
pub(crate) fn start_donors(
    zone_ff: &Path,
    no_soldiers: bool,
    mw2_fallback: bool,
    seed: &crate::MaterialCatalog,
    report: &mut Vec<String>,
) -> Option<DonorJobs> {
    let mut wanted = wardrobe();
    for name in crate::outfit_catalog::appearance_wardrobe() {
        if !wanted.contains(&name) {
            wanted.push(name);
        }
    }
    let no_soldiers = no_soldiers || mw2_fallback;
    let mut garage = garage();
    let library = library();
    let worn: Vec<WornBody> = worn().into_iter().flatten().collect();
    let cast = bo2_cast(zone_ff);
    if wanted.is_empty()
        && garage.is_empty()
        && library.is_empty()
        && !no_soldiers
        && worn.is_empty()
        && cast.is_none()
    {
        return None;
    }
    let index = index();
    let here = zone_ff.file_stem()?.to_str()?.to_ascii_lowercase();
    let here_key = match crate::zone_game_for_path(zone_ff) {
        Some(crate::ZoneGame::Iw5) => format!("iw5:{here}"),
        Some(crate::ZoneGame::T5) => format!("t5:{here}"),
        Some(crate::ZoneGame::Iw3) => format!("iw3:{here}"),
        Some(crate::ZoneGame::T4) => format!("t4:{here}"),
        Some(crate::ZoneGame::T6) => format!("t6:{here}"),
        _ => format!("iw4:{here}"),
    };
    let here = format!("iw4:{here}");
    let here_zone = index
        .as_deref()
        .and_then(|index| index.zones.iter().find(|zone| zone.zone == here));
    // A map with an intact car of its own borrows none.
    if here_zone.is_some_and(|zone| {
        zone.vehicles
            .iter()
            .any(|name| crate::sandbox::drivable_vehicle(name))
    }) {
        garage.clear();
    }
    let here_names: Option<Vec<&String>> =
        here_zone.map(|zone| zone.names.iter().chain(&zone.vehicles).collect());
    // Each zone and the models it lends: the wanted ones, and for a body,
    // the head that goes with it there.
    let mut plan: Vec<(String, Vec<String>)> = Vec::new();
    let mut lend_from = |zone: &str, lend: Vec<String>| {
        match plan.iter_mut().find(|(at, _)| at == zone) {
            Some((_, names)) => names.extend(lend),
            None => plan.push((zone.to_owned(), lend)),
        }
    };
    if !wanted.is_empty() && index.is_none() {
        report.push(format!("skin donors: no index yet for {wanted:?}"));
    }
    for wanted_name in &wanted {
        // `iw5:body` / `t5:body` come from the MW3 and Black Ops index.
        let (game, name) = match wanted_name.split_once(':') {
            Some((game, name)) => (game, name.to_owned()),
            None => ("iw4", wanted_name.clone()),
        };
        if game == "iw4" && index.is_none() {
            continue;
        }
        if game == "codol" {
            lend_from(CODOL_WARDROBE, vec![name]);
            continue;
        }
        // NX1's join once the map is prepared (`nx1_map::dress_guests`).
        if game == "nx1" {
            continue;
        }
        if here_names.as_ref().is_some_and(|names| names.contains(&&name)) {
            continue;
        }
        let Some(source) = source_in(game, &name) else {
            report.push(format!("skin donors: `{wanted_name}` is in no indexed zone"));
            continue;
        };
        // The map being loaded has its own copy.
        if source.zone == here_key {
            continue;
        }
        if game != "iw4"
            && other_index().is_some_and(|other| {
                other.zones.iter().any(|zone| zone.zone == here_key && zone.names.contains(&name))
            })
        {
            continue;
        }
        let name = &name;
        let mut lend = vec![name.clone()];
        if asset_model::is_wearable_body(name) && !asset_model::body_has_own_head(name) {
            let heads: Vec<&str> = source
                .names
                .iter()
                .map(String::as_str)
                .filter(|n| asset_model::is_soldier_head(n))
                .collect();
            lend.extend(asset_model::head_for_body(name, &heads));
        }
        lend_from(&source.zone, lend);
    }
    // The sleeves of the bodies this player wears, from the smallest zone
    // with them (a campaign body's level often has none).
    let mut sleeves: Vec<(String, String)> = Vec::new();
    for body in &worn {
        let Some(Sleeves { name, zone, .. }) = sleeves_for(body) else {
            report.push(format!("skin donors: no sleeves known for {}:{}", body.0.as_str(), body.1));
            continue;
        };
        if zone == here_key || sleeves.iter().any(|(kept, _)| *kept == name) {
            continue;
        }
        report.push(format!("skin donors: sleeves {name} for {} from {zone}", body.1));
        lend_from(&zone, Vec::new());
        sleeves.push((name, zone));
    }
    if let Some((zone, arms)) = cast {
        roll_character();
        let own = worn.is_empty().then(|| arms[usize::from(zombies_character())]);
        // A ghost has others.
        let ghost = (zone == "t6:so_zclassic_zm_prison").then_some(asset_model::GHOST_HANDS);
        for name in own.into_iter().chain(ghost) {
            lend_from(zone, Vec::new());
            sleeves.push((name.to_owned(), zone.to_owned()));
        }
    }
    if no_soldiers {
        // Known without the index, which may not be built yet.
        lend_from(
            DEFAULT_SOLDIERS_ZONE,
            DEFAULT_SOLDIERS.iter().map(|name| (*name).to_owned()).collect(),
        );
    }
    for name in &garage {
        // The default car's map is known without the index.
        let source = index
            .as_deref()
            .and_then(|index| index.source_of(name))
            .map(|zone| zone.zone.as_str())
            .or((name == DEFAULT_VEHICLE).then_some(DEFAULT_VEHICLE_ZONE));
        let Some(source) = source else {
            report.push(format!("skin donors: `{name}` is in no indexed zone"));
            continue;
        };
        if source != here {
            lend_from(source, vec![name.clone()]);
        }
    }
    // Props from other maps: lent by the smallest map with each, unless the
    // map being loaded has its own.
    let here_props: Vec<&String> = here_zone.map_or_else(Vec::new, |zone| zone.props.iter().collect());
    // A name with its zone (`iw4:so_x/model`) needs no index.
    let (known, library): (Vec<String>, Vec<String>) =
        library.into_iter().partition(|name| name.contains('/'));
    for (zone, name) in known.iter().filter_map(|name| name.split_once('/')) {
        lend_from(zone, vec![name.to_owned()]);
    }
    if !library.is_empty() && index.is_none() {
        report.push(format!("prop library: no index yet for {library:?}"));
    }
    for name in library.iter().filter(|_| index.is_some()) {
        if here_props.contains(&name) {
            continue;
        }
        // An MW2 map's copy first, then MW3 and Black Ops (a string of
        // Christmas lights from Boardwalk).
        let other = other_index();
        let source = index
            .as_deref()
            .and_then(|index| index.source_of_prop(name))
            .or_else(|| other.as_deref().and_then(|other| other.source_of_prop(name)));
        match source {
            Some(source) if source.zone != here && source.zone != here_key => {
                lend_from(&source.zone.clone(), vec![name.clone()])
            }
            Some(_) => {}
            None => report.push(format!("prop library: `{name}` is in no indexed map")),
        }
    }
    if plan.is_empty() {
        return None;
    }
    let root = crate::games_root_from_env().ok()?;
    let mut walks = Vec::new();
    for (zone, names) in plan {
        let Ok(found) = crate::find_zone_file(&root, &zone) else {
            report.push(format!("skin donors: {zone} not found"));
            continue;
        };
        report.push(format!("skin donors: borrowing {names:?} from {zone}"));
        walks.push((zone, found.path, names));
    }
    if walks.is_empty() {
        return None;
    }
    let seed = seed.clone();
    let stem = zone_ff.file_stem()?.to_str()?.to_ascii_lowercase();
    let handle = std::thread::Builder::new()
        .name("skin donors".into())
        .spawn(move || {
            walks
                .into_iter()
                .map(|(zone, path, names)| {
                    let arms: Vec<String> = sleeves
                        .iter()
                        .filter(|(_, from)| *from == zone)
                        .map(|(name, _)| name.clone())
                        .collect();
                    let walked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if zone == CODOL_WARDROBE {
                            return crate::codol_looks::guests(&names, &stem);
                        }
                        crate::lane::iw4::walk_soldier_donor_with_arms(
                            &path,
                            seed.clone(),
                            &|name| names.iter().any(|n| n == name),
                            &arms,
                        )
                    }))
                    .unwrap_or_else(|_| Err("walk panicked".to_owned()));
                    (zone, walked)
                })
                .collect()
        });
    match handle {
        Ok(handle) => Some(DonorJobs { handle }),
        Err(error) => {
            report.push(format!("skin donors: no thread — {error}"));
            None
        }
    }
}

impl DonorJobs {
    /// Waits for the donors; their soldiers go into `bodies` as extras, and
    /// their materials are returned for the map's pool with the vehicles
    /// that use them (whose surfaces index that catalog).
    pub(crate) fn join(
        self,
        bodies: &mut crate::BodyMeshBuild,
        fpv: &mut asset_model::FpvMeshBuild,
        report: &mut Vec<String>,
    ) -> Vec<(crate::MaterialCatalog, Vec<(String, crate::MapXModelSceneAsset)>)> {
        let mut materials = Vec::new();
        let results = self.handle.join().unwrap_or_else(|_| {
            report.push("skin donors: walk thread panicked".to_owned());
            Vec::new()
        });
        for (zone, walked) in results {
            match walked {
                Ok(donor) => {
                    for line in &donor.report {
                        report.push(format!("skin donor {zone}: {line}"));
                    }
                    for (name, entry) in donor.bodies {
                        bodies.insert_extra(name, entry);
                    }
                    fpv.absorb_missing(donor.arms);
                    for (id, kit) in donor.outfit_kits {
                        bodies.set_outfit_kit(id, kit);
                    }
                    materials.push((donor.materials, donor.models));
                }
                Err(error) => report.push(format!("skin donor {zone}: {error}")),
            }
        }
        for line in report.iter().filter(|line| line.starts_with("skin donor")) {
            diag::info!(World, "{line}");
        }
        materials
    }
}

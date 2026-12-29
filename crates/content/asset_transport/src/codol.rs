//! CoD Online installs: where their zones and packs are, and the keys their
//! own client carries. The keys are read from the player's
//! `codoMP_client_shipRetail.exe` when first needed (about a second) and
//! kept for the process; nothing of them is stored.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::ZoneGame;
use crate::zone::{ZoneImage, ZoneOpenError};

/// The client whose keys open the install's zones and packs.
pub const CLIENT_EXE: &str = "codoMP_client_shipRetail.exe";
/// Zone folders under the install, searched in this order (patches first).
pub const ZONE_DIRS: [&str; 2] = ["client_shipRetail/patch", "client_shipRetail/chinese"];
/// The pack (`.iwd`) folder under the install.
pub const MAIN_DIR: &str = "main";

/// Multiplayer maps whose zone stops early in the MW2 loader, so they are
/// not listed. Empty since effects and vehicles read (all 61 map zones read
/// to the end); mac-launcher/launcher.m keeps the same list.
pub const UNREADABLE_MP_MAPS: &[&str] = &[];

/// Maps whose zone name isn't their title. The `_sh`, `_cls` endings mark
/// CoD Online's own versions and are dropped from the rest.
const MAP_TITLES: [(&str, &str); 22] = [
    ("mp_abandon_sh", "CARNIVAL"),
    ("mp_abandon_sh_mk", "CARNIVAL (MK)"),
    ("mp_cargoship_sh", "WET WORK"),
    ("mp_crash_tropical", "TROPICAL CRASH"),
    ("mp_cross_fire", "CROSSFIRE"),
    ("mp_estate_tropical", "TROPICAL ESTATE"),
    ("mp_fav_tropical", "TROPICAL FAVELA"),
    ("mp_firingrange", "FIRING RANGE"),
    ("mp_italy_sh", "PIAZZA"),
    ("mp_mogadishu_sh", "BAKAARA"),
    ("mp_nightshift_sh", "SKIDROW"),
    ("mp_nuked", "NUKETOWN"),
    ("mp_qadeem_sh", "OASIS"),
    ("mp_rust_long", "RUST (LONG)"),
    ("mp_sd_jardin", "JARDIN"),
    ("mp_shipment_long", "SHIPMENT (LONG)"),
    ("mp_subbase_sh", "SUB BASE"),
    ("zm_asylum_sh", "VERRUCKT"),
    ("zm_factory_sh", "DER RIESE"),
    ("zm_prototype_sh", "NACHT DER UNTOTEN"),
    ("zm_sumpf_sh", "SHI NO NUMA"),
    ("zm_theater_sh", "KINO DER TOTEN"),
];

/// Maps whose loading picture is named after another map, as their
/// `<map>_load` zones have it.
const MAP_PICTURES: [(&str, &str); 7] = [
    ("mp_cross_fire", "mp_crossfire"),
    ("mp_district", "mp_district_hh"),
    ("mp_killhouse_sh", "mp_killhouse"),
    ("mp_rust_long", "mp_rust"),
    ("mp_sd_jardin", "mp_jardin"),
    ("mp_shipment_long", "mp_shipment"),
    ("mp_showdown", "mp_showdown_hh"),
];

/// How a CoD Online map came to be, in the order the map list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MapOrigin {
    /// Made for CoD Online.
    Own,
    /// Another game's map rebuilt, enlarged or given a new setting.
    Remade,
    /// Another game's map with other light, weather, signs or a few textures.
    Modified,
    /// Another game's map as it was.
    Duplicate,
}

const OWN_MAPS: [&str; 7] = [
    "mp_boomtown",
    "mp_offshore",
    "mp_tunisia",
    "mp_sd_jardin",
    "mp_mideast",
    "mp_cha_quad",
    "mp_awp_arena",
];

/// The furthest from their first games first: another layout, or a whole new
/// setting.
const REMADE_MAPS: [&str; 16] = [
    "mp_killhouse_sh",
    "mp_crash_tropical",
    "mp_estate_tropical",
    "mp_fav_tropical",
    "mp_rust_long",
    "mp_shipment_long",
    "mp_abandon_sh",
    "mp_abandon_sh_mk",
    "mp_storm_spring",
    "mp_highrise",
    "mp_cargoship_sh",
    "mp_village",
    "mp_strike_sh",
    "mp_wasteland_sh",
    "mp_crash_intro",
    "mp_seatown",
];

/// Side by side these look the same as in their first games, but for a sign
/// or a flag.
const DUPLICATE_MAPS: [&str; 13] = [
    "mp_afghan",
    "mp_carbon_sh",
    "mp_derail_sh",
    "mp_dome",
    "mp_invasion_sh",
    "mp_nuked",
    "mp_overgrown",
    "mp_overwatch_sh",
    "mp_qadeem_sh",
    "mp_resistance_sh",
    "mp_rust",
    "mp_terminal_cls",
    "mp_underpass",
];

/// Where a CoD Online map stands in the map list: its kind, then its place
/// among them (the modified ones and the duplicates stay in the list's own
/// order).
pub fn map_rank(zone: &str) -> (MapOrigin, usize) {
    let zone = zone.trim_start_matches("codol:");
    let place = |list: &[&str]| list.iter().position(|map| *map == zone);
    place(&OWN_MAPS)
        .map(|at| (MapOrigin::Own, at))
        .or_else(|| place(&REMADE_MAPS).map(|at| (MapOrigin::Remade, at)))
        .unwrap_or_else(|| match DUPLICATE_MAPS.contains(&zone) {
            true => (MapOrigin::Duplicate, 0),
            false => (MapOrigin::Modified, 0),
        })
}

/// A map's title in capitals (`mp_backlot_sh`: BACKLOT).
pub fn map_title(zone: &str) -> String {
    if let Some((_, title)) = MAP_TITLES.iter().find(|(name, _)| *name == zone) {
        return (*title).to_owned();
    }
    zone.trim_start_matches("mp_")
        .trim_start_matches("zm_")
        .trim_end_matches("_sh")
        .trim_end_matches("_cls")
        .replace('_', " ")
        .to_ascii_uppercase()
}

/// The image a map's loading screen shows, in the install's packs.
pub fn map_picture(zone: &str) -> String {
    let name = MAP_PICTURES
        .iter()
        .find(|(name, _)| *name == zone)
        .map_or(zone, |(_, picture)| picture);
    format!("loadscreen_{name}")
}

/// The keys of one install's client.
pub struct CodolKeys {
    pub zone: fastfile_codol::ZoneKey,
    pub iwd: Option<fastfile_codol::IwdKey>,
}

/// Whether `bytes` is a CoD Online FastFile (its version, after MW2's magic).
pub fn is_codol_zone(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && (bytes.starts_with(fastfile_codol::MAGIC_UNSIGNED)
            || bytes.starts_with(fastfile_codol::MAGIC_SIGNED))
        && u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]])
            == fastfile_codol::ZONE_VERSION
}

/// The install a path inside it belongs to: the nearest folder above holding
/// the client.
pub fn install_root_for(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|dir| dir.join(CLIENT_EXE).is_file())
        .map(Path::to_path_buf)
}

/// Whether `path` is one of an install's Zombies maps.
pub fn is_zombies_map(path: &Path) -> bool {
    path.file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| stem.starts_with("zm_"))
        && install_root_for(path).is_some()
}

/// Whether `folder` is a CoD Online install.
pub fn is_install(folder: &Path) -> bool {
    folder.join(CLIENT_EXE).is_file() && folder.join(ZONE_DIRS[1]).is_dir()
}

/// The install's keys, read from its client once per process.
pub fn keys_for_install(root: &Path) -> Result<Arc<CodolKeys>, String> {
    static KEYS: OnceLock<Mutex<HashMap<PathBuf, Arc<CodolKeys>>>> = OnceLock::new();
    let keys = KEYS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut keys = keys
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = keys.get(root) {
        return Ok(Arc::clone(found));
    }
    let exe_path = root.join(CLIENT_EXE);
    let exe = std::fs::read(&exe_path)
        .map_err(|error| format!("reading {}: {error}", exe_path.display()))?;
    let zone = fastfile_codol::ZoneKey::find_in_exe(&exe)
        .ok_or_else(|| format!("{}: no zone key found", exe_path.display()))?;
    let iwd = fastfile_codol::IwdKey::find_in_exe(&exe, &zone);
    let found = Arc::new(CodolKeys { zone, iwd });
    keys.insert(root.to_path_buf(), Arc::clone(&found));
    Ok(found)
}

/// Decodes a CoD Online zone at `path` (its bytes already read).
pub fn open_codol_zone(path: &Path, bytes: &[u8]) -> Result<ZoneImage, ZoneOpenError> {
    let root = install_root_for(path).ok_or_else(|| {
        ZoneOpenError::Codol(format!("{CLIENT_EXE} not found above {}", path.display()))
    })?;
    let keys = keys_for_install(&root).map_err(ZoneOpenError::Codol)?;
    let image = fastfile_codol::decode_zone(bytes, &keys.zone, Default::default())
        .map_err(|error| ZoneOpenError::Codol(format!("{error:?}")))?;
    if image.len() < fastfile_iw4::XFILE_HEADER_LEN {
        return Err(ZoneOpenError::Truncated);
    }
    Ok(ZoneImage {
        game: ZoneGame::Codol,
        version: fastfile_codol::ZONE_VERSION,
        bytes: image,
        iw4_wire_format: Some(fastfile_iw4::Iw4WireFormat::X86),
    })
}

/// The install's zone named `stem` (`mp_rust`), patch folder first.
pub fn find_zone(root: &Path, stem: &str) -> Option<PathBuf> {
    ZONE_DIRS
        .iter()
        .map(|dir| root.join(dir).join(format!("{stem}.ff")))
        .find(|path| path.is_file())
}

/// The install's multiplayer maps (`mp_*` zones with a `_load` zone beside
/// them), sorted.
pub fn list_mp_maps(root: &Path) -> Vec<String> {
    let dir = root.join(ZONE_DIRS[1]);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut maps: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".ff")?;
            (stem.starts_with("mp_") && !stem.ends_with("_load")).then(|| stem.to_owned())
        })
        .filter(|stem| dir.join(format!("{stem}_load.ff")).is_file())
        .filter(|stem| !UNREADABLE_MP_MAPS.contains(&stem.as_str()))
        .collect();
    maps.sort();
    maps
}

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

/// Multiplayer maps whose zone stops early in the MW2 loader (an effect
/// laid out differently), so they are not listed. mac-launcher/launcher.m
/// keeps the same list.
pub const UNREADABLE_MP_MAPS: &[&str] = &[
    "mp_cargoship_sh",
    "mp_firingrange",
    "mp_killhouse_sh",
    "mp_nuked",
    "mp_radiation_sh",
    "mp_shipment_long",
    "mp_village",
];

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

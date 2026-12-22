use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

const IW4_ZONE_VERSION: u32 = 0x114;

const T5_ZONE_VERSION: u32 = 0x1D9;

const IW5_ZONE_VERSION: u32 = 1;
const IW3_ZONE_VERSION: u32 = 5;
const T4_ZONE_VERSION: u32 = 387;

const T6_ZONE_VERSION: u32 = fastfile_t6::ZONE_VERSION_PC;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamesRoot(pub PathBuf);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneFile {
    pub path: PathBuf,
    pub zone_name: String,

    pub alias_note: Option<String>,
}

pub fn load_dotenv() {
    load_dotenv_file();
    diag::adopt_legacy_env();
}

fn load_dotenv_file() {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join(".env");
        if candidate.is_file() {
            let _ = dotenvy::from_path(&candidate);
            return;
        }
    }
    let Ok(mut dir) = std::env::current_dir() else {
        return;
    };
    loop {
        let candidate = dir.join(".env");
        if candidate.is_file() {
            let _ = dotenvy::from_path(&candidate);
            return;
        }
        if !dir.pop() {
            return;
        }
    }
}

pub fn games_root_from_env() -> Result<GamesRoot, String> {
    load_dotenv();
    let path = match std::env::var_os("JMOD_GAMES") {
        Some(raw) => PathBuf::from(raw),
        None => default_games_root()?,
    };
    if !path.is_dir() {
        return Err(format!("JMOD_GAMES is not a directory: {}", path.display()));
    }
    Ok(GamesRoot(path))
}

#[cfg(windows)]
fn default_games_root() -> Result<PathBuf, String> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .ok_or_else(|| {
            "JMOD_GAMES is unset and the portable launcher directory is unavailable".to_owned()
        })
}

#[cfg(not(windows))]
fn default_games_root() -> Result<PathBuf, String> {
    Err("JMOD_GAMES is not set — copy .env.example to .env and set the games root".to_owned())
}

/// Install folders of the other titles as Steam names them. One of them next
/// to the games root is searched as if a shortcut pointed at it.
const SIBLING_TITLES: [&str; 3] = [
    "Call of Duty Black Ops",
    "Call of Duty Black Ops II",
    "Call of Duty Modern Warfare 3",
];

/// Install folders the player chose for the other titles, searched before
/// the ones found beside the games root.
static GAME_FOLDERS: std::sync::RwLock<Vec<PathBuf>> = std::sync::RwLock::new(Vec::new());

/// Sets the chosen install folders. Only folders with a `zone/` directory
/// are searched, as with the ones beside the games root: every search walks
/// a root whole. Content already loaded keeps the folders it was found in.
pub fn set_game_folders(folders: Vec<PathBuf>) {
    let folders = folders
        .into_iter()
        .filter(|folder| folder.join("zone").is_dir())
        .collect();
    *GAME_FOLDERS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = folders;
}

/// The install folder a picked folder belongs to: the folder itself, or the
/// nearest one above it holding `zone/` (a pick inside `zone/all`).
pub fn game_install_root(picked: &Path) -> PathBuf {
    picked
        .ancestors()
        .take(3)
        .find(|dir| dir.join("zone").is_dir())
        .unwrap_or(picked)
        .to_path_buf()
}

/// Whether `folder` holds `game`'s zones: a FastFile of its envelope version
/// within two levels under `zone/`.
pub fn folder_holds_game(folder: &Path, game: crate::ZoneGame) -> bool {
    let version = zone_version(game);
    let mut pending = vec![(folder.join("zone"), 0)];
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                if depth < 2 {
                    pending.push((path, depth + 1));
                }
            } else if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ff"))
                && peek_zone_version(&path) == Some(version)
            {
                return true;
            }
        }
    }
    false
}

/// The folder `game` is found in when searching from `root`: a chosen one or
/// one beside it.
pub fn find_game_install(root: &Path, game: crate::ZoneGame) -> Option<PathBuf> {
    search_roots(root)
        .into_iter()
        .find(|folder| folder_holds_game(folder, game))
}

pub(crate) fn search_roots(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    for folder in GAME_FOLDERS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        if !roots.contains(folder) {
            roots.push(folder.clone());
        }
    }
    if let Some(library) = root.parent() {
        for title in SIBLING_TITLES {
            let sibling = library.join(title);
            if sibling != root && sibling.join("zone").is_dir() && !roots.contains(&sibling) {
                roots.push(sibling);
            }
        }
    }
    #[cfg(windows)]
    {
        let Ok(entries) = std::fs::read_dir(root) else {
            return roots;
        };
        let mut links = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"))
            })
            .collect::<Vec<_>>();
        links.sort();
        for link_path in links {
            match shortcut_target_root(&link_path) {
                Ok(target) if !roots.contains(&target) => roots.push(target),
                Ok(_) => {}
                Err(error) => diag::warn!(
                    Zone,
                    "game shortcut {} ignored: {error}",
                    link_path.display()
                ),
            }
        }
    }
    roots
}

#[cfg(windows)]
fn shortcut_target_root(link_path: &Path) -> Result<PathBuf, String> {
    let link = lnk::ShellLink::open(link_path, lnk::encoding::WINDOWS_1252)
        .map_err(|error| format!("cannot parse .lnk: {error}"))?;
    let info = link
        .link_info()
        .as_ref()
        .ok_or_else(|| ".lnk has no LinkInfo filesystem target".to_owned())?;
    if !info.link_info_flags().has_volume_id_and_local_base_path() {
        return Err(".lnk target is not on a local filesystem".to_owned());
    }
    let mut target = info
        .local_base_path_unicode()
        .as_deref()
        .or_else(|| info.local_base_path())
        .map(PathBuf::from)
        .ok_or_else(|| ".lnk has no local base path".to_owned())?;
    let suffix = info
        .common_path_suffix_unicode()
        .as_deref()
        .unwrap_or_else(|| info.common_path_suffix());
    if !suffix.is_empty() {
        target.push(suffix);
    }
    game_root_for_shortcut_target(&target)
}

#[cfg(windows)]
fn game_root_for_shortcut_target(target: &Path) -> Result<PathBuf, String> {
    if target.is_dir() {
        return Ok(target.to_path_buf());
    }
    if target.is_file()
        && let Some(parent) = target.parent()
    {
        return Ok(parent.to_path_buf());
    }
    Err(format!("target does not exist: {}", target.display()))
}

pub fn peek_zone_version(path: &Path) -> Option<u32> {
    read_zone_version(path).ok()
}

fn read_zone_version(path: &Path) -> Result<u32, String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut header = [0u8; 12];
    use std::io::Read;
    file.read_exact(&mut header)
        .map_err(|error| error.to_string())?;
    if &header[0..4] != b"IWff"
        && &header[0..8] != fastfile_t6::MAGIC_SIGNED
        && &header[0..4] != fastfile_iw4::MAGIC_IW4X
    {
        return Err(format!("not an IWff envelope: {:02x?}", &header[..8]));
    }
    Ok(u32::from_le_bytes(header[8..12].try_into().unwrap()))
}

pub(crate) fn game_files(root: &Path) -> impl Iterator<Item = Result<PathBuf, String>> {
    files_under(search_roots(root), skipped_game_dirs())
}

/// Folders the game never keeps zones in: cargo's output when the games root is the build's own
/// `target/play` (tens of thousands of files, walked on every discovery), and our own
/// artifacts.
const NOT_GAME_DIRS: [&str; 6] = [
    "incremental",
    "deps",
    "build",
    ".fingerprint",
    "examples",
    "iw4l-artifacts",
];

/// jmod's own folders, matched exactly: a game may have a `data` folder of its own.
const JMOD_DIRS: [&str; 5] = ["Data", "Logs", "Screenshots", "Settings", "Maps"];

/// Game folders the player switched off: `JMOD_SKIP_GAMES`, folder names
/// separated by commas (`mw3_game_files,bo2_game_files`). No search enters
/// them, so that game's maps and weapons are absent exactly as if its files
/// were not installed.
fn skipped_game_dirs() -> &'static [String] {
    static SKIPPED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    SKIPPED.get_or_init(|| {
        std::env::var("JMOD_SKIP_GAMES")
            .map(|names| {
                names
                    .split(',')
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn is_not_game_dir(path: &Path, skipped: &[String]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            JMOD_DIRS.contains(&name)
                || NOT_GAME_DIRS
                    .iter()
                    .any(|skip| name.eq_ignore_ascii_case(skip))
                || skipped.iter().any(|skip| name.eq_ignore_ascii_case(skip))
        })
}

fn files_under(
    roots: Vec<PathBuf>,
    skipped: &[String],
) -> impl Iterator<Item = Result<PathBuf, String>> {
    let mut pending: VecDeque<_> = roots.into_iter().map(Ok).collect();
    let mut visited = HashSet::new();
    std::iter::from_fn(move || {
        loop {
            let path = match pending.pop_front()? {
                Ok(path) => path,
                Err(error) => return Some(Err(error)),
            };
            if is_not_game_dir(&path, skipped) {
                continue;
            }
            let canonical = match std::fs::canonicalize(&path) {
                Ok(path) => path,
                Err(error) => {
                    return Some(Err(format!("cannot access {}: {error}", path.display())));
                }
            };
            if !visited.insert(canonical) {
                continue;
            }
            let metadata = match std::fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => return Some(Err(format!("cannot stat {}: {error}", path.display()))),
            };
            if metadata.is_file() {
                return Some(Ok(path));
            }
            if !metadata.is_dir() {
                continue;
            }
            let entries = match std::fs::read_dir(&path) {
                Ok(entries) => entries,
                Err(error) => return Some(Err(format!("cannot read {}: {error}", path.display()))),
            };
            let mut children = entries
                .map(|entry| {
                    entry.map(|entry| entry.path()).map_err(|error| {
                        format!("cannot read entry in {}: {error}", path.display())
                    })
                })
                .collect::<Vec<_>>();
            children.sort();
            pending.extend(children);
        }
    })
}

pub fn zone_game_for_path(path: &Path) -> Option<crate::ZoneGame> {
    match peek_zone_version(path)? {
        IW4_ZONE_VERSION => Some(crate::ZoneGame::Iw4),
        T5_ZONE_VERSION => Some(crate::ZoneGame::T5),
        IW5_ZONE_VERSION => Some(crate::ZoneGame::Iw5),
        T6_ZONE_VERSION => Some(crate::ZoneGame::T6),
        IW3_ZONE_VERSION => Some(crate::ZoneGame::Iw3),
        T4_ZONE_VERSION => Some(crate::ZoneGame::T4),
        fastfile_codol::ZONE_VERSION => Some(crate::ZoneGame::Codol),
        _ => None,
    }
}

pub fn find_zone_file_under(search_root: &Path, zone: &str) -> Result<ZoneFile, String> {
    let file_name = format!("{zone}.ff");
    let mut iw4: Option<PathBuf> = None;
    let mut t5: Option<PathBuf> = None;
    let mut iw5: Option<PathBuf> = None;
    let mut t6: Option<PathBuf> = None;
    let mut iw3: Option<PathBuf> = None;
    let mut t4: Option<PathBuf> = None;
    let mut other: Option<(PathBuf, u32)> = None;
    let mut errors = Vec::new();
    for entry in game_files(search_root) {
        let path = match entry {
            Ok(path) => path,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        if !path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(&file_name))
        {
            continue;
        }
        match peek_zone_version(&path) {
            Some(IW4_ZONE_VERSION) if iw4.is_none() => iw4 = Some(path),
            Some(T5_ZONE_VERSION) if t5.is_none() => t5 = Some(path),
            Some(IW5_ZONE_VERSION) if iw5.is_none() => iw5 = Some(path),
            Some(T6_ZONE_VERSION) if t6.is_none() => t6 = Some(path),
            Some(IW3_ZONE_VERSION) if iw3.is_none() => iw3 = Some(path),
            Some(T4_ZONE_VERSION) if t4.is_none() => t4 = Some(path),
            Some(v) if other.is_none() => other = Some((path, v)),
            None if other.is_none() => other = Some((path, 0)),
            _ => {}
        }
    }
    if iw3.is_some()
        && HIDDEN_IW4_MP_MAPS
            .iter()
            .any(|m| zone.eq_ignore_ascii_case(m))
    {
        iw4 = None;
    }
    if let Some(path) = iw4 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some(path) = t5 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some(path) = iw5 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some(path) = t6 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some(path) = iw3 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some(path) = t4 {
        return Ok(ZoneFile {
            path,
            zone_name: zone.to_owned(),
            alias_note: None,
        });
    }
    if let Some((path, version)) = other {
        if version == 0 {
            return Err(format!(
                "zone `{file_name}` at {} is not a readable IWff envelope \
                 (need IW4 0x114, T5 0x1d9, IW5 0x1, or T6 0x93)",
                path.display()
            ));
        }
        return Err(format!(
            "zone `{file_name}` found at {} but version is {version:#x} \
             (want IW4 0x114, T5 0x1d9, IW5 0x1, or T6 0x93)",
            path.display()
        ));
    }
    Err(format!(
        "zone `{file_name}` not found under {}; scan errors: {}",
        search_root.display(),
        if errors.is_empty() {
            "none".to_owned()
        } else {
            errors.join("; ")
        }
    ))
}

pub fn find_zone_file_version(
    root: &GamesRoot,
    zone: &str,
    version: u32,
) -> Result<ZoneFile, String> {
    find_zone_file_in(root, zone, version, game_files(&root.0))
}

/// Find installed UI assets even when the game's maps and weapons are disabled.
pub fn find_installed_zone_file_version(
    root: &GamesRoot,
    zone: &str,
    version: u32,
) -> Result<ZoneFile, String> {
    find_zone_file_in(root, zone, version, files_under(search_roots(&root.0), &[]))
}

fn find_zone_file_in(
    root: &GamesRoot,
    zone: &str,
    version: u32,
    files: impl Iterator<Item = Result<PathBuf, String>>,
) -> Result<ZoneFile, String> {
    let file_name = format!("{zone}.ff");
    let mut found: Option<PathBuf> = None;
    let mut rejected = Vec::new();
    for entry in files {
        let path = match entry {
            Ok(path) => path,
            Err(error) => {
                rejected.push(error);
                continue;
            }
        };
        if !path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(&file_name))
        {
            continue;
        }
        let actual = read_zone_version(&path);
        if actual == Ok(version) {
            found = Some(path);
            break;
        }
        rejected.push(format!(
            "{} ({})",
            path.display(),
            actual.map_or_else(|error| error, |v| format!("version {v:#x}"))
        ));
    }
    let path = found.ok_or_else(|| {
        format!(
            "zone `{file_name}` version {version:#x} not found; {}; other candidates: {}",
            games_root_report(root),
            if rejected.is_empty() {
                "none".to_owned()
            } else {
                rejected.join("; ")
            }
        )
    })?;
    Ok(ZoneFile {
        path,
        zone_name: zone.to_owned(),
        alias_note: None,
    })
}

pub fn split_zone_key(zone: &str) -> (Option<crate::ZoneGame>, &str) {
    let Some((prefix, rest)) = zone.split_once(':') else {
        return (None, zone);
    };
    match crate::ZoneGame::from_prefix(prefix) {
        Some(game) if !rest.is_empty() => (Some(game), rest),
        _ => (None, zone),
    }
}

pub fn map_load_title(key: &str, game: Option<crate::ZoneGame>) -> String {
    if let Some(stem) = crate::nx1_maps::map_stem(key) {
        return stem.trim_start_matches("mp_").to_owned();
    }
    let (parsed, stem) = split_zone_key(key);
    // A map with a namespace of its own (`minecraft:overworld`) keeps it.
    if stem.contains(':') {
        return stem.to_owned();
    }
    match parsed.or(game) {
        Some(game) => format!("{}:{stem}", game.prefix()),
        None => stem.to_owned(),
    }
}

pub fn group_mp_maps(maps: &[String]) -> [Vec<&str>; 3] {
    let mut cols = [Vec::new(), Vec::new(), Vec::new()];
    for map in maps {
        let col = match split_zone_key(map).0 {
            Some(
                crate::ZoneGame::Iw4
                | crate::ZoneGame::Iw3
                | crate::ZoneGame::T4
                | crate::ZoneGame::Nx1
                | crate::ZoneGame::Codol,
            )
            | None => 0,
            Some(crate::ZoneGame::Iw5) => 1,
            // Treyarch's maps share a column.
            Some(crate::ZoneGame::T5 | crate::ZoneGame::T6) => 2,
        };
        cols[col].push(map.as_str());
    }
    cols
}

pub const SANDBOX_ZONE: &str = "sandbox";

/// The map `sandbox` alone loads.
pub const SANDBOX_DEFAULT_MAP: &str = "flatgrass";

pub const SANDBOX_DEFAULT_HOST: &str = "mp_brecourt";

/// `sandbox` or `sandbox_<map>`: a sandbox map built from a map file.
pub fn is_sandbox_zone(zone: &str) -> bool {
    sandbox_map_name(zone).is_some()
}

/// The map file a sandbox zone names: `sandbox` → the default map,
/// `sandbox_<map>` → `<map>`.
pub fn sandbox_map_name(zone: &str) -> Option<String> {
    let zone = zone.trim().to_ascii_lowercase();
    if zone == SANDBOX_ZONE {
        return Some(SANDBOX_DEFAULT_MAP.to_owned());
    }
    zone.strip_prefix("sandbox_")
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

pub fn sandbox_zone_for_map(name: &str) -> String {
    if name == SANDBOX_DEFAULT_MAP {
        SANDBOX_ZONE.to_owned()
    } else {
        format!("sandbox_{name}")
    }
}

/// Players' maps: `JMOD_MAPS_DIR` (the launcher's `Maps` folder, beside the
/// apps), else `Maps` in the working folder. Layout:
///
/// ```text
/// Maps/<name>.json              a Sandbox map
/// Maps/Thumbnails/<name>.png    its picture (optional)
/// Maps/Edits/<zone>.json        changes made to a game's own map
/// Maps/Edits/Thumbnails/<zone>.png
/// ```
pub fn sandbox_maps_dir() -> PathBuf {
    std::env::var_os("JMOD_MAPS_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| PathBuf::from("Maps"), PathBuf::from)
}

/// The game's own Sandbox files (prefabs, autosaves, skins, editor settings).
pub fn sandbox_data_dir() -> PathBuf {
    Path::new("Data").join("sandbox")
}

/// Where maps were kept before they moved to `Maps` (Public Alpha 1).
pub fn legacy_sandbox_maps_dir() -> PathBuf {
    Path::new(diag::home::LEGACY_DATA)
        .join("sandbox")
        .join("maps")
}

/// A map file. `edits_<zone>` names a game map's changes, in `Edits/<zone>`.
pub fn sandbox_map_path(name: &str) -> PathBuf {
    match name.strip_prefix("edits_").filter(|zone| !zone.is_empty()) {
        Some(zone) => sandbox_maps_dir()
            .join("Edits")
            .join(format!("{zone}.json")),
        None => sandbox_maps_dir().join(format!("{name}.json")),
    }
}

/// A map's picture, in the `Thumbnails` folder beside its file.
pub fn sandbox_map_picture_path(name: &str) -> PathBuf {
    let file = sandbox_map_path(name);
    let stem = file.file_stem().map(ToOwned::to_owned).unwrap_or_default();
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    dir.join("Thumbnails").join(stem).with_extension("png")
}

/// Moves maps from the old folder into `Maps` (pictures into `Thumbnails`,
/// `edits_<zone>` into `Edits`). A file already in `Maps` is never replaced;
/// its old copy stays where it was. Returns how many files moved.
pub fn migrate_legacy_sandbox_maps() -> usize {
    migrate_sandbox_maps_from(&legacy_sandbox_maps_dir())
}

/// [`migrate_legacy_sandbox_maps`] from a given old maps folder.
pub fn migrate_sandbox_maps_from(old: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(old) else {
        return 0;
    };
    let mut moved = 0;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        let target = match ext {
            "json" => sandbox_map_path(stem),
            "png" => sandbox_map_picture_path(stem),
            _ => continue,
        };
        if target.exists() {
            continue;
        }
        if let Some(dir) = target.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let done = std::fs::rename(&path, &target).is_ok()
            || (std::fs::copy(&path, &target).is_ok() && std::fs::remove_file(&path).is_ok());
        moved += usize::from(done);
    }
    moved
}

/// Saved sandbox maps, by file stem.
pub fn list_sandbox_maps() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(sandbox_maps_dir())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()? == "json")
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        // A retail map's edits are no sandbox map.
        .filter(|name| !name.starts_with("edits_"))
        .collect();
    names.sort();
    names
}

/// The editor's private playtest file, scoped to its selected map.
pub fn sandbox_draft_path(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("JMOD_LOCAL_DRAFT")?);
    (path.file_stem()?.to_str()? == name && path.extension()? == "json").then_some(path)
}

/// The MW2 map whose zone lends a sandbox map its sky, sun, materials and
/// characters; its world geometry is replaced after the walk. The map file's
/// `host` names it (Rooftops: Highrise), `JMOD_SANDBOX_HOST` overrides it.
pub fn sandbox_host_zone(zone: &str) -> String {
    let from_env = std::env::var("JMOD_SANDBOX_HOST")
        .ok()
        .map(|host| host.trim().to_ascii_lowercase())
        .filter(|host| !host.is_empty() && !is_sandbox_zone(host));
    let from_file = || {
        let name = sandbox_map_name(zone)?;
        let path = sandbox_draft_path(&name).unwrap_or_else(|| sandbox_map_path(&name));
        let text = std::fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        value
            .get("host")?
            .as_str()
            .map(|host| host.trim().to_ascii_lowercase())
            .filter(|host| !host.is_empty() && !is_sandbox_zone(host))
    };
    // Faith Runner's Rooftops, Skate's Industrial district and the SSX course are always
    // built from code (assets' `sandbox::layout`); their files can be stale.
    let built_in = || match sandbox_map_name(zone)?.as_str() {
        "rooftops" => Some("mp_highrise".to_owned()),
        "industrial" => Some("mp_quarry".to_owned()),
        "ssx" => Some("cliffhanger".to_owned()),
        _ => None,
    };
    from_env
        .or_else(|| {
            sandbox_map_name(zone)
                .and_then(|name| sandbox_draft_path(&name))
                .and_then(|_| from_file())
        })
        .or_else(built_in)
        .or_else(from_file)
        .or_else(|| {
            (sandbox_map_name(zone)?.as_str() == "vacant_after_hours")
                .then(|| "mp_vacant".to_owned())
        })
        .unwrap_or_else(|| SANDBOX_DEFAULT_HOST.to_owned())
}

pub fn find_zone_file(root: &GamesRoot, zone: &str) -> Result<ZoneFile, String> {
    let zone = zone.trim().to_ascii_lowercase();
    if zone.is_empty() {
        return Err("zone name is empty".into());
    }
    if let Some(stem) = crate::nx1_maps::map_stem(&zone) {
        crate::nx1_maps::map_path(&zone)?;
        let host = crate::nx1_maps::host_zone();
        let (game, host_stem) = split_zone_key(&host);
        let mut found = find_zone_stem(root, game, host_stem)?;
        found.alias_note = Some(format!(
            "NX1 map conversion with gameplay assets from `{host}`"
        ));
        found.zone_name = format!("nx1:{stem}");
        return Ok(found);
    }
    if is_sandbox_zone(&zone) {
        let host = sandbox_host_zone(&zone);
        let (game, stem) = split_zone_key(&host);
        let mut found = find_zone_stem(root, game, stem)?;
        found.alias_note = Some(format!("sandbox: world built over `{host}`"));
        found.zone_name = zone;
        return Ok(found);
    }
    let (game, stem) = split_zone_key(&zone);
    find_zone_stem(root, game, stem)
}

pub fn zone_version(game: crate::ZoneGame) -> u32 {
    match game {
        crate::ZoneGame::Iw4 => IW4_ZONE_VERSION,
        crate::ZoneGame::T5 => T5_ZONE_VERSION,
        crate::ZoneGame::Iw5 => IW5_ZONE_VERSION,
        crate::ZoneGame::T6 => T6_ZONE_VERSION,
        crate::ZoneGame::Iw3 => IW3_ZONE_VERSION,
        crate::ZoneGame::T4 => T4_ZONE_VERSION,
        crate::ZoneGame::Nx1 => fastfile_nx1::ZONE_VERSION_XBOX,
        crate::ZoneGame::Codol => fastfile_codol::ZONE_VERSION,
    }
}

fn find_stem_file(
    root: &GamesRoot,
    game: Option<crate::ZoneGame>,
    stem: &str,
) -> Result<ZoneFile, String> {
    match game {
        Some(game) => find_zone_file_version(root, stem, zone_version(game)),
        None => find_zone_file_under(&root.0, stem),
    }
}

fn find_zone_stem(
    root: &GamesRoot,
    game: Option<crate::ZoneGame>,
    stem: &str,
) -> Result<ZoneFile, String> {
    if stem.starts_with("mp_") {
        return find_stem_file(root, game, stem);
    }
    // A namespaced name (`iw4:favela`) means that exact zone: the campaign's
    // `favela` (Takedown), `invasion`, `estate` and `boneyard` share their
    // stem with an MP map, and the alias below would load the MP one. Bare
    // `favela` (typed `map favela`) still prefers the MP map.
    if game.is_some()
        && let Ok(found) = find_stem_file(root, game, stem)
    {
        // Later lookups of the same map ask by its bare name (audio, the
        // ambient set, localize): they must get this zone too, not the MP
        // one the alias would pick.
        if let Ok(mut exact) = EXACT_STEMS.lock() {
            exact.insert(stem.to_owned());
        }
        return Ok(found);
    }
    if game.is_none()
        && EXACT_STEMS.lock().is_ok_and(|exact| exact.contains(stem))
        && let Ok(found) = find_stem_file(root, Some(crate::ZoneGame::Iw4), stem)
    {
        return Ok(found);
    }
    let Some(prefixed) = resolve_mp_zone_alias(stem) else {
        return find_stem_file(root, game, stem);
    };
    match find_stem_file(root, game, &prefixed) {
        Ok(mut found) => {
            let note = format!(
                "zone alias: `{stem}` → `{prefixed}` (MP stem preferred over bare `{stem}.ff`)"
            );
            found.alias_note = Some(note.clone());
            match std::fs::metadata(&found.path) {
                Ok(meta) => diag::info!(Zone, "{note} ({} bytes)", meta.len()),
                Err(_) => diag::info!(Zone, "{note}"),
            }
            Ok(found)
        }
        Err(mp_err) => match find_stem_file(root, game, stem) {
            Ok(found) => Ok(found),
            Err(bare_err) => Err(format!("{mp_err}; {bare_err}")),
        },
    }
}

/// Bare stems a namespaced load resolved to that exact zone (`iw4:favela` is
/// Takedown, not `mp_favela`), so bare lookups of the same map agree.
static EXACT_STEMS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

pub fn resolve_mp_zone_alias(zone: &str) -> Option<String> {
    if zone.is_empty() || zone.starts_with("mp_") || zone.ends_with("_mp") {
        return None;
    }
    Some(format!("mp_{zone}"))
}

pub fn find_common_mp_for_zone(zone_ff: &Path) -> Result<ZoneFile, String> {
    find_named_zone_for_tree(zone_ff, "common_mp")
}

pub fn find_runtime_zone(root: &GamesRoot, zone_ff: &Path, zone: &str) -> Result<ZoneFile, String> {
    match zone_game_for_path(zone_ff) {
        Some(crate::ZoneGame::Iw4) | None => find_zone_for_tree(zone_ff, zone),
        Some(_) => {
            let found = find_zone_file_under(&root.0, zone)?;
            match peek_zone_version(&found.path) {
                Some(IW4_ZONE_VERSION) => Ok(found),
                Some(version) => Err(format!(
                    "runtime profile is IW4 FFA; {zone} at {} is version {version:#x} \
                     (want IW4 {IW4_ZONE_VERSION:#x})",
                    found.path.display()
                )),
                None => Err(format!(
                    "runtime profile is IW4 FFA; {zone} at {} is not a readable IWff envelope",
                    found.path.display()
                )),
            }
        }
    }
}

pub fn find_runtime_common_mp(root: &GamesRoot, zone_ff: &Path) -> Result<ZoneFile, String> {
    find_runtime_zone(root, zone_ff, "common_mp")
}

pub fn find_common_mp_for_envelope(root: &GamesRoot, version: u32) -> Result<ZoneFile, String> {
    find_zone_file_version(root, "common_mp", version)
}

pub fn find_localized_common_mp_for_zone(zone_ff: &Path) -> Result<ZoneFile, String> {
    find_named_zone_for_tree(zone_ff, "localized_common_mp")
}

pub fn find_zone_for_tree(zone_ff: &Path, zone: &str) -> Result<ZoneFile, String> {
    find_named_zone_for_tree(zone_ff, zone)
}

/// The `zone` of the same title as `zone_ff`: titles share zone names
/// (`code_post_gfx_mp`, `common_mp`), and the search from one title's tree
/// reaches the others' install folders too.
fn find_named_zone_for_tree(zone_ff: &Path, zone: &str) -> Result<ZoneFile, String> {
    let tree = game_root_for_zone(zone_ff)?;
    if let Some(version) = peek_zone_version(zone_ff)
        && let Ok(found) = find_zone_file_version(&GamesRoot(tree.clone()), zone, version)
    {
        return Ok(found);
    }
    find_zone_file_under(&tree, zone)
}

pub fn game_root_for_zone(zone_ff: &Path) -> Result<PathBuf, String> {
    let mut cursor = zone_ff.parent();
    while let Some(dir) = cursor {
        if dir.join("zone").is_dir() {
            return Ok(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    Err(format!(
        "no game tree with a `zone/` directory above {}",
        zone_ff.display()
    ))
}

pub fn games_root_report(root: &GamesRoot) -> String {
    let roots = search_roots(&root.0);
    let mut line = format!("games root: {}", root.0.display());
    for extra in roots.iter().skip(1) {
        line.push_str(&format!("; shortcut root: {}", extra.display()));
    }
    line
}

pub fn games_content_report(root: &GamesRoot) -> Vec<String> {
    #[derive(Default)]
    struct Content {
        versions: BTreeMap<u32, usize>,
        files: usize,
        dlc: usize,
        iw4_common: bool,
    }
    let mut trees: BTreeMap<PathBuf, Content> = BTreeMap::new();
    let mut report = Vec::new();
    for entry in game_files(&root.0) {
        let path = match entry {
            Ok(path) => path,
            Err(error) => {
                report.push(format!("asset scan: {error}"));
                continue;
            }
        };
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ff"))
        {
            continue;
        }
        let tree = game_root_for_zone(&path).unwrap_or_else(|_| root.0.clone());
        let is_dlc = path.strip_prefix(&tree).ok().is_some_and(|relative| {
            relative.parent().is_some_and(|parent| {
                parent
                    .components()
                    .any(|part| part.as_os_str().eq_ignore_ascii_case("dlc"))
            })
        });
        let content = trees.entry(tree).or_default();
        content.files += 1;
        if is_dlc {
            content.dlc += 1;
        }
        match read_zone_version(&path) {
            Ok(version) => {
                *content.versions.entry(version).or_default() += 1;
                if version == IW4_ZONE_VERSION
                    && path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("common_mp.ff"))
                {
                    content.iw4_common = true;
                }
            }
            Err(error) => report.push(format!("asset header {}: {error}", path.display())),
        }
    }
    if trees.is_empty() {
        report.push(
            "No .ff files found in the configured game folders and shortcut targets.".to_owned(),
        );
    }
    for (tree, content) in trees {
        let versions = content
            .versions
            .iter()
            .map(|(version, count)| format!("{version:#x}: {count}"))
            .collect::<Vec<_>>()
            .join(", ");
        report.push(format!(
            "assets {}: {} FastFiles, {} in DLC folders; envelope versions {{{versions}}}",
            tree.display(),
            content.files,
            content.dlc
        ));
        if content.files == content.dlc && !content.iw4_common {
            report.push("Only DLC FastFiles were found in this tree; DLC maps do not supply the base multiplayer menu assets.".to_owned());
        }
        if content.versions.contains_key(&IW4_ZONE_VERSION) {
            report.push(format!(
                "IW4 common_mp.ff: {}",
                if content.iw4_common {
                    "found"
                } else {
                    "missing from this tree"
                }
            ));
        }
    }
    report
}

/// MW2 `zone/dlc` maps (CoD Online variants and the like) that load with no
/// drawable world here; left out of map lists until they are supported
/// (probed 2026-11-24).
pub const UNLOADABLE_MP_MAPS: &[&str] = &[
    "mp_bloc_sh",
    "mp_bog_sh",
    "mp_cargoship_sh",
    "mp_crash_tropical",
    "mp_cross_fire",
    "mp_estate_tropical",
    "mp_fav_tropical",
    "mp_rust_long",
    "mp_shipment_long",
    "mp_storm_spring",
    // A deathrun usermap: no spawns, flags or sites, and the game quits
    // while loading it in every mode.
    "mp_dr_heaven",
];

/// MW2 DLC copies of maps another installed game ships itself: left out of
/// map lists, and a bare name loads the original instead (the owner's call,
/// 2026-12-04). `iw4:<map>` still loads the copy.
pub const HIDDEN_IW4_MP_MAPS: &[&str] = &["mp_shipment"];

pub fn list_mp_maps(root: &GamesRoot) -> Vec<String> {
    let mut maps = Vec::new();
    for entry in game_files(&root.0) {
        let path = match entry {
            Ok(path) => path,
            Err(error) => {
                diag::warn!(Zone, "map discovery: {error}");
                continue;
            }
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem = stem.to_ascii_lowercase();
        let is_ff = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ff"));
        // CoD Online's Zombies maps (`zm_`) are maps of their own; its Spec
        // Ops zones (`coop_`) only add to an `mp_` map's.
        let zombies = stem.starts_with("zm_");
        if !(is_ff && (stem.starts_with("mp_") || zombies) && !stem.ends_with("_load")) {
            continue;
        }
        if let Some(game) = zone_game_for_path(&path) {
            if zombies && game != crate::ZoneGame::Codol {
                continue;
            }
            // The CoD Online names in this list date from before its own
            // loader: they load there.
            if game != crate::ZoneGame::Codol && UNLOADABLE_MP_MAPS.contains(&stem.as_str()) {
                continue;
            }
            if game.prefix() == "iw4" && HIDDEN_IW4_MP_MAPS.contains(&stem.as_str()) {
                continue;
            }
            // CoD Online's maps are its own edition's: jmod cannot read
            // their textures and models yet.
            if game == crate::ZoneGame::Codol
                && (!diag::edition::is_cod_online() || !is_codol_mp_map(&path, &stem))
            {
                continue;
            }
            maps.push(format!("{}:{stem}", game.prefix()));
        }
    }
    let nx1_maps = crate::nx1_maps::installed_maps();
    if !nx1_maps.is_empty() && find_zone_file(root, &crate::nx1_maps::host_zone()).is_ok() {
        maps.extend(nx1_maps);
    }
    maps.sort();
    maps.dedup();
    maps
}

/// A CoD Online `mp_` zone that is a map: it has a `_load` zone beside it
/// (the install also keeps `mp_` patch and asset zones).
fn is_codol_mp_map(path: &Path, stem: &str) -> bool {
    path.with_file_name(format!("{stem}_load.ff")).is_file()
        && !crate::codol::UNREADABLE_MP_MAPS.contains(&stem)
}

/// MW2 campaign and Spec Ops maps: the IW4 zones that are neither MP maps
/// nor shared content. A Spec Ops add-on layered on another map's zone
/// (`so_forest_contingency` on `contingency`) is left out.
pub fn list_sp_maps(root: &GamesRoot) -> Vec<String> {
    const NOT_MAPS: &[&str] = &[
        "localized_",
        "code_",
        "common",
        "patch",
        "ui",
        "dlc",
        "iw4_credits",
        "mp_",
    ];
    let mut stems = Vec::new();
    for path in game_files(&root.0).flatten() {
        let is_ff = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ff"));
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem = stem.to_ascii_lowercase();
        // Campaign zones sit in a language folder under `zone/`; patch,
        // zonebuilder and mod folders hold other things.
        let folder = |p: Option<&std::path::Path>| {
            p.and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(str::to_ascii_lowercase)
        };
        let language = folder(path.parent());
        let in_language_folder = folder(path.parent().and_then(|p| p.parent())).as_deref()
            == Some("zone")
            && !matches!(
                language.as_deref(),
                Some("patch" | "dlc" | "zonebuilder" | "mods")
            );
        if !is_ff
            || !in_language_folder
            || stem.ends_with("_load")
            || NOT_MAPS.iter().any(|prefix| stem.starts_with(prefix))
            || zone_game_for_path(&path) != Some(crate::ZoneGame::Iw4)
        {
            continue;
        }
        stems.push(stem);
    }
    stems.sort();
    stems.dedup();
    let addon = |stem: &str| {
        stems
            .iter()
            .any(|base| base != stem && stem.ends_with(&format!("_{base}")))
    };
    stems
        .iter()
        .filter(|stem| !addon(stem))
        .map(|stem| format!("iw4:{stem}"))
        .collect()
}

/// Campaign and Spec Ops maps by the names players know them by.
pub fn sp_map_title(zone: &str) -> Option<&'static str> {
    Some(match zone {
        "so_ghillies" => "CHERNOBYL (HIDDEN)",
        "airport" => "NO RUSSIAN",
        "trainer" => "S.S.D.D.",
        "roadkill" => "TEAM PLAYER",
        "cliffhanger" => "CLIFFHANGER",
        "af_caves" => "JUST LIKE OLD TIMES",
        "af_chase" => "ENDGAME",
        "arcadia" => "EXODUS",
        "boneyard" => "ENEMY OF MY ENEMY",
        "contingency" => "CONTINGENCY",
        "dc_whitehouse" => "WHISKEY HOTEL",
        "dcburning" => "OF THEIR OWN ACCORD",
        "dcemp" => "SECOND SUN",
        "ending" => "MUSEUM",
        "estate" => "LOOSE ENDS",
        "favela" => "TAKEDOWN",
        "favela_escape" => "HORNET'S NEST",
        "gulag" => "THE GULAG",
        "invasion" => "WOLVERINES!",
        "oilrig" => "OIL RIG",
        "so_bridge" => "SPEC OPS: BRIDGE",
        "co_hunted" => "SPEC OPS: HUNTED",
        _ => return None,
    })
}

pub fn ensure_artifacts_dir() -> Result<PathBuf, String> {
    let dir = Path::new("Data");
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir.to_path_buf())
}

/// T5 language archives carry a language prefix rather than `localized_`.
pub fn find_t5_localized_zones(
    anchor: &Path,
    language: Option<&str>,
) -> Result<Vec<ZoneFile>, String> {
    let (dir, prefix) = language_archive(anchor, language, crate::ZoneGame::T5)?;
    // The zombies and campaign zones name the guns jmod borrows from them
    // (Ray Gun, Thunder Gun, PPSh): after multiplayer's, whose strings win.
    Ok([
        "code_post_gfx_mp",
        "common_mp",
        "ui_mp",
        "common_zombie",
        "common",
    ]
    .into_iter()
    .filter_map(|stem| t5_localized_zone(&dir, &prefix, stem))
    .collect())
}

pub fn find_t5_localized_zone(
    anchor: &Path,
    language: Option<&str>,
    stem: &str,
) -> Result<Option<ZoneFile>, String> {
    let (dir, prefix) = language_archive(anchor, language, crate::ZoneGame::T5)?;
    Ok(t5_localized_zone(&dir, &prefix, stem))
}

/// The T6 language zones holding localized strings, `patch_mp` first: it
/// restates strings `code_post_gfx_mp` shipped with, and the first
/// definition of a string wins.
pub fn find_t6_localized_zones(
    anchor: &Path,
    language: Option<&str>,
) -> Result<Vec<ZoneFile>, String> {
    let (dir, prefix) = language_archive(anchor, language, crate::ZoneGame::T6)?;
    Ok(["patch_mp", "ui_mp", "code_post_gfx_mp"]
        .into_iter()
        .filter_map(|stem| t5_localized_zone(&dir, &prefix, stem))
        .collect())
}

fn t5_localized_zone(dir: &Path, prefix: &str, stem: &str) -> Option<ZoneFile> {
    let zone_name = format!("{prefix}{stem}");
    let path = dir.join(format!("{zone_name}.ff"));
    path.is_file().then_some(ZoneFile {
        path,
        zone_name,
        alias_note: None,
    })
}

/// The language directory and zone prefix (`english/`, `en_`) of `game`'s
/// tree above `anchor`, preferring `language`.
fn language_archive(
    anchor: &Path,
    language: Option<&str>,
    game: crate::ZoneGame,
) -> Result<(PathBuf, String), String> {
    let root = game_root_for_zone(anchor)?.join("zone");
    let mut choices: Vec<_> = files_under(vec![root], skipped_game_dirs())
        .filter_map(Result::ok)
        .filter(|path| {
            path.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|name| name.ends_with("_code_post_gfx_mp.ff"))
                && zone_game_for_path(path) == Some(game)
        })
        .collect();
    choices.sort();
    let preferred = choices.iter().position(|path| {
        path.parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .zip(language)
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    });
    let chosen = match preferred {
        Some(index) => &choices[index],
        None if choices.len() == 1 => &choices[0],
        _ => {
            return Err(format!(
                "{} language archive selection is ambiguous or missing: {} candidates",
                game.prefix().to_uppercase(),
                choices.len()
            ));
        }
    };
    let name = chosen
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("language archive name")?;
    let prefix = name
        .strip_suffix("code_post_gfx_mp.ff")
        .ok_or("language prefix")?;
    let dir = chosen.parent().ok_or("language directory")?;
    Ok((dir.to_path_buf(), prefix.to_owned()))
}

#[cfg(test)]
mod maps_folder_tests {
    use super::*;

    #[test]
    fn maps_edits_and_pictures_have_their_own_folders() {
        // SAFETY: no other test in this crate reads JMOD_MAPS_DIR.
        unsafe { std::env::set_var("JMOD_MAPS_DIR", "/m") };
        assert_eq!(sandbox_map_path("rooftops"), Path::new("/m/rooftops.json"));
        assert_eq!(
            sandbox_map_picture_path("rooftops"),
            Path::new("/m/Thumbnails/rooftops.png")
        );
        assert_eq!(
            sandbox_map_path("edits_mp_rust"),
            Path::new("/m/Edits/mp_rust.json")
        );
        assert_eq!(
            sandbox_map_picture_path("edits_mp_rust"),
            Path::new("/m/Edits/Thumbnails/mp_rust.png")
        );
        assert_eq!(sandbox_map_path("edits_"), Path::new("/m/edits_.json"));
        unsafe { std::env::remove_var("JMOD_MAPS_DIR") };
    }
}

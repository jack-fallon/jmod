//! The jmod folder: where a player's files live, relative to the working
//! folder the game runs in (a release: the folder holding the apps; a dev
//! build: the checkout).
//!
//! ```text
//! Maps/           Sandbox maps (asset_transport::discover::sandbox_maps_dir)
//!   Thumbnails/ Edits/ Prefabs/
//! Screenshots/
//! Logs/           latest.log, game-stdout.log, older runs
//! Settings/       settings.cfg, launcher.plist
//!   Profile/      classes, player name, looks, bot names
//!   LAN/          this Mac's LAN keys and the ones it trusts
//!   Sandbox/      skin, wardrobe, garage, editor settings, favourites
//! Data/           everything the game makes or downloads for itself
//! ```
//!
//! Before this layout (Public Alpha 1) all of it but the settings file was in
//! one `iw4l-artifacts` folder; [`migrate_legacy`] moves it.

use std::path::{Path, PathBuf};

pub const DATA: &str = "Data";
pub const LOGS: &str = "Logs";
pub const SCREENSHOTS: &str = "Screenshots";
pub const SETTINGS: &str = "Settings";
/// The old folder, still read once to move its contents.
pub const LEGACY_DATA: &str = "iw4l-artifacts";

pub fn data() -> PathBuf {
    PathBuf::from(DATA)
}
pub fn logs() -> PathBuf {
    PathBuf::from(LOGS)
}
pub fn screenshots() -> PathBuf {
    PathBuf::from(SCREENSHOTS)
}
pub fn settings() -> PathBuf {
    PathBuf::from(SETTINGS)
}
pub fn profile() -> PathBuf {
    settings().join("Profile")
}
pub fn lan() -> PathBuf {
    settings().join("LAN")
}
pub fn sandbox_settings() -> PathBuf {
    settings().join("Sandbox")
}

/// `Settings/Profile` beside a data folder (a test run's own, or the working one's).
pub fn profile_beside(data: &Path) -> PathBuf {
    beside(data, SETTINGS).join("Profile")
}

/// A folder beside a data folder that is not the working one's (a test run's).
pub fn beside(data: &Path, folder: &str) -> PathBuf {
    data.parent().unwrap_or(Path::new("")).join(folder)
}

/// Where a file or folder of the old `iw4l-artifacts` belongs now, by its path
/// inside it. `None`: Sandbox maps, which `discover::migrate_legacy_sandbox_maps`
/// sorts into `Maps`.
fn new_place(home: &Path, rel: &Path) -> Option<PathBuf> {
    let mut parts = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned());
    let first = parts.next()?;
    let rest: PathBuf = parts.collect();
    let under = |dir: PathBuf| Some(if rest.as_os_str().is_empty() { dir } else { dir.join(&rest) });
    match first.as_str() {
        "logs" => under(home.join(LOGS)),
        "screenshots" => under(home.join(SCREENSHOTS)),
        "profile" => under(home.join(SETTINGS).join("Profile")),
        "lan" => under(home.join(SETTINGS).join("LAN")),
        "sandbox" => {
            let mut inner = rest.components().map(|c| c.as_os_str().to_string_lossy().into_owned());
            let second = inner.next();
            let tail: PathBuf = inner.collect();
            // `join("")` would add a trailing `/`, and a file cannot be renamed to that.
            let with_tail = |dir: PathBuf| if tail.as_os_str().is_empty() { dir } else { dir.join(&tail) };
            match second.as_deref() {
                None => Some(home.join(DATA).join("sandbox")),
                Some("maps") => None,
                Some("prefabs") => Some(with_tail(home.join("Maps").join("Prefabs"))),
                Some(
                    name @ ("skin.txt" | "wardrobe.txt" | "garage.txt" | "editor.cfg" | "favourites.txt"),
                ) => Some(home.join(SETTINGS).join("Sandbox").join(name)),
                Some(other) => Some(with_tail(home.join(DATA).join("sandbox").join(other))),
            }
        }
        _ => Some(home.join(DATA).join(rel)),
    }
}

/// Moves `legacy` (an old `iw4l-artifacts`) into the layout under `home`.
/// Nothing already in the new place is replaced; what could not move stays
/// where it was. Returns how many files and folders moved.
pub fn migrate_legacy(legacy: &Path, home: &Path) -> usize {
    let mut moved = 0;
    walk(legacy, legacy, home, &mut moved);
    remove_empty(legacy);
    // What could not go anywhere (old backups, a file the new place already
    // has) is kept, out of the way.
    let leftovers = home.join(DATA).join("old-files");
    if legacy.is_dir() && !leftovers.exists() {
        let _ = std::fs::create_dir_all(home.join(DATA));
        moved += usize::from(std::fs::rename(legacy, &leftovers).is_ok());
    }
    moved
}

fn walk(root: &Path, dir: &Path, home: &Path, moved: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(root) else { continue };
        // A symlink is moved as itself (latest.log points at a sibling).
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let Some(target) = new_place(home, rel) else { continue };
        // Folders that are split up (sandbox) are entered, never moved whole.
        let split = rel == Path::new("sandbox");
        if !split && std::fs::symlink_metadata(&target).is_err() {
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::rename(&path, &target).is_ok() || (!is_dir && copy_then_remove(&path, &target)) {
                *moved += 1;
                continue;
            }
        }
        if is_dir {
            walk(root, &path, home, moved);
        }
    }
}

fn copy_then_remove(from: &Path, to: &Path) -> bool {
    std::fs::copy(from, to).is_ok() && std::fs::remove_file(from).is_ok()
}

fn remove_empty(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty(&entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_find_their_new_places() {
        let home = Path::new("h");
        let place = |rel: &str| new_place(home, Path::new(rel));
        assert_eq!(place("logs/latest.log"), Some(PathBuf::from("h/Logs/latest.log")));
        assert_eq!(place("logs"), Some(PathBuf::from("h/Logs")));
        assert_eq!(place("profile/classes.txt"), Some(PathBuf::from("h/Settings/Profile/classes.txt")));
        assert_eq!(place("lan/ca/ca.pem"), Some(PathBuf::from("h/Settings/LAN/ca/ca.pem")));
        assert_eq!(place("sandbox/skin.txt"), Some(PathBuf::from("h/Settings/Sandbox/skin.txt")));
        assert_eq!(place("sandbox/prefabs/door.json"), Some(PathBuf::from("h/Maps/Prefabs/door.json")));
        assert_eq!(place("sandbox/maps/rooftops.json"), None);
        assert_eq!(place("sandbox/thumbs"), Some(PathBuf::from("h/Data/sandbox/thumbs")));
        assert_eq!(place("sandbox/skin_index.json").unwrap().to_str(), Some("h/Data/sandbox/skin_index.json"));
        assert_eq!(place("sandbox/prefabs").unwrap().to_str(), Some("h/Maps/Prefabs"));
        assert_eq!(place("minecraft-26.3"), Some(PathBuf::from("h/Data/minecraft-26.3")));
    }

    #[test]
    fn a_whole_old_folder_moves_and_nothing_is_replaced() {
        let base = std::env::temp_dir().join(format!("jmod-home-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let old = base.join(LEGACY_DATA);
        for (rel, text) in [("logs/1.log", "a"), ("profile/classes.txt", "c"), ("sandbox/skin.txt", "s"), ("sandbox/index.json", "i"), ("cache/x/y.bin", "y"), ("sandbox/maps/m.json", "m")] {
            let p = old.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        std::fs::create_dir_all(base.join("Settings/Profile")).unwrap();
        std::fs::write(base.join("Settings/Profile/classes.txt"), "new").unwrap();
        migrate_legacy(&old, &base);
        let read = |rel: &str| std::fs::read_to_string(base.join(rel)).ok();
        assert_eq!(read("Logs/1.log").as_deref(), Some("a"));
        assert_eq!(read("Settings/Sandbox/skin.txt").as_deref(), Some("s"));
        assert_eq!(read("Data/cache/x/y.bin").as_deref(), Some("y"));
        assert_eq!(read("Data/sandbox/index.json").as_deref(), Some("i"));
        assert_eq!(read("Settings/Profile/classes.txt").as_deref(), Some("new"));
        assert_eq!(read("Data/old-files/profile/classes.txt").as_deref(), Some("c"));
        assert_eq!(read("Data/old-files/sandbox/maps/m.json").as_deref(), Some("m"));
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

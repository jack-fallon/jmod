//! One-file map packs: a map's file and its picture as one `.jmod`
//! (JSON) in `iw4l-artifacts/sandbox/packs/`, to hand to someone; a pack
//! dropped there is taken into the maps folder.

use serde::{Deserialize, Serialize};

use super::layout;

pub const PACK_EXTENSION: &str = "jmod";
/// What Public Alpha 1 named packs; still read.
pub const OLD_PACK_EXTENSION: &str = "jmodmap";

/// A pack's file in the packs folder, under either extension.
fn pack_path(pack_name: &str) -> std::path::PathBuf {
    let dir = packs_dir();
    let new = dir.join(format!("{pack_name}.{PACK_EXTENSION}"));
    let old = dir.join(format!("{pack_name}.{OLD_PACK_EXTENSION}"));
    if !new.exists() && old.exists() { old } else { new }
}

#[derive(Serialize, Deserialize)]
struct Pack {
    format: u32,
    name: String,
    map: layout::SandboxMap,
    /// The map's picture, PNG bytes in base64.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    picture: String,
}

pub fn packs_dir() -> std::path::PathBuf {
    layout::sandbox_maps_dir().parent().map_or_else(|| "packs".into(), |dir| dir.join("packs"))
}

/// The packs in the packs folder, by name.
pub fn list_packs() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(packs_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?;
            (ext == PACK_EXTENSION || ext == OLD_PACK_EXTENSION).then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Packs the map `name` (and its picture): the pack's path.
pub fn export(name: &str) -> Result<std::path::PathBuf, String> {
    let map = layout::load(name)?;
    // A map with no picture packs without one.
    let picture = match std::fs::read(layout::sandbox_map_path(name).with_extension("png")) {
        Ok(bytes) => encode(&bytes),
        Err(_) => String::new(),
    };
    let pack = Pack { format: 1, name: name.to_owned(), map, picture };
    let dir = packs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.{PACK_EXTENSION}"));
    let text = serde_json::to_string(&pack).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    // Made here, so not one to import at the next start.
    let _ = std::fs::write(path.with_extension("imported"), name);
    Ok(path)
}

/// Unpacks every pack in the packs folder that is new or newer than its
/// map (a pack the launcher was handed, or one dropped there): the maps'
/// names, and the packs that failed with why.
pub fn import_new() -> (Vec<String>, Vec<String>) {
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for pack_name in list_packs() {
        let pack_path = pack_path(&pack_name);
        let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let Some(pack_time) = modified(&pack_path) else { continue };
        // The map inside may be named differently from the file; the
        // stamp beside the pack remembers the last import.
        let stamp = pack_path.with_extension("imported");
        if modified(&stamp).is_some_and(|at| at >= pack_time) {
            continue;
        }
        match import(&pack_name) {
            Ok(name) => {
                let _ = std::fs::write(&stamp, &name);
                done.push(name);
            }
            Err(error) => {
                // Not tried again until the pack changes.
                let _ = std::fs::write(&stamp, "");
                failed.push(format!("{pack_name}: {error}"));
            }
        }
    }
    (done, failed)
}

/// Unpacks a pack into the maps folder (a map of the same name is kept as
/// `.json.bak`): the map's name.
pub fn import(pack_name: &str) -> Result<String, String> {
    let path = pack_path(pack_name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let pack: Pack = serde_json::from_str(&text).map_err(|e| format!("{}: not a map pack ({e})", path.display()))?;
    let name = pack.name.trim().to_owned();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("the pack's map name `{name}` is not usable"));
    }
    let target = layout::sandbox_map_path(&name);
    if target.exists() {
        let _ = std::fs::copy(&target, target.with_extension("json.bak"));
    }
    layout::save(&name, &pack.map)?;
    if !pack.picture.is_empty()
        && let Some(bytes) = decode(&pack.picture)
    {
        let _ = std::fs::write(target.with_extension("png"), bytes);
    }
    Ok(name)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let value = |c: u8| ALPHABET.iter().position(|&a| a == c).map(|v| v as u32);
    for chunk in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        let mut real: usize = 0;
        for (k, &c) in chunk.iter().enumerate() {
            let v = if c == b'=' { 0 } else { real += 1; value(c)? };
            n |= v << (18 - 6 * k);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..real.saturating_sub(1)]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests share the maps and packs folders.
    static FOLDERS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn an_alpha_1_jmodmap_still_imports() {
        let _folders = FOLDERS.lock().unwrap_or_else(|p| p.into_inner());
        let name = "pack_old_extension_test";
        let map = layout::SandboxMap { title: "old".into(), ..Default::default() };
        layout::save(name, &map).unwrap();
        let new = export(name).unwrap();
        let old = new.with_extension(OLD_PACK_EXTENSION);
        std::fs::rename(&new, &old).unwrap();
        std::fs::remove_file(new.with_extension("imported")).unwrap();
        std::fs::remove_file(layout::sandbox_map_path(name)).unwrap();
        assert!(list_packs().contains(&name.to_owned()));
        assert!(import_new().0.contains(&name.to_owned()));
        assert_eq!(layout::load(name).unwrap().title, "old");
        let _ = std::fs::remove_file(layout::sandbox_map_path(name));
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::remove_file(old.with_extension("imported"));
    }

    #[test]
    fn a_new_pack_is_imported_once() {
        let _folders = FOLDERS.lock().unwrap_or_else(|p| p.into_inner());
        let name = "pack_import_new_test";
        let map = layout::SandboxMap { title: "shared".into(), ..Default::default() };
        layout::save(name, &map).unwrap();
        let path = export(name).unwrap();
        // Exported here: nothing to import.
        assert!(!import_new().0.contains(&name.to_owned()));
        // Handed over from elsewhere: imported once.
        std::fs::remove_file(path.with_extension("imported")).unwrap();
        std::fs::remove_file(layout::sandbox_map_path(name)).unwrap();
        assert!(import_new().0.contains(&name.to_owned()));
        assert_eq!(layout::load(name).unwrap().title, "shared");
        assert!(!import_new().0.contains(&name.to_owned()));
        let _ = std::fs::remove_file(layout::sandbox_map_path(name));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("imported"));
    }

    #[test]
    fn a_map_packs_and_unpacks() {
        let _folders = FOLDERS.lock().unwrap_or_else(|p| p.into_inner());
        let dir = layout::sandbox_maps_dir();
        let made = !dir.exists();
        let name = "pack_round_trip_test";
        let map = layout::SandboxMap { title: "packed".into(), ..Default::default() };
        layout::save(name, &map).unwrap();
        std::fs::write(layout::sandbox_map_path(name).with_extension("png"), b"\x89PNG fake").unwrap();
        export(name).unwrap();
        std::fs::remove_file(layout::sandbox_map_path(name)).unwrap();
        std::fs::remove_file(layout::sandbox_map_path(name).with_extension("png")).unwrap();
        assert_eq!(import(name).unwrap(), name);
        assert_eq!(layout::load(name).unwrap().title, "packed");
        assert_eq!(std::fs::read(layout::sandbox_map_path(name).with_extension("png")).unwrap(), b"\x89PNG fake");
        let _ = std::fs::remove_file(layout::sandbox_map_path(name));
        let _ = std::fs::remove_file(layout::sandbox_map_path(name).with_extension("png"));
        let _ = std::fs::remove_file(packs_dir().join(format!("{name}.{PACK_EXTENSION}")));
        let _ = std::fs::remove_file(packs_dir().join(format!("{name}.imported")));
        if made && let Some(top) = dir.ancestors().find(|a| a.parent() == Some(std::path::Path::new(""))) {
            let _ = std::fs::remove_dir_all(top);
        }
    }

    #[test]
    fn base64_round_trips() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0u8, 255, 7, 9, 200][..]] {
            assert_eq!(decode(&encode(data)).unwrap(), data);
        }
        assert_eq!(encode(b"Man"), "TWFu");
        assert_eq!(encode(b"Ma"), "TWE=");
    }
}

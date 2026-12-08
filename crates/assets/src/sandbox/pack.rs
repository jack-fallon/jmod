//! One-file map packs: a map's file and its picture as one `.jmodmap`
//! (JSON) in `iw4l-artifacts/sandbox/packs/`, to hand to someone; a pack
//! dropped there is taken into the maps folder.

use serde::{Deserialize, Serialize};

use super::layout;

pub const PACK_EXTENSION: &str = "jmodmap";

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
            (path.extension()? == PACK_EXTENSION).then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    names.sort();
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
    Ok(path)
}

/// Unpacks a pack into the maps folder (a map of the same name is kept as
/// `.json.bak`): the map's name.
pub fn import(pack_name: &str) -> Result<String, String> {
    let path = packs_dir().join(format!("{pack_name}.{PACK_EXTENSION}"));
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

    #[test]
    fn a_map_packs_and_unpacks() {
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

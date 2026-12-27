use std::path::{Path, PathBuf};

pub const MAP_STEMS: &[&str] = &[
    "mp_nx_pitstop",
    "mp_nx_lockdown_v2",
    "mp_nx_deadzone",
    "mp_nx_sandstorm",
    "mp_nx_border",
    "mp_nx_skylab",
    "mp_nx_asylum_2",
    "mp_nx_blank1",
    "mp_nx_bom",
    "mp_nx_contact",
    "mp_nx_fallout",
    "mp_nx_galleria",
    "mp_nx_import",
    "mp_nx_leg_crash",
    "mp_nx_leg_over",
    "mp_nx_leg_term",
    "mp_nx_lockdown",
    "mp_nx_meteor",
    "mp_nx_monorail",
    "mp_nx_seaport",
    "mp_nx_shipyard",
    "mp_nx_stasis",
    "mp_nx_streets",
    "mp_nx_subyard",
    "mp_nx_ugvcontact",
    "mp_nx_ugvhh",
    "mp_nx_ugvsand",
    "mp_nx_whiteout",
];

/// Campaign levels, loaded only as `nx1:<stem>`: `nx_border` already names
/// the Border multiplayer map.
pub const CAMPAIGN_STEMS: &[&str] = &[
    "nx_border",
    "nx_exfil",
    "nx_harbor",
    "nx_hithard",
    "nx_hithard_b",
    "nx_hospital",
    "nx_lava",
    "nx_lunar",
    "nx_rocket",
    "nx_skyscraper",
];

pub fn is_campaign_stem(stem: &str) -> bool {
    !stem.starts_with("mp_")
}

pub fn map_stem(key: &str) -> Option<&str> {
    if let Some(name) = key.strip_prefix("nx_") {
        return MAP_STEMS
            .iter()
            .copied()
            .find(|stem| stem.strip_prefix("mp_nx_") == Some(name));
    }
    let stem = key.strip_prefix("nx1:")?;
    ((stem.starts_with("mp_") || CAMPAIGN_STEMS.contains(&stem))
        && stem.len() <= 96
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
    .then_some(stem)
}

pub fn installed_maps() -> Vec<String> {
    MAP_STEMS
        .iter()
        .map(|stem| format!("nx1:{stem}"))
        .filter(|key| map_path(key).is_ok())
        .collect()
}

pub fn installed_campaign_maps() -> Vec<String> {
    CAMPAIGN_STEMS
        .iter()
        .map(|stem| format!("nx1:{stem}"))
        .filter(|key| map_path(key).is_ok())
        .collect()
}

/// The folder of NX1's files (`JMOD_NX1_ASSETS`). Empty is none: that is how
/// the launcher switches Future Warfare off.
pub fn assets_root() -> Option<std::ffi::OsString> {
    std::env::var_os("JMOD_NX1_ASSETS").filter(|root| !root.is_empty())
}

pub fn map_path(key: &str) -> Result<PathBuf, String> {
    let stem = map_stem(key).ok_or_else(|| format!("invalid NX1 map key `{key}`"))?;
    let root = assets_root()
        .map(PathBuf::from)
        .ok_or("set JMOD_NX1_ASSETS to the directory containing NX1 map fastfiles")?;
    zone_path(&root, stem)
}

pub fn zone_path(root: &Path, stem: &str) -> Result<PathBuf, String> {
    for extension in ["ffm", "ff"] {
        let path = root.join(format!("{stem}.{extension}"));
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!(
        "NX1 fastfile not found: {} (.ffm or .ff)",
        root.join(stem).display()
    ))
}

pub fn host_zone() -> String {
    std::env::var("JMOD_NX1_HOST")
        .ok()
        .filter(|host| host.starts_with("iw4:mp_") && !host.contains(['/', '\\']))
        .unwrap_or_else(|| "iw4:mp_rust".to_owned())
}

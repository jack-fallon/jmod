//! The first start's settings, taken over from jmod's: display, sound, name,
//! mouse, controller and key binds. After that the two files are apart.

use std::path::Path;

/// Settings both programs write the same way.
const SAME: [&str; 19] = [
    "resolution",
    "fullscreen",
    "vsync",
    "fov",
    "master_volume",
    "sensitivity",
    "invert_mouse",
    "player_name",
    "pad_layout",
    "pad_stick_layout",
    "pad_sensitivity",
    "pad_ads_sensitivity",
    "pad_invert",
    "pad_curve",
    "pad_acceleration",
    "pad_vibration",
    "pad_deadzone_left",
    "pad_deadzone_right",
    "shadows",
];

/// Black Ops' keys for what jmod's binds leave open: its own action slots,
/// the menu, and second keys for what jmod has elsewhere.
const BLACK_OPS: [(&str, &str); 26] = [
    ("1", "weapnext"),
    ("4", "+smoke"),
    ("5", "+actionslot 3"),
    ("6", "+actionslot 4"),
    ("7", "+actionslot 2"),
    ("x", "+actionslot 1"),
    ("ESCAPE", "togglemenu"),
    ("TAB", "+scores"),
    ("CTRL", "toggleprone"),
    ("MOUSE1", "+attack"),
    ("MOUSE2", "+toggleads_throw"),
    ("MOUSE3", "+frag"),
    ("MWHEELDOWN", "weapnext"),
    ("MWHEELUP", "weapprev"),
    ("SHIFT", "+breath_sprint"),
    ("SPACE", "+gostand"),
    ("w", "+forward"),
    ("a", "+moveleft"),
    ("s", "+back"),
    ("d", "+moveright"),
    ("c", "togglecrouch"),
    ("f", "+activate"),
    ("g", "+frag"),
    ("q", "+smoke"),
    ("r", "+reload"),
    ("v", "+melee"),
];

/// jmod's command as this engine names it; `None` for what Zombies has no
/// use for (Sandbox tools) or numbers differently (killstreak slots).
fn command(jmod: &str) -> Option<&str> {
    match jmod {
        "+sprint" => Some("+breath_sprint"),
        "goprone" => Some("toggleprone"),
        "+attack" | "+toggleads_throw" | "+speed_throw" | "+frag" | "+smoke" | "+melee"
        | "+gostand" | "+moveleft" | "+moveright" | "+forward" | "+back" | "+activate"
        | "+usereload" | "+reload" | "+prone" | "toggleprone" | "togglecrouch" | "+stance"
        | "weapnext" | "weapprev" | "+scores" | "+breath_sprint" | "+left" | "+right" => Some(jmod),
        _ => None,
    }
}

/// Writes `ours` from jmod's file when this is the first start.
pub(crate) fn take_over(ours: &Path, jmod: &Path) -> std::io::Result<bool> {
    if ours.exists() {
        return Ok(false);
    }
    let Ok(source) = std::fs::read_to_string(jmod) else {
        return Ok(false);
    };
    if let Some(folder) = ours.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(ours, translate(&source))?;
    Ok(true)
}

fn translate(jmod: &str) -> String {
    let mut out = String::from("// IW4L user settings v3\n");
    let mut taken: Vec<(String, &str)> = Vec::new();
    for line in jmod.lines().map(str::trim) {
        if let Some(bind) = line.strip_prefix("bind ") {
            // A key can come twice, the second time for Sandbox alone.
            if let Some((key, jmod)) = bind.split_once(' ')
                && let Some(command) = command(jmod.trim())
                && !taken.iter().any(|(had, _)| had == key)
            {
                taken.push((key.to_owned(), command));
            }
        } else if line
            .split_once('=')
            .is_some_and(|(key, _)| SAME.contains(&key))
        {
            out.push_str(line);
            out.push('\n');
        }
    }
    if taken.is_empty() {
        return out;
    }
    for (key, command) in BLACK_OPS {
        if !taken.iter().any(|(had, _)| had == key) {
            taken.push((key.to_owned(), command));
        }
    }
    // Black Ops keeps a key set of its own; the other set serves the rest.
    for prefix in ["", "game.t5 "] {
        out.push_str(&format!("{prefix}unbindall\n"));
        for (key, command) in &taken {
            out.push_str(&format!("{prefix}bind {key} {command}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const JMOD: &str = "// jmod user settings v5\nresolution=1600x900\nhud_style=0\nunbindall\n\
        bind SHIFT +sprint\nbind z goprone\nbind MOUSE4 +melee\nbind 4 +actionslot 4\n\
        bind q +smoke\nbind SHIFT +prop_snap\nbind e +prop_rotate\n";

    #[test]
    fn jmods_keys_win_and_black_ops_fills_the_rest() {
        let ours = translate(JMOD);
        for line in [
            "resolution=1600x900",
            "game.t5 bind SHIFT +breath_sprint",
            "game.t5 bind z toggleprone",
            "game.t5 bind MOUSE4 +melee",
            "game.t5 bind q +smoke",
            "game.t5 bind 6 +actionslot 4",
            "game.t5 bind ESCAPE togglemenu",
            "bind MOUSE4 +melee",
        ] {
            assert!(ours.lines().any(|had| had == line), "{line}\n{ours}");
        }
        assert!(!ours.contains("prop_") && !ours.contains("hud_style"));
        assert_eq!(ours.matches("game.t5 bind SHIFT ").count(), 1);
    }

    #[test]
    fn a_file_without_binds_leaves_the_defaults() {
        assert!(!translate("fov=90\n").contains("unbindall"));
    }
}

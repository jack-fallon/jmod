//! Zombies' GAME SETUP: the gun everyone starts with and what the mystery
//! box holds, from any installed game. Picked in the Zombies Guns window and
//! kept in `zombies_guns.txt`.

/// What the mystery box of a Zombies match hands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxGuns {
    /// What the map's own box does.
    #[default]
    Map,
    /// That and the player's list.
    Both,
    /// The player's list alone.
    Mine,
}

impl BoxGuns {
    pub const ALL: [Self; 3] = [Self::Map, Self::Both, Self::Mine];

    const fn token(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Both => "both",
            Self::Mine => "mine",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Map => "The map's own guns",
            Self::Both => "The map's own and my picks",
            Self::Mine => "Only my picks",
        }
    }
}

/// Which half of the window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZombiesGunsPage {
    Pistol,
    Box,
}

/// A gun as the spawn menu keys it (`t5:python_zm`), and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedGun {
    pub key: String,
    pub label: String,
}

/// Kept in `GameSetupDraft::zombies_guns`.
#[derive(Debug)]
pub struct ZombiesGuns {
    /// The gun to start with (`None`: the map's own pistol).
    pub pistol: Option<PickedGun>,
    pub holds: BoxGuns,
    pub picks: Vec<PickedGun>,
    /// The window, when it is open.
    pub open: Option<ZombiesGunsPage>,
    /// Bumped on every change, so the host looks the guns up again.
    pub revision: u64,
}

/// `JMOD_ZOMBIES_GUNS=<file>` keeps them somewhere else, for test runs.
fn path() -> std::path::PathBuf {
    std::env::var_os("JMOD_ZOMBIES_GUNS").map_or_else(
        || diag::home::settings().join("zombies_guns.txt"),
        std::path::PathBuf::from,
    )
}

fn read(text: &str) -> ZombiesGuns {
    let mut guns = ZombiesGuns {
        pistol: None,
        holds: BoxGuns::Map,
        picks: Vec::new(),
        open: None,
        revision: 1,
    };
    let gun = |value: &str| {
        let (key, label) = value.split_once('|').unwrap_or((value, value));
        let (key, label) = (key.trim().to_owned(), label.trim().to_owned());
        (!key.is_empty()).then_some(PickedGun { key, label })
    };
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let Some((what, value)) = line.split_once('=') else {
            continue;
        };
        match what.trim() {
            "pistol" => guns.pistol = gun(value),
            "box" => {
                let holds = BoxGuns::ALL.into_iter().find(|b| b.token() == value.trim());
                guns.holds = holds.unwrap_or_default();
            }
            "gun" => guns.picks.extend(gun(value)),
            _ => {}
        }
    }
    guns
}

fn written(guns: &ZombiesGuns) -> String {
    let mut text = String::from("# jmod Zombies guns: set in Zombies' Game Setup.\n");
    if let Some(gun) = &guns.pistol {
        text.push_str(&format!("pistol={}|{}\n", gun.key, gun.label));
    }
    text.push_str(&format!("box={}\n", guns.holds.token()));
    for gun in &guns.picks {
        text.push_str(&format!("gun={}|{}\n", gun.key, gun.label));
    }
    text
}

impl Default for ZombiesGuns {
    fn default() -> Self {
        read(&std::fs::read_to_string(path()).unwrap_or_default())
    }
}

impl ZombiesGuns {
    pub fn save(&mut self) {
        self.revision += 1;
        let path = path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(error) = std::fs::write(&path, written(self)) {
            diag::warn!(Ui, "could not save {}: {error}", path.display());
        }
    }

    pub fn pistol_caption(&self) -> String {
        /// As much of a name as the panel has room for.
        const ROOM: usize = 21;
        let gun = self.pistol.as_ref().map_or("MAP'S OWN", |gun| &gun.label);
        let gun = gun.to_uppercase();
        if gun.chars().count() <= ROOM {
            return format!("PISTOL: {gun}");
        }
        let short: String = gun.chars().take(ROOM - 3).collect();
        format!("PISTOL: {}...", short.trim_end())
    }

    pub fn box_caption(&self) -> String {
        let count = self.picks.len();
        let guns = if count == 1 { "GUN" } else { "GUNS" };
        match self.holds {
            BoxGuns::Both if count > 0 => format!("MYSTERY BOX: MAP'S + {count} {guns}"),
            BoxGuns::Mine if count > 0 => format!("MYSTERY BOX: MY {count} {guns}"),
            _ => "MYSTERY BOX: MAP'S OWN".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_read_back() {
        let gun = |key: &str, label: &str| PickedGun {
            key: key.to_owned(),
            label: label.to_owned(),
        };
        let mut guns = read("");
        assert_eq!((guns.pistol.clone(), guns.holds), (None, BoxGuns::Map));
        guns.pistol = Some(gun("t5:python_zm", "Python (BO1 Zombies)"));
        guns.holds = BoxGuns::Mine;
        guns.picks = vec![
            gun("iw4:ak47", "AK-47 (MW2)"),
            gun("t6:an94", "AN-94 (BO2)"),
        ];
        let back = read(&written(&guns));
        assert_eq!(
            (back.pistol, back.holds, back.picks),
            (guns.pistol, guns.holds, guns.picks)
        );
    }
}

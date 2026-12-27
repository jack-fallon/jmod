//! Gun Game's settings, picked in Game Setup (or the Gun Game window) and
//! saved between runs: how the ladder is ordered, how many guns it has,
//! whether campaign and zombies guns can be drawn, and the player's own list.
//!
//! Saved in Settings/gungame_setup.txt (`order=`, `count=`, `extras=`) and
//! Settings/gungame.txt (the own list, one weapon key per line). The host
//! builds the match's ladder from these when the match's weapons load; the
//! drawn orders are rolled again for every match.

/// How Gun Game orders its guns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GunOrder {
    /// MW2's own ladder: pistols, SMGs, shotguns, rifles, a machine gun,
    /// snipers, the RPG.
    #[default]
    Classic,
    /// Guns from every game, drawn fresh each match in the same shape:
    /// pistols first, then SMGs, shotguns, rifles, machine guns, snipers, a
    /// launcher last.
    Random,
    /// One game's guns in that shape, the same list every match.
    Game(GunGameGame),
    /// Every gun a sniper rifle.
    Snipers,
    /// Every gun a pistol.
    Pistols,
    /// The player's own list, in their order.
    Custom,
}

/// A game Gun Game can draw its guns from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GunGameGame {
    Mw2,
    Cod4,
    WaW,
    Bo1,
    Mw3,
    Bo2,
    CodOnline,
    Nx1,
}

impl GunGameGame {
    pub const ALL: [Self; 8] =
        [Self::Mw2, Self::Cod4, Self::WaW, Self::Bo1, Self::Mw3, Self::Bo2, Self::CodOnline, Self::Nx1];

    /// The game's name as the Sandbox weapon groups give it ("WaW",
    /// "WaW Zombies", ...).
    pub fn group(self) -> &'static str {
        match self {
            Self::Mw2 => "MW2",
            Self::Cod4 => "COD4",
            Self::WaW => "WaW",
            Self::Bo1 => "BO1",
            Self::Mw3 => "MW3",
            Self::Bo2 => "BO2",
            Self::CodOnline => "CoDOL",
            Self::Nx1 => "NX1",
        }
    }
}

impl GunOrder {
    /// Every order, as Game Setup steps through them.
    pub const ALL: [Self; 13] = [
        Self::Classic,
        Self::Random,
        Self::Game(GunGameGame::Mw2),
        Self::Game(GunGameGame::Cod4),
        Self::Game(GunGameGame::WaW),
        Self::Game(GunGameGame::Bo1),
        Self::Game(GunGameGame::Mw3),
        Self::Game(GunGameGame::Bo2),
        Self::Game(GunGameGame::CodOnline),
        Self::Game(GunGameGame::Nx1),
        Self::Snipers,
        Self::Pistols,
        Self::Custom,
    ];

    pub fn token(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Random => "random",
            Self::Game(GunGameGame::Mw2) => "mw2",
            Self::Game(GunGameGame::Cod4) => "cod4",
            Self::Game(GunGameGame::WaW) => "waw",
            Self::Game(GunGameGame::Bo1) => "bo1",
            Self::Game(GunGameGame::Mw3) => "mw3",
            Self::Game(GunGameGame::Bo2) => "bo2",
            Self::Game(GunGameGame::CodOnline) => "codol",
            Self::Game(GunGameGame::Nx1) => "nx1",
            Self::Snipers => "snipers",
            Self::Pistols => "pistols",
            Self::Custom => "custom",
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        let token = token.trim().to_ascii_lowercase();
        let token = match token.as_str() {
            "default" | "mw2_classic" => "classic",
            // Random starts with pistols now, as "Pistols first" did.
            "all" | "shuffle" | "pistols_first" | "pistolsfirst" | "pistols-first" => "random",
            "mine" | "own" | "list" => "custom",
            other => other,
        };
        Self::ALL.into_iter().find(|order| order.token() == token)
    }

    /// The name Game Setup shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Random => "Random",
            Self::Game(GunGameGame::Mw2) => "MW2 guns",
            Self::Game(GunGameGame::Cod4) => "COD4 guns",
            Self::Game(GunGameGame::WaW) => "WaW guns",
            Self::Game(GunGameGame::Bo1) => "BO1 guns",
            Self::Game(GunGameGame::Mw3) => "MW3 guns",
            Self::Game(GunGameGame::Bo2) => "BO2 guns",
            Self::Game(GunGameGame::CodOnline) => "CoDOL guns",
            Self::Game(GunGameGame::Nx1) => "NX1 guns",
            Self::Snipers => "Snipers only",
            Self::Pistols => "Pistols only",
            Self::Custom => "My list",
        }
    }

    /// Whether the order draws its guns at random for each match.
    pub fn is_drawn(self) -> bool {
        self == Self::Random
    }

    /// Whether the order is built from the games' guns (and so the campaign
    /// and zombies switch changes it).
    pub fn uses_extras(self) -> bool {
        !matches!(self, Self::Classic | Self::Custom)
    }
}

/// Game Setup's GUNS choices.
pub const GUN_COUNT_STEPS: [u8; 12] = [5, 8, 10, 12, 15, 18, 20, 25, 30, 40, 50, 60];
/// The longest ladder.
pub const MAX_GUNS: usize = 60;
/// MW2's ladder length, the first-run choice.
pub const DEFAULT_GUN_COUNT: u8 = 18;

/// Kept in `GameSetupDraft::gun_game`.
#[derive(Debug)]
pub struct GunGameSetup {
    pub order: GunOrder,
    /// How many guns the ladder holds (a shorter list, or too few guns of a
    /// kind, makes it shorter).
    pub count: u8,
    /// Drawn orders may take campaign and zombies guns too.
    pub extras: bool,
    /// The player's own list (`GunOrder::Custom`): weapon keys as the spawn
    /// menu gives them (`iw4:ak47`, `t5:ak74u`).
    pub keys: Vec<String>,
    /// The Gun Game window (pick and reorder guns) is open.
    pub editor_open: bool,
    /// Bumped on every change, so the host rebuilds the ladder.
    pub revision: u64,
    pub status: String,
}

fn setup_path() -> std::path::PathBuf {
    diag::home::settings().join("gungame_setup.txt")
}

fn list_path() -> std::path::PathBuf {
    diag::home::settings().join("gungame.txt")
}

impl Default for GunGameSetup {
    fn default() -> Self {
        let mut setup = Self::blank(GunOrder::Classic, DEFAULT_GUN_COUNT, false);
        setup.load();
        setup
    }
}

impl GunGameSetup {
    /// Settings that are not loaded or saved, such as a preview's.
    pub fn blank(order: GunOrder, count: u8, extras: bool) -> Self {
        Self {
            order,
            count,
            extras,
            keys: Vec::new(),
            editor_open: false,
            revision: 1,
            status: String::new(),
        }
    }

    fn load(&mut self) {
        if let Ok(text) = std::fs::read_to_string(list_path()) {
            self.keys = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_owned)
                .take(MAX_GUNS)
                .collect();
        }
        match std::fs::read_to_string(setup_path()) {
            Ok(text) => {
                for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
                    let Some((key, value)) = line.split_once('=') else { continue };
                    let value = value.trim();
                    match key.trim() {
                        "order" => {
                            if let Some(order) = GunOrder::from_token(value) {
                                self.order = order;
                            }
                        }
                        "count" => {
                            if let Ok(count) = value.parse::<usize>() {
                                self.count = count.clamp(1, MAX_GUNS) as u8;
                            }
                        }
                        "extras" => self.extras = matches!(value, "1" | "true" | "on" | "yes"),
                        _ => {}
                    }
                }
            }
            // Before these settings, a saved list was the ladder.
            Err(_) if !self.keys.is_empty() => {
                self.order = GunOrder::Custom;
                self.count = self.keys.len().clamp(1, MAX_GUNS) as u8;
            }
            Err(_) => {}
        }
    }

    /// Saves the order, count and switch.
    pub fn save_setup(&mut self) {
        self.revision += 1;
        let text = format!(
            "# jmod Gun Game: set in Game Setup.\norder={}\ncount={}\nextras={}\n",
            self.order.token(),
            self.count,
            if self.extras { "on" } else { "off" }
        );
        self.write(setup_path(), text);
    }

    /// Saves the player's own list.
    pub fn save_list(&mut self) {
        self.revision += 1;
        self.keys.truncate(MAX_GUNS);
        let mut text = String::from(
            "# jmod Gun Game list: one weapon per line, first to last.\n# Keys as the spawn menu gives them (iw4:ak47, t5:ak74u, t6:an94).\n",
        );
        for key in &self.keys {
            text.push_str(key);
            text.push('\n');
        }
        self.write(list_path(), text);
    }

    fn write(&mut self, path: std::path::PathBuf, text: String) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, text) {
            self.status = format!("could not save {}: {e}", path.display());
            diag::warn!(Ui, "{}", self.status);
        }
    }

    /// Steps the order, wrapping around.
    pub fn step_order(&mut self, forward: bool) {
        let all = GunOrder::ALL;
        let at = all.iter().position(|o| *o == self.order).unwrap_or(0);
        let step = if forward { 1 } else { all.len() - 1 };
        self.order = all[(at + step) % all.len()];
        self.save_setup();
    }

    /// Steps the gun count through `GUN_COUNT_STEPS`, wrapping around.
    pub fn step_count(&mut self, forward: bool) {
        let steps = GUN_COUNT_STEPS;
        self.count = if forward {
            steps.iter().copied().find(|c| *c > self.count).unwrap_or(steps[0])
        } else {
            steps.iter().rev().copied().find(|c| *c < self.count).unwrap_or(steps[steps.len() - 1])
        };
        self.save_setup();
    }

    pub fn toggle_extras(&mut self) {
        self.extras = !self.extras;
        self.save_setup();
    }

    /// Game Setup's order caption.
    pub fn order_caption(&self) -> String {
        match self.order {
            GunOrder::Custom if self.keys.is_empty() => "MY LIST (EMPTY: CLASSIC)".to_owned(),
            GunOrder::Custom => format!("MY LIST ({})", self.keys.len()),
            order => order.label().to_ascii_uppercase(),
        }
    }

    /// Game Setup's count caption, with why a ladder may come out shorter.
    pub fn count_caption(&self) -> String {
        let count = usize::from(self.count);
        let cap = match self.order {
            GunOrder::Classic => Some((sim::GUN_GAME_LADDER.len(), "CLASSIC HAS")),
            GunOrder::Custom if !self.keys.is_empty() => Some((self.keys.len(), "LIST HAS")),
            GunOrder::Custom => Some((sim::GUN_GAME_LADDER.len(), "CLASSIC HAS")),
            _ => None,
        };
        match cap {
            Some((len, what)) if len < count => format!("{count} ({what} {len})"),
            _ => count.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_order_round_trips_its_token() {
        for order in GunOrder::ALL {
            assert_eq!(GunOrder::from_token(order.token()), Some(order));
        }
    }

}

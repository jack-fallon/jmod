//! Game Setup's saved presets: a match's mode, bots, teams and limits, kept
//! to use again. The map is not part of one.
//!
//! Saved in Settings/match_presets.txt, one preset a line of `key=value`
//! pairs, newest last. A preset has no name to type: what it holds names it.

use crate::menu::{GameSetupDraft, SCORE_STEPS, TIME_STEPS};

/// As many as the window shows.
pub const MAX_PRESETS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchPreset {
    pub mode: String,
    pub bots: u32,
    pub difficulty: String,
    pub bot_models: bool,
    pub team: u8,
    pub bot_teams: u8,
    pub score_step: u8,
    pub time_step: u8,
    /// Gun Game's order and gun count.
    pub guns: Option<(String, u8)>,
}

impl MatchPreset {
    fn of(setup: &GameSetupDraft) -> Self {
        Self {
            mode: setup.selected_mode.token().to_owned(),
            bots: setup.bot_count,
            difficulty: bots::skill::difficulty().display_name().to_ascii_lowercase(),
            bot_models: setup.bot_models,
            team: setup.team,
            bot_teams: setup.bot_teams,
            score_step: setup.score_step,
            time_step: setup.time_step,
            guns: setup
                .selected_mode
                .is_gun_game()
                .then(|| (setup.gun_game.order.token().to_owned(), setup.gun_game.count)),
        }
    }

    fn apply(&self, setup: &mut GameSetupDraft) {
        if let Some(mode) = sim::HostGameModeSelection::from_token(&self.mode) {
            setup.selected_mode = mode;
        }
        if let Some(difficulty) = bots::skill::BotDifficulty::parse(&self.difficulty) {
            bots::skill::set_difficulty(difficulty);
        }
        setup.bot_count = self.bots;
        setup.bot_models = self.bot_models;
        setup.team = self.team.min(2);
        setup.bot_teams = self.bot_teams.min(2);
        setup.score_step = self.score_step.min(SCORE_STEPS.len() as u8 - 1);
        setup.time_step = self.time_step.min(TIME_STEPS.len() as u8 - 1);
        if let Some((order, count)) = &self.guns {
            if let Some(order) = crate::GunOrder::from_token(order) {
                setup.gun_game.order = order;
            }
            setup.gun_game.count = (*count).clamp(1, crate::gungame_setup::MAX_GUNS as u8);
            setup.gun_game.save_setup();
        }
    }

    fn line(&self) -> String {
        let mut line = format!(
            "mode={} bots={} difficulty={} bot_models={} team={} bot_teams={} score={} time={}",
            self.mode,
            self.bots,
            self.difficulty,
            u8::from(self.bot_models),
            self.team,
            self.bot_teams,
            self.score_step,
            self.time_step,
        );
        if let Some((order, count)) = &self.guns {
            line.push_str(&format!(" gun_order={order} guns={count}"));
        }
        line
    }

    fn parse(line: &str) -> Option<Self> {
        let get = |key: &str| {
            line.split_whitespace()
                .filter_map(|pair| pair.split_once('='))
                .find(|(k, _)| *k == key)
                .map(|(_, value)| value)
        };
        let number = |key: &str| get(key).and_then(|value| value.parse::<u8>().ok()).unwrap_or(0);
        Some(Self {
            mode: get("mode")?.to_owned(),
            bots: u32::from(number("bots")).min(17),
            difficulty: get("difficulty").unwrap_or_default().to_owned(),
            bot_models: number("bot_models") != 0,
            team: number("team"),
            bot_teams: number("bot_teams"),
            score_step: number("score"),
            time_step: number("time"),
            guns: get("gun_order").map(|order| (order.to_owned(), number("guns"))),
        })
    }

    /// The mode, and the rest of what the preset holds.
    pub fn caption(&self) -> (String, String) {
        let mode = sim::HostGameModeSelection::from_token(&self.mode);
        let title = mode.map_or_else(|| self.mode.to_ascii_uppercase(), |mode| mode.display_name().to_owned());
        let mut parts = vec![format!("{} {} BOTS", self.bots, self.difficulty.to_ascii_uppercase())];
        match self.bot_teams {
            1 => parts.push("ALL ENEMIES".to_owned()),
            2 => parts.push("ALL FRIENDLY".to_owned()),
            _ => {}
        }
        if let Some(share) = SCORE_STEPS.get(usize::from(self.score_step)).copied().flatten() {
            let base = mode.map_or(0, |mode| sim::rules::default_score_limit(mode.kind()));
            parts.push(match share {
                share if share == 0.0 => "NO SCORE LIMIT".to_owned(),
                share => format!("SCORE {}", (base as f32 * share).round() as i32),
            });
        }
        if let Some(minutes) = TIME_STEPS.get(usize::from(self.time_step)).copied().flatten() {
            parts.push(if minutes == 0 { "NO TIME LIMIT".to_owned() } else { format!("{minutes} MIN") });
        }
        if let Some((_, count)) = &self.guns {
            parts.push(format!("{count} GUNS"));
        }
        (title, parts.join(", "))
    }
}

/// The saved presets, as `GameSetupDraft` keeps them.
#[derive(Clone, Debug, Default)]
pub struct MatchPresets(pub Vec<MatchPreset>);

fn path() -> std::path::PathBuf {
    diag::home::settings().join("match_presets.txt")
}

impl MatchPresets {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(path()).unwrap_or_default();
        Self(
            text.lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(MatchPreset::parse)
                .take(MAX_PRESETS)
                .collect(),
        )
    }

    fn write(&self) {
        let mut text = String::from("# jmod match presets: saved in Game Setup.\n");
        for preset in &self.0 {
            text.push_str(&preset.line());
            text.push('\n');
        }
        let path = path();
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Err(e) = std::fs::write(&path, text) {
            diag::warn!(Ui, "could not save {}: {e}", path.display());
        }
    }
}

/// `preset_save`, `preset_use:<n>` and `preset_remove:<n>`; false for any
/// other Game Setup option.
pub fn handle(setup: &mut GameSetupDraft, option: &str) -> bool {
    let (what, at) = option.split_once(':').unwrap_or((option, ""));
    let at = at.parse::<usize>().ok().filter(|at| *at < setup.presets.0.len());
    match (what, at) {
        ("preset_save", _) => {
            let preset = MatchPreset::of(setup);
            if setup.presets.0.len() < MAX_PRESETS && !setup.presets.0.contains(&preset) {
                setup.presets.0.push(preset);
                setup.presets.write();
            }
        }
        ("preset_use", Some(at)) => setup.presets.0[at].clone().apply(setup),
        ("preset_remove", Some(at)) => {
            setup.presets.0.remove(at);
            setup.presets.write();
        }
        ("preset_use" | "preset_remove", None) => {}
        _ => return false,
    }
    true
}

/// Whether the setup as it stands is preset `at`.
pub fn is_current(setup: &GameSetupDraft, at: usize) -> bool {
    setup.presets.0.get(at) == Some(&MatchPreset::of(setup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_reads_back_as_it_was_saved() {
        let preset = MatchPreset {
            mode: "gun".into(),
            bots: 11,
            difficulty: "hardened".into(),
            bot_models: true,
            team: 1,
            bot_teams: 2,
            score_step: 3,
            time_step: 4,
            guns: Some(("random".into(), 25)),
        };
        assert_eq!(MatchPreset::parse(&preset.line()), Some(preset));
        assert_eq!(MatchPreset::parse("bots=3"), None);
    }

    #[test]
    fn every_mode_and_difficulty_a_preset_can_hold_is_read_again() {
        for mode in sim::HostGameModeSelection::ALL {
            assert_eq!(sim::HostGameModeSelection::from_token(mode.token()), Some(mode));
        }
        for difficulty in bots::skill::BotDifficulty::ALL {
            let name = difficulty.display_name().to_ascii_lowercase();
            assert_eq!(bots::skill::BotDifficulty::parse(&name), Some(difficulty));
        }
    }
}

use crate::{ctf, dd, dom, ffa, kind::GameModeKind, koth, prematch, sab, sd, war};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchLimits {
    pub score_limit: Option<i32>,

    pub win_limit: Option<u32>,

    pub round_limit: Option<u32>,

    pub time_limit_ms: Option<u32>,
}

impl MatchLimits {
    pub fn for_kind(kind: GameModeKind) -> Self {
        match kind {
            GameModeKind::FreeForAll => Self {
                score_limit: Some(ffa::SCORE_LIMIT),
                win_limit: None,
                round_limit: None,
                time_limit_ms: Some(ffa::TIME_LIMIT_MS),
            },
            GameModeKind::Domination => Self {
                score_limit: Some(dom::SCORE_LIMIT),
                win_limit: None,
                round_limit: None,
                time_limit_ms: Some(dom::TIME_LIMIT_MS),
            },
            GameModeKind::Demolition => Self {
                score_limit: None,
                win_limit: Some(dd::WIN_LIMIT),
                round_limit: Some(dd::ROUND_LIMIT),
                time_limit_ms: Some(dd::TIME_LIMIT_MS),
            },
            GameModeKind::Sandbox => Self {
                score_limit: None,
                win_limit: None,
                round_limit: None,
                time_limit_ms: None,
            },
            GameModeKind::TeamDeathmatch => Self {
                score_limit: Some(war::SCORE_LIMIT),
                win_limit: None,
                round_limit: None,
                time_limit_ms: Some(war::TIME_LIMIT_MS),
            },
            GameModeKind::SearchAndDestroy => Self {
                score_limit: None,
                win_limit: Some(sd::WIN_LIMIT),
                round_limit: None,
                time_limit_ms: Some(sd::TIME_LIMIT_MS),
            },
            GameModeKind::Sabotage => Self {
                score_limit: None,
                win_limit: Some(1),
                round_limit: Some(1),
                time_limit_ms: Some(sab::TIME_LIMIT_MS),
            },
            GameModeKind::CaptureTheFlag => Self {
                score_limit: Some(ctf::SCORE_LIMIT),
                win_limit: None,
                round_limit: None,
                time_limit_ms: Some(ctf::TIME_LIMIT_MS),
            },
            GameModeKind::Headquarters => Self {
                score_limit: Some(koth::SCORE_LIMIT),
                win_limit: None,
                round_limit: None,
                time_limit_ms: Some(koth::TIME_LIMIT_MS),
            },
        }
    }

    pub fn player_wait_ms(self) -> u32 {
        prematch::PLAYER_WAIT_MS
    }

    pub fn match_start_ms(self) -> u32 {
        prematch::MATCH_START_MS
    }
}

pub fn blurb(kind: GameModeKind) -> &'static str {
    match kind {
        GameModeKind::FreeForAll => "First to 1000 — or 10 minutes",
        GameModeKind::Domination => "Hold flags — 300 wins",
        GameModeKind::Demolition => "Plant both sites — first to 2",
        GameModeKind::Sandbox => "No limits — build, spawn, mess around",
        GameModeKind::TeamDeathmatch => "First team to 7500 — or 10 minutes",
        GameModeKind::SearchAndDestroy => "One life, one bomb — first to 4 rounds",
        GameModeKind::Sabotage => "Carry the bomb to the enemy site",
        GameModeKind::CaptureTheFlag => "Bring their flag home — 3 captures",
        GameModeKind::Headquarters => "Hold the HQ — 300 wins",
    }
}

pub fn hud_round_limit(kind: GameModeKind) -> Option<u32> {
    MatchLimits::for_kind(kind).win_limit
}

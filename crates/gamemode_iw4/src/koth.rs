//! Headquarters, from MW2's `maps/mp/gametypes/koth.gsc` (`koth_kothmode` 1).

pub const GAMETYPE_TOKEN: &str = "koth";

pub const DISPLAY_NAME: &str = "HEADQUARTERS";

pub const SCORE_LIMIT: i32 = 300;

pub const TIME_LIMIT_MS: u32 = 1_800_000;

/// `koth_captureTime`, scaled by the number of capturers.
pub const CAPTURE_MS: u32 = 20_000;

/// `koth_autodestroytime`: a held HQ goes offline a minute after capture.
pub const AUTO_DESTROY_MS: u32 = 60_000;

/// `HQMainLoop` waits five seconds after prematch before the first HQ.
pub const FIRST_DELAY_MS: u32 = 5_000;

/// The pause between an HQ going offline and the next one appearing.
pub const MOVE_DELAY_MS: u32 = 6_000;

/// `awardHQPoints`: five team points every five seconds.
pub const AWARD_INTERVAL_MS: u32 = 5_000;

pub const AWARD_POINTS: i32 = 5;

pub const CAPTURE_PLAYER_POINTS: i32 = 250;

pub const RADIO_TARGETNAME: &str = "hq_hardpoint";

pub const RADIO_TRIGGER: &str = "radiotrigger";

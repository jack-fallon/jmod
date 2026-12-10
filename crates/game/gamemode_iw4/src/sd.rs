//! Search and Destroy, from MW2's `maps/mp/gametypes/sd.gsc` defaults.

pub const GAMETYPE_TOKEN: &str = "sd";

pub const DISPLAY_NAME: &str = "SEARCH AND DESTROY";

pub const WIN_LIMIT: u32 = 4;

/// `scr_sd_roundswitch`: sides swap every third round.
pub const ROUND_SWITCH: u32 = 3;

pub const TIME_LIMIT_MS: u32 = 150_000;

pub const PLANT_MS: u32 = 5_000;

pub const DEFUSE_MS: u32 = 5_000;

pub const BOMB_FUSE_MS: u32 = 45_000;

/// `bombPlanted` waits three seconds after the blast before the round ends.
pub const EXPLODE_END_DELAY_MS: u32 = 3_000;

/// `bombDefused` waits a second and a half.
pub const DEFUSE_END_DELAY_MS: u32 = 1_500;

pub const ROUND_END_MS: u32 = 4_000;

pub const SPAWN_ATTACKER: &str = "mp_sd_spawn_attacker";

pub const SPAWN_DEFENDER: &str = "mp_sd_spawn_defender";

pub const BOMB_PICKUP_TRIGGER: &str = "sd_bomb_pickup_trig";

pub const BOMB_VISUAL: &str = "sd_bomb";

pub const BOMB_MODEL: &str = "prop_suitcase_bomb";

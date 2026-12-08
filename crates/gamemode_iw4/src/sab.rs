//! Sabotage, from MW2's `maps/mp/gametypes/sab.gsc` defaults.

pub const GAMETYPE_TOKEN: &str = "sab";

pub const DISPLAY_NAME: &str = "SABOTAGE";

pub const TIME_LIMIT_MS: u32 = 600_000;

pub const PLANT_MS: u32 = 5_000;

pub const DEFUSE_MS: u32 = 5_000;

pub const BOMB_FUSE_MS: u32 = 45_000;

/// `autoResetTime`: a dropped bomb nobody picks up goes home after a minute.
pub const BOMB_RESET_MS: u32 = 60_000;

/// `overtimeThread` stops spawning five seconds into overtime.
pub const OVERTIME_SPAWN_GRACE_MS: u32 = 5_000;

pub const EXPLODE_END_DELAY_MS: u32 = 3_000;

pub const SPAWN_ALLIES: &str = "mp_sab_spawn_allies";

pub const SPAWN_AXIS: &str = "mp_sab_spawn_axis";

pub const START_SPAWN_ALLIES: &str = "mp_sab_spawn_allies_start";

pub const START_SPAWN_AXIS: &str = "mp_sab_spawn_axis_start";

pub const BOMB_PICKUP_TRIGGER: &str = "sab_bomb_pickup_trig";

pub const BOMB_VISUAL: &str = "sab_bomb";

/// The allies' own site, which the axis plant at.
pub const SITE_ALLIES: &str = "sab_bomb_allies";

pub const SITE_AXIS: &str = "sab_bomb_axis";

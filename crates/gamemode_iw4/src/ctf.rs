//! Capture the Flag, after MW2's `maps/mp/gametypes/ctf.gsc`.
//!
//! The source runs short rounds with a halftime switch; this port plays one
//! ten-minute match to three captures with fixed bases.

pub const GAMETYPE_TOKEN: &str = "ctf";

pub const DISPLAY_NAME: &str = "CAPTURE THE FLAG";

pub const SCORE_LIMIT: i32 = 3;

pub const TIME_LIMIT_MS: u32 = 600_000;

/// `scr_ctf_returntime`.
pub const RETURN_MS: u32 = 30_000;

pub const SPAWN_ALLIES: &str = "mp_ctf_spawn_allies";

pub const SPAWN_AXIS: &str = "mp_ctf_spawn_axis";

pub const START_SPAWN_ALLIES: &str = "mp_ctf_spawn_allies_start";

pub const START_SPAWN_AXIS: &str = "mp_ctf_spawn_axis_start";

/// `ctf_trig_<team>` carries `ctf_flag_<team>`; `ctf_zone_<team>` is the base.
pub fn flag_trigger(axis: bool) -> &'static str {
    if axis {
        "ctf_trig_axis"
    } else {
        "ctf_trig_allies"
    }
}

pub fn flag_visual(axis: bool) -> &'static str {
    if axis {
        "ctf_flag_axis"
    } else {
        "ctf_flag_allies"
    }
}

pub fn capture_zone(axis: bool) -> &'static str {
    if axis {
        "ctf_zone_axis"
    } else {
        "ctf_zone_allies"
    }
}

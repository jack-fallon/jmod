//! Boards over a hole, and what the map does when they give way.

use super::*;

/// What a map's own pieces wait for, a bit each in `ZombiesView::cues`.
pub const PROP_CUES: [&str; 31] = [
    "bda",
    "bdb",
    "bdc",
    "cw_fall",
    "fxanim_dragon_a_start",
    "fxanim_dragon_b_start",
    "fxanim_rock_slide_start",
    "maze_fountain_start",
    "sloth_fountain_start",
    "fxanim_dryer_start",
    "fxanim_west_pulley_down_start",
    "fxanim_west_pulley_up_start",
    "fxanim_east_pulley_down_start",
    "fxanim_east_pulley_up_start",
    "trap_fan_start",
    "trap_fan_run",
    "fxanim_dryer_idle_start",
    "fxanim_dryer_end_start",
    "packasplat_start",
    super::bus::DOORS_CUE,
    super::bus::HATCH_CUE,
    super::bus::DINER_CUE,
    "portal_way_1",
    "portal_way_2",
    "portal_way_3",
    "portal_way_4",
    "portal_back_1",
    "portal_back_2",
    "portal_back_3",
    "portal_back_4",
    super::cards::OPEN_CUE,
];

/// Lets the map's pieces that wait for `name` begin.
pub(super) fn cue(z: &mut Zombies, name: &str) {
    if let Some(bit) = PROP_CUES.iter().position(|cue| *cue == name) {
        z.view.cues |= 1 << bit;
    }
}

/// Gives `name` or takes it back.
pub(super) fn set_cue(z: &mut Zombies, name: &str, given: bool) {
    if let Some(bit) = PROP_CUES.iter().position(|cue| *cue == name) {
        z.view.cues = z.view.cues & !(1 << bit) | u32::from(given) << bit;
    }
}

pub(super) fn is_given(view: &ZombiesView, name: &str) -> bool {
    let bit = PROP_CUES.iter().position(|cue| *cue == name);
    bit.is_some_and(|bit| view.cues >> bit & 1 != 0)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let floors = &map.second.floors;
    z.host.broken.resize(floors.len(), false);
    let players: Vec<[f32; 3]> = z
        .view
        .players
        .iter()
        .filter_map(|p| Some(world.player(p.id)?.origin))
        .collect();
    for (i, floor) in floors.iter().enumerate() {
        if z.host.broken[i] || !players.iter().any(|at| floor.over.holds(*at)) {
            continue;
        }
        z.host.broken[i] = true;
        diag::info!(Sim, "zombies: the boards give way ({})", floor.cue);
        for piece in &floor.pieces {
            solid(world, piece, false);
            place(world, piece, sunk(piece), piece.angles);
        }
        cue(z, &floor.cue);
        let at = floor.over.brush.origin;
        play(world, tick, "zmb_floor_collapse", 2046, at);
        z.host.recheck_doors_ms = Some(now + 100);
    }
}

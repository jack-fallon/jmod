//! Mob of the Dead's traps: the fan in the warden's corridor, the acid over
//! the cafeteria, and the guns on the tower by the docks.

use super::*;

/// The fan runs up before it runs, and kills from then on.
const FAN_STARTS_MS: i32 = 2_000;
/// The guns look over the docks this often.
const SHOT_MS: i32 = 750;
const GRENADE_MS: i32 = 1_500;
const GRENADE_REACH: f32 = 128.0;
/// How far the panel over the tower's box slides.
const PANEL: f32 = 40.0;
pub(super) const TOWER_BOX: &str = "tower_trap_upgraded";

pub(super) fn is_mine(kind: TrapKind) -> bool {
    matches!(kind, TrapKind::Fan | TrapKind::Acid | TrapKind::Tower)
}

fn running(z: &Zombies, kind: TrapKind) -> bool {
    let traps = z.map.traps.iter().zip(&z.host.traps);
    traps
        .into_iter()
        .any(|(t, (until, _))| t.kind == kind && z.host.now_ms < *until)
}

/// The tower's box is behind its panel until the guns are at work.
pub(super) fn panel_open(z: &Zombies) -> bool {
    running(z, TrapKind::Tower)
}

fn uncue(z: &mut Zombies, name: &str) {
    if let Some(bit) = PROP_CUES.iter().position(|cue| *cue == name) {
        z.view.cues &= !(1 << bit);
    }
}

fn light(world: &mut FrameWorld, trap: &crate::zombies_map::Trap, ready: bool) {
    for (i, lamps) in trap.lights.iter().enumerate() {
        for lamp in lamps {
            let at = if ready == (i == 1) {
                lamp.origin
            } else {
                sunk(lamp)
            };
            place(world, lamp, at, lamp.angles);
        }
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &Zombies) {
    for trap in z.map.traps.iter().filter(|t| is_mine(t.kind)) {
        light(world, trap, true);
    }
}

fn slide_panel(world: &mut FrameWorld, trap: &crate::zombies_map::Trap, open: bool) {
    for panel in &trap.blades {
        let mut at = panel.origin;
        at[1] -= if open { PANEL } else { 0.0 };
        place(world, panel, at, panel.angles);
        solid(world, panel, !open);
    }
}

pub(super) fn start(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize) {
    let map = Arc::clone(&z.map);
    let trap = &map.traps[i];
    light(world, trap, false);
    match trap.kind {
        TrapKind::Fan => {
            floors::cue(z, "trap_fan_start");
            play(world, tick, "zmb_trap_fan_start", 2046, trap.origin);
        }
        TrapKind::Acid => {
            play(world, tick, "zmb_trap_acid_start", 2046, trap.origin);
        }
        _ => {
            slide_panel(world, trap, true);
            if let Some(at) = trap.flames.first() {
                play(world, tick, "zmb_trap_tower_start", 2046, *at);
            }
        }
    }
}

/// Once each has run its time, and once it can be bought again.
pub(super) fn stop(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize) {
    let map = Arc::clone(&z.map);
    let trap = &map.traps[i];
    let end = match trap.kind {
        TrapKind::Fan => "zmb_trap_fan_end",
        TrapKind::Acid => "zmb_trap_acid_end",
        _ => "zmb_trap_tower_end",
    };
    play(world, tick, end, 2046, trap.origin);
    if trap.kind == TrapKind::Fan {
        uncue(z, "trap_fan_start");
        uncue(z, "trap_fan_run");
    }
    if trap.kind == TrapKind::Tower {
        slide_panel(world, trap, false);
        afterlife::darken(world, z, TOWER_BOX);
    }
}

pub(super) fn ready(world: &mut FrameWorld, tick: Tick, z: &Zombies, i: usize) {
    let map = Arc::clone(&z.map);
    light(world, &map.traps[i], true);
    let at = map.traps[i].uses.first().copied();
    play(
        world,
        tick,
        "zmb_trap_available",
        2046,
        at.unwrap_or(map.traps[i].origin),
    );
}

/// What trap `i` does this tick, `left` before it stops.
pub(super) fn run(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    i: usize,
    left: i32,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let trap = &map.traps[i];
    let mut fell = 0;
    let gone = trap.lasts_ms - left;
    let hums = |every: i32| gone % every < crate::MATCH_TICK_MS as i32;
    let people = world.players_on_foot();
    let inside = |at: &[f32; 3]| trap.holds([at[0], at[1], at[2] + 10.0]);
    match trap.kind {
        TrapKind::Fan => {
            if gone < FAN_STARTS_MS {
                return;
            }
            floors::cue(z, "trap_fan_run");
            if hums(1_000) {
                play(world, tick, "zmb_trap_fan_loop", 2046, trap.origin);
            }
            fell += crate::creatures::kill_where(world, tick, now, |c| trap.holds(c.origin));
            for (id, _) in people.iter().filter(|(_, at)| inside(at)) {
                // Half a second apart for who has the health to live.
                if hums(500) || !z.has(*id, ZombiePerk::Juggernog) {
                    let hurts = if z.has(*id, ZombiePerk::Juggernog) {
                        50
                    } else {
                        250
                    };
                    crate::map_pieces::burn(world, tick, *id, hurts);
                }
            }
        }
        TrapKind::Acid => {
            // Each shower lasts a little longer than this.
            if hums(2_500) {
                for at in &trap.flames {
                    effect(
                        world,
                        tick,
                        "maps/zombie_alcatraz/fx_alcatraz_acid_spray",
                        *at,
                    );
                }
            }
            if hums(1_000) {
                play(world, tick, "zmb_trap_acid_loop", 2046, trap.origin);
            }
            // Each lasts up to two seconds under it.
            let luck = world.combat_rng_mut().next_index(100) as u32;
            fell += crate::creatures::kill_where(world, tick, now, |c| {
                trap.holds(c.origin) && (luck + c.id * 37) % 100 < 5
            });
            if hums(1_000) {
                for (id, _) in people.iter().filter(|(_, at)| inside(at)) {
                    let most = if z.has(*id, ZombiePerk::Juggernog) {
                        250
                    } else {
                        100
                    };
                    crate::map_pieces::burn(world, tick, *id, most / 2);
                }
            }
        }
        _ => {
            if hums(1_000)
                && let Some(at) = trap.flames.first()
            {
                play(world, tick, "zmb_trap_tower_loop", 2046, *at);
            }
            let better = afterlife::is_lit(z, TOWER_BOX);
            if !hums(if better { GRENADE_MS } else { SHOT_MS }) {
                return;
            }
            let seen: Vec<(u32, [f32; 3])> = crate::creatures::standing(world)
                .into_iter()
                .filter(|(_, at)| trap.holds(*at))
                .collect();
            if seen.is_empty() {
                return;
            }
            let pick = world.combat_rng_mut().next_index(seen.len());
            let (mark, at) = seen[pick];
            if let Some(from) = trap.flames.first() {
                let shot = if better {
                    "wpn_dsr50_fire_npc_pap"
                } else {
                    "wpn_dsr50_fire_npc"
                };
                play(world, tick, shot, 2046, *from);
            }
            if better {
                let spot = [at[0], at[1], at[2] + 30.0];
                effect(world, tick, "explosions/fx_default_explosion", spot);
                play(world, tick, "wpn_grenade_explode", 2046, spot);
            }
            fell += crate::creatures::kill_where(world, tick, now, |c| {
                let d = flat(c.origin, at);
                c.id == mark || (better && d < GRENADE_REACH && (c.origin[2] - at[2]).abs() < 80.0)
            });
        }
    }
    if fell > 0 {
        diag::info!(Sim, "zombies: {:?} trap kills {fell}", trap.kind);
    }
}

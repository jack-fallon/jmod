//! The host's cheats, under the names jmod gives them: flying, ammo, recoil,
//! physics and the game speed act on the match itself; points, perks,
//! power-ups, rounds and guns call the zombies script beside the map's own
//! (`assets/src/zombies_menu.gsc.txt`).
//!
//! They need cheats, which every match this player hosts has. Each match
//! starts with all of them off.

use bevy::prelude::*;
use game_api::movement::MoveCheats;

use crate::{ConsoleCommand, ConsoleLine, ConsoleRegistry, ConsoleSettings, ConsoleState};

pub(crate) const GRAVITY: f32 = 800.0;
pub(crate) const SPEED: f32 = 190.0;
pub(crate) const JUMP: f32 = 39.0;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cheats {
    pub(crate) noclip: bool,
    pub(crate) infinite_ammo: bool,
    pub(crate) rapid_fire: bool,
    pub(crate) no_spread: bool,
    pub(crate) no_recoil: bool,
    pub(crate) one_shot: bool,
    pub(crate) ignored: bool,
    /// `None` is the match's own (its scripts may set it).
    pub(crate) gravity: Option<f32>,
    pub(crate) speed: Option<f32>,
    pub(crate) jump: Option<f32>,
}

impl Default for Cheats {
    fn default() -> Self {
        Self {
            noclip: false,
            infinite_ammo: false,
            rapid_fire: false,
            no_spread: false,
            no_recoil: false,
            one_shot: false,
            ignored: false,
            gravity: None,
            speed: None,
            jump: None,
        }
    }
}

const COMMANDS: [(&str, &str); 26] = [
    (
        "noclip",
        "noclip [0|1] — fly through everything; jump rises (also `ufo`)",
    ),
    ("infammo", "infammo [0|1] — shots and grenades use no ammo"),
    (
        "rapidfire",
        "rapidfire [0|1] — guns fire three times faster",
    ),
    (
        "nospread",
        "nospread [0|1] — bullets go where the gun points",
    ),
    ("norecoil", "norecoil [0|1] — shots do not kick the view"),
    ("oneshot", "oneshot [0|1] — every hit kills a zombie"),
    ("notarget", "notarget [0|1] — zombies ignore you"),
    ("g_gravity", "g_gravity <0..2000> — gravity (800)"),
    ("g_speed", "g_speed <40..700> — walking speed (190)"),
    (
        "jump_height",
        "jump_height <0..1000> — how high a jump goes (39)",
    ),
    (
        "physics_reset",
        "physics_reset — gravity, speed and jump back to the game's",
    ),
    (
        "timescale",
        "timescale <0..4> — the match's speed (0 freezes it)",
    ),
    (
        "points",
        "points <amount> — give (or, below 0, take) points",
    ),
    ("power", "power — turn the power on"),
    (
        "opendoors",
        "opendoors — open every door and clear all debris",
    ),
    ("round", "round <n | +n> — go to a round"),
    ("killzombies", "killzombies — kill every zombie on the map"),
    (
        "perk",
        "perk <all|jug|speed|doubletap|revive|stamin|phd|deadshot|mulekick>",
    ),
    (
        "powerup",
        "powerup <max|nuke|insta|double|carpenter|firesale|deathmachine|perk> — drop one in front of you",
    ),
    ("gun", "gun <weapon_zm> — a gun as the box would give it"),
    ("pap", "pap — Pack-a-Punch the gun in your hands"),
    ("maxammo", "maxammo — fill every gun's ammo"),
    ("reviveme", "reviveme — get up when down"),
    (
        "modmenu",
        "modmenu [open|close|up|down|left|right|select|back|prevtab|nexttab|<tab>] — the N menu (also `trickmenu`)",
    ),
    (
        "tapkey",
        "tapkey <n|q|e|up|down|left|right|enter|backspace> — tap that key (debug)",
    ),
    (
        "env",
        "env [reset|save|load|time <0-24|off>|cycle <minutes|off>|weather <clear|rain|storm|snow|blizzard|fog|ash> [0..1]|intensity|wind|fog <distance|off>|brightness|contrast|saturation] — time of day, weather and colours; alone opens the menu's WORLD tab",
    ),
];

pub(crate) fn register(registry: &mut ConsoleRegistry) {
    for (name, usage) in COMMANDS {
        if registry.resolve(name).is_some() {
            continue;
        }
        let spec = crate::CommandSpec::new(name).usage(usage);
        registry.register(match name {
            "noclip" => spec.alias("ufo"),
            "modmenu" => spec.alias("trickmenu"),
            _ => spec,
        });
    }
}

/// (what is typed, the game's name, the menu's label).
pub(crate) const PERKS: [(&str, &str, &str); 8] = [
    ("jug", "specialty_armorvest", "Juggernog"),
    ("speed", "specialty_fastreload", "Speed Cola"),
    ("doubletap", "specialty_rof", "Double Tap"),
    ("revive", "specialty_quickrevive", "Quick Revive"),
    ("stamin", "specialty_longersprint", "Stamin-Up"),
    ("phd", "specialty_flakjacket", "PhD Flopper"),
    ("deadshot", "specialty_deadshot", "Deadshot Daiquiri"),
    ("mulekick", "specialty_additionalprimaryweapon", "Mule Kick"),
];

pub(crate) const POWERUPS: [(&str, &str, &str); 8] = [
    ("max", "full_ammo", "Max Ammo"),
    ("nuke", "nuke", "Nuke"),
    ("insta", "insta_kill", "Insta-Kill"),
    ("double", "double_points", "Double Points"),
    ("carpenter", "carpenter", "Carpenter"),
    ("firesale", "fire_sale", "Fire Sale"),
    ("deathmachine", "minigun", "Death Machine"),
    ("perk", "free_perk", "Random Perk Bottle"),
];

fn named(list: &[(&str, &'static str, &str)], text: &str) -> Option<&'static str> {
    list.iter()
        .find(|(short, name, _)| {
            short.eq_ignore_ascii_case(text) || name.eq_ignore_ascii_case(text)
        })
        .map(|(_, name, _)| *name)
}

fn switch(args: &[String], now: bool) -> Result<bool, ()> {
    match args.first().map(String::as_str) {
        None | Some("toggle") => Ok(!now),
        Some("1" | "on") => Ok(true),
        Some("0" | "off") => Ok(false),
        Some(_) => Err(()),
    }
}

fn number(args: &[String], min: f32, max: f32) -> Option<f32> {
    args.first()?
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(min, max))
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Runs a function of the zombies script on the local player.
fn script(
    world: &mut sim::SimWorld,
    client: sim::ClientId,
    function: &str,
    args: &[String],
) -> Result<(), String> {
    world
        .start_script(
            &format!("{}::{function}", asset_core::ZOMBIES_MENU_SCRIPT),
            &format!("player{}", client.0),
            args,
        )
        .map_err(|error| {
            diag::warn!(Console, "cheats: {function}: {error}");
            "this needs a zombies match".to_owned()
        })
}

fn run(
    cmd: &ConsoleCommand,
    cheats: &mut Cheats,
    speed: &mut net::HostTimeScale,
    world: &mut sim::SimWorld,
    client: sim::ClientId,
) -> Option<Result<String, String>> {
    let usage = || {
        COMMANDS
            .iter()
            .find(|(name, _)| *name == cmd.name)
            .map_or_else(String::new, |(_, usage)| format!("usage: {usage}"))
    };
    let args = &cmd.args;
    let int = |v: bool| vec![i32::from(v).to_string()];
    let mut flag = |field: fn(&mut Cheats) -> &mut bool, label: &str| {
        let slot = field(cheats);
        match switch(args, *slot) {
            Ok(on) => {
                *slot = on;
                Ok((on, format!("{label} {}", on_off(on))))
            }
            Err(()) => Err(usage()),
        }
    };
    Some(match cmd.name.as_str() {
        "noclip" | "ufo" => flag(|c| &mut c.noclip, "noclip").map(|(on, msg)| {
            let _ = script(world, client, "flying", &int(on));
            msg
        }),
        "infammo" => flag(|c| &mut c.infinite_ammo, "infinite ammo").map(|(_, msg)| msg),
        "rapidfire" => flag(|c| &mut c.rapid_fire, "rapid fire").map(|(_, msg)| msg),
        "nospread" => flag(|c| &mut c.no_spread, "no spread").map(|(_, msg)| msg),
        "norecoil" => flag(|c| &mut c.no_recoil, "no recoil").map(|(_, msg)| msg),
        "oneshot" => flag(|c| &mut c.one_shot, "one-shot kills")
            .and_then(|(on, msg)| script(world, client, "one_shot", &int(on)).map(|()| msg)),
        "notarget" => flag(|c| &mut c.ignored, "zombies ignore you:")
            .and_then(|(on, msg)| script(world, client, "ignore_me", &int(on)).map(|()| msg)),
        "g_gravity" => number(args, 0.0, 2000.0).ok_or_else(usage).map(|v| {
            cheats.gravity = Some(v);
            format!("gravity {v}")
        }),
        "g_speed" => number(args, 40.0, 700.0).ok_or_else(usage).map(|v| {
            cheats.speed = Some(v);
            format!("walking speed {v}")
        }),
        "jump_height" => number(args, 0.0, 1000.0).ok_or_else(usage).map(|v| {
            cheats.jump = Some(v);
            format!("jump height {v}")
        }),
        "physics_reset" => {
            // Handed to the match once more at the game's own numbers.
            world.set_host_dvar("bg_gravity", &GRAVITY.to_string());
            world.set_host_dvar("g_speed", &SPEED.to_string());
            (cheats.gravity, cheats.speed, cheats.jump) = (None, None, None);
            Ok("gravity, speed and jump are the game's own".into())
        }
        "timescale" => match number(args, 0.0, 4.0) {
            Some(v) => {
                speed.0 = v;
                Ok(format!("timescale {v}"))
            }
            None => Err(format!("timescale is {} — {}", speed.0, usage())),
        },
        "points" => match args.first().and_then(|v| v.parse::<i32>().ok()) {
            Some(n) => {
                let n = n.clamp(-1_000_000, 1_000_000);
                script(world, client, "points", &[n.to_string()]).map(|()| format!("points {n:+}"))
            }
            None => Err(usage()),
        },
        "power" => script(world, client, "power", &[]).map(|()| "power on".into()),
        "opendoors" => {
            script(world, client, "open_doors", &[]).map(|()| "opening every door".into())
        }
        "killzombies" => {
            script(world, client, "kill_zombies", &[]).map(|()| "zombies killed".into())
        }
        "round" => match args.first().map(String::as_str) {
            Some(text) => match (
                text.strip_prefix('+'),
                text.trim_start_matches('+').parse::<i32>(),
            ) {
                (Some(_), Ok(n)) if (1..=100).contains(&n) => {
                    script(world, client, "skip_rounds", &[n.to_string()])
                        .map(|()| format!("{n} rounds on"))
                }
                (None, Ok(n)) if (1..=255).contains(&n) => {
                    script(world, client, "go_to_round", &[n.to_string()])
                        .map(|()| format!("going to round {n}"))
                }
                _ => Err(usage()),
            },
            None => Err(usage()),
        },
        "perk" => match args.first().map(String::as_str) {
            Some("all") => script(world, client, "all_perks", &[]).map(|()| "every perk".into()),
            Some(text) => match named(&PERKS, text) {
                Some(name) => script(world, client, "perk", &[name.to_owned()])
                    .map(|()| format!("perk {text}")),
                None => Err(usage()),
            },
            None => Err(usage()),
        },
        "powerup" => match args.first().and_then(|text| named(&POWERUPS, text)) {
            Some(name) => script(world, client, "powerup", &[name.to_owned()])
                .map(|()| format!("power-up {name}")),
            None => Err(usage()),
        },
        "gun" => match args.first() {
            Some(name) => script(world, client, "gun", &[name.to_ascii_lowercase()])
                .map(|()| format!("gun {name}")),
            None => Err(usage()),
        },
        "pap" => script(world, client, "pack_a_punch", &[]).map(|()| "Pack-a-Punch".into()),
        "maxammo" => script(world, client, "max_ammo", &[]).map(|()| "ammo filled".into()),
        "reviveme" => script(world, client, "revive", &[]).map(|()| "revive".into()),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn route(
    mut events: MessageReader<ConsoleCommand>,
    mut lives: MessageReader<frame::LifeStarted>,
    mut cheats: ResMut<Cheats>,
    mut speed: ResMut<net::HostTimeScale>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
) {
    let respawned = lives.read().any(|life| life.client == local.0.0);
    let ours = |name: &str| {
        !matches!(name, "env" | "modmenu" | "trickmenu" | "tapkey")
            && (matches!(name, "ufo") || COMMANDS.iter().any(|(own, _)| *own == name))
    };
    for cmd in events.read().filter(|cmd| ours(&cmd.name)) {
        let msg = match authority.as_deref_mut() {
            Some(world) if world.0.cheats_enabled() => {
                match run(cmd, &mut cheats, &mut speed, &mut world.0, local.0) {
                    Some(Ok(msg)) => msg,
                    Some(Err(msg)) => format!("{}: {msg}", cmd.name),
                    None => continue,
                }
            }
            Some(_) => format!("{}: cheats are off", cmd.name),
            None => format!("{}: only in a match you host", cmd.name),
        };
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, settings.log_capacity);
    }

    let Some(world) = authority.as_deref_mut().filter(|w| w.0.cheats_enabled()) else {
        return;
    };
    if respawned {
        for (on, function) in [
            (cheats.noclip, "flying"),
            (cheats.one_shot, "one_shot"),
            (cheats.ignored, "ignore_me"),
        ] {
            if on {
                let _ = script(&mut world.0, local.0, function, &["1".to_owned()]);
            }
        }
    }
    // The scripts set these too (at the start and as a map asks): the host's
    // choice goes back over theirs.
    world.0.set_noclip(local.0, cheats.noclip);
    if let Some(v) = cheats.gravity {
        world.0.set_host_dvar("bg_gravity", &v.to_string());
    }
    if let Some(v) = cheats.speed {
        world.0.set_host_dvar("g_speed", &(v as i32).to_string());
    }
    world.0.set_move_cheats(&MoveCheats {
        infinite_ammo: cheats.infinite_ammo,
        rapid_fire: cheats.rapid_fire,
        no_spread: cheats.no_spread,
        no_recoil: cheats.no_recoil,
        jump_height: cheats.jump,
    });
}

/// A match is over: the next starts as the game has it.
pub(crate) fn reset(mut cheats: ResMut<Cheats>, mut speed: ResMut<net::HostTimeScale>) {
    *cheats = Cheats::default();
    *speed = net::HostTimeScale::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn switches_toggle_and_take_a_value() {
        assert_eq!(switch(&args(""), false), Ok(true));
        assert_eq!(switch(&args(""), true), Ok(false));
        assert_eq!(switch(&args("1"), true), Ok(true));
        assert_eq!(switch(&args("off"), true), Ok(false));
        assert_eq!(switch(&args("maybe"), true), Err(()));
    }

    #[test]
    fn numbers_are_held_to_their_range() {
        assert_eq!(number(&args("9000"), 0.0, 2000.0), Some(2000.0));
        assert_eq!(number(&args("nan"), 0.0, 2000.0), None);
        assert_eq!(number(&args(""), 0.0, 2000.0), None);
    }

    #[test]
    fn perks_and_powerups_go_by_either_name() {
        assert_eq!(named(&PERKS, "Jug"), Some("specialty_armorvest"));
        assert_eq!(named(&POWERUPS, "full_ammo"), Some("full_ammo"));
        assert_eq!(named(&POWERUPS, "zombie_blood"), None);
    }
}

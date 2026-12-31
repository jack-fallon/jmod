use bevy::prelude::*;
use net::{
    ClientActionInbox, LocalPresentClient, LookState, PresentedSnapshot, look_angles_from_degrees,
};
use sim::{Cheat, ClientAction, ClientLifecycle, MatchPhase, SpawnPick};
use ui::UiLayer;

use crate::feature_dispatch::DebugPosOverlay;
use crate::{
    ConsoleCommand, ConsoleDispatch, ConsoleLine, ConsoleRegistry, ConsoleSettings, ConsoleState,
    plugin::WaitMovePose,
};

#[derive(Component)]
pub(crate) struct ShowposHud;
#[derive(Component)]
pub(crate) struct SkateHud;
/// Faith Runner's controls line, beside the Skate one in the top bar.
#[derive(Component)]
pub(crate) struct FaithHud;
/// The move Faith just made ("WALLRUN"), large and fading.
#[derive(Component)]
pub(crate) struct FaithFlash;
pub(crate) fn spawn_showpos_hud(commands: &mut Commands, font: Handle<Font>) {
    // Top centre: the bottom corners hold the score and ammo, the top
    // corners the minimap and frame counter.
    commands
        .spawn((
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(19000),
        ))
        .with_children(|bar| {
            bar.spawn((
                SkateHud,
                UiLayer::Overlay,
                Visibility::Hidden,
                Node {
                    padding: UiRect::all(px(8)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.7)),
                Text::new(""),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
            bar.spawn((
                FaithHud,
                UiLayer::Overlay,
                Visibility::Hidden,
                Node {
                    padding: UiRect::all(px(8)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.7)),
                Text::new(""),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
    commands
        .spawn((
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                top: percent(28),
                left: px(0),
                right: px(0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(19000),
        ))
        .with_children(|row| {
            row.spawn((
                SsxCallout,
                UiLayer::Overlay,
                Visibility::Hidden,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|col| {
                col.spawn((
                    SsxTrickText,
                    Text::new(""),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(34.),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.82, 0.25)),
                    TextShadow::default(),
                ));
                col.spawn((
                    SsxLandedText,
                    Text::new(""),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(40.),
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                    TextColor(Color::WHITE),
                    TextShadow::default(),
                ));
            });
            row.spawn((
                FaithFlash,
                UiLayer::Overlay,
                Visibility::Hidden,
                Text::new(""),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(30.),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    commands.spawn((
        ShowposHud,
        UiLayer::Overlay,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            top: px(12),
            padding: UiRect::all(px(6)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.72)),
        GlobalZIndex(19_000),
        Text::new(""),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::srgb(0.95, 0.85, 0.40)),
    ));
}

pub(crate) fn register_debug_move_commands(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("faith").usage("faith [on|off|status|third] - Faith Runner, Mirror's Edge movement (bare toggles; also in the spawn and mod menus)"));
    registry.register(crate::CommandSpec::new("swing").usage("swing [on|off] - web swinging: Faith Runner with webs (hold right mouse, E or the right trigger), third person, falls never lethal"));
    registry.register(crate::CommandSpec::new("portalgun").usage("portalgun [on|off|clear|status|fire 0|1] - the portal gun: left click blue, right click orange, walk through one to come out of the other"));
    registry.register(crate::CommandSpec::new("vehicle").usage(
        "vehicle [in|out|status|list|handling <handling.cfg name|auto>] - get in the nearest Sandbox vehicle (any vehicle_* prop) or out; the Use key does the same. handling: the next car entered drives as that Vice City car",
    ));
    registry.register(crate::CommandSpec::new("vehicle_key").usage(
        "vehicle_key <forward|back|left|right|brake> <1|0> | off - hold a driving key for scripts",
    ));
    registry.register(crate::CommandSpec::new("ssx").usage(
        "ssx [on|off|status|play [race1|race2]|debug] - SSX snowboarding (play: the main menu's SSX course, or one of MW2's snowmobile races): SSX (2012)'s rider physics on this map (needs your SSX files, JMOD_SSX_DISC; bare toggles)",
    ));
    registry.register(crate::CommandSpec::new("ssx_key").usage(
        "ssx_key <tuck|brake|left|right|jump|boost|grind|grab_up|grab_down|grab_left|grab_right> <1|0> | off - hold an SSX key for scripts",
    ));
    registry.register(crate::CommandSpec::new("faith_key").usage("faith_key <jump|crouch|turn|melee|forward|back|left|right> <1|0> | off - hold a Faith Runner key for scripts"));
    registry.register(crate::CommandSpec::new("skate").usage("skate [on|off|status] - local Skate gameplay (bare toggles; also in the spawn and mod menus)"));
    registry.register(crate::CommandSpec::new("blocking").usage("blocking - what stops you walking where you look: the map's clip and each entity brush in the way"));
    registry.register(crate::CommandSpec::new("skate_pad").usage("skate_pad <buttons hex> [lx ly rx ry] | off - hold a Skate pad state (A=1000 push, sticks -32767..32767)"));
    if registry.resolve("showpos").is_none() {
        registry.register(
            crate::CommandSpec::new("showpos")
                .alias("debug_pos")
                .usage("showpos [on|off] — origin overlay (bare also prints once)"),
        );
    }
    if registry.resolve("move").is_none() {
        registry.register(
            crate::CommandSpec::new("move")
                .alias("tp")
                .usage("move <x> <y> <z> [yaw] [pitch] — write player origin (needs cheats)"),
        );
    }
    if registry.resolve("changeteam").is_none() {
        registry.register(crate::CommandSpec::new("changeteam").usage(
            "changeteam — the in-game menu's Change Team: switch to the other team (team modes)",
        ));
    }
    if registry.resolve("kill").is_none() {
        registry
            .register(crate::CommandSpec::new("kill").usage(
                "kill — ForceDeath the local player (needs cheats; invented, not COMMANDS)",
            ));
    }
    if registry.resolve("force_spawn").is_none() {
        registry.register(crate::CommandSpec::new("force_spawn").usage(
            "force_spawn [random <seed> | at <x> <y> <z> [yaw]] — respawn from any state through spawn resolution (needs cheats)",
        ));
    }
    if registry.resolve("damage").is_none() {
        registry.register(
            crate::CommandSpec::new("damage").usage(
                "damage [amount] — subtract Alive health (default 40; needs cheats; invented)",
            ),
        );
    }
    for (name, usage) in [
        (
            "god",
            "god [on|off] — take no damage (needs cheats; toggles when bare)",
        ),
        (
            "noclip",
            "noclip [on|off] — fly through walls; jump rises, sprint is faster (needs cheats)",
        ),
        (
            "infammo",
            "infammo [on|off] — keep the held weapon's clip and stock full (needs cheats)",
        ),
        (
            "dropweapon",
            "dropweapon — throw the held primary as a pickup (needs cheats)",
        ),
        (
            "rapidfire",
            "rapidfire [on|off] — fire three times faster (needs cheats)",
        ),
        (
            "nospread",
            "nospread [on|off] — every shot goes dead centre (needs cheats)",
        ),
        ("norecoil", "norecoil [on|off] — no view kick when firing"),
        (
            "outfits",
            "outfits report | list [words] | set <class> <allies|axis|ffa> <words|default> | show [class] | preview <words> [yaw...] — class appearances; preview writes a turntable PNG",
        ),
        (
            "eb",
            "eb [on|off] — explosive bullets: kills enemies near where a shot lands (trickshot; needs cheats)",
        ),
        (
            "eb_strength",
            "eb_strength <1-5> — explosive bullets' reach: 1 barely any help, 5 as the aimbot (needs cheats)",
        ),
        (
            "aimbot",
            "aimbot [on|off] — every shot kills the enemy nearest the crosshair (trickshot; needs cheats)",
        ),
        (
            "oneshot",
            "oneshot [on|off] — any sniper hit kills, no hitmarkers (trickshot; needs cheats)",
        ),
        (
            "r_renderscale",
            "r_renderscale <0.4..1> — draw the scene at this fraction of the window and scale it up",
        ),
        (
            "g_gravity",
            "g_gravity [n] — match gravity (default 800; needs cheats)",
        ),
        (
            "g_speed",
            "g_speed [n] — match move speed (default 190; needs cheats)",
        ),
        (
            "jump_height",
            "jump_height [n] — match jump height (default 39; needs cheats)",
        ),
        (
            "noclip_speed",
            "noclip_speed [n] — noclip units/s, sprint doubles (default 400; needs cheats)",
        ),
        (
            "physics_reset",
            "physics_reset — restore retail gravity, speed, jump and movement",
        ),
        (
            "grapple",
            "grapple [on|off] — Just Cause style grappling hook (Q / mouse 4: fire, again to let go) and parachute (jump while falling; crouch cuts it away) for everyone (needs cheats)",
        ),
        (
            "heightmap",
            "heightmap [step] — log the map's bounds and roof heights over a grid (layout aid)",
        ),
        (
            "gear_key",
            "gear_key grapple <1|0> — hold the grapple key for scripts",
        ),
        (
            "movestyle",
            "movestyle [mw2|pilot|kz|bhop] — how everyone moves: MW2, Titanfall pilot (double jump, wall run, slide), CS/KZ, CS auto-bhop (needs cheats)",
        ),
        (
            "savepos",
            "savepos [1-3] — remember where you stand in a slot (trickshot tools)",
        ),
        (
            "loadpos",
            "loadpos [1-3] — teleport back to a saved spot (needs cheats)",
        ),
        ("bottome", "bottome — bring every bot in front of you"),
        (
            "botcrosshair",
            "botcrosshair — move every bot to where you aim (trickshot tools; needs cheats)",
        ),
        (
            "givelast",
            "givelast — one kill from the score limit, FFA or TDM (needs cheats)",
        ),
        (
            "editor",
            "editor [on|off|toggle|save [name]|build [name]|status] — the map editor on a Sandbox map (F6; `jmod-game editor <map>` opens it at launch)",
        ),
        (
            "trickmenu",
            "trickmenu [toggle|up|down|left|right|select|back|prevtab|nexttab] — the trickshot menu (N / F1 / F2, or LT+D-pad up)",
        ),
        (
            "thirdperson",
            "thirdperson [on|off] — over-the-shoulder camera (toggles when bare)",
        ),
        ("ps3", "ps3 — PS3 buttons and HUD layout (also `playstation`)"),
        ("x360", "x360 — Xbox 360 buttons and HUD layout (also `xbox`)"),
        ("pchud", "pchud — keyboard keys and the PC HUD layout"),
        (
            "zombieshud",
            "zombieshud map|jmod|waw|t5|bo2|prison|buried|tomb [on|off] — whose Zombies HUD; on: in every mode",
        ),
        ("autohud", "autohud — the HUD follows whichever you hold, pad or keyboard"),
        ("playstation", "playstation — same as ps3"),
        ("xbox", "xbox — same as x360"),
        ("inspect", "inspect — show off the held weapon (also I)"),
        (
            "freelook",
            "freelook <yaw> <pitch> | freelook — hold a free-look offset (debug; Left Alt in play)",
        ),
        (
            "mode",
            "mode <normal|headshots|knife|gungame> — custom rules for this match (needs cheats)",
        ),
        (
            "modmenu",
            "modmenu [toggle|up|down|select|back] — the old mod menu (its toggles are in the trickshot menu's MODS tab)",
        ),
    ] {
        if registry.resolve(name).is_none() {
            registry.register(crate::CommandSpec::new(name).usage(usage));
        }
    }
    if registry.resolve("look").is_none() {
        registry.register(
            crate::CommandSpec::new("look")
                .usage("look <yaw> <pitch> — write LookState + authority angles (needs cheats)"),
        );
    }
    if registry.resolve("name").is_none() {
        registry.register(
            crate::CommandSpec::new("name")
                .usage("name [string] — write clientState.name[16] for the local client"),
        );
    }
    if registry.resolve("nudge").is_none() {
        registry.register(crate::CommandSpec::new("nudge").usage(
            "nudge <dx> <dy> <dz> — authority-only origin shift, no teleport bit (needs cheats)",
        ));
    }
    if registry.resolve("force_match_start").is_none() {
        registry.register(crate::CommandSpec::new("force_match_start").usage(
            "force_match_start — skip waitForPlayers and matchStartTimer (needs cheats; invented)",
        ));
    }
}

pub(crate) fn route_debug_move_commands(
    (mut skate, mut faith, mut portal, mut vehicle, mut gear, mut ssx): (
        ResMut<frame::SkateMode>,
        ResMut<frame::FaithMode>,
        ResMut<frame::PortalMode>,
        ResMut<frame::VehicleMode>,
        Option<ResMut<frame::GearInput>>,
        Option<ResMut<frame::SsxMode>>,
    ),
    mut events: MessageReader<ConsoleCommand>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
    mut debug_pos: ResMut<DebugPosOverlay>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    mut look: ResMut<LookState>,
    mut dispatch: ResMut<ConsoleDispatch>,
    mut queue: ResMut<crate::ConsoleQueue>,
) {
    let capacity = settings.log_capacity;
    let echo = |msg: String, console: &mut ConsoleState, line: &mut ConsoleLine| {
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, capacity);
    };

    for cmd in events.read() {
        match cmd.name.as_str() {
            "faith" => {
                match cmd.args.first().map(String::as_str) {
                    Some("status") => {}
                    Some("check") => faith.check_requested = true,
                    Some("third") => match cmd.args.get(1).and_then(|a| a.parse::<f32>().ok()) {
                        Some(orbit) => {
                            faith.third_person = true;
                            faith.third_person_orbit = orbit;
                        }
                        None => faith.third_person = !faith.third_person,
                    },
                    Some("on") => faith.toggle_requested = !faith.enabled,
                    Some("off") => faith.toggle_requested = faith.enabled,
                    None => faith.toggle_requested = true,
                    _ => {
                        echo("usage: faith [on|off|status|check|third]".into(), &mut console, &mut line);
                        continue;
                    }
                }
                let enabled = faith.enabled != faith.toggle_requested;
                echo(
                    format!(
                        "faith enabled={enabled} active={} state={} {} {}",
                        faith.active, faith.state, faith.detail, faith.status
                    ),
                    &mut console,
                    &mut line,
                );
            }
            "portalgun" => {
                match (cmd.args.first().map(String::as_str), cmd.args.get(1).and_then(|a| a.parse::<usize>().ok())) {
                    (None, _) => portal.toggle_requested = true,
                    (Some("on"), _) => portal.toggle_requested = !portal.enabled,
                    (Some("off"), _) => portal.toggle_requested = portal.enabled,
                    (Some("clear"), _) => portal.clear_requested = true,
                    (Some("status"), _) => {}
                    (Some("fire"), Some(which @ (0 | 1))) => portal.script_fire = Some(which),
                    _ => {
                        echo("usage: portalgun [on|off|clear|status|fire 0|1]".into(), &mut console, &mut line);
                        continue;
                    }
                }
                let enabled = portal.enabled != portal.toggle_requested;
                echo(
                    format!(
                        "portalgun enabled={enabled} active={} blue={:?} orange={:?} {}",
                        portal.active,
                        portal.portals[0].map(|p| p.origin.map(f32::round)),
                        portal.portals[1].map(|p| p.origin.map(f32::round)),
                        portal.status
                    ),
                    &mut console,
                    &mut line,
                );
            }
            "swing" => {
                let on = match cmd.args.first().map(String::as_str) {
                    Some("on") => true,
                    Some("off") => false,
                    None => !(faith.webs && faith.enabled),
                    _ => {
                        echo("usage: swing [on|off]".into(), &mut console, &mut line);
                        continue;
                    }
                };
                faith.webs = on;
                // Swinging rides on Faith Runner; off turns both off.
                faith.toggle_requested = faith.enabled != on;
                if on {
                    faith.third_person = true;
                }
                echo(format!("swing {}", if on { "on" } else { "off" }), &mut console, &mut line);
            }
            "vehicle" => match cmd.args.first().map(String::as_str) {
                None | Some("toggle") => vehicle.toggle_requested = true,
                Some("in" | "enter") if !vehicle.active => vehicle.toggle_requested = true,
                Some("out" | "exit") if vehicle.active => vehicle.toggle_requested = true,
                Some("in" | "enter" | "out" | "exit") => {}
                Some("list") => {
                    let list = authority.as_deref().map_or_else(String::new, |authority| {
                        let content = authority.0.content();
                        content
                            .sandbox_prop_defs()
                            .iter()
                            .enumerate()
                            .filter(|(_, def)| def.name.starts_with("vehicle_"))
                            .map(|(index, def)| format!("{index} {}", def.name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    });
                    let text = if list.is_empty() {
                        "vehicle list: no vehicle props on this map".to_owned()
                    } else {
                        format!("vehicle list (sandbox prop <n>): {list}")
                    };
                    diag::info!(World, "{text}");
                    echo(text, &mut console, &mut line);
                }
                Some("status") => echo(
                    format!(
                        "vehicle: {} {:.0} km/h — {}",
                        if vehicle.active { "driving" } else { "on foot" },
                        vehicle.speed_kmh,
                        vehicle.status
                    ),
                    &mut console,
                    &mut line,
                ),
                Some("handling") => {
                    let text = match cmd.args.get(1).map(String::as_str) {
                        None => format!(
                            "vehicle handling: {} (next car: {})",
                            if vehicle.handling.is_empty() { "-" } else { &vehicle.handling },
                            vehicle.handling_request.as_deref().unwrap_or("its own match")
                        ),
                        Some("auto") => {
                            vehicle.handling_request = None;
                            "vehicle handling: each car its own match (get in again)".into()
                        }
                        Some(name) => {
                            vehicle.handling_request = Some(name.to_ascii_uppercase());
                            format!("vehicle handling: next car drives as {} (get in again)", name.to_ascii_uppercase())
                        }
                    };
                    echo(text, &mut console, &mut line);
                }
                Some(_) => echo(
                    "usage: vehicle [in|out|status|list|handling <name|auto>]".into(),
                    &mut console,
                    &mut line,
                ),
            },
            "ssx" => {
                let Some(ssx) = ssx.as_deref_mut() else {
                    echo("ssx: not available here".into(), &mut console, &mut line);
                    continue;
                };
                match cmd.args.first().map(String::as_str) {
                    None | Some("toggle") => ssx.toggle_requested = true,
                    Some("on") => ssx.toggle_requested = !ssx.active,
                    Some("off") => ssx.toggle_requested = ssx.active,
                    Some("status") => {}
                    Some("debug") => ssx.debug = !ssx.debug,
                    Some("play") => {
                        // The main menu's SSX, or one of its races.
                        let want = cmd.args.get(1).map(String::as_str);
                        let race = frame::SSX_RACES.iter().find(|race| Some(race.arg) == want);
                        if want.is_some() && race.is_none() {
                            echo("usage: ssx play [race1|race2]".into(), &mut console, &mut line);
                            continue;
                        }
                        if let Some(race) = race.filter(|race| !assets::snowrace::installed(race.zone)) {
                            echo(
                                format!("ssx: {} is not in your MW2 files", race.title),
                                &mut console,
                                &mut line,
                            );
                            continue;
                        }
                        ssx.launch = true;
                        let zone = race.map_or(frame::SSX_MENU_ZONE, |race| race.zone);
                        queue.push_line(&format!("sandbox map {zone}"));
                    }
                    Some(_) => {
                        echo("usage: ssx [on|off|status|play [race1|race2]|debug]".into(), &mut console, &mut line);
                        continue;
                    }
                }
                echo(
                    format!("ssx active={} {:.0} km/h — {}", ssx.active, ssx.speed_kmh, ssx.status),
                    &mut console,
                    &mut line,
                );
            }
            "ssx_key" => {
                const KEYS: [&str; 11] =
                    ["tuck", "brake", "left", "right", "jump", "boost", "grind", "grab_up", "grab_down", "grab_left", "grab_right"];
                let Some(ssx) = ssx.as_deref_mut() else { continue };
                match (cmd.args.first().map(String::as_str), cmd.args.get(1).map(String::as_str)) {
                    (Some("off"), None) => ssx.script_keys.clear(),
                    (Some(key), Some(held @ ("1" | "0"))) if KEYS.contains(&key) => {
                        ssx.script_keys.retain(|k| k != key);
                        if held == "1" {
                            ssx.script_keys.push(key.to_owned());
                        }
                    }
                    _ => echo(
                        "usage: ssx_key <tuck|brake|left|right|jump|boost|grind|grab_up|grab_down|grab_left|grab_right> <1|0> | off".into(),
                        &mut console,
                        &mut line,
                    ),
                }
            }
            "vehicle_key" => {
                const KEYS: [&str; 5] = ["forward", "back", "left", "right", "brake"];
                match (cmd.args.first().map(String::as_str), cmd.args.get(1).map(String::as_str)) {
                    (Some("off"), None) => vehicle.script_keys.clear(),
                    (Some(key), Some(held @ ("1" | "0"))) if KEYS.contains(&key) => {
                        vehicle.script_keys.retain(|k| k != key);
                        if held == "1" {
                            vehicle.script_keys.push(key.to_owned());
                        }
                    }
                    _ => echo(
                        "usage: vehicle_key <forward|back|left|right|brake> <1|0> | off".into(),
                        &mut console,
                        &mut line,
                    ),
                }
            }
            "faith_key" => {
                const KEYS: [&str; 10] = ["jump", "crouch", "turn", "melee", "forward", "back", "left", "right", "web", "zip"];
                match (cmd.args.first().map(String::as_str), cmd.args.get(1).map(String::as_str)) {
                    (Some("off"), None) => faith.script_keys.clear(),
                    (Some(key), Some(held @ ("1" | "0"))) if KEYS.contains(&key) => {
                        faith.script_keys.retain(|k| k != key);
                        if held == "1" {
                            faith.script_keys.push(key.to_owned());
                        }
                    }
                    _ => echo(
                        "usage: faith_key <jump|crouch|turn|melee|forward|back|left|right> <1|0> | off".into(),
                        &mut console,
                        &mut line,
                    ),
                }
            }
            "skate" => {
                match cmd.args.first().map(String::as_str) {
                    Some("status") => {}
                    Some("on") => {
                        skate.toggle_requested = !skate.active && !skate.entering;
                    }
                    Some("off") => {
                        skate.toggle_requested = skate.active || skate.entering;
                    }
                    None => {
                        skate.toggle_requested = true;
                    }
                    _ => {
                        echo(
                            "usage: skate [on|off|status]".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                }
                echo(
                    format!(
                        "skate active={} ready={} controller={:?} tick={} {}",
                        skate.active, skate.preloaded, skate.controller, skate.tick, skate.status
                    ),
                    &mut console,
                    &mut line,
                );
            }

            "blocking" => {
                let lines = match (authority.as_deref(), presented.player(local.0)) {
                    (Some(world), Some(ps)) => world.0.debug_blocking(ps.origin, ps.viewangles[1]),
                    _ => vec!["no authority world or player (host only)".into()],
                };
                for text in lines {
                    echo(format!("blocking: {text}"), &mut console, &mut line);
                }
            }

            "skate_pad" => {
                let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
                if args.first() == Some(&"off") {
                    skate.script_pad = None;
                    continue;
                }
                let buttons = args
                    .first()
                    .and_then(|b| u16::from_str_radix(b.trim_start_matches("0x"), 16).ok());
                let mut sticks = [0i16; 4];
                for (slot, arg) in sticks.iter_mut().zip(args.iter().skip(1)) {
                    *slot = arg.parse().unwrap_or(0);
                }
                match buttons {
                    Some(buttons) => skate.script_pad = Some((buttons, sticks)),
                    None => echo(
                        "usage: skate_pad <buttons hex> [lx ly rx ry] | off".into(),
                        &mut console,
                        &mut line,
                    ),
                }
            }

            "showpos" | "debug_pos" => match cmd.args.first().map(String::as_str) {
                None => {
                    debug_pos.0 = true;
                    echo(format_showpos(&presented, local.0), &mut console, &mut line);
                }
                Some("on") | Some("1") => {
                    debug_pos.0 = true;
                    echo("showpos on".into(), &mut console, &mut line);
                }
                Some("off") | Some("0") => {
                    debug_pos.0 = false;
                    echo("showpos off".into(), &mut console, &mut line);
                }
                Some(other) => echo(
                    format!("usage: showpos [on|off] (got `{other}`)"),
                    &mut console,
                    &mut line,
                ),
            },
            "move" | "tp" => match parse_move(&cmd.args, &presented, local.0) {
                Err(msg) => echo(msg, &mut console, &mut line),
                Ok((origin, angles)) => {
                    if !alive(&presented, local.0) {
                        echo(
                            "move: not Alive — spawn a class first".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                    if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                        echo("move: cheats are off".into(), &mut console, &mut line);
                        continue;
                    }
                    let Some(inbox) = inbox.as_deref_mut() else {
                        echo(
                            "move: no action inbox (not a listen host)".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    };
                    let request_id = seq.allocate();
                    if let Err(error) = inbox.push(
                        local.0,
                        ClientAction::Move {
                            request_id,
                            origin,
                            angles,
                        },
                    ) {
                        echo(format!("move: {error}"), &mut console, &mut line);
                        continue;
                    }

                    look.angles = look_angles_from_degrees(angles);
                    arm_wait_move(
                        &mut dispatch,
                        cmd.background,
                        local.0,
                        origin,
                        angles,
                        "move",
                    );
                    echo(
                        format!(
                            "move: queued ({:.1} {:.1} {:.1}) yaw={:.0} pitch={:.0} request_id={request_id}{}",
                            origin[0],
                            origin[1],
                            origin[2],
                            angles[1],
                            angles[0],
                            if cmd.background {
                                " (async)"
                            } else {
                                " (sync until presented pose)"
                            }
                        ),
                        &mut console,
                        &mut line,
                    );
                }
            },
            "look" => match parse_look(&cmd.args, &presented, local.0) {
                Err(msg) => echo(msg, &mut console, &mut line),
                Ok((origin, angles)) => {
                    if !alive(&presented, local.0) {
                        echo(
                            "look: not Alive — spawn a class first".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                    if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                        echo("look: cheats are off".into(), &mut console, &mut line);
                        continue;
                    }
                    let Some(inbox) = inbox.as_deref_mut() else {
                        echo(
                            "look: no action inbox (not a listen host)".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    };
                    let request_id = seq.allocate();
                    if let Err(error) = inbox.push(
                        local.0,
                        ClientAction::Move {
                            request_id,
                            origin,
                            angles,
                        },
                    ) {
                        echo(format!("look: {error}"), &mut console, &mut line);
                        continue;
                    }
                    look.angles = look_angles_from_degrees(angles);
                    arm_wait_move(
                        &mut dispatch,
                        cmd.background,
                        local.0,
                        origin,
                        angles,
                        "look",
                    );
                    echo(
                        format!(
                            "look: queued yaw={:.0} pitch={:.0} request_id={request_id}{}",
                            angles[1],
                            angles[0],
                            if cmd.background {
                                " (async)"
                            } else {
                                " (sync until presented pose)"
                            }
                        ),
                        &mut console,
                        &mut line,
                    );
                }
            },
            name @ ("god" | "noclip" | "infammo" | "rapidfire" | "nospread" | "eb" | "aimbot"
            | "oneshot") => {
                let cheat = match name {
                    "god" => Cheat::God,
                    "noclip" => Cheat::Noclip,
                    "rapidfire" => Cheat::RapidFire,
                    "nospread" => Cheat::NoSpread,
                    "eb" => Cheat::ExplosiveBullets,
                    "aimbot" => Cheat::Aimbot,
                    "oneshot" => Cheat::OneShotSnipers,
                    _ => Cheat::InfiniteAmmo,
                };
                let Some(world) = authority.as_ref() else {
                    echo(
                        format!("{name}: not a listen host"),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                if !world.0.cheats_enabled() {
                    echo(format!("{name}: cheats are off"), &mut console, &mut line);
                    continue;
                }
                let current = world
                    .0
                    .client_meta(local.0)
                    .is_some_and(|meta| meta.cheats.get(cheat));
                let on = match cmd.args.first().map(String::as_str) {
                    None => !current,
                    Some("on" | "1") => true,
                    Some("off" | "0") => false,
                    Some(other) => {
                        echo(
                            format!("{name}: expected on|off, got `{other}`"),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                };
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(format!("{name}: no action inbox"), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(
                    local.0,
                    ClientAction::SetCheat {
                        request_id,
                        cheat,
                        on,
                    },
                ) {
                    echo(format!("{name}: {error}"), &mut console, &mut line);
                    continue;
                }
                let state = if on { "ON" } else { "OFF" };
                echo(format!("{name} {state}"), &mut console, &mut line);
            }
            // Dev aid for laying out maps over a host: the world's bounds and
            // the first solid height down from the sky over a grid.
            "heightmap" => {
                let Some(world) = authority.as_deref() else {
                    continue;
                };
                let n: Vec<f32> = cmd.args.iter().filter_map(|a| a.parse().ok()).collect();
                let bounds = world.0.world_model_bounds();
                diag::info!(World, "heightmap bounds {bounds:?}");
                let Some((mut lo, mut hi)) = bounds else { continue };
                // `heightmap step x0 y0 x1 y1` probes just that area.
                if n.len() >= 5 {
                    lo = [n[1].min(n[3]), n[2].min(n[4]), -4000.0];
                    hi = [n[1].max(n[3]), n[2].max(n[4]), 6000.0];
                }
                let step = n.first().copied().unwrap_or(512.0).max(32.0);
                let mut y = lo[1];
                while y <= hi[1] {
                    let mut row = String::new();
                    let mut x = lo[0];
                    while x <= hi[0] {
                        let t = world.0.trace_world([x, y, hi[2] + 64.0], [x, y, lo[2] - 64.0], [0.0; 3], [0.0; 3], sim::MASK_PLAYER_SOLID);
                        let z = hi[2] + 64.0 + (lo[2] - hi[2] - 128.0) * t.fraction;
                        row.push_str(&format!(" {:5.0}", if t.fraction < 1.0 { z } else { -9999.0 }));
                        x += step;
                    }
                    diag::info!(World, "heightmap y {y:6.0}:{row}");
                    y += step;
                }
            }
            "gear_key" => {
                let on = cmd.args.get(1).is_some_and(|v| v == "1" || v == "on");
                if let Some(gear) = gear.as_deref_mut() {
                    gear.script_held = on;
                }
                echo(format!("gear_key grapple {}", u8::from(on)), &mut console, &mut line);
            }
            name @ ("g_gravity" | "g_speed" | "jump_height" | "noclip_speed" | "physics_reset" | "movestyle" | "grapple") => {
                let Some(world) = authority.as_ref() else {
                    echo(
                        format!("{name}: not a listen host"),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                if !world.0.cheats_enabled() {
                    echo(format!("{name}: cheats are off"), &mut console, &mut line);
                    continue;
                }
                let mut physics = world.0.physics();
                let value = cmd.args.first().and_then(|value| value.parse::<f32>().ok());
                if name == "movestyle" && cmd.args.first().is_some_and(|a| a == "status") {
                    let ps = world.0.player(local.0).copied();
                    let st = world.0.client_meta(local.0).map_or_else(movement_iw4::StyleState::default, |m| m.move_style);
                    let report = match ps {
                        Some(ps) => format!(
                            "movestyle status: {} origin {:?} vel {:?} hspeed {:.0} ground {} wallrun {} ({} ms) slide {} double_jump_used {} pm_flags {:#x} stance_view {} grapple {:?} chute {} bob {} events {:?}",
                            physics.style.command(),
                            ps.origin.map(f32::round),
                            ps.velocity.map(f32::round),
                            ps.velocity[0].hypot(ps.velocity[1]),
                            ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE,
                            st.wall_running(),
                            st.wall.map_or(0, |w| w.elapsed_ms),
                            st.sliding(),
                            st.double_jump_used,
                            ps.pm_flags,
                            ps.view_height_target,
                            st.grapple.map(|g| g.anchor.map(f32::round)),
                            st.chute,
                            ps.bob_cycle,
                            [ps.events_0, ps.events_1, ps.events_2, ps.events_3],
                        ),
                        None => "movestyle status: no player".to_owned(),
                    };
                    diag::info!(World, "{report}");
                    echo(report, &mut console, &mut line);
                    continue;
                }
                let style = cmd.args.first().map(|arg| movement_iw4::MoveStyle::from_command(arg));
                match (name, value) {
                    ("grapple", _) => {
                        physics.gear = match cmd.args.first().map(String::as_str) {
                            Some("on" | "1") => true,
                            Some("off" | "0") => false,
                            _ => !physics.gear,
                        };
                    }
                    ("movestyle", _) => match style {
                        Some(Some(style)) => physics.style = style,
                        Some(None) => {
                            echo(
                                "movestyle: usage: movestyle <mw2|pilot|kz|bhop>".to_owned(),
                                &mut console,
                                &mut line,
                            );
                            continue;
                        }
                        None => {
                            echo(
                                format!(
                                    "movestyle is {} ({}) — usage: movestyle <mw2|pilot|kz|bhop>",
                                    physics.style.command(),
                                    physics.style.title()
                                ),
                                &mut console,
                                &mut line,
                            );
                            continue;
                        }
                    },
                    ("physics_reset", _) => physics = sim::PhysicsTweaks::default(),
                    ("g_gravity", Some(value)) => physics.gravity = value.clamp(0.0, 5000.0) as i32,
                    ("g_speed", Some(value)) => physics.speed = value.clamp(0.0, 2000.0) as i32,
                    ("jump_height", Some(value)) => physics.jump_height = value.clamp(0.0, 5000.0),
                    ("noclip_speed", Some(value)) => {
                        physics.noclip_speed = value.clamp(50.0, 10000.0);
                    }
                    _ => {
                        let current = match name {
                            "g_gravity" => physics.gravity as f32,
                            "g_speed" => physics.speed as f32,
                            "noclip_speed" => physics.noclip_speed,
                            _ => physics.jump_height,
                        };
                        echo(format!("{name} is {current}"), &mut console, &mut line);
                        continue;
                    }
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(format!("{name}: no action inbox"), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(
                    local.0,
                    ClientAction::SetPhysics {
                        request_id,
                        physics,
                    },
                ) {
                    echo(format!("{name}: {error}"), &mut console, &mut line);
                    continue;
                }
                echo(
                    format!(
                        "physics: gravity {} speed {} jump {} noclip {} movement {} grapple {}",
                        physics.gravity,
                        physics.speed,
                        physics.jump_height,
                        physics.noclip_speed,
                        physics.style.title(),
                        if physics.gear { "on" } else { "off" }
                    ),
                    &mut console,
                    &mut line,
                );
            }
            "mode" => {
                let Some(world) = authority.as_ref() else {
                    echo("mode: not a listen host".into(), &mut console, &mut line);
                    continue;
                };
                let names = sim::CustomMode::ALL.map(|mode| mode.name()).join("|");
                let Some(mode) = cmd.args.first().and_then(|arg| {
                    sim::CustomMode::ALL
                        .into_iter()
                        .find(|mode| mode.name().eq_ignore_ascii_case(arg))
                }) else {
                    echo(
                        format!("mode is {} — usage: mode <{names}>", world.0.mode().name()),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                if !world.0.cheats_enabled() {
                    echo("mode: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo("mode: no action inbox".into(), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(local.0, ClientAction::SetMode { request_id, mode })
                {
                    echo(format!("mode: {error}"), &mut console, &mut line);
                    continue;
                }
                echo(format!("mode: {}", mode.label()), &mut console, &mut line);
            }
            "dropweapon" => {
                if !alive(&presented, local.0) {
                    echo("dropweapon: not Alive".into(), &mut console, &mut line);
                    continue;
                }
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("dropweapon: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(
                        "dropweapon: no action inbox".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(local.0, ClientAction::DropWeapon { request_id }) {
                    echo(format!("dropweapon: {error}"), &mut console, &mut line);
                }
            }
            "eb_strength" => {
                let level = cmd.args.first().and_then(|a| a.parse::<u8>().ok());
                let Some(level @ 1..=sim::EB_STRENGTH_MAX) = level else {
                    echo(
                        format!("usage: eb_strength <1-{}>", sim::EB_STRENGTH_MAX),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("eb_strength: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo("eb_strength: no action inbox".into(), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                match inbox.push(local.0, ClientAction::SetEbStrength { request_id, level }) {
                    Ok(()) => echo(format!("eb_strength {level}"), &mut console, &mut line),
                    Err(error) => echo(format!("eb_strength: {error}"), &mut console, &mut line),
                }
            }
            "givelast" => {
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("givelast: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo("givelast: no action inbox".into(), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                match inbox.push(local.0, ClientAction::GiveLast { request_id }) {
                    Ok(()) => echo(
                        "givelast: one kill from the score limit".into(),
                        &mut console,
                        &mut line,
                    ),
                    Err(error) => echo(format!("givelast: {error}"), &mut console, &mut line),
                }
            }
            "changeteam" => {
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo("changeteam: no action inbox".into(), &mut console, &mut line);
                    continue;
                };
                let request_id = seq.allocate();
                match inbox.push(local.0, ClientAction::ChangeTeam { request_id }) {
                    Ok(()) => echo(
                        format!("changeteam: queued request_id={request_id}"),
                        &mut console,
                        &mut line,
                    ),
                    Err(error) => echo(format!("changeteam: {error}"), &mut console, &mut line),
                }
            }
            "kill" => {
                if !alive(&presented, local.0) {
                    echo(
                        "kill: not Alive — spawn a class first".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("kill: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(
                        "kill: no action inbox (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(local.0, ClientAction::ForceDeath { request_id }) {
                    echo(format!("kill: {error}"), &mut console, &mut line);
                    continue;
                }
                echo(
                    format!("kill: queued ForceDeath request_id={request_id}"),
                    &mut console,
                    &mut line,
                );
            }
            "force_spawn" => {
                let pick = match parse_force_spawn(&cmd.args) {
                    Ok(pick) => pick,
                    Err(error) => {
                        echo(format!("force_spawn: {error}"), &mut console, &mut line);
                        continue;
                    }
                };
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo(
                        "force_spawn: cheats are off".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(
                        "force_spawn: no action inbox (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) =
                    inbox.push(local.0, ClientAction::ForceSpawn { request_id, pick })
                {
                    echo(format!("force_spawn: {error}"), &mut console, &mut line);
                    continue;
                }
                if !cmd.background {
                    let life = authority
                        .as_ref()
                        .and_then(|a| a.0.client_meta(local.0))
                        .map(|m| m.life_sequence)
                        .unwrap_or_default();
                    dispatch.wait_alive = Some((local.0, life));
                    dispatch.wait_alive_elapsed = 0.0;
                }
                echo(
                    format!("force_spawn: queued {pick:?} request_id={request_id}"),
                    &mut console,
                    &mut line,
                );
            }
            "damage" => {
                let amount = match cmd.args.first() {
                    None => Ok(40),
                    Some(raw) => raw
                        .parse::<i32>()
                        .map_err(|_| format!("usage: damage [amount] (got `{raw}`)")),
                };
                let amount = match amount {
                    Ok(n) if n > 0 => n,
                    Ok(_) => {
                        echo("damage: amount must be > 0".into(), &mut console, &mut line);
                        continue;
                    }
                    Err(msg) => {
                        echo(msg, &mut console, &mut line);
                        continue;
                    }
                };
                if !alive(&presented, local.0) {
                    echo(
                        "damage: not Alive — spawn a class first".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("damage: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(
                        "damage: no action inbox (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) =
                    inbox.push(local.0, ClientAction::DebugDamage { request_id, amount })
                {
                    echo(format!("damage: {error}"), &mut console, &mut line);
                    continue;
                }
                echo(
                    format!("damage: queued {amount} request_id={request_id}"),
                    &mut console,
                    &mut line,
                );
            }
            "nudge" => {
                if cmd.args.len() != 3 {
                    echo(
                        "usage: nudge <dx> <dy> <dz>".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                if !alive(&presented, local.0) {
                    echo(
                        "nudge: not Alive — spawn a class first".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo("nudge: cheats are off".into(), &mut console, &mut line);
                    continue;
                }
                let parse = |s: &str| {
                    s.parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("nudge: not a finite number `{s}`"))
                };
                let delta = match (
                    parse(&cmd.args[0]),
                    parse(&cmd.args[1]),
                    parse(&cmd.args[2]),
                ) {
                    (Ok(x), Ok(y), Ok(z)) => [x, y, z],
                    (Err(msg), _, _) | (_, Err(msg), _) | (_, _, Err(msg)) => {
                        echo(msg, &mut console, &mut line);
                        continue;
                    }
                };
                let Some(authority) = authority.as_deref_mut() else {
                    echo(
                        "nudge: no authority world (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                authority.0.gate_nudge_origin(local.0, delta);
                echo(
                    format!(
                        "nudge: authority origin += ({:.1} {:.1} {:.1})",
                        delta[0], delta[1], delta[2]
                    ),
                    &mut console,
                    &mut line,
                );
            }
            "name" => match cmd.args.as_slice() {
                [] => {
                    let shown = presented
                        .snapshot()
                        .and_then(|s| s.meta.for_client(local.0))
                        .and_then(|m| entity_iw4::client_state_name(&m.name).map(str::to_owned));
                    match shown {
                        Some(n) => echo(format!("name is \"{n}\""), &mut console, &mut line),
                        None => echo("name is \"\"".into(), &mut console, &mut line),
                    }
                }
                [raw] => {
                    let Some(inbox) = inbox.as_deref_mut() else {
                        echo(
                            "name: no action inbox (not a listen host)".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    };
                    let packed = entity_iw4::pack_client_state_name(raw);
                    let request_id = seq.allocate();
                    if let Err(error) = inbox.push(
                        local.0,
                        ClientAction::SetName {
                            request_id,
                            name: packed,
                        },
                    ) {
                        echo(format!("name: {error}"), &mut console, &mut line);
                        continue;
                    }
                    echo(
                        format!("name: queued `{raw}` request_id={request_id}"),
                        &mut console,
                        &mut line,
                    );
                }
                _ => echo("usage: name [string]".into(), &mut console, &mut line),
            },
            "force_match_start" => {
                if authority.as_ref().is_some_and(|a| !a.0.cheats_enabled()) {
                    echo(
                        "force_match_start: cheats are off".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                let Some(world) = authority.as_ref() else {
                    echo(
                        "force_match_start: no authority world (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                match world.0.phase() {
                    MatchPhase::Playing => {
                        echo(
                            "force_match_start: already playing".into(),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                    MatchPhase::Warmup => {}
                    other => {
                        echo(
                            format!("force_match_start: match is not in warmup (phase={other:?})"),
                            &mut console,
                            &mut line,
                        );
                        continue;
                    }
                }
                let Some(inbox) = inbox.as_deref_mut() else {
                    echo(
                        "force_match_start: no action inbox (not a listen host)".into(),
                        &mut console,
                        &mut line,
                    );
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(
                    local.0,
                    ClientAction::SetMatchPhase {
                        request_id,
                        phase: MatchPhase::Playing,
                    },
                ) {
                    echo(
                        format!("force_match_start: {error}"),
                        &mut console,
                        &mut line,
                    );
                    continue;
                }
                if !cmd.background {
                    dispatch.wait_playing = true;
                    dispatch.wait_playing_elapsed = 0.0;
                    echo(
                        format!(
                            "force_match_start: queued SetMatchPhase Playing request_id={request_id} (sync until Playing)"
                        ),
                        &mut console,
                        &mut line,
                    );
                } else {
                    echo(
                        format!(
                            "force_match_start &: queued SetMatchPhase Playing request_id={request_id} (async)"
                        ),
                        &mut console,
                        &mut line,
                    );
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn update_showpos_overlay(
    debug_pos: Res<DebugPosOverlay>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    clock: Res<net::AuthorityClock>,
    time: Res<Time>,
    actions: Res<net::ClientActionInput>,
    mut line: ResMut<ConsoleLine>,
    mut hud: Query<(&mut Text, &mut Visibility), With<ShowposHud>>,
) {
    if !debug_pos.0 {
        for (_, mut vis) in &mut hud {
            *vis = Visibility::Hidden;
        }
        return;
    }
    let text = format_showpos_live(&presented, local.0, clock.tick, &time, &actions);
    line.0 = text.clone();
    for (mut hud_text, mut vis) in &mut hud {
        *vis = Visibility::Visible;
        **hud_text = text.clone();
    }
}

fn alive(presented: &PresentedSnapshot, id: sim::ClientId) -> bool {
    presented
        .snapshot()
        .and_then(|s| s.meta.for_client(id))
        .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
}

fn format_showpos(presented: &PresentedSnapshot, id: sim::ClientId) -> String {
    match presented.alive_player(id) {
        Some(ps) => {
            let eye_z = ps.origin[2] + ps.view_height_current;
            format!(
                "showpos origin={:.1} {:.1} {:.1}  eye={:.1} {:.1} {:.1}  yaw={:.0} pitch={:.0}",
                ps.origin[0],
                ps.origin[1],
                ps.origin[2],
                ps.origin[0],
                ps.origin[1],
                eye_z,
                ps.viewangles[1],
                ps.viewangles[0]
            )
        }
        None => "showpos: not Alive".into(),
    }
}

fn format_showpos_live(
    presented: &PresentedSnapshot,
    id: sim::ClientId,
    tick: u32,
    time: &Time,
    actions: &net::ClientActionInput,
) -> String {
    let life = presented
        .snapshot()
        .and_then(|s| s.meta.for_client(id))
        .map(|m| format!("{:?}", m.lifecycle))
        .unwrap_or_else(|| "—".into());
    let (origin, eye, yaw, pitch, vz, ground) = match presented.alive_player(id) {
        Some(ps) => {
            let eye_z = ps.origin[2] + ps.view_height_current;
            (
                format!(
                    "{:.0} {:.0} {:.0}",
                    ps.origin[0], ps.origin[1], ps.origin[2]
                ),
                format!("{:.0} {:.0} {:.0}", ps.origin[0], ps.origin[1], eye_z),
                ps.viewangles[1],
                ps.viewangles[0],
                ps.velocity[2],
                ps.ground_entity_num,
            )
        }
        None => ("—".into(), "—".into(), 0.0, 0.0, 0.0, -1),
    };
    let fps = if time.delta_secs() > 0.0 {
        1.0 / time.delta_secs()
    } else {
        0.0
    };
    let mut held_names = Vec::new();
    actions.client.kb.visit_active_names(|n| held_names.push(n));
    let held = if held_names.is_empty() {
        "—".into()
    } else {
        held_names.join(",")
    };
    format!(
        "showpos tick={tick} life={life} origin={origin} eye={eye} yaw={yaw:.0} pitch={pitch:.0} vz={vz:.0} ground={ground} held=[{held}] fps={fps:.0}"
    )
}

fn parse_move(
    args: &[String],
    presented: &PresentedSnapshot,
    id: sim::ClientId,
) -> Result<([f32; 3], [f32; 3]), String> {
    if args.len() < 3 || args.len() > 5 {
        return Err("usage: move <x> <y> <z> [yaw] [pitch]".into());
    }
    let parse = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("move: not a finite number `{s}`"))
    };
    let origin = [parse(&args[0])?, parse(&args[1])?, parse(&args[2])?];
    let current = presented
        .alive_player(id)
        .map(|ps| ps.viewangles)
        .unwrap_or([0.0, 0.0, 0.0]);
    let mut angles = current;
    if args.len() >= 4 {
        angles[1] = parse(&args[3])?;
    }
    if args.len() == 5 {
        angles[0] = parse(&args[4])?;
    }
    Ok((origin, angles))
}

fn parse_look(
    args: &[String],
    presented: &PresentedSnapshot,
    id: sim::ClientId,
) -> Result<([f32; 3], [f32; 3]), String> {
    if args.len() != 2 {
        return Err("usage: look <yaw> <pitch>".into());
    }
    let parse = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("look: not a finite number `{s}`"))
    };
    let Some(ps) = presented.alive_player(id) else {
        return Err("look: not Alive — spawn a class first".into());
    };
    let mut angles = ps.viewangles;
    angles[1] = parse(&args[0])?;
    angles[0] = parse(&args[1])?;
    Ok((ps.origin, angles))
}

fn arm_wait_move(
    dispatch: &mut ConsoleDispatch,
    background: bool,
    client: sim::ClientId,
    origin: [f32; 3],
    angles: [f32; 3],
    verb: &str,
) {
    if background {
        diag::info!(Console, "{verb} &: async — FIFO not blocked");
        return;
    }
    dispatch.wait_move = Some(WaitMovePose {
        client,
        origin,
        angles,
    });
    dispatch.wait_move_elapsed = 0.0;
}

pub(crate) fn presented_matches_move(presented: &PresentedSnapshot, pose: WaitMovePose) -> bool {
    let Some(ps) = presented.alive_player(pose.client) else {
        return false;
    };
    pose_matches_move(ps.origin, ps.viewangles, pose.origin, pose.angles)
}

fn pose_matches_move(
    have_origin: [f32; 3],
    have_angles: [f32; 3],
    want_origin: [f32; 3],
    want_angles: [f32; 3],
) -> bool {
    (have_origin[0] - want_origin[0]).abs() < 1.0
        && (have_origin[1] - want_origin[1]).abs() < 1.0
        && angle_abs_delta(have_angles[0], want_angles[0]) < 0.5
        && angle_abs_delta(have_angles[1], want_angles[1]) < 0.5
}

fn angle_abs_delta(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    d.abs()
}

fn parse_force_spawn(args: &[String]) -> Result<SpawnPick, String> {
    const USAGE: &str = "usage: force_spawn [random <seed> | at <x> <y> <z> [yaw]]";
    let num = |raw: &String| {
        raw.parse::<f32>()
            .map_err(|_| format!("{USAGE} (got `{raw}`)"))
    };
    match args.first().map(String::as_str) {
        None => Ok(SpawnPick::Seeded(0)),
        Some("random") => {
            let [_, seed] = args else {
                return Err(USAGE.into());
            };
            seed.parse::<u64>()
                .map(SpawnPick::Seeded)
                .map_err(|_| format!("{USAGE} (got `{seed}`)"))
        }
        Some("at") if matches!(args.len(), 4 | 5) => Ok(SpawnPick::At {
            origin: [num(&args[1])?, num(&args[2])?, num(&args[3])?],
            yaw: args.get(4).map(num).transpose()?.unwrap_or(0.0),
        }),
        Some(_) => Err(USAGE.into()),
    }
}

/// Faith Runner's controls and temporary course or mode messages.
pub(crate) fn update_faith_overlay(
    mode: Res<frame::FaithMode>,
    pad: Res<frame::NativeGamepadInput>,
    mut hud: Query<(&mut Text, &mut Visibility), (With<FaithHud>, Without<FaithFlash>)>,
    mut flash: Query<(&mut Text, &mut Visibility, &mut TextColor), With<FaithFlash>>,
) {
    for (mut text, mut visibility) in &mut hud {
        *visibility = if mode.active { Visibility::Visible } else { Visibility::Hidden };
        let controls = match (mode.webs, pad.connected) {
            (true, true) => "SWING | RT web / fling | RB zip | A jump off wall | B slide | D-pad down exit",
            (true, false) => "SWING | RMB/E web / fling | R zip | Space jump off wall | Shift roll",
            (false, true) => "FAITH | A jump/vault/wallrun | B slide | Y 180 | X kick | D-pad down exit",
            (false, false) => "FAITH | Space jump/vault/wallrun | Shift slide | Q 180 | F kick",
        };
        let trial = match (mode.timer, mode.best) {
            (Some(time), _) => format!(" | {}", render_anim::faith::clock(time)),
            (None, Some(best)) => format!(" | best {}", render_anim::faith::clock(best)),
            (None, None) => String::new(),
        };
        **text = format!("{controls}{trial}");
    }
    let shown = mode.flash.as_ref().filter(|(_, age)| mode.active && *age < FAITH_FLASH_SECS);
    for (mut text, mut visibility, mut colour) in &mut flash {
        let Some((label, age)) = shown else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let age = age.max(0.0);
        *visibility = Visibility::Visible;
        if **text != *label {
            **text = label.clone();
        }
        // Full for half the time, then fading out.
        let fade = (2.0 * (1.0 - age / FAITH_FLASH_SECS)).min(1.0);
        colour.0 = Color::srgba(1.0, 1.0, 1.0, 0.9 * fade);
    }
}

const FAITH_FLASH_SECS: f32 = 1.4;

pub(crate) fn update_skate_overlay(
    mode: Res<frame::SkateMode>,
    ssx: Option<Res<frame::SsxMode>>,
    pad: Res<frame::NativeGamepadInput>,
    mut hud: Query<(&mut Text, &mut Visibility), With<SkateHud>>,
) {
    // SSX shares the bar.
    if let Some(ssx) = ssx.filter(|ssx| !ssx.hud.is_empty() && !mode.active && !mode.entering) {
        for (mut text, mut visibility) in &mut hud {
            *visibility = Visibility::Visible;
            if **text != ssx.hud {
                **text = ssx.hud.clone();
            }
        }
        return;
    }
    // J toggles the board only in Minecraft; elsewhere it is a menu entry.
    let off = if sim::voxel::active() { "J: get off" } else { "N > SPECIAL > Exit" };
    for (mut text, mut visibility) in &mut hud {
        *visibility = if mode.active || mode.entering {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        **text = if mode.entering && !mode.preloaded {
            "SKATE | Loading...".into()
        } else if pad.connected {
            format!("SKATE | A push | L stick steer | R stick flick tricks | LT/RT grab | Start pause | D-pad down exit")
        } else {
            format!("SKATE | W push | S brake | A/D steer | arrows flick (Down, Up: ollie) | Q/E grab | {off}")
        };
    }
}


/// SSX's trick callouts (centre): the trick in the air, then the landing.
#[derive(Component)]
pub(crate) struct SsxCallout;
#[derive(Component)]
pub(crate) struct SsxTrickText;
#[derive(Component)]
pub(crate) struct SsxLandedText;

pub(crate) fn update_ssx_callouts(
    ssx: Option<Res<frame::SsxMode>>,
    mut callout: Query<&mut Visibility, With<SsxCallout>>,
    mut trick: Query<&mut Text, (With<SsxTrickText>, Without<SsxLandedText>)>,
    mut landed: Query<(&mut Text, &mut TextColor, &mut TextFont), (With<SsxLandedText>, Without<SsxTrickText>)>,
) {
    let Some(ssx) = ssx else { return };
    let shown = ssx.active && (!ssx.trick.is_empty() || ssx.landed.is_some());
    for mut v in &mut callout {
        *v = if shown { Visibility::Visible } else { Visibility::Hidden };
    }
    for mut text in &mut trick {
        let want = if ssx.trick.is_empty() {
            String::new()
        } else {
            format!("{}  {}", ssx.trick, ssx.trick_points)
        };
        if **text != want {
            **text = want;
        }
    }
    for (mut text, mut colour, mut font) in &mut landed {
        let Some((label, age, big)) = ssx.landed.as_ref() else {
            if !text.is_empty() {
                **text = String::new();
            }
            continue;
        };
        if **text != *label {
            **text = label.clone();
        }
        // Pops in large, settles, then fades out.
        let pop = 1.0 + 0.35 * (1.0 - (age / 0.15).min(1.0));
        let base = if *big { 52.0 } else { 40.0 };
        font.font_size = FontSize::Px(base * pop);
        let fade = (2.0 * (1.0 - age / 2.2)).clamp(0.0, 1.0);
        let rgb = if label == "BAILED" {
            (1.0, 0.35, 0.3)
        } else if *big {
            (1.0, 0.82, 0.25)
        } else {
            (1.0, 1.0, 1.0)
        };
        colour.0 = Color::srgba(rgb.0, rgb.1, rgb.2, fade);
    }
}

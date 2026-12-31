//! Glue from `GameSettings` to the "Extras" features that live in the render
//! crates, plus their console commands.

use bevy::prelude::*;
use render_frontend::adapters::anim::third_person::set_cg_third_person;
use render_frontend::adapters::anim::view_kick::CgGunOffset;

use crate::ConsoleCommand;

/// Marks the host's player as in third person on the frames they see
/// themselves (the setting, skateboard, web swing), so a killcam of those
/// frames replays in third person.
pub(crate) fn record_third_person(
    authority: Option<ResMut<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    settings: Res<frame::GameSettings>,
    skate: Option<Res<frame::SkateMode>>,
    faith: Option<Res<frame::FaithMode>>,
    ssx: Option<Res<frame::SsxMode>>,
) {
    let Some(mut authority) = authority else {
        return;
    };
    let on = settings.third_person
        || skate.is_some_and(|s| s.active)
        || ssx.is_some_and(|s| s.active)
        || faith.is_some_and(|f| f.enabled && (f.third_person || f.webs));
    let recorded = authority
        .0
        .player(local.0)
        .is_some_and(|ps| ps.link_flags & playerstate_iw4::LINK_FLAGS_JMOD_THIRD_PERSON != 0);
    if recorded != on {
        authority.0.set_recorded_third_person(local.0, on);
    }
}

pub(crate) fn sync_extras(
    settings: Res<frame::GameSettings>,
    menu: Res<crate::sandbox_menu::SpawnMenu>,
    mut extras: ResMut<frame::ViewExtras>,
    mut gun: ResMut<CgGunOffset>,
) {
    let preview = menu.skin_preview();
    set_cg_third_person(
        settings.third_person || preview || extras.force_third_person || crate::studio::photo_active(),
    );
    if extras.skin_preview != preview {
        extras.skin_preview = preview;
    }
    if !settings.is_changed() {
        return;
    }
    let [x, y, z] = settings.gun_offset;
    *gun = CgGunOffset { x, y, z };
}

/// The HUD style (`frame::HUD_STYLES`) a console command names.
pub(crate) fn hud_style_command(name: &str) -> Option<u8> {
    HUD_STYLE_COMMANDS
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, style)| *style)
}

/// Commands that change the HUD style, as Options does.
pub(crate) const HUD_STYLE_COMMANDS: [(&str, u8); 6] = [
    ("autohud", 0),
    ("pchud", 1),
    ("x360", 2),
    ("xbox", 2),
    ("ps3", 3),
    ("playstation", 3),
];

/// `thirdperson [on|off]` — bare toggles; persists like the menu option.
pub(crate) fn route_extras_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut settings: ResMut<frame::GameSettings>,
    mut extras: ResMut<frame::ViewExtras>,
) {
    for cmd in events.read() {
        if cmd.name == "freelook" {
            let values: Vec<f32> = cmd.args.iter().filter_map(|a| a.parse().ok()).collect();
            extras.free_look_pinned = match values[..] {
                [yaw, pitch] => Some([yaw, pitch]),
                _ => None,
            };
            continue;
        }
        if cmd.name == "r_renderscale" {
            if let Some(value) = cmd.args.first().and_then(|v| v.parse::<f32>().ok()) {
                settings.render_scale = value.clamp(
                    frame::GameSettings::RENDER_SCALE_MIN,
                    frame::GameSettings::RENDER_SCALE_MAX,
                );
            }
            continue;
        }
        if cmd.name == "norecoil" {
            extras.no_recoil = match cmd.args.first().map(String::as_str) {
                Some("on" | "1") => true,
                Some("off" | "0") => false,
                _ => !extras.no_recoil,
            };
            continue;
        }
        if cmd.name == "inspect" {
            const NAMES: [&str; 8] = [
                "side",
                "optic",
                "mag",
                "underside",
                "muzzle",
                "close",
                "toss",
                "chamber",
            ];
            extras.inspect_pick = cmd
                .args
                .first()
                .and_then(|name| NAMES.iter().position(|n| n == name))
                .map_or(0, |i| i as u8 + 1);
            extras.inspect_seq = extras.inspect_seq.wrapping_add(1);
            continue;
        }
        if let Some(style) = hud_style_command(&cmd.name) {
            settings.hud_style = style;
            settings.touch();
            continue;
        }
        // `zombieshud [name] [on|off]`: whose HUD Zombies has, by its name in
        // the settings file, and whether every other mode has it too.
        if cmd.name == "zombieshud" {
            for word in &cmd.args {
                match word.as_str() {
                    "on" | "off" => settings.zombies_hud_everywhere = word == "on",
                    name => match frame::ZOMBIES_HUDS.iter().position(|(_, own)| *own == name) {
                        Some(index) => settings.zombies_hud = index as u8,
                        None => diag::warn!(
                            Ui,
                            "zombieshud: `{name}` is none of {:?}",
                            frame::ZOMBIES_HUDS.map(|(_, own)| own)
                        ),
                    },
                }
            }
            settings.touch();
            continue;
        }
        if cmd.name != "thirdperson" {
            continue;
        }
        let on = match cmd.args.first().map(String::as_str) {
            Some("on" | "1") => true,
            Some("off" | "0") => false,
            _ => !settings.third_person,
        };
        settings.third_person = on;
        settings.touch();
    }
}

/// Prediction steps its own copy of the sim and never receives the actions
/// that set physics or cheats, so copy them over from the authority world.
pub(crate) fn mirror_prediction_tweaks(
    authority: Option<Res<net::AuthorityWorld>>,
    prediction: Option<ResMut<net::ClientPredictionState>>,
    local: Res<net::LocalPresentClient>,
) {
    let (Some(authority), Some(mut prediction)) = (authority, prediction) else {
        return;
    };
    let physics = authority.0.physics();
    let cheats = authority
        .0
        .client_meta(local.0)
        .map(|meta| meta.cheats)
        .unwrap_or_default();
    let predicted = prediction.0.world();
    let physics_stale = predicted.physics() != physics;
    let cheats_stale = predicted
        .client_meta(local.0)
        .is_some_and(|meta| meta.cheats != cheats);
    if physics_stale {
        prediction.0.world_mut().set_physics(physics);
    }
    if cheats_stale {
        prediction.0.world_mut().set_client_cheats(local.0, cheats);
    }
}

/// Trickshot helpers: saved spots to return to (three slots), and bots
/// brought in front of you or to where you aim.
#[derive(Resource, Default)]
pub(crate) struct SavedPosition(pub(crate) [Option<([f32; 3], [f32; 3])>; SAVE_SLOTS]);

pub(crate) const SAVE_SLOTS: usize = 3;

/// `savepos 2` / `loadpos 2`: the slot named, 1-based; bare means slot 1.
fn save_slot(args: &[String]) -> Option<usize> {
    match args.first() {
        None => Some(0),
        Some(arg) => arg
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=SAVE_SLOTS).contains(n))
            .map(|n| n - 1),
    }
}

/// How far the crosshair trace reaches, and how far short of the hit the
/// bots stand so they are not inside the wall.
const CROSSHAIR_RANGE: f32 = 8192.0;
const CROSSHAIR_STANDOFF: f32 = 24.0;

/// Where the crosshair lands on the world: a trace from the eye along the view.
fn crosshair_point(world: &sim::SimWorld, ps: &playerstate_iw4::PlayerState) -> Option<[f32; 3]> {
    let [pitch, yaw, _] = ps.viewangles;
    let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
    let dir = [pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin()];
    let eye = [ps.origin[0], ps.origin[1], ps.origin[2] + ps.view_height_current];
    let end = std::array::from_fn(|i| eye[i] + dir[i] * CROSSHAIR_RANGE);
    let trace = world.trace_world(eye, end, [0.0; 3], [0.0; 3], sim::MASK_PLAYER_SOLID);
    let hit = CROSSHAIR_RANGE * trace.fraction;
    // Nothing in range, or a wall right in the player's face: the bots would
    // land on the player.
    if !(trace.fraction < 1.0) || hit < CROSSHAIR_MIN_DISTANCE {
        return None;
    }
    let reach = hit - CROSSHAIR_STANDOFF;
    let point: [f32; 3] = std::array::from_fn(|i| eye[i] + dir[i] * reach);
    // Stand them on the floor under the aim point, so a wall or sky-high
    // hit does not leave them hanging in the air.
    let below = [point[0], point[1], point[2] - CROSSHAIR_FLOOR_DROP];
    let down = world.trace_world(point, below, [0.0; 3], [0.0; 3], sim::MASK_PLAYER_SOLID);
    let floor = point[2] - CROSSHAIR_FLOOR_DROP * down.fraction;
    Some([point[0], point[1], floor + 2.0])
}

/// Closer than this the aim point is the player's own spot.
const CROSSHAIR_MIN_DISTANCE: f32 = 64.0;
/// How far below the aim point to look for a floor.
const CROSSHAIR_FLOOR_DROP: f32 = 1024.0;

pub(crate) fn route_trickshot_commands(
    mut events: MessageReader<ConsoleCommand>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    authority: Option<Res<net::AuthorityWorld>>,
    mut saved: ResMut<SavedPosition>,
    mut queue: ResMut<crate::ConsoleQueue>,
) {
    for cmd in events.read() {
        let alive = presented.alive_player(local.0);
        match cmd.name.as_str() {
            "savepos" => {
                let Some(slot) = save_slot(&cmd.args) else {
                    diag::warn!(Console, "savepos: slot must be 1..{SAVE_SLOTS}");
                    continue;
                };
                if let Some(ps) = alive {
                    saved.0[slot] = Some((ps.origin, ps.viewangles));
                    diag::info!(Console, "savepos {}: {:?}", slot + 1, ps.origin);
                }
            }
            "loadpos" => {
                let Some(slot) = save_slot(&cmd.args) else {
                    diag::warn!(Console, "loadpos: slot must be 1..{SAVE_SLOTS}");
                    continue;
                };
                if let Some(([x, y, z], [pitch, yaw, _])) = saved.0[slot] {
                    // `&`: the teleport must not hold the console queue that
                    // every menu row runs through.
                    queue.push_line(&format!("move {x} {y} {z} {yaw} {pitch} &"));
                } else {
                    diag::info!(Console, "loadpos {}: nothing saved", slot + 1);
                }
            }
            "bottome" => {
                if let Some(ps) = alive {
                    let yaw = ps.viewangles[1].to_radians();
                    let [x, y, z] = ps.origin;
                    let (ahead_x, ahead_y) = (x + yaw.cos() * 96.0, y + yaw.sin() * 96.0);
                    queue.push_line(&format!("bot tp all {ahead_x} {ahead_y} {z}"));
                }
            }
            "botcrosshair" => {
                let (Some(ps), Some(world)) = (alive, authority.as_deref()) else {
                    diag::info!(Console, "botcrosshair: needs a live player on a listen host");
                    continue;
                };
                let Some([x, y, z]) = crosshair_point(&world.0, ps) else {
                    diag::info!(Console, "botcrosshair: aim at a spot between 64 and 8192 units away");
                    continue;
                };
                // Face the bots back toward the player.
                let facing = (ps.origin[1] - y).atan2(ps.origin[0] - x).to_degrees();
                queue.push_line(&format!("bot tp all {x} {y} {z} {facing}"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod hud_style_tests {
    #[test]
    fn every_hud_style_has_a_command() {
        for style in 0..frame::HUD_STYLES.len() as u8 {
            assert!(super::HUD_STYLE_COMMANDS.iter().any(|(_, s)| *s == style));
        }
        assert_eq!(super::hud_style_command("ps3"), Some(3));
        assert_eq!(super::hud_style_command("x360"), Some(2));
        assert_eq!(super::hud_style_command("thirdperson"), None);
    }
}

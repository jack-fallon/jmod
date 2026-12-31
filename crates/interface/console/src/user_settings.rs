use std::{fs, path::PathBuf};

use bevy::{
    audio::{AudioSink, AudioSinkPlayback, GlobalVolume, Volume},
    input::{ButtonInput, keyboard::KeyCode, mouse::MouseButton},
    prelude::*,
};

use crate::{BindButton, KeyBinds, display_button};

const SETTINGS_HEADER: &str = "// jmod user settings v5";
/// The same version as written before the rename.
const OLD_SETTINGS_HEADER: &str = "// IW4L user settings v5";

#[derive(Resource, Default)]
pub(crate) struct PendingMenuBinding {
    id: Option<u32>,
    armed: bool,
}

#[derive(Resource, Default)]
pub(crate) struct UserSettingsPersistence {
    path: Option<PathBuf>,
    last_payload: Option<String>,
}

#[derive(Resource)]
pub(crate) struct AppliedMasterVolume(f32);

pub(crate) fn load_user_settings(
    identity: Res<ui::LaunchIdentity>,
    mut settings: ResMut<frame::GameSettings>,
    mut binds: ResMut<KeyBinds>,
    mut persistence: ResMut<UserSettingsPersistence>,
) {
    let Some(path) = settings_path(&identity.artifacts) else {
        warn!("no HOME or XDG_CONFIG_HOME; user settings are session-only");
        return;
    };
    persistence.path = Some(path.clone());
    match fs::read_to_string(&path) {
        Ok(source) => parse_settings(&source, &mut settings, &mut binds),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            // Do not replace settings we could not read with session defaults.
            persistence.path = None;
            warn!(
                "could not read {}: {error}; user settings are session-only, file preserved",
                path.display()
            );
        }
    }
    settings.sanitize();
    persistence.last_payload = Some(serialize_settings(&settings, &binds));
}

pub(crate) fn consume_menu_binding(
    mut intents: MessageReader<ui::UiIntent>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut pending: ResMut<PendingMenuBinding>,
    mut binds: ResMut<KeyBinds>,
    mut view: ResMut<ui::BindingView>,
) {
    let mut began = false;
    for intent in intents.read() {
        if let ui::UiIntent::BeginBinding { id } = intent {
            pending.id = Some(*id);
            pending.armed = false;
            began = true;
        }
    }
    let Some(id) = pending.id else { return };
    if began || !pending.armed {
        pending.armed = true;
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        pending.id = None;
        pending.armed = false;
        view.listening = None;
        view.revision = view.revision.wrapping_add(1);
        return;
    }
    // Backspace or Delete takes the action's buttons away.
    if keys.any_just_pressed([KeyCode::Backspace, KeyCode::Delete]) {
        binds.clear_command(id);
        pending.id = None;
        pending.armed = false;
        view.listening = None;
        view.revision = view.revision.wrapping_add(1);
        return;
    }
    let button = keys
        .get_just_pressed()
        .copied()
        .map(BindButton::Key)
        .next()
        .or_else(|| {
            mouse
                .get_just_pressed()
                .copied()
                .map(BindButton::Mouse)
                .next()
        })
        .or_else(|| crate::binds::wheel_turned().map(BindButton::Wheel));
    let Some(button) = button else { return };
    binds.add(button, id);
    pending.id = None;
    pending.armed = false;
    view.listening = None;
    view.revision = view.revision.wrapping_add(1);
}

pub(crate) fn sync_binding_view(binds: Res<KeyBinds>, mut view: ResMut<ui::BindingView>) {
    if !binds.is_changed() {
        return;
    }
    let ids: std::collections::BTreeSet<u32> = binds.iter_all().map(|(_, id)| id).collect();
    view.chords.clear();
    for id in ids {
        let names: Vec<String> = binds
            .names(id)
            .iter()
            .filter_map(|name| crate::binds::parse_button_name(name)?.first().copied())
            .map(crate::binds::button_label)
            .collect();
        view.chords.insert(id, names.join(" OR "));
    }
    view.revision = view.revision.wrapping_add(1);
}

pub(crate) fn apply_master_volume(
    settings: Res<frame::GameSettings>,
    mut global: ResMut<GlobalVolume>,
    mut sinks: Query<&mut AudioSink>,
    applied: Option<ResMut<AppliedMasterVolume>>,
    mut commands: Commands,
) {
    if !settings.is_changed() {
        return;
    }
    let previous = applied.as_ref().map_or(1.0, |value| value.0);
    let next = frame::effective_master_volume(&settings);
    global.volume = Volume::Linear(next);
    for mut sink in &mut sinks {
        let base = if previous > f32::EPSILON {
            sink.volume().to_linear() / previous
        } else {
            sink.volume().to_linear()
        };
        sink.set_volume(Volume::Linear(base * next));
    }
    if let Some(mut applied) = applied {
        applied.0 = next;
    } else {
        commands.insert_resource(AppliedMasterVolume(next));
    }
}

pub(crate) fn sync_player_name(
    settings: Res<frame::GameSettings>,
    mut installed: MessageReader<frame::MatchInstalled>,
    local: Option<Res<net::LocalPresentClient>>,
    mut inbox: Option<ResMut<net::ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    profile: Option<Res<frame::PlayerProfile>>,
) {
    let installed_now = installed.read().next().is_some();
    // The Player screen's clan tag rides in the name, as MW2 shows it.
    let profile_changed = profile.as_ref().is_some_and(|profile| profile.is_changed());
    // A joiner installs the match before the host assigns its client id; a
    // name queued then goes out under the default id and never arrives, so
    // send it again once the id changes.
    let local_changed = local.as_ref().is_some_and(|local| local.is_changed());
    if !settings.is_changed() && !installed_now && !local_changed && !profile_changed {
        return;
    }
    let (Some(local), Some(inbox)) = (local, inbox.as_deref_mut()) else {
        return;
    };
    let request_id = seq.allocate();
    if let Err(error) = inbox.push(
        local.0,
        sim::ClientAction::SetName {
            request_id,
            name: entity_iw4::pack_client_state_name(&profile.as_ref().map_or_else(
                || settings.player_name.clone(),
                |profile| profile.shown_name(&settings.player_name),
            )),
        },
    ) {
        diag::warn!(
            Console,
            "name: request_id={request_id} not queued — {error}"
        );
    }
}

pub(crate) fn save_user_settings(
    settings: Res<frame::GameSettings>,
    binds: Res<KeyBinds>,
    mut persistence: ResMut<UserSettingsPersistence>,
) {
    if !settings.is_changed() && !binds.is_changed() {
        return;
    }
    let payload = serialize_settings(&settings, &binds);
    if persistence.last_payload.as_deref() == Some(payload.as_str()) {
        return;
    }
    let Some(path) = persistence.path.clone() else {
        return;
    };
    let Some(parent) = path.parent() else { return };
    if let Err(error) = fs::create_dir_all(parent) {
        warn!("could not create {}: {error}", parent.display());
        return;
    }
    let temporary = path.with_extension("cfg.tmp");
    if let Err(error) =
        fs::write(&temporary, payload.as_bytes()).and_then(|()| fs::rename(&temporary, &path))
    {
        warn!("could not atomically save {}: {error}", path.display());
        return;
    }
    persistence.last_payload = Some(payload);
}

pub(crate) fn settings_path(artifacts: &std::path::Path) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("JMOD_SETTINGS_PATH") {
        return Some(PathBuf::from(path));
    }
    Some(diag::home::beside(artifacts, diag::home::SETTINGS).join("settings.cfg"))
}

fn serialize_settings(settings: &frame::GameSettings, binds: &KeyBinds) -> String {
    let safe_name = settings.player_name.replace(['\n', '\r', '='], " ");
    let mut lines = vec![
        SETTINGS_HEADER.to_owned(),
        format!(
            "resolution={}x{}",
            settings.resolution.width, settings.resolution.height
        ),
        format!("fullscreen={}", settings.fullscreen),
        format!("vsync={}", settings.vsync),
        format!("render_scale={:.2}", settings.render_scale),
        format!("shadows={}", settings.shadows),
        format!("depth_of_field={}", settings.depth_of_field),
        format!("glow={}", settings.glow),
        format!("dynamic_lights={}", settings.dynamic_lights),
        format!("model_detail={}", settings.model_detail.as_str()),
        format!("fov={:.0}", settings.fov),
        format!("master_volume={:.3}", settings.master_volume),
        format!("sensitivity={:.3}", settings.sensitivity),
        format!("invert_mouse={}", settings.invert_mouse),
        format!("raw_mouse={}", settings.raw_mouse),
        format!("ads_hold={}", settings.ads_hold),
        format!("third_person={}", settings.third_person),
        format!("viewmodel_fov={:.0}", settings.viewmodel_fov),
        format!("hit_markers={}", settings.hit_markers),
        format!("hit_sound={}", settings.hit_sound),
        format!("kill_sound={}", settings.kill_sound),
        format!("damage_numbers={}", settings.damage_numbers),
        format!("hud_scale={:.2}", settings.hud_scale),
        format!("show_minimap={}", settings.show_minimap),
        format!("show_killfeed={}", settings.show_killfeed),
        format!("codol_language={}", if settings.codol_chinese { "zh" } else { "en" }),
        format!(
            "zombies_hud={}",
            frame::ZOMBIES_HUDS.get(usize::from(settings.zombies_hud)).unwrap_or(&frame::ZOMBIES_HUDS[0]).1
        ),
        format!("zombies_hud_everywhere={}", settings.zombies_hud_everywhere),
        format!("controller_prompts={}", settings.controller_prompts),
        format!("hud_style={}", settings.hud_style),
        format!("menu_theme={}", settings.menu_theme),
        format!(
            "hud_colors={}",
            settings.hud_colors.map(|c| c.to_string()).join(",")
        ),
        format!(
            "killfeed_colors={}",
            settings.killfeed_colors.map(|c| c.to_string()).join(",")
        ),
        format!("pad_layout={}", settings.pad_layout),
        format!("pad_stick_layout={}", settings.pad_stick_layout),
        format!("pad_sensitivity={:.2}", settings.pad_sensitivity),
        format!("pad_ads_sensitivity={:.2}", settings.pad_ads_sensitivity),
        format!("pad_invert={}", settings.pad_invert),
        format!("pad_curve={}", settings.pad_curve),
        format!("pad_acceleration={}", settings.pad_acceleration),
        format!("pad_aim_assist={}", settings.pad_aim_assist),
        format!("pad_aim_strength={}", settings.pad_aim_strength),
        format!("pad_vibration={}", settings.pad_vibration),
        format!("pad_deadzone_left={:.2}", settings.pad_deadzone_left),
        format!("pad_deadzone_right={:.2}", settings.pad_deadzone_right),
        format!("ui_font={}", settings.ui_font.replace(['\n', '\r'], " ")),
        format!("ui_font_size={}", settings.ui_font_size),
        format!("font_hud={}", settings.font_hud.replace(['\n', '\r'], " ")),
        format!(
            "font_scoreboard={}",
            settings.font_scoreboard.replace(['\n', '\r'], " ")
        ),
        format!(
            "font_popups={}",
            settings.font_popups.replace(['\n', '\r'], " ")
        ),
        format!(
            "crosshair={} {} {:.1} {:.1} {:.1} {} {}",
            settings.crosshair.style,
            settings.crosshair.color,
            settings.crosshair.size,
            settings.crosshair.thickness,
            settings.crosshair.gap,
            settings.crosshair.outline,
            settings.crosshair.dynamic
        ),
        format!(
            "gun_offset={:.1} {:.1} {:.1}",
            settings.gun_offset[0], settings.gun_offset[1], settings.gun_offset[2]
        ),
        format!("player_name={safe_name}"),
        format!(
            "bot_models={}",
            if settings.bot_models {
                "custom"
            } else {
                "default"
            }
        ),
        format!("bot_model_games={}", settings.bot_model_games),
        format!("bot_model_faction={}", settings.bot_model_faction),
        format!("bot_model_kind={}", settings.bot_model_kind),
        format!("bot_model_pack={}", settings.bot_model_pack),
        "unbindall".to_owned(),
    ];
    lines.push("unbindall".to_owned());
    lines.extend(binds.list_lines());
    lines.push("unbindsandbox".to_owned());
    lines.extend(binds.sandbox_lines());
    lines.push(String::new());
    lines.join("\n")
}

fn parse_settings(source: &str, settings: &mut frame::GameSettings, binds: &mut KeyBinds) {
    let mut bind_script = String::new();
    for raw in source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("bind ") || line == "unbindall" || line == "unbindsandbox" {
            bind_script.push_str(line);
            bind_script.push('\n');
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warn!("ignored malformed setting line: {line}");
            continue;
        };
        match key {
            "resolution" => {
                if let Some((w, h)) = value.split_once('x')
                    && let (Ok(width), Ok(height)) = (w.parse(), h.parse())
                {
                    settings.resolution = frame::DisplayResolution::new(width, height);
                }
            }
            "fullscreen" => {
                if let Ok(value) = value.parse() {
                    settings.fullscreen = value;
                }
            }
            "vsync" => {
                if let Ok(value) = value.parse() {
                    settings.vsync = value;
                }
            }
            "render_scale" => {
                if let Ok(value) = value.parse() {
                    settings.render_scale = value;
                }
            }
            "shadows" => {
                if let Ok(value) = value.parse() {
                    settings.shadows = value;
                }
            }
            "depth_of_field" => {
                if let Ok(value) = value.parse() {
                    settings.depth_of_field = value;
                }
            }
            "glow" => {
                if let Ok(value) = value.parse() {
                    settings.glow = value;
                }
            }
            "dynamic_lights" => {
                if let Ok(value) = value.parse() {
                    settings.dynamic_lights = value;
                }
            }
            "model_detail" => {
                if let Some(value) = frame::ModelDetail::parse(value) {
                    settings.model_detail = value;
                }
            }
            "master_volume" => {
                if let Ok(value) = value.parse() {
                    settings.master_volume = value;
                }
            }
            "fov" => {
                if let Ok(value) = value.parse() {
                    settings.fov = value;
                }
            }
            "sensitivity" => {
                if let Ok(value) = value.parse() {
                    settings.sensitivity = value;
                }
            }
            "invert_mouse" => {
                if let Ok(value) = value.parse() {
                    settings.invert_mouse = value;
                }
            }
            "raw_mouse" => {
                if let Ok(value) = value.parse() {
                    settings.raw_mouse = value;
                }
            }
            "ads_hold" => {
                if let Ok(value) = value.parse() {
                    settings.ads_hold = value;
                }
            }
            "third_person" => {
                if let Ok(value) = value.parse() {
                    settings.third_person = value;
                }
            }
            "hit_markers" => {
                if let Ok(value) = value.parse() {
                    settings.hit_markers = value;
                }
            }
            "hit_sound" => {
                if let Ok(value) = value.parse() {
                    settings.hit_sound = value;
                }
            }
            "kill_sound" => {
                if let Ok(value) = value.parse() {
                    settings.kill_sound = value;
                }
            }
            "crosshair" => {
                let parts: Vec<&str> = value.split_whitespace().collect();
                if let [style, color, size, thickness, gap, outline, dynamic] = parts[..]
                    && let (Ok(style), Ok(color), Ok(size), Ok(thickness), Ok(gap)) = (
                        style.parse(),
                        color.parse(),
                        size.parse(),
                        thickness.parse(),
                        gap.parse(),
                    )
                {
                    settings.crosshair = frame::Crosshair {
                        style,
                        color,
                        size,
                        thickness,
                        gap,
                        outline: outline == "true",
                        dynamic: dynamic == "true",
                    };
                }
            }
            "hud_scale" => {
                if let Ok(value) = value.parse() {
                    settings.hud_scale = value;
                }
            }
            "show_minimap" => {
                if let Ok(value) = value.parse() {
                    settings.show_minimap = value;
                }
            }
            "ui_font" => settings.ui_font = value.to_owned(),
            "ui_font_size" => {
                if let Ok(index) = value.parse::<u8>() {
                    settings.ui_font_size = index.min(frame::UI_FONT_SIZES.len() as u8 - 1);
                }
            }
            "font_hud" => settings.font_hud = value.to_owned(),
            "font_scoreboard" => settings.font_scoreboard = value.to_owned(),
            "font_popups" => settings.font_popups = value.to_owned(),
            "controller_prompts" => {
                if let Ok(value) = value.parse() {
                    settings.controller_prompts = value;
                }
            }
            "hud_style" => {
                if let Ok(value) = value.parse() {
                    settings.hud_style = value;
                }
            }
            "menu_theme" => {
                if let Ok(value) = value.parse() {
                    settings.menu_theme = value;
                }
            }
            "hud_colors" => {
                for (slot, value) in settings.hud_colors.iter_mut().zip(value.split(',')) {
                    if let Ok(value) = value.trim().parse() {
                        *slot = value;
                    }
                }
            }
            "killfeed_colors" => {
                for (slot, value) in settings.killfeed_colors.iter_mut().zip(value.split(',')) {
                    if let Ok(value) = value.trim().parse() {
                        *slot = value;
                    }
                }
            }
            "pad_layout" => {
                if let Ok(value) = value.parse() {
                    settings.pad_layout = value;
                }
            }
            "pad_stick_layout" => {
                if let Ok(value) = value.parse() {
                    settings.pad_stick_layout = value;
                }
            }
            "pad_sensitivity" => {
                if let Ok(value) = value.parse() {
                    settings.pad_sensitivity = value;
                }
            }
            "pad_ads_sensitivity" => {
                if let Ok(value) = value.parse() {
                    settings.pad_ads_sensitivity = value;
                }
            }
            "pad_invert" => {
                if let Ok(value) = value.parse() {
                    settings.pad_invert = value;
                }
            }
            "pad_curve" => {
                if let Ok(value) = value.parse() {
                    settings.pad_curve = value;
                }
            }
            "pad_acceleration" => {
                if let Ok(value) = value.parse() {
                    settings.pad_acceleration = value;
                }
            }
            "pad_aim_assist" => {
                if let Ok(value) = value.parse() {
                    settings.pad_aim_assist = value;
                }
            }
            "pad_aim_strength" => {
                if let Ok(value) = value.parse() {
                    settings.pad_aim_strength = value;
                }
            }
            "pad_vibration" => {
                if let Ok(value) = value.parse() {
                    settings.pad_vibration = value;
                }
            }
            "pad_deadzone_left" => {
                if let Ok(value) = value.parse() {
                    settings.pad_deadzone_left = value;
                }
            }
            "pad_deadzone_right" => {
                if let Ok(value) = value.parse() {
                    settings.pad_deadzone_right = value;
                }
            }
            "show_killfeed" => {
                if let Ok(value) = value.parse() {
                    settings.show_killfeed = value;
                }
            }
            // `bo1` once was all that was not jmod's: the map's own.
            "zombies_hud" => {
                settings.zombies_hud = frame::ZOMBIES_HUDS.iter().position(|(_, name)| *name == value.trim()).unwrap_or(0) as u8;
            }
            "zombies_hud_everywhere" => settings.zombies_hud_everywhere = value.trim() == "true",
            "codol_language" => settings.codol_chinese = value.trim() == "zh",
            "damage_numbers" => {
                if let Ok(value) = value.parse() {
                    settings.damage_numbers = value;
                }
            }
            "viewmodel_fov" => {
                if let Ok(value) = value.parse() {
                    settings.viewmodel_fov = value;
                }
            }
            "gun_offset" => {
                let axes: Vec<f32> = value
                    .split_whitespace()
                    .filter_map(|axis| axis.parse().ok())
                    .collect();
                if let [x, y, z] = axes[..] {
                    settings.gun_offset = [x, y, z];
                }
            }
            "player_name" => settings.player_name = value.to_owned(),
            "bot_models" => match value.to_ascii_lowercase().as_str() {
                "custom" | "true" | "1" => settings.bot_models = true,
                "default" | "false" | "0" => settings.bot_models = false,
                _ => {}
            },
            "bot_model_games" => {
                if let Ok(value) = value.parse() {
                    settings.bot_model_games = value;
                }
            }
            "bot_model_faction" => {
                if let Ok(value) = value.parse::<u8>() {
                    settings.bot_model_faction = value.min(2);
                }
            }
            "bot_model_kind" => {
                if let Ok(value) = value.parse::<usize>() {
                    settings.bot_model_kind = value.min(outfits::BOT_POOL_KINDS.len() - 1) as u8;
                }
            }
            "bot_model_pack" => {
                if let Ok(value) = value.parse::<usize>() {
                    settings.bot_model_pack = value.min(outfits::BOT_PACKS.len()) as u8;
                }
            }
            _ => warn!("ignored unknown setting `{key}`"),
        }
    }
    if !bind_script.is_empty() {
        let warnings = binds.apply_config_script(&bind_script);
        for warning in warnings {
            warn!("settings bind: {warning}");
        }
    }
    if source
        .lines()
        .next()
        .is_some_and(|line| line.trim() == "// IW4L user settings v1")
        && binds.get(BindButton::Key(KeyCode::Digit4)).is_none()
        && !binds.iter().any(|(_, id)| id == 21)
    {
        binds.set(BindButton::Key(KeyCode::Digit4), 21);
    }
    // Saved binds from before the NX1 equipment slot: 5 throws it.
    if binds.get(BindButton::Key(KeyCode::Digit5)).is_none()
        && !binds.iter().any(|(_, id)| id == 15)
    {
        binds.set(BindButton::Key(KeyCode::Digit5), 15);
    }
    let screenshot_key = BindButton::Key(KeyCode::F12);
    if !source.lines().any(|line| line.trim() == SETTINGS_HEADER || line.trim() == OLD_SETTINGS_HEADER)
        && binds.get(screenshot_key).is_none()
        && !binds.iter_all().any(|(_, id)| id == ui::SCREENSHOT_BIND)
    {
        binds.set(screenshot_key, ui::SCREENSHOT_BIND);
    }
}

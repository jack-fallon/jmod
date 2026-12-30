//! jmod's own menu screens and look: the main menu, Create Game, the lobby
//! and the retail-styled widgets. Future Warfare has its own versions of each
//! (in `screens` and `future_warfare`); those hand over to these unless the
//! build runs as Future Warfare.

use super::*;
use crate::model::WidgetAnimation;

pub(super) fn rewrite_main(mut screen: Screen, maps: &[String], setup: Option<&GameSetupDraft>) -> Screen {
    // No Modern Warfare 2 logo on jmod's title screen.
    screen
        .widgets
        .retain(|widget| widget.style.background != "logo_cod2");
    // The imported smoke is static: the menu importer drops `exp rect X`
    // and `exp forecolor A`, so the clouds stand still (one mirrored by a
    // negative size) and the glows stay at alpha 0, while the scene art
    // layers stack over them. The strip behind the buttons ends in a hard
    // vertical edge. Draw the lobby's animated background instead,
    // so the title screen and the lobby screens match.
    screen.widgets.retain(|widget| {
        !matches!(
            widget.style.background.as_str(),
            "mw2_main_background"
                | "mw2_main_cloud_overlay"
                | "mockup_bg_glow"
                | "mw2_main_sp_image"
                | "mw2_main_co_image"
                | "mw2_main_mp_image"
                // The strip behind the buttons ends in a hard edge at 216.
                | "gradient_fadein_fadebottom"
        )
    });
    let background = retail_lobby_background("main");
    screen.widgets.splice(0..0, background);
    for widget in &mut screen.widgets {
        if widget.id.ends_with("/button_download_content")
            || widget.id.ends_with("/button_autoupdate")
        {
            widget.id = "main/create_game".into();
            widget.content = Content::Button;
            widget.focusable = true;
            widget.enabled = Enabled::Always;
            widget.style.text_key = "CREATE GAME".into();
            if let Some(map) = selected_game_map(maps, setup) {
                widget.on_activate = vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CreateLobby {
                        map: map.to_owned(),
                        public: false,
                    }),
                    ScreenCmd::Open("game_lobby".into()),
                ];
            } else {
                widget.focusable = false;
                widget.content = Content::Unsupported {
                    reason: "no multiplayer maps discovered".into(),
                };
                widget.style.text_key = "CREATE GAME (NO MAPS FOUND)".into();
                widget.on_activate.clear();
            }
        } else if widget.id.ends_with("/button_xboxlive") {
            widget.id = "main/find_lobbies".into();
            widget.content = Content::Button;
            widget.focusable = true;
            widget.enabled = Enabled::Always;
            widget.style.text_key = "FIND LOBBIES".into();
            widget.on_activate = vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("find_lobbies".into()),
            ];
        } else if widget.id.ends_with("/button_singleplayer") {
            widget.id = "main/classes".into();
            widget.content = Content::Button;
            widget.focusable = true;
            widget.enabled = Enabled::Always;
            widget.style.text_key = "CLASSES".into();
            widget.on_activate = vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("class_setup".into()),
            ];
        } else if widget.id.ends_with("/button_quit") {
            widget.on_activate = vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("quit_confirm".into()),
            ];
        } else if widget.id.ends_with("/button_options") {
            widget.on_activate = vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("options".into()),
            ];
        }
    }
    let zombies = super::modes::zombies_map(maps, setup);
    for (id, caption, then) in [
        ("main/sandbox", "SANDBOX", vec![ScreenCmd::Open("sandbox_maps".into())]),
        (
            "main/minecraft",
            "MINECRAFT",
            vec![ScreenCmd::Emit(UiIntent::LoadMap(assets::minecraft_map::ZONE.to_owned()))],
        ),
        ("main/ssx", "SSX", ssx_maps::main_button()),
        (
            "main/campaign",
            "CAMPAIGN",
            vec![
                ScreenCmd::Emit(UiIntent::SelectGameMapPage(0)),
                ScreenCmd::Open(super::modes::CAMPAIGN.into()),
            ],
        ),
        (
            "main/zombies",
            "ZOMBIES",
            zombies.map_or_else(Vec::new, |map| {
                vec![
                    ScreenCmd::Emit(UiIntent::CreateLobby { map, public: false }),
                    ScreenCmd::Open(super::modes::ZOMBIES_LOBBY.into()),
                ]
            }),
        ),
        (
            "main/appearance",
            "APPEARANCE",
            vec![ScreenCmd::Open(crate::appearance::SCREEN.into())],
        ),
        (
            "main/player",
            "PLAYER",
            vec![ScreenCmd::Open(crate::player_profile::SCREEN.into())],
        ),
    ] {
        add_main_button(&mut screen, id, caption, then);
    }
    lay_out_main(&mut screen);
    screen
}

/// The main menu's rows from top to bottom, a line between the groups.
const MAIN_ROWS: [&[&str]; 5] = [
    &["main/sandbox", "main/minecraft", "main/ssx"],
    &["main/campaign", "main/zombies"],
    &["main/create_game", "main/find_lobbies", "main/classes"],
    &["main/appearance", "main/player"],
    &["main_text/button_options", "main_text/button_quit"],
];

/// A button styled like Create Game.
fn add_main_button(screen: &mut Screen, id: &str, caption: &str, then: Vec<ScreenCmd>) {
    let Some(mut button) = screen.widgets.iter().find(|widget| widget.id == "main/create_game").cloned() else {
        return;
    };
    button.id = id.into();
    button.help = None;
    if then.is_empty() {
        // Nothing to open: the game it needs is not installed.
        button.focusable = false;
        button.style.fore_color[3] = 0.3;
        button.style.text_key = format!("{caption} (NO MAPS FOUND)");
        button.on_activate.clear();
        button.content = Content::Label;
    } else {
        button.style.text_key = caption.into();
        button.content = Content::Button;
        button.focusable = true;
        button.enabled = Enabled::Always;
        button.on_activate = std::iter::once(ScreenCmd::PlaySound("mouse_click".into())).chain(then).collect();
    }
    screen.widgets.push(button);
}

/// Puts the main menu's rows in [`MAIN_ROWS`]' order.
fn lay_out_main(screen: &mut Screen) {
    const TOP: f32 = 28.0;
    const GAP: f32 = 9.0;
    // MW2's own lines and "new" badge sat between its old rows.
    let line = screen.widgets.iter().find(|w| w.style.background == "gradient_fadein" && w.rect.h <= 1.0).cloned();
    screen.widgets.retain(|widget| {
        widget.style.background != "specialty_new"
            && !(widget.style.background == "gradient_fadein" && widget.rect.h <= 1.0)
    });
    let mut y = TOP;
    let mut order = 0;
    let mut rows = Vec::new();
    for (group, ids) in MAIN_ROWS.iter().enumerate() {
        if group > 0 {
            if let Some(mut line) = line.clone() {
                line.id = format!("main/line/{group}");
                line.rect.y = y + GAP * 0.5;
                rows.push(line);
            }
            y += GAP;
        }
        for id in *ids {
            let Some(at) = screen.widgets.iter().position(|widget| widget.id == *id) else {
                continue;
            };
            let mut row = screen.widgets.remove(at);
            row.rect.y = y;
            row.focus_order = Some(order);
            order += 1;
            y += row.rect.h;
            rows.push(row);
        }
    }
    screen.widgets.extend(rows);
}

/// A Game Setup row that cycles (`CycleGameSetup`) also steps backward: right
/// click, left arrow or D-pad left (`Widget::on_previous`).
pub(super) fn with_backward_cycle(mut widget: Widget) -> Widget {
    let option = widget.on_activate.iter().find_map(|cmd| match cmd {
        ScreenCmd::Emit(UiIntent::CycleGameSetup(option)) => Some(option.clone()),
        _ => None,
    });
    if let Some(option) = option {
        widget.on_previous = vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CycleGameSetupBack(option)),
        ];
    }
    widget
}

pub(super) fn lobby_game_setup(setup: Option<&GameSetupDraft>, master_available: bool) -> Screen {
    let privacy = setup.map_or(GamePrivacy::Private, |setup| setup.privacy);
    let mode = setup.map_or_else(sim::host_game_mode_kind, |setup| setup.selected_mode.kind());
    let team_mode = mode.is_team();
    let sandbox = mode == gamemode_iw4::GameModeKind::Sandbox;
    let cycle = |option: &str| {
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CycleGameSetup(option.into())),
        ]
    };
    let team = setup.map_or(0, |setup| setup.team);
    let bot_teams = setup.map_or(0, |setup| setup.bot_teams);
    let score = match setup.map(GameSetupDraft::score_limit) {
        Some(Some(0)) => "UNLIMITED".to_owned(),
        Some(Some(limit)) => limit.to_string(),
        _ => "DEFAULT".to_owned(),
    };
    let time = match setup.and_then(GameSetupDraft::time_limit_minutes) {
        Some(0) => "UNLIMITED".to_owned(),
        Some(minutes) => format!("{minutes} MIN"),
        None => "DEFAULT".to_owned(),
    };
    let mut rows: Vec<(&str, String, Vec<ScreenCmd>)> = vec![(
        "change_mode",
        format!("GAME MODE: {}", mode_name(setup)),
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Open("game_mode_select".into()),
        ],
    )];
    if !sandbox {
        rows.push(("bots", format!("BOTS: {}", setup.map_or(2, |setup| setup.bot_count)), cycle("bots")));
        rows.push((
            "difficulty",
            format!("BOT DIFFICULTY: {}", bots::skill::difficulty().display_name().to_ascii_uppercase()),
            cycle("difficulty"),
        ));
        rows.push((
            "bot_models",
            format!(
                "BOT MODELS: {}",
                if setup.is_some_and(|setup| setup.bot_models) { "CUSTOM" } else { "DEFAULT" }
            ),
            cycle("bot_models"),
        ));
        rows.push((
            "bot_model_pool",
            "MORE BOT OPTIONS".to_owned(),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("bot_model_pool".into()),
            ],
        ));
    }
    if team_mode {
        rows.push((
            "team",
            format!("YOUR TEAM: {}", ["AUTO", "ALLIES", "AXIS"][usize::from(team.min(2))]),
            cycle("team"),
        ));
        rows.push((
            "bot_teams",
            format!("BOT TEAMS: {}", ["BALANCED", "ALL ENEMIES", "ALL FRIENDLY"][usize::from(bot_teams.min(2))]),
            cycle("bot_teams"),
        ));
    }
    let gun_game = setup.is_some_and(|setup| setup.selected_mode.is_gun_game());
    if let Some(guns) = setup.map(|setup| &setup.gun_game).filter(|_| gun_game) {
        // Gun Game's ladder: how many guns, in what order, and a window to
        // pick and reorder your own list.
        rows.push(("gun_count", format!("GUNS: {}", guns.count_caption()), cycle("gun_count")));
        rows.push(("gun_order", format!("GUN ORDER: {}", guns.order_caption()), cycle("gun_order")));
        if guns.order.uses_extras() {
            rows.push((
                "gun_extras",
                format!("CAMPAIGN & ZOMBIES GUNS: {}", if guns.extras { "ON" } else { "OFF" }),
                cycle("gun_extras"),
            ));
        }
        rows.push(("gun_list", "PICK & ORDER GUNS...".to_owned(), cycle("gun_list")));
    }
    // Gun Game ends when someone finishes the ladder.
    if !sandbox && !gun_game {
        rows.push(("score", format!("SCORE LIMIT: {score}"), cycle("score")));
    }
    if !sandbox && !mode.is_bomb_mode() {
        rows.push(("time", format!("TIME LIMIT: {time}"), cycle("time")));
    }
    if !sandbox {
        rows.push((
            "presets",
            "PRESETS...".to_owned(),
            vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Open("match_presets".into())],
        ));
    }
    if privacy == GamePrivacy::Public || master_available {
        rows.push((
            "privacy",
            if privacy == GamePrivacy::Public { "MAKE PRIVATE" } else { "MAKE PUBLIC" }.to_owned(),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGamePrivacy(privacy == GamePrivacy::Private)),
            ],
        ));
    }
    if privacy == GamePrivacy::Private && master_available {
        // A public lobby on a relay on this machine that players on the same
        // network find in FIND LOBBIES, with no master or address to set.
        rows.push((
            "host_lan",
            "HOST ON LAN".to_owned(),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::HostOnLan),
            ],
        ));
    }
    let step = 24.0;
    let height = 72.0 + (rows.len() as f32 + 1.0) * step;
    let top = 240.0 - height / 2.0;
    let mut widgets = retail_popup("lobby_game_setup", 180.0, top, 280.0, height);
    widgets.push(retail_title("lobby_game_setup/title", 180.0, top, 276.0, "@MENU_GAME_SETUP_CAPS"));
    let first = top + 44.0;
    let count = rows.len();
    for (index, (id, text, then)) in rows.into_iter().enumerate() {
        widgets.push(with_backward_cycle(retail_button(
            &format!("lobby_game_setup/{id}"),
            124.0,
            first + index as f32 * step,
            &text,
            then,
        )));
    }
    if privacy == GamePrivacy::Private && !master_available {
        widgets.push(label(
            "lobby_game_setup/privacy_unavailable",
            190.0,
            first + count as f32 * step,
            260.0,
            20.0,
            0.24,
            "MAKE PUBLIC (MASTER NOT CONFIGURED)",
        ));
    }
    widgets.push(retail_button(
        "lobby_game_setup/back",
        124.0,
        first + (count as f32 + 1.0) * step,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    Screen {
        id: "lobby_game_setup".into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

fn mode_name(setup: Option<&GameSetupDraft>) -> &'static str {
    setup.map_or_else(
        || sim::host_game_mode_kind().display_name(),
        |setup| setup.selected_mode.display_name(),
    )
}

/// Why `kind` isn't offered on `map`, if it isn't: the map lacks what the
/// mode needs (from the map × mode audit, 2026-12). The map picker leaves
/// such maps out for the picked mode, and the mode picker leaves such modes
/// out for the picked map, so the match never gets refused at launch.
pub(crate) fn map_mode_unavailable(map: &str, kind: gamemode_iw4::GameModeKind) -> Option<&'static str> {
    use gamemode_iw4::GameModeKind as Kind;
    match kind {
        // A usermap with no Domination flags.
        Kind::Domination if map.eq_ignore_ascii_case("iw3:mp_pines2") => Some("no Domination flags"),
        // BO2's bomb sites are clip brush models the BO2 lane doesn't pass
        // on yet ("DEMOLITION requires exactly two authored sites").
        Kind::Demolition if map.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("t6:")) => {
            Some("BO2 bomb sites not supported yet")
        }
        _ => None,
    }
}

pub(super) fn game_mode_select(setup: Option<&GameSetupDraft>) -> Screen {
    let selected = setup.map_or_else(
        || sim::host_game_mode_kind().token(),
        |setup| setup.selected_mode.token(),
    );
    let mut widgets = retail_lobby_background("game_mode_select");
    widgets.extend([
        retail_title(
            "game_mode_select/title",
            40.0,
            28.0,
            300.0,
            "CHOOSE GAME MODE",
        ),
        retail_button(
            "game_mode_select/back",
            40.0,
            414.0,
            "BACK",
            vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
        ),
    ]);
    // Capture the Flag and Headquarters stay off until they have been
    // playtested, as in Future Warfare's list.
    let picked_map = setup.and_then(|setup| setup.selected_map.as_deref());
    let modes: Vec<_> = sim::HostGameModeSelection::ALL
        .into_iter()
        .filter(|mode| {
            !matches!(
                mode.kind(),
                gamemode_iw4::GameModeKind::CaptureTheFlag
                    | gamemode_iw4::GameModeKind::Headquarters
            )
        })
        // Modes the picked map can't host aren't offered.
        .filter(|mode| picked_map.is_none_or(|map| map_mode_unavailable(map, mode.kind()).is_none()))
        .collect();
    widgets.extend(column_strip(
        "game_mode_select/list",
        40.0,
        70.0,
        568.0,
        modes.len() as f32 * 28.0,
    ));
    for (index, mode) in modes.into_iter().enumerate() {
        let token = mode.token();
        let caption = if token == selected {
            format!("> {}", mode.display_name())
        } else {
            mode.display_name().to_owned()
        };
        widgets.push(retail_button(
            &format!("game_mode_select/{token}"),
            48.0,
            78.0 + index as f32 * 28.0,
            &caption,
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGameMode(token.into())),
                ScreenCmd::Back,
            ],
        ));
    }
    Screen {
        id: "game_mode_select".into(),
        layer: UiLayer::Shell,
        modality: Modality::Opaque,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

/// Game Setup's "More Bot Options": Default or Custom bot models, and which
/// games and faction Custom draws outfits from. Bots still wear only outfits
/// the map has loaded, and `outfits::bot_permits` still applies.
pub(super) fn bot_model_pool(setup: Option<&GameSetupDraft>, settings: Option<&frame::GameSettings>) -> Screen {
    let fallback = frame::GameSettings::default();
    let settings = settings.unwrap_or(&fallback);
    let custom = setup.map_or(settings.bot_models, |setup| setup.bot_models);
    let click = |intent: UiIntent| vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(intent)];
    let mut rows: Vec<(String, String, Vec<ScreenCmd>)> = vec![(
        "bot_models".into(),
        format!("BOT MODELS: {}", if custom { "CUSTOM" } else { "DEFAULT" }),
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CycleGameSetup("bot_models".into())),
        ],
    )];
    let faction = usize::from(settings.bot_model_faction).min(outfits::BOT_POOL_FACTIONS.len() - 1);
    rows.push((
        "faction".into(),
        format!("FACTION: {}", outfits::BOT_POOL_FACTIONS[faction].to_ascii_uppercase()),
        click(UiIntent::SetSetting {
            key: crate::SettingKey::BotModelFaction,
            value: crate::SettingValue::Float((faction + 1) as f32),
        }),
    ));
    let kind = usize::from(settings.bot_model_kind).min(outfits::BOT_POOL_KINDS.len() - 1);
    rows.push((
        "kind".into(),
        format!(
            "TYPE: {}",
            outfits::BOT_POOL_KINDS[kind].to_ascii_uppercase()
        ),
        click(UiIntent::SetSetting {
            key: crate::SettingKey::BotModelKind,
            value: crate::SettingValue::Float((kind + 1) as f32),
        }),
    ));
    let pack = usize::from(settings.bot_model_pack).min(outfits::BOT_PACKS.len());
    rows.push((
        "pack".into(),
        format!(
            "TEAM PACK: {}",
            pack.checked_sub(1)
                .and_then(|index| outfits::BOT_PACKS.get(index))
                .map_or("NONE", |pack| pack.label)
                .to_ascii_uppercase()
        ),
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Open("bot_team_packs".into()),
        ],
    ));
    // A game with no outfits in the catalog (its index not built yet, or no
    // game files) says so, rather than let a pool of it quietly fall back
    // to the map's soldiers.
    let catalog = assets::outfit_catalog::catalog();
    let wearable = |game: &str| catalog.outfits.iter().any(|outfit| outfit.game == game);
    let mut pool_wearable = false;
    for (bit, (game, label)) in outfits::BOT_POOL_GAMES.iter().enumerate() {
        let on = settings.bot_model_games & (1 << bit) != 0;
        let ready = wearable(game);
        pool_wearable |= on && ready;
        rows.push((
            format!("game_{game}"),
            format!(
                "{}: {}{}",
                label.to_ascii_uppercase(),
                if on { "ON" } else { "OFF" },
                if ready { "" } else { " (UNAVAILABLE)" }
            ),
            click(UiIntent::SetSetting {
                key: crate::SettingKey::BotModelGame(bit as u8),
                value: crate::SettingValue::Bool(!on),
            }),
        ));
    }
    let step = 24.0;
    let height = 72.0 + (rows.len() as f32 + 2.5) * step;
    let top = 240.0 - height / 2.0;
    let mut widgets = retail_popup("bot_model_pool", 180.0, top, 280.0, height);
    widgets.push(retail_title("bot_model_pool/title", 180.0, top, 276.0, "BOT OPTIONS"));
    let first = top + 44.0;
    let count = rows.len();
    for (index, (id, text, then)) in rows.into_iter().enumerate() {
        widgets.push(retail_button(
            &format!("bot_model_pool/{id}"),
            124.0,
            first + index as f32 * step,
            &text,
            then,
        ));
    }
    let mut note = label(
        "bot_model_pool/note",
        190.0,
        first + count as f32 * step,
        260.0,
        30.0,
        0.2,
        if custom && pack == 0 && !pool_wearable {
            "No game picked here has wearable outfits yet, so bots wear the map's soldiers."
        } else if custom && pack > 0 {
            "Custom bots wear the team pack: each team its side, or either in free-for-all. The pack replaces the faction, type and game filters."
        } else if custom {
            "Custom bots wear outfits from these games, faction and type that the map loads. UNAVAILABLE: no wearable outfits from that game so far."
        } else {
            "Default bots wear the map's soldiers. Pick Custom to use this pool."
        },
    );
    note.style.text_wrap = true;
    widgets.push(note);
    widgets.push(retail_button(
        "bot_model_pool/back",
        124.0,
        first + (count as f32 + 1.5) * step,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    Screen {
        id: "bot_model_pool".into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

/// Game Setup's presets: save the settings as they are, use one saved
/// before, or remove it.
pub(super) fn match_presets(setup: Option<&GameSetupDraft>) -> Screen {
    const ID: &str = "match_presets";
    const X: f32 = 120.0;
    const W: f32 = 400.0;
    let presets = setup.map_or(&[][..], |setup| setup.presets.0.as_slice());
    let step = 26.0;
    let height = 44.0 + (presets.len() as f32 + 3.0) * step;
    let top = 240.0 - height / 2.0;
    let first = top + 44.0;
    let send = |option: String| {
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(UiIntent::CycleGameSetup(option))]
    };
    let mut widgets = retail_popup(ID, X, top, W, height);
    widgets.push(retail_title(&format!("{ID}/title"), X, top, W - 4.0, "MATCH PRESETS"));
    let mut line = |id: String, x: f32, y: f32, w: f32, text: &str, then: Vec<ScreenCmd>| {
        let mut row = button(&format!("{ID}/{id}"), x, y, w, 22.0, text, then);
        row.style.font_enum = 3;
        row.style.text_scale = 0.27;
        row.style.selection_outline = true;
        widgets.push(row);
    };
    let full = presets.len() >= crate::match_presets::MAX_PRESETS;
    let saved = setup.is_some_and(|setup| {
        (0..presets.len()).any(|at| crate::match_presets::is_current(setup, at))
    });
    let caption = if saved {
        "THESE SETTINGS ARE SAVED"
    } else if full {
        "FULL: REMOVE ONE TO SAVE ANOTHER"
    } else {
        "+ SAVE THESE SETTINGS"
    };
    line("save".into(), X + 12.0, first, W - 24.0, caption, send("preset_save".into()));
    for (at, preset) in presets.iter().enumerate() {
        let (title, rest) = preset.caption();
        let mark = if setup.is_some_and(|setup| crate::match_presets::is_current(setup, at)) { "> " } else { "" };
        let y = first + (at as f32 + 1.0) * step;
        let text = format!("{mark}{title}: {rest}");
        line(format!("use_{at}"), X + 12.0, y, W - 104.0, &text, send(format!("preset_use:{at}")));
        line(format!("remove_{at}"), X + W - 84.0, y, 72.0, "REMOVE", send(format!("preset_remove:{at}")));
    }
    let bottom = first + (presets.len() as f32 + 1.5) * step;
    line(
        "back".into(),
        X + 12.0,
        bottom,
        W - 24.0,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    );
    Screen {
        id: ID.into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

/// Bot Options' "Team Pack": every pack in one list, the picked one marked.
pub(super) fn bot_team_packs(settings: Option<&frame::GameSettings>) -> Screen {
    let picked = settings.map_or(0, |settings| usize::from(settings.bot_model_pack));
    let packs = std::iter::once("None").chain(outfits::BOT_PACKS.iter().map(|pack| pack.label));
    let step = 20.0;
    let count = outfits::BOT_PACKS.len() + 1;
    let height = 44.0 + (count as f32 + 1.75) * step;
    let top = 240.0 - height / 2.0;
    let first = top + 40.0;
    let mut widgets = retail_popup("bot_team_packs", 160.0, top, 320.0, height);
    widgets.push(retail_title("bot_team_packs/title", 160.0, top, 316.0, "TEAM PACK"));
    for (index, name) in packs.enumerate() {
        widgets.push(retail_button(
            &format!("bot_team_packs/{index}"),
            144.0,
            first + index as f32 * step,
            &format!(
                "{}{}",
                if index == picked { "> " } else { "" },
                name.to_ascii_uppercase()
            ),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SetSetting {
                    key: crate::SettingKey::BotModelPack,
                    value: crate::SettingValue::Float(index as f32),
                }),
                ScreenCmd::Back,
            ],
        ));
    }
    widgets.push(retail_button(
        "bot_team_packs/back",
        144.0,
        first + (count as f32 + 0.5) * step,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    Screen {
        id: "bot_team_packs".into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

pub(super) fn retail_popup(id: &str, x: f32, y: f32, w: f32, h: f32) -> Vec<Widget> {
    let mut widgets = vec![
        dim(&format!("{id}/dim")),
        tinted_image(
            &format!("{id}/plate"),
            x,
            y,
            w,
            h,
            "white",
            [0.5, 0.5, 0.5, 1.0],
        ),
    ];
    widgets.extend(drop_shadow_frame(id, x, y, w, h));
    widgets.push(tinted_image(
        &format!("{id}/title_band"),
        x,
        y,
        w,
        22.0,
        "gradient_fadein",
        [1.0, 1.0, 1.0, 0.25],
    ));
    widgets
}

pub(super) fn animated_image(
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    stem: &str,
    color: [f32; 4],
    animation: WidgetAnimation,
) -> Widget {
    let mut widget = tinted_image(id, x, y, w, h, stem, color);
    if x == 0.0 && y == 0.0 && w == 640.0 && h == 480.0 {
        widget.rect.horz_align = 4;
        widget.rect.vert_align = 4;
    }
    widget.style.animation = animation;
    widget
}

/// Create Game's lobby, and Zombies' (`id`), which has its own maps and setup
/// and no classes.
pub(super) fn game_lobby(
    id: &str,
    maps: &[String],
    setup: Option<&GameSetupDraft>,
    bridge: Option<&net::MasterBridgeState>,
    settings: Option<&frame::GameSettings>,
) -> Screen {
    // A member's lobby is the same screen whatever the host plays.
    let zombies = id == super::modes::ZOMBIES_LOBBY
        || matches!(bridge, Some(net::MasterBridgeState::Joined { mode, .. }) if mode == "zombies");
    let zombies_map = zombies.then(|| super::modes::zombies_map(maps, setup)).flatten();
    let selected = match bridge {
        Some(net::MasterBridgeState::Hosting { map, .. })
        | Some(net::MasterBridgeState::Joined { map, .. }) => Some(map.as_str()),
        _ if zombies => zombies_map.as_deref(),
        _ => selected_game_map(maps, setup),
    };
    let privacy = setup.map_or(GamePrivacy::Private, |setup| setup.privacy);
    let role = setup.map_or(GameLobbyRole::Host, |setup| setup.role);
    let is_host = role == GameLobbyRole::Host;
    let privacy_label = match privacy {
        GamePrivacy::Private => "PRIVATE LOBBY",
        GamePrivacy::Public => "PUBLIC LOBBY",
    };
    let local_name = settings.map_or("Player", |settings| settings.player_name.as_str());
    let (players, max_players): (Vec<(&str, bool)>, u8) = match bridge {
        Some(net::MasterBridgeState::Hosting {
            identity,
            members,
            member_names,
            max_players,
            ..
        })
        | Some(net::MasterBridgeState::Joined {
            identity,
            members,
            member_names,
            max_players,
            ..
        }) => (
            members
                .iter()
                .map(|member| {
                    (
                        member_names.get(member).map_or("Player", String::as_str),
                        *member == identity.member_id,
                    )
                })
                .collect(),
            *max_players,
        ),
        _ => (vec![(local_name, true)], if zombies { 4 } else { 18 }),
    };
    let member_count = players.len();
    let skip_votes = match bridge {
        Some(net::MasterBridgeState::Hosting { skip_votes, .. })
        | Some(net::MasterBridgeState::Joined { skip_votes, .. }) => *skip_votes,
        _ => 0,
    };
    let mode_label = match bridge {
        Some(net::MasterBridgeState::Hosting { mode, .. })
        | Some(net::MasterBridgeState::Joined { mode, .. }) => {
            sim::HostGameModeSelection::from_token(mode)
                .map_or(mode.as_str(), |selection| selection.display_name())
        }
        _ if zombies => sim::HostGameModeSelection::ZOMBIES.display_name(),
        _ => setup.map_or_else(
            || sim::host_game_mode_kind().display_name(),
            |setup| setup.selected_mode.display_name(),
        ),
    };
    let mut widgets = retail_lobby_background("game_lobby");
    // The map that just failed to load, so the return to the lobby says why.
    if let Some(failure) = crate::menu_load::last_map_load_failure() {
        let (zone, error) = failure.split_once(": ").unwrap_or(("", failure.as_str()));
        // The game log keeps the file path and offsets; the lobby says why.
        let error = error.split(" (").next().unwrap_or(error);
        let red = [1.0, 0.35, 0.3, 1.0];
        let mut head = label("game_lobby/load_error", 432.0, 300.0, 330.0, 18.0, 0.3, &format!("MAP LOAD FAILED: {zone}"));
        head.style.fore_color = red;
        widgets.push(head);
        let (first, rest) = error.split_once(": ").map_or((error, ""), |(a, b)| (a, b));
        for (i, text) in [first, rest].into_iter().filter(|t| !t.is_empty()).enumerate() {
            let mut line = label(&format!("game_lobby/load_error/{i}"), 432.0, 322.0 + i as f32 * 18.0, 330.0, 16.0, 0.24, text);
            line.style.fore_color = red;
            widgets.push(line);
        }
    }
    widgets.extend([
        tinted_image(
            "game_lobby/left_fade",
            -107.0,
            0.0,
            280.0,
            480.0,
            "gradient_fadein_fadebottom",
            [1.0, 1.0, 1.0, 0.1],
        ),
        retail_title("game_lobby/title", -43.0, 32.0, 216.0, mode_label),
        label(
            "game_lobby/privacy",
            432.0,
            36.0,
            252.0,
            22.0,
            0.3,
            privacy_label,
        ),
    ]);
    widgets.extend([
        tinted_panel(
            "game_lobby/menu_rule",
            -43.0,
            83.0,
            216.0,
            0.5,
            [1.0, 1.0, 1.0, 0.45],
        ),
        right_label(
            "game_lobby/context_help",
            -43.0,
            204.0,
            216.0,
            34.0,
            0.22,
            " ",
        ),
        tinted_panel(
            "game_lobby/footer",
            -107.0,
            428.0,
            854.0,
            18.0,
            [0.0, 0.0, 0.0, 0.3],
        ),
    ]);
    widgets.push(label(
        "game_lobby/footer_name",
        -43.0,
        428.0,
        216.0,
        18.0,
        0.28,
        local_name,
    ));
    let row_step = (334.0 / member_count.max(1) as f32).min(20.0);
    for (index, (name, local)) in players.iter().enumerate() {
        let y = 66.0 + index as f32 * row_step;
        let row = tinted_panel(
            &format!("game_lobby/member_row/{index}"),
            432.0,
            y,
            252.0,
            row_step - 2.0,
            [0.0, 0.0, 0.0, 0.35],
        );
        widgets.push(row);
        let mut player = label(
            &format!("game_lobby/member/{index}"),
            450.0,
            y,
            226.0,
            row_step - 2.0,
            0.34,
            name,
        );
        player.style.font_enum = 3;
        if *local {
            player.style.fore_color = [1.0, 0.85, 0.35, 1.0];
        }
        widgets.push(player);
    }
    let mut count = right_label(
        "game_lobby/member_count",
        432.0,
        406.0,
        252.0,
        22.0,
        0.5,
        &format!("{member_count}/{max_players} PLAYERS"),
    );
    count.style.font_enum = 9;
    count.style.fore_color = [1.0, 1.0, 1.0, 0.35];
    widgets.push(count);
    if let Some(map) = selected
        && is_host
    {
        widgets.push(retail_button(
            "game_lobby/start",
            -107.0,
            86.0,
            "@MENU_START_GAME_CAPS",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::StartLobbyMatch {
                    map: map.to_owned(),
                    public: privacy == GamePrivacy::Public,
                }),
            ],
        ));
    }
    // A member whose lobby is already in a match: load into it (again, after a
    // failed load). The match normally starts on its own when you join.
    if !is_host
        && matches!(
            bridge,
            Some(net::MasterBridgeState::Joined { in_match: true, .. })
        )
    {
        widgets.push(retail_button(
            "game_lobby/join_match",
            -107.0,
            62.0,
            "JOIN MATCH",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::JoinLiveMatch),
            ],
        ));
    }
    // Host: Start Game, Choose Map, Game Setup, Create a Class, Appearance.
    // Member: Create a Class, (Vote to Skip,) Appearance. No classes in Zombies.
    let classes_y = if is_host { 146.0 } else { 86.0 };
    if !zombies {
        widgets.push(retail_button(
        "game_lobby/classes",
        -107.0,
        classes_y,
        "@MENU_CREATE_A_CLASS_CAPS",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Open("class_setup".into()),
        ],
        ));
    }
    let appearance_y = if zombies && is_host { classes_y } else if is_host || privacy != GamePrivacy::Public { classes_y + 20.0 } else if zombies { 106.0 } else { 126.0 };
    widgets.push(retail_button(
        "game_lobby/appearance",
        -107.0,
        appearance_y,
        "APPEARANCE",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Open(crate::appearance::SCREEN.into()),
        ],
    ));
    if is_host {
        widgets.push(retail_button(
            "game_lobby/choose_map",
            -107.0,
            106.0,
            "CHOOSE MAP",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open(if zombies { super::modes::ZOMBIES_MAPS } else { "game_map_select" }.into()),
            ],
        ));
    }
    widgets.push(retail_button(
        "game_lobby/back",
        -107.0,
        400.0,
        "BACK",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::LeaveLobby),
            ScreenCmd::Back,
        ],
    ));
    if is_host {
        widgets.push(retail_button(
            "game_lobby/game_setup",
            -107.0,
            126.0,
            "@MENU_GAME_SETUP_CAPS",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open(if zombies { super::modes::ZOMBIES_SETUP } else { "lobby_game_setup" }.into()),
            ],
        ));
    } else if privacy == GamePrivacy::Public {
        widgets.push(retail_button(
            "game_lobby/vote",
            -107.0,
            if zombies { 86.0 } else { 106.0 },
            "@MENU_VOTE_TO_SKIP_CAPS",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::VoteToSkip),
            ],
        ));
    }
    if privacy == GamePrivacy::Public {
        let vote_status = if member_count > 1 && skip_votes as usize == member_count - 1 {
            "VETO PASSED - HOST MUST CHANGE MAP".to_owned()
        } else {
            format!(
                "VOTE TO SKIP: {skip_votes}/{} MEMBER VOTES",
                member_count.saturating_sub(1)
            )
        };
        widgets.push(label(
            "game_lobby/vote_status",
            -43.0,
            372.0,
            216.0,
            20.0,
            0.24,
            &vote_status,
        ));
    }
    if let Some(map) = selected {
        widgets.push(image(
            "game_lobby/map_preview",
            -43.0,
            244.0,
            216.0,
            122.0,
            &game_preview_stem(map),
        ));
        widgets.push(tinted_panel(
            "game_lobby/map_strip",
            -43.0,
            244.0,
            216.0,
            20.0,
            [0.0, 0.0, 0.0, 0.5],
        ));
        widgets.push(right_label(
            "game_lobby/map",
            -43.0,
            244.0,
            216.0,
            20.0,
            0.34,
            &game_map_label(map),
        ));
        widgets.push(tinted_panel(
            "game_lobby/mode_strip",
            -43.0,
            346.0,
            216.0,
            20.0,
            [0.0, 0.0, 0.0, 0.5],
        ));
        widgets.push(right_label(
            "game_lobby/mode",
            -43.0,
            346.0,
            216.0,
            20.0,
            0.28,
            mode_label,
        ));
    } else {
        widgets.push(label(
            "game_lobby/no_map",
            -43.0,
            244.0,
            216.0,
            20.0,
            0.32,
            if zombies { "NO ZOMBIES MAPS FOUND" } else { "NO IW4 MAPS FOUND" },
        ));
    }
    if let Some(net::MasterBridgeState::Hosting { .. }) = bridge
        && let Some(code) = net::transport::lan::hosted_code()
    {
        // Joiners on the LAN check this code before they trust this machine.
        widgets.push(label(
            "game_lobby/lan_code",
            432.0,
            430.0,
            252.0,
            22.0,
            0.26,
            &format!("LAN CODE {code}"),
        ));
    }
    if let Some(net::MasterBridgeState::Failed { error, .. }) = bridge {
        widgets.push(label(
            "game_lobby/error",
            432.0,
            430.0,
            252.0,
            44.0,
            0.24,
            &format!("LOBBY ERROR: {error}"),
        ));
    } else if privacy == GamePrivacy::Public
        && !matches!(
            bridge,
            Some(net::MasterBridgeState::Hosting { .. } | net::MasterBridgeState::Joined { .. })
        )
    {
        widgets.push(label(
            "game_lobby/connecting",
            432.0,
            430.0,
            252.0,
            22.0,
            0.26,
            "CONNECTING TO PUBLIC LOBBY...",
        ));
    }
    for widget in &mut widgets {
        if widget.focusable {
            widget.style.text_scale = 0.32;
        }
        if widget.id == "game_lobby/title" {
            widget.style.text_scale = 0.35;
        }
        widget.help = match widget.id.as_str() {
            "game_lobby/start" => Some("Start the match with these players.".into()),
            "game_lobby/join_match" => Some("The host is in a match: load into it.".into()),
            "game_lobby/classes" => Some("Create your own custom classes.".into()),
            "game_lobby/game_setup" => Some(
                if zombies { "First round, points and HUD style." } else { "Game mode, bots, teams and limits." }.into(),
            ),
            "game_lobby/choose_map" => Some("Pick the map to play.".into()),
            "game_lobby/appearance" => Some(if zombies { "Pick who you play as." } else { "Pick what you wear on each side." }.into()),
            "game_lobby/vote" => Some("Vote to skip the current map.".into()),
            "game_lobby/back" => Some("Leave this lobby.".into()),
            _ => None,
        };
    }
    Screen {
        id: id.into(),
        layer: UiLayer::Shell,
        modality: Modality::Opaque,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Emit(UiIntent::LeaveLobby), ScreenCmd::Back],
    }
}

const TILE_COLUMNS: usize = 4;
const TILE_ROWS: usize = 3;
const TILES_PER_PAGE: usize = TILE_COLUMNS * TILE_ROWS;
const TILE_W: f32 = 134.0;
const TILE_H: f32 = 94.0;
const TILE_GAP_X: f32 = 8.4;
const TILE_STEP_Y: f32 = 100.0;
const TILES_X: f32 = 40.0;
const TILES_Y: f32 = 96.0;

/// The map picker: a tab per game across the top, then the open tab's maps
/// as tiles with their loading-screen pictures, twelve to a page. A game that
/// is not installed shows a greyed tab. `sandbox` adds the Sandbox and
/// campaign tabs' place in the order (they only show with maps).
pub(super) fn map_picker(
    id: &str,
    title: &str,
    maps: &[String],
    tab: Option<usize>,
    page_index: usize,
    selected: Option<&str>,
    activate: impl Fn(&str) -> Vec<ScreenCmd>,
) -> Vec<Widget> {
    let counts: Vec<usize> = (0..MAP_TABS.len())
        .map(|index| maps.iter().filter(|map| map_tab_of(map) == index).count())
        .collect();
    let shown: Vec<usize> = if diag::edition::is_cod_online() {
        cod_online::map_tabs(&counts)
    } else if matches!(id, super::modes::ZOMBIES_MAPS | super::modes::CAMPAIGN) {
        // One kind of map: no tabs.
        Vec::new()
    } else {
        (0..MAP_TABS.len())
            .filter(|&index| counts[index] > 0 || MAP_TABS[index].2)
            .collect()
    };
    let open = tab
        .filter(|tab| counts.get(*tab).is_some_and(|count| *count > 0))
        .or_else(|| selected.map(map_tab_of))
        .filter(|tab| counts[*tab] > 0)
        .or_else(|| shown.iter().copied().find(|tab| counts[*tab] > 0))
        .or_else(|| counts.iter().position(|count| *count > 0));
    let tab_maps: Vec<&String> = open.map_or_else(Vec::new, |open| {
        maps.iter().filter(|map| map_tab_of(map) == open).collect()
    });
    let mut tab_maps = tab_maps;
    if tab_maps.iter().all(|map| map.starts_with("codol:mp_")) {
        tab_maps.sort_by_key(|map| assets::map_rank(map));
    }
    let pages = tab_maps.len().div_ceil(TILES_PER_PAGE).max(1);
    let page_index = page_index.min(pages - 1);

    let mut widgets = retail_lobby_background(id);
    widgets.push(retail_title(&format!("{id}/title"), 40.0, 28.0, 272.0, title));

    // Tabs.
    let tab_w = (560.0 / shown.len().max(1) as f32).min(80.0);
    for (slot, &index) in shown.iter().enumerate() {
        let caption = map_tab_caption(index);
        let x = 40.0 + slot as f32 * tab_w;
        let tab_id = format!("{id}/tab/{caption}");
        if counts[index] == 0 {
            let mut greyed = label(&tab_id, x, 64.0, tab_w - 2.0, 20.0, 0.24, caption);
            greyed.style.text_align_mode = 5;
            greyed.style.fore_color = [1.0, 1.0, 1.0, 0.25];
            widgets.push(greyed);
            continue;
        }
        if open == Some(index) {
            widgets.push(tinted_panel(
                &format!("{tab_id}/open"),
                x,
                64.0,
                tab_w - 2.0,
                20.0,
                [0.55, 0.76, 0.83, 0.35],
            ));
        }
        let mut button = button(
            &tab_id,
            x,
            64.0,
            tab_w - 2.0,
            20.0,
            caption,
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGameMapTab(index as u32)),
            ],
        );
        button.style.font_enum = 3;
        button.style.text_scale = 0.24;
        button.style.text_align_mode = 5;
        button.style.selection_outline = true;
        widgets.push(button);
    }
    let not_installed: Vec<&str> = shown
        .iter()
        .filter(|&&index| counts[index] == 0)
        .map(|&index| map_tab_caption(index))
        .collect();
    let mut summary = open.map_or_else(
        || "NO MAPS".to_owned(),
        |open| format!("{}  -  {} MAPS", map_tab_caption(open), counts[open]),
    );
    if !not_installed.is_empty() {
        // A tab is empty when its game isn't installed, or when none of its
        // maps can host the picked mode (BO2 under Demolition).
        summary.push_str(&format!(
            "      GREYED: NOT INSTALLED OR NO MAPS FOR THIS MODE ({})",
            not_installed.join(", ")
        ));
    }
    let mut summary = label(&format!("{id}/page"), 40.0, 84.0, 560.0, 12.0, 0.2, &summary);
    summary.style.fore_color = [1.0, 1.0, 1.0, 0.6];
    widgets.push(summary);

    // Tiles.
    let start = page_index * TILES_PER_PAGE;
    for (offset, map) in tab_maps.iter().skip(start).take(TILES_PER_PAGE).enumerate() {
        let x = TILES_X + (offset % TILE_COLUMNS) as f32 * (TILE_W + TILE_GAP_X);
        let y = TILES_Y + (offset / TILE_COLUMNS) as f32 * TILE_STEP_Y;
        let picked = selected == Some(map.as_str());
        widgets.push(tinted_panel(
            &format!("{id}/{map}/plate"),
            x - 2.0,
            y - 2.0,
            TILE_W + 4.0,
            TILE_H + 4.0,
            if picked {
                [0.95, 0.75, 0.2, 0.9]
            } else {
                [0.0, 0.0, 0.0, 0.55]
            },
        ));
        let mut tile = button(&format!("{id}/{map}"), x, y, TILE_W, TILE_H, "", activate(map));
        tile.style.selection_outline = true;
        widgets.push(tile);
        // Under the picture: shows only when the map has none.
        let mut missing = label(
            &format!("{id}/{map}/no_picture"),
            x,
            y + 28.0,
            TILE_W,
            16.0,
            0.2,
            "NO PICTURE",
        );
        missing.style.text_align_mode = 5;
        missing.style.fore_color = [1.0, 1.0, 1.0, 0.25];
        widgets.push(missing);
        widgets.push(image(
            &format!("{id}/{map}/preview"),
            x + 3.0,
            y + 3.0,
            TILE_W - 6.0,
            72.0,
            &game_preview_stem(map),
        ));
        let mut name = label(
            &format!("{id}/{map}/name"),
            x,
            y + 76.0,
            TILE_W,
            16.0,
            0.22,
            &game_map_label(map),
        );
        name.style.text_align_mode = 5;
        let origin = map
            .starts_with("codol:mp_")
            .then(|| assets::map_rank(map).0);
        let tag = match origin {
            Some(assets::MapOrigin::Own) => Some(("ORIGINAL", [0.95, 0.75, 0.2, 1.0])),
            Some(assets::MapOrigin::Remade) => Some(("REMADE", [0.55, 0.76, 0.83, 1.0])),
            Some(assets::MapOrigin::Modified) => Some(("MODIFIED", [0.62, 0.80, 0.50, 1.0])),
            Some(assets::MapOrigin::Duplicate) => Some(("DUPLICATE", [0.65, 0.65, 0.65, 1.0])),
            None => None,
        };
        if let Some((text, color)) = tag {
            let mut tag = label(&format!("{id}/{map}/origin"), x + 5.0, y + 5.0, 60.0, 11.0, 0.17, text);
            tag.style.fore_color = color;
            widgets.push(tag);
        }
        if picked {
            name.style.fore_color = [1.0, 0.85, 0.4, 1.0];
        }
        widgets.push(name);
    }
    if tab_maps.is_empty() {
        widgets.push(label(
            &format!("{id}/empty"),
            48.0,
            120.0,
            400.0,
            22.0,
            0.3,
            "No maps found for this game.",
        ));
    }

    // Pages.
    if pages > 1 {
        let previous = (page_index + pages - 1) % pages;
        let next = (page_index + 1) % pages;
        let mut previous_button = button(
            &format!("{id}/previous_page"),
            200.0,
            396.0,
            80.0,
            16.0,
            "< PREV",
            vec![ScreenCmd::Emit(UiIntent::SelectGameMapPage(previous as u32))],
        );
        let mut next_button = button(
            &format!("{id}/next_page"),
            360.0,
            396.0,
            80.0,
            16.0,
            "NEXT >",
            vec![ScreenCmd::Emit(UiIntent::SelectGameMapPage(next as u32))],
        );
        for widget in [&mut previous_button, &mut next_button] {
            widget.style.font_enum = 3;
            widget.style.text_scale = 0.26;
            widget.style.text_align_mode = 5;
            widget.style.selection_outline = true;
        }
        widgets.push(previous_button);
        let mut count = label(
            &format!("{id}/page_count"),
            280.0,
            396.0,
            80.0,
            16.0,
            0.26,
            &format!("{} / {pages}", page_index + 1),
        );
        count.style.text_align_mode = 5;
        widgets.push(count);
        widgets.push(next_button);
    }
    widgets.push(retail_button(
        &format!("{id}/back"),
        40.0,
        414.0,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    widgets
}

/// The lobby's smoke background, tinted by the menu theme
/// (`crate::menu_theme`). The Future Warfare theme draws NX1's own menu art
/// over the smoke once it has loaded, with the clouds drifting on top.
pub(super) fn retail_lobby_background(prefix: &str) -> Vec<Widget> {
    // The menu theme picks the smoke's colour, the game art drawn over it
    // and the glow (`crate::menu_theme`).
    let look = crate::menu_theme::look();
    let tint = crate::menu_theme::tinted;
    let mut base = fullscreen_image(&format!("{prefix}/background"), "mw2_main_background");
    base.style.fore_color = tint(base.style.fore_color);
    let mut widgets = vec![base];
    let mut pictures = Vec::new();
    for (index, layer) in look.layers.iter().enumerate() {
        let material = crate::menu_theme::layer_material(layer);
        let id = format!("{prefix}/theme_art_{index}");
        match layer.scroll {
            None => {
                let mut art = fullscreen_image(&id, &material);
                art.style.fore_color = [1.0, 1.0, 1.0, layer.alpha];
                art.style.image_contain = layer.contain;
                pictures.push(art);
            }
            // Two copies side by side, sliding left by one width per period,
            // cover the widest screen without a seam.
            Some((width, period_seconds)) => {
                for copy in 0..2 {
                    pictures.push(animated_image(
                        &format!("{id}_{copy}"),
                        -107.0 + copy as f32 * width,
                        0.0,
                        width,
                        480.0,
                        &material,
                        [1.0, 1.0, 1.0, layer.alpha],
                        WidgetAnimation::ScrollX {
                            period_seconds,
                            distance_640: -width,
                        },
                    ));
                }
            }
        }
    }
    let clouds = [
        animated_image(
            &format!("{prefix}/cloud_left"),
            -107.0,
            0.0,
            1708.0,
            480.0,
            "mw2_main_cloud_overlay",
            tint([1.0, 1.0, 1.0, 0.5]),
            WidgetAnimation::ScrollX {
                period_seconds: 60.0,
                distance_640: -854.0,
            },
        ),
        animated_image(
            &format!("{prefix}/cloud_right"),
            -961.0,
            0.0,
            1708.0,
            480.0,
            "mw2_main_cloud_overlay",
            tint([1.0, 1.0, 1.0, 0.5]),
            WidgetAnimation::ScrollX {
                period_seconds: 50.0,
                distance_640: 854.0,
            },
        ),
    ];
    let clouds = clouds.into_iter().filter(|_| look.smoke[3] > 0.0);
    if look.clouds_over {
        widgets.extend(pictures);
        widgets.extend(clouds);
    } else {
        widgets.extend(clouds);
        widgets.extend(pictures);
    }
    let [r, g, b, strength] = look.glow;
    if strength > 0.0 {
        for (name, seconds) in [("glow_slow", 1.5), ("glow_fast", 0.48)] {
            widgets.push(animated_image(
                &format!("{prefix}/{name}"),
                0.0,
                0.0,
                640.0,
                480.0,
                "mockup_bg_glow",
                [r, g, b, 0.5 * strength],
                WidgetAnimation::PulseAlpha {
                    radians_per_second: 1.0 / seconds,
                },
            ));
        }
    }
    widgets
}

pub(super) fn retail_title(id: &str, x: f32, y: f32, w: f32, text: &str) -> Widget {
    let mut widget = label(id, x, y, w, 28.0, 0.5, text);
    widget.style.font_enum = 9;
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -4.0;
    widget
}

pub(super) fn retail_button(id: &str, x: f32, y: f32, text: &str, on_activate: Vec<ScreenCmd>) -> Widget {
    let mut widget = button(id, x, y, 336.0, 20.0, text, on_activate);
    widget.style.font_enum = 3;
    widget.style.text_scale = 0.375;
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -60.0;
    widget.style.background = "menu_button_selection_bar".into();
    widget.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    widget
}

pub(super) fn ingame_options(info: Option<&InGameMenuInfo>) -> Screen {
    let mut widgets = vec![
        dim("ingame_options/dim"),
        retail_title("ingame_options/title", 64.0, 28.0, 148.0, "OPTIONS"),
        label(
            "ingame_options/back",
            96.0,
            432.0,
            160.0,
            20.0,
            0.375,
            "BACK - ESC",
        ),
    ];

    for mut glow in retail_lobby_background("ingame_options")
        .into_iter()
        .filter(|w| w.id.contains("/glow_"))
    {
        glow.rect.horz_align = 4;
        glow.rect.vert_align = 4;
        widgets.insert(1, glow);
    }
    if let Some(info) = info {
        let mut mode = retail_title("ingame_options/mode", 414.0, 28.0, 272.0, &info.mode);
        mode.style.text_align_mode = 4;
        mode.style.text_align_x = 0.0;
        mode.style.text_scale = 0.35;
        widgets.push(mode);
        if let Some(text) = &info.description {
            let mut description = label(
                "ingame_options/description",
                414.0,
                64.0,
                272.0,
                60.0,
                0.375,
                text,
            );
            description.style.font_enum = 3;
            description.style.text_wrap = true;
            description.style.fore_color = [1.0, 1.0, 1.0, 0.75];
            widgets.push(description);
        }
        let mut map = retail_title("ingame_options/map_name", 424.0, 148.0, 240.0, &info.map);
        map.style.text_align_mode = 4;
        map.style.text_align_x = 4.0;
        map.style.text_scale = 0.375;
        widgets.push(map);
        if let Some(icon) = &info.icon {
            widgets.push(tinted_image(
                "ingame_options/team",
                -32.0,
                94.0,
                128.0,
                128.0,
                &icon.display(),
                [1.0, 1.0, 1.0, 0.3],
            ));
        }
        if let Some(compass) = &info.compass {
            widgets.push(image(
                "ingame_options/map",
                424.0,
                171.0,
                240.0,
                240.0,
                compass,
            ));
        }
    }
    for (i, (id, text, cmds)) in [
        (
            "choose_class",
            "Choose Class",
            vec![ScreenCmd::Open("ingame_class".into())],
        ),
        // Edits apply at the next spawn (`session::class_edit`).
        (
            "create_class",
            "Create a Class",
            vec![ScreenCmd::Open("class_setup".into())],
        ),
        (
            "change_skin",
            "Change Skin",
            vec![ScreenCmd::Emit(UiIntent::ChangeSkin)],
        ),
        // CoD Online's looks go on during the match (`assets::codol_looks`).
        (
            "character",
            "Character",
            vec![ScreenCmd::Open(crate::appearance::SCREEN.into())],
        ),
        (
            "change_team",
            "Change Team",
            vec![
                ScreenCmd::Emit(UiIntent::ChangeTeam),
                ScreenCmd::CloseAll,
            ],
        ),
        ("mute_players", "Mute Players", vec![]),
        (
            "options",
            "Options",
            vec![ScreenCmd::Open("options".into())],
        ),
        (
            "leave",
            "Leave Game",
            vec![ScreenCmd::Open("leave_game".into())],
        ),
    ]
    .into_iter()
    // Free-for-all has no other team to join.
    .filter(|(id, _, _)| match *id {
        "change_team" => info.is_none_or(|info| info.team_mode),
        "choose_class" | "create_class" => info.is_none_or(|info| !info.sandbox && !info.gun_game),
        "change_skin" => info.is_some_and(|info| info.sandbox),
        "character" => diag::edition::is_cod_online(),
        _ => true,
    })
    .enumerate()
    {
        let mut row = retail_button(
            &format!("ingame_options/{id}"),
            -64.0,
            64.0 + i as f32 * 20.0,
            text,
            cmds,
        );
        if row.on_activate.is_empty() {
            row.style.fore_color = [0.4, 0.4, 0.4, 1.0];
            row.focusable = false;
        }
        widgets.push(row);
    }
    Screen {
        id: "ingame_options".into(),
        layer: UiLayer::Shell,
        modality: Modality::Opaque,
        background: None,
        bed: None,
        widgets,
        focus_overrides: vec![],
        on_open: vec![],
        on_back: vec![ScreenCmd::Back],
    }
}

pub(super) fn leave_game() -> Screen {
    let mut widgets = vec![dim("leave_game/dim"), {
        let mut panel = dim("leave_game/panel");
        panel.rect = Rect640 {
            x: 170.0,
            y: 156.0,
            w: 300.0,
            h: 84.0,
            horz_align: 1,
            vert_align: 1,
        };
        panel.style.fore_color = [0.5, 0.5, 0.5, 1.0];
        panel
    }];
    let mut title = retail_title("leave_game/title", 170.0, 156.0, 300.0, "LEAVE GAME?");
    title.rect.h = 24.0;
    title.style.text_scale = 0.375;
    title.style.text_align_mode = 5;
    title.style.text_align_x = 0.0;
    widgets.push(title);
    for (i, (id, text, cmd)) in [
        ("yes", "Yes", ScreenCmd::Emit(UiIntent::Disconnect)),
        ("no", "No", ScreenCmd::Back),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = retail_button(
            &format!("leave_game/{id}"),
            174.0,
            200.0 + i as f32 * 20.0,
            text,
            vec![cmd],
        );
        row.rect.w = 292.0;
        row.focus_order = Some(if id == "no" { 0 } else { 1 });
        row.style.background = "popup_button_selection_bar".into();
        row.style.text_align_x = -24.0;
        widgets.push(row);
    }
    Screen {
        id: "leave_game".into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: vec![],
        on_open: vec![],
        on_back: vec![ScreenCmd::Back],
    }
}

pub(super) fn selected_game_map<'a>(maps: &'a [String], setup: Option<&'a GameSetupDraft>) -> Option<&'a str> {
    // A Sandbox map listed for multiplayer isn't in the menu's own list.
    if let Some(selected) = setup.and_then(|setup| setup.selected_map.as_deref())
        && selected.starts_with("sandbox:")
        && super::offered_maps(maps).iter().any(|map| map == selected)
    {
        return Some(selected);
    }
    if let Some(selected) = setup.and_then(|setup| setup.selected_map.as_deref())
        && maps.iter().any(|map| map == selected)
    {
        return maps
            .iter()
            .find(|map| map.as_str() == selected)
            .map(String::as_str);
    }
    // CoD Online lists only its own maps: its first multiplayer map.
    maps.iter()
        .find(|map| map.starts_with("iw4:"))
        .or_else(|| maps.iter().find(|map| map.starts_with("codol:mp_")))
        .map(String::as_str)
}

#[cfg(test)]
mod picked_sandbox_map_tests {
    /// A Sandbox map picked in Create Game stays picked (it used to fall back
    /// to the first MW2 map). Needs a `Maps/xmas_rust.json` listed for
    /// multiplayer in `JMOD_MAPS_DIR` (run with it set to the jmod Maps folder).
    #[test]
    #[ignore]
    fn picked_multiplayer_sandbox_map_is_kept() {
        let maps = vec!["iw4:mp_abandon".to_owned(), "iw4:mp_rust".to_owned()];
        let setup = crate::menu::GameSetupDraft {
            selected_map: Some("sandbox:xmas_rust".into()),
            ..Default::default()
        };
        assert_eq!(super::selected_game_map(&maps, Some(&setup)), Some("sandbox:xmas_rust"));
        assert_eq!(crate::screens::launch_zone("sandbox:xmas_rust"), "sandbox_xmas_rust");
    }
}

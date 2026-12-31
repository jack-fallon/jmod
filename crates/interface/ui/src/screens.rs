use assets::{LocalizeCatalog, MenuCatalog};

use crate::UiLayer;
use crate::class_icons::{cac_material_iwd_stem, pretty_weapon_name};
use crate::class_setup::{ClassEditRow, ClassLoadoutCatalog, ClassSetupScratch, ClassSlotState};
use crate::menu::{GameLobbyRole, GamePrivacy, GameSetupDraft};
use crate::menu_import;
use crate::model::{
    Content, Enabled, Modality, Rect640, Screen, ScreenCmd, Style, UiIntent, Widget,
};
use crate::options::{BindingView, OptionsControlGroup, OptionsDepth, OptionsState, OptionsTab};

mod cod_online;
mod future_warfare;
mod jmod;
pub(crate) mod modes;
mod player;
mod ssx_maps;

#[derive(Clone, Copy, Debug, Default)]
pub struct Host<'a> {
    pub in_game: bool,
    pub match_info: Option<&'a InGameMenuInfo>,
    pub class_store: Option<&'a crate::SessionClassStore>,
    pub class_pending: bool,
    pub class_status: Option<&'a str>,
    pub initial_class_select: bool,
    pub maps: &'a [String],

    pub menus: Option<&'a MenuCatalog>,
    pub loc: Option<&'a LocalizeCatalog>,
    pub classes: Option<&'a ClassSetupScratch>,
    pub loadout: Option<&'a ClassLoadoutCatalog>,
    pub game_setup: Option<&'a GameSetupDraft>,
    pub settings: Option<&'a frame::GameSettings>,
    pub options: Option<&'a OptionsState>,
    pub bindings: Option<&'a BindingView>,
    pub browser_enabled: bool,
    pub browser: Option<&'a net::MasterBrowserSnapshot>,
    pub bridge: Option<&'a net::MasterBridgeState>,
}

impl<'a> Host<'a> {
    pub fn with_maps(maps: &'a [String]) -> Self {
        Self {
            maps,
            in_game: false,
            match_info: None,
            class_store: None,
            class_pending: false,
            class_status: None,
            initial_class_select: false,
            menus: None,
            loc: None,
            classes: None,
            loadout: None,
            game_setup: None,
            settings: None,
            options: None,
            bindings: None,
            browser_enabled: false,
            browser: None,
            bridge: None,
        }
    }
}

pub fn lookup(id: &str, host: Host<'_>) -> Option<Screen> {
    let mut screen = lookup_plain(id, host)?;
    if diag::edition::is_cod_online() {
        cod_online::dress(&mut screen, &host);
    }
    Some(screen)
}

fn lookup_plain(id: &str, host: Host<'_>) -> Option<Screen> {
    let fw = diag::edition::is_future_warfare();
    match id {
        // Future Warfare has its own main menu and local-match setup; jmod's
        // main menu is MW2's, rewritten in resolve_open.
        "main" if fw => Some(future_warfare::main_menu(host.menus)),
        "main" if diag::edition::is_cod_online() => Some(cod_online::main_menu(host)),
        id if cod_online::MODE_PICKERS.iter().any(|(screen, _)| *screen == id) => {
            let (screen, _) = *cod_online::MODE_PICKERS
                .iter()
                .find(|(screen, _)| *screen == id)?;
            let maps = cod_online::mode_picker_maps(screen, host.maps);
            let title = cod_online::picker_title(&host, screen);
            Some(sandbox_picker_of(maps, host.game_setup, screen, None, title))
        }
        "multiplayer" if fw => Some(future_warfare::multiplayer(host)),
        "ingame_options" => Some(ingame_options(host.match_info)),
        "ingame_class" => Some(ingame_class(host)),
        crate::player_profile::SCREEN => Some(player::player_menu(host)),
        crate::player_profile::CARDS => Some(player::card_picker(host)),
        crate::player_profile::EMBLEMS => Some(player::emblem_picker(host)),
        crate::player_profile::PRESTIGES if !diag::edition::is_cod_online() => Some(player::prestige_picker(host)),
        "leave_game" => Some(leave_game()),
        "quit_confirm" => Some(quit_confirm()),
        CLASS_CHANGE_CONFIRM => Some(class_change_confirm()),
        "map_setup" => Some(map_setup(host.maps, host.game_setup)),
        "sandbox_maps" if !fw => Some(sandbox_picker(
            host.maps,
            host.game_setup,
            "sandbox_maps",
            None,
        )),
        ssx_maps::SCREEN if !fw => Some(ssx_maps::screen(ssx_maps::installed_races())),
        "sandbox_maps" => Some(sandbox_categories(host.maps)),
        // jmod's Sandbox is one tabbed picker; a group's old screen opens it
        // on that group's tab.
        id if !fw && sandbox_category_of_screen(id).is_some() => sandbox_category_of_screen(id)
            .map(|category| {
                let tab = MAP_TABS.iter().position(|(tab, _, _)| *tab == category);
                sandbox_picker(host.maps, host.game_setup, id, tab)
            }),
        id if sandbox_category_of_screen(id).is_some() => sandbox_category_of_screen(id)
            .map(|category| sandbox_maps(host.maps, host.game_setup, category)),
        "lobby_game_setup" if fw => Some(future_warfare::setup(host.game_setup)),
        "game_bot_select" if fw => Some(future_warfare::bots(host.game_setup)),
        "game_mode_select" if fw => Some(future_warfare::modes(host.game_setup)),
        "lobby_game_setup" => Some(jmod::lobby_game_setup(
            host.game_setup,
            host.browser_enabled,
        )),
        "game_mode_select" => Some(jmod::game_mode_select(host.game_setup)),
        "bot_model_pool" if !fw => Some(jmod::bot_model_pool(host.game_setup, host.settings)),
        "match_presets" if !fw => Some(jmod::match_presets(host.game_setup)),
        "bot_team_packs" if !fw => Some(jmod::bot_team_packs(host.settings)),
        "game_map_select" => Some(game_map_select(host.maps, host.game_setup)),
        modes::ZOMBIES_LOBBY if !fw => {
            Some(jmod::game_lobby(id, host.maps, host.game_setup, host.bridge, host.settings))
        }
        modes::ZOMBIES_MAPS if !fw => Some(modes::zombies_map_select(host.maps, host.game_setup)),
        modes::ZOMBIES_SETUP if !fw => {
            Some(modes::zombies_setup(host.maps, host.game_setup, host.settings, host.browser_enabled))
        }
        modes::CAMPAIGN if !fw => Some(modes::campaign(host.maps, host.game_setup)),
        "game_lobby" => Some(game_lobby(
            host.maps,
            host.game_setup,
            host.bridge,
            host.settings,
        )),
        "find_lobbies" => Some(find_lobbies(
            host.browser_enabled,
            host.browser,
            host.bridge,
        )),
        "class_setup" => Some(class_setup(host)),
        crate::appearance::SCREEN if diag::edition::is_cod_online() => {
            Some(cod_online::look_menu(host))
        }
        crate::appearance::SCREEN if !fw => Some(appearance_menu(host)),
        "options" | "options_multi" => Some(options(host)),
        _ => None,
    }
}

pub fn resolve_open<'a>(
    catalog: &'a MenuCatalog,
    name: &str,
    mut host: Host<'a>,
) -> Option<Screen> {
    host.menus = host.menus.or(Some(catalog));
    lookup(name, host).or_else(|| {
        let screen = menu_import::import_open(catalog, name)?;
        if screen.id == "main" && !diag::edition::is_future_warfare() {
            Some(jmod::rewrite_main(screen, host.maps, host.game_setup))
        } else {
            Some(screen)
        }
    })
}

pub fn resolve_stack<'a>(
    catalog: &'a MenuCatalog,
    names: &[String],
    host: Host<'a>,
) -> Vec<Screen> {
    names
        .iter()
        .filter_map(|name| resolve_open(catalog, name, host))
        .collect()
}

fn selected_game_map<'a>(maps: &'a [String], setup: Option<&'a GameSetupDraft>) -> Option<&'a str> {
    if !diag::edition::is_future_warfare() {
        return jmod::selected_game_map(maps, setup);
    }
    if let Some(selected) = setup.and_then(|setup| setup.selected_map.as_deref())
        && maps.iter().any(|map| map == selected)
    {
        return maps
            .iter()
            .find(|map| map.as_str() == selected)
            .map(String::as_str);
    }
    maps.iter()
        .find(|map| map.as_str() == "nx1:mp_nx_pitstop")
        .or_else(|| maps.iter().find(|map| map.starts_with("nx1:")))
        .map(String::as_str)
}

fn game_map_label(map: &str) -> String {
    match map.split_once(':') {
        Some(("nx1", zone)) if !zone.starts_with("mp_") => {
            return zone
                .trim_start_matches("nx_")
                .replace('_', " ")
                .to_ascii_uppercase();
        }
        Some(("nx1", zone)) => return zone.trim_start_matches("mp_").to_ascii_uppercase(),
        Some(("sandbox", name)) => return name.replace('_', " ").to_ascii_uppercase(),
        _ => {}
    }
    if let Some(title) = assets::level_title(map) {
        return title;
    }
    map.split_once(':')
        .map_or(map, |(_, zone)| zone)
        .trim_start_matches("mp_")
        .replace('_', " ")
        .to_ascii_uppercase()
}

/// Where a player's own map pictures go: `<game>_<zone>.png`, such as
/// `t6_mp_raid.png` or `sandbox_flatgrass.png`. They win over the game's.
pub(crate) const MAP_PREVIEW_DIR: &str = "Data/map_previews";

/// A custom picture for a map, when one is there (looked up once a map).
fn custom_map_preview(map: &str) -> Option<String> {
    static FOUND: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Option<String>>>,
    > = std::sync::OnceLock::new();
    let cache = FOUND.get_or_init(Default::default);
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache
        .entry(map.to_owned())
        .or_insert_with(|| {
            let name = map.replace(':', "_");
            let path = std::path::Path::new(MAP_PREVIEW_DIR).join(format!("{name}.png"));
            path.is_file().then(|| format!("file:{}", path.display()))
        })
        .clone()
}

fn game_preview_stem(map: &str) -> String {
    if let Some(custom) = custom_map_preview(map) {
        return custom;
    }
    if map == "sandbox:vacant_after_hours" {
        return "iw4:material/preview_mp_vacant".into();
    }
    if let Some(picture) = assets::level_picture(map) {
        return picture;
    }
    let Some((game, zone)) = map.split_once(':') else {
        return format!("preview_{map}");
    };
    if game == "nx1" {
        return format!("nx1_ui/loadscreen_{zone}");
    }
    let image = if game == "t5" {
        format!("loadscreen_{zone}")
    } else {
        format!("preview_{zone}")
    };
    format!("{game}:material/{image}")
}

pub fn game_lobby(
    maps: &[String],
    setup: Option<&GameSetupDraft>,
    bridge: Option<&net::MasterBridgeState>,
    settings: Option<&frame::GameSettings>,
) -> Screen {
    if !diag::edition::is_future_warfare() {
        return jmod::game_lobby("game_lobby", maps, setup, bridge, settings);
    }
    let selected = match bridge {
        Some(net::MasterBridgeState::Hosting { map, .. })
        | Some(net::MasterBridgeState::Joined { map, .. }) => Some(map.as_str()),
        _ => selected_game_map(maps, setup),
    };
    let privacy = setup.map_or(GamePrivacy::Private, |setup| setup.privacy);
    let role = setup.map_or(GameLobbyRole::Host, |setup| setup.role);
    let is_host = role == GameLobbyRole::Host;
    let privacy_label = match privacy {
        GamePrivacy::Private => "LOCAL LOBBY",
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
        _ => (vec![(local_name, true)], 18),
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
        _ => setup.map_or_else(
            || sim::host_game_mode_kind().display_name(),
            |setup| setup.selected_mode.display_name(),
        ),
    };
    let mut widgets = retail_lobby_background("game_lobby");
    widgets.extend(future_warfare::header("game_lobby", "LOCAL MATCH SETUP"));
    widgets.extend([
        tinted_panel(
            "game_lobby/list_shade",
            -107.0,
            57.0,
            334.0,
            180.0,
            [0.0, 0.0, 0.0, 0.42],
        ),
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
    widgets.push(label(
        "game_lobby/bots",
        432.0,
        100.0,
        252.0,
        22.0,
        0.3,
        &format!("{} BOTS", setup.map_or(2, |setup| setup.bot_count)),
    ));
    widgets.push(label(
        "game_lobby/loadout_note",
        432.0,
        135.0,
        252.0,
        38.0,
        0.23,
        "NX1 / MW2 MIXED LOADOUTS",
    ));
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
    widgets.push(retail_button(
        "game_lobby/classes",
        -107.0,
        if is_host { 134.0 } else { 86.0 },
        "@MENU_CREATE_A_CLASS_CAPS",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Open("class_setup".into()),
        ],
    ));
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
            110.0,
            "@MENU_GAME_SETUP_CAPS",
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Open("lobby_game_setup".into()),
            ],
        ));
    } else if privacy == GamePrivacy::Public {
        widgets.push(retail_button(
            "game_lobby/vote",
            -107.0,
            106.0,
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
            "NO NX1 MAPS FOUND",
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
            "game_lobby/game_setup" => Some("Change the map and game mode.".into()),
            "game_lobby/vote" => Some("Vote to skip the current map.".into()),
            "game_lobby/back" => Some("Leave this lobby.".into()),
            _ => None,
        };
    }
    Screen {
        id: "game_lobby".into(),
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

const MAPS_PER_PAGE: usize = 16;
const IW4_BASE_MAPS: &[&str] = &[
    "mp_afghan",
    "mp_derail",
    "mp_estate",
    "mp_favela",
    "mp_highrise",
    "mp_invasion",
    "mp_checkpoint",
    "mp_quarry",
    "mp_rundown",
    "mp_rust",
    "mp_boneyard",
    "mp_nightshift",
    "mp_subbase",
    "mp_terminal",
    "mp_underpass",
    "mp_brecourt",
];
const IW4_DLC_MAPS: &[&str] = &[
    "mp_complex",
    "mp_compact",
    "mp_storm",
    "mp_crash",
    "mp_overgrown",
    "mp_abandon",
    "mp_fuel2",
    "mp_strike",
    "mp_trailerpark",
    "mp_vacant",
];

/// MW2 usermaps: the folders under the MW2 install's `usermaps/`. The
/// install is a folder inside the games root (`mw2_game_files_macos/`), or
/// the games root itself.
fn iw4_usermaps() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let Ok(root) = assets::games_root_from_env() else {
            return Vec::new();
        };
        let installs = std::iter::once(root.0.clone()).chain(
            std::fs::read_dir(&root.0)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir()),
        );
        let mut names: Vec<String> = installs
            .flat_map(|install| {
                std::fs::read_dir(install.join("usermaps"))
                    .into_iter()
                    .flatten()
            })
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().to_str().map(str::to_ascii_lowercase))
            .collect();
        names.sort();
        names.dedup();
        names
    })
}

/// The maps Create Game and PLAY list: every discovered map but IW4x's
/// `zone/dlc` ports of other games' maps (see `is_offered_map`).
pub(crate) fn offered_maps(menu_maps: &[String]) -> Vec<String> {
    let mut maps: Vec<String> = menu_maps
        .iter()
        .filter(|map| is_offered_map(map))
        .cloned()
        .collect();
    // Sandbox maps made for multiplayer (`settings.multiplayer`).
    for map in assets::sandbox::layout::multiplayer_maps() {
        let map = format!("sandbox:{map}");
        if !maps.contains(&map) {
            maps.push(map);
        }
    }
    maps
}

/// The zone a listed map loads as: `sandbox:<name>` is its Sandbox zone.
pub(crate) fn launch_zone(map: &str) -> String {
    match map.strip_prefix("sandbox:") {
        Some(name) => assets::sandbox::layout::sandbox_zone_for_map(name),
        None => map.to_owned(),
    }
}

/// Whether a map is offered. IW4x's `zone/dlc` ports of other games' maps
/// (`mp_backlot`, `mp_crash_snow`, `mp_seatown`) need IW4x's own assets:
/// they load untextured and crash, and the real ones come from those games.
pub(crate) fn is_offered_map(map: &str) -> bool {
    match map.split_once(':') {
        Some(("iw4", zone)) => {
            assets::level_kind(map).is_some()
                || IW4_BASE_MAPS.contains(&zone)
                || IW4_DLC_MAPS.contains(&zone)
                || iw4_usermaps().iter().any(|name| name == zone)
        }
        _ => true,
    }
}

struct GameMapPage<'a> {
    label: String,
    maps: Vec<&'a String>,
}

fn push_map_pages<'a>(pages: &mut Vec<GameMapPage<'a>>, label: &str, maps: Vec<&'a String>) {
    let page_count = maps.len().div_ceil(MAPS_PER_PAGE);
    for (index, chunk) in maps.chunks(MAPS_PER_PAGE).enumerate() {
        pages.push(GameMapPage {
            label: if page_count > 1 {
                format!("{label} {}", index + 1)
            } else {
                label.to_owned()
            },
            maps: chunk.to_vec(),
        });
    }
}

fn game_map_pages(maps: &[String]) -> Vec<GameMapPage<'_>> {
    let mut iw4_base = Vec::new();
    let mut iw4_dlc = Vec::new();
    let mut iw4_other = Vec::new();
    let mut sandbox = Vec::new();
    let mut campaign = Vec::new();
    let mut zombies = Vec::new();
    let mut spec_ops = Vec::new();
    let mut nx1_campaign = Vec::new();
    let mut foreign = [
        ("iw3", "COD4 MAPS", Vec::new()),
        ("t4", "WORLD AT WAR MAPS", Vec::new()),
        ("t5", "BLACK OPS MAPS", Vec::new()),
        ("iw5", "MW3 MAPS", Vec::new()),
        ("t6", "BLACK OPS II MAPS", Vec::new()),
        ("nx1", "FUTURE WARFARE MAPS", Vec::new()),
        ("codol", "COD ONLINE MAPS", Vec::new()),
        ("minecraft", "MINECRAFT MAPS", Vec::new()),
    ];
    for map in maps.iter().filter(|map| is_offered_map(map)) {
        match assets::level_kind(map) {
            Some(assets::LevelKind::Campaign) => campaign.push(map),
            Some(assets::LevelKind::Zombies) => zombies.push(map),
            Some(assets::LevelKind::SpecOps) => spec_ops.push(map),
            None => {}
        }
        if assets::level_kind(map).is_some() {
            continue;
        }
        let Some((game, zone)) = map.split_once(':') else {
            continue;
        };
        match game {
            "iw4" if IW4_BASE_MAPS.contains(&zone) => iw4_base.push(map),
            "iw4" if IW4_DLC_MAPS.contains(&zone) => iw4_dlc.push(map),
            "iw4" => iw4_other.push(map),
            "sandbox" => sandbox.push(map),
            "nx1" if !zone.starts_with("mp_") => nx1_campaign.push(map),
            _ => {
                if let Some((_, _, maps)) = foreign.iter_mut().find(|(name, _, _)| *name == game) {
                    maps.push(map);
                }
            }
        }
    }
    let mut pages = Vec::new();
    push_map_pages(&mut pages, "SANDBOX MAPS", sandbox);
    push_map_pages(&mut pages, "MW2 MAPS", iw4_base);
    push_map_pages(&mut pages, "MW2 DLC MAPS", iw4_dlc);
    push_map_pages(&mut pages, "MW2 USERMAPS", iw4_other);
    push_map_pages(&mut pages, "CAMPAIGN", campaign);
    push_map_pages(&mut pages, "ZOMBIES", zombies);
    push_map_pages(&mut pages, "SPEC OPS", spec_ops);
    push_map_pages(&mut pages, "NX1 CAMPAIGN", nx1_campaign);
    for (_, label, maps) in foreign {
        push_map_pages(&mut pages, label, maps);
    }
    pages
}

pub(crate) fn game_map_page_count(maps: &[String]) -> usize {
    game_map_pages(maps).len()
}

fn map_picker(
    id: &str,
    title: &str,
    maps: &[String],
    tab: Option<usize>,
    page_index: usize,
    previewed: Option<&str>,
    activate: impl Fn(&str) -> Vec<ScreenCmd>,
) -> Vec<Widget> {
    if !diag::edition::is_future_warfare() {
        return jmod::map_picker(id, title, maps, tab, page_index, previewed, activate);
    }
    let pages = game_map_pages(maps);
    let page_index = page_index.min(pages.len().saturating_sub(1));
    let page = pages.get(page_index);
    let selected = page.and_then(|page| {
        previewed
            .filter(|selected| page.maps.iter().any(|map| map.as_str() == *selected))
            .map(str::to_owned)
            .or_else(|| page.maps.first().map(|map| (*map).clone()))
    });
    let page_maps = page.map_or(&[][..], |page| page.maps.as_slice());
    let row_h = (300.0 / page_maps.len().max(1) as f32).min(18.0);
    let mut widgets = retail_lobby_background(id);
    widgets.extend(future_warfare::header(id, title));
    widgets.extend([
        label(
            &format!("{id}/page"),
            48.0,
            72.0,
            226.0,
            20.0,
            0.3,
            page.map_or("NO MAPS", |page| page.label.as_str()),
        ),
        retail_button(
            &format!("{id}/back"),
            40.0,
            414.0,
            "BACK",
            vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
        ),
    ]);
    widgets.push(tinted_panel(
        &format!("{id}/list"),
        -107.0,
        70.0,
        388.0,
        316.0,
        [0.0, 0.0, 0.0, 0.12],
    ));
    widgets.push(tinted_panel(
        &format!("{id}/preview_panel"),
        300.0,
        70.0,
        308.0,
        320.0,
        [0.0, 0.0, 0.0, 0.7],
    ));
    if pages.len() > 1 {
        let previous = if page_index == 0 {
            pages.len() - 1
        } else {
            page_index - 1
        };
        let next = (page_index + 1) % pages.len();
        let mut previous_button = retail_button(
            &format!("{id}/previous_page"),
            40.0,
            388.0,
            "< PREVIOUS",
            vec![ScreenCmd::Emit(UiIntent::SelectGameMapPage(
                previous as u32,
            ))],
        );
        previous_button.rect.w = 120.0;
        previous_button.style.text_align_x = -4.0;
        widgets.push(previous_button);
        let mut next_button = retail_button(
            &format!("{id}/next_page"),
            162.0,
            388.0,
            "NEXT >",
            vec![ScreenCmd::Emit(UiIntent::SelectGameMapPage(next as u32))],
        );
        next_button.rect.w = 120.0;
        next_button.style.text_align_x = -4.0;
        widgets.push(next_button);
    }
    if page_maps.is_empty() {
        widgets.push(label(
            &format!("{id}/empty"),
            48.0,
            94.0,
            226.0,
            22.0,
            0.26,
            "no mp_* maps under JMOD_GAMES",
        ));
    }
    for (index, map) in page_maps.iter().enumerate() {
        let marked = selected.as_deref() == Some(map.as_str());
        let mut choice = retail_button(
            &format!("{id}/{map}"),
            48.0,
            94.0 + index as f32 * row_h,
            &if marked {
                format!("> {}", game_map_label(map))
            } else {
                game_map_label(map)
            },
            activate(map),
        );
        choice.rect.w = 226.0;
        choice.rect.h = (row_h - 1.0).max(8.0);
        choice.style.text_scale = if row_h >= 14.0 { 0.3 } else { 0.22 };
        choice.style.text_align_x = -8.0;
        widgets.push(choice);
    }
    if let Some(map) = selected.as_deref() {
        widgets.push(image(
            &format!("{id}/preview"),
            316.0,
            108.0,
            276.0,
            155.0,
            &game_preview_stem(map),
        ));
        widgets.push(label(
            &format!("{id}/map_name"),
            316.0,
            82.0,
            276.0,
            22.0,
            0.36,
            &game_map_label(map),
        ));
        widgets.push(label(
            &format!("{id}/map_identity"),
            316.0,
            274.0,
            276.0,
            20.0,
            0.26,
            map,
        ));
    }
    widgets
}

fn map_picker_screen(id: &str, widgets: Vec<Widget>) -> Screen {
    Screen {
        id: id.into(),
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

pub fn game_map_select(maps: &[String], setup: Option<&GameSetupDraft>) -> Screen {
    let previewed = setup.and_then(|setup| {
        setup
            .previewed_map
            .as_deref()
            .or(setup.selected_map.as_deref())
    });
    let mut maps = offered_maps(maps);
    // Maps that can't host the picked mode aren't offered for it.
    if let Some(setup) = setup {
        let kind = setup.selected_mode.kind();
        maps.retain(|map| jmod::map_mode_unavailable(map, kind).is_none());
    }
    let widgets = map_picker(
        "game_map_select",
        "@MENU_CHOOSE_MAP_CAP",
        &maps,
        setup.and_then(|setup| setup.map_tab),
        setup.map_or(0, |setup| setup.map_page),
        previewed,
        |map| {
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGameMap(map.to_owned())),
                ScreenCmd::Back,
            ]
        },
    );
    map_picker_screen("game_map_select", widgets)
}

pub fn find_lobbies(
    enabled: bool,
    browser: Option<&net::MasterBrowserSnapshot>,
    bridge: Option<&net::MasterBridgeState>,
) -> Screen {
    let joining = match bridge {
        Some(net::MasterBridgeState::Connecting { .. })
        | Some(net::MasterBridgeState::Joining { .. }) => {
            Some(("joining", "JOINING LOBBY...".to_owned()))
        }
        Some(net::MasterBridgeState::Failed { error, .. }) => {
            Some(("join_error", format!("JOIN FAILED: {error}")))
        }
        Some(net::MasterBridgeState::Closed { reason, .. }) => {
            Some(("join_error", format!("SESSION CLOSED: {reason:?}")))
        }
        Some(net::MasterBridgeState::Hosting { .. })
        | Some(net::MasterBridgeState::Joined { .. })
        | Some(net::MasterBridgeState::Left { .. })
        | None => None,
    };
    let mut widgets = retail_lobby_background("find_lobbies");
    let mut search_again = retail_button(
        "find_lobbies/search_again",
        40.0,
        92.0,
        "SEARCH AGAIN",
        vec![ScreenCmd::Emit(UiIntent::RefreshServers)],
    );
    search_again.focus_order = Some(0);
    let mut back = retail_button(
        "find_lobbies/back",
        40.0,
        414.0,
        "BACK",
        vec![ScreenCmd::Back],
    );
    back.focus_order = Some(u32::MAX);
    widgets.extend([
        retail_title("find_lobbies/title", 40.0, 28.0, 400.0, "FIND LOBBIES"),
        search_again,
        back,
    ]);
    widgets.extend(column_strip(
        "find_lobbies/status_panel",
        40.0,
        132.0,
        568.0,
        148.0,
    ));
    let mut rows = 0;
    if let Some(browser) = browser.filter(|_| enabled) {
        // LAN hosts not trusted yet come first: choosing one accepts its
        // pairing code (shown in the host's lobby) and joins it.
        for host in browser.lan_hosts.iter().filter(|host| !host.trusted) {
            if rows >= LOBBY_ROWS {
                break;
            }
            widgets.push(lan_host_row(rows, host, joining.is_some()));
            rows += 1;
        }
        for advert in browser.adverts.iter() {
            if rows >= LOBBY_ROWS {
                break;
            }
            widgets.push(lobby_row(rows, advert, joining.is_some()));
            rows += 1;
        }
    }

    let status = joining.or_else(|| {
        if !enabled {
            return Some((
                "config",
                "SET JMOD_MASTER_ADDR AND JMOD_MASTER_SERVER_NAME".to_owned(),
            ));
        }
        let Some(browser) = browser else {
            return Some(("connecting", "CONNECTING TO MASTER...".to_owned()));
        };
        let untrusted = browser.lan_hosts.iter().any(|host| !host.trusted);
        if let Some(error) = &browser.error {
            Some(("error", format!("SERVICE ERROR: {error}")))
        } else if browser.adverts.is_empty() && untrusted {
            Some((
                "lan_trust",
                "CHECK THE CODE MATCHES THE ONE IN THE HOST'S LOBBY, THEN CHOOSE THE HOST"
                    .to_owned(),
            ))
        } else if browser.lan
            && browser.adverts.is_empty()
            && browser.generation == 0
            && browser.loading
        {
            Some(("loading", "SEARCHING THE LOCAL NETWORK...".to_owned()))
        } else if browser.lan && browser.adverts.is_empty() {
            Some((
                "empty",
                "NO LAN GAME FOUND. TO HOST: CREATE GAME, GAME SETUP, MAKE PUBLIC".to_owned(),
            ))
        } else if browser.loading && browser.adverts.is_empty() {
            Some(("loading", "SEARCHING FOR PUBLIC LOBBIES...".to_owned()))
        } else if browser.adverts.is_empty() {
            Some(("empty", "NO JOINABLE PUBLIC LOBBY FOUND".to_owned()))
        } else {
            None
        }
    });
    if let Some((kind, text)) = status {
        let y = if rows == 0 { 150.0 } else { 288.0 };
        widgets.push(label(
            &format!("find_lobbies/{kind}"),
            52.0,
            y,
            536.0,
            26.0,
            0.28,
            &text,
        ));
    }
    find_lobbies_screen(widgets)
}

const LOBBY_ROWS: usize = 6;
const LOBBY_ROW_H: f32 = 20.0;

fn lan_host_row(index: usize, host: &net::transport::lan::LanHost, joining: bool) -> Widget {
    let caption = format!(
        "{} | LAN {} | CODE {} | TRUST AND JOIN",
        host.name,
        host.address
            .rsplit_once(':')
            .map_or(host.address.as_str(), |(ip, _)| ip),
        host.code,
    );
    let id = format!("find_lobbies/row/{index}");
    let y = 146.0 + index as f32 * LOBBY_ROW_H;
    if joining {
        let mut row = label(&id, 52.0, y, 536.0, LOBBY_ROW_H, 0.25, &caption);
        row.style.fore_color = [0.42, 0.44, 0.46, 1.0];
        return row;
    }
    let mut row = button(
        &id,
        52.0,
        y,
        536.0,
        LOBBY_ROW_H,
        &caption,
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::TrustLanHost(host.code.clone())),
        ],
    );
    row.style.text_scale = 0.25;
    row.style.font_enum = 3;
    row.style.text_align_mode = 4;
    row.style.background = "menu_button_selection_bar".into();
    row.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    row.focus_order = Some(index as u32 + 1);
    row
}

fn lobby_row(index: usize, advert: &net::MasterAdvert, joining: bool) -> Widget {
    let refusal = if !advert.missing.is_empty() {
        Some(format!(
            "NEED {}",
            net::content_names(advert.missing).to_ascii_uppercase()
        ))
    } else if advert.locked {
        Some("CLOSED".to_owned())
    } else if advert.players >= advert.max_players {
        Some("FULL".to_owned())
    } else {
        None
    };
    let caption = format!(
        "{} | {} {} | {}/{} | {}",
        advert.name,
        game_map_label(&advert.map),
        advert.mode.to_ascii_uppercase(),
        advert.players,
        advert.max_players,
        refusal
            .as_deref()
            .unwrap_or(if advert.in_match { "JOIN LIVE" } else { "JOIN" }),
    );
    let id = format!("find_lobbies/row/{index}");
    let y = 146.0 + index as f32 * LOBBY_ROW_H;
    if refusal.is_some() || joining {
        let mut row = label(&id, 52.0, y, 536.0, LOBBY_ROW_H, 0.25, &caption);
        row.style.fore_color = [0.42, 0.44, 0.46, 1.0];
        return row;
    }
    let mut row = button(
        &id,
        52.0,
        y,
        536.0,
        LOBBY_ROW_H,
        &caption,
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::JoinPublicLobby {
                advert_id: advert.id,
                map: advert.map.clone(),
                mode: advert.mode.clone(),
            }),
        ],
    );
    row.style.text_scale = 0.25;
    row.style.font_enum = 3;
    row.style.text_align_mode = 4;
    row.style.background = "menu_button_selection_bar".into();
    row.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    row.focus_order = Some(index as u32 + 1);
    row
}

fn find_lobbies_screen(widgets: Vec<Widget>) -> Screen {
    Screen {
        id: "find_lobbies".into(),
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

/// The popup a living player gets on picking a class mid-match.
pub const CLASS_CHANGE_CONFIRM: &str = "class_change_confirm";

/// Change class now (respawn at once) or keep this life and change at the
/// next spawn. MW2 itself only prints "class will change on respawn"; this
/// uses its popup look (grey band, short selection bars).
pub fn class_change_confirm() -> Screen {
    let prefix = CLASS_CHANGE_CONFIRM;
    let popup = Popup {
        y: 200.0,
        rows: 2,
        crumbs: vec!["CHANGE CLASS".to_owned()],
        preview_h: 0.0,
    };
    let mut widgets = vec![dim(&format!("{prefix}/dim"))];
    widgets.extend(popup.chrome(prefix));
    widgets.push(popup.row(
        &format!("{prefix}/now"),
        0,
        "Change Now (Respawn)",
        vec![ScreenCmd::Emit(UiIntent::ClassChangeTiming(false))],
    ));
    widgets.push(popup.row(
        &format!("{prefix}/next"),
        1,
        "Change Next Life",
        vec![ScreenCmd::Emit(UiIntent::ClassChangeTiming(true))],
    ));
    let mut note = label(
        &format!("{prefix}/note"),
        LIST_X + LIST_W + 24.0,
        popup.y + 6.0,
        300.0,
        36.0,
        0.3,
        "Respawn now with the new class, or keep this life and change when you respawn.",
    );
    note.style.fore_color = [1.0, 1.0, 1.0, 0.75];
    widgets.push(note);
    Screen {
        id: prefix.into(),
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

pub fn quit_confirm() -> Screen {
    Screen {
        id: "quit_confirm".into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets: vec![
            dim("quit_confirm/dim"),
            label(
                "quit_confirm/title",
                170.0,
                190.0,
                300.0,
                28.0,
                0.4,
                "QUIT?",
            ),
            button(
                "quit_confirm/yes",
                170.0,
                230.0,
                140.0,
                28.0,
                "YES",
                vec![ScreenCmd::Emit(UiIntent::Quit)],
            ),
            button(
                "quit_confirm/no",
                330.0,
                230.0,
                140.0,
                28.0,
                "NO",
                vec![ScreenCmd::Back],
            ),
        ],
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

/// What SANDBOX on the main menu offers: the sandbox maps, then every map
/// the menu lists, then the campaign, zombies and Spec Ops levels — all in Sandbox mode.
pub(crate) fn sandbox_menu_maps(menu_maps: &[String]) -> Vec<String> {
    static LEVELS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let mut names = assets::sandbox::layout::list_sandbox_maps();
    for (index, builtin) in assets::sandbox::layout::BUILTIN_MAPS.iter().enumerate() {
        if !names.iter().any(|name| name == builtin) {
            names.insert(index.min(names.len()), (*builtin).to_owned());
        }
    }
    let mut out: Vec<String> = names.iter().map(|name| format!("sandbox:{name}")).collect();
    out.extend(
        menu_maps
            .iter()
            .filter(|map| !map.starts_with("minecraft:") && is_offered_map(map))
            .cloned(),
    );
    let levels = LEVELS.get_or_init(|| {
        assets::games_root_from_env().map_or_else(|_| Vec::new(), |root| assets::list_levels(&root))
    });
    out.extend(levels.iter().cloned());
    static NX1_CAMPAIGN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    out.extend(
        NX1_CAMPAIGN
            .get_or_init(assets::nx1_campaign_maps)
            .iter()
            .cloned(),
    );
    out
}

/// The zone a sandbox picker entry loads.
fn sandbox_menu_zone(map: &str) -> String {
    match map.split_once(':') {
        Some(("sandbox", name)) => assets::sandbox::layout::sandbox_zone_for_map(name),
        _ => map.to_owned(),
    }
}

/// The groups SANDBOX offers before any map, one per game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SandboxCategory {
    Sandbox,
    /// Every game's campaign levels, zombies maps and Spec Ops missions.
    Campaign,
    Zombies,
    SpecOps,
    Multiplayer,
    /// MW3's own multiplayer maps (`iw5:`), when its files are in the games root.
    Mw3,
    /// Black Ops (`t5:`), Black Ops II (`t6:`), COD4 (`iw3:`) and World at
    /// War (`t4:`) maps, each listed when that game's files are installed.
    Bo1,
    Bo2,
    Cod4,
    Waw,
    Nx1,
    /// NX1's campaign levels, without their level scripts.
    Nx1Campaign,
    /// CoD Online's multiplayer maps.
    CodOnline,
    Other,
}

const SANDBOX_CATEGORIES: [(SandboxCategory, &str, &str); 14] = [
    (
        SandboxCategory::Sandbox,
        "sandbox_list_sandbox",
        "SANDBOX MAPS",
    ),
    (
        SandboxCategory::Campaign,
        "sandbox_list_campaign",
        "CAMPAIGN",
    ),
    (SandboxCategory::Zombies, "sandbox_list_zombies", "ZOMBIES"),
    (SandboxCategory::SpecOps, "sandbox_list_spec_ops", "SPEC OPS"),
    (
        SandboxCategory::Multiplayer,
        "sandbox_list_mp",
        "MW2 MULTIPLAYER",
    ),
    (SandboxCategory::Mw3, "sandbox_list_mw3", "MW3 MULTIPLAYER"),
    (SandboxCategory::Bo1, "sandbox_list_bo1", "BLACK OPS"),
    (SandboxCategory::Bo2, "sandbox_list_bo2", "BLACK OPS II"),
    (SandboxCategory::Cod4, "sandbox_list_cod4", "CALL OF DUTY 4"),
    (SandboxCategory::Waw, "sandbox_list_waw", "WORLD AT WAR"),
    (SandboxCategory::CodOnline, "sandbox_list_codol", "COD ONLINE"),
    (SandboxCategory::Nx1, "sandbox_list_nx1", "NX1 MAPS"),
    (
        SandboxCategory::Nx1Campaign,
        "sandbox_list_nx1_campaign",
        "NX1 CAMPAIGN",
    ),
    (SandboxCategory::Other, "sandbox_list_other", "OTHER"),
];

/// The map picker's tabs, in order: label, and whether the tab shows greyed
/// when it has no maps (a game that is not installed) rather than hidden.
pub(crate) const MAP_TABS: [(SandboxCategory, &str, bool); 14] = [
    (SandboxCategory::Sandbox, "SANDBOX", false),
    (SandboxCategory::Multiplayer, "MW2", true),
    (SandboxCategory::Cod4, "COD4", true),
    (SandboxCategory::Waw, "WAW", true),
    (SandboxCategory::Bo1, "BO1", true),
    (SandboxCategory::Mw3, "MW3", true),
    (SandboxCategory::Bo2, "BO2", true),
    (SandboxCategory::CodOnline, "CODOL", false),
    (SandboxCategory::Campaign, "CAMPAIGN", false),
    (SandboxCategory::Zombies, "ZOMBIES", false),
    (SandboxCategory::SpecOps, "SPEC OPS", false),
    (SandboxCategory::Nx1, "NX1", false),
    (SandboxCategory::Nx1Campaign, "NX1 SP", false),
    (SandboxCategory::Other, "OTHER", false),
];

/// A tab's caption: CoD Online's own maps are its MULTIPLAYER there.
pub(crate) fn map_tab_caption(index: usize) -> &'static str {
    match MAP_TABS[index] {
        (SandboxCategory::CodOnline, _, _) if diag::edition::is_cod_online() => "MULTIPLAYER",
        (_, caption, _) => caption,
    }
}

/// The tab a map is listed under.
pub(crate) fn map_tab_of(map: &str) -> usize {
    let category = sandbox_category_of_map(map);
    MAP_TABS
        .iter()
        .position(|(tab, _, _)| *tab == category)
        .unwrap_or(MAP_TABS.len() - 1)
}

/// Which Sandbox map list a screen id is, if it is one.
pub(crate) fn sandbox_category_of_screen(screen: &str) -> Option<SandboxCategory> {
    SANDBOX_CATEGORIES
        .iter()
        .find(|(_, id, _)| *id == screen)
        .map(|(category, _, _)| *category)
}

fn sandbox_category_of_map(map: &str) -> SandboxCategory {
    if diag::edition::is_cod_online() && assets::codol_mission_title(map).is_some() {
        return SandboxCategory::Campaign;
    }
    match assets::level_kind(map) {
        Some(assets::LevelKind::Campaign) => return SandboxCategory::Campaign,
        Some(assets::LevelKind::Zombies) => return SandboxCategory::Zombies,
        Some(assets::LevelKind::SpecOps) => return SandboxCategory::SpecOps,
        None => {}
    }
    match map.split_once(':') {
        Some(("sandbox", _)) => SandboxCategory::Sandbox,
        Some(("codol", zone)) if zone.starts_with("zm_") => SandboxCategory::Zombies,
        Some(("codol", _)) => SandboxCategory::CodOnline,
        Some(("iw4", zone)) if IW4_BASE_MAPS.contains(&zone) || IW4_DLC_MAPS.contains(&zone) => {
            SandboxCategory::Multiplayer
        }
        Some(("iw5", _)) => SandboxCategory::Mw3,
        Some(("t5", _)) => SandboxCategory::Bo1,
        Some(("t6", _)) => SandboxCategory::Bo2,
        Some(("iw3", _)) => SandboxCategory::Cod4,
        Some(("t4", _)) => SandboxCategory::Waw,
        Some(("nx1", zone)) if !zone.starts_with("mp_") => SandboxCategory::Nx1Campaign,
        Some(("nx1", _)) => SandboxCategory::Nx1,
        _ => SandboxCategory::Other,
    }
}

/// The maps one Sandbox group lists.
pub(crate) fn sandbox_category_maps(
    menu_maps: &[String],
    category: SandboxCategory,
) -> Vec<String> {
    sandbox_menu_maps(menu_maps)
        .into_iter()
        .filter(|map| sandbox_category_of_map(map) == category)
        .collect()
}

/// SANDBOX on the main menu: pick a group of maps first.
pub fn sandbox_categories(menu_maps: &[String]) -> Screen {
    let all = sandbox_menu_maps(menu_maps);
    let mut widgets = retail_lobby_background("sandbox_maps");
    widgets.push(retail_title(
        "sandbox_maps/title",
        40.0,
        28.0,
        272.0,
        "SANDBOX",
    ));
    widgets.push(label(
        "sandbox_maps/hint",
        48.0,
        72.0,
        400.0,
        20.0,
        0.3,
        "Choose where to play",
    ));
    // A game whose files are not installed (or are switched off) has no
    // maps and is left out; SANDBOX MAPS is always offered.
    let mut row = 0;
    for (category, screen, title) in SANDBOX_CATEGORIES.iter() {
        let count = all
            .iter()
            .filter(|map| sandbox_category_of_map(map) == *category)
            .count();
        if count == 0 && *category != SandboxCategory::Sandbox {
            continue;
        }
        let index = row;
        row += 1;
        let mut button = retail_button(
            &format!("sandbox_maps/{screen}"),
            48.0,
            96.0 + index as f32 * 24.0,
            &format!("{title}  ({count})"),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGameMapPage(0)),
                ScreenCmd::Open((*screen).into()),
            ],
        );
        button.rect.w = 420.0;
        button.style.text_scale = 0.33;
        widgets.push(button);
    }
    widgets.push(retail_button(
        "sandbox_maps/back",
        40.0,
        414.0,
        "BACK",
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Back],
    ));
    map_picker_screen("sandbox_maps", widgets)
}

/// jmod's Sandbox: every map behind game tabs. Clicking a map picks it;
/// START, or clicking the picked map again, loads it in Sandbox mode.
fn sandbox_picker(
    menu_maps: &[String],
    setup: Option<&GameSetupDraft>,
    screen: &str,
    default_tab: Option<usize>,
) -> Screen {
    sandbox_picker_of(sandbox_menu_maps(menu_maps), setup, screen, default_tab, "SANDBOX")
}

/// The Sandbox picker over `maps`, titled `title`.
fn sandbox_picker_of(
    maps: Vec<String>,
    setup: Option<&GameSetupDraft>,
    screen: &str,
    default_tab: Option<usize>,
    title: &str,
) -> Screen {
    let pick = setup
        .and_then(|setup| setup.sandbox_pick.as_deref())
        .filter(|pick| maps.iter().any(|map| map == pick))
        .map(str::to_owned);
    let start_in = |mode: &str, map: &str| {
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::SelectGameMode(mode.into())),
            ScreenCmd::Emit(UiIntent::LoadMap(sandbox_menu_zone(map))),
        ]
    };
    // CoD Online's Zombies list plays them; everywhere else a level opens to
    // walk around in (jmod plays Zombies from its own lobby).
    let zombies = screen == "codol_zombies";
    let start = |map: &str| start_in(if zombies { "zombies" } else { "sandbox" }, map);
    let mut widgets = jmod::map_picker(
        screen,
        title,
        &maps,
        setup.and_then(|setup| setup.map_tab).or(default_tab),
        setup.map_or(0, |setup| setup.map_page),
        pick.as_deref(),
        |map| {
            if pick.as_deref() == Some(map) {
                start(map)
            } else {
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::PickSandboxMap(map.to_owned())),
                ]
            }
        },
    );
    let mut start_button = retail_button(
        &format!("{screen}/start"),
        388.0,
        414.0,
        &match pick.as_deref() {
            Some(map) => format!("START {}", game_map_label(map)),
            None => "PICK A MAP".to_owned(),
        },
        pick.as_deref().map_or_else(Vec::new, start),
    );
    start_button.rect.w = 220.0;
    widgets.push(start_button);
    if zombies && let Some(map) = pick.as_deref() {
        let mut explore = retail_button(
            &format!("{screen}/explore"),
            388.0,
            438.0,
            "EXPLORE IN SANDBOX",
            start_in("sandbox", map),
        );
        explore.rect.w = 220.0;
        widgets.push(explore);
    }
    map_picker_screen(screen, widgets)
}

/// One Sandbox group's maps: clicking a map picks it (marked, previewed);
/// START, or clicking the picked map again, loads it in Sandbox mode.
pub fn sandbox_maps(
    menu_maps: &[String],
    setup: Option<&GameSetupDraft>,
    category: SandboxCategory,
) -> Screen {
    let (_, screen, title) = SANDBOX_CATEGORIES
        .iter()
        .find(|(c, _, _)| *c == category)
        .copied()
        .unwrap_or(SANDBOX_CATEGORIES[0]);
    let maps = sandbox_category_maps(menu_maps, category);
    let pick = setup
        .and_then(|setup| setup.sandbox_pick.as_deref())
        .filter(|pick| maps.iter().any(|map| map == pick))
        .map(str::to_owned);
    let start = |map: &str| {
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::SelectGameMode("sandbox".into())),
            ScreenCmd::Emit(UiIntent::LoadMap(sandbox_menu_zone(map))),
        ]
    };
    let mut widgets = map_picker(
        screen,
        title,
        &maps,
        None,
        setup.map_or(0, |setup| setup.map_page),
        pick.as_deref(),
        |map| {
            if pick.as_deref() == Some(map) {
                start(map)
            } else {
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::PickSandboxMap(map.to_owned())),
                ]
            }
        },
    );
    // map_picker previews the page's first map when nothing is picked:
    // only a picked map is shown, so START never loads one not chosen.
    if pick.is_none() {
        widgets.retain(|w| {
            !matches!(
                w.id.strip_prefix(screen),
                Some("/preview" | "/map_name" | "/map_identity")
            )
        });
        for w in widgets.iter_mut().filter(|w| w.id.starts_with(screen)) {
            if let Some(name) = w.style.text_key.strip_prefix("> ") {
                w.style.text_key = name.to_owned();
            }
        }
        widgets.push(label(
            &format!("{screen}/pick_hint"),
            316.0,
            150.0,
            276.0,
            22.0,
            0.3,
            "Click a map to choose it",
        ));
    }
    let mut start_button = retail_button(
        &format!("{screen}/start"),
        388.0,
        414.0,
        if pick.is_some() {
            "START"
        } else {
            "PICK A MAP"
        },
        pick.as_deref().map_or_else(Vec::new, start),
    );
    start_button.rect.w = 220.0;
    widgets.push(start_button);
    map_picker_screen(screen, widgets)
}

pub fn map_setup(maps: &[String], setup: Option<&GameSetupDraft>) -> Screen {
    let maps = offered_maps(maps);
    let widgets = map_picker(
        "map_setup",
        "PLAY",
        &maps,
        setup.and_then(|setup| setup.map_tab),
        setup.map_or(0, |setup| setup.map_page),
        setup.and_then(|setup| setup.previewed_map.as_deref()),
        |map| {
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::LoadMap(map.to_owned())),
            ]
        },
    );
    map_picker_screen("map_setup", widgets)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayMapLayout {
    pub maps_n: u32,
    pub iw4_n: u32,
    pub iw5_n: u32,
    pub t5_n: u32,
    pub pages_n: u32,
}

pub fn play_map_layout(maps: &[String]) -> PlayMapLayout {
    let cols = assets::group_mp_maps(maps);
    PlayMapLayout {
        maps_n: maps.len() as u32,
        iw4_n: cols[0].len() as u32,
        iw5_n: cols[1].len() as u32,
        t5_n: cols[2].len() as u32,
        pages_n: game_map_page_count(maps) as u32,
    }
}

const MOVEMENT_BINDS: &[(u32, &str)] = &[
    (27, "Forward"),
    (29, "Move Back"),
    (31, "Move Left"),
    (33, "Move Right"),
    (25, "Stand/Jump"),
    (72, "Crouch"),
    (74, "Prone"),
    (59, "Sprint"),
    (47, "Hold Breath"),
    (37, "Turn Left"),
    (39, "Turn Right"),
    (45, "Hold Strafe"),
];

const ACTION_BINDS: &[(u32, &str)] = &[
    (1, "Fire Weapon"),
    (57, "Aim Down the Sight"),
    (51, "Reload"),
    (66, "Next Weapon"),
    (70, "Previous Weapon"),
    (3, "Melee"),
    (49, "Use"),
    (5, "Throw Frag/Use Equipment"),
    (7, "Throw Special Grenade"),
    (61, "Show Objectives/Scores"),
    (63, "Voice Chat"),
    // The D-pad: left toggles an underbarrel or stock, right uses a killstreak.
    (19, "Attachment Mode (D-pad Left)"),
    (21, "Killstreak (D-pad Right)"),
    (15, "D-pad Up"),
    (17, "D-pad Down"),
    (crate::options::SCREENSHOT_BIND, "Take Screenshot"),
];

/// Ids match the console's `binds::SANDBOX_BIND_NAMES` order.
const SANDBOX_BINDS: &[(u32, &str)] = &[
    (crate::options::SANDBOX_BIND_BASE, "Spawn Menu (hold)"),
    (crate::options::SANDBOX_BIND_BASE + 1, "Undo Last Prop"),
    (
        crate::options::SANDBOX_BIND_BASE + 2,
        "Rotate Carried Prop (hold)",
    ),
    (
        crate::options::SANDBOX_BIND_BASE + 3,
        "Snap Rotation (hold)",
    ),
    (crate::options::SANDBOX_BIND_BASE + 4, "Grow Carried Prop"),
    (crate::options::SANDBOX_BIND_BASE + 5, "Shrink Carried Prop"),
    (
        crate::options::SANDBOX_BIND_BASE + 6,
        "Push Carried Prop Away",
    ),
    (
        crate::options::SANDBOX_BIND_BASE + 7,
        "Pull Carried Prop In",
    ),
    (
        crate::options::SANDBOX_BIND_BASE + 8,
        "Wheel Resizes Prop (hold)",
    ),
];

const LOOK_BINDS: &[(u32, &str)] = &[
    (41, "Look Up"),
    (43, "Look Down"),
    (71, "Center View"),
    (76, "Toggle Aim Down Sight"),
    (77, "Leave Aim Down Sight"),
];

pub fn options(host: Host<'_>) -> Screen {
    let fallback_settings = frame::GameSettings::default();
    let settings = host.settings.unwrap_or(&fallback_settings);
    let fallback_options = OptionsState::default();
    let state = host.options.unwrap_or(&fallback_options);
    let mut widgets = options_background("options");
    if host.in_game {
        widgets.retain(|widget| {
            !widget.id.starts_with("options/background")
                && !widget.id.starts_with("options/cloud")
                && !widget.id.starts_with("options/glow")
                && !widget.id.starts_with("options/theme_art")
        });
        widgets.insert(0, dim("options/game_dim"));
    }
    widgets.extend(options_tabs(state.tab));
    if state.depth == OptionsDepth::ResolutionPicker {
        widgets.extend(resolution_picker(settings, state));
        return options_screen("options", widgets);
    }
    if state.depth == OptionsDepth::FontPicker {
        widgets.extend(font_picker(settings, state));
        return options_screen("options", widgets);
    }
    if state.tab == OptionsTab::Controls && state.depth == OptionsDepth::ControlBinds {
        widgets.extend(options_bind_rows(host, state.control_group));
        if let Some(buffer) = &state.name_buffer {
            widgets.extend(rename_modal(buffer));
        }
        return options_screen("options", widgets);
    }
    let sub_page = (state.depth == OptionsDepth::SubPage).then_some(state.sub_page);
    let (title, rows) = match sub_page {
        Some(page) => (page.title(), page.rows()),
        None => (state.tab.title(), state.tab.rows()),
    };
    widgets.push(retail_title(
        "options/page_title",
        238.0,
        28.0,
        260.0,
        title,
    ));
    if let Some(page) = sub_page {
        // Where this page sits: the parent tab's name above the title.
        widgets.push(label(
            "options/breadcrumb",
            242.0,
            16.0,
            260.0,
            12.0,
            0.2,
            &format!("{}  /", page.parent().title()),
        ));
    }
    if sub_page.is_none() && state.tab == OptionsTab::Crosshair {
        widgets.extend(crosshair_rows(settings));
    } else {
        let mut pool = options_row_pool(settings, state);
        for (i, id) in rows.iter().enumerate() {
            if let Some(at) = pool.iter().position(|widget| widget.id == *id) {
                let mut row = pool.swap_remove(at);
                row.rect.y = OPTIONS_ROW_TOP + i as f32 * OPTIONS_ROW_STEP;
                widgets.push(row);
            }
        }
    }
    if let Some(buffer) = &state.name_buffer {
        widgets.extend(rename_modal(buffer));
    }
    options_screen("options", widgets)
}

const OPTIONS_ROW_TOP: f32 = 56.0;
const OPTIONS_ROW_STEP: f32 = 22.0;

/// Every Options row outside the Crosshair page, at a placeholder height;
/// `options` picks the current page's rows (`OptionsTab::rows`,
/// `OptionsSubPage::rows`) and stacks them in that order.
fn options_row_pool(settings: &frame::GameSettings, state: &OptionsState) -> Vec<Widget> {
    let mut widgets = Vec::new();
    let next_resolution = state
        .display_resolutions
        .iter()
        .position(|value| *value == settings.resolution)
        .map_or(settings.resolution, |i| {
            state.display_resolutions[(i + 1) % state.display_resolutions.len()]
        });
    let previous_resolution = state
        .display_resolutions
        .iter()
        .position(|value| *value == settings.resolution)
        .map_or(settings.resolution, |i| {
            state.display_resolutions
                [(i + state.display_resolutions.len() - 1) % state.display_resolutions.len()]
        });
    widgets.extend([
        cycler(
            "options/resolution",
            238.0,
            56.0,
            "Resolution",
            &settings.resolution.to_string(),
            UiIntent::SetSetting {
                key: crate::SettingKey::Resolution,
                value: crate::SettingValue::Resolution(next_resolution),
            },
            Some(UiIntent::SetSetting {
                key: crate::SettingKey::Resolution,
                value: crate::SettingValue::Resolution(previous_resolution),
            }),
            "Choose the output resolution.",
        ),
        cycler(
            "options/fullscreen",
            238.0,
            78.0,
            "Full Screen",
            yes_no(settings.fullscreen),
            UiIntent::SetSetting {
                key: crate::SettingKey::Fullscreen,
                value: crate::SettingValue::Bool(!settings.fullscreen),
            },
            None,
            "Switch between a window and borderless full screen.",
        ),
        cycler(
            "options/render_scale",
            238.0,
            100.0,
            "Render Scale",
            &format!("{:.0}%", settings.render_scale * 100.0),
            UiIntent::SetSetting {
                key: crate::SettingKey::RenderScale,
                value: crate::SettingValue::Float(next_render_scale(settings.render_scale)),
            },
            Some(UiIntent::SetSetting {
                key: crate::SettingKey::RenderScale,
                value: crate::SettingValue::Float(previous_render_scale(settings.render_scale)),
            }),
            "Lower the 3D rendering resolution while keeping menus and HUD sharp.",
        ),
        cycler(
            "options/shadows",
            238.0,
            122.0,
            "Shadows",
            yes_no(settings.shadows),
            UiIntent::SetSetting {
                key: crate::SettingKey::Shadows,
                value: crate::SettingValue::Bool(!settings.shadows),
            },
            None,
            "Disable dynamic shadows for a substantial performance gain.",
        ),
        cycler(
            "options/depth_of_field",
            238.0,
            144.0,
            "Depth of Field",
            yes_no(settings.depth_of_field),
            UiIntent::SetSetting {
                key: crate::SettingKey::DepthOfField,
                value: crate::SettingValue::Bool(!settings.depth_of_field),
            },
            None,
            "Blur while aiming down sights. Off skips several full-screen passes.",
        ),
        cycler(
            "options/glow",
            238.0,
            166.0,
            "Glow",
            yes_no(settings.glow),
            UiIntent::SetSetting {
                key: crate::SettingKey::Glow,
                value: crate::SettingValue::Bool(!settings.glow),
            },
            None,
            "Bloom around bright light. Off skips the glow post-process.",
        ),
        cycler(
            "options/dynamic_lights",
            238.0,
            188.0,
            "Dynamic Lights",
            yes_no(settings.dynamic_lights),
            UiIntent::SetSetting {
                key: crate::SettingKey::DynamicLights,
                value: crate::SettingValue::Bool(!settings.dynamic_lights),
            },
            None,
            "Light from muzzle flashes and explosions. Off skips their extra lighting passes.",
        ),
        cycler(
            "options/model_detail",
            238.0,
            210.0,
            "Model Detail",
            settings.model_detail.label(),
            UiIntent::SetSetting {
                key: crate::SettingKey::ModelDetail,
                value: crate::SettingValue::ModelDetail(settings.model_detail.next()),
            },
            Some(UiIntent::SetSetting {
                key: crate::SettingKey::ModelDetail,
                value: crate::SettingValue::ModelDetail(settings.model_detail.previous()),
            }),
            "Switch models to simpler meshes at shorter distances.",
        ),
        cycler(
            "options/vsync",
            238.0,
            232.0,
            "VSync",
            yes_no(settings.vsync),
            UiIntent::SetSetting {
                key: crate::SettingKey::Vsync,
                value: crate::SettingValue::Bool(!settings.vsync),
            },
            None,
            "Synchronize presentation to the display refresh.",
        ),
        slider(
            "options/fov",
            238.0,
            254.0,
            "Field of View",
            settings.fov,
            frame::GameSettings::FOV_MIN,
            frame::GameSettings::FOV_MAX,
            1.0,
            crate::SettingKey::Fov,
            "Show more of your surroundings. Default: 65.",
        ),
    ]);
    widgets.push(slider(
        "options/volume",
        238.0,
        56.0,
        "Volume",
        settings.master_volume,
        0.0,
        1.0,
        0.05,
        crate::SettingKey::MasterVolume,
        "Master volume for game and menu audio.",
    ));
    widgets.push(text_edit(
        "options/player_name",
        238.0,
        56.0,
        "Player Name",
        state
            .name_buffer
            .as_deref()
            .unwrap_or(&settings.player_name),
        state.name_buffer.is_some(),
        ScreenCmd::Emit(UiIntent::BeginPlayerNameEdit),
        "Name used by the local player (16 characters maximum).",
    ));
    widgets.extend([
        slider(
            "options/sensitivity",
            238.0,
            56.0,
            "Sensitivity",
            settings.sensitivity,
            0.1,
            30.0,
            0.5,
            crate::SettingKey::Sensitivity,
            "Mouse look sensitivity.",
        ),
        cycler(
            "options/invert_mouse",
            238.0,
            78.0,
            "Look Inversion",
            yes_no(settings.invert_mouse),
            UiIntent::SetSetting {
                key: crate::SettingKey::InvertMouse,
                value: crate::SettingValue::Bool(!settings.invert_mouse),
            },
            None,
            "Invert vertical mouse look.",
        ),
        cycler(
            "options/raw_mouse",
            238.0,
            100.0,
            "Raw Mouse Input",
            yes_no(settings.raw_mouse),
            UiIntent::SetSetting {
                key: crate::SettingKey::RawMouse,
                value: crate::SettingValue::Bool(!settings.raw_mouse),
            },
            None,
            "Read the mouse directly (macOS). Removes click delay from window-snapping apps.",
        ),
        cycler(
            "options/ads_hold",
            238.0,
            122.0,
            "Aim Down Sight",
            if settings.ads_hold { "Hold" } else { "Toggle" },
            UiIntent::SetSetting {
                key: crate::SettingKey::AdsHold,
                value: crate::SettingValue::Bool(!settings.ads_hold),
            },
            None,
            "Hold: aim while the button is held. Toggle: press to aim, press again to stop.",
        ),
    ]);
    widgets.push(index_cycler(
        "options/menu_theme",
        0.0,
        "Menu Theme",
        settings.menu_theme,
        &frame::MENU_THEMES.map(|(label, _)| label),
        crate::SettingKey::MenuTheme,
        "The menu background's look. Future Warfare shows NX1's own menu art once it has loaded; the others tint the smoke.",
    ));
    for (id, label) in [
        ("options/movement", "Movement"),
        ("options/actions", "Actions"),
        ("options/look", "Look"),
        ("options/sandbox", "Sandbox"),
    ] {
        widgets.push(retail_button(id, 238.0, 0.0, label, Vec::new()));
    }
    for page in crate::options::OptionsSubPage::ALL {
        // Drawn like a value row so it lines up with its neighbours; the
        // intent is a no-op and `drive_options_navigation` opens the page.
        let stay = UiIntent::SelectOptionsTab(page.parent().as_u8());
        widgets.push(cycler(
            page.link_id(),
            238.0,
            0.0,
            page.label(),
            ">",
            stay.clone(),
            Some(stay),
            page.help(),
        ));
    }
    widgets.extend(extras_rows(settings));
    widgets.extend(controller_rows(settings));
    widgets
}

/// Rows beyond the retail game (Audio, Game and HUD pages and their
/// sub-pages). Row ids keep the `options/x_` prefix that navigation uses to
/// tell value rows from links; `options` sets their heights.
fn extras_rows(settings: &frame::GameSettings) -> Vec<Widget> {
    let viewmodel_fov = if settings.viewmodel_fov < frame::GameSettings::VIEWMODEL_FOV_MIN {
        "Match FOV".to_owned()
    } else {
        format!("{:.0}", settings.viewmodel_fov)
    };
    let next_vm_fov = if settings.viewmodel_fov < frame::GameSettings::VIEWMODEL_FOV_MIN {
        frame::GameSettings::VIEWMODEL_FOV_MIN
    } else if settings.viewmodel_fov >= frame::GameSettings::VIEWMODEL_FOV_MAX {
        0.0
    } else {
        settings.viewmodel_fov + 5.0
    };
    let previous_vm_fov = if settings.viewmodel_fov < frame::GameSettings::VIEWMODEL_FOV_MIN {
        frame::GameSettings::VIEWMODEL_FOV_MAX
    } else if settings.viewmodel_fov <= frame::GameSettings::VIEWMODEL_FOV_MIN {
        0.0
    } else {
        settings.viewmodel_fov - 5.0
    };
    let gun = |id: &str, y: f32, label: &str, axis: usize, key: crate::SettingKey, help: &str| {
        slider(
            id,
            238.0,
            y,
            label,
            settings.gun_offset[axis],
            -frame::GameSettings::GUN_OFFSET_MAX,
            frame::GameSettings::GUN_OFFSET_MAX,
            0.5,
            key,
            help,
        )
    };
    let mut rows = vec![
        cycler(
            "options/x_third_person",
            238.0,
            56.0,
            "Third Person",
            yes_no(settings.third_person),
            UiIntent::SetSetting {
                key: crate::SettingKey::ThirdPerson,
                value: crate::SettingValue::Bool(!settings.third_person),
            },
            None,
            "Over-the-shoulder camera. Also bound to the `thirdperson` console command.",
        ),
        cycler(
            "options/x_viewmodel_fov",
            238.0,
            78.0,
            "Viewmodel FOV",
            &viewmodel_fov,
            UiIntent::SetSetting {
                key: crate::SettingKey::ViewmodelFov,
                value: crate::SettingValue::Float(next_vm_fov),
            },
            Some(UiIntent::SetSetting {
                key: crate::SettingKey::ViewmodelFov,
                value: crate::SettingValue::Float(previous_vm_fov),
            }),
            "How wide the gun is drawn. Blends back to normal while aiming down sights.",
        ),
        gun(
            "options/x_gun_x",
            100.0,
            "Gun Forward",
            0,
            crate::SettingKey::GunX,
            "Move the gun toward or away from the camera.",
        ),
        gun(
            "options/x_gun_y",
            122.0,
            "Gun Right",
            1,
            crate::SettingKey::GunY,
            "Move the gun left or right.",
        ),
        gun(
            "options/x_gun_z",
            144.0,
            "Gun Up",
            2,
            crate::SettingKey::GunZ,
            "Move the gun up or down.",
        ),
        cycler(
            "options/x_hit_markers",
            238.0,
            166.0,
            "Hit Markers",
            yes_no(settings.hit_markers),
            UiIntent::SetSetting {
                key: crate::SettingKey::HitMarkers,
                value: crate::SettingValue::Bool(!settings.hit_markers),
            },
            None,
            "Show the X when your shots land.",
        ),
        index_cycler(
            "options/x_hit_sound",
            166.0 + 22.0,
            "Hit Sound",
            settings.hit_sound,
            &frame::HIT_SOUNDS.map(|(label, _)| label),
            crate::SettingKey::HitSound,
            "Sound played when your shots land.",
        ),
        index_cycler(
            "options/x_kill_sound",
            166.0 + 44.0,
            "Kill Sound",
            settings.kill_sound,
            &frame::KILL_SOUNDS.map(|(label, _)| label),
            crate::SettingKey::KillSound,
            "Sound played when you get a kill.",
        ),
        cycler(
            "options/x_damage_numbers",
            238.0,
            166.0 + 66.0,
            "Damage Numbers",
            yes_no(settings.damage_numbers),
            UiIntent::SetSetting {
                key: crate::SettingKey::DamageNumbers,
                value: crate::SettingValue::Bool(!settings.damage_numbers),
            },
            None,
            "Float the damage each hit dealt beside the crosshair.",
        ),
        slider(
            "options/x_hud_scale",
            238.0,
            254.0,
            "HUD Scale",
            settings.hud_scale,
            frame::GameSettings::HUD_SCALE_MIN,
            frame::GameSettings::HUD_SCALE_MAX,
            0.05,
            crate::SettingKey::HudScale,
            "Size of the in-game HUD. Each element shrinks toward its own corner.",
        ),
        cycler(
            "options/x_show_minimap",
            238.0,
            276.0,
            "Minimap",
            if settings.show_minimap {
                "Show"
            } else {
                "Hide"
            },
            UiIntent::SetSetting {
                key: crate::SettingKey::ShowMinimap,
                value: crate::SettingValue::Bool(!settings.show_minimap),
            },
            None,
            "Show or hide the minimap.",
        ),
        cycler(
            "options/x_show_killfeed",
            238.0,
            298.0,
            "Kill Feed",
            if settings.show_killfeed {
                "Show"
            } else {
                "Hide"
            },
            UiIntent::SetSetting {
                key: crate::SettingKey::ShowKillfeed,
                value: crate::SettingValue::Bool(!settings.show_killfeed),
            },
            None,
            "Show or hide the kill feed.",
        ),
        index_cycler(
            "options/x_zombies_hud",
            309.0,
            "Zombies HUD",
            settings.zombies_hud,
            &frame::ZOMBIES_HUDS.map(|(label, _)| label),
            crate::SettingKey::ZombiesHud,
            "Whose ammo, points and round marks Zombies has. A game that is not installed gives the map's own instead.",
        ),
        cycler(
            "options/x_zombies_hud_everywhere",
            238.0,
            309.0,
            "Zombies HUD in Multiplayer",
            if settings.zombies_hud_everywhere { "On" } else { "Off" },
            UiIntent::SetSetting {
                key: crate::SettingKey::ZombiesHudEverywhere,
                value: crate::SettingValue::Bool(!settings.zombies_hud_everywhere),
            },
            None,
            "The Zombies HUD's ammo and points in every other mode. Black Ops' while jmod's or the map's own is picked.",
        ),
        font_row(0, 320.0, &settings.ui_font, "Retail"),
        index_cycler(
            "options/x_font_size",
            331.0,
            "Menu Font Size",
            settings.ui_font_size,
            &frame::UI_FONT_SIZES.map(|p| format!("{p}%")).iter().map(String::as_str).collect::<Vec<_>>(),
            crate::SettingKey::UiFontSize,
            "How big menu text is in a picked font (Retail keeps its own size).",
        ),
        font_row(1, 342.0, &settings.font_hud, "Retail"),
        font_row(2, 364.0, &settings.font_scoreboard, "Same as HUD"),
        font_row(3, 386.0, &settings.font_popups, "Same as HUD"),
    ];
    let colors = frame::HUD_COLORS.map(|(label, _)| label);
    for (slot, (_, label, help)) in frame::HUD_COLOR_SLOTS.iter().enumerate() {
        rows.push(index_cycler(
            &format!("options/x_hud_color_{slot}"),
            408.0 + slot as f32 * 22.0,
            label,
            settings.hud_colors[slot],
            &colors,
            crate::SettingKey::HudColor(slot as u8),
            help,
        ));
    }
    for (slot, (label, help)) in frame::KILLFEED_COLOR_SLOTS.iter().enumerate() {
        rows.push(index_cycler(
            &format!("options/x_killfeed_color_{slot}"),
            496.0 + slot as f32 * 22.0,
            label,
            settings.killfeed_colors[slot],
            &colors,
            crate::SettingKey::KillfeedColor(slot as u8),
            help,
        ));
    }
    rows
}

/// The Controller page and its Look & Aim and Stick Deadzones sub-pages.
/// Row ids share the `options/p_` prefix; `options` sets their heights.
fn controller_rows(settings: &frame::GameSettings) -> Vec<Widget> {
    let flag = |id: &str, y: f32, label: &str, value: bool, key: crate::SettingKey, help: &str| {
        cycler(
            id,
            238.0,
            y,
            label,
            if value { "On" } else { "Off" },
            UiIntent::SetSetting {
                key,
                value: crate::SettingValue::Bool(!value),
            },
            None,
            help,
        )
    };
    let row = |i: usize| 56.0 + i as f32 * 22.0;
    vec![
        index_cycler(
            "options/p_layout",
            row(0),
            "Button Layout",
            settings.pad_layout,
            &frame::PAD_BUTTON_LAYOUTS,
            crate::SettingKey::PadLayout,
            "Tactical: crouch on the right stick, melee on B. Lefty: triggers and bumpers swap. Bumper Jumper: jump on LB, tactical on A.",
        ),
        index_cycler(
            "options/p_sticks",
            row(1),
            "Stick Layout",
            settings.pad_stick_layout,
            &frame::PAD_STICK_LAYOUTS,
            crate::SettingKey::PadStickLayout,
            "Southpaw swaps the sticks. Legacy moves forward on the left stick and strafes on the right.",
        ),
        {
            // The console's 1-10 steps; Custom when the slider below sits
            // between them.
            let count = frame::PAD_SENSITIVITY_PRESETS.len();
            let preset = frame::pad_sensitivity_preset(settings.pad_sensitivity);
            let (next, previous) = match preset {
                Some(index) => ((index + 1) % count, (index + count - 1) % count),
                None => {
                    let above = frame::PAD_SENSITIVITY_PRESETS
                        .iter()
                        .position(|(_, value)| *value > settings.pad_sensitivity)
                        .unwrap_or(0);
                    (above, (above + count - 1) % count)
                }
            };
            cycler(
                "options/p_sensitivity_preset",
                238.0,
                row(2),
                "Look Sensitivity",
                preset.map_or("Custom", |index| frame::PAD_SENSITIVITY_PRESETS[index].0),
                UiIntent::SetSetting {
                    key: crate::SettingKey::PadSensitivityPreset,
                    value: crate::SettingValue::Float(next as f32),
                },
                Some(UiIntent::SetSetting {
                    key: crate::SettingKey::PadSensitivityPreset,
                    value: crate::SettingValue::Float(previous as f32),
                }),
                "The console's 1 to 10 steps, with the same turn speeds.",
            )
        },
        slider(
            "options/p_sensitivity",
            238.0,
            row(3),
            "Fine Sensitivity",
            settings.pad_sensitivity,
            frame::GameSettings::PAD_SENSITIVITY_MIN,
            frame::GameSettings::PAD_SENSITIVITY_MAX,
            0.05,
            crate::SettingKey::PadSensitivity,
            "How fast the look stick turns you, between and past the console steps.",
        ),
        slider(
            "options/p_ads_sensitivity",
            238.0,
            row(4),
            "Aim Sensitivity",
            settings.pad_ads_sensitivity,
            frame::GameSettings::PAD_ADS_SENSITIVITY_MIN,
            frame::GameSettings::PAD_ADS_SENSITIVITY_MAX,
            0.05,
            crate::SettingKey::PadAdsSensitivity,
            "Look speed while aiming down the sight, against Look Sensitivity.",
        ),
        flag(
            "options/p_invert",
            row(5),
            "Look Inversion",
            settings.pad_invert,
            crate::SettingKey::PadInvert,
            "Push the look stick up to look down.",
        ),
        index_cycler(
            "options/p_curve",
            row(6),
            "Response Curve",
            settings.pad_curve,
            &frame::PAD_CURVES,
            crate::SettingKey::PadCurve,
            "Standard is fine near the centre and fast at the edge. Linear turns in step with the stick. Dynamic is quick off the centre.",
        ),
        flag(
            "options/p_acceleration",
            row(7),
            "Look Acceleration",
            settings.pad_acceleration,
            crate::SettingKey::PadAcceleration,
            "Build up to full turn speed instead of jumping straight to it.",
        ),
        index_cycler(
            "options/p_aim_assist",
            row(8),
            "Aim Assist",
            settings.pad_aim_assist,
            &frame::PAD_AIM_ASSIST,
            crate::SettingKey::PadAimAssist,
            "Slows the stick over visible enemies and follows them. Full also pulls onto one as you aim down the sight. Controller only.",
        ),
        index_cycler(
            "options/p_aim_strength",
            row(8),
            "Aim Assist Strength",
            settings.pad_aim_strength,
            &frame::PAD_AIM_ASSIST_STRENGTH,
            crate::SettingKey::PadAimStrength,
            "How hard aim assist slows, follows and pulls. High is the original strength; Off turns it off.",
        ),
        flag(
            "options/p_vibration",
            row(9),
            "Vibration",
            settings.pad_vibration,
            crate::SettingKey::PadVibration,
            "Rumble the controller on shots, hits and explosions.",
        ),
        slider(
            "options/p_deadzone_left",
            238.0,
            row(10),
            "Left Stick Deadzone",
            settings.pad_deadzone_left,
            0.0,
            frame::GameSettings::PAD_DEADZONE_MAX,
            0.01,
            crate::SettingKey::PadDeadzoneLeft,
            "Raise it if you drift while not touching the stick.",
        ),
        slider(
            "options/p_deadzone_right",
            238.0,
            row(11),
            "Right Stick Deadzone",
            settings.pad_deadzone_right,
            0.0,
            frame::GameSettings::PAD_DEADZONE_MAX,
            0.01,
            crate::SettingKey::PadDeadzoneRight,
            "Raise it if the view creeps while not touching the stick.",
        ),
        index_cycler(
            "options/p_hud_style",
            row(12),
            "Controller HUD Style",
            settings.hud_style,
            &frame::HUD_STYLES,
            crate::SettingKey::HudStyle,
            "Auto shows controller buttons while a controller is in hand. PC always shows keys. Xbox 360 and PS3 show that console's buttons and pull the HUD in from the screen edges like the console.",
        ),
    ]
}

/// The CROSSHAIR tab: presets, the individual knobs and a live preview.
fn crosshair_rows(settings: &frame::GameSettings) -> Vec<Widget> {
    let crosshair = settings.crosshair;
    let preset = frame::CROSSHAIR_PRESETS
        .iter()
        .position(|(_, preset)| *preset == crosshair);
    let preset_labels: Vec<&str> = frame::CROSSHAIR_PRESETS
        .iter()
        .map(|(label, _)| *label)
        .collect();
    let preset_row = {
        let count = preset_labels.len();
        let current = preset.unwrap_or(count - 1);
        cycler(
            "options/c_preset",
            238.0,
            56.0,
            "Preset",
            preset.map_or("Custom", |index| preset_labels[index]),
            UiIntent::SetSetting {
                key: crate::SettingKey::CrosshairPreset,
                value: crate::SettingValue::Float(((current + 1) % count) as f32),
            },
            Some(UiIntent::SetSetting {
                key: crate::SettingKey::CrosshairPreset,
                value: crate::SettingValue::Float(((current + count - 1) % count) as f32),
            }),
            "Start from a ready-made crosshair, then tweak it below.",
        )
    };
    let flag = |id: &str, y: f32, label: &str, value: bool, key: crate::SettingKey, help: &str| {
        cycler(
            id,
            238.0,
            y,
            label,
            yes_no(value),
            UiIntent::SetSetting {
                key,
                value: crate::SettingValue::Bool(!value),
            },
            None,
            help,
        )
    };
    let mut rows = vec![
        preset_row,
        index_cycler(
            "options/c_style",
            78.0,
            "Style",
            crosshair.style,
            &frame::CROSSHAIR_STYLES,
            crate::SettingKey::CrosshairStyle,
            "Retail keeps each weapon's own reticle.",
        ),
        index_cycler(
            "options/c_color",
            100.0,
            "Color",
            crosshair.color,
            &frame::CROSSHAIR_COLORS.map(|(label, _)| label),
            crate::SettingKey::CrosshairColor,
            "Crosshair colour.",
        ),
        slider(
            "options/c_size",
            238.0,
            122.0,
            "Size",
            crosshair.size,
            1.0,
            frame::Crosshair::SIZE_MAX,
            0.5,
            crate::SettingKey::CrosshairSize,
            "Line length (or dot size).",
        ),
        slider(
            "options/c_thickness",
            238.0,
            144.0,
            "Thickness",
            crosshair.thickness,
            0.5,
            frame::Crosshair::THICKNESS_MAX,
            0.5,
            crate::SettingKey::CrosshairThickness,
            "Line thickness.",
        ),
        slider(
            "options/c_gap",
            238.0,
            166.0,
            "Gap",
            crosshair.gap,
            0.0,
            frame::Crosshair::GAP_MAX,
            0.5,
            crate::SettingKey::CrosshairGap,
            "Space between the centre and the lines.",
        ),
        flag(
            "options/c_outline",
            188.0,
            "Outline",
            crosshair.outline,
            crate::SettingKey::CrosshairOutline,
            "Dark edge so the crosshair reads on bright walls.",
        ),
        flag(
            "options/c_dynamic",
            210.0,
            "Dynamic Spread",
            crosshair.dynamic,
            crate::SettingKey::CrosshairDynamic,
            "Open the gap as your weapon spread grows, like the retail reticle.",
        ),
    ];
    // Live preview, drawn 2x on a dark swatch beside the rows.
    let (cx, cy, zoom) = (556.0, 300.0, 2.0);
    rows.push(tinted_panel(
        "options/c_preview_bg",
        cx - 56.0,
        cy - 56.0,
        112.0,
        112.0,
        [0.08, 0.1, 0.12, 0.85],
    ));
    if crosshair.is_retail() {
        rows.push(label(
            "options/c_preview_retail",
            cx - 52.0,
            cy - 6.0,
            104.0,
            12.0,
            0.25,
            "weapon reticle",
        ));
    } else {
        let [r, g, b] = crosshair.rgb();
        for (index, ([x, y, w, h], outline)) in crosshair.rects(0.0).into_iter().enumerate() {
            let color = if outline {
                [0.0, 0.0, 0.0, 0.9]
            } else {
                [r, g, b, 1.0]
            };
            rows.push(tinted_panel(
                &format!("options/c_preview/{index}"),
                cx + x * zoom,
                cy + y * zoom,
                w * zoom,
                h * zoom,
                color,
            ));
        }
    }
    rows
}

fn font_key(slot: usize) -> crate::SettingKey {
    match slot {
        0 => crate::SettingKey::UiFont,
        1 => crate::SettingKey::FontHud,
        2 => crate::SettingKey::FontScoreboard,
        _ => crate::SettingKey::FontPopups,
    }
}

/// A Fonts sub-page row naming a slot's current font; Enter opens the picker.
fn font_row(slot: usize, y: f32, path: &str, empty: &str) -> Widget {
    let (id, _) = crate::options::FONT_SLOTS[slot];
    let label = if path.is_empty() {
        empty.to_owned()
    } else {
        crate::font_label(path)
    };
    let keep = UiIntent::SetSetting {
        key: font_key(slot),
        value: crate::SettingValue::Text(path.to_owned()),
    };
    let row_label = ["Menu Font", "HUD Font", "Scoreboard Font", "Popup Font"][slot];
    cycler(
        &format!("options/x_font_{id}"),
        238.0,
        y,
        row_label,
        &format!("{label}  >"),
        keep.clone(),
        Some(keep),
        "Press Enter to browse fonts. Menus preview each pick live.",
    )
}

/// The font picker: group tabs, a page of fonts and paging buttons.
fn font_picker(settings: &frame::GameSettings, state: &OptionsState) -> Vec<Widget> {
    let slot = state.font_slot.min(crate::options::FONT_SLOTS.len() - 1);
    let current = match slot {
        0 => &settings.ui_font,
        1 => &settings.font_hud,
        2 => &settings.font_scoreboard,
        _ => &settings.font_popups,
    };
    let empty = if slot >= 2 { "Same as HUD" } else { "Retail" };
    let mut widgets = vec![
        retail_title(
            "options/fp_title",
            238.0,
            28.0,
            280.0,
            crate::options::FONT_SLOTS[slot].1,
        ),
        label(
            "options/fp_current",
            238.0,
            50.0,
            380.0,
            16.0,
            0.25,
            &format!(
                "CURRENT: {}",
                if current.is_empty() {
                    empty.to_owned()
                } else {
                    crate::font_label(current)
                }
            ),
        ),
    ];
    for (index, group) in crate::FONT_GROUPS.iter().enumerate() {
        let marked = if index == state.font_group {
            format!("[{group}]")
        } else {
            (*group).to_owned()
        };
        let mut tab = retail_button(
            &format!("options/fp_group/{index}"),
            238.0 + index as f32 * 120.0,
            68.0,
            &marked,
            Vec::new(),
        );
        tab.rect.w = 116.0;
        tab.style.text_align_mode = 4;
        tab.style.text_align_x = 0.0;
        tab.style.text_scale = 0.28;
        widgets.push(tab);
    }
    let mut choices = vec![(empty.to_owned(), String::new())];
    let game_fonts = crate::font_choice::game_font_choices(slot);
    choices.extend(game_fonts.iter().flatten().cloned());
    choices.extend(state.font_choices.iter().cloned());
    let page = crate::options::FONT_PAGE;
    let pages = choices.len().div_ceil(page).max(1);
    let start = (state.font_page % pages) * page;
    for (row, (index, (name, path))) in choices
        .iter()
        .enumerate()
        .skip(start)
        .take(page)
        .enumerate()
    {
        let chosen = path == current;
        let mut choice = retail_button(
            &format!("options/fp_choice/{index}"),
            238.0 + (row % 2) as f32 * 176.0,
            94.0 + (row / 2) as f32 * 20.0,
            &if chosen {
                format!("> {name}")
            } else {
                name.clone()
            },
            vec![ScreenCmd::Emit(UiIntent::SetSetting {
                key: font_key(slot),
                value: crate::SettingValue::Text(path.clone()),
            })],
        );
        choice.rect.w = 170.0;
        choice.style.text_align_mode = 4;
        choice.style.text_align_x = 0.0;
        choice.style.text_scale = 0.28;
        widgets.push(choice);
    }
    if game_fonts.is_none() {
        widgets.push(label(
            "options/fp_game_fonts",
            238.0,
            232.0,
            340.0,
            12.0,
            0.2,
            "READING COD4 / WAW / MW2 / MW3 / BO1 / BO2 / NX1 FONTS... PAGE TO REFRESH",
        ));
    }
    if state.font_choices.is_empty()
        && state.font_group == 1
        && game_fonts.as_ref().is_none_or(Vec::is_empty)
    {
        widgets.push(label(
            "options/fp_scanning",
            238.0,
            116.0,
            340.0,
            16.0,
            0.25,
            "SCANNING GAME FOLDERS... REOPEN GAMES IN A MOMENT",
        ));
    }
    for (index, (id, text)) in [
        ("options/fp_prev", "< PREV".to_owned()),
        ("options/fp_next", "NEXT >".to_owned()),
        ("options/fp_back", "BACK".to_owned()),
    ]
    .into_iter()
    .enumerate()
    {
        let mut button = retail_button(id, 238.0 + index as f32 * 118.0, 244.0, &text, Vec::new());
        button.rect.w = 112.0;
        button.style.text_align_mode = 4;
        button.style.text_align_x = 0.0;
        button.style.text_scale = 0.26;
        widgets.push(button);
    }
    widgets.push(label(
        "options/fp_page",
        238.0,
        266.0,
        200.0,
        14.0,
        0.22,
        &format!("PAGE {} OF {pages}", state.font_page % pages + 1),
    ));
    widgets
}

/// A cycler over a fixed list of labels, storing the index as a float.
fn index_cycler(
    id: &str,
    y: f32,
    label: &str,
    current: u8,
    labels: &[&str],
    key: crate::SettingKey,
    help: &str,
) -> Widget {
    let count = labels.len();
    let current = usize::from(current).min(count - 1);
    cycler(
        id,
        238.0,
        y,
        label,
        labels[current],
        UiIntent::SetSetting {
            key,
            value: crate::SettingValue::Float(((current + 1) % count) as f32),
        },
        Some(UiIntent::SetSetting {
            key,
            value: crate::SettingValue::Float(((current + count - 1) % count) as f32),
        }),
        help,
    )
}

const RENDER_SCALES: [f32; 7] = [0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

fn next_render_scale(current: f32) -> f32 {
    RENDER_SCALES
        .iter()
        .copied()
        .find(|scale| *scale > current + 0.001)
        .unwrap_or(RENDER_SCALES[0])
}

fn previous_render_scale(current: f32) -> f32 {
    RENDER_SCALES
        .iter()
        .rev()
        .copied()
        .find(|scale| *scale < current - 0.001)
        .unwrap_or(*RENDER_SCALES.last().expect("render scales are not empty"))
}

fn resolution_picker(settings: &frame::GameSettings, state: &OptionsState) -> Vec<Widget> {
    let mut widgets = vec![
        retail_title(
            "options/resolution_title",
            238.0,
            28.0,
            280.0,
            "CHOOSE OPTION",
        ),
        label(
            "options/resolution_current",
            238.0,
            52.0,
            280.0,
            18.0,
            0.25,
            &format!("CURRENT RESOLUTION: {}", settings.resolution),
        ),
    ];
    const COLS: usize = 2;
    for (index, resolution) in state.display_resolutions.iter().copied().enumerate() {
        let col = index % COLS;
        let row = index / COLS;
        let mut choice = retail_button(
            &format!("options/resolution_choice/{index}"),
            238.0 + col as f32 * 132.0,
            78.0 + row as f32 * 20.0,
            &resolution.to_string(),
            vec![ScreenCmd::Emit(UiIntent::SetSetting {
                key: crate::SettingKey::Resolution,
                value: crate::SettingValue::Resolution(resolution),
            })],
        );
        choice.rect.w = 124.0;
        choice.style.text_align_mode = 4;
        choice.style.text_align_x = 0.0;
        choice.style.text_scale = 0.32;
        widgets.push(choice);
    }
    if state.display_resolutions.is_empty() {
        widgets.push(label(
            "options/resolution_gap",
            238.0,
            78.0,
            280.0,
            34.0,
            0.25,
            "NO DISPLAY MODES REPORTED BY THE WINDOW BACKEND",
        ));
    }
    let mut cancel = retail_button(
        "options/resolution_cancel",
        238.0,
        86.0 + state.display_resolutions.len().div_ceil(COLS).max(2) as f32 * 20.0,
        "CANCEL",
        Vec::new(),
    );
    cancel.rect.w = 260.0;
    widgets.push(cancel);
    widgets
}

fn options_bind_rows(host: Host<'_>, group: OptionsControlGroup) -> Vec<Widget> {
    let fallback = BindingView::default();
    let bindings = host.bindings.unwrap_or(&fallback);
    let rows = match group {
        OptionsControlGroup::Movement => MOVEMENT_BINDS,
        OptionsControlGroup::Actions => ACTION_BINDS,
        OptionsControlGroup::Look => LOOK_BINDS,
        OptionsControlGroup::Sandbox => SANDBOX_BINDS,
    };
    let mut widgets = Vec::new();
    widgets.push(retail_title(
        "options/binds/title",
        228.0,
        28.0,
        260.0,
        group.title(),
    ));
    for (i, (command_id, label)) in rows.iter().enumerate() {
        let listening = bindings.listening == Some(*command_id);
        let chord = if listening {
            "PRESS A KEY"
        } else {
            bindings.chord(*command_id)
        };
        widgets.push(bind_control(
            &format!("options/binds/{command_id}"),
            228.0,
            56.0 + i as f32 * 20.0,
            label,
            *command_id,
            chord,
            listening,
        ));
    }
    widgets.push(label(
        "options/binds/help",
        228.0,
        432.0,
        400.0,
        18.0,
        0.22,
        "ENTER or CLICK, then a key, mouse button or wheel to add it. Two per action. BACKSPACE clears.",
    ));
    widgets
}

fn options_screen(id: &str, widgets: Vec<Widget>) -> Screen {
    Screen {
        id: id.into(),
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

fn options_background(prefix: &str) -> Vec<Widget> {
    let mut widgets = retail_lobby_background(prefix);
    widgets.extend([
        retail_title(
            &format!("{prefix}/options_title"),
            64.0,
            28.0,
            148.0,
            "OPTIONS",
        ),
        label(
            &format!("{prefix}/back"),
            96.0,
            432.0,
            160.0,
            20.0,
            0.3,
            "BACK · ESC",
        ),
        label(
            &format!("{prefix}/context_help"),
            56.0,
            // Below the eight tabs and their divider (y 230).
            240.0,
            150.0,
            72.0,
            0.22,
            " ",
        ),
        right_label(
            &format!("{prefix}/version"),
            500.0,
            456.0,
            128.0,
            14.0,
            0.18,
            crate::VERSION_LABEL,
        ),
    ]);
    widgets
}

fn options_tabs(selected: OptionsTab) -> Vec<Widget> {
    let mut widgets = Vec::new();
    for (i, tab) in OptionsTab::ALL.into_iter().enumerate() {
        let mut row = retail_button(
            &format!("options/tab/{}", tab.as_u8()),
            -64.0,
            54.0 + i as f32 * 22.0,
            tab.label(),
            vec![ScreenCmd::Emit(UiIntent::SelectOptionsTab(tab.as_u8()))],
        );
        row.rect.w = 276.0;
        row.style.text_align_x = 0.0;
        if tab == selected {
            row.style.fore_color = [1.0, 1.0, 1.0, 1.0];
        }
        widgets.push(row);
    }
    widgets.push(tinted_panel(
        "options/tab_divider",
        64.0,
        54.0 + OptionsTab::ALL.len() as f32 * 22.0,
        148.0,
        1.0,
        [1.0, 1.0, 1.0, 0.2],
    ));
    widgets
}

fn yes_no(value: bool) -> &'static str {
    if value { "Yes" } else { "No" }
}

fn cycler(
    id: &str,
    x: f32,
    y: f32,
    label: &str,
    value: &str,
    next: UiIntent,
    previous: Option<UiIntent>,
    help: &str,
) -> Widget {
    let previous = previous.unwrap_or_else(|| next.clone());
    let mut widget = button(
        id,
        x,
        y,
        250.0,
        20.0,
        " ",
        vec![ScreenCmd::Emit(next.clone())],
    );
    widget.content = Content::Cycler {
        label: label.to_owned(),
        value: value.to_owned(),
        previous,
        next,
    };
    widget.help = Some(help.to_owned());
    widget
}

fn slider(
    id: &str,
    x: f32,
    y: f32,
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    key: crate::SettingKey,
    help: &str,
) -> Widget {
    let mut widget = button(id, x, y, 250.0, 20.0, " ", Vec::new());
    widget.content = Content::Slider {
        label: label.to_owned(),
        value,
        min,
        max,
        step,
        key,
    };
    widget.help = Some(help.to_owned());
    widget
}

fn text_edit(
    id: &str,
    x: f32,
    y: f32,
    label: &str,
    buffer: &str,
    editing: bool,
    command: ScreenCmd,
    help: &str,
) -> Widget {
    let mut widget = button(id, x, y, 250.0, 20.0, " ", vec![command]);
    widget.content = Content::TextEdit {
        label: label.to_owned(),
        buffer: buffer.to_owned(),
        cursor: buffer.chars().count(),
        editing,
    };
    widget.help = Some(help.to_owned());
    widget
}

fn bind_control(
    id: &str,
    x: f32,
    y: f32,
    label: &str,
    command_id: u32,
    chord: &str,
    listening: bool,
) -> Widget {
    let mut widget = button(
        id,
        x,
        y,
        350.0,
        18.0,
        " ",
        vec![ScreenCmd::Emit(UiIntent::BeginBinding { id: command_id })],
    );
    widget.content = Content::Bind {
        label: label.to_owned(),
        command_id,
        chord: chord.to_owned(),
        listening,
    };
    widget
}

fn rename_modal(buffer: &str) -> Vec<Widget> {
    vec![
        tinted_panel(
            "options/name_modal",
            198.0,
            136.0,
            284.0,
            112.0,
            [0.32, 0.32, 0.32, 0.96],
        ),
        retail_title("options/name_title", 214.0, 144.0, 248.0, "PLAYER NAME"),
        text_edit(
            "options/name_buffer",
            210.0,
            176.0,
            "",
            buffer,
            true,
            ScreenCmd::Emit(UiIntent::CommitPlayerNameEdit(buffer.to_owned())),
            "Type a name; ENTER accepts and ESC cancels.",
        ),
    ]
}

#[derive(Clone, Copy, Default)]
struct CacTables<'a> {
    loadout: Option<&'a ClassLoadoutCatalog>,
    stats: Option<&'a assets::CapturedStringTable>,
    perks: Option<&'a assets::CapturedStringTable>,
    loc: Option<&'a assets::LocalizeCatalog>,
}

impl<'a> CacTables<'a> {
    fn from_host(host: Host<'a>) -> Self {
        let menus = host.menus;
        Self {
            loadout: host.loadout,
            stats: menus.and_then(|c| c.string_table("mp/statsTable.csv")),
            perks: menus.and_then(|c| c.string_table("mp/perkTable.csv")),
            loc: host.loc,
        }
    }

    fn text(&self, key: &str) -> Option<String> {
        let key = key.strip_prefix('@')?;
        if key.is_empty() {
            return None;
        }
        // jmod's killstreaks read as MW2 names them (MW3's strings would
        // call the Pave Low "Defensive Helicopter").
        if let Some(name) = key.strip_prefix("jmod_ks:") {
            return Some(
                match gamemode_iw4::killstreaks::Killstreak::from_name(name) {
                    Some(streak) => streak.title(sim::streak_set()).to_owned(),
                    None => "None".to_owned(),
                },
            );
        }
        if let Some(name) = key.strip_prefix("jmod_ks_desc:") {
            return Some(
                match gamemode_iw4::killstreaks::Killstreak::from_name(name) {
                    Some(streak) => streak.description().to_owned(),
                    None => {
                        "Empty slot. A class with no picks runs the default streaks.".to_owned()
                    }
                },
            );
        }
        if key == "jmod_primary_camo" {
            return Some("PRIMARY CAMO".to_owned());
        }
        if key == "jmod_secondary_camo" {
            return Some("SECONDARY CAMO".to_owned());
        }
        if let Some(camo) = key.strip_prefix("jmod_camo:") {
            return Some(
                assets::camo_by_reference(camo).map_or("None", |(_, camo)| camo.title).to_owned(),
            );
        }
        if key == "jmod_killstreaks" {
            return Some("KILLSTREAKS".to_owned());
        }
        if key == "jmod_wildcard" {
            return Some("WILDCARD".to_owned());
        }
        if key == "jmod_second_primary" {
            return Some("SECOND PRIMARY".to_owned());
        }
        if let Some(perk) = key.strip_prefix("jmod_codol_perk:") {
            return assets::codol_perk(perk).map(|perk| perk.name.to_owned());
        }
        if let Some(perk) = key.strip_prefix("jmod_codol_perk_desc:") {
            if !diag::edition::is_cod_online()
                && let Some(desc) = assets::mw2_wildcard_desc(perk)
            {
                return Some(desc.to_owned());
            }
            return assets::codol_perk(perk).map(|perk| perk.desc.to_owned());
        }
        if let Some(gun) = key.strip_prefix("jmod_codol_gun:") {
            return assets::codol_gun_caption(gun).map(str::to_owned);
        }
        // CoD Online names its gun parts in text jmod does not read.
        if let Some(item) = key.strip_prefix("jmod_codol_part:") {
            return Some(assets::codol_part_caption(item));
        }
        // NX1's perk names are the classes' in Future Warfare only.
        assets::nx1_perk_text(key)
            .filter(|_| diag::edition::is_future_warfare())
            .map(str::to_owned)
            .or_else(|| self.loc?.text(key).map(str::to_owned))
    }

    fn weapon(&self, weapon: &str) -> Option<assets::CacWeaponPreview> {
        self.loadout
            .and_then(|catalog| catalog.previews.get(weapon))
            .cloned()
            .or_else(|| assets::weapon_preview(self.stats?, weapon))
    }

    fn perk(&self, reference: &str) -> Option<assets::CacPerkRow> {
        let camo = assets::camo_by_reference(reference);
        if camo.is_some() || reference == assets::NO_CAMO {
            return Some(assets::CacPerkRow {
                reference: reference.to_owned(),
                name_key: format!("@jmod_camo:{reference}"),
                image: camo.map_or("", |(_, camo)| camo.image).to_owned(),
                desc_key: String::new(),
                slot: assets::CacPerkSlot::Perk1,
            });
        }
        // jmod's killstreaks: MW2's names, descriptions and icons.
        if !diag::edition::is_future_warfare()
            && (reference == crate::class_setup::NO_STREAK
                || gamemode_iw4::killstreaks::Killstreak::from_name(reference).is_some())
        {
            let streak = gamemode_iw4::killstreaks::Killstreak::from_name(reference);
            return Some(assets::CacPerkRow {
                reference: reference.to_owned(),
                name_key: format!("@jmod_ks:{reference}"),
                image: streak.map_or("specialty_ks_null", |s| s.icon()).to_owned(),
                desc_key: format!("@jmod_ks_desc:{reference}"),
                slot: assets::CacPerkSlot::Perk1,
            });
        }
        if (diag::edition::is_cod_online() || reference.starts_with("wildcard_"))
            && let Some(row) = assets::codol_perk_row(reference)
        {
            return Some(row);
        }
        if let Some(row) = assets::nx1_perk_row(reference) {
            return Some(row);
        }
        let rows = assets::perk_rows(self.perks?);
        assets::perk_row(&rows, reference).cloned()
    }

    fn weapon_caption(&self, weapon: &str) -> String {
        if let Some((name, _)) = crate::class_setup::codol_offhand_name(weapon) {
            return name.to_owned();
        }
        if let Some(key) = assets::FamilyKey::parse(weapon)
            && let Some((_, name)) = assets::SPECIAL_BOMBS.iter().find(|(bomb, _)| *bomb == key.base)
        {
            return (*name).to_owned();
        }
        self.weapon(weapon)
            .and_then(|row| self.text(&row.name_key))
            .unwrap_or_else(|| pretty_weapon_name(weapon))
    }

    fn perk_caption(&self, reference: &str) -> String {
        self.perk(reference)
            .and_then(|row| self.text(&row.name_key))
            .unwrap_or_else(|| pretty_weapon_name(reference))
    }

    fn row_caption(&self, row: ClassEditRow, value: &str) -> String {
        if row.killstreak_index().is_some() {
            return self.streak_caption(value);
        }
        if row.is_named() {
            self.perk_caption(value)
        } else {
            self.weapon_caption(value)
        }
    }

    fn weapon_icon(&self, weapon: &str) -> String {
        self.weapon(weapon)
            .map(|row| row.image)
            .filter(|image| !image.is_empty())
            .map(|image| crate::class_icons::cac_icon_stem(weapon, &image))
            .or_else(|| crate::class_icons::cac_fallback_image(weapon))
            // An attachment with no picture at all shows its gun's.
            .or_else(|| {
                let (gun, _) = weapon.split_once('+')?;
                Some(self.weapon_icon(gun)).filter(|stem| !stem.is_empty())
            })
            .unwrap_or_default()
    }

    fn perk_icon(&self, reference: &str) -> String {
        self.perk(reference)
            .map(|row| row.image)
            .filter(|image| !image.is_empty())
            .map(|image| cac_material_iwd_stem(&image).to_owned())
            .unwrap_or_default()
    }

    fn folder_caption(&self, folder: crate::class_setup::ClassPickerFolder) -> String {
        match folder.category {
            Some(category) => self.category_caption(category),
            None => crate::class_setup::game_title(folder.namespace).to_owned(),
        }
    }

    fn category_caption(&self, category: assets::CacAuthoredCategory) -> String {
        category
            .loc_key()
            .and_then(|key| self.text(key))
            .unwrap_or_else(|| category.menu_label().to_owned())
    }

    /// A killstreak's name with the kills it takes, e.g. "UAV (3 kills)".
    fn streak_caption(&self, reference: &str) -> String {
        let name = self.perk_caption(reference);
        match crate::class_setup::streak_kills(reference) {
            Some(kills) => format!("{name} ({kills} kills)"),
            None => name,
        }
    }

    fn edit_row_caption(&self, row: ClassEditRow) -> String {
        // Three rows all reading "Killstreak Rewards" is hard to follow.
        if let Some(index) = row.killstreak_index() {
            return format!("KILLSTREAK {}", index + 1);
        }
        // CoD Online's names for MW2's Equipment and Special Grenade.
        if diag::edition::is_cod_online()
            && matches!(row, ClassEditRow::Lethal | ClassEditRow::Tactical)
        {
            return row.label().to_ascii_uppercase();
        }
        self.text(row.loc_key())
            .unwrap_or_else(|| row.label().to_ascii_uppercase())
    }
}

pub fn class_setup(host: Host<'_>) -> Screen {
    let fallback_scratch;
    let scratch = match host.classes {
        Some(scratch) => scratch,
        None => {
            fallback_scratch = ClassSetupScratch::default();
            &fallback_scratch
        }
    };
    let fallback_catalog;
    let catalog = match host.loadout {
        Some(catalog) => catalog,
        None => {
            fallback_catalog = ClassLoadoutCatalog::default();
            &fallback_catalog
        }
    };
    let mut screen = class_setup_from(scratch, catalog, CacTables::from_host(host));
    if !diag::edition::is_future_warfare() {
        return screen;
    }
    screen.widgets.push(label(
        "class_setup/loadout_note",
        220.0,
        30.0,
        420.0,
        22.0,
        0.23,
        if catalog
            .primary
            .iter()
            .any(|offer| offer.key.starts_with("nx1:"))
        {
            "NX1 WEAPONS / MW2 EQUIPMENT"
        } else {
            "TEMPORARY MW2 LOADOUTS"
        },
    ));
    screen
}

pub(crate) fn class_slot_index_from_id(id: &str) -> Option<usize> {
    id.strip_prefix("class_setup/slot/")?.parse().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacRevealGroup {
    Slot,

    Pick,
    Attachment,
}

pub(crate) fn cac_reveal_target(id: &str) -> Option<(CacRevealGroup, usize)> {
    for (prefix, group) in [
        ("class_setup/slot/preview/", CacRevealGroup::Slot),
        ("class_setup/pick/preview/", CacRevealGroup::Pick),
        (
            "class_setup/attachment/preview/",
            CacRevealGroup::Attachment,
        ),
    ] {
        if let Some(rest) = id.strip_prefix(prefix) {
            return Some((group, rest.split('/').next()?.parse().ok()?));
        }
    }
    None
}

pub(crate) fn class_pick_index_from_id(id: &str) -> Option<usize> {
    let rest = id.strip_prefix("class_setup/pick/")?;
    if rest.contains('/') {
        return None;
    }
    rest.parse().ok()
}

const LIST_X: f32 = -107.0;
const LIST_W: f32 = 280.0;
const LIST_H: f32 = 20.0;
const LIST_TOP: f32 = 56.0;
const LIST_STEP: f32 = 20.0;
const LIST_SCALE: f32 = 0.375;

fn list_row(id: &str, index: usize, caption: &str, on_activate: Vec<ScreenCmd>) -> Widget {
    let mut row = button(
        id,
        LIST_X,
        LIST_TOP + index as f32 * LIST_STEP,
        LIST_W,
        LIST_H,
        caption,
        on_activate,
    );
    row.style.text_scale = LIST_SCALE;
    row.style.font_enum = 3;
    row.style.text_align_mode = 6;
    row.style.text_align_x = -2.0;
    row.style.background = "menu_button_selection_bar".into();
    // As on the main menu's rows: the bar's slash ends a little past the
    // caption.
    row.style.selection_overhang = 58.0;
    row.focus_order = Some(index as u32);
    row
}

/// The Edit Camo right of a gun's row, clear of the row's selection bar.
fn edit_camo_button(row: ClassEditRow, index: usize) -> Widget {
    let mut edit = button(
        crate::class_setup::edit_row_id(row),
        LIST_X + LIST_W + 38.0,
        LIST_TOP + index as f32 * LIST_STEP,
        104.0,
        LIST_H,
        "EDIT CAMO",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CacEditRow(row.as_u8())),
        ],
    );
    edit.style.text_scale = LIST_SCALE;
    edit.style.font_enum = 3;
    edit.style.text_align_mode = 4;
    edit.style.text_align_x = 6.0;
    edit.style.background = "popup_button_selection_bar_short".into();
    edit
}

fn class_setup_from(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
) -> Screen {
    let mut widgets = retail_lobby_background("class_setup");
    widgets.extend([
        tinted_image(
            "class_setup/left_fade",
            LIST_X,
            0.0,
            280.0,
            480.0,
            "gradient_fadein_fadebottom",
            [1.0, 1.0, 1.0, 0.12],
        ),
        retail_title("class_setup/title", -47.0, 28.0, 240.0, "CREATE A CLASS"),
        button(
            "class_setup/back",
            40.0,
            440.0,
            160.0,
            20.0,
            "BACK - ESC",
            vec![ScreenCmd::Back],
        ),
    ]);

    for (index, slot) in scratch.slots.iter().enumerate() {
        widgets.extend(class_preview_card(index, slot, tables));
    }
    if scratch.summary_active {
        let opened_row = scratch.editing.or(scratch.editing_attachment);
        let visible_rows =
            opened_row.and_then(|row| {
                Some(row.place(scratch.slots.get(scratch.selected), catalog))
            });
        widgets.extend(
            class_edit_rows(scratch, catalog, tables)
                .into_iter()
                .filter(|widget| {
                    visible_rows.is_none_or(|n| {
                        widget.focus_order.is_some_and(|order| (order as usize) < n)
                    })
                }),
        );
    } else {
        for (i, slot) in scratch.slots.iter().enumerate() {
            widgets.push(list_row(
                &format!("class_setup/slot/{i}"),
                i,
                &slot.name.to_ascii_uppercase(),
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CacSelectSlot(i as u32)),
                ],
            ));
        }
    }
    if let Some(row) = scratch.editing_attachment {
        widgets.retain(|widget| widget.id != "class_setup/back");
        widgets.extend(class_attachment_picker(scratch, catalog, tables, row));
    } else if let Some(row) = scratch.editing {
        widgets.retain(|widget| widget.id != "class_setup/back");
        widgets.extend(class_setup_picker(scratch, catalog, tables, row));
    }
    if let Some(buffer) = scratch.rename_buffer.as_deref() {
        widgets.extend(class_rename_modal(buffer));
    }

    for widget in &mut widgets {
        widget.style.canvas = crate::model::Canvas::Wide;
    }
    Screen {
        id: "class_setup".into(),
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

fn class_edit_rows(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
) -> Vec<Widget> {
    let mut widgets = Vec::new();
    let slot = scratch.slots.get(scratch.selected);
    let rows = ClassEditRow::shown(slot, catalog);
    let n = rows.len();
    for (index, row) in rows.into_iter().enumerate() {
        widgets.push(list_row(
            crate::class_setup::edit_row_id(row),
            index,
            &tables.edit_row_caption(row),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacEditRow(row.as_u8())),
            ],
        ));
        if let Some(camo) = row.camo_row(slot, catalog) {
            widgets.push(edit_camo_button(camo, index));
        }
    }
    widgets.push(list_row(
        "class_setup/rename",
        n,
        &tables
            .text("@MENU_RENAME_CAPS")
            .unwrap_or_else(|| "RENAME".to_owned()),
        vec![ScreenCmd::Emit(UiIntent::CacBeginRename)],
    ));
    // Console-style class management: copy one class onto another.
    widgets.push(list_row(
        "class_setup/copy",
        n + 1,
        "COPY CLASS",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CacCopyClass),
        ],
    ));
    let mut paste = list_row(
        "class_setup/paste",
        n + 2,
        &match scratch.clipboard.as_ref() {
            Some(copy) => format!("PASTE CLASS ({})", copy.name.to_ascii_uppercase()),
            None => "PASTE CLASS".to_owned(),
        },
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CacPasteClass),
        ],
    );
    if scratch.clipboard.is_none() {
        paste.on_activate.clear();
        paste.style.fore_color = [0.4, 0.4, 0.4, 1.0];
    }
    widgets.push(paste);
    widgets.push(list_row(
        "class_setup/reset",
        n + 3,
        "RESET TO DEFAULT",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CacResetClass),
        ],
    ));
    widgets
}

fn class_preview_card(index: usize, slot: &ClassSlotState, tables: CacTables<'_>) -> Vec<Widget> {
    let id = |suffix: &str| format!("class_setup/slot/preview/{index}/{suffix}");
    let mut widgets = vec![
        tinted_panel(&id("bed"), 412.0, 50.0, 252.0, 404.0, [0.0, 0.0, 0.0, 0.35]),
        label(
            &id("name"),
            416.0,
            52.0,
            244.0,
            20.0,
            0.3,
            &slot.name.to_ascii_uppercase(),
        ),
    ];
    let mut gun = |suffix: &str, y: f32, weapon: &str, attachments: &[String], camo: &str| {
        widgets.push(tinted_panel(
            &id(&format!("{suffix}_bar")),
            412.0,
            y,
            252.0,
            18.0,
            [0.0, 0.0, 0.0, 0.45],
        ));
        widgets.push(label(
            &id(suffix),
            416.0,
            y,
            244.0,
            18.0,
            0.3,
            &tables.weapon_caption(weapon),
        ));
        // Which game the gun comes from; Future Warfare's edition has one.
        if !diag::edition::is_future_warfare()
            && let Ok(key) = assets::AssetKey::parse(weapon)
        {
            let mut tag = label(
                &id(&format!("{suffix}_game")),
                416.0,
                y,
                240.0,
                18.0,
                0.25,
                crate::class_setup::game_tag(key.namespace),
            );
            tag.style.text_align_mode = 6;
            tag.style.fore_color = [1.0, 1.0, 1.0, 0.55];
            widgets.push(tag);
        }
        let stem = tables.weapon_icon(weapon);
        if !stem.is_empty() {
            widgets.push(image(
                &id(&format!("{suffix}_image")),
                436.0,
                y + 20.0,
                204.0,
                62.0,
                &stem,
            ));
        }
        let camo = (camo != assets::NO_CAMO).then(|| tables.perk_caption(camo));
        if !attachments.is_empty() || camo.is_some() {
            widgets.push(label(
                &id(&format!("{suffix}_attachments")),
                416.0,
                y + 82.0,
                244.0,
                14.0,
                0.2,
                &attachments
                    .iter()
                    .map(|attachment| {
                        tables.weapon_caption(&crate::class_setup::attachment_preview_key(
                            weapon, attachment,
                        ))
                    })
                    .chain(camo.map(|camo| format!("{camo} camo")))
                    .map(|part| assets::codol_text::shown(&part).into_owned())
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
        }
    };
    gun(
        "primary",
        76.0,
        &slot.primary,
        &slot.primary_attachments,
        &slot.camos[0],
    );
    gun(
        "secondary",
        180.0,
        &slot.secondary,
        &slot.secondary_attachments,
        &slot.camos[1],
    );

    let mut icon_row = |suffix: &str, x: f32, y: f32, w: f32, icon: String, caption: String| {
        if !icon.is_empty() {
            widgets.push(image(
                &id(&format!("{suffix}_image")),
                x,
                y,
                20.0,
                20.0,
                &icon,
            ));
        }
        widgets.push(label(
            &id(suffix),
            x + 22.0,
            y + 2.0,
            w - 22.0,
            16.0,
            0.24,
            &caption,
        ));
    };
    // Danger Close and Tactician: one more of the one grenade kept.
    let more = |caption: String, extra: bool| if extra { format!("{caption} +1") } else { caption };
    if slot.has_lethal() {
        icon_row(
            "lethal",
            414.0,
            288.0,
            124.0,
            tables.weapon_icon(&slot.lethal),
            more(tables.weapon_caption(&slot.lethal), !slot.has_tactical()),
        );
    }
    if slot.has_tactical() {
        icon_row(
            "tactical",
            540.0,
            288.0,
            124.0,
            tables.weapon_icon(&slot.tactical),
            more(tables.weapon_caption(&slot.tactical), !slot.has_lethal()),
        );
    }
    // The wildcard, below the perks; a Greed's perk goes beside its tier's.
    if slot.wildcard != crate::class_setup::NO_PERK {
        icon_row(
            "wildcard",
            414.0,
            388.0,
            248.0,
            String::new(),
            format!("Wildcard: {}", tables.perk_caption(&slot.wildcard)),
        );
    }
    if let Some(tier) = slot.greed_tier()
        && slot.extra_perk != crate::class_setup::NO_PERK
    {
        icon_row(
            "extra_perk",
            540.0,
            312.0 + tier as f32 * 26.0,
            124.0,
            tables.perk_icon(&slot.extra_perk),
            tables.perk_caption(&slot.extra_perk),
        );
    }
    // Deathstreaks are Future Warfare's (NX1) only; jmod has none.
    let deathstreak =
        diag::edition::is_future_warfare().then_some(("deathstreak", &slot.deathstreak));
    for (i, (suffix, value)) in [
        ("perk1", &slot.perk1),
        ("perk2", &slot.perk2),
        ("perk3", &slot.perk3),
    ]
    .into_iter()
    .chain(deathstreak)
    .enumerate()
    {
        icon_row(
            suffix,
            414.0,
            312.0 + i as f32 * 26.0,
            248.0,
            tables.perk_icon(value),
            tables.perk_caption(value),
        );
    }
    // The class's killstreaks: icons with kill counts, then their names.
    if slot
        .killstreaks
        .iter()
        .all(|s| s == crate::class_setup::NO_STREAK)
    {
        widgets.push(label(
            &id("killstreaks"),
            416.0,
            420.0,
            244.0,
            16.0,
            0.22,
            "Killstreaks: default",
        ));
    } else {
        // A row of icons with their kill counts, the names on a line below
        // (the panel is too narrow for three icon-and-name cells).
        let mut names = Vec::new();
        for (i, value) in slot.killstreaks.iter().enumerate() {
            let Some(kills) = crate::class_setup::streak_kills(value) else {
                continue;
            };
            names.push(tables.perk_caption(value));
            icon_row(
                &format!("killstreak{}", i + 1),
                416.0 + i as f32 * 56.0,
                414.0,
                56.0,
                tables.perk_icon(value),
                kills.to_string(),
            );
        }
        widgets.push(label(
            &id("killstreak_names"),
            416.0,
            436.0,
            244.0,
            14.0,
            0.2,
            &names.join(" / "),
        ));
    }
    for widget in &mut widgets {
        if matches!(widget.content, Content::Image) {
            widget.style.image_contain = true;
        }
    }
    widgets
}

fn class_rename_modal(buffer: &str) -> Vec<Widget> {
    vec![
        tinted_panel(
            "class_setup/rename_modal",
            198.0,
            136.0,
            284.0,
            126.0,
            [0.02, 0.03, 0.05, 0.98],
        ),
        retail_title(
            "class_setup/rename_title",
            214.0,
            146.0,
            248.0,
            "RENAME CLASS",
        ),
        text_edit(
            "class_setup/rename_buffer",
            214.0,
            178.0,
            "",
            buffer,
            true,
            ScreenCmd::Emit(UiIntent::CacCommitRename(buffer.to_owned())),
            "Type a name; ENTER accepts and ESC cancels.",
        ),
        button(
            "class_setup/rename_cancel",
            214.0,
            218.0,
            116.0,
            18.0,
            "CANCEL",
            vec![ScreenCmd::Emit(UiIntent::CacCancelRename)],
        ),
        button(
            "class_setup/rename_accept",
            342.0,
            218.0,
            116.0,
            18.0,
            "ACCEPT",
            vec![ScreenCmd::Emit(UiIntent::CacCommitRename(
                buffer.to_owned(),
            ))],
        ),
    ]
}

struct Popup {
    y: f32,
    rows: usize,

    crumbs: Vec<String>,

    preview_h: f32,
}

impl Popup {
    fn band_h(&self) -> f32 {
        (self.rows.min(crate::class_setup::PICKER_PAGE_SIZE) as f32 * 20.0 + 24.0)
            .max(self.preview_h)
    }

    fn placed(mut self, opened_from_row: usize) -> Self {
        let wanted =
            LIST_TOP + opened_from_row as f32 * LIST_STEP + self.crumbs.len() as f32 * 20.0;
        let highest = LIST_TOP + self.crumbs.len() as f32 * 20.0;
        self.y = wanted.min(432.0 - self.band_h()).max(highest);
        self
    }

    fn chrome(&self, prefix: &str) -> Vec<Widget> {
        let mut widgets = vec![tinted_panel(
            &format!("{prefix}/band"),
            -107.0,
            self.y,
            854.0,
            self.band_h(),
            [0.32, 0.32, 0.32, 1.0],
        )];
        for (depth, crumb) in self.crumbs.iter().enumerate() {
            let y = self.y - (self.crumbs.len() - depth) as f32 * 20.0;
            widgets.push(tinted_panel(
                &format!("{prefix}/crumb_bg/{depth}"),
                LIST_X,
                y,
                LIST_W,
                LIST_H,
                [0.0, 0.0, 0.0, 0.9],
            ));
            let mut item = label(
                &format!("{prefix}/crumb/{depth}"),
                LIST_X,
                y,
                LIST_W,
                LIST_H,
                LIST_SCALE,
                crumb,
            );
            item.style.text_align_mode = 4;
            item.style.text_align_x = 68.0;
            item.style.font_enum = 9;
            item.style.fore_color = [1.0, 1.0, 1.0, 0.65];
            widgets.push(item);
        }
        widgets
    }

    fn row(&self, id: &str, index: usize, caption: &str, on_activate: Vec<ScreenCmd>) -> Widget {
        let mut row = button(
            id,
            LIST_X,
            self.y + 4.0 + index as f32 * 20.0,
            LIST_W,
            LIST_H,
            caption,
            on_activate,
        );
        row.style.text_scale = LIST_SCALE;
        row.style.font_enum = 3;
        row.style.text_align_mode = 4;
        row.style.text_align_x = 68.0;
        row.style.background = "popup_button_selection_bar_short".into();
        row.focus_order = Some(index as u32);
        row
    }

    fn pages(&self, prefix: &str, page: usize) -> Vec<Widget> {
        let pages = self.rows.div_ceil(crate::class_setup::PICKER_PAGE_SIZE);
        if pages <= 1 {
            return Vec::new();
        }
        let y = self.y + self.band_h() - 20.0;
        let mut previous = button(
            &format!("{prefix}/page_prev"),
            4.0,
            y,
            66.0,
            20.0,
            "< PREV",
            vec![ScreenCmd::Emit(UiIntent::CacPage(-1))],
        );
        let mut next = button(
            &format!("{prefix}/page_next"),
            140.0,
            y,
            72.0,
            20.0,
            "NEXT >",
            vec![ScreenCmd::Emit(UiIntent::CacPage(1))],
        );
        for widget in [&mut previous, &mut next] {
            widget.style.font_enum = 3;
            widget.style.text_scale = 0.3;
            widget.focus_order = Some(u32::MAX);
        }
        vec![
            previous,
            label(
                &format!("{prefix}/page_count"),
                78.0,
                y,
                60.0,
                20.0,
                0.3,
                &format!("{} / {pages}", page + 1),
            ),
            next,
        ]
    }
}

fn popup_preview(
    prefix: &str,
    popup: &Popup,
    tables: CacTables<'_>,
    value: &str,
    weapon: bool,
) -> Vec<Widget> {
    let mut widgets = Vec::new();
    let name = if weapon {
        tables.weapon_caption(value)
    } else {
        tables.perk_caption(value)
    };
    let mut title = label(
        &format!("{prefix}/preview_name"),
        268.0,
        popup.y + 6.0,
        200.0,
        20.0,
        LIST_SCALE,
        &name,
    );
    title.style.font_enum = 9;
    title.style.text_wrap = true;
    widgets.push(title);
    let icon = if weapon {
        tables.weapon_icon(value)
    } else {
        tables.perk_icon(value)
    };
    if !icon.is_empty() {
        let firearm = tables.loadout.is_some_and(|catalog| {
            [ClassEditRow::Primary, ClassEditRow::Secondary]
                .into_iter()
                .any(|row| catalog.options(row).iter().any(|base| base == value))
        });
        let (w, h) = if weapon && firearm {
            (200.0, 100.0)
        } else if assets::camo_by_reference(value).is_some() {
            (160.0, 80.0)
        } else {
            (64.0, 64.0)
        };
        let mut picture = image(
            &format!("{prefix}/preview_image"),
            268.0,
            popup.y + 18.0,
            w,
            h,
            &icon,
        );
        picture.style.image_contain = true;
        widgets.push(picture);
    }
    let desc_key = if weapon {
        tables.weapon(value).map(|row| row.desc_key)
    } else {
        tables.perk(value).map(|row| row.desc_key)
    };
    if let Some(desc) = desc_key.as_deref().and_then(|key| tables.text(key)) {
        let mut body = label(
            &format!("{prefix}/preview_desc"),
            268.0,
            popup.y + if weapon { 108.0 } else { 84.0 },
            196.0,
            32.0,
            0.3,
            &desc,
        );
        body.style.fore_color = [1.0, 1.0, 1.0, 0.65];
        body.style.font_enum = 3;
        body.style.text_wrap = true;
        widgets.push(body);
    }
    if !weapon {
        return widgets;
    }
    widgets.extend(popup_stat_bars(prefix, popup, tables, value));
    widgets
}

fn popup_stat_bars(prefix: &str, popup: &Popup, tables: CacTables<'_>, value: &str) -> Vec<Widget> {
    let mut widgets = Vec::new();

    for (index, (bar, value)) in tables
        .weapon(value)
        .map(|row| row.bars)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        let y = popup.y + 22.0 + index as f32 * 26.0;
        let mut caption = label(
            &format!("{prefix}/bar/{index}/label"),
            555.0,
            y - 16.0,
            120.0,
            14.0,
            0.3,
            &tables
                .text(bar.label_key())
                .unwrap_or_else(|| bar.label_key().trim_start_matches('@').to_owned()),
        );
        caption.style.text_align_mode = 6;
        widgets.push(caption);
        widgets.push(tinted_panel(
            &format!("{prefix}/bar/{index}/track"),
            555.0,
            y,
            120.0,
            2.0,
            [0.0, 0.0, 0.0, 0.85],
        ));
        let fill = 120.0 * (value.clamp(0, 100) as f32) / 100.0;
        if fill > 0.0 {
            widgets.push(tinted_panel(
                &format!("{prefix}/bar/{index}/fill"),
                555.0,
                y,
                fill,
                2.0,
                [0.75, 1.0, 0.7, 0.85],
            ));
        }
    }
    widgets
}

fn toggled_attachments(
    chosen: &[String],
    name: &str,
    rules: assets::LoadoutRules,
) -> Option<Vec<String>> {
    let mut next = chosen.to_vec();
    if let Some(at) = next.iter().position(|item| item == name) {
        next.remove(at);
    } else {
        if rules.max_attachments == 0 {
            return None;
        }
        next.push(name.to_owned());
    }
    Some(next)
}

fn attachment_row_caption(caption: &str, selected: bool, allowed: bool) -> String {
    match (selected, allowed) {
        (true, _) => format!("{caption}  [on]"),
        (false, true) => caption.to_owned(),
        (false, false) => format!("{caption}  (locked)"),
    }
}

fn class_attachment_picker(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
    row: ClassEditRow,
) -> Vec<Widget> {
    let weapon = scratch
        .slots
        .get(scratch.selected)
        .map(|slot| slot.row_value(row))
        .unwrap_or("");
    let slot = scratch.slots.get(scratch.selected);
    let chosen = slot
        .map(|slot| match row {
            ClassEditRow::Secondary | ClassEditRow::SecondPrimary => {
                slot.secondary_attachments.as_slice()
            }
            _ => slot.primary_attachments.as_slice(),
        })
        .unwrap_or(&[]);
    let rules = slot
        .map(|slot| slot.loadout_rules(row != ClassEditRow::Primary))
        .unwrap_or_default();
    let variants = catalog.attachments(row, weapon);
    let mut crumbs = picker_crumbs(scratch, catalog, tables, row);
    crumbs.push(tables.weapon_caption(weapon));
    let popup = Popup {
        y: 0.0,
        rows: variants.len() + 1,
        crumbs,
        preview_h: 184.0,
    }
    .placed(
        row.place(scratch.slots.get(scratch.selected), catalog),
    );
    let mut widgets = popup.chrome("class_setup/attachment");
    if scratch.picker_page == 0 {
        widgets.push(popup.row(
            "class_setup/attachment_none",
            0,
            "No Attachment",
            vec![ScreenCmd::Emit(UiIntent::CacPickAttachment(None))],
        ));
    }
    for (index, variant) in variants.iter().enumerate() {
        let preview = crate::class_setup::attachment_preview_key(weapon, variant);
        let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
        if !(start..start + crate::class_setup::PICKER_PAGE_SIZE).contains(&(index + 1)) {
            continue;
        }
        widgets.push(
            popup.row(
                &format!("class_setup/attachment/{index}"),
                index + 1 - start,
                &attachment_row_caption(
                    &tables.weapon_caption(&preview),
                    chosen.contains(variant),
                    toggled_attachments(chosen, variant, rules)
                        .and_then(|next| catalog.check_attachments(row, weapon, &next, rules).ok())
                        .is_some(),
                ),
                vec![ScreenCmd::Emit(UiIntent::CacPickAttachment(Some(
                    variant.clone(),
                )))],
            ),
        );
        widgets.extend(popup_preview(
            &format!("class_setup/attachment/preview/{}", index + 1),
            &popup,
            tables,
            &preview,
            true,
        ));
    }
    widgets.push(label(
        "class_setup/attachment/preview/0/none",
        268.0,
        popup.y + 6.0,
        196.0,
        20.0,
        LIST_SCALE,
        "No Attachment",
    ));
    widgets.extend(popup_stat_bars(
        "class_setup/attachment/stats",
        &popup,
        tables,
        weapon,
    ));
    widgets.extend(popup.pages("class_setup/attachment", scratch.picker_page));
    if variants.is_empty() {
        widgets.push(label(
            "class_setup/attachment_gap",
            212.0,
            popup.y + 6.0,
            300.0,
            34.0,
            0.24,
            "NO ATTACHMENTS OFFERED FOR THIS WEAPON",
        ));
    }
    widgets.push(hidden_cancel("class_setup/attachment_cancel"));
    widgets
}

fn hidden_cancel(id: &str) -> Widget {
    let mut widget = button(
        id,
        4.0,
        440.0,
        208.0,
        18.0,
        "BACK - ESC",
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CacCancelEdit),
        ],
    );
    widget.style.text_scale = 0.28;
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -2.0;
    widget
}

/// The picker's path: the slot, then the game and weapon type opened.
fn picker_crumbs(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
    row: ClassEditRow,
) -> Vec<String> {
    let mut crumbs = vec![tables.edit_row_caption(row)];
    if ClassLoadoutCatalog::uses_categories(row)
        // CoD Online has only its own.
        && !diag::edition::is_cod_online()
        && let Some(namespace) = scratch
            .picker_category
            .map(|folder| folder.namespace)
            .or_else(|| scratch.picker_game_for(catalog, row))
    {
        crumbs.push(crate::class_setup::game_title(namespace).to_owned());
    }
    if let Some(category) = scratch.picker_category.and_then(|folder| folder.category) {
        crumbs.push(tables.category_caption(category));
    }
    crumbs
}

/// A row that cannot be picked: dimmed, with why on the right.
fn greyed_row(popup: &Popup, id: &str, index: usize, caption: &str, reason: &str) -> Vec<Widget> {
    let y = popup.y + 4.0 + index as f32 * 20.0;
    let mut name = label(id, LIST_X, y, LIST_W, LIST_H, LIST_SCALE, caption);
    name.style.font_enum = 3;
    name.style.text_align_x = if diag::edition::is_cod_online() { 11.2 } else { 68.0 };
    name.style.fore_color = [1.0, 1.0, 1.0, 0.3];
    let mut why = label(
        &format!("{id}/reason"),
        LIST_X + LIST_W,
        y + 4.0,
        260.0,
        LIST_H,
        0.25,
        reason,
    );
    why.style.fore_color = [1.0, 0.75, 0.45, 0.6];
    vec![name, why]
}

/// A count or note on the right of a picker row.
fn row_note(popup: &Popup, id: &str, index: usize, text: &str) -> Widget {
    let mut note = label(
        id,
        LIST_X + LIST_W,
        popup.y + 8.0 + index as f32 * 20.0,
        260.0,
        LIST_H,
        0.25,
        text,
    );
    note.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    note
}

fn picker_count_note(row: ClassEditRow, count: usize) -> String {
    if row.camo_gun().is_some() {
        return format!("{count} {}", if count == 1 { "CAMO" } else { "CAMOS" });
    }
    let noun = match (ClassLoadoutCatalog::has_categories(row), count) {
        (true, 1) => "WEAPON",
        (true, _) => "WEAPONS",
        (false, 1) => "ITEM",
        (false, _) => "ITEMS",
    };
    format!("{count} {noun}")
}

/// The first level of a weapon picker: one row per game.
fn class_setup_game_picker(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
    row: ClassEditRow,
    crumbs: Vec<String>,
    opened_from: usize,
) -> Vec<Widget> {
    let games = scratch.picker_games(catalog, row);
    let lead = ClassSetupScratch::picker_games_lead(row);
    let popup = Popup {
        y: 0.0,
        rows: games.len() + lead,
        crumbs,
        preview_h: 0.0,
    }
    .placed(opened_from);
    let mut widgets = popup.chrome("class_setup/pick");
    let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
    if start < lead {
        widgets.push(popup.row(
            "class_setup/pick/none",
            0,
            &tables.row_caption(row, assets::NO_CAMO),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacPick(assets::NO_CAMO.to_owned())),
            ],
        ));
    }
    for (place, game) in games.iter().enumerate() {
        let index = place + lead;
        if !(start..start + crate::class_setup::PICKER_PAGE_SIZE).contains(&index) {
            continue;
        }
        let id = format!("class_setup/game/{}", game.namespace.as_str());
        let title = crate::class_setup::game_title(game.namespace);
        match game.unavailable {
            Some(reason) => widgets.extend(greyed_row(&popup, &id, index - start, title, reason)),
            None => {
                let mut game_row = popup.row(
                    &id,
                    index - start,
                    title,
                    vec![
                        ScreenCmd::PlaySound("mouse_click".into()),
                        ScreenCmd::Emit(UiIntent::CacPickCategory(place as u8)),
                    ],
                );
                // Past its count too.
                game_row.rect.w = 425.0;
                widgets.push(game_row);
                widgets.push(row_note(
                    &popup,
                    &format!("{id}/count"),
                    index - start,
                    &picker_count_note(row, game.count),
                ));
            }
        }
    }
    widgets.extend(popup.pages("class_setup/pick", scratch.picker_page));
    widgets.push(hidden_cancel("class_setup/pick_cancel"));
    widgets
}

/// A game's weapon types. When it is the only game with weapons for the
/// slot, the others follow, greyed, under MORE GAMES.
fn class_setup_category_picker(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
    row: ClassEditRow,
    namespace: assets::AssetNamespace,
    crumbs: Vec<String>,
    opened_from: usize,
) -> Vec<Widget> {
    let categories = catalog.categories_in(row, namespace);
    let others: Vec<_> = if scratch.picker_game.is_none() {
        scratch
            .picker_games(catalog, row)
            .into_iter()
            .filter(|game| game.unavailable.is_some())
            .collect()
    } else {
        Vec::new()
    };
    let rows = categories.len()
        + if others.is_empty() {
            0
        } else {
            others.len() + 1
        };
    let popup = Popup {
        y: 0.0,
        rows,
        crumbs,
        preview_h: 0.0,
    }
    .placed(opened_from);
    let mut widgets = popup.chrome("class_setup/pick");
    let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
    let page = start..start + crate::class_setup::PICKER_PAGE_SIZE;
    for (index, category) in categories.iter().enumerate() {
        if !page.contains(&index) {
            continue;
        }
        let mut folder_row = popup.row(
            &format!("class_setup/cat/{}", category.slug()),
            index - start,
            &tables.folder_caption(*category),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacPickCategory(index as u8)),
            ],
        );
        folder_row.rect.w = 425.0;
        widgets.push(folder_row);
        widgets.push(row_note(
            &popup,
            &format!("class_setup/cat/{}/count", category.slug()),
            index - start,
            &picker_count_note(row, catalog.keys_in_category(row, *category).len()),
        ));
    }
    if !others.is_empty() {
        let header = categories.len();
        if page.contains(&header) {
            let mut more = label(
                "class_setup/pick/more_games",
                LIST_X,
                popup.y + 4.0 + (header - start) as f32 * 20.0,
                LIST_W,
                LIST_H,
                0.25,
                "MORE GAMES",
            );
            more.style.text_align_x = 68.0;
            more.style.fore_color = [1.0, 1.0, 1.0, 0.45];
            widgets.push(more);
        }
        for (offset, game) in others.iter().enumerate() {
            let index = header + 1 + offset;
            if !page.contains(&index) {
                continue;
            }
            widgets.extend(greyed_row(
                &popup,
                &format!("class_setup/pick/more_games/{}", game.namespace.as_str()),
                index - start,
                crate::class_setup::game_title(game.namespace),
                game.unavailable.unwrap_or_default(),
            ));
        }
    }
    widgets.extend(popup.pages("class_setup/pick", scratch.picker_page));
    widgets.push(hidden_cancel("class_setup/pick_cancel"));
    widgets
}

fn class_setup_picker(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    tables: CacTables<'_>,
    row: ClassEditRow,
) -> Vec<Widget> {
    let opened_from = row.place(scratch.slots.get(scratch.selected), catalog);
    let crumbs = picker_crumbs(scratch, catalog, tables, row);
    match scratch.picker_level(catalog, row) {
        crate::class_setup::PickerLevel::Games => {
            return class_setup_game_picker(scratch, catalog, tables, row, crumbs, opened_from);
        }
        crate::class_setup::PickerLevel::Categories(namespace) => {
            return class_setup_category_picker(
                scratch,
                catalog,
                tables,
                row,
                namespace,
                crumbs,
                opened_from,
            );
        }
        crate::class_setup::PickerLevel::Items => {}
    }

    let mut options = scratch.picker_options(catalog, row);
    // The three killstreak slots show what each holds.
    let slots = std::mem::take(&mut options)
        .into_iter()
        .map(|option| {
            let held = crate::class_setup::streak_slot_row(&option)
                .zip(scratch.slots.get(scratch.selected))
                .map(|(row, slot)| slot.row_value(row).to_owned());
            (held.unwrap_or_else(|| option.clone()), option)
        })
        .collect::<Vec<_>>();
    let (options, picks): (Vec<String>, Vec<String>) = slots.into_iter().unzip();
    let weapon_row = !row.is_named();
    let popup = Popup {
        y: 0.0,
        rows: options.len().max(1),
        crumbs,
        preview_h: 184.0,
    }
    .placed(opened_from);
    let mut widgets = popup.chrome("class_setup/pick");
    if options.is_empty() {
        widgets.push(label(
            "class_setup/pick_gap",
            212.0,
            popup.y + 6.0,
            300.0,
            34.0,
            0.24,
            "NO CATALOG ROWS LOADED FOR THIS SLOT",
        ));
    }
    for (index, option) in options.iter().enumerate() {
        let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
        if !(start..start + crate::class_setup::PICKER_PAGE_SIZE).contains(&index) {
            continue;
        }
        let caption = if row == ClassEditRow::Killstreaks {
            format!("{}: {}", index + 1, tables.streak_caption(option))
        } else {
            tables.row_caption(row, option)
        };
        if !crate::class_setup::option_ready(row, option) {
            widgets.extend(greyed_row(
                &popup,
                &format!("class_setup/pick/{index}"),
                index - start,
                &caption,
                if diag::edition::is_cod_online() { "NOT BUILT YET" } else { "(Unavailable)" },
            ));
            continue;
        }
        widgets.push(popup.row(
            &format!("class_setup/pick/{index}"),
            index - start,
            &caption,
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacPick(picks[index].clone())),
            ],
        ));
    }
    for (index, option) in options.iter().enumerate() {
        let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
        if !(start..start + crate::class_setup::PICKER_PAGE_SIZE).contains(&index) {
            continue;
        }
        widgets.extend(popup_preview(
            &format!("class_setup/pick/preview/{index}"),
            &popup,
            tables,
            option,
            weapon_row,
        ));
    }
    widgets.extend(popup.pages("class_setup/pick", scratch.picker_page));
    widgets.push(hidden_cancel("class_setup/pick_cancel"));
    widgets
}

pub(crate) fn class_pick_default_index(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
) -> usize {
    let Some(row) = scratch.editing else {
        return 0;
    };
    let options = scratch.picker_options(catalog, row);
    let selected = scratch
        .slots
        .get(scratch.selected)
        .and_then(|slot| {
            let value = slot.row_value(row);
            options.iter().position(|option| option == value)
        })
        .unwrap_or(0);
    let start = scratch.picker_page * crate::class_setup::PICKER_PAGE_SIZE;
    if (start..start + crate::class_setup::PICKER_PAGE_SIZE).contains(&selected) {
        selected
    } else {
        start
    }
}

fn column_strip(id: &str, x: f32, y: f32, w: f32, h: f32) -> Vec<Widget> {
    let mut widgets = vec![tinted_image(
        &format!("{id}/plate"),
        x,
        y,
        w,
        h,
        "white",
        [1.0, 1.0, 1.0, 0.15],
    )];
    widgets.extend(drop_shadow_frame(id, x, y, w, h));
    widgets
}

fn drop_shadow_frame(id: &str, x: f32, y: f32, w: f32, h: f32) -> Vec<Widget> {
    const S: f32 = 32.0;
    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    [
        ("tl", x - S, y - S, S, S),
        ("t", x, y - S, w, S),
        ("tr", x + w, y - S, S, S),
        ("r", x + w, y, S, h),
        ("br", x + w, y + h, S, S),
        ("b", x, y + h, w, S),
        ("bl", x - S, y + h, S, S),
        ("l", x - S, y, S, h),
    ]
    .into_iter()
    .map(|(piece, px, py, pw, ph)| {
        tinted_image(
            &format!("{id}/shadow_{piece}"),
            px,
            py,
            pw,
            ph,
            &format!("drop_shadow_{piece}"),
            BLACK,
        )
    })
    .collect()
}

fn tinted_panel(id: &str, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> Widget {
    Widget {
        id: id.into(),
        rect: Rect640 {
            x,
            y,
            w,
            h,
            horz_align: 1,
            vert_align: 1,
        },
        style: Style {
            fore_color: color,
            ..Style::default()
        },
        content: Content::Panel,
        focusable: false,
        enabled: Enabled::Always,
        on_focus: Vec::new(),
        on_activate: Vec::new(),
        icon: String::new(),
        help: None,
        focus_order: None,
        on_previous: Vec::new(),
    }
}

fn retail_lobby_background(prefix: &str) -> Vec<Widget> {
    if !diag::edition::is_future_warfare() {
        return jmod::retail_lobby_background(prefix);
    }
    let background = if prefix == "game_lobby" {
        "nx1_ui/menu_main_bg"
    } else {
        "nx1_ui/menu_sp_image"
    };
    vec![
        fullscreen_image(&format!("{prefix}/background"), background),
        {
            let mut shade = tinted_panel(
                &format!("{prefix}/background_shade"),
                0.0,
                0.0,
                640.0,
                480.0,
                [0.0, 0.0, 0.0, 0.3],
            );
            shade.rect.horz_align = 4;
            shade.rect.vert_align = 4;
            shade
        },
    ]
}

fn dim(id: &str) -> Widget {
    Widget {
        id: id.into(),
        rect: Rect640 {
            x: 0.0,
            y: 0.0,
            w: 640.0,
            h: 480.0,
            horz_align: 4,
            vert_align: 4,
        },
        style: Style {
            fore_color: [0.0, 0.0, 0.0, 0.35],
            ..Style::default()
        },
        content: Content::Panel,
        focusable: false,
        enabled: Enabled::Always,
        on_focus: Vec::new(),
        on_activate: Vec::new(),
        icon: String::new(),
        help: None,
        focus_order: None,
        on_previous: Vec::new(),
    }
}

fn label(id: &str, x: f32, y: f32, w: f32, h: f32, scale: f32, text: &str) -> Widget {
    Widget {
        id: id.into(),
        rect: Rect640 {
            x,
            y,
            w,
            h,
            horz_align: 1,
            vert_align: 1,
        },
        style: Style {
            fore_color: [0.92, 0.93, 0.95, 1.0],
            text_scale: scale,
            text_key: text.into(),
            text_align_mode: 4,
            ..Style::default()
        },
        content: Content::Label,
        focusable: false,
        enabled: Enabled::Always,
        on_focus: Vec::new(),
        on_activate: Vec::new(),
        icon: String::new(),
        help: None,
        focus_order: None,
        on_previous: Vec::new(),
    }
}

fn retail_title(id: &str, x: f32, y: f32, w: f32, text: &str) -> Widget {
    if !diag::edition::is_future_warfare() {
        return jmod::retail_title(id, x, y, w, text);
    }
    let mut widget = label(id, x, y, w, 28.0, 0.5, text);
    widget.style.font_enum = 11;
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -4.0;
    widget
}

fn retail_button(id: &str, x: f32, y: f32, text: &str, on_activate: Vec<ScreenCmd>) -> Widget {
    if !diag::edition::is_future_warfare() {
        return jmod::retail_button(id, x, y, text, on_activate);
    }
    let mut widget = button(id, x, y, 336.0, 20.0, text, on_activate);
    widget.style.font_enum = 13;
    widget.style.selection_outline = true;
    widget.style.text_scale = 0.375;
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -60.0;
    widget.style.background.clear();
    widget.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    widget
}

fn right_label(id: &str, x: f32, y: f32, w: f32, h: f32, scale: f32, text: &str) -> Widget {
    let mut widget = label(id, x, y, w, h, scale, text);
    widget.style.text_align_mode = 6;
    widget.style.text_align_x = -4.0;
    widget
}

fn tinted_image(id: &str, x: f32, y: f32, w: f32, h: f32, stem: &str, color: [f32; 4]) -> Widget {
    let mut widget = image(id, x, y, w, h, stem);
    widget.style.fore_color = color;
    widget
}

fn fullscreen_image(id: &str, stem: &str) -> Widget {
    let mut widget = image(id, 0.0, 0.0, 640.0, 480.0, stem);
    widget.rect.horz_align = 4;
    widget.rect.vert_align = 4;
    widget
}

fn image(id: &str, x: f32, y: f32, w: f32, h: f32, stem: &str) -> Widget {
    Widget {
        id: id.into(),
        rect: Rect640 {
            x,
            y,
            w,
            h,
            horz_align: 1,
            vert_align: 1,
        },
        style: Style {
            fore_color: [1.0; 4],
            background: stem.into(),
            ..Style::default()
        },
        content: Content::Image,
        focusable: false,
        enabled: Enabled::Always,
        on_focus: Vec::new(),
        on_activate: Vec::new(),
        icon: String::new(),
        help: None,
        focus_order: None,
        on_previous: Vec::new(),
    }
}

fn button(
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    text: &str,
    on_activate: Vec<ScreenCmd>,
) -> Widget {
    Widget {
        id: id.into(),
        rect: Rect640 {
            x,
            y,
            w,
            h,
            horz_align: 1,
            vert_align: 1,
        },
        style: Style {
            fore_color: [0.92, 0.93, 0.95, 1.0],
            text_scale: 0.35,
            text_key: text.into(),
            text_align_mode: 4,
            ..Style::default()
        },
        content: Content::Button,
        focusable: true,
        enabled: Enabled::Always,
        on_focus: Vec::new(),
        on_activate,
        icon: String::new(),
        help: None,
        focus_order: None,
        on_previous: Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct InGameMenuInfo {
    pub mode: String,
    pub sandbox: bool,
    /// Gun Game: no class to choose.
    pub gun_game: bool,
    /// A team mode: only these offer Change Team.
    pub team_mode: bool,
    pub description: Option<String>,
    pub map: String,
    pub icon: Option<assets::AssetKey>,
    pub compass: Option<String>,
}

pub fn ingame_options(info: Option<&InGameMenuInfo>) -> Screen {
    if !diag::edition::is_future_warfare() {
        return jmod::ingame_options(info);
    }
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
            "Return to Lobby",
            vec![ScreenCmd::Open("leave_game".into())],
        ),
    ]
    .into_iter()
    // Free-for-all has no other team to join.
    .filter(|(id, _, _)| *id != "change_team" || info.is_none_or(|info| info.team_mode))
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

pub fn leave_game() -> Screen {
    if !diag::edition::is_future_warfare() {
        return jmod::leave_game();
    }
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
    let mut title = retail_title("leave_game/title", 170.0, 156.0, 300.0, "RETURN TO LOBBY?");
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

fn ingame_class(host: Host<'_>) -> Screen {
    let mut screen = ingame_options(host.match_info);
    screen.id = "ingame_class".into();
    screen.widgets.retain(|widget| {
        matches!(
            widget.id.as_str(),
            "ingame_options/dim"
                | "ingame_options/glow_slow"
                | "ingame_options/glow_fast"
                | "ingame_options/team"
                | "ingame_options/back"
        )
    });
    screen.widgets.push(retail_title(
        "ingame_class/title",
        -6.0,
        28.0,
        218.0,
        "CHOOSE CLASS",
    ));
    if let Some(store) = host.class_store {
        let tables = CacTables::from_host(host);
        for (index, slot) in store.slots.iter().enumerate() {
            let mut row = retail_button(
                &format!("class_setup/slot/{index}"),
                -64.0,
                64.0 + index as f32 * 20.0,
                &slot.name,
                vec![ScreenCmd::Emit(UiIntent::SelectClass(index as i32))],
            );
            if slot.lock_reason.is_some() || host.class_pending {
                row.focusable = false;
                row.on_activate.clear();
                row.style.fore_color = [0.4, 0.4, 0.4, 1.0];
            }
            screen.widgets.push(row);
            screen
                .widgets
                .extend(class_preview_card(index, slot, tables));
        }
        // Edit a class mid-match; the change applies at the next spawn.
        screen.widgets.push(retail_button(
            "ingame_class/edit",
            -64.0,
            64.0 + store.slots.len() as f32 * 20.0 + 12.0,
            "Edit Classes",
            vec![ScreenCmd::Open("class_setup".into())],
        ));
    }
    if host.initial_class_select {
        screen
            .widgets
            .retain(|widget| widget.id != "ingame_options/back");
        screen.on_back.clear();
    }
    if let Some(status) = host
        .class_status
        .or(host.class_pending.then_some("Choosing class…"))
    {
        screen.widgets.push(label(
            "ingame_class/status",
            32.0,
            404.0,
            340.0,
            28.0,
            0.3,
            status,
        ));
    }
    for widget in &mut screen.widgets {
        if !widget.id.starts_with("ingame_options/") {
            widget.style.canvas = crate::model::Canvas::Wide;
        }
    }

    screen
}

/// An Appearance side as its tab reads: FFA's pick is Sandbox's too.
fn look_side_caption(side: outfits::Side) -> &'static str {
    match side {
        outfits::Side::Allies => "ALLIES",
        outfits::Side::Axis => "AXIS",
        outfits::Side::Ffa => "FFA / SANDBOX",
        outfits::Side::Zombies => "ZOMBIES",
    }
}

/// Left edge, width and top of the Appearance list.
const LOOK_X: f32 = -107.0;
const LOOK_W: f32 = 300.0;
const LOOK_LIST_TOP: f32 = 150.0;
const LOOK_NOTE_W: f32 = 222.0;

/// The Appearance menu, apart from Create a Class: four side tabs (the
/// outfit worn on Allies, on Axis, in FFA and Sandbox, and in Zombies), search and
/// filters, the outfit families or one family's variants, and a large
/// turning preview of the outfit under the mouse or focus.
pub fn appearance_menu(host: Host<'_>) -> Screen {
    use crate::appearance::{KINDS, LOOK_PAGE, families, label_of, offered_games, visible};
    let fallback_scratch;
    let scratch = match host.classes {
        Some(scratch) => scratch,
        None => {
            fallback_scratch = ClassSetupScratch::default();
            &fallback_scratch
        }
    };
    let fallback_edit = crate::appearance::AppearanceEdit {
        side: Some(0),
        ..Default::default()
    };
    let edit = scratch.appearance.as_ref().unwrap_or(&fallback_edit);
    let side_index = edit.side.unwrap_or(0).min(outfits::Side::ALL.len() - 1);
    let zombies = outfits::Side::ALL[side_index] == outfits::Side::Zombies;
    let current = scratch.look[side_index].as_str();
    let catalog = assets::outfit_catalog::catalog();
    let favourites = assets::outfit_catalog::favourites();
    let favourite_note = |key: &str| if favourites.iter().any(|kept| kept == key) { " · FAVORITE" } else { "" };

    let mut widgets = retail_lobby_background("appearance");
    widgets.push(retail_title(
        "appearance/title",
        -47.0,
        28.0,
        240.0,
        "APPEARANCE",
    ));

    // Side tabs, each with what it wears now.
    const TAB: f32 = 130.0;
    for (index, tab_side) in outfits::Side::ALL.into_iter().enumerate() {
        let x = LOOK_X + index as f32 * TAB;
        if index == side_index {
            widgets.push(tinted_panel(
                &format!("appearance/side/{index}/on"),
                x,
                56.0,
                TAB - 4.0,
                42.0,
                [1.0, 1.0, 1.0, 0.16],
            ));
        }
        let mut tab = button(
            &format!("appearance/side/{index}"),
            x,
            58.0,
            TAB - 4.0,
            20.0,
            look_side_caption(tab_side),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacAppearanceSide(index as u8)),
            ],
        );
        tab.style.font_enum = 3;
        tab.style.text_scale = 0.34;
        tab.style.text_align_x = 8.0;
        tab.style.background = "menu_button_selection_bar".into();
        tab.help = Some(format!(
            "The outfit worn {}.",
            match tab_side {
                outfits::Side::Allies => "on the Allies team",
                outfits::Side::Axis => "on the Axis team",
                outfits::Side::Ffa =>
                    "in free-for-all modes and Sandbox (Change Skin in Sandbox wears over it)",
                outfits::Side::Zombies => "in Zombies",
            }
        ));
        widgets.push(tab);
        let mut worn = label(
            &format!("appearance/side/{index}/worn"),
            x + 8.0,
            80.0,
            TAB - 12.0,
            14.0,
            0.2,
            &label_of(&scratch.look[index], &catalog).to_ascii_uppercase(),
        );
        worn.style.fore_color = [1.0, 1.0, 1.0, if index == side_index { 0.85 } else { 0.5 }];
        widgets.push(worn);
    }

    // Search and filters.
    let search_caption = if edit.query.is_empty() && !edit.typing {
        "SEARCH".to_owned()
    } else {
        format!("SEARCH: {}", edit.query.to_ascii_uppercase())
    };
    let mut search = look_control(
        "appearance/search",
        LOOK_X,
        104.0,
        220.0,
        &search_caption,
        UiIntent::CacAppearanceSearch,
    );
    if edit.typing {
        search.content = Content::TextEdit {
            label: "SEARCH".into(),
            buffer: edit.query.to_ascii_uppercase(),
            cursor: edit.query.chars().count(),
            editing: true,
        };
    }
    search.help = Some("Type a name, faction or game; ENTER to browse the results.".into());
    widgets.push(search);
    if offered_games(&catalog).len() > 1 {
        let game = crate::appearance::game_filter(edit).map_or("ALL", outfits::game_title);
        widgets.push(look_control(
            "appearance/game",
            LOOK_X + 224.0,
            104.0,
            136.0,
            &format!("GAME: {}", game.to_ascii_uppercase()),
            UiIntent::CacAppearanceFilter(0),
        ));
    }
    widgets.push(look_control(
        "appearance/kind",
        LOOK_X + 364.0,
        104.0,
        150.0,
        &format!("TYPE: {}", KINDS[edit.kind.min(KINDS.len() - 1)]),
        UiIntent::CacAppearanceFilter(1),
    ));

    widgets.push(tinted_panel(
        "appearance/list_bg",
        LOOK_X,
        126.0,
        520.0,
        312.0,
        [0.0, 0.0, 0.0, 0.4],
    ));
    let shown = visible(edit, &catalog);
    let groups = families(&shown);
    let row_y = |index: usize| LOOK_LIST_TOP + index as f32 * 20.0;
    let note = |id: &str, index: usize, text: &str| {
        let mut note = label(
            id,
            LOOK_X + LOOK_W,
            row_y(index) + 4.0,
            LOOK_NOTE_W,
            20.0,
            0.22,
            text,
        );
        note.style.fore_color = [1.0, 1.0, 1.0, 0.55];
        note
    };
    let total;
    if let Some((section, name)) = &edit.family {
        // One family's variants, under a row back to every family.
        let mut up = look_row(
            "appearance/up",
            128.0,
            &format!("< {}", name.to_ascii_uppercase()),
            UiIntent::CacAppearanceBack,
        );
        up.help = Some("Back to every outfit family (ESC).".into());
        widgets.push(up);
        let variants: Vec<_> = shown
            .iter()
            .filter(|outfit| outfit.naming.section == *section && outfit.naming.family == *name)
            .collect();
        total = variants.len();
        for (index, outfit) in variants
            .iter()
            .skip(edit.page * LOOK_PAGE)
            .take(LOOK_PAGE)
            .enumerate()
        {
            let id = format!("appearance/item/{index}");
            widgets.push(look_row(
                &id,
                row_y(index),
                &outfit.variant_label().to_ascii_uppercase(),
                UiIntent::CacAppearancePick(outfit.key.clone()),
            ));
            let worn = if outfit.key == current {
                " · WORN"
            } else {
                ""
            };
            widgets.push(note(
                &format!("{id}/note"),
                index,
                &format!(
                    "{} {} · {}{worn}{}",
                    outfits::game_title(outfit.game),
                    outfit.origin().to_ascii_uppercase(),
                    outfit.faction.label().to_ascii_uppercase(),
                    favourite_note(&outfit.key)
                ),
            ));
        }
    } else {
        let mut heading = label(
            "appearance/heading",
            LOOK_X + 8.0,
            128.0,
            400.0,
            20.0,
            0.26,
            &format!("{} OUTFITS · {} FAMILIES", shown.len(), groups.len()),
        );
        heading.style.fore_color = [1.0, 1.0, 1.0, 0.6];
        widgets.push(heading);
        // Row 0 is Default; families follow.
        total = groups.len() + 1;
        let start = edit.page * LOOK_PAGE;
        for (index, row) in (start..total.min(start + LOOK_PAGE)).enumerate() {
            if row == 0 {
                widgets.push(look_row(
                    "appearance/default",
                    row_y(index),
                    "DEFAULT",
                    UiIntent::CacAppearancePick(String::new()),
                ));
                let worn = if current.is_empty() { " · WORN" } else { "" };
                widgets.push(note(
                    "appearance/default/note",
                    index,
                    &format!("{}{worn}", if zombies { "ONE OF THE MAP'S FOUR" } else { "THE MAP'S TEAM SOLDIER" }),
                ));
                continue;
            }
            let family = &groups[row - 1];
            let id = format!("appearance/family/{}", row - 1);
            widgets.push(look_row(
                &id,
                row_y(index),
                &family.name.to_ascii_uppercase(),
                UiIntent::CacAppearanceFamily((row - 1) as u32),
            ));
            let mut games: Vec<&str> = family
                .outfits
                .iter()
                .map(|outfit| outfits::game_title(outfit.game))
                .collect();
            games.sort_unstable();
            games.dedup();
            let count = match family.outfits.len() {
                1 => family.outfits[0].faction.label().to_ascii_uppercase(),
                n => format!("{n} VARIANTS"),
            };
            let worn = if family.outfits.iter().any(|outfit| outfit.key == current) {
                " · WORN"
            } else {
                ""
            };
            let favourite = family
                .outfits
                .iter()
                .map(|outfit| favourite_note(&outfit.key))
                .find(|note| !note.is_empty())
                .unwrap_or("");
            widgets.push(note(
                &format!("{id}/note"),
                index,
                &format!(
                    "{} · {count} · {}{worn}{favourite}",
                    family.section.label().to_ascii_uppercase(),
                    games.join("/")
                ),
            ));
        }
        if groups.is_empty() {
            let message = if catalog.outfits.is_empty() {
                match assets::sandbox::skins::index_progress() {
                    Some((done, all)) => format!("INDEXING SOLDIERS {done}/{all}"),
                    None => "NO OUTFITS INSTALLED".to_owned(),
                }
            } else if edit.kind == KINDS.len() - 1 && edit.query.is_empty() {
                "NO FAVORITES YET: WEAR ONE, THEN FAVORITE".to_owned()
            } else {
                "NO OUTFITS MATCH".to_owned()
            };
            widgets.push(note("appearance/empty", 1, &message));
        }
    }
    let pages = total.div_ceil(LOOK_PAGE).max(1);
    if pages > 1 {
        let y = 416.0;
        let mut previous = button(
            "appearance/page_prev",
            LOOK_X + 8.0,
            y,
            80.0,
            20.0,
            "< PREV",
            vec![ScreenCmd::Emit(UiIntent::CacAppearancePage(-1))],
        );
        let mut next = button(
            "appearance/page_next",
            LOOK_X + 196.0,
            y,
            80.0,
            20.0,
            "NEXT >",
            vec![ScreenCmd::Emit(UiIntent::CacAppearancePage(1))],
        );
        for widget in [&mut previous, &mut next] {
            widget.style.font_enum = 3;
            widget.style.text_scale = 0.3;
        }
        widgets.push(previous);
        widgets.push(label(
            "appearance/page_count",
            LOOK_X + 96.0,
            y,
            96.0,
            20.0,
            0.3,
            &format!("{} / {pages}  (PG UP / DN)", edit.page + 1),
        ));
        widgets.push(next);
    }

    // The preview, right of the list.
    widgets.push(tinted_panel(
        "appearance/preview_bg",
        420.0,
        56.0,
        327.0,
        382.0,
        [0.0, 0.0, 0.0, 0.4],
    ));
    widgets.push(image(
        "appearance/preview",
        448.0,
        60.0,
        crate::look_preview::WIDTH as f32 * 0.9,
        crate::look_preview::HEIGHT as f32 * 0.9,
        crate::look_preview::LOOK_PREVIEW_STEM,
    ));
    let mut hint = label(
        "appearance/preview_hint",
        430.0,
        60.0,
        200.0,
        16.0,
        0.22,
        "RIGHT-DRAG OR Q / E TO TURN",
    );
    hint.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    widgets.push(hint);
    let mut favourite = look_control(
        "appearance/favourite",
        430.0,
        418.0,
        180.0,
        if current.is_empty() {
            "FAVORITE: -"
        } else if favourites.iter().any(|kept| kept == current) {
            "FAVORITE: YES"
        } else {
            "FAVORITE: NO"
        },
        UiIntent::CacAppearanceFavourite,
    );
    favourite.help = Some("Keep the outfit worn here in TYPE: FAVORITES, or let it go.".into());
    widgets.push(favourite);
    widgets.push(look_control(
        "appearance/spin",
        640.0,
        418.0,
        100.0,
        if scratch.look_still {
            "SPIN: OFF"
        } else {
            "SPIN: ON"
        },
        UiIntent::CacAppearanceSpin,
    ));

    widgets.push(button(
        "appearance/back",
        40.0,
        446.0,
        160.0,
        20.0,
        "BACK - ESC",
        vec![ScreenCmd::Back],
    ));
    for widget in &mut widgets {
        widget.style.canvas = crate::model::Canvas::Wide;
    }
    Screen {
        id: crate::appearance::SCREEN.into(),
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

/// A list row of the Appearance menu.
fn look_row(id: &str, y: f32, caption: &str, intent: UiIntent) -> Widget {
    let mut row = button(
        id,
        LOOK_X,
        y,
        LOOK_W,
        20.0,
        caption,
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(intent),
        ],
    );
    row.style.text_scale = LIST_SCALE;
    row.style.font_enum = 3;
    row.style.text_align_mode = 4;
    row.style.text_align_x = 8.0;
    row.style.background = "popup_button_selection_bar_short".into();
    row
}

/// A search or filter control of the Appearance menu.
fn look_control(id: &str, x: f32, y: f32, w: f32, caption: &str, intent: UiIntent) -> Widget {
    let mut control = button(id, x, y, w, 20.0, caption, vec![ScreenCmd::Emit(intent)]);
    control.style.text_scale = 0.28;
    control.style.font_enum = 3;
    control.style.text_align_x = 8.0;
    control.style.background = "popup_button_selection_bar_short".into();
    control
}

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use frame::ClientSet;

use assets::{
    GamesRoot, LoadProgress, LoadingPreviewSource, LocalizeCatalog, MatchLoadRequest,
    find_runtime_common_mp, find_zone_file, list_mp_maps, load_mp_localized_strings,
};

use crate::class_select::ClassSelectOverlayOpen;
use crate::layers::{UiLayer, UiLayers};
use crate::loading::{
    LoadingCamera, LoadingRoot, LoadingScreen, OverlayUiCamera, dismiss_loading_overlay,
};
use crate::menu::{MenuEnabled, MenuMapList, PendingMenuMap};
use frame::{AppScreen, LaunchIdentity, LaunchReport, MapLoadApproved, ReturnedToMenu};

fn launch_report(
    zone: String,
    common_mp: Result<std::path::PathBuf, String>,
    zone_ff: Result<std::path::PathBuf, String>,
    zone_alias: Option<String>,
) -> LaunchReport {
    LaunchReport {
        zone,
        common_mp,
        zone_ff,
        zone_alias,
        sim_gap: "map loading has not reached clipmap yet",
        prediction_metrics: None,
        world_report: vec!["queued background zone walk".into()],
    }
}

fn resolve_zone(
    games: &assets::GamesRoot,
    requested: &str,
) -> (
    String,
    Result<std::path::PathBuf, String>,
    Result<std::path::PathBuf, String>,
    Option<String>,
    String,
) {
    let found = find_zone_file(games, requested);
    let zone_alias = found.as_ref().ok().and_then(|z| z.alias_note.clone());
    let requested_lc = requested.trim().to_ascii_lowercase();
    let (parsed_game, requested_stem) = assets::split_zone_key(&requested_lc);
    let zone = found
        .as_ref()
        .ok()
        .map(|z| z.zone_name.clone())
        .unwrap_or_else(|| requested_stem.to_owned());
    let zone_ff = found
        .as_ref()
        .map(|z| z.path.clone())
        .map_err(|e| e.clone());
    let common_mp = match &zone_ff {
        Ok(path) => find_runtime_common_mp(games, path).map(|z| z.path),
        Err(e) => Err(e.clone()),
    };
    let game = parsed_game.or_else(|| {
        found
            .as_ref()
            .ok()
            .and_then(|z| assets::zone_game_for_path(&z.path))
    });
    let title = zone_ff
        .is_ok()
        .then(|| requested_lc.strip_prefix("codol:"))
        .flatten()
        .and_then(assets::codol_text::map_name)
        .unwrap_or_else(|| assets::map_load_title(&requested_lc, game));
    (zone, zone_ff, common_mp, zone_alias, title)
}

fn insert_loading_chrome(
    commands: &mut Commands,
    progress: LoadProgress,
    title: String,
    zone: &str,
    zone_ff: Result<std::path::PathBuf, String>,
    request_id: u64,
    mode: gamemode_iw4::GameModeKind,
    zombies: bool,
) {
    let (title, mode) = if assets::sandbox::is_sandbox_zone(zone) {
        (zone.to_owned(), gamemode_iw4::GameModeKind::Sandbox)
    } else {
        (title, mode)
    };
    let mode = if assets::minecraft_map::is_minecraft_load(zone) {
        "MINECRAFT".to_owned()
    } else if zombies {
        assets::codol_text::tr("ZOMBIES").to_owned()
    } else {
        assets::codol_text::tr(mode.display_name()).to_owned()
    };
    commands.insert_resource(LoadingScreen::new(progress, title, mode));
    if let Ok(path) = zone_ff {
        commands.insert_resource(LoadingPreviewSource {
            path,
            map_name: zone.to_owned(),
            request_id,
        });
    }
    commands.insert_resource({
        let mut layers = UiLayers::default();
        layers.show_only([UiLayer::Loading, UiLayer::Overlay]);
        layers
    });
}

pub(crate) fn begin_map_from_menu(
    mut commands: Commands,
    mut pending: ResMut<PendingMenuMap>,
    mut swap: ResMut<session::SessionSwapRequest>,
    mut game_setup: ResMut<crate::menu::GameSetupDraft>,
    mut lobby_bots: ResMut<PendingLobbyBots>,
    mut lobby_teams: ResMut<LobbyTeams>,
    mut ssx: Option<ResMut<frame::SsxMode>>,
) {
    let Some(requested) = pending.0.take() else {
        return;
    };
    commands.insert_resource(game_setup.selected_mode);
    // Zombies is picked on its own screen and never stays in Game Setup.
    let zombies = game_setup.selected_mode.is_zombies();
    if zombies {
        game_setup.selected_mode = crate::menu::GameSetupDraft::default().selected_mode;
    }
    // The main menu's SSX: its map as Sandbox, on the board at the run.
    let ssx_run = requested.starts_with("ssx:");
    let requested = match requested.strip_prefix("ssx:") {
        Some(zone) => {
            if let Some(mode) = sim::HostGameModeSelection::from_token("sandbox") {
                commands.insert_resource(mode);
            }
            if let Some(ssx) = ssx.as_deref_mut() {
                ssx.launch = true;
            }
            zone.to_owned()
        }
        None => requested,
    };
    // Game Setup's limits, read by the match bootstrap on this machine.
    sim::rules::set_lobby_limits(sim::rules::LobbyLimits {
        score_limit: game_setup.score_limit(),
        time_limit_minutes: game_setup.time_limit_minutes(),
    });
    sim::rules::set_zombies_start(if zombies {
        (game_setup.zombies_round(), game_setup.zombies_points())
    } else {
        sim::rules::ZOMBIES_START
    });
    sim::rules::set_zombies_pistol(
        game_setup.zombies_pistol(&requested).filter(|_| zombies).map(|(gun, _)| gun),
    );
    sim::rules::set_bot_custom_models(game_setup.bot_models);
    match swap.request_zone(requested.clone()) {
        Ok(id) => {
            // The lobby's Game Setup picks how many bots join the match.
            // The SSX course is ridden alone: no bots on the mountain.
            lobby_bots.0 = Some((id, if ssx_run || zombies { 0 } else { game_setup.bot_count }));
            lobby_teams.pending = (!ssx_run
                && !zombies
                && game_setup.selected_mode.kind().is_team()
                && (game_setup.team != 0 || game_setup.bot_teams != 0))
                .then_some((id, game_setup.team, game_setup.bot_teams));
            lobby_teams.active = None;
            diag::info!(Ui, "menu: loading {requested} (swap #{id})");
        }
        Err(error) => diag::warn!(Ui, "menu: load `{requested}` refused — {error}"),
    }
}

/// Keeps Game Setup's "Bot Models" and the saved `bot_models` setting in
/// step: a Game Setup toggle is saved, a loaded (or edited) setting shows in
/// Game Setup, and either one reaches the bots, also for a map loaded from
/// the command line rather than the menu.
fn sync_bot_models_setting(
    setup: Option<ResMut<crate::menu::GameSetupDraft>>,
    settings: Option<ResMut<frame::GameSettings>>,
    mut shown: Local<Option<bool>>,
) {
    let Some(mut settings) = settings else {
        return;
    };
    if let Some(mut setup) = setup {
        if shown.is_some_and(|shown| shown != setup.bot_models) {
            if settings.bot_models != setup.bot_models {
                settings.bot_models = setup.bot_models;
            }
        } else if setup.bot_models != settings.bot_models {
            setup.bot_models = settings.bot_models;
        }
        *shown = Some(setup.bot_models);
    }
    if sim::rules::bot_custom_models() != settings.bot_models {
        sim::rules::set_bot_custom_models(settings.bot_models);
    }
    outfits::set_bot_pool(
        settings.bot_model_games,
        settings.bot_model_faction,
        settings.bot_model_kind,
        settings.bot_model_pack,
    );
}

#[derive(Resource, Default)]
pub(crate) struct PendingLobbyBots(Option<(u64, u32)>);

/// Game Setup's team picks for a team match: carried out over the first
/// seconds of the match with Change Team, as the players and bots join.
#[derive(Resource, Default)]
pub(crate) struct LobbyTeams {
    /// The swap the picks are for, your team (0 auto, 1 Allies, 2 Axis),
    /// and the bots' (0 balanced, 1 against you, 2 with you).
    pending: Option<(u64, u8, u8)>,
    active: Option<ActiveLobbyTeams>,
}

struct ActiveLobbyTeams {
    since: std::time::Instant,
    team: u8,
    bot_teams: u8,
    asked: std::collections::HashMap<sim::ClientId, std::time::Instant>,
}

/// How long after the match is installed the picks are held to: past it,
/// rounds that swap sides and players' own Change Team are left alone.
const LOBBY_TEAMS_WINDOW: std::time::Duration = std::time::Duration::from_secs(20);

fn enforce_lobby_teams(
    mut teams: ResMut<LobbyTeams>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    roster: Res<bots::BotRoster>,
    mut actions: ResMut<net::ClientActionInbox>,
    request_ids: Option<ResMut<net::ActionRequestIds>>,
) {
    let Some(active) = teams.active.as_mut() else {
        return;
    };
    if active.since.elapsed() > LOBBY_TEAMS_WINDOW {
        teams.active = None;
        return;
    }
    let (Some(snap), Some(mut ids)) = (presented.snapshot(), request_ids) else {
        return;
    };
    let team_of = |id: sim::ClientId| snap.meta.for_client(id).map(|meta| meta.client_state_team);
    let sides = [entity_iw4::TEAM_ALLIES, entity_iw4::TEAM_AXIS];
    let Some(mine) = team_of(local.0).filter(|team| sides.contains(team)) else {
        return;
    };
    let other = |team: i32| {
        if team == entity_iw4::TEAM_ALLIES {
            entity_iw4::TEAM_AXIS
        } else {
            entity_iw4::TEAM_ALLIES
        }
    };
    let my_wanted = match active.team {
        1 => entity_iw4::TEAM_ALLIES,
        2 => entity_iw4::TEAM_AXIS,
        _ => mine,
    };
    let mut wanted = vec![(local.0, my_wanted)];
    if active.bot_teams != 0 {
        let bot_team = if active.bot_teams == 1 {
            other(my_wanted)
        } else {
            my_wanted
        };
        wanted.extend(roster.bots.iter().map(|bot| (bot.id, bot_team)));
    }
    for (id, want) in wanted {
        let Some(team) = team_of(id).filter(|team| sides.contains(team)) else {
            continue;
        };
        if team == want
            || active
                .asked
                .get(&id)
                .is_some_and(|at| at.elapsed().as_secs_f32() < 2.0)
        {
            continue;
        }
        active.asked.insert(id, std::time::Instant::now());
        let request_id = ids.allocate();
        match actions.push(id, sim::ClientAction::ChangeTeam { request_id }) {
            Ok(()) => diag::info!(Ui, "lobby teams: client {} to team {want}", id.0),
            Err(error) => diag::warn!(Ui, "lobby teams: client {} not moved — {error}", id.0),
        }
    }
}

fn install_lobby_bots(
    mut installed: MessageReader<frame::MatchInstalled>,
    mut pending: ResMut<PendingLobbyBots>,
    mut queue: ResMut<bots::BotAddQueue>,
    mut teams: ResMut<LobbyTeams>,
) {
    for fact in installed.read() {
        if let Some((id, team, bot_teams)) = teams.pending
            && id == fact.request_id
        {
            teams.pending = None;
            teams.active = Some(ActiveLobbyTeams {
                since: std::time::Instant::now(),
                team,
                bot_teams,
                asked: Default::default(),
            });
        }
        if let Some((id, count)) = pending.0
            && id == fact.request_id
        {
            pending.0 = None;
            // Minecraft, and the SSX course (ridden alone), get no bots.
            let count = if assets::minecraft_map::is_minecraft_load(&fact.zone)
                || fact.zone == frame::SSX_MENU_ZONE
            {
                0
            } else {
                count
            };
            if count > 0 {
                queue.push(count);
            }
            diag::info!(Ui, "local lobby: installed {} with {count} bots", fact.zone);
        }
    }
}

pub(crate) fn begin_load_from_session(
    mut commands: Commands,
    mut approved: MessageReader<MapLoadApproved>,
    mut menu_enabled: ResMut<MenuEnabled>,
    mut app_screen: ResMut<AppScreen>,
    mut class_overlay: ResMut<ClassSelectOverlayOpen>,
    identity: Option<ResMut<LaunchIdentity>>,
    loading: Option<Res<LoadingScreen>>,
    request: Option<Res<MatchLoadRequest>>,
    abort: Option<Res<assets::MatchLoadAbort>>,
    mut window: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    mode: Option<Res<sim::HostGameModeSelection>>,
) {
    let Some(fact) = approved.read().last() else {
        return;
    };
    if abort.is_some_and(|abort| abort.0 == fact.request_id) {
        return;
    }
    let Some(mut identity) = identity else {
        return;
    };
    let games = assets::GamesRoot(identity.games_root.clone());
    let (zone, zone_ff, common_mp, zone_alias, loading_title) = resolve_zone(&games, &fact.zone);
    if loading.as_ref().is_some_and(|s| s.title() == loading_title) {
        return;
    }
    let probe = launch_report(zone.clone(), common_mp, zone_ff.clone(), zone_alias);
    let progress = request
        .as_ref()
        .filter(|r| r.request_id == fact.request_id)
        .map(|r| r.progress.clone())
        .unwrap_or_default();

    identity.zone = zone.clone();
    if let Ok(mut window) = window.single_mut() {
        window.title = format!("{} — {zone}", diag::edition::title());
    }
    menu_enabled.0 = false;
    class_overlay.0 = false;
    *app_screen = AppScreen::Loading;
    commands.insert_resource(probe);
    insert_loading_chrome(
        &mut commands,
        progress,
        loading_title,
        &zone,
        zone_ff,
        fact.request_id,
        mode.as_ref().map_or_else(sim::host_game_mode_kind, |mode| mode.kind()),
        mode.is_some_and(|mode| mode.is_zombies()),
    );
    diag::info!(
        Ui,
        "session: loading overlay `{zone}` (swap #{})",
        fact.request_id
    );
}

pub(crate) fn restore_menu_on_return(
    mut commands: Commands,
    mut returned: MessageReader<ReturnedToMenu>,
    mut menu_enabled: ResMut<MenuEnabled>,
    mut class_overlay: ResMut<ClassSelectOverlayOpen>,
    mut maps: ResMut<MenuMapList>,
    identity: Option<Res<LaunchIdentity>>,
    mut app_screen: ResMut<AppScreen>,
    chrome: Query<Entity, Or<(With<LoadingRoot>, With<LoadingCamera>)>>,
    overlay_cams: Query<Entity, With<OverlayUiCamera>>,
    mut stack: ResMut<crate::RetailMenuStack>,
    mut focus: ResMut<crate::Focus>,
    mut pending_bots: ResMut<PendingLobbyBots>,
    mut window: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    let Some(fact) = returned.read().last() else {
        return;
    };
    pending_bots.0 = None;
    class_overlay.0 = false;
    if let Some(index) = stack.names.iter().position(|name| name == "ingame_options") {
        stack.names.truncate(index);
    }
    // Future Warfare returns to its lobby (or its multiplayer menu when no
    // match ran); jmod returns to wherever the menu was left.
    if diag::edition::is_future_warfare() {
        stack.names = if fact.had_world {
            vec!["main".into(), "multiplayer".into(), "game_lobby".into()]
        } else {
            vec!["main".into(), "multiplayer".into()]
        };
        focus.widget = None;
    }
    if let Ok(mut window) = window.single_mut() {
        window.title = diag::edition::title().into();
    }
    *app_screen = AppScreen::MainMenu;
    menu_enabled.0 = true;

    dismiss_loading_overlay(&mut commands, chrome.iter(), overlay_cams.iter(), false);
    if maps.0.is_empty() {
        if let Some(identity) = identity {
            maps.0 = list_mp_maps(&assets::GamesRoot(identity.games_root.clone()))
                .into_iter()
                .filter(|map| diag::edition::lists_map(map))
                .collect();
        }
    }
    diag::info!(
        Ui,
        "session: main menu enabled ({}, {} maps listed)",
        diag::edition::title(),
        maps.0.len()
    );
    diag::lifecycle_boundary("menu_interactive", "");
}

#[derive(Resource)]
struct MenuStringsPrepare(Task<Option<LocalizeCatalog>>);

fn start_menu_strings_prepare(
    loc: Res<LocalizeCatalog>,
    running: Option<Res<MenuStringsPrepare>>,
    root: Option<Res<crate::UiAssetRoot>>,
    loading: (
        Option<Res<assets::MatchLoadBusy>>,
        Option<Res<MatchLoadRequest>>,
        Option<Res<assets::MatchLoadAccepted>>,
        Option<Res<assets::PreparedMatchReady>>,
    ),
    mut commands: Commands,
) {
    if !loc.is_empty() || running.is_some() {
        return;
    }
    let (busy, request, accepted, ready) = loading;
    if busy.is_some_and(|busy| busy.0) || request.is_some() || accepted.is_some() || ready.is_some()
    {
        return;
    }
    let Some(root) = root.as_ref().and_then(|root| root.0.clone()) else {
        return;
    };
    let task = AsyncComputeTaskPool::get().spawn(async move {
        match load_mp_localized_strings(&GamesRoot(root), "iw4:code_post_gfx_mp") {
            Ok(catalog) => Some(catalog),
            Err(error) => {
                diag::warn!(Ui, "menu: localize: {error}");
                None
            }
        }
    });
    commands.insert_resource(MenuStringsPrepare(task));
}

fn install_menu_strings_prepare(
    mut prepare: Option<ResMut<MenuStringsPrepare>>,
    mut loc: ResMut<LocalizeCatalog>,
    mut commands: Commands,
) {
    let Some(prepare) = prepare.as_deref_mut() else {
        return;
    };
    let Some(built) = future::block_on(future::poll_once(&mut prepare.0)) else {
        return;
    };
    commands.remove_resource::<MenuStringsPrepare>();
    let Some(built) = built else {
        return;
    };
    diag::info!(Ui, "menu: {} localize keys resident", built.len());
    loc.absorb(built);
}

/// Test hook: `JMOD_MENU_START=iw3:mp_shipment,iw5:mp_hillside_ss` starts
/// each map in turn through the menu's own path (Game Setup → `PendingMenuMap`
/// → lobby bots), once the main menu is up with no match, as a Start Game
/// click would. `JMOD_MENU_START_BOTS` is the lobby bot count (default 9).
/// Scripts pair it with `--cmds 'wait world; spawn …; disconnect; …'`.
fn scripted_menu_start(
    mut queue: Local<Option<std::collections::VecDeque<String>>>,
    mut settled: Local<u32>,
    menu_enabled: Res<MenuEnabled>,
    screen: Res<AppScreen>,
    mut pending: ResMut<PendingMenuMap>,
    mut setup: ResMut<crate::menu::GameSetupDraft>,
) {
    let queue = queue.get_or_insert_with(|| {
        std::env::var("JMOD_MENU_START")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|z| !z.is_empty())
            .map(str::to_owned)
            .collect()
    });
    if queue.is_empty() {
        return;
    }
    if !menu_enabled.0 || *screen != AppScreen::MainMenu || pending.0.is_some() {
        *settled = 0;
        return;
    }
    // A few frames of a quiet main menu, as a player would see before clicking.
    *settled += 1;
    if *settled < 90 {
        return;
    }
    *settled = 0;
    let Some(zone) = queue.pop_front() else {
        return;
    };
    // `JMOD_MENU_START_MODE=gun` starts it in another mode (Gun Game, with
    // Game Setup's saved ladder).
    setup.selected_mode = std::env::var("JMOD_MENU_START_MODE")
        .ok()
        .as_deref()
        .and_then(sim::HostGameModeSelection::from_token)
        .unwrap_or(sim::HostGameModeSelection::ALL[0]);
    setup.bot_count = std::env::var("JMOD_MENU_START_BOTS")
        .ok()
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(9);
    // `JMOD_MENU_START_ZOMBIES=2,3`: Zombies' first round and starting points,
    // by their place in Game Setup.
    if let Some((round, points)) = std::env::var("JMOD_MENU_START_ZOMBIES")
        .ok()
        .and_then(|steps| steps.split_once(',').map(|(r, p)| (r.parse().ok(), p.parse().ok())))
    {
        setup.zombies_round_step = round.unwrap_or(0);
        setup.zombies_points_step = points.unwrap_or(0);
    }
    // `JMOD_MENU_START_PISTOL=python_zm`.
    setup.zombies_pistol = std::env::var("JMOD_MENU_START_PISTOL")
        .ok()
        .and_then(|gun| sim::rules::start_pistols(&zone).map(|(name, _)| name).find(|name| *name == gun));
    diag::info!(
        Ui,
        "menu-start: Start Game `{zone}` ({}, {} bots)",
        setup.selected_mode.display_name(),
        setup.bot_count
    );
    pending.0 = Some(zone);
}

/// The last map load that failed and sent the player back to the menu, shown
/// on the game lobby until the next load starts.
pub(crate) static LAST_MAP_LOAD_FAILURE: std::sync::Mutex<Option<String>> =
    std::sync::Mutex::new(None);

pub(crate) fn last_map_load_failure() -> Option<String> {
    LAST_MAP_LOAD_FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

fn remember_map_load_failure(
    mut failed: MessageReader<frame::MapLoadFailed>,
    mut approved: MessageReader<MapLoadApproved>,
) {
    let mut slot = LAST_MAP_LOAD_FAILURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if approved.read().last().is_some() {
        *slot = None;
    }
    if let Some(fact) = failed.read().last() {
        *slot = Some(format!("{}: {}", fact.zone, fact.error));
    }
}

pub(crate) fn register_menu_load_systems(app: &mut App) {
    app.add_systems(Update, remember_map_load_failure.in_set(ClientSet::Ui));
    app.init_resource::<PendingLobbyBots>()
        .init_resource::<LobbyTeams>()
        .add_message::<ReturnedToMenu>()
        .add_systems(
            Update,
            (install_lobby_bots, enforce_lobby_teams)
                .chain()
                .in_set(ClientSet::Ui),
        )
        .add_systems(
            Update,
            (
                scripted_menu_start,
                sync_bot_models_setting,
                begin_map_from_menu,
            )
                .chain()
                .in_set(ClientSet::Ui),
        )
        .add_systems(
            Update,
            crate::retail_menu::sync_frontend_music
                .after(begin_map_from_menu)
                .in_set(ClientSet::Ui),
        )
        .add_systems(
            Update,
            (
                begin_load_from_session,
                restore_menu_on_return.after(begin_load_from_session),
                start_menu_strings_prepare,
                install_menu_strings_prepare.after(start_menu_strings_prepare),
            )
                .after(assets::MapLoadApproval)
                .before(assets::MatchLoadDispatch)
                .in_set(ClientSet::Load),
        );
}

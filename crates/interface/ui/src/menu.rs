use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use frame::ClientSet;

use crate::GameUiFont;
use crate::class_setup::{ClassLoadoutCatalog, ClassSetupScratch};
use crate::class_store::{
    ClassStoreFile, SessionClassStore, load_class_store, save_class_store, sync_host_class_loadouts,
};
use crate::nav::{
    ActivatePulse, Focus, Hover, MenuShellCmd, PointerActivation, drive_control_axes,
    paint_focus_help, paint_selection_bars, play_focus_sound, sync_hover_and_nav,
};
use crate::options::{
    BindingView, OptionsState, drive_options_navigation, sync_display_resolutions,
    sync_options_entry,
};
use crate::retail_menu::{
    RetailMenuStack, ensure_main_open, handle_menu_back, handle_retail_clicks, spawn_retail_shell,
    window_size,
};

use assets::{LocalizeCatalog, MenuCatalog};
use frame::UiPlayMusic;

#[derive(Resource, Clone, Debug, Default)]
pub struct MenuMapList(pub Vec<String>);

#[derive(Resource, Clone, Debug, Default)]
pub struct MenuBackground(pub Option<Handle<Image>>);

#[derive(Resource)]
pub struct PendingMenuBgPixels(pub (u32, u32, Vec<u8>));

#[derive(Resource, Debug, Default)]
pub struct PendingMenuMap(pub Option<String>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamePrivacy {
    #[default]
    Private,
    Public,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameLobbyRole {
    #[default]
    Host,
    Member,
}

#[derive(Resource, Debug)]
pub struct GameSetupDraft {
    pub privacy: GamePrivacy,
    pub role: GameLobbyRole,
    pub selected_map: Option<String>,
    pub previewed_map: Option<String>,
    pub map_page: usize,
    pub selected_mode: sim::HostGameModeSelection,
    pub bot_count: u32,
    /// The map picked on a Sandbox map list: START (or picking it again)
    /// loads it.
    pub sandbox_pick: Option<String>,
    /// The map picker's open tab (an index into `MAP_TABS`); `None` opens
    /// on the picked map's game.
    pub map_tab: Option<usize>,
    /// Game Setup: 0 auto-assign, 1 Allies, 2 Axis (team modes).
    pub team: u8,
    /// Game Setup: 0 balanced, 1 every bot against you, 2 every bot with
    /// you (team modes).
    pub bot_teams: u8,
    /// Game Setup: an index into [`SCORE_STEPS`].
    pub score_step: u8,
    /// Game Setup: an index into [`TIME_STEPS`].
    pub time_step: u8,
    /// Game Setup: bots wear random custom player models.
    pub bot_models: bool,
    /// Game Setup's Gun Game choices (saved as they change).
    pub gun_game: crate::GunGameSetup,
    /// Game Setup's saved presets.
    pub presets: crate::match_presets::MatchPresets,
    /// The map picked in Zombies' lobby.
    pub zombies_map: Option<String>,
    /// Zombies' setup: indexes into [`ZOMBIES_ROUNDS`] and [`ZOMBIES_POINTS`].
    pub zombies_round_step: u8,
    pub zombies_points_step: u8,
    /// The gun picked to start with (`None`: the map's own).
    pub zombies_pistol: Option<&'static str>,
    /// Create Game's map while Zombies' lobby is open.
    pub(crate) map_aside: Option<Option<String>>,
}

/// The rounds a Zombies match may start on.
pub const ZOMBIES_ROUNDS: [u16; 7] = [1, 5, 10, 15, 20, 25, 30];
/// The points everyone may start with.
pub const ZOMBIES_POINTS: [i32; 6] = [500, 1_500, 5_000, 10_000, 25_000, 50_000];

/// Score limit choices, as a share of the mode's own (0: unlimited); the
/// first keeps the mode's (or map's) limit.
pub const SCORE_STEPS: [Option<f32>; 6] = [None, Some(0.5), Some(1.5), Some(2.0), Some(3.0), Some(0.0)];
/// Time limit choices in minutes (0: unlimited); the first keeps the mode's.
pub const TIME_STEPS: [Option<u32>; 8] = [None, Some(5), Some(10), Some(15), Some(20), Some(30), Some(60), Some(0)];
/// Bot count choices, cycled by Game Setup's BOTS row.
pub const BOT_STEPS: [u32; 11] = [0, 1, 2, 3, 4, 5, 7, 9, 11, 13, 17];

impl GameSetupDraft {
    /// The score limit Game Setup asks for (`None`: the mode's own).
    pub fn score_limit(&self) -> Option<i32> {
        let share = SCORE_STEPS.get(usize::from(self.score_step)).copied().flatten()?;
        let base = sim::rules::default_score_limit(self.selected_mode.kind());
        (base > 0).then(|| (base as f32 * share).round() as i32)
    }

    pub fn zombies_round(&self) -> u16 {
        ZOMBIES_ROUNDS[usize::from(self.zombies_round_step) % ZOMBIES_ROUNDS.len()]
    }

    pub fn zombies_points(&self) -> i32 {
        ZOMBIES_POINTS[usize::from(self.zombies_points_step) % ZOMBIES_POINTS.len()]
    }

    /// The gun picked to start with, when `map` has it, and its name.
    pub fn zombies_pistol(&self, map: &str) -> Option<(&'static str, &'static str)> {
        sim::rules::start_pistols(map).find(|(gun, _)| Some(*gun) == self.zombies_pistol)
    }

    pub(crate) fn step_zombies_pistol(&mut self, map: &str, forward: bool) {
        let all: Vec<_> = std::iter::once(None)
            .chain(sim::rules::start_pistols(map).map(|(gun, _)| Some(gun)))
            .collect();
        let now = self.zombies_pistol(map).map(|(gun, _)| gun);
        let at = all.iter().position(|gun| *gun == now).unwrap_or(0);
        let step = if forward { 1 } else { all.len() - 1 };
        self.zombies_pistol = all[(at + step) % all.len()];
    }

    pub fn time_limit_minutes(&self) -> Option<u32> {
        TIME_STEPS.get(usize::from(self.time_step)).copied().flatten()
    }
}

impl Default for GameSetupDraft {
    fn default() -> Self {
        Self {
            privacy: GamePrivacy::Private,
            role: GameLobbyRole::Host,
            selected_map: None,
            previewed_map: None,
            map_page: 0,
            map_tab: None,
            // Future Warfare's lobby always opens on Free-for-all; jmod
            // starts on the launch's `JMOD_GAMETYPE`.
            selected_mode: if diag::edition::is_future_warfare() {
                sim::HostGameModeSelection::from_token("dm").unwrap()
            } else {
                sim::HostGameModeSelection::from_env()
            },
            bot_count: 2,
            sandbox_pick: None,
            team: 0,
            bot_teams: 0,
            score_step: 0,
            time_step: 0,
            bot_models: false,
            gun_game: crate::GunGameSetup::default(),
            presets: crate::match_presets::MatchPresets::load(),
            zombies_map: None,
            zombies_round_step: 0,
            zombies_points_step: 0,
            zombies_pistol: None,
            map_aside: None,
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuEnabled(pub bool);

impl Default for MenuEnabled {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Component)]
pub(crate) struct MenuRoot;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShellRevision(pub u64);

pub(crate) struct MenuPlugin;

#[derive(Resource, Default)]
struct SourceMenuArt {
    catalog: Option<MenuCatalog>,
    task: Option<bevy::tasks::Task<(MenuCatalog, Vec<String>)>>,
}

fn sync_source_menu_art(
    enabled: Res<MenuEnabled>,
    mut source: ResMut<SourceMenuArt>,
    mut catalog: ResMut<MenuCatalog>,
) {
    use bevy::tasks::futures_lite::future;
    // NX1's own menu art dresses Future Warfare's menus, and jmod's when the
    // Future Warfare menu theme is picked.
    if !enabled.0
        || !(diag::edition::is_future_warfare() || crate::menu_theme::wants_nx1_art())
    {
        return;
    }
    if source.catalog.is_none() && source.task.is_none() {
        source.task = Some(assets::load_pool().spawn(async { assets::nx1_map::ui::load() }));
    }
    if let Some(task) = source.task.as_mut()
        && let Some((art, report)) = future::block_on(future::poll_once(task))
    {
        for line in report {
            diag::info!(Ui, "{line}");
        }
        source.catalog = Some(art);
        source.task = None;
    }
    if let Some(art) = source.catalog.as_ref()
        && let Some(key) = art.zone_images.keys().next()
        && !catalog.zone_images.contains_key(key)
    {
        catalog.absorb(art.clone());
    }
}

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuMapList>()
            .init_resource::<SourceMenuArt>()
            .init_resource::<crate::menu_theme::ThemeArt>()
            .init_resource::<MenuBackground>()
            .init_resource::<PendingMenuMap>()
            .init_resource::<GameSetupDraft>()
            .init_resource::<MenuEnabled>()
            .init_resource::<ClassSetupScratch>()
            .init_resource::<ClassLoadoutCatalog>()
            .init_resource::<frame::GameSettings>()
            .init_resource::<OptionsState>()
            .init_resource::<BindingView>()
            .init_resource::<ShellRevision>()
            .init_resource::<SessionClassStore>()
            .init_resource::<ClassStoreFile>()
            .init_resource::<frame::HostClassLoadouts>()
            .init_resource::<MenuCatalog>()
            .init_resource::<LocalizeCatalog>()
            .init_resource::<RetailMenuStack>()
            .init_resource::<crate::retail_menu::MenuFrontend>()
            .init_resource::<crate::retail_menu::MenuImageCache>()
            .init_resource::<Focus>()
            .init_resource::<Hover>()
            .init_resource::<ActivatePulse>()
            .init_resource::<PointerActivation>()
            .init_resource::<crate::nav::StepActivation>()
            .add_message::<MenuShellCmd>()
            .add_message::<crate::UiIntent>()
            .add_systems(Startup, upload_menu_background)
            .add_systems(Update, pause_solo_match.after(ClientSet::Ui))
            .add_systems(
                Update,
                (
                    (
                        crate::menu_theme::sync_menu_theme,
                        crate::menu_theme::sync_theme_art,
                        sync_class_select_shell,
                        tear_down_menu_when_disabled,
                        ensure_main_open,
                        sync_source_menu_art,
                        (follow_public_join, settle_lost_lobby)
                            .chain()
                            .run_if(resource_exists::<net::PendingMasterMenuAction>),
                        drive_game_map_pages,
                        (leave_sandbox_mode_in_create_game, keep_zombies_lobby).chain(),
                        sync_display_resolutions,
                        sync_options_entry,
                        sync_class_entry,
                        bump_shell_revision,
                        rebuild_menu_ui,
                        crate::render::animate_retail_widgets,
                        crate::nav::sync_pointer_input.run_if(gun_game_window_closed),
                        sync_hover_and_nav.run_if(gun_game_window_closed),
                        drive_options_navigation.run_if(gun_game_window_closed),
                        drive_control_axes.run_if(gun_game_window_closed),
                        sync_game_map_preview_from_focus,
                    )
                        .chain(),
                    (
                        paint_cac_preview,
                        paint_selection_bars,
                        paint_focus_help,
                        play_focus_sound,
                        handle_menu_back.run_if(gun_game_window_closed),
                        handle_retail_clicks.run_if(gun_game_window_closed),
                        drive_ingame_class,
                        crate::options::edit_player_name,
                        crate::class_setup::edit_class_name,
                        crate::appearance::edit_appearance_search,
                        crate::class_setup::drive_cac_pages,
                        crate::options::apply_option_intents,
                        crate::class_setup::apply_cac_intents,
                        crate::options::apply_window_settings,
                        load_class_store,
                        sync_host_class_loadouts,
                        save_class_store,
                    )
                        .chain(),
                )
                    .chain()
                    .in_set(ClientSet::Ui),
            );
    }
}

fn sync_class_entry(
    stack: Res<RetailMenuStack>,
    mut scratch: ResMut<ClassSetupScratch>,
    mut focus: ResMut<Focus>,
    mut previous_top: Local<Option<String>>,
) {
    let top = stack.names.last().cloned();
    if top.as_deref() == Some("class_setup") && previous_top.as_deref() != Some("class_setup") {
        scratch.reset_navigation();
        focus.widget = if scratch.slots.is_empty() {
            Some("class_setup/back".into())
        } else {
            Some(format!("class_setup/slot/{}", scratch.selected))
        };
    }
    // The Appearance menu keeps its state only while it is open.
    let appearance = Some(crate::appearance::SCREEN);
    if top.as_deref() == appearance && previous_top.as_deref() != appearance {
        let open = crate::UiIntent::CacAppearanceOpen;
        crate::appearance::apply_intent(&mut scratch, &open);
        focus.widget = crate::appearance::focus_after(&scratch, &open, None);
    } else if top.as_deref() != appearance && scratch.appearance.is_some() {
        scratch.appearance = None;
    }
    *previous_top = top;
}

fn map_picker_screen(stack: &RetailMenuStack) -> Option<&str> {
    match stack.names.last().map(String::as_str) {
        Some(name @ ("map_setup" | "game_map_select")) => Some(name),
        Some(name) if crate::screens::sandbox_category_of_screen(name).is_some() => Some(name),
        _ => None,
    }
}

/// The maps a picker screen lists: each Sandbox list has its own.
fn picker_maps(screen: &str, menu_maps: &[String]) -> Vec<String> {
    match crate::screens::sandbox_category_of_screen(screen) {
        Some(category) => crate::screens::sandbox_category_maps(menu_maps, category),
        None => crate::screens::offered_maps(menu_maps),
    }
}

fn sync_game_map_preview_from_focus(
    focus: Res<Focus>,
    stack: Res<RetailMenuStack>,
    maps: Res<MenuMapList>,
    mut setup: ResMut<GameSetupDraft>,
) {
    let Some(screen) = map_picker_screen(&stack) else {
        return;
    };
    let listed = picker_maps(screen, &maps.0);
    let Some(map) = focus
        .widget
        .as_deref()
        .and_then(|id| id.strip_prefix(screen)?.strip_prefix('/'))
        .filter(|map| listed.iter().any(|candidate| candidate == map))
    else {
        return;
    };
    if setup.previewed_map.as_deref() != Some(map) {
        setup.previewed_map = Some(map.to_owned());
    }
}

/// The Sandbox picker loads a map in Sandbox mode by selecting that mode;
/// jmod's Create Game then starts from Free-for-all again rather than
/// Sandbox. Future Warfare's lobby picks its mode outright.
fn leave_sandbox_mode_in_create_game(
    stack: Res<RetailMenuStack>,
    mut setup: ResMut<GameSetupDraft>,
) {
    if diag::edition::is_future_warfare() {
        return;
    }
    let creating = matches!(
        stack.names.last().map(String::as_str),
        Some(
            "lobby_game_setup"
                | "map_setup"
                | "game_mode_select"
                | "game_map_select"
                | "game_lobby"
        )
    );
    if creating
        && setup.selected_mode.kind() == gamemode_iw4::GameModeKind::Sandbox
        && let Some(dm) = sim::HostGameModeSelection::from_token("dm")
    {
        setup.selected_mode = dm;
    }
}

/// Zombies' lobby holds the mode and its own map in the setup the lobby code
/// shares; leaving it gives Create Game back its own.
fn keep_zombies_lobby(
    stack: Res<RetailMenuStack>,
    maps: Res<MenuMapList>,
    mut setup: ResMut<GameSetupDraft>,
) {
    use crate::screens::modes;
    let open = stack.names.iter().any(|name| modes::is_zombies_screen(name));
    if open && setup.role == GameLobbyRole::Host {
        if setup.map_aside.is_none() {
            let aside = setup.selected_map.clone().filter(|map| !assets::plays_zombies(map));
            setup.map_aside = Some(aside);
        }
        // A map picked in its list, else the one from last time.
        let picked = setup.selected_map.clone().filter(|map| assets::plays_zombies(map));
        if picked.is_some() && setup.zombies_map != picked {
            setup.zombies_map = picked;
        }
        let map = modes::zombies_map(&maps.0, Some(&setup));
        if setup.selected_map != map {
            setup.selected_map = map;
        }
        if !setup.selected_mode.is_zombies() {
            setup.selected_mode = sim::HostGameModeSelection::ZOMBIES;
        }
    } else if !open && setup.map_aside.is_some() {
        // Only touched when there is something to give back: a changed setup
        // redraws the whole menu, and a menu redrawn every frame takes no clicks.
        let aside = setup.map_aside.take().flatten();
        setup.selected_map = aside.clone();
        setup.previewed_map = aside;
        if setup.selected_mode.is_zombies() {
            setup.selected_mode = GameSetupDraft::default().selected_mode;
        }
    }
}

fn drive_game_map_pages(
    stack: Res<RetailMenuStack>,
    maps: Res<MenuMapList>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cmds: MessageReader<MenuShellCmd>,
    mut setup: ResMut<GameSetupDraft>,
) {
    // jmod's picker is a grid of tiles: left/right move between maps and
    // its PREV/NEXT buttons turn the page. Only Future Warfare's list pages
    // on left/right.
    if !diag::edition::is_future_warfare() {
        return;
    }
    let Some(screen) = map_picker_screen(&stack) else {
        return;
    };
    let mut step = 0isize;
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        step -= 1;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        step += 1;
    }
    for cmd in cmds.read() {
        match cmd {
            MenuShellCmd::Nav(crate::NavDir::Left) => step -= 1,
            MenuShellCmd::Nav(crate::NavDir::Right) => step += 1,
            _ => {}
        }
    }
    if step == 0 {
        return;
    }
    let page_count = crate::screens::game_map_page_count(&picker_maps(screen, &maps.0));
    if page_count > 0 {
        setup.map_page = (setup.map_page as isize + step).rem_euclid(page_count as isize) as usize;
    }
}

/// Back in the menus with the public lobby gone (the host quit, or this
/// player did): a member goes back to the list, a host's lobby is private
/// again. A moment's grace, as a lobby being opened has no bridge yet either.
fn settle_lost_lobby(
    time: Res<Time<Real>>,
    screen: Res<frame::AppScreen>,
    bridge: Option<Res<net::MasterBridge>>,
    mut stack: ResMut<RetailMenuStack>,
    mut action: ResMut<net::PendingMasterMenuAction>,
    mut setup: ResMut<GameSetupDraft>,
    mut gone_for: Local<f32>,
) {
    let ended = bridge.as_ref().is_none_or(|bridge| {
        matches!(
            bridge.state(),
            net::MasterBridgeState::Closed { .. } | net::MasterBridgeState::Left { .. }
        )
    });
    if !ended || setup.privacy != GamePrivacy::Public || *screen != frame::AppScreen::MainMenu {
        *gone_for = 0.0;
        return;
    }
    *gone_for += time.delta_secs();
    if *gone_for < 1.0 || action.0.is_some() {
        return;
    }
    *gone_for = 0.0;
    if bridge.is_some() {
        action.0 = Some(net::MasterMenuAction::LeaveLobby);
    }
    if setup.role == GameLobbyRole::Member
        && let Some(at) = stack.names.iter().position(|name| name == "game_lobby")
    {
        stack.names.truncate(at);
    }
    // The host's Zombies was never this player's own Create Game choice.
    if setup.role == GameLobbyRole::Member && setup.selected_mode.is_zombies() {
        setup.selected_mode = GameSetupDraft::default().selected_mode;
        setup.selected_map = None;
        setup.previewed_map = None;
    }
    setup.role = GameLobbyRole::Host;
    setup.privacy = GamePrivacy::Private;
}

fn follow_public_join(
    mut stack: ResMut<RetailMenuStack>,
    bridge: Option<Res<net::MasterBridge>>,
    mut action: ResMut<net::PendingMasterMenuAction>,
    mut setup: ResMut<GameSetupDraft>,
    mut saw_browser: Local<bool>,
) {
    let Some(bridge) = bridge else {
        return;
    };
    let state = bridge.state();
    if stack.names.last().map(String::as_str) == Some("find_lobbies") {
        *saw_browser = true;
        if let net::MasterBridgeState::Joined { map, mode, .. } = state {
            setup.privacy = GamePrivacy::Public;
            setup.role = GameLobbyRole::Member;
            setup.previewed_map = Some(map.clone());
            setup.selected_map = Some(map);
            if let Some(selection) = sim::HostGameModeSelection::from_token(&mode) {
                setup.selected_mode = selection;
            }
            stack.names.push("game_lobby".into());
        }
        return;
    }
    let in_flow = stack
        .names
        .iter()
        .any(|name| name == "find_lobbies" || name == "game_lobby" || name == crate::screens::modes::ZOMBIES_LOBBY);
    if in_flow {
        *saw_browser = true;
    }
    let joining = matches!(
        state,
        net::MasterBridgeState::Connecting { .. }
            | net::MasterBridgeState::Joining { .. }
            | net::MasterBridgeState::Failed { .. }
            | net::MasterBridgeState::Closed { .. }
            | net::MasterBridgeState::Left { .. }
    );
    if drop_abandoned_browser_join(*saw_browser, in_flow, joining) && action.0.is_none() {
        action.0 = Some(net::MasterMenuAction::LeaveLobby);
        *saw_browser = false;
    }
}

fn drop_abandoned_browser_join(saw_browser: bool, in_flow: bool, joining: bool) -> bool {
    saw_browser && !in_flow && joining
}

fn upload_menu_background(
    mut commands: Commands,
    pending: Option<Res<PendingMenuBgPixels>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(pending) = pending else {
        return;
    };
    let (width, height, pixels) = pending.0.clone();
    let size = bevy::render::render_resource::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new(
        size,
        bevy::render::render_resource::TextureDimension::D2,
        pixels,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::linear();
    let handle = images.add(image);
    commands.insert_resource(MenuBackground(Some(handle)));
    commands.remove_resource::<PendingMenuBgPixels>();
}

fn sync_class_select_shell(
    overlay: Res<crate::ClassSelectOverlayOpen>,
    highlight: Res<crate::ClassSelectHighlight>,
    mut enabled: ResMut<MenuEnabled>,
    mut stack: ResMut<RetailMenuStack>,
    mut focus: ResMut<Focus>,
    mut owned: Local<bool>,
) {
    if overlay.0 && !*owned {
        stack.names.clear();
        stack.names.push("ingame_class".into());
        focus.widget = Some(format!("class_setup/slot/{}", highlight.0));
        enabled.0 = true;
        *owned = true;
    } else if !overlay.0 && *owned {
        stack.names.clear();
        enabled.0 = false;
        *owned = false;
    }
}

/// The pause menu holds a solo Zombies, campaign or Sandbox game still
/// (`net::SoloPause`), once the player is in it. A match against bots goes on
/// behind it, as online.
fn pause_solo_match(
    enabled: Res<MenuEnabled>,
    screen: Option<Res<frame::AppScreen>>,
    presented: Option<Res<net::PresentedSnapshot>>,
    local: Option<Res<net::LocalPresentClient>>,
    pause: Option<ResMut<net::SoloPause>>,
) {
    let Some(mut pause) = pause else { return };
    let playing = enabled.0
        && screen.is_some_and(|screen| *screen == frame::AppScreen::InGame)
        && presented.zip(local).is_some_and(|(presented, local)| {
            presented.snapshot().is_some_and(|snapshot| {
                let alone = snapshot.meta.zombies.is_some()
                    || snapshot.meta.kind == gamemode_iw4::GameModeKind::Sandbox;
                alone
                    && snapshot.meta.phase == sim::MatchPhase::Playing
                    && snapshot
                        .meta
                        .for_client(local.0)
                        .is_some_and(|meta| meta.lifecycle == sim::ClientLifecycle::Alive)
            })
        });
    if pause.wanted != playing {
        pause.wanted = playing;
    }
}

fn tear_down_menu_when_disabled(
    enabled: Res<MenuEnabled>,
    mut commands: Commands,
    roots: Query<Entity, With<MenuRoot>>,
) {
    if enabled.0 || !enabled.is_changed() {
        return;
    }
    for entity in &roots {
        commands.entity(entity).despawn();
    }
}

#[derive(SystemParam)]
struct ShellExtras<'w> {
    scratch: Res<'w, ClassSetupScratch>,
    catalog: Res<'w, ClassLoadoutCatalog>,
    maps: Res<'w, MenuMapList>,
    bg: Res<'w, MenuBackground>,
    game_setup: Res<'w, GameSetupDraft>,
    browser: Option<Res<'w, net::MasterBrowser>>,
    master_intent: Option<Res<'w, net::MasterLaunchIntent>>,
    master_bridge: Option<Res<'w, net::MasterBridge>>,
    settings: Res<'w, frame::GameSettings>,
    options: Res<'w, OptionsState>,
    bindings: Res<'w, BindingView>,
    class_phase: Res<'w, crate::ClassSelectPhase>,
    class_status: Res<'w, crate::ClassSelectStatus>,
    class_store: Res<'w, SessionClassStore>,
    class_icons: Res<'w, crate::ClassSelectIconCache>,
}

fn window_layout_key(windows: &Query<&Window, With<PrimaryWindow>>) -> Option<(u32, u32, u32)> {
    windows.single().ok().map(|window| {
        (
            window.resolution.physical_width(),
            window.resolution.physical_height(),
            window.resolution.scale_factor().to_bits(),
        )
    })
}

/// The Gun Game window (egui) is drawn over the menu and does not stop the
/// menu's pointer: while it is open the menu takes no input.
fn gun_game_window_closed(setup: Res<GameSetupDraft>) -> bool {
    !setup.gun_game.editor_open
}

fn bump_shell_revision(
    extras: ShellExtras,
    menus: Res<MenuCatalog>,
    stack: Res<RetailMenuStack>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut revision: ResMut<ShellRevision>,
    mut last_window: Local<Option<Option<(u32, u32, u32)>>>,
    mut last_stack: Local<Vec<String>>,
    mut last_bridge: Local<Option<net::MasterBridgeState>>,
    mut last_browser: Local<Option<net::MasterBrowserSnapshot>>,
) {
    let window_key = window_layout_key(&windows);
    let window_changed = last_window.as_ref() != Some(&window_key);
    *last_window = Some(window_key);
    let stack_changed = *last_stack != stack.names;
    if stack_changed {
        last_stack.clone_from(&stack.names);
    }
    let bridge = extras.master_bridge.as_ref().map(|value| value.state());
    let browser = extras.browser.as_ref().map(|value| value.snapshot());
    let external_changed = *last_bridge != bridge
        || *last_browser != browser
        || extras
            .master_intent
            .as_ref()
            .is_some_and(|value| value.is_changed());
    *last_bridge = bridge;
    *last_browser = browser;
    if assets::level_stills::stills_arrived()
        || menus.is_changed()
        || extras.class_phase.is_changed()
        || extras.class_status.is_changed()
        || extras.class_store.is_changed()
        || extras.class_icons.is_changed()
        || extras.scratch.is_changed()
        || extras.catalog.is_changed()
        || extras.maps.is_changed()
        || extras.bg.is_changed()
        || extras.game_setup.is_changed()
        || stack_changed
        || extras.settings.is_changed()
        || extras.options.is_changed()
        || extras.bindings.is_changed()
        || window_changed
        || external_changed
    {
        revision.0 = revision.0.wrapping_add(1);
    }
}

fn rebuild_menu_ui(
    mut commands: Commands,
    enabled: Res<MenuEnabled>,
    extras: ShellExtras,
    font: Option<Res<GameUiFont>>,
    menus: Res<MenuCatalog>,
    loc: Res<LocalizeCatalog>,
    mut stack: ResMut<RetailMenuStack>,
    mut play_music: MessageWriter<UiPlayMusic>,
    mut paint: crate::retail_menu::RetailPaintCtx,
    revision: Res<ShellRevision>,
    roots: Query<Entity, With<MenuRoot>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut last: Local<Option<u64>>,
) {
    if !enabled.0 {
        *last = None;
        return;
    }
    let (win_w, win_h) = window_size(&windows);
    let browser = extras
        .browser
        .as_ref()
        .map(|browser| browser.snapshot())
        .unwrap_or_default();
    let browser_enabled = extras
        .master_intent
        .as_ref()
        .is_some_and(|intent| intent.browser_available());
    let bridge = extras.master_bridge.as_ref().map(|bridge| bridge.state());
    if last.as_ref() == Some(&revision.0) {
        return;
    }
    *last = Some(revision.0);
    let Some(font) = font else {
        diag::warn!(Ui, "menu: GameUiFont missing; shell UI skipped");
        return;
    };
    for entity in &roots {
        commands.entity(entity).despawn();
    }
    diag::info!(
        Ui,
        "menu: spawn retail stack (maps={}, bg={})",
        extras.maps.0.len(),
        extras.bg.0.is_some()
    );
    spawn_retail_shell(
        &mut commands,
        &menus,
        &loc,
        &mut stack,
        &font.0,
        extras.bg.0.clone(),
        &mut paint,
        win_w,
        win_h,
        &mut play_music,
        &extras.maps.0,
        Some(&extras.scratch),
        Some(&extras.catalog),
        Some(&extras.game_setup),
        Some(&extras.settings),
        Some(&extras.options),
        Some(&extras.bindings),
        browser_enabled,
        Some(&browser),
        bridge.as_ref(),
    );
}

fn paint_cac_preview(
    focus: Res<Focus>,
    stack: Res<RetailMenuStack>,
    scratch: Res<ClassSetupScratch>,
    catalog: Res<ClassLoadoutCatalog>,
    mut painted: Query<(&crate::render::PaintedWidget, &mut Visibility)>,
) {
    use crate::screens::CacRevealGroup;
    if !matches!(
        stack.names.last().map(String::as_str),
        Some("class_setup" | "ingame_class")
    ) {
        return;
    }
    let focused = focus.widget.as_deref();
    let slot = focused
        .and_then(crate::screens::class_slot_index_from_id)
        .unwrap_or(scratch.selected);
    let pick = focused
        .and_then(crate::screens::class_pick_index_from_id)
        .unwrap_or_else(|| crate::screens::class_pick_default_index(&scratch, &catalog));
    for (widget, mut visibility) in &mut painted {
        let Some((group, index)) = crate::screens::cac_reveal_target(&widget.id) else {
            continue;
        };
        let wanted = match group {
            CacRevealGroup::Slot => index == slot,
            CacRevealGroup::Pick => index == pick,
            CacRevealGroup::Attachment => {
                index
                    == focused
                        .and_then(|id| id.strip_prefix("class_setup/attachment/"))
                        .and_then(|index| index.parse::<usize>().ok())
                        .map_or(0, |index| index + 1)
            }
        };
        let wanted = if wanted {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn drive_ingame_class(
    mut intents: MessageReader<crate::UiIntent>,
    mut store: ResMut<SessionClassStore>,
    mut highlight: ResMut<crate::ClassSelectHighlight>,
    mut phase: ResMut<crate::ClassSelectPhase>,
    mut pending: ResMut<crate::PendingClassEquip>,
    mut status: ResMut<crate::ClassSelectStatus>,
    mut seq: ResMut<net::ActionRequestIds>,
    allowed: Res<crate::ClassChangeAllowed>,
    mut stack: ResMut<RetailMenuStack>,
    mut enabled: ResMut<MenuEnabled>,
    mut waiting: Local<bool>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    mut focus: ResMut<crate::nav::Focus>,
    // The class a living player picked, while the change-now / next-life
    // popup asks when.
    mut asked: Local<Option<usize>>,
) {
    if *waiting && !phase.is_pending() {
        *waiting = false;
        if status.0.is_none()
            && let Some(index) = stack.names.iter().position(|name| name == "ingame_options")
        {
            stack.names.truncate(index);
            enabled.0 = false;
        }
    }
    let alive = presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .is_some_and(|meta| meta.lifecycle == sim::ClientLifecycle::Alive);
    for intent in intents.read() {
        let top = stack.names.last().map(String::as_str);
        let (index, next_life) = match intent {
            crate::UiIntent::SelectClass(index) if allowed.0 && top == Some("ingame_class") => {
                // Mid-life: ask whether to respawn now or wait for the next life.
                if alive {
                    *asked = Some(*index as usize);
                    stack.names.push(crate::screens::CLASS_CHANGE_CONFIRM.into());
                    focus.widget = Some(format!("{}/now", crate::screens::CLASS_CHANGE_CONFIRM));
                    continue;
                }
                (*index as usize, false)
            }
            crate::UiIntent::ClassChangeTiming(next_life)
                if top == Some(crate::screens::CLASS_CHANGE_CONFIRM) =>
            {
                stack.names.pop();
                match asked.take() {
                    Some(index) if allowed.0 => (index, *next_life),
                    _ => continue,
                }
            }
            _ => continue,
        };
        match crate::commit_class_equip(
            index,
            &mut store,
            &mut highlight,
            &mut phase,
            &mut pending,
            &mut status,
            &mut seq,
        ) {
            Ok(_) => {
                if let Some(request) = pending.0.as_mut() {
                    request.next_life = next_life;
                }
                *waiting = true;
            }
            Err(error) => diag::warn!(Ui, "choose class: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A setup marked changed redraws the menu; one that is redrawn every
    /// frame drops every hover and click.
    #[test]
    fn an_idle_menu_leaves_the_setup_alone() {
        #[derive(Resource, Default)]
        struct Changes(u32);
        let mut app = App::new();
        app.init_resource::<RetailMenuStack>()
            .init_resource::<MenuMapList>()
            .init_resource::<GameSetupDraft>()
            .init_resource::<Changes>()
            .add_systems(
                Update,
                (
                    sync_game_map_preview_from_focus,
                    leave_sandbox_mode_in_create_game,
                    keep_zombies_lobby,
                    |setup: Res<GameSetupDraft>, mut changes: ResMut<Changes>| {
                        changes.0 += u32::from(setup.is_changed());
                    },
                )
                    .chain(),
            )
            .init_resource::<Focus>();
        app.world_mut().resource_mut::<RetailMenuStack>().names = vec!["main_text".into()];
        for _ in 0..5 {
            app.update();
        }
        // Once, for having been made.
        assert_eq!(app.world().resource::<Changes>().0, 1);
    }
}

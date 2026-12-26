//! The app's main menu: Black Ops' zombies maps as cards, the options and
//! the controls. Its pictures are the game's own, read from the player's
//! files: the logo, and the page each map's loading movie opens on.

use bevy::prelude::*;
use bevy::tasks::{Task, futures_lite::future};
use bevy::text::FontSize;
use frame::{AppScreen, GameSettings, UiExecCommand, UiMenuKey, UiMenuRequest};

use crate::layers::{GameUiFont, UiLayer, UiLayerVisibility};

mod art;
mod rows;

use art::MenuArt;
use rows::{COMMANDS, SETTINGS, Setting};

const NAMESPACE: asset_core::AssetNamespace = asset_core::AssetNamespace::T5;

/// Black Ops' zombies maps that load and play (`docs/dev/ZOMBIES.md`); a map
/// left out is shown but cannot be started.
const PLAYABLE: [&str; 10] = [
    "zombie_theater",
    "zombie_pentagon",
    "zombie_cod5_prototype",
    "zombie_cod5_asylum",
    "zombie_cod5_sumpf",
    "zombie_cod5_factory",
    "zombie_cosmodrome",
    "zombie_coast",
    "zombie_temple",
    "zombie_moon",
];

/// What the menu says of a map: where it is, and what it is known for.
const ABOUT: [(&str, &str); 10] = [
    (
        "zombie_theater",
        "Berlin  ·  An abandoned theatre and its teleporter",
    ),
    (
        "zombie_pentagon",
        "Washington, D.C.  ·  The war room under the Pentagon",
    ),
    (
        "zombie_cod5_prototype",
        "Germany  ·  Where it began: one bunker, no perks",
    ),
    (
        "zombie_cod5_asylum",
        "Berlin  ·  The asylum, and the first Perk-a-Colas",
    ),
    (
        "zombie_cod5_sumpf",
        "Japan  ·  A swamp, its huts and the Flogger",
    ),
    (
        "zombie_cod5_factory",
        "Breslau  ·  The giant: teleporters and Pack-a-Punch",
    ),
    (
        "zombie_cosmodrome",
        "Baikonur  ·  A Soviet launch site, and its monkeys",
    ),
    (
        "zombie_coast",
        "Siberia  ·  A wrecked freighter and an angry director",
    ),
    (
        "zombie_temple",
        "The Himalayas  ·  A lost shrine full of traps",
    ),
    (
        "zombie_moon",
        "Area 51  ·  Griffin Station, and no air outside",
    ),
];

const BLOOD: Color = Color::srgb(0.86, 0.08, 0.05);
const TEXT: Color = Color::srgb(0.93, 0.91, 0.87);
const DIM: Color = Color::srgb(0.78, 0.75, 0.71);
const OFF: Color = Color::srgb(0.6, 0.58, 0.56);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Maps,
    Options,
    Controls,
}

struct Map {
    zone: &'static str,
    title: &'static str,
    playable: bool,
}

#[derive(Resource)]
struct Menu {
    page: Page,
    focus: usize,
    /// The map the backdrop and the heading show.
    map: usize,
    maps: Vec<Map>,
    scan: Option<Task<Vec<asset_transport::MapPack>>>,
    scanned: bool,
    /// A map is starting; the menu takes no more input.
    starting: bool,
    /// Whether the map the Mac launcher asked for was looked up.
    asked: bool,
}

/// The first map's place among the buttons, after the list on the left.
const FIRST_MAP: usize = 3;

impl Default for Menu {
    fn default() -> Self {
        Self {
            page: Page::Maps,
            focus: FIRST_MAP,
            map: 0,
            maps: Vec::new(),
            scan: None,
            scanned: false,
            starting: false,
            asked: false,
        }
    }
}

#[derive(Component)]
struct Root;

/// The picture behind the menu: the highlighted map's.
#[derive(Component)]
struct Backdrop;

#[derive(Component)]
struct Heading;

#[derive(Component)]
struct About;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Map(usize),
    Page(Page),
    Setting(Setting),
    Bind(&'static str),
    Quit,
}

#[derive(Component)]
struct MenuButton {
    action: Action,
    order: usize,
    enabled: bool,
}

/// The game whose own front end draws over the launcher; none here.
#[derive(Resource, Default)]
pub(crate) struct T6ZombiesFrontEnd(pub(crate) Option<asset_core::AssetNamespace>);

pub(crate) fn register(app: &mut App) {
    app.insert_resource(frame::UnifiedFrontend(true))
        .init_resource::<Menu>()
        .init_resource::<MenuArt>()
        .init_resource::<T6ZombiesFrontEnd>()
        .add_systems(
            Update,
            (discover, art::load, input, rebuild, paint)
                .chain()
                .in_set(frame::ClientSet::Ui)
                .in_set(super::t6_text::NativeUiPaint),
        );
}

/// Finds the installed maps once.
fn discover(
    screen: Res<AppScreen>,
    settings: Res<GameSettings>,
    identity: Option<Res<frame::LaunchIdentity>>,
    mut menu: ResMut<Menu>,
    mut maps: ResMut<crate::MenuMapList>,
) {
    if menu.scanned || *screen != AppScreen::MainMenu {
        return;
    }
    if let Some(task) = menu.scan.as_mut() {
        if let Some(packs) = future::block_on(future::poll_once(task)) {
            let installed: Vec<&str> = packs
                .iter()
                .flat_map(|pack| &pack.maps)
                .filter_map(|map| map.strip_prefix("t5:"))
                .collect();
            menu.maps = library()
                .iter()
                .filter(|(zone, _)| installed.contains(zone))
                .map(|(zone, title)| Map {
                    zone,
                    title,
                    playable: PLAYABLE.contains(zone),
                })
                .collect();
            maps.0 = packs;
            menu.scan = None;
            menu.scanned = true;
        }
        return;
    }
    let Some(identity) = identity else { return };
    asset_transport::set_game_folders(
        settings
            .game_folders
            .iter()
            .filter(|path| !path.is_empty())
            .map(std::path::PathBuf::from)
            .collect(),
    );
    let root = asset_transport::GamesRoot(identity.games_root.clone());
    menu.scan = Some(assets::load_pool().spawn(async move {
        let maps: Vec<String> = library()
            .iter()
            .map(|(zone, _)| format!("{}:{zone}", NAMESPACE.as_str()))
            .filter(|map| asset_transport::find_zone_file(&root, map).is_ok())
            .collect();
        vec![asset_transport::MapPack {
            label: "Zombies".into(),
            maps,
        }]
    }));
}

fn library() -> &'static [(&'static str, &'static str)] {
    session::games::modes(NAMESPACE)
        .zombies()
        .map_or(&[], |mode| mode.maps)
}

/// Starts a map alone: a lobby nobody waits in, then its match at once.
fn start(zone: &str, dvars: &mut frame::UiMenuDvars, exec: &mut MessageWriter<UiExecCommand>) {
    let Some(mode) = session::games::modes(NAMESPACE).zombies() else {
        return;
    };
    for (key, value) in [
        ("ui_mapname", format!("{}:{zone}", NAMESPACE.as_str())),
        ("ui_gametype", mode.gametype.to_owned()),
        ("ui_zm_mapstartlocation", String::new()),
        ("ui_game_namespace", NAMESPACE.as_str().to_owned()),
        ("ui_scorelimit", "0".to_owned()),
        ("ui_timelimit", "0".to_owned()),
        ("ui_map_error", "0".to_owned()),
        ("ui_frontend_status", String::new()),
    ] {
        dvars.set(key, value);
    }
    for text in ["ui_create_lobby", "ui_start_match"] {
        exec.write(UiExecCommand { text: text.into() });
    }
}

#[allow(clippy::too_many_arguments)]
fn input(
    screen: Res<AppScreen>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    (mut wheel, mut moved): (
        MessageReader<bevy::input::mouse::MouseWheel>,
        MessageReader<CursorMoved>,
    ),
    hud_input: Option<Res<frame::HudInputView>>,
    capture: Res<frame::UiBindingCapture>,
    mut requests: MessageReader<UiMenuRequest>,
    mut menu: ResMut<Menu>,
    mut settings: ResMut<GameSettings>,
    mut dvars: ResMut<frame::UiMenuDvars>,
    (mut exec, mut bind): (
        MessageWriter<UiExecCommand>,
        MessageWriter<frame::UiBindRequest>,
    ),
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Query<(&MenuButton, &ComputedNode, &UiGlobalTransform)>,
) {
    let menu_keys: Vec<UiMenuKey> = requests
        .read()
        .filter_map(|request| match request {
            UiMenuRequest::Key(key) => Some(*key),
            _ => None,
        })
        .collect();
    let scrolled = wheel.read().map(|event| event.y).sum::<f32>();
    let pointer_moved = moved.read().count() > 0;
    if *screen != AppScreen::MainMenu {
        menu.starting = false;
        return;
    }
    // The map chosen in the Mac launcher, once.
    if menu.scanned && !menu.asked {
        menu.asked = true;
        let zone = std::env::var("JMOD_ZOMBIES_MAP").unwrap_or_default();
        let found = menu
            .maps
            .iter()
            .position(|map| map.zone == zone && map.playable);
        if let Some(map) = found {
            menu.map = map;
            menu.focus = FIRST_MAP + map;
            start(menu.maps[map].zone, &mut dvars, &mut exec);
            menu.starting = true;
            return;
        }
    }
    // A map that did not start leaves the menu usable, with the reason shown.
    if dvars.get("ui_map_error") == Some("1") {
        menu.starting = false;
    }
    if menu.starting
        || capture.command.is_some()
        || capture.consumed_input
        || hud_input.is_some_and(|input| input.console_open)
    {
        return;
    }
    let pressed =
        |key: KeyCode, other: UiMenuKey| keys.just_pressed(key) || menu_keys.contains(&other);
    if pressed(KeyCode::Escape, UiMenuKey::Escape) && menu.page != Page::Maps {
        let from = menu.page;
        open(&mut menu, Page::Maps);
        menu.focus = usize::from(from == Page::Controls);
        return;
    }
    let mut change = 0.0;
    let mut chosen = None;
    let focused = |focus: usize| buttons.iter().find(|(button, ..)| button.order == focus);
    for (key, menu_key, direction) in [
        (KeyCode::ArrowUp, UiMenuKey::Up, Vec2::NEG_Y),
        (KeyCode::ArrowDown, UiMenuKey::Down, Vec2::Y),
        (KeyCode::ArrowLeft, UiMenuKey::Left, Vec2::NEG_X),
        (KeyCode::ArrowRight, UiMenuKey::Right, Vec2::X),
    ] {
        if !pressed(key, menu_key) {
            continue;
        }
        let Some((button, _, from)) = focused(menu.focus) else {
            continue;
        };
        if direction.x != 0.0 && matches!(button.action, Action::Setting(_)) {
            change = direction.x;
            chosen = Some(button.action);
            continue;
        }
        if let Some(next) = nearest(&buttons, from.translation, direction, menu.focus) {
            menu.focus = next;
        }
    }
    if pressed(KeyCode::Enter, UiMenuKey::Enter) {
        chosen = focused(menu.focus)
            .filter(|(button, ..)| button.enabled)
            .map(|(button, ..)| button.action);
        change = 1.0;
    }
    let pointer = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position);
    let over = pointer.and_then(|at| {
        buttons
            .iter()
            .find(|(_, node, place)| node.contains_point(**place, at))
    });
    if let Some((button, ..)) = over {
        if pointer_moved || mouse.just_pressed(MouseButton::Left) {
            menu.focus = button.order;
        }
        if button.enabled {
            if mouse.just_pressed(MouseButton::Left) {
                (chosen, change) = (Some(button.action), 1.0);
            } else if mouse.just_pressed(MouseButton::Right)
                && matches!(button.action, Action::Setting(_))
            {
                (chosen, change) = (Some(button.action), -1.0);
            } else if scrolled != 0.0 && matches!(button.action, Action::Setting(_)) {
                (chosen, change) = (Some(button.action), scrolled.signum());
            }
        }
    }
    if let Some((button, ..)) = focused(menu.focus)
        && let Action::Map(map) = button.action
        && menu.map != map
    {
        menu.map = map;
    }
    match chosen {
        Some(Action::Map(map)) => {
            if let Some(map) = menu.maps.get(map).filter(|map| map.playable) {
                start(map.zone, &mut dvars, &mut exec);
                menu.starting = true;
            }
        }
        Some(Action::Page(page)) => open(&mut menu, page),
        Some(Action::Setting(setting)) => {
            setting.change(&mut settings, change);
            settings.sanitize();
            settings.touch();
        }
        Some(Action::Bind(command)) => {
            bind.write(frame::UiBindRequest {
                command: command.into(),
            });
        }
        Some(Action::Quit) => {
            exec.write(UiExecCommand {
                text: "quit".into(),
            });
        }
        None => {}
    }
}

fn open(menu: &mut Menu, page: Page) {
    menu.page = page;
    menu.focus = 0;
}

/// The button nearest to `from` in a direction; sideways steps count more.
fn nearest(
    buttons: &Query<(&MenuButton, &ComputedNode, &UiGlobalTransform)>,
    from: Vec2,
    direction: Vec2,
    focus: usize,
) -> Option<usize> {
    buttons
        .iter()
        .filter(|(button, ..)| button.order != focus)
        .filter_map(|(button, _, place)| {
            let step = place.translation - from;
            let ahead = step.dot(direction);
            let aside = step.dot(direction.perp()).abs();
            // Up from the top row of maps is not a step to the list beside it.
            (ahead > 1.0 && aside < ahead * 2.0).then_some((button.order, ahead + aside * 3.0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(order, _)| order)
}

fn text(font: &Handle<Font>, value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Vh(size),
            ..default()
        },
        TextColor(color),
    )
}

/// A row of a list: its name, and what it is set to on the right.
fn row(
    parent: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    order: &mut usize,
    name: &str,
    value: Option<String>,
    action: Action,
) {
    parent
        .spawn((
            MenuButton {
                action,
                order: *order,
                enabled: true,
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            Node {
                height: Val::Vh(5.2),
                padding: UiRect::horizontal(Val::Vh(2.0)),
                border: UiRect::left(Val::Vh(0.45)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            },
        ))
        .with_children(|row| {
            let size = if value.is_some() { 2.2 } else { 2.9 };
            row.spawn(text(font, name, size, TEXT));
            if let Some(value) = value {
                row.spawn(text(font, value, size, TEXT));
            }
        });
    *order += 1;
}

#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    screen: Res<AppScreen>,
    menu: Res<Menu>,
    art: Res<MenuArt>,
    settings: Res<GameSettings>,
    binds: Res<crate::BindingView>,
    dvars: Res<frame::UiMenuDvars>,
    font: Option<Res<GameUiFont>>,
    roots: Query<Entity, With<Root>>,
    mut shown: Local<Option<(Page, bool, bool, u64, u64, u64, String)>>,
) {
    if *screen != AppScreen::MainMenu {
        return;
    }
    let Some(font) = font else { return };
    let font = &font.0;
    let notice = if dvars.get("ui_map_error") == Some("1") {
        dvars
            .get("ui_map_error_reason")
            .unwrap_or("The map could not load.")
            .to_owned()
    } else {
        String::new()
    };
    let now = (
        menu.page,
        menu.scanned,
        menu.starting,
        art.revision,
        settings.revision,
        binds.revision,
        notice.clone(),
    );
    if !roots.is_empty() && shown.as_ref() == Some(&now) {
        return;
    }
    *shown = Some(now);
    for root in &roots {
        commands.entity(root).despawn();
    }
    let fill = || Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    commands
        .spawn((
            Root,
            super::t6_text::NativeUiRoot(false),
            UiLayer::Shell,
            UiLayerVisibility,
            GlobalZIndex(80),
            fill(),
            BackgroundColor(Color::srgb(0.02, 0.02, 0.02)),
        ))
        .with_children(|root| {
            root.spawn((Backdrop, ImageNode::default(), fill()));
            // The picture stays readable on the right, the lists on the left.
            root.spawn((
                fill(),
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::percent(Color::srgba(0.02, 0.0, 0.0, 0.9), 0.0),
                    ColorStop::percent(Color::srgba(0.02, 0.0, 0.0, 0.72), 30.0),
                    ColorStop::percent(Color::srgba(0.02, 0.0, 0.0, 0.3), 100.0),
                ])),
            ));
            // Loading pictures carry the game's logo at the bottom left.
            root.spawn((
                fill(),
                BackgroundGradient::from(LinearGradient::to_top(vec![
                    ColorStop::percent(Color::srgba(0.01, 0.0, 0.0, 0.97), 0.0),
                    ColorStop::percent(Color::srgba(0.01, 0.0, 0.0, 0.95), 15.0),
                    ColorStop::percent(Color::srgba(0.01, 0.0, 0.0, 0.0), 32.0),
                ])),
            ));
            side(root, font, &menu, &art);
            match menu.page {
                Page::Maps => maps(root, font, &menu, &art, &notice),
                Page::Options => options(root, font, &settings),
                Page::Controls => controls(root, font, &binds),
            }
            let help = match menu.page {
                Page::Maps => "ENTER  Play     ARROWS or MOUSE  Choose",
                Page::Options => "LEFT / RIGHT or CLICK  Change     ESC  Back",
                Page::Controls => "ENTER or CLICK  Change, then press the new key     ESC  Back",
            };
            root.spawn((
                text(font, help, 1.8, DIM),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Vh(7.0),
                    bottom: Val::Vh(4.0),
                    ..default()
                },
            ));
        });
}

const LEFT_WIDTH: f32 = 25.0;

/// The logo, and on the first page what else there is besides the maps.
fn side(root: &mut ChildSpawnerCommands, font: &Handle<Font>, menu: &Menu, art: &MenuArt) {
    root.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::Vh(5.0),
        top: Val::Vh(6.0),
        width: Val::Vw(LEFT_WIDTH),
        flex_direction: FlexDirection::Column,
        ..default()
    })
    .with_children(|side| {
        if let Some(logo) = &art.logo {
            side.spawn((
                ImageNode::new(logo.clone()),
                Node {
                    width: Val::Vh(38.0),
                    aspect_ratio: Some(4.0),
                    margin: UiRect::left(Val::Vh(1.0)),
                    ..default()
                },
            ));
        }
        side.spawn((
            text(font, "ZOMBIES", 7.6, BLOOD),
            Node {
                margin: UiRect::new(Val::Vh(2.0), Val::ZERO, Val::ZERO, Val::Vh(4.0)),
                ..default()
            },
        ));
        if menu.page != Page::Maps {
            return;
        }
        let mut order = 0;
        for (name, action) in [
            ("OPTIONS", Action::Page(Page::Options)),
            ("CONTROLS", Action::Page(Page::Controls)),
            ("QUIT", Action::Quit),
        ] {
            row(side, font, &mut order, name, None, action);
        }
    });
}

/// The list's place on the right of the screen.
fn right() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Vw(LEFT_WIDTH + 6.0),
        right: Val::Vw(4.0),
        top: Val::Vh(8.0),
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

fn maps(
    root: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    menu: &Menu,
    art: &MenuArt,
    notice: &str,
) {
    root.spawn(right()).with_children(|right| {
        right.spawn((Heading, text(font, "", 5.0, TEXT)));
        right.spawn((
            About,
            text(font, "", 2.1, DIM),
            Node {
                margin: UiRect::bottom(Val::Vh(2.5)),
                ..default()
            },
        ));
        if menu.maps.is_empty() {
            let line = if menu.scanned {
                "Black Ops' zombies maps were not found. Check the Black Ops folder in jmod's Games tab."
            } else {
                "Looking for Black Ops' zombies maps…"
            };
            right.spawn(text(font, line, 2.4, TEXT));
            return;
        }
        right
            .spawn(Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::flex(5, 1.0),
                column_gap: Val::Vh(1.6),
                row_gap: Val::Vh(1.6),
                ..default()
            })
            .with_children(|grid| {
                for (index, map) in menu.maps.iter().enumerate() {
                    card(grid, font, index, map, art);
                }
            });
        if menu.starting || !notice.is_empty() {
            let (line, color) = if menu.starting {
                ("LOADING…", TEXT)
            } else {
                (notice, Color::srgb(0.95, 0.35, 0.28))
            };
            right.spawn((
                text(font, line, 2.4, color),
                Node {
                    margin: UiRect::top(Val::Vh(2.0)),
                    ..default()
                },
            ));
        }
    });
}

fn card(
    grid: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    index: usize,
    map: &Map,
    art: &MenuArt,
) {
    grid.spawn((
        MenuButton {
            action: Action::Map(index),
            order: FIRST_MAP + index,
            enabled: map.playable,
        },
        BackgroundColor(Color::srgba(0.05, 0.04, 0.04, 0.85)),
        BorderColor::all(Color::NONE),
        Node {
            height: Val::Vh(31.0),
            border: UiRect::all(Val::Vh(0.35)),
            overflow: Overflow::clip(),
            align_items: AlignItems::End,
            ..default()
        },
    ))
    .with_children(|card| {
        if let Some(picture) = art.card(map.zone) {
            let mut image = ImageNode::new(picture);
            if !map.playable {
                image.color = Color::srgb(0.5, 0.5, 0.5);
            }
            card.spawn((
                image,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
        }
        card.spawn((
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.78)),
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Vh(6.4),
                padding: UiRect::axes(Val::Vh(1.0), Val::Vh(0.8)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|label| {
            let color = if map.playable { TEXT } else { OFF };
            label.spawn(text(font, map.title, 1.75, color));
            if !map.playable {
                label.spawn(text(font, "NOT WORKING YET", 1.3, OFF));
            }
        });
    });
}

fn title(right: &mut ChildSpawnerCommands, font: &Handle<Font>, name: &str) {
    right.spawn((
        text(font, name, 5.0, TEXT),
        Node {
            margin: UiRect::bottom(Val::Vh(2.0)),
            ..default()
        },
    ));
}

/// Two columns, filled down the first and then the second.
fn columns() -> (Node, Node) {
    (
        Node {
            column_gap: Val::Vh(4.0),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Val::ZERO,
            ..default()
        },
    )
}

fn options(root: &mut ChildSpawnerCommands, font: &Handle<Font>, settings: &GameSettings) {
    root.spawn(right()).with_children(|right| {
        title(right, font, "OPTIONS");
        let (outer, column) = columns();
        let mut order = 0;
        right.spawn(outer).with_children(|outer| {
            for half in SETTINGS.chunks(SETTINGS.len().div_ceil(2)) {
                outer.spawn(column.clone()).with_children(|column| {
                    for &setting in half {
                        let value = format!("‹  {}  ›", setting.value(settings));
                        let action = Action::Setting(setting);
                        row(
                            column,
                            font,
                            &mut order,
                            setting.name(),
                            Some(value),
                            action,
                        );
                    }
                });
            }
        });
    });
}

/// A bind's keys with the controller's pictured buttons spelled out, which
/// this font has no pictures of.
fn plain(chord: &str) -> String {
    use frame::ControllerIcon as Icon;
    let mut out = String::new();
    for c in chord.chars() {
        match Icon::from_char(c) {
            Some(Icon::A) => out.push('A'),
            Some(Icon::B) => out.push('B'),
            Some(Icon::X) => out.push('X'),
            Some(Icon::Y) => out.push('Y'),
            Some(Icon::DpadUp) => out.push_str("D-PAD UP"),
            Some(Icon::DpadDown) => out.push_str("D-PAD DOWN"),
            Some(Icon::DpadLeft) => out.push_str("D-PAD LEFT"),
            Some(Icon::DpadRight) => out.push_str("D-PAD RIGHT"),
            None => out.extend(c.to_uppercase()),
        }
    }
    out
}

fn controls(root: &mut ChildSpawnerCommands, font: &Handle<Font>, binds: &crate::BindingView) {
    root.spawn(right()).with_children(|right| {
        title(right, font, "CONTROLS");
        let (outer, column) = columns();
        let mut order = 0;
        right.spawn(outer).with_children(|outer| {
            for half in COMMANDS.chunks(COMMANDS.len().div_ceil(2)) {
                outer.spawn(column.clone()).with_children(|column| {
                    for &(command, name) in half {
                        let id = input_iw4::command_id_lookup(command);
                        let value = match id {
                            Some(id) if binds.listening == Some(id) => "PRESS A KEY".to_owned(),
                            Some(id) => plain(binds.chord(id)),
                            None => String::new(),
                        };
                        row(
                            column,
                            font,
                            &mut order,
                            name,
                            Some(value),
                            Action::Bind(command),
                        );
                    }
                });
            }
        });
    });
}

/// The highlight, and what follows the highlighted map.
#[allow(clippy::type_complexity)]
fn paint(
    screen: Res<AppScreen>,
    menu: Res<Menu>,
    art: Res<MenuArt>,
    mut buttons: Query<(&MenuButton, &mut BackgroundColor, &mut BorderColor)>,
    mut backdrop: Query<&mut ImageNode, With<Backdrop>>,
    mut heading: Query<&mut Text, (With<Heading>, Without<About>)>,
    mut about: Query<&mut Text, (With<About>, Without<Heading>)>,
) {
    if *screen != AppScreen::MainMenu {
        return;
    }
    for (button, mut background, mut border) in &mut buttons {
        let focused = button.order == menu.focus;
        let card = matches!(button.action, Action::Map(_));
        let (back, edge) = match (focused, card) {
            (true, false) => (Color::srgba(0.45, 0.04, 0.03, 0.75), BLOOD),
            (true, true) => (
                Color::srgba(0.05, 0.04, 0.04, 0.85),
                Color::srgb(0.9, 0.1, 0.07),
            ),
            (false, false) => (Color::srgba(0.0, 0.0, 0.0, 0.45), Color::NONE),
            (false, true) => (
                Color::srgba(0.05, 0.04, 0.04, 0.85),
                Color::srgba(0.5, 0.47, 0.42, 0.35),
            ),
        };
        background.set_if_neq(BackgroundColor(back));
        border.set_if_neq(BorderColor::all(edge));
    }
    let Some(map) = menu.maps.get(menu.map) else {
        return;
    };
    if let Some(picture) = art.full(map.zone) {
        for mut image in &mut backdrop {
            if image.image != picture {
                image.image = picture.clone();
                image.image_mode = bevy::ui::widget::NodeImageMode::Stretch;
            }
        }
    }
    for mut text in &mut heading {
        if text.0 != map.title {
            text.0 = map.title.to_owned();
        }
    }
    let line = ABOUT
        .iter()
        .find(|(zone, _)| *zone == map.zone)
        .map_or("", |(_, line)| *line);
    for mut text in &mut about {
        if text.0 != line {
            text.0 = line.to_owned();
        }
    }
}

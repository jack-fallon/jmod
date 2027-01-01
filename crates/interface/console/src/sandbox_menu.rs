//! The Sandbox spawn menu: hold the scoreboard key (Tab) in a Sandbox match
//! and a Gmod-style panel opens over the world, with tabs for props,
//! weapons, NPCs, entities and utilities. The cursor is free while it is
//! held; clicking a tile spawns or runs it.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use frame::{
    AppScreen, GAMEPAD_DPAD_DOWN, GAMEPAD_DPAD_LEFT, GAMEPAD_DPAD_RIGHT, GAMEPAD_DPAD_UP,
    GAMEPAD_EAST, GAMEPAD_LEFT_SHOULDER, GAMEPAD_LEFT_THUMB, GAMEPAD_LEFT_TRIGGER, GAMEPAD_NORTH,
    GAMEPAD_RIGHT_SHOULDER, GAMEPAD_RIGHT_TRIGGER, GAMEPAD_SELECT, GAMEPAD_SOUTH, GAMEPAD_WEST,
    NativeGamepadInput,
};
use net::{ClientActionInbox, LocalPresentClient, PresentedSnapshot};
use sim::{ClientAction, SandboxOp};
use ui::{MenuEnabled, UiLayer};

use crate::binds::{
    BindInputs, KeyBinds, SANDBOX_GROW, SANDBOX_PULL, SANDBOX_PUSH, SANDBOX_RESIZE,
    SANDBOX_ROTATE, SANDBOX_SHRINK, SANDBOX_SNAP, SANDBOX_SPAWN_MENU, SANDBOX_UNDO,
};
use crate::{ConsoleCommand, ConsoleLine, ConsoleQueue, ConsoleRegistry, ConsoleState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Props,
    Vehicles,
    Weapons,
    Npcs,
    Entities,
    /// Game modes and movement from other games: Titanfall, Counter-Strike,
    /// Skate, Mirror's Edge, Spider-Man, Just Cause, Portal.
    Modes,
    Utilities,
    Skins,
    Maps,
}

const TABS: [Tab; 9] = [
    Tab::Props,
    Tab::Vehicles,
    Tab::Weapons,
    Tab::Npcs,
    Tab::Entities,
    Tab::Modes,
    Tab::Utilities,
    Tab::Skins,
    Tab::Maps,
];

/// The tabs shown: CoD Online leaves out the other games' modes.
fn shown_tabs() -> Vec<Tab> {
    TABS.into_iter()
        .filter(|tab| !(diag::edition::is_cod_online() && *tab == Tab::Modes))
        .collect()
}

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Props => "PROPS",
            Tab::Vehicles => "VEHICLES",
            Tab::Weapons => "WEAPONS",
            Tab::Npcs => "NPCS",
            Tab::Entities => "ENTITIES",
            Tab::Modes => "SANDBOX",
            Tab::Utilities => "UTILITIES",
            Tab::Skins => "SKINS",
            Tab::Maps => "MAPS",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        TABS.into_iter()
            .find(|tab| tab.title().eq_ignore_ascii_case(name))
    }
}

#[derive(Resource, Default)]
pub(crate) struct SpawnMenu {
    pub(crate) open: bool,
    /// Held open or shut from the console (`spawnmenu open|close`).
    pinned: Option<bool>,
    skin_picker: bool,
    tab: Tab,
    category: usize,
    /// Index into `WEAPON_GAMES`: the game the WEAPONS tab shows guns from.
    game: usize,
    /// Index into `SKIN_GAMES`: the game the SKINS outfit lists show.
    skin_game: usize,
    status: String,
    built: Option<(Tab, usize, usize, usize, usize, usize, bool, String)>,
    /// The search: only tiles whose label holds every word of it show, in
    /// every category of the tab.
    search: String,
    /// Typing into the search, which keeps the menu open with Tab let go.
    pub(crate) typing: bool,
    /// Maps the MAPS tab offers, read once from the games root.
    maps: Vec<String>,
    /// Saved sandbox maps; cleared when one is saved so the tab rereads them.
    sandbox_maps: Vec<String>,
    /// A weapon's right-click choices (give as primary / secondary).
    context: Option<GiveChoices>,
    /// Opened by a tap of the pad's Back: stays open until Back or B.
    pad_open: bool,
    /// The tile a pad has moved to; None while the mouse drives the menu.
    pad_cursor: Option<usize>,
    /// When Back went down, and whether that press shut the menu.
    back_down: Option<(f32, bool)>,
    /// Pad buttons (frame::GAMEPAD_*) kept from gameplay until let go: the
    /// press that drove the menu or a carried prop never also fires or jumps.
    pub(crate) pad_swallow: u32,
}

impl SpawnMenu {
    pub(crate) fn open_skin_picker(&mut self) {
        self.open = true;
        self.skin_picker = true;
        self.tab = Tab::Skins;
        self.category = 0;
        self.search.clear();
        self.status.clear();
        self.typing = false;
        self.context = None;
        self.pad_cursor = None;
        self.built = None;
    }

    pub(crate) fn skin_preview(&self) -> bool {
        self.open && self.skin_picker
    }

    fn close_skin_picker(&mut self) {
        self.skin_picker = false;
        self.open = false;
        self.typing = false;
        self.pad_open = false;
        self.pad_cursor = None;
        self.back_down = None;
        self.built = None;
    }
}

/// The right-click menu over a weapon tile.
#[derive(Clone, Debug)]
struct GiveChoices {
    label: String,
    /// The `give` key (`t6:weapon/an94`).
    weapon: String,
    /// Where it opens, in UI pixels (at the cursor); None centres it (the
    /// pad and the console have no cursor).
    at: Option<Vec2>,
    /// The pad's highlighted row in [`GIVE_CHOICES`].
    choice: usize,
}

/// The right-click rows: the slot (`sim::SANDBOX_GIVE_*`, 0 the gun in hand)
/// and their labels.
const GIVE_CHOICES: [(u8, &str); 3] = [
    (sim::SANDBOX_GIVE_PRIMARY, "Give as Primary"),
    (sim::SANDBOX_GIVE_SECONDARY, "Give as Secondary"),
    (0, "Swap the Gun in Hand"),
];

/// Seconds Back may be held and still count as a tap that keeps it open.
const BACK_TAP_SECONDS: f32 = 0.3;

/// What the tiles are built from.
#[derive(SystemParam)]
pub(crate) struct Sources<'w> {
    props: Option<Res<'w, assets::sandbox::SandboxPropCatalog>>,
    weapons: Option<Res<'w, assets::PreparedWeapons>>,
    strings: Option<Res<'w, assets::PreparedLocalizedStrings>>,
    menu_maps: Option<Res<'w, ui::MenuMapList>>,
    identity: Option<Res<'w, frame::LaunchIdentity>>,
    source: Option<Res<'w, assets::sandbox::SandboxSource>>,
    presented: Res<'w, PresentedSnapshot>,
    bodies: Option<Res<'w, assets::PreparedBodies>>,
    skate: Option<Res<'w, frame::SkateMode>>,
}

struct Refs<'a> {
    bodies: Option<&'a assets::BodyMeshCatalog>,
    props: Option<&'a assets::sandbox::SandboxPropCatalog>,
    weapons: Option<&'a assets::PreparedWeapons>,
    strings: Option<&'a assets::PreparedLocalizedStrings>,
    maps: &'a [String],
    sandbox_maps: &'a [String],
    skin_picker: bool,
    skate_available: bool,
    /// Index into `SKIN_GAMES`.
    skin_game: usize,
}

impl Sources<'_> {
    fn refs<'a>(&'a self, menu: &'a mut SpawnMenu) -> Refs<'a> {
        if menu.maps.is_empty() {
            menu.maps = match self.menu_maps.as_deref() {
                Some(list) if !list.0.is_empty() => list.0.clone(),
                _ => self.identity.as_deref().map_or_else(Vec::new, |identity| {
                    assets::list_mp_maps(&assets::GamesRoot(identity.games_root.clone()))
                }),
            };
            // Campaign, zombies and Spec Ops levels follow, with no enemies or
            // objectives: Sandbox runs none of their scripts.
            if let Some(identity) = self.identity.as_deref() {
                let root = assets::GamesRoot(identity.games_root.clone());
                menu.maps.extend(assets::list_levels(&root));
            }
        }
        if menu.sandbox_maps.is_empty() {
            menu.sandbox_maps = assets::sandbox::layout::list_sandbox_maps();
            for (index, builtin) in assets::sandbox::layout::BUILTIN_MAPS.iter().enumerate() {
                if !menu.sandbox_maps.iter().any(|name| name == builtin) {
                    menu.sandbox_maps.insert(index, (*builtin).to_owned());
                }
            }
        }
        Refs {
            bodies: self.bodies.as_deref().map(|bodies| &*bodies.0),
            props: self.props.as_deref(),
            weapons: self.weapons.as_deref(),
            strings: self.strings.as_deref(),
            maps: &menu.maps,
            sandbox_maps: &menu.sandbox_maps,
            skin_picker: menu.skin_picker,
            skate_available: self.skate_available(),
            skin_game: menu.skin_game,
        }
    }

    fn skate_available(&self) -> bool {
        self.skate.as_deref().is_some_and(|mode| {
            mode.preloaded || mode.preload_pending || mode.active
        })
    }

    /// The running Sandbox match as a map file: its blocks, host and spawns,
    /// and every prop standing in it now.
    fn snapshot_map(&self) -> Result<(String, assets::sandbox::SandboxMap), String> {
        let identity = self.identity.as_deref().ok_or("no session")?;
        let current = assets::sandbox::layout::sandbox_map_name(&identity.zone)
            .ok_or("not on a sandbox map (use MAPS → a SANDBOX map first)")?;
        let source = self
            .source
            .as_deref()
            .filter(|source| source.name == current)
            .ok_or("this sandbox map has no source file")?;
        let snapshot = self.presented.snapshot().ok_or("no world")?;
        let catalog = self.props.as_deref().ok_or("no prop catalog")?;
        // The file is the map: an edit written but not yet rebuilt is in it.
        let mut map =
            assets::sandbox::layout::load(&current).unwrap_or_else(|_| source.map.clone());
        map.props = snapshot_props(snapshot, catalog);
        Ok((current, map))
    }
}

/// The match's props as map-file entries: the map's own where they stand now
/// and every player's.
pub(crate) fn snapshot_props(
    snapshot: &sim::Snapshot,
    catalog: &assets::sandbox::SandboxPropCatalog,
) -> Vec<assets::sandbox::PlacedProp> {
    snapshot
        .meta
        .sandbox_props
        .iter()
        .filter_map(|prop| {
            let def = catalog.0.get(usize::from(prop.def))?;
            let tenth = |v: f32| (v * 10.0).round() / 10.0;
            // Angles in -180..180, so an untilted prop writes no tilt.
            let signed = |v: f32| tenth((v + 180.0).rem_euclid(360.0) - 180.0);
            Some(assets::sandbox::PlacedProp {
                model: def.name.clone(),
                origin: prop.origin.map(tenth),
                yaw: tenth(prop.yaw.rem_euclid(360.0)),
                pitch: signed(prop.pitch),
                roll: signed(prop.roll),
                scale: sim::SANDBOX_PROP_SCALES
                    [usize::from(prop.scale).min(sim::SANDBOX_PROP_SCALES.len() - 1)],
                group: String::new(),
                mover: None,
                loose: false,
            })
        })
        .collect()
}

/// What a tile does when clicked.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Disabled,
    Prop(u16),
    Op(SandboxOp),
    Line(String),
    /// A weapon by its `give` key: a click equips it, a right-click offers
    /// primary or secondary.
    Give(String),
}

#[derive(Clone, Debug)]
struct Tile {
    label: String,
    item: Item,
}

#[derive(Component)]
pub(crate) struct SpawnMenuRoot;

#[derive(Component)]
pub(crate) struct SpawnMenuTabs;

#[derive(Component)]
pub(crate) struct SpawnMenuTitle;

#[derive(Component)]
pub(crate) struct SkinPickerHeader;

#[derive(Component)]
pub(crate) struct SpawnMenuColumn;

#[derive(Component)]
pub(crate) struct SpawnMenuSidebar;

#[derive(Component)]
pub(crate) struct SpawnMenuGrid;

#[derive(Component)]
pub(crate) struct SpawnMenuStatus;

#[derive(Component)]
pub(crate) struct SpawnMenuSearch;

#[derive(Component)]
pub(crate) struct SpawnMenuContext;

#[derive(Component)]
pub(crate) struct SpawnMenuContextTitle;

#[derive(Component, Clone, Debug)]
pub(crate) enum Click {
    Tab(Tab),
    Search,
    CloseSkinPicker,
    Category(usize),
    Game(usize),
    /// A SKINS game chip: the index into `SKIN_GAMES`.
    SkinGame(usize),
    Tile(usize),
    /// A row of the weapon right-click menu: the slot it gives into.
    Give(u8),
}

const PANEL: Color = Color::srgba(0.05, 0.06, 0.08, 0.88);
const TILE: Color = Color::srgba(0.16, 0.18, 0.22, 0.95);
const TILE_HOVER: Color = Color::srgba(0.26, 0.42, 0.55, 0.98);
const TAB_ON: Color = Color::srgba(0.85, 0.62, 0.16, 0.95);
const TAB_OFF: Color = Color::srgba(0.14, 0.15, 0.18, 0.95);
const GOLD: Color = Color::srgb(0.98, 0.78, 0.25);
const SEARCH_ON: Color = Color::srgba(0.22, 0.30, 0.38, 0.98);
/// The tile a pad has moved to.
const TILE_PAD: Color = Color::srgba(0.80, 0.58, 0.14, 0.98);

pub(crate) fn register_sandbox_commands(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("sandbox").usage(
        "sandbox prop <index|name> | car <vehicle> | give primary|secondary <weapon> [attachment...] | undo | clear | crate | carry <steps> | npc add|dummy|hold|here | unarm | physgun | skin <body>|head <name|auto|none>|reset|list | map <zone> | save [name] | reload | new <name> — Sandbox spawns at your crosshair; `map` loads any map in Sandbox mode; `save` writes the sandbox map with every prop standing in it"));
    registry.register(crate::CommandSpec::new("spawnmenu").usage(
        "spawnmenu [open|close|auto|tab <name>|category <n>|game <all|mw2|mw3|bo1|bo2>|click <n>|rclick <n>|pick <0-2>|search <words>] — drive the Sandbox spawn menu; rclick opens a weapon's right-click menu, pick chooses its row (0 primary, 1 secondary, 2 in hand)",
    ));
    registry.register(crate::CommandSpec::new("pad").usage(
        "pad <a|b|x|y|lb|rb|lt|rt|back|start|ls|rs|up|down|left|right>[+...] [seconds] | pad off — hold controller buttons as if a pad pressed them (test input; a tap is 0.1 s)",
    ));
}

#[derive(Resource)]
pub(crate) struct SpawnMenuFont(Handle<Font>);

pub(crate) fn spawn_spawn_menu(commands: &mut Commands, font: Handle<Font>) {
    commands.insert_resource(SpawnMenuFont(font.clone()));
    let text = |size: f32| TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    };
    commands
        .spawn((
            SpawnMenuRoot,
            UiLayer::Overlay,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: percent(5),
                top: percent(6),
                width: percent(90),
                height: percent(86),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(8),
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(19_600),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(8),
                    height: px(40),
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        SpawnMenuTitle,
                        Text::new("SANDBOX"),
                        text(24.0),
                        TextColor(GOLD),
                        Node {
                            margin: UiRect::right(px(18)),
                            ..default()
                        },
                    ));
                    header
                        .spawn((
                            Button,
                            SkinPickerHeader,
                            Click::CloseSkinPicker,
                            Node {
                                display: Display::None,
                                padding: UiRect::axes(px(12), px(8)),
                                margin: UiRect::left(Val::Auto),
                                ..default()
                            },
                            BackgroundColor(TAB_OFF),
                        ))
                        .with_child((Text::new("Back to Play"), text(16.0), TextColor::WHITE));
                    header
                        .spawn((
                            SpawnMenuTabs,
                            Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: px(6),
                                ..default()
                            },
                        ))
                        .with_children(|tabs| {
                            for tab in shown_tabs() {
                                tabs.spawn((
                                    Button,
                                    Click::Tab(tab),
                                    Node {
                                        padding: UiRect::axes(px(16), px(8)),
                                        ..default()
                                    },
                                    BackgroundColor(TAB_OFF),
                                ))
                                .with_child((
                                    Text::new(tab.title()),
                                    text(16.0),
                                    TextColor::WHITE,
                                ));
                            }
                        });
                });
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_grow: 1.0,
                    min_height: px(0),
                    column_gap: px(10),
                    ..default()
                })
                .with_children(|body| {
                    body.spawn((SpawnMenuColumn, Node {
                        flex_direction: FlexDirection::Column,
                        width: px(190),
                        // The tiles take the rest; they must not squeeze
                        // the search and the categories.
                        flex_shrink: 0.0,
                        row_gap: px(8),
                        ..default()
                    }))
                    .with_children(|column| {
                        // The search, over the categories it searches.
                        column
                            .spawn((
                                Button,
                                Click::Search,
                                Node {
                                    padding: UiRect::axes(px(12), px(8)),
                                    ..default()
                                },
                                BackgroundColor(TAB_OFF),
                            ))
                            .with_child((
                                SpawnMenuSearch,
                                Text::new(""),
                                text(15.0),
                                TextColor::WHITE,
                            ));
                        column.spawn((
                            SpawnMenuSidebar,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(4),
                                min_height: px(0),
                                overflow: Overflow::scroll_y(),
                                ..default()
                            },
                            // The wheel scrolls the list the cursor is over.
                            ScrollPosition::default(),
                            bevy::ui::RelativeCursorPosition::default(),
                        ));
                    });
                    body.spawn((
                        SpawnMenuGrid,
                        Node {
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_content: AlignContent::FlexStart,
                            column_gap: px(6),
                            row_gap: px(6),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                    ));
                });
            panel.spawn((
                SpawnMenuStatus,
                Text::new(""),
                text(14.0),
                TextColor(Color::srgb(0.7, 0.75, 0.8)),
            ));
        });
    // The weapon right-click menu, over the spawn menu where it was opened.
    commands
        .spawn((
            SpawnMenuContext,
            UiLayer::Overlay,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                width: px(CONTEXT_SIZE.x),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(6)),
                row_gap: px(4),
                border: UiRect::all(px(1)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.05, 0.07, 0.97)),
            BorderColor::all(GOLD),
            GlobalZIndex(19_700),
        ))
        .with_children(|menu| {
            menu.spawn((
                SpawnMenuContextTitle,
                Text::new(""),
                text(14.0),
                TextColor(GOLD),
                Node {
                    margin: UiRect::bottom(px(2)),
                    ..default()
                },
            ));
            for (slot, label) in GIVE_CHOICES {
                menu.spawn((
                    Button,
                    Click::Give(slot),
                    Node {
                        padding: UiRect::axes(px(10), px(6)),
                        ..default()
                    },
                    BackgroundColor(TAB_OFF),
                ))
                .with_child((Text::new(label), text(15.0), TextColor::WHITE));
            }
        });
}

/// The right-click menu's size in UI pixels, to keep it on screen.
const CONTEXT_SIZE: Vec2 = Vec2::new(230.0, 124.0);

pub(crate) fn sandbox_match(presented: &PresentedSnapshot) -> bool {
    presented
        .snapshot()
        .is_some_and(|snap| snap.meta.kind == gamemode_iw4::GameModeKind::Sandbox)
}

/// The pad's buttons as frame::GAMEPAD_* bits, held and newly pressed: the
/// native macOS pad when there is one, else the first gilrs pad.
fn pad_bits(native: &NativeGamepadInput, gamepads: &Query<&Gamepad>) -> (u32, u32) {
    if native.connected {
        let pressed = (0..16)
            .map(|bit| 1u32 << bit)
            .filter(|bit| native.just_pressed(*bit))
            .fold(0, |bits, bit| bits | bit);
        (native.buttons, pressed)
    } else if let Some(pad) = gamepads.iter().next() {
        (
            crate::mod_menu::gilrs_bits(pad, |pad, button| pad.pressed(button)),
            crate::mod_menu::gilrs_bits(pad, |pad, button| pad.just_pressed(button)),
        )
    } else {
        (0, 0)
    }
}

/// The left stick as D-pad bits, past a firm push.
fn stick_dirs(native: &NativeGamepadInput, gamepads: &Query<&Gamepad>) -> u32 {
    let stick = if native.connected {
        Vec2::from_array(native.move_axis)
    } else {
        gamepads.iter().next().map_or(Vec2::ZERO, Gamepad::left_stick)
    };
    let mut bits = 0;
    if stick.y > 0.6 {
        bits |= GAMEPAD_DPAD_UP;
    } else if stick.y < -0.6 {
        bits |= GAMEPAD_DPAD_DOWN;
    }
    if stick.x > 0.6 {
        bits |= GAMEPAD_DPAD_RIGHT;
    } else if stick.x < -0.6 {
        bits |= GAMEPAD_DPAD_LEFT;
    }
    bits
}

const DPAD: u32 = GAMEPAD_DPAD_UP | GAMEPAD_DPAD_DOWN | GAMEPAD_DPAD_LEFT | GAMEPAD_DPAD_RIGHT;

/// Opens the menu while its key (Spawn Menu in the options' SANDBOX binds,
/// TAB by default) or a pad's Back is held. A tap of Back keeps it open for
/// the pad to drive; Back again, or B, shuts it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_spawn_menu(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    binds: Res<KeyBinds>,
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    console: Res<ConsoleState>,
    pause_menu: Res<MenuEnabled>,
    screen: Option<Res<AppScreen>>,
    presented: Res<PresentedSnapshot>,
    mut menu: ResMut<SpawnMenu>,
    mut queue: ResMut<ConsoleQueue>,
    editor: Res<crate::map_editor::Editor>,
) {
    let in_game = screen.is_some_and(|screen| matches!(*screen, AppScreen::InGame));
    if !in_game || console.open || pause_menu.0 || !sandbox_match(&presented) || editor.active {
        if menu.skin_picker {
            menu.close_skin_picker();
        }
        menu.open = false;
        menu.typing = false;
        menu.pad_open = false;
        menu.context = None;
        menu.back_down = None;
        return;
    }
    if menu.skin_picker {
        let (_, pressed) = pad_bits(&native, &gamepads);
        if keys.just_pressed(KeyCode::Escape) || pressed & GAMEPAD_EAST != 0 {
            keys.clear_just_pressed(KeyCode::Escape);
            menu.close_skin_picker();
            menu.pad_swallow |= pressed;
        }
        return;
    }
    let inputs = BindInputs::new(&keys, &mouse);
    let key_held = binds.sandbox_pressed(SANDBOX_SPAWN_MENU, &inputs);
    let (pad_held, _) = pad_bits(&native, &gamepads);
    let now = time.elapsed_secs();
    match (pad_held & GAMEPAD_SELECT != 0, menu.back_down) {
        (true, None) => {
            let closing = menu.pad_open;
            menu.pad_open = false;
            menu.back_down = Some((now, closing));
        }
        (false, Some((at, closing))) => {
            menu.back_down = None;
            if !closing && now - at < BACK_TAP_SECONDS {
                menu.pad_open = true;
                menu.pad_cursor.get_or_insert(0);
                diag::info!(Console, "spawnmenu: Back tapped, menu held open for the pad");
            }
        }
        _ => {}
    }
    let back_held = menu.back_down.is_some_and(|(_, closing)| !closing);
    let was_open = menu.open;
    menu.open = menu
        .pinned
        .unwrap_or(key_held || back_held || menu.typing || menu.pad_open);
    if !menu.open {
        menu.context = None;
        if was_open {
            menu.pad_cursor = None;
        }
    }
    // Z undoes the last prop, as in Gmod (Undo Last Prop in the SANDBOX binds).
    if !menu.open && binds.sandbox_just_pressed(SANDBOX_UNDO, &inputs) {
        queue.push_line("sandbox undo");
    }
}

/// The pad in the open spawn menu: D-pad or left stick move between tiles,
/// A spawns, X opens a weapon's give choices, Y undoes the last prop, LB/RB
/// change tab, LT/RT the group, L3 the WEAPONS game, B closes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pad_spawn_menu(
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    mut menu: ResMut<SpawnMenu>,
    sources: Sources,
    mut queue: ResMut<ConsoleQueue>,
    mut grid: Query<(&mut ScrollPosition, &ComputedNode), With<SpawnMenuGrid>>,
    mut repeat: Local<(u32, f32)>,
) {
    let (held, pressed) = pad_bits(&native, &gamepads);
    menu.pad_swallow &= held;
    if !menu.open {
        *repeat = (0, 0.0);
        return;
    }
    menu.pad_swallow |= held;
    let now = time.elapsed_secs();
    // Directions step once, then repeat while held.
    let dirs = (held & DPAD) | stick_dirs(&native, &gamepads);
    let fresh = dirs & !repeat.0;
    let step = if fresh != 0 {
        repeat.1 = now + 0.35;
        fresh
    } else if dirs != 0 && now >= repeat.1 {
        repeat.1 = now + 0.11;
        dirs
    } else {
        0
    };
    repeat.0 = dirs;
    if pressed & !GAMEPAD_SELECT == 0 && step == 0 {
        return;
    }
    let cursor = *menu.pad_cursor.get_or_insert(0);
    if let Some(choices) = menu.context.as_mut() {
        let rows = GIVE_CHOICES.len();
        if step & GAMEPAD_DPAD_UP != 0 {
            choices.choice = (choices.choice + rows - 1) % rows;
        }
        if step & GAMEPAD_DPAD_DOWN != 0 {
            choices.choice = (choices.choice + 1) % rows;
        }
        if pressed & GAMEPAD_SOUTH != 0 {
            let slot = GIVE_CHOICES[choices.choice].0;
            activate(&mut menu, &Click::Give(slot), &sources, &mut queue);
        } else if pressed & (GAMEPAD_EAST | GAMEPAD_WEST) != 0 {
            menu.context = None;
        }
        return;
    }
    if pressed & GAMEPAD_EAST != 0 {
        if menu.typing {
            menu.typing = false;
        } else {
            menu.pad_open = false;
            menu.pad_cursor = None;
        }
        return;
    }
    let shown = shown_tabs();
    let tab_index = shown.iter().position(|tab| *tab == menu.tab).unwrap_or(0);
    let mut moved_list = false;
    if !menu.skin_picker && pressed & GAMEPAD_LEFT_SHOULDER != 0 {
        let tab = shown[(tab_index + shown.len() - 1) % shown.len()];
        activate(&mut menu, &Click::Tab(tab), &sources, &mut queue);
        moved_list = true;
    }
    if !menu.skin_picker && pressed & GAMEPAD_RIGHT_SHOULDER != 0 {
        let tab = shown[(tab_index + 1) % shown.len()];
        activate(&mut menu, &Click::Tab(tab), &sources, &mut queue);
        moved_list = true;
    }
    let groups = categories(menu.tab).len();
    if groups > 1 && pressed & (GAMEPAD_LEFT_TRIGGER | GAMEPAD_RIGHT_TRIGGER) != 0 {
        let next = if pressed & GAMEPAD_LEFT_TRIGGER != 0 {
            (menu.category + groups - 1) % groups
        } else {
            (menu.category + 1) % groups
        };
        activate(&mut menu, &Click::Category(next), &sources, &mut queue);
        moved_list = true;
    }
    if pressed & GAMEPAD_LEFT_THUMB != 0 && menu.tab == Tab::Weapons {
        let next = (menu.game + 1) % WEAPON_GAMES.len();
        activate(&mut menu, &Click::Game(next), &sources, &mut queue);
        moved_list = true;
    }
    if pressed & GAMEPAD_LEFT_THUMB != 0
        && menu.tab == Tab::Skins
        && outfit_list(menu.category).is_some()
    {
        let next = (menu.skin_game + 1) % SKIN_GAMES.len();
        activate(&mut menu, &Click::SkinGame(next), &sources, &mut queue);
        moved_list = true;
    }
    if !menu.skin_picker && pressed & GAMEPAD_NORTH != 0 {
        queue.push_line("sandbox undo");
        menu.status = "Undid your last prop".into();
    }
    if moved_list {
        menu.pad_cursor = Some(0);
        return;
    }
    let (tab, category, game, search) = (menu.tab, menu.category, menu.game, menu.search.clone());
    let count = tiles(tab, category, game, &sources.refs(&mut menu), &search).len();
    if count == 0 {
        return;
    }
    // Tiles are 150 wide with 6 between: as many columns as the grid holds.
    let Ok((mut scroll, node)) = grid.single_mut() else {
        return;
    };
    let width = node.size().x * node.inverse_scale_factor();
    let cols = (((width + 6.0) / 156.0).floor() as usize).max(1);
    let mut at = cursor.min(count - 1);
    if step & GAMEPAD_DPAD_LEFT != 0 {
        at = at.saturating_sub(1);
    }
    if step & GAMEPAD_DPAD_RIGHT != 0 {
        at = (at + 1).min(count - 1);
    }
    if step & GAMEPAD_DPAD_UP != 0 {
        at = at.saturating_sub(cols);
    }
    if step & GAMEPAD_DPAD_DOWN != 0 {
        at = (at + cols).min(count - 1);
    }
    menu.pad_cursor = Some(at);
    // Keep the row in view: tiles are 62 tall with 6 between.
    let row_top = (at / cols) as f32 * 68.0;
    let view = node.size().y * node.inverse_scale_factor();
    if row_top < scroll.0.y {
        scroll.0.y = row_top;
    } else if row_top + 62.0 > scroll.0.y + view {
        scroll.0.y = row_top + 62.0 - view;
    }
    if pressed & GAMEPAD_SOUTH != 0 {
        activate(&mut menu, &Click::Tile(at), &sources, &mut queue);
    }
    if pressed & GAMEPAD_WEST != 0 {
        open_give_choices(&mut menu, at, None, &sources);
    }
}

/// Opens tile `index`'s right-click menu at `at` when it is a weapon.
fn open_give_choices(menu: &mut SpawnMenu, index: usize, at: Option<Vec2>, sources: &Sources) {
    let (tab, category, game, search) = (menu.tab, menu.category, menu.game, menu.search.clone());
    let list = tiles(tab, category, game, &sources.refs(menu), &search);
    match list.get(index) {
        Some(Tile {
            label,
            item: Item::Give(weapon),
        }) => {
            diag::info!(Console, "spawnmenu: give choices for {label} ({weapon})");
            menu.context = Some(GiveChoices {
                label: label.clone(),
                weapon: weapon.clone(),
                at,
                choice: 0,
            });
        }
        Some(_) => {
            menu.context = None;
            menu.status = "Weapons only".into();
        }
        None => menu.context = None,
    }
}

/// Right-click a weapon tile: give it as primary or secondary. A left click
/// anywhere off the choices closes them.
pub(crate) fn context_spawn_menu(
    mut menu: ResMut<SpawnMenu>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &Click)>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    sources: Sources,
) {
    if !menu.open {
        return;
    }
    if mouse.get_just_pressed().next().is_some() {
        // The mouse takes over from the pad.
        menu.pad_cursor = None;
    }
    if keys.just_pressed(KeyCode::Escape) {
        menu.context = None;
    }
    let over_choices = buttons
        .iter()
        .any(|(interaction, click)| matches!(click, Click::Give(_)) && *interaction != Interaction::None);
    if mouse.just_pressed(MouseButton::Left) && !over_choices {
        menu.context = None;
    }
    if !mouse.just_pressed(MouseButton::Right) {
        return;
    }
    menu.context = None;
    let hovered = buttons.iter().find_map(|(interaction, click)| match (interaction, click) {
        (Interaction::Hovered | Interaction::Pressed, Click::Tile(index)) => Some(*index),
        _ => None,
    });
    let Some(index) = hovered else {
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let scale = ui_scale.0.max(0.01);
    let screen = Vec2::new(window.width(), window.height()) / scale;
    let cursor = window.cursor_position().unwrap_or(screen * 0.5) / scale;
    let at = cursor.min(screen - CONTEXT_SIZE - 4.0).max(Vec2::ZERO);
    open_give_choices(&mut menu, index, Some(at), &sources);
}

/// Pad colours on the tiles and the right-click rows, and the right-click
/// menu's place and title.
#[allow(clippy::type_complexity)]
pub(crate) fn paint_spawn_menu(
    menu: Res<SpawnMenu>,
    mut buttons: Query<(&Click, &Interaction, &mut BackgroundColor)>,
    mut context: Query<(&mut Node, &mut Visibility), With<SpawnMenuContext>>,
    mut title: Query<&mut Text, With<SpawnMenuContextTitle>>,
) {
    if let Ok((mut node, mut visibility)) = context.single_mut() {
        match menu.context.as_ref().filter(|_| menu.open) {
            Some(choices) => {
                *visibility = Visibility::Inherited;
                match choices.at {
                    Some(at) => {
                        node.left = px(at.x);
                        node.top = px(at.y);
                        node.margin = UiRect::ZERO;
                    }
                    None => {
                        node.left = percent(50);
                        node.top = percent(50);
                        node.margin = UiRect {
                            left: px(-CONTEXT_SIZE.x * 0.5),
                            top: px(-CONTEXT_SIZE.y * 0.5),
                            ..UiRect::ZERO
                        };
                    }
                }
                if let Ok(mut text) = title.single_mut()
                    && text.0 != choices.label
                {
                    text.0 = choices.label.clone();
                }
            }
            None => *visibility = Visibility::Hidden,
        }
    }
    if !menu.open {
        return;
    }
    for (click, interaction, mut color) in &mut buttons {
        let hovered = *interaction != Interaction::None;
        let want = match click {
            Click::Tile(index) => {
                if menu.pad_cursor == Some(*index) && menu.context.is_none() {
                    TILE_PAD
                } else if hovered {
                    TILE_HOVER
                } else {
                    TILE
                }
            }
            Click::Give(slot) => {
                let picked = menu.pad_cursor.is_some()
                    && menu
                        .context
                        .as_ref()
                        .is_some_and(|choices| GIVE_CHOICES[choices.choice].0 == *slot);
                if picked || hovered { TILE_HOVER } else { TAB_OFF }
            }
            _ => continue,
        };
        if color.0 != want {
            color.0 = want;
        }
    }
}

/// The pad while a prop is carried with the menu shut (hold RT to grab, as
/// the mouse's left button): D-pad up/down push it away and pull it in, left
/// and right turn it 45 degrees, LB/RB shrink and grow it. Those buttons do
/// nothing else meanwhile.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pad_sandbox_actions(
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    mut menu: ResMut<SpawnMenu>,
    console: Res<ConsoleState>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
) {
    if menu.open || console.open || !carrying_prop(&presented, local.0) {
        return;
    }
    let (held, pressed) = pad_bits(&native, &gamepads);
    let tools = DPAD | GAMEPAD_LEFT_SHOULDER | GAMEPAD_RIGHT_SHOULDER;
    menu.pad_swallow |= held & tools;
    for (bit, op) in [
        (GAMEPAD_DPAD_UP, SandboxOp::Carry(1)),
        (GAMEPAD_DPAD_DOWN, SandboxOp::Carry(-1)),
        (GAMEPAD_DPAD_LEFT, SandboxOp::Rotate { yaw: 450, pitch: 0, snap: true }),
        (GAMEPAD_DPAD_RIGHT, SandboxOp::Rotate { yaw: -450, pitch: 0, snap: true }),
        (GAMEPAD_LEFT_SHOULDER, SandboxOp::Resize(-1)),
        (GAMEPAD_RIGHT_SHOULDER, SandboxOp::Resize(1)),
    ] {
        if pressed & bit == 0 {
            continue;
        }
        diag::info!(Console, "sandbox pad: {op:?}");
        if let Some(inbox) = inbox.as_deref_mut() {
            let request_id = seq.allocate();
            let _ = inbox.push(local.0, ClientAction::Sandbox { request_id, op });
        }
    }
}

/// This player holds a prop with the physics gun or empty hands.
fn carrying_prop(presented: &PresentedSnapshot, local: sim::ClientId) -> bool {
    presented.alive_player(local).is_some_and(|ps| ps.weapon == 0)
        && presented
            .snapshot()
            .is_some_and(|s| s.meta.sandbox_props.iter().any(|p| p.held_by == Some(local)))
}

/// Buttons a `pad` command holds, and until when (seconds of app time).
#[derive(Resource, Default)]
pub(crate) struct PadInjection {
    buttons: u32,
    until: f32,
}

fn pad_button_bit(name: &str) -> Option<u32> {
    Some(match name.to_ascii_lowercase().as_str() {
        "a" | "south" | "cross" => GAMEPAD_SOUTH,
        "b" | "east" | "circle" => GAMEPAD_EAST,
        "x" | "west" | "square" => GAMEPAD_WEST,
        "y" | "north" | "triangle" => GAMEPAD_NORTH,
        "lb" | "l1" => GAMEPAD_LEFT_SHOULDER,
        "rb" | "r1" => GAMEPAD_RIGHT_SHOULDER,
        "lt" | "l2" => GAMEPAD_LEFT_TRIGGER,
        "rt" | "r2" => GAMEPAD_RIGHT_TRIGGER,
        "back" | "select" | "view" => GAMEPAD_SELECT,
        "start" | "menu" => frame::GAMEPAD_START,
        "ls" | "l3" => GAMEPAD_LEFT_THUMB,
        "rs" | "r3" => frame::GAMEPAD_RIGHT_THUMB,
        "up" => GAMEPAD_DPAD_UP,
        "down" => GAMEPAD_DPAD_DOWN,
        "left" => GAMEPAD_DPAD_LEFT,
        "right" => GAMEPAD_DPAD_RIGHT,
        _ => return None,
    })
}

/// Adds the `pad` command's buttons to the pad state everything else reads,
/// as a connected controller would (test input; no device is touched).
pub(crate) fn inject_pad(
    time: Res<Time>,
    mut injection: ResMut<PadInjection>,
    mut native: ResMut<NativeGamepadInput>,
) {
    if injection.buttons == 0 {
        return;
    }
    if time.elapsed_secs() >= injection.until {
        injection.buttons = 0;
        return;
    }
    native.inject(injection.buttons);
}

pub(crate) fn prop_category(name: &str) -> &'static str {
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    // Building pieces: what used to be built from blocks is placed as these.
    if has(&[
        "wall",
        "fence",
        "barrier",
        "railing",
        "stair",
        "step",
        "ramp",
        "door",
        "window",
        "container",
        "scaffold",
        "pillar",
        "column",
        "beam",
        "girder",
        "plank",
        "board",
        "roof",
        "awning",
        "shed",
        "gate",
        "ladder",
        "pipe",
        "concrete",
        "jersey",
        "hesco",
        "sandbag",
        "post",
        "sign",
    ]) && !has(&["wallchunk", "foliage_", "cardboard"])
    {
        return "Structures";
    }
    if name.starts_with("vehicle_") {
        // Drivable cars only; wrecks and loose doors are junk.
        if assets::sandbox::drivable_vehicle(name) { "Vehicles" } else { "Junk" }
    } else if name.starts_with("foliage_") || has(&["tree", "literock", "woodlog", "shrub", "bush"])
    {
        "Nature"
    } else if name.starts_with("mil_")
        || name.starts_with("bc_")
        || has(&["plasticcase", "barrier", "hesco", "sandbag", "ammo"])
    {
        "Military"
    } else if name.starts_with("food_")
        || has(&["banana", "citrus", "fruit", "soup", "bottle", "snack"])
    {
        "Food"
    } else if has(&[
        "furniture",
        "chair",
        "table",
        "couch",
        "bed",
        "mattress",
        "desk",
        "tub",
        "stove",
        "refrigerator",
        "washer",
        "radiator",
        "sink",
        "faucet",
        "clock",
        "lamp",
        "pew",
        "picture",
        "laptop",
        "radio",
        "tv",
    ]) {
        "Furniture"
    } else if has(&[
        "wallchunk",
        "rebar",
        "cinderblock",
        "pallet",
        "tire",
        "barrel",
        "dumpster",
        "trashcan",
        "crate",
        "box",
        "bucket",
        "pot_",
        "pan_",
        "junk",
        "bike",
        "hub_cap",
    ]) {
        "Junk"
    } else {
        "Misc"
    }
}

const PROP_CATEGORIES: [&str; 8] = [
    "All",
    "Structures",
    "Furniture",
    "Military",
    "Nature",
    "Junk",
    "Food",
    "Misc",
];

pub(crate) fn prop_label(name: &str) -> String {
    let mut stem = name;
    for prefix in [
        "com_",
        "me_",
        "ch_",
        "mil_",
        "bc_",
        "vehicle_",
        "foliage_",
        "prop_misc_",
    ] {
        if let Some(rest) = stem.strip_prefix(prefix) {
            stem = rest;
            break;
        }
    }
    stem.replace('_', " ")
}

const WEAPON_CATEGORIES: [&str; 9] = [
    "All",
    "Assault",
    "SMG",
    "LMG",
    "Sniper",
    "Shotgun",
    "Pistols",
    "Launchers",
    "Special",
];

/// The WEAPONS tab's game filter; the first shows every game.
pub(crate) const WEAPON_GAMES: [&str; 14] = [
    "All Games",
    "COD4",
    "COD4 Campaign",
    "WaW",
    "WaW Zombies",
    "MW2",
    "BO1",
    "BO1 Zombies",
    "BO1 Campaign",
    "MW3",
    "BO2",
    "BO2 Zombies",
    "CoDOL",
    "NX1",
];

/// The game a weapon key (`iw4:mp5k`) comes from, as players name it: a
/// campaign, zombies or Special Ops gun names its mode too.
pub(crate) fn weapon_game(short: &str) -> Option<&'static str> {
    use assets::AssetNamespace as N;
    let (namespace, name) = short.split_once(':')?;
    let (ns, game) = match namespace {
        "iw3" => (N::Iw3, "COD4"),
        "t4" => (N::T4, "WaW"),
        "iw4" => (N::Iw4, "MW2"),
        "iw5" => (N::Iw5, "MW3"),
        "t5" => (N::T5, "BO1"),
        "t6" => (N::T6, "BO2"),
        "nx1" => return Some("NX1"),
        "codol" => return Some("CoDOL"),
        _ => return None,
    };
    Some(assets::extra_weapon_group(ns, name).unwrap_or(game))
}

pub(crate) fn weapon_category(category: Option<assets::CacAuthoredCategory>) -> &'static str {
    use assets::CacAuthoredCategory as C;
    match category {
        Some(C::Assault) => "Assault",
        Some(C::Smg) => "SMG",
        Some(C::Lmg) => "LMG",
        Some(C::Sniper) => "Sniper",
        Some(C::Shotgun | C::Cqb) => "Shotgun",
        Some(C::Pistol | C::MachinePistol) => "Pistols",
        Some(C::Projectile) => "Launchers",
        Some(C::Riot | C::Special) | None => "Special",
    }
}

fn categories(tab: Tab) -> &'static [&'static str] {
    match tab {
        Tab::Props => &PROP_CATEGORIES,
        Tab::Vehicles => &VEHICLE_CATEGORIES,
        Tab::Weapons => &WEAPON_CATEGORIES,
        // CoD Online wears only its own soldiers: those on the map.
        Tab::Skins if diag::edition::is_cod_online() => &CODOL_SKIN_CATEGORIES,
        Tab::Skins => &SKIN_CATEGORIES,
        Tab::Maps if diag::edition::is_cod_online() => &CODOL_MAP_CATEGORIES,
        Tab::Maps => &MAP_CATEGORIES,
        Tab::Npcs | Tab::Entities | Tab::Modes | Tab::Utilities => &[],
    }
}

/// The MAPS tab's groups: every map, then one group per game.
const MAP_CATEGORIES: [&str; 14] = [
    "All", "Sandbox", "MW2", "Campaign", "Zombies", "Spec Ops", "MW3", "BO1", "BO2", "COD4", "WaW",
    "CoD Online", "NX1", "Other",
];

/// The MAPS tab's groups in CoD Online, which lists only its own maps.
const CODOL_MAP_CATEGORIES: [&str; 4] = ["All", "Multiplayer", "Zombies", "Campaign"];

/// The MAPS group a listed map belongs to.
fn map_group(map: &str) -> &'static str {
    if diag::edition::is_cod_online() && assets::codol_mission_title(map).is_some() {
        return "Campaign";
    }
    match assets::level_kind(map) {
        Some(assets::LevelKind::Campaign) => return "Campaign",
        Some(assets::LevelKind::Zombies) => return "Zombies",
        Some(assets::LevelKind::SpecOps) => return "Spec Ops",
        None => {}
    }
    let (game, zone) = map.split_once(':').unwrap_or(("iw4", map));
    match game {
        "iw4" if !zone.starts_with("mp_") => "Campaign",
        "iw4" => "MW2",
        "iw5" => "MW3",
        "t5" => "BO1",
        "t6" => "BO2",
        "iw3" => "COD4",
        "t4" => "WaW",
        "nx1" => "NX1",
        "codol" if zone.starts_with("zm_") => "Zombies",
        "codol" if diag::edition::is_cod_online() => "Multiplayer",
        "codol" => "CoD Online",
        _ => "Other",
    }
}

/// Outfits first (the catalog Create a Class uses, one tile per family),
/// then the catalog's sections; the rest are Customize: any body and head,
/// mixed freely. Favourites live in the Appearance menu.
const SKIN_CATEGORIES: [&str; 9] = [
    "Outfits",
    "Soldiers",
    "Characters",
    "Zombies",
    "Civilians",
    "Custom: This Map",
    "Custom: MP",
    "Custom: Campaign",
    "Custom: Heads",
];

/// Games the SKINS outfit lists can be narrowed to: (chip, record game).
const SKIN_GAMES: [(&str, &str); 7] = [
    ("All Games", ""),
    ("COD4", "iw3"),
    ("WaW", "t4"),
    ("MW2", "iw4"),
    ("BO1", "t5"),
    ("MW3", "iw5"),
    ("BO2", "t6"),
];

/// Which outfits a SKINS outfit category lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutfitList {
    All,
    Section(outfits::Section),
}

/// The outfit list a SKINS category shows, or None for a Custom one.
/// SKINS in CoD Online: no other game's outfits or other maps' soldiers.
const CODOL_SKIN_CATEGORIES: [&str; 2] = ["Custom: This Map", "Custom: Heads"];

fn outfit_list(category: usize) -> Option<OutfitList> {
    Some(match categories(Tab::Skins).get(category).copied()? {
        "Outfits" => OutfitList::All,
        "Soldiers" => OutfitList::Section(outfits::Section::Soldiers),
        "Characters" => OutfitList::Section(outfits::Section::Characters),
        "Zombies" => OutfitList::Section(outfits::Section::Zombies),
        "Civilians" => OutfitList::Section(outfits::Section::Civilians),
        _ => return None,
    })
}

/// "Every Map" (borrow any indexed car, the map loading again) is built but
/// not offered: every map has the default car instead.
const VEHICLE_CATEGORIES: [&str; 1] = ["This Map"];

/// `mp_body_tf141_desert_assault_a` → `TF141 DESERT ASSAULT A`.
fn skin_label(name: &str) -> String {
    if let Some(label) = assets::codol_characters::character_label(name) {
        return label;
    }
    let short = name
        .rsplit_once("mp_body_")
        .map(|(_, rest)| rest)
        .or_else(|| name.strip_prefix("body_complete_sp_"))
        .or_else(|| name.strip_prefix("body_"))
        .or_else(|| name.strip_prefix("head_"))
        .or_else(|| name.rsplit_once("_mp_head_").map(|(_, rest)| rest))
        .unwrap_or(name);
    short.replace('_', " ").to_ascii_uppercase()
}

fn line(label: &str, command: &str) -> Tile {
    Tile {
        label: label.to_owned(),
        item: Item::Line(command.to_owned()),
    }
}

fn map_label(map: &str) -> String {
    if let Some(title) = assets::level_title(map) {
        return title;
    }
    let (game, zone) = map.split_once(':').unwrap_or(("iw4", map));
    if game == "nx1" {
        return zone.trim_start_matches("mp_").to_ascii_uppercase();
    }
    if !zone.starts_with("mp_") && game == "iw4" {
        return format!("SP: {}", zone.replace('_', " ").to_ascii_uppercase());
    }
    let name = zone
        .trim_start_matches("mp_")
        .replace('_', " ")
        .to_ascii_uppercase();
    match game {
        "iw5" => format!("MW3: {name}"),
        "t5" => format!("BO1: {name}"),
        "t6" => format!("BO2: {name}"),
        "iw3" => format!("COD4: {name}"),
        "t4" => format!("WaW: {name}"),
        _ => name,
    }
}

/// The tab's tiles in `category`, or in every category when searching,
/// keeping those whose label holds every word of `search`.
fn tiles(tab: Tab, category: usize, game: usize, refs: &Refs<'_>, search: &str) -> Vec<Tile> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    // SKINS searches the outfit catalog (its names and aliases), not labels:
    // inside the category's list, or every outfit from a Custom one.
    if tab == Tab::Skins && !diag::edition::is_cod_online() {
        match (outfit_list(category), words.is_empty()) {
            (Some(list), _) => return outfit_tiles(refs, search, list),
            (None, false) => return outfit_tiles(refs, search, OutfitList::All),
            (None, true) => {}
        }
    }
    let category = if words.is_empty() { category } else { 0 };
    let mut list = all_tiles(tab, category, game, refs);
    if !words.is_empty() {
        list.retain(|tile| {
            let label = tile.label.to_lowercase();
            words.iter().all(|word| label.contains(word.as_str()))
        });
    }
    list
}

/// SKINS → Outfits: Team Default, then one tile per family (a family of one
/// wears it at once; a larger one searches its variants), or with a search,
/// every matching outfit. Sandbox offers every validated, non-excluded outfit.
fn outfit_tiles(refs: &Refs<'_>, search: &str, list: OutfitList) -> Vec<Tile> {
    let here = refs.bodies.map(|b| b.wearable_bodies()).unwrap_or_default();
    let catalog = assets::outfit_catalog::catalog();
    let game = SKIN_GAMES.get(refs.skin_game).map_or("", |(_, game)| *game);
    let listed = |outfit: &&assets::outfit_catalog::Outfit| {
        // CoD Online's and NX1's are worn from Appearance, which Sandbox follows.
        !matches!(outfit.game, "codol" | "nx1")
            && (game.is_empty() || outfit.game == game)
            && match list {
                OutfitList::All => true,
                OutfitList::Section(section) => outfit.naming.section == section,
            }
    };
    let mut out = Vec::new();
    if !refs.skin_picker {
        out.push(line("Third Person (preview)", "thirdperson"));
    }
    if assets::sandbox::skins::index().is_none() {
        out.push(match assets::sandbox::skins::index_progress() {
            Some((done, total)) => line(
                &format!("Finding soldiers on every map... {done}/{total}"),
                "sandbox skin index status",
            ),
            None => line("Find Soldiers on All Maps", "sandbox skin index"),
        });
        return out;
    }
    let wear = |outfit: &assets::outfit_catalog::Outfit, label: String| {
        let mut label = label.to_ascii_uppercase();
        if !here.contains(&outfit.body.as_str()) {
            label.push_str("  (loads)");
        }
        line(&label, &format!("sandbox skin {}", outfit.wardrobe_name()))
    };
    let query = search.trim();
    if !query.is_empty() {
        let found: Vec<&assets::outfit_catalog::Outfit> = catalog
            .outfits
            .iter()
            .filter(listed)
            .filter(|outfit| outfits::matches(&outfit.naming, query))
            .collect();
        // Inside one family (its tile searches it) the tiles name variants only.
        let one_family = found.windows(2).all(|pair| pair[0].naming.family == pair[1].naming.family);
        out.extend(found.into_iter().map(|outfit| {
            let label = if one_family { outfit.variant_label() } else { outfit.label() };
            wear(outfit, label)
        }));
        return out;
    }
    out.push(line("Team Default", "sandbox skin reset"));
    let mut families: Vec<(
        &outfits::Section,
        &str,
        Vec<&assets::outfit_catalog::Outfit>,
    )> = Vec::new();
    for outfit in catalog.outfits.iter().filter(listed) {
        match families.iter_mut().find(|(section, family, _)| {
            **section == outfit.naming.section && *family == outfit.naming.family
        }) {
            Some((_, _, members)) => members.push(outfit),
            None => families.push((&outfit.naming.section, &outfit.naming.family, vec![outfit])),
        }
    }
    for (_, family, members) in families {
        match members.as_slice() {
            [only] => out.push(wear(only, family.to_owned())),
            _ => out.push(line(
                &format!("{}  ({})", family.to_ascii_uppercase(), members.len()),
                &format!(
                    "spawnmenu search {}",
                    family.to_ascii_lowercase().replace(['(', ')'], "")
                ),
            )),
        }
    }
    out
}

fn all_tiles(tab: Tab, category: usize, game: usize, refs: &Refs<'_>) -> Vec<Tile> {
    let Refs {
        bodies,
        props,
        weapons,
        strings,
        maps,
        sandbox_maps,
        skin_picker,
        skate_available,
        skin_game: _,
    } = *refs;
    let wanted = categories(tab).get(category).copied().unwrap_or("All");
    // `None`: every game.
    let wanted_game = WEAPON_GAMES
        .get(game)
        .copied()
        .filter(|_| game != 0 && !diag::edition::is_cod_online());
    match tab {
        Tab::Props => props.map_or_else(Vec::new, |props| {
            props
                .0
                .iter()
                .enumerate()
                // Drivable cars have a tab of their own.
                .filter(|(_, prop)| !assets::sandbox::drivable_vehicle(&prop.name))
                .filter(|(_, prop)| wanted == "All" || prop_category(&prop.name) == wanted)
                .map(|(index, prop)| Tile {
                    label: prop_label(&prop.name),
                    item: Item::Prop(index as u16),
                })
                .collect()
        }),
        Tab::Vehicles => {
            let here = |name: &str| {
                props.is_some_and(|props| props.0.iter().any(|prop| prop.name == name))
            };
            let mut out: Vec<Tile> = props.map_or_else(Vec::new, |props| {
                props
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, prop)| assets::sandbox::drivable_vehicle(&prop.name))
                    .map(|(index, prop)| Tile {
                        label: prop_label(&prop.name),
                        item: Item::Prop(index as u16),
                    })
                    .collect()
            });
            // Every map's intact cars: one from elsewhere is brought from its
            // map (the map loads again).
            if wanted == "Every Map" {
                match assets::sandbox::skins::index() {
                    Some(index) => out.extend(
                        index.vehicles().into_iter().filter(|name| !here(name)).map(|name| {
                            line(
                                &format!("{}  (loads)", prop_label(name)),
                                &format!("sandbox car {name}"),
                            )
                        }),
                    ),
                    None => out.push(match assets::sandbox::skins::index_progress() {
                        Some((done, total)) => line(
                            &format!("Finding cars on every map... {done}/{total}"),
                            "sandbox skin index status",
                        ),
                        None => line(
                            "Find Cars on All Maps",
                            "sandbox skin index",
                        ),
                    }),
                }
            } else if out.is_empty() {
                out.push(line(
                    "No cars on this map",
                    "vehicle list",
                ));
            }
            out
        }
        Tab::Weapons => {
            let mut out: Vec<Tile> = Vec::new();
            if (wanted == "All" || wanted == "Special") && wanted_game.is_none() {
                out.push(line("Physics Gun", "sandbox physgun"));
                out.push(line("Empty Hands", "sandbox unarm"));
            }
            // Other games' toys stay out of CoD Online.
            if (wanted == "All" || wanted == "Special") && wanted_game.is_none() && !diag::edition::is_cod_online() {
                out.push(if skate_available {
                    line("Skateboard (on / off)", "skate")
                } else {
                    Tile { label: "Skateboard (unavailable)".into(), item: Item::Disabled }
                });
                out.push(line("Faith Runner (on / off)", "faith"));
                out.push(line("Web Swing (on / off)", "swing"));
                out.push(line("Portal Gun (on / off)", "portalgun"));
            }
            if let Some(weapons) = weapons {
                let mut rows: Vec<(String, String)> = weapons
                    .0
                    .weapon_families()
                    .offered()
                    .filter(|family| {
                        matches!(
                            family.slot,
                            assets::FamilySlot::Primary | assets::FamilySlot::Secondary
                        )
                    })
                    .filter(|family| {
                        family
                            .base
                            .is_some_and(|id| weapons.0.gun_xmodel_of(id).is_some())
                    })
                    .filter(|family| wanted == "All" || weapon_category(family.category) == wanted)
                    // CoD Online offers only its own guns.
                    .filter(|family| {
                        !diag::edition::is_cod_online() || family.key.namespace == assets::AssetNamespace::Codol
                    })
                    .filter(|family| {
                        wanted_game.is_none_or(|game| weapon_game(&family.key.short()) == Some(game))
                    })
                    .map(|family| {
                        let short = family.key.short();
                        let key = family.display_key.trim_start_matches('@');
                        let label = assets::extra_weapon_caption(family.key.namespace, &family.key.base)
                            .map(str::to_owned)
                            .or_else(|| strings.and_then(|strings| strings.0.text(key)).map(str::to_owned))
                            .unwrap_or_else(|| {
                                // No localized name (COD4 ships none in
                                // common_mp): the bare weapon name.
                                short
                                    .split_once(':')
                                    .map_or(short.as_str(), |(_, name)| name)
                                    .to_ascii_uppercase()
                            });
                        // The same gun from two games reads as a duplicate
                        // without the game it comes from (CoD Online lists
                        // only its own).
                        let label = match weapon_game(&short) {
                            Some(game) if !diag::edition::is_cod_online() => format!("{label} ({game})"),
                            _ => label,
                        };
                        (label, short)
                    })
                    .collect();
                rows.sort();
                rows.dedup_by(|a, b| a.1 == b.1);
                out.extend(
                    rows.into_iter()
                        .map(|(label, short)| Tile {
                            label,
                            item: Item::Give(short),
                        }),
                );
            }
            out
        }
        Tab::Npcs => vec![
            line("Soldier", "sandbox npc add 1"),
            line("Squad of 5", "sandbox npc add 5"),
            line("Target Dummy", "sandbox npc dummy 1"),
            line("Bring NPCs Here", "sandbox npc here"),
            line("Freeze NPCs", "sandbox npc hold on"),
            line("Unfreeze NPCs", "sandbox npc hold off"),
            line("Outfits: Map's Soldiers", "sandbox bots default"),
            line("Outfits: Random", "sandbox bots any"),
            line("Outfits: Soldiers", "sandbox bots soldiers"),
            line("Outfits: Characters", "sandbox bots characters"),
            line("Outfits: Zombies", "sandbox bots zombies"),
            line("Outfits: Civilians", "sandbox bots civilians"),
        ]
        .into_iter()
        .chain(outfits::BOT_PACKS.iter().enumerate().map(|(index, pack)| {
            line(
                &format!("Pack: {}", pack.label),
                &format!("sandbox bots pack {}", index + 1),
            )
        }))
        .collect(),
        Tab::Entities => std::iter::once(Tile {
            label: "Care Package".to_owned(),
            item: Item::Op(SandboxOp::CarePackage),
        })
        // The killstreaks, handed over ready to call in.
        .chain(
            gamemode_iw4::killstreaks::Killstreak::offered(sim::streak_set())
                .iter()
                .filter(|streak| assets::streak_playable(**streak))
                .map(|streak| Tile {
                    label: format!("Killstreak: {}", streak.title(sim::streak_set())),
                    item: Item::Op(SandboxOp::Streak(streak.wire_tag())),
                }),
        )
        .collect(),
        Tab::Modes => vec![
            line("Environment: Time, Weather, Fog", "env open"),
            line("Photo Mode", "photomode on"),
            line("Gun Game: Edit Gun Order", "gungame open"),
            line("Minecraft Zombies (in the Minecraft world)", "mczombies on"),
            line("Titanfall Pilot Movement", "movestyle pilot"),
            line("Counter-Strike Mode (KZ)", "movestyle kz"),
            line("Counter-Strike Mode (Auto-Bhop / Surf)", "movestyle bhop"),
            line("MW2 Movement (normal)", "movestyle mw2"),
            if skate_available {
                line("Skateboarding (on / off)", "skate")
            } else {
                Tile { label: "Skateboarding (unavailable)".into(), item: Item::Disabled }
            },
            line("Mirror's Edge: Faith Runner (on / off)", "faith"),
            line("Web Swinging (on / off)", "swing"),
            line("Just Cause: Grapple + Parachute (on / off)", "grapple"),
            line("Portal Gun (on / off)", "portalgun"),
            line("Physics Gun", "sandbox physgun"),
            line("Snowmobile (spawn; Use to ride)", "sandbox prop vehicle_snowmobile"),
            line("Cliffhanger: Snowmobiles (map)", "sandbox map cliffhanger"),
            line("SSX Snowboarding (on / off)", "ssx"),
            line("Skidrow Run (map)", "map sandbox_skidrow_run"),
            line("Movement Playground (map)", "map sandbox_movement"),
            line("Rooftops (map)", "map sandbox_rooftops"),
        ],
        Tab::Utilities => vec![
            Tile {
                label: "Undo Last Prop (Z)".to_owned(),
                item: Item::Op(SandboxOp::Undo),
            },
            Tile {
                label: "Remove All Props".to_owned(),
                item: Item::Op(SandboxOp::Clear),
            },
            line("Empty Hands", "sandbox unarm"),
            line("Save Map", "sandbox save"),
            line("Reload Map", "sandbox reload"),
            line("God Mode", "god"),
            line("Noclip", "noclip"),
            line("Noclip Speed: Slow", "noclip_speed 150"),
            line("Noclip Speed: Normal", "noclip_speed 400"),
            line("Noclip Speed: Fast", "noclip_speed 1200"),
            line("Infinite Ammo", "infammo"),
            line("Third Person", "thirdperson"),
            line("Moon Gravity", "g_gravity 200"),
            line("Super Jump", "jump_height 300"),
            line("Normal Physics", "physics_reset"),
            line("Save Position", "savepos"),
            line("Load Position", "loadpos"),
            line("Drop Weapon", "dropweapon"),
            line("Respawn", "kill"),
        ],
        Tab::Skins => {
            let mut out = Vec::new();
            if !skin_picker {
                out.push(line("Third Person (preview)", "thirdperson"));
            }
            let here_bodies = bodies.map(|b| b.wearable_bodies()).unwrap_or_default();
            let here_heads = bodies.map(|b| b.wearable_heads()).unwrap_or_default();
            let index = assets::sandbox::skins::index();
            // Every map's soldiers need the index; offer to build it.
            let other_maps = |campaign: bool, out: &mut Vec<Tile>| {
                let Some(index) = index.as_deref() else {
                    out.push(match assets::sandbox::skins::index_progress() {
                        Some((done, total)) => line(
                            &format!("Finding soldiers on every map... {done}/{total}"),
                            "sandbox skin index status",
                        ),
                        None => line("Find Soldiers on All Maps", "sandbox skin index"),
                    });
                    return;
                };
                for (name, in_campaign) in index.bodies() {
                    if in_campaign != campaign {
                        continue;
                    }
                    let mut label = skin_label(name);
                    if !here_bodies.contains(&name) {
                        label.push_str("  (loads)");
                    }
                    out.push(line(&label, &format!("sandbox skin {name}")));
                }
            };
            match wanted {
                "Custom: MP" => other_maps(false, &mut out),
                "Custom: Campaign" => other_maps(true, &mut out),
                "Custom: Heads" => {
                    out.push(line("Matching Head", "sandbox skin head auto"));
                    out.push(line("No Head", "sandbox skin head none"));
                    out.extend(here_heads.iter().map(|name| {
                        line(&skin_label(name), &format!("sandbox skin head {name}"))
                    }));
                }
                _ => {
                    out.push(line("Team Default", "sandbox skin reset"));
                    out.extend(
                        here_bodies
                            .iter()
                            .map(|name| line(&skin_label(name), &format!("sandbox skin {name}"))),
                    );
                }
            }
            out
        }
        Tab::Maps => {
            let mut out: Vec<Tile> = Vec::new();
            // jmod's Sandbox layouts are built on other games' maps.
            if matches!(wanted, "All" | "Sandbox") && !diag::edition::is_cod_online() {
                out.extend(sandbox_maps.iter().map(|name| {
                    line(
                        &format!("SANDBOX: {}", name.replace('_', " ").to_ascii_uppercase()),
                        &format!(
                            "sandbox map {}",
                            assets::sandbox::layout::sandbox_zone_for_map(name)
                        ),
                    )
                }));
            }
            let mut listed: Vec<&String> = maps
                .iter()
                .filter(|map| {
                    !diag::edition::is_cod_online()
                        || map.starts_with("codol:")
                        || assets::codol_mission_title(map).is_some()
                })
                .filter(|map| wanted == "All" || map_group(map) == wanted)
                .collect();
            // "All" keeps each game's maps together, in the groups' order.
            listed.sort_by_key(|map| {
                categories(Tab::Maps)
                    .iter()
                    .position(|group| *group == map_group(map))
            });
            out.extend(
                listed
                    .into_iter()
                    .map(|map| line(&map_label(map), &format!("sandbox map {map}"))),
            );
            out
        }
    }
}

/// Rebuilds the tabs, sidebar and tiles when the tab, category or catalog
/// changed, and shows or hides the panel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_spawn_menu(
    mut commands: Commands,
    mut menu: ResMut<SpawnMenu>,
    font: Option<Res<SpawnMenuFont>>,
    sources: Sources,
    mut root: Query<(&mut Visibility, Entity), With<SpawnMenuRoot>>,
    (tabs, close, column): (
        Query<Entity, With<SpawnMenuTabs>>,
        Query<Entity, With<SkinPickerHeader>>,
        Query<Entity, With<SpawnMenuColumn>>,
    ),
    mut title: Query<&mut Text, (With<SpawnMenuTitle>, Without<SpawnMenuSearch>, Without<SpawnMenuStatus>)>,
    mut tab_buttons: Query<(&Click, &mut BackgroundColor), With<Button>>,
    sidebar: Query<Entity, With<SpawnMenuSidebar>>,
    mut grid: Query<(Entity, &mut ScrollPosition), With<SpawnMenuGrid>>,
    mut status: Query<&mut Text, With<SpawnMenuStatus>>,
    mut search: Query<&mut Text, (With<SpawnMenuSearch>, Without<SpawnMenuStatus>)>,
) {
    let Ok((mut visibility, root)) = root.single_mut() else {
        return;
    };
    if !menu.open {
        *visibility = Visibility::Hidden;
        return;
    }
    *visibility = Visibility::Inherited;
    if let Ok(mut text) = search.single_mut() {
        let shown = match (menu.search.is_empty(), menu.typing) {
            (true, false) => "Search (type)".to_owned(),
            (_, true) => format!("> {}_", menu.search),
            (false, false) => format!("> {}", menu.search),
        };
        if text.0 != shown {
            text.0 = shown;
        }
    }
    for (click, mut color) in &mut tab_buttons {
        match click {
            Click::Search => {
                color.0 = if menu.typing { SEARCH_ON } else { TAB_OFF };
            }
            Click::Tab(tab) => {
                color.0 = if *tab == menu.tab { TAB_ON } else { TAB_OFF };
            }
            Click::Category(index) => {
                color.0 = if *index == menu.category {
                    TAB_ON
                } else {
                    TAB_OFF
                };
            }
            Click::Game(index) => {
                color.0 = if *index == menu.game { TAB_ON } else { TAB_OFF };
            }
            Click::SkinGame(index) => {
                color.0 = if *index == menu.skin_game {
                    TAB_ON
                } else {
                    TAB_OFF
                };
            }
            Click::Tile(_) | Click::Give(_) | Click::CloseSkinPicker => {}
        }
    }
    let prop_n = sources.props.as_ref().map_or(0, |props| props.0.len());
    let weapon_n = sources
        .weapons
        .as_ref()
        .map_or(0, |w| std::sync::Arc::as_ptr(&w.0) as usize);
    // The SKINS lists change as the index is built.
    let skins_n = match (menu.tab, assets::sandbox::skins::index_progress()) {
        (Tab::Skins | Tab::Vehicles, Some((done, _))) => done + 1,
        (Tab::Skins | Tab::Vehicles, None) => assets::sandbox::skins::index().map_or(0, |index| 100_000 + index.zones.len()),
        _ => 0,
    };
    let want = (
        menu.tab,
        menu.category,
        menu.game + 1000 * menu.skin_game,
        prop_n,
        weapon_n,
        skins_n,
        menu.tab == Tab::Weapons && sources.skate_available(),
        menu.search.clone(),
    );
    if let Ok(mut text) = status.single_mut() {
        let hint = match menu.tab {
            Tab::Skins if menu.pad_cursor.is_some() && outfit_list(menu.category).is_some() => {
                "A wear  |  LT/RT group  |  L3 game  |  B close"
            }
            Tab::Skins if outfit_list(menu.category).is_some() => {
                "(loads) reloads the map"
            }
            Tab::Skins
                if menu.skin_picker
                    && matches!(
                        SKIN_CATEGORIES.get(menu.category),
                        Some(&("Custom: MP" | "Custom: Campaign"))
                    ) =>
            {
                "(loads) reloads the map"
            }
            Tab::Skins if menu.skin_picker => "",
            _ if menu.pad_cursor.is_some() => {
                "A spawn  |  X give as primary / secondary  |  Y undo  |  LB/RB tab  |  LT/RT group  |  L3 game  |  B close"
            }
            Tab::Maps => "",
            Tab::Skins => "(loads): reloads the map  |  Third Person to see it",
            Tab::Vehicles => "Use key: drive / exit  |  W/S gas / brake  |  A/D steer  |  Space handbrake",
            _ => {
                "Right-click weapon: primary / secondary  |  Z undo"
            }
        };
        let line = match (menu.status.is_empty(), hint.is_empty()) {
            (true, _) => hint.to_owned(),
            (_, true) => menu.status.clone(),
            _ => format!("{}    —    {hint}", menu.status),
        };
        if text.0 != line {
            text.0 = line;
        }
    }
    if menu.built.as_ref() == Some(&want) {
        return;
    }
    menu.built = Some(want);
    let picker = menu.skin_picker;
    if let Ok(mut title) = title.single_mut() {
        title.0 = if picker { "SKINS" } else { "SANDBOX" }.into();
    }
    for (entity, show) in [(tabs.single(), !picker), (close.single(), picker)] {
        if let Ok(entity) = entity {
            commands.entity(entity).entry::<Node>().and_modify(move |mut node| {
                node.display = if show { Display::Flex } else { Display::None };
            });
        }
    }
    commands.entity(root).entry::<Node>().and_modify(move |mut node| {
        node.left = if picker { Val::Auto } else { percent(5) };
        node.right = if picker { percent(2) } else { Val::Auto };
        node.width = percent(if picker { 44 } else { 90 });
        node.min_width = if picker { px(268) } else { px(0) };
    });
    if let Ok(column) = column.single() {
        commands.entity(column).entry::<Node>().and_modify(move |mut node| {
            node.width = px(if picker { 119 } else { 190 });
        });
    }
    let Some(font) = font else {
        return;
    };
    let text = |size: f32| TextFont {
        font: font.0.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    };
    if let Ok(sidebar) = sidebar.single() {
        commands.entity(sidebar).despawn_children();
        // A tab with more groups than fit one under another (MAPS has one per
        // game) flows them in rows, as short chips.
        let chips = categories(menu.tab).len() > 5;
        commands.entity(sidebar).insert(Node {
            flex_direction: if chips {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            flex_wrap: if chips {
                FlexWrap::Wrap
            } else {
                FlexWrap::NoWrap
            },
            align_content: AlignContent::FlexStart,
            row_gap: px(4),
            column_gap: px(4),
            min_height: px(0),
            overflow: Overflow::scroll_y(),
            ..default()
        });
        for (index, name) in categories(menu.tab).iter().enumerate() {
            let child = commands
                .spawn((
                    Button,
                    Click::Category(index),
                    Node {
                        padding: if chips {
                            UiRect::axes(px(8), px(5))
                        } else {
                            UiRect::axes(px(12), px(7))
                        },
                        ..default()
                    },
                    BackgroundColor(if index == menu.category {
                        TAB_ON
                    } else {
                        TAB_OFF
                    }),
                ))
                .with_child((Text::new(*name), text(15.0), TextColor::WHITE))
                .id();
            commands.entity(sidebar).add_child(child);
        }
        // Under the SKINS outfit lists, the game the outfits come from.
        if menu.tab == Tab::Skins && outfit_list(menu.category).is_some() {
            let heading = commands
                .spawn((
                    Text::new("GAME"),
                    text(13.0),
                    TextColor(GOLD),
                    Node {
                        width: percent(100),
                        margin: UiRect::top(px(10)),
                        ..default()
                    },
                ))
                .id();
            commands.entity(sidebar).add_child(heading);
            for (index, (name, _)) in SKIN_GAMES.iter().enumerate() {
                let child = commands
                    .spawn((
                        Button,
                        Click::SkinGame(index),
                        Node {
                            padding: UiRect::axes(px(8), px(5)),
                            ..default()
                        },
                        BackgroundColor(if index == menu.skin_game {
                            TAB_ON
                        } else {
                            TAB_OFF
                        }),
                    ))
                    .with_child((Text::new(*name), text(15.0), TextColor::WHITE))
                    .id();
                commands.entity(sidebar).add_child(child);
            }
        }
        // Under the WEAPONS categories, the game the guns come from (CoD
        // Online lists only its own).
        if menu.tab == Tab::Weapons && !diag::edition::is_cod_online() {
            let heading = commands
                .spawn((
                    Text::new("GAME"),
                    text(13.0),
                    TextColor(GOLD),
                    Node {
                        // Full width, so it starts its own row among chips.
                        width: percent(100),
                        margin: UiRect::top(px(10)),
                        ..default()
                    },
                ))
                .id();
            commands.entity(sidebar).add_child(heading);
            for (index, name) in WEAPON_GAMES.iter().enumerate() {
                let child = commands
                    .spawn((
                        Button,
                        Click::Game(index),
                        Node {
                            padding: UiRect::axes(px(8), px(5)),
                            ..default()
                        },
                        BackgroundColor(if index == menu.game { TAB_ON } else { TAB_OFF }),
                    ))
                    .with_child((Text::new(*name), text(15.0), TextColor::WHITE))
                    .id();
                commands.entity(sidebar).add_child(child);
            }
        }
    }
    let (tab, category, game, search) = (menu.tab, menu.category, menu.game, menu.search.clone());
    let list = tiles(tab, category, game, &sources.refs(&mut menu), &search);
    if let Ok((grid, mut scroll)) = grid.single_mut() {
        scroll.0 = Vec2::ZERO;
        commands.entity(grid).despawn_children();
        for (index, tile) in list.iter().enumerate() {
            let disabled = matches!(tile.item, Item::Disabled);
            let mut child = commands
                .spawn((
                    Node {
                        width: px(150),
                        max_width: if picker { percent(100) } else { Val::Auto },
                        height: px(62),
                        padding: UiRect::all(px(6)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(TILE),
                ));
            child.with_child((
                    Text::new(tile.label.clone()),
                    text(14.0),
                    TextColor(if disabled { Color::srgb(0.55, 0.57, 0.60) } else { Color::WHITE }),
                    TextLayout::justify(Justify::Center),
                ));
            if !disabled {
                child.insert((Button, Click::Tile(index)));
            }
            let child = child.id();
            commands.entity(grid).add_child(child);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn click_spawn_menu(
    mut menu: ResMut<SpawnMenu>,
    mut clicks: Query<(&Interaction, &Click), Changed<Interaction>>,
    sources: Sources,
    mut queue: ResMut<ConsoleQueue>,
) {
    if !menu.open {
        return;
    }
    for (interaction, click) in &mut clicks {
        if *interaction != Interaction::Pressed {
            continue;
        }
        activate(&mut menu, click, &sources, &mut queue);
    }
}

fn activate(menu: &mut SpawnMenu, click: &Click, sources: &Sources, queue: &mut ConsoleQueue) {
    match click {
        Click::CloseSkinPicker => menu.close_skin_picker(),
        Click::Tab(tab) => {
            menu.tab = *tab;
            menu.category = 0;
        }
        Click::Category(index) => {
            menu.category = *index;
            menu.search.clear();
        }
        Click::Game(index) => menu.game = *index,
        Click::SkinGame(index) => menu.skin_game = *index,
        Click::Search => menu.typing = true,
        Click::Give(slot) => {
            let Some(choices) = menu.context.take() else {
                return;
            };
            let (line, how) = match *slot {
                sim::SANDBOX_GIVE_PRIMARY => {
                    (format!("sandbox give primary {}", choices.weapon), "Primary")
                }
                sim::SANDBOX_GIVE_SECONDARY => {
                    (format!("sandbox give secondary {}", choices.weapon), "Secondary")
                }
                _ => (format!("give {}", choices.weapon), "In hand"),
            };
            queue.push_line(&line);
            menu.status = format!("{how}: {}", choices.label);
        }
        Click::Tile(index) => {
            let (tab, category, game, search) =
                (menu.tab, menu.category, menu.game, menu.search.clone());
            let list = tiles(tab, category, game, &sources.refs(menu), &search);
            let Some(tile) = list.get(*index) else {
                return;
            };
            match &tile.item {
                Item::Disabled => return,
                Item::Prop(def) => queue.push_line(&format!("sandbox prop {def}")),
                Item::Op(SandboxOp::CarePackage) => queue.push_line("sandbox crate"),
                Item::Op(SandboxOp::Undo) => queue.push_line("sandbox undo"),
                Item::Op(SandboxOp::Streak(tag)) => {
                    if let Some(streak) = gamemode_iw4::killstreaks::Killstreak::from_wire_tag(*tag) {
                        queue.push_line(&format!("sandbox streak {}", streak.name()));
                    }
                }
                Item::Op(SandboxOp::Clear) => queue.push_line("sandbox clear"),
                Item::Op(SandboxOp::Unarm) => queue.push_line("sandbox unarm"),
                Item::Op(SandboxOp::Physgun) => queue.push_line("sandbox physgun"),
                Item::Op(
                    SandboxOp::Npc(_)
                    | SandboxOp::Rotate { .. }
                    | SandboxOp::Resize(_)
                    | SandboxOp::Skin(_)
                    | SandboxOp::Give { .. }
                    | SandboxOp::Zombies(_)
                    | SandboxOp::EndMatch,
                ) => {}
                Item::Op(SandboxOp::Carry(steps)) => {
                    queue.push_line(&format!("sandbox carry {steps}"))
                }
                Item::Op(SandboxOp::SpawnProp(def)) => {
                    queue.push_line(&format!("sandbox prop {def}"))
                }
                Item::Line(line) => queue.push_line(line),
                Item::Give(weapon) => queue.push_line(&format!("give {weapon}")),
            }
            menu.status = if tab == Tab::Skins && menu.skin_picker {
                String::new()
            } else if tab == Tab::Maps {
                format!("Loading {}", tile.label)
            } else if tab == Tab::Skins {
                format!("Wearing: {}", tile.label)
            } else {
                format!("Spawned: {}", tile.label)
            };
        }
    }
}

/// Typing while the menu is open goes into its search, and keeps the menu
/// open once Tab is let go: Backspace deletes, Delete clears, Enter (or Tab
/// again) stops typing.
pub(crate) fn type_spawn_menu_search(
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<SpawnMenu>,
) {
    if !menu.open {
        events.clear();
        return;
    }
    let modifier = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]);
    for event in events.read().filter(|event| event.state.is_pressed()) {
        match &event.logical_key {
            Key::Character(text) if !modifier => {
                let typed: String = text
                    .chars()
                    .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
                    .collect();
                // A space alone does not start a search.
                if typed.is_empty() || (!menu.typing && typed.trim().is_empty()) {
                    continue;
                }
                menu.search.push_str(&typed.to_lowercase());
                menu.typing = true;
            }
            Key::Space if menu.typing => menu.search.push(' '),
            Key::Backspace => {
                menu.search.pop();
                menu.typing = true;
            }
            Key::Delete => menu.search.clear(),
            Key::Enter => menu.typing = false,
            Key::Tab if menu.typing && !event.repeat => menu.typing = false,
            _ => {}
        }
    }
}

/// While a prop is carried (empty hands, LMB held, menu shut), the mouse
/// wheel pushes it away or pulls it in, as Gmod's physics gun does.
#[allow(clippy::too_many_arguments)]
pub(crate) fn carry_wheel(
    menu: Res<SpawnMenu>,
    console: Res<ConsoleState>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    props: Option<Res<assets::sandbox::SandboxPropCatalog>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut wheel: MessageReader<MouseWheel>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    mut notches: Local<f32>,
    binds: Res<KeyBinds>,
) {
    let delta: f32 = wheel
        .read()
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 40.0,
        })
        .sum();
    let inputs = BindInputs::new(&keys, &buttons);
    // Push Prop Away / Pull Prop In keys step it as a wheel notch does.
    if props.is_some()
        && !menu.open
        && !console.open
        && carrying_prop(&presented, local.0)
        && let Some(inbox) = inbox.as_deref_mut()
    {
        for (id, steps) in [(SANDBOX_PUSH, 1), (SANDBOX_PULL, -1)] {
            if binds.sandbox_just_pressed(id, &inputs) {
                let request_id = seq.allocate();
                let _ = inbox.push(local.0, ClientAction::Sandbox { request_id, op: SandboxOp::Carry(steps) });
            }
        }
    }
    let carrying = props.is_some()
        && !menu.open
        && !console.open
        && buttons.pressed(MouseButton::Left)
        && presented
            .alive_player(local.0)
            .is_some_and(|ps| ps.weapon == 0);
    if !carrying {
        *notches = 0.0;
        return;
    }
    *notches += delta;
    let steps = notches.trunc().clamp(-8.0, 8.0) as i8;
    if steps == 0 {
        return;
    }
    *notches -= f32::from(steps);
    // Alt + wheel (Wheel Resizes Prop) grows or shrinks it instead.
    let resize = binds.sandbox_pressed(SANDBOX_RESIZE, &inputs);
    if let Some(inbox) = inbox.as_deref_mut() {
        let request_id = seq.allocate();
        let _ = inbox.push(
            local.0,
            ClientAction::Sandbox {
                request_id,
                op: if resize { SandboxOp::Resize(steps.signum()) } else { SandboxOp::Carry(steps) },
            },
        );
    }
}

/// The empty-handed pickup's own source of Use. F, scripted input and the
/// gamepad can hold Use independently, including when E is released.
pub(crate) const HAND_USE_KEY: i32 = input_iw4::SCRIPT_KEYNUM + 1;

/// E is pickup/drop with empty hands. With the physics gun equipped its
/// existing rotation binding takes precedence.
pub(crate) fn hand_grab_input(
    keys: Res<ButtonInput<KeyCode>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    menu: Res<SpawnMenu>,
    console: Res<ConsoleState>,
    paused: Res<MenuEnabled>,
    (skate, faith, portal): (
        Option<Res<frame::SkateMode>>,
        Option<Res<frame::FaithMode>>,
        Option<Res<frame::PortalMode>>,
    ),
    mut actions: ResMut<net::ClientActionInput>,
) {
    let can_grab = !menu.open && !console.open && !paused.0
        && !skate.is_some_and(|mode| mode.active)
        && !faith.is_some_and(|mode| mode.active)
        && !portal.is_some_and(|mode| mode.active)
        && presented.alive_player(local.0).is_some_and(|ps| ps.weapon == 0)
        && presented.snapshot().is_some_and(|s| {
            s.meta.kind == gamemode_iw4::GameModeKind::Sandbox
                && !s.meta.sandbox_physgun.contains(&local.0)
        });
    let now = actions.now_msec;
    let frame = actions.frame_msec;
    if !can_grab || !keys.pressed(KeyCode::KeyE) {
        input_iw4::in_key_up(&mut actions.client.kb.activate, now, HAND_USE_KEY, frame);
        return;
    }
    if keys.just_pressed(KeyCode::KeyE) {
        input_iw4::in_key_down(&mut actions.client.kb.activate, HAND_USE_KEY, now);
    }
    let e = crate::binds::host_keynum(crate::binds::BindButton::Key(KeyCode::KeyE)) as i32;
    let melee = &mut actions.client.kb.melee;
    if melee.down.contains(&e) {
        input_iw4::in_key_up(melee, now, e, frame);
        if !melee.active {
            melee.was_pressed = false;
        }
    }
}

/// Degrees a carried prop turns per unit of mouse movement while E is held.
const TURN_PER_MOUSE: f32 = 0.2;

/// While a prop is carried, as Gmod's physics gun: hold E and the mouse turns
/// the prop (sideways about the up axis, up and down tilting it toward you)
/// instead of the view, Shift as well snaps it to 45 degree steps; `[` and `]`
/// shrink and grow it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn physgun_turn(
    menu: Res<SpawnMenu>,
    console: Res<ConsoleState>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    props: Option<Res<assets::sandbox::SandboxPropCatalog>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut actions: ResMut<net::ClientActionInput>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    mut leftover: Local<[f32; 2]>,
    binds: Res<KeyBinds>,
) {
    let inputs = BindInputs::new(&keys, &buttons);
    let carrying = props.is_some()
        && !menu.open
        && !console.open
        && buttons.pressed(MouseButton::Left)
        && presented.alive_player(local.0).is_some_and(|ps| ps.weapon == 0)
        && presented
            .snapshot()
            .is_some_and(|s| s.meta.sandbox_props.iter().any(|p| p.held_by == Some(local.0)));
    if !carrying {
        *leftover = [0.0; 2];
        return;
    }
    let mut send = |op: SandboxOp| {
        if let Some(inbox) = inbox.as_deref_mut() {
            let request_id = seq.allocate();
            let _ = inbox.push(local.0, ClientAction::Sandbox { request_id, op });
        }
    };
    for (id, steps) in [(SANDBOX_SHRINK, -1), (SANDBOX_GROW, 1)] {
        if binds.sandbox_just_pressed(id, &inputs) {
            send(SandboxOp::Resize(steps));
        }
    }
    if !binds.sandbox_pressed(SANDBOX_ROTATE, &inputs) {
        *leftover = [0.0; 2];
        return;
    }
    // The mouse turns the prop this frame, not the view; and E (often melee)
    // does nothing else meanwhile.
    let (dx, dy) = (std::mem::take(&mut actions.mouse_x), std::mem::take(&mut actions.mouse_y));
    actions.client.kb.melee = Default::default();
    leftover[0] += -dx * TURN_PER_MOUSE * 10.0;
    leftover[1] += dy * TURN_PER_MOUSE * 10.0;
    let (yaw, pitch) = (leftover[0].trunc(), leftover[1].trunc());
    leftover[0] -= yaw;
    leftover[1] -= pitch;
    let snap = binds.sandbox_pressed(SANDBOX_SNAP, &inputs);
    if yaw != 0.0 || pitch != 0.0 || snap {
        send(SandboxOp::Rotate {
            yaw: yaw.clamp(-3000.0, 3000.0) as i16,
            pitch: pitch.clamp(-3000.0, 3000.0) as i16,
            snap,
        });
    }
}

pub(crate) fn scroll_spawn_menu(
    menu: Res<SpawnMenu>,
    mut wheel: MessageReader<MouseWheel>,
    mut grid: Query<(&mut ScrollPosition, &ComputedNode), With<SpawnMenuGrid>>,
    mut sidebar: Query<
        (
            &mut ScrollPosition,
            &ComputedNode,
            &bevy::ui::RelativeCursorPosition,
        ),
        (With<SpawnMenuSidebar>, Without<SpawnMenuGrid>),
    >,
) {
    let delta: f32 = wheel
        .read()
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y * 40.0,
            MouseScrollUnit::Pixel => event.y,
        })
        .sum();
    if !menu.open || delta == 0.0 {
        return;
    }
    // Over the categories, the wheel scrolls them: a tab can list more groups
    // than fit beside the tiles.
    if let Ok((mut scroll, node, cursor)) = sidebar.single_mut()
        && cursor.cursor_over()
    {
        let max = (node.content_size().y - node.size().y).max(0.0) * node.inverse_scale_factor();
        scroll.0.y = (scroll.0.y - delta).clamp(0.0, max);
        return;
    }
    if let Ok((mut scroll, node)) = grid.single_mut() {
        let max = (node.content_size().y - node.size().y).max(0.0) * node.inverse_scale_factor();
        scroll.0.y = (scroll.0.y - delta).clamp(0.0, max);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn route_sandbox_commands(
    mut commands: Commands,
    mut events: MessageReader<ConsoleCommand>,
    mut menu: ResMut<SpawnMenu>,
    mut line: ResMut<ConsoleLine>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    local: Res<LocalPresentClient>,
    sources: Sources,
    mut queue: ResMut<ConsoleQueue>,
    mut skin: ResMut<SkinChoice>,
    (mut pad, time, mut portal, mut settings): (
        ResMut<PadInjection>,
        Res<Time>,
        ResMut<frame::PortalMode>,
        Option<ResMut<frame::GameSettings>>,
    ),
) {
    for cmd in events.read() {
        match cmd.name.as_str() {
            "spawnmenu" => {
                let arg = |i: usize| cmd.args.get(i).map(String::as_str);
                match arg(0) {
                    Some("open") => menu.pinned = Some(true),
                    Some("close") => menu.pinned = Some(false),
                    None | Some("auto") => menu.pinned = None,
                    Some("tab") => {
                        if let Some(tab) = arg(1).and_then(Tab::parse) {
                            menu.tab = tab;
                            menu.category = 0;
                        }
                    }
                    Some("category") => {
                        if let Some(index) = arg(1).and_then(|s| s.parse().ok()) {
                            menu.category = index;
                        }
                    }
                    Some("game") => {
                        let wanted = arg(1).unwrap_or("all");
                        if let Some(index) = WEAPON_GAMES
                            .iter()
                            .position(|game| game.eq_ignore_ascii_case(wanted))
                            .or_else(|| wanted.eq_ignore_ascii_case("all").then_some(0))
                            .or_else(|| wanted.parse().ok().filter(|&i| i < WEAPON_GAMES.len()))
                        {
                            menu.game = index;
                        }
                    }
                    Some("skingame") => {
                        let wanted = arg(1).unwrap_or("all");
                        if let Some(index) = SKIN_GAMES
                            .iter()
                            .position(|(chip, game)| {
                                chip.eq_ignore_ascii_case(wanted)
                                    || game.eq_ignore_ascii_case(wanted)
                            })
                            .or_else(|| wanted.eq_ignore_ascii_case("all").then_some(0))
                        {
                            menu.skin_game = index;
                        }
                    }
                    Some("click") => {
                        if let Some(index) = arg(1).and_then(|s| s.parse().ok()) {
                            activate(&mut menu, &Click::Tile(index), &sources, &mut queue);
                        }
                    }
                    Some("rclick") => {
                        if let Some(index) = arg(1).and_then(|s| s.parse().ok()) {
                            open_give_choices(&mut menu, index, None, &sources);
                            line.0 = match &menu.context {
                                Some(choices) => format!("spawnmenu: choices for {}", choices.label),
                                None => format!("spawnmenu: tile {index} is not a weapon"),
                            };
                        }
                    }
                    Some("pick") => {
                        let row = arg(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                        if let Some((slot, _)) = GIVE_CHOICES.get(row) {
                            activate(&mut menu, &Click::Give(*slot), &sources, &mut queue);
                        }
                    }
                    Some("search") => {
                        menu.search = cmd.args[1..].join(" ").to_lowercase();
                        let (tab, category, game, search) =
                            (menu.tab, menu.category, menu.game, menu.search.clone());
                        let found =
                            tiles(tab, category, game, &sources.refs(&mut menu), &search);
                        line.0 = format!(
                            "spawnmenu: `{search}` finds {}: {}",
                            found.len(),
                            found
                                .iter()
                                .take(8)
                                .map(|tile| tile.label.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    Some(other) => {
                        line.0 = format!("spawnmenu: unknown `{other}`");
                    }
                }
            }
            "pad" => {
                let arg = cmd.args.first().map(String::as_str).unwrap_or("off");
                if arg == "off" {
                    pad.buttons = 0;
                    line.0 = "pad: released".into();
                } else {
                    let bits = arg.split('+').map(pad_button_bit).collect::<Option<Vec<_>>>();
                    match bits {
                        Some(bits) => {
                            let seconds = cmd
                                .args
                                .get(1)
                                .and_then(|s| s.trim_end_matches('s').parse::<f32>().ok())
                                .unwrap_or(0.1)
                                .clamp(0.02, 60.0);
                            pad.buttons = bits.into_iter().fold(0, |all, bit| all | bit);
                            pad.until = time.elapsed_secs() + seconds;
                            line.0 = format!("pad: {arg} for {seconds:.2}s");
                        }
                        None => line.0 = format!("pad: unknown button in `{arg}`"),
                    }
                }
                diag::info!(Console, "{}", line.0);
            }
            "sandbox" => {
                match cmd.args.first().map(String::as_str) {
                    Some("give") => {
                        let slot = match cmd.args.get(1).map(String::as_str) {
                            Some("primary") => sim::SANDBOX_GIVE_PRIMARY,
                            Some("secondary") => sim::SANDBOX_GIVE_SECONDARY,
                            _ => {
                                line.0 = "usage: sandbox give primary|secondary <weapon> [attachment...]".into();
                                continue;
                            }
                        };
                        let (Some(raw), Some(weapons)) = (cmd.args.get(2), sources.weapons.as_deref())
                        else {
                            line.0 = "sandbox give: no weapon named, or no weapon catalog".into();
                            diag::info!(Console, "{}", line.0);
                            continue;
                        };
                        match crate::weapon_dispatch::resolve_give_id(&weapons.0, raw, &cmd.args[3..]) {
                            Ok(weapon) => {
                                let Some(inbox) = inbox.as_deref_mut() else {
                                    line.0 = "sandbox: no action inbox (not a listen host)".into();
                                    continue;
                                };
                                let request_id = seq.allocate();
                                let op = SandboxOp::Give { weapon, slot };
                                let _ = inbox.push(local.0, ClientAction::Sandbox { request_id, op });
                                line.0 = format!(
                                    "sandbox give: {} as {}",
                                    weapons.0.configuration_label(weapon),
                                    if slot == sim::SANDBOX_GIVE_PRIMARY { "primary" } else { "secondary" }
                                );
                            }
                            Err(error) => line.0 = format!("sandbox give: {error}"),
                        }
                        diag::info!(Console, "{}", line.0);
                        continue;
                    }
                    Some("save") => {
                        match sources.snapshot_map() {
                            Ok((current, mut map)) => {
                                let name = cmd.args.get(1).cloned().unwrap_or(current);
                                if cmd.args.get(1).is_some() {
                                    map.title = name.clone();
                                }
                                match assets::sandbox::layout::save(&name, &map) {
                                    Ok(path) => {
                                        line.0 = format!(
                                            "sandbox: saved {} props to {}",
                                            map.props.len(),
                                            path.display()
                                        );
                                        menu.status = format!("Saved map `{name}`");
                                        menu.sandbox_maps.clear();
                                        menu.built = None;
                                    }
                                    Err(error) => {
                                        line.0 = format!("sandbox: save failed — {error}")
                                    }
                                }
                            }
                            Err(error) => line.0 = format!("sandbox: {error}"),
                        }
                        diag::info!(Console, "{}", line.0);
                        continue;
                    }
                    Some("reload") => {
                        let zone = sources.source.as_ref().and_then(|source| assets::sandbox::in_place::zone_of(&source.name))
                            .or_else(|| sources.identity.as_ref().map(|identity| identity.zone.clone()));
                        let Some(zone) = zone else { continue };
                        if let Some(mode) = sim::HostGameModeSelection::from_token("sandbox") {
                            commands.insert_resource(mode);
                        }
                        queue.push_line(&format!("map {zone}"));
                        continue;
                    }
                    Some(verb @ ("unarm" | "physgun")) => {
                        portal.enabled = false;
                        portal.toggle_requested = false;
                        if let Some(inbox) = inbox.as_deref_mut() {
                            let request_id = seq.allocate();
                            let op = if verb == "physgun" {
                                SandboxOp::Physgun
                            } else {
                                SandboxOp::Unarm
                            };
                            let _ = inbox.push(local.0, ClientAction::Sandbox { request_id, op });
                        }
                        continue;
                    }
                    Some("new") => {
                        let Some(name) = cmd.args.get(1).map(|name| name.to_ascii_lowercase())
                        else {
                            line.0 = "usage: sandbox new <name>".into();
                            continue;
                        };
                        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                            line.0 = "sandbox: map names are letters, digits and _".into();
                            continue;
                        }
                        let mut map = assets::sandbox::layout::flatgrass();
                        map.title = name.clone();
                        map.blocks.truncate(5);
                        match assets::sandbox::layout::save(&name, &map) {
                            Ok(path) => {
                                line.0 = format!("sandbox: new map {}", path.display());
                                menu.sandbox_maps.clear();
                                menu.built = None;
                                queue.push_line(&format!(
                                    "sandbox map {}",
                                    assets::sandbox::layout::sandbox_zone_for_map(&name)
                                ));
                            }
                            Err(error) => line.0 = format!("sandbox: {error}"),
                        }
                        diag::info!(Console, "{}", line.0);
                        continue;
                    }
                    _ => {}
                }
                // `sandbox car` of a car here spawns it as `sandbox prop` does.
                let mut car_here: Option<[String; 2]> = None;
                if cmd.args.first().map(String::as_str) == Some("car") {
                    let Some(name) = cmd.args.get(1).cloned() else {
                        line.0 = "usage: sandbox car <vehicle model>".into();
                        continue;
                    };
                    let here = sources
                        .props
                        .as_deref()
                        .is_some_and(|props| props.0.iter().any(|prop| prop.name == name));
                    if here {
                        car_here = Some(["prop".to_owned(), name]);
                    }
                }
                if let Some(name) = cmd
                    .args
                    .get(1)
                    .filter(|_| car_here.is_none() && cmd.args.first().map(String::as_str) == Some("car"))
                    .cloned()
                {
                    // Only the default car is brought from another map now
                    // (`skin.borrow_vehicle` and Every Map are kept, unused).
                    line.0 = format!("sandbox car: `{name}` is not on this map");
                    diag::info!(Console, "{}", line.0);
                    continue;
                }
                if cmd.args.first().map(String::as_str) == Some("bots") {
                    let Some(settings) = settings.as_deref_mut() else {
                        line.0 = "sandbox bots: no settings".into();
                        continue;
                    };
                    let (message, changed) = bots_command(&cmd.args[1..], settings);
                    line.0 = message;
                    diag::info!(Console, "{}", line.0);
                    if menu.open {
                        menu.status = line.0.trim_start_matches("sandbox bots: ").to_owned();
                    }
                    // Their outfits are borrowed at load.
                    if changed && settings.bot_models {
                        queue.push_line("sandbox reload");
                    }
                    continue;
                }
                if cmd.args.first().map(String::as_str) == Some("skin") {
                    let (message, reload) = skin_command(&cmd.args[1..], &sources, local.0, &mut skin);
                    if menu.skin_picker {
                        let detail = message.trim_start_matches("sandbox skin: ");
                        if !detail.starts_with("wearing ") && !detail.starts_with("head ")
                            && detail != "team default"
                        {
                            menu.status = detail.to_owned();
                        }
                    }
                    line.0 = message;
                    diag::info!(Console, "{}", line.0);
                    if reload {
                        menu.status = "Loading soldier...".into();
                        queue.push_line("sandbox reload");
                    }
                    continue;
                }
                if cmd.args.first().map(String::as_str) == Some("map") {
                    let Some(zone) = cmd.args.get(1) else {
                        line.0 = "usage: sandbox map <zone>".into();
                        continue;
                    };
                    if let Some(mode) = sim::HostGameModeSelection::from_token("sandbox") {
                        commands.insert_resource(mode);
                    }
                    queue.push_line(&format!("map {zone}"));
                    continue;
                }
                let args = car_here.as_ref().map_or(cmd.args.as_slice(), |args| args.as_slice());
                let op = match args.first().map(String::as_str) {
                    Some("prop") => {
                        let Some(want) = args.get(1) else {
                            line.0 = "usage: sandbox prop <index|name>".into();
                            continue;
                        };
                        let index = want.parse::<u16>().ok().or_else(|| {
                            sources.props.as_ref().and_then(|props| {
                                props
                                    .0
                                    .iter()
                                    .position(|prop| prop.name == *want)
                                    .map(|index| index as u16)
                            })
                        });
                        let Some(index) = index else {
                            line.0 = format!("sandbox: no prop `{want}`");
                            diag::info!(Console, "{}", line.0);
                            continue;
                        };
                        SandboxOp::SpawnProp(index)
                    }
                    Some("npc") => {
                        let n = |i: usize| {
                            cmd.args
                                .get(i)
                                .and_then(|n| n.parse::<u8>().ok())
                                .unwrap_or(1)
                                .clamp(1, 16)
                        };
                        let op = match cmd.args.get(1).map(String::as_str) {
                            Some("add") => sim::NpcOp::Add(n(2)),
                            Some("dummy") => sim::NpcOp::Dummy(n(2)),
                            Some("hold") => {
                                sim::NpcOp::Hold(cmd.args.get(2).map(String::as_str) != Some("off"))
                            }
                            Some("here") => sim::NpcOp::BringHere,
                            _ => {
                                line.0 =
                                    "usage: sandbox npc add <n> | dummy <n> | hold on|off | here"
                                        .into();
                                continue;
                            }
                        };
                        SandboxOp::Npc(op)
                    }
                    Some("carry") => {
                        let steps = cmd
                            .args
                            .get(1)
                            .and_then(|n| n.parse::<i8>().ok())
                            .unwrap_or(1);
                        SandboxOp::Carry(steps)
                    }
                    Some("turn") => {
                        // Tenths of a degree here are degrees.
                        let deg = |i: usize| cmd.args.get(i).and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0);
                        SandboxOp::Rotate {
                            yaw: (deg(1) * 10.0).clamp(-3000.0, 3000.0) as i16,
                            pitch: (deg(2) * 10.0).clamp(-3000.0, 3000.0) as i16,
                            snap: cmd.args.get(3).is_some_and(|a| a == "snap"),
                        }
                    }
                    Some("size") => SandboxOp::Resize(
                        cmd.args.get(1).and_then(|n| n.parse::<i8>().ok()).unwrap_or(1),
                    ),
                    Some("undo") => SandboxOp::Undo,
                    Some("clear") => SandboxOp::Clear,
                    Some("crate") => SandboxOp::CarePackage,
                    Some("zombies") => {
                        use sim::ZombiesCheat as Z;
                        let number = args.get(2).and_then(|n| n.parse::<i32>().ok());
                        let cheat = match args.get(1).map(|a| a.as_ref()) {
                            Some("points") => Z::Points(number.unwrap_or(10_000)),
                            Some("round") if args.get(2).is_some_and(|n| n.starts_with('+')) => {
                                Z::Skip(number.unwrap_or(1).clamp(1, 200) as u16)
                            }
                            Some("power") => Z::Power,
                            Some("kill") => Z::Kill,
                            Some("gear") => Z::Gear(number.unwrap_or(0).clamp(0, 9) as u8),
                            Some("perk") => Z::Perk(number.unwrap_or(0).clamp(0, 11) as u8),
                            Some("pack") => Z::Pack,
                            Some("ammo") => Z::Ammo,
                            Some("revive") => Z::Revive,
                            Some("oneshot") => Z::OneShot,
                            Some("ignore") => Z::Ignored,
                            Some("round") => Z::Round(number.unwrap_or(5).clamp(1, 255) as u16),
                            Some("open") => Z::OpenAll,
                            Some("drop") => Z::Drop(number.unwrap_or(0).clamp(0, 8) as u8),
                            Some("perks") => Z::Perks,
                            Some("status") => Z::Status,
                            Some("parts") => Z::Parts,
                            Some("fall") => Z::Fall,
                            Some("special") if number == Some(2) => Z::Astronaut,
                            Some("special") if number == Some(3) => Z::Director,
                            Some("special") if number == Some(4) => Z::Monkeys,
                            Some("special") if number == Some(5) => Z::Digger,
                            Some("special") if number == Some(6) => Z::Secret,
                            Some("special") if number == Some(7) => Z::Thief,
                            Some("special") if number == Some(8) => Z::Boxes,
                            Some("special") if number == Some(9) => Z::Tablet,
                            Some("special") if number == Some(10) => Z::Ascent,
                            Some("special") => Z::Special(number == Some(1)),
                            Some("gun") => Z::Gun(number.unwrap_or(0).clamp(0, 255) as u8),
                            _ => {
                                line.0 = "usage: sandbox zombies points <n> | round <n | +n> | power | open | kill | drop <0-8> | perks | perk <0-11> | gun <n> | pack | ammo | fall | revive | oneshot | ignore | parts | special <0-7> | status".into();
                                continue;
                            }
                        };
                        SandboxOp::Zombies(cheat)
                    }
                    Some("streak") => {
                        let named = args.get(1).and_then(|name| gamemode_iw4::killstreaks::Killstreak::from_name(name));
                        let Some(streak) = named else {
                            line.0 = "usage: sandbox streak <name>, such as rcbomb, dogs or predator_missile".into();
                            continue;
                        };
                        SandboxOp::Streak(streak.wire_tag())
                    }
                    _ => {
                        line.0 = "usage: sandbox prop <index|name> | undo | clear | crate | carry <steps> | turn <yaw> <pitch> [snap] | size <steps>".into();
                        continue;
                    }
                };
                let Some(inbox) = inbox.as_deref_mut() else {
                    line.0 = "sandbox: no action inbox (not a listen host)".into();
                    continue;
                };
                let request_id = seq.allocate();
                if let Err(error) = inbox.push(local.0, ClientAction::Sandbox { request_id, op }) {
                    line.0 = format!("sandbox: {error}");
                }
            }
            _ => {}
        }
    }
}

/// The soldier this player picked in SKINS (`sandbox skin`), by model name.
/// Kept in `Data/sandbox/skin.txt` (body, then head: a name,
/// `auto` or `none`) and worn again in every Sandbox match. Models from other
/// maps are borrowed at load: the wardrobe (`wardrobe.txt`, newest first)
/// lists them for the loader ([`assets::sandbox::skins`]).
#[derive(Resource)]
pub(crate) struct SkinChoice {
    body: Option<String>,
    /// None: the head that goes with the body; Some(None): no head.
    head: Option<Option<String>>,
    /// Models borrowed from other maps, newest first.
    wardrobe: Vec<String>,
    /// Vehicles borrowed from other maps (`garage.txt`), newest first.
    garage: Vec<String>,
    /// When it was last asked of the server, so a refused or lost ask is
    /// asked again.
    asked: Option<std::time::Instant>,
}

/// Borrowed models kept loaded at once (each costs its zone's walk at load).
const WARDROBE_SIZE: usize = 6;
const GARAGE_SIZE: usize = 6;

impl Default for SkinChoice {
    fn default() -> Self {
        let text = std::fs::read_to_string(skin_path("skin.txt")).unwrap_or_default();
        let mut words = text.split_whitespace();
        let body = words.next().filter(|word| *word != "team").map(str::to_owned);
        let head = match words.next() {
            None | Some("auto") => None,
            Some("none") => Some(None),
            Some(name) => Some(Some(name.to_owned())),
        };
        // A newer FFA pick in the Appearance menu wins over an older SKINS
        // pick, so the menu's outfit is worn from the first spawn.
        let (body, head) = if appearance_is_newer() { (None, None) } else { (body, head) };
        let wardrobe = std::fs::read_to_string(skin_path("wardrobe.txt"))
            .unwrap_or_default()
            .split_whitespace()
            .take(WARDROBE_SIZE)
            .map(str::to_owned)
            .collect();
        let garage = std::fs::read_to_string(skin_path("garage.txt"))
            .unwrap_or_default()
            .split_whitespace()
            .take(GARAGE_SIZE)
            .map(str::to_owned)
            .collect();
        Self { body, head, wardrobe, garage, asked: None }
    }
}

impl SkinChoice {
    fn wanted(&self) -> Option<sim::SandboxSkin> {
        let body = self.body.as_deref()?;
        Some(sim::SandboxSkin {
            body: sim::sandbox_skin_hash(body),
            head: match &self.head {
                None => 0,
                Some(None) => sim::SANDBOX_SKIN_NO_HEAD,
                Some(Some(name)) => sim::sandbox_skin_hash(name),
            },
        })
    }

    /// Puts `name` first in the wardrobe; true when it was not in it.
    fn borrow(&mut self, name: &str) -> bool {
        let new = !self.wardrobe.iter().any(|worn| worn == name);
        self.wardrobe.retain(|worn| worn != name);
        self.wardrobe.insert(0, name.to_owned());
        self.wardrobe.truncate(WARDROBE_SIZE);
        new
    }

    /// Puts vehicle `name` first in the garage; true when it was not in it.
    #[allow(dead_code)] // Every Map, not offered for now.
    fn borrow_vehicle(&mut self, name: &str) -> bool {
        let new = !self.garage.iter().any(|kept| kept == name);
        self.garage.retain(|kept| kept != name);
        self.garage.insert(0, name.to_owned());
        self.garage.truncate(GARAGE_SIZE);
        new
    }

    fn save(&self) {
        let head = match &self.head {
            None => "auto",
            Some(None) => "none",
            Some(Some(name)) => name.as_str(),
        };
        for (file, text) in [
            ("skin.txt", format!("{} {head}\n", self.body.as_deref().unwrap_or("team"))),
            ("wardrobe.txt", self.wardrobe.join("\n") + "\n"),
            ("garage.txt", self.garage.join("\n") + "\n"),
        ] {
            let path = skin_path(file);
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(error) = std::fs::write(&path, text) {
                diag::warn!(Console, "sandbox skin: not saved to {} — {error}", path.display());
            }
        }
    }
}

/// Whether the Appearance menu's picks were saved after the SKINS pick.
fn appearance_is_newer() -> bool {
    let name = if diag::edition::is_future_warfare() {
        "appearance-future-warfare.txt"
    } else {
        "appearance.txt"
    };
    let skin = skin_path("skin.txt");
    let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
    match (modified(&diag::home::profile().join(name)), modified(&skin)) {
        (Some(look), Some(skin)) => look > skin,
        _ => false,
    }
}

/// Lets a new FFA pick in the Appearance menu replace the SKINS pick
/// mid-session too, without a reload: the menu's outfit is the fallback
/// whenever no SKINS body is asked for.
pub(crate) fn follow_appearance(mut skin: ResMut<SkinChoice>, mut checked: Local<Option<std::time::Instant>>) {
    if checked.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(1)) {
        return;
    }
    *checked = Some(std::time::Instant::now());
    if skin.body.is_none() || !appearance_is_newer() {
        return;
    }
    diag::info!(Console, "sandbox skin: the Appearance menu's FFA pick is newer; wearing it");
    skin.body = None;
    skin.head = None;
    skin.asked = None;
    skin.save();
}

fn skin_path(file: &str) -> std::path::PathBuf {
    diag::home::sandbox_settings().join(file)
}

/// Where a wanted model is: on this map, or borrowed from another.
enum Found {
    Here(String),
    Elsewhere(String, String),
}

/// A model by name or a unique part of one: this map's first, then the
/// index's (every map's).
fn find_model(want: &str, here: Vec<&str>, elsewhere: &[(&str, &str)]) -> Result<Found, String> {
    let want = want.to_ascii_lowercase();
    if let Some(name) = here.iter().find(|name| **name == want) {
        return Ok(Found::Here((*name).to_owned()));
    }
    if let Some((name, zone)) = elsewhere.iter().find(|(name, _)| *name == want) {
        return Ok(Found::Elsewhere((*name).to_owned(), (*zone).to_owned()));
    }
    let hits: Vec<&&str> = here.iter().filter(|name| name.contains(&want)).collect();
    if let [one] = hits.as_slice() {
        return Ok(Found::Here((**one).to_owned()));
    }
    let far: Vec<&(&str, &str)> = elsewhere
        .iter()
        .filter(|(name, _)| name.contains(&want) && !here.contains(name))
        .collect();
    match (hits.as_slice(), far.as_slice()) {
        ([], [(name, zone)]) => Ok(Found::Elsewhere((*name).to_owned(), (*zone).to_owned())),
        ([], []) => Err(format!(
            "sandbox skin: no model like `{want}`{}",
            if assets::sandbox::skins::index().is_none() {
                " on this map (other maps once `sandbox skin index` has run)"
            } else {
                ""
            }
        )),
        _ => {
            let names: Vec<&str> = hits.iter().map(|n| **n).chain(far.iter().map(|(n, _)| *n)).collect();
            Err(format!(
                "sandbox skin: `{want}` matches {} models: {}",
                names.len(),
                names.iter().take(6).copied().collect::<Vec<_>>().join(", ")
            ))
        }
    }
}

/// `sandbox bots default | any | soldiers | characters | zombies |
/// civilians | pack <n|name|none>`: what the bots wear (Game Setup's bot
/// models). The message, and whether anything changed.
fn bots_command(args: &[String], settings: &mut frame::GameSettings) -> (String, bool) {
    let before = (
        settings.bot_models,
        settings.bot_model_kind,
        settings.bot_model_pack,
    );
    let want = args
        .first()
        .map(|arg| arg.to_ascii_lowercase())
        .unwrap_or_default();
    match want.as_str() {
        "" | "list" => {
            let packs: Vec<String> = outfits::BOT_PACKS
                .iter()
                .enumerate()
                .map(|(index, pack)| format!("{}: {}", index + 1, pack.label))
                .collect();
            return (
                format!(
                    "sandbox bots: {} — types: {} — packs: {}",
                    bots_label(settings),
                    outfits::BOT_POOL_KINDS.join(", ").to_ascii_lowercase(),
                    packs.join(", ")
                ),
                false,
            );
        }
        "default" | "map" => settings.bot_models = false,
        "pack" => {
            let name = args[1..].join(" ").to_ascii_lowercase();
            let pack = if name.is_empty() || name == "none" {
                0
            } else if let Ok(number) = name.parse::<usize>() {
                number.min(outfits::BOT_PACKS.len())
            } else {
                match outfits::BOT_PACKS
                    .iter()
                    .position(|pack| pack.label.to_ascii_lowercase().contains(&name))
                {
                    Some(index) => index + 1,
                    None => return (format!("sandbox bots: no pack like `{name}`"), false),
                }
            };
            settings.bot_models = true;
            settings.bot_model_pack = pack as u8;
        }
        kind => match outfits::BOT_POOL_KINDS
            .iter()
            .position(|label| label.eq_ignore_ascii_case(kind))
        {
            Some(index) => {
                settings.bot_models = true;
                settings.bot_model_kind = index as u8;
                settings.bot_model_pack = 0;
            }
            None => {
                return (
                    format!(
                        "sandbox bots: `{kind}`? default, any, soldiers, characters, zombies, civilians or pack <n>"
                    ),
                    false,
                );
            }
        },
    }
    let changed = before
        != (
            settings.bot_models,
            settings.bot_model_kind,
            settings.bot_model_pack,
        );
    (format!("sandbox bots: {}", bots_label(settings)), changed)
}

/// What the bots wear, in words.
fn bots_label(settings: &frame::GameSettings) -> String {
    if !settings.bot_models {
        return "the map's soldiers".into();
    }
    let pack = usize::from(settings.bot_model_pack)
        .checked_sub(1)
        .and_then(|index| outfits::BOT_PACKS.get(index));
    match pack {
        Some(pack) => format!("team pack {}", pack.label),
        None => format!(
            "random {} outfits",
            outfits::BOT_POOL_KINDS
                .get(usize::from(settings.bot_model_kind))
                .copied()
                .unwrap_or("Any")
                .to_ascii_lowercase()
        ),
    }
}

/// `sandbox skin <body> | head <name|auto|none> | reset | list | index`.
/// The message, and whether the map must load again for a borrowed model.
fn skin_command(
    args: &[String],
    sources: &Sources,
    local: sim::ClientId,
    skin: &mut SkinChoice,
) -> (String, bool) {
    let bodies = sources.bodies.as_deref().map(|bodies| &*bodies.0);
    let index = assets::sandbox::skins::index();
    let elsewhere = |heads: bool| -> Vec<(&str, &str)> {
        let Some(index) = index.as_deref() else {
            return Vec::new();
        };
        let names = if heads { index.heads() } else { index.bodies().into_iter().map(|(n, _)| n).collect() };
        names
            .into_iter()
            .filter_map(|name| Some((name, index.source_of(name)?.zone.as_str())))
            .collect()
    };
    let mut reload = false;
    let message = match args.first().map(String::as_str) {
        None | Some("list") => {
            let Some(bodies) = bodies else {
                return ("sandbox skin: no soldier models loaded".into(), false);
            };
            return (
                format!(
                    "bodies: {}\nheads: {}\nwardrobe: {}",
                    bodies.wearable_bodies().join(", "),
                    bodies.wearable_heads().join(", "),
                    skin.wardrobe.join(", ")
                ),
                false,
            );
        }
        Some("index") => {
            return (
                match (assets::sandbox::skins::index(), assets::sandbox::skins::index_progress()) {
                    (Some(index), _) if args.get(1).map(String::as_str) != Some("status") => format!(
                        "sandbox skin: index has {} bodies and {} heads from {} maps",
                        index.bodies().len(),
                        index.heads().len(),
                        index.zones.len()
                    ),
                    (_, Some((done, total))) => format!("sandbox skin: indexing maps, {done}/{total}"),
                    (Some(index), None) => format!("sandbox skin: index ready ({} maps)", index.zones.len()),
                    (None, None) => {
                        assets::sandbox::skins::build_index_in_background();
                        "sandbox skin: indexing every map's soldiers in the background (a few minutes)".into()
                    }
                },
                false,
            );
        }
        Some("reset" | "team") => {
            reload |= skin.body.is_some() && assets::sandbox::skins::body_changes_arms(None);
            skin.body = None;
            skin.head = None;
            "sandbox skin: team default".to_owned()
        }
        Some("head") => {
            let head = match args.get(1).map(String::as_str) {
                None | Some("auto") => None,
                Some("none") => Some(None),
                Some(want) => {
                    let here = bodies.map(|bodies| bodies.wearable_heads()).unwrap_or_default();
                    match find_model(want, here, &elsewhere(true)) {
                        Ok(Found::Here(name)) => Some(Some(name)),
                        Ok(Found::Elsewhere(name, _)) => {
                            reload |= skin.borrow(&name);
                            Some(Some(name))
                        }
                        Err(error) => return (error, false),
                    }
                }
            };
            if skin.body.is_none() {
                // A head on the team's body: wear that body by name.
                let axis = sources.presented.snapshot().and_then(|snap| {
                    let meta = snap.meta.for_client(local)?;
                    Some(assets::kit_assignment_is_axis(meta.client_state_team, meta.ffa_team))
                });
                skin.body = bodies
                    .and_then(|bodies| bodies.kits().kit(axis.unwrap_or(false)))
                    .map(|kit| kit.body.clone());
            }
            skin.head = head;
            format!(
                "sandbox skin: head {}",
                match &skin.head {
                    None => "matching the body",
                    Some(None) => "none",
                    Some(Some(name)) => name.as_str(),
                }
            )
        }
        // Another game's outfit (`iw5:body`, `t6:body`), from the other
        // games' index.
        Some(want)
            if want
                .split_once(':')
                .is_some_and(|(game, _)| matches!(game, "iw5" | "t5" | "iw3" | "t4" | "t6")) =>
        {
            let (game, name) = want.split_once(':').unwrap_or_default();
            let name = name.to_owned();
            let here = bodies.map(|bodies| bodies.wearable_bodies()).unwrap_or_default();
            if here.contains(&name.as_str()) {
                reload |= assets::sandbox::skins::body_changes_arms(Some(want));
                // Kept in the wardrobe, which knows the game it comes from.
                let _ = skin.borrow(want);
                let message = format!("sandbox skin: wearing {name}");
                skin.body = Some(name);
                skin.head = None;
                message
            } else {
                let Some(source) = assets::sandbox::skins::source_in(game, &name) else {
                    return (format!("sandbox skin: `{want}` is in no indexed zone"), false);
                };
                reload |= skin.borrow(want);
                reload |= assets::sandbox::skins::body_changes_arms(Some(want));
                let message = if reload {
                    format!("sandbox skin: wearing {name} from {} — the map loads again to bring it", source.zone)
                } else {
                    format!("sandbox skin: wearing {name} (from {}, already borrowed)", source.zone)
                };
                skin.body = Some(name);
                skin.head = None;
                message
            }
        }
        Some(want) => {
            let here = bodies.map(|bodies| bodies.wearable_bodies()).unwrap_or_default();
            match find_model(want, here, &elsewhere(false)) {
                Ok(Found::Here(name)) => {
                    // Sleeves are picked at load: a body with other ones loads the map again.
                    reload |= assets::sandbox::skins::body_changes_arms(Some(&name));
                    let message = format!("sandbox skin: wearing {name}");
                    skin.body = Some(name);
                    skin.head = None;
                    message
                }
                Ok(Found::Elsewhere(name, zone)) => {
                    reload |= skin.borrow(&name);
                    reload |= assets::sandbox::skins::body_changes_arms(Some(&name));
                    let message = if reload {
                        format!("sandbox skin: wearing {name} from {zone} — the map loads again to bring it")
                    } else {
                        format!("sandbox skin: wearing {name} (from {zone}, already borrowed)")
                    };
                    skin.body = Some(name);
                    skin.head = None;
                    message
                }
                Err(error) => return (error, false),
            }
        }
    };
    skin.asked = None;
    skin.save();
    (message, reload)
}

/// Tells the loader which models a Sandbox load borrows (none otherwise).
pub(crate) fn publish_wardrobe(
    skin: Res<SkinChoice>,
    mode: Option<Res<sim::HostGameModeSelection>>,
    mut published: Local<Option<Vec<String>>>,
) {
    // CoD Online borrows nothing: no other map's soldiers, no MW2 car.
    let sandbox = mode
        .map_or_else(sim::HostGameModeSelection::from_env, |mode| *mode)
        .kind()
        == gamemode_iw4::GameModeKind::Sandbox
        && !diag::edition::is_cod_online();
    let wanted = if sandbox { skin.wardrobe.clone() } else { Vec::new() };
    // One default car, borrowed only where the map has none of its own
    // (`skin.garage`, a pick from every map, is kept but not offered).
    let garage = if sandbox {
        vec![assets::sandbox::skins::DEFAULT_VEHICLE.to_owned()]
    } else {
        Vec::new()
    };
    // Another game's body is named with its game (`t4:body`), as the
    // wardrobe borrows it, so the load fetches its sleeves too.
    let worn = if sandbox {
        skin.body.clone().map(|body| {
            skin.wardrobe
                .iter()
                .find(|kept| kept.split_once(':').is_some_and(|(_, name)| name == body))
                .cloned()
                .unwrap_or(body)
        })
    } else {
        None
    };
    let both = [
        wanted.clone(),
        vec![String::new()],
        garage.clone(),
        vec![String::new()],
        worn.clone().into_iter().collect(),
    ]
    .concat();
    if published.as_ref() != Some(&both) {
        assets::sandbox::skins::set_wardrobe(wanted);
        assets::sandbox::skins::set_garage(garage);
        assets::sandbox::skins::set_worn(worn);
        *published = Some(both);
    }
}

/// Asks the server for the picked skin whenever this player's snapshot
/// shows something else: on picking, and on each new Sandbox map.
pub(crate) fn sync_skin(
    mut skin: ResMut<SkinChoice>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
) {
    if !sandbox_match(&presented) {
        return;
    }
    let Some(snap) = presented.snapshot() else {
        return;
    };
    if snap.meta.for_client(local.0).is_none() {
        return;
    }
    let worn = snap
        .meta
        .sandbox_skins
        .iter()
        .find(|(holder, _)| *holder == local.0)
        .map(|(_, skin)| *skin);
    let wanted = skin.wanted();
    if worn == wanted {
        return;
    }
    if skin.asked.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(1)) {
        return;
    }
    let Some(inbox) = inbox.as_deref_mut() else {
        return;
    };
    skin.asked = Some(std::time::Instant::now());
    let op = SandboxOp::Skin(wanted.unwrap_or_default());
    let _ = inbox.push(local.0, ClientAction::Sandbox { request_id: seq.allocate(), op });
}

/// On the host: carries out the NPC requests the authority took from any
/// player, so a joined player's spawn menu brings NPCs as the host's does.
pub(crate) fn serve_npc_requests(
    authority: Option<Res<net::AuthorityWorld>>,
    bots: Option<(
        ResMut<bots::BotAddQueue>,
        ResMut<bots::BotHold>,
        ResMut<bots::BotTpQueue>,
    )>,
    mut served: Local<u32>,
) {
    // Only the authority's process runs bots; a joined player's does not.
    let (Some(authority), Some((mut add, mut hold, mut tp))) = (authority, bots) else {
        return;
    };
    for request in authority.0.sandbox_npc_requests() {
        if request.seq.wrapping_sub(*served) as i32 <= 0 {
            continue;
        }
        *served = request.seq;
        match request.op {
            sim::NpcOp::Add(n) => add.push(u32::from(n)),
            sim::NpcOp::Dummy(n) => add.push_dummy(u32::from(n)),
            sim::NpcOp::Hold(on) => hold.0 = on,
            sim::NpcOp::BringHere => tp.push(bots::BotTpRequest {
                target: bots::BotTpTarget::All,
                where_: bots::BotTpWhere::Absolute {
                    origin: request.at,
                    yaw: Some(request.yaw),
                    pitch: None,
                },
            }),
        }
    }
}

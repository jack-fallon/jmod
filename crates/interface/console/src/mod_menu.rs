//! In-game mod menu: an overlay drawn over the world (not a pause screen) that
//! runs the local-match cheat commands. Opens only from the `modmenu` command
//! now; N / F1 / LT + D-pad up open the trickshot menu, whose MODS tab holds these.
//! D-pad or arrows move, A / Enter selects, B / Backspace goes back, LB / RB or [ / ] switch tabs; left/right adjust sliders.

use bevy::prelude::*;
use frame::{
    AppScreen, GAMEPAD_DPAD_DOWN, GAMEPAD_DPAD_LEFT, GAMEPAD_DPAD_RIGHT, GAMEPAD_DPAD_UP,
    GAMEPAD_EAST, GAMEPAD_LEFT_SHOULDER, GAMEPAD_LEFT_THUMB, GAMEPAD_LEFT_TRIGGER, GAMEPAD_NORTH,
    GAMEPAD_RIGHT_SHOULDER, GAMEPAD_RIGHT_THUMB, GAMEPAD_RIGHT_TRIGGER, GAMEPAD_SELECT,
    GAMEPAD_SOUTH, GAMEPAD_START, GAMEPAD_WEST, NativeGamepadInput,
};
use sim::{Cheat, CheatFlags, CustomMode, PhysicsTweaks};
use ui::{MenuEnabled, UiLayer};

use crate::{ConsoleQueue, ConsoleState};

/// Buttons the menu reads while it is open; gameplay does not see them.
const MENU_BITS: u32 = GAMEPAD_DPAD_UP
    | GAMEPAD_DPAD_DOWN
    | GAMEPAD_DPAD_LEFT
    | GAMEPAD_DPAD_RIGHT
    | GAMEPAD_SOUTH
    | GAMEPAD_EAST
    | GAMEPAD_LEFT_SHOULDER
    | GAMEPAD_RIGHT_SHOULDER;

const MAX_ROWS: usize = 16;

const GIVE_WEAPONS: [(&str, &str); 14] = [
    ("ak47", "AK-47"),
    ("m4", "M4A1"),
    ("scar", "SCAR-H"),
    ("fal", "FAL"),
    ("ump45", "UMP45"),
    ("p90", "P90"),
    ("m240", "M240"),
    ("cheytac", "Intervention"),
    ("barrett", "Barrett .50cal"),
    ("spas12", "SPAS-12"),
    ("aa12", "AA-12"),
    ("deserteagle", "Desert Eagle"),
    ("rpg", "RPG-7"),
    ("riotshield", "Riot Shield"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Main,
    Trickshot,
    Weapons,
    Physics,
    Modes,
    Give,
}

/// Tab order; `Give` is a sub-page of Main.
const TABS: [Page; 5] = [
    Page::Main,
    Page::Trickshot,
    Page::Weapons,
    Page::Physics,
    Page::Modes,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Main => "MAIN",
            Page::Trickshot => "TRICKSHOT",
            Page::Weapons => "WEAPONS",
            Page::Physics => "PHYSICS",
            Page::Modes => "MODES",
            Page::Give => "GIVE WEAPON",
        }
    }

    fn tab(self) -> Page {
        if self == Page::Give { Page::Main } else { self }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Physics {
    Gravity,
    Speed,
    Jump,
    Noclip,
}

impl Physics {
    pub(crate) fn value(self, physics: PhysicsTweaks) -> f32 {
        match self {
            Physics::Gravity => physics.gravity as f32,
            Physics::Speed => physics.speed as f32,
            Physics::Jump => physics.jump_height,
            Physics::Noclip => physics.noclip_speed,
        }
    }

    /// (command, step, min, max)
    pub(crate) fn range(self) -> (&'static str, f32, f32, f32) {
        match self {
            Physics::Gravity => ("g_gravity", 100.0, 0.0, 2000.0),
            Physics::Speed => ("g_speed", 20.0, 40.0, 700.0),
            Physics::Jump => ("jump_height", 20.0, 0.0, 800.0),
            Physics::Noclip => ("noclip_speed", 100.0, 100.0, 4000.0),
        }
    }
}

#[derive(Clone, Copy)]
enum ClientFlag {
    NoRecoil,
    ThirdPerson,
    FreezeBots,
}

#[derive(Clone, Copy)]
enum Entry {
    Toggle(&'static str, Cheat, &'static str),
    Client(&'static str, ClientFlag),
    Slider(&'static str, Physics),
    Run(&'static str, &'static str),
    Give(&'static str, &'static str),
    Mode(CustomMode),
    Open(&'static str, Page),
    Back(&'static str),
}

fn entries(page: Page) -> Vec<Entry> {
    match page {
        Page::Main => vec![
            // First, so N then Enter toggles it.
            Entry::Toggle("Noclip", Cheat::Noclip, "noclip"),
            Entry::Toggle("God Mode", Cheat::God, "god"),
            Entry::Toggle("Infinite Ammo", Cheat::InfiniteAmmo, "infammo"),
            Entry::Open("Give Weapon  >", Page::Give),
            Entry::Run("Drop Weapon", "dropweapon"),
            Entry::Run("Skateboard On / Off", "skate"),
            Entry::Run("Faith Runner On / Off", "faith"),
            Entry::Run("Web Swing On / Off", "swing"),
            Entry::Run("Portal Gun On / Off", "portalgun"),
            Entry::Run("Add 1 Bot", "bot add 1"),
            Entry::Run("Add 5 Bots", "bot add 5"),
            Entry::Run("Kill Myself", "kill"),
            Entry::Back("Close"),
        ],
        Page::Trickshot => vec![
            Entry::Run("Save Position", "savepos"),
            Entry::Run("Load Position", "loadpos"),
            Entry::Client("Freeze Bots", ClientFlag::FreezeBots),
            Entry::Run("Bots To Me", "bottome"),
            Entry::Client("Third Person", ClientFlag::ThirdPerson),
            Entry::Run("Inspect Weapon", "inspect"),
            Entry::Back("Close"),
        ],
        Page::Weapons => vec![
            Entry::Toggle("Rapid Fire", Cheat::RapidFire, "rapidfire"),
            Entry::Toggle("No Spread", Cheat::NoSpread, "nospread"),
            Entry::Client("No Recoil", ClientFlag::NoRecoil),
            Entry::Toggle("Infinite Ammo", Cheat::InfiniteAmmo, "infammo"),
            Entry::Run("Drop Weapon", "dropweapon"),
            Entry::Back("Close"),
        ],
        Page::Physics => vec![
            Entry::Slider("Gravity", Physics::Gravity),
            Entry::Slider("Move Speed", Physics::Speed),
            Entry::Slider("Jump Height", Physics::Jump),
            Entry::Slider("Noclip Speed", Physics::Noclip),
            Entry::Run("Moon Gravity", "g_gravity 200"),
            Entry::Run("Super Jump", "jump_height 300"),
            Entry::Run("Speed Demon", "g_speed 380"),
            Entry::Run("Movement: MW2", "movestyle mw2"),
            Entry::Run("Movement: Titanfall Pilot", "movestyle pilot"),
            Entry::Run("Movement: CS / KZ", "movestyle kz"),
            Entry::Run("Movement: CS Auto-Bhop", "movestyle bhop"),
            Entry::Run("Grapple + Parachute On / Off", "grapple"),
            Entry::Run("Reset Physics", "physics_reset"),
            Entry::Back("Close"),
        ],
        Page::Modes => CustomMode::ALL
            .into_iter()
            .map(Entry::Mode)
            .chain([Entry::Back("Close")])
            .collect(),
        Page::Give => GIVE_WEAPONS
            .iter()
            .map(|(weapon, label)| Entry::Give(label, weapon))
            .chain([Entry::Back("<  Back")])
            .collect(),
    }
}

#[derive(Resource, Default)]
pub(crate) struct ModMenu {
    pub(crate) open: bool,
    page: Page,
    cursor: usize,
    /// Gamepad bits (frame::GAMEPAD_*) held back from gameplay until released,
    /// so the press that drove the menu never also fires, jumps or knifes.
    pub(crate) swallow: u32,
    /// Shared with the trickshot menu, which shows and flips the same hold.
    pub(crate) freeze_bots: bool,
    drawn: Option<DrawnState>,
}

/// Everything a row shows, so the text is only rebuilt when it changes.
#[derive(Clone, Copy, PartialEq)]
struct DrawnState {
    page: Page,
    cursor: usize,
    mode: CustomMode,
    cheats: CheatFlags,
    physics: PhysicsTweaks,
    flags: [bool; 3],
}

/// Live state the menu reads to label and drive its rows.
struct MenuView {
    mode: CustomMode,
    cheats: CheatFlags,
    physics: PhysicsTweaks,
    no_recoil: bool,
    third_person: bool,
}

impl MenuView {
    fn read(
        authority: Option<&net::AuthorityWorld>,
        local: sim::ClientId,
        extras: &frame::ViewExtras,
        settings: &frame::GameSettings,
    ) -> Self {
        Self {
            mode: authority.map(|world| world.0.mode()).unwrap_or_default(),
            cheats: authority
                .and_then(|world| world.0.client_meta(local))
                .map(|meta| meta.cheats)
                .unwrap_or_default(),
            physics: authority.map(|world| world.0.physics()).unwrap_or_default(),
            no_recoil: extras.no_recoil,
            third_person: settings.third_person,
        }
    }
}

#[derive(Component)]
pub(crate) struct ModMenuPanel;

#[derive(Component)]
pub(crate) struct ModMenuRow(usize);

pub(crate) fn spawn_mod_menu(commands: &mut Commands, font: Handle<Font>) {
    commands
        .spawn((
            ModMenuPanel,
            UiLayer::Overlay,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(24),
                top: px(176),
                width: px(380),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(2),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.78)),
            GlobalZIndex(19_500),
        ))
        .with_children(|panel| {
            for row in 0..MAX_ROWS + 3 {
                panel.spawn((
                    ModMenuRow(row),
                    Text::new(""),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(match row {
                            0 => 18.0,
                            1 => 13.0,
                            _ => 15.0,
                        }),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            }
        });
}

/// Map a gilrs pad to the same bits the native macOS pad reports.
pub(crate) fn gilrs_bits(pad: &Gamepad, pressed: impl Fn(&Gamepad, GamepadButton) -> bool) -> u32 {
    [
        (GamepadButton::South, GAMEPAD_SOUTH),
        (GamepadButton::East, GAMEPAD_EAST),
        (GamepadButton::West, GAMEPAD_WEST),
        (GamepadButton::North, GAMEPAD_NORTH),
        (GamepadButton::LeftTrigger, GAMEPAD_LEFT_SHOULDER),
        (GamepadButton::RightTrigger, GAMEPAD_RIGHT_SHOULDER),
        (GamepadButton::LeftTrigger2, GAMEPAD_LEFT_TRIGGER),
        (GamepadButton::RightTrigger2, GAMEPAD_RIGHT_TRIGGER),
        (GamepadButton::Select, GAMEPAD_SELECT),
        (GamepadButton::Start, GAMEPAD_START),
        (GamepadButton::LeftThumb, GAMEPAD_LEFT_THUMB),
        (GamepadButton::RightThumb, GAMEPAD_RIGHT_THUMB),
        (GamepadButton::DPadUp, GAMEPAD_DPAD_UP),
        (GamepadButton::DPadDown, GAMEPAD_DPAD_DOWN),
        (GamepadButton::DPadLeft, GAMEPAD_DPAD_LEFT),
        (GamepadButton::DPadRight, GAMEPAD_DPAD_RIGHT),
    ]
    .into_iter()
    .filter(|(button, _)| pressed(pad, *button))
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// Held and just-pressed frame::GAMEPAD_* bits, from the native macOS pad
/// when one is connected, else the first gilrs pad.
pub(crate) fn pad_state(native: &NativeGamepadInput, gamepads: &Query<&Gamepad>) -> (u32, u32) {
    if native.connected {
        let pressed = (0..16)
            .map(|bit| 1u32 << bit)
            .filter(|bit| native.just_pressed(*bit))
            .fold(0, |bits, bit| bits | bit);
        (native.buttons, pressed)
    } else if let Some(pad) = gamepads.iter().next() {
        (
            gilrs_bits(pad, |pad, button| pad.pressed(button)),
            gilrs_bits(pad, |pad, button| pad.just_pressed(button)),
        )
    } else {
        (0, 0)
    }
}

/// The frame::GAMEPAD_* bit a gilrs button reports as, for masking.
pub(crate) fn gilrs_button_bit(button: GamepadButton) -> u32 {
    match button {
        GamepadButton::South => GAMEPAD_SOUTH,
        GamepadButton::East => GAMEPAD_EAST,
        GamepadButton::RightThumb => GAMEPAD_RIGHT_THUMB,
        GamepadButton::LeftTrigger => GAMEPAD_LEFT_SHOULDER,
        GamepadButton::RightTrigger => GAMEPAD_RIGHT_SHOULDER,
        GamepadButton::DPadUp => GAMEPAD_DPAD_UP,
        GamepadButton::DPadDown => GAMEPAD_DPAD_DOWN,
        GamepadButton::DPadLeft => GAMEPAD_DPAD_LEFT,
        GamepadButton::DPadRight => GAMEPAD_DPAD_RIGHT,
        _ => 0,
    }
}

/// Keys the open menu reads; gameplay binds on them are skipped meanwhile.
pub(crate) fn menu_owns_key(key: KeyCode) -> bool {
    matches!(
        key,
        KeyCode::ArrowUp
            | KeyCode::ArrowDown
            | KeyCode::ArrowLeft
            | KeyCode::ArrowRight
            | KeyCode::Enter
            | KeyCode::NumpadEnter
            | KeyCode::Backspace
            | KeyCode::BracketLeft
            | KeyCode::BracketRight
            | KeyCode::KeyQ
            | KeyCode::KeyE
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
    )
}

#[derive(Clone, Copy)]
enum MenuAction {
    Toggle,
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    PrevTab,
    NextTab,
    Tab(usize),
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_mod_menu(
    keys: Res<ButtonInput<KeyCode>>,
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    console: Res<ConsoleState>,
    pause_menu: Res<MenuEnabled>,
    screen: Option<Res<AppScreen>>,
    mut menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    (authority, local, extras, settings, _spawn_menu): (
        Option<Res<net::AuthorityWorld>>,
        Res<net::LocalPresentClient>,
        Res<frame::ViewExtras>,
        Res<frame::GameSettings>,
        Res<crate::sandbox_menu::SpawnMenu>,
    ),
) {
    let (held, pressed) = pad_state(&native, &gamepads);
    menu.swallow &= held;

    let in_game = screen.is_some_and(|screen| matches!(*screen, AppScreen::InGame));
    if !in_game || console.open || pause_menu.0 {
        menu.open = false;
        return;
    }

    let view = MenuView::read(authority.as_deref(), local.0, &extras, &settings);
    let was_open = menu.open;
    // N, F1 and LT+D-pad up open the trickshot menu now (its MODS tab has these
    // toggles); this menu opens only from the `modmenu` command.
    let mut actions = Vec::new();
    if menu.open {
        let key = |code| keys.just_pressed(code);
        let pad = |bits| pressed & bits != 0;
        for (hit, action) in [
            (
                key(KeyCode::ArrowUp) || pad(GAMEPAD_DPAD_UP),
                MenuAction::Up,
            ),
            (
                key(KeyCode::ArrowDown) || pad(GAMEPAD_DPAD_DOWN),
                MenuAction::Down,
            ),
            (
                key(KeyCode::ArrowLeft) || pad(GAMEPAD_DPAD_LEFT),
                MenuAction::Left,
            ),
            (
                key(KeyCode::ArrowRight) || pad(GAMEPAD_DPAD_RIGHT),
                MenuAction::Right,
            ),
            (
                key(KeyCode::Enter) || key(KeyCode::NumpadEnter) || pad(GAMEPAD_SOUTH),
                MenuAction::Select,
            ),
            (
                key(KeyCode::Backspace) || pad(GAMEPAD_EAST),
                MenuAction::Back,
            ),
            (
                key(KeyCode::BracketLeft)
                    || key(KeyCode::KeyQ)
                    || key(KeyCode::PageUp)
                    || pad(GAMEPAD_LEFT_SHOULDER),
                MenuAction::PrevTab,
            ),
            (
                key(KeyCode::BracketRight)
                    || key(KeyCode::KeyE)
                    || key(KeyCode::PageDown)
                    || pad(GAMEPAD_RIGHT_SHOULDER),
                MenuAction::NextTab,
            ),
            (key(KeyCode::Digit1), MenuAction::Tab(0)),
            (key(KeyCode::Digit2), MenuAction::Tab(1)),
            (key(KeyCode::Digit3), MenuAction::Tab(2)),
            (key(KeyCode::Digit4), MenuAction::Tab(3)),
            (key(KeyCode::Digit5), MenuAction::Tab(4)),
        ] {
            if hit {
                actions.push(action);
            }
        }
    }
    for action in actions {
        apply(&mut menu, action, &mut queue, &view);
    }
    if was_open || menu.open {
        menu.swallow |= held & MENU_BITS;
    }
}

fn apply(menu: &mut ModMenu, action: MenuAction, queue: &mut ConsoleQueue, view: &MenuView) {
    let rows = entries(menu.page);
    let row = rows[menu.cursor.min(rows.len() - 1)];
    let switch_tab = |menu: &mut ModMenu, delta: isize| {
        let index = TABS
            .iter()
            .position(|tab| *tab == menu.page.tab())
            .unwrap_or(0) as isize;
        menu.page = TABS[(index + delta).rem_euclid(TABS.len() as isize) as usize];
        menu.cursor = 0;
    };
    match action {
        MenuAction::Toggle => {
            menu.open = !menu.open;
            menu.page = Page::Main;
            menu.cursor = 0;
        }
        _ if !menu.open => {}
        MenuAction::Up => menu.cursor = (menu.cursor + rows.len() - 1) % rows.len(),
        MenuAction::Down => menu.cursor = (menu.cursor + 1) % rows.len(),
        MenuAction::PrevTab => switch_tab(menu, -1),
        MenuAction::NextTab => switch_tab(menu, 1),
        MenuAction::Tab(index) => {
            if let Some(tab) = TABS.get(index) {
                menu.page = *tab;
                menu.cursor = 0;
            }
        }
        MenuAction::Left | MenuAction::Right if matches!(row, Entry::Slider(..)) => {
            if let Entry::Slider(_, physics) = row {
                let (command, step, min, max) = physics.range();
                let sign = if matches!(action, MenuAction::Left) {
                    -1.0
                } else {
                    1.0
                };
                let value = (physics.value(view.physics) + step * sign).clamp(min, max);
                queue.push_line(&format!("{command} {value}"));
            }
        }
        MenuAction::Left if menu.page == Page::Give => go_back(menu),
        MenuAction::Left => switch_tab(menu, -1),
        MenuAction::Right if menu.page != Page::Give => switch_tab(menu, 1),
        MenuAction::Back => go_back(menu),
        MenuAction::Right | MenuAction::Select => match row {
            Entry::Toggle(_, _, command) | Entry::Run(_, command) => queue.push_line(command),
            Entry::Client(_, ClientFlag::NoRecoil) => queue.push_line("norecoil"),
            Entry::Client(_, ClientFlag::ThirdPerson) => queue.push_line("thirdperson"),
            Entry::Client(_, ClientFlag::FreezeBots) => {
                menu.freeze_bots = !menu.freeze_bots;
                let state = if menu.freeze_bots { "on" } else { "off" };
                queue.push_line(&format!("bot hold {state}"));
            }
            Entry::Slider(..) => {}
            Entry::Give(_, weapon) => queue.push_line(&format!("give {weapon}")),
            Entry::Mode(mode) => queue.push_line(&format!("mode {}", mode.name())),
            Entry::Open(_, page) => {
                menu.page = page;
                menu.cursor = 0;
            }
            Entry::Back(_) => go_back(menu),
        },
    }
}

/// `modmenu [toggle|up|down|left|right|select|back|prevtab|nexttab]` —
/// bindable, and drives the menu from scripts. Bare toggles.
pub(crate) fn route_mod_menu_command(
    mut events: MessageReader<crate::ConsoleCommand>,
    mut menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    extras: Res<frame::ViewExtras>,
    settings: Res<frame::GameSettings>,
) {
    for cmd in events.read() {
        if cmd.name != "modmenu" {
            continue;
        }
        let action = match cmd.args.first().map(String::as_str) {
            None | Some("toggle") => MenuAction::Toggle,
            Some("up") => MenuAction::Up,
            Some("down") => MenuAction::Down,
            Some("left") => MenuAction::Left,
            Some("right") => MenuAction::Right,
            Some("select") => MenuAction::Select,
            Some("back") => MenuAction::Back,
            Some("prevtab") => MenuAction::PrevTab,
            Some("nexttab") => MenuAction::NextTab,
            Some(other) => {
                diag::warn!(Console, "modmenu: unknown action `{other}`");
                continue;
            }
        };
        let view = MenuView::read(authority.as_deref(), local.0, &extras, &settings);
        apply(&mut menu, action, &mut queue, &view);
    }
}

fn go_back(menu: &mut ModMenu) {
    if menu.page == Page::Give {
        menu.page = Page::Main;
        menu.cursor = 3;
    } else {
        menu.open = false;
    }
}

pub(crate) fn draw_mod_menu(
    mut menu: ResMut<ModMenu>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    extras: Res<frame::ViewExtras>,
    settings: Res<frame::GameSettings>,
    mut panel: Query<&mut Visibility, With<ModMenuPanel>>,
    mut rows: Query<(&ModMenuRow, &mut Text, &mut TextColor)>,
) {
    let Ok(mut visibility) = panel.single_mut() else {
        return;
    };
    if !menu.open {
        *visibility = Visibility::Hidden;
        menu.drawn = None;
        return;
    }
    *visibility = Visibility::Inherited;
    let view = MenuView::read(authority.as_deref(), local.0, &extras, &settings);
    let state = DrawnState {
        page: menu.page,
        cursor: menu.cursor,
        mode: view.mode,
        cheats: view.cheats,
        physics: view.physics,
        flags: [view.no_recoil, view.third_person, menu.freeze_bots],
    };
    if menu.drawn == Some(state) {
        return;
    }
    menu.drawn = Some(state);

    let list = entries(menu.page);
    let tabs = TABS
        .iter()
        .map(|tab| {
            if *tab == menu.page.tab() {
                format!("[{}]", tab.title())
            } else {
                tab.title().to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("  ");
    let on_off = |on: bool| if on { "ON" } else { "OFF" };
    for (row, mut text, mut color) in &mut rows {
        let (line, tint) = match row.0 {
            0 => (
                format!("MOD MENU - {}", menu.page.title()),
                Color::srgb(0.98, 0.78, 0.25),
            ),
            1 => (tabs.clone(), Color::srgb(0.7, 0.75, 0.8)),
            index => {
                if let Some(entry) = list.get(index - 2) {
                    let selected = index - 2 == menu.cursor;
                    let label = match *entry {
                        Entry::Toggle(label, cheat, _) => {
                            format!("{label}  [{}]", on_off(view.cheats.get(cheat)))
                        }
                        Entry::Client(label, flag) => {
                            let on = match flag {
                                ClientFlag::NoRecoil => view.no_recoil,
                                ClientFlag::ThirdPerson => view.third_person,
                                ClientFlag::FreezeBots => menu.freeze_bots,
                            };
                            format!("{label}  [{}]", on_off(on))
                        }
                        Entry::Mode(mode) => {
                            if mode == view.mode {
                                format!("{}  [ACTIVE]", mode.label())
                            } else {
                                mode.label().to_owned()
                            }
                        }
                        Entry::Slider(label, physics) => {
                            format!("{label}  < {:.0} >", physics.value(view.physics))
                        }
                        Entry::Run(label, _)
                        | Entry::Give(label, _)
                        | Entry::Open(label, _)
                        | Entry::Back(label) => label.to_owned(),
                    };
                    let tint = if selected {
                        Color::srgb(0.40, 0.90, 1.0)
                    } else {
                        Color::srgb(0.92, 0.94, 0.96)
                    };
                    (
                        format!("{} {label}", if selected { ">" } else { " " }),
                        tint,
                    )
                } else if index == list.len() + 2 {
                    (
                        "Up/Down move  Enter/A select  Left/Right or Q/E tabs  1-5 jump  Bksp/B back".to_owned(),
                        Color::srgb(0.6, 0.65, 0.7),
                    )
                } else {
                    (String::new(), Color::WHITE)
                }
            }
        };
        *text = Text::new(line);
        *color = TextColor(tint);
    }
}

//! The mod menu: jmod's trickshot menu, for zombies, drawn over the world on
//! the right. Opens with N, F1 or F2, or LT + D-pad up on a controller, on
//! the tab and row last highlighted. Arrows or the D-pad move, Enter / A
//! selects, Q / E or LB / RB switch tabs, left / right adjust, Backspace / B
//! closes. The player can still walk and shoot meanwhile.
//!
//! Every row runs a console command, so each one can also be bound to a key.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use ui::UiLayer;

use crate::cheats::{Cheats, GRAVITY, JUMP, PERKS, POWERUPS, SPEED};
use crate::saved_position::SAVE_SLOTS;
use crate::world_look::{Weather, WorldLook, hour_label};
use crate::{BindButton, ConsoleCommand, ConsoleQueue, ConsoleState, PadButton};

/// Rows shown at once; a longer tab scrolls.
const WINDOW: usize = 13;
const TEXT_ROWS: usize = WINDOW + 3;

/// (weapon, label): what the maps' boxes, walls and side quests hand out.
/// Only the ones the map has are listed.
const GUNS: [(&str, &str); 39] = [
    ("ray_gun_zm", "Ray Gun"),
    ("thundergun_zm", "Thundergun"),
    ("tesla_gun_zm", "Wunderwaffe DG-2"),
    ("freezegun_zm", "Winter's Howl"),
    ("shrink_ray_zm", "31-79 JGb215"),
    ("humangun_zm", "V-R11"),
    ("sniper_explosive_zm", "Scavenger"),
    ("microwavegundw_zm", "Wave Gun"),
    ("zombie_cymbal_monkey", "Monkey Bombs"),
    ("crossbow_explosive_zm", "Crossbow"),
    ("knife_ballistic_zm", "Ballistic Knife"),
    ("m72_law_zm", "M72 LAW"),
    ("china_lake_zm", "China Lake"),
    ("hk21_zm", "HK21"),
    ("rpk_zm", "RPK"),
    ("galil_zm", "Galil"),
    ("commando_zm", "Commando"),
    ("famas_zm", "FAMAS"),
    ("aug_acog_zm", "AUG"),
    ("fnfal_zm", "FN FAL"),
    ("g11_lps_zm", "G11"),
    ("spectre_zm", "Spectre"),
    ("m14_zm", "M14"),
    ("m16_zm", "M16"),
    ("ak74u_zm", "AK-74u"),
    ("mp5k_zm", "MP5K"),
    ("mp40_zm", "MP40"),
    ("mpl_zm", "MPL"),
    ("pm63_zm", "PM63"),
    ("spas_zm", "SPAS-12"),
    ("hs10_zm", "HS-10"),
    ("ithaca_zm", "Stakeout"),
    ("rottweil72_zm", "Olympia"),
    ("dragunov_zm", "Dragunov"),
    ("l96a1_zm", "L96A1"),
    ("python_zm", "Python"),
    ("cz75_zm", "CZ75"),
    ("cz75dw_zm", "CZ75 Dual Wield"),
    ("m1911_zm", "M1911"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Main,
    Round,
    Perks,
    Drops,
    Guns,
    Physics,
    World,
}

const TABS: [(Page, &str); 7] = [
    (Page::Main, "MAIN"),
    (Page::Round, "ROUND"),
    (Page::Perks, "PERKS"),
    (Page::Drops, "DROPS"),
    (Page::Guns, "GUNS"),
    (Page::Physics, "PHYSICS"),
    (Page::World, "WORLD"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Switch {
    Noclip,
    God,
    InfiniteAmmo,
    OneShot,
    Ignored,
    RapidFire,
    NoSpread,
    NoRecoil,
    ThirdPerson,
    Cycle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slider {
    Slot,
    Gravity,
    Speed,
    Jump,
    TimeScale,
    Hour,
    Weather,
    Intensity,
    Wind,
    Fog,
    Brightness,
    Saturation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Switch(&'static str, Switch, &'static str),
    Slider(&'static str, Slider),
    SavePos,
    LoadPos,
    /// (label, command, its argument)
    Run(&'static str, &'static str, &'static str),
    Close,
}

fn entries(page: Page, guns: &[usize]) -> Vec<Entry> {
    use Entry::{Close, LoadPos, Run, SavePos};
    let mut rows = match page {
        // UFO first: N, Enter, N toggles it.
        Page::Main => vec![
            Entry::Switch("UFO", Switch::Noclip, "noclip"),
            Entry::Switch("God Mode", Switch::God, "god"),
            Entry::Switch("Infinite Ammo", Switch::InfiniteAmmo, "infammo"),
            Entry::Switch("One-Shot Kills", Switch::OneShot, "oneshot"),
            Entry::Switch("Zombies Ignore You", Switch::Ignored, "notarget"),
            Entry::Switch("Rapid Fire", Switch::RapidFire, "rapidfire"),
            Entry::Switch("No Spread", Switch::NoSpread, "nospread"),
            Entry::Switch("No Recoil", Switch::NoRecoil, "norecoil"),
            Entry::Switch("Third Person", Switch::ThirdPerson, "thirdperson"),
            Entry::Slider("Position Slot", Slider::Slot),
            SavePos,
            LoadPos,
        ],
        Page::Round => vec![
            Run("+500 Points", "points", "500"),
            Run("+5,000 Points", "points", "5000"),
            Run("+50,000 Points", "points", "50000"),
            Run("Turn The Power On", "power", ""),
            Run("Open Every Door", "opendoors", ""),
            Run("Kill All Zombies", "killzombies", ""),
            Run("Next Round", "round", "+1"),
            Run("Skip 5 Rounds", "round", "+5"),
            Run("Skip 10 Rounds", "round", "+10"),
            Run("Get Up (When Down)", "reviveme", ""),
            Run("Restart The Map", "map_restart", ""),
        ],
        Page::Perks => [Run("Every Perk", "perk", "all")]
            .into_iter()
            .chain(PERKS.map(|(name, _, label)| Run(label, "perk", name)))
            .collect(),
        Page::Drops => POWERUPS
            .map(|(name, _, label)| Run(label, "powerup", name))
            .to_vec(),
        Page::Guns => [
            Run("Pack-a-Punch This Gun", "pap", ""),
            Run("Fill All Ammo", "maxammo", ""),
        ]
        .into_iter()
        .chain(guns.iter().map(|&i| Run(GUNS[i].1, "gun", GUNS[i].0)))
        .collect(),
        Page::Physics => vec![
            Entry::Slider("Gravity", Slider::Gravity),
            Entry::Slider("Jump Height", Slider::Jump),
            Entry::Slider("Move Speed", Slider::Speed),
            Entry::Slider("Game Speed", Slider::TimeScale),
            Run("Reset Physics", "physics_reset", ""),
            Run("Normal Game Speed", "timescale", "1"),
        ],
        Page::World => vec![
            Entry::Slider("Time Of Day", Slider::Hour),
            Entry::Switch("Day Cycle", Switch::Cycle, "env cycle"),
            Entry::Slider("Weather", Slider::Weather),
            Entry::Slider("Intensity", Slider::Intensity),
            Entry::Slider("Wind", Slider::Wind),
            Entry::Slider("Fog", Slider::Fog),
            Entry::Slider("Brightness", Slider::Brightness),
            Entry::Slider("Saturation", Slider::Saturation),
            Run("Reset To The Map's Own", "env", "reset"),
            Run("Save For This Map", "env", "save"),
        ],
    };
    rows.push(Close);
    rows
}

#[derive(Resource, Default)]
pub(crate) struct ModMenu {
    pub(crate) open: bool,
    page: Page,
    cursor: usize,
    /// First row shown of a tab longer than the panel.
    top: usize,
    /// Saved-position slot, 0-based.
    slot: usize,
    /// The guns of `GUNS` this match has.
    guns: Vec<usize>,
    /// The menu had the keys at some point this frame.
    holding: bool,
    drawn: Vec<String>,
}

impl ModMenu {
    /// `env`: the WORLD tab, open.
    pub(crate) fn open_world(&mut self) {
        if self.page != Page::World {
            (self.page, self.cursor, self.top) = (Page::World, 0, 0);
        }
        self.open = true;
    }

    /// The menu has this button: the match does not see it.
    pub(crate) fn holds(&self, button: BindButton) -> bool {
        self.holding && action_of(button).is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Toggle,
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    PrevTab,
    NextTab,
}

/// What a button does while the menu is open.
fn action_of(button: BindButton) -> Option<Action> {
    Some(match button {
        BindButton::Key(KeyCode::KeyN | KeyCode::F1 | KeyCode::F2) => Action::Toggle,
        BindButton::Key(KeyCode::ArrowUp) | BindButton::Pad(PadButton::DpadUp) => Action::Up,
        BindButton::Key(KeyCode::ArrowDown) | BindButton::Pad(PadButton::DpadDown) => Action::Down,
        BindButton::Key(KeyCode::ArrowLeft) | BindButton::Pad(PadButton::DpadLeft) => Action::Left,
        BindButton::Key(KeyCode::ArrowRight) | BindButton::Pad(PadButton::DpadRight) => {
            Action::Right
        }
        BindButton::Key(KeyCode::Enter | KeyCode::NumpadEnter)
        | BindButton::Pad(PadButton::South) => Action::Select,
        BindButton::Key(KeyCode::Backspace) | BindButton::Pad(PadButton::East) => Action::Back,
        BindButton::Key(KeyCode::KeyQ | KeyCode::BracketLeft)
        | BindButton::Pad(PadButton::LeftBumper) => Action::PrevTab,
        BindButton::Key(KeyCode::KeyE | KeyCode::BracketRight)
        | BindButton::Pad(PadButton::RightBumper) => Action::NextTab,
        _ => return None,
    })
}

const KEYS: [KeyCode; 14] = [
    KeyCode::KeyN,
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Enter,
    KeyCode::NumpadEnter,
    KeyCode::Backspace,
    KeyCode::KeyQ,
    KeyCode::KeyE,
    KeyCode::BracketLeft,
    KeyCode::BracketRight,
];

/// The live values the rows show and step from.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Live<'w> {
    cheats: Res<'w, Cheats>,
    speed: Res<'w, net::HostTimeScale>,
    look: Res<'w, WorldLook>,
    authority: Option<Res<'w, net::AuthorityWorld>>,
    local: Res<'w, net::LocalPresentClient>,
    settings: Res<'w, frame::GameSettings>,
}

impl Live<'_> {
    fn on(&self, which: Switch) -> bool {
        match which {
            Switch::Noclip => self.cheats.noclip,
            Switch::God => self
                .authority
                .as_deref()
                .and_then(|world| world.0.client_meta(self.local.0))
                .is_some_and(|meta| meta.god_mode),
            Switch::InfiniteAmmo => self.cheats.infinite_ammo,
            Switch::OneShot => self.cheats.one_shot,
            Switch::Ignored => self.cheats.ignored,
            Switch::RapidFire => self.cheats.rapid_fire,
            Switch::NoSpread => self.cheats.no_spread,
            Switch::NoRecoil => self.cheats.no_recoil,
            Switch::ThirdPerson => self.settings.third_person,
            Switch::Cycle => self.look.env.time_on && self.look.env.cycle,
        }
    }

    fn shown(&self, slider: Slider, slot: usize) -> String {
        let env = &self.look.env;
        let own = |on: bool, text: String| if on { text } else { "map's own".to_owned() };
        match slider {
            Slider::Slot => (slot + 1).to_string(),
            Slider::Gravity => format!("{:.0}", self.cheats.gravity.unwrap_or(GRAVITY)),
            Slider::Speed => format!("{:.0}", self.cheats.speed.unwrap_or(SPEED)),
            Slider::Jump => format!("{:.0}", self.cheats.jump.unwrap_or(JUMP)),
            Slider::TimeScale if self.speed.0 == 0.0 => "frozen".to_owned(),
            Slider::TimeScale => format!("{:.2}x", self.speed.0),
            Slider::Hour => own(env.time_on, hour_label(env.hour)),
            Slider::Weather => env.weather.title().to_owned(),
            Slider::Intensity => format!("{:.0}%", env.intensity * 100.0),
            Slider::Wind => format!("{:.0}%", env.wind * 100.0),
            Slider::Fog => own(env.fog_on, format!("{:.0}", env.fog_distance)),
            Slider::Brightness => format!("{:+.0}%", env.brightness * 100.0),
            Slider::Saturation => format!("{:.0}%", env.saturation * 100.0),
        }
    }

    /// The command one step left or right.
    fn stepped(&self, slider: Slider, dir: f32) -> Option<String> {
        let env = &self.look.env;
        // Tenths do not add up exactly: keep the numbers round.
        let step = |now: f32, size: f32, min: f32, max: f32| {
            (((now / size).round() + dir) * size).clamp(min, max)
        };
        Some(match slider {
            Slider::Slot => return None,
            Slider::Gravity => format!(
                "g_gravity {}",
                step(self.cheats.gravity.unwrap_or(GRAVITY), 100.0, 0.0, 2000.0)
            ),
            Slider::Speed => format!(
                "g_speed {}",
                step(self.cheats.speed.unwrap_or(SPEED), 10.0, 40.0, 700.0)
            ),
            Slider::Jump => format!(
                "jump_height {}",
                (self.cheats.jump.unwrap_or(JUMP) + dir * 20.0).clamp(0.0, 1000.0)
            ),
            Slider::TimeScale => format!("timescale {}", step(self.speed.0, 0.25, 0.0, 4.0)),
            Slider::Hour => format!(
                "env time {}",
                if env.time_on {
                    (env.hour + dir).rem_euclid(24.0).floor()
                } else {
                    12.0
                }
            ),
            Slider::Weather => {
                let all = Weather::ALL;
                let at = all.iter().position(|w| *w == env.weather).unwrap_or(0) as isize;
                let next = (at + dir as isize).rem_euclid(all.len() as isize) as usize;
                format!("env weather {}", all[next].name())
            }
            Slider::Intensity => format!("env intensity {}", step(env.intensity, 0.1, 0.0, 1.0)),
            Slider::Wind => format!("env wind {}", step(env.wind, 0.1, -1.0, 1.0)),
            Slider::Fog => {
                const STEPS: [f32; 10] = [
                    150.0, 300.0, 500.0, 750.0, 1000.0, 1500.0, 2500.0, 4000.0, 8000.0, 16000.0,
                ];
                if !env.fog_on {
                    return Some("env fog 2500".to_owned());
                }
                let next = if dir > 0.0 {
                    STEPS.iter().find(|v| **v > env.fog_distance)
                } else {
                    STEPS.iter().rev().find(|v| **v < env.fog_distance)
                };
                match next {
                    Some(v) => format!("env fog {v}"),
                    None => "env fog off".to_owned(),
                }
            }
            Slider::Brightness => {
                format!("env brightness {}", step(env.brightness, 0.05, -0.5, 0.5))
            }
            Slider::Saturation => {
                format!("env saturation {}", step(env.saturation, 0.1, 0.0, 2.0))
            }
        })
    }
}

fn act(menu: &mut ModMenu, action: Action, live: &Live<'_>, queue: &mut ConsoleQueue) {
    let rows = entries(menu.page, &menu.guns);
    menu.cursor = menu.cursor.min(rows.len() - 1);
    let row = rows[menu.cursor];
    let turn = |menu: &mut ModMenu, by: isize| {
        let at = TABS.iter().position(|(page, _)| *page == menu.page);
        let next = (at.unwrap_or(0) as isize + by).rem_euclid(TABS.len() as isize) as usize;
        (menu.page, menu.cursor, menu.top) = (TABS[next].0, 0, 0);
    };
    match action {
        // Reopens where it was left: the tab and row last highlighted.
        Action::Toggle => menu.open = !menu.open,
        _ if !menu.open => {}
        Action::Up => menu.cursor = (menu.cursor + rows.len() - 1) % rows.len(),
        Action::Down => menu.cursor = (menu.cursor + 1) % rows.len(),
        Action::PrevTab => turn(menu, -1),
        Action::NextTab => turn(menu, 1),
        Action::Back => menu.open = false,
        Action::Left | Action::Right | Action::Select => {
            let dir = if action == Action::Left { -1 } else { 1 };
            match row {
                Entry::Slider(_, Slider::Slot) => {
                    menu.slot = (menu.slot as isize + dir).rem_euclid(SAVE_SLOTS as isize) as usize;
                }
                Entry::Slider(_, slider) => {
                    if let Some(command) = live.stepped(slider, dir as f32) {
                        queue.push_line(&command);
                    }
                }
                _ if action != Action::Select => turn(menu, dir),
                Entry::Switch(_, Switch::Cycle, command) => {
                    let on = live.on(Switch::Cycle);
                    queue.push_line(&format!("{command} {}", if on { "off" } else { "10" }));
                }
                Entry::Switch(_, _, command) => queue.push_line(command),
                Entry::SavePos => queue.push_line(&format!("savepos {}", menu.slot + 1)),
                Entry::LoadPos => queue.push_line(&format!("loadpos {}", menu.slot + 1)),
                Entry::Run(_, command, arg) => {
                    queue.push_line(format!("{command} {arg}").trim_end());
                }
                Entry::Close => menu.open = false,
            }
        }
    }
    // Keep the highlighted row on the panel.
    menu.top = menu
        .top
        .min(menu.cursor)
        .max((menu.cursor + 1).saturating_sub(WINDOW));
}

/// Reads the keys before the match does, so that a press the menu uses (Q
/// and E throw grenades) stays with it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    active: Res<frame::ActivePad>,
    console: Res<ConsoleState>,
    chat: Option<Res<crate::chat::ChatState>>,
    native_menu: Res<frame::NativeGameMenu>,
    script_menus: hud::MenuState<'_>,
    screen: Option<Res<frame::AppScreen>>,
    mut menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    live: Live<'_>,
) {
    let was_open = menu.open;
    let playing = screen.is_some_and(|screen| matches!(*screen, frame::AppScreen::InGame));
    let busy = console.open
        || native_menu.0
        || chat.is_some_and(|chat| chat.captures_input())
        || script_menus.is_some_and(|menus| menus.captures_input());
    if !playing || native_menu.0 || (busy && !console.open) {
        menu.open = false;
    }
    if !playing || busy {
        menu.holding = false;
        return;
    }
    let pad = active.0.and_then(|entity| gamepads.get(entity).ok());
    let inputs = crate::BindInputs::new(&keys, pad_free_mouse()).with_pad(pad);
    let mut pressed: Vec<Action> = Vec::new();
    for button in KEYS
        .map(BindButton::Key)
        .into_iter()
        .chain(PadButton::ALL.map(BindButton::Pad))
    {
        if inputs.just_pressed(button)
            && let Some(action) = action_of(button)
        {
            pressed.push(action);
        }
    }
    if !menu.open {
        let combo = inputs.pressed(BindButton::Pad(PadButton::LeftTrigger))
            && inputs.just_pressed(BindButton::Pad(PadButton::DpadUp));
        pressed.retain(|action| *action == Action::Toggle);
        if combo {
            pressed.push(Action::Toggle);
        }
    }
    for action in pressed {
        act(&mut menu, action, &live, &mut queue);
    }
    menu.holding = was_open || menu.open;
}

fn pad_free_mouse() -> &'static ButtonInput<MouseButton> {
    static NONE: std::sync::LazyLock<ButtonInput<MouseButton>> =
        std::sync::LazyLock::new(ButtonInput::default);
    &NONE
}

/// `modmenu …`: bindable, and drives the menu from scripts. Alone it toggles.
pub(crate) fn route(
    mut events: MessageReader<ConsoleCommand>,
    mut menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    live: Live<'_>,
) {
    for cmd in events.read() {
        if !matches!(cmd.name.as_str(), "modmenu" | "trickmenu") {
            continue;
        }
        let action = match cmd.args.first().map(String::as_str) {
            None | Some("toggle") => Action::Toggle,
            Some("up") => Action::Up,
            Some("down") => Action::Down,
            Some("left") => Action::Left,
            Some("right") => Action::Right,
            Some("select") => Action::Select,
            Some("back") => Action::Back,
            Some("prevtab") => Action::PrevTab,
            Some("nexttab") => Action::NextTab,
            Some("open") => {
                menu.open = true;
                continue;
            }
            Some("close") => {
                menu.open = false;
                continue;
            }
            Some(tab) => {
                match TABS
                    .iter()
                    .find(|(_, title)| title.eq_ignore_ascii_case(tab))
                {
                    Some((page, _)) => {
                        (menu.page, menu.cursor, menu.top) = (*page, 0, 0);
                        menu.open = true;
                    }
                    None => diag::warn!(Console, "modmenu: no action or tab `{tab}`"),
                }
                continue;
            }
        };
        act(&mut menu, action, &live, &mut queue);
    }
}

/// `tapkey <n|q|e|up|down|left|right|enter|backspace>`: the key itself, held
/// a tenth of a second, as the keyboard sends it. For tests of the menu.
pub(crate) fn tap_key(
    mut events: MessageReader<ConsoleCommand>,
    mut writer: MessageWriter<KeyboardInput>,
    window: Query<Entity, With<bevy::window::PrimaryWindow>>,
    time: Res<Time<Real>>,
    mut held: Local<Vec<(KeyCode, f64)>>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let mut send = |key_code, state| {
        writer.write(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    held.retain(|(key, until)| {
        let keep = now < *until;
        if !keep {
            send(*key, ButtonState::Released);
        }
        keep
    });
    for cmd in events.read() {
        if cmd.name != "tapkey" {
            continue;
        }
        let key = match cmd.args.first().map(String::as_str) {
            Some("n") => KeyCode::KeyN,
            Some("q") => KeyCode::KeyQ,
            Some("e") => KeyCode::KeyE,
            Some("up") => KeyCode::ArrowUp,
            Some("down") => KeyCode::ArrowDown,
            Some("left") => KeyCode::ArrowLeft,
            Some("right") => KeyCode::ArrowRight,
            Some("enter") => KeyCode::Enter,
            Some("backspace") => KeyCode::Backspace,
            _ => {
                diag::warn!(
                    Console,
                    "usage: tapkey n|q|e|up|down|left|right|enter|backspace"
                );
                continue;
            }
        };
        send(key, ButtonState::Pressed);
        held.push((key, now + 0.1));
    }
}

#[derive(Component)]
pub(crate) struct Panel;

#[derive(Component)]
pub(crate) struct Row(usize);

pub(crate) fn spawn(commands: &mut Commands, font: Handle<Font>) {
    commands
        .spawn((
            Panel,
            UiLayer::Overlay,
            Visibility::Hidden,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                right: px(24),
                // High enough that the longest tab and its hint line fit in
                // a 720-pixel-tall window.
                top: px(72),
                width: px(410),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(2),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.01, 0.01, 0.84)),
            GlobalZIndex(18_500),
        ))
        .with_children(|panel| {
            for row in 0..TEXT_ROWS {
                panel.spawn((
                    Row(row),
                    Text::new(""),
                    TextLayout::no_wrap(),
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

fn lines(menu: &ModMenu, live: &Live<'_>) -> Vec<String> {
    let rows = entries(menu.page, &menu.guns);
    let tabs = TABS
        .iter()
        .map(|(page, title)| {
            if *page == menu.page {
                format!("[{title}]")
            } else {
                (*title).to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("  ");
    let mut out = vec!["ZOMBIES MOD MENU".to_owned(), tabs];
    let end = (menu.top + WINDOW).min(rows.len());
    for (i, row) in rows.iter().enumerate().take(end).skip(menu.top) {
        let label = match *row {
            Entry::Switch(label, which, _) => {
                format!("{label}  [{}]", if live.on(which) { "ON" } else { "OFF" })
            }
            Entry::Slider(label, slider) => {
                format!("{label}  < {} >", live.shown(slider, menu.slot))
            }
            Entry::SavePos => format!("Save Position {}", menu.slot + 1),
            Entry::LoadPos => format!("Load Position {}", menu.slot + 1),
            Entry::Run(label, ..) => label.to_owned(),
            Entry::Close => "Close".to_owned(),
        };
        let mark = if i == menu.cursor { ">" } else { " " };
        // More of the tab above or below the panel.
        let more = if (i == menu.top && i > 0) || (i + 1 == end && end < rows.len()) {
            "   ..."
        } else {
            ""
        };
        out.push(format!("{mark} {label}{more}"));
    }
    out.push("Arrows move  Enter picks  Q/E tab  N close".to_owned());
    out
}

pub(crate) fn draw(
    mut menu: ResMut<ModMenu>,
    live: Live<'_>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    ui_draw: Res<frame::UiDraw>,
    mut panel: Query<&mut Visibility, With<Panel>>,
    mut rows: Query<(&Row, &mut Text, &mut TextColor)>,
) {
    let Ok(mut visibility) = panel.single_mut() else {
        return;
    };
    let wanted = if menu.open && ui_draw.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    visibility.set_if_neq(wanted);
    if !menu.open {
        return;
    }
    if let Some(weapons) = weapons.filter(|weapons| weapons.is_changed() || menu.guns.is_empty()) {
        menu.guns = (0..GUNS.len())
            .filter(|&i| matches!(weapons.registry().resolve_index(GUNS[i].0), Ok(Some(_))))
            .collect();
    }
    let text = lines(&menu, &live);
    if menu.drawn == text {
        return;
    }
    let last = text.len() - 1;
    for (Row(row), mut shown, mut colour) in &mut rows {
        let line = text.get(*row).map_or("", String::as_str);
        if shown.0 != line {
            shown.0 = line.to_owned();
        }
        colour.0 = match *row {
            0 => Color::srgb(0.95, 0.22, 0.18),
            1 => Color::srgb(0.78, 0.7, 0.66),
            row if row == last => Color::srgb(0.65, 0.58, 0.55),
            _ if line.starts_with('>') => Color::srgb(1.0, 0.45, 0.35),
            _ => Color::srgb(0.95, 0.93, 0.9),
        };
    }
    menu.drawn = text;
}

pub(crate) fn reset(mut menu: ResMut<ModMenu>) {
    menu.open = false;
    menu.holding = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_ends_with_close_and_runs_registered_commands() {
        let mut registry = crate::ConsoleRegistry::default();
        crate::cheats::register(&mut registry);
        crate::saved_position::register_saved_position_commands(&mut registry);
        let all: Vec<usize> = (0..GUNS.len()).collect();
        for (page, title) in TABS {
            let rows = entries(page, &all);
            assert_eq!(rows.last(), Some(&Entry::Close), "{title}");
            for row in rows {
                if let Entry::Run(label, command, _) = row
                    && command != "map_restart"
                {
                    assert!(registry.resolve(command).is_some(), "{label}: {command}");
                }
            }
        }
        assert!(registry.resolve("savepos").is_some() && registry.resolve("loadpos").is_some());
    }

    #[test]
    fn ufo_is_first_so_n_enter_n_toggles_it() {
        assert!(matches!(
            entries(Page::Main, &[])[0],
            Entry::Switch(_, Switch::Noclip, "noclip")
        ));
    }

    #[test]
    fn the_match_keeps_every_button_while_the_menu_is_closed() {
        let mut menu = ModMenu::default();
        assert!(!menu.holds(BindButton::Key(KeyCode::KeyQ)));
        menu.holding = true;
        assert!(menu.holds(BindButton::Key(KeyCode::KeyQ)));
        assert!(!menu.holds(BindButton::Key(KeyCode::KeyW)));
        for key in KEYS {
            assert!(action_of(BindButton::Key(key)).is_some(), "{key:?}");
        }
    }
}

//! Trickshot menu: a lobby menu in the style of the old MW2 trickshot mods,
//! drawn over the world on the right. Opens with N, F1 or F2, or LT + D-pad
//! up on a controller. It reopens on the tab and row last highlighted, so a
//! missed shot is one press from Load Position again. D-pad or arrows move,
//! A / Enter selects, B / Backspace closes, LB / RB or Q / E switch tabs;
//! left/right adjust the slot and sliders.
//!
//! Every row runs a console command, so each one can also be bound to a key.
//! The commands that change the match need cheats, which every match this
//! player hosts has; on someone else's server they refuse.

use bevy::prelude::*;
use frame::{
    AppScreen, GAMEPAD_DPAD_DOWN, GAMEPAD_DPAD_LEFT, GAMEPAD_DPAD_RIGHT, GAMEPAD_DPAD_UP,
    GAMEPAD_EAST, GAMEPAD_LEFT_SHOULDER, GAMEPAD_LEFT_TRIGGER, GAMEPAD_RIGHT_SHOULDER,
    GAMEPAD_SOUTH, NativeGamepadInput,
};
use sim::{Cheat, CheatFlags, PhysicsTweaks};
use ui::{MenuEnabled, UiLayer};

use crate::extras::SAVE_SLOTS;
use crate::mod_menu::{ModMenu, Physics};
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

/// Rows shown at once; a longer tab scrolls.
const MAX_ROWS: usize = 13;

/// (give name, label): the guns trickshot lobbies hand out.
const GUNS: [(&str, &str); 8] = [
    ("cheytac", "Intervention"),
    ("barrett", "Barrett .50cal"),
    ("wa2000", "WA2000"),
    ("m21", "M21 EBR"),
    ("deserteagle", "Desert Eagle"),
    ("coltanaconda", ".44 Magnum"),
    ("usp", "USP .45"),
    ("spas12", "SPAS-12"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Main,
    Bots,
    Weapons,
    Lobby,
    /// The old mod menu's toggles.
    Mods,
    /// Skateboard, Faith Runner, web swing, portal gun, and the way out.
    Special,
    // A Zombies match has its own tabs, those of the Zombies app's menu.
    ZombiesMain,
    Round,
    Perks,
    Drops,
    Guns,
    Physics,
    World,
}

const ZOMBIES_TABS: [Page; 7] = [
    Page::ZombiesMain,
    Page::Round,
    Page::Perks,
    Page::Drops,
    Page::Guns,
    Page::Physics,
    Page::World,
];

/// What the Zombies guns' script names stand for; others show their own.
const ZOMBIES_GUNS: [(&str, &str); 52] = [
    ("ray_gun", "Ray Gun"),
    ("thundergun", "Thundergun"),
    ("tesla_gun", "Wunderwaffe DG-2"),
    ("freezegun", "Winter's Howl"),
    ("shrink_ray", "31-79 JGb215"),
    ("humangun", "V-R11"),
    ("sniper_explosive", "Scavenger"),
    ("microwavegundw", "Wave Gun"),
    ("zombie_cymbal_monkey", "Monkey Bombs"),
    ("zombie_black_hole_bomb", "Gersh Device"),
    ("zombie_nesting_dolls", "Matryoshka Dolls"),
    ("zombie_quantum_bomb", "QED"),
    ("crossbow_explosive", "Crossbow"),
    ("knife_ballistic", "Ballistic Knife"),
    ("m72_law", "M72 LAW"),
    ("china_lake", "China Lake"),
    ("hk21", "HK21"),
    ("rpk", "RPK"),
    ("galil", "Galil"),
    ("commando", "Commando"),
    ("famas", "FAMAS"),
    ("aug_acog", "AUG"),
    ("fnfal", "FN FAL"),
    ("g11_lps", "G11"),
    ("spectre", "Spectre"),
    ("m14", "M14"),
    ("m16", "M16"),
    ("ak74u", "AK-74u"),
    ("mp5k", "MP5K"),
    ("mp40", "MP40"),
    ("mpl", "MPL"),
    ("pm63", "PM63"),
    ("spas", "SPAS-12"),
    ("hs10", "HS-10"),
    ("ithaca", "Stakeout"),
    ("rottweil72", "Olympia"),
    ("dragunov", "Dragunov"),
    ("l96a1", "L96A1"),
    ("python", "Python"),
    ("cz75", "CZ75"),
    ("cz75dw", "CZ75 Dual Wield"),
    ("m1911", "M1911"),
    ("zombie_thompson", "Thompson"),
    ("zombie_kar98k", "Kar98k"),
    ("zombie_gewehr43", "Gewehr 43"),
    ("zombie_m1carbine", "M1A1 Carbine"),
    ("zombie_type99_rifle", "Arisaka"),
    ("zombie_type100_smg", "Type 100"),
    ("zombie_stg44", "STG-44"),
    ("zombie_shotgun", "Trench Gun"),
    ("zombie_doublebarrel", "Double Barrel"),
    ("zombie_bar", "BAR"),
];

fn gun_label(name: &str) -> String {
    let base = name.trim_end_matches("_zm").trim_end_matches("_mp");
    ZOMBIES_GUNS
        .iter()
        .find(|(gun, _)| *gun == base)
        .map_or_else(
            || base.trim_start_matches("zombie_").replace('_', " ").to_ascii_uppercase(),
            |(_, label)| (*label).to_owned(),
        )
}

/// The Zombies match the menu is open in.
#[derive(Clone, Debug, Default, PartialEq)]
struct ZombiesNow {
    one_shot: bool,
    ignored: bool,
    perks: u16,
    guns: Vec<String>,
    /// What this map sends besides zombies: (label, command).
    specials: Vec<(&'static str, &'static str)>,
}

impl ZombiesNow {
    fn read(world: &sim::SimWorld, local: sim::ClientId) -> Option<Self> {
        let z = world.zombies.as_ref()?;
        let (one_shot, ignored) = z.switches(local);
        let mut specials = match z.map.name.as_str() {
            "zombie_temple" => vec![
                ("Send A Napalm Zombie", "sandbox zombies special 0"),
                ("Send A Shrieker", "sandbox zombies special 1"),
            ],
            "zombie_moon" => vec![
                ("Send The Astronaut", "sandbox zombies special 2"),
                ("Send An Excavator", "sandbox zombies special 5"),
            ],
            "zombie_pentagon" => vec![("Thief Next Round", "sandbox zombies special 7")],
            "zombie_coast" => vec![("Send George Romero", "sandbox zombies special 3")],
            "zombie_cosmodrome" => vec![("Monkeys Next Round", "sandbox zombies special 4")],
            _ => Vec::new(),
        };
        specials.push(("The Map's Secret: Next Step", "sandbox zombies special 6"));
        Some(Self {
            one_shot,
            ignored,
            perks: z.view.players.iter().find(|p| p.id == local).map_or(0, |p| p.perks),
            guns: z.guns(),
            specials,
        })
    }
}

const TABS: [Page; 6] = [
    Page::Main,
    Page::Bots,
    Page::Weapons,
    Page::Lobby,
    Page::Mods,
    Page::Special,
];

/// Leaves every special weapon (`swing off` also ends Faith Runner).
pub(crate) const EXIT_SPECIAL: &str = "skate off; portalgun off; swing off";

/// The special weapons, with the line that takes each one out (leaving the
/// others first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Special {
    Skateboard,
    FaithRunner,
    WebSwing,
    PortalGun,
}

impl Special {
    fn label(self) -> &'static str {
        match self {
            Special::Skateboard => "Skateboard",
            Special::FaithRunner => "Faith Runner",
            Special::WebSwing => "Web Swing",
            Special::PortalGun => "Portal Gun",
        }
    }

    fn enter(self) -> &'static str {
        match self {
            Special::Skateboard => "portalgun off; swing off; skate on",
            Special::FaithRunner => "skate off; portalgun off; swing off; faith on",
            Special::WebSwing => "skate off; portalgun off; swing on",
            Special::PortalGun => "skate off; swing off; portalgun on",
        }
    }

    /// The one out now, if any.
    fn current(
        skate: Option<&frame::SkateMode>,
        faith: Option<&frame::FaithMode>,
        portal: Option<&frame::PortalMode>,
    ) -> Option<Self> {
        if skate.is_some_and(|s| s.active || s.entering) {
            Some(Special::Skateboard)
        } else if portal.is_some_and(|p| p.enabled) {
            Some(Special::PortalGun)
        } else if let Some(faith) = faith.filter(|f| f.enabled) {
            Some(if faith.webs { Special::WebSwing } else { Special::FaithRunner })
        } else {
            None
        }
    }
}

/// D-pad down toggles the last special weapon used: out of it when one is
/// out, back into it when none is. None of them uses the d-pad, and MW2's
/// slot there (killstreaks) has nothing to do meanwhile; the press is held
/// back from gameplay only when it does something.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pad_toggle_special(
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    console: Res<ConsoleState>,
    mut menu: ResMut<TrickshotMenu>,
    mut queue: ResMut<ConsoleQueue>,
    (skate, faith, portal): (
        Option<Res<frame::SkateMode>>,
        Option<Res<frame::FaithMode>>,
        Option<Res<frame::PortalMode>>,
    ),
) {
    let current = Special::current(skate.as_deref(), faith.as_deref(), portal.as_deref());
    if current.is_some() {
        menu.last_special = current;
    }
    if menu.open || console.open {
        return;
    }
    let Some(target) = current.or(menu.last_special) else {
        return;
    };
    let (held, pressed) = crate::mod_menu::pad_state(&native, &gamepads);
    if held & GAMEPAD_DPAD_DOWN != 0 {
        menu.swallow |= GAMEPAD_DPAD_DOWN;
    }
    if pressed & GAMEPAD_DPAD_DOWN != 0 {
        if current.is_some() {
            queue.push_line(EXIT_SPECIAL);
        } else {
            queue.push_line(target.enter());
        }
    }
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Main => "MAIN",
            Page::Bots => "BOTS",
            Page::Weapons => "WEAPONS",
            Page::Lobby => "LOBBY",
            Page::Mods => "MODS",
            Page::Special => "SPECIAL",
            Page::ZombiesMain => "MAIN",
            Page::Round => "ROUND",
            Page::Perks => "PERKS",
            Page::Drops => "DROPS",
            Page::Guns => "GUNS",
            Page::Physics => "PHYSICS",
            Page::World => "WORLD",
        }
    }
}

#[derive(Clone)]
enum Entry {
    /// A Zombies switch or command made for this match.
    Shown(String, String),
    /// Picks which of the saved-position slots Save and Load use.
    Slot,
    SavePos,
    LoadPos,
    Toggle(&'static str, Cheat, &'static str),
    FreezeBots,
    ThirdPerson,
    NoRecoil,
    /// Explosive bullets' reach, 1-5.
    EbStrength,
    Special(Special),
    Slider(&'static str, Physics),
    Run(&'static str, &'static str),
    Give(&'static str, &'static str),
    Close,
}

fn entries(page: Page, zombies: Option<&ZombiesNow>) -> Vec<Entry> {
    let none = ZombiesNow::default();
    let z = zombies.unwrap_or(&none);
    let switch = |label: &str, on: bool, command: &str| {
        Entry::Shown(format!("{label}  [{}]", if on { "ON" } else { "OFF" }), command.to_owned())
    };
    match page {
        Page::ZombiesMain => vec![
            Entry::Toggle("UFO", Cheat::Noclip, "noclip"),
            Entry::Toggle("God Mode", Cheat::God, "god"),
            Entry::Toggle("Infinite Ammo", Cheat::InfiniteAmmo, "infammo"),
            switch("One-Shot Kills", z.one_shot, "sandbox zombies oneshot"),
            switch("Zombies Ignore You", z.ignored, "sandbox zombies ignore"),
            Entry::Toggle("Rapid Fire", Cheat::RapidFire, "rapidfire"),
            Entry::Toggle("No Spread", Cheat::NoSpread, "nospread"),
            Entry::NoRecoil,
            Entry::ThirdPerson,
            Entry::Slot,
            Entry::SavePos,
            Entry::LoadPos,
            Entry::Close,
        ],
        Page::Round => [
            Entry::Run("+500 Points", "sandbox zombies points 500"),
            Entry::Run("+5,000 Points", "sandbox zombies points 5000"),
            Entry::Run("+50,000 Points", "sandbox zombies points 50000"),
            Entry::Run("Turn The Power On", "sandbox zombies power"),
            Entry::Run("Power On + Open Every Door", "sandbox zombies open"),
            Entry::Run("Kill All Zombies", "sandbox zombies kill"),
            Entry::Run("Next Round", "sandbox zombies round +1"),
            Entry::Run("Skip 5 Rounds", "sandbox zombies round +5"),
            Entry::Run("Skip 10 Rounds", "sandbox zombies round +10"),
            Entry::Run("Get Up (When Down)", "sandbox zombies revive"),
        ]
        .into_iter()
        .chain(z.specials.iter().map(|&(label, command)| Entry::Run(label, command)))
        .chain([Entry::Run("Restart The Map", "map_restart"), Entry::Close])
        .collect(),
        Page::Perks => std::iter::once(Entry::Run("Every Perk", "sandbox zombies perks"))
            .chain(sim::zombies_map::ZombiePerk::ALL.iter().enumerate().map(|(n, perk)| {
                switch(perk.title(), z.perks & perk.bit() != 0, &format!("sandbox zombies perk {n}"))
            }))
            .chain([Entry::Close])
            .collect(),
        Page::Drops => sim::PowerUp::ALL
            .iter()
            .enumerate()
            .map(|(n, drop)| Entry::Shown(drop.title().to_owned(), format!("sandbox zombies drop {n}")))
            .chain([Entry::Close])
            .collect(),
        Page::Guns => [
            Entry::Run("Pack-a-Punch This Gun", "sandbox zombies pack"),
            Entry::Run("Fill All Ammo", "sandbox zombies ammo"),
        ]
        .into_iter()
        .chain(z.guns.iter().enumerate().map(|(n, gun)| {
            Entry::Shown(gun_label(gun), format!("sandbox zombies gun {n}"))
        }))
        .chain([Entry::Close])
        .collect(),
        Page::Physics => vec![
            Entry::Slider("Gravity", Physics::Gravity),
            Entry::Slider("Jump Height", Physics::Jump),
            Entry::Slider("Move Speed", Physics::Speed),
            Entry::Run("Reset Physics", "physics_reset"),
            Entry::Run("Freeze The Game", "timescale 0"),
            Entry::Run("Slow Motion", "timescale 0.3"),
            Entry::Run("Normal Speed", "timescale 1"),
            Entry::Run("Double Speed", "timescale 2"),
            Entry::Close,
        ],
        Page::World => vec![
            Entry::Run("Every Setting (Panel)", "env open"),
            Entry::Run("Noon", "env time noon"),
            Entry::Run("Sunset", "env time dusk"),
            Entry::Run("Midnight", "env time midnight"),
            Entry::Run("Clear", "env weather clear"),
            Entry::Run("Rain", "env weather rain"),
            Entry::Run("Storm", "env weather storm"),
            Entry::Run("Snow", "env weather snow"),
            Entry::Run("Fog", "env weather fog"),
            Entry::Run("Back To The Map's Own", "env reset"),
            Entry::Close,
        ],
        // UFO first: N, Enter, N toggles it.
        Page::Main => vec![
            Entry::Toggle("UFO", Cheat::Noclip, "noclip"),
            Entry::Toggle("God Mode", Cheat::God, "god"),
            Entry::Toggle("Infinite Ammo", Cheat::InfiniteAmmo, "infammo"),
            Entry::Toggle("One-Shot Snipers", Cheat::OneShotSnipers, "oneshot"),
            Entry::Toggle("Explosive Bullets", Cheat::ExplosiveBullets, "eb"),
            Entry::EbStrength,
            Entry::Toggle("Aimbot", Cheat::Aimbot, "aimbot"),
            Entry::Slot,
            Entry::SavePos,
            Entry::LoadPos,
            Entry::Run("Give Last", "givelast"),
            Entry::Close,
        ],
        Page::Bots => vec![
            Entry::Run("Add 1 Bot", "bot add 1"),
            Entry::Run("Add 5 Bots", "bot add 5"),
            Entry::Run("Bots To Crosshair", "botcrosshair"),
            Entry::Run("Bots To Me", "bottome"),
            Entry::FreezeBots,
            Entry::Close,
        ],
        Page::Weapons => GUNS
            .iter()
            .map(|(weapon, label)| Entry::Give(label, weapon))
            .chain([Entry::Run("Drop Weapon", "dropweapon"), Entry::Close])
            .collect(),
        Page::Lobby => vec![
            Entry::Slider("Gravity", Physics::Gravity),
            Entry::Slider("Jump Height", Physics::Jump),
            Entry::Slider("Move Speed", Physics::Speed),
            Entry::Run("Reset Physics", "physics_reset"),
            Entry::ThirdPerson,
            Entry::Close,
        ],
        Page::Mods => vec![
            Entry::Toggle("Rapid Fire", Cheat::RapidFire, "rapidfire"),
            Entry::Toggle("No Spread", Cheat::NoSpread, "nospread"),
            Entry::NoRecoil,
            Entry::Run("Inspect Weapon", "inspect"),
            Entry::Run("Kill Myself", "kill"),
            Entry::Close,
        ],
        // Each one leaves the others first.
        Page::Special => vec![
            Entry::Run("Exit Special Weapon", EXIT_SPECIAL),
            Entry::Special(Special::Skateboard),
            Entry::Special(Special::FaithRunner),
            Entry::Special(Special::WebSwing),
            Entry::Special(Special::PortalGun),
            Entry::Close,
        ],
    }
}

#[derive(Resource, Default)]
pub(crate) struct TrickshotMenu {
    pub(crate) open: bool,
    page: Page,
    cursor: usize,
    /// First row shown of a tab longer than the panel.
    top: usize,
    /// Saved-position slot, 0-based.
    slot: usize,
    /// Gamepad bits held back from gameplay until released.
    pub(crate) swallow: u32,
    /// The special weapon used last, for D-pad down to bring back.
    last_special: Option<Special>,
    drawn: Option<DrawnState>,
}

#[derive(Clone, PartialEq)]
struct DrawnState {
    zombies: Option<ZombiesNow>,
    page: Page,
    cursor: usize,
    slot: usize,
    cheats: CheatFlags,
    physics: PhysicsTweaks,
    flags: [bool; 3],
}

/// Live state the menu reads to label and drive its rows.
struct MenuView {
    zombies: Option<ZombiesNow>,
    cheats: CheatFlags,
    physics: PhysicsTweaks,
    third_person: bool,
    freeze_bots: bool,
    no_recoil: bool,
}

impl MenuView {
    fn read(
        authority: Option<&net::AuthorityWorld>,
        local: sim::ClientId,
        settings: &frame::GameSettings,
        mod_menu: &ModMenu,
        extras: &frame::ViewExtras,
    ) -> Self {
        Self {
            zombies: authority.and_then(|world| ZombiesNow::read(&world.0, local)),
            no_recoil: extras.no_recoil,
            cheats: authority
                .and_then(|world| world.0.client_meta(local))
                .map(|meta| meta.cheats)
                .unwrap_or_default(),
            physics: authority.map(|world| world.0.physics()).unwrap_or_default(),
            third_person: settings.third_person,
            freeze_bots: mod_menu.freeze_bots,
        }
    }
}

#[derive(Component)]
pub(crate) struct TrickshotMenuPanel;

#[derive(Component)]
pub(crate) struct TrickshotMenuRow(usize);

pub(crate) fn spawn_trickshot_menu(commands: &mut Commands, font: Handle<Font>) {
    commands
        .spawn((
            TrickshotMenuPanel,
            UiLayer::Overlay,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: px(24),
                // High enough that the longest page and its hint line fit
                // in a 720-pixel-tall window.
                top: px(72),
                width: px(450),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(2),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.02, 0.06, 0.80)),
            GlobalZIndex(19_500),
        ))
        .with_children(|panel| {
            for row in 0..MAX_ROWS + 3 {
                panel.spawn((
                    TrickshotMenuRow(row),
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
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_trickshot_menu(
    keys: Res<ButtonInput<KeyCode>>,
    native: Res<NativeGamepadInput>,
    gamepads: Query<&Gamepad>,
    console: Res<ConsoleState>,
    pause_menu: Res<MenuEnabled>,
    screen: Option<Res<AppScreen>>,
    mut menu: ResMut<TrickshotMenu>,
    mut mod_menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    (authority, local, settings, spawn_menu, extras): (
        Option<Res<net::AuthorityWorld>>,
        Res<net::LocalPresentClient>,
        Res<frame::GameSettings>,
        Res<crate::sandbox_menu::SpawnMenu>,
        Res<frame::ViewExtras>,
    ),
) {
    let (held, pressed) = crate::mod_menu::pad_state(&native, &gamepads);
    menu.swallow &= held;

    let in_game = screen.is_some_and(|screen| matches!(*screen, AppScreen::InGame));
    if !in_game || console.open || pause_menu.0 || spawn_menu.open {
        menu.open = false;
        return;
    }
    // One overlay menu at a time: the mod menu opening this frame wins.
    if mod_menu.open && menu.open {
        menu.open = false;
    }

    let combo_bits = pressed & GAMEPAD_DPAD_UP;
    let combo = held & GAMEPAD_LEFT_TRIGGER != 0 && combo_bits != 0;
    if combo {
        menu.swallow |= combo_bits;
    }
    let was_open = menu.open;
    let mut actions = Vec::new();
    // N is a letter of the spawn menu's search while it is typed into.
    let n_key = keys.just_pressed(KeyCode::KeyN) && !spawn_menu.typing;
    if n_key || keys.just_pressed(KeyCode::F1) || keys.just_pressed(KeyCode::F2) || combo {
        actions.push(MenuAction::Toggle);
    } else if menu.open {
        let key = |code| keys.just_pressed(code);
        let pad = |bits| pressed & bits != 0;
        for (hit, action) in [
            (key(KeyCode::ArrowUp) || pad(GAMEPAD_DPAD_UP), MenuAction::Up),
            (key(KeyCode::ArrowDown) || pad(GAMEPAD_DPAD_DOWN), MenuAction::Down),
            (key(KeyCode::ArrowLeft) || pad(GAMEPAD_DPAD_LEFT), MenuAction::Left),
            (key(KeyCode::ArrowRight) || pad(GAMEPAD_DPAD_RIGHT), MenuAction::Right),
            (
                key(KeyCode::Enter) || key(KeyCode::NumpadEnter) || pad(GAMEPAD_SOUTH),
                MenuAction::Select,
            ),
            (key(KeyCode::Backspace) || pad(GAMEPAD_EAST), MenuAction::Back),
            (
                key(KeyCode::BracketLeft) || key(KeyCode::KeyQ) || pad(GAMEPAD_LEFT_SHOULDER),
                MenuAction::PrevTab,
            ),
            (
                key(KeyCode::BracketRight) || key(KeyCode::KeyE) || pad(GAMEPAD_RIGHT_SHOULDER),
                MenuAction::NextTab,
            ),
        ] {
            if hit {
                actions.push(action);
            }
        }
    }
    let view = MenuView::read(authority.as_deref(), local.0, &settings, &mod_menu, &extras);
    for action in actions {
        apply(&mut menu, &mut mod_menu, action, &mut queue, &view);
    }
    if menu.open {
        mod_menu.open = false;
    }
    if was_open || menu.open {
        menu.swallow |= held & MENU_BITS;
    }
}

fn apply(
    menu: &mut TrickshotMenu,
    mod_menu: &mut ModMenu,
    action: MenuAction,
    queue: &mut ConsoleQueue,
    view: &MenuView,
) {
    let tabs = tabs_of(view.zombies.is_some());
    if !tabs.contains(&menu.page) {
        (menu.page, menu.cursor, menu.top) = (tabs[0], 0, 0);
    }
    let rows = entries(menu.page, view.zombies.as_ref());
    menu.cursor = menu.cursor.min(rows.len() - 1);
    let row = rows[menu.cursor].clone();
    let switch_tab = |menu: &mut TrickshotMenu, delta: isize| {
        let index = tabs.iter().position(|tab| *tab == menu.page).unwrap_or(0) as isize;
        menu.page = tabs[(index + delta).rem_euclid(tabs.len() as isize) as usize];
        (menu.cursor, menu.top) = (0, 0);
    };
    match action {
        // Reopens where it was left: the tab and row last highlighted.
        MenuAction::Toggle => menu.open = !menu.open,
        _ if !menu.open => {}
        MenuAction::Up => menu.cursor = (menu.cursor + rows.len() - 1) % rows.len(),
        MenuAction::Down => menu.cursor = (menu.cursor + 1) % rows.len(),
        MenuAction::PrevTab => switch_tab(menu, -1),
        MenuAction::NextTab => switch_tab(menu, 1),
        MenuAction::Back => menu.open = false,
        MenuAction::Left | MenuAction::Right => {
            let step: isize = if matches!(action, MenuAction::Left) { -1 } else { 1 };
            match row {
                Entry::Slot => {
                    menu.slot =
                        (menu.slot as isize + step).rem_euclid(SAVE_SLOTS as isize) as usize;
                }
                Entry::EbStrength => {
                    let level = view.cheats.eb_level() as isize + step;
                    let level = level.clamp(1, sim::EB_STRENGTH_MAX as isize);
                    queue.push_line(&format!("eb_strength {level}"));
                }
                Entry::Slider(_, physics) => {
                    let (command, size, min, max) = physics.range();
                    let value =
                        (physics.value(view.physics) + size * step as f32).clamp(min, max);
                    queue.push_line(&format!("{command} {value}"));
                }
                _ => switch_tab(menu, step),
            }
        }
        MenuAction::Select => match row {
            Entry::Slot => menu.slot = (menu.slot + 1) % SAVE_SLOTS,
            Entry::SavePos => queue.push_line(&format!("savepos {}", menu.slot + 1)),
            Entry::LoadPos => queue.push_line(&format!("loadpos {}", menu.slot + 1)),
            Entry::Toggle(_, _, command) | Entry::Run(_, command) => queue.push_line(command),
            Entry::Shown(_, command) => queue.push_line(&command),
            Entry::Special(special) => {
                menu.last_special = Some(special);
                queue.push_line(special.enter());
            }
            Entry::FreezeBots => {
                mod_menu.freeze_bots = !mod_menu.freeze_bots;
                let state = if mod_menu.freeze_bots { "on" } else { "off" };
                queue.push_line(&format!("bot hold {state}"));
            }
            Entry::ThirdPerson => queue.push_line("thirdperson"),
            Entry::NoRecoil => queue.push_line("norecoil"),
            Entry::EbStrength => {
                let next = view.cheats.eb_level() % sim::EB_STRENGTH_MAX + 1;
                queue.push_line(&format!("eb_strength {next}"));
            }
            Entry::Slider(..) => {}
            Entry::Give(_, weapon) => queue.push_line(&format!("give {weapon}")),
            Entry::Close => menu.open = false,
        },
    }
    // Keep the highlighted row on the panel.
    menu.top = menu.top.min(menu.cursor).max((menu.cursor + 1).saturating_sub(MAX_ROWS));
}

fn tabs_of(zombies: bool) -> &'static [Page] {
    if zombies { &ZOMBIES_TABS } else { &TABS }
}

/// `trickmenu [toggle|up|down|left|right|select|back|prevtab|nexttab]` —
/// bindable, and drives the menu from scripts. Bare toggles.
pub(crate) fn route_trickshot_menu_command(
    mut events: MessageReader<crate::ConsoleCommand>,
    mut menu: ResMut<TrickshotMenu>,
    mut mod_menu: ResMut<ModMenu>,
    mut queue: ResMut<ConsoleQueue>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    settings: Res<frame::GameSettings>,
    extras: Res<frame::ViewExtras>,
) {
    for cmd in events.read() {
        if cmd.name != "trickmenu" {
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
                diag::warn!(Console, "trickmenu: unknown action `{other}`");
                continue;
            }
        };
        let view = MenuView::read(authority.as_deref(), local.0, &settings, &mod_menu, &extras);
        apply(&mut menu, &mut mod_menu, action, &mut queue, &view);
        if menu.open {
            mod_menu.open = false;
        }
    }
}

pub(crate) fn draw_trickshot_menu(
    mut menu: ResMut<TrickshotMenu>,
    mod_menu: Res<ModMenu>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<net::LocalPresentClient>,
    settings: Res<frame::GameSettings>,
    extras: Res<frame::ViewExtras>,
    mut panel: Query<&mut Visibility, With<TrickshotMenuPanel>>,
    mut rows: Query<(&TrickshotMenuRow, &mut Text, &mut TextColor)>,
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
    let view = MenuView::read(authority.as_deref(), local.0, &settings, &mod_menu, &extras);
    let state = DrawnState {
        zombies: view.zombies.clone(),
        page: menu.page,
        cursor: menu.cursor,
        slot: menu.slot,
        cheats: view.cheats,
        physics: view.physics,
        flags: [view.third_person, view.freeze_bots, view.no_recoil],
    };
    if menu.drawn.as_ref() == Some(&state) {
        return;
    }
    menu.drawn = Some(state);

    let all = entries(menu.page, view.zombies.as_ref());
    let end = (menu.top + MAX_ROWS).min(all.len());
    let list = &all[menu.top.min(end)..end];
    let more = [menu.top > 0, end < all.len()];
    let tabs = tabs_of(view.zombies.is_some())
        .iter()
        .map(|tab| {
            if *tab == menu.page {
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
            0 if view.zombies.is_some() => ("ZOMBIES MOD MENU".to_owned(), Color::srgb(0.95, 0.22, 0.18)),
            0 => ("TRICKSHOT MENU".to_owned(), Color::srgb(0.75, 0.55, 1.0)),
            1 => (tabs.clone(), Color::srgb(0.7, 0.72, 0.8)),
            index => {
                if let Some(entry) = list.get(index - 2) {
                    let selected = index - 2 + menu.top == menu.cursor;
                    let label = match entry.clone() {
                        Entry::Shown(label, _) => label,
                        Entry::Slot => format!("Position Slot  < {} >", menu.slot + 1),
                        Entry::SavePos => format!("Save Position {}", menu.slot + 1),
                        Entry::LoadPos => format!("Load Position {}", menu.slot + 1),
                        Entry::Toggle(label, cheat, _) => {
                            format!("{label}  [{}]", on_off(view.cheats.get(cheat)))
                        }
                        Entry::FreezeBots => {
                            format!("Freeze Bots  [{}]", on_off(view.freeze_bots))
                        }
                        Entry::ThirdPerson => {
                            format!("Third Person  [{}]", on_off(view.third_person))
                        }
                        Entry::NoRecoil => format!("No Recoil  [{}]", on_off(view.no_recoil)),
                        Entry::EbStrength => format!("EB Strength  < {} >", view.cheats.eb_level()),
                        Entry::Slider(label, physics) => {
                            format!("{label}  < {:.0} >", physics.value(view.physics))
                        }
                        Entry::Run(label, _) | Entry::Give(label, _) => label.to_owned(),
                        Entry::Special(special) => special.label().to_owned(),
                        Entry::Close => "Close".to_owned(),
                    };
                    let tint = if selected {
                        Color::srgb(0.85, 0.65, 1.0)
                    } else {
                        Color::srgb(0.92, 0.94, 0.96)
                    };
                    // More of the tab above or below the panel.
                    let edge = (index == 2 && more[0]) || (index == list.len() + 1 && more[1]);
                    let dots = if edge { "   ..." } else { "" };
                    (format!("{} {label}{dots}", if selected { ">" } else { " " }), tint)
                } else if index == list.len() + 2 {
                    (
                        "Arrows move   Enter pick   Q/E tab   N close".to_owned(),
                        Color::srgb(0.6, 0.62, 0.7),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_fits_and_ends_with_close() {
        for page in TABS {
            let rows = entries(page, None);
            assert!(rows.len() <= MAX_ROWS, "{page:?} has {} rows", rows.len());
            assert!(matches!(rows.last(), Some(Entry::Close)), "{page:?}");
        }
    }

    #[test]
    fn ufo_is_first_so_n_enter_n_toggles_it() {
        assert!(matches!(
            entries(Page::Main, None).first(),
            Some(Entry::Toggle(_, Cheat::Noclip, _))
        ));
    }

    #[test]
    fn reopens_on_the_row_it_was_left_on() {
        let mut menu = TrickshotMenu {
            open: true,
            ..Default::default()
        };
        let mut mod_menu = ModMenu::default();
        let mut queue = ConsoleQueue::default();
        let view = MenuView {
            zombies: None,
            cheats: CheatFlags::default(),
            physics: PhysicsTweaks::default(),
            third_person: false,
            freeze_bots: false,
            no_recoil: false,
        };
        for action in [MenuAction::NextTab, MenuAction::Down, MenuAction::Down] {
            apply(&mut menu, &mut mod_menu, action, &mut queue, &view);
        }
        apply(&mut menu, &mut mod_menu, MenuAction::Toggle, &mut queue, &view);
        assert!(!menu.open);
        apply(&mut menu, &mut mod_menu, MenuAction::Toggle, &mut queue, &view);
        assert!(menu.open);
        assert_eq!((menu.page, menu.cursor), (Page::Bots, 2));
    }

    #[test]
    fn slot_wraps_both_ways() {
        let slot_row = entries(Page::Main, None)
            .iter()
            .position(|entry| matches!(entry, Entry::Slot))
            .expect("MAIN has the slot row");
        let mut menu = TrickshotMenu {
            open: true,
            cursor: slot_row,
            ..Default::default()
        };
        let mut mod_menu = ModMenu::default();
        let mut queue = ConsoleQueue::default();
        let view = MenuView {
            zombies: None,
            cheats: CheatFlags::default(),
            physics: PhysicsTweaks::default(),
            third_person: false,
            freeze_bots: false,
            no_recoil: false,
        };
        apply(&mut menu, &mut mod_menu, MenuAction::Left, &mut queue, &view);
        assert_eq!(menu.slot, SAVE_SLOTS - 1);
        apply(&mut menu, &mut mod_menu, MenuAction::Right, &mut queue, &view);
        assert_eq!(menu.slot, 0);
    }
}

use bevy::prelude::Resource;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayResolution {
    pub width: u32,
    pub height: u32,
}

impl DisplayResolution {
    pub const HD: Self = Self {
        width: 1280,
        height: 720,
    };

    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl core::fmt::Display for DisplayResolution {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

/// How early static and animated models step down to their lower-detail
/// meshes. Scales the camera distance the LOD selection sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelDetail {
    Low,
    Medium,
    #[default]
    High,
}

impl ModelDetail {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    /// `None` leaves the retail LOD distances untouched.
    pub fn lod_distance_scale(self) -> Option<f32> {
        match self {
            Self::Low => Some(2.5),
            Self::Medium => Some(1.5),
            Self::High => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|detail| detail.as_str() == value)
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        Self::ALL[(self as usize + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Hit-marker sound choices: (label, alias). `None` is silent; the first is
/// the retail alert.
pub const HIT_SOUNDS: [(&str, Option<&str>); 4] = [
    ("Retail", Some("MP_hit_alert")),
    ("Off", None),
    ("Tick", Some("ui_mp_timer_countdown")),
    ("Type", Some("ui_pulse_text_type")),
];

/// Sounds played when the local player gets a kill.
pub const KILL_SOUNDS: [(&str, Option<&str>); 5] = [
    ("Off", None),
    ("Card Slide", Some("mp_card_slide")),
    ("Tick", Some("ui_mp_timer_countdown")),
    ("Type", Some("ui_pulse_text_type")),
    ("Bomb Plant", Some("mp_bomb_plant")),
];

/// One HUD button-prompt style: the menu label, the console's folder in the
/// Kenney "Input Prompts" pack, icon files for [use/reload, d-pad up, down,
/// left, right], and the text drawn when the icons are not installed.
pub struct ControllerPrompts {
    pub label: &'static str,
    pub folder: &'static str,
    pub icons: [&'static str; 6],
    pub text: [&'static str; 6],
}

/// Characters HUD text uses for [use/reload, d-pad up, down, left, right,
/// jump]
/// while a controller is in hand; the HUD draws the button icon in their
/// place.
pub const PROMPT_GLYPHS: [char; 6] =
    ['\u{E000}', '\u{E001}', '\u{E002}', '\u{E003}', '\u{E004}', '\u{E005}'];

/// The controller buttons past [`PROMPT_GLYPHS`], in the order their glyphs
/// follow it: bumpers, triggers, the other two face buttons, stick presses.
pub const MORE_PROMPT_GLYPHS: [char; 8] = [
    '\u{E006}', '\u{E007}', '\u{E008}', '\u{E009}', '\u{E00A}', '\u{E00B}', '\u{E00C}', '\u{E00D}',
];

/// Icon files and names for [`MORE_PROMPT_GLYPHS`]: right and left bumper,
/// right and left trigger, B, Y, right and left stick press.
pub struct MorePrompts {
    pub icons: [&'static str; 8],
    pub text: [&'static str; 8],
}

pub const XBOX_MORE_PROMPTS: MorePrompts = MorePrompts {
    icons: [
        "xbox_rb.png",
        "xbox_lb.png",
        "xbox_rt.png",
        "xbox_lt.png",
        "xbox_button_color_b.png",
        "xbox_button_color_y.png",
        "xbox_stick_r_press.png",
        "xbox_stick_l_press.png",
    ],
    text: ["RB", "LB", "RT", "LT", "B", "Y", "RS", "LS"],
};

pub const PLAYSTATION_MORE_PROMPTS: MorePrompts = MorePrompts {
    icons: [
        "playstation_trigger_r1.png",
        "playstation_trigger_l1.png",
        "playstation_trigger_r2.png",
        "playstation_trigger_l2.png",
        "playstation_button_color_circle.png",
        "playstation_button_color_triangle.png",
        "playstation_stick_r_press.png",
        "playstation_stick_l_press.png",
    ],
    text: ["R1", "L1", "R2", "L2", "CIRCLE", "TRIANGLE", "R3", "L3"],
};

/// HUD prompt styles per console. The first two are the platforms MW2
/// shipped on; the rest never got the game.
pub const CONTROLLER_PROMPTS: [ControllerPrompts; 11] = [
    ControllerPrompts {
        label: "Xbox 360",
        folder: "Xbox Series",
        icons: [
            "xbox_button_color_x.png",
            "xbox_dpad_round_up.png",
            "xbox_dpad_round_down.png",
            "xbox_dpad_round_left.png",
            "xbox_dpad_round_right.png",
            "xbox_button_color_a.png",
        ],
        text: ["X", "UP", "DOWN", "LEFT", "RIGHT", "A"],
    },
    ControllerPrompts {
        label: "PS3",
        folder: "PlayStation Series",
        icons: [
            "playstation_button_color_square.png",
            "playstation_dpad_up.png",
            "playstation_dpad_down.png",
            "playstation_dpad_left.png",
            "playstation_dpad_right.png",
            "playstation_button_color_cross.png",
        ],
        text: ["SQUARE", "UP", "DOWN", "LEFT", "RIGHT", "CROSS"],
    },
    ControllerPrompts {
        label: "Xbox Series",
        folder: "Xbox Series",
        icons: [
            "xbox_button_x.png",
            "xbox_dpad_up.png",
            "xbox_dpad_down.png",
            "xbox_dpad_left.png",
            "xbox_dpad_right.png",
            "xbox_button_a.png",
        ],
        text: ["X", "UP", "DOWN", "LEFT", "RIGHT", "A"],
    },
    ControllerPrompts {
        label: "PS5",
        folder: "PlayStation Series",
        icons: [
            "playstation_button_square.png",
            "playstation_dpad_up.png",
            "playstation_dpad_down.png",
            "playstation_dpad_left.png",
            "playstation_dpad_right.png",
            "playstation_button_cross.png",
        ],
        text: ["SQUARE", "UP", "DOWN", "LEFT", "RIGHT", "CROSS"],
    },
    ControllerPrompts {
        label: "Switch",
        folder: "Nintendo Switch",
        icons: [
            "switch_button_y.png",
            "switch_dpad_up.png",
            "switch_dpad_down.png",
            "switch_dpad_left.png",
            "switch_dpad_right.png",
            "switch_button_b.png",
        ],
        text: ["Y", "UP", "DOWN", "LEFT", "RIGHT", "B"],
    },
    ControllerPrompts {
        label: "GameCube",
        folder: "Nintendo Gamecube",
        icons: [
            "gamecube_button_b.png",
            "gamecube_dpad_up.png",
            "gamecube_dpad_down.png",
            "gamecube_dpad_left.png",
            "gamecube_dpad_right.png",
            "gamecube_button_a.png",
        ],
        text: ["B", "UP", "DOWN", "LEFT", "RIGHT", "A"],
    },
    ControllerPrompts {
        label: "Wii",
        folder: "Nintendo Wii",
        icons: [
            "wii_button_y.png",
            "wii_dpad_up.png",
            "wii_dpad_down.png",
            "wii_dpad_left.png",
            "wii_dpad_right.png",
            "wii_button_b.png",
        ],
        text: ["Y", "UP", "DOWN", "LEFT", "RIGHT", "B"],
    },
    ControllerPrompts {
        label: "Steam Deck",
        folder: "Steam Deck",
        icons: [
            "steamdeck_button_x.png",
            "steamdeck_dpad_up.png",
            "steamdeck_dpad_down.png",
            "steamdeck_dpad_left.png",
            "steamdeck_dpad_right.png",
            "steamdeck_button_a.png",
        ],
        text: ["X", "UP", "DOWN", "LEFT", "RIGHT", "A"],
    },
    ControllerPrompts {
        label: "Switch 2",
        folder: "Nintendo Switch 2",
        icons: [
            "switch_button_y.png",
            "switch_dpad_up.png",
            "switch_dpad_down.png",
            "switch_dpad_left.png",
            "switch_dpad_right.png",
            "switch_button_b.png",
        ],
        text: ["Y", "UP", "DOWN", "LEFT", "RIGHT", "B"],
    },
    ControllerPrompts {
        label: "Wii U",
        folder: "Nintendo WiiU",
        icons: [
            "wiiu_button_y.png",
            "wiiu_dpad_up.png",
            "wiiu_dpad_down.png",
            "wiiu_dpad_left.png",
            "wiiu_dpad_right.png",
            "wiiu_button_b.png",
        ],
        text: ["Y", "UP", "DOWN", "LEFT", "RIGHT", "B"],
    },
    ControllerPrompts {
        label: "Steam Controller",
        folder: "Steam Controller",
        icons: [
            "steam_button_x.png",
            "steam_dpad_up.png",
            "steam_dpad_down.png",
            "steam_dpad_left.png",
            "steam_dpad_right.png",
            "steam_button_a.png",
        ],
        text: ["X", "UP", "DOWN", "LEFT", "RIGHT", "A"],
    },
];

pub const CROSSHAIR_STYLES: [&str; 7] = [
    "Retail",
    "Cross",
    "Dot",
    "Cross + Dot",
    "Circle",
    "T-Shape",
    "Circle + Dot",
];

pub const CROSSHAIR_COLORS: [(&str, [f32; 3]); 7] = [
    ("White", [1.0, 1.0, 1.0]),
    ("Green", [0.25, 1.0, 0.3]),
    ("Red", [1.0, 0.22, 0.22]),
    ("Cyan", [0.25, 0.9, 1.0]),
    ("Yellow", [1.0, 0.9, 0.2]),
    ("Magenta", [1.0, 0.3, 1.0]),
    ("Orange", [1.0, 0.55, 0.1]),
];

/// Colours a player can give each HUD element in `HUD_COLOR_SLOTS`; `None`
/// keeps MW2's own colour for that element.
pub const HUD_COLORS: [(&str, Option<[f32; 3]>); 12] = [
    ("Sky Blue", Some([0.55, 0.8, 1.0])),
    ("Deep Blue", Some([0.3, 0.55, 1.0])),
    ("Ice", Some([0.8, 0.93, 1.0])),
    ("Cyan", Some([0.3, 0.95, 1.0])),
    ("Teal", Some([0.3, 0.85, 0.72])),
    ("Green", Some([0.5, 1.0, 0.5])),
    ("White", Some([1.0, 1.0, 1.0])),
    ("Orange", Some([1.0, 0.6, 0.2])),
    ("Red", Some([1.0, 0.42, 0.42])),
    ("Purple", Some([0.75, 0.55, 1.0])),
    ("Pink", Some([1.0, 0.55, 0.8])),
    ("MW2", None),
];

/// HUD elements with their own colour, in `GameSettings::hud_colors` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudColorSlot {
    /// Point pop-ups and big damage numbers.
    Popups,
    /// The score bar's game mode and tie, and the perk names.
    Labels,
    /// Your own row on the scoreboard.
    Scoreboard,
    /// The arrow beside a console d-pad's item.
    Arrows,
}

/// Each slot's menu label and help, in `GameSettings::hud_colors` order.
pub const HUD_COLOR_SLOTS: [(HudColorSlot, &str, &str); 4] = [
    (
        HudColorSlot::Popups,
        "Point Pop-ups",
        "Colour of the points you score and of big damage numbers.",
    ),
    (
        HudColorSlot::Labels,
        "HUD Labels",
        "Colour of the game mode and tie on the score bar, and of your perk names.",
    ),
    (
        HudColorSlot::Scoreboard,
        "Your Score Row",
        "Colour of your own name on the scoreboard.",
    ),
    (
        HudColorSlot::Arrows,
        "D-pad Arrows",
        "Colour of the arrow pointing at a d-pad item while the HUD shows controller buttons.",
    ),
];

/// Killfeed name colours, in `GameSettings::killfeed_colors` order, as
/// (menu label, help). Each is an index into `HUD_COLORS`, whose "MW2" keeps
/// the killfeed's own colour: white in free-for-all, MW2's green and red
/// for your team and the enemy's.
pub const KILLFEED_COLOR_SLOTS: [(&str, &str); 4] = [
    ("Killfeed: You (FFA)", "Colour of your own name in the kill feed in free-for-all modes."),
    ("Killfeed: Others (FFA)", "Colour of other players' names in the kill feed in free-for-all modes."),
    ("Killfeed: Friendly", "Colour of your team's names in the kill feed in team modes."),
    ("Killfeed: Enemy", "Colour of the enemy team's names in the kill feed in team modes."),
];

/// A custom crosshair drawn instead of the weapon's retail reticle.
/// `style` 0 keeps the retail reticle. Lengths are in virtual 640x480 pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crosshair {
    pub style: u8,
    pub color: u8,
    pub size: f32,
    pub thickness: f32,
    pub gap: f32,
    pub outline: bool,
    /// Widen the gap with the weapon's spread, like the retail reticle.
    pub dynamic: bool,
}

impl Default for Crosshair {
    fn default() -> Self {
        CROSSHAIR_PRESETS[0].1
    }
}

impl Crosshair {
    /// Counter-Strike mode's crosshair (a green cross with an outline).
    pub const COUNTER_STRIKE: Self = crosshair(1, 1, 5.0, 1.0, 2.0, true, true);
    pub const SIZE_MAX: f32 = 20.0;
    pub const THICKNESS_MAX: f32 = 6.0;
    pub const GAP_MAX: f32 = 20.0;

    pub fn is_retail(self) -> bool {
        self.style == 0
    }

    pub fn rgb(self) -> [f32; 3] {
        CROSSHAIR_COLORS[usize::from(self.color).min(CROSSHAIR_COLORS.len() - 1)].1
    }

    /// The crosshair as axis-aligned rectangles `[x, y, w, h]` relative to
    /// the screen centre, outlines first (`true`). `spread` widens the gap.
    pub fn rects(self, spread: f32) -> Vec<([f32; 4], bool)> {
        let (s, t) = (self.size, self.thickness);
        let g = self.gap + if self.dynamic { spread } else { 0.0 };
        let mut fill: Vec<[f32; 4]> = Vec::new();
        let bars = |fill: &mut Vec<[f32; 4]>, top: bool| {
            if top {
                fill.push([-t * 0.5, -(g + s), t, s]);
            }
            fill.push([-t * 0.5, g, t, s]);
            fill.push([-(g + s), -t * 0.5, s, t]);
            fill.push([g, -t * 0.5, s, t]);
        };
        let ring = |fill: &mut Vec<[f32; 4]>| {
            let radius = g + s * 0.5;
            for step in 0..24 {
                let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                let (x, y) = (angle.cos() * radius, angle.sin() * radius);
                fill.push([x - t * 0.5, y - t * 0.5, t, t]);
            }
        };
        let dot = |fill: &mut Vec<[f32; 4]>, d: f32| fill.push([-d * 0.5, -d * 0.5, d, d]);
        match self.style {
            1 => bars(&mut fill, true),
            2 => dot(&mut fill, s),
            3 => {
                bars(&mut fill, true);
                dot(&mut fill, t);
            }
            4 => ring(&mut fill),
            5 => bars(&mut fill, false),
            6 => {
                ring(&mut fill);
                dot(&mut fill, t.max(1.5));
            }
            _ => {}
        }
        let mut rects = Vec::with_capacity(fill.len() * 2);
        if self.outline {
            rects.extend(
                fill.iter()
                    .map(|[x, y, w, h]| ([x - 0.75, y - 0.75, w + 1.5, h + 1.5], true)),
            );
        }
        rects.extend(fill.into_iter().map(|rect| (rect, false)));
        rects
    }

    fn sanitize(&mut self) {
        if usize::from(self.style) >= CROSSHAIR_STYLES.len() {
            self.style = 0;
        }
        if usize::from(self.color) >= CROSSHAIR_COLORS.len() {
            self.color = 0;
        }
        let clamp = |value: f32, min: f32, max: f32, fallback: f32| {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        };
        self.size = clamp(self.size, 1.0, Self::SIZE_MAX, 6.0);
        self.thickness = clamp(self.thickness, 0.5, Self::THICKNESS_MAX, 1.5);
        self.gap = clamp(self.gap, 0.0, Self::GAP_MAX, 3.0);
    }
}

const fn crosshair(
    style: u8,
    color: u8,
    size: f32,
    thickness: f32,
    gap: f32,
    outline: bool,
    dynamic: bool,
) -> Crosshair {
    Crosshair {
        style,
        color,
        size,
        thickness,
        gap,
        outline,
        dynamic,
    }
}

pub const CROSSHAIR_PRESETS: [(&str, Crosshair); 7] = [
    ("Retail", crosshair(0, 0, 6.0, 1.5, 3.0, false, true)),
    ("Classic", crosshair(1, 0, 6.0, 1.5, 3.0, true, true)),
    ("Pro Green", crosshair(3, 1, 5.0, 1.0, 2.5, true, false)),
    ("Red Dot", crosshair(2, 2, 3.0, 3.0, 0.0, true, false)),
    ("Circle", crosshair(6, 3, 6.0, 1.0, 6.0, true, false)),
    ("T-Shape", crosshair(5, 4, 7.0, 1.5, 3.0, true, true)),
    ("Tiny Dot", crosshair(2, 0, 1.5, 1.5, 0.0, true, false)),
];

/// MW2's controller button layouts.
pub const PAD_BUTTON_LAYOUTS: [&str; 5] = [
    "Default",
    "Tactical",
    "Lefty",
    "Bumper Jumper",
    "Bumper Jumper Tactical",
];

/// Which stick moves and which looks.
pub const PAD_STICK_LAYOUTS: [&str; 4] = ["Default", "Southpaw", "Legacy", "Legacy Southpaw"];

pub const PAD_CURVES: [&str; 3] = ["Standard", "Linear", "Dynamic"];

/// The console's 1-10 look sensitivity steps, as the `pad_sensitivity`
/// multiplier each one sets. Values from IW4x's gamepad options menu
/// (`ui_mp/pc_options_gamepad.menu`, SENSITIVITY_1..10); step 2 is the
/// default of 1.0.
pub const PAD_SENSITIVITY_PRESETS: [(&str, f32); 10] = [
    ("1 (Low)", 0.6),
    ("2 (Medium)", 1.0),
    ("3", 1.4),
    ("4 (High)", 1.8),
    ("5", 2.0),
    ("6", 2.2),
    ("7 (Very High)", 2.6),
    ("8", 3.0),
    ("9", 3.5),
    ("10 (Insane)", 4.0),
];

/// The console step `sensitivity` sits on, if it is one of them.
pub fn pad_sensitivity_preset(sensitivity: f32) -> Option<usize> {
    PAD_SENSITIVITY_PRESETS
        .iter()
        .position(|(_, value)| (value - sensitivity).abs() < 0.001)
}

pub const PAD_AIM_ASSIST: [&str; 3] = ["Off", "Slowdown and Lock-on", "Full"];

/// How hard aim assist holds on: the slowdown, the lock-on's follow and the
/// sight's pull all scale by `PAD_AIM_ASSIST_STRENGTH_SCALE`. Normal is a
/// little weaker than the original pull, which is now High.
pub const PAD_AIM_ASSIST_STRENGTH: [&str; 4] = ["Off", "Low", "Normal", "High"];
pub const PAD_AIM_ASSIST_STRENGTH_SCALE: [f32; 4] = [0.0, 0.45, 0.75, 1.0];

/// HUD styles: Auto follows the device in hand, PC always shows keys, and the
/// console styles show that console's buttons in its title-safe layout.
pub const HUD_STYLES: [&str; 4] = ["Auto", "PC", "Xbox 360", "PS3"];

/// The ammo and points of Zombies, as (label, name in the settings file).
pub const ZOMBIES_HUDS: [(&str, &str); 8] = [
    ("Map's Own", "map"),
    ("jmod", "jmod"),
    ("World at War", "waw"),
    ("Black Ops", "t5"),
    ("Black Ops 2", "bo2"),
    ("Mob of the Dead", "prison"),
    ("Buried", "buried"),
    ("Origins", "tomb"),
];

/// Menu background looks, as (label, colour the smoke is tinted with).
/// Index 0 is the game's own look; Future Warfare (NX1) also draws NX1's
/// menu art over its tint once that art has loaded.
pub const MENU_THEMES: [(&str, [f32; 3]); 7] = [
    ("Modern Warfare 2", [1.0, 1.0, 1.0]),
    ("Future Warfare", [0.55, 0.75, 1.15]),
    ("Modern Warfare 3", [0.7, 1.05, 0.7]),
    ("Call of Duty 4", [1.1, 0.95, 0.7]),
    ("World at War", [1.15, 0.75, 0.6]),
    ("Black Ops", [1.15, 0.85, 0.55]),
    ("Black Ops II", [0.6, 1.0, 1.05]),
];
/// `MENU_THEMES` index of Future Warfare, whose own art is drawn.
pub const MENU_THEME_NX1: u8 = 1;

/// How far in from the screen edges the console HUD styles anchor the HUD:
/// the title-safe area the console HUD keeps to.
pub const CONSOLE_HUD_SAFE_AREA: f32 = 0.85;

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct GameSettings {
    pub resolution: DisplayResolution,
    pub fullscreen: bool,
    pub vsync: bool,
    pub render_scale: f32,
    pub shadows: bool,
    pub depth_of_field: bool,
    pub glow: bool,
    pub dynamic_lights: bool,
    pub model_detail: ModelDetail,
    pub fov: f32,
    pub master_volume: f32,
    pub sensitivity: f32,
    pub invert_mouse: bool,
    /// Read the mouse through GameController on macOS (unaccelerated, and
    /// not delayed by event-tap utilities).
    pub raw_mouse: bool,
    /// Hold the aim bind to aim down sights (release to stop); false keeps
    /// the retail press-to-toggle behaviour.
    pub ads_hold: bool,
    pub third_person: bool,
    /// Horizontal FOV the weapon viewmodel is drawn with; 0 matches the world.
    pub viewmodel_fov: f32,
    /// `cg_gun_x/y/z`: viewmodel offset (forward, right, up), faded out while
    /// aiming down sights so the sights stay true.
    pub gun_offset: [f32; 3],
    pub hit_markers: bool,
    /// Index into `HIT_SOUNDS`.
    pub hit_sound: u8,
    /// Index into `KILL_SOUNDS`.
    pub kill_sound: u8,
    pub damage_numbers: bool,
    pub crosshair: Crosshair,
    /// Size of the in-game HUD around its anchors (0.5-1.5).
    pub hud_scale: f32,
    pub show_minimap: bool,
    pub show_killfeed: bool,
    /// CoD Online's menus in Chinese (its original language) instead of
    /// English.
    pub codol_chinese: bool,
    /// Index into `ZOMBIES_HUDS`.
    pub zombies_hud: u8,
    /// The Zombies HUD's corner in every other mode too.
    pub zombies_hud_everywhere: bool,
    /// Index into `CONTROLLER_PROMPTS`: which console's button names the HUD
    /// shows while you play with a controller.
    pub controller_prompts: u8,
    /// Index into `HUD_STYLES`.
    pub hud_style: u8,
    /// Index into `MENU_THEMES`.
    pub menu_theme: u8,
    /// Index into `HUD_COLORS` for each of `HUD_COLOR_SLOTS`.
    pub hud_colors: [u8; 4],
    /// Index into `HUD_COLORS` for each of `KILLFEED_COLOR_SLOTS`.
    pub killfeed_colors: [u8; 4],
    /// Index into `PAD_BUTTON_LAYOUTS`.
    pub pad_layout: u8,
    /// Index into `PAD_STICK_LAYOUTS`.
    pub pad_stick_layout: u8,
    /// Look stick turn speed, 1.0 the stock rate.
    pub pad_sensitivity: f32,
    /// Look stick speed down the sight, against `pad_sensitivity`.
    pub pad_ads_sensitivity: f32,
    pub pad_invert: bool,
    /// Index into `PAD_CURVES`: how stick deflection maps to turn speed.
    pub pad_curve: u8,
    /// Let the turn build up to the stick's rate instead of jumping to it.
    pub pad_acceleration: bool,
    /// Index into `PAD_AIM_ASSIST`.
    pub pad_aim_assist: u8,
    /// Index into `PAD_AIM_ASSIST_STRENGTH`.
    pub pad_aim_strength: u8,
    pub pad_vibration: bool,
    pub pad_deadzone_left: f32,
    pub pad_deadzone_right: f32,
    /// Menu font file (TTF/OTF); empty keeps the retail font.
    pub ui_font: String,
    /// Index into `UI_FONT_SIZES`: how big menu text in a picked font is.
    pub ui_font_size: u8,
    /// In-game HUD font file; empty keeps the retail font.
    pub font_hud: String,
    /// Scoreboard / score pop-up fonts; empty follows the HUD font.
    pub font_scoreboard: String,
    pub font_popups: String,
    pub player_name: String,
    /// Game Setup's "Bot Models": true (Custom) dresses bots in random
    /// Appearance outfits instead of the map's soldiers.
    pub bot_models: bool,
    /// Game Setup's bot model pool: bit `n` allows `outfits::BOT_POOL_GAMES[n]`
    /// (0x3f is every game).
    pub bot_model_games: u8,
    /// Index into `outfits::BOT_POOL_FACTIONS` (0 is any faction).
    pub bot_model_faction: u8,
    /// Index into `outfits::BOT_POOL_KINDS` (0 is any type).
    pub bot_model_kind: u8,
    /// A bot team pack: 0 none, else one past its `outfits::BOT_PACKS` index.
    pub bot_model_pack: u8,

    pub revision: u64,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            resolution: DisplayResolution::HD,
            fullscreen: false,
            vsync: true,
            render_scale: 1.0,
            shadows: true,
            depth_of_field: true,
            glow: true,
            dynamic_lights: true,
            model_detail: ModelDetail::High,
            fov: Self::FOV_DEFAULT,
            master_volume: 1.0,
            sensitivity: 5.0,
            invert_mouse: false,
            raw_mouse: true,
            ads_hold: true,
            third_person: false,
            viewmodel_fov: 0.0,
            gun_offset: [0.0; 3],
            hit_markers: true,
            hit_sound: 0,
            kill_sound: 0,
            damage_numbers: false,
            crosshair: Crosshair::default(),
            hud_scale: 1.0,
            show_minimap: true,
            show_killfeed: true,
            codol_chinese: false,
            zombies_hud: 0,
            zombies_hud_everywhere: false,
            controller_prompts: 0,
            hud_style: 0,
            menu_theme: 0,
            // Future Warfare's HUD is Ice pop-ups and Sky Blue; jmod keeps MW2's own
            // colours (the last entry of `HUD_COLORS`).
            hud_colors: if diag::edition::is_future_warfare() {
                [2, 0, 0, 0]
            } else {
                [(HUD_COLORS.len() - 1) as u8; 4]
            },
            killfeed_colors: [(HUD_COLORS.len() - 1) as u8; 4],
            pad_layout: 0,
            pad_stick_layout: 0,
            pad_sensitivity: 1.0,
            pad_ads_sensitivity: 1.0,
            pad_invert: false,
            pad_curve: 0,
            pad_acceleration: true,
            pad_aim_assist: 2,
            pad_aim_strength: 2,
            pad_vibration: true,
            pad_deadzone_left: Self::PAD_DEADZONE_LEFT_DEFAULT,
            pad_deadzone_right: Self::PAD_DEADZONE_RIGHT_DEFAULT,
            ui_font: String::new(),
            ui_font_size: UI_FONT_SIZE_DEFAULT,
            font_hud: if diag::edition::is_future_warfare() {
                "cod:nx1:fonts/normalfont".to_owned()
            } else {
                String::new()
            },
            font_scoreboard: String::new(),
            font_popups: String::new(),
            player_name: "Player".to_owned(),
            bot_models: false,
            bot_model_games: 0x3f,
            bot_model_faction: 0,
            bot_model_kind: 0,
            bot_model_pack: 0,
            revision: 0,
        }
    }
}

impl GameSettings {
    pub const FOV_DEFAULT: f32 = 65.0;
    pub const FOV_MIN: f32 = 65.0;
    pub const FOV_MAX: f32 = 120.0;
    pub const RENDER_SCALE_MIN: f32 = 0.4;
    pub const RENDER_SCALE_MAX: f32 = 1.0;
    pub const VIEWMODEL_FOV_MIN: f32 = 50.0;
    pub const VIEWMODEL_FOV_MAX: f32 = 120.0;
    pub const GUN_OFFSET_MAX: f32 = 10.0;
    pub const HUD_SCALE_MIN: f32 = 0.5;
    pub const HUD_SCALE_MAX: f32 = 1.5;
    pub const PAD_SENSITIVITY_MIN: f32 = 0.1;
    pub const PAD_SENSITIVITY_MAX: f32 = 5.0;
    pub const PAD_ADS_SENSITIVITY_MIN: f32 = 0.5;
    pub const PAD_ADS_SENSITIVITY_MAX: f32 = 1.5;
    pub const PAD_DEADZONE_MAX: f32 = 0.4;
    pub const PAD_DEADZONE_LEFT_DEFAULT: f32 = 0.16;
    pub const PAD_DEADZONE_RIGHT_DEFAULT: f32 = 0.12;

    pub fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn sanitize(&mut self) {
        self.resolution.width = self.resolution.width.clamp(640, 7680);
        self.resolution.height = self.resolution.height.clamp(480, 4320);
        self.fov = if self.fov.is_finite() {
            self.fov.clamp(Self::FOV_MIN, Self::FOV_MAX)
        } else {
            Self::FOV_DEFAULT
        };
        self.render_scale = if self.render_scale.is_finite() {
            self.render_scale
                .clamp(Self::RENDER_SCALE_MIN, Self::RENDER_SCALE_MAX)
        } else {
            1.0
        };
        self.viewmodel_fov = if self.viewmodel_fov.is_finite() && self.viewmodel_fov >= 1.0 {
            self.viewmodel_fov
                .clamp(Self::VIEWMODEL_FOV_MIN, Self::VIEWMODEL_FOV_MAX)
        } else {
            0.0
        };
        for axis in &mut self.gun_offset {
            *axis = if axis.is_finite() {
                axis.clamp(-Self::GUN_OFFSET_MAX, Self::GUN_OFFSET_MAX)
            } else {
                0.0
            };
        }
        self.crosshair.sanitize();
        self.hud_scale = if self.hud_scale.is_finite() {
            self.hud_scale
                .clamp(Self::HUD_SCALE_MIN, Self::HUD_SCALE_MAX)
        } else {
            1.0
        };
        if usize::from(self.controller_prompts) >= CONTROLLER_PROMPTS.len() {
            self.controller_prompts = 0;
        }
        if usize::from(self.hud_style) >= HUD_STYLES.len() {
            self.hud_style = 0;
        }
        if usize::from(self.zombies_hud) >= ZOMBIES_HUDS.len() {
            self.zombies_hud = 0;
        }
        if usize::from(self.menu_theme) >= MENU_THEMES.len() {
            self.menu_theme = 0;
        }
        for color in &mut self.killfeed_colors {
            if usize::from(*color) >= HUD_COLORS.len() {
                *color = (HUD_COLORS.len() - 1) as u8;
            }
        }
        let defaults = Self::default().hud_colors;
        for (color, default) in self.hud_colors.iter_mut().zip(defaults) {
            if usize::from(*color) >= HUD_COLORS.len() {
                *color = default;
            }
        }
        self.pad_layout = self.pad_layout.min(PAD_BUTTON_LAYOUTS.len() as u8 - 1);
        self.pad_stick_layout = self.pad_stick_layout.min(PAD_STICK_LAYOUTS.len() as u8 - 1);
        self.pad_curve = self.pad_curve.min(PAD_CURVES.len() as u8 - 1);
        self.pad_aim_assist = self.pad_aim_assist.min(PAD_AIM_ASSIST.len() as u8 - 1);
        self.pad_aim_strength = self.pad_aim_strength.min(PAD_AIM_ASSIST_STRENGTH.len() as u8 - 1);
        let finite = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { default }
        };
        self.pad_sensitivity = finite(
            self.pad_sensitivity,
            Self::PAD_SENSITIVITY_MIN,
            Self::PAD_SENSITIVITY_MAX,
            1.0,
        );
        self.pad_ads_sensitivity = finite(
            self.pad_ads_sensitivity,
            Self::PAD_ADS_SENSITIVITY_MIN,
            Self::PAD_ADS_SENSITIVITY_MAX,
            1.0,
        );
        self.pad_deadzone_left = finite(
            self.pad_deadzone_left,
            0.0,
            Self::PAD_DEADZONE_MAX,
            Self::PAD_DEADZONE_LEFT_DEFAULT,
        );
        self.pad_deadzone_right = finite(
            self.pad_deadzone_right,
            0.0,
            Self::PAD_DEADZONE_MAX,
            Self::PAD_DEADZONE_RIGHT_DEFAULT,
        );
        if usize::from(self.hit_sound) >= HIT_SOUNDS.len() {
            self.hit_sound = 0;
        }
        if usize::from(self.kill_sound) >= KILL_SOUNDS.len() {
            self.kill_sound = 0;
        }
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.sensitivity = self.sensitivity.clamp(0.1, 30.0);
        self.player_name = self.player_name.trim().chars().take(16).collect();
        if self.player_name.is_empty() {
            self.player_name = "Player".to_owned();
        }
    }
}

impl GameSettings {
    /// Whether the HUD shows controller buttons: always in the console
    /// styles, never in PC, and while a pad is in hand in Auto.
    pub fn hud_shows_pad(&self, pad_in_hand: bool) -> bool {
        match self.hud_style {
            1 => false,
            2 | 3 => true,
            _ => pad_in_hand,
        }
    }

    /// Index into `CONTROLLER_PROMPTS` for the button icons: the PS3's in
    /// its style, otherwise the Xbox 360's.
    pub fn hud_prompt_style(&self) -> u8 {
        match self.hud_style {
            3 => 1,
            _ => 0,
        }
    }

    /// The colour chosen for a HUD element, or `mw2` (its MW2 colour) when
    /// the player keeps MW2's.
    /// The colour picked for `KILLFEED_COLOR_SLOTS[slot]`, or `None` to keep
    /// the killfeed's own colour.
    pub fn killfeed_color(&self, slot: usize) -> Option<[f32; 3]> {
        HUD_COLORS
            .get(usize::from(*self.killfeed_colors.get(slot)?))
            .and_then(|(_, rgb)| *rgb)
    }

    pub fn hud_color(&self, slot: HudColorSlot, mw2: [f32; 3]) -> [f32; 3] {
        HUD_COLORS
            .get(usize::from(self.hud_colors[slot as usize]))
            .and_then(|(_, rgb)| *rgb)
            .unwrap_or(mw2)
    }

    /// The HUD's anchor area as a fraction of the screen: the console
    /// styles' title-safe area, or the whole screen.
    pub fn hud_safe_area(&self) -> f32 {
        match self.hud_style {
            2 | 3 => CONSOLE_HUD_SAFE_AREA,
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sensitivity_is_console_step_two() {
        let default = GameSettings::default().pad_sensitivity;
        assert_eq!(pad_sensitivity_preset(default), Some(1));
    }

    #[test]
    fn every_console_step_fits_the_slider_and_finds_itself() {
        for (index, (_, value)) in PAD_SENSITIVITY_PRESETS.iter().enumerate() {
            assert!((GameSettings::PAD_SENSITIVITY_MIN..=GameSettings::PAD_SENSITIVITY_MAX)
                .contains(value));
            assert_eq!(pad_sensitivity_preset(*value), Some(index));
        }
        assert_eq!(pad_sensitivity_preset(1.25), None);
    }
}

/// The volume the game plays at: the setting, or silence when the process
/// was started muted (`JMOD_MUTE=1`, the map editor's test windows). The
/// setting itself is left alone, so a muted window never saves a 0.
pub fn effective_master_volume(settings: &GameSettings) -> f32 {
    static MUTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let muted = *MUTED.get_or_init(|| std::env::var("JMOD_MUTE").is_ok_and(|v| v == "1"));
    if muted { 0.0 } else { settings.master_volume }
}

/// The Menu Font Size choices (percent of the size the menu asks for); a
/// picked TTF/OTF font often draws larger than the retail one.
pub const UI_FONT_SIZES: [u8; 8] = [60, 70, 80, 90, 100, 110, 120, 130];
pub const UI_FONT_SIZE_DEFAULT: u8 = 4;

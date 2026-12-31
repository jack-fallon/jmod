use crate::UiLayer;
use assets::MenuRect;
use bevy::prelude::Message;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect640 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub horz_align: u8,
    pub vert_align: u8,
}

impl From<MenuRect> for Rect640 {
    fn from(r: MenuRect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            horz_align: r.horz_align,
            vert_align: r.vert_align,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Modality {
    Opaque,
    Overlay,
    Passive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Canvas {
    #[default]
    Standard,
    Wide,
}

impl Canvas {
    pub fn scale(self, width: f32, height: f32) -> f32 {
        (width
            / match self {
                Self::Standard => 640.0,
                Self::Wide => 854.0,
            })
        .min(height / 480.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub selection_outline: bool,
    /// How far the selection bar runs on past the widget's right edge.
    pub selection_overhang: f32,
    pub canvas: Canvas,
    pub fore_color: [f32; 4],
    pub text_scale: f32,
    pub font_enum: i32,
    pub text_align_mode: i32,
    pub text_align_x: f32,
    pub text_align_y: f32,

    pub image_contain: bool,
    pub text_wrap: bool,

    pub background: String,

    pub text_key: String,
    pub animation: WidgetAnimation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum WidgetAnimation {
    #[default]
    None,
    ScrollX {
        period_seconds: f32,
        distance_640: f32,
    },
    PulseAlpha {
        radians_per_second: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enabled {
    Always,

    Bound { dvar: String, value: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Panel,
    Image,
    Label,
    Button,

    Cycler {
        label: String,
        value: String,
        previous: UiIntent,
        next: UiIntent,
    },
    Slider {
        label: String,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        key: SettingKey,
    },
    Bind {
        label: String,
        command_id: u32,
        chord: String,
        listening: bool,
    },
    TextEdit {
        label: String,
        buffer: String,
        cursor: usize,
        editing: bool,
    },
    Unsupported {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScreenCmd {
    Open(String),
    Back,
    CloseAll,
    PlaySound(String),

    Emit(UiIntent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKey {
    Resolution,
    Fullscreen,
    Vsync,
    RenderScale,
    Shadows,
    DepthOfField,
    Glow,
    DynamicLights,
    ModelDetail,
    Fov,
    MasterVolume,
    Sensitivity,
    InvertMouse,
    RawMouse,
    AdsHold,
    ThirdPerson,
    ViewmodelFov,
    GunX,
    GunY,
    GunZ,
    HitMarkers,
    HitSound,
    KillSound,
    DamageNumbers,
    HudScale,
    ControllerPrompts,
    HudStyle,
    /// Index into `frame::MENU_THEMES`.
    MenuTheme,
    /// Toggles `outfits::BOT_POOL_GAMES[n]` in the bot model pool.
    BotModelGame(u8),
    /// Index into `outfits::BOT_POOL_FACTIONS`.
    BotModelFaction,
    BotModelKind,
    BotModelPack,
    /// The colour of `frame::HUD_COLOR_SLOTS[n]`.
    HudColor(u8),
    /// The colour of `frame::KILLFEED_COLOR_SLOTS[n]`.
    KillfeedColor(u8),
    PadLayout,
    PadStickLayout,
    PadSensitivity,
    /// One of the console's 1-10 steps, `frame::PAD_SENSITIVITY_PRESETS[n]`.
    PadSensitivityPreset,
    PadAdsSensitivity,
    PadInvert,
    PadCurve,
    PadAcceleration,
    PadAimAssist,
    PadAimStrength,
    PadVibration,
    PadDeadzoneLeft,
    PadDeadzoneRight,
    UiFont,
    UiFontSize,
    FontHud,
    FontScoreboard,
    FontPopups,
    ShowMinimap,
    ShowKillfeed,
    CodolChinese,
    ZombiesHud,
    ZombiesHudEverywhere,
    CrosshairPreset,
    CrosshairStyle,
    CrosshairColor,
    CrosshairSize,
    CrosshairThickness,
    CrosshairGap,
    CrosshairOutline,
    CrosshairDynamic,
    PlayerName,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    Resolution(frame::DisplayResolution),
    ModelDetail(frame::ModelDetail),
    Bool(bool),
    Float(f32),
    Text(String),
}

#[derive(Message, Clone, Debug, PartialEq)]
#[allow(dead_code)]
pub enum UiIntent {
    LoadMap(String),
    /// The in-game menu's Change Team.
    ChangeTeam,
    ChangeSkin,
    RefreshServers,

    JoinPublicLobby {
        advert_id: net::AdvertId,
        map: String,
        mode: String,
    },
    SelectGamePrivacy(bool),

    SelectGameMap(String),
    SelectGameMapPage(u32),
    /// Opens a map picker tab (an index into `MAP_TABS`) on its first page.
    SelectGameMapTab(u32),
    /// Pick a map on a Sandbox map list (START loads it).
    PickSandboxMap(String),
    SelectGameMode(String),
    SelectBotCount(u32),
    /// Steps a Game Setup option (`bots`, `difficulty`, `team`, `bot_teams`,
    /// `score`, `time`) to its next choice.
    CycleGameSetup(String),
    /// Steps a Game Setup option back to its previous choice.
    CycleGameSetupBack(String),
    SelectBotDifficulty(String),
    CreateLobby {
        map: String,
        public: bool,
    },
    StartLobbyMatch {
        map: String,
        public: bool,
    },
    VoteToSkip,
    /// A member of a lobby that is in a match loads into that match.
    JoinLiveMatch,
    /// Trust the LAN host with this pairing code and join its lobby.
    TrustLanHost(String),
    /// Make the lobby public on a LAN relay on this machine.
    HostOnLan,
    LeaveLobby,
    SelectClass(i32),
    /// The mid-life class popup's answer: `true` keeps this life and changes
    /// class at the next spawn, `false` changes now and respawns.
    ClassChangeTiming(bool),
    SetBinding {
        id: u32,
        chord: String,
    },
    BeginBinding {
        id: u32,
    },
    SetSetting {
        key: SettingKey,
        value: SettingValue,
    },
    SelectOptionsTab(u8),
    BeginPlayerNameEdit,
    CommitPlayerNameEdit(String),
    CancelPlayerNameEdit,
    Quit,
    Disconnect,

    CacSelectSlot(u32),

    CacEditRow(u8),
    CacPick(String),

    CacPickCategory(u8),

    CacResetClass,
    /// Copy the selected class to the class clipboard.
    CacCopyClass,
    /// Overwrite the selected class with the copied one (its name stays).
    CacPasteClass,
    CacEditAttachments(u8),
    CacPickAttachment(Option<String>),
    CacBeginRename,
    CacCommitRename(String),
    CacCancelRename,
    CacCancelEdit,
    CacPage(i32),

    CacAppearanceOpen,
    /// The main menu's Player screen (`player_profile`).
    Player(crate::player_profile::PlayerOp),
    /// Open a preference: index into `outfits::Side::ALL`.
    CacAppearanceSide(u8),
    CacAppearanceSearch,
    /// Step a filter: 0 game, 1 faction.
    CacAppearanceFilter(u8),
    /// Open a family of the visible list by its index.
    CacAppearanceFamily(u32),
    /// Save an outfit key (empty for Default) into the open preference.
    CacAppearancePick(String),
    CacAppearanceBack,
    /// Turn the Appearance list a page.
    CacAppearancePage(i32),
    /// Start or stop the preview turning on its own.
    CacAppearanceSpin,
    /// Keep the open side's outfit in Favourites, or let it go.
    CacAppearanceFavourite,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: String,
    pub rect: Rect640,
    pub style: Style,
    pub content: Content,
    pub focusable: bool,
    pub enabled: Enabled,
    pub on_focus: Vec<ScreenCmd>,
    pub on_activate: Vec<ScreenCmd>,
    /// Steps the row backward (right click, left arrow, D-pad left) where
    /// `on_activate` steps it forward; empty for ordinary buttons. Cycler
    /// rows step back through their `previous` intent instead.
    pub on_previous: Vec<ScreenCmd>,

    pub icon: String,

    pub help: Option<String>,

    pub focus_order: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: String,
    pub layer: UiLayer,
    pub modality: Modality,
    pub background: Option<String>,
    pub bed: Option<String>,
    pub widgets: Vec<Widget>,
    pub focus_overrides: Vec<(String, crate::NavDir, String)>,
    pub on_open: Vec<ScreenCmd>,
    pub on_back: Vec<ScreenCmd>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuCommand {
    pub verb: String,
    pub args: Vec<String>,
}

pub fn parse_menu_script(script: &str) -> Vec<MenuCommand> {
    let tokens = tokenize(script);
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for token in tokens {
        if token == ";" {
            push_cmd(&mut out, &mut cur);
        } else {
            cur.push(token);
        }
    }
    push_cmd(&mut out, &mut cur);
    out
}

pub fn screen_cmds(script: &str) -> (Vec<ScreenCmd>, Vec<MenuCommand>) {
    let mut cmds = Vec::new();
    let mut unknown = Vec::new();
    for tok in parse_menu_script(script) {
        match tok.verb.as_str() {
            "open" => {
                if let Some(target) = tok.args.first() {
                    cmds.push(ScreenCmd::Open(target.clone()));
                }
            }
            "close" => cmds.push(ScreenCmd::Back),
            "closeall" => cmds.push(ScreenCmd::CloseAll),
            "play" => {
                if let Some(alias) = tok.args.first() {
                    cmds.push(ScreenCmd::PlaySound(alias.clone()));
                }
            }
            _ => unknown.push(tok),
        }
    }
    (cmds, unknown)
}

pub fn screen_cmds_all(scripts: &[String]) -> (Vec<ScreenCmd>, Vec<MenuCommand>) {
    let mut cmds = Vec::new();
    let mut unknown = Vec::new();
    for script in scripts {
        let (one, rest) = screen_cmds(script);
        cmds.extend(one);
        unknown.extend(rest);
    }
    (cmds, unknown)
}

fn push_cmd(out: &mut Vec<MenuCommand>, cur: &mut Vec<String>) {
    if cur.is_empty() {
        return;
    }
    let verb = cur.remove(0);
    out.push(MenuCommand {
        verb,
        args: std::mem::take(cur),
    });
}

fn tokenize(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = script.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ';' {
            out.push(";".into());
        } else if c == '"' {
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '"' {
                    break;
                }
                if ch == '\\' {
                    if let Some(n) = chars.next() {
                        buf.push(n);
                    }
                } else {
                    buf.push(ch);
                }
            }
            out.push(buf);
        } else if c.is_whitespace() {
            continue;
        } else {
            let mut buf = String::from(c);
            while let Some(&n) = chars.peek() {
                if n.is_whitespace() || n == ';' || n == '"' {
                    break;
                }
                buf.push(chars.next().expect("peeked"));
            }
            out.push(buf);
        }
    }
    out
}

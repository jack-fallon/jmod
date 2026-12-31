use std::collections::BTreeMap;

use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
    window::{Monitor, MonitorSelection, PresentMode, PrimaryWindow},
};

use crate::nav::{ActivatePulse, Focus, MenuShellCmd, NavDir, PointerActivation};
use crate::render::PaintedWidget;
use crate::retail_menu::RetailMenuStack;
use crate::{SettingKey, SettingValue, UiIntent};

/// The Options menu's left-hand tabs. Each tab's page lists at most eight
/// rows; related settings sit behind an `OptionsSubPage` link row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsTab {
    #[default]
    Video,
    Audio,
    Controls,
    Mouse,
    Game,
    Crosshair,
    Hud,
    Controller,
}

impl OptionsTab {
    pub const ALL: [Self; 8] = [
        Self::Video,
        Self::Audio,
        Self::Controls,
        Self::Mouse,
        Self::Controller,
        Self::Game,
        Self::Hud,
        Self::Crosshair,
    ];

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::Video,
            1 => Self::Audio,
            2 => Self::Controls,
            3 => Self::Mouse,
            4 => Self::Game,
            5 => Self::Crosshair,
            6 => Self::Hud,
            7 => Self::Controller,
            _ => return None,
        })
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Controls => "Keyboard",
            Self::Mouse => "Mouse",
            Self::Game => "Game",
            Self::Crosshair => "Crosshair",
            Self::Hud => "HUD",
            Self::Controller => "Controller",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Video => "VIDEO",
            Self::Audio => "AUDIO",
            Self::Controls => "KEYBOARD",
            Self::Mouse => "MOUSE",
            Self::Game => "GAME",
            Self::Crosshair => "CROSSHAIR",
            Self::Hud => "HUD",
            Self::Controller => "CONTROLLER",
        }
    }

    /// The page's rows, top to bottom (focus order). Sub-page links are
    /// `options/sub/<name>`.
    pub const fn rows(self) -> &'static [&'static str] {
        match self {
            Self::Video => &[
                "options/resolution",
                "options/fullscreen",
                "options/vsync",
                "options/render_scale",
                "options/fov",
                "options/sub/graphics",
            ],
            Self::Audio => &[
                "options/volume",
                "options/x_hit_sound",
                "options/x_kill_sound",
            ],
            Self::Controls => &[
                "options/movement",
                "options/actions",
                "options/look",
                "options/sandbox",
            ],
            Self::Mouse => &[
                "options/sensitivity",
                "options/invert_mouse",
                "options/raw_mouse",
            ],
            Self::Game => &[
                "options/player_name",
                "options/ads_hold",
                "options/x_third_person",
                "options/sub/viewmodel",
            ],
            Self::Crosshair => &[
                "options/c_preset",
                "options/c_style",
                "options/c_color",
                "options/c_size",
                "options/c_thickness",
                "options/c_gap",
                "options/c_outline",
                "options/c_dynamic",
            ],
            Self::Hud => &[
                "options/x_hud_scale",
                "options/p_hud_style",
                "options/menu_theme",
                "options/x_show_minimap",
                "options/x_show_killfeed",
                "options/x_zombies_hud",
                "options/x_zombies_hud_everywhere",
                "options/x_hit_markers",
                "options/x_damage_numbers",
                "options/sub/hud_colors",
                "options/sub/fonts",
            ],
            Self::Controller => &[
                "options/p_layout",
                "options/p_sticks",
                "options/p_aim_assist",
                "options/p_aim_strength",
                "options/p_vibration",
                "options/sub/pad_look",
                "options/sub/pad_deadzones",
            ],
        }
    }
}

/// A page one level below a tab, reached from its `options/sub/<name>` row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsSubPage {
    #[default]
    Graphics,
    PadLook,
    PadDeadzones,
    Viewmodel,
    HudColors,
    Fonts,
}

// `OptionsSubPage::HudColors` lists one row per HUD colour slot.
const _: () = assert!(frame::HUD_COLOR_SLOTS.len() == 4);

impl OptionsSubPage {
    pub const ALL: [Self; 6] = [
        Self::Graphics,
        Self::PadLook,
        Self::PadDeadzones,
        Self::Viewmodel,
        Self::HudColors,
        Self::Fonts,
    ];

    pub const fn link_id(self) -> &'static str {
        match self {
            Self::Graphics => "options/sub/graphics",
            Self::PadLook => "options/sub/pad_look",
            Self::PadDeadzones => "options/sub/pad_deadzones",
            Self::Viewmodel => "options/sub/viewmodel",
            Self::HudColors => "options/sub/hud_colors",
            Self::Fonts => "options/sub/fonts",
        }
    }

    pub fn from_link_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.link_id() == id)
    }

    pub const fn parent(self) -> OptionsTab {
        match self {
            Self::Graphics => OptionsTab::Video,
            Self::PadLook | Self::PadDeadzones => OptionsTab::Controller,
            Self::Viewmodel => OptionsTab::Game,
            Self::HudColors | Self::Fonts => OptionsTab::Hud,
        }
    }

    /// The link row's label on the parent page.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Graphics Quality",
            Self::PadLook => "Look & Aim",
            Self::PadDeadzones => "Stick Deadzones",
            Self::Viewmodel => "First-Person Viewmodel",
            Self::HudColors => "HUD Colors",
            Self::Fonts => "Fonts",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Graphics => "GRAPHICS QUALITY",
            Self::PadLook => "LOOK & AIM",
            Self::PadDeadzones => "STICK DEADZONES",
            Self::Viewmodel => "VIEWMODEL",
            Self::HudColors => "HUD COLORS",
            Self::Fonts => "FONTS",
        }
    }

    /// The help line shown while the link row is focused.
    pub const fn help(self) -> &'static str {
        match self {
            Self::Graphics => "Shadows, depth of field, glow, dynamic lights and model detail.",
            Self::PadLook => {
                "Stick sensitivity, aim sensitivity, inversion, response curve and acceleration."
            }
            Self::PadDeadzones => "Left and right stick deadzones.",
            Self::Viewmodel => "Viewmodel FOV and where the gun sits on screen.",
            Self::HudColors => "Colours of point pop-ups, HUD labels, the scoreboard and more.",
            Self::Fonts => "Menu, HUD, scoreboard and pop-up fonts.",
        }
    }

    pub const fn rows(self) -> &'static [&'static str] {
        match self {
            Self::Graphics => &[
                "options/shadows",
                "options/depth_of_field",
                "options/glow",
                "options/dynamic_lights",
                "options/model_detail",
            ],
            Self::PadLook => &[
                "options/p_sensitivity_preset",
                "options/p_sensitivity",
                "options/p_ads_sensitivity",
                "options/p_invert",
                "options/p_curve",
                "options/p_acceleration",
            ],
            Self::PadDeadzones => &["options/p_deadzone_left", "options/p_deadzone_right"],
            Self::Viewmodel => &[
                "options/x_viewmodel_fov",
                "options/x_gun_x",
                "options/x_gun_y",
                "options/x_gun_z",
            ],
            Self::HudColors => &[
                "options/x_hud_color_0",
                "options/x_hud_color_1",
                "options/x_hud_color_2",
                "options/x_hud_color_3",
                "options/x_killfeed_color_0",
                "options/x_killfeed_color_1",
                "options/x_killfeed_color_2",
                "options/x_killfeed_color_3",
            ],
            Self::Fonts => &[
                "options/x_font_menu",
                "options/x_font_size",
                "options/x_font_hud",
                "options/x_font_scoreboard",
                "options/x_font_popups",
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsDepth {
    #[default]
    Sections,
    SectionRows,
    /// The rows of `OptionsState::sub_page`.
    SubPage,
    ControlBinds,
    ResolutionPicker,
    FontPicker,
}

/// The four font slots the picker can assign, as (row id suffix, title).
pub const FONT_SLOTS: [(&str, &str); 4] = [
    ("menu", "MENU FONT"),
    ("hud", "HUD FONT"),
    ("scoreboard", "SCOREBOARD FONT"),
    ("popups", "POPUP FONT"),
];

pub const FONT_PAGE: usize = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsControlGroup {
    #[default]
    Movement,
    Actions,
    Look,
    /// The Sandbox's own keys (spawn menu, undo, carried-prop tools).
    Sandbox,
}

impl OptionsControlGroup {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Movement => "MOVEMENT",
            Self::Actions => "ACTIONS",
            Self::Look => "LOOK",
            Self::Sandbox => "SANDBOX",
        }
    }

    pub const fn widget_id(self) -> &'static str {
        match self {
            Self::Movement => "options/movement",
            Self::Actions => "options/actions",
            Self::Look => "options/look",
            Self::Sandbox => "options/sandbox",
        }
    }

    pub fn from_widget_id(id: &str) -> Option<Self> {
        Some(match id {
            "options/movement" => Self::Movement,
            "options/actions" => Self::Actions,
            "options/look" => Self::Look,
            "options/sandbox" => Self::Sandbox,
            _ => return None,
        })
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct OptionsState {
    pub tab: OptionsTab,
    pub depth: OptionsDepth,
    /// The page shown at `OptionsDepth::SubPage`.
    pub sub_page: OptionsSubPage,
    pub control_group: OptionsControlGroup,
    pub name_buffer: Option<String>,
    pub name_cursor: usize,

    pub display_resolutions: Vec<frame::DisplayResolution>,
    pub revision: u64,

    /// Font picker: slot index into `FONT_SLOTS`, group, page and the
    /// (label, path) choices of the current group.
    pub font_slot: usize,
    pub font_group: usize,
    pub font_page: usize,
    pub font_choices: Vec<(String, String)>,
}

impl OptionsState {
    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn reset_navigation(&mut self) {
        self.tab = OptionsTab::Video;
        self.depth = OptionsDepth::Sections;
        self.sub_page = OptionsSubPage::Graphics;
        self.control_group = OptionsControlGroup::Movement;
        self.name_buffer = None;
        self.name_cursor = 0;
        self.touch();
    }

    pub(crate) fn first_row_id(&self) -> &'static str {
        self.tab.rows()[0]
    }

    /// Opens a sub-page of the current tab with its first row focused.
    pub(crate) fn open_sub_page(&mut self, page: OptionsSubPage) -> &'static str {
        self.tab = page.parent();
        self.sub_page = page;
        self.depth = OptionsDepth::SubPage;
        self.touch();
        page.rows()[0]
    }

    pub(crate) fn go_parent(&mut self) -> Option<String> {
        match self.depth {
            OptionsDepth::Sections => None,
            OptionsDepth::SectionRows => {
                self.depth = OptionsDepth::Sections;
                self.touch();
                Some(format!("options/tab/{}", self.tab.as_u8()))
            }
            OptionsDepth::SubPage => {
                self.depth = OptionsDepth::SectionRows;
                self.touch();
                Some(self.sub_page.link_id().to_owned())
            }
            OptionsDepth::ControlBinds => {
                self.depth = OptionsDepth::SectionRows;
                self.touch();
                Some(self.control_group.widget_id().to_owned())
            }
            OptionsDepth::ResolutionPicker => {
                self.depth = OptionsDepth::SectionRows;
                self.touch();
                Some("options/resolution".to_owned())
            }
            OptionsDepth::FontPicker => {
                self.depth = OptionsDepth::SubPage;
                self.sub_page = OptionsSubPage::Fonts;
                self.touch();
                Some(format!("options/x_font_{}", FONT_SLOTS[self.font_slot].0))
            }
        }
    }
}

pub(crate) fn options_widget_is_active(state: &OptionsState, id: &str) -> bool {
    if state.name_buffer.is_some() {
        return id == "options/name_buffer";
    }
    match state.depth {
        OptionsDepth::Sections => id.starts_with("options/tab/"),
        OptionsDepth::SectionRows => state.tab.rows().contains(&id),
        OptionsDepth::SubPage => state.sub_page.rows().contains(&id),
        OptionsDepth::ControlBinds => id.starts_with("options/binds/"),
        OptionsDepth::ResolutionPicker => {
            id == "options/resolution_cancel" || id.starts_with("options/resolution_choice/")
        }
        OptionsDepth::FontPicker => id.starts_with("options/fp_"),
    }
}

pub(crate) fn options_pointer_widget_is_active(state: &OptionsState, id: &str) -> bool {
    match state.depth {
        OptionsDepth::ResolutionPicker | OptionsDepth::FontPicker => {
            options_widget_is_active(state, id)
        }
        _ if state.name_buffer.is_some() => options_widget_is_active(state, id),
        _ => {
            let mut visible = state.clone();
            if visible.depth == OptionsDepth::Sections {
                visible.depth = OptionsDepth::SectionRows;
            }
            id.starts_with("options/tab/") || options_widget_is_active(&visible, id)
        }
    }
}

pub(crate) fn sync_options_entry(
    stack: Res<RetailMenuStack>,
    mut state: ResMut<OptionsState>,
    mut focus: ResMut<Focus>,
    mut previous_top: Local<Option<String>>,
) {
    let top = stack.names.last().cloned();
    if top.as_deref() == Some("options") && previous_top.as_deref() != Some("options") {
        state.reset_navigation();
        focus.widget = Some("options/tab/0".into());
    }
    *previous_top = top;
}

pub(crate) fn sync_display_resolutions(monitors: Query<&Monitor>, mut state: ResMut<OptionsState>) {
    let mut resolutions: Vec<_> = monitors
        .iter()
        .flat_map(|monitor| monitor.video_modes.iter())
        .map(|mode| frame::DisplayResolution::new(mode.physical_size.x, mode.physical_size.y))
        .filter(|mode| mode.width >= 640 && mode.height >= 480)
        .collect();
    resolutions.sort_by_key(|mode| (mode.width, mode.height));
    resolutions.dedup();
    if !resolutions.is_empty() && resolutions != state.display_resolutions {
        state.display_resolutions = resolutions;
        state.touch();
    }
}

pub(crate) fn drive_options_navigation(
    stack: Res<RetailMenuStack>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: MessageReader<MenuShellCmd>,
    mut pulse: ResMut<ActivatePulse>,
    mut state: ResMut<OptionsState>,
    mut focus: ResMut<Focus>,
    settings: Res<frame::GameSettings>,
    pointer_activations: Res<PointerActivation>,
    pressed: Query<(&Interaction, &PaintedWidget), (Changed<Interaction>, With<Button>)>,
    fonts: Option<Res<crate::FontLibrary>>,
) {
    if stack.names.last().map(String::as_str) != Some("options") {
        return;
    }

    if let Some(tab) = focus
        .widget
        .as_deref()
        .and_then(|id| id.strip_prefix("options/tab/"))
        .and_then(|raw| raw.parse::<u8>().ok())
        .and_then(OptionsTab::from_u8)
        && state.tab != tab
    {
        state.tab = tab;
        state.depth = OptionsDepth::Sections;
        state.touch();
    }

    if state.depth == OptionsDepth::Sections
        && focus.widget.as_deref().is_some_and(|id| {
            !id.starts_with("options/tab/") && options_pointer_widget_is_active(&state, id)
        })
    {
        state.depth = OptionsDepth::SectionRows;
        state.touch();
    }

    let mut left = keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA);
    let mut right = keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD);
    for command in commands.read() {
        left |= matches!(command, MenuShellCmd::Nav(NavDir::Left));
        right |= matches!(command, MenuShellCmd::Nav(NavDir::Right));
    }
    if left
        && state.name_buffer.is_none()
        && !matches!(
            focus.widget.as_deref(),
            Some(
                "options/volume"
                    | "options/fov"
                    | "options/menu_theme"
                    | "options/render_scale"
                    | "options/sensitivity"
                    | "options/fullscreen"
                    | "options/shadows"
                    | "options/depth_of_field"
                    | "options/glow"
                    | "options/dynamic_lights"
                    | "options/model_detail"
                    | "options/vsync"
                    | "options/invert_mouse"
                    | "options/raw_mouse"
                    | "options/ads_hold"
            )
        )
        && !focus.widget.as_deref().is_some_and(|id| {
            id.starts_with("options/x_")
                || id.starts_with("options/c_")
                || id.starts_with("options/p_")
        })
    {
        if let Some(parent) = state.go_parent() {
            focus.widget = Some(parent);
        }
        return;
    }

    let mut activated = pointer_activations.0.clone();
    for (interaction, widget) in &pressed {
        // A mouse click arrives both as a pointer activation and as a press;
        // count it once, or paging buttons skip a page.
        if matches!(*interaction, Interaction::Pressed) && !activated.contains(&widget.id) {
            activated.push(widget.id.clone());
        }
    }
    if pulse.0
        && let Some(id) = focus.widget.clone()
        && !activated.contains(&id)
    {
        activated.push(id);
    }
    for id in activated {
        if let Some(tab) = id
            .strip_prefix("options/tab/")
            .and_then(|raw| raw.parse::<u8>().ok())
            .and_then(OptionsTab::from_u8)
        {
            state.tab = tab;
            state.depth = OptionsDepth::SectionRows;
            focus.widget = Some(state.first_row_id().to_owned());
            state.touch();
            pulse.0 = false;
            continue;
        }
        if id == "options/resolution" && state.depth == OptionsDepth::SectionRows {
            state.depth = OptionsDepth::ResolutionPicker;
            focus.widget = Some(if state.display_resolutions.is_empty() {
                "options/resolution_cancel".into()
            } else {
                let index = state
                    .display_resolutions
                    .iter()
                    .position(|resolution| *resolution == settings.resolution)
                    .unwrap_or(0);
                format!("options/resolution_choice/{index}")
            });
            state.touch();
            pulse.0 = false;
            continue;
        }
        if let Some(slot) = id
            .strip_prefix("options/x_font_")
            .and_then(|slot| FONT_SLOTS.iter().position(|(name, _)| *name == slot))
            && state.depth == OptionsDepth::SubPage
        {
            if let Some(fonts) = fonts.as_ref() {
                fonts.ensure_games_scanned();
                state.font_choices = fonts.group(0);
            }
            state.depth = OptionsDepth::FontPicker;
            state.font_slot = slot;
            state.font_group = 0;
            state.font_page = 0;
            focus.widget = Some("options/fp_choice/0".into());
            state.touch();
            pulse.0 = false;
            continue;
        }
        if state.depth == OptionsDepth::FontPicker {
            if let Some(group) = id
                .strip_prefix("options/fp_group/")
                .and_then(|raw| raw.parse::<usize>().ok())
            {
                state.font_group = group;
                state.font_page = 0;
                if let Some(fonts) = fonts.as_ref() {
                    state.font_choices = fonts.group(group);
                }
                state.touch();
                pulse.0 = false;
                continue;
            }
            let game_fonts = crate::font_choice::game_font_choices(state.font_slot)
                .map_or(0, |fonts| fonts.len());
            let pages = (game_fonts + state.font_choices.len() + 1)
                .div_ceil(FONT_PAGE)
                .max(1);
            match id.as_str() {
                "options/fp_next" => {
                    state.font_page = (state.font_page + 1) % pages;
                    focus.widget = Some("options/fp_next".into());
                }
                "options/fp_prev" => {
                    state.font_page = (state.font_page + pages - 1) % pages;
                    focus.widget = Some("options/fp_prev".into());
                }
                "options/fp_back" => {
                    state.depth = OptionsDepth::SubPage;
                    state.sub_page = OptionsSubPage::Fonts;
                    focus.widget =
                        Some(format!("options/x_font_{}", FONT_SLOTS[state.font_slot].0));
                }
                _ => {}
            }
            if matches!(
                id.as_str(),
                "options/fp_next" | "options/fp_prev" | "options/fp_back"
            ) {
                state.touch();
                pulse.0 = false;
                continue;
            }
        }
        if let Some(page) = OptionsSubPage::from_link_id(&id)
            && state.depth == OptionsDepth::SectionRows
            && page.parent() == state.tab
        {
            focus.widget = Some(state.open_sub_page(page).to_owned());
            pulse.0 = false;
            continue;
        }
        if id == "options/resolution_cancel" && state.depth == OptionsDepth::ResolutionPicker {
            state.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/resolution".into());
            state.touch();
            pulse.0 = false;
            continue;
        }
        if state.tab == OptionsTab::Controls
            && state.depth == OptionsDepth::SectionRows
            && let Some(group) = OptionsControlGroup::from_widget_id(&id)
        {
            state.control_group = group;
            state.depth = OptionsDepth::ControlBinds;
            focus.widget = Some(format!("options/binds/{}", first_bind_id(group)));
            state.touch();
            pulse.0 = false;
        }
    }

    if right && state.depth == OptionsDepth::Sections {
        state.depth = OptionsDepth::SectionRows;
        focus.widget = Some(state.first_row_id().to_owned());
        state.touch();
        pulse.0 = false;
    }
}

/// The console's `binds::SANDBOX_BIND_BASE`: Sandbox commands' bind ids.
pub const SANDBOX_BIND_BASE: u32 = 0x100;

/// Local application shortcut outside the retail gameplay bind ids.
pub const SCREENSHOT_BIND: u32 = 0xff;

pub(crate) const fn first_bind_id(group: OptionsControlGroup) -> u32 {
    match group {
        OptionsControlGroup::Movement => 27,
        OptionsControlGroup::Actions => 1,
        OptionsControlGroup::Look => 41,
        OptionsControlGroup::Sandbox => SANDBOX_BIND_BASE,
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct BindingView {
    pub chords: BTreeMap<u32, String>,
    pub listening: Option<u32>,
    pub revision: u64,
}

impl BindingView {
    pub fn chord(&self, command_id: u32) -> &str {
        self.chords
            .get(&command_id)
            .map(String::as_str)
            .unwrap_or("UNBOUND")
    }
}

pub(crate) fn apply_option_intents(
    mut intents: MessageReader<UiIntent>,
    mut options: ResMut<OptionsState>,
    mut bindings: ResMut<BindingView>,
    mut settings: ResMut<frame::GameSettings>,
    mut focus: ResMut<Focus>,
    fonts: Option<Res<crate::FontLibrary>>,
) {
    for intent in intents.read() {
        match intent {
            UiIntent::SelectOptionsTab(raw) => {
                if let Some(tab) = OptionsTab::from_u8(*raw)
                    && tab != options.tab
                {
                    options.tab = tab;
                    options.touch();
                }
            }
            UiIntent::BeginPlayerNameEdit => {
                options.name_buffer = Some(settings.player_name.clone());
                options.name_cursor = settings.player_name.chars().count();
                options.touch();
                focus.widget = Some("options/name_buffer".into());
            }
            UiIntent::CommitPlayerNameEdit(value) => {
                let value: String = value.trim().chars().take(16).collect();
                if !value.is_empty() && settings.player_name != value {
                    settings.player_name = value;
                    settings.touch();
                }
                options.name_buffer = None;
                options.name_cursor = 0;
                options.touch();
                focus.widget = Some("options/player_name".into());
            }
            UiIntent::CancelPlayerNameEdit => {
                options.name_buffer = None;
                options.name_cursor = 0;
                options.touch();
                focus.widget = Some("options/player_name".into());
            }
            UiIntent::BeginBinding { id } => {
                bindings.listening = Some(*id);
                bindings.revision = bindings.revision.wrapping_add(1);
            }
            UiIntent::SetBinding { id, .. } => {
                if bindings.listening == Some(*id) {
                    bindings.listening = None;
                    bindings.revision = bindings.revision.wrapping_add(1);
                }
            }
            UiIntent::SetSetting { key, value } => {
                let changed = match (key, value) {
                    (SettingKey::Resolution, SettingValue::Resolution(value)) => {
                        let changed = replace(&mut settings.resolution, *value);
                        if options.depth == OptionsDepth::ResolutionPicker {
                            options.depth = OptionsDepth::SectionRows;
                            options.touch();
                            focus.widget = Some("options/resolution".into());
                        }
                        changed
                    }
                    (SettingKey::Fullscreen, SettingValue::Bool(value)) => {
                        replace(&mut settings.fullscreen, *value)
                    }
                    (SettingKey::Vsync, SettingValue::Bool(value)) => {
                        replace(&mut settings.vsync, *value)
                    }
                    (SettingKey::RenderScale, SettingValue::Float(value)) if value.is_finite() => {
                        let value = value.clamp(
                            frame::GameSettings::RENDER_SCALE_MIN,
                            frame::GameSettings::RENDER_SCALE_MAX,
                        );
                        let value = (value * 20.0).round() / 20.0;
                        replace(&mut settings.render_scale, value)
                    }
                    (SettingKey::Shadows, SettingValue::Bool(value)) => {
                        replace(&mut settings.shadows, *value)
                    }
                    (SettingKey::DepthOfField, SettingValue::Bool(value)) => {
                        replace(&mut settings.depth_of_field, *value)
                    }
                    (SettingKey::Glow, SettingValue::Bool(value)) => {
                        replace(&mut settings.glow, *value)
                    }
                    (SettingKey::DynamicLights, SettingValue::Bool(value)) => {
                        replace(&mut settings.dynamic_lights, *value)
                    }
                    (SettingKey::ModelDetail, SettingValue::ModelDetail(value)) => {
                        replace(&mut settings.model_detail, *value)
                    }
                    (SettingKey::Fov, SettingValue::Float(value)) if value.is_finite() => {
                        let value = value
                            .clamp(frame::GameSettings::FOV_MIN, frame::GameSettings::FOV_MAX)
                            .round();
                        replace(&mut settings.fov, value)
                    }
                    (SettingKey::MasterVolume, SettingValue::Float(value)) => {
                        let value = value.clamp(0.0, 1.0);
                        replace(&mut settings.master_volume, value)
                    }
                    (SettingKey::Sensitivity, SettingValue::Float(value)) => {
                        let value = value.clamp(0.1, 30.0);
                        replace(&mut settings.sensitivity, value)
                    }
                    (SettingKey::InvertMouse, SettingValue::Bool(value)) => {
                        replace(&mut settings.invert_mouse, *value)
                    }
                    (SettingKey::RawMouse, SettingValue::Bool(value)) => {
                        replace(&mut settings.raw_mouse, *value)
                    }
                    (SettingKey::CrosshairPreset, SettingValue::Float(value)) => {
                        let count = frame::CROSSHAIR_PRESETS.len() as f32;
                        let preset = frame::CROSSHAIR_PRESETS[value.rem_euclid(count) as usize].1;
                        replace(&mut settings.crosshair, preset)
                    }
                    (SettingKey::CrosshairStyle, SettingValue::Float(value)) => {
                        let count = frame::CROSSHAIR_STYLES.len() as f32;
                        replace(&mut settings.crosshair.style, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::CrosshairColor, SettingValue::Float(value)) => {
                        let count = frame::CROSSHAIR_COLORS.len() as f32;
                        replace(&mut settings.crosshair.color, value.rem_euclid(count) as u8)
                    }
                    (
                        SettingKey::CrosshairSize
                        | SettingKey::CrosshairThickness
                        | SettingKey::CrosshairGap,
                        SettingValue::Float(value),
                    ) if value.is_finite() => {
                        let (field, min, max) = match key {
                            SettingKey::CrosshairSize => (
                                &mut settings.crosshair.size,
                                1.0,
                                frame::Crosshair::SIZE_MAX,
                            ),
                            SettingKey::CrosshairThickness => (
                                &mut settings.crosshair.thickness,
                                0.5,
                                frame::Crosshair::THICKNESS_MAX,
                            ),
                            _ => (&mut settings.crosshair.gap, 0.0, frame::Crosshair::GAP_MAX),
                        };
                        replace(field, (value.clamp(min, max) * 2.0).round() / 2.0)
                    }
                    (SettingKey::CrosshairOutline, SettingValue::Bool(value)) => {
                        replace(&mut settings.crosshair.outline, *value)
                    }
                    (SettingKey::CrosshairDynamic, SettingValue::Bool(value)) => {
                        replace(&mut settings.crosshair.dynamic, *value)
                    }
                    (SettingKey::UiFontSize, SettingValue::Float(value)) => {
                        let count = frame::UI_FONT_SIZES.len() as f32;
                        replace(&mut settings.ui_font_size, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::UiFont, SettingValue::Text(path)) => {
                        replace(&mut settings.ui_font, path.clone())
                    }
                    (SettingKey::FontHud, SettingValue::Text(path)) => {
                        replace(&mut settings.font_hud, path.clone())
                    }
                    (SettingKey::FontScoreboard, SettingValue::Text(path)) => {
                        replace(&mut settings.font_scoreboard, path.clone())
                    }
                    (SettingKey::FontPopups, SettingValue::Text(path)) => {
                        replace(&mut settings.font_popups, path.clone())
                    }
                    (SettingKey::UiFont, SettingValue::Float(step)) => {
                        let next = fonts
                            .as_ref()
                            .map(|fonts| fonts.step(&settings.ui_font, step.signum() as i32))
                            .unwrap_or_default();
                        replace(&mut settings.ui_font, next)
                    }
                    (SettingKey::ControllerPrompts, SettingValue::Float(value)) => {
                        let count = frame::CONTROLLER_PROMPTS.len() as f32;
                        replace(
                            &mut settings.controller_prompts,
                            value.rem_euclid(count) as u8,
                        )
                    }
                    (SettingKey::BotModelGame(bit), SettingValue::Bool(on))
                        if usize::from(*bit) < outfits::BOT_POOL_GAMES.len() => {
                        let mask = 1u8 << bit;
                        let games = if *on {
                            settings.bot_model_games | mask
                        } else {
                            settings.bot_model_games & !mask
                        };
                        // Never empty: the last game stays in the pool.
                        games != 0 && replace(&mut settings.bot_model_games, games)
                    }
                    (SettingKey::BotModelFaction, SettingValue::Float(value)) => {
                        let count = outfits::BOT_POOL_FACTIONS.len() as f32;
                        replace(
                            &mut settings.bot_model_faction,
                            value.rem_euclid(count) as u8,
                        )
                    }
                    (SettingKey::BotModelKind, SettingValue::Float(value)) => {
                        let count = outfits::BOT_POOL_KINDS.len() as f32;
                        replace(&mut settings.bot_model_kind, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::BotModelPack, SettingValue::Float(value)) => {
                        let count = (outfits::BOT_PACKS.len() + 1) as f32;
                        replace(&mut settings.bot_model_pack, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::MenuTheme, SettingValue::Float(value)) => {
                        let count = frame::MENU_THEMES.len() as f32;
                        replace(&mut settings.menu_theme, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::HudStyle, SettingValue::Float(value)) => {
                        let count = frame::HUD_STYLES.len() as f32;
                        replace(&mut settings.hud_style, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::HudColor(slot), SettingValue::Float(value)) => {
                        let count = frame::HUD_COLORS.len() as f32;
                        match settings.hud_colors.get_mut(usize::from(*slot)) {
                            Some(color) => replace(color, value.rem_euclid(count) as u8),
                            None => false,
                        }
                    }
                    (SettingKey::KillfeedColor(slot), SettingValue::Float(value)) => {
                        let count = frame::HUD_COLORS.len() as f32;
                        match settings.killfeed_colors.get_mut(usize::from(*slot)) {
                            Some(color) => replace(color, value.rem_euclid(count) as u8),
                            None => false,
                        }
                    }
                    (SettingKey::PadLayout, SettingValue::Float(value)) => {
                        let count = frame::PAD_BUTTON_LAYOUTS.len() as f32;
                        replace(&mut settings.pad_layout, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::PadStickLayout, SettingValue::Float(value)) => {
                        let count = frame::PAD_STICK_LAYOUTS.len() as f32;
                        replace(
                            &mut settings.pad_stick_layout,
                            value.rem_euclid(count) as u8,
                        )
                    }
                    (SettingKey::PadCurve, SettingValue::Float(value)) => {
                        let count = frame::PAD_CURVES.len() as f32;
                        replace(&mut settings.pad_curve, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::PadAimAssist, SettingValue::Float(value)) => {
                        let count = frame::PAD_AIM_ASSIST.len() as f32;
                        replace(&mut settings.pad_aim_assist, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::PadAimStrength, SettingValue::Float(value)) => {
                        let count = frame::PAD_AIM_ASSIST_STRENGTH.len() as f32;
                        replace(
                            &mut settings.pad_aim_strength,
                            value.rem_euclid(count) as u8,
                        )
                    }
                    (SettingKey::PadSensitivity, SettingValue::Float(value))
                        if value.is_finite() =>
                    {
                        let value = value.clamp(
                            frame::GameSettings::PAD_SENSITIVITY_MIN,
                            frame::GameSettings::PAD_SENSITIVITY_MAX,
                        );
                        replace(&mut settings.pad_sensitivity, (value * 20.0).round() / 20.0)
                    }
                    (SettingKey::PadSensitivityPreset, SettingValue::Float(value)) => {
                        let count = frame::PAD_SENSITIVITY_PRESETS.len() as f32;
                        let preset =
                            frame::PAD_SENSITIVITY_PRESETS[value.rem_euclid(count) as usize].1;
                        replace(&mut settings.pad_sensitivity, preset)
                    }
                    (SettingKey::PadAdsSensitivity, SettingValue::Float(value))
                        if value.is_finite() =>
                    {
                        let value = value.clamp(
                            frame::GameSettings::PAD_ADS_SENSITIVITY_MIN,
                            frame::GameSettings::PAD_ADS_SENSITIVITY_MAX,
                        );
                        replace(
                            &mut settings.pad_ads_sensitivity,
                            (value * 20.0).round() / 20.0,
                        )
                    }
                    (
                        SettingKey::PadDeadzoneLeft | SettingKey::PadDeadzoneRight,
                        SettingValue::Float(value),
                    ) if value.is_finite() => {
                        let field = if matches!(key, SettingKey::PadDeadzoneLeft) {
                            &mut settings.pad_deadzone_left
                        } else {
                            &mut settings.pad_deadzone_right
                        };
                        let value = value.clamp(0.0, frame::GameSettings::PAD_DEADZONE_MAX);
                        replace(field, (value * 100.0).round() / 100.0)
                    }
                    (SettingKey::PadInvert, SettingValue::Bool(value)) => {
                        replace(&mut settings.pad_invert, *value)
                    }
                    (SettingKey::PadAcceleration, SettingValue::Bool(value)) => {
                        replace(&mut settings.pad_acceleration, *value)
                    }
                    (SettingKey::PadVibration, SettingValue::Bool(value)) => {
                        replace(&mut settings.pad_vibration, *value)
                    }
                    (SettingKey::HudScale, SettingValue::Float(value)) if value.is_finite() => {
                        let value = value.clamp(
                            frame::GameSettings::HUD_SCALE_MIN,
                            frame::GameSettings::HUD_SCALE_MAX,
                        );
                        replace(&mut settings.hud_scale, (value * 20.0).round() / 20.0)
                    }
                    (SettingKey::ShowMinimap, SettingValue::Bool(value)) => {
                        replace(&mut settings.show_minimap, *value)
                    }
                    (SettingKey::ShowKillfeed, SettingValue::Bool(value)) => {
                        replace(&mut settings.show_killfeed, *value)
                    }
                    (SettingKey::CodolChinese, SettingValue::Bool(value)) => {
                        replace(&mut settings.codol_chinese, *value)
                    }
                    (SettingKey::ZombiesHud, SettingValue::Float(value)) => {
                        let count = frame::ZOMBIES_HUDS.len() as f32;
                        replace(&mut settings.zombies_hud, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::ZombiesHudEverywhere, SettingValue::Bool(value)) => {
                        replace(&mut settings.zombies_hud_everywhere, *value)
                    }
                    (SettingKey::HitMarkers, SettingValue::Bool(value)) => {
                        replace(&mut settings.hit_markers, *value)
                    }
                    (SettingKey::DamageNumbers, SettingValue::Bool(value)) => {
                        replace(&mut settings.damage_numbers, *value)
                    }
                    (SettingKey::HitSound, SettingValue::Float(value)) => {
                        let count = frame::HIT_SOUNDS.len() as f32;
                        replace(&mut settings.hit_sound, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::KillSound, SettingValue::Float(value)) => {
                        let count = frame::KILL_SOUNDS.len() as f32;
                        replace(&mut settings.kill_sound, value.rem_euclid(count) as u8)
                    }
                    (SettingKey::AdsHold, SettingValue::Bool(value)) => {
                        replace(&mut settings.ads_hold, *value)
                    }
                    (SettingKey::ThirdPerson, SettingValue::Bool(value)) => {
                        replace(&mut settings.third_person, *value)
                    }
                    (SettingKey::ViewmodelFov, SettingValue::Float(value)) if value.is_finite() => {
                        let value = if *value < frame::GameSettings::VIEWMODEL_FOV_MIN {
                            0.0
                        } else {
                            value.min(frame::GameSettings::VIEWMODEL_FOV_MAX).round()
                        };
                        replace(&mut settings.viewmodel_fov, value)
                    }
                    (
                        SettingKey::GunX | SettingKey::GunY | SettingKey::GunZ,
                        SettingValue::Float(value),
                    ) if value.is_finite() => {
                        let axis = match key {
                            SettingKey::GunX => 0,
                            SettingKey::GunY => 1,
                            _ => 2,
                        };
                        let max = frame::GameSettings::GUN_OFFSET_MAX;
                        let value = (value.clamp(-max, max) * 2.0).round() / 2.0;
                        replace(&mut settings.gun_offset[axis], value)
                    }
                    (SettingKey::PlayerName, SettingValue::Text(value)) => {
                        let value: String = value.trim().chars().take(16).collect();
                        !value.is_empty() && replace(&mut settings.player_name, value)
                    }
                    _ => false,
                };
                if changed {
                    settings.touch();
                }
            }
            _ => {}
        }
    }
}

fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

#[derive(Resource)]
pub struct PresentModeOverride(pub PresentMode);

pub(crate) fn apply_window_settings(
    settings: Res<frame::GameSettings>,
    present_override: Option<Res<PresentModeOverride>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut applied: Local<Option<(frame::DisplayResolution, bool, PresentMode)>>,
) {
    let present_mode = present_override.map_or_else(
        || {
            if settings.vsync {
                PresentMode::AutoVsync
            } else {
                PresentMode::AutoNoVsync
            }
        },
        |mode| mode.0,
    );
    let display = (settings.resolution, settings.fullscreen, present_mode);
    if applied.as_ref() == Some(&display) {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    // Fullscreen covers the display; there the resolution sets the render size.
    if !settings.fullscreen {
        window
            .resolution
            .set_physical_resolution(settings.resolution.width, settings.resolution.height);
    }
    window.mode = if settings.fullscreen {
        bevy::window::WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        bevy::window::WindowMode::Windowed
    };
    window.present_mode = present_mode;
    *applied = Some(display);
}

pub(crate) fn edit_player_name(
    mut keyboard: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut options: ResMut<OptionsState>,
    mut out: MessageWriter<UiIntent>,
) {
    let events: Vec<KeyboardInput> = keyboard.read().cloned().collect();
    let Some(mut buffer) = options.name_buffer.clone() else {
        return;
    };
    let mut changed = false;
    let mut commit = false;
    let mut cancel = false;
    for event in &events {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Character(text)
                if !keys.pressed(KeyCode::ControlLeft) && !keys.pressed(KeyCode::ControlRight) =>
            {
                for ch in text.chars().filter(|ch| !ch.is_control()) {
                    if buffer.chars().count() >= 16 {
                        break;
                    }
                    buffer.push(ch);
                    changed = true;
                }
            }
            Key::Backspace => {
                changed |= buffer.pop().is_some();
            }
            Key::Enter => commit = true,
            Key::Escape => cancel = true,
            _ => {}
        }
    }
    if changed {
        options.name_cursor = buffer.chars().count();
        options.touch();
    }
    if commit {
        out.write(UiIntent::CommitPlayerNameEdit(buffer.clone()));
    } else if cancel {
        out.write(UiIntent::CancelPlayerNameEdit);
    } else if changed {
        options.name_buffer = Some(buffer);
    }
}

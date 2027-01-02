use bevy::{
    input::ButtonState,
    input::InputSystems,
    input::gamepad::GamepadButton,
    input::keyboard::{Key, KeyCode, KeyboardInput, NativeKeyCode},
    input::mouse::{MouseButton, MouseMotion},
    input_focus::{FocusCause, InputFocus, InputFocusSystems},
    picking::{
        events::{Drag, Pointer, Press, Release},
        pointer::PointerButton,
    },
    prelude::*,
    text::{EditableText, FontCx, LayoutCx, TextCursorStyle, TextEdit, TextLayoutInfo},
    ui::{ComputedUiRenderTargetInfo, UiGlobalTransform},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowFocused},
};
use frame::{AppScreen, HasWorld};
use input_iw4::{SCRIPT_KEYNUM, cl_input_cmd, cl_key_event, command_names, key_up_command_id};
use net::{ClientActionInput, ClientSet, PresentedSnapshot, com_frame_time_msec, key_frame_msec};
use render_frontend::prepare::scene::world::WorldScene;
use ui::{MenuEnabled, UiLayer};

use crate::{
    BINDABLE_KEYS, ConsoleCommand, ConsoleEditor, ConsoleInputState, KeyBinds,
    binds::{BindInputs, host_keynum},
    is_bind_command,
    registry::ConsoleRegistry,
    suggest::{SuggestSpan, SuggestTone, suggestion_spans},
};

const EMBEDDED_FONT: &[u8] = include_bytes!("../assets/FreeMono.otf");
const PROMPT: &str = "> ";
const FONT_SIZE: f32 = 15.0;
const COLOR_BODY: Color = Color::srgb(0.82, 0.92, 0.82);

const COLOR_MATCHED: Color = Color::srgb(0.40, 0.48, 0.42);

const COLOR_REST_SELECTED: Color = Color::srgb(0.95, 0.78, 0.35);

const COLOR_REST_MUTED: Color = Color::srgb(0.48, 0.58, 0.50);
const COLOR_PANEL: Color = Color::srgba(0.02, 0.03, 0.04, 0.96);

const COLOR_SUGGEST_BG: Color = Color::srgb(0.02, 0.03, 0.04);

#[derive(Resource, Clone)]
pub struct ConsoleSettings {
    pub log_capacity: usize,

    pub height: f32,

    pub width: f32,
}

impl Default for ConsoleSettings {
    fn default() -> Self {
        Self {
            log_capacity: 12,
            height: 360.0,
            width: 780.0,
        }
    }
}

#[derive(Resource)]
pub struct ConsoleFont(pub Handle<Font>);

#[derive(Resource, Default)]
pub struct ConsoleCommandQueue(pub std::collections::VecDeque<ConsoleCommand>);

impl ConsoleCommandQueue {
    pub fn push_script(&mut self, script: &str) {
        self.0.extend(ConsoleCommand::parse_script(script));
    }
}

#[derive(Resource, Default)]
pub struct ConsoleDispatch {
    pub paused: bool,

    pub wait_remaining: f32,

    pub wait_world: bool,
    pub wait_world_elapsed: f32,

    pub wait_spawn: bool,
    pub wait_spawn_elapsed: f32,
    /// Seconds `wait spawn` has waited with the world already up: the
    /// player is held at class select, not by loading.
    pub wait_spawn_world_secs: f32,
    /// `wait spawn` already queued a default-class `spawn` for this wait.
    pub wait_spawn_nudged: bool,

    pub wait_spawn_admit: bool,

    pub pending_spawn_class: Option<String>,

    pub wait_torn: bool,
    pub wait_torn_elapsed: f32,

    pub wait_ambient: bool,
    pub wait_ambient_elapsed: f32,

    pub wait_move: Option<WaitMovePose>,
    pub wait_move_elapsed: f32,

    pub wait_playing: bool,
    pub wait_playing_elapsed: f32,

    pub wait_tick: Option<u32>,
    pub wait_tick_elapsed: f32,

    pub wait_alive: Option<(sim::ClientId, sim::LifeSequence)>,
    pub wait_alive_elapsed: f32,

    pub quit_jumps: u64,

    pub fifo_jumps: u64,
}

impl ConsoleDispatch {
    pub fn release(&mut self) {
        self.paused = false;
        self.wait_remaining = 0.0;
        self.wait_world = false;
        self.wait_spawn = false;
        self.wait_spawn_admit = false;
        self.pending_spawn_class = None;
        self.wait_torn = false;
        self.wait_ambient = false;
        self.wait_move = None;
        self.wait_playing = false;
        self.wait_tick = None;
        self.wait_alive = None;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WaitMovePose {
    pub client: sim::ClientId,
    pub origin: [f32; 3],
    pub angles: [f32; 3],
}

// A first load on a 4-core Mac compiles every pipeline the map needs and can
// take minutes.
const WAIT_WORLD_TIMEOUT_SECS: f32 = 600.0;

/// How long `wait spawn` lets class select sit, world loaded, before it
/// picks the default class itself.
const WAIT_SPAWN_CLASS_SECS: f32 = 8.0;

/// How long, world loaded, before `wait spawn` gives up on getting in.
const WAIT_SPAWN_GIVE_UP_SECS: f32 = 30.0;

/// How long `move` holds the console for its teleport to show.
const WAIT_MOVE_TIMEOUT_SECS: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WaitKind {
    Seconds(f32),
    Ticks(u32),
    World,
    Spawn,
    Torn,
    Ambient,
}

pub(crate) fn parse_wait_args(args: &[String]) -> WaitKind {
    match args.first().map(String::as_str) {
        Some(s) if s.eq_ignore_ascii_case("world") => WaitKind::World,
        Some(s) if s.eq_ignore_ascii_case("spawn") => WaitKind::Spawn,
        Some(s) if s.eq_ignore_ascii_case("torn") => WaitKind::Torn,
        Some(s) if s.eq_ignore_ascii_case("ambient") => WaitKind::Ambient,
        Some(s) if s.ends_with(['t', 'T']) && s[..s.len() - 1].parse::<u32>().is_ok() => {
            WaitKind::Ticks(s[..s.len() - 1].parse().unwrap_or(0))
        }
        other => {
            let secs = other
                .and_then(|s| s.trim_end_matches(['s', 'S']).parse::<f32>().ok())
                .unwrap_or(1.0)
                .clamp(0.0, WAIT_WORLD_TIMEOUT_SECS);
            WaitKind::Seconds(secs)
        }
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConsoleDispatchSet;

#[derive(Resource, Default)]
pub struct ConsoleState {
    pub open: bool,
    pub editor: ConsoleEditor,
    pub log: Vec<String>,

    pub history: Vec<String>,

    pub history_cursor: Option<usize>,

    pub history_draft: String,

    pub prompt_sel_n: usize,

    pub scroll_sel_n: usize,

    pub scroll_anchor: Option<usize>,

    pub scroll_focus: usize,

    pub scroll_gesture: bool,

    pub clipboard_write: Option<bool>,

    pub copy_source: Option<&'static str>,

    pub last_hit_x: Option<f32>,
    pub last_hit_y: Option<f32>,
    pub last_hit_char: Option<usize>,

    pub pending_feed: Option<String>,

    pub pending_os_paste: bool,

    pub feed_n: usize,

    pub clipboard_read: Option<&'static str>,
}

impl ConsoleState {
    pub fn echo(&mut self, line: impl Into<String>, capacity: usize) {
        self.log.push(line.into());
        if self.log.len() > capacity {
            let drop = self.log.len() - capacity;
            self.log.drain(0..drop);
        }
    }

    fn leave_history_browse(&mut self) {
        self.history_cursor = None;
        self.history_draft.clear();
    }

    fn history_recall(&mut self, older: bool) -> bool {
        if self.history.is_empty() {
            return false;
        }
        match self.history_cursor {
            None => {
                if !older || !self.editor.line.is_empty() {
                    return false;
                }
                self.history_draft = self.editor.line.clone();
                self.history_cursor = Some(self.history.len() - 1);
            }
            Some(index) => {
                if older {
                    if index == 0 {
                        return true;
                    }
                    self.history_cursor = Some(index - 1);
                } else if index + 1 >= self.history.len() {
                    let draft = std::mem::take(&mut self.history_draft);
                    self.history_cursor = None;
                    set_editor_line(&mut self.editor, &draft);
                    return true;
                } else {
                    self.history_cursor = Some(index + 1);
                }
            }
        }
        if let Some(index) = self.history_cursor {
            let line = self.history[index].clone();
            set_editor_line(&mut self.editor, &line);
        }
        true
    }
}

fn set_editor_line(editor: &mut ConsoleEditor, line: &str) {
    editor.line = line.to_owned();
    editor.caret = line.chars().count();
    editor.selected = 0;
}

#[derive(Component)]
struct ConsolePanel;

#[derive(Component)]
pub(crate) struct ConsoleLogText;

#[derive(Component)]
struct ConsoleInputText;

#[derive(Resource, Clone, Copy)]
struct ConsolePrompt(Entity);

#[derive(Resource, Clone, Copy)]
struct ConsoleLog(Entity);

#[derive(Resource, Default)]
struct GameplayGamepadState {
    held: u32,
    use_reload_down_msec: Option<i32>,
    /// The press already reloaded (nothing usable was in reach), so the
    /// release must not reload again.
    use_reload_sent: bool,
    /// X went down near something usable and `+usereload` is held back until
    /// the press outlasts `GAMEPAD_RELOAD_TAP_MSEC`, so a tap only reloads.
    use_reload_deferred: bool,
    /// Something usable (a weapon on the floor, a bomb site...) is in reach,
    /// so a press of X waits to tell a tap (reload) from a hold (use).
    usable_in_reach: bool,
    /// The look stick moved since the mouse last did: aim assist only helps a
    /// controller that is aiming.
    aiming_with_pad: bool,
}

#[derive(Component)]
struct ConsoleSuggestionText;

pub struct ConsolePlugin;

impl Plugin for ConsolePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                crate::debug_move::update_skate_overlay,
                crate::debug_move::update_faith_overlay,
                crate::debug_move::update_ssx_callouts,
                crate::physgun_beam::update_physgun_beams,
                crate::physgun_beam::update_physgun_hint,
                crate::web_line::update_web_line,
                crate::chute_line::update_chute_line,
                crate::rope_line::update_rope_line,
                crate::speed_lines::update_speed_lines,
                crate::portal_overlay::update_portal_overlay,
            )
                .in_set(ClientSet::Ui),
        );
        app.init_resource::<ConsoleSettings>()
            .init_resource::<ConsoleState>()
            .init_resource::<frame::SeenThroughWalls>()
            .init_resource::<frame::HudInputView>()
            .init_resource::<ConsoleInputState>()
            .init_resource::<KeyBinds>()
            .init_resource::<ConsoleCommandQueue>()
            .init_resource::<ConsoleDispatch>()
            .init_resource::<ConsoleRegistry>()
            .init_resource::<crate::ConsoleQueue>()
            .init_resource::<crate::ConsoleLine>()
            .init_resource::<crate::weapon_dispatch::WeaponArgCompletions>()
            .init_resource::<crate::user_settings::PendingMenuBinding>()
            .init_resource::<crate::user_settings::UserSettingsPersistence>()
            .init_resource::<GameplayGamepadState>()
            .init_resource::<frame::NativeGamepadInput>()
            .init_resource::<frame::NativeMouseInput>()
            .init_resource::<frame::ViewExtras>()
            .init_resource::<crate::extras::SavedPosition>()
            .init_resource::<crate::mod_menu::ModMenu>()
            .init_resource::<crate::trickshot_menu::TrickshotMenu>()
            .init_resource::<crate::sandbox_menu::SpawnMenu>()
            .init_resource::<crate::map_editor::Editor>()
            .init_resource::<crate::studio::Studio>()
            .init_resource::<crate::gungame::GunGameOrder>()
            .init_resource::<frame::EditorMode>()
            .init_resource::<crate::sandbox_menu::PadInjection>()
            .init_resource::<crate::sandbox_menu::SkinChoice>()
            .add_systems(
                PreUpdate,
                crate::binds::read_wheel.after(bevy::input::InputSystems),
            )
            .add_systems(
                Update,
                (
                    crate::sandbox_menu::route_sandbox_commands.after(ConsoleDispatchSet),
                    crate::sandbox_menu::type_spawn_menu_search,
                    crate::sandbox_menu::click_spawn_menu,
                    crate::sandbox_menu::context_spawn_menu,
                    crate::sandbox_menu::scroll_spawn_menu,
                    crate::sandbox_menu::carry_wheel,
                    crate::sandbox_menu::serve_npc_requests,
                    crate::sandbox_menu::follow_appearance,
                    crate::sandbox_menu::sync_skin,
                    crate::sandbox_menu::publish_wardrobe,
                    crate::sandbox_menu::draw_spawn_menu,
                    crate::sandbox_menu::paint_spawn_menu,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    crate::map_editor::drive_editor
                        .after(ConsoleDispatchSet)
                        .after(crate::sandbox_menu::route_sandbox_commands),
                    crate::map_editor::fly_editor_camera.after(crate::map_editor::drive_editor),
                    crate::map_editor::sync_ui_camera,
                    crate::map_editor::inject_clicks.after(crate::map_editor::drive_editor),
                    crate::map_editor::sync_map_lights.after(crate::map_editor::drive_editor),
                    crate::map_editor::sync_editor_names,
                    crate::map_editor::keep_watchers_in_place
                        .after(crate::map_editor::drive_editor),
                    crate::map_editor::start_thumbnails.after(crate::map_editor::drive_editor),
                    crate::map_editor::thumbs::bake_thumbnails
                        .after(crate::map_editor::start_thumbnails),
                    crate::map_editor::thumbs::shoot_prefab.after(crate::map_editor::drive_editor),
                ),
            )
            .add_systems(
                Update,
                (
                    crate::studio::route_studio_commands.after(ConsoleDispatchSet),
                    crate::gungame::route_gungame_commands.after(ConsoleDispatchSet),
                    crate::gungame::apply_gun_game_ladder,
                    crate::zombies_guns::apply_zombies_guns,
                    crate::mczombies::route_mczombies_commands.after(ConsoleDispatchSet),
                    crate::mczombies::update_zombies_hud,
                    crate::studio::drive_photo_mode
                        .after(crate::studio::route_studio_commands)
                        .after(crate::map_editor::drive_editor),
                    crate::studio::apply_environment.after(crate::studio::route_studio_commands),
                    crate::studio::update_weather
                        .after(crate::studio::apply_environment)
                        .after(crate::studio::drive_photo_mode),
                ),
            )
            .add_plugins(bevy_egui::EguiPlugin::default())
            .add_systems(Startup, crate::map_editor::setup_egui)
            .init_resource::<crate::map_editor::thumbs::ThumbBake>()
            .add_systems(
                bevy_egui::EguiPrimaryContextPass,
                (
                    crate::map_editor::editor_ui,
                    crate::studio::studio_ui,
                    crate::gungame::gungame_ui,
                    crate::zombies_guns::zombies_guns_ui,
                ),
            )
            .add_systems(
                Update,
                (
                    crate::sandbox_menu::hand_grab_input,
                    crate::sandbox_menu::physgun_turn,
                )
                    .chain()
                    .in_set(frame::ClientSet::Input)
                    .before(net::sample_client_input),
            )
            .add_systems(
                Update,
                (
                    crate::mod_menu::route_mod_menu_command.after(ConsoleDispatchSet),
                    crate::mod_menu::draw_mod_menu,
                    crate::trickshot_menu::route_trickshot_menu_command.after(ConsoleDispatchSet),
                    crate::trickshot_menu::draw_trickshot_menu,
                    crate::extras::route_extras_commands.after(ConsoleDispatchSet),
                    crate::outfits_cmd::route_outfit_commands.after(ConsoleDispatchSet),
                    crate::extras::sync_extras,
                    crate::extras::record_third_person,
                    crate::extras::mirror_prediction_tweaks,
                    crate::extras::route_trickshot_commands.after(ConsoleDispatchSet),
                )
                    .chain(),
            )
            .add_message::<ConsoleCommand>()
            .add_systems(Update, apply_ingame_menu_intents.after(ClientSet::Ui))
            .add_systems(
                Startup,
                (
                    setup_console,
                    crate::user_settings::load_user_settings,
                    crate::sandbox_menu::publish_wardrobe,
                )
                    .chain(),
            )
            .add_systems(PreUpdate, feed_console_keyboard.before(InputSystems))
            .add_systems(
                PreUpdate,
                (
                    crate::mac_gamepad::poll_native_gamepad,
                    crate::mac_gamepad::poll_native_mouse,
                )
                    .after(InputSystems),
            )
            .add_systems(
                PreUpdate,
                (
                    crate::sandbox_menu::inject_pad,
                    handle_console_input,
                    handle_scrollback_pointer,
                    copy_console_selection_on_release,
                    isolate_gameplay_input,
                    expire_pressed_inputs,
                    crate::mod_menu::drive_mod_menu,
                    crate::trickshot_menu::drive_trickshot_menu,
                    crate::trickshot_menu::pad_toggle_special,
                    crate::sandbox_menu::drive_spawn_menu,
                    crate::sandbox_menu::pad_spawn_menu,
                    crate::sandbox_menu::pad_sandbox_actions,
                    publish_client_action_input,
                    sync_cursor_grab,
                )
                    .chain()
                    .after(InputSystems)
                    .after(crate::mac_gamepad::poll_native_gamepad)
                    .after(crate::mac_gamepad::poll_native_mouse)
                    .after(InputFocusSystems::Dispatch),
            )
            .add_systems(
                Update,
                (
                    (
                        drain_startup_queue.before(dispatch_console_command),
                        dispatch_console_command.in_set(ConsoleDispatchSet),
                        handle_input_commands,
                        apply_console_os_paste,
                        crate::feature_dispatch::route_replay_commands,
                        crate::feature_dispatch::route_ui_commands,
                        screenshot_shortcut,
                        crate::feature_dispatch::route_capture_commands,
                        crate::feature_dispatch::route_state_dump_commands,
                        crate::feature_dispatch::route_hitvol_commands,
                        crate::feature_dispatch::route_debug_feature_commands,
                        crate::feature_dispatch::route_session_commands,
                        crate::feature_dispatch::resume_lifecycle_commands,
                        crate::class_dispatch::route_class_commands,
                        crate::class_dispatch::complete_pending_spawn,
                        crate::weapon_dispatch::clear_weapon_args_on_torn_down,
                        crate::weapon_dispatch::refresh_weapon_arg_completions,
                        crate::weapon_dispatch::route_weapon_commands,
                    )
                        .chain(),
                    (
                        (
                            crate::weapon_dispatch::echo_give_results,
                            crate::weapon_dispatch::echo_configuration_change_results,
                        )
                            .chain(),
                        crate::debug_move::route_debug_move_commands,
                        crate::debug_script_mover::route_debug_script_mover_commands,
                        crate::debug_draw_method::route_debug_draw_method_commands,
                        crate::debug_view_proj::route_view_proj_commands,
                        (
                            crate::debug_dof::route,
                            crate::debug_distortion::route,
                            crate::debug_glow::route,
                            crate::debug_vision::route,
                        )
                            .chain(),
                        crate::debug_fog::route,
                        crate::debug_smc::route_smc_enable_commands,
                        crate::debug_sm::route_sm_commands,
                        crate::debug_lod::route_lod_ramp_commands,
                        crate::debug_cg_gun::route_cg_gun_commands,
                        crate::debug_cl_yawspeed::route_cl_yawspeed_commands,
                        crate::debug_fx::route_debug_fx_commands,
                        crate::debug_fx_marks::route_fx_mark_commands,
                        crate::user_settings::consume_menu_binding,
                        crate::user_settings::sync_binding_view,
                        crate::user_settings::apply_master_volume,
                        crate::user_settings::sync_player_name,
                        crate::user_settings::save_user_settings,
                        update_console_ui,
                    )
                        .chain(),
                )
                    .chain()
                    .in_set(ClientSet::Diag),
            )
            .add_systems(
                Last,
                (
                    paint_scrollback_selection,
                    crate::feature_dispatch::exit_process,
                )
                    .chain(),
            );
        crate::diagnostics::register_diagnostics_mirror(app);
    }
}

fn screenshot_shortcut(
    binds: Res<KeyBinds>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    console: Res<ConsoleState>,
    view: Res<ui::BindingView>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut commands: MessageWriter<ConsoleCommand>,
) {
    if console.open
        || view.listening.is_some()
        || !window.single().is_ok_and(|window| window.focused)
    {
        return;
    }
    let inputs = BindInputs::new(&keys, &mouse);
    if binds
        .iter_all()
        .any(|(button, id)| id == ui::SCREENSHOT_BIND && inputs.just_pressed(button))
        && let Some(command) = ConsoleCommand::parse("screenshot")
    {
        commands.write(command);
    }
}

fn drain_startup_queue(
    mut startup: ResMut<crate::ConsoleQueue>,
    mut queue: ResMut<ConsoleCommandQueue>,
) {
    // A menu click's lines run next, ahead of what a `--cmds` script still
    // holds: otherwise a scripted test's click acts only after its `quit`.
    for command in startup.drain().into_iter().rev() {
        queue.0.push_front(command);
    }
}

fn isolate_gameplay_input(
    console: Res<ConsoleState>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: MessageReader<MouseMotion>,
) {
    if !console.open {
        return;
    }
    keys.reset_all();
    for _ in mouse.read() {}
}

fn publish_client_action_input(
    mut skate: ResMut<frame::SkateMode>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    gamepads: Query<(Entity, &Gamepad)>,
    mut motion: MessageReader<MouseMotion>,
    binds: Res<KeyBinds>,
    mut scripted: ResMut<ConsoleInputState>,
    console: Res<ConsoleState>,
    (menu, minecraft, mut faith, mut vehicle, mut ssx): (
        Res<MenuEnabled>,
        Option<Res<frame::MinecraftUi>>,
        Option<ResMut<frame::FaithMode>>,
        Option<ResMut<frame::VehicleMode>>,
        Option<ResMut<frame::SsxMode>>,
    ),
    mut hud_input: ResMut<frame::HudInputView>,
    settings: Res<frame::GameSettings>,
    mut out: ResMut<ClientActionInput>,
    mut gamepad_state: ResMut<GameplayGamepadState>,
    native_gamepad: Res<frame::NativeGamepadInput>,
    (
        native_mouse,
        mut raw_buttons,
        mut raw_watch,
        mut extras,
        mut prompt,
        windows,
        mod_menu,
        spawn_menu,
        trick_menu,
        presented,
        local,
        prepared_weapons,
        studio_block,
    ): (
        Res<frame::NativeMouseInput>,
        Local<ButtonInput<MouseButton>>,
        Local<RawMouseWatch>,
        ResMut<frame::ViewExtras>,
        Local<PromptDevice>,
        Query<&Window, With<PrimaryWindow>>,
        Res<crate::mod_menu::ModMenu>,
        Res<crate::sandbox_menu::SpawnMenu>,
        Res<crate::trickshot_menu::TrickshotMenu>,
        Res<net::PresentedSnapshot>,
        Res<net::LocalPresentClient>,
        Option<Res<assets::PreparedWeapons>>,
        (Res<crate::studio::Studio>, Res<crate::gungame::GunGameOrder>),
    ),
) {
    let studio_blocks = studio_block.0.blocks_input() || studio_block.1.editor_open;
    gamepad_state.usable_in_reach = presented
        .alive_player(local.0)
        .is_some_and(|ps| ps.cursor_hint != 0);
    // Either overlay menu (mod or trickshot) owns the keys and pad it reads.
    let overlay_open = mod_menu.open || trick_menu.open;
    let inventory_open = minecraft
        .as_ref()
        .is_some_and(|ui| ui.active && ui.inventory_open);
    skate.input_blocked = console.open || menu.0;
    if let Some(faith) = faith.as_deref_mut() {
        faith.input_blocked = console.open || menu.0 || overlay_open || spawn_menu.open;
    }
    if let Some(vehicle) = vehicle.as_deref_mut() {
        vehicle.input_blocked = console.open || menu.0 || overlay_open || spawn_menu.open;
    }
    if let Some(ssx) = ssx.as_deref_mut() {
        ssx.input_blocked = console.open || menu.0 || overlay_open || spawn_menu.open;
    }
    extras.gear_blocked = console.open || menu.0 || overlay_open || spawn_menu.open;
    // Elsewhere the board comes from the menus; the Minecraft world keeps J.
    if minecraft.as_ref().is_some_and(|ui| ui.active)
        && !skate.input_blocked
        && !inventory_open
        && keys.just_pressed(KeyCode::KeyJ)
    {
        skate.toggle_requested = true;
    }
    hud_input.menu_open = menu.0;
    // Prompts follow the device in hand: controller button names while the
    // pad is in use, the keyboard binds otherwise.
    let stick = |axis: [f32; 2]| Vec2::from_array(axis).length() > 0.4;
    if native_gamepad.buttons != 0
        || stick(native_gamepad.move_axis)
        || stick(native_gamepad.look_axis)
        || gamepads
            .iter()
            .any(|(_, pad)| pad.get_pressed().next().is_some())
    {
        prompt.pad = true;
    } else if keys.get_just_pressed().next().is_some()
        || mouse_buttons.get_just_pressed().next().is_some()
    {
        prompt.pad = false;
    }
    // JMOD_PAD_PROMPTS=1 pins controller prompts (for checking the icons
    // without a pad in hand).
    static FORCE_PAD_PROMPTS: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("JMOD_PAD_PROMPTS").is_some_and(|v| v == "1"));
    prompt.pad |= *FORCE_PAD_PROMPTS;
    // The HUD Style can pin keys (PC) or a console's buttons over the device.
    let shows_pad = settings.hud_shows_pad(prompt.pad);
    let prompt_key = (shows_pad, settings.hud_prompt_style(), settings.pad_layout);
    if prompt.last != Some(prompt_key) || (binds.is_changed() && !shows_pad) {
        prompt.last = Some(prompt_key);
        // The key bound to any of these commands, or the glyph of the
        // controller button the chosen layout gives them, which the HUD
        // draws as the console's icon.
        let name = |ids: &[u32]| {
            if shows_pad {
                pad_glyph(settings.pad_layout, ids).map(String::from)
            } else {
                binds.prompt_name(ids)
            }
        };
        hud_input.use_key = name(&[USE_RELOAD_COMMAND, ACTIVATE_COMMAND]);
        hud_input.reload_key = name(&[RELOAD_COMMAND, USE_RELOAD_COMMAND]);
        hud_input.jump_key = shows_pad.then(|| name(&[GOSTAND_COMMAND])).flatten();
        hud_input.grenade_keys = [name(&[FRAG_COMMAND]), name(&[SMOKE_COMMAND])];
        hud_input.action_slot_keys = core::array::from_fn(|index| name(&[15 + index as u32 * 2]));
        hud_input.command_keys = (1..input_iw4::INPUT_COMMAND_NAMES.len() as u32)
            .filter_map(|id| Some((input_iw4::command_name(id)?, name(&[id])?)))
            .collect();
    }
    out.gamepad_move = [0.0; 2];
    out.gamepad_look = [0.0; 2];
    out.frame_msec = key_frame_msec(time.delta_secs());
    out.now_msec = com_frame_time_msec(time.elapsed_secs());
    out.sensitivity = settings.sensitivity;
    if out.m_yaw == 0.0 {
        out.m_yaw = 0.022;
    }
    out.m_pitch = if settings.invert_mouse { -0.022 } else { 0.022 };
    if out.fov_scale == 0.0 {
        out.fov_scale = 1.0;
    }

    let now = out.now_msec;
    let frame = out.frame_msec;
    let pad_held_before = gamepad_state.held;
    publish_gamepad_input(
        &gamepads,
        &native_gamepad,
        console.open || menu.0 || spawn_menu.open || studio_blocks || keys.just_pressed(KeyCode::Escape),
        mod_menu.swallow | trick_menu.swallow | spawn_menu.pad_swallow,
        &settings,
        now,
        frame,
        &mut gamepad_state,
        &mut out,
    );
    // D-pad left inspects the weapon, as the I key does, unless action slot 3
    // (D-pad left's own slot) has something to switch to: every spawn sets it
    // to the underbarrel toggle, so only a gun with an underbarrel launcher
    // or shotgun keeps the press. NX1 raises its equipment there, so Future
    // Warfare keeps it.
    let pad_pressed = gamepad_state.held & !pad_held_before;
    if pad_pressed & (1 << GAMEPAD_DPAD_LEFT_INDEX) != 0
        && gamepad_state.held & (1 << GAMEPAD_LEFT_TRIGGER_INDEX) == 0
        && !overlay_open
        && !diag::edition::is_future_warfare()
        && presented
            .alive_player(local.0)
            .is_some_and(|ps| hud::action_slot_weapon(ps, 2, prepared_weapons.as_deref()).is_none())
    {
        extras.inspect_seq = extras.inspect_seq.wrapping_add(1);
    }

    if console.open
        || menu.0
        || spawn_menu.open
        || inventory_open
        || studio_blocks
        || keys.just_pressed(KeyCode::Escape)
    {
        out.mouse_x = 0.0;
        out.mouse_y = 0.0;
        for _ in motion.read() {}
        for key_num in 0..input_iw4::KEY_COUNT {
            if out.client.keys[key_num].down != 0 {
                cl_key_event(&mut out.client, key_num, false, now, frame);
            }
        }
        return;
    }

    // GameController's mouse is read straight from the device, so a window
    // snapper's event tap cannot hold the left button. It stops reporting while
    // the app is inactive, so only trust it with focus.
    let focused = windows.single().is_ok_and(|window| window.focused);
    let window_delta: Vec2 = motion.read().map(|ev| ev.delta).sum();
    let raw_mouse =
        if settings.raw_mouse && native_mouse.available && native_mouse.delivering && focused {
            raw_watch.trust(window_delta, native_mouse.delta)
        } else {
            *raw_watch = RawMouseWatch::default();
            false
        };
    raw_buttons.clear();
    if raw_mouse {
        for (button, down) in [
            (MouseButton::Left, native_mouse.left),
            (MouseButton::Right, native_mouse.right),
            (MouseButton::Middle, native_mouse.middle),
            (MouseButton::Back, mouse_buttons.pressed(MouseButton::Back)),
            (
                MouseButton::Forward,
                mouse_buttons.pressed(MouseButton::Forward),
            ),
        ] {
            if down {
                raw_buttons.press(button);
            } else {
                raw_buttons.release(button);
            }
        }
    } else {
        raw_buttons.reset_all();
    }
    let mouse_source: &ButtonInput<MouseButton> = if raw_mouse {
        &raw_buttons
    } else {
        &mouse_buttons
    };
    let inputs = BindInputs::new(&keys, mouse_source);
    for (button, id) in binds.iter() {
        // The wheel moves the prop being carried instead.
        if matches!(button, crate::binds::BindButton::Wheel(_))
            && inputs.mouse.pressed(MouseButton::Left)
            && presented.alive_player(local.0).is_some_and(|ps| ps.weapon == 0)
        {
            continue;
        }
        let key_num = host_keynum(button);
        if key_num >= input_iw4::KEY_COUNT {
            continue;
        }
        if overlay_open
            && matches!(button, crate::binds::BindButton::Key(key) if crate::mod_menu::menu_owns_key(key))
        {
            continue;
        }
        out.client.keys[key_num].binding = ads_bind(id, settings.ads_hold);
        if inputs.just_pressed(button) {
            out.pad_in_use = false;
            cl_key_event(&mut out.client, key_num, true, now, frame);
        }
        if inputs.just_released(button) {
            cl_key_event(&mut out.client, key_num, false, now, frame);
        } else if !inputs.just_pressed(button) {
            let pressed = inputs.pressed(button);
            let tracked = out.client.keys[key_num].down != 0;
            if pressed != tracked {
                cl_key_event(&mut out.client, key_num, pressed, now, frame);
            }
        }
    }

    let scripted_now: std::collections::BTreeSet<u32> = scripted.ids().collect();
    let down: Vec<u32> = scripted_now
        .difference(&out.scripted_ids)
        .copied()
        .collect();
    let up: Vec<u32> = out
        .scripted_ids
        .difference(&scripted_now)
        .copied()
        .collect();
    for id in down {
        let extra = now.wrapping_sub(frame as i32);
        let extra = if extra == 0 { -(frame as i32) } else { extra };
        cl_input_cmd(&mut out.client, id, SCRIPT_KEYNUM, extra, frame);
    }
    for id in up {
        if let Some(up_id) = key_up_command_id(id) {
            cl_input_cmd(&mut out.client, up_id, SCRIPT_KEYNUM, now, frame);
        }
    }
    out.scripted_ids = scripted_now;
    if let Some(vehicle) = vehicle.as_deref_mut() {
        // E's empty-handed pickup also holds Use, and is not for cars.
        vehicle.use_held = out
            .client
            .kb
            .activate
            .down
            .iter()
            .any(|key| *key != 0 && *key != crate::sandbox_menu::HAND_USE_KEY);
    }

    let (sx, sy) = scripted.take_mouse();
    let (rx, ry) = scripted.mouse_rate().unwrap_or((0.0, 0.0));
    out.mouse_x += sx + rx;
    out.mouse_y += sy + ry;
    let delta = if raw_mouse {
        Vec2::from_array(native_mouse.delta)
    } else {
        window_delta
    };
    // Free look (hold Left Alt): the mouse turns only the camera; the aim
    // stays put and the view springs back on release.
    let third_person = settings.third_person
        || skate.active
        || faith
            .as_deref()
            .is_some_and(|faith| faith.active && faith.third_person);
    if let Some(pinned) = extras.free_look_pinned {
        extras.free_look = pinned;
        out.mouse_x += delta.x;
        out.mouse_y += delta.y;
    } else if keys.pressed(KeyCode::AltLeft) && !overlay_open {
        let yaw_scale = settings.sensitivity * out.m_yaw * out.fov_scale;
        let pitch_scale = settings.sensitivity * out.m_pitch * out.fov_scale;
        // In third person the camera may go all the way round the player.
        let yaw = extras.free_look[0] - delta.x * yaw_scale;
        extras.free_look[0] = if third_person {
            (yaw + 180.0).rem_euclid(360.0) - 180.0
        } else {
            yaw.clamp(-120.0, 120.0)
        };
        extras.free_look[1] = (extras.free_look[1] + delta.y * pitch_scale).clamp(-70.0, 70.0);
    } else {
        out.mouse_x += delta.x;
        out.mouse_y += delta.y;
        let settle = (1.0 - time.delta_secs() * 12.0).max(0.0);
        extras.free_look = extras.free_look.map(|axis| axis * settle);
    }
    if keys.just_pressed(KeyCode::KeyI) && !overlay_open && !spawn_menu.open {
        extras.inspect_seq = extras.inspect_seq.wrapping_add(1);
    }
    if delta != Vec2::ZERO {
        gamepad_state.aiming_with_pad = false;
    } else if out.pad_deflection > 0.0 {
        gamepad_state.aiming_with_pad = true;
    }
}

/// Which device the HUD prompts describe, and what they were last built for.
#[derive(Default)]
struct PromptDevice {
    pad: bool,
    last: Option<(bool, u8, u8)>,
}

/// Falls back to window events for the rest of the session if the window
/// sees the mouse move while GameController reports nothing for a while
/// (e.g. the framework is not routing this device to us).
#[derive(Default)]
struct RawMouseWatch {
    silent_frames: u32,
    disabled: bool,
}

impl RawMouseWatch {
    const SILENT_LIMIT: u32 = 20;

    fn trust(&mut self, window_delta: Vec2, native_delta: [f32; 2]) -> bool {
        if native_delta != [0.0; 2] {
            if self.disabled {
                diag::info!(Input, "GCMouse movement resumed; using raw mouse events");
            }
            *self = Self::default();
        } else if self.disabled {
            return false;
        } else if window_delta != Vec2::ZERO {
            self.silent_frames += 1;
            if self.silent_frames >= Self::SILENT_LIMIT {
                self.disabled = true;
                diag::warn!(
                    Input,
                    "GCMouse silent while the window saw movement; using window mouse events"
                );
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
#[test]
fn raw_mouse_recovers_when_native_motion_resumes() {
    let mut watch = RawMouseWatch::default();
    for _ in 0..RawMouseWatch::SILENT_LIMIT {
        watch.trust(Vec2::X, [0.0; 2]);
    }
    assert!(!watch.trust(Vec2::X, [0.0; 2]));
    assert!(watch.trust(Vec2::X, [1.0, 0.0]));
    assert!(watch.trust(Vec2::ZERO, [0.0; 2]));
}

const GAMEPAD_KEYNUM_BASE: i32 = 200;
const SPEED_THROW_COMMAND: u32 = 13;
const TOGGLE_ADS_THROW_COMMAND: u32 = 57;

/// The "Aim Down Sight" option: route either ADS command to the hold form
/// (`+speed_throw`) or the retail press-to-toggle form (`+toggleads_throw`).
fn ads_bind(id: u32, hold: bool) -> u32 {
    match (id, hold) {
        (TOGGLE_ADS_THROW_COMMAND, true) => SPEED_THROW_COMMAND,
        (SPEED_THROW_COMMAND, false) => TOGGLE_ADS_THROW_COMMAND,
        _ => id,
    }
}
const GAMEPAD_TRIGGER_THRESHOLD: f32 = 0.25;
const ATTACK_COMMAND: u32 = 1;
const MELEE_COMMAND: u32 = 3;
const FRAG_COMMAND: u32 = 5;
const SMOKE_COMMAND: u32 = 7;
const STANCE_COMMAND: u32 = 23;
const GOSTAND_COMMAND: u32 = 25;
/// Console X is "tap to reload, hold to use": `+usereload` only reaches the
/// use paths, so it also pulses `+reload`. As in MW2 and IW4x
/// (`gpad_use_hold_time`, 250 ms): with nothing usable in reach the reload
/// starts on the press; near something usable only a release inside this
/// window reloads, and a longer hold uses it.
const GAMEPAD_RELOAD_TAP_MSEC: i32 = 250;
const USE_RELOAD_COMMAND: u32 = 11;
const RELOAD_COMMAND: u32 = 51;
const ACTIVATE_COMMAND: u32 = 49;

/// Bit indices of `GAMEPAD_ACTIONS` rows in `GameplayGamepadState::held`.
const GAMEPAD_LEFT_TRIGGER_INDEX: u32 = 5;
const GAMEPAD_DPAD_LEFT_INDEX: u32 = 8;

const GAMEPAD_ACTIONS: &[(GamepadButton, u32)] = &[
    (GamepadButton::RightTrigger2, 1),
    (GamepadButton::RightThumb, 3),
    (GamepadButton::RightTrigger, 5),
    (GamepadButton::LeftTrigger, 7),
    (GamepadButton::West, 11),
    (GamepadButton::LeftTrigger2, 13),
    (GamepadButton::DPadUp, 15),
    (GamepadButton::DPadDown, 17),
    (GamepadButton::DPadLeft, 19),
    (GamepadButton::DPadRight, 21),
    (GamepadButton::East, 23),
    (GamepadButton::South, 25),
    (GamepadButton::LeftThumb, 9),
    (GamepadButton::Select, 61),
    (GamepadButton::North, 66),
];

const NATIVE_GAMEPAD_ACTIONS: [u32; GAMEPAD_ACTIONS.len()] = [
    frame::GAMEPAD_RIGHT_TRIGGER,
    frame::GAMEPAD_RIGHT_THUMB,
    frame::GAMEPAD_RIGHT_SHOULDER,
    frame::GAMEPAD_LEFT_SHOULDER,
    frame::GAMEPAD_WEST,
    frame::GAMEPAD_LEFT_TRIGGER,
    frame::GAMEPAD_DPAD_UP,
    frame::GAMEPAD_DPAD_DOWN,
    frame::GAMEPAD_DPAD_LEFT,
    frame::GAMEPAD_DPAD_RIGHT,
    frame::GAMEPAD_EAST,
    frame::GAMEPAD_SOUTH,
    frame::GAMEPAD_LEFT_THUMB,
    frame::GAMEPAD_SELECT,
    frame::GAMEPAD_NORTH,
];

/// MW2's controller layouts (`frame::PAD_BUTTON_LAYOUTS`): the command a
/// `GAMEPAD_ACTIONS` button gives instead of its Default one.
fn pad_layout_command(layout: u8, button: GamepadButton, default: u32) -> u32 {
    let tactical = matches!(layout, 1 | 4);
    let lefty = layout == 2;
    let bumper_jumper = matches!(layout, 3 | 4);
    match button {
        GamepadButton::East if tactical => MELEE_COMMAND,
        GamepadButton::RightThumb if tactical => STANCE_COMMAND,
        GamepadButton::LeftTrigger2 if lefty => ATTACK_COMMAND,
        GamepadButton::RightTrigger2 if lefty => SPEED_THROW_COMMAND,
        GamepadButton::LeftTrigger if lefty => FRAG_COMMAND,
        GamepadButton::RightTrigger if lefty => SMOKE_COMMAND,
        GamepadButton::LeftTrigger if bumper_jumper => GOSTAND_COMMAND,
        GamepadButton::South if bumper_jumper => SMOKE_COMMAND,
        _ => default,
    }
}

/// The prompt glyph of the controller button that gives one of `ids` in
/// `layout`. X reloads with the command that also uses things.
fn pad_glyph(layout: u8, ids: &[u32]) -> Option<char> {
    let [west, up, down, left, right, south] = frame::PROMPT_GLYPHS;
    let [rb, lb, rt, lt, east, north, rs, ls] = frame::MORE_PROMPT_GLYPHS;
    let glyph = |button| {
        Some(match button {
            GamepadButton::West => west,
            GamepadButton::DPadUp => up,
            GamepadButton::DPadDown => down,
            GamepadButton::DPadLeft => left,
            GamepadButton::DPadRight => right,
            GamepadButton::South => south,
            GamepadButton::RightTrigger => rb,
            GamepadButton::LeftTrigger => lb,
            GamepadButton::RightTrigger2 => rt,
            GamepadButton::LeftTrigger2 => lt,
            GamepadButton::East => east,
            GamepadButton::North => north,
            GamepadButton::RightThumb => rs,
            GamepadButton::LeftThumb => ls,
            _ => return None,
        })
    };
    GAMEPAD_ACTIONS.iter().find_map(|&(button, default)| {
        ids.contains(&pad_layout_command(layout, button, default))
            .then(|| glyph(button))
            .flatten()
    })
}

/// Raw left and right sticks to (movement right/forward, look right/up, look
/// deflection), through the deadzones, stick layout, response curve and
/// inversion the Controller options set.
fn pad_sticks(left: Vec2, right: Vec2, settings: &frame::GameSettings) -> (Vec2, Vec2, f32) {
    let left = radial_deadzone(left, settings.pad_deadzone_left);
    let right = radial_deadzone(right, settings.pad_deadzone_right);
    let (movement, look) = match settings.pad_stick_layout {
        1 => (right, left),
        2 => (Vec2::new(right.x, left.y), Vec2::new(left.x, right.y)),
        3 => (Vec2::new(left.x, right.y), Vec2::new(right.x, left.y)),
        _ => (left, right),
    };
    let movement = shaped(movement, |d| d.powf(1.35));
    let deflection = look.length().min(1.0);
    let curve = settings.pad_curve;
    let mut look = shaped(look, |d| match curve {
        1 => d,
        2 => 1.0 - (1.0 - d) * (1.0 - d),
        _ => 0.35 * d + 0.65 * d * d * d,
    });
    if settings.pad_invert {
        look.y = -look.y;
    }
    (movement, look, deflection)
}

/// The stick rescaled so the deadzone's edge reads as zero.
fn radial_deadzone(stick: Vec2, deadzone: f32) -> Vec2 {
    let length = stick.length();
    if !length.is_finite() || length <= deadzone || length <= f32::EPSILON {
        return Vec2::ZERO;
    }
    let scaled = ((length.min(1.0) - deadzone) / (1.0 - deadzone).max(0.01)).min(1.0);
    stick / length * scaled
}

fn shaped(stick: Vec2, curve: impl Fn(f32) -> f32) -> Vec2 {
    let length = stick.length();
    if length <= f32::EPSILON {
        return Vec2::ZERO;
    }
    stick / length * curve(length.min(1.0))
}

fn publish_gamepad_input(
    gamepads: &Query<(Entity, &Gamepad)>,
    native: &frame::NativeGamepadInput,
    blocked: bool,
    swallow: u32,
    settings: &frame::GameSettings,
    now: i32,
    frame: u32,
    state: &mut GameplayGamepadState,
    out: &mut ClientActionInput,
) {
    out.pad_sensitivity = settings.pad_sensitivity;
    out.pad_ads_sensitivity = settings.pad_ads_sensitivity;
    out.pad_acceleration = settings.pad_acceleration;
    out.pad_aim_assist = if state.aiming_with_pad {
        settings.pad_aim_assist
    } else {
        0
    };
    out.pad_aim_strength = frame::PAD_AIM_ASSIST_STRENGTH_SCALE
        .get(usize::from(settings.pad_aim_strength))
        .copied()
        .unwrap_or(1.0);
    out.pad_deflection = 0.0;
    let ads_hold = settings.ads_hold;
    let layout = settings.pad_layout;
    if native.connected {
        if !blocked {
            let (movement, look, deflection) = pad_sticks(
                Vec2::from_array(native.move_axis),
                Vec2::from_array(native.look_axis),
                settings,
            );
            out.gamepad_move = movement.to_array();
            out.gamepad_look = look.to_array();
            out.pad_deflection = deflection;
        }
        let held = if blocked {
            0
        } else {
            NATIVE_GAMEPAD_ACTIONS
                .iter()
                .enumerate()
                .fold(0, |held, (index, button)| {
                    held | ((native.buttons & !swallow & button != 0) as u32) << index
                })
        };
        publish_gamepad_action_edges(held, ads_hold, layout, now, frame, state, out);
        return;
    }

    let selected = gamepads.iter().min_by_key(|(entity, _)| entity.to_bits());
    let gamepad = selected.map(|(_, gamepad)| gamepad).filter(|_| !blocked);
    if let Some(gamepad) = gamepad {
        let (movement, look, deflection) =
            pad_sticks(gamepad.left_stick(), gamepad.right_stick(), settings);
        out.gamepad_move = movement.to_array();
        out.gamepad_look = look.to_array();
        out.pad_deflection = deflection;
    }

    let mut held = 0u32;
    if let Some(gamepad) = gamepad {
        for (index, (button, _)) in GAMEPAD_ACTIONS.iter().enumerate() {
            if swallow & crate::mod_menu::gilrs_button_bit(*button) != 0 {
                continue;
            }
            let analog = gamepad.get(*button).unwrap_or(0.0);
            if gamepad.pressed(*button) || analog >= GAMEPAD_TRIGGER_THRESHOLD {
                held |= 1 << index;
            }
        }
    }
    publish_gamepad_action_edges(held, ads_hold, layout, now, frame, state, out);
}

fn publish_gamepad_action_edges(
    held: u32,
    ads_hold: bool,
    layout: u8,
    now: i32,
    frame: u32,
    state: &mut GameplayGamepadState,
    out: &mut ClientActionInput,
) {
    let pressed = held & !state.held;
    let released = state.held & !held;
    if pressed != 0 {
        out.pad_in_use = true;
    }
    for (index, (button, id)) in GAMEPAD_ACTIONS.iter().enumerate() {
        let id = &ads_bind(pad_layout_command(layout, *button, *id), ads_hold);
        let bit = 1 << index;
        let key = GAMEPAD_KEYNUM_BASE + index as i32;
        if *id != USE_RELOAD_COMMAND {
            if pressed & bit != 0 {
                cl_input_cmd(&mut out.client, *id, key, now, frame);
            }
            if released & bit != 0
                && let Some(up_id) = key_up_command_id(*id)
            {
                cl_input_cmd(&mut out.client, up_id, key, now, frame);
            }
        } else {
            // Hold X to use, tap X to reload: near something usable (a gun
            // on the floor, a bomb site) `+usereload` only goes out once the
            // press outlasts the tap window, so a tap never picks a gun up.
            let reload_key = GAMEPAD_KEYNUM_BASE + GAMEPAD_ACTIONS.len() as i32;
            let mut reload = false;
            if pressed & bit != 0 {
                state.use_reload_down_msec = Some(now);
                state.use_reload_sent = !state.usable_in_reach;
                state.use_reload_deferred = state.usable_in_reach;
                reload = state.use_reload_sent;
                if !state.use_reload_deferred {
                    cl_input_cmd(&mut out.client, *id, key, now, frame);
                }
            }
            let down_for = state
                .use_reload_down_msec
                .map(|down| now.wrapping_sub(down));
            if held & bit != 0
                && state.use_reload_deferred
                && down_for.is_some_and(|ms| ms >= GAMEPAD_RELOAD_TAP_MSEC)
            {
                state.use_reload_deferred = false;
                diag::event!(
                    Input,
                    Debug,
                    "pad_use_hold",
                    "pad X held {}ms: +usereload",
                    down_for.unwrap_or(0)
                );
                cl_input_cmd(&mut out.client, *id, key, now, frame);
            }
            if released & bit != 0 {
                let tapped = state
                    .use_reload_down_msec
                    .take()
                    .is_some_and(|down| now.wrapping_sub(down) < GAMEPAD_RELOAD_TAP_MSEC);
                reload |= tapped && !std::mem::take(&mut state.use_reload_sent);
                if std::mem::take(&mut state.use_reload_deferred) {
                    if reload {
                        diag::event!(
                            Input,
                            Debug,
                            "pad_use_hold",
                            "pad X tapped near a usable: reload only"
                        );
                    }
                } else if let Some(up_id) = key_up_command_id(*id) {
                    cl_input_cmd(&mut out.client, up_id, key, now, frame);
                }
            }
            if reload {
                cl_input_cmd(&mut out.client, RELOAD_COMMAND, reload_key, now, frame);
                cl_input_cmd(&mut out.client, RELOAD_COMMAND + 1, reload_key, now, frame);
            }
        }
    }
    state.held = held;
}

/// Hold the pointer for as long as gameplay owns it, and take it back whenever
/// the window does.
///
/// The grab is not ours alone to keep: a compositor drops the constraint when
/// the window loses focus, and `bevy_winit`
/// says as much — it re-requests the grab on every change to `CursorOptions`
/// precisely because its cache "can change through external means". Asking for
/// the mode we already hold is a no-op inside winit, so regaining focus first
/// releases the grab and lets the next frame take it again. Without that bounce
/// a window that came back from an alt-tab, an overview or a notification keeps
/// a `Locked` label over a pointer nothing is holding, and on a compositor that
/// only reports relative motion to a held pointer the view stops turning while
/// every key, and the console, still work.
///
/// Do not use `CursorEntered` for this. Locking/warping a pointer on macOS can
/// itself emit that event, which creates an unlock/relock loop and intermittent
/// mouse lag.
fn sync_cursor_grab(
    console: Res<ConsoleState>,
    spawn_menu: Res<crate::sandbox_menu::SpawnMenu>,
    editor: Res<crate::map_editor::Editor>,
    (studio, gungame): (Res<crate::studio::Studio>, Res<crate::gungame::GunGameOrder>),
    menu: Option<Res<MenuEnabled>>,
    minecraft: Option<Res<frame::MinecraftUi>>,
    screen: Option<Res<AppScreen>>,
    mut focused: MessageReader<WindowFocused>,
    mut windows: Query<(&mut Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut centred: Local<bool>,
) {
    let mut returned = false;
    for ev in focused.read() {
        returned |= ev.focused;
    }
    let menu_open = menu.map(|m| m.0).unwrap_or(false)
        || minecraft.is_some_and(|ui| ui.active && ui.inventory_open);
    let in_game = screen
        .as_ref()
        .is_some_and(|s| matches!(**s, AppScreen::InGame));
    let Ok((mut window, mut cursor)) = windows.single_mut() else {
        return;
    };
    // macOS Locked detaches the mouse system-wide and the warp below moves the
    // pointer onto this window, so only hold it while the window has focus:
    // another app in front keeps a free mouse.
    let grab = if editor.active {
        window.focused && (editor.flying || editor.orbit.is_some()) && !console.open
    } else if studio.photo.is_some() {
        window.focused && studio.photo_flying() && !console.open
    } else if studio.wants_pointer() || gungame.editor_open {
        false
    } else {
        window.focused && in_game && !console.open && !menu_open && !spawn_menu.open
    };
    let want = if grab {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    if returned && want != CursorGrabMode::None && cursor.grab_mode == want {
        // Drop it visibly held but actually loose, and re-take it next frame.
        // The cursor stays hidden across the gap, so the player sees nothing.
        cursor.grab_mode = CursorGrabMode::None;
        *centred = false;
        return;
    }
    if cursor.grab_mode != want {
        // macOS Locked only detaches the cursor from the mouse; it stays frozen
        // where it was. Parked over the menu bar, Dock or title bar, a click
        // enters a modal tracking loop that stalls the frame and swallows
        // key-ups. Warp it to the centre first, and lock on the next frame:
        // winit's warp re-attaches the cursor, so it must not land after the
        // lock.
        // The editor catches the mouse where it is: moving it to the centre
        // would turn the view.
        if want == CursorGrabMode::Locked && !*centred && !editor.active && studio.photo.is_none() {
            let centre = Vec2::new(window.width(), window.height()) * 0.5;
            window.set_cursor_position(Some(centre));
            cursor.visible = false;
            *centred = true;
            return;
        }
        cursor.grab_mode = want;
        cursor.visible = want == CursorGrabMode::None;
        *centred = false;
        let grab_label = if grab { "locked" } else { "none" };
        diag::event!(Input, Debug, "cursor", "cursor grab={grab_label}");
    }
}

fn setup_console(
    mut commands: Commands,
    mut fonts: ResMut<Assets<Font>>,
    settings: Res<ConsoleSettings>,
    mut registry: ResMut<ConsoleRegistry>,
    mut binds: ResMut<KeyBinds>,
    weapon_completions: Res<crate::weapon_dispatch::WeaponArgCompletions>,
) {
    binds.apply_defaults();
    if registry.resolve("hold").is_none() {
        registry.register(
            crate::CommandSpec::new("hold")
                .usage("hold <+input> — keep an input active until release")
                .arg(crate::StaticCompleter::new(command_names())),
        );
    }
    if registry.resolve("press").is_none() {
        registry.register(
            crate::CommandSpec::new("press")
                .usage("press <+input> [seconds] — hold an input, then release it")
                .arg(crate::StaticCompleter::new(command_names())),
        );
    }
    if registry.resolve("mousemove").is_none() {
        registry.register(
            crate::CommandSpec::new("mousemove")
                .usage("mousemove <dx> [dy] — inject one-shot mouse pixels into CL_MouseMove"),
        );
    }
    if registry.resolve("mouserate").is_none() {
        registry.register(
            crate::CommandSpec::new("mouserate")
                .usage("mouserate <dx> [dy] — add mouse pixels every frame until mouserate 0"),
        );
    }
    if registry.resolve("release").is_none() {
        registry.register(
            crate::CommandSpec::new("release")
                .usage("release <+input|all> — stop a held console input")
                .arg(crate::StaticCompleter::new(command_names().chain(["all"]))),
        );
    }
    if registry.resolve("bind").is_none() {
        registry.register(
            crate::CommandSpec::new("bind")
                .usage("bind [key] [command] — set or list key binds")
                .arg(crate::StaticCompleter::new(BINDABLE_KEYS.iter().copied()))
                .arg(crate::StaticCompleter::new(
                    command_names().chain(["screenshot"]),
                )),
        );
    }
    if registry.resolve("unbind").is_none() {
        registry.register(
            crate::CommandSpec::new("unbind")
                .usage("unbind <key> — clear a key bind")
                .arg(crate::StaticCompleter::new(BINDABLE_KEYS.iter().copied())),
        );
    }
    if registry.resolve("unbindall").is_none() {
        registry.register(
            crate::CommandSpec::new("unbindall").usage("unbindall — clear every key bind"),
        );
    }
    if registry.resolve("binddefaults").is_none() {
        registry.register(
            crate::CommandSpec::new("binddefaults")
                .usage("binddefaults — restore the default control script"),
        );
    }
    if registry.resolve("con_toggle").is_none() {
        registry.register(
            crate::CommandSpec::new("con_toggle")
                .usage("con_toggle — open/close the overlay (debug; not a retail name)"),
        );
    }
    if registry.resolve("con_feed").is_none() {
        registry.register(
            crate::CommandSpec::new("con_feed")
                .usage("con_feed <text> — inject KeyboardInput.text (debug; not OS winit)"),
        );
    }
    if registry.resolve("con_paste").is_none() {
        registry.register(
            crate::CommandSpec::new("con_paste")
                .usage("con_paste — insert OS clipboard into the prompt (debug)"),
        );
    }

    let presets: Vec<String> = ui::default_presets()
        .iter()
        .map(|preset| preset.name.to_owned())
        .collect();
    if registry.resolve("class").is_none() {
        registry.register(
            crate::CommandSpec::new("class")
                .usage("class [name|index] — list presets, or select one for spawn")
                .arg(crate::StaticCompleter::new(presets.clone())),
        );
    }
    registry.register(
        crate::CommandSpec::new("mark")
            .usage("mark <label> — log a monotonic engine timestamp for external timing"),
    );
    if registry.resolve("spawn").is_none() {
        registry.register(
            crate::CommandSpec::new("spawn")
                .usage("spawn [name|index] — Equip the selected class and enter the match")
                .arg(crate::StaticCompleter::new(presets)),
        );
    }
    crate::weapon_dispatch::register_weapon_commands(&mut registry, &weapon_completions);
    crate::debug_move::register_debug_move_commands(&mut registry);
    crate::sandbox_menu::register_sandbox_commands(&mut registry);
    crate::debug_script_mover::register_debug_script_mover_commands(&mut registry);
    crate::debug_draw_method::register_debug_draw_method_commands(&mut registry);
    crate::debug_view_proj::register_view_proj_commands(&mut registry);
    crate::debug_dof::register(&mut registry);
    crate::debug_glow::register(&mut registry);
    crate::debug_vision::register(&mut registry);
    crate::debug_distortion::register(&mut registry);
    crate::debug_fog::register(&mut registry);
    crate::studio::register(&mut registry);
    crate::gungame::register(&mut registry);
    crate::mczombies::register(&mut registry);
    crate::debug_smc::register_smc_enable_commands(&mut registry);
    crate::debug_sm::register_sm_commands(&mut registry);
    crate::debug_lod::register_lod_ramp_commands(&mut registry);
    crate::debug_cg_gun::register_cg_gun_commands(&mut registry);
    crate::debug_cl_yawspeed::register_cl_yawspeed_command(&mut registry);
    crate::debug_fx::register_debug_fx_commands(&mut registry);
    crate::debug_fx_marks::register_fx_mark_commands(&mut registry);
    binds.apply_defaults();

    let maps = assets::games_root_from_env()
        .map(|root| assets::list_mp_maps(&root))
        .unwrap_or_default();
    crate::feature_dispatch::register_feature_commands(&mut registry, &maps);
    let font = fonts.add(Font::from_bytes(EMBEDDED_FONT.to_vec()));
    commands.insert_resource(ConsoleFont(font.clone()));

    let mut prompt_entity = None;
    let mut log_entity = None;
    commands
        .spawn((
            ConsolePanel,
            UiLayer::Overlay,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(12),
                bottom: px(12),
                width: px(settings.width),
                height: px(settings.height),
                padding: UiRect::all(px(12)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL),
            GlobalZIndex(20_000),
            ZIndex(100),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: px(12),
                    right: px(12),
                    top: px(12),
                    bottom: px(36),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::End,
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|clip| {
                    log_entity = Some(
                        clip.spawn((
                            ConsoleLogText,
                            Text::new(""),
                            TextFont {
                                font: font.clone().into(),
                                font_size: FontSize::Px(FONT_SIZE),
                                ..default()
                            },
                            TextColor(COLOR_BODY),
                            TextCursorStyle {
                                color: Color::NONE,
                                selection_color: Color::srgba(0.35, 0.55, 0.85, 0.45),
                                unfocused_selection_color: Color::srgba(0.35, 0.55, 0.85, 0.45),
                                selected_text_color: None,
                            },
                        ))
                        .id(),
                    );
                });

            panel.spawn((
                ConsoleSuggestionText,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(12),
                    bottom: px(36),
                    padding: UiRect::axes(px(0), px(2)),
                    ..default()
                },
                BackgroundColor(COLOR_SUGGEST_BG),
                Visibility::Hidden,
                Text::new(""),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(FONT_SIZE),
                    ..default()
                },
                TextColor(COLOR_REST_MUTED),
            ));
            panel
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: px(12),
                    right: px(12),
                    bottom: px(12),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(4),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Text::new(PROMPT),
                        TextFont {
                            font: font.clone().into(),
                            font_size: FontSize::Px(FONT_SIZE),
                            ..default()
                        },
                        TextColor(COLOR_BODY),
                    ));
                    prompt_entity = Some(
                        row.spawn((
                            ConsoleInputText,
                            EditableText {
                                allow_newlines: false,
                                visible_lines: Some(1.0),
                                ..default()
                            },
                            TextLayout::no_wrap(),
                            TextFont {
                                font: font.clone().into(),
                                font_size: FontSize::Px(FONT_SIZE),
                                ..default()
                            },
                            TextColor(COLOR_BODY),
                            TextCursorStyle {
                                color: COLOR_BODY,
                                selection_color: Color::srgba(0.35, 0.55, 0.85, 0.45),
                                unfocused_selection_color: Color::srgba(0.35, 0.55, 0.85, 0.2),
                                selected_text_color: None,
                            },
                            Node {
                                flex_grow: 1.0,
                                min_width: px(8),
                                height: px(20),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                        ))
                        .id(),
                    );
                });
        });
    commands.insert_resource(ConsolePrompt(prompt_entity.expect("console prompt entity")));
    commands.insert_resource(ConsoleLog(log_entity.expect("console log entity")));
    crate::debug_move::spawn_showpos_hud(&mut commands, font.clone());
    crate::physgun_beam::spawn_physgun_beams(&mut commands, font.clone());
    crate::web_line::spawn_web_line(&mut commands);
    crate::studio::spawn_weather_overlay(&mut commands);
    crate::mczombies::spawn_zombies_hud(&mut commands, font.clone());
    crate::chute_line::spawn_chute_line(&mut commands);
    crate::rope_line::spawn_rope_line(&mut commands);
    crate::speed_lines::spawn_speed_lines(&mut commands);
    crate::portal_overlay::spawn_portal_overlay(&mut commands, font.clone());
    crate::mod_menu::spawn_mod_menu(&mut commands, font.clone());
    crate::trickshot_menu::spawn_trickshot_menu(&mut commands, font.clone());
    crate::sandbox_menu::spawn_spawn_menu(&mut commands, font);
}

fn is_console_input(word: &str) -> bool {
    is_bind_command(word)
}

fn expire_pressed_inputs(time: Res<Time>, mut inputs: ResMut<ConsoleInputState>) {
    inputs.tick(time.delta_secs());
}

fn handle_input_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut inputs: ResMut<ConsoleInputState>,
    mut binds: ResMut<KeyBinds>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
) {
    for command in events.read() {
        let mut command = command.clone();
        if matches!(command.name.as_str(), "hold" | "press" | "release")
            && command
                .args
                .first()
                .is_some_and(|arg| matches!(arg.as_str(), "+actionslot" | "-actionslot"))
            && command.args.len() >= 2
        {
            let slot = command.args.remove(1);
            command.args[0].push(' ');
            command.args[0].push_str(&slot);
        } else if matches!(command.name.as_str(), "+actionslot" | "-actionslot")
            && command.args.len() == 1
        {
            command.name.push(' ');
            command.name.push_str(&command.args[0]);
            command.args.clear();
        }

        match command.name.as_str() {
            name if name.starts_with('+') && is_console_input(name) => {
                inputs.hold(name);
            }
            name if let Some(action) = name.strip_prefix('-') => {
                let plus = format!("+{action}");
                if is_console_input(&plus) {
                    inputs.release(&plus);
                }
            }
            "hold" => match command.args.as_slice() {
                [input] if is_console_input(input) => {
                    inputs.hold(input);
                    console.echo(format!("held: {input}"), settings.log_capacity);
                }
                _ => console.echo("usage: hold <+input>", settings.log_capacity),
            },
            "press" => match command.args.as_slice() {
                [input, rest @ ..] if is_console_input(input) => {
                    let seconds = rest
                        .first()
                        .and_then(|s| s.trim_end_matches(['s', 'S']).parse::<f32>().ok())
                        .unwrap_or(crate::PRESS_SECONDS)
                        .clamp(0.0, 60.0);
                    inputs.press(input, seconds);
                    console.echo(
                        format!("pressed: {input} ({seconds:.2}s)"),
                        settings.log_capacity,
                    );
                }
                _ => console.echo("usage: press <+input> [seconds]", settings.log_capacity),
            },
            "mousemove" => match command.args.as_slice() {
                [dx] => match dx.parse::<f32>() {
                    Ok(x) => {
                        inputs.queue_mouse(x, 0.0);
                        console.echo(format!("mousemove {x} 0"), settings.log_capacity);
                    }
                    Err(_) => console.echo("usage: mousemove <dx> [dy]", settings.log_capacity),
                },
                [dx, dy] => match (dx.parse::<f32>(), dy.parse::<f32>()) {
                    (Ok(x), Ok(y)) => {
                        inputs.queue_mouse(x, y);
                        console.echo(format!("mousemove {x} {y}"), settings.log_capacity);
                    }
                    _ => console.echo("usage: mousemove <dx> [dy]", settings.log_capacity),
                },
                _ => console.echo("usage: mousemove <dx> [dy]", settings.log_capacity),
            },
            "mouserate" => match command.args.as_slice() {
                [dx] => match dx.parse::<f32>() {
                    Ok(x) => {
                        inputs.set_mouse_rate(x, 0.0);
                        console.echo(format!("mouserate {x} 0"), settings.log_capacity);
                    }
                    Err(_) => console.echo("usage: mouserate <dx> [dy]", settings.log_capacity),
                },
                [dx, dy] => match (dx.parse::<f32>(), dy.parse::<f32>()) {
                    (Ok(x), Ok(y)) => {
                        inputs.set_mouse_rate(x, y);
                        console.echo(format!("mouserate {x} {y}"), settings.log_capacity);
                    }
                    _ => console.echo("usage: mouserate <dx> [dy]", settings.log_capacity),
                },
                _ => console.echo("usage: mouserate <dx> [dy]", settings.log_capacity),
            },
            "release" => match command.args.as_slice() {
                [input] if input == "all" => {
                    inputs.clear();
                    console.echo("held inputs cleared", settings.log_capacity);
                }
                [input] if is_console_input(input) => {
                    inputs.release(input);
                    console.echo(format!("released: {input}"), settings.log_capacity);
                }
                _ => console.echo("usage: release <+input|all>", settings.log_capacity),
            },
            "bind" => match command.args.as_slice() {
                [] => {
                    let mut lines = binds.list_lines();
                    lines.extend(binds.sandbox_lines());
                    if lines.is_empty() {
                        console.echo("no binds", settings.log_capacity);
                    } else {
                        for line in lines {
                            console.echo(line, settings.log_capacity);
                        }
                    }
                }
                args => match binds.apply_script(&format!(
                    "bind {}",
                    args.iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                )) {
                    echoes if !echoes.is_empty() => {
                        for line in echoes {
                            console.echo(line, settings.log_capacity);
                        }
                    }
                    _ => {}
                },
            },
            "unbind" => {
                for line in binds.apply_script(&format!("unbind {}", command.args.join(" "))) {
                    console.echo(line, settings.log_capacity);
                }
            }
            "unbindall" => {
                binds.clear_all();
                console.echo("unbindall", settings.log_capacity);
            }
            "binddefaults" => {
                binds.apply_defaults();
                console.echo("restored default binds", settings.log_capacity);
            }

            "con_toggle" => {
                console.open = !console.open;
                let line = if console.open {
                    "console open"
                } else {
                    "console closed"
                };
                console.echo(line, settings.log_capacity);
            }
            "con_feed" => {
                let text = command.args.join(" ");
                if text.is_empty() {
                    console.echo("usage: con_feed <text>", settings.log_capacity);
                } else {
                    console.pending_feed = Some(text);
                }
            }
            "con_paste" => {
                console.pending_os_paste = true;
            }
            _ => {}
        }
    }
}

fn feed_console_keyboard(
    mut state: ResMut<ConsoleState>,
    mut writer: MessageWriter<KeyboardInput>,
    window: Query<Entity, With<PrimaryWindow>>,
) {
    state.feed_n = 0;
    let Some(text) = state.pending_feed.take() else {
        return;
    };
    if !state.open {
        return;
    }
    let Ok(window) = window.single() else {
        return;
    };
    state.feed_n = text.chars().count();
    for ch in text.chars() {
        let logical = Key::Character(ch.to_string().into());
        let commit = Some(ch.to_string().into());
        writer.write(KeyboardInput {
            key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
            logical_key: logical.clone(),
            state: ButtonState::Pressed,
            text: commit,
            repeat: false,
            window,
        });
        writer.write(KeyboardInput {
            key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
            logical_key: logical,
            state: ButtonState::Released,
            text: None,
            repeat: false,
            window,
        });
    }
}

fn apply_console_os_paste(
    mut state: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut clipboard: ResMut<Clipboard>,
    mut font_cx: ResMut<FontCx>,
    mut layout_cx: ResMut<LayoutCx>,
    prompt: Option<Res<ConsolePrompt>>,
    mut editables: Query<&mut EditableText, With<ConsoleInputText>>,
) {
    state.clipboard_read = None;
    if !state.pending_os_paste {
        return;
    }
    state.pending_os_paste = false;
    if !state.open {
        state.echo("con_paste: console closed", settings.log_capacity);
        return;
    }
    let Some(entity) = prompt.map(|p| p.0) else {
        return;
    };
    let Ok(mut editable) = editables.get_mut(entity) else {
        return;
    };
    let mut read = clipboard.fetch_text();
    match read.poll_result() {
        Some(Ok(text)) if text.is_empty() => {
            state.clipboard_read = Some("empty");
            state.echo("clipboard empty", settings.log_capacity);
        }
        Some(Ok(text)) => {
            let n = text.chars().count();
            state.clipboard_read = Some("ok");
            editable.queue_edit(TextEdit::Insert(text.into()));
            apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
            sanitize_prompt_newlines(&mut editable);
            sync_editor_from_widget(&mut state.editor, &editable);
            state.echo(format!("pasted {n} chars"), settings.log_capacity);
        }
        Some(Err(error)) => {
            state.clipboard_read = Some("err");
            state.echo(
                format!("clipboard read failed: {error}"),
                settings.log_capacity,
            );
        }
        None => {
            state.clipboard_read = Some("pending");
            state.echo("clipboard read pending", settings.log_capacity);
        }
    }
}

fn handle_console_input(
    keys: Res<ButtonInput<KeyCode>>,
    logical_keys: Res<ButtonInput<Key>>,
    mut events: MessageReader<KeyboardInput>,
    mut state: ResMut<ConsoleState>,
    registry: Res<ConsoleRegistry>,
    settings: Res<ConsoleSettings>,
    mut queue: ResMut<ConsoleCommandQueue>,
    mut clipboard: ResMut<Clipboard>,
    mut font_cx: ResMut<FontCx>,
    mut layout_cx: ResMut<LayoutCx>,
    mut focus: ResMut<InputFocus>,
    prompt: Option<Res<ConsolePrompt>>,
    mut editables: Query<&mut EditableText, With<ConsoleInputText>>,
) {
    let prompt_entity = prompt.map(|p| p.0);
    if keys.just_pressed(KeyCode::Backquote) {
        state.open = !state.open;
        if let Some(entity) = prompt_entity
            && let Ok(mut editable) = editables.get_mut(entity)
        {
            editable.pending_edits.clear();
        }
        sync_prompt_focus(
            state.open,
            prompt_entity,
            &mut focus,
            &mut editables,
            &mut state.editor,
        );
        if !state.open {
            clear_scrollback_selection(&mut state);
        }
        return;
    }
    if !state.open {
        clear_scrollback_selection(&mut state);
        return;
    }

    let Some(prompt_entity) = prompt_entity else {
        return;
    };
    if focus.get() != Some(prompt_entity) {
        focus.set(prompt_entity, FocusCause::Navigated);
    }
    let Ok(mut editable) = editables.get_mut(prompt_entity) else {
        return;
    };

    let control = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight)
        || logical_keys.pressed(Key::Control);

    let mut want_close = false;
    let mut want_clear = false;
    let mut want_home = false;
    let mut want_end = false;
    let mut want_kill_word = false;
    let mut want_tab = false;
    let mut want_submit = false;
    let mut arrow_up = false;
    let mut arrow_down = false;

    for event in events.read().filter(|event| event.state.is_pressed()) {
        if control {
            match event.key_code {
                KeyCode::KeyW => {
                    want_kill_word = true;
                    continue;
                }
                KeyCode::KeyU => {
                    want_clear = true;
                    continue;
                }
                KeyCode::KeyA => {
                    want_home = true;
                    continue;
                }
                KeyCode::KeyE => {
                    want_end = true;
                    continue;
                }

                _ => {}
            }
        }

        match &event.logical_key {
            Key::Escape => want_close = true,
            Key::ArrowUp => arrow_up = true,
            Key::ArrowDown => arrow_down = true,
            Key::Tab => want_tab = true,
            Key::Enter => want_submit = true,
            _ => {}
        }
    }

    if want_close {
        state.open = false;
        editable.pending_edits.clear();
        focus.clear();
        return;
    }

    editable
        .pending_edits
        .retain(|edit| !is_widget_edit_console_override(edit));

    if want_clear {
        editable.clear();
        state.editor.line.clear();
        state.editor.caret = 0;
        state.editor.selected = 0;
        state.leave_history_browse();
        return;
    }
    if want_home {
        editable.queue_edit(TextEdit::LineStart(false));
    }
    if want_end {
        editable.queue_edit(TextEdit::LineEnd(false));
    }

    apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
    sanitize_prompt_newlines(&mut editable);
    apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
    sync_editor_from_widget(&mut state.editor, &editable);

    if want_kill_word {
        state.editor.kill_word();
        state.leave_history_browse();
        write_widget_from_editor(&mut editable, &state.editor);
        apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
        sync_editor_from_widget(&mut state.editor, &editable);
    }

    if arrow_up {
        if (state.history_cursor.is_some() || state.editor.line.is_empty())
            && state.history_recall(true)
        {
            write_widget_from_editor(&mut editable, &state.editor);
            apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
        } else {
            let len = console_suggestions(&state, &registry).len();
            if len > 0 {
                state.editor.selected = (state.editor.selected + 1) % len;
            }
        }
    } else if arrow_down {
        if state.history_cursor.is_some() {
            state.history_recall(false);
            write_widget_from_editor(&mut editable, &state.editor);
            apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
        } else {
            let len = console_suggestions(&state, &registry).len();
            if len > 0 {
                state.editor.selected = (state.editor.selected + len - 1) % len;
            }
        }
    }

    if want_tab {
        let suggestions = console_suggestions(&state, &registry);
        if state.editor.accept(&suggestions) {
            state.leave_history_browse();
            write_widget_from_editor(&mut editable, &state.editor);
            apply_prompt_edits(&mut editable, &mut font_cx, &mut layout_cx, &mut clipboard);
            sync_editor_from_widget(&mut state.editor, &editable);
        }
    }

    if want_submit {
        if state.history_cursor.is_none() {
            let suggestions = console_suggestions(&state, &registry);
            if !suggestions.is_empty() {
                state.editor.accept_on_submit(&suggestions);
            }
        }
        let line = state.editor.take();
        state.leave_history_browse();
        editable.clear();
        if line.trim().is_empty() {
            return;
        }
        state.echo(format!("> {line}"), settings.log_capacity);
        if state.history.last() != Some(&line) {
            state.history.push(line.clone());
            if state.history.len() > 100 {
                state.history.remove(0);
            }
        }
        for command in ConsoleCommand::parse_script(&line) {
            if command.name == "help" {
                for line in registry.help_lines() {
                    state.echo(line, settings.log_capacity);
                }
            } else if command.name == "clear" {
                state.log.clear();
            } else if registry.resolve(&command.name).is_none() {
                state.echo(
                    format!("unknown command `{}`", command.name),
                    settings.log_capacity,
                );
            } else {
                let mut command = command;
                command.interactive = true;
                queue.0.push_back(command);
            }
        }
    }
}

fn copy_console_selection_on_release(
    mut releases: MessageReader<Pointer<Release>>,
    prompt: Query<&EditableText, With<ConsoleInputText>>,
    mut state: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut clipboard: ResMut<Clipboard>,
) {
    state.clipboard_write = None;
    state.copy_source = None;
    if !state.open {
        state.prompt_sel_n = 0;
        clear_scrollback_selection(&mut state);
        return;
    }
    let Ok(editable) = prompt.single() else {
        return;
    };
    state.prompt_sel_n = editable
        .editor()
        .selected_text()
        .map(|s| s.chars().count())
        .unwrap_or(0);
    if let Some(anchor) = state.scroll_anchor {
        state.scroll_sel_n = crate::input::selection_len(anchor, state.scroll_focus);
    } else {
        state.scroll_sel_n = 0;
    }
    let primary_up = releases
        .read()
        .any(|release| release.button == PointerButton::Primary);
    if !primary_up {
        return;
    }
    let scroll_gesture = state.scroll_gesture;
    state.scroll_gesture = false;
    let result = if scroll_gesture {
        let joined = state.log.join("\n");
        let selected = state.scroll_anchor.and_then(|anchor| {
            let slice = crate::input::slice_char_range(&joined, anchor, state.scroll_focus);
            (!slice.is_empty()).then_some(slice.to_owned())
        });
        crate::input::copy_prompt_selection(selected.as_deref(), |text| {
            clipboard.set_text(text).map_err(|error| error.to_string())
        })
    } else {
        crate::input::copy_prompt_selection(editable.editor().selected_text(), |text| {
            clipboard.set_text(text).map_err(|error| error.to_string())
        })
    };
    let source = if scroll_gesture { "scroll" } else { "prompt" };
    match &result {
        crate::input::PromptCopy::Copied => {
            state.clipboard_write = Some(true);
            state.copy_source = Some(source);
        }
        crate::input::PromptCopy::Failed(_) => {
            state.clipboard_write = Some(false);
            state.copy_source = Some(source);
        }
        crate::input::PromptCopy::Ignored => {}
    }
    if let Some(line) = crate::input::copy_prompt_echo(&result) {
        state.echo(line, settings.log_capacity);
    }
}

fn handle_scrollback_pointer(
    mut presses: MessageReader<Pointer<Press>>,
    mut drags: MessageReader<Pointer<Drag>>,
    prompt: Option<Res<ConsolePrompt>>,
    log: Option<Res<ConsoleLog>>,
    mut state: ResMut<ConsoleState>,
    ui_scale: Res<UiScale>,
    log_layout: Query<
        (
            &ComputedNode,
            &ComputedUiRenderTargetInfo,
            &UiGlobalTransform,
            &TextLayoutInfo,
            &ChildOf,
        ),
        With<ConsoleLogText>,
    >,
) {
    if !state.open {
        return;
    }
    let Some(log_entity) = log.map(|l| l.0) else {
        return;
    };
    let prompt_entity = prompt.map(|p| p.0);

    let Ok((node, target, transform, layout, log_parent)) = log_layout.get(log_entity) else {
        return;
    };
    let clip_entity = log_parent.0;
    let on_log = |entity: Entity| entity == log_entity || entity == clip_entity;
    let joined = state.log.join("\n");
    for press in presses.read() {
        if press.button != PointerButton::Primary {
            continue;
        }
        if Some(press.entity) == prompt_entity {
            clear_scrollback_selection(&mut state);
            continue;
        }
        if !on_log(press.entity) {
            continue;
        }
        let Some(local) = pointer_to_text_local(
            transform,
            node,
            target,
            ui_scale.0,
            press.pointer_location.position,
        ) else {
            continue;
        };
        state.scroll_gesture = true;
        match press.count {
            2 => {
                let Some((_, _, ch)) = hit_scrollback_cell(&joined, layout, local) else {
                    continue;
                };
                record_scroll_hit(&mut state, local, ch);
                let (lo, hi) = crate::input::word_bounds(&joined, ch);
                state.scroll_anchor = Some(lo);
                state.scroll_focus = hi;
            }
            n if n >= 3 => {
                let Some((row, _, ch)) = hit_scrollback_cell(&joined, layout, local) else {
                    continue;
                };
                record_scroll_hit(&mut state, local, ch);
                let cells = scrollback_cells(&joined, layout);
                let runs = scrollback_runs(layout);
                match crate::input::line_char_range(&cells, &runs, row) {
                    Some((lo, hi)) => {
                        state.scroll_anchor = Some(lo);
                        state.scroll_focus = hi;
                    }
                    None => continue,
                }
            }
            _ => {
                let Some((_, _, ch)) = hit_scrollback_cell(&joined, layout, local) else {
                    continue;
                };
                record_scroll_hit(&mut state, local, ch);
                state.scroll_anchor = Some(ch);
                state.scroll_focus = ch;
            }
        }
        state.scroll_sel_n = state
            .scroll_anchor
            .map(|anchor| crate::input::selection_len(anchor, state.scroll_focus))
            .unwrap_or(0);
    }
    if !state.scroll_gesture {
        return;
    }
    for drag in drags.read() {
        if drag.button != PointerButton::Primary || !on_log(drag.entity) {
            continue;
        }
        let Some(local) = pointer_to_text_local(
            transform,
            node,
            target,
            ui_scale.0,
            drag.pointer_location.position,
        ) else {
            continue;
        };
        let Some((_, _, ch)) = hit_scrollback_cell(&joined, layout, local) else {
            continue;
        };
        record_scroll_hit(&mut state, local, ch);
        state.scroll_focus = ch;
        state.scroll_sel_n = state
            .scroll_anchor
            .map(|anchor| crate::input::selection_len(anchor, ch))
            .unwrap_or(0);
    }
}

fn paint_scrollback_selection(
    state: Res<ConsoleState>,
    ui_scale: Res<UiScale>,
    mut logs: Query<
        (
            &mut TextLayoutInfo,
            &ComputedNode,
            &ComputedUiRenderTargetInfo,
        ),
        With<ConsoleLogText>,
    >,
) {
    let Ok((mut layout, node, target)) = logs.single_mut() else {
        return;
    };
    layout.selection_rects.clear();
    let Some(anchor) = state.scroll_anchor else {
        return;
    };
    let (lo, hi) = crate::input::ordered_char_range(anchor, state.scroll_focus);
    if lo == hi {
        return;
    }
    let joined = state.log.join("\n");

    let cells = scrollback_cells(&joined, &layout);
    let runs = scrollback_runs(&layout);
    let text_right = runs.iter().map(|run| run.2).fold(0.0_f32, f32::max);
    let panel_right = node.content_box().width() * target.scale_factor() / ui_scale.0;
    let block_right = text_right.max(panel_right);
    layout.selection_rects =
        crate::input::cell_rects_for_char_range(lo, hi, &cells, &runs, block_right)
            .into_iter()
            .map(|(x0, y0, x1, y1)| Rect::new(x0, y0, x1, y1))
            .collect();
}

fn pointer_to_text_local(
    transform: &UiGlobalTransform,
    node: &ComputedNode,
    target: &ComputedUiRenderTargetInfo,
    ui_scale: f32,
    pointer: Vec2,
) -> Option<Vec2> {
    transform.try_inverse().map(|inverse| {
        inverse.transform_point2(pointer * target.scale_factor() / ui_scale)
            - node.content_box().min
    })
}

fn hit_scrollback_cell(
    text: &str,
    layout: &TextLayoutInfo,
    local: Vec2,
) -> Option<(usize, usize, usize)> {
    let cells = scrollback_cells(text, layout);
    let runs = scrollback_runs(layout);
    let (row, col) = crate::input::hit_scroll_cell(&cells, &runs, (local.x, local.y))?;
    let ch = crate::input::cell_char_index(&cells, &runs, row, col)?;
    Some((row, col, ch))
}

fn scrollback_cells(text: &str, layout: &TextLayoutInfo) -> Vec<crate::input::ScrollCell> {
    let mapped = crate::input::map_glyphs_to_chars(text, layout.glyphs.len());
    layout
        .glyphs
        .iter()
        .zip(mapped)
        .map(|(glyph, ch)| (glyph.line_index, ch))
        .collect()
}

fn scrollback_runs(layout: &TextLayoutInfo) -> Vec<crate::input::RunBounds> {
    layout
        .run_geometry
        .iter()
        .map(|run| {
            (
                run.bounds.min.x,
                run.bounds.min.y,
                run.bounds.max.x,
                run.bounds.max.y,
            )
        })
        .collect()
}

fn record_scroll_hit(state: &mut ConsoleState, local: Vec2, ch: usize) {
    state.last_hit_x = Some(local.x);
    state.last_hit_y = Some(local.y);
    state.last_hit_char = Some(ch);
}

fn clear_scrollback_selection(state: &mut ConsoleState) {
    state.scroll_anchor = None;
    state.scroll_focus = 0;
    state.scroll_sel_n = 0;
    state.scroll_gesture = false;
}

fn is_widget_edit_console_override(edit: &TextEdit) -> bool {
    matches!(
        edit,
        TextEdit::Up(_) | TextEdit::Down(_) | TextEdit::SelectAll | TextEdit::CollapseSelection
    )
}

fn apply_prompt_edits(
    editable: &mut EditableText,
    font_cx: &mut FontCx,
    layout_cx: &mut LayoutCx,
    clipboard: &mut Clipboard,
) {
    if editable.pending_edits.is_empty() && editable.pending_paste.is_none() {
        return;
    }
    editable.apply_pending_edits(&mut *font_cx, &mut layout_cx.0, clipboard, |_| true);
}

fn sanitize_prompt_newlines(editable: &mut EditableText) {
    let value = editable.value().to_string();
    if !value.bytes().any(|b| b == b'\n' || b == b'\r') {
        return;
    }
    let cleaned = crate::input::normalize_command_paste(&value);
    editable.clear();
    editable.editor.set_text(&cleaned);
    editable.queue_edit(TextEdit::TextEnd(false));
}

fn sync_editor_from_widget(editor: &mut ConsoleEditor, editable: &EditableText) {
    let line = editable.value().to_string();
    let byte = editable.editor().raw_selection().focus().index();
    editor.caret = line
        .char_indices()
        .take_while(|(index, _)| *index < byte)
        .count();
    editor.line = line;
}

fn write_widget_from_editor(editable: &mut EditableText, editor: &ConsoleEditor) {
    editable.clear();
    editable.editor.set_text(&editor.line);
    editable.queue_edit(TextEdit::TextStart(false));
    for _ in 0..editor.caret {
        editable.queue_edit(TextEdit::Right(false));
    }
}

fn sync_prompt_focus(
    open: bool,
    prompt_entity: Option<Entity>,
    focus: &mut InputFocus,
    editables: &mut Query<&mut EditableText, With<ConsoleInputText>>,
    editor: &mut ConsoleEditor,
) {
    let Some(entity) = prompt_entity else {
        return;
    };
    if open {
        focus.set(entity, FocusCause::Navigated);
        if let Ok(mut editable) = editables.get_mut(entity) {
            write_widget_from_editor(&mut editable, editor);
        }
    } else {
        if focus.get() == Some(entity) {
            focus.clear();
        }
        if let Ok(editable) = editables.get_mut(entity) {
            sync_editor_from_widget(editor, &editable);
        }
    }
}

fn world_is_torn(has_world: Option<&HasWorld>, scene: Option<&WorldScene>) -> bool {
    !has_world.is_some_and(|h| h.0) && !scene.is_some_and(|s| s.spawned)
}

fn promote_interactive_interrupt(
    waiting: bool,
    queue: &mut ConsoleCommandQueue,
    dispatch: &mut ConsoleDispatch,
) {
    if !waiting {
        return;
    }
    let Some(idx) = queue.0.iter().position(|cmd| {
        cmd.interactive && matches!(cmd.name.as_str(), "quit" | "exit" | "disconnect")
    }) else {
        return;
    };
    let Some(cmd) = queue.0.remove(idx) else {
        return;
    };
    let name = cmd.name.clone();
    queue.0.push_front(cmd);
    dispatch.release();
    dispatch.fifo_jumps = dispatch.fifo_jumps.saturating_add(1);
    if matches!(name.as_str(), "quit" | "exit") {
        dispatch.quit_jumps = dispatch.quit_jumps.saturating_add(1);
    }
    diag::info!(
        Console,
        "fifo: interactive jump `{name}` — released FIFO hold (jumps={})",
        dispatch.fifo_jumps
    );
}

fn abort_script_on_wait_timeout(
    kind: &str,
    detail: &str,
    queue: &mut ConsoleCommandQueue,
    console: &mut ConsoleState,
    capacity: usize,
) {
    let before = queue.0.len();
    queue
        .0
        .retain(|cmd| matches!(cmd.name.as_str(), "quit" | "exit" | "finish_run"));
    let kept = queue.0.len();
    let dropped = before - kept;
    let msg = format!(
        "{kind}: timed out after {WAIT_WORLD_TIMEOUT_SECS:.0}s ({detail}) — \
         script aborted, {dropped} queued commands dropped, kept exit={kept}"
    );
    diag::warn!(Console, "{msg}");
    console.echo(msg, capacity);
}

fn dispatch_console_command(
    (time, real_time, pause): (Res<Time>, Res<Time<Real>>, Option<Res<net::SoloPause>>),
    registry: Res<ConsoleRegistry>,
    mut dispatch: ResMut<ConsoleDispatch>,
    mut queue: ResMut<ConsoleCommandQueue>,
    mut submitted: MessageWriter<ConsoleCommand>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    scene: Option<Res<WorldScene>>,
    screen: Option<Res<AppScreen>>,
    has_world: Option<Res<HasWorld>>,
    ambient_booted: Option<Res<audio::MapAmbientBooted>>,
    presented: Option<Res<PresentedSnapshot>>,
    (authority, clock): (
        Option<Res<net::AuthorityWorld>>,
        Option<Res<net::AuthorityClock>>,
    ),
    local: Option<Res<net::LocalPresentClient>>,
    mut mark_sequence: Local<u64>,
) {
    let capacity = settings.log_capacity;

    let waiting = dispatch.paused
        || dispatch.wait_world
        || dispatch.wait_spawn
        || dispatch.wait_spawn_admit
        || dispatch.wait_torn
        || dispatch.wait_ambient
        || dispatch.wait_move.is_some()
        || dispatch.wait_playing
        || dispatch.wait_tick.is_some()
        || dispatch.wait_alive.is_some()
        || dispatch.wait_remaining > 0.0;
    if waiting
        && let Some(index) = queue.0.iter().position(|cmd| {
            cmd.interactive && matches!(cmd.name.as_str(), "dump" | "clip" | "screenshot")
        })
        && let Some(command) = queue.0.remove(index)
    {
        diag::info!(
            Console,
            "fifo: interactive diagnostic `{}` — hold preserved",
            command.name
        );
        submitted.write(command);
        return;
    }
    promote_interactive_interrupt(waiting, &mut queue, &mut dispatch);
    if dispatch.paused {
        return;
    }
    if dispatch.wait_world {
        if scene.as_ref().is_some_and(|s| s.spawned) {
            dispatch.wait_world = false;
            diag::info!(
                Console,
                "wait world: spawned after {:.1}s",
                dispatch.wait_world_elapsed
            );
        } else {
            dispatch.wait_world_elapsed += time.delta_secs();
            if dispatch.wait_world_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_world = false;
                abort_script_on_wait_timeout(
                    "wait world",
                    "spawned=false",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if dispatch.wait_spawn_admit {
        dispatch.wait_spawn_elapsed += time.delta_secs();
        if dispatch.wait_spawn_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
            dispatch.wait_spawn_admit = false;
            dispatch.pending_spawn_class = None;
            abort_script_on_wait_timeout(
                "spawn",
                "class select never allowed",
                &mut queue,
                &mut console,
                capacity,
            );
        } else {
            return;
        }
    }
    if dispatch.wait_spawn {
        if screen
            .as_ref()
            .is_some_and(|s| matches!(**s, AppScreen::InGame))
        {
            dispatch.wait_spawn = false;
            dispatch.wait_spawn_world_secs = 0.0;
            dispatch.wait_spawn_nudged = false;
            diag::info!(
                Console,
                "wait spawn: InGame after {:.1}s",
                dispatch.wait_spawn_elapsed
            );
        } else {
            dispatch.wait_spawn_elapsed += time.delta_secs();
            if scene.as_ref().is_some_and(|s| s.spawned) {
                dispatch.wait_spawn_world_secs += time.delta_secs();
            }
            // The world is up but the player never got in: class select is
            // waiting. Pick the default class once, then wait again; if that
            // does not get the player in either, give up instead of hanging.
            if dispatch.wait_spawn_world_secs >= WAIT_SPAWN_CLASS_SECS && !dispatch.wait_spawn_nudged {
                dispatch.wait_spawn = false;
                dispatch.wait_spawn_nudged = true;
                diag::warn!(
                    Console,
                    "wait spawn: world up {:.0}s but not InGame — picking the default class",
                    dispatch.wait_spawn_world_secs
                );
                for cmd in ConsoleCommand::parse_script("spawn; wait spawn").into_iter().rev() {
                    queue.0.push_front(cmd);
                }
                return;
            }
            if dispatch.wait_spawn_world_secs >= WAIT_SPAWN_GIVE_UP_SECS {
                dispatch.wait_spawn = false;
                dispatch.wait_spawn_world_secs = 0.0;
                dispatch.wait_spawn_nudged = false;
                abort_script_on_wait_timeout(
                    "wait spawn",
                    "world up but never InGame, even after picking a class",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else if dispatch.wait_spawn_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_spawn = false;
                abort_script_on_wait_timeout(
                    "wait spawn",
                    "screen not InGame",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if dispatch.wait_ambient {
        if ambient_booted.as_ref().is_some_and(|b| b.0) {
            dispatch.wait_ambient = false;
            diag::info!(
                Console,
                "wait ambient: MapAmbientBooted after {:.1}s",
                dispatch.wait_ambient_elapsed
            );
        } else {
            dispatch.wait_ambient_elapsed += time.delta_secs();
            if dispatch.wait_ambient_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_ambient = false;
                abort_script_on_wait_timeout(
                    "wait ambient",
                    "MapAmbientBooted=0",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if dispatch.wait_torn {
        if world_is_torn(has_world.as_deref(), scene.as_deref()) {
            dispatch.wait_torn = false;
            diag::info!(
                Console,
                "wait torn: hold after {:.1}s",
                dispatch.wait_torn_elapsed
            );
        } else {
            dispatch.wait_torn_elapsed += time.delta_secs();
            if dispatch.wait_torn_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_torn = false;
                abort_script_on_wait_timeout(
                    "wait torn",
                    "HasWorld or scene.spawned still set",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    // A teleport's wait belongs to the match it was made in: out of the
    // match there is no pose to match, and the console must not stay held.
    if dispatch.wait_move.is_some()
        && !screen
            .as_ref()
            .is_some_and(|s| matches!(**s, AppScreen::InGame))
    {
        dispatch.wait_move = None;
        diag::info!(Console, "wait move: left the match — released");
    }
    if let Some(pose) = dispatch.wait_move {
        let matched = presented
            .as_ref()
            .is_some_and(|p| crate::debug_move::presented_matches_move(p, pose));
        if matched {
            dispatch.wait_move = None;
            diag::info!(
                Console,
                "wait move: presented pose after {:.1}s",
                dispatch.wait_move_elapsed
            );
        } else {
            dispatch.wait_move_elapsed += time.delta_secs();
            // A teleport shows within a few frames. Past that the pose will
            // not match (the player looked away, moved or died), so give up
            // and let the rest of the queue run: every menu row is a console
            // command, and a held queue leaves every menu dead.
            if dispatch.wait_move_elapsed >= WAIT_MOVE_TIMEOUT_SECS {
                dispatch.wait_move = None;
                diag::warn!(
                    Console,
                    "wait move: pose not matched after {WAIT_MOVE_TIMEOUT_SECS:.0}s — released"
                );
            } else {
                return;
            }
        }
    }
    if dispatch.wait_playing {
        if authority
            .as_ref()
            .is_some_and(|w| w.0.phase() == sim::MatchPhase::Playing)
        {
            dispatch.wait_playing = false;
            diag::info!(
                Console,
                "wait playing: Playing after {:.1}s",
                dispatch.wait_playing_elapsed
            );
        } else {
            dispatch.wait_playing_elapsed += time.delta_secs();
            if dispatch.wait_playing_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_playing = false;
                abort_script_on_wait_timeout(
                    "wait playing",
                    "match phase still not Playing",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if let Some((client, life)) = dispatch.wait_alive {
        let alive = authority
            .as_ref()
            .and_then(|w| w.0.client_meta(client))
            .is_some_and(|m| m.lifecycle == sim::ClientLifecycle::Alive && m.life_sequence != life);
        if alive {
            dispatch.wait_alive = None;
            diag::info!(
                Console,
                "force_spawn: Alive after {:.1}s",
                dispatch.wait_alive_elapsed
            );
        } else {
            dispatch.wait_alive_elapsed += time.delta_secs();
            if dispatch.wait_alive_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_alive = None;
                abort_script_on_wait_timeout(
                    "force_spawn",
                    "no newer life became Alive",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if let Some(until) = dispatch.wait_tick {
        let now = clock.as_ref().map(|c| c.tick);
        if now.is_some_and(|now| now.wrapping_sub(until) < u32::MAX / 2) {
            dispatch.wait_tick = None;
            diag::info!(
                Console,
                "wait ticks: tick {until} after {:.1}s",
                dispatch.wait_tick_elapsed
            );
        } else {
            dispatch.wait_tick_elapsed += time.delta_secs();
            if dispatch.wait_tick_elapsed >= WAIT_WORLD_TIMEOUT_SECS {
                dispatch.wait_tick = None;
                abort_script_on_wait_timeout(
                    "wait ticks",
                    "authority clock did not reach the tick",
                    &mut queue,
                    &mut console,
                    capacity,
                );
            } else {
                return;
            }
        }
    }
    if dispatch.wait_remaining > 0.0 {
        // Photo mode stops the game clock; a script's waits keep counting.
        let still = crate::studio::photo_active() || pause.is_some_and(|pause| pause.paused);
        let delta = if still { real_time.delta_secs() } else { time.delta_secs() };
        dispatch.wait_remaining = (dispatch.wait_remaining - delta).max(0.0);
        return;
    }
    if let Some(command) = queue.0.pop_front() {
        if registry.resolve(&command.name).is_none() {
            let message = format!("unknown command `{}`", command.name);
            diag::warn!(Console, "{message}");
            console.echo(message, capacity);
            return;
        }
        let sync = !command.background
            && matches!(
                command.name.as_str(),
                "map" | "map_restart" | "disconnect" | "demo" | "play" | "spawn"
            );
        if command.background
            && matches!(
                command.name.as_str(),
                "map" | "map_restart" | "disconnect" | "demo" | "play" | "spawn"
            )
        {
            diag::info!(Console, "{} &: async — FIFO not blocked", command.name);
        }

        if sync {
            match command.name.as_str() {
                "disconnect" => {
                    dispatch.paused = true;
                    dispatch.wait_torn = true;
                    dispatch.wait_torn_elapsed = 0.0;
                    diag::info!(Console, "disconnect: sync until torn hold");
                }
                "spawn" => {}
                _ => {
                    dispatch.paused = true;
                    dispatch.wait_world = true;
                    dispatch.wait_world_elapsed = 0.0;
                    diag::info!(Console, "{}: sync until scene.spawned", command.name);
                }
            }
        }
        if command.name == "mark" {
            if command.args.len() != 1
                || !command.args[0]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                || command.args[0].is_empty()
            {
                console.echo("usage: mark <label> (letters, digits, _, ., -)", capacity);
                return;
            }
            *mark_sequence += 1;
            let ns = diag::process_elapsed_ns();
            let label = &command.args[0];

            let rss = assets::process_resident_bytes()
                .map(|bytes| format!(" rss_mib={}", bytes >> 20))
                .unwrap_or_default();
            let heap = diag::process_live_heap_bytes()
                .map(|bytes| format!(" heap_mib={}", bytes >> 20))
                .unwrap_or_default();
            let facts = mark_match_facts(
                authority.as_deref(),
                clock.as_deref(),
                presented.as_deref(),
                local.as_deref(),
            );
            let line = format!(
                "benchmark-mark: pid={} seq={} ns={ns} label={label}{rss}{heap}{facts}",
                std::process::id(),
                *mark_sequence
            );
            perf::benchmark_mark(label, *mark_sequence, ns as u64);
            diag::info!(Console, "{line}");
            println!("{line}");
            console.echo(line, capacity);
            return;
        }
        if command.name == "wait" {
            match parse_wait_args(&command.args) {
                WaitKind::World => {
                    if scene.as_ref().is_some_and(|s| s.spawned) {
                        diag::info!(Console, "wait world: already spawned");
                    } else {
                        dispatch.wait_world = true;
                        dispatch.wait_world_elapsed = 0.0;
                        diag::info!(Console, "wait world: until scene.spawned");
                    }
                }
                WaitKind::Spawn => {
                    if screen
                        .as_ref()
                        .is_some_and(|s| matches!(**s, AppScreen::InGame))
                    {
                        diag::info!(Console, "wait spawn: already InGame");
                    } else {
                        dispatch.wait_spawn = true;
                        dispatch.wait_spawn_elapsed = 0.0;
                        if !dispatch.wait_spawn_nudged {
                            dispatch.wait_spawn_world_secs = 0.0;
                        }
                        diag::info!(Console, "wait spawn: until AppScreen::InGame");
                    }
                }
                WaitKind::Torn => {
                    if world_is_torn(has_world.as_deref(), scene.as_deref()) {
                        diag::info!(Console, "wait torn: already hold");
                    } else {
                        dispatch.wait_torn = true;
                        dispatch.wait_torn_elapsed = 0.0;
                        diag::info!(Console, "wait torn: until HasWorld=0 and scene.spawned=0");
                    }
                }
                WaitKind::Ambient => {
                    if ambient_booted.as_ref().is_some_and(|b| b.0) {
                        diag::info!(Console, "wait ambient: already MapAmbientBooted");
                    } else {
                        dispatch.wait_ambient = true;
                        dispatch.wait_ambient_elapsed = 0.0;
                        diag::info!(Console, "wait ambient: until MapAmbientBooted");
                    }
                }
                WaitKind::Ticks(n) => match clock.as_ref() {
                    Some(clock) => {
                        dispatch.wait_tick = Some(clock.tick.wrapping_add(n));
                        dispatch.wait_tick_elapsed = 0.0;
                        diag::info!(Console, "wait: {n} ticks from tick {}", clock.tick);
                    }
                    None => {
                        let msg = format!("wait: {n}t needs an authority clock; not holding");
                        diag::warn!(Console, "{msg}");
                        console.echo(msg, capacity);
                    }
                },
                WaitKind::Seconds(secs) => {
                    dispatch.wait_remaining = secs;
                    diag::info!(Console, "wait: {secs:.1}s");
                }
            }
            return;
        }
        submitted.write(command);
    }
}

fn mark_match_facts(
    authority: Option<&net::AuthorityWorld>,
    clock: Option<&net::AuthorityClock>,
    presented: Option<&PresentedSnapshot>,
    local: Option<&net::LocalPresentClient>,
) -> String {
    let Some(authority) = authority else {
        return String::new();
    };
    let board = authority.0.clients_scoreboard();
    let alive = board
        .iter()
        .filter(|(_, m)| m.lifecycle == sim::ClientLifecycle::Alive)
        .count();
    let kills: i32 = board.iter().map(|(_, m)| m.kills).sum();
    let deaths: i32 = board.iter().map(|(_, m)| m.deaths).sum();
    let mut out = format!(
        " tick={} clients={} alive={alive} kills={kills} deaths={deaths}",
        clock.map(|c| c.tick).unwrap_or(0),
        board.len()
    );
    if let Some(local) = local {
        let meta = authority.0.client_meta(local.0);
        let life = meta
            .map(|m| format!("{:?}", m.lifecycle))
            .unwrap_or_else(|| "absent".into());
        out.push_str(&format!(" local={life}"));
        if let Some(meta) = meta {
            out.push_str(&format!(
                " local_life={} local_deaths={} local_cmds={} local_moving_cmds={} local_path={:.1}",
                meta.life_sequence.0,
                meta.deaths,
                meta.input_receipt.applied_cmds,
                meta.input_receipt.moving_cmds,
                meta.input_receipt.path_units
            ));
        }
        if let Some(ps) = presented.and_then(|p| p.alive_player(local.0)) {
            out.push_str(&format!(
                " origin={:.1},{:.1},{:.1} yaw={:.1}",
                ps.origin[0], ps.origin[1], ps.origin[2], ps.viewangles[1]
            ));
        }
    }
    out
}

fn console_suggestions(state: &ConsoleState, registry: &ConsoleRegistry) -> Vec<String> {
    registry.suggestions(&state.editor.line, state.editor.caret)
}

#[allow(clippy::type_complexity)]
fn update_console_ui(
    mut commands: Commands,
    state: Res<ConsoleState>,
    registry: Res<ConsoleRegistry>,
    font: Res<ConsoleFont>,
    mut visibilities: ParamSet<(
        Query<&mut Visibility, (With<ConsolePanel>, Without<ConsoleSuggestionText>)>,
        Query<
            (Entity, &mut Visibility, &mut Text),
            (
                With<ConsoleSuggestionText>,
                Without<ConsoleLogText>,
                Without<ConsoleInputText>,
                Without<ConsolePanel>,
            ),
        >,
    )>,
    children: Query<&Children>,
    mut log_texts: Query<
        &mut Text,
        (
            With<ConsoleLogText>,
            Without<ConsoleInputText>,
            Without<ConsoleSuggestionText>,
        ),
    >,
) {
    for mut visibility in &mut visibilities.p0() {
        let want = if state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    if !state.open {
        for (entity, mut visibility, mut text) in &mut visibilities.p1() {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            if !text.is_empty() {
                text.clear();
            }
            if children.get(entity).is_ok_and(|c| !c.is_empty()) {
                commands.entity(entity).despawn_related::<Children>();
            }
        }
        return;
    }

    let suggestions = console_suggestions(&state, &registry);
    for mut text in &mut log_texts {
        **text = state.log.join("\n");
    }

    let (token_start, _, token) = state.editor.token_at_caret();
    let indent_cols = PROMPT.chars().count() + token_start;
    let spans = suggestion_spans(&suggestions, state.editor.selected, &token, indent_cols);
    let font = font.0.clone();
    for (entity, mut visibility, mut text) in &mut visibilities.p1() {
        text.clear();
        commands.entity(entity).despawn_related::<Children>();
        if spans.is_empty() {
            *visibility = Visibility::Hidden;
            continue;
        }
        *visibility = Visibility::Visible;
        commands.entity(entity).with_children(|root| {
            for span in &spans {
                root.spawn(suggest_span_bundle(span, font.clone()));
            }
        });
    }
}

fn suggest_span_bundle(span: &SuggestSpan, font: Handle<Font>) -> impl Bundle {
    (
        TextSpan::new(span.text.clone()),
        TextFont {
            font: font.into(),
            font_size: FontSize::Px(FONT_SIZE),
            ..default()
        },
        TextColor(match span.tone {
            SuggestTone::Indent | SuggestTone::Ellipsis => COLOR_REST_MUTED,
            SuggestTone::Matched => COLOR_MATCHED,
            SuggestTone::RestSelected => COLOR_REST_SELECTED,
            SuggestTone::RestMuted => COLOR_REST_MUTED,
        }),
        TextBackgroundColor(COLOR_SUGGEST_BG),
    )
}

/// Leave Game in a Sandbox match with a kill: end the match so its last
/// kill plays as the final killcam, then the match-end tail exits to the
/// menu. Without a kill (or as a peer) Leave Game exits at once.
#[derive(bevy::ecs::system::SystemParam)]
struct SandboxEndMatch<'w> {
    world: Option<Res<'w, net::AuthorityWorld>>,
    last_kill: Option<Res<'w, net::SandboxLastKill>>,
    inbox: Option<ResMut<'w, net::ClientActionInbox>>,
    seq: ResMut<'w, net::ActionRequestIds>,
    local: Option<Res<'w, net::LocalPresentClient>>,
}

impl SandboxEndMatch<'_> {
    fn try_end(&mut self) -> bool {
        let (Some(world), Some(last_kill), Some(local)) = (
            self.world.as_ref(),
            self.last_kill.as_ref(),
            self.local.as_ref(),
        ) else {
            return false;
        };
        if world.0.game_mode_kind() != gamemode_iw4::GameModeKind::Sandbox
            || world.0.phase() != sim::MatchPhase::Playing
            || !last_kill.has_kill()
        {
            return false;
        }
        let Some(inbox) = self.inbox.as_deref_mut() else {
            return false;
        };
        let request_id = self.seq.allocate();
        let action = sim::ClientAction::Sandbox {
            request_id,
            op: sim::SandboxOp::EndMatch,
        };
        match inbox.push(local.0, action) {
            Ok(()) => {
                diag::info!(
                    Ui,
                    "Leave Game: ending the Sandbox match for its final killcam"
                );
                true
            }
            Err(error) => {
                diag::warn!(Ui, "Leave Game: Sandbox end not queued: {error}");
                false
            }
        }
    }
}

fn apply_ingame_menu_intents(
    mut intents: MessageReader<ui::UiIntent>,
    mut transition: ResMut<session::SessionSwapRequest>,
    mut stack: ResMut<ui::RetailMenuStack>,
    mut sandbox_end: SandboxEndMatch,
    (mut spawn_menu, presented): (
        ResMut<crate::sandbox_menu::SpawnMenu>,
        Res<net::PresentedSnapshot>,
    ),
    mut menu: (Option<ResMut<MenuEnabled>>, Option<ResMut<ui::Focus>>),
) {
    for intent in intents.read() {
        if matches!(intent, ui::UiIntent::ChangeSkin)
            && let Some(index) = stack.names.iter().position(|name| name == "ingame_options")
            && crate::sandbox_menu::sandbox_match(&presented)
        {
            stack.names.truncate(index);
            if let Some(enabled) = menu.0.as_mut() {
                enabled.0 = false;
            }
            if let Some(focus) = menu.1.as_mut() {
                focus.widget = None;
            }
            spawn_menu.open_skin_picker();
        }
        if matches!(intent, ui::UiIntent::Disconnect) {
            if sandbox_end.try_end() {
                // Close the in-game menu as Escape does: the match stays up
                // for its final killcam, so no menu may draw over it.
                if let Some(index) = stack
                    .names
                    .iter()
                    .position(|name| name == "ingame_options" || name == "leave_game")
                {
                    stack.names.truncate(index);
                }
                if let Some(enabled) = menu.0.as_mut() {
                    enabled.0 = false;
                }
                if let Some(focus) = menu.1.as_mut() {
                    focus.widget = None;
                }
                continue;
            }
            match transition.request_menu() {
                Ok(_) => {
                    if let Some(index) = stack
                        .names
                        .iter()
                        .position(|name| name == "ingame_options" || name == "leave_game")
                    {
                        stack.names.truncate(index);
                    }
                }
                Err(error) => diag::warn!(Ui, "Leave Game: {error}"),
            }
        }
    }
}

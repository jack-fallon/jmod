use input_iw4::{command_id_lookup, command_name};

use std::collections::HashMap;

use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::input::mouse::MouseButton;
use bevy::prelude::Resource;

pub const DEFAULT_CONTROLS: &str = include_str!("../assets/default_controls.cfg");

pub const BINDABLE_KEYS: &[&str] = &[
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "space",
    "tab",
    "shift",
    "ctrl",
    "alt",
    "enter",
    "backspace",
    "escape",
    "f12",
    "printscreen",
    "uparrow",
    "downarrow",
    "leftarrow",
    "rightarrow",
    "semicolon",
    "quote",
    "comma",
    "period",
    "slash",
    "minus",
    "equal",
    "bracketleft",
    "bracketright",
    "backslash",
    "mouse1",
    "mouse2",
    "mouse3",
    "mouse4",
    "mouse5",
    "mwheelup",
    "mwheeldown",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindButton {
    Key(KeyCode),
    Mouse(MouseButton),
    Wheel(WheelTurn),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelTurn {
    Up,
    Down,
}

/// How long after a press the wheel can press again. A trackpad keeps
/// scrolling after the finger left it, so there it counts from the last
/// movement: one swipe is one press.
const WHEEL_PRESS_SECS: f32 = 0.12;

/// The mouse wheel as two buttons, each held for the frame it turned in.
#[derive(Debug, Clone, Copy, Default)]
struct WheelButtons {
    down: Option<WheelTurn>,
    was: Option<WheelTurn>,
    rest: f32,
}

static WHEEL: std::sync::RwLock<WheelButtons> = std::sync::RwLock::new(WheelButtons {
    down: None,
    was: None,
    rest: 0.0,
});

/// Reads the wheel for this frame, before anything asks about binds.
pub(crate) fn read_wheel(
    scroll: bevy::prelude::Res<bevy::input::mouse::AccumulatedMouseScroll>,
    time: bevy::prelude::Res<bevy::prelude::Time<bevy::time::Real>>,
) {
    let Ok(mut wheel) = WHEEL.write() else { return };
    wheel.was = wheel.down.take();
    wheel.rest = (wheel.rest - time.delta_secs()).max(0.0);
    let y = scroll.delta.y;
    let swiping = scroll.unit == bevy::input::mouse::MouseScrollUnit::Pixel;
    if y != 0.0 && wheel.rest <= 0.0 && wheel.was.is_none() {
        wheel.down = Some(if y > 0.0 { WheelTurn::Up } else { WheelTurn::Down });
        wheel.rest = WHEEL_PRESS_SECS;
    } else if y != 0.0 && swiping {
        wheel.rest = WHEEL_PRESS_SECS;
    }
}

/// The way the wheel turned this frame.
pub(crate) fn wheel_turned() -> Option<WheelTurn> {
    WHEEL.read().ok().and_then(|wheel| wheel.down)
}

pub struct BindInputs<'a> {
    pub keys: &'a ButtonInput<KeyCode>,
    pub mouse: &'a ButtonInput<MouseButton>,
    wheel: WheelButtons,
}

impl<'a> BindInputs<'a> {
    pub fn new(keys: &'a ButtonInput<KeyCode>, mouse: &'a ButtonInput<MouseButton>) -> Self {
        let wheel = WHEEL.read().map(|wheel| *wheel).unwrap_or_default();
        Self { keys, mouse, wheel }
    }

    pub fn pressed(&self, button: BindButton) -> bool {
        match button {
            BindButton::Key(key) => self.keys.pressed(key),
            BindButton::Mouse(btn) => self.mouse.pressed(btn),
            BindButton::Wheel(turn) => self.wheel.down == Some(turn),
        }
    }

    pub fn just_pressed(&self, button: BindButton) -> bool {
        match button {
            BindButton::Key(key) => self.keys.just_pressed(key),
            BindButton::Mouse(btn) => self.mouse.just_pressed(btn),
            BindButton::Wheel(turn) => self.wheel.down == Some(turn),
        }
    }

    pub fn just_released(&self, button: BindButton) -> bool {
        match button {
            BindButton::Key(key) => self.keys.just_released(key),
            BindButton::Mouse(btn) => self.mouse.just_released(btn),
            BindButton::Wheel(turn) => self.wheel.was == Some(turn) && self.wheel.down != Some(turn),
        }
    }
}

/// Sandbox-only commands: ids from [`SANDBOX_BIND_BASE`] in this order, kept
/// apart from the retail bind table so a key can hold one of each (E is Use
/// and, while a prop is carried, Rotate). The options' SANDBOX bind rows
/// (`ui::screens::SANDBOX_BINDS`) use the same ids.
pub const SANDBOX_BIND_BASE: u32 = 0x100;
pub const SANDBOX_BIND_NAMES: &[&str] = &[
    "+spawnmenu",
    "sandbox_undo",
    "+prop_rotate",
    "+prop_snap",
    "prop_grow",
    "prop_shrink",
    "prop_push",
    "prop_pull",
    "+prop_resize",
];
pub const SANDBOX_SPAWN_MENU: u32 = SANDBOX_BIND_BASE;
pub const SANDBOX_UNDO: u32 = SANDBOX_BIND_BASE + 1;
pub const SANDBOX_ROTATE: u32 = SANDBOX_BIND_BASE + 2;
pub const SANDBOX_SNAP: u32 = SANDBOX_BIND_BASE + 3;
pub const SANDBOX_GROW: u32 = SANDBOX_BIND_BASE + 4;
pub const SANDBOX_SHRINK: u32 = SANDBOX_BIND_BASE + 5;
pub const SANDBOX_PUSH: u32 = SANDBOX_BIND_BASE + 6;
pub const SANDBOX_PULL: u32 = SANDBOX_BIND_BASE + 7;
pub const SANDBOX_RESIZE: u32 = SANDBOX_BIND_BASE + 8;

/// The keys the Sandbox used before they could be bound.
pub const DEFAULT_SANDBOX_CONTROLS: &str = "\
bind TAB +spawnmenu
bind Z sandbox_undo
bind E +prop_rotate
bind SHIFT +prop_snap
bind ] prop_grow
bind [ prop_shrink
bind ALT +prop_resize
";

pub fn sandbox_bind_id(name: &str) -> Option<u32> {
    let name = name.trim().to_ascii_lowercase();
    SANDBOX_BIND_NAMES
        .iter()
        .position(|known| *known == name || known.strip_prefix('+') == Some(name.as_str()))
        .map(|index| SANDBOX_BIND_BASE + index as u32)
}

pub fn sandbox_bind_name(id: u32) -> Option<&'static str> {
    id.checked_sub(SANDBOX_BIND_BASE)
        .and_then(|index| SANDBOX_BIND_NAMES.get(index as usize))
        .copied()
}

fn any_name(id: u32) -> Option<&'static str> {
    if id == ui::SCREENSHOT_BIND {
        Some("screenshot")
    } else if id >= SANDBOX_BIND_BASE {
        sandbox_bind_name(id)
    } else {
        command_name(id)
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct KeyBinds {
    map: HashMap<BindButton, u32>,
    /// Sandbox commands ([`SANDBOX_BIND_NAMES`]), beside the gameplay binds.
    sandbox: HashMap<BindButton, u32>,
    /// Every bound button, oldest bind first: an action's first button is
    /// the one it was given first.
    order: Vec<BindButton>,
}

/// How many buttons the options menu gives one action.
pub const BUTTONS_PER_ACTION: usize = 2;

impl KeyBinds {
    pub fn apply_defaults(&mut self) {
        self.map.clear();
        self.sandbox.clear();
        self.order.clear();
        let _ = self.apply_script(DEFAULT_CONTROLS);
        let _ = self.apply_script(DEFAULT_SANDBOX_CONTROLS);
    }

    pub fn apply_script(&mut self, script: &str) -> Vec<String> {
        self.apply_script_inner(script, true)
    }

    pub(crate) fn apply_config_script(&mut self, script: &str) -> Vec<String> {
        self.apply_script_inner(script, false)
    }

    fn apply_script_inner(&mut self, script: &str, echo_success: bool) -> Vec<String> {
        let mut output = Vec::new();
        for raw in script.split([';', '\n']) {
            let line = raw.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let Some(command) = crate::ConsoleCommand::parse(line) else {
                continue;
            };
            match command.name.as_str() {
                "bind" => match self.cmd_bind(&command.args) {
                    Ok(Some(msg)) if echo_success => output.push(msg),
                    Ok(Some(_)) => {}
                    Ok(None) => {}
                    Err(msg) => output.push(msg),
                },
                "unbind" => match self.cmd_unbind(&command.args) {
                    Ok(Some(msg)) if echo_success => output.push(msg),
                    Ok(Some(_)) => {}
                    Ok(None) => {}
                    Err(msg) => output.push(msg),
                },
                "unbindall" => {
                    self.map.clear();
                    self.forget_unbound();
                    if echo_success {
                        output.push("unbindall".into());
                    }
                }
                // Saved settings clear the Sandbox binds apart: files from
                // before them lack this line and keep the defaults.
                "unbindsandbox" => {
                    self.sandbox.clear();
                    self.forget_unbound();
                }
                other => output.push(format!("unknown bind-script command `{other}`")),
            }
        }
        output
    }

    /// Adds a button to an action from the options menu, keeping the one it
    /// has. A third starts the action over with just the new one.
    pub fn add(&mut self, button: BindButton, id: u32) {
        let name = display_button(button);
        let names = self.names(id);
        if !names.contains(&name) && names.len() >= BUTTONS_PER_ACTION {
            self.clear_command(id);
        }
        // Shift, Ctrl and Alt go by one name for both sides.
        for button in parse_button_name(&name).unwrap_or_else(|| vec![button]) {
            self.set(button, id);
        }
    }

    /// The buttons an action has, by name, first bound first.
    pub fn names(&self, id: u32) -> Vec<String> {
        let map = if id >= SANDBOX_BIND_BASE { &self.sandbox } else { &self.map };
        let mut names = Vec::new();
        for button in self.order.iter().filter(|button| map.get(button) == Some(&id)) {
            let name = display_button(*button);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The button a prompt names for any of these actions: a keyboard key
    /// when there is one, else the mouse's.
    pub fn prompt_name(&self, ids: &[u32]) -> Option<String> {
        ids.iter()
            .flat_map(|id| {
                self.order
                    .iter()
                    .filter(move |button| self.map.get(button) == Some(id))
            })
            .min_by_key(|button| !matches!(button, BindButton::Key(_)))
            .map(|button| button_label(*button))
    }

    pub fn set(&mut self, button: BindButton, id: u32) {
        if !self.order.contains(&button) {
            self.order.push(button);
        }
        if id >= SANDBOX_BIND_BASE {
            self.sandbox.insert(button, id);
        } else {
            self.map.insert(button, id);
        }
    }

    pub fn clear_button(&mut self, button: BindButton) -> bool {
        self.order.retain(|bound| *bound != button);
        let sandbox = self.sandbox.remove(&button).is_some();
        self.map.remove(&button).is_some() || sandbox
    }

    pub fn clear_command(&mut self, id: u32) -> bool {
        let map = if id >= SANDBOX_BIND_BASE {
            &mut self.sandbox
        } else {
            &mut self.map
        };
        let before = map.len();
        map.retain(|_, bound| *bound != id);
        let cleared = map.len() != before;
        self.forget_unbound();
        cleared
    }

    pub fn clear_all(&mut self) {
        self.order.clear();
        self.map.clear();
        self.sandbox.clear();
    }

    fn forget_unbound(&mut self) {
        let (map, sandbox) = (&self.map, &self.sandbox);
        self.order
            .retain(|button| map.contains_key(button) || sandbox.contains_key(button));
    }

    /// Every button bound to a Sandbox command.
    pub fn sandbox_buttons(&self, id: u32) -> impl Iterator<Item = BindButton> + '_ {
        self.sandbox
            .iter()
            .filter(move |(_, bound)| **bound == id)
            .map(|(button, _)| *button)
    }

    pub fn sandbox_pressed(&self, id: u32, inputs: &BindInputs<'_>) -> bool {
        self.sandbox_buttons(id)
            .any(|button| inputs.pressed(button))
    }

    pub fn sandbox_just_pressed(&self, id: u32, inputs: &BindInputs<'_>) -> bool {
        self.sandbox_buttons(id)
            .any(|button| inputs.just_pressed(button))
    }

    /// Gameplay and Sandbox binds together, for the options' bind rows.
    pub fn iter_all(&self) -> impl Iterator<Item = (BindButton, u32)> + '_ {
        self.map
            .iter()
            .chain(&self.sandbox)
            .map(|(b, id)| (*b, *id))
    }

    pub fn sandbox_lines(&self) -> Vec<String> {
        self.lines_of(&self.sandbox)
    }

    pub fn get(&self, button: BindButton) -> Option<u32> {
        self.map.get(&button).copied()
    }

    pub fn binding_name(&self, button: BindButton) -> Option<&'static str> {
        self.get(button).and_then(any_name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (BindButton, u32)> + '_ {
        self.map
            .iter()
            .filter(|&(_, id)| *id != ui::SCREENSHOT_BIND)
            .map(|(b, id)| (*b, *id))
    }

    pub fn list_lines(&self) -> Vec<String> {
        self.lines_of(&self.map)
    }

    /// `bind` lines, oldest bind first, so reading them back keeps the order.
    fn lines_of(&self, map: &HashMap<BindButton, u32>) -> Vec<String> {
        let mut lines = Vec::new();
        for button in &self.order {
            if let Some(name) = map.get(button).and_then(|id| any_name(*id)) {
                let line = format!("bind {} {name}", display_button(*button));
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines
    }

    fn cmd_bind(&mut self, args: &[String]) -> Result<Option<String>, String> {
        match args {
            [] => Ok(None),
            [key] => {
                let buttons =
                    parse_button_name(key).ok_or_else(|| format!("unknown key `{key}`"))?;
                let names: Vec<&str> = buttons
                    .iter()
                    .flat_map(|button| {
                        [
                            self.binding_name(*button),
                            self.sandbox
                                .get(button)
                                .and_then(|id| sandbox_bind_name(*id)),
                        ]
                    })
                    .flatten()
                    .collect();
                if names.is_empty() {
                    Ok(Some(format!("`{key}` is unbound")))
                } else {
                    Ok(Some(format!("bind {key} {}", names[0])))
                }
            }
            [key, action @ ..] => {
                let action = action.join(" ");
                let id = sandbox_bind_id(&action)
                    .or_else(|| {
                        action
                            .eq_ignore_ascii_case("screenshot")
                            .then_some(ui::SCREENSHOT_BIND)
                    })
                    .or_else(|| command_id_lookup(&action))
                    .ok_or_else(|| format!("unknown command `{action}`"))?;
                let buttons =
                    parse_button_name(key).ok_or_else(|| format!("unknown key `{key}`"))?;
                for button in buttons {
                    self.set(button, id);
                }
                let name = any_name(id).unwrap_or(action.as_str());
                Ok(Some(format!("bind {key} {name}")))
            }
        }
    }

    fn cmd_unbind(&mut self, args: &[String]) -> Result<Option<String>, String> {
        match args {
            [key] => {
                let buttons =
                    parse_button_name(key).ok_or_else(|| format!("unknown key `{key}`"))?;
                let mut any = false;
                for button in buttons {
                    any |= self.clear_button(button);
                }
                if any {
                    Ok(Some(format!("unbind {key}")))
                } else {
                    Ok(Some(format!("`{key}` is unbound")))
                }
            }
            _ => Err("usage: unbind <key>".into()),
        }
    }
}

pub fn host_keynum(button: BindButton) -> usize {
    match button {
        BindButton::Mouse(MouseButton::Left) => 180,
        BindButton::Mouse(MouseButton::Right) => 181,
        BindButton::Mouse(MouseButton::Middle) => 182,
        BindButton::Mouse(MouseButton::Back) => 183,
        BindButton::Mouse(MouseButton::Forward) => 184,
        BindButton::Mouse(_) => 185,
        BindButton::Wheel(WheelTurn::Up) => 186,
        BindButton::Wheel(WheelTurn::Down) => 187,
        BindButton::Key(key) => keycode_keynum(key),
    }
}

fn keycode_keynum(key: KeyCode) -> usize {
    match key {
        KeyCode::KeyA => 1,
        KeyCode::KeyB => 2,
        KeyCode::KeyC => 3,
        KeyCode::KeyD => 4,
        KeyCode::KeyE => 5,
        KeyCode::KeyF => 6,
        KeyCode::KeyG => 7,
        KeyCode::KeyH => 8,
        KeyCode::KeyI => 9,
        KeyCode::KeyJ => 10,
        KeyCode::KeyK => 11,
        KeyCode::KeyL => 12,
        KeyCode::KeyM => 13,
        KeyCode::KeyN => 14,
        KeyCode::KeyO => 15,
        KeyCode::KeyP => 16,
        KeyCode::KeyQ => 17,
        KeyCode::KeyR => 18,
        KeyCode::KeyS => 19,
        KeyCode::KeyT => 20,
        KeyCode::KeyU => 21,
        KeyCode::KeyV => 22,
        KeyCode::KeyW => 23,
        KeyCode::KeyX => 24,
        KeyCode::KeyY => 25,
        KeyCode::KeyZ => 26,
        KeyCode::Digit0 => 27,
        KeyCode::Digit1 => 28,
        KeyCode::Digit2 => 29,
        KeyCode::Digit3 => 30,
        KeyCode::Digit4 => 31,
        KeyCode::Digit5 => 32,
        KeyCode::Digit6 => 33,
        KeyCode::Digit7 => 34,
        KeyCode::Digit8 => 35,
        KeyCode::Digit9 => 36,
        KeyCode::Space => 37,
        KeyCode::Tab => 38,
        KeyCode::ShiftLeft => 39,
        KeyCode::ShiftRight => 40,
        KeyCode::ControlLeft => 41,
        KeyCode::ControlRight => 42,
        KeyCode::AltLeft => 43,
        KeyCode::AltRight => 44,
        KeyCode::Enter => 45,
        KeyCode::Backspace => 46,
        KeyCode::Escape => 47,
        KeyCode::ArrowUp => 48,
        KeyCode::ArrowDown => 49,
        KeyCode::ArrowLeft => 50,
        KeyCode::ArrowRight => 51,
        KeyCode::Semicolon => 52,
        KeyCode::Quote => 53,
        KeyCode::Comma => 54,
        KeyCode::Period => 55,
        KeyCode::Slash => 56,
        KeyCode::Minus => 57,
        KeyCode::Equal => 58,
        KeyCode::BracketLeft => 59,
        KeyCode::BracketRight => 60,
        KeyCode::Backslash => 61,
        _ => 62,
    }
}

pub fn parse_button_name(name: &str) -> Option<Vec<BindButton>> {
    let name = name.trim().to_ascii_lowercase();
    let button = match name.as_str() {
        "a" => BindButton::Key(KeyCode::KeyA),
        "b" => BindButton::Key(KeyCode::KeyB),
        "c" => BindButton::Key(KeyCode::KeyC),
        "d" => BindButton::Key(KeyCode::KeyD),
        "e" => BindButton::Key(KeyCode::KeyE),
        "f" => BindButton::Key(KeyCode::KeyF),
        "g" => BindButton::Key(KeyCode::KeyG),
        "h" => BindButton::Key(KeyCode::KeyH),
        "i" => BindButton::Key(KeyCode::KeyI),
        "j" => BindButton::Key(KeyCode::KeyJ),
        "k" => BindButton::Key(KeyCode::KeyK),
        "l" => BindButton::Key(KeyCode::KeyL),
        "m" => BindButton::Key(KeyCode::KeyM),
        "n" => BindButton::Key(KeyCode::KeyN),
        "o" => BindButton::Key(KeyCode::KeyO),
        "p" => BindButton::Key(KeyCode::KeyP),
        "q" => BindButton::Key(KeyCode::KeyQ),
        "r" => BindButton::Key(KeyCode::KeyR),
        "s" => BindButton::Key(KeyCode::KeyS),
        "t" => BindButton::Key(KeyCode::KeyT),
        "u" => BindButton::Key(KeyCode::KeyU),
        "v" => BindButton::Key(KeyCode::KeyV),
        "w" => BindButton::Key(KeyCode::KeyW),
        "x" => BindButton::Key(KeyCode::KeyX),
        "y" => BindButton::Key(KeyCode::KeyY),
        "z" => BindButton::Key(KeyCode::KeyZ),
        "0" => BindButton::Key(KeyCode::Digit0),
        "1" => BindButton::Key(KeyCode::Digit1),
        "2" => BindButton::Key(KeyCode::Digit2),
        "3" => BindButton::Key(KeyCode::Digit3),
        "4" => BindButton::Key(KeyCode::Digit4),
        "5" => BindButton::Key(KeyCode::Digit5),
        "6" => BindButton::Key(KeyCode::Digit6),
        "7" => BindButton::Key(KeyCode::Digit7),
        "8" => BindButton::Key(KeyCode::Digit8),
        "9" => BindButton::Key(KeyCode::Digit9),
        "space" => BindButton::Key(KeyCode::Space),
        "tab" => BindButton::Key(KeyCode::Tab),
        "enter" | "return" => BindButton::Key(KeyCode::Enter),
        "backspace" => BindButton::Key(KeyCode::Backspace),
        "escape" | "esc" => BindButton::Key(KeyCode::Escape),
        "f12" => BindButton::Key(KeyCode::F12),
        "printscreen" => BindButton::Key(KeyCode::PrintScreen),
        "uparrow" | "up" => BindButton::Key(KeyCode::ArrowUp),
        "downarrow" | "down" => BindButton::Key(KeyCode::ArrowDown),
        "leftarrow" | "left" => BindButton::Key(KeyCode::ArrowLeft),
        "rightarrow" | "right" => BindButton::Key(KeyCode::ArrowRight),
        "semicolon" => BindButton::Key(KeyCode::Semicolon),
        "quote" => BindButton::Key(KeyCode::Quote),
        "comma" => BindButton::Key(KeyCode::Comma),
        "period" => BindButton::Key(KeyCode::Period),
        "slash" => BindButton::Key(KeyCode::Slash),
        "minus" => BindButton::Key(KeyCode::Minus),
        "equal" | "equals" => BindButton::Key(KeyCode::Equal),
        "bracketleft" | "[" => BindButton::Key(KeyCode::BracketLeft),
        "bracketright" | "]" => BindButton::Key(KeyCode::BracketRight),
        "backslash" => BindButton::Key(KeyCode::Backslash),
        "shift" | "shiftleft" | "lshift" => {
            return Some(vec![
                BindButton::Key(KeyCode::ShiftLeft),
                BindButton::Key(KeyCode::ShiftRight),
            ]);
        }
        "shiftright" | "rshift" => BindButton::Key(KeyCode::ShiftRight),
        "ctrl" | "control" | "ctrlleft" | "lctrl" => {
            return Some(vec![
                BindButton::Key(KeyCode::ControlLeft),
                BindButton::Key(KeyCode::ControlRight),
            ]);
        }
        "ctrlright" | "rctrl" => BindButton::Key(KeyCode::ControlRight),
        "alt" | "altleft" | "lalt" => {
            return Some(vec![
                BindButton::Key(KeyCode::AltLeft),
                BindButton::Key(KeyCode::AltRight),
            ]);
        }
        "altright" | "ralt" => BindButton::Key(KeyCode::AltRight),
        "mouse1" | "mouseleft" | "lmb" => BindButton::Mouse(MouseButton::Left),
        "mouse2" | "mouseright" | "rmb" => BindButton::Mouse(MouseButton::Right),
        "mouse3" | "mousemiddle" | "mmb" => BindButton::Mouse(MouseButton::Middle),
        "mouse4" => BindButton::Mouse(MouseButton::Back),
        "mouse5" => BindButton::Mouse(MouseButton::Forward),
        "mwheelup" => BindButton::Wheel(WheelTurn::Up),
        "mwheeldown" => BindButton::Wheel(WheelTurn::Down),
        _ => return None,
    };
    Some(vec![button])
}

pub fn parse_key_name(name: &str) -> Option<Vec<BindButton>> {
    parse_button_name(name)
}

pub fn display_button(button: BindButton) -> String {
    match button {
        BindButton::Key(key) => display_key(key),
        BindButton::Mouse(MouseButton::Left) => "MOUSE1".into(),
        BindButton::Mouse(MouseButton::Right) => "MOUSE2".into(),
        BindButton::Mouse(MouseButton::Middle) => "MOUSE3".into(),
        BindButton::Mouse(MouseButton::Back) => "MOUSE4".into(),
        BindButton::Mouse(MouseButton::Forward) => "MOUSE5".into(),
        BindButton::Mouse(other) => format!("{other:?}"),
        BindButton::Wheel(WheelTurn::Up) => "MWHEELUP".into(),
        BindButton::Wheel(WheelTurn::Down) => "MWHEELDOWN".into(),
    }
}

/// A button's name for menus and prompts.
pub fn button_label(button: BindButton) -> String {
    match button {
        BindButton::Wheel(WheelTurn::Up) => "WHEEL UP".into(),
        BindButton::Wheel(WheelTurn::Down) => "WHEEL DOWN".into(),
        other => display_button(other).to_uppercase(),
    }
}

fn display_key(key: KeyCode) -> String {
    match key {
        KeyCode::KeyA => "a",
        KeyCode::KeyB => "b",
        KeyCode::KeyC => "c",
        KeyCode::KeyD => "d",
        KeyCode::KeyE => "e",
        KeyCode::KeyF => "f",
        KeyCode::KeyG => "g",
        KeyCode::KeyH => "h",
        KeyCode::KeyI => "i",
        KeyCode::KeyJ => "j",
        KeyCode::KeyK => "k",
        KeyCode::KeyL => "l",
        KeyCode::KeyM => "m",
        KeyCode::KeyN => "n",
        KeyCode::KeyO => "o",
        KeyCode::KeyP => "p",
        KeyCode::KeyQ => "q",
        KeyCode::KeyR => "r",
        KeyCode::KeyS => "s",
        KeyCode::KeyT => "t",
        KeyCode::KeyU => "u",
        KeyCode::KeyV => "v",
        KeyCode::KeyW => "w",
        KeyCode::KeyX => "x",
        KeyCode::KeyY => "y",
        KeyCode::KeyZ => "z",
        KeyCode::Digit0 => "0",
        KeyCode::Digit1 => "1",
        KeyCode::Digit2 => "2",
        KeyCode::Digit3 => "3",
        KeyCode::Digit4 => "4",
        KeyCode::Digit5 => "5",
        KeyCode::Digit6 => "6",
        KeyCode::Digit7 => "7",
        KeyCode::Digit8 => "8",
        KeyCode::Digit9 => "9",
        KeyCode::Space => "SPACE",
        KeyCode::Tab => "TAB",
        KeyCode::ShiftLeft | KeyCode::ShiftRight => "SHIFT",
        KeyCode::ControlLeft | KeyCode::ControlRight => "CTRL",
        KeyCode::AltLeft | KeyCode::AltRight => "ALT",
        KeyCode::Enter => "ENTER",
        KeyCode::Backspace => "BACKSPACE",
        KeyCode::Escape => "ESCAPE",
        KeyCode::ArrowUp => "UPARROW",
        KeyCode::ArrowDown => "DOWNARROW",
        KeyCode::ArrowLeft => "LEFTARROW",
        KeyCode::ArrowRight => "RIGHTARROW",
        KeyCode::Semicolon => "SEMICOLON",
        KeyCode::Quote => "QUOTE",
        KeyCode::Comma => "COMMA",
        KeyCode::Period => "PERIOD",
        KeyCode::Slash => "SLASH",
        KeyCode::Minus => "MINUS",
        KeyCode::Equal => "EQUAL",
        KeyCode::BracketLeft => "BRACKETLEFT",
        KeyCode::BracketRight => "BRACKETRIGHT",
        KeyCode::Backslash => "BACKSLASH",
        other => return format!("{other:?}"),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAG: u32 = 5;
    const NEXT: u32 = 66;

    #[test]
    fn an_action_keeps_two_buttons_and_a_third_starts_over() {
        let mut binds = KeyBinds::default();
        binds.add(BindButton::Mouse(MouseButton::Middle), FRAG);
        binds.add(BindButton::Key(KeyCode::KeyG), FRAG);
        assert_eq!(binds.names(FRAG), ["MOUSE3", "g"]);
        // A prompt names the key, whichever was bound first.
        assert_eq!(binds.prompt_name(&[FRAG]).as_deref(), Some("G"));
        binds.add(BindButton::Key(KeyCode::KeyT), FRAG);
        assert_eq!(binds.names(FRAG), ["t"]);
    }

    #[test]
    fn a_button_taken_for_another_action_leaves_the_first() {
        let mut binds = KeyBinds::default();
        binds.add(BindButton::Key(KeyCode::KeyG), FRAG);
        binds.add(BindButton::Key(KeyCode::KeyG), NEXT);
        assert!(binds.names(FRAG).is_empty());
        assert_eq!(binds.names(NEXT), ["g"]);
    }

    #[test]
    fn saved_binds_read_back_with_both_buttons_and_the_wheel() {
        let mut binds = KeyBinds::default();
        binds.add(BindButton::Key(KeyCode::Digit1), NEXT);
        binds.add(BindButton::Wheel(WheelTurn::Down), NEXT);
        binds.add(BindButton::Key(KeyCode::ShiftLeft), 59);
        let mut read = KeyBinds::default();
        let warnings = read.apply_config_script(&binds.list_lines().join("\n"));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read.names(NEXT), ["1", "MWHEELDOWN"]);
        assert_eq!(read.names(59), ["SHIFT"]);
        assert_eq!(read.list_lines(), binds.list_lines());
    }

    #[test]
    fn a_wheel_notch_is_one_press_and_so_is_a_swipe() {
        use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
        use bevy::prelude::*;
        let mut app = App::new();
        app.init_resource::<AccumulatedMouseScroll>()
            .init_resource::<Time<bevy::time::Real>>()
            .add_systems(Update, read_wheel);
        let mut frame = |unit, y: f32| {
            app.world_mut()
                .insert_resource(AccumulatedMouseScroll { unit, delta: Vec2::new(0.0, y) });
            app.world_mut()
                .resource_mut::<Time<bevy::time::Real>>()
                .advance_by(std::time::Duration::from_millis(50));
            app.update();
            let (keys, mouse) = (ButtonInput::default(), ButtonInput::default());
            let inputs = BindInputs::new(&keys, &mouse);
            let down = BindButton::Wheel(WheelTurn::Down);
            (inputs.just_pressed(down), inputs.just_released(down))
        };
        assert_eq!(frame(MouseScrollUnit::Line, -1.0), (true, false));
        assert_eq!(frame(MouseScrollUnit::Line, 0.0), (false, true));
        for _ in 0..3 {
            assert_eq!(frame(MouseScrollUnit::Line, 0.0), (false, false));
        }
        assert_eq!(frame(MouseScrollUnit::Pixel, -9.0), (true, false));
        assert_eq!(frame(MouseScrollUnit::Pixel, -6.0), (false, true));
        for _ in 0..10 {
            assert_eq!(frame(MouseScrollUnit::Pixel, -2.0), (false, false));
        }
    }
}

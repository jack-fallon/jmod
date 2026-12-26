//! What the Options and Controls pages list.

use frame::{DisplayResolution, GameSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Fov,
    Resolution,
    Fullscreen,
    Vsync,
    Brightness,
    Shadows,
    DepthOfField,
    Bloom,
    Volume,
    Sensitivity,
    InvertMouse,
    PadSensitivity,
    PadInvert,
    PadVibration,
}

pub(super) const SETTINGS: [Setting; 14] = [
    Setting::Fov,
    Setting::Resolution,
    Setting::Fullscreen,
    Setting::Vsync,
    Setting::Brightness,
    Setting::Shadows,
    Setting::DepthOfField,
    Setting::Bloom,
    Setting::Volume,
    Setting::Sensitivity,
    Setting::InvertMouse,
    Setting::PadSensitivity,
    Setting::PadInvert,
    Setting::PadVibration,
];

const RESOLUTIONS: [(u32, u32); 8] = [
    (1280, 720),
    (1440, 900),
    (1600, 900),
    (1728, 1117),
    (1920, 1080),
    (2560, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// The commands Black Ops' zombies uses.
pub(super) const COMMANDS: [(&str, &str); 26] = [
    ("+forward", "MOVE FORWARD"),
    ("+back", "MOVE BACK"),
    ("+moveleft", "MOVE LEFT"),
    ("+moveright", "MOVE RIGHT"),
    ("+gostand", "JUMP"),
    ("+breath_sprint", "SPRINT"),
    ("togglecrouch", "CROUCH"),
    ("toggleprone", "GO PRONE"),
    ("+stance", "CHANGE STANCE"),
    ("+scores", "SCOREBOARD"),
    ("togglemenu", "PAUSE MENU"),
    ("weapnext", "NEXT WEAPON"),
    ("weapprev", "PREVIOUS WEAPON"),
    ("+attack", "FIRE"),
    ("+speed_throw", "AIM (HOLD)"),
    ("+toggleads_throw", "AIM (TOGGLE)"),
    ("+reload", "RELOAD"),
    ("+activate", "USE, BUY, REVIVE"),
    ("+usereload", "USE OR RELOAD"),
    ("+melee", "KNIFE"),
    ("+frag", "GRENADE"),
    ("+smoke", "SPECIAL GRENADE"),
    ("+actionslot 1", "SLOT 1"),
    ("+actionslot 2", "SLOT 2"),
    ("+actionslot 3", "SLOT 3"),
    ("+actionslot 4", "SLOT 4"),
];

fn on(value: bool) -> String {
    if value { "ON" } else { "OFF" }.into()
}

impl Setting {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Fov => "FIELD OF VIEW",
            Self::Resolution => "WINDOW SIZE",
            Self::Fullscreen => "FULL SCREEN",
            Self::Vsync => "VSYNC",
            Self::Brightness => "BRIGHTNESS",
            Self::Shadows => "SHADOWS",
            Self::DepthOfField => "DEPTH OF FIELD",
            Self::Bloom => "BLOOM",
            Self::Volume => "VOLUME",
            Self::Sensitivity => "MOUSE SENSITIVITY",
            Self::InvertMouse => "INVERT MOUSE",
            Self::PadSensitivity => "CONTROLLER SENSITIVITY",
            Self::PadInvert => "INVERT CONTROLLER",
            Self::PadVibration => "VIBRATION",
        }
    }

    pub(super) fn value(self, settings: &GameSettings) -> String {
        match self {
            Self::Fov => format!("{:.0}", settings.fov),
            Self::Resolution => settings.resolution.to_string(),
            Self::Fullscreen => on(settings.fullscreen),
            Self::Vsync => on(settings.vsync),
            Self::Brightness => format!("{:+.0}", settings.brightness * 50.0),
            Self::Shadows => on(settings.shadows),
            Self::DepthOfField => on(settings.depth_of_field),
            Self::Bloom => on(settings.bloom),
            Self::Volume => format!("{:.0}%", settings.master_volume * 100.0),
            Self::Sensitivity => format!("{:.1}", settings.sensitivity),
            Self::InvertMouse => on(settings.invert_mouse),
            Self::PadSensitivity => match settings.pad_sensitivity_preset {
                0 => format!("{:.1}", settings.pad_custom_sensitivity),
                preset => preset.to_string(),
            },
            Self::PadInvert => on(settings.pad_invert),
            Self::PadVibration => on(settings.pad_vibration),
        }
    }

    /// One step up or down; a switch turns over either way.
    pub(super) fn change(self, settings: &mut GameSettings, direction: f32) {
        match self {
            Self::Fov => settings.fov += direction * 5.0,
            Self::Resolution => {
                let now = (settings.resolution.width, settings.resolution.height);
                let next = if direction > 0.0 {
                    RESOLUTIONS.into_iter().find(|size| *size > now)
                } else {
                    RESOLUTIONS.into_iter().rev().find(|size| *size < now)
                };
                if let Some((width, height)) = next {
                    settings.resolution = DisplayResolution::new(width, height);
                }
            }
            Self::Fullscreen => settings.fullscreen ^= true,
            Self::Vsync => settings.vsync ^= true,
            Self::Brightness => settings.brightness += direction * 0.02,
            Self::Shadows => settings.shadows ^= true,
            Self::DepthOfField => settings.depth_of_field ^= true,
            Self::Bloom => settings.bloom ^= true,
            Self::Volume => settings.master_volume += direction * 0.05,
            Self::Sensitivity => settings.sensitivity += direction * 0.1,
            Self::InvertMouse => settings.invert_mouse ^= true,
            Self::PadSensitivity => {
                let preset = i16::from(settings.pad_sensitivity_preset) + direction as i16;
                settings.pad_sensitivity_preset = preset.clamp(1, 10) as u8;
            }
            Self::PadInvert => settings.pad_invert ^= true,
            Self::PadVibration => settings.pad_vibration ^= true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_size_of_its_own_steps_to_the_next_listed_one() {
        let mut settings = GameSettings {
            resolution: DisplayResolution::new(1512, 982),
            ..Default::default()
        };
        Setting::Resolution.change(&mut settings, 1.0);
        assert_eq!(settings.resolution, DisplayResolution::new(1600, 900));
        Setting::Resolution.change(&mut settings, -1.0);
        assert_eq!(settings.resolution, DisplayResolution::new(1440, 900));
    }

    #[test]
    fn every_control_is_a_command_the_engine_knows() {
        for (command, name) in COMMANDS {
            assert!(input_iw4::command_id_lookup(command).is_some(), "{name}");
        }
    }
}

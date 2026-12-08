use crate::{ctf, dd, dom, ffa, koth, sab, sd, war};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GameModeKind {
    #[default]
    FreeForAll = 0,

    Demolition = 1,

    Domination = 2,

    Sandbox = 3,

    TeamDeathmatch = 4,

    SearchAndDestroy = 6,

    Sabotage = 7,

    CaptureTheFlag = 8,

    Headquarters = 9,
}

impl GameModeKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().as_bytes() {
            b"dm" | b"ffa" | b"freeforall" | b"free_for_all" | b"deathmatch" | b"gun" | b"gungame" | b"gun_game" => {
                Some(Self::FreeForAll)
            }

            b"dd" | b"dem" | b"demolition" => Some(Self::Demolition),
            b"dom" | b"domination" => Some(Self::Domination),
            b"sandbox" | b"sb" => Some(Self::Sandbox),
            b"war" | b"tdm" | b"teamdeathmatch" | b"team_deathmatch" => Some(Self::TeamDeathmatch),
            b"sd" | b"snd" | b"searchanddestroy" | b"search_and_destroy" => {
                Some(Self::SearchAndDestroy)
            }
            b"sab" | b"sabotage" => Some(Self::Sabotage),
            b"ctf" | b"capturetheflag" | b"capture_the_flag" => Some(Self::CaptureTheFlag),
            b"koth" | b"hq" | b"headquarters" => Some(Self::Headquarters),
            _ => None,
        }
    }

    pub fn parse_ascii_ignore_case(s: &str) -> Option<Self> {
        let mut buf = [0u8; 32];
        let bytes = s.trim().as_bytes();
        if bytes.len() > buf.len() {
            return None;
        }
        for (i, &b) in bytes.iter().enumerate() {
            buf[i] = b.to_ascii_lowercase();
        }
        Self::parse(core::str::from_utf8(&buf[..bytes.len()]).ok()?)
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::FreeForAll => ffa::GAMETYPE_TOKEN,
            Self::Demolition => dd::GAMETYPE_TOKEN,
            Self::Domination => dom::GAMETYPE_TOKEN,
            Self::Sandbox => crate::sandbox::GAMETYPE_TOKEN,
            Self::TeamDeathmatch => war::GAMETYPE_TOKEN,
            Self::SearchAndDestroy => sd::GAMETYPE_TOKEN,
            Self::Sabotage => sab::GAMETYPE_TOKEN,
            Self::CaptureTheFlag => ctf::GAMETYPE_TOKEN,
            Self::Headquarters => koth::GAMETYPE_TOKEN,
        }
    }

    pub fn wire_tag(self) -> u8 {
        self as u8
    }

    pub fn from_wire_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::FreeForAll),
            1 => Some(Self::Demolition),
            2 => Some(Self::Domination),
            3 => Some(Self::Sandbox),
            4 => Some(Self::TeamDeathmatch),
            6 => Some(Self::SearchAndDestroy),
            7 => Some(Self::Sabotage),
            8 => Some(Self::CaptureTheFlag),
            9 => Some(Self::Headquarters),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::FreeForAll => ffa::DISPLAY_NAME,
            Self::Demolition => dd::DISPLAY_NAME,
            Self::Domination => dom::DISPLAY_NAME,
            Self::Sandbox => crate::sandbox::DISPLAY_NAME,
            Self::TeamDeathmatch => war::DISPLAY_NAME,
            Self::SearchAndDestroy => sd::DISPLAY_NAME,
            Self::Sabotage => sab::DISPLAY_NAME,
            Self::CaptureTheFlag => ctf::DISPLAY_NAME,
            Self::Headquarters => koth::DISPLAY_NAME,
        }
    }

    pub fn is_team(self) -> bool {
        !matches!(
            self,
            Self::FreeForAll | Self::Sandbox
        )
    }

    pub fn is_free_for_all(self) -> bool {
        matches!(self, Self::FreeForAll)
    }

    pub fn team_start_classname(self, axis: bool) -> Option<&'static str> {
        match self {
            Self::FreeForAll | Self::Sandbox => None,
            Self::Domination => Some(if axis {
                dom::START_SPAWN_AXIS
            } else {
                dom::START_SPAWN_ALLIES
            }),
            Self::Demolition => Some(if axis {
                dd::START_SPAWN_DEFENDER
            } else {
                dd::START_SPAWN_ATTACKER
            }),
            Self::TeamDeathmatch | Self::Headquarters => Some(if axis {
                war::START_SPAWN_AXIS
            } else {
                war::START_SPAWN_ALLIES
            }),
            // Search and Destroy has no start spawns: every round uses the
            // side's own spawns.
            Self::SearchAndDestroy => None,
            Self::Sabotage => Some(if axis {
                sab::START_SPAWN_AXIS
            } else {
                sab::START_SPAWN_ALLIES
            }),
            Self::CaptureTheFlag => Some(if axis {
                ctf::START_SPAWN_AXIS
            } else {
                ctf::START_SPAWN_ALLIES
            }),
        }
    }

    pub fn team_grid_classnames(self, axis: bool) -> &'static [&'static str] {
        match self {
            Self::FreeForAll | Self::Sandbox => &[],
            Self::Domination => &[dom::SPAWN_CLASSNAME],
            Self::TeamDeathmatch | Self::Headquarters => &[war::SPAWN_CLASSNAME],
            Self::SearchAndDestroy if axis => &[sd::SPAWN_DEFENDER],
            Self::SearchAndDestroy => &[sd::SPAWN_ATTACKER],
            Self::Sabotage if axis => &[sab::SPAWN_AXIS],
            Self::Sabotage => &[sab::SPAWN_ALLIES],
            Self::CaptureTheFlag if axis => &[ctf::SPAWN_AXIS],
            Self::CaptureTheFlag => &[ctf::SPAWN_ALLIES],
            Self::Demolition => {
                if axis {
                    &[
                        dd::SPAWN_DEFENDER,
                        dd::SPAWN_DEFENDER_A,
                        dd::SPAWN_DEFENDER_B,
                    ]
                } else {
                    &[
                        dd::SPAWN_ATTACKER,
                        dd::SPAWN_ATTACKER_A,
                        dd::SPAWN_ATTACKER_B,
                    ]
                }
            }
        }
    }

    /// Modes whose sides are attackers and defenders; the "axis" spawns are
    /// the defenders', whichever team defends this round.
    pub fn has_attackers(self) -> bool {
        matches!(self, Self::Demolition | Self::SearchAndDestroy)
    }

    /// Modes played in rounds with a bomb, whose clock the objective code runs.
    pub fn is_bomb_mode(self) -> bool {
        matches!(
            self,
            Self::Demolition | Self::SearchAndDestroy | Self::Sabotage
        )
    }

    pub fn gameobjects_allowed(self) -> &'static [&'static str] {
        crate::gameobjects::allowed_after_main(self)
    }
}

//! How well a bot plays, after Black Ops' Combat Training bots: the
//! `sv_bot*` values `maps/mp/gametypes/_bot.gsc bot_set_difficulty` sets for
//! each difficulty.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BotDifficulty {
    Easy = 0,
    #[default]
    Normal = 1,
    Hard = 2,
    /// Black Ops' "fu" setting.
    Veteran = 3,
}

impl BotDifficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Normal, Self::Hard, Self::Veteran];

    pub fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "easy" | "recruit" => Some(Self::Easy),
            "normal" | "regular" => Some(Self::Normal),
            "hard" | "hardened" => Some(Self::Hard),
            "veteran" | "fu" => Some(Self::Veteran),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
            Self::Veteran => "veteran",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Easy => "RECRUIT",
            Self::Normal => "REGULAR",
            Self::Hard => "HARDENED",
            Self::Veteran => "VETERAN",
        }
    }

    pub fn skill(self) -> Skill {
        match self {
            Self::Veteran => Skill {
                reaction_ms: (30, 100),
                fov_deg: 160.0,
                yaw_speed: 14.0,
                pitch_error: (-5.0, 10.0),
                lead_bias: 2.0,
                fire_pause_ms: (100, 300),
                ads_ms: (3000, 5000),
                crouch_ms: (100, 400),
                strafe_chance: 1.0,
                strafe_ms: (3000, 6000),
                sprint_distance: 512.0,
                melee_distance: 80.0,
                grenades: true,
                grenade_ms: (1500, 4000),
                head_chance: 0.35,
            },
            Self::Hard => Skill {
                reaction_ms: (400, 700),
                fov_deg: 100.0,
                yaw_speed: 8.0,
                pitch_error: (-5.0, 10.0),
                lead_bias: 2.0,
                fire_pause_ms: (400, 600),
                ads_ms: (3000, 5000),
                crouch_ms: (100, 400),
                strafe_chance: 0.9,
                strafe_ms: (3000, 6000),
                sprint_distance: 512.0,
                melee_distance: 80.0,
                grenades: true,
                grenade_ms: (1500, 4000),
                head_chance: 0.25,
            },
            Self::Easy => Skill {
                reaction_ms: (1200, 1600),
                fov_deg: 50.0,
                yaw_speed: 2.0,
                pitch_error: (-20.0, 40.0),
                lead_bias: 8.0,
                fire_pause_ms: (900, 1000),
                ads_ms: (3000, 5000),
                crouch_ms: (4000, 6000),
                strafe_chance: 0.1,
                strafe_ms: (3000, 6000),
                sprint_distance: 1024.0,
                melee_distance: 40.0,
                grenades: false,
                grenade_ms: (1500, 4000),
                head_chance: 0.05,
            },
            Self::Normal => Skill {
                reaction_ms: (800, 1200),
                fov_deg: 70.0,
                yaw_speed: 4.0,
                pitch_error: (-10.0, 20.0),
                lead_bias: 4.0,
                fire_pause_ms: (600, 800),
                ads_ms: (3000, 5000),
                crouch_ms: (2000, 4000),
                strafe_chance: 0.6,
                strafe_ms: (3000, 6000),
                sprint_distance: 512.0,
                melee_distance: 80.0,
                grenades: true,
                grenade_ms: (1500, 4000),
                head_chance: 0.15,
            },
        }
    }
}

/// One difficulty's numbers. Ranges are `(min, max)` and drawn per use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skill {
    /// `sv_botMin/MaxReactionTime`: from first sight to the first shot.
    pub reaction_ms: (u32, u32),
    /// `sv_botFov`: the cone a bot notices enemies in.
    pub fov_deg: f32,
    /// `sv_botYawSpeed`, degrees per 25 ms frame.
    pub yaw_speed: f32,
    /// `sv_botPitchUp/Down`: how far below and above the chest a fresh aim
    /// lands, in units; it settles onto the target while tracking.
    pub pitch_error: (f32, f32),
    /// `sv_botTargetLeadBias`: larger leads a moving target worse.
    pub lead_bias: f32,
    /// `sv_botMin/MaxFireTime`: the pause between bursts.
    pub fire_pause_ms: (u32, u32),
    /// `sv_botMin/MaxAdsTime`: how long a bot stays aimed down sights.
    pub ads_ms: (u32, u32),
    /// `sv_botMin/MaxCrouchTime`: how long a mid-fight crouch lasts.
    pub crouch_ms: (u32, u32),
    /// `sv_botStrafeChance`: the chance a fight is fought strafing.
    pub strafe_chance: f32,
    /// `sv_botMin/MaxStrafeTime`: how long before strafing turns around.
    pub strafe_ms: (u32, u32),
    /// `sv_botSprintDistance`: sprint only toward goals at least this far.
    pub sprint_distance: f32,
    /// `sv_botMeleeDist`: knife range.
    pub melee_distance: f32,
    /// `sv_botAllowGrenades`.
    pub grenades: bool,
    /// `sv_botMin/MaxGrenadeTime`: the wait between throws.
    pub grenade_ms: (u32, u32),
    /// The chance an engagement aims for the head (ours; BO1's code-side
    /// aim has no script value for it).
    pub head_chance: f32,
}

impl Skill {
    /// Turn rate in degrees per millisecond.
    pub fn yaw_deg_per_ms(&self) -> f32 {
        self.yaw_speed / 25.0
    }

    /// How quickly a fresh aim error settles, in milliseconds: faster turners
    /// also settle faster.
    pub fn settle_ms(&self) -> f32 {
        3200.0 / self.yaw_speed.max(1.0)
    }
}

static DIFFICULTY: AtomicU8 = AtomicU8::new(u8::MAX);

/// The difficulty every bot plays at: the lobby's choice, else
/// `IW4L_BOT_DIFFICULTY`, else Regular.
pub fn difficulty() -> BotDifficulty {
    match DIFFICULTY.load(Ordering::Relaxed) {
        0 => BotDifficulty::Easy,
        1 => BotDifficulty::Normal,
        2 => BotDifficulty::Hard,
        3 => BotDifficulty::Veteran,
        _ => std::env::var("IW4L_BOT_DIFFICULTY")
            .ok()
            .as_deref()
            .and_then(BotDifficulty::parse)
            .unwrap_or_default(),
    }
}

pub fn set_difficulty(difficulty: BotDifficulty) {
    DIFFICULTY.store(difficulty as u8, Ordering::Relaxed);
}

/// A small deterministic generator per bot, for the skill draws.
#[derive(Clone, Copy, Debug)]
pub struct SkillRng(u64);

impl SkillRng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, (min, max): (u32, u32)) -> u32 {
        min + (self.next_f32() * max.saturating_sub(min) as f32) as u32
    }

    pub fn range_f32(&mut self, (min, max): (f32, f32)) -> f32 {
        min + self.next_f32() * (max - min)
    }
}

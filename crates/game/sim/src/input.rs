use playerstate_iw4::UserCmd;

use crate::identities::MatchPhase;
use crate::world::ClientId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClassId(pub u32);

pub type ActionRequestId = u32;

/// Marks a loadout's class id as a player's own class (`SelectOwnClass`), so it
/// never matches a row of the host's class table.
pub const OWN_CLASS_FLAG: u32 = 1 << 31;

/// A player's own class as sent with `ClientAction::SelectOwnClass`. Weapon
/// ids index the shared weapon table, which admission checks is identical.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnClass {
    /// The slot the player picked in their own class list.
    pub slot: u32,
    pub primary: u32,
    pub secondary: u32,
    pub primary_attachments: [u32; 4],
    pub secondary_attachments: [u32; 4],
    pub lethal: u32,
    pub tactical: u32,
    pub equipment: u32,
    pub perks: crate::ClassPerks,
    pub extra_offhand: crate::ExtraOffhand,
    pub camos: [u8; 2],
    pub streaks: [u8; 3],
}

impl OwnClass {
    pub fn from_def(slot: u32, def: &crate::ClassDef) -> Self {
        Self {
            slot,
            primary: def.primary,
            secondary: def.secondary,
            primary_attachments: def.primary_attachments,
            secondary_attachments: def.secondary_attachments,
            lethal: def.lethal,
            tactical: def.tactical,
            equipment: def.equipment,
            perks: def.perks,
            extra_offhand: def.extra_offhand,
            camos: def.camos,
            streaks: def.streaks,
        }
    }

    /// The class this pick wears on the host. Deathstreaks stay with the
    /// host's table (jmod has none).
    pub fn to_def(&self) -> crate::ClassDef {
        let mut def = crate::ClassDef::primary_secondary(
            ClassId(OWN_CLASS_FLAG | self.slot),
            1,
            self.primary,
            self.secondary,
        );
        def.primary_attachments = self.primary_attachments;
        def.secondary_attachments = self.secondary_attachments;
        def.lethal = self.lethal;
        def.tactical = self.tactical;
        def.equipment = self.equipment;
        def.perks = self.perks;
        def.extra_offhand = self.extra_offhand;
        def.camos = self.camos;
        def.streaks = self.streaks;
        def
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClientAction {
    JoinMatch {
        request_id: ActionRequestId,
    },

    LeaveMatch {
        request_id: ActionRequestId,
    },

    SelectClass {
        request_id: ActionRequestId,
        class_id: ClassId,
        revision: u32,
    },

    /// A networked player's pick of one of their own custom classes: the
    /// loadout travels with the pick, so each player keeps their own classes
    /// in a match instead of needing the host's class table.
    SelectOwnClass {
        request_id: ActionRequestId,
        class: OwnClass,
    },

    GiveWeapon {
        request_id: ActionRequestId,
        weapon: u32,
    },

    ChangeWeaponConfiguration {
        request_id: ActionRequestId,
        from: u32,
        to: u32,
    },

    ForceDeath {
        request_id: ActionRequestId,
    },

    /// The in-game menu's Change Team: switch to the other team, dying
    /// without it counting, and respawn there.
    ChangeTeam {
        request_id: ActionRequestId,
    },

    SpawnClient {
        request_id: ActionRequestId,
    },

    ForceSpawn {
        request_id: ActionRequestId,
        pick: SpawnPick,
    },

    SpawnIntermission {
        request_id: ActionRequestId,
    },

    SetMatchPhase {
        request_id: ActionRequestId,
        phase: MatchPhase,
    },

    Move {
        request_id: ActionRequestId,
        origin: [f32; 3],
        angles: [f32; 3],
    },

    BeginScriptMoverRotateVelocity {
        request_id: ActionRequestId,
        speed: f32,
    },

    DebugDamage {
        request_id: ActionRequestId,
        amount: i32,
    },

    SetName {
        request_id: ActionRequestId,
        name: [u8; 16],
    },

    UseCopycat {
        request_id: ActionRequestId,
    },

    /// The player's next `SelectClass` / `SelectOwnClass` applies at their
    /// next spawn; a living player keeps the life they are in.
    ClassChangeNextLife {
        request_id: ActionRequestId,
    },

    SetCheat {
        request_id: ActionRequestId,
        cheat: Cheat,
        on: bool,
    },

    DropWeapon {
        request_id: ActionRequestId,
    },

    /// Trickshot: one kill from the score limit (needs cheats).
    GiveLast {
        request_id: ActionRequestId,
    },

    /// Trickshot: explosive bullets' reach, 1-5 (needs cheats).
    SetEbStrength {
        request_id: ActionRequestId,
        level: u8,
    },

    SetPhysics {
        request_id: ActionRequestId,
        physics: PhysicsTweaks,
    },

    SetMode {
        request_id: ActionRequestId,
        mode: CustomMode,
    },

    Sandbox {
        request_id: ActionRequestId,
        op: crate::SandboxOp,
    },

    /// Wear an outfit (`outfits::outfit_id`) in this match; 0 returns to the
    /// native map/team/class soldier.
    SetAppearance {
        request_id: ActionRequestId,
        outfit: u32,
    },

    /// The player's MW2 profile (`frame::PlayerProfile`): rank row, prestige,
    /// calling card (`mp/cardTitleTable.csv` row) and emblem
    /// (`mp/cardIconTable.csv` row), shown on the scoreboard, overhead and on
    /// the killed-by / you-killed cards.
    SetPlayerCard {
        request_id: ActionRequestId,
        rank: i32,
        prestige: i32,
        title: u32,
        icon: u32,
    },
}

/// Custom rules layered on the running match (the mod menu's MODES tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CustomMode {
    #[default]
    Normal,
    HeadshotsOnly,
    KnifeOnly,
    GunGame,
}

impl CustomMode {
    pub const ALL: [Self; 4] = [
        Self::Normal,
        Self::HeadshotsOnly,
        Self::KnifeOnly,
        Self::GunGame,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::HeadshotsOnly => "headshots",
            Self::KnifeOnly => "knife",
            Self::GunGame => "gungame",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::HeadshotsOnly => "Headshots Only",
            Self::KnifeOnly => "Knife Only",
            Self::GunGame => "Gun Game",
        }
    }

    pub fn tag(self) -> u8 {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0) as u8
    }

    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.get(usize::from(tag)).copied()
    }
}

/// Match-wide movement tuning (the mod menu's physics sliders), applied to
/// every player each tick. Defaults are the retail `g_gravity`, `g_speed` and
/// `jump_height`, and 400 units/s of noclip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsTweaks {
    pub gravity: i32,
    pub speed: i32,
    pub jump_height: f32,
    pub noclip_speed: f32,
    /// How everyone moves (`movestyle`): retail MW2, Titanfall pilot, CS.
    pub style: movement_iw4::MoveStyle,
    /// Just Cause style grappling hook and parachute for everyone (`grapple`).
    pub gear: bool,
}

impl Default for PhysicsTweaks {
    fn default() -> Self {
        Self {
            gravity: 800,
            speed: 190,
            jump_height: 39.0,
            noclip_speed: 400.0,
            style: movement_iw4::MoveStyle::Mw2,
            gear: false,
        }
    }
}

/// Local-match cheats, gated like the other debug actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cheat {
    God,
    InfiniteAmmo,
    Noclip,
    RapidFire,
    NoSpread,
    /// Trickshot: kills enemies near where a shot lands.
    ExplosiveBullets,
    /// Trickshot: every shot kills the enemy nearest the crosshair.
    Aimbot,
    /// Trickshot: a sniper hit always kills (no hitmarkers).
    OneShotSnipers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheatFlags {
    pub god: bool,
    pub infinite_ammo: bool,
    pub noclip: bool,
    pub rapid_fire: bool,
    pub no_spread: bool,
    pub explosive_bullets: bool,
    pub aimbot: bool,
    pub one_shot_snipers: bool,
    /// Explosive bullets' reach, 1 (barely any help) to 5 (as the aimbot);
    /// 0 is the default, 3.
    pub eb_strength: u8,
}

impl CheatFlags {
    /// `eb_strength` with its default filled in.
    pub fn eb_level(self) -> u8 {
        if self.eb_strength == 0 {
            EB_STRENGTH_DEFAULT
        } else {
            self.eb_strength.clamp(1, EB_STRENGTH_MAX)
        }
    }
}

pub const EB_STRENGTH_DEFAULT: u8 = 3;
pub const EB_STRENGTH_MAX: u8 = 5;

impl CheatFlags {
    pub fn set(&mut self, cheat: Cheat, on: bool) {
        match cheat {
            Cheat::God => self.god = on,
            Cheat::InfiniteAmmo => self.infinite_ammo = on,
            Cheat::Noclip => self.noclip = on,
            Cheat::RapidFire => self.rapid_fire = on,
            Cheat::NoSpread => self.no_spread = on,
            Cheat::ExplosiveBullets => self.explosive_bullets = on,
            Cheat::Aimbot => self.aimbot = on,
            Cheat::OneShotSnipers => self.one_shot_snipers = on,
        }
    }

    pub fn get(self, cheat: Cheat) -> bool {
        match cheat {
            Cheat::God => self.god,
            Cheat::InfiniteAmmo => self.infinite_ammo,
            Cheat::Noclip => self.noclip,
            Cheat::RapidFire => self.rapid_fire,
            Cheat::NoSpread => self.no_spread,
            Cheat::ExplosiveBullets => self.explosive_bullets,
            Cheat::Aimbot => self.aimbot,
            Cheat::OneShotSnipers => self.one_shot_snipers,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpawnPick {
    Seeded(u64),
    At { origin: [f32; 3], yaw: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickInput {
    pub cmds: Vec<(ClientId, UserCmd)>,
    pub actions: Vec<(ClientId, ClientAction)>,
}

impl TickInput {
    pub fn from_cmds(cmds: Vec<(ClientId, UserCmd)>) -> Self {
        Self {
            cmds,
            actions: Vec::new(),
        }
    }

    pub fn canonicalize(&mut self) {
        self.cmds.sort_by_key(|(id, _)| id.0);

        self.actions
            .sort_by_key(|(id, action)| (id.0, action_request_id(action)));
    }
}

pub fn action_request_id(action: &ClientAction) -> ActionRequestId {
    match *action {
        ClientAction::JoinMatch { request_id }
        | ClientAction::LeaveMatch { request_id }
        | ClientAction::SelectClass { request_id, .. }
        | ClientAction::SelectOwnClass { request_id, .. }
        | ClientAction::GiveWeapon { request_id, .. }
        | ClientAction::ChangeWeaponConfiguration { request_id, .. }
        | ClientAction::ForceDeath { request_id }
        | ClientAction::ChangeTeam { request_id }
        | ClientAction::SpawnClient { request_id }
        | ClientAction::ForceSpawn { request_id, .. }
        | ClientAction::SpawnIntermission { request_id }
        | ClientAction::SetMatchPhase { request_id, .. }
        | ClientAction::Move { request_id, .. }
        | ClientAction::BeginScriptMoverRotateVelocity { request_id, .. }
        | ClientAction::DebugDamage { request_id, .. }
        | ClientAction::SetName { request_id, .. }
        | ClientAction::UseCopycat { request_id }
        | ClientAction::ClassChangeNextLife { request_id }
        | ClientAction::SetCheat { request_id, .. }
        | ClientAction::DropWeapon { request_id }
        | ClientAction::GiveLast { request_id }
        | ClientAction::SetEbStrength { request_id, .. }
        | ClientAction::SetPhysics { request_id, .. }
        | ClientAction::SetMode { request_id, .. }
        | ClientAction::Sandbox { request_id, .. }
        | ClientAction::SetAppearance { request_id, .. }
        | ClientAction::SetPlayerCard { request_id, .. } => request_id,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Killstreak {
    Uav,
    Airdrop,
    /// MW2's Pave Low (`helicopter_flares`). MW3's strings call it
    /// "Defensive Helicopter"; jmod names it as MW2 does.
    HelicopterFlares,
    PredatorMissile,
    /// NX1's remote mortar: lase three Rods of God from a UAV camera.
    RemoteMortar,
    /// NX1's Exosuit: step into the Ares Juggernaut.
    Exosuit,
    /// NX1's Lock-Seek-Die: ride the Night Raven, lock targets, loose a
    /// salvo of homing missiles. Future Warfare only.
    NightRaven,
    /// MW2: jams the enemy minimap for 30 s.
    CounterUav,
    /// MW2: an automated minigun turret, placed where you stand.
    Sentry,
    /// MW2: a three-jet bombing run along where you look.
    PrecisionAirstrike,
    /// MW2: a bombing run, then a Harrier that hovers and fires on enemies.
    Harrier,
    /// MW2: a Cobra that circles the map and fires on enemies.
    AttackHelicopter,
    /// MW2: four care packages at once.
    EmergencyAirdrop,
    /// MW2: a long carpet-bombing run along where you look.
    StealthBomber,
    /// MW2: ride a helicopter and fire its 20 mm gun.
    ChopperGunner,
    /// MW2: ride the AC-130 and fire its 105 mm and 40 mm guns.
    Ac130,
    /// MW2: knocks out the enemy's electronics for 60 s.
    Emp,
    /// MW2: kills everyone ten seconds later and ends the game.
    Nuke,
    /// CoD Online: mortar shells scattered around a spot on the map.
    MortarTeam,
    /// CoD Online: twice the shells over a wider spot.
    AdvancedMortarTeam,
    /// CoD Online: enemies stay on the minimap, moving as they move.
    OrbitalVsat,
    /// CoD Online: a remote-controlled car with a bomb, driven by the player.
    RcXd,
    /// CoD Online: a drone that finds an enemy on its own and dives on them.
    HunterKiller,
    /// CoD Online: a turret that shoots down enemy aircraft.
    SamTurret,
    /// CoD Online: a pack of dogs hunts the enemy team.
    AttackDogs,
    /// CoD Online: heavy armor and a machine gun.
    Juggernaut,
}

/// Whose killstreaks a match runs: which are offered, what each costs and
/// what it is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreakSet {
    Mw2,
    /// NX1's, for Future Warfare.
    Nx1,
    CodOnline,
}

impl Killstreak {
    /// Every streak, MW2's first (so a laptop shared with an NX1 stand-in
    /// resolves to MW2's streak in jmod).
    pub const ALL: [Self; 26] = [
        Self::Uav,
        Self::Airdrop,
        Self::CounterUav,
        Self::Sentry,
        Self::PredatorMissile,
        Self::PrecisionAirstrike,
        Self::Harrier,
        Self::AttackHelicopter,
        Self::EmergencyAirdrop,
        Self::HelicopterFlares,
        Self::StealthBomber,
        Self::ChopperGunner,
        Self::Ac130,
        Self::Emp,
        Self::Nuke,
        Self::RemoteMortar,
        Self::Exosuit,
        Self::NightRaven,
        Self::MortarTeam,
        Self::AdvancedMortarTeam,
        Self::OrbitalVsat,
        Self::RcXd,
        Self::HunterKiller,
        Self::SamTurret,
        Self::AttackDogs,
        Self::Juggernaut,
    ];

    /// The streaks the class editor offers in jmod: MW2's set in its menu
    /// order, then the ones MW2 does not have; nothing of NX1's.
    pub const JMOD: [Self; 23] = [
        Self::Uav,
        Self::Airdrop,
        Self::CounterUav,
        Self::Sentry,
        Self::PredatorMissile,
        Self::PrecisionAirstrike,
        Self::Harrier,
        Self::AttackHelicopter,
        Self::EmergencyAirdrop,
        Self::HelicopterFlares,
        Self::StealthBomber,
        Self::ChopperGunner,
        Self::Ac130,
        Self::Emp,
        Self::Nuke,
        Self::RcXd,
        Self::HunterKiller,
        Self::SamTurret,
        Self::MortarTeam,
        Self::AdvancedMortarTeam,
        Self::OrbitalVsat,
        Self::AttackDogs,
        Self::Juggernaut,
    ];

    /// The streaks Future Warfare offers: NX1's killstreak table.
    pub const FUTURE_WARFARE: [Self; 7] = [
        Self::Uav,
        Self::Airdrop,
        Self::PredatorMissile,
        Self::RemoteMortar,
        Self::Exosuit,
        Self::NightRaven,
        Self::HelicopterFlares,
    ];

    /// CoD Online's killstreaks, cheapest first.
    pub const COD_ONLINE: [Self; 20] = [
        Self::Uav,
        Self::RcXd,
        Self::CounterUav,
        Self::HunterKiller,
        Self::SamTurret,
        Self::Airdrop,
        Self::PredatorMissile,
        Self::Sentry,
        Self::PrecisionAirstrike,
        Self::MortarTeam,
        Self::AttackHelicopter,
        Self::ChopperGunner,
        Self::AdvancedMortarTeam,
        Self::OrbitalVsat,
        Self::HelicopterFlares,
        Self::AttackDogs,
        Self::Juggernaut,
        Self::Ac130,
        Self::Emp,
        Self::Nuke,
    ];

    /// The streaks a set offers.
    #[must_use]
    pub fn offered(set: StreakSet) -> &'static [Self] {
        match set {
            StreakSet::Mw2 => &Self::JMOD,
            StreakSet::Nx1 => &Self::FUTURE_WARFARE,
            StreakSet::CodOnline => &Self::COD_ONLINE,
        }
    }

    /// Kills in a row that earn it.
    #[must_use]
    pub const fn kills(self, set: StreakSet) -> i32 {
        if matches!(set, StreakSet::CodOnline) {
            match self {
                Self::Airdrop => return 5,
                Self::ChopperGunner => return 7,
                Self::Ac130 => return 12,
                _ => {}
            }
        }
        match self {
            Self::Uav | Self::RcXd => 3,
            Self::Airdrop | Self::CounterUav | Self::HunterKiller | Self::SamTurret => 4,
            Self::Sentry | Self::PredatorMissile => 5,
            Self::PrecisionAirstrike | Self::MortarTeam => 6,
            Self::Harrier | Self::AttackHelicopter | Self::RemoteMortar | Self::NightRaven => 7,
            Self::EmergencyAirdrop | Self::AdvancedMortarTeam | Self::OrbitalVsat => 8,
            Self::HelicopterFlares | Self::StealthBomber | Self::Exosuit => 9,
            Self::AttackDogs => 10,
            Self::ChopperGunner | Self::Ac130 | Self::Juggernaut => 11,
            Self::Emp => 15,
            Self::Nuke => 25,
        }
    }

    #[must_use]
    pub const fn weapon(self) -> &'static str {
        match self {
            Self::Uav => "killstreak_uav_mp",
            Self::Airdrop => AIRDROP_MARKER_WEAPON,
            Self::HelicopterFlares => "killstreak_helicopter_flares_mp",
            Self::PredatorMissile => "killstreak_predator_missile_mp",
            Self::CounterUav => "killstreak_counter_uav_mp",
            Self::Sentry => "killstreak_sentry_mp",
            Self::PrecisionAirstrike => "killstreak_precision_airstrike_mp",
            Self::Harrier => "killstreak_harrier_airstrike_mp",
            Self::AttackHelicopter => "killstreak_helicopter_mp",
            Self::EmergencyAirdrop => AIRDROP_MEGA_MARKER_WEAPON,
            Self::StealthBomber => "killstreak_stealth_airstrike_mp",
            Self::ChopperGunner => "killstreak_helicopter_minigun_mp",
            Self::Ac130 => "killstreak_ac130_mp",
            Self::Emp => "killstreak_emp_mp",
            Self::Nuke => "killstreak_nuke_mp",
            // NX1's killstreak_remote_mortar_mp is not in MW2's zones; the
            // AC-130 laptop stands in.
            Self::RemoteMortar => "killstreak_ac130_mp",
            // For NX1's killstreak_ares_mp, likewise absent.
            Self::Exosuit => "killstreak_emp_mp",
            Self::NightRaven => "killstreak_helicopter_minigun_mp",
            // CoD Online has no Harrier, Stealth Bomber or Emergency Airdrop:
            // their laptops call these.
            Self::MortarTeam => "killstreak_stealth_airstrike_mp",
            Self::AdvancedMortarTeam => "killstreak_harrier_airstrike_mp",
            Self::OrbitalVsat => "killstreak_nuke_mp",
            // MW2 has no laptop for these: they are called with one of its
            // others (the streak itself is what the player owns).
            Self::RcXd => "killstreak_predator_missile_mp",
            Self::HunterKiller => "killstreak_uav_mp",
            Self::SamTurret => "killstreak_sentry_mp",
            Self::AttackDogs => "killstreak_counter_uav_mp",
            Self::Juggernaut => "killstreak_emp_mp",
        }
    }

    #[must_use]
    pub const fn pickup_splash(self) -> &'static str {
        match self {
            Self::Uav => "uav_pickup",
            Self::Airdrop => "airdrop_pickup",
            Self::HelicopterFlares => "helicopter_flares_pickup",
            Self::PredatorMissile => "predator_missile_pickup",
            Self::CounterUav => "counter_uav_pickup",
            Self::Sentry => "sentry_pickup",
            Self::PrecisionAirstrike => "precision_airstrike_pickup",
            Self::Harrier => "harrier_airstrike_pickup",
            Self::AttackHelicopter => "helicopter_pickup",
            Self::EmergencyAirdrop => "airdrop_mega_pickup",
            Self::StealthBomber => "stealth_airstrike_pickup",
            Self::ChopperGunner => "helicopter_minigun_pickup",
            Self::Ac130 => "ac130_pickup",
            Self::Emp => "emp_pickup",
            Self::Nuke => "nuke_pickup",
            Self::RemoteMortar => "remote_mortar_pickup",
            Self::Exosuit => "exosuit_pickup",
            Self::NightRaven => "lockseekdie_pickup",
            Self::MortarTeam => "mortar_pickup",
            Self::AdvancedMortarTeam => "mortar_advanced_pickup",
            Self::OrbitalVsat => "sr71_pickup",
            Self::RcXd => "rcbomb_pickup",
            Self::HunterKiller => "missile_drone_pickup",
            Self::SamTurret => "sam_turret_pickup",
            Self::AttackDogs => "dogs_pickup",
            Self::Juggernaut => "juggernaut_pickup",
        }
    }

    /// The killstreak table's reference, as class files store it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Uav => "uav",
            Self::Airdrop => "airdrop",
            Self::HelicopterFlares => "helicopter_flares",
            Self::PredatorMissile => "predator_missile",
            Self::CounterUav => "counter_uav",
            Self::Sentry => "sentry",
            Self::PrecisionAirstrike => "precision_airstrike",
            Self::Harrier => "harrier_airstrike",
            Self::AttackHelicopter => "helicopter",
            Self::EmergencyAirdrop => "airdrop_mega",
            Self::StealthBomber => "stealth_airstrike",
            Self::ChopperGunner => "helicopter_minigun",
            Self::Ac130 => "ac130",
            Self::Emp => "emp",
            Self::Nuke => "nuke",
            Self::RemoteMortar => "remote_mortar",
            Self::Exosuit => "exosuit",
            Self::NightRaven => "lockseekdie",
            Self::MortarTeam => "mortar",
            Self::AdvancedMortarTeam => "mortar_advanced",
            Self::OrbitalVsat => "sr71",
            Self::RcXd => "rcbomb",
            Self::HunterKiller => "missile_drone",
            Self::SamTurret => "sam_turret",
            Self::AttackDogs => "dogs",
            Self::Juggernaut => "juggernaut",
        }
    }

    /// MW2's English name, for jmod's class editor.
    #[must_use]
    pub const fn title(self, set: StreakSet) -> &'static str {
        if matches!(set, StreakSet::CodOnline) {
            match self {
                Self::Uav => return "UAV Recon",
                Self::Nuke => return "M.O.A.B.",
                _ => {}
            }
        }
        match self {
            Self::Uav => "UAV",
            Self::Airdrop => "Care Package",
            Self::HelicopterFlares => "Pave Low",
            Self::PredatorMissile => "Predator Missile",
            Self::CounterUav => "Counter-UAV",
            Self::Sentry => "Sentry Gun",
            Self::PrecisionAirstrike => "Precision Airstrike",
            Self::Harrier => "Harrier Strike",
            Self::AttackHelicopter => "Attack Helicopter",
            Self::EmergencyAirdrop => "Emergency Airdrop",
            Self::StealthBomber => "Stealth Bomber",
            Self::ChopperGunner => "Chopper Gunner",
            Self::Ac130 => "AC-130",
            Self::Emp => "EMP",
            Self::Nuke => "Tactical Nuke",
            Self::RemoteMortar => "Remote Mortar",
            Self::Exosuit => "Exosuit",
            Self::NightRaven => "Night Raven",
            Self::MortarTeam => "Mortar Team",
            Self::AdvancedMortarTeam => "Advanced Mortar Team",
            Self::OrbitalVsat => "Orbital VSAT",
            Self::RcXd => "RC-XD",
            Self::HunterKiller => "Hunter Killer Drone",
            Self::SamTurret => "SAM Turret",
            Self::AttackDogs => "Attack Dogs",
            Self::Juggernaut => "Juggernaut",
        }
    }

    /// MW2's one-line description, for jmod's class editor.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Uav => "Shows enemies on the minimap.",
            Self::Airdrop => "Airdrop a random killstreak or ammo.",
            Self::HelicopterFlares => "Heavily armored assault helicopter.",
            Self::PredatorMissile => "Remote-controlled missile.",
            Self::CounterUav => "Jams the enemy radar.",
            Self::Sentry => "Automated gun turret.",
            Self::PrecisionAirstrike => "Directional airstrike.",
            Self::Harrier => "Airstrike plus a Harrier that guards the area.",
            Self::AttackHelicopter => "Support helicopter.",
            Self::EmergencyAirdrop => "Airdrop four care packages.",
            Self::StealthBomber => "Carpet bomb a long strip, unseen by radar.",
            Self::ChopperGunner => "Be the gunner of an attack helicopter.",
            Self::Ac130 => "Be the gunner of an AC-130.",
            Self::Emp => "Disables enemy electronics.",
            Self::Nuke => "Ends the game.",
            Self::RemoteMortar => "Remotely control the UAV's laser targeting for 3 rods.",
            Self::Exosuit => "Step into the Ares Juggernaut.",
            Self::NightRaven => "Cluster bombs with homing capability.",
            Self::MortarTeam => "Call mortar shells down on a spot on the map.",
            Self::AdvancedMortarTeam => "A longer, wider mortar barrage.",
            Self::OrbitalVsat => "Shows enemies on the minimap as they move.",
            Self::RcXd => "Drive a car bomb into the enemy.",
            Self::HunterKiller => "A thrown drone that seeks out an enemy.",
            Self::SamTurret => "A turret that shoots down enemy aircraft.",
            Self::AttackDogs => "A pack of dogs that hunts the enemy.",
            Self::Juggernaut => "Wear heavy armor and carry a machine gun.",
        }
    }

    /// MW2's killstreak icon image.
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Uav => "specialty_uav",
            Self::Airdrop => "specialty_care_package",
            Self::HelicopterFlares => "specialty_heli_flares",
            Self::PredatorMissile | Self::RemoteMortar => "specialty_predator_missile",
            Self::CounterUav => "specialty_counter_uav",
            Self::Sentry => "specialty_airdrop_sentry",
            Self::PrecisionAirstrike => "specialty_precision_airstrike",
            Self::Harrier => "specialty_harrier_strike",
            Self::AttackHelicopter => "specialty_heli_support",
            Self::EmergencyAirdrop | Self::Exosuit => "specialty_emergency_airdrop",
            Self::StealthBomber => "specialty_stealth_bomber",
            Self::ChopperGunner | Self::NightRaven => "specialty_cobra_gunner",
            Self::Ac130 => "specialty_ac130",
            Self::Emp => "specialty_emp",
            Self::Nuke => "specialty_nuke",
            Self::MortarTeam => "codol:material/specialty_mortar_shell_crate",
            Self::AdvancedMortarTeam => "codol:material/specialty_mortarshell_crate",
            Self::OrbitalVsat => "codol:material/specialty_spy_sat_crate",
            Self::RcXd => "codol:material/specialty_rcbomb_crate",
            Self::HunterKiller => "codol:material/specialty_predator_missile",
            Self::SamTurret => "codol:material/hud_ks_sam_turret",
            Self::AttackDogs => "codol:material/specialty_dogs_crate",
            Self::Juggernaut => "codol:material/specialty_blastshield",
        }
    }

    /// Whether the streak plays close enough to its game to be offered. All do
    /// now; one that returns false shows greyed out as "(Unavailable)" in the
    /// class editor, and saved classes drop it when they load.
    #[must_use]
    pub const fn ready(self) -> bool {
        true
    }

    /// Streaks that are NX1's alone: the Exosuit hands out NX1's Ares
    /// minigun, which only Future Warfare loads, and the Night Raven
    /// (Lock-Seek-Die) and the Remote Mortar are not in jmod's MW2 set.
    #[must_use]
    pub const fn needs_nx1(self) -> bool {
        matches!(self, Self::Exosuit | Self::NightRaven | Self::RemoteMortar)
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The streak a laptop or marker weapon calls in this edition.
    #[must_use]
    pub fn for_weapon(weapon: &str, set: StreakSet) -> Option<Self> {
        // A laptop two streaks share is MW2's own streak's (`ALL` lists
        // those first).
        let offered = Self::offered(set);
        Self::ALL.into_iter().find(|s| s.weapon() == weapon && offered.contains(s))
    }

    #[must_use]
    pub const fn wire_tag(self) -> u8 {
        match self {
            Self::Uav => 0,
            Self::Airdrop => 1,
            Self::HelicopterFlares => 2,
            Self::PredatorMissile => 3,
            Self::RemoteMortar => 4,
            Self::Exosuit => 5,
            Self::NightRaven => 6,
            Self::CounterUav => 7,
            Self::Sentry => 8,
            Self::PrecisionAirstrike => 9,
            Self::Harrier => 10,
            Self::AttackHelicopter => 11,
            Self::EmergencyAirdrop => 12,
            Self::StealthBomber => 13,
            Self::ChopperGunner => 14,
            Self::Ac130 => 15,
            Self::Emp => 16,
            Self::Nuke => 17,
            Self::MortarTeam => 18,
            Self::AdvancedMortarTeam => 19,
            Self::OrbitalVsat => 20,
            Self::RcXd => 21,
            Self::HunterKiller => 22,
            Self::SamTurret => 23,
            Self::AttackDogs => 24,
            Self::Juggernaut => 25,
        }
    }

    #[must_use]
    pub const fn from_wire_tag(tag: u8) -> Option<Self> {
        Some(match tag {
            0 => Self::Uav,
            1 => Self::Airdrop,
            2 => Self::HelicopterFlares,
            3 => Self::PredatorMissile,
            4 => Self::RemoteMortar,
            5 => Self::Exosuit,
            6 => Self::NightRaven,
            7 => Self::CounterUav,
            8 => Self::Sentry,
            9 => Self::PrecisionAirstrike,
            10 => Self::Harrier,
            11 => Self::AttackHelicopter,
            12 => Self::EmergencyAirdrop,
            13 => Self::StealthBomber,
            14 => Self::ChopperGunner,
            15 => Self::Ac130,
            16 => Self::Emp,
            17 => Self::Nuke,
            18 => Self::MortarTeam,
            19 => Self::AdvancedMortarTeam,
            20 => Self::OrbitalVsat,
            21 => Self::RcXd,
            22 => Self::HunterKiller,
            23 => Self::SamTurret,
            24 => Self::AttackDogs,
            25 => Self::Juggernaut,
            _ => return None,
        })
    }
}

pub const DEFAULT_LOADOUT: [Killstreak; 4] = [
    Killstreak::Uav,
    Killstreak::Airdrop,
    Killstreak::PredatorMissile,
    Killstreak::HelicopterFlares,
];

/// CoD Online's default streaks: its three slots.
pub const COD_ONLINE_DEFAULT_LOADOUT: [Killstreak; 3] = [
    Killstreak::Uav,
    Killstreak::PredatorMissile,
    Killstreak::HelicopterFlares,
];

/// The streaks a class that picked none runs.
#[must_use]
pub fn default_loadout(set: StreakSet) -> &'static [Killstreak] {
    match set {
        StreakSet::CodOnline => &COD_ONLINE_DEFAULT_LOADOUT,
        StreakSet::Mw2 | StreakSet::Nx1 => &DEFAULT_LOADOUT,
    }
}

// NX1 `_rodsofgod.gsc`: the camera rides 6500 units out along (4000, 0,
// 3000) from the UAV rig; three rods, two seconds apart, each landing a
// second after the laser; RadiusDamage(400, 200, 50); 45 s on station.
pub const REMOTE_MORTAR_CAMERA_OFFSET: [f32; 3] = [5_200.0, 0.0, 3_900.0];
pub const REMOTE_MORTAR_SHOTS: u8 = 3;
pub const REMOTE_MORTAR_SHOT_GAP_MS: i32 = 2_000;
pub const REMOTE_MORTAR_STRIKE_DELAY_MS: i32 = 1_000;
pub const REMOTE_MORTAR_TIMEOUT_MS: i32 = 45_000;
pub const REMOTE_MORTAR_TRACE: f32 = 15_000.0;
pub const REMOTE_MORTAR_RADIUS: f32 = 400.0;
pub const REMOTE_MORTAR_DAMAGE: [f32; 2] = [200.0, 50.0];
// NX1 `_lockseekdie.gsc`: 40 s on station; a lock takes the enemy nearest
// the aim point within RADIUS_FOR_LSD_TARGETING (500) in sight, sparing
// Blind Eye and anyone spawned in the last 5 s; firing looses one missile
// from each of tags 33-45 (13), the first ones homing on the locked players
// in order, the rest flying 5000 straight ahead. NX1 flies the Raven along
// the map's LSD nodes; here it circles the map's middle. The missiles' own
// weapon files are not in the zones read, so their speed and blast are
// estimates.
pub const NIGHT_RAVEN_TIMEOUT_MS: i32 = 40_000;
pub const NIGHT_RAVEN_LOCK_RADIUS: f32 = 500.0;
pub const NIGHT_RAVEN_SPAWN_GRACE_MS: i32 = 5_000;
pub const NIGHT_RAVEN_MISSILES: usize = 13;
pub const NIGHT_RAVEN_ORBIT_RADIUS: f32 = 2_000.0;
pub const NIGHT_RAVEN_ORBIT_HEIGHT: f32 = 2_000.0;
pub const NIGHT_RAVEN_ORBIT_PERIOD_MS: f32 = 40_000.0;
pub const NIGHT_RAVEN_FIRE_DELAY_MS: i32 = 1_000;
pub const NIGHT_RAVEN_LEAVE_MS: i32 = 3_000;
pub const NIGHT_RAVEN_MISSILE_SPEED: f32 = 3_000.0;
pub const NIGHT_RAVEN_MISSILE_RADIUS: f32 = 256.0;
pub const NIGHT_RAVEN_MISSILE_DAMAGE: [f32; 2] = [200.0, 50.0];

/// `mp/exosuitTable.csv` specialty_juggersuit: the suit's loadout.
pub const EXOSUIT_LOADOUT: [&str; 4] = [
    "aresminigun_mp",
    "glock_mp",
    "semtex_mp",
    "concussion_grenade_mp",
];
/// `setJuggersuit`: moveSpeedScaler .75.
pub const EXOSUIT_MOVE_SPEED_SCALE: f32 = 0.75;
/// `perk_juggersuit*`: percentages of damage the suit lets through.
pub const EXOSUIT_BULLET_PERCENT: i32 = 8;
pub const EXOSUIT_EXPLOSIVE_PERCENT: i32 = 8;
pub const EXOSUIT_MELEE_PERCENT: i32 = 20;

/// The rod falls from this high, so it lands `STRIKE_DELAY` after the laser.
pub const REMOTE_MORTAR_ROD_DROP: f32 = 4_000.0;

/// A class's three picked streaks as wire tags, 0xff for an empty slot.
pub const NO_STREAK_TAG: u8 = 0xff;

#[must_use]
pub const fn streak_modifier(hardline: bool) -> i32 {
    if hardline { -1 } else { 0 }
}

pub fn earned(
    loadout: &[Killstreak],
    count: i32,
    last_earned: Option<Killstreak>,
    modifier: i32,
    set: StreakSet,
) -> impl Iterator<Item = (Killstreak, i32)> + '_ {
    let floor = last_earned.map_or(i32::MIN, |s| s.kills(set));
    let mut sorted = [None; Killstreak::ALL.len()];
    for (slot, streak) in sorted.iter_mut().zip(loadout) {
        *slot = Some(*streak);
    }
    sorted.sort_unstable_by_key(|s| s.map_or(i32::MAX, |s| s.kills(set)));
    sorted
        .into_iter()
        .flatten()
        .take_while(move |s| s.kills(set) + modifier <= count)
        .filter(move |s| s.kills(set) > floor)
        .map(move |s| (s, (s.kills(set) + modifier).max(count)))
}

#[must_use]
pub fn is_buzzkill(loadout: &[Killstreak], victim_count: i32, modifier: i32, set: StreakSet) -> bool {
    loadout
        .iter()
        .any(|s| s.kills(set) + modifier == victim_count + 1)
}

pub const UAV_DURATION_MS: u32 = 30_000;

pub const UAV_ORBIT_PERIOD_MS: u32 = 60_000;

pub const UAV_MODEL: &str = "vehicle_uav_static_mp";

pub const RADAR_SWEEP_MS: u32 = 4_000;

pub const AIRDROP_MARKER_WEAPON: &str = "airdrop_marker_mp";

/// MW2's Emergency Airdrop marker: four crates where it lands.
pub const AIRDROP_MEGA_MARKER_WEAPON: &str = "airdrop_mega_marker_mp";

pub const EMERGENCY_AIRDROP_CRATES: usize = 4;

pub const LITTLE_BIRD_MODEL: &str = "vehicle_little_bird_armed";

pub const FLYBY_DISTANCE: f32 = 15_000.0;

pub const FLY_HEIGHT_OVER_SITE: f32 = 850.0;

pub const FLYBY_APPROACH_MPH: f32 = 250.0;

pub const FLYBY_SLOW_AFTER_MS: u32 = 2_000;

/// How long the crate falls from the Little Bird's belly to the ground.
pub const CRATE_DROP_MS: u32 = 1_400;

/// MW2 `_airdrop.gsc`: the Little Bird comes in from a random heading, slows
/// over the marker, hovers, lets the crate go and flies on out.
pub const AIRDROP_APPROACH_MS: i32 = 6_000;
pub const AIRDROP_HOVER_MS: i32 = 700;
/// After the crate leaves, the helicopter speeds away along its heading.
pub const AIRDROP_LEAVE_MS: i32 = 6_000;
const AIRDROP_LEAVE_ACCEL: f32 = 1_200.0;
/// The crate hangs this far under the helicopter's origin.
const CRATE_UNDER_HELI: f32 = 60.0;
/// The crate model's origin is at its middle (its bounds run from about
/// -15.6 to +14.1 in z), so a landed crate's origin sits this far above the
/// ground to rest on it rather than sink halfway in.
pub const CRATE_REST_LIFT: f32 = 15.6;

/// Where a care package's helicopter and crate are, `elapsed_ms` after the
/// marker landed at `site`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirdropPose {
    /// The helicopter's origin and yaw in degrees, while it is in the air.
    pub heli: Option<([f32; 3], f32)>,
    /// The crate's origin, once the helicopter has let it go.
    pub crate_origin: Option<[f32; 3]>,
    /// The crate is on the ground.
    pub landed: bool,
}

/// The heading a drop flies in on: from the drop's id, so every peer agrees.
#[must_use]
pub fn airdrop_yaw_deg(id: u32) -> f32 {
    let mut h = id.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    (h % 360) as f32
}

/// Milliseconds from the marker landing to the crate touching down.
#[must_use]
pub const fn airdrop_ready_ms() -> i32 {
    AIRDROP_APPROACH_MS + AIRDROP_HOVER_MS + CRATE_DROP_MS as i32
}

#[must_use]
pub fn airdrop_pose(site: [f32; 3], id: u32, elapsed_ms: i32) -> AirdropPose {
    let yaw = airdrop_yaw_deg(id);
    let (sin, cos) = (libm::sinf(yaw.to_radians()), libm::cosf(yaw.to_radians()));
    let over = [site[0], site[1], site[2] + FLY_HEIGHT_OVER_SITE];
    let along = |d: f32, climb: f32| [over[0] + cos * d, over[1] + sin * d, over[2] + climb];
    let release = AIRDROP_APPROACH_MS + AIRDROP_HOVER_MS;
    let heli = if elapsed_ms < AIRDROP_APPROACH_MS {
        // Fast at first, slowing to a stop over the marker.
        let u = (elapsed_ms.max(0) as f32 / AIRDROP_APPROACH_MS as f32).clamp(0.0, 1.0);
        let left = (1.0 - u) * (1.0 - u);
        Some((along(-FLYBY_DISTANCE * left, 0.0), yaw))
    } else if elapsed_ms < release {
        Some((over, yaw))
    } else if elapsed_ms < release + AIRDROP_LEAVE_MS {
        let t = (elapsed_ms - release) as f32 / 1000.0;
        let d = 0.5 * AIRDROP_LEAVE_ACCEL * t * t;
        Some((along(d, d * 0.12), yaw))
    } else {
        None
    };
    let (crate_origin, landed) = if elapsed_ms < release {
        (None, false)
    } else {
        let height = FLY_HEIGHT_OVER_SITE - CRATE_UNDER_HELI;
        let fall_s = CRATE_DROP_MS as f32 / 1000.0;
        let gravity = 2.0 * height / (fall_s * fall_s);
        let t = ((elapsed_ms - release) as f32 / 1000.0).min(fall_s);
        let z = (height - 0.5 * gravity * t * t).max(0.0);
        (Some([site[0], site[1], site[2] + CRATE_REST_LIFT + z]), elapsed_ms >= release + CRATE_DROP_MS as i32)
    };
    AirdropPose { heli, crate_origin, landed }
}

pub const CRATE_TIMEOUT_MS: u32 = 90_000;

pub const CRATE_OWNER_USE_MS: i32 = 500;

pub const CRATE_OTHER_USE_MS: i32 = 3_000;

pub const CRATE_USE_RADIUS: f32 = 128.0;

pub const CRATE_FRIENDLY_MODEL: &str = "com_plasticcase_friendly";

pub const CRATE_ENEMY_MODEL: &str = "com_plasticcase_enemy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateContents {
    Ammo,
    Streak(Killstreak),
}

impl CrateContents {
    #[must_use]
    pub const fn wire_tag(self) -> u8 {
        match self {
            Self::Ammo => 0xff,
            Self::Streak(s) => s.wire_tag(),
        }
    }

    #[must_use]
    pub const fn from_wire_tag(tag: u8) -> Option<Self> {
        match tag {
            0xff => Some(Self::Ammo),
            _ => match Killstreak::from_wire_tag(tag) {
                Some(s) => Some(Self::Streak(s)),
                None => None,
            },
        }
    }
}

/// NX1's (Future Warfare's) crate: its own few streaks.
pub const CRATE_WEIGHTS: [(CrateContents, u32); 4] = [
    (CrateContents::Ammo, 17),
    (CrateContents::Streak(Killstreak::Uav), 17),
    (CrateContents::Streak(Killstreak::PredatorMissile), 12),
    (CrateContents::Streak(Killstreak::HelicopterFlares), 5),
];

/// MW2 `_airdrop.gsc` crate weights (jmod).
pub const MW2_CRATE_WEIGHTS: [(CrateContents, u32); 13] = [
    (CrateContents::Ammo, 17),
    (CrateContents::Streak(Killstreak::Uav), 17),
    (CrateContents::Streak(Killstreak::CounterUav), 15),
    (CrateContents::Streak(Killstreak::Sentry), 12),
    (CrateContents::Streak(Killstreak::PredatorMissile), 12),
    (CrateContents::Streak(Killstreak::PrecisionAirstrike), 11),
    (CrateContents::Streak(Killstreak::Harrier), 7),
    (CrateContents::Streak(Killstreak::AttackHelicopter), 7),
    (CrateContents::Streak(Killstreak::HelicopterFlares), 5),
    (CrateContents::Streak(Killstreak::StealthBomber), 5),
    (CrateContents::Streak(Killstreak::ChopperGunner), 3),
    (CrateContents::Streak(Killstreak::Ac130), 3),
    (CrateContents::Streak(Killstreak::Emp), 1),
];

/// CoD Online's crate: the built streaks of its own set.
pub const COD_ONLINE_CRATE_WEIGHTS: [(CrateContents, u32); 13] = [
    (CrateContents::Ammo, 17),
    (CrateContents::Streak(Killstreak::Uav), 17),
    (CrateContents::Streak(Killstreak::CounterUav), 15),
    (CrateContents::Streak(Killstreak::Sentry), 12),
    (CrateContents::Streak(Killstreak::PredatorMissile), 12),
    (CrateContents::Streak(Killstreak::PrecisionAirstrike), 11),
    (CrateContents::Streak(Killstreak::MortarTeam), 11),
    (CrateContents::Streak(Killstreak::AttackHelicopter), 7),
    (CrateContents::Streak(Killstreak::AdvancedMortarTeam), 6),
    (CrateContents::Streak(Killstreak::OrbitalVsat), 6),
    (CrateContents::Streak(Killstreak::HelicopterFlares), 5),
    (CrateContents::Streak(Killstreak::ChopperGunner), 3),
    (CrateContents::Streak(Killstreak::Ac130), 3),
];

#[must_use]
pub fn crate_contents(roll: u32, set: StreakSet) -> CrateContents {
    let weights: &[(CrateContents, u32)] = match set {
        StreakSet::Nx1 => &CRATE_WEIGHTS,
        StreakSet::Mw2 => &MW2_CRATE_WEIGHTS,
        StreakSet::CodOnline => &COD_ONLINE_CRATE_WEIGHTS,
    };
    let total: u32 = weights.iter().map(|(_, w)| w).sum();
    let mut pick = roll % total;
    for &(contents, weight) in weights {
        if pick < weight {
            return contents;
        }
        pick -= weight;
    }
    weights[0].0
}

pub const PAVELOW_MODELS: [&str; 2] = ["vehicle_pavelow_opfor", "vehicle_pavelow"];

pub const PAVELOW_MINIGUN: &str = "pavelow_minigun_mp";

pub const PAVELOW_LOOP_MS: u32 = 60_000;

pub const PAVELOW_DEFAULT_MPH: f32 = 60.0;

pub const PAVELOW_BURST: [u32; 2] = [40, 80];

pub const PAVELOW_SHOT_MS: u32 = 100;

pub const PAVELOW_BURST_PAUSE_MS: [u32; 2] = [1_000, 2_000];

pub const PAVELOW_RANGE: f32 = 3_500.0;

pub const PAVELOW_SPAWN_PROTECTION_MS: i32 = 5_000;

pub const MPH_TO_UNITS: f32 = 17.6;

pub const PREDATOR_PROJECTILE: &str = "remotemissile_projectile_mp";

pub const PREDATOR_LAUNCH_HEIGHT: f32 = 14_000.0;

pub const PREDATOR_LAUNCH_BACK: f32 = 7_000.0;

pub const PREDATOR_TARGET_AHEAD: f32 = 1_500.0;

pub const PREDATOR_PITCH_RANGE: [f32; 2] = [1.0, 87.0];

pub const PREDATOR_PITCH_RATE: f32 = 15.0;

pub const PREDATOR_YAW_RATE: f32 = 20.0;

pub const PREDATOR_SPEED_RANGE: [f32; 2] = [3_000.0, 6_000.0];

pub const PREDATOR_SPEED_UP: f32 = 2_000.0;

pub const PREDATOR_SPEED_DOWN: f32 = 500.0;

pub const PREDATOR_FOV: f32 = 15.0;

pub const PREDATOR_STATIC_MS: i32 = 500;

/// What a circling gunship entry is. MW2's Pave Low, Attack Helicopter and
/// Harrier, and the Sentry Gun (which stands still), share one loop: fly,
/// pick the nearest enemy in sight and range, fire bursts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AirSupport {
    #[default]
    PaveLow,
    AttackHelicopter,
    Harrier,
    Sentry,
    /// CoD Online's turret against aircraft.
    SamTurret,
}

impl AirSupport {
    /// Whether it is in the air, for a SAM turret to shoot at.
    #[must_use]
    pub const fn flies(self) -> bool {
        !matches!(self, Self::Sentry | Self::SamTurret)
    }

    #[must_use]
    pub const fn wire_tag(self) -> u8 {
        match self {
            Self::PaveLow => 0,
            Self::AttackHelicopter => 1,
            Self::Harrier => 2,
            Self::Sentry => 3,
            Self::SamTurret => 4,
        }
    }

    #[must_use]
    pub const fn from_wire_tag(tag: u8) -> Self {
        match tag {
            4 => Self::SamTurret,
            1 => Self::AttackHelicopter,
            2 => Self::Harrier,
            3 => Self::Sentry,
            _ => Self::PaveLow,
        }
    }

    /// Models by side: Axis (OpFor) first, then the rest.
    #[must_use]
    pub const fn models(self) -> [&'static str; 2] {
        match self {
            Self::PaveLow => PAVELOW_MODELS,
            Self::AttackHelicopter => ["vehicle_mi24p_hind_mp", "vehicle_cobra_helicopter_fly_low"],
            Self::Harrier => ["vehicle_av8b_harrier_jet_opfor_mp", "vehicle_av8b_harrier_jet_mp"],
            Self::Sentry => ["sentry_minigun", "sentry_minigun"],
            // Without BO1 or CoD Online the minigun turret stands in.
            Self::SamTurret => [SAM_TURRET_MODEL, SAM_TURRET_MODEL],
        }
    }

    /// The gun its shots are credited to.
    #[must_use]
    pub const fn weapon(self) -> &'static str {
        match self {
            Self::PaveLow | Self::AttackHelicopter => PAVELOW_MINIGUN,
            Self::Harrier => "harrier_20mm_mp",
            Self::Sentry | Self::SamTurret => "sentry_minigun_mp",
        }
    }

    /// MW2: Pave Low and Cobra fly 60 s (the Cobra less armored), the
    /// Harrier guards for 45 s, a sentry runs 90 s.
    #[must_use]
    pub const fn lifetime_ms(self) -> i32 {
        match self {
            Self::PaveLow | Self::AttackHelicopter => 60_000,
            Self::Harrier => 45_000,
            Self::Sentry | Self::SamTurret => 90_000,
        }
    }

    #[must_use]
    pub const fn health(self) -> i32 {
        match self {
            Self::PaveLow => 3_000,
            Self::AttackHelicopter => 1_500,
            Self::Harrier => 1_500,
            Self::Sentry | Self::SamTurret => 1_000,
        }
    }

    /// Circle radius around its center, and height over it.
    #[must_use]
    pub const fn orbit(self) -> (f32, f32) {
        match self {
            Self::PaveLow => (1_800.0, FLY_HEIGHT_OVER_SITE),
            Self::AttackHelicopter => (1_500.0, 1_100.0),
            Self::Harrier => (250.0, 650.0),
            Self::Sentry | Self::SamTurret => (0.0, 0.0),
        }
    }

    #[must_use]
    pub const fn range(self) -> f32 {
        match self {
            Self::PaveLow | Self::AttackHelicopter => PAVELOW_RANGE,
            Self::Harrier => 3_000.0,
            Self::Sentry | Self::SamTurret => 1_800.0,
        }
    }
}

/// MW2 precision airstrike: three jets, five bombs each, along about
/// 1,200 units of where you aimed, three seconds after the call.
pub const PRECISION_AIRSTRIKE_BOMBS: u8 = 15;
pub const PRECISION_AIRSTRIKE_LENGTH: f32 = 1_200.0;
/// MW2 stealth bomber: a long carpet, twice the strip.
pub const STEALTH_BOMBER_BOMBS: u8 = 24;
pub const STEALTH_BOMBER_LENGTH: f32 = 2_800.0;
pub const AIRSTRIKE_DELAY_MS: i32 = 3_000;
pub const AIRSTRIKE_BOMB_RADIUS: f32 = 300.0;
pub const AIRSTRIKE_BOMB_DAMAGE: [f32; 2] = [200.0, 40.0];
pub const AIRSTRIKE_DROP: f32 = 3_000.0;
pub const AIRSTRIKE_DROP_SPEED: f32 = 6_000.0;

/// CoD Online's Mortar Team: shells a third of a second apart, each landing
/// anywhere within `spread` of the spot. The numbers are jmod's own.
pub const MORTAR_SHELLS: u8 = 12;
pub const MORTAR_SPREAD: f32 = 500.0;
pub const ADVANCED_MORTAR_SHELLS: u8 = 24;
pub const ADVANCED_MORTAR_SPREAD: f32 = 750.0;
pub const MORTAR_GAP_MS: i32 = 330;
pub const MORTAR_RADIUS: f32 = 260.0;
pub const MORTAR_DAMAGE: [f32; 2] = [180.0, 40.0];

/// CoD Online's Orbital VSAT: 45 s, enemies refreshed four times a second.
pub const ORBITAL_VSAT_DURATION_MS: i32 = 45_000;
pub const ORBITAL_VSAT_SWEEP_MS: i32 = 250;

pub const SAM_TURRET_MODEL: &str = "t5_weapon_sam_turret";
/// A missile every four seconds; two bring down a Cobra, three a Pave Low.
pub const SAM_RELOAD_MS: i32 = 4_000;
pub const SAM_MISSILE_SPEED: f32 = 4_500.0;
pub const SAM_DAMAGE: i32 = 1_000;

/// RC-XD: 20 s of driving, then it goes off by itself.
pub const RCXD_DURATION_MS: i32 = 20_000;
pub const RCXD_HEALTH: i32 = 100;
pub const RCXD_SPEED: f32 = 480.0;
pub const RCXD_ACCEL: f32 = 700.0;
pub const RCXD_RADIUS: f32 = 256.0;
pub const RCXD_DAMAGE: [f32; 2] = [350.0, 40.0];

/// Hunter Killer: up for a second, then up to 25 s of circling until it sees
/// someone. The numbers are jmod's own.
pub const HUNTER_KILLER_DURATION_MS: i32 = 25_000;
pub const HUNTER_KILLER_CLIMB_MS: i32 = 1_100;
pub const HUNTER_KILLER_HEALTH: i32 = 60;
pub const HUNTER_KILLER_SPEED: f32 = 1_100.0;
pub const HUNTER_KILLER_SIGHT: f32 = 3_000.0;
pub const HUNTER_KILLER_RADIUS: f32 = 180.0;
pub const HUNTER_KILLER_DAMAGE: [f32; 2] = [250.0, 40.0];

/// Attack Dogs: a minute of them, five at once; two bites kill.
pub const DOGS_DURATION_MS: i32 = 60_000;
pub const DOGS_AT_ONCE: usize = 5;
pub const DOGS_GAP_MS: i32 = 1_500;
pub const DOG_HEALTH: i32 = 100;
pub const DOG_SPEED: f32 = 330.0;
pub const DOG_DAMAGE: i32 = 60;

/// Juggernaut: machine gun, Desert Eagle and frags, at two thirds speed.
pub const JUGGERNAUT_LOADOUT: [&str; 4] =
    ["m240_mp", "deserteagle_mp", "frag_grenade_mp", "flash_grenade_mp"];
pub const JUGGERNAUT_MOVE_SPEED_SCALE: f32 = 0.7;

/// MW2 Counter-UAV: 30 s.
pub const COUNTER_UAV_DURATION_MS: i32 = 30_000;
/// MW2 EMP: 60 s.
pub const EMP_DURATION_MS: i32 = 60_000;
/// MW2 nuke: ten seconds from the call to the blast.
pub const NUKE_TIMER_MS: i32 = 10_000;

/// Chopper Gunner: 40 s circling low; its 20 mm fires every 150 ms.
pub const CHOPPER_GUNNER_TIMEOUT_MS: i32 = 40_000;
pub const CHOPPER_GUNNER_ORBIT: (f32, f32) = (1_400.0, 1_400.0);
pub const CHOPPER_GUNNER_SHOT_MS: i32 = 150;
pub const CHOPPER_GUNNER_RADIUS: f32 = 90.0;
pub const CHOPPER_GUNNER_DAMAGE: [f32; 2] = [90.0, 30.0];
/// AC-130: 40 s high above; a press fires the 105 mm (every 4 s), holding
/// keeps the 40 mm going (every 400 ms).
pub const AC130_TIMEOUT_MS: i32 = 40_000;
pub const AC130_ORBIT: (f32, f32) = (3_000.0, 4_500.0);
pub const AC130_40MM_MS: i32 = 400;
pub const AC130_105MM_MS: i32 = 4_000;
pub const AC130_40MM_RADIUS: f32 = 160.0;
pub const AC130_40MM_DAMAGE: [f32; 2] = [140.0, 40.0];
pub const AC130_105MM_RADIUS: f32 = 380.0;
pub const AC130_105MM_DAMAGE: [f32; 2] = [350.0, 60.0];
pub const GUNNER_ROUND_SPEED: f32 = 9_000.0;

#[cfg(test)]
mod jmod_set_tests {
    use super::{CrateContents, Killstreak, StreakSet, crate_contents, default_loadout};

    #[test]
    fn jmod_offers_nothing_of_nx1s() {
        for streak in Killstreak::JMOD {
            assert!(!streak.needs_nx1(), "{streak:?}");
        }
        for nx1 in [Killstreak::RemoteMortar, Killstreak::NightRaven, Killstreak::Exosuit] {
            assert!(!Killstreak::offered(StreakSet::Mw2).contains(&nx1));
            assert!(Killstreak::offered(StreakSet::Nx1).contains(&nx1));
        }
    }

    #[test]
    fn cod_online_lists_its_own_streaks_cheapest_first() {
        let set = StreakSet::CodOnline;
        let kills: [i32; 20] = Killstreak::COD_ONLINE.map(|s| s.kills(set));
        assert_eq!(kills, [3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 7, 7, 8, 8, 9, 10, 11, 12, 15, 25]);
        assert_eq!(Killstreak::Airdrop.kills(StreakSet::Mw2), 4);
        for gone in [Killstreak::Harrier, Killstreak::StealthBomber, Killstreak::EmergencyAirdrop] {
            assert!(!Killstreak::offered(set).contains(&gone));
        }
        // Every streak has something to call it with.
        for streak in Killstreak::ALL {
            assert!(!streak.weapon().is_empty(), "{streak:?}");
        }
        assert!(default_loadout(set).iter().all(|s| s.ready()));
        for roll in 0..200 {
            if let CrateContents::Streak(streak) = crate_contents(roll, set) {
                assert!(streak.ready() && Killstreak::offered(set).contains(&streak));
            }
        }
        for streak in Killstreak::ALL {
            assert_eq!(Killstreak::from_wire_tag(streak.wire_tag()), Some(streak));
            assert_eq!(Killstreak::from_name(streak.name()), Some(streak));
        }
    }
}

#[cfg(test)]
mod once_per_life_tests {
    extern crate std;
    use super::{
        AirdropPose, DEFAULT_LOADOUT, FLY_HEIGHT_OVER_SITE, Killstreak, StreakSet, airdrop_pose,
        airdrop_ready_ms, earned, streak_modifier,
    };
    use std::{vec, vec::Vec};

    /// MW2 without cycling: one life earns each streak in the class once, in
    /// order, and nothing after the top one however long the streak runs.
    fn life(loadout: &[Killstreak], hardline: bool, kills: i32) -> Vec<(i32, Killstreak)> {
        let mut last = None;
        let mut got = Vec::new();
        for count in 1..=kills {
            for (streak, _) in earned(loadout, count, last, streak_modifier(hardline), StreakSet::Mw2) {
                last = Some(streak);
                got.push((count, streak));
            }
        }
        got
    }

    #[test]
    fn each_streak_once_per_life_and_no_wrap_after_the_top() {
        let got = life(&DEFAULT_LOADOUT, false, 60);
        assert_eq!(
            got,
            vec![
                (3, Killstreak::Uav),
                (4, Killstreak::Airdrop),
                (5, Killstreak::PredatorMissile),
                (9, Killstreak::HelicopterFlares),
            ]
        );
        let hardline = life(&[Killstreak::Uav, Killstreak::Harrier, Killstreak::Ac130], true, 60);
        assert_eq!(
            hardline,
            vec![(2, Killstreak::Uav), (6, Killstreak::Harrier), (10, Killstreak::Ac130)]
        );
    }

    #[test]
    fn airdrop_flies_in_hovers_drops_and_leaves() {
        let site = [100.0, 200.0, 0.0];
        let far: AirdropPose = airdrop_pose(site, 7, 0);
        let (start, _) = far.heli.unwrap();
        let d0 = ((start[0] - site[0]).powi(2) + (start[1] - site[1]).powi(2)).sqrt();
        assert!(d0 > 14_000.0 && far.crate_origin.is_none());
        let hover = airdrop_pose(site, 7, super::AIRDROP_APPROACH_MS + 100);
        assert_eq!(hover.heli.unwrap().0, [100.0, 200.0, FLY_HEIGHT_OVER_SITE]);
        let falling = airdrop_pose(site, 7, airdrop_ready_ms() - 500);
        let z = falling.crate_origin.unwrap()[2];
        assert!(z > 0.0 && z < FLY_HEIGHT_OVER_SITE && !falling.landed);
        let down = airdrop_pose(site, 7, airdrop_ready_ms());
        assert!(down.landed && down.crate_origin.unwrap()[2] == super::CRATE_REST_LIFT && down.heli.is_some());
        assert!(airdrop_pose(site, 7, airdrop_ready_ms() + 10_000).heli.is_none());
    }
}

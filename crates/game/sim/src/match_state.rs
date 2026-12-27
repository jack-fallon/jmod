use crate::identities::{DamageSource, EventSequence, LifeSequence, MatchPhase};
use crate::input::{ActionRequestId, ClassId};
use crate::world::{ClientId, Tick};
use crate::world_objects::WorldObjectSnapshot;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClientLifecycle {
    #[default]
    Connecting,
    ChoosingClass,

    SpawnPending,
    Alive,
    Dead,

    RespawnPending,
    Spectating,

    Intermission,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CopyCatLoadout {
    pub spec: LoadoutSpec,
    pub in_use: bool,
    pub owner: ClientId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassRejectReason {
    UnknownOrStaleClass,

    NoSpawnAvailable,

    LockedContent,

    UnknownWeaponId,
}

impl ClassRejectReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownOrStaleClass => "unknown_or_stale_class",
            Self::NoSpawnAvailable => "no_spawn_available",
            Self::LockedContent => "locked_content",
            Self::UnknownWeaponId => "unknown_weapon_id",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiveRejectReason {
    NotAlive,

    InvalidWeapon,

    UnknownWeaponId,

    UnsupportedWeapon,

    EmptyCombatProfile,
}

impl GiveRejectReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotAlive => "not_alive",
            Self::InvalidWeapon => "invalid_weapon",
            Self::UnknownWeaponId => "unknown_weapon_id",
            Self::UnsupportedWeapon => "unsupported_weapon",
            Self::EmptyCombatProfile => "empty_combat_profile",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationChangeRejectReason {
    NotAlive,
    StaleSource,
    InvalidTarget,
    DifferentFamily,
    Busy,
    NoInventorySlot,
    AmmoTableFull,
    SharedAmmoConflict,
}

impl ConfigurationChangeRejectReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotAlive => "not_alive",
            Self::StaleSource => "stale_source",
            Self::InvalidTarget => "invalid_target",
            Self::DifferentFamily => "different_family",
            Self::Busy => "busy",
            Self::NoInventorySlot => "no_inventory_slot",
            Self::AmmoTableFull => "ammo_table_full",
            Self::SharedAmmoConflict => "shared_ammo_conflict",
        }
    }
}

/// A class's perks as catalog ids: one a tier, then the second one of a tier
/// that a Greed wildcard gives.
pub type ClassPerks = [u32; 4];

/// The grenade slot a wildcard gives one more of: Danger Close or Tactician.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ExtraOffhand {
    #[default]
    None = 0,
    Lethal = 1,
    Tactical = 2,
}

impl ExtraOffhand {
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::None,
            1 => Self::Lethal,
            2 => Self::Tactical,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadoutSpec {
    pub class_id: ClassId,
    pub revision: u32,
    pub primary: u32,
    pub secondary: u32,
    pub primary_attachments: [u32; 4],
    pub secondary_attachments: [u32; 4],
    pub lethal: u32,
    pub tactical: u32,
    /// The dpad-up item (claymore, C4, tactical insertion), 0 for none.
    pub equipment: u32,

    pub perks: ClassPerks,
    pub extra_offhand: ExtraOffhand,
    /// The camos of the primary and the secondary, 0 for none
    /// (`assets::Camo::number`, in the gun's own game).
    pub camos: [u8; 2],

    /// Picked killstreaks as wire tags (`killstreaks::NO_STREAK_TAG` empty).
    pub streaks: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventAudience {
    All,
    AllExcept(ClientId),
    Client(ClientId),

    Clients(Vec<ClientId>),
}

impl EventAudience {
    pub fn projects_to(&self, id: ClientId) -> bool {
        match self {
            Self::All => true,
            Self::AllExcept(excluded) => *excluded != id,
            Self::Client(c) => *c == id,
            Self::Clients(cs) => cs.iter().any(|c| *c == id),
        }
    }

    pub fn pair(a: ClientId, b: ClientId) -> Self {
        if a == b {
            Self::Client(a)
        } else {
            Self::Clients(vec![a, b])
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventRecord {
    pub sequence: EventSequence,
    pub tick: Tick,
    pub audience: EventAudience,
    pub event: SimEvent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityEventPayload {
    pub number: i32,
    pub other_entity_num: i32,
    pub attacker_entity_num: i32,
    pub event_parm: i32,
    pub weapon: u32,

    pub correlation: u32,

    pub pellet: u16,
    pub hand: u8,
    pub origin: [f32; 3],
    pub origin2: [f32; 3],
    pub direction: [f32; 3],
    pub surf_type: u8,

    pub surface_flags: u32,
    pub simulation_flags: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntityEventRecord {
    pub sequence: EventSequence,
    pub tick: Tick,
    pub audience: EventAudience,
    pub event: entity_iw4::EntityEventKind,
    pub payload: EntityEventPayload,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PelletFxRecord {
    pub attacker: i32,
    pub weapon: u32,

    pub correlation: u32,

    pub pellet: u16,

    pub hand: u8,

    pub start: [f32; 3],

    pub end: [f32; 3],

    pub normal: [f32; 3],
    pub surf_type: u8,

    pub surface_flags: u32,

    pub flesh_flags: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    ClassAccepted {
        request_id: ActionRequestId,
        class_id: ClassId,
        revision: u32,
    },
    ClassRejected {
        request_id: ActionRequestId,
        class_id: ClassId,
        revision: u32,
        reason: ClassRejectReason,
    },

    GiveAccepted {
        request_id: ActionRequestId,
        weapon: u32,
    },

    GiveRejected {
        request_id: ActionRequestId,
        weapon: u32,
        reason: GiveRejectReason,
    },

    ConfigurationChangeAccepted {
        request_id: ActionRequestId,
        from: u32,
        to: u32,
    },

    ConfigurationChangeRejected {
        request_id: ActionRequestId,
        from: u32,
        to: u32,
        reason: ConfigurationChangeRejectReason,
    },

    Spawned {
        class_id: ClassId,
        spawn_index: u32,
        life_sequence: LifeSequence,
    },

    Died {
        victim: ClientId,
        life_sequence: LifeSequence,
        attacker: Option<ClientId>,
        attacker_life: Option<LifeSequence>,
        source: Option<DamageSource>,

        weapon: u32,

        killcam_entity_start_time: i32,
    },

    ScoreChanged {
        client: ClientId,
        score: i32,
        kills: i32,
        deaths: i32,
    },

    MatchEnded {
        reason: MatchEndReason,
    },

    AttackReleased,
}

pub const UNRELIABLE_SIM_EVENT_COUNT: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimEventRow {
    pub variant: &'static str,

    pub reliable: bool,

    pub control_fact: &'static str,
}

pub const SIM_EVENT_ROSTER: &[SimEventRow] = &[
    SimEventRow {
        variant: "ClassAccepted",
        reliable: true,
        control_fact: "authority's verdict on a class request, carrying the revision the client \
                       must echo; the client proposed it and cannot know the answer",
    },
    SimEventRow {
        variant: "ClassRejected",
        reliable: true,
        control_fact: "the refusal and its reason; without it a client waits forever on a \
                       transaction authority already closed",
    },
    SimEventRow {
        variant: "GiveAccepted",
        reliable: true,
        control_fact: "console/dev give verdict — the held weapon index authority settled on",
    },
    SimEventRow {
        variant: "GiveRejected",
        reliable: true,
        control_fact: "the refusal and its reason, so the console prints why rather than nothing",
    },
    SimEventRow {
        variant: "ConfigurationChangeAccepted",
        reliable: true,
        control_fact: "authority accepted the held weapon's configuration transition",
    },
    SimEventRow {
        variant: "ConfigurationChangeRejected",
        reliable: true,
        control_fact: "authority refused a stale or invalid configuration transition",
    },
    SimEventRow {
        variant: "Spawned",
        reliable: true,
        control_fact: "which authored spawn authority picked and the life sequence it opened; \
                       spawn selection is authority-only state",
    },
    SimEventRow {
        variant: "Died",
        reliable: true,
        control_fact: "the life sequence ending and its cause — attacker, source and killcam \
                       entity birthtime, none of which a client can derive from its own \
                       simulation. The obituary a player *sees* is EV_OBITUARY, not this",
    },
    SimEventRow {
        variant: "ScoreChanged",
        reliable: true,
        control_fact: "the scoreboard row after authority applied it; score is authority state \
                       with no predicted counterpart",
    },
    SimEventRow {
        variant: "MatchEnded",
        reliable: true,
        control_fact: "the phase flip and which limit caused it; the client holds neither the \
                       authoritative clock nor every player's score",
    },
    SimEventRow {
        variant: "AttackReleased",
        reliable: false,
        control_fact: "authority's view of the ATTACK button for remote proxies, whose usercmds \
                       this client never sees. For the local player it is redundant with the \
                       client's own input, which is why it is the one unreliable variant",
    },
];

pub fn sim_event_is_reliable(event: &SimEvent) -> bool {
    let variant = match event {
        SimEvent::ClassAccepted { .. } => "ClassAccepted",
        SimEvent::ClassRejected { .. } => "ClassRejected",
        SimEvent::GiveAccepted { .. } => "GiveAccepted",
        SimEvent::GiveRejected { .. } => "GiveRejected",
        SimEvent::ConfigurationChangeAccepted { .. } => "ConfigurationChangeAccepted",
        SimEvent::ConfigurationChangeRejected { .. } => "ConfigurationChangeRejected",
        SimEvent::Spawned { .. } => "Spawned",
        SimEvent::Died { .. } => "Died",
        SimEvent::ScoreChanged { .. } => "ScoreChanged",
        SimEvent::MatchEnded { .. } => "MatchEnded",
        SimEvent::AttackReleased => "AttackReleased",
    };
    SIM_EVENT_ROSTER
        .iter()
        .find(|row| row.variant == variant)
        .is_some_and(|row| row.reliable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchEndReason {
    ScoreLimit,
    TimeLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KillcamHud {
    pub final_kill: bool,

    pub time_until_respawn_ms: i32,

    pub kc_timer_ms: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientSnapshotMeta {
    pub weapon_lock: crate::WeaponLock,
    pub killcam_hud: Option<KillcamHud>,
    pub lifecycle: ClientLifecycle,
    pub loadout: Option<LoadoutSpec>,
    pub life_sequence: LifeSequence,

    pub item_use_spawn_ms: i32,
    pub item_use_entity: Option<crate::EntityRef>,

    pub ammo_clip: i32,

    pub ammo_stock: i32,

    pub score: i32,
    pub kills: i32,
    pub deaths: i32,
    pub kill_streak: i32,
    pub last_earned_streak: Option<gamemode_iw4::killstreaks::Killstreak>,
    pub owned_streaks: Vec<gamemode_iw4::killstreaks::Killstreak>,
    pub radar_until_ms: i32,
    pub last_combat_weapon: u32,
    pub remote_missile: Option<RemoteMissile>,
    /// Choosing where a location killstreak lands: `LOCATION_SELECT_*`,
    /// 0 when not choosing.
    pub location_select: u8,

    pub ammo_by_weapon: Vec<(u32, i32, i32)>,

    /// The camo of each gun carried that wears one.
    pub weapon_camos: Vec<(u32, u8)>,

    pub taped_mag_spent: Vec<u32>,
    pub ammo_recharge: Vec<(u32, weapon_iw4::AmmoRechargeState)>,

    pub weapon_shot_count: u8,
    pub burst_latch: bool,
    pub rechamber_pending: bool,

    pub dead_since_tick: Option<u32>,

    pub look_at_killer_yaw: i32,

    pub name: [u8; 16],

    pub hud_archival: Vec<hud_iw4::HudElem>,

    pub hud_current: Vec<hud_iw4::HudElem>,

    pub ffa_team: Option<u8>,

    pub client_state_team: i32,

    pub rank: i32,

    pub prestige: i32,

    pub player_card_icon: u32,

    pub player_card_title: u32,

    pub player_card_nameplate: u32,

    /// Recon: (team that sees this player, the painter, until ms).
    pub painted: Option<(i32, ClientId, i32)>,

    /// Revenge: the killer this player sees on the minimap.
    pub revenge_target: Option<ClientId>,

    /// In the Exosuit's Ares Juggernaut.
    pub exosuit: bool,

    /// Out of lives: the living player whose view this one follows.
    pub spectating: Option<ClientId>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapshotMeta {
    pub objectives: crate::ObjectiveMatch,
    pub map_doors: Option<crate::MapDoors>,
    pub zombies: Option<crate::ZombiesView>,
    pub phase: MatchPhase,

    pub match_elapsed_ms: u32,
    pub prematch: gamemode_iw4::PrematchStep,

    pub score_limit: i32,

    pub time_limit_ms: u32,

    pub kind: gamemode_iw4::GameModeKind,
    pub clients: Vec<(ClientId, ClientSnapshotMeta)>,
    pub care_packages: Vec<CarePackage>,
    pub sandbox_props: Vec<crate::SandboxProp>,
    /// Players with the Sandbox physics gun out.
    pub sandbox_physgun: Vec<ClientId>,
    /// Players wearing a soldier model of their choosing.
    pub sandbox_skins: Vec<(ClientId, crate::SandboxSkin)>,
    /// Outfits worn (`outfits::outfit_id`), already checked against each
    /// player's side.
    pub appearances: Vec<(ClientId, u32)>,
    pub pave_lows: Vec<PaveLow>,
    pub uavs: Vec<Uav>,
    /// Attack Dogs, RC-XDs, Hunter Killers and zombies.
    pub creatures: Vec<crate::Creature>,
    pub emp: Option<EmpBlast>,
    pub nuke: Option<NukeCountdown>,

    pub journal: Vec<EventRecord>,

    pub entity_events: Vec<EntityEventRecord>,

    pub pellet_fx: Vec<PelletFxRecord>,

    pub sound_aliases: crate::SoundAliasCsOccupied,

    pub effect_names: crate::EffectNameCsOccupied,

    pub hud_materials: crate::HudMaterialCsOccupied,

    pub rng: RngDebugMeta,

    pub world_objects: WorldObjectSnapshot,

    pub area_entities: Option<crate::AreaEntityWorldSnapshot>,

    pub entity_dobjs: Vec<(
        crate::AuthorityModelOwner,
        xmodel_runtime::DObjSemanticState,
    )>,

    pub entities: Vec<entity_iw4::EntityState>,

    pub script_movers: Vec<crate::ScriptMoverGentity>,

    pub entity_kernel: crate::EntityKernelSnapshot,

    pub corpses: crate::PlayerCorpsePool,

    pub item_ammo: Vec<DroppedItemAmmo>,

    pub item_pickups: Vec<ItemPickupRecord>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarePackage {
    pub id: u32,
    pub owner: ClientId,
    pub team: i32,
    pub origin: [f32; 3],
    pub contents: gamemode_iw4::killstreaks::CrateContents,
    pub ready_at_ms: i32,
    pub expires_at_ms: i32,
    pub capturer: Option<ClientId>,
    pub capture_ms: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Uav {
    pub id: u32,
    pub owner: ClientId,
    pub team: i32,
    pub center: [f32; 3],
    pub origin: [f32; 3],
    pub started_at_ms: i32,
    pub expires_at_ms: i32,
    /// A Counter-UAV: jams its enemies' minimap instead of sweeping.
    pub counter: bool,
}

/// MW2's EMP in effect: the owner's enemies lose their electronics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmpBlast {
    pub owner: ClientId,
    pub team: i32,
    pub until_ms: i32,
}

/// MW2's Tactical Nuke on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NukeCountdown {
    pub owner: ClientId,
    pub team: i32,
    pub detonate_at_ms: i32,
}

/// The host's book on a Chopper Gunner or AC-130 ride.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GunnerRide {
    pub streak: gamemode_iw4::killstreaks::Killstreak,
    pub center: [f32; 3],
    pub started_ms: i32,
    pub ends_at_ms: i32,
    pub next_shot_ms: i32,
    pub next_heavy_ms: i32,
    pub was_attacking: bool,
}

/// One bombing run in flight (host only): bombs dropped one after another
/// along a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BombRun {
    pub owner: ClientId,
    pub next: [f32; 3],
    pub step: [f32; 3],
    pub next_ms: i32,
    pub gap_ms: i32,
    pub remaining: u8,
    pub radius: f32,
    pub damage: [f32; 2],
    /// Mortar shells land anywhere this far around `next`; 0 for bombs.
    pub spread: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RemoteMissile {
    pub projectile: crate::ProjectileId,
    pub entnum: i32,
    pub angles: [f32; 3],
    pub armed: bool,
    pub boosted: bool,
    pub attack: bool,
    pub unlink_at_ms: Option<i32>,
    /// Which camera the ride shows (`RIDE_VIEW_*`), for the client's
    /// vision and overlay.
    pub view: u8,
}

/// `RemoteMissile::view`: the Predator's missile camera (the default).
pub const RIDE_VIEW_PREDATOR: u8 = 0;
/// The Chopper Gunner's thermal gunsight.
pub const RIDE_VIEW_CHOPPER_GUNNER: u8 = 1;
/// The AC-130's thermal gunsight.
pub const RIDE_VIEW_AC130: u8 = 2;
/// NX1's remote mortar and Night Raven cameras.
pub const RIDE_VIEW_OTHER: u8 = 3;
/// The RC-XD's chase camera.
pub const RIDE_VIEW_RCXD: u8 = 4;

/// Location killstreak being placed (`ClientSnapshotMeta::location_select`).
pub const LOCATION_SELECT_NONE: u8 = 0;
pub const LOCATION_SELECT_AIRSTRIKE: u8 = 1;
pub const LOCATION_SELECT_HARRIER: u8 = 2;
pub const LOCATION_SELECT_STEALTH_BOMBER: u8 = 3;
/// `UserCmd::selected_location` is the spot as an offset from the player's
/// feet in steps of this many units (signed bytes, so about ±8,000 units).
pub const LOCATION_SELECT_STEP: f32 = 64.0;

/// The host's book on one Night Raven ride.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RavenRide {
    pub center: [f32; 3],
    pub started_ms: i32,
    pub ends_at_ms: i32,
    pub locked: Vec<ClientId>,
    pub fire_at_ms: Option<i32>,
    pub was_attacking: bool,
}

/// The host's book on one remote mortar ride.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MortarRide {
    pub shots: u8,
    pub ready_at_ms: i32,
    pub ends_at_ms: i32,
    pub was_attacking: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaveLow {
    pub id: u32,
    pub owner: ClientId,
    /// What this is: MW2's Pave Low, Attack Helicopter, Harrier or Sentry
    /// Gun share the circling-gunship loop.
    pub kind: gamemode_iw4::killstreaks::AirSupport,
    pub team: i32,
    pub origin: [f32; 3],
    pub center: [f32; 3],
    pub started_at_ms: i32,
    pub expires_at_ms: i32,
    pub health: i32,
    pub next_shot_ms: i32,
    pub burst_remaining: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DroppedItemAmmo {
    pub entnum: i32,
    pub clip_r: i32,
    pub clip_l: i32,
    pub stock: i32,
    pub scavenger: i32,
    pub camo: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemPickupRecord {
    pub picker: i32,
    pub weapon: u32,
    pub from_entnum: i32,
    pub clip_r: i32,
    pub clip_l: i32,
    pub stock: i32,
    pub swapped_entnum: i32,
    pub picker_pm_type: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RngDebugMeta {
    pub root_seed: u64,
    pub scheme: u32,
    pub spawn_draws: u64,
    pub combat_draws: u64,
    pub bot_draws: u64,
}

impl SnapshotMeta {
    pub fn for_client(&self, id: ClientId) -> Option<&ClientSnapshotMeta> {
        self.clients.iter().find(|(c, _)| *c == id).map(|(_, m)| m)
    }

    pub fn events_for(&self, id: ClientId) -> impl Iterator<Item = &SimEvent> {
        self.journal
            .iter()
            .filter(move |record| record.audience.projects_to(id))
            .map(|record| &record.event)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HealthRegenCensus {
    pub old_health: i32,
    pub hurt_time_ms: i32,
    pub very_hurt: bool,

    pub named_sound: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputReceipt {
    pub applied_cmds: u32,
    pub moving_cmds: u32,
    pub path_units: f32,
}

impl InputReceipt {
    pub(crate) fn record(&mut self, moving: bool, from: [f32; 3], to: [f32; 3]) {
        self.applied_cmds = self.applied_cmds.wrapping_add(1);
        if moving {
            self.moving_cmds = self.moving_cmds.wrapping_add(1);
        }
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let step = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if step.is_finite() {
            self.path_units += step;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientMatchState {
    pub weapon_lock: crate::WeaponLock,
    pub lifecycle: ClientLifecycle,
    pub input_receipt: InputReceipt,
    /// The movement style's memory (wall run, double jump, slide).
    pub move_style: movement_iw4::StyleState,
    pub loadout: Option<LoadoutSpec>,
    pub life_sequence: LifeSequence,

    pub item_use_spawn_ms: i32,
    pub item_use_entity: Option<crate::EntityRef>,

    pub(crate) ammo_clip: i32,

    pub(crate) ammo_stock: i32,

    pub(crate) ammo_by_weapon: Vec<(u32, i32, i32)>,

    pub(crate) weapon_camos: Vec<(u32, u8)>,

    pub(crate) taped_mag_spent: Vec<u32>,
    pub(crate) ammo_recharge: Vec<(u32, weapon_iw4::AmmoRechargeState)>,

    pub(crate) weapon_shot_count: u8,
    pub(crate) burst_latch: bool,

    pub(crate) rechamber_pending: bool,

    pub(crate) health_regen: gamemode_iw4::PlayerHealthRegenState,

    pub(crate) last_named_sound: gamemode_iw4::HealthRegenSound,

    pub(crate) dead_since_tick: Option<u32>,

    pub(crate) forced_spawn: Option<crate::SpawnPick>,
    /// The next class pick waits for the next spawn instead of respawning
    /// a living player now (`ClientAction::ClassChangeNextLife`).
    pub(crate) class_change_next_life: bool,

    pub(crate) look_at_killer_yaw: i32,

    pub(crate) name: [u8; 16],

    pub kills: i32,
    pub deaths: i32,
    pub score: i32,
    pub kill_streak: i32,
    pub last_earned_streak: Option<gamemode_iw4::killstreaks::Killstreak>,
    pub gun_game_tier: usize,

    pub cheats: crate::CheatFlags,

    pub owned_streaks: Vec<gamemode_iw4::killstreaks::Killstreak>,
    pub radar_until_ms: i32,
    /// An Orbital VSAT keeps this player's radar refreshing until then.
    pub vsat_until_ms: i32,
    pub last_combat_weapon: u32,
    pub remote_missile: Option<RemoteMissile>,
    /// Choosing where a location killstreak lands: `LOCATION_SELECT_*`,
    /// 0 when not choosing.
    pub location_select: u8,

    pub(crate) cur_death_streak: i32,

    pub(crate) attackers_this_life: Vec<(ClientId, i32)>,

    pub(crate) last_kill: Option<(ClientId, i32)>,

    pub(crate) last_killed_by: Option<ClientId>,

    pub(crate) damaged_players: Vec<(ClientId, i32)>,

    pub(crate) objective_seen: bool,

    pub(crate) combathigh_until_ms: Option<i32>,

    pub(crate) pistoldeath_this_life: bool,

    pub(crate) laststand_until_ms: Option<i32>,

    pub(crate) copycat_this_life: bool,

    pub(crate) copycat_class_this_life: bool,

    pub(crate) copycat_loadout: Option<CopyCatLoadout>,

    pub(crate) martyrdom_this_life: bool,

    pub(crate) juiced_until_ms: Option<i32>,

    pub(crate) painted: Option<(i32, ClientId, i32)>,

    pub(crate) revenge_target: Option<ClientId>,

    /// Where this player's tactical insertion landed, and its yaw.
    pub(crate) tac_insert: Option<([f32; 3], f32)>,

    /// The last reload press, for C4's double tap.
    pub(crate) reload_tap_ms: Option<i32>,

    /// Riding the remote mortar's camera (with `remote_missile` as the link).
    pub(crate) remote_mortar: Option<MortarRide>,

    /// Wearing the Exosuit's Ares Juggernaut this life.
    pub(crate) exosuit: bool,

    /// Out of lives: whom this player watches, and last tick's buttons for
    /// the fire/aim presses that cycle it.
    pub(crate) spectating: Option<ClientId>,
    pub(crate) spectate_buttons: u32,

    /// Riding the Night Raven (with `remote_missile` as the camera link).
    pub(crate) night_raven: Option<RavenRide>,

    /// Riding a Chopper Gunner or AC-130 (with `remote_missile` as the
    /// camera link).
    pub(crate) gunner: Option<GunnerRide>,

    pub(crate) ffa_team: Option<u8>,

    pub(crate) client_state_team: i32,

    pub(crate) rank: i32,
    pub(crate) prestige: i32,
    pub(crate) player_card_icon: u32,
    pub(crate) player_card_title: u32,
    pub(crate) player_card_nameplate: u32,
}

impl ClientSnapshotMeta {
    /// What `weapon` wears in this player's hands, 0 for nothing.
    pub fn camo_of(&self, weapon: u32) -> u8 {
        self.weapon_camos
            .iter()
            .find(|(w, _)| *w == weapon)
            .map_or(0, |(_, camo)| *camo)
    }
}

impl ClientMatchState {
    /// Who has damaged this player this life, with the level time of their
    /// first hit.
    pub fn attackers_this_life(&self) -> &[(ClientId, i32)] {
        &self.attackers_this_life
    }

    pub(crate) fn ammo_for(&self, weapon: u32) -> (i32, i32) {
        self.ammo_by_weapon
            .iter()
            .find(|(w, _, _)| *w == weapon)
            .map(|(_, c, s)| (*c, *s))
            .unwrap_or((0, 0))
    }

    pub(crate) fn set_ammo(&mut self, weapon: u32, clip: i32, stock: i32) {
        if weapon == 0 {
            return;
        }
        if let Some(row) = self
            .ammo_by_weapon
            .iter_mut()
            .find(|(w, _, _)| *w == weapon)
        {
            row.1 = clip;
            row.2 = stock;
            return;
        }
        self.ammo_by_weapon.push((weapon, clip, stock));
    }

    pub(crate) fn camo_of(&self, weapon: u32) -> u8 {
        self.weapon_camos
            .iter()
            .find(|(w, _)| *w == weapon)
            .map_or(0, |(_, camo)| *camo)
    }

    pub(crate) fn set_camo(&mut self, weapon: u32, camo: u8) {
        self.weapon_camos.retain(|(w, _)| *w != weapon);
        if weapon != 0 && camo != 0 {
            self.weapon_camos.push((weapon, camo));
        }
    }

    pub(crate) fn quick_reload_ready(&self, weapon: u32) -> bool {
        !self.taped_mag_spent.contains(&weapon)
    }

    pub(crate) fn set_quick_reload_ready(&mut self, weapon: u32, ready: bool) {
        self.taped_mag_spent.retain(|&w| w != weapon);
        if !ready && weapon != 0 {
            self.taped_mag_spent.push(weapon);
        }
    }

    pub(crate) fn clear_ammo_inventory(&mut self) {
        self.ammo_by_weapon.clear();
        self.weapon_camos.clear();
        self.taped_mag_spent.clear();
        self.ammo_recharge.clear();
        self.ammo_clip = 0;
        self.ammo_stock = 0;
    }

    pub(crate) fn mirror_held_ammo(&mut self, weapon: u32) {
        let (clip, stock) = self.ammo_for(weapon);
        self.ammo_clip = clip;
        self.ammo_stock = stock;
    }

    pub fn copycat_stash_defined(&self) -> bool {
        self.copycat_loadout.is_some()
    }

    pub(crate) fn take_spawn_loadout(&mut self) -> (LoadoutSpec, bool) {
        let own = self.loadout.clone().unwrap_or_default();
        let Some(stash) = self.copycat_loadout.as_ref() else {
            return (own, false);
        };
        if !stash.in_use {
            return (own, false);
        }
        let mut merged = stash.spec.clone();
        merged.class_id = own.class_id;
        merged.revision = own.revision;
        self.loadout = Some(merged.clone());
        (merged, true)
    }

    pub(crate) fn to_snapshot_meta(&self) -> ClientSnapshotMeta {
        ClientSnapshotMeta {
            weapon_lock: self.weapon_lock,
            killcam_hud: None,
            lifecycle: self.lifecycle,
            loadout: self.loadout.clone(),
            life_sequence: self.life_sequence,
            item_use_spawn_ms: self.item_use_spawn_ms,
            item_use_entity: self.item_use_entity,
            ammo_clip: self.ammo_clip,
            ammo_stock: self.ammo_stock,
            score: self.score,
            kills: self.kills,
            deaths: self.deaths,
            kill_streak: self.kill_streak,
            last_earned_streak: self.last_earned_streak,
            owned_streaks: self.owned_streaks.clone(),
            radar_until_ms: self.radar_until_ms,
            last_combat_weapon: self.last_combat_weapon,
            remote_missile: self.remote_missile,
            location_select: self.location_select,
            ammo_by_weapon: self.ammo_by_weapon.clone(),
            weapon_camos: self.weapon_camos.clone(),
            taped_mag_spent: self.taped_mag_spent.clone(),
            ammo_recharge: self.ammo_recharge.clone(),
            weapon_shot_count: self.weapon_shot_count,
            burst_latch: self.burst_latch,
            rechamber_pending: self.rechamber_pending,
            dead_since_tick: self.dead_since_tick,
            look_at_killer_yaw: self.look_at_killer_yaw,
            name: self.name,
            hud_archival: Vec::new(),
            hud_current: Vec::new(),
            ffa_team: self.ffa_team,
            client_state_team: self.client_state_team,
            rank: self.rank,
            prestige: self.prestige,
            player_card_icon: self.player_card_icon,
            player_card_title: self.player_card_title,
            player_card_nameplate: self.player_card_nameplate,
            painted: self.painted,
            revenge_target: self.revenge_target,
            spectating: self.spectating,
            exosuit: self.exosuit,
        }
    }

    pub(crate) fn adopt_snapshot_meta(&mut self, meta: &ClientSnapshotMeta) {
        self.weapon_lock = meta.weapon_lock;
        self.lifecycle = meta.lifecycle;
        self.loadout = meta.loadout.clone();
        self.life_sequence = meta.life_sequence;
        self.item_use_spawn_ms = meta.item_use_spawn_ms;
        self.item_use_entity = meta.item_use_entity;
        self.ammo_clip = meta.ammo_clip;
        self.ammo_stock = meta.ammo_stock;
        self.score = meta.score;
        self.kills = meta.kills;
        self.deaths = meta.deaths;
        self.kill_streak = meta.kill_streak;
        self.last_earned_streak = meta.last_earned_streak;
        self.owned_streaks = meta.owned_streaks.clone();
        self.radar_until_ms = meta.radar_until_ms;
        self.last_combat_weapon = meta.last_combat_weapon;
        self.remote_missile = meta.remote_missile;
        self.location_select = meta.location_select;
        self.ammo_by_weapon = meta.ammo_by_weapon.clone();
        self.weapon_camos = meta.weapon_camos.clone();
        self.taped_mag_spent = meta.taped_mag_spent.clone();
        self.ammo_recharge = meta.ammo_recharge.clone();
        self.weapon_shot_count = meta.weapon_shot_count;
        self.burst_latch = meta.burst_latch;
        self.rechamber_pending = meta.rechamber_pending;
        self.dead_since_tick = meta.dead_since_tick;
        self.look_at_killer_yaw = meta.look_at_killer_yaw;
        self.name = meta.name;
        self.ffa_team = meta.ffa_team;
        self.client_state_team = meta.client_state_team;
        self.rank = meta.rank;
        self.prestige = meta.prestige;
        self.player_card_icon = meta.player_card_icon;
        self.player_card_title = meta.player_card_title;
        self.player_card_nameplate = meta.player_card_nameplate;
        self.painted = meta.painted;
        self.revenge_target = meta.revenge_target;
        self.spectating = meta.spectating;
        self.exosuit = meta.exosuit;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassDef {
    pub id: ClassId,
    pub revision: u32,
    pub primary: u32,
    pub secondary: u32,

    pub primary_attachments: [u32; 4],
    pub secondary_attachments: [u32; 4],
    pub lethal: u32,
    pub tactical: u32,
    pub equipment: u32,
    pub perks: ClassPerks,
    pub extra_offhand: ExtraOffhand,
    /// The camos of the primary and the secondary, 0 for none
    /// (`assets::Camo::number`, in the gun's own game).
    pub camos: [u8; 2],
    pub streaks: [u8; 3],

    pub deathstreak: String,
    pub locked: bool,
}

impl ClassDef {
    pub fn primary_secondary(id: ClassId, revision: u32, primary: u32, secondary: u32) -> Self {
        Self {
            id,
            revision,
            primary,
            secondary,
            primary_attachments: [0; 4],
            secondary_attachments: [0; 4],
            lethal: 0,
            tactical: 0,
            equipment: 0,
            perks: [0; 4],
            extra_offhand: ExtraOffhand::None,
            camos: [0; 2],
            streaks: [gamemode_iw4::killstreaks::NO_STREAK_TAG; 3],
            deathstreak: String::new(),
            locked: false,
        }
    }

    pub fn weapon_slot_ids(&self) -> [u32; 4] {
        [self.primary, self.secondary, self.lethal, self.tactical]
    }
}

/// The perk each catalog id stands for, id 1 first.
pub const CLASS_CATALOG_REFERENCES: &[&str] = &[
    "specialty_bulletdamage",
    "specialty_fastreload",
    "specialty_coldblooded",
    "specialty_lightweight",
    "specialty_scavenger",
    "specialty_hardline",
    "specialty_heartbreaker",
    "specialty_marathon",
    "specialty_explosivedamage",
    "specialty_extendedmelee",
    "specialty_bulletaccuracy",
    "specialty_bling",
    "specialty_onemanarmy",
    "specialty_localjammer",
    "specialty_detectexplosive",
    "specialty_pistoldeath",
    "specialty_longersprint",
    "specialty_blindeye",
    "specialty_paint",
    "specialty_quickdraw",
    "specialty_flakjacket",
    "specialty_quieter",
    "specialty_fastadsmove",
    // CoD Online's own.
    "specialty_ghost",
    "specialty_fasthands",
    "specialty_hardwire",
    "specialty_toughness",
    "specialty_awareness",
    "specialty_dexterity",
    "specialty_engineer",
    "specialty_tacticalmask",
    "specialty_codol_coldblooded",
];

pub const CLASS_CATALOG_STOPPING_POWER: u32 = 1;
pub const CLASS_CATALOG_SLEIGHT_OF_HAND: u32 = 2;
pub const CLASS_CATALOG_COLD_BLOODED: u32 = 3;
pub const CLASS_CATALOG_LIGHTWEIGHT: u32 = 4;
pub const CLASS_CATALOG_SCAVENGER: u32 = 5;
pub const CLASS_CATALOG_HARDLINE: u32 = 6;
pub const CLASS_CATALOG_NINJA: u32 = 7;
pub const CLASS_CATALOG_MARATHON: u32 = 8;
pub const CLASS_CATALOG_DANGER_CLOSE: u32 = 9;
pub const CLASS_CATALOG_COMMANDO: u32 = 10;
pub const CLASS_CATALOG_STEADY_AIM: u32 = 11;
pub const CLASS_CATALOG_BLING: u32 = 12;
pub const CLASS_CATALOG_SCRAMBLER: u32 = 14;
pub const CLASS_CATALOG_SITREP: u32 = 15;

// NX1's MW3-style perks.
pub const CLASS_CATALOG_EXTREME_CONDITIONING: u32 = 17;
pub const CLASS_CATALOG_BLIND_EYE: u32 = 18;
pub const CLASS_CATALOG_RECON: u32 = 19;
pub const CLASS_CATALOG_QUICKDRAW: u32 = 20;
pub const CLASS_CATALOG_FLAK_JACKET: u32 = 21;
pub const CLASS_CATALOG_DEAD_SILENCE: u32 = 22;
pub const CLASS_CATALOG_STALKER: u32 = 23;

// CoD Online's own perks.
pub const CLASS_CATALOG_GHOST: u32 = 24;
pub const CLASS_CATALOG_FAST_HANDS: u32 = 25;
pub const CLASS_CATALOG_HARD_WIRED: u32 = 26;
pub const CLASS_CATALOG_TOUGHNESS: u32 = 27;
pub const CLASS_CATALOG_AWARENESS: u32 = 28;
pub const CLASS_CATALOG_DEXTERITY: u32 = 29;
pub const CLASS_CATALOG_ENGINEER: u32 = 30;
pub const CLASS_CATALOG_TACTICAL_MASK: u32 = 31;
/// CoD Online's Cold-Blooded only hides the name; its Ghost hides from UAVs.
pub const CLASS_CATALOG_CODOL_COLD_BLOODED: u32 = 32;

/// NX1 perk bits in `PlayerState::perks[1]`, clear of the retail ones
/// (automantle is 0x2), so prediction and the server read the same flags.
pub const PERK1_LONGERSPRINT: u32 = 1 << 8;
pub const PERK1_QUICKDRAW: u32 = 1 << 9;
pub const PERK1_FASTADSMOVE: u32 = 1 << 10;
pub const PERK1_BLINDEYE: u32 = 1 << 11;
pub const PERK1_FLAKJACKET: u32 = 1 << 12;
pub const PERK1_PAINT: u32 = 1 << 13;
pub const PERK1_SITREP: u32 = 1 << 14;
/// Commando (Pro): longer melee reach and no falling damage.
pub const PERK1_EXTENDEDMELEE: u32 = 1 << 15;
/// CoD Online's Ghost: not shown by a UAV.
pub const PERK1_GHOST: u32 = 1 << 16;
/// Fast Hands: guns change at the quick speed.
pub const PERK1_FASTHANDS: u32 = 1 << 17;
/// Hard Wired: Counter-UAVs, EMPs and Recon do nothing.
pub const PERK1_HARDWIRED: u32 = 1 << 18;
/// Toughness: the view kicks less when hit.
pub const PERK1_TOUGHNESS: u32 = 1 << 19;
/// Awareness: enemy footsteps sound closer.
pub const PERK1_AWARENESS: u32 = 1 << 20;
/// Dexterity: the gun is back up sooner after a sprint.
pub const PERK1_DEXTERITY: u32 = 1 << 21;
/// Tactical Mask: flashes and stuns wear off sooner.
pub const PERK1_TACTICALMASK: u32 = 1 << 22;
/// `perk_extendedMeleeRange`: Commando's melee reach (the default is 64).
pub const EXTENDED_MELEE_RANGE: f32 = 176.0;

/// The perk a catalog id stands for.
#[must_use]
pub fn class_catalog_reference(id: u32) -> Option<&'static str> {
    CLASS_CATALOG_REFERENCES.get((id as usize).checked_sub(1)?).copied()
}

#[must_use]
pub fn class_catalog_has(perks: ClassPerks, catalog_id: u32) -> bool {
    perks.iter().any(|&id| id == catalog_id)
}

#[must_use]
pub fn perk_bits_from_class_catalog(perks: ClassPerks) -> [u32; 2] {
    let mut bits = [0u32; 2];
    for id in perks {
        // With every perk unlocked, each carries its Pro upgrade as MW2's class
        // scripts give it: Sleight of Hand Pro aims faster and Cold-Blooded Pro
        // hides the name from enemies.
        if matches!(id, CLASS_CATALOG_COLD_BLOODED | CLASS_CATALOG_CODOL_COLD_BLOODED) {
            bits[1] |= playerstate_iw4::PERK1_SPYGAME;
        }
        bits[0] |= match id {
            CLASS_CATALOG_SLEIGHT_OF_HAND => {
                crate::PERK_FASTRELOAD | playerstate_iw4::PERK_QUICKDRAW
            }
            CLASS_CATALOG_COLD_BLOODED => playerstate_iw4::PERK_COLDBLOODED,
            CLASS_CATALOG_LIGHTWEIGHT => weapon_iw4::PERK_LIGHTWEIGHT_VIEW_BOB_BIT,
            CLASS_CATALOG_SCAVENGER => crate::item::PERK_SCAVENGER,
            CLASS_CATALOG_NINJA => {
                playerstate_iw4::PERK_QUIETER | playerstate_iw4::PERK_HEARTBREAKER
            }
            // Marathon Pro climbs faster (`specialty_fastmantle`).
            CLASS_CATALOG_MARATHON => movement_iw4::PERK_MARATHON | movement_iw4::PERK_FASTMANTLE,
            CLASS_CATALOG_STEADY_AIM => weapon_iw4::PERK_BULLETACCURACY,
            CLASS_CATALOG_DEAD_SILENCE => playerstate_iw4::PERK_QUIETER,
            CLASS_CATALOG_DEXTERITY => movement_iw4::PERK_FASTMANTLE,
            _ => 0,
        };
        bits[1] |= match id {
            CLASS_CATALOG_EXTREME_CONDITIONING => PERK1_LONGERSPRINT,
            CLASS_CATALOG_BLIND_EYE => PERK1_BLINDEYE,
            CLASS_CATALOG_RECON => PERK1_PAINT,
            CLASS_CATALOG_QUICKDRAW => PERK1_QUICKDRAW,
            CLASS_CATALOG_FLAK_JACKET => PERK1_FLAKJACKET,
            CLASS_CATALOG_STALKER => PERK1_FASTADSMOVE,
            CLASS_CATALOG_SITREP | CLASS_CATALOG_ENGINEER => PERK1_SITREP,
            CLASS_CATALOG_GHOST => PERK1_GHOST,
            CLASS_CATALOG_FAST_HANDS => PERK1_FASTHANDS,
            CLASS_CATALOG_HARD_WIRED => PERK1_HARDWIRED,
            CLASS_CATALOG_TOUGHNESS => PERK1_TOUGHNESS,
            CLASS_CATALOG_AWARENESS => PERK1_AWARENESS,
            CLASS_CATALOG_DEXTERITY => PERK1_DEXTERITY,
            CLASS_CATALOG_TACTICAL_MASK => PERK1_TACTICALMASK,
            CLASS_CATALOG_COMMANDO => PERK1_EXTENDEDMELEE,
            _ => 0,
        };
    }
    bits
}

#[must_use]
pub fn class_catalog_radar_jam_e_flags(perks: ClassPerks) -> u32 {
    if class_catalog_has(perks, CLASS_CATALOG_SCRAMBLER) {
        playerstate_iw4::eflags::RADAR_JAM
    } else {
        0
    }
}

pub fn perk_table_code_from_class_catalog(id: u32) -> u32 {
    match id {
        1 => 6,
        2 => 2,
        3 => 9,
        4 => 7,
        5 => 3,
        6 => 8,
        7 => 14,
        8 => 1,
        9 => 10,
        10 => 11,
        11 => 12,
        12 => 5,
        13 => 4,
        14 => 13,
        15 => 15,
        16 => 16,
        _ => 0,
    }
}

pub fn perk_slot_from_class_catalog(id: u32) -> Option<usize> {
    match id {
        2 | 5 | 8 | 12 | 13 => Some(0),
        1 | 3 | 4 | 6 | 9 => Some(1),
        7 | 10 | 11 | 14 | 15 | 16 => Some(2),
        17 | 18 | 19 => Some(0),
        20 | 21 => Some(1),
        22 | 23 => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod codol_perk_tests {
    use super::*;

    #[test]
    fn every_cod_online_perk_sets_a_bit_of_its_own() {
        let mut seen = Vec::new();
        for id in CLASS_CATALOG_GHOST..=CLASS_CATALOG_CODOL_COLD_BLOODED {
            let bits = perk_bits_from_class_catalog([id, 0, 0, 0]);
            assert!(bits.iter().any(|word| *word != 0), "perk {id} does nothing");
            assert!(!seen.contains(&bits), "perk {id} is another perk");
            seen.push(bits);
        }
    }
}

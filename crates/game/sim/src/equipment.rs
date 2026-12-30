use crate::bullet_collision::{EntityCollisionEpoch, EntityCollisionTraceGeom};
use crate::damage::DamageAttempt;
use crate::frame::FrameWorld;
use crate::identities::{DamageSource, LifeSequence, PelletId};
use crate::match_state::{ClientLifecycle, EventAudience};
use crate::world_objects::DestructibleDamageIntent;
use crate::{
    BulletTraceQuery, ClientId, ColliderId, MASK_BULLET_WORLD, ProjectileId, Tick, TraceOutcome,
    bullet_trace_with_entity_models, level_time_ms,
};
use entity_iw4::{
    GLASS_PROJECTILE_PANE_HOPS, GRENADE_SPIN_PITCH_MAX, GRENADE_SPIN_PITCH_MIN,
    GRENADE_SPIN_ROLL_MAX, GRENADE_SPIN_ROLL_MIN, MISSILE_GLASS_SHATTER_VEL, MissileLandAnglesIn,
    TR_GRAVITY, TR_STATIONARY, Trajectory, bg_evaluate_trajectory, bg_evaluate_trajectory_delta,
    g_fire_grenade_no_draw_ms, g_fire_missile_apos, g_init_grenade_apos, g_init_grenade_pos,
    missile_land_angles,
};
use trace_iw4::surface_type_from_flags;

const SURF_TYPE_GLASS: u8 = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EquipmentRuntimeFacts {
    pub offhand_class: i32,
    pub start_ammo: i32,
    pub clip_size: i32,
    pub impact_damage: i32,
    pub fuse_time_ms: i32,

    pub hold_fire_time_ms: i32,

    pub cook_off_hold: bool,

    pub timed_detonation: bool,

    pub proj_impact_explode: bool,

    pub stick_to_players: bool,
    /// BO2 `retrievable`: once it lies still, a player carrying the weapon
    /// walks over it to take it back (`retrieve.rs`).
    pub retrievable: bool,
    pub explosion_radius: i32,
    pub explosion_radius_min: i32,
    pub explosion_inner_damage: i32,
    pub explosion_outer_damage: i32,
    pub projectile_speed: i32,
    pub projectile_speed_up: i32,
    pub projectile_speed_forward: i32,
    pub projectile_activate_dist: i32,
    pub projectile_explosion_type: i32,
    pub weap_type: i32,
    pub weap_class: i32,
    pub parallel_bounce: Option<[f32; 31]>,
    pub perpendicular_bounce: Option<[f32; 31]>,
    /// Set for the items that stay where they land instead of going off.
    pub placed: Option<PlacedKind>,
}

/// NX1's dpad-up equipment: thrown like a grenade, then left in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacedKind {
    /// Trips on an enemy in front of it.
    Claymore,
    /// Sticks where it lands; its owner sets it off.
    C4,
    /// The owner's next spawn point.
    TacticalInsertion,
    /// Jumps up and bursts when an enemy comes near.
    BouncingBetty,
    /// Jams the radar of enemies near it.
    Scrambler,
}

impl PlacedKind {
    pub fn of_script_name(name: &str) -> Option<Self> {
        match name {
            "claymore_mp" | "claymore_zm" | "claymore_zm_mp" | "spikemore_zm" | "spikemore_zm_mp" => Some(Self::Claymore),
            "c4_mp" => Some(Self::C4),
            "flare_mp" => Some(Self::TacticalInsertion),
            "bouncingbetty_mp" | "mine_bouncing_betty" => Some(Self::BouncingBetty),
            "scrambler_mp" => Some(Self::Scrambler),
            _ => None,
        }
    }

    /// C4 stays where it is stuck; everything else is set on the ground.
    fn holds_to_walls(self) -> bool {
        self == Self::C4
    }

    fn is_explosive(self) -> bool {
        matches!(self, Self::Claymore | Self::C4 | Self::BouncingBetty)
    }
}

/// One placed item, tracked by the host alongside its projectile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedEquipment {
    pub entnum: i32,
    pub id: ProjectileId,
    pub owner: ClientId,
    pub kind: PlacedKind,
    /// The owner's yaw when it was thrown: a claymore faces this way.
    pub yaw: f32,
    pub placed_ms: i32,
    pub tripped: bool,
}

impl EquipmentRuntimeFacts {
    pub fn is_usable(self) -> bool {
        self.placed.is_some()
            || self.projectile_speed > 0 && (self.fuse_time_ms > 0 || self.impact_damage > 0)
    }

    /// Semtex sticks to anything; placed equipment to the world.
    fn sticks_to_world(self) -> bool {
        self.stick_to_players || self.placed.is_some()
    }

    pub(crate) fn is_throwing_knife(self) -> bool {
        self.weap_class == WEAPCLASS_THROWINGKNIFE
    }

    pub fn is_offhand(self) -> bool {
        self.offhand_class != 0
    }

    pub fn spawn_clip_count(self) -> i32 {
        self.start_ammo.max(self.clip_size).max(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectilePlayerAttachment {
    pub client: ClientId,
    pub life: LifeSequence,
    pub bone: Option<u16>,
    pub local_origin: [f32; 3],
    pub local_axis: [[f32; 3]; 3],
}

impl ProjectilePlayerAttachment {
    fn frame(
        self,
        players: &[crate::bullet_collision::PlayerCollisionPose],
    ) -> Option<([f32; 3], [[f32; 3]; 3])> {
        let pose = players
            .iter()
            .find(|p| p.client == self.client && p.life_sequence == self.life)?;
        match self.bone {
            Some(bone) => pose
                .bones
                .iter()
                .find(|b| b.bone == bone)
                .map(|b| (b.center, b.axes)),
            None => Some((pose.origin, entity_iw4::PARENT_LINK_AXIS_IDENTITY)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileState {
    pub id: ProjectileId,
    pub owner: ClientId,
    pub owner_life: LifeSequence,
    pub weapon: u32,
    pub origin: [f32; 3],
    pub velocity: [f32; 3],
    pub pos: Trajectory,
    pub apos: Trajectory,
    pub entnum: i32,
    pub launch_time: i32,
    pub spawn_time_ms: i32,
    pub detonate_at_ms: Option<i32>,
    pub cleanup_at_ms: i32,
    pub travel_distance: f32,
    pub live: bool,
    pub stuck_pane: Option<u32>,
    pub stuck_player: Option<ProjectilePlayerAttachment>,
}

impl ProjectileState {
    pub fn origin_at(&self, at_time_ms: i32) -> [f32; 3] {
        bg_evaluate_trajectory(&self.pos, at_time_ms)
    }

    pub fn velocity_at(&self, at_time_ms: i32) -> [f32; 3] {
        bg_evaluate_trajectory_delta(&self.pos, at_time_ms)
    }

    pub fn is_armed(&self, activate_dist: i32) -> bool {
        self.live && (activate_dist <= 0 || self.travel_distance >= activate_dist as f32)
    }
}

pub const GRENADE_FUSE_CAP_MS: i32 = 60_000;
pub const GRENADE_DEFAULT_FUSE_MS: i32 = 30_000;
pub const ROCKET_CLEANUP_MS: i32 = 60_000;
pub const BOUNCE_EVENT_SPEED_DELTA: f32 = 100.0;
/// A grenade bouncing off a player deals its impact damage only when the
/// bounce changes its speed by more than this (a thrown strike is ~1,000).
const DIRECT_HIT_MIN_SPEED_CHANGE: f32 = 300.0;
const WEAPCLASS_THROWINGKNIFE: i32 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GrenadeLaunchKind {
    Thrown { remaining_fuse_ms: Option<i32> },
    Launcher,
    /// Let go rather than thrown (Martyrdom): no throw speed, full fuse.
    Dropped,
}

pub fn projectile_birth_ms(projectile: &ProjectileState) -> i32 {
    projectile.spawn_time_ms
}

fn forward(angles: [f32; 3]) -> [f32; 3] {
    let pitch = angles[0].to_radians();
    let yaw = angles[1].to_radians();
    [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ]
}

fn vec3_length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn vec3_normalize(v: [f32; 3]) -> Option<[f32; 3]> {
    let len = vec3_length(v);
    if len < 1e-6 {
        None
    } else {
        Some([v[0] / len, v[1] / len, v[2] / len])
    }
}

fn flatten_xy(dir: [f32; 3]) -> Option<[f32; 3]> {
    vec3_normalize([dir[0], dir[1], 0.0])
}

fn project_owner_velocity(launch_vel: [f32; 3], owner_vel: [f32; 3]) -> [f32; 3] {
    let Some(dir) = vec3_normalize(launch_vel) else {
        return launch_vel;
    };
    let along = owner_vel[0] * dir[0] + owner_vel[1] * dir[1] + owner_vel[2] * dir[2];
    [
        launch_vel[0] + dir[0] * along,
        launch_vel[1] + dir[1] * along,
        launch_vel[2] + dir[2] * along,
    ]
}

fn grenade_launch_velocity(
    direction: [f32; 3],
    facts: &EquipmentRuntimeFacts,
    owner_vel: [f32; 3],
) -> [f32; 3] {
    let speed = facts.projectile_speed as f32;
    let mut velocity = [
        direction[0] * speed,
        direction[1] * speed,
        direction[2] * speed + facts.projectile_speed_up as f32,
    ];
    if facts.projectile_speed_forward != 0
        && let Some(flat) = flatten_xy(direction)
    {
        let extra = facts.projectile_speed_forward as f32;
        velocity[0] += flat[0] * extra;
        velocity[1] += flat[1] * extra;
        velocity[2] += flat[2] * extra;
    }
    project_owner_velocity(velocity, owner_vel)
}

fn grenade_fuse_due(now_ms: i32, detonate_at_ms: Option<i32>, live: bool) -> bool {
    detonate_at_ms.is_some_and(|deadline| live && deadline <= now_ms)
}

fn grenade_deadlines(
    facts: &EquipmentRuntimeFacts,
    kind: GrenadeLaunchKind,
    now_ms: i32,
) -> (Option<i32>, i32) {
    let cap_at = now_ms.saturating_add(GRENADE_FUSE_CAP_MS);
    if facts.placed.is_some() {
        return (None, i32::MAX);
    }
    // A retrievable throw (BO2's tomahawk) has no fuse: it lies where it
    // lands until it is picked up or cleaned up.
    if facts.is_throwing_knife() || facts.retrievable {
        return (None, cap_at);
    }
    let cleanup_at_ms = cap_at;
    match kind {
        GrenadeLaunchKind::Launcher if facts.fuse_time_ms <= 0 => {
            if facts.projectile_activate_dist != 0 {
                (None, cleanup_at_ms)
            } else {
                (
                    Some(now_ms.saturating_add(GRENADE_DEFAULT_FUSE_MS).min(cap_at)),
                    cleanup_at_ms,
                )
            }
        }
        GrenadeLaunchKind::Dropped => (
            Some(now_ms.saturating_add(if facts.fuse_time_ms > 0 {
                facts.fuse_time_ms.min(GRENADE_FUSE_CAP_MS)
            } else {
                GRENADE_DEFAULT_FUSE_MS
            })),
            cleanup_at_ms,
        ),
        GrenadeLaunchKind::Thrown { remaining_fuse_ms } => {
            let authored = facts.fuse_time_ms;
            let fuse = if facts.timed_detonation {
                remaining_fuse_ms.filter(|&ms| ms > 0).unwrap_or(authored)
            } else {
                authored
            };
            let fuse = if fuse <= 0 {
                GRENADE_DEFAULT_FUSE_MS
            } else {
                fuse.min(GRENADE_FUSE_CAP_MS)
            };
            (Some(now_ms.saturating_add(fuse)), cleanup_at_ms)
        }
        GrenadeLaunchKind::Launcher => {
            let fuse = if facts.fuse_time_ms <= 0 {
                GRENADE_DEFAULT_FUSE_MS
            } else {
                facts.fuse_time_ms.min(GRENADE_FUSE_CAP_MS)
            };
            (Some(now_ms.saturating_add(fuse)), cleanup_at_ms)
        }
    }
}

pub(crate) fn spawn_grenade_projectile(
    world: &mut FrameWorld,
    owner: ClientId,
    weapon: u32,
    tick: Tick,
    origin: [f32; 3],
    angles: [f32; 3],
    owner_vel: [f32; 3],
    kind: GrenadeLaunchKind,
) -> bool {
    let Some(facts) = world.equipment_facts_for(weapon) else {
        return false;
    };
    if !facts.is_usable() {
        return false;
    }
    let owner_life = world.client_meta(owner).unwrap().life_sequence;
    let direction = forward(angles);
    let time_ms = level_time_ms(tick);
    let (pitch_rate, roll_rate) = match kind {
        GrenadeLaunchKind::Launcher | GrenadeLaunchKind::Dropped => (0.0, 0.0),
        // Blades (and BO2's tomahawk) turn end over end; a grenade tumbles.
        GrenadeLaunchKind::Thrown { .. }
            if facts.weap_class == WEAPCLASS_THROWINGKNIFE || facts.retrievable =>
        {
            (entity_iw4::GRENADE_BLADE_SPIN_PITCH, 0.0)
        }
        GrenadeLaunchKind::Thrown { .. } => grenade_spin_rates(world),
    };
    let apos = if pitch_rate == 0.0 && roll_rate == 0.0 {
        g_fire_missile_apos(direction)
    } else {
        g_init_grenade_apos(direction, time_ms, pitch_rate, roll_rate)
    };
    let velocity = match kind {
        GrenadeLaunchKind::Dropped => owner_vel,
        _ => grenade_launch_velocity(direction, &facts, owner_vel),
    };
    let pos = g_init_grenade_pos(origin, velocity, time_ms);
    let speed = vec3_length(velocity);
    let launch_time = time_ms + g_fire_grenade_no_draw_ms(speed);
    let (detonate_at_ms, cleanup_at_ms) = grenade_deadlines(&facts, kind, time_ms);
    let id_projectile = world.allocate_projectile_id();
    let entnum = world
        .allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile)
        .expect("G_Spawn exhausted dynamic entity slots for grenade projectile")
        .number();
    world.push_projectile(ProjectileState {
        id: id_projectile,
        owner,
        owner_life,
        weapon,
        origin,
        velocity: pos.tr_delta,
        pos,
        apos,
        entnum,
        launch_time,
        spawn_time_ms: time_ms,
        detonate_at_ms,
        cleanup_at_ms,
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    if let Some(kind) = facts.placed {
        place(world, owner, kind, entnum, id_projectile, angles[1], time_ms);
    }
    true
}

/// Tracks a newly thrown item. A player keeps at most
/// `MAX_PER_PLAYER_EXPLOSIVES_DEFAULT` mines and C4, one insertion and one
/// Scrambler; the oldest goes first.
fn place(
    world: &mut FrameWorld,
    owner: ClientId,
    kind: PlacedKind,
    entnum: i32,
    id: ProjectileId,
    yaw: f32,
    now_ms: i32,
) {
    // Prediction replays the throw; only the host keeps the books.
    if !world.publishes_snapshot() {
        return;
    }
    let limit = if kind.is_explosive() {
        gamemode_iw4::weapons::MAX_PER_PLAYER_EXPLOSIVES_DEFAULT as usize
    } else {
        1
    };
    let same = |e: &PlacedEquipment| {
        e.owner == owner && (e.kind == kind || e.kind.is_explosive() && kind.is_explosive())
    };
    while world.placed_equipment.iter().filter(|e| same(e)).count() >= limit {
        let Some(at) = world.placed_equipment.iter().position(same) else {
            break;
        };
        let old = world.placed_equipment.remove(at);
        take_up(world, &old);
    }
    diag::info!(Sim, "equipment: client {} threw {kind:?}", owner.0);
    world.placed_equipment.push(PlacedEquipment {
        entnum,
        id,
        owner,
        kind,
        yaw,
        placed_ms: now_ms,
        tripped: false,
    });
}

/// Takes a placed item out of the world without setting it off.
fn take_up(world: &mut FrameWorld, item: &PlacedEquipment) {
    if world.projectile_by_number(item.entnum).is_some_and(|p| p.id == item.id) {
        world.remove_projectile_by_number(item.entnum);
    }
    if item.kind == PlacedKind::TacticalInsertion {
        world.client_meta_mut(item.owner).tac_insert = None;
    }
}

/// An EMP Grenade fries the equipment `owner`'s enemies have within its
/// `radius`: gone, not set off.
pub(crate) fn destroy_enemy_placed(
    world: &mut FrameWorld,
    tick: Tick,
    owner: ClientId,
    team: i32,
    origin: [f32; 3],
    radius: f32,
) {
    let now = level_time_ms(tick);
    let entries = std::mem::take(&mut world.placed_equipment);
    let (fried, kept): (Vec<_>, Vec<_>) = entries.into_iter().partition(|entry| {
        crate::killstreaks_mw2::is_enemy(world, owner, team, entry.owner)
            && world.projectile_by_number(entry.entnum).is_some_and(|p| {
                p.id == entry.id && vec3_length(sub(p.origin_at(now), origin)) <= radius
            })
    });
    world.placed_equipment = kept;
    for item in &fried {
        diag::info!(Sim, "equipment: emp took client {}'s {:?}", item.owner.0, item.kind);
        take_up(world, item);
    }
}

/// How near a Bouncing Betty lets an enemy come, and how far above or below
/// it they may stand (MW3 `_weapons.gsc` mineDetectionRadius and height).
const BETTY_TRIGGER_RADIUS: f32 = 100.0;
const BETTY_TRIGGER_HEIGHT: f32 = 20.0;
/// It jumps this high in this long before it bursts, as a flat ring that
/// passes over anyone prone (`mineDamageHalfHeight`).
const BETTY_JUMP_HEIGHT: f32 = 64.0;
const BETTY_JUMP_MS: i32 = 650;
const BETTY_BLAST_HALF_HEIGHT: f32 = 46.0;
/// The burst's own damage: CoD Online's row holds a claymore's numbers.
const BETTY_DAMAGE: [f32; 2] = [210.0, 70.0];
/// Black Ops `scramblerLength`.
const SCRAMBLER_LIFE_MS: i32 = 30_000;

/// Sends a tripped Bouncing Betty up; it bursts at the top.
fn jump_betty(world: &mut FrameWorld, tick: Tick, entry: &PlacedEquipment, delay_ms: i32) {
    let start = level_time_ms(tick).saturating_add(delay_ms);
    let Some(p) = world.projectile_mut_by_number(entry.entnum) else {
        return;
    };
    // Clear of the ground, so the way up starts in the open.
    let mut base = p.origin;
    base[2] += 1.0;
    p.origin = base;
    p.pos = Trajectory {
        tr_type: entity_iw4::TR_LINEAR_STOP,
        tr_time: start,
        tr_duration: BETTY_JUMP_MS,
        tr_base: base,
        tr_delta: [0.0, 0.0, BETTY_JUMP_HEIGHT * 1000.0 / BETTY_JUMP_MS as f32],
    };
    p.live = true;
    p.detonate_at_ms = Some(start.saturating_add(BETTY_JUMP_MS));
}

/// A claymore waits this long after landing before it can trip, and goes off
/// this long after tripping (`claymoreDetectionGracePeriod`).
const CLAYMORE_GRACE_MS: i32 = (gamemode_iw4::weapons::CLAYMORE_DETECTION_GRACE * 1000.0) as i32;

/// Host-side upkeep of placed equipment: drops entries whose projectile is
/// gone, trips claymores, and records where each insertion landed.
pub(crate) fn advance_placed(world: &mut FrameWorld, tick: Tick) {
    let now = level_time_ms(tick);
    let mut entries = std::mem::take(&mut world.placed_equipment);
    let mut spent = Vec::new();
    entries.retain(|e| world.projectile_by_number(e.entnum).is_some_and(|p| p.id == e.id));
    for entry in &mut entries {
        let Some(projectile) = world.projectile_by_number(entry.entnum) else {
            continue;
        };
        if projectile.pos.tr_type != TR_STATIONARY {
            continue;
        }
        let origin = projectile.origin_at(now);
        match entry.kind {
            PlacedKind::TacticalInsertion => {
                let meta = world.client_meta_mut(entry.owner);
                if meta.tac_insert.is_none() {
                    diag::info!(Sim, "equipment: client {} insertion set at {origin:?}", entry.owner.0);
                }
                meta.tac_insert = Some((origin, entry.yaw));
            }
            PlacedKind::Scrambler if now.saturating_sub(entry.placed_ms) >= SCRAMBLER_LIFE_MS => {
                spent.push(*entry);
            }
            PlacedKind::Scrambler if !entry.tripped => {
                entry.tripped = true;
                push_alias(world, tick, "scrambler_beep", entry.entnum, origin);
            }
            PlacedKind::Claymore | PlacedKind::BouncingBetty
                if !entry.tripped && now.saturating_sub(entry.placed_ms) >= CLAYMORE_GRACE_MS =>
            {
                let betty = entry.kind == PlacedKind::BouncingBetty;
                let tripped = if betty {
                    betty_trigger(world, entry, origin)
                } else {
                    claymore_trigger(world, entry, origin)
                };
                // The dead trip them too, and get no benefit of the doubt.
                let walked = tripped.is_none()
                    && if betty {
                        crate::creatures::stands_near(world, origin, BETTY_TRIGGER_RADIUS, 64.0)
                    } else {
                        crate::creatures::stands_before(world, origin, forward([0.0, entry.yaw, 0.0]))
                    };
                if walked && !betty {
                    entry.tripped = true;
                    if let Some(p) = world.projectile_mut_by_number(entry.entnum) {
                        p.detonate_at_ms = Some(now.saturating_add(400));
                    }
                    push_alias(world, tick, "claymore_activated_SP", entry.entnum, origin);
                    continue;
                }
                if tripped.is_none() && !walked {
                    continue;
                }
                // Scrambler Pro (`specialty_delaymine`): a claymore this
                // player trips waits 3 s instead of the grace period
                // (MW2 `_weapons.gsc` claymoreDetonation).
                let delay = if tripped.and_then(|victim| world.client_meta(victim)).and_then(|m| m.loadout.as_ref()).is_some_and(|l| {
                    crate::match_state::class_catalog_has(l.perks, crate::match_state::CLASS_CATALOG_SCRAMBLER)
                        || crate::match_state::class_catalog_has(l.perks, crate::match_state::CLASS_CATALOG_ENGINEER)
                }) {
                    gamemode_iw4::DELAYMINE_DELAY_MS
                } else if betty {
                    0
                } else {
                    CLAYMORE_GRACE_MS
                };
                entry.tripped = true;
                if betty {
                    push_alias(world, tick, "mine_betty_click", entry.entnum, origin);
                    jump_betty(world, tick, entry, delay);
                    continue;
                }
                if let Some(p) = world.projectile_mut_by_number(entry.entnum) {
                    p.detonate_at_ms = Some(now.saturating_add(delay));
                }
            }
            _ => {}
        }
    }
    for item in &spent {
        take_up(world, item);
    }
    entries.retain(|e| !spent.contains(e));
    world.placed_equipment = entries;
}

pub(crate) fn push_alias(world: &mut FrameWorld, tick: Tick, alias: &str, entnum: i32, origin: [f32; 3]) {
    let event_parm = i32::from(world.sound_alias_index(alias));
    world.push_entity_event(
        tick,
        EventAudience::All,
        entity_iw4::EntityEventKind::SOUND_ALIAS,
        crate::EntityEventPayload {
            number: entnum,
            event_parm,
            origin,
            ..Default::default()
        },
    );
}

const SKY_CEILING_MIN_NORMAL_Z: f32 = 0.7;

fn sky_wall_outcome(outcome: TraceOutcome, start: [f32; 3], sky: &trace_iw4::Trace) -> TraceOutcome {
    if sky.fraction >= 1.0
        || sky.startsolid != 0
        || sky.allsolid != 0
        || sky.normal[2] > SKY_CEILING_MIN_NORMAL_Z
    {
        return outcome;
    }
    let reach = match outcome {
        TraceOutcome::Hit { end, .. } | TraceOutcome::Miss { end } => vec3_length(sub(end, start)),
        TraceOutcome::StartSolid { .. } | TraceOutcome::Invalid { .. } => return outcome,
    };
    if vec3_length(sub(sky.endpos, start)) >= reach {
        return outcome;
    }
    TraceOutcome::Hit {
        fraction: sky.fraction,
        end: sky.endpos,
        normal: sky.normal,
        collider: ColliderId::World {
            surface_flags: sky.surface_flags,
            contents: sky.contents,
            glass_encoded: 0,
        },
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn claymore_facing(world: &FrameWorld, id: ProjectileId) -> Option<[f32; 2]> {
    let entry = world
        .placed_equipment
        .iter()
        .find(|e| e.id == id && e.kind == PlacedKind::Claymore)?;
    let f = forward([0.0, entry.yaw, 0.0]);
    Some([f[0], f[1]])
}

/// Whether a player whose feet are at `feet`, `tall` high, is close enough to
/// a Bouncing Betty at `origin`.
fn betty_reaches(origin: [f32; 3], feet: [f32; 3], tall: f32) -> bool {
    (feet[0] - origin[0]).hypot(feet[1] - origin[1]) <= BETTY_TRIGGER_RADIUS
        && feet[2] - origin[2] <= BETTY_TRIGGER_HEIGHT
        && origin[2] - feet[2] <= tall.min(BETTY_TRIGGER_RADIUS)
}

/// The enemy near a Bouncing Betty, if any.
fn betty_trigger(world: &FrameWorld, betty: &PlacedEquipment, origin: [f32; 3]) -> Option<ClientId> {
    let team = world.client_meta(betty.owner).map_or(0, |m| m.client_state_team);
    let eye = [origin[0], origin[1], origin[2] + 8.0];
    world.client_ids_sorted().into_iter().find(|&id| {
        crate::killstreaks_mw2::is_enemy(world, betty.owner, team, id)
            && world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
            && world.player(id).is_some_and(|ps| {
                let target = [ps.origin[0], ps.origin[1], ps.origin[2] + 32.0];
                betty_reaches(origin, ps.origin, ps.view_height_current)
                    && world
                        .trace_world(eye, target, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK)
                        .fraction
                        >= 1.0
            })
    })
}

/// The enemy a claymore sees, if any.
fn claymore_trigger(world: &FrameWorld, claymore: &PlacedEquipment, origin: [f32; 3]) -> Option<ClientId> {
    use gamemode_iw4::weapons::{CLAYMORE_DETECTION_MIN_DIST, CLAYMORE_DETONATE_RADIUS};
    let team_based = world.bootstrap_ref().kind.is_team();
    let owner_team = world.client_meta(claymore.owner).map_or(0, |m| m.client_state_team);
    let facing = forward([0.0, claymore.yaw, 0.0]);
    let cone = gamemode_iw4::claymore_detection_dot();
    let eye = [origin[0], origin[1], origin[2] + 8.0];
    world.client_ids_sorted().into_iter().find(|&id| {
        if id == claymore.owner {
            return false;
        }
        let Some(meta) = world.client_meta(id) else {
            return false;
        };
        if meta.lifecycle != ClientLifecycle::Alive || (team_based && meta.client_state_team == owner_team) {
            return false;
        }
        let Some(ps) = world.player(id) else {
            return false;
        };
        let to = [ps.origin[0] - origin[0], ps.origin[1] - origin[1]];
        let flat = (to[0] * to[0] + to[1] * to[1]).sqrt();
        if flat < CLAYMORE_DETECTION_MIN_DIST
            || flat > CLAYMORE_DETONATE_RADIUS
            || (ps.origin[2] - origin[2]).abs() > CLAYMORE_DETONATE_RADIUS
            || (to[0] * facing[0] + to[1] * facing[1]) / flat < cone
        {
            return false;
        }
        let target = [ps.origin[0], ps.origin[1], ps.origin[2] + 32.0];
        world
            .trace_world(eye, target, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK)
            .fraction
            >= 1.0
    })
}

/// C4 goes off on its owner's word, while they live.
pub(crate) fn detonate_c4(world: &mut FrameWorld, tick: Tick, owner: ClientId) -> bool {
    let now = level_time_ms(tick);
    let mine: Vec<i32> = world
        .placed_equipment
        .iter()
        .filter(|e| e.owner == owner && e.kind == PlacedKind::C4)
        .map(|e| e.entnum)
        .collect();
    for &entnum in &mine {
        if let Some(p) = world.projectile_mut_by_number(entnum) {
            p.live = true;
            p.detonate_at_ms = Some(now);
        }
    }
    !mine.is_empty()
}

/// Spends the owner's insertion when they spawn on it.
pub(crate) fn use_tactical_insertion(world: &mut FrameWorld, owner: ClientId) -> Option<([f32; 3], f32)> {
    let spot = world.client_meta_mut(owner).tac_insert.take()?;
    diag::info!(Sim, "equipment: client {} spawns on their insertion at {:?}", owner.0, spot.0);
    if let Some(at) = world
        .placed_equipment
        .iter()
        .position(|e| e.owner == owner && e.kind == PlacedKind::TacticalInsertion)
    {
        let entry = world.placed_equipment.remove(at);
        if world.projectile_by_number(entry.entnum).is_some_and(|p| p.id == entry.id) {
            world.remove_projectile_by_number(entry.entnum);
        }
    }
    Some(spot)
}

pub(crate) fn spawn_offhand_projectile(
    world: &mut FrameWorld,
    id: ClientId,
    weapon: u32,
    tick: Tick,
    remaining_fuse_ms: Option<i32>,
) -> bool {
    let (origin, angles, owner_vel) = {
        let Some(ps) = world.player(id) else {
            return false;
        };
        (
            [
                ps.origin[0],
                ps.origin[1],
                ps.origin[2] + ps.view_height_current,
            ],
            ps.viewangles,
            ps.velocity,
        )
    };
    spawn_grenade_projectile(
        world,
        id,
        weapon,
        tick,
        origin,
        angles,
        owner_vel,
        GrenadeLaunchKind::Thrown { remaining_fuse_ms },
    )
}

/// Martyrdom: a live frag let go where the player died.
pub(crate) fn drop_martyrdom_grenade(world: &mut FrameWorld, id: ClientId, tick: Tick) {
    let Some(weapon) = world.weapon_index_by_script_name("frag_grenade_mp") else {
        return;
    };
    let Some((origin, velocity)) = world.player(id).map(|ps| {
        (
            [ps.origin[0], ps.origin[1], ps.origin[2] + 16.0],
            [ps.velocity[0] * 0.5, ps.velocity[1] * 0.5, 0.0],
        )
    }) else {
        return;
    };
    spawn_grenade_projectile(
        world,
        id,
        weapon,
        tick,
        origin,
        [90.0, 0.0, 0.0],
        velocity,
        GrenadeLaunchKind::Dropped,
    );
}

pub(crate) fn explode_offhand_in_hand(
    world: &mut FrameWorld,
    id: ClientId,
    weapon: u32,
    tick: Tick,
) {
    let Some(facts) = world.equipment_facts_for(weapon) else {
        return;
    };
    let Some(ps) = world.player(id).copied() else {
        return;
    };
    let owner_life = world
        .client_meta(id)
        .map(|m| m.life_sequence)
        .unwrap_or_default();
    let origin = [
        ps.origin[0],
        ps.origin[1],
        ps.origin[2] + ps.view_height_current,
    ];
    let radius = facts
        .explosion_radius
        .max(facts.explosion_radius_min)
        .max(0) as f32;
    if facts.projectile_explosion_type == 2 {
        crate::damage::apply_flashbang_blast(
            world,
            tick,
            origin,
            facts.explosion_radius.max(0) as f32,
            facts.explosion_radius_min.max(0) as f32,
        );
    }
    if radius <= 0.0 || facts.explosion_inner_damage <= 0 {
        return;
    }
    let blast = crate::damage::ExplosionBlast {
        origin,
        radius,
        inner_damage: facts.explosion_inner_damage as f32,
        outer_damage: facts.explosion_outer_damage.max(0) as f32,
        weapon,
        source: DamageSource::Projectile(ProjectileId(0)),
        attacker: id,
        attacker_life: owner_life,
        killcam_entity_start_time: level_time_ms(tick),
        facing: None,
        half_height: None,
    };
    crate::damage::apply_explosion_blast(world, tick, &blast);
    let chain = crate::damage::apply_explosion_destructibles(world, &blast, None);
    for explode in &chain {
        crate::damage::apply_explosion_blast(
            world,
            tick,
            &crate::damage::ExplosionBlast::from_destructible(explode),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectileHitGeometry {
    World,
    Player,
    Entity { epoch: EntityCollisionEpoch },
    Bounce,
    Fuse,
    Dud,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileImpact {
    pub id: ProjectileId,
    pub owner: ClientId,
    pub weapon: u32,
    pub origin: [f32; 3],
    pub geometry: ProjectileHitGeometry,
    pub terminal: Option<ColliderId>,
    pub amount: i32,
    pub fraction: Option<f32>,
    pub surface_flags: Option<u32>,
    pub surf_type: Option<u8>,
    pub entnum: i32,
}

fn grenade_spin_rates(world: &mut FrameWorld) -> (f32, f32) {
    let rng = world.combat_rng_mut();
    let pitch_sign = if rng.next_index(2) == 0 { 1.0 } else { -1.0 };
    let pitch = host_flrand(rng, GRENADE_SPIN_PITCH_MIN, GRENADE_SPIN_PITCH_MAX);
    let roll_sign = if rng.next_index(2) == 0 { 1.0 } else { -1.0 };
    let roll = host_flrand(rng, GRENADE_SPIN_ROLL_MIN, GRENADE_SPIN_ROLL_MAX);
    (pitch_sign * pitch, roll_sign * roll)
}

fn host_flrand(rng: &mut crate::MatchRng, min: f32, max: f32) -> f32 {
    let u = rng.next_u32() as f32 * (1.0 / 4_294_967_296.0);
    min + (max - min) * u
}

pub(crate) fn phase_offhand(
    world: &mut FrameWorld,
    _tick: Tick,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
) {
    for (id, cmd) in cmds {
        if !world
            .client_meta(*id)
            .is_some_and(|meta| meta.lifecycle == ClientLifecycle::Alive)
        {
            continue;
        }
        let requested = u32::from(cmd.off_hand_index);

        if requested != 0 {
            if let Some(ps) = world.player_mut(*id) {
                ps.off_hand_index = requested as i32;
            }
        }
    }
}

pub(crate) fn think_projectile(world: &mut FrameWorld, tick: Tick, entnum: i32) {
    struct PendingDetonation {
        projectile: ProjectileState,
        origin: [f32; 3],
        normal: [f32; 3],
        surf_type: u8,
        geometry: ProjectileHitGeometry,
        terminal: Option<ColliderId>,
        amount: i32,
        fraction: Option<f32>,
        surface_flags: Option<u32>,
        splash: bool,
    }
    let mut detonated = Vec::new();
    let mut direct_hits = Vec::new();
    let mut destructible_intents = Vec::new();
    let mut impacts = Vec::new();
    let Some(mut projectile) = world.projectile_by_number(entnum) else {
        return;
    };
    // A ride camera only carries a view; its owner's streak moves it.
    if world.ride_cameras.contains(&projectile.id) {
        return;
    }
    let time = level_time_ms(tick);
    let prev = time.saturating_sub(crate::MATCH_TICK_MS as i32);
    if time >= projectile.cleanup_at_ms
        && projectile
            .detonate_at_ms
            .is_none_or(|deadline| deadline > projectile.cleanup_at_ms || !projectile.live)
    {
        let _ = world.remove_projectile_by_number(entnum);
        return;
    }
    let facts = required_projectile_facts(world, projectile.weapon);
    let script_models: Vec<EntityCollisionTraceGeom> = world
        .entity_collision_capabilities()
        .iter()
        .map(|capabilities| capabilities.trace_geom())
        .chain(world.sandbox_prop_geoms(crate::bullet_collision::EntityCollisionEpoch::CurrentTick))
        .collect();
    let content = world.content();
    let cmodels = content.clip_cmodels();
    let players = world.alive_collision_poses();
    let (brushes, bsp, mesh) = (
        content.clip_brushes(),
        content.clip_bsp(),
        content.clip_mesh(),
    );
    if let Some(attachment) = projectile.stuck_player {
        if let Some((origin, axis)) = attachment.frame(&players) {
            projectile.origin =
                math_iw4::matrix_transform_vector43(attachment.local_origin, axis, origin);
            projectile.pos.tr_base = projectile.origin;
            projectile.apos.tr_base =
                math_iw4::axis_to_angles(math_iw4::matrix_multiply(attachment.local_axis, axis));
        } else {
            projectile.stuck_player = None;
            // A retrievable blade in a player who died drops with them
            // instead of hanging in the air where they stood.
            if world
                .equipment_facts_for(projectile.weapon)
                .is_some_and(|facts| facts.retrievable)
            {
                unstick_missile(tick, &mut projectile);
            }
        }
    }
    match crate::creatures::stuck_at(world, projectile.id) {
        Some(Some(at)) => {
            projectile.origin = at;
            projectile.pos.tr_base = at;
        }
        Some(None) => unstick_missile(tick, &mut projectile),
        None => {}
    }
    let start = projectile.origin;
    let mut eval_time = time;
    if let Some(deadline) = projectile
        .detonate_at_ms
        .filter(|&ms| projectile.live && ms <= time)
    {
        eval_time = eval_time.min(deadline);
    }
    if projectile.cleanup_at_ms > prev && projectile.cleanup_at_ms <= eval_time {
        eval_time = eval_time.min(projectile.cleanup_at_ms);
    }
    let end = projectile.origin_at(eval_time);
    let vel = projectile.velocity_at(eval_time);
    let speed = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
    let fuse_due = grenade_fuse_due(time, projectile.detonate_at_ms, projectile.live);
    if let Some(pane) = projectile.stuck_pane {
        if world.world_objects().glass_is_solid(pane) && !fuse_due {
            if let Some(row) = world.projectile_mut_by_number(entnum) {
                *row = projectile;
            }
            return;
        }
        if !world.world_objects().glass_is_solid(pane) {
            unstick_missile(tick, &mut projectile);
            projectile.stuck_pane = None;
        }
    }
    let parked_sticky = facts.stick_to_players && projectile.pos.tr_type == TR_STATIONARY;
    if parked_sticky && !fuse_due {
        if let Some(row) = world.projectile_mut_by_number(entnum) {
            *row = projectile;
        }
        return;
    }
    if (facts.is_throwing_knife() || facts.retrievable) && projectile.pos.tr_type == TR_STATIONARY {
        return;
    }
    let sky_passing = world.sky_passing.iter().any(|&(id, _)| id == projectile.id);
    let mask = if sky_passing {
        MASK_BULLET_WORLD & !crate::bullet_collision::CONTENTS_SKY
    } else {
        MASK_BULLET_WORLD
    };
    let mut trace_start = start;
    let mut hops = 0u32;
    let mut hop_capped = false;
    let outcome = loop {
        let glass_pairs = world.world_objects().glass_damage_pairs();
        let outcome = bullet_trace_with_entity_models(
            &brushes,
            &bsp,
            &cmodels,
            &mesh,
            &players,
            &script_models,
            &BulletTraceQuery {
                start: trace_start,
                end,
                mask,
                ignore: Some(projectile.owner),
                ignore_hit: None,
            },
            &|piece| {
                crate::world_objects::glass_piece_is_solid(
                    glass_pairs
                        .iter()
                        .find(|(id, _)| *id == u32::from(piece))
                        .map(|(_, d)| *d)
                        .unwrap_or(0),
                )
            },
        );
        let punched = match outcome {
            TraceOutcome::Hit {
                end: hit_end,
                collider:
                    ColliderId::World {
                        surface_flags,
                        glass_encoded,
                        ..
                    },
                ..
            }
            | TraceOutcome::StartSolid {
                end: hit_end,
                collider:
                    Some(ColliderId::World {
                        surface_flags,
                        glass_encoded,
                        ..
                    }),
            } if missile_glass_punch_eligible(speed, surface_flags, glass_encoded) => {
                let pane = u32::from(glass_encoded).saturating_sub(1);
                if world.world_objects().glass_is_solid(pane) {
                    let _ = world.world_objects_mut().force_shatter_glass(
                        pane,
                        time,
                        hit_end,
                        vel,
                        entity_iw4::GlassCause::Impact,
                    );
                    hops = hops.saturating_add(1);
                    if hops >= GLASS_PROJECTILE_PANE_HOPS {
                        hop_capped = true;
                        park_missile_at(tick, &mut projectile, hit_end, vel);
                        None
                    } else {
                        let dx = end[0] - trace_start[0];
                        let dy = end[1] - trace_start[1];
                        let dz = end[2] - trace_start[2];
                        let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                        trace_start = [
                            hit_end[0] + dx / len * 0.25,
                            hit_end[1] + dy / len * 0.25,
                            hit_end[2] + dz / len * 0.25,
                        ];
                        Some(())
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        if punched.is_some() && !hop_capped {
            continue;
        }
        break outcome;
    };
    // Past the ceiling, but a sky wall or underside still ends the flight.
    let outcome = if sky_passing {
        let sky = crate::world::clip_trace(
            &brushes,
            &bsp,
            &mesh,
            start,
            end,
            [0.0; 3],
            [0.0; 3],
            crate::bullet_collision::CONTENTS_SKY,
            &|_| true,
        );
        sky_wall_outcome(outcome, start, &sky)
    } else {
        outcome
    };
    if hop_capped {
        projectile.velocity = vel;
        if let Some(row) = world.projectile_mut_by_number(entnum) {
            *row = projectile;
        }
        return;
    }
    let mut pending_detonation = None;
    let mut hit = match outcome {
        TraceOutcome::Hit {
            fraction,
            end,
            normal,
            collider,
        } => Some((end, normal, Some(collider), fraction)),
        TraceOutcome::StartSolid { collider, end } => {
            Some((end, startsolid_normal(start, end), collider, 0.0))
        }
        TraceOutcome::Miss { .. } | TraceOutcome::Invalid { .. } => None,
    };
    if parked_sticky {
        hit = None;
    }
    // Zombies, dogs and streak machines are no colliders of the world's.
    let flown_into = ((facts.proj_impact_explode || facts.stick_to_players) && !parked_sticky && !facts.is_throwing_knife())
        .then(|| crate::creatures::flown_into(world, projectile.owner, start, end))
        .flatten()
        .filter(|(_, share)| hit.is_none_or(|(_, _, _, fraction)| *share <= fraction));
    if let Some((_, share)) = flown_into {
        let at = core::array::from_fn(|i| start[i] + (end[i] - start[i]) * share);
        hit = Some((at, startsolid_normal(start, end), None, share));
    }
    let mut contact_origin = None;
    if facts.is_throwing_knife()
        && let Some((end, normal, collider, _)) = hit
        && !matches!(collider, Some(ColliderId::Player { .. }))
    {
        let probe_start = core::array::from_fn(|i| end[i] + normal[i] * 0.135);
        let probe_end = core::array::from_fn(|i| end[i] - normal[i] * 1.5);
        if let TraceOutcome::Hit {
            end,
            normal,
            collider,
            fraction,
        } = bullet_trace_with_entity_models(
            &brushes,
            &bsp,
            &cmodels,
            &mesh,
            &players,
            &script_models,
            &BulletTraceQuery {
                start: probe_start,
                end: probe_end,
                mask: MASK_BULLET_WORLD,
                ignore: Some(projectile.owner),
                ignore_hit: None,
            },
            &|piece| world.world_objects().glass_is_solid(u32::from(piece)),
        ) {
            // Surface clearance precedes the knife's resting/embedded pose offsets.
            contact_origin = Some(core::array::from_fn(|i| end[i] + (end[i] - probe_end[i])));
            hit = Some((end, normal, Some(collider), fraction));
        }
    }
    let mut contact_time = eval_time;
    if let Some((_end, _normal, _collider, fraction)) = hit {
        contact_time = prev.saturating_add(((eval_time - prev) as f32 * fraction) as i32);
    }
    let cleanup_due = time >= projectile.cleanup_at_ms;
    let contact_before_fuse = hit.is_some()
        && projectile
            .detonate_at_ms
            .is_none_or(|deadline| contact_time <= deadline);
    enum TickOutcome {
        Contact,
        Fuse,
        Cleanup,
        Fly,
    }
    let tick_outcome = if hit.is_some() && contact_before_fuse {
        TickOutcome::Contact
    } else if fuse_due {
        TickOutcome::Fuse
    } else if cleanup_due {
        TickOutcome::Cleanup
    } else {
        TickOutcome::Fly
    };
    match tick_outcome {
        TickOutcome::Cleanup => {
            let _ = world.remove_projectile_by_number(entnum);
            return;
        }
        TickOutcome::Fuse => {
            let fuse_time = projectile.detonate_at_ms.unwrap_or(eval_time);
            projectile.origin = projectile.origin_at(fuse_time);
            projectile.velocity = projectile.velocity_at(fuse_time);
            pending_detonation = Some(PendingDetonation {
                projectile,
                origin: projectile.origin,
                normal: [0.0, 0.0, 1.0],
                surf_type: 0,
                geometry: ProjectileHitGeometry::Fuse,
                terminal: None,
                amount: 0,
                fraction: None,
                surface_flags: None,
                splash: projectile.live,
            });
        }
        TickOutcome::Fly => {
            let traveled = vec3_length([end[0] - start[0], end[1] - start[1], end[2] - start[2]]);
            projectile.origin = end;
            projectile.travel_distance = projectile.travel_distance + traveled;
            projectile.velocity = projectile.velocity_at(time);
            if let Some(row) = world.projectile_mut_by_number(entnum) {
                *row = projectile;
            }
            return;
        }
        TickOutcome::Contact => {
            let (end, normal, collider, fraction) = hit.expect("contact");
            let traveled = vec3_length([end[0] - start[0], end[1] - start[1], end[2] - start[2]]);
            projectile.origin = contact_origin.unwrap_or(end);
            projectile.travel_distance = projectile.travel_distance + traveled;
            let armed = projectile.is_armed(facts.projectile_activate_dist);
            let (surface_flags, hit_surf) = match collider {
                Some(ColliderId::World { surface_flags, .. }) => (
                    Some(surface_flags),
                    Some(surface_type_from_flags(surface_flags)),
                ),
                _ => (None, None),
            };
            match collider {
                _ if facts.is_throwing_knife() => {
                    let player_hit = matches!(collider, Some(ColliderId::Player { .. }));
                    if let Some(ColliderId::Player { client, .. }) = collider {
                        direct_hits.push((projectile, client));
                    }
                    knife_impact(
                        world,
                        tick,
                        &mut projectile,
                        normal,
                        fraction,
                        hit_surf.unwrap_or(0),
                        player_hit,
                    );
                    if projectile.pos.tr_type == TR_STATIONARY
                        && let Some(ColliderId::World { glass_encoded, .. }) = collider
                        && glass_encoded != 0
                    {
                        projectile.stuck_pane = Some(u32::from(glass_encoded) - 1);
                    }
                    impacts.push(ProjectileImpact {
                        id: projectile.id,
                        owner: projectile.owner,
                        weapon: projectile.weapon,
                        origin: end,
                        geometry: if player_hit {
                            ProjectileHitGeometry::Player
                        } else {
                            ProjectileHitGeometry::Bounce
                        },
                        terminal: collider,
                        amount: if player_hit {
                            facts.impact_damage.max(0)
                        } else {
                            0
                        },
                        fraction: Some(fraction),
                        surface_flags,
                        surf_type: hit_surf,
                        entnum: projectile.entnum,
                    });
                }
                None if facts.stick_to_players && flown_into.is_some() => {
                    stick_missile(tick, &mut projectile, end);
                    if let Some((creature, _)) = flown_into {
                        crate::creatures::stick(world, projectile.id, creature, end);
                    }
                    light_stuck_fuse(world, tick, &facts, &mut projectile);
                    push_grenade_stick(world, tick, &projectile);
                }
                Some(ColliderId::Player {
                    client, life, bone, ..
                }) => {
                    if facts.stick_to_players {
                        direct_hits.push((projectile, client));
                        stick_missile(tick, &mut projectile, end);
                        let mut attachment = ProjectilePlayerAttachment {
                            client,
                            life,
                            bone,
                            local_origin: [0.0; 3],
                            local_axis: entity_iw4::PARENT_LINK_AXIS_IDENTITY,
                        };
                        if let Some((origin, axis)) = attachment.frame(&players) {
                            let inverse =
                                core::array::from_fn(|i| core::array::from_fn(|j| axis[j][i]));
                            let relative = core::array::from_fn(|i| end[i] - origin[i]);
                            attachment.local_origin =
                                math_iw4::matrix_transform_vector43(relative, inverse, [0.0; 3]);
                            attachment.local_axis = math_iw4::matrix_multiply(
                                math_iw4::angles_to_axis(projectile.apos.tr_base),
                                inverse,
                            );
                            projectile.stuck_player = Some(attachment);
                        }
                        light_stuck_fuse(world, tick, &facts, &mut projectile);
                        push_grenade_stick(world, tick, &projectile);
                    } else if !armed {
                        direct_hits.push((projectile, client));
                        projectile.live = false;
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::Dud,
                            terminal: collider,
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: false,
                        });
                    } else if facts.proj_impact_explode {
                        direct_hits.push((projectile, client));
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::Player,
                            terminal: collider,
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: true,
                        });
                    } else {
                        // Only a real strike hurts: a grenade hopping on or
                        // resting against someone touches them again and
                        // again and must not keep dealing its impact damage.
                        let speed_change =
                            bounce_missile(world, tick, &mut projectile, end, normal, fraction, 0);
                        if speed_change > DIRECT_HIT_MIN_SPEED_CHANGE {
                            direct_hits.push((projectile, client));
                        }
                        impacts.push(ProjectileImpact {
                            id: projectile.id,
                            owner: projectile.owner,
                            weapon: projectile.weapon,
                            origin: end,
                            geometry: ProjectileHitGeometry::Bounce,
                            terminal: collider,
                            amount: 0,
                            fraction: Some(fraction),
                            surface_flags: None,
                            surf_type: None,
                            entnum: projectile.entnum,
                        });
                    }
                }
                Some(
                    collider @ (ColliderId::EntityDObjBone { .. }
                    | ColliderId::EntityLinkedBrush { .. }),
                ) => {
                    let epoch = entity_collision_epoch(collider, &script_models)
                        .unwrap_or(EntityCollisionEpoch::CurrentTick);
                    if armed && facts.proj_impact_explode {
                        if let Some(target) = match collider {
                            ColliderId::EntityDObjBone { owner, .. }
                            | ColliderId::EntityLinkedBrush { owner, .. } => owner.script_model(),
                            _ => None,
                        } {
                            destructible_intents.push(DestructibleDamageIntent {
                                source: DamageSource::Projectile(projectile.id),
                                pellet: PelletId(0),
                                attacker: projectile.owner,
                                attacker_life: projectile.owner_life,
                                target,
                                amount: facts.impact_damage.max(0) as u32,
                                splash: false,
                                epoch,
                            });
                        }
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::Entity { epoch },
                            terminal: Some(collider),
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: true,
                        });
                    } else if facts.sticks_to_world() {
                        stick_missile(tick, &mut projectile, end);
                        if facts.placed.is_some() {
                            projectile.apos.tr_base =
                                resting_angles(normal, projectile.apos.tr_base[1]);
                        }
                        light_stuck_fuse(world, tick, &facts, &mut projectile);
                        push_grenade_stick(world, tick, &projectile);
                    } else if !armed {
                        projectile.live = false;
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::Dud,
                            terminal: Some(collider),
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: false,
                        });
                    } else {
                        bounce_missile(world, tick, &mut projectile, end, normal, fraction, 0);
                        impacts.push(ProjectileImpact {
                            id: projectile.id,
                            owner: projectile.owner,
                            weapon: projectile.weapon,
                            origin: end,
                            geometry: ProjectileHitGeometry::Bounce,
                            terminal: Some(collider),
                            amount: 0,
                            fraction: Some(fraction),
                            surface_flags: None,
                            surf_type: None,
                            entnum: projectile.entnum,
                        });
                    }
                }
                Some(world_collider @ ColliderId::World { .. }) => {
                    let surf_type = hit_surf.unwrap_or(0);
                    if armed && facts.proj_impact_explode {
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type,
                            geometry: ProjectileHitGeometry::World,
                            terminal: Some(world_collider),
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags,
                            splash: true,
                        });
                    } else if facts.placed.is_some_and(|kind| !kind.holds_to_walls())
                        && normal[2] < PLACED_FLOOR_NORMAL_Z
                    {
                        // A mine thrown at a wall drops to its foot.
                        projectile.origin = core::array::from_fn(|i| end[i] + normal[i]);
                        unstick_missile(tick, &mut projectile);
                    } else if facts.sticks_to_world() {
                        if let ColliderId::World { glass_encoded, .. } = world_collider
                            && glass_encoded != 0
                        {
                            let pane = u32::from(glass_encoded).saturating_sub(1);
                            if world.world_objects().glass_is_solid(pane) {
                                projectile.stuck_pane = Some(pane);
                            }
                        }
                        stick_missile(tick, &mut projectile, end);
                        if facts.placed.is_some() {
                            projectile.apos.tr_base =
                                resting_angles(normal, projectile.apos.tr_base[1]);
                        }
                        light_stuck_fuse(world, tick, &facts, &mut projectile);
                        push_grenade_stick(world, tick, &projectile);
                    } else if !armed {
                        projectile.live = false;
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type,
                            geometry: ProjectileHitGeometry::Dud,
                            terminal: Some(world_collider),
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags,
                            splash: false,
                        });
                    } else {
                        bounce_missile(
                            world,
                            tick,
                            &mut projectile,
                            end,
                            normal,
                            fraction,
                            surf_type,
                        );
                        impacts.push(ProjectileImpact {
                            id: projectile.id,
                            owner: projectile.owner,
                            weapon: projectile.weapon,
                            origin: end,
                            geometry: ProjectileHitGeometry::Bounce,
                            terminal: Some(world_collider),
                            amount: 0,
                            fraction: Some(fraction),
                            surface_flags,
                            surf_type: hit_surf,
                            entnum: projectile.entnum,
                        });
                    }
                }
                None => {
                    if facts.stick_to_players {
                        stick_missile(tick, &mut projectile, end);
                        if facts.placed.is_some() {
                            projectile.apos.tr_base =
                                resting_angles(normal, projectile.apos.tr_base[1]);
                        }
                        light_stuck_fuse(world, tick, &facts, &mut projectile);
                        push_grenade_stick(world, tick, &projectile);
                    } else if armed && facts.proj_impact_explode {
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::World,
                            terminal: None,
                            amount: facts.impact_damage.max(0),
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: true,
                        });
                    } else if !armed {
                        projectile.live = false;
                        pending_detonation = Some(PendingDetonation {
                            projectile,
                            origin: end,
                            normal,
                            surf_type: 0,
                            geometry: ProjectileHitGeometry::Dud,
                            terminal: None,
                            amount: 0,
                            fraction: Some(fraction),
                            surface_flags: None,
                            splash: false,
                        });
                    }
                }
            }
        }
    }

    if let Some(info) = pending_detonation {
        detonated.push(info);
    }

    if detonated.is_empty() {
        projectile.velocity = projectile.velocity_at(time);
        if let Some(row) = world.projectile_mut_by_number(entnum) {
            *row = projectile;
        }
    } else {
        let _ = world.remove_projectile_by_number(entnum);
    }
    for info in &detonated {
        impacts.push(ProjectileImpact {
            id: info.projectile.id,
            owner: info.projectile.owner,
            weapon: info.projectile.weapon,
            origin: info.origin,
            geometry: info.geometry,
            terminal: info.terminal,
            amount: info.amount,
            fraction: info.fraction,
            surface_flags: info.surface_flags,
            surf_type: info.surface_flags.map(|_| info.surf_type),
            entnum: info.projectile.entnum,
        });
    }
    world.record_projectile_impacts(tick, &impacts);
    for info in &detonated {
        if info.splash {
            world.note_dying_missile(tick, info.projectile);
        }
    }
    let resolves_damage = world.publishes_snapshot();
    if resolves_damage {
        for (projectile, target) in direct_hits {
            let facts = required_projectile_facts(world, projectile.weapon);
            let Some(target_meta) = world.client_meta(target) else {
                continue;
            };
            let intent = DamageAttempt {
                source: DamageSource::Projectile(projectile.id),
                pellet: PelletId(0),
                attacker: projectile.owner,
                attacker_life: projectile.owner_life,
                target,
                target_life: target_meta.life_sequence,
                weapon: projectile.weapon,
                amount: direct_hit_damage(world, projectile.weapon, facts.impact_damage),
                killcam_entity_start_time: projectile_birth_ms(&projectile),
                inflictor_origin: Some(projectile.origin),
                hitloc: 0,
            };
            let _ = crate::damage::apply_damage_attempt(world, tick, &intent);
        }
        if let Some((creature, _)) = flown_into.filter(|_| !detonated.is_empty()) {
            let damage = direct_hit_damage(world, projectile.weapon, facts.impact_damage);
            crate::creatures::struck(world, tick, creature, projectile.owner, damage);
        }
        let destructible = world
            .world_objects_mut()
            .apply_destructible_damage_batch(&destructible_intents);
        for explode in &destructible.explodes {
            crate::damage::apply_explosion_blast(
                world,
                tick,
                &crate::damage::ExplosionBlast::from_destructible(explode),
            );
            crate::damage::apply_explode_glass_blast(world, tick, explode);
        }
    }
    for info in detonated {
        crate::tacticals::on_detonate(world, tick, &info.projectile, info.origin);
        crate::strange_bombs::on_detonate(world, tick, &info.projectile, info.origin);
        crate::wonder::on_detonate(
            world,
            tick,
            DamageSource::Projectile(info.projectile.id),
            info.projectile.owner,
            info.projectile.owner_life,
            info.projectile.weapon,
            info.origin,
            projectile_birth_ms(&info.projectile),
        );
        let marker = matches!(
            world.weapon_script_name(info.projectile.weapon),
            gamemode_iw4::killstreaks::AIRDROP_MARKER_WEAPON
                | gamemode_iw4::killstreaks::AIRDROP_MEGA_MARKER_WEAPON
        );
        if marker {
            // MW2's marker is a smoke grenade: where it comes to rest it
            // pops its signal smoke (the weapon's projExplosionEffect), which
            // the client plays from the explode event.
            world.push_entity_event(
                tick,
                EventAudience::All,
                entity_iw4::EntityEventKind::GRENADE_EXPLODE,
                crate::EntityEventPayload {
                    number: info.projectile.entnum,
                    attacker_entity_num: info.projectile.owner.0 as i32,
                    weapon: info.projectile.weapon,
                    correlation: info.projectile.id.0,
                    origin: info.origin,
                    direction: info.normal,
                    surf_type: info.surf_type,
                    ..Default::default()
                },
            );
        }
        if world.weapon_script_name(info.projectile.weapon)
            == gamemode_iw4::killstreaks::AIRDROP_MARKER_WEAPON
        {
            crate::killstreaks::marker_impact(
                world,
                tick,
                info.projectile.owner,
                info.projectile.id.0,
                info.origin,
            );
            continue;
        }
        // MW2's Emergency Airdrop: four crates around the marker.
        if world.weapon_script_name(info.projectile.weapon)
            == gamemode_iw4::killstreaks::AIRDROP_MEGA_MARKER_WEAPON
        {
            for k in 0..gamemode_iw4::killstreaks::EMERGENCY_AIRDROP_CRATES {
                let angle = k as f32 * core::f32::consts::FRAC_PI_2;
                let origin = [
                    info.origin[0] + angle.cos() * 96.0,
                    info.origin[1] + angle.sin() * 96.0,
                    info.origin[2],
                ];
                crate::killstreaks::marker_impact(
                    world,
                    tick,
                    info.projectile.owner,
                    (info.projectile.id.0 & 0x00ff_ffff) | ((k as u32 + 1) << 24),
                    origin,
                );
            }
            continue;
        }
        if info.splash {
            let facts = required_projectile_facts(world, info.projectile.weapon);
            crate::killstreaks::blast_pave_lows(
                world,
                info.projectile.owner,
                info.origin,
                facts
                    .explosion_radius
                    .max(facts.explosion_radius_min)
                    .max(0) as f32,
                facts.explosion_inner_damage.max(facts.impact_damage),
            );
        }
        if !info.splash {
            continue;
        }
        let facts = required_projectile_facts(world, info.projectile.weapon);
        let event_kind = if facts.projectile_explosion_type == 2 {
            entity_iw4::EntityEventKind::FLASHBANG_EXPLODE
        } else {
            entity_iw4::EntityEventKind::GRENADE_EXPLODE
        };
        world.push_entity_event(
            tick,
            EventAudience::All,
            event_kind,
            crate::EntityEventPayload {
                number: info.projectile.entnum,
                attacker_entity_num: info.projectile.owner.0 as i32,
                weapon: info.projectile.weapon,
                correlation: info.projectile.id.0,
                origin: info.origin,
                direction: info.normal,
                surf_type: info.surf_type,
                ..Default::default()
            },
        );
        if !resolves_damage {
            continue;
        }
        if facts.projectile_explosion_type == 2 {
            crate::damage::apply_flashbang_blast(
                world,
                tick,
                info.origin,
                facts.explosion_radius.max(0) as f32,
                facts.explosion_radius_min.max(0) as f32,
            );
        }
        let mut radius = facts
            .explosion_radius
            .max(facts.explosion_radius_min)
            .max(0) as f32;
        let mut damage = [
            facts.explosion_inner_damage as f32,
            facts.explosion_outer_damage.max(0) as f32,
        ];
        // A killstreak round (mortar rod, Night Raven missile) hits with its
        // own numbers, not those of the Predator whose model it borrows.
        if facts.placed == Some(PlacedKind::BouncingBetty) {
            damage = BETTY_DAMAGE;
        }
        if let Some(at) = world
            .blast_overrides
            .iter()
            .position(|&(id, _, _)| id == info.projectile.id)
        {
            let (_, r, d) = world.blast_overrides.remove(at);
            radius = r;
            damage = d;
        }
        // Its spears do the damage, whatever its own row says.
        let spears = world.weapon_script_name(info.projectile.weapon).starts_with("spikemore");
        if spears {
            (radius, damage) = (1.0, [1.0, 0.0]);
        }
        if radius <= 0.0 || (damage[0] <= 0.0 && damage[1] <= 0.0) {
            continue;
        }
        let blast = crate::damage::ExplosionBlast {
            origin: info.origin,
            radius,
            inner_damage: damage[0],
            outer_damage: damage[1],
            weapon: info.projectile.weapon,
            source: DamageSource::Projectile(info.projectile.id),
            attacker: info.projectile.owner,
            attacker_life: info.projectile.owner_life,
            killcam_entity_start_time: projectile_birth_ms(&info.projectile),
            facing: claymore_facing(world, info.projectile.id),
            half_height: (facts.placed == Some(PlacedKind::BouncingBetty))
                .then_some(BETTY_BLAST_HALF_HEIGHT),
        };
        crate::damage::apply_explosion_blast(world, tick, &blast);
        let chain = crate::damage::apply_explosion_destructibles(world, &blast, None);
        for explode in &chain {
            crate::damage::apply_explosion_blast(
                world,
                tick,
                &crate::damage::ExplosionBlast::from_destructible(explode),
            );
        }
        crate::damage::apply_shared_glass_blast(
            world,
            tick,
            info.origin,
            facts.explosion_inner_damage,
            facts.explosion_outer_damage,
            radius,
        );
    }
}

fn push_grenade_bounce(
    world: &mut FrameWorld,
    tick: Tick,
    projectile: &ProjectileState,
    surf_type: u8,
) {
    world.push_entity_event(
        tick,
        EventAudience::All,
        entity_iw4::EntityEventKind::GRENADE_BOUNCE,
        crate::EntityEventPayload {
            number: projectile.entnum,
            weapon: projectile.weapon,
            correlation: projectile.id.0,
            origin: projectile.origin,
            event_parm: i32::from(surf_type),
            surf_type,
            ..Default::default()
        },
    );
}

fn push_grenade_stick(world: &mut FrameWorld, tick: Tick, projectile: &ProjectileState) {
    world.push_entity_event(
        tick,
        EventAudience::All,
        entity_iw4::EntityEventKind::GRENADE_STICK,
        crate::EntityEventPayload {
            number: projectile.entnum,
            weapon: projectile.weapon,
            correlation: projectile.id.0,
            origin: projectile.origin,
            ..Default::default()
        },
    );
}

fn missile_glass_punch_eligible(speed: f32, surface_flags: u32, glass_encoded: u16) -> bool {
    speed >= MISSILE_GLASS_SHATTER_VEL
        && surface_type_from_flags(surface_flags) == SURF_TYPE_GLASS
        && glass_encoded != 0
}

fn park_missile_at(
    tick: Tick,
    projectile: &mut ProjectileState,
    origin: [f32; 3],
    velocity: [f32; 3],
) {
    let time = level_time_ms(tick);
    projectile.origin = origin;
    projectile.velocity = velocity;
    projectile.pos.tr_base = origin;
    projectile.pos.tr_time = time;
    projectile.pos.tr_delta = velocity;
}

/// A bolt has no fuse running until it sticks.
const STUCK_FUSE_MS: i32 = 1_500;

/// Black Ops' launchers whose bolt, once stuck, is a charge of its own.
const CHARGES: [(&str, &str); 2] =
    [("crossbow_explosive", "explosive_bolt"), ("sniper_explosive", "sniper_explosive_bolt")];

fn light_stuck_fuse(
    world: &FrameWorld,
    tick: Tick,
    facts: &EquipmentRuntimeFacts,
    projectile: &mut ProjectileState,
) {
    if facts.placed.is_some() || facts.retrievable || projectile.detonate_at_ms.is_some() {
        return;
    }
    let name = world.weapon_script_name(projectile.weapon);
    let charge = CHARGES.iter().find(|(gun, _)| name.contains(gun)).and_then(|(_, bolt)| {
        let upgraded = if name.contains("_upgraded") { "_upgraded" } else { "" };
        crate::zombies::first_of(world, &[&format!("{bolt}{upgraded}_zm")])
    });
    let mut fuse = STUCK_FUSE_MS;
    if let Some(charge) = charge {
        fuse = required_projectile_facts(world, charge).fuse_time_ms.max(100);
        projectile.weapon = charge;
    }
    projectile.detonate_at_ms = Some(level_time_ms(tick) + fuse);
}

fn stick_missile(tick: Tick, projectile: &mut ProjectileState, origin: [f32; 3]) {
    let time = level_time_ms(tick);
    projectile.origin = origin;
    projectile.velocity = [0.0, 0.0, 0.0];
    projectile.pos.tr_type = TR_STATIONARY;
    projectile.pos.tr_time = time;
    projectile.pos.tr_duration = 0;
    projectile.pos.tr_base = origin;
    projectile.pos.tr_delta = [0.0, 0.0, 0.0];
    projectile.apos = Trajectory {
        tr_type: TR_STATIONARY,
        tr_time: time,
        tr_duration: 0,
        tr_base: bg_evaluate_trajectory(&projectile.apos, time),
        tr_delta: [0.0; 3],
    };
}

/// The flattest a surface may be off level for a mine to rest on it.
const PLACED_FLOOR_NORMAL_Z: f32 = 0.7;

/// How a placed item lies: its base flat on the surface, facing the way it
/// was thrown.
fn resting_angles(normal: [f32; 3], yaw: f32) -> [f32; 3] {
    let up = vec3_normalize(normal).unwrap_or([0.0, 0.0, 1.0]);
    let level = forward([0.0, yaw, 0.0]);
    // Straight at a wall there is no such way along it: up the wall, then.
    let flat = |v: [f32; 3]| {
        let along = v[0] * up[0] + v[1] * up[1] + v[2] * up[2];
        vec3_normalize(core::array::from_fn(|i| v[i] - up[i] * along))
            .filter(|_| along.abs() < 0.99)
    };
    let Some(ahead) = flat(level).or_else(|| flat([0.0, 0.0, 1.0])) else {
        return [0.0, yaw, 0.0];
    };
    let left = [
        up[1] * ahead[2] - up[2] * ahead[1],
        up[2] * ahead[0] - up[0] * ahead[2],
        up[0] * ahead[1] - up[1] * ahead[0],
    ];
    math_iw4::axis_to_angles([ahead, left, up])
}

fn knife_impact(
    world: &mut FrameWorld,
    tick: Tick,
    projectile: &mut ProjectileState,
    normal: [f32; 3],
    fraction: f32,
    surf_type: u8,
    player_hit: bool,
) {
    let time = level_time_ms(tick);
    let hit_time =
        time - crate::MATCH_TICK_MS as i32 + (crate::MATCH_TICK_MS as f32 * fraction) as i32;
    let facts = required_projectile_facts(world, projectile.weapon);
    projectile.velocity = projectile.velocity_at(hit_time);
    bounce_velocity(projectile, normal, &facts, surf_type);
    let speed = vec3_length(projectile.velocity);
    let direction = vec3_normalize(projectile.velocity).unwrap_or([0.0; 3]);
    let incidence: f32 = (0..3).map(|i| direction[i] * normal[i]).sum();
    let floor = normal[2] > 0.7;
    let stop = (player_hit && facts.stick_to_players)
        || (!player_hit && ((floor && speed < 20.0) || incidence > 0.7));
    if !stop {
        projectile.origin = core::array::from_fn(|i| {
            projectile.origin[i]
                + if i == 2 {
                    (normal[i] * 0.1).min(0.0)
                } else {
                    normal[i] * 0.1
                }
        });
        projectile.pos.tr_base = projectile.origin;
        projectile.pos.tr_time = time;
        projectile.pos.tr_delta = projectile.velocity;
        apply_missile_land_angles(world, tick, projectile, normal, fraction);
        push_grenade_bounce(world, tick, projectile, surf_type);
        return;
    }
    let mut angles = bg_evaluate_trajectory(&projectile.apos, hit_time);
    let mut origin = projectile.origin;
    if !player_hit && floor && (speed < 20.0 || incidence < 0.7) {
        let forward = forward(angles);
        let dot: f32 = (0..3).map(|i| forward[i] * normal[i]).sum();
        angles = math_iw4::vect_to_angles(core::array::from_fn(|i| forward[i] - dot * normal[i]));
        let (_, right, up) = math_iw4::angle_vectors(angles);
        let side: f32 = (0..3).map(|i| normal[i] * right[i]).sum();
        let vertical: f32 = (0..3).map(|i| normal[i] * up[i]).sum();
        angles[2] = side.atan2(vertical).to_degrees() + 90.0;
        origin[2] -= 1.0;
    } else {
        angles[0] = normal[2].atan2(normal[0].hypot(normal[1])).to_degrees()
            + host_flrand(world.combat_rng_mut(), -15.0, 15.0);
        let forward = forward(angles);
        origin = core::array::from_fn(|i| origin[i] - normal[i] * 1.5 - forward[i] * 4.5);
    }
    stick_missile(tick, projectile, origin);
    projectile.apos.tr_base = angles;
    push_grenade_stick(world, tick, projectile);
}

fn unstick_missile(tick: Tick, projectile: &mut ProjectileState) {
    let time = level_time_ms(tick);
    projectile.velocity = [0.0, 0.0, 0.0];
    projectile.pos.tr_type = TR_GRAVITY;
    projectile.pos.tr_time = time;
    projectile.pos.tr_duration = 0;
    projectile.pos.tr_base = projectile.origin;
    projectile.pos.tr_delta = [0.0, 0.0, 0.0];
}

fn apply_missile_land_angles(
    world: &mut FrameWorld,
    tick: Tick,
    projectile: &mut ProjectileState,
    normal: [f32; 3],
    fraction: f32,
) {
    let time = level_time_ms(tick);
    let prev = time.saturating_sub(crate::MATCH_TICK_MS as i32);
    let hit_time = prev.saturating_add(((time - prev) as f32 * fraction) as i32);
    let (g_random, wall_spin_addend) = {
        let rng = world.combat_rng_mut();
        let g_random = rng.next_u32() as f32 * (1.0 / 4_294_967_296.0);
        let wall_spin_addend = ((rng.next_u32() & 0x7f) as i32 - 63) as f32;
        (g_random, wall_spin_addend)
    };
    projectile.apos = missile_land_angles(MissileLandAnglesIn {
        apos: projectile.apos,
        normal,
        hit_time_ms: hit_time,
        force_align: false,
        g_random,
        wall_spin_addend,
    })
    .apos;
}

/// Below this speed a retrievable throw bouncing on a floor comes to rest.
const RETRIEVABLE_REST_SPEED: f32 = 20.0;

fn bounce_missile(
    world: &mut FrameWorld,
    tick: Tick,
    projectile: &mut ProjectileState,
    origin: [f32; 3],
    normal: [f32; 3],
    fraction: f32,
    surf_type: u8,
) -> f32 {
    let time = level_time_ms(tick);
    let prev = time.saturating_sub(crate::MATCH_TICK_MS as i32);
    let hit_time = prev.saturating_add(((time - prev) as f32 * fraction) as i32);
    projectile.velocity = projectile.velocity_at(hit_time);
    let incoming = projectile.velocity;
    let facts = required_projectile_facts(world, projectile.weapon);
    bounce_velocity(projectile, normal, &facts, surf_type);
    let outgoing = projectile.velocity;
    // A retrievable throw that has slid to a stop on a floor lies flat and
    // still there. Without this it kept its throw spin, turning in place on
    // the ground.
    if facts.retrievable && normal[2] > 0.7 && vec3_length(outgoing) < RETRIEVABLE_REST_SPEED {
        let mut angles = missile_land_angles(MissileLandAnglesIn {
            apos: projectile.apos,
            normal,
            hit_time_ms: hit_time,
            force_align: true,
            g_random: 0.0,
            wall_spin_addend: 0.0,
        })
        .angles;
        // The tomahawk model's handle runs along its up axis: rolled a
        // quarter turn it lies on its side instead of standing on the handle.
        angles[2] = 90.0;
        stick_missile(tick, projectile, origin);
        projectile.apos.tr_base = angles;
        return vec3_length(core::array::from_fn(|i| outgoing[i] - incoming[i]));
    }
    projectile.origin = origin;
    projectile.pos.tr_base = origin;
    projectile.pos.tr_time = time;
    projectile.pos.tr_delta = projectile.velocity;
    apply_missile_land_angles(world, tick, projectile, normal, fraction);
    let delta = vec3_length([
        outgoing[0] - incoming[0],
        outgoing[1] - incoming[1],
        outgoing[2] - incoming[2],
    ]);
    if delta > BOUNCE_EVENT_SPEED_DELTA {
        push_grenade_bounce(world, tick, projectile, surf_type);
    }
    delta
}

fn required_projectile_facts(world: &FrameWorld, weapon: u32) -> EquipmentRuntimeFacts {
    world
        .equipment_facts_for(weapon)
        .or_else(|| world.missile_launch_facts(weapon))
        .unwrap_or_else(|| {
            panic!("G_RunMissile needs a validated equipment row; bounce/damage must not default to zero");
        })
}

fn bounce_velocity(
    projectile: &mut ProjectileState,
    normal: [f32; 3],
    facts: &EquipmentRuntimeFacts,
    surf_type: u8,
) {
    let coefficients = facts
        .parallel_bounce
        .as_ref()
        .zip(facts.perpendicular_bounce.as_ref())
        .and_then(|(p, n)| p.get(surf_type as usize).zip(n.get(surf_type as usize)))
        .unwrap_or_else(|| panic!("missing projectile surface bounce coefficients"));
    let incoming = projectile.velocity;
    projectile.velocity =
        bounce_reflected_scale(incoming, normal, *coefficients.0, *coefficients.1);
}

fn bounce_reflected_scale(
    incoming: [f32; 3],
    normal: [f32; 3],
    parallel: f32,
    perpendicular: f32,
) -> [f32; 3] {
    let speed = vec3_length(incoming);
    let nlen = vec3_length(normal);
    if speed < 1e-6 || nlen < 1e-6 {
        return [0.0, 0.0, 0.0];
    }
    let n = [normal[0] / nlen, normal[1] / nlen, normal[2] / nlen];
    let d = incoming[0] * n[0] + incoming[1] * n[1] + incoming[2] * n[2];
    let reflected = [
        incoming[0] - 2.0 * d * n[0],
        incoming[1] - 2.0 * d * n[1],
        incoming[2] - 2.0 * d * n[2],
    ];
    let incidence = (-d / speed).clamp(0.0, 1.0);
    let factor = parallel + (perpendicular - parallel) * incidence;
    [
        reflected[0] * factor,
        reflected[1] * factor,
        reflected[2] * factor,
    ]
}

fn startsolid_normal(start: [f32; 3], end: [f32; 3]) -> [f32; 3] {
    let d = [start[0] - end[0], start[1] - end[1], start[2] - end[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-6 {
        [0.0, 0.0, 1.0]
    } else {
        [d[0] / len, d[1] / len, d[2] / len]
    }
}

fn entity_collision_epoch(
    terminal: ColliderId,
    rows: &[EntityCollisionTraceGeom],
) -> Option<EntityCollisionEpoch> {
    let owner = match terminal {
        ColliderId::EntityDObjBone { owner, .. } | ColliderId::EntityLinkedBrush { owner, .. } => {
            owner
        }
        ColliderId::World { .. } | ColliderId::Player { .. } => return None,
    };
    rows.iter()
        .find(|row| row.owner == owner)
        .map(|row| row.epoch)
}

/// A care package marker that strikes someone only stings like a tactical
/// grenade's direct hit (MW2: the marker is a smoke grenade); it never kills.
fn direct_hit_damage(world: &FrameWorld, weapon: u32, impact_damage: i32) -> i32 {
    let name = world.weapon_script_name(weapon);
    if name != gamemode_iw4::killstreaks::AIRDROP_MARKER_WEAPON
        && name != gamemode_iw4::killstreaks::AIRDROP_MEGA_MARKER_WEAPON
    {
        return impact_damage.max(0);
    }
    const TACTICAL_FALLBACK: i32 = 5;
    let tactical = ["flash_grenade_mp", "concussion_grenade_mp", "smoke_grenade_mp"]
        .iter()
        .filter_map(|name| world.weapon_index_by_script_name(name))
        .filter_map(|index| world.equipment_facts_for(index))
        .map(|facts| facts.impact_damage)
        .find(|damage| *damage > 0)
        .unwrap_or(TACTICAL_FALLBACK);
    tactical.clamp(1, TACTICAL_FALLBACK * 3)
}

#[cfg(test)]
mod placed_tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| ((a[i] - b[i] + 540.0).rem_euclid(360.0) - 180.0).abs() < 0.1)
    }

    #[test]
    fn a_placed_item_lies_flat_facing_the_throw() {
        assert!(near(resting_angles([0.0, 0.0, 1.0], 90.0), [0.0, 90.0, 0.0]));
        // Uphill to the east: the nose tips up with the slope.
        let slope = resting_angles([-0.6, 0.0, 0.8], 0.0);
        assert!((forward(slope)[2] - 0.6).abs() < 0.01, "{slope:?}");
        // C4 straight on a wall points up it rather than nowhere.
        assert!(forward(resting_angles([-1.0, 0.0, 0.0], 0.0))[2] > 0.99);
    }

    #[test]
    fn a_betty_trips_near_its_own_level_only() {
        let at = [0.0; 3];
        assert!(betty_reaches(at, [90.0, 0.0, 10.0], 60.0));
        assert!(!betty_reaches(at, [110.0, 0.0, 0.0], 60.0));
        assert!(!betty_reaches(at, [0.0, 0.0, 128.0], 60.0), "the floor above");
        assert!(!betty_reaches(at, [0.0, 0.0, -128.0], 60.0), "the floor below");
    }

    #[test]
    fn placed_items_are_known_by_script_name() {
        for (name, kind, explosive) in [
            ("bouncingbetty_mp", PlacedKind::BouncingBetty, true),
            ("scrambler_mp", PlacedKind::Scrambler, false),
            ("claymore_mp", PlacedKind::Claymore, true),
        ] {
            assert_eq!(PlacedKind::of_script_name(name), Some(kind));
            assert_eq!(kind.is_explosive(), explosive);
        }
        assert_eq!(PlacedKind::of_script_name("tabun_gas_mp"), None);
    }
}

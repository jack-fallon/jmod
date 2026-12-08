use crate::frame::FrameWorld;
use crate::{ClientId, ClientLifecycle, MatchPhase, Tick};
use gamemode_iw4::{
    GameModeKind, Team, UseHoldLoopInput, UseHoldLoopState, UseHoldLoopTick, dd, sab, sd,
};
use playerstate_iw4::{PM_TYPE_NORMAL_LINKED, buttons};

/// Round-based gametypes run the clock too; the remaining time is the current
/// round's, not the match's.
fn evaluate_round_clock(world: &mut FrameWorld, tick: Tick, remaining_ms: u32) {
    let limit_ms = round_time_limit_ms(world.bootstrap_ref().kind);
    let Some(emit) = gamemode_iw4::match_clock::clock_tick(gamemode_iw4::ClockTick {
        time_remaining_ms: remaining_ms as i32,
        time_limit_minutes: limit_ms as f32 / 60_000.0,
        half_time: false,
        timer_stopped: false,
    }) else {
        return;
    };
    if emit.countdown_tick {
        crate::score::push_countdown_tick_event(world, tick);
    }
    world.set_pending_match_clock(Some(emit));
}

/// One round's clock in the bomb modes.
#[must_use]
pub fn round_time_limit_ms(kind: GameModeKind) -> u32 {
    match kind {
        GameModeKind::SearchAndDestroy => sd::TIME_LIMIT_MS,
        GameModeKind::Sabotage => sab::TIME_LIMIT_MS,
        _ => dd::TIME_LIMIT_MS,
    }
}

/// Sabotage's sudden-death overtime has no source clock; two minutes keeps a
/// stalled round from running forever. Running out is a draw.
pub const SAB_OVERTIME_MS: u32 = 120_000;

/// Whether the sides swap after `round` ends.
#[must_use]
pub fn switches_sides_after(kind: GameModeKind, round: u32) -> bool {
    match kind {
        GameModeKind::Demolition => true,
        GameModeKind::SearchAndDestroy => round % sd::ROUND_SWITCH == 0,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectiveFlash {
    pub teams: u8,

    pub start_ms: u32,

    pub stop_ms: Option<u32>,
}

impl ObjectiveFlash {
    pub const AXIS: u8 = 1;

    pub const ALLIES: u8 = 2;

    #[must_use]
    pub fn team_bit(team: Team) -> u8 {
        match team {
            Team::Axis => Self::AXIS,
            Team::Allies => Self::ALLIES,
            _ => 0,
        }
    }

    #[must_use]
    pub fn shows_to(&self, team: Team) -> bool {
        self.teams & Self::team_bit(team) != 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectiveView {
    pub id: u32,
    pub model_source: u32,
    pub label: String,
    pub origin: [f32; 3],
    pub owner: Team,
    pub progress: f32,
    pub capturing: Team,
    pub contested: bool,
    pub users: Vec<ClientId>,

    pub flash: Option<ObjectiveFlash>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveHull {
    pub mid: [f32; 3],
    pub half: [f32; 3],
    pub slabs: Vec<([f32; 3], f32, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BombSite {
    pub view: ObjectiveView,
    pub intact_sources: Vec<u32>,
    pub destroyed_sources: Vec<u32>,
    pub hulls: Vec<ObjectiveHull>,
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
    pub planted_at_ms: Option<u32>,
    pub planter: Option<ClientId>,
    pub bomb_origin: [f32; 3],
    pub bomb_angles: [f32; 3],
    pub destroyed: bool,
    pub user: Option<ClientId>,
    pub return_weapon: Option<u32>,
    pub hold: UseHoldLoopState,
}

/// Why a round or match ended: the outcome screen's second line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EndReason {
    #[default]
    None = 0,
    TimeLimit = 1,
    ScoreLimit = 2,
    TargetDestroyed = 3,
    BombDefused = 4,
    AxisEliminated = 5,
    AlliesEliminated = 6,
}

impl EndReason {
    #[must_use]
    pub fn from_u8(raw: u8) -> Option<Self> {
        Some(match raw {
            0 => Self::None,
            1 => Self::TimeLimit,
            2 => Self::ScoreLimit,
            3 => Self::TargetDestroyed,
            4 => Self::BombDefused,
            5 => Self::AxisEliminated,
            6 => Self::AlliesEliminated,
            _ => return None,
        })
    }

    #[must_use]
    pub fn eliminated(team: Team) -> Self {
        if team == Team::Axis {
            Self::AxisEliminated
        } else {
            Self::AlliesEliminated
        }
    }
}

/// A carried objective: the S&D or Sabotage bomb, or a CTF flag. `view.origin`
/// follows the carrier; `view.owner` is the team it belongs to (the bomb's is
/// the team allowed to carry it, Free when anyone may).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portable {
    pub view: ObjectiveView,
    pub home: [f32; 3],
    pub home_angles: [f32; 3],
    pub angles: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub carrier: Option<ClientId>,
    pub dropped_at_ms: Option<u32>,
    pub hidden: bool,
}

impl Portable {
    #[must_use]
    pub fn at_home(&self) -> bool {
        self.carrier.is_none() && self.view.origin == self.home
    }

    #[must_use]
    pub fn drawn(&self) -> bool {
        !self.hidden && self.carrier.is_none()
    }

    pub(crate) fn return_home(&mut self) {
        self.carrier = None;
        self.dropped_at_ms = None;
        self.view.origin = self.home;
        self.angles = self.home_angles;
    }

    pub(crate) fn touched_by(&self, origin: [f32; 3]) -> bool {
        let dz = origin[2] - self.view.origin[2];
        (origin[0] - self.view.origin[0]).hypot(origin[1] - self.view.origin[1]) <= self.radius
            && (-crate::bullet_collision::PLAYER_MAXS[2]..=self.height).contains(&dz)
    }
}

/// A Headquarters radio: its trigger hulls and the authored models shown
/// while it is the active HQ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Radio {
    pub view: ObjectiveView,
    pub hulls: Vec<ObjectiveHull>,
    pub sources: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectiveMatch {
    pub flags: Vec<ObjectiveView>,
    pub flag_models: [String; 3],
    pub use_weapons: [u32; 2],
    pub restoring: Vec<(ClientId, u32, u32)>,
    pub bombs: Vec<BombSite>,
    pub last_plant: Option<(ClientId, u32)>,
    pub scores: [i32; 3],
    pub attackers: Team,
    pub round: u32,
    pub round_remaining_ms: u32,
    pub round_end_at_ms: Option<u32>,
    pub winner: Option<Team>,
    pub match_over: bool,
    pub portables: Vec<Portable>,
    pub radios: Vec<Radio>,
    pub hq_active: Option<u32>,
    pub hq_previous: Option<u32>,
    pub hq_next_at_ms: Option<u32>,
    pub hq_expire_at_ms: Option<u32>,
    pub hq_award_at_ms: Option<u32>,
    pub overtime_since_ms: Option<u32>,
    pub no_respawn: bool,
    /// When the current round (or the match) ended, for the outcome screen.
    pub ended_at_ms: Option<u32>,
    pub end_reason: EndReason,
}
impl Default for ObjectiveMatch {
    fn default() -> Self {
        Self {
            flags: Vec::new(),
            flag_models: Default::default(),
            use_weapons: [0; 2],
            restoring: Vec::new(),
            bombs: Vec::new(),
            last_plant: None,
            scores: [0; 3],
            attackers: Team::Allies,
            round: 1,
            round_remaining_ms: dd::TIME_LIMIT_MS,
            round_end_at_ms: None,
            winner: None,
            match_over: false,
            portables: Vec::new(),
            radios: Vec::new(),
            hq_active: None,
            hq_previous: None,
            hq_next_at_ms: None,
            hq_expire_at_ms: None,
            hq_award_at_ms: None,
            overtime_since_ms: None,
            no_respawn: false,
            ended_at_ms: None,
            end_reason: EndReason::None,
        }
    }
}
impl ObjectiveMatch {
    pub(crate) fn constrain_cmds(&self, cmds: &mut [(ClientId, playerstate_iw4::UserCmd)]) {
        for (id, cmd) in cmds {
            // Active use (plant/defuse): the player is linked to the site, so
            // translation is dropped while viewangles, stance and the melee or
            // grenade cancels keep flowing.
            if let Some(site) = self.bombs.iter().find(|b| b.user == Some(*id)) {
                let weapon = self.use_weapons[usize::from(site.planted_at_ms.is_some())];
                cmd.weapon = weapon as u16;
                cmd.weapon_mapped = weapon as u16;
                cmd.forwardmove = 0;
                cmd.rightmove = 0;
                continue;
            }
            // The briefcase is taken back after the unlink, and the freed player
            // keeps full movement: steer the weapon switch, never the movement.
            if let Some((_, weapon, _)) = self.restoring.iter().find(|(c, _, _)| c == id) {
                cmd.weapon = *weapon as u16;
                cmd.weapon_mapped = *weapon as u16;
            }
        }
    }
    pub fn model_visible(&self, source: u32) -> Option<bool> {
        if let Some(index) = self.radios.iter().position(|r| r.sources.contains(&source)) {
            return Some(self.hq_active == Some(index as u32));
        }
        self.bombs.iter().find_map(|site| {
            if site.intact_sources.contains(&source) {
                Some(!site.destroyed)
            } else if site.destroyed_sources.contains(&source) {
                Some(site.destroyed)
            } else {
                None
            }
        })
    }
    pub fn collision_active(&self, owner: crate::AuthorityModelOwner) -> bool {
        owner
            .script_model()
            .and_then(|id| self.model_visible(id.to_wire()))
            .unwrap_or(true)
    }
    pub fn defenders(&self) -> Team {
        if self.attackers == Team::Allies {
            Team::Axis
        } else {
            Team::Allies
        }
    }
}

fn flash_audience(owner: Team, capturing: Team) -> u8 {
    if capturing == Team::Free || capturing == owner {
        return 0;
    }
    if owner == Team::Free {
        ObjectiveFlash::team_bit(capturing)
    } else {
        ObjectiveFlash::AXIS | ObjectiveFlash::ALLIES
    }
}

pub(crate) fn sync_dom(world: &mut FrameWorld, tick: Tick) {
    if world.bootstrap_ref().kind != GameModeKind::Domination {
        return;
    }
    let now_ms = tick.0.saturating_mul(crate::MATCH_TICK_MS);
    let previous: Vec<(u32, Option<ObjectiveFlash>)> = world
        .objectives
        .flags
        .iter()
        .map(|flag| (flag.id, flag.flash))
        .collect();
    let flags = world
        .use_objects()
        .iter()
        .filter(|o| o.callback_kind == gamemode_iw4::UseCallbackKind::DomFlag)
        .map(|o| ObjectiveView {
            id: o.id,
            model_source: world
                .objectives
                .flags
                .iter()
                .find(|f| f.id == o.id)
                .map(|f| f.model_source)
                .expect("installed DOM model binding"),
            label: o
                .script_label
                .as_str()
                .trim_start_matches('_')
                .to_uppercase(),
            origin: o.script_origin,
            owner: match o.owner_team {
                gamemode_iw4::GameObjectTeam::Axis => Team::Axis,
                gamemode_iw4::GameObjectTeam::Allies => Team::Allies,
                _ => Team::Free,
            },
            progress: (o.cur_progress as f32 / o.use_time_ms.max(1) as f32).clamp(0.0, 1.0),
            capturing: o.claim.as_team().unwrap_or(Team::Free),
            contested: o
                .touching
                .iter()
                .any(|(_, t, _)| *t == gamemode_iw4::ProxClaimTeam::Axis)
                && o.touching
                    .iter()
                    .any(|(_, t, _)| *t == gamemode_iw4::ProxClaimTeam::Allies),
            users: o.touching.iter().map(|(id, _, _)| *id).collect(),
            flash: {
                let owner = match o.owner_team {
                    gamemode_iw4::GameObjectTeam::Axis => Team::Axis,
                    gamemode_iw4::GameObjectTeam::Allies => Team::Allies,
                    _ => Team::Free,
                };
                let teams = flash_audience(owner, o.claim.as_team().unwrap_or(Team::Free));
                let prior = previous
                    .iter()
                    .find(|(id, _)| *id == o.id)
                    .and_then(|(_, flash)| *flash);
                if teams != 0 {
                    Some(
                        prior
                            .filter(|flash| flash.teams == teams && flash.stop_ms.is_none())
                            .unwrap_or(ObjectiveFlash {
                                teams,
                                start_ms: now_ms,
                                stop_ms: None,
                            }),
                    )
                } else {
                    prior
                        .map(|flash| ObjectiveFlash {
                            stop_ms: Some(flash.stop_ms.unwrap_or(now_ms)),
                            ..flash
                        })
                        .filter(|flash| {
                            now_ms.saturating_sub(flash.stop_ms.unwrap_or(now_ms))
                                < crate::MATCH_TICK_MS.saturating_mul(2)
                        })
                }
            },
        })
        .collect();
    world.objectives.flags = flags;
    let scores = world.team_scores();
    world.objectives.scores = [0, scores.axis, scores.allies];
}

pub(crate) fn touching(origin: [f32; 3], site: &BombSite) -> bool {
    touching_hulls(origin, &site.hulls)
}

pub(crate) fn touching_hulls(origin: [f32; 3], hulls: &[ObjectiveHull]) -> bool {
    let mid: [f32; 3] = std::array::from_fn(|i| {
        origin[i]
            + (crate::bullet_collision::PLAYER_MAXS[i] + crate::bullet_collision::PLAYER_MINS[i])
                * 0.5
    });
    let half: [f32; 3] = std::array::from_fn(|i| {
        (crate::bullet_collision::PLAYER_MAXS[i] - crate::bullet_collision::PLAYER_MINS[i]) * 0.5
    });
    hulls.iter().any(|h| {
        gamemode_iw4::use_bind::capsule_trigger_hull_contact(mid, half, h.mid, h.half, &h.slabs)
    })
}

fn use_weapon_ammo(world: &mut FrameWorld, id: ClientId, weapon: u32, count: i32) {
    let facts = world
        .combat_facts_for(weapon)
        .expect("installed DD weapon facts");
    let ammo = weapon_iw4::bg_ammo_table_key(facts.ammo_index, weapon);
    let clip = weapon_iw4::bg_clip_table_key(facts.clip_index, weapon);
    if let Some(ps) = world.player_mut(id) {
        weapon_iw4::bg_set_ammo_not_in_clip(&mut ps.ammo, ammo, count);
        weapon_iw4::bg_set_clip_for_hand(&mut ps.ammoclip, clip, 0, count);
    }
}

/// The user is linked to the trigger on the USE press and unlinked in the frame
/// the hold completes or is released. The briefcase take-back afterwards runs on
/// a freed player, so `restoring` must never re-freeze movement.
fn link_user(world: &mut FrameWorld, id: ClientId) {
    if let Some(p) = world.player_mut(id).filter(|p| p.pm_type == 0) {
        p.pm_type = PM_TYPE_NORMAL_LINKED;
    }
}

fn unlink_user(world: &mut FrameWorld, id: ClientId) {
    if let Some(p) = world
        .player_mut(id)
        .filter(|p| p.pm_type == PM_TYPE_NORMAL_LINKED)
    {
        p.pm_type = 0;
    }
}

pub(crate) fn sound(world: &mut FrameWorld, tick: Tick, origin: [f32; 3], name: &str) {
    let index = world.sound_alias_index(name);
    world.push_entity_event(
        tick,
        crate::EventAudience::All,
        entity_iw4::EntityEventKind::SOUND_ALIAS,
        crate::EntityEventPayload {
            number: 2046,
            event_parm: i32::from(index),
            origin,
            ..Default::default()
        },
    );
}

pub fn other_team(team: Team) -> Team {
    match team {
        Team::Axis => Team::Allies,
        Team::Allies => Team::Axis,
        Team::Free => Team::Free,
    }
}

pub(crate) fn team_of(world: &FrameWorld, id: ClientId) -> Team {
    world
        .client_meta(id)
        .and_then(|m| Team::from_retail_u8(m.client_state_team as u8))
        .unwrap_or(Team::Free)
}

pub(crate) fn alive(world: &FrameWorld, id: ClientId) -> bool {
    world
        .client_meta(id)
        .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
        && world.player(id).is_some_and(|p| p.health > 0)
}

/// Where a dropped object lands: straight down from the carrier, as
/// `_gameobjects::setDropped` traces it.
pub(crate) fn drop_point(world: &mut FrameWorld, origin: [f32; 3]) -> [f32; 3] {
    let mut start = origin;
    start[2] += 20.0;
    let mut end = origin;
    end[2] -= 2000.0;
    let trace = world.trace_world(start, end, [0.0; 3], [0.0; 3], 0x11);
    std::array::from_fn(|i| start[i] + (end[i] - start[i]) * trace.fraction)
}

/// Players with a class on each team, and how many of them are not dead.
fn team_presence(world: &FrameWorld) -> [(u32, u32); 3] {
    let mut out = [(0, 0); 3];
    for id in world.client_ids_sorted() {
        let Some(meta) = world.client_meta(id).filter(|m| m.loadout.is_some()) else {
            continue;
        };
        let team = team_of(world, id);
        if team == Team::Free {
            continue;
        }
        let row = &mut out[team as usize];
        row.0 += 1;
        if matches!(
            meta.lifecycle,
            ClientLifecycle::Alive
                | ClientLifecycle::SpawnPending
                | ClientLifecycle::RespawnPending
        ) {
            row.1 += 1;
        }
    }
    out
}

/// No respawns: every S&D life, and Sabotage once overtime's grace is over.
pub(crate) fn respawn_blocked(world: &FrameWorld) -> bool {
    match world.bootstrap_ref().kind {
        GameModeKind::SearchAndDestroy => true,
        GameModeKind::Sabotage => world.objectives.no_respawn,
        _ => false,
    }
}

/// `_spectating.gsc`: a player out of lives follows a living teammate (an
/// enemy once the whole team is down); fire cycles forward, aim backward.
fn advance_spectating(world: &mut FrameWorld, cmds: &[(u32, u32)]) {
    for id in world.client_ids_sorted() {
        let watching = world.phase() == MatchPhase::Playing
            && world
                .client_meta(id)
                .is_some_and(|m| m.lifecycle == ClientLifecycle::Dead)
            && crate::modes::out_of_lives(world, id);
        let buttons = cmds.iter().find(|(c, _)| *c == id.0).map_or(0, |(_, b)| *b);
        if !watching {
            let meta = world.client_meta_mut(id);
            meta.spectating = None;
            meta.spectate_buttons = buttons;
            continue;
        }
        let team = team_of(world, id);
        let living: Vec<ClientId> = world
            .client_ids_sorted()
            .into_iter()
            .filter(|other| *other != id && alive(world, *other))
            .collect();
        let teammates: Vec<ClientId> = living
            .iter()
            .copied()
            .filter(|other| team_of(world, *other) == team)
            .collect();
        let pool = if teammates.is_empty() {
            living
        } else {
            teammates
        };
        let meta = world.client_meta_mut(id);
        let pressed = buttons & !meta.spectate_buttons;
        meta.spectate_buttons = buttons;
        let current = meta
            .spectating
            .and_then(|target| pool.iter().position(|c| *c == target));
        meta.spectating = match current {
            _ if pool.is_empty() => None,
            None => Some(pool[0]),
            Some(at) if pressed & buttons::ATTACK != 0 => Some(pool[(at + 1) % pool.len()]),
            Some(at) if pressed & buttons::ADS != 0 => {
                Some(pool[(at + pool.len() - 1) % pool.len()])
            }
            Some(at) => Some(pool[at]),
        };
    }
}

pub(crate) fn advance(world: &mut FrameWorld, tick: Tick, cmds: &[(u32, u32)]) {
    if !world.publishes_snapshot() {
        return;
    }
    advance_spectating(world, cmds);
    sync_dom(world, tick);
    match world.bootstrap_ref().kind {
        kind if kind.is_bomb_mode() => advance_bombs(world, tick, cmds),
        GameModeKind::CaptureTheFlag => crate::flags::advance_ctf(world, tick),
        GameModeKind::Headquarters => crate::flags::advance_hq(world, tick),
        _ => {}
    }
}

/// The S&D and Sabotage bomb: dropped where its carrier dies, picked up by
/// touch, reset home when Sabotage leaves it lying for a minute.
fn advance_bomb_carry(world: &mut FrameWorld, tick: Tick, state: &mut ObjectiveMatch, now: u32) {
    let kind = world.bootstrap_ref().kind;
    let attackers = state.attackers;
    let Some(bomb) = state.portables.first_mut() else {
        return;
    };
    if bomb.hidden {
        return;
    }
    if let Some(id) = bomb.carrier {
        let keeps = alive(world, id)
            && (kind != GameModeKind::SearchAndDestroy || team_of(world, id) == attackers);
        let origin = world.player(id).map(|p| p.origin);
        match origin {
            Some(origin) if keeps => {
                bomb.view.origin = origin;
                return;
            }
            _ => {
                let at = origin.unwrap_or(bomb.view.origin);
                bomb.carrier = None;
                bomb.view.origin = drop_point(world, at);
                bomb.dropped_at_ms = Some(now);
                if kind == GameModeKind::Sabotage {
                    bomb.view.owner = Team::Free;
                }
                sound(world, tick, bomb.view.origin, "mp_war_objective_lost");
            }
        }
    }
    if kind == GameModeKind::Sabotage
        && bomb
            .dropped_at_ms
            .is_some_and(|at| now.saturating_sub(at) >= sab::BOMB_RESET_MS)
    {
        bomb.return_home();
        bomb.view.owner = Team::Free;
    }
    let taker = world.client_ids_sorted().into_iter().find(|id| {
        alive(world, *id)
            && (kind != GameModeKind::SearchAndDestroy || team_of(world, *id) == attackers)
            && world.player(*id).is_some_and(|p| bomb.touched_by(p.origin))
    });
    if let Some(id) = taker {
        bomb.carrier = Some(id);
        bomb.dropped_at_ms = None;
        bomb.view.owner = team_of(world, id);
        let origin = bomb.view.origin;
        crate::score::broadcast_card(world, id, "callout_bombtaken");
        sound(world, tick, origin, "mp_suitcase_pickup");
    }
}

fn reset_round(world: &mut FrameWorld, state: &mut ObjectiveMatch, kind: GameModeKind) {
    if switches_sides_after(kind, state.round) {
        state.attackers = state.defenders();
    }
    state.round += 1;
    state.round_end_at_ms = None;
    state.ended_at_ms = None;
    state.end_reason = EndReason::None;
    state.winner = None;
    state.round_remaining_ms = round_time_limit_ms(kind);
    state.restoring.clear();
    let defenders = state.defenders();
    for site in &mut state.bombs {
        if let Some(id) = site.user.take() {
            unlink_user(world, id);
        }
        site.planted_at_ms = None;
        site.planter = None;
        site.destroyed = false;
        site.user = None;
        site.return_weapon = None;
        site.hold = UseHoldLoopState::begin();
        if kind != GameModeKind::Sabotage {
            site.view.owner = defenders;
        }
        site.view.progress = 0.0;
        site.view.users.clear();
        site.view.capturing = Team::Free;
    }
    let attackers = state.attackers;
    for bomb in &mut state.portables {
        bomb.return_home();
        bomb.hidden = false;
        bomb.view.owner = if kind == GameModeKind::SearchAndDestroy {
            attackers
        } else {
            Team::Free
        };
    }
    world.set_use_start_spawns(true);
    for id in world.client_ids_sorted() {
        if world.client_meta(id).is_some_and(|m| m.loadout.is_some()) {
            world.client_meta_mut(id).lifecycle = ClientLifecycle::SpawnPending;
        }
    }
    world.set_phase(MatchPhase::Playing);
}

fn advance_bombs(world: &mut FrameWorld, tick: Tick, cmds: &[(u32, u32)]) {
    let kind = world.bootstrap_ref().kind;
    let now = tick.0.saturating_mul(crate::MATCH_TICK_MS);
    let mut state = std::mem::take(&mut world.objectives);
    state.restoring.retain(|(id, restore, temporary)| {
        let done = world
            .player(*id)
            .is_none_or(|p| p.weapon == *restore || p.health <= 0);
        if done && let Some(p) = world.player_mut(*id) {
            for slot in 0..p.weapons.len() {
                if p.weapons[slot] == *temporary as i32 {
                    p.weapons[slot] = 0;
                    p.weapon_data[slot * 5..slot * 5 + 5].fill(0);
                }
            }
        }
        !done
    });
    if state.match_over {
        world.objectives = state;
        return;
    }
    if let Some(end) = state.round_end_at_ms {
        if now >= end {
            reset_round(world, &mut state, kind);
        }
        world.objectives = state;
        return;
    }
    if world.phase() != MatchPhase::Playing {
        world.objectives = state;
        return;
    }
    world.set_use_start_spawns(false);
    let carried_bomb = kind != GameModeKind::Demolition;
    if carried_bomb {
        advance_bomb_carry(world, tick, &mut state, now);
    }
    let (plant_ms, defuse_ms, fuse_ms) = match kind {
        GameModeKind::SearchAndDestroy => (sd::PLANT_MS, sd::DEFUSE_MS, sd::BOMB_FUSE_MS),
        GameModeKind::Sabotage => (sab::PLANT_MS, sab::DEFUSE_MS, sab::BOMB_FUSE_MS),
        _ => (dd::PLANT_MS, dd::DEFUSE_MS, dd::BOMB_FUSE_MS),
    };
    let paused = state.bombs.iter().any(|s| s.planted_at_ms.is_some());
    // S&D and Sabotage have one bomb: once it is down, no other site takes it.
    let bomb_down = carried_bomb && paused;
    let bomb_carrier = state.portables.first().and_then(|b| b.carrier);
    let mut busy = Vec::new();
    let mut exploded = state.bombs.iter().filter(|s| s.destroyed).count();
    let mut decided: Option<Option<Team>> = None;
    let mut reason = EndReason::None;
    let mut defused_by: Option<(ClientId, Team)> = None;
    for site in &mut state.bombs {
        site.view.users.clear();
        if site.destroyed {
            continue;
        }
        let site_defenders = site.view.owner;
        let site_attackers = other_team(site_defenders);

        if site
            .planted_at_ms
            .is_some_and(|at| now.saturating_sub(at) >= fuse_ms)
        {
            if let (Some(id), Some(restore)) = (site.user, site.return_weapon.take()) {
                state.restoring.push((id, restore, state.use_weapons[1]));
            }
            if let Some(id) = site.user.take() {
                unlink_user(world, id);
            }
            site.planted_at_ms = None;
            site.destroyed = true;
            site.user = None;
            site.view.progress = 0.0;
            sound(world, tick, site.bomb_origin, dd::EXPLODE_SOUND_ALIAS);
            exploded += 1;
            if kind == GameModeKind::Demolition && exploded < 2 {
                for id in world.client_ids_sorted() {
                    world.push_hud_splash(id, "time_added", 0, 0);
                }
                if let Some(planter) = site.planter {
                    crate::score::broadcast_card(world, planter, "callout_time_added");
                }
            }
            if let Some(attacker) = site.planter {
                let attacker_life = world
                    .client_meta(attacker)
                    .map(|m| m.life_sequence)
                    .unwrap_or_default();
                let owner =
                    crate::ScriptModelId::from_authored_source_ordinal(site.view.model_source);
                let explosion = crate::world_objects::DestructibleExplodeEvent {
                    owner,
                    origin: site.bomb_origin,
                    attacker,
                    attacker_life,
                    source: crate::DamageSource::Radius(owner),
                    explode_range_mp: dd::EXPLODE_RADIUS as u32,
                    explode_damage: (dd::EXPLODE_OUTER as u32, dd::EXPLODE_INNER as u32),
                };
                crate::damage::apply_explosion_blast(
                    world,
                    tick,
                    &crate::damage::ExplosionBlast::from_destructible(&explosion),
                );
                crate::damage::apply_explode_glass_blast(world, tick, &explosion);
            }
            let index = world
                .effect_name_index(dd::PLANTED_BOMB_EXPLODE_FX_PATH.expect("pinned DD effect"));
            let mut origin = site.bomb_origin;
            origin[2] += dd::EXPLODE_FX_Z;
            world.push_entity_event(
                tick,
                crate::EventAudience::All,
                entity_iw4::EntityEventKind::PLAY_FX,
                crate::EntityEventPayload {
                    number: 2046,
                    event_parm: i32::from(index),
                    origin,
                    direction: [0.0, 0.0, 1.0],
                    ..Default::default()
                },
            );
            match kind {
                GameModeKind::Demolition => {
                    state.round_remaining_ms =
                        state.round_remaining_ms.saturating_add(dd::ADD_TIME_MS);
                }
                _ => {
                    if let Some(planter) = site.planter {
                        world.give_player_objective_score(planter, 100);
                    }
                    decided = Some(Some(site_attackers));
                    reason = EndReason::TargetDestroyed;
                }
            }
            continue;
        }
        if let Some(at) = site.planted_at_ms {
            let elapsed = now.saturating_sub(at);
            let remaining = fuse_ms.saturating_sub(elapsed);
            let interval = if remaining > 10_000 {
                1000
            } else if remaining > 5_000 {
                500
            } else {
                250
            };
            if elapsed % interval == 0 {
                sound(world, tick, site.bomb_origin, dd::SUITCASE_TIMER_ALIAS);
            }
        }
        let planted = site.planted_at_ms.is_some();
        if !planted && bomb_down {
            site.view.capturing = Team::Free;
            site.view.progress = 0.0;
            continue;
        }
        let allowed = if planted {
            site_defenders
        } else {
            site_attackers
        };
        let eligible: Vec<ClientId> = world
            .client_ids_sorted()
            .into_iter()
            .filter(|id| {
                world.client_meta(*id).is_some_and(|m| {
                    m.lifecycle == ClientLifecycle::Alive && m.client_state_team == allowed as i32
                }) && world
                    .player(*id)
                    .is_some_and(|p| p.health > 0 && touching(p.origin, site))
                    && (planted || !carried_bomb || bomb_carrier == Some(*id))
            })
            .collect();
        site.view.users = eligible.clone();
        let pressed = |id: ClientId| {
            cmds.iter()
                .find(|(c, _)| *c == id.0)
                .map(|(_, b)| *b)
                .unwrap_or(0)
        };
        if site
            .user
            .is_some_and(|id| !eligible.contains(&id) || pressed(id) & buttons::USE == 0)
        {
            if let Some(id) = site.user {
                diag::info!(
                    Sim,
                    "bomb site {}: client {} stopped using it ({}, progress {} ms)",
                    site.view.label,
                    id.0,
                    if eligible.contains(&id) { "use released" } else { "left the site or no longer eligible" },
                    site.hold.cur_progress
                );
            }
            if let (Some(id), Some(restore)) = (site.user, site.return_weapon.take()) {
                state
                    .restoring
                    .push((id, restore, state.use_weapons[usize::from(planted)]));
            }
            if let Some(id) = site.user.take() {
                unlink_user(world, id);
            }
            site.user = None;
            site.hold = UseHoldLoopState::begin();
        }
        if site.user.is_none() {
            site.user = eligible.iter().copied().find(|id| {
                pressed(*id) & buttons::USE != 0
                    && !busy.contains(id)
                    && !state.restoring.iter().any(|(c, _, _)| c == id)
            });
            if let Some(id) = site.user {
                let temporary = state.use_weapons[usize::from(planted)];
                let p = world.player_mut(id).expect("eligible user");
                let restore = p.weapon;
                crate::world::inventory_add_weapon(p, temporary, false);
                if p.weapons.contains(&(temporary as i32)) {
                    site.return_weapon = Some(restore);
                    let origin = p.origin;
                    use_weapon_ammo(world, id, temporary, 0);
                    if planted {
                        sound(world, tick, origin, "mp_bomb_defuse");
                    }
                } else {
                    site.user = None;
                }
            }
        }
        if let Some(id) = site.user {
            link_user(world, id);
            busy.push(id);
            let weapon_wait_max_ms = gamemode_iw4::use_hold::use_hold_weapon_wait_ms(
                site.return_weapon
                    .and_then(|w| world.combat_facts_for(w))
                    .map_or(0, |f| f.drop_time_ms),
                world
                    .combat_facts_for(state.use_weapons[usize::from(planted)])
                    .map_or(0, |f| f.raise_time_ms),
            );
            let holding_use_weapon = world
                .player(id)
                .is_some_and(|p| p.weapon == state.use_weapons[usize::from(planted)]);
            // Some held weapons never lower for the briefcase; rather than
            // cancel forever, the use goes on without it once the wait is up.
            let weapon_stuck = site.hold.timed_out_ms >= weapon_wait_max_ms;
            if weapon_stuck && site.hold.wait_for_weapon {
                diag::info!(
                    Sim,
                    "bomb site {}: client {} weapon {:?} did not lower for the use weapon in {} ms; using without it",
                    site.view.label,
                    id.0,
                    site.return_weapon,
                    weapon_wait_max_ms
                );
            }
            let input = UseHoldLoopInput {
                alive: true,
                touching: true,
                use_pressed: true,
                throwing_grenade: world.use_throwing_grenade(id),
                melee_pressed: pressed(id) & buttons::MELEE_CHARGE != 0,
                weapon_ready: holding_use_weapon || weapon_stuck,
                use_time: if planted { defuse_ms } else { plant_ms } as i32,
                objective_scaler: world.use_objective_scaler(id),
                weapon_wait_max_ms: weapon_wait_max_ms + 50,
            };
            match gamemode_iw4::use_hold_loop_tick(site.hold, &input) {
                UseHoldLoopTick::Continue(hold) => site.hold = hold,
                UseHoldLoopTick::Cancelled => {
                    diag::info!(
                        Sim,
                        "bomb site {}: client {} use cancelled (grenade {}, melee {}, waiting for weapon {}, progress {} ms)",
                        site.view.label,
                        id.0,
                        input.throwing_grenade,
                        input.melee_pressed,
                        site.hold.wait_for_weapon,
                        site.hold.cur_progress
                    );
                    if site.hold.wait_for_weapon && input.use_pressed {
                        diag::info!(
                            Sim,
                            "bomb site {}: client {} gave up waiting for the use weapon after {} ms (held {:?}, wait {} ms)",
                            site.view.label,
                            id.0,
                            site.hold.timed_out_ms,
                            site.return_weapon,
                            input.weapon_wait_max_ms
                        );
                    }
                    if let Some(restore) = site.return_weapon.take() {
                        state.restoring.push((
                            id,
                            restore,
                            state.use_weapons[usize::from(planted)],
                        ));
                    }
                    unlink_user(world, id);
                    site.user = None;
                    site.hold = UseHoldLoopState::begin();
                }
                UseHoldLoopTick::Completed(_) => {
                    use_weapon_ammo(world, id, state.use_weapons[usize::from(planted)], 1);
                    if planted {
                        site.planted_at_ms = None;
                        let ninja = state.last_plant.is_some_and(|(owner, at)| {
                            at + 4000 + defuse_ms > now
                                && world
                                    .client_meta(owner)
                                    .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
                        });
                        crate::score::broadcast_card(world, id, "callout_bombdefused");
                        let key = if ninja { "ninja_defuse" } else { "defuse" };
                        world.push_hud_splash(id, key, 0, 100);
                        defused_by = Some((id, site_defenders));
                    } else {
                        state.last_plant = Some((id, now));
                        crate::score::broadcast_card(world, id, "callout_bombplanted");
                        world.push_hud_splash(id, "plant", 0, 100);
                        site.planted_at_ms = Some(now);
                        site.planter = Some(id);
                        let p = world.player(id).expect("eligible player").origin;
                        let mut start = p;
                        start[2] += 20.0;
                        let mut end = p;
                        end[2] -= 2000.0;
                        let trace = world.trace_world(start, end, [0.0; 3], [0.0; 3], 0x11);
                        site.bomb_origin = std::array::from_fn(|i| {
                            start[i] + (end[i] - start[i]) * trace.fraction
                        });

                        let yaw = world.combat_rng_mut().next_u32() as f64
                            / (u32::MAX as f64 + 1.0)
                            * std::f64::consts::TAU;
                        let forward = [yaw.cos() as f32, yaw.sin() as f32, 0.0];
                        let dot: f32 = (0..3).map(|i| forward[i] * trace.normal[i]).sum();
                        let tangent: [f32; 3] =
                            std::array::from_fn(|i| forward[i] - trace.normal[i] * dot);
                        site.bomb_angles = [
                            -tangent[2].atan2(tangent[0].hypot(tangent[1])).to_degrees(),
                            tangent[1].atan2(tangent[0]).to_degrees(),
                            0.0,
                        ];
                        sound(world, tick, p, "mp_bomb_plant");
                        if let Some(bomb) = state.portables.first_mut() {
                            bomb.carrier = None;
                            bomb.hidden = true;
                            bomb.view.origin = site.bomb_origin;
                        }
                    }
                    world.give_player_objective_score(id, 100);
                    if let Some(restore) = site.return_weapon.take() {
                        state.restoring.push((
                            id,
                            restore,
                            state.use_weapons[usize::from(planted)],
                        ));
                    }
                    unlink_user(world, id);
                    site.user = None;
                    site.hold = UseHoldLoopState::begin();
                }
            }
        }
        site.view.progress =
            site.hold.cur_progress as f32 / if planted { defuse_ms } else { plant_ms } as f32;
        site.view.capturing = if site.user.is_some() {
            allowed
        } else {
            Team::Free
        };
    }
    if let Some((defuser, team)) = defused_by {
        match kind {
            GameModeKind::SearchAndDestroy => {
                decided = Some(Some(team));
                reason = EndReason::BombDefused;
            }
            GameModeKind::Sabotage if state.overtime_since_ms.is_some() => {
                decided = Some(Some(team));
                reason = EndReason::BombDefused;
            }
            // `sab.gsc onUse`: the defuser takes the bomb and play goes on.
            GameModeKind::Sabotage => {
                if let Some(bomb) = state.portables.first_mut() {
                    bomb.hidden = false;
                    bomb.carrier = Some(defuser);
                    bomb.dropped_at_ms = None;
                    bomb.view.owner = team;
                }
            }
            _ => {}
        }
    }
    let paused = state.bombs.iter().any(|s| s.planted_at_ms.is_some());
    if !paused {
        let before = state.round_remaining_ms;
        state.round_remaining_ms = before.saturating_sub(crate::MATCH_TICK_MS);
        if before / 1000 != state.round_remaining_ms / 1000 {
            evaluate_round_clock(world, tick, state.round_remaining_ms);
        }
    }
    let defenders = state.defenders();
    let presence = team_presence(world);
    let wiped = |team: Team| {
        let (members, standing) = presence[team as usize];
        members > 0 && standing == 0
    };
    let winner: Option<Option<Team>> = if decided.is_some() {
        decided
    } else {
        match kind {
            GameModeKind::Demolition => {
                if !state.bombs.is_empty() && state.bombs.iter().all(|s| s.destroyed) {
                    reason = EndReason::TargetDestroyed;
                    Some(Some(state.attackers))
                } else if state.round_remaining_ms == 0 && !paused {
                    reason = EndReason::TimeLimit;
                    Some(Some(defenders))
                } else {
                    None
                }
            }
            // `sd.gsc onDeadEvent` and `onTimeLimit`.
            GameModeKind::SearchAndDestroy => {
                if wiped(defenders) {
                    reason = EndReason::eliminated(defenders);
                    Some(Some(state.attackers))
                } else if wiped(state.attackers) && !paused {
                    reason = EndReason::eliminated(state.attackers);
                    Some(Some(defenders))
                } else if state.round_remaining_ms == 0 && !paused {
                    reason = EndReason::TimeLimit;
                    Some(Some(defenders))
                } else {
                    None
                }
            }
            // `sab.gsc onTimeLimit`: a level score goes to overtime, where a
            // team with nobody left loses.
            _ => {
                if state.round_remaining_ms == 0 && !paused && state.overtime_since_ms.is_none() {
                    state.overtime_since_ms = Some(now);
                    state.round_remaining_ms = SAB_OVERTIME_MS;
                    for id in world.client_ids_sorted() {
                        world.push_hud_splash(id, "overtime", 0, 0);
                    }
                    None
                } else if state.overtime_since_ms.is_some() {
                    let grace = state
                        .overtime_since_ms
                        .is_some_and(|at| now.saturating_sub(at) < sab::OVERTIME_SPAWN_GRACE_MS);
                    state.no_respawn = !grace;
                    match (grace, wiped(Team::Axis), wiped(Team::Allies)) {
                        (false, true, true) => Some(None),
                        (false, true, false) => {
                            reason = EndReason::AxisEliminated;
                            Some(Some(Team::Allies))
                        }
                        (false, false, true) => {
                            reason = EndReason::AlliesEliminated;
                            Some(Some(Team::Axis))
                        }
                        _ if state.round_remaining_ms == 0 && !paused => {
                            reason = EndReason::TimeLimit;
                            Some(None)
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            }
        }
    };
    if let Some(winner) = winner {
        for site in &mut state.bombs {
            let user = site.user.take();
            let restore = site.return_weapon.take();
            if let Some(id) = user {
                unlink_user(world, id);
                if let Some(restore) = restore {
                    state.restoring.push((
                        id,
                        restore,
                        state.use_weapons[usize::from(site.planted_at_ms.is_some())],
                    ));
                }
            } else if let Some(restore) = restore {
                site.return_weapon = Some(restore);
            }
            site.user = None;
            site.view.users.clear();
            site.view.progress = 0.0;
            site.view.capturing = Team::Free;
        }
        if let Some(winner) = winner {
            state.scores[winner as usize] += 1;
        }
        state.winner = winner;
        state.ended_at_ms = Some(now);
        state.end_reason = reason;
        state.match_over = match (kind, winner) {
            (GameModeKind::Demolition, Some(w)) => {
                state.scores[w as usize] >= dd::WIN_LIMIT as i32 || state.round >= dd::ROUND_LIMIT
            }
            (GameModeKind::SearchAndDestroy, Some(w)) => {
                state.scores[w as usize] >= sd::WIN_LIMIT as i32
            }
            _ => true,
        };
        let end_delay = match kind {
            GameModeKind::SearchAndDestroy => {
                sd::ROUND_END_MS
                    + if switches_sides_after(kind, state.round) {
                        dd::SWITCH_SIDES_MS
                    } else {
                        0
                    }
            }
            _ => dd::ROUND_END_MS + dd::SWITCH_SIDES_MS,
        };
        state.round_end_at_ms = Some(now.saturating_add(end_delay));
        world.set_phase(MatchPhase::Intermission);
        if !state.match_over {
            world.set_pending_round_win(winner);
            if switches_sides_after(kind, state.round) {
                world.set_pending_round_switch(gamemode_iw4::round_switch_is_halftime(
                    state.round,
                    if kind == GameModeKind::Demolition {
                        dd::ROUND_LIMIT
                    } else {
                        0
                    },
                    if kind == GameModeKind::Demolition {
                        dd::WIN_LIMIT
                    } else {
                        sd::WIN_LIMIT
                    },
                ));
            }
        } else {
            let allies = state.scores[Team::Allies as usize];
            let axis = state.scores[Team::Axis as usize];
            world.set_pending_team_game_win(match allies.cmp(&axis) {
                core::cmp::Ordering::Greater => Some(Team::Allies),
                core::cmp::Ordering::Less => Some(Team::Axis),
                core::cmp::Ordering::Equal => None,
            });
            world.push_event(
                tick,
                crate::EventAudience::All,
                crate::SimEvent::MatchEnded {
                    reason: if state.round_remaining_ms == 0 {
                        crate::MatchEndReason::TimeLimit
                    } else {
                        crate::MatchEndReason::ScoreLimit
                    },
                },
            );
        }
    }
    world.objectives = state;
}

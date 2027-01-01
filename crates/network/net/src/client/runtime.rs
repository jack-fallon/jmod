use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use bevy::prelude::*;
use frame::{HasWorld, MatchTornDown};
use playerstate_iw4::UserCmd;

use crate::ServerTime;
use crate::authority::inbox::{
    AUTHORITY_MS, ClientActionInbox, ClientCommandInbox, MAX_REDUNDANT_CMDS,
};
use crate::authority::runtime::{AuthorityInputGate, AuthorityWorld, ClientShotSamples};
use crate::client::cg_frame::{CgFrameClock, CgameActive, CgameJoinCensus};
use crate::client::cls_frame::ClsRealtime;
use crate::client::entities::CEntityBirthCensus;
use crate::client::input::{
    ClientActionInput, LookState, accumulate_look, build_usercmd, com_frame_time_msec,
    key_frame_msec, remote_control_axes,
};
use crate::client::predict::{ClientPrediction, CmdSeq};
use crate::client::presented::{
    LocalPresentClient, PresentLocalCensus, PresentedSnapshot, interpolate_player_state,
};
use crate::client::projectiles::merge_presented_projectiles;
use crate::client::proxy::{ProxySample, RemoteProxy};
use crate::role::RuntimeRole;
use crate::schedule::ClientSet;
use crate::transport::loopback_live::{ListenLoopback, ReceivedTick};
use sim::Snapshot;

#[derive(Resource)]
pub struct ClientPredictionState(pub ClientPrediction);

#[derive(Resource, Default)]
pub struct PendingPresentedEntityEvents {
    pub live: Vec<sim::EntityEventRecord>,

    pub archived: Vec<sim::EntityEventRecord>,

    pub in_killcam: bool,
}

#[derive(Resource, Default)]
pub struct PendingPelletFx(pub Vec<sim::PelletFxRecord>);

fn collect_received_entity_events(
    last_tick: Option<sim::Tick>,
    local: sim::ClientId,
    snapshot: &mut Snapshot,
    pending: &mut PendingPresentedEntityEvents,
) -> bool {
    if crate::classify_snapshot(last_tick, snapshot.tick) != crate::SnapshotOrder::New {
        return false;
    }
    pending.in_killcam = snapshot
        .meta
        .for_client(local)
        .is_some_and(|m| m.killcam_hud.is_some());
    if pending.in_killcam {
        pending.archived.append(&mut snapshot.meta.entity_events);
    } else {
        pending.live.append(&mut snapshot.meta.entity_events);
    }
    true
}

impl Default for ClientPredictionState {
    fn default() -> Self {
        Self(ClientPrediction::new(sim::ClientId(0)))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockTick {
    pub released: u32,

    pub dropped: u32,
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct ClientClock {
    pub accumulator_ms: f32,

    pub dropped_slots: u32,
}

impl ClientClock {
    pub fn tick(&mut self, delta_ms: f32) -> ClockTick {
        let before = self.accumulator_ms;
        self.accumulator_ms += delta_ms;
        if self.accumulator_ms < AUTHORITY_MS as f32 {
            return ClockTick {
                released: 0,
                dropped: 0,
            };
        }
        let slots = (self.accumulator_ms / AUTHORITY_MS as f32).floor() as u32;
        let dropped = slots.saturating_sub(1);
        self.dropped_slots = self.dropped_slots.wrapping_add(dropped);
        self.accumulator_ms %= AUTHORITY_MS as f32;

        if self.accumulator_ms >= AUTHORITY_MS as f32 - 0.0005 {
            self.accumulator_ms = 0.0;
        }
        debug_assert!(
            self.accumulator_ms >= 0.0 && self.accumulator_ms < AUTHORITY_MS as f32,
            "clock debt after tick: before={before} dt={delta_ms} after={}",
            self.accumulator_ms
        );
        ClockTick {
            released: 1,
            dropped,
        }
    }

    pub fn debt_ms(&self) -> f32 {
        self.accumulator_ms
    }
}

#[derive(Resource, Default)]
pub struct ReceivedTicks(pub VecDeque<ReceivedTick>);

#[derive(Resource, Default, Debug)]
pub struct LastAdoptedSnapshot {
    pub snap: Option<Arc<Snapshot>>,
    pub next_snap: Option<Arc<Snapshot>>,

    pub applied_this_frame: bool,
}

impl LastAdoptedSnapshot {
    pub fn next(&self) -> Option<&Snapshot> {
        self.next_snap.as_deref()
    }

    pub fn sound_alias_name(&self, index: u8) -> Option<&str> {
        for snap in [self.next_snap.as_ref(), self.snap.as_ref()]
            .into_iter()
            .flatten()
        {
            if let Some((_, name)) = snap.meta.sound_aliases.iter().find(|(i, _)| *i == index) {
                return Some(name.as_str());
            }
        }
        None
    }

    pub fn effect_name(&self, index: u8) -> Option<&str> {
        self.next().and_then(|snap| {
            snap.meta
                .effect_names
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, name)| name.as_str())
        })
    }
}

#[derive(Resource, Default, Debug, Clone)]
pub struct PendingClientSends {
    cmds: VecDeque<(CmdSeq, UserCmd, sim::ShotSampleProvenance)>,

    evicted_unacked: u32,
}

impl PendingClientSends {
    pub fn len(&self) -> usize {
        self.cmds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    pub fn push(&mut self, seq: CmdSeq, cmd: UserCmd, sample: sim::ShotSampleProvenance) {
        if self.cmds.len() >= MAX_REDUNDANT_CMDS {
            self.evicted_unacked = self.evicted_unacked.saturating_add(1);
            return;
        }
        self.cmds.push_back((seq, cmd, sample));
    }

    pub fn evicted_unacked(&self) -> u32 {
        self.evicted_unacked
    }

    pub fn clear_acknowledged(&mut self, acked: CmdSeq) {
        while self
            .cmds
            .front()
            .is_some_and(|(seq, _, _)| seq.0 <= acked.0)
        {
            self.cmds.pop_front();
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &(CmdSeq, UserCmd, sim::ShotSampleProvenance)> {
        self.cmds.iter()
    }

    pub fn oldest_seq(&self) -> Option<CmdSeq> {
        self.cmds.front().map(|(seq, _, _)| *seq)
    }

    pub fn newest_seq(&self) -> Option<CmdSeq> {
        self.cmds.back().map(|(seq, _, _)| *seq)
    }
}

#[derive(Resource, Default)]
pub struct ClientCmdTemplate {
    pub cmd: UserCmd,
    pub ready: bool,
}

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CgWeaponSelect {
    pub index: u32,

    pub time: i32,

    pub life_sequence: u32,

    pub held_index: u32,

    pub last_primary: u32,
    pub mapped_index: u32,
}

pub fn cg_follow_held_weapon_select(
    select: &mut CgWeaponSelect,
    ps_weapon: u32,
    life_sequence: u32,
    cg_time: i32,
) {
    if ps_weapon == 0 {
        return;
    }
    if select.index == 0
        || select.life_sequence != life_sequence
        || (select.index == select.held_index && ps_weapon != select.held_index)
    {
        select.index = ps_weapon;
        select.mapped_index = ps_weapon;
        select.last_primary = 0;
        select.life_sequence = life_sequence;
        select.time = cg_time;
    }
    select.held_index = ps_weapon;
}

/// Whether `weapon` is a Zombies claymore with none left to set down.
fn spent_claymore(world: &sim::SimWorld, ps: &playerstate_iw4::PlayerState, weapon: u32) -> bool {
    let name = world.weapon_script_name(weapon);
    if !sim::is_mine(name) || name == "claymore_mp" {
        return false;
    }
    let Some(facts) = world.weapon_combat_row(weapon) else {
        return false;
    };
    let clip = weapon_iw4::bg_clip_table_key(facts.clip_index, weapon);
    let ammo = weapon_iw4::bg_ammo_table_key(facts.ammo_index, weapon);
    weapon_iw4::bg_get_clip_for_hand(&ps.ammoclip, clip, 0) <= 0
        && weapon_iw4::bg_get_ammo_not_in_clip(&ps.ammo, ammo) <= 0
}

pub fn cg_cycle_weapon_select(
    select: &mut CgWeaponSelect,
    input: &mut input_iw4::ClientInput,
    ps: &playerstate_iw4::PlayerState,
    world: &sim::SimWorld,
    time: i32,
    next: bool,
) {
    use input_iw4::weapon_select::{cycle_weapon, weapon_cycle_allowed};
    if !weapon_cycle_allowed(ps, time, select.time, 0, 0) {
        return;
    }

    if (0x10..0x13).contains(&ps.weaponstate_primary) {
        if input.equipment_latch.raised {
            input.equipment_latch.put_away = true;
            return;
        }
        let offhand = ps.off_hand_index.max(0) as u32;
        let cancelable = world
            .weapon_combat_row(offhand)
            .unwrap_or_else(weapon_iw4::WeaponCombatFacts::none)
            .offhand_hold_is_cancelable_at_0x681
            // A game whose defs lack the flag (it once crashed the switch):
            // not cancelable.
            .unwrap_or(false);
        if cancelable {
            input.offhand_hold_cancel = true;
            return;
        }
    }
    select.time = time;
    if world.weapon_combat_len() < 2 {
        return;
    }
    let facts = |weapon| {
        world
            .weapon_combat_row(weapon)
            .expect("owned weapon must have a captured catalog row")
    };
    let Some(target) = cycle_weapon(
        &ps.weapons,
        select.index,
        select.mapped_index,
        select.last_primary,
        next,
        |weapon| facts(weapon).inventory_type,
    ) else {
        return;
    };
    let target_facts = facts(target);
    let requires_ammo = target_facts
        .select_requires_ammo_at_0x667
        // A game whose defs lack the flag selects the gun even when empty
        // (a COD4/WaW gun without it crashed the weapon switch).
        .unwrap_or(false);
    if requires_ammo {
        let ammo_key = weapon_iw4::bg_ammo_table_key(target_facts.ammo_index, target);
        let clip_key = weapon_iw4::bg_clip_table_key(target_facts.clip_index, target);
        if weapon_iw4::bg_get_ammo_player_both_clips(ps, target, ammo_key, clip_key) == 0 {
            return;
        }
    }
    if select.index != target {
        if select.index != 0 && facts(select.index).inventory_type == 0 {
            select.last_primary = select.index;
        }
        select.index = target;
        select.mapped_index = target;
        input_iw4::cl_set_ads(input, false);
    }
}

#[derive(Resource, Default, Debug, Clone)]
pub struct ClientPhaseTrace(pub Vec<&'static str>);

fn push_phase(trace: Option<ResMut<ClientPhaseTrace>>, name: &'static str) {
    if let Some(mut t) = trace {
        t.0.push(name);
    }
}

pub fn listen_prediction_needs_content(pred: &ClientPrediction, authority: &sim::SimWorld) -> bool {
    if !authority.has_world_clip() {
        return false;
    }
    if !pred.is_armed() || !pred.world().has_world_clip() {
        return true;
    }
    if pred.world().content_digest() != authority.content_digest() {
        return true;
    }
    authority.pen_table_loaded() && !pred.world().pen_table_loaded()
}

pub fn arm_listen_prediction(
    role: Res<RuntimeRole>,
    authority: Option<Res<AuthorityWorld>>,
    mut prediction: ResMut<ClientPredictionState>,
) {
    if !matches!(*role, RuntimeRole::Listen | RuntimeRole::Client) {
        return;
    }
    let Some(authority) = authority else {
        return;
    };
    if !listen_prediction_needs_content(&prediction.0, &authority.0) {
        return;
    }
    prediction.0.arm_from_content(&authority.0);
}

pub fn advance_cls_realtime(mut cls: ResMut<ClsRealtime>, time: Res<Time>) {
    cls.advance_listen(time.delta_secs());
}

pub fn advance_cg_frame_clock(
    mut clock: ResMut<CgFrameClock>,
    mut prediction: ResMut<ClientPredictionState>,
    mut join: ResMut<CgameJoinCensus>,
    time: Res<Time>,
    cgame_active: Res<CgameActive>,
    authority: Option<Res<crate::AuthorityClock>>,
    role: Res<RuntimeRole>,
    fixed: Res<Time<Fixed>>,
    adopted: Option<Res<LastAdoptedSnapshot>>,
) {
    let was_started = clock.started();
    let adopted_tick = adopted.as_ref().and_then(|a| a.next().map(|s| s.tick));

    let local_authority = authority.as_ref().filter(|_| role.runs_authority());
    let server_time = local_authority
        .map(|clock| ServerTime::from_ms(clock.time_ms))
        .or_else(|| adopted_tick.map(ServerTime::from_tick));
    if *role == RuntimeRole::Listen && cgame_active.0 && was_started {
        let server = authority.as_ref().expect("listen authority clock").time_ms;
        let over = fixed.overstep();
        clock.assign_server_time(server.wrapping_add(over.as_millis() as i32));
        clock.set_frac_ms(f32::from(over.subsec_micros().wrapping_rem(1_000) as u16) / 1_000.0);
    } else if *role == RuntimeRole::Client {
        clock.advance_remote(time.delta_secs(), cgame_active.0, server_time);
    } else {
        clock.advance_listen(time.delta_secs(), cgame_active.0, server_time);
    }
    if clock.started() && !was_started {
        join.latch(
            server_time.map(ServerTime::ms).unwrap_or(0),
            local_authority
                .map(|c| c.tick)
                .or_else(|| adopted_tick.map(|t| t.0))
                .unwrap_or(0),
            (time.elapsed_secs() * 1000.0) as i32,
        );
    }
    prediction.0.predicted_error_mut().sync_frame(&clock);
}

#[derive(Default)]
pub struct JoinLinkWatch {
    first_offer: Option<std::time::Instant>,
    last_line: Option<std::time::Instant>,
    offers: u32,
    connected: bool,
}

const JOIN_WAIT_LINE_SECS: f32 = 2.0;

pub fn receive_ticks(
    mut link: Option<ResMut<crate::transport::udp_session::UdpClientLink>>,
    loopback: Option<ResMut<ListenLoopback>>,
    mut received: ResMut<ReceivedTicks>,
    mut local: ResMut<LocalPresentClient>,
    mut prediction: ResMut<ClientPredictionState>,
    trace: Option<ResMut<ClientPhaseTrace>>,
    descriptor: Option<Res<crate::MatchDescriptor>>,
    mut watch: Local<JoinLinkWatch>,
    mut reliable: ReliableInbound,
) {
    push_phase(trace, "Receive");
    if let Some(link) = link.as_mut() {
        if descriptor.is_some() {
            if let Err(e) = link.ensure_connected() {
                diag::warn!(Net, "udp connect: {e}");
            } else if link.should_offer_connect() {
                watch.offers += 1;
                watch
                    .first_offer
                    .get_or_insert_with(std::time::Instant::now);
            }
        }
        match link.recv_ticks() {
            Ok(ticks) => {
                for tick in ticks {
                    received.0.push_back(tick);
                }
            }
            Err(e) => {
                if link.handshake_reject().is_some() {
                    diag::error!(Net, "udp recv: {e}");
                } else {
                    diag::warn!(Net, "udp recv: {e}");
                }
            }
        }
        for payload in link.take_controls() {
            reliable.apply(link.assigned_client.unwrap_or(local.0), &payload);
        }
        note_join_link(&mut watch, link);

        if let Some(id) = link.assigned_client {
            if local.0 != id {
                local.0 = id;
                prediction.0.set_local(id);
            }
        }
        return;
    }
    if let Some(mut loopback) = loopback {
        let mut drained = Vec::new();
        let outcome = loopback.recv_all(&mut drained);
        for tick in drained {
            received.0.push_back(tick);
        }
        if let Err(e) = outcome {
            diag::warn!(Net, "client_runtime: recv_all failed: {e}");
        }
    }
}

fn connect_wait_line_applies(should_offer: bool, rejected: bool, has_connection: bool) -> bool {
    should_offer && !rejected && !has_connection
}

fn note_join_link(watch: &mut JoinLinkWatch, link: &crate::transport::udp_session::UdpClientLink) {
    let waited = |watch: &JoinLinkWatch| {
        watch
            .first_offer
            .map(|start| start.elapsed().as_secs_f32())
            .unwrap_or(0.0)
    };
    if link.connection.is_some() {
        if !watch.connected {
            watch.connected = true;
            diag::info!(
                Net,
                "udp client accepted by {} as client {} after {:.1}s and {} Connect offer(s)",
                link.server,
                link.assigned_client.map(|c| c.0).unwrap_or(0),
                waited(watch),
                watch.offers
            );
        }
        return;
    }
    if !connect_wait_line_applies(
        link.should_offer_connect(),
        link.handshake_reject().is_some(),
        false,
    ) {
        return;
    }
    let now = std::time::Instant::now();
    if watch
        .last_line
        .is_some_and(|last| last.elapsed().as_secs_f32() < JOIN_WAIT_LINE_SECS)
    {
        return;
    }
    watch.last_line = Some(now);

    let ours = link.hello.content;
    diag::warn!(
        Net,
        "udp client waiting on {}: {} Connect offer(s) over {:.1}s, no Accept and no Reject — \
         protocol={} offering map={:016x} weapons={:016x} classes={:016x}",
        link.server,
        watch.offers,
        waited(watch),
        link.hello.protocol_version,
        ours.map,
        ours.weapons,
        ours.classes
    );
}

#[derive(Resource, Default)]
pub struct RemoteProxyState(pub RemoteProxy);

pub fn reconcile_prediction(
    mut received: ResMut<ReceivedTicks>,
    mut prediction: ResMut<ClientPredictionState>,
    local: Res<LocalPresentClient>,
    mut reliable: ReliableInbound,
    mut last_adopted: ResMut<LastAdoptedSnapshot>,
    mut proxy: ResMut<RemoteProxyState>,
    mut pending: ResMut<PendingClientSends>,
    mut entity_events: ResMut<PendingPresentedEntityEvents>,
    mut pellet_fx: ResMut<PendingPelletFx>,
    trace: Option<ResMut<ClientPhaseTrace>>,
) {
    push_phase(trace, "Reconcile");
    last_adopted.applied_this_frame = false;
    while let Some(mut tick) = received.0.pop_front() {
        if !collect_received_entity_events(
            last_adopted.next().map(|last| last.tick),
            local.0,
            &mut tick.snapshot,
            &mut entity_events,
        ) {
            continue;
        }
        pellet_fx.0.append(&mut tick.snapshot.meta.pellet_fx);
        reliable.apply(local.0, &tick.frame.reliable);
        let ack = tick.ack_for(local.0);
        if let Some(acked) = ack {
            pending.clear_acknowledged(acked);
        }
        last_adopted.applied_this_frame = true;
        if let Some(old_next) = last_adopted.next_snap.take() {
            last_adopted.snap = Some(old_next);
        }
        let snap = Arc::new(tick.snapshot);
        proxy.0.push_arc(Arc::clone(&snap));
        last_adopted.next_snap = Some(snap);
        let newest = !received.0.iter().any(|pending| {
            pending.snapshot.tick.0 > last_adopted.next().expect("next snapshot").tick.0
        });
        if newest {
            prediction
                .0
                .on_authority(last_adopted.next().expect("next_snap just stored"), ack);
        } else {
            prediction.0.retire_acks(ack);
        }
        for cmd in tick.frame.svc_sounds {
            reliable.svc.sound.write(crate::SvcLocalSound {
                stop: cmd.stop,
                index: cmd.index,
            });
        }
        for cmd in tick.frame.svc_card_slots {
            reliable.svc.card.write(crate::SvcCardSlotCmd {
                client: cmd.client,
                slot: cmd.slot,
            });
        }
        for cmd in tick.frame.svc_hud_splashes {
            reliable.svc.splash.write(cmd);
        }
        for cmd in tick.frame.svc_game_notifies {
            reliable.svc.notify.write(cmd);
        }
        for cmd in tick.frame.svc_open_menus {
            reliable.svc.menu.write(crate::SvcOpenMenuCmd {
                cs_index: cmd.cs_index,
            });
        }
        if let Some(cmd) = tick.frame.svc_scores {
            reliable.scores.parsed = crate::parse_scoreboard_cmd(&cmd);
            reliable.scores.cmd = Some(cmd);
        }
    }
}

#[derive(bevy::prelude::Message, Clone, Copy, Debug)]
pub struct ReliableControlEvent(pub sim::SimEvent);

#[derive(bevy::ecs::system::SystemParam)]
pub struct SvcFrameWriters<'w> {
    sound: MessageWriter<'w, crate::SvcLocalSound>,
    card: MessageWriter<'w, crate::SvcCardSlotCmd>,
    menu: MessageWriter<'w, crate::SvcOpenMenuCmd>,
    splash: MessageWriter<'w, crate::SvcHudSplash>,
    notify: MessageWriter<'w, crate::SvcGameNotify>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ReliableInbound<'w> {
    actions: ResMut<'w, ClientActionInbox>,
    ack: ResMut<'w, ClientReliableAck>,
    events: MessageWriter<'w, ReliableControlEvent>,
    svc: SvcFrameWriters<'w>,
    scores: ResMut<'w, crate::CgScores>,
    signon: ResMut<'w, crate::SignonState>,
    bridge: Option<Res<'w, crate::MasterBridge>>,
}

impl ReliableInbound<'_> {
    fn fail(&mut self, reason: &str) {
        self.actions.clear();
        if let Some(bridge) = &self.bridge {
            bridge.fail(reason);
        }
        self.signon.set_phase(crate::SignonPhase::Failed(
            crate::SignonFailReason::Transport {
                source: reason.to_owned(),
                stage: crate::FailStage::Transport,
                match_key: frame::MatchKey::NONE,
            },
        ));
    }

    fn apply(&mut self, local: sim::ClientId, payload: &crate::ReliablePayload) {
        if payload.dropped_oldest != 0 {
            self.fail("ReliableControlOverflow: outcome unknown");
            return;
        }
        if let Some(reason) = payload.rows.iter().find_map(|(_, row)| {
            if let crate::ReliableRow::Failure(reason) = row {
                Some(reason)
            } else {
                None
            }
        }) {
            self.fail(reason);
            return;
        }
        let mut rows: Vec<&(u16, crate::ReliableRow)> = payload.rows.iter().collect();
        rows.sort_by_key(|(seq, _)| seq.wrapping_sub(self.ack.0));
        for (seq, row) in rows {
            if !reliable_seq_after(*seq, self.ack.0) {
                continue;
            }
            match row {
                crate::ReliableRow::Failure(_) => unreachable!("terminal handled before sequence"),
                crate::ReliableRow::Sound(cmd) => {
                    self.svc.sound.write(crate::SvcLocalSound {
                        stop: cmd.stop,
                        index: cmd.index,
                    });
                }
                crate::ReliableRow::Card(cmd) => {
                    self.svc.card.write(crate::SvcCardSlotCmd {
                        client: cmd.client,
                        slot: cmd.slot,
                    });
                }
                crate::ReliableRow::Menu(cmd) => {
                    self.svc.menu.write(crate::SvcOpenMenuCmd {
                        cs_index: cmd.cs_index,
                    });
                }
                crate::ReliableRow::Splash(cmd) => {
                    self.svc.splash.write(cmd.clone());
                }
                crate::ReliableRow::Notify(cmd) => {
                    self.svc.notify.write(cmd.clone());
                }
                crate::ReliableRow::Scores(cmd) => {
                    self.scores.parsed = crate::parse_scoreboard_cmd(cmd);
                    self.scores.cmd = Some(cmd.clone());
                }
                crate::ReliableRow::ActionOutcome {
                    request_id,
                    verdict,
                } => {
                    match verdict {
                        crate::ActionVerdict::PayloadMismatch => {
                            self.fail("ActionPayloadMismatch: connection retired");
                            return;
                        }
                        crate::ActionVerdict::Expired => {
                            self.fail("ActionOutcomeUnknown: request expired");
                            return;
                        }
                        crate::ActionVerdict::Applied | crate::ActionVerdict::Refused => {}
                    }
                    self.actions.retire(local, *request_id);
                }
                crate::ReliableRow::Event(event) => {
                    self.events.write(ReliableControlEvent(*event));
                }
            }
            self.ack.0 = *seq;
        }
    }
}

fn reliable_seq_after(a: u16, b: u16) -> bool {
    a != b && a.wrapping_sub(b) < 0x8000
}

/// The look stick's turn for this frame: rates that build up to full
/// deflection, slower down the sight and scaled by the zoom, with aim assist
/// over visible enemies inside the held weapon's own aim assist ranges.
fn pad_look_with_assist(
    actions: &mut ClientActionInput,
    ps: &playerstate_iw4::PlayerState,
    look: &LookState,
    prediction: &ClientPredictionState,
    presented: &PresentedSnapshot,
    local: &LocalPresentClient,
    cls: &ClsRealtime,
) {
    use crate::client::pad_aim::{AimTarget, AimView, pad_look_frame};
    let world = prediction.0.world();
    let eye = [
        ps.origin[0],
        ps.origin[1],
        ps.origin[2] + ps.view_height_current,
    ];
    // The view the player sees, not the raw command angles: those drift
    // from it once the pitch clamp or a mantle has moved `delta_angles`,
    // and assist built on them chose and pulled toward the wrong spot.
    let angles = crate::client::pad_aim::view_angles(look.angles, ps.delta_angles);
    let mut targets: Vec<AimTarget> = Vec::new();
    if actions.pad_aim_assist > 0 {
        const RADIUS: f32 = 10.0;
        let (sp, cp) = angles[0].to_radians().sin_cos();
        let (sy, cy) = angles[1].to_radians().sin_cos();
        let forward = [cp * cy, cp * sy, -sp];
        let in_front = |origin: [f32; 3]| {
            let d = [
                origin[0] - ps.origin[0],
                origin[1] - ps.origin[1],
                origin[2] - ps.origin[2],
            ];
            d[0] * forward[0] + d[1] * forward[1] + d[2] * forward[2] + RADIUS >= 0.0
        };
        let visible = |point: [f32; 3]| {
            let hit =
                world.trace_world(eye, point, [0.0; 3], [0.0; 3], hud_iw4::OVERHEAD_TRACE_MASK);
            hit.fraction >= 1.0 && hit.startsolid == 0
        };
        let snapshot = presented.snapshot();
        let team = |id: sim::ClientId| {
            snapshot
                .and_then(|s| s.meta.for_client(id))
                .map(|m| m.client_state_team)
        };
        let teams = snapshot.is_some_and(|s| s.meta.kind.is_team());
        let mine = team(local.0);
        for id in snapshot
            .into_iter()
            .flat_map(|s| s.players.iter().map(|(id, _)| *id))
        {
            if id == local.0 || (teams && team(id) == mine) {
                continue;
            }
            let Some(other) = presented.player(id).filter(|o| o.pm_type == 0) else {
                continue;
            };
            let o = other.origin;
            let head = [o[0], o[1], o[2] + other.view_height_current];
            if !in_front(o) || !visible(head) {
                continue;
            }
            let top = other.view_height_current + 8.0;
            targets.push(AimTarget {
                key: u64::from(id.0),
                mins: [o[0] - RADIUS, o[1] - RADIUS, o[2]],
                maxs: [o[0] + RADIUS, o[1] + RADIUS, o[2] + top],
                aim: [o[0], o[1], o[2] + top * 0.75],
                velocity: other.velocity,
            });
        }
    }
    let ranges = world
        .weapon_combat_row(ps.weapon)
        .map_or(weapon_iw4::AimAssistRanges::NONE, |facts| facts.aim_assist);
    let view = AimView {
        eye,
        angles,
        velocity: ps.velocity,
        ads_lerp: ps.f_weapon_pos_frac,
        fov_scale: actions.fov_scale.max(0.01),
        ranges,
        dt: cls.frametime_secs(),
    };
    let ads = actions.client.using_ads || actions.client.kb.speed.active;
    pad_look_frame(actions, &view, &targets, ads);
}

pub fn sample_client_input(
    (skate, mut minecraft, faith, portal, gear): (
        Option<Res<frame::SkateMode>>,
        Option<ResMut<frame::MinecraftUi>>,
        Option<Res<frame::FaithMode>>,
        Option<Res<frame::PortalMode>>,
        Option<Res<frame::GearInput>>,
    ),
    time: Res<Time>,
    mut actions: ResMut<ClientActionInput>,
    mut look: ResMut<LookState>,
    mut template: ResMut<ClientCmdTemplate>,
    mut select: ResMut<CgWeaponSelect>,
    prediction: Res<ClientPredictionState>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    gate: Res<AuthorityInputGate>,
    cls: Res<ClsRealtime>,
    clock: Res<CgFrameClock>,
    mut action_inbox: Option<ResMut<ClientActionInbox>>,
    mut request_ids: Option<ResMut<crate::ActionRequestIds>>,
    view: Option<Res<frame::ViewSubject>>,
    trace: Option<ResMut<ClientPhaseTrace>>,
) {
    push_phase(trace, "Input");
    if !gate.local_cmds_enabled {
        actions.client.weapon_cycles.clear();
        actions.client.action_slots.clear();
        // Mouse movement made while loading must not swing the view at the spawn.
        actions.mouse_x = 0.0;
        actions.mouse_y = 0.0;
        return;
    }
    actions.frame_msec = key_frame_msec(time.delta_secs());
    actions.now_msec = com_frame_time_msec(time.elapsed_secs());
    let ps = prediction
        .0
        .predicted_local()
        .or_else(|| presented.player(local.0));

    let frozen = ps.is_some_and(|ps| (ps.pm_flags & 0x800) != 0)
        || presented
            .snapshot()
            .is_none_or(|snapshot| snapshot.meta.phase != sim::MatchPhase::Playing);

    if frozen {
        actions.mouse_x = 0.0;
        actions.mouse_y = 0.0;
        actions.gamepad_move = [0.0; 2];
        actions.gamepad_look = [0.0; 2];
    }
    let remote_mouse = presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .and_then(|meta| meta.remote_missile)
        .filter(|link| link.unlink_at_ms.is_none())
        .map(|_| {
            let mouse = (actions.mouse_x, actions.mouse_y);
            let gamepad_look = actions.gamepad_look;
            actions.mouse_x = 0.0;
            actions.mouse_y = 0.0;
            actions.gamepad_look = [0.0; 2];
            (mouse, gamepad_look)
        });
    // A location killstreak's map takes the mouse and stick from the view.
    let location_kind = presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .map_or(0, |meta| meta.location_select);
    let location_input = (location_kind != 0).then(|| {
        let input = ([actions.mouse_x, actions.mouse_y], actions.gamepad_look);
        actions.mouse_x = 0.0;
        actions.mouse_y = 0.0;
        actions.gamepad_look = [0.0; 2];
        input
    });
    match ps.filter(|_| remote_mouse.is_none() && location_input.is_none()) {
        Some(ps) => pad_look_with_assist(&mut actions, ps, &look, &prediction, &presented, &local, &cls),
        None => {
            actions.pad_look_delta = None;
            actions.pad_turn_rate = [0.0; 2];
            actions.pad_lockon = None;
            actions.pad_autoaim = None;
        }
    }
    if frozen {
        actions.pad_look_delta = Some([0.0; 2]);
    }
    let look_state = ps
        .map(|ps| {
            hud_iw4::update_shellshock_look_control(
                clock.time(),
                ps.shellshock_time,
                ps.shellshock_duration,
                hud_iw4::shellshock_look_parms(ps.shellshock_index),
            )
        })
        .unwrap_or(hud_iw4::ShellshockLookState {
            sensitivity: 1.0,
            max_pitch_speed: 0.0,
            max_yaw_speed: 0.0,
        });
    actions.shellshock_look_scale = look_state.sensitivity;
    actions.cgame_max_pitch_speed = look_state.max_pitch_speed;
    actions.cgame_max_yaw_speed = look_state.max_yaw_speed;
    let now_msec = actions.now_msec;
    let frame_msec = actions.frame_msec;
    let cl_yawspeed = actions.cl_yawspeed;
    let max_pitch = actions.cgame_max_pitch_speed;
    let max_yaw = actions.cgame_max_yaw_speed;
    accumulate_look(
        cls.frametime_secs(),
        now_msec,
        frame_msec,
        &mut actions.client,
        &mut look,
        cl_yawspeed,
        frozen,
        max_pitch,
        max_yaw,
    );
    let ps_weapon = ps.map(|ps| ps.weapon).unwrap_or(0);
    let life_sequence = presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .map(|meta| meta.life_sequence.0)
        .unwrap_or(0);
    cg_follow_held_weapon_select(&mut select, ps_weapon, life_sequence, clock.time());
    if let Some(ps) = ps {
        if select.index == ps.weapon {
            select.mapped_index = if prediction
                .0
                .world()
                .weapon_combat_row(ps.weapon)
                .is_some_and(|facts| facts.inventory_type == 3)
            {
                ps.weapon_primary
            } else {
                ps.weapon
            };
        }
    }
    // On a Minecraft map the hotbar picks the gun: MW2's weapon cycling and
    // action slots give way to the gun its selection asks for.
    let hotbar = minecraft.as_ref().is_some_and(|ui| ui.active);
    if hotbar {
        // Switching weapon swaps between the first two hotbar slots; action
        // slots 3 and 4 (the D-pad's left and right) step along it.
        let slots = std::mem::take(&mut actions.client.action_slots);
        let cycles = std::mem::take(&mut actions.client.weapon_cycles);
        if let Some(ui) = minecraft.as_mut() {
            let mut selected = ui.select.unwrap_or(ui.selected);
            if !cycles.is_empty() {
                selected = if selected == 0 { 1 } else { 0 };
            }
            for slot in slots {
                match slot {
                    2 => selected = (selected + 8) % 9,
                    3 => selected = (selected + 1) % 9,
                    _ => {}
                }
            }
            if selected != ui.selected {
                ui.select = Some(selected);
            }
        }
        if let (Some(ps), Some(ui)) = (ps.filter(|_| !frozen), minecraft.as_mut())
            && let Some(target) = ui.weapon_request
            && target != select.index
            && ps.weapons.contains(&(target as i32))
            && input_iw4::weapon_select::weapon_cycle_allowed(ps, clock.time(), select.time, 0, 0)
        {
            select.index = target;
            select.mapped_index = target;
            select.time = clock.time();
            input_iw4::cl_set_ads(&mut actions.client, false);
        }
    }
    let slots = std::mem::take(&mut actions.client.action_slots);
    if let Some(ps) = ps.filter(|_| !frozen) {
        for slot in slots {
            if !input_iw4::weapon_select::weapon_cycle_allowed(ps, clock.time(), select.time, 0, 0)
            {
                continue;
            }
            let target = match ps.action_slot_type.get(slot).copied() {
                Some(1) => ps.action_slot_param[slot].max(0) as u32,
                Some(2) => match prediction.0.world().weapon_combat_row(select.index) {
                    Some(facts) if facts.inventory_type == 3 => select.mapped_index,
                    Some(facts) => facts.alternate_weapon,
                    None => 0,
                },
                _ => 0,
            };
            if target == 0 || spent_claymore(prediction.0.world(), ps, target) {
                continue;
            }
            let parent = if ps.weapons.contains(&(target as i32)) {
                target
            } else {
                select.mapped_index
            };
            let owned = ps.weapons.contains(&(parent as i32))
                && (parent == target
                    || prediction
                        .0
                        .world()
                        .weapon_combat_row(parent)
                        .is_some_and(|f| f.alternate_weapon == target));
            if !owned {
                continue;
            }
            select.index = target;
            select.mapped_index = parent;
            select.time = clock.time();
            input_iw4::cl_set_ads(&mut actions.client, false);
        }
    }
    let mut cycles = std::mem::take(&mut actions.client.weapon_cycles);
    // The last claymore set down: back to the gun.
    if let Some(ps) = ps.filter(|ps| {
        !frozen && cycles.is_empty() && select.index == ps.weapon && spent_claymore(prediction.0.world(), ps, ps.weapon)
    }) && input_iw4::weapon_select::weapon_cycle_allowed(ps, clock.time(), select.time, 0, 0)
        && matches!(ps.weaponstate_primary, 0)
    {
        cycles.push(true);
    }
    if actions.external_pose.is_some() {
        // An outside movement mode (Skate) owns the pad: no weapon switching.
        cycles.clear();
    }
    let in_killcam = view.is_some_and(|v| v.in_killcam());
    if let Some(ps) = ps {
        for next in cycles {
            if next && gamemode_iw4::copycat_weapnext_bind_active(ps.pm_type, in_killcam) {
                if let (Some(inbox), Some(ids)) = (action_inbox.as_mut(), request_ids.as_mut()) {
                    let request_id = ids.allocate();
                    if let Err(error) =
                        inbox.push(local.0, sim::ClientAction::UseCopycat { request_id })
                    {
                        diag::warn!(Net, "use_copycat: not queued — {error}");
                    }
                }
            }
            cg_cycle_weapon_select(
                &mut select,
                &mut actions.client,
                ps,
                prediction.0.world(),
                clock.time(),
                next,
            );
        }
    }
    // No stance reset while sprinting: a crouch pressed mid-sprint ends the
    // sprint in pmove (input_iw4::sample_move drops the latch on a sprint press).
    let mut cmd = build_usercmd(&mut actions, &look, 0);
    // Akimbo on a controller: LT fires the left gun and RT the right, as on
    // console. The weapon code fires the left hand on attack and the right on
    // throw (the PC mouse buttons), so swap the two bits, as IW4x does
    // (Controller/Engine/View.cpp, apply_move).
    if actions.pad_in_use && ps.is_some_and(|ps| ps.last_weapon_hand == 1) {
        use playerstate_iw4::buttons::{ATTACK, THROW};
        let buttons = cmd.buttons;
        cmd.buttons &= !(ATTACK | THROW);
        if buttons & ATTACK != 0 {
            cmd.buttons |= THROW;
        }
        if buttons & THROW != 0 {
            cmd.buttons |= ATTACK;
        }
    }
    if minecraft
        .as_ref()
        .is_some_and(|ui| ui.active && ui.holding_item)
    {
        cmd.buttons &= !(playerstate_iw4::buttons::ATTACK | playerstate_iw4::buttons::ADS);
    }
    look.angles = cmd.angles;
    if let Some(((mouse_x, mouse_y), gamepad_look)) = remote_mouse {
        cmd.remote_control = remote_control_axes(&mut actions, mouse_x, mouse_y, gamepad_look);
        cmd.buttons |= playerstate_iw4::buttons::REMOTE_CONTROL;
    } else {
        actions.ride_look_carry = [0.0; 2];
    }

    {
        use playerstate_iw4::buttons::ATTACK;
        let (mouse, pad) = location_input.unwrap_or(([0.0; 2], [0.0; 2]));
        let view_yaw = ps.map_or(0.0, |ps| ps.viewangles[1]);
        let frame_secs = actions.frame_msec as f32 / 1000.0;
        let attack_down = cmd.buttons & ATTACK != 0;
        let (selected, fire) = actions.location.frame(
            location_kind,
            view_yaw,
            mouse,
            pad,
            frame_secs,
            attack_down,
        );
        if location_kind != 0 {
            cmd.selected_location = selected;
            cmd.buttons &= !ATTACK;
            if fire {
                cmd.buttons |= ATTACK;
            }
        }
    }
    cmd.weapon = select.index as u16;
    cmd.weapon_mapped = select.mapped_index as u16;
    if let Some(loadout) = presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(local.0))
        .and_then(|meta| meta.loadout.as_ref())
    {
        use playerstate_iw4::buttons::{ATTACK, EQUIPMENT, FRAG, OFFHAND_HOLD_CANCEL};
        let key = &actions.client.kb.equipment;
        let down = key.active || key.was_pressed;
        let now = actions.now_msec;
        let latch = &mut actions.client.equipment_latch;
        let tapped = down && !latch.was_down;
        latch.was_down = down;
        // The equipment is in hand from the raise until it is planted.
        let holding = ps.is_some_and(|ps| {
            (0x10..=0x12).contains(&ps.weaponstate_primary)
                && ps.off_hand_index == loadout.equipment as i32
        });
        let attack = cmd.buttons & ATTACK != 0;
        // D-pad up raising the equipment is NX1's; in MW2 it is `+actionslot 1`
        // and never touches the offhands.
        if loadout.equipment == 0 || !diag::edition::is_future_warfare() {
            latch.raised = false;
        } else if tapped || std::mem::take(&mut latch.put_away) {
            if latch.raised || !tapped {
                latch.raised = false;
                latch.cancel_until_ms = now + 150;
            } else {
                latch.raised = true;
                latch.raised_at_ms = now;
            }
        } else if latch.raised && holding && attack {
            latch.raised = false;
            latch.swallow_attack = true;
        } else if latch.raised && !holding && now - latch.raised_at_ms > 600 {
            // Nothing came up: none left, a spent C4 detonated, or death.
            latch.raised = false;
        }
        if latch.swallow_attack {
            latch.swallow_attack = attack;
            cmd.buttons &= !ATTACK;
        }
        if latch.raised {
            // Dpad-up raises the equipment the way the frag button readies a
            // grenade and holds it until fire; the extra bit tells the weapon
            // code which offhand.
            cmd.off_hand_index = loadout.equipment as u16;
            cmd.buttons |= EQUIPMENT | FRAG;
            if holding {
                cmd.buttons &= !ATTACK;
            }
        } else if now < latch.cancel_until_ms {
            cmd.off_hand_index = loadout.equipment as u16;
            cmd.buttons |= EQUIPMENT | FRAG | OFFHAND_HOLD_CANCEL;
        } else if actions.client.kb.frag.active || actions.client.kb.frag.was_pressed {
            cmd.off_hand_index = loadout.lethal as u16;
        } else if actions.client.kb.smoke.active || actions.client.kb.smoke.was_pressed {
            cmd.off_hand_index = loadout.tactical as u16;
        }
    }
    // The portal gun is the only thing in hand: ask for no weapon, or the
    // weapon code raises the old one every tick while the portal gun puts
    // it away again (the swap jitter). The triggers place portals.
    if portal.as_ref().is_some_and(|p| p.enabled) {
        cmd.weapon = 0;
        cmd.weapon_mapped = 0;
        cmd.buttons &= !(playerstate_iw4::buttons::ATTACK
            | playerstate_iw4::buttons::ADS
            | playerstate_iw4::buttons::THROW);
    }
    // In Zombies the same key puts down what players build.
    let zombies = presented.snapshot().is_some_and(|s| s.meta.zombies.as_ref().is_some_and(|z| z.black_ops_2));
    if zombies && (actions.client.kb.equipment.active || actions.client.kb.equipment.was_pressed) {
        cmd.buttons |= playerstate_iw4::buttons::EQUIPMENT;
    }
    // The grappling hook's key (`grapple on`).
    if gear.as_ref().is_some_and(|g| g.grapple_held()) {
        cmd.buttons |= playerstate_iw4::buttons::GRAPPLE;
    }
    // Skate and Faith Runner move the player themselves.
    if skate.as_ref().is_some_and(|s| s.active) || faith.as_ref().is_some_and(|f| f.active) {
        cmd.forwardmove = 0;
        cmd.rightmove = 0;
        cmd.buttons = 0;
    }
    template.cmd = cmd;
    template.ready = true;
}

/// A stall is a stretch in which the authority acked none of the local client's
/// commands. Both measures of one — the age of the oldest command still waiting
/// to be acked, and the command time spanned by the unacknowledged history — are
/// wall-clock spans, so a single long frame fills either on its own — which is
/// why one stall is not a failure.
pub const BACKLOG_STALL_MS: i32 = 1000;

/// How many stalls the link may take before the session is failed for real. A
/// hitch costs one and is recovered from; an authority that has genuinely gone
/// away keeps earning them and fails once they add up.
pub const BACKLOG_STALLS_BEFORE_FAIL: u32 =
    (master_protocol::SESSION_IDLE.as_millis() / BACKLOG_STALL_MS as u128) as u32 - 1;

#[derive(Debug, Default)]
pub struct BacklogStalls {
    counted: u32,

    acks_at_last: u64,

    last_ms: Option<i32>,
}

impl BacklogStalls {
    /// Count a stall, at most one per `BACKLOG_STALL_MS` and only while the
    /// authority has acked nothing since the last one. `None` means the caller
    /// has already acted on the stall still in progress.
    fn note(&mut self, now_ms: i32, acks: u64) -> Option<u32> {
        if acks != self.acks_at_last {
            self.acks_at_last = acks;
            self.counted = 0;
            self.last_ms = None;
        }
        if self
            .last_ms
            .is_some_and(|last| now_ms.saturating_sub(last) < BACKLOG_STALL_MS)
        {
            return None;
        }
        self.last_ms = Some(now_ms);
        self.counted = self.counted.saturating_add(1);
        Some(self.counted)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

pub fn enforce_client_work_limits(
    pending: Res<PendingClientSends>,
    mut prediction: ResMut<ClientPredictionState>,
    cg: Res<CgFrameClock>,
    cls: Res<ClsRealtime>,
    template: Res<ClientCmdTemplate>,
    mut signon: ResMut<crate::SignonState>,
    bridge: Option<Res<crate::MasterBridge>>,
    mut gate: ResMut<AuthorityInputGate>,
    actions: Res<ClientActionInbox>,
    mut stalls: Local<BacklogStalls>,
) {
    if signon.phase.is_failed() {
        gate.local_cmds_enabled = false;
        return;
    }
    let oldest = pending.iter().next().map(|(_, cmd, _)| cmd.server_time);
    let duration =
        queued_command_duration(prediction.0.history().iter().map(|row| row.cmd.server_time));
    // Nothing is sent while photo mode or the editor holds the controls, so
    // nothing is acknowledged either; that is no stall.
    let stalled = gate.local_cmds_enabled
        && (oldest.is_some_and(|oldest| cg.time().saturating_sub(oldest) > BACKLOG_STALL_MS)
            || duration > BACKLOG_STALL_MS);
    let stall = if stalled {
        stalls.note(cg.time(), prediction.0.metrics().acks_matched)
    } else {
        stalls.clear();
        None
    };
    let reason = if actions.timed_out() {
        Some("ActionOutcomeUnknown: authority outcome deadline exceeded")
    } else if stall.is_some_and(|counted| counted >= BACKLOG_STALLS_BEFORE_FAIL) {
        Some("InputBacklogExceeded")
    } else if gate.local_cmds_enabled
        && prediction.0.is_armed()
        && template.ready
        && cls.frametime() > 0
        && (pending.len() >= MAX_REDUNDANT_CMDS
            || prediction.0.history().len() >= prediction.0.history().cap())
    {
        Some("PredictionHistoryExhausted")
    } else {
        None
    };
    let Some(reason) = reason else {
        // Under the limit the stall is the authority falling behind, not the
        // client flooding it — that case is `PredictionHistoryExhausted`, which
        // counts commands instead of milliseconds. Re-adopt and play on.
        if let Some(counted) = stall {
            diag::warn!(
                Net,
                "input backlog: no authority ack in {BACKLOG_STALL_MS} ms \
                 (stall {counted}/{BACKLOG_STALLS_BEFORE_FAIL}) — re-adopting"
            );
            prediction.0.force_resync();
        }
        return;
    };
    gate.local_cmds_enabled = false;
    prediction.0.disarm();
    if let Some(bridge) = bridge {
        bridge.fail(reason);
    }
    signon.set_phase(crate::SignonPhase::Failed(
        crate::SignonFailReason::Transport {
            source: reason.to_owned(),
            stage: crate::FailStage::Transport,
            match_key: frame::MatchKey::NONE,
        },
    ));
}

fn queued_command_duration(times: impl IntoIterator<Item = i32>) -> i32 {
    let mut previous = None;
    let mut duration = 0i32;
    for time in times {
        if let Some(previous) = previous {
            duration = duration.saturating_add(time.saturating_sub(previous).max(0));
        }
        previous = Some(time);
    }
    duration
}

pub fn predict_local_move(
    time: Res<Time>,
    mut clock: ResMut<ClientClock>,
    role: Res<RuntimeRole>,
    mut prediction: ResMut<ClientPredictionState>,
    template: Res<ClientCmdTemplate>,
    mut actions: ResMut<ClientActionInput>,
    gate: Res<AuthorityInputGate>,
    mut pending: ResMut<PendingClientSends>,
    proxy: Res<RemoteProxyState>,
    cls: Res<ClsRealtime>,
    cg_clock: Res<CgFrameClock>,
    trace: Option<ResMut<ClientPhaseTrace>>,
) {
    push_phase(trace, "Predict");

    if *role != RuntimeRole::Replay {
        let _tick = clock.tick(time.delta_secs() * 1000.0);
    }
    if !gate.local_cmds_enabled
        || !prediction.0.is_armed()
        || !template.ready
        || !cg_clock.started()
    {
        return;
    }

    let msec = cls.frametime();
    if msec <= 0 {
        return;
    }

    let sample = proxy.0.shot_sample(cg_clock.time());
    if let Some((seq, cmd)) = prediction
        .0
        .predict(template.cmd, ServerTime::from_ms(cg_clock.time()))
    {
        actions.consume_edges();
        pending.push(seq, cmd, sample);
    }
}

pub fn flush_bootstrap_applied(
    mut link: Option<ResMut<crate::transport::udp_session::UdpClientLink>>,
    adopted: Res<LastAdoptedSnapshot>,
    defer: Option<Res<crate::DeferBootstrapApplied>>,
) {
    if defer.is_some_and(|defer| defer.0) {
        return;
    }
    if !adopted.applied_this_frame {
        return;
    }
    if let Some(link) = link.as_mut() {
        link.flush_applied_after_adopt();
    }
}

pub fn send_pending_commands(
    link: Option<ResMut<crate::transport::udp_session::UdpClientLink>>,
    mut inbox: ResMut<ClientCommandInbox>,
    mut action_inbox: Option<ResMut<ClientActionInbox>>,
    reliable_ack: Res<ClientReliableAck>,
    mut pacer: ResMut<GameplaySendPacer>,
    cls: Res<ClsRealtime>,
    pending: Res<PendingClientSends>,
    local: Res<LocalPresentClient>,
    trace: Option<ResMut<ClientPhaseTrace>>,
) {
    push_phase(trace, "Send");
    if let Some(mut link) = link {
        if link.connection.is_none() || !link.has_entered_match() {
            return;
        }

        let actions: Vec<_> = action_inbox
            .as_deref()
            .map(|inbox| inbox.pending_for(local.0).collect())
            .unwrap_or_default();
        let now_ms = cls.realtime();
        let newest = pending.newest_seq();
        let gameplay_due = pacer.gameplay_due(now_ms, newest);

        let ack_due = reliable_ack.0 != pacer.last_sent_ack;
        let control_due = ack_due || link.has_unsent_actions(&actions);
        if !gameplay_due && !control_due {
            return;
        }

        let cmds: Vec<_> = if gameplay_due {
            pending.iter().copied().collect()
        } else {
            Vec::new()
        };
        let window = &cmds;
        if let Err(e) = link.send_commands(window, &actions, reliable_ack.0) {
            diag::warn!(Net, "udp send cmds: {e}");
            return;
        }
        if let Some(inbox) = action_inbox.as_deref_mut() {
            for action in &actions {
                inbox.mark_dispatched(local.0, sim::action_request_id(action));
            }
        }
        if gameplay_due {
            pacer.note_sent(now_ms, newest, reliable_ack.0);
        } else {
            pacer.last_sent_ack = reliable_ack.0;
        }
        if control_due {
            pacer.last_control_ms = Some(now_ms);
        }
        return;
    }

    if !pacer.gameplay_due(cls.realtime(), pending.newest_seq()) {
        return;
    }
    pacer.note_sent(cls.realtime(), pending.newest_seq(), reliable_ack.0);
    for (seq, cmd, sample) in pending.iter().copied() {
        inbox.push(local.0, Some(seq), cmd, Some(sample));
    }
}

pub const MAX_GAMEPLAY_SENDS_PER_SEC: i32 = 60;

pub const GAMEPLAY_SEND_INTERVAL_MS: i32 =
    (1000 + MAX_GAMEPLAY_SENDS_PER_SEC - 1) / MAX_GAMEPLAY_SENDS_PER_SEC;

#[derive(Resource, Debug, Default)]
pub struct GameplaySendPacer {
    last_send_ms: Option<i32>,

    last_sent_seq: Option<CmdSeq>,

    last_sent_ack: u16,

    last_control_ms: Option<i32>,
}

impl GameplaySendPacer {
    fn gameplay_due(&self, now_ms: i32, newest: Option<CmdSeq>) -> bool {
        if newest.is_none() {
            return false;
        }
        match self.last_send_ms {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= GAMEPLAY_SEND_INTERVAL_MS,
        }
    }

    fn note_sent(&mut self, now_ms: i32, newest: Option<CmdSeq>, ack: u16) {
        self.last_send_ms = Some(now_ms);
        self.last_sent_seq = newest;
        self.last_sent_ack = ack;
    }
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ClientReliableAck(pub u16);

pub fn publish_presented(
    clock: Res<ClientClock>,
    cg_clock: Res<CgFrameClock>,
    mut entities: Query<&mut crate::CEntityRuntime>,
    role: Res<RuntimeRole>,
    prediction: Res<ClientPredictionState>,
    last_adopted: Res<LastAdoptedSnapshot>,
    proxy: Res<RemoteProxyState>,
    local: Res<LocalPresentClient>,
    has_world: Option<Res<HasWorld>>,
    mut presented: ResMut<PresentedSnapshot>,
    mut present_census: ResMut<PresentLocalCensus>,
    phase: Option<ResMut<crate::UpdatePhaseCensus>>,
    trace: Option<ResMut<ClientPhaseTrace>>,
) {
    let publish_started = std::time::Instant::now();
    struct PublishStamp<'a> {
        started: std::time::Instant,
        phase: Option<ResMut<'a, crate::UpdatePhaseCensus>>,
    }
    impl Drop for PublishStamp<'_> {
        fn drop(&mut self) {
            let ms = self.started.elapsed().as_secs_f32() * 1000.0;
            if let Some(phase) = self.phase.as_mut() {
                phase.publish_presented_ms = Some(ms);
            }
        }
    }
    let _publish_stamp = PublishStamp {
        started: publish_started,
        phase,
    };
    push_phase(trace, "Present");

    if has_world.is_some_and(|world| !world.0) {
        presented.clear();
        *present_census = PresentLocalCensus {
            choice: Some("no_next"),
            snapshot_delta_time: None,
            predicted_delta_time: prediction.0.predicted_local().map(|ps| ps.delta_time),
        };
        return;
    }
    let Some(snap_arc) = last_adopted.next_snap.clone() else {
        *present_census = PresentLocalCensus {
            choice: Some("no_next"),
            snapshot_delta_time: None,
            predicted_delta_time: prediction.0.predicted_local().map(|ps| ps.delta_time),
        };
        return;
    };
    let archived = snap_arc
        .players
        .iter()
        .any(|(id, ps)| *id == local.0 && !ps.is_live_frame());
    let snap_arc = if archived {
        proxy.0.snapshot_at(cg_clock.time()).unwrap_or(snap_arc)
    } else {
        snap_arc
    };
    let snapshot = snap_arc.as_ref();
    let snapshot_local = snapshot
        .players
        .iter()
        .find(|(id, _)| *id == local.0)
        .map(|(_, ps)| ps);
    let predicted_ps = prediction.0.predicted_local().copied();
    let previous = presented.player(local.0).copied();
    let armed = prediction.0.is_armed();
    let frame_interpolation = clock.accumulator_ms / AUTHORITY_MS as f32;
    let interpolation_previous = if *role == RuntimeRole::Replay {
        last_adopted
            .snap
            .clone()
            .filter(|previous| previous.tick.0 < snapshot.tick.0)
    } else {
        None
    };
    let interpolated = interpolation_previous.as_deref().and_then(|previous| {
        let previous_local = previous
            .players
            .iter()
            .find(|(id, _)| *id == local.0)
            .map(|(_, ps)| ps)?;
        let next_local = snapshot_local?;
        (previous_local.is_live_frame() && next_local.is_live_frame())
            .then(|| interpolate_player_state(previous_local, next_local, frame_interpolation))
    });
    *present_census = PresentLocalCensus {
        choice: Some(if interpolated.is_some() {
            "interpolated"
        } else if armed {
            PresentedSnapshot::presentation_local_choice(
                snapshot_local,
                predicted_ps.as_ref(),
                previous.as_ref(),
            )
        } else {
            PresentedSnapshot::presentation_local_choice_unarmed(snapshot_local)
        }),
        snapshot_delta_time: snapshot_local.map(|ps| ps.delta_time),
        predicted_delta_time: predicted_ps.as_ref().map(|ps| ps.delta_time),
    };
    let mut predicted = match interpolated {
        Some(interpolated) => interpolated,
        None if armed => PresentedSnapshot::presentation_local_player_state(
            snapshot_local,
            predicted_ps,
            previous,
        ),
        None => PresentedSnapshot::presentation_local_player_state_unarmed(snapshot_local),
    };
    let render_time_ms = if *role == RuntimeRole::Replay {
        (snapshot.tick.0 as i32 + 1) * AUTHORITY_MS + clock.accumulator_ms as i32
    } else {
        cg_clock.time()
    };

    let body_time_ms = if *role == RuntimeRole::Replay {
        snapshot.tick.0 as i32 * AUTHORITY_MS - AUTHORITY_MS + clock.accumulator_ms as i32
    } else if archived {
        cg_clock.time().saturating_sub(crate::PROXY_DELAY_MS)
    } else {
        cg_clock.time().saturating_sub(AUTHORITY_MS)
    };

    let mut remote_poses = HashMap::new();
    let mut remote_provenance = HashMap::new();
    for (id, _) in &snapshot.players {
        if *id == local.0 && !archived {
            continue;
        }
        match proxy.0.interpolate_at(*id, render_time_ms) {
            ProxySample::Pose { ps, provenance } => {
                remote_poses.insert(*id, ps);
                remote_provenance.insert(*id, provenance);
            }
            ProxySample::Starved { held, provenance } => {
                if let Some(held_ps) = held {
                    remote_poses.insert(*id, held_ps);
                }
                remote_provenance.insert(*id, provenance);
            }
        }
    }

    if archived {
        if let Some(seat) = remote_poses.remove(&local.0) {
            predicted = seat;
        }
    }
    for mut runtime in &mut entities {
        runtime.presented_player = None;
        if runtime.pose_e_type as i32 == entity_iw4::ET_PLAYER
            && let Ok(number) = u32::try_from(runtime.next_state.client_num)
            && let Some(ps) = remote_poses.get(&sim::ClientId(number))
        {
            runtime.origin = ps.origin;
            runtime.angles = ps.viewangles;
            let provenance = remote_provenance[&sim::ClientId(number)];
            let sample_time = match provenance.outcome {
                crate::PresentationSampleOutcome::Exact { snapshot }
                | crate::PresentationSampleOutcome::Starved {
                    held_snapshot: Some(snapshot),
                    ..
                } => snapshot.0 as i32 * AUTHORITY_MS,
                crate::PresentationSampleOutcome::Interpolated { .. } => {
                    provenance.effective_time.0
                }
                crate::PresentationSampleOutcome::Starved {
                    held_snapshot: None,
                    ..
                } => unreachable!("a proxy pose always has a source snapshot"),
            };
            runtime.presented_player = Some((
                crate::player_state_to_entity_state(sim::ClientId(number), ps),
                sample_time,
            ));
        } else {
            runtime.present_pose(body_time_ms);
        }
    }

    let mut predicted_projectiles = Vec::new();
    prediction
        .0
        .world()
        .visit_projectiles(|projectile| predicted_projectiles.push(*projectile));
    let merged_projectiles = if archived {
        merge_presented_projectiles(snapshot.projectiles.as_slice(), &[], local.0)
    } else {
        merge_presented_projectiles(
            snapshot.projectiles.as_slice(),
            &predicted_projectiles,
            local.0,
        )
    };
    let view_offset = if archived {
        [0.0; 3]
    } else {
        prediction
            .0
            .predicted_error()
            .offset_for_pm_type(predicted.pm_type)
    };
    let glide_ms = f64::from(body_time_ms) + f64::from(cg_clock.frac_ms());
    // On a moving floor they stand as far along as it is drawn.
    if !archived
        && let Some((i, now)) = prediction.0.deck()
        && let Some(drawn) = proxy.0.deck_at(i, glide_ms)
    {
        predicted.origin = now.carry(&drawn, predicted.origin);
        predicted.viewangles[1] += drawn.yaw - now.yaw;
    }
    presented.publish_proxied(
        snap_arc,
        local.0,
        predicted,
        remote_poses,
        remote_provenance,
    );
    presented.glide_mut().set(proxy.0.around(glide_ms));
    presented.set_presented_projectiles(merged_projectiles);
    presented.set_view_offset(view_offset);
    presented.set_snapshot_interpolation(interpolation_previous, frame_interpolation);
    presented.set_trajectory_sample(
        archived.then_some(body_time_ms),
        archived
            .then(|| proxy.0.snapshot_after(cg_clock.time()))
            .flatten(),
    );
}

pub fn reset_cgame_on_match_torn_down(
    mut torn: MessageReader<MatchTornDown>,
    mut clock: ResMut<CgFrameClock>,
    mut active: ResMut<CgameActive>,
    mut join: ResMut<CgameJoinCensus>,
    mut adopted: ResMut<LastAdoptedSnapshot>,
    mut received: ResMut<ReceivedTicks>,
    (mut prediction, mut sends, mut signon, mut admission): (
        ResMut<ClientPredictionState>,
        ResMut<PendingClientSends>,
        ResMut<crate::SignonState>,
        ResMut<crate::ClientAdmission>,
    ),
    mut client_clock: ResMut<ClientClock>,
    mut proxy: ResMut<RemoteProxyState>,
    mut presented: ResMut<PresentedSnapshot>,
    mut present_census: ResMut<PresentLocalCensus>,
    mut select: ResMut<CgWeaponSelect>,
    (mut entity_events, mut pellet_fx, mut entity_event_cursor): (
        ResMut<PendingPresentedEntityEvents>,
        ResMut<PendingPelletFx>,
        ResMut<crate::EntityEventCursor>,
    ),
    (mut reliable_ack, mut actions, mut events, mut scores): (
        ResMut<ClientReliableAck>,
        Option<ResMut<ClientActionInbox>>,
        ResMut<Messages<ReliableControlEvent>>,
        ResMut<crate::CgScores>,
    ),
    mut birth: Option<ResMut<CEntityBirthCensus>>,
    mut pacer: ResMut<GameplaySendPacer>,
) {
    if torn.read().count() == 0 {
        return;
    }
    *signon = crate::SignonState::default();
    *admission = crate::ClientAdmission::default();
    clock.reset();
    active.0 = false;
    join.clear();
    *adopted = LastAdoptedSnapshot::default();
    received.0.clear();
    prediction.0.disarm();

    *sends = PendingClientSends::default();
    *client_clock = ClientClock::default();
    *pacer = GameplaySendPacer::default();
    *proxy = RemoteProxyState::default();
    presented.clear();
    *present_census = PresentLocalCensus::default();
    *select = CgWeaponSelect::default();

    *entity_events = PendingPresentedEntityEvents::default();
    pellet_fx.0.clear();
    *entity_event_cursor = crate::EntityEventCursor::default();

    *reliable_ack = ClientReliableAck::default();
    events.clear();
    *scores = crate::CgScores::default();
    if let Some(actions) = actions.as_mut() {
        actions.clear();
    }
    if let Some(birth) = birth.as_mut() {
        **birth = CEntityBirthCensus::default();
    }
    perf::cgame_hold("no_next", 0);
}

pub fn register_client_runtime(app: &mut App) {
    app.add_systems(
        Update,
        enforce_client_work_limits
            .before(predict_local_move)
            .after(reconcile_prediction),
    );
    app.init_resource::<crate::SignonState>()
        .init_resource::<crate::ClientAdmission>()
        .init_resource::<ClientPredictionState>()
        .init_resource::<ClientClock>()
        .init_resource::<CgFrameClock>()
        .init_resource::<CgameActive>()
        .init_resource::<CgameJoinCensus>()
        .init_resource::<ClsRealtime>()
        .init_resource::<ReceivedTicks>()
        .init_resource::<LastAdoptedSnapshot>()
        .init_resource::<PresentLocalCensus>()
        .init_resource::<PendingPresentedEntityEvents>()
        .init_resource::<PendingPelletFx>()
        .init_resource::<PendingClientSends>()
        .init_resource::<ClientCmdTemplate>()
        .init_resource::<CgWeaponSelect>()
        .init_resource::<ClientReliableAck>()
        .init_resource::<GameplaySendPacer>()
        .add_message::<ReliableControlEvent>()
        .add_message::<frame::MatchInstalled>()
        .add_message::<frame::MatchTornDown>()
        .init_resource::<RemoteProxyState>()
        .init_resource::<ClientShotSamples>()
        .init_resource::<crate::CgScores>()
        .add_message::<crate::SvcLocalSound>()
        .add_message::<crate::SvcCardSlotCmd>()
        .add_message::<crate::SvcOpenMenuCmd>()
        .add_message::<crate::SvcHudSplash>()
        .add_message::<crate::SvcGameNotify>();
    crate::client::frame_census::register_update_phase_census(app);
    app.configure_sets(
        Update,
        (
            crate::PresentedPublished
                .in_set(ClientSet::Present)
                .after(publish_presented),
            frame::ClassEquipResolved
                .in_set(ClientSet::Present)
                .after(publish_presented),
        ),
    )
    .add_systems(
        Update,
        (
            advance_cls_realtime.in_set(ClientSet::Load),
            reset_cgame_on_match_torn_down
                .in_set(ClientSet::Load)
                .after(frame::SessionSwapApplied),
            advance_cg_frame_clock
                .in_set(ClientSet::Reconcile)
                .after(reconcile_prediction),
            receive_ticks.in_set(ClientSet::Receive),
            crate::signon::drive_client_admission_facts
                .in_set(ClientSet::Receive)
                .after(receive_ticks),
            crate::signon::drive_signon
                .in_set(ClientSet::Receive)
                .after(crate::signon::drive_client_admission_facts),
            crate::signon::drive_map_loaded
                .in_set(ClientSet::Receive)
                .after(crate::signon::drive_client_admission_facts),
            reconcile_prediction.in_set(ClientSet::Reconcile),
            flush_bootstrap_applied
                .in_set(ClientSet::Reconcile)
                .after(reconcile_prediction),
            sample_client_input.in_set(ClientSet::Input),
            predict_local_move.in_set(ClientSet::Predict),
            send_pending_commands.in_set(ClientSet::Send),
            publish_presented.in_set(ClientSet::Present),
        ),
    );
}

pub fn register_listen_prediction_arm(app: &mut App) {
    app.add_systems(Update, arm_listen_prediction.in_set(ClientSet::Load));
}

use std::collections::HashMap;

use bevy::prelude::Resource;
use playerstate_iw4::{PlayerState, SeatFocus, apply_killcam_seat, rebase_archived_timers};
use sim::{ClientId, ClientLifecycle, Snapshot};

use crate::authority::inbox::AUTHORITY_MS;
use crate::player_state_to_entity_state;
use crate::transport::archive::{ARCHIVE_TICK_MS, ArchiveLookup, FrameArchive};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillcamSession {
    pub archivetime_ms: i32,

    pub focus_client: ClientId,

    pub focus: SeatFocus,

    pub ends_at_ms: i32,

    pub kc_info_tus_ms: i32,

    pub kc_timer_ends_at_ms: i32,

    pub final_kill: bool,

    pub started_at_ms: i32,

    pub killcamoffset_ms: i32,

    pub predelay_ms: i32,

    pub postdelay_ms: i32,

    pub recalc_pending: bool,

    pub entity_focus: Option<killcam_iw4::focus::Entity>,

    /// The final killcam's slow motion around the kill, once its timing is
    /// known (after the first-frame recalculation).
    pub final_slowmo: Option<FinalSlowMo>,
}

/// MW2's `doFinalKillCamFX` (maps/mp/gametypes/_killcam.gsc): one second
/// before the kill, ease from full speed to a quarter over that second
/// (`setSlowMotion(1.0, 0.25, intoSlowMoTime)`), hold for half a second
/// more, then ease back to full speed over one second. As MW2's
/// `setSlowMotion` slows the whole server, this slows the game clock
/// (`Time<Virtual>`): the replay, animations and the killcam's own timers all
/// slow together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinalSlowMo {
    /// Game time from the killcam's start to the kill, milliseconds.
    pub camtime_ms: i32,
    /// Authority time the killcam started at, milliseconds.
    pub start_ms: i32,
}

pub const SLOWMO_SCALE: f32 = 0.25;
const SLOWMO_EASE_MAX_S: f32 = 1.0;
const SLOWMO_HOLD_S: f32 = 0.5;
const SLOWMO_RECOVER_S: f32 = 1.0;

impl FinalSlowMo {
    pub fn new(camtime_ms: i32, now_ms: i32) -> Self {
        Self {
            camtime_ms: camtime_ms.max(0),
            start_ms: now_ms,
        }
    }

    /// The game speed `now_ms` (authority time) into the killcam.
    pub fn scale_now(&self, now_ms: i32) -> f32 {
        let played_s = now_ms.saturating_sub(self.start_ms).max(0) as f32 / 1000.0;
        Self::scale_at(self.camtime_ms as f32 / 1000.0, played_s)
    }

    /// Playback speed `played_s` seconds of game time into the killcam.
    pub fn scale_at(camtime_s: f32, played_s: f32) -> f32 {
        let ease = camtime_s.clamp(0.0, SLOWMO_EASE_MAX_S);
        let since = played_s - (camtime_s - ease);
        if since < 0.0 {
            1.0
        } else if since < ease {
            1.0 + (SLOWMO_SCALE - 1.0) * since / ease.max(1e-3)
        } else if since < ease + SLOWMO_HOLD_S {
            SLOWMO_SCALE
        } else if since < ease + SLOWMO_HOLD_S + SLOWMO_RECOVER_S {
            SLOWMO_SCALE + (1.0 - SLOWMO_SCALE) * (since - ease - SLOWMO_HOLD_S) / SLOWMO_RECOVER_S
        } else {
            1.0
        }
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct ActiveKillcams {
    sessions: HashMap<ClientId, KillcamSession>,
}

impl ActiveKillcams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, viewer: ClientId) -> Option<&KillcamSession> {
        self.sessions.get(&viewer)
    }

    pub fn arm(&mut self, viewer: ClientId, session: KillcamSession) {
        self.sessions.insert(viewer, session);
    }

    pub fn clear(&mut self, viewer: ClientId) {
        self.sessions.remove(&viewer);
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    pub fn expire_clients(&mut self, now_ms: i32) -> Vec<ClientId> {
        let mut expired = Vec::new();
        self.sessions.retain(|id, s| {
            if now_ms < s.ends_at_ms {
                true
            } else {
                expired.push(*id);
                false
            }
        });
        expired
    }

    pub fn viewers(&self) -> Vec<ClientId> {
        self.sessions.keys().copied().collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeatSample {
    pub player_state: PlayerState,
    pub lookup: ArchiveLookup,

    pub rebase_ms: i32,
}

pub fn sample_killcam_seat(
    archive: &FrameArchive,
    snapshot_now: &Snapshot,
    viewer: ClientId,
    session: &KillcamSession,
    now_ms: i32,
) -> Option<SeatSample> {
    let lookup = archive.lookup(session.archivetime_ms);
    if lookup.nothing_to_show() {
        return None;
    }
    let tick = lookup.tick?;
    let frame = archive.frame(tick)?;
    if !frame.player_state_exists(session.focus_client) {
        return None;
    }
    let archived = frame
        .snapshot
        .players
        .iter()
        .find(|(id, _)| *id == session.focus_client)
        .map(|(_, ps)| *ps)?;

    let viewer_ps = snapshot_now
        .players
        .iter()
        .find(|(id, _)| *id == viewer)
        .map(|(_, ps)| *ps)
        .unwrap_or(PlayerState::ZERO);

    let frame_base_ms = i32::try_from(tick.0).ok()?.saturating_mul(ARCHIVE_TICK_MS);
    let rebase_ms = now_ms.saturating_sub(frame_base_ms);

    let mut remapped = archived;
    rebase_archived_timers(&mut remapped, rebase_ms);
    let player_state = apply_killcam_seat(&viewer_ps, &remapped, session.focus);

    Some(SeatSample {
        player_state,
        lookup,
        rebase_ms,
    })
}

pub fn apply_seat_to_snapshot(
    archive: &FrameArchive,
    snapshot: &mut Snapshot,
    viewer: ClientId,
    session: &KillcamSession,
    now_ms: i32,
) -> Option<SeatSample> {
    let sample = sample_killcam_seat(archive, snapshot, viewer, session, now_ms)?;
    if let Some((_, ps)) = snapshot.players.iter_mut().find(|(id, _)| *id == viewer) {
        *ps = sample.player_state;
    } else {
        snapshot.players.push((viewer, sample.player_state));
    }
    Some(sample)
}

pub fn snapshot_for_viewer(
    archive: &FrameArchive,
    seats: &ActiveKillcams,
    live: &Snapshot,
    viewer: ClientId,
    now_ms: i32,
) -> Snapshot {
    snapshot_and_sample_for_viewer(archive, seats, live, viewer, now_ms).0
}

pub fn snapshot_and_sample_for_viewer(
    archive: &FrameArchive,
    seats: &ActiveKillcams,
    live: &Snapshot,
    viewer: ClientId,
    now_ms: i32,
) -> (Snapshot, Option<SeatSample>) {
    let Some(session) = seats.get(viewer) else {
        return (spectate_for_viewer(live, viewer), None);
    };

    if !session.final_kill
        && live
            .meta
            .for_client(viewer)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
    {
        return (live.clone(), None);
    }
    let lookup = archive.lookup(session.archivetime_ms);
    let mut out = match lookup.tick.and_then(|tick| archive.frame(tick)) {
        Some(frame) => overlay_archived_world(live, &frame.snapshot, viewer, session.focus_client),
        None => live.clone(),
    };
    let sample = apply_seat_to_snapshot(archive, &mut out, viewer, session, now_ms);
    let archived = lookup.tick.and_then(|tick| archive.frame(tick));
    overlay_killcam_hud(
        &mut out,
        live,
        archived.map(|f| &f.snapshot),
        viewer,
        session,
        sample.as_ref().map(|s| s.rebase_ms).unwrap_or(0),
        now_ms,
    );
    (out, sample)
}

/// A player out of lives watches a living player's own view, seated the
/// way killcam seats the attacker, but from the live snapshot.
fn spectate_for_viewer(live: &Snapshot, viewer: ClientId) -> Snapshot {
    let mut out = live.clone();
    let Some(target) = live
        .meta
        .for_client(viewer)
        .filter(|m| m.lifecycle == ClientLifecycle::Dead)
        .and_then(|m| m.spectating)
    else {
        return out;
    };
    let Some(target_ps) = live
        .players
        .iter()
        .find(|(id, _)| *id == target)
        .map(|(_, ps)| *ps)
    else {
        return out;
    };
    let viewer_ps = live
        .players
        .iter()
        .find(|(id, _)| *id == viewer)
        .map_or(PlayerState::ZERO, |(_, ps)| *ps);
    let seat = apply_killcam_seat(
        &viewer_ps,
        &target_ps,
        playerstate_iw4::SeatFocus::hitscan(target.0 as i32),
    );
    match out.players.iter_mut().find(|(id, _)| *id == viewer) {
        Some((_, ps)) => *ps = seat,
        None => out.players.push((viewer, seat)),
    }
    out
}

fn overlay_archived_world(
    live: &Snapshot,
    archived: &Snapshot,
    viewer: ClientId,
    focus: ClientId,
) -> Snapshot {
    let mut out = archived.clone();
    out.meta
        .entity_events
        .retain(|record| record.audience.projects_to(focus));
    for record in &mut out.meta.entity_events {
        record.audience = sim::EventAudience::Client(viewer);
    }
    out.tick = live.tick;
    out.meta.phase = live.meta.phase;
    out.meta.match_elapsed_ms = live.meta.match_elapsed_ms;
    out.meta.prematch = live.meta.prematch;
    out.meta.score_limit = live.meta.score_limit;
    out.meta.time_limit_ms = live.meta.time_limit_ms;
    out.meta.kind = live.meta.kind;

    let archived_viewer = archived
        .players
        .iter()
        .find(|(id, _)| *id == viewer)
        .map(|(_, ps)| *ps);
    if let Some(ps) = archived_viewer {
        let es = player_state_to_entity_state(viewer, &ps);
        if !out.meta.entities.iter().any(|e| e.number == es.number) {
            out.meta.entities.push(es);
        }
    }

    let viewer_row = live.players.iter().find(|(id, _)| *id == viewer).cloned();
    out.players.retain(|(id, _)| *id != viewer);
    if let Some(row) = viewer_row {
        out.players.push(row);
    }

    let viewer_meta = live
        .meta
        .clients
        .iter()
        .find(|(id, _)| *id == viewer)
        .cloned();
    out.meta.clients.retain(|(id, _)| *id != viewer);
    if let Some(row) = viewer_meta {
        out.meta.clients.push(row);
    }
    let delta_ms = sim::level_time_ms(live.tick).wrapping_sub(sim::level_time_ms(archived.tick));
    rebase_archived_world(&mut out, viewer, delta_ms);
    out
}

fn rebase_archived_world(out: &mut Snapshot, viewer: ClientId, delta_ms: i32) {
    for es in &mut out.meta.entities {
        if es.tr_time != 0 {
            es.tr_time = es.tr_time.wrapping_add(delta_ms);
        }
        if es.apos_tr_time != 0 {
            es.apos_tr_time = es.apos_tr_time.wrapping_add(delta_ms);
        }
        if es.time2 != 0 {
            es.time2 = es.time2.wrapping_add(delta_ms);
        }
        // General's data[0] and missile launchTime share one union slot.
        if es.e_type == entity_iw4::ET_GENERAL || es.e_type == entity_iw4::ET_MISSILE {
            es.set_launch_time(es.launch_time().wrapping_add(delta_ms));
        }
    }
    for p in &mut out.projectiles {
        if p.pos.tr_time != 0 {
            p.pos.tr_time = p.pos.tr_time.wrapping_add(delta_ms);
        }
        if p.apos.tr_time != 0 {
            p.apos.tr_time = p.apos.tr_time.wrapping_add(delta_ms);
        }
        p.launch_time = p.launch_time.wrapping_add(delta_ms);
        p.spawn_time_ms = p.spawn_time_ms.wrapping_add(delta_ms);
        p.detonate_at_ms = p.detonate_at_ms.map(|t| t.wrapping_add(delta_ms));
        p.cleanup_at_ms = p.cleanup_at_ms.wrapping_add(delta_ms);
    }
    for (id, ps) in &mut out.players {
        if *id != viewer {
            rebase_archived_timers(ps, delta_ms);
        }
    }
}

fn overlay_killcam_hud(
    out: &mut Snapshot,
    live: &Snapshot,
    archived: Option<&Snapshot>,
    viewer: ClientId,
    session: &KillcamSession,
    rebase_ms: i32,
    now_ms: i32,
) {
    let current = live
        .meta
        .for_client(viewer)
        .map(|m| m.hud_current.clone())
        .unwrap_or_default();
    let wipe = session.focus.kill_cam_entity != playerstate_iw4::HITSCAN_KILL_CAM_ENTITY;
    let mut archival = if wipe {
        Vec::new()
    } else {
        archived
            .and_then(|snap| snap.meta.for_client(session.focus_client))
            .map(|m| m.hud_archival.clone())
            .unwrap_or_default()
    };
    sim::rebase_hud_archival(&mut archival, rebase_ms);
    if let Some((_, meta)) = out.meta.clients.iter_mut().find(|(id, _)| *id == viewer) {
        meta.killcam_hud = Some(sim::KillcamHud {
            final_kill: session.final_kill,
            time_until_respawn_ms: session.kc_info_tus_ms,
            kc_timer_ms: session.kc_timer_ends_at_ms.saturating_sub(now_ms).max(0),
        });
        meta.hud_current = current;
        meta.hud_archival = archival;
    }
}

pub const fn killcam_seconds_to_ms(seconds: f32) -> i32 {
    let ms = seconds * 1000.0;
    let ticks = (ms / (AUTHORITY_MS as f32) + 0.5) as i32;
    ticks.saturating_mul(AUTHORITY_MS)
}

impl ActiveKillcams {
    /// The game speed a final killcam asks for now, if one is showing.
    pub fn final_slowmo_scale(&self, now_ms: i32) -> Option<f32> {
        self.sessions
            .values()
            .filter_map(|session| session.final_slowmo)
            .map(|slowmo| slowmo.scale_now(now_ms))
            .reduce(f32::min)
    }
}

#[cfg(test)]
mod final_slowmo_tests {
    use super::FinalSlowMo;

    #[test]
    fn full_speed_until_a_second_before_the_kill() {
        assert_eq!(FinalSlowMo::scale_at(5.0, 3.9), 1.0);
        assert!((FinalSlowMo::scale_at(5.0, 4.5) - 0.625).abs() < 1e-4);
        assert!((FinalSlowMo::scale_at(5.0, 5.2) - 0.25).abs() < 1e-4);
        assert!((FinalSlowMo::scale_at(5.0, 6.0) - 0.625).abs() < 1e-4);
        assert_eq!(FinalSlowMo::scale_at(5.0, 7.0), 1.0);
    }

    #[test]
    fn scale_follows_authority_time_from_the_start() {
        let slowmo = FinalSlowMo::new(5000, 10_000);
        assert_eq!(slowmo.scale_now(10_000), 1.0);
        assert!((slowmo.scale_now(15_200) - 0.25).abs() < 1e-4);
        assert_eq!(slowmo.scale_now(20_000), 1.0);
    }
}

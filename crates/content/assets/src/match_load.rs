use std::path::PathBuf;

use bevy::prelude::*;
use bevy::tasks::{Task, futures_lite::future};
use frame::{ClientSet, LaunchIdentity, MapLoadApproved, MapLoadFailed};

use crate::map_load_process::MapLoadProcess;
use crate::progress::LoadProgress;
use crate::session_load::{MatchLoadOutcome, PreparedMatch, load_prepared_match};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MapLoadApproval;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatchLoadDispatch;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchLoadBusy(pub bool);

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchLoadAbort(pub u64);

#[derive(Resource)]
pub struct MatchLoadRequest {
    pub request_id: u64,
    pub load_key: frame::LocalLoadKey,

    pub zone: String,
    pub zone_ff: Result<PathBuf, String>,
    pub common_mp: Result<PathBuf, String>,
    /// The Spec Ops mission zone layered on `zone_ff`: its player starts.
    pub mission: Option<PathBuf>,
    pub progress: LoadProgress,
}

#[derive(Resource)]
struct MatchLoadTask {
    task: Task<Result<Option<PreparedMatchReady>, String>>,
    request_id: u64,
    load_key: frame::LocalLoadKey,
    zone: String,
    progress: LoadProgress,
}

#[derive(Resource, Clone, Debug)]
pub struct MatchLoadAccepted {
    pub request_id: u64,
    pub load_key: frame::LocalLoadKey,
    pub zone: String,
    /// The zone file of a CoD Online map, whose bare name (`zone`) can name
    /// MW2's map of the same name: audio opens this one.
    pub codol_zone: Option<PathBuf>,
}

#[derive(Resource)]
pub struct PreparedMatchReady {
    pub request_id: u64,
    pub load_key: frame::LocalLoadKey,
    pub zone: String,
    pub prepared: PreparedMatch,
}

#[derive(Resource)]
pub struct PreparedMatchSound {
    pub load_key: frame::LocalLoadKey,
    pub zone: String,
    pub common_profile_id: u64,
    pub products_id: u64,
    pub sound: Result<asset_audio::SoundCatalog, String>,
}

fn start_match_load(
    mut commands: Commands,
    request: Option<Res<MatchLoadRequest>>,
    identity: Res<LaunchIdentity>,
    role: Res<frame::RuntimeRole>,
    busy: Option<Res<MatchLoadTask>>,
    retiring: Option<Res<frame::Retiring>>,
    abort: Option<Res<MatchLoadAbort>>,
    mut waiting_for_retirement: Local<Option<u64>>,
    mut inflight: ResMut<MatchLoadBusy>,
) {
    let Some(request) = request else {
        return;
    };
    if abort
        .as_ref()
        .is_some_and(|abort| abort.0 == request.request_id)
    {
        *waiting_for_retirement = None;
        commands.remove_resource::<MatchLoadRequest>();
        if busy.is_none() {
            inflight.0 = false;
        }
        diag::info!(
            World,
            "match load: abort request #{} before the walk started",
            request.request_id
        );
        return;
    }
    if busy.is_some() {
        return;
    }
    if retiring.as_ref().is_some_and(|retiring| retiring.busy()) {
        if *waiting_for_retirement != Some(request.request_id) {
            diag::info!(
                World,
                "match load: request #{} waits for retired resources",
                request.request_id
            );
            *waiting_for_retirement = Some(request.request_id);
        }
        return;
    }
    if *waiting_for_retirement == Some(request.request_id) {
        diag::info!(
            World,
            "match load: request #{} resumes after retirement",
            request.request_id
        );
    }
    *waiting_for_retirement = None;
    let zone_ff = request.zone_ff.clone();
    let codol_zone = zone_ff
        .as_ref()
        .ok()
        .filter(|path| {
            asset_transport::zone_game_for_path(path) == Some(asset_transport::ZoneGame::Codol)
        })
        .cloned();
    let common_mp = request.common_mp.clone();
    let mission = request.mission.clone();
    let progress = request.progress.clone();
    let request_id = request.request_id;
    let load_key = request.load_key;
    let zone = request.zone.clone();
    let zone_accepted = zone.clone();
    let cancel_handle = progress.clone();
    // The process outlives the overlay and every task this spawns: it is what
    // the table reads, what admission finishes, and what the bench still has
    // once the screen is gone.
    commands.insert_resource(MapLoadProcess::new(
        request_id,
        load_key,
        zone.clone(),
        cancel_handle.clone(),
    ));

    let games = crate::GamesRoot(identity.games_root.clone());
    let guest = *role == frame::RuntimeRole::Client;
    let task = crate::session_load::load_pool().spawn(async move {
        use crate::sandbox::{self, in_place, layout, share};

        let sandbox_name = layout::sandbox_map_name(&zone);
        let edit_zone = match (&zone_ff, zone.contains(':'), &sandbox_name) {
            (Ok(path), false, None) => match asset_transport::zone_game_for_path(path) {
                Some(game)
                    if game != asset_transport::ZoneGame::Iw4
                        && asset_transport::nx1_maps::map_stem(&zone).is_none() =>
                {
                    format!("{}:{zone}", game.prefix())
                }
                _ => zone.clone(),
            },
            _ => zone.clone(),
        };
        let shared_name = sandbox::shared_map_name(&edit_zone);
        let remote = match (guest, &shared_name) {
            (true, Some(name)) => share::fetch_for_match(load_key.match_key, name, &progress)?,
            _ => None,
        };
        if progress.is_canceled() {
            return Ok(None);
        }

        let local = remote.is_none();
        let mut map = match remote {
            Some(map) => map,
            None => match &sandbox_name {
                Some(name) => Some(layout::load_local(name, !guest).unwrap_or_else(|error| {
                    diag::warn!(World, "sandbox: {error}; using Flat Grass");
                    layout::flatgrass()
                })),
                None => in_place::wanted(&edit_zone),
            },
        };
        let (zone_ff, common_mp) = if sandbox_name.is_some() {
            let map = map
                .as_mut()
                .ok_or("The host did not publish this sandbox map")?;
            if local {
                // Includes the existing host override and the built-in map host rules.
                let host_override = std::env::var("JMOD_SANDBOX_HOST")
                    .ok()
                    .map(|host| host.trim().to_owned())
                    .filter(|host| !host.is_empty() && !sandbox::is_sandbox_zone(host));
                if let Some(host) = host_override {
                    map.host = host;
                }
            }
            let host = map.host.trim();
            if host.is_empty() || sandbox::is_sandbox_zone(host) {
                return Err(format!("Invalid sandbox base map: {host}"));
            }
            let path = asset_transport::find_zone_file(&games, host)?.path;
            let common = crate::find_runtime_common_mp(&games, &path)?.path;
            (Ok(path), Ok(common))
        } else {
            (zone_ff, common_mp)
        };
        if share::hosting()
            && let Some(name) = shared_name
        {
            share::serve_if_hosting();
            if let Err(error) = share::stage(load_key, name, map.as_ref()) {
                diag::warn!(World, "LAN map sharing: {error}");
            }
        }
        let mut wants = sandbox::library_wants(map.as_ref());
        if !wants.is_empty() {
            sandbox::skins::wait_for_indexes(|| progress.is_canceled());
        }
        let race = mission.as_deref().and_then(|zone| Some((zone, crate::snowrace::load(zone)?)));
        wants.extend(race.iter().flat_map(|(zone, race)| crate::snowrace::library_wants(zone, race)));
        sandbox::skins::set_library(wants);
        let attach_map = match load_prepared_match(zone_ff, common_mp, progress).await {
            MatchLoadOutcome::Ready(prepared) => prepared,
            MatchLoadOutcome::Canceled => return Ok(None),
        };
        let mut attach_map = attach_map;
        if let Some(mission) = &mission {
            // A mission without starts of its own keeps the level's.
            let starts = mission_starts(mission, attach_map.clip.as_deref());
            if !starts.is_empty() {
                attach_map.prepared_map.spawns = starts;
            }
            if let Some((_, race)) = &race {
                crate::snowrace::place_flags(&mut attach_map, race);
            }
        } else if let Some((origin, yaw)) =
            asset_transport::chosen_level_start(&requested_zone_name(&zone))
            && let Some(clip) = attach_map.clip.as_deref()
            && let Some(starts) = asset_world::chosen_start(clip, origin, yaw)
        {
            attach_map.prepared_map.spawns = starts;
        }
        let mut prepared = match (sandbox_name, map) {
            (Some(name), Some(map)) => sandbox::build_map(attach_map, name, map),
            (_, edits) => {
                let base = if asset_transport::nx1_maps::map_stem(&zone).is_some() {
                    crate::nx1_map::build(attach_map, &zone)?
                } else {
                    attach_map
                };
                match edits {
                    Some(map) => in_place::apply(base, &edit_zone, map),
                    None => base,
                }
            }
        };
        crate::nx1_map::dress_guests(&mut prepared);
        render_frame::roof_map::set(sandbox::roof::build(&prepared));
        crate::snowrace::set_current(race.map(|(_, race)| race));
        Ok(Some(PreparedMatchReady {
            prepared,
            request_id,
            load_key,
            zone,
        }))
    });
    inflight.0 = true;
    commands.insert_resource(MatchLoadAccepted {
        request_id,
        load_key,
        zone: zone_accepted.clone(),
        codol_zone,
    });
    commands.insert_resource(MatchLoadTask {
        task,
        request_id,
        load_key,
        zone: zone_accepted,
        progress: cancel_handle,
    });
    commands.remove_resource::<MatchLoadRequest>();
}

fn approve_map_load(
    mut commands: Commands,
    mut approved: MessageReader<MapLoadApproved>,
    mut failed: MessageWriter<MapLoadFailed>,
    identity: Res<LaunchIdentity>,
    abort: Option<Res<MatchLoadAbort>>,
) {
    for request in approved.read() {
        if abort
            .as_ref()
            .is_some_and(|abort| abort.0 == request.request_id)
        {
            diag::info!(
                World,
                "match load: abort approved request #{} (`{}`) — no walk",
                request.request_id,
                request.zone
            );
            continue;
        }
        let games = crate::GamesRoot(identity.games_root.clone());
        // A Spec Ops mission adds entities to another level's zone: that
        // level loads, under its own name, with the mission's starts.
        let (level, mission) = asset_transport::level_and_mission(&games, &request.zone);
        let found = crate::find_zone_file(&games, &level);
        let zone = found
            .as_ref()
            .map(|zone| zone.zone_name.clone())
            .unwrap_or_else(|_| request.zone.clone());
        remember_requested_zone(&zone, &request.zone);
        let zone_ff = found.map(|zone| zone.path);
        let common_mp = match &zone_ff {
            Ok(path) => crate::find_runtime_common_mp(&games, path).map(|zone| zone.path),
            Err(error) => Err(error.clone()),
        };
        let error = zone_ff
            .as_ref()
            .err()
            .or_else(|| common_mp.as_ref().err())
            .cloned();
        if let Some(error) = error.filter(|_| !crate::sandbox::is_sandbox_zone(&zone)) {
            failed.write(MapLoadFailed {
                request_id: request.request_id,
                load_key: request.load_key,
                zone,
                error,
            });
            continue;
        }
        // Its own state, never the live map's: tasks from the request before
        // this one still hold handles, and they must not land in these rows.
        let progress = LoadProgress::new(request.request_id);
        commands.insert_resource(MatchLoadRequest {
            request_id: request.request_id,
            load_key: request.load_key,
            zone,
            zone_ff,
            common_mp,
            mission,
            progress,
        });
    }
}

/// The player starts the Spec Ops mission in `zone_ff` places on its level.
pub(crate) fn mission_starts(
    zone_ff: &std::path::Path,
    clip: Option<&asset_world::ClipCollision>,
) -> Vec<asset_world::SpawnPoint> {
    let starts = crate::zone::open_zone_shared(zone_ff)
        .map_err(|error| error.to_string())
        .and_then(|image| {
            let text = asset_transport::mission_entity_text(&image.bytes).ok_or("no entity text")?;
            Ok(asset_world::level_start_spawns(text, clip))
        })
        .unwrap_or_else(|error| {
            diag::warn!(World, "spec ops mission {}: {error}", zone_ff.display());
            Vec::new()
        });
    diag::info!(World, "spec ops mission {}: {} starts of its own", zone_ff.display(), starts.len());
    starts
}

/// The name each loaded zone was asked for by (`mp_crash_tropical` ←
/// `codol:mp_crash_tropical`): a load goes on under the zone's bare name,
/// which for another game's map can name MW2's map instead.
static REQUESTED_ZONES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Records that `zone` was loaded by asking for `requested`.
pub fn remember_requested_zone(zone: &str, requested: &str) {
    let mut names = REQUESTED_ZONES.lock().unwrap_or_else(|e| e.into_inner());
    names.retain(|(bare, _)| bare != zone);
    if requested != zone {
        names.push((zone.to_owned(), requested.to_owned()));
    }
}

/// The name to ask for `zone` again by: the one its load was requested by,
/// such as `codol:mp_crash_tropical` for `mp_crash_tropical`.
pub fn requested_zone_name(zone: &str) -> String {
    REQUESTED_ZONES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(bare, _)| bare == zone)
        .map_or_else(|| zone.to_owned(), |(_, requested)| requested.clone())
}

/// The Black Ops 2 level asked for when `zone` loads, `t6:zm_transit_farm` for
/// `zm_transit` maybe.
pub(crate) fn bo2_level(zone: &str) -> String {
    let asked = requested_zone_name(zone).trim().to_ascii_lowercase();
    if asked.starts_with("t6:") { asked } else { format!("t6:{zone}") }
}

fn poll_match_load(
    mut commands: Commands,
    mut failed: MessageWriter<MapLoadFailed>,
    mut task: Option<ResMut<MatchLoadTask>>,
    mut inflight: ResMut<MatchLoadBusy>,
    abort: Option<Res<MatchLoadAbort>>,
) {
    let Some(task) = task.as_deref_mut() else {
        return;
    };

    if abort
        .as_ref()
        .is_some_and(|abort| abort.0 == task.request_id)
        && !task.progress.is_canceled()
    {
        task.progress.cancel();
        diag::info!(
            World,
            "match load: cancel in-flight walk request #{} — the walk returns at its next checkpoint",
            task.request_id
        );
    }
    let polled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        future::block_on(future::poll_once(&mut task.task))
    }));
    let outcome = match polled {
        Ok(None) => return,
        Ok(Some(outcome)) => outcome,
        Err(panic) => Err(walk_panic_failure(task, panic.as_ref())),
    };
    let request_id = task.request_id;
    let load_key = task.load_key;
    let zone = task.zone.clone();
    inflight.0 = false;
    commands.remove_resource::<MatchLoadTask>();
    commands.remove_resource::<MatchLoadAccepted>();
    if abort.as_ref().is_some_and(|abort| abort.0 == request_id) {
        return;
    }
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            diag::error!(World, "match load: `{zone}` failed: {error}");
            failed.write(MapLoadFailed {
                request_id,
                load_key,
                zone,
                error,
            });
            return;
        }
    };
    let Some(mut ready) = outcome else {
        diag::info!(
            World,
            "match load: walk request #{request_id} returned canceled — nothing prepared"
        );
        return;
    };
    if abort.is_some_and(|abort| abort.0 == ready.request_id) {
        diag::info!(
            World,
            "match load: discarded aborted walk request #{} (`{}`)",
            ready.request_id,
            ready.zone
        );
        return;
    }
    commands.insert_resource(PreparedMatchSound {
        load_key: ready.load_key,
        zone: ready.zone.clone(),
        common_profile_id: ready.prepared.materials.common_profile_id,
        products_id: ready.prepared.materials.products_id,
        sound: ready
            .prepared
            .sound
            .take()
            .unwrap_or_else(|| Err("the map zone never opened".to_owned())),
    });
    commands.insert_resource(ready);
}

fn walk_panic_failure(task: &MatchLoadTask, panic: &(dyn std::any::Any + Send)) -> String {
    let message = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message");
    diag::error!(
        World,
        "match load: walk request #{} (`{}`) panicked: {message} — reported as a failed map load",
        task.request_id,
        task.zone
    );
    format!("The load stopped on an internal error: {message}")
}

fn expire_match_load_abort(
    mut commands: Commands,
    abort: Option<Res<MatchLoadAbort>>,
    task: Option<Res<MatchLoadTask>>,
    request: Option<Res<MatchLoadRequest>>,
    ready: Option<Res<PreparedMatchReady>>,
) {
    if abort.is_none() {
        return;
    }
    if task.is_some() || request.is_some() || ready.is_some() {
        return;
    }
    commands.remove_resource::<MatchLoadAbort>();
}

pub fn register_match_load_systems(app: &mut App) {
    app.init_resource::<MatchLoadBusy>().add_systems(
        Update,
        (
            approve_map_load.in_set(MapLoadApproval),
            (
                start_match_load,
                poll_match_load.after(start_match_load),
                expire_match_load_abort.after(poll_match_load),
            )
                .in_set(MatchLoadDispatch)
                .after(MapLoadApproval),
        )
            .after(frame::SessionSwapApplied)
            .in_set(ClientSet::Load),
    );
}

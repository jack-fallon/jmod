//! Local Skate gameplay adapter. Rendering and match ownership remain in IW4L.
pub mod collision;
pub mod rails;
pub mod rig;
use bevy::prelude::*;
use frame::{AppScreen, SkateMode};
use skate_host::bridge::{CollisionBuilder, ControllerTransport, InputFrame, Pose, PreparedCollision, Session};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

enum Job {
    /// A new map's collision to swap into the session (map id, collision).
    Map(u64, Arc<assets::ClipCollision>),
    Activate(u64, Vec3, f32, f32),
    Step(u64, f32, InputFrame, f32),
    Suspend,
}
enum Reply {
    /// The map with this id is installed: the board can be used.
    Ready(u64),
    Activated(u64, Pose, u128),
    Pose(u64, Pose),
    Error(String),
}
#[derive(Resource, Default)]
struct Host {
    send: Option<mpsc::Sender<Job>>,
    receive: Option<Mutex<mpsc::Receiver<Reply>>>,
    clip: Option<Arc<assets::ClipCollision>>,
    /// Id of the map last sent to the worker; `Ready` for an older one is stale.
    map_id: u64,
    /// The worker failed on this map; it restarts on the next one.
    failed: bool,
    ready: bool,
    enter_requested: bool,
    activating: bool,
    epoch: u64,
    transport: ControllerTransport,
    previous_buttons: u16,
    input_suspended: bool,
    logged_tick: u64,
    /// The skater's state last published, to log each change.
    logged_state: String,
}

pub fn register(app: &mut App) {
    app.init_resource::<SkateMode>()
        .init_resource::<Host>()
        .add_systems(Startup, preload_assets)
        .add_systems(
            Update,
            (feed_host_pad, update)
                .chain()
                .after(frame::PresentedPublished)
                .before(crate::sync_camera_from_presented)
                .before(render_scene::GfxSceneAdd)
                .in_set(frame::ClientSet::Present),
        );
}

/// Starts the one Skate session at launch: the animation banks, graphs,
/// physics and skater take ~25 s and do not depend on the map, so they load
/// while the player is still in the menus. Each map then only swaps in its
/// own collision and rails (`Job::Map`).
fn preload_assets(mut mode: ResMut<SkateMode>, mut host: ResMut<Host>) {
    if std::env::var_os("JMOD_SKATE_ASSETS").is_none() {
        return;
    }
    mode.preload_pending = true;
    if let Err(e) = start_worker(&mut host) {
        diag::warn!(World, "Skate session: {e}");
        mode.preload_pending = false;
        mode.status = e;
    }
}

/// Skate's loading work (the session preload, each map's collision and
/// rails) runs in the background while the player is in a map: at normal
/// priority it took cores from the render thread (frame hitches 10-16 s after
/// spawning on big maps). It is boosted back to normal priority while that
/// cannot hurt or the player is waiting on it ([`set_boost`]): in the
/// background, with an uncapped frame rate, the preload took 42 s instead of
/// 25 and Terminal's collision 37 s. macOS only; elsewhere a no-op.
///
/// For threads that manage themselves (the rail probes): background unless
/// boosted. Returns whether it is boosted, for [`keep_pace`].
pub(crate) fn background_priority() -> bool {
    let boosted = BOOST.load(Ordering::Relaxed);
    set_qos(if boosted { QOS_CLASS_USER_INITIATED } else { QOS_CLASS_UTILITY });
    boosted
}

/// For long background loops, between steps: follow the boost as it comes
/// and goes (`boosted` is this thread's own note of where it is).
pub(crate) fn keep_pace(boosted: &mut bool) {
    if BOOST.load(Ordering::Relaxed) != *boosted {
        *boosted = background_priority();
    }
}

/// Back to normal priority: the worker steps the skater every frame once
/// the board is in use, and that must not lag.
fn foreground_priority() {
    set_qos(QOS_CLASS_USER_INITIATED);
}

/// The loading work runs at normal priority: in the main menu (nothing to
/// hitch) or while the player waits on the board.
static BOOST: AtomicBool = AtomicBool::new(false);

/// The worker thread and the override boosting it (macOS `pthread_t` /
/// `pthread_override_t` as integers; 0 = none). The worker itself stays at
/// background priority while it loads, since it cannot change in the middle
/// of a step; the override lifts it from outside. It clears both under this
/// lock before it exits, so no other thread overrides a thread that is gone.
static WORKER: Mutex<(usize, usize)> = Mutex::new((0, 0));

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn pthread_self() -> *mut std::ffi::c_void;
    fn pthread_override_qos_class_start_np(
        thread: *mut std::ffi::c_void,
        qos_class: u32,
        relative_priority: i32,
    ) -> *mut std::ffi::c_void;
    fn pthread_override_qos_class_end_np(over: *mut std::ffi::c_void) -> i32;
}

/// Boosts the loading work, or lets it fall back to the background.
fn set_boost(on: bool) {
    if BOOST.swap(on, Ordering::Relaxed) == on {
        return;
    }
    if let Ok(mut worker) = WORKER.lock() {
        if on {
            start_override(&mut worker);
        } else {
            end_override(&mut worker.1);
        }
    }
}

fn start_override(worker: &mut (usize, usize)) {
    #[cfg(target_os = "macos")]
    if worker.0 != 0 && worker.1 == 0 {
        // SAFETY: `worker.0` is the live worker thread: it clears the entry
        // under the `WORKER` lock, which the caller holds, before exiting.
        worker.1 = unsafe {
            pthread_override_qos_class_start_np(worker.0 as *mut _, QOS_CLASS_USER_INITIATED, 0)
        } as usize;
    }
}

fn end_override(over: &mut usize) {
    #[cfg(target_os = "macos")]
    if *over != 0 {
        // SAFETY: a live override from `start_override`, ended exactly once.
        unsafe {
            pthread_override_qos_class_end_np(*over as *mut _);
        }
    }
    *over = 0;
}

/// Registers the worker thread for [`set_boost`] while it lives, at
/// background priority (boosted at once if the boost is already on).
struct WorkerThread;

impl WorkerThread {
    fn register() -> Self {
        set_qos(QOS_CLASS_UTILITY);
        #[cfg(target_os = "macos")]
        if let Ok(mut worker) = WORKER.lock() {
            // SAFETY: returns the calling thread's handle; no other effect.
            worker.0 = unsafe { pthread_self() } as usize;
            if BOOST.load(Ordering::Relaxed) {
                start_override(&mut worker);
            }
        }
        Self
    }
}

impl Drop for WorkerThread {
    fn drop(&mut self) {
        if let Ok(mut worker) = WORKER.lock() {
            end_override(&mut worker.1);
            worker.0 = 0;
        }
    }
}

/// `QOS_CLASS_UTILITY` / `QOS_CLASS_USER_INITIATED` (macOS `sys/qos.h`).
const QOS_CLASS_UTILITY: u32 = 0x11;
const QOS_CLASS_USER_INITIATED: u32 = 0x19;

fn set_qos(_class: u32) {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        // SAFETY: changes only the calling thread's scheduling class.
        unsafe {
            pthread_set_qos_class_self_np(_class, 0);
        }
    }
}

/// Collision for the session before any map: a floor far below everything.
fn placeholder_floor() -> Vec<[[f32; 3]; 3]> {
    let (r, y) = (10.0, -1000.0);
    vec![
        [[-r, y, -r], [-r, y, r], [r, y, r]],
        [[-r, y, -r], [r, y, r], [r, y, -r]],
    ]
}

/// Blocks across either way of the skater that a Minecraft world's collision
/// covers, blocks up and down, and how far the skater goes before it is
/// rebuilt around them.
const BLOCK_RADIUS: i32 = 40;
const BLOCK_DEPTH: i32 = 20;
const BLOCK_RECENTRE: f32 = 14.0;

/// A Minecraft world's collision around map point `centre`, for Skate.
fn block_collision(builder: &CollisionBuilder, centre: Vec3) -> Result<(PreparedCollision, usize, usize), String> {
    let blocks: Vec<[Vec3; 3]> = sim::voxel::collision_triangles(centre.to_array(), BLOCK_RADIUS, BLOCK_DEPTH)
        .into_iter()
        .map(|t| t.map(Vec3::from_array))
        .collect();
    if blocks.is_empty() {
        return Err("no blocks around the skater yet".into());
    }
    // Block edges are lips like any map's: the same finder (map units, z up)
    // turns the drops around each block top into grind rails.
    let (found, _) = rails::find(&blocks);
    let rails: Vec<Vec<[f32; 3]>> = found
        .into_iter()
        .map(|rail| rail.into_iter().map(|p| collision::to_skate(p).to_array()).collect())
        .collect();
    let rail_n = rails.len();
    let triangles: Vec<[[f32; 3]; 3]> = blocks
        .into_iter()
        .map(|t| t.map(|p| collision::to_skate(p).to_array()))
        .collect();
    let n = triangles.len();
    Ok((builder.build(triangles, rails)?, n, rail_n))
}

/// The one retained session. Leaving skating only pauses this worker, and a
/// new map only replaces its collision: decoded animation banks, graphs, the
/// rig and the physics stay resident for the whole run.
fn start_worker(host: &mut Host) -> Result<(), String> {
    let root =
        std::env::var_os("JMOD_SKATE_ASSETS").ok_or("JMOD_SKATE_ASSETS is not configured")?;
    let (send, receive) = mpsc::channel();
    let (publish, results) = mpsc::channel();
    std::thread::Builder::new()
        .name("iw4l-skate".into())
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let _thread = WorkerThread::register();
            let result = (|| -> Result<(), String> {
                let start = std::time::Instant::now();
                let root = std::path::Path::new(&root);
                // The board and rig are derived from the converted skater on
                // first run (launcher), so they are checked here, off the
                // main thread, rather than at startup.
                rig::reference().ok_or("Skate rig.json could not be loaded")?;
                assets::bot_model::local_skate_board().ok_or("Skate board.json could not be loaded")?;
                Session::preload(root)?;
                let mut session = Session::new(root, placeholder_floor(), Vec::new(), [0., 0., 0.], 0.)?;
                diag::info!(World, "Skate session loaded in {}ms", start.elapsed().as_millis());
                // On a Minecraft world the collision streams: built around
                // the skater off this thread and swapped in as they move or
                // the blocks change.
                let builder = session.collision_builder();
                let (build_send, build_jobs) = mpsc::channel::<Vec3>();
                let (built_send, built) = mpsc::channel::<(u64, Vec3, Result<(PreparedCollision, usize, usize), String>)>();
                std::thread::Builder::new()
                    .name("iw4l-skate-blocks".into())
                    .spawn(move || {
                        while let Ok(mut centre) = build_jobs.recv() {
                            while let Ok(newer) = build_jobs.try_recv() {
                                centre = newer;
                            }
                            let revision = sim::voxel::revision();
                            let prepared = block_collision(&builder, centre);
                            if built_send.send((revision, centre, prepared)).is_err() {
                                break;
                            }
                        }
                    })
                    .map_err(|e| e.to_string())?;
                let mut blocks: Option<(u64, Vec3)> = None;
                let mut building = false;
                let mut requested = std::time::Instant::now();
                let mut skater_at: Option<Vec3> = None;
                let mut accumulated = 0.;
                let mut epoch = 0;
                // Where the skater last stood fine (Skate's space) and which
                // way it faced, to put it back after a failed step; and the
                // recent recoveries, to give up if it keeps failing.
                let mut last_good: Option<([f32; 3], f32)> = None;
                // This map's collision, kept to rebuild the session from if a
                // respawn cannot clear a broken state.
                let mut map_world: Option<(Vec<[[f32; 3]; 3]>, Vec<Vec<[f32; 3]>>)> = None;
                let mut recoveries: Vec<std::time::Instant> = Vec::new();
                while let Ok(job) = receive.recv() {
                    match job {
                        Job::Map(id, geometry) => {
                            set_qos(QOS_CLASS_UTILITY);
                            accumulated = 0.;
                            blocks = None;
                            skater_at = None;
                            let start = std::time::Instant::now();
                            let world = collision::extract(&geometry);
                            drop(geometry);
                            map_world = Some((world.triangles.clone(), world.rails.clone()));
                            let prepared = session.collision_builder().build(world.triangles, world.rails)?;
                            session.install_collision(prepared)?;
                            diag::info!(World, "Skate map collision ready in {}ms", start.elapsed().as_millis());
                            foreground_priority();
                            if publish.send(Reply::Ready(id)).is_err() {
                                break;
                            }
                        }
                        Job::Activate(new_epoch, spawn, yaw, aspect_ratio) => {
                            epoch = new_epoch;
                            accumulated = 0.;
                            let start = std::time::Instant::now();
                            session.set_aspect_ratio(aspect_ratio);
                            if sim::voxel::active() {
                                let revision = sim::voxel::revision();
                                let built_at = std::time::Instant::now();
                                match block_collision(&session.collision_builder(), spawn) {
                                    Ok((prepared, n, rails)) => {
                                        session.install_collision(prepared)?;
                                        blocks = Some((revision, spawn));
                                        diag::info!(
                                            World,
                                            "Skate: {n} block collision triangles and {rails} rails around the spawn in {}ms",
                                            built_at.elapsed().as_millis()
                                        );
                                    }
                                    Err(e) => diag::warn!(World, "Skate block collision: {e}"),
                                }
                                skater_at = Some(spawn);
                            }
                            let heading = yaw.to_radians() + std::f32::consts::FRAC_PI_2;
                            let p = session.activate(collision::to_skate(spawn).to_array(), heading)?;
                            last_good = Some((p.root.w_axis.truncate().to_array(), heading));
                            if publish
                                .send(Reply::Activated(epoch, p, start.elapsed().as_millis()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Job::Suspend => {
                            accumulated = 0.;
                            session.suspend_input();
                        }
                        Job::Step(request, dt, input, aspect_ratio) => {
                            if request != epoch {
                                continue;
                            }
                            if let Ok((revision, centre, prepared)) = built.try_recv() {
                                building = false;
                                match prepared {
                                    Ok((prepared, _, _)) => {
                                        session.install_collision(prepared)?;
                                        blocks = Some((revision, centre));
                                    }
                                    Err(e) => diag::warn!(World, "Skate block collision: {e}"),
                                }
                            }
                            if sim::voxel::active()
                                && !building
                                && let Some(at) = skater_at
                            {
                                let far = blocks.is_none_or(|(_, centre)| {
                                    let d = (at - centre) / sim::voxel::BLOCK;
                                    d.truncate().length() > BLOCK_RECENTRE || d.z.abs() > BLOCK_DEPTH as f32 * 0.5
                                });
                                let changed = blocks.is_some_and(|(revision, _)| revision != sim::voxel::revision())
                                    && requested.elapsed().as_secs_f32() > 0.25;
                                if (far || changed) && build_send.send(at).is_ok() {
                                    building = true;
                                    requested = std::time::Instant::now();
                                }
                            }
                            session.set_aspect_ratio(aspect_ratio);
                            session.collect(input, dt);
                            accumulated = (accumulated + dt).min(0.15);
                            let stepped = (|| -> Result<Option<Pose>, String> {
                                let mut advanced = false;
                                // The native camera can change the simulation period.
                                while accumulated >= session.period() {
                                    accumulated -= session.period();
                                    session.advance()?;
                                    advanced = true;
                                }
                                if !advanced {
                                    return Ok(None);
                                }
                                let p = session.pose();
                                if !p.root.is_finite() || p.bones.iter().any(|b| !b.is_finite()) || !p.velocity.is_finite() {
                                    return Err("Skate published a non-finite pose".into());
                                }
                                // `JMOD_SKATE_FAULT=<tick>[:rebuild]`: fail one step at
                                // that tick, to exercise the recovery (testing only).
                                if let Some((tick, _)) = injected_fault()
                                    && p.tick == tick
                                {
                                    return Err(format!("injected fault at tick {tick}"));
                                }
                                Ok(Some(p))
                            })();
                            let p = match stepped {
                                Ok(Some(p)) => {
                                    // Facing the way it rides (Skate's heading is
                                    // about y, 0 along +z).
                                    let heading = if p.velocity.length() > 0.5 {
                                        p.velocity.x.atan2(p.velocity.z)
                                    } else {
                                        last_good.map_or(0.0, |(_, h)| h)
                                    };
                                    last_good = Some((p.root.w_axis.truncate().to_array(), heading));
                                    p
                                }
                                Ok(None) => continue,
                                Err(e) => {
                                    // A step the port cannot finish (a non-finite
                                    // packet, an unported branch): put the skater
                                    // back where it last stood fine and ride on,
                                    // unless it keeps failing.
                                    let now = std::time::Instant::now();
                                    recoveries.retain(|t| now.duration_since(*t).as_secs_f32() < 3.0);
                                    recoveries.push(now);
                                    diag::warn!(World, "Skate recovered from: {e}");
                                    eprintln!("SKATE_RECOVERED {e}");
                                    let Some((at, heading)) = last_good.filter(|_| recoveries.len() <= 5) else {
                                        return Err(format!("{e} (kept failing after respawns)"));
                                    };
                                    accumulated = 0.;
                                    session.suspend_input();
                                    let at = [at[0], at[1] + 0.1, at[2]];
                                    let force_rebuild = injected_fault().is_some_and(|(_, rebuild)| rebuild);
                                    let started = std::time::Instant::now();
                                    match session.activate(at, heading) {
                                        Ok(p) if p.root.is_finite() && !force_rebuild => {
                                            diag::info!(World, "Skate respawned in {}ms", started.elapsed().as_millis());
                                            p
                                        }
                                        respawn => {
                                            // The state survived the respawn: a fresh
                                            // session on this map's collision.
                                            let why = respawn.err().unwrap_or_else(|| "non-finite after respawn".into());
                                            diag::warn!(World, "Skate rebuilding its session: {why}");
                                            eprintln!("SKATE_REBUILT {why}");
                                            let (triangles, rails) = map_world.clone().ok_or("no map collision to rebuild Skate on")?;
                                            session = Session::new(root, placeholder_floor(), Vec::new(), [0., 0., 0.], 0.)?;
                                            session.set_aspect_ratio(aspect_ratio);
                                            let prepared = session.collision_builder().build(triangles, rails)?;
                                            session.install_collision(prepared)?;
                                            let p = session.activate(at, heading)?;
                                            diag::info!(World, "Skate rebuilt in {}ms", started.elapsed().as_millis());
                                            p
                                        }
                                    }
                                }
                            };
                            skater_at = Some(collision::from_skate(p.root.w_axis.truncate()));
                            if publish.send(Reply::Pose(epoch, p)).is_err() {
                                break;
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = publish.send(Reply::Error(e));
            }
        })
        .map_err(|e| e.to_string())?;
    host.send = Some(send);
    host.receive = Some(Mutex::new(results));
    host.clip = None;
    host.ready = false;
    host.failed = false;
    Ok(())
}

/// `JMOD_SKATE_FAULT=<tick>[:rebuild]` (testing): the tick to fail a step at,
/// and whether its respawn should be treated as failed too.
fn injected_fault() -> Option<(u64, bool)> {
    static FAULT: std::sync::OnceLock<Option<(u64, bool)>> = std::sync::OnceLock::new();
    *FAULT.get_or_init(|| {
        let value = std::env::var("JMOD_SKATE_FAULT").ok()?;
        let (tick, rest) = value.split_once(':').map_or((value.as_str(), ""), |(t, r)| (t, r));
        Some((tick.parse().ok()?, rest == "rebuild"))
    })
}

fn stop(host: &mut Host, mode: &mut SkateMode, authority: &mut net::AuthorityWorld) {
    authority
        .0
        .set_external_motion(sim::ClientId(mode.client), false);
    host.enter_requested = false;
    host.activating = false;
    host.epoch = host.epoch.wrapping_add(1);
    if let Some(send) = &host.send {
        let _ = send.send(Job::Suspend);
    }
    mode.active = false;
    mode.entering = false;
    mode.camera = None;
    mode.bones.clear();
    mode.status.clear();
    diag::info!(World, "Skate mode stopped; map session retained");
}

fn present(mode: &mut SkateMode, p: Pose, authority: &mut net::AuthorityWorld) {
    let b = collision::basis();
    let mut root = b * p.root * b.inverse();
    root.w_axis = collision::from_skate(p.root.w_axis.truncate()).extend(1.);
    mode.root = root;
    mode.bones = p.bones;
    mode.names = p.names;
    mode.tick = p.tick;
    mode.status = p.state;
    mode.camera = p.camera.map(|(position, basis, fov)| {
        (
            Transform::from_translation(collision::from_skate(position)).looking_to(
                b.transform_vector3(basis.z_axis).normalize(),
                b.transform_vector3(basis.y_axis).normalize(),
            ),
            fov,
        )
    });
    authority.0.set_origin(
        sim::ClientId(mode.client),
        root.w_axis.truncate().to_array(),
    );
}

fn update(
    time: Res<Time>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    screen: Res<AppScreen>,
    local: Res<net::LocalPresentClient>,
    presented: Res<net::PresentedSnapshot>,
    clip: Res<crate::DynEntPhysClip>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    mut mode: ResMut<SkateMode>,
    mut host: ResMut<Host>,
) {
    set_boost(matches!(*screen, AppScreen::MainMenu | AppScreen::Loading) || (host.enter_requested && !host.ready));
    let Some(authority) = authority.as_deref_mut() else {
        return;
    };
    let aspect_ratio = windows
        .single()
        .map(|w| w.width() / w.height().max(1.))
        .unwrap_or(16. / 9.);
    let ps = presented.player(local.0);
    let alive = ps.is_some_and(|p| p.pm_type == 0) && *screen == AppScreen::InGame;
    let same_map = host
        .clip
        .as_ref()
        .is_none_or(|a| clip.0.as_ref().is_some_and(|b| Arc::ptr_eq(a, b)));
    if (mode.active || host.enter_requested || host.activating) && (!alive || !same_map) {
        stop(&mut host, &mut mode, authority);
    }
    // A new map (or the first): swap its collision into the session, which
    // keeps loading in the background from map preparation on, so choosing
    // the board later rarely waits.
    if let Some(geometry) = clip.0.clone().filter(|_| !same_map || host.clip.is_none())
        && std::env::var_os("JMOD_SKATE_ASSETS").is_some()
    {
        host.clip = Some(geometry.clone());
        host.ready = false;
        mode.preloaded = false;
        mode.preload_pending = true;
        mode.status.clear();
        if host.send.is_none() && host.failed {
            // The worker died on an earlier map: one fresh start per map.
            if let Err(e) = start_worker(&mut host) {
                diag::warn!(World, "Skate session: {e}");
                mode.preload_pending = false;
                mode.status = e;
            }
            host.clip = Some(geometry.clone());
        }
        host.map_id = host.map_id.wrapping_add(1);
        if let Some(send) = &host.send {
            let _ = send.send(Job::Map(host.map_id, geometry));
        }
    }
    let input = host.transport.poll();
    mode.controller = input.controller();
    let buttons = input.buttons();
    if mode.active && buttons & 0x10 != 0 && host.previous_buttons & 0x10 == 0 {
        mode.pause_requested = true;
    }
    host.previous_buttons = buttons;

    let mut replies = Vec::new();
    if let Some(receiver) = &host.receive {
        let receiver = receiver.lock().unwrap();
        loop {
            match receiver.try_recv() {
                Ok(reply) => replies.push(reply),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    replies.push(Reply::Error("Skate worker disconnected".into()));
                    break;
                }
            }
        }
    }
    for reply in replies {
        match reply {
            Reply::Ready(id) if id == host.map_id => {
                host.ready = true;
                mode.preloaded = true;
                mode.preload_pending = false;
                diag::info!(World, "Skate ready before toggle");
            }
            Reply::Activated(epoch, p, ms) if epoch == host.epoch && host.activating && alive => {
                host.activating = false;
                mode.entering = false;
                mode.active = true;
                host.input_suspended = false;
                authority.0.set_external_motion(local.0, true);
                present(&mut mode, p, authority);
                diag::info!(World, "Skate activation from retained session: {ms}ms");
            }
            Reply::Pose(epoch, p) if epoch == host.epoch && mode.active => {
                if p.state != host.logged_state {
                    diag::info!(World, "Skate state {} -> {} (tick {})", host.logged_state, p.state, p.tick);
                    host.logged_state = p.state.clone();
                }
                if p.tick / 120 != host.logged_tick / 120 {
                    diag::info!(
                        World,
                        "Skate tick={} speed={:.2} state={}",
                        p.tick,
                        p.velocity.length(),
                        p.state
                    );
                    host.logged_tick = p.tick;
                }
                present(&mut mode, p, authority);
            }
            Reply::Error(e) => {
                stop(&mut host, &mut mode, authority);
                host.send = None;
                host.receive = None;
                host.ready = false;
                host.failed = true;
                mode.preloaded = false;
                mode.preload_pending = false;
                diag::warn!(World, "Skate stopped: {e}");
                mode.status = e;
                return;
            }
            _ => {}
        }
    }
    if std::mem::take(&mut mode.toggle_requested) && alive {
        if mode.active || host.enter_requested || host.activating {
            stop(&mut host, &mut mode, authority);
            return;
        }
        if host.send.is_none() {
            diag::warn!(World, "Skate session unavailable: {}", mode.status);
            return;
        }
        host.enter_requested = true;
        mode.entering = true;
        mode.client = local.0.0;
    }
    if host.enter_requested
        && host.ready
        && let Some(ps) = ps.filter(|_| alive)
    {
        host.epoch = host.epoch.wrapping_add(1);
        host.enter_requested = false;
        host.activating = true;
        if let Some(send) = &host.send {
            let _ = send.send(Job::Activate(
                host.epoch,
                Vec3::from_array(ps.origin) + Vec3::Z * 2.,
                ps.viewangles[1],
                aspect_ratio,
            ));
        }
    }
    if !mode.active {
        return;
    }
    if mode.input_blocked || mode.pause_requested {
        if !host.input_suspended {
            if let Some(send) = &host.send {
                let _ = send.send(Job::Suspend);
            }
        }
        host.input_suspended = true;
        return;
    }
    host.input_suspended = false;
    if let Some(send) = &host.send {
        if send
            .send(Job::Step(
                host.epoch,
                time.delta_secs().min(0.1),
                input,
                aspect_ratio,
            ))
            .is_err()
        {
            stop(&mut host, &mut mode, authority);
        }
    }
}

/// macOS (and other non-XInput) hosts: hand the Skate engine IW4L's own pad
/// (GameController) in XInput layout, with a keyboard fallback:
/// W push, S brake, A/D steer, arrows = right stick (Down then Up ollies),
/// Q/E grabs.
fn feed_host_pad(
    native: Res<frame::NativeGamepadInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mode: ResMut<SkateMode>,
) {
    use frame::gamepad as g;
    let mut buttons = 0u16;
    let mut triggers = [0u8; 2];
    let mut left = [0i16; 2];
    let mut right = [0i16; 2];
    if native.connected {
        for (from, to) in [
            (g::GAMEPAD_SOUTH, 0x1000u16),
            (g::GAMEPAD_EAST, 0x2000),
            (g::GAMEPAD_WEST, 0x4000),
            (g::GAMEPAD_NORTH, 0x8000),
            (g::GAMEPAD_LEFT_SHOULDER, 0x0100),
            (g::GAMEPAD_RIGHT_SHOULDER, 0x0200),
            (g::GAMEPAD_SELECT, 0x0020),
            (g::GAMEPAD_START, 0x0010),
            (g::GAMEPAD_LEFT_THUMB, 0x0040),
            (g::GAMEPAD_RIGHT_THUMB, 0x0080),
            (g::GAMEPAD_DPAD_UP, 0x0001),
            (g::GAMEPAD_DPAD_DOWN, 0x0002),
            (g::GAMEPAD_DPAD_LEFT, 0x0004),
            (g::GAMEPAD_DPAD_RIGHT, 0x0008),
        ] {
            if native.buttons & from != 0 {
                buttons |= to;
            }
        }
        if native.buttons & g::GAMEPAD_LEFT_TRIGGER != 0 {
            triggers[0] = 255;
        }
        if native.buttons & g::GAMEPAD_RIGHT_TRIGGER != 0 {
            triggers[1] = 255;
        }
        let axis = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        left = native.move_axis.map(axis);
        right = native.look_axis.map(axis);
    }
    let key = |k: KeyCode| keys.pressed(k);
    let axis = |neg: KeyCode, pos: KeyCode| (i16::from(key(pos)) - i16::from(key(neg))) * 32767;
    if key(KeyCode::KeyW) {
        buttons |= 0x1000;
    }
    if key(KeyCode::KeyS) {
        buttons |= 0x2000;
    }
    let steer = axis(KeyCode::KeyA, KeyCode::KeyD);
    if steer != 0 {
        left[0] = steer;
    }
    let (rx, ry) = (
        axis(KeyCode::ArrowLeft, KeyCode::ArrowRight),
        axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
    );
    if rx != 0 || ry != 0 {
        right = [rx, ry];
    }
    if key(KeyCode::KeyQ) {
        triggers[0] = 255;
    }
    if key(KeyCode::KeyE) {
        triggers[1] = 255;
    }
    if let Some((held, [lx, ly, rx, ry])) = mode.script_pad {
        buttons |= held;
        left = [lx, ly];
        right = [rx, ry];
    }
    let unit = |v: [i16; 2]| v.map(|a| f32::from(a) / 32767.0);
    mode.sticks = [unit(left), unit(right)];
    // A pad is always reported so the keyboard works without a controller.
    skate_host::set_host_pad(Some((buttons, triggers, left, right)));
}

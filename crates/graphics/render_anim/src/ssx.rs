//! SSX snowboarding (`ssx`): SSX (2012)'s rider physics, decoded from the
//! game by Project Avalanche (`ssx/`, MIT), riding the map's own collision.
//!
//! Like Skate and the vehicles it runs on the client that hosts the match:
//! the player goes under external motion and is put where the rider is each
//! frame, the soldier is drawn standing on a board, and the camera chases.
//!
//! The riding tuning (SSX's `anim_all.cba`: carving, air, landing, tricks,
//! surfaces) comes from the player's own SSX (2012) Xbox 360 files: the
//! folder holding `cache0.big` (`JMOD_SSX_DISC`). It is unpacked once into
//! `Data/ssx/`. Nothing of the game ships with jmod.
//!
//! The map's player collision (the triangles Skate rides, `skate::collision`)
//! becomes SSX's collision world, in SSX's frame (y up, metres) and at its
//! 30 Hz tick, on a background thread when a map loads or the first time
//! SSX is asked for.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bevy::prelude::*;
use frame::{AppScreen, SsxMode};
use ssx_physics::collision::CollisionWorld;
use ssx_physics::rider::{Input, RideState, RiderState, World};
use ssx_physics::tricks::TrickInput;

use crate::skate::collision::{from_skate, to_skate, triangles};

pub fn register(app: &mut App) {
    app.init_resource::<SsxMode>().add_systems(
        Update,
        update
            .after(crate::style_cam::Gear)
            .after(crate::gear_view::GearCamera)
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .before(render_scene::GfxSceneAdd)
            .in_set(frame::ClientSet::Present),
    );
}

/// The archive and member holding SSX's riding tuning, and where it goes.
const TUNING_ARCHIVE: &str = "cache0";
const TUNING_MEMBER: &str = "data/common/anim/anim_all.cba";
/// SSX's tick: 30 steps a second, each counted as 2 of its 60 Hz ticks.
const STEP_SECONDS: f32 = 1.0 / ssx_physics::SIM_HZ;
/// Metres per tick to km/h.
const KMH: f32 = 216.0;
/// Most triangles in one collision cluster (each keeps its own three
/// corners; SSX indexes a cluster's corners with a byte).
const CLUSTER_TRIANGLES: usize = 85;
/// A rider stood still on the flat gets a push this fast (m/tick) on tuck,
/// so a run can start anywhere.
const PUSH: f32 = 0.06;
/// Third-person camera distance, and how long the mouse is left alone before
/// it swings back behind the board (s), and how fast (per s).
const CAMERA_RANGE: f32 = 130.0;
const FOLLOW_AFTER: f32 = 0.8;
const FOLLOW_RATE: f32 = 2.5;
const ANGLE2SHORT: f32 = 65536.0 / 360.0;
/// How far below the lowest point of the collision the rider is lost (m).
const LOST_BELOW: f32 = 200.0;

/// SSX's tuning, read once per run.
struct Tuning {
    tuning: ssx_physics::character::Tuning,
    props: ssx_physics::character::ResolvedCharacterProperties,
}

/// Where the user's SSX files are, from `JMOD_SSX_DISC`.
fn disc_folder() -> Option<PathBuf> {
    std::env::var_os("JMOD_SSX_DISC").map(PathBuf::from).filter(|p| p.join("cache0.big").is_file())
}

/// `Data/ssx`: SSX's files unpacked as SSX's own tools lay them out
/// (`<archive>/<member>`).
fn data_root() -> PathBuf {
    diag::home::data().join("ssx")
}

/// Unpacks one member of a `.big` archive of the disc into `root`, unless
/// it is there already.
fn unpack(disc: &Path, archive: &str, member: &str, root: &Path) -> Result<(), String> {
    let out = root.join(archive).join(member);
    if out.is_file() {
        return Ok(());
    }
    let path = disc.join(format!("{archive}.big"));
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let big = ssx_formats::big::BigArchive::parse(&data).map_err(|e| format!("{archive}.big: {e}"))?;
    let entry = big.find(member).ok_or_else(|| format!("{member} is not in {archive}.big"))?;
    let stored = big.member(&data, entry).map_err(|e| format!("{member}: {e}"))?;
    let bytes = ssx_formats::chunk::decompress_if_needed(&stored).map_err(|e| format!("{member}: {e}"))?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    diag::info!(World, "ssx: unpacked {archive}/{member} ({} bytes)", bytes.len());
    Ok(())
}

fn load_tuning() -> Result<Tuning, String> {
    let disc = disc_folder().ok_or(
        "SSX needs your own SSX (2012) Xbox 360 files: set JMOD_SSX_DISC to the folder with cache0.big",
    )?;
    let root = data_root();
    unpack(&disc, TUNING_ARCHIVE, TUNING_MEMBER, &root)?;
    let bundle = ssx_physics::tuning::load(&root).map_err(|e| format!("SSX tuning: {e:#}"))?;
    let tuning = ssx_physics::character::Tuning::load(&bundle).map_err(|e| format!("SSX tuning: {e:#}"))?;
    let props = tuning
        .resolve(ssx_physics::character::DEFAULT_GEAR_MIX)
        .map_err(|e| format!("SSX rider: {e:#}"))?;
    Ok(Tuning { tuning, props })
}

fn tuning() -> &'static Result<Tuning, String> {
    static TUNING: OnceLock<Result<Tuning, String>> = OnceLock::new();
    TUNING.get_or_init(load_tuning)
}

/// SSX's world for one map: its collision, built from the map's player
/// collision, with SSX's tuning.
fn build_world(clip: &assets::ClipCollision) -> Result<(World, f32), String> {
    let started = std::time::Instant::now();
    let Tuning { tuning, props } = tuning().as_ref().map_err(Clone::clone)?;
    let mut triangles: Vec<[Vec3; 3]> = triangles(clip)
        .into_iter()
        .map(|t| t.map(to_skate))
        .collect();
    // SSX's rays hit a face only from its front: floors must face up. Take
    // whichever winding makes most of the flat faces floors.
    let (mut up, mut down) = (0usize, 0usize);
    for [a, b, c] in &triangles {
        let n = (*b - *a).cross(*c - *a).normalize_or_zero();
        up += usize::from(n.y > 0.7);
        down += usize::from(n.y < -0.7);
    }
    if down > up {
        for t in &mut triangles {
            t.swap(1, 2);
        }
    }
    diag::info!(World, "ssx: {up} faces up, {down} down{}", if down > up { " (flipped)" } else { "" });
    let mut collision = CollisionWorld::default();
    let mut lowest = f32::INFINITY;
    for chunk in triangles.chunks(CLUSTER_TRIANGLES) {
        let mut vertices = Vec::with_capacity(chunk.len() * 3);
        let mut indices = Vec::with_capacity(chunk.len());
        for tri in chunk {
            let base = vertices.len() as u8;
            for &p in tri {
                lowest = lowest.min(p.y);
                vertices.push(ssx_physics::Vec3::new(p.x, p.y, p.z));
            }
            indices.push([base, base + 1, base + 2]);
        }
        collision.push_cluster(&vertices, None, None, &indices, 0, 0);
    }
    collision.finish();
    diag::info!(
        World,
        "ssx: {} map triangles in {} clusters in {}ms",
        triangles.len(),
        collision.clusters.len(),
        started.elapsed().as_millis()
    );
    if std::env::var_os("JMOD_SSX_SCAN").is_some() {
        scan_heights(&collision);
    }
    let world = World {
        collision,
        tuning: tuning.clone(),
        props: props.clone(),
        starts: Vec::new(),
        triggers: Default::default(),
        events: Vec::new(),
        end_locator: None,
        survival: Default::default(),
        switches: ssx_assets::career::switches::RuleSwitches::OFF,
    };
    Ok((world, lowest))
}

/// The map's SSX world, built in the background.
#[derive(Default)]
enum Built {
    #[default]
    None,
    Building,
    Ready(Arc<(World, f32)>),
    Failed(String),
}

#[derive(Default)]
struct Host {
    /// The map collision the world was built from.
    clip: Option<Arc<assets::ClipCollision>>,
    built: Arc<Mutex<Built>>,
    rider: Option<Ride>,
    /// Asked to ride while the world was still building.
    waiting: bool,
    pose_set: bool,
    camera_set: bool,
    /// The view's FOV, roll and speed lines are ours.
    style_set: bool,
    /// The main menu's SSX: the map collision before it asked, so the
    /// start waits for the map it loads.
    launch_from: Option<Option<Arc<assets::ClipCollision>>>,
}

struct Ride {
    state: RiderState,
    /// The rider before the last step, for drawing between steps.
    previous: RiderState,
    /// Seconds of the next step already passed.
    pending: f32,
    /// Where the player was last put; anywhere else means death or a
    /// teleport, which ends the ride.
    placed: [f32; 3],
    look_written: [i32; 3],
    look_idle: f32,
    /// The trick under way and the last one done (debug panel).
    trick_seen: String,
    last_trick: String,
    /// Stick input this frame (debug panel).
    input: Input,
    tricks: TrickInput,
    /// The jump under way, for the trick callouts.
    air: Option<AirRun>,
    /// Landing feedback: FOV punch (degrees) and roll wobble, easing out.
    punch: f32,
    wobble: f32,
    wobble_t: f32,
}

/// One jump: what the rider has done since leaving the ground.
#[derive(Default)]
struct AirRun {
    spin0: f32,
    flip0: f32,
    /// Half turns already sounded.
    half_spins: i32,
    half_flips: i32,
    grabs: Vec<String>,
    seconds: f32,
}

impl AirRun {
    fn spin_deg(&self, s: &RiderState) -> f32 {
        (s.air.spin.angle - self.spin0).to_degrees()
    }
    fn flip_deg(&self, s: &RiderState) -> f32 {
        (s.air.flip.angle - self.flip0).to_degrees()
    }
    /// The trick as called out: "540 · BACKFLIP · INDY".
    fn name(&self, s: &RiderState) -> String {
        let mut parts = Vec::new();
        let spin = (self.spin_deg(s).abs() / 180.0).round() as i32 * 180;
        if spin >= 180 {
            parts.push(spin.to_string());
        }
        let flip = self.flip_deg(s);
        let flips = (flip.abs() / 360.0 + 0.25).floor() as i32;
        if flips >= 1 {
            let kind = if flip > 0.0 { "BACKFLIP" } else { "FRONTFLIP" };
            parts.push(match flips {
                1 => kind.to_owned(),
                2 => format!("DOUBLE {kind}"),
                3 => format!("TRIPLE {kind}"),
                n => format!("{n}x {kind}"),
            });
        }
        parts.extend(self.grabs.iter().cloned());
        parts.join(" \u{b7} ")
    }
    /// Points for it: spins, flips, grabs, and hang time.
    fn score(&self, s: &RiderState) -> u32 {
        let spin = (self.spin_deg(s).abs() / 180.0).round();
        let flips = (self.flip_deg(s).abs() / 360.0 + 0.25).floor();
        let base = spin * 150.0 + flips * 400.0 + self.grabs.len() as f32 * 200.0;
        (base * (1.0 + self.seconds * 0.5)).round() as u32
    }
}

/// "FlyingSquirrel" -> "FLYING SQUIRREL".
fn trick_label(t: ssx_physics::tricks::TrickType) -> String {
    let mut out = String::new();
    for (i, c) in format!("{t:?}").chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

/// Points from which a landing is a big one (the bigger sound and punch).
const BIG_TRICK: u32 = 1500;
/// Landing FOV punch, degrees; the speed FOV and speed lines.
const LAND_PUNCH: f32 = 7.0;
const FOV_START_KMH: f32 = 60.0;
const FOV_FULL_KMH: f32 = 140.0;
const FOV_SPEED_ADD: f32 = 12.0;
const BOOST_FOV_ADD: f32 = 6.0;

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    screen: Res<AppScreen>,
    local: Res<net::LocalPresentClient>,
    clip: Res<crate::DynEntPhysClip>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    mut look: ResMut<net::LookState>,
    keys: Res<ButtonInput<KeyCode>>,
    pad: Res<frame::NativeGamepadInput>,
    mut extras: ResMut<frame::ViewExtras>,
    mut mode: ResMut<SsxMode>,
    mut host: Local<Host>,
    mut sounds: MessageWriter<frame::UiPlaySound>,
) {
    let toggle = std::mem::take(&mut mode.toggle_requested);
    // A new map: build its SSX world once SSX has been asked for.
    let same_map = match (&host.clip, &clip.0) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !same_map {
        host.clip = clip.0.clone();
        host.built = Arc::new(Mutex::new(Built::None));
        host.waiting = false;
        if host.rider.is_some() {
            end(&mut *host, &mut mode, &mut extras, authority.as_deref_mut(), local.0);
        }
        mode.hud.clear();
    }
    if !mode.launch {
        host.launch_from = None;
    } else if host.launch_from.is_none() {
        host.launch_from = Some(host.clip.clone()).filter(|_| same_map);
    }
    let Some(authority) = authority.as_deref_mut() else {
        if host.rider.is_some() || host.pose_set {
            end(&mut *host, &mut mode, &mut extras, None, local.0);
        }
        return;
    };
    let id = local.0;
    let ps = authority.0.player(id).copied();
    let alive = ps.is_some_and(|p| p.pm_type == 0) && *screen == AppScreen::InGame;
    let moved = host.rider.as_ref().is_some_and(|r| ps.is_none_or(|ps| distance(ps.origin, r.placed) > 96.0));
    if host.rider.is_some() && (toggle || !alive || moved) {
        end(&mut *host, &mut mode, &mut extras, Some(authority), id);
        mode.status = "Off the board".into();
        return;
    }
    // The main menu's SSX: to the top of the run, facing down it.
    if mode.launch
        && alive
        && let Some(ps) = ps
        && let Some(from) = &host.launch_from
        && let Some(clip) = &host.clip
        && from.as_ref().is_none_or(|from| !Arc::ptr_eq(from, clip))
    {
        mode.launch = false;
        host.launch_from = None;
        let zone = frame::SSX_MENU_ZONE.trim_start_matches("iw4:");
        if let Some(run) = frame::SSX_RUNS.iter().find(|run| run.zone == zone) {
            authority.0.set_origin(id, run.origin);
            authority.0.set_velocity(id, [0.0; 3]);
            look.angles[0] = ((12.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
            look.angles[1] = ((run.yaw - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
            host.waiting = true;
            diag::info!(World, "ssx: the menu's run on {zone}");
        }
        return;
    }
    if toggle && host.rider.is_none() {
        mode.hud.clear();
        if host.waiting {
            host.waiting = false;
            mode.status = "Off the board".into();
        } else {
            host.waiting = true;
        }
    }
    if host.waiting {
        mode.hud = "SSX | Loading...".into();
    }

    // Start the map's world the first time it is wanted.
    if host.waiting && matches!(*host.built.lock().expect("ssx world"), Built::None) {
        match host.clip.clone() {
            Some(geometry) => {
                *host.built.lock().expect("ssx world") = Built::Building;
                let built = host.built.clone();
                mode.status = "Loading SSX…".into();
                std::thread::Builder::new()
                    .name("ssx-world".into())
                    .spawn(move || {
                        let result = build_world(&geometry);
                        *built.lock().expect("ssx world") = match result {
                            Ok(world) => Built::Ready(Arc::new(world)),
                            Err(e) => Built::Failed(e),
                        };
                    })
                    .map_err(|e| diag::warn!(World, "ssx: no thread: {e}"))
                    .ok();
            }
            None => {
                host.waiting = false;
                mode.status = "SSX: this map has no collision to ride".into();
                mode.hud = mode.status.clone();
            }
        }
    }
    let (world, failed) = match &*host.built.lock().expect("ssx world") {
        Built::Ready(world) => (Some(world.clone()), None),
        Built::Failed(e) => (None, Some(e.clone())),
        _ => (None, None),
    };
    if let Some(e) = failed
        && host.waiting
    {
        diag::warn!(World, "ssx: {e}");
        mode.hud = format!("SSX | {e}");
        mode.status = e;
        host.waiting = false;
    }

    // On the board.
    if host.waiting
        && let Some(world) = &world
        && let Some(ps) = ps.filter(|_| alive)
    {
        host.waiting = false;
        let yaw = ps.viewangles[1].to_radians();
        let heading = to_skate(Vec3::new(yaw.cos(), yaw.sin(), 0.0)) / 0.0254;
        let at = to_skate(Vec3::from_array(ps.origin) + Vec3::Z * 24.0);
        match RiderState::spawn(&world.0, sv(at), sv(heading)) {
            Some(mut state) => {
                let v = to_skate(Vec3::from_array(ps.velocity)) / ssx_physics::SIM_HZ / 2.0;
                state.velocity = sv(v);
                state.traj_velocity = state.velocity;
                diag::info!(World, "ssx: on the board at {:?}", ps.origin.map(f32::round));
                look.angles[0] = ((15.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
                host.rider = Some(Ride {
                    previous: state.clone(),
                    state,
                    pending: 0.0,
                    placed: ps.origin,
                    look_written: look.angles,
                    look_idle: 0.0,
                    trick_seen: String::new(),
                    last_trick: String::new(),
                    input: Input::default(),
                    tricks: TrickInput::default(),
                    air: None,
                    punch: 0.0,
                    wobble: 0.0,
                    wobble_t: 0.0,
                });
                authority.0.set_external_motion(id, true);
                mode.status =
                    "SSX: W tuck, S brake, A/D carve, Space hold and let go to jump, Shift boost, arrows tricks, Q/E grab".into();
            }
            None => {
                mode.status = "SSX: no ground under you to ride".into();
                mode.hud = mode.status.clone();
            }
        }
    }
    let Some(ride) = host.rider.as_mut() else {
        mode.active = false;
        return;
    };
    let Some((world, lowest)) = world.as_deref() else {
        return;
    };

    // Controls.
    let script = |name: &str| mode.script_keys.iter().any(|k| k == name);
    let free = !mode.input_blocked;
    let key = |k: KeyCode| free && keys.pressed(k);
    let axis = |neg: bool, pos: bool| f32::from(u8::from(pos)) - f32::from(u8::from(neg));
    let stick = if free { pad.move_axis } else { [0.0; 2] };
    let right = if free { pad.look_axis } else { [0.0; 2] };
    let held = |bit: u32| free && pad.buttons & bit != 0;
    let input = Input {
        steer: (axis(key(KeyCode::KeyA) || script("left"), key(KeyCode::KeyD) || script("right")) + stick[0])
            .clamp(-1.0, 1.0),
        tuck: (f32::from(u8::from(key(KeyCode::KeyW) || script("tuck"))) + stick[1].max(0.0)).min(1.0),
        brake: (f32::from(u8::from(key(KeyCode::KeyS) || script("brake"))) + (-stick[1]).max(0.0)).min(1.0),
        jump: key(KeyCode::Space) || script("jump") || held(frame::GAMEPAD_SOUTH),
        ..Input::default()
    };
    let tricks = TrickInput {
        right_stick: ssx_physics::Vec2::new(
            (axis(key(KeyCode::ArrowLeft), key(KeyCode::ArrowRight)) + right[0]).clamp(-1.0, 1.0),
            (axis(key(KeyCode::ArrowDown), key(KeyCode::ArrowUp)) + right[1]).clamp(-1.0, 1.0),
        ),
        // SSX's standard controls: the right trigger boosts on the ground
        // and tweaks a grab in the air; both triggers, the signature.
        tweak: key(KeyCode::ShiftLeft) || script("boost") || held(frame::GAMEPAD_RIGHT_TRIGGER),
        signature: key(KeyCode::KeyQ)
            || (held(frame::GAMEPAD_LEFT_TRIGGER) && held(frame::GAMEPAD_RIGHT_TRIGGER)),
        ..TrickInput::default()
    };
    if input.tuck > 0.5 && !ride.state.in_air() && ride.state.speed() < PUSH {
        // Stood still: a push to get going.
        ride.state.velocity = ride.state.heading * PUSH;
        ride.state.traj_velocity = ride.state.velocity;
        ride.state.stopped = false;
    }

    // SSX's fixed steps, as many as the frame covers.
    ride.input = input;
    ride.tricks = tricks;
    ride.pending += time.delta_secs().min(0.1);
    while ride.pending >= STEP_SECONDS {
        ride.pending -= STEP_SECONDS;
        ride.previous = ride.state.clone();
        ssx_physics::rider::step_with(&mut ride.state, world, &input, &tricks, ssx_physics::DT_TICKS);
    }
    // The last trick finished, for the debug panel.
    let t = &ride.state.tricks;
    if t.is_tricking && t.trick_type_locked != ssx_physics::tricks::TrickType::None {
        ride.trick_seen = format!("{:?}", t.trick_type_locked);
    } else if !ride.trick_seen.is_empty() && !t.is_tricking {
        ride.last_trick = std::mem::take(&mut ride.trick_seen);
    }
    let lost = !ride.state.position.is_finite() || ride.state.position.y < lowest - LOST_BELOW;
    if lost {
        diag::warn!(World, "ssx: the rider left the world; off the board");
        end(&mut *host, &mut mode, &mut extras, Some(authority), id);
        mode.status = "SSX: fell out of the world".into();
        return;
    }
    let ride = host.rider.as_mut().expect("riding");
    let k = (ride.pending / STEP_SECONDS).clamp(0.0, 1.0);
    let board = from_skate(gv(ride.previous.position).lerp(gv(ride.state.position), k));
    let velocity = from_skate(gv(ride.state.velocity)) * ssx_physics::SIM_HZ * 2.0;
    authority.0.set_origin(id, board.to_array());
    authority.0.set_velocity(id, velocity.to_array());
    ride.placed = board.to_array();
    mode.active = true;
    mode.speed_kmh = ride.state.speed() * KMH;
    mode.airborne = ride.state.in_air();

    // Trick callouts: what this jump is so far, and the landing.
    let dt = time.delta_secs().min(0.05);
    let play = |sounds: &mut MessageWriter<frame::UiPlaySound>, alias: &str| {
        sounds.write(frame::UiPlaySound { alias: alias.to_owned() });
    };
    let s = &ride.state;
    if s.in_air() {
        let run = ride.air.get_or_insert_with(|| AirRun {
            spin0: s.air.spin.angle,
            flip0: s.air.flip.angle,
            ..AirRun::default()
        });
        run.seconds += dt;
        // A swish for every half turn.
        let half_spins = (run.spin_deg(s).abs() / 180.0) as i32;
        let half_flips = (run.flip_deg(s).abs() / 180.0) as i32;
        if half_spins > run.half_spins || half_flips > run.half_flips {
            play(&mut sounds, "melee_swing_large");
        }
        run.half_spins = half_spins;
        run.half_flips = half_flips;
        let t = &s.tricks;
        if t.is_tricking && t.trick_type_locked != ssx_physics::tricks::TrickType::None {
            let label = trick_label(t.trick_type_locked);
            if run.grabs.last() != Some(&label) {
                run.grabs.push(label);
                play(&mut sounds, "ui_pulse_text_type");
            }
        }
        mode.trick = run.name(s);
        mode.trick_points = run.score(s);
    } else if let Some(run) = ride.air.take() {
        let name = run.name(s);
        let points = run.score(s);
        diag::info!(
            World,
            "ssx: landing after {:.2}s air, spin {:.0} flip {:.0} grabs {:?} -> `{name}` {points}",
            run.seconds,
            run.spin_deg(s),
            run.flip_deg(s),
            run.grabs
        );
        let up = from_skate(gv(s.alignment * ssx_physics::Vec3::Y));
        let ground = from_skate(gv(s.ground_normal)).normalize_or(Vec3::Z);
        let clean = up.dot(ground) > 0.6;
        mode.trick.clear();
        if !name.is_empty() && run.seconds > 0.3 {
            if clean {
                mode.score += points;
                mode.landed = Some((format!("{name}\n+{points}"), 0.0, points >= BIG_TRICK));
                diag::info!(World, "ssx: landed {name} +{points} ({:.1}s air)", run.seconds);
                play(&mut sounds, if points >= BIG_TRICK { "mp_obj_captured" } else { "mp_card_slide" });
                ride.punch = if points >= BIG_TRICK { LAND_PUNCH * 1.5 } else { LAND_PUNCH };
                ride.wobble = if points >= BIG_TRICK { 4.0 } else { 2.5 };
                ride.wobble_t = 0.0;
            } else {
                mode.landed = Some(("BAILED".to_owned(), 0.0, false));
                diag::info!(World, "ssx: bailed {name} ({:.1}s air)", run.seconds);
                ride.wobble = 5.0;
                ride.wobble_t = 0.0;
            }
        } else if run.seconds > 0.8 {
            // A big drop with nothing in it: a soft punch.
            ride.punch = LAND_PUNCH * 0.4;
        }
    }
    if let Some((_, age, _)) = mode.landed.as_mut() {
        *age += dt;
        if *age > 2.2 {
            mode.landed = None;
        }
    }

    // The soldier on the board, turned with it: SSX's board frame (x the
    // nose, y up off the board) carries the spins and flips in the air.
    let q = ride.previous.alignment.slerp(ride.state.alignment, k);
    let nose = from_skate(gv(q * ssx_physics::Vec3::X)).normalize_or(Vec3::X);
    let up = from_skate(gv(q * ssx_physics::Vec3::Y)).normalize_or(Vec3::Z);
    let heading = from_skate(gv(ride.state.heading)).with_z(0.0).normalize_or(Vec3::X);
    crate::set_external_body_pose(Some(rider_pose(id.0, board, nose, up, &ride.state, &input)));
    host.pose_set = true;

    // The chase camera: over the shoulder, swinging back behind the board
    // when the mouse is left alone.
    let ride = host.rider.as_mut().expect("riding");
    let dt = time.delta_secs().min(0.05);
    if look.angles == ride.look_written {
        ride.look_idle += dt;
    } else {
        ride.look_idle = 0.0;
    }
    if let Some(ps) = ps
        && ride.look_idle > FOLLOW_AFTER
        && ride.state.speed() * KMH > 8.0
    {
        let current = look.angles[1] as f32 / ANGLE2SHORT + ps.delta_angles[1];
        let behind = heading.y.atan2(heading.x).to_degrees();
        let diff = (behind - current + 540.0).rem_euclid(360.0) - 180.0;
        let k = (dt * FOLLOW_RATE).min(1.0);
        look.angles[1] = ((current + diff * k - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
    }
    ride.look_written = look.angles;
    // The feel: the view widens with speed and boost, speed lines, and a
    // landing punch with a wobble that rings out.
    let ride = host.rider.as_mut().expect("riding");
    let speed_t = ((mode.speed_kmh - FOV_START_KMH) / (FOV_FULL_KMH - FOV_START_KMH)).clamp(0.0, 1.0);
    let boost = ride.state.boost.blend.clamp(0.0, 1.0);
    let fov = FOV_SPEED_ADD * speed_t + BOOST_FOV_ADD * boost + ride.punch;
    extras.style_fov_add += (fov - extras.style_fov_add) * (1.0 - (-8.0 * dt).exp());
    let lines = (speed_t * 0.8 + boost).min(1.0);
    extras.speed_lines += (lines - extras.speed_lines) * (1.0 - (-8.0 * dt).exp());
    ride.punch *= (-5.0 * dt).exp();
    ride.wobble_t += dt;
    ride.wobble *= (-4.0 * dt).exp();
    extras.style_roll = ride.wobble * (ride.wobble_t * 18.0).sin();
    extras.force_third_person = true;
    crate::occupancy::third_person::set_third_person_camera(Some((
        CAMERA_RANGE,
        crate::occupancy::third_person::CG_THIRD_PERSON_ANGLE_MP,
    )));
    let state = match ride.state.state {
        RideState::Riding => "riding",
        RideState::Airborne | RideState::Jump => "in the air",
        _ => "wingsuit",
    };
    mode.status = format!("SSX: {state} at {:.0} km/h", mode.speed_kmh);
    mode.hud = format!(
        "SSX {:.0} km/h | W tuck  S brake  A/D carve (air: spin/flip)  Space jump  Shift boost/tweak  arrows grabs  Q signature",
        mode.speed_kmh
    );
    if mode.debug {
        mode.hud += &debug_panel(ride, up);
    }
    host.camera_set = true;
    host.style_set = true;
}

/// Off the board: the player walks again where the rider was.
fn end(
    host: &mut Host,
    mode: &mut SsxMode,
    extras: &mut frame::ViewExtras,
    authority: Option<&mut net::AuthorityWorld>,
    id: sim::ClientId,
) {
    if host.rider.take().is_some()
        && let Some(authority) = authority
    {
        authority.0.set_external_motion(id, false);
        diag::info!(World, "ssx: off the board");
    }
    if host.pose_set {
        crate::set_external_body_pose(None);
        host.pose_set = false;
    }
    if host.camera_set {
        crate::occupancy::third_person::set_third_person_camera(None);
        extras.force_third_person = false;
        host.camera_set = false;
    }
    if host.style_set {
        extras.style_fov_add = 0.0;
        extras.speed_lines = 0.0;
        extras.style_roll = 0.0;
        host.style_set = false;
    }
    mode.active = false;
    mode.speed_kmh = 0.0;
    mode.airborne = false;
    mode.hud.clear();
    mode.trick.clear();
}

/// Metres to IW4 units.
const M: f32 = 1.0 / 0.0254;
/// How far the body sinks below standing (knees bent), units.
const CROUCH: f32 = 9.0;

/// The soldier standing sideways on the board (regular stance: left foot
/// forward, chest to the toe side), knees bent, arms out; leaning into the
/// carve and folding up in a tuck.
fn rider_pose(
    entity: u32,
    board: Vec3,
    nose: Vec3,
    up: Vec3,
    state: &RiderState,
    input: &Input,
) -> crate::ExternalBodyPose {
    use ssx_physics::tricks::TrickType;
    // Body axes: x to the toe side, y along the board (the front foot's
    // side), z up off the board.
    let toe = nose.cross(up).normalize_or(Vec3::NEG_Y);
    let along = up.cross(toe);
    let base = Quat::from_mat3(&Mat3::from_cols(toe, along, up));
    let air = state.in_air();
    // Carving: lean into the turn; braking: sit back on the heel edge.
    let lean = Quat::from_rotation_y(state.lean.clamp(-0.6, 0.6) * 0.5 - input.brake * 0.25);
    let rotation = base * lean;
    let t = &state.tricks;
    let grab = if air && t.is_tricking { t.trick_type_locked } else { TrickType::None };
    // Knees: bent riding, deeper in a tuck or wound up for a jump, legs
    // pulled up in the air and further for a grab.
    let crouch = CROUCH
        + input.tuck * 6.0
        + state.jump.compression.clamp(0.0, 1.0) * 8.0
        + if air { 8.0 } else { 0.0 }
        + if grab != TrickType::None { 10.0 } else { 0.0 };
    let feet = board - rotation * Vec3::Z * crouch;
    let limb = |offset: Vec3, pole: Vec3| crate::ArmReach {
        wrist: Vec3::ZERO,
        offset: offset * M,
        relative: 1.0,
        pole,
        weight: 1.0,
    };
    let down = 0.92 - crouch / M;
    let leg = |front: f32| limb(Vec3::new(0.04, front * 0.16, -down), Vec3::new(1.0, 0.0, 0.4));
    // Arms: out for balance, forward in a tuck, up when braking.
    let reach = 0.5 - input.tuck * 0.25;
    let arm = |front: f32| {
        limb(
            Vec3::new(0.12 + input.tuck * 0.3, front * reach, -0.18 + input.brake * 0.2),
            Vec3::new(-0.2, front, -0.6),
        )
    };
    // A grab: one hand to the board (front hand +1, back hand -1; toe edge
    // or heel edge; between the feet, the nose or the tail).
    let to_board = (crouch / M) - 1.42;
    let hand = |edge: f32, along: f32| limb(Vec3::new(edge * 0.14, along, to_board), Vec3::new(0.3, 0.0, -1.0));
    let mut arms = [Some(arm(1.0)), Some(arm(-1.0))];
    let grabbed = match grab {
        TrickType::Indy => Some((1, hand(1.0, -0.05))),
        TrickType::Mute => Some((0, hand(1.0, 0.1))),
        TrickType::Melon => Some((0, hand(-1.0, 0.05))),
        TrickType::Stalefish => Some((1, hand(-1.0, -0.1))),
        TrickType::Nose => Some((0, hand(0.0, 0.55))),
        TrickType::None => None,
        _ => Some((1, hand(0.0, -0.55))),
    };
    if let Some((i, h)) = grabbed {
        arms[i] = Some(h);
    }
    crate::ExternalBodyPose {
        entity,
        placement: Transform::from_translation(feet).with_rotation(rotation),
        arms,
        legs: [Some(leg(1.0)), Some(leg(-1.0))],
        fists: [0.3, 0.3],
        // The board is drawn in the gun's place, under the feet (off: the
        // rider stops drawing with it).
        weapon_mesh: std::env::var_os("JMOD_SSX_BOARD").map(|_| (board_mesh(), Mat4::from_translation(Vec3::Z * 1.0))),
        hide_weapon: true,
        ..default()
    }
}

/// `ssx debug`: what SSX's rider is doing and what input it gets.
fn debug_panel(ride: &Ride, up: Vec3) -> String {
    let s = &ride.state;
    let (i, t) = (&ride.input, &ride.tricks);
    let tr = &s.tricks;
    let normal = from_skate(gv(s.ground_normal)).normalize_or(Vec3::Z);
    format!(
        "\nstate {:?} ground={} air {:.0} ticks | board up . ground {:.2}\n\
         in: steer {:+.1} tuck {:.1} brake {:.1} jump {} | R stick ({:+.1},{:+.1}) tweak {} signature {}\n\
         boost meter {:.2} boosting {} blend {:.2} | jump compression {:.2}\n\
         trick {:?} {:?} locked {} tricking {} tweaking {} valid input {} | last: {}\n\
         air: spin {:.0} flip {:.0} deg | score {:.0} air bank {:.0}",
        s.state,
        s.on_ground,
        s.air_ticks,
        up.dot(normal),
        i.steer,
        i.tuck,
        i.brake,
        i.jump,
        t.right_stick.x,
        t.right_stick.y,
        t.tweak,
        t.signature,
        s.score.boost,
        s.boost.is_boosting,
        s.boost.blend,
        s.jump.compression,
        tr.phase,
        tr.trick_type_locked,
        tr.trick_locked,
        tr.is_tricking,
        tr.is_tweaking,
        tr.has_valid_input,
        if ride.last_trick.is_empty() { "-" } else { &ride.last_trick },
        s.air.spin.angle.to_degrees(),
        s.air.flip.angle.to_degrees(),
        s.score.score,
        s.score.air_bank,
    )
}

/// Snowboard size, units: length, width, thickness, and how far the tips
/// turn up.
const BOARD: [f32; 4] = [61.0, 11.5, 0.8, 2.2];

/// A snowboard along y (body space: the travel), rounded tips turned up.
fn board_mesh() -> Arc<crate::ExternalMesh> {
    static MESH: OnceLock<Arc<crate::ExternalMesh>> = OnceLock::new();
    MESH.get_or_init(|| {
        let [length, width, thick, rise] = BOARD;
        // The outline, one side then the other: straight edges with a
        // rounded nose and tail.
        let mut outline = Vec::new();
        let half = length * 0.5;
        let round = width * 0.5;
        for i in 0..=8 {
            let a = std::f32::consts::PI * i as f32 / 8.0;
            outline.push(Vec2::new(round * a.cos(), half - round + round * a.sin()));
        }
        for i in 0..=8 {
            let a = std::f32::consts::PI + std::f32::consts::PI * i as f32 / 8.0;
            outline.push(Vec2::new(round * a.cos(), -half + round + round * a.sin()));
        }
        let lift = |y: f32| {
            let t = ((y.abs() - (half - round * 2.2)) / (round * 2.2)).clamp(0.0, 1.0);
            rise * t * t
        };
        let mut surface = crate::ExternalSurface::default();
        let mut vertex = |p: Vec3, n: Vec3| {
            surface.positions.push(p.to_array());
            surface.normals.push(n.to_array());
            surface.uvs.push([p.x / width + 0.5, p.y / length + 0.5]);
            surface.positions.len() as u32 - 1
        };
        let n = outline.len() as u32;
        let top: Vec<u32> = outline.iter().map(|p| vertex(p.extend(thick + lift(p.y)), Vec3::Z)).collect();
        let bottom: Vec<u32> = outline.iter().map(|p| vertex(p.extend(lift(p.y)), Vec3::NEG_Z)).collect();
        let centre_top = vertex(Vec3::Z * thick, Vec3::Z);
        let centre_bottom = vertex(Vec3::ZERO, Vec3::NEG_Z);
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = (i as usize, j as usize);
            surface.indices.extend([centre_top, top[a], top[b]]);
            surface.indices.extend([centre_bottom, bottom[b], bottom[a]]);
        }
        // The rim.
        for i in 0..n as usize {
            let j = (i + 1) % n as usize;
            let out = (outline[i] + outline[j]).normalize_or_zero().extend(0.0);
            let corners = [
                outline[i].extend(lift(outline[i].y)),
                outline[j].extend(lift(outline[j].y)),
                outline[j].extend(thick + lift(outline[j].y)),
                outline[i].extend(thick + lift(outline[i].y)),
            ]
            .map(|p| vertex(p, out));
            surface.indices.extend([corners[0], corners[1], corners[2], corners[0], corners[2], corners[3]]);
        }
        Arc::new(crate::ExternalMesh { key: 0x55_58_42_4f_41_52_44, surfaces: vec![surface] })
    })
    .clone()
}

fn sv(v: Vec3) -> ssx_physics::Vec3 {
    ssx_physics::Vec3::new(v.x, v.y, v.z)
}

fn gv(v: ssx_physics::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from_array(a).distance(Vec3::from_array(b))
}

/// `JMOD_SSX_SCAN=1`: the top surface every 20 m, with its normal, written
/// to `Data/ssx/heights.csv` (x, z, height, normal y; SSX's frame), for
/// finding runs on a map.
fn scan_heights(collision: &CollisionWorld) {
    let (lo, hi) = collision.clusters.iter().fold(
        (ssx_physics::Vec3::splat(f32::MAX), ssx_physics::Vec3::splat(f32::MIN)),
        |(lo, hi), k| (lo.min(k.min), hi.max(k.max)),
    );
    let mut out = String::from("x,z,y,ny\n");
    let step = 20.0;
    let mut x = lo.x;
    while x <= hi.x {
        let mut z = lo.z;
        while z <= hi.z {
            let top = ssx_physics::Vec3::new(x, hi.y + 10.0, z);
            if let Some(h) = collision.ray_cast(top, -ssx_physics::Vec3::Y, hi.y - lo.y + 20.0) {
                out += &format!("{x:.0},{z:.0},{:.1},{:.3}\n", h.point.y, h.normal.y);
            }
            z += step;
        }
        x += step;
    }
    let path = data_root().join("heights.csv");
    let _ = std::fs::write(&path, out);
    diag::info!(World, "ssx: heights in {}", path.display());
}

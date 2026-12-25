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

use crate::skate::collision::{PLAYER_CONTENTS, VEHICLE_CLIP, from_skate, to_skate, triangles_of};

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
/// MW2's snowmobile races climb out of a valley and cross a frozen lake,
/// where a board would stop: there, tucking on the snow pushes the rider up
/// to this speed (m/tick, 90 km/h), gaining this much a step.
const RACE_CRUISE: f32 = 90.0 / KMH;
const RACE_PUSH: f32 = 0.012;
/// The races end over Cliffhanger's canyon, off a ramp at the end of a flat
/// run-up. From this far before the finish the push holds the speed Price's
/// snowmobile takes it at (150 mph), and SSX's thick air (it halves the speed
/// in two seconds) takes none of it, or no board would reach the far side.
const JUMP_CRUISE: f32 = 240.0 / KMH;
const JUMP_REACH: f32 = 12000.0;
/// Leaving the ramp (this near the finish) at speed lifts the rider at least
/// this fast (m/tick) against SSX's 2.5 g: the ramp's own kick (0.28) only
/// just reaches the far edge.
const JUMP_RAMP: f32 = 7600.0;
const JUMP_LIFT: f32 = 0.5;
const JUMP_LIFT_SPEED: f32 = 170.0 / KMH;
/// Third-person camera distance.
const CAMERA_RANGE: f32 = 150.0;
/// The chase camera rides this many degrees above the slope behind the
/// rider (so it stays out of the hill on a steep face), within these
/// limits, looking at a point this far ahead down the line.
const CAMERA_ABOVE_SLOPE: f32 = 16.0;
const CAMERA_ELEVATION_MIN: f32 = 12.0;
const CAMERA_ELEVATION_MAX: f32 = 65.0;
const CAMERA_LOOK_AHEAD: f32 = 160.0;
/// Rider's chest above the board, the camera's target (units).
const CAMERA_TARGET_HEIGHT: f32 = 42.0;
/// How much of that height follows the body's drawn up (the rest is world
/// up): the body's middle, wherever a flip or spin has turned it.
const CAMERA_BODY_UP: f32 = 30.0;
/// The most the camera turns, degrees a second.
const CAMERA_TURN: f32 = 140.0;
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
/// SSX's collision class for rails (one its grind's rail test passes and
/// the ground tests still ride on).
const RAIL_CLASS: u8 = 2;

/// A point (SSX space) on the top of one of the SSX course's rails.
fn on_rail_top(rails: &[[Vec3; 2]], p: Vec3) -> bool {
    let reach = (assets::sandbox::ssx_course::RAIL_WIDTH * 0.5 + 0.5) * 0.0254;
    rails.iter().any(|&[a, b]| {
        let along = b - a;
        let t = (p - a).dot(along) / along.length_squared();
        (-0.01..=1.01).contains(&t) && (a + along * t).distance(p) < reach
    })
}

/// `race`: one of MW2's snowmobile races, ridden on what its vehicles were.
fn build_world(clip: &assets::ClipCollision, race: bool) -> Result<(World, f32), String> {
    let started = std::time::Instant::now();
    let Tuning { tuning, props } = tuning().as_ref().map_err(Clone::clone)?;
    let contents = if race { PLAYER_CONTENTS | VEHICLE_CLIP } else { PLAYER_CONTENTS };
    let mut triangles: Vec<[Vec3; 3]> = triangles_of(clip, contents)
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
    // Rail tops are SSX's rail class, which the board grinds on its own.
    let rails: Vec<[Vec3; 2]> = assets::sandbox::ssx_course::rails()
        .into_iter()
        .map(|r| r.map(|p| to_skate(Vec3::from_array(p))))
        .collect();
    let (rail_tris, triangles): (Vec<[Vec3; 3]>, Vec<[Vec3; 3]>) =
        triangles.into_iter().partition(|t| t.iter().all(|&p| on_rail_top(&rails, p)));
    diag::info!(World, "ssx: {} rail triangles", rail_tris.len());
    let mut collision = CollisionWorld::default();
    let mut lowest = f32::INFINITY;
    let groups = triangles
        .chunks(CLUSTER_TRIANGLES)
        .map(|c| (c, 0u8))
        .chain(rail_tris.chunks(CLUSTER_TRIANGLES).map(|c| (c, RAIL_CLASS)));
    for (chunk, class) in groups {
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
        collision.push_cluster(&vertices, None, None, &indices, 0, class);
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

/// At a race's last jump: its run-up, ramp and canyon.
fn at_last_jump(race: &assets::snowrace::SnowRace, checkpoint: usize, state: &RiderState, reach: f32) -> bool {
    let at = from_skate(gv(state.position)).truncate();
    checkpoint + 1 == race.checkpoints.len()
        && race.finish.is_some_and(|f| at.distance(Vec2::new(f[0], f[1])) < reach && at.y < f[1])
}

/// One of SSX's steps, with the help a race's course needs.
fn ride_step(
    state: &mut RiderState,
    world: &World,
    input: &Input,
    tricks: &TrickInput,
    race: Option<(&assets::snowrace::SnowRace, usize)>,
) {
    let jump = race.is_some_and(|(race, checkpoint)| at_last_jump(race, checkpoint, state, JUMP_REACH));
    push_on(state, input, race.map(|_| if jump { JUMP_CRUISE } else { RACE_CRUISE }));
    let (was_in_air, before) = (state.in_air(), state.velocity);
    ssx_physics::rider::step_with(state, world, input, tricks, ssx_physics::DT_TICKS);
    let took_off = !was_in_air && state.in_air() && state.speed() > JUMP_LIFT_SPEED;
    if took_off && race.is_some_and(|(race, checkpoint)| at_last_jump(race, checkpoint, state, JUMP_RAMP)) {
        for v in [&mut state.velocity, &mut state.traj_velocity] {
            v.y = v.y.max(JUMP_LIFT);
        }
    }
    if jump && was_in_air && state.in_air() {
        let level = |v: ssx_physics::Vec3| ssx_physics::Vec2::new(v.x, v.z).length();
        let kept = level(before) / level(state.velocity).max(0.001);
        if (1.0..1.5).contains(&kept) {
            for v in [&mut state.velocity, &mut state.traj_velocity] {
                v.x *= kept;
                v.z *= kept;
            }
        }
    }
}

/// Tucking gets a rider who stood still going, and on a race map keeps them
/// moving at `cruise` over the flats and climbs.
fn push_on(state: &mut RiderState, input: &Input, cruise: Option<f32>) {
    if input.tuck <= 0.5 || state.in_air() {
        return;
    }
    if state.speed() < PUSH {
        state.velocity = state.heading * PUSH;
        state.stopped = false;
    } else if let Some(cruise) = cruise.filter(|cruise| input.brake < 0.1 && state.speed() < *cruise) {
        state.velocity += state.velocity.normalize() * RACE_PUSH.min(cruise - state.speed());
    } else {
        return;
    }
    state.traj_velocity = state.velocity;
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
    /// The camera's yaw (degrees) and the last fall line seen on the ground.
    cam_yaw: Option<f32>,
    fall: Option<Vec2>,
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
    /// The chase camera's eased height above level behind the rider
    /// (degrees) and the slope it follows.
    cam_elevation: f32,
    cam_descent: f32,
    /// The chase camera's own smoothed target (follows the rider by its
    /// velocity, easing out the 30 Hz steps and the bumps) and yaw.
    cam_target: Option<Vec3>,
    /// The body's eased pose (see [`Feel`]).
    feel: Feel,
    /// How far along one of MW2's races (`assets::snowrace`), when on one.
    race: RaceRun,
    /// Points of the race's line behind the test autopilot.
    auto_next: usize,
}

/// A run down one of MW2's races: the checkpoint reached, the seconds since
/// the start, and whether the finish line is behind.
#[derive(Clone, Copy, Default)]
struct RaceRun {
    checkpoint: usize,
    seconds: f32,
    finished: bool,
}

/// `2:31.4`.
fn race_time(seconds: f32) -> String {
    format!("{}:{:04.1}", (seconds / 60.0) as u32, (seconds % 60.0 * 10.0).floor() / 10.0)
}

impl Ride {
    /// A rider getting on the board, with the player at `placed`.
    fn new(state: RiderState, placed: [f32; 3], yaw: f32) -> Self {
        Self {
            previous: state.clone(),
            state,
            pending: 0.0,
            placed,
            cam_yaw: Some(yaw),
            fall: None,
            trick_seen: String::new(),
            last_trick: String::new(),
            input: Input::default(),
            tricks: TrickInput::default(),
            air: None,
            punch: 0.0,
            wobble: 0.0,
            wobble_t: 0.0,
            cam_elevation: CAMERA_ELEVATION_MIN,
            cam_descent: 0.0,
            cam_target: None,
            feel: Feel::default(),
            race: RaceRun::default(),
            auto_next: 0,
        }
    }
}

/// SSX's heading for a map yaw (degrees).
fn heading_of(yaw: f32) -> ssx_physics::Vec3 {
    let yaw = yaw.to_radians();
    sv(to_skate(Vec3::new(yaw.cos(), yaw.sin(), 0.0)) / 0.0254)
}

/// The nearest point of a race's line ahead of a checkpoint.
fn line_from(line: &[[f32; 3]], point: &assets::snowrace::Checkpoint) -> usize {
    let way = Vec2::from_angle(point.yaw.to_radians());
    let to = |p: &[f32; 3]| Vec2::new(p[0] - point.origin[0], p[1] - point.origin[1]);
    (0..line.len())
        .filter(|&i| to(&line[i]).dot(way) > 0.0)
        .min_by(|&a, &b| to(&line[a]).length().total_cmp(&to(&line[b]).length()))
        .unwrap_or(0)
}

/// Holds a race's line (`JMOD_SSX_AUTO=1` and the probe): tucked, steering
/// for the next of its points. `next` is how many are behind.
fn autopilot(state: &RiderState, line: &[[f32; 3]], next: &mut usize) -> Input {
    let at = from_skate(gv(state.position)).truncate();
    let heading = if state.speed() > PUSH * 1.5 { state.velocity } else { state.heading };
    let heading = from_skate(gv(heading)).truncate().normalize_or_zero();
    let to = |next: usize| line.get(next).map(|p| Vec2::new(p[0], p[1]) - at);
    while to(*next).is_some_and(|to| to.length() < 500.0 || (to.length() < 2500.0 && to.dot(heading) < 0.0)) {
        *next += 1;
    }
    let way = to(*next).map_or(heading, |to| to.normalize_or_zero());
    // Well off the line: slow down and turn round first.
    let off = heading.dot(way) < 0.3;
    // In the air steering spins the rider.
    let steer = match (state.in_air(), off) {
        (true, _) => 0.0,
        (_, true) => -heading.perp_dot(way).signum(),
        _ => (-heading.perp_dot(way) * 2.0).clamp(-1.0, 1.0),
    };
    let go = f32::from(u8::from(!off || state.speed() < PUSH * 1.5));
    Input { steer, tuck: go, brake: 1.0 - go, ..Input::default() }
}

/// The rider's pose, eased toward what SSX's state asks for so nothing
/// snaps: knees, lean, arms, a grab reaching in and letting go, and the
/// board's turn between SSX's 30 Hz steps.
#[derive(Default)]
struct Feel {
    crouch: f32,
    lean: f32,
    brake: f32,
    tuck: f32,
    /// 0 on the ground, 1 well into the air: arms up and out for balance.
    air: f32,
    /// Grab: how far the hand has reached (0..1), which hand, and where.
    grab: f32,
    grab_arm: usize,
    grab_at: Vec3,
    /// Knees soaking up a landing, units, springing back.
    absorb: f32,
    absorb_v: f32,
    /// Arms leading a spin (-1..1).
    spin_lead: f32,
    last_spin: Option<f32>,
    /// The body's drawn turn.
    rotation: Option<Quat>,
    /// Seconds riding (for sway and chatter), speed 0..1, steering -1..1.
    clock: f32,
    speed: f32,
    steer: f32,
    /// A grab's tweak (0..1): the board pushed out, more while SSX's tweak
    /// is held. The board's drawn tilt under the feet (nose up, toe edge
    /// down), radians.
    tweak: f32,
    board_tilt: Vec2,
    /// The free arm thrown up in a grab (0..1).
    style: f32,
    /// Curling up in a flip (0..1).
    flip_curl: f32,
    last_flip: Option<f32>,
    /// Turned across the rail in a grind (0..1): a boardslide.
    slide: f32,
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
const LAND_PUNCH: f32 = 3.5;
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
            diag::info!(World, "ssx: the menu's run on {zone}");
        } else {
            // A map whose spawns are the run's top (the SSX course): look
            // down it, a little below level.
            look.angles[0] = ((12.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
            diag::info!(World, "ssx: the menu's run from the spawn");
        }
        host.waiting = true;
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
                        let result = build_world(&geometry, assets::snowrace::current().is_some());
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

    // On the board, once the player has had a movement frame: under
    // external motion the legs animation is never written again, and a
    // player with none (the menu's SSX gets on right after the map loads)
    // is not posed at all, so the rider would not be drawn.
    if host.waiting
        && let Some(world) = &world
        && let Some(ps) = ps.filter(|ps| alive && ps.legs_anim != 0)
    {
        host.waiting = false;
        let mut at = to_skate(Vec3::from_array(ps.origin) + Vec3::Z * 24.0);
        // `JMOD_SSX_AT="x y"`: start there on the SSX course instead (tests).
        if let Some([x, y]) = std::env::var("JMOD_SSX_AT").ok().and_then(|v| {
            let v: Vec<f32> = v.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            <[f32; 2]>::try_from(v).ok()
        }) {
            at = to_skate(Vec3::new(x, y, assets::sandbox::ssx_course::height(x, y) + 24.0));
        }
        match RiderState::spawn(&world.0, sv(at), heading_of(ps.viewangles[1])) {
            Some(mut state) => {
                let v = to_skate(Vec3::from_array(ps.velocity)) / ssx_physics::SIM_HZ / 2.0;
                state.velocity = sv(v);
                state.traj_velocity = state.velocity;
                diag::info!(World, "ssx: on the board at {:?}", ps.origin.map(f32::round));
                look.angles[0] = ((15.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
                host.rider = Some(Ride::new(state, ps.origin, ps.viewangles[1]));
                authority.0.set_external_motion(id, true);
                mode.status =
                    "SSX: W tuck, S brake, A/D carve, Space hold and let go to jump, Shift boost, arrows or right stick tricks, Q signature, F or left trigger grind".into();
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
    let mut input = Input {
        steer: (axis(key(KeyCode::KeyA) || script("left"), key(KeyCode::KeyD) || script("right")) + stick[0])
            .clamp(-1.0, 1.0),
        tuck: (f32::from(u8::from(key(KeyCode::KeyW) || script("tuck"))) + stick[1].max(0.0)).min(1.0),
        brake: (f32::from(u8::from(key(KeyCode::KeyS) || script("brake"))) + (-stick[1]).max(0.0)).min(1.0),
        jump: key(KeyCode::Space) || script("jump") || held(frame::GAMEPAD_SOUTH),
        ..Input::default()
    };
    let tricks = TrickInput {
        right_stick: ssx_physics::Vec2::new(
            (axis(key(KeyCode::ArrowLeft) || script("grab_left"), key(KeyCode::ArrowRight) || script("grab_right"))
                + right[0])
                .clamp(-1.0, 1.0),
            (axis(key(KeyCode::ArrowDown) || script("grab_down"), key(KeyCode::ArrowUp) || script("grab_up")) + right[1])
                .clamp(-1.0, 1.0),
        ),
        // SSX's standard controls: the right trigger boosts on the ground
        // and tweaks a grab in the air; both triggers, the signature.
        tweak: key(KeyCode::ShiftLeft) || script("boost") || held(frame::GAMEPAD_RIGHT_TRIGGER),
        signature: key(KeyCode::KeyQ)
            || (held(frame::GAMEPAD_LEFT_TRIGGER) && held(frame::GAMEPAD_RIGHT_TRIGGER)),
        ..TrickInput::default()
    };
    // Grinding: SSX's left trigger (or F) holds the rider to a ridge; rails
    // catch the board without it.
    ride.state.grind.set_l2(key(KeyCode::KeyF) || script("grind") || held(frame::GAMEPAD_LEFT_TRIGGER));

    let race = assets::snowrace::current();
    if let Some(race) = &race
        && std::env::var_os("JMOD_SSX_AUTO").is_some()
    {
        input = autopilot(&ride.state, &race.line, &mut ride.auto_next);
    }

    // SSX's fixed steps, as many as the frame covers.
    ride.input = input;
    ride.tricks = tricks;
    ride.pending += time.delta_secs().min(0.1);
    while ride.pending >= STEP_SECONDS {
        ride.pending -= STEP_SECONDS;
        ride.previous = ride.state.clone();
        let on = race.as_deref().map(|race| (race, ride.race.checkpoint));
        ride_step(&mut ride.state, world, &input, &tricks, on);
        let (was, now) = (&ride.previous.grind.carving, &ride.state.grind.carving);
        if was.is_grinding != now.is_grinding {
            let at = from_skate(gv(ride.state.position)).round();
            if now.is_grinding {
                diag::info!(World, "ssx: grinding at {at} (rail {})", now.super_grind);
            } else {
                diag::info!(World, "ssx: off the grind at {at}");
            }
        }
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
    if let Some(race) = &race {
        let reset = key(KeyCode::KeyR) || held(frame::GAMEPAD_NORTH);
        run_race(ride, race, world, reset, time.delta_secs(), &mut mode, &mut sounds);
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
        // The knees take the landing, harder the longer the drop.
        ride.feel.absorb_v -= 40.0 + 90.0 * run.seconds.min(2.0);
        mode.trick.clear();
        if !name.is_empty() && run.seconds > 0.3 {
            if clean {
                mode.score += points;
                mode.landed = Some((format!("{name}\n+{points}"), 0.0, points >= BIG_TRICK));
                diag::info!(World, "ssx: landed {name} +{points} ({:.1}s air)", run.seconds);
                play(&mut sounds, if points >= BIG_TRICK { "mp_obj_captured" } else { "mp_card_slide" });
                ride.punch = if points >= BIG_TRICK { LAND_PUNCH * 1.5 } else { LAND_PUNCH };
                ride.wobble = if points >= BIG_TRICK { 1.2 } else { 0.7 };
                ride.wobble_t = 0.0;
            } else {
                mode.landed = Some(("BAILED".to_owned(), 0.0, false));
                diag::info!(World, "ssx: bailed {name} ({:.1}s air)", run.seconds);
                ride.wobble = 1.8;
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
    let heading = from_skate(gv(ride.previous.heading).lerp(gv(ride.state.heading), k)).with_z(0.0).normalize_or(Vec3::X);
    let pose = ease_feel(&mut ride.feel, &ride.state, &input, nose, up, dt);
    crate::set_external_body_pose(Some(rider_pose(id.0, board, &ride.feel, pose)));
    host.pose_set = true;

    // Where the camera looks: down the hill. Along the rider's travel while
    // that goes downhill, else down the (averaged) fall line; held in the air unless
    // the travel still goes forward; turning at most `CAMERA_TURN` degrees
    // a second, so a spin, a bail or sliding back never swings it round.
    // The mouse and the right stick don't steer it (the stick does grabs).
    // A race also crosses flats and climbs, where the way on isn't down: there
    // it only follows the travel, and holds when nearly stopped.
    let ride = host.rider.as_mut().expect("riding");
    let dt = time.delta_secs().min(0.05);
    if !ride.state.in_air() {
        let n = from_skate(gv(ride.state.ground_normal)).normalize_or(Vec3::Z);
        // Averaged over a few seconds: a halfpipe's walls, falling to either
        // side in turn, cancel out to the way down the pipe.
        let fall = n.truncate();
        if fall.length() > 0.05 {
            let k = 1.0 - (-0.5 * dt).exp();
            let mixed = ride.fall.map_or(fall.normalize(), |old| old.lerp(fall.normalize(), k));
            ride.fall = Some(mixed.normalize_or(fall.normalize()));
        }
    }
    let travel = velocity.truncate();
    let current = ride.cam_yaw.get_or_insert_with(|| heading.y.atan2(heading.x).to_degrees());
    let forward = Vec2::from_angle(current.to_radians());
    let goes_down = race.is_some() || ride.fall.is_none_or(|fall| travel.normalize_or_zero().dot(fall) > -0.2);
    let wanted = if travel.length() > 150.0 && goes_down && (!ride.state.in_air() || travel.normalize().dot(forward) > 0.0) {
        Some(travel)
    } else if !ride.state.in_air() && race.is_none() {
        ride.fall
    } else {
        None
    };
    if let Some(wanted) = wanted {
        let target = wanted.y.atan2(wanted.x).to_degrees();
        let diff = (target - *current + 540.0).rem_euclid(360.0) - 180.0;
        let step = (diff * (1.0 - (-3.0 * dt).exp())).clamp(-CAMERA_TURN * dt, CAMERA_TURN * dt);
        *current = (*current + step + 540.0).rem_euclid(360.0) - 180.0;
    }
    let cam_yaw = *current;
    if let Some(ps) = ps {
        look.angles[0] = ((12.0 - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
        look.angles[1] = ((cam_yaw - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
    }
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
    // The chase camera: behind the view's yaw, up off the slope the rider
    // is going down (eased, so bumps and jumps don't shake it).
    let view_yaw = cam_yaw;
    // The slope along the view from the ground's normal (steadier than the
    // rider's vertical speed over bumps); held in the air.
    let descent = if ride.state.in_air() {
        ride.cam_descent
    } else {
        let n = from_skate(gv(ride.state.ground_normal)).normalize_or(Vec3::Z);
        let (sy, cy) = view_yaw.to_radians().sin_cos();
        ((n.x * cy + n.y * sy) / n.z.max(0.2)).atan().to_degrees().clamp(-20.0, 55.0)
    };
    let ease = 1.0 - (-1.8 * dt).exp();
    ride.cam_descent += (descent - ride.cam_descent) * ease;
    let elevation = (ride.cam_descent + CAMERA_ABOVE_SLOPE).clamp(CAMERA_ELEVATION_MIN, CAMERA_ELEVATION_MAX);
    ride.cam_elevation += (elevation - ride.cam_elevation) * ease;
    // The target rides with the rider's velocity and eases onto the rider:
    // no lag at speed, but the bumps and steps are smoothed out (more so up
    // and down than across).
    // Aimed at the drawn body, not just above the board: upside down in a
    // flip the body hangs below the board, and aiming above it left the
    // rider at the bottom of the screen. In the air the height follows
    // closely (jumps and flips move it fast); on the snow, gently.
    let body_up = ride.feel.rotation.map_or(Vec3::Z, |r| r * Vec3::Z);
    let wanted = board + body_up * CAMERA_BODY_UP + Vec3::Z * (CAMERA_TARGET_HEIGHT - CAMERA_BODY_UP);
    let vertical = if ride.state.in_air() { 12.0 } else { 5.0 };
    let target = match ride.cam_target {
        Some(at) if at.distance(wanted) < 400.0 => {
            let ahead = at + velocity * dt;
            let off = wanted - ahead;
            let (kh, kv) = (1.0 - (-14.0 * dt).exp(), 1.0 - (-vertical * dt).exp());
            ahead + Vec3::new(off.x * kh, off.y * kh, off.z * kv)
        }
        _ => wanted,
    };
    ride.cam_target = Some(target);
    let (yaw, slope) = (view_yaw.to_radians(), ride.cam_descent.max(0.0).to_radians());
    let ahead = Vec3::new(yaw.cos() * slope.cos(), yaw.sin() * slope.cos(), -slope.sin());
    crate::occupancy::third_person::set_chase_camera(Some(crate::occupancy::third_person::ChaseCamera {
        target: target.to_array(),
        // Looking ahead down the run on the snow; in the air the aim eases
        // back onto the rider, who otherwise drops to the bottom of the
        // screen under a view of sky.
        aim: (target + ahead * CAMERA_LOOK_AHEAD * (1.0 - 0.95 * ride.feel.air)).to_array(),
        yaw: view_yaw,
        elevation: ride.cam_elevation,
        range: CAMERA_RANGE,
    }));
    let state = match ride.state.state {
        RideState::Riding => "riding",
        RideState::Airborne | RideState::Jump => "in the air",
        _ => "wingsuit",
    };
    mode.status = format!("SSX: {state} at {:.0} km/h", mode.speed_kmh);
    let time_so_far = race.as_ref().map_or_else(String::new, |_| format!(" | {}", race_time(ride.race.seconds)));
    mode.hud = format!(
        "SSX {:.0} km/h{time_so_far} | W tuck  S brake  A/D carve (air: spin/flip)  Space jump  Shift boost/tweak  arrows/right stick grabs  Q signature  F grind",
        mode.speed_kmh
    );
    if race.is_some() {
        mode.hud += "  R last checkpoint";
    }
    if mode.debug {
        mode.hud += &debug_panel(ride, up);
    }
    host.camera_set = true;
    host.style_set = true;
}

/// MW2's race rules on the board: checkpoints, being put back at the last
/// one after a fall into the canyon (or on `reset`), and the finish time.
fn run_race(
    ride: &mut Ride,
    race: &assets::snowrace::SnowRace,
    world: &World,
    reset: bool,
    dt: f32,
    mode: &mut SsxMode,
    sounds: &mut MessageWriter<frame::UiPlaySound>,
) {
    let at = from_skate(gv(ride.state.position)).to_array();
    let run = &mut ride.race;
    if !run.finished {
        run.seconds += dt;
    }
    let lost = race.is_lost(run.checkpoint, at);
    if !lost && !ride.state.in_air() {
        let reached = race.advance(run.checkpoint, at);
        if reached != run.checkpoint {
            run.checkpoint = reached;
            diag::info!(
                World,
                "ssx: checkpoint {reached} of {} at {:?}, {}",
                race.checkpoints.len() - 1,
                at.map(f32::round),
                race_time(run.seconds)
            );
        }
    }
    if !run.finished && race.is_finished(run.checkpoint, at) {
        run.finished = true;
        let time = race_time(run.seconds);
        diag::info!(World, "ssx: race finished in {time} at {:?}", at.map(f32::round));
        mode.landed = Some((format!("FINISH\n{time}"), 0.0, true));
        sounds.write(frame::UiPlaySound { alias: "mp_obj_captured".to_owned() });
    }
    // Just put back: holding the key does it once.
    if !lost && !(reset && ride.state.ride_ticks > 60.0) {
        return;
    }
    let run = *run;
    let point = race.checkpoints[run.checkpoint];
    let from = sv(to_skate(Vec3::from_array(point.origin) + Vec3::Z * 24.0));
    let Some(state) = RiderState::spawn(world, from, heading_of(point.yaw)) else { return };
    diag::info!(World, "ssx: back to checkpoint {} from {:?}", run.checkpoint, at.map(f32::round));
    *ride = Ride::new(state, point.origin, point.yaw);
    ride.race = run;
    ride.auto_next = line_from(&race.line, &point);
    mode.trick.clear();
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
        crate::occupancy::third_person::set_chase_camera(None);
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

/// What the body's pose is eased from this frame (the board's frame).
struct PoseFrame {
    nose: Vec3,
    up: Vec3,
}

/// Eases the rider's pose toward what SSX's state and input ask for.
fn ease_feel(feel: &mut Feel, state: &RiderState, input: &Input, nose: Vec3, up: Vec3, dt: f32) -> PoseFrame {
    use ssx_physics::tricks::TrickType;
    let ease = |value: &mut f32, target: f32, rate: f32| *value += (target - *value) * (1.0 - (-rate * dt).exp());
    let air = state.in_air();
    let t = &state.tricks;
    let grab = if air && t.is_tricking { t.trick_type_locked } else { TrickType::None };
    // Knees: bent riding, deeper in a tuck or wound up for a jump, legs
    // pulled up in the air and further for a grab.
    let crouch = CROUCH
        + input.tuck * 6.0
        + state.jump.compression.clamp(0.0, 1.0) * 9.0
        + if air { 7.0 } else { 0.0 }
        + if grab != TrickType::None { 11.0 } else { 0.0 }
        + if state.grind.carving.is_grinding { 4.0 } else { 0.0 };
    let rate = if crouch > feel.crouch { 9.0 } else { 6.0 };
    ease(&mut feel.crouch, crouch, rate);
    ease(&mut feel.lean, state.lean.clamp(-0.6, 0.6), 7.0);
    ease(&mut feel.brake, input.brake, 8.0);
    ease(&mut feel.tuck, input.tuck, 6.0);
    ease(&mut feel.air, if air { 1.0 } else { 0.0 }, if air { 3.0 } else { 9.0 });
    feel.clock += dt;
    ease(&mut feel.speed, (state.speed() * KMH / 90.0).clamp(0.0, 1.0), 3.0);
    ease(&mut feel.steer, input.steer, 5.0);
    // The landing: a damped spring in the knees.
    feel.absorb_v += (-90.0 * feel.absorb - 14.0 * feel.absorb_v) * dt;
    feel.absorb = (feel.absorb + feel.absorb_v * dt).clamp(-18.0, 0.0);
    if feel.absorb == -18.0 && feel.absorb_v < 0.0 {
        feel.absorb_v = 0.0;
    }
    // A grab: the hand reaches in over a moment and lets go the same way.
    // (front hand 0, back hand 1; toe edge +1 or heel edge -1; between the
    // feet, the nose or the tail.)
    // With each, the board's tweak: (nose up, toe edge down) radians at a
    // full tweak.
    let target = match grab {
        TrickType::Indy => Some((1, 1.0, -0.05, -0.2, 0.35)),
        TrickType::Mute => Some((0, 1.0, 0.1, 0.2, 0.4)),
        TrickType::Melon => Some((0, -1.0, 0.05, 0.1, -0.55)),
        TrickType::Stalefish => Some((1, -1.0, -0.1, -0.15, -0.45)),
        TrickType::Nose => Some((0, 0.0, 0.62, 0.55, 0.0)),
        TrickType::None => None,
        _ => Some((1, 0.0, -0.62, -0.55, 0.0)),
    };
    let tweaking = target.is_some() && t.is_tweaking;
    ease(&mut feel.tweak, if tweaking { 1.0 } else { 0.0 }, if tweaking { 5.0 } else { 7.0 });
    match target {
        Some((arm, edge, along, pitch, roll)) => {
            if feel.grab < 0.05 || feel.grab_arm == arm {
                feel.grab_arm = arm;
                feel.grab_at = Vec3::new(edge * 0.13, along, 0.0);
            }
            ease(&mut feel.grab, 1.0, 11.0);
            ease(&mut feel.style, 1.0, 6.0);
            let k = 0.45 + 0.55 * feel.tweak;
            let tilt = Vec2::new(pitch, roll) * k;
            feel.board_tilt += (tilt - feel.board_tilt) * (1.0 - (-8.0 * dt).exp());
        }
        None => {
            ease(&mut feel.grab, 0.0, 7.0);
            ease(&mut feel.style, 0.0, 4.0);
            feel.board_tilt *= (-9.0 * dt).exp();
        }
    }
    // A flip curls the body up, opening again as it ends.
    let flip = state.air.flip.angle;
    let flip_rate = match (air, feel.last_flip) {
        (true, Some(last)) if dt > 0.0 => ((flip - last) / dt).abs() / 8.0,
        _ => 0.0,
    };
    feel.last_flip = air.then_some(flip);
    ease(&mut feel.flip_curl, flip_rate.min(1.0), 6.0);
    // Grinding: the board swings across the rail.
    let grinding = state.grind.carving.is_grinding;
    ease(&mut feel.slide, if grinding { 1.0 } else { 0.0 }, if grinding { 10.0 } else { 6.0 });
    // Arms lead a spin: they swing ahead of the turn, easing back after.
    let spin = state.air.spin.angle;
    let rate = match (air, feel.last_spin) {
        (true, Some(last)) if dt > 0.0 => ((spin - last) / dt).clamp(-12.0, 12.0) / 12.0,
        _ => 0.0,
    };
    feel.last_spin = air.then_some(spin);
    ease(&mut feel.spin_lead, rate, 6.0);
    // The board's turn, smoothed a little past SSX's own between-step blend
    // (a landing snaps the board flat to the slope).
    // On the snow, drawn at most `MAX_EDGE` off it: SSX tilts the board far
    // over in a hard carve (past 50 degrees), which drawn as it is lays the
    // rider down in the snow.
    const MAX_EDGE: f32 = 0.52;
    let mut up = up;
    let ground = from_skate(gv(state.ground_normal)).normalize_or(Vec3::Z);
    let edge = up.angle_between(ground);
    if !air && edge > MAX_EDGE {
        up = Quat::IDENTITY.slerp(Quat::from_rotation_arc(up, ground), 1.0 - MAX_EDGE / edge) * up;
    }
    let toe = nose.cross(up).normalize_or(Vec3::NEG_Y);
    let along = up.cross(toe);
    let want = Quat::from_mat3(&Mat3::from_cols(toe, along, up));
    let rotation = match feel.rotation {
        Some(r) if r.dot(want).abs() > 0.5 => r.slerp(want, 1.0 - (-22.0 * dt).exp()),
        _ => want,
    };
    feel.rotation = Some(rotation);
    PoseFrame { nose, up }
}

/// The soldier standing sideways on the board (regular stance: left foot
/// forward, chest to the toe side), knees bent, arms out; leaning into the
/// carve and folding up in a tuck. Everything comes eased from [`Feel`].
///
/// The board is placed first (tilted in a tweak), then the ankles are put
/// on it and the grabbing hand on its edge, all as points in body space: the
/// limbs bend to fit, so the boots never go through it whatever the hips do.
fn rider_pose(entity: u32, board: Vec3, feel: &Feel, frame: PoseFrame) -> crate::ExternalBodyPose {
    let _ = (frame.nose, frame.up);
    // Body axes: x to the toe side, y along the board (the front foot's
    // side), z up off the board.
    let base = feel.rotation.unwrap_or(Quat::IDENTITY);
    // Carving: lean into the turn; braking: sit back on the heel edge.
    let lean = Quat::from_rotation_y(feel.lean * 0.35 - feel.brake * 0.25);
    // A grind turns board and body across the rail.
    let slide = Quat::from_rotation_z(feel.slide * std::f32::consts::FRAC_PI_2);
    let rotation = base * slide * lean;
    // Chatter: the board buzzing over the snow at speed, on the ground.
    let ground = (1.0 - feel.air) * feel.speed;
    let chatter = ground * 0.45 * ((feel.clock * 41.0).sin() * 0.6 + (feel.clock * 26.7).sin() * 0.4);
    let crouch = (feel.crouch - feel.absorb + chatter + feel.flip_curl * 6.0).max(0.0);
    let feet = board - rotation * Vec3::Z * crouch;
    // The board in body space: its base under the boots, `crouch` above
    // the body's origin, turned about its middle by the tweak.
    let [_, _, thick, _] = BOARD;
    let tilt = Quat::from_rotation_x(feel.board_tilt.x) * Quat::from_rotation_y(feel.board_tilt.y);
    let board_at = Mat4::from_rotation_translation(tilt, Vec3::Z * (crouch + 0.3));
    let on_board = |p: Vec3| board_at.transform_point3(p);
    let limb = |offset: Vec3, pole: Vec3, weight: f32| crate::ArmReach {
        wrist: Vec3::ZERO,
        offset: offset * M,
        relative: 1.0,
        pole,
        weight,
    };
    // Ankles over the bindings: their joint sits this far above the sole.
    const ANKLE: f32 = 4.5;
    const STANCE: f32 = 9.5;
    let leg = |front: f32| crate::ArmReach {
        wrist: on_board(Vec3::new(0.8, front * STANCE, thick + ANKLE)),
        offset: Vec3::ZERO,
        relative: 0.0,
        pole: Vec3::new(1.0, front * 0.25, 0.4),
        weight: 1.0,
    };
    // Arms: out for balance (up and wider in the air), forward in a tuck,
    // up when braking, swinging ahead of a spin and wrapping in with it,
    // flung wide by a landing, out along the rail in a grind.
    let flare = (-feel.absorb / 18.0).clamp(0.0, 1.0);
    let wrap = feel.spin_lead.abs();
    let reach = 0.5 - feel.tuck * 0.25 + feel.air * 0.08 - wrap * 0.18 + flare * 0.12 + feel.slide * 0.12;
    let sway = |front: f32| (feel.clock * 1.7 + front * 1.3).sin() * (0.015 + 0.03 * ground);
    let arm = |front: f32| {
        Vec3::new(
            0.12 + feel.tuck * 0.3 - feel.air * 0.06 + feel.spin_lead * front * 0.25 + sway(front) * 0.5
                + feel.flip_curl * 0.2,
            front * reach,
            -0.18 + feel.brake * 0.2 + feel.air * 0.22 + sway(-front) + feel.steer * front * 0.07 * (1.0 - feel.air)
                + flare * 0.3 + feel.slide * 0.15,
        )
    };
    let pole = |front: f32| Vec3::new(-0.2, front, -0.6);
    let mut arms = [Some(limb(arm(1.0), pole(1.0), 1.0)), Some(limb(arm(-1.0), pole(-1.0), 1.0))];
    let mut fists = [0.3, 0.3];
    if feel.grab > 0.01 {
        // The grabbing hand: from its balance spot to the board's edge.
        let i = feel.grab_arm.min(1);
        let front = if i == 0 { 1.0 } else { -1.0 };
        let t = feel.grab * feel.grab * (3.0 - 2.0 * feel.grab);
        let edge = on_board(Vec3::new(feel.grab_at.x * M, feel.grab_at.y * M, thick + 2.5));
        arms[i] = Some(crate::ArmReach {
            wrist: edge,
            offset: arm(front) * M,
            relative: 1.0 - t,
            pole: pole(front).lerp(Vec3::new(0.3, 0.0, -1.0), t),
            weight: 1.0,
        });
        fists[i] = 0.3 + 0.6 * t;
        // The other arm thrown up and out for style, hand open.
        let other = 1 - i;
        let o_front = -front;
        let s = feel.style * feel.style * (3.0 - 2.0 * feel.style);
        let style = Vec3::new(-0.08, o_front * 0.42, 0.5 + feel.tweak * 0.1);
        arms[other] = Some(limb(arm(o_front).lerp(style, s), pole(o_front).lerp(Vec3::new(-0.5, o_front, 0.2), s), 1.0));
        fists[other] = 0.3 - 0.25 * s;
    }
    crate::ExternalBodyPose {
        entity,
        placement: Transform::from_translation(feet).with_rotation(rotation),
        arms,
        legs: [Some(leg(1.0)), Some(leg(-1.0))],
        fists,
        // The board drawn with the body, in one of its own materials.
        weapon_mesh: Some((board_mesh(), board_at)),
        hide_weapon: true,
        // The upper body: twisting into the carve and ahead of a spin,
        // bending over a tuck, a grab or a flip, sitting up to brake,
        // turning back along the rail in a grind.
        spine: Quat::from_rotation_z(
            -feel.steer * 0.16 * (1.0 - feel.air) + feel.spin_lead * 0.5 - feel.slide * 0.5,
        ) * Quat::from_rotation_y(
            feel.tuck * 0.22 + feel.grab * 0.42 + feel.flip_curl * 0.35 - feel.brake * 0.08 - flare * 0.1,
        ),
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

#[cfg(test)]
mod probe {
    //! Rides MW2's race maps without a window: `JMOD_GAMES`, `JMOD_SSX_DISC`
    //! set, `cargo test --profile play -p render_anim --lib ssx::probe --
    //! --ignored --nocapture`. `JMOD_PROBE_RACE` picks the race.
    use super::*;

    #[test]
    #[ignore]
    fn ride_the_snow_races() {
        // The unpacked SSX files go in the ignored `Data/`, not this crate.
        std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).expect("the repo's root");
        let games = assets::games_root_from_env().expect("JMOD_GAMES");
        let key = std::env::var("JMOD_PROBE_RACE").unwrap_or("iw4:so_snowrace2_cliffhanger".into());
        let race = {
            let (_, mission) = assets::level_and_mission(&games, &key);
            assets::snowrace::load(&mission.expect("the race's zone")).expect("a race")
        };
        println!("{} checkpoints, line {:.0?}", race.checkpoints.len(), race.line);
        let clip = assets::snowrace::map_collision(&games, "iw4:cliffhanger").expect("collision");
        let (world, lowest) = build_world(&clip, true).expect("world");
        println!("lowest {:.0}", lowest / 0.0254);
        if let Ok(at) = std::env::var("JMOD_PROBE_XY") {
            let v: Vec<f32> = at.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            let at = Vec2::new(v[0], v[1]);
            let hits = |a: Vec3, b: Vec3, c: Vec3| {
                let s = |p: Vec3, q: Vec3| (q - p).truncate().perp_dot(at - p.truncate());
                let (x, y, z) = (s(a, b), s(b, c), s(c, a));
                (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
            };
            let down = clip.sweep_box([v[0], v[1], v[2]], [v[0], v[1], v[2] - 4000.0], [-1.0; 3], [1.0; 3], 0x2810011);
            println!("xy sweep {:?} {:?}", down.endpos, down.fraction);
            for t in triangles_of(&clip, PLAYER_CONTENTS | VEHICLE_CLIP) {
                if hits(t[0], t[1], t[2]) {
                    println!("xy used {:?} n {:?}", t, (t[1] - t[0]).cross(t[2] - t[0]).normalize());
                }
            }
            let mesh = &clip.mesh;
            for part in &mesh.partitions {
                let first = part.first_tri.max(0) as usize;
                for tri in first..first + part.tri_count as usize {
                    let base = part.first_vert_segment as usize * 1024;
                    let p: Vec<Vec3> = (0..3).filter_map(|k| mesh.verts.get(base + mesh.tri_indices[tri * 3 + k] as usize)).map(|v| Vec3::from_array(*v)).collect();
                    if p.len() == 3 && hits(p[0], p[1], p[2]) {
                        println!("xy mesh {p:?} flags {:x?}", mesh.tri_content_flags.get(tri));
                    }
                }
            }
        }
        // JMOD_PROBE_GRID="x0 x1 dx y0 y1 dy": the top surface's height there.
        if let Ok(grid) = std::env::var("JMOD_PROBE_GRID") {
            let g: Vec<f32> = grid.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            let mut y = g[3];
            while y <= g[4] {
                let mut line = format!("grid {y:7.0}");
                let mut x = g[0];
                while x <= g[1] {
                    let from = sv(to_skate(Vec3::new(x, y, 2000.0)));
                    let z = world.collision.ray_cast(from, -ssx_physics::Vec3::Y, 3000.0).map(|h| from_skate(gv(h.point)).z);
                    line += &z.map_or("     --".into(), |z| format!("{z:7.0}"));
                    x += g[2];
                }
                println!("{line}");
                y += g[5];
            }
        }
        let start = race.checkpoints[0];
        let from = sv(to_skate(Vec3::from_array(start.origin)));
        let state = RiderState::spawn(&world, from, heading_of(start.yaw)).expect("ground at the start");
        let mut ride = Ride::new(state, start.origin, start.yaw);
        let (mut next, mut checkpoint, mut falls) = (0, 0, 0);
        for tick in 0..30 * 300 {
            let seconds = tick as f32 / 30.0;
            let s = &mut ride.state;
            let at = from_skate(gv(s.position));
            if tick % 60 == 0 || (std::env::var_os("JMOD_PROBE_JUMP").is_some() && at.y > 25800.0 && at.y < 31500.0) {
                println!(
                    "{seconds:5.1}s  {at:.0}  {:3.0} km/h (up {:4.2}) {} point {next}/{} checkpoint {checkpoint}",
                    s.speed() * KMH,
                    s.velocity.y,
                    if s.in_air() { "air" } else { "   " },
                    race.line.len()
                );
            }
            if race.is_finished(checkpoint, at.to_array()) {
                println!("{seconds:5.1}s  finished at {at:.0} after {falls} falls");
                return;
            }
            if race.is_lost(checkpoint, at.to_array()) {
                falls += 1;
                assert!(falls < 3, "too many falls");
                println!("{seconds:5.1}s  lost at {at:.0}");
                let point = race.checkpoints[checkpoint];
                let from = sv(to_skate(Vec3::from_array(point.origin) + Vec3::Z * 24.0));
                *s = RiderState::spawn(&world, from, heading_of(point.yaw)).expect("ground at the checkpoint");
                next = line_from(&race.line, &point);
                continue;
            }
            if !s.in_air() {
                checkpoint = race.advance(checkpoint, at.to_array());
            }
            let input = autopilot(s, &race.line, &mut next);
            ride_step(s, &world, &input, &TrickInput::default(), Some((&race, checkpoint)));
        }
        panic!("never finished");
    }
}

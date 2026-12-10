//! Faith Runner: Mirror's Edge movement for the local player, from the
//! vendored `faith_move` crate (see `faith/README.md`).
//!
//! The movement runs here, on the client that hosts the match, the way Skate
//! does: the player is under external motion (PMove leaves it alone), its
//! position and facing are set from the controller every frame, and the
//! camera is the controller's own. Every sweep the controller makes is
//! answered by IW4's player collision ([`sim::PlayerClip`]), so it vaults,
//! wallruns and climbs on whatever the map, its doors and the Sandbox props
//! offer.
mod body;
mod swing;

use bevy::prelude::*;
use faith_move::greybox::Level;
use faith_move::{Aabb, CameraFx, Controller, Input, LookLimiter, State, SweepHit, Tuning, World};
use frame::{AppScreen, FaithMode, FaithView};

pub fn register(app: &mut App) {
    app.init_resource::<FaithMode>().add_systems(
        Update,
        update
            .after(frame::PresentedPublished)
            .before(crate::sync_camera_from_presented)
            .before(render_scene::GfxSceneAdd)
            .in_set(frame::ClientSet::Present),
    );
}

/// Metres per IW4 unit (an inch).
const M: f32 = 0.0254;

/// IW4 (x forward, y left, z up; inches) to Faith's space (y up, metres): the
/// same turn Skate uses.
fn to_faith(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[2], -p[1]) * M
}

fn to_iw(p: Vec3) -> [f32; 3] {
    [p.x / M, -p.z / M, p.y / M]
}

/// A box's half size, Faith to IW4 (the axes swap; sizes stay positive).
fn half_to_iw(h: Vec3) -> [f32; 3] {
    [h.x / M, h.z / M, h.y / M]
}

/// How much smaller than Faith's boxes the IW4 traces are, all round. Faith
/// puts her box exactly against surfaces (landing, a ledge, a respawn) and
/// counts touching as outside; IW4 counts a box touching a brush as starting
/// inside it, and then ignores that brush — she would drop through the roof.
/// IW4 stops a trace 0.125 units short of a surface (3 mm), more than this,
/// so the full box still never sinks into one.
const TOUCH: f32 = 0.002;

/// IW4's player collision, as Faith's world: brushes swept as exact boxes
/// (IW4's own capsule would shrink Faith's thin probes sideways to their
/// thickness — a wallrun's wall check found the wall 0.3 m late).
struct Iw4World<'a> {
    clip: &'a sim::PlayerClip,
}

impl World for Iw4World<'_> {
    fn sweep(&self, half: Vec3, start: Vec3, delta: Vec3) -> Option<SweepHit> {
        let h = half_to_iw((half - Vec3::splat(TOUCH)).max(Vec3::ZERO));
        let trace = self.clip.trace_exact(to_iw(start), to_iw(start + delta), h.map(|v| -v), h);
        // IW4 also ignores solids a trace starts inside, unless it never
        // leaves them.
        if trace.allsolid != 0 || trace.fraction >= 1.0 {
            return None;
        }
        let normal = to_faith(trace.normal) / M;
        let centre = start + delta * trace.fraction;
        let reach = half.x * normal.x.abs() + half.y * normal.y.abs() + half.z * normal.z.abs();
        Some(SweepHit {
            t: trace.fraction,
            normal,
            point: centre - normal * reach,
        })
    }

    fn overlaps(&self, region: &Aabb) -> bool {
        let half = (region.size() * 0.5 - Vec3::splat(TOUCH)).max(Vec3::ZERO);
        let at = to_iw(region.center());
        let h = half_to_iw(half);
        let trace = self.clip.trace_exact(at, at, h.map(|v| -v), h);
        trace.startsolid != 0 || trace.allsolid != 0
    }
}

/// IW4 view angles from Faith's (radians; yaw 0 looks down Faith's -z,
/// which is IW4's +y, and pitch is up-positive).
fn iw_angles(yaw: f32, pitch: f32) -> (f32, f32) {
    (yaw.to_degrees() + 90.0, -pitch.to_degrees())
}

/// One run: the controller and its camera, from the spawn (or the moment the
/// mode was switched on) until death or switching off.
struct Runner {
    ctrl: Controller,
    fx: CameraFx,
    look: LookLimiter,
    /// `LookState` as last written: the next frame's mouse is the difference.
    look_written: [i32; 3],
    /// Where the player was last put; anywhere else means a spawn or teleport.
    placed: [f32; 3],
    /// Last frame's held buttons, for presses.
    held: Held,
    /// Where a lethal fall puts her back: solid ground from a second or two
    /// ago (on the Rooftops course, its checkpoints instead).
    ground: GroundTrail,
    /// The course checkpoint reached.
    checkpoint: usize,
    /// The MW2 body's animations and turn.
    body: body::Body,
    /// Degrees the camera dips toward the hands (vaults, mantles).
    view_dip: f32,
    /// On a web (`swing`), and seconds since the last one let go.
    web: Option<swing::Web>,
    since_web: f32,
    /// Zipping, and the zip button last frame.
    zip: Option<swing::Zip>,
    zip_held: bool,
    /// Crawling on a wall: its normal; and running on it instead (sprint
    /// held, or run into at speed, kept while forward is held).
    crawl: Option<Vec3>,
    /// How far out the third-person camera is (0..1 of its reach), eased
    /// back out after a wall pulled it in.
    cam_reach: f32,
    wall_running: bool,
    /// Flipping off the last web (let go fast).
    flip: bool,
}

#[derive(Default)]
struct GroundTrail {
    since: f32,
    last: Option<(Vec3, f32)>,
}

/// How often the fall respawn point moves up to where she stands.
const GROUND_EVERY: f32 = 1.0;

#[derive(Clone, Copy, Default)]
struct Held {
    jump: bool,
    crouch: bool,
    turn: bool,
    melee: bool,
}

const ANGLE2SHORT: f32 = 65536.0 / 360.0;

impl Runner {
    fn new(ps: &playerstate_iw4::PlayerState, look: &net::LookState) -> Self {
        // Maps sit at any height: only a lethal fall (10 m) sends her back.
        let tuning = Tuning { kill_y: None, ..Tuning::default() };
        let yaw = (ps.viewangles[1] - 90.0).to_radians();
        let mut ctrl = Controller::new(tuning, to_faith(ps.origin), yaw);
        ctrl.pitch = (-ps.viewangles[0]).to_radians();
        Self {
            ctrl,
            fx: CameraFx::default(),
            look: LookLimiter::default(),
            look_written: look.angles,
            placed: ps.origin,
            held: Held::default(),
            ground: GroundTrail::default(),
            checkpoint: 0,
            body: body::Body::default(),
            view_dip: 0.0,
            web: None,
            since_web: 1.0,
            zip: None,
            zip_held: false,
            crawl: None,
            cam_reach: 1.0,
            wall_running: false,
            flip: false,
        }
    }
}

#[derive(Default)]
struct Host {
    runner: Option<Runner>,
    /// The Rooftops course, while its Sandbox map is loaded.
    course: Option<Level>,
    /// MW2's body animations, once its animation tree is compiled.
    anims: Option<body::BodyAnims>,
}

/// How far the player may be from where it was put before it counts as moved
/// by something else (a respawn, `tp`, a map reload).
const MOVED_ELSEWHERE: f32 = 64.0;

#[allow(clippy::too_many_arguments)]
fn update(
    time: Res<Time>,
    screen: Res<AppScreen>,
    local: Res<net::LocalPresentClient>,
    mut authority: Option<ResMut<net::AuthorityWorld>>,
    (mut look, mut actions): (ResMut<net::LookState>, ResMut<net::ClientActionInput>),
    (keys, mouse, pad): (
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<frame::NativeGamepadInput>,
    ),
    (settings, anim_sources): (Res<frame::GameSettings>, Option<Res<assets::PlayerAnimSources>>),
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut mode: ResMut<FaithMode>,
    extras: Res<frame::ViewExtras>,
    mut skate: ResMut<frame::SkateMode>,
    mut installed: MessageReader<frame::MatchInstalled>,
    mut host: Local<Host>,
) {
    for match_installed in installed.read() {
        let course = assets::sandbox::layout::sandbox_zone_for_map(assets::sandbox::layout::FAITH_COURSE_MAP);
        host.course = (match_installed.zone == course).then(faith_move::rooftops::rooftops);
        mode.timer = None;
    }
    let host = &mut *host;
    if host.anims.is_none()
        && let Some(Some(Ok(tree))) = anim_sources.as_deref().map(assets::PlayerAnimSources::compiled)
    {
        host.anims = body::BodyAnims::resolve(tree);
    }
    if std::mem::take(&mut mode.toggle_requested) {
        mode.enabled = !mode.enabled;
        if mode.enabled && (skate.active || skate.entering) {
            // One movement mode at a time.
            skate.toggle_requested = true;
        }
    }
    if !mode.enabled {
        mode.webs = false;
    }
    mode.web = None;
    if let Some((_, age)) = &mut mode.flash {
        *age += time.delta_secs();
    }
    let Some(authority) = authority.as_deref_mut() else {
        host.runner = None;
        mode.active = false;
        mode.view = None;
        return;
    };
    let id = local.0;
    if std::mem::take(&mut mode.check_requested) {
        let report = match host.course.as_ref() {
            Some(course) => check_collision(course, &authority.0.player_clip(id)),
            None => "faith check: load the Rooftops map first (map sandbox_rooftops)".to_owned(),
        };
        diag::info!(World, "{report}");
        mode.status = report;
    }
    let ps = authority.0.player(id).copied();
    let alive = ps.is_some_and(|p| p.pm_type == 0) && *screen == AppScreen::InGame;
    if skate.active {
        mode.enabled = false;
    }
    let (true, true, Some(ps)) = (mode.enabled, alive, ps) else {
        if host.runner.take().is_some() {
            authority.0.set_external_motion(id, false);
            crate::set_external_body_pose(None);
            // Back on its feet: a crouch toggled while running stays behind.
            actions.client.stance_latch = 0;
            diag::info!(World, "Faith Runner off");
        }
        mode.active = false;
        mode.view = None;
        mode.status = if mode.enabled { "waiting for a spawn".into() } else { String::new() };
        return;
    };

    let restart = host.runner.as_ref().is_none_or(|r| {
        let d = [0, 1, 2].map(|i| ps.origin[i] - r.placed[i]);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() > MOVED_ELSEWHERE
    });
    if restart {
        if host.runner.is_none() {
            diag::info!(World, "Faith Runner on at {:?}", ps.origin.map(f32::round));
        }
        host.runner = Some(Runner::new(&ps, &look));
        authority.0.set_external_motion(id, true);
    }
    // Faith Runner is unarmed: weapons and the physics gun go away while it
    // drives, and anything put in hand meanwhile goes straight back.
    if authority.0.holster(id) && !restart {
        mode.flash = Some(("UNARMED ONLY - turn Faith Runner off for weapons".to_owned(), 0.0));
    }
    let Some(runner) = host.runner.as_mut() else {
        return;
    };

    let aspect = windows.single().map(|w| w.width() / w.height().max(1.0)).unwrap_or(16.0 / 9.0);
    // The game's own FOV as Faith's base (horizontal, at this aspect); Faith
    // widens it with speed.
    let fov_y = hud_iw4::fov::cg_horizontal_to_vertical_fov_deg(settings.fov).to_radians();
    runner.fx.settings.fov_base = (2.0 * ((fov_y * 0.5).tan() * aspect).atan()).to_degrees();

    let input = gather_input(&mode, &actions, &keys, &mouse, &pad, runner, &look);
    let dt = time.delta_secs().min(0.05);
    let clip = authority.0.player_clip(id);
    let world = Iw4World { clip: &clip };
    // Spider-Man never dies of a fall, and lands it without a stagger (a
    // roll still rolls).
    let stock = Tuning::default();
    runner.ctrl.tuning.lethal_fall_height = if mode.webs { f32::INFINITY } else { stock.lethal_fall_height };
    runner.ctrl.tuning.hard_land_height = if mode.webs { f32::INFINITY } else { stock.hard_land_height };
    let web_held = mode.webs
        && !mode.input_blocked
        && (mouse.pressed(MouseButton::Right)
            || keys.pressed(KeyCode::KeyE)
            || pad.buttons & frame::GAMEPAD_RIGHT_TRIGGER != 0
            || mode.script_keys.iter().any(|k| k == "web"));
    let zip_held = mode.webs
        && !mode.input_blocked
        && (keys.pressed(KeyCode::KeyR)
            || mouse.pressed(MouseButton::Middle)
            || pad.buttons & frame::GAMEPAD_RIGHT_SHOULDER != 0
            || mode.script_keys.iter().any(|k| k == "zip"));
    swing_or_run(runner, &input, &world, (web_held, zip_held), &mut mode, dt);
    mode.detail = format!(
        "feet {:?} speed {:.1} m/s move {:?} overlapping {}",
        to_iw(runner.ctrl.feet).map(f32::round),
        runner.ctrl.horizontal_speed(),
        input.move_axis.to_array(),
        world.overlaps(&runner.ctrl.body().aabb(runner.ctrl.feet)),
    );
    // A wall crawl looks freely (Faith's wallclimb would hold the view on
    // the wall).
    if runner.crawl.is_none() {
        runner.look.apply(&mut runner.ctrl, dt);
    }
    let shot = runner.fx.update(dt, &runner.ctrl, &input);

    // The player goes where Faith is, facing where she looks.
    let feet = to_iw(runner.ctrl.feet);
    authority.0.set_origin(id, feet);
    runner.placed = feet;
    let (yaw, pitch) = iw_angles(runner.ctrl.yaw, runner.ctrl.pitch);
    // The body aims only a little up or down: MW2 bends the spine toward
    // the aim, and a full bend folds a first-person body in half.
    authority.0.set_viewangles(id, [(pitch * 0.3).clamp(-15.0, 15.0), yaw, 0.0]);
    let v = runner.ctrl.vel;
    authority.0.set_velocity(id, [v.x / M, -v.z / M, v.y / M]);
    // The body: MW2's animations for her moves, drawn where she is now.
    if let Some(anims) = host.anims.as_ref() {
        let body_yaw = match runner.ctrl.state {
            faith_move::State::Slide { .. } => iw_angles(runner.ctrl.slide_yaw, 0.0).0,
            // On a wall the body faces it; on a web or a zip, the way it
            // travels.
            _ if let Some(n) = runner.crawl => iw_angles((-n.x).atan2(-n.z) + std::f32::consts::PI, 0.0).0,
            _ if (runner.web.is_some() || runner.zip.is_some()) && Vec2::new(v.x, v.z).length() > 1.0 => {
                iw_angles(v.x.atan2(v.z) + std::f32::consts::PI, 0.0).0
            }
            _ => yaw,
        };
        let frame = runner.body.update(
            anims,
            &runner.ctrl,
            &body::BodyInput {
                feet: Vec3::from_array(feet),
                yaw_deg: body_yaw,
                view_yaw_deg: yaw,
                view_pitch_deg: pitch,
                eye: Vec3::from_array(to_iw(shot.view.eye)),
                step_phase: shot.step_phase,
                roll_time: runner.ctrl.tuning.roll_time,
                melee_pressed: input.melee_pressed,
                third_person: mode.third_person,
                spider: spider_pose(runner, input.move_axis, mode.webs),
                dt,
            },
        );
        runner.view_dip = frame.view_dip;
        // The web from the hand that holds it.
        if let Some(stuck) = runner.web.map(|w| w.visual).or(runner.zip.map(|z| z.visual)) {
            let right = Vec3::new(runner.ctrl.yaw.cos(), 0.0, -runner.ctrl.yaw.sin());
            let side = if runner.body.web_hand() == 0 { -1.0 } else { 1.0 };
            mode.web = Some(web_line(runner.ctrl.feet, right * side, stuck));
        }
        authority.0.set_legs_anim(id, frame.legs_anim);
        authority.0.set_torso_anim(id, frame.torso_anim);
        crate::set_external_body_pose(Some(crate::ExternalBodyPose {
            entity: id.0,
            placement: frame.placement,
            arms: frame.arms,
            straighten: frame.straighten,
            legs: frame.legs,
            fists: frame.fists,
            // First person: the body kept under the eye however it leans.
            anchor: (!mode.third_person).then_some(("j_spine4", frame.neck)),
            ..default()
        }));
    }
    // The mouse keeps turning from Faith's view: the look limits of a wallrun
    // or a ledge hold, and the 180 turn, are hers.
    look.angles[0] = ((pitch - ps.delta_angles[0]) * ANGLE2SHORT) as i32;
    look.angles[1] = ((yaw - ps.delta_angles[1]) * ANGLE2SHORT) as i32;
    runner.look_written = look.angles;

    let view = shot.view;
    let (view_yaw, view_pitch) = iw_angles(view.yaw, view.pitch);
    let h = view.fov_deg.to_radians();
    let mut origin = to_iw(view.eye);
    let view_pitch = view_pitch + runner.view_dip;
    // Third person: over the right shoulder, behind and a little above,
    // turned round the body by the orbit and looking at it.
    let [free_yaw, free_pitch] = extras.free_look;
    let view_yaw = if mode.third_person { view_yaw + mode.third_person_orbit + free_yaw } else { view_yaw };
    let view_pitch = if mode.third_person { (view_pitch + free_pitch).clamp(-85.0, 85.0) } else { view_pitch };
    if mode.third_person {
        let (sy, cy) = view_yaw.to_radians().sin_cos();
        let (sp, cp) = view_pitch.to_radians().sin_cos();
        // Straight behind the head, far enough to see the whole runner; on
        // webs it pulls back with speed.
        let pull = if mode.webs { (runner.ctrl.vel.length() * 4.5).min(140.0) } else { 0.0 };
        let back = [cp * cy, cp * sy, -sp].map(|v| v * (140.0 + pull));
        origin = [origin[0] - back[0], origin[1] - back[1], origin[2] - back[2] + 12.0];
        // On a wall: never behind it or skimming along it (where it reads as
        // a ceiling); kept out from it, still looking where he aims.
        if let Some(n) = runner.crawl {
            let n = Vec3::new(n.x, -n.z, n.y);
            let body = Vec3::from_array(to_iw(runner.ctrl.feet));
            let at = Vec3::from_array(origin);
            let off = (at - body).dot(n);
            const OUT: f32 = 85.0;
            if off < OUT {
                origin = (at + n * (OUT - off)).to_array();
            }
        }
        // Never inside a wall: a small box swept from the head out to the
        // camera stops short of what it hits; the camera comes in at once
        // and eases back out.
        let pivot = to_iw(view.eye);
        let half = [6.0f32; 3];
        let trace = world.clip.trace_exact(pivot, origin, half.map(|v| -v), half);
        let reach = if trace.allsolid != 0 { 1.0 } else { (trace.fraction - 0.04).max(0.0) };
        runner.cam_reach = if reach < runner.cam_reach {
            reach
        } else {
            runner.cam_reach + (reach - runner.cam_reach) * (1.0 - (-dt * 4.0).exp())
        };
        let t = runner.cam_reach;
        origin = std::array::from_fn(|i| pivot[i] + (origin[i] - pivot[i]) * t);
    }
    mode.view = Some(FaithView {
        origin,
        angles: [view_pitch, view_yaw, view.roll.to_degrees()],
        fov_y_deg: (2.0 * ((h * 0.5).tan() / aspect).atan()).to_degrees(),
    });
    match host.course.as_ref() {
        Some(course) => run_course(course, runner, &mut mode, dt),
        None => trail_ground(runner, dt),
    }
    if let Some((label, age)) = &mode.flash
        && (*age == 0.0 || *age == -2.0)
    {
        diag::info!(World, "Faith: {label} at {:?}", feet.map(f32::round));
    }
    mode.state = match (runner.crawl, runner.wall_running) {
        (Some(_), true) => "Spider wall run",
        (Some(_), false) => "Spider crawl",
        _ => runner.ctrl.state.name(),
    };
    mode.active = true;
    mode.status.clear();
}

/// One frame of the movement, in `swing` mode first through Spider-Man's
/// moves: a web-zip under way, a wall crawl, a web; otherwise Faith's own
/// step (her controller waits in the air, or on a wall, while those drive,
/// and takes their speed back after). Holding the web button in the air
/// fires a web (on the ground it jumps first); the zip button zips where you
/// look; swinging, zipping or jumping into a wall sticks to it.
fn swing_or_run(
    runner: &mut Runner,
    input: &Input,
    world: &Iw4World,
    (web_held, zip_held): (bool, bool),
    mode: &mut FaithMode,
    dt: f32,
) {
    let zip_pressed = zip_held && !runner.zip_held;
    runner.zip_held = zip_held;
    let ctrl = &mut runner.ctrl;
    runner.since_web += dt;
    let b = ctrl.body();
    let half = Vec3::new(b.half_width, b.height * 0.5, b.half_width);
    let forward = Vec3::new(-ctrl.yaw.sin(), 0.0, -ctrl.yaw.cos());
    let right = Vec3::new(ctrl.yaw.cos(), 0.0, -ctrl.yaw.sin());
    let look = Vec3::new(-ctrl.yaw.sin() * ctrl.pitch.cos(), ctrl.pitch.sin(), -ctrl.yaw.cos() * ctrl.pitch.cos());
    // While Spider-Man's moves drive, the mouse still turns her.
    let turn = |ctrl: &mut Controller| {
        ctrl.yaw += input.look.x;
        ctrl.pitch = (ctrl.pitch + input.look.y).clamp(-1.5, 1.5);
    };

    // A zip, from anywhere but a ledge or a vault.
    if zip_pressed && matches!(ctrl.state, State::Ground | State::Air | State::WallClimb { .. } | State::WallRun { .. }) {
        let eye = ctrl.feet + Vec3::Y * 1.6;
        runner.zip = Some(swing::find_zip(world, eye, look, half));
        runner.web = None;
        runner.crawl = None;
        ctrl.state = State::Air;
    }
    if let Some(zip) = runner.zip.as_mut() {
        turn(ctrl);
        let outcome = swing::zip_step(world, zip, &mut ctrl.feet, &mut ctrl.vel, half, dt);
        let (visual, on_top) = (zip.visual, zip_landed_on_top(zip));
        ctrl.state = State::Air;
        match outcome {
            swing::ZipOutcome::Zipping => {
                mode.web = Some(web_line(ctrl.feet, right, visual));
            }
            swing::ZipOutcome::Wall(normal) => {
                runner.zip = None;
                runner.crawl = Some(normal);
                ctrl.vel = Vec3::ZERO;
            }
            swing::ZipOutcome::Done => {
                runner.zip = None;
                if on_top {
                    ctrl.vel = swing::zip_pop(ctrl.vel);
                }
            }
        }
        return;
    }

    // On a wall: crawl, jump off, or swing away.
    if let Some(mut normal) = runner.crawl {
        if web_held && runner.since_web > 0.2 {
            runner.crawl = None;
            ctrl.state = State::Air;
            ctrl.vel = normal * 3.0;
        } else if input.jump_pressed {
            // Off the wall with a flip.
            runner.crawl = None;
            runner.wall_running = false;
            runner.flip = true;
            runner.since_web = 0.0;
            ctrl.state = State::Air;
            ctrl.vel = swing::crawl_jump(normal, forward);
            return;
        } else {
            turn(ctrl);
            // Sprint (Shift) runs; a run begun at speed keeps on while
            // forward is held.
            if input.move_axis.length() < 0.2 {
                runner.wall_running = false;
            }
            let running = (input.crouch_held || runner.wall_running) && input.move_axis.length() > 0.2;
            runner.wall_running = running;
            let mv = if running && input.move_axis.y.abs() < 0.2 && input.move_axis.x.abs() < 0.2 { Vec2::Y } else { input.move_axis };
            let speed = if running { swing::WALL_RUN_SPEED } else { swing::CRAWL_SPEED };
            let before = ctrl.feet;
            let outcome = swing::crawl_step(world, &mut normal, &mut ctrl.feet, mv, speed, half, dt);
            ctrl.vel = (ctrl.feet - before) / dt.max(1e-3);
            match outcome {
                swing::CrawlOutcome::Crawling => {
                    runner.crawl = Some(normal);
                    ctrl.state = State::WallClimb { normal, t: 0.0 };
                }
                swing::CrawlOutcome::Topped if running => {
                    // Off the top at a run: up and over, flipping.
                    runner.crawl = None;
                    runner.wall_running = false;
                    runner.flip = true;
                    runner.since_web = 0.0;
                    ctrl.state = State::Air;
                    ctrl.vel = swing::wall_run_launch(normal);
                }
                swing::CrawlOutcome::Topped | swing::CrawlOutcome::Ground => {
                    runner.crawl = None;
                    runner.wall_running = false;
                    ctrl.vel = Vec3::ZERO;
                    ctrl.state = State::Ground;
                }
                swing::CrawlOutcome::Fell => {
                    runner.crawl = None;
                    runner.wall_running = false;
                    runner.flip = false;
                    ctrl.state = State::Air;
                    ctrl.vel = normal + if running { swing::wall_direction(normal, mv) * 4.0 } else { Vec3::ZERO };
                }
            }
            return;
        }
    }

    if runner.web.is_none() && web_held && runner.since_web > 0.2 {
        let grounded = matches!(ctrl.state, State::Ground);
        if grounded || matches!(ctrl.state, State::Air) {
            let grip = ctrl.feet + Vec3::Y * swing::GRIP_HEIGHT;
            if let Some(web) = swing::find_anchor(world, grip, forward) {
                if grounded {
                    // Off the ground first.
                    ctrl.vel.y = ctrl.vel.y.max(7.0);
                    ctrl.feet.y += 0.05;
                }
                let centre = ctrl.feet + Vec3::Y * half.y;
                ctrl.vel = swing::catch_pull(world, swing::catch_velocity(ctrl.vel, grip, &web), forward, centre);
                ctrl.state = State::Air;
                runner.web = Some(web);
            }
        }
    }
    let Some(web) = runner.web.as_mut() else {
        let speed = ctrl.horizontal_speed();
        ctrl.step(dt, input, world);
        // Jumping into a wall, pushing toward it, sticks (Faith wallruns
        // along walls, not into them); running into one runs up it.
        let into_wall = (mode.webs && input.move_axis.y > 0.5 && matches!(ctrl.state, State::Air | State::Ground))
            .then(|| swing::wall_ahead(world, ctrl.feet + Vec3::Y * half.y, forward, half))
            .flatten()
            .filter(|n| forward.dot(-*n) > 0.6);
        if let Some(normal) = into_wall {
            let air = matches!(ctrl.state, State::Air);
            if air || speed > 3.0 || input.crouch_held {
                runner.crawl = Some(normal);
                runner.wall_running = !air || input.crouch_held;
                ctrl.vel = Vec3::ZERO;
            }
        }
        return;
    };
    turn(ctrl);
    let push = (forward * input.move_axis.y + right * input.move_axis.x).clamp_length_max(1.0);
    let outcome = if web_held {
        swing::step(world, web, &mut ctrl.feet, &mut ctrl.vel, push, half, dt)
    } else {
        swing::Outcome::OverTheTop
    };
    ctrl.state = State::Air;
    match outcome {
        swing::Outcome::Swinging => {}
        swing::Outcome::Hit { normal } => {
            // Into a wall: stick to it. Onto a roof: Faith takes it from
            // there. The next web waits a moment longer.
            runner.web = None;
            runner.since_web = -0.35;
            if normal.y.abs() < 0.5 {
                runner.crawl = Some(Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero());
                ctrl.vel = Vec3::ZERO;
            } else if normal.y > 0.7 {
                ctrl.vel.y = ctrl.vel.y.min(0.0);
            }
        }
        swing::Outcome::OverTheTop => {
            // Let go: a front flip if it was fast.
            runner.flip = ctrl.vel.length() > 14.0;
            ctrl.vel = swing::release_velocity(ctrl.vel);
            runner.web = None;
            runner.since_web = 0.0;
        }
    }
    if let Some(web) = runner.web {
        mode.web = Some(web_line(ctrl.feet, right, web.visual));
    }
}

/// What Spider-Man is doing, for the body: in IW4 units.
fn spider_pose(runner: &Runner, mv: Vec2, webs: bool) -> body::Spider {
    let iw = |p: Vec3| Vec3::from_array(to_iw(p));
    let dir = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    let vel = dir(runner.ctrl.vel) / M;
    if !webs {
        return body::Spider::None;
    }
    if let Some(zip) = runner.zip {
        return body::Spider::Zip { anchor: iw(zip.visual) };
    }
    if let Some(web) = runner.web {
        return body::Spider::Web { anchor: iw(web.visual), vel };
    }
    if let Some(normal) = runner.crawl {
        let b = runner.ctrl.body();
        let wall = runner.ctrl.feet + Vec3::Y * (b.height * 0.5) - normal * (b.half_width + 0.04);
        return if runner.wall_running {
            let ahead = swing::wall_direction(normal, if mv.length() < 0.2 { Vec2::Y } else { mv });
            body::Spider::WallRun { normal: dir(normal), wall: iw(wall), dir: dir(ahead) }
        } else {
            body::Spider::Crawl { normal: dir(normal), wall: iw(wall), mv }
        };
    }
    if matches!(runner.ctrl.state, State::Air) {
        return body::Spider::Air { vel, since: runner.since_web.max(0.0), flip: runner.flip };
    }
    body::Spider::None
}

/// The web for the overlay: from the raised right hand to where it stuck.
fn web_line(feet: Vec3, right: Vec3, stuck: Vec3) -> ([f32; 3], [f32; 3]) {
    let shoulder = feet + Vec3::Y * 1.45 + right * 0.2;
    let hand = shoulder + (stuck - shoulder).normalize_or_zero() * 0.65;
    (to_iw(hand), to_iw(stuck))
}

/// A zip that ended on top of something (not in open air, not on a wall).
fn zip_landed_on_top(zip: &swing::Zip) -> bool {
    zip.normal.y > 0.5
}

/// This frame's controls: IW4's movement and jump binds, Mirror's Edge's own
/// keys for crouch (Shift, C, Ctrl), the 180 turn (Q) and attack (F or the
/// left button), and the pad as faith-runner lays it out. The mouse turns as
/// IW4's look settings turn it.
fn gather_input(
    mode: &FaithMode,
    actions: &net::ClientActionInput,
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    pad: &frame::NativeGamepadInput,
    runner: &mut Runner,
    look: &net::LookState,
) -> Input {
    let kb = &actions.client.kb;
    let free = !mode.input_blocked;
    let key = |k: KeyCode| free && keys.pressed(k);
    let script = |name: &str| mode.script_keys.iter().any(|k| k == name);
    let pad_held = |b: u32| free && pad.buttons & b != 0;
    let axis = |pos: bool, neg: bool| f32::from(i8::from(pos) - i8::from(neg));

    let mut mv = Vec2::new(
        axis(
            kb.moveright.active || script("right"),
            kb.moveleft.active || script("left"),
        ),
        axis(
            kb.forward.active || script("forward"),
            kb.back.active || script("back"),
        ),
    );
    let stick = Vec2::from_array(pad.move_axis);
    if free && stick.length() > 0.15 {
        mv += stick;
    }
    let held = Held {
        jump: kb.gostand.active || script("jump") || pad_held(frame::GAMEPAD_SOUTH | frame::GAMEPAD_LEFT_SHOULDER),
        crouch: key(KeyCode::ShiftLeft)
            || key(KeyCode::KeyC)
            || key(KeyCode::ControlLeft)
            || kb.movedown.active
            || kb.prone.active
            || script("crouch")
            || pad_held(frame::GAMEPAD_EAST | frame::GAMEPAD_LEFT_TRIGGER),
        turn: key(KeyCode::KeyQ) || script("turn") || pad_held(frame::GAMEPAD_NORTH),
        melee: key(KeyCode::KeyF)
            || (free && mouse.pressed(MouseButton::Left))
            || kb.melee.active
            || script("melee")
            || pad_held(frame::GAMEPAD_WEST),
    };
    let was = std::mem::replace(&mut runner.held, held);

    let short_delta = |i: usize| look.angles[i].wrapping_sub(runner.look_written[i]) as i16 as f32 / ANGLE2SHORT;
    Input {
        move_axis: mv.clamp_length_max(1.0),
        // Turning left (IW4 yaw up) and looking up (IW4 pitch down) are positive.
        look: Vec2::new(short_delta(1).to_radians(), -short_delta(0).to_radians()),
        jump_pressed: held.jump && !was.jump,
        jump_held: held.jump,
        crouch_pressed: held.crouch && !was.crouch,
        crouch_held: held.crouch,
        turn_pressed: held.turn && !was.turn,
        melee_pressed: held.melee && !was.melee,
        takedown_pressed: false,
        strafe_raw: mv.x.clamp(-1.0, 1.0),
    }
}

/// Off the course: a lethal fall puts her back where she stood a second or
/// two before it.
fn trail_ground(runner: &mut Runner, dt: f32) {
    let trail = &mut runner.ground;
    if runner.ctrl.state != State::Ground {
        return;
    }
    trail.since += dt;
    if trail.since < GROUND_EVERY {
        return;
    }
    trail.since = 0.0;
    if let Some((feet, yaw)) = trail.last {
        runner.ctrl.spawn = feet;
        runner.ctrl.spawn_yaw = yaw;
    }
    trail.last = Some((runner.ctrl.feet, runner.ctrl.yaw));
}

/// On the Rooftops course: its checkpoints, and the time trial from leaving
/// the start roof to the orange marker.
fn run_course(course: &Level, runner: &mut Runner, mode: &mut FaithMode, dt: f32) {
    let feet = runner.ctrl.feet;
    if let Some(i) = course.checkpoint_at(feet)
        && i > runner.checkpoint
    {
        runner.checkpoint = i;
        let checkpoint = &course.checkpoints[i];
        runner.ctrl.spawn = checkpoint.spawn;
        runner.ctrl.spawn_yaw = checkpoint.yaw;
        mode.flash = Some((format!("CHECKPOINT - {}", checkpoint.name), 0.0));
    }
    let at_start = course.checkpoint_at(feet) == Some(0);
    if at_start {
        // Back at the start (or never left): the next run starts from here.
        runner.checkpoint = 0;
        runner.ctrl.spawn = course.checkpoints[0].spawn;
        runner.ctrl.spawn_yaw = course.checkpoints[0].yaw;
        mode.timer = None;
    } else if mode.timer.is_none() && runner.checkpoint == 0 && runner.ctrl.state == State::Ground {
        mode.timer = Some(0.0);
    }
    if let Some(time) = &mut mode.timer {
        *time += dt;
        if course.in_finish(feet) {
            let time = *time;
            mode.timer = None;
            let best = mode.best.is_none_or(|b| time < b);
            if best {
                mode.best = Some(time);
            }
            mode.flash = Some((
                format!("FINISH {}{}", clock(time), if best { " - NEW BEST" } else { "" }),
                -2.0,
            ));
        }
    }
}

/// `faith check`: random sweeps and overlap tests around the Rooftops course,
/// answered by IW4's collision and by Faith's own boxes for the same course.
/// They should agree within the margins ([`TOUCH`] and IW4's stop short).
fn check_collision(course: &Level, clip: &sim::PlayerClip) -> String {
    let boxes = course.world();
    let iw4 = Iw4World { clip };
    let mut seed = 0x9e37_79b9_u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let (mut sweeps, mut sweep_misses, mut worst_t, mut overlaps, mut overlap_misses) = (0, 0, 0.0_f32, 0, 0);
    // Her body, and the thin slices she probes walls and ledges with.
    let shapes = [Vec3::new(0.3, 0.9, 0.3), Vec3::new(0.3, 0.02, 0.3), Vec3::new(0.3, 0.005, 0.3)];
    for n in 0..6000 {
        let half = shapes[n % shapes.len()];
        // Over the roofs: x -10..10, y -6..8, z 6..-190 (metres).
        let at = Vec3::new(random() * 20.0 - 10.0, random() * 14.0 - 6.0, 6.0 - random() * 196.0);
        if boxes.overlaps(&Aabb::from_center_size(at, half * 2.0)) {
            continue;
        }
        let mut delta = Vec3::new(random() - 0.5, random() - 0.5, random() - 0.5) * 6.0;
        if half.y < 0.1 {
            // The slices sweep level (walls) or straight down (ledge tops).
            delta = if n % 2 == 0 { Vec3::new(delta.x, 0.0, delta.z) } else { Vec3::new(0.0, -delta.y.abs(), 0.0) };
        }
        sweeps += 1;
        match (boxes.sweep(half, at, delta), iw4.sweep(half, at, delta)) {
            (None, None) => {}
            (Some(a), Some(b)) => {
                // Both stop short by a few mm; compare in metres along the move.
                let gap = (a.t - b.t).abs() * delta.length();
                worst_t = worst_t.max(gap);
                if gap > 0.02 || a.normal.dot(b.normal) < 0.99 {
                    sweep_misses += 1;
                }
            }
            (a, b) => {
                // A graze within the margins can go either way.
                let t = a.or(b).map_or(1.0, |h| h.t);
                if (1.0 - t) * delta.length() > 0.02 {
                    sweep_misses += 1;
                }
            }
        }
        let region = Aabb::from_center_size(at + delta * 0.5, Vec3::new(0.6, 1.8, 0.6));
        overlaps += 1;
        if boxes.overlaps(&region) != iw4.overlaps(&region) {
            // Only count it when the region is clearly in or clearly out.
            let shrunk = Aabb::from_center_size(region.center(), region.size() - Vec3::splat(0.02));
            let grown = Aabb::from_center_size(region.center(), region.size() + Vec3::splat(0.02));
            if boxes.overlaps(&shrunk) == boxes.overlaps(&grown) {
                overlap_misses += 1;
            }
        }
    }
    format!(
        "faith check: {sweeps} sweeps, {sweep_misses} disagree (worst stop difference {:.1} mm); \
         {overlaps} overlap tests, {overlap_misses} disagree",
        worst_t * 1000.0
    )
}

/// `m:ss.s`.
pub fn clock(seconds: f32) -> String {
    format!("{}:{:04.1}", (seconds / 60.0) as u32, seconds % 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_round_trip() {
        let p = [123.0, -456.0, 78.0];
        let back = to_iw(to_faith(p));
        assert!((0..3).all(|i| (back[i] - p[i]).abs() < 1e-3), "{back:?}");
        // IW4 up is Faith's +y; IW4 +y (left of +x) is Faith's -z.
        assert!(to_faith([0.0, 0.0, 100.0]).y > 2.5);
        assert!(to_faith([0.0, 100.0, 0.0]).z < -2.5);
    }

    #[test]
    fn faith_forward_is_the_iw4_view() {
        for yaw in [0.0_f32, 0.7, -2.0, 3.0] {
            let (iw_yaw, _) = iw_angles(yaw, 0.0);
            let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
            let iw = to_iw(fwd);
            let want = iw_yaw.to_radians();
            assert!((iw[0] * M - want.cos()).abs() < 1e-4 && (iw[1] * M - want.sin()).abs() < 1e-4, "yaw {yaw}");
        }
        // Looking up in Faith is a negative IW4 pitch.
        assert!(iw_angles(0.0, 0.3).1 < 0.0);
    }
}

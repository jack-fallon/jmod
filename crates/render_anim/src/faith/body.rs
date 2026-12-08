//! The MW2 soldier's body for Faith Runner. Mirror's Edge's own animations
//! need its install, so each move is played with the nearest of MW2's player
//! animations — run and sprint, the jumps and landings, the mantles over and
//! up by height, the ladder climb for walls and ledges, the melee swings —
//! set on the player as PMove's animation script would set them (so other
//! players see them too). What MW2 has no animation for is turned or tilted
//! on top: leaning off the wall on a wallrun, lying back in a slide, the
//! roll. Locally the body is drawn in first person too, its head left out
//! and set a little behind the eye, so looking down shows arms and legs.

use bevy::prelude::*;
use faith_move::{Controller, Event, MeleeKind, State, TraverseKind};

/// Indices into MW2's multiplayer animation tree, by what they show.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BodyAnims {
    idle: u16,
    walk: u16,
    run: u16,
    sprint: u16,
    crouch_idle: u16,
    crouch_run: u16,
    jump_run: u16,
    jump_stand: u16,
    land_run: u16,
    land_stand: u16,
    climb_up: u16,
    climb_down: u16,
    stumble: u16,
    melee_left: u16,
    melee_right: u16,
    /// Mantling over something low, mid, high.
    over: [u16; 3],
    /// Crawling on the belly (forward, back, left, right) and lying still:
    /// turned onto a wall, Spider-Man's crawl.
    crawl: [u16; 4],
    prone: u16,
    /// Mantling up onto a ledge, by its height in units.
    up: [(f32, u16); 7],
}

impl BodyAnims {
    /// The tree's indices; `None` until MW2's animation tree is compiled.
    pub(super) fn resolve(tree: &assets::CompiledAnimTreeDefinition) -> Option<Self> {
        let find = |names: &[&str]| names.iter().find_map(|n| tree.index_of(n));
        if std::env::var_os("IW4L_FAITH_ANIMS").is_some() {
            let names: Vec<&str> = (0..tree.node_count() as u16)
                .filter_map(|i| tree.node(i).map(|n| n.name.as_str()))
                .filter(|n| ["prone", "crawl", "fall", "jump", "air", "dive", "swim", "climb", "ladder", "death", "pain", "flip", "roll", "hang"].iter().any(|k| n.contains(k)))
                .collect();
            diag::info!(World, "faith anims: {}", names.join(" "));
        }
        let run = find(&["pb_combatrun_forward_loop_unarmed", "pb_pistol_run_fast", "pb_run_fast"])?;
        let idle = find(&["pb_stand_alert_unarmed", "pb_stand_alert"]).unwrap_or(run);
        let crouch_idle = find(&["pb_crouch_alert_unarmed", "pb_crouch_alert"]).unwrap_or(idle);
        let jump_run = find(&["pb_runjump_takeoff"]).unwrap_or(run);
        let climb_up = find(&["pb_climbup"]).unwrap_or(idle);
        let mantle = |height: u32| find(&[&format!("mp_mantle_up_{height}")]).unwrap_or(climb_up);
        let over = |kind: &str| find(&[&format!("mp_mantle_over_{kind}")]).unwrap_or(jump_run);
        Some(Self {
            idle,
            walk: find(&["pb_stand_shoot_walk_forward_unarmed", "pb_combatwalk_forward_loop_pistol"]).unwrap_or(run),
            run,
            sprint: find(&["pb_sprint", "pb_sprint_hold"]).unwrap_or(run),
            crouch_idle,
            crouch_run: find(&["pb_crouch_run_forward_unarmed", "pb_crouch_walk_forward_unarmed"]).unwrap_or(crouch_idle),
            jump_run,
            jump_stand: find(&["pb_standjump_takeoff"]).unwrap_or(jump_run),
            land_run: find(&["pb_runjump_land"]).unwrap_or(run),
            land_stand: find(&["pb_standjump_land"]).unwrap_or(idle),
            climb_up,
            climb_down: find(&["pb_climbdown"]).unwrap_or(climb_up),
            stumble: find(&["pb_stumble_forward", "pb_stumble_walk_forward"]).unwrap_or(crouch_idle),
            melee_left: find(&["pt_melee_left2right", "pt_melee_left2left_1"]).unwrap_or(0),
            melee_right: find(&["pt_melee_right2left", "pt_melee_right2right_1"]).unwrap_or(0),
            over: [over("low"), over("mid"), over("high")],
            up: [21, 27, 33, 39, 45, 51, 57].map(|h| (h as f32, mantle(h))),
            crawl: ["pb_prone_crawl", "pb_prone_crawl_back", "pb_prone_crawl_left", "pb_prone_crawl_right"]
                .map(|n| find(&[n]).unwrap_or(crouch_idle)),
            prone: find(&["pb_prone_hold", "pb_prone_aim"]).unwrap_or(crouch_idle),
        })
    }

    /// The mantle up for a ledge `rise` units above the feet.
    fn mantle_up(&self, rise: f32) -> u16 {
        self.up
            .iter()
            .min_by(|a, b| (a.0 - rise).abs().total_cmp(&(b.0 - rise).abs()))
            .map_or(self.climb_up, |&(_, anim)| anim)
    }

    /// The mantle over for an obstacle `rise` units high.
    fn mantle_over(&self, rise: f32) -> u16 {
        self.over[if rise < 36.0 { 0 } else if rise < 50.0 { 1 } else { 2 }]
    }
}

/// Metres to IW4 units, for heights.
const UNITS: f32 = 1.0 / 0.0254;

/// Where the upper chest (`j_spine4`, the shoulders' root) sits under the
/// eye in first person, in units. MW2's runs lean the torso well forward:
/// held by the neck, the shoulders fell behind the camera and the arms could
/// not reach into view.
const CHEST_BEHIND_EYE: f32 = 1.0;
const CHEST_BELOW_EYE: f32 = 16.0;

/// Seconds a landing holds the legs before running takes over again.
const LAND_HOLD: f32 = 0.3;

/// What the body plays, and the turn on top of it.
#[derive(Default)]
pub(super) struct Body {
    legs: u16,
    torso: u16,
    /// Packed values last set (index and restart toggle).
    legs_raw: u16,
    torso_raw: u16,
    /// A one-shot holds the legs (a jump until landing, a landing) or the
    /// torso (a melee swing) for this many seconds more.
    legs_hold: f32,
    torso_hold: f32,
    airborne_anim: bool,
    /// Smoothed lean, in degrees: off the wall (wallrun), back (slide).
    wall_lean: f32,
    back_lean: f32,
    /// Left and right arm, smoothed.
    arms: [Arm; 2],
    /// Left and right leg (only a kick moves them), smoothed.
    leg_reach: [Arm; 2],
    /// A kick: which leg (0 left, 1 right), its kind, seconds into it.
    kick: Option<(usize, MeleeKind, f32)>,
    /// Left and right fist closure, smoothed.
    fists: [f32; 2],
    /// A punch: which hand (left) and seconds into it.
    punch: Option<(bool, f32)>,
    /// Smoothed spine straightening, degrees.
    straighten: f32,
    /// The body's up while hanging from a web (zero until first used).
    web_up: Vec3,
    /// Spider-Man's turn of the body (smoothed between his poses), the gait
    /// clock of a crawl or wall run (radians), and which hand holds the web.
    spider_turn: Option<Quat>,
    gait: f32,
    web_hand: usize,
    /// A wall crawl's hands and feet (left hand, right hand, left foot, right
    /// foot), each held on the wall until it steps; the way the body faces
    /// along the wall; its last place (for its speed); the lift of the step
    /// under way (0..1, for the body's bob).
    grips: [Grip; 4],
    crawl_facing: Option<Vec3>,
    crawl_last: Option<Vec3>,
    crawl_bob: f32,
    /// Spider-Man's variety: the style of the web under way (picked as it
    /// sticks), the trick of the fall under way (picked as he lets go), a
    /// superhero landing's seconds, and the dice.
    swing_style: SwingStyle,
    air_trick: AirTrick,
    landing: Option<f32>,
    last_spider: Spider,
    dice: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SwingStyle {
    /// One hand on the web, the other out, legs trailing (tucking as he rises).
    #[default]
    OneHand,
    /// Both hands on the web, knees up.
    TwoHands,
    /// One hand on the web, one knee up and the other leg back.
    Split,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AirTrick {
    /// Arms swept back, diving the way he flies.
    #[default]
    Dive,
    /// Arms and legs wide, steering the fall.
    Spread,
    /// Balled up.
    Tuck,
    /// The next web's hand already reaching ahead, legs split.
    Reach,
    /// Off a fast web: over forward once.
    FrontFlip,
    /// Off a fast web: a full twist about the way he flies.
    Corkscrew,
    /// Off a fast web going up: over backwards.
    BackFlip,
}

/// Seconds a superhero landing holds, and how long a fall (or a trick) earns
/// one.
const LANDING_TIME: f32 = 0.7;
const LANDING_AFTER: f32 = 1.5;

/// `IW4L_SPIDER_LANDING_AFTER` overrides the fall a landing needs (tests).
fn landing_after() -> f32 {
    static AFTER: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *AFTER.get_or_init(|| {
        std::env::var("IW4L_SPIDER_LANDING_AFTER").ok().and_then(|v| v.parse().ok()).unwrap_or(LANDING_AFTER)
    })
}

/// One hand or foot on the wall in a crawl (IW4 units, world).
#[derive(Clone, Copy, Default)]
struct Grip {
    at: Vec3,
    /// A step under way: where it left, and how far through (0..1).
    from: Vec3,
    step: Option<f32>,
}

/// A crawl's hands and feet at rest, in the body's frame (x along the way it
/// faces, y left, z off the wall), inches: hands wide about the head with
/// the elbows bent, feet wide below the hips, the two sides a little out of
/// step (left hand and right foot ahead).
const CRAWL_HOMES: [Vec3; 4] = [
    Vec3::new(7.0, 19.0, 0.0),
    Vec3::new(2.0, -19.0, 0.0),
    Vec3::new(-43.0, 15.0, 0.0),
    Vec3::new(-37.0, -16.0, 0.0),
];
/// How far a grip may fall behind its rest place before it steps, how long a
/// step takes, and how far it lifts off the wall (inches, seconds).
const CRAWL_STRIDE: f32 = 9.0;
const CRAWL_STEP_TIME: f32 = 0.2;
const CRAWL_LIFT: f32 = 6.0;

/// One arm's goal as it eases between states: a point in the world (a ledge,
/// the wall, in the view) and an offset from the shoulder (the swing),
/// blended by `relative`.
#[derive(Default)]
struct Arm {
    /// A world point, IW4 units.
    point: Vec3,
    /// Off the shoulder, in the body's frame (x forward, y left, z up).
    offset: Vec3,
    relative: f32,
    /// Toward where the elbow bends, world axes.
    pole: Vec3,
    weight: f32,
}

/// What an arm wants this frame: a world point, or an offset from the
/// shoulder in the body's frame; each with the elbow's pole (world axes).
#[derive(Clone, Copy)]
enum Want {
    Point(Vec3, Vec3),
    Shoulder(Vec3, Vec3),
}

/// What the body follows this frame, in IW4 units and degrees.
pub(super) struct BodyInput {
    pub feet: Vec3,
    /// The body's facing (a slide keeps its own).
    pub yaw_deg: f32,
    pub view_yaw_deg: f32,
    pub view_pitch_deg: f32,
    pub eye: Vec3,
    /// Faith's footstep phase (one cycle, two steps).
    pub step_phase: f32,
    pub roll_time: f32,
    pub melee_pressed: bool,
    pub third_person: bool,
    /// Spider-Man's moves (`swing`), which pose the body their own way.
    pub spider: Spider,
    pub dt: f32,
}

/// What Spider-Man is doing, in IW4 units (positions, units/s) and unit
/// vectors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Spider {
    #[default]
    None,
    /// Hanging from a web stuck at `anchor`, moving `vel`.
    Web { anchor: Vec3, vel: Vec3 },
    /// Pulled along a web toward `anchor`.
    Zip { anchor: Vec3 },
    /// On a wall (`normal` points out of it, `wall` is the point of it
    /// behind the body), the move keys pushing `mv` (x right, y up).
    Crawl { normal: Vec3, wall: Vec3, mv: Vec2 },
    /// Running on a wall as if it were the floor, toward `dir`.
    WallRun { normal: Vec3, wall: Vec3, dir: Vec3 },
    /// In the air between webs: moving `vel`, `since` seconds after letting
    /// go, flipping if `flip`.
    Air { vel: Vec3, since: f32, flip: bool },
}

impl Spider {
    fn airborne(self) -> bool {
        matches!(self, Spider::Web { .. } | Spider::Zip { .. } | Spider::Air { .. })
    }
}

/// A front flip off a web: how long it takes.
const FLIP_TIME: f32 = 0.62;

/// One frame's pick for the player state, and where to draw the body.
pub(super) struct BodyFrame {
    pub legs_anim: i32,
    pub torso_anim: i32,
    /// Feet placement with yaw, tilt and roll, in IW4 units (z up).
    pub placement: Transform,
    /// Left and right hand reaching, in body model space.
    pub arms: [Option<crate::ArmReach>; 2],
    /// Degrees the camera dips (looks down) on its own, toward the hands on
    /// a vault or mantle, as Mirror's Edge's camera does.
    pub view_dip: f32,
    /// In first person, the neck bone's place under the eye (model space).
    pub neck: Vec3,
    /// Degrees the spine is turned back upright (MW2's hunch).
    pub straighten: f32,
    /// Left and right leg reaching (a kick), in body model space.
    pub legs: [Option<crate::ArmReach>; 2],
    /// Left and right fist closure.
    pub fists: [f32; 2],
}

impl Body {
    /// Picks this frame's animations from Faith's state and moves, and the
    /// turn to draw the body with. `feet` is in IW4 units, `yaw_deg` the
    /// body's facing.
    /// A roll of the dice in 0..n (xorshift).
    fn roll(&mut self, n: u32) -> u32 {
        if self.dice == 0 {
            self.dice = 0x9e37_79b9;
        }
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice % n.max(1)
    }

    /// Picks a new web's style, a new fall's trick, and starts a landing.
    fn spider_variety(&mut self, ctrl: &Controller, input: &BodyInput) {
        let (was, now) = (self.last_spider, input.spider);
        let kind = |s: Spider| std::mem::discriminant(&s);
        if kind(was) != kind(now) {
            match now {
                Spider::Web { .. } => {
                    self.swing_style = match self.roll(5) {
                        0 | 1 => SwingStyle::OneHand,
                        2 | 3 => SwingStyle::Split,
                        _ => SwingStyle::TwoHands,
                    };
                    diag::info!(World, "Spider: swing {:?}", self.swing_style);
                }
                Spider::Air { vel, flip, .. } => {
                    let trick = if flip {
                        match self.roll(4) {
                            0 | 1 => AirTrick::FrontFlip,
                            2 => AirTrick::Corkscrew,
                            _ if vel.z > 150.0 => AirTrick::BackFlip,
                            _ => AirTrick::Corkscrew,
                        }
                    } else {
                        match self.roll(5) {
                            0 | 1 => AirTrick::Dive,
                            2 => AirTrick::Spread,
                            3 => AirTrick::Reach,
                            _ => AirTrick::Tuck,
                        }
                    };
                    self.air_trick = trick;
                    diag::info!(World, "Spider: air {trick:?}");
                }
                Spider::None => {
                    // Down from a long fall or a trick: a superhero landing,
                    // unless he lands running.
                    if let Spider::Air { since, flip, .. } = was
                        && (since > landing_after() || flip)
                        && matches!(ctrl.state, State::Ground)
                        && ctrl.horizontal_speed() < 9.0
                    {
                        self.landing = Some(0.0);
                        diag::info!(World, "Spider: hero landing after {since:.2}s");
                    }
                }
                _ => {}
            }
        }
        self.last_spider = now;
        if let Some(t) = &mut self.landing {
            *t += input.dt;
            let moving = ctrl.horizontal_speed() > 2.5 && *t > 0.25;
            if *t > LANDING_TIME || moving || input.spider != Spider::None || !matches!(ctrl.state, State::Ground) {
                self.landing = None;
            }
        }
    }

    /// The spin of an air trick at `since` seconds into the fall: its axis
    /// (world) and turn so far, about the hips.
    fn trick_spin(&self, input: &BodyInput, facing: Quat) -> Option<(Vec3, f32)> {
        let Spider::Air { vel, since, flip: true } = input.spider else {
            return None;
        };
        let length = match self.air_trick {
            AirTrick::Corkscrew => FLIP_TIME * 1.15,
            _ => FLIP_TIME,
        };
        if since >= length {
            return None;
        }
        let t = (since / length).clamp(0.0, 1.0);
        let turn = (t * t * (3.0 - 2.0 * t)) * std::f32::consts::TAU;
        let right = facing * -Vec3::Y;
        let ahead = Vec3::new(vel.x, vel.y, 0.0).try_normalize().unwrap_or(facing * Vec3::X);
        Some(match self.air_trick {
            AirTrick::Corkscrew => (ahead, turn),
            AirTrick::BackFlip => (right, -turn),
            _ => (right, turn),
        })
    }

    pub(super) fn update(&mut self, anims: &BodyAnims, ctrl: &Controller, input: &BodyInput) -> BodyFrame {
        self.spider_variety(ctrl, input);
        let (melee_pressed, dt) = (input.melee_pressed, input.dt);
        self.legs_hold = (self.legs_hold - dt).max(0.0);
        self.torso_hold = (self.torso_hold - dt).max(0.0);
        let speed = ctrl.horizontal_speed();
        let moving_fast = speed > 2.0;

        // One-shots from this frame's moves.
        let mut legs_shot: Option<(u16, f32)> = None;
        for event in &ctrl.events {
            match *event {
                Event::Jump | Event::WallJump => {
                    legs_shot = Some((if moving_fast { anims.jump_run } else { anims.jump_stand }, f32::INFINITY));
                    self.airborne_anim = true;
                }
                Event::Land { .. } => {
                    legs_shot = Some((if moving_fast { anims.land_run } else { anims.land_stand }, LAND_HOLD));
                    self.airborne_anim = false;
                }
                Event::HardLand | Event::LandOnBack => legs_shot = Some((anims.stumble, 0.8)),
                Event::Melee { kind: kind @ (MeleeKind::Punch | MeleeKind::Crouch), left } => {
                    let _ = kind;
                    self.punch = Some((left, 0.0));
                    let swing = if left { anims.melee_left } else { anims.melee_right };
                    if swing != 0 {
                        self.set_torso(swing, true);
                        self.torso_hold = 0.5;
                    }
                }
                Event::Melee { kind, left } => self.kick = Some((usize::from(!left), kind, 0.0)),
                Event::Barge { hands: false } => self.kick = Some((1, MeleeKind::AirKick, 0.0)),
                _ => {}
            }
        }
        if melee_pressed && self.torso_hold == 0.0 && anims.melee_right != 0 && ctrl.melee.is_some() && self.kick.is_none() {
            self.set_torso(anims.melee_right, true);
            self.torso_hold = 0.5;
        }

        // What the state itself shows.
        let (state_anim, holds) = match ctrl.state {
            State::Ground | State::StepUp { .. } | State::Barge { .. } | State::Vertigo { .. } | State::Takedown { .. } => {
                self.airborne_anim = false;
                let anim = match (ctrl.crouched, speed) {
                    (true, s) if s < 0.3 => anims.crouch_idle,
                    (true, _) => anims.crouch_run,
                    (false, s) if s < 0.3 => anims.idle,
                    (false, s) if s < 2.5 => anims.walk,
                    (false, s) if s < 5.0 => anims.run,
                    _ => anims.sprint,
                };
                (anim, false)
            }
            State::Air | State::AirBarge { .. } | State::SwingJump { .. } => {
                // Walked off something: the running jump, held.
                if !self.airborne_anim && self.legs_hold == 0.0 {
                    self.airborne_anim = true;
                    legs_shot.get_or_insert((anims.jump_run, f32::INFINITY));
                }
                (self.legs, true)
            }
            State::WallRun { .. } => (anims.sprint, false),
            State::WallClimb { .. }
            | State::WallClimbTurned { .. }
            | State::LedgeHang { .. }
            | State::GrabTransfer { .. }
            | State::IntoClimb { .. }
            | State::ClimbExit { .. }
            | State::ZipLine { .. }
            | State::Swing { .. } => (anims.climb_up, false),
            State::Climb { mv, fast, .. } => {
                let down = fast || mv.is_some_and(|m| m.down);
                (if down { anims.climb_down } else { anims.climb_up }, false)
            }
            State::Slide { .. } | State::RumpSlide { .. } | State::Roll { .. } => (anims.crouch_idle, false),
            State::Stunned { .. } | State::Stumble { .. } | State::LayOnGround { .. } | State::SoftLand { .. } => {
                (anims.stumble, false)
            }
            State::Balance { .. } => (anims.walk, false),
            State::Vault(v) => (anims.mantle_over((v.over.y - v.from.y) * UNITS), true),
            State::Traverse(t) => {
                let rise = (t.to.y - t.from.y) * UNITS;
                let anim = match t.kind {
                    TraverseKind::Vault => anims.mantle_over(rise),
                    TraverseKind::Mantle | TraverseKind::PullUp => anims.mantle_up(rise),
                    TraverseKind::SpringBoard => anims.jump_run,
                };
                (anim, true)
            }
        };

        // Spider-Man: a crawl and a wall run show their own clips; between
        // webs the legs keep the jump, never a run.
        let (state_anim, holds) = match input.spider {
            Spider::Crawl { mv, .. } => {
                legs_shot = None;
                self.legs_hold = 0.0;
                self.airborne_anim = false;
                // The body turns to face the way it crawls: always forward.
                let anim = if mv.length() > 0.3 { anims.crawl[0] } else { anims.prone };
                (anim, false)
            }
            Spider::WallRun { .. } => {
                legs_shot = None;
                self.legs_hold = 0.0;
                self.airborne_anim = false;
                (anims.sprint, false)
            }
            spider if spider.airborne() => {
                if self.legs != anims.jump_run && self.legs != anims.jump_stand {
                    legs_shot = Some((anims.jump_run, f32::INFINITY));
                    self.airborne_anim = true;
                }
                (self.legs, true)
            }
            _ if self.landing.is_some() => {
                legs_shot = None;
                self.legs_hold = 0.0;
                (anims.crouch_idle, false)
            }
            _ => (state_anim, holds),
        };
        self.gait += dt
            * std::f32::consts::TAU
            * match input.spider {
                Spider::Crawl { mv, .. } => 1.6 * mv.length().min(1.0),
                Spider::WallRun { .. } => 2.8,
                _ => 0.0,
            };

        // A mantle or vault starts its clip once and plays through it.
        if holds && !matches!(ctrl.state, State::Air | State::AirBarge { .. } | State::SwingJump { .. }) {
            if state_anim != self.legs {
                legs_shot = Some((state_anim, f32::INFINITY));
            }
        } else if !holds && self.legs_hold.is_infinite() {
            // The held one-shot's state is over.
            self.legs_hold = 0.0;
        }
        match legs_shot {
            Some((anim, hold)) => {
                self.set_legs(anim, true);
                self.legs_hold = hold;
            }
            None if self.legs_hold == 0.0 && !holds => self.set_legs(state_anim, false),
            None => {}
        }
        if self.torso_hold == 0.0 {
            self.torso = self.legs;
            self.torso_raw = self.legs_raw;
        }

        let placement = self.placement(ctrl, input, dt);
        self.crawl_grips(input, &placement);
        let arms = self.arms(ctrl, input, &placement);
        let half_sine = |frac: f32| (frac.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
        let legs = self.kick_legs(input, &placement);
        let kicking = self.kick.is_some();
        let view_dip = match ctrl.state {
            _ if kicking => 10.0,
            State::Traverse(t) if !matches!(t.kind, TraverseKind::SpringBoard) => 20.0 * half_sine(t.t / t.dur.max(0.01)),
            State::Vault(v) => 15.0 * half_sine(v.t / 0.6),
            _ => 0.0,
        };
        // Upright on her feet; mantles, climbs and the air keep MW2's bend.
        let upright = match ctrl.state {
            State::Ground | State::StepUp { .. } | State::Barge { .. } | State::Vertigo { .. } | State::WallRun { .. } => 20.0,
            _ => 0.0,
        };
        self.straighten += (upright - self.straighten) * (1.0 - (-dt * 8.0).exp());
        let level = Quat::from_rotation_z(input.view_yaw_deg.to_radians()) * Vec3::X;
        // Looking down, the body steps back under the camera: legs and feet
        // in view rather than a wall of chest and collar.
        let down = ((input.view_pitch_deg - 25.0) / 40.0).clamp(0.0, 1.0);
        let neck = input.eye - level * (CHEST_BEHIND_EYE + 9.0 * down) - Vec3::Z * CHEST_BELOW_EYE;
        BodyFrame {
            legs_anim: i32::from(self.legs_raw),
            torso_anim: i32::from(self.torso_raw),
            neck: placement.rotation.inverse() * (neck - placement.translation),
            placement,
            arms,
            view_dip,
            straighten: self.straighten,
            legs,
            fists: self.fists,
        }
    }

    /// The arms, always unarmed (MW2's own run, jump and mantle animations
    /// carry a rifle, so their arms never show). Mirror's Edge style: hanging
    /// relaxed when standing, swinging against the legs on a walk, bent and
    /// pumping on a run (in first person, up into the bottom of the view),
    /// reaching ahead in the air, planted on what she vaults, gripping the
    /// ledge she hangs from or pulls up onto, on the wall she runs or climbs,
    /// out for balance, a punch.
    fn arms(&mut self, ctrl: &Controller, input: &BodyInput, placement: &Transform) -> [Option<crate::ArmReach>; 2] {
        let dt = input.dt;
        let (sy, cy) = input.view_yaw_deg.to_radians().sin_cos();
        let (sp, cp) = input.view_pitch_deg.to_radians().sin_cos();
        let fwd = Vec3::new(cp * cy, cp * sy, -sp);
        let right = Vec3::new(sy, -cy, 0.0);
        let up = Vec3::new(sp * cy, sp * sy, cp);
        let level = Vec3::new(cy, sy, 0.0);
        // A point in the view: right, up, forward, in metres.
        let cam = |r: f32, u: f32, f: f32| input.eye + (right * r + up * u + fwd * f) * UNITS;
        let iw = |p: Vec3| Vec3::new(p.x, -p.z, p.y) * UNITS;
        let wall = |n: Vec3| Vec3::new(n.x, -n.z, 0.0).normalize_or_zero();
        let speed = ctrl.horizontal_speed();
        let phase = input.step_phase.sin();
        let to_model = placement.rotation.inverse();
        // Body-frame directions (x forward, y left, z up) for poles.
        let body = |v: Vec3| placement.rotation * v;

        // Index 0 is the left arm, 1 the right; `side` is +1 left, -1 right.
        let side = |i: usize| if i == 0 { 1.0 } else { -1.0 };
        // Off the shoulder in the body's frame: forward, out, up (metres).
        let from_shoulder = |i: usize, fwd: f32, out: f32, up: f32| -> Want {
            Want::Shoulder(Vec3::new(fwd, out * side(i), up) * UNITS, body(Vec3::new(-1.0, 0.6 * side(i), -0.4)))
        };
        let at = |target: Vec3, pole: Vec3| Want::Point(target, pole);
        let down_out = |i: usize| right * -side(i) - up;
        let grip = |at_point: Vec3, across: Vec3, half: f32, i: usize| at_point - across * half * side(i) * UNITS;

        // Arms against the legs: the left one forward when `swing` > 0.
        let swing = |i: usize| phase * side(i);
        let ground = |i: usize| -> Want {
            let s = swing(i);
            if ctrl.crouched {
                return from_shoulder(i, 0.18 + 0.08 * s, 0.1, -0.42);
            }
            if speed < 0.3 {
                return from_shoulder(i, 0.05, 0.04, -0.52);
            }
            if speed < 2.5 {
                // Walking: nearly straight arms, a small swing.
                let k = speed / 2.5;
                return from_shoulder(i, 0.04 + 0.18 * k * s, 0.05, -0.5 + 0.03 * k * s.abs());
            }
            // Running: elbows bent near square, hands from hip to chest.
            let k = ((speed - 2.5) / 3.0).clamp(0.0, 1.0);
            if !input.third_person {
                // First person: the forward hand comes up into the bottom
                // corner of the view, the other drops out of it.
                let s = -s;
                let r = -side(i) * 0.2;
                return at(cam(r, -0.22 + 0.12 * s, 0.34 + 0.18 * s), down_out(i));
            }
            from_shoulder(i, 0.08 + (0.18 + 0.08 * k) * s, 0.08, -0.33 + (0.06 + 0.04 * k) * s)
        };

        let mut want: [Want; 2] = std::array::from_fn(|i| match ctrl.state {
            State::Ground | State::StepUp { .. } | State::Barge { .. } | State::Vertigo { .. } | State::Takedown { .. } => {
                ground(i)
            }
            State::Air | State::AirBarge { .. } | State::SwingJump { .. } => {
                // Forward for balance; in first person up into the view.
                if input.third_person {
                    from_shoulder(i, 0.28, 0.22, -0.14)
                } else {
                    at(cam(-side(i) * 0.26, -0.18, 0.45), down_out(i))
                }
            }
            State::WallRun { normal, .. } => {
                let n = wall(normal);
                // The hand on the wall's side touches it; the other swings.
                let wall_hand = usize::from(n.dot(right) < 0.0);
                if i == wall_hand {
                    at(input.eye + (level * 0.3 - Vec3::Z * 0.2 - n * 0.45) * UNITS, n - Vec3::Z)
                } else {
                    let s = swing(i);
                    from_shoulder(i, 0.1 + 0.2 * s, 0.12, -0.3 + 0.08 * s)
                }
            }
            State::WallClimb { normal, t } | State::WallClimbTurned { normal, t } => {
                let n = wall(normal);
                let across = n.cross(Vec3::Z);
                let lift = 0.15 + 0.12 * (t * 9.0 + side(i) * 1.6).sin();
                at(input.eye + (-n * 0.35 + Vec3::Z * lift + across * side(i) * 0.2) * UNITS, n - Vec3::Z)
            }
            State::LedgeHang { normal, ledge_y, .. } | State::GrabTransfer { normal, ledge_y, .. } => {
                let n = wall(normal);
                let mut point = input.eye - n * 0.3 * UNITS;
                point.z = ledge_y * UNITS + 1.0;
                // Across the wall to her right (n points back at her).
                at(grip(point, Vec3::Z.cross(n), 0.25, i), n - Vec3::Z)
            }
            State::Vault(v) => {
                if v.t < 0.55 {
                    at(grip(iw(v.hand), right, 0.2, i), down_out(i))
                } else {
                    from_shoulder(i, 0.25, 0.25, -0.3)
                }
            }
            State::Traverse(t) if !matches!(t.kind, TraverseKind::SpringBoard) => {
                if t.t / t.dur.max(0.01) < 0.75 {
                    // On the ledge's edge, not where the feet end up.
                    let (from, to) = (iw(t.from), iw(t.to));
                    let mut point = from + (to - from) * 0.35;
                    point.z = to.z + 1.0;
                    at(grip(point, right, 0.22, i), down_out(i))
                } else {
                    from_shoulder(i, 0.2, 0.15, -0.4)
                }
            }
            State::Climb { .. } | State::IntoClimb { .. } | State::ClimbExit { .. } => {
                let alt = (input.feet.z * 0.25).sin() * 0.1 * side(i);
                at(cam(-side(i) * 0.2, 0.12 + alt, 0.35), down_out(i))
            }
            State::Slide { .. } | State::RumpSlide { .. } => {
                // One hand trailing low for the ground, the other ahead.
                if i == 1 { from_shoulder(i, -0.2, 0.3, -0.45) } else { from_shoulder(i, 0.3, 0.2, -0.25) }
            }
            State::Roll { .. } => from_shoulder(i, 0.25, 0.1, -0.3),
            State::Stunned { .. } | State::Stumble { .. } | State::LayOnGround { .. } | State::SoftLand { .. } => {
                from_shoulder(i, 0.3, 0.18, -0.4)
            }
            State::Balance { .. } => from_shoulder(i, 0.0, 0.6, -0.12),
            State::Swing { .. } | State::ZipLine { .. } => at(cam(-side(i) * 0.15, 0.4, 0.15), down_out(i)),
            State::Traverse(_) => from_shoulder(i, 0.2, 0.2, -0.3),
        });
        // Spider-Man's arms.
        let g = self.gait;
        match input.spider {
            Spider::Web { anchor, .. } => {
                // The hand on the web's side holds it; the other reaches out.
                let left_of = (anchor - input.feet).dot(Quat::from_rotation_z(input.yaw_deg.to_radians()) * Vec3::Y);
                if left_of > 20.0 {
                    self.web_hand = 0;
                } else if left_of < -20.0 {
                    self.web_hand = 1;
                }
                let (hand, other) = (self.web_hand, 1 - self.web_hand);
                want[hand] = at(anchor, body(Vec3::new(-1.0, 0.6 * side(hand), -0.4)));
                want[other] = match self.swing_style {
                    SwingStyle::TwoHands => at(anchor, body(Vec3::new(-1.0, 0.6 * side(other), -0.4))),
                    SwingStyle::Split => from_shoulder(other, 0.05, 0.55, 0.05),
                    SwingStyle::OneHand => from_shoulder(other, 0.25, 0.45, -0.1),
                };
            }
            Spider::Zip { anchor } => {
                // Both hands on the line, hauling.
                for i in 0..2 {
                    want[i] = at(anchor, body(Vec3::new(-1.0, 0.8 * side(i), -0.3)));
                }
            }
            Spider::Crawl { .. } => {
                // Hands held on the wall where they last landed, elbows bent
                // out and away from it.
                for i in 0..2 {
                    want[i] = at(self.grips[i].at, body(Vec3::new(-0.6, 1.0 * side(i), 0.7)));
                }
            }
            Spider::WallRun { .. } => {
                // A sprint's arms, pumping with the stride.
                for i in 0..2 {
                    let s = (g + if i == 0 { 0.0 } else { std::f32::consts::PI }).sin();
                    want[i] = from_shoulder(i, 0.1 + 0.26 * s, 0.08, -0.32 + 0.08 * s);
                }
            }
            Spider::Air { flip, since, .. } => {
                let spinning = flip && since < FLIP_TIME * 1.15;
                let reach = self.web_hand;
                for i in 0..2 {
                    want[i] = match self.air_trick {
                        // Tucked into the flip or the ball.
                        _ if spinning => from_shoulder(i, 0.35, 0.16, -0.3),
                        AirTrick::Tuck => from_shoulder(i, 0.32, 0.14, -0.28),
                        AirTrick::Spread => from_shoulder(i, 0.02, 0.66, 0.1),
                        AirTrick::Reach if i == reach => from_shoulder(i, 0.55, 0.12, 0.28),
                        AirTrick::Reach => from_shoulder(i, -0.3, 0.35, -0.15),
                        // Swept back along the body.
                        AirTrick::Dive => from_shoulder(i, -0.22, 0.28, -0.32),
                        // A trick's arms once it has turned: spread.
                        _ => from_shoulder(i, 0.08, 0.6, 0.18),
                    };
                }
            }
            Spider::None => {}
        }
        // A superhero landing: one hand flat on the ground ahead, the other
        // out behind.
        if self.landing.is_some() {
            let facing = Quat::from_rotation_z(input.yaw_deg.to_radians());
            let (ahead, left) = (facing * Vec3::X, facing * Vec3::Y);
            let hand = self.web_hand;
            let ground = input.feet + ahead * 11.0 + left * (6.0 * side(hand)) + Vec3::Z * 0.5;
            want[hand] = at(ground, body(Vec3::new(-0.3, 1.0 * side(hand), 0.5)));
            want[1 - hand] = from_shoulder(1 - hand, -0.3, 0.5, 0.05);
        }
        // A punch drives its hand straight out for a moment.
        if let Some((left, t)) = &mut self.punch {
            *t += dt;
            if *t > 0.3 {
                self.punch = None;
            } else {
                let i = usize::from(!*left);
                want[i] = at(cam(-0.1 * side(i), -0.12, 0.62), down_out(i));
            }
        }

        // How closed each hand is: fists to run and punch, curled round a
        // grip, loose otherwise.
        let mut fist = match ctrl.state {
            State::Ground if speed >= 2.5 => [1.0, 1.0],
            State::Ground | State::StepUp { .. } | State::Vertigo { .. } => [0.45, 0.45],
            State::Air | State::AirBarge { .. } | State::SwingJump { .. } => [0.6, 0.6],
            State::Balance { .. } => [0.2, 0.2],
            State::WallRun { .. } => [0.8, 0.8],
            _ => [0.35, 0.35],
        };
        if let Some((left, _)) = self.punch {
            fist[usize::from(!left)] = 1.0;
        }
        match input.spider {
            Spider::Web { .. } => {
                fist = [0.3, 0.3];
                fist[self.web_hand] = 1.0;
            }
            Spider::Zip { .. } => fist = [1.0, 1.0],
            // Palms on the wall.
            Spider::Crawl { .. } => fist = [0.05, 0.05],
            Spider::WallRun { .. } => fist = [0.9, 0.9],
            Spider::Air { .. } => fist = [0.25, 0.25],
            Spider::None => {}
        }
        let ease_fist = 1.0 - (-dt * 10.0).exp();
        for (now, want) in self.fists.iter_mut().zip(fist) {
            *now += (want - *now) * ease_fist;
        }
        let ease_blend = 1.0 - (-dt * 12.0).exp();
        let ease_target = 1.0 - (-dt * 25.0).exp();
        std::array::from_fn(|i| {
            let arm = &mut self.arms[i];
            match want[i] {
                Want::Point(target, pole) => {
                    if arm.relative > 0.99 || arm.point == Vec3::ZERO {
                        arm.point = target;
                    }
                    arm.point = arm.point.lerp(target, ease_target);
                    arm.relative += (0.0 - arm.relative) * ease_blend;
                    arm.pole = pole;
                }
                Want::Shoulder(offset, pole) => {
                    if arm.relative < 0.01 && arm.offset == Vec3::ZERO {
                        arm.offset = offset;
                    }
                    arm.offset = arm.offset.lerp(offset, ease_target);
                    arm.relative += (1.0 - arm.relative) * ease_blend;
                    arm.pole = pole;
                }
            }
            arm.weight += (1.0 - arm.weight) * ease_blend;
            Some(crate::ArmReach {
                wrist: to_model * (arm.point - placement.translation),
                offset: arm.offset,
                relative: arm.relative,
                pole: to_model * arm.pole,
                weight: arm.weight,
            })
        })
    }

    /// A kick: the knee comes up, the leg snaps out to waist height (low on a
    /// slide, down and out from the air), then comes back.
    fn kick_legs(&mut self, input: &BodyInput, placement: &Transform) -> [Option<crate::ArmReach>; 2] {
        let dt = input.dt;
        let mut want: [Option<Vec3>; 2] = [None, None];
        if let Some((leg, kind, t)) = self.kick {
            let t = t + dt;
            // Nearly the leg's full length (about 0.86 m), so it locks out.
            let out = match kind {
                MeleeKind::SlideKick => Vec3::new(0.78, 0.0, -0.36),
                MeleeKind::AirKick => Vec3::new(0.78, 0.0, -0.3),
                _ => Vec3::new(0.84, 0.0, -0.1),
            };
            let chamber = Vec3::new(0.38, 0.0, -0.4);
            let at = match t {
                t if t < 0.08 => Some(chamber),
                t if t < 0.38 => Some(out),
                t if t < 0.52 => Some(chamber),
                _ => None,
            };
            self.kick = at.map(|_| (leg, kind, t));
            if let Some(at) = at {
                // Off the hip, slightly toward the leg's own side.
                let side = if leg == 0 { 0.08 } else { -0.08 };
                want[leg] = Some((at + Vec3::new(0.0, side, 0.0)) * UNITS);
            }
        }
        // Spider-Man's legs (body frame: forward, left, up; metres), each
        // with its knee's way (body frame).
        let mut poles = [Vec3::new(1.0, 0.0, 0.4); 2];
        if self.kick.is_none() {
            let spider: Option<[Vec3; 2]> = match input.spider {
                Spider::Web { vel, .. } => {
                    // Trailing at the bottom of the arc, tucking as it rises.
                    let tuck = (vel.z / 315.0).clamp(0.0, 1.0);
                    Some(match self.swing_style {
                        SwingStyle::TwoHands => [
                            Vec3::new(0.2 + 0.15 * tuck, 0.12, -0.6 + 0.15 * tuck),
                            Vec3::new(0.16 + 0.15 * tuck, -0.12, -0.62 + 0.15 * tuck),
                        ],
                        SwingStyle::Split => [
                            Vec3::new(0.3 + 0.1 * tuck, 0.1, -0.5 + 0.1 * tuck),
                            Vec3::new(-0.36, -0.1, -0.72),
                        ],
                        SwingStyle::OneHand => [
                            Vec3::new(-0.12 + 0.42 * tuck, 0.11, -0.8 + 0.32 * tuck),
                            Vec3::new(-0.2 + 0.36 * tuck, -0.11, -0.78 + 0.3 * tuck),
                        ],
                    })
                }
                Spider::Zip { .. } => Some([Vec3::new(-0.22, 0.09, -0.8), Vec3::new(-0.26, -0.09, -0.79)]),
                Spider::Air { flip, since, .. } if flip && since < FLIP_TIME * 1.15 => {
                    Some([Vec3::new(0.32, 0.13, -0.42), Vec3::new(0.3, -0.13, -0.44)])
                }
                Spider::Air { .. } if self.air_trick == AirTrick::Tuck => {
                    Some([Vec3::new(0.34, 0.12, -0.4), Vec3::new(0.3, -0.12, -0.42)])
                }
                Spider::Air { .. } if self.air_trick == AirTrick::Spread => {
                    poles = [Vec3::new(1.0, 0.5, 0.2), Vec3::new(1.0, -0.5, 0.2)];
                    Some([Vec3::new(-0.12, 0.38, -0.72), Vec3::new(-0.12, -0.38, -0.72)])
                }
                Spider::Air { .. } if self.air_trick == AirTrick::Reach => {
                    Some([Vec3::new(0.28, 0.1, -0.55), Vec3::new(-0.34, -0.1, -0.72)])
                }
                Spider::Air { .. } => {
                    poles = [Vec3::new(1.0, 0.3, 0.2), Vec3::new(1.0, -0.3, 0.2)];
                    Some([Vec3::new(-0.06, 0.24, -0.8), Vec3::new(-0.14, -0.2, -0.78)])
                }
                Spider::Crawl { .. } => {
                    // Feet held on the wall, knees out to the sides and off
                    // it (as world points: `crawl_feet`).
                    poles = [Vec3::new(0.4, 1.0, 0.8), Vec3::new(0.4, -1.0, 0.8)];
                    None
                }
                _ => None,
            };
            if let Some(feet) = spider {
                want = feet.map(|f| Some(f * UNITS));
            }
        }
        let ease = 1.0 - (-dt * 22.0).exp();
        let to_model = placement.rotation.inverse();
        let crawling = matches!(input.spider, Spider::Crawl { .. }) && self.kick.is_none();
        let grips = self.grips;
        std::array::from_fn(|i| {
            let leg = &mut self.leg_reach[i];
            if crawling {
                // The foot where it is held on the wall.
                leg.weight += (1.0 - leg.weight) * ease;
                return Some(crate::ArmReach {
                    wrist: to_model * (grips[2 + i].at - placement.translation),
                    offset: Vec3::ZERO,
                    relative: 0.0,
                    pole: to_model * (placement.rotation * poles[i]),
                    weight: leg.weight,
                });
            }
            match want[i] {
                Some(offset) => {
                    if leg.weight < 0.01 {
                        leg.offset = offset;
                    }
                    leg.offset = leg.offset.lerp(offset, ease);
                    leg.weight += (1.0 - leg.weight) * ease;
                }
                None => leg.weight += (0.0 - leg.weight) * ease,
            }
            // The knee bends its way (forward and up, unless posed).
            let pole = placement.rotation * poles[i];
            (leg.weight > 0.01).then(|| crate::ArmReach {
                wrist: Vec3::ZERO,
                offset: leg.offset,
                relative: 1.0,
                pole: to_model * pole,
                weight: leg.weight,
            })
        })
    }

    /// A wall crawl's grips: each hand and foot stays where it landed on the
    /// wall until the body has moved on from it, then steps (in diagonal
    /// pairs, the left hand with the right foot), lifting off the wall in an
    /// arc to land a little ahead of where the body is going.
    fn crawl_grips(&mut self, input: &BodyInput, placement: &Transform) {
        let Spider::Crawl { normal, wall, .. } = input.spider else {
            self.crawl_last = None;
            self.crawl_bob = 0.0;
            return;
        };
        let dt = input.dt.max(1e-4);
        let on_wall = |p: Vec3| p - normal * (p - wall).dot(normal) + normal * 1.0;
        let center = placement.translation;
        let velocity = self.crawl_last.map_or(Vec3::ZERO, |last| (center - last) / dt);
        let fresh = self.crawl_last.is_none_or(|last| last.distance(center) > 40.0);
        self.crawl_last = Some(center);
        // Where each grip would rest, led a little the way the body moves.
        let lead = (velocity * 0.25).clamp_length_max(14.0);
        let homes: [Vec3; 4] =
            std::array::from_fn(|i| on_wall(center + placement.rotation * CRAWL_HOMES[i] + lead));
        if fresh {
            for (grip, home) in self.grips.iter_mut().zip(homes) {
                *grip = Grip { at: home, from: home, step: None };
            }
        }
        // Diagonal pairs: left hand + right foot, right hand + left foot.
        const PAIRS: [[usize; 2]; 2] = [[0, 3], [1, 2]];
        let stepping = self.grips.iter().any(|grip| grip.step.is_some());
        if !stepping {
            let lag = |pair: [usize; 2]| {
                pair.iter().map(|&i| self.grips[i].at.distance(homes[i])).fold(0.0f32, f32::max)
            };
            let (a, b) = (lag(PAIRS[0]), lag(PAIRS[1]));
            let (pair, worst) = if a >= b { (PAIRS[0], a) } else { (PAIRS[1], b) };
            if worst > CRAWL_STRIDE {
                for i in pair {
                    self.grips[i].from = self.grips[i].at;
                    self.grips[i].step = Some(0.0);
                }
            }
        }
        let mut lift = 0.0f32;
        for (grip, home) in self.grips.iter_mut().zip(homes) {
            let Some(t) = grip.step else {
                // Held: stays put on the wall (which it may slide along at a
                // corner as the wall turns under it).
                grip.at = on_wall(grip.at);
                continue;
            };
            let t = (t + dt / CRAWL_STEP_TIME).min(1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let arc = (t * std::f32::consts::PI).sin();
            grip.at = grip.from.lerp(home, smooth) + normal * (CRAWL_LIFT * arc);
            lift = lift.max(arc);
            grip.step = (t < 1.0).then_some(t);
            if grip.step.is_none() {
                grip.at = home;
            }
        }
        self.crawl_bob += (lift - self.crawl_bob) * (1.0 - (-dt * 12.0).exp());
    }

    /// Which hand holds the web (0 left, 1 right).
    pub(super) fn web_hand(&self) -> usize {
        self.web_hand
    }

    fn set_legs(&mut self, anim: u16, restart: bool) {
        if anim != self.legs || restart {
            self.legs_raw = anim_iw4::PlayerAnimValue::restarting(anim, self.legs_raw).raw();
            self.legs = anim;
        }
    }

    fn set_torso(&mut self, anim: u16, restart: bool) {
        if anim != self.torso || restart {
            self.torso_raw = anim_iw4::PlayerAnimValue::restarting(anim, self.torso_raw).raw();
            self.torso = anim;
        }
    }

    /// The body's turn: its facing, leaning off the wall on a wallrun, lying
    /// back in a slide, turning over in a roll; then set behind the eye.
    fn placement(&mut self, ctrl: &Controller, input: &BodyInput, dt: f32) -> Transform {
        let (feet, yaw_deg, roll_time) = (input.feet, input.yaw_deg, input.roll_time);
        let ease = 1.0 - (-dt * 10.0).exp();
        let (wall, back) = match ctrl.state {
            State::WallRun { .. } => (25.0, 0.0),
            State::Slide { .. } | State::RumpSlide { .. } => (0.0, 35.0),
            _ => (0.0, 0.0),
        };
        self.wall_lean += (wall - self.wall_lean) * ease;
        self.back_lean += (back - self.back_lean) * ease;

        let facing = Quat::from_rotation_z(yaw_deg.to_radians());
        let forward = facing * Vec3::X;
        let mut rotation = facing;
        let mut pivot_shift = Vec3::ZERO;
        if let State::WallRun { normal, .. } = ctrl.state {
            // Feet at the wall, head away from it: tilt the up axis toward
            // the wall's normal (Faith's (x, y, z) is IW4's (x, -z, y)).
            let away = Vec3::new(normal.x, -normal.z, 0.0).normalize_or_zero();
            let up = (Vec3::Z + away * self.wall_lean.to_radians().tan()).normalize();
            rotation = Quat::from_rotation_arc(Vec3::Z, up) * rotation;
        }
        // On a web the body hangs along it from the raised hand, mostly.
        let hang = match input.spider {
            Spider::Web { anchor, .. } | Spider::Zip { anchor } => {
                let grip = feet + Vec3::Z * (super::swing::GRIP_HEIGHT * UNITS);
                (anchor - grip).normalize_or(Vec3::Z).lerp(Vec3::Z, 0.25).normalize()
            }
            // Between webs: diving into the way he flies, belly down as he
            // falls fast (never upright, standing on nothing).
            Spider::Air { vel, flip: false, .. } => {
                let flat = Vec3::new(vel.x, vel.y, 0.0);
                let ahead = flat.try_normalize().unwrap_or(facing * Vec3::X);
                let speed = vel.length();
                let lean = (0.35 + (speed - 200.0) / 700.0).clamp(0.35, 0.95);
                // Rising: head up the way he goes; falling: over toward flat.
                let rising = (vel.z / 400.0).clamp(0.0, 1.0);
                let lean = lean * (1.0 - 0.6 * rising);
                (Vec3::Z * (1.0 - lean) + ahead * lean).normalize()
            }
            _ => Vec3::Z,
        };
        self.web_up = self.web_up.lerp(hang, ease).normalize_or(Vec3::Z);
        rotation = Quat::from_rotation_arc(Vec3::Z, self.web_up) * rotation;
        // Off a fast web: a flip or a twist about the hips.
        let spinning = self.trick_spin(input, facing);
        if let Some((axis, turn)) = spinning {
            let spin = Quat::from_axis_angle(axis, turn);
            let hips = Vec3::Z * 34.0;
            pivot_shift += hips - spin * hips;
            rotation = spin * rotation;
        }
        // A superhero landing leans in over the planted hand.
        if self.landing.is_some() {
            let right = facing * -Vec3::Y;
            // Over and back up as it ends.
            let t = self.landing.unwrap_or(0.0) / LANDING_TIME;
            let lean = 32.0 * (1.0 - ((t - 0.6) / 0.4).clamp(0.0, 1.0));
            rotation = Quat::from_axis_angle(right, lean.to_radians()) * rotation;
        }
        // On a wall: lying on it (a crawl), or running on it as on a floor.
        let on_wall = match input.spider {
            Spider::Crawl { normal, wall, mv } => {
                // Facing the way he crawls (up the wall at first), turning
                // round to it; the hips bob off the wall as a pair of limbs
                // steps.
                let up_wall = (Vec3::Z - normal * normal.z).normalize_or(Vec3::X);
                let right = (-normal).cross(up_wall);
                let way = (up_wall * mv.y + right * mv.x).normalize_or_zero();
                let facing = self.crawl_facing.unwrap_or(up_wall);
                let facing = if mv.length() > 0.3 { facing.lerp(way, 1.0 - (-dt * 6.0).exp()) } else { facing };
                let facing = (facing - normal * facing.dot(normal)).normalize_or(up_wall);
                self.crawl_facing = Some(facing);
                Some((facing, normal, wall + normal * (-1.0 + 2.5 * self.crawl_bob)))
            }
            Spider::WallRun { normal, wall, dir } => Some((dir, normal, wall + normal * 0.5)),
            _ => None,
        };
        if !matches!(input.spider, Spider::Crawl { .. }) {
            self.crawl_facing = None;
        }
        if let Some((ahead, normal, at)) = on_wall {
            // Model x forward, y left, z up: forward along the wall, up out of it.
            let target = Quat::from_mat3(&Mat3::from_cols(ahead, normal.cross(ahead), normal)).normalize();
            // A crawl tips the chest in to the wall (MW2's prone props it up
            // on the elbows).
            let target = if matches!(input.spider, Spider::Crawl { .. }) {
                target * Quat::from_rotation_y(12f32.to_radians())
            } else {
                target
            };
            let turned = self.spider_turn.map_or(target, |q| q.slerp(target, 1.0 - (-dt * 14.0).exp()));
            self.spider_turn = Some(turned);
            return Transform { translation: at, rotation: turned, ..default() };
        }
        if input.spider != Spider::None {
            // Off a wall or between webs: ease from the last pose.
            let turned = self.spider_turn.map_or(rotation, |q| q.slerp(rotation, 1.0 - (-dt * 14.0).exp()));
            self.spider_turn = Some(turned);
            if spinning.is_none() {
                rotation = turned;
            } else {
                self.spider_turn = Some(rotation);
            }
        } else {
            self.spider_turn = None;
        }
        if self.back_lean > 0.5 {
            let up = (Vec3::Z - forward * self.back_lean.to_radians().tan()).normalize();
            rotation = Quat::from_rotation_arc(Vec3::Z, up) * rotation;
        }
        if let State::Roll { t } = ctrl.state {
            // Over forward once, about the hips.
            let turn = (t / roll_time.max(0.05)).clamp(0.0, 1.0) * std::f32::consts::TAU;
            let right = facing * -Vec3::Y;
            let spin = Quat::from_axis_angle(right, turn);
            let hips = Vec3::Z * 28.0;
            pivot_shift = hips - spin * hips;
            rotation = spin * rotation;
        }
        Transform {
            translation: feet + pivot_shift,
            rotation,
            ..default()
        }
    }
}

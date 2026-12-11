//! Movement styles on a box world: the Titanfall pilot's double jump, wall
//! run, wall jump and slide, and CS movement's caps, air strafing and hops.

use movement_iw4::{
    CollisionBackend, FlatMantleAnimLength, GroundTraceInput, MoveStyle, StyleState,
    ZeroMantleRootDelta, pm_move,
};
use playerstate_iw4::{ENTITYNUM_NONE, PlayerState, UserCmd, buttons};
use trace_iw4::{ENTITYNUM_WORLD, HITTYPE_ENTITY, Trace};

use crate::PhysicsTweaks;
use crate::step::pmove_context;

/// Solid boxes (min, max).
struct Boxes(Vec<([f32; 3], [f32; 3])>);

impl CollisionBackend for Boxes {
    fn trace(&self, input: GroundTraceInput) -> Trace {
        const EPS: f32 = 0.01;
        let p = input.start;
        let d = [0, 1, 2].map(|i| input.end[i] - input.start[i]);
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let mut best = Trace { fraction: 1.0, endpos: input.end, ..Trace::default() };
        for (bmin, bmax) in &self.0 {
            let lo = [0, 1, 2].map(|i| bmin[i] - input.maxs[i]);
            let hi = [0, 1, 2].map(|i| bmax[i] - input.mins[i]);
            let inside = |q: [f32; 3]| (0..3).all(|i| q[i] > lo[i] + EPS && q[i] < hi[i] - EPS);
            if inside(p) {
                best.startsolid = 1;
                if inside(input.end) {
                    best.allsolid = 1;
                    best.fraction = 0.0;
                    return best;
                }
                continue;
            }
            let (mut enter, mut exit, mut normal) = (f32::NEG_INFINITY, f32::INFINITY, [0.0f32; 3]);
            let mut miss = false;
            for i in 0..3 {
                if d[i].abs() < 1e-9 {
                    if p[i] <= lo[i] + EPS || p[i] >= hi[i] - EPS {
                        miss = true;
                    }
                    continue;
                }
                let (t1, t2) = ((lo[i] - p[i]) / d[i], (hi[i] - p[i]) / d[i]);
                let (near, far) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
                if near > enter {
                    enter = near;
                    normal = [0.0; 3];
                    normal[i] = if d[i] > 0.0 { -1.0 } else { 1.0 };
                }
                exit = exit.min(far);
            }
            if miss || enter > exit || enter < -EPS / len.max(1e-6) || enter > 1.0 {
                continue;
            }
            let fraction = (enter - 0.125 / len.max(1e-6)).max(0.0);
            if fraction < best.fraction {
                best.fraction = fraction;
                best.normal = normal;
                best.walkable = u8::from(normal[2] >= 0.7);
                best.contents = 1;
                best.hit_type = HITTYPE_ENTITY;
                best.hit_id = ENTITYNUM_WORLD;
                best.endpos = [0, 1, 2].map(|i| p[i] + d[i] * fraction);
            }
        }
        best
    }
}

struct Sim {
    world: Boxes,
    ps: PlayerState,
    style: StyleState,
    physics: PhysicsTweaks,
    time: i32,
    old_buttons: u32,
    yaw: f32,
    pitch: f32,
}

impl Sim {
    fn new(style: MoveStyle, world: Vec<([f32; 3], [f32; 3])>, origin: [f32; 3]) -> Self {
        let mut ps = PlayerState::ZERO;
        ps.gravity = 800;
        ps.speed = 190;
        ps.move_speed_scale_multiplier = 1.0;
        ps.origin = origin;
        ps.ground_entity_num = ENTITYNUM_NONE;
        ps.view_height_target = 60;
        ps.view_height_current = 60.0;
        ps.health = 100;
        ps.max_health = 100;
        ps.command_time = 1000;
        Self {
            world: Boxes(world),
            ps,
            style: StyleState::default(),
            physics: PhysicsTweaks { style, ..PhysicsTweaks::default() },
            time: 1000,
            old_buttons: 0,
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    fn tick(&mut self, forward: i8, right: i8, buttons: u32) {
        self.tick_ms(16, forward, right, buttons);
    }

    fn tick_ms(&mut self, ms: i32, forward: i8, right: i8, buttons: u32) {
        self.time += ms;
        let mut cmd = UserCmd {
            server_time: self.time,
            buttons,
            forwardmove: forward,
            rightmove: right,
            ..UserCmd::default()
        };
        cmd.angles[0] = (self.pitch * 65536.0 / 360.0) as i32;
        cmd.angles[1] = (self.yaw * 65536.0 / 360.0) as i32;
        let context = pmove_context(
            self.old_buttons,
            (1.0, 1.0, 1.0),
            false,
            false,
            1.0 / 200.0,
            1.0 / 200.0,
            true,
            false,
            0,
            0,
            0,
            false,
            self.physics,
        );
        let lengths = FlatMantleAnimLength { up_msec: 400, over_msec: 400 };
        pm_move(&mut self.ps, &mut cmd, context, &self.world, &lengths, &ZeroMantleRootDelta, &mut self.style);
        self.old_buttons = buttons;
    }

    fn gear(mut self) -> Self {
        self.physics.gear = true;
        self
    }

    fn look(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch;
    }

    fn ticks(&mut self, n: usize, forward: i8, right: i8, buttons: u32) {
        for _ in 0..n {
            self.tick(forward, right, buttons);
        }
    }

    fn hspeed(&self) -> f32 {
        self.ps.velocity[0].hypot(self.ps.velocity[1])
    }

    fn on_ground(&self) -> bool {
        self.ps.ground_entity_num != ENTITYNUM_NONE
    }
}

fn floor() -> ([f32; 3], [f32; 3]) {
    ([-5000.0, -5000.0, -64.0], [5000.0, 5000.0, 0.0])
}

/// A wall on the left (+y) of a player running along +x: its face at y = 26.
fn left_wall() -> ([f32; 3], [f32; 3]) {
    ([-2000.0, 26.0, 0.0], [2000.0, 90.0, 1000.0])
}

#[test]
fn standing_on_the_floor_settles() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(10, 0, 0, 0);
    assert!(sim.on_ground(), "{:?}", sim.ps.origin);
    assert!(sim.ps.origin[2].abs() < 1.0);
}

#[test]
fn pilot_double_jumps_once() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    assert!(!sim.on_ground());
    sim.ticks(20, 0, 0, 0);
    let before = sim.ps.velocity[2];
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.ps.velocity[2] > before + 150.0, "double jump: {before} -> {}", sim.ps.velocity[2]);
    sim.ticks(5, 0, 0, 0);
    let before = sim.ps.velocity[2];
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.ps.velocity[2] < before, "no third jump: {before} -> {}", sim.ps.velocity[2]);
}

#[test]
fn mw2_has_no_double_jump() {
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    sim.ticks(10, 0, 0, 0);
    let before = sim.ps.velocity[2];
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.ps.velocity[2] < before);
}

#[test]
fn pilot_runs_along_a_wall_and_jumps_off() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor(), left_wall()], [0.0, 0.0, 80.0]);
    sim.ps.velocity = [300.0, 0.0, 50.0];
    sim.tick(127, 0, 0);
    assert!(sim.style.wall_running(), "caught the wall");
    let start_z = sim.ps.origin[2];
    sim.ticks(50, 127, 0, 0);
    assert!(sim.style.wall_running(), "still on the wall after 0.8 s");
    assert!(sim.ps.origin[2] > start_z - 30.0, "held up: {start_z} -> {}", sim.ps.origin[2]);
    assert!(sim.hspeed() > 330.0, "built speed: {}", sim.hspeed());
    assert!(sim.ps.origin[0] > 200.0);
    sim.tick(127, 0, buttons::JUMP);
    assert!(!sim.style.wall_running());
    assert!(sim.ps.velocity[1] < -200.0, "pushed off the wall: {:?}", sim.ps.velocity);
    assert!(sim.ps.velocity[2] > 200.0);
    // The double jump is back after a wall jump.
    sim.ticks(10, 127, 0, 0);
    let before = sim.ps.velocity[2];
    sim.tick(127, 0, buttons::JUMP);
    assert!(sim.ps.velocity[2] > before + 100.0);
}

#[test]
fn pilot_wall_run_gives_out() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor(), left_wall()], [0.0, 0.0, 600.0]);
    sim.ps.velocity = [300.0, 0.0, 0.0];
    sim.tick(127, 0, 0);
    assert!(sim.style.wall_running());
    sim.ticks(130, 127, 0, 0);
    assert!(!sim.style.wall_running(), "a wall run ends by itself");
    // Not the same wall again before landing.
    sim.ticks(20, 127, 0, 0);
    assert!(!sim.style.wall_running());
}

#[test]
fn pilot_needs_speed_and_height_to_wall_run() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor(), left_wall()], [0.0, 0.0, 80.0]);
    sim.ps.velocity = [60.0, 0.0, 0.0];
    sim.tick(127, 0, 0);
    assert!(!sim.style.wall_running());
    // Walking beside it on the ground doesn't stick.
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor(), left_wall()], [0.0, 0.0, 0.0]);
    sim.ticks(60, 127, 0, 0);
    assert!(!sim.style.wall_running());
    assert!(sim.on_ground());
}

#[test]
fn pilot_runs_faster_than_mw2() {
    let mut pilot = Sim::new(MoveStyle::Pilot, vec![floor()], [0.0, 0.0, 0.0]);
    let mut mw2 = Sim::new(MoveStyle::Mw2, vec![floor()], [0.0, 0.0, 0.0]);
    pilot.ticks(60, 127, 0, 0);
    mw2.ticks(60, 127, 0, 0);
    assert!(pilot.hspeed() > mw2.hspeed() * 1.2, "{} vs {}", pilot.hspeed(), mw2.hspeed());
}

#[test]
fn pilot_slides_and_hops_out_with_the_speed() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.ps.velocity = [300.0, 0.0, 0.0];
    sim.tick(127, 0, buttons::CROUCH);
    assert!(sim.style.sliding());
    assert!(sim.hspeed() > 330.0, "boosted: {}", sim.hspeed());
    sim.ticks(20, 127, 0, buttons::CROUCH);
    assert!(sim.style.sliding());
    let speed = sim.hspeed();
    assert!(speed > 280.0, "slides on: {speed}");
    sim.tick(127, 0, buttons::CROUCH | buttons::JUMP);
    assert!(!sim.on_ground());
    assert!(sim.hspeed() > speed - 20.0, "keeps it: {speed} -> {}", sim.hspeed());
}

#[test]
fn cs_jumps_57_units() {
    let mut sim = Sim::new(MoveStyle::Kz, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    let mut top = 0.0f32;
    for _ in 0..60 {
        sim.tick(0, 0, buttons::JUMP);
        top = top.max(sim.ps.origin[2]);
    }
    assert!((top - 57.0).abs() < 4.0, "apex {top}");
}

#[test]
fn cs_air_strafing_gains_speed() {
    let mut sim = Sim::new(MoveStyle::Kz, vec![floor()], [0.0, 0.0, 2000.0]);
    sim.ps.velocity = [250.0, 0.0, 0.0];
    for _ in 0..40 {
        sim.yaw -= 2.0;
        sim.tick(0, 127, 0);
    }
    assert!(sim.hspeed() > 270.0, "{}", sim.hspeed());
}

#[test]
fn kz_needs_a_fresh_press_but_bhop_holds() {
    for (style, hops) in [(MoveStyle::Kz, false), (MoveStyle::Bhop, true)] {
        let mut sim = Sim::new(style, vec![floor()], [0.0, 0.0, 0.0]);
        sim.ticks(5, 0, 0, 0);
        let mut landings_left = 0;
        let mut was_ground = sim.on_ground();
        for _ in 0..200 {
            sim.tick(0, 0, buttons::JUMP);
            if !was_ground && sim.on_ground() {
                landings_left += 1;
            }
            was_ground = sim.on_ground();
        }
        let airborne_at_end = (0..40).any(|_| {
            sim.tick(0, 0, buttons::JUMP);
            !sim.on_ground()
        });
        assert_eq!(airborne_at_end, hops, "{style:?} ({landings_left} landings)");
    }
}

#[test]
fn bhop_keeps_landing_speed() {
    let mut sim = Sim::new(MoveStyle::Bhop, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.ps.velocity = [400.0, 0.0, 0.0];
    sim.ticks(150, 0, 0, buttons::JUMP);
    assert!(sim.hspeed() > 380.0, "{}", sim.hspeed());
}

#[test]
fn styles_round_trip_their_names() {
    for style in MoveStyle::ALL {
        assert_eq!(MoveStyle::from_tag(style.tag()), Some(style));
        assert_eq!(MoveStyle::from_command(style.command()), Some(style));
    }
    assert_eq!(MoveStyle::from_command("titanfall"), Some(MoveStyle::Pilot));
    assert_eq!(MoveStyle::from_command("nope"), None);
}

#[test]
fn pilot_jumps_while_running() {
    for style in [MoveStyle::Mw2, MoveStyle::Pilot] {
        let mut sim = Sim::new(style, vec![floor()], [0.0, 0.0, 0.0]);
        sim.ticks(60, 127, 0, 0);
        sim.ticks(6, 127, 0, buttons::JUMP);
        sim.ticks(6, 127, 0, 0);
        assert!(!sim.on_ground(), "{style:?} jumps while running: {:?} {:?}", sim.ps.origin, sim.ps.velocity);
    }
}

#[test]
fn running_jump_with_short_ticks() {
    for style in [MoveStyle::Mw2, MoveStyle::Pilot] {
        let mut sim = Sim::new(style, vec![floor()], [0.0, 0.0, 0.0]);
        sim.ticks(60, 127, 0, 0);
        for _ in 0..40 {
            sim.tick_ms(1, 127, 0, buttons::JUMP);
        }
        for _ in 0..100 {
            sim.tick_ms(1, 127, 0, 0);
        }
        assert!(sim.ps.origin[2] > 10.0, "{style:?}: {:?} {:?}", sim.ps.origin, sim.ps.velocity);
    }
}

/// A tall tower ahead (+x) with its face at x = 1500 and its roof at 600.
fn tower() -> ([f32; 3], [f32; 3]) {
    ([1500.0, -300.0, 0.0], [1800.0, 300.0, 600.0])
}

#[test]
fn grapple_reels_to_a_wall_and_pops_over() {
    for style in MoveStyle::ALL {
        let mut sim = Sim::new(style, vec![floor(), tower()], [0.0, 0.0, 0.0]).gear();
        sim.ticks(5, 0, 0, 0);
        // Aim at the tower's face, a little up.
        sim.look(0.0, -12.0);
        sim.tick(0, 0, buttons::GRAPPLE);
        let hook = sim.style.grapple.expect("hooked the tower");
        assert!((hook.anchor[0] - 1500.0).abs() < 2.0, "{style:?} {hook:?}");
        sim.ticks(3, 0, 0, 0);
        assert!(sim.ps.velocity[0] > 150.0, "{style:?} reeling: {:?}", sim.ps.velocity);
        let mut fastest = 0.0f32;
        for _ in 0..120 {
            sim.tick(0, 0, 0);
            fastest = fastest.max(sim.hspeed());
            if sim.style.grapple.is_none() {
                break;
            }
        }
        assert!(fastest > 900.0, "{style:?} reel speed {fastest}");
        assert!(sim.style.grapple.is_none(), "{style:?} arrived");
        assert!(sim.ps.origin[0] > 1350.0, "{style:?} at the wall: {:?}", sim.ps.origin);
        assert!(sim.ps.velocity[2] > 200.0, "{style:?} popped up: {:?}", sim.ps.velocity);
    }
}

#[test]
fn grapple_lets_go_on_a_second_press_with_the_speed() {
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor(), tower()], [0.0, 0.0, 0.0]).gear();
    sim.ticks(5, 0, 0, 0);
    sim.look(0.0, -12.0);
    sim.tick(0, 0, buttons::GRAPPLE);
    sim.ticks(30, 0, 0, 0);
    let speed = sim.hspeed();
    assert!(speed > 600.0);
    sim.tick(0, 0, buttons::GRAPPLE);
    assert!(sim.style.grapple.is_none());
    assert!(sim.hspeed() > speed * 0.9, "slingshot: {speed} -> {}", sim.hspeed());
}

#[test]
fn grapple_misses_open_sky_and_is_off_without_gear() {
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor()], [0.0, 0.0, 0.0]).gear();
    sim.ticks(5, 0, 0, 0);
    sim.look(0.0, -45.0);
    sim.tick(0, 0, buttons::GRAPPLE);
    assert!(sim.style.grapple.is_none());
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor(), tower()], [0.0, 0.0, 0.0]);
    sim.ticks(5, 0, 0, 0);
    sim.look(0.0, -12.0);
    sim.tick(0, 0, buttons::GRAPPLE);
    assert!(sim.style.grapple.is_none());
}

#[test]
fn parachute_opens_on_a_jump_while_falling_and_glides() {
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor()], [0.0, 0.0, 3000.0]).gear();
    sim.ticks(30, 0, 0, 0);
    assert!(sim.ps.velocity[2] < -300.0);
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.style.chute);
    sim.ticks(120, 127, 0, 0);
    assert!((sim.ps.velocity[2] + movement_iw4::CHUTE_SINK).abs() < 20.0, "sinks slowly: {:?}", sim.ps.velocity);
    assert!(sim.ps.velocity[0] > 400.0, "glides forward: {:?}", sim.ps.velocity);
    // Crouch cuts it away.
    sim.tick(0, 0, buttons::CROUCH);
    assert!(!sim.style.chute);
    // Landing packs it.
    let mut sim = Sim::new(MoveStyle::Mw2, vec![floor()], [0.0, 0.0, 600.0]).gear();
    sim.ticks(20, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.style.chute);
    sim.ticks(400, 0, 0, 0);
    assert!(sim.on_ground());
    assert!(!sim.style.chute);
}

#[test]
fn pilot_double_jumps_before_the_chute() {
    let mut sim = Sim::new(MoveStyle::Pilot, vec![floor()], [0.0, 0.0, 3000.0]).gear();
    sim.ticks(30, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.style.double_jump_used && !sim.style.chute);
    sim.ticks(40, 0, 0, 0);
    sim.tick(0, 0, buttons::JUMP);
    assert!(sim.style.chute);
}

/// A ledge ahead (+x), its face at x = 200, its top at `top`.
fn ledge(top: f32) -> ([f32; 3], [f32; 3]) {
    ([200.0, -300.0, 0.0], [700.0, 300.0, top])
}

/// Runs at the ledge, jumps near it and holds forward; where it ends up.
fn jump_at_ledge(style: MoveStyle, top: f32) -> Sim {
    let mut sim = Sim::new(style, vec![floor(), ledge(top)], [-300.0, 0.0, 0.0]);
    while sim.ps.origin[0] < 120.0 && sim.time < 10_000 {
        sim.tick(127, 0, 0);
    }
    sim.ticks(3, 127, 0, buttons::JUMP);
    sim.ticks(120, 127, 0, 0);
    sim
}

#[test]
fn pilot_mantles_onto_a_ledge_above_the_head() {
    let sim = jump_at_ledge(MoveStyle::Pilot, 110.0);
    assert!(sim.on_ground(), "{:?} {:?}", sim.ps.origin, sim.ps.velocity);
    assert!((sim.ps.origin[2] - 110.0).abs() < 2.0 && sim.ps.origin[0] > 230.0, "on top: {:?}", sim.ps.origin);
    assert!(sim.hspeed() > 150.0, "keeps moving: {:?}", sim.ps.velocity);
}

#[test]
fn pilot_cannot_mantle_out_of_reach_and_mw2_has_no_ledge_grab() {
    let sim = jump_at_ledge(MoveStyle::Pilot, 220.0);
    assert!(sim.ps.origin[2] < 1.0, "too high: {:?}", sim.ps.origin);
    // MW2's own mantle needs a ledge the map marks; these boxes are not.
    let sim = jump_at_ledge(MoveStyle::Mw2, 110.0);
    assert!(sim.ps.origin[2] < 1.0, "mw2: {:?}", sim.ps.origin);
}

#[test]
fn cs_sprint_key_walks_at_130() {
    let mut sim = Sim::new(MoveStyle::Kz, vec![floor()], [0.0, 0.0, 0.0]);
    sim.ticks(120, 127, 0, buttons::SPRINT);
    assert!((sim.hspeed() - 130.0).abs() < 3.0, "{}", sim.hspeed());
    sim.ticks(120, 127, 0, 0);
    assert!((sim.hspeed() - 250.0).abs() < 3.0, "{}", sim.hspeed());
}

//! MW2's killstreaks beyond UAV, Care Package, Predator and Pave Low:
//! Counter-UAV, Sentry Gun, Precision Airstrike, Harrier Strike, Attack
//! Helicopter, Emergency Airdrop (the marker lives in `killstreaks`),
//! Stealth Bomber, Chopper Gunner, AC-130, EMP and Tactical Nuke.
//!
//! They reuse the Pave Low's circling-gunship loop, the remote mortar's
//! falling rods (for bombs) and the Night Raven's ride camera (for the
//! gunner streaks), so they draw and blow up with the parts already there.

use crate::frame::FrameWorld;
use crate::killstreaks::{PAVELOW_MODEL_KIND, UAV_MODEL_KIND, model_id, remove_model};
use crate::match_state::{
    BombRun, ClientLifecycle, EmpBlast, GunnerRide, NukeCountdown, PaveLow, RemoteMissile, Uav,
};
use crate::world::{ClientId, Tick};
use gamemode_iw4::killstreaks::{self, AirSupport, Killstreak};

fn team_of(world: &FrameWorld, id: ClientId) -> i32 {
    world.client_meta(id).map_or(0, |m| m.client_state_team)
}

/// Whether `other` is an enemy of `owner` (of side `team`): another team
/// in team modes, anyone else in free-for-all.
pub(crate) fn is_enemy(world: &FrameWorld, owner: ClientId, team: i32, other: ClientId) -> bool {
    if other == owner {
        return false;
    }
    !world.bootstrap_ref().kind.is_team() || team_of(world, other) != team
}

/// A helicopter (Pave Low or Attack Helicopter) is already up: MW2 lets
/// one fly at a time.
pub(crate) fn helicopter_up(world: &FrameWorld) -> bool {
    world
        .pave_lows
        .iter()
        .any(|heli| matches!(heli.kind, AirSupport::PaveLow | AirSupport::AttackHelicopter))
}

/// An enemy EMP is knocking out `id`'s electronics.
pub(crate) fn emp_hits(world: &FrameWorld, id: ClientId, now: i32) -> bool {
    // CoD Online's Hard Wired shrugs it off.
    if world.player(id).is_some_and(|ps| ps.perks[1] & crate::match_state::PERK1_HARDWIRED != 0) {
        return false;
    }
    if world.player(id).is_some_and(|ps| ps.e_flags & playerstate_iw4::eflags::EMP_JAM != 0) {
        return true;
    }
    world
        .emp
        .is_some_and(|emp| now < emp.until_ms && is_enemy(world, emp.owner, emp.team, id))
}

fn eye(world: &FrameWorld, id: ClientId) -> Option<([f32; 3], [f32; 3])> {
    let ps = world.player(id)?;
    Some((
        [ps.origin[0], ps.origin[1], ps.origin[2] + ps.view_height_current],
        ps.viewangles,
    ))
}

/// Where `id` is aiming on the ground: the first thing the view hits, or
/// 1,500 units ahead at their feet when they look at the sky.
fn aim_point(world: &FrameWorld, id: ClientId) -> Option<[f32; 3]> {
    let (start, angles) = eye(world, id)?;
    let (dir, _, _) = math_iw4::angle_vectors(angles);
    let end = [
        start[0] + dir[0] * 15_000.0,
        start[1] + dir[1] * 15_000.0,
        start[2] + dir[2] * 15_000.0,
    ];
    let hit = world.trace_world(start, end, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
    if hit.fraction < 1.0 {
        return Some([
            start[0] + (end[0] - start[0]) * hit.fraction,
            start[1] + (end[1] - start[1]) * hit.fraction,
            start[2] + (end[2] - start[2]) * hit.fraction,
        ]);
    }
    let yaw = angles[1].to_radians();
    let feet = world.player(id)?.origin;
    Some([feet[0] + yaw.cos() * 1_500.0, feet[1] + yaw.sin() * 1_500.0, feet[2]])
}

pub(crate) fn launch_counter_uav(world: &mut FrameWorld, tick: Tick, id: ClientId) {
    let now = crate::level_time_ms(tick);
    let center = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let id_value = tick.0.wrapping_mul(256).wrapping_add(id.0);
    let origin = [center[0] - 6_000.0, center[1], center[2] + 4_000.0];
    let team = team_of(world, id);
    world.uavs.push(Uav {
        id: id_value,
        owner: id,
        team,
        center,
        origin,
        started_at_ms: now,
        expires_at_ms: now.saturating_add(killstreaks::COUNTER_UAV_DURATION_MS),
        counter: true,
    });
    let _ = world.spawn_script_mover(model_id(UAV_MODEL_KIND, id_value), origin, [0.0; 3]);
    diag::info!(Sim, "killstreak: client {} counter-UAV up for 30 s", id.0);
}

/// CoD Online's Orbital VSAT: like a UAV for `id`'s side, but nothing flies
/// that could be shot down, and enemies stay on the minimap.
pub(crate) fn launch_orbital_vsat(world: &mut FrameWorld, tick: Tick, id: ClientId) {
    let until = crate::level_time_ms(tick).saturating_add(killstreaks::ORBITAL_VSAT_DURATION_MS);
    let team = team_of(world, id);
    for recipient in world.client_ids_sorted() {
        if recipient == id || !is_enemy(world, id, team, recipient) {
            let meta = world.client_meta_mut(recipient);
            meta.vsat_until_ms = meta.vsat_until_ms.max(until);
        }
    }
    // A client predicting its own press runs this too: only the match says so.
    if world.publishes_snapshot() {
        diag::info!(Sim, "killstreak: client {} orbital VSAT up for 45 s", id.0);
    }
}

/// Keeps the radar of everyone under a VSAT fresh: a radar whose end moves
/// starts a new sweep, so enemies are marked again a few times a second.
fn sweep_orbital_vsats(world: &mut FrameWorld, tick: Tick, now: i32) {
    if now / killstreaks::ORBITAL_VSAT_SWEEP_MS
        == crate::level_time_ms(Tick(tick.0.saturating_sub(1))) / killstreaks::ORBITAL_VSAT_SWEEP_MS
    {
        return;
    }
    for id in world.client_ids_sorted() {
        if world.client_meta(id).is_some_and(|m| now < m.vsat_until_ms) {
            let meta = world.client_meta_mut(id);
            meta.radar_until_ms = meta
                .radar_until_ms
                .max(now.saturating_add(2 * killstreaks::ORBITAL_VSAT_SWEEP_MS))
                .saturating_add(1);
        }
    }
}

/// Puts a gunship entry (helicopter, Harrier or sentry) in the world.
fn push_gunship(world: &mut FrameWorld, tick: Tick, id: ClientId, kind: AirSupport, center: [f32; 3]) {
    let now = crate::level_time_ms(tick);
    let (radius, _) = kind.orbit();
    let origin = [center[0] + radius, center[1], center[2]];
    let id_value = tick.0.wrapping_mul(256).wrapping_add(id.0).wrapping_add(u32::from(kind.wire_tag()) << 20);
    let burst_remaining = killstreaks::PAVELOW_BURST[0]
        + world.combat_rng_mut().next_index(
            (killstreaks::PAVELOW_BURST[1] - killstreaks::PAVELOW_BURST[0] + 1) as usize,
        ) as u32;
    let team = team_of(world, id);
    world.pave_lows.push(PaveLow {
        id: id_value,
        owner: id,
        kind,
        team,
        origin,
        center,
        started_at_ms: now,
        expires_at_ms: now.saturating_add(kind.lifetime_ms()),
        health: kind.health(),
        next_shot_ms: now.saturating_add(1_000),
        burst_remaining,
    });
    let _ = world.spawn_script_mover(model_id(PAVELOW_MODEL_KIND, id_value), origin, [0.0; 3]);
    diag::info!(Sim, "killstreak: client {} {kind:?} at {center:?}", id.0);
}

/// MW2's Attack Helicopter (over the map's middle) or the Harrier's
/// guard (over `center`).
pub(crate) fn call_gunship(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    kind: AirSupport,
    center: Option<[f32; 3]>,
) -> bool {
    if matches!(kind, AirSupport::PaveLow | AirSupport::AttackHelicopter) && helicopter_up(world) {
        return false;
    }
    let base = match center {
        Some(center) => center,
        None => {
            let mid = crate::killstreaks::map_center(world, id);
            let feet = world.player(id).map_or(mid, |ps| ps.origin);
            [mid[0], mid[1], mid[2].max(feet[2])]
        }
    };
    let (_, height) = kind.orbit();
    push_gunship(world, tick, id, kind, [base[0], base[1], base[2] + height]);
    true
}

/// MW2's sentry: set down on the ground just in front of the player.
pub(crate) fn place_sentry(world: &mut FrameWorld, tick: Tick, id: ClientId, kind: AirSupport) -> bool {
    let Some(ps) = world.player(id) else {
        return false;
    };
    let yaw = ps.viewangles[1].to_radians();
    let feet = ps.origin;
    let ahead = [feet[0] + yaw.cos() * 56.0, feet[1] + yaw.sin() * 56.0, feet[2] + 32.0];
    let down = [ahead[0], ahead[1], ahead[2] - 256.0];
    let hit = world.trace_world(ahead, down, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
    let ground = if hit.fraction < 1.0 {
        [ahead[0], ahead[1], ahead[2] + (down[2] - ahead[2]) * hit.fraction]
    } else {
        feet
    };
    push_gunship(world, tick, id, kind, ground);
    true
}

/// Precision Airstrike, Stealth Bomber, or the Harrier Strike's bombing
/// run (its Harrier then guards the spot): a line of bombs through the aim
/// point, along the way the player faces.
pub(crate) fn call_airstrike(world: &mut FrameWorld, tick: Tick, id: ClientId, streak: Killstreak) -> bool {
    if !world.publishes_snapshot() {
        return false;
    }
    let (Some(target), Some((_, angles))) = (aim_point(world, id), eye(world, id)) else {
        return false;
    };
    call_airstrike_at(world, tick, id, streak, target, angles[1])
}

/// The chosen spot of a location killstreak, from the map selector: the
/// `selected_location` offset from the player's feet, and its heading.
pub(crate) fn selected_target(
    world: &FrameWorld,
    id: ClientId,
    selected: [u8; 3],
) -> Option<([f32; 3], f32)> {
    let feet = world.player(id)?.origin;
    let step = crate::match_state::LOCATION_SELECT_STEP;
    let target = [
        feet[0] + f32::from(selected[0] as i8) * step,
        feet[1] + f32::from(selected[1] as i8) * step,
        feet[2],
    ];
    Some((target, f32::from(selected[2]) * 360.0 / 256.0))
}

/// The bombing run of [`call_airstrike`] through `target`, flying `yaw_deg`.
pub(crate) fn call_airstrike_at(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    streak: Killstreak,
    target: [f32; 3],
    yaw_deg: f32,
) -> bool {
    if !world.publishes_snapshot() {
        return false;
    }
    if matches!(streak, Killstreak::MortarTeam | Killstreak::AdvancedMortarTeam) {
        let (shells, spread) = if streak == Killstreak::MortarTeam {
            (killstreaks::MORTAR_SHELLS, killstreaks::MORTAR_SPREAD)
        } else {
            (killstreaks::ADVANCED_MORTAR_SHELLS, killstreaks::ADVANCED_MORTAR_SPREAD)
        };
        world.bomb_runs.push(BombRun {
            owner: id,
            next: target,
            step: [0.0; 3],
            next_ms: crate::level_time_ms(tick).saturating_add(killstreaks::AIRSTRIKE_DELAY_MS),
            gap_ms: killstreaks::MORTAR_GAP_MS,
            remaining: shells,
            radius: killstreaks::MORTAR_RADIUS,
            damage: killstreaks::MORTAR_DAMAGE,
            spread,
        });
        diag::info!(Sim, "killstreak: client {} {streak:?} on {target:?} ({shells} shells)", id.0);
        return true;
    }
    let angles = [0.0, yaw_deg, 0.0];
    let (bombs, length) = match streak {
        Killstreak::StealthBomber => (killstreaks::STEALTH_BOMBER_BOMBS, killstreaks::STEALTH_BOMBER_LENGTH),
        _ => (
            killstreaks::PRECISION_AIRSTRIKE_BOMBS,
            killstreaks::PRECISION_AIRSTRIKE_LENGTH,
        ),
    };
    let yaw = angles[1].to_radians();
    let dir = [yaw.cos(), yaw.sin(), 0.0];
    let spacing = length / f32::from(bombs.max(2) - 1);
    let now = crate::level_time_ms(tick);
    world.bomb_runs.push(BombRun {
        owner: id,
        next: [
            target[0] - dir[0] * length * 0.5,
            target[1] - dir[1] * length * 0.5,
            target[2],
        ],
        step: [dir[0] * spacing, dir[1] * spacing, 0.0],
        next_ms: now.saturating_add(killstreaks::AIRSTRIKE_DELAY_MS),
        gap_ms: 90,
        remaining: bombs,
        radius: killstreaks::AIRSTRIKE_BOMB_RADIUS,
        damage: killstreaks::AIRSTRIKE_BOMB_DAMAGE,
        spread: 0.0,
    });
    diag::info!(Sim, "killstreak: client {} {streak:?} on {target:?} ({bombs} bombs)", id.0);
    if streak == Killstreak::Harrier {
        call_gunship(world, tick, id, AirSupport::Harrier, Some(target));
    }
    true
}

pub(crate) fn detonate_emp(world: &mut FrameWorld, tick: Tick, id: ClientId) {
    let now = crate::level_time_ms(tick);
    let team = team_of(world, id);
    world.emp = Some(EmpBlast {
        owner: id,
        team,
        until_ms: now.saturating_add(killstreaks::EMP_DURATION_MS),
    });
    // MW2: the blast brings down the enemy's aircraft.
    let team_based = world.bootstrap_ref().kind.is_team();
    let hostile = |owner: ClientId, other_team: i32| {
        owner != id && (!team_based || other_team != team)
    };
    let downed: Vec<u32> = world
        .uavs
        .iter()
        .filter(|uav| hostile(uav.owner, uav.team))
        .map(|uav| uav.id)
        .collect();
    for uav in &downed {
        remove_model(world, UAV_MODEL_KIND, *uav);
    }
    world.uavs.retain(|uav| !downed.contains(&uav.id));
    for heli in &mut world.pave_lows {
        if hostile(heli.owner, heli.team) && heli.kind != AirSupport::Sentry {
            heli.health = 0;
        }
    }
    diag::info!(Sim, "killstreak: client {} EMP ({} enemy UAVs down)", id.0, downed.len());
}

pub(crate) fn call_nuke(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    if world.nuke.is_some() {
        return false;
    }
    let now = crate::level_time_ms(tick);
    world.nuke = Some(NukeCountdown {
        owner: id,
        team: team_of(world, id),
        detonate_at_ms: now.saturating_add(killstreaks::NUKE_TIMER_MS),
    });
    diag::info!(Sim, "killstreak: client {} TACTICAL NUKE INCOMING", id.0);
    true
}

/// Per tick: bombing runs, the EMP's end and the nuke's blast.
pub(crate) fn advance(world: &mut FrameWorld, tick: Tick) {
    let now = crate::level_time_ms(tick);
    if world.emp.is_some_and(|emp| now >= emp.until_ms) {
        world.emp = None;
    }
    sweep_orbital_vsats(world, tick, now);
    let mut runs = std::mem::take(&mut world.bomb_runs);
    runs.retain_mut(|run| {
        while run.remaining > 0 && now >= run.next_ms {
            let mut spot = run.next;
            if run.spread > 0.0 {
                // Evenly over the circle, not bunched in its middle.
                let turn = world.combat_rng_mut().next_index(360) as f32;
                let out = (world.combat_rng_mut().next_index(1_001) as f32 / 1_000.0).sqrt() * run.spread;
                let (sin, cos) = turn.to_radians().sin_cos();
                spot = [spot[0] + cos * out, spot[1] + sin * out, spot[2]];
            }
            drop_bomb(world, tick, run.owner, spot, run.radius, run.damage);
            run.next = [run.next[0] + run.step[0], run.next[1] + run.step[1], run.next[2]];
            run.next_ms = run.next_ms.saturating_add(run.gap_ms);
            run.remaining -= 1;
        }
        run.remaining > 0
    });
    world.bomb_runs.extend(runs);
    if let Some(nuke) = world.nuke
        && now >= nuke.detonate_at_ms
    {
        world.nuke = None;
        nuke_blast(world, tick, nuke);
    }
}

/// MW2's nuke: everyone dies, credited to the nuke's owner, and the game
/// ends.
fn nuke_blast(world: &mut FrameWorld, tick: Tick, nuke: NukeCountdown) {
    let now = crate::level_time_ms(tick);
    let weapon = world
        .weapon_index_by_script_name(Killstreak::Nuke.weapon())
        .unwrap_or(0);
    let attacker_life = world
        .client_meta(nuke.owner)
        .map_or_default(|m| m.life_sequence);
    let victims: Vec<_> = world
        .client_ids_sorted()
        .into_iter()
        .filter_map(|id| {
            let meta = world.client_meta(id)?;
            (meta.lifecycle == ClientLifecycle::Alive).then_some((id, meta.life_sequence))
        })
        .collect();
    diag::info!(Sim, "killstreak: nuke detonates ({} players caught)", victims.len());
    for (target, life) in victims {
        let shot = world.alloc_shot_id();
        let _ = crate::damage::apply_damage_attempt(
            world,
            tick,
            &crate::DamageAttempt {
                source: crate::DamageSource::Shot(shot),
                pellet: crate::PelletId(0),
                attacker: nuke.owner,
                attacker_life,
                target,
                target_life: life,
                weapon,
                amount: 100_000,
                killcam_entity_start_time: now,
                inflictor_origin: None,
                hitloc: 0,
            },
        );
    }
    crate::score::end_match_now(world, tick);
}

/// A bomb straight down onto `target`, falling for half a second.
fn drop_bomb(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    target: [f32; 3],
    radius: f32,
    damage: [f32; 2],
) {
    // Bombs come out of the sky: start them above the ground under them.
    let top = [target[0], target[1], target[2] + killstreaks::AIRSTRIKE_DROP];
    let hit = world.trace_world(
        top,
        [target[0], target[1], target[2] - 512.0],
        [0.0; 3],
        [0.0; 3],
        gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK,
    );
    let ground = if hit.fraction < 1.0 {
        top[2] + (target[2] - 512.0 - top[2]) * hit.fraction
    } else {
        target[2]
    };
    let start = [target[0], target[1], ground + killstreaks::AIRSTRIKE_DROP];
    let dir = [0.0, 0.0, -1.0];
    fire_round(world, tick, id, start, dir, killstreaks::AIRSTRIKE_DROP_SPEED, radius, damage);
}

/// One killstreak round: MW2's Predator projectile flying `dir` and
/// blowing up on contact with the given blast.
pub(crate) fn fire_round(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    start: [f32; 3],
    dir: [f32; 3],
    speed: f32,
    radius: f32,
    damage: [f32; 2],
) -> Option<(crate::ProjectileId, i32)> {
    fire_with(world, tick, id, killstreaks::PREDATOR_PROJECTILE, start, dir, speed, radius, damage)
}

/// An explosion at `at`, now: a grenade launcher's round into the ground
/// there, with its own blast.
pub(crate) fn burst(world: &mut FrameWorld, tick: Tick, id: ClientId, at: [f32; 3], radius: f32, damage: [f32; 2]) {
    let round = fire_with(world, tick, id, "rpg_mp", at, [0.0, 0.0, -1.0], 100.0, radius, damage);
    if let Some((_, entnum)) = round
        && let Some(p) = world.projectile_mut_by_number(entnum)
    {
        p.detonate_at_ms = Some(crate::level_time_ms(tick));
    }
}

#[allow(clippy::too_many_arguments)]
fn fire_with(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    weapon: &str,
    start: [f32; 3],
    dir: [f32; 3],
    speed: f32,
    radius: f32,
    damage: [f32; 2],
) -> Option<(crate::ProjectileId, i32)> {
    let weapon = world.weapon_index_by_script_name(weapon)?;
    let slot = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile).ok()?;
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let now = crate::level_time_ms(tick);
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let velocity = entity_iw4::truncated_tr_delta([dir[0] * speed, dir[1] * speed, dir[2] * speed]);
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin: start,
        velocity,
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: start,
        },
        apos: entity_iw4::g_fire_missile_apos(dir),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: now.saturating_add(crate::equipment::ROCKET_CLEANUP_MS),
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.blast_overrides.push((projectile, radius, damage));
    world.sky_passing.push((projectile, entnum));
    Some((projectile, entnum))
}

/// A camera at `at` for `id` to ride, looking along `dir`; `move_camera`
/// takes it along.
pub(crate) fn ride_camera(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    at: [f32; 3],
    dir: [f32; 3],
) -> Option<(crate::ProjectileId, i32)> {
    let round = fire_round(world, tick, id, at, dir, 0.0, 0.0, [0.0; 2])?;
    world.blast_overrides.retain(|(id, _, _)| *id != round.0);
    world.ride_cameras.push(round.0);
    if let Some(p) = world.projectile_mut_by_number(round.1) {
        p.cleanup_at_ms = i32::MAX;
    }
    Some(round)
}

pub(crate) fn move_camera(world: &mut FrameWorld, entnum: i32, to: [f32; 3], now: i32, dt: f32) {
    if let Some(p) = world.projectile_mut_by_number(entnum) {
        let velocity = [0, 1, 2].map(|i| (to[i] - p.origin[i]) / dt);
        p.origin = to;
        p.velocity = velocity;
        p.pos = entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: to,
        };
    }
}

fn gunner_orbit(streak: Killstreak) -> (f32, f32, i32) {
    match streak {
        Killstreak::Ac130 => (
            killstreaks::AC130_ORBIT.0,
            killstreaks::AC130_ORBIT.1,
            killstreaks::AC130_TIMEOUT_MS,
        ),
        _ => (
            killstreaks::CHOPPER_GUNNER_ORBIT.0,
            killstreaks::CHOPPER_GUNNER_ORBIT.1,
            killstreaks::CHOPPER_GUNNER_TIMEOUT_MS,
        ),
    }
}

/// Where the gunner's camera is `elapsed_ms` into its circle, and its
/// velocity: one lap a minute.
fn gunner_flight(streak: Killstreak, center: [f32; 3], elapsed_ms: i32) -> ([f32; 3], [f32; 3]) {
    let (r, height, _) = gunner_orbit(streak);
    let omega = core::f32::consts::TAU / 60.0;
    let angle = omega * elapsed_ms as f32 * 0.001;
    (
        [center[0] + r * angle.cos(), center[1] + r * angle.sin(), center[2] + height],
        [-r * omega * angle.sin(), r * omega * angle.cos(), 0.0],
    )
}

/// Chopper Gunner or AC-130: the player's view rides a camera circling the
/// map's middle, aimed with the stick or mouse.
pub(crate) fn launch_gunner(world: &mut FrameWorld, tick: Tick, id: ClientId, streak: Killstreak) -> bool {
    let busy = world.client_ids_sorted().into_iter().any(|other| {
        world.client_meta(other).is_some_and(|m| {
            m.gunner.is_some_and(|ride| ride.streak == streak)
                || (other == id && m.remote_missile.is_some())
        })
    });
    if busy {
        return false;
    }
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return false;
    };
    let center = crate::killstreaks::map_center(world, id);
    let now = crate::level_time_ms(tick);
    let (origin, velocity) = gunner_flight(streak, center, 0);
    let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
        return false;
    };
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let look = [center[0] - origin[0], center[1] - origin[1], center[2] - origin[2]];
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin,
        velocity,
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: origin,
        },
        apos: entity_iw4::g_fire_missile_apos(look),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: i32::MAX,
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.ride_cameras.push(projectile);
    let (_, _, timeout) = gunner_orbit(streak);
    diag::info!(Sim, "killstreak: client {} rides the {streak:?} over {center:?}", id.0);
    let meta = world.client_meta_mut(id);
    meta.remote_missile = Some(RemoteMissile {
        projectile,
        entnum,
        angles: math_iw4::vect_to_angles(look),
        view: if streak == Killstreak::Ac130 {
            crate::match_state::RIDE_VIEW_AC130
        } else {
            crate::match_state::RIDE_VIEW_CHOPPER_GUNNER
        },
        ..RemoteMissile::default()
    });
    meta.gunner = Some(GunnerRide {
        streak,
        center,
        started_ms: now,
        ends_at_ms: now.saturating_add(timeout),
        next_shot_ms: now.saturating_add(500),
        next_heavy_ms: now.saturating_add(500),
        was_attacking: false,
    });
    true
}

/// One gunner tick: fly the circle and fire while the trigger is held.
pub(crate) fn advance_gunner(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    mut link: RemoteMissile,
    mut ride: GunnerRide,
) {
    let now = crate::level_time_ms(tick);
    let alive_camera = world
        .projectile_by_number(link.entnum)
        .is_some_and(|p| p.id == link.projectile);
    if !alive_camera || now >= ride.ends_at_ms {
        if alive_camera {
            world.remove_projectile_by_number(link.entnum);
        }
        let meta = world.client_meta_mut(id);
        meta.gunner = None;
        meta.remote_missile = None;
        return;
    }
    let (camera, velocity) = gunner_flight(ride.streak, ride.center, now.saturating_sub(ride.started_ms));
    if let Some(p) = world.projectile_mut_by_number(link.entnum) {
        p.origin = camera;
        p.velocity = velocity;
        p.pos = entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: camera,
        };
    }
    let (dir, _, up) = math_iw4::angle_vectors(link.angles);
    // Rounds leave from just under the camera so they never meet it.
    let muzzle = [camera[0] - up[0] * 64.0, camera[1] - up[1] * 64.0, camera[2] - up[2] * 64.0];
    let pressed = link.attack && !ride.was_attacking;
    match ride.streak {
        Killstreak::Ac130 => {
            if pressed && now >= ride.next_heavy_ms {
                fire_round(
                    world,
                    tick,
                    id,
                    muzzle,
                    dir,
                    killstreaks::GUNNER_ROUND_SPEED,
                    killstreaks::AC130_105MM_RADIUS,
                    killstreaks::AC130_105MM_DAMAGE,
                );
                ride.next_heavy_ms = now.saturating_add(killstreaks::AC130_105MM_MS);
                ride.next_shot_ms = now.saturating_add(killstreaks::AC130_40MM_MS);
            } else if link.attack && now >= ride.next_shot_ms {
                fire_round(
                    world,
                    tick,
                    id,
                    muzzle,
                    dir,
                    killstreaks::GUNNER_ROUND_SPEED,
                    killstreaks::AC130_40MM_RADIUS,
                    killstreaks::AC130_40MM_DAMAGE,
                );
                ride.next_shot_ms = now.saturating_add(killstreaks::AC130_40MM_MS);
            }
        }
        _ => {
            if link.attack && now >= ride.next_shot_ms {
                fire_round(
                    world,
                    tick,
                    id,
                    muzzle,
                    dir,
                    killstreaks::GUNNER_ROUND_SPEED,
                    killstreaks::CHOPPER_GUNNER_RADIUS,
                    killstreaks::CHOPPER_GUNNER_DAMAGE,
                );
                ride.next_shot_ms = now.saturating_add(killstreaks::CHOPPER_GUNNER_SHOT_MS);
            }
        }
    }
    ride.was_attacking = link.attack;
    link.attack = false;
    let meta = world.client_meta_mut(id);
    meta.gunner = Some(ride);
    meta.remote_missile = Some(link);
}

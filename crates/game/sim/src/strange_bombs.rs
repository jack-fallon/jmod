//! Black Ops Zombies' four special bombs in multiplayer, where there are
//! people instead of the dead (`zombies::bombs` has what they do there):
//!
//! - a Monkey Bomb sings, then goes off;
//! - a Gersh Device pulls enemies in and swallows them; its thrower's side
//!   can step through it to somewhere else;
//! - Matryoshka Dolls burst four times, each hopping at whoever is near;
//! - a QED does one of several things, not all of them good.
use crate::creatures::{Creature, CreatureBody, CreatureKind};
use crate::damage::player_radius_vis_scale;
use crate::equipment::ProjectileState;
use crate::frame::FrameWorld;
use crate::identities::{DamageSource, LifeSequence, ProjectileId};
use crate::match_state::ClientLifecycle;
use crate::zombies::effect;
use crate::{ClientId, Tick, level_time_ms};

const MONKEY: &str = "zombie_cymbal_monkey";
const HOLE: &str = "zombie_black_hole_bomb";
const DOLLS: &str = "zombie_nesting_dolls";
const QED: &str = "zombie_quantum_bomb";

/// More than anyone's health.
const CERTAIN: i32 = 300;
const SONG_MS: i32 = 7_500;
const HOLE_MS: i32 = 6_000;
/// How far the hole reaches, and how near is too near.
const PULLS: f32 = 420.0;
const SWALLOWS: f32 = 60.0;
const STEPS_IN: f32 = 45.0;
const DOLL_COUNT: u8 = 4;
const DOLL_MS: i32 = 550;
const DOLL_REACH: f32 = 170.0;
const DOLL_HOP: f32 = 350.0;
const QED_REACH: f32 = 280.0;
/// A bomb goes off once it has lain still this long.
const SETTLES_MS: i32 = 200;

/// Whose a bomb is, for whoever it kills.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bomb {
    id: ProjectileId,
    by: ClientId,
    life: LifeSequence,
    team: i32,
    weapon: u32,
    born_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hole {
    bomb: Bomb,
    at: [f32; 3],
    until_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Doll {
    bomb: Bomb,
    at: [f32; 3],
    left: u8,
    at_ms: i32,
}

/// One on the ground or in the air, and since when it has been where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lying {
    entnum: i32,
    at: [f32; 3],
    since_ms: i32,
    /// Its fuse is burning.
    lit: bool,
}

/// The host's book on them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StrangeBombs {
    lying: Vec<Lying>,
    holes: Vec<Hole>,
    dolls: Vec<Doll>,
    /// Came out of a hole, until when they may not go in again.
    came_out: Vec<(ClientId, i32)>,
}

fn plain(name: &str) -> &str {
    name.strip_suffix("_mp").unwrap_or(name)
}

fn is_ours(name: &str) -> bool {
    [MONKEY, HOLE, DOLLS, QED].contains(&name)
}

/// The dead have their own rules for these.
fn applies(world: &FrameWorld) -> bool {
    world.zombies.is_none() && world.publishes_snapshot()
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    math_iw4::vec3_length(std::array::from_fn(|i| a[i] - b[i]))
}

fn chest(feet: [f32; 3]) -> [f32; 3] {
    [feet[0], feet[1], feet[2] + 40.0]
}

fn sound(world: &mut FrameWorld, tick: Tick, alias: &str, at: [f32; 3]) {
    crate::equipment::push_alias(
        world,
        tick,
        alias,
        i32::from(trace_iw4::ENTITYNUM_WORLD),
        at,
    );
}

/// The bomb's enemies within `reach` and in its sight, nearest first.
fn enemies_near(
    world: &FrameWorld,
    bomb: Bomb,
    at: [f32; 3],
    reach: f32,
) -> Vec<(ClientId, [f32; 3])> {
    let from = [at[0], at[1], at[2] + 16.0];
    let mut near: Vec<_> = world
        .players_on_foot()
        .into_iter()
        .filter(|&(id, feet)| {
            crate::killstreaks_mw2::is_enemy(world, bomb.by, bomb.team, id)
                && apart(chest(feet), from) < reach
                && player_radius_vis_scale(world, from, id) > 0.0
        })
        .collect();
    near.sort_by(|a, b| apart(a.1, at).total_cmp(&apart(b.1, at)));
    near
}

fn strike(
    world: &mut FrameWorld,
    tick: Tick,
    bomb: Bomb,
    id: ClientId,
    from: [f32; 3],
    amount: i32,
) {
    let Some(life) = world
        .client_meta(id)
        .filter(|m| m.lifecycle == ClientLifecycle::Alive)
        .map(|m| m.life_sequence)
    else {
        return;
    };
    diag::info!(Sim, "special bombs: client {} takes {amount}", id.0);
    let source = DamageSource::Projectile(bomb.id);
    crate::wonder::hit(
        world,
        tick,
        source,
        bomb.by,
        bomb.life,
        bomb.weapon,
        id,
        life,
        from,
        bomb.born_ms,
        amount,
    );
}

fn blast(world: &mut FrameWorld, tick: Tick, bomb: Bomb, at: [f32; 3], reach: f32) -> usize {
    let hit = enemies_near(world, bomb, at, reach);
    for (id, feet) in &hit {
        // Certain in the middle, half of someone's health at the rim.
        let share = 1.0 - (apart(*feet, at) / reach).clamp(0.0, 1.0);
        strike(world, tick, bomb, *id, at, 50 + (250.0 * share) as i32);
    }
    hit.len()
}

/// Sets `id` down at a spawn point the game would have picked for them.
fn send_elsewhere(world: &mut FrameWorld, tick: Tick, id: ClientId, from: [f32; 3]) -> bool {
    let team = world.client_meta(id).map_or(0, |m| m.client_state_team);
    let avoid = world.alive_origins();
    let mut rng = crate::identities::MatchRng::new(0);
    core::mem::swap(&mut rng, world.spawn_rng_mut());
    let report = crate::spawn::decide_spawn_seeded_report(
        world,
        &mut rng,
        &avoid,
        team,
        id,
        level_time_ms(tick),
    );
    core::mem::swap(&mut rng, world.spawn_rng_mut());
    let Some(spot) = report.accepted else {
        return false;
    };
    effect(world, tick, "maps/zombie/fx_transporter_start", from);
    crate::map_pieces::teleport(world, id, spot.traced_origin, spot.raw_angles[1]);
    sound(world, tick, "zmb_gersh_teleporter_out", spot.traced_origin);
    diag::info!(
        Sim,
        "special bombs: client {} comes out at {:.0?}",
        id.0,
        spot.traced_origin
    );
    true
}

fn open_hole(world: &mut FrameWorld, tick: Tick, bomb: Bomb, at: [f32; 3]) -> Hole {
    let now = level_time_ms(tick);
    let light = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: bomb.by,
            team: bomb.team,
            origin: chest(at),
            look: crate::zombies::HOLE as u8,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: now + HOLE_MS,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, light);
    sound(world, tick, "wpn_gersh_device_exp", at);
    sound(world, tick, "wpn_gersh_device_loop_close", at);
    Hole {
        bomb,
        at,
        until_ms: now + HOLE_MS,
    }
}

/// One of them has gone off.
pub(crate) fn on_detonate(
    world: &mut FrameWorld,
    tick: Tick,
    projectile: &ProjectileState,
    at: [f32; 3],
) {
    if !applies(world) || !is_ours(plain(world.weapon_script_name(projectile.weapon))) {
        return;
    }
    let name = plain(world.weapon_script_name(projectile.weapon)).to_owned();
    let now = level_time_ms(tick);
    let bomb = Bomb {
        id: projectile.id,
        by: projectile.owner,
        life: projectile.owner_life,
        team: world
            .client_meta(projectile.owner)
            .map_or(0, |m| m.client_state_team),
        weapon: projectile.weapon,
        born_ms: projectile.spawn_time_ms,
    };
    diag::info!(
        Sim,
        "special bombs: {name} of client {} goes off at {at:.0?}",
        bomb.by.0
    );
    match name.as_str() {
        MONKEY => {
            effect(world, tick, "explosions/fx_default_explosion", at);
            sound(world, tick, "zmb_monkey_explode", at);
            blast(world, tick, bomb, at, 256.0);
        }
        HOLE => {
            let hole = open_hole(world, tick, bomb, at);
            world.strange_bombs.holes.push(hole);
        }
        DOLLS => world.strange_bombs.dolls.push(Doll {
            bomb,
            at,
            left: DOLL_COUNT,
            at_ms: now,
        }),
        _ => surprise(world, tick, bomb, at),
    }
}

/// Nobody knows about the QED.
fn surprise(world: &mut FrameWorld, tick: Tick, bomb: Bomb, at: [f32; 3]) {
    sound(world, tick, "wpn_quantum_exp", at);
    effect(
        world,
        tick,
        "maps/zombie_moon/fx_moon_qbomb_explo_distort",
        at,
    );
    let luck = world.combat_rng_mut().next_index(100);
    let thrower = world
        .players_on_foot()
        .into_iter()
        .find(|(id, _)| *id == bomb.by);
    let what = match luck {
        0..40 => "a blast",
        40..55 => "a black hole",
        55..70 => "dolls",
        70..85 if thrower.is_some() => "full ammo",
        85.. if thrower.is_some() => "its thrower elsewhere",
        _ => "a blast",
    };
    diag::info!(Sim, "special bombs: the QED brings {what}");
    match what {
        "a black hole" => {
            let hole = open_hole(world, tick, bomb, at);
            world.strange_bombs.holes.push(hole);
        }
        "dolls" => {
            let at_ms = level_time_ms(tick);
            world.strange_bombs.dolls.push(Doll {
                bomb,
                at,
                left: DOLL_COUNT,
                at_ms,
            });
        }
        "full ammo" => {
            crate::zombies::fill_ammo(world, bomb.by, None);
            let feet = thrower.map_or(at, |t| t.1);
            sound(world, tick, "zmb_powerup_grabbed", feet);
        }
        "its thrower elsewhere" => {
            let feet = thrower.map_or(at, |t| t.1);
            send_elsewhere(world, tick, bomb.by, feet);
        }
        _ => {
            blast(world, tick, bomb, at, QED_REACH);
        }
    }
}

/// Starts each one off once it lies still; a monkey sings first.
fn settle(world: &mut FrameWorld, tick: Tick, book: &mut StrangeBombs, now: i32) {
    let mut lying = Vec::new();
    for number in world.projectile_numbers() {
        let Some(p) = world.projectile_by_number(number) else {
            continue;
        };
        let name = plain(world.weapon_script_name(p.weapon));
        if !is_ours(name) {
            continue;
        }
        let (monkey, entnum, at) = (name == MONKEY, p.entnum, p.origin_at(now));
        let mut one = book
            .lying
            .iter()
            .copied()
            .find(|l| l.entnum == entnum)
            .unwrap_or(Lying {
                entnum,
                at,
                since_ms: now,
                lit: false,
            });
        if apart(one.at, at) >= 1.0 {
            one.at = at;
            one.since_ms = now;
        }
        if now - one.since_ms >= SETTLES_MS && !one.lit {
            let mut fuse = now;
            if monkey {
                fuse = now + SONG_MS;
                sound(world, tick, "zmb_monkey_song", at);
            }
            one.lit = true;
            if let Some(p) = world.projectile_mut_by_number(number) {
                p.detonate_at_ms = Some(fuse);
            }
        }
        lying.push(one);
    }
    book.lying = lying;
}

fn holes(world: &mut FrameWorld, tick: Tick, book: &mut StrangeBombs, now: i32) {
    book.came_out.retain(|c| now < c.1);
    let mut holes = std::mem::take(&mut book.holes);
    holes.retain(|hole| {
        if now >= hole.until_ms {
            effect(world, tick, "maps/zombie/fx_zmb_blackhole_implode", hole.at);
            sound(world, tick, "wpn_gersh_device_implode", hole.at);
            return false;
        }
        for (id, feet) in enemies_near(world, hole.bomb, hole.at, PULLS) {
            let away = apart(feet, hole.at);
            if away < SWALLOWS {
                effect(
                    world,
                    tick,
                    "maps/zombie/fx_zmb_blackhole_zombie_death",
                    chest(feet),
                );
                sound(world, tick, "wpn_gersh_device_kill", feet);
                strike(world, tick, hole.bomb, id, hole.at, CERTAIN);
                continue;
            }
            // Someone who runs gets away from the rim, but not from inside.
            let pull = 30.0 + 90.0 * (1.0 - away / PULLS);
            if let Some(ps) = world.player_mut(id) {
                for i in 0..3 {
                    ps.velocity[i] += (hole.at[i] - feet[i]) / away * pull;
                }
            }
        }
        let friends: Vec<_> = world
            .players_on_foot()
            .into_iter()
            .filter(|&(id, feet)| {
                apart(feet, hole.at) < STEPS_IN
                    && !crate::killstreaks_mw2::is_enemy(world, hole.bomb.by, hole.bomb.team, id)
                    && !book.came_out.iter().any(|c| c.0 == id)
            })
            .collect();
        for (id, feet) in friends {
            if send_elsewhere(world, tick, id, feet) {
                book.came_out.push((id, now + 2_000));
            }
        }
        true
    });
    book.holes = holes;
}

fn dolls(world: &mut FrameWorld, tick: Tick, book: &mut StrangeBombs, now: i32) {
    let mut dolls = std::mem::take(&mut book.dolls);
    dolls.retain_mut(|doll| {
        if now < doll.at_ms {
            return true;
        }
        effect(world, tick, "explosions/fx_default_explosion", doll.at);
        sound(world, tick, "wpn_grenade_explode", doll.at);
        let hit = blast(world, tick, doll.bomb, doll.at, DOLL_REACH);
        diag::info!(
            Sim,
            "special bombs: a doll bursts at {:.0?}, {hit} hit",
            doll.at
        );
        doll.left -= 1;
        if doll.left == 0 {
            return false;
        }
        doll.at_ms = now + DOLL_MS;
        let next = enemies_near(world, doll.bomb, doll.at, DOLL_HOP);
        doll.at = match next.first() {
            Some((_, feet)) => *feet,
            None => {
                let turn = (world.combat_rng_mut().next_index(360) as f32).to_radians();
                let up = [doll.at[0], doll.at[1], doll.at[2] + 24.0];
                let to = [
                    up[0] + turn.cos() * 120.0,
                    up[1] + turn.sin() * 120.0,
                    up[2],
                ];
                let mask = gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK;
                let open = world.trace_world(up, to, [0.0; 3], [0.0; 3], mask).fraction >= 1.0;
                if open {
                    [to[0], to[1], doll.at[2]]
                } else {
                    doll.at
                }
            }
        };
        sound(world, tick, "wpn_nesting_pop_npc", doll.at);
        true
    });
    book.dolls = dolls;
}

pub(crate) fn advance(world: &mut FrameWorld, tick: Tick) {
    if !applies(world) {
        return;
    }
    let now = level_time_ms(tick);
    let mut book = std::mem::take(&mut world.strange_bombs);
    settle(world, tick, &mut book, now);
    holes(world, tick, &mut book, now);
    dolls(world, tick, &mut book, now);
    world.strange_bombs = book;
}

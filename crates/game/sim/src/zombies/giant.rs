//! Buried's giant. He sits locked up until somebody brings the key to his
//! cell. Then he strolls about town and follows whoever carries booze or
//! candy: booze has him charge the way they look, through zombies and the
//! barricades only he can break; candy has him stay by them and crush what
//! comes near.

use super::*;

const KEY: &str = "keys_zm_p6_zm_bu_sloth_key";
const BOOZE: &str = "booze_p6_zm_bu_booze";
const CANDY: &str = "candy_p6_zm_bu_sloth_candy_bowl";

const GIVES_AT: f32 = 110.0;
const NEAR_ENOUGH: f32 = 90.0;
const SHY: f32 = 220.0;
const CHARGE: f32 = 322.0;
const CHARGES_AT_MOST_MS: i32 = 6_000;
const CRUSHES: f32 = 64.0;
/// When he turns about as he drinks, and how long it takes him in all.
const TURNS_ABOUT: [i32; 2] = [2_400, 2_850];
const DRINKS_MS: i32 = 3_167;
const GUARDS_MS: i32 = 45_000;
/// How far from whoever gave him the candy he goes for one.
const GUARDS: f32 = 500.0;
const CYCLES_WITHIN: f32 = 180.0;
const STROLLS_MS: i32 = 8_000;
const FLINCHES_EVERY_MS: i32 = 3_000;
/// Until another bottle or bowl stands somewhere.
const ANOTHER_MS: i32 = 5_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Doing {
    #[default]
    Sits,
    Strolls(i32),
    /// Facing whoever gave it, then about: since when, and where to.
    Drinks(ClientId, i32, [f32; 2]),
    Aims(ClientId, i32, [f32; 2]),
    Charges {
        by: ClientId,
        from: [f32; 3],
        dir: [f32; 2],
        until_ms: i32,
    },
    /// Getting over a wall or barricade.
    Reels(i32, f32),
    Eats(ClientId, i32),
    Guards(ClientId, i32),
    Cycles(u32, i32, i32),
}

#[derive(Clone, Debug, Default)]
pub(super) struct GiantHost {
    id: Option<u32>,
    doing: Doing,
    flinched_ms: i32,
    struck: bool,
    /// Booze or candy that is gone, and when there is more.
    again: Vec<(i32, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GiantUse {
    Cell,
    /// Without the key.
    Locked,
    Booze,
    Candy,
}

impl GiantUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Cell => 21,
            Self::Locked => 22,
            Self::Booze => 23,
            Self::Candy => 24,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

pub(super) fn is_free(z: &Zombies) -> bool {
    z.map
        .second
        .giant
        .as_ref()
        .is_some_and(|g| z.view.open.get(g.cell).copied().unwrap_or(false))
}

pub(crate) fn struck(world: &mut FrameWorld) {
    if let Some(z) = world.zombies.as_mut() {
        z.host.giant.struck = true;
    }
}

fn where_he_is(world: &FrameWorld, z: &Zombies) -> Option<[f32; 3]> {
    let id = z.host.giant.id?;
    let mut list = world.creatures.list.iter();
    list.find(|c| c.view.id == id).map(|c| c.view.origin)
}

pub(super) fn offers(world: &FrameWorld, z: &Zombies, id: ClientId) -> Vec<([f32; 3], GiantUse)> {
    let Some(giant) = &z.map.second.giant else {
        return Vec::new();
    };
    if !is_free(z) {
        let door = z.map.doors[giant.cell].pieces[0].origin;
        let at = [door[0], door[1], door[2] + 10.0];
        let what = if benches::holds(z, id, KEY) {
            GiantUse::Cell
        } else {
            GiantUse::Locked
        };
        return vec![(at, what)];
    }
    let takes = matches!(z.host.giant.doing, Doing::Strolls(_));
    let what = if benches::holds(z, id, BOOZE) {
        GiantUse::Booze
    } else if benches::holds(z, id, CANDY) {
        GiantUse::Candy
    } else {
        return Vec::new();
    };
    let at = where_he_is(world, z).filter(|_| takes);
    at.map(|at| (at, what)).into_iter().collect()
}

pub(super) const REACH: f32 = GIVES_AT;

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: GiantUse,
    now: i32,
) {
    let Some(cell) = z.map.second.giant.as_ref().map(|g| g.cell) else {
        return;
    };
    let giant = z.host.giant.id;
    match what {
        GiantUse::Locked => {}
        GiantUse::Cell => {
            benches::spend(world, z, KEY);
            open_door(world, tick, z, cell, now);
            diag::info!(Sim, "zombies: the giant is let out");
        }
        GiantUse::Booze | GiantUse::Candy => {
            let Some(him) = giant else {
                return;
            };
            let (part, anim) = if what == GiantUse::Booze {
                (BOOZE, CreatureAnim::Reach)
            } else {
                (CANDY, CreatureAnim::Tear)
            };
            benches::spend(world, z, part);
            z.host.giant.again.push((now + ANOTHER_MS, part));
            crate::creatures::head_for(world, him, None);
            if let Some(ps) = world.player(id).copied() {
                crate::creatures::faces(world, him, ps.origin);
            }
            let until = now + crate::creatures::does(world, him, anim, now);
            z.host.giant.doing = if what == GiantUse::Booze {
                let at = where_he_is(world, z).unwrap_or_default();
                let (giver, yaw) = world
                    .player(id)
                    .map_or((at, 0.0), |ps| (ps.origin, ps.viewangles[1]));
                let dir = way(z, at, giver, yaw);
                diag::info!(
                    Sim,
                    "zombies: the giant will run along {dir:.2?}, they look {yaw:.0}"
                );
                Doing::Drinks(id, now, dir)
            } else {
                Doing::Eats(id, until)
            };
            diag::info!(Sim, "zombies: the giant is given {part}");
        }
    }
}

/// At the start: he sits in his cell.
pub(super) fn sits(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let Some(giant) = &z.map.second.giant else {
        return;
    };
    let origin = standing_room(world, giant.home).unwrap_or(giant.home);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Sloth,
            owner: NO_OWNER,
            origin,
            angles: [0.0, 270.0],
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: 1_000_000,
        damage: 0,
        gait: CreatureAnim::Run,
        heads_for: Some(origin),
        ..CreatureBody::default()
    };
    z.host.giant = GiantHost {
        id: crate::creatures::spawn(world, body),
        ..GiantHost::default()
    };
}

/// The barricade he is to break, when he or they face one: near the line that
/// way, and not from behind. `strict` has it right on the line.
fn barricade(z: &Zombies, from: [f32; 3], way: [f32; 2], strict: bool) -> Option<[f32; 3]> {
    let barricades = z.map.second.giant.iter().flat_map(|g| &g.barricades);
    barricades
        .filter(|(_, door, _)| !z.view.open[*door])
        .filter_map(|(spot, _, through)| {
            let (sin, cos) = (*through)?.to_radians().sin_cos();
            let d = [spot[0] - from[0], spot[1] - from[1]];
            let far = d[0].hypot(d[1]).max(1.0);
            let along = d[0] * way[0] + d[1] * way[1];
            let off = (d[0] * way[1] - d[1] * way[0]).abs();
            let off = if along < 0.0 { far } else { off };
            (far <= 900.0
                && way[0] * cos + way[1] * sin >= 0.707
                && (d[0] * cos + d[1] * sin) / far >= 0.707
                && (!strict || off <= 100.0))
                .then_some((off, *spot))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, spot)| spot)
}

/// Which way he is to run: as whoever gave it to him looks past him, or at
/// the barricade that is about there.
fn way(z: &Zombies, at: [f32; 3], giver: [f32; 3], yaw: f32) -> [f32; 2] {
    let unit = |to: [f32; 2]| {
        let far = to[0].hypot(to[1]);
        (far > 1.0).then(|| [to[0] / far, to[1] / far])
    };
    let (sin, cos) = yaw.to_radians().sin_cos();
    let away = unit([at[0] - giver[0], at[1] - giver[1]]).unwrap_or([cos, sin]);
    // Given without a look at him, he runs off away from them.
    let ahead = if away[0] * cos + away[1] * sin > 0.5 {
        [cos, sin]
    } else {
        away
    };
    barricade(z, at, ahead, true)
        .or_else(|| {
            let spot = barricade(z, giver, [cos, sin], false)?;
            let to = unit([spot[0] - giver[0], spot[1] - giver[1]])?;
            (to[0] * cos + to[1] * sin > 0.9).then_some(spot)
        })
        .and_then(|spot| unit([spot[0] - at[0], spot[1] - at[1]]))
        .unwrap_or(ahead)
}

/// How far about he has turned, `ms` into a clip that turns him round
/// between `starts` and `ends`.
fn about(ms: i32, starts: i32, ends: i32) -> f32 {
    let share = ((ms - starts) as f32 / (ends - starts) as f32).clamp(0.0, 1.0);
    180.0 * share * share * (3.0 - 2.0 * share)
}

fn turned_to(world: &mut FrameWorld, id: u32, at: [f32; 3], yaw: f32) {
    let (sin, cos) = yaw.to_radians().sin_cos();
    crate::creatures::faces(world, id, [at[0] + cos * 100.0, at[1] + sin * 100.0, at[2]]);
}

fn breaks(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    door: usize,
    (by, from, at): (ClientId, [f32; 3], [f32; 3]),
    now: i32,
) {
    open_door(world, tick, z, door, now);
    play(world, tick, "zmb_sloth_barrier_break", 2046, at);
    effect(
        world,
        tick,
        "maps/zombie_buried/fx_buried_sloth_glass_brk",
        [at[0], at[1], at[2] + 40.0],
    );
    let points = (flat(from, at) / 10.0) as i32 * 10;
    let times = z.doubled(now);
    if let Some(player) = z.player_mut(by) {
        player.points = player.points.saturating_add(points * times);
    }
    diag::info!(
        Sim,
        "zombies: the giant breaks {}, {points} points",
        z.map.doors[door].target
    );
}

/// One step of his charge; whether something stopped him.
fn charge(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (id, at): (u32, [f32; 3]),
    (by, from, dir): (ClientId, [f32; 3], [f32; 2]),
    now: i32,
) -> bool {
    let ahead = |far: f32| [at[0] + dir[0] * far, at[1] + dir[1] * far, at[2]];
    let barricades = z
        .map
        .second
        .giant
        .as_ref()
        .map_or(&[][..], |g| &g.barricades);
    let hit = barricades
        .iter()
        .find(|(spot, door, _)| {
            !z.view.open[*door]
                && flat(*spot, ahead(50.0)) < 70.0
                && (spot[2] - at[2]).abs() < 110.0
        })
        .copied();
    if let Some((_, door, _)) = hit {
        breaks(world, tick, z, door, (by, from, at), now);
        return true;
    }
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 36.0];
    let clear = crate::creatures::clear_line(world, chest(at), chest(ahead(44.0)), 12.0);
    let next = ahead(CHARGE * 0.05);
    let floor = world.trace_world(
        [next[0], next[1], next[2] + 30.0],
        [next[0], next[1], next[2] - 60.0],
        [0.0; 3],
        [0.0; 3],
        WALK_SOLID,
    );
    if !clear || floor.startsolid != 0 || floor.fraction >= 1.0 {
        return true;
    }
    let to = [next[0], next[1], next[2] + 30.0 - 90.0 * floor.fraction];
    crate::creatures::moves_to(world, id, to);
    crate::creatures::faces(world, id, ahead(200.0));
    crate::creatures::busy_until(world, id, now + 200);
    let crushed = crush(world, tick, to, now);
    z.host.to_spawn += crushed as u32;
    for (who, feet) in world.players_on_foot() {
        if who != by && flat(feet, to) < 40.0 && (feet[2] - to[2]).abs() < 60.0 {
            z.host.harm.push((who, 100, to));
        }
    }
    false
}

/// Whatever dead is within his arms' reach is so for good.
fn crush(world: &mut FrameWorld, tick: Tick, at: [f32; 3], now: i32) -> usize {
    crate::creatures::kill_where(world, tick, now, |c| {
        dist2(c.origin, at) < CRUSHES * CRUSHES && !c.kind.boss()
    })
}

fn nearest_dead(world: &FrameWorld, to: [f32; 3]) -> Option<[f32; 3]> {
    let dead = world.creatures.list.iter().filter(|c| {
        c.alive()
            && c.view.owner == NO_OWNER
            && c.view.kind == CreatureKind::Zombie
            && dist2(c.view.origin, to) < GUARDS * GUARDS
    });
    dead.map(|c| c.view.origin)
        .min_by(|a, b| dist2(*a, to).total_cmp(&dist2(*b, to)))
}

/// Goes up to `to`, no nearer than `near`.
fn goes_to(
    world: &mut FrameWorld,
    id: u32,
    at: [f32; 3],
    to: [f32; 3],
    near: f32,
    gait: CreatureAnim,
) {
    if dist2(at, to) < near * near {
        crate::creatures::head_for(world, id, Some(at));
        crate::creatures::faces(world, id, to);
    } else {
        crate::creatures::goes_by(world, id, gait);
        crate::creatures::head_for(world, id, Some(to));
    }
}

fn power_up_near(world: &FrameWorld, at: [f32; 3]) -> Option<u32> {
    let common = |look: u8| PowerUp::COMMON.iter().any(|p| *p as u8 == look);
    let mut list = world.creatures.list.iter();
    list.find(|c| {
        c.view.kind == CreatureKind::PowerUp
            && common(c.view.look)
            && dist2(c.view.origin, at) < CYCLES_WITHIN * CYCLES_WITHIN
    })
    .map(|c| c.view.id)
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.giant.is_none() {
        return;
    }
    let ready: Vec<_> = {
        let (now_, later): (Vec<_>, Vec<_>) = std::mem::take(&mut z.host.giant.again)
            .into_iter()
            .partition(|a| now >= a.0);
        z.host.giant.again = later;
        now_
    };
    for (_, part) in ready {
        benches::another(world, z, part);
    }
    let Some((id, (at, _))) = z
        .host
        .giant
        .id
        .and_then(|id| Some((id, crate::creatures::whole(world, id)?)))
    else {
        sits(world, z, now);
        return;
    };
    let struck = std::mem::take(&mut z.host.giant.struck);
    let up = world.players_on_foot();
    let feet = |who: ClientId| up.iter().find(|p| p.0 == who).map(|p| p.1);
    // The cell can be opened from outside the game as well.
    if z.host.giant.doing == Doing::Sits && is_free(z) {
        crate::creatures::leaves_off(world, id);
        z.host.giant.doing = Doing::Strolls(now);
    }
    let busy = crate::creatures::is_busy(world, id, now);
    let doing = z.host.giant.doing;
    if struck
        && matches!(doing, Doing::Strolls(_))
        && !busy
        && now - z.host.giant.flinched_ms > FLINCHES_EVERY_MS
    {
        z.host.giant.flinched_ms = now;
        crate::creatures::does(world, id, CreatureAnim::Stumble, now);
        play(world, tick, "zmb_ai_sloth_vox_pain", 2046, at);
        return;
    }
    z.host.giant.doing = match doing {
        Doing::Sits => {
            let shy = up.iter().any(|p| dist2(p.1, at) < SHY * SHY);
            if !busy && shy {
                crate::creatures::does(world, id, CreatureAnim::Calm, now);
            }
            return;
        }
        Doing::Strolls(until) => {
            if busy {
                return;
            }
            let bearer = up
                .iter()
                .filter(|p| benches::holds(z, p.0, BOOZE) || benches::holds(z, p.0, CANDY))
                .min_by(|a, b| dist2(a.1, at).total_cmp(&dist2(b.1, at)));
            if let Some((_, to)) = bearer {
                goes_to(world, id, at, *to, NEAR_ENOUGH, CreatureAnim::Run);
                return;
            }
            if now < until {
                return;
            }
            let strolls = z.map.second.giant.iter().flat_map(|g| &g.strolls);
            let strolls: Vec<[f32; 3]> = strolls.copied().collect();
            if strolls.is_empty() {
                return;
            }
            let to = strolls[world.combat_rng_mut().next_index(strolls.len())];
            goes_to(world, id, at, to, 60.0, CreatureAnim::Walk);
            Doing::Strolls(now + STROLLS_MS + (flat(at, to) / 75.0 * 1_000.0) as i32)
        }
        Doing::Drinks(by, since, dir) => {
            let ms = now - since;
            let ahead = dir[1].atan2(dir[0]).to_degrees();
            if ms > TURNS_ABOUT[0] {
                turned_to(
                    world,
                    id,
                    at,
                    ahead + 180.0 + about(ms, TURNS_ABOUT[0], TURNS_ABOUT[1]),
                );
            }
            if ms < DRINKS_MS {
                return;
            }
            let until = now + crate::creatures::does(world, id, CreatureAnim::Vault, now);
            Doing::Aims(by, until, dir)
        }
        Doing::Aims(by, until, dir) => {
            turned_to(world, id, at, dir[1].atan2(dir[0]).to_degrees());
            let crushed = crush(world, tick, at, now);
            z.host.to_spawn += crushed as u32;
            if now < until {
                return;
            }
            crate::creatures::does(world, id, CreatureAnim::Sprint, now);
            Doing::Charges {
                by,
                from: at,
                dir,
                until_ms: now + CHARGES_AT_MOST_MS,
            }
        }
        Doing::Charges {
            by,
            from,
            dir,
            until_ms,
        } => {
            if !charge(world, tick, z, (id, at), (by, from, dir), now) && now < until_ms {
                return;
            }
            play(world, tick, "zmb_ai_sloth_head_hit", 2046, at);
            let ahead = dir[1].atan2(dir[0]).to_degrees();
            Doing::Reels(
                now + crate::creatures::does(world, id, CreatureAnim::Slam, now),
                ahead,
            )
        }
        Doing::Reels(until, ahead) => {
            turned_to(
                world,
                id,
                at,
                ahead + about(until - now, 0, 1_600).mul_add(-1.0, 180.0),
            );
            if now < until {
                return;
            }
            crate::creatures::head_for(world, id, Some(at));
            Doing::Strolls(now + 1_500)
        }
        Doing::Eats(by, until) => {
            if now < until {
                return;
            }
            if let Some(up) = power_up_near(world, at) {
                let ms = crate::creatures::does(world, id, CreatureAnim::Sink, now);
                Doing::Cycles(up, now + 5_300, now + ms)
            } else {
                Doing::Guards(by, now + GUARDS_MS)
            }
        }
        Doing::Cycles(up, change, until) => {
            if now >= change && change > 0 {
                let n = PowerUp::COMMON.len();
                let kind = PowerUp::COMMON[world.combat_rng_mut().next_index(n)];
                crate::creatures::look(world, up, kind as u8);
                effect(
                    world,
                    tick,
                    "maps/zombie_buried/fx_buried_sloth_powerup_cycle",
                    at,
                );
                Doing::Cycles(up, 0, until)
            } else if now < until {
                return;
            } else {
                Doing::Strolls(now + 1_500)
            }
        }
        Doing::Guards(who, until) => {
            let Some(ward) = feet(who).filter(|_| now < until) else {
                crate::creatures::head_for(world, id, Some(at));
                z.host.giant.doing = Doing::Strolls(now + 1_500);
                return;
            };
            if busy {
                return;
            }
            match nearest_dead(world, ward) {
                Some(dead) if dist2(dead, at) < 70.0 * 70.0 => {
                    crate::creatures::faces(world, id, dead);
                    crate::creatures::does(world, id, CreatureAnim::Attack, now);
                    play(world, tick, "zmb_ai_sloth_attack_impact", 2046, dead);
                    crush(world, tick, dead, now);
                }
                Some(dead) => goes_to(world, id, at, dead, 50.0, CreatureAnim::Run),
                None => goes_to(world, id, at, ward, NEAR_ENOUGH, CreatureAnim::Run),
            }
            return;
        }
    };
}

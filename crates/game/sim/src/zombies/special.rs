//! Shangri-La's two that are not like the rest: the burning one, which blows
//! up beside whoever it reaches, and the shrieker, whose scream blurs their
//! sight.

use super::*;

/// The first rounds they may come in.
const BURNER_ROUND: u16 = 5;
const SHRIEKER_ROUND: u16 = 4;
const TRIGGER_REACH: f32 = 90.0;
const WINDUP_MS: i32 = 1_000;
/// Inside this even Juggernog does not help; inside the next, nothing else.
const BLAST_CORE: f32 = 90.0;
const BLAST_KILL: f32 = 150.0;
const BLAST_REACH: f32 = 400.0;
const BLAST_DEAD: f32 = 250.0;
const FIRE_REACH: f32 = 80.0;
const FIRE_MS: i32 = 20_000;
const FIRE_DAMAGE: i32 = 40;
const FIRE_EVERY_MS: i32 = 500;
const SCREAM_REACH: f32 = 300.0;
const SCREAM_LASTS_MS: i32 = 2_000;
const BLUR_MS: i32 = 4_000;
const DEATH_WAVE: f32 = 360.0;

#[derive(Clone, Debug, Default)]
pub(super) struct SpecialHost {
    /// The next round each comes in, once drawn, and whether it did.
    next: [u16; 2],
    /// Burners about to blow, and when.
    fuses: Vec<(u32, i32)>,
    /// Ground on fire: where, until when and when it next burns.
    fires: Vec<([f32; 3], i32, i32)>,
    /// Who screams: from when until when.
    screams: Vec<(u32, i32, i32)>,
    next_scream_ms: i32,
    /// The dead whose end was already played.
    settled: Vec<u32>,
    pub blurred: Vec<(ClientId, i32)>,
}

fn near(a: [f32; 3], b: [f32; 3], reach: f32, tall: f32) -> bool {
    flat(a, b) < reach && (a[2] - b[2]).abs() < tall
}

/// Whether `at` is in front of `body` and near enough to be screamed at.
fn in_scream(body: &Creature, at: [f32; 3]) -> bool {
    let yaw = body.angles[1].to_radians();
    let d = [at[0] - body.origin[0], at[1] - body.origin[1]];
    let far = d[0].hypot(d[1]).max(1.0);
    near(at, body.origin, SCREAM_REACH, 70.0) && (d[0] * yaw.cos() + d[1] * yaw.sin()) / far >= 0.4
}

/// Puts one of `kind` where the map has them come up, near someone.
pub(super) fn send(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    kind: CreatureKind,
    now: i32,
) -> bool {
    let map = Arc::clone(&z.map);
    let players: Vec<[f32; 3]> = world.players_on_foot().iter().map(|p| p.1).collect();
    let live = map.live_zones(&players, &z.view.open, z.view.power);
    let apart = |at: [f32; 3]| {
        players
            .iter()
            .map(|p| flat(*p, at))
            .fold(f32::MAX, f32::min)
    };
    let mut spots: Vec<([f32; 3], f32)> = map
        .specials
        .iter()
        .copied()
        .filter(|(at, _)| {
            map.zone_at([at[0], at[1], at[2] + 50.0])
                .is_some_and(|zone| live[zone])
        })
        .filter(|(at, _)| apart(*at) > 200.0)
        .collect();
    spots.sort_by(|a, b| apart(a.0).total_cmp(&apart(b.0)));
    spots.truncate(3);
    if spots.is_empty() {
        return false;
    }
    let (origin, yaw) = spots.swap_remove(world.combat_rng_mut().next_index(spots.len()));
    let burner = kind == CreatureKind::Burner;
    let base = plan::zombie_health(u32::from(z.view.round));
    let mut body = CreatureBody {
        view: Creature {
            kind,
            owner: NO_OWNER,
            origin,
            angles: [0.0, yaw],
            look: world.combat_rng_mut().next_index(256) as u8,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        health: if burner {
            base * 4 * players.len().max(1) as i32
        } else {
            base * 5 / 2
        },
        damage: map.rules.zombie_damage(),
        gait: if burner {
            CreatureAnim::Walk
        } else {
            CreatureAnim::Sprint
        },
        ..CreatureBody::default()
    };
    set_gait(&mut body);
    body.play(CreatureAnim::Rise);
    body.busy_until_ms = now + RISE_MS;
    if crate::creatures::spawn(world, body).is_none() {
        return false;
    }
    diag::info!(Sim, "zombies: a {kind:?} comes up at {origin:?}");
    let (sound, glow) = if burner {
        (
            "evt_napalm_zombie_spawn",
            "maps/zombie_temple/fx_ztem_napalm_zombie_spawn7",
        )
    } else {
        (
            "evt_sonic_spawn",
            "maps/zombie_temple/fx_ztem_sonic_zombie_spawn",
        )
    };
    play(world, tick, sound, 2046, origin);
    effect(world, tick, glow, origin);
    true
}

fn come(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.view.phase != ZombiesPhase::Fight || z.host.dog_round {
        return;
    }
    let half =
        plan::zombies_in_round(u32::from(z.view.round), z.view.players.len().max(1) as u32) / 2;
    if z.host.to_spawn > half {
        return;
    }
    let kinds = [
        (CreatureKind::Burner, BURNER_ROUND),
        (CreatureKind::Shrieker, SHRIEKER_ROUND),
    ];
    for (i, (kind, first)) in kinds.into_iter().enumerate() {
        if z.host.special.next[i] == 0 {
            z.host.special.next[i] = first + world.combat_rng_mut().next_index(2 + i) as u16;
        }
        let one_is_here = world
            .creatures
            .list
            .iter()
            .any(|c| c.alive() && c.view.kind == kind);
        if z.view.round < z.host.special.next[i] || one_is_here {
            continue;
        }
        if send(world, tick, z, kind, now) {
            z.host.special.next[i] =
                z.view.round + 1 + world.combat_rng_mut().next_index(1 + i) as u16;
        }
    }
}

fn blow_up(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    effect(
        world,
        tick,
        "maps/zombie_temple/fx_ztem_napalm_zombie_exp",
        at,
    );
    effect(
        world,
        tick,
        "maps/zombie_temple/fx_ztem_napalm_zombie_end2",
        at,
    );
    play(world, tick, "evt_napalm_zombie_explo", 2046, at);
    z.host.secrets.sundial.burned.push(at);
    for (id, feet) in world.players_on_foot() {
        let away = flat(feet, at).hypot(feet[2] - at[2]);
        let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 40.0];
        if away > BLAST_REACH || !crate::creatures::clear_line(world, chest(at), chest(feet), 0.0) {
            continue;
        }
        let damage = match away {
            d if d < BLAST_CORE => 250,
            d if d < BLAST_KILL => 100,
            d => 50 + (50.0 * (BLAST_REACH - d) / (BLAST_REACH - BLAST_KILL)) as i32,
        };
        z.host.harm.push((id, damage, at));
    }
    let fell = crate::creatures::kill_where(world, tick, now, |c| {
        c.kind != CreatureKind::Burner && near(c.origin, at, BLAST_DEAD, 100.0)
    });
    diag::info!(
        Sim,
        "zombies: the burning one blew up at {at:?} and took {fell} with it"
    );
    z.host.special.fires.push((at, now + FIRE_MS, now));
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.specials.is_empty() {
        return;
    }
    come(world, tick, z, now);
    let players = world.players_on_foot();
    let views: Vec<(Creature, bool, i32)> = world
        .creatures
        .list
        .iter()
        .filter(|c| matches!(c.view.kind, CreatureKind::Burner | CreatureKind::Shrieker))
        .map(|c| (c.view, c.alive(), c.busy_until_ms))
        .collect();
    z.host
        .special
        .settled
        .retain(|id| views.iter().any(|v| v.0.id == *id));
    for (view, alive, busy) in views {
        let burner = view.kind == CreatureKind::Burner;
        if !alive {
            if burner {
                z.host.special.fuses.retain(|f| f.0 != view.id);
                crate::creatures::take_away(world, view.id);
                blow_up(world, tick, z, view.origin, now);
            } else if !z.host.special.settled.contains(&view.id) {
                z.host.special.settled.push(view.id);
                z.host.special.screams.retain(|s| s.0 != view.id);
                effect(
                    world,
                    tick,
                    "maps/zombie_temple/fx_ztem_sonic_zombie",
                    view.origin,
                );
                play(world, tick, "zmb_vocals_sonic_death", 2046, view.origin);
                crate::creatures::kill_where(world, tick, now, |c| {
                    near(c.origin, view.origin, DEATH_WAVE, 100.0)
                });
            }
            continue;
        }
        if burner {
            if let Some(at) = z
                .host
                .special
                .fuses
                .iter()
                .find(|f| f.0 == view.id)
                .map(|f| f.1)
            {
                if now >= at {
                    crate::creatures::kill_where(world, tick, now, |c| c.id == view.id);
                }
            } else if now >= busy
                && players
                    .iter()
                    .any(|p| near(p.1, view.origin, TRIGGER_REACH, 50.0))
            {
                z.host.special.fuses.push((view.id, now + WINDUP_MS));
                act(world, view.id, CreatureAnim::Reach, now + WINDUP_MS);
                play(world, tick, "evt_napalm_zombie_charge", 2046, view.origin);
            }
        } else if now >= busy
            && now >= z.host.special.next_scream_ms
            && players.iter().any(|p| in_scream(&view, p.1))
            && let Some(clip) = crate::zombie_clips::clip(
                view.kind,
                CreatureAnim::Reach,
                view.look,
                view.anim_seq.wrapping_add(1),
            )
        {
            let from = now + clip.hits[0];
            z.host
                .special
                .screams
                .push((view.id, from, from + SCREAM_LASTS_MS));
            z.host.special.next_scream_ms =
                now + 6_000 + world.combat_rng_mut().next_index(4_000) as i32;
            act(world, view.id, CreatureAnim::Reach, now + clip.ms);
        }
    }
    let step = crate::MATCH_TICK_MS as i32;
    let screams = z.host.special.screams.clone();
    for (id, from, until) in screams {
        let Some(view) = world
            .creatures
            .list
            .iter()
            .find(|c| c.view.id == id)
            .map(|c| c.view)
        else {
            continue;
        };
        if (from..from + step).contains(&now) {
            play(world, tick, "zmb_vocals_sonic_scream", 2046, view.origin);
            let yaw = view.angles[1].to_radians();
            let mouth = [view.origin[0], view.origin[1], view.origin[2] + 60.0];
            effect_facing(
                world,
                tick,
                "maps/zombie_temple/fx_ztem_sonic_zombie_attack",
                mouth,
                [yaw.cos(), yaw.sin(), 0.0],
            );
        }
        if (from..until).contains(&now) {
            for (player, at) in &players {
                let blurred = &mut z.host.special.blurred;
                if in_scream(&view, *at) && !blurred.iter().any(|b| b.0 == *player) {
                    diag::info!(Sim, "zombies: the scream reaches player {player:?}");
                    blurred.push((*player, now + BLUR_MS));
                }
            }
        }
    }
    z.host.special.screams.retain(|s| now < s.2);
    z.host.special.blurred.retain(|b| now < b.1);
    let mut fires = std::mem::take(&mut z.host.special.fires);
    fires.retain(|f| now < f.1);
    for (at, _, next) in fires.iter_mut().filter(|f| now >= f.2) {
        *next = now + FIRE_EVERY_MS;
        for (id, feet) in &players {
            if near(*feet, *at, FIRE_REACH, 70.0) {
                z.host.harm.push((*id, FIRE_DAMAGE, *at));
            }
        }
        crate::creatures::kill_where(world, tick, now, |c| {
            !matches!(c.kind, CreatureKind::Burner) && near(c.origin, *at, FIRE_REACH, 70.0)
        });
    }
    z.host.special.fires = fires;
}

fn act(world: &mut FrameWorld, id: u32, anim: CreatureAnim, until: i32) {
    if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
        body.play(anim);
        body.busy_until_ms = until;
        body.strike_ms = None;
        body.strike_again_ms = None;
        body.lunge = 0.0;
    }
}

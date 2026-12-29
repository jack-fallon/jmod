//! What the odder guns make of a zombie: the V-R11 turns it back into a
//! frightened man the rest go after, the Baby Maker shrinks it small enough
//! to step on.

use super::*;

const REACTS_MS: i32 = 1_333;
/// Nobody runs longer than this.
const RUNS_MS: i32 = 25_000;
const BLAST: f32 = 180.0;
const BLAST_DAMAGE: i32 = 10_000;
const FUSE_MS: i32 = 5_000;
const SMALL_MS: i32 = 2_500;
const STEP_REACH: f32 = 34.0;

#[derive(Clone, Copy, Debug)]
struct Turned {
    id: u32,
    by: ClientId,
    runs_ms: i32,
    until_ms: i32,
    /// The upgraded gun's second shot: goes off then.
    fuse_ms: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct TurnedHost {
    men: Vec<Turned>,
    /// Shrunk by whom, and until when.
    small: Vec<(u32, ClientId, i32)>,
    /// Blows to be dealt once the state is back in the world: whom, by whom
    /// and how hard.
    pub hits: Vec<(u32, ClientId, i32)>,
}

pub(super) fn turn(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: u32,
    by: ClientId,
    upgraded: bool,
    now: i32,
) {
    let Some(body) = world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.id == id && c.alive())
    else {
        return;
    };
    let at = body.view.origin;
    match body.view.kind {
        CreatureKind::Director => return director::soothe(z, now),
        CreatureKind::Turned => {
            if let Some(man) = z.host.turned.men.iter_mut().find(|m| m.id == id)
                && upgraded
                && man.fuse_ms.is_none()
            {
                man.fuse_ms = Some(now + FUSE_MS);
                play(world, tick, "zmb_humangun_effect_timer", 2046, at);
            }
            return;
        }
        CreatureKind::Zombie if body.climb.is_none() => {}
        _ => return,
    }
    body.view.kind = CreatureKind::Turned;
    body.view.anim = CreatureAnim::Reach;
    body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
    body.busy_until_ms = now + REACTS_MS;
    body.strike_ms = None;
    body.strike_again_ms = None;
    body.lunge = 0.0;
    body.gait = CreatureAnim::Sprint;
    set_gait(body);
    z.host.turned.men.push(Turned {
        id,
        by,
        runs_ms: now + REACTS_MS,
        until_ms: now + RUNS_MS,
        fuse_ms: None,
    });
    play(world, tick, "zmb_humangun_effect_oneshot", 2046, at);
    diag::info!(Sim, "zombies: a man again at {at:?}");
}

pub(super) fn shrink(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: u32,
    by: ClientId,
    upgraded: bool,
    now: i32,
) {
    let Some(body) = world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.view.id == id && c.alive())
    else {
        return;
    };
    if body.view.kind != CreatureKind::Zombie || body.climb.is_some() {
        return;
    }
    body.view.kind = CreatureKind::Small;
    let at = body.view.origin;
    let lasts =
        SMALL_MS * if upgraded { 2 } else { 1 } + world.combat_rng_mut().next_index(500) as i32;
    z.host.turned.small.push((id, by, now + lasts));
    effect(world, tick, "weapon/shrink_ray/zombie_shrink", at);
    play(world, tick, "evt_shrink", 2046, at);
}

/// Somebody else has him now.
pub(super) fn let_go(z: &mut Zombies, id: u32) {
    z.host.turned.men.retain(|m| m.id != id);
}

/// Where the nearest man runs, for the dead to go after.
fn run(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let havens = map.coast.as_ref().map_or(&[][..], |c| &c.havens);
    let called = lighthouse::calls_men(z);
    let mut men = std::mem::take(&mut z.host.turned.men);
    men.retain(|man| {
        let Some(body) = world
            .creatures
            .list
            .iter_mut()
            .find(|c| c.view.id == man.id && c.alive())
        else {
            return false;
        };
        let at = body.view.origin;
        if now >= man.runs_ms && body.heads_for.is_none() {
            let open = map.reachable(at, &z.view.open, z.view.power);
            let to = havens
                .iter()
                .copied()
                .filter(|h| map.zone_at(*h).is_none_or(|zone| open[zone]))
                .filter(|h| flat(*h, at) > 200.0)
                .min_by(|a, b| flat(*a, at).total_cmp(&flat(*b, at)));
            body.heads_for = called.or(to);
            body.node = None;
            let view = body.view;
            crate::creatures::sound(world, tick, &view, "zmb_humangun_effect_scream");
            return true;
        }
        let there = body.heads_for.is_some_and(|to| flat(to, at) < 50.0);
        let bursts = man.fuse_ms.is_some_and(|when| now >= when);
        if bursts {
            effect(world, tick, "weapon/human_gun/fx_hgun_explosion_ug", at);
            play(world, tick, "zmb_humangun_effect_explosion", 2046, at);
        }
        if there || bursts || now >= man.until_ms {
            let near: Vec<u32> = world
                .creatures
                .list
                .iter()
                .filter(|c| {
                    bursts && c.alive() && c.view.id != man.id && flat(c.view.origin, at) < BLAST
                })
                .map(|c| c.view.id)
                .collect();
            crate::creatures::kill_where(world, tick, now, |c| c.id == man.id);
            z.host
                .turned
                .hits
                .extend(near.into_iter().map(|id| (id, man.by, BLAST_DAMAGE)));
            return false;
        }
        true
    });
    if world.creatures.lure.is_none() {
        world.creatures.lure = men
            .iter()
            .find_map(|m| world.creatures.list.iter().find(|c| c.view.id == m.id))
            .map(|c| c.view.origin);
    }
    z.host.turned.men = men;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    run(world, tick, z, now);
    let players = world.players_on_foot();
    let mut small = std::mem::take(&mut z.host.turned.small);
    small.retain(|(id, by, until)| {
        let Some(body) = world
            .creatures
            .list
            .iter_mut()
            .find(|c| c.view.id == *id && c.alive())
        else {
            return false;
        };
        let at = body.view.origin;
        if now >= *until {
            body.view.kind = CreatureKind::Zombie;
            set_gait(body);
            effect(world, tick, "weapon/shrink_ray/zombie_unshrink", at);
            play(world, tick, "evt_unshrink", 2046, at);
            return false;
        }
        let trod = players
            .iter()
            .any(|(_, feet)| flat(*feet, at) < STEP_REACH && (feet[2] - at[2]).abs() < 40.0);
        if trod {
            effect(
                world,
                tick,
                "maps/zombie_temple/fx_ztem_zombie_mini_squish",
                at,
            );
            play(world, tick, "zmb_mini_squashed", 2046, at);
            z.host.turned.hits.push((*id, *by, 1_000_000));
        }
        !trod
    });
    z.host.turned.small = small;
}

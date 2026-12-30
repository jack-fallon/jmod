//! Moon under way: the endless fight at Area 51, the teleporters and the
//! weight of things.

use super::*;
use crate::zombies_map::on_earth;

const GATHER_MS: i32 = 2_500;
const COOLS_MS: i32 = 5_000;
const GATE_MS: i32 = 3_000;
/// Area 51's gate opens this long after coming there.
const EARTH_GATE_MS: i32 = 20_000;
/// The base's this long after its round.
const BASE_GATE_MS: i32 = 120_000;
/// At first they only walk; then they come running, and harder every so often.
const CALM_MS: i32 = 25_000;
const HARDER_MS: i32 = 20_000;
const LIGHT: i32 = playerstate_iw4::MOON_GRAVITY;

#[derive(Clone, Debug, Default)]
pub(super) struct OutpostHost {
    pub on_earth: bool,
    came_ms: Option<i32>,
    visits: usize,
    /// How strong they are by now, as the round it would be.
    pub strength: u32,
    harder_ms: i32,
    gathered_ms: Option<i32>,
    cools_ms: i32,
    open: [bool; 2],
    opens_ms: [Option<i32>; 2],
    /// The round after which the base's gate starts to charge.
    opens_round: Option<u16>,
    /// When dogs may next be sent.
    dogs_ms: i32,
    hatch_open: bool,
}

pub(super) fn earthly(z: &Zombies) -> bool {
    z.host.outpost.on_earth
}

fn machines(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    for (i, &perk) in post.perks.iter().enumerate() {
        let here = shows(z, i, post.perks.len());
        if let Some(stand) = &map.perks[perk].stand {
            let to = if here { stand.origin } else { sunk(stand) };
            place(world, stand, to, stand.angles);
        }
    }
}

fn shows(z: &Zombies, nth: usize, of: usize) -> bool {
    z.host.outpost.visits % of.max(1) == nth
}

/// Whether the perk machine is there to be used.
pub(super) fn perk_here(z: &Zombies, perk: usize) -> bool {
    z.map.outpost.as_ref().is_none_or(|post| {
        post.perks
            .iter()
            .position(|p| *p == perk)
            .is_none_or(|nth| shows(z, nth, post.perks.len()))
    })
}

fn move_gate(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    pad: usize,
    open: bool,
    now: i32,
) {
    if std::mem::replace(&mut z.host.outpost.open[pad], open) == open {
        return;
    }
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    for (piece, shut, up) in &post.pads[pad].gates {
        z.host.moves.push(Move {
            piece: piece.clone(),
            start_ms: now,
            lasts_ms: GATE_MS,
            kind: if open {
                MoveKind::Shift(*shut, *up)
            } else {
                MoveKind::Shift(*up, *shut)
            },
        });
        gate_solid(world, piece, if open { None } else { Some(*shut) });
    }
    if let Some((piece, ..)) = post.pads[pad].gates.first() {
        play(world, tick, "amb_teleporter_gate_start", 2046, piece.origin);
    }
    z.host.recheck_doors_ms = Some(now + 100);
}

/// The gate's collision at `up` above where the map has it, or away.
fn gate_solid(world: &mut FrameWorld, piece: &Piece, up: Option<f32>) {
    match up {
        Some(up) => {
            let mut at = piece.clone();
            at.origin[2] += up;
            solid(world, &at, true);
        }
        None => solid(world, piece, false),
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.outpost = OutpostHost::default();
    let Some(post) = &map.outpost else { return };
    z.host.outpost.on_earth = true;
    for pad in &post.pads {
        for (piece, shut, _) in &pad.gates {
            let [x, y, up] = piece.origin;
            place(world, piece, [x, y, up + shut], piece.angles);
            gate_solid(world, piece, Some(*shut));
        }
    }
    machines(world, z);
}

fn clear_out(world: &mut FrameWorld, z: &mut Zombies) {
    let all: Vec<u32> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER)
        .filter(|c| {
            matches!(
                c.view.kind,
                CreatureKind::Zombie
                    | CreatureKind::HellHound
                    | CreatureKind::Crawler
                    | CreatureKind::Astronaut
            )
        })
        .map(|c| c.view.id)
        .collect();
    for id in all {
        crate::creatures::take_away(world, id);
    }
    z.host.coming.clear();
}

fn cross(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, riders: &[ClientId], now: i32) {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    let to_base = z.host.outpost.on_earth;
    clear_out(world, z);
    for id in riders {
        if let Some(at) = world.player(*id).map(|ps| ps.origin) {
            effect(world, tick, "maps/zombie/fx_transporter_start", at);
        }
    }
    let lands = &post.pads[usize::from(to_base)].lands;
    set_down(world, riders, lands);
    if let Some(spot) = lands.first() {
        effect(world, tick, "maps/zombie/fx_transporter_beam", spot.0);
        play(world, tick, "evt_teleporter_go", 2046, spot.0);
    }
    let host = &mut z.host.outpost;
    host.on_earth = !to_base;
    host.gathered_ms = None;
    host.cools_ms = now + COOLS_MS;
    host.came_ms = None;
    if to_base {
        host.visits += 1;
        // The first time a round must pass, later two.
        host.opens_round = Some(z.view.round + if host.visits == 1 { 1 } else { 2 });
        host.opens_ms = [None; 2];
        // That round begins anew.
        z.view.round = z.view.round.saturating_sub(1);
        z.view.phase = ZombiesPhase::Break;
        z.host.to_spawn = 0;
        z.host.phase_until_ms = now + COOLS_MS;
    } else {
        if z.view.phase == ZombiesPhase::Break {
            z.view.round += 1;
        }
        z.view.phase = ZombiesPhase::Fight;
        z.host.dog_round = false;
        z.host.next_spawn_ms = now + 1_000;
    }
    move_gate(world, tick, z, 0, false, now);
    move_gate(world, tick, z, 1, false, now);
    machines(world, z);
    diag::info!(
        Sim,
        "zombies: {} go to {}",
        riders.len(),
        if to_base { "the Moon" } else { "Area 51" }
    );
}

/// Off the platform at Area 51 the dogs come, two for everyone out there.
fn dogs(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    let came = z.host.outpost.came_ms.unwrap_or(now);
    if now - came < 2_000 || now < z.host.outpost.dogs_ms {
        return;
    }
    let out: Vec<[f32; 3]> = world
        .players_on_foot()
        .iter()
        .map(|p| p.1)
        .filter(|at| post.wilds.holds(*at))
        .collect();
    if out.is_empty() {
        return;
    }
    let count = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.kind == CreatureKind::HellHound)
        .count();
    let kennels: Vec<usize> = (0..map.spawners.len())
        .filter(|&i| {
            let s = &map.spawners[i];
            s.kind == plan::SpawnKind::Dog
                && on_earth(s.origin)
                && z.host.last_kennel != Some(i)
                && out.iter().all(|at| flat(s.origin, *at) > 250.0)
        })
        .collect();
    if count >= out.len() * 2 || kennels.is_empty() {
        return;
    }
    let index = kennels[world.combat_rng_mut().next_index(kennels.len())];
    z.host.outpost.dogs_ms = now + 3_000 + world.combat_rng_mut().next_index(6_500) as i32;
    z.host.last_kennel = Some(index);
    z.host.coming.push((now + 1_500, index));
    let at = map.spawners[index].origin;
    play(world, tick, "zmb_hellhound_prespawn", 2046, at);
    effect(
        world,
        tick,
        "maps/zombie/fx_zombie_dog_lightning_buildup",
        at,
    );
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(post) = &map.outpost else { return };
    let players = world.players_on_foot();
    world.light.clear();
    for (id, at) in &players {
        let light = !on_earth(*at)
            && (!z.view.power
                || map.zone_at(*at).is_some_and(|zone| {
                    post.light.contains(&zone) || z.host.diggers.breached.contains(&zone)
                }));
        if light {
            world.light.push((*id, LIGHT));
        }
    }
    if z.view.phase == ZombiesPhase::Over || players.is_empty() || z.view.round == 0 {
        return;
    }
    if z.view.power && !z.host.outpost.hatch_open {
        z.host.outpost.hatch_open = true;
        for piece in &post.hatch {
            z.host.moves.push(Move {
                piece: piece.clone(),
                start_ms: now,
                lasts_ms: 1_000,
                kind: MoveKind::Open,
            });
            solid(world, piece, false);
            play(world, tick, "evt_loading_door_start", 2046, piece.origin);
        }
    }
    if z.host.outpost.on_earth {
        dogs(world, tick, z, now);
        let round = u32::from(z.view.round);
        let first = z.host.outpost.visits == 0;
        let host = &mut z.host.outpost;
        let came = *host.came_ms.get_or_insert_with(|| {
            host.strength = round;
            host.harder_ms = now + CALM_MS;
            host.opens_ms[0] = Some(now + EARTH_GATE_MS);
            now
        });
        let calm = first && now - came < CALM_MS;
        if now >= host.harder_ms {
            host.harder_ms += HARDER_MS;
            if now - came > CALM_MS + HARDER_MS / 2 {
                host.strength += 1;
            }
            play(world, tick, "evt_nomans_warning", 2046, players[0].1);
            for body in &mut world.creatures.list {
                if body.alive()
                    && body.view.kind == CreatureKind::Zombie
                    && body.view.owner == NO_OWNER
                {
                    body.gait = CreatureAnim::Sprint;
                    set_gait(body);
                }
            }
        }
        // It never ends, and nothing is dropped.
        let most = if calm { 10 } else { 20 };
        z.host.drops_left = 0;
        z.host.to_spawn = u32::from(living_zombies(world) < most);
        z.host.next_spawn_ms = z
            .host
            .next_spawn_ms
            .min(now + if calm { 1_000 } else { 400 });
    } else if let Some(round) = z.host.outpost.opens_round
        && z.view.round >= round
        && z.view.phase == ZombiesPhase::Fight
    {
        z.host.outpost.opens_round = None;
        z.host.outpost.opens_ms[1] = Some(now + if z.host.hurried { 1_000 } else { BASE_GATE_MS });
    }
    // One lamp for each quarter of the wait.
    z.view.signs = match z.host.outpost.opens_ms[1] {
        _ if z.host.outpost.open[1] => 4,
        Some(at) => (4 - 4 * (at - now).clamp(0, BASE_GATE_MS) / BASE_GATE_MS).min(3) as u8,
        None => 0,
    };
    let here = usize::from(!z.host.outpost.on_earth);
    if z.host.outpost.opens_ms[here].is_some_and(|at| now >= at) {
        z.host.outpost.opens_ms[here] = None;
        move_gate(world, tick, z, here, true, now);
    }
    // Everyone must be in it.
    let inside = |at: [f32; 3]| {
        post.pads[here].bounds.is_some_and(|(low, high)| {
            (0..3).all(|i| at[i] >= low[i] - 16.0 && at[i] <= high[i] + 16.0)
        })
    };
    if !z.host.outpost.open[here]
        || now < z.host.outpost.cools_ms
        || !players.iter().all(|(_, at)| inside(*at))
    {
        z.host.outpost.gathered_ms = None;
        return;
    }
    let since = *z.host.outpost.gathered_ms.get_or_insert(now);
    if since == now {
        play(world, tick, "evt_teleporter_warmup", 2046, players[0].1);
    }
    if now - since >= GATHER_MS {
        let riders: Vec<ClientId> = players.iter().map(|(id, _)| *id).collect();
        cross(world, tick, z, &riders, now);
    }
}

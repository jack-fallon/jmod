//! Finding parts, and putting them together on a bench. Mob of the Dead and
//! Origins let everyone's finds count for all; on the maps before them each
//! player carries one part at a time.

use super::plan::{Gear, Gives, THINGS, Where};
use super::*;

/// How long putting parts together takes.
const BUILD_MS: i32 = 3_000;
/// How long the kit has the Blundergat, and keeps the Acid Gat ready.
const ACID_MS: i32 = 3_500;
const ACID_WAITS_MS: i32 = 15_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// Out of reach until something is done.
    Away,
    Lies([f32; 3], [f32; 3]),
    Held(ClientId),
    /// Found, where finds are everyone's.
    Found,
    Built,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Acid {
    Idle,
    Working {
        user: ClientId,
        until_ms: i32,
        weapon: u32,
    },
    Ready {
        user: ClientId,
        until_ms: i32,
        weapon: u32,
    },
}

#[derive(Clone, Copy, Debug)]
struct Work {
    who: ClientId,
    bench: usize,
    thing: usize,
    since_ms: i32,
    seen_ms: i32,
    next_ms: i32,
}

#[derive(Clone, Debug)]
pub(crate) struct BenchHost {
    parts: Vec<Part>,
    /// What stands finished on each bench.
    done: Vec<Option<usize>>,
    work: Vec<Work>,
    acid: Acid,
}

impl Default for BenchHost {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            done: Vec::new(),
            work: Vec::new(),
            acid: Acid::Idle,
        }
    }
}

/// What can be done here: take a part, build, or have what was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BenchUse {
    Part(usize),
    Build(usize, usize),
    /// Nothing at hand fits.
    Lacks(usize),
    Take(usize),
    Dip(usize),
    Dipping(usize),
    TakeDipped(usize),
}

/// What a hint about a bench says, as [`ZombieHint::Bench`] numbers it.
pub mod step {
    pub const PART: u8 = 0;
    pub const BUILD: u8 = 1;
    pub const LACKS: u8 = 2;
    pub const TAKE: u8 = 3;
    pub const DIP: u8 = 4;
    pub const DIPPING: u8 = 5;
    pub const TAKE_DIPPED: u8 = 6;
}

fn shared(z: &Zombies) -> bool {
    matches!(z.map.name.as_str(), "zm_prison" | "zm_tomb")
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let benches = &map.second.benches;
    z.host.benches = BenchHost::default();
    z.host.benches.done = vec![None; benches.benches.len()];
    for part in &benches.parts {
        let pick = if part.sure { 0 } else { world.combat_rng_mut().next_index(part.spots.len()) };
        let (origin, angles) = part.spots[pick];
        place(world, &part.piece, origin, angles);
        z.host.benches.parts.push(Part::Lies(origin, angles));
    }
    for (_, shown) in benches.benches.iter().flat_map(|b| &b.things) {
        if let Some(shown) = shown {
            place(world, shown, sunk(shown), shown.angles);
        }
    }
    if !stands(z, Gives::Pack) {
        stand_pack(world, z, false);
    }
    bus::show_built(world, z);
    if !benches.parts.is_empty() {
        diag::info!(
            Sim,
            "zombies: {} parts lie about, {} benches",
            benches.parts.len(),
            benches.benches.len()
        );
    }
}

/// What gives `what` was built in another match, and stands.
pub(super) fn stands_already(world: &mut FrameWorld, z: &mut Zombies, what: Gives) {
    let map = Arc::clone(&z.map);
    let benches = &map.second.benches;
    for (b, bench) in benches.benches.iter().enumerate() {
        let found = bench.things.iter().find(|(t, _)| THINGS[*t].gives == what);
        let Some((thing, shown)) = found else {
            continue;
        };
        z.host.benches.done[b] = Some(*thing);
        if let Some(shown) = shown {
            place(world, shown, shown.origin, shown.angles);
        }
        for (i, part) in benches.parts.iter().enumerate() {
            if part.thing == *thing {
                z.host.benches.parts[i] = Part::Built;
                place(world, &part.piece, sunk(&part.piece), part.piece.angles);
            }
        }
    }
}

fn stand_pack(world: &mut FrameWorld, z: &Zombies, up: bool) {
    let map = Arc::clone(&z.map);
    for piece in &map.second.benches.pack {
        let origin = if up { piece.origin } else { sunk(piece) };
        place(world, piece, origin, piece.angles);
        solid(world, piece, up);
    }
}

/// Whether nobody has to build the map's `what` (any more).
pub(super) fn stands(z: &Zombies, what: Gives) -> bool {
    let benches = z.map.second.benches.benches.iter();
    benches
        .zip(&z.host.benches.done)
        .all(|(b, done)| done.is_some() || THINGS[b.things[0].0].gives != what)
}

/// The bench on which `what` was built, and its piece there.
fn done_piece(z: &Zombies, what: Gives) -> Option<&Piece> {
    let mut all = z
        .map
        .second
        .benches
        .benches
        .iter()
        .zip(&z.host.benches.done);
    all.find_map(|(bench, done)| {
        let thing = done.filter(|t| THINGS[*t].gives == what)?;
        let (_, piece) = bench.things.iter().find(|(t, _)| *t == thing)?;
        piece.as_ref()
    })
}

/// Where bench `b` is now: some are on the bus.
fn spot_of(z: &Zombies, b: usize) -> [f32; 3] {
    let bench = &z.map.second.benches.benches[b];
    match bus::builds(z, bench.origin, THINGS[bench.things[0].0].gives) {
        Some(_) => bus::front(z, bench.origin),
        None => bench.origin,
    }
}

/// The bench on which `what` was built.
pub(super) fn done_at(z: &Zombies, what: Gives) -> Option<[f32; 3]> {
    let benches = z.map.second.benches.benches.iter();
    let mut all = benches.zip(&z.host.benches.done);
    all.find_map(|(bench, done)| (THINGS[(*done)?].gives == what).then_some(bench.origin))
}

/// Where the finished `what` stands, and facing where.
pub(super) fn where_done(z: &Zombies, what: Gives) -> Option<([f32; 3], f32)> {
    done_piece(z, what).map(|p| (p.origin, p.angles[1]))
}

/// The finished `what` is on its bench, or away from it.
pub(super) fn shows(world: &mut FrameWorld, z: &Zombies, what: Gives, there: bool) {
    if let Some(piece) = done_piece(z, what) {
        let at = if there { piece.origin } else { sunk(piece) };
        place(world, piece, at, piece.angles);
    }
}

/// Testing: `id` has `what`, built or not.
pub(super) fn gear_for(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    n: usize,
) {
    let all = z.map.second.benches.benches.iter().flat_map(|b| &b.things);
    let gear: Vec<Gear> = all
        .filter_map(|(t, _)| match THINGS[*t].gives {
            Gives::Gear(what) => Some(what),
            _ => None,
        })
        .collect();
    if let Some(what) = gear.get(n % gear.len().max(1)) {
        gear::give(world, tick, z, id, *what);
    }
}

/// Whether there is any use for `thing` now.
fn wanted(z: &Zombies, thing: usize) -> bool {
    match THINGS[thing].gives {
        Gives::Plane => escape::wants(z, false),
        Gives::Fuel => escape::wants(z, true),
        _ => true,
    }
}

fn part_named(z: &Zombies, name: &str) -> Option<usize> {
    let mut parts = z.map.second.benches.parts.iter();
    parts.position(|p| THINGS[p.thing].parts[p.part].0 == name)
}

/// Takes the part the map calls `name` out of reach.
pub(super) fn put_away(world: &mut FrameWorld, z: &mut Zombies, name: &str) {
    if let Some(i) = part_named(z, name) {
        let piece = &z.map.second.benches.parts[i].piece;
        place(world, piece, sunk(piece), piece.angles);
        z.host.benches.parts[i] = Part::Away;
    }
}

/// There it is, where `lies` says from where the map has it.
pub(super) fn release(
    world: &mut FrameWorld,
    z: &mut Zombies,
    name: &str,
    lies: impl Fn([f32; 3]) -> [f32; 3],
) {
    let Some(i) = part_named(z, name).filter(|i| z.host.benches.parts[*i] == Part::Away) else {
        return;
    };
    let part = &z.map.second.benches.parts[i];
    let (home, angles) = part.spots[0];
    let origin = lies(home);
    place(world, &part.piece, origin, angles);
    z.host.benches.parts[i] = Part::Lies(origin, angles);
}

/// Whether it is still out of reach.
pub(super) fn is_away(z: &Zombies, name: &str) -> bool {
    part_named(z, name).is_some_and(|i| z.host.benches.parts[i] == Part::Away)
}

pub(super) fn piece_of(z: &Zombies, name: &str) -> Option<Piece> {
    part_named(z, name).map(|i| z.map.second.benches.parts[i].piece.clone())
}

/// Where the map has it.
pub(super) fn home_of(z: &Zombies, name: &str) -> Option<[f32; 3]> {
    part_named(z, name).map(|i| z.map.second.benches.parts[i].spots[0].0)
}

pub(super) fn is_found(z: &Zombies, name: &str) -> bool {
    part_named(z, name).is_some_and(|i| z.host.benches.parts[i] == Part::Found)
}

/// Whether `id` carries the one part the map calls `name`.
pub(super) fn holds(z: &Zombies, id: ClientId, name: &str) -> bool {
    part_named(z, name).is_some_and(|i| has(z, id, i))
}

/// That part is used up.
pub(super) fn spend(world: &mut FrameWorld, z: &mut Zombies, name: &str) {
    put_away(world, z, name);
}

/// There is another, at any of its places.
pub(super) fn another(world: &mut FrameWorld, z: &mut Zombies, name: &str) {
    let Some(i) = part_named(z, name).filter(|i| z.host.benches.parts[*i] == Part::Away) else {
        return;
    };
    let map = Arc::clone(&z.map);
    let part = &map.second.benches.parts[i];
    let (origin, angles) = part.spots[world.combat_rng_mut().next_index(part.spots.len())];
    place(world, &part.piece, origin, angles);
    z.host.benches.parts[i] = Part::Lies(origin, angles);
}

/// `thing` is to be put together once more.
pub(super) fn again(world: &mut FrameWorld, z: &mut Zombies, thing: usize) {
    let map = Arc::clone(&z.map);
    for (i, part) in map.second.benches.parts.iter().enumerate() {
        if part.thing == thing {
            let (origin, angles) = part.spots[0];
            place(world, &part.piece, origin, angles);
            z.host.benches.parts[i] = Part::Lies(origin, angles);
        }
    }
    for done in &mut z.host.benches.done {
        if *done == Some(thing) {
            *done = None;
        }
    }
}

fn has(z: &Zombies, id: ClientId, part: usize) -> bool {
    match z.host.benches.parts[part] {
        Part::Held(who) => who == id,
        Part::Found => true,
        _ => false,
    }
}

/// How many of `thing`'s parts `id` could put in now, how many it still
/// lacks after that.
fn at_hand(z: &Zombies, id: ClientId, thing: usize) -> (usize, usize) {
    let mut count = (0, 0);
    for (i, part) in z.map.second.benches.parts.iter().enumerate() {
        if part.thing != thing || z.host.benches.parts[i] == Part::Built {
        } else if has(z, id, i) {
            count.0 += 1;
        } else {
            count.1 += 1;
        }
    }
    count
}

fn dips(world: &FrameWorld, id: ClientId) -> Option<u32> {
    let held = world.player(id)?.weapon;
    let better = match world
        .weapon_script_name(held)
        .trim_end_matches("_mp")
        .trim_end_matches("_zm")
    {
        "blundergat" => "blundersplat_zm",
        "blundergat_upgraded" => "blundersplat_upgraded_zm",
        _ => return None,
    };
    first_of(world, &[better])
}

fn carries_gun(world: &FrameWorld, id: ClientId, name: &str) -> bool {
    let Some(weapon) = first_of(world, &[name]) else {
        return true;
    };
    world
        .player(id)
        .is_some_and(|ps| ps.weapons.contains(&(weapon as i32)))
}

/// Everything here for `id`, and how near one must be.
pub(super) fn offers(
    world: &FrameWorld,
    z: &Zombies,
    id: ClientId,
) -> Vec<([f32; 3], f32, BenchUse)> {
    let mut out = Vec::new();
    let benches = &z.map.second.benches;
    if z.host.benches.parts.len() != benches.parts.len() {
        return out;
    }
    for (i, part) in z.host.benches.parts.iter().enumerate() {
        if let Part::Lies(origin, _) = part {
            out.push((*origin, 76.0, BenchUse::Part(i)));
        }
    }
    for (b, bench) in benches.benches.iter().enumerate() {
        let what = match z.host.benches.done[b] {
            Some(thing) => match THINGS[thing].gives {
                Gives::Plane
                | Gives::Fuel
                | Gives::Nothing
                | Gives::Table
                | Gives::Tower(_)
                | Gives::Power
                | Gives::Pack
                | Gives::Plow
                | Gives::Ladder
                | Gives::Hatch
                | Gives::Key => continue,
                Gives::Staff(name) => {
                    if staffs::carried(world, id).is_some() || staffs::is_out(world, z, name) {
                        continue;
                    }
                    BenchUse::Take(b)
                }
                Gives::Drone if !drone::is_home(z) => continue,
                Gives::Drone => BenchUse::Take(b),
                Gives::Gear(what) if gear::has(z, id, what) => continue,
                Gives::Gear(_) => BenchUse::Take(b),
                Gives::Gun(name) if carries_gun(world, id, name) => continue,
                Gives::Gun(_) => BenchUse::Take(b),
                Gives::AcidGat => match z.host.benches.acid {
                    Acid::Idle if dips(world, id).is_some() => BenchUse::Dip(b),
                    Acid::Ready { user, .. } if user == id => BenchUse::TakeDipped(b),
                    Acid::Working { user, .. } if user == id => BenchUse::Dipping(b),
                    _ => continue,
                },
            },
            None if !wanted(z, bench.things[0].0) => continue,
            None => {
                // An open bench takes what is complete; another any part.
                let open = THINGS[bench.things[0].0].place == Where::Open;
                let left = bench
                    .things
                    .iter()
                    .filter(|(t, _)| !z.host.benches.done.contains(&Some(*t)));
                let mut found = None;
                let mut any = false;
                for (thing, _) in left {
                    any = true;
                    let (ready, lacks) = at_hand(z, id, *thing);
                    if ready > 0 && (lacks == 0 || !open) {
                        found = Some(*thing);
                        break;
                    }
                }
                match found {
                    Some(thing) => BenchUse::Build(b, thing),
                    None if any => BenchUse::Lacks(b),
                    None => continue,
                }
            }
        };
        let on_bus = bus::builds(z, bench.origin, THINGS[bench.things[0].0].gives);
        match on_bus {
            Some(true) => out.push((spot_of(z, b), 110.0, what)),
            Some(false) => {}
            None => out.push((bench.origin, USE_REACH, what)),
        }
    }
    out
}

pub(super) fn hint(z: &Zombies, id: ClientId, what: BenchUse, now: i32) -> ZombieHint {
    let on =
        |b: usize| z.host.benches.done[b].unwrap_or(z.map.second.benches.benches[b].things[0].0);
    let (thing, step, done) = match what {
        BenchUse::Part(i) => (z.map.second.benches.parts[i].thing, step::PART, 0),
        BenchUse::Build(b, thing) => {
            let work = z
                .host
                .benches
                .work
                .iter()
                .find(|w| w.who == id && w.bench == b);
            let share = work.map_or(0, |w| ((now - w.since_ms) * 100 / BUILD_MS).clamp(1, 100));
            (thing, step::BUILD, share as u8)
        }
        BenchUse::Lacks(b) => (on(b), step::LACKS, 0),
        BenchUse::Take(b) => (on(b), step::TAKE, 0),
        BenchUse::Dip(b) => (on(b), step::DIP, 0),
        BenchUse::Dipping(b) => (on(b), step::DIPPING, 0),
        BenchUse::TakeDipped(b) => (on(b), step::TAKE_DIPPED, 0),
    };
    ZombieHint::Bench {
        thing: thing as u8,
        step,
        done,
    }
}

/// `id` holds the button; `fresh` the first time since they let go.
pub(super) fn hold(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: BenchUse,
    fresh: bool,
    now: i32,
) {
    if let BenchUse::Build(bench, thing) = what {
        build(world, tick, z, id, (bench, thing), now);
        return;
    }
    if !fresh {
        return;
    }
    if let Some(host) = z.host_mut(id) {
        host.use_spent = true;
    }
    match what {
        BenchUse::Part(i) => take_part(world, tick, z, id, i),
        BenchUse::Take(b) => {
            let name = match z.host.benches.done[b].map(|t| THINGS[t].gives) {
                Some(Gives::Gun(name)) => name,
                Some(Gives::Staff(name)) => {
                    staffs::hand(world, tick, z, id, name);
                    return;
                }
                Some(Gives::Drone) => {
                    drone::hand(world, tick, z, id);
                    return;
                }
                Some(Gives::Gear(what)) => {
                    gear::hand(world, tick, z, id, what);
                    return;
                }
                _ => return,
            };
            if let Some(weapon) = first_of(world, &[name]) {
                hand_gun(world, tick, id, weapon, z.room(id) + 1);
                shields::fresh(z, id, name);
            }
        }
        BenchUse::Dip(b) => {
            let Some(weapon) = dips(world, id) else {
                return;
            };
            crate::item::take_held_weapon(world, tick, id);
            z.host.benches.acid = Acid::Working {
                user: id,
                until_ms: now + ACID_MS,
                weapon,
            };
            let at = z.map.second.benches.benches[b].origin;
            play(world, tick, "zmb_acidgat_upgrade_machine", 2046, at);
            floors::cue(z, "packasplat_start");
        }
        BenchUse::TakeDipped(_) => {
            if let Acid::Ready { weapon, .. } = z.host.benches.acid {
                z.host.benches.acid = Acid::Idle;
                hand_gun(world, tick, id, weapon, z.room(id));
            }
        }
        _ => {}
    }
}

fn take_part(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, i: usize) {
    let map = Arc::clone(&z.map);
    let parts = &map.second.benches.parts;
    let Part::Lies(origin, angles) = z.host.benches.parts[i] else {
        return;
    };
    if shared(z) {
        z.host.benches.parts[i] = Part::Found;
    } else {
        // What they had stays here instead.
        for (j, part) in parts.iter().enumerate() {
            let key = |t: usize| THINGS[t].gives == Gives::Key;
            let same = key(part.thing) == key(parts[i].thing);
            if same && z.host.benches.parts[j] == Part::Held(id) {
                z.host.benches.parts[j] = Part::Lies(origin, angles);
                place(world, &part.piece, origin, angles);
            }
        }
        z.host.benches.parts[i] = Part::Held(id);
    }
    let piece = &parts[i].piece;
    place(world, piece, sunk(piece), piece.angles);
    play(world, tick, "zmb_craftable_pickup", 2046, origin);
    play(world, tick, "zmb_buildable_pickup", 2046, origin);
    let (thing, part) = (parts[i].thing, parts[i].part);
    diag::info!(
        Sim,
        "zombies: client {} has {}",
        id.0,
        THINGS[thing].parts[part].0
    );
}

fn build(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    (bench, thing): (usize, usize),
    now: i32,
) {
    let at = spot_of(z, bench);
    if z.host
        .benches
        .work
        .iter()
        .any(|w| w.who != id && w.bench == bench)
    {
        return;
    }
    let Some(work) = z.host.benches.work.iter_mut().find(|w| w.who == id) else {
        z.host.benches.work.push(Work {
            who: id,
            bench,
            thing,
            since_ms: now,
            seen_ms: now,
            next_ms: now,
        });
        return;
    };
    if (work.bench, work.thing) != (bench, thing) {
        (work.bench, work.thing, work.since_ms) = (bench, thing, now);
    }
    work.seen_ms = now;
    if now >= work.next_ms {
        work.next_ms = now + 500;
        play(world, tick, "zmb_craftable_loop", 2046, at);
        effect(
            world,
            tick,
            "maps/zombie/fx_zmb_buildable_assemble_dust",
            at,
        );
        return;
    }
    if now - work.since_ms < BUILD_MS {
        return;
    }
    z.host.benches.work.retain(|w| w.who != id);
    if let Some(host) = z.host_mut(id) {
        host.use_spent = true;
    }
    let map = Arc::clone(&z.map);
    for (i, _) in map
        .second
        .benches
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.thing == thing)
    {
        if has(z, id, i) {
            z.host.benches.parts[i] = Part::Built;
        }
    }
    if at_hand(z, id, thing).1 == 0 {
        finish(world, tick, z, bench, thing);
    }
}

fn finish(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, bench: usize, thing: usize) {
    let map = Arc::clone(&z.map);
    let place_at = &map.second.benches.benches[bench];
    z.host.benches.done[bench] = Some(thing);
    play(
        world,
        tick,
        "zmb_buildable_complete",
        2046,
        spot_of(z, bench),
    );
    diag::info!(Sim, "zombies: {} is built", THINGS[thing].title);
    if let Some((_, Some(shown))) = place_at.things.iter().find(|(t, _)| *t == thing) {
        place(world, shown, shown.origin, shown.angles);
    }
    match THINGS[thing].gives {
        Gives::Plane | Gives::Fuel => escape::is_whole(world, z),
        // The parts themselves are the switch.
        Gives::Power => {
            for part in map.second.benches.parts.iter().filter(|p| p.thing == thing) {
                place(world, &part.piece, part.piece.origin, part.piece.angles);
            }
        }
        Gives::Pack => stand_pack(world, z, true),
        Gives::Plow | Gives::Ladder | Gives::Hatch => bus::is_built(world, z),
        _ => {}
    }
}

/// Testing: every part is found, or, when they are, everything is built.
pub(super) fn try_out(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let mut any = false;
    for (i, part) in map.second.benches.parts.iter().enumerate() {
        let there = matches!(
            z.host.benches.parts[i],
            Part::Away | Part::Lies(..) | Part::Held(_)
        );
        if there && wanted(z, part.thing) {
            any = true;
            z.host.benches.parts[i] = Part::Found;
            place(world, &part.piece, sunk(&part.piece), part.piece.angles);
        }
    }
    if any {
        diag::info!(Sim, "zombies: every part is found");
        return;
    }
    for (b, bench) in map.second.benches.benches.iter().enumerate() {
        let left = bench
            .things
            .iter()
            .find(|(t, _)| !z.host.benches.done.contains(&Some(*t)) && wanted(z, *t));
        if let Some((thing, _)) = left.filter(|_| z.host.benches.done[b].is_none()) {
            finish(world, tick, z, b, *thing);
        }
    }
    for (part, of) in z
        .host
        .benches
        .parts
        .iter_mut()
        .zip(&map.second.benches.parts)
    {
        if *part == Part::Found && THINGS[of.thing].gives != Gives::Key {
            *part = Part::Built;
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let benches = &map.second.benches;
    if benches.parts.is_empty() || z.host.benches.parts.len() != benches.parts.len() {
        return;
    }
    // Letting go loses it.
    z.host.benches.work.retain(|w| now - w.seen_ms < 200);
    match z.host.benches.acid {
        Acid::Working {
            user,
            until_ms,
            weapon,
        } if now >= until_ms => {
            z.host.benches.acid = Acid::Ready {
                user,
                until_ms: now + ACID_WAITS_MS,
                weapon,
            };
        }
        Acid::Ready { until_ms, .. } if now >= until_ms => z.host.benches.acid = Acid::Idle,
        _ => {}
    }
    // Whoever falls or leaves drops what they carried.
    for (i, part) in benches.parts.iter().enumerate() {
        let Part::Held(who) = z.host.benches.parts[i] else {
            continue;
        };
        let up = z.view.players.iter().any(|p| p.id == who && !p.down);
        if up {
            continue;
        }
        let (home, angles) = part.spots[0];
        let origin = world
            .player(who)
            .map_or(home, |ps| [ps.origin[0], ps.origin[1], ps.origin[2] + 4.0]);
        z.host.benches.parts[i] = Part::Lies(origin, angles);
        place(world, &part.piece, origin, angles);
        play(world, tick, "zmb_buildable_piece_add", 2046, origin);
    }
    // What each has, for the corner of the screen.
    let bits = |z: &Zombies, id: ClientId| {
        (0..benches.parts.len().min(32))
            .filter(|i| has(z, id, *i))
            .fold(0u32, |bits, i| bits | 1 << i)
    };
    for i in 0..z.view.players.len() {
        let id = z.view.players[i].id;
        z.view.players[i].parts = bits(z, id) | relics::shovel_bits(z, id);
    }
}

/// The pictures of the parts `bits` names on `map`, in the map's order.
pub fn part_pictures(map: &str, bits: u32) -> impl Iterator<Item = &'static str> + use<'_> {
    let all = THINGS.iter().filter(move |t| t.maps.contains(&map));
    let shovels = [
        (1 << 31, "zom_hud_craftable_tank_shovel"),
        (1 << 30, "zom_hud_shovel_gold"),
    ];
    let digs = map == "zm_tomb";
    let shovels = shovels
        .into_iter()
        .filter_map(move |(bit, icon)| (digs && bits & bit != 0).then_some(icon));
    let bits = if digs { bits & !(3 << 30) } else { bits };
    all.flat_map(|t| t.parts.iter().map(|(_, icon)| *icon))
        .enumerate()
        .filter_map(move |(i, icon)| (bits >> i.min(31) & 1 != 0).then_some(icon))
        .chain(shovels)
}

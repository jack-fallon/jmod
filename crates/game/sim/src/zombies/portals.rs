//! Origins' gramophone: with the right record on it opens the crypt under
//! the field, and the four portals to the Crazy Place, where the gems are.

use super::plan::{CRAZY, CRYPT, Portals, Stand};
use super::*;

const OPENS_MS: i32 = 12_000;
/// How long the way back stays open.
const WAITS_MS: i32 = 20_000;
/// Between two places.
const TRAVELS_MS: i32 = 2_000;
/// The stairs begin to move once the song has.
const SINKS_AFTER_MS: i32 = 6_000;
const STAIRS_MS: i32 = 10_000;
/// How a plinth comes up with its gem.
const RISES_MS: i32 = 6_000;
const PLINTH_LOW: f32 = -78.0;
const PLINTH_GEM: f32 = -40.0;
const PLINTH_STAFF: f32 = 15.0;
const MAKES_ROOM_MS: i32 = 1_500;

const PLAYER: &str = "gramophone_vinyl_player";
const RECORDS: [&str; 5] = [
    "gramophone_vinyl_master",
    "gramophone_vinyl_fire",
    "gramophone_vinyl_air",
    "gramophone_vinyl_elec",
    "gramophone_vinyl_ice",
];
const SONGS: [&str; 5] = [
    "mus_gramophone_electric",
    "mus_gramophone_fire",
    "mus_gramophone_air",
    "mus_gramophone_electric",
    "mus_gramophone_ice",
];
pub(super) const GEMS: [&str; 4] = [
    "elemental_staff_fire_gem",
    "elemental_staff_air_gem",
    "elemental_staff_lightning_gem",
    "elemental_staff_water_gem",
];

const LIGHTS: u8 = 79;
const GLOWS: u8 = 83;

/// A portal at work: since when, and its light once it is open.
#[derive(Clone, Copy, Debug)]
struct Open {
    portal: usize,
    back: bool,
    since_ms: i32,
    light: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct Traveller {
    id: ClientId,
    portal: usize,
    back: bool,
    until_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PortalHost {
    /// Where the gramophone stands, the crypt first, and since when.
    plays: Option<(usize, i32)>,
    open: Vec<Open>,
    travellers: Vec<Traveller>,
    /// When each plinth began to rise, and how high it stands.
    rises: [Option<i32>; 4],
    gems: [Option<u32>; 4],
    /// When each made room for its staff.
    rooms: [Option<i32>; 4],
    stairs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PortalUse {
    Place(usize),
    Lacks,
    PickUp,
    Back(usize),
}

impl PortalUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Place(_) => 56,
            Self::PickUp => 57,
            Self::Lacks => 58,
            Self::Back(_) => 59,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn cue(z: &mut Zombies, portal: usize, back: bool, given: bool) {
    let side = if back { "back" } else { "way" };
    floors::set_cue(z, &format!("portal_{side}_{}", portal + 1), given);
}

fn place_of(portals: &Portals, which: usize) -> Stand {
    match which {
        0 => portals.crypt,
        n => portals.portals[n - 1].plays,
    }
}

fn plinth(world: &mut FrameWorld, piece: &Piece, up: f32) {
    let [x, y, z] = piece.origin;
    place(world, piece, [x, y, z + up], piece.angles);
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    z.host.portals = PortalHost::default();
    let Some(portals) = &map.second.portals else {
        return;
    };
    for portal in &portals.portals {
        if let Some(piece) = &portal.plinth {
            plinth(world, piece, PLINTH_LOW);
        }
    }
    for gem in GEMS {
        benches::put_away(world, z, gem);
    }
    diag::info!(
        Sim,
        "zombies: {} portals, {} places to dig",
        portals.portals.len(),
        portals.mounds.len()
    );
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], f32, PortalUse)> {
    let Some(portals) = &z.map.second.portals else {
        return Vec::new();
    };
    let host = &z.host.portals;
    let mut out = Vec::new();
    let found = benches::is_found(z, PLAYER);
    for which in 0..=portals.portals.len() {
        if which == 0 && host.stairs && host.plays.is_none_or(|p| p.0 != 0) {
            continue;
        }
        let (at, _) = place_of(portals, which);
        let what = match host.plays {
            Some((here, _)) if here == which => {
                let busy = match which {
                    0 => !host.stairs,
                    n => !host
                        .open
                        .iter()
                        .any(|o| o.portal == n - 1 && !o.back && o.light.is_some()),
                };
                if busy {
                    continue;
                }
                PortalUse::PickUp
            }
            Some(_) => PortalUse::Lacks,
            None if found && benches::is_found(z, RECORDS[which]) => PortalUse::Place(which),
            None => PortalUse::Lacks,
        };
        out.push((at, 76.0, what));
    }
    for (i, portal) in portals.portals.iter().enumerate() {
        if !host.open.iter().any(|o| o.portal == i && o.back) {
            out.push((portal.asks, 76.0, PortalUse::Back(i)));
        }
    }
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: PortalUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(portals) = &map.second.portals else {
        return;
    };
    match what {
        PortalUse::Lacks => {}
        PortalUse::Place(which) => {
            let (at, yaw) = place_of(portals, which);
            z.host.portals.plays = Some((which, now));
            if let Some(piece) = benches::piece_of(z, PLAYER) {
                place(world, &piece, at, [0.0, yaw, 0.0]);
            }
            play(world, tick, SONGS[which], 2046, at);
            say(world, tick, id, "place_gramophone", 100);
            if which == 0 {
                play(world, tick, "zmb_crypt_stairs", 2046, at);
            } else {
                opens(world, tick, z, (which - 1, false), now);
            }
            diag::info!(Sim, "zombies: the gramophone plays at {which}");
        }
        PortalUse::PickUp => {
            let Some((which, _)) = z.host.portals.plays.take() else {
                return;
            };
            if let Some(piece) = benches::piece_of(z, PLAYER) {
                place(world, &piece, sunk(&piece), piece.angles);
            }
            let at = place_of(portals, which).0;
            play(world, tick, "zmb_craftable_pickup", 2046, at);
            if which > 0 {
                closes(world, tick, z, portals, (which - 1, false));
            }
        }
        PortalUse::Back(i) => opens(world, tick, z, (i, true), now),
    }
}

fn middle(portals: &Portals, (i, back): (usize, bool)) -> Stand {
    let portal = &portals.portals[i];
    if back { portal.way_back } else { portal.middle }
}

fn opens(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    (portal, back): (usize, bool),
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(portals) = &map.second.portals else {
        return;
    };
    let at = middle(portals, (portal, back)).0;
    play(world, tick, "zmb_teleporter_anim_start", 2046, at);
    cue(z, portal, back, true);
    z.host.portals.open.push(Open {
        portal,
        back,
        since_ms: now,
        light: None,
    });
}

fn closes(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    portals: &Portals,
    which: (usize, bool),
) {
    z.host.portals.open.retain(|o| {
        let this = (o.portal, o.back) == which;
        if let Some(light) = o.light.filter(|_| this) {
            crate::creatures::take_away(world, light);
        }
        !this
    });
    cue(z, which.0, which.1, false);
    let at = middle(portals, which).0;
    play(world, tick, "zmb_teleporter_anim_collapse_pew", 2046, at);
}

pub(super) fn is_away(z: &Zombies, id: ClientId) -> bool {
    z.host.portals.travellers.iter().any(|t| t.id == id)
}

/// Testing: all four gems are up.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    if let Some(portals) = &map.second.portals {
        for which in 0..4 {
            raises(world, tick, z, portals, which, now - RISES_MS);
        }
    }
}

/// Plinth `i` makes room for its staff.
pub(super) fn makes_room(z: &mut Zombies, i: usize, now: i32) {
    z.host.portals.rooms[i].get_or_insert(now);
}

/// Somebody came through: up comes the gem.
fn raises(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    portals: &Portals,
    i: usize,
    now: i32,
) {
    if z.host.portals.rises[i].is_some() {
        return;
    }
    z.host.portals.rises[i] = Some(now);
    if let Some(piece) = &portals.portals[i].plinth {
        play(world, tick, "zmb_chamber_plinth_move", 2046, piece.origin);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(portals) = &map.second.portals else {
        return;
    };
    if let Some((0, since)) = z.host.portals.plays
        && !z.host.portals.stairs
    {
        let door = map.doors.iter().position(|d| d.target == CRYPT);
        if let Some(door) = door.filter(|_| now - since >= SINKS_AFTER_MS) {
            open_door(world, tick, z, door, now);
            z.host.portals.stairs = now - since >= SINKS_AFTER_MS + STAIRS_MS;
        }
    }
    let mut shut = Vec::new();
    for o in 0..z.host.portals.open.len() {
        let open = z.host.portals.open[o];
        let which = (open.portal, open.back);
        let (at, yaw) = middle(portals, which);
        if now - open.since_ms < OPENS_MS {
            continue;
        }
        if open.light.is_none() {
            let look = LIGHTS + open.portal as u8;
            let light = staffs::stands(world, look, at, yaw, now);
            z.host.portals.open[o].light = Some(light);
            play(world, tick, "zmb_teleporter_loop_post", 2046, at);
            let door = map.doors.iter().position(|d| d.target == CRAZY);
            if let Some(door) = door.filter(|_| !open.back) {
                open_door(world, tick, z, door, now);
            }
            diag::info!(
                Sim,
                "zombies: portal {} is open, back {}",
                open.portal + 1,
                open.back
            );
        }
        if open.back && now - open.since_ms >= OPENS_MS + WAITS_MS {
            shut.push(which);
            continue;
        }
        let reach = if open.back { 120.0 } else { 62.0 };
        for (id, here) in world.players_on_foot() {
            let prone = world
                .player(id)
                .is_some_and(|ps| ps.view_height_target < 30);
            let near = flat(here, at) < reach && (here[2] - at[2] + 50.0).abs() < 90.0;
            if near && !prone && !is_away(z, id) {
                goes(world, tick, z, portals, (id, which), now);
            }
        }
    }
    for which in shut {
        closes(world, tick, z, portals, which);
    }
    travels(world, tick, z, portals, now);
    for i in 0..4 {
        rises(world, tick, z, portals, i, now);
    }
}

fn goes(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    portals: &Portals,
    (id, which): (ClientId, (usize, bool)),
    now: i32,
) {
    let at = middle(portals, which).0;
    effect(world, tick, "maps/zombie_tomb/fx_tomb_teleport_3p", at);
    play(world, tick, "zmb_teleporter_tele_3d", 2046, at);
    play(world, tick, "zmb_teleporter_tele_2d", id.0 as i32, at);
    z.host.portals.travellers.push(Traveller {
        id,
        portal: which.0,
        back: which.1,
        until_ms: now + TRAVELS_MS,
    });
    diag::info!(
        Sim,
        "zombies: client {} goes through portal {}",
        id.0,
        which.0 + 1
    );
}

fn travels(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, portals: &Portals, now: i32) {
    let mut travellers = std::mem::take(&mut z.host.portals.travellers);
    let mut came = Vec::new();
    travellers.retain(|t| {
        let n = t.id.0 as usize;
        if now < t.until_ms {
            if let Some((room, yaw)) = portals.between.get(n % portals.between.len().max(1)) {
                let begins = t.until_ms - now > TRAVELS_MS - 100;
                robots::sends(world, t.id, *room, Some(*yaw).filter(|_| begins));
            }
            return true;
        }
        let portal = &portals.portals[t.portal];
        let to = if t.back { &portal.home } else { &portal.there };
        if let Some((at, yaw)) = to.get(n % to.len().max(1)) {
            let at = standing_room(world, *at).unwrap_or(*at);
            robots::sends(world, t.id, at, Some(*yaw));
        }
        if !t.back {
            came.push(t.portal);
        }
        false
    });
    z.host.portals.travellers = travellers;
    for portal in came {
        raises(world, tick, z, portals, portal, now);
    }
}

fn rises(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    portals: &Portals,
    i: usize,
    now: i32,
) {
    if let (Some(since), Some(piece)) = (z.host.portals.rooms[i], &portals.portals[i].plinth) {
        let t = now - since;
        if t <= MAKES_ROOM_MS + crate::MATCH_TICK_MS as i32 {
            let share = (t as f32 / MAKES_ROOM_MS as f32).clamp(0.0, 1.0);
            let up = PLINTH_GEM + (PLINTH_STAFF - PLINTH_GEM) * share;
            plinth(world, piece, up);
        }
        return;
    }
    let Some(since) = z.host.portals.rises[i] else {
        return;
    };
    let step = crate::MATCH_TICK_MS as i32;
    let t = now - since;
    let Some(piece) = &portals.portals[i].plinth else {
        return;
    };
    if t <= RISES_MS + step {
        let share = (t as f32 / RISES_MS as f32).clamp(0.0, 1.0);
        plinth(world, piece, PLINTH_LOW + (PLINTH_GEM - PLINTH_LOW) * share);
    }
    let lies = benches::is_away(z, GEMS[i]) && z.host.portals.gems[i].is_none();
    if t >= RISES_MS && lies {
        benches::release(world, z, GEMS[i], |home| home);
        play(world, tick, "zmb_chamber_plinth_stop", 2046, piece.origin);
        let at = [piece.origin[0], piece.origin[1], piece.origin[2] + 55.0];
        let glow = staffs::stands(world, GLOWS + i as u8, at, 0.0, now);
        z.host.portals.gems[i] = Some(glow);
        diag::info!(Sim, "zombies: {} is up", GEMS[i]);
    }
    if let Some(glow) = z.host.portals.gems[i]
        && benches::is_found(z, GEMS[i])
    {
        crate::creatures::take_away(world, glow);
    }
}

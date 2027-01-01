//! Mob of the Dead's other quests. Five skulls that only a ghost sees are
//! the tomahawk's to fetch, and buy a Blundergat. Behind a poster is a
//! spoon; dipped in the infirmary's tub and paid for with the dead, it
//! comes out a golden fork. With both, and three flights behind them, the
//! number tubes take the prisoners' own numbers, a tour tells how it ended,
//! and a last flight ends it again.

use super::*;
use crate::zombies_map::Reckoning;

/// The box the map's spoon counts as, to the ghosts' lightning.
pub(super) const SEEN: &str = "zap_spoon";
const SKULL_REACH: f32 = 100.0;
const SPOON_REACH: f32 = 200.0;
const POSTER_REACH: f32 = 90.0;
const BATH: &str = "cellblock_shower";
const BATH_KILLS: u8 = 50;
const TUB_MS: i32 = 5_000;
const FLIGHTS: u32 = 3;
const CODES: [[u8; 3]; 4] = [[3, 8, 6], [4, 8, 1], [1, 0, 1], [8, 7, 2]];
const COUNTS_MS: i32 = 100;
const SHOWS_MS: i32 = 2_000;
const TOUCH: f32 = 46.0;
/// What is heard at each stop of the tour, and for how long.
const TOUR: [&[(u8, i32)]; 6] = [
    &[(1, 11_100), (2, 12_100), (3, 7_400)],
    &[(4, 15_800)],
    &[(5, 7_500), (6, 9_000)],
    &[(7, 10_000)],
    &[(8, 13_000)],
    &[(9, 9_700), (10, 13_400)],
];
const PAUSE_MS: i32 = 500;
/// How many wardens wait at the end.
const WARDENS: u32 = 2;
/// Where the fork's own harm is not known.
const FORK_DAMAGE: i32 = 10_000;

/// How far someone is with the spoon.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spoon {
    /// In hand.
    Had,
    /// In the tub, and since when there is blood enough.
    Sunk,
    /// Stirred: to be had from then.
    Stirred(i32),
    Fork,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Off,
    /// The tubes run until each is struck; the next count.
    Runs([bool; 3], i32),
    /// The numbers still to dial, and until when one is being shown.
    Dials(Vec<[u8; 3]>, i32),
    /// The next stop, what of it is being heard, and until when.
    Tour(usize, usize, i32),
    /// The plane waits for a ghost.
    Waits,
    Flies,
    /// At the bridge since then.
    Fights(i32),
    Over,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ReckoningHost {
    /// Somebody was at the bridge.
    been: bool,
    hunted: bool,
    skulls: Vec<bool>,
    gun_there: bool,
    gun_had: bool,
    poster_down: bool,
    spoon_there: bool,
    spoons: Vec<(ClientId, Spoon)>,
    bath: u8,
    stage: Stage,
    spins: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReckonUse {
    Gun,
    Dip,
    Stir,
    Fork,
}

impl ReckonUse {
    pub(super) fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Gun => 28,
            Self::Dip => 29,
            Self::Stir => 30,
            Self::Fork => 31,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn show(world: &mut FrameWorld, piece: Option<&Piece>, here: bool) {
    if let Some(piece) = piece {
        let at = if here { piece.origin } else { sunk(piece) };
        place(world, piece, at, piece.angles);
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.reckoning else {
        return;
    };
    let hidden = quest
        .skulls
        .iter()
        .chain(&quest.gun)
        .chain(&quest.nook_sign)
        .chain(&quest.seen)
        .chain(&quest.spoon)
        .chain(&quest.fork)
        .chain(&quest.tour);
    for piece in hidden {
        show(world, Some(piece), false);
    }
    z.host.reckoning = ReckoningHost {
        skulls: vec![false; quest.skulls.len()],
        ..ReckoningHost::default()
    };
}

/// Whether the spoon behind the poster can be struck.
pub(super) fn is_bared(z: &Zombies) -> bool {
    z.host.reckoning.poster_down
}

/// The brush the dead walk through once the poster is down.
pub(super) fn nook(z: &Zombies) -> Option<u32> {
    let quest = z.map.second.reckoning.as_ref()?;
    let nook = quest.nook.as_ref()?;
    (z.host.reckoning.poster_down && nook.cmodel != 0).then_some(nook.cmodel)
}

pub(super) fn has_fork(z: &Zombies, id: ClientId) -> bool {
    z.host.reckoning.spoons.contains(&(id, Spoon::Fork))
}

/// How hard the fork hits.
pub(super) fn fork_damage(world: &FrameWorld) -> i32 {
    world
        .weapon_index_by_script_name("spork_zm_alcatraz")
        .and_then(|weapon| world.combat_facts_for(weapon))
        .map(|facts| facts.melee_damage)
        .filter(|damage| *damage > 1_000)
        .unwrap_or(FORK_DAMAGE)
}

/// A tomahawk of `by`'s passes `at`.
pub(super) fn axe_at(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    by: ClientId,
    at: [f32; 3],
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.reckoning else {
        return;
    };
    let near = |piece: &Piece, reach: f32| dist2(piece.origin, at) < reach * reach;
    if z.host.reckoning.hunted {
        for (i, skull) in quest.skulls.iter().enumerate() {
            if !z.host.reckoning.skulls[i] && near(skull, SKULL_REACH) {
                fetch(world, tick, z, quest, i);
            }
        }
    }
    if z.host.reckoning.been
        && !z.host.reckoning.poster_down
        && quest.poster.as_ref().is_some_and(|p| near(p, POSTER_REACH))
    {
        bare(world, tick, z, quest);
    }
    let without = !z.host.reckoning.spoons.iter().any(|s| s.0 == by);
    if z.host.reckoning.spoon_there
        && without
        && quest.spoon.as_ref().is_some_and(|p| near(p, SPOON_REACH))
    {
        z.host.reckoning.spoons.push((by, Spoon::Had));
        if z.host.reckoning.spoons.len() >= z.view.players.len() {
            show(world, quest.spoon.as_ref(), false);
        }
        play(
            world,
            tick,
            "vox_brutus_easter_egg_101_0",
            by.0 as i32,
            [0.0; 3],
        );
        diag::info!(Sim, "zombies: client {} has the spoon", by.0);
    }
}

fn fetch(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Reckoning, i: usize) {
    z.host.reckoning.skulls[i] = true;
    show(world, Some(&quest.skulls[i]), false);
    play(world, tick, "zmb_craftable_pickup", 2046, quest.skulls[i].origin);
    let had = z.host.reckoning.skulls.iter().filter(|s| **s).count();
    diag::info!(
        Sim,
        "zombies: {had} of {} skulls are fetched",
        quest.skulls.len()
    );
    if had == quest.skulls.len() {
        announce(world, tick, "zmb_easteregg_laugh");
        z.host.reckoning.gun_there = true;
        show(world, quest.gun.as_ref(), true);
    }
}

fn bare(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Reckoning) {
    z.host.reckoning.poster_down = true;
    show(world, quest.poster.as_ref(), false);
    show(world, quest.nook_sign.as_ref(), true);
    show(world, quest.seen.as_ref(), true);
    let at = quest.poster.as_ref().map_or([0.0; 3], |p| p.origin);
    play(world, tick, "zmb_squest_spoon_poster", 2046, at);
    diag::info!(Sim, "zombies: the poster is down");
}

/// The Acid Gat's darts burst in whoever stood at `at`.
pub(super) fn melts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3]) {
    let sunk = z.host.reckoning.spoons.iter().any(|s| s.1 == Spoon::Sunk);
    if !sunk || z.host.reckoning.bath >= BATH_KILLS {
        return;
    }
    let there = z
        .map
        .zone_at([at[0], at[1], at[2] + 20.0])
        .is_some_and(|zone| z.map.zones[zone].name == BATH);
    if there {
        z.host.reckoning.bath += 1;
        if z.host.reckoning.bath == BATH_KILLS {
            filled(world, tick, z);
        }
    }
}

fn filled(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    z.host.reckoning.bath = BATH_KILLS;
    let tub = z
        .map
        .second
        .reckoning
        .as_ref()
        .map_or([0.0; 3], |q| q.tub);
    play(world, tick, "zmb_easteregg_laugh", 2046, tub);
    diag::info!(Sim, "zombies: the tub is full");
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], ReckonUse)> {
    let mut out = Vec::new();
    let Some(quest) = &z.map.second.reckoning else {
        return out;
    };
    let host = &z.host.reckoning;
    if z.player(id).is_none_or(|p| p.spirit > 0) {
        return out;
    }
    if host.gun_there && !host.gun_had {
        out.push((quest.gun_take, ReckonUse::Gun));
    }
    let now = z.host.now_ms;
    let own = host.spoons.iter().find(|s| s.0 == id).map(|s| s.1);
    let what = match own {
        Some(Spoon::Had) => Some(ReckonUse::Dip),
        Some(Spoon::Sunk) if host.bath >= BATH_KILLS => Some(ReckonUse::Stir),
        Some(Spoon::Stirred(from)) if now >= from => Some(ReckonUse::Fork),
        _ => None,
    };
    out.extend(what.map(|what| (quest.tub, what)));
    out
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: ReckonUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.reckoning else {
        return;
    };
    if what == ReckonUse::Gun {
        take_gun(world, tick, z, quest, id);
        return;
    }
    let (to, sound) = match what {
        ReckonUse::Dip => (Spoon::Sunk, "zmb_squest_spoon_in"),
        ReckonUse::Stir => (Spoon::Stirred(now + TUB_MS), "zmb_squest_spork_out"),
        _ => (Spoon::Fork, "zmb_easteregg_laugh"),
    };
    if let Some(own) = z.host.reckoning.spoons.iter_mut().find(|s| s.0 == id) {
        own.1 = to;
    }
    show(
        world,
        quest.fork.as_ref(),
        matches!(what, ReckonUse::Stir),
    );
    play(world, tick, sound, 2046, quest.tub);
    diag::info!(Sim, "zombies: client {}'s spoon is {to:?}", id.0);
}

fn take_gun(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Reckoning,
    id: ClientId,
) {
    // Whoever plays alone and has one gets its better kind.
    let has = world.player(id).is_some_and(|ps| {
        ps.weapons
            .iter()
            .any(|w| *w > 0 && world.weapon_script_name(*w as u32).starts_with("blundergat"))
    });
    let name = if has && z.view.players.len() <= 1 {
        "blundersplat_zm"
    } else {
        "blundergat_zm"
    };
    let Some(weapon) = first_of(world, &[name]) else {
        diag::info!(Sim, "zombies: {name} is not loaded");
        return;
    };
    z.host.reckoning.gun_had = true;
    show(world, quest.gun.as_ref(), false);
    hand_gun(world, tick, id, weapon, z.room(id));
    play(
        world,
        tick,
        "vox_brutus_easter_egg_872_0",
        id.0 as i32,
        [0.0; 3],
    );
}

/// A ghost strikes tube `i`; whether that is this quest's business.
pub(super) fn tube(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    i: usize,
    now: i32,
) -> bool {
    match &mut z.host.reckoning.stage {
        Stage::Runs(still, _) => still[i] = true,
        Stage::Dials(left, until) => {
            if now < *until {
                return true;
            }
            let mut left = std::mem::take(left);
            let shown = escape::turn(world, tick, z, i, None);
            let mut until = 0;
            if left.contains(&shown) {
                left.retain(|code| *code != shown);
                until = now + SHOWS_MS;
                let at = tubes_at(z);
                play(world, tick, "zmb_quest_nixie_success", 2046, at);
                diag::info!(
                    Sim,
                    "zombies: {shown:?} is dialed, {} to go",
                    left.len()
                );
            }
            z.host.reckoning.stage = Stage::Dials(left, until);
        }
        _ => return false,
    }
    true
}

fn tubes_at(z: &Zombies) -> [f32; 3] {
    let quest = z.map.second.reckoning.as_ref();
    quest
        .and_then(|q| q.tour.first())
        .map_or([0.0; 3], |p| p.origin)
}

/// The plane waits for a ghost to leave in it.
pub(super) fn boards(z: &Zombies) -> bool {
    z.host.reckoning.stage == Stage::Waits
}

pub(super) fn departs(z: &mut Zombies) {
    z.host.reckoning.stage = Stage::Flies;
}

/// They are at the bridge; how many wardens are, if it is the last time.
pub(super) fn lands(z: &mut Zombies, now: i32) -> Option<u32> {
    (z.host.reckoning.stage == Stage::Flies).then(|| {
        z.host.reckoning.stage = Stage::Fights(now);
        WARDENS
    })
}

/// Whether there is no way back from the bridge.
pub(super) fn is_last(z: &Zombies) -> bool {
    matches!(
        z.host.reckoning.stage,
        Stage::Flies | Stage::Fights(_) | Stage::Over
    )
}

/// Everybody fell there.
pub(super) fn lost(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) -> bool {
    if !matches!(z.host.reckoning.stage, Stage::Fights(_)) {
        return false;
    }
    z.host.reckoning.stage = Stage::Over;
    z.view.ending = 2;
    announce(world, tick, "zmb_quest_final_white_bad");
    announce(world, tick, "mus_zombie_game_over_final_bad");
    true
}

fn finale(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, quest: &Reckoning, now: i32) {
    let mut stage = std::mem::take(&mut z.host.reckoning.stage);
    match &mut stage {
        Stage::Off => {
            let host = &z.host.reckoning;
            if host.gun_had && !host.spoons.is_empty() && escape::flights(z) >= FLIGHTS {
                stage = Stage::Runs([false; 3], now);
                diag::info!(Sim, "zombies: the tubes run");
            }
        }
        Stage::Runs([true, true, true], _) => {
            for i in 0..3 {
                escape::turn(world, tick, z, i, Some(0));
            }
            stage = Stage::Dials(CODES.to_vec(), 0);
            diag::info!(Sim, "zombies: the tubes can be dialed");
        }
        Stage::Runs(still, next) => {
            if now >= *next {
                *next = now + COUNTS_MS;
                for (i, _) in still.iter().enumerate().filter(|(_, still)| !**still) {
                    let digit = world.combat_rng_mut().next_index(10) as u8;
                    escape::turn(world, tick, z, i, Some(digit));
                }
            }
        }
        Stage::Dials(left, until) => {
            if *until > 0 && now >= *until {
                *until = 0;
                for i in 0..3 {
                    escape::turn(world, tick, z, i, Some(0));
                }
                if left.is_empty() {
                    play(world, tick, "vox_brutus_nixie_right_0", 2046, tubes_at(z));
                    stage = Stage::Tour(0, 0, now + 6_600);
                }
            }
        }
        Stage::Tour(stop, heard, until) => {
            if let Some(after) = tour(world, tick, z, quest, (stop, heard, until), now) {
                stage = after;
            }
        }
        Stage::Fights(since) => {
            if now - *since > 8_000 && escape::calm(z) && brutus::are_gone(z) {
                stage = Stage::Over;
                z.view.ending = 1;
                z.view.phase = ZombiesPhase::Over;
                z.host.phase_until_ms = now + GAME_OVER_MS;
                announce(world, tick, "zmb_quest_final_white_good");
                announce(world, tick, "mus_zombie_game_over_final_good");
                diag::info!(Sim, "zombies: the cycle is broken");
            }
        }
        Stage::Waits | Stage::Flies | Stage::Over => {}
    }
    z.host.reckoning.stage = stage;
}

fn tour(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    quest: &Reckoning,
    (stop, heard, until): (&mut usize, &mut usize, &mut i32),
    now: i32,
) -> Option<Stage> {
    let Some(shown) = quest.tour.get(*stop) else {
        let at = escape::board_at(z);
        play(world, tick, "zmb_easteregg_laugh", 2046, at);
        diag::info!(Sim, "zombies: the plane waits for a ghost");
        return Some(Stage::Waits);
    };
    if now < *until {
        return None;
    }
    if *heard == 0 && *stop > 0 {
        // It hangs there until someone comes for it.
        z.host.reckoning.spins = (z.host.reckoning.spins + 6.0) % 360.0;
        let yaw = shown.angles[1] + z.host.reckoning.spins;
        place(world, shown, shown.origin, [0.0, yaw, 0.0]);
        let touched = world.players_on_foot().iter().any(|(_, at)| {
            flat(*at, shown.origin) < TOUCH && (-20.0..90.0).contains(&(shown.origin[2] - at[2]))
        });
        if !touched {
            return None;
        }
    }
    show(world, Some(shown), false);
    if let Some((line, lasts)) = TOUR[*stop].get(*heard) {
        announce_as(world, tick, &format!("vox_guar_tour_vo_{line}_0"));
        *until = now + lasts + PAUSE_MS;
        *heard += 1;
        diag::info!(Sim, "zombies: the tour's line {line}");
    } else {
        (*stop, *heard) = (*stop + 1, 0);
    }
    None
}

fn announce_as(world: &mut FrameWorld, tick: Tick, line: &str) {
    for (id, at) in world.players_on_foot() {
        play(world, tick, line, id.0 as i32, at);
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.reckoning else {
        return;
    };
    z.host.reckoning.been |= escape::at_bridge(world);
    if !z.host.reckoning.hunted && wolves::is_held(z) {
        z.host.reckoning.hunted = true;
        for skull in &quest.skulls {
            show(world, Some(skull), true);
        }
        diag::info!(Sim, "zombies: {} skulls are out there", quest.skulls.len());
    }
    if !z.host.reckoning.spoon_there && afterlife::is_lit(z, SEEN) {
        z.host.reckoning.spoon_there = true;
        show(world, quest.seen.as_ref(), false);
        show(world, quest.spoon.as_ref(), true);
        let at = quest.seen.as_ref().map_or([0.0; 3], |p| p.origin);
        play(world, tick, "zmb_easteregg_laugh", 2046, at);
        diag::info!(Sim, "zombies: the spoon is elsewhere");
    }
    finale(world, tick, z, quest, now);
}

/// Testing: whatever this waits for next is done.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(quest) = &map.second.reckoning else {
        return;
    };
    let host = &mut z.host.reckoning;
    if let Some(i) = host.skulls.iter().position(|s| !s) {
        host.hunted = true;
        fetch(world, tick, z, quest, i);
    } else if !host.gun_had {
        take_gun(world, tick, z, quest, id);
    } else if !host.poster_down {
        bare(world, tick, z, quest);
    } else if !host.spoons.iter().any(|s| s.0 == id) {
        host.spoon_there = true;
        show(world, quest.seen.as_ref(), false);
        show(world, quest.spoon.as_ref(), true);
        if let Some(spoon) = &quest.spoon {
            axe_at(world, tick, z, id, spoon.origin);
        }
    } else if host.spoons.iter().any(|s| s.1 == Spoon::Sunk) && host.bath < BATH_KILLS {
        filled(world, tick, z);
    } else {
        match &mut host.stage {
            Stage::Off => host.stage = Stage::Runs([false; 3], now),
            Stage::Runs(still, _) => *still = [true; 3],
            Stage::Dials(left, until) => {
                left.pop();
                *until = now;
            }
            Stage::Tour(stop, heard, until) => (*stop, *heard, *until) = (*stop + 1, 0, now),
            Stage::Fights(since) => {
                *since = now - 60_000;
                crate::creatures::take_all_where(world, |at| at[2] < -5_000.0);
            }
            _ => {}
        }
    }
}

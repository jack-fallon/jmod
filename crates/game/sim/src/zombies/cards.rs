//! What goes on from one map to the next: the navigation cards, which side
//! each of the three great quests was done for, and what comes of it once all
//! three are one side's. Buried's machine shows it, and ends it.
//!
//! It is kept in `navcards.txt`, by whoever hosts.

use super::plan::{Cards, Gives};
use super::*;

/// What a side is in the record, and none yet.
const NOBODY: u8 = 0;
pub(super) const RICHTOFEN: u8 = 1;
pub(super) const MAXIS: u8 = 2;

const CARD_REACH: f32 = 84.0;
const SLOT_REACH: f32 = 72.0;
/// The machine opens for who comes this near.
const MACHINE_REACH: f32 = 128.0;
const BUTTON: [f32; 3] = [0.6, -15.7, 17.9];
/// The machine's lights: three to a player, and the three over them.
const COLUMNS: [f32; 3] = [-13.5, 0.6, 14.7];
const ROWS: [f32; 4] = [29.2, 21.2, 13.2, 5.2];
const LIGHT_OUT: f32 = -23.4;
const BULB: [f32; 2] = [-11.9, 42.9];

/// What `zombie_glow` draws for them: blue, orange, yellow.
const LIGHTS: u8 = 160;
const YELLOW: u8 = 163;

pub(super) const OPEN_CUE: &str = "endgame_open";

/// In `CARRIED_PICTURES`, counted from 1.
const PICTURES: u8 = 11;

const TALK_MS: i32 = 7_000;
/// The ground shakes this long before anybody speaks.
const QUAKE_MS: i32 = 14_000;
/// The one Richtofen is in comes again after this long, and pays.
const AGAIN_MS: i32 = 30_000;
const PAYS: i32 = 500;

const RICHTOFENS: [&str; 8] = [
    "vox_zmba_end_game_richtofen_wins_0",
    "vox_maxi_end_game_richtofen_wins_1",
    "vox_zmba_end_game_richtofen_wins_2",
    "vox_maxi_end_game_richtofen_wins_3",
    "vox_zmba_end_game_richtofen_wins_4",
    "vox_zmba_end_game_richtofen_wins_5",
    "vox_maxi_end_game_richtofen_wins_6",
    "vox_zmba_end_game_richtofen_wins_7",
];
const MAXISES: [&str; 7] = [
    "vox_maxi_end_game_maxis_wins_0",
    "vox_zmba_end_game_maxis_wins_1",
    "vox_maxi_end_game_maxis_wins_2",
    "vox_zmba_end_game_maxis_wins_3",
    "vox_maxi_end_game_maxis_wins_4",
    "vox_zmba_end_game_maxis_wins_5",
    "vox_maxi_end_game_maxis_wins_6",
];

/// What is remembered, by map: TranZit, Die Rise, Buried.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Kept {
    /// The one card they have with them.
    held: Option<usize>,
    /// Whose table had its card, and whose stands built.
    used: [bool; 3],
    tables: [bool; 3],
    sides: [u8; 3],
}

impl Kept {
    fn read(text: &str) -> Self {
        let mut kept = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let mut all = value
                .split(',')
                .map(|n| n.trim().parse::<u8>().unwrap_or(0));
            let mut three = || [0; 3].map(|_: i32| all.next().unwrap_or(0));
            match key.trim() {
                "held" => kept.held = usize::from(three()[0]).checked_sub(1).filter(|w| *w < 3),
                "used" => kept.used = three().map(|n| n != 0),
                "tables" => kept.tables = three().map(|n| n != 0),
                "sides" => kept.sides = three().map(|n| if n > MAXIS { NOBODY } else { n }),
                _ => {}
            }
        }
        kept
    }

    fn text(&self) -> String {
        let three = |n: [u8; 3]| format!("{},{},{}", n[0], n[1], n[2]);
        format!(
            "held={}\nused={}\ntables={}\nsides={}\n",
            self.held.map_or(0, |w| w + 1),
            three(self.used.map(u8::from)),
            three(self.tables.map(u8::from)),
            three(self.sides),
        )
    }

    /// Whose all three are, each with its card.
    fn winner(&self) -> Option<u8> {
        let side = self.sides[0];
        (side != NOBODY && self.sides == [side; 3] && self.used == [true; 3]).then_some(side)
    }
}

/// Beside the settings, so that a test with its own leaves the player's be.
fn path() -> std::path::PathBuf {
    const NAME: &str = "navcards.txt";
    match std::env::var_os("JMOD_SETTINGS_PATH") {
        Some(settings) => std::path::PathBuf::from(settings).with_file_name(NAME),
        None => diag::home::profile().join(NAME),
    }
}

fn save(kept: &Kept) {
    let path = path();
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    if let Err(error) = made.and_then(|()| std::fs::write(&path, kept.text())) {
        diag::info!(Sim, "zombies: could not keep {}: {error}", path.display());
    }
}

/// Which map's card belongs in the table of map `which`.
const fn fits(which: usize) -> usize {
    (which + 2) % 3
}

#[derive(Clone, Debug, Default)]
pub(super) struct CardsHost {
    kept: Kept,
    /// Which map's card lies where this map's own did.
    lies: Option<usize>,
    /// The sides this match has done its quest for.
    done: [bool; 2],
    lights: Vec<u32>,
    shown: Option<(Kept, usize)>,
    /// Whose ending goes on, and since when.
    ending: Option<(u8, i32)>,
    lines: std::collections::VecDeque<&'static str>,
    talks_ms: i32,
    quakes_ms: i32,
    /// The one Richtofen is in, and when the next may be.
    possessed_ms: i32,
    drops: Vec<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardUse {
    Takes,
    Swipes,
    Button,
}

impl CardUse {
    pub(super) const fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Takes => 95,
            Self::Swipes => 96,
            Self::Button => 97,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

fn plan_of(z: &Zombies) -> Option<(Arc<plan::ZombieMap>, Cards)> {
    let cards = z.map.second.cards.clone()?;
    Some((Arc::clone(&z.map), cards))
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    z.host.cards = CardsHost::default();
    let Some((_, cards)) = plan_of(z) else {
        return;
    };
    let kept = Kept::read(&std::fs::read_to_string(path()).unwrap_or_default());
    if kept.tables[cards.which] {
        benches::stands_already(world, z, Gives::Table);
    }
    let lies = (kept.held != Some(cards.which)).then_some(cards.which);
    show_card(world, &cards, lies.is_some());
    diag::info!(
        Sim,
        "zombies: navigation cards, map {}: {kept:?}",
        cards.which
    );
    (z.host.cards.kept, z.host.cards.lies) = (kept, lies);
}

fn show_card(world: &mut FrameWorld, cards: &Cards, there: bool) {
    let card = &cards.card;
    let to = if there { card.origin } else { sunk(card) };
    place(world, card, to, card.angles);
}

/// The machine is of no use while Buried's quest is under way.
fn machine_runs(z: &Zombies) -> bool {
    !mined::is_under_way(z) && z.host.cards.ending.is_none()
}

pub(super) fn offers(z: &Zombies) -> Vec<([f32; 3], f32, CardUse)> {
    let mut all = Vec::new();
    let Some(cards) = &z.map.second.cards else {
        return all;
    };
    let host = &z.host.cards;
    if host.lies.is_some() {
        all.push((cards.card.origin, CARD_REACH, CardUse::Takes));
    }
    if host.kept.held.is_some() && !host.kept.used[cards.which] && benches::stands(z, Gives::Table)
    {
        all.push((cards.slot, SLOT_REACH, CardUse::Swipes));
    }
    if let Some(at) = cards.machine
        && floors::is_given(&z.view, OPEN_CUE)
    {
        all.push((lifts::plus(at, BUTTON), CARD_REACH, CardUse::Button));
    }
    all
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: CardUse,
    now: i32,
) {
    let Some((_, cards)) = plan_of(z) else {
        return;
    };
    let at = world.player(id).map_or(cards.slot, |ps| ps.origin);
    match what {
        CardUse::Takes => {
            // Whoever has another leaves it there.
            let host = &mut z.host.cards;
            std::mem::swap(&mut host.lies, &mut host.kept.held);
            let left = host.lies.is_some();
            save(&host.kept);
            show_card(world, &cards, left);
            play(world, tick, "zmb_buildable_piece_add", 2046, at);
        }
        CardUse::Swipes => {
            let kept = &mut z.host.cards.kept;
            let right = kept.held == Some(fits(cards.which));
            if right {
                kept.held = None;
                kept.used[cards.which] = true;
                save(kept);
            }
            diag::info!(Sim, "zombies: a card is swiped, it fits: {right}");
            let sound = if right {
                "zmb_sq_navcard_success"
            } else {
                "zmb_sq_navcard_fail"
            };
            play(world, tick, sound, 2046, at);
        }
        CardUse::Button => {
            let Some(side) = z.host.cards.kept.winner().filter(|_| machine_runs(z)) else {
                return;
            };
            play(world, tick, "zmb_endgame_mach_button", 2046, at);
            floors::set_cue(z, OPEN_CUE, false);
            let kept = &mut z.host.cards.kept;
            (kept.used, kept.sides) = ([false; 3], [NOBODY; 3]);
            save(kept);
            begins(world, tick, z, side, now);
        }
    }
}

/// The quest of this map is done for that side.
fn is_done(z: &mut Zombies, which: usize, side: u8) {
    let host = &mut z.host.cards;
    let noted = &mut host.done[usize::from(side - 1)];
    if *noted {
        return;
    }
    *noted = true;
    host.kept.sides[which] = side;
    save(&host.kept);
    diag::info!(Sim, "zombies: map {which} was done for side {side}");
}

fn begins(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, side: u8, now: i32) {
    diag::info!(
        Sim,
        "zombies: all three were side {side}'s, and so is the end"
    );
    let (shakes, song) = if side == MAXIS {
        ("zmb_sq_endgame_earthquake_max", "mus_samanthas_desire")
    } else {
        ("zmb_sq_endgame_earthquake_rich", "mus_richtofens_delight")
    };
    announce(world, tick, shakes);
    announce(world, tick, song);
    let host = &mut z.host.cards;
    host.ending = Some((side, now));
    host.talks_ms = now + QUAKE_MS;
    host.quakes_ms = now + QUAKE_MS;
    host.possessed_ms = now;
    if side == MAXIS {
        host.lines.extend(MAXISES);
        // Their eyes are hers again, but for his own.
        z.view.blue_eyes = false;
    } else {
        host.lines.extend(RICHTOFENS);
    }
}

/// How many guns Mule Kick is good for.
pub(super) fn most_guns(z: &Zombies) -> usize {
    match z.host.cards.ending {
        Some((RICHTOFEN, _)) => 4,
        _ => 3,
    }
}

/// Whether the boxes are on sale for good.
pub(super) fn sells_forever(z: &Zombies) -> bool {
    most_guns(z) > 3
}

/// Somebody killed one of the dead.
pub(super) fn fell(z: &mut Zombies, attacker: ClientId, victim: &Creature) {
    if z.view.possessed == 0 || z.view.possessed != victim.id {
        return;
    }
    z.view.possessed = 0;
    z.host.cards.possessed_ms = z.host.now_ms + AGAIN_MS;
    z.host.cards.drops.push(victim.origin);
    if let Some(player) = z.player_mut(attacker) {
        player.points += PAYS;
    }
    diag::info!(Sim, "zombies: the one Richtofen was in fell");
}

fn goes_on(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, side: u8, now: i32) {
    if now >= z.host.cards.talks_ms
        && let Some(line) = z.host.cards.lines.pop_front()
    {
        announce(world, tick, line);
        z.host.cards.talks_ms = now + TALK_MS;
    }
    for at in std::mem::take(&mut z.host.cards.drops) {
        let pick = world.combat_rng_mut().next_index(PowerUp::COMMON.len());
        let kind = PowerUp::COMMON[pick];
        drop_power_up(world, tick, kind, at);
    }
    if side == RICHTOFEN {
        if z.view.fire_sale_until_ms != i32::MAX {
            z.view.fire_sale_until_ms = i32::MAX;
            show_chests(world, z);
        }
        let kick = ZombiePerk::MuleKick;
        let all = z.view.players.iter().filter(|p| !p.down);
        let lack: Vec<ClientId> = all
            .filter(|p| p.perks & kick.bit() == 0)
            .map(|p| p.id)
            .collect();
        for id in lack {
            if world
                .client_meta(id)
                .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
                && let Some(player) = z.player_mut(id)
            {
                player.perks |= kick.bit();
                wear_perks(world, z, id, false);
            }
        }
        return;
    }
    if now >= z.host.cards.quakes_ms {
        announce(world, tick, "zmb_sq_endgame_earthquake_max");
        let more = world.combat_rng_mut().next_index(14_000) as i32;
        z.host.cards.quakes_ms = now + 13_000 + more;
    }
    let id = z.view.possessed;
    let mut all = world.creatures.list.iter();
    if id != 0 && !all.any(|c| c.view.id == id && c.alive()) {
        // Nobody had anything of it.
        z.view.possessed = 0;
        z.host.cards.possessed_ms = now + AGAIN_MS;
    } else if id == 0 && now >= z.host.cards.possessed_ms {
        let mut dead = world.creatures.list.iter();
        let next = dead.find(|c| {
            c.alive()
                && c.view.kind == CreatureKind::Zombie
                && !matches!(c.view.anim, CreatureAnim::Rise | CreatureAnim::Death)
        });
        if let Some((id, at)) = next.map(|c| (c.view.id, c.view.origin)) {
            z.view.possessed = id;
            const WORDS: [&str; 2] = [
                "vox_zmba_zombie_possession_1_0",
                "vox_zmba_zombie_possession_3_0",
            ];
            let pick = world.combat_rng_mut().next_index(WORDS.len());
            play(world, tick, WORDS[pick], 2046, at);
            diag::info!(Sim, "zombies: Richtofen is in {id}");
        }
    }
}

/// Lights the machine as the record stands.
fn lights(world: &mut FrameWorld, z: &mut Zombies, at: [f32; 3], now: i32) {
    let many = if machine_runs(z) {
        z.view.players.len().min(ROWS.len())
    } else {
        0
    };
    let wanted = (z.host.cards.kept.clone(), many);
    if z.host.cards.shown.as_ref() == Some(&wanted) {
        return;
    }
    for light in std::mem::take(&mut z.host.cards.lights) {
        crate::creatures::take_away(world, light);
    }
    let mut lit = Vec::new();
    for (i, x) in COLUMNS.into_iter().enumerate().filter(|_| many > 0) {
        let side = wanted.0.sides[i];
        for up in ROWS.iter().take(many).filter(|_| side != NOBODY) {
            let to = lifts::plus(at, [x, LIGHT_OUT, *up]);
            lit.push(staffs::stands(world, LIGHTS + side, to, 0.0, now));
        }
        if wanted.0.used[i] {
            let to = lifts::plus(at, [x, BULB[0], BULB[1]]);
            lit.push(staffs::stands(world, YELLOW, to, 0.0, now));
        }
    }
    (z.host.cards.lights, z.host.cards.shown) = (lit, Some(wanted));
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let Some((_, cards)) = plan_of(z) else {
        return;
    };
    let which = cards.which;
    if !z.host.cards.kept.tables[which] && benches::stands(z, Gives::Table) {
        z.host.cards.kept.tables[which] = true;
        save(&z.host.cards.kept);
    }
    let done = spire::done_for(z)
        .into_iter()
        .chain(heights::done_for(z))
        .chain(mined::done_for(z))
        .collect::<Vec<_>>();
    for side in done {
        is_done(z, which, side);
    }
    let shows = z.host.cards.kept.held.map_or(0, |w| PICTURES + w as u8);
    for player in &mut z.view.players {
        if player.carries == 0 || player.carries >= PICTURES {
            player.carries = shows;
        }
    }
    if let Some(at) = cards.machine {
        lights(world, z, at, now);
        let ready = machine_runs(z) && z.host.cards.kept.winner().is_some();
        let open = floors::is_given(&z.view, OPEN_CUE);
        let near = || {
            let mut all = world.players_on_foot().into_iter();
            all.any(|(_, feet)| dist2(feet, at) < MACHINE_REACH * MACHINE_REACH)
        };
        if open != ready && (!ready || near()) {
            floors::set_cue(z, OPEN_CUE, ready);
            play(world, tick, "zmb_endgame_mach_open", 2046, at);
        }
    }
    if let Some((side, _)) = z.host.cards.ending {
        goes_on(world, tick, z, side, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_comes_back_as_it_went() {
        let kept = Kept {
            held: Some(2),
            used: [true, false, true],
            tables: [false, true, true],
            sides: [RICHTOFEN, MAXIS, NOBODY],
        };
        assert_eq!(Kept::read(&kept.text()), kept);
        assert_eq!(
            Kept::read("held=9\nsides=7,1\nwhat"),
            Kept {
                sides: [NOBODY, RICHTOFEN, NOBODY],
                ..Kept::default()
            }
        );
    }

    #[test]
    fn only_all_three_for_one_side_are_enough() {
        let mut kept = Kept {
            used: [true; 3],
            sides: [MAXIS; 3],
            ..Kept::default()
        };
        assert_eq!(kept.winner(), Some(MAXIS));
        kept.sides[1] = RICHTOFEN;
        assert_eq!(kept.winner(), None);
        kept.sides[1] = MAXIS;
        kept.used[2] = false;
        assert_eq!(kept.winner(), None);
        assert_eq!(Kept::default().winner(), None);
    }

    #[test]
    fn each_table_takes_the_card_of_the_map_before() {
        // TranZit's takes Buried's, Die Rise's TranZit's, Buried's Die Rise's.
        assert_eq!([0, 1, 2].map(fits), [2, 0, 1]);
    }
}

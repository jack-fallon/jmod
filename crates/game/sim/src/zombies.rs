//! Round-based Zombies: rounds, windows, doors, points, perks, the mystery
//! box, power-ups, going down and getting up. The host runs it on the map's
//! own plan (`zombies_map`); everyone else reads its `ZombiesView`.

mod gateways;
mod drone;
pub(crate) mod gear;
mod astronaut;
mod bombs;
mod coast;
mod director;
mod lander;
mod lifts;
mod diggers;
mod hacker;
mod lighthouse;
mod sundial;
mod thief;
mod countdown;
pub(crate) mod decks;
mod minecart;
mod monkeys;
mod outpost;
pub(crate) mod secrets;
mod shrine;
mod hazards;
mod special;
mod staffs;
mod strays;
mod floors;
mod generators;
mod weather;
mod wolves;
pub use floors::PROP_CUES;
pub use generators::{CRUSADER, GeneratorView};
pub use wolves::stage as wolf_stage;
pub(crate) mod afterlife;
pub(crate) mod leapers;
pub(crate) mod avogadro;
pub(crate) mod bus;
pub(crate) mod giant;
pub(crate) mod screechers;
pub(crate) mod haunt;
pub(crate) mod panzer;
pub(crate) mod soda;
mod tank;
mod jail_traps;
pub(crate) mod shields;
mod benches;
pub(crate) mod darts;
mod brutus;
mod cabs;
mod cards;
mod chalk;
mod escape;
mod reckoning;
mod ascent;
pub(crate) mod hedges;
mod heights;
mod mined;
mod spire;
mod jet;
mod beacons;
mod boxes;
mod portals;
mod relics;
mod trials;
mod robots;
pub use benches::{part_pictures, step as bench_step};
mod turned;
mod vacuum;
pub(crate) mod wonders;

pub use lander::LanderView;
pub use decks::DeckView;
pub use lifts::LiftView;

use std::sync::Arc;

use playerstate_iw4::buttons;

use crate::creatures::{Creature, CreatureAnim, CreatureBody, CreatureKind, CreatureNav, NO_OWNER};
use crate::frame::FrameWorld;
use crate::match_state::ClientLifecycle;
use crate::world::{ClientId, Tick};
use crate::zombies_map::{self as plan, Motion, Piece, TrapKind, ZombieMap, ZombiePerk};
use crate::{MatchPhase, ScriptModelId};

/// Zombies out at once.
const AT_ONCE: usize = 24;
/// From the end of a round to the start of the next.
const BREAK_MS: i32 = 9_000;
const FIRST_BREAK_MS: i32 = 6_000;
const GAME_OVER_MS: i32 = 9_000;
const PLAYER_HEALTH: i32 = 100;
const DOG_DAMAGE: i32 = 40;
/// How long a downed player waits for help, and how long Quick Revive takes
/// to bring a lone player back.
const BLEED_OUT_MS: i32 = 45_000;
const REVIVE_MS: i32 = 3_000;
/// Black Ops' knife.
const KNIFE_DAMAGE: i32 = 150;
const BOWIE_DAMAGE: i32 = 1_000;
const BOWIE_COST: i32 = 3_000;
/// Black Ops 2's Galvaknuckles.
const TAZER_DAMAGE: i32 = 5_000;
const TAZER_COST: i32 = 6_000;

pub(crate) fn knife_damage(world: &FrameWorld, id: ClientId) -> i32 {
    let bowie = world.zombies.as_ref().is_some_and(|z| z.host.players.iter().any(|p| p.id == id && p.bowie));
    let tazer = world.zombies.as_ref().is_some_and(|z| z.host.players.iter().any(|p| p.id == id && p.tazer));
    let fork = world.zombies.as_ref().is_some_and(|z| reckoning::has_fork(z, id));
    if fork {
        reckoning::fork_damage(world)
    } else if tazer {
        TAZER_DAMAGE
    } else if bowie {
        BOWIE_DAMAGE
    } else {
        KNIFE_DAMAGE
    }
}

/// The Bowie knife's own swing is heard over the plain one.
pub(crate) fn bowie_swing(world: &mut FrameWorld, tick: Tick, id: ClientId) {
    if let Some(z) = world.zombies.as_mut() {
        boxes::swings(z, id);
    }
    if world.creatures.black_ops
        && knife_damage(world, id) == BOWIE_DAMAGE
        && let Some(at) = world.player(id).map(|ps| ps.origin)
    {
        play(world, tick, "zmb_bowie_swing", 2046, at);
    }
}

const TAZER: &str = "tazer_knuckles_zm";
const PACK_COST: i32 = 5_000;
const BOARD_POINTS: i32 = 10;
const BOARD_MS: i32 = 900;
const TEAR_MS: i32 = 1_500;
/// How long a torn board of the second game is seen after.
const TORN_MS: i32 = 1_200;
const RISE_MS: i32 = 2_600;
const DROP_MS: i32 = 26_500;
const EFFECT_MS: i32 = 30_000;
const DROPS_A_ROUND: u8 = 4;
const BOX_ROLL_MS: i32 = 4_000;
const BOX_OFFER_MS: i32 = 12_000;
/// Box uses before it may move on.
const BOX_STAYS: u8 = 4;
/// How near a use trigger's middle one must stand.
const USE_REACH: f32 = 84.0;
/// Holding reload this long uses what is in front, as on a controller.
const RELOAD_HOLD_MS: i32 = 350;
/// The eyes of one lying down, and how near a machine they must be.
const PRONE_HEIGHT: i32 = 11;
const TIP_REACH: f32 = 56.0;
/// Where a piece goes that is out of the game.
const AWAY: f32 = -20_000.0;

/// Player, monster and shot clip: what stops a zombie that has no path.
pub(crate) const WALK_SOLID: u32 = gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK | 0x0003_0000;

const PISTOLS: [&str; 5] = ["m1911_zm", "colt45_mp", "m1911_mp", "usp_mp", "beretta_mp"];
const FRAGS: [&str; 3] = ["stielhandgranate", "frag_grenade_zm", "frag_grenade_mp"];

/// What the box can hand out, those this match has.
const BOX_GUNS: [&str; 30] = [
    "ray_gun_zm",
    "tesla_gun_zm",
    "ak104_zm",
    "fal_zm",
    "famas_zm",
    "aug_eotech_zm",
    "scar_h_eotech_zm",
    "tavor_zm",
    "m4a1tech_zm",
    "m16_zm",
    "l86_zm",
    "spas12_zm",
    "striker_zm",
    "model1887_zm",
    "ranger_zm",
    "cheytac_zm",
    "wa2000_zm",
    "sniper_explosive_zm",
    "coltanaconda_zm",
    "glockdw_zm",
    "p90_zm",
    "ump45_zm",
    "mp5k_zm",
    "uzi_zm",
    "tmp_zm",
    "pp2000_zm",
    "m79_zm",
    "at4_zm",
    "crossbow_explosive_zm",
    "knife_ballistic_zm",
];

/// The same of every Black Ops map. What a wall sells is not among it.
const BO1_BOX_GUNS: [&str; 22] = [
    "ray_gun_zm",
    "zombie_cymbal_monkey",
    "crossbow_explosive_zm",
    "knife_ballistic_zm",
    "python_zm",
    "cz75_zm",
    "cz75dw_zm",
    "g11_lps_zm",
    "famas_zm",
    "spectre_zm",
    "spas_zm",
    "hs10_zm",
    "aug_acog_zm",
    "galil_zm",
    "commando_zm",
    "fnfal_zm",
    "dragunov_zm",
    "l96a1_zm",
    "rpk_zm",
    "hk21_zm",
    "m72_law_zm",
    "china_lake_zm",
];

/// What Black Ops 2's boxes share.
const BO2_BOX_GUNS: [&str; 17] = [
    "ray_gun_zm",
    "raygun_mark2_zm",
    "cymbal_monkey_zm",
    "judge_zm",
    "kard_zm",
    "fiveseven_zm",
    "fivesevendw_zm",
    "saiga12_zm",
    "srm1216_zm",
    "tar21_zm",
    "galil_zm",
    "fnfal_zm",
    "dsr50_zm",
    "barretm82_zm",
    "hamr_zm",
    "usrpg_zm",
    "m32_zm",
];

/// What a Black Ops 2 map's box adds to those, and what it leaves out.
fn bo2_box(map: &str) -> (&'static [&'static str], &'static [&'static str]) {
    const EARLY: [&str; 7] =
        ["knife_ballistic_zm", "python_zm", "qcw05_zm", "saritch_zm", "xm8_zm", "type95_zm", "rpd_zm"];
    match map {
        "zm_transit" => (
            &[
                "knife_ballistic_zm",
                "python_zm",
                "qcw05_zm",
                "saritch_zm",
                "xm8_zm",
                "type95_zm",
                "rpd_zm",
                "emp_grenade_zm",
            ],
            &[],
        ),
        "zm_nuked" => (
            &["knife_ballistic_zm", "python_zm", "qcw05_zm", "saritch_zm", "xm8_zm", "type95_zm", "rpd_zm", "hk416_zm", "lsat_zm"],
            &[],
        ),
        "zm_prison" => (
            &["ak47_zm", "lsat_zm", "pdw57_zm", "minigun_alcatraz_zm", "blundergat_zm"],
            &["cymbal_monkey_zm", "kard_zm", "srm1216_zm", "hamr_zm", "m32_zm"],
        ),
        "zm_buried" => (&["knife_ballistic_zm", "rnma_zm", "an94_zm", "pdw57_zm", "saritch_zm", "svu_zm", "slowgun_zm"], &[]),
        "zm_tomb" => (
            &[
                "python_zm",
                "qcw05_zm",
                "type95_zm",
                "ksg_zm",
                "scar_zm",
                "evoskorpion_zm",
                "mg08_zm",
                "pdw57_zm",
                "mp40_stalker_zm",
                "thompson_zm",
                "ak74u_extclip_zm",
                "beretta93r_extclip_zm",
            ],
            &["judge_zm", "saiga12_zm", "tar21_zm", "barretm82_zm", "usrpg_zm", "fiveseven_zm"],
        ),
        "zm_highrise" => (
            &["knife_ballistic_zm", "python_zm", "qcw05_zm", "saritch_zm", "xm8_zm", "type95_zm", "rpd_zm", "pdw57_zm", "slipgun_zm"],
            &[],
        ),
        _ => (&EARLY, &[]),
    }
}

/// The guns the host picked, as the match numbers them: the pistol to start
/// with, and what the box holds beside the map's own or (`only`) instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZombiesPicks {
    pub pistol: Option<u32>,
    pub boxed: Vec<u32>,
    pub only: bool,
}

/// How much harder a gun made for another game's multiplayer hits here.
const GUEST_DAMAGE: i32 = 3;

/// What the box of `map` hands out. Each Black Ops map has its own wonders
/// beside what all of them share.
fn box_guns(map: &ZombieMap) -> Vec<&'static str> {
    if !map.rules.black_ops() {
        return BOX_GUNS.to_vec();
    }
    if map.rules.black_ops_2() {
        let (more, fewer) = bo2_box(&map.name);
        return BO2_BOX_GUNS.iter().chain(more).copied().filter(|gun| !fewer.contains(gun)).collect();
    }
    let wonders: &[&str] = match map.name.as_str() {
        "zombie_cod5_asylum" | "zombie_pentagon" => &["freezegun_zm"],
        "zombie_cod5_sumpf" | "zombie_cod5_factory" => &["tesla_gun_zm"],
        "zombie_cosmodrome" => &["thundergun_zm", "zombie_black_hole_bomb", "zombie_nesting_dolls"],
        "zombie_coast" => &["humangun_zm", "sniper_explosive_zm", "zombie_nesting_dolls"],
        "zombie_temple" => &["shrink_ray_zm"],
        "zombie_moon" => &["microwavegundw_zm", "zombie_quantum_bomb", "zombie_black_hole_bomb"],
        _ => &["thundergun_zm"],
    };
    let monkeys = !matches!(map.name.as_str(), "zombie_cosmodrome" | "zombie_coast" | "zombie_moon");
    let bow = map.name != "zombie_moon";
    wonders
        .iter()
        .copied()
        .chain(BO1_BOX_GUNS)
        .filter(|gun| (monkeys || *gun != "zombie_cymbal_monkey") && (bow || *gun != "crossbow_explosive_zm"))
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZombiesPhase {
    /// Between rounds.
    #[default]
    Break,
    Fight,
    Over,
}

/// What pressing use would do for a player now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZombieHint {
    Door { cost: i32 },
    Debris { cost: i32 },
    Gun { weapon: u32, cost: i32 },
    Ammo { weapon: u32, cost: i32 },
    Perk { perk: u8, cost: i32 },
    Box { cost: i32 },
    TakeGun { weapon: u32 },
    Pack { cost: i32 },
    Power,
    NeedsPower,
    Repair,
    Revive { player: ClientId },
    /// Electric, fire or the log.
    Trap { cost: i32, kind: u8 },
    /// 0 links the pad, 1 the mainframe, 2 rides it, 3 is cooling down, 4
    /// rides it for a price.
    Teleporter { step: u8 },
    /// Sets off or calls a lift; 0 is a cab, 1 the zip line, 2 its lever, 3
    /// calls the cab; 4 rides and 5 calls the lander, 6 launches the rocket,
    /// and 7 is that button before it may.
    Lift { cost: i32, what: u8 },
    Alert,
    /// A space suit to take along.
    Suit,
    /// The hacking device.
    Hacker,
    /// Held against something: what that costs (or pays, below zero), what it
    /// is, and how far along. 255 is a panel one has no device for.
    Hack { cost: i32, what: u8, done: u8 },
    /// Building: which of the map's `THINGS`, a `bench_step`, and how far
    /// along in percent.
    Bench { thing: u8, step: u8, done: u8 },
}

impl ZombieHint {
    /// Tag, price and the thing it is about.
    pub fn to_wire(self) -> (u8, i32, u32) {
        match self {
            Self::Door { cost } => (1, cost, 0),
            Self::Debris { cost } => (2, cost, 0),
            Self::Gun { weapon, cost } => (3, cost, weapon),
            Self::Ammo { weapon, cost } => (4, cost, weapon),
            Self::Perk { perk, cost } => (5, cost, u32::from(perk)),
            Self::Box { cost } => (6, cost, 0),
            Self::TakeGun { weapon } => (7, 0, weapon),
            Self::Pack { cost } => (8, cost, 0),
            Self::Power => (9, 0, 0),
            Self::NeedsPower => (10, 0, 0),
            Self::Repair => (11, 0, 0),
            Self::Revive { player } => (12, 0, player.0),
            Self::Trap { cost, kind } => (13, cost, u32::from(kind)),
            Self::Teleporter { step } => (14, 0, u32::from(step)),
            Self::Lift { cost, what } => (15, cost, u32::from(what)),
            Self::Alert => (16, 0, 0),
            Self::Suit => (17, 0, 0),
            Self::Hacker => (18, 0, 0),
            Self::Hack { cost, what, done } => (19, cost, u32::from(what) | u32::from(done) << 8),
            Self::Bench { thing, step, done } => (20, i32::from(done), u32::from(thing) | u32::from(step) << 8),
        }
    }

    pub fn from_wire((tag, cost, about): (u8, i32, u32)) -> Option<Self> {
        Some(match tag {
            1 => Self::Door { cost },
            2 => Self::Debris { cost },
            3 => Self::Gun { weapon: about, cost },
            4 => Self::Ammo { weapon: about, cost },
            5 => Self::Perk { perk: about as u8, cost },
            6 => Self::Box { cost },
            7 => Self::TakeGun { weapon: about },
            8 => Self::Pack { cost },
            9 => Self::Power,
            10 => Self::NeedsPower,
            11 => Self::Repair,
            12 => Self::Revive { player: ClientId(about) },
            13 => Self::Trap { cost, kind: about as u8 },
            14 => Self::Teleporter { step: about as u8 },
            15 => Self::Lift { cost, what: about as u8 },
            16 => Self::Alert,
            17 => Self::Suit,
            18 => Self::Hacker,
            19 => Self::Hack { cost, what: about as u8, done: (about >> 8) as u8 },
            20 => Self::Bench { thing: about as u8, step: (about >> 8) as u8, done: cost as u8 },
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZombiePlayer {
    pub id: ClientId,
    pub points: i32,
    /// `ZombiePerk::bit`s.
    pub perks: u16,
    /// Mob of the Dead's: times left to step out of their body, and while
    /// they are out of it what strength they have, from 1 to 101.
    pub lives: u8,
    pub spirit: u8,
    /// Seconds of Zombie Blood left.
    pub blood: u8,
    pub down: bool,
    /// Percent of a revival under way.
    pub reviving: u8,
    pub hint: Option<ZombieHint>,
    /// Stabs with the Bowie knife.
    pub bowie: bool,
    /// Standing in a crawler's gas.
    pub gassed: bool,
    /// Between the two ends of a teleporter.
    pub riding: bool,
    /// The moving floor they are on, counted from 1.
    pub deck: u8,
    pub suit: Suit,
    /// Carries the hacking device.
    pub hacker: bool,
    /// What they carry for a quest, counted from 1 in `CARRIED_PICTURES`.
    pub carries: u8,
    /// Parts at hand for the map's benches, as `part_pictures` counts them.
    pub parts: u32,
    /// The thing they put down and pick up: a `Gear`, counted from 1, and 16
    /// more while it stands somewhere.
    pub gear: u8,
}

/// `spirit` while they fall, while white takes them out of their body, and
/// while black takes back a ghost whose strength is spent.
pub const SPIRIT_FALLS: u8 = 102;
pub const SPIRIT_WHITE: u8 = 103;
pub const SPIRIT_BLACK: u8 = 104;

impl ZombiePlayer {
    /// Out of their body, and not only on the way.
    pub const fn is_ghost(&self) -> bool {
        matches!(self.spirit, 1..=101 | SPIRIT_BLACK)
    }
}

/// What a player can carry for a quest, as the corner shows it.
pub const CARRIED_PICTURES: [&str; 13] = [
    "zom_hud_icon_fuse",
    "zom_hud_icon_bottle",
    "zom_hud_icon_vril",
    "zom_hud_icon_dynamite",
    "zom_hud_icon_vril_combo",
    "zom_hud_icon_vril_combo_select",
    "hud_wire",
    "zom_icon_theater_reel",
    "zm_hud_icon_oneinch_dirty",
    "zm_hud_icon_oneinch_clean",
    "zm_hud_icon_sq_keycard",
    "zm_hud_icon_sq_keycard_2",
    "zm_hud_icon_sq_keycard_buried",
];

/// A space suit: none, one that hangs ready, or one that is worn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Suit {
    #[default]
    None,
    Off,
    On,
    /// None, where there is no air.
    Needed,
}

/// The state of the game everyone sees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZombiesView {
    /// Played by Black Ops' rules.
    pub black_ops: bool,
    pub black_ops_2: bool,
    pub fire_sale_until_ms: i32,
    /// Five's: the Pack-a-Punch is cheap and every portal leads there.
    pub bonfire_until_ms: i32,
    /// What the map's own signs count: pads flown from on Ascension, which of
    /// Shangri-La's dials are at rest, the green lamps at the Moon's gate.
    pub signs: u8,
    pub phase: ZombiesPhase,
    pub round: u16,
    /// Zombies still to come or alive.
    pub left: u16,
    pub players: Vec<ZombiePlayer>,
    /// Where a mystery box stands open.
    pub box_open: Option<[f32; 3]>,
    /// Which doors are open.
    pub open: Vec<bool>,
    /// Per window, a bit for each board up.
    pub boards: Vec<u8>,
    pub power: bool,
    pub lifts: Vec<LiftView>,
    /// The map's moving floors, where they are.
    pub decks: Vec<DeckView>,
    /// The lifts whose doors are at it before they leave, a bit each.
    pub leaving: u8,
    /// Bodies their owners have left and can go back to.
    pub bodies: Vec<[f32; 3]>,
    /// `CABLE_CAR_RUNS` and the like.
    pub flags: u8,
    pub lander: Option<LanderView>,
    /// The stairs of Shangri-La are up.
    pub stairs: bool,
    /// Shangri-La: which gates of its maze are down, and geysers open.
    pub hazards: u32,
    /// Five's alert, 1 to 5.
    pub alert: u8,
    /// Shangri-La is under its eclipse.
    pub eclipse: bool,
    /// How Mob of the Dead's last flight ended: 1 well, 2 badly.
    pub ending: u8,
    /// On the Moon somebody else has come to command the dead.
    pub blue_eyes: bool,
    /// The one of the dead whose eyes are not like the rest's, or 0.
    pub possessed: u32,
    pub insta_kill_until_ms: i32,
    pub double_points_until_ms: i32,
    /// Which of `PROP_CUES` have been given.
    pub cues: u32,
    /// Origins'.
    pub generators: Vec<GeneratorView>,
    /// Mob of the Dead's dogs, each at one of `wolf_stage`.
    pub wolves: Vec<u8>,
    /// The perks whose machines were given their power there.
    pub shocked: u16,
}

/// Something of the map on its way from one pose to another.
#[derive(Clone, Debug)]
struct Move {
    piece: Piece,
    start_ms: i32,
    lasts_ms: i32,
    kind: MoveKind,
}

#[derive(Clone, Copy, Debug)]
enum MoveKind {
    Open,
    /// A chest lid back down.
    Shut,
    /// A board torn off, thrown this way.
    Tear([f32; 2]),
    /// A board that comes off in its own way, and is gone after.
    Torn,
    /// A board flying back in from there.
    Mend([f32; 2]),
    /// Ever faster into the sky, and gone.
    Launch,
    /// From this high to that high, beside where the map has it.
    Shift(f32, f32),
    /// Out of the wall from there, once.
    Emerge([f32; 2]),
}

#[derive(Clone, Copy, Debug, Default)]
enum BoxState {
    /// The bear has it: off to another place.
    Leaving {
        until_ms: i32,
    },
    #[default]
    Shut,
    Rolling {
        user: ClientId,
        until_ms: i32,
        next_ms: i32,
    },
    Offer {
        user: ClientId,
        until_ms: i32,
        weapon: u32,
    },
}

/// Black Ops' Pack-a-Punch keeps the gun while it works on it.
#[derive(Clone, Copy, Debug, Default)]
enum PackState {
    #[default]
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

/// How far Kino's teleporter is.
#[derive(Clone, Debug, Default)]
enum Gate {
    #[default]
    Unlinked,
    PadPressed,
    Linked,
    /// On the way: what comes next, when, and who rides.
    Riding { next: Stop, at_ms: i32, riders: Vec<ClientId> },
    Cooling { until_ms: i32 },
}

/// How far Der Riese's three pads are.
#[derive(Clone, Debug, Default)]
struct RelayHost {
    linked: Vec<bool>,
    /// The pad waiting for the mainframe, and until when.
    timing: Option<(usize, i32)>,
    next_tick_ms: i32,
    busy_until_ms: i32,
    trip: Option<Trip>,
}

/// One use of a pad.
#[derive(Clone, Debug)]
struct Trip {
    pad: usize,
    stage: u8,
    at_ms: i32,
    riders: Vec<ClientId>,
}

/// What a trip costs once the pad is linked.
const TRIP_COST: i32 = 1_500;
/// How long there is to reach the mainframe.
const LINK_MS: i32 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// The dark between two places, then where.
    Between(Place),
    At(Place),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Upstairs,
    Detour,
    Lobby,
}

#[derive(Clone, Debug, Default)]
struct PlayerHost {
    id: ClientId,
    /// They have had Mule Kick, and what it gives.
    kicked: bool,
    use_since_ms: Option<i32>,
    use_spent: bool,
    reload_since_ms: Option<i32>,
    next_board_ms: i32,
    board_points: i32,
    earned: i32,
    down_until_ms: Option<i32>,
    /// Just back on their feet.
    safe_until_ms: i32,
    self_revive: bool,
    /// Quick Revives drunk while playing alone.
    lone_revives: u8,
    revive_since_ms: Option<i32>,
    /// Guns with no upgraded twin that went through the machine.
    packed: Vec<u32>,
    /// Handed their points and pistol.
    dealt: bool,
    bowie: bool,
    tazer: bool,
    /// Both hands are busy until then.
    busy: Option<Busy>,
    stray: strays::Stray,
}

/// A perk being drunk, or knuckles cracked over the Pack-a-Punch.
#[derive(Clone, Copy, Debug)]
struct Busy {
    before: Option<crate::item::Before>,
    until_ms: i32,
    perk: Option<ZombiePerk>,
}

/// A path between two nodes that a closed door is in the way of.
#[derive(Clone, Copy, Debug)]
struct Edge {
    from: u16,
    to: u16,
    cost: f32,
}

#[derive(Clone, Debug, Default)]
struct Host {
    now_ms: i32,
    nav_ready: bool,
    edges: Vec<Edge>,
    blocked: Vec<Edge>,
    nodes: Vec<[f32; 3]>,
    /// From, to, window.
    climbs: Vec<(u16, u16, u16)>,
    /// The node each spawner stands at.
    doorstep: Vec<Option<u16>>,
    recheck_doors_ms: Option<i32>,
    to_spawn: u32,
    next_spawn_ms: i32,
    phase_until_ms: i32,
    dog_round: bool,
    drops_left: u8,
    drop_at_points: i32,
    /// Black Ops: how much more must be earned for the next one.
    drop_step: f32,
    /// Power-ups of this turn still to come.
    drop_cycle: Vec<PowerUp>,
    next_dog_round: u16,
    dog_rounds: u16,
    dogs_sent: u32,
    last_kennel: Option<usize>,
    /// Where the last few came from, the latest last.
    last_spots: Vec<usize>,
    /// Which boards of each window have been off once.
    cracked: Vec<u8>,
    /// Hounds the lightning is about to bring: when, and to which spawner.
    coming: Vec<(i32, usize)>,
    pack: PackState,
    /// Per trap: until when it kills, and when it can be bought again.
    traps: Vec<(i32, i32)>,
    trap_burns_ms: i32,
    /// Per trap: whether its levers are thrown.
    trap_levers: Vec<bool>,
    gate: Gate,
    relay: RelayHost,
    lifts: Vec<lifts::LiftHost>,
    lander: lander::LanderHost,
    shrine: shrine::ShrineHost,
    hazards: hazards::HazardsHost,
    special: special::SpecialHost,
    vacuum: vacuum::VacuumHost,
    astronaut: astronaut::AstronautHost,
    coast: coast::CoastHost,
    director: director::DirectorHost,
    monkey: monkeys::MonkeyHost,
    thief: thief::ThiefHost,
    minecart: minecart::MinecartHost,
    diggers: diggers::DiggersHost,
    hacker: hacker::HackerHost,
    bombs: bombs::BombsHost,
    secrets: secrets::SecretsHost,
    turned: turned::TurnedHost,
    /// Who is to be hurt once the state is back in the world: how much and
    /// from where.
    harm: Vec<(ClientId, i32, [f32; 3])>,
    gateways: gateways::GatewayHost,
    outpost: outpost::OutpostHost,
    /// Testing: lifts hardly rest.
    hurried: bool,
    /// Testing: every hit kills a zombie, and whom zombies leave alone.
    one_shot: bool,
    ignored: Vec<ClientId>,
    /// Monkey bombs already singing.
    monkeys: Vec<i32>,
    pack_item: Option<i32>,
    chest_moves: u16,
    /// Poison a crawler left: where, and until when.
    gas: Vec<([f32; 3], i32)>,
    drop_due: bool,
    last_drop: u8,
    moves: Vec<Move>,
    players: Vec<PlayerHost>,
    switches: Vec<bool>,
    chest: usize,
    chest_uses: u8,
    box_state: BoxState,
    box_paid: i32,
    /// Where the box stands when no sale puts one everywhere.
    chest_home: Option<usize>,
    box_item: Option<i32>,
    placed: bool,
    /// What walls show since somebody bought it there.
    sold: Vec<Option<u32>>,
    /// Floors that gave way.
    broken: Vec<bool>,
    generators: generators::GeneratorHost,
    weather: weather::WeatherHost,
    wolves: wolves::WolvesHost,
    /// Perk machines that paid whoever lay down before them.
    tipped: Vec<usize>,
    next_groan_ms: i32,
    bleeding: Option<ClientId>,
    after: afterlife::AfterlifeHost,
    soda: soda::SodaHost,
    panzer: panzer::PanzerHost,
    haunt: haunt::HauntHost,
    giant: giant::GiantHost,
    bus: bus::BusHost,
    tank: tank::TankHost,
    robots: robots::RobotsHost,
    portals: portals::PortalHost,
    relics: relics::RelicHost,
    boxes: boxes::BoxHost,
    beacons: beacons::BeaconHost,
    ascent: ascent::AscentHost,
    mined: mined::MinedHost,
    heights: heights::HeightsHost,
    spire: spire::SpireHost,
    hedges: hedges::HedgesHost,
    cards: cards::CardsHost,
    jet: jet::JetHost,
    trials: trials::TrialHost,
    staffs: staffs::StaffHost,
    avogadro: avogadro::AvogadroHost,
    screechers: screechers::ScreecherHost,
    leapers: leapers::LeaperHost,
    benches: benches::BenchHost,
    escape: escape::EscapeHost,
    gear: gear::GearHost,
    drone: drone::DroneHost,
    chalk: chalk::ChalkHost,
    reckoning: reckoning::ReckoningHost,
    darts: darts::DartHost,
    brutus: brutus::BrutusHost,
    cabs: cabs::CabsHost,
    shields: Vec<shields::Shield>,
}

#[derive(Clone, Debug)]
pub struct Zombies {
    pub map: Arc<ZombieMap>,
    pub view: ZombiesView,
    host: Host,
}

impl Zombies {
    pub fn new(map: ZombieMap) -> Self {
        plan::tell_sides(&map.second.afterlife, map.second.reckoning.as_ref());
        let mut out = Self { map: Arc::new(map), view: ZombiesView::default(), host: Host::default() };
        out.restart();
        out
    }

    /// Everything as when the match begins.
    pub(crate) fn restart(&mut self) {
        let map = &self.map;
        self.view = ZombiesView {
            open: vec![false; map.doors.len()],
            black_ops: map.rules.black_ops(),
            black_ops_2: map.rules.black_ops_2(),
            // Nuketown has nothing to throw.
            power: map.rules.black_ops_2() && map.switches.is_empty(),
            boards: map.windows.iter().map(|w| ((1u16 << w.boards.len().min(8)) - 1) as u8).collect(),
            ..ZombiesView::default()
        };
        self.host = Host {
            switches: vec![false; map.switches.len()],
            cracked: vec![0; map.windows.len()],
            chest: map.chests.iter().position(|c| c.start).unwrap_or(0),
            drop_at_points: 2_000,
            drop_step: 2_000.0,
            ..Host::default()
        };
    }

    /// The N menu's switches: every hit kills, and whether zombies leave
    /// `id` alone.
    pub fn switches(&self, id: ClientId) -> (bool, bool) {
        (self.host.one_shot, self.host.ignored.contains(&id))
    }

    /// The guns `ZombiesCheat::Gun` numbers: the box's, then the walls'.
    pub fn guns(&self) -> Vec<String> {
        let mut guns: Vec<String> = box_guns(&self.map).into_iter().map(str::to_owned).collect();
        for gun in &self.map.guns {
            if !guns.contains(&gun.weapon) {
                guns.push(gun.weapon.clone());
            }
        }
        guns
    }

    fn player(&self, id: ClientId) -> Option<&ZombiePlayer> {
        self.view.players.iter().find(|p| p.id == id)
    }

    fn player_mut(&mut self, id: ClientId) -> Option<&mut ZombiePlayer> {
        self.view.players.iter_mut().find(|p| p.id == id)
    }

    fn host_mut(&mut self, id: ClientId) -> Option<&mut PlayerHost> {
        self.host.players.iter_mut().find(|p| p.id == id)
    }

    fn has(&self, id: ClientId, perk: ZombiePerk) -> bool {
        self.player(id).is_some_and(|p| p.perks & perk.bit() != 0)
    }

    /// How many guns `id` can carry.
    fn room(&self, id: ClientId) -> usize {
        if self.has(id, ZombiePerk::MuleKick) { cards::most_guns(self) } else { 2 }
    }

    fn doubled(&self, now: i32) -> i32 {
        if now < self.view.double_points_until_ms { 2 } else { 1 }
    }

    /// Whether the machine at `origin` runs: its nearest switch is thrown (a
    /// map without switches has power from the start).
    fn powered(&self, origin: [f32; 3]) -> bool {
        if self.map.outpost.is_some() && plan::on_earth(origin) {
            return true;
        }
        if gear::powers(self, origin) {
            return true;
        }
        self.map
            .switches
            .iter()
            .zip(&self.host.switches)
            .min_by(|a, b| dist2(a.0.origin, origin).total_cmp(&dist2(b.0.origin, origin)))
            .is_none_or(|(_, on)| *on)
    }
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub(crate) fn on(world: &FrameWorld) -> bool {
    world.zombies.is_some()
}

// ---------------------------------------------------------------------------
// What the rest of the game asks
// ---------------------------------------------------------------------------

pub(crate) fn first_of(world: &FrameWorld, names: &[&str]) -> Option<u32> {
    let own = |name: &str| world.zombie_guns.iter().find(|(gun, _)| gun == name).map(|(_, id)| *id);
    names
        .iter()
        .filter_map(|name| own(name).or_else(|| world.weapon_index_by_script_name(name)))
        .find(|&w| world.weapon_runnable(w))
}

pub(crate) fn spawn_pistol(world: &FrameWorld) -> Option<u32> {
    let own = world.zombies.as_ref().filter(|z| z.map.name.starts_with("zm_tomb")).map(|_| "c96_zm");
    let named: Vec<&str> = own.into_iter().chain(PISTOLS).collect();
    let picked = world.zombies_picks().pistol.filter(|&w| world.weapon_runnable(w));
    picked.or_else(|| first_of(world, &named))
}

pub(crate) fn spawn_frag(world: &FrameWorld) -> u32 {
    // Every Black Ops map has both of its grenades; only World at War's four
    // start with the German one.
    let german = world.zombies.as_ref().is_none_or(|z| z.map.name.starts_with("zombie_cod5"));
    let frags = if german { &FRAGS[..] } else { &FRAGS[1..] };
    first_of(world, frags).unwrap_or(0)
}

/// Where `id` starts.
pub(crate) fn spawn_pick(world: &FrameWorld, id: ClientId) -> Option<crate::SpawnPick> {
    let starts = &world.zombies.as_ref()?.map.starts;
    let taken = world.alive_origins();
    let slot = world.client_ids_sorted().iter().position(|&c| c == id).unwrap_or(0);
    let (origin, yaw) = (0..starts.len())
        .map(|i| starts[(slot + i) % starts.len()])
        .find(|(at, _)| taken.iter().all(|t| flat(*t, *at) > 40.0))
        .unwrap_or(starts[slot % starts.len()]);
    Some(crate::SpawnPick::At { origin: [origin[0], origin[1], origin[2] + 4.0], yaw })
}

/// Players cannot hurt each other, nor can anything hurt a downed one.
pub(crate) fn lets_hurt(world: &FrameWorld, target: ClientId, source: crate::DamageSource) -> bool {
    let Some(z) = &world.zombies else {
        return true;
    };
    if z.host.bleeding == Some(target) {
        return true;
    }
    z.view.phase != ZombiesPhase::Over
        && matches!(source, crate::DamageSource::Fall)
        && !z.player(target).is_some_and(|p| p.down || p.spirit > 0)
}

/// What Black Ops' players take of their own grenades, rockets and ray guns:
/// no more than three quarters of a healthy one, and nothing with PhD Flopper.
pub(crate) fn own_blast(world: &FrameWorld, hit: &crate::DamageAttempt) -> Option<i32> {
    const MOST: i32 = 75;
    let z = world.zombies.as_ref().filter(|z| z.map.rules.black_ops())?;
    if hit.attacker != hit.target
        || !matches!(hit.source, crate::DamageSource::Projectile(_) | crate::DamageSource::Radius(_))
        || z.has(hit.target, ZombiePerk::PhdFlopper)
    {
        return None;
    }
    let gun = world.weapon_script_name(hit.weapon);
    let blows = ["frag_grenade", "sticky_grenade", "stielhandgranate", "claymore", "ray_gun", "raygun", "china_lake", "m72_law", "usrpg", "m32", "m1911_upgraded"];
    if !blows.iter().any(|name| gun.starts_with(name)) {
        return None;
    }
    let health = world.player(hit.target)?.health;
    Some(if health > MOST { MOST } else { hit.amount })
}

/// A fall of `height`: PhD Flopper takes none of it, and passes it on.
pub(crate) fn flops(world: &mut FrameWorld, tick: Tick, id: ClientId, height: f32) -> bool {
    // The second game's maps drop players a long way on purpose, and no fall
    // in them is the end of anybody.
    if height < 700.0 && world.zombies.as_ref().is_some_and(|z| z.map.rules.black_ops_2() && !z.has(id, ZombiePerk::PhdFlopper)) {
        return true;
    }
    if world.zombies.as_ref().is_some_and(|z| vacuum::lands_softly(z, id) || coast::lands_softly(z, id) || minecart::lands_softly(z, id) || hazards::lands_softly(z, id) || robots::is_away(z, id) || portals::is_away(z, id)) {
        return true;
    }
    if !world.zombies.as_ref().is_some_and(|z| z.has(id, ZombiePerk::PhdFlopper)) {
        return false;
    }
    let (Some(ps), Some(life)) = (world.player(id).copied(), world.client_meta(id).map(|m| m.life_sequence)) else {
        return true;
    };
    if height > 100.0 {
        play(world, tick, "zmb_phdflop_explo", 2046, ps.origin);
        effect(world, tick, "maps/zombie/fx_zmb_phdflopper_exp", ps.origin);
        let blast = crate::damage::ExplosionBlast {
            origin: ps.origin,
            radius: 300.0,
            inner_damage: 5_000.0,
            outer_damage: 1_000.0,
            weapon: ps.weapon,
            source: crate::DamageSource::Fall,
            attacker: id,
            attacker_life: life,
            killcam_entity_start_time: 0,
            facing: None,
            half_height: None,
        };
        crate::creatures::blast(world, tick, &blast);
    }
    true
}

/// Whether a killing blow only puts `id` down, and for how long.
pub(crate) fn goes_down(world: &mut FrameWorld, id: ClientId, now: i32) -> Option<i32> {
    let others = world
        .client_ids_sorted()
        .into_iter()
        .filter(|&c| c != id && world.client_meta(c).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive))
        .collect::<Vec<_>>();
    let z = world.zombies.as_mut()?;
    if z.host.bleeding == Some(id) {
        return None;
    }
    let helped = others.iter().any(|&c| !z.player(c).is_some_and(|p| p.down));
    let alone = !helped && z.has(id, ZombiePerk::QuickRevive);
    if !helped && !alone {
        return None;
    }
    let lasts = if alone { z.map.rules.self_revive_ms() } else { BLEED_OUT_MS };
    let black_ops = z.map.rules.black_ops();
    let keeps = secrets::keeps_perks(z, id);
    if let Some(player) = z.player_mut(id) {
        player.down = true;
        if !keeps {
            player.perks = 0;
        }
        if black_ops {
            // Going down costs a twentieth.
            player.points -= player.points / 20 / 10 * 10;
        }
    }
    if let Some(host) = z.host_mut(id) {
        host.down_until_ms = Some(now + lasts);
        host.self_revive = alone;
        host.revive_since_ms = None;
    }
    // The count that ends Final Stand is this mode's to stop.
    Some(lasts + 60_000)
}

/// A player zombies go after.
pub(crate) fn is_prey(world: &FrameWorld, id: ClientId) -> bool {
    world.zombies.as_ref().is_none_or(|z| {
        // They do not see a ghost, nor whoever is about to be one.
        !z.player(id).is_some_and(|p| p.down || p.spirit > 0)
            && !z.host.ignored.contains(&id)
            && !soda::is_hidden(z, id)
            && !boxes::is_hidden(z, id)
            && !coast::is_out_of_reach(z, id)
            && !minecart::is_out_of_reach(z, id)
            && !z.host.players.iter().any(|p| p.id == id && z.host.now_ms < p.safe_until_ms)
    })
}

pub(crate) fn strike_director(world: &mut FrameWorld, tick: Tick, attacker: ClientId, damage: i32, hit: plan::Hit) {
    director::struck(world, tick, attacker, damage, hit);
}

/// One of Black Ops 2's own is hit.
pub(crate) fn strike_boss(world: &mut FrameWorld, who: &Creature, attacker: ClientId, damage: i32, hit: plan::Hit) {
    if who.kind == CreatureKind::Brutus {
        brutus::struck(world, who.id, attacker, damage, hit);
    }
    if who.kind == CreatureKind::Avogadro {
        avogadro::struck(world, attacker, damage, hit);
    }
    if who.kind == CreatureKind::Sloth {
        giant::struck(world);
    }
    if who.kind == CreatureKind::Ghost {
        haunt::struck(world, who.id, attacker, damage);
    }
    if who.kind == CreatureKind::Panzer {
        panzer::struck(world, who.id, attacker, damage, hit);
    }
}

/// Whether the host picked `weapon`, and it was made for multiplayer.
fn is_guest(world: &FrameWorld, weapon: u32) -> bool {
    let picks = world.zombies_picks();
    weapon > 0
        // (The match itself is set aside while it hands a gun out.)
        && !world.zombie_guns.is_empty()
        && (picks.pistol == Some(weapon) || picks.boxed.contains(&weapon))
        && !world.weapon_script_name(weapon).ends_with("_zm")
}

/// The spare rounds such a gun gets here: multiplayer gives only a few.
pub(crate) fn guest_stock(world: &FrameWorld, weapon: u32) -> Option<i32> {
    let clip = world.combat_facts_for(weapon).filter(|_| is_guest(world, weapon))?.clip_size;
    Some((clip * 8).clamp(10, 400))
}

pub(crate) fn scaled_damage(world: &FrameWorld, attacker: ClientId, damage: i32, now: i32) -> i32 {
    let Some(z) = &world.zombies else {
        return damage;
    };
    if z.player(attacker).is_some_and(|p| p.spirit > 0) {
        return 0;
    }
    if now < z.view.insta_kill_until_ms || z.host.one_shot {
        return i32::MAX / 2;
    }
    let mut damage = damage;
    // In Black Ops 2 every shot counts twice, too.
    if z.has(attacker, ZombiePerk::DoubleTap) && (!z.map.rules.black_ops() || z.map.rules.black_ops_2()) {
        damage *= 2;
    }
    let held = world.player(attacker).map_or(0, |ps| ps.weapon);
    if z.host.players.iter().any(|p| p.id == attacker && p.packed.contains(&held)) {
        damage = damage * 5 / 2;
    }
    if is_guest(world, held) {
        damage *= GUEST_DAMAGE;
    }
    damage
}

fn award(world: &mut FrameWorld, id: ClientId, points: i32) {
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    if let Some(player) = z.player_mut(id) {
        player.points = player.points.saturating_add(points);
    }
    if let Some(host) = z.host_mut(id) {
        host.earned = host.earned.saturating_add(points);
    }
    let total: i32 = z.host.players.iter().map(|p| p.earned).sum();
    if total >= z.host.drop_at_points {
        let players = z.host.players.len().max(1) as i32;
        z.host.drop_at_points = if z.map.rules.black_ops() {
            z.host.drop_step *= 1.14;
            total + z.host.drop_step as i32
        } else {
            total + 2_000 * players * (100 + 14 * i32::from(z.view.round)) / 100
        };
        z.host.drop_due = true;
    }
    let meta = world.client_meta_mut(id);
    meta.score = meta.score.saturating_add(points);
}

pub(crate) fn on_hurt(
    world: &mut FrameWorld,
    tick: Tick,
    attacker: ClientId,
    victim: &Creature,
    died: bool,
    hit: plan::Hit,
) {
    if world.zombies.is_none() || world.client_meta(attacker).is_none() {
        return;
    }
    let now = crate::level_time_ms(tick);
    let rules = world.zombies.as_ref().map(|z| z.map.rules).unwrap_or_default();
    let points = if died && !monkeys::is_thief(victim) { rules.kill_points(hit) } else { 10 };
    let head = hit == plan::Hit::Head;
    let times = world.zombies.as_ref().map_or(1, |z| z.doubled(now));
    award(world, attacker, points * times);
    if !died {
        return;
    }
    world.client_meta_mut(attacker).kills += 1;
    if rules.black_ops() {
        let (line, chance) = kill_line(world, attacker, victim, hit, now);
        say(world, tick, attacker, line, chance);
    }
    if died && victim.kind == CreatureKind::HellHound && rules.black_ops() {
        effect(world, tick, "maps/zombie/fx_zombie_dog_explosion", victim.origin);
        play(world, tick, "zmb_hellhound_explode", 2046, victim.origin);
    }
    if victim.kind == CreatureKind::Leaper {
        effect(world, tick, "maps/zombie/fx_zmb_leaper_death", victim.origin);
        if world.zombies.as_ref().is_some_and(|z| z.host.to_spawn == 0 && living_zombies(world) == 0) {
            leapers::last_fell(world, tick, victim.origin);
        }
    }
    if victim.kind == CreatureKind::Crawler {
        effect(world, tick, "maps/zombie/fx_zombie_quad_gas_nova6", victim.origin);
        crate::creatures::sound(world, tick, victim, "zmb_quad_explo");
        if let Some(z) = world.zombies.as_mut() {
            z.host.gas.push((victim.origin, now + 7_000));
        }
    }
    if victim.kind == CreatureKind::Burner {
        for id in world.client_ids_sorted() {
            award(world, id, 300);
        }
    }
    if victim.kind == CreatureKind::Zombie {
        crate::creatures::sound(world, tick, victim, if head { "zmb_death_gibs" } else { "zmb_death_vox" });
    }
    let lucky = world.combat_rng_mut().next_index(100) < if rules.black_ops() { 3 } else { 2 };
    let found = world.combat_rng_mut().next_index(100);
    let mut soul_leaves = false;
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    if matches!(victim.kind, CreatureKind::Zombie | CreatureKind::Crawler) {
        secrets::fell(z, victim.origin);
        wolves::fell(z, victim);
        trials::fell(z, victim.origin);
        ascent::fell(z, victim.origin);
        mined::fell(z, victim.origin, false);
        heights::fell(z, victim.origin);
        spire::fell(z, victim.origin);
        cards::fell(z, attacker, victim);
        soda::fell(z, attacker, victim, found);
        if head && hit != plan::Hit::Knife {
            boxes::headshot(z, attacker);
        }
        if hit == plan::Hit::Knife || boxes::was_punched(z, victim.id) {
            beacons::beaten(z, attacker, victim.origin);
        }
        if boxes::fell(z, victim.origin).is_some() {
            soul_leaves = true;
        }
    }
    if soul_leaves {
        play(world, tick, "zmb_squest_charge_soul_leave", 2046, victim.origin);
        effect(world, tick, "weapon/zmb_staff/fx_zmb_staff_charge_souls", middle_of(victim.origin));
    }
    let Some(z) = world.zombies.as_mut() else {
        return;
    };
    let last_dog = z.host.dog_round && z.view.left <= 1;
    // Nothing falls where nobody can get to it.
    let reachable = !matches!(victim.kind, CreatureKind::Monkey | CreatureKind::Thief) && (z.map.zones.is_empty() || z.map.zone_at(victim.origin).is_some());
    if last_dog || (reachable && !(z.host.dog_round && rules.black_ops())) && ((z.host.drop_due || lucky) && z.host.drops_left > 0) {
        z.host.drop_due = false;
        z.host.drops_left = z.host.drops_left.saturating_sub(1);
        let kind = if last_dog {
            PowerUp::MaxAmmo
        } else {
            z.host.last_drop = z.host.last_drop.wrapping_add(1);
            let torn = z.view.boards.iter().filter(|b| **b == 0).count() >= 3;
            let roll = world.combat_rng_mut().next_index(if torn { 5 } else { 4 });
            if rules.black_ops() { next_power_up(world, torn) } else { PowerUp::ALL[roll] }
        };
        drop_power_up(world, tick, kind, victim.origin);
    }
}

fn middle_of(at: [f32; 3]) -> [f32; 3] {
    [at[0], at[1], at[2] + 40.0]
}

/// Black Ops deals power-ups like cards: each comes once before any returns.
fn next_power_up(world: &mut FrameWorld, torn: bool) -> PowerUp {
    for _ in 0..12 {
        let pick = world.combat_rng_mut().next_index(PowerUp::COMMON.len());
        let Some(z) = world.zombies.as_mut() else {
            break;
        };
        if z.host.drop_cycle.is_empty() {
            z.host.drop_cycle = PowerUp::COMMON.to_vec();
        }
        let at = pick % z.host.drop_cycle.len();
        let kind = z.host.drop_cycle.swap_remove(at);
        let fits = match kind {
            PowerUp::Carpenter => torn,
            PowerUp::Nuke => z.view.round > 1,
            PowerUp::FireSale => z.view.round > 1 && z.host.chest_moves > 0 && !cards::sells_forever(z),
            _ => true,
        };
        if fits {
            return kind;
        }
    }
    PowerUp::MaxAmmo
}

/// Which of Dempsey, Nikolai, Takeo and Richtofen `id` is: anyone for a lone
/// player, else each takes the next.
pub(crate) fn who(world: &mut FrameWorld, id: ClientId) -> u8 {
    if let Some(&(_, who)) = world.creatures.voices.iter().find(|v| v.0 == id) {
        return who;
    }
    let who = ((u32::from(world.creatures.first_voice) + id.0) % 4) as u8;
    world.creatures.voices.push((id, who));
    who
}

/// `id` says one of their lines about `about`, `chance` times in a hundred
/// and never over somebody else. Which of the takes is the listener's pick.
fn say(world: &mut FrameWorld, tick: Tick, id: ClientId, about: &str, chance: usize) {
    if !world.creatures.black_ops {
        return;
    }
    let now = crate::level_time_ms(tick);
    if now < world.creatures.talking_until_ms || world.combat_rng_mut().next_index(100) >= chance {
        return;
    }
    let Some(at) = world.player(id).map(|ps| ps.origin) else {
        return;
    };
    world.creatures.talking_until_ms = now + LINE_MS;
    let who = who(world, id);
    play(world, tick, &format!("vox_plr_{who}_{about}"), id.0 as i32, at);
}

/// How long a line keeps the others quiet.
const LINE_MS: i32 = 3_250;

/// What they say of a gun just picked up.
fn gun_line(name: &str, who: u8) -> &'static str {
    let is = |words: &[&str]| words.iter().any(|w| name.starts_with(w));
    let (likes, likes_packed) = [
        ("m16_zm", "rottweil72_upgraded_zm"),
        ("fnfal_zm", "hk21_upgraded_zm"),
        ("china_lake_zm", "thundergun_upgraded_zm"),
        ("mp40_zm", "crossbow_explosive_upgraded_zm"),
    ][usize::from(who) % 4];
    match name {
        _ if name.starts_with(likes) => "wpck_favorite",
        _ if name.starts_with(likes_packed) => "wpck_favorite_upgrade",
        _ if name.contains("upgraded") => "wpck_upgrade",
        _ if is(&["cz75dw"]) => "wpck_dual",
        _ if is(&["m1911", "python", "cz75", "m14"]) => "wpck_crappy",
        _ if is(&["ak74u", "mp5k", "mp40", "mpl", "pm63", "spectre"]) => "wpck_smg",
        _ if is(&["ithaca", "spas", "rottweil", "hs10"]) => "wpck_shotgun",
        _ if is(&["dragunov", "l96a1"]) => "wpck_sniper",
        _ if is(&["m72", "china_lake", "crossbow", "frag", "sticky", "claymore", "spikemore"]) => "wpck_launcher",
        _ if is(&["zombie_cymbal"]) => "wpck_monkey",
        _ if is(&["ray_gun"]) => "wpck_raygun",
        _ if is(&["thundergun"]) => "wpck_thunder",
        _ if is(&["knife"]) => "wpck_bowie",
        _ => "wpck_mg",
    }
}

/// What they may say of a kill, and how often.
fn kill_line(world: &FrameWorld, attacker: ClientId, victim: &Creature, hit: plan::Hit, now: i32) -> (&'static str, usize) {
    let away = world.player(attacker).map_or(0.0, |ps| flat(ps.origin, victim.origin));
    let gun = world.player(attacker).map_or("", |ps| world.weapon_script_name(ps.weapon));
    let easy = world.zombies.as_ref().is_some_and(|z| now < z.view.insta_kill_until_ms);
    match hit {
        plan::Hit::Knife if easy => ("kill_insta", 99),
        plan::Hit::Knife => ("kill_close", 40),
        _ if easy => ("kill_insta", 10),
        _ if victim.kind == CreatureKind::HellHound => ("kill_hellhound", 15),
        _ if gun.starts_with("ray_gun") && away > 400.0 => ("kill_ray", 75),
        _ if gun.starts_with("thundergun") => ("kill_thunder", 60),
        plan::Hit::Head if away > 400.0 => ("kill_headshot", 99),
        _ if victim.kind == CreatureKind::Crawler => ("kill_quad", 30),
        _ if away < 64.0 => ("kill_close", 15),
        _ => ("kill_streak", 3),
    }
}

pub(crate) fn attack_sound(world: &mut FrameWorld, tick: Tick, body: &Creature) {
    crate::creatures::sound(world, tick, body, "zmb_zombie_nt_vocals_attack");
}

pub(crate) fn round(world: &FrameWorld) -> i32 {
    world.zombies.as_ref().map_or(1, |z| i32::from(z.view.round))
}

/// Whether nothing is nailed across window `index` any more.
pub(crate) fn is_open(world: &FrameWorld, index: u16) -> bool {
    world.zombies.as_ref().is_none_or(|z| z.view.boards.get(usize::from(index)).is_none_or(|b| *b == 0))
}

/// What Black Ops calls a sound CoD Online's Zombies have another name for;
/// empty when it has none.
const BO1_SOUNDS: [(&str, &str); 15] = [
    ("anml_dog_attack_jump", "zmb_hellhound_vocals_bite"),
    ("anml_dog_die_front", "zmb_hellhound_vocals_death"),
    ("mus_zombie_start", "mus_zombie_round_start"),
    ("zmb_box_close", "zmb_lid_close"),
    ("zmb_box_open", "zmb_lid_open"),
    ("zmb_break_board", "zmb_break_boards"),
    ("zmb_carpenter", "evt_carpenter"),
    ("zmb_death_vox", "zmb_vocals_zombie_death"),
    ("zmb_debris_clear", "zmb_wooden_door_fall"),
    ("zmb_player_revive", ""),
    ("zmb_zombie_amb", "zmb_vocals_zombie_ambience"),
    ("zmb_zombie_nt_vocals_attack", "zmb_vocals_zombie_attack"),
    ("evt_perk_bottle_open", "evt_bottle_dispense"),
    ("zmb_spawn_powerup", "zmb_spawn_powerup"),
    ("zmb_turn_on", "evt_flip_switch_laugh_left"),
];

/// And Black Ops 2's, where it differs from both.
const BO2_SOUNDS: [(&str, &str); 17] = [
    ("mus_perks_phd_sting", "mus_perks_phdflopper_sting"),
    ("zmb_debris_clear", "zmb_small_wood_door"),
    ("zmb_deny", "evt_perk_deny"),
    ("zmb_door_slide_open", "zmb_door_fence_open"),
    ("zmb_insta_kill", ""),
    ("zmb_turn_on", "zmb_turn_on"),
    ("zmb_vox_ann_bonfiresale", ""),
    ("zmb_vox_ann_carpenter", "vox_zmba_powerup_carpenter_0"),
    ("zmb_vox_ann_death_machine", ""),
    ("zmb_vox_ann_dogstart", "vox_zmba_event_dogstart_0"),
    ("zmb_vox_ann_doublepoints", "vox_zmba_powerup_doublepoints_0"),
    ("zmb_vox_ann_firesale_short", "vox_zmba_powerup_firesale_0"),
    ("zmb_vox_ann_instakill", "vox_zmba_powerup_instakill_0"),
    ("zmb_vox_ann_magicbox", "vox_zmba_event_magicbox_0"),
    ("zmb_vox_ann_maxammo", "vox_zmba_powerup_maxammo_0"),
    ("zmb_vox_ann_nuke", "vox_zmba_powerup_nuke_0"),
    ("zmb_wooden_door_fall", "zmb_door_fence_open"),
];

pub(crate) fn own_sound<'a>(world: &FrameWorld, alias: &'a str) -> &'a str {
    if !world.creatures.black_ops {
        return alias;
    }
    if world.creatures.black_ops_2
        && let Some((_, own)) = BO2_SOUNDS.iter().find(|(name, _)| *name == alias)
    {
        return own;
    }
    BO1_SOUNDS.iter().find(|(name, _)| *name == alias).map_or(alias, |(_, own)| own)
}

fn play(world: &mut FrameWorld, tick: Tick, alias: &str, number: i32, at: [f32; 3]) {
    let alias = own_sound(world, alias);
    if !alias.is_empty() {
        crate::equipment::push_alias(world, tick, alias, number, at);
    }
}

/// A zombie at the outside of window `index`: whether it may climb. While
/// there are boards up it tears at them instead.
pub(crate) fn at_window(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, index: u16, now: i32) -> bool {
    let index = usize::from(index);
    let black_ops = world.creatures.black_ops;
    let second = world.creatures.black_ops_2;
    // Someone on their way over is let through first.
    if black_ops
        && let Some(z) = &world.zombies
        && let Some(window) = z.map.windows.get(index)
    {
        let here = |c: &&CreatureBody| c.alive() && c.view.id != body.view.id && flat(c.view.origin, window.outside) < 70.0;
        let tearing = |c: &&CreatureBody| matches!(c.view.anim, CreatureAnim::Tear | CreatureAnim::Reach) && now < c.busy_until_ms;
        let list = &world.creatures.list;
        if z.view.boards.get(index).is_some_and(|b| *b != 0) {
            if list.iter().filter(here).filter(tearing).count() >= 3 {
                return false;
            }
        } else if list.iter().filter(here).any(|c| c.climb.is_some_and(|climb| climb.under_way(now))) {
            return false;
        }
        // Whoever stands behind the boards gets an arm through them.
        let near = z.view.players.iter().find(|p| {
            !p.down
                && world.player(p.id).is_some_and(|ps| {
                    flat(ps.origin, body.view.origin) < 90.0 && (ps.origin[2] - body.view.origin[2]).abs() < 60.0
                })
        });
        let near = near.map(|p| p.id);
        if let Some(prey) = near.filter(|_| body.view.anim == CreatureAnim::Tear && !is_open(world, index as u16))
            && world.combat_rng_mut().next_index(100) < 50
        {
            body.target = Some(prey);
            body.play(CreatureAnim::Reach);
            if let Some(clip) = body.clip(world) {
                body.swing(clip, now);
            }
            let view = body.view;
            attack_sound(world, tick, &view);
            return false;
        }
    }
    let Some(z) = world.zombies.as_mut() else {
        return true;
    };
    let Some(up) = z.view.boards.get(index).copied().filter(|b| *b != 0) else {
        return true;
    };
    let window = &z.map.windows[index];
    let away = [window.outside[0] - window.inside[0], window.outside[1] - window.inside[1]];
    let yaw = (-away[1]).atan2(-away[0]).to_degrees();
    let board = up.trailing_zeros() as usize;
    z.view.boards[index] &= !(1 << board);
    body.play(CreatureAnim::Tear);
    body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
    let v = body.view;
    let pick = if second { crate::zombie_clips::clip_2 } else { crate::zombie_clips::clip };
    let clip = if black_ops { pick(v.kind, v.anim, v.look, v.anim_seq) } else { None };
    let (lands, lasts) = clip.map_or((TEAR_MS / 2, TEAR_MS), |c| (c.hits[0], c.ms));
    let length = (away[0].powi(2) + away[1].powi(2)).sqrt().max(1.0);
    let cracked = z.host.cracked.get(index).is_some_and(|c| c & (1 << board) != 0);
    let torn: Vec<_> = if cracked { window.board(board).cloned().collect() } else { window.first(board).cloned().collect() };
    if let Some(bits) = z.host.cracked.get_mut(index) {
        *bits |= 1 << board;
    }
    for piece in torn {
        z.host.moves.push(Move {
            piece,
            start_ms: now + lands,
            lasts_ms: if second { TORN_MS } else { BOARD_MS },
            kind: if second { MoveKind::Torn } else { MoveKind::Tear([away[0] / length, away[1] / length]) },
        });
    }
    body.view.angles[1] = yaw;
    body.strike_ms = None;
    body.lunge = 0.0;
    body.busy_until_ms = now + lasts;
    let view = body.view;
    crate::creatures::sound(world, tick, &view, "zmb_break_board");
    false
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

fn upright(world: &FrameWorld, a: [f32; 3], b: [f32; 3], mask: u32, brushes: bool) -> bool {
    const HALF: f32 = 9.0;
    let (mins, maxs) = ([-HALF, -HALF, 0.0], [HALF, HALF, 34.0]);
    let lift = |p: [f32; 3]| [p[0], p[1], p[2] + 24.0];
    let hit = if brushes {
        world.trace_world(lift(a), lift(b), mins, maxs, mask)
    } else {
        world.trace_static_world(lift(a), lift(b), mins, maxs, mask)
    };
    hit.fraction >= 1.0 && hit.startsolid == 0
}

/// There is floor all along, near the straight line.
fn floored(world: &FrameWorld, a: [f32; 3], b: [f32; 3]) -> bool {
    let steps = (flat(a, b) / 40.0).ceil().max(1.0) as i32;
    (1..steps).all(|i| {
        let t = i as f32 / steps as f32;
        let p: [f32; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
        let hit = world.trace_world(
            [p[0], p[1], p[2] + 40.0],
            [p[0], p[1], p[2] - 40.0],
            [0.0; 3],
            [0.0; 3],
            WALK_SOLID,
        );
        hit.fraction < 1.0 || hit.startsolid != 0
    })
}

/// The map's path nodes joined up: by clear straight lines, and by the
/// climbs through windows. Lines with only a door in the way are kept apart
/// for when it opens.
fn build_paths(world: &mut FrameWorld, z: &mut Zombies) {
    const REACH: f32 = 280.0;
    const SHOT_SOLID: u32 = gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK | 0x0002_0000;
    let started = std::time::Instant::now();
    let map = Arc::clone(&z.map);
    let mut nodes: Vec<[f32; 3]> = map
        .nodes
        .iter()
        .filter(|n| !cabs::in_shaft(z, **n))
        .map(|n| {
            let ground = |below: f32| {
                let (from, to) = ([n[0], n[1], n[2] + 20.0], [n[0], n[1], n[2] - below]);
                let hit = world.trace_static_world(from, to, [0.0; 3], [0.0; 3], WALK_SOLID);
                (hit.fraction < 1.0 && hit.startsolid == 0).then(|| from[2] - (20.0 + below) * hit.fraction)
            };
            // Those in TranZit's corn hang well above it.
            let deeper = || map.rules.black_ops_2().then(|| ground(240.0)).flatten();
            [n[0], n[1], ground(80.0).or_else(deeper).unwrap_or(n[2])]
        })
        .collect();
    let climbs_at = nodes.len();
    nodes.extend(map.climbs.iter().flat_map(|(from, to)| [*from, *to]));
    let mut edges = Vec::new();
    let mut blocked = Vec::new();
    for a in 0..nodes.len() {
        for b in a + 1..nodes.len() {
            let (pa, pb) = (nodes[a], nodes[b]);
            let d2 = dist2(pa, pb);
            if d2 > REACH * REACH {
                continue;
            }
            let cost = d2.sqrt().max(1.0);
            // Steeper than stairs.
            if (pa[2] - pb[2]).abs() > flat(pa, pb).mul_add(1.1, 24.0) {
                continue;
            }
            if !upright(world, pa, pb, SHOT_SOLID, false) || !floored(world, pa, pb) {
                continue;
            }
            let shut = upright(world, pa, pb, WALK_SOLID, false) && !upright(world, pa, pb, WALK_SOLID, true);
            // Player clip with nothing else there is a window's or the edge
            // of the map: zombies only climb through those.
            let clipped = !upright(world, pa, pb, WALK_SOLID, false);
            // But not on a ledge between two jumps down, which only they use.
            let ledge = map.rules.black_ops_2() && a >= climbs_at && (pa[2] - pb[2]).abs() < 24.0;
            if clipped && !ledge {
                continue;
            }
            let row = if shut { &mut blocked } else { &mut edges };
            row.push(Edge { from: a as u16, to: b as u16, cost });
            row.push(Edge { from: b as u16, to: a as u16, cost });
        }
    }
    let mut climbs = Vec::new();
    for (i, (from, to)) in map.climbs.iter().enumerate() {
        let (a, b) = ((climbs_at + i * 2) as u16, (climbs_at + i * 2 + 1) as u16);
        edges.push(Edge { from: a, to: b, cost: dist2(*from, *to).sqrt() + 200.0 });
        let window = map
            .windows
            .iter()
            .position(|w| flat(w.outside, *from) < 80.0 && (w.outside[2] - from[2]).abs() < 60.0)
            .map_or(u16::MAX, |w| w as u16);
        climbs.push((a, b, window));
    }
    z.host.nodes = nodes;
    z.host.edges = edges;
    z.host.blocked = blocked;
    z.host.climbs = climbs;
    z.host.nav_ready = true;
    publish_paths(world, z);
    let nav = Arc::clone(&world.creatures.nav);
    z.host.doorstep = map
        .spawners
        .iter()
        .map(|s| nav.nearest(s.origin).filter(|&n| dist2(nav.nodes[usize::from(n)], s.origin) < 260.0 * 260.0))
        .collect();
    let start = map.starts.first().and_then(|(at, _)| nav.nearest(*at));
    let reach = start.map(|s| nav.distances(s));
    let open = |at: &Option<u16>| {
        at.is_some_and(|n| reach.as_ref().is_some_and(|r| r[usize::from(n)] != u32::MAX))
    };
    diag::info!(
        Sim,
        "zombies: {} paths ({} behind doors) over {} nodes, {} of {} windows climbable, {} of {} spawners lead to the start, {} on the map ({:.0}ms)",
        z.host.edges.len(),
        z.host.blocked.len(),
        z.host.nodes.len(),
        z.host.climbs.iter().filter(|c| c.2 != u16::MAX).count(),
        map.windows.len(),
        z.host.doorstep.iter().filter(|d| open(d)).count(),
        map.spawners.len(),
        z.host.doorstep.iter().flatten().count(),
        started.elapsed().as_secs_f32() * 1000.0
    );
}

/// Testing: the parts of the map nobody comes to, with every door that is
/// open now: how many of the spots tried there have a spawner that leads to
/// them.
fn report_zones(world: &FrameWorld, z: &Zombies) {
    let nav = Arc::clone(&world.creatures.nav);
    for zone in &z.map.zones {
        let within = |at: &[f32; 3]| {
            let mid = [at[0], at[1], at[2] + 30.0];
            zone.boxes.iter().any(|(lo, hi)| (0..3).all(|i| mid[i] >= lo[i] && mid[i] <= hi[i]))
        };
        let spots: Vec<[f32; 3]> = z.host.nodes.iter().copied().filter(within).collect();
        let step = (spots.len() / 8).max(1);
        let (mut tried, mut good, mut bad) = (0, 0, None);
        // The fewest spawners any spot has, and how far apart those are.
        let mut fewest = (usize::MAX, 0.0_f32, [0.0; 3]);
        for at in spots.iter().step_by(step) {
            let Some(goal) = nav.nearest_led_to(*at) else { continue };
            let far = nav.distances(goal);
            let live = z.map.live_zones(&[*at], &z.view.open, true);
            let comes = z.map.spawners.iter().enumerate().any(|(i, s)| {
                s.kind == plan::SpawnKind::Zombie
                    && s.zone.is_some_and(|zone| live[zone])
                    && z.host.doorstep.get(i).copied().flatten().is_some_and(|n| far[usize::from(n)] != u32::MAX)
            });
            tried += 1;
            good += u32::from(comes);
            let ways = ways_to(world, z, *at, &[*at], true).map_or(Vec::new(), |w| w.2);
            let from: Vec<[f32; 3]> = ways.iter().map(|w| z.map.spawners[w.1].origin).collect();
            let wide = from.iter().flat_map(|a| from.iter().map(|b| flat(*a, *b))).fold(0.0, f32::max);
            if (from.len(), wide) < (fewest.0, fewest.1) {
                fewest = (from.len(), wide, *at);
            }
            if !comes {
                bad = Some(*at);
            }
        }
        if fewest.0 != usize::MAX && (fewest.0 < 4 || fewest.1 < 300.0) {
            diag::info!(
                Sim,
                "zombies: FEW in {}: {} spawners within {:.0}, at {:.0?}",
                zone.name,
                fewest.0,
                fewest.1,
                fewest.2
            );
        }
        if good < tried || tried == 0 {
            let own = z.map.spawners.iter().enumerate();
            let own = own.filter(|(_, s)| s.zone.is_some_and(|i| z.map.zones[i].name == zone.name) && s.kind == plan::SpawnKind::Zombie);
            let steps: Vec<bool> = own.map(|(i, _)| z.host.doorstep.get(i).copied().flatten().is_some()).collect();
            let reached = steps.iter().filter(|on| **on).count();
            diag::info!(
                Sim,
                "zombies: ZONE {}: {good} of {tried} spots are come to, not {bad:.0?}; {reached} of its {} spawners stand by a path",
                zone.name,
                steps.len()
            );
        }
    }
}

/// Whether something of the map's own is shut between `a` and `b`, which the
/// paths do not know of.
pub(crate) fn shut_between(world: &FrameWorld, a: [f32; 3], b: [f32; 3]) -> bool {
    world.zombies.as_ref().is_some_and(|z| hazards::shut_between(z, a, b) || hedges::shut_between(z, a, b) || cabs::shut_between(z, a, b))
}

fn publish_paths(world: &mut FrameWorld, z: &Zombies) {
    let spot = |n: u16| z.host.nodes[usize::from(n)];
    let edges = z.host.edges.iter().filter(|e| !hazards::shut_between(z, spot(e.from), spot(e.to)) && !hedges::shut_between(z, spot(e.from), spot(e.to)));
    let edges = edges.map(|e| (e.from, e.to, e.cost));
    let digest = 0x5a4d_0000_0000_0000 | u64::from(z.view.hazards) << 16 ^ z.host.edges.len() as u64;
    let nav = CreatureNav::new(digest, z.host.nodes.clone(), edges).with_climbs(z.host.climbs.clone());
    world.creatures.set_nav(Arc::new(nav));
}

/// After a door has opened: the lines it stood in are free.
fn recheck_doors(world: &mut FrameWorld, z: &mut Zombies) {
    let waiting = std::mem::take(&mut z.host.blocked);
    let (free, shut): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|e| {
        let (a, b) = (z.host.nodes[usize::from(e.from)], z.host.nodes[usize::from(e.to)]);
        upright(world, a, b, WALK_SOLID, true)
    });
    diag::info!(Sim, "zombies: a door opened {} paths, {} still shut", free.len(), shut.len());
    z.host.blocked = shut;
    z.host.edges.extend(free);
    publish_paths(world, z);
}

// ---------------------------------------------------------------------------
// Pieces of the map
// ---------------------------------------------------------------------------

/// `spot`, raised until someone fits: marks of the map can lie a little inside
/// its floor, which would hold a player fast.
fn standing_room(world: &FrameWorld, spot: [f32; 3]) -> Option<[f32; 3]> {
    let (mins, maxs) = ([-15.0, -15.0, 0.0], [15.0, 15.0, 70.0]);
    (0..16)
        .map(|step| [spot[0], spot[1], spot[2] + 1.0 + step as f32 * 3.0])
        .find(|at| {
            let up = [at[0], at[1], at[2] + 0.5];
            world.trace_world(*at, up, mins, maxs, crate::MASK_PLAYER_SOLID).startsolid == 0
        })
}

fn mover_of<'a>(world: &'a mut FrameWorld, piece: &Piece) -> Option<&'a mut crate::gentity::ScriptMoverGentity> {
    let number = world.gentity_number(ScriptModelId::from_authored_source_ordinal(piece.ordinal?))?;
    world.script_mover_mut_by_number(number)
}

fn place(world: &mut FrameWorld, piece: &Piece, origin: [f32; 3], angles: [f32; 3]) {
    if let Some(mover) = mover_of(world, piece) {
        mover.state.tr_base = origin;
        mover.state.apos_tr_base = angles;
        let id = mover.id;
        // What bullets hit of it goes along.
        for cap in world.entity_collision_capabilities_mut() {
            if cap.owner.script_model() == Some(id)
                && let Some(dobj) = cap.dobj.as_mut()
            {
                dobj.stand_at(origin, angles);
            }
        }
    }
}

/// Moves or takes away the collision of a brush.
fn solid(world: &mut FrameWorld, piece: &Piece, up: bool) {
    if piece.cmodel == 0 {
        return;
    }
    let origin = if up { piece.origin } else { sunk(piece) };
    for cap in world.entity_collision_capabilities_mut() {
        for brush in &mut cap.linked_brushes {
            if brush.cmodel_handle == piece.cmodel {
                brush.origin = origin;
            }
        }
    }
}

fn sunk(piece: &Piece) -> [f32; 3] {
    [piece.origin[0], piece.origin[1], piece.origin[2] + AWAY]
}

fn advance_pieces(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let mut moves = std::mem::take(&mut z.host.moves);
    moves.retain(|m| {
        if now < m.start_ms {
            return true;
        }
        let t = ((now - m.start_ms) as f32 / m.lasts_ms.max(1) as f32).clamp(0.0, 1.0);
        let (o, a) = (m.piece.origin, m.piece.angles);
        let done = t >= 1.0;
        let (origin, angles) = match m.kind {
            MoveKind::Open => match m.piece.motion {
                Motion::Vanish => (sunk(&m.piece), a),
                Motion::Slide(by) => (std::array::from_fn(|i| o[i] + by[i] * t), a),
                Motion::Turn(by) => (o, std::array::from_fn(|i| a[i] + by[i] * t)),
                Motion::Settle(up) => (o, std::array::from_fn(|i| a[i] + up[i] * (1.0 - t * t))),
                Motion::Appear => (if done { o } else { sunk(&m.piece) }, a),
                Motion::Lift if done => (sunk(&m.piece), a),
                Motion::Lift => {
                    let shake = (now as f32 * 0.05).sin() * 3.0;
                    ([o[0] + shake, o[1], o[2] + 220.0 * t * t], a)
                }
            },
            MoveKind::Shut => match m.piece.motion {
                Motion::Turn(by) => (o, std::array::from_fn(|i| a[i] + by[i] * (1.0 - t))),
                Motion::Slide(by) => (std::array::from_fn(|i| o[i] + by[i] * (1.0 - t)), a),
                _ => (o, a),
            },
            MoveKind::Launch if done => (sunk(&m.piece), a),
            MoveKind::Launch => ([o[0], o[1], o[2] + 50_000.0 * t * t], a),
            MoveKind::Emerge(from) => ([o[0] + from[0] * (1.0 - t), o[1] + from[1] * (1.0 - t), o[2]], a),
            MoveKind::Shift(from, to) => ([o[0], o[1], o[2] + from + (to - from) * t], a),
            MoveKind::Tear(_) | MoveKind::Torn if done => (sunk(&m.piece), a),
            MoveKind::Torn => (o, a),
            MoveKind::Tear(out) => {
                let far = 70.0 * t;
                let fall = 30.0 * t - 110.0 * t * t;
                ([o[0] + out[0] * far, o[1] + out[1] * far, o[2] + fall], [a[0] + 160.0 * t, a[1], a[2] + 70.0 * t])
            }
            MoveKind::Mend(from) => {
                let far = 60.0 * (1.0 - t);
                let drop = 40.0 * (1.0 - t) * (1.0 - t);
                (
                    [o[0] + from[0] * far, o[1] + from[1] * far, o[2] - drop],
                    [a[0] + 90.0 * (1.0 - t), a[1], a[2]],
                )
            }
        };
        place(world, &m.piece, origin, angles);
        !done
    });
    // Those begun meanwhile.
    moves.append(&mut z.host.moves);
    z.host.moves = moves;
}

fn open_door(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, index: usize, now: i32) {
    if std::mem::replace(&mut z.view.open[index], true) {
        return;
    }
    let map = Arc::clone(&z.map);
    let door = &map.doors[index];
    for piece in &door.pieces {
        solid(world, piece, piece.motion.arrives());
        z.host.moves.push(Move {
            piece: piece.clone(),
            start_ms: now,
            lasts_ms: door.lasts_ms.unwrap_or(if matches!(piece.motion, Motion::Lift) { 1_800 } else { 900 }),
            kind: MoveKind::Open,
        });
    }
    let at = door.triggers.first().copied().or_else(|| door.pieces.first().map(|p| p.origin)).unwrap_or_default();
    let sound = match () {
        () if door.lasts_ms.is_some() => "bridge_lower",
        () if door.debris => "zmb_debris_clear",
        () => "zmb_door_slide_open",
    };
    play(world, tick, sound, 2046, at);
    z.host.recheck_doors_ms = Some(now + 100);
}

/// As [`open_door`], the other way.
fn shut_door(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, index: usize, now: i32) {
    if !std::mem::replace(&mut z.view.open[index], false) {
        return;
    }
    let map = Arc::clone(&z.map);
    let door = &map.doors[index];
    z.host.moves.retain(|m| !door.pieces.iter().any(|p| p.ordinal == m.piece.ordinal));
    for piece in &door.pieces {
        solid(world, piece, true);
        z.host.moves.push(Move { piece: piece.clone(), start_ms: now, lasts_ms: 900, kind: MoveKind::Shut });
    }
    let at = door.triggers.first().copied().unwrap_or_default();
    play(world, tick, "zmb_door_slide_open", 2046, at);
    // The lines it stands in are not free any more.
    let ways = std::mem::take(&mut z.host.edges);
    let (shut, free): (Vec<_>, Vec<_>) = ways.into_iter().partition(|e| {
        let (a, b) = (z.host.nodes[usize::from(e.from)], z.host.nodes[usize::from(e.to)]);
        let near = door.pieces.iter().any(|p| flat(p.origin, a) < 260.0 || flat(p.origin, b) < 260.0);
        near && !upright(world, a, b, WALK_SOLID, true)
    });
    diag::info!(Sim, "zombies: door {index} shuts over {} paths", shut.len());
    z.host.edges = free;
    z.host.blocked.extend(shut);
    publish_paths(world, z);
}

/// At the start (and after a restart): every piece where the map has it.
fn place_all(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    for piece in map
        .windows
        .iter()
        .flat_map(|w| (0..w.boards.len()).flat_map(|i| w.first(i)))
        .chain(map.doors.iter().flat_map(|d| &d.pieces))
        .chain(map.switches.iter().filter_map(|s| s.lever.as_ref()))
    {
        place(world, piece, piece.origin, piece.angles);
        solid(world, piece, true);
    }
    for piece in map.guns.iter().filter_map(|g| g.shown.as_ref()).chain(&map.bowie_shown) {
        place(world, piece, sunk(piece), piece.angles);
    }
    for window in &map.windows {
        for piece in (0..window.boards.len()).filter(|&i| window.whole.get(i).is_some_and(Option::is_some)).flat_map(|i| window.board(i)) {
            place(world, piece, sunk(piece), piece.angles);
        }
    }
    for piece in &map.cleared {
        place(world, piece, sunk(piece), piece.angles);
        solid(world, piece, false);
    }
    for piece in map.traps.iter().flat_map(|t| t.levers.iter().chain(&t.blades)).chain(map.relay.iter().filter_map(|r| r.shutter.as_ref())) {
        place(world, piece, piece.origin, piece.angles);
    }
    show_cables(world, z);
    show_chests(world, z);
}

/// Loose change under Der Riese's and the second game's perk machines, for
/// who lies down there.
fn advance_tips(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    if z.map.name != "zombie_cod5_factory" && !z.map.rules.black_ops_2() {
        return;
    }
    let map = Arc::clone(&z.map);
    for id in z.view.players.iter().map(|p| p.id).collect::<Vec<_>>() {
        let Some(at) = world.player(id).filter(|ps| ps.view_height_target == PRONE_HEIGHT).map(|ps| ps.origin) else {
            continue;
        };
        for (i, tip) in map.tips.iter().enumerate() {
            let tip = &cabs::now_at(z, *tip);
            if !z.host.tipped.contains(&i) && flat(*tip, at) < TIP_REACH && (tip[2] - at[2]).abs() < 90.0 {
                z.host.tipped.push(i);
                if let Some(player) = z.player_mut(id) {
                    player.points += 25;
                }
                play(world, tick, "purchase", 2046, at);
            }
        }
    }
}

/// The first one sold comes out of its chalk outline, and stays.
fn show_sold(world: &FrameWorld, z: &mut Zombies, buyer: ClientId, weapon: Option<u32>, now: i32) {
    let Some(at) = world.player(buyer).map(|ps| ps.origin) else {
        return;
    };
    let map = Arc::clone(&z.map);
    let piece = match weapon {
        None => map.bowie_shown.as_ref(),
        Some(weapon) => map
            .guns
            .iter()
            .filter(|g| wall_gun(world, &g.weapon) == Some(weapon))
            .min_by(|a, b| dist2(a.origin, at).total_cmp(&dist2(b.origin, at)))
            .and_then(|g| g.shown.as_ref()),
    };
    let Some(piece) = piece.filter(|p| !z.host.sold.contains(&p.ordinal)) else {
        return;
    };
    z.host.sold.push(piece.ordinal);
    // From behind the wall: away from who bought it.
    let (x, y) = (piece.origin[0] - at[0], piece.origin[1] - at[1]);
    let far = x.hypot(y).max(1.0);
    z.host.moves.push(Move {
        piece: piece.clone(),
        start_ms: now,
        lasts_ms: 500,
        kind: MoveKind::Emerge([x / far * 8.0, y / far * 8.0]),
    });
}

/// Shi No Numa's perk machines change huts every game.
/// The machines that sell `these` change places with one another.
fn shuffle_perks(world: &mut FrameWorld, z: &mut Zombies, these: &[ZombiePerk]) {
    let map = Arc::make_mut(&mut z.map);
    let lots: Vec<usize> = (0..map.perks.len()).filter(|&i| these.contains(&map.perks[i].perk)).collect();
    for n in (1..lots.len()).rev() {
        let (i, j) = (lots[n], lots[world.combat_rng_mut().next_index(n + 1)]);
        if i == j {
            continue;
        }
        let (front, back) = map.perks.split_at_mut(i);
        let (a, b) = (&mut front[j], &mut back[0]);
        std::mem::swap(&mut a.origin, &mut b.origin);
        if let (Some(a), Some(b)) = (&mut a.stand, &mut b.stand) {
            std::mem::swap(&mut a.origin, &mut b.origin);
            std::mem::swap(&mut a.angles, &mut b.angles);
        }
    }
    let map = Arc::clone(&z.map);
    for stand in map.perks.iter().filter_map(|p| p.stand.as_ref()) {
        place(world, stand, stand.origin, stand.angles);
    }
}

/// What only comes once its door opens is put away, after the paths over it
/// were found.
fn put_away(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    for (door, open) in map.doors.iter().zip(&z.view.open) {
        for piece in door.pieces.iter().filter(|p| p.motion.arrives() && !open) {
            solid(world, piece, false);
            match piece.motion {
                Motion::Settle(up) => {
                    place(world, piece, piece.origin, std::array::from_fn(|i| piece.angles[i] + up[i]));
                }
                _ => place(world, piece, sunk(piece), piece.angles),
            }
        }
    }
}

fn show_chests(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    let sale = z.host.now_ms < z.view.fire_sale_until_ms;
    for (i, chest) in map.chests.iter().enumerate() {
        for piece in chest.lid.iter().chain(&chest.body) {
            let origin = if i == z.host.chest || sale { piece.origin } else { sunk(piece) };
            place(world, piece, origin, piece.angles);
        }
        if let Some(heap) = &chest.heap {
            let origin = if i == z.host.chest || sale { sunk(heap) } else { heap.origin };
            place(world, heap, origin, heap.angles);
        }
    }
}

/// A client's copy of what is open, for its own walking.
pub(crate) fn adopt_solids(state: &mut crate::world::SimState) {
    lifts::adopt(state);
    cabs::adopt(state);
    bus::adopt(state);
    lander::adopt(state);
    shrine::adopt(state);
    hazards::adopt(state);
    hedges::adopt(state);
    minecart::adopt(state);
    let Some(z) = &state.zombies else {
        return;
    };
    let gone: Vec<u32> = z
        .map
        .doors
        .iter()
        .zip(&z.view.open)
        .flat_map(|(door, open)| door.pieces.iter().filter(move |p| p.motion.arrives() != *open).map(|p| p.cmodel))
        .filter(|&c| c != 0)
        .collect();
    let starts: Vec<(u32, [f32; 3])> = z
        .map
        .doors
        .iter()
        .flat_map(|d| &d.pieces)
        .filter(|p| p.cmodel != 0)
        .map(|p| (p.cmodel, if gone.contains(&p.cmodel) { sunk(p) } else { p.origin }))
        .chain(z.map.cleared.iter().filter(|p| p.cmodel != 0).map(|p| (p.cmodel, sunk(p))))
        .collect();
    for cap in state.entity_collision_capabilities_mut() {
        for brush in &mut cap.linked_brushes {
            if let Some((_, at)) = starts.iter().find(|(c, _)| *c == brush.cmodel_handle) {
                brush.origin = *at;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Power-ups
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerUp {
    MaxAmmo,
    InstaKill,
    DoublePoints,
    Nuke,
    Carpenter,
    FireSale,
    /// Only from those who carry them.
    DeathMachine,
    FreePerk,
    /// From Five's thief.
    BonfireSale,
}

impl PowerUp {
    pub const ALL: [Self; 9] = [
        Self::MaxAmmo,
        Self::InstaKill,
        Self::DoublePoints,
        Self::Nuke,
        Self::Carpenter,
        Self::FireSale,
        Self::DeathMachine,
        Self::FreePerk,
        Self::BonfireSale,
    ];
    /// What any zombie may drop.
    pub const COMMON: [Self; 6] =
        [Self::MaxAmmo, Self::InstaKill, Self::DoublePoints, Self::Nuke, Self::Carpenter, Self::FireSale];

    pub const fn title(self) -> &'static str {
        match self {
            Self::MaxAmmo => "Max Ammo",
            Self::InstaKill => "Insta-Kill",
            Self::DoublePoints => "Double Points",
            Self::Nuke => "Nuke",
            Self::Carpenter => "Carpenter",
            Self::FireSale => "Fire Sale",
            Self::DeathMachine => "Death Machine",
            Self::FreePerk => "Random Perk",
            Self::BonfireSale => "Bonfire Sale",
        }
    }
}

/// The announcer, heard by everyone wherever they stand.
fn announce(world: &mut FrameWorld, tick: Tick, line: &'static str) {
    let at = world.zombies.as_ref().and_then(|z| z.map.starts.first()).map_or([0.0; 3], |s| s.0);
    play(world, tick, line, 2046, at);
}

fn drop_power_up(world: &mut FrameWorld, tick: Tick, kind: PowerUp, at: [f32; 3]) {
    let now = crate::level_time_ms(tick);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: [at[0], at[1], at[2] + 40.0],
            look: kind as u8,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: now + DROP_MS,
        ..CreatureBody::default()
    };
    if let Some(id) = crate::creatures::spawn(world, body) {
        play(world, tick, "zmb_spawn_powerup", 2046, at);
        world.creatures.fallen = Some((id, [at[0], at[1], at[2] + 40.0]));
        diag::info!(Sim, "zombies: {} dropped at {at:?}", kind.title());
    }
}

fn in_gas(at: [f32; 3], gas: [f32; 3]) -> bool {
    let flat = (at[0] - gas[0]).hypot(at[1] - gas[1]);
    flat <= 125.0 + 15.0 && (-72.0..=100.0).contains(&(at[2] - gas[2]))
}

/// One tick of a power-up lying there; whether it is done with.
pub(crate) fn advance_power_up(world: &mut FrameWorld, tick: Tick, body: &CreatureBody, now: i32) -> bool {
    if now >= body.expires_at_ms {
        return true;
    }
    let up = usize::from(body.view.look);
    if up == CAPSULE {
        monkeys::fall(world, body, now);
        return false;
    }
    // In the thief's hands.
    if up >= CART || body.heads_for.is_some() || body.shut_in {
        return false;
    }
    if up == TEDDY {
        // The box's bear waits, then flies off with it.
        let rise = (body.expires_at_ms - now < 3_500).then_some(6.0);
        if let Some(own) = world.creatures.list.iter_mut().find(|c| c.view.id == body.view.id) {
            own.view.origin[2] += rise.unwrap_or(0.0);
        }
        return false;
    }
    if body.expires_at_ms - now < 11_500
        && let Some(own) = world.creatures.list.iter_mut().find(|c| c.view.id == body.view.id)
    {
        own.view.anim = CreatureAnim::Run;
    }
    let taker = world.client_ids_sorted().into_iter().find(|&id| {
        world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
            && is_prey(world, id)
            && !afterlife::is_ghost(world, id)
            && world.player(id).is_some_and(|ps| {
                flat(ps.origin, body.view.origin) < 48.0 && (ps.origin[2] + 40.0 - body.view.origin[2]).abs() < 72.0
            })
    });
    let brought = world.zombies.as_ref().and_then(|z| drone::brings(z, body.view.id));
    if taker.or(brought).is_none() {
        return false;
    }
    let kind = PowerUp::ALL[usize::from(body.view.look) % PowerUp::ALL.len()];
    diag::info!(Sim, "zombies: {} picked up", kind.title());
    play(world, tick, "zmb_powerup_grabbed", 2046, body.view.origin);
    if world.creatures.black_ops {
        effect(world, tick, "misc/fx_zombie_powerup_grab", body.view.origin);
        if kind == PowerUp::Nuke {
            effect(world, tick, "misc/fx_zombie_mini_nuke", body.view.origin);
        }
    }
    let everyone = world.client_ids_sorted();
    announce(world, tick, match kind {
        PowerUp::MaxAmmo => "zmb_vox_ann_maxammo",
        PowerUp::InstaKill => "zmb_vox_ann_instakill",
        PowerUp::DoublePoints => "zmb_vox_ann_doublepoints",
        PowerUp::Nuke => "zmb_vox_ann_nuke",
        PowerUp::Carpenter => "zmb_vox_ann_carpenter",
        PowerUp::FireSale => "zmb_vox_ann_firesale_short",
        PowerUp::DeathMachine => "zmb_vox_ann_death_machine",
        PowerUp::FreePerk => "",
        PowerUp::BonfireSale => "zmb_vox_ann_bonfiresale",
    });
    if let Some(id) = taker {
        let line = match kind {
            PowerUp::MaxAmmo => "powerup_ammo",
            PowerUp::InstaKill => "powerup_insta",
            PowerUp::DoublePoints => "powerup_double",
            PowerUp::Nuke => "powerup_nuke",
            PowerUp::Carpenter => "powerup_carp",
            PowerUp::FireSale => "powerup_firesale",
            PowerUp::DeathMachine => "powerup_minigun",
            PowerUp::FreePerk => "powerup_perk",
            PowerUp::BonfireSale => "powerup_bonfire",
        };
        say(world, tick, id, line, 100);
    }
    match kind {
        PowerUp::MaxAmmo => {
            play(world, tick, "zmb_full_ammo", 2046, body.view.origin);
            for id in everyone {
                fill_ammo(world, id, None);
            }
        }
        PowerUp::InstaKill => {
            play(world, tick, "zmb_insta_kill", 2046, body.view.origin);
            if let Some(z) = world.zombies.as_mut() {
                z.view.insta_kill_until_ms = now + EFFECT_MS;
            }
        }
        PowerUp::DoublePoints => {
            if let Some(z) = world.zombies.as_mut() {
                z.view.double_points_until_ms = now + EFFECT_MS;
            }
        }
        PowerUp::FireSale => {
            play(world, tick, "mus_fire_sale", 2046, body.view.origin);
            if let Some(mut z) = world.zombies.take() {
                z.view.fire_sale_until_ms = now + EFFECT_MS;
                show_chests(world, &z);
                world.zombies = Some(z);
            }
        }
        PowerUp::BonfireSale => {
            if let Some(mut z) = world.zombies.take() {
                z.view.bonfire_until_ms = now + EFFECT_MS;
                gateways::throw_all(world, tick, &mut z, now);
                world.zombies = Some(z);
            }
        }
        PowerUp::DeathMachine => {
            if let (Some(id), Some(mut z)) = (taker, world.zombies.take()) {
                hand_minigun(world, &mut z, id, now);
                world.zombies = Some(z);
            }
        }
        PowerUp::FreePerk => {
            if let (Some(id), Some(mut z)) = (taker, world.zombies.take()) {
                free_perk(world, &mut z, id);
                world.zombies = Some(z);
            }
        }
        PowerUp::Nuke => {
            if world.creatures.black_ops {
                nuke_marks(world, now);
            } else {
                crate::creatures::kill_zombies(world, tick, now);
            }
            let times = world.zombies.as_ref().map_or(1, |z| z.doubled(now));
            for id in everyone {
                award(world, id, 400 * times);
            }
        }
        PowerUp::Carpenter => {
            play(world, tick, "zmb_carpenter", 2046, body.view.origin);
            if let Some(mut z) = world.zombies.take() {
                let map = Arc::clone(&z.map);
                for (w, window) in map.windows.iter().enumerate() {
                    for board in 0..window.boards.len().min(8) {
                        mend(&mut z, w, board, now + 120 * board as i32);
                    }
                }
                world.zombies = Some(z);
            }
            let times = world.zombies.as_ref().map_or(1, |z| z.doubled(now));
            for id in everyone {
                award(world, id, 200 * times);
            }
        }
    }
    true
}

/// The Death Machine, for as long as it lasts.
fn hand_minigun(world: &mut FrameWorld, z: &mut Zombies, id: ClientId, now: i32) {
    if z.host_mut(id).is_none_or(|h| h.busy.is_some()) {
        return;
    }
    occupy(world, z, id, "minigun_zm", None, now);
    let held = z.host_mut(id).and_then(|h| h.busy.as_mut()).filter(|b| b.before.is_some());
    if let Some(busy) = held {
        busy.until_ms = now + EFFECT_MS;
        fill_ammo(world, id, None);
    }
}

/// One of the perks the map sells that `id` has not got.
fn free_perk(world: &mut FrameWorld, z: &mut Zombies, id: ClientId) {
    let sold: Vec<ZombiePerk> = z.map.perks.iter().map(|p| p.perk).filter(|p| !z.has(id, *p)).collect();
    if sold.is_empty() {
        return;
    }
    let perk = sold[world.combat_rng_mut().next_index(sold.len())];
    if let Some(player) = z.player_mut(id) {
        player.perks |= perk.bit();
    }
    wear_perks(world, z, id, perk == ZombiePerk::Juggernog);
    diag::info!(Sim, "zombies: client {} is given {}", id.0, perk.title());
}

/// Black Ops' nuke fells them one after another.
fn nuke_marks(world: &mut FrameWorld, now: i32) {
    let doomed: Vec<u32> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
        .filter(|c| !matches!(c.view.kind, CreatureKind::Astronaut | CreatureKind::Director))
        .filter(|c| !c.view.kind.boss())
        .map(|c| c.view.id)
        .collect();
    let mut at = now + 500;
    let mut marks = Vec::new();
    for id in doomed {
        at += 100 + world.combat_rng_mut().next_index(300) as i32;
        marks.push((at, id));
    }
    world.creatures.doomed = marks;
}

fn advance_nuke(world: &mut FrameWorld, tick: Tick, now: i32) {
    let due: Vec<u32> = world.creatures.doomed.iter().filter(|d| now >= d.0).map(|d| d.1).collect();
    if due.is_empty() {
        return;
    }
    world.creatures.doomed.retain(|d| now < d.0);
    for id in due {
        let Some(view) = world.creatures.list.iter().find(|c| c.view.id == id && c.alive()).map(|c| c.view) else {
            continue;
        };
        crate::creatures::kill_where(world, tick, now, |c| c.id == id);
        if view.kind == CreatureKind::Zombie {
            crate::creatures::sound(world, tick, &view, "evt_nuked");
        }
    }
}

/// Fills one gun, or everything carried.
pub(crate) fn fill_ammo(world: &mut FrameWorld, id: ClientId, only: Option<u32>) {
    let carried: Vec<u32> = world.player(id).map_or_else(Vec::new, |ps| {
        ps.weapons.iter().filter_map(|&w| (w > 0).then_some(w as u32)).collect()
    });
    for weapon in carried {
        if only.is_some_and(|w| w != weapon) {
            continue;
        }
        let Some(facts) = world.combat_facts_for(weapon) else {
            continue;
        };
        let (stock, clip) = (facts.max_ammo.max(facts.start_ammo), facts.clip_size.max(0));
        let stock = stock.max(guest_stock(world, weapon).unwrap_or(0));
        if let Some(ps) = world.player_mut(id) {
            crate::step::seed_ps_ammo_tables(ps, weapon, &facts, clip, clip, false, stock);
        }
        let meta = world.client_meta_mut(id);
        meta.set_ammo(weapon, clip, stock);
        meta.mirror_held_ammo(weapon);
    }
}

// ---------------------------------------------------------------------------
// Buying and using
// ---------------------------------------------------------------------------

/// What a use press goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Use {
    Door(usize),
    Gun(u32, i32, bool),
    Perk(ZombiePerk),
    Box,
    TakeGun(u32),
    TakePacked(u32),
    Pack,
    Bowie(u32),
    Trap(usize),
    Teleporter(u8),
    /// One of three pads, and what is done there.
    Pad(usize, u8),
    /// A lift, and whether it is called from the other end.
    Lift(usize, bool),
    Lander(lander::LanderUse),
    /// One of the war room's.
    Alert(usize),
    Suit,
    Hacker,
    Hack(hacker::Hack),
    /// A panel for the hacking device, without that.
    Locked,
    Minecart,
    Generator(usize),
    Tomahawk,
    Bench(benches::BenchUse),
    Escape(escape::EscapeUse),
    Reckon(reckoning::ReckonUse),
    /// What they put down.
    Gear(plan::Gear),
    Chalk(chalk::ChalkUse),
    Tank(tank::TankUse),
    Up(bus::Up),
    Portal(portals::PortalUse),
    Relic(relics::RelicUse),
    Reward(boxes::BoxUse),
    Tablet(beacons::TabletUse),
    Ascent(ascent::AscentUse),
    Mined(mined::MinedUse),
    Card(cards::CardUse),
    Heights(heights::HeightsUse),
    Trial(trials::TrialUse),
    /// Out of a robot's head, by one of its tubes.
    Tube(usize),
    /// A lift, with the key.
    Calls,
    /// Something the warden shut.
    Shut(brutus::Shut),
    Giant(giant::GiantUse),
    BusDoors(bool),
    /// One clings to them: no using anything.
    Held,
    /// Somebody's body, theirs or another's.
    Body(ClientId),
    /// A way out of one's own.
    Exit(usize),
    /// Something a ghost can shock.
    Shock,
    /// Something hidden: nothing says so.
    Secret(u16),
    Switch(usize),
    SwitchOff(usize),
    NeedsPower,
    Window(usize),
    Revive(ClientId),
}

fn wall_gun(world: &FrameWorld, name: &str) -> Option<u32> {
    let base = name.trim_end_matches("_zm");
    first_of(world, &[name, &format!("{base}_mp")])
}

fn near(ps: &playerstate_iw4::PlayerState, at: [f32; 3], reach: f32, above: f32) -> Option<f32> {
    let chest = [ps.origin[0], ps.origin[1], ps.origin[2] + 40.0];
    let d = flat(chest, at);
    if d > reach || !(-72.0..above).contains(&(at[2] - chest[2])) {
        return None;
    }
    // In front of them, unless they stand right on it.
    let yaw = ps.viewangles[1].to_radians();
    let facing = ((at[0] - chest[0]) * yaw.cos() + (at[1] - chest[1]) * yaw.sin()) / d.max(1.0);
    (d < 24.0 || facing > 0.25).then_some(d)
}

/// The knife the map sells. It is never held, only swung, so it counts even
/// where its own model did not load.
fn better_knife(world: &FrameWorld, sickle: bool) -> Option<u32> {
    let name = if sickle { "sickle_knife_zm" } else { "bowie_knife_zm" };
    world.zombie_guns.iter().find(|(gun, _)| gun == name).map(|(_, id)| *id)
}

fn find_use(world: &FrameWorld, z: &Zombies, id: ClientId) -> Option<Use> {
    if z.host.players.iter().any(|p| p.id == id && p.busy.is_some()) {
        return None;
    }
    if screechers::held(z, id) {
        return Some(Use::Held);
    }
    let hack = hacker::find(world, z, id).map(Use::Hack);
    if hack.is_some() && hacker::comes_first(world, id) {
        return hack;
    }
    let ps = world.player(id)?;
    let mut best: Option<(f32, Use)> = None;
    let mut offer = |at: [f32; 3], reach: f32, what: Use| {
        // What blocks a stair is reached from its foot.
        let above = if matches!(what, Use::Door(_)) { 110.0 } else { 72.0 };
        if let Some(d) = near(ps, at, reach, above)
            && best.is_none_or(|(b, _)| d < b)
        {
            best = Some((d, what));
        }
    };
    for (at, what) in afterlife::offers(z, id).into_iter().chain(soda::offers(z)) {
        offer(at, if what == Use::Shock { 150.0 } else { USE_REACH }, what);
    }
    // Nothing else is for a ghost.
    if z.player(id).is_some_and(|p| p.spirit > 0) {
        for (at, what) in escape::offers(z, id) {
            offer(at, 100.0, Use::Escape(what));
        }
        return best.map(|(_, what)| what);
    }
    for other in &z.view.players {
        if other.down
            && other.id != id
            && let Some(them) = world.player(other.id)
        {
            offer([them.origin[0], them.origin[1], them.origin[2] + 24.0], USE_REACH, Use::Revive(other.id));
        }
    }
    for (i, door) in z.map.doors.iter().enumerate().filter(|(i, _)| !z.view.open[*i]) {
        for &at in &door.triggers {
            offer(at, USE_REACH, if door.electric || door.local { Use::NeedsPower } else { Use::Door(i) });
        }
    }
    for (i, gun) in z.map.guns.iter().enumerate() {
        if let Some(weapon) = wall_gun(world, &gun.weapon) {
            let price = z.map.rules.wall_price(&gun.weapon);
            let ammo = if z.host.hacker.cheap.contains(&i) { price / 4 } else { price / 2 };
            let owned = ps.weapons.contains(&(weapon as i32));
            // Once; every round brings two more.
            if owned && is_mine(&gun.weapon) && z.view.black_ops {
                continue;
            }
            if !bus::within(world, z, id, gun.origin) {
                continue;
            }
            offer(bus::now_at(z, gun.origin), USE_REACH, Use::Gun(weapon, if owned { ammo } else { price }, owned));
        }
    }
    for (at, gun) in chalk::sold(z) {
        if gun == TAZER {
            if !z.host.players.iter().any(|p| p.id == id && p.tazer)
                && let Some(knife) = first_of(world, &[TAZER])
            {
                offer(at, USE_REACH, Use::Bowie(knife));
            }
        } else if let Some(weapon) = wall_gun(world, gun) {
            let price = z.map.rules.wall_price(gun);
            let owned = ps.weapons.contains(&(weapon as i32));
            offer(at, USE_REACH, Use::Gun(weapon, if owned { price / 2 } else { price }, owned));
        }
    }
    if let Some(at) = z.map.bowie
        && !z.host.players.iter().any(|p| p.id == id && p.bowie)
        && let Some(knife) = better_knife(world, z.map.sickle)
    {
        offer(at, USE_REACH, Use::Bowie(knife));
    }
    if let Some(at) = z.map.tazer
        && !z.host.players.iter().any(|p| p.id == id && p.tazer)
        && let Some(knife) = first_of(world, &[TAZER])
    {
        offer(at, USE_REACH, Use::Bowie(knife));
    }
    let lone = z.view.players.len() == 1;
    for (i, machine) in z.map.perks.iter().enumerate().filter(|(i, _)| outpost::perk_here(z, *i)) {
        if brutus::cost(z, brutus::Shut::Perk(i)).is_some() {
            continue;
        }
        let spent = lone
            && machine.perk == ZombiePerk::QuickRevive
            && z.host.players.iter().any(|p| p.id == id && p.lone_revives >= z.map.rules.lone_revives());
        // What is left where one died is no use to who plays alone.
        let vain = lone && machine.perk == ZombiePerk::Tombstone;
        if spent || vain || z.has(id, machine.perk) {
            continue;
        }
        // Quick Revive runs without power for a lone player.
        let fed = generators::feeds(z, plan::generator_of(machine.perk)) && afterlife::feeds(z, machine.perk);
        let stands = cabs::now_at(z, machine.origin);
        let runs = (fed && z.powered(machine.origin)) || (lone && machine.perk == ZombiePerk::QuickRevive);
        offer(stands, USE_REACH, if runs { Use::Perk(machine.perk) } else { Use::NeedsPower });
    }
    let pack_runs = (z.view.power && generators::all_ours(z)) || outpost::earthly(z);
    let pack = z.map.pack.filter(|_| gateways::pack_out(z) && benches::stands(z, plan::Gives::Pack)).filter(|_| z.map.relay.as_ref().and_then(|r| r.way_in).is_none_or(|door| z.view.open[door])).map(|at| cabs::now_at(z, at));
    if let (PackState::Ready { user, weapon, .. }, Some(at)) = (z.host.pack, pack)
        && user == id
    {
        offer(at, USE_REACH, Use::TakePacked(weapon));
    }
    let idle = matches!(z.host.pack, PackState::Idle);
    if let Some(at) = pack.filter(|_| idle && (!pack_runs || packable(world, z, id).is_some())) {
        offer(at, USE_REACH, if pack_runs { Use::Pack } else { Use::NeedsPower });
    }
    let chest = if matches!(z.host.box_state, BoxState::Shut) { nearest_chest(world, z, id) } else { Some(z.host.chest) };
    for (at, open) in bus::offers(z) {
        offer(at, bus::REACH, Use::BusDoors(open));
    }
    for (at, what) in giant::offers(world, z, id) {
        offer(at, giant::REACH, Use::Giant(what));
    }
    for (at, what) in brutus::offers(z) {
        offer(at, USE_REACH, Use::Shut(what));
    }
    let chest = chest.filter(|i| brutus::cost(z, brutus::Shut::Chest(*i)).is_none());
    if let Some(chest) = chest.and_then(|chest| z.map.chests.get(chest)) {
        match z.host.box_state {
            BoxState::Shut => {
                let runs = z.map.chests.iter().position(|c| std::ptr::eq(c, chest)).is_none_or(|i| generators::feeds_chest(z, i));
                offer(chest.origin, USE_REACH, if runs { Use::Box } else { Use::NeedsPower });
            }
            BoxState::Offer { user, weapon, .. } if user == id => {
                offer(chest.origin, USE_REACH, Use::TakeGun(weapon));
            }
            _ => {}
        }
    }
    for (i, trap) in z.map.traps.iter().enumerate() {
        let ready = z.host.traps.get(i).is_none_or(|(_, ready)| z.host.now_ms >= *ready);
        for at in trap.uses.iter().filter(|_| ready) {
            offer(*at, USE_REACH, if z.view.power { Use::Trap(i) } else { Use::NeedsPower });
        }
    }
    if let Some(at) = hacker::offer(z) {
        offer(at, USE_REACH, Use::Hacker);
    }
    if !hacker::has(z, id) {
        for (_, at) in diggers::panels(z) {
            offer(at, USE_REACH, Use::Locked);
        }
    }
    if let Some((at, cost)) = minecart::offer(z) {
        offer(at, 140.0, if cost.is_some() { Use::Minecart } else { Use::NeedsPower });
    }
    for (at, which) in secrets::offers(z) {
        offer(at, secrets::REACH, Use::Secret(which));
    }
    for at in vacuum::suit_offers(z, id) {
        offer(at, USE_REACH, Use::Suit);
    }
    for (at, i) in gateways::offers(z) {
        offer(at, USE_REACH, Use::Alert(i));
    }
    for (at, i, call) in lifts::offers(z) {
        // From anywhere aboard.
        let rides = matches!(z.map.lifts[i].kind, plan::LiftKind::Deck(d) if z.player(id).is_some_and(|p| p.deck == d + 1));
        let at = if rides { ps.origin } else { at };
        offer(at, USE_REACH, Use::Lift(i, call));
    }
    for (at, what) in lander::offers(z) {
        offer(at, USE_REACH, what.map_or(Use::NeedsPower, Use::Lander));
    }
    if let Some(relay) = &z.map.relay {
        let host = &z.host.relay;
        let resting = host.trip.is_some() || z.host.now_ms < host.busy_until_ms;
        for (i, pad) in relay.pads.iter().enumerate() {
            let linked = host.linked.get(i).copied().unwrap_or(false);
            match () {
                () if !z.view.power => offer(*pad, 100.0, Use::NeedsPower),
                () if host.timing.is_some() => {}
                () if resting => offer(*pad, 100.0, Use::Pad(i, 3)),
                () => offer(*pad, 100.0, Use::Pad(i, if linked { 4 } else { 0 })),
            }
        }
        if let Some((i, _)) = host.timing {
            offer(relay.core, 130.0, Use::Pad(i, 1));
        }
    }
    if let Some(gate) = &z.map.teleporter {
        // The mainframe hangs in reach above the lobby's round plate.
        let mainframe = [gate.mainframe[0], gate.mainframe[1], gate.mainframe[2] - 40.0];
        match z.host.gate {
            _ if !z.view.power => offer(gate.pad, USE_REACH, Use::NeedsPower),
            Gate::Unlinked => offer(gate.pad, USE_REACH, Use::Teleporter(0)),
            Gate::PadPressed => offer(mainframe, 110.0, Use::Teleporter(1)),
            Gate::Linked => offer(gate.pad, USE_REACH, Use::Teleporter(2)),
            Gate::Cooling { .. } => offer(gate.pad, USE_REACH, Use::Teleporter(3)),
            Gate::Riding { .. } => {}
        }
    }
    if let Some(at) = wolves::offers(world, z, id) {
        offer(at, 100.0, Use::Tomahawk);
    }
    for (at, reach, what) in benches::offers(world, z, id) {
        offer(at, reach, Use::Bench(what));
    }
    for (at, reach, what) in portals::offers(z) {
        offer(at, reach, Use::Portal(what));
    }
    for (at, reach, what) in relics::offers(z, id) {
        offer(at, reach, Use::Relic(what));
    }
    for (at, reach, what) in heights::offers(z, id) {
        offer(at, reach, Use::Heights(what));
    }
    for (at, reach, what) in mined::offers(world, z, id) {
        offer(at, reach, Use::Mined(what));
    }
    for (at, reach, what) in cards::offers(z) {
        offer(at, reach, Use::Card(what));
    }
    for (at, reach, what) in ascent::offers(world, z, id) {
        offer(at, reach, Use::Ascent(what));
    }
    if let Some((at, reach, what)) = beacons::offers(z, id) {
        offer(at, reach, Use::Tablet(what));
    }
    for (at, reach, what) in boxes::offers(z, id) {
        offer(at, reach, Use::Reward(what));
    }
    for (at, reach, what) in trials::offers(world, z, id) {
        offer(at, reach, Use::Trial(what));
    }
    for (at, tube) in robots::offers(z, id) {
        offer(at, USE_REACH, Use::Tube(tube));
    }
    for (at, reach, what) in tank::offers(world, z, id) {
        offer(at, reach, Use::Tank(what));
    }
    for (at, reach, way) in bus::ways_up(world, z, id) {
        offer(at, reach, Use::Up(way));
    }
    for (at, reach, what) in chalk::offers(z, id) {
        offer(at, reach, Use::Chalk(what));
    }
    for at in cabs::offers(z, id) {
        offer(at, USE_REACH, Use::Calls);
    }
    if let Some((at, reach, what)) = gear::offers(z, id) {
        offer(at, reach, Use::Gear(what));
    }
    for (at, what) in reckoning::offers(z, id) {
        offer(at, 90.0, Use::Reckon(what));
    }
    for (at, what) in escape::offers(z, id) {
        offer(at, 100.0, Use::Escape(what));
    }
    for (at, i) in generators::offers(z) {
        offer(at, 130.0, Use::Generator(i));
    }
    let built = benches::stands(z, plan::Gives::Power);
    for (i, switch) in z.map.switches.iter().enumerate().filter(|(i, _)| built && !z.host.switches[*i]) {
        offer(switch.origin, USE_REACH, Use::Switch(i));
    }
    if spire::turns_off(z) {
        for (i, switch) in z.map.switches.iter().enumerate().filter(|(i, _)| z.host.switches[*i]) {
            offer(switch.origin, USE_REACH, Use::SwitchOff(i));
        }
    }
    for (i, window) in z.map.windows.iter().enumerate() {
        let whole = ((1u16 << window.boards.len().min(8)) - 1) as u8;
        if z.view.boards[i] != whole {
            let at = [window.inside[0], window.inside[1], window.inside[2] + 40.0];
            offer(at, 76.0, Use::Window(i));
        }
    }
    best.map(|(_, what)| what).or(hack)
}

fn hint_of(z: &Zombies, what: Use, tazer: Option<u32>) -> ZombieHint {
    match what {
        Use::Body(player) => ZombieHint::Revive { player },
        Use::Exit(_) => ZombieHint::Lift { cost: 0, what: 12 },
        Use::Shock => ZombieHint::Lift { cost: 0, what: 11 },
        Use::Door(i) => {
            let door = &z.map.doors[i];
            if door.debris {
                ZombieHint::Debris { cost: door.cost }
            } else {
                ZombieHint::Door { cost: door.cost }
            }
        }
        Use::Gun(weapon, cost, true) => ZombieHint::Ammo { weapon, cost },
        Use::Gun(weapon, cost, false) => ZombieHint::Gun { weapon, cost },
        Use::Perk(perk) => ZombieHint::Perk { perk: perk as u8, cost: perk_cost(z, perk) },
        Use::Box => ZombieHint::Box { cost: box_cost(z) },
        Use::TakeGun(weapon) | Use::TakePacked(weapon) => ZombieHint::TakeGun { weapon },
        Use::Bowie(weapon) => {
            let tazer = tazer == Some(weapon);
            ZombieHint::Gun { weapon, cost: if tazer { TAZER_COST } else { BOWIE_COST } }
        }
        Use::Pack => ZombieHint::Pack { cost: pack_cost(z) },
        Use::Switch(_) => ZombieHint::Power,
        Use::SwitchOff(_) => ZombieHint::Lift { cost: 0, what: 93 },
        Use::NeedsPower => ZombieHint::NeedsPower,
        Use::Window(_) => ZombieHint::Repair,
        Use::Revive(player) => ZombieHint::Revive { player },
        Use::Trap(i) => ZombieHint::Trap { cost: z.map.traps[i].cost, kind: z.map.traps[i].kind as u8 },
        Use::Teleporter(step) | Use::Pad(_, step) => ZombieHint::Teleporter { step },
        Use::Alert(_) => ZombieHint::Alert,
        Use::Suit => ZombieHint::Suit,
        Use::Hacker => ZombieHint::Hacker,
        Use::Hack(_) | Use::Bench(_) | Use::Locked => ZombieHint::Hack { cost: 0, what: 255, done: 0 },
        Use::Secret(_) => ZombieHint::NeedsPower,
        Use::Minecart => ZombieHint::Lift { cost: z.map.minecart.as_ref().map_or(0, |c| c.cost), what: 8 },
        Use::Lander(what) => lander::hint(what),
        Use::Escape(what) => what.hint(),
        Use::Giant(what) => what.hint(),
        Use::Held => ZombieHint::Lift { cost: 0, what: 27 },
        Use::BusDoors(open) => ZombieHint::Lift { cost: 0, what: 25 + u8::from(open) },
        Use::Shut(what) => ZombieHint::Lift { cost: brutus::cost(z, what).unwrap_or(0), what: 20 },
        Use::Tomahawk => ZombieHint::Lift { cost: 0, what: 10 },
        Use::Reckon(what) => what.hint(),
        Use::Chalk(what) => what.hint(z),
        Use::Tank(what) => what.hint(),
        Use::Up(_) => ZombieHint::Lift { cost: 0, what: 94 },
        Use::Relic(relics::RelicUse::Gun(_, body)) => ZombieHint::TakeGun { weapon: relics::gun_of(z, body) },
        Use::Relic(what) => what.hint(),
        Use::Portal(what) => what.hint(),
        Use::Trial(what) => what.hint(),
        Use::Tablet(what) => what.hint(),
        Use::Ascent(what) => what.hint(),
        Use::Mined(what) => what.hint(),
        Use::Card(what) => what.hint(),
        Use::Heights(what) => what.hint(),
        Use::Reward(what) => boxes::hint(z, ClientId(u32::MAX), what),
        Use::Tube(_) => ZombieHint::Lift { cost: 0, what: 55 },
        Use::Calls => ZombieHint::Lift { cost: 0, what: 32 },
        Use::Gear(what) => ZombieHint::Lift { cost: 0, what: 33 + what as u8 },
        Use::Generator(_) => ZombieHint::Lift { cost: generators::cost(z), what: 9 },
        Use::Lift(i, call) => {
            let zip = z.map.lifts[i].kind == plan::LiftKind::Zip;
            let cost = lifts::cost(z, i, call);
            if matches!(z.map.lifts[i].kind, plan::LiftKind::Deck(_)) {
                return ZombieHint::Lift { cost, what: if call { 14 } else { 13 } };
            }
            let what = match (zip, call) {
                (true, true) if cost == 0 => 2,
                (true, _) => 1,
                (false, true) => 3,
                (false, false) => 0,
            };
            ZombieHint::Lift { cost, what }
        }
    }
}

fn pack_cost(z: &Zombies) -> i32 {
    if z.host.now_ms < z.view.bonfire_until_ms { 1_000 } else { PACK_COST }
}

fn box_cost(z: &Zombies) -> i32 {
    if z.host.now_ms < z.view.fire_sale_until_ms { 10 } else { 950 }
}

/// Quick Revive is cheap for a lone player.
fn perk_cost(z: &Zombies, perk: ZombiePerk) -> i32 {
    if perk == ZombiePerk::QuickRevive && z.view.players.len() == 1 { 500 } else { perk.cost() }
}

fn pay(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, cost: i32) -> bool {
    let origin = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let Some(player) = z.player_mut(id) else {
        return false;
    };
    let can = player.points >= cost;
    if can {
        player.points -= cost;
    }
    play(world, tick, if can { "zmb_cha_ching" } else { "zmb_no_cha_ching" }, 2046, origin);
    if !can {
        say(world, tick, id, "nomoney", 100);
    }
    can
}

/// The guns `id` has, the first had first: no grenades, shields or knives.
fn guns_of(world: &FrameWorld, id: ClientId) -> Vec<u32> {
    let all = world.player(id).map_or_else(Vec::new, |ps| ps.weapons.to_vec());
    all.into_iter()
        .filter(|w| *w > 0)
        .map(|w| w as u32)
        .filter(|w| world.combat_facts_for(*w).is_some_and(|f| f.inventory_type == 0 && f.clip_size > 0))
        .filter(|w| !world.equipment_facts_for(*w).is_some_and(|e| e.is_offhand()))
        .collect()
}

/// Without Mule Kick (any more) what it was good for is gone: the last gun.
fn without_kick(world: &mut FrameWorld, z: &mut Zombies, id: ClientId) {
    let (has, room) = (z.has(id, ZombiePerk::MuleKick), z.room(id));
    let down = z.player(id).is_none_or(|p| p.down) || cards::sells_forever(z);
    let Some(host) = z.host_mut(id) else {
        return;
    };
    if has || down || !std::mem::replace(&mut host.kicked, false) {
        host.kicked |= has;
        return;
    }
    for weapon in guns_of(world, id).into_iter().skip(room) {
        diag::info!(Sim, "zombies: client {} loses {} with Mule Kick", id.0, world.weapon_script_name(weapon));
        crate::item::lose_weapon(world, id, weapon);
    }
}

/// Puts a gun in `id`'s hands: beside the first, or in place of the one held.
/// `room` is how many guns `id` can carry.
fn hand_gun(world: &mut FrameWorld, tick: Tick, id: ClientId, weapon: u32, room: usize) {
    if world.creatures.black_ops {
        let who = who(world, id);
        let name = world.weapon_script_name(weapon);
        let line = match name.split('_').next() {
            // Each of their guns has a name to be spoken of by.
            Some(stem) if world.creatures.black_ops_2 && !name.contains("upgraded") => format!("wpck_{stem}"),
            _ => gun_line(name, who).to_owned(),
        };
        say(world, tick, id, &line, 100);
    }
    if world.creatures.black_ops && is_mine(world.weapon_script_name(weapon)) {
        hand_claymores(world, id, weapon);
        return;
    }
    let guns = guns_of(world, id).len();
    crate::step::give_weapon_beside(world, tick, id, weapon, guns < room);
    fill_ammo(world, id, Some(weapon));
    let carried: Vec<String> = world.player(id).map_or_else(Vec::new, |ps| {
        ps.weapons.iter().filter(|&&w| w > 0).map(|&w| world.weapon_script_name(w as u32).to_owned()).collect()
    });
    diag::info!(Sim, "zombies: client {} had {guns} guns, now carries {}", id.0, carried.join(", "));
}

/// Two mines on the fourth action slot, as Black Ops has them.
fn hand_claymores(world: &mut FrameWorld, id: ClientId, weapon: u32) {
    let Some(facts) = world.combat_facts_for(weapon) else {
        return;
    };
    let Some(ps) = world.player_mut(id) else {
        return;
    };
    crate::world::inventory_add_weapon(ps, weapon, false);
    ps.action_slot_type[3] = 1;
    ps.action_slot_param[3] = weapon as i32;
    crate::step::seed_ps_ammo_tables(ps, weapon, &facts, 2, 2, false, 0);
    world.client_meta_mut(id).set_ammo(weapon, 2, 0);
}

/// Everyone who bought mines gets two for the new round.
fn refill_claymores(world: &mut FrameWorld) {
    if !world.creatures.black_ops {
        return;
    }
    for (id, _) in world.players_on_foot() {
        let mine = world.player(id).and_then(|ps| {
            ps.weapons.iter().map(|w| *w as u32).find(|w| *w > 0 && is_mine(world.weapon_script_name(*w)))
        });
        if let Some(weapon) = mine {
            hand_claymores(world, id, weapon);
        }
    }
}

/// A mine set down from the fourth action slot.
pub fn is_mine(weapon: &str) -> bool {
    ["claymore", "mine_bouncing_betty", "spikemore"].iter().any(|name| weapon.starts_with(name))
}

fn use_it(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, what: Use, now: i32) {
    let map = Arc::clone(&z.map);
    match what {
        Use::Suit => vacuum::put_on(world, tick, z, id),
        Use::Hacker => hacker::take(world, tick, z, id),
        Use::Secret(which) => secrets::use_it(world, tick, z, id, which, now),
        Use::Minecart => minecart::use_it(world, tick, z, id, now),
        Use::Exit(exit) => afterlife::leave_by(world, tick, z, id, exit),
        Use::Body(_) | Use::Shock => {}
        Use::Door(i) => {
            if pay(world, tick, z, id, map.doors[i].cost) {
                diag::info!(Sim, "zombies: client {} opens door {i}", id.0);
                open_door(world, tick, z, i, now);
            }
        }
        Use::Gun(weapon, cost, owned) => {
            if pay(world, tick, z, id, cost) {
                show_sold(world, z, id, Some(weapon), now);
                if owned {
                    fill_ammo(world, id, Some(weapon));
                } else {
                    hand_gun(world, tick, id, weapon, z.room(id));
                    if world.weapon_script_name(weapon).starts_with("kar98k_scoped_zombie")
                        && let Some(i) = map.doors.iter().position(|d| d.target == plan::CABINET)
                    {
                        open_door(world, tick, z, i, now);
                    }
                }
            }
        }
        Use::Perk(perk) => {
            let cost = perk_cost(z, perk);
            if !pay(world, tick, z, id, cost) {
                return;
            }
            diag::info!(Sim, "zombies: client {} drinks {}", id.0, perk.title());
            let black_ops = z.map.rules.black_ops();
            if !black_ops && let Some(player) = z.player_mut(id) {
                player.perks |= perk.bit();
            }
            if perk == ZombiePerk::QuickRevive
                && z.view.players.len() == 1
                && let Some(host) = z.host_mut(id)
            {
                host.lone_revives = host.lone_revives.saturating_add(1);
            }
            let origin = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            let sting = match perk {
                ZombiePerk::Juggernog => "mus_perks_jugganog_sting",
                ZombiePerk::SpeedCola => "mus_perks_speed_sting",
                ZombiePerk::QuickRevive => "mus_perks_revive_sting",
                ZombiePerk::DoubleTap => "mus_perks_doubletap_sting",
                ZombiePerk::PhdFlopper => "mus_perks_phd_sting",
                ZombiePerk::StaminUp => "mus_perks_stamin_sting",
                ZombiePerk::Deadshot => "mus_perks_deadshot_sting",
                ZombiePerk::MuleKick => "mus_perks_mulekick_sting",
                ZombiePerk::Tombstone => "mus_perks_tombstone_sting",
                ZombiePerk::WhosWho => "mus_perks_whoswho_sting",
                ZombiePerk::ElectricCherry => "mus_perks_cherry_sting",
                ZombiePerk::VultureAid => "mus_perks_vulture_sting",
            };
            play(world, tick, "evt_perk_bottle_open", 2046, origin);
            play(world, tick, sting, 2046, origin);
            let line = match perk {
                ZombiePerk::Juggernog => "perk_jugga",
                ZombiePerk::SpeedCola => "perk_speed",
                ZombiePerk::QuickRevive => "perk_revive",
                ZombiePerk::DoubleTap => "perk_doubletap",
                ZombiePerk::PhdFlopper => "perk_phd",
                ZombiePerk::StaminUp => "perk_stamine",
                ZombiePerk::Deadshot => "perk_deadshot",
                ZombiePerk::MuleKick => "perk_arsenal",
                ZombiePerk::Tombstone => "perk_tombstone",
                ZombiePerk::WhosWho => "perk_chugabud",
                ZombiePerk::ElectricCherry => "perk_cherry",
                ZombiePerk::VultureAid => "perk_vulture",
            };
            say(world, tick, id, line, 100);
            if black_ops {
                let bottle = match perk {
                    ZombiePerk::Juggernog => "zombie_perk_bottle_jugg",
                    ZombiePerk::SpeedCola => "zombie_perk_bottle_sleight",
                    ZombiePerk::QuickRevive => "zombie_perk_bottle_revive",
                    ZombiePerk::DoubleTap => "zombie_perk_bottle_doubletap",
                    ZombiePerk::PhdFlopper => "zombie_perk_bottle_nuke",
                    ZombiePerk::StaminUp => "zombie_perk_bottle_marathon",
                    ZombiePerk::Tombstone => "zombie_perk_bottle_tombstone",
                    ZombiePerk::WhosWho => "zombie_perk_bottle_whoswho",
                    ZombiePerk::ElectricCherry => "zombie_perk_bottle_cherry",
                    ZombiePerk::VultureAid => "zombie_perk_bottle_vulture",
                    ZombiePerk::Deadshot => "zombie_perk_bottle_deadshot",
                    ZombiePerk::MuleKick => "zombie_perk_bottle_additionalprimaryweapon",
                };
                occupy(world, z, id, bottle, Some(perk), now);
            } else {
                wear_perks(world, z, id, true);
            }
        }
        Use::Box => {
            let cost = box_cost(z);
            if pay(world, tick, z, id, cost) {
                z.host.box_paid = cost;
                if z.map.rules.black_ops() {
                    // The nearest one, in a sale.
                    if let Some(chest) = nearest_chest(world, z, id) {
                        z.host.chest_home.get_or_insert(z.host.chest);
                        z.host.chest = chest;
                    }
                }
                z.host.chest_uses = z.host.chest_uses.saturating_add(1);
                z.host.box_state = BoxState::Rolling { user: id, until_ms: now + BOX_ROLL_MS, next_ms: now };
                let chest = &map.chests[z.host.chest];
                play(world, tick, "zmb_box_open", 2046, chest.origin);
                play(world, tick, "zmb_music_box", 2046, chest.origin);
                move_lid(z, now, true);
            }
        }
        Use::TakeGun(weapon) => {
            hand_gun(world, tick, id, weapon, z.room(id));
            shut_box(world, tick, z, now);
        }
        Use::TakePacked(weapon) => {
            pack_shows(world, z, None);
            z.host.pack = PackState::Idle;
            hand_gun(world, tick, id, weapon, z.room(id));
            if z.map.rules.black_ops_2() {
                // As matches number camos: Dead Man's Hand, Afterlife,
                // Roxann and Pack-a-Punch.
                let camo = match z.map.name.as_str() {
                    "zm_prison" => 120,
                    "zm_buried" => 124,
                    "zm_tomb" => 125,
                    _ => 119,
                };
                world.client_meta_mut(id).set_camo(weapon, camo);
            }
        }
        Use::Pack => pack_gun(world, tick, z, id),
        Use::Bowie(knife) => {
            let tazer = first_of(world, &[TAZER]) == Some(knife);
            if pay(world, tick, z, id, if tazer { TAZER_COST } else { BOWIE_COST }) {
                if !tazer {
                    show_sold(world, z, id, None, now);
                }
                if let Some(host) = z.host_mut(id) {
                    host.bowie = true;
                    host.tazer |= tazer;
                }
                if z.map.rules.black_ops_2() {
                    let flourish = if tazer { "zombie_tazer_flourish" } else { "zombie_bowie_flourish" };
                    occupy(world, z, id, flourish, None, now);
                }
                say(world, tick, id, "wpck_bowie", 100);
                // Its flourish shows no hands here, so it is simply theirs.
                let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
                play(world, tick, "zmb_bowie_flourish_start", 2046, at);
            }
        }
        // Held, not pressed: `benches::hold`.
        Use::Bench(_) => {}
        Use::Alert(i) => gateways::throw(world, tick, z, i, now),
        Use::Lift(i, call) => lifts::use_it(world, tick, z, id, i, call, now),
        Use::Lander(what) => lander::use_it(world, tick, z, id, what, now),
        Use::Escape(what) => escape::use_it(world, tick, z, id, what, now),
        Use::Reckon(what) => reckoning::use_it(world, tick, z, id, what, now),
        Use::Gear(_) => gear::pick_up(world, tick, z, id),
        Use::Chalk(what) => chalk::use_it(world, tick, z, id, what, now),
        Use::Tank(what) => tank::use_it(world, tick, z, id, what),
        Use::Up(way) => bus::climb_up(world, tick, z, id, way),
        Use::Portal(what) => portals::use_it(world, tick, z, id, what, now),
        Use::Relic(what) => relics::use_it(world, tick, z, id, what, now),
        Use::Trial(what) => trials::use_it(world, tick, z, id, what, now),
        Use::Reward(what) => boxes::use_it(world, tick, z, id, what, now),
        Use::Tablet(what) => beacons::use_it(world, tick, z, id, what, now),
        Use::Ascent(what) => ascent::use_it(world, tick, z, id, what, now),
        Use::Mined(what) => mined::use_it(world, tick, z, id, what, now),
        Use::Card(what) => cards::use_it(world, tick, z, id, what, now),
        Use::Heights(what) => heights::use_it(world, tick, z, id, what, now),
        Use::Tube(tube) => robots::leaves(world, tick, z, id, tube, now),
        Use::Calls => {
            if let Some(at) = world.player(id).map(|ps| ps.origin) {
                let comes = cabs::call(z, at, now);
                play(world, tick, if comes { "zmb_elevator_ding" } else { "zmb_no_cha_ching" }, 2046, at);
                diag::info!(Sim, "zombies: client {} calls a lift, {comes}", id.0);
            }
        }
        Use::Shut(what) => brutus::open(world, tick, z, id, what),
        Use::Giant(what) => giant::use_it(world, tick, z, id, what, now),
        Use::Held => {}
        Use::BusDoors(_) => bus::work_doors(world, tick, z, now),
        Use::Tomahawk => wolves::take(world, tick, z, id),
        Use::Generator(i) => generators::start(world, tick, z, id, i, now),
        Use::Trap(i) => {
            let trap = &map.traps[i];
            if pay(world, tick, z, id, trap.cost) {
                z.host.traps.resize(map.traps.len(), (0, 0));
                z.host.traps[i] = (now + trap.lasts_ms, now + trap.lasts_ms + trap.rests_ms);
                let at = trap.uses.first().copied().unwrap_or(trap.origin);
                let start = match trap.kind {
                    TrapKind::Fire => "zmb_firetrap_start",
                    TrapKind::Electric => "zmb_elec_start",
                    TrapKind::Flogger => "motor_start_left",
                    _ => "zmb_trap_activate",
                };
                play(world, tick, start, 2046, at);
                if jail_traps::is_mine(trap.kind) {
                    jail_traps::start(world, tick, z, i);
                }
                throw_levers(world, tick, z, i, true, now);
                diag::info!(Sim, "zombies: trap {i} on");
            }
        }
        Use::Teleporter(step) => {
            let Some(gate) = &map.teleporter else {
                return;
            };
            match step {
                0 => {
                    play(world, tick, "evt_teleporter_activate_start", 2046, gate.pad);
                    z.host.gate = Gate::PadPressed;
                }
                1 => {
                    play(world, tick, "evt_teleporter_activate_finish", 2046, gate.mainframe);
                    z.host.gate = Gate::Linked;
                    show_cables(world, z);
                }
                2 => {
                    play(world, tick, "evt_teleporter_go", 2046, gate.pad);
                    effect(world, tick, "maps/zombie/fx_transporter_start", gate.pad);
                    effect(world, tick, "maps/zombie/fx_transporter_beam", gate.pad);
                    z.host.gate =
                        Gate::Riding { next: Stop::Between(Place::Upstairs), at_ms: now + 1_800, riders: Vec::new() };
                }
                _ => {}
            }
        }
        Use::Pad(pad, step) => use_pad(world, tick, z, id, pad, step, now),
        Use::SwitchOff(i) => {
            z.host.switches[i] = false;
            z.view.power = false;
            let switch = &map.switches[i];
            play(world, tick, "zmb_switch_flip", 2046, switch.origin);
            if let Some(piece) = switch.lever.clone() {
                z.host.moves.push(Move { piece, start_ms: now, lasts_ms: 300, kind: MoveKind::Shut });
            }
            diag::info!(Sim, "zombies: switch {i} thrown back, no power");
        }
        Use::Switch(i) => {
            z.host.switches[i] = true;
            z.view.power = z.host.switches.iter().all(|on| *on);
            let switch = &map.switches[i];
            play(world, tick, "zmb_switch_flip", 2046, switch.origin);
            play(world, tick, "zmb_turn_on", 2046, switch.origin);
            if let Some(piece) = switch.lever.clone() {
                z.host.moves.push(Move { piece, start_ms: now, lasts_ms: 300, kind: MoveKind::Open });
            }
            diag::info!(Sim, "zombies: switch {i} thrown, power {}", z.view.power);
            if z.view.power {
                for i in 0..map.doors.len() {
                    if map.doors[i].electric {
                        open_door(world, tick, z, i, now);
                    }
                }
            }
        }
        Use::Window(_) | Use::Revive(_) | Use::NeedsPower | Use::Hack(_) | Use::Locked => {}
    }
}

/// The name of the gun in hand if the machine would take it.
fn packable(world: &FrameWorld, z: &Zombies, id: ClientId) -> Option<(u32, String)> {
    let held = world.player(id).map(|ps| ps.weapon).filter(|w| *w != 0)?;
    // The map's own name for it, or else the multiplayer gun's.
    let name = world
        .zombie_guns
        .iter()
        .find(|(_, id)| *id == held)
        .map_or_else(|| world.weapon_script_name(held).to_owned(), |(name, _)| name.clone());
    let packed = z.host.players.iter().any(|p| p.id == id && p.packed.contains(&held));
    (!packed && !name.contains("_upgraded") && name.contains('_')).then_some((held, name))
}

fn pack_gun(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    let Some((held, name)) = packable(world, z, id) else {
        return;
    };
    if !pay(world, tick, z, id, pack_cost(z)) {
        return;
    }
    let base = name.trim_end_matches("_zm").trim_end_matches("_mp");
    // Three upgrades are filed under another name.
    let other = match base {
        "scar_h_eotech" => "mk_scar_h",
        "aug_acog" => "aug_acog_mk",
        "m16_gl" | "m16" => "gl_m16",
        "m1911dw" => "m1911",
        _ => base,
    };
    let better = first_of(
        world,
        &[
            &format!("{base}_upgraded_zm"),
            &format!("{other}_upgraded_zm"),
            &format!("{base}_gl_upgraded_zm"),
        ],
    );
    match better {
        Some(better) if z.map.rules.black_ops() => {
            crate::item::take_held_weapon(world, tick, id);
            occupy(world, z, id, "zombie_knuckle_crack", None, now_of(z));
            z.host.pack = PackState::Working { user: id, until_ms: now_of(z) + 3_850, weapon: better };
        }
        Some(better) => {
            crate::step::give_weapon_beside(world, tick, id, better, false);
            fill_ammo(world, id, Some(better));
        }
        None => {
            if let Some(host) = z.host_mut(id) {
                host.packed.push(held);
            }
            fill_ammo(world, id, Some(held));
        }
    }
    let origin = cabs::now_at(z, z.map.pack.unwrap_or_default());
    play(world, tick, "zmb_perks_packa_upgrade", 2046, origin);
    say(world, tick, id, "wpck_upgrade_wait", 100);
    diag::info!(Sim, "zombies: client {} upgrades {name}", id.0);
}

/// The body's share of the perks owned.
fn wear_perks(world: &mut FrameWorld, z: &Zombies, id: ClientId, heal: bool) {
    let most = if z.has(id, ZombiePerk::Juggernog) { z.map.rules.juggernog_health() } else { PLAYER_HEALTH };
    let quick = z.has(id, ZombiePerk::SpeedCola);
    if let Some(ps) = world.player_mut(id) {
        if z.map.rules.black_ops() {
            if z.has(id, ZombiePerk::DoubleTap) {
                ps.perks[0] |= crate::PERK_ROF;
            } else {
                ps.perks[0] &= !crate::PERK_ROF;
            }
            for (perk, bit) in [
                (ZombiePerk::StaminUp, movement_iw4::PERK_MARATHON),
                (ZombiePerk::Deadshot, weapon_iw4::PERK_BULLETACCURACY),
            ] {
                if z.has(id, perk) {
                    ps.perks[0] |= bit;
                } else {
                    ps.perks[0] &= !bit;
                }
            }
            let quicker = if z.has(id, ZombiePerk::StaminUp) { 1.07 } else { 1.0 };
            ps.move_speed_scale_multiplier = quicker * haunt::pace(z, id) * screechers::pace(z, id);
        }
        ps.max_health = most;
        ps.health = if heal { most } else { ps.health.min(most) };
        if quick {
            ps.perks[0] |= crate::PERK_FASTRELOAD;
        } else {
            ps.perks[0] &= !crate::PERK_FASTRELOAD;
        }
    }
}

/// Puts `name` in `id`'s hands until its raise is over.
fn occupy(world: &mut FrameWorld, z: &mut Zombies, id: ClientId, name: &str, perk: Option<ZombiePerk>, now: i32) {
    let held = first_of(world, &[name]).and_then(|weapon| crate::item::hold_for_now(world, id, weapon));
    if held.is_none() {
        diag::info!(Sim, "zombies: {name} cannot be held");
    }
    let lasts = held.as_ref().map_or(0, |(_, ms)| *ms);
    if let Some(host) = z.host_mut(id) {
        host.busy = Some(Busy { before: held.map(|(before, _)| before), until_ms: now + lasts, perk });
    }
}

fn advance_busy(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let ids: Vec<ClientId> = z.host.players.iter().map(|p| p.id).collect();
    for id in ids {
        let up = z.view.players.iter().any(|p| p.id == id && !p.down);
        let Some(busy) = z.host_mut(id).and_then(|h| h.busy.take_if(|b| now >= b.until_ms || !up)) else {
            continue;
        };
        if let Some(before) = &busy.before {
            crate::item::put_away(world, id, before);
        }
        let Some(perk) = busy.perk.filter(|_| up) else {
            continue;
        };
        if let Some(player) = z.player_mut(id) {
            player.perks |= perk.bit();
        }
        wear_perks(world, z, id, perk == ZombiePerk::Juggernog);
    }
}

/// Plays one of the map's effects at `at` for everyone.
/// A spikemore has gone off.
pub(crate) fn speared(world: &mut FrameWorld, tick: Tick, at: [f32; 3], by: ClientId, struck: usize) {
    diag::info!(Sim, "zombies: a spikemore strikes {struck}");
    effect(world, tick, "maps/zombie_temple/fx_ztem_spikemore", at);
    play(world, tick, "wpn_spikemore_exp", 2046, at);
    play(world, tick, "wpn_spikemore_impact", 2046, at);
    if struck > 0 {
        say(world, tick, by, "kill_spikemore", 75);
    }
}

pub(crate) fn effect(world: &mut FrameWorld, tick: Tick, name: &str, at: [f32; 3]) {
    effect_facing(world, tick, name, at, [0.0, 0.0, 1.0]);
}

fn effect_facing(world: &mut FrameWorld, tick: Tick, name: &str, at: [f32; 3], direction: [f32; 3]) {
    let event_parm = i32::from(world.effect_name_index(name));
    world.push_entity_event(
        tick,
        crate::EventAudience::All,
        entity_iw4::EntityEventKind::PLAY_FX,
        crate::EntityEventPayload {
            number: i32::from(trace_iw4::ENTITYNUM_WORLD),
            event_parm,
            origin: at,
            direction,
            ..Default::default()
        },
    );
}

fn show_cables(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    let lit = matches!(z.host.gate, Gate::Linked | Gate::Riding { .. });
    for (i, cable) in map.teleporter.iter().flat_map(|t| t.cables.iter().enumerate()) {
        if let Some(cable) = cable {
            place(world, cable, if (i == 1) == lit { cable.origin } else { sunk(cable) }, cable.angles);
        }
    }
}

/// The switches of trap `i`, down while it runs and rests.
fn throw_levers(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, i: usize, down: bool, now: i32) {
    let map = Arc::clone(&z.map);
    z.host.trap_levers.resize(map.traps.len(), false);
    z.host.trap_levers[i] = down;
    for piece in &map.traps[i].levers {
        play(world, tick, "amb_sparks_l_b", 2046, piece.origin);
        let kind = if down { MoveKind::Open } else { MoveKind::Shut };
        z.host.moves.push(Move { piece: piece.clone(), start_ms: now, lasts_ms: 500, kind });
    }
}

/// How far the log has turned `at` seconds into its `whole` seconds: it
/// gathers speed for six, and loses it over the last six.
fn log_turn(at: f32, whole: f32) -> f32 {
    const RAMP: f32 = 6.0;
    let total = 14_040.0;
    let speed = total / (whole - RAMP);
    if at < RAMP {
        speed * at * at / (2.0 * RAMP)
    } else if at < whole - RAMP {
        speed * (at - RAMP / 2.0)
    } else {
        total - speed * (whole - at).max(0.0).powi(2) / (2.0 * RAMP)
    }
}

/// The log goes round and round; whatever is under it is thrown.
fn advance_log(world: &mut FrameWorld, tick: Tick, trap: &plan::Trap, left_ms: i32, now: i32, players: &[(ClientId, [f32; 3])]) {
    let whole = trap.lasts_ms as f32 / 1_000.0;
    let at = whole - left_ms as f32 / 1_000.0;
    let (turn, before) = (log_turn(at, whole), log_turn((at - 0.05).max(0.0), whole));
    for piece in &trap.blades {
        place(world, piece, piece.origin, [piece.angles[0] - turn.rem_euclid(360.0), piece.angles[1], piece.angles[2]]);
    }
    if (turn / 180.0).floor() > (before / 180.0).floor() {
        play(world, tick, "blade_right", 2046, trap.origin);
    }
    // Barely moving, it only gets in the way.
    if turn - before < 4.0 {
        return;
    }
    crate::creatures::kill_where(world, tick, now, |c| trap.holds(c.origin));
    if now % 200 == 0 {
        for (id, at) in players {
            if trap.holds([at[0], at[1], at[2] + 10.0]) {
                crate::map_pieces::burn(world, tick, *id, 75);
            }
        }
    }
}

fn advance_traps(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    for i in 0..z.host.traps.len() {
        if now >= z.host.traps[i].1 && z.host.trap_levers.get(i).copied().unwrap_or(false) {
            throw_levers(world, tick, z, i, false, now);
            if jail_traps::is_mine(z.map.traps[i].kind) {
                jail_traps::ready(world, tick, z, i);
            }
        }
    }
    for i in 0..z.host.traps.len() {
        if !jail_traps::is_mine(z.map.traps[i].kind) {
            continue;
        }
        let left = z.host.traps[i].0 - now;
        if left > 0 {
            jail_traps::run(world, tick, z, i, left, now);
        } else if left > -(crate::MATCH_TICK_MS as i32) && z.host.traps[i].0 > 0 {
            jail_traps::stop(world, tick, z, i);
        }
    }
    if !z.host.traps.iter().any(|(until, _)| now < *until) {
        return;
    }
    let map = Arc::clone(&z.map);
    let burns = now >= z.host.trap_burns_ms;
    if burns {
        z.host.trap_burns_ms = now + 1_000;
    }
    let fast = world.players_on_foot();
    for (trap, _) in map.traps.iter().zip(&z.host.traps).filter(|(t, state)| now < state.0 && !jail_traps::is_mine(t.kind)) {
        if trap.kind == TrapKind::Flogger {
            let left = z.host.traps[map.traps.iter().position(|t| std::ptr::eq(t, trap)).unwrap_or(0)].0 - now;
            advance_log(world, tick, trap, left, now, &fast);
            continue;
        }
        let fire = trap.kind == TrapKind::Fire;
        if burns {
            let name = if fire { "maps/zombie/fx_zombie_fire_trap_med" } else { "misc/fx_zombie_electric_trap" };
            for at in &trap.flames {
                effect(world, tick, name, *at);
            }
            play(world, tick, if fire { "zmb_firetrap_loop" } else { "zmb_elec_arc" }, 2046, trap.origin);
        }
        // Each lasts up to a second and a quarter in it.
        let luck = world.combat_rng_mut().next_index(100) as u32;
        let fell = crate::creatures::kill_where(world, tick, now, |c| {
            trap.holds(c.origin) && (luck + c.id * 37) % 100 < 7
        });
        if fell > 0 {
            play(world, tick, "zmb_zombie_arc", 2046, trap.origin);
        }
        if now % 100 == 0 {
            for (id, at) in &fast {
                if trap.holds([at[0], at[1], at[2] + 10.0]) {
                    let hurts = if z.has(*id, ZombiePerk::Juggernog) { 50 } else { 100 };
                    crate::map_pieces::burn(world, tick, *id, hurts);
                }
            }
        }
    }
}

/// A monkey bomb that has come to rest plays its song, and the dead come.
fn advance_monkeys(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if !world.creatures.black_ops {
        return;
    }
    let thrown: Vec<(i32, [f32; 3], bool)> = world
        .projectile_numbers()
        .into_iter()
        .filter_map(|n| world.projectile_by_number(n))
        .filter(|p| world.weapon_script_name(p.weapon).contains("cymbal_monkey"))
        .map(|p| (p.entnum, p.origin_at(now), p.pos.tr_type == entity_iw4::TR_STATIONARY))
        .collect();
    world.creatures.lure = thrown.first().map(|(_, at, _)| *at).or_else(|| darts::bait(z));
    z.host.monkeys.retain(|n| thrown.iter().any(|(on, ..)| on == n));
    for (entnum, at, still) in thrown {
        if !still || z.host.monkeys.contains(&entnum) {
            continue;
        }
        z.host.monkeys.push(entnum);
        play(world, tick, "zmb_monkey_song", entnum, at);
        // Its fuse starts over once it stands.
        if let Some(p) = world.projectile_mut_by_number(entnum) {
            p.detonate_at_ms = Some(now + MONKEY_MS);
        }
    }
}

/// How long a monkey bomb plays.
const MONKEY_MS: i32 = 7_500;

/// Puts each rider somewhere of `spots`.
fn set_down(world: &mut FrameWorld, riders: &[ClientId], spots: &[plan::Spot]) {
    let first = world.combat_rng_mut().next_index(spots.len().max(1));
    for (i, id) in riders.iter().enumerate() {
        if let Some((at, yaw)) = spots.get((first + i) % spots.len().max(1)) {
            crate::map_pieces::teleport(world, *id, *at, *yaw);
        }
    }
}

fn advance_teleporter(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(gate) = &map.teleporter else {
        return;
    };
    let (next, mut riders) = match &z.host.gate {
        Gate::Cooling { until_ms } if now >= *until_ms => {
            z.host.gate = Gate::Unlinked;
            return;
        }
        Gate::Riding { next, at_ms, riders } if now >= *at_ms => (*next, riders.clone()),
        _ => return,
    };
    riders.retain(|id| world.players_on_foot().iter().any(|(on, _)| on == id));
    match next {
        Stop::Between(to) => {
            if to == Place::Upstairs {
                riders = world
                    .players_on_foot()
                    .into_iter()
                    .filter(|(_, at)| flat(*at, gate.pad) < 88.0 && (at[2] - gate.pad[2]).abs() < 100.0)
                    .map(|(id, _)| id)
                    .collect();
                crate::creatures::kill_where(world, tick, now, |c| dist2(c.origin, gate.pad) < 300.0 * 300.0);
                if riders.is_empty() {
                    z.host.gate = Gate::Cooling { until_ms: now + 90_000 };
                    show_cables(world, z);
                    return;
                }
            }
            set_down(world, &riders, &gate.between);
            for id in &riders {
                let at = world.player(*id).map_or(gate.pad, |ps| ps.origin);
                play(world, tick, "evt_teleport_2d_fnt", 2046, at);
            }
            z.host.gate = Gate::Riding { next: Stop::At(to), at_ms: now + 2_000, riders };
        }
        Stop::At(place) => {
            let detours = !gate.detours.is_empty() && world.combat_rng_mut().next_index(100) < 75;
            let (spots, stays, then) = match place {
                Place::Upstairs if detours => (&gate.upstairs, 30_000, Some(Place::Detour)),
                Place::Upstairs => (&gate.upstairs, 30_000, Some(Place::Lobby)),
                Place::Detour => (&gate.detours, 4_000, Some(Place::Lobby)),
                Place::Lobby => (&gate.back, 0, None),
            };
            set_down(world, &riders, spots);
            diag::info!(Sim, "zombies: teleporter puts {} down at {place:?}", riders.len());
            if place == Place::Detour && world.combat_rng_mut().next_index(100) < 35 {
                let at = riders.first().and_then(|id| world.player(*id)).map(|ps| ps.origin);
                if let Some(at) = at {
                    let yaw = world.player(riders[0]).map_or(0.0, |ps| ps.viewangles[1].to_radians());
                    let kind = PowerUp::ALL[world.combat_rng_mut().next_index(3)];
                    drop_power_up(world, tick, kind, [at[0] + yaw.cos() * 70.0, at[1] + yaw.sin() * 70.0, at[2]]);
                }
            }
            match then {
                Some(to) => {
                    z.host.gate = Gate::Riding { next: Stop::Between(to), at_ms: now + stays, riders };
                }
                None => {
                    effect(world, tick, "maps/zombie/fx_transporter_beam", gate.mainframe);
                    crate::creatures::kill_where(world, tick, now, |c| {
                        riders.iter().any(|_| flat(c.origin, gate.mainframe) < 70.0)
                    });
                    z.host.gate = Gate::Cooling { until_ms: now + 90_000 };
                    show_cables(world, z);
                }
            }
        }
    }
}

fn use_pad(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, pad: usize, step: u8, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(relay) = &map.relay else {
        return;
    };
    let depart = |world: &mut FrameWorld, z: &mut Zombies| {
        effect(world, tick, "maps/zombie/fx_transporter_start", relay.pads[pad]);
        play(world, tick, "tele_spark_hit", 2046, relay.pads[pad]);
        z.host.relay.trip = Some(Trip { pad, stage: 0, at_ms: now + 2_000, riders: Vec::new() });
    };
    match step {
        0 => {
            z.host.relay.timing = Some((pad, now + LINK_MS));
            z.host.relay.next_tick_ms = now + 1_000;
            play(world, tick, "pa_buzz", 2046, relay.pads[pad]);
            effect(world, tick, "maps/zombie/fx_transporter_pad_start", relay.pads[pad]);
            diag::info!(Sim, "zombies: pad {pad} waits for the mainframe");
        }
        1 => {
            z.host.relay.timing = None;
            z.host.relay.linked.resize(relay.pads.len(), false);
            z.host.relay.linked[pad] = true;
            // The shutter goes down a notch with each.
            const NOTCHES: [f32; 4] = [0.0, -35.0, -60.0, -120.0];
            let links = z.host.relay.linked.iter().filter(|l| **l).count().min(3);
            if let Some(piece) = relay.shutter.clone() {
                play(world, tick, if links == 1 { "packa_door_1" } else { "packa_door_2" }, 2046, piece.origin);
                let kind = MoveKind::Shift(NOTCHES[links - 1], NOTCHES[links]);
                z.host.moves.push(Move { piece, start_ms: now, lasts_ms: 1_500, kind });
            }
            effect(world, tick, "maps/zombie/fx_zombie_mainframe_link_single", relay.core);
            if let Some(door) = relay.way_in.filter(|_| links == relay.pads.len()) {
                play(world, tick, "linkall_2d", 2046, relay.core);
                open_door(world, tick, z, door, now);
            }
            diag::info!(Sim, "zombies: pad {pad} linked, {links} of {}", relay.pads.len());
            depart(world, z);
        }
        4 => {
            if pay(world, tick, z, id, TRIP_COST) {
                depart(world, z);
            }
        }
        _ => {}
    }
}

/// Nothing within this of a trip's ends survives it.
const TRIP_KILLS: f32 = 300.0;

fn advance_relay(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(relay) = &map.relay else {
        return;
    };
    if let Some((pad, until)) = z.host.relay.timing {
        if now >= until {
            z.host.relay.timing = None;
            play(world, tick, "pa_buzz", 2046, relay.pads[pad]);
            diag::info!(Sim, "zombies: pad {pad} was not linked in time");
        } else if now >= z.host.relay.next_tick_ms {
            z.host.relay.next_tick_ms += 1_000;
            for (_, at) in world.players_on_foot() {
                play(world, tick, "clock_tick_1sec", 2046, at);
            }
        }
    }
    let Some(mut trip) = z.host.relay.trip.take_if(|t| now >= t.at_ms) else {
        return;
    };
    let pad = relay.pads[trip.pad];
    trip.riders.retain(|id| world.players_on_foot().iter().any(|(on, _)| on == id));
    trip.at_ms = now + 2_000;
    match trip.stage {
        0 => {
            trip.riders = world
                .players_on_foot()
                .into_iter()
                .filter(|(_, at)| flat(*at, pad) < 176.0 && (at[2] - pad[2]).abs() < 100.0)
                .map(|(id, _)| id)
                .collect();
            effect(world, tick, "maps/zombie/fx_transporter_beam", pad);
            crate::creatures::kill_where(world, tick, now, |c| dist2(c.origin, pad) < TRIP_KILLS * TRIP_KILLS);
            set_down(world, &trip.riders, &relay.between);
            for id in &trip.riders {
                let at = world.player(*id).map_or(pad, |ps| ps.origin);
                play(world, tick, "teleport_2d_fnt", 2046, at);
            }
        }
        1 => {
            effect(world, tick, "maps/zombie/fx_zombie_mainframe_beam", relay.core);
            crate::creatures::kill_where(world, tick, now, |c| dist2(c.origin, relay.core) < TRIP_KILLS * TRIP_KILLS);
            set_down(world, &trip.riders, &relay.back);
            z.host.relay.busy_until_ms = now + 5_000;
            diag::info!(Sim, "zombies: pad {} sends {} to the mainframe", trip.pad, trip.riders.len());
        }
        _ => {
            if let Some(at) = relay.bonus {
                let kind = PowerUp::COMMON[world.combat_rng_mut().next_index(PowerUp::COMMON.len())];
                drop_power_up(world, tick, kind, at);
            }
            return;
        }
    }
    trip.stage += 1;
    z.host.relay.trip = Some(trip);
}

fn now_of(z: &Zombies) -> i32 {
    z.host.now_ms
}

fn pack_shows(world: &mut FrameWorld, z: &mut Zombies, weapon: Option<u32>) {
    if let Some(number) = z.host.pack_item.take()
        && let Some(item) = world.remove_dropped_item_by_number(number)
    {
        world.free_dynamic_entity_number(item.state.number);
    }
    if let (Some(weapon), Some(at)) = (weapon, z.map.pack.map(|at| cabs::now_at(z, at))) {
        z.host.pack_item = crate::item::place_map_weapon(world, weapon, [at[0], at[1], at[2] + 6.0], 0.0);
    }
}

fn advance_pack(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    match z.host.pack {
        PackState::Idle => {}
        PackState::Working { user, until_ms, weapon } => {
            if now >= until_ms {
                let at = cabs::now_at(z, z.map.pack.unwrap_or_default());
                play(world, tick, "zmb_perks_packa_ready", 2046, at);
                pack_shows(world, z, Some(weapon));
                z.host.pack = PackState::Ready { user, until_ms: now + 15_000, weapon };
            }
        }
        PackState::Ready { until_ms, .. } => {
            if now >= until_ms {
                // Black Ops keeps what nobody comes back for.
                pack_shows(world, z, None);
                z.host.pack = PackState::Idle;
            }
        }
    }
}

/// The box `id` can open: where it stands, or any during a sale.
fn nearest_chest(world: &FrameWorld, z: &Zombies, id: ClientId) -> Option<usize> {
    if z.host.now_ms >= z.view.fire_sale_until_ms {
        return Some(z.host.chest);
    }
    let at = world.player(id)?.origin;
    (0..z.map.chests.len())
        .min_by(|a, b| dist2(z.map.chests[*a].origin, at).total_cmp(&dist2(z.map.chests[*b].origin, at)))
}

fn move_lid(z: &mut Zombies, now: i32, open: bool) {
    if let Some(piece) = z.map.chests.get(z.host.chest).and_then(|c| c.lid.clone()) {
        let kind = if open { MoveKind::Open } else { MoveKind::Shut };
        z.host.moves.push(Move { piece, start_ms: now, lasts_ms: 500, kind });
    }
}

fn move_box(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    let on = 1 + world.combat_rng_mut().next_index(z.map.chests.len() - 1);
    z.host.chest = (z.host.chest + on) % z.map.chests.len();
    z.host.chest_uses = 0;
    z.host.moves.clear();
    show_chests(world, z);
    play(world, tick, "zmb_box_move", 2046, z.map.chests[z.host.chest].origin);
    announce(world, tick, "zmb_vox_ann_magicbox");
    if let Some(id) = z.view.players.first().map(|p| p.id) {
        say(world, tick, id, "box_move", 100);
    }
    diag::info!(Sim, "zombies: the box moves to {}", z.host.chest);
}

fn show_teddy(world: &mut FrameWorld, tick: Tick, z: &Zombies, now: i32) {
    let Some(chest) = z.map.chests.get(z.host.chest) else {
        return;
    };
    let base = chest.body.as_ref().or(chest.lid.as_ref()).map_or(chest.origin, |b| b.origin);
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: [base[0], base[1], base[2] + 40.0],
            look: TEDDY as u8,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: now + TEDDY_MS,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body);
    play(world, tick, "zmb_laugh_child", 2046, base);
}

const TEDDY_MS: i32 = 6_500;

/// The look after the power-ups' own: the bear the box laughs with.
const TEDDY: usize = PowerUp::ALL.len();
/// What Ascension's monkeys come down in.
const CAPSULE: usize = TEDDY + 1;
/// Shangri-La's minecart.
const CART: usize = TEDDY + 2;
/// A Gersh device gone off.
pub(crate) const HOLE: usize = TEDDY + 3;
/// Parts of Ascension's secret.
const MACHINE: usize = TEDDY + 4;
const BUTTON: usize = TEDDY + 5;
const CLOCK: usize = TEDDY + 6;
const SCREEN_ON: usize = TEDDY + 7;
const SCREEN_LOGO: usize = TEDDY + 8;
/// Parts of Call of the Dead's.
const FUSE_LOOK: usize = TEDDY + 9;
const VRIL: usize = TEDDY + 10;
const BOTTLE: usize = TEDDY + 11;
const ICE: usize = TEDDY + 12;
const SUB: usize = TEDDY + 13;
const TESLA: usize = TEDDY + 14;
/// These are only a light.
const GENERATOR_GLOW: usize = TEDDY + 15;
const DOOR_GLOW: usize = TEDDY + 16;
const LIGHT_SHAFT: usize = TEDDY + 17;
const SUB_BEAM: usize = TEDDY + 18;
const SIGNAL_FLASH: usize = TEDDY + 19;
/// Shangri-La's are lights as well.
const GAS: usize = TEDDY + 20;
const GAS_FLAME: usize = TEDDY + 21;
const SPRAY: usize = TEDDY + 22;
const RAY_WEAK: usize = TEDDY + 23;
const RAY_STRONG: usize = TEDDY + 24;
const PRIZE_GLOW: usize = TEDDY + 25;
/// And Moon's.
const LAMP_GREEN: usize = TEDDY + 26;
const CONSOLE_GLOW: usize = TEDDY + 27;
const VRIL_GLOW: usize = TEDDY + 28;
const SOUL_TRAIL: usize = TEDDY + 29;
const BOOSTER: usize = TEDDY + 30;
/// The hand of Ascension's clock.
const CLOCK_HAND: usize = TEDDY + 31;

fn box_shows(world: &mut FrameWorld, z: &mut Zombies, weapon: Option<u32>, rise: f32) {
    if let Some(number) = z.host.box_item.take() {
        if let Some(item) = world.remove_dropped_item_by_number(number) {
            world.free_dynamic_entity_number(item.state.number);
        }
    }
    if let Some(weapon) = weapon
        && let Some(chest) = z.map.chests.get(z.host.chest)
    {
        let base = chest.body.as_ref().or(chest.lid.as_ref()).map_or(chest.origin, |b| b.origin);
        let at = [base[0], base[1], base[2] + 18.0 + 26.0 * rise];
        z.host.box_item = crate::item::place_map_weapon(world, weapon, at, chest.yaw);
    }
}

fn shut_box(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    box_shows(world, z, None, 0.0);
    z.host.box_state = BoxState::Shut;
    if let Some(chest) = z.map.chests.get(z.host.chest) {
        let at = chest.origin;
        play(world, tick, "zmb_box_close", 2046, at);
    }
    move_lid(z, now, false);
}

fn advance_box(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.view.box_open = (!matches!(z.host.box_state, BoxState::Shut))
        .then(|| z.map.chests.get(z.host.chest)?.body.as_ref().map(|b| b.origin))
        .flatten();
    match z.host.box_state {
        BoxState::Shut => {
            if z.view.fire_sale_until_ms != 0 && now >= z.view.fire_sale_until_ms {
                z.view.fire_sale_until_ms = 0;
                if let Some(home) = z.host.chest_home.take() {
                    z.host.chest = home;
                }
                show_chests(world, z);
            }
        }
        BoxState::Rolling { user, until_ms, next_ms } => {
            if now < next_ms {
                return;
            }
            let left = (until_ms - now).max(0);
            let rise = 1.0 - left as f32 / BOX_ROLL_MS as f32;
            let carried: Vec<i32> = world.player(user).map_or_else(Vec::new, |ps| ps.weapons.to_vec());
            let picks = world.zombies_picks();
            let mine = picks.boxed.iter().copied().filter(|&w| world.weapon_runnable(w));
            let mut all: Vec<u32> = mine.collect();
            if !picks.only || all.is_empty() {
                let own = box_guns(&z.map);
                let own = own.iter().copied().chain(z.host.beacons.known.then_some(beacons::BEACON));
                all.extend(own.filter_map(|n| first_of(world, &[n])));
                all.sort_unstable();
                all.dedup();
            }
            let pool: Vec<u32> = all
                .into_iter()
                .filter(|w| left > 0 || !carried.contains(&(*w as i32)))
                .collect();
            if pool.is_empty() {
                diag::warn!(Sim, "zombies: none of the box's guns are loaded");
                if let Some(p) = z.player_mut(user) {
                    p.points += 950;
                }
                shut_box(world, tick, z, now);
                return;
            }
            let weapon = pool[world.combat_rng_mut().next_index(pool.len())];
            if left > 0 {
                box_shows(world, z, Some(weapon), rise);
                // Slower and slower.
                let gap = 100 + (rise * rise * 350.0) as i32;
                z.host.box_state = BoxState::Rolling { user, until_ms, next_ms: (now + gap).min(until_ms) };
                return;
            }
            let moves_on = z.map.chests.len() > 1
                && z.host.chest_uses > BOX_STAYS
                && world.combat_rng_mut().next_index(4) == 0;
            let moves_on = if z.map.rules.black_ops() {
                // Never at first, sure by the ninth go, then likelier with use.
                let uses = z.host.chest_uses.saturating_sub(1);
                let chance = match (z.host.chest_moves, uses) {
                    (_, 0..=3) => 0,
                    (_, 4..=7) => 15,
                    (0, _) => 100,
                    (_, 8..=12) => 30,
                    _ => 50,
                };
                z.map.chests.len() > 1
                    && now >= z.view.fire_sale_until_ms
                    && (world.combat_rng_mut().next_index(100) as i32) < chance
            } else {
                moves_on
            };
            if moves_on {
                let paid = z.host.box_paid;
                if let Some(p) = z.player_mut(user) {
                    p.points += paid;
                }
                z.host.chest_moves = z.host.chest_moves.saturating_add(1);
                if z.map.rules.black_ops() {
                    box_shows(world, z, None, 0.0);
                    show_teddy(world, tick, z, now);
                    if z.map.rules.black_ops_2() {
                        // The box itself goes up after the bear.
                        let whole = z.map.chests.get(z.host.chest).and_then(|c| c.body.clone());
                        let start_ms = now + TEDDY_MS / 2;
                        z.host.moves.extend(whole.map(|piece| Move {
                            piece: Piece { motion: Motion::Lift, ..piece },
                            start_ms,
                            lasts_ms: TEDDY_MS / 2,
                            kind: MoveKind::Open,
                        }));
                    }
                    z.host.box_state = BoxState::Leaving { until_ms: now + TEDDY_MS };
                    return;
                }
                shut_box(world, tick, z, now);
                move_box(world, tick, z);
                return;
            }
            box_shows(world, z, Some(weapon), 1.0);
            diag::info!(Sim, "zombies: the box offers {}", world.weapon_script_name(weapon));
            z.host.box_state = BoxState::Offer { user, until_ms: now + BOX_OFFER_MS, weapon };
        }
        BoxState::Leaving { until_ms } => {
            if now >= until_ms {
                shut_box(world, tick, z, now);
                move_box(world, tick, z);
            }
        }
        BoxState::Offer { until_ms, .. } => {
            if now >= until_ms {
                shut_box(world, tick, z, now);
            }
        }
    }
}

fn mend(z: &mut Zombies, window: usize, board: usize, now: i32) {
    let bit = 1u8 << board;
    if z.view.boards[window] & bit != 0 {
        return;
    }
    z.view.boards[window] |= bit;
    // These fly in by themselves.
    let second = z.map.rules.black_ops_2();
    let w = &z.map.windows[window];
    let d = [w.inside[0] - w.outside[0], w.inside[1] - w.outside[1]];
    let length = (d[0].powi(2) + d[1].powi(2)).sqrt().max(1.0);
    for piece in w.board(board).cloned().collect::<Vec<_>>() {
        z.host.moves.retain(|m| (m.piece.cmodel, m.piece.origin) != (piece.cmodel, piece.origin));
        z.host.moves.push(Move {
            piece,
            start_ms: now,
            lasts_ms: if second { 0 } else { 450 },
            kind: MoveKind::Mend(if second { [0.0; 2] } else { [d[0] / length, d[1] / length] }),
        });
    }
}

fn advance_use(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    let ids: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
    for id in ids {
        let alive = world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        let up = alive && !z.player(id).is_some_and(|p| p.down) && z.view.phase != ZombiesPhase::Over;
        let what = if up { find_use(world, z, id) } else { None };
        let hint = what.filter(|w| !matches!(w, Use::Secret(_))).map(|w| match w {
            Use::Hack(hack) => hacker::hint(z, id, hack, now),
            Use::Bench(what) => benches::hint(z, id, what, now),
            Use::Reward(what) => boxes::hint(z, id, what),
            w => hint_of(z, w, first_of(world, &[TAZER])),
        });
        if let Some(player) = z.player_mut(id) {
            player.hint = hint;
        }
        // A command that is late keeps the last one's buttons.
        let Some(bits) = cmds.iter().find(|(c, _)| *c == id).map(|(_, cmd)| cmd.buttons) else {
            continue;
        };
        let use_down = bits & buttons::USE != 0;
        let reload_down = bits & buttons::USE_RELOAD != 0;
        let Some(host) = z.host_mut(id) else {
            continue;
        };
        host.use_since_ms = use_down.then(|| host.use_since_ms.unwrap_or(now));
        host.reload_since_ms = reload_down.then(|| host.reload_since_ms.unwrap_or(now));
        if !use_down && !reload_down {
            host.use_spent = false;
        }
        let held = use_down || host.reload_since_ms.is_some_and(|since| now - since >= RELOAD_HOLD_MS);
        let fresh = held && !host.use_spent;
        if hacker::has(z, id) && !(fresh && matches!(what, Some(Use::Hack(_)))) {
            hacker::let_go(z);
        }
        let typed = matches!(what, Some(Use::Secret(which)) if secrets::is_typed(z, which));
        let Some(host) = z.host_mut(id) else {
            continue;
        };
        match what {
            Some(Use::Window(window)) if held => {
                if now < host.next_board_ms {
                    continue;
                }
                host.next_board_ms = now + BOARD_MS;
                host.use_spent = true;
                let most = if z.map.rules.black_ops() {
                    (50 * i32::from(z.view.round)).min(500)
                } else {
                    40 + 50 * i32::from(z.view.round).min(9)
                };
                let Some(host) = z.host_mut(id) else {
                    continue;
                };
                let pays = host.board_points < most;
                let up = z.view.boards[window];
                let board = (0..z.map.windows[window].boards.len().min(8)).rev().find(|b| up & (1 << b) == 0);
                if let Some(board) = board {
                    mend(z, window, board, now);
                    let at = z.map.windows[window].inside;
                    play(world, tick, "zmb_repair_boards", 2046, at);
                    if pays {
                        let points = BOARD_POINTS * z.doubled(now);
                        if let Some(player) = z.player_mut(id) {
                            player.points += points;
                        }
                        if let Some(host) = z.host_mut(id) {
                            host.board_points += BOARD_POINTS;
                        }
                    }
                }
            }
            Some(Use::Secret(which)) if held && typed => {
                host.use_spent = true;
                if now >= host.next_board_ms {
                    host.next_board_ms = now + 150;
                    secrets::use_it(world, tick, z, id, which, now);
                }
            }
            Some(Use::Hack(hack)) if fresh => hacker::hold(world, tick, z, id, hack, now),
            Some(Use::Bench(what)) if held => benches::hold(world, tick, z, id, what, fresh, now),
            Some(Use::Revive(other)) if held => {
                host.use_spent = true;
                let quick = z.has(id, ZombiePerk::QuickRevive);
                let lasts = if quick { REVIVE_MS / 2 } else { REVIVE_MS };
                let Some(them) = z.host_mut(other) else {
                    continue;
                };
                let since = *them.revive_since_ms.get_or_insert(now);
                let share = ((now - since) * 100 / lasts).clamp(0, 100);
                if let Some(player) = z.player_mut(other) {
                    player.reviving = share.max(1) as u8;
                }
                if share >= 100 {
                    get_up(world, tick, z, other);
                }
            }
            Some(Use::Body(other)) if held => {
                let twin = soda::has_twin(z, other);
                let quick = z.has(id, ZombiePerk::QuickRevive);
                let lasts = match twin {
                    true if quick => REVIVE_MS / 2,
                    true => REVIVE_MS,
                    false => afterlife::takes_ms(z, id),
                };
                let Some(them) = z.host_mut(other) else {
                    continue;
                };
                let since = *them.revive_since_ms.get_or_insert(now);
                let share = ((now - since) * 100 / lasts).clamp(0, 100);
                if let Some(player) = z.player_mut(other) {
                    player.reviving = share.max(1) as u8;
                }
                if share >= 100 {
                    if let Some(host) = z.host_mut(id) {
                        host.use_spent = true;
                    }
                    if twin {
                        soda::bring_back(world, tick, z, other);
                    } else {
                        afterlife::bring_back(world, tick, z, other);
                    }
                }
            }
            Some(what) if fresh => {
                host.use_spent = true;
                use_it(world, tick, z, id, what, now);
            }
            _ => {}
        }
    }
    // A revival nobody holds starts over.
    let helped: Vec<ClientId> = z
        .view
        .players
        .iter()
        .filter_map(|p| match p.hint {
            Some(ZombieHint::Revive { player }) => z
                .host
                .players
                .iter()
                .any(|h| h.id == p.id && (h.use_since_ms.is_some() || h.reload_since_ms.is_some()))
                .then_some(player),
            _ => None,
        })
        .collect();
    for host in z.host.players.iter_mut().filter(|h| !helped.contains(&h.id)) {
        host.revive_since_ms = None;
    }
    for player in z.view.players.iter_mut().filter(|p| !helped.contains(&p.id)) {
        player.reviving = 0;
    }
}

// ---------------------------------------------------------------------------
// Down and up again
// ---------------------------------------------------------------------------

fn get_up(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    if let Some(player) = z.player_mut(id) {
        player.down = false;
        player.reviving = 0;
    }
    if let Some(host) = z.host_mut(id) {
        host.down_until_ms = None;
        host.revive_since_ms = None;
        host.safe_until_ms = crate::level_time_ms(tick) + 3_000;
    }
    wear_perks(world, z, id, false);
    // Final Stand's own end stands them up.
    world.client_meta_mut(id).laststand_until_ms = Some(crate::hudelem::hud_level_time_ms(tick));
    let origin = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    play(world, tick, "zmb_player_revive", 2046, origin);
    say(world, tick, id, "revive_up", 100);
    diag::info!(Sim, "zombies: client {} is back up", id.0);
}

fn advance_downed(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let due: Vec<(ClientId, bool)> = z
        .host
        .players
        .iter()
        .filter(|p| p.down_until_ms.is_some_and(|until| now >= until))
        .map(|p| (p.id, p.self_revive))
        .collect();
    for (id, helps_itself) in due {
        if helps_itself {
            get_up(world, tick, z, id);
            continue;
        }
        if let Some(host) = z.host_mut(id) {
            host.down_until_ms = None;
        }
        if let Some(player) = z.player_mut(id) {
            player.down = false;
        }
        z.host.bleeding = Some(id);
    }
}

/// The one whose time ran out, once the state is back in the world.
fn bleed_out(world: &mut FrameWorld, tick: Tick) {
    let Some(id) = world.zombies.as_ref().and_then(|z| z.host.bleeding) else {
        return;
    };
    harm_player(world, tick, id, 100_000, None);
    if let Some(z) = world.zombies.as_mut() {
        z.host.bleeding = None;
    }
}

fn harm_player(world: &mut FrameWorld, tick: Tick, id: ClientId, amount: i32, from: Option<[f32; 3]>) {
    let life = world.client_meta(id).map(|m| m.life_sequence);
    if let Some(life) = life {
        let _ = crate::damage::apply_damage_attempt(
            world,
            tick,
            &crate::DamageAttempt {
                source: crate::DamageSource::Fall,
                pellet: crate::PelletId(0),
                attacker: id,
                attacker_life: life,
                target: id,
                target_life: life,
                weapon: 0,
                amount,
                killcam_entity_start_time: crate::level_time_ms(tick),
                inflictor_origin: from,
                hitloc: 0,
            },
        );
    }
}

// ---------------------------------------------------------------------------
// Rounds
// ---------------------------------------------------------------------------

fn sync_players(world: &mut FrameWorld, z: &mut Zombies) {
    let ids = world.client_ids_sorted();
    z.view.players.retain(|p| ids.contains(&p.id));
    z.host.players.retain(|p| ids.contains(&p.id));
    for id in ids {
        if world.client_meta(id).is_none_or(|m| m.lifecycle == ClientLifecycle::Connecting) {
            continue;
        }
        if z.player(id).is_none() {
            z.view.players.push(ZombiePlayer {
                hacker: false,
                deck: 0,
                carries: 0,
                parts: 0,
                gear: 0,
                id,
                points: crate::rules::zombies_start().1,
                perks: 0,
                lives: 0,
                spirit: 0,
                blood: 0,
                down: false,
                reviving: 0,
                hint: None,
                bowie: false,
                gassed: false,
                riding: false,
                suit: Suit::None,
            });
            z.host.players.push(PlayerHost { id, ..PlayerHost::default() });
        }
        let alive = world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        let Some(host) = z.host_mut(id) else {
            continue;
        };
        if alive && !host.dealt {
            host.dealt = true;
            wear_perks(world, z, id, true);
        } else if alive {
            without_kick(world, z, id);
        } else if host.dealt {
            // Dead: the next life starts over, points kept.
            host.dealt = false;
            host.packed.clear();
            host.down_until_ms = None;
            if let Some(player) = z.player_mut(id) {
                player.perks = 0;
                player.down = false;
            }
        }
    }
}

fn start_round(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    // The lobby may have asked for a later first round.
    let first = z.view.round == 0;
    z.view.round = if first { crate::rules::zombies_start().0.max(1) } else { z.view.round + 1 };
    if !first {
        afterlife::new_round(z);
    }
    let round = u32::from(z.view.round);
    let players = z.view.players.len().max(1) as u32;
    // The later maps still have kennels, but nothing sends hounds from them.
    let hounds = !z.map.rules.black_ops()
        || leapers::are_here(z)
        || matches!(z.map.name.as_str(), "zombie_theater" | "zombie_cod5_sumpf" | "zombie_cod5_factory");
    let dogs = hounds && z.map.spawners.iter().any(|s| s.kind == plan::SpawnKind::Dog);
    if z.map.rules.black_ops() {
        if round == 1 || z.host.next_dog_round == 0 {
            z.host.next_dog_round = z.view.round.max(4) + 1 + world.combat_rng_mut().next_index(3) as u16;
        }
        z.host.dog_round = dogs && z.view.round >= z.host.next_dog_round;
        if z.host.dog_round {
            z.host.dog_rounds += 1;
            if leapers::are_here(z) {
                leapers::begins(z);
            }
            z.host.next_dog_round = z.view.round + 4 + world.combat_rng_mut().next_index(2) as u16;
        }
        z.host.dogs_sent = 0;
        z.host.coming.clear();
    } else {
        z.host.dog_round = dogs && round % 5 == 0;
    }
    let many = if z.map.rules.black_ops() { z.host.dog_rounds > 2 } else { round >= 10 };
    z.host.to_spawn = if z.host.dog_round {
        players * if many { 8 } else { 6 }
    } else {
        plan::zombies_in_round(round, players)
    };
    let quiet = if z.host.dog_round && z.map.rules.black_ops() { 7_000 } else { 500 };
    if let Some(monkeys) = monkeys::takes_round(world, z) {
        z.host.dog_round = false;
        z.host.to_spawn = monkeys;
    }
    let robbed = thief::takes_round(world, z);
    if robbed {
        z.host.to_spawn = 1;
    }
    let quiet = match () {
        () if robbed => thief::quiet_ms(),
        () if z.host.monkey.round => 7_000,
        () => quiet,
    };
    z.host.next_spawn_ms = now + quiet;
    z.host.drops_left = DROPS_A_ROUND;
    z.view.phase = ZombiesPhase::Fight;
    generators::round_starts(world, tick, z, now);
    for host in &mut z.host.players {
        host.board_points = 0;
    }
    // Those who died get another go.
    for id in world.client_ids_sorted() {
        let meta = world.client_meta_mut(id);
        if meta.lifecycle == ClientLifecycle::Dead && meta.loadout.is_some() {
            meta.lifecycle = ClientLifecycle::RespawnPending;
            meta.dead_since_tick = None;
        }
    }
    let at = z.map.starts.first().map_or([0.0; 3], |s| s.0);
    let music = match (first, z.host.dog_round) {
        (true, _) => "mus_zombie_start",
        (_, true) => "mus_zombie_dog_start",
        _ if z.host.monkey.round || robbed => "mus_zombie_dog_start",
        _ => "mus_zombie_round_start",
    };
    if !secrets::sings(z, now) {
        play(world, tick, music, 2046, at);
    }
    if z.host.dog_round {
        announce(world, tick, "zmb_vox_ann_dogstart");
        if let Some(id) = z.view.players.first().map(|p| p.id) {
            say(world, tick, id, "spawn_dog", 100);
        }
    } else if first
        && let Some(id) = z.view.players.first().map(|p| p.id)
    {
        say(world, tick, id, "level_start", 100);
    }
    if robbed {
        announce(world, tick, "zmb_vox_pentann_thiefstart");
    }
    diag::info!(
        Sim,
        "zombies: round {round}, {} {}, {} health",
        z.host.to_spawn,
        if z.host.dog_round { "dogs" } else if z.host.monkey.round { "monkeys" } else if robbed { "thief" } else { "zombies" },
        plan::zombie_health(round)
    );
}

fn living_zombies(world: &FrameWorld) -> usize {
    world
        .creatures
        .list
        .iter()
        .filter(|c| {
            c.alive() && c.view.owner == NO_OWNER && !monkeys::is_thief(&c.view) && matches!(
                c.view.kind,
                CreatureKind::Zombie
                    | CreatureKind::HellHound
                    | CreatureKind::Leaper
                    | CreatureKind::Crawler
                    | CreatureKind::Turned
                    | CreatureKind::Small
                    | CreatureKind::Monkey
                    | CreatureKind::Thief
            )
        })
        .count()
}

/// The spawners one can come from to get at `after`, nearest first by the way
/// they must walk; where they must get to; and whether the map's zones chose
/// them.
fn ways_to(
    world: &FrameWorld,
    z: &Zombies,
    after: [f32; 3],
    prey: &[[f32; 3]],
    power: bool,
) -> Option<(u16, bool, Vec<(u32, usize, u16)>)> {
    let nav = Arc::clone(&world.creatures.nav);
    let goal = nav.nearest_led_to(after)?;
    let far = nav.distances(goal);
    let map = Arc::clone(&z.map);
    let live = map.live_zones(prey, &z.view.open, power);
    let black_ops = map.rules.black_ops();
    let ways = |zoned: bool| {
        let mut ways: Vec<(u32, usize, u16)> = map
        .spawners
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            if black_ops && z.host.dog_round && !leapers::are_here(z) {
                // Neither on top of anyone nor out of the way, and not
                // where the last one came.
                let apart = flat(s.origin, after);
                return s.kind == plan::SpawnKind::Dog
                    && (400.0..1_000.0).contains(&apart)
                    && z.host.last_kennel != Some(*i);
            }
            // Crawlers come through the ceilings once the power is on.
            (s.kind == plan::SpawnKind::Dog) == z.host.dog_round
                && (s.kind != plan::SpawnKind::Crawler || (black_ops && power))
        })
        .filter_map(|(i, _)| {
            // A map divided up sends them only where someone is near.
            if zoned && !map.spawners[i].zone.is_some_and(|zone| live[zone]) {
                return None;
            }
            let node = z.host.doorstep.get(i).copied().flatten()?;
            let d = far[usize::from(node)];
            (d != u32::MAX).then_some((d, i, node))
        })
        .collect();
        ways.sort_unstable();
        ways
    };
    let zoned = live.iter().any(|on| *on);
    let chosen = ways(zoned);
    // A part of the map with none that lead there gets the nearest.
    if zoned && chosen.is_empty() {
        return Some((goal, false, ways(false)));
    }
    Some((goal, zoned, chosen))
}

fn send_one(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) -> bool {
    let prey: Vec<[f32; 3]> = z
        .view
        .players
        .iter()
        .filter(|p| !p.down && world.client_meta(p.id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive))
        .filter_map(|p| world.player(p.id).map(|ps| ps.origin))
        .collect();
    if prey.is_empty() {
        return false;
    }
    let after = prey[world.combat_rng_mut().next_index(prey.len())];
    let map = Arc::clone(&z.map);
    let black_ops = map.rules.black_ops();
    let Some((goal, zoned, mut ways)) = ways_to(world, z, after, &prey, z.view.power) else {
        return false;
    };
    let Some(&(nearest, ..)) = ways.first() else {
        return false;
    };
    if !zoned {
        ways.retain(|w| w.0 <= nearest.saturating_add(1_100 * 8));
        ways.truncate(10);
    }
    // Not again from where the last ones came, while there is anywhere else.
    let recent = z.host.last_spots.len().min(ways.len().div_ceil(2));
    let recent = z.host.last_spots.split_off(z.host.last_spots.len() - recent);
    if ways.iter().any(|w| !recent.contains(&w.1)) {
        ways.retain(|w| !recent.contains(&w.1));
    }
    let (_, index, node) = ways[world.combat_rng_mut().next_index(ways.len())];
    z.host.last_spots = recent;
    z.host.last_spots.push(index);
    if black_ops && z.host.dog_round && !leapers::are_here(z) {
        z.host.last_kennel = Some(index);
        z.host.coming.push((now + 1_500, index));
        play(world, tick, "zmb_hellhound_prespawn", 2046, map.spawners[index].origin);
        effect(world, tick, "maps/zombie/fx_zombie_dog_lightning_buildup", map.spawners[index].origin);
        return true;
    }
    bring(world, tick, z, now, index, node, goal)
}

/// Puts one there: whatever the spawner `index` is for.
fn bring(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32, index: usize, node: u16, goal: u16) -> bool {
    let map = Arc::clone(&z.map);
    let nav = Arc::clone(&world.creatures.nav);
    let black_ops = map.rules.black_ops();
    let spawner = &map.spawners[index];
    let round = u32::from(z.view.round);
    let look = world.combat_rng_mut().next_index(usize::from(CRUSADER)) as u8;
    let (from, yaw) = hedges::leaves(world, z, spawner.origin).unwrap_or((spawner.origin, spawner.yaw));
    let mut body = CreatureBody {
        view: Creature {
            kind: CreatureKind::Zombie,
            owner: NO_OWNER,
            origin: from,
            angles: [0.0, yaw],
            look,
            ..Creature::default()
        },
        started_ms: now,
        expires_at_ms: i32::MAX,
        ..CreatureBody::default()
    };
    let dog = spawner.kind == plan::SpawnKind::Dog;
    if dog {
        body.view.kind = CreatureKind::HellHound;
        let step = if black_ops { u32::from(z.host.dog_rounds) * 5 } else { round };
        body.health = match step {
            0..=5 => 400,
            6..=10 => 900,
            11..=15 => 1_300,
            _ => 1_600,
        };
        if outpost::earthly(z) {
            body.health = 100;
        }
        body.speed = if black_ops { 362.0 } else { 260.0 };
        body.gait = CreatureAnim::Run;
        body.damage = DOG_DAMAGE;
        if leapers::are_here(z) {
            body.view.kind = CreatureKind::Leaper;
            body.damage = 30;
            set_gait_in(&mut body, true);
            if let Some(floor) = nav.nodes.get(usize::from(node)) {
                body.fall_to([spawner.origin[0], spawner.origin[1], floor[2]], now);
            }
        }
    } else {
        let strength = if outpost::earthly(z) { z.host.outpost.strength.max(1) } else { round };
        body.health = plan::zombie_health(strength);
        // Faster every round: walkers, then runners, then sprinters.
        let pace = map.rules.pace(round) + world.combat_rng_mut().next_index(35) as u32;
        let jitter = world.combat_rng_mut().next_index(12) as f32;
        body.speed = match pace {
            0..=35 => 42.0 + jitter,
            36..=70 => 112.0 + jitter,
            _ => 186.0 + jitter,
        };
        body.damage = map.rules.zombie_damage();
        let crawls = spawner.kind == plan::SpawnKind::Crawler;
        if black_ops {
            body.gait = match pace {
                _ if crawls => CreatureAnim::Run,
                0..=35 => CreatureAnim::Walk,
                36..=70 => CreatureAnim::Run,
                _ => CreatureAnim::Sprint,
            };
            if crawls {
                body.view.kind = CreatureKind::Crawler;
                body.health = body.health * 3 / 4;
                body.damage = 45;
            }
            set_gait_in(&mut body, z.map.rules.black_ops_2());
        }
        if crawls {
            if let Some(floor) = nav.nodes.get(usize::from(node)) {
                body.fall_to(*floor, now);
            }
        }
        if spawner.way == plan::SpawnWay::Falls
            && let Some(floor) = nav.nodes.get(usize::from(node))
        {
            body.fall_to([spawner.origin[0], spawner.origin[1], floor[2]], now);
        }
        // Inside the walls there is no way in but up.
        let rises = match spawner.way {
            plan::SpawnWay::Rises => true,
            plan::SpawnWay::Falls => false,
            plan::SpawnWay::Walks => !crawls && !nav.climbs_on_way(&nav.field(goal), node),
        };
        if rises {
            body.play(CreatureAnim::Rise);
            body.busy_until_ms = now + RISE_MS;
        }
    }
    let view = body.view;
    if crate::creatures::spawn(world, body).is_none() {
        return false;
    }
    if view.kind == CreatureKind::Leaper {
        leapers::arrives(world, tick, view.origin);
    } else if dog {
        if black_ops {
            play(world, tick, "zmb_hellhound_bolt", 2046, view.origin);
        }
        play(world, tick, "zmb_hellhound_spawn", 2046, view.origin);
    } else if view.kind == CreatureKind::Crawler {
        play(world, tick, "zmb_quad_spawn", 2046, view.origin);
    } else if view.anim == CreatureAnim::Rise && world.creatures.black_ops_2 {
        play(world, tick, "zmb_zombie_spawn", 2046, view.origin);
        effect(world, tick, "maps/zombie/fx_mp_zombie_hand_dirt_burst", view.origin);
        effect(world, tick, "maps/zombie/fx_mp_zombie_body_dirt_billowing", view.origin);
    }
    true
}

/// As fast as the clip it walks by.
fn set_gait(body: &mut CreatureBody) {
    set_gait_in(body, false);
}

/// The same of Black Ops 2's when `second`.
fn set_gait_in(body: &mut CreatureBody, second: bool) {
    let pick = if second { crate::zombie_clips::clip_2 } else { crate::zombie_clips::clip };
    if let Some(clip) = pick(body.view.kind, body.gait, body.view.look, 0) {
        body.speed = clip.speed;
    }
}

/// The hounds whose lightning strikes now.
fn advance_coming(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let due: Vec<usize> = z.host.coming.iter().filter(|c| now >= c.0).map(|c| c.1).collect();
    z.host.coming.retain(|c| now < c.0);
    for index in due {
        let node = z.host.doorstep.get(index).copied().flatten().unwrap_or(0);
        bring(world, tick, z, now, index, node, node);
    }
}

/// The last one left stops dawdling.
fn hurry_last(world: &mut FrameWorld, z: &Zombies) {
    if !z.map.rules.black_ops() || z.view.round <= 3 || z.host.to_spawn > 0 || z.host.dog_round {
        return;
    }
    if living_zombies(world) != 1 {
        return;
    }
    let last = world.creatures.list.iter_mut().find(|c| c.alive() && c.view.kind == CreatureKind::Zombie);
    if let Some(last) = last.filter(|c| c.gait != CreatureAnim::Sprint) {
        last.gait = CreatureAnim::Sprint;
        set_gait_in(last, z.map.rules.black_ops_2());
    }
}

fn advance_rounds(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let someone = z
        .view
        .players
        .iter()
        .any(|p| world.client_meta(p.id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive));
    let standing = z.view.players.iter().any(|p| {
        (!p.down || z.host.players.iter().any(|h| h.id == p.id && h.self_revive))
            && world.client_meta(p.id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
    });
    let waiting = world.client_ids_sorted().into_iter().any(|id| {
        world.client_meta(id).is_some_and(|m| {
            matches!(m.lifecycle, ClientLifecycle::SpawnPending | ClientLifecycle::RespawnPending)
        })
    });
    let living = (living_zombies(world) + z.host.coming.len() + monkeys::coming(z)).saturating_sub(generators::apart(z) + ascent::apart(z));
    z.view.left = (z.host.to_spawn as usize + living).min(usize::from(u16::MAX)) as u16;
    if z.view.round > 0 && z.view.phase != ZombiesPhase::Over && !standing && !waiting {
        z.view.phase = ZombiesPhase::Over;
        z.host.phase_until_ms = now + GAME_OVER_MS;
        let at = z.map.starts.first().map_or([0.0; 3], |s| s.0);
        if !reckoning::lost(world, tick, z) {
            play(world, tick, "mus_zombie_game_over", 2046, at);
        }
        diag::info!(Sim, "zombies: game over in round {}", z.view.round);
        return;
    }
    match z.view.phase {
        ZombiesPhase::Break => {
            // The first waits for whoever is still on the way down.
            let aloft = z.view.round == 0 && (z.view.lander.is_some_and(|l| l.moving) || afterlife::holds_up(z));
            if !someone || aloft {
                z.host.phase_until_ms = now + FIRST_BREAK_MS;
            } else if now >= z.host.phase_until_ms {
                start_round(world, tick, z, now);
            }
        }
        ZombiesPhase::Fight => {
            let black_dogs = z.host.dog_round && z.map.rules.black_ops();
            let most = if black_dogs { z.view.players.len().max(1) * 2 } else { AT_ONCE };
            // None come while the lander is up.
            let aloft = z.view.lander.is_some_and(|l| l.moving) || z.host.haunt.round;
            if z.host.thief.round && z.host.to_spawn > 0 {
                if now >= z.host.next_spawn_ms {
                    z.host.to_spawn -= u32::from(thief::send(world, tick, z, now));
                    z.host.next_spawn_ms = now + 1_000;
                }
                return;
            } else if z.host.monkey.round && z.host.to_spawn > 0 && now >= z.host.next_spawn_ms && living < 12 && !aloft {
                let gap = monkeys::send(world, tick, z, now);
                z.host.to_spawn -= u32::from(gap.is_some());
                z.host.next_spawn_ms = now + gap.unwrap_or(1_000);
            } else if z.host.to_spawn > 0 && !z.host.monkey.round && now >= z.host.next_spawn_ms && living < most && !aloft {
                if send_one(world, tick, z, now) {
                    z.host.to_spawn -= 1;
                    z.host.dogs_sent += 1;
                    let gap = if black_dogs {
                        let base = match z.host.dog_rounds {
                            0..=1 => 3_000,
                            2 => 2_500,
                            3 => 2_000,
                            _ => 1_500,
                        };
                        let all = z.host.dogs_sent + z.host.to_spawn;
                        base - (z.host.dogs_sent * 1_000 / all.max(1)) as i32
                    } else if z.host.dog_round { 1_200 } else { plan::spawn_gap_ms(u32::from(z.view.round)) };
                    z.host.next_spawn_ms = now + gap;
                } else {
                    z.host.next_spawn_ms = now + 1_000;
                }
            }
            if z.host.to_spawn == 0 && living == 0 && !outpost::earthly(z) {
                z.view.phase = ZombiesPhase::Break;
                z.host.phase_until_ms = now + if z.map.rules.black_ops() { 12_000 } else { BREAK_MS };
                refill_claymores(world);
                let at = z.map.starts.first().map_or([0.0; 3], |s| s.0);
                let music = if z.host.dog_round || z.host.monkey.round || z.host.thief.round { "mus_zombie_dog_end" } else { "mus_zombie_round_over" };
                if !secrets::sings(z, now) {
                    play(world, tick, music, 2046, at);
                }
            }
        }
        ZombiesPhase::Over => {}
    }
}

/// How near somebody has to be for one of Black Ops 2's zombies to stay: as
/// far across, and as far up or down; and how often that is looked at.
fn stays_within(map: &str) -> Option<(f32, f32, i32)> {
    Some(match map {
        "zm_tomb" => (1_520.0, 1_000.0, 10_000),
        "zm_prison" => (1_500.0, 600.0, 10_000),
        "zm_highrise" => (1_000.0, 500.0, 10_000),
        "zm_buried" => (1_600.0, 600.0, 1_000),
        "zm_transit" | "zm_transit_dr" => (1_500.0, f32::MAX, 10_000),
        _ => return None,
    })
}

/// Zombies left behind come round again nearer to the players.
fn call_back(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    if let Some((across, high, every)) = stays_within(&z.map.name) {
        if now % every >= 50 {
            return;
        }
        let eyes: Vec<([f32; 3], f32)> =
            z.view.players.iter().filter_map(|p| world.player(p.id).map(|ps| (ps.origin, ps.viewangles[1]))).collect();
        let holds = |at: [f32; 3], lost: bool| {
            let (across, high) = if lost { (800.0, 500.0) } else { (across, high) };
            eyes.iter().any(|(feet, yaw)| {
                let d2 = dist2(*feet, at);
                let (sin, cos) = yaw.to_radians().sin_cos();
                let (x, y) = (at[0] - feet[0], at[1] - feet[1]);
                let before = x * cos + y * sin > 0.6 * (x * x + y * y).sqrt();
                (d2 < across * across && (at[2] - feet[2]).abs() < high)
                    || (!lost && before && d2 < across * across * 3.0)
            })
        };
        let gone: Vec<u32> = world
            .creatures
            .list
            .iter()
            .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind == CreatureKind::Zombie)
            .filter(|c| now - c.started_ms > 3_000 && now >= c.busy_until_ms && c.climb.is_none())
            .filter(|c| c.heads_for.is_none() && !c.shut_in && !generators::is_soldier(z, c.view.id))
            .filter(|c| !holds(c.view.origin, c.lost))
            .map(|c| c.view.id)
            .collect();
        for id in gone {
            crate::creatures::take_away(world, id);
            z.host.to_spawn += 1;
        }
        return;
    }
    let players: Vec<[f32; 3]> =
        z.view.players.iter().filter_map(|p| world.player(p.id).map(|ps| ps.origin)).collect();
    let lost: Vec<u32> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind == CreatureKind::Zombie)
        .filter(|c| now - c.started_ms > 25_000 && (now - c.started_ms) % 5_000 < 50)
        .filter(|c| !generators::is_soldier(z, c.view.id))
        .filter(|c| c.lost || players.iter().all(|p| flat(*p, c.view.origin) > 1_800.0))
        .map(|c| c.view.id)
        .collect();
    for id in lost {
        crate::creatures::take_away(world, id);
        z.host.to_spawn += 1;
    }
}

fn groan(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if now < z.host.next_groan_ms {
        return;
    }
    z.host.next_groan_ms = now + 700 + world.combat_rng_mut().next_index(900) as i32;
    let voices: Vec<Creature> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind == CreatureKind::Zombie)
        .map(|c| c.view)
        .collect();
    if !voices.is_empty() {
        let voice = voices[world.combat_rng_mut().next_index(voices.len())];
        let screams = world.creatures.black_ops && voice.anim == CreatureAnim::Sprint;
        crate::creatures::sound(world, tick, &voice, if screams { "zmb_vocals_zombie_sprint" } else { "zmb_zombie_amb" });
    }
}

pub(crate) fn advance(world: &mut FrameWorld, tick: Tick, cmds: &[(ClientId, playerstate_iw4::UserCmd)]) {
    if world.zombies.is_none() || !world.publishes_snapshot() || world.phase() != MatchPhase::Playing {
        return;
    }
    let Some(mut z) = world.zombies.take() else {
        return;
    };
    let now = crate::level_time_ms(tick);
    z.host.now_ms = now;
    world.creatures.black_ops = z.map.rules.black_ops();
    world.creatures.black_ops_2 = z.map.rules.black_ops_2();
    if !z.host.placed {
        z.host.placed = true;
        z.host.phase_until_ms = now + FIRST_BREAK_MS;
        let rooms: Vec<usize> = (0..z.map.chests.len()).filter(|&i| z.map.chests[i].maybe_start).collect();
        if !rooms.is_empty() {
            z.host.chest = rooms[world.combat_rng_mut().next_index(rooms.len())];
        }
        if z.view.power {
            for i in 0..z.map.doors.len() {
                if z.map.doors[i].electric {
                    open_door(world, tick, &mut z, i, now);
                }
            }
        }
        z.view.blue_eyes = matches!(z.map.name.as_str(), "zm_highrise" | "zm_buried");
        place_all(world, &z);
        lifts::place_all(world, &mut z);
        cabs::place_all(world, &mut z);
        bus::place_all(world, &mut z);
        robots::place_all(world, &mut z);
        lander::place_all(world, &mut z);
        shrine::place_all(world, &mut z);
        hazards::place_all(world, &mut z);
        hedges::place_all(world, &mut z);
        coast::place_all(world, &mut z);
        minecart::place_all(world, &mut z);
        wolves::place_all(world, &mut z);
        diggers::place_all(world, &mut z);
        hacker::place_all(world, &mut z);
        secrets::place_all(world, &mut z);
        gateways::place_all(world, &mut z);
        outpost::place_all(world, &mut z);
        afterlife::place_all(world, &mut z);
        jail_traps::place_all(world, &z);
        benches::place_all(world, &mut z);
        portals::place_all(world, &mut z);
        relics::place_all(world, &mut z, now);
        boxes::place_all(world, &mut z, now);
        beacons::place_all(world, &mut z, now);
        ascent::place_all(&mut z);
        mined::place_all(world, &mut z, now);
        heights::place_all(world, &mut z);
        spire::place_all(&mut z);
        cards::place_all(world, &mut z);
        staffs::place_all(&mut z);
        trials::place_all(world, &mut z);
        chalk::place_all(world, &mut z, now);
        escape::place_all(world, &mut z);
        reckoning::place_all(world, &mut z);
        match z.map.name.as_str() {
            "zombie_cod5_sumpf" | "zm_nuked" => shuffle_perks(world, &mut z, &ZombiePerk::ALL),
            "zombie_temple" => {
                use ZombiePerk::*;
                shuffle_perks(world, &mut z, &[Juggernog, SpeedCola]);
                shuffle_perks(world, &mut z, &[StaminUp, PhdFlopper, Deadshot, DoubleTap]);
            }
            _ => {}
        }
        for gun in &z.map.guns {
            if let Some(yaw) = gun.hang
                && let Some(weapon) = wall_gun(world, &gun.weapon)
            {
                crate::item::place_map_weapon(world, weapon, [gun.origin[0], gun.origin[1], gun.origin[2] + 4.0], yaw - 90.0);
            }
        }
    }
    if !z.host.nav_ready {
        build_paths(world, &mut z);
        put_away(world, &z);
    }
    if z.host.recheck_doors_ms.is_some_and(|at| now >= at) {
        z.host.recheck_doors_ms = None;
        recheck_doors(world, &mut z);
    }
    sync_players(world, &mut z);
    strays::advance(world, &mut z, now);
    floors::advance(world, tick, &mut z, now);
    generators::advance(world, tick, &mut z, now);
    weather::advance(world, tick, &mut z, now);
    wolves::advance(world, tick, &mut z, now);
    afterlife::advance(world, tick, &mut z, cmds, now);
    benches::advance(world, tick, &mut z, now);
    gear::buttons(world, tick, &mut z, cmds, now);
    drone::buttons(world, tick, &mut z, cmds, now);
    jet::advance(world, tick, &mut z, cmds, now);
    staffs::buttons(world, tick, &mut z, cmds, now);
    staffs::advance(world, tick, &mut z, now);
    gear::advance(world, tick, &mut z, now);
    drone::advance(world, tick, &mut z, now);
    escape::advance(world, tick, &mut z, now);
    reckoning::advance(world, tick, &mut z, now);
    darts::advance(world, tick, &mut z, now);
    brutus::advance(world, tick, &mut z, now);
    panzer::advance(world, tick, &mut z, now);
    haunt::advance(world, tick, &mut z, now);
    giant::advance(world, tick, &mut z, now);
    soda::advance(world, tick, &mut z, now);
    advance_downed(world, tick, &mut z, now);
    advance_rounds(world, tick, &mut z, now);
    advance_use(world, tick, &mut z, cmds, now);
    advance_box(world, tick, &mut z, now);
    advance_pack(world, tick, &mut z, now);
    advance_busy(world, &mut z, now);
    advance_traps(world, tick, &mut z, now);
    advance_monkeys(world, tick, &mut z, now);
    advance_tips(world, tick, &mut z);
    advance_nuke(world, tick, now);
    advance_teleporter(world, tick, &mut z, now);
    advance_relay(world, tick, &mut z, now);
    lifts::advance(world, tick, &mut z, now);
    cabs::advance(world, tick, &mut z, now);
    bus::advance(world, tick, &mut z, now);
    portals::advance(world, tick, &mut z, now);
    let heard = if z.map.second.portals.is_some() || z.map.second.mined.is_some() || z.map.second.heights.is_some() || z.map.second.spire.is_some() { z.host.secrets.heard.clone() } else { Vec::new() };
    relics::advance(world, tick, &mut z, &heard, now);
    boxes::advance(world, tick, &mut z, now);
    beacons::advance(world, tick, &mut z, now);
    ascent::advance(world, tick, &mut z, &heard, now);
    mined::advance(world, tick, &mut z, &heard, now);
    heights::advance(world, tick, &mut z, &heard, now);
    spire::advance(world, tick, &mut z, &heard, now);
    trials::advance(world, tick, &mut z, &heard, now);
    robots::advance(world, tick, &mut z, now);
    avogadro::advance(world, tick, &mut z, now);
    screechers::advance(world, tick, &mut z, now);
    lander::advance(world, tick, &mut z, now);
    shrine::advance(world, tick, &mut z, now);
    hazards::advance(world, tick, &mut z, now);
    hedges::advance(world, tick, &mut z, now);
    cards::advance(world, tick, &mut z, now);
    special::advance(world, tick, &mut z, now);
    vacuum::advance(world, tick, &mut z, now);
    astronaut::advance(world, tick, &mut z, now);
    coast::advance(world, tick, &mut z, now);
    monkeys::advance(world, tick, &mut z, now);
    minecart::advance(world, tick, &mut z, now);
    diggers::advance(world, tick, &mut z, now);
    hacker::advance(world, &mut z);
    secrets::advance(world, tick, &mut z, now);
    turned::advance(world, tick, &mut z, now);
    gateways::advance(world, tick, &mut z, now);
    thief::advance(world, tick, &mut z, now);
    outpost::advance(world, tick, &mut z, now);
    advance_coming(world, tick, &mut z, now);
    hurry_last(world, &z);
    z.host.gas.retain(|g| now < g.1);
    for i in 0..z.view.players.len() {
        let id = z.view.players[i].id;
        let at = world.player(id).map(|ps| ps.origin);
        z.view.players[i].gassed = z.view.phase != ZombiesPhase::Over
            && (at.is_some_and(|at| z.host.gas.iter().any(|(gas, _)| in_gas(at, *gas)))
                || z.host.special.blurred.iter().chain(&z.host.vacuum.dimmed).any(|b| b.0 == id && now < b.1));
        z.view.players[i].riding = match (&z.host.gate, &z.host.relay.trip) {
            (Gate::Riding { next: Stop::At(_), riders, .. }, _) => riders.contains(&id),
            (_, Some(trip)) => trip.stage == 1 && trip.riders.contains(&id),
            _ => false,
        };
        z.view.players[i].bowie = z.host.players.iter().any(|p| p.id == id && p.bowie) || reckoning::has_fork(&z, id);
    }
    advance_pieces(world, &mut z, now);
    call_back(world, &mut z, now);
    groan(world, tick, &mut z, now);
    let over = z.view.phase == ZombiesPhase::Over && now >= z.host.phase_until_ms;
    world.zombies = Some(z);
    jet::grinds(world, tick);
    bleed_out(world, tick);
    bombs::advance(world, tick, now);
    wolves::strike(world, tick);
    let hits = world.zombies.as_mut().map(|z| std::mem::take(&mut z.host.turned.hits)).unwrap_or_default();
    for (id, by, damage) in hits {
        crate::creatures::struck(world, tick, id, by, damage);
    }
    let harm = world.zombies.as_mut().map(|z| std::mem::take(&mut z.host.harm)).unwrap_or_default();
    for (id, amount, from) in harm {
        harm_player(world, tick, id, amount, Some(from));
    }
    if over {
        crate::score::end_match_now(world, tick);
    }
}

/// Right in front of `id`, facing them.
fn in_front(world: &FrameWorld, id: ClientId) -> Option<plan::Spot> {
    world.player(id).map(|ps| {
        let yaw = ps.viewangles[1].to_radians();
        let at = [ps.origin[0] + 130.0 * yaw.cos(), ps.origin[1] + 130.0 * yaw.sin(), ps.origin[2] + 10.0];
        (at, ps.viewangles[1] + 180.0)
    })
}

/// Testing: what the `zombies …` console command does.
pub(crate) fn cheat(world: &mut FrameWorld, tick: Tick, id: ClientId, op: ZombiesCheat) {
    let now = crate::level_time_ms(tick);
    let Some(mut z) = world.zombies.take() else {
        return;
    };
    match op {
        ZombiesCheat::Points(points) => {
            if let Some(player) = z.player_mut(id) {
                player.points = player.points.saturating_add(points);
            }
        }
        ZombiesCheat::Round(round) => {
            z.view.round = round.max(1) - 1;
            z.view.phase = ZombiesPhase::Break;
            z.host.to_spawn = 0;
            // The dogs, if any, come the round after.
            z.host.next_dog_round = round.max(1) + 1;
            z.host.phase_until_ms = now + 1_000;
        }
        ZombiesCheat::OpenAll => {
            z.host.hurried = true;
            lander::authorize(&mut z);
            for i in 0..z.host.switches.len() {
                z.host.switches[i] = true;
            }
            z.view.power = true;
            generators::take_all(&mut z);
            for i in 0..z.map.doors.len() {
                let unpaid = [plan::CRYPT, plan::CRAZY].contains(&z.map.doors[i].target.as_str());
                if !z.map.doors[i].triggers.is_empty() || z.map.doors[i].electric || unpaid {
                    open_door(world, tick, &mut z, i, now);
                }
            }
        }
        ZombiesCheat::Drop(kind) => {
            let at = world.player(id).map(|ps| {
                let yaw = ps.viewangles[1].to_radians();
                [ps.origin[0] + yaw.cos() * 90.0, ps.origin[1] + yaw.sin() * 90.0, ps.origin[2]]
            });
            if let Some(at) = at {
                drop_power_up(world, tick, PowerUp::ALL[usize::from(kind) % PowerUp::ALL.len()], at);
            }
        }
        ZombiesCheat::Perks => {
            if let Some(player) = z.player_mut(id) {
                player.perks = ZombiePerk::ALL.iter().fold(0, |bits, p| bits | p.bit());
            }
            wear_perks(world, &z, id, true);
        }
        ZombiesCheat::Skip(rounds) => {
            z.view.round = z.view.round.saturating_add(rounds).saturating_sub(1);
            z.view.phase = ZombiesPhase::Break;
            z.host.to_spawn = 0;
            z.host.phase_until_ms = now + 1_000;
        }
        ZombiesCheat::Power => {
            for on in &mut z.host.switches {
                *on = true;
            }
            z.view.power = true;
            generators::take_all(&mut z);
            for i in 0..z.map.doors.len() {
                if z.map.doors[i].electric {
                    open_door(world, tick, &mut z, i, now);
                }
            }
        }
        ZombiesCheat::Kill => director::beat(world),
        ZombiesCheat::Gear(n) => benches::gear_for(world, tick, &mut z, id, usize::from(n)),
        ZombiesCheat::Perk(n) => {
            let perk = ZombiePerk::ALL[usize::from(n) % ZombiePerk::ALL.len()];
            if let Some(player) = z.player_mut(id) {
                player.perks ^= perk.bit();
            }
            wear_perks(world, &z, id, true);
        }
        ZombiesCheat::Pack => {
            if packable(world, &z, id).is_some() {
                if let Some(player) = z.player_mut(id) {
                    player.points += PACK_COST;
                }
                pack_gun(world, tick, &mut z, id);
                // Straight into their hands, wherever they are.
                if let PackState::Working { weapon, .. } = z.host.pack {
                    z.host.pack = PackState::Idle;
                    hand_gun(world, tick, id, weapon, z.room(id));
                }
            }
        }
        ZombiesCheat::Ammo => fill_ammo(world, id, None),
        ZombiesCheat::Parts => benches::try_out(world, tick, &mut z),
        ZombiesCheat::Revive => {
            if z.player(id).is_some_and(|p| p.down) {
                get_up(world, tick, &mut z, id);
            }
            afterlife::all_back(world, tick, &mut z);
        }
        ZombiesCheat::OneShot => z.host.one_shot = !z.host.one_shot,
        ZombiesCheat::Fall => {
            let from = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            z.host.harm.push((id, 1_000, from));
        }
        ZombiesCheat::Ignored => {
            if z.host.ignored.contains(&id) {
                z.host.ignored.retain(|other| *other != id);
            } else {
                z.host.ignored.push(id);
            }
        }
        ZombiesCheat::Status => {
            bus::report(world, &z, id);
            report_zones(world, &z);
            let feet = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            for c in world.creatures.list.iter().filter(|c| c.alive() && c.view.kind != CreatureKind::PowerUp) {
                let v = &c.view;
                let (o, far) = (v.origin, dist2(v.origin, feet).sqrt());
                let (pace, lost, shut) = (c.speed, c.lost, c.shut_in);
                diag::info!(Sim, "zombies: OUT {:?} {} at {o:.0?}, {far:.0} off, {:?}, {pace:.0} a second, lost {lost}, shut in {shut}, climbs {}", v.kind, v.id, v.anim, c.climb.is_some());
            }
            diag::info!(
                Sim,
                "zombies: round {} {:?}, {} out, {} to come, box {} {:?}, pack {:?}, boards {:?}",
                z.view.round, z.view.phase, living_zombies(world), z.host.to_spawn, z.host.chest,
                z.host.box_state, z.host.pack, z.view.boards
            );
            for c in &world.creatures.list {
                let v = &c.view;
                let clip = world.creatures.clip(v.kind, v.anim, v.look, v.anim_seq).map_or("", |c| c.name);
                diag::info!(
                    Sim,
                    "zombies:   {} {:?} at {:.0?} facing {:.0} {:?} {clip} speed {:.0} health {} node {:?}, player at {:.0?}",
                    v.id, v.kind, v.origin, v.angles[1], v.anim, c.speed, c.health, c.node, world.player(id).map(|ps| ps.origin)
                );
            }
        }
        ZombiesCheat::Astronaut if tank::hurry(world, tick, &mut z) => {}
        ZombiesCheat::Astronaut if bus::hurry(&mut z, now) => {}
        ZombiesCheat::Astronaut if !z.view.wolves.is_empty() => afterlife::try_out(world, tick, &mut z, id),
        ZombiesCheat::Digger if z.map.second.portals.is_some() => relics::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Director if robots::hurry(&mut z, now) => {}
        ZombiesCheat::Director if z.map.second.bus.is_some() => {
            let at = in_front(world, id).map(|spot| spot.0);
            screechers::send(world, tick, &mut z, at, now);
        }
        ZombiesCheat::Director if !z.view.wolves.is_empty() => afterlife::light_all(world, tick, &mut z, now),
        ZombiesCheat::Astronaut => {
            let here = in_front(world, id);
            if !astronaut::send(world, tick, &mut z, here, now) {
                diag::info!(Sim, "zombies: nowhere for the astronaut to come in");
            }
        }
        ZombiesCheat::Director => {
            let here = in_front(world, id);
            if !director::send(world, tick, &mut z, here, now) {
                diag::info!(Sim, "zombies: the director is here already or has nowhere to come from");
            }
        }
        ZombiesCheat::Monkeys if z.map.second.generators.is_empty() => monkeys::hurry(&mut z),
        ZombiesCheat::Monkeys => weather::change(&mut z),
        ZombiesCheat::Thief if z.map.second.escape.is_some() => escape::hurry(world, tick, &mut z, now),
        ZombiesCheat::Thief if z.map.second.generators.is_empty() => thief::hurry(&mut z),
        ZombiesCheat::Thief => generators::hurry(&mut z),
        ZombiesCheat::Digger if !z.view.wolves.is_empty() => wolves::feed(&mut z),
        ZombiesCheat::Digger => {
            let now = crate::level_time_ms(tick);
            diggers::hurry(world, &mut z, now);
        }
        ZombiesCheat::Secret if z.map.second.reckoning.is_some() => {
            wolves::enough(&mut z);
            reckoning::hurry(world, tick, &mut z, id, now);
        }
        ZombiesCheat::Secret if z.map.second.mined.is_some() => mined::goes_there(world, &z, id),
        ZombiesCheat::Secret if z.map.second.trials.is_some() => trials::hurry(world, tick, &mut z, now),
        ZombiesCheat::Boxes => boxes::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Ascent if z.map.second.spire.is_some() => spire::hurry(world, tick, &mut z, now),
        ZombiesCheat::Ascent if z.map.second.heights.is_some() => heights::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Ascent if z.map.second.mined.is_some() => mined::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Ascent => ascent::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Tablet => beacons::hurry(world, tick, &mut z, id, now),
        ZombiesCheat::Secret => secrets::hurry(world, tick, &mut z, now),
        ZombiesCheat::Special(_) if z.map.second.hedges.is_some() => hedges::hurry(world, tick, &mut z, now),
        ZombiesCheat::Special(here) if z.map.second.bus.as_ref().is_some_and(|b| b.tank.is_none()) => {
            let at = in_front(world, id).filter(|_| here).map(|spot| spot.0);
            avogadro::send(world, tick, &mut z, at, now);
        }
        ZombiesCheat::Special(here) if !z.map.second.panzers.is_empty() => {
            let at = in_front(world, id).filter(|_| here).map(|spot| spot.0);
            panzer::send(&mut z, at, now);
        }
        ZombiesCheat::Special(here) if !z.map.second.wardens.is_empty() => {
            let at = in_front(world, id).filter(|_| here).map(|spot| spot.0);
            brutus::send(world, tick, &mut z, at, now);
        }
        ZombiesCheat::Special(shrieks) => {
            let kind = if shrieks { CreatureKind::Shrieker } else { CreatureKind::Burner };
            if !special::send(world, tick, &mut z, kind, now) {
                diag::info!(Sim, "zombies: nowhere for a {kind:?} to come up");
            }
        }
        ZombiesCheat::Gun(n) => {
            let guns = z.guns();
            let name = guns[usize::from(n) % guns.len()].as_str();
            match first_of(world, &[name]).or_else(|| wall_gun(world, name)) {
                Some(weapon) => hand_gun(world, tick, id, weapon, z.room(id)),
                None => diag::info!(Sim, "zombies: {name} is not loaded or cannot be used"),
            }
        }
    }
    world.zombies = Some(z);
    if matches!(op, ZombiesCheat::Round(_) | ZombiesCheat::Skip(_) | ZombiesCheat::Kill) {
        crate::creatures::kill_zombies(world, tick, now);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZombiesCheat {
    Points(i32),
    Round(u16),
    OpenAll,
    Drop(u8),
    Perks,
    /// The gun of this number (`Zombies::guns`).
    Gun(u8),
    /// This many rounds on.
    Skip(u16),
    Power,
    /// Every zombie out now.
    Kill,
    /// Gives or takes one perk (its place in `ZombiePerk::ALL`).
    /// What the map's benches give to put down, by number.
    Gear(u8),
    /// Origins' Zombie Blood, soul boxes and challenges.
    Boxes,
    /// The next step of its tablets, then a G-Strike.
    Tablet,
    /// The next step of its great quest.
    Ascent,
    Perk(u8),
    /// Upgrades the gun held, for nothing.
    Pack,
    Ammo,
    Revive,
    /// Every hit kills, on and off.
    OneShot,
    /// Zombies leave this player alone, on and off.
    Ignored,
    /// The burning zombie, or the shrieking one.
    Special(bool),
    Astronaut,
    Director,
    /// The next round is the monkeys'.
    Monkeys,
    /// The next round is the thief's.
    Thief,
    /// Sends one of Moon's excavators, or brings the one under way.
    Digger,
    /// Does the next thing the map's secret asks for.
    Secret,
    /// Finds every part there is; again, builds all of it.
    Parts,
    /// Says in the log where everything is and what it is doing.
    Status,
    /// More than anybody can take.
    Fall,
}

impl ZombiesCheat {
    pub fn to_wire(self) -> (u8, i32) {
        match self {
            Self::Points(n) => (0, n),
            Self::Round(n) => (1, i32::from(n)),
            Self::OpenAll => (2, 0),
            Self::Drop(n) => (3, i32::from(n)),
            Self::Perks => (4, 0),
            Self::Gun(n) => (5, i32::from(n)),
            Self::Status => (6, 0),
            Self::Special(shrieks) => (7, i32::from(shrieks)),
            Self::Astronaut => (8, 0),
            Self::Skip(n) => (9, i32::from(n)),
            Self::Power => (10, 0),
            Self::Kill => (11, 0),
            Self::Perk(n) => (12, i32::from(n)),
            Self::Pack => (13, 0),
            Self::Ammo => (14, 0),
            Self::Revive => (15, 0),
            Self::OneShot => (16, 0),
            Self::Ignored => (17, 0),
            Self::Director => (18, 0),
            Self::Monkeys => (19, 0),
            Self::Digger => (20, 0),
            Self::Secret => (21, 0),
            Self::Thief => (22, 0),
            Self::Parts => (23, 0),
            Self::Fall => (24, 0),
            Self::Gear(n) => (25, i32::from(n)),
            Self::Boxes => (26, 0),
            Self::Tablet => (27, 0),
            Self::Ascent => (28, 0),
        }
    }

    pub fn from_wire((tag, n): (u8, i32)) -> Option<Self> {
        Some(match tag {
            0 => Self::Points(n),
            1 => Self::Round(n as u16),
            2 => Self::OpenAll,
            3 => Self::Drop(n as u8),
            4 => Self::Perks,
            5 => Self::Gun(n as u8),
            6 => Self::Status,
            7 => Self::Special(n != 0),
            8 => Self::Astronaut,
            9 => Self::Skip(n as u16),
            10 => Self::Power,
            11 => Self::Kill,
            12 => Self::Perk(n as u8),
            13 => Self::Pack,
            14 => Self::Ammo,
            15 => Self::Revive,
            16 => Self::OneShot,
            17 => Self::Ignored,
            18 => Self::Director,
            19 => Self::Monkeys,
            20 => Self::Digger,
            21 => Self::Secret,
            22 => Self::Thief,
            23 => Self::Parts,
            24 => Self::Fall,
            25 => Self::Gear(n as u8),
            26 => Self::Boxes,
            27 => Self::Tablet,
            28 => Self::Ascent,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_survive_the_wire() {
        for hint in [
            ZombieHint::Door { cost: 750 },
            ZombieHint::Ammo { weapon: 12, cost: 250 },
            ZombieHint::Perk { perk: 2, cost: 1_500 },
            ZombieHint::Revive { player: ClientId(3) },
            ZombieHint::NeedsPower,
        ] {
            assert_eq!(ZombieHint::from_wire(hint.to_wire()), Some(hint));
        }
        assert_eq!(ZombieHint::from_wire((0, 0, 0)), None);
    }
}

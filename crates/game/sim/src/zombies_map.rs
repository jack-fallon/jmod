//! What a Zombies map says about its round: where players and zombies start,
//! the boarded windows, the doors, guns, perks, mystery boxes and power
//! switches, and the paths zombies walk. Read from the map's entity text.

mod gateways;
mod coast;
mod lander;
mod diggers;
mod minecart;
mod monkeys;
mod lifts;
mod floors;
mod generators;
mod wolves;
mod escape;
mod reckoning;
mod portals;
mod robots;
mod trials;
pub use reckoning::Reckoning;
mod benches;
pub use benches::{Gear, Gives, KEY, THINGS, Thing, Where};
mod afterlife;
mod cabs;
mod cards;
pub use cabs::Cab;
mod giant;
pub use giant::Giant;
mod bus;
pub use ascent::Ascent;
pub use heights::{Emblem, Heights};
pub use hedges::Hedges;
pub use spire::Spire;
pub use cards::Cards;
pub use mined::{Hop, Mined};
pub use boxes::{Boxes, Lying, SoulBox};
pub use shrine::Volume as BoxVolume;
pub use portals::{CRAZY, CRYPT, Portals, Stand};
pub use robots::{Robot, Robots, Tread};
pub use trials::{FIRST_RELAY, LAST_RELAY, RELAYS, Trials};
pub use bus::{Bus, Entry, LEAVES_AT, STOPS, Tank, Way, WayNode};
mod second;
mod outpost;
mod lighthouse;
mod sundial;
mod countdown;
mod ascent;
mod hedges;
mod heights;
mod mined;
mod spire;
mod boxes;
mod secrets;
mod shrine;
mod hazards;

pub use gateways::{ThiefWay, Gateway, Gateways, PACK_ZONE};
pub use outpost::{Outpost, Pad, on_earth};
pub use coast::{Coast, Thrower};
pub use diggers::{Digger, Diggers};
pub use minecart::{Minecart, Track};
pub use monkeys::Monkeys;
pub use lighthouse::Lighthouse;
pub use sundial::Sundial;
pub use countdown::{Countdown, Push};
pub use secrets::{Casimir, FlyTrap, Secrets};
pub use shrine::{Corners, Shrine};
pub use hazards::{Hazards, Maze, Wall as MazeWall};
pub use lander::{Lander, LanderPad};
pub use lifts::{Lift, LiftKind};
/// In `ZombiesView::flags`: Mob of the Dead's cable car has power.
pub const CABLE_CAR_RUNS: u8 = 1;
pub use escape::Escape;
pub use floors::Floor;
pub use generators::{Generator, generator_of};
pub use wolves::{Wolf, Wolves};
pub(crate) use afterlife::tell_sides;
pub use afterlife::{is_shown, Afterlife, Cell, ShockBox, Wakes};
pub use second::Second;

use std::collections::HashMap;

/// A perk a machine sells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZombiePerk {
    Juggernog,
    SpeedCola,
    QuickRevive,
    DoubleTap,
    PhdFlopper,
    StaminUp,
    Deadshot,
    MuleKick,
    Tombstone,
    WhosWho,
    ElectricCherry,
    VultureAid,
}

impl ZombiePerk {
    pub const ALL: [Self; 12] = [
        Self::Juggernog,
        Self::SpeedCola,
        Self::QuickRevive,
        Self::DoubleTap,
        Self::PhdFlopper,
        Self::StaminUp,
        Self::Deadshot,
        Self::MuleKick,
        Self::Tombstone,
        Self::WhosWho,
        Self::ElectricCherry,
        Self::VultureAid,
    ];

    fn of(specialty: &str) -> Option<Self> {
        Some(match specialty {
            "specialty_armorvest" => Self::Juggernog,
            "specialty_fastreload" => Self::SpeedCola,
            "specialty_quickrevive" => Self::QuickRevive,
            "specialty_rof" => Self::DoubleTap,
            "specialty_flakjacket" => Self::PhdFlopper,
            "specialty_longersprint" => Self::StaminUp,
            "specialty_deadshot" => Self::Deadshot,
            "specialty_additionalprimaryweapon" => Self::MuleKick,
            "specialty_scavenger" => Self::Tombstone,
            "specialty_finalstand" => Self::WhosWho,
            "specialty_grenadepulldeath" => Self::ElectricCherry,
            "specialty_nomotionsensor" => Self::VultureAid,
            _ => return None,
        })
    }

    pub const fn bit(self) -> u16 {
        1 << self as u8
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Juggernog => "Juggernog",
            Self::SpeedCola => "Speed Cola",
            Self::QuickRevive => "Quick Revive",
            Self::DoubleTap => "Double Tap",
            Self::PhdFlopper => "PhD Flopper",
            Self::StaminUp => "Stamin-Up",
            Self::Deadshot => "Deadshot Daiquiri",
            Self::MuleKick => "Mule Kick",
            Self::Tombstone => "Tombstone Soda",
            Self::WhosWho => "Who's Who",
            Self::ElectricCherry => "Electric Cherry",
            Self::VultureAid => "Vulture Aid Elixir",
        }
    }

    pub const fn cost(self) -> i32 {
        match self {
            Self::Juggernog => 2_500,
            Self::SpeedCola => 3_000,
            Self::QuickRevive => 1_500,
            Self::DoubleTap | Self::PhdFlopper | Self::StaminUp | Self::Tombstone | Self::WhosWho | Self::ElectricCherry => 2_000,
            Self::VultureAid => 3_000,
            Self::Deadshot => 1_500,
            Self::MuleKick => 4_000,
        }
    }
}

/// How a piece of a door gets out of the way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    /// It is there one moment and gone the next.
    #[default]
    Vanish,
    Slide([f32; 3]),
    Turn([f32; 3]),
    /// Floats up and is gone.
    Lift,
    /// Hangs turned by this until it comes down to where the map has it.
    Settle([f32; 3]),
    /// Away until then.
    Appear,
}

impl Motion {
    /// It is walked on once opened, not before.
    pub const fn arrives(self) -> bool {
        matches!(self, Self::Settle(_) | Self::Appear)
    }
}

/// A brush or a model of the map that moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    /// Its place in the map's entity list, once matched to the loaded map.
    pub ordinal: Option<u32>,
    /// Its brush model, 0 for a model.
    pub cmodel: u32,
    pub model: String,
    pub origin: [f32; 3],
    pub angles: [f32; 3],
    pub motion: Motion,
}

/// Whose numbers, guns and prices a map plays by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rules {
    #[default]
    CodOnline,
    BlackOps,
    BlackOps2,
}

impl Rules {
    /// Either Black Ops: the second plays by the first's rules but where it
    /// says otherwise.
    pub const fn black_ops(self) -> bool {
        matches!(self, Self::BlackOps | Self::BlackOps2)
    }

    pub const fn black_ops_2(self) -> bool {
        matches!(self, Self::BlackOps2)
    }

    /// What a zombie's swing takes off.
    pub const fn zombie_damage(self) -> i32 {
        if self.black_ops() { 60 } else { 50 }
    }

    pub const fn juggernog_health(self) -> i32 {
        if self.black_ops() { 160 } else { 250 }
    }

    /// A lone player with Quick Revive is down this long.
    pub const fn self_revive_ms(self) -> i32 {
        if self.black_ops() { 10_000 } else { 8_000 }
    }

    /// How often Quick Revive can be bought alone.
    pub const fn lone_revives(self) -> u8 {
        if self.black_ops() { 3 } else { u8::MAX }
    }

    /// The pace zombies are sent at in `round`; Black Ops raises it only
    /// once a round is over.
    pub const fn pace(self, round: u32) -> u32 {
        if !self.black_ops() {
            round * 8
        } else if round <= 1 {
            1
        } else {
            (round - 1) * 8
        }
    }

    /// Points for a kill.
    pub const fn kill_points(self, hit: Hit) -> i32 {
        match (self, hit) {
            (_, Hit::Knife) => 130,
            (_, Hit::Head) => 100,
            (Self::BlackOps | Self::BlackOps2, Hit::Neck) => 70,
            (_, Hit::Neck | Hit::Torso) => 60,
            (Self::BlackOps | Self::BlackOps2, Hit::Limb) => 50,
            (_, Hit::Limb) => 60,
        }
    }

    pub fn wall_price(self, weapon: &str) -> i32 {
        if !self.black_ops() {
            return wall_price(weapon);
        }
        if self.black_ops_2() {
            match weapon.trim_end_matches("_zm") {
                "870mcs" => return 1_500,
                "claymore" => return 1_000,
                "tazer_knuckles" => return 6_000,
                _ => {}
            }
        }
        match weapon.trim_end_matches("_zm") {
            "frag_grenade" | "stielhandgranate" | "sticky_grenade" => 250,
            "zombie_kar98k" | "zombie_type99_rifle" => 200,
            "m14" | "rottweil72" => 500,
            "zombie_m1carbine" | "zombie_m1garand" | "zombie_gewehr43" => 600,
            "m16" | "ak74u" | "zombie_stg44" | "zombie_thompson" => 1_200,
            "zombie_doublebarrel" | "zombie_doublebarrel_sawed" => 1_200,
            "ithaca" | "zombie_shotgun" | "zombie_fg42" | "kar98k_scoped_zombie" => 1_500,
            "zombie_bar" => 1_800,
            "zombie_bar_bipod" => 2_500,
            "bowie_knife" => 3_000,
            _ => 1_000,
        }
    }
}

/// Where the shot that counted landed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hit {
    Head,
    Neck,
    #[default]
    Torso,
    Limb,
    Knife,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnKind {
    #[default]
    Zombie,
    Dog,
    /// Drops from the roof on all fours.
    Crawler,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spawner {
    pub origin: [f32; 3],
    pub yaw: f32,
    pub kind: SpawnKind,
    pub way: SpawnWay,
    /// The part of the map it belongs to, where the map is divided up.
    pub zone: Option<usize>,
}

/// What the maps call the pieces of a window's barricade: planks, Five's
/// planks and glass, Ascension's bars, Moon's vents.
const BOARDS: [&str; 4] = ["board", "repair_board", "bar", "barricade_vents"];

/// How one comes into the map there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnWay {
    /// On foot, or out of the ground where there is no window on its way.
    #[default]
    Walks,
    Rises,
    /// Out of the ceiling.
    Falls,
}

/// A part of the map whose spawners run while someone is in or beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    pub name: String,
    /// The brushes that fill it, and where each stands.
    pub cmodels: Vec<(u32, [f32; 3])>,
    /// Their boxes in the world, once matched to the loaded map.
    pub boxes: Vec<([f32; 3], [f32; 3])>,
}

/// What joins two zones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Always,
    Door(usize),
    Power,
}

/// A window zombies tear open and climb through.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub outside: [f32; 3],
    pub inside: [f32; 3],
    /// In the order they are torn off.
    pub boards: Vec<Piece>,
    /// What comes off and goes back with each.
    pub beside: Vec<Vec<Piece>>,
    /// What stands there instead until it is first torn off: whole planks,
    /// the glass of an office door.
    pub whole: Vec<Option<Piece>>,
}

impl Window {
    /// Everything that is board `i` once it has been put back.
    pub fn board(&self, i: usize) -> impl Iterator<Item = &Piece> {
        self.boards.get(i).into_iter().chain(self.beside.get(i).into_iter().flatten())
    }

    /// Everything that is board `i` from the start.
    pub fn first(&self, i: usize) -> impl Iterator<Item = &Piece> {
        let whole = self.whole.get(i).and_then(Option::as_ref);
        whole.into_iter().chain(self.board(i).filter(move |_| whole.is_none()))
    }
}

/// A door or a pile of debris to buy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    pub target: String,
    /// The map's name for its being open.
    flag: String,
    pub triggers: Vec<[f32; 3]>,
    pub cost: i32,
    /// Opens with the power instead.
    pub electric: bool,
    /// Opens while a turbine feeds it.
    pub local: bool,
    pub debris: bool,
    pub pieces: Vec<Piece>,
    /// How long it takes, where that is not the usual.
    pub lasts_ms: Option<i32>,
}

impl Door {
    /// Whether the map calls its being open `flag`.
    pub fn opens(&self, flag: &str) -> bool {
        self.flag.split(',').any(|f| f.trim() == flag)
    }

    /// Either end of Shangri-La's water slide.
    pub fn leads_to_slide(&self) -> bool {
        matches!(self.flag.as_str(), "cave01_to_cave02" | "pressure_to_cave01")
    }
}

/// The door of the cabinet that opens when its gun is bought.
pub const CABINET: &str = "weapon_cabinet";

#[derive(Clone, Debug, PartialEq)]
pub struct WallGun {
    pub origin: [f32; 3],
    pub weapon: String,
    /// The gun is hung here by the match, facing this way out of the wall
    /// (the map has its own model where this is `None`).
    pub hang: Option<f32>,
    /// The map's own model of it: only its chalk shows until one is sold.
    pub shown: Option<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PerkMachine {
    pub origin: [f32; 3],
    pub perk: ZombiePerk,
    /// The machine itself.
    pub stand: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chest {
    pub origin: [f32; 3],
    pub start: bool,
    /// One Kino der Toten may start with; it picks any but the foyer's.
    pub maybe_start: bool,
    pub yaw: f32,
    pub lid: Option<Piece>,
    pub body: Option<Piece>,
    /// What lies there while the box is elsewhere.
    pub heap: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switch {
    pub origin: [f32; 3],
    pub lever: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZombieMap {
    /// The map's file name.
    pub name: String,
    pub rules: Rules,
    pub zones: Vec<Zone>,
    pub links: Vec<(usize, usize, Link)>,
    /// Origin and yaw.
    pub starts: Vec<([f32; 3], f32)>,
    pub spawners: Vec<Spawner>,
    pub windows: Vec<Window>,
    /// Brushes the map's own script would have moved away before the first
    /// round.
    pub cleared: Vec<Piece>,
    /// Chalk outlines and blood that the map keeps as pieces of their own.
    pub standing: Vec<Piece>,
    pub doors: Vec<Door>,
    pub guns: Vec<WallGun>,
    pub perks: Vec<PerkMachine>,
    pub pack: Option<[f32; 3]>,
    /// Where the Bowie knife hangs.
    pub bowie: Option<[f32; 3]>,
    pub bowie_shown: Option<Piece>,
    /// Where the Galvaknuckles are sold.
    pub tazer: Option<[f32; 3]>,
    /// Before the perk machines, where lying down pays in Der Riese.
    pub tips: Vec<[f32; 3]>,
    pub sickle: bool,
    pub chests: Vec<Chest>,
    pub switches: Vec<Switch>,
    pub traps: Vec<Trap>,
    pub teleporter: Option<Teleporter>,
    pub relay: Option<Relay>,
    pub lifts: Vec<Lift>,
    pub lander: Option<Lander>,
    pub shrine: Option<Shrine>,
    pub hazards: Option<Hazards>,
    pub coast: Option<Coast>,
    pub secrets: Secrets,
    pub monkeys: Option<Monkeys>,
    pub minecart: Option<Minecart>,
    pub diggers: Option<Diggers>,
    /// Where one comes out of a black hole.
    pub exits: Vec<Spot>,
    /// Where its special zombies come up, and which way they face.
    pub specials: Vec<([f32; 3], f32)>,
    pub gateways: Option<Gateways>,
    pub outpost: Option<Outpost>,
    /// What only the second game's maps have.
    pub second: Second,
    pub nodes: Vec<[f32; 3]>,
    /// Climbs: from, to.
    pub climbs: Vec<([f32; 3], [f32; 3])>,
}

/// A stretch of floor that kills, for a while and a price.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trap {
    /// Where it is switched on.
    pub uses: Vec<[f32; 3]>,
    pub kind: TrapKind,
    pub cost: i32,
    /// How long it kills, and how long it rests after.
    pub lasts_ms: i32,
    pub rests_ms: i32,
    /// Thrown while it runs.
    pub levers: Vec<Piece>,
    /// The log on its axle, with its wheel.
    pub blades: Vec<Piece>,
    pub cmodel: u32,
    pub origin: [f32; 3],
    /// Its corners, once the collision is known.
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// Where it burns or sparks.
    pub flames: Vec<[f32; 3]>,
    /// Its switches' lamps, red and green.
    pub lights: [Vec<Piece>; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrapKind {
    #[default]
    Electric,
    Fire,
    /// Shi No Numa's log on an axle.
    Flogger,
    /// Mob of the Dead's.
    Fan,
    Acid,
    Tower,
}

impl Trap {
    pub fn holds(&self, at: [f32; 3]) -> bool {
        self.bounds.is_some_and(|(low, high)| {
            (0..2).all(|i| at[i] > low[i] - 12.0 && at[i] < high[i] + 12.0) && at[2] > low[2] - 60.0 && at[2] < high[2]
        })
    }
}

/// Origin and yaw.
pub type Spot = ([f32; 3], f32);

/// Kino der Toten's way up to the projection room.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Teleporter {
    pub pad: [f32; 3],
    /// The other end, where one comes back.
    pub mainframe: [f32; 3],
    pub between: Vec<Spot>,
    pub upstairs: Vec<Spot>,
    pub back: Vec<Spot>,
    /// Rooms it may stop in on the way back.
    pub detours: Vec<Spot>,
    /// Its cable, dark and lit.
    pub cables: [Option<Piece>; 2],
}

/// Der Riese's three pads: each is linked to the mainframe against the
/// clock, and with all three its door lets go of the Pack-a-Punch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relay {
    pub pads: Vec<[f32; 3]>,
    /// Where the link is made.
    pub core: [f32; 3],
    pub between: Vec<Spot>,
    pub back: Vec<Spot>,
    pub shutter: Option<Piece>,
    /// The door that stands for the way in.
    pub way_in: Option<usize>,
    /// Where each trip leaves a power-up.
    pub bonus: Option<[f32; 3]>,
}

type Entity<'a> = HashMap<&'a str, &'a str>;

fn vec3(text: &str) -> Option<[f32; 3]> {
    let mut parts = text.split_ascii_whitespace().map(|v| v.parse::<f32>().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn text<'a>(e: &Entity<'a>, key: &str) -> &'a str {
    e.get(key).copied().unwrap_or("")
}

fn at(e: &Entity<'_>, key: &str) -> [f32; 3] {
    vec3(text(e, key)).unwrap_or_default()
}

fn flat2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

fn entities(source: &str) -> Vec<Entity<'_>> {
    source
        .split('}')
        .map(|block| {
            block
                .lines()
                .filter_map(|line| {
                    let mut quoted = line.split('"').skip(1).step_by(2);
                    Some((quoted.next()?, quoted.next()?))
                })
                .collect::<Entity<'_>>()
        })
        .filter(|e| !e.is_empty())
        .collect()
}

fn piece(e: &Entity<'_>, motion: Motion) -> Piece {
    let model = text(e, "model");
    Piece {
        ordinal: None,
        cmodel: model.strip_prefix('*').and_then(|n| n.parse().ok()).unwrap_or(0),
        model: model.to_owned(),
        origin: at(e, "origin"),
        angles: at(e, "angles"),
        motion,
    }
}

fn spawner(e: &Entity<'_>, kind: SpawnKind) -> Spawner {
    Spawner { origin: at(e, "origin"), yaw: at(e, "angles")[1], kind, way: SpawnWay::Walks, zone: None }
}

/// The spots `name`'s spawners send their dead to, when they have any: many
/// more than there are spawners.
fn spots(e: &Entity<'_>, of: &[&Entity<'_>], way: SpawnWay) -> Vec<Spawner> {
    let mut here = spawner(e, SpawnKind::Zombie);
    here.way = way;
    if of.is_empty() {
        return vec![here];
    }
    of.iter().map(|spot| Spawner { origin: at(spot, "origin"), yaw: at(spot, "angles")[1], ..here.clone() }).collect()
}

/// Which doors join Kino der Toten's zones; the map's script knows, its
/// entities do not.
const LINKS: &[(&str, &str, &str)] = &[
    // Kino der Toten.
    ("foyer_zone", "foyer2_zone", ""),
    ("foyer_zone", "vip_zone", "magic_box_foyer1"),
    ("foyer2_zone", "crematorium_zone", "magic_box_crematorium1"),
    ("foyer_zone", "crematorium_zone", "magic_box_crematorium1"),
    ("vip_zone", "dining_zone", "vip_to_dining"),
    ("crematorium_zone", "alleyway_zone", "magic_box_alleyway1"),
    ("dining_zone", "dressing_zone", "dining_to_dressing"),
    ("dressing_zone", "stage_zone", "magic_box_dressing1"),
    ("stage_zone", "west_balcony_zone", "magic_box_west_balcony2"),
    ("theater_zone", "foyer2_zone", "power"),
    ("theater_zone", "stage_zone", "power"),
    ("west_balcony_zone", "alleyway_zone", "magic_box_west_balcony1"),
    ("theater_zone", "foyer_zone", "power"),
    // Nacht der Untoten.
    ("start_zone", "box_zone", "start_2_box"),
    ("start_zone", "upstairs_zone", "start_2_upstairs"),
    ("box_zone", "upstairs_zone", "box_2_upstairs"),
    // Verrückt.
    ("west_downstairs_zone", "west2_downstairs_zone", "power"),
    ("west2_downstairs_zone", "north_downstairs_zone", "north_door1"),
    ("north_downstairs_zone", "north_upstairs_zone", "north_upstairs_blocker"),
    ("north_upstairs_zone", "north2_upstairs_zone", "upstairs_north_door1"),
    ("north2_upstairs_zone", "kitchen_upstairs_zone", "upstairs_north_door2"),
    ("kitchen_upstairs_zone", "power_upstairs_zone", "magic_box_north"),
    ("west_downstairs_zone", "south_upstairs_zone", "south_upstairs_blocker"),
    ("south_upstairs_zone", "south2_upstairs_zone", "south_access_1"),
    ("south2_upstairs_zone", "power_upstairs_zone", "magic_box_south"),
    // Shi No Numa.
    ("center_building_upstairs", "center_building_upstairs_buy", "unlock_hospital_upstairs"),
    ("center_building_upstairs", "center_building_combined", "unlock_hospital_downstairs"),
    ("center_building_upstairs_buy", "center_building_combined", "unlock_hospital_upstairs"),
    ("center_building_upstairs_buy", "center_building_combined", "unlock_hospital_downstairs"),
    ("center_building_combined", "northeast_outside", "ne_magic_box"),
    ("center_building_combined", "northwest_outside", "nw_magic_box"),
    ("center_building_combined", "southeast_outside", "se_magic_box"),
    ("center_building_combined", "southwest_outside", "sw_magic_box"),
    ("northeast_outside", "northeast_building", "northeast_building_unlocked"),
    ("northwest_outside", "northwest_building", "northwest_building_unlocked"),
    ("southeast_outside", "southeast_building", "southeast_building_unlocked"),
    ("southwest_outside", "southwest_building", "southwest_building_unlocked"),
    // Der Riese.
    ("receiver_zone", "outside_east_zone", "enter_outside_east"),
    ("receiver_zone", "outside_west_zone", "enter_outside_west"),
    ("wnuen_zone", "outside_east_zone", "enter_wnuen_building"),
    ("wnuen_zone", "wnuen_bridge_zone", "enter_wnuen_loading_dock"),
    ("warehouse_bottom_zone", "outside_west_zone", "enter_warehouse_building"),
    ("warehouse_bottom_zone", "warehouse_top_zone", "enter_warehouse_second_floor"),
    ("warehouse_top_zone", "bridge_zone", "enter_warehouse_second_floor"),
    // The bridge comes down.
    ("wnuen_bridge_zone", "bridge_zone", "power"),
    ("warehouse_top_zone", "bridge_zone", "power"),
    ("tp_east_zone", "wnuen_zone", "enter_tp_east"),
    ("tp_east_zone", "outside_east_zone", "enter_tp_east"),
    ("tp_south_zone", "outside_south_zone", "enter_tp_south"),
    ("tp_west_zone", "warehouse_top_zone", "enter_tp_west"),
    // Five.
    ("conference_level1", "hallway_level1", "conf1_hall1"),
    ("hallway3_level1", "hallway_level1", "conf1_hall1"),
    ("conference_level2", "war_room_zone_south", "war_room_entry"),
    ("conference_level2", "war_room_zone_north", "war_room_special"),
    ("war_room_zone_top", "war_room_zone_south", "war_room_stair"),
    ("war_room_zone_top", "war_room_zone_north", "war_room_stair"),
    ("war_room_zone_south", "war_room_zone_north", "war_room_stair"),
    ("war_room_zone_south", "war_room_zone_north", "war_room_west"),
    ("war_room_zone_north", "war_room_zone_elevator", "war_room_elevator"),
    ("labs_elevator", "labs_hallway1", "labs_enabled"),
    ("labs_hallway1", "labs_hallway2", "labs_enabled"),
    ("labs_hallway2", "labs_zone1", "lab1_level3"),
    ("labs_hallway1", "labs_zone2", "lab2_level3"),
    ("labs_hallway2", "labs_zone2", "lab2_level3"),
    ("labs_hallway1", "labs_zone3", "lab3_level3"),
    // Ascension.
    ("access_tunnel_zone", "base_entry_zone", "base_entry_group"),
    ("storage_zone", "storage_zone2", "storage_group"),
    ("power_building", "base_entry_zone2", "power_group"),
    ("north_path_zone", "roof_connector_zone", "roof_connector_dropoff"),
    ("north_path_zone", "under_rocket_zone", "rocket_group"),
    ("control_room_zone", "under_rocket_zone", "rocket_group"),
    ("centrifuge_zone", "centrifuge_zone2", ""),
    ("centrifuge_zone", "centrifuge2power_zone", "centrifuge2power"),
    ("base_entry_zone2", "centrifuge2power_zone", "power2centrifuge"),
    ("access_tunnel_zone", "centrifuge_zone", "tunnel_centrifuge_entry"),
    ("base_entry_zone", "base_entry_zone2", "base_entry_2_power"),
    ("power_building", "power_building_roof", "power_interior_2_roof"),
    ("north_catwalk_zone3", "roof_connector_zone", "catwalks_2_shed"),
    ("access_tunnel_zone", "storage_zone", "base_entry_2_storage"),
    ("access_tunnel_zone", "storage_zone2", "base_entry_2_storage"),
    ("storage_lander_zone", "storage_zone", "storage_lander_area"),
    ("storage_lander_zone", "storage_zone2", "storage_lander_area"),
    ("north_path_zone", "base_entry_zone2", "base_entry_2_north_path"),
    ("power_building_roof", "roof_connector_zone", "power_catwalk_access"),
    // Call of the Dead.
    ("start_zone", "lighthouse1_zone", "lighthouse_enter"),
    ("start_cave_zone", "lighthouse1_zone", "lighthouse_lagoon_enter"),
    ("start_cave_zone", "rear_lagoon_zone", "lighthouse_lagoon_enter"),
    ("start_zone", "start_beach_zone", "start_beach_group"),
    ("start_beach_zone", "start_cave_zone", "start_beach_group"),
    ("start_zone", "shipfront_bottom_zone", "enter_shipfront_bottom"),
    ("shipfront_bottom_zone", "shipfront_near_zone", "enter_shipfront_bottom"),
    ("shipfront_bottom_zone", "shipfront_near_zone", "plankA_enter"),
    ("shipfront_near_zone", "shipfront_far_zone", "shipfront_far_enter"),
    ("shipfront_near_zone", "shipfront_2_beach_zone", "enter_shipfront_bottom"),
    ("shipfront_near_zone", "shipfront_2_beach_zone", "plankA_enter"),
    ("shipfront_storage_zone", "shipfront_far_zone", "shipfront_deck_storage"),
    ("shipfront_bottom_zone", "shipfront_storage_zone", "shipfront_bottom_storage"),
    ("shipfront_near_zone", "shipback_near_zone", "plankA_enter"),
    ("shipback_near_zone", "shipback_far_zone", "shipback_far_enter"),
    ("shipback_near_zone", "shipback_near2_zone", "shipback_level2_enter"),
    ("shipback_near2_zone", "shipback_level3_zone", "ship_house3"),
    ("residence1_zone", "residence_roof_zone", "residence_beach_group"),
    ("residence_roof_zone", "beach_zone2", "residence_beach_group"),
    ("beach_zone2", "beach_zone", "side_beach_debris"),
    ("shipback_near_zone", "beach_zone", "plankB_enter"),
    ("residence_roof_zone", "lighthouse2_zone", "balcony_enter"),
    ("residence1_zone", "lighthouse1_zone", "res_2_lighthouse1"),
    ("start_zone", "residence1_zone", "lighthouse_residence_front"),
    ("lighthouse1_zone", "lighthouse2_zone", "lighthouse2_enter"),
    ("catwalk_zone", "lighthouse2_zone", "catwalk_enter"),
    // Shangri-La.
    ("temple_start_zone", "pressure_plate_zone", "start_to_pressure"),
    ("temple_start_zone", "waterfall_upper1_zone", "start_to_waterfall_upper"),
    ("pressure_plate_zone", "cave_tunnel_zone", "pressure_to_cave01"),
    ("caves1_zone", "cave_tunnel_zone", "pressure_to_cave01"),
    ("waterfall_lower_zone", "waterfall_tunnel_zone", "waterfall_to_tunnel"),
    ("waterfall_tunnel_zone", "waterfall_tunnel_a_zone", "waterfall_to_tunnel"),
    ("waterfall_tunnel_a_zone", "waterfall_upper_zone", "waterfall_to_tunnel"),
    ("waterfall_upper1_zone", "waterfall_upper_zone", "start_to_waterfall_upper"),
    ("waterfall_upper1_zone", "waterfall_upper_zone", "waterfall_to_tunnel"),
    ("caves1_zone", "caves2_zone", "cave01_to_cave02"),
    ("caves3_zone", "power_room_zone", "cave03_to_power"),
    ("caves_water_zone", "power_room_zone", "cave_water_to_power"),
    ("caves_water_zone", "waterfall_lower_zone", "cave_water_to_waterfall"),
    ("caves2_zone", "caves3_zone", "cave01_to_cave02"),
    ("caves2_zone", "caves3_zone", "cave02_to_cave_water"),
    ("caves2_zone", "caves3_zone", "cave03_to_power"),
    // Moon.
    ("airlock_bridge_zone", "bridge_zone", "receiving_exit"),
    ("airlock_bridge_zone", "water_zone", "receiving_exit"),
    ("bridge_zone", "water_zone", "receiving_exit"),
    ("airlock_west_zone", "water_zone", "catacombs_west"),
    ("airlock_west_zone", "cata_left_start_zone", "catacombs_west"),
    ("water_zone", "cata_left_start_zone", "catacombs_west"),
    ("cata_left_start_zone", "cata_left_middle_zone", "tunnel_6_door1"),
    ("airlock_east_zone", "water_zone", "catacombs_east"),
    ("airlock_east_zone", "cata_right_start_zone", "catacombs_east"),
    ("cata_right_start_zone", "water_zone", "catacombs_east"),
    ("airlock_east2_zone", "generator_zone", "catacombs_east4"),
    ("airlock_east2_zone", "cata_right_end_zone", "catacombs_east4"),
    ("airlock_west2_zone", "cata_left_middle_zone", "catacombs_west4"),
    ("airlock_west2_zone", "generator_zone", "catacombs_west4"),
    ("cata_right_start_zone", "cata_right_middle_zone", "tunnel_11_door1"),
    ("cata_right_middle_zone", "cata_right_end_zone", "tunnel_11_door2"),
    ("airlock_generator_zone", "generator_zone", "generator_exit_east"),
    ("airlock_generator_zone", "generator_exit_east_zone", "generator_exit_east"),
    ("airlock_digsite_zone", "enter_forest_east_zone", "exit_dig_east"),
    ("airlock_digsite_zone", "tower_zone_east", "exit_dig_east"),
    ("airlock_biodome_zone", "forest_zone", "forest_enter_digsite"),
    ("airlock_biodome_zone", "tower_zone_east2", "forest_enter_digsite"),
    ("forest_zone", "tower_zone_east2", "forest_enter_digsite"),
    ("tower_zone_east", "tower_zone_east2", "digsite_group"),
    ("airlock_labs_2_biodome", "enter_forest_east_zone", "enter_forest_east"),
    ("airlock_labs_2_biodome", "forest_zone", "enter_forest_east"),
    ("enter_forest_east_zone", "generator_exit_east_zone", "dig_enter_east"),
    // Nuketown Zombies.
    ("culdesac_yellow_zone", "culdesac_green_zone", ""),
    ("culdesac_yellow_zone", "openhouse2_f1_zone", "culdesac_2_openhouse2_f1"),
    ("openhouse2_f1_zone", "openhouse2_backyard_zone", "openhouse2_f1_2_openhouse2_backyard"),
    ("openhouse2_f1_zone", "openhouse2_f2_zone", "openhouse2_f1_2_openhouse2_f2"),
    ("openhouse2_f2_zone", "openhouse2_backyard_zone", "openhouse2_backyard_2_openhouse2_f2"),
    ("culdesac_green_zone", "openhouse1_f1_zone", "culdesac_2_openhouse1_f1"),
    ("openhouse1_f1_zone", "openhouse1_backyard_zone", "openhouse1_f1_2_openhouse1_backyard"),
    ("openhouse1_f1_zone", "openhouse1_f2_zone", "openhouse1_f2_openhouse1_f1"),
    ("openhouse1_f2_zone", "openhouse1_backyard_zone", "openhouse1_backyard_2_openhouse1_f2"),
    ("culdesac_green_zone", "truck_zone", "culdesac_2_truck"),
    ("culdesac_yellow_zone", "truck_zone", "culdesac_2_truck"),
    ("openhouse2_backyard_zone", "ammo_door_zone", "openhouse2_backyard_2_ammo_door"),
    // Town.
    ("zone_tow", "zone_town_north", ""),
    ("zone_tow", "zone_town_south", ""),
    ("zone_tow", "zone_town_east", ""),
    ("zone_tow", "zone_town_west", ""),
    ("zone_town_west", "zone_town_west2", ""),
    ("zone_tow", "zone_bar", "OnTowDoorBar"),
    ("zone_town_north", "zone_bar", "OnTowDoorBar"),
    ("zone_tow", "zone_ban", "OnTowDoorBan"),
    ("zone_town_north", "zone_ban", "OnTowDoorBan"),
    ("zone_ban", "zone_ban_vault", "OnTowDoorBan"),
    ("zone_tow", "zone_town_barber", "OnTowDoorBarber"),
    ("zone_town_west", "zone_town_barber", "OnTowDoorBarber"),
    ("zone_town_west2", "zone_town_barber", "OnTowDoorBarber"),
    ("zone_town_south", "zone_town_barber", "OnTowDoorBarber"),
    // Farm and Bus Depot.
    ("zone_far_ext", "zone_brn", ""),
    ("zone_far_ext", "zone_farm_house", "open_farmhouse"),
    ("zone_pri", "zone_station_ext", "OnPriDoorYar2"),
    ("zone_pri", "zone_pri2", ""),
    // All of TranZit.
    ("zone_trans_2", "zone_trans_2b", ""),
    ("zone_trans_2b", "zone_station_ext", ""),
    ("zone_town_south", "zone_town_church", ""),
    ("zone_trans_pow_ext1", "zone_trans_7", ""),
    ("zone_far", "zone_far_ext", "OnFarm_enter"),
    ("zone_pri2", "zone_station_ext", "OnPriDoorYar"),
    ("zone_roadside_west", "zone_din", "OnGasDoorDin"),
    ("zone_roadside_west", "zone_gas", ""),
    ("zone_roadside_east", "zone_gas", ""),
    ("zone_roadside_east", "zone_gar", "OnGasDoorGar"),
    ("zone_trans_diner", "zone_roadside_west", ""),
    ("zone_trans_diner", "zone_gas", ""),
    ("zone_trans_diner2", "zone_roadside_east", ""),
    ("zone_gas", "zone_din", "OnGasDoorDin"),
    ("zone_gas", "zone_gar", "OnGasDoorGar"),
    ("zone_diner_roof", "zone_din", "OnGasDoorDin"),
    ("zone_amb_cornfield", "zone_cornfield_prototype", ""),
    ("zone_prr", "zone_pow", "OnPowDoorRR"),
    ("zone_pcr", "zone_prr", "OnPowDoorRR"),
    ("zone_pcr", "zone_pow_warehouse", "OnPowDoorWH"),
    ("zone_pow", "zone_pow_warehouse", "OnPowDoorWH"),
    ("zone_tbu", "zone_tow", "vault_opened"),
    // Die Rise.
    ("zone_green_start", "zone_green_level1", "green_start_door"),
    ("zone_green_start", "zone_green_escape_pod", ""),
    ("zone_green_escape_pod", "zone_green_escape_pod_ground", ""),
    ("zone_blue_level4a", "zone_green_escape_pod_ground", ""),
    ("zone_blue_level5", "zone_green_escape_pod_ground", ""),
    ("zone_green_level1", "zone_green_level2a", ""),
    ("zone_green_level1", "zone_green_level2b", ""),
    ("zone_green_level2a", "zone_green_level2b", "green_level2_door2"),
    ("zone_green_level2a", "zone_green_level3b", ""),
    ("zone_green_level2b", "zone_green_level3a", ""),
    ("zone_green_level3a", "zone_green_level3d", ""),
    ("zone_orange_level1", "zone_green_level3d", ""),
    ("zone_green_level3b", "zone_green_level3c", "green_level3_door2"),
    ("zone_orange_level1", "zone_orange_level2", ""),
    ("zone_orange_elevator_shaft_bottom", "zone_orange_level3a", ""),
    ("zone_orange_level3a", "zone_orange_level3b", "zone_orange_level3a_to_level3b"),
    ("zone_blue_level5", "zone_blue_level4b", "blocker_blue_level_4_to_5"),
    ("zone_blue_level4a", "zone_blue_level4b", "blue_level4_door2"),
    ("zone_blue_level4a", "zone_blue_level4c", "blue_level4_door1"),
    ("zone_blue_level2a", "zone_blue_level2b", "blue_level2_door1"),
    ("zone_blue_level2b", "zone_blue_level1a", "blue_level2_door2"),
    ("zone_blue_level1a", "zone_blue_level1b", ""),
    ("zone_blue_level1a", "zone_blue_level1c", ""),
    ("zone_blue_level2a", "zone_blue_level2c", "blocker_blue_level2a_to_level2c"),
    ("zone_blue_level1b", "zone_blue_level2d", ""),
    ("zone_blue_level2d", "zone_blue_level2c", "blocker_blue_level1b_to_level2c"),
    ("zone_green_level3b", "zone_blue_level1c", ""),
    // Mob of the Dead.
    ("zone_library", "zone_start", ""),
    ("zone_library", "zone_cellblock_west", "activate_cellblock_west"),
    ("zone_library", "zone_start", "activate_cellblock_west"),
    ("zone_cellblock_east", "zone_start", "activate_cellblock_east"),
    ("zone_library", "zone_start", "activate_cellblock_east"),
    ("zone_cellblock_west", "zone_cellblock_west_barber", "activate_cellblock_barber"),
    ("zone_cellblock_west_warden", "zone_cellblock_west_barber", "activate_cellblock_barber"),
    ("zone_cellblock_west_warden", "zone_cellblock_west_barber", "activate_cellblock_gondola"),
    ("zone_cellblock_west", "zone_cellblock_west_gondola", "activate_cellblock_gondola"),
    ("zone_cellblock_west_barber", "zone_cellblock_west_gondola", "activate_cellblock_gondola"),
    ("zone_cellblock_west_gondola", "zone_cellblock_east", "activate_cellblock_gondola"),
    ("zone_cellblock_west_gondola", "zone_infirmary", "activate_cellblock_infirmary"),
    ("zone_infirmary_roof", "zone_infirmary", "activate_cellblock_infirmary"),
    ("zone_cellblock_west_gondola", "zone_cellblock_west_barber", "activate_cellblock_infirmary"),
    ("zone_cellblock_west_gondola", "zone_cellblock_west", "activate_cellblock_infirmary"),
    ("zone_cellblock_west_barber", "zone_cellblock_west_warden", "activate_cellblock_infirmary"),
    ("zone_cellblock_west_barber", "zone_cellblock_east", "activate_cellblock_east_west"),
    ("zone_cellblock_west_barber", "zone_cellblock_west_warden", "activate_cellblock_east_west"),
    ("zone_cellblock_west_warden", "zone_warden_office", "activate_warden_office"),
    ("zone_cellblock_west_warden", "zone_citadel_warden", "activate_cellblock_citadel"),
    ("zone_cellblock_west_warden", "zone_cellblock_west_barber", "activate_cellblock_citadel"),
    ("zone_citadel", "zone_citadel_warden", "activate_cellblock_citadel"),
    ("zone_citadel", "zone_citadel_shower", "activate_cellblock_citadel"),
    ("zone_cellblock_east", "zone_cafeteria", "activate_cafeteria"),
    ("zone_cafeteria", "zone_cafeteria_end", "activate_cafeteria"),
    ("zone_cellblock_east", "cellblock_shower", "activate_shower_room"),
    ("cellblock_shower", "zone_citadel_shower", "activate_shower_citadel"),
    ("zone_citadel_shower", "zone_citadel", "activate_shower_citadel"),
    ("zone_citadel", "zone_citadel_warden", "activate_shower_citadel"),
    ("zone_cafeteria", "zone_infirmary", "activate_infirmary"),
    ("zone_cafeteria", "zone_cafeteria_end", "activate_infirmary"),
    ("zone_infirmary_roof", "zone_infirmary", "activate_infirmary"),
    ("zone_roof", "zone_roof_infirmary", "activate_roof"),
    ("zone_roof_infirmary", "zone_infirmary_roof", "activate_roof"),
    ("zone_citadel", "zone_citadel_stairs", "activate_citadel_stair"),
    ("zone_citadel", "zone_citadel_shower", "activate_citadel_stair"),
    ("zone_citadel", "zone_citadel_warden", "activate_citadel_stair"),
    ("zone_citadel_stairs", "zone_citadel_basement", "activate_citadel_basement"),
    ("zone_citadel_basement", "zone_citadel_basement_building", "activate_citadel_basement"),
    ("zone_citadel_basement", "zone_citadel_basement_building", "activate_basement_building"),
    ("zone_citadel_basement_building", "zone_studio", "activate_basement_building"),
    ("zone_citadel_basement", "zone_studio", "activate_basement_building"),
    ("zone_citadel_basement_building", "zone_dock_gondola", "activate_basement_gondola"),
    ("zone_citadel_basement", "zone_citadel_basement_building", "activate_basement_gondola"),
    ("zone_dock", "zone_dock_gondola", "activate_basement_gondola"),
    ("zone_studio", "zone_dock", "activate_dock_sally"),
    ("zone_dock_gondola", "zone_dock", "activate_dock_sally"),
    ("zone_dock", "zone_dock_gondola", "gondola_roof_to_dock"),
    ("zone_cellblock_west", "zone_cellblock_west_gondola", "gondola_dock_to_roof"),
    ("zone_cellblock_west_barber", "zone_cellblock_west_gondola", "gondola_dock_to_roof"),
    ("zone_cellblock_west_barber", "zone_cellblock_west_warden", "gondola_dock_to_roof"),
    ("zone_cellblock_west_gondola", "zone_cellblock_east", "gondola_dock_to_roof"),
    ("zone_cellblock_west_gondola", "zone_cellblock_west_gondola_dock", "activate_cellblock_infirmary"),
    ("zone_cellblock_west_gondola", "zone_cellblock_west_gondola_dock", "activate_cellblock_gondola"),
    ("zone_cellblock_west_gondola", "zone_cellblock_west_gondola_dock", "gondola_dock_to_roof"),
    // Buried. They fall in from above.
    ("zone_start", "zone_tunnels_center", ""),
    ("zone_tunnels_center", "zone_tunnels_north", ""),
    ("zone_tunnels_north", "zone_tunnels_north2", "tunnels2courthouse"),
    ("zone_tunnels_south", "zone_tunnels_south2", "tunnel2saloon"),
    ("zone_tunnels_south3", "zone_tunnels_south2", ""),
    ("zone_tunnels_center", "zone_tunnels_south", ""),
    ("zone_street_lightwest", "zone_general_store", "general_store_door1"),
    ("zone_street_lighteast", "zone_general_store", ""),
    ("zone_street_darkwest", "zone_general_store", "general_store_door2"),
    ("zone_street_lightwest", "zone_morgue_upstairs", ""),
    ("zone_street_fountain", "zone_mansion_lawn", "mansion_lawn_door1"),
    ("zone_street_darkwest", "zone_gun_store", "gun_store_door1"),
    ("zone_stables", "zone_street_lightwest", ""),
    ("zone_street_darkwest", "zone_street_darkwest_nook", "darkwest_nook_door1"),
    ("zone_street_darkwest", "zone_general_store", "general_store_door3"),
    ("zone_street_darkwest_nook", "zone_stables", "stables_door2"),
    ("zone_street_darkeast", "zone_underground_bar", "bar_door1"),
    ("zone_street_darkeast", "zone_street_darkeast_nook", ""),
    ("zone_underground_courthouse2", "zone_underground_courthouse", ""),
    ("zone_street_lighteast", "zone_underground_courthouse", "courthouse_door1"),
    ("zone_street_lightwest", "zone_underground_jail", "jail_door1"),
    ("zone_street_lightwest", "zone_street_lightwest_alley", "jail_jugg"),
    ("zone_underground_jail", "zone_underground_jail2", ""),
    ("zone_underground_jail2", "zone_street_lightwest", ""),
    ("zone_street_lighteast", "zone_candy_store", "candy_store_door1"),
    ("zone_candy_store", "zone_candy_store_floor2", ""),
    ("zone_toy_store_floor2", "zone_candy_store_floor2", ""),
    ("zone_toy_store", "zone_toy_store_floor2", ""),
    ("zone_street_darkeast", "zone_toy_store_floor2", ""),
    ("zone_street_darkeast", "zone_toy_store", "candy_store_door2"),
    ("zone_street_lighteast", "zone_candy_store_floor2", "candy2lighteast"),
    ("zone_street_darkeast", "zone_candy_store_floor2", ""),
    ("zone_toy_store_tunnel", "zone_toy_store_floor2", ""),
    ("zone_street_lighteast", "zone_street_fountain", ""),
    ("zone_street_fountain", "zone_church_graveyard", ""),
    ("zone_church_graveyard", "zone_church_main", "church_door1"),
    ("zone_church_main", "zone_church_upstairs", "church_door1"),
    ("zone_gun_store", "zone_tunnel_gun2stables", "gunshop2tunnel"),
    ("zone_tunnel_gun2saloon", "zone_underground_bar", ""),
    ("zone_maze", "zone_mansion_backyard", "mansion_door1"),
    ("zone_maze", "zone_maze_staircase", "mansion_door1"),
    ("zone_stables", "zone_tunnel_gun2stables2", ""),
    ("zone_tunnel_gun2stables2", "zone_tunnel_gun2stables", ""),
    // Origins.
    ("zone_start", "zone_start_a", ""),
    ("zone_start", "zone_start_b", ""),
    ("zone_start_a", "zone_start_b", ""),
    ("zone_start_a", "zone_bunker_1a", "activate_zone_bunker_1"),
    ("zone_bunker_1a", "zone_bunker_1", "activate_zone_bunker_1"),
    ("zone_bunker_1a", "zone_bunker_1", "activate_zone_bunker_3a"),
    ("zone_bunker_1", "zone_bunker_3a", "activate_zone_bunker_3a"),
    ("zone_bunker_3a", "zone_bunker_3b", "activate_zone_bunker_3a"),
    ("zone_bunker_3a", "zone_bunker_3b", "activate_zone_bunker_3b"),
    ("zone_bunker_3b", "zone_bunker_5a", "activate_zone_bunker_3b"),
    ("zone_bunker_5a", "zone_bunker_5b", "activate_zone_bunker_3b"),
    ("zone_start_b", "zone_bunker_2a", "activate_zone_bunker_2"),
    ("zone_bunker_2a", "zone_bunker_2", "activate_zone_bunker_2"),
    ("zone_bunker_2a", "zone_bunker_2", "activate_zone_bunker_4a"),
    ("zone_bunker_2", "zone_bunker_4a", "activate_zone_bunker_4a"),
    ("zone_bunker_4a", "zone_bunker_4b", "activate_zone_bunker_4a"),
    ("zone_bunker_4a", "zone_bunker_4c", "activate_zone_bunker_4a"),
    ("zone_bunker_4b", "zone_bunker_4f", "activate_zone_bunker_4a"),
    ("zone_bunker_4c", "zone_bunker_4d", "activate_zone_bunker_4a"),
    ("zone_bunker_4c", "zone_bunker_4e", "activate_zone_bunker_4a"),
    ("zone_bunker_4e", "zone_bunker_tank_c1", "activate_zone_bunker_4a"),
    ("zone_bunker_4e", "zone_bunker_tank_d", "activate_zone_bunker_4a"),
    ("zone_bunker_tank_c", "zone_bunker_tank_c1", "activate_zone_bunker_4a"),
    ("zone_bunker_tank_d", "zone_bunker_tank_d1", "activate_zone_bunker_4a"),
    ("zone_bunker_4a", "zone_bunker_4b", "activate_zone_bunker_4b"),
    ("zone_bunker_4a", "zone_bunker_4c", "activate_zone_bunker_4b"),
    ("zone_bunker_4b", "zone_bunker_4f", "activate_zone_bunker_4b"),
    ("zone_bunker_4c", "zone_bunker_4d", "activate_zone_bunker_4b"),
    ("zone_bunker_4c", "zone_bunker_4e", "activate_zone_bunker_4b"),
    ("zone_bunker_4b", "zone_bunker_5a", "activate_zone_bunker_4b"),
    ("zone_bunker_5a", "zone_bunker_5b", "activate_zone_bunker_4b"),
    ("zone_bunker_4e", "zone_bunker_tank_c1", "activate_zone_bunker_4b"),
    ("zone_bunker_4e", "zone_bunker_tank_d", "activate_zone_bunker_4b"),
    ("zone_bunker_tank_c", "zone_bunker_tank_c1", "activate_zone_bunker_4b"),
    ("zone_bunker_tank_d", "zone_bunker_tank_d1", "activate_zone_bunker_4b"),
    ("zone_bunker_tank_a", "zone_nml_7", "activate_zone_nml"),
    ("zone_bunker_tank_a", "zone_nml_7a", "activate_zone_nml"),
    ("zone_bunker_tank_a", "zone_bunker_tank_a1", "activate_zone_nml"),
    ("zone_bunker_tank_a1", "zone_bunker_tank_a2", "activate_zone_nml"),
    ("zone_bunker_tank_a1", "zone_bunker_tank_b", "activate_zone_nml"),
    ("zone_bunker_tank_b", "zone_bunker_tank_c", "activate_zone_nml"),
    ("zone_bunker_tank_c", "zone_bunker_tank_c1", "activate_zone_nml"),
    ("zone_bunker_tank_d", "zone_bunker_tank_d1", "activate_zone_nml"),
    ("zone_bunker_tank_d1", "zone_bunker_tank_e", "activate_zone_nml"),
    ("zone_bunker_tank_e", "zone_bunker_tank_e1", "activate_zone_nml"),
    ("zone_bunker_tank_e1", "zone_bunker_tank_e2", "activate_zone_nml"),
    ("zone_bunker_tank_e1", "zone_bunker_tank_f", "activate_zone_nml"),
    ("zone_bunker_tank_f", "zone_nml_1", "activate_zone_nml"),
    ("zone_bunker_5b", "zone_nml_2a", "activate_zone_nml"),
    ("zone_nml_0", "zone_nml_1", "activate_zone_nml"),
    ("zone_nml_0", "zone_nml_farm", "activate_zone_farm"),
    ("zone_nml_1", "zone_nml_2", "activate_zone_nml"),
    ("zone_nml_1", "zone_nml_4", "activate_zone_nml"),
    ("zone_nml_1", "zone_nml_20", "activate_zone_nml"),
    ("zone_nml_2", "zone_nml_2a", "activate_zone_nml"),
    ("zone_nml_2", "zone_nml_2b", "activate_zone_nml"),
    ("zone_nml_2", "zone_nml_3", "activate_zone_nml"),
    ("zone_nml_3", "zone_nml_4", "activate_zone_nml"),
    ("zone_nml_3", "zone_nml_13", "activate_zone_nml"),
    ("zone_nml_4", "zone_nml_5", "activate_zone_nml"),
    ("zone_nml_4", "zone_nml_13", "activate_zone_nml"),
    ("zone_nml_5", "zone_nml_farm", "activate_zone_farm"),
    ("zone_nml_6", "zone_nml_2b", "activate_zone_nml"),
    ("zone_nml_6", "zone_nml_7", "activate_zone_nml"),
    ("zone_nml_6", "zone_nml_7a", "activate_zone_nml"),
    ("zone_nml_6", "zone_nml_8", "activate_zone_nml"),
    ("zone_nml_7", "zone_nml_7a", "activate_zone_nml"),
    ("zone_nml_7", "zone_nml_9", "activate_zone_nml"),
    ("zone_nml_7", "zone_nml_10", "activate_zone_nml"),
    ("zone_nml_8", "zone_nml_10a", "activate_zone_nml"),
    ("zone_nml_8", "zone_nml_14", "activate_zone_nml"),
    ("zone_nml_8", "zone_nml_16", "activate_zone_nml"),
    ("zone_nml_9", "zone_nml_7a", "activate_zone_nml"),
    ("zone_nml_9", "zone_nml_9a", "activate_zone_nml"),
    ("zone_nml_9", "zone_nml_11", "activate_zone_nml"),
    ("zone_nml_10", "zone_nml_10a", "activate_zone_nml"),
    ("zone_nml_10", "zone_nml_11", "activate_zone_nml"),
    ("zone_nml_10a", "zone_nml_12", "activate_zone_nml"),
    ("zone_nml_10a", "zone_village_4", "activate_zone_nml"),
    ("zone_nml_11", "zone_nml_9a", "activate_zone_nml"),
    ("zone_nml_11", "zone_nml_11a", "activate_zone_nml"),
    ("zone_nml_11", "zone_nml_12", "activate_zone_nml"),
    ("zone_nml_12", "zone_nml_11a", "activate_zone_nml"),
    ("zone_nml_12", "zone_nml_12a", "activate_zone_nml"),
    ("zone_nml_13", "zone_nml_15", "activate_zone_nml"),
    ("zone_nml_14", "zone_nml_15", "activate_zone_nml"),
    ("zone_nml_15", "zone_nml_17", "activate_zone_nml"),
    ("zone_nml_15a", "zone_nml_14", "activate_zone_nml"),
    ("zone_nml_15a", "zone_nml_15", "activate_zone_nml"),
    ("zone_nml_16", "zone_nml_2b", "activate_zone_nml"),
    ("zone_nml_16", "zone_nml_16a", "activate_zone_nml"),
    ("zone_nml_16", "zone_nml_18", "activate_zone_ruins"),
    ("zone_nml_17", "zone_nml_17a", "activate_zone_nml"),
    ("zone_nml_17", "zone_nml_18", "activate_zone_ruins"),
    ("zone_nml_18", "zone_nml_19", "activate_zone_nml"),
    ("zone_nml_farm", "zone_nml_celllar", "activate_zone_farm"),
    ("zone_nml_farm", "zone_nml_farm_1", "activate_zone_farm"),
    ("zone_nml_19", "ug_bottom_zone", "activate_zone_crypt"),
    ("zone_village_0", "zone_nml_15", "activate_zone_village_0"),
    ("zone_village_0", "zone_village_4b", "activate_zone_village_0"),
    ("zone_village_1", "zone_village_1a", "activate_zone_village_0"),
    ("zone_village_1", "zone_village_2", "activate_zone_village_1"),
    ("zone_village_1", "zone_village_4b", "activate_zone_village_0"),
    ("zone_village_1", "zone_village_5b", "activate_zone_village_0"),
    ("zone_village_2", "zone_village_3", "activate_zone_village_1"),
    ("zone_village_3", "zone_village_3a", "activate_zone_village_1"),
    ("zone_village_3", "zone_ice_stairs", "activate_zone_village_1"),
    ("zone_ice_stairs", "zone_ice_stairs_1", "activate_zone_village_1"),
    ("zone_village_3a", "zone_village_3b", "activate_zone_village_1"),
    ("zone_village_4", "zone_nml_14", "activate_zone_village_0"),
    ("zone_village_4", "zone_village_4a", "activate_zone_village_0"),
    ("zone_village_4", "zone_village_4b", "activate_zone_village_0"),
    ("zone_village_5", "zone_nml_4", "activate_zone_village_0"),
    ("zone_village_5", "zone_village_5a", "activate_zone_village_0"),
    ("zone_village_5a", "zone_village_5b", "activate_zone_village_0"),
    ("zone_village_6", "zone_village_5b", "activate_zone_village_0"),
    ("zone_village_6", "zone_village_6a", "activate_zone_village_0"),
    ("zone_chamber_0", "zone_chamber_1", "activate_zone_chamber"),
    ("zone_chamber_0", "zone_chamber_3", "activate_zone_chamber"),
    ("zone_chamber_0", "zone_chamber_4", "activate_zone_chamber"),
    ("zone_chamber_1", "zone_chamber_2", "activate_zone_chamber"),
    ("zone_chamber_1", "zone_chamber_3", "activate_zone_chamber"),
    ("zone_chamber_1", "zone_chamber_4", "activate_zone_chamber"),
    ("zone_chamber_1", "zone_chamber_5", "activate_zone_chamber"),
    ("zone_chamber_2", "zone_chamber_4", "activate_zone_chamber"),
    ("zone_chamber_2", "zone_chamber_5", "activate_zone_chamber"),
    ("zone_chamber_3", "zone_chamber_4", "activate_zone_chamber"),
    ("zone_chamber_3", "zone_chamber_6", "activate_zone_chamber"),
    ("zone_chamber_3", "zone_chamber_7", "activate_zone_chamber"),
    ("zone_chamber_4", "zone_chamber_5", "activate_zone_chamber"),
    ("zone_chamber_4", "zone_chamber_6", "activate_zone_chamber"),
    ("zone_chamber_4", "zone_chamber_7", "activate_zone_chamber"),
    ("zone_chamber_4", "zone_chamber_8", "activate_zone_chamber"),
    ("zone_chamber_5", "zone_chamber_7", "activate_zone_chamber"),
    ("zone_chamber_5", "zone_chamber_8", "activate_zone_chamber"),
    ("zone_chamber_6", "zone_chamber_7", "activate_zone_chamber"),
    ("zone_chamber_7", "zone_chamber_8", "activate_zone_chamber"),
    ("zone_bunker_1", "zone_bunker_1a", "activate_zone_bunker_1_tank"),
    ("zone_bunker_1a", "zone_fire_stairs", "activate_zone_bunker_1_tank"),
    ("zone_fire_stairs", "zone_fire_stairs_1", "activate_zone_bunker_1_tank"),
    ("zone_bunker_2", "zone_bunker_2a", "activate_zone_bunker_2_tank"),
    ("zone_bunker_4a", "zone_bunker_4b", "activate_zone_bunker_4_tank"),
    ("zone_bunker_4a", "zone_bunker_4c", "activate_zone_bunker_4_tank"),
    ("zone_bunker_4c", "zone_bunker_4d", "activate_zone_bunker_4_tank"),
    ("zone_bunker_4c", "zone_bunker_4e", "activate_zone_bunker_4_tank"),
    ("zone_bunker_4e", "zone_bunker_tank_c1", "activate_zone_bunker_4_tank"),
    ("zone_bunker_4e", "zone_bunker_tank_d", "activate_zone_bunker_4_tank"),
    ("zone_bunker_tank_c", "zone_bunker_tank_c1", "activate_zone_bunker_4_tank"),
    ("zone_bunker_tank_d", "zone_bunker_tank_d1", "activate_zone_bunker_4_tank"),
    ("zone_bunker_tank_b", "zone_bunker_6", "activate_zone_bunker_6_tank"),
    ("zone_bunker_1", "zone_bunker_6", "activate_zone_bunker_6_tank"),
    ("zone_bunker_1a", "zone_fire_stairs", "activate_zone_bunker_1"),
    ("zone_fire_stairs", "zone_fire_stairs_1", "activate_zone_bunker_1"),
    ("zone_bunker_1a", "zone_fire_stairs", "activate_zone_bunker_3a"),
    ("zone_fire_stairs", "zone_fire_stairs_1", "activate_zone_bunker_3a"),
    ("zone_nml_9", "zone_air_stairs", "activate_zone_nml"),
    ("zone_air_stairs", "zone_air_stairs_1", "activate_zone_nml"),
    ("zone_nml_celllar", "zone_bolt_stairs", "activate_zone_farm"),
    ("zone_bolt_stairs", "zone_bolt_stairs_1", "activate_zone_farm"),
    ("zone_nml_18", "zone_nml_19", "activate_zone_ruins"),
];

/// A door that opens more ways than its own: its flag, and what that stands for
/// too.
const ALSO: [(&str, &str); 21] = [
    ("power2centrifuge", "power_group"),
    ("tunnel_centrifuge_entry", "base_entry_group"),
    ("base_entry_2_power", "base_entry_group"),
    ("base_entry_2_power", "power_group"),
    ("power_interior_2_roof", "power_group"),
    ("catwalks_2_shed", "roof_connector_dropoff"),
    ("base_entry_2_storage", "storage_group"),
    ("base_entry_2_storage", "base_entry_group"),
    ("base_entry_2_north_path", "power_group"),
    ("base_entry_2_north_path", "roof_connector_dropoff"),
    ("power_catwalk_access", "roof_connector_dropoff"),
    ("lighthouse_enter", "start_beach_group"),
    ("lighthouse_lagoon_enter", "start_beach_group"),
    ("enter_shipfront_bottom", "start_beach_group"),
    ("side_beach_debris", "residence_beach_group"),
    ("balcony_enter", "residence_beach_group"),
    ("res_2_lighthouse1", "residence_beach_group"),
    ("lighthouse_residence_front", "residence_beach_group"),
    ("lighthouse_residence_front", "start_beach_group"),
    ("exit_dig_east", "digsite_group"),
    ("forest_enter_digsite", "digsite_group"),
];

impl ZombieMap {
    /// Joins the zones by the doors between them.
    fn link_zones(&mut self) {
        let zone = |name: &str| self.zones.iter().position(|z| z.name == name);
        let mut links = Vec::new();
        for (a, b, by) in LINKS {
            let Some((a, b)) = zone(a).zip(zone(b)) else {
                continue;
            };
            match *by {
                "" => links.push((a, b, Link::Always)),
                "power" => links.push((a, b, Link::Power)),
                // Any of the ways there will do.
                flag => links.extend(
                    (0..self.doors.len())
                        .filter(|&d| {
                            self.doors[d]
                                .flag
                                .split(',')
                                .any(|f| f.trim() == flag || ALSO.contains(&(f.trim(), flag)))
                        })
                        .map(|d| (a, b, Link::Door(d))),
                ),
            }
        }
        self.links = links;
    }

    /// The plan in a map's entity text; `None` when it has no zombies in it.
    pub fn parse(source: &str) -> Option<Self> {
        let all = entities(source);
        let mut named: HashMap<&str, Vec<&Entity<'_>>> = HashMap::new();
        for e in &all {
            if let Some(name) = e.get("targetname") {
                named.entry(name).or_default().push(e);
            }
        }
        let of = |name: &str| named.get(name).map_or(&[][..], Vec::as_slice);
        let mut map = Self::default();
        let mut homes: Vec<&str> = Vec::new();
        for e in of("initial_spawn_points") {
            map.starts.push((at(e, "origin"), at(e, "angles")[1]));
        }
        // What each part of the map calls its own spots.
        let owned: std::collections::HashSet<&str> = all
            .iter()
            .filter(|e| text(e, "script_noteworthy") == "player_volume")
            .map(|e| text(e, "target"))
            .collect();
        for e in &all {
            let (class, name) = (text(e, "classname"), text(e, "targetname"));
            match class {
                "node_pathnode" if text(e, "target") == "the_bus" => {}
                "node_pathnode" => map.nodes.push(at(e, "origin")),
                "node_negotiation_begin" => {
                    if let Some(end) = of(text(e, "target")).first() {
                        map.climbs.push((at(e, "origin"), at(end, "origin")));
                    }
                }
                // Black Ops 2 marks a spot with every way it can be used.
                "script_struct" if text(e, "script_noteworthy").contains("_location") && (name.ends_with("_spawners") || owned.contains(name)) => {
                    for way in text(e, "script_noteworthy").split(' ') {
                        let (kind, way) = match way {
                            "riser_location" => (SpawnKind::Zombie, SpawnWay::Rises),
                            "faller_location" => (SpawnKind::Zombie, SpawnWay::Falls),
                            "spawn_location" => (SpawnKind::Zombie, SpawnWay::Walks),
                            // Out of the leaves, wherever somebody is.
                            "hedge_location" => (SpawnKind::Zombie, SpawnWay::Rises),
                            "leaper_location" => (SpawnKind::Dog, SpawnWay::Walks),
                            _ => continue,
                        };
                        map.spawners.push(Spawner { way, ..spawner(e, kind) });
                        homes.push(name);
                    }
                }
                "script_struct" if name.ends_with("_dog") => {
                    map.spawners.push(spawner(e, SpawnKind::Dog));
                    homes.push(name.trim_end_matches("_dog"));
                }
                _ if text(e, "script_noteworthy") == "zombie_spawner" => {
                    let way = match text(e, "script_string") {
                        "riser" => SpawnWay::Rises,
                        "faller" => SpawnWay::Falls,
                        _ => {
                            map.spawners.push(spawner(e, SpawnKind::Zombie));
                            homes.push(name);
                            continue;
                        }
                    };
                    // Every spot once, however many spawners share them.
                    let known = map.spawners.iter().zip(&homes).any(|(s, home)| *home == name && s.way == way);
                    let ending = if way == SpawnWay::Rises { "_rise" } else { "_fall" };
                    let at = of(&format!("{name}{ending}"));
                    if !known || at.is_empty() {
                        for spot in spots(e, at, way) {
                            map.spawners.push(spot);
                            homes.push(name);
                        }
                    }
                }
                _ if text(e, "script_noteworthy") == "quad_zombie_spawner" => {
                    map.spawners.push(spawner(e, SpawnKind::Crawler));
                    homes.push(name);
                }
                _ => {}
            }
            if class.starts_with("actor_zombie") {
                map.rules = Rules::BlackOps;
            } else if class.starts_with("actor_zm_") {
                map.rules = Rules::BlackOps2;
            }
        }
        if map.rules.black_ops() {
            let mut fed: Vec<&str> = Vec::new();
            for e in all.iter().filter(|e| text(e, "classname") == "info_volume" && e.contains_key("target")) {
                let name = text(e, "targetname");
                let ours = map.rules.black_ops_2() && text(e, "script_noteworthy") == "player_volume";
                if !ours && !name.ends_with("_zone") && !text(e, "target").ends_with("_spawners") && !LINKS.iter().any(|(a, b, _)| *a == name || *b == name) {
                    continue;
                }
                let at = map.zones.iter().position(|z| z.name == name).unwrap_or_else(|| {
                    map.zones.push(Zone { name: name.to_owned(), ..Zone::default() });
                    fed.push(text(e, "target"));
                    map.zones.len() - 1
                });
                let brush = piece(e, Motion::Vanish);
                map.zones[at].cmodels.push((brush.cmodel, brush.origin));
            }
            for (spawner, home) in map.spawners.iter_mut().zip(&homes) {
                spawner.zone = fed.iter().position(|target| target == home);
            }
        }
        // Verrückt never had its dogs come round.
        // Five has its thief instead.
        if map.rules.black_ops()
            && map.zones.iter().any(|z| matches!(z.name.as_str(), "west_downstairs_zone" | "conference_level1"))
        {
            map.spawners.retain(|s| s.kind != SpawnKind::Dog);
        }
        for e in of("exterior_goal") {
            let outside = at(e, "origin");
            let parts = of(text(e, "target"));
            let mut boards: Vec<_> =
                parts.iter().filter(|p| BOARDS.contains(&text(p, "script_parameters"))).collect();
            boards.sort_by_key(|p| text(p, "script_noteworthy").parse::<u32>().unwrap_or(0));
            let inside = parts
                .iter()
                .find(|p| p.contains_key("radius"))
                .map_or(outside, |p| at(p, "origin"));
            // Where a climb through it ends is well inside.
            let inside = map
                .climbs
                .iter()
                .filter(|(from, _)| flat2(*from, outside) < 80.0 * 80.0)
                .min_by(|a, b| flat2(a.0, outside).total_cmp(&flat2(b.0, outside)))
                .map_or(inside, |(_, to)| *to);
            // A wide window's pieces share their numbers and go together.
            let mut window = Window { outside, inside, ..Window::default() };
            let mut last = None;
            for p in boards {
                let number = text(p, "script_noteworthy");
                let part = piece(p, Motion::Vanish);
                if last.replace(number) == Some(number) && !number.is_empty() {
                    if let Some(beside) = window.beside.last_mut() {
                        beside.push(part);
                    }
                    continue;
                }
                let whole = of(text(p, "target")).iter().find(|w| text(w, "script_parameters") == "unbroken_section");
                window.whole.push(whole.map(|w| piece(w, Motion::Vanish)));
                window.boards.push(part);
                window.beside.push(Vec::new());
            }
            map.windows.push(window);
        }
        for (name, debris) in [("zombie_door", false), ("zombie_debris", true)] {
            for e in of(name) {
                let target = text(e, "target");
                let origin = at(e, "origin");
                // Where nobody can build a turbine, the power opens these too.
                let local = text(e, "script_noteworthy") == "local_electric_door" && !of("turbine_buildable_trigger").is_empty();
                // Both sides of one door name the same pieces.
                if let Some(door) = map.doors.iter_mut().find(|d| d.target == target) {
                    door.triggers.push(origin);
                    continue;
                }
                let pieces = of(target)
                    .iter()
                    .filter(|p| matches!(text(p, "classname"), "script_brushmodel" | "script_model"))
                    .map(|p| {
                        let clip = text(p, "script_noteworthy") == "clip";
                        let motion = if clip {
                            Motion::Vanish
                        } else if let Some(by) = p.get("script_vector").and_then(|v| vec3(v)) {
                            Motion::Slide(by)
                        } else if let Some(by) = p.get("script_angles").and_then(|v| vec3(v)) {
                            // Black Ops' doors turn to these angles, not by them.
                            let from = at(p, "angles");
                            Motion::Turn(if map.rules.black_ops() {
                                std::array::from_fn(|i| (by[i] - from[i] + 540.0).rem_euclid(360.0) - 180.0)
                            } else {
                                by
                            })
                        } else if debris {
                            Motion::Lift
                        } else {
                            Motion::Vanish
                        };
                        piece(p, motion)
                    })
                    .collect();
                map.doors.push(Door {
                    target: target.to_owned(),
                    flag: text(e, "script_flag").to_owned(),
                    triggers: vec![origin],
                    cost: text(e, "zombie_cost").parse().unwrap_or(1_000),
                    electric: text(e, "script_noteworthy").ends_with("electric_door") && !local,
                    local,
                    debris,
                    pieces,
                    lasts_ms: None,
                });
            }
        }
        map.doors.extend(giant::doors(&|name| of(name).to_vec()));
        map.doors.extend(portals::doors(&|name| of(name).to_vec()));
        // Moon's airlocks: buying one lets every door of it slide.
        for e in of("zombie_airlock_buy") {
            let target = text(e, "target");
            if let Some(door) = map.doors.iter_mut().find(|d| d.target == target) {
                door.triggers.push(at(e, "origin"));
                continue;
            }
            let pieces = of(target)
                .iter()
                .filter(|t| text(t, "script_noteworthy") == "zombie_door_airlock")
                .flat_map(|t| of(text(t, "target")).to_vec())
                .filter_map(|p| Some(piece(p, Motion::Slide(vec3(text(p, "script_vector"))?))))
                .collect();
            map.doors.push(Door {
                target: target.to_owned(),
                flag: text(e, "script_flag").to_owned(),
                triggers: vec![at(e, "origin")],
                cost: text(e, "zombie_cost").parse().unwrap_or(1_000),
                pieces,
                ..Door::default()
            });
        }
        let black_ops = map.rules.black_ops();
        let own_model = |e: &Entity<'_>| {
            of(text(e, "target"))
                .iter()
                .find(|m| black_ops && text(m, "classname") == "script_model")
                .map(|m| piece(m, Motion::Vanish))
        };
        for e in of("weapon_upgrade") {
            let weapon = text(e, "zombie_weapon_upgrade");
            if !weapon.is_empty() {
                map.guns.push(WallGun { origin: at(e, "origin"), weapon: weapon.to_owned(), hang: None, shown: own_model(e) });
            }
        }
        map.hang_guns(of("wall_gun_glow").iter().map(|e| (text(e, "gun"), at(e, "origin"), at(e, "angles"))));
        for e in of("zombie_vending") {
            if let Some(perk) = ZombiePerk::of(text(e, "script_noteworthy")) {
                let stand = of(text(e, "target")).iter().find(|m| text(m, "classname") == "script_model");
                map.perks.push(PerkMachine {
                    origin: at(e, "origin"),
                    perk,
                    stand: stand.map(|m| piece(m, Motion::Vanish)),
                });
            }
        }
        map.pack = of("zombie_vending_upgrade").first().map(|e| at(e, "origin"));
        for e in of("claymore_purchase") {
            map.guns.push(WallGun { origin: at(e, "origin"), weapon: "claymore_zm".to_owned(), hang: None, shown: own_model(e) });
        }
        // Shangri-La's stand in for them.
        for e in of("spikemore_purchase") {
            map.guns.push(WallGun { origin: at(e, "origin"), weapon: "spikemore_zm".to_owned(), hang: None, shown: own_model(e) });
        }
        for e in of("betty_purchase") {
            map.guns.push(WallGun { origin: at(e, "origin"), weapon: "mine_bouncing_betty".to_owned(), hang: None, shown: own_model(e) });
        }
        // Nacht der Untoten's sniper rifle is in a cabinet.
        for e in of("weapon_cabinet_use") {
            map.guns.push(WallGun { origin: at(e, "origin"), weapon: "kar98k_scoped_zombie".to_owned(), hang: None, shown: None });
            let leaves = of(e.get("target").map_or("", |t| t));
            map.doors.push(Door {
                target: CABINET.to_owned(),
                pieces: leaves
                    .iter()
                    .map(|leaf| {
                        let left = leaf.get("model").is_some_and(|m| m.contains("ldoor"));
                        piece(leaf, Motion::Turn([0.0, if left { 120.0 } else { -120.0 }, 0.0]))
                    })
                    .collect(),
                ..Door::default()
            });
        }
        map.bowie = of("bowie_upgrade").first().map(|e| at(e, "origin"));
        map.tazer = of("tazer_upgrade").first().map(|e| at(e, "origin"));
        let bumps = of("audio_bump_trigger").iter();
        map.tips = bumps.filter(|e| text(e, "script_sound") == "fly_bump_bottle").map(|e| at(e, "origin")).collect();
        map.bowie_shown = of("bowie_upgrade").iter().chain(of("sickle_upgrade")).find_map(|e| own_model(e));
        // Ascension and Call of the Dead sell a sickle in its place.
        if let Some(e) = of("sickle_upgrade").first() {
            map.bowie = Some(at(e, "origin"));
            map.sickle = true;
        }
        for e in of("treasure_chest_use") {
            let lid = of(text(e, "target")).first();
            let spot = lid.and_then(|l| of(text(l, "target")).first());
            let body = spot.and_then(|s| of(text(s, "target")).first());
            // Black Ops 2's is one model, and a heap where it is not.
            let made = of(&format!("{}_zbarrier", text(e, "script_noteworthy")));
            if let [whole, heap] = made {
                map.chests.push(Chest {
                    origin: at(e, "origin"),
                    maybe_start: text(e, "script_noteworthy").starts_with("start_chest"),
                    start: matches!(text(e, "script_noteworthy"), "start_chest"),
                    yaw: at(whole, "angles")[1],
                    lid: None,
                    body: Some(piece(whole, Motion::Vanish)),
                    heap: Some(piece(heap, Motion::Vanish)),
                });
                continue;
            }
            map.chests.push(Chest {
                heap: None,
                origin: at(e, "origin"),
                maybe_start: !of("theater_curtains").is_empty() && text(e, "script_noteworthy") != "foyer_chest",
                start: matches!(text(e, "script_noteworthy"), "start_chest" | "bunker_start_chest" | "chest"),
                yaw: lid.map_or(0.0, |l| at(l, "angles")[1]),
                lid: lid.map(|l| piece(l, Motion::Turn([0.0, 0.0, 105.0]))),
                body: body.map(|b| piece(b, Motion::Vanish)),
            });
        }
        let levers: Vec<_> = of("elec_switch").iter().chain(of("master_switch")).chain(of("power_switch")).chain(of("elec_switch_left")).chain(of("elec_switch_right")).collect();
        for e in of("use_elec_switch").iter().chain(of("power_trigger_left")).chain(of("power_trigger_right")).chain(of("use_master_switch")).chain(of("use_power_switch")) {
            let origin = at(e, "origin");
            let lever = levers
                .iter()
                .min_by(|a, b| flat2(at(a, "origin"), origin).total_cmp(&flat2(at(b, "origin"), origin)))
                .map(|l| piece(l, Motion::Turn([0.0, 0.0, -90.0])));
            map.switches.push(Switch { origin, lever });
        }
        if let Some(e) = of("powerswitch_buildable_trigger_power").first() {
            // TranZit's is the one its parts become.
            let all = of("powerswitch_p6_zm_buildable_pswitch_hand");
            let hand = all.iter().find(|e| text(e, "classname") == "script_model");
            if let Some(hand) = hand {
                let lever = Some(piece(hand, Motion::Turn([0.0, 0.0, -90.0])));
                map.switches.push(Switch { origin: at(e, "origin"), lever });
            }
        }
        for e in of("zombie_trap") {
            let brush = piece(e, Motion::Vanish);
            let parts = of(text(e, "target"));
            let spots = |class: &str| {
                parts.iter().filter(|p| text(p, "classname") == class).map(|p| at(p, "origin")).collect::<Vec<_>>()
            };
            map.traps.push(Trap {
                uses: spots("trigger_use"),
                kind: if text(e, "script_noteworthy") == "fire" { TrapKind::Fire } else { TrapKind::Electric },
                cost: 1_000,
                lasts_ms: 40_000,
                rests_ms: 60_000,
                levers: Vec::new(),
                blades: Vec::new(),
                cmodel: brush.cmodel,
                origin: brush.origin,
                bounds: None,
                flames: spots("script_struct"),
                lights: Default::default(),
            });
        }
        // The older maps' traps hang on their switches instead.
        for e in all.iter().filter(|e| {
            let name = text(e, "targetname");
            matches!(name, "gas_access" | "elec_trap_trig" | "pendulum_buy_trigger" | "fan_trap_use_trigger" | "acid_trap_trigger" | "tower_trap_activate_trigger") || name.ends_with("_electric_trap")
        }) {
            let flogger = text(e, "targetname") == "pendulum_buy_trigger";
            // The log's switches know it through their levers.
            let own_lever = of(text(e, "target")).first().filter(|_| flogger);
            let target = own_lever.map_or(text(e, "target"), |l| text(l, "target"));
            let parts = of(target);
            let Some(floor) = parts.iter().find(|p| text(p, "classname") == "trigger_multiple") else {
                continue;
            };
            let linked = Some(text(e, "script_linkto")).filter(|to| !to.is_empty());
            let lever = own_lever
                .copied()
                .or_else(|| all.iter().find(|l| linked.is_some_and(|to| text(l, "script_linkname") == to)))
                .map(|l| piece(l, Motion::Turn([180.0, 0.0, 0.0])));
            let brush = piece(floor, Motion::Vanish);
            if let Some(trap) = map.traps.iter_mut().find(|t| t.cmodel == brush.cmodel) {
                trap.uses.push(at(e, "origin"));
                trap.levers.extend(lever);
                continue;
            }
            let log = of(text(floor, "target")).first().filter(|_| flogger);
            let wheel = log.and_then(|l| of(text(l, "target")).first());
            // Mob of the Dead's, by their name, their lamps' and what else moves.
            let (jail, lamps, panel) = match target {
                "fan_trap" => (Some(TrapKind::Fan), "wardens_office", ""),
                "acid_trap" => (Some(TrapKind::Acid), "cafeteria", ""),
                "tower_trap_range_trigger" => (Some(TrapKind::Tower), "docks", "tower_shockbox_door"),
                _ => (None, "", ""),
            };
            // The guns' own spot is named by the ground they cover.
            let guns = of(text(floor, "target")).iter().filter(|_| jail == Some(TrapKind::Tower));
            map.traps.push(Trap {
                uses: vec![at(e, "origin")],
                kind: jail.unwrap_or(if flogger { TrapKind::Flogger } else { TrapKind::Electric }),
                cost: if flogger { 750 } else { 1_000 },
                lasts_ms: if flogger { 30_000 } else { 25_000 },
                rests_ms: if flogger { 45_000 } else { 25_000 },
                levers: lever.into_iter().collect(),
                blades: log.into_iter().chain(wheel).chain(of(panel)).map(|p| piece(p, Motion::Vanish)).collect(),
                cmodel: brush.cmodel,
                origin: brush.origin,
                bounds: None,
                flames: parts
                    .iter()
                    .chain(guns)
                    .filter(|p| text(p, "classname") == "script_struct")
                    .map(|p| at(p, "origin"))
                    .collect(),
                lights: ["red", "green"].map(|lit| {
                    of(&format!("trap_{lit}_{lamps}")).iter().map(|e| piece(e, Motion::Vanish)).collect()
                }),
            });
        }
        map.lifts = lifts::read(&all, &|name| of(name).to_vec(), &mut map.doors);
        map.specials =
            of("special_zombie_spawn").iter().map(|e| (at(e, "origin"), at(e, "angles")[1])).collect();
        if map.rules.black_ops_2() {
            map.tips = map.perks.iter().map(|p| p.origin).collect();
        }
        map.second = second::read(&all, &|name| of(name).to_vec(), &map.chests, &map.doors);
        // A door nobody can buy opens to its shock box.
        for lit in &map.second.afterlife.boxes {
            if let Wakes::Door(door) = lit.wakes
                && map.doors[door].cost == 0
            {
                map.doors[door].electric = true;
            }
        }
        map.shrine = shrine::read(&|name| of(name).to_vec());
        map.hazards = hazards::read(&|name| of(name).to_vec());
        map.secrets = secrets::read(&|name| of(name).to_vec());
        let mut doors = std::mem::take(&mut map.doors);
        map.coast = coast::read(
            &|name| of(name).to_vec(),
            &|name| map.zones.iter().position(|z| z.name == name),
            &mut doors,
        );
        map.doors = doors;
        map.exits = of("struct_black_hole_teleport")
            .iter()
            .map(|e| (at(e, "origin"), at(e, "angles")[1]))
            .collect();
        map.diggers = diggers::read(
            &all,
            &|name| of(name).to_vec(),
            &|name| map.zones.iter().position(|z| z.name == name),
        );
        map.minecart = minecart::read(
            &|name| of(name).to_vec(),
            &|name| map.zones.iter().position(|z| z.name == name),
        );
        map.monkeys = monkeys::read(
            &|name| of(name).to_vec(),
            &|name| map.zones.iter().position(|z| z.name == name),
        );
        // Moon's tunnels as an excavator leaves them.
        for name in ["tunnel_6_destroyed", "tunnel_11_destroyed"] {
            map.cleared.extend(of(name).iter().map(|p| piece(p, Motion::Vanish)));
        }
        // Only ever there to tell zombies the way.
        for name in ["brush_pap_traversal", "brush_pap_side_l", "brush_pap_side_r", "brush_pap_pathing_ramp_l", "brush_pap_pathing_ramp_r"] {
            map.cleared.extend(of(name).iter().map(|p| piece(p, Motion::Vanish)));
        }
        map.standing = all
            .iter()
            .filter(|e| text(e, "classname") == "script_brushmodel")
            .filter(|e| {
                let name = text(e, "targetname");
                let outline = || {
                    ["weapon_upgrade", "betty_purchase", "bowie_upgrade", "sickle_upgrade", "claymore_purchase"]
                        .iter()
                        .flat_map(|kind| of(kind))
                        .flat_map(|gun| of(text(gun, "target")))
                        .any(|model| !name.is_empty() && text(model, "target") == name)
                };
                name.contains("_chalk") || name == "mature_blood" || outline()
            })
            .map(|e| piece(e, Motion::Vanish))
            .collect();
        // Shangri-La's spears bar the way only while they are out, and its
        // meteor comes down in the side quest.
        for trap in of("spear_trap") {
            map.cleared.extend(of(text(trap, "target")).iter().map(|p| piece(p, Motion::Vanish)));
        }
        // Nor is its maze shut to begin with.
        map.cleared.extend(of("maze_path_clip").iter().map(|p| piece(p, Motion::Vanish)));
        map.cleared.extend(of("sq_meteorite").iter().map(|p| piece(p, Motion::Vanish)));
        // Five shuts its traps to the thief alone, and only while they run.
        for name in ["trap_quickrevive_clip", "trap_elevator_clip"] {
            map.cleared.extend(of(name).iter().map(|p| piece(p, Motion::Vanish)));
        }
        map.lander = lander::read(&all, &|name| of(name).to_vec(), &mut map.doors);
        map.outpost = outpost::read(&all, &|name| of(name).to_vec(), &map.zones, &map.perks);
        map.gateways = gateways::read(&|name| of(name).to_vec(), &mut map.doors);
        // Its Pack-a-Punch comes out on the other side of a wall.
        if let (Some(gates), Some(pack)) = (&map.gateways, &mut map.pack) {
            pack[0] = 2.0 * gates.pivot[0] - pack[0];
            pack[1] = 2.0 * gates.pivot[1] - pack[1];
        }
        // Shutters go up with the doors of their laboratory.
        for e in all.iter().filter(|e| text(e, "script_noteworthy") == "lab_shutter") {
            if let (Some(door), Some(by)) =
                (map.doors.iter_mut().find(|d| d.flag == text(e, "script_flag")), vec3(text(e, "script_vector")))
            {
                door.pieces.push(piece(e, Motion::Slide(by)));
            }
        }
        // Der Riese's drawbridge comes down with the power.
        if !of("wnuen_bridge").is_empty() {
            let mut pieces = Vec::new();
            for (name, up) in [("wnuen_bridge", 90.0), ("warehouse_bridge", -90.0)] {
                pieces.extend(of(name).iter().map(|p| piece(p, Motion::Settle([up, 0.0, 0.0]))));
                pieces.extend(of(&format!("{name}_coils")).iter().map(|p| piece(p, Motion::Appear)));
                pieces.extend(of(&format!("{name}_clip")).iter().map(|p| piece(p, Motion::Vanish)));
            }
            map.doors.push(Door {
                target: "bridge".to_owned(),
                electric: true,
                local: false,
                pieces,
                lasts_ms: Some(4_000),
                ..Door::default()
            });
        }
        if let Some(core) = of("trigger_teleport_core").first() {
            let spots = |name: &str| -> Vec<Spot> {
                (0..4)
                    .filter_map(|i| of(&format!("{name}{i}")).first())
                    .map(|e| (at(e, "origin"), at(e, "angles")[1]))
                    .collect()
            };
            map.doors.push(Door {
                target: "pack_door".to_owned(),
                pieces: of("pack_door_clip").iter().map(|p| piece(p, Motion::Vanish)).collect(),
                ..Door::default()
            });
            map.relay = Some(Relay {
                pads: (0..3)
                    .filter_map(|i| of(&format!("trigger_teleport_pad_{i}")).first())
                    .map(|e| at(e, "origin"))
                    .collect(),
                core: at(core, "origin"),
                between: spots("teleport_room_"),
                back: spots("origin_teleport_player_"),
                shutter: of("pack_door").first().map(|e| piece(e, Motion::Vanish)),
                way_in: Some(map.doors.len() - 1),
                bonus: of("teleporter_powerup").first().map(|e| at(e, "origin")),
            });
        } else if let Some(pad) = of("trigger_teleport_pad_0").first() {
            let spots = |name: &str| -> Vec<Spot> {
                (0..4)
                    .filter_map(|i| of(&format!("{name}{i}")).first())
                    .map(|e| (at(e, "origin"), at(e, "angles")[1]))
                    .collect()
            };
            let cable = |name: &str| of(name).first().map(|e| piece(e, Motion::Vanish));
            map.teleporter = Some(Teleporter {
                pad: at(pad, "origin"),
                mainframe: of(text(pad, "target")).first().map_or([0.0; 3], |e| at(e, "origin")),
                between: spots("teleport_room_"),
                upstairs: spots("projroom_teleport_player"),
                back: spots("theater_teleport_player"),
                detours: spots("ee_teleport_player"),
                cables: [cable("teleporter_link_cable_off"), cable("teleporter_link_cable_on")],
            })
            .filter(|t| !t.between.is_empty() && !t.upstairs.is_empty() && !t.back.is_empty());
        }
        // The stage curtain goes up with the power.
        if let Some(clip) = of("theater_curtains_clip").first() {
            map.doors.push(Door {
                target: "theater_curtains".to_owned(),
                flag: String::new(),
                triggers: Vec::new(),
                cost: 0,
                electric: true,
                local: false,
                debris: false,
                pieces: vec![piece(clip, Motion::Vanish)],
                lasts_ms: None,
            });
        }
        map.link_zones();
        // The training map opens as a lesson, through rooms zombies have no
        // paths in. A match starts in the hall behind them, with the way back
        // shut and the lesson's currents across the later doors off.
        if let Some(back) = map.doors.iter().position(|d| d.target == "zm_door_02") {
            for name in ["elec_door_02", "elec_door_04", "elec_door_05", "elec_door_fk"] {
                map.cleared.extend(of(name).iter().map(|p| piece(p, Motion::Vanish)));
            }
            let door = map.doors[back].triggers[0];
            map.doors[back].triggers.clear();
            map.doors.retain(|d| !matches!(d.target.as_str(), "zm_main_gate" | "zm_door_01"));
            let mut near = map.nodes.clone();
            near.retain(|n| n[1] > door[1] + 60.0);
            near.sort_by(|a, b| flat2(*a, door).total_cmp(&flat2(*b, door)));
            map.starts = near.into_iter().take(4).map(|n| (n, 90.0)).collect();
        }
        (!map.starts.is_empty() && !map.spawners.is_empty() && !map.nodes.is_empty()).then_some(map)
    }

    /// Shi No Numa, Der Riese and Kino der Toten have no wall gun of their
    /// own, only the glow of each spot, named for the gun Black Ops sold
    /// there. CoD Online's other maps sell these in the same spots.
    fn hang_guns<'a>(&mut self, glows: impl Iterator<Item = (&'a str, [f32; 3], [f32; 3])>) {
        if !self.guns.is_empty() {
            return;
        }
        for (name, at, angles) in glows {
            let weapon = match name.rsplit("wallbuy_").next().unwrap_or(name).trim_start_matches("glow_").trim_end_matches('_') {
                "m14" => "m14ebr_zm",
                "rottweil72" => "ranger_zm",
                "m16" => "m16_zm",
                "ithaca" => "spas12_zm",
                "mp5" => "mp5k_zm",
                "mp40" => "ump45_zm",
                "mpl" => "uzi_zm",
                "pm63" => "pp2000_zm",
                "ak74u" => "tmp_zm",
                "grenade_bag_chalk" => "frag_grenade_zm",
                "chalk_explosives" => "claymore_zm",
                _ => continue,
            };
            let yaw = angles[1].to_radians();
            // A little out of the wall.
            let origin = [at[0] + 3.0 * yaw.cos(), at[1] + 3.0 * yaw.sin(), at[2]];
            self.guns.push(WallGun { origin, weapon: weapon.to_owned(), hang: Some(angles[1]), shown: None });
        }
    }

    /// The zone `at` is in.
    pub fn zone_at(&self, at: [f32; 3]) -> Option<usize> {
        let of = |up: f32| {
            let mid = [at[0], at[1], at[2] + up];
            self.zones.iter().position(|zone| {
                zone.boxes.iter().any(|(lo, hi)| (0..3).all(|i| mid[i] >= lo[i] && mid[i] <= hi[i]))
            })
        };
        // The roof of TranZit's bus stands out of most.
        let drives = self.second.bus.as_ref().is_some_and(|b| b.tank.is_none());
        of(30.0).or_else(|| of(-90.0).filter(|_| drives))
    }

    /// The zones whose spawners run: those someone is in, and those a door
    /// already open joins to them.
    pub fn live_zones(&self, players: &[[f32; 3]], open: &[bool], power: bool) -> Vec<bool> {
        let mut held = vec![false; self.zones.len()];
        for at in players {
            if let Some(zone) = self.zone_at(*at) {
                held[zone] = true;
            }
        }
        let mut live = held.clone();
        for &(a, b, link) in &self.links {
            let joined = match link {
                Link::Always => true,
                Link::Door(door) => open.get(door).copied().unwrap_or(false),
                Link::Power => power,
            };
            if joined {
                live[a] |= held[b];
                live[b] |= held[a];
            }
        }
        live
    }

    /// The zones one can get to from `at`.
    pub fn reachable(&self, at: [f32; 3], open: &[bool], power: bool) -> Vec<bool> {
        let mut found = vec![false; self.zones.len()];
        if let Some(zone) = self.zone_at(at) {
            found[zone] = true;
        }
        loop {
            let before = found.clone();
            for &(a, b, link) in &self.links {
                let joined = match link {
                    Link::Always => true,
                    Link::Door(door) => open.get(door).copied().unwrap_or(false),
                    Link::Power => power,
                };
                if joined && (found[a] || found[b]) {
                    (found[a], found[b]) = (true, true);
                }
            }
            if before == found {
                return found;
            }
        }
    }

    /// Every piece that moves, to be matched to the loaded map.
    pub fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.windows
            .iter_mut()
            .flat_map(|w| {
                let more = w.beside.iter_mut().flatten().chain(w.whole.iter_mut().flatten());
                w.boards.iter_mut().chain(more)
            })
            .chain(self.doors.iter_mut().flat_map(|d| d.pieces.iter_mut()))
            .chain(self.cleared.iter_mut())
            .chain(self.standing.iter_mut())
            .chain(self.guns.iter_mut().filter_map(|g| g.shown.as_mut()))
            .chain(self.bowie_shown.iter_mut())
            .chain(self.chests.iter_mut().flat_map(|c| c.lid.iter_mut().chain(c.body.iter_mut()).chain(c.heap.iter_mut())))
            .chain(self.switches.iter_mut().filter_map(|s| s.lever.as_mut()))
            .chain(self.perks.iter_mut().filter_map(|p| p.stand.as_mut()))
            .chain(self.teleporter.iter_mut().flat_map(|t| t.cables.iter_mut().flatten()))
            .chain(self.relay.iter_mut().filter_map(|r| r.shutter.as_mut()))
            .chain(self.traps.iter_mut().flat_map(|t| t.levers.iter_mut().chain(t.blades.iter_mut()).chain(t.lights.iter_mut().flatten())))
            .chain(self.lifts.iter_mut().flat_map(Lift::pieces_mut))
            .chain(self.lander.iter_mut().flat_map(Lander::pieces_mut))
            .chain(self.shrine.iter_mut().flat_map(Shrine::pieces_mut))
            .chain(self.hazards.iter_mut().flat_map(Hazards::pieces_mut))
            .chain(self.coast.iter_mut().flat_map(Coast::pieces_mut))
            .chain(self.secrets.pieces_mut())
            .chain(self.second.pieces_mut())
            .chain(self.minecart.iter_mut().flat_map(Minecart::pieces_mut))
            .chain(self.diggers.iter_mut().flat_map(Diggers::pieces_mut))
            .chain(self.outpost.iter_mut().flat_map(|o| {
                let gates = o.pads.iter_mut().flat_map(|p| p.gates.iter_mut().map(|g| &mut g.0));
                gates.chain(o.hatch.iter_mut())
            }))
            .chain(self.gateways.iter_mut().flat_map(|g| {
                g.wall.iter_mut().chain(g.switches.iter_mut().filter_map(|s| s.handle.as_mut()))
            }))
    }
}

/// How many zombies a round sends at `players`.
pub fn zombies_in_round(round: u32, players: u32) -> u32 {
    const AT_ONCE: f32 = 24.0;
    let mut growth = (round as f32 / 5.0).max(1.0);
    if round >= 10 {
        growth *= round as f32 * 0.15;
    }
    let extra = if players <= 1 { 3.0 } else { (players - 1) as f32 * 6.0 };
    let full = AT_ONCE + (extra * growth).floor();
    let share = match round {
        0 | 1 => 0.25,
        2 => 0.3,
        3 => 0.5,
        4 => 0.7,
        5 => 0.9,
        _ => 1.0,
    };
    (full * share) as u32
}

pub fn zombie_health(round: u32) -> i32 {
    let flat = 150 + 100 * (round.clamp(1, 9) as i32 - 1);
    (9..round).fold(flat, |health, _| health.saturating_add(health / 10))
}

/// Between one zombie and the next.
pub fn spawn_gap_ms(round: u32) -> i32 {
    (2_000.0 * 0.95_f32.powi(round as i32 - 1)).max(80.0) as i32
}

/// Points still to fix a gun's wall price by its name.
pub fn wall_price(weapon: &str) -> i32 {
    let base = weapon.trim_end_matches("_zm").trim_end_matches("_mp");
    match base {
        "m14ebr" => 500,
        "frag_grenade" => 250,
        "ranger" | "tmp" | "pp2000" => 1_000,
        "m16" => 1_200,
        "spas12" => 1_500,
        "ak74u" | "ump45" => 1_200,
        _ => 1_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = r#"{
"classname" "script_struct"
"targetname" "initial_spawn_points"
"origin" "0 424 17"
"angles" "0 180 0"
}
{
"classname" "script_struct"
"script_noteworthy" "zombie_spawner"
"targetname" "a_spawners"
"origin" "10 900 17"
}
{
"classname" "node_pathnode"
"origin" "1 2 3"
}
{
"classname" "node_negotiation_begin"
"target" "e"
"origin" "457 1047 31"
}
{
"classname" "node_negotiation_end"
"targetname" "e"
"origin" "457 983 31"
}
{
"classname" "script_struct"
"targetname" "exterior_goal"
"target" "w"
"origin" "457 1066 27"
}
{
"classname" "script_brushmodel"
"targetname" "w"
"script_parameters" "board"
"script_noteworthy" "2"
"model" "*7"
"origin" "1 1 1"
}
{
"classname" "script_brushmodel"
"targetname" "w"
"script_parameters" "board"
"script_noteworthy" "1"
"model" "*6"
"origin" "1 1 1"
}
{
"classname" "trigger_use"
"targetname" "zombie_door"
"zombie_cost" "750"
"target" "d"
"origin" "5 5 5"
}
{
"classname" "trigger_use"
"targetname" "zombie_door"
"zombie_cost" "750"
"target" "d"
"origin" "9 5 5"
}
{
"classname" "script_brushmodel"
"targetname" "d"
"script_vector" "90 0 0"
"model" "*10"
}
"#;

    #[test]
    fn a_map_gives_its_plan() {
        let map = ZombieMap::parse(MAP).expect("a zombies map");
        assert_eq!(map.starts, [([0.0, 424.0, 17.0], 180.0)]);
        assert_eq!(map.windows.len(), 1);
        assert_eq!(map.windows[0].inside, [457.0, 983.0, 31.0]);
        assert_eq!(map.windows[0].boards.iter().map(|b| b.cmodel).collect::<Vec<_>>(), [6, 7]);
        assert_eq!(map.doors.len(), 1);
        assert_eq!((map.doors[0].triggers.len(), map.doors[0].cost), (2, 750));
        assert_eq!(map.doors[0].pieces[0].motion, Motion::Slide([90.0, 0.0, 0.0]));
        assert!(ZombieMap::parse("{\n\"classname\" \"worldspawn\"\n}").is_none());
    }

    #[test]
    fn rounds_grow() {
        assert_eq!([1, 2, 3, 4, 5, 6].map(|r| zombies_in_round(r, 1)), [6, 8, 13, 18, 24, 27]);
        assert_eq!([1, 2, 9, 10, 11].map(zombie_health), [150, 250, 950, 1_045, 1_149]);
        assert!(spawn_gap_ms(60) >= 80);
    }
}

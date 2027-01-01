//! Where Die Rise's great quest takes place: the dragons' marks on lifts and
//! floors, the lions' balls, the places for steam tramples, and the tower.

use super::cabs::NAMES;
use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text, wolves};

type Stand = ([f32; 3], f32);
/// Somewhere, and a direction.
type Spark = ([f32; 3], [f32; 3]);

/// A sign that lights: as it is, lit, and where it belongs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emblem {
    pub plain: Piece,
    pub lit: Piece,
    pub at: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub piece: Piece,
    /// 0 to 3 for north, south, east and west, or its number less one.
    pub what: usize,
    pub is_wind: bool,
    /// The same colour joins a wind to its number.
    pub colour: usize,
}

/// Those that have two are Richtofen's first, then Maxis's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heights {
    /// On the roofs of these lifts.
    pub roofs: Vec<(usize, Emblem)>,
    pub floors: Vec<Emblem>,
    /// In the dragons' mouths, and in the lions' once shot down.
    pub tails: Vec<Piece>,
    pub balls: Vec<Piece>,
    /// Where tramples go, for zombies to be flung from.
    pub flings: Vec<Stand>,
    /// For a ball to go between, each with the other it goes to.
    pub throws: Vec<(Stand, usize)>,
    pub room: Volume,
    pub sparks: [Vec<Spark>; 2],
    /// North, south, east and west.
    pub legs: [[f32; 3]; 4],
    pub tiles: Vec<Tile>,
    /// The first is for the north.
    pub walls: Vec<([f32; 3], [f32; 3])>,
    pub top: [f32; 3],
}

const WINDS: [&str; 4] = ["north", "south", "east", "west"];
const COLOURS: [&str; 4] = ["blk", "blu", "grn", "red"];
/// The marks lie this high above the floor of a lift.
const ROOF: f32 = 134.0;

fn forward(e: &Entity<'_>) -> [f32; 3] {
    let angles = at(e, "angles").map(f32::to_radians);
    let ((sp, cp), (sy, cy)) = (angles[0].sin_cos(), angles[1].sin_cos());
    [cp * cy, cp * sy, -sp]
}

impl Heights {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.roofs
            .iter_mut()
            .map(|r| &mut r.1)
            .chain(&mut self.floors)
            .flat_map(|e| [&mut e.plain, &mut e.lit])
            .chain(&mut self.tails)
            .chain(&mut self.balls)
            .chain(self.tiles.iter_mut().map(|t| &mut t.piece))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Heights> {
    let still = |e: &Entity<'_>| piece(e, Motion::Vanish);
    let noted = |name: &str, note: &str| -> Option<&'a Entity<'a>> {
        let mut all = of(name).into_iter();
        all.find(|e| text(e, "script_noteworthy") == note)
    };
    let stand = |e: &Entity<'_>| -> Stand { (at(e, "origin"), at(e, "angles")[1]) };

    let mut roofs = Vec::new();
    for name in ["1b", "1d", "3b", "3c"] {
        let plain = noted("elevator_dragon_icon", &format!("bldg{name}"))?;
        let lit = noted("elevator_dragon_lit", &format!("bldg{name}_elevator_lit"))?;
        let body = of(&format!("elevator_bldg{name}_body"));
        let body = body
            .iter()
            .find(|e| text(e, "classname") == "script_model")?;
        let (mut plain, mut lit) = (still(plain), still(lit));
        (plain.angles, lit.angles) = (at(body, "angles"), at(body, "angles"));
        let [x, y, up] = at(body, "origin");
        let emblem = Emblem {
            plain,
            lit,
            at: [x, y, up + ROOF],
        };
        roofs.push((NAMES.iter().position(|n| *n == name)?, emblem));
    }
    let lights = of("atd2_marker_lit");
    let mut floors = Vec::new();
    for (trigger, lit) in of("trig_atd_drg_puzzle").iter().zip(&lights) {
        let plain = of(text(trigger, "target")).first().copied()?;
        floors.push(Emblem {
            plain: still(plain),
            lit: still(lit),
            at: at(plain, "origin"),
        });
    }

    let both = |name: &str, notes: [&str; 2]| -> Option<Vec<Piece>> {
        notes
            .iter()
            .map(|n| noted(name, n).map(|e| still(e)))
            .collect()
    };
    let pads = of("pts_lion");
    let mut throws = Vec::new();
    for pad in &pads {
        let other = text(pad, "script_string");
        let mut all = pads.iter();
        let other = all.position(|p| text(p, "script_noteworthy") == other)?;
        throws.push((stand(pad), other));
    }
    let sparks = ["r", "m"].map(|who| {
        let names = (0..7).map(|n| format!("{who}_drg_firework_{n}"));
        std::iter::once(format!("{who}_drg_tail"))
            .chain(names)
            .filter_map(|n| of(&n).first().map(|e| (at(e, "origin"), forward(e))))
            .collect()
    });
    let mut legs = [[0.0; 3]; 4];
    for (leg, wind) in legs.iter_mut().zip(WINDS) {
        *leg = at(
            noted("sq_tower_leg", &format!("sq_tower_{wind}"))?,
            "origin",
        );
    }
    let mut tiles = Vec::new();
    for (colour, tone) in COLOURS.iter().enumerate() {
        for what in 0..4 {
            for (is_wind, name) in [
                (true, WINDS[what].to_owned()),
                (false, (what + 1).to_string()),
            ] {
                let e = of(&format!("tile_{name}_{tone}")).first().copied()?;
                tiles.push(Tile {
                    piece: still(e),
                    what,
                    is_wind,
                    colour,
                });
            }
        }
    }
    let walls = of("sq_tile_loc_north")
        .into_iter()
        .chain(of("sq_tile_loc_random"))
        .map(|e| (at(e, "origin"), at(e, "angles")))
        .collect();
    Some(Heights {
        roofs,
        floors,
        tails: both("sq_dragon_lion_ball", ["r_drg_tail", "m_drg_tail"])?,
        balls: both("sq_sliquify_ball", ["sq_sliquify_r", "sq_sliquify_m"])?,
        flings: of("pts_ghoul").iter().map(|e| stand(e)).collect(),
        throws,
        room: wolves::volume(of("corpse_room_trigger").first().copied()?),
        sparks,
        legs,
        tiles,
        walls,
        top: at(of("sq_zombie_launch_target").first().copied()?, "origin"),
    })
}

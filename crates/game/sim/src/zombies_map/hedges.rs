//! Buried's hedge maze: the gates that grow in its ways, where the dead
//! come out of the leaves, and its fountain, which leads to the start once
//! both fountains are broken.

use super::portals::Stand;
use super::shrine::Volume;
use super::wolves::volume;
use super::{Door, Entity, Motion, Piece, at, piece, text};

/// The door the giant breaks the town's fountain by.
pub const FOUNTAIN: &str = "courtyard_fountain";
/// What the map's text calls a gate that is seen, and what makes it solid.
const GATE: &str = "maze_gate";
const GATE_SOLID: &str = "maze_gate_solid";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gate {
    /// Its number, as the ways through name it.
    pub number: usize,
    pub seen: Piece,
    pub solid: Piece,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hedges {
    pub gates: Vec<Gate>,
    /// Nothing grows while somebody is in here, or looks at it from there.
    pub inside: Volume,
    pub sight: Volume,
    /// Where the dead step out of the leaves.
    pub leaves: Vec<Stand>,
    /// The town's fountain and the maze's.
    pub fountains: [[f32; 3]; 2],
    /// Which door the giant breaks the first by.
    pub barrier: Option<usize>,
    /// What is solid of the second, until it breaks.
    pub stone: Vec<Piece>,
    pub target: Volume,
    pub water: Volume,
    pub ends: Vec<Stand>,
}

impl Hedges {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        [
            &mut self.inside,
            &mut self.sight,
            &mut self.target,
            &mut self.water,
        ]
        .into_iter()
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.gates
            .iter_mut()
            .flat_map(|g| [&mut g.seen, &mut g.solid])
            .chain(&mut self.stone)
    }
}

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    all: &'a [Entity<'a>],
    doors: &[Door],
) -> Option<Hedges> {
    let first = |name: &str| of(name).first().copied();
    let stand = |e: &Entity<'_>| (at(e, "origin"), at(e, "angles")[1]);
    let number = |e: &Entity<'_>| {
        let name = text(e, "script_noteworthy");
        name.strip_prefix("blocker_")?.parse::<usize>().ok()
    };
    let solids = of(GATE_SOLID);
    let gates = of(GATE)
        .iter()
        .filter_map(|e| {
            let number = number(e)?;
            let solid = solids.iter().find(|s| {
                text(s, "script_noteworthy").strip_prefix("blocker_")
                    == Some(number.to_string().as_str())
            })?;
            Some(Gate {
                number,
                seen: piece(e, Motion::Vanish),
                solid: piece(solid, Motion::Vanish),
            })
        })
        .collect();
    Some(Hedges {
        gates,
        inside: volume(first("maze_player_volume")?),
        sight: volume(first("maze_player_can_see_volume")?),
        leaves: all
            .iter()
            .filter(|e| text(e, "script_noteworthy").contains("hedge_location"))
            .map(stand)
            .collect(),
        fountains: [
            at(first("courtyard_fountain_struct")?, "origin"),
            at(first("maze_fountain_struct")?, "origin"),
        ],
        barrier: doors.iter().position(|d| d.target == FOUNTAIN),
        stone: ["maze_fountain_clip", "maze_fountain_collmap"]
            .iter()
            .flat_map(|name| of(name))
            .map(|e| piece(e, Motion::Vanish))
            .collect(),
        target: volume(first("maze_fountain_trigger")?),
        water: volume(first("maze_fountain_water_trigger")?),
        ends: of("fountain_transport_end_location")
            .iter()
            .map(|e| stand(e))
            .collect(),
    })
}

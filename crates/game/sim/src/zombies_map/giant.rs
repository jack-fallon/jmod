//! What Buried has for its giant: his cell, the places he strolls to, and
//! the barricades nobody else can break.

use super::{Door, Entity, Motion, at, piece, text};

/// The door of his cell, as [`Door::target`] has it.
pub const CELL: &str = "sloth_cell_door";

#[derive(Clone, Debug, PartialEq)]
pub struct Giant {
    pub home: [f32; 3],
    /// The door of his cell among the map's.
    pub cell: usize,
    pub strolls: Vec<[f32; 3]>,
    /// Where each stands, which door it is, and which way it is broken
    /// through; the fountain is no goal of his.
    pub barricades: Vec<([f32; 3], usize, Option<f32>)>,
}

/// The barricades and the cell are doors no money opens.
pub(super) fn doors<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Vec<Door> {
    let door = |target: &str, flag: &str, pieces| Door {
        target: target.to_owned(),
        flag: flag.to_owned(),
        triggers: Vec::new(),
        cost: 0,
        electric: false,
        local: false,
        debris: false,
        pieces,
        lasts_ms: None,
    };
    let solid =
        |e: &&&Entity<'_>| matches!(text(e, "classname"), "script_brushmodel" | "script_model");
    let mut out: Vec<Door> = of("sloth_barricade")
        .iter()
        .map(|e| {
            let of = of(text(e, "target"));
            let pieces = of
                .iter()
                .filter(solid)
                .map(|p| piece(p, Motion::Vanish))
                .collect();
            door(text(e, "target"), text(e, "script_flag"), pieces)
        })
        .collect();
    if let Some(cell) = of(CELL).first() {
        let clip = of(text(cell, "target"));
        let mut pieces = vec![piece(cell, Motion::Turn([0.0, -100.0, 0.0]))];
        pieces.extend(clip.iter().filter(solid).map(|p| piece(p, Motion::Vanish)));
        out.push(door(CELL, "cell_open", pieces));
    }
    out
}

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &[Door],
) -> Option<Giant> {
    let which = |target: &str| doors.iter().position(|d| d.target == target);
    Some(Giant {
        home: at(of("sloth_idle_pos").first()?, "origin"),
        cell: which(CELL)?,
        strolls: all
            .iter()
            .filter(|e| text(e, "targetname") == "sloth_roam")
            .map(|e| at(e, "origin"))
            .collect(),
        barricades: of("sloth_barricade")
            .iter()
            .filter_map(|e| {
                let way = (text(e, "script_noteworthy") != "courtyard_fountain")
                    .then(|| at(e, "angles")[1] + 180.0);
                Some((at(e, "origin"), which(text(e, "target"))?, way))
            })
            .collect(),
    })
}

//! Mob of the Dead's other side: the boxes a ghost powers, the doors only it
//! walks through, and the spots where anyone can step out of their body.

use super::{Door, Entity, Motion, Piece, ZombiePerk, at, piece, text};

/// What a box wakes once it is shocked.
#[derive(Clone, Debug, PartialEq)]
pub enum Wakes {
    Perk(ZombiePerk),
    /// One of the map's doors.
    Door(usize),
    /// A cell with something in it, one of `cells`.
    Cell(usize),
    /// The cable car, from the end it is at.
    Gondola(u8),
    /// By the map's name for it: a quest's.
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShockBox {
    pub origin: [f32; 3],
    /// Dark, and lit.
    pub shown: [Option<Piece>; 2],
    pub wakes: Wakes,
}

/// A cell behind whose door a power-up waits.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub door: Piece,
    pub waits: [f32; 3],
    pub by: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Afterlife {
    pub boxes: Vec<ShockBox>,
    pub cells: Vec<Cell>,
    /// Where one can leave one's body on purpose.
    pub exits: Vec<[f32; 3]>,
    /// The bodies the match starts beside.
    pub bodies: Vec<([f32; 3], f32)>,
    /// Shut to the living, and seen only by them.
    pub walls: Vec<Piece>,
    /// Seen only by a ghost.
    pub signs: Vec<Piece>,
    /// Where a ghost may come to.
    pub wakes_at: Vec<[f32; 3]>,
}

impl Afterlife {
    pub fn is_here(&self) -> bool {
        !self.boxes.is_empty()
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.boxes
            .iter_mut()
            .flat_map(|b| b.shown.iter_mut().flatten())
            .chain(self.cells.iter_mut().map(|c| &mut c.door))
            .chain(&mut self.walls)
            .chain(&mut self.signs)
    }
}

/// The door each cell has, its power-up, and how far it slides.
const CELLS: [(&str, &str, &str, f32); 3] = [
    (
        "intro_powerup_activate",
        "powerup_door",
        "powerup_start",
        34.0,
    ),
    (
        "cell_1_powerup_activate",
        "powerup_cell_door_1",
        "powerup_cell_1",
        36.0,
    ),
    (
        "cell_2_powerup_activate",
        "powerup_cell_door_2",
        "powerup_cell_2",
        -34.0,
    ),
];
const PANELS: [&str; 9] = [
    "docks_panel",
    "generator_panel_1",
    "generator_panel_2",
    "generator_panel_3",
    "master_key_pulley_west",
    "master_key_pulley_east",
    "nixie_tube_1",
    "nixie_tube_2",
    "nixie_tube_3",
];
const PERKS: [(&str, ZombiePerk); 5] = [
    ("sleight_on", ZombiePerk::SpeedCola),
    ("electric_cherry_on", ZombiePerk::ElectricCherry),
    ("deadshot_on", ZombiePerk::Deadshot),
    ("doubletap_on", ZombiePerk::DoubleTap),
    ("juggernog_on", ZombiePerk::Juggernog),
];

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &[Door],
) -> Afterlife {
    let interacts = of("afterlife_interact");
    if interacts.is_empty() {
        return Afterlife::default();
    }
    let mut cells = Vec::new();
    let mut opened = Vec::new();
    for (cue, door, waits, by) in CELLS {
        if let (Some(door), Some(waits)) = (of(door).first(), of(waits).first()) {
            opened.push(cue);
            cells.push(Cell {
                door: piece(door, Motion::Slide([by, 0.0, 0.0])),
                waits: at(waits, "origin"),
                by: [by, 0.0, 0.0],
            });
        }
    }
    let lit = of("afterlife_lit");
    let made = |e: &Entity<'_>, wakes: Wakes| {
        let origin = at(e, "origin");
        let twin = lit.iter().find(|l| at(l, "origin") == origin);
        ShockBox {
            origin,
            shown: [
                Some(piece(e, Motion::Vanish)),
                twin.map(|l| piece(l, Motion::Vanish)),
            ],
            wakes,
        }
    };
    let mut boxes: Vec<ShockBox> = interacts
        .iter()
        .map(|e| {
            let cue = text(e, "script_string");
            let perk = PERKS.iter().find(|(name, _)| *name == cue).map(|p| p.1);
            let cell = opened.iter().position(|name| *name == cue);
            let wakes = match (cue, perk, cell) {
                (_, Some(perk), _) => Wakes::Perk(perk),
                (_, _, Some(cell)) => Wakes::Cell(cell),
                ("gondola_powered_on_roof", ..) => Wakes::Gondola(0),
                ("gondola_powered_on_docks", ..) => Wakes::Gondola(1),
                (cue, ..) => Wakes::Other(cue.to_owned()),
            };
            made(e, wakes)
        })
        .collect();
    // A door's own box hangs on a target of the door's.
    for e in all
        .iter()
        .filter(|e| text(e, "script_noteworthy") == "afterlife_door_shock_box")
    {
        let leads = all
            .iter()
            .find(|s| text(s, "target") == text(e, "targetname"))
            .map_or("", |s| text(s, "targetname"));
        if let Some(door) = doors.iter().position(|d| d.target == leads) {
            boxes.push(made(e, Wakes::Door(door)));
        }
    }
    // The quests' own panels, which look like themselves either way.
    for name in PANELS {
        if let Some(e) = of(name).first() {
            boxes.push(made(e, Wakes::Other(text(e, "script_string").to_owned())));
        }
    }
    // A spoon lies lower than a box's lamp is.
    if let Some(e) = of("zap_spoon").first() {
        let [x, y, z] = at(e, "origin");
        boxes.push(ShockBox {
            origin: [x, y, z - 46.0],
            shown: [None, None],
            wakes: Wakes::Other("zap_spoon".to_owned()),
        });
    }
    let both = |name: &str| {
        of(name)
            .iter()
            .filter(|e| matches!(text(e, "classname"), "script_model" | "script_brushmodel"))
            .map(|e| piece(e, Motion::Vanish))
            .collect()
    };
    Afterlife {
        boxes,
        cells,
        exits: of("afterlife_trigger")
            .iter()
            .map(|e| at(e, "origin"))
            .collect(),
        bodies: (1..=4)
            .filter_map(|n| of(&format!("corpse_starting_point_{n}")).first().copied())
            .map(|e| (at(e, "origin"), at(e, "angles")[1]))
            .collect(),
        walls: both("afterlife_door"),
        signs: both("afterlife_show"),
        wakes_at: of("player_respawn_point")
            .iter()
            .flat_map(|e| of(text(e, "target")))
            .map(|e| at(e, "origin"))
            .collect(),
    }
}

/// Who sees a piece of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Living,
    Ghosts,
}

/// Whose each piece of the map being played is, for whoever draws it.
static SIDES: std::sync::RwLock<Vec<(u32, Side)>> = std::sync::RwLock::new(Vec::new());

pub(crate) fn tell_sides(after: &Afterlife, quest: Option<&super::Reckoning>) {
    let of = |pieces: &[Piece], side| {
        let all = pieces.iter().filter_map(move |p| Some((p.ordinal?, side)));
        all.collect::<Vec<_>>()
    };
    let mut all = of(&after.walls, Side::Living);
    all.extend(of(&after.signs, Side::Ghosts));
    for sign in quest.iter().flat_map(|q| q.signs()) {
        all.extend(sign.ordinal.map(|at| (at, Side::Ghosts)));
    }
    all.sort_unstable_by_key(|s| s.0);
    if let Ok(mut sides) = SIDES.write() {
        *sides = all;
    }
}

/// Whether the piece with this place in the map's entity list is there for
/// `ghost` to see.
pub fn is_shown(ordinal: u32, ghost: bool) -> bool {
    let Ok(sides) = SIDES.read() else { return true };
    match sides.binary_search_by_key(&ordinal, |s| s.0) {
        Ok(i) => (sides[i].1 == Side::Ghosts) == ghost,
        Err(_) => true,
    }
}

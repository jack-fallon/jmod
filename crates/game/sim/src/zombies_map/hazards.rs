//! What Shangri-La's ways are laid with: spears out of the walls, geysers
//! up through its floor, and the maze that closes behind whoever enters.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text, vec3};

/// A strip of a corridor and the spears beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spears {
    pub over: Volume,
    pub blades: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geyser {
    pub over: Volume,
    pub foot: [f32; 3],
    pub top: [f32; 3],
    /// How fast it throws, and for how many seconds.
    pub push: [f32; 3],
    pub lasts: f32,
    /// Over its mouth until there is a way to its foot.
    pub cover: Vec<Piece>,
}

/// One square of the maze.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub over: Volume,
    pub floor: Piece,
    /// Up while nobody is in the maze.
    pub starts: bool,
}

/// A gate between two squares, or between one and the outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wall {
    pub gate: Option<Piece>,
    pub clip: Volume,
    pub cells: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maze {
    pub cells: Vec<Cell>,
    pub walls: Vec<Wall>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hazards {
    pub spears: Vec<Spears>,
    pub geysers: Vec<Geyser>,
    pub maze: Maze,
}

impl Hazards {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.spears
            .iter_mut()
            .map(|s| &mut s.over)
            .chain(self.geysers.iter_mut().map(|g| &mut g.over))
            .chain(self.maze.cells.iter_mut().map(|c| &mut c.over))
            .chain(self.maze.walls.iter_mut().map(|w| &mut w.clip))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.spears
            .iter_mut()
            .flat_map(|s| &mut s.blades)
            .chain(self.geysers.iter_mut().flat_map(|g| &mut g.cover))
            .chain(self.maze.cells.iter_mut().map(|c| &mut c.floor))
            .chain(
                self.maze
                    .walls
                    .iter_mut()
                    .flat_map(|w| w.gate.iter_mut().chain([&mut w.clip.brush])),
            )
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Hazards> {
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let volume = |e: &Entity<'a>| Volume {
        brush: still(e),
        bounds: None,
    };
    let blades = of("spear_trap_spear");
    let spears: Vec<Spears> = of("spear_trap")
        .into_iter()
        .map(|strip| {
            // They belong to the clip they stand by.
            let by = of(text(strip, "target"))
                .first()
                .map_or(at(strip, "origin"), |clip| at(clip, "origin"));
            let beside = |e: &&&Entity<'a>| {
                let spot = at(e, "origin");
                (spot[0] - by[0]).abs() < 21.0 && (spot[1] - by[1]).abs() < 120.0
            };
            Spears {
                over: volume(strip),
                blades: blades.iter().filter(beside).map(|e| still(e)).collect(),
            }
        })
        .collect();
    let geysers = of("temple_geyser")
        .into_iter()
        .filter_map(|spot| {
            let numbers: Vec<f32> = text(spot, "script_parameters")
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            let [x, y, z, lasts] = numbers[..] else {
                return None;
            };
            let foot = *of(text(spot, "target")).first()?;
            let top = *of(text(foot, "target")).first()?;
            let cover = of(&format!("{}_blocker", text(spot, "script_noteworthy")));
            let clips: Vec<_> = cover.iter().flat_map(|c| of(text(c, "target"))).collect();
            Some(Geyser {
                over: volume(spot),
                foot: at(foot, "origin"),
                top: at(top, "origin"),
                push: [x, y, z],
                lasts,
                cover: cover.into_iter().chain(clips).map(still).collect(),
            })
        })
        .collect();
    let number = |e: &Entity<'a>| text(e, "script_int").parse::<usize>().unwrap_or(0);
    let mut squares = of("maze_trigger");
    squares.sort_by_key(|e| number(e));
    let floors = of("maze_floor");
    let cells: Vec<Cell> = squares
        .iter()
        .filter_map(|e| {
            let floor = floors.iter().find(|f| number(f) == number(e))?;
            Some(Cell {
                over: volume(e),
                floor: still(floor),
                starts: text(e, "script_string") == "start",
            })
        })
        .collect();
    let gates = of("maze_trap_wall");
    let walls = of("maze_door")
        .into_iter()
        .map(|e| {
            let clip = volume(e);
            let above = |g: &&&Entity<'a>| {
                let spot = vec3(text(g, "origin")).unwrap_or_default();
                (spot[0] - clip.brush.origin[0]).abs() < 20.0
                    && (spot[1] - clip.brush.origin[1]).abs() < 20.0
            };
            // Its number is those of the squares either side, or of one.
            let both = number(e);
            Wall {
                gate: gates.iter().find(above).map(|g| still(g)),
                cells: [both / 100, both % 100]
                    .into_iter()
                    .filter_map(|n| n.checked_sub(1))
                    .filter(|n| *n < cells.len())
                    .collect(),
                clip,
            }
        })
        .collect();
    (!spears.is_empty()).then_some(Hazards {
        spears,
        geysers,
        maze: Maze { cells, walls },
    })
}

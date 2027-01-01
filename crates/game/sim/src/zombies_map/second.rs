//! What only Black Ops 2's maps have.

use super::benches::{self, Benches};
use super::bus::{self, Bus};
use super::cabs::{self, Cab};
use super::escape::{self, Escape};
use super::giant::{self, Giant};
use super::reckoning::{self, Reckoning};
use super::{
    Afterlife, Chest, Door, Entity, Floor, Generator, Piece, Wolves, afterlife, floors, generators,
    shrine::Volume, wolves,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Second {
    pub floors: Vec<Floor>,
    /// Origins'.
    pub generators: Vec<Generator>,
    /// Mob of the Dead's.
    pub wolves: Wolves,
    pub afterlife: Afterlife,
    pub benches: Benches,
    pub escape: Option<Escape>,
    pub reckoning: Option<Reckoning>,
    /// Where Mob of the Dead's warden comes in.
    pub wardens: Vec<[f32; 3]>,
    pub giant: Option<Giant>,
    /// Where the ghosts of Buried's mansion come out.
    pub haunts: Vec<[f32; 3]>,
    /// Where Origins' Panzersoldat lands.
    pub panzers: Vec<[f32; 3]>,
    /// Die Rise's lifts.
    pub cabs: Vec<Cab>,
    pub bus: Option<Bus>,
    /// Where TranZit's Avogadro comes down.
    pub storms: Vec<[f32; 3]>,
    /// Where its screechers come up, and where they do not go.
    pub burrows: Vec<[f32; 3]>,
    pub havens: Vec<Volume>,
    /// The green lights a screecher digs under.
    pub lights: Vec<[f32; 3]>,
    /// Die Rise's consoles a key calls the lifts at.
    pub consoles: Vec<[f32; 3]>,
}

impl Second {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.floors
            .iter_mut()
            .map(|f| &mut f.over)
            .chain(self.wolves.volumes_mut())
            .chain(self.escape.iter_mut().flat_map(Escape::volumes_mut))
            .chain(&mut self.havens)
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.floors
            .iter_mut()
            .flat_map(|f| f.pieces.iter_mut())
            .chain(self.wolves.pieces_mut())
            .chain(self.afterlife.pieces_mut())
            .chain(self.benches.pieces_mut())
            .chain(self.escape.iter_mut().flat_map(Escape::pieces_mut))
            .chain(self.reckoning.iter_mut().flat_map(Reckoning::pieces_mut))
            .chain(self.cabs.iter_mut().flat_map(|c| c.pieces.iter_mut()))
            .chain(
                self.bus
                    .iter_mut()
                    .flat_map(|b| b.pieces.iter_mut().chain(&mut b.doors).chain(&mut b.plow)),
            )
    }
}

fn spots(all: &[Entity<'_>], noted: &str) -> Vec<[f32; 3]> {
    let noted = all.iter().filter(|e| {
        super::text(e, "script_noteworthy")
            .split(' ')
            .any(|n| n == noted)
    });
    noted.map(|e| super::at(e, "origin")).collect()
}

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    chests: &[Chest],
    doors: &[Door],
) -> Second {
    Second {
        floors: floors::read(of),
        generators: generators::read(all, of, chests),
        wolves: wolves::read(of),
        afterlife: afterlife::read(all, of, doors),
        benches: benches::read(of),
        escape: escape::read(all, of),
        reckoning: reckoning::read(of),
        cabs: cabs::read(of),
        bus: bus::read(all, of, doors),
        storms: spots(all, "avogadro_location"),
        burrows: spots(all, "screecher_location"),
        lights: of("screecher_escape")
            .iter()
            .map(|e| super::at(e, "origin"))
            .collect(),
        consoles: of("elevator_key_console_trigger")
            .iter()
            .map(|e| super::at(e, "origin"))
            .collect(),
        havens: of("screecher_volume")
            .iter()
            .map(|e| super::wolves::volume(e))
            .collect(),
        wardens: spots(all, "brutus_location"),
        giant: giant::read(all, of, doors),
        panzers: spots(all, "mechz_location"),
        haunts: all
            .iter()
            .filter(|e| {
                let name = super::text(e, "targetname");
                name.ends_with("_spawners")
                    && ["ghost_to_maze", "ghost_from_maze"]
                        .iter()
                        .any(|of| name.starts_with(of))
            })
            .map(|e| super::at(e, "origin"))
            .collect(),
    }
}

//! What only Black Ops 2's maps have.

use super::ascent::{self, Ascent};
use super::benches::{self, Benches};
use super::boxes::{self, Boxes};
use super::bus::{self, Bus};
use super::cabs::{self, Cab};
use super::cards::{self, Cards};
use super::escape::{self, Escape};
use super::giant::{self, Giant};
use super::hedges::{self, Hedges};
use super::heights::{self, Heights};
use super::mined::{self, Mined};
use super::portals::{self, Portals};
use super::reckoning::{self, Reckoning};
use super::robots::{self, Robots};
use super::spire::{self, Spire};
use super::trials::{self, Trials};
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
    /// Buried's drawings of guns, and the walls that sell what is drawn there.
    pub chalks: Vec<(String, [f32; 3], f32)>,
    pub slates: Vec<([f32; 3], f32)>,
    /// Die Rise's consoles a key calls the lifts at.
    pub consoles: Vec<[f32; 3]>,
    pub robots: Option<Robots>,
    pub portals: Option<Portals>,
    pub boxes: Option<Boxes>,
    pub ascent: Option<Ascent>,
    /// Buried's great quest.
    pub mined: Option<Mined>,
    /// Die Rise's.
    pub heights: Option<Heights>,
    /// TranZit's.
    pub spire: Option<Spire>,
    pub trials: Option<Trials>,
    /// Buried's maze and its fountains.
    pub hedges: Option<Hedges>,
    pub cards: Option<Cards>,
}

impl Second {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.floors
            .iter_mut()
            .map(|f| &mut f.over)
            .chain(self.wolves.volumes_mut())
            .chain(self.escape.iter_mut().flat_map(Escape::volumes_mut))
            .chain(&mut self.havens)
            .chain(self.robots.iter_mut().flat_map(Robots::volumes_mut))
            .chain(self.trials.iter_mut().flat_map(Trials::volumes_mut))
            .chain(self.boxes.iter_mut().flat_map(Boxes::volumes_mut))
            .chain(self.heights.iter_mut().map(|h| &mut h.room))
            .chain(self.spire.iter_mut().map(|s| &mut s.area))
            .chain(self.hedges.iter_mut().flat_map(Hedges::volumes_mut))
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
            .chain(self.robots.iter_mut().flat_map(Robots::pieces_mut))
            .chain(self.portals.iter_mut().flat_map(Portals::pieces_mut))
            .chain(self.trials.iter_mut().flat_map(Trials::pieces_mut))
            .chain(self.boxes.iter_mut().flat_map(Boxes::pieces_mut))
            .chain(self.ascent.iter_mut().flat_map(Ascent::pieces_mut))
            .chain(self.heights.iter_mut().flat_map(Heights::pieces_mut))
            .chain(self.hedges.iter_mut().flat_map(Hedges::pieces_mut))
            .chain(self.cards.iter_mut().map(|c| &mut c.card))
            .chain(self.cabs.iter_mut().flat_map(|c| c.pieces.iter_mut()))
            .chain(self.bus.iter_mut().flat_map(Bus::pieces_mut))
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
        robots: robots::read(of),
        portals: portals::read(of),
        boxes: boxes::read(of, all),
        ascent: ascent::read(of, all),
        mined: mined::read(of, all),
        heights: heights::read(of),
        spire: spire::read(of),
        hedges: hedges::read(of, all, doors),
        cards: cards::read(of),
        trials: trials::read(of, &|noted| {
            let noted = |e: &&Entity<'_>| super::text(e, "script_noteworthy") == noted;
            all.iter().filter(noted).collect()
        }),
        storms: spots(all, "avogadro_location"),
        burrows: spots(all, "screecher_location"),
        lights: of("screecher_escape")
            .iter()
            .map(|e| super::at(e, "origin"))
            .collect(),
        chalks: of("chalk_p6_zm_bu_chalk")
            .iter()
            .map(|e| {
                let gun = super::text(e, "script_noteworthy").to_owned();
                (gun, super::at(e, "origin"), super::at(e, "angles")[1])
            })
            .collect(),
        slates: of("chalk_buildable_trigger")
            .iter()
            .filter_map(|e| of(super::text(e, "target")).first().copied())
            .map(|e| (super::at(e, "origin"), super::at(e, "angles")[1]))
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

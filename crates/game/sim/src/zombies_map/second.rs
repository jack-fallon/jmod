//! What only Black Ops 2's maps have.

use super::{
    Chest, Entity, Floor, Generator, Piece, Wolves, floors, generators, shrine::Volume, wolves,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Second {
    pub floors: Vec<Floor>,
    /// Origins'.
    pub generators: Vec<Generator>,
    /// Mob of the Dead's.
    pub wolves: Wolves,
}

impl Second {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.floors
            .iter_mut()
            .map(|f| &mut f.over)
            .chain(self.wolves.volumes_mut())
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.floors
            .iter_mut()
            .flat_map(|f| f.pieces.iter_mut())
            .chain(self.wolves.pieces_mut())
    }
}

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    chests: &[Chest],
) -> Second {
    Second {
        floors: floors::read(of),
        generators: generators::read(all, of, chests),
        wolves: wolves::read(of),
    }
}

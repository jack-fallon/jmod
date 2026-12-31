//! What only Black Ops 2's maps have.

use super::{Entity, Floor, Piece, floors, shrine::Volume};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Second {
    pub floors: Vec<Floor>,
}

impl Second {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.floors.iter_mut().map(|f| &mut f.over)
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.floors.iter_mut().flat_map(|f| f.pieces.iter_mut())
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Second {
    Second {
        floors: floors::read(of),
    }
}

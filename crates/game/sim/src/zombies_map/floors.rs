//! Boards over a hole on Buried: they break under whoever steps on them.

use super::{Entity, Motion, Piece, piece, shrine::Volume, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Floor {
    pub over: Volume,
    pub pieces: Vec<Piece>,
    /// What the map calls it coming down.
    pub cue: String,
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Vec<Floor> {
    of("hole_breakthrough")
        .iter()
        .map(|e| Floor {
            over: Volume {
                brush: piece(e, Motion::Vanish),
                bounds: None,
            },
            pieces: of(text(e, "target"))
                .iter()
                .map(|p| piece(p, Motion::Vanish))
                .collect(),
            cue: text(e, "script_string").to_owned(),
        })
        .collect()
}

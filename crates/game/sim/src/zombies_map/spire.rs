//! Where TranZit's great quest takes place: under the tower in the corn.

use super::shrine::Volume;
use super::{Entity, at, wolves};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spire {
    pub area: Volume,
    pub top: [f32; 3],
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Spire> {
    let first = |name: &str| of(name).first().copied();
    Some(Spire {
        area: wolves::volume(first("sq_common_area")?),
        top: at(first("sq_common_tower_fx")?, "origin"),
    })
}

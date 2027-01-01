//! The navigation cards of TranZit, Die Rise and Buried: one lies on each
//! map, for the table of the next. And Buried's machine for who has done all
//! three.

use super::{Entity, Motion, Piece, at, piece, text};

/// What the map's text calls the card, and the machine.
const CARD: &str = "navcard";
const MACHINE: &str = "sq_endgame_machine";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    /// Which of the three maps this is, in the order they came out.
    pub which: usize,
    pub card: Piece,
    /// Before the table, where a card is used.
    pub slot: [f32; 3],
    pub machine: Option<[f32; 3]>,
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Cards> {
    let card = of(CARD).first().copied()?;
    Some(Cards {
        which: text(card, "script_noteworthy").parse().ok()?,
        card: piece(card, Motion::Vanish),
        slot: at(of("sq_common_key").first()?, "origin"),
        machine: of(MACHINE).first().map(|e| at(e, "origin")),
    })
}

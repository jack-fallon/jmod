//! Origins' boxes: the four that fill with souls in the giants' footprints,
//! and the two that pay out what was earned. And the carts that burn.

use super::shrine::Volume;
use super::wolves::volume;
use super::{Entity, Motion, Piece, at, piece, text};

#[derive(Clone, Debug, PartialEq)]
pub struct SoulBox {
    pub shown: Piece,
    /// Who dies in here fills it.
    pub over: Volume,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boxes {
    pub souls: Vec<SoulBox>,
    pub rewards: Vec<Piece>,
    /// Where each cart burns, and what three put out at once bring.
    pub carts: Vec<[f32; 3]>,
    pub prize: [f32; 3],
}

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    all: &'a [Entity<'a>],
) -> Option<Boxes> {
    let rewards: Vec<Piece> = of("challenge_box")
        .iter()
        .map(|e| piece(e, Motion::Vanish))
        .collect();
    if rewards.is_empty() {
        return None;
    }
    let souls = all
        .iter()
        .filter(|e| text(e, "script_noteworthy") == "foot_box")
        .filter_map(|e| {
            Some(SoulBox {
                shown: piece(e, Motion::Vanish),
                over: volume(of(text(e, "target")).first()?),
            })
        });
    let carts = (1..=3).filter_map(|n| {
        let name = format!("wagon_{n}_fire");
        of(&name).first().map(|e| at(e, "origin"))
    });
    Some(Boxes {
        souls: souls.collect(),
        rewards,
        carts: carts.collect(),
        prize: of("wagon_powerup")
            .first()
            .map_or([0.0; 3], |e| at(e, "origin")),
    })
}

impl Boxes {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let souls = self.souls.iter_mut().map(|s| &mut s.shown);
        souls.chain(&mut self.rewards)
    }

    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.souls.iter_mut().map(|s| &mut s.over)
    }
}

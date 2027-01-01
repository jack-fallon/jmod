//! Mob of the Dead's three dogs' heads, and what their feeding leads to: the
//! tomahawk behind its door, and the pit that makes a better one of it.

use super::{Entity, Motion, Piece, at, piece, shrine::Volume, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wolf {
    pub origin: [f32; 3],
    pub yaw: f32,
    /// Who dies in here is its.
    pub near: Volume,
    pub head: Piece,
    /// Whoever it eats.
    pub body: Piece,
    /// In the way of players while it is out.
    pub clip: Option<Piece>,
    /// Its sign over the tomahawk's door.
    pub sign: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wolves {
    pub wolves: Vec<Wolf>,
    pub door: Option<Piece>,
    pub axe: Option<Piece>,
    pub take: [f32; 3],
    pub pit: Volume,
}

impl Wolves {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        let near = self.wolves.iter_mut().map(|w| &mut w.near);
        near.chain(Some(&mut self.pit))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.wolves
            .iter_mut()
            .flat_map(|w| [&mut w.head, &mut w.body].into_iter().chain(&mut w.sign))
            .chain(&mut self.axe)
    }
}

pub(super) fn volume(e: &Entity<'_>) -> Volume {
    Volume {
        brush: piece(e, Motion::Vanish),
        bounds: None,
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Wolves {
    let one = |name: &str| of(name).first().map(|e| piece(e, Motion::Vanish));
    let mut spots = of("wolf_position");
    spots.sort_by_key(|e| text(e, "script_label"));
    let wolves = spots
        .iter()
        .enumerate()
        .filter_map(|(i, spot)| {
            Some(Wolf {
                origin: at(spot, "origin"),
                yaw: at(spot, "angles")[1],
                near: volume(of(text(spot, "target")).first()?),
                head: one(text(spot, "script_label"))?,
                body: one(text(spot, "script_friendname"))?,
                clip: match i {
                    1 => one("wolf_clip_docks"),
                    2 => one("wolf_clip_infirmary"),
                    _ => None,
                },
                sign: one(&format!("tomahawk_door_sign_{}", i + 1)),
            })
        })
        .collect();
    Wolves {
        wolves,
        door: one("tomahawk_room_door"),
        axe: one("tomahawk_pickup_pos"),
        take: of("tomahawk_trigger_pos")
            .first()
            .map_or([0.0; 3], |e| at(e, "origin")),
        pit: of("trig_cellblock_hellhole")
            .first()
            .map(|e| volume(e))
            .unwrap_or_default(),
    }
}

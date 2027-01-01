//! Mob of the Dead's other quests: five skulls only the dead see, a spoon
//! behind a poster, and the tour that ends in the last flight.

use super::{Entity, Motion, Piece, at, piece, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reckoning {
    pub skulls: Vec<Piece>,
    /// What they buy, in the warden's office.
    pub gun: Option<Piece>,
    pub gun_take: [f32; 3],
    pub poster: Option<Piece>,
    /// The way behind it, for the dead alone, and its sign.
    pub nook: Option<Piece>,
    pub nook_sign: Option<Piece>,
    /// The spoon as the dead find it, and where it turns up.
    pub seen: Option<Piece>,
    pub spoon: Option<Piece>,
    pub tub: [f32; 3],
    /// What comes up out of it.
    pub fork: Option<Piece>,
    /// Where the tour is heard, in its order.
    pub tour: Vec<Piece>,
}

impl Reckoning {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.skulls
            .iter_mut()
            .chain(&mut self.gun)
            .chain(&mut self.poster)
            .chain(&mut self.nook)
            .chain(&mut self.nook_sign)
            .chain(&mut self.seen)
            .chain(&mut self.spoon)
            .chain(&mut self.fork)
            .chain(&mut self.tour)
    }

    /// What only a ghost sees.
    pub(super) fn signs(&self) -> impl Iterator<Item = &Piece> {
        self.skulls.iter().chain(&self.nook_sign).chain(&self.seen)
    }
}

/// The stops of the tour that play; the map has one more.
const TOUR: [&str; 6] = [
    "sq_at_0", "sq_at_2", "sq_at_3", "sq_at_4", "sq_at_5", "sq_at_6",
];

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Reckoning> {
    let model = |name: &str| -> Vec<Piece> {
        of(name)
            .iter()
            .filter(|e| matches!(text(e, "classname"), "script_model" | "script_brushmodel"))
            .map(|e| piece(e, Motion::Vanish))
            .collect()
    };
    let one = |name: &str| model(name).into_iter().next();
    let spot = |name: &str| of(name).first().map(|e| at(e, "origin"));
    let skulls = model("struct_sq_bg_macguffin");
    if skulls.is_empty() {
        return None;
    }
    Some(Reckoning {
        skulls,
        gun: one("sq_bg_reward"),
        gun_take: spot("sq_bg_reward_pickup").unwrap_or_default(),
        poster: one("poster"),
        nook: one("spork_door"),
        nook_sign: one("afterlife_show_spork"),
        seen: one("zap_spoon"),
        spoon: one("pickup_spoon"),
        tub: spot("tub_trigger_struct").unwrap_or_default(),
        fork: one("s_rising_spork"),
        tour: TOUR.iter().filter_map(|name| one(name)).collect(),
    })
}

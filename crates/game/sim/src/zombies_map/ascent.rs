//! Where Origins' great quest takes place.

use super::portals::Stand;
use super::{Entity, Motion, Piece, at, piece, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ascent {
    /// What holds each staff, fire, wind, lightning and ice: the first in
    /// the crypt, the others in the giants' heads.
    pub holders: Vec<Stand>,
    /// The red button in each head.
    pub buttons: Vec<Stand>,
    /// What the giants fire on, and the floor that gives way there.
    pub seal: [f32; 3],
    pub floor: Option<Piece>,
    /// The drone's way down.
    pub hole: Vec<[f32; 3]>,
    /// Where those land who come up.
    pub landings: Vec<[f32; 3]>,
    /// Round and round runs the pilot.
    pub rounds: Vec<[f32; 3]>,
    pub portal: [f32; 3],
    /// Where the drone goes in, and where one goes out.
    pub drone_to: [f32; 3],
    pub last: [f32; 3],
}

const HOLDERS: [&str; 4] = ["fire", "air", "lightning", "water"];

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    all: &'a [Entity<'a>],
) -> Option<Ascent> {
    let stand = |e: &Entity<'_>| -> Stand { (at(e, "origin"), at(e, "angles")[1]) };
    let first = |name: &str| of(name).first().map(|e| at(e, "origin"));
    let row = |name: &str, from: usize, to: usize| -> Vec<[f32; 3]> {
        let each = (from..=to).filter_map(|n| first(&format!("{name}{n}")));
        each.collect()
    };
    let staffs = of("robot_head_staff");
    let holder = |what: &str| {
        let mut all = staffs.iter();
        all.find(|e| text(e, "script_noteworthy") == what)
            .map(|e| stand(e))
    };
    let holders = HOLDERS.iter().map(|what| holder(what));
    let mut rounds = Vec::new();
    let goals = all
        .iter()
        .filter(|e| text(e, "script_noteworthy") == "pilot_goal");
    let mut next = goals.into_iter().next();
    while let Some(e) = next {
        let here = at(e, "origin");
        if rounds.contains(&here) {
            break;
        }
        rounds.push(here);
        next = of(text(e, "target")).first().copied();
    }
    Some(Ascent {
        holders: holders.collect::<Option<Vec<_>>>()?,
        buttons: of("fire_link").iter().map(|e| stand(e)).collect(),
        seal: first("fire_link_damage")?,
        floor: of("easter_mechzombie_spawn")
            .first()
            .map(|e| piece(e, Motion::Vanish)),
        hole: row("ee_mech_hole_goal_", 0, 2),
        landings: row("ee_main4_mech_landing_", 1, 4),
        rounds,
        portal: first("ee_sam_portal")?,
        drone_to: first("ee_cam")?,
        last: first("player_portal_final")?,
    })
}

impl Ascent {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.floor.iter_mut()
    }
}

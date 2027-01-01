//! Where Origins' three giant robots walk, where their feet come down, and
//! the rooms in their heads.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text, wolves};

/// One fall of a foot: the left one or not, when into the walk, and where.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tread {
    pub left: bool,
    pub at_ms: i32,
    pub spot: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Robot {
    /// What its walk is counted from.
    pub origin: [f32; 3],
    pub treads: Vec<Tread>,
    /// What stands in the way where a foot is, left and right.
    pub feet: [Option<Piece>; 2],
    /// What a foot comes down on.
    pub under: Option<Volume>,
    pub seats: Vec<([f32; 3], f32)>,
    /// The way out: where it is asked for, and the tube.
    pub tubes: Vec<([f32; 3], [f32; 3], f32)>,
    /// Red lights around its way.
    pub lamps: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Robots {
    pub robots: Vec<Robot>,
    /// Beside a foot's print, where whoever falls out of a head comes down.
    pub landings: Vec<[f32; 3]>,
    pub ledges: Vec<[f32; 3]>,
    /// What shuts a bunker while a foot is over it: which robot's, and when.
    pub lids: Vec<(usize, [f32; 3], Piece)>,
}

/// By robot: the way, the lamps', and when each foot marked on the map
/// comes down.
const WAYS: [(&str, &str, &[(bool, i32)]); 3] = [
    (
        "nml",
        "nml",
        &[
            (false, 42_566),
            (true, 46_233),
            (false, 50_033),
            (true, 53_700),
            (false, 57_500),
            (true, 61_166),
            (false, 64_966),
        ],
    ),
    (
        "trenches",
        "trench",
        &[(true, 53_700), (false, 57_500), (false, 64_966)],
    ),
    ("village", "church", &[(true, 53_700), (false, 57_500)]),
];

impl Robots {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.robots.iter_mut().flat_map(|r| &mut r.under)
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let feet = self
            .robots
            .iter_mut()
            .flat_map(|r| r.feet.iter_mut().flatten());
        feet.chain(self.lids.iter_mut().map(|l| &mut l.2))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Robots> {
    let origins =
        |name: &str| -> Vec<[f32; 3]> { of(name).iter().map(|e| at(e, "origin")).collect() };
    let one = |name: &str| of(name).first().map(|e| piece(e, Motion::Vanish));
    of("ai_giant_robot_0").first()?;
    let prints = of("giant_robot_footprint_center");
    let robots = WAYS.iter().enumerate().map(|(i, (way, lamps, times))| {
        let mut own: Vec<[f32; 3]> = prints
            .iter()
            .filter(|e| text(e, "script_int") == i.to_string())
            .map(|e| at(e, "origin"))
            .collect();
        own.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let treads = times.iter().zip(own).map(|((left, at_ms), spot)| Tread {
            left: *left,
            at_ms: *at_ms,
            spot,
        });
        Robot {
            origin: origins(&format!("anim_align_robot_{way}"))
                .first()
                .copied()
                .unwrap_or_default(),
            treads: treads.collect(),
            feet: ["left", "right"].map(|side| one(&format!("clip_foot_{side}_{i}"))),
            under: of(&format!("trig_stomp_kill_left_{i}"))
                .first()
                .map(|e| wolves::volume(e)),
            seats: of(&format!("head_{i}_teleport_player"))
                .iter()
                .map(|e| (at(e, "origin"), at(e, "angles")[1]))
                .collect(),
            tubes: (0..4)
                .filter_map(|n| {
                    let asks = *of(&format!("head_{i}_exit_trigger_{n}")).first()?;
                    let tube = *of(text(asks, "target")).first()?;
                    Some((
                        at(asks, "origin"),
                        at(tube, "origin"),
                        at(tube, "angles")[1],
                    ))
                })
                .collect(),
            lamps: origins(&format!("{lamps}_foot_warn_light")),
        }
    });
    let lid = |robot: usize, over: &str, name: &str| {
        let print = prints
            .iter()
            .find(|e| text(e, "script_noteworthy") == over)?;
        Some((robot, at(print, "origin"), one(name)?))
    };
    Some(Robots {
        robots: robots.collect(),
        landings: origins("giant_robot_footprint"),
        ledges: origins("tank_platform_safe_spots"),
        lids: [
            lid(0, "wind_tunnel_bunker", "clip_foot_bottom_wind"),
            lid(1, "tank_bunker", "clip_foot_bottom_tank"),
        ]
        .into_iter()
        .flatten()
        .collect(),
    })
}

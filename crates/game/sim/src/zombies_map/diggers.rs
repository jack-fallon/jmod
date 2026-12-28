//! Moon's excavators, and the tool that turns them away.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text};

/// Origin and angles.
type Pose = ([f32; 3], [f32; 3]);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Digger {
    pub name: &'static str,
    /// Which of the computer's lines are about it.
    pub line: u8,
    pub tracks: Piece,
    pub cab: Piece,
    pub arm: Piece,
    pub wheel: Piece,
    pub path: Vec<Pose>,
    /// How far its arm comes down, in degrees.
    pub lowers: f32,
    pub panel: [f32; 3],
    /// The zones that lose their air.
    pub zones: Vec<usize>,
    /// What fills the tunnel under it, how far that is moved to do so, and
    /// the tunnel's wreck.
    pub blocks: Option<(Volume, [f32; 3])>,
    pub wreck: Option<Piece>,
    pub dust: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diggers {
    pub all: Vec<Digger>,
    /// Where the hacking device may lie, and its model there.
    pub hackers: Vec<([f32; 3], Option<Piece>)>,
}

impl Diggers {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.all
            .iter_mut()
            .filter_map(|d| d.blocks.as_mut().map(|b| &mut b.0))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.all
            .iter_mut()
            .flat_map(|d| {
                [&mut d.tracks, &mut d.cab, &mut d.arm, &mut d.wheel]
                    .into_iter()
                    .chain(d.blocks.as_mut().map(|b| &mut b.0.brush))
                    .chain(&mut d.wreck)
            })
            .chain(self.hackers.iter_mut().filter_map(|h| h.1.as_mut()))
    }
}

/// Which way each comes by, and what it does there.
const KINDS: [(&str, &str, u8, f32, &[&str], &str); 3] = [
    (
        "digger_path_teleporter",
        "teleporter",
        0,
        -52.0,
        &["cata_left_middle_zone", "cata_left_start_zone"],
        "tunnel_6_destroyed",
    ),
    (
        "hangar_vehicle_path",
        "hangar",
        1,
        -45.0,
        &[
            "cata_right_start_zone",
            "cata_right_middle_zone",
            "cata_right_end_zone",
        ],
        "tunnel_11_destroyed",
    ),
    (
        "digger_path_biodome",
        "biodome",
        2,
        -20.0,
        &["forest_zone"],
        "",
    ),
];

/// Where the roof comes down as each breaks through.
const DUST: [&[[f32; 3]]; 3] = [
    &[
        [-1330.0, 2483.0, -271.0],
        [-730.0, 2479.0, -242.0],
        [-688.0, 2602.0, -242.0],
    ],
    &[
        [976.0, 1338.0, -97.0],
        [1205.0, 1364.0, -116.0],
        [1065.0, 1461.0, -112.0],
    ],
    &[[-1661.0, 8243.0, 994.0]],
];

pub(super) fn read<'a>(
    all: &[Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    zone: &dyn Fn(&str) -> Option<usize>,
) -> Option<Diggers> {
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let first = |name: &str| of(name).first().copied();
    let mut out = Diggers::default();
    for cab in of("digger_body") {
        let parts = of(text(cab, "target"));
        let model = |name: &str| parts.iter().find(|e| text(e, "model") == name).copied();
        let (Some(tracks), Some(arm)) = (model("p_zom_digger_body"), model("p_zom_digger_arm"))
        else {
            continue;
        };
        let Some(wheel) = first(text(arm, "target")).and_then(|hub| first(text(hub, "target")))
        else {
            continue;
        };
        let start = text(tracks, "target");
        let Some(kind) = KINDS.iter().find(|k| k.0 == start) else {
            continue;
        };
        let (_, name, line, lowers, zones, wreck) = *kind;
        let mut path = Vec::new();
        let mut next = start.to_owned();
        while let Some(node) = of(&next)
            .iter()
            .find(|e| text(e, "classname").starts_with("info_vehicle_node"))
            .filter(|_| path.len() < 40)
        {
            path.push((at(node, "origin"), at(node, "angles")));
            next = text(node, "target").to_owned();
        }
        let aside = if name == "teleporter" { -20.0 } else { 0.0 };
        out.all.push(Digger {
            name,
            line,
            tracks: still(tracks),
            cab: still(cab),
            arm: still(arm),
            wheel: still(wheel),
            path,
            lowers,
            panel: first(&format!("{name}_digger_switch"))
                .map(|e| at(e, "origin"))
                .unwrap_or_default(),
            zones: zones.iter().filter_map(|z| zone(z)).collect(),
            blocks: first(&format!("digger_{name}_blocker")).map(|e| {
                let volume = Volume {
                    brush: still(e),
                    bounds: None,
                };
                (volume, [0.0, aside, -512.0])
            }),
            wreck: first(wreck).map(still),
            dust: DUST[usize::from(line)].to_vec(),
        });
    }
    out.hackers = all
        .iter()
        .filter(|e| text(e, "zombie_equipment_upgrade") == "equip_hacker_zm")
        .map(|e| (at(e, "origin"), first(text(e, "target")).map(still)))
        .collect();
    (!out.all.is_empty()).then_some(out)
}

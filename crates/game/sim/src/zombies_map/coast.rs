//! Call of the Dead: the ropes one slides down, the plate that throws
//! everyone up the hill, the icy water, and where its director comes from.

use super::shrine::Volume;
use super::{Door, Entity, Motion, Piece, Spot, at, piece, text};

/// Slid down by whoever jumps at its upper end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rope {
    pub grab: Volume,
    /// Its points, and how fast one goes by each (units a second).
    pub path: Vec<([f32; 3], f32)>,
    pub lands: Vec<[f32; 3]>,
    /// The gate before it, as one of the map's doors, and the zones that
    /// must be open for that to go.
    pub gate: Option<usize>,
    pub needs: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thrower {
    pub plate: Piece,
    pub hinge: Spot3,
    /// How far it swings up, in degrees.
    pub swing: f32,
    pub over: Volume,
    pub edge: Volume,
    pub lands: Vec<[f32; 3]>,
    pub needs: Vec<usize>,
}

/// Origin and angles.
pub type Spot3 = ([f32; 3], [f32; 3]);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coast {
    pub ropes: Vec<Rope>,
    pub thrower: Option<Thrower>,
    /// The cold water, and where in each the director goes under.
    pub water: Vec<(Volume, Option<Spot>)>,
    /// Where those the V-R11 has turned back run to.
    pub havens: Vec<[f32; 3]>,
    pub director: Spot,
    /// The ice of the cave, and where whoever slides down it ends up.
    pub ice: Vec<(Volume, [f32; 3])>,
}

impl Coast {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.ropes
            .iter_mut()
            .map(|r| &mut r.grab)
            .chain(
                self.thrower
                    .iter_mut()
                    .flat_map(|t| [&mut t.over, &mut t.edge]),
            )
            .chain(self.water.iter_mut().map(|w| &mut w.0))
            .chain(self.ice.iter_mut().map(|i| &mut i.0))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.thrower.iter_mut().map(|t| &mut t.plate)
    }

    pub fn is_wet(&self, at: [f32; 3]) -> bool {
        self.water.iter().any(|(water, _)| water.holds(at))
    }
}

/// Miles an hour in units a second.
const MPH: f32 = 17.6;

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    zone: &dyn Fn(&str) -> Option<usize>,
    doors: &mut Vec<Door>,
) -> Option<Coast> {
    let director = of("boss_zombie_spawner").first().copied()?;
    let volume = |e: &Entity<'a>| Volume {
        brush: piece(e, Motion::Vanish),
        bounds: None,
    };
    let spot = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles")[1]);
    let zones = |names: &[&str]| names.iter().filter_map(|n| zone(n)).collect::<Vec<_>>();
    let mut out = Coast {
        director: spot(director),
        havens: of("struct_humangun_dest")
            .iter()
            .map(|e| at(e, "origin"))
            .collect(),
        water: of("waterdamage")
            .iter()
            .map(|e| {
                let exits = of(text(e, "target"));
                let exit = exits
                    .iter()
                    .find(|x| text(x, "classname") == "script_struct");
                (volume(e), exit.map(|x| spot(x)))
            })
            .collect(),
        ice: of("zombie_cave_slide")
            .iter()
            .filter_map(|e| Some((volume(e), at(of(text(e, "target")).first()?, "origin"))))
            .collect(),
        ..Coast::default()
    };
    for grab in of("player_zipline") {
        let start = text(grab, "target");
        let is_node = |e: &&Entity<'a>| text(e, "classname").starts_with("info_vehicle_node");
        let mut rope = Rope {
            grab: volume(grab),
            ..Rope::default()
        };
        let mut speed = 25.0;
        let mut next = start.to_owned();
        while let Some(node) = of(&next)
            .iter()
            .copied()
            .find(is_node)
            .filter(|_| rope.path.len() < 30)
        {
            speed = text(node, "speed").parse().unwrap_or(speed);
            rope.path.push((at(node, "origin"), speed * MPH));
            next = text(node, "target").to_owned();
        }
        for e in of(start) {
            match text(e, "classname") {
                "script_struct" => rope.lands.push(at(e, "origin")),
                "script_brushmodel" => {
                    rope.gate = Some(doors.len());
                    rope.needs = zones(&["start_beach_zone", "shipfront_far_zone"]);
                    doors.push(Door {
                        target: "rope_gate".to_owned(),
                        debris: true,
                        pieces: vec![piece(e, Motion::Lift)],
                        ..Door::default()
                    });
                }
                _ => {}
            }
        }
        if rope.path.len() > 1 {
            out.ropes.push(rope);
        }
    }
    let one = |name: &str| of(name).first().copied();
    out.thrower = (|| {
        let shut = one("flipper_closed")?;
        Some(Thrower {
            plate: piece(one("flipper")?, Motion::Vanish),
            hinge: (at(shut, "origin"), at(shut, "angles")),
            swing: at(one("flipper_open")?, "angles")[0] - at(shut, "angles")[0],
            over: volume(one("flinger_activate")?),
            edge: volume(one("flinger_player_gate")?),
            lands: of("player_launch_spot")
                .iter()
                .map(|e| at(e, "origin"))
                .collect(),
            needs: zones(&["residence_roof_zone", "beach_zone"]),
        })
    })();
    Some(out)
}

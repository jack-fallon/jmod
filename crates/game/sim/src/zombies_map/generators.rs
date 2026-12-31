//! Origins' six generators: what each of them runs, and where those who
//! come for it dig themselves out.

use super::{Chest, Entity, ZombiePerk, at, text};

/// By their numbers, as the map calls them; the machine each of them runs,
/// and its box.
const OWN: [(&str, Option<ZombiePerk>, &str); 6] = [
    (
        "generator_start_bunker",
        Some(ZombiePerk::QuickRevive),
        "bunker_start_chest",
    ),
    ("generator_tank_trench", None, "bunker_tank_chest"),
    (
        "generator_mid_trench",
        Some(ZombiePerk::SpeedCola),
        "bunker_cp_chest",
    ),
    (
        "generator_nml_right",
        Some(ZombiePerk::Juggernog),
        "nml_open_chest",
    ),
    (
        "generator_nml_left",
        Some(ZombiePerk::StaminUp),
        "nml_farm_chest",
    ),
    ("generator_church", None, "village_church_chest"),
];

/// The generator, counted from 0, that `perk`'s machine waits for.
pub fn generator_of(perk: ZombiePerk) -> Option<usize> {
    OWN.iter().position(|(_, own, _)| *own == Some(perk))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generator {
    pub origin: [f32; 3],
    pub yaw: f32,
    pub chest: Option<usize>,
    pub holes: Vec<[f32; 3]>,
}

impl Generator {
    /// Around the pump and its two vats, where `slot` strikes it from.
    pub fn stand(&self, slot: usize) -> [f32; 3] {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let ([fx, fy], [rx, ry]) = ([cos, sin], [sin, -cos]);
        let (aside, apart) = [(0.0, 60.0), (170.0, 40.0), (-170.0, 40.0)][slot / 4 % 3];
        let (ahead, right) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][slot % 4];
        let (ahead, right) = (ahead * apart, right * apart + aside);
        [
            self.origin[0] + fx * ahead + rx * right,
            self.origin[1] + fy * ahead + ry * right,
            self.origin[2],
        ]
    }
}

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    chests: &[Chest],
) -> Vec<Generator> {
    let marks = of("s_generator");
    OWN.iter()
        .filter_map(|(name, _, chest)| {
            let mark = marks
                .iter()
                .find(|e| text(e, "script_noteworthy") == *name)?;
            let chest = all
                .iter()
                .find(|e| text(e, "script_noteworthy") == *chest)
                .map(|e| at(e, "origin"));
            Some(Generator {
                origin: at(mark, "origin"),
                yaw: at(mark, "angles")[1],
                chest: chest.and_then(|at| {
                    chests.iter().position(|c| {
                        (0..2).map(|i| (c.origin[i] - at[i]).powi(2)).sum::<f32>() < 60.0 * 60.0
                    })
                }),
                holes: of(text(mark, "target"))
                    .iter()
                    .map(|e| at(e, "origin"))
                    .collect(),
            })
        })
        .collect()
}

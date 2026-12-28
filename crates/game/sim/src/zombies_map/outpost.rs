//! Moon: a fight at Area 51 first, then the base; a teleporter at each end.

use super::{Entity, Motion, PerkMachine, Piece, Spot, Zone, at, piece, shrine::Volume, text};

/// Everyone in one of these goes to the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub hold: Piece,
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// Where those who come here stand.
    pub lands: Vec<Spot>,
    /// Its gates, and how high each is when shut and when open.
    pub gates: Vec<(Piece, f32, f32)>,
}

/// A plate that throws whoever stands on it, once the power is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flinger {
    pub over: Volume,
    pub wait_ms: i32,
    /// Which way across the dome its first plate sends one on.
    pub way: String,
    /// Where it throws them, and on which way that lies.
    pub ends: Vec<([f32; 3], String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outpost {
    /// Area 51's, then the base's.
    pub pads: [Pad; 2],
    /// Zones where one weighs little even with the power on.
    pub light: Vec<usize>,
    /// Area 51's machines, of which one comes down each visit.
    pub perks: Vec<usize>,
    /// Where the space suits hang.
    pub suits: Vec<[f32; 3]>,
    pub flingers: Vec<Flinger>,
    /// The two halves of the hatch over the receiving bay's plate, which the
    /// power slides apart.
    pub hatch: Vec<Piece>,
    /// Off Area 51's platform, where the dogs come.
    pub wilds: Volume,
    /// Where the astronaut comes in, and where whoever it grabs ends up.
    pub astronaut: Vec<Spot>,
    pub away: Vec<Spot>,
}

/// Whether `at` is on Earth; the base is far from it on the same map.
pub fn on_earth(at: [f32; 3]) -> bool {
    at[0] > 7_000.0 && at[1] < -7_000.0
}

pub(super) fn read<'a>(
    all: &[Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    zones: &[Zone],
    perks: &[PerkMachine],
) -> Option<Outpost> {
    let (away, home) = (
        *of("nml_teleporter").first()?,
        *of("generator_teleporter").first()?,
    );
    let gate = |name: &str, shut: f32, open: f32| {
        of(name)
            .first()
            .map(|p| (piece(p, Motion::Vanish), shut, open))
    };
    let spot = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles")[1]);
    let mut earth: Vec<_> = all
        .iter()
        .filter(|e| text(e, "script_noteworthy") == "packp_respawn_point")
        .collect();
    earth.sort_by_key(|e| text(e, "script_int").parse::<u32>().unwrap_or(0));
    Some(Outpost {
        pads: [
            Pad {
                hold: piece(away, Motion::Vanish),
                bounds: None,
                lands: earth.into_iter().map(spot).collect(),
                gates: [
                    gate("bunker_gate", -195.0, 0.0),
                    gate("bunker_gate_2", -96.0, 0.0),
                ]
                .into_iter()
                .flatten()
                .collect(),
            },
            Pad {
                hold: piece(home, Motion::Vanish),
                bounds: None,
                lands: (1..=4)
                    .filter_map(|i| {
                        of(&format!("nml_to_bridge_teleporter_player{i}_position"))
                            .first()
                            .map(|e| spot(e))
                    })
                    .collect(),
                gates: [
                    gate("teleporter_gate", 0.0, -140.0),
                    gate("teleporter_gate_top", 0.0, 256.0),
                ]
                .into_iter()
                .flatten()
                .collect(),
            },
        ],
        light: all
            .iter()
            .filter(|e| text(e, "script_string") == "lowgravity")
            .filter_map(|e| zones.iter().position(|z| z.name == text(e, "targetname")))
            .collect(),
        perks: (0..perks.len())
            .filter(|&i| on_earth(perks[i].origin))
            .collect(),
        suits: all
            .iter()
            .filter(|e| text(e, "zombie_equipment_upgrade") == "equip_gasmask_zm")
            .map(|e| at(e, "origin"))
            .collect(),
        flingers: of("trig_jump_pad")
            .iter()
            .filter_map(|trigger| {
                let start = *of(text(trigger, "target")).first()?;
                Some(Flinger {
                    over: Volume {
                        brush: piece(trigger, Motion::Vanish),
                        bounds: None,
                    },
                    wait_ms: (text(trigger, "script_wait").parse().unwrap_or(1.0) * 1_000.0) as i32,
                    way: text(start, "script_string").to_owned(),
                    ends: of(text(start, "target"))
                        .iter()
                        .map(|e| (at(e, "origin"), text(e, "script_string").to_owned()))
                        .collect(),
                })
            })
            .collect(),
        hatch: of("recieving_hatch")
            .iter()
            .filter(|e| text(e, "script_noteworthy") != "hatch_clip")
            .map(|e| piece(e, Motion::Slide(at(e, "script_vector"))))
            .collect(),
        wilds: Volume {
            brush: of("nml_dogs_volume")
                .first()
                .map(|e| piece(e, Motion::Vanish))
                .unwrap_or_default(),
            bounds: None,
        },
        astronaut: all
            .iter()
            .filter(|e| text(e, "targetname").ends_with("_spawners_astro"))
            .map(spot)
            .filter(|s| !on_earth(s.0))
            .collect(),
        away: of("struct_black_hole_teleport")
            .iter()
            .map(|e| spot(e))
            .collect(),
    })
}

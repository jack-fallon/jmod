//! What Black Ops 2's Zombies maps have players build: parts that lie about,
//! each at one of a few places, and the benches they are put together on.

use super::{Entity, Motion, Piece, at, piece, text};

/// What a finished thing is good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gives {
    /// A weapon anyone may take from its bench.
    Gun(&'static str),
    /// Turns the Blundergat into the Acid Gat.
    AcidGat,
    /// The plane, ready to go, for the first time and again.
    Plane,
    Fuel,
    /// It is only to be had.
    Nothing,
}

/// Where a thing is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// At the bench its trigger names.
    At(&'static str),
    /// At any open bench.
    Open,
    Nowhere,
}

#[derive(Debug)]
pub struct Thing {
    /// The maps it is on.
    pub maps: &'static [&'static str],
    pub title: &'static str,
    /// What its parts are named in the map, and their pictures.
    pub parts: &'static [(&'static str, &'static str)],
    pub place: Where,
    /// What it looks like finished: the entity that shows it.
    pub shown: &'static str,
    pub gives: Gives,
}

/// Everything there is to build, on all maps.
pub const THINGS: &[Thing] = &[
    Thing {
        maps: &["zm_prison"],
        title: "Zombie Shield",
        parts: &[
            ("alcatraz_shield_zm_dolly", "zm_hud_icon_dolly"),
            ("alcatraz_shield_zm_door", "zom_hud_craftable_zshield_door"),
            (
                "alcatraz_shield_zm_clamp",
                "zom_hud_craftable_zshield_clamp",
            ),
        ],
        place: Where::Open,
        shown: "bench_shield",
        gives: Gives::Gun("alcatraz_shield_zm"),
    },
    Thing {
        maps: &["zm_prison"],
        title: "Acid Gat Kit",
        parts: &[
            ("packasplat_case", "zom_hud_craftable_acidr_case"),
            ("packasplat_fuse", "zom_hud_craftable_acidr_fuse"),
            ("packasplat_blood", "zom_hud_craftable_acidr_blood"),
        ],
        place: Where::Open,
        shown: "bench_packasplat",
        gives: Gives::AcidGat,
    },
    Thing {
        maps: &["zm_prison"],
        title: "Warden's Key",
        parts: &[("quest_key1_p6_zm_al_key", "zom_hud_icon_epod_key")],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
    Thing {
        maps: &["zm_prison"],
        title: "Plane",
        parts: &[
            ("plane_cloth", "zom_hud_craftable_plane_cloth"),
            ("plane_fueltanks", "zom_hud_craftable_plane_tanks"),
            ("plane_engine", "zom_hud_craftable_plane_engines"),
            ("plane_steering", "zom_hud_craftable_plane_valve"),
            ("plane_rigging", "zom_hud_craftable_plane_rigging"),
        ],
        place: Where::At("plane_craftable_trigger"),
        shown: "plane_craftable",
        gives: Gives::Plane,
    },
    Thing {
        maps: &["zm_prison"],
        title: "Fuel",
        parts: &[
            ("refuelable_plane_fuel1", "zom_hud_craftable_plane_gascan"),
            ("refuelable_plane_fuel2", "zom_hud_craftable_plane_gascan"),
            ("refuelable_plane_fuel3", "zom_hud_craftable_plane_gascan"),
            ("refuelable_plane_fuel4", "zom_hud_craftable_plane_gascan"),
            ("refuelable_plane_fuel5", "zom_hud_craftable_plane_gascan"),
        ],
        place: Where::At("plane_fuelable_trigger"),
        shown: "plane_craftable",
        gives: Gives::Fuel,
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Zombie Shield",
        parts: &[
            ("tomb_shield_zm_top", "zom_hud_craftable_zshield_vizor"),
            ("tomb_shield_zm_door", "zom_hud_craftable_zshield_body"),
            ("tomb_shield_zm_bracket", "zom_hud_craftable_zshield_feet"),
        ],
        place: Where::Open,
        shown: "bench_shield",
        gives: Gives::Gun("tomb_shield_zm"),
    },
    Thing {
        maps: &["zm_transit"],
        title: "Zombie Shield",
        parts: &[
            ("riotshield_zm_t6_wpn_zmb_shield_dolly", "zm_hud_icon_dolly"),
            (
                "riotshield_zm_t6_wpn_zmb_shield_door",
                "zm_hud_icon_cardoor",
            ),
        ],
        place: Where::At("riotshield_zm_buildable_trigger"),
        shown: "buildable_riotshield",
        gives: Gives::Gun("riotshield_zm"),
    },
    Thing {
        maps: &["zm_transit"],
        title: "Jet Gun",
        parts: &[
            (
                "jetgun_zm_p6_zm_buildable_jetgun_wires",
                "zm_hud_icon_jetgun_wires",
            ),
            (
                "jetgun_zm_p6_zm_buildable_jetgun_engine",
                "zm_hud_icon_jetgun_engine",
            ),
            (
                "jetgun_zm_p6_zm_buildable_jetgun_guages",
                "zm_hud_icon_jetgun_gauges",
            ),
            (
                "jetgun_zm_p6_zm_buildable_jetgun_handles",
                "zm_hud_icon_jetgun_handles",
            ),
        ],
        place: Where::At("jetgun_zm_buildable_trigger"),
        shown: "buildable_jetgun",
        gives: Gives::Gun("jetgun_zm"),
    },
    Thing {
        maps: &["zm_highrise"],
        title: "Sliquifier",
        parts: &[
            (
                "slipgun_zm_t6_zmb_buildable_slipgun_extinguisher",
                "zom_hud_icon_buildable_slip_ext",
            ),
            (
                "slipgun_zm_t6_zmb_buildable_slipgun_cooker",
                "zom_hud_icon_buildable_slip_cooker",
            ),
            (
                "slipgun_zm_t6_zmb_buildable_slipgun_foot",
                "zom_hud_icon_buildable_slip_foot",
            ),
            (
                "slipgun_zm_t6_zmb_buildable_slipgun_throttle",
                "zom_hud_icon_buildable_slip_handle",
            ),
        ],
        place: Where::At("slipgun_zm_buildable_trigger"),
        shown: "buildable_slipgun",
        gives: Gives::Gun("slipgun_zm"),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Cell Key",
        parts: &[(
            "keys_zm_p6_zm_bu_sloth_key",
            "zom_hud_icon_buildable_sloth_key",
        )],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
    Thing {
        maps: &["zm_buried"],
        title: "Booze",
        parts: &[("booze_p6_zm_bu_booze", "zom_hud_icon_buildable_sloth_booze")],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
    Thing {
        maps: &["zm_buried"],
        title: "Candy",
        parts: &[(
            "candy_p6_zm_bu_sloth_candy_bowl",
            "zom_hud_icon_buildable_sloth_candy",
        )],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its thing in [`THINGS`], and which of that one's parts.
    pub thing: usize,
    pub part: usize,
    pub piece: Piece,
    /// Where it may lie, and how.
    pub spots: Vec<([f32; 3], [f32; 3])>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bench {
    pub origin: [f32; 3],
    /// What is built on it: one thing, or whatever players bring.
    pub things: Vec<(usize, Option<Piece>)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Benches {
    pub parts: Vec<Part>,
    pub benches: Vec<Bench>,
}

impl Benches {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let shown = self.benches.iter_mut().flat_map(|b| &mut b.things);
        self.parts
            .iter_mut()
            .map(|p| &mut p.piece)
            .chain(shown.filter_map(|(_, piece)| piece.as_mut()))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Benches {
    let model = |name: &str| {
        let all = of(name);
        let found = all.iter().find(|e| text(e, "classname") == "script_model");
        found.map(|e| piece(e, Motion::Vanish))
    };
    let mut out = Benches::default();
    let mut open = Vec::new();
    for (i, thing) in THINGS.iter().enumerate() {
        // Only the maps it is on have its parts.
        if thing.parts.iter().any(|(name, _)| model(name).is_none()) {
            continue;
        }
        for (part, (name, _)) in thing.parts.iter().enumerate() {
            let all = of(name);
            let lie = all
                .iter()
                .filter(|e| text(e, "classname") == "script_struct");
            let spots: Vec<_> = lie.map(|e| (at(e, "origin"), at(e, "angles"))).collect();
            if let Some(piece) = model(name).filter(|_| !spots.is_empty()) {
                out.parts.push(Part {
                    thing: i,
                    part,
                    piece,
                    spots,
                });
            }
        }
        match thing.place {
            Where::Open => open.push(i),
            Where::Nowhere => {}
            Where::At(trigger) => out.benches.extend(of(trigger).first().map(|e| Bench {
                origin: at(e, "origin"),
                things: vec![(i, model(thing.shown))],
            })),
        }
    }
    if open.is_empty() {
        return out;
    }
    let show = |name: &str, bench: usize| {
        let all = of(name);
        all.get(bench).map(|e| piece(e, Motion::Vanish))
    };
    for (i, bench) in of("open_craftable_trigger").iter().enumerate() {
        out.benches.push(Bench {
            origin: at(bench, "origin"),
            things: open
                .iter()
                .map(|&t| (t, show(THINGS[t].shown, i)))
                .collect(),
        });
    }
    out
}

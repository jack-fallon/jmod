//! What Black Ops 2's Zombies maps have players build: parts that lie about,
//! each at one of a few places, and the benches they are put together on.

use super::{Entity, Motion, Piece, at, piece, text};

/// What players put down where they like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Gear {
    Turbine,
    Turret,
    Trap,
    Trample,
    Subwoofer,
    Chopper,
}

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
    /// Carried about and put down anywhere.
    Gear(Gear),
    /// The switch that turns the map's power on, and its Pack-a-Punch.
    Power,
    Pack,
    /// The plow on the front of TranZit's bus, the ladder at its back, and
    /// the hatch in its roof or in that of the diner.
    Plow,
    Ladder,
    Hatch,
    /// One of Origins' staffs, whose guns' names begin so. There is only
    /// one of each, and nobody carries two.
    Staff(&'static str),
    /// It calls lifts, and is kept beside another part.
    Key,
    /// Flies beside whoever lets it go.
    Drone,
    /// Buried's quest goes on from that one of its towers.
    Tower(u8),
    /// Takes the navigation card of another map.
    Table,
    /// It is only to be had.
    Nothing,
}

/// Where a thing is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// At the bench its trigger names.
    At(&'static str),
    /// At either.
    AtOne([&'static str; 2]),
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
    Thing {
        maps: &["zm_transit", "zm_buried"],
        title: "Turbine",
        parts: &[
            ("turbine_p6_zm_buildable_turbine_fan", "zm_hud_icon_fan"),
            (
                "turbine_p6_zm_buildable_turbine_rudder",
                "zm_hud_icon_rudder",
            ),
            (
                "turbine_p6_zm_buildable_turbine_mannequin",
                "zm_hud_icon_mannequin",
            ),
        ],
        place: Where::At("turbine_buildable_trigger"),
        shown: "buildable_turbine",
        gives: Gives::Gear(Gear::Turbine),
    },
    Thing {
        maps: &["zm_transit"],
        title: "Turret",
        parts: &[
            ("turret_t6_wpn_lmg_rpd_world", "zm_hud_icon_turrethead"),
            (
                "turret_p6_zm_buildable_turret_mower",
                "zm_hud_icon_lawnmower",
            ),
            ("turret_p6_zm_buildable_turret_ammo", "zm_hud_icon_ammobox"),
        ],
        place: Where::At("turret_buildable_trigger"),
        shown: "buildable_turret",
        gives: Gives::Gear(Gear::Turret),
    },
    Thing {
        maps: &["zm_transit"],
        title: "Electric Trap",
        parts: &[
            (
                "electric_trap_p6_zm_buildable_etrap_base",
                "zm_hud_icon_coil",
            ),
            (
                "electric_trap_p6_zm_buildable_etrap_tvtube",
                "zm_hud_icon_tvtube",
            ),
        ],
        place: Where::At("electric_trap_buildable_trigger"),
        shown: "buildable_trap",
        gives: Gives::Gear(Gear::Trap),
    },
    Thing {
        maps: &["zm_transit"],
        title: "Power Switch",
        parts: &[
            (
                "powerswitch_p6_zm_buildable_pswitch_hand",
                "zm_hud_icon_arm",
            ),
            (
                "powerswitch_p6_zm_buildable_pswitch_body",
                "zm_hud_icon_panel",
            ),
            (
                "powerswitch_p6_zm_buildable_pswitch_lever",
                "zm_hud_icon_lever",
            ),
        ],
        place: Where::At("powerswitch_buildable_trigger"),
        shown: "",
        gives: Gives::Power,
    },
    Thing {
        maps: &["zm_transit"],
        title: "Pack-a-Punch",
        parts: &[
            ("pap_p6_zm_buildable_battery", "zm_hud_icon_battery"),
            ("pap_p6_zm_buildable_pap_body", "zm_hud_icon_papbody"),
            ("pap_p6_zm_buildable_pap_table", "zm_hud_icon_chairleg"),
        ],
        place: Where::At("pap_buildable_trigger"),
        shown: "",
        gives: Gives::Pack,
    },
    Thing {
        maps: &["zm_transit", "zm_highrise", "zm_buried"],
        title: "NAV Table",
        parts: &[
            (
                "sq_common_p6_zm_buildable_sq_electric_box",
                "zm_hud_icon_sq_powerbox",
            ),
            (
                "sq_common_p6_zm_buildable_sq_meteor",
                "zm_hud_icon_sq_meteor",
            ),
            (
                "sq_common_p6_zm_buildable_sq_scaffolding",
                "zm_hud_icon_sq_scafold",
            ),
            (
                "sq_common_p6_zm_buildable_sq_transceiver",
                "zm_hud_icon_sq_tranceiver",
            ),
        ],
        place: Where::At("sq_common_buildable_trigger"),
        shown: "buildable_sq_common",
        gives: Gives::Table,
    },
    Thing {
        maps: &["zm_highrise", "zm_buried"],
        title: "Trample Steam",
        parts: &[
            (
                "springpad_zm_p6_zm_buildable_tramplesteam_door",
                "zom_hud_trample_steam_screen",
            ),
            (
                "springpad_zm_p6_zm_buildable_tramplesteam_bellows",
                "zom_hud_trample_steam_bellow",
            ),
            (
                "springpad_zm_p6_zm_buildable_tramplesteam_compressor",
                "zom_hud_trample_steam_compressor",
            ),
            (
                "springpad_zm_p6_zm_buildable_tramplesteam_flag",
                "zom_hud_trample_steam_whistle",
            ),
        ],
        place: Where::At("springpad_zm_buildable_trigger"),
        shown: "buildable_springpad",
        gives: Gives::Gear(Gear::Trample),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Subwoofer",
        parts: &[
            (
                "subwoofer_zm_t6_wpn_zmb_subwoofer_parts_speaker",
                "zom_hud_icon_buildable_woof_speaker",
            ),
            (
                "subwoofer_zm_t6_wpn_zmb_subwoofer_parts_motor",
                "zom_hud_icon_buildable_woof_motor",
            ),
            (
                "subwoofer_zm_t6_wpn_zmb_subwoofer_parts_table",
                "zom_hud_icon_buildable_woof_frame",
            ),
            (
                "subwoofer_zm_t6_wpn_zmb_subwoofer_parts_mount",
                "zom_hud_icon_buildable_woof_chains",
            ),
        ],
        place: Where::At("subwoofer_zm_buildable_trigger"),
        shown: "buildable_subwoofer",
        gives: Gives::Gear(Gear::Subwoofer),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Head Chopper",
        parts: &[
            (
                "headchopper_zm_t6_wpn_zmb_chopper_part_blade",
                "zom_hud_icon_buildable_chop_a",
            ),
            (
                "headchopper_zm_t6_wpn_zmb_chopper_part_crank",
                "zom_hud_icon_buildable_chop_b",
            ),
            (
                "headchopper_zm_t6_wpn_zmb_chopper_part_hinge",
                "zom_hud_icon_buildable_chop_c",
            ),
            (
                "headchopper_zm_t6_wpn_zmb_chopper_part_mount",
                "zom_hud_icon_buildable_chop_d",
            ),
        ],
        place: Where::At("headchopper_buildable_trigger"),
        shown: "buildable_headchopper",
        gives: Gives::Gear(Gear::Chopper),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Gallows",
        parts: &[
            (
                "buried_sq_bt_m_tower_p6_zm_bu_sq_buildable_battery",
                "zm_hud_icon_battery",
            ),
            (
                "buried_sq_bt_m_tower_p6_zm_bu_sq_vaccume_tube",
                "zm_hud_icon_sq_powerbox",
            ),
        ],
        place: Where::At("sq_m_tower_buildable_trigger"),
        shown: "",
        gives: Gives::Tower(0),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Guillotine",
        parts: &[
            (
                "buried_sq_bt_r_tower_p6_zm_bu_sq_crystal",
                "zm_hud_icon_sq_powerbox",
            ),
            (
                "buried_sq_bt_r_tower_p6_zm_bu_sq_satellite_dish",
                "zm_hud_icon_sq_powerbox",
            ),
        ],
        place: Where::At("sq_r_tower_buildable_trigger"),
        shown: "",
        gives: Gives::Tower(1),
    },
    Thing {
        maps: &["zm_buried"],
        title: "Tower",
        parts: &[
            (
                "buried_sq_bt_m_tower_p6_zm_bu_sq_antenna",
                "zm_hud_icon_sq_powerbox",
            ),
            (
                "buried_sq_bt_m_tower_p6_zm_bu_sq_wire_spool",
                "zm_hud_icon_sq_powerbox",
            ),
        ],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
    Thing {
        maps: &["zm_highrise"],
        title: "Elevator Key",
        parts: &[("keys_zm_P6_zm_hr_key", "zom_hud_icon_epod_key")],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Key,
    },
    Thing {
        maps: &["zm_transit"],
        title: "Bus Plow",
        parts: &[(
            "cattlecatcher_veh_t6_civ_bus_zombie_cow_catcher",
            "zm_hud_icon_plow",
        )],
        place: Where::At("trigger_plow"),
        shown: "",
        gives: Gives::Plow,
    },
    Thing {
        maps: &["zm_transit"],
        title: "Bus Ladder",
        parts: &[(
            "busladder_com_stepladder_large_closed",
            "zm_hud_icon_ladder",
        )],
        place: Where::At("bus_ladder_trigger"),
        shown: "",
        gives: Gives::Ladder,
    },
    Thing {
        maps: &["zm_transit"],
        title: "Roof Hatch",
        parts: &[(
            "bushatch_veh_t6_civ_bus_zombie_roof_hatch",
            "zm_hud_icon_hatch",
        )],
        place: Where::AtOne(["bus_hatch_bottom_trigger", "diner_hatch_trigger"]),
        shown: "",
        gives: Gives::Hatch,
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Maxis Drone",
        parts: &[
            ("equip_dieseldrone_zm_body", "zom_hud_craftable_zquad_body"),
            (
                "equip_dieseldrone_zm_brain",
                "zom_hud_craftable_zquad_brain",
            ),
            (
                "equip_dieseldrone_zm_engine",
                "zom_hud_craftable_zquad_engine",
            ),
        ],
        place: Where::Open,
        shown: "bench_drone",
        gives: Gives::Drone,
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Staff of Fire",
        parts: &[
            ("elemental_staff_fire_gem", "zom_hud_craftable_element_fire"),
            (
                "elemental_staff_fire_upper_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_fire_middle_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_fire_lower_staff",
                "zom_hud_craftable_staff",
            ),
        ],
        place: Where::At("staff_fire_craftable_trigger"),
        shown: "craftable_staff_fire_zm",
        gives: Gives::Staff("staff_fire"),
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Staff of Wind",
        parts: &[
            ("elemental_staff_air_gem", "zom_hud_craftable_element_wind"),
            ("elemental_staff_air_upper_staff", "zom_hud_craftable_staff"),
            (
                "elemental_staff_air_middle_staff",
                "zom_hud_craftable_staff",
            ),
            ("elemental_staff_air_lower_staff", "zom_hud_craftable_staff"),
        ],
        place: Where::At("staff_air_craftable_trigger"),
        shown: "craftable_staff_air_zm",
        gives: Gives::Staff("staff_air"),
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Staff of Lightning",
        parts: &[
            (
                "elemental_staff_lightning_gem",
                "zom_hud_craftable_element_lightning",
            ),
            (
                "elemental_staff_lightning_upper_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_lightning_middle_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_lightning_lower_staff",
                "zom_hud_craftable_staff",
            ),
        ],
        place: Where::At("staff_lightning_craftable_trigger"),
        shown: "craftable_staff_lightning_zm",
        gives: Gives::Staff("staff_lightning"),
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Staff of Ice",
        parts: &[
            (
                "elemental_staff_water_gem",
                "zom_hud_craftable_element_water",
            ),
            (
                "elemental_staff_water_upper_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_water_middle_staff",
                "zom_hud_craftable_staff",
            ),
            (
                "elemental_staff_water_lower_staff",
                "zom_hud_craftable_staff",
            ),
        ],
        place: Where::At("staff_water_craftable_trigger"),
        shown: "craftable_staff_water_zm",
        gives: Gives::Staff("staff_water"),
    },
    Thing {
        maps: &["zm_tomb"],
        title: "Gramophone",
        parts: &[
            ("gramophone_vinyl_player", "zom_hud_craftable_gramophone"),
            ("gramophone_vinyl_master", "zom_hud_craftable_record"),
            ("gramophone_vinyl_fire", "zom_hud_craftable_record"),
            ("gramophone_vinyl_air", "zom_hud_craftable_record"),
            ("gramophone_vinyl_elec", "zom_hud_craftable_record"),
            ("gramophone_vinyl_ice", "zom_hud_craftable_record"),
        ],
        place: Where::Nowhere,
        shown: "",
        gives: Gives::Nothing,
    },
];

pub const KEY: &str = "keys_zm_P6_zm_hr_key";

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its thing in [`THINGS`], and which of that one's parts.
    pub thing: usize,
    pub part: usize,
    pub piece: Piece,
    /// Where it may lie, and how.
    pub spots: Vec<([f32; 3], [f32; 3])>,
    /// The first match always has it at the first of them.
    pub sure: bool,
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
    /// The Pack-a-Punch, where players build it.
    pub pack: Vec<Piece>,
}

impl Benches {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let shown = self.benches.iter_mut().flat_map(|b| &mut b.things);
        self.parts
            .iter_mut()
            .map(|p| &mut p.piece)
            .chain(shown.filter_map(|(_, piece)| piece.as_mut()))
            .chain(&mut self.pack)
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
            let others = of(&format!("{name}_alt"));
            let lie = all
                .iter()
                .chain(&others)
                .filter(|e| text(e, "classname") == "script_struct");
            let mut lie: Vec<_> = lie.collect();
            let always = |e: &&&Entity<'_>| !matches!(text(e, "script_forcespawn"), "" | "0");
            let sure = lie.iter().any(always);
            lie.sort_by_key(|e| !always(e));
            let spots: Vec<_> = lie.iter().map(|e| (at(e, "origin"), at(e, "angles"))).collect();
            if let Some(piece) = model(name).filter(|_| !spots.is_empty()) {
                out.parts.push(Part {
                    thing: i,
                    part,
                    piece,
                    spots,
                    sure,
                });
            }
        }
        let triggers = match thing.place {
            Where::Open => {
                open.push(i);
                Vec::new()
            }
            Where::Nowhere => Vec::new(),
            Where::At(trigger) => vec![trigger],
            Where::AtOne(triggers) => triggers.to_vec(),
        };
        for trigger in triggers {
            out.benches.extend(of(trigger).first().map(|e| Bench {
                origin: at(e, "origin"),
                things: vec![(i, model(thing.shown))],
            }));
        }
    }
    if out
        .benches
        .iter()
        .any(|b| THINGS[b.things[0].0].gives == Gives::Pack)
    {
        let all = of("made_specialty_weapupgrade");
        out.pack = all.iter().map(|e| piece(e, Motion::Vanish)).collect();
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

//! Black Ops 2's Zombies maps leave much of what stands in them to their
//! scripts: machines, mystery boxes, wall guns and window boards are only
//! spots in the map's text. Here each spot becomes the thing itself, worded
//! as the first game's maps word it, so one mode can play both.

use std::collections::HashMap;

/// Which part of a map is played, by the names its text sorts things with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bo2ZombiesPlace {
    pub mode: &'static str,
    pub place: &'static str,
    /// The zone with the mode's own cast.
    pub zone: Option<&'static str>,
    /// Middle and reach of what is played, where that is not all of it.
    pub within: Option<([f32; 2], f32)>,
    /// Its mystery boxes; none named is all of them.
    pub chests: &'static [&'static str],
    /// Doors nobody can open here, by flag or kind.
    pub shut: &'static [&'static str],
    /// A model of unseen walls around it, and where that stands.
    pub fence: Option<(&'static str, [f32; 3])>,
}

/// Mob of the Dead's trap: at rest, on its way, and at speed.
const FAN: &str = "plays|fxanim_zom_al_trap_fan_end_anim||0;fxanim_zom_al_trap_fan_start_anim|trap_fan_start|0;fxanim_zom_al_trap_fan_idle_anim|trap_fan_run|0";

/// What open benches show: its name, a part of it, its model, how that moves, and how far
/// above the bench's own point it stands.
const BENCHED: [(&str, &str, &str, &str, f32); 4] = [
    (
        "bench_shield",
        "alcatraz_shield_zm_door",
        "t6_wpn_zmb_shield_dlc2_dmg0_world",
        "",
        26.0,
    ),
    (
        "bench_shield",
        "tomb_shield_zm_door",
        "t6_wpn_zmb_shield_dlc4_dmg0_world",
        "",
        26.0,
    ),
    (
        "bench_drone",
        "equip_dieseldrone_zm_body",
        "veh_t6_dlc_zm_quadrotor",
        "",
        10.0,
    ),
    (
        "bench_packasplat",
        "packasplat_case",
        "p6_anim_zm_al_packasplat",
        "plays|fxanim_zom_al_packasplat_idle_anim||0",
        0.0,
    ),
];

/// The plane's bones for its parts, and those only seen while it is on the
/// ground.
const PLANE_PARTS: &str =
    "tag_support_upper,tag_wing_skins_up,tag_engines_up,tag_feul_tanks,tag_control_mechanism,";
const PLANE_GROUNDED: &str = "tag_engine_ground,tag_clothes_ground,tag_fuel_hose";
const DIGITS: &str = "j_0,j_1,j_2,j_3,j_4,j_5,j_6,j_7,j_8,j_9,j_off";

/// Mob of the Dead's plane with and without its parts, and its number tubes,
/// whose ten digits are all there at once until told apart.
fn quest_shows(out: &mut String, e: &Fields<'_>) -> bool {
    let (name, noted, model) = (
        get(e, "targetname"),
        get(e, "script_noteworthy"),
        get(e, "model"),
    );
    let mut as_one = |key: &'static str, named: &str, model: &str| {
        let mut shown = e.clone();
        shown.retain(|(k, _)| *k != key && *k != "model");
        shown.extend([(key, named), ("model", model)]);
        write(out, &shown);
    };
    let (key, named) = match model {
        "p6_anim_zm_al_nixie_tubes" => ("targetname", name),
        "p6_anim_zm_al_citadel_numbers" => ("script_noteworthy", noted),
        "veh_t6_dlc_zombie_plane_whole" if name == "plane_craftable" => {
            as_one("targetname", name, &format!("{model}%-{PLANE_GROUNDED}"));
            as_one(
                "targetname",
                "plane_bare",
                &format!("{model}%-{PLANE_PARTS}{PLANE_GROUNDED}"),
            );
            return true;
        }
        _ => return false,
    };
    if key == "targetname" {
        as_one(key, named, &format!("{model}%-{DIGITS}"));
    }
    for d in 0..10 {
        as_one(key, &format!("{named}_{d}"), &format!("{model}%+j_{d}"));
    }
    true
}

/// Buried's last machine, which opens once all three quests are one side's.
const MACHINE: &str = "sq_endgame_machine";
const MACHINE_PLAYS: &str =
    "plays|o_zombie_end_game_close||0;o_zombie_end_game_open|endgame_open|0";
/// The navigation cards, by something only their map has: TranZit's, Die
/// Rise's and Buried's.
const CARDS: [(&str, &str, &str); 3] = [
    ("the_bus", "-6245 5479.5 -55.35", "0 0 0"),
    ("elevator_bldg1b_body", "1743 1070 3244.5", "0 0 0"),
    ("maze_blocker", "2990 287.75 123.75", "0 0 71.99"),
];

/// What Mob of the Dead's quests show that the map only has the places of.
const QUEST_STANDS: [&str; 5] = [
    MACHINE,
    "struct_sq_bg_macguffin",
    "sq_bg_reward",
    "sq_at_",
    "s_rising_spork",
];

/// Parts players find to build things of.
fn is_part(name: &str) -> bool {
    [
        "alcatraz_shield_zm_",
        "packasplat_",
        "tomb_shield_zm_",
        "riotshield_zm_t6_",
        "jetgun_zm_p6_",
        "slipgun_zm_t6_",
        "quest_key1_",
        "plane_cloth",
        "plane_fueltanks",
        "plane_engine",
        "plane_steering",
        "plane_rigging",
        "refuelable_plane_fuel",
        "keys_zm_p6_zm_bu_",
        "booze_p6_",
        "candy_p6_",
        "turbine_p6_",
        "turret_p6_",
        "turret_t6_",
        "electric_trap_p6_",
        "pap_p6_",
        "springpad_zm_p6_",
        "subwoofer_zm_t6_",
        "headchopper_zm_t6_",
        "sq_common_p6_",
        "keys_zm_P6_zm_hr_",
        "cattlecatcher_",
        "bushatch_",
        "busladder_",
        "elemental_staff_",
        "gramophone_vinyl_",
        "equip_dieseldrone_zm_",
    ]
    .iter()
    .any(|start| name.starts_with(start))
}

fn floats(text: &str) -> [f32; 3] {
    let mut read = text.split_whitespace().map(|n| n.parse().unwrap_or(0.0));
    std::array::from_fn(|_| read.next().unwrap_or(0.0))
}

/// What moves with people on or against it, by name.
const MOVING: [&str; 17] = [
    "tank",
    "the_bus",
    "elevator_bldg1b_body",
    "elevator_bldg1c_body",
    "elevator_bldg1d_body",
    "elevator_bldg3_body",
    "elevator_bldg3b_body",
    "elevator_bldg3c_body",
    "elevator_bldg3d_body",
    "shower_key_door",
    "cable_puzzle_gate_01",
    "cable_puzzle_gate_02",
    "zipline_gondola",
    "gondola_doors",
    "gondola_gates",
    "gondola_landing_doors",
    "gondola_landing_gates",
];

/// Before the name of the model whose shape a brush has: whoever builds the
/// map's collision puts the brush's number there.
pub const BO2_MOVING_SOLID: &str = "*solid ";

/// The same for a shape as plain as the box around the model, or one from
/// three numbers to three others.
pub const BO2_MOVING_BOX: &str = "*solid box ";

/// What a Zombies level plays, by its map key.
pub fn bo2_zombies_place(level: &str) -> Option<Bo2ZombiesPlace> {
    let of = |mode, place| Bo2ZombiesPlace {
        mode,
        place,
        ..Bo2ZombiesPlace::default()
    };
    let survival = Some("so_zsurvival_zm_transit");
    Some(match level.strip_prefix("t6:")? {
        "zm_nuked" => of("zstandard", "nuked"),
        "zm_transit" => Bo2ZombiesPlace {
            zone: Some("so_zclassic_zm_transit"),
            ..of("zclassic", "transit")
        },
        "zm_transit_town" => Bo2ZombiesPlace {
            zone: survival,
            within: Some(([1_400.0, -400.0], 2_600.0)),
            chests: &["town_chest", "town_chest_2"],
            fence: Some(("zm_collision_transit_town_survival", [1_363.0, 471.0, 0.0])),
            ..of("zstandard", "town")
        },
        "zm_transit_farm" => Bo2ZombiesPlace {
            zone: survival,
            within: Some(([8_000.0, -5_700.0], 2_600.0)),
            chests: &["farm_chest"],
            shut: &["OnFarm_enter"],
            ..of("zstandard", "farm")
        },
        "zm_transit_depot" => Bo2ZombiesPlace {
            zone: survival,
            within: Some(([-6_900.0, 4_800.0], 2_000.0)),
            chests: &["depot_chest"],
            shut: &["local_electric_door"],
            fence: Some((
                "zm_collision_transit_busdepot_survival",
                [-6_896.0, 4_744.0, 0.0],
            )),
            ..of("zstandard", "transit")
        },
        "zm_highrise" => of("zclassic", "rooftop"),
        // The other side's own things are there.
        "zm_prison" => Bo2ZombiesPlace {
            zone: Some("so_zclassic_zm_prison"),
            ..of("zclassic", "prison")
        },
        "zm_buried" => Bo2ZombiesPlace {
            zone: Some("so_zclassic_zm_buried"),
            ..of("zclassic", "processing")
        },
        "zm_tomb" => of("zclassic", "tomb"),
        _ => return None,
    })
}

/// Die Rise's lifts: where each stands, which way, and the machine aboard.
const CABS: [(&str, [f32; 3], f32, Option<(&str, &str)>); 8] = [
    (
        "1b",
        [1_962.0, 1_776.5, 3_384.0],
        90.0,
        Some(("specialty_quickrevive", "zombie_vending_revive")),
    ),
    (
        "1c",
        [1_650.0, 2_268.5, 3_208.0],
        90.0,
        Some(("specialty_finalstand", "p6_zm_vending_chugabud")),
    ),
    (
        "1d",
        [1_378.0, 1_220.0, 3_208.0],
        180.0,
        Some(("specialty_fastreload", "zombie_vending_sleight")),
    ),
    (
        "3",
        [2_389.75, -777.751, 2_688.0],
        240.0,
        Some(("specialty_armorvest", "zombie_vending_jugg")),
    ),
    (
        "3b",
        [2_757.29, -679.128, 1_280.0],
        330.0,
        Some(("specialty_weapupgrade", "p6_anim_zm_buildable_pap")),
    ),
    (
        "3c",
        [1_384.5, -654.751, 1_288.0],
        240.0,
        Some(("specialty_rof", "zombie_vending_doubletap2")),
    ),
    (
        "3d",
        [3_130.5, -16.7527, 2_696.0],
        330.0,
        Some((
            "specialty_additionalprimaryweapon",
            "zombie_vending_three_gun",
        )),
    ),
    // The way down, at both its ends.
    ("1a", [1_118.0, 1_280.0, 3_384.0], 180.0, None),
];
const POD: &str = "p6_anim_zm_hr_elevator_freight";
const POD_LANDS: f32 = 1_448.0;

/// Models whose own walls keep players in or out: which, where, and how
/// turned. Cabs are open where their door is.
pub fn bo2_zombies_walls(at: Bo2ZombiesPlace) -> Vec<(&'static str, [f32; 3], f32)> {
    let mut out: Vec<_> = at
        .fence
        .map(|(model, spot)| (model, spot, 0.0))
        .into_iter()
        .collect();
    if at.place == "rooftop" {
        for (name, spot, yaw, _) in CABS {
            // The others move.
            if name == "1a" {
                out.push((POD, spot, yaw));
                out.push((POD, [spot[0], spot[1], POD_LANDS], yaw));
            }
        }
    }
    out
}

/// At the back of a cab, facing the door.
fn in_cab([x, y, z]: [f32; 3], yaw: f32) -> [f32; 3] {
    let (sin, cos) = yaw.to_radians().sin_cos();
    [x + cos * 58.0, y + sin * 58.0, z + 8.0]
}

/// What is built onto TranZit's bus, and only then there.
const BUILT_ON: [&str; 6] = [
    "hatch_mantle",
    "hatch_clip",
    "ladder_mantle",
    "plow_clip",
    "bus_path_blocker",
    "bus_roof_watch",
];
/// What of its model only shows once it is built, or broken.
const BUS_BARE: &str =
    "%-tag_plow_attach,tag_hatch_damaged,tag_hatch_attach_ladder,tag_hatch_pristine";
/// Its doors are solid on their own, while they are shut, and the steps
/// behind them are made anew: they leave a player no room. So is the lid of
/// its hatch.
const BUS_PANELS: &str = ",doors_front_left_2_jnt,doors_front_right_2_jnt,\
                          doors_rear_left_2_jnt,doors_rear_right_2_jnt,\
                          tag_hatch_pristine,tag_hatch_damaged,tag_hatch_attach_ladder,\
                          300 -80 19 363 -43 126,27 -80 19 90 -43 126";
const BUS_DOORS: &str =
    "plays|v_zombie_bus_all_doors_close||0;v_zombie_bus_all_doors_open|bus_doors_open|0";

/// TranZit's bus is a vehicle in the map's text; here it is a model that
/// moves. Other modes do without it.
fn bus(out: &mut Vec<Vec<(String, String)>>, runs: bool) {
    let of = |e: &[(String, String)], key: &str| {
        e.iter()
            .find(|(k, _)| k == key)
            .map_or(String::new(), |(_, v)| v.clone())
    };
    let part = |e: &[(String, String)]| {
        let (name, class) = (of(e, "targetname"), of(e, "classname"));
        BUILT_ON.contains(&name.as_str())
            || name.starts_with("tag_entry_point") && class != "trigger_radius"
            || !runs
                && (name.starts_with("bus_door")
                    || name.starts_with("bus_driver")
                    || name == "the_bus")
            || !runs && of(e, "script_noteworthy").starts_with("bus_buyable")
    };
    out.retain(|e| !part(e));
    for e in out.iter_mut().filter(|e| of(e, "targetname") == "the_bus") {
        for (key, value) in e.iter_mut() {
            if key == "classname" {
                *value = "script_model".to_owned();
            } else if key == "model" {
                value.push_str(BUS_BARE);
            }
        }
        e.push(("script_fxid".to_owned(), BUS_DOORS.to_owned()));
    }
    let Some(stands) = out
        .iter()
        .find(|e| runs && of(e, "targetname") == "the_bus")
        .map(|e| of(e, "origin"))
    else {
        return;
    };
    // Its plow is shown by itself, once it is built.
    let plow = [
        ("classname", "script_model"),
        ("targetname", "bus_plow"),
        ("model", "veh_t6_civ_bus_zombie%+tag_plow_attach"),
        ("origin", &stands),
    ];
    out.push(plow.map(|(k, v)| (k.to_owned(), v.to_owned())).into());
    // And so are its hatch, shut and open, and the ladder at its back.
    let [x, y, z] = floats(&stands);
    let hangs = format!("{} {} {}", x - 38.56, y + 75.79, z + 23.48);
    let lid = format!("{BO2_MOVING_BOX}196 -29 143 255 29 150");
    let built = [
        (
            "script_model",
            "bus_hatch",
            "veh_t6_civ_bus_zombie%+tag_hatch_pristine",
            &stands,
            "0 0 0",
        ),
        (
            "script_brushmodel",
            "bus_hatch",
            lid.as_str(),
            &stands,
            "0 0 0",
        ),
        (
            "script_model",
            "bus_hatch_open",
            "veh_t6_civ_bus_zombie%+tag_hatch_attach_ladder",
            &stands,
            "0 0 0",
        ),
        (
            "script_model",
            "bus_ladder",
            "com_stepladder_large_closed",
            &hangs,
            "0 185.4 0",
        ),
    ];
    for (class, name, model, origin, angles) in built {
        let keys = [
            ("classname", class),
            ("targetname", name),
            ("model", model),
            ("origin", origin),
            ("angles", angles),
        ];
        out.push(keys.map(|(k, v)| (k.to_owned(), v.to_owned())).into());
    }
    // Its own lowest step is too high to walk onto.
    let steps =
        ["-94 -24", "-76 20", "-60 29", "-49 38"].map(|s| s.split_once(' ').unwrap_or_default());
    let doors = [(303, 360), (30, 87)];
    let sides = doors.iter().flat_map(|(from, to)| {
        steps.map(|(out, up)| {
            let (low, up) = if up == "-24" {
                ("-24", "6")
            } else {
                ("-4", up)
            };
            format!("{from} {out} {low} {to} -42 {up}")
        })
    });
    for side in sides {
        let step = [
            ("classname", "script_brushmodel".to_owned()),
            ("targetname", "bus_step".to_owned()),
            ("model", format!("{BO2_MOVING_BOX}{side}")),
            ("origin", stands.clone()),
        ];
        out.push(step.map(|(k, v)| (k.to_owned(), v)).into());
    }
}

/// What a map's script moves before anyone sees it.
fn arrange(out: &mut Vec<Vec<(String, String)>>, at: Bo2ZombiesPlace) {
    fn set(e: &mut [(String, String)], key: &str, value: String) {
        if let Some(field) = e.iter_mut().find(|(k, _)| k == key) {
            field.1 = value;
        }
    }
    let has = |e: &[(String, String)], key: &str, value: &str| {
        e.iter().any(|(k, v)| k == key && v == value)
    };
    let spot = |[x, y, z]: [f32; 3]| format!("{x} {y} {z}");
    if at.zone.is_some_and(|zone| zone.ends_with("zm_transit")) {
        bus(out, at.mode == "zclassic");
    }
    match at.place {
        "tomb" => {
            // The tank is a vehicle there; here it is a model that moves, and
            // lies as its own numbers have it.
            out.retain(|e| !has(e, "targetname", "tank_path_blocker"));
            for e in out.iter_mut().filter(|e| has(e, "targetname", "tank")) {
                if has(e, "classname", "script_vehicle") {
                    set(e, "classname", "script_model".to_owned());
                }
                set(e, "angles", "0 0 0".to_owned());
            }
        }
        "rooftop" => {
            out.retain(|e| {
                !has(e, "targetname", "zm_perk_machine")
                    && !has(e, "script_noteworthy", "zm_random_machine")
            });
            for (name, stands, yaw, machine) in CABS {
                let body = format!("elevator_bldg{name}_body");
                for e in out.iter_mut().filter(|e| has(e, "targetname", &body)) {
                    let home = e
                        .iter()
                        .find(|(k, _)| k == "origin")
                        .map(|(_, v)| v.clone());
                    set(e, "origin", spot(stands));
                    e.push(("script_origin".to_owned(), home.unwrap_or_default()));
                    if let Some((perk, _)) = machine {
                        e.push(("script_noteworthy".to_owned(), perk.to_owned()));
                    }
                }
                let Some((perk, model)) = machine else {
                    continue;
                };
                let back = in_cab(stands, yaw);
                out.push(
                    [
                        ("classname", "script_struct"),
                        ("targetname", "zm_perk_machine"),
                        ("script_noteworthy", perk),
                        ("model", model),
                        ("origin", &spot(back)),
                        ("angles", &format!("0 {} 0", (yaw + 270.0) % 360.0)),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into(),
                );
            }
        }
        // The machine at the bridge is a flight away; the other modes have
        // theirs up on the roof.
        "prison" => {
            for e in out
                .iter_mut()
                .filter(|e| has(e, "script_noteworthy", "specialty_weapupgrade"))
            {
                let far = e
                    .iter()
                    .any(|(k, v)| k == "script_string" && v.contains("zclassic"));
                let sorted = if far {
                    "elsewhere"
                } else {
                    "zclassic_perks_prison"
                };
                set(e, "script_string", sorted.to_owned());
            }
            // The island has machines of its own make.
            for e in out
                .iter_mut()
                .filter(|e| has(e, "targetname", "zm_perk_machine"))
            {
                let own = e.iter().find(|(k, _)| k == "model").and_then(|(_, model)| {
                    Some(match model.strip_prefix("zombie_vending_") {
                        Some("ads_on") => "p6_zm_al_vending_ads_on".to_owned(),
                        Some(kind) => format!("p6_zm_al_vending_{kind}_on"),
                        None if model.contains("buildable_pap") => {
                            "p6_zm_al_vending_pap_on".to_owned()
                        }
                        None => return None,
                    })
                });
                if let Some(own) = own {
                    set(e, "model", own);
                }
            }
        }
        // The fountain only the giant can break.
        "processing" => {
            let parts = out
                .iter()
                .find(|e| has(e, "script_noteworthy", "courtyard_fountain"))
                .and_then(|e| e.iter().find(|(k, _)| k == "target"))
                .map(|(_, v)| v.clone());
            for e in out.iter_mut() {
                if has(e, "script_noteworthy", "courtyard_fountain") {
                    set(e, "target", "courtyard_fountain".to_owned());
                } else if has(e, "targetname", "sloth_fountain_clip")
                    || parts.as_ref().is_some_and(|p| has(e, "targetname", p))
                {
                    set(e, "targetname", "courtyard_fountain".to_owned());
                }
            }
        }
        _ => {}
    }
}

type Fields<'a> = Vec<(&'a str, &'a str)>;

fn fields(block: &str) -> Fields<'_> {
    block
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('"');
            let (_, key, _, value) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            Some((key, value))
        })
        .collect()
}

fn get<'a>(e: &Fields<'a>, key: &str) -> &'a str {
    e.iter().find(|(k, _)| *k == key).map_or("", |(_, v)| v)
}

fn write(out: &mut String, e: &[(&str, &str)]) {
    out.push_str("{\n");
    for (key, value) in e {
        out.push_str(&format!("\"{key}\" \"{value}\"\n"));
    }
    out.push_str("}\n");
}

/// What each wall sells, where, and facing where.
pub fn bo2_wall_guns(text: &str) -> Vec<(String, [f32; 3], [f32; 3])> {
    let three = |s: &str| {
        let mut n = s.split_whitespace().map(|n| n.parse().unwrap_or(0.0));
        [0; 3].map(|_| n.next().unwrap_or(0.0))
    };
    text.split('}')
        .map(fields)
        .filter(|e| !get(e, "zombie_weapon_upgrade").is_empty())
        .map(|e| {
            (
                get(&e, "zombie_weapon_upgrade").to_owned(),
                three(get(&e, "origin")),
                three(get(&e, "angles")),
            )
        })
        .collect()
}

/// The machines and boxes of a map's finished text: model, place and turn.
pub fn bo2_zombies_fixtures(text: &str) -> Vec<(String, [f32; 3], f32)> {
    let number = |s: &str, i: usize| {
        s.split_whitespace()
            .nth(i)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0.0)
    };
    // What has a shape that moves does not stand still as well.
    let moves = |name: &str| text.contains(&format!("\"{BO2_MOVING_BOX}{name}\""));
    text.split('}')
        .map(fields)
        .filter(|e| {
            let (name, model) = (get(e, "targetname"), get(e, "model"));
            get(e, "classname") == "script_model"
                && !moves(model)
                && (name.starts_with("made_")
                    || name.ends_with("_zbarrier") && model.ends_with("magic_box"))
        })
        .map(|e| {
            let at = get(&e, "origin");
            let place = [number(at, 0), number(at, 1), number(at, 2)];
            (
                get(&e, "model").to_owned(),
                place,
                number(get(&e, "angles"), 1),
            )
        })
        .collect()
}

/// Machines whose drink jmod does not have.
const UNKNOWN_PERKS: [&str; 1] = ["specialty_grenadepulldeath_upgrade"];

/// A mystery box, by its class.
fn is_box(class: &str) -> bool {
    class.starts_with("zbarrier_") && class.to_ascii_lowercase().ends_with("magicbox")
}

/// Whether `e` is there at all when `at` is played.
fn belongs(e: &Fields<'_>, at: Bo2ZombiesPlace) -> bool {
    let (class, name) = (get(e, "classname"), get(e, "targetname"));
    let start = format!("{}_{}", at.mode, at.place);
    let ours = |list: &str| {
        list.split([' ', ','])
            .any(|word| word == at.mode || word == start)
    };
    let sorted = get(e, "script_gameobjectname");
    if !sorted.is_empty() && sorted.starts_with('z') && !ours(sorted) {
        return false;
    }
    if get(e, "script_parameters") == "classic_only" && at.mode != "zclassic" {
        return false;
    }
    let noted = get(e, "script_noteworthy");
    if get(e, "zombie_weapon_upgrade") == CHOSEN {
        return false;
    }
    if !get(e, "zombie_weapon_upgrade").is_empty() && noted.starts_with('z') && !ours(noted) {
        return false;
    }
    let chest = name == "treasure_chest_use" || is_box(class);
    if chest && !at.chests.is_empty() && !at.chests.contains(&noted.trim_end_matches("_zbarrier")) {
        return false;
    }
    if name == "zombie_door"
        && at
            .shut
            .iter()
            .any(|shut| *shut == noted || *shut == get(e, "script_flag"))
    {
        return false;
    }
    // What is only seen may stay, however far.
    if let Some((middle, reach)) = at.within
        && class != "script_model"
        && class != "script_brushmodel"
        && class != "worldspawn"
    {
        let mut spot = get(e, "origin")
            .split(' ')
            .map(|n| n.parse().unwrap_or(0.0));
        let (x, y): (f32, f32) = (spot.next().unwrap_or(0.0), spot.next().unwrap_or(0.0));
        return (x - middle[0]).hypot(y - middle[1]) < reach;
    }
    true
}

/// Whether the wall gun of a chalk mark is for the players to choose.
const CHOSEN: &str = "dynamic";

/// The map's text with everything `at` calls for standing in it.
pub fn bo2_zombies_text(text: &str, at: Bo2ZombiesPlace) -> String {
    let own = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
    let mut arranged: Vec<Vec<(String, String)>> = text
        .split('}')
        .map(fields)
        .filter(|e| !e.is_empty())
        .map(|e| e.iter().map(own).collect())
        .collect();
    arrange(&mut arranged, at);
    let all: Vec<Fields<'_>> = arranged
        .iter()
        .map(|e| e.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect())
        .filter(|e| belongs(e, at))
        .collect();
    let mut named: HashMap<&str, Vec<&Fields<'_>>> = HashMap::new();
    for e in &all {
        named.entry(get(e, "targetname")).or_default().push(e);
    }
    // What a wall sells hangs there as a model.
    let hung: Vec<&str> = all
        .iter()
        .filter(|e| !get(e, "zombie_weapon_upgrade").is_empty())
        .map(|e| get(e, "target"))
        .filter(|name| !name.is_empty())
        .collect();
    // So does what is found lying about.
    let hung: Vec<&str> = hung.into_iter().chain(["tomahawk_pickup_pos"]).collect();
    // Parts to build things of lie at one of a few places: one model for all.
    let mut lain: Vec<&str> = Vec::new();
    // As they are counted when the match reads them.
    let windows: Vec<&str> = all
        .iter()
        .filter(|e| get(e, "targetname") == "exterior_goal")
        .map(|e| get(e, "target"))
        .collect();
    let perks = format!("{}_perks_{}", at.mode, at.place);
    let start = format!("{}_{}", at.mode, at.place);
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    // The mode brings its zombies along, by whom a map is known for one.
    if at.zone.is_some() {
        write(&mut out, &[("classname", "actor_zm_basic")]);
    }
    for e in &all {
        let (class, name) = (get(e, "classname"), get(e, "targetname"));
        let sorted = get(e, "script_string");
        if get(e, "script_noteworthy") == "initial_spawn" {
            if sorted.is_empty() && name != "initial_spawn_points"
                || !sorted.is_empty() && !sorted.split(' ').any(|s| s == start)
            {
                continue;
            }
            let mut spot = e.clone();
            for field in &mut spot {
                if field.0 == "targetname" {
                    field.1 = "initial_spawn_points";
                }
            }
            write(&mut out, &spot);
            continue;
        }
        // Origins has its Pack-a-Punch twice.
        if name == "pap_cs" {
            continue;
        }
        if name == "zm_perk_machine" {
            let known = !UNKNOWN_PERKS.contains(&get(e, "script_noteworthy"));
            if known && (sorted.is_empty() || sorted.split(' ').any(|s| s == perks)) {
                machine(
                    &mut out,
                    get(e, "script_noteworthy"),
                    get(e, "model"),
                    get(e, "origin"),
                    get(e, "angles"),
                );
            }
            continue;
        }
        if class == "script_struct" && hung.contains(&name) && !get(e, "model").is_empty() {
            let mut shown = e.clone();
            for field in &mut shown {
                if field.0 == "classname" {
                    field.1 = "script_model";
                }
            }
            write(&mut out, &shown);
            continue;
        }
        if class == "script_struct" && is_part(name) && !get(e, "model").is_empty() {
            write(&mut out, e);
            if !lain.contains(&name) {
                lain.push(name);
                let mut shown = e.clone();
                shown.retain(|(key, _)| *key != "classname");
                shown.push(("classname", "script_model"));
                write(&mut out, &shown);
            }
            continue;
        }
        if class == "script_struct"
            && QUEST_STANDS.iter().any(|start| name.starts_with(start))
            && !get(e, "model").is_empty()
        {
            let mut shown = e.clone();
            shown.retain(|(key, _)| *key != "classname");
            shown.push(("classname", "script_model"));
            if name == MACHINE {
                shown.push(("script_fxid", MACHINE_PLAYS));
            }
            write(&mut out, &shown);
            continue;
        }
        // The card for another map's table is somewhere on each.
        if name == "sq_common_key" {
            let has = |own: &str| all.iter().any(|e| get(e, "targetname") == own);
            for (i, (_, origin, angles)) in CARDS.iter().enumerate().filter(|(_, c)| has(c.0)) {
                write(
                    &mut out,
                    &[
                        ("classname", "script_model"),
                        ("targetname", "navcard"),
                        ("script_noteworthy", ["0", "1", "2"][i]),
                        ("model", "p6_zm_keycard"),
                        ("origin", origin),
                        ("angles", angles),
                    ],
                );
            }
        }
        if quest_shows(&mut out, e) {
            continue;
        }
        // What can be built on an open bench stands on each, out of sight.
        if name == "open_craftable_trigger"
            && let Some(top) = all
                .iter()
                .find(|t| get(t, "targetname") == get(e, "target"))
        {
            for (what, part, model, scenes, up) in BENCHED {
                if !all.iter().any(|e| get(e, "targetname") == part) {
                    continue;
                }
                let [x, y, z] = floats(get(top, "origin"));
                let turned = floats(get(top, "angles"))[1] - 90.0;
                let at = format!("{x} {y} {}", z + up);
                let angles = format!("0 {turned} 0");
                write(
                    &mut out,
                    &[
                        ("classname", "script_model"),
                        ("targetname", what),
                        ("model", model),
                        ("origin", &at),
                        ("angles", &angles),
                        ("script_fxid", scenes),
                    ],
                );
            }
        }
        if let Some(scenes) = crate::bo2_props::scenes(|key| get(e, key).to_owned())
            .filter(|_| class == "script_model")
        {
            let mut plays = e.clone();
            plays.retain(|(key, _)| *key != "script_fxid");
            plays.push(("script_fxid", &scenes));
            write(&mut out, &plays);
            continue;
        }
        // A box a ghost shocks is there twice, dark and lit.
        if get(e, "model") == "p6_zm_al_shock_box_off" {
            for (name, model, clip) in [
                (
                    name,
                    "p6_zm_al_shock_box_off",
                    "fxanim_zom_al_shock_box_off_anim",
                ),
                (
                    "afterlife_lit",
                    "p6_zm_al_shock_box_on",
                    "fxanim_zom_al_shock_box_on_anim",
                ),
            ] {
                let plays = format!("plays|{clip}||0");
                let mut shown = e.clone();
                shown.retain(|(key, _)| !matches!(*key, "script_fxid" | "targetname" | "model"));
                if name == "afterlife_lit" {
                    shown.retain(|(key, _)| *key != "script_noteworthy");
                }
                shown.extend([
                    ("targetname", name),
                    ("model", model),
                    ("script_fxid", plays.as_str()),
                ]);
                write(&mut out, &shown);
            }
            continue;
        }
        // A gate of the hedge maze, and what makes it solid.
        if name == "maze_blocker" {
            let solid = format!("{BO2_MOVING_SOLID}{}", get(e, "model"));
            for (class, name, model) in [
                ("script_model", "maze_gate", get(e, "model")),
                ("script_brushmodel", "maze_gate_solid", solid.as_str()),
            ] {
                let mut gate = e.clone();
                gate.retain(|(key, _)| {
                    !matches!(*key, "classname" | "targetname" | "model" | "target")
                });
                gate.extend([("classname", class), ("targetname", name), ("model", model)]);
                write(&mut out, &gate);
            }
            continue;
        }
        let before = out.len();
        write(&mut out, e);
        if name == "gondola_state_light" {
            let mut green = e.clone();
            green.retain(|(key, _)| !matches!(*key, "targetname" | "model"));
            green.extend([
                ("targetname", "gondola_state_green"),
                ("model", "p6_zm_al_gondola_frame_light_green"),
            ]);
            write(&mut out, &green);
        }
        if name == "fxanim_fan_wardens_office" {
            out.truncate(before);
            let mut fan = e.clone();
            fan.push(("script_fxid", FAN));
            write(&mut out, &fan);
        }
        // Green is the plain one.
        if let Some(place) = name.strip_prefix("trap_control_") {
            out.truncate(before);
            for (lit, model) in [("red", "_red"), ("green", "")] {
                let name = format!("trap_{lit}_{place}");
                let model = format!("p6_zm_al_wall_trap_control{model}");
                let mut lamp = e.clone();
                lamp.retain(|(key, _)| !matches!(*key, "targetname" | "model"));
                lamp.extend([("targetname", name.as_str()), ("model", model.as_str())]);
                write(&mut out, &lamp);
            }
        }
        // The game takes a model's own shape to be solid as it moves.
        if matches!(class, "script_model" | "script_vehicle") && MOVING.contains(&name) {
            let panels = if name == "the_bus" { BUS_PANELS } else { "" };
            let solid = format!("{BO2_MOVING_SOLID}{}{panels}", get(e, "model"));
            let mut twin = e.clone();
            twin.retain(|(key, _)| !matches!(*key, "classname" | "model"));
            twin.extend([
                ("classname", "script_brushmodel"),
                ("model", solid.as_str()),
            ]);
            write(&mut out, &twin);
        }
        match class {
            class if is_box(class) => {
                let spot = get(e, "script_noteworthy");
                for model in ["p6_anim_zm_magic_box", "p6_anim_zm_magic_box_fake"] {
                    let own = get(
                        e,
                        if model.ends_with("fake") {
                            "zbarrierboardmodel1"
                        } else {
                            "zbarrierboardmodel2"
                        },
                    );
                    let model = if own.is_empty() { model } else { own };
                    write(
                        &mut out,
                        &[
                            ("classname", "script_model"),
                            ("targetname", spot),
                            ("model", model),
                            ("origin", get(e, "origin")),
                            ("angles", get(e, "angles")),
                        ],
                    );
                }
            }
            class if class.starts_with("zbarrier_") => {
                let window = windows.iter().position(|w| *w == name);
                boards(&mut out, e, window);
            }
            _ => {}
        }
    }
    // What rides in Die Rise's lifts is as solid as they are.
    for (_, stands, yaw, aboard) in CABS.iter().filter(|_| at.place == "rooftop") {
        let Some((perk, model)) = aboard else {
            continue;
        };
        let [x, y, z] = in_cab(*stands, *yaw);
        write(
            &mut out,
            &[
                ("classname", "script_brushmodel"),
                ("targetname", &format!("made_{perk}")),
                ("model", &format!("{BO2_MOVING_BOX}{model}")),
                ("origin", &format!("{x} {y} {z}")),
                ("angles", &format!("0 {} 0", (yaw + 270.0) % 360.0)),
            ],
        );
    }
    // Nuketown's machines come down where a spot in the sky says.
    let landings: Vec<&Fields<'_>> = all
        .iter()
        .filter(|e| get(e, "script_noteworthy") == "zm_random_machine")
        .filter_map(|e| named.get(get(e, "target"))?.first().copied())
        .collect();
    const LANDING: [(&str, &str); 5] = [
        ("specialty_quickrevive", "zombie_vending_revive"),
        ("specialty_armorvest", "zombie_vending_jugg"),
        ("specialty_fastreload", "zombie_vending_sleight"),
        ("specialty_rof", "zombie_vending_doubletap2"),
        ("specialty_weapupgrade", "p6_anim_zm_buildable_pap"),
    ];
    for ((perk, model), spot) in LANDING.into_iter().zip(&landings) {
        machine(
            &mut out,
            perk,
            model,
            get(spot, "origin"),
            get(spot, "angles"),
        );
    }
    for spot in &landings {
        write(
            &mut out,
            &[
                ("classname", "script_struct"),
                ("targetname", "zombie_vending_landing"),
                ("origin", get(spot, "origin")),
                ("angles", get(spot, "angles")),
            ],
        );
    }
    out
}

/// A machine and what sells from it.
fn machine(out: &mut String, perk: &str, model: &str, origin: &str, angles: &str) {
    let pack = perk == "specialty_weapupgrade";
    let target = format!("made_{perk}");
    write(
        out,
        &[
            ("classname", "trigger_use"),
            (
                "targetname",
                if pack {
                    "zombie_vending_upgrade"
                } else {
                    "zombie_vending"
                },
            ),
            ("script_noteworthy", perk),
            ("target", &target),
            ("origin", origin),
        ],
    );
    write(
        out,
        &[
            ("classname", "script_model"),
            ("targetname", &target),
            (
                "script_fxid",
                if model == "p6_zm_tm_packapunch" {
                    crate::bo2_props::PACK
                } else {
                    ""
                },
            ),
            ("model", model),
            ("origin", origin),
            ("angles", angles),
        ],
    );
}

/// A window's boards, one by one.
fn boards(out: &mut String, e: &Fields<'_>, window: Option<usize>) {
    let many = get(e, "zbarriernumboards").parse().unwrap_or(0);
    for i in 1..=many {
        let number = format!("{i}");
        let hangs = window.map_or(String::new(), |window| {
            crate::bo2_props::board(
                window,
                i - 1,
                get(e, &format!("zbarrierboardanim{i}")),
                get(e, &format!("zbarriertearanim{i}")),
            )
        });
        write(
            out,
            &[
                ("classname", "script_model"),
                ("targetname", get(e, "targetname")),
                ("script_parameters", "board"),
                ("script_fxid", &hangs),
                ("script_noteworthy", &number),
                ("model", get(e, &format!("zbarrierboardmodel{i}"))),
                ("origin", get(e, "origin")),
                ("angles", get(e, "angles")),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUKED: Bo2ZombiesPlace = Bo2ZombiesPlace {
        mode: "zstandard",
        place: "nuked",
        zone: None,
        within: None,
        chests: &[],
        shut: &[],
        fence: None,
    };

    #[test]
    fn a_wall_gun_hangs_and_a_window_has_its_boards() {
        let text = "{\n\"targetname\" \"weapon_upgrade\"\n\"zombie_weapon_upgrade\" \"m14_zm\"\n\"target\" \"g\"\n}\n\
                    {\n\"classname\" \"script_struct\"\n\"targetname\" \"g\"\n\"model\" \"m14\"\n}\n\
                    {\n\"classname\" \"zbarrier_zmcore_BasicWoodBarrier\"\n\"targetname\" \"w\"\n\
                    \"zbarriernumboards\" \"2\"\n\"zbarrierboardmodel1\" \"b1\"\n\"zbarrierboardmodel2\" \"b2\"\n}\n";
        let out = bo2_zombies_text(text, NUKED);
        assert_eq!(out.matches("script_model").count(), 3);
        assert_eq!(out.matches("\"board\"").count(), 2);
    }

    #[test]
    fn machines_stand_only_where_the_place_has_them() {
        let one = |sorted: &str| {
            let text = format!(
                "{{\n\"targetname\" \"zm_perk_machine\"\n\"script_noteworthy\" \"specialty_rof\"\n\
                 \"model\" \"m\"\n\"origin\" \"1 2 3\"\n\"script_string\" \"{sorted}\"\n}}\n"
            );
            bo2_zombies_text(&text, NUKED).contains("\"zombie_vending\"")
        };
        assert!(one("zgrief_perks_town zstandard_perks_nuked"));
        assert!(!one("zstandard_perks_town"));
    }
}

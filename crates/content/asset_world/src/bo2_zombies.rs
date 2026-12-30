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
        _ => return None,
    })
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
    text.split('}')
        .map(fields)
        .filter(|e| {
            let (name, model) = (get(e, "targetname"), get(e, "model"));
            get(e, "classname") == "script_model"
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
const UNKNOWN_PERKS: [&str; 5] = [
    "specialty_scavenger",
    "specialty_finalstand",
    "specialty_nomotionsensor",
    "specialty_grenadepulldeath",
    "specialty_grenadepulldeath_upgrade",
];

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
    if !get(e, "zombie_weapon_upgrade").is_empty() && noted.starts_with('z') && !ours(noted) {
        return false;
    }
    let chest = name == "treasure_chest_use" || class.contains("MagicBox");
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

/// The map's text with everything `at` calls for standing in it.
pub fn bo2_zombies_text(text: &str, at: Bo2ZombiesPlace) -> String {
    let all: Vec<Fields<'_>> = text
        .split('}')
        .map(fields)
        .filter(|e| !e.is_empty() && belongs(e, at))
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
        write(&mut out, e);
        match class {
            class if class.contains("MagicBox") => {
                let spot = get(e, "script_noteworthy");
                for model in ["p6_anim_zm_magic_box", "p6_anim_zm_magic_box_fake"] {
                    let model = if get(e, "zbarrierboardmodel2").contains("p6_anim")
                        || model.ends_with("fake")
                    {
                        model
                    } else {
                        get(e, "zbarrierboardmodel2")
                    };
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
            class if class.starts_with("zbarrier_") => boards(&mut out, e),
            _ => {}
        }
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
            ("model", model),
            ("origin", origin),
            ("angles", angles),
        ],
    );
}

/// A window's boards, one by one.
fn boards(out: &mut String, e: &Fields<'_>) {
    let many = get(e, "zbarriernumboards").parse().unwrap_or(0);
    for i in 1..=many {
        let number = format!("{i}");
        write(
            out,
            &[
                ("classname", "script_model"),
                ("targetname", get(e, "targetname")),
                ("script_parameters", "board"),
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

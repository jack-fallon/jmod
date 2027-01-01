//! What Black Ops 2's Zombies characters, the bus and the announcer say. It
//! is in zones of its own, one for each map and language, and every take of
//! a line has a name of its own there; the game asks for a line, and any of
//! its takes will do.

use std::path::Path;

/// The zones of `path`'s English voices, `mode`'s too.
pub fn zones(
    path: &Path,
    mode: Option<&str>,
    report: &mut Vec<String>,
) -> Vec<fastfile_t6::ZoneLoad> {
    let (Some(stem), Some(dir)) = (
        path.file_stem().and_then(|s| s.to_str()),
        path.parent().and_then(Path::parent),
    ) else {
        return Vec::new();
    };
    let mut loads = Vec::new();
    for zone in std::iter::once(stem).chain(mode) {
        let name = format!("en_{zone}.ff");
        let Ok(image) = asset_transport::open_t6_zone(dir.join("english").join(&name)) else {
            continue;
        };
        let Ok(schema) = super::schema() else { break };
        let (load, walked) = fastfile_t6::load_zone(schema, &image.bytes, |_, _| true);
        report.push(format!(
            "T6 voices {name}: {} assets, {walked:?}",
            load.assets.len()
        ));
        loads.push(load);
    }
    loads
}

/// Heard by name.
const ALONE: [&str; 15] = [
    "vox_maxi_turbine",
    "vox_maxi_avogadro_",
    "vox_maxi_power_",
    "vox_maxi_sidequest_",
    "vox_zmba_sidequest_",
    "vox_maxi_robot_",
    "vox_sam_",
    "vox_zmba_event_",
    "vox_zmba_powerup_",
    "vox_zmba_sam_",
    "vox_brutus_",
    "vox_guar_tour_",
    "vox_bus_",
    "vox_maxi_generator_",
    "vox_maxi_drone_",
];

/// A line the game asks for, and what the maps have for it, the best first.
const LINES: [(&str, &[&str]); 70] = [
    ("powerup_zombie_blood", &[]),
    ("perk_one_inch", &[]),
    ("kill_one_inch", &[]),
    ("get_beacon", &[]),
    ("use_beacon", &[]),
    ("pickup_shovel", &[]),
    ("dig_staff_part", &[]),
    ("dig_gun", &[]),
    ("dig_cash", &[]),
    ("dig_powerup", &[]),
    ("dig_grenade", &[]),
    ("dig_zombie", &[]),
    ("place_gramophone", &[]),
    ("pickup_gramophone", &[]),
    ("enter_robot", &[]),
    ("exit_robot", &[]),
    ("air_chute_landing", &[]),
    ("robot_crush_player", &[]),
    ("robot_crush_zombie", &[]),
    ("robot_crush_mech", &[]),
    ("see_robots", &[]),
    ("warn_robot_foot", &[]),
    ("shoot_robot", &[]),
    ("ammo_low", &[]),
    ("ammo_out", &[]),
    ("box_move", &[]),
    ("crawler_kill", &[]),
    ("kill_close", &[]),
    ("kill_headshot", &[]),
    ("kill_hellhound", &["kill_streak"]),
    ("kill_insta", &[]),
    ("kill_ray", &[]),
    ("kill_streak", &[]),
    ("level_start", &["game_start"]),
    ("nomoney", &["nomoney_generic"]),
    ("oh_shit", &[]),
    (
        "perk_arsenal",
        &["perk_mule", "perk_mulekick", "perk_generic"],
    ),
    ("perk_cherry", &["perk_generic"]),
    ("perk_chugabud", &["perk_who", "perk_generic"]),
    ("perk_deadshot", &["perk_generic"]),
    ("perk_doubletap", &["perk_generic"]),
    ("perk_jugga", &["perk_generic"]),
    ("perk_phd", &["perk_generic"]),
    ("perk_revive", &["perk_generic"]),
    ("perk_speed", &["perk_generic"]),
    ("perk_stamine", &["perk_generic"]),
    ("perk_tombstone", &["perk_generic"]),
    ("perk_vulture", &["perk_generic"]),
    ("power_on", &[]),
    ("powerup_ammo", &[]),
    ("powerup_carp", &[]),
    ("powerup_double", &[]),
    ("powerup_firesale", &[]),
    ("powerup_insta", &[]),
    ("powerup_nuke", &[]),
    ("rebuild_boards", &[]),
    ("revive_up", &["heal_revived"]),
    ("spawn_dog", &["spawn_hellhound"]),
    ("wpck_bowie", &["wpck_knife", "wpck"]),
    ("wpck_crappy", &["wpck_pistol", "wpck"]),
    ("wpck_dual", &["wpck_duel", "wpck_duel57", "wpck"]),
    ("wpck_favorite", &["wpck"]),
    ("wpck_launcher", &["wpck_rpg", "wpck_explo", "wpck"]),
    ("wpck_mg", &["wpck"]),
    ("wpck_raygun", &["wpck_ray", "wpck"]),
    ("wpck_shotgun", &["wpck_shot", "wpck"]),
    ("wpck_smg", &["wpck"]),
    ("wpck_sniper", &["wpck_snipe", "wpck"]),
    ("wpck_upgrade", &["wpck_pap", "pap_arm"]),
    ("wpck_upgrade_wait", &["pap_wait", "pap_wait2"]),
];

/// Guns some of the casts have a line for, and the kind they are otherwise.
const GUNS: [(&str, &str, &str); 56] = [
    ("870mcs", "", "wpck_shotgun"),
    ("ak47", "", "wpck_mg"),
    ("ak74u", "", "wpck_smg"),
    ("an94", "", "wpck_mg"),
    ("ballista", "", "wpck_sniper"),
    ("barretm82", "m82a1", "wpck_sniper"),
    ("beacon", "", "wpck_launcher"),
    ("beretta93r", "", "wpck_crappy"),
    ("blundergat", "", "wpck_shotgun"),
    ("c96", "", "wpck_crappy"),
    ("cymbal", "monkey", "wpck_mg"),
    ("dsr50", "", "wpck_sniper"),
    ("emp", "", "wpck_mg"),
    ("evoskorpion", "", "wpck_smg"),
    ("fiveseven", "", "wpck_crappy"),
    ("fivesevendw", "duel57", "wpck_dual"),
    ("fnfal", "fal", "wpck_mg"),
    ("galil", "", "wpck_mg"),
    ("hamr", "", "wpck_mg"),
    ("hk416", "", "wpck_mg"),
    ("jetgun", "", "wpck_raygun"),
    ("judge", "", "wpck_crappy"),
    ("kard", "kap", "wpck_crappy"),
    ("knife", "", "wpck_mg"),
    ("ksg", "", "wpck_shotgun"),
    ("lsat", "", "wpck_mg"),
    ("m14", "", "wpck_crappy"),
    ("m16", "", "wpck_mg"),
    ("m1911", "", "wpck_crappy"),
    ("m32", "", "wpck_launcher"),
    ("mg08", "", "wpck_mg"),
    ("minigun", "", "wpck_mg"),
    ("mp40", "", "wpck_smg"),
    ("mp44", "", "wpck_mg"),
    ("mp5k", "", "wpck_smg"),
    ("pdw57", "", "wpck_smg"),
    ("python", "", "wpck_crappy"),
    ("qcw05", "chicom", "wpck_smg"),
    ("ray", "", "wpck_raygun"),
    ("raygun", "raymk2", "wpck_raygun"),
    ("rnma", "six_shooter", "wpck_crappy"),
    ("rottweil72", "", "wpck_shotgun"),
    ("rpd", "", "wpck_mg"),
    ("saiga12", "", "wpck_shotgun"),
    ("saritch", "smr", "wpck_mg"),
    ("scar", "", "wpck_mg"),
    ("slipgun", "", "wpck_raygun"),
    ("slowgun", "paralyzer", "wpck_raygun"),
    ("srm1216", "m1216", "wpck_shotgun"),
    ("svu", "", "wpck_sniper"),
    ("tar21", "mtar", "wpck_mg"),
    ("thompson", "", "wpck_smg"),
    ("type95", "type25", "wpck_mg"),
    ("usrpg", "rpg", "wpck_launcher"),
    ("uzi", "", "wpck_smg"),
    ("xm8", "m8a1", "wpck_mg"),
];

/// The takes of `line` among `names`: as it is, and numbered.
fn takes(names: &[String], line: &str) -> Vec<String> {
    let all = names.iter().filter(|name| {
        name.strip_prefix(line).is_some_and(|rest| {
            rest.split('_').enumerate().all(|(i, part)| {
                (i == 0) == part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
            })
        })
    });
    all.cloned().collect()
}

/// Of all the `names` there are, those to load, and the lines they make.
pub fn lines(names: &[String]) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let mut made: Vec<(String, Vec<String>)> = Vec::new();
    for who in 0..4 {
        let own = |line: &str| takes(names, &format!("vox_plr_{who}_{line}"));
        let first = |said: &str, others: &[&str]| {
            std::iter::once(&said)
                .chain(others)
                .map(|line| own(line))
                .find(|takes| !takes.is_empty())
                .unwrap_or_default()
        };
        let line = |said: &str| {
            let (_, others) = LINES.iter().find(|l| l.0 == said)?;
            Some(first(said, others))
        };
        for (said, _) in LINES {
            made.push((
                format!("vox_plr_{who}_{said}"),
                line(said).unwrap_or_default(),
            ));
        }
        for (gun, named, kind) in GUNS {
            let named = if named.is_empty() { gun } else { named };
            let mut all = own(&format!("wpck_{named}"));
            if all.is_empty() {
                all = line(kind).unwrap_or_default();
            }
            made.push((format!("vox_plr_{who}_wpck_{gun}"), all));
        }
    }
    // Of the others' too any take will do.
    for name in names
        .iter()
        .filter(|name| ALONE.iter().any(|start| name.starts_with(start)))
    {
        let said = name.trim_end_matches(|c: char| c == '_' || c.is_ascii_digit());
        match made.iter_mut().find(|m| m.0 == said) {
            Some((_, takes)) => takes.push(name.clone()),
            None => made.push((said.to_owned(), vec![name.clone()])),
        }
    }
    // A single take may have the very name that is asked for.
    made.retain(|(said, takes)| !takes.is_empty() && !takes.contains(said));
    let mut wanted: Vec<String> = made.iter().flat_map(|(_, takes)| takes.clone()).collect();
    wanted.extend(
        names
            .iter()
            .filter(|name| ALONE.iter().any(|start| name.starts_with(start)))
            .cloned(),
    );
    wanted.sort();
    wanted.dedup();
    (wanted, made)
}

#[test]
fn a_line_has_its_takes_and_no_others() {
    let names = [
        "vox_plr_0_kill_ray_0",
        "vox_plr_0_kill_ray_1_2",
        "vox_plr_0_kill_raymk2_0",
        "vox_plr_0_wpck_0",
        "vox_plr_0_wpck_knife_0",
        "vox_zmba_grief_win_0",
    ]
    .map(str::to_owned);
    let (wanted, made) = lines(&names);
    let of = |said: &str| {
        let line = made.iter().find(|l| l.0 == format!("vox_plr_0_{said}"));
        line.map_or(0, |l| l.1.len())
    };
    assert_eq!(
        (of("kill_ray"), of("wpck_hamr"), of("wpck_knife")),
        (2, 1, 1)
    );
    assert!(
        !wanted
            .iter()
            .any(|name| name.contains("grief") || name.contains("mk2"))
    );
}

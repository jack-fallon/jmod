const STAND_INS: &[(&str, &str)] = &[
    ("an94", "ak47_mp"),
    ("hk416", "m4_mp"),
    ("scar", "scar_mp"),
    ("sig556", "m16_mp"),
    ("saritch", "fal_mp"),
    ("sa58", "fal_mp"),
    ("type95", "famas_mp"),
    ("tar21", "tavor_mp"),
    ("xm8", "fn2000_mp"),
    ("mp7", "mp5k_mp"),
    ("vector", "kriss_mp"),
    ("qcw05", "uzi_mp"),
    ("pdw57", "p90_mp"),
    ("evoskorpion", "tmp_mp"),
    ("insas", "ump45_mp"),
    ("qbb95", "rpd_mp"),
    ("lsat", "mg4_mp"),
    ("mk48", "m240_mp"),
    ("hamr", "sa80_mp"),
    ("as50", "barrett_mp"),
    ("dsr50", "cheytac_mp"),
    ("svu", "m21_mp"),
    ("ballista", "cheytac_mp"),
    ("fnp45", "usp_mp"),
    ("fiveseven", "beretta_mp"),
    ("kard", "deserteagle_mp"),
    ("judge", "coltanaconda_mp"),
    ("beretta93r", "beretta393_mp"),
    ("saiga12", "aa12_mp"),
    ("870mcs", "spas12_mp"),
    ("srm1216", "striker_mp"),
    ("ksg", "m1014_mp"),
    ("smaw", "at4_mp"),
    ("usrpg", "rpg_mp"),
    ("fhj18", "stinger_mp"),
    ("riotshield", "riotshield_mp"),
    ("crossbow", "m79_mp"),
    ("knife_ballistic", "throwingknife_mp"),
    ("frag_grenade", "frag_grenade_mp"),
    ("sticky_grenade", "semtex_mp"),
    ("hatchet", "throwingknife_mp"),
    ("satchel_charge", "c4_mp"),
    ("claymore", "claymore_mp"),
    ("bouncingbetty", "claymore_mp"),
    ("flash_grenade", "flash_grenade_mp"),
    ("concussion_grenade", "concussion_grenade_mp"),
    ("willy_pete", "smoke_grenade_mp"),
    ("emp_grenade", "concussion_grenade_mp"),
    ("proximity_grenade", "concussion_grenade_mp"),
    ("sensor_grenade", "smoke_grenade_mp"),
    ("trophy_system", "claymore_mp"),
    ("tactical_insertion", "flare_mp"),
];

const TACTICAL_EQUIPMENT: &[&str] = &["tactical_insertion"];

pub fn is_tactical_equipment(name: &str) -> bool {
    TACTICAL_EQUIPMENT.contains(&base_name(name))
}

const SHEDS_STAND_IN_TRAIL: &[&str] = &["bouncingbetty", "trophy_system"];

pub fn sheds_stand_in_trail(name: &str) -> bool {
    SHEDS_STAND_IN_TRAIL.contains(&base_name(name))
}

const STAYS_PLANTED: &[&str] = &["sensor_grenade"];

pub fn stays_planted(name: &str) -> bool {
    STAYS_PLANTED.contains(&base_name(name))
}

const PLANTED_MODELS: &[(&str, &str)] = &[("tactical_insertion", "t6_wpn_tac_insert_world")];

pub fn planted_model(name: &str) -> Option<&'static str> {
    let base = base_name(name);
    PLANTED_MODELS
        .iter()
        .find(|(t6, _)| *t6 == base)
        .map(|(_, model)| *model)
}

pub const T6_EFFECTS: &[&str] = &[
    "misc/fx_equip_tac_insert_light_grn",
    "misc/fx_equip_tac_insert_light_red",
    "misc/fx_equip_tac_insert_exp",
    "weapon/bouncing_betty/fx_betty_explosion",
    "weapon/bouncing_betty/fx_betty_destroyed",
    "weapon/bouncing_betty/fx_betty_launch_dust",
    "weapon/bouncing_betty/fx_betty_light_green",
    "weapon/bouncing_betty/fx_betty_light_red",
    "weapon/trophy_system/fx_trophy_flash_lng",
    "weapon/trophy_system/fx_trophy_radius_detonation",
    "weapon/trophy_system/fx_trophy_light_friendly",
    "weapon/trophy_system/fx_trophy_light_enemy",
    "weapon/trophy_system/fx_trophy_deploy_impact",
    "weapon/grenade/fx_prox_grenade_scan_grn",
    "weapon/grenade/fx_prox_grenade_scan_red",
    "weapon/grenade/fx_prox_grenade_wrn_grn",
    "weapon/grenade/fx_prox_grenade_wrn_red",
    "weapon/grenade/fx_prox_grenade_impact_player_spwner",
    "weapon/grenade/fx_spark_disabled_weapon",
    "weapon/c4/fx_c4_light_green",
    "weapon/c4/fx_c4_light_red",
    "weapon/emp/fx_emp_explosion_equip",
    "explosions/fx_exp_equipment",
    "explosions/fx_exp_equipment_lg",
    "explosions/fx_flashbang",
    "weapon/grenade/fx_prox_grenade_exp",
    "weapon/satchel/fx_explosion_satchel_generic",
    "weapon/sensor_grenade/fx_sensor_exp_scan_friendly",
    "weapon/sensor_grenade/fx_sensor_exp_scan_enemy",
];

pub const T6_EQUIPMENT_SOUNDS: &[&str] = &[
    "wpn_claymore_alert",
    "fly_betty_jump",
    "fly_betty_explo",
    "dst_equipment_destroy",
    "dst_disable_spark",
    "dst_tac_insert_break",
    "wpn_taser_mine_zap",
    "wpn_taser_mine_tacmask",
    "wpn_trophy_alert",
    "wpn_trophy_spin",
    "fly_sensor_nade_lp",
];

pub const MELEE_WEAPON: &str = "knife_mp";

pub fn base_name(name: &str) -> &str {
    let mut base = name.strip_suffix("_mp").unwrap_or(name);
    for prefix in ["sf_", "dualoptic_", "gl_"] {
        if let Some(rest) = base.strip_prefix(prefix) {
            base = rest;
        }
    }
    for suffix in ["_dw", "_lh"] {
        if let Some(rest) = base.strip_suffix(suffix) {
            base = rest;
        }
    }
    base
}

/// The right half (`fiveseven_dw_mp`) a dual-wield left half
/// (`fiveseven_lh_mp`) belongs to; `None` for any other weapon.
pub fn right_half_of(left: &str) -> Option<String> {
    let left = left.to_ascii_lowercase();
    if left.ends_with("_zm") && let Some((stem, rest)) = left.split_once("lh_").filter(|(stem, _)| !stem.ends_with('_')) {
        // The Mustang's right half goes by the plain gun's name.
        let two = if stem == "m1911" { "" } else { "dw" };
        return Some(format!("{stem}{two}_{rest}"));
    }
    let (stem, mode) = ["_mp", "_zm", ""]
        .iter()
        .find_map(|mode| Some((left.strip_suffix(mode)?, *mode)))?;
    Some(format!("{}_dw{mode}", stem.strip_suffix("_lh")?))
}

#[test]
fn left_halves_name_their_right() {
    assert_eq!(right_half_of("fiveseven_lh_mp").as_deref(), Some("fiveseven_dw_mp"));
    assert_eq!(right_half_of("kard_lh").as_deref(), Some("kard_dw"));
    assert_eq!(right_half_of("fiveseven_dw_mp"), None);
}

/// BO2's zombies-only guns (walked from the zombies zones) and the MW2 gun
/// each stands in on, by full name: the plain zombies copies of
/// multiplayer guns (`an94_zm`) and the Pack-a-Punched ones, whose camo
/// BO2 sets from script, have none and so are not taken.
const ZM_STAND_INS: &[(&str, &str)] = &[
    ("ak47_zm", "ak47_mp"),
    ("ak74u_zm", "mp5k_mp"),
    ("barretm82_zm", "barrett_mp"),
    ("blundergat_zm", "model1887_mp"),
    ("blundersplat_zm", "model1887_mp"),
    ("c96_zm", "beretta393_mp"),
    ("fnfal_zm", "fal_mp"),
    ("galil_zm", "ak47_mp"),
    // Jet Gun: left out; the match refuses its weapon id (to look into).
    ("m14_zm", "fal_mp"),
    ("m16_zm", "m16_mp"),
    ("m1911_zm", "usp_mp"),
    ("m32_zm", "m79_mp"),
    ("mg08_zm", "m240_mp"),
    ("mp40_zm", "ump45_mp"),
    ("mp44_zm", "ak47_mp"),
    ("mp5k_zm", "mp5k_mp"),
    ("python_zm", "coltanaconda_mp"),
    ("ray_gun_zm", "usp_mp"),
    // Ray Gun Mark II: left out; its model is only referenced from the
    // zombies zones here, so it would wear the Vector stand-in.
    ("rnma_zm", "coltanaconda_mp"),
    ("rottweil72_zm", "ranger_mp"),
    ("rpd_zm", "rpd_mp"),
    ("slipgun_zm", "m79_mp"),
    ("slowgun_zm", "kriss_mp"),
    ("thompson_zm", "ump45_mp"),
    ("uzi_zm", "uzi_mp"),
    ("staff_fire_zm", "m79_mp"),
    ("staff_air_zm", "m79_mp"),
    ("staff_lightning_zm", "m79_mp"),
    ("staff_water_zm", "m79_mp"),
    ("riotshield_zm", "riotshield_mp"),
    ("alcatraz_shield_zm", "riotshield_mp"),
    ("tomb_shield_zm", "riotshield_mp"),
];

/// The lightning a player out of their body on Mob of the Dead fires.
pub(crate) const GHOST_WEAPON: &str = "lightning_hands_zm";

/// What a Zombies match has besides: what is drunk, cracked, worn or
/// thrown there.
const ZM_MATCH_STAND_INS: &[(&str, &str)] = &[
    ("bowie_knife_zm", "throwingknife_mp"),
    ("tazer_knuckles_zm", "throwingknife_mp"),
    ("knife_ballistic_bowie_zm", "throwingknife_mp"),
    ("knife_ballistic_no_melee_zm", "throwingknife_mp"),
    ("raygun_mark2_zm", "usp_mp"),
    ("jetgun_zm", "m79_mp"),
    ("cymbal_monkey_zm", "semtex_mp"),
    ("beacon_zm", "semtex_mp"),
    ("emp_grenade_zm", "semtex_mp"),
    ("lightning_hands_zm", "usp_mp"),
    ("bouncing_tomahawk_zm", "throwingknife_mp"),
    ("upgraded_tomahawk_zm", "throwingknife_mp"),
    ("minigun_alcatraz_zm", "m240_mp"),
    ("ak74u_extclip_zm", "mp5k_mp"),
    ("beretta93r_extclip_zm", "beretta393_mp"),
    ("mp40_stalker_zm", "ump45_mp"),
    ("scar_zm", "scar_mp"),
    ("evoskorpion_zm", "tmp_mp"),
    ("ballista_zm", "cheytac_mp"),
    ("ksg_zm", "m1014_mp"),
];

thread_local! {
    static ALL_ZOMBIES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `walk` taking every Zombies gun it meets, not only those that
/// multiplayer has no other of.
pub fn taking_all_zombies<T>(all: bool, walk: impl FnOnce() -> T) -> T {
    let before = ALL_ZOMBIES.replace(all);
    let out = walk();
    ALL_ZOMBIES.set(before);
    out
}

/// Whether the zone being read gives up the weapon `name`.
pub fn is_taken(name: &str) -> bool {
    let zombies = name.ends_with("_zm") || name.starts_with("zombie_");
    stand_in_for(name).is_some()
        && (!zombies || ALL_ZOMBIES.get() || ZM_STAND_INS.iter().any(|(t6, _)| *t6 == name))
}

#[test]
fn zombies_guns_are_taken_when_asked() {
    assert!(is_taken("ray_gun_zm") && !is_taken("an94_zm") && !is_taken("zombie_perk_bottle_jugg"));
    taking_all_zombies(true, || {
        for name in ["an94_zm", "an94_upgraded_zm", "zombie_perk_bottle_jugg", "fivesevenlh_upgraded_zm", "m1911lh_upgraded_zm"] {
            assert!(is_taken(name), "{name}");
        }
        assert!(!is_taken("death_throe_zm"));
    });
    assert!(!is_taken("an94_upgraded_zm"));
    assert_eq!(right_half_of("m1911lh_upgraded_zm").as_deref(), Some("m1911_upgraded_zm"));
    assert_eq!(right_half_of("fivesevenlh_zm").as_deref(), Some("fivesevendw_zm"));
}

pub fn stand_in_for(name: &str) -> Option<&'static str> {
    if name.starts_with("zombie_perk_bottle") || name.ends_with("_flourish") || name == "zombie_knuckle_crack" {
        return Some("usp_mp");
    }
    if name.ends_with("_zm") {
        let plain = name.replace("_upgraded_zm", "_zm").replace("_gl_zm", "_zm");
        let plain = plain.replace("dw_zm", "_zm").replace("lh_zm", "_zm");
        let own = ZM_STAND_INS.iter().chain(ZM_MATCH_STAND_INS).find(|(t6, _)| *t6 == plain);
        let base = plain.trim_end_matches("_zm");
        return own
            .or_else(|| STAND_INS.iter().find(|(t6, _)| *t6 == base))
            .map(|(_, iw4)| *iw4);
    }
    let base = base_name(name);
    STAND_INS
        .iter()
        .find(|(t6, _)| *t6 == base)
        .map(|(_, iw4)| *iw4)
}

pub fn capture_t6_string_table(
    load: &fastfile_t6::ZoneLoad,
    asset: &fastfile_t6::LoadedAsset,
) -> Option<crate::CapturedStringTable> {
    if asset.ty != fastfile_t6::AssetType::StringTable {
        return None;
    }
    let h = &asset.header;
    let word = |at: usize| Some(u32::from_le_bytes(h.get(at..at + 4)?.try_into().ok()?));
    let ptr = |raw: u32| {
        (raw != 0 && raw < 0xFFFF_FFFE).then(|| fastfile_t6::Ptr {
            block: ((raw - 1) >> 29) as u8,
            offset: (raw - 1) & 0x1FFF_FFFF,
        })
    };
    let text = |p: Option<fastfile_t6::Ptr>| {
        p.and_then(|p| load.blocks.cstr(p).ok())
            .map(|b| String::from_utf8_lossy(b).into_owned())
    };
    let name = text(ptr(word(0)?))?;
    let columns = usize::try_from(word(4)? as i32).ok()?;
    let rows = usize::try_from(word(8)? as i32).ok()?;
    let values = ptr(word(12)?);
    let mut cells = Vec::with_capacity(rows * columns);
    for i in 0..rows * columns {
        let cell = values.map(|v| v.at(8 * i as u32));
        let string = cell
            .and_then(|c| load.blocks.ptr_at(c).ok().flatten())
            .and_then(|p| load.blocks.cstr(p).ok())
            .map_or_else(String::new, |b| String::from_utf8_lossy(b).into_owned());
        cells.push(string);
    }
    Some(crate::CapturedStringTable {
        name,
        columns,
        rows,
        cells,
    })
}

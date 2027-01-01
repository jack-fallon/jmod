//! The campaign, zombies and Spec Ops levels of every supported game, by the
//! names players know them by. Sandbox loads them as worlds to walk around
//! in: their level scripts never run.

use crate::discover::{GamesRoot, find_zone_file_version, game_files, split_zone_key, zone_version};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelKind {
    Campaign,
    Zombies,
    SpecOps,
}

use LevelKind::{Campaign, SpecOps, Zombies};

/// Game prefix, zone, kind and title, in the order they are listed.
// WaW's Black Cats (`pby_fly`) is left out: it is open sea under a plane that
// only its script builds, with no floor to stand on.
const LEVELS: &[(&str, &str, LevelKind, &str)] = &[
    ("iw3", "killhouse", Campaign, "F.N.G."),
    ("iw3", "cargoship", Campaign, "CREW EXPENDABLE"),
    ("iw3", "coup", Campaign, "THE COUP"),
    ("iw3", "blackout", Campaign, "BLACKOUT"),
    ("iw3", "armada", Campaign, "CHARLIE DON'T SURF"),
    ("iw3", "bog_a", Campaign, "THE BOG"),
    ("iw3", "hunted", Campaign, "HUNTED"),
    ("iw3", "ac130", Campaign, "DEATH FROM ABOVE"),
    ("iw3", "bog_b", Campaign, "WAR PIG"),
    ("iw3", "airlift", Campaign, "SHOCK AND AWE"),
    ("iw3", "aftermath", Campaign, "AFTERMATH"),
    ("iw3", "village_assault", Campaign, "SAFEHOUSE"),
    ("iw3", "scoutsniper", Campaign, "ALL GHILLIED UP"),
    ("iw3", "sniperescape", Campaign, "ONE SHOT, ONE KILL"),
    ("iw3", "village_defend", Campaign, "HEAT"),
    ("iw3", "ambush", Campaign, "THE SINS OF THE FATHER"),
    ("iw3", "icbm", Campaign, "ULTIMATUM"),
    ("iw3", "launchfacility_a", Campaign, "ALL IN"),
    ("iw3", "launchfacility_b", Campaign, "NO FIGHTING IN THE WAR ROOM"),
    ("iw3", "jeepride", Campaign, "GAME OVER"),
    ("iw3", "airplane", Campaign, "MILE HIGH CLUB"),
    ("t4", "mak", Campaign, "SEMPER FI"),
    ("t4", "pel1", Campaign, "LITTLE RESISTANCE"),
    ("t4", "pel2", Campaign, "HARD LANDING"),
    ("t4", "sniper", Campaign, "VENDETTA"),
    ("t4", "see1", Campaign, "THEIR LAND, THEIR BLOOD"),
    ("t4", "pel1a", Campaign, "BURN 'EM OUT"),
    ("t4", "pel1b", Campaign, "RELENTLESS"),
    ("t4", "see2", Campaign, "BLOOD AND IRON"),
    ("t4", "ber1", Campaign, "RING OF STEEL"),
    ("t4", "ber2", Campaign, "EVICTION"),
    ("t4", "oki2", Campaign, "BLOWTORCH & CORKSCREW"),
    ("t4", "oki3", Campaign, "BREAKING POINT"),
    ("t4", "ber3", Campaign, "HEART OF THE REICH"),
    ("t4", "ber3b", Campaign, "DOWNFALL"),
    ("iw4", "trainer", Campaign, "S.S.D.D."),
    ("iw4", "roadkill", Campaign, "TEAM PLAYER"),
    ("iw4", "cliffhanger", Campaign, "CLIFFHANGER"),
    ("iw4", "airport", Campaign, "NO RUSSIAN"),
    ("iw4", "favela", Campaign, "TAKEDOWN"),
    ("iw4", "invasion", Campaign, "WOLVERINES!"),
    ("iw4", "favela_escape", Campaign, "THE HORNET'S NEST"),
    ("iw4", "arcadia", Campaign, "EXODUS"),
    ("iw4", "oilrig", Campaign, "THE ONLY EASY DAY"),
    ("iw4", "gulag", Campaign, "THE GULAG"),
    ("iw4", "dcburning", Campaign, "OF THEIR OWN ACCORD"),
    ("iw4", "contingency", Campaign, "CONTINGENCY"),
    ("iw4", "dcemp", Campaign, "SECOND SUN"),
    ("iw4", "dc_whitehouse", Campaign, "WHISKEY HOTEL"),
    ("iw4", "estate", Campaign, "LOOSE ENDS"),
    ("iw4", "boneyard", Campaign, "ENEMY OF MY ENEMY"),
    ("iw4", "af_caves", Campaign, "JUST LIKE OLD TIMES"),
    ("iw4", "af_chase", Campaign, "ENDGAME"),
    ("iw4", "ending", Campaign, "MUSEUM"),
    ("iw4", "so_ghillies", SpecOps, "CHERNOBYL"),
    ("iw4", "so_bridge", SpecOps, "BRIDGE"),
    ("iw4", "co_hunted", SpecOps, "HUNTED"),
    ("t5", "vorkuta", Campaign, "VORKUTA"),
    ("t5", "cuba", Campaign, "OPERATION 40"),
    ("t5", "pentagon", Campaign, "U.S.D.D."),
    ("t5", "flashpoint", Campaign, "EXECUTIVE ORDER"),
    ("t5", "khe_sanh", Campaign, "S.O.G."),
    ("t5", "hue_city", Campaign, "THE DEFECTOR"),
    ("t5", "kowloon", Campaign, "NUMBERS"),
    ("t5", "fullahead", Campaign, "PROJECT NOVA"),
    ("t5", "creek_1", Campaign, "VICTOR CHARLIE"),
    ("t5", "river", Campaign, "CRASH SITE"),
    ("t5", "wmd_sr71", Campaign, "WMD: BLACKBIRD"),
    ("t5", "wmd", Campaign, "WMD"),
    ("t5", "pow", Campaign, "PAYBACK"),
    ("t5", "rebirth", Campaign, "REBIRTH"),
    ("t5", "int_escape", Campaign, "REVELATIONS"),
    ("t5", "underwaterbase", Campaign, "REDEMPTION"),
    ("iw5", "intro", Campaign, "PERSONA NON GRATA"),
    ("iw5", "ny_manhattan", Campaign, "BLACK TUESDAY"),
    ("iw5", "ny_harbor", Campaign, "HUNTER KILLER"),
    ("iw5", "hijack", Campaign, "TURBULENCE"),
    ("iw5", "warlord", Campaign, "BACK ON THE GRID"),
    ("iw5", "london", Campaign, "MIND THE GAP"),
    ("iw5", "innocent", Campaign, "DAVIS FAMILY VACATION"),
    ("iw5", "hamburg", Campaign, "GOALPOST"),
    ("iw5", "payback", Campaign, "RETURN TO SENDER"),
    ("iw5", "paris_a", Campaign, "BAG AND DRAG"),
    ("iw5", "paris_b", Campaign, "BAG AND DRAG: CATACOMBS"),
    ("iw5", "paris_ac130", Campaign, "IRON LADY"),
    ("iw5", "prague", Campaign, "EYE OF THE STORM"),
    ("iw5", "prague_escape", Campaign, "BLOOD BROTHERS"),
    ("iw5", "castle", Campaign, "STRONGHOLD"),
    ("iw5", "berlin", Campaign, "SCORCHED EARTH"),
    ("iw5", "rescue_2", Campaign, "DOWN THE RABBIT HOLE"),
    ("iw5", "dubai", Campaign, "DUST TO DUST"),
    ("iw5", "so_deltacamp", SpecOps, "DELTA CAMP"),
    ("iw5", "dam_specops", SpecOps, "DAM"),
    ("iw5", "dubai_specops", SpecOps, "DUBAI"),
    ("t4", "nazi_zombie_prototype", Zombies, "NACHT DER UNTOTEN"),
    ("t4", "nazi_zombie_asylum", Zombies, "VERRUCKT"),
    ("t4", "nazi_zombie_sumpf", Zombies, "SHI NO NUMA"),
    ("t4", "nazi_zombie_factory", Zombies, "DER RIESE"),
    ("t5", "zombie_theater", Zombies, "KINO DER TOTEN"),
    ("t5", "zombie_pentagon", Zombies, "FIVE"),
    ("t5", "zombietron", Zombies, "DEAD OPS ARCADE"),
    ("t5", "zombie_cosmodrome", Zombies, "ASCENSION"),
    ("t5", "zombie_coast", Zombies, "CALL OF THE DEAD"),
    ("t5", "zombie_temple", Zombies, "SHANGRI-LA"),
    ("t5", "zombie_moon", Zombies, "MOON"),
    ("t5", "zombie_cod5_prototype", Zombies, "NACHT DER UNTOTEN"),
    ("t5", "zombie_cod5_asylum", Zombies, "VERRUCKT"),
    ("t5", "zombie_cod5_sumpf", Zombies, "SHI NO NUMA"),
    ("t5", "zombie_cod5_factory", Zombies, "DER RIESE"),
    ("t6", "angola", Campaign, "PYRRHIC VICTORY"),
    ("t6", "angola_2", Campaign, "PYRRHIC VICTORY: PART 2"),
    ("t6", "monsoon", Campaign, "CELERIUM"),
    ("t6", "afghanistan", Campaign, "OLD WOUNDS"),
    ("t6", "nicaragua", Campaign, "TIME AND FATE"),
    ("t6", "pakistan", Campaign, "FALLEN ANGEL"),
    ("t6", "pakistan_2", Campaign, "FALLEN ANGEL: PART 2"),
    ("t6", "pakistan_3", Campaign, "FALLEN ANGEL: PART 3"),
    ("t6", "karma", Campaign, "KARMA"),
    ("t6", "karma_2", Campaign, "KARMA: PART 2"),
    ("t6", "panama", Campaign, "SUFFER WITH ME"),
    ("t6", "panama_2", Campaign, "SUFFER WITH ME: PART 2"),
    ("t6", "panama_3", Campaign, "SUFFER WITH ME: PART 3"),
    ("t6", "yemen", Campaign, "ACHILLES' VEIL"),
    ("t6", "blackout", Campaign, "ODYSSEUS"),
    ("t6", "la_1", Campaign, "CORDIS DIE"),
    ("t6", "la_1b", Campaign, "CORDIS DIE: PART 2"),
    ("t6", "la_2", Campaign, "CORDIS DIE: PART 3"),
    ("t6", "haiti", Campaign, "JUDGMENT DAY"),
    ("t6", "zm_transit", Zombies, "TRANZIT"),
    ("t6", "zm_transit_town", Zombies, "TOWN"),
    ("t6", "zm_transit_farm", Zombies, "FARM"),
    ("t6", "zm_transit_depot", Zombies, "BUS DEPOT"),
    ("t6", "zm_nuked", Zombies, "NUKETOWN ZOMBIES"),
    ("t6", "zm_highrise", Zombies, "DIE RISE"),
    ("t6", "zm_transit_dr", Zombies, "DINER"),
    ("t6", "zm_prison", Zombies, "MOB OF THE DEAD"),
    ("t6", "zm_buried", Zombies, "BURIED"),
    ("t6", "zm_tomb", Zombies, "ORIGINS"),
];

/// CoD Online's campaign missions whose own maps came after our files, on
/// the MW2 levels those maps were made from.
const CODOL_MISSIONS: &[(&str, &str)] = &[
    ("iw4:contingency", "SNIPER FI (MW2 CONTINGENCY)"),
    ("iw4:co_hunted", "BETRAYAL (MW2 HUNTED)"),
    ("iw4:so_bridge", "DISTANT BRIDGE (MW2 BRIDGE)"),
    ("iw4:invasion", "COUNTDOWN (MW2 WOLVERINES!)"),
];

/// The name CoD Online's edition lists an MW2 level under, for those it does.
pub fn codol_mission_title(key: &str) -> Option<&'static str> {
    CODOL_MISSIONS.iter().find(|(level, _)| *level == key).map(|(_, title)| *title)
}

/// The game a level's key names, as a short label.
fn game_label(game: &str) -> &'static str {
    match game {
        "iw3" => "COD4",
        "t4" => "WAW",
        "iw4" => "MW2",
        "t5" => "BO1",
        "t6" => "BO2",
        "iw5" => "MW3",
        _ => "",
    }
}

/// The level a map key (`t5:zombie_moon`, `iw5:so_rescue_hijack`) names;
/// `None` for multiplayer maps and unknown zones.
pub fn level_kind(key: &str) -> Option<LevelKind> {
    let (game, stem) = key.split_once(':')?;
    let known = LEVELS.iter().find(|(g, s, _, _)| *g == game && *s == stem);
    known.map(|(_, _, kind, _)| *kind).or_else(|| {
        (matches!(game, "iw4" | "iw5") && stem.starts_with("so_")).then_some(SpecOps)
    })
}

/// Whether jmod's own rounds run on this level; the other Zombies levels
/// open to walk around in.
pub fn plays_zombies(key: &str) -> bool {
    matches!(
        key,
        "t5:zombie_theater"
            | "t5:zombie_cod5_prototype"
            | "t5:zombie_cod5_asylum"
            | "t5:zombie_cod5_sumpf"
            | "t5:zombie_cod5_factory"
            | "t5:zombie_pentagon"
            | "t5:zombie_cosmodrome"
            | "t5:zombie_coast"
            | "t5:zombie_temple"
            | "t5:zombie_moon"
            | "t6:zm_nuked"
            | "t6:zm_transit"
            | "t6:zm_transit_town"
            | "t6:zm_transit_farm"
            | "t6:zm_transit_depot"
            | "t6:zm_highrise"
            | "t6:zm_prison"
            | "t6:zm_buried"
            | "t6:zm_tomb"
    )
}

fn known_title(game: &str, stem: &str) -> Option<&'static str> {
    LEVELS
        .iter()
        .find(|(g, s, _, _)| *g == game && *s == stem)
        .map(|(_, _, _, title)| *title)
}

/// The zones a Spec Ops mission name could be layered on, longest first:
/// `so_killspree_paris_a` gives `killspree_paris_a`, `paris_a`, `a`.
fn base_candidates(stem: &str) -> impl Iterator<Item = &str> {
    let rest = stem.strip_prefix("so_").unwrap_or("");
    std::iter::successors((!rest.is_empty()).then_some(rest), |rest| {
        rest.split_once('_').map(|(_, tail)| tail)
    })
}

/// `MW3: SURVIVAL - DOME`, `BO1: MOON`; every CoD Online map has a title
/// (`CODOL: KINO DER TOTEN` among the other games' Zombies maps).
pub fn level_title(key: &str) -> Option<String> {
    if let Some(zone) = key.strip_prefix("codol:") {
        if zone.starts_with("zm_") && !diag::edition::is_cod_online() {
            return Some(format!("CODOL: {}", crate::codol::map_title(zone)));
        }
        return Some(crate::codol::map_title(zone));
    }
    if diag::edition::is_cod_online()
        && let Some(title) = codol_mission_title(key)
    {
        return Some(title.to_owned());
    }
    level_kind(key)?;
    let (game, stem) = key.split_once(':')?;
    let label = game_label(game);
    if let Some(title) = known_title(game, stem) {
        return Some(format!("{label}: {title}"));
    }
    let plain = |text: &str| text.trim_start_matches("mp_").replace('_', " ").to_ascii_uppercase();
    let base = base_candidates(stem)
        .find(|base| base.starts_with("mp_") || known_title(game, base).is_some());
    let Some(base) = base else {
        return Some(format!("{label}: {}", plain(stem.trim_start_matches("so_"))));
    };
    let mission = stem.trim_start_matches("so_").trim_end_matches(base);
    let base_title = known_title(game, base).map_or_else(|| plain(base), str::to_owned);
    Some(format!("{label}: {} - {base_title}", plain(mission.trim_end_matches('_'))))
}

/// Levels whose game ships no picture, the movie that shows them and how far
/// into it (in thousandths) to look. A Spec Ops mission's movie is a painted
/// view of its level, so a campaign level with a mission made on it uses that;
/// the others open on a briefing.
const LEVEL_MOVIES: &[(&str, &str, &str, u16)] = &[
    ("iw3", "ac130", "ac130", 800),
    ("iw3", "aftermath", "aftermath", 800),
    ("iw3", "airlift", "airlift", 800),
    ("iw3", "airplane", "airplane", 400),
    ("iw3", "ambush", "ambush", 800),
    ("iw3", "armada", "armada", 500),
    ("iw3", "blackout", "blackout", 800),
    ("iw3", "bog_a", "bog_a", 900),
    ("iw3", "bog_b", "bog_b", 700),
    ("iw3", "cargoship", "cargoship", 500),
    ("iw3", "coup", "coup", 200),
    ("iw3", "hunted", "hunted", 900),
    ("iw3", "icbm", "icbm", 600),
    ("iw3", "jeepride", "jeepride", 600),
    ("iw3", "killhouse", "killhouse", 900),
    ("iw3", "launchfacility_a", "launchfacility_a", 400),
    ("iw3", "launchfacility_b", "launchfacility_b", 500),
    ("iw3", "scoutsniper", "scoutsniper", 700),
    ("iw3", "sniperescape", "sniperescape", 100),
    ("iw3", "village_assault", "village_assault", 500),
    ("iw3", "village_defend", "village_defend", 400),
    ("iw4", "af_caves", "af_caves", 900),
    ("iw4", "af_chase", "af_chase", 700),
    ("iw4", "dcburning", "dcburning", 450),
    ("iw4", "dcemp", "dcemp", 400),
    ("iw4", "roadkill", "roadkill", 150),
    ("iw4", "trainer", "so_killspree_trainer", 100),
    ("iw4", "cliffhanger", "so_sabotage_cliffhanger", 100),
    ("iw4", "airport", "so_escape_airport", 100),
    ("iw4", "favela", "so_killspree_favela", 100),
    ("iw4", "invasion", "so_chopper_invasion", 100),
    ("iw4", "arcadia", "so_download_arcadia", 100),
    ("iw4", "gulag", "so_showers_gulag", 100),
    ("iw4", "contingency", "so_forest_contingency", 100),
    ("iw4", "estate", "so_takeover_estate", 100),
    ("iw4", "boneyard", "so_intel_boneyard", 100),
    ("iw4", "favela_escape", "so_defuse_favela_escape", 100),
    ("iw4", "oilrig", "so_takeover_oilrig", 100),
    ("iw4", "so_ghillies", "so_hidden_so_ghillies", 100),
    ("iw4", "co_hunted", "so_ac130_co_hunted", 100),
    ("iw4", "so_bridge", "so_crossing_so_bridge", 100),
    ("t5", "creek_1", "creek_1", 600),
    ("t5", "cuba", "cuba", 800),
    ("t5", "flashpoint", "flashpoint", 700),
    ("t5", "fullahead", "fullahead", 500),
    ("t5", "hue_city", "hue_city", 700),
    ("t5", "int_escape", "int_escape", 400),
    ("t5", "khe_sanh", "khe_sanh", 600),
    ("t5", "kowloon", "kowloon", 700),
    ("t5", "pentagon", "pentagon", 300),
    ("t5", "pow", "pow", 100),
    ("t5", "rebirth", "rebirth", 700),
    ("t5", "river", "river", 800),
    ("t5", "underwaterbase", "underwaterbase", 300),
    ("t5", "vorkuta", "vorkuta", 200),
    ("t5", "wmd", "wmd", 200),
    ("t5", "wmd_sr71", "wmd_sr71", 400),
    ("iw5", "castle", "castle", 600),
    ("iw5", "innocent", "innocent", 750),
    ("iw5", "paris_ac130", "paris_ac130", 900),
    ("iw5", "prague_escape", "prague_escape", 550),
    ("iw5", "hamburg", "so_escape_hamburg", 100),
    ("iw5", "hijack", "so_milehigh_hijack", 100),
    ("iw5", "london", "so_timetrial_london", 100),
    ("iw5", "rescue_2", "so_assault_rescue_2", 100),
    ("iw5", "berlin", "so_ied_berlin", 100),
    ("iw5", "dubai", "so_rooftop_dubai_specops", 100),
    ("iw5", "dubai_specops", "so_rooftop_dubai_specops", 100),
    ("iw5", "dam_specops", "so_support_dam_specops", 100),
    ("iw5", "intro", "so_infiltrate_intro", 100),
    ("iw5", "ny_harbor", "so_zodiac2_ny_harbor", 100),
    ("iw5", "ny_manhattan", "so_nyse_ny_manhattan", 100),
    ("iw5", "paris_a", "so_killspree_paris_a", 100),
    ("iw5", "paris_b", "so_jeep_paris_b", 100),
    ("iw5", "payback", "so_littlebird_payback", 100),
    ("iw5", "prague", "so_stealth_prague", 100),
    ("iw5", "warlord", "so_stealth_warlord", 100),
    ("iw5", "so_deltacamp", "so_deltacamp", 100),
];

/// BO2 names a zombies map's loading picture after its mode and place too.
const T6_PICTURES: &[(&str, &str)] = &[
    ("zm_transit", "loadscreen_zm_transit_zclassic_transit"),
    ("zm_transit_town", "loadscreen_zm_transit_zstandard_town"),
    ("zm_transit_farm", "loadscreen_zm_transit_zstandard_farm"),
    ("zm_transit_depot", "loadscreen_zm_transit_zstandard_transit"),
    ("zm_nuked", "loadscreen_zm_nuked_zstandard_nuked"),
    ("zm_highrise", "loadscreen_zm_highrise_zclassic_rooftop"),
    ("zm_transit_dr", "loadscreen_zm_transit_dr_zcleansed_diner"),
    ("zm_prison", "loadscreen_zm_prison_zclassic_prison"),
    ("zm_buried", "loadscreen_zm_buried_zclassic_processing"),
    ("zm_tomb", "loadscreen_zm_tomb_zclassic_tomb"),
];

/// Whether a BO2 material is the picture of a zombies map.
pub fn is_zombies_picture(material: &str) -> bool {
    T6_PICTURES.iter().any(|(_, picture)| *picture == material)
}

/// BO2's mission select picture of a campaign level: one for all its parts.
fn mission_picture(zone: &str) -> String {
    let mission = match zone.split_once('_').map_or(zone, |(mission, _)| mission) {
        "afghanistan" => "afghan",
        mission => mission,
    };
    format!("{mission}_missionselect")
}

/// The pictures of BO2's campaign levels, in its `frontend` zone.
pub fn mission_pictures() -> impl Iterator<Item = String> {
    LEVELS
        .iter()
        .filter(|(game, _, kind, _)| *game == "t6" && *kind == Campaign)
        .map(|(_, zone, _, _)| mission_picture(zone))
}

/// The loading-screen picture a level's own game ships for it, as a UI
/// material key, or a still of the movie it opens with
/// (`movie:iw4:so_showers_gulag_load:100`).
pub fn level_picture(key: &str) -> Option<String> {
    if let Some(zone) = key.strip_prefix("codol:") {
        return Some(format!("codol:material/{}", crate::codol::map_picture(zone)));
    }
    level_kind(key)?;
    let (game, stem) = key.split_once(':')?;
    if let Some((_, _, movie, at)) =
        LEVEL_MOVIES.iter().find(|(g, level, _, _)| *g == game && *level == stem)
    {
        return Some(format!("movie:{game}:{movie}_load:{at}"));
    }
    let image = match (game, stem) {
        ("t4", "ber3b") => "mission_screen_ber3b".to_owned(),
        ("t4", "mak") => "loadscreen_sp_makin".to_owned(),
        ("t4", "nazi_zombie_prototype") => "loadscreen_zombie1".to_owned(),
        ("t4", zone) => match zone.strip_prefix("nazi_") {
            Some(zombies) => format!("loadscreen_{zombies}"),
            None => format!("loadscreen_sp_{zone}"),
        },
        ("t6", zone) => match T6_PICTURES.iter().find(|(map, _)| *map == zone) {
            Some((_, picture)) => (*picture).to_owned(),
            None => mission_picture(zone),
        },
        ("t5", "zombietron") => "loadscreen_zombie_deadops".to_owned(),
        ("t5", zone) => format!("loadscreen_{}", zone.replace("_cod5_", "_")),
        ("iw4" | "iw5", zone) if known_title(game, zone).is_none() => {
            return Some(format!("movie:{game}:{zone}_load:100"));
        }
        (_, zone) => format!("loadscreen_{zone}"),
    };
    Some(format!("{game}:material/{image}"))
}

/// Where a level puts the player down when its own starts are of no use and
/// nothing in it says so: origin and yaw. Scorched Earth opens on a strip of
/// distant scenery with its own soldiers, ending at a drop; its street is
/// where the `so_ied_berlin` mission starts. Old Wounds has no start at all
/// (its script places the player); this is the village its battle is fought
/// from.
pub fn chosen_level_start(key: &str) -> Option<([f32; 3], f32)> {
    match key {
        "iw5:berlin" => Some(([-640.0, 3632.0, 1.0], 15.0)),
        "t6:afghanistan" => Some(([13293.0, -9995.0, -100.0], 0.0)),
        _ => None,
    }
}

/// A Spec Ops mission that adds only entities to another level: that level's
/// key and the mission's own zone.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mission {
    base: String,
    zone_ff: PathBuf,
}

/// What `iw5:so_rescue_hijack` is layered on, or `None` when `key` is a level
/// of its own (`iw4:so_ghillies`) or no Spec Ops zone at all.
fn mission(root: &GamesRoot, key: &str) -> Option<Mission> {
    let (Some(game), stem) = split_zone_key(key) else {
        return None;
    };
    if level_kind(key) != Some(SpecOps) || known_title(game.prefix(), stem).is_some() {
        return None;
    }
    let version = zone_version(game);
    let zone_ff = find_zone_file_version(root, stem, version).ok()?.path;
    let base = base_candidates(stem)
        .find(|base| find_zone_file_version(root, base, version).is_ok())?;
    Some(Mission {
        base: format!("{}:{base}", game.prefix()),
        zone_ff,
    })
}

/// The zone `key` loads as, and the Spec Ops mission zone layered on it.
pub fn level_and_mission(root: &GamesRoot, key: &str) -> (String, Option<PathBuf>) {
    match mission(root, key) {
        Some(mission) => (mission.base, Some(mission.zone_ff)),
        None => (home_of(key).to_owned(), None),
    }
}

/// The level whose zone holds `key`: Black Ops 2's Town, Farm and Bus Depot
/// are parts of TranZit.
fn home_of(key: &str) -> &str {
    match key {
        "t6:zm_transit_town" | "t6:zm_transit_farm" | "t6:zm_transit_depot" => "t6:zm_transit",
        _ => key,
    }
}

/// Every installed campaign, zombies and Spec Ops level, as map keys.
pub fn list_levels(root: &GamesRoot) -> Vec<String> {
    let mut installed: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    for path in game_files(&root.0).flatten() {
        if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ff")) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_ascii_lowercase)
        else {
            continue;
        };
        let mission = stem.starts_with("so_") && !stem.ends_with("_load");
        if !mission
            && !LEVELS.iter().any(|(_, level, _, _)| *level == stem)
        {
            continue;
        }
        if let Some(game) = crate::zone_game_for_path(&path) {
            installed.entry(game.prefix()).or_default().insert(stem);
        }
    }
    let has = |game: &str, stem: &str| installed.get(game).is_some_and(|zones| zones.contains(stem));
    let mut levels: Vec<String> = LEVELS
        .iter()
        .filter(|(game, stem, _, _)| {
            let key = format!("{game}:{stem}");
            has(game, home_of(&key).split_once(':').map_or(stem, |(_, home)| home))
        })
        .map(|(game, stem, _, _)| format!("{game}:{stem}"))
        .collect();
    for game in ["iw4", "iw5"] {
        for stem in installed.get(game).into_iter().flatten() {
            // Survival plays on the multiplayer maps, which are listed already.
            if stem.starts_with("so_")
                && !stem.starts_with("so_survival_")
                && known_title(game, stem).is_none()
                && base_candidates(stem).any(|base| has(game, base))
            {
                levels.push(format!("{game}:{stem}"));
            }
        }
    }
    // CoD Online offers its own maps, and MW2's for the missions made on them.
    if diag::edition::is_cod_online() {
        levels.retain(|key| codol_mission_title(key).is_some());
    }
    levels
}

/// The entity text a mission's inflated zone carries.
pub fn mission_entity_text(zone: &[u8]) -> Option<&str> {
    const WORLDSPAWN: &[u8] = b"\"worldspawn\"";
    let at = zone.windows(WORLDSPAWN.len()).position(|bytes| bytes == WORLDSPAWN)?;
    let text = |byte: &u8| matches!(byte, b'\n' | b'\r' | b'\t' | 0x20..=0x7e);
    let start = zone[..at].iter().rposition(|byte| !text(byte)).map_or(0, |i| i + 1);
    let end = zone[at..].iter().position(|byte| !text(byte)).map_or(zone.len(), |i| at + i);
    std::str::from_utf8(&zone[start..end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cod_online_maps_have_titles_and_pictures() {
        assert_eq!(level_title("codol:mp_backlot_sh").as_deref(), Some("BACKLOT"));
        assert_eq!(level_title("codol:mp_terminal_cls").as_deref(), Some("TERMINAL"));
        assert_eq!(level_title("codol:zm_theater_sh").as_deref(), Some("CODOL: KINO DER TOTEN"));
        assert_eq!(
            level_picture("codol:mp_rust_long").as_deref(),
            Some("codol:material/loadscreen_mp_rust")
        );
        assert_eq!(
            level_picture("codol:mp_dome").as_deref(),
            Some("codol:material/loadscreen_mp_dome")
        );
    }

    #[test]
    fn levels_without_a_picture_show_their_movie() {
        assert_eq!(
            level_picture("iw4:gulag").as_deref(),
            Some("movie:iw4:so_showers_gulag_load:100")
        );
        assert_eq!(
            level_picture("iw5:so_rescue_hijack").as_deref(),
            Some("movie:iw5:so_rescue_hijack_load:100")
        );
        assert_eq!(
            level_picture("t4:ber3b").as_deref(),
            Some("t4:material/mission_screen_ber3b")
        );
    }

    #[test]
    fn levels_are_named_by_kind_and_title() {
        assert_eq!(level_kind("t5:zombie_moon"), Some(Zombies));
        assert_eq!(level_kind("iw3:scoutsniper"), Some(Campaign));
        assert_eq!(level_kind("iw5:so_rescue_hijack"), Some(SpecOps));
        assert_eq!(level_kind("iw5:mp_dome"), None);
        assert_eq!(level_kind("iw4:mp_favela"), None);
        assert_eq!(level_title("iw3:scoutsniper").as_deref(), Some("COD4: ALL GHILLIED UP"));
        assert_eq!(
            level_title("iw5:so_survival_mp_dome").as_deref(),
            Some("MW3: SURVIVAL - DOME")
        );
        assert_eq!(
            level_title("iw5:so_killspree_paris_a").as_deref(),
            Some("MW3: KILLSPREE - BAG AND DRAG")
        );
        assert_eq!(
            level_title("iw4:so_crossing_so_bridge").as_deref(),
            Some("MW2: CROSSING - BRIDGE")
        );
    }

    #[test]
    fn a_missions_text_is_cut_out_of_its_zone() {
        let zone = b"\x01\x02\xff{\n\"classname\" \"worldspawn\"\n}\n{\n1668 \"x\"\n}\n\0\xffrest";
        assert_eq!(
            mission_entity_text(zone),
            Some("{\n\"classname\" \"worldspawn\"\n}\n{\n1668 \"x\"\n}\n")
        );
        assert_eq!(mission_entity_text(b"nothing"), None);
    }
}

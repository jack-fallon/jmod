#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoldierKit {
    pub body: String,
    pub head: Option<String>,

    pub arms: Option<String>,
    /// Sleeves for NX1 guns, whose animations drive NX1's own viewhands;
    /// `None` keeps the hands each gun names.
    pub nx1_arms: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoldierKits {
    pub allies: Option<SoldierKit>,
    pub axis: Option<SoldierKit>,
}

impl SoldierKits {
    pub fn kit(&self, axis: bool) -> Option<&SoldierKit> {
        let (mine, theirs) = if axis {
            (&self.axis, &self.allies)
        } else {
            (&self.allies, &self.axis)
        };
        mine.as_ref().or(theirs.as_ref())
    }
}

/// The suit a primary weapon's class calls for, after NX1's
/// `playerModelForWeapon`. Assault rifles, pistols and anything else wear the
/// team kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KitClass {
    Smg,
    Lmg,
    Sniper,
    Shotgun,
    Riot,
    /// Not a weapon class: the Exosuit killstreak's Ares Juggernaut suit.
    Exosuit,
}

impl KitClass {
    /// From a statstable item group such as `weapon_smg`.
    pub fn of_item_group(group: &str) -> Option<Self> {
        match group {
            "weapon_smg" => Some(Self::Smg),
            "weapon_lmg" => Some(Self::Lmg),
            "weapon_sniper" => Some(Self::Sniper),
            "weapon_shotgun" => Some(Self::Shotgun),
            "weapon_riot" => Some(Self::Riot),
            _ => None,
        }
    }
}

/// MW2's soldier and head for each side (allies, then axis), from
/// `mp_showdown`: what a player is drawn in when their outfit is not here.
pub const MW2_FALLBACK_SOLDIERS: [&str; 4] = [
    "mp_body_us_army_assault_a",
    "head_us_army_a",
    "mp_body_opforce_arab_assault_a",
    "head_opforce_arab_a",
];

pub fn ffa_assignment_is_axis(ffa_team: Option<u8>) -> bool {
    ffa_team == Some(1)
}

pub fn kit_assignment_is_axis(client_state_team: i32, ffa_team: Option<u8>) -> bool {
    match client_state_team {
        1 => true,
        2 => false,
        _ => ffa_assignment_is_axis(ffa_team),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Allies,
    Axis,
}

pub fn soldier_kits(names: &[String]) -> SoldierKits {
    let mut bodies: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| is_body_model(name))
        .collect();
    // Campaign maps have no multiplayer bodies: their own soldiers (not the
    // heroes with built-in heads) stand in.
    if bodies.is_empty() {
        bodies = names
            .iter()
            .map(String::as_str)
            .filter(|name| is_wearable_body(name) && !body_has_own_head(name))
            .collect();
    }
    let heads: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| is_head_model(name))
        .collect();
    let arms: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| is_arms_model(name))
        .collect();

    let mut kits = SoldierKits {
        allies: choose_kit(&bodies, &heads, &arms, Some(Side::Allies)),
        axis: choose_kit(&bodies, &heads, &arms, Some(Side::Axis)),
    };
    if kits.allies.is_none() && kits.axis.is_none() {
        kits.allies = choose_kit(&bodies, &heads, &arms, None);
    }
    kits
}

fn is_head_model(name: &str) -> bool {
    name.starts_with("head_")
        || name.contains("_mp_head_")
        || (name.starts_with("mp_nx_") && name.contains("_head_"))
}

/// First-person arms: NX1's `viewmodel_*_arms` and the faction sleeves of
/// MW2, MW3 and Black Ops (`viewhands_tf141`, `viewhands_militia`).
pub fn is_arms_model(name: &str) -> bool {
    (name.starts_with("viewmodel_") && name.ends_with("_arms"))
        || name.starts_with("viewhands_")
        // Black Ops II: `c_usa_mp_seal6_longsleeve_viewhands`.
        || (name.starts_with("c_") && name.ends_with("_viewhands"))
}

pub fn is_body_model(name: &str) -> bool {
    name.starts_with("mp_body_")
        || name.contains("_mp_body_")
        || (name.starts_with("mp_nx_") && name.ends_with("_body"))
}

pub fn body_has_tp_attach_bones(bone_names: &[String]) -> bool {
    bone_names
        .iter()
        .any(|n| n == xmodel_runtime::TP_HEAD_ATTACH_TAG)
        && xmodel_runtime::TP_WEAPON_ATTACH_TAGS
            .iter()
            .any(|tag| bone_names.iter().any(|n| n == *tag))
}

fn choose_kit(
    bodies: &[&str],
    heads: &[&str],
    arms: &[&str],
    side: Option<Side>,
) -> Option<SoldierKit> {
    let candidates: Vec<&str> = bodies
        .iter()
        .copied()
        .filter(|name| side.is_none_or(|side| classify(name) == Some(side)))
        .collect();
    let body = candidates.iter().copied().max_by(|left, right| {
        (
            body_score(left),
            family_size(left, &candidates),
            std::cmp::Reverse(left),
        )
            .cmp(&(
                body_score(right),
                family_size(right, &candidates),
                std::cmp::Reverse(right),
            ))
    })?;
    Some(SoldierKit {
        body: body.to_owned(),
        head: choose_head(body, heads, side),
        arms: choose_arms(body, arms, side),
        nx1_arms: None,
    })
}

fn classify(name: &str) -> Option<Side> {
    let mut side = None;
    for token in name.split('_') {
        let candidate = match token {
            "op" | "opforce" | "militia" | "miltia" | "airborne" | "vtn" | "nva" | "rus"
            | "spet" | "spetwin" => Side::Axis,
            "ally" | "allies" | "tf141" | "udt" | "seal" | "army" | "usa" | "sog" | "cia"
            | "ciawin" => Side::Allies,
            _ => continue,
        };
        if candidate == Side::Axis {
            return Some(candidate);
        }
        side = Some(candidate);
    }
    side
}

fn body_score(name: &str) -> i32 {
    name.split('_').fold(0, |score, token| {
        score
            + match token {
                "assault" | "standard" => 3,
                "a" | "armor" => 1,
                "smg" | "lmg" | "shotgun" | "camo" | "flak" | "utility" => -1,
                "sniper" => -6,
                "ghillie" => -8,
                "riot" => -10,
                _ => 0,
            }
    })
}

fn head_score(name: &str) -> i32 {
    name.split('_').fold(0, |score, token| {
        score
            + match token {
                "hat" => -1,
                "sniper" => -6,
                "ghillie" => -8,
                "riot" => -10,
                _ => 0,
            }
    })
}

fn family_size(name: &str, candidates: &[&str]) -> usize {
    let tokens: Vec<&str> = distinctive_tokens(name).collect();
    candidates
        .iter()
        .filter(|other| distinctive_tokens(other).any(|token| tokens.contains(&token)))
        .count()
}

fn choose_head(body: &str, heads: &[&str], side: Option<Side>) -> Option<String> {
    let body_tokens: Vec<&str> = distinctive_tokens(body).collect();
    heads
        .iter()
        .copied()
        .filter(|name| match (side, classify(name)) {
            (Some(expected), Some(actual)) => expected == actual,
            _ => true,
        })
        .max_by(|left, right| {
            let score = |name: &str| {
                distinctive_tokens(name)
                    .filter(|token| body_tokens.contains(token))
                    .count() as i32
                    + head_score(name)
            };
            (score(left), std::cmp::Reverse(left)).cmp(&(score(right), std::cmp::Reverse(right)))
        })
        .filter(|name| {
            distinctive_tokens(name)
                .filter(|token| body_tokens.contains(token))
                .count() as i32
                + head_score(name)
                > 0
        })
        .map(str::to_owned)
}

fn choose_arms(body: &str, arms: &[&str], side: Option<Side>) -> Option<String> {
    let body_tokens: Vec<&str> = distinctive_tokens(body).collect();
    let body_class: Vec<&str> = class_tokens(body).collect();
    arms.iter()
        .copied()
        .filter(|name| match (side, classify(name)) {
            (Some(expected), Some(actual)) => expected == actual,
            _ => true,
        })
        .max_by(|left, right| {
            (
                arms_overlap(left, body, &body_tokens, &body_class),
                std::cmp::Reverse(*left),
            )
                .cmp(&(
                    arms_overlap(right, body, &body_tokens, &body_class),
                    std::cmp::Reverse(*right),
                ))
        })
        .filter(|name| arms_overlap(name, body, &body_tokens, &body_class) > 0)
        .map(str::to_owned)
}

fn class_tokens(name: &str) -> impl Iterator<Item = &str> {
    name.split('_')
        .filter(|token| matches!(*token, "standard" | "armor" | "camo" | "flak" | "utility"))
}

fn arms_overlap(name: &str, body: &str, body_tokens: &[&str], body_class: &[&str]) -> i32 {
    // MW2 spells the faction `opforce` on bodies and `op_force` on arms.
    let name = &name.replace("op_force", "opforce");
    let family = distinctive_tokens(name)
        .filter(|token| *token != "viewmodel" && *token != "arms")
        // A variant letter (`_a`, `_b`) names no faction.
        .filter(|token| token.len() > 1)
        .filter(|token| body_tokens.contains(token))
        .count() as i32;
    let class = class_tokens(name)
        .filter(|token| body_class.contains(token))
        .count() as i32;
    // Sniper and ghillie sleeves are for those bodies alone.
    let special = name
        .split('_')
        .filter(|token| matches!(*token, "sniper" | "ghillie") && !body.split('_').any(|b| b == *token))
        .count() as i32;
    family + class * 4 - special * 2
}

/// The head that goes with `body`: the family's, else the one sharing most
/// of its name (`mp_body_ally_sniper_ghillie_urban` →
/// `head_allies_sniper_ghillie_urban`), if any word is shared.
pub fn head_for_body(body: &str, heads: &[&str]) -> Option<String> {
    if body.starts_with("char_") {
        return t4_head_for_body(body, heads);
    }
    choose_head(body, heads, classify(body)).or_else(|| {
        let words = |name: &str| -> Vec<String> {
            name.split('_')
                .filter(|word| !matches!(*word, "mp" | "body" | "head"))
                .map(|word| match word {
                    "ally" => "allies".to_owned(),
                    "op" => "opforce".to_owned(),
                    other => other.to_owned(),
                })
                .collect()
        };
        let body_words = words(body);
        heads
            .iter()
            .map(|head| (words(head).iter().filter(|word| body_words.contains(word)).count(), *head))
            .filter(|(shared, _)| *shared > 0)
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)))
            .map(|(_, head)| head.to_owned())
    })
}

pub fn is_soldier_head(name: &str) -> bool {
    is_head_model(name)
        || (is_t5_character(name) && name.contains("_head"))
        // `char_ger_honorgd_headgear1` is a hat, not a head.
        || (is_t4_character(name) && name.contains("_head") && !name.contains("_headgear"))
}

/// A World at War head for `body`: one of its faction (`ger`, `jap`,
/// `usa`, `rus`), sharing the most words of its unit and class
/// (`raider`, `assault`); numbers, `char`, `player` and the `bodyN` /
/// `headN` words don't count.
fn t4_head_for_body(body: &str, heads: &[&str]) -> Option<String> {
    let words = |name: &str| -> Vec<String> {
        name.split('_')
            .filter(|word| {
                !word.is_empty()
                    && !word.chars().all(|c| c.is_ascii_digit())
                    && !matches!(*word, "char" | "player" | "fullbody")
                    && !word.starts_with("body")
                    && !word.starts_with("head")
            })
            .map(str::to_owned)
            .collect()
    };
    let body_words = words(body);
    let faction = body_words.first()?.clone();
    heads
        .iter()
        .filter(|head| head.starts_with("char_") && is_soldier_head(head))
        .filter_map(|head| {
            let head_words = words(head);
            (head_words.first() == Some(&faction)).then(|| {
                let shared = head_words.iter().filter(|word| body_words.contains(word)).count();
                (shared, *head)
            })
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)))
        .map(|(_, head)| head.to_owned())
}

/// A World at War character part: `char_usa_raider_player_body_assault`,
/// `char_ger_hnrgd_player_head_smg`, or a body with its head built in
/// (`char_ger_honorgd_fullbody`).
pub fn is_t4_character(name: &str) -> bool {
    name.starts_with("char_")
        && (name.contains("_body") || name.contains("_head") || name.contains("fullbody"))
}

/// A Black Ops campaign or zombies character part: `c_cub_rebels_body1`,
/// `c_cub_rebels_head1`, or a full body with its head (`c_usa_clark_fb`,
/// `c_zom_red_guy_fb_zt`).
pub fn is_t5_character(name: &str) -> bool {
    name.starts_with("c_") && (name.contains("_body") || name.contains("_head") || is_t5_full_body(name))
}

fn is_t5_full_body(name: &str) -> bool {
    name.starts_with("c_") && (name.ends_with("_fb") || name.contains("_fb_"))
}

/// A body a Sandbox player can wear: multiplayer `mp_body_*`, and the
/// campaign's `body_*` (soldiers, and `body_complete_*` heroes that carry
/// their own head).
pub fn is_wearable_body(name: &str) -> bool {
    is_body_model(name)
        || (name.starts_with("body_") && !name.starts_with("body_animate"))
        || (is_t5_character(name) && !name.contains("_head"))
        || (is_t4_character(name) && !name.contains("_head"))
}

/// A body with its head built in (`body_complete_sp_usmc_ghillie_price`).
pub fn body_has_own_head(name: &str) -> bool {
    name.contains("_complete_")
        // COD4's SAS wear their balaclavas in the body model.
        || name.starts_with("body_mp_sas_")
        || is_t5_full_body(name)
        || (name.starts_with("char_") && name.contains("fullbody"))
}

/// COD4's campaign sleeves (`viewhands_player_usmc`) come apart under
/// MW2's animations; a worn COD4 body takes its multiplayer pair instead.
pub fn cod4_sleeves_break(name: &str) -> bool {
    name.starts_with("viewhands_player_")
}

pub fn arms_for_body(body: &str, arms: &[&str]) -> Option<String> {
    // CoD Online's merged characters and looks have arms of their own name
    // (`mp_body_complete_codol_tf_m_woo_smg` → `viewhands_codol_tf_m_woo`).
    if let Some(rest) = body.strip_prefix("mp_body_complete_codol_") {
        return arms
            .iter()
            .filter_map(|name| name.strip_prefix("viewhands_codol_").map(|own| (name, own)))
            .filter(|(_, own)| rest.starts_with(own))
            .max_by_key(|(_, own)| own.len())
            .map(|(name, _)| (*name).to_owned());
    }
    choose_arms(body, arms, classify(body)).or_else(|| stand_in_arms(body, arms))
}

/// Sleeves for bodies their game never made a pair for (civilians, the
/// campaign's one-offs, Black Ops' Germans): the closest-looking pair of
/// the same game, by the words in the body's name. Only consulted when no
/// pair shares a word with the body. The pairs are other games' than MW2's
/// but `viewhands_op_force`, which a Russian MW2 campaign body may now wear.
const STAND_IN_ARMS: &[(&[&str], &[&str])] = &[
    // MW3
    (&["suit", "secret_service", "fso"], &["viewhands_fso"]),
    (&["gign", "soap", "tf141", "sas"], &["viewhands_sas"]),
    (
        &["rangers", "airborne", "tank_crew", "tank_pilot", "cobra_pilot", "doctor"],
        &["viewhands_delta"],
    ),
    (
        &["russian", "spetsnaz", "kamarov", "volk", "zakhaev", "makarov", "boris", "vlad", "demetry"],
        &["viewhands_russian_a"],
    ),
    (&["warlord", "africa", "slum"], &["viewhands_african_militia"]),
    (
        &["civ", "london", "prague", "dubai", "india", "city", "urban", "male", "female"],
        &["viewhands_yuri_europe"],
    ),
    // Black Ops
    (&["takeo", "jap", "viet", "nva"], &["viewmodel_vtn_nva_standard_arms"]),
    (
        &["ger_", "richtofen", "steiner", "zombeng"],
        &["viewmodel_rus_spetwin_standard_arms"],
    ),
    (&["brt_"], &["viewmodel_usa_sog_standard_arms"]),
    (&["moss"], &["viewmodel_usa_cuban_casual_arms"]),
    // COD4
    (&["arab", "asad"], &["viewhands_desert_opfor"]),
    (
        &["russian", "loyalist", "spetsnaz", "zakhaev", "boris", "yuri"],
        &["viewhands_op_force"],
    ),
    (&["civ", "male", "female", "farmer", "villager", "vip"], &["viewhands_black_kit"]),
];

fn stand_in_arms(body: &str, arms: &[&str]) -> Option<String> {
    STAND_IN_ARMS
        .iter()
        .filter(|(words, _)| words.iter().any(|word| body.contains(word)))
        .flat_map(|(_, pairs)| pairs.iter())
        .find(|pair| arms.contains(pair))
        .map(|pair| (*pair).to_owned())
}

/// [`arms_for_body`] with how well the pick fits (higher is closer), to
/// choose between zones that each have a pair.
pub fn arms_for_body_scored(body: &str, arms: &[&str]) -> Option<(String, i32)> {
    if let Some(pick) = choose_arms(body, arms, classify(body)) {
        let body_tokens: Vec<&str> = distinctive_tokens(body).collect();
        let body_class: Vec<&str> = class_tokens(body).collect();
        let score = arms_overlap(&pick, body, &body_tokens, &body_class);
        return Some((pick, score));
    }
    // A stand-in ranks below any pair sharing a word with the body.
    stand_in_arms(body, arms).map(|pick| (pick, 0))
}

#[cfg(test)]
mod t4_head_tests {
    use super::head_for_body;

    #[test]
    fn waw_heads_follow_faction_and_unit() {
        let heads = [
            "char_usa_marine_head1_1",
            "char_ger_honorgd_head1_1",
            "char_ger_honorgd_headgear1",
            "char_ger_waffen_head1_1",
            "char_usa_raider_player_head_assault",
        ];
        let pick = |body| head_for_body(body, &heads);
        assert_eq!(pick("char_ger_honorgd_body1_1").as_deref(), Some("char_ger_honorgd_head1_1"));
        assert!(pick("char_ger_wermacht_body1_1").is_some_and(|head| head.starts_with("char_ger_")));
        assert_eq!(pick("char_usa_raider_player_body_assault").as_deref(), Some("char_usa_raider_player_head_assault"));
        assert_eq!(head_for_body("char_ger_honorgd_body1_1", &["char_usa_marine_head1_1"]), None);
    }
}

#[cfg(test)]
mod arms_tests {
    use super::arms_for_body;

    const MW2: [&str; 6] = [
        "viewhands_tf141",
        "viewhands_militia",
        "viewhands_op_force",
        "viewhands_us_army",
        "viewhands_udt",
        "viewhands_arctic",
    ];

    #[test]
    fn mw2_bodies_get_their_factions_sleeves() {
        let pick = |body| arms_for_body(body, &MW2);
        assert_eq!(pick("mp_body_tf141_lmg").as_deref(), Some("viewhands_tf141"));
        assert_eq!(pick("mp_body_militia_smg_aa_blk").as_deref(), Some("viewhands_militia"));
        assert_eq!(pick("mp_body_opforce_arab_assault_a").as_deref(), Some("viewhands_op_force"));
        assert_eq!(pick("mp_body_us_army_assault").as_deref(), Some("viewhands_us_army"));
        assert_eq!(pick("mp_body_seal_udt_smg").as_deref(), Some("viewhands_udt"));
        assert_eq!(pick("mp_body_opforce_arctic_lmg").as_deref(), Some("viewhands_arctic"));
        assert_eq!(pick("body_tf141_ghost").as_deref(), Some("viewhands_tf141"));
        let desert = ["viewhands_tf141", "viewhands_sniper_tf141_desert"];
        assert_eq!(
            arms_for_body("mp_body_tf141_desert_assault_a", &desert).as_deref(),
            Some("viewhands_tf141")
        );
        assert_eq!(
            arms_for_body("mp_body_tf141_desert_sniper", &desert).as_deref(),
            Some("viewhands_sniper_tf141_desert")
        );
    }
}

fn distinctive_tokens(name: &str) -> impl Iterator<Item = &str> {
    name.split('_').filter(|token| {
        !matches!(
            *token,
            "mp" | "body"
                | "head"
                | "assault"
                | "smg"
                | "lmg"
                | "shotgun"
                | "sniper"
                | "riot"
                | "ghillie"
                | "op"
                | "ally"
                | "allies"
                | "c"
                | "standard"
                | "armor"
                | "camo"
                | "flak"
                | "utility"
                | "1"
                | "2"
                | "3"
                | "4"
                | "5"
        )
    })
}

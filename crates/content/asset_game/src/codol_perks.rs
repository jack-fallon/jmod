//! CoD Online's perks and wildcards, by tier (jmod has the wildcards too). They are the ones its later
//! versions had (the Pick Ten update of 2016 on), which our 2014 files do
//! not list, so the texts here are jmod's own and say what a perk does in
//! jmod. The pictures are the nearest in CoD Online's own files.

use crate::{CacPerkRow, CacPerkSlot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodolPerkSlot {
    Perk1,
    Perk2,
    Perk3,
    Wildcard,
}

#[derive(Clone, Copy, Debug)]
pub struct CodolPerk {
    pub slot: CodolPerkSlot,
    pub reference: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub image: &'static str,
    /// Whether it does its job in a match. The class editor greys the rest.
    pub ready: bool,
}

const fn perk(
    slot: CodolPerkSlot,
    reference: &'static str,
    name: &'static str,
    desc: &'static str,
    image: &'static str,
) -> CodolPerk {
    CodolPerk {
        slot,
        reference,
        name,
        desc,
        image,
        ready: true,
    }
}

/// Listed, but not built yet.
const fn later(
    slot: CodolPerkSlot,
    reference: &'static str,
    name: &'static str,
    desc: &'static str,
    image: &'static str,
) -> CodolPerk {
    CodolPerk {
        slot,
        reference,
        name,
        desc,
        image,
        ready: false,
    }
}

use CodolPerkSlot::{Perk1, Perk2, Perk3, Wildcard};

pub const CODOL_PERKS: &[CodolPerk] = &[
    perk(
        Perk1,
        "specialty_blindeye",
        "Blind Eye",
        "Enemy aircraft and sentry guns ignore you.",
        "codol:material/specialty_heli_support",
    ),
    perk(
        Perk1,
        "specialty_flakjacket",
        "Flak Jacket",
        "Take less damage from explosives.",
        "codol:material/perk_flak_jacket",
    ),
    perk(
        Perk1,
        "specialty_ghost",
        "Ghost",
        "Enemy UAVs do not show you.",
        "codol:material/specialty_uav",
    ),
    perk(
        Perk1,
        "specialty_hardline",
        "Hardline",
        "Killstreaks take one less kill.",
        "codol:material/specialty_hardline",
    ),
    perk(
        Perk1,
        "specialty_lightweight",
        "Lightweight",
        "Move faster.",
        "codol:material/specialty_lightweight",
    ),
    later(
        Perk1,
        "specialty_medic",
        "Medic",
        "Revive teammates faster.",
        "codol:material/specialty_quickrevive_zombies",
    ),
    perk(
        Perk2,
        "specialty_codol_coldblooded",
        "Cold-Blooded",
        "Enemies aiming at you see no name.",
        "codol:material/specialty_cold_blooded",
    ),
    perk(
        Perk2,
        "specialty_fasthands",
        "Fast Hands",
        "Change weapons faster.",
        "codol:material/specialty_quickdraw",
    ),
    perk(
        Perk2,
        "specialty_hardwire",
        "Hard Wired",
        "Immune to Counter-UAV, EMP and Recon.",
        "codol:material/perk_hacker",
    ),
    perk(
        Perk2,
        "specialty_paint",
        "Recon",
        "Explosive damage marks enemies on the minimap.",
        "codol:material/specialty_paint",
    ),
    perk(
        Perk2,
        "specialty_toughness",
        "Toughness",
        "Flinch less when hit.",
        "codol:material/specialty_painkiller",
    ),
    perk(
        Perk2,
        "specialty_scavenger",
        "Scavenger",
        "Resupply from dead enemies.",
        "codol:material/specialty_scavenger",
    ),
    perk(
        Perk3,
        "specialty_awareness",
        "Awareness",
        "Enemy footsteps are louder.",
        "codol:material/specialty_marksman",
    ),
    perk(
        Perk3,
        "specialty_heartbreaker",
        "Dead Silence",
        "Move silently.",
        "codol:material/specialty_ninja",
    ),
    perk(
        Perk3,
        "specialty_dexterity",
        "Dexterity",
        "Climb faster and shoot sooner after a sprint.",
        "codol:material/specialty_stalker",
    ),
    perk(
        Perk3,
        "specialty_engineer",
        "Engineer",
        "See enemy equipment and set claymores off late.",
        "codol:material/specialty_sitrep",
    ),
    perk(
        Perk3,
        "specialty_marathon",
        "Marathon",
        "Sprint without tiring.",
        "codol:material/specialty_marathon",
    ),
    perk(
        Perk3,
        "specialty_tacticalmask",
        "Tactical Mask",
        "Flashbangs and stuns wear off sooner.",
        "codol:material/specialty_blastshield",
    ),
    later(
        Perk3,
        "specialty_tacticalroll",
        "Tactical Roll",
        "Roll out of danger.",
        "codol:material/specialty_commando",
    ),
    perk(
        Wildcard,
        "wildcard_primary_gunfighter",
        "Primary Gunfighter",
        "A third attachment on the primary.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_secondary_gunfighter",
        "Secondary Gunfighter",
        "A third attachment on the secondary.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_overkill",
        "Overkill",
        "Carry two primary weapons.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_perk1_greed",
        "Perk 1 Greed",
        "A second tier 1 perk.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_perk2_greed",
        "Perk 2 Greed",
        "A second tier 2 perk.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_perk3_greed",
        "Perk 3 Greed",
        "A second tier 3 perk.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_danger_close",
        "Danger Close",
        "One more lethal, but no tactical.",
        "",
    ),
    perk(
        Wildcard,
        "wildcard_tactician",
        "Tactician",
        "One more tactical, but no lethal.",
        "",
    ),
];

/// The references `slot` lists, in the game's order.
pub fn codol_slot_references(slot: CodolPerkSlot) -> impl Iterator<Item = &'static str> {
    CODOL_PERKS
        .iter()
        .filter(move |perk| perk.slot == slot)
        .map(|perk| perk.reference)
}

pub fn codol_perk(reference: &str) -> Option<&'static CodolPerk> {
    CODOL_PERKS.iter().find(|perk| perk.reference == reference)
}

/// A wildcard's text in jmod, where it differs: the other games' guns take
/// two attachments at most.
pub fn mw2_wildcard_desc(reference: &str) -> Option<&'static str> {
    Some(match reference {
        "wildcard_primary_gunfighter" => "Two attachments on the primary, without Bling.",
        "wildcard_secondary_gunfighter" => "Two attachments on the secondary, without Bling.",
        _ => return None,
    })
}

/// The perk-table row a CoD Online perk would have, for the class editor.
pub fn codol_perk_row(reference: &str) -> Option<CacPerkRow> {
    let perk = codol_perk(reference)?;
    Some(CacPerkRow {
        reference: perk.reference.to_owned(),
        name_key: format!("@jmod_codol_perk:{reference}"),
        image: perk.image.to_owned(),
        desc_key: format!("@jmod_codol_perk_desc:{reference}"),
        slot: match perk.slot {
            Perk1 | Wildcard => CacPerkSlot::Perk1,
            Perk2 => CacPerkSlot::Perk2,
            Perk3 => CacPerkSlot::Perk3,
        },
    })
}

/// A class saved with MW2's perks (from before CoD Online had its own), in
/// CoD Online's: those with a match here move to their tier, and each tier
/// left empty takes `defaults`. A class already in CoD Online's perks, with
/// or without empty slots, is `None`: nothing to change.
pub fn codol_perks_from_mw2(saved: [&str; 3], defaults: [&str; 3]) -> Option<[String; 3]> {
    const TIERS: [CodolPerkSlot; 3] = [Perk1, Perk2, Perk3];
    let kept = |reference: &str, tier: CodolPerkSlot| {
        matches!(reference, "" | "specialty_null")
            || codol_perk(reference).is_some_and(|perk| perk.ready && perk.slot == tier)
    };
    if saved
        .iter()
        .zip(TIERS)
        .all(|(reference, tier)| kept(reference, tier))
    {
        return None;
    }
    let mut perks = [None; 3];
    for reference in saved {
        let now = match reference {
            "specialty_fastreload" => "specialty_fasthands",
            "specialty_coldblooded" => "specialty_ghost",
            "specialty_detectexplosive" => "specialty_engineer",
            other => other,
        };
        let Some(perk) = codol_perk(now).filter(|perk| perk.ready) else {
            continue;
        };
        if let Some(tier) = TIERS.iter().position(|tier| *tier == perk.slot) {
            perks[tier].get_or_insert(perk.reference);
        }
    }
    Some(std::array::from_fn(|tier| {
        perks[tier].unwrap_or(defaults[tier]).to_owned()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_tiers_of_the_later_game() {
        let count = |slot| codol_slot_references(slot).count();
        assert_eq!(
            [count(Perk1), count(Perk2), count(Perk3), count(Wildcard)],
            [6, 6, 7, 8]
        );
        for (index, perk) in CODOL_PERKS.iter().enumerate() {
            assert!(
                CODOL_PERKS[..index]
                    .iter()
                    .all(|other| other.reference != perk.reference)
            );
        }
    }

    #[test]
    fn mw2_classes_move_to_the_new_tiers_once() {
        let defaults = [
            "specialty_flakjacket",
            "specialty_toughness",
            "specialty_dexterity",
        ];
        let moved = codol_perks_from_mw2(
            [
                "specialty_marathon",
                "specialty_lightweight",
                "specialty_heartbreaker",
            ],
            defaults,
        )
        .unwrap();
        assert_eq!(
            moved,
            [
                "specialty_lightweight",
                "specialty_toughness",
                "specialty_marathon"
            ]
        );
        let again = codol_perks_from_mw2([&moved[0], &moved[1], &moved[2]], defaults);
        assert_eq!(again, None);
        assert_eq!(codol_perks_from_mw2(["specialty_null"; 3], defaults), None);
        // A perk that is not built is never kept.
        assert!(
            codol_perks_from_mw2(
                ["specialty_medic", "specialty_null", "specialty_null"],
                defaults
            )
            .is_some()
        );
    }
}

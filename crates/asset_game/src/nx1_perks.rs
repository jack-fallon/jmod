//! NX1's create-a-class perks, in its menu order: code_post_gfx_mp
//! `mp/perktable.csv` (references, name keys, icons, slots) with the English
//! names and descriptions from the same zone's localize strings. The ui_mp
//! popups list which rows the menu offers.

use crate::{CacPerkRow, CacPerkSlot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nx1CacSlot {
    Perk1,
    Perk2,
    Perk3,
    Deathstreak,
    /// The dpad-up item.
    Equipment,
    Rechargeable,
    /// One of the three picked killstreaks (`mp/killstreakTable.csv`).
    Killstreak,
}

#[derive(Clone, Copy, Debug)]
pub struct Nx1Perk {
    pub reference: &'static str,
    pub name_key: &'static str,
    pub name: &'static str,
    pub desc_key: &'static str,
    pub desc: &'static str,
    pub image: &'static str,
    pub slot: Nx1CacSlot,
}

const fn perk(
    slot: Nx1CacSlot,
    reference: &'static str,
    name_key: &'static str,
    name: &'static str,
    desc_key: &'static str,
    desc: &'static str,
    image: &'static str,
) -> Nx1Perk {
    Nx1Perk {
        reference,
        name_key,
        name,
        desc_key,
        desc,
        image,
        slot,
    }
}

use Nx1CacSlot::*;

// Names the zone's localize table leaves out (Scavenger, Flak Jacket,
// Revenge, the equipment) take their MW3 names. Icons are the nearest MW2
// image where NX1's own (flak jacket, sitrep, perk_uav, ...) is not on disk.
pub const NX1_PERKS: &[Nx1Perk] = &[
    perk(Perk1, "specialty_longersprint", "PERKS_EXTREME_CONDITIONING", "Extreme Conditioning", "PERKS_SPRINT_FOR_LONGER_DISTANCES", "Sprint for longer distances.", "specialty_marathon"),
    perk(Perk1, "specialty_fastreload", "PERKS_SLEIGHT_OF_HAND", "Sleight of Hand", "PERKS_FASTER_RELOADING", "Faster reloading", "specialty_fastreload"),
    perk(Perk1, "specialty_scavenger", "PERKS_SCAVENGER", "Scavenger", "PERKS_DESC_SCAVENGER", "Resupply from dead enemies", "specialty_scavenger"),
    perk(Perk1, "specialty_blindeye", "PERKS_BLINDEYE", "Blind Eye", "PERKS_DESC_BLINDEYE", "Undetectable from air support and sentries", "specialty_coldblooded"),
    perk(Perk1, "specialty_paint", "PERKS_PAINT", "Recon", "PERKS_DESC_PAINT", "Explosive damage paints targets on minimap", "specialty_hardline"),
    perk(Perk2, "specialty_hardline", "PERKS_HARDLINE", "Hardline", "PERKS_DESC_HARDLINE", "Killstreaks require 1 less kill.", "specialty_hardline"),
    perk(Perk2, "specialty_coldblooded", "PERKS_COLDBLOODED", "Assassin", "PERKS_DESC_COLDBLOODED", "Undetectable by UAV and thermal", "specialty_coldblooded"),
    perk(Perk2, "specialty_quickdraw", "PERKS_QUICKDRAW", "Quickdraw", "PERKS_DESC_QUICKDRAW", "Faster aiming", "specialty_fastreload"),
    perk(Perk2, "specialty_flakjacket", "PERKS_FLAKJACKET", "Flak Jacket", "PERKS_DESC_FLAKJACKET", "Body armor protects against explosives", "specialty_blastshield"),
    perk(Perk3, "specialty_detectexplosive", "PERKS_BOMB_SQUAD", "SitRep", "PERKS_ABILITY_TO_SEEK_OUT_ENEMY", "Detect enemy explosives and tactical insertions.", "specialty_sitrep"),
    perk(Perk3, "specialty_bulletaccuracy", "PERKS_STEADY_AIM", "Steady Aim", "PERKS_INCREASED_HIPFIRE_ACCURACY", "Increased hip fire accuracy", "specialty_bulletaccuracy"),
    perk(Perk3, "specialty_quieter", "PERKS_DEAD_SILENCE", "Dead Silence", "PERKS_MAKE_LESS_SOUND_WHEN", "Move quietly and less time on minimap if shot by recon", "specialty_ninja"),
    perk(Perk3, "specialty_fastadsmove", "PERKS_FASTADSMOVE", "Stalker", "PERKS_DESC_FASTADSMOVE", "Move faster while in ADS", "specialty_commando"),
    perk(Deathstreak, "specialty_copycat", "PERKS_COPYCAT", "Copycat", "PERKS_DESC_COPYCAT", "Steal your killer's class in killcam.", "specialty_copycat"),
    perk(Deathstreak, "specialty_grenadepulldeath", "PERKS_MARTYRDOM", "Martyrdom", "PERKS_DROP_A_LIVE_GRENADE_WHEN", "Drop a live grenade just after dying.", "specialty_grenadepulldeath"),
    perk(Deathstreak, "specialty_revenge", "PERKS_REVENGE", "Revenge", "PERKS_DESC_REVENGE", "See the position of the last enemy that killed you.", "specialty_revenge"),
    perk(Deathstreak, "specialty_juiced", "PERKS_JUICED", "Juiced", "PERKS_DESC_JUICED", "Run faster for a while after respawning", "specialty_painkiller"),
    perk(Deathstreak, "specialty_uav", "PERKS_UAV", "UAV", "PERKS_DESC_UAV", "Get a UAV when you spawn.", "specialty_uav"),
    perk(Equipment, "claymore_mp", "PERKS_CLAYMORE", "Claymore", "PERKS_TRIP_ACTIVATED_EXPLOSIVE", "Proximity activated explosive mine.", "equipment_claymore"),
    perk(Equipment, "c4_mp", "PERKS_C4", "C4", "PERKS_REMOTE_DETONATION_EXPLOSIVE", "Remote detonation explosive.", "equipment_c4"),
    perk(Equipment, "flare_mp", "PERKS_TACTICALINSERTION", "Tactical Insertion", "PERKS_DESC_TACTICALINSERTION", "Choose where to respawn.", "equipment_flare"),
    perk(Killstreak, "none", "KILLSTREAKS_NONE", "None", "KILLSTREAKS_NONE_DESC", "Empty slot. A class with no picks runs the default streaks.", "specialty_ks_null"),
    perk(Killstreak, "uav", "KILLSTREAKS_UAV", "UAV", "KILLSTREAKS_UAV_DESC", "Shows enemies on the minimap. (3 kills)", "specialty_uav"),
    perk(Killstreak, "airdrop", "KILLSTREAKS_AIRDROP", "Care Package", "KILLSTREAKS_AIRDROP_DESC", "Airdrop a random killstreak or ammo. (4 kills)", "specialty_care_package"),
    perk(Killstreak, "predator_missile", "KILLSTREAKS_PREDATOR_MISSILE", "Predator Missile", "KILLSTREAKS_PREDATOR_MISSILE_DESC", "Remote-controlled missile. (5 kills)", "specialty_predator_missile"),
    perk(Killstreak, "remote_mortar", "KILLSTREAKS_REMOTE_MORTAR", "Remote Mortar", "KILLSTREAKS_REMOTE_MORTAR_DESC", "Remotely control the UAV's Laser Targeting for 3 Rods. (7 kills)", "specialty_predator_missile"),
    perk(Killstreak, "exosuit", "KILLSTREAKS_EXOSUIT", "Exosuit", "KILLSTREAKS_EXOSUIT_DESC", "Step into the Ares Juggernaut. (9 kills)", "specialty_emergency_airdrop"),
    perk(Killstreak, "lockseekdie", "KILLSTREAKS_LOCKSEEKDIE", "Night Raven", "KILLSTREAKS_LOCKSEEKDIE_DESC", "Cluster bombs with homing capability. (7 kills)", "specialty_cobra_gunner"),
    perk(Killstreak, "helicopter_flares", "KILLSTREAKS_HELICOPTER_FLARES", "Pave Low", "KILLSTREAKS_HELICOPTER_FLARES_DESC", "Armored attack helicopter. (9 kills)", "specialty_heli_flares"),
    perk(Rechargeable, "specialty_loaded", "PERKS_LOADED", "Loaded", "PERKS_DESC_LOADED", "Stock up with special grenades.", "specialty_bling"),
    perk(Rechargeable, "specialty_Mobilityexpert", "PERKS_R_MOBILITYEXPERT", "Speed", "PERKS_DESC_R_MOBILITYEXPERT", "This ability provides faster movement speed, as well as fast automatic manteling.", "specialty_lightweight"),
    perk(Rechargeable, "specialty_Steathexpert", "PERKS_R_STEALTHEXPERT", "Stealth", "PERKS_DESC_R_STEALTHEXPERT", "This ability provides active camo and makes you undetectable by enemy radar and uav.", "specialty_cold_blooded_upgrade"),
    perk(Rechargeable, "specialty_Awarenessexpert", "PERKS_R_AWARENESSEXPERT", "Awareness", "PERKS_DESC_R_AWARENESSEXPERT", "This ability provides a portable radar device you can activate to locate nearby threats.", "specialty_scrambler"),
];

/// The references NX1's menu offers in `slot`, in menu order.
pub fn nx1_slot_references(slot: Nx1CacSlot) -> impl Iterator<Item = &'static str> {
    NX1_PERKS
        .iter()
        .filter(move |perk| perk.slot == slot)
        .map(|perk| perk.reference)
}

pub fn nx1_perk(reference: &str) -> Option<&'static Nx1Perk> {
    NX1_PERKS
        .iter()
        .find(|perk| perk.reference.eq_ignore_ascii_case(reference))
}

/// The perk-table row an NX1 perk would have, for the class editor.
pub fn nx1_perk_row(reference: &str) -> Option<CacPerkRow> {
    let perk = nx1_perk(reference)?;
    let slot = match perk.slot {
        Perk1 => CacPerkSlot::Perk1,
        Perk2 => CacPerkSlot::Perk2,
        Perk3 => CacPerkSlot::Perk3,
        Deathstreak => CacPerkSlot::Deathstreak,
        // Equipment and the rechargeable perk have no MW2 slot; the editor
        // shows them by name and icon only.
        Equipment | Rechargeable | Killstreak => CacPerkSlot::Perk1,
    };
    Some(CacPerkRow {
        reference: perk.reference.to_owned(),
        name_key: format!("@{}", perk.name_key),
        image: perk.image.to_owned(),
        desc_key: format!("@{}", perk.desc_key),
        slot,
    })
}

/// NX1's English text for one of its perk localize keys.
pub fn nx1_perk_text(key: &str) -> Option<&'static str> {
    NX1_PERKS.iter().find_map(|perk| {
        if perk.name_key == key {
            Some(perk.name)
        } else if perk.desc_key == key {
            Some(perk.desc)
        } else {
            None
        }
    })
}

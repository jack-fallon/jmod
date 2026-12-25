pub const LIGHTWEIGHT_MOVE_SPEED_SCALER: f32 = 1.07;

pub const PERK_BULLET_DAMAGE_PERCENT: i32 = 40;

pub const PERK_EXPLOSIVE_DAMAGE_PERCENT: i32 = 40;

// MW2 Pro upgrades (perktable column 8), which jmod gives with every perk as
// a fully unlocked MW2 player has them (`_class.gsc loadoutAllPerks`).

/// Danger Close Pro (`specialty_dangerclose`): killstreak explosive damage
/// to players is raised by `perk_dangerClose` 100 percent.
pub const DANGERCLOSE_PRO_PERCENT: i32 = 100;

/// Stopping Power Pro (`specialty_armorpiercing`): bullets do
/// `perk_armorPiercingDamage` 40 percent more to killstreak vehicles.
pub const ARMORPIERCING_DAMAGE_PERCENT: i32 = 40;

/// Scrambler Pro (`specialty_delaymine`): a claymore the player trips waits
/// three seconds before it goes off (`_weapons.gsc`).
pub const DELAYMINE_DELAY_MS: i32 = 3_000;

/// IW4 `weapClass_t` rocket launcher: Scavenger Pro's full reserve skips it.
pub const WEAPCLASS_ROCKETLAUNCHER: i32 = 7;

/// MW2's `isKillstreakWeapon` (`_utility.gsc`) by script name.
#[must_use]
pub fn is_mw2_killstreak_weapon(name: &str) -> bool {
    name.contains("killstreak")
        || matches!(
            name,
            "airdrop_sentry_marker_mp"
                | "airdrop_mega_marker_mp"
                | "airdrop_marker_mp"
                | "cobra_player_minigun_mp"
                | "artillery_mp"
                | "stealth_bomb_mp"
                | "pavelow_minigun_mp"
                | "sentry_minigun_mp"
                | "harrier_20mm_mp"
                | "ac130_105mm_mp"
                | "ac130_40mm_mp"
                | "ac130_25mm_mp"
                | "remotemissile_projectile_mp"
                | "cobra_20mm_mp"
                | "nuke_mp"
        )
}

pub const COMBATHIGH_PERK: &str = "specialty_combathigh";

pub const COMBATHIGH_DEATH_VAL: i32 = 3;

pub const COMBATHIGH_DURATION_MS: i32 = 10_000;

pub const FINALSTAND_PERK: &str = "specialty_finalstand";

pub const FINALSTAND_DEATH_VAL: i32 = 4;

pub const FINALSTAND_DURATION_MS: i32 = 20_000;

pub const COPYCAT_PERK: &str = "specialty_copycat";

pub const COPYCAT_DEATH_VAL: i32 = 4;

// NX1's perks (code_post_gfx_mp `mp/perktable.csv`, `perks/_perks.gsc` and
// `_perkfunctions.gsc`). Where NX1 left an engine value unrecorded, the MW3
// value its perk copies stands in.

/// Martyrdom, Revenge and Juiced need four deaths in a row, UAV six
/// (perktable column 6).
pub const NX1_DEATHSTREAK_VALS: [(&str, i32); 4] = [
    ("specialty_grenadepulldeath", 4),
    ("specialty_revenge", 4),
    ("specialty_juiced", 4),
    ("specialty_uav", 6),
];

/// Juiced: `moveSpeedScaler = 1.25` on a seven-second timer.
pub const JUICED_MOVE_SPEED_SCALE: f32 = 1.25;

pub const JUICED_DURATION_MS: i32 = 7_000;

/// Flak Jacket: `perk_flakjacket` 45, the percentage of explosive damage taken.
pub const FLAKJACKET_DAMAGE_PERCENT: i32 = 45;

/// Recon: `setPainted` shows the victim for ten seconds, half that when the
/// victim has Dead Silence.
pub const PAINT_DURATION_MS: i32 = 10_000;

/// Extreme Conditioning doubles sprint time (MW3).
pub const LONGERSPRINT_SPRINT_SCALE: f32 = 2.0;

/// Quickdraw aims 50% faster (MW3 `perk_quickDrawSpeedScale` 1.5).
pub const QUICKDRAW_ADS_RATE_SCALE: f32 = 1.5;

/// Stalker: faster movement while aiming, capped at hip speed.
pub const FASTADSMOVE_SPEED_SCALE: f32 = 1.5;

/// Whether `perk`, the class's deathstreak, is earned after
/// `cur_death_streak` deaths.
#[must_use]
pub fn nx1_deathstreak_active(loadout_deathstreak: &str, perk: &str, cur_death_streak: i32) -> bool {
    loadout_deathstreak == perk
        && NX1_DEATHSTREAK_VALS
            .iter()
            .any(|&(name, val)| name == perk && cur_death_streak >= val)
}

#[must_use]
pub fn paint_duration_ms(victim_has_quieter: bool) -> i32 {
    if victim_has_quieter {
        PAINT_DURATION_MS / 2
    } else {
        PAINT_DURATION_MS
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacDamageMeans {
    Primary,

    Explosive,

    Other,
}

#[must_use]
pub fn lightweight_move_speed_scale(has_lightweight: bool) -> f32 {
    if has_lightweight {
        LIGHTWEIGHT_MOVE_SPEED_SCALER
    } else {
        1.0
    }
}

#[must_use]
pub fn combathigh_until_ms(
    loadout_deathstreak: &str,
    cur_death_streak: i32,
    spawn_time_ms: i32,
) -> Option<i32> {
    if loadout_deathstreak != COMBATHIGH_PERK {
        return None;
    }
    if cur_death_streak < COMBATHIGH_DEATH_VAL {
        return None;
    }
    Some(spawn_time_ms.saturating_add(COMBATHIGH_DURATION_MS))
}

#[must_use]
pub fn combathigh_is_active(until_ms: Option<i32>, now_ms: i32) -> bool {
    until_ms.is_some_and(|until| now_ms < until)
}

#[must_use]
pub fn finalstand_should_give(loadout_deathstreak: &str, cur_death_streak: i32) -> bool {
    loadout_deathstreak == FINALSTAND_PERK && cur_death_streak >= FINALSTAND_DEATH_VAL
}

#[must_use]
pub fn copycat_should_give(loadout_deathstreak: &str, cur_death_streak: i32) -> bool {
    loadout_deathstreak == COPYCAT_PERK && cur_death_streak >= COPYCAT_DEATH_VAL
}

#[must_use]
pub fn copycat_weapnext_bind_active(pm_type: i32, in_killcam: bool) -> bool {
    in_killcam || pm_type > 7
}

#[must_use]
pub fn may_do_laststand(
    means: CacDamageMeans,
    is_headshot: bool,
    weapon_is_throwingknife: bool,
) -> bool {
    if is_headshot || weapon_is_throwingknife {
        return false;
    }
    matches!(means, CacDamageMeans::Primary | CacDamageMeans::Other)
}

#[must_use]
pub fn cac_weapon_is_throwingknife(weapon: &str) -> bool {
    weapon == "throwingknife_mp"
}

#[must_use]
pub fn cac_modified_damage(
    damage: i32,
    means: CacDamageMeans,
    inherits_perks: bool,
    attacker_has_bullet_damage: bool,
    attacker_has_explosive_damage: bool,
    victim_has_combathigh: bool,
    victim_has_flakjacket: bool,
    weapon_is_throwingknife: bool,
) -> i32 {
    let mut damage = damage;
    let mut damage_add = 0i32;
    match means {
        CacDamageMeans::Primary if inherits_perks && attacker_has_bullet_damage => {
            damage_add = percent_of(damage, PERK_BULLET_DAMAGE_PERCENT);
        }
        CacDamageMeans::Explosive if inherits_perks && attacker_has_explosive_damage => {
            damage_add = percent_of(damage, PERK_EXPLOSIVE_DAMAGE_PERCENT);
        }
        // A thrown blade arrives as a projectile but is no explosion.
        CacDamageMeans::Explosive if victim_has_flakjacket && !weapon_is_throwingknife => {
            damage_add = -percent_of(damage, 100 - FLAKJACKET_DAMAGE_PERCENT);
        }
        _ => {}
    }
    if victim_has_combathigh && !weapon_is_throwingknife && !matches!(means, CacDamageMeans::Other)
    {
        damage /= 3;
        damage_add /= 3;
    }
    damage.saturating_add(damage_add)
}

fn percent_of(damage: i32, percent: i32) -> i32 {
    damage.saturating_mul(percent) / 100
}

#[cfg(test)]
mod pro_tests {
    use super::is_mw2_killstreak_weapon;

    #[test]
    fn flak_jacket_does_not_stop_a_throwing_knife() {
        use super::{CacDamageMeans::Explosive, cac_modified_damage};
        let hit = |knife| cac_modified_damage(135, Explosive, false, false, false, false, true, knife);
        assert_eq!(hit(true), 135);
        assert!(hit(false) < 100);
    }

    #[test]
    fn killstreak_weapons_match_mw2_list() {
        assert!(is_mw2_killstreak_weapon("ac130_105mm_mp"));
        assert!(is_mw2_killstreak_weapon("remotemissile_projectile_mp"));
        assert!(is_mw2_killstreak_weapon("killstreak_uav_mp"));
        assert!(!is_mw2_killstreak_weapon("rpg_mp"));
        assert!(!is_mw2_killstreak_weapon("frag_grenade_mp"));
    }
}

use weapon_iw4::{HITLOC_COUNT, LOCATION_DAMAGE_IDENTITY, location_damage_is_valid};

const LOCHIT_MAGIC: &str = "LOCDMGTABLE";
const LOCHIT_RAWFILE: &str = "info/mp_lochit_dmgtable";

const HITLOC_NAMES: [&str; HITLOC_COUNT] = [
    "none",
    "helmet",
    "head",
    "neck",
    "torso_upper",
    "torso_lower",
    "right_arm_upper",
    "left_arm_upper",
    "right_arm_lower",
    "left_arm_lower",
    "right_hand",
    "left_hand",
    "right_leg_upper",
    "left_leg_upper",
    "right_leg_lower",
    "left_leg_lower",
    "right_foot",
    "left_foot",
    "gun",
    "shield",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LochitTableError {
    MissingMagic,
    OddPair,
    BadNumber,
    UnknownKey,
    NotUtf8,
}

pub fn parse_lochit_info_string(text: &str) -> Result<[f32; HITLOC_COUNT], LochitTableError> {
    let text = text.trim();
    let rest = text
        .strip_prefix(LOCHIT_MAGIC)
        .ok_or(LochitTableError::MissingMagic)?;
    let mut table = LOCATION_DAMAGE_IDENTITY;
    let mut parts = rest.split('\\').filter(|part| !part.is_empty());
    loop {
        let Some(key) = parts.next() else {
            break;
        };
        let Some(value) = parts.next() else {
            return Err(LochitTableError::OddPair);
        };
        let parsed: f32 = value.parse().map_err(|_| LochitTableError::BadNumber)?;
        let Some(slot) = HITLOC_NAMES.iter().position(|name| *name == key) else {
            return Err(LochitTableError::UnknownKey);
        };
        table[slot] = parsed;
    }
    if !location_damage_is_valid(&table) {
        return Err(LochitTableError::BadNumber);
    }
    Ok(table)
}

pub fn parse_lochit_rawfile(data: &[u8]) -> Result<[f32; HITLOC_COUNT], LochitTableError> {
    let text = core::str::from_utf8(data).map_err(|_| LochitTableError::NotUtf8)?;
    parse_lochit_info_string(text)
}

pub fn capture_lochit_table(
    name: &str,
    data: &[u8],
    zlib_compressed: bool,
) -> Option<[f32; HITLOC_COUNT]> {
    if name != LOCHIT_RAWFILE {
        return None;
    }
    let mut bytes = if zlib_compressed {
        asset_transport::inflate_zlib(data).ok()?
    } else {
        data.to_vec()
    };
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    parse_lochit_rawfile(&bytes).ok()
}

/// How another game lays out its `locationDamageMultipliers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponLocationLayout {
    /// IW3, T4 and T5: IW4's order without `shield` (19 entries).
    NoShield,
    /// IW5: IW4's own 20 entries.
    Iw4,
    /// T6: IW4's order with `torso_mid` after `torso_upper` (21 entries).
    T6,
}

/// A weapon's own hit-location table in IW4's order, or `None` when it
/// would do nothing useful (unreadable, negative, or all zero).
///
/// T6's `torso_mid` has no IW4 slot: IW4's `torso_lower` keeps T6's
/// `torso_lower`, so a BO2 sniper still needs two shots below the ribs as
/// it does in BO2. A `helmet` of 0 (some T6 rifles) takes the head's value.
pub fn weapon_location_damage(
    layout: WeaponLocationLayout,
    raw: &[f32],
) -> Option<[f32; HITLOC_COUNT]> {
    let mut out = LOCATION_DAMAGE_IDENTITY;
    match layout {
        WeaponLocationLayout::NoShield => {
            out[..HITLOC_COUNT - 1].copy_from_slice(raw.get(..HITLOC_COUNT - 1)?);
            out[HITLOC_COUNT - 1] = 0.0;
        }
        WeaponLocationLayout::Iw4 => out.copy_from_slice(raw.get(..HITLOC_COUNT)?),
        WeaponLocationLayout::T6 => {
            let raw = raw.get(..HITLOC_COUNT + 1)?;
            out[..5].copy_from_slice(&raw[..5]);
            out[5..].copy_from_slice(&raw[6..]);
        }
    }
    if !location_damage_is_valid(&out) || out.iter().all(|v| *v == 0.0) {
        return None;
    }
    if out.iter().any(|v| *v > 10.0) {
        return None;
    }
    if out[1] == 0.0 {
        out[1] = out[2];
    }
    Some(out)
}

#[cfg(test)]
mod weapon_location_tests {
    use super::*;

    #[test]
    fn t6_ballista_drops_torso_mid() {
        // BO2 ballista_mp as read from common_mp.ff.
        let raw = [
            1.0, 2.0, 2.0, 2.0, 1.5, 1.5, 1.0, 1.5, 1.5, 1.5, 1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
            1.0, 1.0, 0.0, 0.0,
        ];
        let t = weapon_location_damage(WeaponLocationLayout::T6, &raw).unwrap();
        assert_eq!(t[2], 2.0); // head
        assert_eq!(t[4], 1.5); // torso_upper
        assert_eq!(t[5], 1.0); // torso_lower
        assert_eq!(t[6], 1.5); // right_arm_upper
        assert_eq!(t[10], 1.0); // right_hand
        assert_eq!(t[18], 0.0); // gun
        assert_eq!(t[19], 0.0); // shield
    }

    #[test]
    fn helmet_zero_takes_head() {
        let mut raw = [1.0f32; 21];
        raw[1] = 0.0;
        raw[2] = 1.2;
        let t = weapon_location_damage(WeaponLocationLayout::T6, &raw).unwrap();
        assert_eq!(t[1], 1.2);
    }

    #[test]
    fn no_shield_layouts_zero_the_shield() {
        let mut raw = [1.0f32; 19];
        raw[2] = 1.4;
        raw[18] = 0.0;
        let t = weapon_location_damage(WeaponLocationLayout::NoShield, &raw).unwrap();
        assert_eq!(t[2], 1.4);
        assert_eq!(t[19], 0.0);
    }

    #[test]
    fn junk_tables_are_dropped() {
        assert!(weapon_location_damage(WeaponLocationLayout::Iw4, &[0.0; 20]).is_none());
        assert!(weapon_location_damage(WeaponLocationLayout::Iw4, &[-1.0; 20]).is_none());
        assert!(weapon_location_damage(WeaponLocationLayout::Iw4, &[f32::NAN; 20]).is_none());
        assert!(weapon_location_damage(WeaponLocationLayout::Iw4, &[1.0; 3]).is_none());
    }
}

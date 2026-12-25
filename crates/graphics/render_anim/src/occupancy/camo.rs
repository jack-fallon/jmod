//! Which camo a gun in someone's hands is drawn with.

/// The camo `weapon` wears for the player `meta` describes, 0 for none. An
/// under-barrel weapon (a grenade launcher) wears its gun's.
pub(crate) fn worn_camo(
    meta: &sim::ClientSnapshotMeta,
    weapons: &assets::WeaponRegistry,
    weapon: u32,
) -> u8 {
    worn_camo_in(&meta.weapon_camos, weapons, weapon)
}

pub(crate) fn worn_camo_in(
    camos: &[(u32, u8)],
    weapons: &assets::WeaponRegistry,
    weapon: u32,
) -> u8 {
    if weapon == 0 {
        return 0;
    }
    camos
        .iter()
        .find(|(gun, _)| *gun == weapon)
        .or_else(|| {
            camos
                .iter()
                .find(|(gun, _)| *gun != 0 && weapons.alternate_of(*gun) == weapon)
        })
        .map_or(0, |(_, camo)| *camo)
}

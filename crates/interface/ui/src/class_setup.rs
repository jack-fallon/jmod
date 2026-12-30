use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
};

use crate::class_icons::cac_weapon_image;
use crate::class_presets::default_presets;

pub const NO_PERK: &str = "specialty_null";
/// Whether a killstreak option can be picked: anything but a streak not
/// ready yet ([`gamemode_iw4::killstreaks::Killstreak::ready`]).
pub(crate) fn streak_ready(option: &str) -> bool {
    gamemode_iw4::killstreaks::Killstreak::from_name(option).is_none_or(assets::streak_playable)
}

/// Whether a perk or wildcard can be picked: CoD Online lists some that are
/// not built yet.
pub(crate) fn perk_ready(option: &str) -> bool {
    !diag::edition::is_cod_online() || assets::codol_perk(option).is_none_or(|perk| perk.ready)
}

/// Whether `row` can take `option`; the picker greys the ones it cannot.
pub(crate) fn option_ready(row: ClassEditRow, option: &str) -> bool {
    if row.killstreak_index().is_some() {
        streak_ready(option)
    } else if matches!(row, ClassEditRow::Lethal | ClassEditRow::Tactical) {
        codol_offhand_name(option).is_none_or(|(_, ready)| ready)
    } else {
        !row.is_named() || row.camo_gun().is_some() || perk_ready(option)
    }
}

/// CoD Online's lethals and tacticals (key, name, whether jmod has it), in
/// its order. The Tactical Insertion never came out there. One without
/// an item of ours would be listed and greyed.
const CODOL_LETHALS: [(&str, &str, bool); 7] = [
    ("iw4:weapon/frag_grenade_mp", "M67 Grenade", true),
    ("iw4:weapon/throwingknife_mp", "Throwing Knife", true),
    ("t6:weapon/hatchet_mp", "Combat Axe", true),
    ("iw4:weapon/semtex_mp", "Semtex", true),
    ("codol:weapon/bouncingbetty_mp", "Bouncing Betty", true),
    ("iw4:weapon/c4_mp", "C4", true),
    ("iw4:weapon/claymore_mp", "Claymore", true),
];
const CODOL_TACTICALS: [(&str, &str, bool); 6] = [
    ("iw4:weapon/flash_grenade_mp", "Flashbang", true),
    ("iw4:weapon/smoke_grenade_mp", "Smoke Grenade", true),
    ("codol:weapon/tabun_gas_mp", "Nova Gas", true),
    ("iw4:weapon/concussion_grenade_mp", "Stun Grenade", true),
    ("codol:weapon/emp_grenade_mp", "EMP Grenade", true),
    ("codol:weapon/scrambler_mp", "Scrambler", true),
];

/// CoD Online's name for a lethal or tactical, and whether it can be picked.
/// jmod keeps MW2's names for MW2's own.
pub(crate) fn codol_offhand_name(key: &str) -> Option<(&'static str, bool)> {
    if !diag::edition::is_cod_online() && !key.starts_with("codol:") {
        return None;
    }
    CODOL_LETHALS
        .iter()
        .chain(&CODOL_TACTICALS)
        .find(|(item, _, _)| *item == key)
        .map(|(_, name, ready)| (*name, *ready))
}

/// CoD Online's list for a grenade row, of what is `offered` here.
fn codol_offhand(row: ClassEditRow, offered: &[frame::CacWeaponOffer]) -> Vec<String> {
    let items: &[(&str, &str, bool)] = match row {
        ClassEditRow::Lethal => &CODOL_LETHALS,
        _ => &CODOL_TACTICALS,
    };
    items
        .iter()
        // An item of a game that is not installed is left out.
        .filter(|(key, _, ready)| !ready || offered.iter().any(|offer| offer.key == *key))
        .map(|(key, _, _)| (*key).to_owned())
        .collect()
}

pub const NO_STREAK: &str = "none";

/// Kills a killstreak table reference needs (before Hardline), if it is one.
pub fn streak_kills(reference: &str) -> Option<i32> {
    gamemode_iw4::killstreaks::Killstreak::from_name(reference).map(|streak| streak.kills(sim::streak_set()))
}
pub(crate) const PICKER_PAGE_SIZE: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassEditRow {
    Primary,
    Secondary,
    Lethal,
    Tactical,
    Perk1,
    Perk2,
    Perk3,
    Deathstreak,
    /// NX1's dpad-up item.
    Equipment,
    Killstreak1,
    Killstreak2,
    Killstreak3,
    /// One a class: jmod and CoD Online.
    Wildcard,
    /// Overkill's: a primary in the secondary's place.
    SecondPrimary,
    /// The second perk of a tier that a Greed gives.
    ExtraPerk1,
    ExtraPerk2,
    ExtraPerk3,
    /// What each gun wears, when it can wear a camo.
    PrimaryCamo,
    SecondaryCamo,
    /// Opens the three killstreak slots.
    Killstreaks,
}

impl ClassEditRow {
    pub const ALL: [Self; 20] = [
        Self::Primary,
        Self::PrimaryCamo,
        Self::Secondary,
        Self::SecondPrimary,
        Self::SecondaryCamo,
        Self::Lethal,
        Self::Tactical,
        Self::Equipment,
        Self::Perk1,
        Self::ExtraPerk1,
        Self::Perk2,
        Self::ExtraPerk2,
        Self::Perk3,
        Self::ExtraPerk3,
        Self::Deathstreak,
        Self::Wildcard,
        Self::Killstreaks,
        Self::Killstreak1,
        Self::Killstreak2,
        Self::Killstreak3,
    ];

    /// The rows Create a Class lists for `slot`: NX1's Equipment row and
    /// deathstreaks only in the Future Warfare edition (MW2's claymore and
    /// C4 are lethals; jmod has no deathstreaks), and what its wildcard adds
    /// or takes away.
    pub fn shown(slot: Option<&ClassSlotState>, _catalog: &ClassLoadoutCatalog) -> Vec<Self> {
        let future_warfare = diag::edition::is_future_warfare();
        Self::ALL
            .into_iter()
            .filter(|row| future_warfare || !matches!(row, Self::Equipment | Self::Deathstreak))
            .filter(|row| !future_warfare || *row != Self::Wildcard)
            .filter(|row| match slot {
                Some(slot) => slot.has_row(*row),
                None => !row.is_wildcards_own(),
            })
            // Camos open from beside their gun, the three streaks from one row.
            .filter(|row| row.list_row() == *row || *row == Self::SecondPrimary)
            .collect()
    }

    /// The row of the list this one opens from.
    pub fn list_row(self) -> Self {
        match self {
            Self::PrimaryCamo => Self::Primary,
            Self::SecondaryCamo | Self::SecondPrimary => Self::Secondary,
            Self::Killstreak1 | Self::Killstreak2 | Self::Killstreak3 => Self::Killstreaks,
            row => row,
        }
    }

    /// Where the list shows this row, or the one it opens from.
    pub fn place(self, slot: Option<&ClassSlotState>, catalog: &ClassLoadoutCatalog) -> usize {
        Self::shown(slot, catalog)
            .iter()
            .position(|row| *row == self || row.list_row() == self.list_row())
            .unwrap_or(0)
    }

    /// The Edit Camo beside a gun's row, when the gun can wear one.
    pub fn camo_row(
        self,
        slot: Option<&ClassSlotState>,
        catalog: &ClassLoadoutCatalog,
    ) -> Option<Self> {
        let row = match self {
            Self::Primary => Self::PrimaryCamo,
            Self::Secondary | Self::SecondPrimary => Self::SecondaryCamo,
            _ => return None,
        };
        (!catalog.camos(slot?.row_value(self)).is_empty()).then_some(row)
    }

    /// Rows only a wildcard brings.
    pub fn is_wildcards_own(self) -> bool {
        self == Self::SecondPrimary || self.extra_perk_tier().is_some()
    }

    /// The perk tier (from 0) a Greed's row picks from.
    pub fn extra_perk_tier(self) -> Option<usize> {
        match self {
            Self::ExtraPerk1 => Some(0),
            Self::ExtraPerk2 => Some(1),
            Self::ExtraPerk3 => Some(2),
            _ => None,
        }
    }

    /// The gun a camo row dresses.
    pub fn camo_gun(self) -> Option<Self> {
        match self {
            Self::PrimaryCamo => Some(Self::Primary),
            Self::SecondaryCamo => Some(Self::Secondary),
            _ => None,
        }
    }

    pub fn is_gun(self) -> bool {
        matches!(self, Self::Primary | Self::Secondary | Self::SecondPrimary)
    }

    /// Rows that pick a named item (perks, killstreaks) rather than a weapon.
    pub fn is_named(self) -> bool {
        self == Self::Wildcard
            || self.camo_gun().is_some()
            || self.perk_slot().is_some()
            || self.killstreak_index().is_some()
            || self == Self::Killstreaks
    }

    pub fn killstreak_index(self) -> Option<usize> {
        match self {
            Self::Killstreak1 => Some(0),
            Self::Killstreak2 => Some(1),
            Self::Killstreak3 => Some(2),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Secondary => "Secondary",
            Self::Lethal => "Lethal",
            Self::Tactical => "Tactical",
            Self::Perk1 => "Perk 1",
            Self::Perk2 => "Perk 2",
            Self::Perk3 => "Perk 3",
            Self::Deathstreak => "Deathstreak",
            Self::Equipment => "Equipment",
            Self::Killstreak1 => "Killstreak 1",
            Self::Killstreak2 => "Killstreak 2",
            Self::Killstreak3 => "Killstreak 3",
            Self::Wildcard => "Wildcard",
            Self::SecondPrimary => "Second Primary",
            Self::ExtraPerk1 => "Perk 1 Greed",
            Self::ExtraPerk2 => "Perk 2 Greed",
            Self::ExtraPerk3 => "Perk 3 Greed",
            Self::PrimaryCamo => "Primary Camo",
            Self::SecondaryCamo => "Secondary Camo",
            Self::Killstreaks => "Killstreaks",
        }
    }

    pub fn loc_key(self) -> &'static str {
        match self {
            Self::Primary => "@MENU_PRIMARY_CAPS",
            Self::Secondary => "@MENU_SECONDARY_CAPS",
            Self::Lethal => "@MENU_EQUIPMENT_CAPS",
            Self::Tactical => "@MENU_SPECIAL_GRENADE_CAPS",
            Self::Perk1 => "@MENU_PERK1_CAPS",
            Self::Perk2 => "@MENU_PERK2_CAPS",
            Self::Perk3 => "@MENU_PERK3_CAPS",
            Self::Deathstreak => "@MENU_DEATHSTREAK_CAPS",
            Self::Equipment => "@MENU_EQUIPMENT_CAPS",
            Self::Killstreak1 | Self::Killstreak2 | Self::Killstreak3 => "@MPUI_KILLSTREAK_REWARDS",
            Self::Wildcard => "@jmod_wildcard",
            Self::SecondPrimary => "@jmod_second_primary",
            Self::ExtraPerk1 => "@jmod_codol_perk:wildcard_perk1_greed",
            Self::ExtraPerk2 => "@jmod_codol_perk:wildcard_perk2_greed",
            Self::ExtraPerk3 => "@jmod_codol_perk:wildcard_perk3_greed",
            Self::PrimaryCamo => "@jmod_primary_camo",
            Self::SecondaryCamo => "@jmod_secondary_camo",
            Self::Killstreaks => "@jmod_killstreaks",
        }
    }

    pub fn perk_slot(self) -> Option<assets::CacPerkSlot> {
        Some(match self {
            Self::Perk1 | Self::ExtraPerk1 => assets::CacPerkSlot::Perk1,
            Self::Perk2 | Self::ExtraPerk2 => assets::CacPerkSlot::Perk2,
            Self::Perk3 | Self::ExtraPerk3 => assets::CacPerkSlot::Perk3,
            Self::Deathstreak => assets::CacPerkSlot::Deathstreak,
            _ => return None,
        })
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::Primary,
            1 => Self::Secondary,
            2 => Self::Lethal,
            3 => Self::Tactical,
            4 => Self::Perk1,
            5 => Self::Perk2,
            6 => Self::Perk3,
            7 => Self::Deathstreak,
            8 => Self::Equipment,
            9 => Self::Killstreak1,
            10 => Self::Killstreak2,
            11 => Self::Killstreak3,
            12 => Self::Wildcard,
            13 => Self::SecondPrimary,
            14 => Self::ExtraPerk1,
            15 => Self::ExtraPerk2,
            16 => Self::ExtraPerk3,
            17 => Self::PrimaryCamo,
            18 => Self::SecondaryCamo,
            19 => Self::Killstreaks,
            _ => return None,
        })
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct ClassLoadoutCatalog {
    pub revision: u64,
    pub primary: Vec<frame::CacWeaponOffer>,
    pub secondary: Vec<frame::CacWeaponOffer>,
    pub lethal: Vec<frame::CacWeaponOffer>,
    pub tactical: Vec<frame::CacWeaponOffer>,
    pub equipment: Vec<frame::CacWeaponOffer>,
    pub perks: [Vec<String>; 3],
    pub deathstreak: Vec<String>,
    pub excluded: Vec<(String, String)>,
    pub previews: std::collections::BTreeMap<String, assets::CacWeaponPreview>,
    pub resolver: CatalogResolver,
    /// Games whose folder the launcher's Games tab switched off.
    pub switched_off: Vec<assets::AssetNamespace>,
    /// Every installed game's weapons are in; until then the menu holds
    /// MW2's built-in roster and other games read as loading.
    pub loaded: bool,
}

/// The games the weapon pickers list, in order: MW2 first, then the rest in
/// release order. Future Warfare's edition lists only its own guns, CoD
/// Online's its own guns and MW2's grenades and equipment
/// (`picker_games_for`).
pub fn picker_games() -> &'static [assets::AssetNamespace] {
    use assets::AssetNamespace as N;
    if diag::edition::is_future_warfare() {
        &[N::Nx1]
    } else if diag::edition::is_cod_online() {
        &[N::Codol, N::Iw4]
    } else {
        &[N::Iw4, N::Iw3, N::T4, N::T5, N::Iw5, N::T6, N::Codol, N::Nx1]
    }
}

/// The games one row's picker lists. CoD Online's edition offers only its
/// own guns; its grenades and equipment are MW2's, as every other game's
/// are (other games' offhand items do not work in a match yet).
pub fn picker_games_for(row: ClassEditRow) -> &'static [assets::AssetNamespace] {
    use assets::AssetNamespace as N;
    let camos = row.camo_gun().is_some();
    if !diag::edition::is_cod_online() {
        // WaW has no camos of its own.
        return if camos {
            &[N::Iw4, N::Iw3, N::T5, N::Iw5, N::T6, N::Codol]
        } else {
            picker_games()
        };
    }
    match row {
        row if row.is_gun() || camos => &[N::Codol],
        _ => &[N::Iw4],
    }
}

/// Whether the camo saved as `reference` belongs to `game`.
fn camo_is_from(reference: &str, game: assets::AssetNamespace) -> bool {
    reference
        .split_once(':')
        .is_some_and(|(namespace, _)| namespace == game.as_str())
}

/// Whether this edition offers `key` as a primary or secondary gun: CoD
/// Online's offers only its own.
pub fn gun_offered(key: &str) -> bool {
    !diag::edition::is_cod_online() || key.starts_with("codol:")
}

pub fn game_title(namespace: assets::AssetNamespace) -> &'static str {
    use assets::AssetNamespace as N;
    match namespace {
        N::Iw4 => "MODERN WARFARE 2",
        N::Iw3 => "CALL OF DUTY 4",
        N::T4 => "WORLD AT WAR",
        N::T5 => "BLACK OPS",
        N::Iw5 => "MODERN WARFARE 3",
        N::T6 => "BLACK OPS II",
        N::Nx1 => "FUTURE WARFARE",
        N::Codol => "CALL OF DUTY ONLINE",
    }
}

/// The short tag the class card puts after a weapon's name.
pub fn game_tag(namespace: assets::AssetNamespace) -> &'static str {
    use assets::AssetNamespace as N;
    match namespace {
        N::Iw4 => "MW2",
        N::Iw3 => "COD4",
        N::T4 => "WAW",
        N::T5 => "BO1",
        N::Iw5 => "MW3",
        N::T6 => "BO2",
        N::Nx1 => "FW",
        N::Codol => "CODOL",
    }
}

/// One game in a weapon picker's first level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerGame {
    pub namespace: assets::AssetNamespace,
    /// Weapons this game offers for the slot.
    pub count: usize,
    /// Why the game cannot be opened, when it cannot.
    pub unavailable: Option<&'static str>,
}

/// Which list a weapon picker shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerLevel {
    Games,
    Categories(assets::AssetNamespace),
    Items,
}

impl Default for ClassLoadoutCatalog {
    fn default() -> Self {
        let guns = |row| {
            retail_cac_roster(row)
                .iter()
                .map(|value| frame::CacWeaponOffer {
                    key: format!("iw4:weapon/{value}"),
                    item_group: assets::iw4_fallback_item_group(value).map(str::to_owned),
                    attachments: Vec::new(),
                })
                .collect()
        };
        let collect = |row| {
            retail_cac_roster(row)
                .iter()
                .map(|value| (*value).to_owned())
                .collect()
        };
        Self {
            revision: 0,
            primary: guns(ClassEditRow::Primary),
            secondary: guns(ClassEditRow::Secondary),
            lethal: guns(ClassEditRow::Lethal),
            tactical: guns(ClassEditRow::Tactical),
            equipment: guns(ClassEditRow::Equipment),
            perks: [
                collect(ClassEditRow::Perk1),
                collect(ClassEditRow::Perk2),
                collect(ClassEditRow::Perk3),
            ],
            deathstreak: collect(ClassEditRow::Deathstreak),
            excluded: Vec::new(),
            previews: std::collections::BTreeMap::new(),
            resolver: CatalogResolver::default(),
            switched_off: Vec::new(),
            loaded: false,
        }
    }
}

/// Other games' offhand items Create a Class offers beside MW2's: only those
/// tested to do their job in game. BO2's tomahawk kills on impact like the
/// throwing knife. Left out (2026-12-04 tests): the molotov, BO2 EMP, shock
/// charge, Nova 6, the decoy and WaW's gas and signal flare have no effect
/// of their own here (the last two only blast-kill), and MW3's EMP grenade
/// panics on its first bounce (no bounce coefficients). CoD Online's Bouncing
/// Betty, Nova Gas, EMP Grenade and Scrambler do work (`sim::tacticals`).
pub const OFFHAND_EXTRAS: &[&str] = &[
    "t6:weapon/hatchet_mp",
    "codol:weapon/bouncingbetty_mp",
    "codol:weapon/tabun_gas_mp",
    "codol:weapon/emp_grenade_mp",
    "codol:weapon/scrambler_mp",
    // `sim::strange_bombs`
    "t5:weapon/zombie_cymbal_monkey_mp",
    "t5:weapon/zombie_black_hole_bomb_mp",
    "t5:weapon/zombie_nesting_dolls_mp",
    "t5:weapon/zombie_quantum_bomb_mp",
];

/// Whether a lethal or tactical item is offered: MW2's own or an extra.
pub fn offhand_offered(key: &str) -> bool {
    key.starts_with("iw4:") || OFFHAND_EXTRAS.contains(&key)
}

/// A saved lethal from another game, as MW2's by kind: sticky grenades
/// become semtex, mines the claymore, satchels C4, thrown blades the
/// throwing knife, anything else the frag. Offered and empty values pass.
pub fn mw2_lethal(key: &str) -> String {
    let Some((_, name)) = key.split_once(":weapon/") else {
        return key.to_owned();
    };
    if offhand_offered(key) {
        return key.to_owned();
    }
    let name = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let mw2 = if has(&["semtex", "sticky"]) {
        "semtex_mp"
    } else if has(&["claymore", "bouncingbetty", "betty"]) {
        "claymore_mp"
    } else if has(&["c4", "satchel"]) {
        "c4_mp"
    } else if has(&["knife", "hatchet", "tomahawk"]) {
        "throwingknife_mp"
    } else {
        "frag_grenade_mp"
    };
    format!("iw4:weapon/{mw2}")
}

/// A saved special grenade from another game, as MW2's by kind: stun-like
/// items (concussion, shock charge, EMP, gas) become the stun grenade,
/// smokes the smoke grenade, anything else the flashbang. MW2's own and
/// empty values pass unchanged.
pub fn mw2_tactical(key: &str) -> String {
    let Some((namespace, name)) = key.split_once(":weapon/") else {
        return key.to_owned();
    };
    if namespace == "iw4" || key.is_empty() || offhand_offered(key) {
        return key.to_owned();
    }
    let name = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let mw2 = if has(&["smoke", "willy_pete"]) {
        "smoke_grenade_mp"
    } else if has(&["concussion", "stun", "proximity", "emp", "tabun", "gas"]) {
        "concussion_grenade_mp"
    } else {
        "flash_grenade_mp"
    };
    format!("iw4:weapon/{mw2}")
}

impl ClassLoadoutCatalog {
    pub fn from_weapon_registry(registry: std::sync::Arc<assets::WeaponRegistry>) -> Self {
        let families = registry.weapon_families();
        if families.families().is_empty() {
            return Self::default();
        }
        let mut catalog = Self::default();
        catalog.primary.clear();
        catalog.secondary.clear();
        catalog.lethal.clear();
        catalog.tactical.clear();
        // NX1's own attachment icons come with its weapon HUD images.
        let image = |namespace: assets::AssetNamespace, name: &str| match namespace {
            assets::AssetNamespace::Nx1 if !name.is_empty() => format!("nx1/{name}"),
            _ => name.to_owned(),
        };
        for family in families.offered() {
            let key = family.key.asset_key();
            catalog.previews.insert(
                key.clone(),
                assets::CacWeaponPreview {
                    reference: family.key.base.clone(),
                    // COD4 and WaW name their guns in their own strings.
                    name_key: match family.key.namespace {
                        assets::AssetNamespace::Codol
                            if assets::codol_gun_caption(&family.key.base).is_some() =>
                        {
                            format!("@jmod_codol_gun:{}", family.key.base)
                        }
                        assets::AssetNamespace::Iw3 | assets::AssetNamespace::T4 => {
                            format!("@{}", family.name_key())
                        }
                        _ => format!("@{}", family.display_key.trim_start_matches('@')),
                    },
                    // COD4 and WaW pictures resolve once every material
                    // is in.
                    image: match (family.key.namespace, family.base) {
                        // COD4's own Create a Class pictures, not its HUD outlines.
                        (assets::AssetNamespace::Iw3, _)
                            if crate::class_icons::cod4_cac_picture(&family.key.base).is_some() =>
                        {
                            let picture = crate::class_icons::cod4_cac_picture(&family.key.base);
                            format!("iw3:material/{}", picture.unwrap_or_default())
                        }
                        (assets::AssetNamespace::Iw3 | assets::AssetNamespace::T4, Some(id)) => {
                            registry.menu_icon_of(id).map_or_else(
                                || family.image.clone(),
                                |image| {
                                    format!("{}:material/{image}", family.key.namespace.as_str())
                                },
                            )
                        }
                        _ => family.image.clone(),
                    },
                    ..Default::default()
                },
            );
            for choice in &family.attachments {
                catalog.previews.insert(
                    attachment_preview_key(&key, &choice.name),
                    assets::CacWeaponPreview {
                        reference: choice.name.clone(),
                        name_key: if family.key.namespace == assets::AssetNamespace::Codol {
                            format!("@jmod_codol_part:{}", choice.name)
                        } else {
                            format!("@{}", choice.caption_key)
                        },
                        image: image(family.key.namespace, &choice.icon),
                        desc_key: format!("@{}", choice.desc_key),
                        bars: Vec::new(),
                    },
                );
            }
            let offer = frame::CacWeaponOffer {
                key,
                item_group: Some(family.cac_item_group()),
                attachments: family
                    .attachments
                    .iter()
                    .map(|choice| choice.name.clone())
                    .collect(),
            };
            match family.slot {
                assets::FamilySlot::Primary => catalog.primary.push(offer),
                assets::FamilySlot::Secondary => catalog.secondary.push(offer),
                assets::FamilySlot::Lethal => catalog.lethal.push(offer),
                assets::FamilySlot::Tactical => catalog.tactical.push(offer),
                assets::FamilySlot::Other => {}
            }
        }
        // Lethal and tactical rows offer MW2's items plus the few other-game
        // extras that work in game (`OFFHAND_EXTRAS`); saved classes holding
        // anything else become MW2's (`mw2_lethal`, `mw2_tactical`).
        catalog.lethal.retain(|offer| offhand_offered(&offer.key));
        catalog.tactical.retain(|offer| offhand_offered(&offer.key));
        catalog.primary.retain(|offer| gun_offered(&offer.key));
        catalog.secondary.retain(|offer| gun_offered(&offer.key));
        catalog.excluded = families.excluded().to_vec();
        catalog.resolver = CatalogResolver(Some(registry));
        catalog
    }

    pub fn with_weapon_tables(
        mut self,
        tables: &[(assets::AssetNamespace, assets::CapturedStringTable)],
    ) -> Self {
        for (namespace, table) in tables {
            if !assets::is_stats_table_name(&table.name) {
                continue;
            }
            for (key, preview) in &mut self.previews {
                if assets::AssetKey::parse(key).is_ok_and(|key| key.namespace == *namespace)
                    && let Some(mut authored) = assets::weapon_preview(table, key)
                {
                    if authored.image.is_empty() {
                        authored.image = std::mem::take(&mut preview.image);
                    }
                    *preview = authored;
                }
            }
        }
        self
    }

    pub fn options(&self, row: ClassEditRow) -> Vec<String> {
        match row {
            ClassEditRow::Primary | ClassEditRow::SecondPrimary => {
                self.primary.iter().map(|o| o.key.clone()).collect()
            }
            ClassEditRow::Secondary => self.secondary.iter().map(|o| o.key.clone()).collect(),
            ClassEditRow::Lethal => self.lethal.iter().map(|o| o.key.clone()).collect(),
            ClassEditRow::Tactical => self.tactical.iter().map(|o| o.key.clone()).collect(),
            ClassEditRow::Perk1 | ClassEditRow::ExtraPerk1 => self.perks[0].clone(),
            ClassEditRow::Perk2 | ClassEditRow::ExtraPerk2 => self.perks[1].clone(),
            ClassEditRow::Perk3 | ClassEditRow::ExtraPerk3 => self.perks[2].clone(),
            ClassEditRow::Deathstreak => self.deathstreak.clone(),
            ClassEditRow::Wildcard => std::iter::once(NO_PERK)
                .chain(assets::codol_slot_references(assets::CodolPerkSlot::Wildcard))
                .map(str::to_owned)
                .collect(),
            ClassEditRow::Equipment => self.equipment.iter().map(|o| o.key.clone()).collect(),
            // The gun decides these: see `camos`.
            ClassEditRow::PrimaryCamo | ClassEditRow::SecondaryCamo => Vec::new(),
            ClassEditRow::Killstreaks => STREAK_SLOTS.map(str::to_owned).to_vec(),
            ClassEditRow::Killstreak1 | ClassEditRow::Killstreak2 | ClassEditRow::Killstreak3 => {
                // Future Warfare offers NX1's killstreak table; jmod MW2's
                // full set and CoD Online its own.
                let fw = diag::edition::is_future_warfare();
                let mut names: Vec<String> = if fw {
                    assets::nx1_slot_references(assets::Nx1CacSlot::Killstreak)
                        .map(str::to_owned)
                        .collect()
                } else {
                    std::iter::once(NO_STREAK)
                        .chain(
                            gamemode_iw4::killstreaks::Killstreak::offered(sim::streak_set())
                                .iter()
                                .map(|streak| streak.name()),
                        )
                        .map(str::to_owned)
                        .collect()
                };
                // "None" first, then fewest kills first.
                names.sort_by_key(|name| streak_kills(name).unwrap_or(0));
                names
            }
        }
    }

    /// What `weapon` can wear, by class reference and without the "none".
    pub fn camos(&self, weapon: &str) -> Vec<String> {
        let Some(registry) = self.resolver.0.as_deref() else {
            return Vec::new();
        };
        let Some(base) = assets::FamilyKey::parse(weapon)
            .and_then(|key| registry.weapon_families().family(&key)?.base)
        else {
            return Vec::new();
        };
        registry
            .camos_for(base)
            .into_iter()
            .map(|(game, camo)| camo.reference(game))
            .collect()
    }

    fn offers(&self, row: ClassEditRow) -> &[frame::CacWeaponOffer] {
        match row {
            ClassEditRow::Primary | ClassEditRow::SecondPrimary => &self.primary,
            ClassEditRow::Secondary => &self.secondary,
            ClassEditRow::Lethal => &self.lethal,
            ClassEditRow::Tactical => &self.tactical,
            ClassEditRow::Equipment => &self.equipment,
            ClassEditRow::Perk1
            | ClassEditRow::Perk2
            | ClassEditRow::Perk3
            | ClassEditRow::Deathstreak
            | ClassEditRow::Killstreak1
            | ClassEditRow::Killstreak2
            | ClassEditRow::Killstreak3
            | ClassEditRow::Wildcard
            | ClassEditRow::ExtraPerk1
            | ClassEditRow::ExtraPerk2
            | ClassEditRow::ExtraPerk3
            | ClassEditRow::PrimaryCamo
            | ClassEditRow::SecondaryCamo
            | ClassEditRow::Killstreaks => &[],
        }
    }

    pub fn with_perk_table(mut self, table: &assets::CapturedStringTable) -> Self {
        let rows = assets::perk_rows(table);
        if rows.is_empty() {
            return self;
        }
        let of_slot = |slot: assets::CacPerkSlot| -> Vec<String> {
            rows.iter()
                .filter(|row| row.reference == NO_PERK || row.slot == slot)
                .map(|row| row.reference.clone())
                .collect()
        };
        self.perks = [
            of_slot(assets::CacPerkSlot::Perk1),
            of_slot(assets::CacPerkSlot::Perk2),
            of_slot(assets::CacPerkSlot::Perk3),
        ];
        self.deathstreak = of_slot(assets::CacPerkSlot::Deathstreak);
        self
    }

    /// NX1's MW3-style perk tiers and deathstreaks in place of MW2's.
    pub fn with_nx1_perks(mut self) -> Self {
        let of_slot = |slot: assets::Nx1CacSlot| -> Vec<String> {
            std::iter::once(NO_PERK)
                .chain(assets::nx1_slot_references(slot))
                .map(str::to_owned)
                .collect()
        };
        self.perks = [
            of_slot(assets::Nx1CacSlot::Perk1),
            of_slot(assets::Nx1CacSlot::Perk2),
            of_slot(assets::Nx1CacSlot::Perk3),
        ];
        self.deathstreak = of_slot(assets::Nx1CacSlot::Deathstreak);
        // Claymore, C4 and the insertion move from the grenade slots to the
        // equipment slot.
        let equipment: Vec<&str> =
            assets::nx1_slot_references(assets::Nx1CacSlot::Equipment).collect();
        let is_equipment = |offer: &frame::CacWeaponOffer| {
            equipment
                .iter()
                .any(|name| offer.key.rsplit('/').next() == Some(*name))
        };
        self.lethal.retain(|offer| !is_equipment(offer));
        self.tactical.retain(|offer| !is_equipment(offer));
        self.equipment = equipment
            .iter()
            .map(|name| frame::CacWeaponOffer {
                key: format!("iw4:weapon/{name}"),
                item_group: None,
                attachments: Vec::new(),
            })
            .collect();
        self
    }

    /// CoD Online's perk tiers in place of MW2's.
    pub fn with_codol_perks(mut self) -> Self {
        use assets::CodolPerkSlot::{Perk1, Perk2, Perk3};
        self.perks = [Perk1, Perk2, Perk3].map(|slot| {
            std::iter::once(NO_PERK)
                .chain(assets::codol_slot_references(slot))
                .map(str::to_owned)
                .collect()
        });
        self
    }

    /// Rows whose weapons are filed by weapon type under each game.
    pub fn has_categories(row: ClassEditRow) -> bool {
        row.is_gun()
    }

    fn offer_category(offer: &frame::CacWeaponOffer) -> Option<assets::CacAuthoredCategory> {
        offer
            .item_group
            .as_deref()
            .and_then(assets::cac_category_from_item_group)
    }

    /// Whether an offer from `owner` is filed under the game `game`. Future
    /// Warfare runs on MW2's grenades and equipment, so its edition files
    /// those MW2 items under it; its guns are its own.
    fn files_under(
        row: ClassEditRow,
        owner: assets::AssetNamespace,
        game: assets::AssetNamespace,
    ) -> bool {
        owner == game
            || (diag::edition::is_future_warfare()
                && game == assets::AssetNamespace::Nx1
                && owner == assets::AssetNamespace::Iw4
                && !Self::has_categories(row))
    }

    /// Offers the picker lists for `row` from `namespace`.
    fn offers_in(
        &self,
        row: ClassEditRow,
        namespace: assets::AssetNamespace,
    ) -> impl Iterator<Item = &frame::CacWeaponOffer> {
        self.offers(row).iter().filter(move |offer| {
            assets::AssetKey::parse(&offer.key)
                .is_ok_and(|key| Self::files_under(row, key.namespace, namespace))
                && (!Self::has_categories(row) || Self::offer_category(offer).is_some())
        })
    }

    fn installed(&self, namespace: assets::AssetNamespace) -> bool {
        [
            &self.primary,
            &self.secondary,
            &self.lethal,
            &self.tactical,
            &self.equipment,
        ]
        .into_iter()
        .flatten()
        .any(|offer| {
            assets::AssetKey::parse(&offer.key).is_ok_and(|key| key.namespace == namespace)
        })
    }

    /// The picker's first level: every game, greyed with a reason when it
    /// has nothing for this slot.
    /// The games `row`'s picker lists. A camo row counts the camos `gun`
    /// can wear.
    pub fn games_for(&self, row: ClassEditRow, gun: Option<&str>) -> Vec<PickerGame> {
        let camos = gun.map(|gun| self.camos(gun));
        picker_games_for(row)
            .iter()
            .map(|&namespace| {
                let count = match &camos {
                    Some(camos) => camos.iter().filter(|camo| camo_is_from(camo, namespace)).count(),
                    None => self.offers_in(row, namespace).count(),
                };
                // jmod reads CoD Online's camos without its guns.
                let unavailable = if count == 0 && !self.installed(namespace) {
                    Some(if !self.loaded {
                        "LOADING WEAPONS..."
                    } else if self.switched_off.contains(&namespace) {
                        "SWITCHED OFF IN LAUNCHER"
                    } else {
                        "NOT INSTALLED"
                    })
                } else if count == 0 {
                    Some("NONE FOR THIS SLOT")
                } else {
                    None
                };
                PickerGame {
                    namespace,
                    count,
                    unavailable,
                }
            })
            .collect()
    }

    /// The one game with anything for this slot, when only one has: the
    /// picker opens straight on it.
    pub fn sole_game(
        &self,
        row: ClassEditRow,
        gun: Option<&str>,
    ) -> Option<assets::AssetNamespace> {
        let mut open = self
            .games_for(row, gun)
            .into_iter()
            .filter(|game| game.unavailable.is_none());
        match (open.next(), open.next()) {
            (Some(game), None) => Some(game.namespace),
            _ => None,
        }
    }

    /// One game's weapon types for a gun row.
    pub fn categories_in(
        &self,
        row: ClassEditRow,
        namespace: assets::AssetNamespace,
    ) -> Vec<ClassPickerFolder> {
        let mut folders: Vec<ClassPickerFolder> = Vec::new();
        for offer in self.offers_in(row, namespace) {
            let folder = ClassPickerFolder {
                namespace,
                category: if Self::has_categories(row) {
                    Self::offer_category(offer)
                } else {
                    None
                },
            };
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        folders.sort_by_key(|folder| folder.category);
        folders
    }

    pub fn keys_in_category(&self, row: ClassEditRow, folder: ClassPickerFolder) -> Vec<String> {
        self.offers(row)
            .iter()
            .filter(|offer| {
                assets::AssetKey::parse(&offer.key)
                    .is_ok_and(|key| Self::files_under(row, key.namespace, folder.namespace))
                    && folder
                        .category
                        .is_none_or(|category| Self::offer_category(offer) == Some(category))
            })
            .map(|offer| offer.key.clone())
            .collect()
    }

    pub fn uses_categories(row: ClassEditRow) -> bool {
        !row.is_named() || row.camo_gun().is_some()
    }

    pub fn attachments(&self, row: ClassEditRow, weapon: &str) -> &[String] {
        self.offers(row)
            .iter()
            // Overkill's class may still hold its old secondary.
            .chain(row.is_gun().then_some(&self.secondary).into_iter().flatten())
            .find(|offer| offer.key == weapon)
            .map(|offer| offer.attachments.as_slice())
            .unwrap_or(&[])
    }

    pub fn check_attachments(
        &self,
        row: ClassEditRow,
        weapon: &str,
        attachments: &[String],
        rules: assets::LoadoutRules,
    ) -> Result<(), assets::ConfigurationRefusal> {
        if let Some(registry) = self.resolver.0.as_deref() {
            let family = assets::FamilyKey::parse(weapon)
                .ok_or_else(|| assets::ConfigurationRefusal::UnknownFamily(weapon.to_owned()))?;
            return registry
                .resolve_configuration(&assets::WeaponSelection::with(family, attachments), rules)
                .map(|_| ());
        }
        let rules = match assets::FamilyKey::parse(weapon) {
            Some(family) => rules.for_namespace(family.namespace),
            None => rules,
        };
        let offered = self.attachments(row, weapon);
        if let Some(name) = attachments.iter().find(|name| !offered.contains(name)) {
            return Err(assets::ConfigurationRefusal::NotOffered(name.clone()));
        }
        if attachments.len() > rules.max_attachments {
            return Err(assets::ConfigurationRefusal::RuleRestricted(format!(
                "at most {} attachments",
                rules.max_attachments
            )));
        }
        Ok(())
    }
}

pub fn attachment_preview_key(weapon: &str, attachment: &str) -> String {
    format!("{weapon}+{attachment}")
}

#[derive(Clone, Default)]
pub struct CatalogResolver(pub Option<std::sync::Arc<assets::WeaponRegistry>>);

impl PartialEq for CatalogResolver {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Eq for CatalogResolver {}

impl std::fmt::Debug for CatalogResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Some(_) => "CatalogResolver(registry)",
            None => "CatalogResolver(none)",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassSlotState {
    pub name: String,
    pub primary: String,
    pub primary_attachments: Vec<String>,
    pub secondary: String,
    pub secondary_attachments: Vec<String>,
    pub lethal: String,
    pub tactical: String,
    pub equipment: String,
    /// Killstreak table references ("none" for an empty slot).
    pub killstreaks: [String; 3],
    pub perk1: String,
    pub perk2: String,
    pub perk3: String,
    pub deathstreak: String,
    /// The wildcard (`wildcard_*`), or [`NO_PERK`].
    pub wildcard: String,
    /// The second perk a Greed wildcard gives, or [`NO_PERK`].
    pub extra_perk: String,
    /// What the primary and the secondary wear (`iw4:camo/desert`), or
    /// `assets::NO_CAMO`.
    pub camos: [String; 2],

    pub lock_reason: Option<String>,
}

impl ClassSlotState {
    /// Slot `index`'s default class: its preset, or past the presets a copy
    /// of one named "Custom Class N".
    pub fn default_for(index: usize) -> Self {
        let presets = default_presets();
        if let Some(preset) = presets.get(index) {
            return Self::from_preset(preset);
        }
        let mut slot = Self::from_preset(&presets[index % presets.len()]);
        slot.name = format!("Custom Class {}", index + 1);
        slot
    }

    pub fn from_preset(preset: &crate::ClassPreset) -> Self {
        let perk = |i: usize| {
            preset
                .perks
                .get(i)
                .map(|p| p.reference.to_owned())
                .unwrap_or_else(|| NO_PERK.to_owned())
        };
        Self {
            name: preset.name.to_owned(),
            primary: preset.primary.to_owned(),
            primary_attachments: preset
                .primary_attachments
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            secondary: preset.secondary.to_owned(),
            secondary_attachments: preset
                .secondary_attachments
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            lethal: preset.lethal.to_owned(),
            tactical: preset.tactical.to_owned(),
            equipment: preset.equipment.to_owned(),
            killstreaks: std::array::from_fn(|_| NO_STREAK.to_owned()),
            perk1: perk(0),
            perk2: perk(1),
            perk3: perk(2),
            // jmod has no deathstreaks; Future Warfare keeps NX1's.
            deathstreak: if diag::edition::is_future_warfare() {
                preset.deathstreak.to_owned()
            } else {
                NO_PERK.to_owned()
            },
            wildcard: NO_PERK.to_owned(),
            extra_perk: NO_PERK.to_owned(),
            camos: [assets::NO_CAMO; 2].map(str::to_owned),
            lock_reason: None,
        }
    }

    pub fn row_value(&self, row: ClassEditRow) -> &str {
        match row {
            ClassEditRow::Primary => &self.primary,
            ClassEditRow::Secondary | ClassEditRow::SecondPrimary => &self.secondary,
            ClassEditRow::Lethal => &self.lethal,
            ClassEditRow::Tactical => &self.tactical,
            ClassEditRow::Perk1 => &self.perk1,
            ClassEditRow::Perk2 => &self.perk2,
            ClassEditRow::Perk3 => &self.perk3,
            ClassEditRow::Deathstreak => &self.deathstreak,
            ClassEditRow::Equipment => &self.equipment,
            ClassEditRow::Killstreak1 => &self.killstreaks[0],
            ClassEditRow::Killstreak2 => &self.killstreaks[1],
            ClassEditRow::Killstreak3 => &self.killstreaks[2],
            ClassEditRow::Wildcard => &self.wildcard,
            ClassEditRow::ExtraPerk1 | ClassEditRow::ExtraPerk2 | ClassEditRow::ExtraPerk3 => {
                &self.extra_perk
            }
            ClassEditRow::PrimaryCamo => &self.camos[0],
            ClassEditRow::SecondaryCamo => &self.camos[1],
            ClassEditRow::Killstreaks => NO_STREAK,
        }
    }

    /// What fits on the class's primary, or its secondary.
    pub fn loadout_rules(&self, secondary: bool) -> assets::LoadoutRules {
        assets::LoadoutRules::for_gun(
            [&self.perk1, &self.perk2, &self.perk3, &self.extra_perk].map(String::as_str),
            &self.wildcard,
            secondary,
        )
    }

    pub fn has_overkill(&self) -> bool {
        self.wildcard == "wildcard_overkill"
    }

    /// The perk tier (from 0) the class's Greed doubles.
    pub fn greed_tier(&self) -> Option<usize> {
        match self.wildcard.as_str() {
            "wildcard_perk1_greed" => Some(0),
            "wildcard_perk2_greed" => Some(1),
            "wildcard_perk3_greed" => Some(2),
            _ => None,
        }
    }

    /// Danger Close and Tactician each take the other grenade slot. The pick
    /// in it is kept for when the wildcard goes.
    pub fn has_lethal(&self) -> bool {
        self.wildcard != "wildcard_tactician"
    }

    pub fn has_tactical(&self) -> bool {
        self.wildcard != "wildcard_danger_close"
    }

    /// Whether the class has `row`, as its wildcard leaves it.
    pub fn has_row(&self, row: ClassEditRow) -> bool {
        match row {
            ClassEditRow::Secondary => !self.has_overkill(),
            ClassEditRow::SecondPrimary => self.has_overkill(),
            ClassEditRow::Lethal => self.has_lethal(),
            ClassEditRow::Tactical => self.has_tactical(),
            _ => row
                .extra_perk_tier()
                .is_none_or(|tier| self.greed_tier() == Some(tier)),
        }
    }

    /// Drops what the class's wildcard and perks no longer allow after one
    /// of them changed: a Greed's perk, Overkill's second primary (back to
    /// slot `index`'s default secondary) and attachments past the limit.
    fn settle(&mut self, catalog: &ClassLoadoutCatalog, index: usize) {
        let own = [&self.perk1, &self.perk2, &self.perk3];
        let kept = self.greed_tier().is_some_and(|tier| {
            catalog.perks[tier].contains(&self.extra_perk) && *own[tier] != self.extra_perk
        });
        if !kept {
            self.extra_perk = NO_PERK.to_owned();
        }
        if !self.has_overkill() && catalog.primary.iter().any(|gun| gun.key == self.secondary) {
            let default = Self::default_for(index);
            self.secondary = default.secondary;
            self.secondary_attachments = default.secondary_attachments;
            self.camos[1] = default.camos[1].clone();
        }
        for secondary in [false, true] {
            let rules = self.loadout_rules(secondary);
            let (row, weapon, attachments) = if secondary {
                (ClassEditRow::Secondary, &self.secondary, &mut self.secondary_attachments)
            } else {
                (ClassEditRow::Primary, &self.primary, &mut self.primary_attachments)
            };
            while !attachments.is_empty()
                && matches!(
                    catalog.check_attachments(row, weapon, attachments, rules),
                    Err(assets::ConfigurationRefusal::RuleRestricted(_))
                )
            {
                attachments.pop();
            }
        }
    }

    pub fn set_row(&mut self, row: ClassEditRow, value: String) {
        match row {
            ClassEditRow::Primary => {
                if self.primary != value {
                    self.primary = value;
                    self.primary_attachments.clear();
                    self.camos[0] = assets::NO_CAMO.to_owned();
                }
            }
            ClassEditRow::Secondary | ClassEditRow::SecondPrimary => {
                if self.secondary != value {
                    self.secondary = value;
                    self.secondary_attachments.clear();
                    self.camos[1] = assets::NO_CAMO.to_owned();
                }
            }
            ClassEditRow::Lethal => self.lethal = value,
            ClassEditRow::Tactical => self.tactical = value,
            ClassEditRow::Perk1 => self.perk1 = value,
            ClassEditRow::Perk2 => self.perk2 = value,
            ClassEditRow::Perk3 => self.perk3 = value,
            ClassEditRow::Deathstreak => self.deathstreak = value,
            ClassEditRow::Equipment => self.equipment = value,
            ClassEditRow::Killstreak1 => self.killstreaks[0] = value,
            ClassEditRow::Killstreak2 => self.killstreaks[1] = value,
            ClassEditRow::Killstreak3 => self.killstreaks[2] = value,
            ClassEditRow::Wildcard => self.wildcard = value,
            ClassEditRow::ExtraPerk1 | ClassEditRow::ExtraPerk2 | ClassEditRow::ExtraPerk3 => {
                self.extra_perk = value;
            }
            ClassEditRow::PrimaryCamo => self.camos[0] = value,
            ClassEditRow::SecondaryCamo => self.camos[1] = value,
            ClassEditRow::Killstreaks => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassPickerFolder {
    pub namespace: assets::AssetNamespace,
    pub category: Option<assets::CacAuthoredCategory>,
}

impl ClassPickerFolder {
    pub fn slug(self) -> String {
        match self.category {
            Some(category) => format!("{}:{}", self.namespace.as_str(), category.slug()),
            None => self.namespace.as_str().to_owned(),
        }
    }
}

#[derive(Resource, Clone, Debug)]
pub struct ClassSetupScratch {
    pub selected: usize,

    pub summary_active: bool,
    pub editing: Option<ClassEditRow>,

    pub editing_attachment: Option<ClassEditRow>,

    /// The game opened in the picker's first level.
    pub picker_game: Option<assets::AssetNamespace>,
    pub picker_category: Option<ClassPickerFolder>,
    pub picker_page: usize,

    pub rename_buffer: Option<String>,
    /// The Appearance menu's state while it is open (its own screen).
    pub appearance: Option<crate::appearance::AppearanceEdit>,
    /// The outfit every class wears, as keys for Allies, Axis and FFA /
    /// Sandbox (`outfits::Side::ALL` order); empty wears the native soldier.
    pub look: [String; 4],
    /// The Appearance preview stays still unless turned by hand.
    pub look_still: bool,
    pub slots: Vec<ClassSlotState>,
    /// The class COPY CLASS took, for PASTE CLASS.
    pub clipboard: Option<ClassSlotState>,

    pub revision: u64,
}

/// How many custom classes Create a Class offers (console prestige count).
pub const CLASS_SLOT_COUNT: usize = 10;

/// The default classes, one per slot: the presets, then copies of them
/// named "Custom Class N".
pub fn default_slots() -> Vec<ClassSlotState> {
    (0..CLASS_SLOT_COUNT)
        .map(ClassSlotState::default_for)
        .collect()
}

/// Pads a loaded class list to `CLASS_SLOT_COUNT` with default classes.
/// Classes already there are untouched, and a longer list stays long.
pub fn pad_slots(slots: &mut Vec<ClassSlotState>) {
    while slots.len() < CLASS_SLOT_COUNT {
        slots.push(ClassSlotState::default_for(slots.len()));
    }
}

impl Default for ClassSetupScratch {
    fn default() -> Self {
        Self {
            selected: 0,
            summary_active: false,
            editing: None,
            editing_attachment: None,
            picker_game: None,
            picker_category: None,
            picker_page: 0,
            rename_buffer: None,
            appearance: None,
            look: Default::default(),
            look_still: false,
            slots: default_slots(),
            clipboard: None,
            revision: 0,
        }
    }
}

impl ClassSetupScratch {
    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn bump_revision(&mut self) {
        self.bump();
    }

    pub(crate) fn reset_navigation(&mut self) {
        self.selected = self.selected.min(self.slots.len().saturating_sub(1));
        self.summary_active = false;
        self.editing = None;
        self.editing_attachment = None;
        self.picker_game = None;
        self.picker_category = None;
        self.rename_buffer = None;
        self.appearance = None;
        self.bump();
    }

    pub fn select_slot(&mut self, index: usize) -> bool {
        if index < self.slots.len() {
            self.selected = index;
            self.summary_active = true;
            self.editing = None;
            self.editing_attachment = None;
            self.picker_game = None;
            self.picker_category = None;
            self.bump();
            return true;
        }
        false
    }

    pub fn begin_edit(&mut self, row: ClassEditRow) {
        self.picker_page = 0;
        self.editing = Some(row);
        self.editing_attachment = None;
        self.picker_game = None;
        self.picker_category = None;
        self.bump();
    }

    /// RESET TO DEFAULT: the slot's default class, name included.
    pub fn reset_class(&mut self) -> bool {
        let index = self.selected;
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        let lock = slot.lock_reason.take();
        *slot = ClassSlotState::default_for(index);
        slot.lock_reason = lock;
        self.bump();
        true
    }

    /// COPY CLASS: remembers the selected class for PASTE CLASS.
    pub fn copy_class(&mut self) -> bool {
        let Some(slot) = self.slots.get(self.selected) else {
            return false;
        };
        let mut copy = slot.clone();
        copy.lock_reason = None;
        self.clipboard = Some(copy);
        self.bump();
        true
    }

    /// PASTE CLASS: the copied loadout over the selected class. The class
    /// keeps its own name, so two classes never share one by accident.
    pub fn paste_class(&mut self) -> bool {
        let Some(copy) = self.clipboard.clone() else {
            return false;
        };
        let Some(slot) = self.slots.get_mut(self.selected) else {
            return false;
        };
        let name = std::mem::take(&mut slot.name);
        let lock = slot.lock_reason.take();
        *slot = copy;
        slot.name = name;
        slot.lock_reason = lock;
        self.bump();
        true
    }

    pub(crate) fn leave_summary(&mut self) -> bool {
        if !self.summary_active || self.editing.is_some() || self.editing_attachment.is_some() {
            return false;
        }
        self.summary_active = false;
        self.bump();
        true
    }

    pub fn cancel_edit(&mut self) {
        self.picker_page = 0;
        if let Some(row) = self.editing_attachment.take() {
            self.editing = Some(row);
            self.bump();
            return;
        }
        let category = self.picker_category.take();
        // A row without weapon types goes from its items to the games.
        let typed = self
            .editing
            .is_some_and(ClassLoadoutCatalog::has_categories);
        if category.is_some() && typed {
            self.bump();
            return;
        }
        if self.picker_game.take().is_some() {
            self.bump();
            return;
        }
        self.editing = self
            .editing
            .and_then(ClassEditRow::killstreak_index)
            .map(|_| ClassEditRow::Killstreaks);
        self.bump();
    }

    pub fn begin_attachment_edit(&mut self, row: ClassEditRow) -> bool {
        if !row.is_gun() {
            return false;
        }
        self.editing = None;
        self.editing_attachment = Some(row);
        self.picker_page = 0;
        self.bump();
        true
    }

    pub fn pick_attachment(
        &mut self,
        catalog: &ClassLoadoutCatalog,
        value: Option<String>,
    ) -> bool {
        let Some(row) = self.editing_attachment else {
            return false;
        };
        let Some(slot) = self.slots.get_mut(self.selected) else {
            return false;
        };
        let weapon = slot.row_value(row).to_owned();
        let rules = slot.loadout_rules(row != ClassEditRow::Primary);
        let mut chosen = match row {
            ClassEditRow::Primary => slot.primary_attachments.clone(),
            ClassEditRow::Secondary | ClassEditRow::SecondPrimary => {
                slot.secondary_attachments.clone()
            }
            _ => return false,
        };
        match value {
            None => chosen.clear(),
            Some(value) => {
                if let Some(at) = chosen.iter().position(|name| *name == value) {
                    chosen.remove(at);
                } else {
                    chosen.push(value);
                }
            }
        }
        if catalog
            .check_attachments(row, &weapon, &chosen, rules)
            .is_err()
        {
            return false;
        }
        match row {
            ClassEditRow::Primary => slot.primary_attachments = chosen,
            _ => slot.secondary_attachments = chosen,
        }
        self.editing_attachment = None;
        self.picker_game = None;
        self.picker_category = None;
        self.picker_page = 0;
        self.bump();
        true
    }

    pub fn begin_rename(&mut self) {
        self.editing = None;
        self.editing_attachment = None;
        self.rename_buffer = self.slots.get(self.selected).map(|slot| slot.name.clone());
        self.bump();
    }

    pub fn commit_rename(&mut self, value: String) -> bool {
        if self.rename_buffer.is_none() {
            return false;
        }
        let value: String = value.trim().chars().take(20).collect();
        if value.is_empty() {
            return false;
        }
        let Some(slot) = self.slots.get_mut(self.selected) else {
            return false;
        };
        slot.name = value;
        self.rename_buffer = None;
        self.bump();
        true
    }

    pub fn cancel_rename(&mut self) {
        if self.rename_buffer.take().is_some() {
            self.bump();
        }
    }

    /// The gun a camo row's picker dresses.
    fn camo_wearer(&self, row: ClassEditRow) -> Option<&str> {
        Some(self.slots.get(self.selected)?.row_value(row.camo_gun()?))
    }

    /// The games `row`'s picker lists.
    pub fn picker_games(&self, catalog: &ClassLoadoutCatalog, row: ClassEditRow) -> Vec<PickerGame> {
        catalog.games_for(row, self.camo_wearer(row))
    }

    /// Rows ahead of the games: a camo's list starts with none.
    pub fn picker_games_lead(row: ClassEditRow) -> usize {
        usize::from(row.camo_gun().is_some())
    }

    /// The game the picker is in: the one picked, or the only one there is.
    pub fn picker_game_for(
        &self,
        catalog: &ClassLoadoutCatalog,
        row: ClassEditRow,
    ) -> Option<assets::AssetNamespace> {
        self.picker_game
            .or_else(|| catalog.sole_game(row, self.camo_wearer(row)))
    }

    pub fn picker_level(&self, catalog: &ClassLoadoutCatalog, row: ClassEditRow) -> PickerLevel {
        if !ClassLoadoutCatalog::uses_categories(row) || self.picker_category.is_some() {
            return PickerLevel::Items;
        }
        match self.picker_game_for(catalog, row) {
            None => PickerLevel::Games,
            Some(namespace) if ClassLoadoutCatalog::has_categories(row) => {
                PickerLevel::Categories(namespace)
            }
            Some(_) => PickerLevel::Items,
        }
    }

    /// The folder whose items the picker lists.
    pub fn picker_folder(
        &self,
        catalog: &ClassLoadoutCatalog,
        row: ClassEditRow,
    ) -> Option<ClassPickerFolder> {
        self.picker_category.or_else(|| {
            (!ClassLoadoutCatalog::has_categories(row))
                .then(|| self.picker_game_for(catalog, row))
                .flatten()
                .map(|namespace| ClassPickerFolder {
                    namespace,
                    category: None,
                })
        })
    }

    pub fn pick_game(
        &mut self,
        catalog: &ClassLoadoutCatalog,
        namespace: assets::AssetNamespace,
    ) -> bool {
        let Some(row) = self.editing else {
            return false;
        };
        if !self
            .picker_games(catalog, row)
            .iter()
            .any(|game| game.namespace == namespace && game.unavailable.is_none())
        {
            return false;
        }
        self.picker_game = Some(namespace);
        self.picker_page = 0;
        self.bump();
        true
    }

    pub fn pick_category(
        &mut self,
        catalog: &ClassLoadoutCatalog,
        category: ClassPickerFolder,
    ) -> bool {
        let Some(row) = self.editing else {
            return false;
        };
        if !ClassLoadoutCatalog::has_categories(row) {
            return self.pick_game(catalog, category.namespace);
        }
        if !catalog
            .categories_in(row, category.namespace)
            .contains(&category)
        {
            return false;
        }
        if self.picker_game_for(catalog, row) != Some(category.namespace) {
            self.picker_game = Some(category.namespace);
        }
        self.picker_category = Some(category);
        self.picker_page = 0;
        self.bump();
        true
    }

    /// The entry at `index` of the list the picker shows: a game or a
    /// weapon type.
    pub fn pick_index(&mut self, catalog: &ClassLoadoutCatalog, index: usize) -> bool {
        let Some(row) = self.editing else {
            return false;
        };
        match self.picker_level(catalog, row) {
            PickerLevel::Games => match self.picker_games(catalog, row).get(index) {
                Some(game) => self.pick_game(catalog, game.namespace),
                None => false,
            },
            PickerLevel::Categories(namespace) => {
                match catalog.categories_in(row, namespace).get(index) {
                    Some(folder) => self.pick_category(catalog, *folder),
                    None => false,
                }
            }
            PickerLevel::Items => false,
        }
    }

    /// How many entries the picker's current list has.
    pub fn picker_len(&self, catalog: &ClassLoadoutCatalog, row: ClassEditRow) -> usize {
        match self.picker_level(catalog, row) {
            PickerLevel::Games => {
                self.picker_games(catalog, row).len() + Self::picker_games_lead(row)
            }
            PickerLevel::Categories(namespace) => {
                // The only game's weapon types come with the greyed games
                // under MORE GAMES.
                let others = if self.picker_game.is_none() {
                    self.picker_games(catalog, row)
                        .iter()
                        .filter(|game| game.unavailable.is_some())
                        .count()
                } else {
                    0
                };
                catalog.categories_in(row, namespace).len() + others + usize::from(others > 0)
            }
            PickerLevel::Items => self.picker_options(catalog, row).len(),
        }
    }

    /// The widget the picker's list focuses first from `index` on.
    pub fn picker_focus_from(
        &self,
        catalog: &ClassLoadoutCatalog,
        row: ClassEditRow,
        index: usize,
    ) -> String {
        let fallback = || "class_setup/pick_cancel".to_owned();
        match self.picker_level(catalog, row) {
            PickerLevel::Games if index < Self::picker_games_lead(row) => {
                "class_setup/pick/none".to_owned()
            }
            PickerLevel::Games => self
                .picker_games(catalog, row)
                .iter()
                .skip(index - Self::picker_games_lead(row))
                .find(|game| game.unavailable.is_none())
                .map(|game| format!("class_setup/game/{}", game.namespace.as_str()))
                .unwrap_or_else(fallback),
            PickerLevel::Categories(namespace) => catalog
                .categories_in(row, namespace)
                .get(index)
                .map(|folder| format!("class_setup/cat/{}", folder.slug()))
                .unwrap_or_else(fallback),
            PickerLevel::Items => {
                if index < self.picker_options(catalog, row).len() {
                    format!("class_setup/pick/{index}")
                } else {
                    fallback()
                }
            }
        }
    }

    pub fn picker_options(&self, catalog: &ClassLoadoutCatalog, row: ClassEditRow) -> Vec<String> {
        let mut options = if ClassLoadoutCatalog::uses_categories(row) {
            self.picker_folder(catalog, row)
                .map(|folder| catalog.keys_in_category(row, folder))
                .unwrap_or_default()
        } else {
            catalog.options(row)
        };
        if diag::edition::is_cod_online()
            && matches!(row, ClassEditRow::Lethal | ClassEditRow::Tactical)
        {
            options = codol_offhand(row, catalog.offers(row));
        }
        if let (Some(gun), Some(slot)) = (row.camo_gun(), self.slots.get(self.selected)) {
            let game = self.picker_game_for(catalog, row);
            options = std::iter::once(assets::NO_CAMO.to_owned())
                .chain(catalog.camos(slot.row_value(gun)).into_iter().filter(|camo| {
                    game.is_some_and(|game| camo_is_from(camo, game))
                }))
                .collect();
        }
        // A class carries each killstreak once: the other two slots' picks
        // are not offered.
        if let (Some(index), Some(slot)) = (row.killstreak_index(), self.slots.get(self.selected)) {
            options.retain(|option| {
                option == NO_STREAK
                    || !slot
                        .killstreaks
                        .iter()
                        .enumerate()
                        .any(|(i, picked)| i != index && picked == option)
            });
        }
        // Nor the same perk twice with a Greed, or the same gun with Overkill.
        if let Some(slot) = self.slots.get(self.selected) {
            let tiers = [ClassEditRow::Perk1, ClassEditRow::Perk2, ClassEditRow::Perk3];
            let taken = match row {
                ClassEditRow::SecondPrimary => Some(slot.primary.as_str()),
                ClassEditRow::Primary if slot.has_overkill() => Some(slot.secondary.as_str()),
                _ => row
                    .extra_perk_tier()
                    .map(|tier| slot.row_value(tiers[tier]))
                    .or_else(|| {
                        let greedy = tiers[slot.greed_tier()?] == row;
                        greedy.then_some(slot.extra_perk.as_str())
                    }),
            };
            if let Some(taken) = taken.filter(|taken| *taken != NO_PERK) {
                options.retain(|option| option != taken);
            }
        }
        options
    }

    pub(crate) fn is_picker(&self) -> bool {
        self.editing_attachment.is_some() || self.editing.is_some()
    }

    pub fn pick(&mut self, catalog: &ClassLoadoutCatalog, value: String) -> bool {
        let Some(row) = self.editing else {
            return false;
        };
        if row == ClassEditRow::Killstreaks {
            return streak_slot_row(&value).is_some_and(|slot| {
                self.begin_edit(slot);
                true
            });
        }
        // One that is not ready is shown, greyed, but cannot be picked.
        if !option_ready(row, &value) {
            return false;
        }
        if !self
            .picker_options(catalog, row)
            .iter()
            .any(|option| option == &value)
        {
            return false;
        }
        let Some(slot) = self.slots.get_mut(self.selected) else {
            return false;
        };
        slot.set_row(row, value);
        if row.is_named() && row.killstreak_index().is_none() {
            slot.settle(catalog, self.selected);
        }
        // A streak's slot goes back to the three.
        self.editing = row.killstreak_index().map(|_| ClassEditRow::Killstreaks);
        self.picker_page = 0;
        if row.is_gun() {
            self.editing_attachment = Some(row);
        } else {
            self.picker_game = None;
            self.picker_category = None;
        }
        self.bump();
        true
    }
}

pub(crate) fn class_widget_is_active(scratch: &ClassSetupScratch, id: &str) -> bool {
    if scratch.rename_buffer.is_some() {
        return matches!(
            id,
            "class_setup/rename_buffer" | "class_setup/rename_cancel" | "class_setup/rename_accept"
        );
    }
    if scratch.editing_attachment.is_some() {
        return id == "class_setup/attachment_cancel"
            || id == "class_setup/attachment_none"
            || id.starts_with("class_setup/attachment/");
    }
    if scratch.editing.is_some() {
        // Only the level on screen has widgets: games, weapon types or items.
        return id == "class_setup/pick_cancel"
            || id.starts_with("class_setup/game/")
            || id.starts_with("class_setup/cat/")
            || id.starts_with("class_setup/pick/");
    }
    if scratch.summary_active {
        id == "class_setup/back" || is_edit_row_widget(id)
    } else {
        id == "class_setup/back" || id.starts_with("class_setup/slot/")
    }
}

fn is_edit_row_widget(id: &str) -> bool {
    ClassEditRow::ALL.iter().any(|row| edit_row_id(*row) == id)
        || matches!(
            id,
            "class_setup/rename" | "class_setup/copy" | "class_setup/paste" | "class_setup/reset"
        )
}

pub(crate) fn edit_row_id(row: ClassEditRow) -> &'static str {
    match row {
        ClassEditRow::Primary => "class_setup/primary",
        ClassEditRow::Secondary => "class_setup/secondary",
        ClassEditRow::Lethal => "class_setup/lethal",
        ClassEditRow::Tactical => "class_setup/tactical",
        ClassEditRow::Perk1 => "class_setup/perk1",
        ClassEditRow::Perk2 => "class_setup/perk2",
        ClassEditRow::Perk3 => "class_setup/perk3",
        ClassEditRow::Deathstreak => "class_setup/deathstreak",
        ClassEditRow::Equipment => "class_setup/equipment",
        ClassEditRow::Killstreak1 => "class_setup/killstreak1",
        ClassEditRow::Killstreak2 => "class_setup/killstreak2",
        ClassEditRow::Killstreak3 => "class_setup/killstreak3",
        ClassEditRow::Wildcard => "class_setup/wildcard",
        ClassEditRow::SecondPrimary => "class_setup/second_primary",
        ClassEditRow::ExtraPerk1 => "class_setup/extra_perk1",
        ClassEditRow::ExtraPerk2 => "class_setup/extra_perk2",
        ClassEditRow::ExtraPerk3 => "class_setup/extra_perk3",
        ClassEditRow::PrimaryCamo => "class_setup/primary_camo",
        ClassEditRow::SecondaryCamo => "class_setup/secondary_camo",
        ClassEditRow::Killstreaks => "class_setup/killstreaks",
    }
}

/// The Edit Camo beside the gun row `id`.
pub(crate) fn camo_button_of(id: &str) -> Option<&'static str> {
    [
        (ClassEditRow::Primary, ClassEditRow::PrimaryCamo),
        (ClassEditRow::Secondary, ClassEditRow::SecondaryCamo),
        (ClassEditRow::SecondPrimary, ClassEditRow::SecondaryCamo),
    ]
    .into_iter()
    .find(|(gun, _)| edit_row_id(*gun) == id)
    .map(|(_, camo)| edit_row_id(camo))
}

pub(crate) fn is_camo_button(id: &str) -> bool {
    [ClassEditRow::PrimaryCamo, ClassEditRow::SecondaryCamo]
        .into_iter()
        .any(|camo| edit_row_id(camo) == id)
}

/// The gun row on screen beside the Edit Camo `id`.
pub(crate) fn gun_row_of(id: &str, on_screen: &[String]) -> Option<String> {
    on_screen
        .iter()
        .find(|row| camo_button_of(row) == Some(id))
        .cloned()
}

/// What the Killstreaks row's list holds: the three slots.
pub(crate) const STREAK_SLOTS: [&str; 3] = ["streak_slot/1", "streak_slot/2", "streak_slot/3"];

/// The row a [`STREAK_SLOTS`] entry opens.
pub(crate) fn streak_slot_row(option: &str) -> Option<ClassEditRow> {
    let index = STREAK_SLOTS.iter().position(|slot| *slot == option)?;
    Some([ClassEditRow::Killstreak1, ClassEditRow::Killstreak2, ClassEditRow::Killstreak3][index])
}

pub(crate) fn focus_after_cac_intent(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    intent: &crate::UiIntent,
) -> Option<String> {
    use crate::UiIntent;
    match intent {
        UiIntent::CacSelectSlot(_) => Some("class_setup/primary".into()),
        // Focus for these follows the list they open; see `apply_cac_intents`.
        UiIntent::CacEditRow(_) | UiIntent::CacPickCategory(_) => None,
        UiIntent::CacPick(_) => scratch.editing.map(|row| {
            if row.is_gun() {
                "class_setup/attachment_none".into()
            } else if row == ClassEditRow::Killstreaks {
                "class_setup/pick/0".into()
            } else if let Some(slot) = row.killstreak_index() {
                format!("class_setup/pick/{slot}")
            } else {
                edit_row_id(row).to_owned()
            }
        }),
        UiIntent::CacResetClass => Some("class_setup/reset".into()),
        UiIntent::CacCopyClass => Some("class_setup/copy".into()),
        UiIntent::CacPasteClass => Some("class_setup/paste".into()),
        UiIntent::CacEditAttachments(raw) => ClassEditRow::from_u8(*raw)
            .filter(|row| row.is_gun())
            .map(|_| "class_setup/attachment_none".into()),
        UiIntent::CacPickAttachment(_) => scratch
            .editing_attachment
            .map(edit_row_id)
            .map(str::to_owned),
        UiIntent::CacBeginRename => Some("class_setup/rename_buffer".into()),
        UiIntent::CacCommitRename(_) | UiIntent::CacCancelRename => {
            Some("class_setup/rename".into())
        }
        UiIntent::CacCancelEdit => cancel_edit_focus_target(scratch, catalog),
        _ => None,
    }
}

/// Where ESC lands in the picker: the entry the closed list was opened from.
pub(crate) fn cancel_edit_focus_target(
    scratch: &ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
) -> Option<String> {
    if scratch.editing_attachment.is_some() {
        return Some("class_setup/pick/0".into());
    }
    let row = scratch.editing?;
    let mut after = scratch.clone();
    after.cancel_edit();
    if after.editing.is_none() {
        return Some(edit_row_id(row).to_owned());
    }
    if let Some(slot) = row.killstreak_index() {
        return Some(format!("class_setup/pick/{slot}"));
    }
    Some(match after.picker_level(catalog, row) {
        PickerLevel::Categories(_) => format!(
            "class_setup/cat/{}",
            scratch.picker_category.map(ClassPickerFolder::slug)?
        ),
        PickerLevel::Games => format!(
            "class_setup/game/{}",
            scratch.picker_game_for(catalog, row)?.as_str()
        ),
        PickerLevel::Items => "class_setup/pick/0".to_owned(),
    })
}

/// The page of the list ESC returns to that holds the entry it came from.
fn cancel_edit_page(scratch: &ClassSetupScratch, catalog: &ClassLoadoutCatalog) -> Option<usize> {
    if scratch.editing_attachment.is_some() {
        return None;
    }
    let row = scratch.editing?;
    let mut after = scratch.clone();
    after.cancel_edit();
    after.editing?;
    let index = match after.picker_level(catalog, row) {
        PickerLevel::Categories(namespace) => {
            let folder = scratch.picker_category?;
            catalog
                .categories_in(row, namespace)
                .iter()
                .position(|candidate| *candidate == folder)?
        }
        PickerLevel::Games => {
            let game = scratch.picker_game_for(catalog, row)?;
            ClassSetupScratch::picker_games_lead(row)
                + scratch
                    .picker_games(catalog, row)
                    .iter()
                    .position(|candidate| candidate.namespace == game)?
        }
        PickerLevel::Items => return None,
    };
    Some(index / PICKER_PAGE_SIZE)
}

pub fn apply_cac_intent(
    scratch: &mut ClassSetupScratch,
    catalog: &ClassLoadoutCatalog,
    intent: &crate::model::UiIntent,
) -> bool {
    use crate::model::UiIntent;
    if crate::appearance::is_intent(intent) {
        return crate::appearance::apply_intent(scratch, intent);
    }
    match intent {
        UiIntent::CacSelectSlot(index) => scratch.select_slot(*index as usize),
        UiIntent::CacEditRow(row) => {
            let Some(row) = ClassEditRow::from_u8(*row) else {
                return false;
            };
            scratch.begin_edit(row);
            true
        }
        UiIntent::CacPick(value) => scratch.pick(catalog, value.clone()),
        UiIntent::CacResetClass => scratch.reset_class(),
        UiIntent::CacCopyClass => scratch.copy_class(),
        UiIntent::CacPasteClass => scratch.paste_class(),
        UiIntent::CacPickCategory(raw) => scratch.pick_index(catalog, *raw as usize),
        UiIntent::CacEditAttachments(raw) => {
            ClassEditRow::from_u8(*raw).is_some_and(|row| scratch.begin_attachment_edit(row))
        }
        UiIntent::CacPickAttachment(value) => scratch.pick_attachment(catalog, value.clone()),
        UiIntent::CacPage(delta) => {
            let count = if let Some(row) = scratch.editing_attachment {
                catalog
                    .attachments(row, scratch.slots[scratch.selected].row_value(row))
                    .len()
                    + 1
            } else if let Some(row) = scratch.editing {
                scratch.picker_len(catalog, row)
            } else {
                return false;
            };
            let pages = count.div_ceil(PICKER_PAGE_SIZE).max(1);
            let page = (scratch.picker_page as i32 + delta).rem_euclid(pages as i32) as usize;
            if page == scratch.picker_page {
                return false;
            }
            scratch.picker_page = page;
            scratch.bump();
            true
        }
        UiIntent::CacBeginRename => {
            scratch.begin_rename();
            true
        }
        UiIntent::CacCommitRename(value) => scratch.commit_rename(value.clone()),
        UiIntent::CacCancelRename => {
            scratch.cancel_rename();
            true
        }
        UiIntent::CacCancelEdit => {
            let folder_page = cancel_edit_page(scratch, catalog);
            scratch.cancel_edit();
            if let Some(page) = folder_page {
                scratch.picker_page = page;
            }
            true
        }
        _ => false,
    }
}

pub(crate) fn apply_cac_intents(
    mut intents: MessageReader<crate::UiIntent>,
    mut scratch: ResMut<ClassSetupScratch>,
    catalog: Res<ClassLoadoutCatalog>,
    mut focus: ResMut<crate::Focus>,
) {
    for intent in intents.read() {
        if crate::appearance::is_intent(intent) {
            let closed = scratch
                .appearance
                .as_ref()
                .and_then(|edit| edit.family.clone());
            if crate::appearance::apply_intent(&mut scratch, intent)
                && let Some(target) =
                    crate::appearance::focus_after(&scratch, intent, closed.as_ref())
            {
                focus.widget = Some(target);
            }
            continue;
        }
        let target = focus_after_cac_intent(&scratch, &catalog, intent);
        if apply_cac_intent(&mut scratch, &catalog, intent) {
            if matches!(intent, crate::UiIntent::CacPage(_)) {
                let start = scratch.picker_page * PICKER_PAGE_SIZE;
                focus.widget = Some(if scratch.editing_attachment.is_some() {
                    if start == 0 {
                        "class_setup/attachment_none".into()
                    } else {
                        format!("class_setup/attachment/{}", start - 1)
                    }
                } else {
                    match scratch.editing {
                        Some(row) => scratch.picker_focus_from(&catalog, row, start),
                        None => format!("class_setup/pick/{start}"),
                    }
                });
            } else if matches!(
                intent,
                crate::UiIntent::CacEditRow(_) | crate::UiIntent::CacPickCategory(_)
            ) && let Some(row) = scratch.editing
            {
                focus.widget = Some(scratch.picker_focus_from(&catalog, row, 0));
            } else if let Some(target) = target {
                focus.widget = Some(target);
            }
        }
    }
}

pub(crate) fn drive_cac_pages(
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    mut commands: MessageReader<crate::MenuShellCmd>,
    stack: Res<crate::RetailMenuStack>,
    scratch: Res<ClassSetupScratch>,
    mut intents: MessageWriter<crate::UiIntent>,
) {
    let scroll: f32 = wheel.read().map(|event| event.y).sum();
    let mut direction = 0;
    for command in commands.read() {
        match command {
            crate::MenuShellCmd::Nav(crate::NavDir::Left) => direction = -1,
            crate::MenuShellCmd::Nav(crate::NavDir::Right) => direction = 1,
            _ => {}
        }
    }
    let top = stack.names.last().map(String::as_str);
    let appearance = top == Some(crate::appearance::SCREEN);
    if appearance {
        // Left / right move between controls there; pages turn by Page Up /
        // Down and the wheel.
        direction = 0;
        if scratch.appearance.as_ref().is_some_and(|edit| edit.typing) {
            return;
        }
    } else if top != Some("class_setup")
        || scratch.rename_buffer.is_some()
        || (scratch.editing.is_none() && scratch.editing_attachment.is_none())
    {
        return;
    }
    if (!appearance && keys.just_pressed(KeyCode::ArrowLeft))
        || keys.just_pressed(KeyCode::PageUp)
        || scroll > 0.0
    {
        direction = -1;
    }
    if (!appearance && keys.just_pressed(KeyCode::ArrowRight))
        || keys.just_pressed(KeyCode::PageDown)
        || scroll < 0.0
    {
        direction = 1;
    }
    if direction != 0 {
        intents.write(if appearance {
            crate::UiIntent::CacAppearancePage(direction)
        } else {
            crate::UiIntent::CacPage(direction)
        });
    }
}

pub(crate) fn edit_class_name(
    mut keyboard: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut scratch: ResMut<ClassSetupScratch>,
    mut out: MessageWriter<crate::UiIntent>,
) {
    let events: Vec<KeyboardInput> = keyboard.read().cloned().collect();
    let Some(mut buffer) = scratch.rename_buffer.clone() else {
        return;
    };
    let mut changed = false;
    let mut done = None;
    for event in &events {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Character(text)
                if !keys.pressed(KeyCode::ControlLeft) && !keys.pressed(KeyCode::ControlRight) =>
            {
                for ch in text.chars().filter(|ch| !ch.is_control()) {
                    if buffer.chars().count() >= 20 {
                        break;
                    }
                    buffer.push(ch);
                    changed = true;
                }
            }
            Key::Backspace => changed |= buffer.pop().is_some(),
            Key::Enter => done = Some(true),
            Key::Escape => done = Some(false),
            _ => {}
        }
    }
    match done {
        Some(true) => {
            out.write(crate::UiIntent::CacCommitRename(buffer));
        }
        Some(false) => {
            out.write(crate::UiIntent::CacCancelRename);
        }
        None => {
            if changed {
                scratch.rename_buffer = Some(buffer);
                scratch.bump();
            }
        }
    }
}

fn retail_cac_roster(row: ClassEditRow) -> &'static [&'static str] {
    match row {
        ClassEditRow::Primary => &[
            "m4_mp",
            "famas_mp",
            "scar_mp",
            "tar21_mp",
            "fal_mp",
            "m16_mp",
            "masada_mp",
            "fn2000_mp",
            "ak47_mp",
            "mp5k_mp",
            "uzi_mp",
            "p90_mp",
            "kriss_mp",
            "ump45_mp",
            "rpd_mp",
            "sa80_mp",
            "mg4_mp",
            "m240_mp",
            "aug_mp",
            "barrett_mp",
            "cheytac_mp",
            "wa2000_mp",
            "m21_mp",
            "riotshield_mp",
        ],
        ClassEditRow::Secondary => &[
            "glock_mp",
            "beretta393_mp",
            "pp2000_mp",
            "tmp_mp",
            "ranger_mp",
            "model1887_mp",
            "striker_mp",
            "aa12_mp",
            "m1014_mp",
            "spas12_mp",
            "usp_mp",
            "beretta_mp",
            "deserteagle_mp",
            "coltanaconda_mp",
            "at4_mp",
            "rpg_mp",
            "stinger_mp",
            "javelin_mp",
        ],
        ClassEditRow::Lethal => &[
            "frag_grenade_mp",
            "semtex_mp",
            "throwingknife_mp",
            "claymore_mp",
            "c4_mp",
        ],
        ClassEditRow::Tactical => &[
            "flash_grenade_mp",
            "concussion_grenade_mp",
            "smoke_grenade_mp",
            "flare_mp",
        ],
        ClassEditRow::Perk1 => &[
            "specialty_null",
            "specialty_marathon",
            "specialty_fastreload",
            "specialty_scavenger",
            "specialty_onemanarmy",
            "specialty_bling",
        ],
        ClassEditRow::Perk2 => &[
            "specialty_null",
            "specialty_bulletdamage",
            "specialty_lightweight",
            "specialty_hardline",
            "specialty_coldblooded",
            "specialty_explosivedamage",
        ],
        ClassEditRow::Perk3 => &[
            "specialty_null",
            "specialty_extendedmelee",
            "specialty_bulletaccuracy",
            "specialty_localjammer",
            "specialty_heartbreaker",
            "specialty_detectexplosive",
            "specialty_pistoldeath",
        ],
        ClassEditRow::Deathstreak => &[
            "specialty_null",
            "specialty_grenadepulldeath",
            "specialty_c4death",
            "specialty_combathigh",
            "specialty_finalstand",
            "specialty_copycat",
        ],
        ClassEditRow::Equipment => &["claymore_mp", "c4_mp", "flare_mp"],
        ClassEditRow::Wildcard
        | ClassEditRow::SecondPrimary
        | ClassEditRow::ExtraPerk1
        | ClassEditRow::ExtraPerk2
        | ClassEditRow::ExtraPerk3
        | ClassEditRow::PrimaryCamo
        | ClassEditRow::SecondaryCamo
        | ClassEditRow::Killstreaks => &[],
        ClassEditRow::Killstreak1 | ClassEditRow::Killstreak2 | ClassEditRow::Killstreak3 => &[
            "specialty_uav",
            "specialty_care_package",
            "specialty_predator_missile",
            "specialty_heli_flares",
        ],
    }
}

pub fn picker_icon_stems() -> Vec<&'static str> {
    let mut stems = Vec::new();
    for row in ClassEditRow::ALL {
        for opt in retail_cac_roster(row) {
            if row.is_named() {
                stems.push(crate::class_icons::cac_material_iwd_stem(opt));
            } else if let Some(stem) = cac_weapon_image(opt) {
                stems.push(stem);
            }
        }
    }
    for perk in assets::NX1_PERKS {
        stems.push(crate::class_icons::cac_material_iwd_stem(perk.image));
    }
    stems.push("specialty_ks_null");
    for streak in gamemode_iw4::killstreaks::Killstreak::offered(sim::streak_set()) {
        stems.push(streak.icon());
    }
    if diag::edition::is_cod_online() {
        stems.extend(assets::CODOL_PERKS.iter().map(|perk| perk.image).filter(|image| !image.is_empty()));
    }
    stems.sort_unstable();
    stems.dedup();
    stems
}

#[cfg(test)]
mod mw2_tactical_tests {
    use super::mw2_tactical;

    #[test]
    fn other_games_special_grenades_become_mw2_ones() {
        for (saved, mw2) in [
            (
                "iw4:weapon/concussion_grenade_mp",
                "iw4:weapon/concussion_grenade_mp",
            ),
            ("iw4:weapon/flare_mp", "iw4:weapon/flare_mp"),
            (
                "t6:weapon/proximity_grenade_mp",
                "iw4:weapon/concussion_grenade_mp",
            ),
            (
                "t6:weapon/emp_grenade_mp",
                "iw4:weapon/concussion_grenade_mp",
            ),
            ("t5:weapon/willy_pete_mp", "iw4:weapon/smoke_grenade_mp"),
            ("t5:weapon/tabun_gas_mp", "iw4:weapon/concussion_grenade_mp"),
            ("codol:weapon/tabun_gas_mp", "codol:weapon/tabun_gas_mp"),
            ("codol:weapon/scrambler_mp", "codol:weapon/scrambler_mp"),
            ("iw5:weapon/smoke_grenade_mp", "iw4:weapon/smoke_grenade_mp"),
            ("t4:weapon/m8_white_smoke_mp", "iw4:weapon/smoke_grenade_mp"),
            ("iw3:weapon/flash_grenade_mp", "iw4:weapon/flash_grenade_mp"),
            ("t5:weapon/nightingale_mp", "iw4:weapon/flash_grenade_mp"),
            ("", ""),
        ] {
            assert_eq!(mw2_tactical(saved), mw2, "{saved}");
        }
    }

    #[test]
    fn other_games_lethals_become_mw2_ones_but_extras_stay() {
        use super::mw2_lethal;
        for (saved, mw2) in [
            ("iw4:weapon/semtex_mp", "iw4:weapon/semtex_mp"),
            ("t6:weapon/hatchet_mp", "t6:weapon/hatchet_mp"),
            ("codol:weapon/bouncingbetty_mp", "codol:weapon/bouncingbetty_mp"),
            ("t5:weapon/sticky_grenade_mp", "iw4:weapon/semtex_mp"),
            ("t6:weapon/bouncingbetty_mp", "iw4:weapon/claymore_mp"),
            ("t5:weapon/satchel_charge_mp", "iw4:weapon/c4_mp"),
            ("iw5:weapon/c4death_mp", "iw4:weapon/c4_mp"),
            ("iw5:weapon/throwingknife_mp", "iw4:weapon/throwingknife_mp"),
            ("t4:weapon/molotov_mp", "iw4:weapon/frag_grenade_mp"),
            ("t6:weapon/trophy_system_mp", "iw4:weapon/frag_grenade_mp"),
            ("", ""),
        ] {
            assert_eq!(mw2_lethal(saved), mw2, "{saved}");
        }
    }
}

#[cfg(test)]
mod class_slot_tests {
    use super::{CLASS_SLOT_COUNT, ClassSetupScratch, ClassSlotState, pad_slots};

    #[test]
    fn ten_slots_and_old_files_are_padded() {
        assert_eq!(ClassSetupScratch::default().slots.len(), CLASS_SLOT_COUNT);
        let mut old: Vec<ClassSlotState> = (0..5).map(ClassSlotState::default_for).collect();
        old[0].name = "mine".into();
        pad_slots(&mut old);
        assert_eq!(old.len(), CLASS_SLOT_COUNT);
        assert_eq!(old[0].name, "mine");
        assert_eq!(old[9].name, "Custom Class 10");
    }

    #[test]
    fn copy_paste_keeps_the_target_name_and_reset_restores_the_default() {
        let mut s = ClassSetupScratch::default();
        assert!(!s.paste_class(), "nothing copied yet");
        s.slots[0].primary = "iw4:weapon/cheytac_mp".into();
        s.selected = 0;
        assert!(s.copy_class());
        s.selected = 7;
        assert!(s.paste_class());
        assert_eq!(s.slots[7].primary, "iw4:weapon/cheytac_mp");
        assert_eq!(s.slots[7].name, "Custom Class 8");
        s.slots[7].name = "renamed".into();
        assert!(s.reset_class());
        assert_eq!(s.slots[7], ClassSlotState::default_for(7));
    }
}

#[cfg(test)]
mod wildcard_tests {
    use super::*;

    fn picking(row: ClassEditRow, scratch: &mut ClassSetupScratch, catalog: &ClassLoadoutCatalog, value: &str) -> bool {
        scratch.begin_edit(row);
        if row.is_gun() {
            let folder = catalog
                .categories_in(row, assets::AssetNamespace::Iw4)
                .into_iter()
                .find(|folder| catalog.keys_in_category(row, *folder).iter().any(|key| key == value));
            scratch.picker_category = folder;
        }
        let picked = scratch.pick(catalog, value.to_owned());
        scratch.editing = None;
        scratch.editing_attachment = None;
        picked
    }

    #[test]
    fn a_camo_files_under_its_own_game() {
        use assets::AssetNamespace as N;
        assert!(camo_is_from("t6:camo/tiger", N::T6));
        assert!(!camo_is_from("t6:camo/tiger", N::T5));
        assert!(!camo_is_from(assets::NO_CAMO, N::Iw4));
        assert!(!picker_games_for(ClassEditRow::PrimaryCamo).contains(&N::T4));
        assert_eq!(ClassSetupScratch::picker_games_lead(ClassEditRow::PrimaryCamo), 1);
        assert_eq!(ClassSetupScratch::picker_games_lead(ClassEditRow::Primary), 0);
    }

    #[test]
    fn each_wildcard_changes_the_class_and_going_puts_it_back() {
        let catalog = ClassLoadoutCatalog::default();
        let mut scratch = ClassSetupScratch::default();
        let before = scratch.slots[0].clone();
        let rows = |scratch: &ClassSetupScratch| ClassEditRow::shown(scratch.slots.first(), &ClassLoadoutCatalog::default());
        assert!(rows(&scratch).contains(&ClassEditRow::Wildcard));

        // Overkill: a second primary, never the first one again.
        assert!(picking(ClassEditRow::Wildcard, &mut scratch, &catalog, "wildcard_overkill"));
        assert!(rows(&scratch).contains(&ClassEditRow::SecondPrimary));
        assert!(!rows(&scratch).contains(&ClassEditRow::Secondary));
        let primary = scratch.slots[0].primary.clone();
        assert!(!picking(ClassEditRow::SecondPrimary, &mut scratch, &catalog, &primary));
        assert!(picking(ClassEditRow::SecondPrimary, &mut scratch, &catalog, "iw4:weapon/cheytac_mp"));
        assert_eq!(scratch.slots[0].secondary, "iw4:weapon/cheytac_mp");

        // A Greed: a second perk of its tier, never the same one.
        assert!(picking(ClassEditRow::Wildcard, &mut scratch, &catalog, "wildcard_perk2_greed"));
        assert_eq!(scratch.slots[0].secondary, before.secondary);
        let own = scratch.slots[0].perk2.clone();
        assert!(!picking(ClassEditRow::ExtraPerk2, &mut scratch, &catalog, &own));
        assert!(!picking(ClassEditRow::ExtraPerk2, &mut scratch, &catalog, "specialty_marathon"));
        assert!(picking(ClassEditRow::ExtraPerk2, &mut scratch, &catalog, "specialty_hardline"));
        assert!(!picking(ClassEditRow::Perk2, &mut scratch, &catalog, "specialty_hardline"));

        // Danger Close and Tactician hide the other grenade but keep it.
        assert!(picking(ClassEditRow::Wildcard, &mut scratch, &catalog, "wildcard_danger_close"));
        assert_eq!(scratch.slots[0].extra_perk, NO_PERK);
        assert!(!rows(&scratch).contains(&ClassEditRow::Tactical));
        assert!(picking(ClassEditRow::Wildcard, &mut scratch, &catalog, "wildcard_tactician"));
        assert!(!rows(&scratch).contains(&ClassEditRow::Lethal));

        assert!(picking(ClassEditRow::Wildcard, &mut scratch, &catalog, NO_PERK));
        assert_eq!(scratch.slots[0], before);
    }

    #[test]
    fn cod_online_lists_its_own_grenades() {
        let offers = |keys: &[&str]| -> Vec<frame::CacWeaponOffer> {
            keys.iter()
                .map(|key| frame::CacWeaponOffer {
                    key: (*key).to_owned(),
                    item_group: None,
                    attachments: Vec::new(),
                })
                .collect()
        };
        let betty = "codol:weapon/bouncingbetty_mp";
        let lethal = codol_offhand(ClassEditRow::Lethal, &offers(&["iw4:weapon/c4_mp", betty]));
        // The axe goes without BO2; the rest keep CoD Online's order.
        assert_eq!(lethal, [betty, "iw4:weapon/c4_mp"]);
        let all = ["iw4:weapon/flare_mp", "iw4:weapon/flash_grenade_mp"];
        let tactical = codol_offhand(ClassEditRow::Tactical, &offers(&all));
        assert!(!tactical.contains(&all[0].to_owned()));
        assert_eq!(tactical[0], all[1]);
    }

    #[test]
    fn gunfighter_gives_one_gun_one_more() {
        use assets::AssetNamespace::{Codol, Iw4};
        let mut slot = ClassSlotState::default_for(0);
        slot.perk1 = NO_PERK.to_owned();
        slot.wildcard = "wildcard_secondary_gunfighter".to_owned();
        let most = |slot: &ClassSlotState, secondary, game| {
            slot.loadout_rules(secondary).for_namespace(game).max_attachments
        };
        assert_eq!([most(&slot, false, Iw4), most(&slot, true, Iw4)], [1, 2]);
        assert_eq!([most(&slot, false, Codol), most(&slot, true, Codol)], [2, 3]);
        // Bling counts from a Greed too, and MW2's guns stop at two.
        slot.wildcard = "wildcard_perk1_greed".to_owned();
        slot.extra_perk = "specialty_bling".to_owned();
        assert_eq!([most(&slot, false, Iw4), most(&slot, true, Iw4)], [2, 2]);
    }
}

//! Weapon camos: which ones each game has, which guns wear them, and the
//! materials each one swaps in.
//!
//! A camo never changes a gun's shape, only its materials, so a drawn gun
//! keeps its plain model and has its materials exchanged. MW2 ships a whole
//! copy of the gun for each camo; the exchange is read from those copies.
//! The other games' camos come as materials (`WeaponRegistry::add_camos`).

use crate::AssetNamespace;
use std::collections::{BTreeMap, HashMap};

/// One camo of one game. `number` is what a class sends for it (0 is none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Camo {
    pub number: u8,
    /// How a saved class names it.
    pub key: &'static str,
    pub title: &'static str,
    /// The picture a menu shows.
    pub image: &'static str,
}

const fn camo(number: u8, key: &'static str, title: &'static str, image: &'static str) -> Camo {
    Camo {
        number,
        key,
        title,
        image,
    }
}

/// MW2's, numbered as its guns list them.
const MW2: &[Camo] = &[
    camo(1, "woodland", "Woodland", "weapon_camo_menu_woodland"),
    camo(2, "desert", "Desert", "weapon_camo_menu_desert"),
    camo(3, "arctic", "Arctic", "weapon_camo_menu_arctic"),
    camo(4, "digital", "Digital", "weapon_camo_menu_digital"),
    camo(5, "red_urban", "Urban", "weapon_camo_menu_red_urban"),
    camo(6, "red_tiger", "Red Tiger", "weapon_camo_menu_red_tiger"),
    camo(7, "blue_tiger", "Blue Tiger", "weapon_camo_menu_blue_tiger"),
    camo(8, "orange_fall", "Fall", "weapon_camo_menu_orange_fall"),
];

/// CoD Online's, by the number its gun materials end in. Numbers 13 to 16
/// show their own pattern: the menu pictures the game has for them are of
/// patterns no gun wears.
const CODOL: &[Camo] = &[
    camo(
        1,
        "olive",
        "Olive",
        "theme_ui/codol/cam_m4a1yellow_item_icon_s",
    ),
    camo(
        2,
        "green",
        "Woodland",
        "theme_ui/codol/cam_m4a1green_item_icon_s",
    ),
    camo(
        3,
        "woodland",
        "Brush",
        "theme_ui/codol/cam_woodland_item_icon_s",
    ),
    camo(
        4,
        "desert",
        "Digital Green",
        "theme_ui/codol/cam_desert_item_icon_s",
    ),
    camo(
        5,
        "urban",
        "Digital Desert",
        "theme_ui/codol/cam_urban_item_icon_s",
    ),
    camo(6, "acu", "ACU", "theme_ui/codol/cam_acu_item_icon_s"),
    camo(
        7,
        "sog",
        "Tiger Stripe",
        "theme_ui/codol/cam_sog_item_icon_s",
    ),
    camo(
        8,
        "multicam",
        "Multicam",
        "theme_ui/codol/cam_multicam_item_icon_s",
    ),
    camo(
        9,
        "arctic",
        "Arctic",
        "theme_ui/codol/cam_arctic_item_icon_s",
    ),
    camo(
        10,
        "maritime",
        "Maritime",
        "theme_ui/codol/cam_maritime_item_icon_s",
    ),
    camo(11, "hex", "Hex", "theme_ui/codol/cam_hex_item_icon_s"),
    camo(
        12,
        "dragon",
        "Dragon",
        "theme_ui/codol/cam_dragon_item_icon_s",
    ),
    camo(13, "web", "Spiderweb", "theme_ui/codol/weapon_detail_13"),
    camo(14, "bark", "Bark", "theme_ui/codol/weapon_detail_14"),
    camo(
        15,
        "snakeskin",
        "Snakeskin",
        "theme_ui/codol/weapon_detail_15",
    ),
    camo(
        16,
        "cracked",
        "Cracked Earth",
        "theme_ui/codol/weapon_detail_16",
    ),
    camo(
        17,
        "paisley",
        "Paisley",
        "theme_ui/codol/cam_pattern_item_icon_s",
    ),
    camo(
        18,
        "mirror",
        "Mirror",
        "theme_ui/codol/cam_pattern2_item_icon_s",
    ),
    camo(
        19,
        "nebula",
        "Nebula",
        "theme_ui/codol/cam_nebula_item_icon_s",
    ),
    camo(
        20,
        "lava",
        "Lava",
        "theme_ui/codol/cam_pattern3_item_icon_s",
    ),
    camo(
        21,
        "blossom",
        "Blossom",
        "theme_ui/codol/cam_paiting_item_icon_s",
    ),
    camo(25, "gift", "Gift Wrap", "theme_ui/codol/weapon_detail_25"),
    camo(30, "gold", "Gold", "theme_ui/codol/cam_gold_item_icon_s"),
];

/// The material CoD Online draws `plain` with in camo `number`:
/// `mc/mtl_wea_m4_m4_blk` becomes `mc/mtl_wea_m4_m4_07`, or `_gld` in gold.
pub(crate) fn codol_camo_material(plain: &str, number: u8) -> Option<String> {
    let stem = plain.strip_suffix("_blk")?;
    Some(match number {
        30 => format!("{stem}_gld"),
        number => format!("{stem}_{number:02}"),
    })
}

/// Every camo jmod knows of `namespace`'s guns, in menu order.
pub fn camos_of(namespace: AssetNamespace) -> &'static [Camo] {
    match namespace {
        AssetNamespace::Iw4 => MW2,
        AssetNamespace::Codol => CODOL,
        _ => &[],
    }
}

pub fn camo_by_key(namespace: AssetNamespace, key: &str) -> Option<&'static Camo> {
    camos_of(namespace).iter().find(|camo| camo.key == key)
}

pub fn camo_by_number(namespace: AssetNamespace, number: u8) -> Option<&'static Camo> {
    camos_of(namespace)
        .iter()
        .find(|camo| camo.number == number)
}

/// How a class names no camo.
pub const NO_CAMO: &str = "camo/none";

impl Camo {
    /// How a class names this camo of `namespace`'s guns (`iw4:camo/desert`).
    pub fn reference(&self, namespace: AssetNamespace) -> String {
        format!("{}:camo/{}", namespace.as_str(), self.key)
    }
}

/// The camo a class names, with the game it is from.
pub fn camo_by_reference(reference: &str) -> Option<(AssetNamespace, &'static Camo)> {
    let (namespace, key) = reference.split_once(":camo/")?;
    let namespace = AssetNamespace::parse(namespace)?;
    Some((namespace, camo_by_key(namespace, key)?))
}

/// What a class sends for camo `reference` on `weapon` (`iw4:weapon/m4_mp`):
/// 0 for none, or for another game's.
pub fn camo_number(weapon: &str, reference: &str) -> u8 {
    camo_by_reference(reference)
        .filter(|(namespace, _)| {
            weapon
                .split_once(':')
                .is_some_and(|(game, _)| game == namespace.as_str())
        })
        .map_or(0, |(_, camo)| camo.number)
}

/// A gun's model in one camo: first person and in the world.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CamoModels {
    pub number: u8,
    pub view: Option<String>,
    pub world: Option<String>,
}

/// The materials one camo puts on a game's guns, by plain material name.
pub type CamoSwap = HashMap<String, String>;

#[derive(Clone, Debug, Default)]
pub(crate) struct CamoTable {
    /// By game and camo number.
    swaps: BTreeMap<(u8, u8), (AssetNamespace, CamoSwap)>,
    /// Camos given to guns by name, for games whose guns do not list them.
    guns: HashMap<(AssetNamespace, String), Vec<u8>>,
}

impl CamoTable {
    /// Pairs the materials of a plain model with its camo copy's.
    pub(crate) fn pair(
        &mut self,
        namespace: AssetNamespace,
        number: u8,
        plain: &[Option<asset_core::MaterialKey>],
        worn: &[Option<asset_core::MaterialKey>],
    ) {
        if plain.len() != worn.len() {
            return;
        }
        for (plain, worn) in plain.iter().zip(worn) {
            if let (Some(plain), Some(worn)) = (plain, worn)
                && plain.name != worn.name
            {
                self.add(namespace, number, &plain.name, &worn.name);
            }
        }
    }

    pub(crate) fn add(&mut self, namespace: AssetNamespace, number: u8, plain: &str, worn: &str) {
        let (_, swap) = self
            .swaps
            .entry((namespace as u8, number))
            .or_insert_with(|| (namespace, CamoSwap::new()));
        match swap.entry(plain.to_owned()) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(worn.to_owned());
            }
            std::collections::hash_map::Entry::Occupied(slot) if slot.get() != worn => {
                diag::debug!(
                    World,
                    "camo {number}: {plain} already wears {}, not {worn}",
                    slot.get()
                );
            }
            _ => {}
        }
    }

    pub(crate) fn offer(&mut self, namespace: AssetNamespace, gun: &str, number: u8) {
        let numbers = self.guns.entry((namespace, gun.to_owned())).or_default();
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }

    pub(crate) fn numbers_for(&self, namespace: AssetNamespace, gun: &str) -> &[u8] {
        self.guns
            .get(&(namespace, gun.to_owned()))
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn swap(&self, namespace: AssetNamespace, number: u8) -> Option<&CamoSwap> {
        self.swaps
            .get(&(namespace as u8, number))
            .map(|(_, swap)| swap)
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = (AssetNamespace, u8, &CamoSwap)> {
        self.swaps
            .iter()
            .map(|((_, number), (namespace, swap))| (*namespace, *number, swap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camos_are_numbered_and_keyed_once() {
        for ns in [
            AssetNamespace::Iw4,
            AssetNamespace::T5,
            AssetNamespace::Iw5,
            AssetNamespace::T6,
            AssetNamespace::Iw3,
            AssetNamespace::T4,
            AssetNamespace::Codol,
        ] {
            let camos = camos_of(ns);
            for (i, camo) in camos.iter().enumerate() {
                assert_ne!(camo.number, 0);
                assert!(!camo.key.contains(['\t', ',', ' ']));
                assert!(
                    camos[..i]
                        .iter()
                        .all(|c| c.key != camo.key && c.number != camo.number),
                    "{ns:?} {}",
                    camo.key
                );
            }
        }
    }

    #[test]
    fn a_class_names_its_own_games_camo() {
        assert_eq!(camo_number("iw4:weapon/m4_mp", "iw4:camo/desert"), 2);
        assert_eq!(camo_number("t5:weapon/ak47_mp", "iw4:camo/desert"), 0);
        assert_eq!(camo_number("iw4:weapon/m4_mp", NO_CAMO), 0);
    }

    #[test]
    fn codol_materials_end_in_their_camo() {
        let of = |number| codol_camo_material("mc/mtl_wea_ak47_ak47_blk", number);
        assert_eq!(of(7).as_deref(), Some("mc/mtl_wea_ak47_ak47_07"));
        assert_eq!(of(30).as_deref(), Some("mc/mtl_wea_ak47_ak47_gld"));
        assert_eq!(codol_camo_material("mc/mtl_weapon_ak47", 7), None);
    }

    #[test]
    fn a_copys_materials_pair_with_the_plain_ones() {
        let key = |name: &str| {
            Some(asset_core::MaterialKey {
                namespace: AssetNamespace::Iw4,
                name: name.to_owned(),
            })
        };
        let mut table = CamoTable::default();
        table.pair(
            AssetNamespace::Iw4,
            2,
            &[key("mtl_m4"), key("mtl_sight"), None],
            &[key("mtl_m4_desert"), key("mtl_sight"), None],
        );
        let swap = table.swap(AssetNamespace::Iw4, 2).unwrap();
        assert_eq!(
            swap.get("mtl_m4").map(String::as_str),
            Some("mtl_m4_desert")
        );
        assert_eq!(swap.len(), 1);
        assert!(table.swap(AssetNamespace::Iw4, 1).is_none());
    }
}

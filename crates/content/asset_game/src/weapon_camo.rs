//! Weapon camos: which ones each game has, which guns wear them, and the
//! materials each one swaps in.
//!
//! A camo never changes a gun's shape, only its materials, so a drawn gun
//! keeps its plain model and has its materials exchanged. MW2 ships a whole
//! copy of the gun for each camo; the exchange is read from those copies.
//! The other games' camos come as materials (`WeaponRegistry::add_camos`).

use crate::AssetNamespace;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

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

/// CoD4's, by the ending of their materials (`mc/mtl_weapon_ak47_brock`).
const COD4: &[Camo] = &[
    camo(1, "brock", "Desert", "theme_ui/iw3/ui_camo_brock"),
    camo(2, "bshdwl", "Woodland", "theme_ui/iw3/ui_camo_bshdwl"),
    camo(3, "bwmrpt", "Digital", "theme_ui/iw3/ui_camo_bwmrpt"),
    camo(4, "cmdtgr", "Red Tiger", "theme_ui/iw3/ui_camo_cmdtgr"),
    camo(5, "stagger", "Blue Tiger", "theme_ui/iw3/ui_camo_stagger"),
    camo(6, "gold", "Gold", "theme_ui/iw3/ui_camo_gold"),
];

/// MW3's, by the ending of their materials.
const MW3: &[Camo] = &[
    camo(
        1,
        "classic",
        "Classic",
        "theme_ui/iw5/weapon_camo_menu_classic",
    ),
    camo(2, "snow", "Snow", "theme_ui/iw5/weapon_camo_menu_snow"),
    camo(
        3,
        "multi",
        "Multicam",
        "theme_ui/iw5/weapon_camo_menu_multi",
    ),
    camo(
        4,
        "d_urban",
        "Digital Urban",
        "theme_ui/iw5/weapon_camo_menu_d_urban",
    ),
    camo(5, "hex", "Hex", "theme_ui/iw5/weapon_camo_menu_hex"),
    camo(6, "choco", "Choco", "theme_ui/iw5/weapon_camo_menu_choco"),
    camo(
        7,
        "marine",
        "Marine",
        "theme_ui/iw5/weapon_camo_menu_marine",
    ),
    camo(8, "snake", "Snake", "theme_ui/iw5/weapon_camo_menu_snake"),
    camo(
        9,
        "winter",
        "Winter",
        "theme_ui/iw5/weapon_camo_menu_winter",
    ),
    camo(10, "blue", "Blue", "theme_ui/iw5/weapon_camo_menu_blue"),
    camo(11, "red", "Red", "theme_ui/iw5/weapon_camo_menu_red"),
    camo(
        12,
        "autumn",
        "Autumn",
        "theme_ui/iw5/weapon_camo_menu_autumn",
    ),
    camo(13, "gold", "Gold", "theme_ui/iw5/weapon_camo_menu_gold"),
];

/// BO1's.
const BO1: &[Camo] = &[
    camo(
        1,
        "dusty",
        "Dusty",
        "theme_ui/t5/menu_mp_weapons_camo_dusty",
    ),
    camo(2, "icy", "Ice", "theme_ui/t5/menu_mp_weapons_camo_icy"),
    camo(
        3,
        "olive",
        "Olive",
        "theme_ui/t5/menu_mp_weapons_camo_olive",
    ),
    camo(
        4,
        "nevada",
        "Nevada",
        "theme_ui/t5/menu_mp_weapons_camo_nevada",
    ),
    camo(
        5,
        "sahara",
        "Sahara",
        "theme_ui/t5/menu_mp_weapons_camo_sahara",
    ),
    camo(6, "erdl", "ERDL", "theme_ui/t5/menu_mp_weapons_camo_erdl"),
    camo(
        7,
        "tiger",
        "Tiger",
        "theme_ui/t5/menu_mp_weapons_camo_tiger",
    ),
    camo(
        8,
        "berlin",
        "Berlin",
        "theme_ui/t5/menu_mp_weapons_camo_berlin",
    ),
    camo(
        9,
        "warsaw",
        "Warsaw",
        "theme_ui/t5/menu_mp_weapons_camo_warsaw",
    ),
    camo(
        10,
        "siberia",
        "Siberia",
        "theme_ui/t5/menu_mp_weapons_camo_siberia",
    ),
    camo(
        11,
        "yukon",
        "Yukon",
        "theme_ui/t5/menu_mp_weapons_camo_yukon",
    ),
    camo(
        12,
        "woodland",
        "Woodland",
        "theme_ui/t5/menu_mp_weapons_camo_wood",
    ),
    camo(
        13,
        "flora",
        "Flora",
        "theme_ui/t5/menu_mp_weapons_camo_flora",
    ),
    camo(14, "gold", "Gold", "theme_ui/t5/menu_mp_weapons_camo_gold"),
];

/// BO2's, numbered as in its own weapon options table.
const BO2: &[Camo] = &[
    camo(
        1,
        "multicam",
        "DEVGRU",
        "theme_ui/t6/menu_camo_multicam_pattern",
    ),
    camo(
        2,
        "atacs",
        "A-TACS AU",
        "theme_ui/t6/menu_camo_atacs_pattern",
    ),
    camo(3, "erdl", "ERDL", "theme_ui/t6/menu_camo_erdl_pattern"),
    camo(
        4,
        "siberia",
        "Siberia",
        "theme_ui/t6/menu_camo_siberia_pattern",
    ),
    camo(5, "choco", "Choco", "theme_ui/t6/menu_camo_choco_pattern"),
    camo(
        6,
        "tiger_blue",
        "Blue Tiger",
        "theme_ui/t6/menu_camo_tiger_blue_pattern",
    ),
    camo(
        7,
        "matuka",
        "Bloodshot",
        "theme_ui/t6/menu_camo_matuka_pattern",
    ),
    camo(
        8,
        "ghostex",
        "Ghostex: Delta 6",
        "theme_ui/t6/menu_camo_ghostex_pattern",
    ),
    camo(
        9,
        "kryptek",
        "Kryptek: Typhon",
        "theme_ui/t6/menu_camo_kryptek_pattern",
    ),
    camo(10, "carbon", "Carbon Fiber", "theme_ui/t6/menu_camo_carbon"),
    camo(
        11,
        "blossom",
        "Cherry Blossom",
        "theme_ui/t6/menu_camo_blossom_pattern",
    ),
    camo(
        12,
        "artofwar",
        "Art of War",
        "theme_ui/t6/menu_camo_artofwar_pattern",
    ),
    camo(13, "ronin", "Ronin", "theme_ui/t6/menu_camo_ronin_pattern"),
    camo(
        14,
        "skulls",
        "Skulls",
        "theme_ui/t6/menu_camo_skulls_pattern",
    ),
    camo(15, "gold", "Gold", "theme_ui/t6/menu_camo_gold_pattern"),
    camo(16, "diamond", "Diamond", "theme_ui/t6/menu_camo_diamond"),
    camo(
        17,
        "elite1",
        "Elite Member",
        "theme_ui/t6/menu_camo_bo2_elite_pattern",
    ),
    camo(
        18,
        "collectors",
        "CE Digital",
        "theme_ui/t6/menu_camo_bo2_collectors_pattern",
    ),
    camo(
        19,
        "mango",
        "Jungle Warfare",
        "theme_ui/t6/menu_camo_mtx_mil",
    ),
    camo(20, "ukpunk", "UK Punk", "theme_ui/t6/menu_camo_mtx_punk"),
    camo(
        21,
        "benjamins",
        "Benjamins",
        "theme_ui/t6/menu_camo_mtx_ben",
    ),
    camo(
        22,
        "muertos",
        "Dia De Muertos",
        "theme_ui/t6/menu_camo_mtx_dayofdead",
    ),
    camo(23, "graffiti", "Graffiti", "theme_ui/t6/menu_camo_mtx_graf"),
    camo(24, "kawaii", "Kawaii", "theme_ui/t6/menu_camo_mtx_kawaii"),
    camo(
        25,
        "partyrock",
        "Party Rock",
        "theme_ui/t6/menu_camo_mtx_partyrock",
    ),
    camo(
        26,
        "zombies",
        "Zombies",
        "theme_ui/t6/menu_camo_mtx_zombies",
    ),
    camo(27, "viper", "Viper", "theme_ui/t6/menu_camo_mtx_snake"),
    camo(28, "bacon", "Bacon", "theme_ui/t6/menu_camo_mtx_bacon"),
    camo(29, "ghost", "Ghosts", "theme_ui/t6/menu_camo_mtx_ghost_128"),
    camo(30, "paladin", "Paladin", "theme_ui/t6/menu_camo_mtx_armor"),
    camo(
        31,
        "cybertron",
        "Cyborg",
        "theme_ui/t6/menu_camo_mtx_cybertron",
    ),
    camo(32, "dragon", "Dragon", "theme_ui/t6/menu_camo_mtx_dragon"),
    camo(33, "comics", "Comics", "theme_ui/t6/menu_camo_mtx_comics"),
    camo(34, "aqua", "Aqua", "theme_ui/t6/menu_camo_mtx3_aqua"),
    camo(35, "breach", "Breach", "theme_ui/t6/menu_camo_mtx3_breach"),
    camo(36, "coyote", "Coyote", "theme_ui/t6/menu_camo_mtx3_dcoyote"),
    camo(37, "zulu", "Glam", "theme_ui/t6/menu_camo_mtx3_zulu"),
    camo(
        38,
        "massacre2",
        "Rogue",
        "theme_ui/t6/menu_camo_mtx3_massacre",
    ),
    camo(
        39,
        "etching",
        "Pack-a-Punch",
        "theme_ui/t6/menu_camo_mtx3_pap",
    ),
    camo(
        40,
        "wanted",
        "Dead Man's Hand",
        "theme_ui/t6/menu_camo_mtx_dmh",
    ),
    camo(
        41,
        "jungletiger",
        "Beast",
        "theme_ui/t6/menu_camo_mtx_beast",
    ),
    camo(42, "octane", "Octane", "theme_ui/t6/menu_camo_mtx_octane"),
    camo(
        43,
        "toxic",
        "Weaponized 115",
        "theme_ui/t6/menu_camo_mtx_w115",
    ),
    camo(
        44,
        "mystic",
        "Afterlife",
        "theme_ui/t6/menu_camo_mtx_afterlife",
    ),
    camo(
        45,
        "roxann",
        "Roxann",
        "theme_ui/t6/menu_camo_mtx_roxann_128",
    ),
];

/// Where a BO2 gun's camo asset keeps a camo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bo2Camo {
    /// A pattern laid over the gun's own materials.
    Pattern(usize),
    /// Materials that take the place of the gun's.
    Material(usize),
}

pub fn bo2_camo(number: u8) -> Option<Bo2Camo> {
    use Bo2Camo::{Material as M, Pattern as P};
    const ROWS: [Bo2Camo; 45] = [
        P(0),
        P(1),
        P(2),
        P(3),
        P(4),
        P(5),
        P(6),
        P(7),
        P(8),
        M(1),
        P(9),
        P(10),
        P(11),
        P(12),
        M(0),
        M(2),
        P(14),
        P(13),
        P(16),
        P(17),
        P(18),
        M(7),
        P(20),
        P(21),
        P(22),
        P(23),
        P(15),
        M(5),
        M(4),
        M(6),
        M(9),
        M(11),
        P(30),
        P(31),
        P(32),
        P(33),
        P(34),
        P(35),
        M(10),
        P(38),
        P(37),
        P(36),
        M(13),
        M(14),
        P(39),
    ];
    ROWS.get(usize::from(number).checked_sub(1)?).copied()
}

/// The pattern a BO1 camo lays over a gun's body and the plain colour it
/// gives the rest, by image name. Three are one colour all over.
pub fn bo1_camo_images(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "dusty" => ("solid_camo_dusty", "solid_camo_dusty"),
        "icy" => ("solid_camo_ice", "solid_camo_ice"),
        "olive" => ("solid_camo_od", "solid_camo_od"),
        "nevada" => ("camo_desert_nevada", "solid_camo_desert_nevada"),
        "sahara" => ("camo_desert_sahara", "solid_camo_desert_sahara"),
        "erdl" => ("camo_jungle_erdl", "solid_camo_jungle_erdl"),
        "tiger" => ("camo_jungle_tiger", "solid_camo_jungle_tiger"),
        "berlin" => ("camo_urban_german", "solid_camo_urban_german"),
        "warsaw" => ("camo_urban_warsaw", "solid_camo_urban_warsaw"),
        "siberia" => ("camo_winter_siberia", "solid_camo_winter_siberia"),
        "yukon" => ("camo_winter_yukon", "solid_camo_winter_yukon"),
        "woodland" => ("camo_woodland", "solid_camo_woodland"),
        "flora" => ("camo_woodland_flora", "solid_camo_woodland_flora"),
        _ => return None,
    })
}

/// The material a game's gun part draws with in `camo`, by its plain
/// material's name. CoD Online numbers them (`mc/mtl_wea_m4_m4_blk` becomes
/// `mc/mtl_wea_m4_m4_07`, or `_gld` in gold); CoD4 and MW3 add the camo's
/// name; BO1's are jmod's own copies.
pub fn camo_material(namespace: AssetNamespace, plain: &str, camo: &Camo) -> Option<String> {
    match namespace {
        AssetNamespace::Codol => {
            let stem = plain.strip_suffix("_blk")?;
            Some(match camo.number {
                30 => format!("{stem}_gld"),
                number => format!("{stem}_{number:02}"),
            })
        }
        AssetNamespace::Iw3 | AssetNamespace::Iw5 => Some(format!("{plain}_{}", camo.key)),
        AssetNamespace::T5 | AssetNamespace::T6 => Some(format!("{plain}@{}", camo.key)),
        _ => None,
    }
}

/// The namespace a game's gun material is catalogued in: CoD4 and WaW zones
/// share MW2's.
pub fn camo_material_namespace(namespace: AssetNamespace) -> AssetNamespace {
    match namespace {
        AssetNamespace::Iw3 | AssetNamespace::T4 => AssetNamespace::Iw4,
        other => other,
    }
}

/// Every camo jmod knows of `namespace`'s guns, in menu order.
pub fn camos_of(namespace: AssetNamespace) -> &'static [Camo] {
    match namespace {
        AssetNamespace::Iw4 => MW2,
        AssetNamespace::Codol => CODOL,
        AssetNamespace::Iw3 => COD4,
        AssetNamespace::Iw5 => MW3,
        AssetNamespace::T5 => BO1,
        AssetNamespace::T6 => BO2,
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

/// Where each game's camos start in the numbers a match sends, so that one
/// number names a camo of any game. Never move one: a match of two versions
/// would show the wrong camo.
const FIRST: [(AssetNamespace, u8); 6] = [
    (AssetNamespace::Iw4, 0),
    (AssetNamespace::Iw3, 20),
    (AssetNamespace::Iw5, 40),
    (AssetNamespace::T5, 60),
    (AssetNamespace::T6, 80),
    (AssetNamespace::Codol, 150),
];

/// The games with camos, in menu order.
pub fn camo_games() -> impl Iterator<Item = AssetNamespace> {
    FIRST.iter().map(|(game, _)| *game)
}

/// The number a match sends for a game's camo `number`.
pub fn camo_wire(namespace: AssetNamespace, number: u8) -> u8 {
    FIRST
        .iter()
        .find(|(game, _)| *game == namespace)
        .map_or(0, |(_, first)| first + number)
}

/// How many camos of other games can be on screen at once. Each costs every
/// gun material a spare copy.
pub const CAMO_SLOTS: usize = 10;
const FIRST_SLOT: u8 = 200;

/// The place of slot `slot`'s materials among the swaps.
pub fn camo_slot_place(slot: usize) -> u8 {
    FIRST_SLOT + slot as u8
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

/// What a match sends for camo `reference`, 0 for none.
pub fn camo_number(reference: &str) -> u8 {
    camo_by_reference(reference).map_or(0, |(game, camo)| camo_wire(game, camo.number))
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

/// Which camo of another game each slot shows, and when it was last asked for.
#[derive(Debug, Default)]
struct Slots {
    shown: [(u8, u64); CAMO_SLOTS],
    clock: u64,
}

impl Slots {
    /// The slot showing camo `number`, or else the one longest unused.
    fn take(&mut self, number: u8) -> usize {
        self.clock += 1;
        let slot = (0..CAMO_SLOTS)
            .find(|slot| self.shown[*slot].0 == number)
            .or_else(|| (0..CAMO_SLOTS).min_by_key(|slot| self.shown[*slot].1))
            .unwrap_or(0);
        self.shown[slot] = (number, self.clock);
        slot
    }
}

#[derive(Clone, Debug, Default)]
pub struct CamoTable {
    slots: Arc<Mutex<Slots>>,
    /// Camos of any game that show in a slot.
    in_slots: Vec<u8>,
    /// By the gun's game and the camo's number, or a slot's place.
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

    pub fn add(&mut self, namespace: AssetNamespace, number: u8, plain: &str, worn: &str) {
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

    pub fn offer(&mut self, namespace: AssetNamespace, gun: &str, number: u8) {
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

    pub fn swap(&self, namespace: AssetNamespace, number: u8) -> Option<&CamoSwap> {
        self.swaps
            .get(&(namespace as u8, number))
            .map(|(_, swap)| swap)
    }

    /// Lets `number` show in a slot on guns without materials for it.
    pub fn allow_in_slots(&mut self, number: u8) {
        if !self.in_slots.contains(&number) {
            self.in_slots.push(number);
        }
    }

    pub(crate) fn worn(&self, namespace: AssetNamespace, number: u8) -> Option<u8> {
        if number == 0 {
            return None;
        }
        if self.swap(namespace, number).is_some() {
            return Some(number);
        }
        self.swap(namespace, FIRST_SLOT)?;
        self.in_slots.contains(&number).then(|| {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            camo_slot_place(slots.take(number))
        })
    }

    pub(crate) fn slots(&self) -> [u8; CAMO_SLOTS] {
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.shown.map(|(number, _)| number)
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
    fn every_bo2_camo_has_a_place_of_its_own() {
        let places: Vec<_> = BO2
            .iter()
            .map(|camo| bo2_camo(camo.number).expect(camo.key))
            .collect();
        for (index, place) in places.iter().enumerate() {
            assert!(!places[..index].contains(place), "{}", BO2[index].key);
        }
        assert_eq!(bo2_camo(0), None);
        assert_eq!(bo2_camo(BO2.len() as u8 + 1), None);
    }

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
    fn every_camo_has_a_number_of_its_own() {
        let mut seen = std::collections::BTreeSet::new();
        for game in camo_games() {
            for camo in camos_of(game) {
                let wire = camo_wire(game, camo.number);
                assert!(wire != 0 && wire < FIRST_SLOT, "{}", camo.key);
                assert!(seen.insert(wire), "{game:?} {}", camo.key);
            }
        }
        assert_eq!(camo_number("iw4:camo/desert"), 2);
        assert_ne!(camo_number("iw5:camo/hex"), 0);
        assert_eq!(camo_number(NO_CAMO), 0);
    }

    #[test]
    fn a_slot_keeps_its_camo_until_every_other_is_newer() {
        let mut table = CamoTable::default();
        let gun = AssetNamespace::T4;
        for slot in 0..CAMO_SLOTS {
            table.add(gun, camo_slot_place(slot), "gun", "worn");
        }
        let numbers = 1..=CAMO_SLOTS as u8 + 1;
        numbers.clone().for_each(|number| table.allow_in_slots(number));
        let first = table.worn(gun, 1).unwrap();
        for number in 2..=CAMO_SLOTS as u8 {
            assert_ne!(table.worn(gun, number), Some(first));
        }
        assert_eq!(table.worn(gun, 1), Some(first), "still shown, and now the newest");
        assert_ne!(table.worn(gun, CAMO_SLOTS as u8 + 1), Some(first));
        assert_eq!(table.worn(gun, 0), None);
        assert_eq!(table.worn(AssetNamespace::Iw4, 1), None, "no copies for it");
    }

    #[test]
    fn camo_materials_are_named_after_the_plain_one() {
        let of = |ns, plain, key| camo_material(ns, plain, camo_by_key(ns, key).unwrap());
        let codol = AssetNamespace::Codol;
        assert_eq!(
            of(codol, "mc/mtl_wea_ak47_ak47_blk", "sog").as_deref(),
            Some("mc/mtl_wea_ak47_ak47_07")
        );
        assert_eq!(
            of(codol, "mc/mtl_wea_ak47_ak47_blk", "gold").as_deref(),
            Some("mc/mtl_wea_ak47_ak47_gld")
        );
        assert_eq!(of(codol, "mc/mtl_weapon_ak47", "sog"), None);
        assert_eq!(
            of(AssetNamespace::Iw5, "mc/mtl_weapon_m4_spr", "d_urban").as_deref(),
            Some("mc/mtl_weapon_m4_spr_d_urban")
        );
    }

    #[test]
    fn every_bo1_camo_but_gold_has_its_images() {
        for camo in camos_of(AssetNamespace::T5) {
            assert_eq!(bo1_camo_images(camo.key).is_none(), camo.key == "gold");
        }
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

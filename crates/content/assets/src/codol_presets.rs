//! Ready-made characters for CoD Online's Character screen. Its wardrobe is
//! hundreds of loose items; each preset is one coherent set, put together
//! around the pieces the game itself names alike (`fja_pro`, `fpa_pro`,
//! `ves_pro`). Every slot is given, so picking one replaces the whole look.

use crate::codol_characters::{GENDER, LOOK_SLOTS, Look, WOMAN, menu_items};

/// One character: its names, side, wearer, and the item of each slot in
/// [`LOOK_SLOTS`]'s order without the slot's prefix (`none` for empty).
struct Preset {
    english: &'static str,
    chinese: &'static str,
    side: &'static str,
    woman: bool,
    items: [&'static str; 9],
}

const fn preset(
    english: &'static str,
    chinese: &'static str,
    side: &'static str,
    woman: bool,
    items: [&'static str; 9],
) -> Preset {
    Preset { english, chinese, side, woman, items }
}

/// Head, headgear, eyewear, jacket, vest, rig, gloves, trousers, boots.
#[rustfmt::skip]
const PRESETS: &[Preset] = &[
    preset("GHOST", "幽灵", "tf", false, ["ghost", "none", "ghost", "ghost", "spcs", "spcsassault", "tactical", "alpha", "standard"]),
    preset("SOAP", "肥皂", "tf", false, ["soap", "soap", "none", "soapshirt", "none", "none", "fingerless", "pants", "standard"]),
    preset("CAPTAIN PRICE", "普莱斯队长", "tf", false, ["price", "boonie", "none", "bdurolled", "ceramdisk", "ceramdiskassault", "leather", "pants", "support"]),
    preset("TASK FORCE RIFLEMAN", "特遣步枪手", "tf", false, ["veiga", "usmc", "ski", "alpha", "ceramdisk", "ceramdiskassault", "tactical", "alpha", "standard"]),
    preset("PRO OPERATOR", "专业干员", "tf", false, ["sean", "composite", "ski", "pro", "pro", "proassault", "tactical", "pro", "conceptb"]),
    preset("LIGHT RECON", "轻装侦察兵", "tf", false, ["victor", "victor", "none", "lw", "lw", "lwsmg", "lw", "lw", "climb"]),
    preset("MARKSMAN", "狙击手", "tf", false, ["simohayha", "none", "none", "sniper", "sniper", "sniperghillie", "fingerless", "sniper", "standard"]),
    preset("FIELD UNIFORM", "作战服", "tf", false, ["odom", "boonie", "none", "zuozhanfu", "kevlar", "kevlarassault", "tactical", "zuozhanfu", "standard"]),
    preset("NAVY SEAL", "海豹队员", "tf", false, ["sean", "bandana", "aviators", "seal", "none", "none", "worn", "board", "climb"]),
    preset("UNDERCOVER", "便衣", "tf", false, ["odom", "baseball", "aviators", "jeans", "none", "none", "hands", "soccomjeans", "converse"]),
    preset("GHOST (WOMAN)", "幽灵（女）", "tf", true, ["ghost", "none", "ghost", "ghost", "spcs", "spcsassault", "tactical", "alpha", "standard"]),
    preset("ALPHA (WOMAN)", "阿尔法（女）", "tf", true, ["gill", "gill", "none", "alpha", "none", "none", "fingerless", "alpha", "conceptb"]),
    preset("RIFLEWOMAN", "女步枪手", "tf", true, ["fuller", "usmc", "ski", "bdurolled", "ceramdisk", "ceramdiskassault", "tactical", "pants", "standard"]),
    preset("SCOUT (WOMAN)", "女侦察兵", "tf", true, ["jo", "jo", "none", "bdurolled", "kevlar", "kevlarsmg", "fingerless", "pants", "support"]),
    preset("OFF DUTY (WOMAN)", "便衣（女）", "tf", true, ["chow", "chow", "aviators", "codotshirt", "none", "none", "hands", "soccomjeans", "martens"]),

    preset("SHADOW TROOPER", "影子士兵", "sc", false, ["standard", "tactical", "none", "standard", "base", "baseassault", "tactical", "standard", "standard"]),
    preset("HEAVY", "重装兵", "sc", false, ["socomc", "swat", "none", "acu", "acu", "acuassault", "acu", "acu", "standard"]),
    preset("LIGHT ASSAULT", "轻装突击兵", "sc", false, ["jung", "mich", "none", "lwscar", "lwscar", "lwscarsmg", "lwscar", "lwscar", "standard"]),
    preset("SHADOW SNIPER", "影子狙击手", "sc", false, ["mawhinney", "none", "none", "sniperscar", "sniperscar", "sniperscghillie", "fingerless", "sniperscar", "regular"]),
    preset("MERCENARY", "雇佣兵", "sc", false, ["standard", "merc", "merc", "alphascar", "iotv", "iotvassault", "fingerless", "soccomarmy", "desert"]),
    preset("CYBER", "科技兵", "sc", false, ["concept", "concept", "concept", "techno", "none", "none", "typea", "technoa", "concepta"]),
    preset("CAMOUFLAGE UNIFORM", "迷彩服", "sc", false, ["runfa", "beret", "none", "buduifu", "hmpe", "hmpeassault", "tactical", "buduifu", "standard"]),
    preset("ENFORCER", "执法者", "sc", false, ["tutt", "none", "sunglasses", "price", "none", "none", "fingerless", "blkjeans", "regular"]),
    preset("BRAWLER", "斗士", "sc", false, ["hjelmaa", "hjelmaa", "none", "ustshirt", "iotv", "iotvshotgun", "fingerless", "blkjeans", "regular"]),
    preset("SHADOW TROOPER (WOMAN)", "影子士兵（女）", "sc", true, ["standard", "tactical", "none", "standard", "base", "baseassault", "tactical", "standard", "standard"]),
    preset("MERCENARY (WOMAN)", "雇佣兵（女）", "sc", true, ["standard", "merc", "merc", "alphascar", "iotv", "iotvassault", "fingerless", "soccomarmy", "regular"]),
    preset("OFFICER (WOMAN)", "军官（女）", "sc", true, ["shipley", "beret", "none", "standard", "hmpe", "hmpesmg", "tactical", "standard", "standard"]),
    preset("ENFORCER (WOMAN)", "执法者（女）", "sc", true, ["hollas", "hollas", "sunglasses", "price", "none", "none", "fingerless", "blkjeans", "regular"]),
    preset("BRAWLER (WOMAN)", "斗士（女）", "sc", true, ["yan", "yan", "none", "ustshirt", "none", "none", "fingerless", "technob", "concepta"]),
];

impl Preset {
    fn look(&self) -> Look {
        let mut look = Look { side: self.side.to_owned(), items: Vec::new() }
            .with(GENDER, self.woman.then_some(WOMAN));
        for ((slot, _), item) in LOOK_SLOTS.iter().zip(self.items) {
            look = look.with(slot, Some(&format!("{slot}_{item}")));
        }
        look
    }
}

/// The presets of `side` (name in English, in Chinese, outfit key) whose
/// items the installed game has; empty until its wardrobe has been read.
pub fn presets(side: &str) -> Vec<(&'static str, &'static str, String)> {
    PRESETS
        .iter()
        .filter(|preset| preset.side == side)
        .filter_map(|preset| {
            let look = preset.look();
            let missing = missing_items(&look)?;
            missing.is_empty().then(|| (preset.english, preset.chinese, look.key()))
        })
        .collect()
}

/// The items of `look` its wearer cannot choose; `None` before the wardrobe
/// has been read.
fn missing_items(look: &Look) -> Option<Vec<String>> {
    let mut missing = Vec::new();
    for (slot, _) in LOOK_SLOTS {
        let item = look.item(slot).unwrap_or_default();
        if !item.ends_with("_none") && !menu_items(slot, look)?.iter().any(|kept| kept == item) {
            missing.push(item.to_owned());
        }
    }
    Some(missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codol_characters::{NONE, OPTIONAL};

    #[test]
    fn jmod_offers_every_preset() {
        for preset in PRESETS {
            let key = preset.look().key();
            let model = key.strip_prefix("codol:").unwrap();
            assert!(outfits::guests::guest("codol", model).is_some(), "{}: {key}", preset.english);
        }
    }

    #[test]
    fn presets_are_whole_looks_that_round_trip() {
        let mut keys = std::collections::HashSet::new();
        for preset in PRESETS {
            let look = preset.look();
            assert_eq!(Look::parse(&look.key()), Some(look.clone()), "{}", preset.english);
            assert_eq!(look.is_woman(), preset.woman);
            assert!(keys.insert(look.key()), "{} repeats another", preset.english);
            for ((slot, _), item) in LOOK_SLOTS.iter().zip(preset.items) {
                assert!(item != NONE || OPTIONAL.contains(slot), "{} leaves {slot} empty", preset.english);
            }
        }
    }
}

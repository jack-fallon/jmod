//! CoD Online's gun parts, read from its weapon item tables.
//!
//! CoD Online builds a gun from parts. `mp/coweapitemswea.csv` lists each
//! gun with its part slots (muzzle, stock, grip, rail, magazine, sights,
//! scope...), the part each slot starts with and whether it has one.
//! `mp/coweapitems/<slot>.csv` gives every part a gun can take, per camo:
//! the part's world model, its first-person model and the gun bone it
//! mounts on (each part model's root bone is that tag).
//!
//! A gun whose own model is a bare part-built body (`wea_<gun>_<gun>_blk`)
//! wears its slots' starting parts; any part of its slots can be chosen
//! instead. Most guns keep MW2-style one-piece models with their parts
//! built in: those take only parts for the slots that start empty (scopes,
//! lasers, under-barrel pieces, bipods), mounted on top.
//!
//! What a part does is a weapon attachment record (CoD Online's asset type
//! 43), named per gun and part by `mp/coweaponattachmenttable.csv` in its
//! `mp_weapons` zone (`nop` for a part that changes nothing): a list of
//! weapon record fields and their new values ([`CodolAttachEffect`]).

use std::collections::{BTreeMap, HashSet};

use crate::{AssetNamespace, CapturedStringTable};

const WEAPON_TABLE: &str = "mp/coweapitemswea.csv";
const ITEM_TABLE_PREFIX: &str = "mp/coweapitems/";
const BODY_TABLE_PREFIX: &str = "mp/coweapmodels/";
/// (gun with `_mp`, part, attachment record, a number not used here).
const ATTACHMENT_TABLE: &str = "mp/coweaponattachmenttable.csv";
/// The weapon table's first slot column; slots follow as (slot, starting
/// part, "y" when the gun has one) triples.
const FIRST_SLOT_COLUMN: usize = 10;

/// One part a gun can wear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodolPart {
    pub item: String,
    pub slot: String,
    pub world_model: String,
    pub view_model: String,
    /// The gun bone the part mounts on (lower case).
    pub tag: String,
}

/// One part slot of a gun.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodolSlot {
    pub slot: String,
    /// The part the slot starts with.
    pub default: Option<String>,
    /// Every part the slot can hold for this gun, the starting one first.
    pub parts: Vec<CodolPart>,
}

/// A gun's part slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodolGunItems {
    pub secondary: bool,
    /// The bare part-built body (`mp/coweapmodels/<gun>.csv`, camo 0):
    /// world model, first-person model.
    pub body: Option<(String, String)>,
    pub slots: Vec<CodolSlot>,
}

impl CodolGunItems {
    fn find(&self, item: &str) -> Option<(&CodolSlot, &CodolPart)> {
        self.slots.iter().find_map(|slot| {
            slot.parts
                .iter()
                .find(|p| p.item == item)
                .map(|p| (slot, p))
        })
    }

    /// The parts offered as attachments: in a part-built gun any part that
    /// differs from its slot's starting one; in a one-piece gun the parts of
    /// slots that start empty. Parts drawn alike are offered once.
    pub fn offered(&self, part_built: bool) -> Vec<&CodolPart> {
        let mut out = Vec::new();
        for slot in &self.slots {
            if !part_built && slot.default.is_some() {
                continue;
            }
            let start = slot
                .default
                .as_deref()
                .and_then(|item| slot.parts.iter().find(|p| p.item == item));
            let mut seen: HashSet<&str> =
                start.map(|p| p.view_model.as_str()).into_iter().collect();
            for part in &slot.parts {
                if Some(part.item.as_str()) == slot.default.as_deref() {
                    continue;
                }
                if seen.insert(part.view_model.as_str()) {
                    out.push(part);
                }
            }
        }
        out
    }

    /// The parts a gun wears with `chosen` attachments: per slot the chosen
    /// part, else (part-built guns only) the starting one.
    pub fn worn(&self, chosen: &[String], part_built: bool) -> Vec<&CodolPart> {
        let mut out = Vec::new();
        for slot in &self.slots {
            let picked = chosen.iter().find_map(|item| {
                self.find(item)
                    .filter(|(s, _)| s.slot == slot.slot)
                    .map(|(_, part)| part)
            });
            let start = || {
                part_built
                    .then_some(slot.default.as_deref())
                    .flatten()
                    .and_then(|item| slot.parts.iter().find(|p| p.item == item))
            };
            out.extend(picked.or_else(start));
        }
        out
    }

    /// The slot `item` belongs to.
    pub fn slot_of(&self, item: &str) -> Option<&str> {
        self.find(item).map(|(slot, _)| slot.slot.as_str())
    }
}

/// Every CoD Online gun's part slots, keyed by gun name without `_mp`.
#[derive(Clone, Debug, Default)]
pub struct CodolItemTables {
    guns: BTreeMap<String, CodolGunItems>,
    /// (gun without `_mp`, part) -> attachment record.
    attachments: BTreeMap<(String, String), String>,
}

impl CodolItemTables {
    /// Reads the tables captured from CoD Online's weapon zone; empty when
    /// they are not among `tables`.
    pub fn read(tables: &[(AssetNamespace, CapturedStringTable)]) -> Self {
        let codol = || {
            tables
                .iter()
                .filter(|(ns, _)| *ns == AssetNamespace::Codol)
                .map(|(_, table)| table)
        };
        let Some(weapons) = codol().find(|t| t.name.eq_ignore_ascii_case(WEAPON_TABLE)) else {
            return Self::default();
        };
        // (slot, gun with `_mp`) -> parts at camo 0, table order.
        let mut parts: BTreeMap<(String, String), Vec<CodolPart>> = BTreeMap::new();
        for table in codol() {
            let name = table.name.to_ascii_lowercase();
            let Some(stem) = name
                .strip_prefix(ITEM_TABLE_PREFIX)
                .and_then(|rest| rest.strip_suffix(".csv"))
            else {
                continue;
            };
            // `hbs_rangefinder.csv` holds the `hbs` slot's parts.
            let slot = stem.split('_').next().unwrap_or(stem).to_owned();
            if table.columns < 6 {
                continue;
            }
            for row in 0..table.rows as i32 {
                let cell = |col: i32| table.cell(row, col).trim().to_ascii_lowercase();
                let (item, gun, view) = (cell(0), cell(1), cell(4));
                if item.is_empty() || gun.is_empty() || view.is_empty() || cell(2) != "0" {
                    continue;
                }
                parts
                    .entry((slot.clone(), gun))
                    .or_default()
                    .push(CodolPart {
                        item,
                        slot: slot.clone(),
                        world_model: cell(3),
                        view_model: view,
                        tag: cell(5),
                    });
            }
        }
        // Gun with `_mp` -> its body at camo 0.
        let mut bodies: BTreeMap<String, (String, String)> = BTreeMap::new();
        for table in codol() {
            if !table
                .name
                .to_ascii_lowercase()
                .starts_with(BODY_TABLE_PREFIX)
                || table.columns < 4
            {
                continue;
            }
            for row in 0..table.rows as i32 {
                let cell = |col: i32| table.cell(row, col).trim().to_ascii_lowercase();
                if cell(1) == "0" && !cell(3).is_empty() {
                    bodies.entry(cell(0)).or_insert((cell(2), cell(3)));
                }
            }
        }
        let mut guns = BTreeMap::new();
        for row in 0..weapons.rows as i32 {
            let cell = |col: usize| weapons.cell(row, col as i32).trim().to_ascii_lowercase();
            let gun = cell(0);
            let Some(base) = gun.strip_suffix("_mp") else {
                continue;
            };
            let mut items = CodolGunItems {
                secondary: cell(4).ends_with("secondary"),
                body: bodies.get(&gun).cloned(),
                slots: Vec::new(),
            };
            let mut col = FIRST_SLOT_COLUMN;
            while col + 2 < weapons.columns {
                let slot = cell(col);
                let default =
                    Some(cell(col + 1)).filter(|item| !item.is_empty() && cell(col + 2) == "y");
                col += 3;
                if slot.is_empty() || items.slots.iter().any(|s| s.slot == slot) {
                    continue;
                }
                let mut slot_parts = parts
                    .get(&(slot.clone(), gun.clone()))
                    .cloned()
                    .unwrap_or_default();
                if let Some(start) = &default
                    && let Some(at) = slot_parts.iter().position(|p| &p.item == start)
                {
                    let part = slot_parts.remove(at);
                    slot_parts.insert(0, part);
                }
                let mut seen = HashSet::new();
                slot_parts.retain(|p| seen.insert(p.item.clone()));
                items.slots.push(CodolSlot {
                    slot,
                    default,
                    parts: slot_parts,
                });
            }
            guns.insert(base.to_owned(), items);
        }
        let mut attachments = BTreeMap::new();
        for table in codol().filter(|t| t.name.eq_ignore_ascii_case(ATTACHMENT_TABLE)) {
            for row in 0..table.rows as i32 {
                let cell = |col: i32| table.cell(row, col).trim().to_ascii_lowercase();
                let (gun, part, record) = (cell(0), cell(1), cell(2));
                if let Some(base) = gun.strip_suffix("_mp")
                    && !part.is_empty()
                    && !record.is_empty()
                    && record != "nop"
                {
                    attachments.insert((base.to_owned(), part), record);
                }
            }
        }
        Self { guns, attachments }
    }

    /// The attachment record part `part` applies on gun `base` (no `_mp`),
    /// or `None` when the part changes nothing.
    pub fn attachment_record(&self, base: &str, part: &str) -> Option<&str> {
        self.attachments
            .get(&(base.to_owned(), part.to_owned()))
            .map(String::as_str)
    }

    pub fn gun(&self, base: &str) -> Option<&CodolGunItems> {
        self.guns.get(base)
    }

    pub fn guns(&self) -> impl Iterator<Item = (&str, &CodolGunItems)> {
        self.guns.iter().map(|(name, items)| (name.as_str(), items))
    }

    pub fn is_empty(&self) -> bool {
        self.guns.is_empty()
    }
}

/// Whether a CoD Online gun model is a bare part-built body.
pub fn is_codol_part_built(gun_model: &str) -> bool {
    gun_model.trim_start_matches(',').starts_with("wea_")
}

/// Whether a string table is one of CoD Online's gun part tables.
pub fn is_codol_item_table(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("mp/coweapitems")
        || lower.starts_with("mp/cocharitems/")
        || lower.starts_with(BODY_TABLE_PREFIX)
        || lower == ATTACHMENT_TABLE
}

/// One change a CoD Online weapon attachment makes: a field of CoD
/// Online's weapon record, the kind of value it holds and the new value
/// as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodolAttachEffect {
    pub field: u32,
    pub kind: u32,
    pub value: String,
}

/// How a CoD Online attachment value changes its field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CodolAttachValue<'a> {
    /// A name (animation, sound, effect, material), taking the field's place.
    Name(&'a str),
    /// `[=] x`: the field becomes `x`.
    Set(f64),
    /// `[+] x`: `x` is added.
    Add(f64),
    /// `[*] x`: the field is multiplied by `x`.
    Scale(f64),
    /// `[%] x`: grows by the fraction `x` (1 doubles, -0.9 leaves a tenth).
    Grow(f64),
    /// `[r] from to` (or `[fr]`): the field's current name with `from` replaced by
    /// `to` (`<w>` in either stands for the gun, as in
    /// `[r] <w> <w>_gl`: `viewmodel_m4_idle` becomes `viewmodel_m4_gl_idle`).
    Rewrite(&'a str, &'a str),
    /// Text jmod cannot read.
    Other,
}

impl CodolAttachEffect {
    /// The value, read: names lose their `[a]`/`[fs]` marks, numbers their
    /// operation. An empty value changes nothing (`None`).
    pub fn parsed(&self) -> Option<CodolAttachValue<'_>> {
        let value = self.value.trim();
        if value.is_empty() {
            return None;
        }
        let (op, rest) = match value.strip_prefix('[').and_then(|v| v.split_once(']')) {
            Some((op, rest)) => (op, rest.trim()),
            None => ("", value),
        };
        let number = || rest.parse::<f64>().ok();
        Some(match op {
            "=" => number().map_or(CodolAttachValue::Other, CodolAttachValue::Set),
            "+" => number().map_or(CodolAttachValue::Other, CodolAttachValue::Add),
            "*" => number().map_or(CodolAttachValue::Other, CodolAttachValue::Scale),
            "%" => number().map_or(CodolAttachValue::Other, CodolAttachValue::Grow),
            "r" | "fr" => match rest.split_once(char::is_whitespace) {
                Some((from, to)) if !from.is_empty() && !to.trim().is_empty() => {
                    CodolAttachValue::Rewrite(from, to.trim())
                }
                _ => CodolAttachValue::Other,
            },
            "" | "a" | "fs" => match number() {
                Some(n) if op.is_empty() => CodolAttachValue::Set(n),
                _ if rest.is_empty() => return None,
                _ => CodolAttachValue::Name(rest),
            },
            _ => CodolAttachValue::Other,
        })
    }
}

/// An English name for a CoD Online part (its own names are keys into
/// localized text jmod does not read).
pub fn codol_part_caption(item: &str) -> String {
    let item = item.to_ascii_lowercase();
    let (head, rest) = item.split_once('_').unwrap_or((item.as_str(), ""));
    let kind = match head {
        "aco" => "ACOG",
        "red" => "Red Dot",
        "eot" => "Holographic",
        "sco" | "the" => "Scope",
        "hbs" => "Heartbeat",
        "las" => "Laser",
        "sra" => "Rail",
        "gre" => "Grenade Launcher",
        "sho" => "Shotgun",
        "for" => "Foregrip",
        "bip" => "Bipod",
        "muz" => "Muzzle",
        "mag" => "Magazine",
        "sto" => "Stock",
        "iro" => "Iron Sights",
        "gri" => "Grip",
        "rai" => "Rail",
        "cqc" => "Tactical",
        "rof" => "Akimbo",
        _ => "",
    };
    let detail = match (head, rest) {
        ("sco", _) | ("the", _) if rest.contains("the") || head == "the" => "Thermal".to_owned(),
        ("muz", r) if r.starts_with("silencer") => return "Suppressor".to_owned(),
        ("muz", r) if r.starts_with("flashhider") => return "Flash Hider".to_owned(),
        ("muz", r) if r.starts_with("compensator") => return "Compensator".to_owned(),
        ("muz", "bayonet") => return "Bayonet".to_owned(),
        ("mag", r) if r.starts_with("ext") => return "Extended Mags".to_owned(),
        ("mag", r) if r.starts_with("dual") => return "Dual Mags".to_owned(),
        ("mag", "drum") => return "Drum Magazine".to_owned(),
        ("mag", "fmj") => return "FMJ".to_owned(),
        ("mag", "hp") => return "Hollow Point".to_owned(),
        ("iro", r) if r.starts_with("glow") => return "Glow Sights".to_owned(),
        ("sra", "flash") => return "Rail Flashlight".to_owned(),
        ("sra", "hbs") => return "Heartbeat Sensor".to_owned(),
        ("sra", r) if r.contains("laser") => return "Rail Laser".to_owned(),
        ("rof", "akimbo") => return "Akimbo".to_owned(),
        _ => rest.replace('_', " "),
    };
    match (kind, detail.is_empty()) {
        ("", _) => item.replace('_', " ").to_ascii_uppercase(),
        (kind, true) => kind.to_owned(),
        (kind, false) => format!("{kind} {}", detail.to_ascii_uppercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(name: &str, rows: &[&[&str]]) -> (AssetNamespace, CapturedStringTable) {
        let columns = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let mut cells = Vec::new();
        for row in rows {
            for col in 0..columns {
                cells.push(row.get(col).copied().unwrap_or("").to_owned());
            }
        }
        (
            AssetNamespace::Codol,
            CapturedStringTable {
                name: name.to_owned(),
                columns,
                rows: rows.len(),
                cells,
            },
        )
    }

    fn usp_tables() -> Vec<(AssetNamespace, CapturedStringTable)> {
        vec![
            table(
                "mp/coweapitemswea.csv",
                &[&[
                    "usp_mp",
                    "N",
                    "D",
                    "I",
                    "SF_WEAPON_SECONDARY",
                    "47",
                    "39",
                    "28",
                    "63",
                    "99",
                    "muz",
                    "",
                    "n",
                    "mag",
                    "mag_default",
                    "y",
                    "iro",
                    "iro_default",
                    "y",
                    "",
                    "",
                    "",
                ]],
            ),
            table(
                "mp/coweapitems/mag.csv",
                &[
                    &["mag_default", "usp_mp", "0", "mag_w", "mag_v", "TAG_CLIP"],
                    &["mag_default", "usp_mp", "1", "mag_w1", "mag_v1", "TAG_CLIP"],
                    &["mag_hp", "usp_mp", "0", "mag_w", "mag_v", "TAG_CLIP"],
                    &["mag_extusp", "usp_mp", "0", "ext_w", "ext_v", "TAG_CLIP"],
                ],
            ),
            table(
                "mp/coweapitems/muz.csv",
                &[&[
                    "muz_silencerpst",
                    "usp_mp",
                    "0",
                    "sil_w",
                    "sil_v",
                    "TAG_SILENCER",
                ]],
            ),
            table(
                "mp/coweapitems/iro.csv",
                &[&[
                    "iro_default",
                    "usp_mp",
                    "0",
                    "iro_w",
                    "iro_v",
                    "TAG_IRONSIGHT",
                ]],
            ),
        ]
    }

    #[test]
    fn reads_slots_and_starting_parts() {
        let tables = CodolItemTables::read(&usp_tables());
        let usp = tables.gun("usp").expect("usp");
        assert!(usp.secondary);
        let slots: Vec<_> = usp
            .slots
            .iter()
            .map(|s| (s.slot.as_str(), s.default.as_deref()))
            .collect();
        assert_eq!(
            slots,
            [
                ("muz", None),
                ("mag", Some("mag_default")),
                ("iro", Some("iro_default"))
            ]
        );
        let worn: Vec<_> = usp
            .worn(&[], true)
            .iter()
            .map(|p| p.view_model.as_str())
            .collect();
        assert_eq!(worn, ["mag_v", "iro_v"]);
        assert_eq!(usp.worn(&[], false), Vec::<&CodolPart>::new());
        assert_eq!(usp.slot_of("muz_silencerpst"), Some("muz"));
    }

    #[test]
    fn offers_parts_that_look_different() {
        let tables = CodolItemTables::read(&usp_tables());
        let usp = tables.gun("usp").expect("usp");
        let offered: Vec<_> = usp.offered(true).iter().map(|p| p.item.as_str()).collect();
        // `mag_hp` draws as the starting magazine.
        assert_eq!(offered, ["muz_silencerpst", "mag_extusp"]);
        let one_piece: Vec<_> = usp.offered(false).iter().map(|p| p.item.as_str()).collect();
        assert_eq!(one_piece, ["muz_silencerpst"]);
    }

    #[test]
    fn chosen_part_replaces_the_starting_one() {
        let tables = CodolItemTables::read(&usp_tables());
        let usp = tables.gun("usp").expect("usp");
        let worn: Vec<_> = usp
            .worn(&["mag_extusp".into(), "muz_silencerpst".into()], true)
            .iter()
            .map(|p| (p.view_model.as_str(), p.tag.as_str()))
            .collect();
        assert_eq!(
            worn,
            [
                ("sil_v", "tag_silencer"),
                ("ext_v", "tag_clip"),
                ("iro_v", "tag_ironsight")
            ]
        );
    }

    #[test]
    fn captions() {
        assert_eq!(codol_part_caption("muz_silencerpst"), "Suppressor");
        assert_eq!(codol_part_caption("mag_extusp"), "Extended Mags");
        assert_eq!(codol_part_caption("red_pst"), "Red Dot PST");
        assert_eq!(codol_part_caption("aco_ta31"), "ACOG TA31");
        assert!(is_codol_part_built("wea_usp_usp_blk_vmgun"));
        assert!(!is_codol_part_built("viewmodel_m4"));
    }

    #[test]
    fn attachment_values_read() {
        let effect = |value: &str| CodolAttachEffect {
            field: 0,
            kind: 7,
            value: value.to_owned(),
        };
        let read = |value: &str| effect(value).parsed().map(|v| format!("{v:?}"));
        assert_eq!(read("[=] 40"), Some("Set(40.0)".into()));
        assert_eq!(read("[+]-10"), Some("Add(-10.0)".into()));
        assert_eq!(read("[*] 0.90"), Some("Scale(0.9)".into()));
        assert_eq!(read("15"), Some("Set(15.0)".into()));
        assert_eq!(
            read("[fs] viewmodel_ak47_acog_tac_ADS_fire"),
            Some("Name(\"viewmodel_ak47_acog_tac_ADS_fire\")".into())
        );
        assert_eq!(
            read("[a] scope_overlay_cpu"),
            Some("Name(\"scope_overlay_cpu\")".into())
        );
        assert_eq!(
            read("weap_m4silenced_fire_plr"),
            Some("Name(\"weap_m4silenced_fire_plr\")".into())
        );
        assert_eq!(
            read("[r] <w> <w>_tactical"),
            Some("Rewrite(\"<w>\", \"<w>_tactical\")".into())
        );
        assert_eq!(read("[%] -0.900"), Some("Grow(-0.9)".into()));
        assert_eq!(
            read("[fr] <w> <w>_acog"),
            Some("Rewrite(\"<w>\", \"<w>_acog\")".into())
        );
        assert_eq!(read(""), None);
    }
}

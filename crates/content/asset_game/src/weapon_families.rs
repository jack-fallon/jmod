use std::collections::{BTreeMap, HashMap};

use crate::{AssetKey, AssetKind, AssetNamespace, CacAuthoredCategory, CapturedStringTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadoutRules {
    pub max_attachments: usize,
    /// The gun's Gunfighter wildcard: one more, where the guns are made.
    pub gunfighter: bool,
}

impl Default for LoadoutRules {
    fn default() -> Self {
        // Everything any class can carry.
        Self { max_attachments: 2, gunfighter: true }
    }
}

impl LoadoutRules {
    /// What a class with these perks and this wildcard can put on its
    /// primary, or its secondary.
    pub fn for_gun<'a>(
        perks: impl IntoIterator<Item = &'a str>,
        wildcard: &str,
        secondary: bool,
    ) -> Self {
        let bling = perks.into_iter().any(|perk| perk == "specialty_bling");
        let gunfighter = if secondary {
            "wildcard_secondary_gunfighter"
        } else {
            "wildcard_primary_gunfighter"
        };
        Self {
            max_attachments: if bling { 2 } else { 1 },
            gunfighter: wildcard == gunfighter,
        }
    }

    /// NX1 lets every gun carry two attachments, as if Bling were always on.
    pub fn for_namespace(self, namespace: AssetNamespace) -> Self {
        match namespace {
            // CoD Online fills several part slots on every gun.
            AssetNamespace::Codol => Self {
                max_attachments: self.max_attachments.max(2) + usize::from(self.gunfighter),
                gunfighter: false,
            },
            AssetNamespace::Nx1 => Self {
                max_attachments: self.max_attachments.max(2),
                gunfighter: false,
            },
            // The other games' guns come with two at most, so Gunfighter
            // gives a gun its second without Bling.
            _ => Self {
                max_attachments: (self.max_attachments + usize::from(self.gunfighter)).min(2),
                gunfighter: false,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FamilyKey {
    pub namespace: AssetNamespace,
    pub base: String,
}

impl FamilyKey {
    pub fn new(namespace: AssetNamespace, base: &str) -> Self {
        let base = base.to_ascii_lowercase();
        let base = base.strip_suffix("_mp").unwrap_or(&base).to_owned();
        Self { namespace, base }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        if let Ok(key) = AssetKey::parse(raw) {
            return (key.kind == AssetKind::Weapon)
                .then(|| Self::new(key.namespace, key.logical_name()));
        }
        let (game, name) = raw.split_once(':')?;
        let namespace = AssetNamespace::parse(game)?;
        (!name.is_empty() && !name.contains('/')).then(|| Self::new(namespace, name))
    }

    pub fn short(&self) -> String {
        let game = self.namespace.as_str();
        let name = self
            .base
            .strip_prefix(game)
            .and_then(|rest| rest.strip_prefix('_'))
            .unwrap_or(&self.base);
        format!("{game}:{name}")
    }

    pub fn asset_key(&self) -> String {
        format!("{}:weapon/{}_mp", self.namespace.as_str(), self.base)
    }
}

impl core::fmt::Display for FamilyKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.asset_key())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FamilySlot {
    Primary,
    Secondary,
    Lethal,
    Tactical,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentChoice {
    pub name: String,
    pub point: String,
    pub caption_key: String,
    pub icon: String,
    pub desc_key: String,
    pub order: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeaponFamily {
    pub key: FamilyKey,
    pub item_group: String,
    pub category: Option<CacAuthoredCategory>,
    pub slot: FamilySlot,
    pub display_key: String,
    pub image: String,
    pub base: Option<u32>,
    pub attachments: Vec<AttachmentChoice>,
}

impl WeaponFamily {
    /// The localize key of the family's name. A foreign family's key names
    /// its own game's strings (`t6:localize/WEAPON_AN94`, see
    /// [`crate::LocalizeCatalog::text`]); an IW4 family's stays bare, as the
    /// IW4 menus expect it.
    pub fn name_key(&self) -> String {
        let key = self.display_key.trim_start_matches('@');
        match self.key.namespace {
            AssetNamespace::Iw4 => key.to_owned(),
            namespace => format!("{}:localize/{key}", namespace.as_str()),
        }
    }

    /// The item group Create-a-Class files this family under. COD4 and WaW
    /// ship no class tables, so their families carry none of their own and
    /// take the group of the category read off the weapon's class.
    pub fn cac_item_group(&self) -> String {
        match self.category {
            Some(category) if self.item_group.is_empty() => category.item_group().to_owned(),
            _ => self.item_group.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct WeaponSelection {
    pub family: Option<FamilyKey>,
    pub attachments: Vec<String>,
}

impl WeaponSelection {
    pub fn bare(family: FamilyKey) -> Self {
        Self {
            family: Some(family),
            attachments: Vec::new(),
        }
    }

    pub fn with(family: FamilyKey, attachments: &[String]) -> Self {
        Self {
            family: Some(family),
            attachments: attachments.to_vec(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigurationRefusal {
    UnknownFamily(String),
    UnknownAttachment(String),
    NotOffered(String),
    Incompatible {
        a: String,
        b: String,
    },
    RuleRestricted(String),
    MissingContent(String),
    MissingDependency {
        weapon: String,
        kind: &'static str,
        name: String,
    },
    Unsupported(String),
}

impl ConfigurationRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownFamily(_) => "weapon.unknown_family",
            Self::UnknownAttachment(_) => "weapon.unknown_attachment",
            Self::NotOffered(_) => "weapon.not_offered",
            Self::Incompatible { .. } => "weapon.incompatible",
            Self::RuleRestricted(_) => "weapon.rule_restricted",
            Self::MissingContent(_) => "weapon.missing_content",
            Self::MissingDependency { .. } => "weapon.missing_dependency",
            Self::Unsupported(_) => "weapon.unsupported",
        }
    }
}

impl core::fmt::Display for ConfigurationRefusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownFamily(name) => write!(f, "no weapon family `{name}`"),
            Self::UnknownAttachment(name) => write!(f, "no attachment `{name}` in this game"),
            Self::NotOffered(name) => write!(f, "`{name}` is not offered for this weapon"),
            Self::Incompatible { a, b } => write!(f, "`{a}` and `{b}` cannot be combined"),
            Self::RuleRestricted(why) => write!(f, "not allowed here: {why}"),
            Self::MissingContent(name) => write!(f, "`{name}` is not in the loaded content"),
            Self::MissingDependency { weapon, kind, name } => {
                write!(f, "`{weapon}` names {kind} `{name}`, which is not loaded")
            }
            Self::Unsupported(why) => write!(f, "not supported yet: {why}"),
        }
    }
}

impl std::error::Error for ConfigurationRefusal {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedConfiguration {
    pub id: u32,
    pub selection: WeaponSelection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentOption {
    pub choice: AttachmentChoice,
    pub selected: bool,
    pub toggle: Result<u32, ConfigurationRefusal>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Schema {
    Infinity,
    Treyarch,
}

#[derive(Clone, Debug, Default)]
struct NamespaceTables {
    attachments: BTreeMap<String, AttachmentChoice>,
    forbidden: std::collections::HashSet<(String, String)>,
    partners: HashMap<String, Vec<String>>,
    cosmetics: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WeaponFamilies {
    families: Vec<WeaponFamily>,
    by_key: HashMap<FamilyKey, usize>,
    tables: HashMap<AssetNamespace, NamespaceTables>,
    described: HashMap<u32, WeaponSelection>,
    excluded: Vec<(String, String)>,
}

const IW_OFFERED_COLS: std::ops::RangeInclusive<i32> = 11..=21;

fn schema(namespace: AssetNamespace) -> Schema {
    match namespace {
        AssetNamespace::T5 | AssetNamespace::T6 => Schema::Treyarch,
        _ => Schema::Infinity,
    }
}

fn is_attachment_table(name: &str) -> bool {
    name.eq_ignore_ascii_case("mp/attachmentTable.csv")
}

fn is_combos_table(name: &str) -> bool {
    name.eq_ignore_ascii_case("mp/attachmentCombos.csv")
}

fn t5_point_rank(point: &str) -> u8 {
    match point {
        "top" => 1,
        "bottom" => 2,
        "trigger" => 3,
        "muzzle" => 4,
        _ => 0,
    }
}

fn read_attachments(namespace: AssetNamespace, table: &CapturedStringTable) -> NamespaceTables {
    let mut out = NamespaceTables::default();
    for row in 1..table.rows as i32 {
        let name = table.cell(row, 4).to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let (point, service, cosmetic) = match schema(namespace) {
            Schema::Infinity => {
                let group = table.cell(row, 2);
                (group.to_owned(), group == "none", false)
            }
            Schema::Treyarch => {
                let kind = table.cell(row, 2);
                (
                    table.cell(row, 1).to_owned(),
                    kind != "attachment" || name == "none",
                    kind == "weaponoption",
                )
            }
        };
        if cosmetic {
            out.cosmetics.push(name);
            continue;
        }
        if service {
            continue;
        }
        if schema(namespace) == Schema::Treyarch {
            let partners = table
                .cell(row, 11)
                .split_ascii_whitespace()
                .map(str::to_ascii_lowercase)
                .collect();
            out.partners.insert(name.clone(), partners);
        }
        out.attachments
            .entry(name.clone())
            .or_insert_with(|| AttachmentChoice {
                name,
                point,
                caption_key: table.cell(row, 3).to_owned(),
                icon: table.cell(row, 6).to_owned(),
                desc_key: table.cell(row, 7).to_owned(),
                order: table.cell(row, 9).parse().unwrap_or(row as u32),
            });
    }
    if schema(namespace) == Schema::Infinity {
        for (order, choice) in out.attachments.values_mut().enumerate() {
            choice.order = order as u32;
        }
    }
    out
}

fn read_combos(table: &CapturedStringTable, into: &mut NamespaceTables) {
    for row in 1..table.rows as i32 {
        let a = table.cell(row, 0).to_ascii_lowercase();
        for col in 1..table.columns as i32 {
            if !table.cell(row, col).eq_ignore_ascii_case("no") {
                continue;
            }
            let b = table.cell(col, 0).to_ascii_lowercase();
            if a.is_empty() || b.is_empty() || a == b {
                continue;
            }
            into.forbidden.insert(ordered_pair(&a, &b));
        }
    }
}

fn ordered_pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}

fn infinity_slot(
    namespace: AssetNamespace,
    category: Option<CacAuthoredCategory>,
    offhand: Option<crate::CacOffhandBucket>,
) -> FamilySlot {
    use CacAuthoredCategory as C;
    match category {
        Some(C::Pistol | C::MachinePistol | C::Projectile | C::Special) => FamilySlot::Secondary,
        Some(C::Shotgun) if namespace == AssetNamespace::Iw4 => FamilySlot::Secondary,
        Some(_) => FamilySlot::Primary,
        None => offhand_slot(offhand),
    }
}

fn offhand_slot(offhand: Option<crate::CacOffhandBucket>) -> FamilySlot {
    match offhand {
        Some(crate::CacOffhandBucket::Lethal) => FamilySlot::Lethal,
        Some(crate::CacOffhandBucket::Tactical) => FamilySlot::Tactical,
        None => FamilySlot::Other,
    }
}

pub(crate) trait FamilyContent {
    fn lookup(&self, namespace: AssetNamespace, name: &str) -> Option<u32>;
    fn offhand_class(&self, id: u32) -> i32;
    fn admission(&self, id: u32) -> Result<(), ConfigurationRefusal>;
    fn names_in(&self, namespace: AssetNamespace) -> Vec<(u32, String)>;
    fn iw5_bind(&self, base_id: u32, attachments: &[String]) -> Result<(), ConfigurationRefusal>;
    fn prepared(&self, _selection: &WeaponSelection) -> Option<u32> {
        None
    }
    fn prepared_all(&self) -> Vec<(u32, WeaponSelection)> {
        Vec::new()
    }
    /// MW2-numbered weapon class, inventory type and display key, for games
    /// whose families come from the weapons themselves (COD4).
    fn class_facts(&self, _id: u32) -> Option<(i32, i32, String)> {
        None
    }
    /// The image of the weapon's HUD icon, for games without class tables
    /// to name a menu picture.
    fn hud_image(&self, _id: u32) -> Option<String> {
        None
    }
    /// The weapon's first-person gun model (CoD Online tells part-built
    /// guns by it).
    fn gun_model(&self, _id: u32) -> Option<String> {
        None
    }
}

/// COD4 attachments, named as the `{base}_{attachment}` weapon suffixes.
const IW3_ATTACHMENTS: [(&str, &str); 5] = [
    ("acog", "optic"),
    ("reflex", "optic"),
    ("silencer", "muzzle"),
    ("gl", "underbarrel"),
    ("grip", "underbarrel"),
];

/// COD4 snipers share the rifle class with the assault rifles.
const IW3_SNIPERS: [&str; 5] = ["m40a3", "m21", "dragunov", "remington700", "barrett"];

/// WaW's `{base}_{attachment}` suffixes. `scoped` is left out: a scoped
/// bolt-action is its own sniper rifle in WaW's class menu.
const T4_ATTACHMENTS: [(&str, &str); 10] = [
    ("telescopic", "optic"),
    ("aperture", "optic"),
    ("silenced", "muzzle"),
    ("flash", "muzzle"),
    ("bayonet", "muzzle"),
    ("gl", "underbarrel"),
    ("grip", "underbarrel"),
    ("bipod", "underbarrel"),
    ("bigammo", "magazine"),
    ("sawoff", "barrel"),
];

/// WaW snipers: the scoped bolt-actions and the PTRS-41.
/// Why a weapon the tables or weapon files list is no player's loadout
/// choice, when it is not: killstreak and Juggernaut guns, last-stand and
/// Martyrdom drops, script projectiles and development weapons. Create a
/// Class leaves these out; a saved class holding one falls back to its
/// slot's default when it loads.
pub fn not_a_loadout_choice(base: &str) -> Option<&'static str> {
    let base = base.strip_suffix("_mp").unwrap_or(base).to_ascii_lowercase();
    if SPECIAL_BOMBS.iter().any(|(name, _)| *name == base) {
        return None;
    }
    let has = |word: &str| base.split('_').any(|part| part == word);
    Some(if base.contains("jugg") {
        "Juggernaut killstreak weapon"
    } else if base.ends_with("death") || has("short") {
        "last-stand or Martyrdom drop"
    } else if base.contains("detonator") || base.contains("brick_blaster") {
        "development or detonator weapon"
    } else if base.contains("napalm") || base.contains("blob") {
        "script projectile"
    } else if matches!(base.as_str(), "none" | "defaultweapon" | "default" | "briefcase_bomb" | "killstreak")
        || ["turret", "minigun", "ac130", "airstrike", "artillery", "helicopter", "sentry", "remote", "uav", "airdrop", "carepackage", "strafe", "predator", "dog", "nuke", "lowpoly", "zombie"]
            .iter()
            // WaW's Pack-a-Punched zombies guns (`zombie_mp40_upgraded_zm`)
            // are guns, not the zombies' own weapons.
            .any(|word| has(word) && !(*word == "zombie" && base.ends_with("_upgraded_zm")))
        || base.starts_with("killstreak")
    {
        "killstreak, vehicle or placeholder weapon"
    } else {
        return None;
    })
}

fn t4_sniper(base: &str) -> bool {
    base.ends_with("_scoped") || base == "ptrs41"
}

impl WeaponFamilies {
    pub(crate) fn build(
        tables: &[(AssetNamespace, CapturedStringTable)],
        content: &impl FamilyContent,
    ) -> Self {
        let mut out = Self::default();
        for (namespace, table) in tables {
            if is_attachment_table(&table.name) && !out.tables.contains_key(namespace) {
                out.tables
                    .insert(*namespace, read_attachments(*namespace, table));
            }
        }
        for (namespace, table) in tables {
            if is_combos_table(&table.name) {
                let entry = out.tables.entry(*namespace).or_default();
                if entry.forbidden.is_empty() {
                    read_combos(table, entry);
                }
            }
        }
        for (namespace, table) in tables {
            if crate::is_stats_table_name(&table.name) {
                out.read_stats(*namespace, table, content);
            }
        }
        out.synthesize_from_weapons(AssetNamespace::Iw3, &IW3_ATTACHMENTS, &|b| IW3_SNIPERS.contains(&b), content);
        out.synthesize_from_weapons(AssetNamespace::T4, &T4_ATTACHMENTS, &t4_sniper, content);
        out.synthesize_t5_extras(content);
        for namespace in [AssetNamespace::Iw3, AssetNamespace::T4, AssetNamespace::Iw4, AssetNamespace::Iw5, AssetNamespace::T6] {
            out.synthesize_extras(namespace, content);
        }
        out.read_codol_items(tables, content);
        out.describe_registry(content);
        for family in &out.families {
            let key = family.key.asset_key();
            if let Some(reason) = not_a_loadout_choice(&family.key.base)
                && !out.excluded.iter().any(|(excluded, _)| *excluded == key)
            {
                out.excluded.push((key, reason.to_owned()));
            }
        }
        out
    }

    /// COD4 and WaW ship no class-setup tables, so their families are read
    /// off the weapons: every weapon that is not `{base}_{attachment}`, a
    /// grenade-launcher alt mode or (WaW) a stance-specific bipod mode is a
    /// base, slotted by its weapon class.
    fn synthesize_from_weapons(
        &mut self,
        namespace: AssetNamespace,
        attachment_names: &[(&str, &str)],
        sniper: &dyn Fn(&str) -> bool,
        content: &impl FamilyContent,
    ) {
        use CacAuthoredCategory as C;
        if self.families.iter().any(|f| f.key.namespace == namespace) {
            return;
        }
        let mut names = content.names_in(namespace);
        // Campaign and zombies guns (`at4_sp`, `ray_gun_zm`) are families of
        // their own; see `synthesize_extras`.
        names.retain(|(_, name)| extra_weapon_group(namespace, name).is_none());
        if names.is_empty() {
            return;
        }
        names.sort_by(|a, b| a.1.cmp(&b.1));
        let mut tables = NamespaceTables::default();
        for (order, (name, point)) in attachment_names.iter().enumerate() {
            tables.attachments.insert(
                (*name).to_owned(),
                AttachmentChoice {
                    name: (*name).to_owned(),
                    point: (*point).to_owned(),
                    caption_key: String::new(),
                    icon: String::new(),
                    desc_key: String::new(),
                    order: order as u32,
                },
            );
        }
        let stems: std::collections::HashSet<String> = names
            .iter()
            .map(|(_, n)| n.strip_suffix("_mp").unwrap_or(n).to_owned())
            .collect();
        for (id, name) in &names {
            let base = name.strip_suffix("_mp").unwrap_or(name);
            // Killstreak and script weapons COD4 types as rifles.
            if base.starts_with("gl_")
                || base.contains("_bipod_")
                || matches!(
                    base,
                    "none"
                        | "defaultweapon"
                        | "artillery"
                        | "location_selector"
                        | "destructible_car"
                        | "airstrike"
                        | "helicopter"
                        | "radar"
                )
            {
                continue;
            }
            if let Some((stem, att)) = base.rsplit_once('_')
                && tables.attachments.contains_key(att)
                && stems.contains(stem)
            {
                continue;
            }
            let Some((weap_class, inventory, display)) = content.class_facts(*id) else {
                continue;
            };
            let category = match weap_class {
                0 if sniper(base) => Some(C::Sniper),
                0 => Some(C::Assault),
                1 => Some(C::Sniper),
                2 => Some(C::Lmg),
                3 => Some(C::Smg),
                4 => Some(C::Shotgun),
                5 => Some(C::Pistol),
                7 => Some(C::Projectile),
                _ => None,
            };
            // Inventory 1 is offhand; the RPG is an item (2) in COD4 but a
            // launcher by class, so the class decides everything else.
            let slot = match (inventory, category) {
                (1, _) | (_, None) => {
                    offhand_slot(crate::cac_offhand_bucket(content.offhand_class(*id)))
                }
                (_, Some(C::Pistol | C::Projectile)) => FamilySlot::Secondary,
                (_, Some(_)) => FamilySlot::Primary,
            };
            let key = FamilyKey::new(namespace, base);
            if self.by_key.contains_key(&key) {
                continue;
            }
            if slot == FamilySlot::Other {
                self.excluded
                    .push((key.asset_key(), "not a class slot".to_owned()));
            } else if let Err(refusal) = content.admission(*id) {
                self.excluded.push((key.asset_key(), refusal.to_string()));
            }
            let attachments = tables
                .attachments
                .values()
                .filter(|choice| stems.contains(&format!("{base}_{}", choice.name)))
                .filter(|choice| !attachment_withheld(namespace, &choice.name))
                .cloned()
                .collect();
            self.by_key.insert(key.clone(), self.families.len());
            self.families.push(WeaponFamily {
                key,
                item_group: String::new(),
                category,
                slot,
                display_key: display,
                image: content
                    .hud_image(*id)
                    .map(|image| format!("{}:material/{image}", namespace.as_str()))
                    .unwrap_or_default(),
                base: Some(*id),
                attachments,
            });
        }
        self.tables.insert(namespace, tables);
    }

    /// BO1's zombies (`ray_gun_zm`, `thundergun_upgraded_zm`, `zombie_stg44`)
    /// and campaign (`ppsh_sp`) guns, walked from the zombies and campaign
    /// zones: no class table names them, so each gun is its own family,
    /// slotted by its weapon class like COD4's.
    fn synthesize_t5_extras(&mut self, content: &impl FamilyContent) {
        let mut names = content.names_in(AssetNamespace::T5);
        names.retain(|(_, name)| is_t5_extra_weapon(name));
        // The zombies crossbow's exploding bolt (`explosive_bolt_zm`, named
        // "Semtex"): the crossbow's projectile, no gun of its own.
        names.retain(|(_, name)| !name.contains("explosive_bolt"));
        names.sort_by(|a, b| a.1.cmp(&b.1));
        // A zombies gun that is another loaded gun again (`ak74u_zm` is BO1's
        // AK-74u, `zombie_stg44` WaW's STG-44, `mp40_zm` the campaign MP40)
        // is left out; its Pack-a-Punched version stays.
        let campaign: std::collections::HashSet<String> = names
            .iter()
            .filter_map(|(_, name)| name.strip_suffix("_mp").unwrap_or(name).strip_suffix("_sp").map(str::to_owned))
            .collect();
        let taken: std::collections::HashSet<String> = self
            .families
            .iter()
            .map(|family| family.key.base.trim_start_matches("iw5_").to_owned())
            .collect();
        names.retain(|(_, name)| match t5_zombie_repeat_stem(name) {
            Some(stem) => !taken.contains(&stem) && !campaign.contains(&stem),
            None => true,
        });
        for (id, name) in names {
            self.push_extra(AssetNamespace::T5, id, &name, content);
        }
        // Zombies' special bombs, which `sim::strange_bombs` gives their
        // work in multiplayer.
        for (name, _) in SPECIAL_BOMBS {
            if let Some(id) = content.lookup(AssetNamespace::T5, name) {
                self.push_extra(AssetNamespace::T5, id, name, content);
            }
        }
    }

    /// The campaign, zombies and Special Ops guns jmod borrows from COD4,
    /// WaW, MW2, MW3 and BO2 (`javelin_sp`, `ray_gun_zm`): each its own
    /// family, slotted by its weapon class. A BO2 zombies gun that is a
    /// multiplayer gun again (`an94_zm`) is left out; its Pack-a-Punched
    /// version stays.
    fn synthesize_extras(&mut self, namespace: AssetNamespace, content: &impl FamilyContent) {
        let mut names = content.names_in(namespace);
        names.retain(|(_, name)| extra_weapon_group(namespace, name).is_some());
        // One plain Ray Gun in the menus, BO1's: WaW's and BO2's are left
        // out (WaW's Pack-a-Punched one stays; BO2's has none).
        names.retain(|(_, name)| {
            !(matches!(namespace, AssetNamespace::T4 | AssetNamespace::T6) && name == "ray_gun_zm")
        });
        names.sort_by(|a, b| a.1.cmp(&b.1));
        if namespace == AssetNamespace::T6 {
            let taken: std::collections::HashSet<String> = self
                .families
                .iter()
                .filter(|family| family.key.namespace == AssetNamespace::T6)
                .map(|family| family.key.base.trim_end_matches("_mp").to_owned())
                .collect();
            names.retain(|(_, name)| match t5_zombie_repeat_stem(name) {
                Some(stem) => !taken.contains(&stem),
                None => true,
            });
        }
        for (id, name) in names {
            self.push_extra(namespace, id, &name, content);
        }
    }

    /// CoD Online's guns, from its gun part tables ([`crate::CodolItemTables`]):
    /// a family per gun, its parts as attachments, at most one per slot.
    fn read_codol_items(
        &mut self,
        tables: &[(AssetNamespace, CapturedStringTable)],
        content: &impl FamilyContent,
    ) {
        use CacAuthoredCategory as C;
        let namespace = AssetNamespace::Codol;
        let items = crate::CodolItemTables::read(tables);
        if items.is_empty() {
            return;
        }
        let mut known = NamespaceTables::default();
        let mut by_slot: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (base, gun) in items.guns() {
            let key = FamilyKey::new(namespace, base);
            if self.by_key.contains_key(&key) {
                continue;
            }
            let id = content.lookup(namespace, base);
            let facts = id.and_then(|id| content.class_facts(id));
            let part_built = id
                .and_then(|id| content.gun_model(id))
                .is_some_and(|model| crate::is_codol_part_built(&model));
            let mut attachments = Vec::new();
            for part in gun.offered(part_built) {
                let order = known.attachments.len() as u32;
                let choice = known
                    .attachments
                    .entry(part.item.clone())
                    .or_insert_with(|| AttachmentChoice {
                        name: part.item.clone(),
                        point: part.slot.clone(),
                        caption_key: String::new(),
                        icon: String::new(),
                        desc_key: String::new(),
                        order,
                    })
                    .clone();
                let slot = by_slot.entry(part.slot.clone()).or_default();
                if !slot.contains(&part.item) {
                    slot.push(part.item.clone());
                }
                attachments.push(choice);
            }
            let category = facts.as_ref().and_then(|(weap_class, _, _)| match weap_class {
                0 => Some(C::Assault),
                1 => Some(C::Sniper),
                2 => Some(C::Lmg),
                3 => Some(C::Smg),
                4 => Some(C::Shotgun),
                5 => Some(C::Pistol),
                7 => Some(C::Projectile),
                _ => None,
            });
            let slot = if gun.secondary {
                FamilySlot::Secondary
            } else {
                FamilySlot::Primary
            };
            match id {
                _ if codol_needs_lock_on(base) => {
                    self.excluded.push((key.asset_key(), "no lock-on yet".to_owned()));
                }
                None => self.excluded.push((
                    key.asset_key(),
                    format!("`{base}_mp` is not in the loaded content"),
                )),
                Some(id) if let Err(refusal) = content.admission(id) => {
                    self.excluded.push((key.asset_key(), refusal.to_string()))
                }
                Some(_) => {}
            }
            self.by_key.insert(key.clone(), self.families.len());
            self.families.push(WeaponFamily {
                key,
                item_group: String::new(),
                category,
                slot,
                display_key: facts.map(|(_, _, display)| display).unwrap_or_default(),
                image: id
                    .and_then(|id| content.hud_image(id))
                    .map(|image| format!("{}:material/{image}", namespace.as_str()))
                    .unwrap_or_default(),
                base: id,
                attachments,
            });
        }
        // Its own grenades: the item tables list guns alone.
        for base in ["bouncingbetty", "tabun_gas", "emp_grenade", "scrambler"] {
            let key = FamilyKey::new(namespace, base);
            let Some(id) = content.lookup(namespace, base) else {
                continue;
            };
            let slot = offhand_slot(crate::cac_offhand_bucket(content.offhand_class(id)));
            if slot == FamilySlot::Other || self.by_key.contains_key(&key) {
                continue;
            }
            self.by_key.insert(key.clone(), self.families.len());
            self.families.push(WeaponFamily {
                key,
                item_group: String::new(),
                category: None,
                slot,
                display_key: content.class_facts(id).map(|(_, _, display)| display).unwrap_or_default(),
                image: content
                    .hud_image(id)
                    .map(|image| format!("{}:material/{image}", namespace.as_str()))
                    .unwrap_or_default(),
                base: Some(id),
                attachments: Vec::new(),
            });
        }
        // A slot holds one part.
        for parts in by_slot.values() {
            for (i, a) in parts.iter().enumerate() {
                for b in &parts[i + 1..] {
                    known.forbidden.insert(ordered_pair(a, b));
                }
            }
        }
        self.tables.insert(namespace, known);
    }

    fn push_extra(&mut self, namespace: AssetNamespace, id: u32, name: &str, content: &impl FamilyContent) {
        use CacAuthoredCategory as C;
        let key = FamilyKey::new(namespace, name);
        if self.by_key.contains_key(&key) {
            return;
        }
        let Some((weap_class, inventory, display)) = content.class_facts(id) else {
            return;
        };
        // An alternate mode (an underbarrel launcher, the ACR's heartbeat
        // switched off) rides on its gun; it is no gun of its own.
        let alt_mode = inventory == 3
            || name.contains("camo_off")
            || name.starts_with("m203_")
            || name.starts_with("gl_")
            || name.contains("m7_launcher")
            || name.contains("_gl_");
        if alt_mode && namespace != AssetNamespace::T5 {
            return;
        }
        let sniper = ["l96", "dragunov", "mosin_scope", "_scoped", "m40a3", "remington700", "ptrs41", "barret", "dsr50", "ballista", "svu"]
            .iter()
            .any(|word| name.contains(word));
        let category = match weap_class {
            _ if name.contains("riotshield") => Some(C::Riot),
            0 | 1 if sniper => Some(C::Sniper),
            0 => Some(C::Assault),
            1 => Some(C::Sniper),
            2 => Some(C::Lmg),
            3 => Some(C::Smg),
            4 => Some(C::Shotgun),
            5 => Some(C::Pistol),
            7 => Some(C::Projectile),
            // MW3's M79 is a grenade-class weapon held like a gun.
            6 if inventory != 1 => Some(C::Projectile),
            _ => Some(C::Special),
        };
        let slot = match (inventory, category) {
            _ if name == MONKEY_BOMB => FamilySlot::Lethal,
            (1, _) => offhand_slot(crate::cac_offhand_bucket(content.offhand_class(id))),
            (_, Some(C::Pistol | C::Projectile)) => FamilySlot::Secondary,
            _ => FamilySlot::Primary,
        };
        if slot == FamilySlot::Other {
            self.excluded.push((key.asset_key(), "not a class slot".to_owned()));
        } else if let Err(refusal) = content.admission(id) {
            self.excluded.push((key.asset_key(), refusal.to_string()));
        }
        self.by_key.insert(key.clone(), self.families.len());
        self.families.push(WeaponFamily {
            key,
            item_group: String::new(),
            category,
            slot,
            display_key: display,
            image: content
                .hud_image(id)
                .map(|image| format!("{}:material/{image}", namespace.as_str()))
                .unwrap_or_default(),
            base: Some(id),
            attachments: Vec::new(),
        });
    }

    fn read_stats(
        &mut self,
        namespace: AssetNamespace,
        table: &CapturedStringTable,
        content: &impl FamilyContent,
    ) {
        let known = self.tables.get(&namespace).cloned().unwrap_or_default();
        for row in 1..table.rows as i32 {
            let group = table.cell(row, 2);
            let base = table.cell(row, 4);
            if !group.starts_with("weapon_") || base.is_empty() || base == "weapon_null" {
                continue;
            }
            // T6 marks rows no class may hold (dual-wield halves, killstreak
            // guns) with allocation -1.
            if namespace == AssetNamespace::T6 && table.cell(row, 12) == "-1" {
                continue;
            }
            let key = FamilyKey::new(namespace, base);
            if known.attachments.contains_key(&key.base) || self.by_key.contains_key(&key) {
                continue;
            }
            let base_id = content.lookup(namespace, &key.base);
            let category = crate::cac_category_from_item_group(group);
            let offhand = base_id
                .map(|id| content.offhand_class(id))
                .and_then(crate::cac_offhand_bucket);
            let (slot, offered): (FamilySlot, Vec<String>) = match schema(namespace) {
                Schema::Infinity => (
                    infinity_slot(namespace, category, offhand),
                    IW_OFFERED_COLS
                        .map(|col| table.cell(row, col).to_ascii_lowercase())
                        .filter(|name| !name.is_empty())
                        .collect(),
                ),
                Schema::Treyarch => (
                    match table.cell(row, 13) {
                        "primary" => FamilySlot::Primary,
                        "secondary" => FamilySlot::Secondary,
                        _ => offhand_slot(offhand),
                    },
                    table
                        .cell(row, 8)
                        .split_ascii_whitespace()
                        .map(str::to_ascii_lowercase)
                        // T6 names an attachment after the per-class asset
                        // that carries it (`acog_sniper`, `reflex_pistol`).
                        .map(|name| match name.rsplit_once('_') {
                            Some((attachment, _))
                                if namespace == AssetNamespace::T6
                                    && !known.attachments.contains_key(&name) =>
                            {
                                attachment.to_owned()
                            }
                            _ => name,
                        })
                        .collect(),
                ),
            };
            let mut attachments: Vec<AttachmentChoice> = offered
                .iter()
                .filter_map(|name| known.attachments.get(name).cloned())
                .filter(|choice| !attachment_withheld(namespace, &choice.name))
                .collect();
            attachments.sort_by_key(|choice| choice.order);
            attachments.dedup_by(|a, b| a.name == b.name);
            match base_id {
                None => self.excluded.push((
                    key.asset_key(),
                    format!("authored base `{}` is not in the loaded content", key.base),
                )),
                Some(id) if let Err(refusal) = content.admission(id) => {
                    self.excluded.push((key.asset_key(), refusal.to_string()))
                }
                Some(_) if slot == FamilySlot::Other => self
                    .excluded
                    .push((key.asset_key(), format!("`{group}` is not a class slot"))),
                Some(_) => {}
            }
            self.by_key.insert(key.clone(), self.families.len());
            self.families.push(WeaponFamily {
                key,
                item_group: group.to_owned(),
                category,
                slot,
                display_key: table.cell(row, 3).to_owned(),
                image: table.cell(row, 6).to_owned(),
                base: base_id,
                attachments,
            });
        }
    }

    fn describe_registry(&mut self, content: &impl FamilyContent) {
        let namespaces: Vec<AssetNamespace> = {
            let mut seen: Vec<AssetNamespace> =
                self.families.iter().map(|f| f.key.namespace).collect();
            seen.sort_by_key(|ns| ns.as_str());
            seen.dedup();
            seen
        };
        for namespace in namespaces {
            let mut bases: Vec<&WeaponFamily> = self
                .families
                .iter()
                .filter(|family| family.key.namespace == namespace)
                .collect();
            bases.sort_by_key(|family| std::cmp::Reverse(family.key.base.len()));
            let mut described = Vec::new();
            for (id, name) in content.names_in(namespace) {
                for family in &bases {
                    if let Some(attachments) = self.parse_configuration(family, &name) {
                        described
                            .push((id, WeaponSelection::with(family.key.clone(), &attachments)));
                        break;
                    }
                }
            }
            if namespace == AssetNamespace::Iw5 {
                described.extend(content.prepared_all());
            }
            for (id, selection) in described {
                if self
                    .resolve(&selection, LoadoutRules::default(), content)
                    .is_ok_and(|resolved| resolved.id == id)
                {
                    self.described.insert(id, selection);
                }
            }
        }
    }

    fn parse_configuration(&self, family: &WeaponFamily, name: &str) -> Option<Vec<String>> {
        let name = name.strip_suffix("_mp").unwrap_or(name);
        if name == family.key.base {
            return Some(Vec::new());
        }
        let tables = self.tables.get(&family.key.namespace)?;
        if family.key.namespace == AssetNamespace::T5 && name == format!("{}dw", family.key.base) {
            return Some(vec!["dw".to_owned()]);
        }
        let separator = if family.key.namespace == AssetNamespace::Codol {
            '+'
        } else {
            '_'
        };
        let rest = name.strip_prefix(&family.key.base)?.strip_prefix(separator)?;
        let parts: Vec<String> = rest.split(separator).map(str::to_owned).collect();
        if parts.is_empty()
            || !parts
                .iter()
                .all(|part| tables.attachments.contains_key(part))
        {
            return None;
        }
        let normalized = self.normalize(family.key.namespace, &parts);
        (normalized == parts).then_some(parts)
    }

    pub(crate) fn normalize(
        &self,
        namespace: AssetNamespace,
        attachments: &[String],
    ) -> Vec<String> {
        let mut out: Vec<String> = attachments
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| !name.is_empty() && name != "none")
            .collect();
        out.sort();
        out.dedup();
        if schema(namespace) == Schema::Treyarch {
            let tables = self.tables.get(&namespace);
            out.sort_by_key(|name| {
                tables
                    .and_then(|t| t.attachments.get(name))
                    .map(|choice| t5_point_rank(&choice.point))
                    .unwrap_or(0)
            });
        }
        out
    }

    pub(crate) fn configuration_name(&self, family: &WeaponFamily, attachments: &[String]) -> String {
        if attachments.is_empty() {
            return family.key.base.clone();
        }
        // T5 names its dual-wield guns `pythondw`; T6 `fiveseven_dw`, as
        // any other attachment.
        if family.key.namespace == AssetNamespace::T5 && attachments == ["dw"] {
            return format!("{}dw", family.key.base);
        }
        // CoD Online's part names hold underscores (`muz_silencerpst`).
        if family.key.namespace == AssetNamespace::Codol {
            return format!("{}+{}", family.key.base, attachments.join("+"));
        }
        format!("{}_{}", family.key.base, attachments.join("_"))
    }

    fn compatible(&self, namespace: AssetNamespace, a: &str, b: &str) -> bool {
        let Some(tables) = self.tables.get(&namespace) else {
            return true;
        };
        match schema(namespace) {
            Schema::Infinity => !tables.forbidden.contains(&ordered_pair(a, b)),
            Schema::Treyarch => {
                let lists = |x: &str, y: &str| {
                    tables
                        .partners
                        .get(x)
                        .is_some_and(|partners| partners.iter().any(|p| p == y))
                };
                lists(a, b) && lists(b, a)
            }
        }
    }

    pub fn families(&self) -> &[WeaponFamily] {
        &self.families
    }

    pub fn family(&self, key: &FamilyKey) -> Option<&WeaponFamily> {
        self.by_key.get(key).map(|&i| &self.families[i])
    }

    pub fn find(&self, key: &FamilyKey) -> Option<&WeaponFamily> {
        self.family(key).or_else(|| {
            let prefixed = FamilyKey {
                namespace: key.namespace,
                base: format!("{}_{}", key.namespace.as_str(), key.base),
            };
            self.family(&prefixed)
        })
    }

    pub(crate) fn iw5_candidate_selections(&self) -> Vec<(u32, WeaponSelection)> {
        self.candidate_selections(AssetNamespace::Iw5)
    }

    /// Every loaded family of `namespace` bare, with each attachment it
    /// offers, and with each compatible pair of them (and three, for CoD
    /// Online).
    pub(crate) fn candidate_selections(&self, namespace: AssetNamespace) -> Vec<(u32, WeaponSelection)> {
        let mut families: Vec<&WeaponFamily> = self
            .families
            .iter()
            .filter(|family| family.key.namespace == namespace && family.base.is_some())
            .collect();
        families.sort_by_key(|family| family.key.asset_key());
        let mut out = Vec::new();
        for family in families {
            let base = family.base.expect("filtered loaded base");
            out.push((base, WeaponSelection::bare(family.key.clone())));
            let mut names: Vec<String> = family
                .attachments
                .iter()
                .map(|choice| choice.name.clone())
                .collect();
            names.sort();
            names.dedup();
            for (i, name) in names.iter().enumerate() {
                out.push((
                    base,
                    WeaponSelection::with(family.key.clone(), std::slice::from_ref(name)),
                ));
                for (j, other) in names.iter().enumerate().skip(i + 1) {
                    if self.compatible(namespace, name, other) {
                        out.push((
                            base,
                            WeaponSelection::with(
                                family.key.clone(),
                                &[name.clone(), other.clone()],
                            ),
                        ));
                        // CoD Online's Gunfighters put three parts on a gun.
                        if namespace != AssetNamespace::Codol {
                            continue;
                        }
                        for third in &names[j + 1..] {
                            if self.compatible(namespace, name, third)
                                && self.compatible(namespace, other, third)
                            {
                                out.push((
                                    base,
                                    WeaponSelection::with(
                                        family.key.clone(),
                                        &[name.clone(), other.clone(), third.clone()],
                                    ),
                                ));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    pub fn offered(&self) -> impl Iterator<Item = &WeaponFamily> {
        self.families.iter().filter(|family| {
            family.slot != FamilySlot::Other
                && !self
                    .excluded
                    .iter()
                    .any(|(key, _)| *key == family.key.asset_key())
        })
    }

    pub fn excluded(&self) -> &[(String, String)] {
        &self.excluded
    }

    pub fn cosmetic_choices(&self, namespace: AssetNamespace) -> &[String] {
        self.tables
            .get(&namespace)
            .map(|t| t.cosmetics.as_slice())
            .unwrap_or(&[])
    }

    pub fn describe(&self, id: u32) -> Option<&WeaponSelection> {
        self.described.get(&id)
    }

    pub(crate) fn resolve(
        &self,
        selection: &WeaponSelection,
        rules: LoadoutRules,
        content: &impl FamilyContent,
    ) -> Result<ResolvedConfiguration, ConfigurationRefusal> {
        let Some(key) = selection.family.as_ref() else {
            return Err(ConfigurationRefusal::UnknownFamily(String::new()));
        };
        let family = self
            .family(key)
            .ok_or_else(|| ConfigurationRefusal::UnknownFamily(key.asset_key()))?;
        let namespace = key.namespace;
        let rules = rules.for_namespace(namespace);
        let attachments = self.normalize(namespace, &selection.attachments);
        let known = self.tables.get(&namespace);
        for name in &attachments {
            if !known.is_some_and(|t| t.attachments.contains_key(name)) {
                return Err(ConfigurationRefusal::UnknownAttachment(name.clone()));
            }
            if !family.attachments.iter().any(|choice| choice.name == *name) {
                return Err(ConfigurationRefusal::NotOffered(name.clone()));
            }
        }
        if attachments.len() > rules.max_attachments {
            return Err(ConfigurationRefusal::RuleRestricted(format!(
                "at most {} attachments per weapon",
                rules.max_attachments
            )));
        }
        for (i, a) in attachments.iter().enumerate() {
            for b in &attachments[i + 1..] {
                if !self.compatible(namespace, a, b) {
                    return Err(ConfigurationRefusal::Incompatible {
                        a: a.clone(),
                        b: b.clone(),
                    });
                }
            }
        }
        if namespace == AssetNamespace::Iw5 && !attachments.is_empty() {
            let base = family.base.ok_or_else(|| {
                ConfigurationRefusal::MissingContent(format!("{}_mp", family.key.base))
            })?;
            content.iw5_bind(base, &attachments)?;
            let selection = WeaponSelection::with(key.clone(), &attachments);
            let id = content.prepared(&selection).ok_or_else(|| {
                ConfigurationRefusal::MissingContent(format!("{key} {}", attachments.join(" ")))
            })?;
            content.admission(id)?;
            return Ok(ResolvedConfiguration { id, selection });
        }
        let name = self.configuration_name(family, &attachments);
        let id = content
            .lookup(namespace, &name)
            .ok_or_else(|| ConfigurationRefusal::MissingContent(format!("{name}_mp")))?;
        content.admission(id)?;
        Ok(ResolvedConfiguration {
            id,
            selection: WeaponSelection::with(key.clone(), &attachments),
        })
    }

    pub(crate) fn attachment_options(
        &self,
        selection: &WeaponSelection,
        rules: LoadoutRules,
        content: &impl FamilyContent,
    ) -> Result<Vec<AttachmentOption>, ConfigurationRefusal> {
        let key = selection
            .family
            .as_ref()
            .ok_or_else(|| ConfigurationRefusal::UnknownFamily(String::new()))?;
        let family = self
            .family(key)
            .ok_or_else(|| ConfigurationRefusal::UnknownFamily(key.asset_key()))?;
        let current = self.normalize(key.namespace, &selection.attachments);
        Ok(family
            .attachments
            .iter()
            .map(|choice| {
                let selected = current.contains(&choice.name);
                let mut next = current.clone();
                if selected {
                    next.retain(|name| *name != choice.name);
                } else {
                    next.push(choice.name.clone());
                }
                let toggle = self
                    .resolve(&WeaponSelection::with(key.clone(), &next), rules, content)
                    .map(|resolved| resolved.id);
                AttachmentOption {
                    choice: choice.clone(),
                    selected,
                    toggle,
                }
            })
            .collect())
    }
}

/// Attachments loaded but not offered, because the game can't play them yet.
/// BO1's under-barrel flamethrower (`ft`) is a gas weapon, a continuous flame
/// stream jmod doesn't simulate: switched to, it neither fires nor burns.
/// Saved classes holding one lose it on load (`class_store`).
pub fn attachment_withheld(namespace: AssetNamespace, name: &str) -> bool {
    namespace == AssetNamespace::T5 && name == "ft"
}

#[cfg(test)]
mod loadout_choice_tests {
    use super::not_a_loadout_choice;

    #[test]
    fn codol_guns_get_one_name_each_and_lock_on_launchers_are_out() {
        use super::{codol_gun_caption, codol_needs_lock_on};
        assert_eq!(codol_gun_caption("tar21_mp"), Some("MTAR-X"));
        assert_eq!(codol_gun_caption("tavor"), Some("TAR-21 (MW2)"));
        assert_eq!(codol_gun_caption("m21ebr_mp"), None);
        assert!(codol_needs_lock_on("stinger_mp") && codol_needs_lock_on("javelin"));
        assert!(!codol_needs_lock_on("striker") && !codol_needs_lock_on("rpg"));
    }

    #[test]
    fn junk_weapons_are_not_loadout_choices() {
        for junk in [
            "iw5_m60jugg_mp",
            "c4death_mp",
            "beretta_short_mp",
            "c4_detonator_mp",
            "brick_blaster_mp",
            "napalmblob_mp",
            "defaultweapon_mp",
            "briefcase_bomb_mp",
            "ac130_105mm_mp",
            "sentry_minigun_mp",
            "killstreak_predator_missile_mp",
            "dog_bite_mp",
        ] {
            assert!(not_a_loadout_choice(junk).is_some(), "{junk} should be dropped");
        }
    }

    #[test]
    fn real_guns_stay() {
        for gun in ["m4_mp", "gewehr43_mp", "iw5_fnfiveseven_mp", "insas_mp", "m40a3_mp", "deserteagle_mp", "usp_mp", "claymore_mp"] {
            assert_eq!(not_a_loadout_choice(gun), None, "{gun} should stay");
        }
    }
}

/// The gun a BO1 zombies gun copies, for one that is not Pack-a-Punched:
/// `ak74u_zm` → `ak74u`, `zombie_stg44` → `stg44`, `zombie_kar98k` →
/// `kar98k`. `None` for upgraded guns and others.
pub fn t5_zombie_repeat_stem(name: &str) -> Option<String> {
    let name = name.strip_suffix("_mp").unwrap_or(name);
    if name.contains("upgraded") {
        return None;
    }
    if let Some(stem) = name.strip_suffix("_zm") {
        return Some(stem.to_owned());
    }
    name.strip_prefix("zombie_").map(str::to_owned)
}

/// The Sandbox group of a campaign, zombies or Special Ops gun jmod
/// borrows ("COD4 Campaign", "WaW Zombies", "BO2 Zombies"), or `None` for
/// a multiplayer one. Borrowed guns carry `_sp` (campaign, Special Ops) or
/// `_zm` (zombies) on their names.
pub fn extra_weapon_group(namespace: AssetNamespace, name: &str) -> Option<&'static str> {
    use AssetNamespace as N;
    let n = name.strip_suffix("_mp").unwrap_or(name);
    let sp = n.ends_with("_sp");
    let zm = n.ends_with("_zm");
    Some(match namespace {
        N::T5 if is_t5_extra_weapon(name) && sp => "BO1 Campaign",
        N::T5 if is_t5_extra_weapon(name) => "BO1 Zombies",
        N::Iw3 if sp => "COD4 Campaign",
        N::T4 if zm => "WaW Zombies",
        N::Iw5 if sp => "MW3",
        N::T6 if zm => "BO2 Zombies",
        _ => return None,
    })
}

/// The Zombies-only guns and the upgraded ones, which CoD Online names in a
/// zone jmod does not read for text: the wonder weapons, then what Black
/// Ops calls the upgrade each one follows.
fn codol_zombies_caption(name: &str) -> Option<&'static str> {
    Some(match name {
        "ray_gun" => "Ray Gun",
        "thundergun" => "Thundergun",
        "tesla_gun" => "Wunderwaffe DG-2",
        "freezegun" => "Winter's Howl",
        "crossbow_explosive" => "Crossbow",
        "knife_ballistic" | "knife_ballistic_bowie" => "Ballistic Knife",
        "sniper_explosive" => "Scavenger",
        "m1911dw" => "M1911 Akimbo",
        "m1911_upgraded" | "m1911dw_upgraded" => "Mustang & Sally",
        "coltanaconda_upgraded" | "python_upgraded" => "Cobra",
        "glock_upgraded" => "Calamity",
        "glockdw_upgraded" => "Calamity & Jane",
        "m14ebr_upgraded" => "Mnesia",
        "gl_m16_upgraded" | "m16_gl_upgraded" => "Skullcrusher",
        "p90_upgraded" => "Passive Aggressor",
        "famas_upgraded" => "G16-GL35",
        "ump45_upgraded" => "AK74fu2",
        "mp5k_upgraded" => "MP115 Kollider",
        "uzi_upgraded" => "The Afterburner",
        "pp2000_upgraded" => "MPL-LF",
        "tmp_upgraded" => "Tokyo & Rose",
        "tavor_upgraded" => "Phantom",
        "spas12_upgraded" => "Raid",
        "striker_upgraded" => "SPAZ-24",
        "ranger_upgraded" => "Hades",
        "model1887_upgraded" => "Typhoid & Mary",
        "mk_scar_h_upgraded" | "aug_acog_mk_upgraded" => "AUG-50M3",
        "ak104_upgraded" => "Lamentation",
        "m4a1tech_upgraded" => "Predator",
        "fal_upgraded" => "EPC WN",
        "wa2000_upgraded" => "D115 Disassembler",
        "cheytac_upgraded" => "L115 Isolator",
        "aug_eotech_upgraded" => "R115 Resonator",
        "l86_upgraded" => "H115 Oscillator",
        "at4_upgraded" => "M72 Anarchy",
        "m79_upgraded" => "China Beach",
        "ray_gun_upgraded" => "Porter's X2 Ray Gun",
        "thundergun_upgraded" => "Zeus Cannon",
        "tesla_gun_upgraded" => "Wunderwaffe DG-3 JZ",
        "freezegun_upgraded" => "Winter's Fury",
        "crossbow_explosive_upgraded" => "Awful Lawton",
        "knife_ballistic_upgraded" | "knife_ballistic_bowie_upgraded" => "The Krauss Refibrillator",
        "sniper_explosive_upgraded" => "Hyena Infra-Dead",
        _ => return None,
    })
}

/// The name of a CoD Online gun whose own is missing, wrong for its model,
/// or shared with another. `name` may carry the variant and `_mp`. Guns
/// marked MW2 are MW2's old models, listed beside CoD Online's own ones.
pub fn codol_gun_caption(name: &str) -> Option<&'static str> {
    if let Some(name) = name.strip_suffix("_mp").unwrap_or(name).strip_suffix("_zm")
        && let Some(caption) = codol_zombies_caption(name)
    {
        return Some(caption);
    }
    let base = name.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
    Some(match base {
        "tar21" => "MTAR-X",
        "ak104" => "AK-104",
        "m4a1tech" => "M4A1 Tech",
        "scarsapr" => "SCAR SAPR",
        "spbc" => "SPBC",
        "ff58" => "FF58",
        "tavor" => "TAR-21 (MW2)",
        "masada" => "ACR (MW2)",
        "m21" => "M21 EBR (MW2)",
        "uzi" => "Mini-Uzi (MW2)",
        "glock" => "G18 (MW2)",
        "beretta393" => "M93 Raffica (MW2)",
        "beretta" => "M9 (MW2)",
        _ => return None,
    })
}

/// Whether a CoD Online launcher fires only at a locked target, which jmod
/// has no lock-on for yet: the menus and bots leave it out.
pub fn codol_needs_lock_on(name: &str) -> bool {
    matches!(name.strip_suffix("_mp").unwrap_or(name), "stinger" | "javelin")
}

/// A borrowed campaign, zombies or Special Ops gun's name as players know
/// it, for the menus: COD4 ships no weapon strings, and the campaign ones
/// live in zones jmod does not read for text.
pub fn extra_weapon_caption(namespace: AssetNamespace, name: &str) -> Option<&'static str> {
    use AssetNamespace as N;
    if namespace == N::Codol {
        return codol_gun_caption(name);
    }
    Some(match (namespace, name) {
        (N::Iw3, "at4_sp") => "AT4",
        (N::T5, "kar98k_scoped_zombie") => "Scoped Kar98k",
        (N::T5, _) if let Some((_, caption)) = SPECIAL_BOMBS.iter().find(|b| b.0 == name) => caption,
        (N::T5, "mine_bouncing_betty") => "Bouncing Betty",
        (N::T5, "stielhandgranate") => "Stielhandgranate",
        (N::T5, "spikemore_zm") => "Spikemore",
        (N::T5, "sickle_knife_zm") => "Sickle",
        (N::Iw3, "javelin_sp") => "Javelin",
        (N::Iw3, "stinger_sp") => "Stinger",
        (N::Iw3, "m14_scoped_silencer_sp") => "M21 SD",
        (N::Iw3, "m4m203_silencer_sp") => "M4 M203 Silenced",
        (N::Iw3, "m4m203_silencer_reflex_sp") => "M4 M203 Silenced Red Dot",
        (N::T4, "panzerschrek_sp") => "Panzerschreck",
        (N::T4, "walther_sp") => "Walther P38",
        (N::T4, "ray_gun_zm") => "Ray Gun",
        (N::T4, "ray_gun_upgraded_zm") => "Porter's X2 Ray Gun",
        (N::T4, "tesla_gun_zm") => "Wunderwaffe DG-2",
        (N::T4, "tesla_gun_upgraded_zm") => "Wunderwaffe DG-3 JZ",
        (N::T4, "m2_flamethrower_zombie_upgraded_zm") => "FIW Nitrogen Cooled",
        (N::T4, "panzerschrek_zombie_upgraded_zm") => "Longinus",
        (N::T4, "ptrs41_zombie_upgraded_zm") => "The Penetrator",
        (N::T4, "zombie_30cal_upgraded_zm") => "B115 Accelerator",
        (N::T4, "zombie_bar_upgraded_zm") => "The Widow Maker",
        (N::T4, "zombie_colt_upgraded_zm") => "C-3000 b1at-ch35",
        (N::T4, "zombie_doublebarrel_upgraded_zm") => "24 Bore Long Range",
        (N::T4, "zombie_fg42_upgraded_zm") => "420 Impeller",
        (N::T4, "zombie_gewehr43_upgraded_zm") => "G115 Compressor",
        (N::T4, "zombie_kar98k_upgraded_zm") => "Armageddon",
        (N::T4, "zombie_m1carbine_upgraded_zm") => "Widdershins RC-1",
        (N::T4, "zombie_m1garand_upgraded_zm") => "M1000",
        (N::T4, "zombie_mg42_upgraded_zm") => "Barracuda FU-A11",
        (N::T4, "zombie_mp40_upgraded_zm") => "The Afterburner",
        (N::T4, "zombie_ppsh_upgraded_zm") => "The Reaper",
        (N::T4, "zombie_shotgun_upgraded_zm") => "Gut Shot",
        (N::T4, "zombie_stg44_upgraded_zm") => "Spatz-447 +",
        (N::T4, "zombie_sw_357_upgraded_zm") => "Sledgehammer",
        (N::T4, "zombie_thompson_upgraded_zm") => "Gibs-O-Matic",
        (N::Iw4, "colt45_sp") => "M1911 .45",
        (N::Iw4, "dragunov_sp") => "Dragunov",
        (N::Iw4, "g36c_reflex_sp") => "G36C Red Dot",
        (N::Iw4, "m40a3_sp") => "M40A3",
        (N::Iw4, "m4_sd_cloth_sp") => "M4A1 SD (cloth wrap)",
        (N::Iw4, "m60e4_sp") => "M60E4",
        (N::Iw4, "masada_silencer_mt_camo_on_sp") => "ACR Silenced Heartbeat",
        (N::Iw4, "remington700_sp") => "R700",
        (N::Iw4, "skorpion_sp") => "Skorpion",
        (N::Iw5, "ak74u_sp") => "AK-74u",
        (N::Iw5, "beretta_sp") => "M9",
        (N::Iw5, "m1014_sp") => "M1014",
        (N::Iw5, "m14_scoped_sp") => "M14 EBR Scoped",
        (N::Iw5, "m240_sp") => "M240",
        (N::Iw5, "m79_sp") => "M79 Thumper",
        (N::Iw5, "ninebang_grenade_sp") => "9-Bang",
        (N::Iw5, "pp2000_sp") => "PP2000",
        (N::Iw5, "rpd_sp") => "RPD",
        (N::T6, "ak47_zm") => "AK-47",
        (N::T6, "ak74u_zm") => "AK-74u",
        (N::T6, "barretm82_zm") => "Barrett M82A1",
        (N::T6, "blundergat_zm") => "Blundergat",
        (N::T6, "blundersplat_zm") => "Acidgat",
        (N::T6, "c96_zm") => "Mauser C96",
        (N::T6, "fnfal_zm") => "FAL",
        (N::T6, "galil_zm") => "Galil",
        (N::T6, "jetgun_zm") => "Jet Gun",
        (N::T6, "emp_grenade_zm") => "EMP Grenade",
        (N::T6, "m14_zm") => "M14",
        (N::T6, "m16_zm") => "M16",
        (N::T6, "m1911_zm") => "M1911",
        (N::T6, "m32_zm") => "War Machine",
        (N::T6, "mg08_zm") => "MG08/15",
        (N::T6, "mp40_zm") => "MP40",
        (N::T6, "mp44_zm") => "STG-44",
        (N::T6, "mp5k_zm") => "MP5",
        (N::T6, "python_zm") => "Python",
        (N::T6, "ray_gun_zm") => "Ray Gun",
        (N::T6, "raygun_mark2_zm") => "Ray Gun Mark II",
        (N::T6, "rnma_zm") => "Remington New Model Army",
        (N::T6, "rottweil72_zm") => "Olympia",
        (N::T6, "rpd_zm") => "RPD",
        (N::T6, "slipgun_zm") => "Sliquifier",
        (N::T6, "slowgun_zm") => "Paralyzer",
        (N::T6, "thompson_zm") => "M1927",
        (N::T6, "uzi_zm") => "Uzi",
        (N::T6, "staff_fire_zm") => "Staff of Fire",
        (N::T6, "staff_air_zm") => "Staff of Wind",
        (N::T6, "staff_lightning_zm") => "Staff of Lightning",
        (N::T6, "staff_water_zm") => "Staff of Ice",
        (N::T6, "riotshield_zm") => "Zombie Shield",
        (N::T6, "alcatraz_shield_zm") => "Zombie Shield (Mob of the Dead)",
        (N::T6, "tomb_shield_zm") => "Zombie Shield (Origins)",
        _ => return None,
    })
}

/// A BO1 zombies or campaign gun a player can hold: not the perk bottles,
/// the knife and syrette flourishes, the hellhound's bite, equipment, or a
/// dual-wield gun's left half.
/// A lethal in multiplayer, whatever its own class says.
pub const MONKEY_BOMB: &str = "zombie_cymbal_monkey";

/// Black Ops Zombies' four special bombs, and their names.
pub const SPECIAL_BOMBS: [(&str, &str); 4] = [
    (MONKEY_BOMB, "Monkey Bomb"),
    ("zombie_black_hole_bomb", "Gersh Device"),
    ("zombie_nesting_dolls", "Matryoshka Dolls"),
    ("zombie_quantum_bomb", "Quantum Entanglement Device"),
];

pub fn is_t5_extra_weapon(name: &str) -> bool {
    let name = name.strip_suffix("_mp").unwrap_or(name);
    let zombies = name.ends_with("_zm") || name.starts_with("zombie_");
    let campaign = name.ends_with("_sp");
    if !zombies && !campaign {
        return false;
    }
    const NOT_GUNS: [&str; 25] = [
        "nesting_dolls",
        "sickle_knife",
        "spikemore",
        "perk_bottle",
        "knuckle_crack",
        "flourish",
        "syrette",
        "dog_bite",
        "equip_",
        "lower_",
        "zombie_melee",
        "bullet_crouch",
        "cymbal_monkey",
        "black_hole_bomb",
        "quantum_bomb",
        "frag_grenade",
        "sticky_grenade",
        "claymore",
        "bouncing_betty",
        "smoke",
        "flashlight",
        "knife_zm",
        "bowie_knife",
        "player_sp",
        "minigun_zm",
    ];
    if NOT_GUNS.iter().any(|bad| name.contains(bad)) {
        return false;
    }
    // The left gun of a dual-wield pair (`cz75lh_zm`, `microwavegunlh_zm`).
    let stem = name
        .trim_end_matches("_zm")
        .trim_end_matches("_upgraded")
        .trim_end_matches("_sp");
    !stem.ends_with("lh")
}

#[cfg(test)]
mod t5_extra_names {
    use super::is_t5_extra_weapon;

    #[test]
    fn zombie_and_campaign_guns_are_offered() {
        for gun in ["ray_gun_zm", "thundergun_upgraded_zm", "tesla_gun_zm", "microwavegundw_zm", "zombie_stg44", "ppsh_sp", "m1911_zm"] {
            assert!(is_t5_extra_weapon(gun), "{gun}");
        }
        for not_gun in ["zombie_perk_bottle_jugg", "cz75lh_zm", "microwavegunlh_upgraded_zm", "dog_bite_zm", "ak47_mp", "syrette_sp", "zombie_cymbal_monkey", "knife_zm"] {
            assert!(!is_t5_extra_weapon(not_gun), "{not_gun}");
        }
    }
}

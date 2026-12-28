//! Playable outfits: who may wear what, by a stable ID that names the source
//! game, and how the picker groups and names them.
//!
//! The faction of every candidate model comes from the reviewed audit in
//! `data/audit.tsv` (metadata only: names, never assets). Whether an outfit
//! can actually be worn here is a separate question answered by the local
//! asset index of each game lane.

use std::collections::HashMap;
use std::sync::OnceLock;

pub mod guests;

/// The source games, by `ZoneGame` prefix, and their picker titles.
pub const GAMES: [(&str, &str); 8] = [
    ("iw4", "MW2"),
    ("iw3", "COD4"),
    ("t4", "WaW"),
    ("t5", "BO1"),
    ("iw5", "MW3"),
    ("t6", "BO2"),
    ("codol", "CODOL"),
    ("nx1", "NX1"),
];

pub fn game_title(game: &str) -> &str {
    GAMES
        .iter()
        .find(|(prefix, _)| *prefix == game)
        .map_or(game, |(_, title)| title)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Faction {
    Allies,
    Axis,
    Both,
    Exclude,
}

impl Faction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Allies => "Allies",
            Self::Axis => "Axis",
            Self::Both => "Both",
            Self::Exclude => "Exclude",
        }
    }
}

/// A saved preference slot of a class: which team it dresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Allies,
    Axis,
    /// Free-for-all and Sandbox.
    Ffa,
    /// Zombies, whichever team its players are on.
    Zombies,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Allies, Self::Axis, Self::Ffa, Self::Zombies];

    pub fn label(self) -> &'static str {
        match self {
            Self::Allies => "Allies",
            Self::Axis => "Axis",
            Self::Ffa => "FFA",
            Self::Zombies => "Zombies",
        }
    }

    /// The slot a player's match uses: team modes by their team, everything
    /// else the FFA slot.
    pub fn for_match(team_mode: bool, axis: bool) -> Self {
        match (team_mode, axis) {
            (false, _) => Self::Ffa,
            (true, true) => Self::Axis,
            (true, false) => Self::Allies,
        }
    }

    /// Whether an outfit of `faction` may be picked in this slot.
    pub fn permits(self, faction: Faction) -> bool {
        match (self, faction) {
            (_, Faction::Exclude) => false,
            (Self::Ffa | Self::Zombies, _) | (_, Faction::Both) => true,
            (Self::Allies, Faction::Allies) | (Self::Axis, Faction::Axis) => true,
            _ => false,
        }
    }
}

/// FNV-1a over `game:model` (lowercase), never 0: the wire and save ID of
/// an outfit. 0 means the native map/team/class default.
pub fn outfit_id(game: &str, model: &str) -> u32 {
    let hash = game
        .bytes()
        .chain(std::iter::once(b':'))
        .chain(model.bytes())
        .fold(0x811c_9dc5u32, |hash, byte| {
            (hash ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0193)
        });
    hash.max(1)
}

/// `iw4:body_hero_price_gulag` → (`iw4`, `body_hero_price_gulag`).
pub fn split_key(key: &str) -> Option<(&str, &str)> {
    let (game, model) = key.split_once(':')?;
    (GAMES.iter().any(|(prefix, _)| *prefix == game) && !model.is_empty()).then_some((game, model))
}

pub fn key_id(key: &str) -> Option<u32> {
    if let Some(look) = key.strip_prefix("codol:") {
        return (!look.is_empty()).then(|| outfit_id("codol", look));
    }
    split_key(key).map(|(game, model)| outfit_id(game, model))
}

/// Outfits that are not in the audit: CoD Online's looks, put together from
/// its character parts (`codol:<side>:<item>,...`), each with the faction
/// it may be worn on. Registered in-process by whoever reads the key.
fn extra_outfits() -> &'static std::sync::Mutex<HashMap<u32, Faction>> {
    static EXTRA: OnceLock<std::sync::Mutex<HashMap<u32, Faction>>> = OnceLock::new();
    EXTRA.get_or_init(Default::default)
}

/// Makes outfit `id` wearable on `faction`'s side though no audit record
/// names it.
pub fn permit_extra(id: u32, faction: Faction) {
    extra_outfits()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, faction);
}

fn extra_faction(id: u32) -> Option<Faction> {
    extra_outfits()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&id)
        .copied()
}

/// Whether `id` names an outfit at all: an audit record or an extra one.
pub fn is_known(id: u32) -> bool {
    record_by_id(id).is_some() || extra_faction(id).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    Head,
}

/// Where the audit found a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Campaign,
    Multiplayer,
    Zombies,
    Shared,
    CampaignAndMultiplayer,
    SpecOps,
}

#[derive(Clone, Debug)]
pub struct Record {
    pub game: &'static str,
    pub kind: Kind,
    pub model: &'static str,
    pub faction: Faction,
    pub found: Found,
    /// The review group's name, without the game.
    pub group: &'static str,
}

impl Record {
    pub fn id(&self) -> u32 {
        outfit_id(self.game, self.model)
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.game, self.model)
    }
}

const AUDIT: &str = include_str!("../data/audit.tsv");

struct Audit {
    records: Vec<Record>,
    by_id: HashMap<u32, usize>,
}

fn audit() -> &'static Audit {
    static AUDIT_TABLE: OnceLock<Audit> = OnceLock::new();
    AUDIT_TABLE.get_or_init(|| {
        let mut records: Vec<Record> = AUDIT
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let game = fields.next()?;
                let kind = match fields.next()? {
                    "b" => Kind::Body,
                    _ => Kind::Head,
                };
                let model = fields.next()?;
                let faction = match fields.next()? {
                    "al" => Faction::Allies,
                    "ax" => Faction::Axis,
                    "bo" => Faction::Both,
                    _ => Faction::Exclude,
                };
                let faction = owner_faction(game, model).unwrap_or(faction);
                let found = match fields.next()? {
                    "m" => Found::Multiplayer,
                    "z" => Found::Zombies,
                    "s" => Found::Shared,
                    "cm" => Found::CampaignAndMultiplayer,
                    "o" => Found::SpecOps,
                    _ => Found::Campaign,
                };
                let group = fields.next().unwrap_or("");
                Some(Record { game, kind, model, faction, found, group })
            })
            .collect();
        records.extend(guests::GUESTS.iter().map(|guest| Record {
            game: guest.game,
            kind: Kind::Body,
            model: guest.model,
            faction: guest.faction,
            found: if guest.model.starts_with("nx_") { Found::Campaign } else { Found::Multiplayer },
            group: guest.family,
        }));
        let by_id = records
            .iter()
            .enumerate()
            .map(|(index, record)| (record.id(), index))
            .collect();
        Audit { records, by_id }
    })
}

/// Every reviewed record.
pub fn records() -> &'static [Record] {
    &audit().records
}

pub fn record_by_id(id: u32) -> Option<&'static Record> {
    let audit = audit();
    audit.by_id.get(&id).map(|index| &audit.records[*index])
}

pub fn record(game: &str, model: &str) -> Option<&'static Record> {
    record_by_id(outfit_id(game, model)).filter(|record| record.game == game && record.model == model)
}

/// The host's rule for an outfit request: a known, wearable, non-excluded
/// body whose faction suits the player's actual side.
pub fn host_permits(id: u32, team_mode: bool, axis: bool) -> bool {
    if let Some(faction) = extra_faction(id) {
        return Side::for_match(team_mode, axis).permits(faction);
    }
    record_by_id(id).is_some_and(|record| {
        record.kind == Kind::Body && Side::for_match(team_mode, axis).permits(record.faction)
    })
}

/// Bodies bots never wear, though a player may: their hitboxes don't match
/// the model.
const NOT_FOR_BOTS: &[&str] = &["george_romero"];

/// Games Game Setup's bot model pool can draw from, as (record game,
/// label). Bit `n` of the pool's game mask is `BOT_POOL_GAMES[n]`.
pub const BOT_POOL_GAMES: [(&str, &str); 8] = [
    ("iw3", "Call of Duty 4"),
    ("iw4", "Modern Warfare 2"),
    ("iw5", "Modern Warfare 3"),
    ("t4", "World at War"),
    ("t5", "Black Ops"),
    ("t6", "Black Ops II"),
    ("codol", "CoD Online"),
    ("nx1", "NX1"),
];
/// The pool's faction filters: any, or only outfits reviewed for one side.
pub const BOT_POOL_FACTIONS: [&str; 3] = ["Any", "Allies", "Axis"];
/// The pool's type filters: any outfit, or one section of the picker.
pub const BOT_POOL_KINDS: [&str; 5] = ["Any", "Soldiers", "Characters", "Zombies", "Civilians"];

/// One side of a [`BotPack`]: outfits of `game` whose model starts with one
/// of `prefixes`, or with `zombies`, the Zombies section's outfits reviewed
/// for that side.
#[derive(Clone, Copy, Debug)]
pub struct PackSide {
    pub game: &'static str,
    pub prefixes: &'static [&'static str],
    pub zombies: bool,
}

/// A matched pair of factions for the bots: in a team match each team wears
/// its side, in free-for-all the bots wear either.
#[derive(Clone, Copy, Debug)]
pub struct BotPack {
    pub label: &'static str,
    pub allies: PackSide,
    pub axis: PackSide,
}

const fn side(game: &'static str, prefixes: &'static [&'static str]) -> PackSide {
    PackSide {
        game,
        prefixes,
        zombies: false,
    }
}

const fn pack(label: &'static str, allies: PackSide, axis: PackSide) -> BotPack {
    BotPack {
        label,
        allies,
        axis,
    }
}

const ZOMBIES: PackSide = PackSide {
    game: "",
    prefixes: &[],
    zombies: true,
};

/// Game Setup's bot team packs; the pool's pack index is one past these (0
/// is none: the games, faction and type filters apply).
pub const BOT_PACKS: &[BotPack] = &[
    pack(
        "COD4: Marines vs OpFor",
        side("iw3", &["body_mp_usmc_"]),
        side("iw3", &["body_mp_arab_regular_"]),
    ),
    pack(
        "COD4: SAS vs Spetsnaz",
        side("iw3", &["body_mp_sas_"]),
        side("iw3", &["body_mp_opforce_"]),
    ),
    pack(
        "WaW: Marines vs Imperial Army",
        side("t4", &["char_usa_marine", "char_usa_raider"]),
        side("t4", &["char_jap_impinf"]),
    ),
    pack(
        "WaW: Red Army vs Wehrmacht",
        side("t4", &["char_rus_guard"]),
        side("t4", &["char_ger_"]),
    ),
    pack(
        "MW2: Rangers vs Spetsnaz",
        side("iw4", &["mp_body_us_army"]),
        side("iw4", &["mp_body_russian_military"]),
    ),
    pack(
        "MW2: Task Force 141 vs Airborne",
        side(
            "iw4",
            &["mp_body_tf141", "mp_body_forest_tf141", "mp_body_desert_tf141"],
        ),
        side("iw4", &["mp_body_airborne"]),
    ),
    pack(
        "MW2: SEALs vs OpFor",
        side("iw4", &["mp_body_seal_udt"]),
        side("iw4", &["mp_body_opforce_arab"]),
    ),
    pack(
        "BO1: SOG vs NVA",
        side("t5", &["c_usa_sog_mp"]),
        side("t5", &["c_vtn_nva_mp"]),
    ),
    pack(
        "BO1: CIA vs Spetsnaz",
        side("t5", &["c_usa_cia_mp", "c_usa_ciawin_mp"]),
        side("t5", &["c_rus_spet_mp", "c_rus_spetwin_mp"]),
    ),
    pack(
        "BO1: Rebels vs Tropas",
        side("t5", &["c_cub_rebels_mp"]),
        side("t5", &["c_cub_tropas_mp"]),
    ),
    pack(
        "MW3: Delta vs Inner Circle",
        side("iw5", &["mp_body_delta_elite"]),
        side("iw5", &["mp_body_henchmen"]),
    ),
    pack(
        "MW3: SAS vs Spetsnaz",
        side("iw5", &["mp_body_sas_urban"]),
        side("iw5", &["mp_body_russian_military"]),
    ),
    pack(
        "MW3: PMC vs Africa",
        side("iw5", &["mp_body_pmc_africa"]),
        side("iw5", &["mp_body_africa_militia"]),
    ),
    pack(
        "BO2: SEALs vs Mercs",
        side("t6", &["c_usa_mp_seal6"]),
        side("t6", &["c_mul_mp_pmc"]),
    ),
    pack(
        "BO2: FBI vs Cordis Die",
        side("t6", &["c_usa_mp_fbi"]),
        side("t6", &["c_mul_mp_cordis"]),
    ),
    pack(
        "BO2: ISA vs PLA",
        side("t6", &["c_usa_mp_isa"]),
        side("t6", &["c_chn_mp_pla"]),
    ),
    pack("Zombies: Survivors vs Undead", ZOMBIES, ZOMBIES),
];

impl PackSide {
    /// Whether `record` dresses this side (`axis` picks the zombies' side).
    fn holds(&self, record: &Record, axis: bool) -> bool {
        let zombie = naming(record).section == Section::Zombies;
        if self.zombies {
            let faction_ok = if axis {
                matches!(record.faction, Faction::Axis | Faction::Both)
            } else {
                matches!(record.faction, Faction::Allies | Faction::Both)
            };
            return zombie && faction_ok;
        }
        !zombie
            && record.game == self.game
            && self
                .prefixes
                .iter()
                .any(|prefix| record.model.starts_with(prefix))
    }
}

impl BotPack {
    /// Whether `record` is in the pack: for one side, or (None) either.
    pub fn holds(&self, record: &Record, axis: Option<bool>) -> bool {
        match axis {
            Some(true) => self.axis.holds(record, true),
            Some(false) => self.allies.holds(record, false),
            None => self.allies.holds(record, false) || self.axis.holds(record, true),
        }
    }
}

/// Game Setup's bot model pool, packed: games (bits 0-7), faction (8-15),
/// type (16-23) and pack (24-31).
static BOT_POOL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f);

/// Sets the bot model pool: a `BOT_POOL_GAMES` bit mask, a
/// `BOT_POOL_FACTIONS` index, a `BOT_POOL_KINDS` index and a pack (0: none,
/// else one past its `BOT_PACKS` index). An empty mask counts as every game.
pub fn set_bot_pool(games: u8, faction: u8, kind: u8, pack: u8) {
    let value = u32::from(games)
        | (u32::from(faction) << 8)
        | (u32::from(kind) << 16)
        | (u32::from(pack) << 24);
    BOT_POOL.store(value, std::sync::atomic::Ordering::Relaxed);
}

/// The pool as `set_bot_pool` stored it, so a change can be noticed.
pub fn bot_pool() -> u32 {
    BOT_POOL.load(std::sync::atomic::Ordering::Relaxed)
}

/// The pool's team pack, if one is picked.
pub fn bot_pack() -> Option<&'static BotPack> {
    let pack = (bot_pool() >> 24) as usize;
    pack.checked_sub(1).and_then(|index| BOT_PACKS.get(index))
}

/// [`bot_pool_permits`] for a bot on one side: a pack's team match dresses
/// each team in its own side of the pack.
pub fn bot_pool_permits_side(id: u32, team_mode: bool, axis: bool) -> bool {
    match bot_pack() {
        Some(pack) => {
            record_by_id(id).is_some_and(|record| pack.holds(record, team_mode.then_some(axis)))
        }
        None => bot_pool_permits(id),
    }
}

/// True when an outfit is in Game Setup's bot model pool. Applied on top of
/// `bot_permits`, which still decides team sides and exclusions. A pack
/// replaces the other filters.
pub fn bot_pool_permits(id: u32) -> bool {
    let value = BOT_POOL.load(std::sync::atomic::Ordering::Relaxed);
    let games = (value & 0xff) as u8;
    let faction = ((value >> 8) & 0xff) as u8;
    let kind = ((value >> 16) & 0xff) as u8;
    let Some(record) = record_by_id(id) else {
        return false;
    };
    if let Some(pack) = bot_pack() {
        return pack.holds(record, None);
    }
    let kind_ok = match kind {
        1 => naming(record).section == Section::Soldiers,
        2 => naming(record).section == Section::Characters,
        3 => naming(record).section == Section::Zombies,
        4 => naming(record).section == Section::Civilians,
        _ => true,
    };
    let game_ok = games == 0
        || BOT_POOL_GAMES
            .iter()
            .position(|(game, _)| *game == record.game)
            .is_some_and(|bit| games & (1 << bit) != 0);
    let faction_ok = match faction {
        1 => matches!(record.faction, Faction::Allies | Faction::Both),
        2 => matches!(record.faction, Faction::Axis | Faction::Both),
        _ => true,
    };
    game_ok && faction_ok && kind_ok
}

/// [`host_permits`] for a bot: also keeps bots out of [`NOT_FOR_BOTS`].
pub fn bot_permits(id: u32, team_mode: bool, axis: bool) -> bool {
    host_permits(id, team_mode, axis)
        && record_by_id(id).is_some_and(|record| {
            !NOT_FOR_BOTS.iter().any(|name| record.model.contains(name))
        })
}

/// Why a reviewed body is never offered as an outfit, if it is not.
pub fn skip_reason(record: &Record) -> Option<&'static str> {
    if record.kind != Kind::Body {
        return Some("head: paired with a body, not an outfit");
    }
    if record.faction == Faction::Exclude {
        return Some("excluded in review");
    }
    let model = record.model;
    let tokens: Vec<&str> = model.split('_').collect();
    let has = |word: &str| tokens.contains(&word);
    if has("drone") {
        return Some("low-detail AI duplicate");
    }
    if has("corpse") || has("dead") || has("behead") || model.contains("_sitting") || has("sitter") {
        return Some("posed or dead body");
    }
    if has("lowres") || model.starts_with("body_animate") {
        return Some("not a player rig");
    }
    if record.game == "t5" && has("char") {
        return Some("owner playtest: broken _char duplicate");
    }
    if OWNER_DROPS.iter().any(|(game, prefix)| *game == record.game && model.starts_with(prefix))
        || OWNER_DROPS_EXACT.iter().any(|(game, name)| *game == record.game && model == *name)
    {
        return Some("owner playtest: broken in game");
    }
    None
}

/// Bodies the owner found broken in playtests (untextured, missing limbs,
/// wrong face or skeleton). Each entry is a game and a model prefix. Scrapped
/// rather than fixed: there are hundreds of others.
const OWNER_DROPS: &[(&str, &str)] = &[
    ("iw4", "body_mp_usmc_woodland_"),
    ("iw4", "body_hero_soap_arctic"),
    ("iw4", "body_airport_com_"),
    ("iw4", "body_urban_civ_"),
    ("iw4", "body_city_civ_"),
    ("iw4", "body_work_civ_"),
    ("iw4", "body_complete_civilian_suit_"),
    ("iw4", "body_militia_"),
    ("iw4", "mp_body_militia_"),
    ("iw4", "mp_body_riot_op_militia"),
    ("iw4", "mp_body_op_miltia_sniper"),
    ("iw4", "body_op_miltia_sniper"),
    ("iw4", "body_slum_civ_"),
    ("iw5", "body_slum_civ_"),
    ("t5", "c_usa_clark_"),
    ("t5", "c_usa_jungmar_bowman_pris_"),
    ("t5", "c_usa_blackops_weaver_getwet_"),
    ("iw5", "mp_body_delta_elite_assault_bb"),
    ("iw5", "mp_body_fso_vest_c_dirty"),
    ("iw5", "mp_body_fso_vest_d_dirty"),
    ("iw5", "body_london_female_"),
    ("iw5", "body_london_male_"),
    ("iw5", "mp_body_henchmen_assault_d"),
    ("iw5", "mp_body_henchmen_shotgun_a"),
    ("iw5", "body_villain_makarov_prague_escape"),
    // Call of the Dead's ice-climber zombie: a giant beside a player (its
    // hitbox stays player-sized), seen on a bot in Xmas Nuketown 2026-12-14.
    ("t5", "c_zom_snow_camo_fb_zt"),
    // Project Nova's young Steiner and frozen officer: their body materials
    // (`mtl_c_ger_steiner_young_body`, `mtl_c_ger_officer_frozen_body`) load
    // undefined and are hidden, leaving legs and boots with no torso or head.
    // Seen on a bot on mp_firingrange 2026-12-16.
    ("t5", "c_ger_steiner_fullahead_"),
    ("t5", "c_ger_officer_frozen_body"),
];

/// Single bodies the owner found broken, matched exactly so a sibling with
/// the same prefix stays.
const OWNER_DROPS_EXACT: &[(&str, &str)] = &[
    // COD4 Ambush's Zakhaev's son: draws as a floating head on a bot in
    // Xmas Shipment 2026-12-17 (the `_coup` one is a different body).
    ("iw3", "body_complete_sp_zakhaevs_son"),
];

/// Sides the owner moved after playtesting.
fn owner_faction(game: &str, model: &str) -> Option<Faction> {
    match (game, model) {
        ("iw5", "body_sp_spetsnaz_yuri") => Some(Faction::Allies),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Soldiers,
    Characters,
    Civilians,
    Zombies,
}

impl Section {
    pub const ALL: [Self; 4] = [Self::Soldiers, Self::Characters, Self::Civilians, Self::Zombies];

    pub fn label(self) -> &'static str {
        match self {
            Self::Soldiers => "Soldiers",
            Self::Characters => "Campaign Characters",
            Self::Civilians => "Civilians",
            Self::Zombies => "Zombies",
        }
    }
}

/// How the picker shows one outfit: its section, the family it browses
/// under (one named character or uniform), the variant within it, and the
/// words a search matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    pub section: Section,
    pub family: String,
    pub variant: String,
    pub search: String,
}

/// Named people, by a token of their model name.
const CHARACTERS: &[(&str, &str)] = &[
    ("price", "Price"),
    ("soap", "Soap"),
    ("ghost", "Ghost"),
    ("nikolai", "Nikolai"),
    ("shepherd", "Shepherd"),
    ("faust", "Faust"),
    ("makarov", "Makarov"),
    ("zakhaev", "Zakhaev"),
    ("zakhaevs", "Zakhaev's Son"),
    ("asad", "Al-Asad"),
    ("vasquez", "Vasquez"),
    ("charles", "Charles"),
    ("james", "James"),
    ("ryan", "Ryan"),
    ("zach", "Zach"),
    ("zack", "Zack"),
    ("velinda", "Velinda"),
    ("griggs", "Griggs"),
    ("gaz", "Gaz"),
    ("benjamin", "Benjamin"),
    ("boris", "Boris"),
    ("demetry", "Demetry"),
    ("suren", "Suren"),
    ("juggernaut", "Juggernaut"),
    ("sandman", "Sandman"),
    ("truck", "Truck"),
    ("grinch", "Grinch"),
    ("frost", "Frost"),
    ("yuri", "Yuri"),
    ("kamarov", "Kamarov"),
    ("reznov", "Reznov"),
    ("mason", "Mason"),
    ("woods", "Woods"),
    ("hudson", "Hudson"),
    ("weaver", "Weaver"),
    ("bowman", "Bowman"),
    ("barnes", "Woods"),
    ("sergei", "Sergei"),
    ("dragovich", "Dragovich"),
    ("kravchenko", "Kravchenko"),
    ("steiner", "Steiner"),
    ("castro", "Castro"),
    ("jfk", "JFK"),
    ("mcnamara", "McNamara"),
    ("nixon", "Nixon"),
    ("richtofen", "Richtofen"),
    ("dempsey", "Dempsey"),
    ("takeo", "Takeo"),
    ("menendez", "Menendez"),
    ("harper", "Harper"),
    ("salazar", "Salazar"),
    ("farid", "Farid"),
    // Before Karma, whose level DeFalco has an outfit from.
    ("defalco", "DeFalco"),
    ("karma", "Karma"),
    ("roebuck", "Roebuck"),
    ("sullivan", "Sullivan"),
    ("polonsky", "Polonsky"),
    ("chernov", "Chernov"),
    ("ansel", "Ansel"),
    ("vip", "VIP"),
    ("moss", "Moss"),
    ("masonjr", "David Mason"),
    ("haper", "Harper"),
    ("briggs", "Briggs"),
    ("chloe", "Karma"),
    ("noriega", "Noriega"),
    ("savimbi", "Savimbi"),
    ("zhao", "Zhao"),
    ("crosby", "Crosby"),
    ("mcknight", "McKnight"),
    ("anderson", "Anderson"),
];

/// Uniforms, by the tokens that name them (longest match wins).
const UNIFORMS: &[(&[&str], &str, &str)] = &[
    (&["sniper", "ghillie"], "Ghillie Snipers", "ghillie suit sniper"),
    (&["tf141"], "Task Force 141", "tf141 task force"),
    (&["seal6"], "SEAL Team Six", "navy seal"),
    (&["seal"], "Navy SEALs", "seal udt"),
    (&["udt"], "Navy SEALs", "seal udt"),
    (&["us", "army"], "US Army Rangers", "rangers usa"),
    (&["army"], "US Army Rangers", "rangers usa"),
    (&["airborne"], "Russian Airborne", "russia spetsnaz paratrooper"),
    (&["opforce", "arctic"], "Spetsnaz (Arctic)", "spetsnaz russian winter"),
    (&["op", "arctic"], "Spetsnaz (Arctic)", "spetsnaz russian winter"),
    (&["arctic", "tf141"], "Task Force 141", "tf141 task force"),
    (&["spetsnaz"], "Spetsnaz", "russian"),
    (&["spetznaz"], "Spetsnaz", "russian"),
    (&["spet"], "Spetsnaz", "russian"),
    (&["spetwin"], "Spetsnaz (Winter)", "russian"),
    (&["opforce", "merc"], "Mercenaries", "opfor merc"),
    (&["opforce", "fsb"], "FSB", "russian opfor"),
    (&["opforce", "arab"], "OpFor", "arab militia"),
    (&["op", "arab"], "OpFor", "arab"),
    (&["arab"], "OpFor", "arab"),
    (&["opforce"], "OpFor", "opfor"),
    (&["africa", "militia"], "African Militia", "africa"),
    (&["militia"], "Brazilian Militia", "favela"),
    (&["miltia"], "Brazilian Militia", "favela"),
    (&["secret", "service"], "Secret Service", "usss"),
    (&["russian", "military"], "Russian Military", "russia"),
    (&["russian", "loyalist"], "Russian Loyalists", "loyalist"),
    (&["henchmen"], "Henchmen", "makarov"),
    (&["pmc"], "PMC", "private military"),
    (&["delta"], "Delta Force", "delta"),
    (&["gign"], "GIGN", "france"),
    (&["sas"], "SAS", "british"),
    (&["usmc"], "USMC", "marines"),
    (&["marine"], "USMC", "marines"),
    (&["raider"], "Marine Raiders", "usmc"),
    (&["cia"], "CIA", "black ops"),
    (&["ciawin"], "CIA (Winter)", "black ops"),
    (&["blackops"], "Black Ops", "sog"),
    (&["sog"], "SOG", "black ops"),
    (&["nva"], "NVA", "vietnam"),
    (&["vtn"], "Viet Cong", "vietnam"),
    (&["isa"], "ISA", "black ops 2"),
    (&["fbi"], "FBI", "black ops 2"),
    (&["pla"], "PLA", "china"),
    (&["cordis"], "Cordis Die", "black ops 2"),
    (&["rus", "guard"], "Red Army", "soviet russian"),
    (&["rus", "military"], "Russian Military", "soviet"),
    (&["rus"], "Russian Army", "soviet"),
    (&["ger"], "German Army", "wehrmacht"),
    (&["jap"], "Imperial Japanese Army", "japan"),
    (&["cub"], "Cuban Forces", "cuba"),
    (&["fso"], "FSO", "russian"),
    (&["chemwar"], "Russian Military", "chemical"),
];

/// Tokens that say which variant of a family, not which family.
const VARIANT_WORDS: &[&str] = &[
    "assault", "lmg", "smg", "shotgun", "sniper", "riot", "cqb", "engineer", "eningeer", "support",
    "recon", "specops", "unarmed", "casual", "dmg", "force", "dive", "at4", "rpg", "armor",
    "standard", "camo", "flak", "utility", "ghillie", "arctic", "desert", "forest", "woodland",
    "urban", "snw", "w", "ca", "blk", "wht", "black", "dirty", "dusty", "winter", "wet", "gear1",
    "gear2", "gear3", "gear4", "helmc", "cap1", "okicap", "nohat", "nohelmet", "fb", "body",
    "player", "rifle", "maskup", "socom", "gulag", "alt", "bomb", "beaten", "assist", "no", "gun",
    "pres", "dlc", "dlc1", "dlc2", "dlc5", "rebirth", "disguise", "char",
];

const ACRONYMS: &[&str] = &[
    "lmg", "smg", "cqb", "rpg", "tf141", "usmc", "udt", "sas", "ct", "fsb", "pmc", "cia", "nva", "fbi",
    "isa", "pla", "jfk", "vip", "fso", "at4", "ac130", "gign", "sog",
];

fn title_case(words: &[&str]) -> String {
    words
        .iter()
        .map(|word| {
            if ACRONYMS.contains(word) {
                return word.to_ascii_uppercase();
            }
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_prefix(model: &str) -> &str {
    const PREFIXES: &[&str] = &[
        "mp_body_",
        "body_mp_",
        "body_complete_sp_",
        "body_complete_coop_",
        "body_complete_",
        "body_hero_",
        "body_vil_",
        "body_sp_",
        "body_",
        "character_",
        "char_",
        "c_",
    ];
    PREFIXES.iter().find_map(|prefix| model.strip_prefix(prefix)).unwrap_or(model)
}

fn is_variant_letter(token: &str) -> bool {
    (token.len() <= 3 && token.chars().all(|c| c.is_ascii_lowercase()) && token.chars().all(|c| c <= 'g'))
        || token.chars().all(|c| c.is_ascii_digit())
        || (token.starts_with("body") && token[4..].chars().all(|c| c.is_ascii_digit()))
}

pub fn naming(record: &Record) -> Naming {
    if let Some(guest) = guests::guest(record.game, record.model) {
        let side = match guest.model.split_once(':') {
            Some(("tf", _)) => "task force cod online",
            Some(_) => "shadow company cod online",
            None => "future warfare",
        };
        return Naming {
            section: guest.section,
            family: guest.family.to_owned(),
            variant: guest.variant.to_owned(),
            search: format!(
                "{} {} {} {} {side} {}",
                guest.family.to_ascii_lowercase(),
                guest.variant.to_ascii_lowercase(),
                guest.section.label().to_ascii_lowercase(),
                game_title(guest.game).to_ascii_lowercase(),
                guest.model.split_once(':').map_or(guest.model, |_| ""),
            ),
        };
    }
    let model = record.model;
    let short = strip_prefix(model);
    let tokens: Vec<&str> = short.split('_').filter(|t| !t.is_empty()).collect();
    let has = |word: &str| tokens.contains(&word);
    let civilian = has("civ")
        || has("civilian")
        || model.contains("civilian")
        || has("airport")
        || record.group.to_ascii_lowercase().contains("civilian")
        || has("scientist")
        || has("dubai")
        || has("london")
        || has("prague")
        || has("india")
        || has("vip")
        || has("inmate");
    let zombie = record.found == Found::Zombies || model.contains("zom");
    let character = CHARACTERS.iter().find(|(token, _)| has(token)).map(|(_, name)| *name);
    let hero = character.is_some()
        || model.starts_with("body_complete_")
        || model.starts_with("body_hero_")
        || model.starts_with("body_vil_");
    let section = if zombie {
        Section::Zombies
    } else if character.is_some() && !civilian {
        Section::Characters
    } else if civilian {
        Section::Civilians
    } else if hero {
        Section::Characters
    } else {
        Section::Soldiers
    };
    let uniform = UNIFORMS
        .iter()
        .filter(|(words, _, _)| words.iter().all(|word| has(word)))
        .max_by_key(|(words, _, _)| words.len());
    let group = (!record.group.is_empty()).then_some(record.group);
    let rebels = record.game == "t5" && (has("rebels") || has("carlos"));
    let family = match (character, group, uniform) {
        (None, _, _) if rebels => "Cuban Rebels".to_owned(),
        (Some(name), _, _) => name.to_owned(),
        (None, Some(group), _) => group.to_owned(),
        (None, None, Some((_, name, _))) => (*name).to_owned(),
        _ => {
            let words: Vec<&str> = tokens
                .iter()
                .copied()
                .filter(|t| !VARIANT_WORDS.contains(t) && !is_variant_letter(t))
                .collect();
            if words.is_empty() { title_case(&tokens) } else { title_case(&words) }
        }
    };
    let family_words: Vec<String> = family.to_ascii_lowercase().split(' ').map(str::to_owned).collect();
    let mut variant_words: Vec<&str> = tokens
        .iter()
        .copied()
        .filter(|t| {
            (VARIANT_WORDS.contains(t) || is_variant_letter(t) || character.is_some_and(|_| !CHARACTERS.iter().any(|(c, _)| c == t)))
                && !matches!(*t, "body" | "fb" | "char" | "player" | "w" | "ca")
                && !family_words.iter().any(|w| w == t)
        })
        .collect();
    if variant_words.is_empty() && !hero {
        variant_words.push("standard");
    }
    let mut variant = title_case(&variant_words);
    if variant.is_empty() {
        variant = "Default".to_owned();
    }
    let aliases = uniform.map_or("", |(_, _, aliases)| *aliases);
    let search = format!(
        "{} {} {} {} {} {} {}",
        family.to_ascii_lowercase(),
        variant.to_ascii_lowercase(),
        section.label().to_ascii_lowercase(),
        game_title(record.game).to_ascii_lowercase(),
        aliases,
        record.group.to_ascii_lowercase(),
        tokens.join(" "),
    );
    Naming { section, family, variant, search }
}

/// Whether every word of `query` is in the outfit's search text.
pub fn matches(naming: &Naming, query: &str) -> bool {
    let query = query.to_ascii_lowercase();
    query.split_whitespace().all(|word| naming.search.contains(word))
}

#[cfg(test)]
mod bot_pack_tests {
    use super::{BOT_PACKS, Kind, records, skip_reason};

    #[test]
    fn every_pack_dresses_both_sides() {
        for pack in BOT_PACKS {
            for axis in [false, true] {
                let count = records()
                    .iter()
                    .filter(|record| record.kind == Kind::Body && skip_reason(record).is_none())
                    .filter(|record| pack.holds(record, Some(axis)))
                    .count();
                assert!(count > 0, "{}: no {} outfits", pack.label, if axis { "axis" } else { "allies" });
            }
        }
    }
}

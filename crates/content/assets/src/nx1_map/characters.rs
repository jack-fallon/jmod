//! The factions NX1 maps field, per map. NX1 itself puts the United States
//! against the Eastern Coalition everywhere; Future Warfare gives some
//! theaters their own pair (see `NX1-Lore/MP-FACTION-PLAN.md`). Soldiers come
//! from the map's own zone, a campaign zone the faction borrows from, or the
//! MW2 host map's own soldiers.
//!
//! US and EC players wear the suit their primary's class calls for, as in
//! `_teams.gsc` (`nx_us`/`nx_ec`): HULC for assault rifles and anything
//! else, Gazelle for SMGs, Juggernaut for LMGs and riot shields, Spectre for
//! snipers, SMART for shotguns. Other factions have a body per class where
//! their source has one, and the space factions one suit each. The
//! Exosuit killstreak puts its wearer in the Ares Juggernaut
//! (`mptype_nx_{us,ec}_ares`) whatever the faction.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use asset_model::KitClass;
use asset_transport::Nx1StreamSource;

use super::materials::MapCapture;
use crate::session_load::PreparedMatch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Faction {
    Us,
    Ec,
    /// The US Space Force side (`mptype_nx_us_space_*`).
    Jswc,
    /// `mptype_nx_ec_space_*`, modelled as `china_space`.
    EcSpace,
    /// The campaign's Mexican Army (`nx_character_mexican_army_*`).
    Mexico,
    /// MW2's desert OpFor, which the MW2 host map already carries as its
    /// axis soldiers.
    Rebels,
    /// The Jakarta SWAT that hunt Walker in *Into the Fire*.
    Swat,
    /// JSWC in the campaign's space suit, for maps whose zone has no MP one.
    JswcLunar,
    /// EC Space in the campaign's space suit.
    EcSpaceLunar,
}

impl Faction {
    const ALL: [Self; 9] = [
        Self::Us,
        Self::Ec,
        Self::Jswc,
        Self::EcSpace,
        Self::Mexico,
        Self::Rebels,
        Self::Swat,
        Self::JswcLunar,
        Self::EcSpaceLunar,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Us => "US",
            Self::Ec => "EC",
            Self::Jswc | Self::JswcLunar => "JSWC",
            Self::EcSpace | Self::EcSpaceLunar => "EC Space",
            Self::Mexico => "Mexican Army",
            Self::Rebels => "Rebels",
            Self::Swat => "SWAT",
        }
    }

    /// The NX1 zone a faction's soldiers are borrowed from when no MP map
    /// carries them.
    fn donor(self) -> Option<&'static str> {
        match self {
            Self::Mexico => Some("nx_border"),
            Self::Swat => Some("nx_exfil"),
            Self::JswcLunar | Self::EcSpaceLunar => Some("nx_lava"),
            _ => None,
        }
    }

    /// NX1 viewhands, from the map's own zone, for factions NX1 never gave
    /// sleeves of their own: the Mexican Army's green camouflage is nearest
    /// the special forces' sleeves, SWAT's black kit the OpFor's dark ones.
    /// The rest keep each gun's own hands.
    fn nx1_arms(self) -> Option<&'static str> {
        match self {
            Self::Mexico => Some("viewhands_us_specops"),
            Self::Swat => Some("viewhands_op_force"),
            _ => None,
        }
    }
}

/// NX1's `mp/factiontable.csv` (code_post_gfx_mp), read once: by the weapon
/// import with its own tables, or by the first map load that gets there
/// first, as the two run side by side.
static FACTION_TABLE: std::sync::OnceLock<Option<asset_game::CapturedStringTable>> =
    std::sync::OnceLock::new();

pub(super) fn set_faction_table(table: asset_game::CapturedStringTable) {
    let _ = FACTION_TABLE.set(Some(table));
}

fn faction_table(root: &std::path::Path) -> Option<&'static asset_game::CapturedStringTable> {
    FACTION_TABLE
        .get_or_init(|| read_faction_table(root))
        .as_ref()
}

fn read_faction_table(root: &std::path::Path) -> Option<asset_game::CapturedStringTable> {
    use fastfile_nx1::{MaterialSink, Ptr, StreamResult, StringTableView, ZoneStream};
    #[derive(Default)]
    struct Capture(Option<asset_game::CapturedStringTable>);
    impl MaterialSink for Capture {
        fn string_table(&mut self, s: &ZoneStream<'_>, header: Ptr) -> StreamResult<()> {
            let view = StringTableView::read(s, header)?;
            if view.name(s)? != "mp/factiontable.csv" {
                return Ok(());
            }
            let mut cells = Vec::with_capacity(view.columns * view.rows);
            for row in 0..view.rows {
                for column in 0..view.columns {
                    cells.push(view.cell(s, row, column)?.to_owned());
                }
            }
            self.0 = Some(asset_game::CapturedStringTable {
                name: "mp/factiontable.csv".into(),
                columns: view.columns,
                rows: view.rows,
                cells,
            });
            Ok(())
        }
    }
    let image = asset_transport::open_nx1_zone(root.join("code_post_gfx_mp.ffm")).ok()?;
    let header = image.header().ok()?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 64 * 1024 * 1024).ok()?;
    let mut stream = memory.stream(&image.bytes).ok()?;
    let mut capture = Capture::default();
    fastfile_nx1::load_shared_with_tables(&mut stream, &mut capture).ok()?;
    capture.0
}

/// `mp/factiontable.csv` columns: name, short name, icon, and the team
/// colour's red, green and blue.
const FACTION_NAME_COL: i32 = 1;
const FACTION_SHORT_NAME_COL: i32 = 2;
const FACTION_COLOR_COLS: [i32; 3] = [14, 15, 16];

/// Team names for the factions NX1 never had, as localize entries.
pub(super) const FACTION_NAMES: [(&str, &str); 4] = [
    ("FW_JSWC_NAME", "JSWC"),
    ("FW_MEXICAN_ARMY_NAME", "Mexican Army"),
    ("FW_REBELS_NAME", "Rebels"),
    ("FW_SWAT_NAME", "SWAT"),
];

impl Faction {
    /// The `mp/factiontable.csv` row a faction takes its icon and colour
    /// from. NX1 gives the OpFor the EC's icon, so the Rebels and the Mexican
    /// Army take the Militia's; SWAT the EC special forces'.
    fn table_row(self) -> &'static str {
        match self {
            Self::Us => "nx_us",
            Self::Ec => "nx_ec",
            Self::Jswc | Self::JswcLunar => "nx_us_space",
            Self::EcSpace | Self::EcSpaceLunar => "nx_ec_space",
            Self::Mexico | Self::Rebels => "militia",
            Self::Swat => "nx_ec_specops",
        }
    }

    /// The localize key of the team name.
    fn name_key(self, table: &asset_game::CapturedStringTable) -> String {
        let cell = |column| table.lookup_col(self.table_row(), column).to_owned();
        match self {
            Self::Us | Self::Ec => cell(FACTION_SHORT_NAME_COL),
            // Its short name is the plain "Eastern Coalition".
            Self::EcSpace | Self::EcSpaceLunar => cell(FACTION_NAME_COL),
            Self::Jswc | Self::JswcLunar => FACTION_NAMES[0].0.to_owned(),
            Self::Mexico => FACTION_NAMES[1].0.to_owned(),
            Self::Rebels => FACTION_NAMES[2].0.to_owned(),
            Self::Swat => FACTION_NAMES[3].0.to_owned(),
        }
    }
}

/// NX1's own team-name keys the factions use, for the localize catalog.
pub(super) fn faction_name_keys() -> Vec<String> {
    let Some(Some(table)) = FACTION_TABLE.get() else {
        return Vec::new();
    };
    Faction::ALL
        .iter()
        .map(|faction| faction.name_key(table))
        .collect()
}

/// The team names, icons and colours the scoreboard and spawn splash show on
/// map `stem`. Left empty when NX1's faction table did not load.
pub(super) fn team_settings(
    stem: &str,
    root: &std::path::Path,
    into: &mut crate::MapTeamSettings,
) -> Result<(), String> {
    let table = faction_table(root).ok_or("NX1 faction table unavailable")?;
    let side = |faction: Faction| {
        let row = faction.table_row();
        let icon = asset_core::AssetKey::new(
            asset_core::AssetNamespace::Iw4,
            asset_core::AssetKind::Material,
            table.lookup_col(row, asset_game::FACTION_ICON_COL),
        )
        .ok();
        let name = asset_core::AssetKey::new(
            asset_core::AssetNamespace::Nx1,
            asset_core::AssetKind::Localize,
            faction.name_key(table),
        )
        .ok();
        let rgb = FACTION_COLOR_COLS.map(|column| table.lookup_col(row, column).parse::<f32>().ok());
        let color = match rgb {
            [Some(r), Some(g), Some(b)] => Some([r, g, b]),
            _ => None,
        };
        (icon, name, color)
    };
    let (allies, axis) = factions(stem);
    (into.allies, into.allies_name, into.allies_color) = side(allies);
    (into.axis, into.axis_name, into.axis_color) = side(axis);
    Ok(())
}

/// Allies and axis on map `stem` (`mp_nx_<name>`).
fn factions(stem: &str) -> (Faction, Faction) {
    match stem {
        // Space infrastructure: EC Space Force against JSWC. Lockdown's zones
        // carry the MP space suits; Skylab and Meteor borrow the campaign's.
        "mp_nx_lockdown" | "mp_nx_lockdown_v2" => (Faction::Jswc, Faction::EcSpace),
        "mp_nx_skylab" | "mp_nx_meteor" => (Faction::JswcLunar, Faction::EcSpaceLunar),
        // The US-Mexico border.
        "mp_nx_border" | "mp_nx_pitstop" => (Faction::Us, Faction::Mexico),
        // The Middle East: the EC against local rebels.
        "mp_nx_sandstorm" | "mp_nx_ugvsand" | "mp_nx_fallout" => (Faction::Rebels, Faction::Ec),
        // Southeast Asia: US operators against EC-aligned Jakarta SWAT.
        "mp_nx_import" | "mp_nx_seaport" => (Faction::Us, Faction::Swat),
        _ => (Faction::Us, Faction::Ec),
    }
}

/// The zone a faction borrows its soldiers from on map `stem`: its own
/// donor, or for a map whose zone has no NX1 soldiers, a sibling map's.
fn donor(stem: &str, faction: Faction) -> Option<&'static str> {
    match (stem, faction) {
        // Sandstorm UGV predates the NX1 suits; Sandstorm is the same place.
        ("mp_nx_ugvsand", Faction::Ec) => Some("mp_nx_sandstorm"),
        _ => faction.donor(),
    }
}

/// US/EC suit model stems (`mp_nx_{us,ec}_<stem>_body`/`_head_a`); None is
/// the team kit.
const SUITS: [(Option<KitClass>, &str); 6] = [
    (None, "hulc"),
    (Some(KitClass::Smg), "marathon"),
    (Some(KitClass::Lmg), "trophy"),
    (Some(KitClass::Riot), "trophy"),
    (Some(KitClass::Sniper), "ninja"),
    (Some(KitClass::Shotgun), "hardline"),
];

fn suit(axis: bool, stem: &str) -> (String, String) {
    let side = if axis { "ec" } else { "us" };
    (
        format!("mp_nx_{side}_{stem}_body"),
        format!("mp_nx_{side}_{stem}_head_a"),
    )
}

/// `mp_character_nx_{ally,axis}_juggernaut`.
fn ares(axis: bool) -> (String, String) {
    let alt = if axis { "_alt" } else { "" };
    (
        format!("body_complete_mp_pmc_ai{alt}_temp"),
        format!("head_complete_mp_pmc_ai{alt}_temp"),
    )
}

/// A faction's body and head per class; None is the team kit.
fn faction_outfits(faction: Faction, axis: bool) -> Vec<(Option<KitClass>, (String, String))> {
    let space = |side: &str| {
        (
            format!("mp_nx_{side}_space_assault_body"),
            format!("mp_nx_{side}_space_assault_head"),
        )
    };
    let mut out = match faction {
        Faction::Us | Faction::Ec => {
            let ec = faction == Faction::Ec;
            SUITS
                .iter()
                .map(|&(class, stem)| (class, suit(ec, stem)))
                .collect()
        }
        Faction::Jswc => vec![(None, space("us"))],
        Faction::EcSpace => vec![(None, space("china"))],
        // `nx_border`'s role bodies; a sniper wears the second rifleman.
        Faction::Mexico => {
            let kit = |body: &str, head: &str| {
                (
                    format!("nx_mexican_army_digital_body_{body}"),
                    format!("nx_mexican_army_head_{head}"),
                )
            };
            vec![
                (None, kit("assault_a", "a")),
                (Some(KitClass::Smg), kit("smg_a", "b")),
                (Some(KitClass::Lmg), kit("lmg_a", "c")),
                (Some(KitClass::Riot), kit("lmg_a", "c")),
                (Some(KitClass::Shotgun), kit("shotgun_a", "d")),
                (Some(KitClass::Sniper), kit("assault_b", "b")),
            ]
        }
        // The MW2 host's composite OpFor, a body per class.
        Faction::Rebels => {
            let kit = |body: &str, head: &str| (format!("mp_body_{body}"), format!("head_{head}"));
            vec![
                (None, kit("opforce_arab_assault_a", "opforce_arab_a")),
                (Some(KitClass::Smg), kit("opforce_arab_smg_a", "opforce_arab_b")),
                (Some(KitClass::Lmg), kit("opforce_arab_lmg_a", "opforce_arab_c")),
                (Some(KitClass::Shotgun), kit("opforce_arab_shotgun_a", "opforce_arab_d_hat")),
                (Some(KitClass::Riot), kit("riot_op_arab", "riot_op_arab")),
                (Some(KitClass::Sniper), kit("op_arab_sniper", "op_arab_sniper")),
            ]
        }
        // One SWAT body; SMG and shotgun classes wear the second head.
        Faction::Swat => {
            let kit = |head: &str| ("nx_jk_swat_body_a".to_owned(), format!("exfil_swat_head_{head}"));
            vec![
                (None, kit("a")),
                (Some(KitClass::Smg), kit("b")),
                (Some(KitClass::Shotgun), kit("b")),
            ]
        }
        Faction::JswcLunar => vec![(
            None,
            (
                "nx_us_space_assault_body".to_owned(),
                "nx_us_space_assault_head".to_owned(),
            ),
        )],
        // One suit, four helmets spread over the classes.
        Faction::EcSpaceLunar => {
            let kit = |head: &str| {
                (
                    "nx_china_space_assault_body".to_owned(),
                    format!("nx_china_space_assault_head_{head}"),
                )
            };
            vec![
                (None, kit("a")),
                (Some(KitClass::Smg), kit("b")),
                (Some(KitClass::Lmg), kit("c")),
                (Some(KitClass::Sniper), kit("d")),
            ]
        }
    };
    out.push((Some(KitClass::Exosuit), ares(axis)));
    out
}

pub(super) fn wanted(name: &str) -> bool {
    if outfits::guests::GUESTS
        .iter()
        .any(|guest| guest.game == "nx1" && (guest.model == name || guest.head == name))
    {
        return true;
    }
    Faction::ALL.into_iter().any(|faction| {
        faction.nx1_arms() == Some(name)
            || [false, true].into_iter().any(|axis| {
                faction_outfits(faction, axis)
                    .iter()
                    .any(|(_, (body, head))| name == body || name == head)
            })
    })
}

pub(super) fn install(
    prepared: &mut PreparedMatch,
    capture: &mut MapCapture,
    source: &impl Nx1StreamSource,
    shared: HashMap<String, super::textures::MapPixels>,
    common: Option<&super::materials::SharedZone>,
    stem: &str,
    root: &std::path::Path,
) -> String {
    let (allies, axis) = factions(stem);
    let sides: Vec<(bool, Option<KitClass>, (String, String))> = [(false, allies), (true, axis)]
        .into_iter()
        .flat_map(|(is_axis, faction)| {
            faction_outfits(faction, is_axis)
                .into_iter()
                .map(move |(class, models)| (is_axis, class, models))
        })
        .collect();
    let sleeves: HashSet<&str> = [allies, axis]
        .into_iter()
        .filter_map(Faction::nx1_arms)
        .collect();
    let used: HashSet<&str> = sides
        .iter()
        .flat_map(|(_, _, (body, head))| [body.as_str(), head.as_str()])
        .chain(sleeves.iter().copied())
        .collect();
    // Only this map's factions are built; another faction's suits in the
    // zone stay out of the texture budget.
    let mut models: Vec<_> = std::mem::take(&mut capture.characters)
        .into_iter()
        .filter(|m| used.contains(m.model.name.as_str()))
        .collect();
    let mut gaps = std::mem::take(&mut capture.character_gaps);
    let own_models = models.len();
    // Factions no MP map carries are borrowed from their campaign zone,
    // walked beside the map for its soldiers.
    let mut donors = Vec::new();
    let mut zones: Vec<&str> = [allies, axis]
        .into_iter()
        .filter_map(|faction| donor(stem, faction))
        .collect();
    zones.dedup();
    for zone in zones {
        let path = root.join(format!("{zone}.ffm"));
        match super::materials::SharedZone::open_within(&path, 1024 * 1024 * 1024) {
            Ok(mut donor) => {
                let (borrowed, failed, donor_shared) = donor.take_characters(common);
                let before = models.len();
                let own: HashSet<String> = models.iter().map(|m| m.model.name.clone()).collect();
                models.extend(borrowed.into_iter().filter(|m| {
                    used.contains(m.model.name.as_str()) && !own.contains(&m.model.name)
                }));
                let names: HashSet<String> = models[before..]
                    .iter()
                    .flat_map(|m| m.material_names.iter().flatten().cloned())
                    .collect();
                gaps.extend(failed.into_iter().map(|gap| format!("{zone}: {gap}")));
                donors.push((zone, donor, names, donor_shared));
            }
            Err(error) => gaps.push(format!("{zone} unavailable: {error}")),
        }
    }
    // A faction may wear models the MW2 host map already loaded.
    let have = |name: &str| {
        models.iter().any(|m| m.model.name == name) || prepared.bodies.get(name).is_some()
    };
    let pairing = format!("{} vs {}", allies.label(), axis.label());

    if !sides
        .iter()
        .filter(|(_, class, _)| class.is_none())
        .all(|(_, _, (body, head))| have(body) && have(head))
    {
        return format!(
            "NX1 factions: {pairing} models not all in this map, MW2 soldiers kept; {}",
            gaps.join("; ")
        );
    }
    // The map's own soldiers' materials; borrowed ones install from their zone.
    let names: HashSet<String> = models[..own_models]
        .iter()
        .flat_map(|m| m.material_names.iter().flatten().cloned())
        .collect();
    let (mut bound, material_gaps) = match capture.install_character_materials(
        &mut prepared.materials,
        &names,
        source,
        shared,
        stem,
        None,
    ) {
        Ok(result) => result,
        Err(error) => return format!("NX1 factions refused: {error}"),
    };
    gaps.extend(material_gaps);
    for (zone, donor, names, donor_shared) in donors {
        let names = names
            .into_iter()
            .filter(|name| !bound.contains_key(name))
            .collect();
        match donor.install_character_materials(
            &mut prepared.materials,
            &names,
            donor_shared,
            stem,
            zone,
        ) {
            Ok((borrowed, material_gaps)) => {
                bound.extend(borrowed);
                gaps.extend(material_gaps.into_iter().map(|gap| format!("{zone}: {gap}")));
            }
            Err(error) => gaps.push(format!("{zone} materials refused: {error}")),
        }
    }
    let bodies = Arc::make_mut(&mut prepared.bodies);
    let arms = |axis: bool| bodies.kits().kit(axis).and_then(|kit| kit.arms.clone());
    let (allies_arms, axis_arms) = (arms(false), arms(true));
    // The Rebels keep the host OpFor's own sleeves whichever side they take.
    let side_faction = |axis: bool| if axis { factions(stem).1 } else { factions(stem).0 };
    let side_arms = |axis: bool| {
        let faction = side_faction(axis);
        if faction == Faction::Rebels || axis {
            axis_arms.clone()
        } else {
            allies_arms.clone()
        }
    };
    let globals: HashMap<&str, usize> = bound
        .iter()
        .map(|(name, (global, _))| (name.as_str(), *global))
        .collect();
    let mut fpv = None;
    for capture in models {
        let name = capture.model.name.clone();
        let keys = capture
            .material_names
            .iter()
            .map(|n| {
                n.as_ref()
                    .and_then(|n| bound.get(n))
                    .map(|(_, key)| key.clone())
            })
            .collect();
        let model = match capture.bind_materials(|n| {
            globals
                .get(n)
                .map(|&global| asset_core::WalkLocalMaterialIndex::from_walk(global))
        }) {
            Ok(model) => model,
            Err(error) => {
                gaps.push(format!("{name}: {error:?}"));
                continue;
            }
        };
        if sleeves.contains(name.as_str()) {
            fpv.get_or_insert_with(|| std::mem::take(&mut prepared.fpv_meshes).into_build())
                .insert_keyed(
                    asset_core::AssetNamespace::Nx1,
                    model,
                    keys,
                    &prepared.materials.population,
                );
            continue;
        }
        let entry = asset_model::BodyMeshEntry::keyed(model, keys, &prepared.materials.population);
        bodies.insert_team_model(name, entry);
    }
    if let Some(fpv) = fpv {
        prepared.fpv_meshes = fpv.publish();
    }
    let mut team = asset_model::SoldierKits::default();
    let mut classes = Vec::new();
    for (axis, class, (body, head)) in sides {
        if !bodies.get(&body).is_some() {
            gaps.push(format!("{body} not built, its class wears the team kit"));
            continue;
        }
        let kit = asset_model::SoldierKit {
            head: bodies.get(&head).is_some().then_some(head),
            body,
            arms: side_arms(axis),
            nx1_arms: side_faction(axis).nx1_arms().map(str::to_owned),
        };
        match class {
            None if axis => team.axis = Some(kit),
            None => team.allies = Some(kit),
            Some(class) => {
                classes.push(format!("{class:?}"));
                bodies.set_class_kit(axis, class, kit);
            }
        }
    }
    bodies.set_team_kits(team);
    format!(
        "NX1 factions: {pairing}, class suits [{}], {} materials; gaps: {}",
        classes.join(", "),
        bound.len(),
        gaps.join("; ")
    )
}

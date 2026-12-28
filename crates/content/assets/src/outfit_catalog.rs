//! The outfits a player can pick here: the reviewed audit's bodies that this
//! installation actually has, read from each lane's soldier index and paired
//! with a head. Built from the indexes only (no zone is walked to list them);
//! the chosen outfits' models are borrowed when a map loads
//! ([`set_appearance_wardrobe`]).
//!
//! MW2 has its soldier index; MW3, Black Ops, COD4, WaW and Black Ops II
//! share a second one. CoD Online's and NX1's are listed in
//! `outfits::guests`.

use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Outfit {
    pub id: u32,
    /// `iw4:body_hero_price_gulag`.
    pub key: String,
    pub game: &'static str,
    pub body: String,
    /// None for a body with its head built in.
    pub head: Option<String>,
    /// The smallest zone that has the body.
    pub zone: String,
    pub faction: outfits::Faction,
    pub naming: outfits::Naming,
    /// Another outfit has the same family, variant and tag (a campaign and
    /// a multiplayer cut of one uniform): labels then add [`Outfit::origin`].
    pub twin: bool,
    /// What sets this model apart from others with the same family, variant
    /// and origin (`Airborne`, `Frozen`), from its name; empty when none.
    pub tag: String,
}

impl Outfit {
    /// `MP` for a multiplayer model, `Campaign` otherwise.
    pub fn origin(&self) -> &'static str {
        // CoD Online's looks and NX1's Ares suits are multiplayer's too.
        if self.game == "codol" || (self.game == "nx1" && !self.body.starts_with("nx_") && !self.body.starts_with("china_")) {
            return "MP";
        }
        if self.body.starts_with("mp_") || self.body.contains("_mp_") { "MP" } else { "Campaign" }
    }

    /// How the wardrobe names this outfit's body for the donor walk.
    pub fn wardrobe_name(&self) -> String {
        if self.game == "iw4" { self.body.clone() } else { format!("{}:{}", self.game, self.body) }
    }

    /// The variant as a picker row shows it: `Arctic Assault A (MP)`.
    pub fn variant_label(&self) -> String {
        let mut label = self.naming.variant.clone();
        if !self.tag.is_empty() {
            label = format!("{label} {}", self.tag);
        }
        if self.twin {
            label = format!("{label} ({})", self.origin());
        }
        label
    }

    /// Family and variant: `Price`, `Spetsnaz (Arctic) · Arctic LMG (MP)`.
    pub fn label(&self) -> String {
        if self.naming.variant == "Default" && !self.twin && self.tag.is_empty() {
            self.naming.family.clone()
        } else {
            format!("{} · {}", self.naming.family, self.variant_label())
        }
    }
}

/// One row of the compatibility report, keyed by game and model.
#[derive(Clone, Debug)]
pub struct ReportRow {
    pub game: &'static str,
    pub model: &'static str,
    pub kind: outfits::Kind,
    pub faction: outfits::Faction,
    /// `offered`, or why not.
    pub status: String,
    pub outfit: Option<String>,
    pub head: Option<String>,
    pub zone: Option<String>,
}

#[derive(Debug, Default)]
pub struct OutfitCatalog {
    pub outfits: Vec<Outfit>,
    pub report: Vec<ReportRow>,
}

impl OutfitCatalog {
    pub fn get(&self, id: u32) -> Option<&Outfit> {
        self.outfits.iter().find(|outfit| outfit.id == id)
    }

    pub fn by_key(&self, key: &str) -> Option<&Outfit> {
        outfits::key_id(key).and_then(|id| self.get(id))
    }

    /// Discovered, structurally valid and offered, per game.
    pub fn counts(&self) -> Vec<(&'static str, usize, usize)> {
        outfits::GAMES
            .iter()
            .map(|(game, _)| {
                let discovered = self
                    .report
                    .iter()
                    .filter(|row| row.game == *game && row.kind == outfits::Kind::Body && row.zone.is_some())
                    .count();
                let offered = self.outfits.iter().filter(|outfit| outfit.game == *game).count();
                (*game, discovered, offered)
            })
            .collect()
    }

    /// The report as tab-separated rows.
    pub fn report_tsv(&self) -> String {
        let mut out = String::from("game\tkind\tmodel\tfaction\tstatus\toutfit\thead\tzone\n");
        for row in &self.report {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                row.game,
                match row.kind {
                    outfits::Kind::Body => "body",
                    outfits::Kind::Head => "head",
                },
                row.model,
                row.faction.label(),
                row.status,
                row.outfit.as_deref().unwrap_or(""),
                row.head.as_deref().unwrap_or(""),
                row.zone.as_deref().unwrap_or(""),
            ));
        }
        out
    }
}

/// Why a game's records cannot be offered yet, if they cannot.
fn lane_gap(game: &str) -> Option<&'static str> {
    match game {
        "iw4" | "iw5" | "t5" | "iw3" | "t4" | "t6" => None,
        "codol" if !codol_installed() => Some("CoD Online is not installed"),
        "nx1" if asset_transport::nx1_maps::assets_root().is_none() => Some("NX1 is not installed"),
        "codol" | "nx1" => None,
        _ => Some("unknown game"),
    }
}

fn codol_installed() -> bool {
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        crate::games_root_from_env()
            .is_ok_and(|root| crate::find_zone_file(&root, "codol:common_gametype_mp").is_ok())
    })
}

fn build(
    index: Option<&crate::sandbox::skins::SkinIndex>,
    other: Option<&crate::sandbox::skins::SkinIndex>,
) -> OutfitCatalog {
    let mut catalog = OutfitCatalog::default();
    // Bodies render by bare name: one that MW2 has too stays MW2's.
    let mw2_names: std::collections::HashSet<&str> = index
        .map_or_else(std::collections::HashSet::new, |index| {
            index.zones.iter().flat_map(|zone| zone.names.iter().map(String::as_str)).collect()
        });
    for record in outfits::records() {
        // CoD Online's and NX1's come with their zone named.
        if let Some(guest) = outfits::guests::guest(record.game, record.model) {
            let gap = lane_gap(guest.game);
            catalog.report.push(ReportRow {
                game: record.game,
                model: record.model,
                kind: record.kind,
                faction: record.faction,
                status: gap.unwrap_or("offered").to_owned(),
                outfit: gap.is_none().then(|| record.key()),
                head: (!guest.head.is_empty()).then(|| guest.head.to_owned()),
                zone: gap.is_none().then(|| guest.zone.to_owned()),
            });
            if gap.is_none() {
                catalog.outfits.push(Outfit {
                    id: record.id(),
                    key: record.key(),
                    game: record.game,
                    body: guest.model.to_owned(),
                    head: (!guest.head.is_empty()).then(|| guest.head.to_owned()),
                    zone: if guest.game == "nx1" { format!("nx1:{}", guest.zone) } else { guest.zone.to_owned() },
                    faction: record.faction,
                    naming: outfits::naming(record),
                    twin: false,
                    tag: String::new(),
                });
            }
            continue;
        }
        let index = if record.game == "iw4" { index } else { other };
        let mut row = ReportRow {
            game: record.game,
            model: record.model,
            kind: record.kind,
            faction: record.faction,
            status: String::new(),
            outfit: None,
            head: None,
            zone: None,
        };
        let prefix = format!("{}:", record.game);
        let source = index.and_then(|index| {
            index
                .zones
                .iter()
                .filter(|zone| zone.zone.starts_with(&prefix))
                .filter(|zone| zone.names.iter().any(|n| n == record.model))
                .min_by_key(|zone| zone.lending_order(record.model))
        });
        row.zone = source.map(|zone| zone.zone.clone());
        row.status = if let Some(gap) = lane_gap(record.game) {
            gap.to_owned()
        } else if index.is_none() {
            "no soldier index yet (`sandbox skin index`)".to_owned()
        } else if record.game != "iw4" && mw2_names.contains(record.model) {
            "same model name as an MW2 one, which is offered instead".to_owned()
        } else if source.is_none() {
            "not found in any installed zone, or failed structural checks".to_owned()
        } else if let Some(reason) = outfits::skip_reason(record) {
            reason.to_owned()
        } else if !asset_model::is_wearable_body(record.model) {
            "not a wearable body name".to_owned()
        } else {
            String::new()
        };
        if row.status.is_empty()
            && let Some(source) = source
        {
            let head = if asset_model::body_has_own_head(record.model) {
                None
            } else {
                let heads: Vec<&str> = source
                    .names
                    .iter()
                    .map(String::as_str)
                    .filter(|name| asset_model::is_soldier_head(name))
                    .collect();
                asset_model::head_for_body(record.model, &heads)
            };
            row.status = match &head {
                None if !asset_model::body_has_own_head(record.model) => "offered; no matching head in its zone".to_owned(),
                _ => "offered".to_owned(),
            };
            row.outfit = Some(record.key());
            row.head = head.clone();
            catalog.outfits.push(Outfit {
                id: record.id(),
                key: record.key(),
                game: record.game,
                body: record.model.to_owned(),
                head,
                zone: source.zone.clone(),
                faction: record.faction,
                naming: outfits::naming(record),
                twin: false,
                tag: String::new(),
            });
        }
        catalog.report.push(row);
    }
    // A campaign model with a multiplayer copy (`body_x` and `mp_body_x`)
    // looks the same: only the multiplayer one is listed.
    let bodies: std::collections::HashSet<(&str, String)> =
        catalog.outfits.iter().map(|outfit| (outfit.game, outfit.body.clone())).collect();
    let copies: Vec<(&'static str, String)> = catalog
        .outfits
        .iter()
        .filter(|outfit| bodies.contains(&(outfit.game, format!("mp_{}", outfit.body))))
        .map(|outfit| (outfit.game, outfit.body.clone()))
        .collect();
    catalog.outfits.retain(|outfit| !copies.contains(&(outfit.game, outfit.body.clone())));
    for row in &mut catalog.report {
        if copies.iter().any(|(game, body)| *game == row.game && body == row.model) {
            row.status = format!("same uniform as mp_{}, which is offered instead", row.model);
            row.outfit = None;
        }
    }
    catalog.outfits.sort_by(|a, b| {
        (a.naming.section, &a.naming.family, &a.naming.variant, a.origin())
            .cmp(&(b.naming.section, &b.naming.family, &b.naming.variant, b.origin()))
    });
    // Models that would still read the same get the words of their name
    // that their namesakes lack.
    let tags: Vec<String> = catalog
        .outfits
        .iter()
        .map(|outfit| {
            let same: Vec<&Outfit> = catalog
                .outfits
                .iter()
                .filter(|other| {
                    other.naming.family == outfit.naming.family
                        && other.naming.variant == outfit.naming.variant
                        && other.origin() == outfit.origin()
                })
                .collect();
            if same.len() < 2 {
                return String::new();
            }
            let words = |name: &str| name.split('_').map(str::to_owned).collect::<Vec<_>>();
            let shared: Vec<String> = words(&outfit.body)
                .into_iter()
                .filter(|word| same.iter().all(|other| words(&other.body).contains(word)))
                .collect();
            words(&outfit.body)
                .into_iter()
                .filter(|word| !shared.contains(word) && !matches!(word.as_str(), "c" | "mp"))
                .map(|word| if word == "fb" { "full".to_owned() } else { word })
                .map(|word| {
                    let mut chars = word.chars();
                    chars.next().map_or_else(String::new, |first| first.to_ascii_uppercase().to_string() + chars.as_str())
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    for (outfit, tag) in catalog.outfits.iter_mut().zip(tags) {
        outfit.tag = tag;
    }
    // Only rows that still read the same add their origin.
    let twins: Vec<bool> = catalog
        .outfits
        .iter()
        .map(|outfit| {
            catalog
                .outfits
                .iter()
                .filter(|other| {
                    other.naming.family == outfit.naming.family
                        && other.naming.variant == outfit.naming.variant
                        && other.tag == outfit.tag
                })
                .count()
                > 1
        })
        .collect();
    for (outfit, twin) in catalog.outfits.iter_mut().zip(twins) {
        outfit.twin = twin;
    }
    catalog
}

/// Which indexes the cached catalog was built from (MW2's, the others'), by
/// address: a rebuilt index (an older one replaced in the background) is a
/// new one, so the catalog follows it without a restart.
type Cached = ((usize, usize), Arc<OutfitCatalog>);
static CATALOG: Mutex<Option<Cached>> = Mutex::new(None);

/// The catalog for this installation, rebuilt as each soldier index
/// appears or is rebuilt. Starts the indexes in the background when they
/// are missing or out of date.
pub fn catalog() -> Arc<OutfitCatalog> {
    // CoD Online dresses players only in its own soldiers (each map's), so
    // no other game's outfit is offered and no soldier index is built.
    if diag::edition::is_cod_online() {
        static EMPTY: std::sync::OnceLock<Arc<OutfitCatalog>> = std::sync::OnceLock::new();
        return Arc::clone(EMPTY.get_or_init(|| Arc::new(OutfitCatalog::default())));
    }
    let index = crate::sandbox::skins::index();
    let other = crate::sandbox::skins::other_index();
    let addr = |index: &Option<Arc<crate::sandbox::skins::SkinIndex>>| {
        index.as_ref().map_or(0, |index| Arc::as_ptr(index) as usize)
    };
    let have = (addr(&index), addr(&other));
    let mut slot = CATALOG.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((built, catalog)) = slot.as_ref()
        && *built == have
    {
        return Arc::clone(catalog);
    }
    if index.is_none() {
        crate::sandbox::skins::build_index_in_background();
    }
    // Also when an older index is served while it is out of date.
    crate::sandbox::skins::build_other_index_in_background();
    let catalog = Arc::new(build(index.as_deref(), other.as_deref()));
    *slot = Some((have, Arc::clone(&catalog)));
    catalog
}

/// Writes the compatibility report; the summary line.
pub fn write_report(path: &std::path::Path) -> Result<String, String> {
    let catalog = catalog();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    std::fs::write(path, catalog.report_tsv()).map_err(|error| error.to_string())?;
    let counts: Vec<String> = catalog
        .counts()
        .into_iter()
        .map(|(game, discovered, offered)| format!("{} {offered}/{discovered}", outfits::game_title(game)))
        .collect();
    Ok(format!(
        "outfits: {} offered ({}); report {}",
        catalog.outfits.len(),
        counts.join(", "),
        path.display()
    ))
}

static APPEARANCE_WARDROBE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The bodies (each brings its paired head) of the outfits the next load borrows for class
/// appearances, in any mode: this player's own picks and those last seen on
/// other players. An MW2 body is named bare, another game's as `game:body`
/// ([`Outfit::wardrobe_name`]).
pub fn set_appearance_wardrobe(names: Vec<String>) {
    *APPEARANCE_WARDROBE.lock().unwrap_or_else(|poison| poison.into_inner()) = names;
}

pub fn appearance_wardrobe() -> Vec<String> {
    APPEARANCE_WARDROBE.lock().unwrap_or_else(|poison| poison.into_inner()).clone()
}

/// Favourite outfits by catalog key (`t6:c_zom_tomb_dempsey_fb`), newest
/// first; the Appearance menu marks and filters them. Kept in
/// `Settings/Sandbox/favourites.txt`.
static FAVOURITES: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn favourites_path() -> std::path::PathBuf {
    diag::home::sandbox_settings().join("favourites.txt")
}

/// The favourite keys, newest first.
pub fn favourites() -> Vec<String> {
    let mut held = FAVOURITES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    held.get_or_insert_with(|| {
        std::fs::read_to_string(favourites_path())
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    })
    .clone()
}

pub fn is_favourite(key: &str) -> bool {
    !key.is_empty() && favourites().iter().any(|kept| kept == key)
}

/// Adds or removes a favourite and saves the list; true when it is one now.
pub fn toggle_favourite(key: &str) -> bool {
    let mut list = favourites();
    let now = if list.iter().any(|kept| kept == key) {
        list.retain(|kept| kept != key);
        false
    } else {
        list.insert(0, key.to_owned());
        true
    };
    let path = favourites_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(error) = std::fs::write(&path, list.join("\n") + "\n") {
        diag::warn!(World, "outfits: favourites not saved to {} — {error}", path.display());
    }
    *FAVOURITES.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(list);
    now
}

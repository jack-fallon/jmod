//! The Appearance menu (its own screen, `appearance`): one outfit for
//! Allies, one for Axis and one for FFA and Sandbox (an `outfits` key, empty
//! for the native default), shared by every class. The match wears the one for the player's actual
//! side, asked of the host whenever the side changes; the loader borrows the
//! picked outfits' models. In Sandbox, Change Skin wears over it.

use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
};
use net::{ClientActionInbox, LocalPresentClient, PresentedSnapshot};
use outfits::{Section, Side};

use crate::class_setup::ClassSetupScratch;
use crate::class_store::SessionClassStore;

/// Rows per page of families or variants.
pub(crate) const LOOK_PAGE: usize = 13;

/// The screen name of the Appearance menu.
pub(crate) const SCREEN: &str = "appearance";

/// The Appearance menu's state while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppearanceEdit {
    /// The side being chosen for (index into `Side::ALL`); always set while
    /// the menu is open.
    pub side: Option<usize>,
    pub query: String,
    pub typing: bool,
    /// 0 every game, else `outfits::GAMES[game - 1]`.
    pub game: usize,
    /// Index into [`KINDS`]: 0 every kind of outfit.
    pub kind: usize,
    /// The family open, browsing its variants.
    pub family: Option<(Section, String)>,
    pub page: usize,
}

fn side_index(side: Side) -> usize {
    Side::ALL.iter().position(|s| *s == side).unwrap_or(2)
}

/// What the TYPE filter steps through; the last is the player's favourites.
pub const KINDS: [&str; 7] = ["ALL", "MP", "CAMPAIGN", "CHARACTERS", "CIVILIANS", "ZOMBIES", "FAVORITES"];
const FAVOURITES_KIND: usize = KINDS.len() - 1;

/// Whether an outfit is of [`KINDS`]`[kind]`.
pub fn kind_matches(kind: usize, outfit: &assets::outfit_catalog::Outfit) -> bool {
    match kind {
        1 => outfit.origin() == "MP",
        2 => outfit.origin() == "Campaign" && outfit.naming.section != Section::Zombies,
        3 => outfit.naming.section == Section::Characters,
        4 => outfit.naming.section == Section::Civilians,
        5 => outfit.naming.section == Section::Zombies,
        _ => true,
    }
}

/// Games with at least one outfit here.
pub fn offered_games(catalog: &assets::outfit_catalog::OutfitCatalog) -> Vec<&'static str> {
    outfits::GAMES
        .iter()
        .map(|(game, _)| *game)
        .filter(|game| catalog.outfits.iter().any(|outfit| outfit.game == *game))
        .collect()
}

pub fn game_filter(edit: &AppearanceEdit) -> Option<&'static str> {
    edit.game.checked_sub(1).and_then(|i| outfits::GAMES.get(i)).map(|(game, _)| *game)
}

/// The outfits the open side may wear that pass the filters and search.
pub fn visible<'a>(
    edit: &AppearanceEdit,
    catalog: &'a assets::outfit_catalog::OutfitCatalog,
) -> Vec<&'a assets::outfit_catalog::Outfit> {
    let Some(side) = edit.side.and_then(|i| Side::ALL.get(i).copied()) else {
        return Vec::new();
    };
    let game = game_filter(edit);
    let favourites = if edit.kind == FAVOURITES_KIND {
        assets::outfit_catalog::favourites()
    } else {
        Vec::new()
    };
    catalog
        .outfits
        .iter()
        .filter(|outfit| side.permits(outfit.faction))
        .filter(|outfit| game.is_none_or(|game| outfit.game == game))
        .filter(|outfit| {
            if edit.kind == FAVOURITES_KIND {
                favourites.contains(&outfit.key)
            } else {
                kind_matches(edit.kind, outfit)
            }
        })
        .filter(|outfit| outfits::matches(&outfit.naming, &edit.query))
        .collect()
}

/// One family of [`visible`]: its outfits, in catalog order.
pub struct Family<'a> {
    pub section: Section,
    pub name: String,
    pub outfits: Vec<&'a assets::outfit_catalog::Outfit>,
}

pub fn families<'a>(outfits: &[&'a assets::outfit_catalog::Outfit]) -> Vec<Family<'a>> {
    let mut out: Vec<Family<'a>> = Vec::new();
    for outfit in outfits {
        match out
            .iter_mut()
            .find(|family| family.section == outfit.naming.section && family.name == outfit.naming.family)
        {
            Some(family) => family.outfits.push(outfit),
            None => out.push(Family {
                section: outfit.naming.section,
                name: outfit.naming.family.clone(),
                outfits: vec![outfit],
            }),
        }
    }
    out.sort_by_key(|family| family.section);
    out
}

/// What a saved key shows as: `Default`, the outfit's family and variant, or
/// a note that it is not installed here.
pub fn label_of(key: &str, catalog: &assets::outfit_catalog::OutfitCatalog) -> String {
    if key.is_empty() {
        return "Default".to_owned();
    }
    match catalog.by_key(key) {
        Some(outfit) => outfit.label(),
        None => match outfits::split_key(key) {
            Some((game, _)) => format!("{} outfit (not installed)", outfits::game_title(game)),
            None => "Default".to_owned(),
        },
    }
}

/// The page count of the open list.
pub fn page_count(edit: &AppearanceEdit, catalog: &assets::outfit_catalog::OutfitCatalog) -> usize {
    let shown = visible(edit, catalog);
    let rows = match &edit.family {
        Some((section, name)) => shown
            .iter()
            .filter(|outfit| outfit.naming.section == *section && outfit.naming.family == *name)
            .count(),
        None => families(&shown).len() + 1,
    };
    rows.div_ceil(LOOK_PAGE).max(1)
}

/// True for the intents the Appearance menu handles.
pub(crate) fn is_intent(intent: &crate::UiIntent) -> bool {
    use crate::UiIntent;
    matches!(
        intent,
        UiIntent::CacAppearanceOpen
            | UiIntent::CacAppearanceSide(_)
            | UiIntent::CacAppearanceSearch
            | UiIntent::CacAppearanceFilter(_)
            | UiIntent::CacAppearanceFamily(_)
            | UiIntent::CacAppearancePick(_)
            | UiIntent::CacAppearanceBack
            | UiIntent::CacAppearancePage(_)
            | UiIntent::CacAppearanceSpin
            | UiIntent::CacAppearanceFavourite
    )
}

/// The open state, made on first use (the menu opens on Allies).
fn edit_mut(scratch: &mut ClassSetupScratch) -> &mut AppearanceEdit {
    let edit = scratch.appearance.get_or_insert_with(AppearanceEdit::default);
    edit.side.get_or_insert(0);
    edit
}

/// Applies an Appearance intent; true when something changed.
pub(crate) fn apply_intent(scratch: &mut ClassSetupScratch, intent: &crate::UiIntent) -> bool {
    use crate::UiIntent;
    match intent {
        UiIntent::CacAppearanceOpen => {
            let side = scratch.appearance.as_ref().and_then(|edit| edit.side).unwrap_or(0);
            scratch.appearance = Some(AppearanceEdit {
                side: Some(side),
                ..AppearanceEdit::default()
            });
        }
        UiIntent::CacAppearanceSide(side) => {
            let edit = edit_mut(scratch);
            let side = (*side as usize).min(Side::ALL.len() - 1);
            if edit.side == Some(side) && edit.family.is_none() {
                return false;
            }
            edit.side = Some(side);
            edit.family = None;
            edit.page = 0;
            edit.typing = false;
        }
        UiIntent::CacAppearanceSearch => {
            let edit = edit_mut(scratch);
            edit.typing = !edit.typing;
        }
        UiIntent::CacAppearanceFilter(which) => {
            let edit = edit_mut(scratch);
            if *which == 0 {
                let catalog = assets::outfit_catalog::catalog();
                let games = offered_games(&catalog);
                let current = game_filter(edit).and_then(|game| games.iter().position(|g| *g == game));
                let next = match current {
                    None => games.first(),
                    Some(i) => games.get(i + 1),
                };
                edit.game = next
                    .and_then(|game| outfits::GAMES.iter().position(|(g, _)| g == game))
                    .map_or(0, |i| i + 1);
            } else {
                edit.kind = (edit.kind + 1) % KINDS.len();
            }
            edit.family = None;
            edit.page = 0;
        }
        UiIntent::CacAppearanceFamily(index) => {
            let catalog = assets::outfit_catalog::catalog();
            let edit = edit_mut(scratch);
            let shown = visible(edit, &catalog);
            let Some(family) = families(&shown).into_iter().nth(*index as usize) else {
                return false;
            };
            if let [only] = family.outfits.as_slice() {
                let key = only.key.clone();
                return apply_intent(scratch, &UiIntent::CacAppearancePick(key));
            }
            edit.family = Some((family.section, family.name));
            edit.page = 0;
            edit.typing = false;
        }
        UiIntent::CacAppearancePick(key) => {
            let side = edit_mut(scratch).side.unwrap_or(0).min(Side::ALL.len() - 1);
            if scratch.look[side] == *key {
                return false;
            }
            scratch.look[side] = key.clone();
        }
        UiIntent::CacAppearanceBack => return back(scratch),
        UiIntent::CacAppearanceSpin => scratch.look_still = !scratch.look_still,
        UiIntent::CacAppearanceFavourite => {
            let side = edit_mut(scratch).side.unwrap_or(0).min(Side::ALL.len() - 1);
            let key = scratch.look[side].clone();
            if key.is_empty() {
                return false;
            }
            assets::outfit_catalog::toggle_favourite(&key);
            // A favourite let go leaves the Favourites list: back to its first page.
            let catalog = assets::outfit_catalog::catalog();
            let edit = edit_mut(scratch);
            if edit.kind == FAVOURITES_KIND {
                edit.family = None;
                edit.page = edit.page.min(page_count(edit, &catalog) - 1);
            }
        }
        UiIntent::CacAppearancePage(delta) => {
            let catalog = assets::outfit_catalog::catalog();
            let edit = edit_mut(scratch);
            let pages = page_count(edit, &catalog);
            let page = (edit.page as i32 + delta).rem_euclid(pages as i32) as usize;
            if page == edit.page {
                return false;
            }
            edit.page = page;
        }
        _ => return false,
    }
    scratch.bump_revision();
    true
}

/// One level out inside the menu: typing, then the open family. False when
/// there is nothing to close (Back then leaves the menu).
pub(crate) fn back(scratch: &mut ClassSetupScratch) -> bool {
    let Some(edit) = scratch.appearance.as_mut() else {
        return false;
    };
    if edit.typing {
        edit.typing = false;
    } else if let Some(family) = edit.family.take() {
        // Back to the page that lists the family.
        let catalog = assets::outfit_catalog::catalog();
        let shown = visible(edit, &catalog);
        let row = families(&shown)
            .iter()
            .position(|f| (f.section, &f.name) == (family.0, &family.1))
            .map_or(0, |i| i + 1);
        edit.page = row / LOOK_PAGE;
    } else {
        return false;
    }
    scratch.bump_revision();
    true
}

/// Where focus goes after an Appearance intent.
pub(crate) fn focus_after(scratch: &ClassSetupScratch, intent: &crate::UiIntent, closed: Option<&(Section, String)>) -> Option<String> {
    use crate::UiIntent;
    let edit = scratch.appearance.as_ref()?;
    let side = edit.side.unwrap_or(0);
    let first_row = || -> String {
        if edit.family.is_some() {
            "appearance/item/0".into()
        } else if edit.page == 0 {
            "appearance/default".into()
        } else {
            format!("appearance/family/{}", edit.page * LOOK_PAGE - 1)
        }
    };
    match intent {
        UiIntent::CacAppearanceOpen | UiIntent::CacAppearanceSide(_) => Some(format!("appearance/side/{side}")),
        UiIntent::CacAppearanceFamily(_) => Some(first_row()),
        UiIntent::CacAppearanceFilter(0) => Some("appearance/game".into()),
        UiIntent::CacAppearanceFilter(_) => Some("appearance/kind".into()),
        UiIntent::CacAppearancePage(_) => Some(first_row()),
        UiIntent::CacAppearanceBack => {
            let catalog = assets::outfit_catalog::catalog();
            let shown = visible(edit, &catalog);
            Some(
                closed
                    .and_then(|(section, name)| {
                        families(&shown).iter().position(|f| f.section == *section && f.name == *name)
                    })
                    .map_or_else(|| "appearance/search".into(), |i| format!("appearance/family/{i}")),
            )
        }
        _ => None,
    }
}

/// Types into the open search: letters, digits and spaces; Backspace
/// deletes, Enter and Esc stop typing (Esc through the menu's back).
pub(crate) fn edit_appearance_search(
    mut keyboard: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut scratch: ResMut<ClassSetupScratch>,
) {
    let events: Vec<KeyboardInput> = keyboard.read().cloned().collect();
    let Some(edit) = scratch.appearance.as_ref().filter(|edit| edit.typing) else {
        return;
    };
    let mut query = edit.query.clone();
    let mut stop = false;
    for event in events.iter().filter(|event| event.state.is_pressed()) {
        match &event.logical_key {
            Key::Character(text)
                if !keys.pressed(KeyCode::ControlLeft) && !keys.pressed(KeyCode::ControlRight) =>
            {
                for ch in text.chars().filter(|ch| ch.is_alphanumeric() || *ch == ' ' || *ch == '-') {
                    if query.chars().count() < 24 {
                        query.push(ch);
                    }
                }
            }
            Key::Space if query.chars().count() < 24 => query.push(' '),
            Key::Backspace => {
                query.pop();
            }
            Key::Enter => stop = true,
            _ => {}
        }
    }
    let Some(edit) = scratch.appearance.as_mut() else {
        return;
    };
    if query == edit.query && !stop {
        return;
    }
    if query != edit.query {
        edit.query = query;
        edit.family = None;
        edit.page = 0;
    }
    if stop {
        edit.typing = false;
    }
    scratch.bump_revision();
}

/// Which of the picks a match wears.
fn side_worn(zombies: bool, team_mode: bool, axis: bool) -> Side {
    // CoD Online has no pick of its own for Zombies.
    if zombies && !diag::edition::is_cod_online() {
        Side::Zombies
    } else {
        Side::for_match(team_mode, axis)
    }
}

/// The outfit picked for this player's side, as an ID the host would accept
/// (0 for the native soldier).
fn wanted_outfit(store: &SessionClassStore, zombies: bool, team_mode: bool, axis: bool) -> u32 {
    let key = &store.look[side_index(side_worn(zombies, team_mode, axis))];
    let team_mode = team_mode && !zombies;
    // CoD Online's looks are made known to the host and the loader here.
    let _ = assets::codol_characters::register_look(key);
    outfits::key_id(key)
        .filter(|id| outfits::host_permits(*id, team_mode, axis))
        .unwrap_or(0)
}

/// Asks the host for this player's outfit whenever the snapshot shows
/// another: on a new pick, on a team change and on each new match.
pub(crate) fn sync_appearance(
    store: Res<SessionClassStore>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    mut asked: Local<Option<(u32, std::time::Instant)>>,
) {
    let Some(snap) = presented.snapshot() else {
        return;
    };
    let Some(meta) = snap.meta.for_client(local.0) else {
        return;
    };
    let team_mode = snap.meta.kind.is_team();
    if team_mode && !matches!(meta.client_state_team, 1 | 2) {
        return;
    }
    let axis = assets::kit_assignment_is_axis(meta.client_state_team, meta.ffa_team);
    let zombies = snap.meta.zombies.is_some() && !diag::edition::is_cod_online();
    let wanted = wanted_outfit(&store, zombies, team_mode, axis);
    let worn = snap
        .meta
        .appearances
        .iter()
        .find(|(holder, _)| *holder == local.0)
        .map_or(0, |(_, outfit)| *outfit);
    if worn == wanted {
        return;
    }
    if asked.is_some_and(|(outfit, at)| outfit == wanted && at.elapsed() < std::time::Duration::from_secs(2)) {
        return;
    }
    let Some(inbox) = inbox.as_deref_mut() else {
        return;
    };
    *asked = Some((wanted, std::time::Instant::now()));
    diag::info!(Ui, "appearance: asking the host for outfit {wanted:08x} (wearing {worn:08x})");
    let action = sim::ClientAction::SetAppearance {
        request_id: seq.allocate(),
        outfit: wanted,
    };
    if let Err(error) = inbox.push(local.0, action) {
        diag::info!(Ui, "appearance: not queued — {error}");
    }
}

/// CoD Online: starts reading its wardrobe as the menu comes up, and
/// redraws the menus once, when the Character screen can list it.
pub(crate) fn refresh_when_codol_wardrobe_ready(
    mut done: Local<bool>,
    mut revision: Option<ResMut<crate::menu::ShellRevision>>,
) {
    if *done || !diag::edition::is_cod_online() {
        return;
    }
    if assets::codol_characters::menu_wardrobe_ready() {
        *done = true;
        if let Some(revision) = revision.as_deref_mut() {
            revision.0 = revision.0.wrapping_add(1);
        }
    }
}

/// Distinct donor zones a load may walk for appearances.
const WARDROBE_ZONES: usize = 6;

/// Tells the loader which outfits to borrow: this player's picks, then
/// those other players wore when last seen, up to [`WARDROBE_ZONES`] zones.
pub(crate) fn publish_appearance_wardrobe(
    store: Res<SessionClassStore>,
    mode: Option<Res<sim::HostGameModeSelection>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut seen: Local<Vec<u32>>,
    mut published: Local<Option<Vec<String>>>,
    mut bot_picks: Local<Option<(u32, Vec<u32>)>>,
) {
    // CoD Online: this player's looks, built by the next load or put on in
    // the match under way (`assets::codol_looks`).
    if diag::edition::is_cod_online() {
        let picks = std::array::from_fn(|side| {
            assets::codol_characters::register_look(&store.look[side])
        });
        assets::codol_characters::set_local_looks(
            picks,
            presented
                .snapshot()
                .map(|snap| snap.meta.kind)
                .or_else(|| mode.as_deref().map(|mode| mode.kind()))
                .or_else(|| Some(sim::host_game_mode_kind()))
                .map(|kind| !kind.is_team()),
        );
    }
    if let Some(snap) = presented.snapshot() {
        for (holder, outfit) in &snap.meta.appearances {
            if *holder != local.0 && !seen.contains(outfit) {
                seen.insert(0, *outfit);
                seen.truncate(16);
            }
        }
    }
    let catalog = assets::outfit_catalog::catalog();
    // Game Setup's "Bot Models: Custom": the bots dress only in outfits the
    // map loaded, so borrow a few for them too. Picked once per run, and
    // again when Game Setup's bot model pool changes: picks from the old pool
    // are filtered out when bots dress, which left them in the map's own
    // soldiers (MW3's on an MW3 map with MW3 switched off).
    if sim::rules::bot_custom_models() {
        let pool = outfits::bot_pool();
        // An empty pick is retried: the catalog fills in once the skin
        // indexes are built.
        if bot_picks
            .as_ref()
            .is_none_or(|(picked_for, picks)| *picked_for != pool || picks.is_empty())
        {
            let picks = pick_bot_outfits(&catalog, &store);
            if bot_picks.as_ref().is_none_or(|(picked_for, old)| *picked_for != pool || *old != picks) {
                diag::info!(Ui, "appearance: bot outfits {picks:?} (pool {pool:#06x})");
            }
            *bot_picks = Some((pool, picks));
        }
    } else {
        *bot_picks = None;
    }
    let bot_picks: &[u32] = bot_picks.as_ref().map_or(&[], |(_, picks)| picks);
    let keys = store
        .look
        .iter()
        .filter_map(|key| catalog.by_key(key))
        .chain(bot_picks.iter().filter_map(|id| catalog.get(*id)))
        .chain(seen.iter().filter_map(|id| catalog.get(*id)));
    // The guns are held in the sleeves of the outfit each side wears: the
    // free-for-all pick on both where there are no teams.
    let team_mode = presented
        .snapshot()
        .map(|snap| snap.meta.kind)
        .or_else(|| mode.as_deref().map(|mode| mode.kind()))
        .unwrap_or_else(sim::host_game_mode_kind)
        .is_team();
    let zombies = mode.as_deref().copied().unwrap_or_else(sim::HostGameModeSelection::from_env).is_zombies();
    assets::sandbox::skins::set_zombies_match(zombies);
    let zombies = zombies && !diag::edition::is_cod_online();
    assets::sandbox::skins::set_outfits_worn([false, true].map(|axis| {
        let key = &store.look[side_index(side_worn(zombies, team_mode, axis))];
        let team_mode = team_mode && !zombies;
        catalog
            .by_key(key)
            .filter(|outfit| outfits::host_permits(outfit.id, team_mode, axis))
            .map(|outfit| outfit.wardrobe_name())
    }));
    let mut zones: Vec<&str> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for outfit in keys {
        let name = outfit.wardrobe_name();
        if names.contains(&name) {
            continue;
        }
        if !zones.contains(&outfit.zone.as_str()) {
            if zones.len() >= WARDROBE_ZONES {
                continue;
            }
            zones.push(&outfit.zone);
        }
        names.push(name);
    }
    if published.as_ref() != Some(&names) {
        diag::info!(Ui, "appearance: the next load borrows {names:?}");
        assets::outfit_catalog::set_appearance_wardrobe(names.clone());
        *published = Some(names);
    }
}

/// Outfits borrowed for bots: at most [`BOT_OUTFITS`], from at most
/// [`BOT_ZONES`] donor zones besides this player's own picks, with something
/// for each side.
fn pick_bot_outfits(catalog: &assets::outfit_catalog::OutfitCatalog, store: &SessionClassStore) -> Vec<u32> {
    const BOT_OUTFITS: usize = 8;
    const BOT_ZONES: usize = 3;
    let mut rng = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
        | 1;
    let mut order: Vec<&assets::outfit_catalog::Outfit> = catalog
        .outfits
        .iter()
        .filter(|outfit| outfits::bot_permits(outfit.id, false, false))
        // Game Setup's bot model pool: only its games and faction load.
        .filter(|outfit| outfits::bot_pool_permits(outfit.id))
        .collect();
    for i in (1..order.len()).rev() {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        order.swap(i, (rng % (i as u64 + 1)) as usize);
    }
    let own: Vec<&str> = store
        .look
        .iter()
        .filter_map(|key| catalog.by_key(key))
        .map(|outfit| outfit.zone.as_str())
        .collect();
    // One for each side of a team match first, then any.
    let sides = [false, true].map(|axis| {
        order.iter().copied().find(|outfit| {
            outfits::bot_permits(outfit.id, true, axis)
                && outfits::bot_pool_permits_side(outfit.id, true, axis)
        })
    });
    let mut zones: Vec<&str> = Vec::new();
    let mut picks: Vec<u32> = Vec::new();
    for outfit in sides.into_iter().flatten().chain(order.iter().copied()) {
        if picks.len() >= BOT_OUTFITS || picks.contains(&outfit.id) {
            continue;
        }
        let zone = outfit.zone.as_str();
        if !own.contains(&zone) && !zones.contains(&zone) {
            if zones.len() >= BOT_ZONES {
                continue;
            }
            zones.push(zone);
        }
        picks.push(outfit.id);
    }
    picks
}

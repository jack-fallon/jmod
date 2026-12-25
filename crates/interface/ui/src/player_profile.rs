//! The main menu's Player screen (`player`): name, clan tag, level,
//! prestige, calling card and emblem (`frame::PlayerProfile`), saved in
//! `Settings/Profile/player.txt` and sent to the host in every match
//! (`sim::ClientAction::SetPlayerCard`; the clan tag rides in the name, as
//! MW2 shows it, through `console`'s name sync).
//!
//! The calling card is a row of MW2's `mp/cardTitleTable.csv` (column 1 its
//! title text, column 2 its background), the emblem a row of
//! `mp/cardIconTable.csv` (column 1 its picture): the same rows MW2's
//! `playercard_*` menus read for the killed-by and you-killed cards.

use std::sync::RwLock;

use bevy::{
    input::keyboard::{Key, KeyboardInput},
    prelude::*,
};
use frame::PlayerProfile;
use frame::profile::{CLAN_TAG_LEN, PROFILE_MAX_RANK};
use net::{ClientActionInbox, LocalPresentClient, PresentedSnapshot};

use crate::RetailMenuStack;

pub(crate) const SCREEN: &str = "player";
pub(crate) const CARDS: &str = "player_cards";
pub(crate) const EMBLEMS: &str = "player_emblems";
pub(crate) const PRESTIGES: &str = "player_prestige";
/// Columns of each picker's grid: paging steps past the edge columns.
pub(crate) const CARD_COLUMNS: usize = 2;
pub(crate) const EMBLEM_COLUMNS: usize = 8;
/// Calling cards per picker page (two columns of six).
pub(crate) const CARD_PAGE: usize = 12;
/// Emblems per picker page (eight columns of five).
pub(crate) const EMBLEM_PAGE: usize = 40;
pub(crate) const TITLE_TABLE: &str = "mp/cardTitleTable.csv";
pub(crate) const ICON_TABLE: &str = "mp/cardIconTable.csv";
const NAME_LEN: usize = 15;
const FILE_HEADER: &str = "iw4l-player 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Clan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerOp {
    /// Start (or finish) typing into a field.
    Edit(Field),
    Rank(i32),
    Prestige(i32),
    PickCard(u32),
    PickEmblem(u32),
    /// A stored prestige (`frame::profile::PRESTIGE_STYLES`), 0 for none.
    PickPrestige(i32),
    /// Turn the open picker a page.
    Page(i32),
    /// A random card, emblem, level and prestige.
    Randomize,
}

/// What the Player screens draw: published by [`publish_view`] whenever it
/// changes, read by `screens::player`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerView {
    pub profile: PlayerProfile,
    pub name: String,
    pub typing: Option<(Field, String)>,
    pub page: usize,
}

static VIEW: RwLock<Option<PlayerView>> = RwLock::new(None);

pub fn view() -> PlayerView {
    VIEW.read().ok().and_then(|view| view.clone()).unwrap_or_default()
}

/// `mp/cardIconTable.csv` rows whose picture is a sprite sheet
/// ([`looks_like_atlas`]), found by [`scan_emblem_atlases`]: the emblem
/// picker leaves them out.
static ATLAS_EMBLEMS: RwLock<Vec<u32>> = RwLock::new(Vec::new());

/// The emblem rows the picker offers, in table order.
pub(crate) fn emblem_rows(total: usize) -> Vec<u32> {
    if diag::edition::is_cod_online() {
        return (0..total as u32).collect();
    }
    let hidden = ATLAS_EMBLEMS.read().map(|rows| rows.clone()).unwrap_or_default();
    (0..total as u32).filter(|row| !hidden.contains(row)).collect()
}

/// Looks at every emblem's picture once per menu catalog, the first time
/// the emblem picker opens or a random card is asked for.
fn scan_emblem_atlases(
    menus: Option<Res<assets::MenuCatalog>>,
    root: Option<Res<crate::UiAssetRoot>>,
    stack: Res<RetailMenuStack>,
    mut intents: MessageReader<crate::UiIntent>,
    mut revision: ResMut<crate::menu::ShellRevision>,
    mut scanned: Local<bool>,
) {
    // CoD Online's emblems are single pictures.
    if diag::edition::is_cod_online() {
        return;
    }
    let Some(menus) = menus else { return };
    if menus.is_changed() {
        *scanned = false;
    }
    let wanted = stack.names.last().map(String::as_str) == Some(EMBLEMS)
        || intents.read().any(|intent| matches!(intent, crate::UiIntent::Player(PlayerOp::Randomize)));
    if *scanned || !wanted {
        return;
    }
    let Some(table) = menus.string_table(ICON_TABLE) else { return };
    *scanned = true;
    let games = root.as_deref().and_then(|root| root.0.as_deref());
    let mut hidden = Vec::new();
    for row in 0..table.rows as u32 {
        let stem = table.cell(row as i32, 1);
        if stem.is_empty() {
            continue;
        }
        let atlas = if let Some(image) = menus.zone_image(stem) {
            looks_like_atlas(image.width, image.height, &image.rgba)
        } else if let Some(games) = games {
            let name = menus.material_image(stem).unwrap_or(stem);
            matches!(assets::decode_ui_image(games, name), Ok(Some((w, h, rgba))) if looks_like_atlas(w, h, &rgba))
        } else {
            false
        };
        if atlas {
            hidden.push(row);
        }
    }
    diag::info!(Ui, "player: {} sprite-sheet emblems left out of the picker: {hidden:?}", hidden.len());
    if let Ok(mut rows) = ATLAS_EMBLEMS.write() {
        *rows = hidden;
    }
    revision.0 = revision.0.wrapping_add(1);
}

#[derive(Resource, Debug, Default)]
pub(crate) struct PlayerMenu {
    typing: Option<(Field, String)>,
    page: usize,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct PlayerProfileFile {
    path: Option<std::path::PathBuf>,
    written: Option<String>,
}

pub(crate) fn register_player_profile(app: &mut App) {
    app.init_resource::<PlayerProfile>()
        .init_resource::<PlayerMenu>()
        .init_resource::<PlayerProfileFile>()
        .add_systems(
            Update,
            (
                load_profile,
                scan_emblem_atlases,
                apply_player_intents,
                type_player_field,
                // After the menu's own move, so a page turn's edge focus sticks.
                step_with_keys.after(crate::nav::sync_hover_and_nav),
                publish_view,
                save_profile,
                sync_player_card,
            )
                .chain(),
        );
}

fn encode(profile: &PlayerProfile) -> String {
    format!(
        "{FILE_HEADER}\nrank\t{}\nprestige\t{}\ntitle\t{}\nicon\t{}\nclan\t{}\n",
        profile.rank, profile.prestige, profile.title, profile.icon, profile.clan_tag
    )
}

fn decode(text: &str, profile: &mut PlayerProfile) -> bool {
    let mut lines = text.lines();
    if lines.next() != Some(FILE_HEADER) {
        return false;
    }
    for line in lines {
        let Some((key, value)) = line.split_once('\t') else {
            continue;
        };
        match key {
            "rank" => profile.rank = value.parse().unwrap_or(profile.rank).clamp(0, PROFILE_MAX_RANK),
            "prestige" => {
                let stored = value.parse().unwrap_or(0);
                profile.prestige = if frame::profile::prestige_parts(stored).is_some() { stored } else { 0 };
            }
            "title" => profile.title = value.parse().unwrap_or(0),
            "icon" => profile.icon = value.parse().unwrap_or(0),
            "clan" => profile.clan_tag = clean_clan(value),
            _ => {}
        }
    }
    true
}

fn clean_clan(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(CLAN_TAG_LEN)
        .collect()
}

fn load_profile(
    identity: Option<Res<frame::LaunchIdentity>>,
    mut profile: ResMut<PlayerProfile>,
    mut file: ResMut<PlayerProfileFile>,
) {
    if profile.loaded {
        return;
    }
    let Some(identity) = identity else { return };
    if identity.artifacts.as_os_str().is_empty() {
        return;
    }
    // CoD Online's cards and emblems are its own lists, numbered apart
    // from MW2's tables, so its card is kept in its own file.
    let name = if diag::edition::is_cod_online() { "player-cod-online.txt" } else { "player.txt" };
    let path = diag::home::profile_beside(&identity.artifacts).join(name);
    let mut loaded = profile.clone();
    match std::fs::read_to_string(&path) {
        Ok(text) if decode(&text, &mut loaded) => {
            file.written = Some(text);
            diag::info!(
                Ui,
                "player: profile loaded (level {}, prestige {}, card {}, emblem {}, clan `{}`)",
                loaded.rank + 1,
                loaded.prestige,
                loaded.title,
                loaded.icon,
                loaded.clan_tag
            );
        }
        Ok(_) => diag::warn!(Ui, "player: {} is not a profile; using defaults", path.display()),
        Err(_) => diag::info!(Ui, "player: no saved profile; using defaults"),
    }
    // CoD Online has no prestige; an older profile may hold one.
    if diag::edition::is_cod_online() {
        loaded.prestige = 0;
    }
    loaded.loaded = true;
    file.path = Some(path);
    *profile = loaded;
}

fn save_profile(profile: Res<PlayerProfile>, mut file: ResMut<PlayerProfileFile>) {
    if !profile.is_changed() || !profile.loaded {
        return;
    }
    let text = encode(&profile);
    if file.written.as_deref() == Some(text.as_str()) {
        return;
    }
    let Some(path) = file.path.clone() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temporary = path.with_extension("txt.tmp");
    match std::fs::write(&temporary, &text).and_then(|()| std::fs::rename(&temporary, &path)) {
        Ok(()) => file.written = Some(text),
        Err(error) => diag::warn!(Ui, "player: could not save {}: {error}", path.display()),
    }
}

fn table_rows(menus: Option<&assets::MenuCatalog>, table: &str) -> usize {
    // CoD Online's own cards and emblems instead of MW2's tables.
    if diag::edition::is_cod_online() {
        match table {
            TITLE_TABLE => return assets::menu_theme_art::CODOL_CARDS.len(),
            ICON_TABLE => return assets::menu_theme_art::CODOL_EMBLEMS.len(),
            _ => {}
        }
    }
    menus
        .and_then(|menus| menus.string_table(table))
        .map_or(0, |table| table.rows)
}

/// A small, fixed mix of the inputs: no `rand` dependency in `ui`.
fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

fn apply_player_intents(
    mut intents: MessageReader<crate::UiIntent>,
    mut profile: ResMut<PlayerProfile>,
    mut menu: ResMut<PlayerMenu>,
    mut settings: ResMut<frame::GameSettings>,
    mut stack: ResMut<RetailMenuStack>,
    mut focus: ResMut<crate::nav::Focus>,
    menus: Option<Res<assets::MenuCatalog>>,
    mut last_top: Local<Option<String>>,
) {
    for intent in intents.read() {
        let crate::UiIntent::Player(op) = intent else {
            continue;
        };
        match op {
            PlayerOp::Edit(field) => {
                if let Some((typing, buffer)) = menu.typing.take() {
                    commit(typing, &buffer, &mut profile, &mut settings);
                    if typing == *field {
                        continue;
                    }
                }
                let buffer = match field {
                    Field::Name => settings.player_name.clone(),
                    Field::Clan => profile.clan_tag.clone(),
                };
                menu.typing = Some((*field, buffer));
            }
            PlayerOp::Rank(step) => {
                profile.rank = (profile.rank + step).rem_euclid(PROFILE_MAX_RANK + 1);
            }
            PlayerOp::Prestige(step) => {
                // Steps through the chosen game's badges (MW2's by default).
                let (style, level) = frame::profile::prestige_parts(profile.prestige).unwrap_or((0, 0));
                let levels = frame::profile::PRESTIGE_STYLES[style].levels;
                let level = (level + step).rem_euclid(levels + 1);
                profile.prestige = if level == 0 { 0 } else { style as i32 * 100 + level };
            }
            PlayerOp::PickPrestige(prestige) => {
                profile.prestige = if *prestige == 0 || frame::profile::prestige_parts(*prestige).is_some() {
                    *prestige
                } else {
                    0
                };
                if stack.names.last().map(String::as_str) == Some(PRESTIGES) {
                    stack.names.pop();
                }
                focus.widget = Some("player/prestige".into());
            }
            PlayerOp::PickCard(row) => {
                profile.title = *row;
                close_picker(&mut stack, &mut focus, "player/card");
            }
            PlayerOp::PickEmblem(row) => {
                profile.icon = *row;
                close_picker(&mut stack, &mut focus, "player/emblem");
            }
            PlayerOp::Page(step) => {
                let (rows, per) = match stack.names.last().map(String::as_str) {
                    Some(CARDS) => (table_rows(menus.as_deref(), TITLE_TABLE), CARD_PAGE),
                    Some(EMBLEMS) => (emblem_rows(table_rows(menus.as_deref(), ICON_TABLE)).len(), EMBLEM_PAGE),
                    _ => continue,
                };
                let pages = rows.div_ceil(per).max(1) as i64;
                menu.page = (menu.page as i64 + i64::from(*step)).rem_euclid(pages) as usize;
            }
            PlayerOp::Randomize => {
                let seed = mix(std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |time| time.as_nanos() as u64));
                let titles = table_rows(menus.as_deref(), TITLE_TABLE).max(1) as u64;
                let icons = emblem_rows(table_rows(menus.as_deref(), ICON_TABLE));
                profile.title = (seed % titles) as u32;
                profile.icon = icons.get((mix(seed ^ 1) % icons.len().max(1) as u64) as usize).copied().unwrap_or(0);
                profile.rank = (mix(seed ^ 2) % (PROFILE_MAX_RANK as u64 + 1)) as i32;
                let styles = frame::profile::PRESTIGE_STYLES.len() as u64;
                let style = (mix(seed ^ 4) % styles) as usize;
                let levels = frame::profile::PRESTIGE_STYLES[style].levels as u64;
                let level = (mix(seed ^ 3) % (levels + 1)) as i32;
                // CoD Online has no prestige.
                profile.prestige = if level == 0 || diag::edition::is_cod_online() { 0 } else { style as i32 * 100 + level };
            }
        }
    }
    // A picker opens on the page that holds the current pick. (Only when it
    // opens: other systems mark the stack changed every frame.)
    let top = stack.names.last().map(String::as_str);
    if last_top.as_deref() != top {
        match top {
            Some(CARDS) => menu.page = profile.title as usize / CARD_PAGE,
            Some(EMBLEMS) => {
                let rows = emblem_rows(table_rows(menus.as_deref(), ICON_TABLE));
                menu.page = rows.iter().position(|&row| row == profile.icon).unwrap_or(0) / EMBLEM_PAGE;
            }
            _ => {}
        }
        *last_top = top.map(str::to_owned);
    }
    if top != Some(SCREEN) && menu.typing.is_some() {
        menu.typing = None;
    }
}

fn close_picker(stack: &mut RetailMenuStack, focus: &mut crate::nav::Focus, target: &str) {
    if matches!(stack.names.last().map(String::as_str), Some(CARDS | EMBLEMS)) {
        stack.names.pop();
    }
    focus.widget = Some(target.into());
}

fn commit(field: Field, buffer: &str, profile: &mut PlayerProfile, settings: &mut frame::GameSettings) {
    match field {
        Field::Name => {
            let name: String = buffer.trim().chars().take(NAME_LEN).collect();
            if !name.is_empty() && settings.player_name != name {
                settings.player_name = name;
                settings.touch();
            }
        }
        Field::Clan => {
            let clan = clean_clan(buffer);
            if profile.clan_tag != clan {
                profile.clan_tag = clan;
            }
        }
    }
}

/// Typing into the name or clan tag: Enter keeps it, leaving the screen drops it.
fn type_player_field(
    mut keyboard: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<PlayerMenu>,
    mut profile: ResMut<PlayerProfile>,
    mut settings: ResMut<frame::GameSettings>,
) {
    let events: Vec<KeyboardInput> = keyboard.read().cloned().collect();
    let Some((field, buffer)) = menu.typing.clone() else {
        return;
    };
    let limit = match field {
        Field::Name => NAME_LEN,
        Field::Clan => CLAN_TAG_LEN,
    };
    let mut text = buffer.clone();
    let mut done = false;
    for event in events.iter().filter(|event| event.state.is_pressed()) {
        match &event.logical_key {
            Key::Character(typed)
                if !keys.pressed(KeyCode::ControlLeft) && !keys.pressed(KeyCode::ControlRight) =>
            {
                for ch in typed.chars().filter(|ch| match field {
                    Field::Name => ch.is_ascii_graphic(),
                    Field::Clan => ch.is_ascii_alphanumeric(),
                }) {
                    if text.chars().count() < limit {
                        text.push(ch);
                    }
                }
            }
            Key::Space if field == Field::Name && text.chars().count() < limit => text.push(' '),
            Key::Backspace => {
                text.pop();
            }
            Key::Enter => done = true,
            _ => {}
        }
    }
    if done {
        menu.typing = None;
        commit(field, &text, &mut profile, &mut settings);
    } else if text != buffer {
        menu.typing = Some((field, text));
    }
}

/// Left / right step the focused level or prestige. In the calling card and
/// emblem pickers, left / right past the edge column, the bumpers (LB / RB),
/// Q / E and Page Up / Down turn the page.
#[allow(clippy::too_many_arguments)]
fn step_with_keys(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    native_gamepad: Res<frame::NativeGamepadInput>,
    stack: Res<RetailMenuStack>,
    mut focus: ResMut<crate::nav::Focus>,
    menu: Res<PlayerMenu>,
    mut intents: MessageWriter<crate::UiIntent>,
    mut last_focus: Local<Option<String>>,
) {
    // Where focus stood before this frame's navigation moved it.
    let before = last_focus.clone();
    *last_focus = focus.widget.clone();
    if menu.typing.is_some() {
        return;
    }
    let pad = gamepads.iter().next();
    let left = keys.just_pressed(KeyCode::ArrowLeft)
        || keys.just_pressed(KeyCode::KeyA)
        || native_gamepad.just_pressed(frame::GAMEPAD_DPAD_LEFT)
        || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::DPadLeft));
    let right = keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::KeyD)
        || native_gamepad.just_pressed(frame::GAMEPAD_DPAD_RIGHT)
        || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::DPadRight));
    let step = i32::from(right) - i32::from(left);
    let page = if keys.just_pressed(KeyCode::PageUp)
        || keys.just_pressed(KeyCode::KeyQ)
        || native_gamepad.just_pressed(frame::GAMEPAD_LEFT_SHOULDER)
        || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::LeftTrigger))
    {
        -1
    } else if keys.just_pressed(KeyCode::PageDown)
        || keys.just_pressed(KeyCode::KeyE)
        || native_gamepad.just_pressed(frame::GAMEPAD_RIGHT_SHOULDER)
        || pad.is_some_and(|pad| pad.just_pressed(GamepadButton::RightTrigger))
    {
        1
    } else {
        0
    };
    let top = stack.names.last().map(String::as_str);
    match top {
        Some(SCREEN) if step != 0 => match focus.widget.as_deref() {
            Some("player/level") => {
                intents.write(crate::UiIntent::Player(PlayerOp::Rank(step)));
            }
            Some("player/prestige") => {
                intents.write(crate::UiIntent::Player(PlayerOp::Prestige(step)));
            }
            _ => {}
        },
        Some(picker @ (CARDS | EMBLEMS)) => {
            let (prefix, columns, per) = if picker == CARDS {
                ("player_cards/", CARD_COLUMNS, CARD_PAGE)
            } else {
                ("player_emblems/", EMBLEM_COLUMNS, EMBLEM_PAGE)
            };
            let slot = before
                .as_deref()
                .and_then(|id| id.strip_prefix(prefix))
                .and_then(|slot| slot.parse::<usize>().ok());
            let edge_step = match slot {
                Some(slot) if step < 0 && slot % columns == 0 => -1,
                Some(slot) if step > 0 && (slot % columns == columns - 1 || slot + 1 == per) => 1,
                _ => 0,
            };
            let turn = if page != 0 { page } else { edge_step };
            if turn != 0 {
                intents.write(crate::UiIntent::Player(PlayerOp::Page(turn)));
                // Keep the row; land on the edge the page turned towards.
                if let Some(slot) = slot {
                    let row = slot / columns;
                    let column = if turn > 0 { 0 } else { columns - 1 };
                    let target = format!("{prefix}{}", row * columns + column);
                    focus.widget = Some(target.clone());
                    *last_focus = Some(target);
                }
            }
        }
        _ => {}
    }
}

fn publish_view(
    profile: Res<PlayerProfile>,
    menu: Res<PlayerMenu>,
    settings: Res<frame::GameSettings>,
    mut revision: ResMut<crate::menu::ShellRevision>,
) {
    if !profile.is_changed() && !menu.is_changed() && !settings.is_changed() {
        return;
    }
    let next = PlayerView {
        profile: profile.clone(),
        name: settings.player_name.clone(),
        typing: menu.typing.clone(),
        page: menu.page,
    };
    let Ok(mut view) = VIEW.write() else { return };
    if view.as_ref() != Some(&next) {
        *view = Some(next);
        revision.0 = revision.0.wrapping_add(1);
    }
}

/// Asks the host for this profile's card whenever the match shows another,
/// as Appearance does for outfits.
fn sync_player_card(
    profile: Res<PlayerProfile>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut inbox: Option<ResMut<ClientActionInbox>>,
    mut seq: ResMut<net::ActionRequestIds>,
    mut asked: Local<Option<((i32, i32, u32, u32), std::time::Instant)>>,
) {
    if !profile.loaded {
        return;
    }
    let Some(meta) = presented.snapshot().and_then(|snap| snap.meta.for_client(local.0)) else {
        return;
    };
    let wanted = (profile.rank, profile.prestige, profile.title, profile.icon);
    let shown = (meta.rank, meta.prestige, meta.player_card_title, meta.player_card_icon);
    if shown == wanted {
        return;
    }
    if asked.is_some_and(|(card, at)| card == wanted && at.elapsed() < std::time::Duration::from_secs(2)) {
        return;
    }
    let Some(inbox) = inbox.as_deref_mut() else { return };
    *asked = Some((wanted, std::time::Instant::now()));
    let action = sim::ClientAction::SetPlayerCard {
        request_id: seq.allocate(),
        rank: profile.rank,
        prestige: profile.prestige,
        title: profile.title,
        icon: profile.icon,
    };
    match inbox.push(local.0, action) {
        Ok(()) => diag::info!(
            Ui,
            "player: card sent (level {}, prestige {}, card {}, emblem {})",
            profile.rank + 1,
            profile.prestige,
            profile.title,
            profile.icon
        ),
        Err(error) => diag::info!(Ui, "player: card not queued — {error}"),
    }
}

/// Whether a picture is a sprite sheet: many small, separate pictures laid
/// out in a grid (some `mp/cardIconTable.csv` rows point at one) rather than
/// one emblem. Counts the runs of filled columns and of filled rows, a run
/// being cut by a fully empty line; "filled" is opaque where the picture
/// has transparency, else unlike the corner colour.
pub(crate) fn looks_like_atlas(width: u32, height: u32, rgba: &[u8]) -> bool {
    let (w, h) = (width as usize, height as usize);
    if w < 16 || h < 16 || rgba.len() < w * h * 4 {
        return false;
    }
    let pixel = |x: usize, y: usize| &rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
    let clear = rgba.chunks_exact(4).filter(|p| p[3] < 128).count();
    let transparent = clear * 10 >= w * h;
    let corner = pixel(0, 0);
    let ink = |x: usize, y: usize| {
        let p = pixel(x, y);
        if transparent {
            p[3] >= 48
        } else {
            (0..3).map(|c| i32::from(p[c]).abs_diff(i32::from(corner[c]))).sum::<u32>() > 60
        }
    };
    let runs = |lines: usize, along: usize, filled: &dyn Fn(usize, usize) -> bool| {
        // A line is empty when (almost) none of it is ink.
        let noise = (along / 64).max(1);
        let mut count = 0;
        let mut inside = false;
        for line in 0..lines {
            let full = (0..along).filter(|&i| filled(line, i)).count() > noise;
            if full && !inside {
                count += 1;
            }
            inside = full;
        }
        count
    };
    let columns = runs(w, h, &|x, y| ink(x, y));
    let rows = runs(h, w, &|y, x| ink(x, y));
    columns >= 5 && rows >= 3 && columns * rows >= 20
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_file_round_trips() {
        let profile = PlayerProfile {
            rank: 41,
            prestige: 7,
            title: 312,
            icon: 88,
            clan_tag: "IW4L".into(),
            loaded: true,
        };
        let mut read = PlayerProfile::default();
        assert!(decode(&encode(&profile), &mut read));
        read.loaded = true;
        assert_eq!(read, profile);
    }

    #[test]
    fn atlas_is_a_grid_of_small_pictures() {
        let (w, h) = (64u32, 64u32);
        let mut grid = vec![0u8; (w * h * 4) as usize];
        let mut single = grid.clone();
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4 + 3) as usize;
                // 8 x 4 little squares with gaps between them.
                if x % 8 < 5 && y % 16 < 10 {
                    grid[i] = 255;
                }
                // One round emblem.
                let (dx, dy) = (x as i32 - 32, y as i32 - 32);
                if dx * dx + dy * dy < 26 * 26 {
                    single[i] = 255;
                }
            }
        }
        assert!(looks_like_atlas(w, h, &grid));
        assert!(!looks_like_atlas(w, h, &single));
    }

    #[test]
    fn clan_tag_is_four_letters() {
        assert_eq!(clean_clan("ab[cd]ef"), "abcd");
        let profile = PlayerProfile { clan_tag: "IW4L".into(), ..Default::default() };
        assert_eq!(profile.shown_name("jack"), "[IW4L]jack");
    }
}

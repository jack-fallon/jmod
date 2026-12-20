//! The Player screen and its calling card and emblem pickers
//! (`crate::player_profile`).

use super::*;
use crate::player_profile::{
    CARD_COLUMNS, CARD_PAGE, CARDS, EMBLEM_COLUMNS, EMBLEM_PAGE, EMBLEMS, Field, ICON_TABLE, PRESTIGES, PlayerOp,
    SCREEN, TITLE_TABLE,
};
use frame::profile::{PRESTIGE_STYLES, foreign_prestige_badge, mw2_prestige, prestige_parts};

const ROW_X: f32 = -107.0;
const ROW_W: f32 = 300.0;
const CARD_X: f32 = 380.0;
const CARD_Y: f32 = 70.0;
const CARD_W: f32 = 360.0;
/// MW2's calling-card art is about 6.4 : 1.
const CARD_H: f32 = 56.0;

fn intent(op: PlayerOp) -> UiIntent {
    UiIntent::Player(op)
}

fn cell<'a>(menus: Option<&'a MenuCatalog>, table: &str, row: u32, col: i32) -> &'a str {
    menus
        .and_then(|menus| menus.string_table(table))
        .map_or("", |table| table.cell(row as i32, col))
}

fn rows(menus: Option<&MenuCatalog>, table: &str) -> usize {
    // CoD Online's own cards and emblems instead of MW2's tables.
    if diag::edition::is_cod_online() {
        match table {
            TITLE_TABLE => return assets::menu_theme_art::CODOL_CARDS.len(),
            ICON_TABLE => return assets::menu_theme_art::CODOL_EMBLEMS.len(),
            _ => {}
        }
    }
    menus.and_then(|menus| menus.string_table(table)).map_or(0, |table| table.rows)
}

/// A calling card's background picture.
pub(super) fn card_picture(menus: Option<&MenuCatalog>, row: u32) -> String {
    if diag::edition::is_cod_online() {
        return assets::menu_theme_art::codol_card(row).unwrap_or_default();
    }
    cell(menus, TITLE_TABLE, row, 2).to_owned()
}

/// A calling card's title text, as MW2's card shows it. Plain cards (the
/// flags and other pictures) have no title key and show no text.
pub(super) fn card_title(menus: Option<&MenuCatalog>, loc: Option<&LocalizeCatalog>, row: u32) -> String {
    // CoD Online's cards are pictures only.
    if diag::edition::is_cod_online() {
        return String::new();
    }
    let key = cell(menus, TITLE_TABLE, row, 1).trim_start_matches('@');
    if key.is_empty() {
        return String::new();
    }
    loc.and_then(|loc| loc.text(key)).map(str::to_owned).unwrap_or_default()
}

/// A card's title over its picture, centred in white as MW2 draws it.
fn card_title_label(id: &str, x: f32, y: f32, w: f32, h: f32, scale: f32, text: &str) -> Widget {
    let mut title = label(id, x, y, w, h, scale, text);
    title.style.text_align_mode = 5;
    title.style.fore_color = [1.0, 1.0, 1.0, 1.0];
    title
}

pub(super) fn emblem_picture(menus: Option<&MenuCatalog>, row: u32) -> String {
    if diag::edition::is_cod_online() {
        return assets::menu_theme_art::codol_emblem(row).unwrap_or_default();
    }
    cell(menus, ICON_TABLE, row, 1).to_owned()
}

/// The rank icon a stored prestige shows: another game's badge from that
/// game's files, else MW2's from `mp/rankIconTable.csv`.
fn rank_icon(menus: Option<&MenuCatalog>, rank: i32, prestige: i32) -> String {
    // CoD Online draws MW2's ranks and prestiges in its own art.
    if diag::edition::is_cod_online() {
        let mw2 = menus
            .and_then(|menus| menus.string_table("mp/rankIconTable.csv"))
            .map_or("", |table| table.lookup_col(&rank.to_string(), 1));
        let level = prestige_parts(prestige).map_or(0, |(_, level)| level);
        return assets::menu_theme_art::codol_rank_icon(mw2, level).unwrap_or_default();
    }
    if let Some((namespace, image)) = foreign_prestige_badge(prestige) {
        return format!("{namespace}:material/{image}");
    }
    menus
        .and_then(|menus| menus.string_table("mp/rankIconTable.csv"))
        .map_or(String::new(), |table| table.lookup_col(&rank.to_string(), mw2_prestige(prestige) + 1).to_owned())
}

/// A CoD Online card's or emblem's name for its help line ("CAMO 01").
fn codol_name(names: &[&str], row: u32) -> Option<String> {
    if !diag::edition::is_cod_online() {
        return None;
    }
    let name = names.get(row as usize)?;
    let split = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    Some(format!("{} {}", &name[..split], &name[split..]).trim().to_ascii_uppercase())
}

/// "COD4 PRESTIGE 3", or "PRESTIGE 3" for MW2's own.
fn prestige_caption(prestige: i32) -> Option<String> {
    let (style, level) = prestige_parts(prestige)?;
    Some(if style == 0 {
        format!("PRESTIGE {level}")
    } else {
        format!("{} PRESTIGE {level}", PRESTIGE_STYLES[style].game)
    })
}

fn control(id: &str, y: f32, caption: &str, op: PlayerOp, help: &str) -> Widget {
    let mut row = button(
        id,
        ROW_X,
        y,
        ROW_W,
        20.0,
        caption,
        vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(intent(op))],
    );
    row.style.text_scale = 0.3;
    row.style.font_enum = 3;
    row.style.text_align_x = 8.0;
    row.style.background = "popup_button_selection_bar_short".into();
    row.help = Some(help.into());
    row
}

fn stepper(id: &str, x: f32, y: f32, caption: &str, op: PlayerOp) -> Widget {
    let mut arrow = button(id, x, y, 28.0, 20.0, caption, vec![ScreenCmd::Emit(intent(op))]);
    arrow.style.font_enum = 3;
    arrow.style.text_scale = 0.3;
    arrow.style.background = "popup_button_selection_bar_short".into();
    arrow
}

fn screen(id: &str, widgets: Vec<Widget>) -> Screen {
    let mut widgets = widgets;
    for widget in &mut widgets {
        widget.style.canvas = crate::model::Canvas::Wide;
    }
    Screen {
        id: id.into(),
        layer: UiLayer::Shell,
        modality: Modality::Opaque,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

/// MW2's player card: the calling card's background and title, the emblem,
/// the rank icon and level, and the name with its clan tag.
pub(super) fn player_card(
    prefix: &str,
    menus: Option<&MenuCatalog>,
    loc: Option<&LocalizeCatalog>,
    view: &crate::player_profile::PlayerView,
    x: f32,
    y: f32,
) -> Vec<Widget> {
    let profile = &view.profile;
    // MW2's Title screen: the card picture with its title centred on it,
    // the name small along the bottom left, the emblem on the right.
    let mut widgets = vec![tinted_panel(&format!("{prefix}/frame"), x - 2.0, y - 2.0, CARD_W + 4.0, CARD_H + 32.0, [0.0, 0.0, 0.0, 0.6])];
    let art_w = CARD_W - CARD_H;
    widgets.push(image(&format!("{prefix}/background"), x, y, art_w, CARD_H, &card_picture(menus, profile.title)));
    widgets.push(image(&format!("{prefix}/emblem"), x + art_w + 4.0, y + 4.0, CARD_H - 8.0, CARD_H - 8.0, &emblem_picture(menus, profile.icon)));
    widgets.push(card_title_label(&format!("{prefix}/title"), x, y + 4.0, art_w, CARD_H * 0.5, 0.34, &card_title(menus, loc, profile.title)));
    let mut name = label(&format!("{prefix}/name"), x + 6.0, y + CARD_H - 18.0, art_w - 12.0, 16.0, 0.26, &profile.shown_name(&view.name).to_ascii_uppercase());
    name.style.font_enum = 3;
    widgets.push(name);
    let text_x = x + 4.0;
    widgets.push(image(&format!("{prefix}/rank_icon"), text_x, y + CARD_H + 4.0, 22.0, 22.0, &rank_icon(menus, profile.rank, profile.prestige)));
    let level = match prestige_caption(profile.prestige) {
        Some(prestige) => format!("LEVEL {}  ·  {prestige}", profile.rank + 1),
        None => format!("LEVEL {}", profile.rank + 1),
    };
    widgets.push(label(&format!("{prefix}/level"), text_x + 28.0, y + CARD_H + 6.0, 260.0, 18.0, 0.26, &level));
    widgets
}

pub(super) fn player_menu(host: Host<'_>) -> Screen {
    let view = crate::player_profile::view();
    let profile = &view.profile;
    let mut widgets = retail_lobby_background("player");
    widgets.push(retail_title("player/title", -47.0, 28.0, 240.0, "PLAYER"));
    widgets.push(tinted_panel("player/list_bg", ROW_X, 62.0, ROW_W + 72.0, 200.0, [0.0, 0.0, 0.0, 0.4]));

    let typing = |field: Field| view.typing.as_ref().filter(|(f, _)| *f == field).map(|(_, text)| text.clone());
    let mut name = control("player/name", 70.0, &format!("NAME: {}", view.name), PlayerOp::Edit(Field::Name), "Your name in every match (15 characters). ENTER to keep it.");
    if let Some(text) = typing(Field::Name) {
        name.content = Content::TextEdit { label: "NAME".into(), cursor: text.chars().count(), buffer: text, editing: true };
    }
    widgets.push(name);
    let clan_caption = if profile.clan_tag.is_empty() { "CLAN TAG: NONE".to_owned() } else { format!("CLAN TAG: [{}]", profile.clan_tag) };
    let mut clan = control("player/clan", 94.0, &clan_caption, PlayerOp::Edit(Field::Clan), "Up to four letters or digits, shown in brackets before your name. ENTER to keep it; clear it to remove.");
    if let Some(text) = typing(Field::Clan) {
        clan.content = Content::TextEdit { label: "CLAN TAG".into(), cursor: text.chars().count(), buffer: text, editing: true };
    }
    widgets.push(clan);

    widgets.push(control("player/level", 118.0, &format!("LEVEL: {}", profile.rank + 1), PlayerOp::Rank(1), "Your level, 1 to 70 (LEFT / RIGHT to step)."));
    widgets.push(stepper("player/level_down", ROW_X + ROW_W + 8.0, 118.0, "<", PlayerOp::Rank(-1)));
    widgets.push(stepper("player/level_up", ROW_X + ROW_W + 40.0, 118.0, ">", PlayerOp::Rank(1)));
    let prestige = match prestige_parts(profile.prestige) {
        None => "PRESTIGE: NONE".to_owned(),
        Some((0, level)) => format!("PRESTIGE: {level}"),
        Some((style, level)) => format!("PRESTIGE: {} {level}", PRESTIGE_STYLES[style].game),
    };
    let mut prestige_row = control("player/prestige", 142.0, &prestige, PlayerOp::Prestige(1), if diag::edition::is_cod_online() { "Choose a prestige badge (LEFT / RIGHT to step)." } else { "Choose a prestige badge from MW2, COD4, WaW, MW3 or BO1 (LEFT / RIGHT steps through the chosen game's)." });
    prestige_row.on_activate = vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Open(PRESTIGES.into())];
    widgets.push(prestige_row);
    widgets.push(stepper("player/prestige_down", ROW_X + ROW_W + 8.0, 142.0, "<", PlayerOp::Prestige(-1)));
    widgets.push(stepper("player/prestige_up", ROW_X + ROW_W + 40.0, 142.0, ">", PlayerOp::Prestige(1)));

    let card_caption = match card_title(host.menus, host.loc, profile.title) {
        title if title.is_empty() => "CALLING CARD".to_owned(),
        title => format!("CALLING CARD: {}", title.to_ascii_uppercase()),
    };
    let mut card = control("player/card", 166.0, &card_caption, PlayerOp::Page(0), "Choose the title and background of your calling card.");
    card.on_activate = vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Open(CARDS.into())];
    widgets.push(card);
    let mut emblem = control("player/emblem", 190.0, "EMBLEM", PlayerOp::Page(0), "Choose the emblem on your calling card.");
    emblem.on_activate = vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Open(EMBLEMS.into())];
    widgets.push(emblem);
    widgets.push(control("player/random", 230.0, "RANDOM CARD", PlayerOp::Randomize, "A random calling card, emblem, level and prestige."));

    let mut heading = label("player/preview_heading", CARD_X, CARD_Y - 24.0, 300.0, 18.0, 0.26, "AS OTHER PLAYERS SEE YOU");
    heading.style.fore_color = [1.0, 1.0, 1.0, 0.6];
    widgets.push(heading);
    widgets.extend(player_card("player/preview", host.menus, host.loc, &view, CARD_X, CARD_Y));
    let mut note = label(
        "player/note",
        CARD_X,
        CARD_Y + CARD_H + 40.0,
        CARD_W,
        60.0,
        0.22,
        "Shown on kill cards, the scoreboard and over your head.",
    );
    note.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    widgets.push(note);
    widgets.push(button("player/back", 40.0, 446.0, 160.0, 20.0, "BACK - ESC", vec![ScreenCmd::Back]));
    screen(SCREEN, widgets)
}

fn pages(id: &str, page: usize, total: usize, per: usize, widgets: &mut Vec<Widget>) {
    let count = total.div_ceil(per).max(1);
    let y = 416.0;
    // PREV and NEXT sit side by side so left / right moves between them.
    for (suffix, x, caption, step) in [("prev", ROW_X + 8.0, "< PREV", -1), ("next", ROW_X + 76.0, "NEXT >", 1)] {
        let mut arrow = button(&format!("{id}/page_{suffix}"), x, y, 64.0, 20.0, caption, vec![ScreenCmd::Emit(intent(PlayerOp::Page(step)))]);
        arrow.style.font_enum = 3;
        arrow.style.text_scale = 0.3;
        widgets.push(arrow);
    }
    widgets.push(label(&format!("{id}/page_count"), ROW_X + 160.0, y, 200.0, 20.0, 0.3, &format!("{} / {count}  (LB / RB, Q / E)", page + 1)));
}

pub(super) fn card_picker(host: Host<'_>) -> Screen {
    let view = crate::player_profile::view();
    let total = rows(host.menus, TITLE_TABLE);
    let mut widgets = retail_lobby_background("player_cards");
    widgets.push(retail_title("player_cards/title", -47.0, 28.0, 300.0, "CALLING CARD"));
    let start = view.page * CARD_PAGE;
    let (w, h) = (300.0, 46.0);
    for (slot, row) in (start..total.min(start + CARD_PAGE)).enumerate() {
        let x = ROW_X + (slot % CARD_COLUMNS) as f32 * (w + 12.0);
        let y = 62.0 + (slot / CARD_COLUMNS) as f32 * (h + 12.0);
        let row = row as u32;
        if row == view.profile.title {
            widgets.push(tinted_panel(&format!("player_cards/{slot}/on"), x - 3.0, y - 3.0, w + 6.0, h + 6.0, [1.0, 0.85, 0.3, 0.9]));
        }
        let mut pick = button(
            &format!("player_cards/{slot}"),
            x,
            y,
            w,
            h,
            " ",
            vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(intent(PlayerOp::PickCard(row)))],
        );
        let title = card_title(host.menus, host.loc, row);
        pick.help = (!title.is_empty()).then_some(title).or_else(|| codol_name(&assets::menu_theme_art::CODOL_CARDS, row));
        widgets.push(pick);
        // Over the button, so its focus bar never hides the card.
        widgets.push(image(&format!("player_cards/{slot}/picture"), x, y, w, h, &card_picture(host.menus, row)));
        widgets.push(card_title_label(&format!("player_cards/{slot}/title"), x, y, w, h, 0.32, &card_title(host.menus, host.loc, row)));
    }
    pages("player_cards", view.page, total, CARD_PAGE, &mut widgets);
    widgets.push(button("player_cards/back", 40.0, 446.0, 160.0, 20.0, "BACK - ESC", vec![ScreenCmd::Back]));
    screen(CARDS, widgets)
}

pub(super) fn emblem_picker(host: Host<'_>) -> Screen {
    let view = crate::player_profile::view();
    // Sprite-sheet pictures are left out (`player_profile::looks_like_atlas`).
    let offered = crate::player_profile::emblem_rows(rows(host.menus, ICON_TABLE));
    let total = offered.len();
    let mut widgets = retail_lobby_background("player_emblems");
    widgets.push(retail_title("player_emblems/title", -47.0, 28.0, 300.0, "EMBLEM"));
    let start = view.page * EMBLEM_PAGE;
    let size = 64.0;
    for (slot, row) in (start..total.min(start + EMBLEM_PAGE)).enumerate() {
        let x = ROW_X + (slot % EMBLEM_COLUMNS) as f32 * (size + 14.0);
        let y = 62.0 + (slot / EMBLEM_COLUMNS) as f32 * (size + 6.0);
        let row = offered[row];
        if row == view.profile.icon {
            widgets.push(tinted_panel(&format!("player_emblems/{slot}/on"), x - 3.0, y - 3.0, size + 6.0, size + 6.0, [1.0, 0.85, 0.3, 0.9]));
        }
        widgets.push(tinted_panel(&format!("player_emblems/{slot}/bg"), x, y, size, size, [0.0, 0.0, 0.0, 0.45]));
        let mut pick = button(
            &format!("player_emblems/{slot}"),
            x,
            y,
            size,
            size,
            " ",
            vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(intent(PlayerOp::PickEmblem(row)))],
        );
        pick.help = codol_name(&assets::menu_theme_art::CODOL_EMBLEMS, row).or_else(|| {
            Some(cell(host.menus, ICON_TABLE, row, 0).trim_start_matches("cardicon_").replace('_', " ").to_ascii_uppercase())
        });
        widgets.push(pick);
        widgets.push(image(&format!("player_emblems/{slot}/picture"), x + 4.0, y + 4.0, size - 8.0, size - 8.0, &emblem_picture(host.menus, row)));
    }
    pages("player_emblems", view.page, total, EMBLEM_PAGE, &mut widgets);
    widgets.push(button("player_emblems/back", 40.0, 446.0, 160.0, 20.0, "BACK - ESC", vec![ScreenCmd::Back]));
    screen(EMBLEMS, widgets)
}

/// Every game's prestige badges, a row per game; picking one closes it.
pub(super) fn prestige_picker(host: Host<'_>) -> Screen {
    let view = crate::player_profile::view();
    let mut widgets = retail_lobby_background("player_prestige");
    widgets.push(retail_title("player_prestige/title", -47.0, 28.0, 300.0, "PRESTIGE"));
    let size = 40.0;
    let none_y = 62.0;
    if view.profile.prestige == 0 {
        widgets.push(tinted_panel("player_prestige/none/on", ROW_X - 3.0, none_y - 3.0, 126.0, 26.0, [1.0, 0.85, 0.3, 0.9]));
    }
    widgets.push(control("player_prestige/none", none_y, "NO PRESTIGE", PlayerOp::PickPrestige(0), "Your level's own rank icon."));
    if let Some(none) = widgets.last_mut() {
        none.rect.w = 120.0;
    }
    // CoD Online has one set of badges.
    let styles = if diag::edition::is_cod_online() { 1 } else { PRESTIGE_STYLES.len() };
    for (style, entry) in PRESTIGE_STYLES.iter().enumerate().take(styles) {
        let y = 96.0 + style as f32 * (size + 18.0);
        let caption = if diag::edition::is_cod_online() { "" } else { entry.game };
        let mut game = label(&format!("player_prestige/{style}/game"), ROW_X, y + 12.0, 60.0, 18.0, 0.28, caption);
        game.style.fore_color = [1.0, 1.0, 1.0, 0.75];
        widgets.push(game);
        for level in 1..=entry.levels {
            let stored = style as i32 * 100 + level;
            let x = ROW_X + 64.0 + (level - 1) as f32 * (size + 4.0);
            let id = format!("player_prestige/{style}/{level}");
            if stored == view.profile.prestige {
                widgets.push(tinted_panel(&format!("{id}/on"), x - 3.0, y - 3.0, size + 6.0, size + 6.0, [1.0, 0.85, 0.3, 0.9]));
            }
            widgets.push(tinted_panel(&format!("{id}/bg"), x, y, size, size, [0.0, 0.0, 0.0, 0.45]));
            let mut pick = button(&id, x, y, size, size, " ", vec![ScreenCmd::PlaySound("mouse_click".into()), ScreenCmd::Emit(intent(PlayerOp::PickPrestige(stored)))]);
            pick.help = Some(format!("{caption} prestige {level}").trim_start().to_owned());
            widgets.push(pick);
            // MW2's own badges by the same level the rank table draws.
            widgets.push(image(&format!("{id}/picture"), x + 2.0, y + 2.0, size - 4.0, size - 4.0, &rank_icon(host.menus, 69, stored)));
        }
    }
    let note_text = if diag::edition::is_cod_online() {
        "Shown on the scoreboard and over your head."
    } else {
        "Shown on the scoreboard and over your head; MW2's kill cards show the MW2 badge of the same number."
    };
    let mut note = label("player_prestige/note", ROW_X, 400.0, 600.0, 18.0, 0.22, note_text);
    note.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    widgets.push(note);
    widgets.push(button("player_prestige/back", 40.0, 446.0, 160.0, 20.0, "BACK - ESC", vec![ScreenCmd::Back]));
    screen(PRESTIGES, widgets)
}

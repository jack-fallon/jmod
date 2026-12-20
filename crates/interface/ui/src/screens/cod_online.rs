//! The CoD Online edition's main menu, after CoD Online's play-mode screen:
//! its logo at the top left, the lobby's list of text buttons under it, and
//! the three play-mode cards (Multiplayer, Spec Ops, Zombies) with their
//! own art, over its smoky blue backdrop (`menu_theme`'s CoD Online look).
//! Its menus are Scaleform movies; this draws their pictures, read from the
//! install, in jmod's own widgets.
//!
//! Multiplayer creates a local match on CoD Online's maps. Spec Ops and
//! Zombies list their maps to explore in Sandbox (Spec Ops: the multiplayer
//! maps its missions are played on): neither mode is played yet.
//!
//! The menu reads in English or in Chinese, CoD Online's own language (the
//! button at the top right, `GameSettings::codol_chinese`); in Chinese every
//! menu draws in CoD Online's Hei font (`assets::codol_font`).

use super::*;
use assets::menu_theme_art::{
    CODOL_CARD_MP, CODOL_CARD_SPEC_OPS, CODOL_CARD_ZOMBIES, CODOL_LOGO, material,
};

/// The Spec Ops and Zombies map lists: (screen, title).
pub(super) const MODE_PICKERS: [(&str, &str); 2] =
    [("codol_spec_ops", "SPEC OPS"), ("codol_zombies", "ZOMBIES")];

/// The multiplayer maps CoD Online's Spec Ops missions are played on: its
/// `coop_` zones hold no world, only the mission's additions to one of
/// these.
const SPEC_OPS_MAPS: [&str; 4] = [
    "codol:mp_crash_tropical",
    "codol:mp_estate_tropical",
    "codol:mp_fav_tropical",
    "codol:mp_killhouse_sh",
];

/// The maps a mode picker lists, of the menu's maps.
pub(super) fn mode_picker_maps(screen: &str, maps: &[String]) -> Vec<String> {
    maps.iter()
        .filter(|map| match screen {
            "codol_spec_ops" => SPEC_OPS_MAPS.contains(&map.as_str()),
            _ => map.starts_with("codol:zm_"),
        })
        .cloned()
        .collect()
}

/// CoD Online's teal, from its selected navigation tab.
const TEAL: [f32; 4] = [0.23, 0.45, 0.49, 1.0];

/// The menu's text in English and in Chinese. The Chinese follows CoD
/// Online's own menu where it names the same thing (多人竞技, 武器改装,
/// 人物, 我的游戏生涯, 游戏设定).
const TEXT: [(&str, &str, &str); 13] = [
    ("class", "CLASS", "武器改装"),
    ("character", "CHARACTER", "人物"),
    ("career", "MY CAREER", "我的游戏生涯"),
    ("options", "OPTIONS", "游戏设定"),
    ("quit", "QUIT GAME", "退出游戏"),
    ("play", "PLAY", "开始游戏"),
    ("multiplayer", "MULTIPLAYER", "多人竞技"),
    ("spec_ops", "SPEC OPS", "特别行动"),
    ("zombies", "ZOMBIES", "僵尸模式"),
    (
        "multiplayer_note",
        "Create a local match on CoD Online's maps",
        "在使命召唤Online的地图上创建本地对战",
    ),
    (
        "spec_ops_note",
        "Explore the Spec Ops mission maps in Sandbox",
        "在沙盒模式中探索特别行动的任务地图",
    ),
    (
        "zombies_note",
        "Explore the Zombies maps in Sandbox",
        "在沙盒模式中探索僵尸模式地图",
    ),
    (
        "no_maps",
        "No CoD Online maps found",
        "未找到使命召唤Online的地图",
    ),
];

/// Whether the menu reads in Chinese.
fn chinese(host: &Host<'_>) -> bool {
    host.settings.is_some_and(|settings| settings.codol_chinese)
}

/// The menu's text for `key` in the chosen language.
fn text(chinese: bool, key: &str) -> &'static str {
    TEXT.iter()
        .find(|(k, _, _)| *k == key)
        .map_or("", |(_, english, zh)| if chinese { zh } else { english })
}

/// A mode picker's title in the chosen language.
pub(super) fn picker_title(host: &Host<'_>, screen: &str) -> &'static str {
    let chinese = chinese(host);
    match screen {
        "codol_spec_ops" => text(chinese, "spec_ops"),
        _ => text(chinese, "zombies"),
    }
}

fn open(name: &str) -> Vec<ScreenCmd> {
    vec![
        ScreenCmd::PlaySound("mouse_click".into()),
        ScreenCmd::Open(name.into()),
    ]
}

pub(super) fn main_menu(host: Host<'_>) -> Screen {
    let zh = chinese(&host);
    let mut widgets = retail_lobby_background("main");
    widgets.push(image(
        "main/logo",
        -92.0,
        12.0,
        176.0,
        80.0,
        &material("codol", CODOL_LOGO),
    ));

    // The lobby's menu list: a dark strip with a teal edge, as in CoD
    // Online's lobby panel.
    let rows: [(&str, &str, Vec<ScreenCmd>); 5] = [
        ("classes", text(zh, "class"), open("class_setup")),
        (
            "appearance",
            text(zh, "character"),
            open(crate::appearance::SCREEN),
        ),
        (
            "player",
            text(zh, "career"),
            open(crate::player_profile::SCREEN),
        ),
        ("options", text(zh, "options"), open("options")),
        ("quit", text(zh, "quit"), open("quit_confirm")),
    ];
    let row_h = 24.0;
    let top = 118.0;
    widgets.push(tinted_panel(
        "main/menu_strip",
        -107.0,
        top - 8.0,
        212.0,
        row_h * rows.len() as f32 + 16.0,
        [0.0, 0.0, 0.0, 0.45],
    ));
    widgets.push(tinted_panel(
        "main/menu_edge",
        -107.0,
        top - 8.0,
        3.0,
        row_h * rows.len() as f32 + 16.0,
        TEAL,
    ));
    for (index, (key, caption, actions)) in rows.into_iter().enumerate() {
        let mut row = button(
            &format!("main/{key}"),
            -96.0,
            top + row_h * index as f32,
            190.0,
            row_h - 2.0,
            caption,
            actions,
        );
        row.style.font_enum = 3;
        row.style.text_scale = 0.36;
        row.style.text_align_mode = 8;
        row.style.text_align_x = 10.0;
        row.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
        row.focus_order = Some(3 + index as u32);
        widgets.push(row);
    }

    let mut title = label(
        "main/title",
        185.0,
        34.0,
        490.0,
        30.0,
        0.45,
        text(zh, "play"),
    );
    title.style.font_enum = 9;
    widgets.push(title);

    // The language: the button names the other one, in letters the menu's
    // font of the moment can draw (the retail font has no Chinese).
    let mut language = button(
        "main/language",
        595.0,
        36.0,
        80.0,
        20.0,
        if zh { "ENGLISH" } else { "CHINESE" },
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::SetSetting {
                key: crate::SettingKey::CodolChinese,
                value: crate::SettingValue::Bool(!zh),
            }),
        ],
    );
    language.style.font_enum = 3;
    language.style.text_scale = 0.3;
    language.style.text_align_mode = 5;
    language.style.selection_outline = true;
    language.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    language.focus_order = Some(8);
    language.help = Some(
        if zh {
            "Show the menu in English."
        } else {
            "Show the menu in Chinese, CoD Online's own language."
        }
        .into(),
    );
    widgets.push(language);
    widgets.push(tinted_panel(
        "main/title_rule",
        185.0,
        64.0,
        490.0,
        2.0,
        TEAL,
    ));

    let create = super::selected_game_map(host.maps, host.game_setup).map(|map| {
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::CreateLobby {
                map: map.to_owned(),
                public: false,
            }),
            ScreenCmd::Open("game_lobby".into()),
        ]
    });
    let cards = [
        (
            "multiplayer",
            text(zh, "multiplayer"),
            CODOL_CARD_MP,
            text(zh, "multiplayer_note"),
            create,
        ),
        (
            "spec_ops",
            text(zh, "spec_ops"),
            CODOL_CARD_SPEC_OPS,
            text(zh, "spec_ops_note"),
            Some(open(MODE_PICKERS[0].0)),
        ),
        (
            "zombies",
            text(zh, "zombies"),
            CODOL_CARD_ZOMBIES,
            text(zh, "zombies_note"),
            Some(open(MODE_PICKERS[1].0)),
        ),
    ];
    let (card_w, card_h, card_y) = (150.0, 295.0, 76.0);
    for (index, (key, caption, art, description, actions)) in cards.into_iter().enumerate() {
        let x = 185.0 + index as f32 * 170.0;
        widgets.push(image(
            &format!("main/{key}_art"),
            x,
            card_y,
            card_w,
            card_h,
            &material("codol", art),
        ));
        widgets.push(tinted_panel(
            &format!("main/{key}_label_shade"),
            x,
            card_y + card_h - 34.0,
            card_w,
            34.0,
            [0.0, 0.0, 0.0, 0.55],
        ));
        let available = actions.is_some();
        let mut card = button(
            &format!("main/{key}"),
            x,
            card_y,
            card_w,
            card_h,
            caption,
            actions.unwrap_or_default(),
        );
        card.style.font_enum = 3;
        card.style.text_scale = 0.4;
        card.style.text_align_mode = 13;
        card.style.text_align_y = -9.0;
        card.style.selection_outline = true;
        card.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
        if available {
            card.focus_order = Some(index as u32);
        } else {
            card.focusable = false;
            card.style.fore_color = [0.42, 0.44, 0.46, 1.0];
        }
        widgets.push(card);
        let mut note = label(
            &format!("main/{key}_description"),
            x,
            card_y + card_h + 6.0,
            card_w,
            36.0,
            0.2,
            if available {
                description
            } else {
                text(zh, "no_maps")
            },
        );
        note.style.font_enum = 3;
        note.style.text_scale = 0.26;
        note.style.text_align_mode = 5;
        note.style.text_wrap = true;
        note.style.fore_color = [0.75, 0.82, 0.85, 1.0];
        widgets.push(note);
    }

    Screen {
        id: "main".into(),
        layer: UiLayer::Shell,
        modality: Modality::Opaque,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: open("quit_confirm"),
    }
}

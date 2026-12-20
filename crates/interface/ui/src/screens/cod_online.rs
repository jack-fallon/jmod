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

fn open(name: &str) -> Vec<ScreenCmd> {
    vec![
        ScreenCmd::PlaySound("mouse_click".into()),
        ScreenCmd::Open(name.into()),
    ]
}

pub(super) fn main_menu(host: Host<'_>) -> Screen {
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
        ("classes", "CLASS", open("class_setup")),
        ("appearance", "CHARACTER", open(crate::appearance::SCREEN)),
        ("player", "MY CAREER", open(crate::player_profile::SCREEN)),
        ("options", "OPTIONS", open("options")),
        ("quit", "QUIT GAME", open("quit_confirm")),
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

    let mut title = label("main/title", 185.0, 34.0, 490.0, 30.0, 0.45, "PLAY");
    title.style.font_enum = 9;
    widgets.push(title);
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
            "MULTIPLAYER",
            CODOL_CARD_MP,
            "Create a local match on CoD Online's maps",
            create,
        ),
        (
            "spec_ops",
            "SPEC OPS",
            CODOL_CARD_SPEC_OPS,
            "Explore the Spec Ops mission maps in Sandbox",
            Some(open(MODE_PICKERS[0].0)),
        ),
        (
            "zombies",
            "ZOMBIES",
            CODOL_CARD_ZOMBIES,
            "Explore the Zombies maps in Sandbox",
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
                "No CoD Online maps found"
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

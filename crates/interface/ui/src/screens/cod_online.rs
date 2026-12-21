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
const TEXT: [(&str, &str, &str); 39] = [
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
    ("task_force", "TASK FORCE", "特遣部队"),
    ("shadow_company", "SHADOW COMPANY", "影子部队"),
    ("ffa", "FFA / SANDBOX", "个人战 / 沙盒"),
    ("default", "DEFAULT", "默认"),
    ("team_soldier", "THE MAP'S TEAM SOLDIER", "地图默认人物"),
    ("reset", "RESET TO TEAM SOLDIER", "恢复默认人物"),
    (
        "reading",
        "READING COD ONLINE'S WARDROBE...",
        "正在读取人物服装...",
    ),
    (
        "next_map",
        "Changes show from the next map",
        "更改将在下一张地图生效",
    ),
    ("turn", "RIGHT-DRAG OR Q / E TO TURN", "按住右键拖动或按 Q / E 旋转"),
    ("favourite", "FAVOURITE", "收藏"),
    ("favourites", "FAVOURITES", "收藏的外观"),
    ("no_favourites", "None yet: pick a look, then FAVOURITE", "暂无：选好外观后点击收藏"),
    ("yes", "YES", "是"),
    ("no", "NO", "否"),
    ("without", "NO ", "无"),
    ("spin_on", "SPIN: ON", "自动旋转：开"),
    ("spin_off", "SPIN: OFF", "自动旋转：关"),
    ("hea", "HEAD", "头部"),
    ("heg", "HEADGEAR", "头饰"),
    ("eye", "EYEWEAR", "眼镜"),
    ("fja", "JACKET", "上衣"),
    ("ves", "VEST", "防弹衣"),
    ("bar", "RIG", "挂具"),
    ("han", "GLOVES", "手套"),
    ("fpa", "TROUSERS", "裤子"),
    ("boo", "BOOTS", "靴子"),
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

/// The Character screen: CoD Online's own wardrobe, a look per side (Task
/// Force on Allies, Shadow Company on Axis, and one for free-for-all and
/// Sandbox), each slot stepped through the items its side may wear
/// (`assets::codol_characters`). A slot left on DEFAULT wears what the
/// side's soldier wears on the map.
/// A look's chosen items in a few words (`GHOST · NO HEADGEAR`), short
/// enough for one row.
fn look_summary(zh: bool, key: &str) -> String {
    use assets::codol_characters::{LOOK_SLOTS, Look, NONE, item_caption};
    let Some(look) = Look::parse(key) else {
        return key.to_owned();
    };
    let words: Vec<String> = LOOK_SLOTS
        .iter()
        .filter_map(|(slot, _)| {
            let item = look.item(slot)?;
            Some(if item.ends_with(&format!("_{NONE}")) {
                format!("{}{}", text(zh, "without"), text(zh, slot))
            } else {
                item_caption(item)
            })
        })
        .collect();
    let summary = words.join(" · ");
    if summary.chars().count() > 30 {
        summary.chars().take(29).collect::<String>() + "…"
    } else {
        summary
    }
}

pub(super) fn look_menu(host: Host<'_>) -> Screen {
    use assets::codol_characters::{LOOK_SLOTS, Look, NONE, OPTIONAL, item_caption, menu_items};
    let zh = chinese(&host);
    let fallback_scratch;
    let scratch = match host.classes {
        Some(scratch) => scratch,
        None => {
            fallback_scratch = ClassSetupScratch::default();
            &fallback_scratch
        }
    };
    let side_index = scratch
        .appearance
        .as_ref()
        .and_then(|edit| edit.side)
        .unwrap_or(0)
        .min(2);
    let side = if side_index == 1 { "sc" } else { "tf" };
    let current = scratch.look[side_index].as_str();
    let look = Look::parse(current).filter(|look| look.side == side);

    let mut widgets = retail_lobby_background("appearance");
    widgets.push(retail_title(
        "appearance/title",
        -47.0,
        28.0,
        240.0,
        text(zh, "character"),
    ));
    const X: f32 = -107.0;
    for (index, key) in ["task_force", "shadow_company", "ffa"]
        .into_iter()
        .enumerate()
    {
        let x = X + index as f32 * 172.0;
        if index == side_index {
            widgets.push(tinted_panel(
                &format!("appearance/side/{index}/on"),
                x,
                56.0,
                168.0,
                24.0,
                [TEAL[0], TEAL[1], TEAL[2], 0.6],
            ));
        }
        let mut tab = button(
            &format!("appearance/side/{index}"),
            x,
            58.0,
            168.0,
            20.0,
            text(zh, key),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacAppearanceSide(index as u8)),
            ],
        );
        tab.style.font_enum = 3;
        tab.style.text_scale = 0.32;
        tab.style.text_align_x = 8.0;
        tab.style.background = "menu_button_selection_bar".into();
        widgets.push(tab);
    }
    widgets.push(tinted_panel(
        "appearance/list_bg",
        X,
        90.0,
        520.0,
        310.0,
        [0.0, 0.0, 0.0, 0.45],
    ));
    if !assets::codol_characters::menu_wardrobe_ready() {
        widgets.push(label(
            "appearance/reading",
            X + 12.0,
            100.0,
            480.0,
            20.0,
            0.28,
            text(zh, "reading"),
        ));
    } else {
        let base = look.clone().unwrap_or_else(|| Look {
            side: side.to_owned(),
            items: Vec::new(),
        });
        for (row, (slot, _)) in LOOK_SLOTS.iter().enumerate() {
            let y = 98.0 + row as f32 * 26.0;
            // DEFAULT, NONE for a slot that may be empty, then the items.
            let mut choices: Vec<Option<String>> = vec![None];
            if OPTIONAL.contains(slot) {
                choices.push(Some(format!("{slot}_{NONE}")));
            }
            choices.extend(
                menu_items(slot, side)
                    .unwrap_or_default()
                    .into_iter()
                    .map(Some),
            );
            let at = choices
                .iter()
                .position(|choice| choice.as_deref() == base.item(slot))
                .unwrap_or(0);
            let step = |delta: isize| {
                let len = choices.len() as isize;
                let next = &choices[(at as isize + delta).rem_euclid(len) as usize];
                let picked = base.with(slot, next.as_deref());
                let key = if picked.items.is_empty() {
                    String::new()
                } else {
                    picked.key()
                };
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CacAppearancePick(key)),
                ]
            };
            let mut name = label(
                &format!("appearance/slot/{slot}"),
                X + 12.0,
                y + 2.0,
                130.0,
                20.0,
                0.28,
                text(zh, slot),
            );
            name.style.fore_color = [1.0, 1.0, 1.0, 0.6];
            widgets.push(name);
            widgets.push(button(
                &format!("appearance/slot/{slot}/prev"),
                X + 150.0,
                y,
                28.0,
                22.0,
                "<",
                step(-1),
            ));
            let caption = match &choices[at] {
                None => text(zh, "default").to_owned(),
                Some(item) => item_caption(item),
            };
            let mut value = button(
                &format!("appearance/slot/{slot}/value"),
                X + 182.0,
                y,
                240.0,
                22.0,
                &format!("{caption}  ({}/{})", at + 1, choices.len()),
                step(1),
            );
            value.style.font_enum = 3;
            value.style.text_scale = 0.28;
            value.style.text_align_x = 8.0;
            value.style.background = "popup_button_selection_bar_short".into();
            widgets.push(value);
            widgets.push(button(
                &format!("appearance/slot/{slot}/next"),
                X + 426.0,
                y,
                28.0,
                22.0,
                ">",
                step(1),
            ));
        }
        let mut reset = button(
            "appearance/reset",
            X + 12.0,
            98.0 + LOOK_SLOTS.len() as f32 * 26.0 + 8.0,
            260.0,
            20.0,
            text(zh, "reset"),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacAppearancePick(String::new())),
            ],
        );
        reset.style.font_enum = 3;
        reset.style.text_scale = 0.28;
        reset.style.text_align_x = 8.0;
        widgets.push(reset);

        // Favourites: keep the look worn here, and step through those kept
        // for this side (FFA's are Task Force's).
        let favourites: Vec<String> = assets::outfit_catalog::favourites()
            .into_iter()
            .filter(|key| Look::parse(key).is_some_and(|kept| kept.side == side))
            .collect();
        let y = 98.0 + LOOK_SLOTS.len() as f32 * 26.0 + 8.0;
        let state = if look.is_none() {
            "-"
        } else if favourites.iter().any(|kept| kept == current) {
            text(zh, "yes")
        } else {
            text(zh, "no")
        };
        let mut keep = button(
            "appearance/favourite",
            X + 290.0,
            y,
            220.0,
            20.0,
            &format!("{}: {state}", text(zh, "favourite")),
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::CacAppearanceFavourite),
            ],
        );
        keep.style.font_enum = 3;
        keep.style.text_scale = 0.28;
        keep.style.text_align_x = 8.0;
        keep.help = Some("Keep this look in FAVOURITES, or let it go.".into());
        widgets.push(keep);
        let y = y + 26.0;
        let mut name = label(
            "appearance/favourites/name",
            X + 12.0,
            y + 2.0,
            130.0,
            20.0,
            0.28,
            text(zh, "favourites"),
        );
        name.style.fore_color = [1.0, 1.0, 1.0, 0.6];
        widgets.push(name);
        if favourites.is_empty() {
            let mut none = label(
                "appearance/favourites/none",
                X + 190.0,
                y + 2.0,
                320.0,
                20.0,
                0.24,
                text(zh, "no_favourites"),
            );
            none.style.fore_color = [1.0, 1.0, 1.0, 0.45];
            widgets.push(none);
        } else {
            let at = favourites.iter().position(|kept| kept == current);
            let pick = |delta: isize| {
                let len = favourites.len() as isize;
                let next = match at {
                    Some(at) => (at as isize + delta).rem_euclid(len),
                    None if delta < 0 => len - 1,
                    None => 0,
                };
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CacAppearancePick(
                        favourites[next as usize].clone(),
                    )),
                ]
            };
            widgets.push(button(
                "appearance/favourites/prev",
                X + 150.0,
                y,
                28.0,
                22.0,
                "<",
                pick(-1),
            ));
            let caption = match at {
                Some(at) => format!(
                    "{}  ({}/{})",
                    look_summary(zh, &favourites[at]),
                    at + 1,
                    favourites.len()
                ),
                None => format!("-  ({})", favourites.len()),
            };
            let mut value = button(
                "appearance/favourites/value",
                X + 182.0,
                y,
                240.0,
                22.0,
                &caption,
                pick(1),
            );
            value.style.font_enum = 3;
            value.style.text_scale = 0.24;
            value.style.text_align_x = 8.0;
            value.style.background = "popup_button_selection_bar_short".into();
            widgets.push(value);
            widgets.push(button(
                "appearance/favourites/next",
                X + 426.0,
                y,
                28.0,
                22.0,
                ">",
                pick(1),
            ));
        }
    }
    // The look, turning, right of the list.
    widgets.push(tinted_panel(
        "appearance/preview_bg",
        420.0,
        56.0,
        327.0,
        382.0,
        [0.0, 0.0, 0.0, 0.4],
    ));
    widgets.push(image(
        "appearance/preview",
        448.0,
        60.0,
        crate::look_preview::WIDTH as f32 * 0.9,
        crate::look_preview::HEIGHT as f32 * 0.9,
        crate::look_preview::LOOK_PREVIEW_STEM,
    ));
    let mut hint = label(
        "appearance/preview_hint",
        430.0,
        418.0,
        200.0,
        16.0,
        0.22,
        text(zh, "turn"),
    );
    hint.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    widgets.push(hint);
    widgets.push(look_control(
        "appearance/spin",
        640.0,
        414.0,
        100.0,
        text(
            zh,
            if scratch.look_still {
                "spin_off"
            } else {
                "spin_on"
            },
        ),
        UiIntent::CacAppearanceSpin,
    ));
    let mut note = label(
        "appearance/note",
        X + 12.0,
        406.0,
        480.0,
        16.0,
        0.22,
        &if look.is_none() {
            format!("{} · {}", text(zh, "team_soldier"), text(zh, "next_map"))
        } else {
            text(zh, "next_map").to_owned()
        },
    );
    note.style.fore_color = [1.0, 1.0, 1.0, 0.55];
    widgets.push(note);
    widgets.push(button(
        "appearance/back",
        40.0,
        446.0,
        160.0,
        20.0,
        "BACK - ESC",
        vec![ScreenCmd::Back],
    ));
    for widget in &mut widgets {
        widget.style.canvas = crate::model::Canvas::Wide;
    }
    Screen {
        id: crate::appearance::SCREEN.into(),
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

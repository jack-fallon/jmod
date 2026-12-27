//! The CoD Online edition's main menu, after CoD Online's play-mode screen:
//! its logo at the top left, the lobby's list of text buttons under it, and
//! the three play-mode cards (Multiplayer, Spec Ops, Zombies) with their
//! own art, over its smoky blue backdrop (`menu_theme`'s CoD Online look).
//! Its menus are Scaleform movies; this draws their pictures, read from the
//! install, in jmod's own widgets.
//!
//! Multiplayer creates a local match on CoD Online's maps. Zombies lists its
//! maps and starts a match of `sim::zombies` on the one picked. Spec Ops is
//! not played yet: it lists the multiplayer maps its missions are played on
//! to explore in Sandbox.
//!
//! The menu reads in English or in Chinese, CoD Online's own language (the
//! button at the top right and in the pause menu, `GameSettings::codol_chinese`); in Chinese every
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
const TEXT: [(&str, &str, &str); 44] = [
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
        "Survive round after round of zombies",
        "在一波又一波的僵尸中生存",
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
        "in_match",
        "In a match, changes show within a few seconds",
        "对战中更改后几秒内生效",
    ),
    ("turn", "RIGHT-DRAG OR Q / E TO TURN", "按住右键拖动或按 Q / E 旋转"),
    ("favourite", "FAVORITE", "收藏"),
    ("favourites", "FAVORITES", "收藏的外观"),
    ("no_favourites", "None yet: pick a look, then FAVORITE", "暂无：选好外观后点击收藏"),
    ("yes", "YES", "是"),
    ("no", "NO", "否"),
    ("without", "NO ", "无"),
    ("spin_on", "SPIN: ON", "自动旋转：开"),
    ("spin_off", "SPIN: OFF", "自动旋转：关"),
    ("preset", "PRESET", "预设人物"),
    ("custom", "CUSTOM", "自定义"),
    ("gen", "SOLDIER", "性别"),
    ("man", "MAN", "男"),
    ("woman", "WOMAN", "女"),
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

/// Makes `widget` the language switch. It names the other language in that
/// language's own letters, so whoever needs it can read it.
fn switches_language(widget: &mut Widget, zh: bool) {
    widget.style.text_key = if zh {
        "ENGLISH"
    } else if crate::font_choice::chinese_label_font().is_some() {
        assets::codol_font::CHINESE_LABEL
    } else {
        // The font is still being read, or could not be.
        "CHINESE"
    }
    .into();
    widget.help = Some(
        if zh {
            "Show the menus in English."
        } else {
            "Show the menus in Chinese, CoD Online's own language."
        }
        .into(),
    );
    widget.on_activate = vec![
        ScreenCmd::PlaySound("mouse_click".into()),
        ScreenCmd::Emit(UiIntent::SetSetting {
            key: crate::SettingKey::CodolChinese,
            value: crate::SettingValue::Bool(!zh),
        }),
    ];
}

/// Adds the language switch under the pause menu's rows.
fn add_pause_language(screen: &mut Screen, zh: bool) {
    let rows = screen.widgets.iter().filter(|widget| widget.rect.x == -64.0);
    let Some(last) = rows.max_by(|a, b| a.rect.y.total_cmp(&b.rect.y)) else {
        return;
    };
    let mut row = retail_button(
        "ingame_options/language",
        last.rect.x,
        last.rect.y + 32.0,
        "",
        Vec::new(),
    );
    switches_language(&mut row, zh);
    screen.widgets.push(row);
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

    let mut language = button("main/language", 595.0, 36.0, 80.0, 20.0, "", Vec::new());
    language.style.font_enum = 3;
    language.style.text_scale = 0.3;
    language.style.text_align_mode = 5;
    language.style.selection_outline = true;
    language.on_focus = vec![ScreenCmd::PlaySound("mouse_over".into())];
    language.focus_order = Some(8);
    switches_language(&mut language, zh);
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
    let woman = look.is_woman().then(|| text(zh, "woman").to_owned());
    let words: Vec<String> = woman
        .into_iter()
        .chain(LOOK_SLOTS.iter().filter_map(|(slot, _)| {
            let item = look.item(slot)?;
            Some(if item.ends_with(&format!("_{NONE}")) {
                format!("{}{}", text(zh, "without"), text(zh, slot))
            } else {
                item_caption(item)
            })
        }))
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
    const PRESET_Y: f32 = 96.0;
    const ROW_H: f32 = 24.0;
    const ROWS_Y: f32 = PRESET_Y + ROW_H;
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
        332.0,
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
        // Whole characters to start from, men and women.
        let presets = assets::codol_presets::presets(side);
        if !presets.is_empty() {
            let at = presets.iter().position(|(_, _, key)| key == current);
            let pick = |delta: isize| {
                let len = presets.len() as isize;
                let next = match at {
                    Some(at) => (at as isize + delta).rem_euclid(len),
                    None if delta < 0 => len - 1,
                    None => 0,
                };
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CacAppearancePick(presets[next as usize].2.clone())),
                ]
            };
            let mut name = label(
                "appearance/presets/name",
                X + 12.0,
                PRESET_Y + 2.0,
                130.0,
                20.0,
                0.28,
                text(zh, "preset"),
            );
            name.style.fore_color = [1.0, 1.0, 1.0, 0.6];
            widgets.push(name);
            widgets.push(button(
                "appearance/presets/prev",
                X + 150.0,
                PRESET_Y,
                28.0,
                22.0,
                "<",
                pick(-1),
            ));
            let caption = match at {
                Some(at) => {
                    let (english, chinese, _) = &presets[at];
                    format!("{}  ({}/{})", if zh { chinese } else { english }, at + 1, presets.len())
                }
                None if look.is_none() => format!("{}  ({})", text(zh, "default"), presets.len()),
                None => format!("{}  ({})", text(zh, "custom"), presets.len()),
            };
            let mut value = button(
                "appearance/presets/value",
                X + 182.0,
                PRESET_Y,
                240.0,
                22.0,
                &caption,
                pick(1),
            );
            value.style.font_enum = 3;
            value.style.text_scale = 0.28;
            value.style.text_align_x = 8.0;
            value.style.background = "popup_button_selection_bar_short".into();
            widgets.push(value);
            widgets.push(button(
                "appearance/presets/next",
                X + 426.0,
                PRESET_Y,
                28.0,
                22.0,
                ">",
                pick(1),
            ));
        }
        // Who wears it: a man or a woman, who have their own items.
        let mut name = label(
            "appearance/slot/gen",
            X + 12.0,
            ROWS_Y + 2.0,
            130.0,
            20.0,
            0.28,
            text(zh, "gen"),
        );
        name.style.fore_color = [1.0, 1.0, 1.0, 0.6];
        widgets.push(name);
        for (index, (key, woman)) in [("man", false), ("woman", true)].into_iter().enumerate() {
            let x = X + 150.0 + index as f32 * 154.0;
            if base.is_woman() == woman {
                widgets.push(tinted_panel(
                    &format!("appearance/slot/gen/{key}/on"),
                    x,
                    ROWS_Y,
                    150.0,
                    20.0,
                    [TEAL[0], TEAL[1], TEAL[2], 0.6],
                ));
            }
            let picked = base.worn_by(woman, |look, slot, item| {
                menu_items(slot, look).is_some_and(|items| items.iter().any(|kept| kept == item))
            });
            let mut choice = button(
                &format!("appearance/slot/gen/{key}"),
                x,
                ROWS_Y,
                150.0,
                20.0,
                text(zh, key),
                vec![
                    ScreenCmd::PlaySound("mouse_click".into()),
                    ScreenCmd::Emit(UiIntent::CacAppearancePick(if picked.items.is_empty() {
                        String::new()
                    } else {
                        picked.key()
                    })),
                ],
            );
            choice.style.font_enum = 3;
            choice.style.text_scale = 0.28;
            choice.style.text_align_x = 8.0;
            choice.style.background = "popup_button_selection_bar_short".into();
            widgets.push(choice);
        }
        for (row, (slot, _)) in LOOK_SLOTS.iter().enumerate() {
            let y = ROWS_Y + (row + 1) as f32 * ROW_H;
            // DEFAULT, NONE for a slot that may be empty, then the items.
            let mut choices: Vec<Option<String>> = vec![None];
            if OPTIONAL.contains(slot) {
                choices.push(Some(format!("{slot}_{NONE}")));
            }
            choices.extend(
                menu_items(slot, &base)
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
            ROWS_Y + (LOOK_SLOTS.len() + 1) as f32 * ROW_H + 6.0,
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
        let y = ROWS_Y + (LOOK_SLOTS.len() + 1) as f32 * ROW_H + 6.0;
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
        keep.help = Some("Keep this look in FAVORITES, or let it go.".into());
        widgets.push(keep);
        let y = y + ROW_H;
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
        426.0,
        480.0,
        16.0,
        0.22,
        &if look.is_none() {
            format!("{} · {}", text(zh, "team_soldier"), text(zh, "in_match"))
        } else {
            text(zh, "in_match").to_owned()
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

/// The map picker's tabs in this edition: CoD Online's multiplayer maps,
/// its Zombies maps, then the player's own Sandbox maps, those with maps.
pub(super) fn map_tabs(counts: &[usize]) -> Vec<usize> {
    [
        SandboxCategory::CodOnline,
        SandboxCategory::Zombies,
        SandboxCategory::Campaign,
        SandboxCategory::Sandbox,
    ]
    .into_iter()
    .filter_map(|wanted| MAP_TABS.iter().position(|(tab, _, _)| *tab == wanted))
    .filter(|&index| counts[index] > 0)
    .collect()
}

/// The shared menus' text in Chinese, by their English (any case) or their
/// localize key. A caption `NAME: VALUE` is looked up in two parts.
const SHARED_TEXT: [(&str, &str); 104] = [
    ("EXPLORE IN SANDBOX", "在沙盒中探索"),
    ("MAKE PUBLIC (MASTER NOT CONFIGURED)", "公开房间（未设置主服务器）"),
    ("Shown on kill cards, the scoreboard and over your head.", "显示在击杀名片、计分板和头顶。"),
    ("Start the match with these players.", "与当前玩家开始比赛。"),
    ("The host is in a match: load into it.", "房主正在比赛中：加入比赛。"),
    ("Create your own custom classes.", "创建自定义职业。"),
    ("Game mode, bots, teams and limits.", "游戏模式、电脑玩家、阵营和上限。"),
    ("Pick the map to play.", "选择要玩的地图。"),
    ("Pick what you wear on each side.", "选择各阵营的服装。"),
    ("Vote to skip the current map.", "投票跳过当前地图。"),
    ("Leave this lobby.", "离开此房间。"),
    ("@MENU_START_GAME_CAPS", "开始游戏"),
    ("@MENU_GAME_SETUP_CAPS", "游戏设置"),
    ("@MENU_CREATE_A_CLASS_CAPS", "武器改装"),
    ("@MENU_CHOOSE_MAP_CAP", "选择地图"),
    ("@MENU_VOTE_TO_SKIP_CAPS", "投票跳过"),
    ("CHOOSE MAP", "选择地图"),
    ("CHARACTER", "人物"),
    ("BACK", "返回"),
    ("BACK - ESC", "返回 - ESC"),
    ("BACK · ESC", "返回 · ESC"),
    ("PRIVATE LOBBY", "私人房间"),
    ("PUBLIC LOBBY", "公开房间"),
    ("CREATE A CLASS", "武器改装"),
    ("CHOOSE CLASS", "选择职业"),
    ("CHANGE SKIN", "更换外观"),
    ("CHANGE TEAM", "更换阵营"),
    ("MUTE PLAYERS", "屏蔽玩家"),
    ("LEAVE GAME", "离开游戏"),
    ("LEAVE GAME?", "离开游戏？"),
    ("QUIT?", "退出游戏？"),
    ("YES", "是"),
    ("NO", "否"),
    ("ON", "开"),
    ("OFF", "关"),
    ("OPTIONS", "游戏设定"),
    ("VIDEO", "视频"),
    ("AUDIO", "音频"),
    ("KEYBOARD", "键盘"),
    ("MOUSE", "鼠标"),
    ("CONTROLLER", "手柄"),
    ("GAME", "游戏"),
    ("HUD", "界面"),
    ("CROSSHAIR", "准星"),
    ("RESOLUTION", "分辨率"),
    ("FULL SCREEN", "全屏"),
    ("VSYNC", "垂直同步"),
    ("RENDER SCALE", "渲染比例"),
    ("FIELD OF VIEW", "视野"),
    ("GRAPHICS QUALITY", "画面质量"),
    ("GAME MODE", "游戏模式"),
    ("CHOOSE GAME MODE", "选择游戏模式"),
    ("FREE FOR ALL", "个人战"),
    ("FREE-FOR-ALL", "个人战"),
    ("TEAM DEATHMATCH", "团队竞技"),
    ("SEARCH AND DESTROY", "爆破模式"),
    ("DOMINATION", "占领模式"),
    ("DEMOLITION", "拆弹模式"),
    ("SABOTAGE", "破坏模式"),
    ("GUN GAME", "枪械游戏"),
    ("SANDBOX", "沙盒"),
    ("BOTS", "电脑玩家"),
    ("BOT DIFFICULTY", "电脑难度"),
    ("RECRUIT", "新兵"),
    ("REGULAR", "普通"),
    ("HARDENED", "困难"),
    ("VETERAN", "老兵"),
    ("BOT MODELS", "电脑外观"),
    ("MORE BOT OPTIONS", "更多电脑选项"),
    ("BOT OPTIONS", "电脑选项"),
    ("BOT TEAMS", "电脑阵营"),
    ("YOUR TEAM", "你的阵营"),
    ("AUTO", "自动"),
    ("BALANCED", "平衡"),
    ("ALL ENEMIES", "全部为敌"),
    ("ALL FRIENDLY", "全部为友"),
    ("SCORE LIMIT", "分数上限"),
    ("TIME LIMIT", "时间上限"),
    ("DEFAULT", "默认"),
    ("CUSTOM", "自定义"),
    ("UNLIMITED", "无限"),
    ("MULTIPLAYER", "多人竞技"),
    ("ZOMBIES", "僵尸模式"),
    ("NO PICTURE", "无图片"),
    ("PICK A MAP", "选择一张地图"),
    ("< PREV", "< 上一页"),
    ("NEXT >", "下一页 >"),
    ("PLAY", "开始游戏"),
    ("RENAME", "重命名"),
    ("COPY CLASS", "复制职业"),
    ("EDIT CAMO", "更换迷彩"),
    ("KILLSTREAKS", "连杀奖励"),
    ("PASTE CLASS", "粘贴职业"),
    ("RESET TO DEFAULT", "恢复默认"),
    ("PLAYER", "我的游戏生涯"),
    ("NAME", "名称"),
    ("CLAN TAG", "战队标签"),
    ("LEVEL", "等级"),
    ("NONE", "无"),
    ("CALLING CARD", "名片"),
    ("EMBLEM", "徽章"),
    ("RANDOM CARD", "随机名片"),
    ("AS OTHER PLAYERS SEE YOU", "其他玩家看到的你"),
    ("CHANGE NOW (RESPAWN)", "立即更换（重生）"),
];

fn shared_chinese(english: &str) -> Option<String> {
    let find = |part: &str| {
        SHARED_TEXT
            .iter()
            .find(|(en, _)| en.eq_ignore_ascii_case(part))
            .map(|(_, zh)| (*zh).to_owned())
    };
    if let Some(found) = find(english) {
        return Some(found);
    }
    // The picked row in a list.
    if let Some(picked) = english.strip_prefix("> ") {
        return Some(format!("> {}", find(picked)?));
    }
    if let Some(players) = english.strip_suffix(" PLAYERS") {
        return Some(format!("{players} 名玩家"));
    }
    if let Some((group, maps)) = english
        .strip_suffix(" MAPS")
        .and_then(|rest| rest.split_once("  -  "))
    {
        return Some(format!("{}  -  {maps} 张地图", find(group)?));
    }
    let (name, value) = english.split_once(": ")?;
    let value = find(value).unwrap_or_else(|| value.to_owned());
    Some(format!("{}: {value}", find(name)?))
}

/// The left column's text edge, and the column itself.
const COLUMN_TEXT: f32 = 11.0;
const COLUMN_X: f32 = -107.0;
const COLUMN_W: f32 = 280.0;
/// Behind popups: near black, with CoD Online's blue in it.
const PLATE: [f32; 4] = [0.02, 0.05, 0.065, 0.97];

/// Gives a menu jmod's editions share CoD Online's look: the main menu's
/// dark column with a teal edge, captions reading from the left, a teal rule
/// under the title and dark popups. Only looks and places change, so every
/// row still does what it does in jmod.
pub(super) fn dress(screen: &mut Screen, host: &Host<'_>) {
    if screen.id == "main" {
        return;
    }
    let id = screen.id.clone();
    if id == "ingame_options" {
        add_pause_language(screen, chinese(host));
    }
    let column = matches!(
        id.as_str(),
        "game_lobby" | "class_setup" | "options" | "options_multi" | "ingame_options" | "ingame_class"
    );
    let popup = screen
        .widgets
        .iter()
        .find(|widget| {
            widget.id == format!("{id}/plate") || (widget.id == format!("{id}/panel") && !widget.focusable)
        })
        .map(|widget| widget.rect);
    // Pickers keep their middle column; the rest start at the left column.
    let picker = screen
        .widgets
        .iter()
        .any(|widget| widget.id == format!("{id}/title") && widget.rect.x == 40.0);
    let left = if picker { 40.0 } else { COLUMN_X + COLUMN_TEXT };

    // jmod's light fade behind the column and its rule make way for ours.
    screen
        .widgets
        .retain(|widget| !["/left_fade", "/menu_rule"].iter().any(|end| widget.id.ends_with(end)));

    let mut rule = None;
    for widget in &mut screen.widgets {
        // A row that can't be picked has no bar.
        let bar = widget.style.background.ends_with("_selection_bar") && !widget.focusable;
        let align_left = |widget: &mut Widget, inset: f32| {
            widget.style.text_align_mode &= !3;
            widget.style.text_align_x = inset;
        };
        let right_aligned = widget.style.text_align_mode & 3 == 2;
        let name = widget.id.rsplit('/').next().unwrap_or_default().to_owned();
        if name == "plate" && widget.id == format!("{id}/plate") || name == "panel" && popup.is_some() {
            widget.style.fore_color = PLATE;
        } else if name == "title_band" {
            widget.style.fore_color = [TEAL[0], TEAL[1], TEAL[2], 0.6];
        } else if name == "band" {
            // The class pickers' band across the screen.
            widget.style.fore_color = PLATE;
        } else if widget.style.font_enum == 9 && right_aligned && name != "member_count" && !widget.focusable {
            // Titles.
            if let Some(popup) = popup {
                widget.rect.x = popup.x;
                widget.rect.w = popup.w;
                align_left(widget, 12.0);
            } else {
                align_left(widget, 0.0);
                if widget.rect.x < 200.0 {
                    widget.rect.x = left;
                    widget.rect.w = 400.0;
                    rule = Some(widget.rect.y + 24.0);
                }
            }
        } else if matches!(
            widget.style.background.as_str(),
            "menu_button_selection_bar" | "popup_button_selection_bar"
        ) && right_aligned
        {
            // Rows.
            if let Some(popup) = popup {
                widget.rect.x = popup.x + 4.0;
                widget.rect.w = popup.w - 8.0;
                align_left(widget, 12.0);
            } else if id == "options" && widget.rect.x >= 200.0 {
                // The open page's own links, right of the tabs.
                align_left(widget, 0.0);
            } else if widget.rect.x >= 300.0 {
                widget.style.text_align_x = -8.0;
            } else if column {
                widget.rect.x = COLUMN_X;
                widget.rect.w = COLUMN_W;
                align_left(widget, COLUMN_TEXT);
            } else {
                align_left(widget, 8.0);
                if name == "back" {
                    widget.rect.x = left;
                    widget.rect.w = 120.0;
                    align_left(widget, 0.0);
                }
            }
        } else if widget.style.background == "popup_button_selection_bar_short" && widget.rect.x == LIST_X
            || widget.id.contains("/crumb/")
        {
            // The class pickers' rows, under the column's.
            widget.style.text_align_x = COLUMN_TEXT;
        } else if name == "back" && popup.is_none() {
            widget.rect.x = left;
            align_left(widget, 0.0);
        } else if column && matches!(name.as_str(), "page_prev" | "page_count" | "page_next") {
            // A list's page buttons, side by side under its rows.
            widget.rect.x = left
                + match name.as_str() {
                    "page_prev" => 0.0,
                    "page_count" => 74.0,
                    _ => 136.0,
                };
        } else if column && widget.rect.x > -90.0 && widget.rect.x + widget.rect.w <= 215.0 && name != "team" {
            // The column's notes, pictures and captions.
            widget.rect.x = left;
            align_left(widget, if right_aligned { 6.0 } else { widget.style.text_align_x });
            if widget.rect.w >= 148.0 {
                widget.rect.w = COLUMN_W - 2.0 * COLUMN_TEXT;
            }
        }
        if bar {
            widget.style.background.clear();
        }
        // The map count sits on the tabs' line, at the right.
        if picker && name == "page" && widget.rect.y == 84.0 {
            widget.rect = Rect640 { x: 300.0, y: 68.0, w: 300.0, ..widget.rect };
            widget.style.text_align_mode = widget.style.text_align_mode & !3 | 2;
        }
        match widget.id.as_str() {
            "game_mode_select/list/plate" => {
                widget.style.background.clear();
                widget.content = Content::Panel;
                widget.style.fore_color = [0.0, 0.0, 0.0, 0.45];
            }
            "player/preview_heading" => widget.rect.y = 55.0,
            "appearance/reset" => widget.style.text_align_x = 0.0,
            "game_lobby/context_help" => widget.style.text_align_x = 0.0,
            "game_lobby/map_preview" => widget.rect.h = 145.0,
            "game_lobby/mode_strip" | "game_lobby/mode" => widget.rect.y = 369.0,
            "game_lobby/vote_status" => widget.rect.y = 222.0,
            "game_lobby/appearance" => {
                widget.style.text_key = text(false, "character").into();
            }
            _ => {}
        }
        // The picked map's gold plate and name.
        if picker && widget.style.fore_color == [0.95, 0.75, 0.2, 0.9] {
            widget.style.fore_color = [0.4, 0.78, 0.84, 1.0];
        } else if picker && widget.style.fore_color == [1.0, 0.85, 0.4, 1.0] {
            widget.style.fore_color = [0.6, 0.93, 1.0, 1.0];
        }
    }

    // What sits under everything but the backdrop.
    let first = screen
        .widgets
        .iter()
        .position(|widget| {
            !["/background", "/background_shade", "/dim"].iter().any(|end| widget.id.ends_with(end))
                && !["/theme_art_", "/cloud_", "/glow_"].iter().any(|part| widget.id.contains(part))
        })
        .unwrap_or(screen.widgets.len());
    let mut under = Vec::new();
    if column {
        under.push(tinted_panel(&format!("{id}/column"), COLUMN_X, 0.0, COLUMN_W, 480.0, [0.0, 0.0, 0.0, 0.45]));
        under.push(tinted_panel(&format!("{id}/column_edge"), COLUMN_X, 0.0, 3.0, 480.0, TEAL));
    }
    if id == "quit_confirm" {
        under.push(tinted_panel(&format!("{id}/plate"), 150.0, 176.0, 340.0, 98.0, PLATE));
        under.push(tinted_panel(&format!("{id}/edge"), 150.0, 176.0, 3.0, 98.0, TEAL));
    }
    if let Some(y) = rule {
        let width = if column {
            COLUMN_W - 2.0 * COLUMN_TEXT
        } else if picker {
            560.0
        } else {
            832.0
        };
        under.push(tinted_panel(&format!("{id}/title_rule"), left, y, width, 2.0, TEAL));
    }
    if id == "game_lobby" {
        under.push(tinted_panel(&format!("{id}/players_rule"), 432.0, 60.0, 252.0, 2.0, TEAL));
    }
    let wide = screen.widgets.last().map(|widget| widget.style.canvas);
    for widget in &mut under {
        widget.style.canvas = wide.unwrap_or_default();
    }
    screen.widgets.splice(first..first, under);
    if let Some(popup) = popup {
        let mut edge = tinted_panel(&format!("{id}/edge"), popup.x, popup.y, 3.0, popup.h, TEAL);
        edge.rect.horz_align = popup.horz_align;
        edge.rect.vert_align = popup.vert_align;
        screen.widgets.push(edge);
    }

    if chinese(host) {
        for widget in &mut screen.widgets {
            if widget.id.contains("/member/") || widget.id.ends_with("/footer_name") {
                continue;
            }
            if let Some(zh) = shared_chinese(&widget.style.text_key) {
                widget.style.text_key = zh;
            }
            if let Some(zh) = widget.help.as_deref().and_then(shared_chinese) {
                widget.help = Some(zh);
            }
            match &mut widget.content {
                Content::Cycler { label, value, .. } => {
                    for part in [label, value] {
                        if let Some(zh) = shared_chinese(part) {
                            *part = zh;
                        }
                    }
                }
                Content::Slider { label, .. } => {
                    if let Some(zh) = shared_chinese(label) {
                        *label = zh;
                    }
                }
                _ => {}
            }
        }
    }
}

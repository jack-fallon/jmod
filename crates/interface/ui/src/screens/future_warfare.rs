use super::*;

fn page(
    id: &str,
    title: &str,
    subtitle: &str,
    rows: Vec<(&str, String, Vec<ScreenCmd>)>,
) -> Screen {
    let mut widgets = retail_lobby_background(id);
    widgets.extend(header(id, title));
    // Long lists (the mode list) pack their rows tighter to stay on screen.
    let spacing = if rows.len() > 8 { 18.0 } else { 24.0 };
    let shade = (21.0 + spacing * rows.len() as f32).max(180.0);
    widgets.push(tinted_panel(
        &format!("{id}/list_shade"),
        -107.0,
        57.0,
        334.0,
        shade,
        [0.0, 0.0, 0.0, 0.42],
    ));
    let mut subtitle = label(
        &format!("{id}/subtitle"),
        -43.0,
        (57.0 + shade + 29.0).max(266.0),
        260.0,
        46.0,
        0.25,
        subtitle,
    );
    subtitle.style.font_enum = 13;
    subtitle.style.text_wrap = true;
    widgets.push(subtitle);
    for (index, (key, caption, actions)) in rows.into_iter().enumerate() {
        let mut row = retail_button(
            &format!("{id}/{key}"),
            -107.0,
            78.0 + spacing * index as f32,
            &caption,
            actions,
        );
        row.style.text_scale = 0.3;
        row.style.text_align_x = -12.0;
        // Rows without actions are unavailable choices, shown greyed.
        if row.on_activate.is_empty() {
            row.style.fore_color = [0.42, 0.44, 0.46, 1.0];
        }
        row.focus_order = Some(index as u32);
        widgets.push(row);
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
        on_back: vec![if id == "main" {
            ScreenCmd::Open("quit_confirm".into())
        } else {
            ScreenCmd::Back
        }],
    }
}

pub(super) fn header(id: &str, title: &str) -> Vec<Widget> {
    let frame = image(
        &format!("{id}/title_frame"),
        -43.0,
        18.0,
        272.0,
        41.0,
        "nx1_ui/menu_title_frame",
    );
    let mut text = retail_title(&format!("{id}/title"), -39.0, 28.0, 254.0, title);
    text.style.font_enum = 12;
    text.style.text_scale = 0.4;
    vec![frame, text]
}

fn open(name: &str) -> Vec<ScreenCmd> {
    vec![
        ScreenCmd::PlaySound("mouse_click".into()),
        ScreenCmd::Open(name.into()),
    ]
}

pub(super) fn main_menu(menus: Option<&MenuCatalog>) -> Screen {
    let source = menus.and_then(|menus| menus.menus.get("nx1/source/main_selection"));
    let mut widgets = retail_lobby_background("main");
    widgets.push(image(
        "main/logo",
        205.0,
        42.0,
        230.0,
        58.0,
        "nx1_ui/logo_cod2",
    ));
    for (index, (key, caption, art)) in [
        // Special Ops never worked on the Xbox build; its slot opens Sandbox,
        // where the campaign levels are.
        ("sandbox", "SANDBOX", "mw2_game_so"),
        ("campaign", "CAMPAIGN", "mw2_game_sp"),
        ("multiplayer", "MULTIPLAYER", "mw2_game_mp"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = -4.0 + index as f32 * 218.0;
        let mut heading = label(
            &format!("main/{key}_heading"),
            x,
            205.0,
            208.0,
            24.0,
            0.37,
            caption,
        );
        heading.style.font_enum = 13;
        heading.style.text_align_mode = 5;
        let source_caption = match key {
            "sandbox" => "@MENU_SP_SPECIAL_OPS_CAPS",
            "campaign" => "@MENU_SP_CAMPAIGN",
            _ => "@MENU_MULTIPLAYER_CAPS",
        };
        if let Some(item) = source.and_then(|menu| {
            menu.items
                .iter()
                .find(|item| item.text_key == source_caption)
        }) {
            heading.style.font_enum = item.font_enum;
            heading.style.text_scale = item.text_scale;
        }
        widgets.push(heading);
        widgets.push(image(
            &format!("main/{key}_art"),
            x,
            228.0,
            208.0,
            152.0,
            &format!("nx1_ui/{art}"),
        ));
        if let Some((destination, focus)) = match key {
            "multiplayer" => Some(("multiplayer", 0)),
            "sandbox" => Some(("sandbox_maps", 1)),
            _ => None,
        } {
            let mut card = button(
                &format!("main/{key}"),
                x + 10.0,
                240.0,
                188.0,
                128.0,
                "PLAY",
                open(destination),
            );
            card.style.font_enum = 13;
            card.style.text_scale = 0.28;
            card.style.text_align_mode = 13;
            card.style.text_align_y = -9.0;
            card.style.selection_outline = true;
            card.focus_order = Some(focus);
            widgets.push(card);
        } else {
            let mut unavailable = label(
                &format!("main/{key}_unavailable"),
                x + 12.0,
                342.0,
                184.0,
                18.0,
                0.22,
                "UNAVAILABLE",
            );
            unavailable.style.font_enum = 13;
            unavailable.style.text_align_mode = 5;
            widgets.push(unavailable);
        }
    }
    for (order, (key, caption, destination, x)) in [
        ("options", "OPTIONS", "options", 125.0),
        ("quit", "QUIT", "quit_confirm", 335.0),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = retail_button(&format!("main/{key}"), x, 411.0, caption, open(destination));
        row.rect.w = 180.0;
        row.style.text_align_mode = 5;
        row.style.text_align_x = 0.0;
        row.focus_order = Some(order as u32 + 2);
        widgets.push(row);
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

pub(super) fn multiplayer(host: Host<'_>) -> Screen {
    let mut rows = Vec::new();
    if let Some(map) = selected_game_map(host.maps, host.game_setup) {
        rows.push((
            "create_lobby",
            "CREATE LOCAL LOBBY".into(),
            vec![
                ScreenCmd::Emit(UiIntent::CreateLobby {
                    map: map.into(),
                    public: false,
                }),
                ScreenCmd::Open("game_lobby".into()),
            ],
        ));
    }
    rows.extend([
        ("classes", "CREATE A CLASS".into(), open("class_setup")),
        ("options", "OPTIONS".into(), open("options")),
        ("back", "BACK".into(), vec![ScreenCmd::Back]),
    ]);
    page(
        "multiplayer",
        "MULTIPLAYER",
        "LOCAL PLAY / NX1 MAPS / MIXED LOADOUTS",
        rows,
    )
}

pub(super) fn setup(draft: Option<&GameSetupDraft>) -> Screen {
    let mode = draft.map_or("Free-for-All", |draft| draft.selected_mode.display_name());
    let bots = draft.map_or(2, |draft| draft.bot_count);
    page(
        "lobby_game_setup",
        "GAME SETUP",
        "LOCAL MATCH SETTINGS",
        vec![
            ("change_map", "CHANGE MAP".into(), open("game_map_select")),
            (
                "change_mode",
                format!("GAME MODE: {mode}"),
                open("game_mode_select"),
            ),
            ("bots", format!("BOTS: {bots}"), open("game_bot_select")),
            ("back", "BACK".into(), vec![ScreenCmd::Back]),
        ],
    )
}

pub(super) fn modes(draft: Option<&GameSetupDraft>) -> Screen {
    let selected = draft.map_or("dm", |draft| draft.selected_mode.token());
    // Objective modes only where the chosen NX1 map lays them out.
    let laid_out = draft
        .and_then(|draft| draft.selected_map.as_deref())
        .and_then(assets::nx1_map::objective_modes);
    let mut rows: Vec<_> = [
        ("dm", "FREE-FOR-ALL"),
        ("war", "TEAM DEATHMATCH"),
        ("dom", "DOMINATION"),
        ("dd", "DEMOLITION"),
        ("sd", "SEARCH AND DESTROY"),
        ("sab", "SABOTAGE"),
        ("ctf", "CAPTURE THE FLAG"),
        ("koth", "HEADQUARTERS"),
        ("sandbox", "SANDBOX"),
    ]
    .into_iter()
    .map(|(token, caption)| {
        // CTF and HQ stay off until they have been playtested.
        let unavailable = if matches!(token, "ctf" | "koth") {
            Some("COMING LATER")
        } else if laid_out.is_some_and(|modes| {
            gamemode_iw4::GameModeKind::parse(token).is_some_and(|kind| {
                kind.is_team()
                    && kind != gamemode_iw4::GameModeKind::TeamDeathmatch
                    && !modes.contains(&token)
            })
        }) {
            Some("NOT ON THIS MAP")
        } else {
            None
        };
        match unavailable {
            Some(why) => (token, format!("  {caption} - {why}"), Vec::new()),
            None => (
                token,
                format!("{} {caption}", if selected == token { ">" } else { " " }),
                vec![
                    ScreenCmd::Emit(UiIntent::SelectGameMode(token.into())),
                    ScreenCmd::Back,
                ],
            ),
        }
    })
    .collect();
    rows.push(("back", "BACK".into(), vec![ScreenCmd::Back]));
    page(
        "game_mode_select",
        "CHOOSE GAME MODE",
        "IW4L RULES / OBJECTIVE MODES ON MAPS THAT LAY THEM OUT",
        rows,
    )
}

pub(super) fn bots(draft: Option<&GameSetupDraft>) -> Screen {
    let selected = draft.map_or(2, |draft| draft.bot_count);
    let counts = [0, 1, 2, 4, 7, 11];
    let labels = ["none", "one", "two", "four", "seven", "eleven"];
    let mut rows: Vec<_> = counts
        .into_iter()
        .zip(labels)
        .map(|(count, key)| {
            (
                key,
                format!("{} {count} BOTS", if count == selected { ">" } else { " " }),
                vec![
                    ScreenCmd::Emit(UiIntent::SelectBotCount(count)),
                    ScreenCmd::Back,
                ],
            )
        })
        .collect();
    // BO1's Combat Training difficulties; Back keeps the screen open to pick
    // a count as well.
    let current = bots::skill::difficulty();
    for difficulty in bots::skill::BotDifficulty::ALL {
        rows.push((
            difficulty.token(),
            format!(
                "{} SKILL: {}",
                if difficulty == current { ">" } else { " " },
                difficulty.display_name()
            ),
            vec![
                ScreenCmd::Emit(UiIntent::SelectBotDifficulty(difficulty.token().into())),
                ScreenCmd::Back,
            ],
        ));
    }
    rows.push(("back", "BACK".into(), vec![ScreenCmd::Back]));
    page(
        "game_bot_select",
        "BOT SETUP",
        "HOST-CONTROLLED IW4L BOTS / MORE BOTS USE MORE CPU",
        rows,
    )
}

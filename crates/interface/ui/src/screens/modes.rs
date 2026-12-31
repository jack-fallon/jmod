//! The main menu's Zombies and Campaign: Zombies has a lobby like Create
//! Game's (the lobby itself is `jmod::game_lobby`), with its own map list and
//! setup; Campaign lists the MW2 missions. Sandbox still opens every one of
//! these levels to walk around in.

use super::*;

pub(crate) const ZOMBIES_LOBBY: &str = "zombies_lobby";
pub(super) const ZOMBIES_MAPS: &str = "zombies_maps";
pub(super) const ZOMBIES_SETUP: &str = "zombies_setup";
pub(super) const CAMPAIGN: &str = "campaign_maps";

/// Whether a screen belongs to Zombies' lobby.
pub(crate) fn is_zombies_screen(id: &str) -> bool {
    matches!(id, ZOMBIES_LOBBY | ZOMBIES_MAPS | ZOMBIES_SETUP)
}

/// The maps rounds are played on, of those installed.
pub(crate) fn zombies_maps(menu_maps: &[String]) -> Vec<String> {
    let mut maps = sandbox_category_maps(menu_maps, SandboxCategory::Zombies);
    maps.retain(|map| assets::plays_zombies(map));
    maps
}

/// The map Zombies' lobby starts: the one picked there, else the first.
pub(crate) fn zombies_map(menu_maps: &[String], setup: Option<&GameSetupDraft>) -> Option<String> {
    let maps = zombies_maps(menu_maps);
    setup
        .and_then(|setup| setup.zombies_map.clone())
        .filter(|map| maps.contains(map))
        .or_else(|| maps.into_iter().next())
}

fn click(then: ScreenCmd) -> Vec<ScreenCmd> {
    vec![ScreenCmd::PlaySound("mouse_click".into()), then]
}

/// CHOOSE MAP in Zombies' lobby.
pub(super) fn zombies_map_select(menu_maps: &[String], setup: Option<&GameSetupDraft>) -> Screen {
    let maps = zombies_maps(menu_maps);
    let picked = zombies_map(menu_maps, setup);
    let widgets = jmod::map_picker(
        ZOMBIES_MAPS,
        "ZOMBIES",
        &maps,
        None,
        setup.map_or(0, |setup| setup.map_page),
        picked.as_deref(),
        |map| {
            vec![
                ScreenCmd::PlaySound("mouse_click".into()),
                ScreenCmd::Emit(UiIntent::SelectGameMap(map.to_owned())),
                ScreenCmd::Back,
            ]
        },
    );
    map_picker_screen(ZOMBIES_MAPS, widgets)
}

/// CAMPAIGN: MW2's missions in the order they are played.
pub(super) fn campaign(menu_maps: &[String], setup: Option<&GameSetupDraft>) -> Screen {
    let mut maps = sandbox_category_maps(menu_maps, SandboxCategory::Campaign);
    maps.retain(|map| map.starts_with("iw4:"));
    let pick = setup
        .and_then(|setup| setup.sandbox_pick.clone())
        .filter(|pick| maps.contains(pick));
    // No mission runs in jmod yet: the level opens to walk around in.
    let explore = |map: &str| {
        vec![
            ScreenCmd::PlaySound("mouse_click".into()),
            ScreenCmd::Emit(UiIntent::SelectGameMode("sandbox".into())),
            ScreenCmd::Emit(UiIntent::LoadMap(map.to_owned())),
        ]
    };
    let mut widgets = jmod::map_picker(
        CAMPAIGN,
        "CAMPAIGN",
        &maps,
        None,
        setup.map_or(0, |setup| setup.map_page),
        pick.as_deref(),
        |map| {
            if pick.as_deref() == Some(map) {
                explore(map)
            } else {
                click(ScreenCmd::Emit(UiIntent::PickSandboxMap(map.to_owned())))
            }
        },
    );
    let mut note = label(
        "campaign_maps/note",
        40.0,
        64.0,
        560.0,
        18.0,
        0.26,
        "Missions can't be played yet. For now each one opens to walk around in.",
    );
    note.style.fore_color = [1.0, 0.85, 0.4, 1.0];
    widgets.push(note);
    let mut start = retail_button(
        "campaign_maps/start",
        388.0,
        414.0,
        &match pick.as_deref() {
            Some(map) => format!("EXPLORE {}", game_map_label(map)),
            None => "PICK A MISSION".to_owned(),
        },
        pick.as_deref().map_or_else(Vec::new, explore),
    );
    start.rect.w = 220.0;
    widgets.push(start);
    map_picker_screen(CAMPAIGN, widgets)
}

/// GAME SETUP in Zombies' lobby.
pub(super) fn zombies_setup(
    maps: &[String],
    setup: Option<&GameSetupDraft>,
    settings: Option<&frame::GameSettings>,
    master_available: bool,
) -> Screen {
    let cycle = |option: &str| click(ScreenCmd::Emit(UiIntent::CycleGameSetup(option.into())));
    let (round, points) = setup.map_or((1, 500), |setup| (setup.zombies_round(), setup.zombies_points()));
    let hud = settings.map_or(0, |settings| settings.zombies_hud);
    let huds = frame::ZOMBIES_HUDS.len() as u8;
    let everywhere = settings.is_some_and(|settings| settings.zombies_hud_everywhere);
    let map = zombies_map(maps, setup).unwrap_or_default();
    let pistol = setup.map_or("MAP'S OWN", |setup| setup.zombies_pistol(&map).map_or("MAP'S OWN", |(_, label)| label));
    let mut rows: Vec<(&str, String, Vec<ScreenCmd>)> = vec![
        ("round", format!("FIRST ROUND: {round}"), cycle("zombies_round")),
        ("points", format!("STARTING POINTS: {points}"), cycle("zombies_points")),
        ("pistol", format!("STARTING PISTOL: {pistol}"), cycle("zombies_pistol")),
        (
            "hud",
            format!("HUD: {}", frame::ZOMBIES_HUDS[usize::from(hud % huds)].0.to_uppercase()),
            click(ScreenCmd::Emit(UiIntent::SetSetting {
                key: crate::SettingKey::ZombiesHud,
                value: crate::SettingValue::Float(f32::from((hud + 1) % huds)),
            })),
        ),
        (
            "hud_everywhere",
            format!("HUD IN MULTIPLAYER: {}", if everywhere { "ON" } else { "OFF" }),
            click(ScreenCmd::Emit(UiIntent::SetSetting {
                key: crate::SettingKey::ZombiesHudEverywhere,
                value: crate::SettingValue::Bool(!everywhere),
            })),
        ),
    ];
    let public = setup.is_some_and(|setup| setup.privacy == GamePrivacy::Public);
    if public || master_available {
        rows.push((
            "privacy",
            if public { "MAKE PRIVATE" } else { "MAKE PUBLIC" }.to_owned(),
            click(ScreenCmd::Emit(UiIntent::SelectGamePrivacy(!public))),
        ));
    }
    if !public && master_available {
        rows.push(("host_lan", "HOST ON LAN".to_owned(), click(ScreenCmd::Emit(UiIntent::HostOnLan))));
    }
    let step = 24.0;
    let height = 72.0 + (rows.len() as f32 + 1.0) * step;
    let top = 240.0 - height / 2.0;
    let mut widgets = jmod::retail_popup(ZOMBIES_SETUP, 180.0, top, 280.0, height);
    widgets.push(jmod::retail_title("zombies_setup/title", 180.0, top, 276.0, "@MENU_GAME_SETUP_CAPS"));
    let first = top + 44.0;
    let last = rows.len() as f32 + 1.0;
    for (index, (id, text, then)) in rows.into_iter().enumerate() {
        widgets.push(jmod::with_backward_cycle(retail_button(
            &format!("zombies_setup/{id}"),
            124.0,
            first + index as f32 * step,
            &text,
            then,
        )));
    }
    widgets.push(retail_button(
        "zombies_setup/back",
        124.0,
        first + last * step - step * 0.5,
        "BACK",
        click(ScreenCmd::Back),
    ));
    Screen {
        id: ZOMBIES_SETUP.into(),
        layer: UiLayer::Shell,
        modality: Modality::Overlay,
        background: None,
        bed: None,
        widgets,
        focus_overrides: Vec::new(),
        on_open: Vec::new(),
        on_back: vec![ScreenCmd::Back],
    }
}

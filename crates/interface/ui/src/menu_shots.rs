use std::path::PathBuf;

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

use crate::class_select::ClassSelectOverlayOpen;
use crate::class_setup::{ClassEditRow, ClassSetupScratch};
use crate::menu::MenuEnabled;
use crate::options::{OptionsControlGroup, OptionsDepth, OptionsState, OptionsSubPage, OptionsTab};

/// Options pages shot after the HUD page: (file name, tab, sub-page).
const OPTIONS_PAGE_SHOTS: [(&str, OptionsTab, Option<OptionsSubPage>); 7] = [
    ("22a-options-video-graphics", OptionsTab::Video, Some(OptionsSubPage::Graphics)),
    ("22b-options-controller", OptionsTab::Controller, None),
    ("22c-options-controller-look", OptionsTab::Controller, Some(OptionsSubPage::PadLook)),
    ("22d-options-controller-deadzones", OptionsTab::Controller, Some(OptionsSubPage::PadDeadzones)),
    ("22e-options-game-viewmodel", OptionsTab::Game, Some(OptionsSubPage::Viewmodel)),
    ("22f-options-hud-colors", OptionsTab::Hud, Some(OptionsSubPage::HudColors)),
    ("22g-options-hud-fonts", OptionsTab::Hud, Some(OptionsSubPage::Fonts)),
];
const OPTIONS_PAGE_STEP: usize = 1000;
use crate::retail_menu::RetailMenuStack;

const MENU_SHOT_SETTLE: u32 = 24;
const MENU_SHOT_WRITE: u32 = 20;

#[derive(Resource, Clone, Debug)]
pub struct MenuShotPlan {
    pub dir: PathBuf,
}

impl MenuShotPlan {
    pub fn from_env() -> Option<Self> {
        let dir = std::env::var_os("JMOD_MENU_SHOT_DIR")?;
        Some(Self {
            dir: PathBuf::from(dir),
        })
    }
}

#[derive(Default)]
pub(crate) struct MenuShotMachine {
    step: usize,
    wait: u32,
    capture_pending: bool,
    /// The open page waited for movie stills, which it has yet to draw.
    stills: bool,
    /// When the tour began waiting for the class catalog.
    catalog_wait: Option<std::time::Instant>,
    /// 0: nothing yet, 1: screen opened, 2: picker opened, 3: captured.
    loading_shot: u8,
}

pub(crate) fn run_menu_shots(
    mut commands: Commands,
    mut machine: Local<MenuShotMachine>,
    mut exit: MessageWriter<AppExit>,
    mut stack: ResMut<RetailMenuStack>,
    mut scratch: ResMut<ClassSetupScratch>,
    mut options: ResMut<OptionsState>,
    catalog: Res<crate::ClassLoadoutCatalog>,
    mut menu_enabled: ResMut<MenuEnabled>,
    mut class_overlay: ResMut<ClassSelectOverlayOpen>,
    mut focus: ResMut<crate::nav::Focus>,
    plan: Res<MenuShotPlan>,
    fonts: Option<Res<crate::FontLibrary>>,
    mut setup: ResMut<crate::GameSetupDraft>,
) {
    if machine.wait > 0 {
        machine.wait -= 1;
        return;
    }
    // The weapon catalog loads after the menu opens; Create-a-Class shots
    // need it (gives up after three minutes).
    if machine.step == 0 && !catalog.loaded {
        let since = *machine.catalog_wait.get_or_insert_with(std::time::Instant::now);
        // The picker while the other games' guns still load.
        match machine.loading_shot {
            0 => {
                open(&mut stack, "class_setup");
                machine.loading_shot = 1;
                machine.wait = MENU_SHOT_SETTLE;
                return;
            }
            1 => {
                scratch.summary_active = true;
                scratch.begin_edit(ClassEditRow::Primary);
                focus.widget = Some("class_setup/pick_cancel".into());
                machine.loading_shot = 2;
                machine.wait = MENU_SHOT_SETTLE;
                return;
            }
            2 => {
                if let Err(error) = std::fs::create_dir_all(&plan.dir) {
                    diag::warn!(Ui, "menu-shots: cannot create {}: {error}", plan.dir.display());
                }
                capture_menu(&mut commands, &plan.dir, "00-cac-loading");
                machine.loading_shot = 3;
                machine.wait = MENU_SHOT_WRITE;
                return;
            }
            _ => {}
        }
        if since.elapsed().as_secs() < 180 {
            return;
        }
    }
    if machine.step == 0 && machine.loading_shot != 0 {
        scratch.editing = None;
        scratch.picker_game = None;
        scratch.picker_category = None;
        scratch.summary_active = false;
        // The loading shot may have opened before the menu had a root.
        stack.names = vec!["main".to_owned()];
        machine.loading_shot = 0;
    }
    if machine.capture_pending {
        machine.capture_pending = false;
        machine.step += 1;
    }

    let dir = &plan.dir;
    if let Err(error) = std::fs::create_dir_all(dir) {
        diag::warn!(Ui, "menu-shots: cannot create {}: {error}", dir.display());
        exit.write(AppExit::from_code(1));
        return;
    }

    // `JMOD_MENU_SHOT_TOUR=gungame`: only Game Setup's Gun Game pages.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "gungame") {
        machine.step = 300;
    }
    // `JMOD_MENU_SHOT_TOUR=maps`: Sandbox's level tabs.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "maps") {
        machine.step = 400;
    }
    const MAP_SHOTS: [(&str, usize, usize); 18] = [
        ("5-campaign-1", 8, 0),
        ("5-campaign-2", 8, 1),
        ("5-campaign-3", 8, 2),
        ("5-campaign-4", 8, 3),
        ("5-campaign-5", 8, 4),
        ("5-campaign-6", 8, 5),
        ("5-campaign-7", 8, 6),
        ("5-campaign-8", 8, 7),
        ("5-zombies-1", 9, 0),
        ("5-zombies-2", 9, 1),
        ("5-spec-ops-1", 10, 0),
        ("5-spec-ops-2", 10, 1),
        ("5-spec-ops-3", 10, 2),
        ("5-spec-ops-4", 10, 3),
        ("5-nx1-campaign", 12, 0),
        ("5-waw", 3, 0),
        ("5-bo2-1", 6, 0),
        ("5-bo2-2", 6, 1),
    ];
    // `JMOD_MENU_SHOT_TOUR=ssx`: the main menu, then SSX's maps.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "ssx") {
        machine.step = 500;
    }
    // `JMOD_MENU_SHOT_TOUR=modes`: Zombies' lobby and Campaign.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "modes") {
        machine.step = 600;
    }
    // `JMOD_MENU_SHOT_TOUR=zguns`: Zombies' setup and its guns window.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "zguns") {
        machine.step = 650;
    }
    // `JMOD_MENU_SHOT_TOUR=create`: Game Setup, its presets, CoD Online's maps.
    if machine.step == 0 && std::env::var("JMOD_MENU_SHOT_TOUR").is_ok_and(|tour| tour == "create") {
        machine.step = 700;
    }
    const MODE_SHOTS: [(&str, &[&str]); 8] = [
        ("70-main", &[]),
        ("71-zombies-lobby", &["zombies_lobby"]),
        ("72-zombies-maps", &["zombies_lobby", "zombies_maps"]),
        ("73-zombies-setup", &["zombies_lobby", "zombies_setup"]),
        ("74-campaign", &["campaign_maps"]),
        ("75-create-game", &["game_lobby"]),
        ("76-appearance", &["appearance"]),
        ("77-options-hud", &["options"]),
    ];
    match machine.step {
        step @ 600..=615 => {
            let (name, open) = MODE_SHOTS[(step - 600) / 2];
            if step % 2 == 1 {
                capture_menu(&mut commands, dir, name);
                machine.wait = MENU_SHOT_WRITE;
                machine.capture_pending = true;
                return;
            }
            stack.names = std::iter::once("main").chain(open.iter().copied()).map(str::to_owned).collect();
            options.tab = OptionsTab::Hud;
            options.depth = OptionsDepth::SectionRows;
            crate::class_setup::apply_cac_intent(&mut scratch, &catalog, &crate::UiIntent::CacAppearanceSide(3));
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE * 4;
            machine.step += 1;
        }
        step @ 650..=655 => {
            let shot = (step - 650) / 2;
            if step % 2 == 1 {
                capture_menu(&mut commands, dir, &format!("78-zombies-guns-{shot}"));
                machine.wait = MENU_SHOT_WRITE;
                machine.capture_pending = true;
                return;
            }
            stack.names = ["main", "zombies_lobby", "zombies_setup"].map(str::to_owned).to_vec();
            setup.zombies_guns.open =
                [None, Some(crate::ZombiesGunsPage::Pistol), Some(crate::ZombiesGunsPage::Box)][usize::from(shot)];
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE * 4;
            machine.step += 1;
        }
        step @ 700..=715 => {
            let shot = (step - 700) / 2;
            if step % 2 == 1 {
                capture_menu(&mut commands, dir, &format!("80-create-{shot}"));
                machine.wait = MENU_SHOT_WRITE;
                machine.capture_pending = true;
                return;
            }
            let open: &[&str] = match shot {
                0 => &["game_lobby", "lobby_game_setup"],
                1 | 2 => &["game_lobby", "lobby_game_setup", "match_presets"],
                _ => &["game_lobby", "map_setup", "game_map_select"],
            };
            if shot == 2 {
                for (mode, bots, score, time) in [("war", 11, 2, 3), ("dom", 17, 0, 4), ("gun", 7, 0, 0)] {
                    setup.selected_mode = sim::HostGameModeSelection::from_token(mode).unwrap_or(setup.selected_mode);
                    (setup.bot_count, setup.score_step, setup.time_step) = (bots, score, time);
                    crate::match_presets::handle(&mut setup, "preset_save");
                }
                crate::match_presets::handle(&mut setup, "preset_use:0");
            }
            setup.map_tab = Some(crate::screens::map_tab_of("codol:mp_rust"));
            setup.map_page = (shot as usize).saturating_sub(3);
            stack.names = std::iter::once("main").chain(open.iter().copied()).map(str::to_owned).collect();
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE * 4;
            machine.step += 1;
        }
        716 => {
            exit.write(AppExit::Success);
        }
        616 => {
            exit.write(AppExit::Success);
        }
        500 | 502 => {
            stack.names = vec!["main".into()];
            if machine.step == 502 {
                stack.names.push("ssx_maps".into());
            }
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE * 3;
            machine.step += 1;
        }
        501 | 503 => {
            let name = if machine.step == 501 { "60-main" } else { "61-ssx-maps" };
            capture_menu(&mut commands, dir, name);
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        504 => machine.step = 48,
        step @ 400..=435 => {
            let (name, tab, page) = MAP_SHOTS[(step - 400) / 2];
            if step % 2 == 1 && assets::level_stills::stills_pending() {
                machine.wait = MENU_SHOT_SETTLE;
                machine.stills = true;
                return;
            }
            if std::mem::take(&mut machine.stills) {
                machine.wait = MENU_SHOT_SETTLE * 2;
                return;
            }
            if step % 2 == 0 {
                stack.names = vec!["main".into(), "sandbox_maps".into()];
                setup.map_tab = Some(tab);
                setup.map_page = page;
                focus.widget = None;
                machine.wait = MENU_SHOT_SETTLE * 3;
                machine.step += 1;
            } else {
                capture_menu(&mut commands, dir, name);
                machine.wait = MENU_SHOT_WRITE;
                machine.capture_pending = true;
            }
        }
        436 => {
            stack.names = vec!["main".into(), "sandbox_maps".into()];
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 437;
        }
        437 => {
            capture_menu(&mut commands, dir, "57-sandbox-groups");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        438 => machine.step = 48,
        300 => {
            setup.selected_mode = sim::HostGameModeSelection::from_token("gun").unwrap_or(setup.selected_mode);
            setup.selected_map = Some("iw4:mp_rust".into());
            stack.names = vec!["main".into(), "game_lobby".into(), "lobby_game_setup".into()];
            focus.widget = Some("lobby_game_setup/gun_order".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 301;
        }
        301 => {
            capture_menu(&mut commands, dir, "40-gungame-setup");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        302 => {
            stack.names = vec!["main".into(), "game_lobby".into(), "game_mode_select".into()];
            focus.widget = Some("game_mode_select/gun".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 303;
        }
        303 => {
            capture_menu(&mut commands, dir, "41-gungame-mode-list");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        304 => {
            stack.names = vec!["main".into(), "game_lobby".into(), "lobby_game_setup".into()];
            setup.gun_game.editor_open = true;
            machine.wait = MENU_SHOT_SETTLE * 2;
            machine.step = 305;
        }
        305 => {
            capture_menu(&mut commands, dir, "42-gungame-window");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        306 => {
            setup.gun_game.editor_open = false;
            machine.step = 48;
        }
        0 => {
            // `JMOD_MENU_SHOT_PRIMARY` shows another gun's class rows and
            // attachments, such as `nx1:weapon/scar_mp`.
            scratch.slots[0].primary = std::env::var("JMOD_MENU_SHOT_PRIMARY")
                .unwrap_or_else(|_| "iw4:weapon/ak47_mp".into());
            scratch.slots[0].primary_attachments.clear();
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 100;
        }
        1 => {
            capture_menu(&mut commands, dir, "01-main-menu");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        2 => {
            open(&mut stack, "options");
            options.tab = OptionsTab::Video;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/resolution".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 3;
        }
        3 => {
            capture_menu(&mut commands, dir, "02-options-video");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        4 => {
            options.tab = OptionsTab::Audio;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/volume".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 5;
        }
        5 => {
            capture_menu(&mut commands, dir, "03-options-audio");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        6 => {
            options.tab = OptionsTab::Controls;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/movement".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 7;
        }
        7 => {
            capture_menu(&mut commands, dir, "04-options-controls");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        8 => {
            options.depth = OptionsDepth::ControlBinds;
            options.control_group = OptionsControlGroup::Movement;
            focus.widget = Some("options/binds/27".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 9;
        }
        9 => {
            capture_menu(&mut commands, dir, "05-options-movement");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        10 => {
            options.control_group = OptionsControlGroup::Actions;
            focus.widget = Some("options/binds/1".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 11;
        }
        11 => {
            capture_menu(&mut commands, dir, "06-options-actions");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        12 => {
            options.control_group = OptionsControlGroup::Look;
            focus.widget = Some("options/binds/41".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 13;
        }
        13 => {
            capture_menu(&mut commands, dir, "07-options-look");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        14 => {
            options.control_group = OptionsControlGroup::Sandbox;
            focus.widget = Some(format!(
                "options/binds/{}",
                crate::options::SANDBOX_BIND_BASE
            ));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 900;
        }
        900 => {
            capture_menu(&mut commands, dir, "07b-options-sandbox");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        901 => {
            open(&mut stack, "options");
            options.tab = OptionsTab::Game;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/player_name".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 15;
        }
        15 => {
            capture_menu(&mut commands, dir, "08-options-game");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        16 => {
            options.tab = OptionsTab::Mouse;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/sensitivity".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 17;
        }
        17 => {
            capture_menu(&mut commands, dir, "09-options-mouse");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        18 => {
            options.tab = OptionsTab::Crosshair;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/c_preset".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 19;
        }
        19 => {
            capture_menu(&mut commands, dir, "21-options-crosshair");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        20 => {
            options.tab = OptionsTab::Hud;
            options.depth = OptionsDepth::SectionRows;
            focus.widget = Some("options/x_hud_scale".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 21;
        }
        21 => {
            capture_menu(&mut commands, dir, "22-options-hud");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        22 => machine.step = OPTIONS_PAGE_STEP,
        // Each sub-page (and the Controller page): set up, then capture.
        step if (OPTIONS_PAGE_STEP..OPTIONS_PAGE_STEP + 2 * OPTIONS_PAGE_SHOTS.len())
            .contains(&step) =>
        {
            let (name, tab, sub) = OPTIONS_PAGE_SHOTS[(step - OPTIONS_PAGE_STEP) / 2];
            if (step - OPTIONS_PAGE_STEP) % 2 == 0 {
                options.tab = tab;
                focus.widget = Some(match sub {
                    Some(page) => options.open_sub_page(page).to_owned(),
                    None => {
                        options.depth = OptionsDepth::SectionRows;
                        tab.rows()[0].to_owned()
                    }
                });
                machine.wait = MENU_SHOT_SETTLE;
                machine.step += 1;
            } else {
                capture_menu(&mut commands, dir, name);
                machine.wait = MENU_SHOT_WRITE;
                machine.capture_pending = true;
            }
        }
        step if step == OPTIONS_PAGE_STEP + 2 * OPTIONS_PAGE_SHOTS.len() => {
            // The HUD slot: it lists the other games' fonts first, once read.
            if crate::font_choice::game_font_choices(1).is_none() {
                machine.wait = MENU_SHOT_SETTLE;
                return;
            }
            options.depth = OptionsDepth::FontPicker;
            options.font_slot = 1;
            options.font_group = 0;
            options.font_page = 0;
            options.font_choices = fonts.as_ref().map(|f| f.group(0)).unwrap_or_default();
            focus.widget = Some("options/fp_choice/1".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 23;
        }
        23 => {
            capture_menu(&mut commands, dir, "23-options-font-picker");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        24 => {
            stack.names.truncate(1);
            stack.names.push("class_setup".into());
            scratch.editing = None;
            scratch.editing_attachment = None;
            scratch.rename_buffer = None;
            scratch.selected = 0;
            focus.widget = Some("class_setup/slot/0".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 25;
        }
        25 => {
            capture_menu(&mut commands, dir, "10-class-setup");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        26 => {
            scratch.selected = 0;
            scratch.summary_active = true;
            scratch.editing = None;
            scratch.picker_category = None;
            focus.widget = Some("class_setup/primary".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 27;
        }
        27 => {
            capture_menu(&mut commands, dir, "11-cac-edit-rows");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        28 => {
            scratch.begin_edit(ClassEditRow::Primary);
            focus.widget = Some(scratch.picker_focus_from(&catalog, ClassEditRow::Primary, 0));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 29;
        }
        29 => {
            capture_menu(&mut commands, dir, "12-cac-games");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        30 => {
            // `JMOD_MENU_SHOT_GAME` opens another game, such as `iw3`.
            let game = std::env::var("JMOD_MENU_SHOT_GAME")
                .ok()
                .and_then(|name| assets::AssetNamespace::parse(&name))
                .unwrap_or(assets::AssetNamespace::T4);
            if scratch.picker_game_for(&catalog, ClassEditRow::Primary) != Some(game) {
                scratch.pick_game(&catalog, game);
            }
            focus.widget = Some(scratch.picker_focus_from(&catalog, ClassEditRow::Primary, 0));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 31;
        }
        31 => {
            capture_menu(&mut commands, dir, "13-cac-game-types");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
            machine.step = 199;
        }
        200 => {
            scratch.pick_index(&catalog, 0);
            focus.widget = Some("class_setup/pick/0".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 201;
        }
        201 => {
            capture_menu(&mut commands, dir, "13b-cac-game-weapons");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        202 => {
            if let Some(first) = scratch
                .picker_options(&catalog, ClassEditRow::Primary)
                .into_iter()
                .next()
            {
                scratch.slots[0].primary = first;
                scratch.slots[0].primary_attachments.clear();
            }
            scratch.editing = None;
            scratch.picker_game = None;
            scratch.picker_category = None;
            focus.widget = Some("class_setup/primary".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 203;
        }
        203 => {
            capture_menu(&mut commands, dir, "13c-cac-card-game-tag");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        204 => {
            machine.step = 205;
        }
        205 => {
            scratch.summary_active = true;
            scratch.begin_edit(ClassEditRow::Lethal);
            focus.widget = Some(scratch.picker_focus_from(&catalog, ClassEditRow::Lethal, 0));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 206;
        }
        206 => {
            capture_menu(&mut commands, dir, "18-cac-lethal-games");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        207 => {
            scratch.pick_game(&catalog, assets::AssetNamespace::Codol);
            focus.widget = Some(scratch.picker_focus_from(&catalog, ClassEditRow::Lethal, 0));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 208;
        }
        208 => {
            capture_menu(&mut commands, dir, "19-cac-lethal-codol");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        209 => {
            scratch.begin_edit(ClassEditRow::Secondary);
            focus.widget = Some(scratch.picker_focus_from(&catalog, ClassEditRow::Secondary, 0));
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 210;
        }
        210 => {
            capture_menu(&mut commands, dir, "20-cac-secondary-games");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        211 => {
            scratch.editing = Some(ClassEditRow::Primary);
            scratch.picker_game = None;
            scratch.picker_category = None;
            machine.step = 32;
        }
        32 => {
            scratch.editing = None;
            scratch.picker_category = None;
            scratch.editing_attachment = Some(ClassEditRow::Primary);
            focus.widget = Some("class_setup/attachment_none".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 33;
        }
        33 => {
            capture_menu(&mut commands, dir, "14-cac-attachments");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        34 => {
            scratch.editing_attachment = None;
            scratch.rename_buffer = Some("assault".into());
            focus.widget = Some("class_setup/rename_buffer".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 35;
        }
        35 => {
            capture_menu(&mut commands, dir, "15-cac-rename");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        36 => {
            scratch.rename_buffer = None;
            menu_enabled.0 = true;
            class_overlay.0 = true;
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 37;
        }
        37 => {
            capture_menu(&mut commands, dir, "16-class-select");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        38 => {
            class_overlay.0 = false;
            open(&mut stack, "options");
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 39;
        }
        39 => {
            options.tab = OptionsTab::Video;
            options.depth = OptionsDepth::ResolutionPicker;
            focus.widget = Some(if options.display_resolutions.is_empty() {
                "options/resolution_cancel".into()
            } else {
                "options/resolution_choice/0".into()
            });
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 40;
        }
        40 => {
            capture_menu(&mut commands, dir, "17-options-resolution-picker");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        41 => {
            open(&mut stack, "class_setup");
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 48;
        }
        100 => {
            open(&mut stack, "sandbox_maps");
            focus.widget = Some("sandbox_maps/sandbox_list_sandbox".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 101;
        }
        101 => {
            capture_menu(&mut commands, dir, "24-sandbox-groups");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        102 => {
            stack.names.push("sandbox_list_sandbox".into());
            setup.map_page = 0;
            // The COD4 tab (`MAP_TABS`), with Christmas Crash picked next.
            setup.map_tab = Some(2);
            setup.sandbox_pick = None;
            focus.widget = Some("sandbox_list_sandbox/back".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 103;
        }
        103 => {
            capture_menu(&mut commands, dir, "25-sandbox-list");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        104 => {
            setup.sandbox_pick = Some("iw3:mp_crash_snow".into());
            focus.widget = Some("sandbox_list_sandbox/start".into());
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 105;
        }
        105 => {
            capture_menu(&mut commands, dir, "26-sandbox-picked");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        106 => {
            // The lobby's map picker on the MW2 tab.
            stack.names.truncate(1);
            setup.sandbox_pick = None;
            setup.map_tab = Some(1);
            setup.map_page = 0;
            open(&mut stack, "game_map_select");
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 107;
        }
        107 => {
            capture_menu(&mut commands, dir, "27-map-select-mw2");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        108 => {
            setup.map_tab = Some(6);
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 109;
        }
        109 => {
            capture_menu(&mut commands, dir, "28-map-select-bo2");
            machine.wait = MENU_SHOT_WRITE;
            machine.capture_pending = true;
        }
        110 => {
            // Back to the main menu for the rest of the tour.
            stack.names.truncate(1);
            setup.map_tab = None;
            focus.widget = None;
            machine.wait = MENU_SHOT_SETTLE;
            machine.step = 1;
        }
        48 => {
            diag::info!(Ui, "menu-shots: wrote pack under {}", dir.display());
            exit.write(AppExit::Success);
            machine.step = 49;
        }
        _ => {}
    }
}

fn open(stack: &mut RetailMenuStack, name: &str) {
    stack.names.truncate(1);
    stack.names.push(name.to_owned());
}

fn capture_menu(commands: &mut Commands, dir: &std::path::Path, name: &str) {
    let out = dir.join(format!("{name}.png"));
    diag::info!(Ui, "menu-shot write: {}", out.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(out));
}

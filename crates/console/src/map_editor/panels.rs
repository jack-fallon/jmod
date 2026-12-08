//! The editor's window: menu bar, tool bar, outliner, inspector, asset
//! browser, status bar, and the viewport between them (picking, handles,
//! placing, and the outlines drawn over the scene).

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::egui::{self, Color32, Key, LayerId, Order, Pos2, Rect, Stroke, Ui, UiBuilder};
use bevy_egui::EguiContexts;
use frame::AppScreen;
use net::LocalPresentClient;

use assets::sandbox::layout::{self, Block, Spawn};
use assets::sandbox::SandboxPropCatalog;

use super::view::{self, Canvas, Gizmo, Handle, Tool, View, AXES};
use assets::sandbox::host_models::rotation_of as host_rotation;
use assets::sandbox::layout::HostModelEdit;
use super::markers::{self, Marker, MarkerKind};
use super::{
    Drag, Editor, FileAction, NewMap, Placing, PlayHow, PropOp, PropState, Sel, PLAY_MODES, ANGLE_STEPS, GRIDS, LOOKS, RAMPS,
    SPAWN_MAXS, SPAWN_MINS, TEMPLATES,
};
use assets::sandbox::layout::{ObjectiveKind, Shape, SpawnTeam, VolumeKind, SIDES};
use crate::ConsoleQueue;

const SELECTED: Color32 = Color32::from_rgb(255, 200, 40);
const HOVERED: Color32 = Color32::from_rgb(255, 255, 255);
const UNBUILT: Color32 = Color32::from_rgb(255, 140, 30);
const REMOVED: Color32 = Color32::from_rgb(240, 60, 60);
const SPAWN: Color32 = Color32::from_rgb(80, 210, 255);
const GHOST: Color32 = Color32::from_rgb(90, 255, 120);
/// Outlines drawn for blocks the editor has not touched, nearest first.
const OUTLINE_LIMIT: usize = 700;

/// The whole editor, drawn and handled each frame it is up.
#[allow(clippy::too_many_arguments)]
pub(crate) fn editor_ui(
    mut contexts: EguiContexts,
    mut editor: ResMut<Editor>,
    windows: Query<&Window, With<PrimaryWindow>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    catalog: Option<Res<SandboxPropCatalog>>,
    authority: Option<Res<net::AuthorityWorld>>,
    local: Res<LocalPresentClient>,
    screen: Option<Res<AppScreen>>,
    mut queue: ResMut<ConsoleQueue>,
    maps: Option<Res<ui::MenuMapList>>,
    bot_graph: Option<Res<bots::BotNavShown>>,
    draw_method: Option<ResMut<render_frontend::assemble::drawsurf::ColourDrawMethod>>,
) -> Result {
    if !editor.active {
        if std::mem::take(&mut editor.view_applied)
            && let Some(mut method) = draw_method
        {
            *method = render_frontend::assemble::drawsurf::ColourDrawMethod::Standard;
        }
        render_material::UNTEXTURED.store(false, std::sync::atomic::Ordering::Relaxed);
        return Ok(());
    }
    render_material::UNTEXTURED.store(editor.view_mode == super::ViewMode::Untextured, std::sync::atomic::Ordering::Relaxed);
    if let Some(mut method) = draw_method
        && *method != editor.view_mode.draw_method()
    {
        *method = editor.view_mode.draw_method();
        editor.view_applied = true;
    }
    if let (Some(from), Some(world)) = (editor.trace_down, authority.as_deref()) {
        editor.trace_down = None;
        let to = [from.x, from.y, from.z - 8192.0];
        let t = world.0.player_clip(local.0).trace_exact(from.to_array(), to, [0.0; 3], [0.0; 3]);
        let hit = from.z - t.fraction * 8192.0;
        diag::info!(Console, "editor: trace down from ({:.0} {:.0} {:.0}) hits z={hit:.1} (fraction {:.4})", from.x, from.y, from.z, t.fraction);
    }
    editor.lan_players = std::env::var_os("IW4L_MASTER_HOST_NAME")
        .and(authority.as_deref())
        .map(|world| world.0.client_count());
    if editor.show_collision
        && let Some(world) = authority.as_deref()
    {
        editor.collision.refresh(world.0.clip_brushes());
    }
    if editor.show_bot_paths {
        editor.bot_graph = bot_graph.as_deref().map(|g| g.0.clone());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let catalog = catalog.as_deref();
    let in_game = screen.as_deref().is_some_and(|s| matches!(s, AppScreen::InGame | AppScreen::ClassSelect));
    let editor = &mut *editor;

    let mut root = Ui::new(
        ctx.clone(),
        "editor_root".into(),
        UiBuilder::new().layer_id(LayerId::background()).max_rect(ctx.viewport_rect()),
    );
    let mut action: Option<FileAction> = None;

    egui::Panel::top("editor_menu").show(&mut root, |ui| {
        menu_bar(ui, editor, catalog, &mut action);
        ui.add_space(2.0);
        tool_bar(ui, editor, &mut action);
        ui.add_space(2.0);
    });
    egui::Panel::bottom("editor_status").exact_size(22.0).show(&mut root, |ui| status_bar(ui, editor));
    egui::Panel::bottom("editor_assets")
        .resizable(true)
        .default_size(250.0)
        .show(&mut root, |ui| asset_browser(ui, editor, catalog));
    egui::Panel::left("editor_outliner")
        .resizable(true)
        .default_size(250.0)
        .show(&mut root, |ui| outliner(ui, editor, catalog));
    egui::Panel::right("editor_inspector")
        .resizable(true)
        .default_size(290.0)
        .show(&mut root, |ui| inspector(ui, editor, catalog));
    if std::mem::take(&mut editor.check_map) {
        let world = authority.as_deref().map(|authority| &authority.0);
        editor.map_checks = Some(check_map(editor, world, local.0, bot_graph.as_deref()));
    }
    show_map_checks(&ctx, editor, catalog);
    let viewport = root.available_rect_before_wrap();
    editor.viewport = viewport;
    editor.screen = ctx.viewport_rect();

    // Only while the New dialog is up (the list may be read from disk).
    let retail_maps: Vec<String> = if editor.new_dialog.is_some() { super::retail_zones(maps.as_deref()) } else { Vec::new() };
    dialogs(&ctx, editor, &mut action, &retail_maps);
    history_window(&ctx, editor);
    editor.autosave(catalog);
    prefab_dialog(&ctx, editor, catalog);
    group_dialog(&ctx, editor);

    // The pointer is on the scene when it is in the middle and not over a
    // menu, popup or window.
    let pointer = ctx.input(|i| i.pointer.latest_pos());
    let over_scene = pointer.is_some_and(|p| {
        viewport.contains(p) && ctx.layer_id_at(p).is_none_or(|layer| layer.order == Order::Background)
    });
    editor.pointer_over_ui = !over_scene && !editor.flying;

    if !in_game {
        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, egui::Id::new("editor_loading")));
        painter.text(viewport.center(), egui::Align2::CENTER_CENTER, "Loading map…", egui::FontId::proportional(22.0), Color32::WHITE);
    } else if let (Ok(window), Ok(Projection::Perspective(lens))) = (windows.single(), lenses.single()) {
        let camera = editor.camera.transform();
        let view = View::new(&camera, lens.fov, lens.aspect_ratio, window.width().max(1.0), window.height().max(1.0));
        let painter = ctx
            .layer_painter(LayerId::new(Order::Background, egui::Id::new("editor_scene")))
            .with_clip_rect(viewport);
        let trace = |eye: Vec3, dir: Vec3| -> Option<(f32, Vec3)> {
            let world = authority.as_deref()?;
            let end = eye + dir * view::REACH;
            let t = world.0.player_clip(local.0).trace_exact(eye.to_array(), end.to_array(), [0.0; 3], [0.0; 3]);
            (t.fraction < 1.0 && t.startsolid == 0).then(|| (t.fraction * view::REACH, Vec3::from_array(t.normal)))
        };
        scene(&ctx, editor, catalog, &view, &painter, viewport, over_scene, &trace);
    }
    shortcuts(&ctx, editor, catalog, &mut action);
    if action.is_none() {
        action = editor.pending_action.take();
    }


    if let Some(action) = action {
        run_action(editor, action, catalog, &mut queue);
    }
    // A gesture ends when no button is held.
    if !ctx.input(|i| i.pointer.any_down()) && editor.drag.is_none() {
        editor.grouping = false;
    }
    Ok(())
}

pub(crate) struct MapIssue {
    label: String,
    selection: Option<Sel>,
    position: [f32; 3],
}

fn check_map(
    editor: &Editor, world: Option<&sim::SimWorld>, client: sim::ClientId, bots: Option<&bots::BotNavShown>,
) -> Vec<MapIssue> {
    let mut issues = Vec::new();
    for prop in &editor.unresolved_props {
        issues.push(MapIssue { label: format!("Unavailable prop: {}", prop.model), selection: None, position: prop.origin });
    }

    let objective_count = |kind| editor.markers.iter()
        .filter(|marker| matches!(marker, Marker::Objective(objective) if objective.kind == kind))
        .count();
    let flags = objective_count(ObjectiveKind::Flag);
    let sites = objective_count(ObjectiveKind::BombSite);
    let bomb = objective_count(ObjectiveKind::Bomb);
    let hq = objective_count(ObjectiveKind::HqRadio);
    let missing_ctf_flag = (objective_count(ObjectiveKind::CtfAllies) == 0) != (objective_count(ObjectiveKind::CtfAxis) == 0);
    // Retail maps may supply the other objectives themselves.
    let sandbox = editor.map.as_deref().is_some_and(|name| assets::sandbox::in_place::zone_of(name).is_none());
    let graph = bots.map(|resource| &resource.0).filter(|graph| !graph.is_empty() && !editor.unbuilt());
    for (index, marker) in editor.markers.iter().enumerate() {
        let issue = match marker {
            Marker::Objective(objective) if sandbox => match objective.kind {
                ObjectiveKind::Flag if flags == 1 => Some("Domination needs at least two flags"),
                ObjectiveKind::BombSite | ObjectiveKind::Bomb if (sites != 0 || bomb != 0) && sites != 2 =>
                    Some("Bomb modes need exactly two sites"),
                ObjectiveKind::HqRadio if hq == 1 => Some("Headquarters needs at least two spots"),
                ObjectiveKind::CtfAllies | ObjectiveKind::CtfAxis if missing_ctf_flag =>
                    Some("Capture the Flag needs a flag for each team"),
                _ => None,
            },
            Marker::Volume(volume) if volume.kind == VolumeKind::BotLink => {
                let from = [(volume.min[0] + volume.max[0]) * 0.5, (volume.min[1] + volume.max[1]) * 0.5,
                    volume.min[2].min(volume.max[2]) + 1.0];
                match volume.to {
                    None => Some("Bot link needs a landing"),
                    Some(to) if graph.is_some_and(|graph| {
                        let endpoints = bots::nearest_within(graph, from, 96.0)
                            .zip(bots::nearest_within(graph, to, 96.0));
                        endpoints.is_none_or(|(from, to)| !graph.adj[usize::from(from)].iter()
                            .any(|edge| edge.to == to && edge.kind == bots::TraversalKind::Jump))
                    }) => Some("Bot link has no jump in the baked route"),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(label) = issue {
            let (lo, hi) = marker.bounds();
            issues.push(MapIssue {
                label: label.into(), selection: Some(Sel::Marker(index)), position: ((lo + hi) * 0.5).to_array(),
            });
        }
    }

    if let Some(world) = world.filter(|_| !editor.unbuilt()) {
        let clip = world.player_clip(client);
        for (index, spawn) in editor.spawns.iter().enumerate() {
            let [x, y, z] = spawn.origin;
            let floor = clip.trace_exact([x, y, z + 8.0], [x, y, z - 96.0], SPAWN_MINS, SPAWN_MAXS);
            if floor.startsolid != 0 || floor.fraction >= 1.0 {
                let problem = if floor.startsolid != 0 { "starts in solid geometry" } else { "has no nearby floor" };
                issues.push(MapIssue { label: format!("Spawn {} {problem}", index + 1), selection: Some(Sel::Spawn(index)), position: spawn.origin });
            }
        }
    }
    issues
}

fn show_map_checks(ctx: &egui::Context, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    let Some(issues) = editor.map_checks.as_ref() else { return };
    let mut open = true;
    let mut focus = None;
    let mut check_again = false;
    let unbuilt = editor.unbuilt();
    egui::Window::new("Map Check").open(&mut open).show(ctx, |ui| {
        if unbuilt {
            ui.label("Build to check collision and bot routes");
        }
        if issues.is_empty() {
            ui.label("No issues found");
        }
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for issue in issues {
                if ui.button(&issue.label).clicked() {
                    focus = Some((issue.selection, issue.position));
                }
            }
        });
        if ui.button("Check again").clicked() {
            check_again = true;
        }
    });
    editor.check_map = check_again;
    if let Some((selection, position)) = focus {
        editor.selection = selection.into_iter().collect();
        editor.trim_selection();
        if editor.selection.is_empty() {
            editor.camera.position = Vec3::from_array(position) - *editor.camera.transform().forward() * 128.0;
        } else {
            super::frame_selection(editor, catalog);
        }
    }
    if !open {
        editor.map_checks = None;
    }
}

fn run_action(editor: &mut Editor, action: FileAction, catalog: Option<&SandboxPropCatalog>, queue: &mut ConsoleQueue) {
    // Leaving the map loses edits not saved: ask first.
    if matches!(action, FileAction::Open(_) | FileAction::New(_) | FileAction::Quit) && editor.unsaved() && editor.confirm.is_none() {
        editor.confirm = Some(action);
        return;
    }
    editor.confirm = None;
    if std::mem::take(&mut editor.save_then)
        && let Err(e) = editor.write(None, catalog)
    {
        editor.status = e;
        return;
    }
    match action {
        FileAction::Save(target) => match editor.write(target, catalog) {
            Ok(name) => editor.status = format!("saved `{name}`"),
            Err(e) => editor.status = e,
        },
        FileAction::Build(target) => super::build(editor, target, catalog, queue),
        FileAction::PlayTest(how) => editor.start_playtest(catalog, how),
        FileAction::RestoreAutosave => {
            editor.autosave_offer = Some(false);
            editor.restore_autosave(queue);
        }
        FileAction::Quit => {
            diag::info!(Console, "editor: quit");
            queue.push_line("quit");
        }
        FileAction::RevertToSaved => {
            if !editor.unsaved() {
                editor.status = "nothing to revert: no unsaved changes".into();
                return;
            }
            // The file as saved; its autosave of what is thrown away goes too.
            if let Some(name) = editor.map.clone() {
                let _ = std::fs::remove_file(super::autosave_path(&name));
            }
            editor.autosave_offer = Some(false);
            queue.push_line("sandbox reload");
            editor.rebuild = 1;
            editor.status = "reverting to the saved file…".into();
        }
        FileAction::RestoreOriginal => {
            let Some(name) = editor.map.clone().filter(|n| assets::sandbox::in_place::zone_of(n).is_some()) else {
                editor.status = "only a map edited in place has an original to restore".into();
                return;
            };
            let path = layout::sandbox_map_path(&name);
            if !path.exists() {
                editor.status = "this map is already as it shipped".into();
                return;
            }
            if let Err(e) = std::fs::rename(&path, super::set_aside_path(&name)) {
                editor.status = format!("not restored: {e}");
                return;
            }
            let _ = std::fs::remove_file(super::autosave_path(&name));
            editor.autosave_offer = Some(false);
            queue.push_line("sandbox reload");
            editor.rebuild = 1;
            editor.status = "restoring the map as it shipped… (File → Bring back my edits undoes this)".into();
            diag::info!(Console, "editor: `{name}` restored to the original; edits kept as {}", super::set_aside_path(&name).display());
        }
        FileAction::BringBackEdits => {
            let Some(name) = editor.map.clone() else { return };
            let aside = super::set_aside_path(&name);
            let path = layout::sandbox_map_path(&name);
            if path.exists() {
                let _ = std::fs::copy(&path, path.with_extension("json.bak"));
            }
            match std::fs::rename(&aside, &path) {
                Ok(()) => {
                    queue.push_line("sandbox reload");
                    editor.rebuild = 1;
                    editor.status = "bringing back your edits…".into();
                }
                Err(e) => editor.status = format!("edits not brought back: {e}"),
            }
        }
        FileAction::Open(name) => {
            queue.push_line(&format!("sandbox map {}", layout::sandbox_zone_for_map(&name)));
            editor.status = format!("opening `{name}`…");
        }
        FileAction::New(new) if new.template == super::EDIT_TEMPLATE => {
            if new.retail.is_empty() {
                editor.status = "pick the MW2 map to edit".into();
                return;
            }
            let name = assets::sandbox::in_place::edits_name(&new.retail);
            if !layout::sandbox_map_path(&name).exists()
                && let Err(e) = layout::save(&name, &assets::sandbox::in_place::new_map(&new.retail))
            {
                editor.status = e;
                return;
            }
            queue.push_line(&format!("map {}", new.retail));
            editor.status = format!("opening `{}` to edit it…", new.retail);
        }
        FileAction::New(new) => {
            if !super::valid_name(&new.name) {
                editor.status = "map names are letters, digits and _".into();
                return;
            }
            if layout::sandbox_map_path(&new.name).exists() {
                editor.status = format!("`{}` already exists", new.name);
                return;
            }
            let mut map = match new.template {
                0 => layout::flatgrass(),
                super::RETAIL_TEMPLATE => {
                    if new.retail.is_empty() {
                        editor.status = "pick the MW2 map to copy".into();
                        return;
                    }
                    super::retail_copy(&new.name, &new.retail)
                }
                1 => {
                    let mut m = layout::flatgrass();
                    m.blocks.truncate(1);
                    m.props.clear();
                    m
                }
                _ => match editor.map.as_deref().map(layout::load) {
                    Some(Ok(mut m)) => {
                        m.blocks = editor.blocks.clone();
                        m.spawns = editor.spawns.clone();
                        if let Some(catalog) = catalog {
                            m.props = super::placed_props(&editor.props, catalog, &editor.prop_groups, &editor.prop_movers, &editor.prop_loose);
                        }
                        m
                    }
                    _ => layout::flatgrass(),
                },
            };
            map.title = new.name.clone();
            match layout::save(&new.name, &map) {
                Ok(_) => {
                    queue.push_line(&format!("sandbox map {}", layout::sandbox_zone_for_map(&new.name)));
                    editor.status = format!("created `{}`", new.name);
                }
                Err(e) => editor.status = e,
            }
        }
    }
}

fn menu_bar(ui: &mut Ui, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>, action: &mut Option<FileAction>) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("New map…").clicked() {
                editor.new_dialog = Some(NewMap::default());
            }
            ui.menu_button("Open", |ui| {
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    for name in layout::list_sandbox_maps() {
                        let current = editor.map.as_deref() == Some(name.as_str());
                        if ui.add(egui::Button::selectable(current, &name)).clicked() {
                            *action = Some(FileAction::Open(name));
                        }
                    }
                });
            });
            ui.separator();
            if ui.add(egui::Button::new("Save").shortcut_text("Ctrl+S")).clicked() {
                *action = Some(FileAction::Save(None));
            }
            if ui.button("Save As…").clicked() {
                editor.save_as = Some(format!("{}_copy", editor.map.as_deref().unwrap_or("map")));
            }
            if ui.add(egui::Button::new("Build").shortcut_text("Ctrl+B")).clicked() {
                *action = Some(FileAction::Build(None));
            }
            ui.separator();
            if ui.button("Export map pack").on_hover_text("This map and its picture as one .jmodmap file, to give someone (saves first)").clicked() {
                if let Err(e) = editor.write(None, catalog) {
                    editor.status = e;
                } else if let Some(name) = editor.map.clone() {
                    editor.status = match assets::sandbox::pack::export(&name) {
                        Ok(path) => {
                            let _ = std::process::Command::new("open").arg("-R").arg(&path).spawn();
                            format!("packed `{name}` to {}", path.display())
                        }
                        Err(e) => e,
                    };
                }
            }
            ui.menu_button("Import map pack", |ui| {
                let packs = assets::sandbox::pack::list_packs();
                if packs.is_empty() {
                    ui.label(egui::RichText::new("No packs: put .jmodmap files in the packs folder.").weak());
                }
                for pack in packs {
                    if ui.button(&pack).clicked() {
                        match assets::sandbox::pack::import(&pack) {
                            Ok(name) => *action = Some(FileAction::Open(name)),
                            Err(e) => editor.status = e,
                        }
                    }
                }
                ui.separator();
                if ui.button("Open the packs folder").clicked() {
                    let dir = assets::sandbox::pack::packs_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("open").arg(&dir).spawn();
                }
            });
            ui.separator();
            if editor.playtest.is_some() {
                if ui.add(egui::Button::new("Stop test / play").shortcut_text("F5")).clicked() {
                    editor.stop_playtest();
                }
            } else {
                if ui.add(egui::Button::new("Test (new window)").shortcut_text("F5")).clicked() {
                    *action = Some(FileAction::PlayTest(PlayHow::Test(None)));
                }
                if ui.add(egui::Button::new("Test from the camera").shortcut_text("Shift+F5")).clicked() {
                    *action = Some(FileAction::PlayTest(PlayHow::Test(Some(camera_spot(editor)))));
                }
                if ui.button(format!("Play as {} (new window)", PLAY_MODES[editor.play_mode].0)).clicked() {
                    *action = Some(FileAction::PlayTest(PlayHow::Play));
                }
            }
            if ui.button("Play here (closes the editor)").clicked() {
                editor.play_after_build = true;
                *action = Some(FileAction::Build(None));
            }
            if ui.add(egui::Button::new("Close editor").shortcut_text("F6")).clicked() {
                editor.active = false;
            }
            ui.separator();
            if ui
                .add_enabled(editor.unsaved(), egui::Button::new("Revert to saved"))
                .on_hover_text("Throws away every change since the last save and loads the saved file again")
                .clicked()
            {
                editor.sure = Some(FileAction::RevertToSaved);
            }
            let in_place = editor.map.as_deref().and_then(assets::sandbox::in_place::zone_of).is_some();
            if in_place {
                if ui
                    .button("Restore the original map")
                    .on_hover_text("Sets your edits to this map aside (kept as a backup) so it loads as it shipped")
                    .clicked()
                {
                    editor.sure = Some(FileAction::RestoreOriginal);
                }
                if editor.map.as_deref().is_some_and(|n| super::set_aside_path(n).exists())
                    && ui.button("Bring back my edits").on_hover_text("Undoes Restore the original map").clicked()
                {
                    *action = Some(FileAction::BringBackEdits);
                }
            }
            if ui.button("Quit").on_hover_text("Leaves the game; asks first when there are unsaved changes").clicked() {
                *action = Some(FileAction::Quit);
            }
        });
        ui.menu_button("Edit", |ui| {
            if ui.add_enabled(editor.can_undo(), egui::Button::new("Undo").shortcut_text("Ctrl+Z")).clicked() {
                editor.undo();
            }
            if ui.add_enabled(editor.can_redo(), egui::Button::new("Redo").shortcut_text("Ctrl+Shift+Z")).clicked() {
                editor.redo();
            }
            if ui.add(egui::Button::new("History…").shortcut_text("Ctrl+H")).clicked() {
                editor.show_history = !editor.show_history;
            }
            ui.separator();
            let any = !editor.selection.is_empty();
            if ui.add_enabled(any, egui::Button::new("Cut").shortcut_text("Ctrl+X")).clicked() && editor.copy_selection(catalog) {
                editor.delete_selection();
            }
            if ui.add_enabled(any, egui::Button::new("Copy").shortcut_text("Ctrl+C")).clicked() {
                editor.copy_selection(catalog);
            }
            if ui.add_enabled(editor.clipboard.is_some(), egui::Button::new("Paste").shortcut_text("Ctrl+V")).clicked() {
                let at = editor.camera.position + *editor.camera.transform().forward() * 384.0;
                editor.paste(at);
            }
            if ui.add_enabled(any, egui::Button::new("Duplicate").shortcut_text("Ctrl+D")).clicked() {
                editor.duplicate_selection();
            }
            if ui.add_enabled(any, egui::Button::new("Delete").shortcut_text("Del")).clicked() {
                editor.delete_selection();
            }
            if ui.add_enabled(any, egui::Button::new("Save selection as prefab…")).clicked() {
                editor.prefab_name = Some(String::new());
            }
            ui.separator();
            ui.add_enabled_ui(any, |ui| {
                ui.menu_button("Arrange", |ui| arrange_ui(ui, editor, catalog));
            });
            if ui.add_enabled(any, egui::Button::new("Group…").shortcut_text("Ctrl+G")).clicked() {
                editor.group_name = Some(String::new());
            }
            if ui.add_enabled(any, egui::Button::new("Ungroup").shortcut_text("Ctrl+Shift+G")).clicked() {
                editor.set_group("");
            }
            if ui.add_enabled(any, egui::Button::new("Lock (can't click in the view)").shortcut_text("Ctrl+L")).clicked() {
                lock_selection(editor);
            }
            if ui.add_enabled(!editor.locked.is_empty(), egui::Button::new("Unlock all").shortcut_text("Ctrl+Shift+L")).clicked() {
                editor.locked.clear();
            }
            ui.separator();
            if ui.add(egui::Button::new("Select all").shortcut_text("Ctrl+A")).clicked() {
                select_all(editor);
            }
            if ui.add(egui::Button::new("Deselect").shortcut_text("Esc")).clicked() {
                editor.selection.clear();
            }
        });
        ui.menu_button("Create", |ui| {
            if ui.button("Block").clicked() {
                editor.new_ramp = 0;
                editor.new_shape = None;
                editor.placing = Some(Placing::Block);
            }
            if ui.button("Ramp").clicked() {
                if editor.new_ramp == 0 {
                    editor.new_ramp = 1;
                }
                editor.new_shape = None;
                editor.placing = Some(Placing::Block);
            }
            for shape in Shape::ALL {
                if ui.button(shape.label()).clicked() {
                    editor.new_shape = Some(shape);
                    editor.placing = Some(Placing::Block);
                }
            }
            if ui.button("Spawn point").clicked() {
                editor.placing = Some(Placing::Spawn);
            }
            ui.separator();
            for kind in GAMEPLAY_KINDS {
                if ui.button(kind.label()).clicked() {
                    editor.placing = Some(Placing::Marker(kind));
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("Props: pick one in the asset browser").weak());
        });
        ui.menu_button("View", |ui| {
            if ui.button("Map Check…").clicked() {
                editor.check_map = true;
                ui.close();
            }
            ui.checkbox(&mut editor.show_outlines, "Block outlines");
            ui.label(egui::RichText::new("Draw the map").weak().small());
            for mode in super::ViewMode::ALL {
                ui.radio_value(&mut editor.view_mode, mode, mode.label());
            }
            ui.checkbox(&mut editor.show_collision, "Collision").on_hover_text(
                "The map's collision brushes near the camera: solid grey, player clip magenta, shot clip orange, water blue, glass cyan",
            );
            ui.separator();
            ui.checkbox(&mut editor.show_spawns, "Spawn points");
            ui.checkbox(&mut editor.show_bot_paths, "Bot paths").on_hover_text(
                "Where bots can walk (green), drop (yellow) and jump on your Bot links (blue), near the camera. Updates after Build.",
            );
            ui.checkbox(&mut editor.orbit_mode, "Right mouse orbits the selection");
            ui.checkbox(&mut editor.autosave_on, "Autosave unsaved work every minute");
            ui.checkbox(&mut editor.editor_sound, "Sound in the editor");
            ui.checkbox(&mut editor.test_sound, "Sound in Test / Play windows");
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Field of view");
                ui.add(egui::Slider::new(&mut editor.fov, 30.0..=130.0).suffix("°"));
            });
            ui.horizontal(|ui| {
                ui.label("Ambience");
                ui.add(egui::Slider::new(&mut editor.ambience, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
            });
            if ui.add(egui::Button::new("Frame selection").shortcut_text("F")).clicked() {
                super::frame_selection(editor, catalog);
            }
            if ui.add(egui::Button::new(if editor.measuring { "Stop measuring" } else { "Measure" }).shortcut_text("M")).on_hover_text("Click two points to see how far apart they are, across and up").clicked() {
                editor.measuring = !editor.measuring;
                editor.measure = (None, None);
            }
            if ui.add(egui::Button::new("Top view").shortcut_text("T")).clicked() {
                top_view(editor, catalog);
            }
            if ui.button("Use this view as the map's picture").on_hover_text("Shown beside the map in the launcher").clicked() {
                map_picture(editor);
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("Controls").clicked() {
                editor.show_help = true;
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if editor.autosave_offer.is_none() {
                editor.autosave_offer = Some(editor.newer_autosave().is_some());
            }
            let name = editor.map.as_deref().unwrap_or("(no map)");
            let mut marks = String::new();
            if editor.unsaved() {
                marks.push_str(" • unsaved");
            }
            if editor.unbuilt() {
                marks.push_str(" • not built");
            }
            if let Some(n) = editor.lan_players {
                marks.push_str(&format!(" • hosting on LAN, {} watching", n.saturating_sub(1)));
            }
            ui.label(egui::RichText::new(format!("{name}{marks}")).strong());
            if editor.autosave_offer == Some(true) {
                if ui.small_button("dismiss").clicked() {
                    editor.autosave_offer = Some(false);
                }
                if ui
                    .button(egui::RichText::new("⚠ Restore autosave").color(UNBUILT))
                    .on_hover_text("This map has unsaved work from an earlier session (it may have closed before saving). Restoring puts it in the map's file; the file as it was goes to .bak.")
                    .clicked()
                {
                    *action = Some(FileAction::RestoreAutosave);
                }
            }
        });
    });
}

fn tool_bar(ui: &mut Ui, editor: &mut Editor, action: &mut Option<FileAction>) {
    ui.horizontal(|ui| {
        for (tool, label, key) in [
            (Tool::Select, "Select", "Q"),
            (Tool::Move, "Move", "W"),
            (Tool::Rotate, "Rotate", "E"),
            (Tool::Scale, "Scale", "R"),
        ] {
            if ui
                .add(egui::Button::selectable(editor.tool == tool, label))
                .on_hover_text(format!("{label} ({key})"))
                .clicked()
            {
                editor.tool = tool;
            }
        }
        ui.separator();
        ui.checkbox(&mut editor.snap, "Snap");
        ui.add_enabled_ui(editor.snap, |ui| {
            egui::ComboBox::from_id_salt("grid")
                .width(70.0)
                .selected_text(format!("{} u", GRIDS[editor.grid]))
                .show_ui(ui, |ui| {
                    for (i, g) in GRIDS.iter().enumerate() {
                        ui.selectable_value(&mut editor.grid, i, format!("{g} u"));
                    }
                })
                .response
                .on_hover_text("Grid ([ and ])");
            egui::ComboBox::from_id_salt("angle")
                .width(60.0)
                .selected_text(format!("{}°", ANGLE_STEPS[editor.angle_step]))
                .show_ui(ui, |ui| {
                    for (i, a) in ANGLE_STEPS.iter().enumerate() {
                        ui.selectable_value(&mut editor.angle_step, i, format!("{a}°"));
                    }
                })
                .response
                .on_hover_text("Rotation step");
        });
        ui.separator();
        ui.label("Camera");
        ui.add(egui::DragValue::new(&mut editor.camera.speed).range(50.0..=8000.0).speed(10.0).suffix(" u/s"))
            .on_hover_text("Fly speed (wheel while flying)");
        ui.add(egui::DragValue::new(&mut editor.fov).range(30.0..=130.0).speed(0.5).prefix("FOV ").suffix("°"))
            .on_hover_text("Field of view (horizontal)");
        ui.add(egui::Button::selectable(editor.orbit_mode, "Orbit"))
            .on_hover_text("Right mouse orbits the selection instead of flying (Alt + left drag always orbits)")
            .clicked()
            .then(|| editor.orbit_mode = !editor.orbit_mode);
        if ui
            .add(egui::Button::selectable(!editor.editor_sound, if editor.editor_sound { "🔊" } else { "🔇" }))
            .on_hover_text("Editor sound on / off (the map's ambience; match sounds are always off while editing)")
            .clicked()
        {
            editor.editor_sound = !editor.editor_sound;
        }
        ui.add_enabled(editor.editor_sound, egui::Slider::new(&mut editor.ambience, 0.0..=1.0).show_value(false))
            .on_hover_text("Map ambience volume");
        ui.separator();
        if let Some(placing) = &editor.placing {
            let what = match placing {
                Placing::Prop(_) => "prop".to_owned(),
                Placing::Block => "block".to_owned(),
                Placing::Spawn => "spawn".to_owned(),
                Placing::Marker(kind) => kind.label().to_ascii_lowercase(),
                Placing::Prefab(name) => format!("prefab `{name}`"),
                Placing::Library(name) => format!("`{name}` (from another map: placing it saves and builds)"),
            };
            ui.label(egui::RichText::new(format!("Placing {what} — click the scene, Esc cancels")).color(GHOST));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if editor.playtest.is_some() {
                if ui.button("■ Stop").on_hover_text("Close the test window (F5)").clicked() {
                    editor.stop_playtest();
                }
            } else {
                ui.add(egui::DragValue::new(&mut editor.play_bots).range(0..=17).prefix("bots "))
                    .on_hover_text("Bots Play adds");
                egui::ComboBox::from_id_salt("play_mode")
                    .width(120.0)
                    .selected_text(PLAY_MODES[editor.play_mode].0)
                    .show_ui(ui, |ui| {
                        for (i, (name, _)) in PLAY_MODES.iter().enumerate() {
                            ui.selectable_value(&mut editor.play_mode, i, *name);
                        }
                    })
                    .response
                    .on_hover_text("The mode Play plays");
                if ui.button("▶ Play").on_hover_text("Play the draft in a new window with this mode and bots").clicked() {
                    *action = Some(FileAction::PlayTest(PlayHow::Play));
                }
                if ui
                    .button("▶ Test")
                    .on_hover_text("Test the draft in a new window (F5; Shift+F5 from the camera)")
                    .clicked()
                {
                    *action = Some(FileAction::PlayTest(PlayHow::Test(None)));
                }
            }
            let build = egui::Button::new("⟳ Build").fill(if editor.unbuilt() { Color32::from_rgb(140, 80, 20) } else { Color32::TRANSPARENT });
            if ui.add(build).on_hover_text("Save and rebuild the world now (Ctrl+B)").clicked() {
                *action = Some(FileAction::Build(None));
            }

            if ui.button("💾 Save").on_hover_text("Ctrl+S").clicked() {
                *action = Some(FileAction::Save(None));
            }
        });
    });
}

fn status_bar(ui: &mut Ui, editor: &Editor) {
    ui.horizontal_centered(|ui| {
        let p = editor.camera.position;
        ui.label(format!(
            "{} blocks · {} props · {} spawns · {} gameplay   |   {} selected   |   camera {:.0} {:.0} {:.0}",
            editor.blocks.len(),
            editor.props.len(),
            editor.spawns.len(),
            editor.markers.len(),
            editor.selection.len(),
            p.x,
            p.y,
            p.z
        ));
        ui.separator();
        ui.label(egui::RichText::new(&editor.status).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new("Right mouse: fly · F1: controls").weak());
        });
    });
}

fn block_label(i: usize, b: &Block) -> String {
    let size = [0, 1, 2].map(|a| b.max[a] - b.min[a]);
    let kind = if b.ladder {
        "Ladder"
    } else if let Some(shape) = b.shape {
        shape.label()
    } else if b.ramp.is_some() {
        "Ramp"
    } else {
        "Block"
    };
    format!("{kind} {i} · {} · {:.0}×{:.0}×{:.0}", b.look, size[0], size[1], size[2])
}

pub(crate) fn prop_name(catalog: Option<&SandboxPropCatalog>, def: u16) -> String {
    catalog
        .and_then(|c| c.0.get(usize::from(def)))
        .map_or_else(|| format!("prop {def}"), |d| d.name.clone())
}

/// A map model's name, or for a piece of map geometry, what it is.
fn host_label(editor: &Editor, i: usize) -> String {
    let Some(model) = editor.host.get(i) else { return String::new() };
    if model.kind != assets::sandbox::layout::HostModelKind::World {
        return model.model.clone();
    }
    let faces = editor.world_objects.get(&i).map_or(0, |o| o.faces.len());
    let size: Vec<String> = (0..3).map(|a| format!("{:.0}", model.maxs[a] - model.mins[a])).collect();
    format!("Geometry #{} ({faces} faces, {})", model.index, size.join("×"))
}

fn toggle(editor: &mut Editor, sel: Sel, add: bool) {
    if add {
        if let Some(i) = editor.selection.iter().position(|s| *s == sel) {
            editor.selection.remove(i);
        } else {
            editor.selection.push(sel);
        }
    } else {
        editor.selection = vec![sel];
    }
}

/// One outliner row of a grouped list.
struct Row {
    sel: Sel,
    /// The asset (model name) it is an instance of.
    model: String,
    label: String,
    hidden: bool,
    edited: bool,
    /// The heading it goes under (a type, or an area of the map).
    heading: String,
}

/// What a click in a grouped list chose: one row (and whether it was a
/// double click), or every instance of an asset.
enum Picked {
    One(Sel, bool),
    All(Vec<Sel>),
}

/// Rows grouped by heading, then by asset: an asset with one instance is one
/// row; more make a group whose header selects them all.
fn grouped(ui: &mut Ui, salt: &str, rows: Vec<Row>, selection: &[Sel], locked: &std::collections::HashSet<Sel>, open: bool, picked: &mut Option<Picked>) {
    use std::collections::BTreeMap;
    let mut tree: BTreeMap<String, BTreeMap<String, Vec<Row>>> = BTreeMap::new();
    for row in rows {
        tree.entry(row.heading.clone()).or_default().entry(row.model.clone()).or_default().push(row);
    }
    let row_ui = |ui: &mut Ui, row: &Row, text: String, picked: &mut Option<Picked>| {
        let text = if locked.contains(&row.sel) { format!("🔒 {text}") } else { text };
        let mut text = egui::RichText::new(text);
        if row.hidden {
            text = text.weak().strikethrough();
        } else if row.edited {
            text = text.color(UNBUILT);
        }
        let r = ui.add(egui::Button::selectable(selection.contains(&row.sel), text)).on_hover_text(&row.model);
        if r.clicked() || r.double_clicked() {
            *picked = Some(Picked::One(row.sel, r.double_clicked()));
        }
    };
    for (heading, assets) in tree {
        let count: usize = assets.values().map(Vec::len).sum();
        let id = ui.make_persistent_id((salt, &heading));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open)
            .show_header(ui, |ui| {
                let all: Vec<Sel> = assets.values().flatten().map(|r| r.sel).collect();
                let r = ui.add(egui::Button::selectable(false, format!("{heading} ({count})")).frame(false));
                if r.double_clicked() {
                    *picked = Some(Picked::All(all));
                }
                r.on_hover_text("Double-click to select them all");
            })
            .body(|ui| {
                for (model, instances) in assets {
                    let name = crate::sandbox_menu::prop_label(&model);
                    if instances.len() == 1 {
                        row_ui(ui, &instances[0], name, picked);
                        continue;
                    }
                    let all_selected = instances.iter().all(|r| selection.contains(&r.sel));
                    let id = ui.make_persistent_id((salt, &heading, &model));
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                        .show_header(ui, |ui| {
                            let mut text = egui::RichText::new(format!("{name} ×{}", instances.len()));
                            if instances.iter().any(|r| r.edited) {
                                text = text.color(UNBUILT);
                            }
                            let r = ui
                                .add(egui::Button::selectable(all_selected, text))
                                .on_hover_text(format!("{model}: click to select all {}", instances.len()));
                            if r.clicked() {
                                *picked = Some(Picked::All(instances.iter().map(|r| r.sel).collect()));
                            }
                        })
                        .body(|ui| {
                            for row in &instances {
                                row_ui(ui, row, row.label.clone(), picked);
                            }
                        });
                }
            });
    }
}

/// An area of the map by a 2048-unit grid: a letter west to east, a number
/// south to north (relative to the map's middle).
fn area_name(p: [f32; 3]) -> String {
    const AREA: f32 = 2048.0;
    let col = ((p[0] / AREA).floor() as i32 + 13).clamp(0, 25) as u8;
    let row = (p[1] / AREA).floor() as i32 + 10;
    format!("Area {}{}", (b'A' + col) as char, row)
}

/// A row's text for one of the editor's own pieces.
fn piece_label(editor: &Editor, catalog: Option<&SandboxPropCatalog>, sel: Sel) -> String {
    let text = match sel {
        Sel::Block(i) => editor.blocks.get(i).map(|b| block_label(i, b)).unwrap_or_default(),
        Sel::Marker(i) => editor.markers.get(i).map(Marker::name).unwrap_or_default(),
        Sel::Spawn(i) => editor.spawns.get(i).map(|s| format!("Spawn {i} · {}", s.team.label())).unwrap_or_default(),
        Sel::Prop(id) => editor
            .props
            .iter()
            .find(|p| p.id == id)
            .map(|p| crate::sandbox_menu::prop_label(&prop_name(catalog, p.def)))
            .unwrap_or_default(),
        Sel::Host(i) => host_label(editor, i),
    };
    if editor.locked.contains(&sel) { format!("🔒 {text}") } else { text }
}

fn outliner(ui: &mut Ui, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    ui.heading("Outliner");
    if let Some(zone) = editor.map.as_deref().and_then(assets::sandbox::in_place::zone_of) {
        ui.label(egui::RichText::new(format!("Editing {zone} itself — every mode")).color(UNBUILT))
            .on_hover_text("Changes to the map's own models and geometry, and pieces added to it, saved as their own file and loaded whenever this map is played. Flags or bomb sites placed here replace the map's own; added spawns join its spawns. Blocks make the map load rebuilt whole, like a Sandbox copy of it.");
    }
    ui.add(egui::TextEdit::singleline(&mut editor.outliner_search).hint_text("Search"));
    ui.horizontal(|ui| {
        ui.label("Map models by");
        ui.selectable_value(&mut editor.outliner_by_area, false, "type");
        ui.selectable_value(&mut editor.outliner_by_area, true, "area");
        ui.checkbox(&mut editor.outliner_edited, "edited only").on_hover_text("List only the map models and geometry that were changed");
    });
    ui.separator();
    let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
    let search = editor.outliner_search.to_ascii_lowercase();
    let matches = |text: &str| search.is_empty() || text.to_ascii_lowercase().contains(&search);
    let mut picked: Option<Picked> = None;
    let mut frame_it = false;
    let simple_row = |ui: &mut Ui, editor: &Editor, sel: Sel, label: String, picked: &mut Option<Picked>, frame_it: &mut bool| {
        let r = ui.add(egui::Button::selectable(editor.selection.contains(&sel), label));
        if r.clicked() {
            *picked = Some(Picked::One(sel, false));
        }
        if r.double_clicked() {
            *frame_it = true;
        }
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        // Folders the editor's own pieces were grouped into.
        let mut folders: std::collections::BTreeMap<String, Vec<Sel>> = std::collections::BTreeMap::new();
        let own: Vec<Sel> = (0..editor.blocks.len())
            .map(Sel::Block)
            .chain((0..editor.markers.len()).map(Sel::Marker))
            .chain(editor.props.iter().map(|p| Sel::Prop(p.id)))
            .collect();
        for &sel in &own {
            if let Some(group) = editor.group_of(sel) {
                folders.entry(group.to_owned()).or_default().push(sel);
            }
        }
        if !folders.is_empty() {
            egui::CollapsingHeader::new(format!("📁 Groups ({})", folders.len())).default_open(true).show(ui, |ui| {
                for (name, members) in &folders {
                    let id = ui.make_persistent_id(("folder", name));
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                        .show_header(ui, |ui| {
                            let all_selected = members.iter().all(|s| editor.selection.contains(s));
                            let r = ui.add(egui::Button::selectable(all_selected, format!("📁 {name} ({})", members.len())));
                            if r.clicked() {
                                picked = Some(Picked::All(members.clone()));
                            }
                            if r.double_clicked() {
                                frame_it = true;
                            }
                        })
                        .body(|ui| {
                            for &sel in members {
                                let label = piece_label(editor, catalog, sel);
                                if matches(&label) {
                                    simple_row(ui, editor, sel, label, &mut picked, &mut frame_it);
                                }
                            }
                        });
                }
            });
        }
        let loose = |sel: &Sel| editor.group_of(*sel).is_none();
        let gameplay: Vec<Sel> = (0..editor.markers.len())
            .map(Sel::Marker)
            .filter(|s| loose(s) && !matches!(editor.markers[match s { Sel::Marker(i) => *i, _ => 0 }], Marker::Light(_)))
            .collect();
        let lights: Vec<Sel> = (0..editor.markers.len())
            .map(Sel::Marker)
            .filter(|s| loose(s) && matches!(editor.markers[match s { Sel::Marker(i) => *i, _ => 0 }], Marker::Light(_)))
            .collect();
        for (title, sels, open) in [("Gameplay", gameplay, true), ("Lights", lights, true)] {
            if sels.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(format!("{title} ({})", sels.len())).default_open(open).show(ui, |ui| {
                for sel in sels {
                    let label = piece_label(editor, catalog, sel);
                    if matches(&label) {
                        simple_row(ui, editor, sel, label, &mut picked, &mut frame_it);
                    }
                }
            });
        }
        egui::CollapsingHeader::new(format!("Spawns ({})", editor.spawns.len())).default_open(false).show(ui, |ui| {
            for i in 0..editor.spawns.len() {
                let label = piece_label(editor, catalog, Sel::Spawn(i));
                if matches(&label) {
                    simple_row(ui, editor, Sel::Spawn(i), label, &mut picked, &mut frame_it);
                }
            }
        });
        let blocks: Vec<usize> = (0..editor.blocks.len()).filter(|&i| loose(&Sel::Block(i))).collect();
        egui::CollapsingHeader::new(format!("Blocks ({})", blocks.len())).default_open(true).show(ui, |ui| {
            for i in blocks {
                let label = piece_label(editor, catalog, Sel::Block(i));
                if matches(&label) {
                    simple_row(ui, editor, Sel::Block(i), label, &mut picked, &mut frame_it);
                }
            }
        });
        let props: Vec<Row> = editor
            .props
            .iter()
            .filter(|p| loose(&Sel::Prop(p.id)))
            .map(|p| {
                let model = prop_name(catalog, p.def);
                let heading = crate::sandbox_menu::prop_category(&model).to_owned();
                Row { sel: Sel::Prop(p.id), model, label: format!("#{}", p.id), hidden: false, edited: false, heading }
            })
            .filter(|r| matches(&r.model) || matches(&r.label))
            .collect();
        egui::CollapsingHeader::new(format!("Props ({})", props.len())).default_open(true).show(ui, |ui| {
            grouped(ui, "props", props, &editor.selection, &editor.locked, !search.is_empty(), &mut picked);
        });
        if !editor.host.is_empty() {
            let models = editor.host_models.min(editor.host.len());
            // World pieces are listed once edited or selected (any wall can
            // be one, so listing them all would list the whole map).
            let pieces: Vec<(usize, String, bool)> = (models..editor.host.len())
                .filter(|&i| editor.host_edit(i).is_some() || editor.selection.contains(&Sel::Host(i)))
                .map(|i| (i, piece_label(editor, catalog, Sel::Host(i)), editor.host_hidden(i)))
                .filter(|(_, name, _)| matches(name))
                .collect();
            if !pieces.is_empty() {
                egui::CollapsingHeader::new(format!("Map geometry ({})", pieces.len())).default_open(true).show(ui, |ui| {
                    for (i, name, hidden) in pieces {
                        let selected = editor.selection.contains(&Sel::Host(i));
                        let mut text = egui::RichText::new(name);
                        if hidden {
                            text = text.weak().strikethrough();
                        } else if editor.host_edit(i).is_some() {
                            text = text.color(UNBUILT);
                        }
                        let r = ui.add(egui::Button::selectable(selected, text));
                        if r.clicked() {
                            picked = Some(Picked::One(Sel::Host(i), false));
                        }
                        if r.double_clicked() {
                            frame_it = true;
                        }
                    }
                });
            }
            let by_area = editor.outliner_by_area;
            let rows: Vec<Row> = (0..models)
                .map(|i| {
                    let model = editor.host[i].model.clone();
                    let heading = if by_area {
                        area_name(editor.host_pose(i).0)
                    } else {
                        crate::sandbox_menu::prop_category(&model).to_owned()
                    };
                    Row {
                        sel: Sel::Host(i),
                        label: format!("#{}", editor.host[i].index),
                        hidden: editor.host_hidden(i),
                        edited: editor.host_edit(i).is_some(),
                        model,
                        heading,
                    }
                })
                .filter(|r| matches(&r.model) && (editor.show_hidden || !r.hidden) && (!editor.outliner_edited || r.edited))
                .collect();
            let edited = editor.host_edits.iter().filter(|e| e.kind != assets::sandbox::layout::HostModelKind::World).count();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("Map models ({models}, {edited} edited)")).strong());
                ui.checkbox(&mut editor.show_hidden, "hidden ones");
            });
            grouped(ui, if by_area { "areas" } else { "models" }, rows, &editor.selection, &editor.locked, !search.is_empty(), &mut picked);
        }
    });
    match picked {
        Some(Picked::One(sel, double)) => {
            toggle(editor, sel, add);
            frame_it |= double;
        }
        Some(Picked::All(sels)) => {
            if !add {
                editor.selection.clear();
            }
            for sel in sels {
                if !editor.selection.contains(&sel) {
                    editor.selection.push(sel);
                }
            }
        }
        None => {}
    }
    if frame_it {
        super::frame_selection(editor, catalog);
    }
}

/// A row of three numbers.
fn vec3_row(ui: &mut Ui, label: &str, v: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new(label));
        for (a, name) in ["X", "Y", "Z"].iter().enumerate() {
            ui.label(egui::RichText::new(*name).color(view::AXIS_COLOURS[a]));
            changed |= ui.add(egui::DragValue::new(&mut v[a]).speed(speed).max_decimals(1)).changed();
        }
    });
    changed
}

fn inspector(ui: &mut Ui, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    ui.heading("Inspector");
    ui.separator();
    match editor.selection.as_slice() {
        [] => {
            ui.label(egui::RichText::new("Nothing selected.").weak());
            ui.add_space(8.0);
            ui.label("New blocks");
            new_block_settings(ui, editor);
            ui.add_space(8.0);
            ui.label("Gameplay");
            ui.label(egui::RichText::new(markers::modes_line(&editor.markers)).weak().small());
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Pickups"));
                weapon_combo(ui, "new_weapon", &mut editor.new_weapon);
            });
            ui.add_space(8.0);
            ui.label("Match rules");
            let mut settings = editor.settings.clone();
            ui.horizontal(|ui| {
                let mut on = settings.score_limit.is_some();
                ui.checkbox(&mut on, "Score limit");
                if on {
                    let mut v = settings.score_limit.unwrap_or(30);
                    ui.add(egui::DragValue::new(&mut v).range(1..=10_000));
                    settings.score_limit = Some(v);
                } else {
                    settings.score_limit = None;
                }
            });
            ui.horizontal(|ui| {
                let mut on = settings.time_limit.is_some();
                ui.checkbox(&mut on, "Time limit");
                if on {
                    let mut v = settings.time_limit.unwrap_or(10.0);
                    ui.add(egui::DragValue::new(&mut v).speed(0.5).range(0.5..=120.0).suffix(" min"));
                    settings.time_limit = Some(v);
                } else {
                    settings.time_limit = None;
                }
            });
            for (label, slot, salt) in [("Primary", 0, "rule_primary"), ("Secondary", 1, "rule_secondary")] {
                ui.horizontal(|ui| {
                    let gun = if slot == 0 { &mut settings.primary } else { &mut settings.secondary };
                    let mut on = gun.is_some();
                    ui.checkbox(&mut on, label).on_hover_text("Everyone starts with this instead of their class's");
                    if on {
                        let mut name = gun.clone().unwrap_or_else(|| markers::PICKUP_WEAPONS[if slot == 0 { 0 } else { 35 }].to_owned());
                        weapon_combo(ui, salt, &mut name);
                        *gun = Some(name);
                    } else {
                        *gun = None;
                    }
                });
            }
            ui.label(egui::RichText::new("For this map in every mode but Sandbox; unticked, each mode's own. Demolition and S&D keep their round clock. Starting guns apply in every mode.").weak().small());
            if settings != editor.settings {
                editor.change();
                editor.settings = settings;
            }
        }
        [Sel::Block(i)] => {
            let i = *i;
            let Some(mut block) = editor.blocks.get(i).cloned() else { return };
            ui.label(egui::RichText::new(block_label(i, &block)).strong());
            if !editor.built.contains(&block) {
                ui.label(egui::RichText::new("Not built yet — Build to make it solid").color(UNBUILT));
            }
            ui.add_space(4.0);
            let mut centre: [f32; 3] = std::array::from_fn(|a| (block.min[a] + block.max[a]) * 0.5);
            let mut size: [f32; 3] = std::array::from_fn(|a| block.max[a] - block.min[a]);
            let mut changed = false;
            if vec3_row(ui, "Position", &mut centre, 1.0) {
                changed = true;
            }
            if vec3_row(ui, "Size", &mut size, 1.0) {
                changed = true;
            }
            if changed {
                for a in 0..3 {
                    let s = size[a].max(1.0);
                    block.min[a] = centre[a] - s * 0.5;
                    block.max[a] = centre[a] + s * 0.5;
                }
            }
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Look"));
                egui::ComboBox::from_id_salt("block_look").selected_text(&block.look).show_ui(ui, |ui| {
                    for look in LOOKS {
                        if ui.selectable_label(block.look == *look, *look).clicked() {
                            block.look = (*look).to_owned();
                            changed = true;
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new(""));
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut block.look).hint_text("any host material").desired_width(170.0))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Ramp"));
                let current = RAMPS.iter().position(|r| r.map(str::to_owned) == block.ramp).unwrap_or(0);
                egui::ComboBox::from_id_salt("block_ramp").selected_text(ramp_label(current)).show_ui(ui, |ui| {
                    for (k, ramp) in RAMPS.iter().enumerate() {
                        if ui.selectable_label(current == k, ramp_label(k)).clicked() {
                            block.ramp = ramp.map(str::to_owned);
                            changed = true;
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Shape"));
                egui::ComboBox::from_id_salt("block_shape")
                    .selected_text(block.shape.map_or("Box / ramp", Shape::label))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(block.shape.is_none(), "Box / ramp").clicked() {
                            block.shape = None;
                            changed = true;
                        }
                        for shape in Shape::ALL {
                            if ui.selectable_label(block.shape == Some(shape), shape.label()).clicked() {
                                block.shape = Some(shape);
                                changed = true;
                            }
                        }
                    });
            });
            if block.shape == Some(Shape::Stairs) {
                ui.label(egui::RichText::new("Stairs climb toward the Ramp side (+X when none), in 16-unit steps.").weak().small());
            }
            if block.shape == Some(Shape::Terrain) {
                changed |= terrain_ui(ui, editor, &mut block);
            } else if editor.sculpt.is_some() && editor.selection.len() == 1 {
                editor.sculpt = None;
            }
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Tint"));
                let mut on = block.tint.is_some();
                if ui.checkbox(&mut on, "").on_hover_text("Colour the block's look").changed() {
                    block.tint = on.then_some([1.0, 0.6, 0.6]);
                    changed = true;
                }
                if let Some(tint) = block.tint.as_mut() {
                    changed |= ui.color_edit_button_rgb(tint).changed();
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Tex scale"));
                let mut scale = block.texture_scale.unwrap_or(1.0);
                if ui.add(egui::DragValue::new(&mut scale).speed(0.02).range(0.05..=64.0).suffix("×")).changed() {
                    block.texture_scale = (scale != 1.0).then_some(scale);
                    changed = true;
                }
            });
            egui::CollapsingHeader::new("Side looks").default_open(!block.sides.is_empty()).show(ui, |ui| {
                for side in SIDES {
                    ui.horizontal(|ui| {
                        ui.add_sized([50.0, 18.0], egui::Label::new(side));
                        let current = block.sides.get(side).cloned().unwrap_or_default();
                        egui::ComboBox::from_id_salt(("side_look", side))
                            .selected_text(if current.is_empty() { "(block's)" } else { current.as_str() })
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(current.is_empty(), "(block's)").clicked() {
                                    block.sides.remove(side);
                                    changed = true;
                                }
                                for look in LOOKS {
                                    if ui.selectable_label(current == *look, *look).clicked() {
                                        block.sides.insert(side.to_owned(), (*look).to_owned());
                                        changed = true;
                                    }
                                }
                            });
                    });
                }
            });
            changed |= ui.checkbox(&mut block.ghost, "Not solid (drawn only)").changed();
            changed |= ui
                .checkbox(&mut block.ladder, "Ladder (climbable sides)")
                .on_hover_text("Players climb its sides like a ladder. Thin blocks work best.")
                .changed();
            if changed && editor.blocks.get(i) != Some(&block) {
                editor.change();
                editor.blocks[i] = block;
            }
            ui.add_space(6.0);
            egui::CollapsingHeader::new("Arrange").default_open(false).show(ui, |ui| arrange_ui(ui, editor, catalog));
            ui.add_space(8.0);
            selection_buttons(ui, editor);
        }
        [Sel::Spawn(i)] => {
            let i = *i;
            let Some(mut spawn) = editor.spawns.get(i).cloned() else { return };
            ui.label(egui::RichText::new(format!("Spawn {i}")).strong());
            let mut changed = vec3_row(ui, "Position", &mut spawn.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Facing"));
                changed |= ui.add(egui::DragValue::new(&mut spawn.yaw).speed(1.0).suffix("°")).changed();
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Team"));
                egui::ComboBox::from_id_salt("spawn_team").selected_text(spawn.team.label()).show_ui(ui, |ui| {
                    for team in SpawnTeam::ALL {
                        if ui.selectable_label(spawn.team == team, team.label()).clicked() {
                            spawn.team = team;
                            changed = true;
                        }
                    }
                });
            });
            ui.label(
                egui::RichText::new("Team modes start each team at its own spawns; spawns for both teams are shared out.")
                    .weak()
                    .small(),
            );
            if changed {
                editor.change();
                editor.spawns[i] = spawn;
            }
            ui.add_space(8.0);
            selection_buttons(ui, editor);
        }
        [Sel::Marker(i)] => {
            let i = *i;
            marker_inspector(ui, editor, i);
            ui.add_space(8.0);
            selection_buttons(ui, editor);
        }
        [Sel::Prop(id)] => {
            let id = *id;
            let Some(mut prop) = editor.props.iter().find(|p| p.id == id).copied() else { return };
            ui.label(egui::RichText::new(prop_name(catalog, prop.def)).strong());
            ui.label(egui::RichText::new(format!("prop #{id}")).weak());
            ui.add_space(4.0);
            let mut changed = vec3_row(ui, "Position", &mut prop.origin, 1.0);
            let mut turn = [prop.angles[0], prop.angles[1], prop.angles[2]];
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Rotation"));
                for (a, name) in ["P", "Y", "R"].iter().enumerate() {
                    ui.label(*name).on_hover_text(["Pitch", "Yaw", "Roll"][a]);
                    changed |= ui.add(egui::DragValue::new(&mut turn[a]).speed(1.0).max_decimals(1).suffix("°")).changed();
                }
            });
            prop.angles = turn;
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Scale"));
                egui::ComboBox::from_id_salt("prop_scale").selected_text(format!("{}×", prop.scale_factor())).show_ui(ui, |ui| {
                    for (k, s) in sim::SANDBOX_PROP_SCALES.iter().enumerate() {
                        if ui.selectable_label(usize::from(prop.scale) == k, format!("{s}×")).clicked() {
                            prop.scale = k as u8;
                            changed = true;
                        }
                    }
                });
            });
            if changed {
                editor.change();
                editor.set_prop(prop);
            }
            let mut loose = editor.prop_loose.contains(&prop.id);
            if ui
                .checkbox(&mut loose, "Loose (falls, can be pushed and shot about)")
                .on_hover_text("Off: held still where it is placed. A moving prop is always held.")
                .changed()
            {
                editor.change();
                if loose {
                    editor.prop_loose.insert(prop.id);
                } else {
                    editor.prop_loose.remove(&prop.id);
                }
            }
            mover_ui(ui, editor, prop.id);
            ui.add_space(8.0);
            selection_buttons(ui, editor);
            same_asset_button(ui, editor, Sel::Prop(prop.id));
        }
        [Sel::Host(i)] => {
            let i = *i;
            let Some(model) = editor.host.get(i).cloned() else { return };
            ui.label(egui::RichText::new(host_label(editor, i)).strong());
            same_asset_button(ui, editor, Sel::Host(i));
            let kind = match model.kind {
                assets::sandbox::layout::HostModelKind::Static => "map model",
                assets::sandbox::layout::HostModelKind::Script => "map vehicle / destructible (drawn only)",
                assets::sandbox::layout::HostModelKind::World => "map geometry",
            };
            ui.label(egui::RichText::new(format!("{kind} #{}", model.index)).weak());
            if model.kind == assets::sandbox::layout::HostModelKind::World
                && let Some(world) = editor.world.clone()
            {
                ui.label(egui::RichText::new(world.0.material_name(model.index as u32)).weak().small());
                if ui
                    .button("Select touching pieces (G)")
                    .on_hover_text("Adds the map geometry touching this to the selection, like the next lengths of a pipe. Press again to keep going.")
                    .clicked()
                {
                    editor.select_touching();
                }
            }
            let built = assets::sandbox::host_models::edit_for(&editor.host_built, &model);
            if editor.host_edit(i) != built {
                ui.label(egui::RichText::new("Changed — Build to apply it to the world").color(UNBUILT));
            }
            ui.add_space(4.0);
            let mut hidden = editor.host_hidden(i);
            if ui.checkbox(&mut hidden, "Hidden").changed() {
                editor.change();
                editor.set_host(i, |e| e.hidden = hidden);
            }
            let (mut origin, mut angles, mut scale) = editor.host_pose(i);
            let mut changed = vec3_row(ui, "Position", &mut origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Rotation"));
                for (a, name) in ["P", "Y", "R"].iter().enumerate() {
                    ui.label(*name).on_hover_text(["Pitch", "Yaw", "Roll"][a]);
                    changed |= ui.add(egui::DragValue::new(&mut angles[a]).speed(1.0).max_decimals(1).suffix("°")).changed();
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Scale"));
                changed |= ui.add(egui::DragValue::new(&mut scale).speed(0.01).range(0.05..=20.0).suffix("×")).changed();
            });
            if changed {
                editor.change();
                editor.set_host_pose(i, origin, angles, scale);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Reset to the map's").clicked() {
                    editor.change();
                    editor.set_host(i, |e| *e = HostModelEdit { hidden: false, origin: None, angles: None, scale: None, ..e.clone() });
                }
                if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
                    editor.change();
                    editor.set_host(i, |e| e.hidden = !hidden);
                }
            });
            // Hole patching: a hidden or moved piece leaves a gap.
            let material = (model.kind == assets::sandbox::layout::HostModelKind::World)
                .then(|| editor.world.as_ref().map(|w| w.0.material_name(model.index as u32).to_owned()))
                .flatten()
                .filter(|m| !m.is_empty());
            ui.horizontal(|ui| {
                if ui
                    .button("Patch the hole")
                    .on_hover_text("Fills the space this piece had in the map (before any change) with a block of its material, for when hiding or moving it leaves a gap. Build to see it.")
                    .clicked()
                {
                    let corners = model.corners(None);
                    let (lo, hi) = corners.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
                    editor.change();
                    editor.blocks.push(Block {
                        min: lo.to_array(),
                        max: hi.to_array(),
                        look: material.clone().unwrap_or_else(|| editor.new_look.clone()),
                        ..Default::default()
                    });
                    editor.selection = vec![Sel::Block(editor.blocks.len() - 1)];
                    editor.status = "Patched with a block — Build to see it".into();
                }
                if let Some(material) = &material
                    && ui.button("Use its material for new blocks").on_hover_text(material.as_str()).clicked()
                {
                    editor.new_look = material.clone();
                    editor.status = format!("New blocks use {material}");
                }
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(if model.kind == assets::sandbox::layout::HostModelKind::World {
                    "The connected faces of one material, the brushes under them and their other faces make one piece. Its faces and collision move, turn or go with it when built."
                } else {
                    "Collision inside the model moves or goes with it when built; a turned or resized model gets a box."
                })
                .weak()
                .small(),
            );
        }
        many => {
            ui.label(egui::RichText::new(format!("{} selected", many.len())).strong());
            let (b, p, s, h) = many.iter().fold((0, 0, 0, 0), |(b, p, s, h), sel| match sel {
                Sel::Block(_) => (b + 1, p, s, h),
                Sel::Prop(_) => (b, p + 1, s, h),
                Sel::Spawn(_) | Sel::Marker(_) => (b, p, s + 1, h),
                Sel::Host(_) => (b, p, s, h + 1),
            });
            ui.label(format!("{b} blocks, {p} props, {s} spawns and gameplay pieces, {h} map models"));
            let any_spawn = many.iter().any(|sel| matches!(sel, Sel::Spawn(_)));
            let geometry = many.iter().any(|s| matches!(*s, Sel::Host(i) if editor.world_objects.contains_key(&i)));
            if geometry && ui.button("Select touching pieces (G)").clicked() {
                editor.select_touching();
            }
            if h > 0 {
                ui.horizontal(|ui| {
                    if ui.button("Hide map models").clicked() {
                        editor.change();
                        for sel in editor.selection.clone() {
                            if let Sel::Host(i) = sel {
                                editor.set_host(i, |e| e.hidden = true);
                            }
                        }
                    }
                    if ui.button("Show / reset").clicked() {
                        editor.change();
                        for sel in editor.selection.clone() {
                            if let Sel::Host(i) = sel {
                                editor.set_host(i, |e| *e = HostModelEdit { hidden: false, origin: None, angles: None, scale: None, ..e.clone() });
                            }
                        }
                    }
                });
            }
            if b > 0 {
                ui.horizontal(|ui| {
                    ui.label("Tint");
                    let first = editor.selection.iter().find_map(|s| match s {
                        Sel::Block(i) => editor.blocks.get(*i).map(|b| b.tint),
                        _ => None,
                    });
                    let mut colour = first.flatten().unwrap_or([1.0, 1.0, 1.0]);
                    let picked = ui.color_edit_button_rgb(&mut colour).changed();
                    let cleared = ui.small_button("none").clicked();
                    if picked || cleared {
                        editor.change();
                        for sel in editor.selection.clone() {
                            if let Sel::Block(i) = sel
                                && let Some(block) = editor.blocks.get_mut(i)
                            {
                                block.tint = (!cleared).then_some(colour);
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Set look");
                    egui::ComboBox::from_id_salt("many_look").selected_text("…").show_ui(ui, |ui| {
                        for look in LOOKS {
                            if ui.selectable_label(false, *look).clicked() {
                                editor.change();
                                for sel in editor.selection.clone() {
                                    if let Sel::Block(i) = sel
                                        && let Some(block) = editor.blocks.get_mut(i)
                                    {
                                        block.look = (*look).to_owned();
                                    }
                                }
                            }
                        }
                    });
                });
            }
            if b > 0 {
                // The first block's settings, put on every selected one.
                let first = editor.selection.iter().find_map(|s| match s {
                    Sel::Block(i) => editor.blocks.get(*i).cloned(),
                    _ => None,
                });
                if let Some(first) = first {
                    let mut scale = first.texture_scale.unwrap_or(1.0);
                    let mut ghost = first.ghost;
                    let mut ladder = first.ladder;
                    let (mut set_scale, mut set_ghost, mut set_ladder) = (false, false, false);
                    ui.horizontal(|ui| {
                        ui.label("Tex scale");
                        set_scale = ui.add(egui::DragValue::new(&mut scale).speed(0.02).range(0.05..=64.0).suffix("×")).changed();
                    });
                    ui.horizontal(|ui| {
                        set_ghost = ui.checkbox(&mut ghost, "Not solid").changed();
                        set_ladder = ui.checkbox(&mut ladder, "Ladder").changed();
                    });
                    if set_scale || set_ghost || set_ladder {
                        editor.change();
                        for sel in editor.selection.clone() {
                            if let Sel::Block(i) = sel
                                && let Some(block) = editor.blocks.get_mut(i)
                            {
                                if set_scale {
                                    block.texture_scale = ((scale - 1.0).abs() > 0.001).then_some(scale);
                                }
                                if set_ghost {
                                    block.ghost = ghost;
                                }
                                if set_ladder {
                                    block.ladder = ladder;
                                }
                            }
                        }
                    }
                }
            }
            if p > 0 {
                ui.horizontal(|ui| {
                    ui.label("Prop size");
                    egui::ComboBox::from_id_salt("many_prop_scale").selected_text("…").show_ui(ui, |ui| {
                        for (k, size) in sim::SANDBOX_PROP_SCALES.iter().enumerate() {
                            if ui.selectable_label(false, format!("{size}×")).clicked() {
                                editor.change();
                                for sel in editor.selection.clone() {
                                    if let Sel::Prop(id) = sel
                                        && let Some(prop) = editor.props.iter().find(|p| p.id == id).copied()
                                    {
                                        editor.set_prop(PropState { scale: k as u8, ..prop });
                                    }
                                }
                            }
                        }
                    });
                });
            }
            if any_spawn {
                ui.horizontal(|ui| {
                    ui.label("Spawn team");
                    egui::ComboBox::from_id_salt("many_team").selected_text("…").show_ui(ui, |ui| {
                        for team in SpawnTeam::ALL {
                            if ui.selectable_label(false, team.label()).clicked() {
                                editor.change();
                                for sel in editor.selection.clone() {
                                    if let Sel::Spawn(i) = sel
                                        && let Some(spawn) = editor.spawns.get_mut(i)
                                    {
                                        spawn.team = team;
                                    }
                                }
                            }
                        }
                    });
                });
            }
            ui.add_space(6.0);
            egui::CollapsingHeader::new("Arrange").default_open(true).show(ui, |ui| arrange_ui(ui, editor, catalog));
            ui.add_space(8.0);
            selection_buttons(ui, editor);
        }
    }
}

/// A prop's movement: a door, a gate, a lift.
fn mover_ui(ui: &mut Ui, editor: &mut Editor, id: u32) {
    let mut mover = editor.prop_movers.get(&id).cloned();
    let before = mover.clone();
    egui::CollapsingHeader::new(if mover.is_some() { "Moves ✓" } else { "Moves" }).default_open(mover.is_some()).show(ui, |ui| {
        let mut on = mover.is_some();
        if ui.checkbox(&mut on, "This prop moves").changed() {
            mover = on.then(layout::Mover::default);
        }
        let Some(m) = mover.as_mut() else {
            ui.label(egui::RichText::new("Doors swing, gates slide, platforms rise: in every mode, worked by players.").weak().small());
            return;
        };
        ui.horizontal(|ui| {
            for (label, preset) in [
                ("Door", layout::Mover::default()),
                ("Gate", layout::Mover { offset: [0.0, 0.0, -96.0], turn: 0.0, seconds: 1.5, wait: 4.0, trigger: layout::MoverTrigger::Use }),
                ("Lift", layout::Mover { offset: [0.0, 0.0, 256.0], turn: 0.0, seconds: 3.0, wait: 2.0, trigger: layout::MoverTrigger::Loop }),
                ("Slider", layout::Mover { offset: [128.0, 0.0, 0.0], turn: 0.0, seconds: 1.0, wait: 3.0, trigger: layout::MoverTrigger::Touch }),
            ] {
                if ui.small_button(label).clicked() {
                    *m = preset;
                }
            }
        });
        vec3_row(ui, "Moves by", &mut m.offset, 2.0);
        ui.horizontal(|ui| {
            ui.add_sized([58.0, 18.0], egui::Label::new("Turns"));
            ui.add(egui::DragValue::new(&mut m.turn).speed(1.0).suffix("°"));
            ui.label("over");
            ui.add(egui::DragValue::new(&mut m.seconds).speed(0.05).range(0.1..=60.0).suffix(" s"));
        });
        ui.horizontal(|ui| {
            ui.add_sized([58.0, 18.0], egui::Label::new("Set off by"));
            egui::ComboBox::from_id_salt("mover_trigger").selected_text(m.trigger.label()).show_ui(ui, |ui| {
                for t in layout::MoverTrigger::ALL {
                    ui.selectable_value(&mut m.trigger, t, t.label());
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add_sized([58.0, 18.0], egui::Label::new("Waits"));
            ui.add(egui::DragValue::new(&mut m.wait).speed(0.1).range(0.0..=120.0).suffix(" s"));
            ui.label(egui::RichText::new("at the far end (0: stays until used)").weak().small());
        });
        ui.label(egui::RichText::new("Moves in Test / Play (and after Build), not in the editor view.").weak().small());
    });
    if mover != before {
        editor.change();
        match mover {
            Some(m) => {
                editor.prop_movers.insert(id, m);
            }
            None => {
                editor.prop_movers.remove(&id);
            }
        }
    }
}

/// Align, distribute and mirror buttons for the selection.
fn arrange_ui(ui: &mut Ui, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    use super::tools::Edge;
    for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(*name).color(view::AXIS_COLOURS[axis]));
            for (edge, label, tip) in [(Edge::Min, "⊢", "Align low sides"), (Edge::Middle, "⊣⊢", "Align middles"), (Edge::Max, "⊣", "Align high sides")] {
                if ui.small_button(label).on_hover_text(format!("{tip} on {name}")).clicked() {
                    editor.align(axis, edge, catalog);
                }
            }
            if ui.small_button("↔ spread").on_hover_text(format!("Space 3 or more evenly along {name}")).clicked() {
                editor.distribute(axis, catalog);
            }
            if ui.small_button("⇋ mirror").on_hover_text(format!("Flip across the selection's middle on {name}")).clicked() {
                editor.mirror(axis, catalog);
            }
        });
    }
}

fn prefab_dialog(ctx: &egui::Context, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    let Some(mut name) = editor.prefab_name.take() else { return };
    let mut open = true;
    let mut done = false;
    egui::Window::new("Save as prefab").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut name);
        });
        ui.label(egui::RichText::new(format!(
            "{} selected. Letters, digits and _; put it in a folder with folder/name. A name in use is replaced.",
            editor.selection.len()
        )).weak());
        if ui.add_enabled(super::valid_prefab_name(&name), egui::Button::new("Save")).clicked() {
            done = true;
        }
    });
    if done {
        editor.save_selection_prefab(&name, catalog);
    } else if open {
        editor.prefab_name = Some(name);
    }
}

fn ramp_label(k: usize) -> &'static str {
    ["None (box)", "Rises to +X", "Rises to +Y", "Rises to −X", "Rises to −Y"][k]
}

/// Everything that is an instance of the same asset as `sel`.
pub(crate) fn same_asset(editor: &Editor, sel: Sel) -> Vec<Sel> {
    match sel {
        Sel::Prop(id) => {
            let Some(def) = editor.props.iter().find(|p| p.id == id).map(|p| p.def) else { return Vec::new() };
            editor.props.iter().filter(|p| p.def == def).map(|p| Sel::Prop(p.id)).collect()
        }
        Sel::Host(i) if i < editor.host_models.min(editor.host.len()) => {
            let name = &editor.host[i].model;
            (0..editor.host_models.min(editor.host.len()))
                .filter(|&k| editor.host[k].model == *name && !editor.host_hidden(k))
                .map(Sel::Host)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn same_asset_button(ui: &mut Ui, editor: &mut Editor, sel: Sel) {
    let all = same_asset(editor, sel);
    if all.len() > 1 && ui.button(format!("Select all {} of this asset", all.len())).clicked() {
        editor.selection = all;
    }
}

fn selection_buttons(ui: &mut Ui, editor: &mut Editor) {
    ui.horizontal(|ui| {
        if ui.button("Duplicate").clicked() {
            editor.duplicate_selection();
        }
        if ui.button("Delete").clicked() {
            editor.delete_selection();
        }
        if ui.button("Save as prefab…").on_hover_text("Save the selection to place again, in this map or any other").clicked() {
            editor.prefab_name = Some(String::new());
        }
    });
    ui.horizontal(|ui| {
        let group = editor.selection.first().and_then(|&s| editor.group_of(s)).map(str::to_owned);
        if ui.button("Group…").on_hover_text("Put the selection in an outliner folder (Ctrl+G)").clicked() {
            editor.group_name = Some(group.clone().unwrap_or_default());
        }
        if let Some(group) = group {
            if ui.button(format!("Select all of 📁 {group}")).clicked() {
                editor.selection = editor.group_members(&group);
            }
            if ui.button("Ungroup").clicked() {
                editor.set_group("");
            }
        }
        let locked = editor.selection.iter().all(|s| editor.locked.contains(s));
        if ui.button(if locked { "🔓 Unlock" } else { "🔒 Lock" }).on_hover_text("A locked piece can't be clicked in the view (Ctrl+L); pick it in the outliner").clicked() {
            if locked {
                for s in editor.selection.clone() {
                    editor.locked.remove(&s);
                }
            } else {
                lock_selection(editor);
            }
        }
    });
}

/// The undo history: click a step to go back (or forward) to just after it.
fn history_window(ctx: &egui::Context, editor: &mut Editor) {
    if !editor.show_history {
        return;
    }
    let (done, undone) = editor.history();
    let mut open = true;
    let mut go: Option<i64> = None;
    egui::Window::new("History").open(&mut open).default_width(260.0).default_height(320.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            let n = done.len() as i64;
            if ui.add(egui::Button::selectable(false, egui::RichText::new("(start)").weak())).clicked() {
                go = Some(-n);
            }
            for (k, text) in done.iter().enumerate() {
                let current = k as i64 == n - 1;
                let r = ui.add(egui::Button::selectable(current, text));
                if r.clicked() && !current {
                    go = Some(k as i64 + 1 - n);
                }
            }
            for (k, text) in undone.iter().enumerate() {
                if ui.add(egui::Button::selectable(false, egui::RichText::new(text).weak().italics())).clicked() {
                    go = Some(k as i64 + 1);
                }
            }
        });
        ui.label(egui::RichText::new("Grey steps were undone; click one to redo up to it.").weak().small());
    });
    editor.show_history = open;
    match go {
        Some(steps) if steps < 0 => (0..-steps).for_each(|_| editor.undo()),
        Some(steps) => (0..steps).for_each(|_| editor.redo()),
        None => {}
    }
}

/// Looks straight down on the selection (or what the view is on), high
/// enough to take it in.
fn top_view(editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    let (centre, span) = match super::selection_bounds(editor, catalog) {
        Some((lo, hi)) => (
            Vec3::from_array(std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5)),
            (hi[0] - lo[0]).max(hi[1] - lo[1]).max(256.0),
        ),
        None => (editor.focus_point.unwrap_or(editor.camera.position), 2048.0),
    };
    let fov = editor.fov.to_radians().clamp(0.4, 2.4);
    let height = span * 0.6 / (fov * 0.5).tan() + 64.0;
    editor.camera.position = centre + Vec3::Z * height;
    // Straight down; facing north at the top of the view.
    editor.camera.pitch = -std::f32::consts::FRAC_PI_2 + 0.001;
    editor.camera.yaw = std::f32::consts::FRAC_PI_2;
    editor.status = "top view (T): fly to move, F to frame".into();
}

/// Takes the map's picture from the view as it is now.
fn map_picture(editor: &mut Editor) {
    let Some(name) = editor.map.clone() else { return };
    let selection = std::mem::take(&mut editor.selection);
    editor.prefab_shot = Some(super::thumbs::PrefabShot {
        name: format!("map:{name}"),
        path: Some(layout::sandbox_map_path(&name).with_extension("png")),
        since: None,
        selection,
        done: Default::default(),
        taken: false,
    });
    editor.status = format!("took `{name}`'s picture for the launcher");
}

fn lock_selection(editor: &mut Editor) {
    let n = editor.selection.len();
    editor.locked.extend(editor.selection.iter().copied());
    editor.selection.clear();
    editor.status = format!("locked {n} (Ctrl+Shift+L unlocks all)");
}

fn group_dialog(ctx: &egui::Context, editor: &mut Editor) {
    let Some(mut name) = editor.group_name.take() else { return };
    let mut open = true;
    let mut done = false;
    egui::Window::new("Group").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Folder");
            let r = ui.text_edit_singleline(&mut name);
            r.request_focus();
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                done = true;
            }
        });
        // Folders already in use, to join one.
        let mut existing: Vec<String> = (0..editor.blocks.len())
            .map(Sel::Block)
            .chain((0..editor.markers.len()).map(Sel::Marker))
            .chain(editor.props.iter().map(|p| Sel::Prop(p.id)))
            .filter_map(|s| editor.group_of(s).map(str::to_owned))
            .collect();
        existing.sort();
        existing.dedup();
        if !existing.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Add to:").weak());
                for g in existing {
                    if ui.small_button(&g).clicked() {
                        name = g;
                        done = true;
                    }
                }
            });
        }
        ui.label(egui::RichText::new(format!("{} selected. Blocks, props, gameplay pieces and lights can be grouped; spawns and map models can't.", editor.selection.len())).weak().small());
        if ui.add_enabled(!name.trim().is_empty(), egui::Button::new("Group")).clicked() {
            done = true;
        }
    });
    if done && !name.trim().is_empty() {
        editor.set_group(name.trim());
    } else if open && !done {
        editor.group_name = Some(name);
    }
}

fn new_block_settings(ui: &mut Ui, editor: &mut Editor) {
    vec3_row(ui, "Size", &mut editor.new_size, 1.0);
    for v in &mut editor.new_size {
        *v = v.max(1.0);
    }
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new("Look"));
        egui::ComboBox::from_id_salt("new_look").selected_text(&editor.new_look).show_ui(ui, |ui| {
            for look in LOOKS {
                ui.selectable_value(&mut editor.new_look, (*look).to_owned(), *look);
            }
        });
    });
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new("Ramp"));
        egui::ComboBox::from_id_salt("new_ramp").selected_text(ramp_label(editor.new_ramp)).show_ui(ui, |ui| {
            for k in 0..RAMPS.len() {
                ui.selectable_value(&mut editor.new_ramp, k, ramp_label(k));
            }
        });
    });
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new("Shape"));
        egui::ComboBox::from_id_salt("new_shape")
            .selected_text(editor.new_shape.map_or("Box / ramp", Shape::label))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut editor.new_shape, None, "Box / ramp");
                for shape in Shape::ALL {
                    ui.selectable_value(&mut editor.new_shape, Some(shape), shape.label());
                }
            });
    });
}

fn asset_browser(ui: &mut Ui, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    ui.horizontal(|ui| {
        ui.heading("Assets");
        ui.add(egui::TextEdit::singleline(&mut editor.asset_search).hint_text("🔍 Search props").desired_width(200.0));
        ui.separator();
        egui::ComboBox::from_id_salt("gameplay_place")
            .selected_text("➕ Gameplay")
            .show_ui(ui, |ui| {
                for kind in GAMEPLAY_KINDS {
                    let on = editor.placing == Some(Placing::Marker(kind));
                    if ui.selectable_label(on, kind.label()).clicked() {
                        editor.placing = Some(Placing::Marker(kind));
                    }
                }
            })
            .response
            .on_hover_text("Domination flags, bomb sites, the S&D bomb, weapon pickups, kill volumes, teleporters and jump pads");
        let placing_prefab = match &editor.placing {
            Some(Placing::Prefab(name)) => name.clone(),
            _ => String::new(),
        };
        egui::ComboBox::from_id_salt("prefab_place")
            .selected_text(if placing_prefab.is_empty() { "📦 Prefabs".to_owned() } else { format!("📦 {placing_prefab}") })
            .show_ui(ui, |ui| {
                let names = editor.prefabs();
                if names.is_empty() {
                    ui.label(egui::RichText::new("None yet: select some pieces, then Edit → Save selection as prefab").weak());
                }
                for name in names {
                    if ui.selectable_label(placing_prefab == name, &name).clicked() {
                        editor.placing = Some(Placing::Prefab(name));
                    }
                }
            })
            .response
            .on_hover_text("Saved groups of pieces, placed in any map");
        for (kind, label, tip) in [
            (MarkerKind::Light, "💡 Light", "A lamp: a coloured point light. The 4 nearest show at once."),
            (MarkerKind::Effect, "✨ Effect", "A looping effect of this map's (fire, smoke, sparks…). Shows after Build."),
            (MarkerKind::Sound, "🔈 Sound", "A looping sound of this map's, heard nearby. Plays after Build."),
        ] {
            let on = editor.placing == Some(Placing::Marker(kind));
            if ui.add(egui::Button::selectable(on, label)).on_hover_text(tip).clicked() {
                editor.placing = Some(Placing::Marker(kind));
            }
        }
        for (label, placing, ramp) in [("▣ Block", Placing::Block, Some(0usize)), ("◢ Ramp", Placing::Block, Some(1)), ("⚑ Spawn", Placing::Spawn, None)] {
            let on = editor.placing.as_ref() == Some(&placing) && ramp.is_none_or(|r| (r == 0) == (editor.new_ramp == 0));
            if ui.add(egui::Button::selectable(on, label)).clicked() {
                if let Some(r) = ramp {
                    editor.new_ramp = if r == 0 { 0 } else { editor.new_ramp.max(1) };
                    editor.new_shape = None;
                }
                editor.placing = Some(placing);
            }
        }
    });
    ui.separator();
    let Some(catalog) = catalog else {
        ui.label(egui::RichText::new("The prop list loads with the match.").weak());
        return;
    };
    let search = editor.asset_search.to_ascii_lowercase();
    let size_of = |d: &assets::sandbox::PropDef| (0..3).map(|a| d.maxs[a] - d.mins[a]).fold(0.0f32, f32::max);
    let in_size = |d: &assets::sandbox::PropDef| match editor.asset_size {
        1 => size_of(d) < 64.0,
        2 => (64.0..256.0).contains(&size_of(d)),
        3 => size_of(d) >= 256.0,
        _ => true,
    };
    let base: Vec<usize> = (0..catalog.0.len())
        .filter(|&i| search.is_empty() || catalog.0[i].name.to_ascii_lowercase().contains(&search))
        .filter(|&i| in_size(&catalog.0[i]))
        .collect();
    // Category column: counts within the search and size filter.
    let mut counts: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for &i in &base {
        *counts.entry(crate::sandbox_menu::prop_category(&catalog.0[i].name)).or_default() += 1;
    }
    let favourites = base.iter().filter(|&&i| editor.favourites.contains(&catalog.0[i].name)).count();
    let recent = base.iter().filter(|&&i| editor.recent_props.contains(&catalog.0[i].name)).count();
    let prefab_count = editor.prefabs().len();
    let here: std::collections::HashSet<&str> = catalog.0.iter().map(|d| d.name.as_str()).collect();
    let library: Vec<(String, String)> = editor
        .library
        .as_ref()
        .map_or_else(Vec::new, |l| l.iter().filter(|(n, _)| !here.contains(n.as_str())).cloned().collect());
    let library_count = library.len();
    let ctx = ui.ctx().clone();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(150.0);
            egui::ScrollArea::vertical().id_salt("asset_cats").max_height(ui.available_height()).show(ui, |ui| {
                let mut row = |ui: &mut Ui, key: &str, label: String| {
                    if ui.add(egui::Button::selectable(editor.asset_category == key, label)).clicked() {
                        editor.asset_category = key.to_owned();
                    }
                };
                row(ui, "", format!("All ({})", base.len()));
                row(ui, FAVOURITES, format!("★ Favourites ({favourites})"));
                row(ui, RECENT, format!("🕘 Recent ({recent})"));
                row(ui, PREFABS, format!("📦 Prefabs ({prefab_count})"));
                row(ui, LIBRARY, format!("🌐 Other maps ({library_count})"));
                ui.separator();
                for (category, n) in &counts {
                    row(ui, category, format!("{category} ({n})"));
                }
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label("Sort");
                for (k, name) in ["name", "size", "type"].iter().enumerate() {
                    ui.selectable_value(&mut editor.asset_sort, k as u8, *name);
                }
                ui.separator();
                ui.label("Size");
                for (k, name) in ["any", "small", "medium", "large"].iter().enumerate() {
                    ui.selectable_value(&mut editor.asset_size, k as u8, *name)
                        .on_hover_text(["Every size", "Under 64 units", "64 to 256 units", "256 units and up"][k]);
                }
                ui.separator();
                ui.checkbox(&mut editor.show_thumbs, "Pictures");
                let busy = editor.thumbs_running;
                if ui
                    .small_button(if busy { "■ Stop pictures" } else { "📷 Make pictures" })
                    .on_hover_text("Photographs every prop of this map without a picture yet. The camera is busy until it finishes.")
                    .clicked()
                {
                    editor.make_thumbs = Some(false);
                }
                if ui.small_button("redo").on_hover_text("Photograph every prop of this map again").clicked() {
                    editor.make_thumbs = Some(true);
                }
                if !busy
                    && ui
                        .small_button("📷 every map")
                        .on_hover_text("Opens every MW2 map in turn and photographs the props it has without a picture, so the browser has pictures on any map. Takes a while (leave it running); Esc stops. Save first: it leaves this map.")
                        .clicked()
                {
                    if editor.unsaved() {
                        editor.status = "save the map first: photographing every map leaves it".into();
                    } else {
                        editor.make_thumbs_every = true;
                    }
                }
            });
            let category = editor.asset_category.clone();
            if category == PREFABS {
                prefab_tiles(ui, editor, &ctx);
                return;
            }
            if category == LIBRARY {
                library_tiles(ui, editor, &ctx, &library);
                return;
            }
            let mut items: Vec<usize> = base
                .iter()
                .copied()
                .filter(|&i| {
                    let name = &catalog.0[i].name;
                    match category.as_str() {
                        "" => true,
                        FAVOURITES => editor.favourites.contains(name),
                        RECENT => editor.recent_props.contains(name),
                        c => crate::sandbox_menu::prop_category(name) == c,
                    }
                })
                .collect();
            let label = |i: usize| crate::sandbox_menu::prop_label(&catalog.0[i].name);
            match (category.as_str(), editor.asset_sort) {
                // Recent: last used first.
                (RECENT, _) => items.sort_by_key(|&i| editor.recent_props.iter().position(|n| *n == catalog.0[i].name)),
                (_, 1) => items.sort_by(|&a, &b| size_of(&catalog.0[a]).total_cmp(&size_of(&catalog.0[b]))),
                (_, 2) => items.sort_by(|&a, &b| {
                    crate::sandbox_menu::prop_category(&catalog.0[a].name)
                        .cmp(crate::sandbox_menu::prop_category(&catalog.0[b].name))
                        .then_with(|| label(a).cmp(&label(b)))
                }),
                _ => items.sort_by_key(|&i| label(i)),
            }
            egui::ScrollArea::vertical().id_salt("asset_grid").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for &i in &items {
                        let d = &catalog.0[i];
                        let def = i as u16;
                        let on = editor.placing == Some(Placing::Prop(def));
                        let star = if editor.favourites.contains(&d.name) { "★ " } else { "" };
                        let text = egui::RichText::new(format!("{star}{}", label(i))).small();
                        let picture = if editor.show_thumbs { editor.thumbs.get(&ctx, &d.name) } else { None };
                        let tile = match picture {
                            Some(texture) => egui::Button::image_and_text(
                                egui::Image::new(&texture).fit_to_exact_size(egui::vec2(84.0, 84.0)),
                                text,
                            ),
                            None => egui::Button::new(text).wrap(),
                        };
                        let r = ui.add_sized([96.0, 112.0], tile.selected(on).sense(egui::Sense::click_and_drag()));
                        if r.drag_started() {
                            editor.placing = Some(Placing::Prop(def));
                            editor.asset_drag = true;
                            note_recent(editor, &d.name);
                        }
                        if r.clicked() {
                            editor.placing = Some(Placing::Prop(def));
                            editor.status = format!("placing {}", d.name);
                            note_recent(editor, &d.name);
                        }
                        if r.secondary_clicked() {
                            if !editor.favourites.remove(&d.name) {
                                editor.favourites.insert(d.name.clone());
                            }
                            super::save_favourites(&editor.favourites);
                        }
                        let size = [0, 1, 2].map(|a| (d.maxs[a] - d.mins[a]).round());
                        r.on_hover_text(format!(
                            "{}\n{} · {:.0}×{:.0}×{:.0}\nRight-click: ★ favourite",
                            d.name,
                            crate::sandbox_menu::prop_category(&d.name),
                            size[0],
                            size[1],
                            size[2]
                        ));
                    }
                });
                if items.is_empty() {
                    ui.label(egui::RichText::new(match category.as_str() {
                        FAVOURITES => "No favourites yet: right-click a prop to star it.",
                        RECENT => "Nothing placed yet.",
                        _ => "No props match.",
                    }).weak());
                }
            });
        });
    });
}

const FAVOURITES: &str = "★";
const PREFABS: &str = "📦";
const LIBRARY: &str = "🌐";

/// Props of other maps, as tiles: placing one saves the map and builds it,
/// which borrows the model from its map.
fn library_tiles(ui: &mut Ui, editor: &mut Editor, ctx: &egui::Context, library: &[(String, String)]) {
    if editor.library.is_none() {
        let progress = assets::sandbox::skins::index_progress()
            .map_or_else(String::new, |(done, total)| format!(" ({done} of {total} maps)"));
        ui.label(egui::RichText::new(format!("Indexing every map's props in the background{progress} — a few minutes, once.")).weak());
        return;
    }
    let search = editor.asset_search.to_ascii_lowercase();
    // Which map to browse: every map's (each prop once), or one map's own.
    ui.horizontal(|ui| {
        ui.label("Map");
        let shown = if editor.library_map.is_empty() {
            "All maps".to_owned()
        } else {
            crate::map_editor::zone_title(&editor.library_map)
        };
        egui::ComboBox::from_id_salt("library_map").selected_text(shown).height(400.0).show_ui(ui, |ui| {
            if ui.selectable_label(editor.library_map.is_empty(), format!("All maps ({})", library.len())).clicked() {
                editor.library_map.clear();
            }
            for (zone, props) in &editor.library_zones.clone() {
                let title = format!("{} ({})", crate::map_editor::zone_title(zone), props.len());
                if ui.selectable_label(editor.library_map == *zone, title).clicked() {
                    editor.library_map = zone.clone();
                }
            }
        });
        ui.label(egui::RichText::new("Modern Warfare 2's maps (props from other games cannot be borrowed yet)").weak().small());
    });
    let one_map: Vec<(String, String)> = editor
        .library_zones
        .iter()
        .find(|(zone, _)| !editor.library_map.is_empty() && *zone == editor.library_map)
        .map(|(zone, props)| props.iter().map(|p| (p.clone(), zone.clone())).collect())
        .unwrap_or_default();
    let source: &[(String, String)] = if editor.library_map.is_empty() { library } else { &one_map };
    let items: Vec<&(String, String)> = source
        .iter()
        .filter(|(name, zone)| search.is_empty() || name.to_ascii_lowercase().contains(&search) || zone.contains(&search))
        .collect();
    ui.label(egui::RichText::new(format!(
        "{} props from {}. Placing one saves this map and builds it, so the model loads (a few seconds); after that it is one of this map's.",
        items.len(),
        if editor.library_map.is_empty() { "other maps".to_owned() } else { crate::map_editor::zone_title(&editor.library_map) }
    )).weak().small());
    egui::ScrollArea::vertical().id_salt("library_grid").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (shown, (name, zone)) in items.iter().enumerate() {
                if shown >= 600 {
                    ui.label(egui::RichText::new("… search to narrow").weak());
                    break;
                }
                let on = editor.placing == Some(Placing::Library(name.clone()));
                let label = crate::sandbox_menu::prop_label(name);
                let picture = if editor.show_thumbs { editor.thumbs.get(ctx, name) } else { None };
                let text = egui::RichText::new(label).small();
                let tile = match picture {
                    Some(texture) => egui::Button::image_and_text(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(84.0, 84.0)), text),
                    None => egui::Button::new(text).wrap(),
                };
                let r = ui.add_sized([96.0, 112.0], tile.selected(on));
                if r.clicked() {
                    editor.placing = Some(Placing::Library(name.clone()));
                    editor.status = format!("placing `{name}` from {zone} — click the scene");
                }
                r.on_hover_text(format!("{name}\nfrom {}", zone.trim_start_matches("iw4:")));
            }
        });
    });
}

/// The prefabs as tiles, by folder.
fn prefab_tiles(ui: &mut Ui, editor: &mut Editor, ctx: &egui::Context) {
    let names = editor.prefabs();
    let search = editor.asset_search.to_ascii_lowercase();
    let mut folders: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for name in names.into_iter().filter(|n| search.is_empty() || n.to_ascii_lowercase().contains(&search)) {
        let folder = name.split_once('/').map_or_else(String::new, |(f, _)| f.to_owned());
        folders.entry(folder).or_default().push(name);
    }
    egui::ScrollArea::vertical().id_salt("prefab_grid").auto_shrink([false, false]).show(ui, |ui| {
        if folders.is_empty() {
            ui.label(egui::RichText::new("No prefabs yet: select some pieces, then Edit → Save selection as prefab.").weak());
        }
        for (folder, names) in folders {
            ui.label(egui::RichText::new(if folder.is_empty() { "Prefabs".to_owned() } else { format!("📁 {folder}") }).strong());
            ui.horizontal_wrapped(|ui| {
                for name in names {
                    let short = name.split_once('/').map_or(name.as_str(), |(_, n)| n).replace('_', " ");
                    let on = editor.placing == Some(Placing::Prefab(name.clone()));
                    let picture = editor.thumbs.get_file(ctx, &format!("prefab:{name}"), &layout::prefab_picture_path(&name));
                    let tile = match picture {
                        Some(texture) => egui::Button::image_and_text(
                            egui::Image::new(&texture).fit_to_exact_size(egui::vec2(84.0, 84.0)),
                            egui::RichText::new(&short).small(),
                        ),
                        None => egui::Button::new(egui::RichText::new(format!("📦\n{short}")).small()).wrap(),
                    };
                    let r = ui.add_sized([96.0, 112.0], tile.selected(on));
                    if r.clicked() {
                        editor.placing = Some(Placing::Prefab(name.clone()));
                        editor.status = format!("placing prefab `{name}` — click the scene");
                    }
                    r.on_hover_text(format!("{name}\nClick, then click the scene to place it"));
                }
            });
        }
    });
}
const RECENT: &str = "🕘";

fn note_recent(editor: &mut Editor, name: &str) {
    editor.recent_props.retain(|n| n != name);
    editor.recent_props.insert(0, name.to_owned());
    editor.recent_props.truncate(30);
}

fn dialogs(ctx: &egui::Context, editor: &mut Editor, action: &mut Option<FileAction>, retail_maps: &[String]) {
    if let Some(mut new) = editor.new_dialog.take() {
        let mut open = true;
        let mut done = false;
        egui::Window::new("New map").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut new.name);
            });
            ui.horizontal(|ui| {
                ui.label("Start from");
                egui::ComboBox::from_id_salt("template").selected_text(TEMPLATES[new.template]).show_ui(ui, |ui| {
                    for (i, t) in TEMPLATES.iter().enumerate() {
                        ui.selectable_value(&mut new.template, i, *t);
                    }
                });
            });
            let retail = new.template == super::RETAIL_TEMPLATE || new.template == super::EDIT_TEMPLATE;
            if retail {
                ui.horizontal(|ui| {
                    ui.label("MW2 map");
                    egui::ComboBox::from_id_salt("retail_map")
                        .selected_text(if new.retail.is_empty() { "choose…" } else { new.retail.as_str() })
                        .height(360.0)
                        .show_ui(ui, |ui| {
                            for zone in retail_maps {
                                ui.selectable_value(&mut new.retail, zone.clone(), zone);
                            }
                        });
                });
                if retail_maps.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Zone");
                        ui.text_edit_singleline(&mut new.retail);
                    });
                }
                ui.label(
                    egui::RichText::new(if new.template == super::EDIT_TEMPLATE {
                        "Change the map's own models and geometry, for every mode it is played in. Its spawns, objectives and the rest stay as they are. The game's files are not touched; the changes are a file of their own (delete it to undo them all)."
                    } else {
                        "The whole map, its models and spawns; build on top, then save. The original stays untouched."
                    })
                    .weak(),
                );
            }
            if new.template != super::EDIT_TEMPLATE {
                ui.label(egui::RichText::new("Letters, digits and _ only.").weak());
            }
            let ready = if new.template == super::EDIT_TEMPLATE {
                !new.retail.is_empty()
            } else {
                super::valid_name(&new.name) && (new.template != super::RETAIL_TEMPLATE || !new.retail.is_empty())
            };
            if ui.add_enabled(ready, egui::Button::new("Create")).clicked() {
                done = true;
            }
        });
        if done {
            *action = Some(FileAction::New(new));
        } else if open {
            editor.new_dialog = Some(new);
        }
    }
    if let Some(mut name) = editor.save_as.take() {
        let mut open = true;
        let mut done = false;
        egui::Window::new("Save as").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut name);
            });
            ui.label(egui::RichText::new("Saves a copy and opens it.").weak());
            if ui.add_enabled(super::valid_name(&name), egui::Button::new("Save and open")).clicked() {
                done = true;
            }
        });
        if done {
            *action = Some(FileAction::Build(Some(name)));
        } else if open {
            editor.save_as = Some(name);
        }
    }
    // "Are you sure" for an action that throws work away.
    if let Some(pending) = editor.sure.clone() {
        let (title, text) = match pending {
            FileAction::RestoreOriginal => (
                "Restore the original map",
                "Your edits to this map are set aside (kept as a backup) and it loads as it shipped. File → Bring back my edits puts them back.",
            ),
            _ => ("Revert to saved", "Every change since the last save is thrown away. This cannot be undone."),
        };
        let mut choice: Option<bool> = None;
        egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                if ui.button(title).clicked() {
                    choice = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                editor.sure = None;
                *action = Some(pending);
            }
            Some(false) => editor.sure = None,
            None => {}
        }
    }
    if let Some(pending) = editor.confirm.clone() {
        let mut choice: Option<u8> = None;
        egui::Window::new("Unsaved changes").collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(format!(
                "`{}` has changes that are not saved.",
                editor.map.as_deref().unwrap_or("this map")
            ));
            ui.horizontal(|ui| {
                if ui.button("Save and continue").clicked() {
                    choice = Some(0);
                }
                if ui.button("Don't save").clicked() {
                    choice = Some(1);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                // Keep `confirm` set so the action runs without asking again.
                editor.save_then = true;
                *action = Some(pending);
            }
            Some(1) => *action = Some(pending),
            Some(2) => editor.confirm = None,
            _ => {}
        }
    }
    if editor.show_help {
        let mut open = true;
        egui::Window::new("Editor controls").open(&mut open).default_width(380.0).show(ctx, |ui| {
            egui::Grid::new("help").striped(true).show(ui, |ui| {
                for (k, v) in [
                    ("Right mouse (hold)", "Fly: mouse looks, WASD moves, Q/E down/up, Shift fast, wheel speed"),
                    ("Alt + left drag", "Orbit the selection (or the middle of the view); wheel zooms"),
                    ("Middle mouse drag", "Pan"),
                    ("Wheel", "Move forward / back"),
                    ("Left click", "Select (Shift or Ctrl adds); the ground is picked from the outliner"),
                    ("Left drag on empty space", "Box select"),
                    ("Q / W / E / R", "Select / Move / Rotate / Scale"),
                    ("[ and ]", "Grid size"),
                    ("F", "Frame selection"),
                    ("Ctrl+C / X / V", "Copy / cut / paste (pastes where the mouse points)"),
                    ("Ctrl+D", "Duplicate"),
                    ("Drag a prop from Assets", "Drop it in the scene"),
                    ("Delete / Backspace", "Delete"),
                    ("Ctrl+Z / Ctrl+Shift+Z", "Undo / redo"),
                    ("Ctrl+S", "Save the map file"),
                    ("Ctrl+B", "Save and rebuild the world"),
                    ("F5", "Play test in a new window (again to stop)"),
                    ("F6", "Close / open the editor"),
                    ("Esc", "Cancel placing / deselect"),
                    ("View menu", "Field of view, ambience volume, orbit mode"),
                ] {
                    ui.label(egui::RichText::new(k).strong());
                    ui.label(v);
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label("Props move live. Blocks show tinted until Build makes them part of the world.");
        });
        editor.show_help = open;
    }
}

fn select_all(editor: &mut Editor) {
    editor.selection = (0..editor.blocks.len())
        .map(Sel::Block)
        .chain(editor.props.iter().map(|p| Sel::Prop(p.id)))
        .chain((0..editor.spawns.len()).map(Sel::Spawn))
        .chain((0..editor.markers.len()).map(Sel::Marker))
        .collect();
}

fn shortcuts(ctx: &egui::Context, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>, action: &mut Option<FileAction>) {
    if ctx.egui_wants_keyboard_input() || editor.flying || editor.orbit.is_some() {
        return;
    }
    // macOS turns Cmd+C / X / V into these events rather than key presses.
    let (copy, cut, paste) = ctx.input(|i| {
        (
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
        )
    });
    if copy {
        editor.copy_selection(catalog);
    } else if cut {
        if editor.copy_selection(catalog) {
            editor.delete_selection();
        }
    } else if paste {
        let at = editor.cursor_point.unwrap_or(editor.camera.position + *editor.camera.transform().forward() * 256.0);
        editor.paste(at);
    }
    let clipboard_event = copy || cut || paste;
    ctx.input_mut(|i| {
        let cmd = i.modifiers.command;
        let shift = i.modifiers.shift;
        let hit = |k: Key| i.key_pressed(k);
        if cmd && hit(Key::Z) {
            if shift { editor.redo() } else { editor.undo() }
        } else if cmd && hit(Key::Y) {
            editor.redo();
        } else if cmd && hit(Key::S) {
            *action = Some(FileAction::Save(None));
        } else if cmd && hit(Key::B) {
            *action = Some(FileAction::Build(None));
        } else if cmd && hit(Key::D) {
            editor.duplicate_selection();
        } else if clipboard_event && cmd && (hit(Key::C) || hit(Key::X) || hit(Key::V)) {
            // Done above from the event.
        } else if cmd && hit(Key::C) {
            editor.copy_selection(catalog);
        } else if cmd && hit(Key::X) {
            if editor.copy_selection(catalog) {
                editor.delete_selection();
            }
        } else if cmd && hit(Key::V) {
            let at = editor.cursor_point.unwrap_or(editor.camera.position + *editor.camera.transform().forward() * 256.0);
            editor.paste(at);
        } else if cmd && hit(Key::H) {
            editor.show_history = !editor.show_history;
        } else if cmd && hit(Key::A) {
            select_all(editor);
        } else if cmd && hit(Key::G) {
            if shift {
                editor.set_group("");
            } else if !editor.selection.is_empty() {
                editor.group_name = Some(String::new());
            }
        } else if cmd && hit(Key::L) {
            if shift {
                editor.locked.clear();
                editor.status = "unlocked everything".into();
            } else {
                lock_selection(editor);
            }
        } else if hit(Key::Delete) || hit(Key::Backspace) {
            editor.delete_selection();
        } else if hit(Key::Escape) {
            if editor.thumbs_running {
                editor.make_thumbs = Some(false);
            }
            if editor.placing.take().is_none() {
                editor.selection.clear();
            }
            editor.drag = None;
        } else if hit(Key::F5) {
            if editor.playtest.is_some() {
                editor.stop_playtest();
            } else if shift {
                *action = Some(FileAction::PlayTest(PlayHow::Test(Some(camera_spot(editor)))));
            } else {
                *action = Some(FileAction::PlayTest(PlayHow::Test(None)));
            }
        } else if hit(Key::F1) {
            editor.show_help = !editor.show_help;
        } else if !cmd && hit(Key::Q) {
            editor.tool = Tool::Select;
        } else if !cmd && hit(Key::W) {
            editor.tool = Tool::Move;
        } else if !cmd && hit(Key::E) {
            editor.tool = Tool::Rotate;
        } else if !cmd && hit(Key::R) {
            editor.tool = Tool::Scale;
        } else if !cmd && hit(Key::G) {
            editor.select_touching();
        } else if !cmd && hit(Key::T) {
            top_view(editor, catalog);
        } else if !cmd && hit(Key::M) {
            editor.measuring = !editor.measuring;
            editor.measure = (None, None);
            editor.status = if editor.measuring { "measuring: click two points (M to stop)".into() } else { "measuring off".into() };
        } else if !cmd && hit(Key::F) {
            super::frame_selection(editor, catalog);
        } else if hit(Key::OpenBracket) {
            editor.grid = editor.grid.saturating_sub(1);
        } else if hit(Key::CloseBracket) {
            editor.grid = (editor.grid + 1).min(GRIDS.len() - 1);
        }
    });
}

/// What is under a ray: the nearest thing, or nothing when the ground (a
/// retail copy's world that is no object) is nearer. World objects are
/// found as the ray meets them.
fn pick(editor: &mut Editor, catalog: Option<&SandboxPropCatalog>, eye: Vec3, dir: Vec3) -> Option<(Sel, f32)> {
    // Map geometry counts as a little farther off, so a model standing in
    // a wall or on a floor wins a near tie with it.
    let locked = editor.locked.clone();
    let world_hit = world_pick(editor, eye, dir)
        .filter(|(sel, _)| sel.is_none_or(|s| !locked.contains(&s)))
        .map(|(sel, t)| (sel, t + 8.0));
    let mut best: Option<(Option<Sel>, f32)> = world_hit;
    let mut consider = |sel: Sel, t: f32| {
        if locked.contains(&sel) {
            return;
        }
        if best.is_none_or(|(_, bt)| t < bt) {
            best = Some((Some(sel), t));
        }
    };
    for (i, b) in editor.blocks.iter().enumerate() {
        // Ground and map-wide floors are picked from the outliner, so a
        // click on the ground does not grab the whole floor.
        if is_floor(b) {
            continue;
        }
        if let Some((t, _, _)) = view::ray_box(eye, dir, b.min, b.max) {
            consider(Sel::Block(i), t);
        }
    }
    if editor.show_spawns {
        for (i, s) in editor.spawns.iter().enumerate() {
            let min = [0, 1, 2].map(|a| s.origin[a] + SPAWN_MINS[a]);
            let max = [0, 1, 2].map(|a| s.origin[a] + SPAWN_MAXS[a]);
            if let Some((t, _, _)) = view::ray_box(eye, dir, min, max) {
                // Spawns sit inside floors' tops; win ties against them.
                consider(Sel::Spawn(i), t - 1.0);
            }
        }
    }
    for (i, m) in editor.markers.iter().enumerate() {
        let (min, max) = m.bounds();
        // A volume is picked by its outline only from outside it.
        if let Some((t, _, _)) = view::ray_box(eye, dir, min.to_array(), max.to_array())
            && t > 0.0
        {
            consider(Sel::Marker(i), t - 1.0);
        }
    }
    for (i, model) in editor.host.iter().enumerate().take(editor.host_models) {
        let edit = assets::sandbox::host_models::edit_for(&editor.host_edits, model);
        if edit.is_some_and(|e| e.hidden) {
            continue;
        }
        let (origin, angles, scale) = assets::sandbox::host_models::pose(model, edit);
        // Very large models (terrain chunks, skyline) would catch every click.
        let span = (0..3).map(|a| (model.maxs[a] - model.mins[a]) * scale).fold(0.0f32, f32::max);
        if span > 3000.0 {
            continue;
        }
        if let Some(t) = view::ray_oriented(eye, dir, Vec3::from_array(origin), host_rotation(angles), scale, model.mins, model.maxs) {
            consider(Sel::Host(i), t);
        }
    }
    if let Some(catalog) = catalog {
        for p in &editor.props {
            let Some(def) = catalog.0.get(usize::from(p.def)) else { continue };
            if let Some(t) = view::ray_oriented(eye, dir, Vec3::from_array(p.origin), p.rotation(), p.scale_factor(), def.mins, def.maxs) {
                consider(Sel::Prop(p.id), t - 0.5);
            }
        }
    }
    // A locked piece lets the click through to what is behind it.
    best.and_then(|(sel, t)| Some((sel?, t)))
}

/// The ray against a retail copy's drawn world: the world object it meets
/// (`None` inside for ground), and how far. Edited objects are met where
/// their edits put them; hidden ones not at all.
fn world_pick(editor: &mut Editor, eye: Vec3, dir: Vec3) -> Option<(Option<Sel>, f32)> {
    let world = editor.world.clone()?;
    let mut posed: Vec<usize> = Vec::new();
    let mut skip = std::collections::HashSet::new();
    for (&i, object) in &editor.world_objects {
        let Some(edit) = editor.host_edit(i) else { continue };
        skip.extend(object.faces.iter().copied());
        if !edit.hidden {
            posed.push(i);
        }
    }
    let mut best: Option<(Option<Sel>, f32)> = None;
    if let Some((face, t)) = world.0.ray(eye, dir, &|f| skip.contains(&f)) {
        best = Some((editor.world_object(face).map(Sel::Host), t));
    }
    for i in posed {
        let model = &editor.host[i];
        let (origin, angles, scale) = editor.host_pose(i);
        let turn = host_rotation(angles).inverse();
        let scale = scale.max(1e-3);
        let local_eye = Vec3::from_array(model.origin) + turn * (eye - Vec3::from_array(origin)) / scale;
        let Some(object) = editor.world_objects.get(&i) else { continue };
        if let Some(t) = world.0.ray_faces(&object.faces, local_eye, turn * dir) {
            let t = t * scale;
            if best.is_none_or(|(_, bt)| t < bt) {
                best = Some((Some(Sel::Host(i)), t));
            }
        }
    }
    best
}

/// Map geometry with more faces than this shows its box only.
const WIRE_FACES: usize = 3000;

/// A block wider than this both ways is ground, not something to grab.
const FLOOR_SPAN: f32 = 4096.0;

fn is_floor(b: &Block) -> bool {
    b.max[0] - b.min[0] >= FLOOR_SPAN && b.max[1] - b.min[1] >= FLOOR_SPAN
}

/// Where a click would put a new thing: the point, and the face's normal.
fn place_point(
    editor: &Editor,
    eye: Vec3,
    dir: Vec3,
    trace: &dyn Fn(Vec3, Vec3) -> Option<(f32, Vec3)>,
) -> (Vec3, Vec3) {
    let mut best = trace(eye, dir);
    for b in &editor.blocks {
        if let Some((t, axis, sign)) = view::ray_box(eye, dir, b.min, b.max)
            && best.is_none_or(|(bt, _)| t < bt)
        {
            let mut n = Vec3::ZERO;
            n[axis] = sign;
            best = Some((t, n));
        }
    }
    match best {
        Some((t, n)) => (eye + dir * t, n),
        None => (eye + dir * 512.0, Vec3::Z),
    }
}

/// The new block a click would place.
fn ghost_block(editor: &Editor, point: Vec3, normal: Vec3) -> Block {
    let grid = editor.grid().max(1.0);
    let size = editor.new_size;
    let axis = (0..3).max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(2);
    let sign = normal[axis].signum();
    let mut min = [0, 1, 2].map(|a| view::snap(point[a] - size[a] * 0.5, grid));
    let face = (point[axis] * 2.0).round() * 0.5;
    min[axis] = if sign >= 0.0 { face } else { face - size[axis] };
    Block {
        min,
        max: [0, 1, 2].map(|a| min[a] + size[a]),
        look: editor.new_look.clone(),
        ramp: RAMPS[editor.new_ramp].map(str::to_owned),
        shape: editor.new_shape,
        ..Default::default()
    }
}

fn ghost_prop(editor: &Editor, catalog: Option<&SandboxPropCatalog>, def: u16, point: Vec3) -> PropState {
    let grid = editor.grid();
    let lift = catalog.and_then(|c| c.0.get(usize::from(def))).map_or(0.0, |d| -d.mins[2]);
    PropState {
        id: 0,
        def,
        origin: [view::snap(point.x, grid), view::snap(point.y, grid), point.z + lift],
        angles: [0.0, 0.0, 0.0],
        scale: sim::SANDBOX_PROP_SCALE_ONE,
    }
}

/// A block's outline: its box, or the outline of its shape.
fn block_edges(canvas: &Canvas, b: &Block, stroke: Stroke) {
    match b.shape {
        Some(Shape::Cylinder) => {
            let corners = b.cylinder_corners();
            let n = corners.len();
            for k in 0..n {
                let (p, q) = (corners[k], corners[(k + 1) % n]);
                for z in [b.min[2], b.max[2]] {
                    canvas.line(Vec3::new(p[0], p[1], z), Vec3::new(q[0], q[1], z), stroke);
                }
                if k % 4 == 0 {
                    canvas.line(Vec3::new(p[0], p[1], b.min[2]), Vec3::new(p[0], p[1], b.max[2]), stroke);
                }
            }
        }
        Some(Shape::Terrain) => {
            let (n, h) = b.terrain_grid();
            let step = if n > 24 { 2 } else { 1 };
            let p = |i: usize, j: usize| Vec3::from_array(b.terrain_point(n, &h, i, j));
            for k in (0..=n).step_by(step) {
                for m in 0..n {
                    canvas.line(p(m, k), p(m + 1, k), stroke);
                    canvas.line(p(k, m), p(k, m + 1), stroke);
                }
            }
        }
        Some(Shape::Sphere) => {
            for (k, q) in b.sphere_quads().iter().enumerate() {
                // Rings, and every fourth meridian.
                canvas.line(Vec3::from_array(q[0]), Vec3::from_array(q[1]), stroke);
                if k % 4 == 0 {
                    canvas.line(Vec3::from_array(q[1]), Vec3::from_array(q[2]), stroke);
                }
            }
        }
        Some(_) => {
            for part in b.parts() {
                canvas.edges(&view::box_corners(part.min, part.max), stroke);
            }
        }
        None => canvas.edges(&block_corners(b), stroke),
    }
}

fn block_corners(b: &Block) -> [Vec3; 8] {
    match b.rise() {
        Some(r) => view::ramp_corners(b.min, b.max, r.axis, r.positive),
        None => view::box_corners(b.min, b.max),
    }
}

fn look_colour(look: &str) -> Color32 {
    let l = look.to_ascii_lowercase();
    let pick = |words: &[&str]| words.iter().any(|w| l.contains(w));
    if pick(&["grass", "foliage"]) {
        Color32::from_rgb(90, 160, 70)
    } else if pick(&["brick", "rust"]) {
        Color32::from_rgb(170, 80, 55)
    } else if pick(&["wood"]) {
        Color32::from_rgb(150, 110, 70)
    } else if pick(&["water", "glass"]) {
        Color32::from_rgb(80, 150, 220)
    } else if pick(&["metal", "corrugated", "container"]) {
        Color32::from_rgb(140, 150, 160)
    } else if pick(&["dirt", "sand"]) {
        Color32::from_rgb(150, 120, 80)
    } else {
        Color32::from_rgb(170, 170, 165)
    }
}

/// The scene: drawing, picking, placing and dragging.
#[allow(clippy::too_many_arguments)]
fn scene(
    ctx: &egui::Context,
    editor: &mut Editor,
    catalog: Option<&SandboxPropCatalog>,
    view: &View,
    painter: &egui::Painter,
    viewport: Rect,
    over_scene: bool,
    trace: &dyn Fn(Vec3, Vec3) -> Option<(f32, Vec3)>,
) {
    let canvas = Canvas { view: *view, painter };
    let (pointer, pressed, down, released, modifiers) = ctx.input(|i| {
        (
            i.pointer.latest_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.modifiers,
        )
    });
    let ray = pointer.map(|p| view.ray(p));
    let eye = view.eye;

    let gizmo = gizmo_for(editor, catalog);
    let hover_handle = match (&gizmo, pointer) {
        (Some(g), Some(p)) if over_scene && editor.drag.is_none() && editor.placing.is_none() => g.hit(view, p),
        _ => None,
    };
    let hover_pick = match ray {
        Some(dir) if over_scene && hover_handle.is_none() && editor.drag.is_none() => pick(editor, catalog, eye, dir),
        _ => None,
    };

    // What orbiting turns around: the selection, else what is in the middle
    // of the view.
    editor.focus_point = match super::selection_bounds(editor, catalog) {
        Some((min, max)) => Some((Vec3::from_array(min) + Vec3::from_array(max)) * 0.5),
        None => Some(place_point(editor, eye, view.fwd, trace).0),
    };

    editor.cursor_point = ray.filter(|_| over_scene).map(|dir| place_point(editor, eye, dir, trace).0);

    // A prop dragged in from the asset browser lands where it is let go.
    if editor.asset_drag && released {
        editor.asset_drag = false;
        if over_scene && let (Some(Placing::Prop(def)), Some(dir)) = (editor.placing.clone(), ray) {
            let (point, _) = place_point(editor, eye, dir, trace);
            editor.change();
            let prop = ghost_prop(editor, catalog, def, point);
            editor.selection.clear();
            editor.ops.push(PropOp::Place { prop, select: true, replaces: None });
            editor.grouping = false;
        }
        editor.placing = None;
    }

    // `editor pick`: a click in the middle of the view, for scripted tests.
    if std::mem::take(&mut editor.pick_center) {
        let got = pick(editor, catalog, eye, view.fwd);
        diag::info!(Console, "editor: pick at view centre -> {:?} ({} map models)", got, editor.host.len());
        editor.selection = got.map_or_else(Vec::new, |(sel, _)| vec![sel]);
    }

    let sculpting = over_scene && !editor.flying && editor.orbit.is_none() && !modifiers.alt && sculpt_scene(ctx, editor, &canvas, ray, eye, down);
    // Measuring: clicks set the two ends.
    let measuring = editor.measuring && over_scene && !editor.flying && editor.orbit.is_none() && !modifiers.alt;
    if measuring
        && pressed
        && let Some(dir) = ray
    {
        let (point, _) = place_point(editor, eye, dir, trace);
        editor.measure = match editor.measure {
            (Some(a), None) => (Some(a), Some(point)),
            _ => (Some(point), None),
        };
    }
    if editor.measuring {
        draw_measure(&canvas, editor.measure, editor.cursor_point);
    }
    // Clicks (Alt + left is the camera's).
    if over_scene && !editor.flying && editor.orbit.is_none() && !modifiers.alt && pressed && !sculpting && !measuring {
        if let (Some(placing), Some(dir)) = (editor.placing.clone(), ray) {
            let (point, normal) = place_point(editor, eye, dir, trace);
            editor.change();
            match placing {
                Placing::Block => {
                    let block = ghost_block(editor, point, normal);
                    editor.blocks.push(block);
                    editor.selection = vec![Sel::Block(editor.blocks.len() - 1)];
                }
                Placing::Spawn => {
                    editor.spawns.push(Spawn {
                        origin: point.to_array(),
                        yaw: editor.camera.yaw.to_degrees().rem_euclid(360.0),
                        ..Default::default()
                    });
                    editor.selection = vec![Sel::Spawn(editor.spawns.len() - 1)];
                }
                Placing::Prefab(name) => {
                    let grid = editor.grid();
                    let at = Vec3::new(view::snap(point.x, grid), view::snap(point.y, grid), point.z);
                    if let Some(prefab) = editor.prefab(&name) {
                        editor.place_prefab(&prefab, at, catalog);
                    }
                }
                Placing::Library(name) => {
                    let grid = editor.grid();
                    let yaw = editor.camera.yaw.to_degrees().rem_euclid(360.0);
                    let mut placed = layout::PlacedProp::new(&name, [view::snap(point.x, grid), view::snap(point.y, grid), point.z], yaw);
                    placed.yaw = (placed.yaw / 15.0).round() * 15.0;
                    editor.pending_library.push(placed);
                    editor.placing = None;
                    editor.status = format!("placing `{name}` from another map: saving and building so it loads…");
                    editor.pending_action = Some(FileAction::Build(None));
                }
                Placing::Marker(kind) => {
                    let grid = editor.grid();
                    let at = Vec3::new(view::snap(point.x, grid), view::snap(point.y, grid), point.z);
                    let yaw = editor.camera.yaw.to_degrees().rem_euclid(360.0);
                    let marker = kind.make(at, yaw, &editor.default_name(kind));
                    editor.markers.push(marker);
                    editor.selection = vec![Sel::Marker(editor.markers.len() - 1)];
                }
                Placing::Prop(def) => {
                    let prop = ghost_prop(editor, catalog, def, point);
                    editor.selection.clear();
                    editor.ops.push(PropOp::Place { prop, select: true, replaces: None });
                }
            }
            editor.grouping = false;
            if !modifiers.shift {
                editor.placing = None;
            }
        } else if let (Some(handle), Some(g), Some(p)) = (hover_handle, &gizmo, pointer) {
            start_drag(editor, handle, g, view, p);
            // Cmd/Ctrl on a side handle: both sides move.
            if let Some(drag) = editor.drag.as_mut() {
                drag.symmetric = modifiers.command;
            }
        } else if let Some((sel, _)) = hover_pick {
            if let Sel::Host(i) = sel
                && let Some(m) = editor.host.get(i)
            {
                let size: Vec<i32> = (0..3).map(|a| (m.maxs[a] - m.mins[a]) as i32).collect();
                diag::debug!(Console, "editor: clicked map model {i} `{}` size {size:?}", m.model);
            } else {
                diag::debug!(Console, "editor: clicked {sel:?}");
            }
            toggle(editor, sel, modifiers.shift || modifiers.command);
        } else if let Some(p) = pointer {
            if !(modifiers.shift || modifiers.command) {
                editor.selection.clear();
            }
            editor.band = Some(p);
        }
    }
    // A double click selects every instance of the asset.
    if over_scene
        && !modifiers.alt
        && editor.placing.is_none()
        && ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
        && let Some((sel, _)) = hover_pick
        && same_asset(editor, sel).len() > 1
    {
        editor.selection = same_asset(editor, sel);
        editor.status = format!("{} of the same asset selected", editor.selection.len());
    }
    if down && editor.orbit.is_none() && let (Some(dir), Some(p)) = (ray, pointer) {
        update_drag(editor, view, eye, dir, p);
    }
    if released || !down {
        if editor.drag.take().is_some() {
            editor.grouping = false;
        }
        if let (Some(start), Some(end)) = (editor.band.take(), pointer) {
            let rect = Rect::from_two_pos(start, end);
            if rect.width() > 4.0 || rect.height() > 4.0 {
                band_select(editor, catalog, view, rect);
            }
        }
    }

    // A right click (not a fly) opens the scene's menu.
    let (right_pressed, right_released) = ctx.input(|i| {
        (i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.button_released(egui::PointerButton::Secondary))
    });
    if right_pressed && over_scene && let Some(p) = pointer {
        editor.right_press = Some((p, editor.now));
        editor.context = None;
    }
    if right_released && let Some((at, when)) = editor.right_press.take() {
        let still = pointer.is_none_or(|p| (p - at).length() < 6.0);
        if still && editor.now - when < 0.35 {
            let point = view_ray_point(editor, view, at, trace);
            editor.context = Some((at, point));
        }
    }
    context_menu(ctx, editor, catalog);

    // Nothing drawn over the scene while its picture is taken.
    if editor.prefab_shot.is_some() {
        return;
    }
    // Drawing.
    let selected = |s: Sel| editor.selection.contains(&s);
    let hovered = |s: Sel| hover_pick.is_some_and(|(h, _)| h == s);
    // Blocks the world was built with but the editor removed.
    for b in editor.built.iter().filter(|b| !editor.blocks.contains(b)) {
        block_edges(&canvas, b, Stroke::new(1.5, REMOVED));
    }
    let mut plain: Vec<(f32, usize)> = Vec::new();
    for (i, b) in editor.blocks.iter().enumerate() {
        let c = block_corners(b);
        let unbuilt = !editor.built.contains(b);
        if unbuilt {
            canvas.faces(&c, look_colour(&b.look).gamma_multiply(0.35));
        }
        if selected(Sel::Block(i)) {
            canvas.faces(&c, SELECTED.gamma_multiply(0.08));
            block_edges(&canvas, b, Stroke::new(2.0, SELECTED));
        } else if hovered(Sel::Block(i)) {
            block_edges(&canvas, b, Stroke::new(1.5, HOVERED));
        } else if unbuilt {
            block_edges(&canvas, b, Stroke::new(1.5, UNBUILT));
        } else if editor.show_outlines {
            let centre = (Vec3::from_array(b.min) + Vec3::from_array(b.max)) * 0.5;
            plain.push(((centre - eye).length_squared(), i));
        }
    }
    plain.sort_by(|a, b| a.0.total_cmp(&b.0));
    for &(_, i) in plain.iter().take(OUTLINE_LIMIT) {
        block_edges(&canvas, &editor.blocks[i], Stroke::new(1.0, Color32::from_white_alpha(28)));
    }
    if editor.show_spawns {
        for (i, s) in editor.spawns.iter().enumerate() {
            let min = [0, 1, 2].map(|a| s.origin[a] + SPAWN_MINS[a]);
            let max = [0, 1, 2].map(|a| s.origin[a] + SPAWN_MAXS[a]);
            let colour = if selected(Sel::Spawn(i)) { SELECTED } else if hovered(Sel::Spawn(i)) { HOVERED } else { SPAWN };
            canvas.edges(&view::box_corners(min, max), Stroke::new(1.5, colour));
            let o = Vec3::from_array(s.origin) + Vec3::Z * 36.0;
            let yaw = s.yaw.to_radians();
            let tip = o + Vec3::new(yaw.cos(), yaw.sin(), 0.0) * 40.0;
            canvas.line(o, tip, Stroke::new(2.0, colour));
        }
    }
    if editor.show_collision {
        editor.collision.draw(&canvas, eye);
    }
    if editor.show_bot_paths {
        draw_bot_paths(&canvas, editor.bot_graph.as_deref(), eye);
    }
    for (i, m) in editor.markers.iter().enumerate() {
        draw_marker(&canvas, m, selected(Sel::Marker(i)), hovered(Sel::Marker(i)));
    }
    if let Some(catalog) = catalog {
        for p in &editor.props {
            let (sel, hov) = (selected(Sel::Prop(p.id)), hovered(Sel::Prop(p.id)));
            if !sel && !hov {
                continue;
            }
            let Some(def) = catalog.0.get(usize::from(p.def)) else { continue };
            let c = view::oriented_corners(Vec3::from_array(p.origin), p.rotation(), p.scale_factor(), def.mins, def.maxs);
            canvas.edges(&c, Stroke::new(if sel { 2.0 } else { 1.5 }, if sel { SELECTED } else { HOVERED }));
        }
    }
    // Map models: the selected and aimed, and edits not built yet (red where
    // the world still has them, orange where they are going).
    for (i, model) in editor.host.iter().enumerate() {
        let now = assets::sandbox::host_models::edit_for(&editor.host_edits, model);
        let built = assets::sandbox::host_models::edit_for(&editor.host_built, model);
        let (sel, hov) = (selected(Sel::Host(i)), hovered(Sel::Host(i)));
        let pending = now != built;
        if !sel && !hov && !pending {
            continue;
        }
        let hidden = now.is_some_and(|e| e.hidden);
        if pending && !built.is_some_and(|e| e.hidden) {
            canvas.edges(&model.corners(built), Stroke::new(1.0, REMOVED));
        }
        if hidden {
            if sel {
                canvas.edges(&model.corners(now), Stroke::new(1.5, SELECTED.gamma_multiply(0.5)));
            }
            continue;
        }
        let colour = if sel { SELECTED } else if hov { HOVERED } else { UNBUILT };
        // A wire is shown as itself: its box would fill the space it spans.
        let wire = editor
            .world
            .as_ref()
            .zip(editor.world_objects.get(&i))
            .is_some_and(|(world, object)| world.0.is_wire(&object.faces));
        if !wire {
            canvas.edges(&model.corners(now), Stroke::new(if sel { 2.0 } else { 1.5 }, colour));
        }
        // Map geometry: its faces' edges too, so its shape shows.
        if (sel || hov)
            && let (Some(world), Some(object)) = (editor.world.as_ref(), editor.world_objects.get(&i))
            && object.faces.len() <= WIRE_FACES
        {
            let (origin, angles, scale) = assets::sandbox::host_models::pose(model, now);
            let turn = host_rotation(angles);
            let from = Vec3::from_array(model.origin);
            let place = |p: [f32; 3]| Vec3::from_array(origin) + turn * (Vec3::from_array(p) - from) * scale;
            let stroke = if wire { Stroke::new(3.0, colour) } else { Stroke::new(1.0, colour.gamma_multiply(0.5)) };
            for &f in &object.faces {
                let t = world.0.faces[f as usize].map(place);
                canvas.line(t[0], t[1], stroke);
                canvas.line(t[1], t[2], stroke);
                canvas.line(t[2], t[0], stroke);
            }
        }
    }

    // What a click would place.
    if (over_scene || editor.asset_drag) && !editor.flying && let (Some(placing), Some(dir)) = (editor.placing.clone(), ray) {
        let (point, normal) = place_point(editor, eye, dir, trace);
        match placing {
            Placing::Block => {
                let b = ghost_block(editor, point, normal);
                let c = block_corners(&b);
                canvas.faces(&c, GHOST.gamma_multiply(0.2));
                block_edges(&canvas, &b, Stroke::new(2.0, GHOST));
            }
            Placing::Spawn => {
                let min = [0, 1, 2].map(|a| point[a] + SPAWN_MINS[a]);
                let max = [0, 1, 2].map(|a| point[a] + SPAWN_MAXS[a]);
                canvas.edges(&view::box_corners(min, max), Stroke::new(2.0, GHOST));
            }
            Placing::Library(_) => {
                let p = point.to_array();
                canvas.edges(&view::box_corners([p[0] - 24.0, p[1] - 24.0, p[2]], [p[0] + 24.0, p[1] + 24.0, p[2] + 48.0]), Stroke::new(2.0, GHOST));
            }
            Placing::Prefab(name) => {
                if let Some((lo, hi)) = editor.prefab(&name).and_then(|p| p.bounds()) {
                    let grid = editor.grid();
                    let at = Vec3::new(view::snap(point.x, grid), view::snap(point.y, grid), point.z);
                    let c = view::box_corners((at + Vec3::from_array(lo)).to_array(), (at + Vec3::from_array(hi)).to_array());
                    canvas.faces(&c, GHOST.gamma_multiply(0.12));
                    canvas.edges(&c, Stroke::new(2.0, GHOST));
                }
            }
            Placing::Marker(kind) => {
                let marker = kind.make(point, editor.camera.yaw.to_degrees(), &editor.default_name(kind));
                let (min, max) = marker.bounds();
                canvas.edges(&view::box_corners(min.to_array(), max.to_array()), Stroke::new(2.0, GHOST));
            }
            Placing::Prop(def) => {
                let prop = ghost_prop(editor, catalog, def, point);
                if let Some(d) = catalog.and_then(|c| c.0.get(usize::from(def))) {
                    let c = view::oriented_corners(Vec3::from_array(prop.origin), prop.rotation(), 1.0, d.mins, d.maxs);
                    canvas.faces(&c, GHOST.gamma_multiply(0.15));
                    canvas.edges(&c, Stroke::new(2.0, GHOST));
                }
            }
        }
    }
    if let Some(g) = &gizmo {
        g.draw(&canvas, hover_handle, editor.drag.as_ref().map(|d| d.handle));
    }
    if let (Some(start), Some(end)) = (editor.band, pointer) {
        let rect = Rect::from_two_pos(start, end);
        painter.rect(rect, 0.0, Color32::from_rgba_unmultiplied(120, 170, 255, 30), Stroke::new(1.0, Color32::from_rgb(120, 170, 255)), egui::StrokeKind::Inside);
    }
    if editor.flying {
        painter.text(viewport.left_top() + egui::vec2(10.0, 10.0), egui::Align2::LEFT_TOP, "Flying — WASD, Q/E, Shift, wheel = speed", egui::FontId::proportional(13.0), Color32::from_white_alpha(200));
    }
}

/// Where a camera test stands the player: under the camera, facing its way.
fn camera_spot(editor: &Editor) -> ([f32; 3], f32) {
    let p = editor.camera.position;
    ([p.x, p.y, p.z - 60.0], editor.camera.yaw.to_degrees().rem_euclid(360.0))
}

/// The world point under a screen point.
fn view_ray_point(editor: &Editor, view: &View, at: Pos2, trace: &dyn Fn(Vec3, Vec3) -> Option<(f32, Vec3)>) -> Option<Vec3> {
    let dir = view.ray(at);
    let (point, normal) = place_point(editor, view.eye, dir, trace);
    // Standing on what was clicked.
    (normal.z > 0.3).then_some(point).or(Some(point + Vec3::Z * 4.0))
}

fn context_menu(ctx: &egui::Context, editor: &mut Editor, catalog: Option<&SandboxPropCatalog>) {
    let Some((at, point)) = editor.context else { return };
    let mut close = false;
    let mut action: Option<FileAction> = None;
    let area = egui::Area::new(egui::Id::new("editor_context")).order(Order::Foreground).fixed_pos(at).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(190.0);
            let yaw = editor.camera.yaw.to_degrees().rem_euclid(360.0);
            if let Some(p) = point
                && ui.button("▶ Test from here").clicked()
            {
                action = Some(FileAction::PlayTest(PlayHow::Test(Some(([p.x, p.y, p.z + 2.0], yaw)))));
                close = true;
            }
            if ui.button("▶ Test from the camera").clicked() {
                action = Some(FileAction::PlayTest(PlayHow::Test(Some(camera_spot(editor)))));
                close = true;
            }
            if ui.button(format!("▶ Play as {}", PLAY_MODES[editor.play_mode].0)).clicked() {
                action = Some(FileAction::PlayTest(PlayHow::Play));
                close = true;
            }
            ui.separator();
            if let Some(p) = point
                && ui.add_enabled(editor.clipboard.is_some(), egui::Button::new("Paste here")).clicked()
            {
                editor.paste(p);
                close = true;
            }
            if let Some(p) = point
                && ui.button("Add a spawn here").clicked()
            {
                editor.change();
                editor.spawns.push(Spawn { origin: p.to_array(), yaw, ..Default::default() });
                editor.selection = vec![Sel::Spawn(editor.spawns.len() - 1)];
                editor.grouping = false;
                close = true;
            }
            if !editor.selection.is_empty() {
                if ui.button("Frame selection").clicked() {
                    super::frame_selection(editor, catalog);
                    close = true;
                }
                if ui.button("Delete selection").clicked() {
                    editor.delete_selection();
                    close = true;
                }
            }
        });
    });
    // A click anywhere else closes it.
    let clicked_off = ctx.input(|i| i.pointer.any_pressed())
        && ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| !area.response.rect.contains(p));
    if close || clicked_off || ctx.input(|i| i.key_pressed(Key::Escape)) {
        editor.context = None;
    }
    if let Some(action) = action {
        editor.pending_action = Some(action);
    }
}

fn gizmo_for(editor: &Editor, catalog: Option<&SandboxPropCatalog>) -> Option<Gizmo> {
    if editor.tool == Tool::Select || editor.selection.is_empty() {
        return None;
    }
    let (min, max) = super::selection_bounds(editor, catalog)?;
    let pivot = match editor.selection.as_slice() {
        [Sel::Prop(id)] => editor.props.iter().find(|p| p.id == *id).map(|p| Vec3::from_array(p.origin))?,
        [Sel::Spawn(i)] => Vec3::from_array(editor.spawns.get(*i)?.origin),
        [Sel::Marker(i)] => editor.markers.get(*i)?.origin(),
        [Sel::Host(i)] if *i < editor.host.len() => Vec3::from_array(editor.host_pose(*i).0),
        _ => (Vec3::from_array(min) + Vec3::from_array(max)) * 0.5,
    };
    let bounds = match editor.selection.as_slice() {
        [Sel::Block(i)] => editor.blocks.get(*i).map(|b| (b.min, b.max)),
        [Sel::Marker(i)] => match editor.markers.get(*i) {
            Some(Marker::Volume(v)) => Some((v.min, v.max)),
            _ => None,
        },
        _ => None,
    };
    Some(Gizmo { pivot, tool: editor.tool, bounds })
}

fn start_drag(editor: &mut Editor, handle: Handle, gizmo: &Gizmo, view: &View, at: Pos2) {
    let dir = view.ray(at);
    let eye = view.eye;
    let (start, start_angle) = match handle {
        Handle::Axis(a) => (Vec3::splat(view::axis_param(gizmo.pivot, AXES[a], eye, dir).unwrap_or(0.0)), 0.0),
        Handle::Plane(a) => (view::ray_plane(eye, dir, gizmo.pivot, AXES[a]).unwrap_or(gizmo.pivot), 0.0),
        Handle::Ring(a) => {
            let p = view::ray_plane(eye, dir, gizmo.pivot, AXES[a]).unwrap_or(gizmo.pivot + AXES[(a + 1) % 3]);
            (p, view::angle_about(gizmo.pivot, a, p))
        }
        Handle::Side(a, high) => {
            let (min, max) = gizmo.bounds.unwrap_or(([0.0; 3], [0.0; 3]));
            let mut face = (Vec3::from_array(min) + Vec3::from_array(max)) * 0.5;
            face[a] = if high { max[a] } else { min[a] };
            (Vec3::splat(view::axis_param(face, AXES[a], eye, dir).unwrap_or(0.0)), 0.0)
        }
        Handle::Uniform => (Vec3::ZERO, 0.0),
    };
    let mut blocks = Vec::new();
    let mut spawns = Vec::new();
    let mut markers = Vec::new();
    let mut props = Vec::new();
    let mut hosts = Vec::new();
    for sel in &editor.selection {
        match *sel {
            Sel::Block(i) => blocks.extend(editor.blocks.get(i).map(|b| (i, b.clone()))),
            Sel::Spawn(i) => spawns.extend(editor.spawns.get(i).map(|s| (i, *s))),
            Sel::Marker(i) => markers.extend(editor.markers.get(i).map(|m| (i, m.clone()))),
            Sel::Prop(id) => props.extend(editor.props.iter().find(|p| p.id == id).copied()),
            Sel::Host(i) if i < editor.host.len() => hosts.push((i, editor.host_pose(i))),
            Sel::Host(_) => {}
        }
    }
    editor.change();
    editor.drag = Some(Drag { handle, pivot: gizmo.pivot, start, start_angle, blocks, spawns, markers, props, hosts, screen_start: at, symmetric: false });
}

fn update_drag(editor: &mut Editor, view: &View, eye: Vec3, dir: Vec3, at: Pos2) {
    let Some(drag) = editor.drag.clone() else { return };
    let grid = editor.grid();
    let step = editor.angle();
    match drag.handle {
        Handle::Axis(_) | Handle::Plane(_) => {
            let offset = match drag.handle {
                Handle::Axis(a) => {
                    let Some(t) = view::axis_param(drag.pivot, AXES[a], eye, dir) else { return };
                    AXES[a] * view::snap(t - drag.start.x, grid)
                }
                Handle::Plane(a) => {
                    let Some(p) = view::ray_plane(eye, dir, drag.pivot, AXES[a]) else { return };
                    let mut d = p - drag.start;
                    d[a] = 0.0;
                    Vec3::new(view::snap(d.x, grid), view::snap(d.y, grid), view::snap(d.z, grid))
                }
                _ => Vec3::ZERO,
            };
            for (i, b) in &drag.blocks {
                if let Some(block) = editor.blocks.get_mut(*i) {
                    block.min = [0, 1, 2].map(|a| b.min[a] + offset[a]);
                    block.max = [0, 1, 2].map(|a| b.max[a] + offset[a]);
                }
            }
            for (i, s) in &drag.spawns {
                if let Some(spawn) = editor.spawns.get_mut(*i) {
                    spawn.origin = [0, 1, 2].map(|a| s.origin[a] + offset[a]);
                }
            }
            for (i, m) in &drag.markers {
                if let Some(marker) = editor.markers.get_mut(*i) {
                    let mut moved = m.clone();
                    moved.shift(offset);
                    *marker = moved;
                }
            }
            for p in &drag.props {
                let moved = PropState { origin: [0, 1, 2].map(|a| p.origin[a] + offset[a]), ..*p };
                editor.set_prop(moved);
            }
            for &(i, (origin, angles, scale)) in &drag.hosts {
                editor.set_host_pose(i, [0, 1, 2].map(|a| origin[a] + offset[a]), angles, scale);
            }
        }
        Handle::Ring(axis) => {
            let Some(p) = view::ray_plane(eye, dir, drag.pivot, AXES[axis]) else { return };
            let mut delta = (view::angle_about(drag.pivot, axis, p) - drag.start_angle).to_degrees();
            delta = (delta + 180.0).rem_euclid(360.0) - 180.0;
            let blocks_only_quarter = !drag.blocks.is_empty();
            let degrees = if blocks_only_quarter { view::snap(delta, 90.0) } else { view::snap(delta, step) };
            let turn = Quat::from_axis_angle(AXES[axis], degrees.to_radians());
            for p in &drag.props {
                let origin = drag.pivot + turn * (Vec3::from_array(p.origin) - drag.pivot);
                let (yaw, pitch, roll) = (turn * p.rotation()).to_euler(EulerRot::ZYX);
                let angles = [pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()];
                editor.set_prop(PropState { origin: origin.to_array(), angles, ..*p });
            }
            for &(i, (origin, angles, scale)) in &drag.hosts {
                let at = drag.pivot + turn * (Vec3::from_array(origin) - drag.pivot);
                let (yaw, pitch, roll) = (turn * host_rotation(angles)).to_euler(EulerRot::ZYX);
                let turned = [pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()];
                editor.set_host_pose(i, at.to_array(), turned, scale);
            }
            if axis == 2 {
                for (i, m) in &drag.markers {
                    let origin = drag.pivot + turn * (m.origin() - drag.pivot);
                    if let Some(marker) = editor.markers.get_mut(*i) {
                        let mut turned = m.clone();
                        turned.shift(origin - m.origin());
                        turned.set_yaw(m.yaw() + degrees);
                        *marker = turned;
                    }
                }
                for (i, s) in &drag.spawns {
                    let origin = drag.pivot + turn * (Vec3::from_array(s.origin) - drag.pivot);
                    if let Some(spawn) = editor.spawns.get_mut(*i) {
                        spawn.origin = origin.to_array();
                        spawn.yaw = (s.yaw + degrees).rem_euclid(360.0);
                    }
                }
                let quarters = ((degrees / 90.0).round() as i32).rem_euclid(4);
                for (i, b) in &drag.blocks {
                    if let Some(block) = editor.blocks.get_mut(*i) {
                        *block = turn_block(b, drag.pivot, quarters);
                    }
                }
            } else if !drag.blocks.is_empty() {
                editor.status = "blocks turn about Z (blue) in 90° steps".into();
            }
        }
        Handle::Side(axis, high) if drag.blocks.is_empty() => {
            let Some((i, Marker::Volume(v))) = drag.markers.first() else { return };
            let mut face = Vec3::from_array(std::array::from_fn(|a| (v.min[a] + v.max[a]) * 0.5));
            face[axis] = if high { v.max[axis] } else { v.min[axis] };
            let Some(t) = view::axis_param(face, AXES[axis], eye, dir) else { return };
            let d = view::snap(t - drag.start.x, grid);
            let min_size = grid.max(8.0);
            if let Some(Marker::Volume(volume)) = editor.markers.get_mut(*i) {
                if high {
                    volume.max[axis] = (v.max[axis] + d).max(v.min[axis] + min_size);
                } else {
                    volume.min[axis] = (v.min[axis] + d).min(v.max[axis] - min_size);
                }
            }
        }
        Handle::Side(axis, high) => {
            let Some((i, b)) = drag.blocks.first() else { return };
            let mut face = Vec3::from_array(std::array::from_fn(|a| (b.min[a] + b.max[a]) * 0.5));
            face[axis] = if high { b.max[axis] } else { b.min[axis] };
            let Some(t) = view::axis_param(face, AXES[axis], eye, dir) else { return };
            let d = view::snap(t - drag.start.x, grid);
            let min_size = grid.max(1.0);
            if let Some(block) = editor.blocks.get_mut(*i) {
                if drag.symmetric {
                    // Both sides, about the middle.
                    let grow = if high { d } else { -d };
                    let half = ((b.max[axis] - b.min[axis]) * 0.5 + grow).max(min_size * 0.5);
                    let mid = (b.min[axis] + b.max[axis]) * 0.5;
                    block.min[axis] = mid - half;
                    block.max[axis] = mid + half;
                } else if high {
                    block.max[axis] = (b.max[axis] + d).max(b.min[axis] + min_size);
                } else {
                    block.min[axis] = (b.min[axis] + d).min(b.max[axis] - min_size);
                }
            }
        }
        Handle::Uniform => {
            let steps = ((at.x - drag.screen_start.x) / 40.0).round() as i32;
            for p in &drag.props {
                let scale = (i32::from(p.scale) + steps).clamp(0, sim::SANDBOX_PROP_SCALES.len() as i32 - 1) as u8;
                editor.set_prop(PropState { scale, ..*p });
            }
            let factor = 1.25f32.powi(steps);
            for &(i, (origin, angles, scale)) in &drag.hosts {
                let fine = 1.0 + (at.x - drag.screen_start.x) / 200.0;
                editor.set_host_pose(i, origin, angles, (scale * fine.max(0.05)).clamp(0.05, 20.0));
            }
            for (i, b) in &drag.blocks {
                if let Some(block) = editor.blocks.get_mut(*i) {
                    for a in 0..3 {
                        let lo = drag.pivot[a] + (b.min[a] - drag.pivot[a]) * factor;
                        let hi = drag.pivot[a] + (b.max[a] - drag.pivot[a]) * factor;
                        block.min[a] = view::snap(lo, grid);
                        block.max[a] = view::snap(hi, grid).max(block.min[a] + 1.0);
                    }
                }
            }
            let _ = view;
        }
    }
}

/// What the Gameplay menus place, in order.
const GAMEPLAY_KINDS: [MarkerKind; 16] = [
    MarkerKind::Objective(ObjectiveKind::Flag),
    MarkerKind::Objective(ObjectiveKind::BombSite),
    MarkerKind::Objective(ObjectiveKind::Bomb),
    MarkerKind::Objective(ObjectiveKind::CtfAllies),
    MarkerKind::Objective(ObjectiveKind::CtfAxis),
    MarkerKind::Objective(ObjectiveKind::HqRadio),
    MarkerKind::Pickup,
    MarkerKind::Volume(VolumeKind::Kill),
    MarkerKind::Volume(VolumeKind::Hurt),
    MarkerKind::Volume(VolumeKind::Teleport),
    MarkerKind::Volume(VolumeKind::Push),
    MarkerKind::Volume(VolumeKind::Trigger),
    MarkerKind::Volume(VolumeKind::Button),
    MarkerKind::Volume(VolumeKind::BotLink),
    MarkerKind::Volume(VolumeKind::BotAvoid),
    MarkerKind::Light,
];

fn weapon_combo(ui: &mut Ui, salt: &str, weapon: &mut String) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(weapon.trim_end_matches("_mp"))
        .height(300.0)
        .show_ui(ui, |ui| {
            for w in markers::PICKUP_WEAPONS {
                if ui.selectable_label(weapon == w, w.trim_end_matches("_mp")).clicked() {
                    *weapon = (*w).to_owned();
                    changed = true;
                }
            }
        });
    changed
}

/// A name from a long list: a search box over the matches.
fn name_picker(ui: &mut Ui, salt: &str, value: &mut String, names: &[String], search: &mut String) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt)
        .width(190.0)
        .height(320.0)
        .selected_text(if value.is_empty() { "choose…" } else { value.as_str() })
        .show_ui(ui, |ui| {
            ui.add(egui::TextEdit::singleline(search).hint_text("🔍 search"));
            let want = search.to_ascii_lowercase();
            let mut shown = 0;
            for name in names.iter().filter(|n| want.is_empty() || n.to_ascii_lowercase().contains(&want)) {
                if shown >= 300 {
                    ui.label(egui::RichText::new("… search to narrow").weak());
                    break;
                }
                shown += 1;
                if ui.selectable_label(value == name, name).clicked() {
                    *value = name.clone();
                    changed = true;
                }
            }
            if names.is_empty() {
                ui.label(egui::RichText::new("The list loads with the match.").weak());
            }
        });
    changed
}

fn marker_inspector(ui: &mut Ui, editor: &mut Editor, i: usize) {
    let Some(mut marker) = editor.markers.get(i).cloned() else { return };
    ui.label(egui::RichText::new(marker.name()).strong());
    let mut changed = false;
    match &mut marker {
        Marker::Objective(o) => {
            changed |= vec3_row(ui, "Position", &mut o.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Letter"));
                let mut letter = o.label.to_ascii_uppercase();
                if ui.add(egui::TextEdit::singleline(&mut letter).hint_text("auto").desired_width(40.0)).changed() {
                    o.label = letter.chars().filter(char::is_ascii_alphabetic).take(1).collect::<String>().to_ascii_lowercase();
                    changed = true;
                }
            });
            if o.kind == ObjectiveKind::BombSite {
                ui.horizontal(|ui| {
                    ui.add_sized([58.0, 18.0], egui::Label::new("Facing"));
                    changed |= ui.add(egui::DragValue::new(&mut o.yaw).speed(1.0).suffix("°")).changed();
                });
            }
            ui.label(
                egui::RichText::new(match o.kind {
                    ObjectiveKind::Flag => "Captured by standing within 160 units. Domination takes every flag; give them letters A, B, C.",
                    ObjectiveKind::BombSite => "Demolition and Search and Destroy need two sites, A and B. Allies attack.",
                    ObjectiveKind::Bomb => "Where Search and Destroy's bomb lies at the start of each round.",
                    ObjectiveKind::CtfAllies | ObjectiveKind::CtfAxis => "Capture the Flag needs one flag for each team: take the other team's flag to your own to score (first to 3). Spawns marked Allies or Axis start that team; give the teams spawns near their flags.",
                    ObjectiveKind::HqRadio => "Headquarters needs two or more spots: the HQ comes up at one at a time; hold it (stand in the box) to capture it, then defend it for points.",
                })
                .weak()
                .small(),
            );
        }
        Marker::Pickup(p) => {
            changed |= vec3_row(ui, "Position", &mut p.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Weapon"));
                changed |= weapon_combo(ui, "pickup_weapon", &mut p.weapon);
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new(""));
                changed |= ui.add(egui::TextEdit::singleline(&mut p.weapon).hint_text("any weapon name").desired_width(170.0)).changed();
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Respawn"));
                changed |= ui.add(egui::DragValue::new(&mut p.respawn).speed(1.0).range(1.0..=600.0).suffix(" s")).changed();
            });
            ui.label(
                egui::RichText::new(format!(
                    "Lies here with full ammo and comes back after it is taken. Up to {} pickups are laid out.",
                    sim::MAX_MAP_PICKUPS
                ))
                .weak()
                .small(),
            );
        }
        Marker::Effect(e) => {
            changed |= vec3_row(ui, "Position", &mut e.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Effect"));
                changed |= name_picker(ui, "fx_pick", &mut e.fx, &editor.fx_names, &mut editor.picker_search);
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Turn"));
                for (a, name) in ["P", "Y", "R"].iter().enumerate() {
                    ui.label(*name).on_hover_text(["Pitch (-90: straight up)", "Yaw", "Roll"][a]);
                    changed |= ui.add(egui::DragValue::new(&mut e.angles[a]).speed(1.0).suffix("°")).changed();
                }
            });
            if changed {
                editor.new_fx = e.fx.clone();
            }
            ui.label(egui::RichText::new("This map's own effects, looping. Shows after Build.").weak().small());
        }
        Marker::Sound(snd) => {
            changed |= vec3_row(ui, "Position", &mut snd.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Sound"));
                changed |= name_picker(ui, "sound_pick", &mut snd.alias, &editor.sound_names, &mut editor.picker_search);
            });
            if changed {
                editor.new_sound = snd.alias.clone();
            }
            ui.label(egui::RichText::new("One of this map's sounds, looping and heard nearby (how far is the sound's own). Plays after Build.").weak().small());
        }
        Marker::Light(l) => {
            changed |= vec3_row(ui, "Position", &mut l.origin, 1.0);
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Radius"));
                changed |= ui.add(egui::DragValue::new(&mut l.radius).speed(4.0).range(16.0..=4096.0).suffix(" u")).changed();
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Colour"));
                changed |= ui.color_edit_button_rgb(&mut l.colour).changed();
            });
            ui.horizontal(|ui| {
                ui.add_sized([58.0, 18.0], egui::Label::new("Intensity"));
                changed |= ui.add(egui::Slider::new(&mut l.intensity, 0.0..=8.0)).changed();
            });
            ui.label(
                egui::RichText::new("Shows as you edit it. Like MW2's own dynamic lights, the 4 nearest to the view are drawn at once.")
                    .weak()
                    .small(),
            );
        }
        Marker::Volume(v) => {
            let mut centre: [f32; 3] = std::array::from_fn(|a| (v.min[a] + v.max[a]) * 0.5);
            let mut size: [f32; 3] = std::array::from_fn(|a| (v.max[a] - v.min[a]).abs());
            let moved = vec3_row(ui, "Position", &mut centre, 1.0) | vec3_row(ui, "Size", &mut size, 1.0);
            if moved {
                for a in 0..3 {
                    let s = size[a].max(1.0);
                    v.min[a] = centre[a] - s * 0.5;
                    v.max[a] = centre[a] + s * 0.5;
                }
                changed = true;
            }
            match v.kind {
                VolumeKind::Kill => {
                    ui.label(egui::RichText::new("Kills any player who enters it.").weak().small());
                }
                VolumeKind::Hurt => {
                    let mut dps = if v.damage > 0.0 { v.damage } else { 20.0 };
                    ui.horizontal(|ui| {
                        ui.add_sized([58.0, 18.0], egui::Label::new("Damage"));
                        if ui.add(egui::DragValue::new(&mut dps).speed(1.0).range(1.0..=500.0).suffix(" / s")).changed() {
                            v.damage = dps;
                            changed = true;
                        }
                    });
                    ui.label(egui::RichText::new("Hurts players standing in it: lava, fire, gas (100 is a full life). Put a water-look or glowing block, or a fire effect, in it so players see it.").weak().small());
                }
                VolumeKind::Trigger => {
                    ui.label(egui::RichText::new("When a player walks in (once each time):").weak().small());
                    ui.horizontal(|ui| {
                        ui.add_sized([58.0, 18.0], egui::Label::new("Gives"));
                        let mut on = !v.give.is_empty();
                        if ui.checkbox(&mut on, "").changed() {
                            v.give = if on { markers::PICKUP_WEAPONS[0].to_owned() } else { String::new() };
                            changed = true;
                        }
                        if on {
                            changed |= weapon_combo(ui, "trigger_give", &mut v.give);
                        }
                    });
                    changed |= ui.checkbox(&mut v.heal, "Fills their health").changed();
                    ui.horizontal(|ui| {
                        ui.add_sized([58.0, 18.0], egui::Label::new("Works"));
                        let mut folders: Vec<String> = editor.prop_groups.values().cloned().collect();
                        folders.sort();
                        folders.dedup();
                        egui::ComboBox::from_id_salt("trigger_moves")
                            .selected_text(if v.moves.is_empty() { "no props".to_owned() } else { format!("📁 {}", v.moves) })
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(v.moves.is_empty(), "no props").clicked() {
                                    v.moves.clear();
                                    changed = true;
                                }
                                for f in folders {
                                    if ui.selectable_label(v.moves == f, format!("📁 {f}")).clicked() {
                                        v.moves = f;
                                        changed = true;
                                    }
                                }
                            });
                    });
                    ui.label(egui::RichText::new("The moving props in that folder (Ctrl+G to make one) open, or close if open.").weak().small());
                }
                VolumeKind::Teleport => {
                    let mut to = v.to.unwrap_or(centre);
                    if vec3_row(ui, "To", &mut to, 1.0) {
                        v.to = Some(to);
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.add_sized([58.0, 18.0], egui::Label::new("Facing"));
                        changed |= ui.add(egui::DragValue::new(&mut v.yaw).speed(1.0).suffix("°")).changed();
                    });
                    if ui.button("Destination here (camera)").on_hover_text("Sets the destination to where the camera is").clicked() {
                        let cam = editor.camera.position;
                        v.to = Some([cam.x, cam.y, cam.z - 60.0]);
                        v.yaw = editor.camera.yaw.to_degrees().rem_euclid(360.0);
                        changed = true;
                    }
                }
                VolumeKind::BotLink => {
                    let mut to = v.to.unwrap_or(centre);
                    if vec3_row(ui, "Lands at", &mut to, 1.0) {
                        v.to = Some(to);
                        changed = true;
                    }
                    changed |= ui.checkbox(&mut v.both_ways, "Both ways").changed();
                    if ui.button("Landing here (camera)").on_hover_text("Sets the landing to the floor below the camera").clicked() {
                        let cam = editor.camera.position;
                        v.to = Some([cam.x, cam.y, cam.z - 60.0]);
                        changed = true;
                    }
                    ui.label(egui::RichText::new("Bots run from this box toward the landing and jump where the way is blocked or has no floor: a gap, or a ledge up to jump height (about 39 units) that the bots' walk grid missed. View → Bot paths shows the grid after Build.").weak().small());
                }
                VolumeKind::Button => {
                    ui.horizontal(|ui| {
                        ui.add_sized([58.0, 18.0], egui::Label::new("Works"));
                        let mut folders: Vec<String> = editor.prop_groups.values().cloned().collect();
                        folders.sort();
                        folders.dedup();
                        egui::ComboBox::from_id_salt("button_moves")
                            .selected_text(if v.moves.is_empty() { "no props".to_owned() } else { format!("📁 {}", v.moves) })
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(v.moves.is_empty(), "no props").clicked() {
                                    v.moves.clear();
                                    changed = true;
                                }
                                for f in folders {
                                    if ui.selectable_label(v.moves == f, format!("📁 {f}")).clicked() {
                                        v.moves = f;
                                        changed = true;
                                    }
                                }
                            });
                    });
                    ui.label(egui::RichText::new("A player standing in this box who presses use sets the moving props of that folder going (open, or close if open). Put a switch or lever prop in it so players see it; group the door's props into a folder with Ctrl+G and give them a mover.").weak().small());
                }
                VolumeKind::BotAvoid => {
                    ui.label(egui::RichText::new("Bots keep out of this box (players are not stopped).").weak().small());
                }
                VolumeKind::Push => {
                    let mut velocity = v.to.unwrap_or([0.0, 0.0, markers::PUSH_UP]);
                    if vec3_row(ui, "Launch", &mut velocity, 5.0) {
                        v.to = Some(velocity);
                        changed = true;
                    }
                    ui.label(egui::RichText::new("Throws players with this velocity (units/s). 900 up clears about three storeys.").weak().small());
                }
            }
        }
    }
    if changed && editor.markers.get(i) != Some(&marker) {
        editor.change();
        editor.markers[i] = marker;
    }
}

fn draw_marker(canvas: &Canvas, marker: &Marker, selected: bool, hovered: bool) {
    let colour = marker.colour().to_srgba();
    let base = Color32::from_rgb((colour.red * 255.0) as u8, (colour.green * 255.0) as u8, (colour.blue * 255.0) as u8);
    let colour = if selected { SELECTED } else if hovered { HOVERED } else { base };
    let stroke = Stroke::new(if selected { 2.0 } else { 1.5 }, colour);
    let (min, max) = marker.bounds();
    match marker {
        Marker::Volume(v) => {
            let c = view::box_corners(min.to_array(), max.to_array());
            canvas.faces(&c, base.gamma_multiply(0.12));
            canvas.edges(&c, stroke);
            if let (Some(to), VolumeKind::BotLink) = (v.to, v.kind) {
                let to = Vec3::from_array(to);
                let from = marker.origin() + Vec3::Z * 8.0;
                let up = Vec3::Z * ((to - from).length() * 0.25).min(96.0);
                // An arc: the jump.
                let mut last = from;
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let p = from.lerp(to + Vec3::Z * 8.0, t) + up * (4.0 * t * (1.0 - t));
                    canvas.line(last, p, Stroke::new(2.0, colour));
                    last = p;
                }
                let p = view::box_corners([to.x - 16.0, to.y - 16.0, to.z], [to.x + 16.0, to.y + 16.0, to.z + 16.0]);
                canvas.edges(&p, Stroke::new(1.0, colour));
            }
            if let (Some(to), VolumeKind::Teleport) = (v.to, v.kind) {
                let to = Vec3::from_array(to);
                canvas.line(marker.origin() + Vec3::Z * 8.0, to, Stroke::new(1.0, colour.gamma_multiply(0.7)));
                let p = view::box_corners([to.x - 16.0, to.y - 16.0, to.z], [to.x + 16.0, to.y + 16.0, to.z + 72.0]);
                canvas.edges(&p, Stroke::new(1.0, colour));
            }
            if let (Some(velocity), VolumeKind::Push) = (v.to, v.kind) {
                let from = marker.origin() + Vec3::Z * 8.0;
                canvas.line(from, from + Vec3::from_array(velocity) * 0.15, Stroke::new(2.0, colour));
            }
        }
        Marker::Objective(o) => {
            canvas.edges(&view::box_corners(min.to_array(), max.to_array()), stroke);
            if o.kind == ObjectiveKind::Flag {
                // The capture ring.
                let centre = Vec3::from_array(o.origin) + Vec3::Z * 2.0;
                let r = assets::sandbox::gameplay::FLAG_RADIUS;
                let n = 32;
                for k in 0..n {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    let b = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
                    canvas.line(
                        centre + Vec3::new(a.cos(), a.sin(), 0.0) * r,
                        centre + Vec3::new(b.cos(), b.sin(), 0.0) * r,
                        Stroke::new(1.0, colour.gamma_multiply(0.6)),
                    );
                }
            }
            if !o.label.is_empty() {
                canvas.text(Vec3::from_array(o.origin) + Vec3::Z * 110.0, &o.label.to_ascii_uppercase(), colour);
            }
        }
        Marker::Effect(_) | Marker::Sound(_) => {
            let o = marker.origin();
            canvas.edges(&view::box_corners(min.to_array(), max.to_array()), stroke);
            canvas.text(o + Vec3::Z * 20.0, if matches!(marker, Marker::Effect(_)) { "✨" } else { "🔈" }, colour);
        }
        Marker::Light(l) => {
            let o = Vec3::from_array(l.origin);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                canvas.line(o - axis * 12.0, o + axis * 12.0, stroke);
            }
            if selected {
                // Its reach, flat on the ground below it.
                let n = 40;
                for k in 0..n {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    let b = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
                    canvas.line(
                        o + Vec3::new(a.cos(), a.sin(), 0.0) * l.radius,
                        o + Vec3::new(b.cos(), b.sin(), 0.0) * l.radius,
                        Stroke::new(1.0, colour.gamma_multiply(0.5)),
                    );
                }
            }
        }
        Marker::Pickup(p) => {
            canvas.edges(&view::box_corners(min.to_array(), max.to_array()), stroke);
            let o = Vec3::from_array(p.origin) + Vec3::Z * 4.0;
            let yaw = p.yaw.to_radians();
            canvas.line(o, o + Vec3::new(yaw.cos(), yaw.sin(), 0.0) * 28.0, stroke);
        }
    }
}

/// A block turned a number of quarter turns about Z around a pivot.
fn turn_block(b: &Block, pivot: Vec3, quarters: i32) -> Block {
    let mut out = b.clone();
    let centre = Vec3::from_array(std::array::from_fn(|a| (b.min[a] + b.max[a]) * 0.5));
    let half = Vec3::from_array(std::array::from_fn(|a| (b.max[a] - b.min[a]) * 0.5));
    let turn = Quat::from_rotation_z(quarters as f32 * std::f32::consts::FRAC_PI_2);
    let c = pivot + turn * (centre - pivot);
    let half = if quarters % 2 == 1 { Vec3::new(half.y, half.x, half.z) } else { half };
    out.min = (c - half).to_array().map(|v| (v * 2.0).round() * 0.5);
    out.max = (c + half).to_array().map(|v| (v * 2.0).round() * 0.5);
    if let Some(rise) = b.direction().filter(|_| b.ramp.is_some()) {
        let order = ["+x", "+y", "-x", "-y"];
        let k = match (rise.axis, rise.positive) {
            (0, true) => 0,
            (1, true) => 1,
            (0, false) => 2,
            _ => 3,
        };
        out.ramp = Some(order[((k + quarters) as usize) % 4].to_owned());
    }
    out
}

fn band_select(editor: &mut Editor, catalog: Option<&SandboxPropCatalog>, view: &View, rect: Rect) {
    let inside = |p: Vec3| view.project(p).is_some_and(|s| rect.contains(s));
    let mut picked = Vec::new();
    for (i, b) in editor.blocks.iter().enumerate() {
        let c = (Vec3::from_array(b.min) + Vec3::from_array(b.max)) * 0.5;
        if !is_floor(b) && inside(c) {
            picked.push(Sel::Block(i));
        }
    }
    for (i, s) in editor.spawns.iter().enumerate() {
        if editor.show_spawns && inside(Vec3::from_array(s.origin)) {
            picked.push(Sel::Spawn(i));
        }
    }
    for (i, m) in editor.markers.iter().enumerate() {
        if inside(m.origin()) {
            picked.push(Sel::Marker(i));
        }
    }
    for p in &editor.props {
        let _ = catalog;
        if inside(Vec3::from_array(p.origin)) {
            picked.push(Sel::Prop(p.id));
        }
    }
    for i in 0..editor.host.len() {
        if !editor.host_hidden(i) && inside(Vec3::from_array(editor.host_pose(i).0)) {
            picked.push(Sel::Host(i));
        }
    }
    for sel in picked {
        if !editor.selection.contains(&sel) && !editor.locked.contains(&sel) {
            editor.selection.push(sel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_turn_swaps_the_footprint_and_turns_the_ramp() {
        let b = Block { min: [0.0, 0.0, 0.0], max: [100.0, 20.0, 10.0], look: "wood".into(), ramp: Some("+x".into()), ..Default::default() };
        let t = turn_block(&b, Vec3::new(50.0, 10.0, 0.0), 1);
        assert_eq!([t.max[0] - t.min[0], t.max[1] - t.min[1]], [20.0, 100.0]);
        assert_eq!(t.ramp.as_deref(), Some("+y"));
        assert_eq!(turn_block(&b, Vec3::ZERO, 4).min, b.min);
    }
}

/// The bots' walk graph near the camera: walks green, drops yellow, map links
/// blue; grid points bots keep out of are left out.
fn draw_bot_paths(canvas: &Canvas, graph: Option<&bots::NavGraph>, eye: Vec3) {
    const RANGE: f32 = 1600.0;
    const MOST: usize = 6000;
    let Some(graph) = graph.filter(|g| !g.nodes.is_empty()) else {
        canvas.text(eye + canvas.view.fwd * 200.0, "Bot paths: not baked yet (bots bake in the background after a Build)", Color32::from_rgb(255, 200, 80));
        return;
    };
    let near = |p: [f32; 3]| Vec3::from_array(p).distance_squared(eye) < RANGE * RANGE;
    let mut drawn = 0;
    for (from, edges) in graph.nodes.iter().zip(&graph.adj) {
        if drawn >= MOST {
            break;
        }
        if edges.is_empty() || !near(*from) {
            continue;
        }
        let a = Vec3::from_array(*from) + Vec3::Z * 2.0;
        for edge in edges {
            let to = graph.nodes[edge.to as usize];
            // Each walk once (both directions are listed).
            if edge.kind == bots::TraversalKind::Walk && (to[0], to[1], to[2]) < (from[0], from[1], from[2]) {
                continue;
            }
            let b = Vec3::from_array(to) + Vec3::Z * 2.0;
            let (colour, width) = match edge.kind {
                bots::TraversalKind::Walk => (Color32::from_rgba_unmultiplied(90, 230, 110, 150), 1.0),
                bots::TraversalKind::Drop => (Color32::from_rgba_unmultiplied(250, 210, 60, 50), 1.0),
                bots::TraversalKind::BreakGlass => (Color32::from_rgb(160, 220, 255), 1.5),
                bots::TraversalKind::Jump => (Color32::from_rgb(90, 140, 255), 2.5),
            };
            canvas.line(a, b, Stroke::new(width, colour));
            drawn += 1;
        }
    }
}

/// A terrain block's inspector: its grid and the sculpt tools.
fn terrain_ui(ui: &mut Ui, editor: &mut Editor, block: &mut Block) -> bool {
    use super::Sculpt;
    let mut changed = false;
    let (n, heights) = block.terrain_grid();
    ui.separator();
    ui.label(egui::RichText::new("Terrain").strong());
    ui.horizontal_wrapped(|ui| {
        for tool in Sculpt::ALL {
            let on = editor.sculpt == Some(tool);
            if ui.selectable_label(on, tool.label()).clicked() {
                editor.sculpt = if on { None } else { Some(tool) };
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new("Brush"));
        ui.add(egui::DragValue::new(&mut editor.sculpt_radius).speed(4.0).range(16.0..=4096.0).prefix("radius "));
        ui.add(egui::DragValue::new(&mut editor.sculpt_strength).speed(4.0).range(8.0..=2000.0).prefix("strength "));
    });
    ui.horizontal(|ui| {
        ui.add_sized([58.0, 18.0], egui::Label::new("Detail"));
        for cells in [8, 16, 32, 48] {
            if ui.selectable_label(n == cells, format!("{cells}")).on_hover_text(format!("{cells} × {cells} cells")).clicked() && n != cells {
                // Resampled from the current shape.
                let old = block.clone();
                block.heights = (0..=cells)
                    .flat_map(|j| (0..=cells).map(move |i| (i, j)))
                    .map(|(i, j)| {
                        let x = old.min[0] + (old.max[0] - old.min[0]) * i as f32 / cells as f32;
                        let y = old.min[1] + (old.max[1] - old.min[1]) * j as f32 / cells as f32;
                        old.terrain_height_at(x, y) - old.min[2]
                    })
                    .collect();
                changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Hills").on_hover_text("Rolling hills over the whole block (replaces its shape)").clicked() {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos()) as f32 * 1.0e-6;
            let base = (block.max[2] - block.min[2]).max(32.0);
            block.heights = (0..=n)
                .flat_map(|j| (0..=n).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let (u, v) = (i as f32 / n as f32 * std::f32::consts::TAU, j as f32 / n as f32 * std::f32::consts::TAU);
                    let wave = (u * 1.3 + seed).sin() * (v * 0.9 - seed * 0.7).cos() * 0.5
                        + (u * 2.7 - seed * 1.9 + v * 1.1).sin() * 0.25
                        + (v * 3.1 + seed * 2.3).sin() * (u * 0.6).cos() * 0.25;
                    (base * (0.55 + 0.45 * wave)).max(4.0)
                })
                .collect();
            changed = true;
        }
        if ui.button("Flat").on_hover_text("Flat at the block's top").clicked() {
            block.heights = vec![(block.max[2] - block.min[2]).max(1.0); (n + 1) * (n + 1)];
            changed = true;
        }
    });
    let top = heights.iter().copied().fold(0.0f32, f32::max);
    ui.label(
        egui::RichText::new(format!(
            "{n} × {n} cells, highest {top:.0} units. Pick a tool, then hold the left mouse on the terrain (the grid). Build to walk on it."
        ))
        .weak()
        .small(),
    );
    if changed {
        fit_terrain_top(block);
    }
    changed
}

/// The box's top follows terrain's highest point.
fn fit_terrain_top(block: &mut Block) {
    let (_, heights) = block.terrain_grid();
    let top = heights.iter().copied().fold(1.0f32, f32::max);
    block.max[2] = block.min[2] + top;
}

/// Where a ray meets terrain's ground (marched, then refined).
fn terrain_hit(block: &Block, eye: Vec3, dir: Vec3) -> Option<Vec3> {
    let (lo, hi) = (Vec3::from_array(block.min), Vec3::from_array(block.max) + Vec3::Z * 64.0);
    // Into the box first.
    let (mut t0, mut t1) = (0.0f32, view::REACH);
    for a in 0..3 {
        if dir[a].abs() < 1.0e-6 {
            if eye[a] < lo[a] || eye[a] > hi[a] {
                return None;
            }
            continue;
        }
        let (mut near, mut far) = ((lo[a] - eye[a]) / dir[a], (hi[a] - eye[a]) / dir[a]);
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        t0 = t0.max(near);
        t1 = t1.min(far);
    }
    if t0 > t1 {
        return None;
    }
    let below = |t: f32| {
        let p = eye + dir * t;
        p.z <= block.terrain_height_at(p.x, p.y)
    };
    let step = 4.0;
    let mut t = t0;
    let mut last = t0;
    while t <= t1 {
        if below(t) {
            let (mut a, mut b) = (last, t);
            for _ in 0..12 {
                let m = (a + b) * 0.5;
                if below(m) { b = m } else { a = m }
            }
            return Some(eye + dir * b);
        }
        last = t;
        t += step;
    }
    None
}

/// Sculpting the one selected terrain block: the brush under the cursor and
/// its strokes. True while it takes the mouse (no picking then).
fn sculpt_scene(ctx: &egui::Context, editor: &mut Editor, canvas: &Canvas, ray: Option<Vec3>, eye: Vec3, down: bool) -> bool {
    use super::Sculpt;
    let Some(tool) = editor.sculpt else {
        editor.sculpt_at = None;
        return false;
    };
    let [Sel::Block(i)] = editor.selection.as_slice() else {
        editor.sculpt = None;
        return false;
    };
    let i = *i;
    let Some(block) = editor.blocks.get(i).filter(|b| b.shape == Some(Shape::Terrain)).cloned() else {
        editor.sculpt = None;
        return false;
    };
    let hit = ray.and_then(|dir| terrain_hit(&block, eye, dir));
    if !down {
        editor.sculpt_at = None;
    }
    let Some(hit) = hit else { return down };
    // The brush ring.
    let r = editor.sculpt_radius;
    let mut last = None;
    for k in 0..=32 {
        let a = k as f32 / 32.0 * std::f32::consts::TAU;
        let (x, y) = (hit.x + r * a.cos(), hit.y + r * a.sin());
        let p = Vec3::new(x, y, block.terrain_height_at(x, y) + 2.0);
        if let Some(q) = last {
            canvas.line(q, p, Stroke::new(2.0, Color32::from_rgb(120, 255, 160)));
        }
        last = Some(p);
    }
    if !down {
        return true;
    }
    let anchor = *editor.sculpt_at.get_or_insert(hit);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
    let (n, mut h) = block.terrain_grid();
    let old = h.clone();
    let amount = editor.sculpt_strength * dt;
    for j in 0..=n {
        for k in 0..=n {
            let p = Vec3::from_array(block.terrain_point(n, &old, k, j));
            let d = Vec2::new(p.x - hit.x, p.y - hit.y).length();
            if d >= r {
                continue;
            }
            let w = (1.0 - d / r).powi(2) * (3.0 - 2.0 * (1.0 - d / r));
            let w = w.clamp(0.0, 1.0);
            let at = j * (n + 1) + k;
            h[at] = match tool {
                Sculpt::Raise => old[at] + amount * w,
                Sculpt::Lower => old[at] - amount * w,
                Sculpt::Smooth => {
                    let mut sum = 0.0;
                    let mut count = 0.0;
                    for (dk, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (kk, jj) = (k as i32 + dk, j as i32 + dj);
                        if (0..=n as i32).contains(&kk) && (0..=n as i32).contains(&jj) {
                            sum += old[jj as usize * (n + 1) + kk as usize];
                            count += 1.0;
                        }
                    }
                    let mean = if count > 0.0 { sum / count } else { old[at] };
                    old[at] + (mean - old[at]) * (w * dt * 8.0).min(1.0)
                }
                Sculpt::Flatten => {
                    let target = anchor.z - block.min[2];
                    old[at] + (target - old[at]) * (w * dt * 6.0).min(1.0)
                }
            }
            .max(0.0);
        }
    }
    editor.change();
    if let Some(b) = editor.blocks.get_mut(i) {
        b.heights = h;
        fit_terrain_top(b);
    }
    true
}

/// The measuring line: from the first point to the second (or to the cursor
/// while choosing it), with its length, its run across and its rise.
fn draw_measure(canvas: &Canvas, (a, b): (Option<Vec3>, Option<Vec3>), cursor: Option<Vec3>) {
    let Some(a) = a else { return };
    let colour = Color32::from_rgb(255, 230, 80);
    let mark = |p: Vec3| canvas.line(p, p + Vec3::Z * 24.0, Stroke::new(2.0, colour));
    mark(a);
    let Some(b) = b.or(cursor) else { return };
    mark(b);
    canvas.line(a, b, Stroke::new(2.0, colour));
    let d = b - a;
    let across = Vec2::new(d.x, d.y).length();
    canvas.text(
        (a + b) * 0.5 + Vec3::Z * 12.0,
        &format!("{:.0} units · {:.0} across · {:+.0} up", d.length(), across, d.z),
        colour,
    );
}

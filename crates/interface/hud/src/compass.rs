use std::collections::HashMap;

use assets::{MenuCatalog, MenuItem};
use bevy::prelude::*;
use bevy::ui::{Display, FocusPolicy};
use hud_iw4::{
    COMPASS_ENEMY_FIRING_PING_IMAGE, COMPASS_FRIENDLY_HEIGHT_DEFAULT,
    COMPASS_FRIENDLY_WIDTH_DEFAULT, COMPASS_MAX_RANGE_DEFAULT_MP, COMPASS_PLAYER_HEIGHT_DEFAULT,
    COMPASS_PLAYER_WIDTH_DEFAULT, COMPASS_SIZE_DEFAULT, CompassMapBounds, CompassMapUvWindow,
    RADARJAM_DIST_MAX, RADARJAM_DIST_MIN, cg_compass_fade_alpha, cg_compass_friendly_size,
    cg_compass_player_size, cg_compass_sound_ping_fade, cg_compass_up_yaw_vector,
    cg_radar_jam_intensity, cg_radar_jam_nearest_distance, cg_world_pos_to_compass_partial,
    compass_clamp_offset, compass_map_bounds_from_minimap_corners, compass_partial_map_uv,
    radar_contact_trail_visible,
};
use net::{CgFrameClock, LocalPresentClient, PresentedSnapshot, WeaponFirePingBus};
use sim::ClientId;

use crate::draw2d::{Draw2dCmd, Draw2dList, Draw2dOp, Draw2dProvenance};
use crate::gaps::{GapCause, HudGap, HudPresentationGaps};
use crate::gpu_list::{GpuListLatch, HudTessPass, TessJob};
use crate::images::HudImages;

const MINIMAP_MENU: &str = "minimap_fullscreen";

const OWNER_DRAW_MAP: i32 = 159;

const OWNER_DRAW_PLAYER: i32 = 150;

const OWNER_DRAW_ENEMIES: i32 = 175;

#[derive(Component)]
pub(crate) struct CompassRaster;

#[derive(Resource, Default)]
pub(crate) struct CompassPingLatch {
    actors: HashMap<u32, PingActor>,
    last_time: Option<i32>,
    last_radar_sweep: Option<(i32, i32)>,
}

struct PingActor {
    begin_fade_ms: i32,
    last_pos: [f32; 2],
    /// How long the blip takes to fade: a gunshot's ping is brief, a UAV
    /// contact lasts until the next sweep refreshes it.
    fade_s: f32,
}

/// MW2 fades a UAV contact over one sweep (`compassRadarPingFadeTime`), so
/// enemies stay on the minimap for the whole UAV instead of blinking out
/// between sweeps.
const RADAR_PING_FADE_S: f32 = gamemode_iw4::killstreaks::RADAR_SWEEP_MS as f32 / 1000.0;
pub(crate) fn spawn_compass(root: &mut ChildSpawnerCommands) {
    root.spawn((
        CompassRaster,
        GpuListLatch::default(),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        FocusPolicy::Pass,
    ));
}

/// The Minecraft world's minimap picture, as a map material.
const MINECRAFT_MINIMAP: &str = "mc_minimap";
/// The yaw of north on a Minecraft map: map +Y.
const MINECRAFT_NORTH_YAW: f32 = 90.0;

fn hide(pass: &mut HudTessPass) {
    pass.compass = TessJob::Hide;
}

struct DrawableCompass {
    image_name: String,
    bounds: CompassMapBounds,
    max_range: f32,
    north_yaw: f32,
}

struct CatalogCompass<'a> {
    menu: &'a assets::MenuDef,
    map: (usize, &'a MenuItem),
    player: Option<(usize, &'a MenuItem)>,
    enemies: Option<(usize, &'a MenuItem)>,
}

fn find_owner<'a>(menu: &'a assets::MenuDef, owner_draw: i32) -> Option<(usize, &'a MenuItem)> {
    menu.items
        .iter()
        .enumerate()
        .find(|(_, item)| item.owner_draw == owner_draw)
}

fn catalog_compass(catalog: &MenuCatalog, source_hud: bool) -> Option<CatalogCompass<'_>> {
    let menu = source_hud
        .then(|| catalog.get("nx1/source/minimap_fullscreen"))
        .flatten()
        .or_else(|| catalog.get(MINIMAP_MENU))?;
    let map = find_owner(menu, OWNER_DRAW_MAP)?;
    Some(CatalogCompass {
        menu,
        map,
        player: find_owner(menu, OWNER_DRAW_PLAYER),
        enemies: find_owner(menu, OWNER_DRAW_ENEMIES),
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_compass(
    surface: Res<crate::surface::Hud2dSurface>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    cg_clock: Res<CgFrameClock>,
    compass: Option<Res<assets::SessionCompass>>,
    catalog: Option<Res<MenuCatalog>>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut gaps: ResMut<HudPresentationGaps>,
    mut latch: ResMut<CompassPingLatch>,
    mut ping_bus: ResMut<WeaponFirePingBus>,
    mut pass: ResMut<HudTessPass>,
    view: Option<Res<frame::ViewSubject>>,
    local_vars: Res<crate::playercard::UiLocalVars>,
    (settings, weapons, minecraft, mut actions): (
        Res<frame::GameSettings>,
        Option<Res<assets::PreparedWeapons>>,
        Option<Res<frame::MinecraftUi>>,
        ResMut<net::ClientActionInput>,
    ),
) {
    take_fire_pings(
        &mut ping_bus,
        &presented,
        local.0,
        cg_clock.time(),
        &mut latch,
    );
    let killed_by_showing = (crate::scorebar::sys_milliseconds() as i32)
        .wrapping_sub(local_vars.int("ui_show_killedBy"))
        < 4000;
    if !surface.is_ready()
        || !settings.show_minimap
        || killed_by_showing
        || view.is_some_and(|v| v.hides_hud())
    {
        hide(&mut pass);
        return;
    }
    let Some(ps) = presented.player(local.0) else {
        hide(&mut pass);
        return;
    };
    let source_hud = compass
        .as_ref()
        .is_some_and(|c| c.namespace == Some(assets::AssetNamespace::Nx1));
    let Some(mut items) = catalog
        .as_ref()
        .and_then(|c| catalog_compass(c, source_hud))
    else {
        if catalog.is_none() {
            gaps.raise(GapCause::CompassNoCatalog);
        } else {
            gaps.raise(GapCause::CompassNoMapItem);
        }
        hide(&mut pass);
        return;
    };
    // CoD Online's minimap is a larger square in the corner.
    let codol_map = crate::codol_hud::active().then(|| {
        let mut item = items.map.1.clone();
        crate::codol_hud::place_minimap(&surface, &mut item.rect);
        item
    });
    if let Some(item) = &codol_map {
        items.map.1 = item;
    }
    // On a Minecraft map the minimap shows the Minecraft world.
    let block_world = minecraft
        .as_ref()
        .filter(|ui| ui.active)
        .and_then(|ui| ui.minimap.clone())
        .and_then(|(image, a, b)| {
            let map_ns = hud_images.map_namespace();
            hud_images.insert_runtime_in(map_ns, MINECRAFT_MINIMAP, image);
            // The picture has north (map +Y, Minecraft's -Z) up.
            Some(DrawableCompass {
                image_name: MINECRAFT_MINIMAP.to_owned(),
                bounds: compass_map_bounds_from_minimap_corners(a, b, MINECRAFT_NORTH_YAW)?,
                max_range: COMPASS_MAX_RANGE_DEFAULT_MP,
                north_yaw: MINECRAFT_NORTH_YAW,
            })
        });
    let Some(drawable) =
        block_world.or_else(|| resolve(compass.as_deref(), &mut hud_images, &mut gaps))
    else {
        hide(&mut pass);
        return;
    };

    // A location killstreak's map replaces the compass while it is open.
    if actions.location.kind != 0 {
        actions.location.north = drawable.bounds.north;
        let quads = location_select_quads(
            &surface,
            &drawable,
            hud_images.map_namespace(),
            ps,
            &actions.location,
        );
        pass.compass = TessJob::Quads(quads);
        return;
    }
    let uv = compass_partial_map_uv(
        drawable.bounds,
        [ps.origin[0], ps.origin[1]],
        drawable.max_range,
    );
    if uv.half_s <= 0.0 || uv.half_t <= 0.0 {
        hide(&mut pass);
        return;
    }
    let map_rotation = -(ps.viewangles[1] - drawable.north_yaw);

    let [player_w, player_h] = cg_compass_player_size(
        COMPASS_PLAYER_WIDTH_DEFAULT,
        COMPASS_PLAYER_HEIGHT_DEFAULT,
        COMPASS_SIZE_DEFAULT,
    );
    let [ping_w, ping_h] = cg_compass_friendly_size(
        COMPASS_FRIENDLY_WIDTH_DEFAULT,
        COMPASS_FRIENDLY_HEIGHT_DEFAULT,
        COMPASS_SIZE_DEFAULT,
    );

    let player_stem = items.player.and_then(|(_, item)| {
        if item.background.is_empty() {
            None
        } else {
            Some(item.background.as_str())
        }
    });

    let north = cg_compass_up_yaw_vector(ps.viewangles[1]);
    let player_xy = [ps.origin[0], ps.origin[1]];
    let jam_fade = {
        // Only an enemy's Scrambler jams the compass: in team modes a
        // teammate's does nothing (FFA, team 0, everyone is an enemy).
        let my_team = presented
            .snapshot()
            .and_then(|s| s.meta.for_client(local.0))
            .map_or(0, |m| m.client_state_team);
        let jammers = presented.snapshot().into_iter().flat_map(|snap| {
            snap.players.iter().filter_map(|(id, _)| {
                if *id == local.0 {
                    return None;
                }
                let their_team = snap.meta.for_client(*id).map_or(0, |m| m.client_state_team);
                if (my_team == 1 || my_team == 2) && their_team == my_team {
                    return None;
                }
                let other = presented.player(*id)?;
                if other.e_flags & playerstate_iw4::eflags::RADAR_JAM == 0 {
                    return None;
                }
                Some(other.origin)
            })
        });
        // So do the Scramblers they put down.
        let devices = presented.snapshot().into_iter().flat_map(|snap| {
            let reg = weapons.as_deref();
            let me = local.0;
            snap.projectiles.iter().filter_map(move |p| {
                if reg?.0.script_name_of(p.weapon) != "scrambler_mp" || p.owner == me {
                    return None;
                }
                let their_team = snap.meta.for_client(p.owner).map_or(0, |m| m.client_state_team);
                let friendly = (my_team == 1 || my_team == 2) && their_team == my_team;
                (!friendly).then_some(p.origin)
            })
        });
        let dist = cg_radar_jam_nearest_distance(ps.origin, jammers.chain(devices));
        let fade = cg_compass_fade_alpha(
            1.0,
            cg_radar_jam_intensity(dist, RADARJAM_DIST_MIN, RADARJAM_DIST_MAX, false),
        );
        // MW2's Counter-UAV and EMP black out the enemy's whole radar.
        let fade = match presented.snapshot() {
            // CoD Online's Hard Wired is never jammed this way.
            Some(snap)
                if ps.perks[1] & sim::PERK1_HARDWIRED == 0
                    && (ps.e_flags & playerstate_iw4::eflags::EMP_JAM != 0
                        || electronics_jammed(&snap.meta, local.0, cg_clock.time())) =>
            {
                0.0
            }
            _ => fade,
        };
        // Says when the compass starts and stops being jammed.
        static JAMMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let jammed = fade < 1.0;
        if JAMMED.swap(jammed, std::sync::atomic::Ordering::Relaxed) != jammed {
            diag::info!(Ui, "compass: jammed={jammed} (enemy Scrambler {dist:.0} units away)");
        }
        fade
    };
    let map_item = items.map.1;
    let local_team = presented
        .snapshot()
        .and_then(|s| s.meta.for_client(local.0))
        .map_or(3, |m| m.client_state_team);
    take_radar_pings(&presented, local.0, local_team, cg_clock.time(), &mut latch);
    take_perk_pings(&presented, local.0, local_team, cg_clock.time(), &mut latch);
    let mut live: Vec<([f32; 2], f32)> = Vec::new();
    for (&id, actor) in &latch.actors {
        let Some(meta) = presented
            .snapshot()
            .and_then(|s| s.meta.for_client(ClientId(id)))
        else {
            continue;
        };
        if local_team == 3
            || meta.client_state_team == 3
            || same_team(local_team, meta.client_state_team)
        {
            continue;
        }
        let Some(alpha) = cg_compass_sound_ping_fade(
            cg_clock.time(),
            actor.begin_fade_ms,
            actor.fade_s,
        ) else {
            continue;
        };
        let offset = cg_world_pos_to_compass_partial(
            north,
            player_xy,
            actor.last_pos,
            map_item.rect.h * COMPASS_SIZE_DEFAULT,
            drawable.max_range,
        );
        live.push((offset, alpha));
    }

    let mut list = build_compass_list(
        &surface,
        items.map,
        items.player.zip(player_stem),
        items.enemies,
        &drawable.image_name,
        hud_images.map_namespace(),
        uv,
        map_rotation,
        [player_w, player_h],
        [ping_w, ping_h],
        COMPASS_ENEMY_FIRING_PING_IMAGE,
        &live,
        jam_fade,
    );
    if source_hud {
        let mut chrome = Vec::new();
        for (index, item) in items
            .menu
            .items
            .iter()
            .enumerate()
            .take_while(|(_, item)| item.owner_draw == 0)
        {
            if item.background.is_empty() {
                continue;
            }
            let r = surface.apply_rect(
                item.rect.x,
                item.rect.y,
                item.rect.w * COMPASS_SIZE_DEFAULT,
                item.rect.h * COMPASS_SIZE_DEFAULT,
                item.rect.horz_align as i32,
                item.rect.vert_align as i32,
            );
            let mut color = item.fore_color;
            color[3] *= jam_fade;
            chrome.push(Draw2dCmd {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
                s0: 0.0,
                t0: 0.0,
                s1: 1.0,
                t1: 1.0,
                color,
                material: item.background.clone(),
                material_namespace: crate::images::HUD_CHROME_NAMESPACE,
                op: Draw2dOp::StretchPic,
                provenance: Draw2dProvenance::MenuItem {
                    menu: items.menu.name.clone(),
                    index,
                },
                layer: 1,
            });
        }
        chrome.append(&mut list.cmds);
        list.cmds = chrome;
    }
    if let Some(snapshot) = presented.snapshot() {
        let size = map_item.rect.h * COMPASS_SIZE_DEFAULT;
        for package in &snapshot.meta.care_packages {
            if cg_clock.time() < package.ready_at_ms || package.capture_ms == sim::CRATE_TAKEN {
                continue;
            }
            let offset = cg_world_pos_to_compass_partial(
                north,
                player_xy,
                [package.origin[0], package.origin[1]],
                size,
                drawable.max_range,
            );
            let offset =
                compass_clamp_offset(offset, [map_item.rect.w * COMPASS_SIZE_DEFAULT, size]);
            let cx = map_item.rect.x + map_item.rect.w * COMPASS_SIZE_DEFAULT * 0.5 + offset[0];
            let cy = map_item.rect.y + size * 0.5 + offset[1];
            let rect = surface.apply_rect(
                cx - 8.0,
                cy - 8.0,
                16.0,
                16.0,
                map_item.rect.horz_align as i32,
                map_item.rect.vert_align as i32,
            );
            let friendly = package.owner == local.0
                || (snapshot.meta.kind.is_team() && package.team == local_team);
            list.cmds.push(Draw2dCmd {
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
                s0: 0.0,
                t0: 0.0,
                s1: 1.0,
                t1: 1.0,
                color: [1.0, 1.0, 1.0, jam_fade],
                material: if friendly {
                    "compass_objpoint_ammo_friendly"
                } else {
                    "compass_objpoint_ammo_enemy"
                }
                .to_owned(),
                material_namespace: crate::images::HUD_CHROME_NAMESPACE,
                op: Draw2dOp::StretchPic,
                provenance: Draw2dProvenance::Objective,
                layer: 1,
            });
        }
    }

    let map_ns = hud_images.map_namespace();
    if hud_images
        .get(map_ns, &drawable.image_name, &mut images)
        .is_none()
    {
        hide(&mut pass);
        return;
    }

    let mut fonts = HashMap::new();
    if let Some(snapshot) = presented.snapshot()
        && snapshot.meta.kind.is_team()
        && let Some(font) = catalog
            .as_ref()
            .and_then(|c| c.font(crate::font_overlay::HUD_SMALL_FONT))
    {
        let team = snapshot
            .meta
            .for_client(local.0)
            .map(|m| m.client_state_team)
            .unwrap_or(0);
        let state = &snapshot.meta.objectives;
        let objectives = state
            .flags
            .iter()
            .chain(state.bombs.iter().filter(|b| !b.destroyed).map(|b| &b.view));
        let size = map_item.rect.h * COMPASS_SIZE_DEFAULT;
        for objective in objectives {
            let offset = cg_world_pos_to_compass_partial(
                north,
                player_xy,
                [objective.origin[0], objective.origin[1]],
                size,
                drawable.max_range,
            );
            let width = map_item.rect.w * COMPASS_SIZE_DEFAULT;
            let offset = compass_clamp_offset(offset, [width, size]);
            let x = map_item.rect.x + width * 0.5 + offset[0];
            let y = map_item.rect.y + size * 0.5 + offset[1];
            let r = surface.apply_rect(
                x - 8.0,
                y - 8.0,
                16.0,
                16.0,
                map_item.rect.horz_align as i32,
                map_item.rect.vert_align as i32,
            );
            list.cmds.push(Draw2dCmd {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
                s0: 0.0,
                t0: 0.0,
                s1: 1.0,
                t1: 1.0,
                color: [1.0, 1.0, 1.0, jam_fade],
                material: crate::objectives::marker_material(
                    snapshot.meta.kind,
                    state,
                    objective,
                    gamemode_iw4::Team::from_retail_u8(team as u8)
                        .unwrap_or(gamemode_iw4::Team::Free),
                ),
                material_namespace: crate::images::HUD_CHROME_NAMESPACE,
                op: Draw2dOp::StretchPic,
                provenance: Draw2dProvenance::Objective,
                layer: 1,
            });
        }
        fonts.insert(crate::font_overlay::HUD_SMALL_FONT.to_owned(), font);
        gaps.clear(HudGap::CompassObjectives);
    }
    let (mut quads, _) = crate::draw2d::tessellate_fonts(&list, &fonts);
    if let Some(snapshot) = presented.snapshot() {
        for (id, _) in &snapshot.players {
            if *id == local.0 {
                continue;
            }
            let Some(meta) = snapshot.meta.for_client(*id) else {
                continue;
            };
            if !same_team(local_team, meta.client_state_team) {
                continue;
            }
            let Some(other) = presented.alive_player(*id) else {
                continue;
            };
            let offset = cg_world_pos_to_compass_partial(
                north,
                player_xy,
                [other.origin[0], other.origin[1]],
                map_item.rect.h * COMPASS_SIZE_DEFAULT,
                drawable.max_range,
            );
            quads.push(friendly_quad(
                &surface,
                map_item,
                offset,
                [ping_w, ping_h],
                ps.viewangles[1] - other.viewangles[1],
                // An enemy Scrambler, Counter-UAV or EMP hides the enemies,
                // never your own team: friendlies keep their arrows.
                1.0,
            ));
        }
    }
    if quads.is_empty() {
        hide(&mut pass);
        return;
    }
    gaps.clear(HudGap::CompassMap);
    pass.compass = TessJob::Quads(quads);
}

fn build_compass_list(
    surface: &crate::surface::Hud2dSurface,
    map: (usize, &MenuItem),
    player: Option<((usize, &MenuItem), &str)>,
    enemies: Option<(usize, &MenuItem)>,
    map_image: &str,
    map_namespace: assets::AssetNamespace,
    uv: CompassMapUvWindow,
    rotation_deg: f32,
    player_size: [f32; 2],
    ping_size: [f32; 2],
    ping_image: &str,
    pings: &[([f32; 2], f32)],
    jam_fade: f32,
) -> Draw2dList {
    let (map_index, map_item) = map;
    let horz = map_item.rect.horz_align as i32;
    let vert = map_item.rect.vert_align as i32;
    let vw = map_item.rect.w * COMPASS_SIZE_DEFAULT;
    let vh = map_item.rect.h * COMPASS_SIZE_DEFAULT;
    let applied = surface.apply_rect(map_item.rect.x, map_item.rect.y, vw, vh, horz, vert);
    let provenance_map = Draw2dProvenance::MenuItem {
        menu: MINIMAP_MENU.into(),
        index: map_index,
    };
    let mut cmds = Vec::new();
    cmds.push(Draw2dCmd {
        material_namespace: map_namespace,
        x: applied.x,
        y: applied.y,
        w: applied.w,
        h: applied.h,
        s0: 0.0,
        t0: 0.0,
        s1: 1.0,
        t1: 1.0,
        color: map_item.fore_color,
        material: map_image.into(),
        op: Draw2dOp::RotateSt {
            center_s: uv.center[0],
            center_t: uv.center[1],
            radius_st: uv.radius_st,
            scale_final_s: uv.scale_final_s,
            scale_final_t: uv.scale_final_t,
            deg: rotation_deg,
        },
        provenance: provenance_map,
        layer: 1,
    });
    if let Some(((player_index, player_item), player_image)) = player {
        let cx = map_item.rect.x + vw * 0.5;
        let cy = map_item.rect.y + vh * 0.5;
        let pr = surface.apply_rect(
            cx - player_size[0] * 0.5,
            cy - player_size[1] * 0.5,
            player_size[0],
            player_size[1],
            horz,
            vert,
        );
        cmds.push(Draw2dCmd {
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            x: pr.x,
            y: pr.y,
            w: pr.w,
            h: pr.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            // Your own arrow is never jammed: an enemy Scrambler scrambles
            // the blips around you, not where you are (FFA on small maps had
            // it blink out whenever a bot with Scrambler came near).
            color: player_item.fore_color,
            material: player_image.into(),
            op: Draw2dOp::StretchPic,
            provenance: Draw2dProvenance::MenuItem {
                menu: MINIMAP_MENU.into(),
                index: player_index,
            },
            layer: 1,
        });
    }
    let ping_prov = match enemies {
        Some((index, _)) => Draw2dProvenance::MenuItem {
            menu: MINIMAP_MENU.into(),
            index,
        },
        None => Draw2dProvenance::OwnerDraw(OWNER_DRAW_ENEMIES),
    };
    for &(offset, alpha) in pings {
        let offset = compass_clamp_offset(offset, [vw, vh]);
        let cx = map_item.rect.x + vw * 0.5 + offset[0];
        let cy = map_item.rect.y + vh * 0.5 + offset[1];
        let pr = surface.apply_rect(
            cx - ping_size[0] * 0.5,
            cy - ping_size[1] * 0.5,
            ping_size[0],
            ping_size[1],
            horz,
            vert,
        );
        cmds.push(Draw2dCmd {
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            x: pr.x,
            y: pr.y,
            w: pr.w,
            h: pr.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color: [1.0, 1.0, 1.0, alpha * jam_fade],
            material: ping_image.into(),
            op: Draw2dOp::StretchPic,
            provenance: ping_prov.clone(),
            layer: 1,
        });
    }
    Draw2dList { cmds }
}

fn same_team(local: i32, other: i32) -> bool {
    matches!(local, 1 | 2) && local == other
}

fn friendly_quad(
    surface: &crate::surface::Hud2dSurface,
    map: &MenuItem,
    offset: [f32; 2],
    size: [f32; 2],
    yaw: f32,
    alpha: f32,
) -> crate::draw2d::Draw2dQuad {
    let map_size = [
        map.rect.w * COMPASS_SIZE_DEFAULT,
        map.rect.h * COMPASS_SIZE_DEFAULT,
    ];
    let offset = compass_clamp_offset(offset, map_size);
    let center = [
        map.rect.x + map_size[0] * 0.5 + offset[0],
        map.rect.y + map_size[1] * 0.5 + offset[1],
    ];
    let (sin, cos) = yaw.to_radians().sin_cos();
    let xy = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|p| {
        let x = p[0] * size[0];
        let y = p[1] * size[1];
        let r = surface.apply_rect(
            center[0] + x * cos - y * sin,
            center[1] + x * sin + y * cos,
            0.0,
            0.0,
            map.rect.horz_align as i32,
            map.rect.vert_align as i32,
        );
        [r.x, r.y]
    });
    crate::draw2d::Draw2dQuad {
        xy,
        st: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        color: [1.0, 1.0, 1.0, alpha],
        material: "compassping_friendly_mp".to_owned(),
        material_namespace: crate::images::HUD_CHROME_NAMESPACE,
        provenance: Draw2dProvenance::OwnerDraw(158),
        layer: 1,
        clip: None,
    }
}

/// Height of the killstreak map, in virtual (640x480) units.
const LOCATION_MAP_HEIGHT: f32 = 380.0;

/// MW2's location selector: the whole map, your arrow, the spot under the
/// cursor and (for the bombers) the heading of the run.
fn location_select_quads(
    surface: &crate::surface::Hud2dSurface,
    drawable: &DrawableCompass,
    map_namespace: assets::AssetNamespace,
    ps: &playerstate_iw4::PlayerState,
    cursor: &net::LocationSelectCursor,
) -> Vec<crate::draw2d::Draw2dQuad> {
    const CENTER: i32 = crate::HorizontalAlign::Center as i32;
    let bounds = drawable.bounds;
    let h = LOCATION_MAP_HEIGHT;
    let w = (h * bounds.world_size[0] / bounds.world_size[1].max(1.0)).min(600.0);
    let north = bounds.north;
    let east = [north[1], -north[0]];
    let to_screen = |p: [f32; 2]| {
        let d = [p[0] - bounds.upper_left[0], p[1] - bounds.upper_left[1]];
        let s = (d[0] * east[0] + d[1] * east[1]) / bounds.world_size[0];
        let t = -(d[0] * north[0] + d[1] * north[1]) / bounds.world_size[1];
        [-w * 0.5 + s * w, -h * 0.5 + t * h]
    };
    let screen_deg = |yaw: f32| {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let heading = [cos, sin];
        (heading[0] * east[0] + heading[1] * east[1])
            .atan2(heading[0] * north[0] + heading[1] * north[1])
            .to_degrees()
    };
    let quad = |center: [f32; 2], size: f32, deg: f32, material: &str, color: [f32; 4]| {
        let (sin, cos) = deg.to_radians().sin_cos();
        let xy = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|p| {
            let x = p[0] * size;
            let y = p[1] * size;
            let r = surface.apply_rect(
                center[0] + x * cos - y * sin,
                center[1] + x * sin + y * cos,
                0.0,
                0.0,
                CENTER,
                CENTER,
            );
            [r.x, r.y]
        });
        crate::draw2d::Draw2dQuad {
            xy,
            st: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            color,
            material: material.to_owned(),
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            provenance: Draw2dProvenance::OwnerDraw(OWNER_DRAW_MAP),
            layer: 1,
            clip: None,
        }
    };
    let placed = surface.apply_rect(-w * 0.5, -h * 0.5, w, h, CENTER, CENTER);
    let backdrop = surface.apply_rect(-w * 0.5 - 12.0, -h * 0.5 - 12.0, w + 24.0, h + 24.0, CENTER, CENTER);
    let map = Draw2dList {
        cmds: vec![Draw2dCmd {
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            x: backdrop.x,
            y: backdrop.y,
            w: backdrop.w,
            h: backdrop.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color: [0.02, 0.04, 0.05, 0.85],
            material: "white".into(),
            op: Draw2dOp::StretchPic,
            provenance: Draw2dProvenance::OwnerDraw(OWNER_DRAW_MAP),
            layer: 1,
        }, Draw2dCmd {
            material_namespace: map_namespace,
            x: placed.x,
            y: placed.y,
            w: placed.w,
            h: placed.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color: [1.0, 1.0, 1.0, 0.95],
            material: drawable.image_name.clone().into(),
            op: Draw2dOp::StretchPic,
            provenance: Draw2dProvenance::OwnerDraw(OWNER_DRAW_MAP),
            layer: 1,
        }],
    };
    let (mut quads, _) = crate::draw2d::tessellate_fonts(&map, &HashMap::new());
    let feet = [ps.origin[0], ps.origin[1]];
    quads.push(quad(
        to_screen(feet),
        14.0,
        screen_deg(ps.viewangles[1]),
        "compassping_friendly_mp",
        [0.4, 1.0, 0.4, 1.0],
    ));
    let target = [feet[0] + cursor.offset[0], feet[1] + cursor.offset[1]];
    let spot = to_screen(target);
    let heading = matches!(
        cursor.kind,
        sim::LOCATION_SELECT_AIRSTRIKE | sim::LOCATION_SELECT_STEALTH_BOMBER
    );
    if heading {
        // The bombs fall along this line through the spot.
        let (sin, cos) = cursor.yaw.to_radians().sin_cos();
        let half = if cursor.kind == sim::LOCATION_SELECT_STEALTH_BOMBER { 1_200.0 } else { 700.0 };
        for i in -4..=4 {
            let along = half * i as f32 / 4.0;
            let p = to_screen([target[0] + cos * along, target[1] + sin * along]);
            quads.push(quad(p, 7.0, 0.0, COMPASS_ENEMY_FIRING_PING_IMAGE, [1.0, 0.85, 0.3, 0.9]));
        }
        quads.push(quad(
            spot,
            30.0,
            screen_deg(cursor.yaw),
            "compassping_friendly_mp",
            if cursor.step == 1 { [1.0, 0.85, 0.3, 1.0] } else { [1.0, 1.0, 1.0, 0.8] },
        ));
    }
    quads.push(quad(spot, 22.0, 0.0, COMPASS_ENEMY_FIRING_PING_IMAGE, [1.0, 0.3, 0.2, 1.0]));
    quads
}

fn take_fire_pings(
    bus: &mut WeaponFirePingBus,
    presented: &PresentedSnapshot,
    local: ClientId,
    cg_time_ms: i32,
    latch: &mut CompassPingLatch,
) -> i32 {
    if latch.last_time.is_some_and(|last| cg_time_ms < last) || presented.snapshot().is_none() {
        latch.actors.clear();
        latch.last_radar_sweep = None;
    }
    latch.last_time = Some(cg_time_ms);
    latch.actors.retain(|_, actor| {
        cg_compass_sound_ping_fade(
            cg_time_ms,
            actor.begin_fade_ms,
            actor.fade_s,
        )
        .is_some()
    });
    let n = bus.pings.len() as i32;
    for ping in bus.pings.drain(..) {
        if ping.number == local.0 as i32 {
            continue;
        }
        let Ok(id) = u32::try_from(ping.number) else {
            continue;
        };
        // A shot shows whatever the shooter's perks, as in MW2: Cold-Blooded
        // hides from radar sweeps, and only a silencer keeps a shot off the
        // compass (the fire event skips silenced guns).
        latch.actors.insert(
            id,
            PingActor {
                begin_fade_ms: cg_time_ms,
                last_pos: ping.origin_xy,
                fade_s: hud_iw4::COMPASS_SOUND_PING_FADE_TIME_DEFAULT,
            },
        );
    }
    n
}

/// NX1's Recon (players painted for this team or by this player) and Revenge
/// (this player's last killer): refreshed every frame while they last.
fn take_perk_pings(
    presented: &PresentedSnapshot,
    local: ClientId,
    local_team: i32,
    now_ms: i32,
    latch: &mut CompassPingLatch,
) {
    let Some(snapshot) = presented.snapshot() else {
        return;
    };
    let revenge = snapshot
        .meta
        .for_client(local)
        .and_then(|meta| meta.revenge_target);
    for (id, _) in &snapshot.players {
        if *id == local {
            continue;
        }
        let Some(meta) = snapshot.meta.for_client(*id) else {
            continue;
        };
        let painted = meta.painted.is_some_and(|(team, by, until)| {
            now_ms < until && (by == local || same_team(local_team, team))
        });
        if !painted && revenge != Some(*id) {
            continue;
        }
        let Some(ps) = presented.alive_player(*id) else {
            continue;
        };
        latch.actors.insert(
            id.0,
            PingActor {
                begin_fade_ms: now_ms,
                last_pos: [ps.origin[0], ps.origin[1]],
                fade_s: hud_iw4::COMPASS_SOUND_PING_FADE_TIME_DEFAULT,
            },
        );
    }
}

fn take_radar_pings(
    presented: &PresentedSnapshot,
    local: ClientId,
    local_team: i32,
    now_ms: i32,
    latch: &mut CompassPingLatch,
) {
    let Some(snapshot) = presented.snapshot() else {
        return;
    };
    let Some(local_meta) = snapshot.meta.for_client(local) else {
        return;
    };
    let until = local_meta.radar_until_ms;
    if now_ms >= until {
        return;
    }
    let start = until.saturating_sub(gamemode_iw4::killstreaks::UAV_DURATION_MS as i32);
    let sweep =
        (now_ms.saturating_sub(start) as u32 / gamemode_iw4::killstreaks::RADAR_SWEEP_MS) as i32;
    if latch.last_radar_sweep == Some((until, sweep)) {
        return;
    }
    latch.last_radar_sweep = Some((until, sweep));
    for (id, _) in &snapshot.players {
        if *id == local {
            continue;
        }
        let Some(meta) = snapshot.meta.for_client(*id) else {
            continue;
        };
        if same_team(local_team, meta.client_state_team) {
            continue;
        }
        let Some(ps) = presented.alive_player(*id) else {
            continue;
        };
        if !radar_contact_trail_visible(ps.perks[0]) || ps.perks[1] & sim::PERK1_GHOST != 0 {
            continue;
        }
        latch.actors.insert(
            id.0,
            PingActor {
                begin_fade_ms: now_ms,
                last_pos: [ps.origin[0], ps.origin[1]],
                fade_s: RADAR_PING_FADE_S,
            },
        );
    }
}

fn resolve(
    compass: Option<&assets::SessionCompass>,
    hud_images: &mut HudImages,
    gaps: &mut HudPresentationGaps,
) -> Option<DrawableCompass> {
    let compass = compass?;
    let north_yaw = match compass.north_yaw {
        Some(authored) => authored,
        None => 0.0,
    };
    let Some(image_name) = compass.declaration.image.as_deref() else {
        gaps.raise(GapCause::CompassNoImageDeclared);
        return None;
    };
    let map_ns = hud_images.map_namespace();
    hud_images.ensure_rgba(map_ns, image_name);
    if hud_images.rgba(map_ns, image_name).is_none() {
        gaps.raise(GapCause::CompassImageMissing {
            name: image_name.to_owned(),
            miss: hud_images.miss_reason(),
        });
        return None;
    };
    let Some(corners) = compass.corners else {
        gaps.raise(GapCause::CompassNoMinimapCorners);
        return None;
    };
    let Some(bounds) = compass_map_bounds_from_minimap_corners(corners.a, corners.b, north_yaw)
    else {
        gaps.raise(GapCause::CompassCornersDegenerate);
        return None;
    };
    Some(DrawableCompass {
        image_name: image_name.to_owned(),
        bounds,
        max_range: match compass.declaration.max_range {
            Some(range) => range,
            None => COMPASS_MAX_RANGE_DEFAULT_MP,
        },
        north_yaw,
    })
}

/// Whether an enemy Counter-UAV or EMP is jamming `local`'s radar: one
/// from another team in team modes, from anyone else in free-for-all.
pub(crate) fn electronics_jammed(meta: &sim::SnapshotMeta, local: ClientId, now_ms: i32) -> bool {
    let my_team = meta.for_client(local).map_or(0, |m| m.client_state_team);
    let team_based = meta.kind.is_team();
    let hostile = |owner: ClientId, team: i32| owner != local && (!team_based || team != my_team);
    meta.uavs
        .iter()
        .any(|uav| uav.counter && now_ms < uav.expires_at_ms && hostile(uav.owner, uav.team))
        || meta
            .emp
            .is_some_and(|emp| now_ms < emp.until_ms && hostile(emp.owner, emp.team))
}

#[cfg(test)]
mod electronics_jam_tests {
    use super::*;

    fn uav(owner: u32, team: i32, counter: bool) -> sim::Uav {
        sim::Uav {
            id: owner,
            owner: ClientId(owner),
            team,
            center: [0.0; 3],
            origin: [0.0; 3],
            started_at_ms: 0,
            expires_at_ms: 30_000,
            counter,
        }
    }

    #[test]
    fn counter_uav_jams_enemies_not_its_owner() {
        let mut meta = sim::SnapshotMeta::default();
        meta.kind = gamemode_iw4::GameModeKind::FreeForAll;
        meta.uavs.push(uav(1, 0, true));
        assert!(!electronics_jammed(&meta, ClientId(1), 1_000), "owner");
        assert!(electronics_jammed(&meta, ClientId(2), 1_000), "FFA enemy");
        assert!(!electronics_jammed(&meta, ClientId(2), 31_000), "expired");
        meta.uavs[0].counter = false;
        assert!(!electronics_jammed(&meta, ClientId(2), 1_000), "a plain UAV jams nobody");
    }

    #[test]
    fn emp_spares_the_owners_team() {
        let mut meta = sim::SnapshotMeta::default();
        meta.kind = gamemode_iw4::GameModeKind::TeamDeathmatch;
        let mut friend = sim::ClientSnapshotMeta::default();
        friend.client_state_team = 1;
        let mut enemy = sim::ClientSnapshotMeta::default();
        enemy.client_state_team = 2;
        meta.clients = vec![(ClientId(2), friend), (ClientId(3), enemy)];
        meta.emp = Some(sim::EmpBlast { owner: ClientId(1), team: 1, until_ms: 60_000 });
        assert!(!electronics_jammed(&meta, ClientId(2), 1_000), "teammate");
        assert!(electronics_jammed(&meta, ClientId(3), 1_000), "enemy");
    }
}

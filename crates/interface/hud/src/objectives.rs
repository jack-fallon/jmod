use crate::draw2d::{
    Draw2dCmd, Draw2dList, Draw2dOp, Draw2dProvenance, Draw2dQuad, tessellate_fonts,
};
use bevy::prelude::*;
use gamemode_iw4::{GameModeKind, Team};

fn previous_progress(previous: Option<(&sim::Snapshot, f32)>, id: u32) -> Option<(f32, f32)> {
    let (snapshot, phase) = previous?;
    let state = &snapshot.meta.objectives;
    let found = state
        .flags
        .iter()
        .chain(state.bombs.iter().map(|site| &site.view))
        .chain(state.radios.iter().map(|radio| &radio.view))
        .find(|view| view.id == id)?;
    Some((found.progress, phase))
}

fn interpolated_progress(
    view: &sim::ObjectiveView,
    previous: Option<(&sim::Snapshot, f32)>,
) -> f32 {
    match previous_progress(previous, view.id) {
        Some((before, phase)) => before + (view.progress - before) * phase.clamp(0.0, 1.0),
        None => view.progress,
    }
}

fn marker_color(view: &sim::ObjectiveView, team: Team, cg_time: i32) -> [f32; 4] {
    let rgba = if let Some(flash) = view.flash.filter(|flash| flash.shows_to(team)) {
        let time = flash
            .stop_ms
            .map_or(cg_time, |stop| cg_time.min(stop as i32));
        let elem = hud_iw4::objective_flash_elem(
            [255, 255, 255],
            hud_iw4::OBJECTIVE_MARKER_ALPHA,
            flash.start_ms as i32,
            time,
        );
        if let Some(stop_ms) = flash.stop_ms.filter(|stop| cg_time >= *stop as i32) {
            let from = hud_iw4::bg_lerp_hud_colors(&elem, stop_ms as i32);
            let to_alpha = (hud_iw4::OBJECTIVE_MARKER_ALPHA * 255.0) as u8;
            let fade = hud_iw4::HudElem {
                from_color_rgba: hud_iw4::color_rgba(255, 255, 255, from[3]),
                color_rgba: hud_iw4::color_rgba(255, 255, 255, to_alpha),
                fade_start_time: stop_ms as i32,
                fade_time: sim::MATCH_TICK_MS as i32,
                ..Default::default()
            };
            hud_iw4::bg_lerp_hud_colors(&fade, cg_time)
        } else {
            hud_iw4::bg_lerp_hud_colors(&elem, cg_time)
        }
    } else {
        [
            255,
            255,
            255,
            (hud_iw4::OBJECTIVE_MARKER_ALPHA * 255.0) as u8,
        ]
    };
    [
        rgba[0] as f32 / 255.0,
        rgba[1] as f32 / 255.0,
        rgba[2] as f32 / 255.0,
        rgba[3] as f32 / 255.0,
    ]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    surface: &crate::surface::Hud2dSurface,
    catalog: &assets::MenuCatalog,
    strings: Option<&assets::LocalizeCatalog>,
    snapshot: &sim::Snapshot,
    previous: Option<(&sim::Snapshot, f32)>,
    local: sim::ClientId,
    cg_time: i32,
    camera: Option<(&Camera, &GlobalTransform)>,
    teams: Option<&assets::MapTeamSettings>,
) -> Vec<Draw2dQuad> {
    let mode = snapshot.meta.kind;
    if !mode.is_team() {
        return Vec::new();
    }
    let Some(font) = catalog.font("fonts/hudbigfont") else {
        return Vec::new();
    };
    let state = &snapshot.meta.objectives;
    let team = snapshot
        .meta
        .for_client(local)
        .and_then(|m| Team::from_retail_u8(m.client_state_team as u8))
        .unwrap_or(Team::Free);
    let mut list = Draw2dList::default();
    let mut graphics = Vec::new();
    let mut text = |label: String, x: f32, y: f32, scale: f32, color: [f32; 4], physical: bool| {
        let w = crate::chrome::ui_text_width(font, &label, scale);
        let ns = hud_iw4::r_normalized_text_scale(font.pixel_height, scale);
        let rect = surface.apply_rect(x - w * 0.5, y, ns, ns, 0, 0);
        list.cmds.push(Draw2dCmd {
            x: if physical {
                x - w * surface.height() / 480.0 * 0.5
            } else {
                rect.x
            },
            y: if physical { y } else { rect.y },
            w: rect.w,
            h: rect.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color,
            material: assets::AssetRef::bare_name(&font.material).to_owned(),
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            op: Draw2dOp::TextRun {
                font: "fonts/hudbigfont".to_owned(),
                scale: ns,
                text: label,
                loc_key: String::new(),
                style: crate::draw2d::TEXT_STYLE_HUDELEM,
                fx: None,
                glow: None,
            },
            provenance: Draw2dProvenance::Objective,
            layer: 1,
        });
    };
    let white = [1.0; 4];
    // (view, hidden, material, marker height)
    let mut entries: Vec<(&sim::ObjectiveView, bool, String, f32)> = Vec::new();
    let alive = snapshot.meta.phase == sim::MatchPhase::Playing
        && snapshot
            .meta
            .for_client(local)
            .is_some_and(|m| m.lifecycle == sim::ClientLifecycle::Alive);
    let bomb_icon = match mode {
        GameModeKind::Demolition => state.attackers == team,
        GameModeKind::SearchAndDestroy | GameModeKind::Sabotage => state
            .portables
            .first()
            .is_some_and(|bomb| bomb.carrier == Some(local)),
        _ => false,
    };
    if bomb_icon && alive {
        let rect = surface.apply_rect(-140.0, -115.0, 50.0, 50.0, 10, 10);
        graphics.push(quad(
            "hud_suitcase_bomb".into(),
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            [1.0, 1.0, 1.0, 0.75],
        ));
    }
    match mode {
        GameModeKind::Domination => {
            entries.extend(
                state
                    .flags
                    .iter()
                    .map(|flag| (flag, false, marker_material(mode, state, flag, team), 100.0)),
            );
        }
        GameModeKind::Headquarters => {
            if let Some(radio) = state.hq_active.and_then(|i| state.radios.get(i as usize)) {
                let base = if radio.view.owner == team {
                    "waypoint_defend"
                } else if radio.view.owner == Team::Free {
                    "waypoint_captureneutral"
                } else {
                    "waypoint_capture"
                };
                entries.push((&radio.view, false, base.to_owned(), 64.0));
            }
        }
        GameModeKind::CaptureTheFlag => {
            for flag in &state.portables {
                let carrier_team = flag.carrier.and_then(|id| {
                    snapshot
                        .meta
                        .for_client(id)
                        .and_then(|m| Team::from_retail_u8(m.client_state_team as u8))
                });
                let base = match (flag.view.owner == team, carrier_team) {
                    (true, Some(_)) => "waypoint_kill",
                    (true, None) => "waypoint_defend",
                    (false, Some(t)) if t == team => "waypoint_escort",
                    (false, _) => "waypoint_capture",
                };
                let hidden = flag.carrier == Some(local);
                entries.push((&flag.view, hidden, base.to_owned(), 85.0));
            }
        }
        _ => {
            let bomb_down = mode != GameModeKind::Demolition
                && state.bombs.iter().any(|b| b.planted_at_ms.is_some());
            entries.extend(state.bombs.iter().map(|site| {
                let hidden = site.destroyed || (bomb_down && site.planted_at_ms.is_none());
                (
                    &site.view,
                    hidden,
                    marker_material(mode, state, &site.view, team),
                    64.0,
                )
            }));
            if let Some(bomb) = state.portables.first().filter(|b| !b.hidden) {
                let carrier_team = bomb.carrier.and_then(|id| {
                    snapshot
                        .meta
                        .for_client(id)
                        .and_then(|m| Team::from_retail_u8(m.client_state_team as u8))
                });
                let base = match carrier_team {
                    None => "waypoint_bomb",
                    Some(t) if t == team => "waypoint_escort",
                    Some(_) => "waypoint_kill",
                };
                // S&D keeps its bomb a secret from the defenders.
                let hidden = bomb.carrier == Some(local)
                    || (mode == GameModeKind::SearchAndDestroy && state.attackers != team);
                entries.push((&bomb.view, hidden, base.to_owned(), 32.0));
            }
        }
    }
    for (view, destroyed, shader, height) in &entries {
        let friendly = view.owner == team;

        let color = marker_color(view, team, cg_time);
        if !destroyed && let Some((camera, transform)) = camera {
            let point = Vec3::from_array(view.origin) + Vec3::Z * *height;
            if let Some(pos) = surface.world_to_hud(camera, transform, point) {
                let pos = Vec2::new(
                    pos.x.clamp(
                        65.0 * surface.height() / 480.0,
                        surface.width() - 65.0 * surface.height() / 480.0,
                    ),
                    pos.y.clamp(110.0, surface.height() - 70.0),
                );
                let size = 28.0 * surface.height() / 480.0;
                graphics.push(quad(
                    shader.clone(),
                    pos.x - size * 0.5,
                    pos.y - size,
                    size,
                    size,
                    color,
                ));
            }
        }
        if !destroyed
            && view.users.contains(&local)
            && snapshot.meta.phase == sim::MatchPhase::Playing
        {
            let active = if matches!(mode, GameModeKind::Domination | GameModeKind::Headquarters) {
                !friendly && view.capturing == team
            } else {
                state.bombs.iter().any(|b| {
                    b.view.id == view.id && b.user == Some(local) && b.hold.use_rate != 0.0
                })
            };
            if active {
                let hint = if mode == GameModeKind::Domination {
                    "MP_SECURING_POSITION"
                } else if mode == GameModeKind::Headquarters {
                    "MP_CAPTURING_HQ"
                } else if state
                    .bombs
                    .iter()
                    .any(|b| b.view.id == view.id && b.planted_at_ms.is_some())
                {
                    "MP_DEFUSING_EXPLOSIVE"
                } else {
                    "MP_PLANTING_EXPLOSIVE"
                };
                if let Some(label) = strings.and_then(|s| s.text(hint)) {
                    text(
                        label.to_owned(),
                        320.0,
                        172.2,
                        hud_iw4::hudelem_text_scale(6, 0.6),
                        white,
                        false,
                    );
                }
                let bg = surface.apply_rect(258.0, 172.5, 124.0, 13.0, 0, 0);
                graphics.push(quad(
                    "progress_bar_bg".into(),
                    bg.x,
                    bg.y,
                    bg.w,
                    bg.h,
                    [0.0, 0.0, 0.0, 0.5],
                ));
                let progress = interpolated_progress(view, previous);
                let width = (120.0 * progress.clamp(0.0, 1.0) + 0.5).floor().max(1.0);
                let bar = surface.apply_rect(260.0, 174.5, width, 9.0, 0, 0);
                graphics.push(quad(
                    "progress_bar_fill".into(),
                    bar.x,
                    bar.y,
                    bar.w,
                    bar.h,
                    white,
                ));
            }
        }
    }
    list.cmds.extend(graphics);
    // A Zombies match has nobody to win against; its own end says how far it
    // got.
    if snapshot.meta.zombies.is_none() {
        list.cmds.extend(outcome_panel(
            surface, font, strings, teams, state, mode, team, cg_time,
        ));
    }
    if let Some(cmd) = spectating_caption(surface, font, snapshot, local) {
        list.cmds.push(cmd);
    }
    let fonts = std::collections::HashMap::from([("fonts/hudbigfont".to_owned(), font)]);
    tessellate_fonts(&list, &fonts).0
}

fn quad(material: String, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> Draw2dCmd {
    Draw2dCmd {
        x,
        y,
        w,
        h,
        s0: 0.0,
        t0: 0.0,
        s1: 1.0,
        t1: 1.0,
        color,
        material: material.into(),
        material_namespace: crate::images::HUD_CHROME_NAMESPACE,
        op: Draw2dOp::StretchPic,
        provenance: Draw2dProvenance::Objective,
        layer: 1,
    }
}

pub(crate) fn marker_material(
    mode: GameModeKind,
    state: &sim::ObjectiveMatch,
    view: &sim::ObjectiveView,
    team: Team,
) -> String {
    let base = if mode == GameModeKind::Domination {
        if view.owner == team {
            "waypoint_defend"
        } else if view.owner == Team::Free {
            "waypoint_captureneutral"
        } else {
            "waypoint_capture"
        }
    } else {
        let planted = state
            .bombs
            .iter()
            .any(|b| b.view.id == view.id && b.planted_at_ms.is_some());
        // Each site's defenders are its owner; Sabotage's sites stay put.
        match (team != view.owner, planted) {
            (true, false) => "waypoint_target",
            (false, true) => "waypoint_defuse",
            _ => "waypoint_defend",
        }
    };
    if view.label.is_empty() {
        return base.to_owned();
    }
    format!("{base}_{}", view.label.to_ascii_lowercase())
}

/// One centred hudelem-style text run: MW2's `createFontString( "hudbig" )`.
#[allow(clippy::too_many_arguments)]
fn outcome_text(
    surface: &crate::surface::Hud2dSurface,
    font: &assets::FontDef,
    label: String,
    y: f32,
    font_scale: f32,
    color: [f32; 4],
    glow: [f32; 4],
    fx: Option<crate::draw2d::TextRunFx>,
) -> Draw2dCmd {
    let scale = hud_iw4::hudelem_text_scale(6, font_scale);
    let w = crate::chrome::ui_text_width(font, &label, scale);
    let ns = hud_iw4::r_normalized_text_scale(font.pixel_height, scale);
    let rect = surface.apply_rect(320.0 - w * 0.5, y, ns, ns, 0, 0);
    Draw2dCmd {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
        s0: 0.0,
        t0: 0.0,
        s1: 1.0,
        t1: 1.0,
        color,
        material: assets::AssetRef::bare_name(&font.material).to_owned(),
        material_namespace: crate::images::HUD_CHROME_NAMESPACE,
        op: Draw2dOp::TextRun {
            font: "fonts/hudbigfont".to_owned(),
            scale: ns,
            text: label,
            loc_key: String::new(),
            style: crate::draw2d::TEXT_STYLE_HUDELEM,
            fx,
            glow: crate::chrome::text_run_glow(font, glow),
        },
        provenance: Draw2dProvenance::Objective,
        layer: 1,
    }
}

/// `_hud_message.gsc teamOutcomeNotify`: the round (or match) result over the
/// reason it ended, both teams' icons and their rounds won (score in modes
/// without rounds). A side switch then shows `displayRoundSwitch`'s
/// "HALFTIME"/"INTERMISSION" over "Switching Sides".
#[allow(clippy::too_many_arguments)]
fn outcome_panel(
    surface: &crate::surface::Hud2dSurface,
    font: &assets::FontDef,
    strings: Option<&assets::LocalizeCatalog>,
    teams: Option<&assets::MapTeamSettings>,
    state: &sim::ObjectiveMatch,
    mode: GameModeKind,
    team: Team,
    cg_time: i32,
) -> Vec<Draw2dCmd> {
    let Some(ended) = state
        .ended_at_ms
        .filter(|_| state.match_over || state.round_end_at_ms.is_some())
    else {
        return Vec::new();
    };
    let loc = |key: &str, fallback: &str| {
        strings
            .and_then(|s| s.text(key))
            .unwrap_or(fallback)
            .to_owned()
    };
    let team = if team == Team::Free {
        Team::Allies
    } else {
        team
    };
    let other = sim::other_team(team);
    let round = !state.match_over && mode.is_bomb_mode();
    // The switch screen follows the result once the round-end delay is up.
    let switching = round
        && sim::switches_sides_after(mode, state.round)
        && cg_time >= (ended + gamemode_iw4::dd::ROUND_END_MS) as i32;
    let neutral_glow = [0.2, 0.3, 0.7, 1.0];
    let (title, color, glow) = if switching {
        let halftime = mode == GameModeKind::SearchAndDestroy
            && state.round == gamemode_iw4::sd::WIN_LIMIT - 1;
        let title = if halftime {
            loc("MP_HALFTIME", "Halftime")
        } else {
            loc("MP_INTERMISSION", "Intermission")
        };
        (title, [1.0; 4], neutral_glow)
    } else {
        match state.winner {
            None if round => (loc("MP_ROUND_DRAW", "Round Draw"), [1.0; 4], neutral_glow),
            None => (loc("MP_MATCH_TIE", "Draw"), [1.0; 4], neutral_glow),
            Some(w) if w == team && round => (
                loc("MP_ROUND_WIN", "Round Win"),
                [0.6, 0.9, 0.6, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ),
            Some(w) if w == team => (
                loc("MP_VICTORY", "Victory"),
                [0.6, 0.9, 0.6, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ),
            Some(_) if round => (
                loc("MP_ROUND_LOSS", "Round Loss"),
                [0.7, 0.3, 0.2, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ),
            Some(_) => (
                loc("MP_DEFEAT", "Defeat"),
                [0.7, 0.3, 0.2, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ),
        }
    };
    let team_name = |t: Team| {
        let key = teams.and_then(|teams| match t {
            Team::Axis => teams.axis_name.as_ref(),
            _ => teams.allies_name.as_ref(),
        });
        key.and_then(|key| strings.and_then(|s| s.text_asset(key)))
            .map(str::to_owned)
    };
    let reason = if switching {
        loc("MP_SWITCHING_SIDES", "Switching Sides")
    } else {
        match state.end_reason {
            sim::EndReason::None => String::new(),
            sim::EndReason::TimeLimit => loc("MP_TIME_LIMIT_REACHED", "Time Limit Reached"),
            sim::EndReason::ScoreLimit => loc("MP_SCORE_LIMIT_REACHED", "Score Limit Reached"),
            sim::EndReason::TargetDestroyed => loc("MP_TARGET_DESTROYED", "Target Destroyed"),
            sim::EndReason::BombDefused => loc("MP_BOMB_DEFUSED", "Bomb Defused"),
            sim::EndReason::AxisEliminated | sim::EndReason::AlliesEliminated => {
                let gone = if state.end_reason == sim::EndReason::AxisEliminated {
                    Team::Axis
                } else {
                    Team::Allies
                };
                team_name(gone).map_or_else(
                    || loc("MP_ENEMIES_ELIMINATED", "Enemies Eliminated"),
                    |name| assets::codol_text::tr("&&1 Eliminated").replace("&&1", &name),
                )
            }
        }
    };
    // `setPulseFX( 100, 60000, 1000 )`, from when this screen came up.
    let birth = if switching {
        (ended + gamemode_iw4::dd::ROUND_END_MS) as i32
    } else {
        ended as i32
    };
    let fx = Some(crate::draw2d::TextRunFx {
        scene_time: cg_time,
        fx: hud_iw4::TextPulseFx {
            birth_time: birth.min(cg_time),
            letter_time: 100,
            decay_start_time: 60_000,
            decay_duration: 1_000,
        },
    });
    let mut out = vec![
        outcome_text(surface, font, title, 96.0, 1.5, color, glow, fx),
        outcome_text(
            surface,
            font,
            reason,
            134.0,
            1.0,
            [1.0; 4],
            neutral_glow,
            fx,
        ),
    ];
    // Icons fade in over half a second, 60 units either side of centre.
    let alpha = ((cg_time - birth) as f32 / 500.0).clamp(0.0, 1.0);
    let rounds = mode.is_bomb_mode();
    for (side, t) in [(-1.0f32, team), (1.0, other)] {
        let x = 320.0 + side * 60.0;
        let icon = teams.and_then(|teams| match t {
            Team::Axis => teams.axis.clone(),
            _ => teams.allies.clone(),
        });
        if let Some(icon) = icon {
            let r = surface.apply_rect(x - 35.0, 170.0, 70.0, 70.0, 0, 0);
            out.push(Draw2dCmd {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
                s0: 0.0,
                t0: 0.0,
                s1: 1.0,
                t1: 1.0,
                color: [1.0, 1.0, 1.0, alpha],
                material: icon.name.clone(),
                material_namespace: icon.namespace,
                op: Draw2dOp::StretchPic,
                provenance: Draw2dProvenance::Objective,
                layer: 1,
            });
        }
        // `game["roundsWon"]` in round modes, the team score otherwise.
        let score = state.scores[t as usize];
        let team_glow = teams
            .and_then(|teams| match t {
                Team::Axis => teams.axis_color,
                _ => teams.allies_color,
            })
            .map_or(neutral_glow, |rgb| [rgb[0], rgb[1], rgb[2], 1.0]);
        let mut number = outcome_text(
            surface,
            font,
            score.to_string(),
            246.0,
            1.25,
            [1.0; 4],
            team_glow,
            fx,
        );
        let _ = rounds;
        let shift = surface.apply_rect(x, 0.0, 0.0, 0.0, 0, 0).x
            - surface.apply_rect(320.0, 0.0, 0.0, 0.0, 0, 0).x;
        number.x += shift;
        out.push(number);
    }
    out
}

/// Who the dead player is watching, along the bottom of the screen.
fn spectating_caption(
    surface: &crate::surface::Hud2dSurface,
    font: &assets::FontDef,
    snapshot: &sim::Snapshot,
    local: sim::ClientId,
) -> Option<Draw2dCmd> {
    let meta = snapshot.meta.for_client(local)?;
    if meta.lifecycle != sim::ClientLifecycle::Dead || meta.killcam_hud.is_some() {
        return None;
    }
    let target = snapshot.meta.for_client(meta.spectating?)?;
    let name = String::from_utf8_lossy(&target.name);
    let name = name.trim_end_matches('\0');
    Some(outcome_text(
        surface,
        font,
        assets::codol_text::tr("Spectating &&1  [Fire] next  [Aim] previous")
            .replace("&&1", name),
        430.0,
        0.6,
        [1.0; 4],
        [0.2, 0.3, 0.7, 1.0],
        None,
    ))
}

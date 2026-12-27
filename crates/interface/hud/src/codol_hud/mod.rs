//! CoD Online's HUD: the CoD Online edition's own look for the minimap, the
//! score, the kill feed, the weapon panel, killstreaks and announcements.
//!
//! The 2014 game files jmod reads still carry an MW2-shaped HUD, so the
//! layout here follows pictures of the later game; the fonts, weapon, perk
//! and map icons are CoD Online's. The MW2 HUD systems keep running and
//! keep their state (kill feed lines, splash queue, when to hide); this one
//! runs after them and draws over their jobs.

mod paint;
mod zombies;

use assets::codol_font::HudFace;
use assets::{AssetNamespace, MenuCatalog, PreparedLocalizedStrings, PreparedWeapons};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use gamemode_iw4::killstreaks::{self, Killstreak};
use net::{CgWeaponSelect, LocalPresentClient, PresentedSnapshot};
use playerstate_iw4::PlayerState;

use self::paint::{Align, HudFonts, KEY, Painter, Rgba, Screen, Side};
use crate::ammo::{offhand_ammo, offhand_weapon_index, weaponbar_ammo};
use crate::draw2d::Draw2dQuad;
use crate::gaps::HudPresentationGaps;
use crate::gpu_list::{HudTessPass, TessJob};
use crate::images::{HUD_CHROME_NAMESPACE, HudImages};
use crate::killfeed::{KillfeedLine, KillfeedWindow};
use crate::scorebar::sys_milliseconds;
use crate::splash::SplashSlots;

const CODOL: AssetNamespace = AssetNamespace::Codol;

const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const BLUE: Rgba = [KEY[0], KEY[1], KEY[2], 1.0];
const ORANGE: Rgba = [0.96, 0.42, 0.10, 1.0];
const FRIEND: Rgba = [0.45, 0.80, 1.0, 1.0];
const LINE: Rgba = [1.0, 1.0, 1.0, 0.75];
const PANEL: Rgba = [0.04, 0.05, 0.06, 0.55];

/// The minimap's square, on the 2000x1125 layout.
const MAP: [f32; 4] = [6.0, 39.0, 271.0, 271.0];
/// The heading strip on top of it.
const STRIP: [f32; 4] = [6.0, 12.0, 271.0, 26.0];
/// Strip units per 45 degrees.
const STRIP_STEP: f32 = 67.0;

/// Whether this HUD is the one to draw.
pub(crate) fn active() -> bool {
    diag::edition::is_cod_online()
}

/// The colour of a name over a head.
pub(crate) fn name_color(own_team: i32, team: i32) -> Rgba {
    if matches!(own_team, 1 | 2) && own_team == team {
        FRIEND
    } else {
        ORANGE
    }
}

/// Moves the minimap to its place in this HUD. MW2's compass code works in
/// menu units, so the square is turned back into those.
pub(crate) fn place_minimap(surface: &crate::surface::Hud2dSurface, rect: &mut assets::MenuRect) {
    let unit = screen(surface).unit;
    let (horz, vert) = (i32::from(rect.horz_align), i32::from(rect.vert_align));
    let one = surface.apply_rect(0.0, 0.0, 1.0, 1.0, horz, vert);
    if one.w <= 0.0 || one.h <= 0.0 {
        return;
    }
    let size = hud_iw4::COMPASS_SIZE_DEFAULT;
    rect.x = (MAP[0] * unit - one.x) / one.w;
    rect.y = (MAP[1] * unit - one.y) / one.h;
    rect.w = MAP[2] * unit / one.w / size;
    rect.h = MAP[3] * unit / one.h / size;
}

fn screen(surface: &crate::surface::Hud2dSurface) -> Screen {
    Screen::new(
        surface.width(),
        surface.height(),
        crate::presentation_scale::hud_scale(),
    )
}

#[derive(SystemParam)]
pub(crate) struct Match<'w> {
    presented: Res<'w, PresentedSnapshot>,
    local: Res<'w, LocalPresentClient>,
    select: Res<'w, CgWeaponSelect>,
    actions: Res<'w, net::ClientActionInput>,
    input: Option<Res<'w, frame::HudInputView>>,
    minecraft: Option<Res<'w, frame::MinecraftUi>>,
    settings: Res<'w, frame::GameSettings>,
    killfeed: Res<'w, KillfeedWindow>,
    splashes: Res<'w, SplashSlots>,
    cards: Res<'w, crate::playercard::PlayerCardCache>,
    view: Option<Res<'w, frame::ViewSubject>>,
}

impl Match<'_> {
    /// Round-based Zombies is played.
    fn zombies(&self) -> bool {
        self.presented.snapshot().is_some_and(|s| s.meta.zombies.is_some())
    }
}

#[derive(SystemParam)]
pub(crate) struct Content<'w> {
    catalog: Option<Res<'w, MenuCatalog>>,
    strings: Option<Res<'w, PreparedLocalizedStrings>>,
    weapons: Option<Res<'w, PreparedWeapons>>,
    compass: Option<Res<'w, assets::SessionCompass>>,
}

pub(crate) fn update(
    surface: Res<crate::surface::Hud2dSurface>,
    game: Match,
    content: Content,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut gaps: ResMut<HudPresentationGaps>,
    mut pass: ResMut<HudTessPass>,
    mut fonts: Local<HudFonts>,
) {
    if !active()
        || !surface.is_ready()
        || !fonts.ready()
        || game.minecraft.as_ref().is_some_and(|ui| ui.active)
    {
        return;
    }
    let mut paint = Painter::new(screen(&surface), &mut fonts, &mut hud_images, &mut images);

    // The map a location killstreak opens has no frame.
    if game.actions.location.kind == 0
        && let TessJob::Quads(map) = std::mem::take(&mut pass.compass)
    {
        let north = content
            .compass
            .as_ref()
            .and_then(|c| c.north_yaw)
            .unwrap_or(0.0);
        let yaw = game
            .presented
            .player(game.local.0)
            .map_or(0.0, |ps| ps.viewangles[1]);
        let picture = content
            .compass
            .as_ref()
            .and_then(|c| c.declaration.image.as_deref());
        pass.compass = TessJob::Quads(minimap(&mut paint, map, picture, north - yaw));
    }

    if matches!(pass.scorebar, TessJob::Quads(_)) {
        if game.zombies() {
            zombies::block(&mut paint, &game);
            zombies::middle(&mut paint, &game);
        } else {
            score_block(&mut paint, &game);
        }
        score_tag(&mut paint, &game);
        pass.scorebar = TessJob::Quads(paint.take());
    }

    if game.zombies() {
        // Only one's own end would show here.
        pass.killfeed = TessJob::Hide;
    } else if matches!(pass.killfeed, TessJob::Quads(_)) {
        kill_feed(&mut paint, &game);
        pass.killfeed = job(paint.take());
    }

    // The card of whoever earned something goes under the kill feed.
    if let TessJob::Quads(card) = &mut pass.playercard {
        let down = 185.0 * screen(&surface).unit;
        for quad in card {
            for corner in &mut quad.xy {
                corner[1] += down;
            }
            if let Some(clip) = &mut quad.clip {
                clip[1] += down;
                clip[3] += down;
            }
        }
    }

    let killcam = game.view.as_deref().is_some_and(|view| view.hides_hud());
    if !game.zombies() && (killcam || matches!(pass.scorebar, TessJob::Quads(_))) {
        kill_card(&mut paint, &game, &content, killcam);
        let card = paint.take();
        match &mut pass.playercard {
            TessJob::Quads(quads) => quads.extend(card),
            _ if !card.is_empty() => pass.playercard = TessJob::Quads(card),
            _ => {}
        }
    }

    if matches!(pass.weaponbar, TessJob::Quads(_)) {
        if let Some(ps) = game.presented.alive_player(game.local.0) {
            weapon_panel(&mut paint, &game, &content, ps, &mut gaps);
            if !game.zombies() {
                streaks(&mut paint, &game);
            }
        }
        pass.weaponbar = job(paint.take());
    }

    // Teams and their objective say nothing here.
    if game.zombies() {
        pass.match_start = TessJob::Hide;
    }
    if matches!(pass.splash, TessJob::Quads(_)) {
        splash(&mut paint, &game, &content);
        let quads = paint.take();
        // Both stand in the upper middle: during play the announcement
        // covers the objective, afterwards the result covers it.
        let playing = game
            .presented
            .snapshot()
            .is_some_and(|s| s.meta.phase == sim::MatchPhase::Playing);
        if !quads.is_empty() && matches!(pass.match_start, TessJob::Quads(_)) {
            if playing {
                pass.match_start = TessJob::Hide;
                pass.splash = TessJob::Quads(quads);
            } else {
                pass.splash = TessJob::Hide;
            }
        } else {
            pass.splash = job(quads);
        }
    }
}

fn job(quads: Vec<Draw2dQuad>) -> TessJob {
    if quads.is_empty() {
        TessJob::Hide
    } else {
        TessJob::Quads(quads)
    }
}

/// The map picture and its markers, on a grey scanned background, framed,
/// under the heading strip. `bearing` is the view's, clockwise from north.
fn minimap(
    paint: &mut Painter,
    mut map: Vec<Draw2dQuad>,
    picture: Option<&str>,
    bearing: f32,
) -> Vec<Draw2dQuad> {
    paint.anchor(Side::Start, Side::Start, 1.0);
    paint.rect(MAP, [0.30, 0.32, 0.33, 0.62]);
    paint.picture(MAP, CODOL, "minimap_scanlines", [1.0, 1.0, 1.0, 0.8], false);
    let mut out = paint.take();
    if let Some(picture) = picture
        && let Some(quad) = map.iter_mut().find(|quad| quad.material == picture)
        && let Some(own) = paint.map_picture(quad.material_namespace, picture)
    {
        quad.material = own;
    }
    out.extend(map.into_iter().map(own_marker));

    paint.frame(MAP, 1.5, [0.85, 0.88, 0.90, 0.8]);
    paint.rect(STRIP, [0.03, 0.03, 0.04, 0.85]);
    for (index, name) in ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
        .into_iter()
        .enumerate()
    {
        let offset = heading_offset(index as f32 * 45.0, bearing) / 45.0 * STRIP_STEP;
        let x = STRIP[0] + STRIP[2] * 0.5 + offset;
        paint.clipped_text(
            HudFace::Text,
            13.0,
            [x, STRIP[1] + 19.5],
            Align::Center,
            WHITE,
            name,
            Some(STRIP),
        );
    }
    let middle = STRIP[0] + STRIP[2] * 0.5;
    paint.rect([middle - 1.0, STRIP[1] + 22.0, 2.0, 4.0], BLUE);
    out.extend(paint.take());
    out
}

/// Degrees from `bearing` to `mark`, clockwise, within half a turn.
fn heading_offset(mark: f32, bearing: f32) -> f32 {
    (mark - bearing + 180.0).rem_euclid(360.0) - 180.0
}

/// MW2's map arrows as CoD Online's blue ones.
fn own_marker(mut quad: Draw2dQuad) -> Draw2dQuad {
    let own = match quad.material.as_str() {
        "compassping_player" => "compassping_blue_mp",
        "compassping_friendly_mp" => "compassping_blue_hollow_mp",
        hud_iw4::COMPASS_ENEMY_FIRING_PING_IMAGE => "compassping_enemyfiring",
        _ => return quad,
    };
    quad.material = own.to_owned();
    quad.material_namespace = CODOL;
    if own != "compassping_enemyfiring" {
        quad.color = [1.0, 1.0, 1.0, quad.color[3]];
    }
    quad
}

/// This player's side and the one to beat: (own score, theirs).
fn standings(game: &Match) -> Option<(i32, i32)> {
    let snapshot = game.presented.snapshot()?;
    let own = snapshot.meta.for_client(game.local.0)?;
    if snapshot.meta.kind.is_team() {
        let scores = snapshot.meta.objectives.scores;
        return Some(match own.client_state_team {
            1 => (scores[1], scores[2]),
            _ => (scores[2], scores[1]),
        });
    }
    let best = snapshot
        .meta
        .clients
        .iter()
        .filter(|(id, _)| *id != game.local.0)
        .map(|(_, meta)| meta.score)
        .max()
        .unwrap_or(0);
    Some((own.score, best))
}

fn clock_text(seconds: i32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Bottom left: who leads, the clock, and both scores as bars.
fn score_block(paint: &mut Painter, game: &Match) {
    let (Some(snapshot), Some((own, other))) = (game.presented.snapshot(), standings(game)) else {
        return;
    };
    let meta = &snapshot.meta;
    paint.anchor(Side::Start, Side::End, 1.0);
    paint.fade([8.0, 970.0, 330.0, 118.0], PANEL, false);
    // Thin corner lines and the rule between the two scores.
    paint.rect([8.0, 970.0, 9.0, 2.0], LINE);
    paint.rect([8.0, 970.0, 2.0, 9.0], LINE);
    paint.fade([8.0, 1086.0, 330.0, 2.0], LINE, false);
    paint.fade([18.0, 1033.0, 250.0, 1.5], [1.0, 1.0, 1.0, 0.5], false);

    let (status, color) = match own.cmp(&other) {
        std::cmp::Ordering::Greater => ("Winning", BLUE),
        std::cmp::Ordering::Less => ("Losing", ORANGE),
        std::cmp::Ordering::Equal => ("Tied", WHITE),
    };
    paint.text(
        HudFace::Text,
        17.0,
        [18.0, 962.0],
        Align::Left,
        color,
        status,
    );
    let left = if meta.kind.is_bomb_mode() {
        Some(meta.objectives.round_remaining_ms as i32)
    } else {
        (meta.time_limit_ms > 0)
            .then(|| hud_iw4::match_time_remaining_ms(meta.time_limit_ms, meta.match_elapsed_ms))
    };
    if let Some(left) = left {
        let seconds = left.max(0) / 1000;
        let color = if seconds < 30 { ORANGE } else { WHITE };
        let text = clock_text(seconds);
        paint.text(
            HudFace::Digits,
            24.0,
            [312.0, 964.0],
            Align::Right,
            color,
            &text,
        );
    }

    let (own_text, other_text) = (own.to_string(), other.to_string());
    let bar = 32.0
        + paint
            .width(HudFace::Digits, 36.0, &own_text)
            .max(paint.width(HudFace::Digits, 28.0, &other_text))
        + 14.0;
    let bar = bar.max(97.0);
    // Without a score limit the bars compare the two.
    let full = if meta.score_limit > 0 {
        meta.score_limit
    } else {
        own.max(other)
    }
    .max(1) as f32;
    for (score, text, color, cap, base, tick, row) in [
        (
            own,
            own_text,
            BLUE,
            36.0,
            1026.0,
            [14.0, 1002.0, 4.0, 26.0],
            1003.0,
        ),
        (
            other,
            other_text,
            ORANGE,
            28.0,
            1072.0,
            [14.0, 1046.0, 4.0, 26.0],
            1048.0,
        ),
    ] {
        paint.rect(tick, color);
        paint.text(
            HudFace::Digits,
            cap,
            [32.0, base],
            Align::Left,
            WHITE,
            &text,
        );
        let (w, h) = (155.0, 22.0);
        paint.rect([bar, row, w, h], [0.0, 0.0, 0.0, 0.6]);
        let fill = (score as f32 / full).clamp(0.0, 1.0) * w;
        if fill > 0.0 {
            paint.rect([bar, row, fill, h], [color[0], color[1], color[2], 0.95]);
            let glow = fill.min(26.0);
            paint.fade(
                [bar + fill - glow, row, glow, h],
                [1.0, 1.0, 1.0, 0.45],
                true,
            );
            paint.rect(
                [bar + fill - 2.0, row - 4.0, 3.0, h + 8.0],
                [1.0, 1.0, 1.0, 0.9],
            );
        }
        paint.rect([bar + w - 14.0, row + h + 2.0, 14.0, 2.0], color);
    }
}

/// Top right: score, kills and deaths.
fn score_tag(paint: &mut Painter, game: &Match) {
    let Some(own) = game
        .presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(game.local.0))
    else {
        return;
    };
    paint.anchor(Side::End, Side::Start, 1.0);
    let score = own.score.to_string();
    // A long score widens its tag to the left.
    let grow = (paint.width(HudFace::Digits, 21.0, &score) - 62.0).max(0.0);
    let left = 1705.0 - grow;
    paint.shape(
        [
            [1806.0, 40.0],
            [1995.0, 40.0],
            [1995.0, 68.0],
            [1833.0, 68.0],
        ],
        [0.20, 0.45, 0.65, 0.55],
    );
    paint.rect([1833.0, 67.0, 162.0, 1.5], LINE);
    paint.shape(
        [
            [left, 40.0],
            [1796.0, 40.0],
            [1823.0, 68.0],
            [left + 27.0, 68.0],
        ],
        [0.95, 0.96, 0.97, 0.95],
    );
    let middle = (left + 27.0 + 1796.0) * 0.5;
    let dark = [0.10, 0.12, 0.14, 1.0];
    paint.text(
        HudFace::Digits,
        21.0,
        [middle, 64.5],
        Align::Center,
        dark,
        &score,
    );
    paint.text(
        HudFace::Text,
        13.0,
        [middle, 30.0],
        Align::Center,
        WHITE,
        "SCORE",
    );
    for (x, caption, value) in [(1890.0, "K", own.kills), (1955.0, "D", own.deaths)] {
        paint.text(
            HudFace::Text,
            13.0,
            [x, 30.0],
            Align::Center,
            WHITE,
            caption,
        );
        let value = value.to_string();
        paint.text(
            HudFace::Digits,
            20.0,
            [x, 64.0],
            Align::Center,
            WHITE,
            &value,
        );
    }
}

/// A name's colour in the kill feed: you white, friends blue, enemies orange,
/// unless the player picked their own.
fn feed_color(game: &Match, client: i32, team: i32) -> Rgba {
    let own_team = game
        .presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(game.local.0))
        .map_or(0, |meta| meta.client_state_team);
    let team_mode = matches!(own_team, 1 | 2) && matches!(team, 1 | 2);
    let you = client == game.local.0.0 as i32;
    let slot = match (team_mode, team == own_team) {
        (false, _) => usize::from(!you),
        (true, true) => 2,
        (true, false) => 3,
    };
    if let Some([r, g, b]) = game.settings.killfeed_color(slot) {
        return [r, g, b, 1.0];
    }
    if you {
        WHITE
    } else if team_mode && team == own_team {
        FRIEND
    } else {
        ORANGE
    }
}

fn kill_feed(paint: &mut Painter, game: &Match) {
    const CAP: f32 = 16.0;
    const RIGHT: f32 = 1988.0;
    const PITCH: f32 = 32.0;
    let now = sys_milliseconds() as i32;
    let life = hud_iw4::GAME_MSG_WIN0_MSG_TIME_MS;
    for (row, line) in game.killfeed.lines.iter().enumerate() {
        let age = now.saturating_sub(line.start_ms());
        let alpha =
            (age as f32 / 150.0).clamp(0.0, 1.0) * ((life - age) as f32 / 500.0).clamp(0.0, 1.0);
        paint.anchor(Side::End, Side::Start, alpha);
        let top = 108.0 + row as f32 * PITCH;
        let base = top + 21.0;
        let backdrop = |paint: &mut Painter, width: f32| {
            let left = RIGHT - width;
            paint.fade([left - 34.0, top, 34.0, 28.0], [0.0, 0.0, 0.0, 0.42], true);
            paint.rect([left, top, width + 8.0, 28.0], [0.0, 0.0, 0.0, 0.42]);
        };
        match line {
            KillfeedLine::Notify { text, .. } => {
                let width = paint.width(HudFace::Text, CAP, text);
                backdrop(paint, width);
                paint.text(HudFace::Text, CAP, [RIGHT, base], Align::Right, WHITE, text);
            }
            KillfeedLine::Obituary {
                icon,
                icon_namespace,
                attacker,
                has_attacker,
                victim,
                attacker_team,
                victim_team,
                attacker_num,
                victim_num,
                kill_icon_ratio,
                flip_kill_icon,
                ..
            } => {
                let victim_width = paint.width(HudFace::Text, CAP, victim);
                let (w, h) = hud_iw4::killicon_virtual_size(*kill_icon_ratio);
                // A square icon fills the row; a gun's lies long in it.
                let (icon_w, icon_h) = if w > h * 1.5 {
                    (62.0, 62.0 * h / w)
                } else {
                    (26.0, 26.0 * h / w.max(1.0))
                };
                // A weapon without a picture still shows that it killed.
                let (icon, icon_namespace) = if paint.has(*icon_namespace, icon) {
                    (icon.as_str(), *icon_namespace)
                } else {
                    (hud_iw4::KILLICON_DIED, HUD_CHROME_NAMESPACE)
                };
                let icon_ok = paint.has(icon_namespace, icon);
                let icon_x = RIGHT - victim_width - 8.0 - icon_w;
                let killer = if *has_attacker { attacker.as_str() } else { "" };
                let killer_width = paint.width(HudFace::Text, CAP, killer);
                backdrop(paint, RIGHT - icon_x + 8.0 + killer_width);
                let color = feed_color(game, *victim_num, *victim_team);
                paint.text(
                    HudFace::Text,
                    CAP,
                    [RIGHT, base],
                    Align::Right,
                    color,
                    victim,
                );
                if icon_ok {
                    let rect = [icon_x, top + 14.0 - icon_h * 0.5, icon_w, icon_h];
                    paint.picture(rect, icon_namespace, icon, WHITE, *flip_kill_icon);
                }
                let color = feed_color(game, *attacker_num, *attacker_team);
                let at = [icon_x - 8.0, base];
                paint.text(HudFace::Text, CAP, at, Align::Right, color, killer);
            }
        }
    }
}

/// The picture of a CoD Online gun whose own record only names its class
/// ("smg") for an icon.
pub(crate) fn gun_picture(weapon: &str) -> Option<&'static str> {
    Some(match weapon.split('+').next()? {
        "aa12" => "hud_aa12",
        "as50" => "hud_as50",
        "aug" => "hud_steyr",
        "coltanaconda" => "hud_colt_anaconda",
        "miniuzi" => "hud_mini_uzi",
        _ => return None,
    })
}

/// How the gun in hand fires, for its tag.
fn fire_mode(fire_type: i32) -> &'static str {
    match fire_type {
        0 => "Full Auto",
        1 => "Semi-Auto",
        2 | 3 | 4 => "Burst",
        _ => "Double",
    }
}

/// Bottom right: the gun, its ammo, grenades and perks.
fn weapon_panel(
    paint: &mut Painter,
    game: &Match,
    content: &Content,
    ps: &PlayerState,
    gaps: &mut HudPresentationGaps,
) {
    let Some(weapons) = content.weapons.as_deref() else {
        return;
    };
    let meta = game
        .presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(game.local.0));
    if crate::weaponbar::ammo_hud_hidden(ps) || meta.is_some_and(|m| m.remote_missile.is_some()) {
        return;
    }
    let ammo = weaponbar_ammo(ps, weapons, meta);
    if let Some(kind) = ammo
        .as_ref()
        .and_then(|ammo| crate::weaponbar::low_ammo(ps, ammo))
    {
        low_ammo_prompt(paint, game, kind);
    }

    paint.anchor(Side::End, Side::End, 1.0);
    let selected = crate::weaponbar::cg_selected_weapon_index(ps, game.select.index);
    // Empty hands, as the Sandbox starts with.
    if selected == 0 {
        return;
    }
    let name = crate::weapon_name::localized_weapon_name(
        selected,
        Some(weapons),
        content.strings.as_deref(),
        gaps,
    )
    .unwrap_or_default();
    // The name ends at the fire mode tag; a long one widens the panel.
    let name_width = paint.width(HudFace::Text, 16.0, &name);
    let left = (1778.0 - name_width - 20.0).min(1625.0);
    paint.fade([left - 60.0, 970.0, 60.0, 118.0], PANEL, true);
    paint.rect([left, 970.0, 1935.0 - left, 118.0], PANEL);
    paint.rect([1926.0, 970.0, 9.0, 2.0], LINE);
    paint.rect([1933.0, 970.0, 2.0, 9.0], LINE);
    paint.fade([left - 60.0, 1086.0, 60.0, 2.0], LINE, true);
    paint.rect([left, 1086.0, 1935.0 - left, 2.0], LINE);
    paint.text(
        HudFace::Text,
        16.0,
        [1778.0, 1070.0],
        Align::Right,
        WHITE,
        &name,
    );

    // Many of CoD Online's guns name only a kill icon: the same picture.
    let icon = weapons
        .0
        .hud_icon_image_of(selected)
        .zip(weapons.0.hud_icon_namespace_of(selected))
        .or_else(|| {
            weapons
                .0
                .kill_icon_image_of(selected)
                .or_else(|| gun_picture(weapons.0.name_of(selected)))
                .zip(weapons.0.hud_icon_namespace_of(selected))
        });
    if let Some((icon, ns)) = icon
        && let Some([w, h]) = paint.picture_size(ns, icon)
    {
        let scale = (128.0 / w).min(56.0 / h);
        let (w, h) = (w * scale, h * scale);
        paint.picture(
            [1698.0 - w * 0.5, 1015.0 - h * 0.5, w, h],
            ns,
            icon,
            WHITE,
            false,
        );
    }
    if let Some(facts) = weapons.0.facts_of(selected)
        && ammo.as_ref().is_some_and(|ammo| ammo.clip_size > 0)
    {
        paint.rect(
            [1790.0, 1051.0, 140.0, 24.0],
            [KEY[0], KEY[1], KEY[2], 0.72],
        );
        let mode = fire_mode(facts.fire_type);
        paint.text(
            HudFace::Text,
            12.5,
            [1860.0, 1069.0],
            Align::Center,
            WHITE,
            mode,
        );
    }
    if let Some(ammo) = &ammo
        && ammo.clip_size > 0
    {
        if let Some(stock) = ammo.stock {
            let text = stock.to_string();
            let color = if stock == 0 {
                ORANGE
            } else {
                [0.82, 0.84, 0.86, 1.0]
            };
            paint.text(
                HudFace::Digits,
                29.0,
                [1927.0, 1034.0],
                Align::Right,
                color,
                &text,
            );
        }
        paint.rect([1874.0, 1042.0, 55.0, 2.5], ORANGE);
        let hands = [ammo.clip, ammo.clip_alt.filter(|_| ammo.dual)];
        let rows = hands.iter().flatten().count();
        for (row, clip) in hands.into_iter().flatten().enumerate() {
            let height = if rows > 1 { 18.0 } else { 38.0 };
            let top = 997.0 + row as f32 * 21.0;
            rounds(paint, [1866.0, top], height, clip, ammo.clip_size);
        }
    }

    for (class, slot, key) in [
        (ps.offhand_primary, 0.0, 0usize),
        (ps.offhand_secondary, 59.0, 1),
    ] {
        let rect = [1942.0, 970.0 + slot, 52.0, 55.0];
        let count = offhand_ammo(ps, weapons, class);
        let alpha = if count > 0 { 1.0 } else { 0.35 };
        paint.anchor(Side::End, Side::End, alpha);
        paint.rect(rect, [0.04, 0.05, 0.06, 0.6]);
        paint.frame(rect, 1.5, [1.0, 1.0, 1.0, 0.55]);
        if let Some(weapon) = offhand_weapon_index(ps, weapons, class)
            && let Some(icon) = weapons.0.hud_icon_image_of(weapon)
            && let Some(ns) = weapons.0.hud_icon_namespace_of(weapon)
        {
            paint.picture([1948.0, rect[1] + 7.0, 40.0, 40.0], ns, icon, WHITE, false);
        }
        if count > 1 {
            let text = count.to_string();
            paint.text(
                HudFace::Digits,
                14.0,
                [1948.0, rect[1] + 19.0],
                Align::Left,
                WHITE,
                &text,
            );
        }
        let bound = game
            .input
            .as_ref()
            .and_then(|input| input.grenade_keys[key].as_deref());
        if let Some(bound) = bound {
            // A mouse button's name is cut to fit the slot.
            let bound = bound
                .replace("MOUSE", "M")
                .replace("WHEEL UP", "MWU")
                .replace("WHEEL DOWN", "MWD");
            let cap = if bound.chars().any(|c| !c.is_ascii()) {
                14.0
            } else {
                11.0
            };
            let at = [1990.0, rect[1] + 50.0];
            paint.text(HudFace::Text, cap, at, Align::Right, ORANGE, &bound);
        }
    }

    paint.anchor(Side::End, Side::End, 1.0);
    perks(paint, game, left);
}

/// One tick a round, fullest row at the bottom, ending at `right`. A big
/// magazine's ticks close up to fit.
fn rounds(paint: &mut Painter, [right, top]: [f32; 2], height: f32, clip: i32, size: i32) {
    const WIDTH: f32 = 94.0;
    const TICKS: i32 = 50;
    // More rounds than ticks fit: each stands for a share of the magazine.
    let shown = size.min(TICKS);
    let filled = if size > TICKS {
        (clip * TICKS + size - 1) / size
    } else {
        clip
    };
    let pitch = (WIDTH / shown.max(1) as f32).min(7.0);
    let low = clip * 4 <= size;
    for tick in 0..shown {
        let color = if tick >= filled {
            [1.0, 1.0, 1.0, 0.16]
        } else if low {
            [0.90, 0.16, 0.14, 1.0]
        } else {
            [0.95, 0.96, 0.97, 0.95]
        };
        let x = right - (tick + 1) as f32 * pitch;
        paint.rect([x, top, (pitch * 0.55).max(1.0), height], color);
    }
}

fn perks(paint: &mut Painter, game: &Match, panel: f32) {
    // The class's perks do nothing in Zombies.
    if game.zombies() {
        return;
    }
    let Some(loadout) = game
        .presented
        .snapshot()
        .and_then(|snapshot| snapshot.meta.for_client(game.local.0))
        .and_then(|meta| meta.loadout.as_ref())
    else {
        return;
    };
    let right = panel - 24.0;
    // The first tier is teal, the second red and the third green; a Greed's
    // second perk stands beside them in gold.
    for (id, offset, tint) in [
        (loadout.perks[0], [-66.0, 1054.0], [0.13, 0.66, 0.70, 1.0]),
        (loadout.perks[1], [0.0, 1054.0], [0.85, 0.20, 0.24, 1.0]),
        (loadout.perks[2], [-33.0, 1022.0], [0.42, 0.72, 0.12, 1.0]),
        (loadout.perks[3], [33.0, 1022.0], [0.90, 0.66, 0.16, 1.0]),
    ] {
        let Some(perk) = sim::class_catalog_reference(id).and_then(assets::codol_perk) else {
            continue;
        };
        let icon = perk.image.trim_start_matches("codol:material/");
        let at = [right + offset[0], offset[1]];
        // CoD Online draws most perks on a diamond already; the ones it
        // left as MW2's round badges are cut to one.
        match paint.picture_size(CODOL, icon) {
            Some([w, _]) if w >= 128.0 => {
                paint.picture(
                    [at[0] - 31.0, at[1] - 31.0, 62.0, 62.0],
                    CODOL,
                    icon,
                    WHITE,
                    false,
                );
            }
            _ => {
                paint.diamond(at, 30.0, None, tint);
                if paint.has(CODOL, icon) {
                    paint.diamond(at, 28.0, Some((CODOL, icon)), WHITE);
                }
            }
        }
    }
}

/// CoD Online's picture for a rank.
fn rank_icon(content: &Content, rank: i32) -> Option<String> {
    let table = content
        .catalog
        .as_ref()?
        .string_table("mp/rankIconTable.csv")?;
    let icon = assets::menu_theme_art::codol_rank_icon(table.lookup_col(&rank.to_string(), 1))?;
    Some(icon.trim_start_matches("theme_ui/codol/").to_owned())
}

/// Bottom middle: the calling card, emblem, rank and name of whoever the
/// player just killed, or was killed by.
fn kill_card(paint: &mut Painter, game: &Match, content: &Content, killcam: bool) {
    const SHOWN_MS: i32 = 3200;
    /// The emblem's square, the card beside it and the name under both.
    const EMBLEM: [f32; 4] = [800.0, 958.0, 76.0, 76.0];
    const CARD: [f32; 4] = [880.0, 958.0, 320.0, 76.0];
    const NAME: [f32; 4] = [800.0, 1038.0, 400.0, 32.0];
    let Some(card) = game.cards.kill_card() else {
        return;
    };
    // The killer's stays up for the killcam.
    let held = card.killed_by && killcam;
    if (killcam && !card.killed_by) || (!held && card.age_ms > SHOWN_MS) {
        return;
    }
    let arrived = (card.age_ms as f32 / 160.0).clamp(0.0, 1.0);
    let leaving = if held {
        1.0
    } else {
        ((SHOWN_MS - card.age_ms) as f32 / 300.0).clamp(0.0, 1.0)
    };
    paint.anchor(Side::Middle, Side::End, arrived * leaving);
    // It comes up from below as it fades in.
    let down = (1.0 - arrived) * 24.0;
    let at = |[x, y, w, h]: [f32; 4]| [x, y + down, w, h];

    let own = card.player.name_str();
    let suicide = card.killed_by
        && game
            .presented
            .snapshot()
            .and_then(|snapshot| snapshot.meta.for_client(game.local.0))
            .is_some_and(|meta| {
                let end = meta
                    .name
                    .iter()
                    .position(|b| *b == 0)
                    .unwrap_or(meta.name.len());
                &meta.name[..end] == own.as_bytes()
            });
    // The final killcam shows the last kill's killer, whoever died of it.
    let over = game
        .presented
        .snapshot()
        .is_some_and(|snapshot| snapshot.meta.phase != sim::MatchPhase::Playing);
    let (caption, color) = match (card.killed_by, suicide) {
        (true, _) if over && killcam => ("Final Kill", BLUE),
        (true, true) => ("You Killed Yourself", ORANGE),
        (true, false) => ("Killed By", ORANGE),
        (false, _) => ("You Killed", BLUE),
    };
    let width = paint.width(HudFace::Text, 15.0, caption) + 44.0;
    let (left, top) = (EMBLEM[0], 926.0 + down);
    paint.shape(
        [
            [left, top],
            [left + width, top],
            [left + width - 18.0, top + 28.0],
            [left, top + 28.0],
        ],
        [color[0], color[1], color[2], 0.80],
    );
    paint.fade([left + width, top + 26.0, 380.0 - width, 2.0], LINE, false);
    paint.text(
        HudFace::Text,
        15.0,
        [left + 13.0, top + 20.5],
        Align::Left,
        WHITE,
        caption,
    );

    let [banner, emblem] = crate::playercard::codol_pictures(card.player);
    paint.rect(at([796.0, 954.0, 408.0, 120.0]), [0.04, 0.05, 0.06, 0.72]);
    if paint.has(CODOL, &banner) {
        paint.picture(at(CARD), CODOL, &banner, WHITE, false);
    }
    paint.rect(at(EMBLEM), [0.0, 0.0, 0.0, 0.55]);
    if paint.has(CODOL, &emblem) {
        paint.picture(at(EMBLEM), CODOL, &emblem, WHITE, false);
    }
    paint.frame(at(EMBLEM), 1.5, [1.0, 1.0, 1.0, 0.35]);
    paint.frame(at(CARD), 1.5, [1.0, 1.0, 1.0, 0.35]);

    paint.rect(at([NAME[0], NAME[1], 4.0, NAME[3]]), color);
    let rank = rank_icon(content, card.player.rank).filter(|icon| paint.has(CODOL, icon));
    let mut x = NAME[0] + 14.0;
    if let Some(icon) = rank {
        paint.picture(
            at([x, NAME[1] + 2.0, 28.0, 28.0]),
            CODOL,
            &icon,
            WHITE,
            false,
        );
        x += 36.0;
    }
    paint.text(
        HudFace::Text,
        17.0,
        [x, NAME[1] + 23.0 + down],
        Align::Left,
        WHITE,
        own,
    );
}

fn low_ammo_prompt(paint: &mut Painter, game: &Match, kind: hud_iw4::LowAmmoWarningKind) {
    use hud_iw4::LowAmmoWarningKind as Kind;
    paint.anchor(Side::Middle, Side::End, 1.0);
    let key = game
        .input
        .as_ref()
        .and_then(|input| input.reload_key.as_deref());
    let (text, color) = match (kind, key) {
        (Kind::Reload, Some(key)) => (
            assets::codol_text::tr("Press ^3&&1^7 to reload").replace("&&1", key),
            WHITE,
        ),
        (Kind::Reload, None) => ("Reload".to_owned(), WHITE),
        (Kind::LowAmmo, _) => ("Low ammo".to_owned(), WHITE),
        (Kind::NoAmmo, _) => ("No ammo".to_owned(), ORANGE),
    };
    paint.text(
        HudFace::Text,
        18.0,
        [1000.0, 908.0],
        Align::Center,
        color,
        &text,
    );
}

/// The sheet of a killstreak's animated action slot icon in CoD Online's
/// files, and the frame that shows it best standing still.
fn streak_sheet(streak: Killstreak) -> Option<(&'static str, u32)> {
    Some(match streak {
        Killstreak::Uav => ("dpad_ks_uav", 3),
        Killstreak::CounterUav => ("dpad_counter_uav", 4),
        Killstreak::Airdrop => ("dpad_care_package", 6),
        Killstreak::PredatorMissile => ("dpad_hellfire_missile", 2),
        Killstreak::Sentry => ("dpad_sentry_gun", 8),
        Killstreak::PrecisionAirstrike => ("dpad_precision_airstrike", 0),
        Killstreak::Harrier => ("dpad_harrier", 0),
        Killstreak::AttackHelicopter => ("dpad_helicoptor_support", 1),
        Killstreak::HelicopterFlares => ("dpad_pavelow", 1),
        Killstreak::EmergencyAirdrop => ("dpad_emergency_airdrop", 5),
        Killstreak::StealthBomber => ("dpad_stealth_bomber", 0),
        Killstreak::ChopperGunner => ("dpad_cobra_gunner", 1),
        Killstreak::Ac130 => ("dpad_ks_ac130", 2),
        Killstreak::Emp => ("dpad_emp", 3),
        Killstreak::MortarTeam | Killstreak::AdvancedMortarTeam => ("dpad_mortar_shell", 0),
        Killstreak::OrbitalVsat => ("dpad_spy_sat", 0),
        Killstreak::RcXd => ("dpad_rcbomb", 0),
        Killstreak::SamTurret => ("dpad_sam_turret", 0),
        Killstreak::AttackDogs => ("dpad_dogs", 0),
        _ => return None,
    })
}

fn streak_icon(paint: &mut Painter, rect: [f32; 4], streak: Killstreak, alpha: f32) {
    let color = [1.0, 1.0, 1.0, alpha];
    match streak_sheet(streak).and_then(|(sheet, frame)| paint.white_frame(CODOL, sheet, frame)) {
        Some(icon) => paint.picture(rect, HUD_CHROME_NAMESPACE, &icon, color, false),
        None => paint.picture(rect, HUD_CHROME_NAMESPACE, streak.icon(), color, false),
    }
}

/// The class's killstreaks, easiest first: its picks, or the default when it
/// picked none.
fn class_streaks(meta: &sim::ClientSnapshotMeta) -> Vec<Killstreak> {
    let picked = meta
        .loadout
        .as_ref()
        .map_or([killstreaks::NO_STREAK_TAG; 3], |l| l.streaks);
    let mut streaks: Vec<_> = picked
        .into_iter()
        .filter_map(Killstreak::from_wire_tag)
        .filter(|streak| streak.ready() && !streak.needs_nx1())
        .collect();
    if streaks.is_empty() {
        streaks = killstreaks::default_loadout(sim::streak_set()).to_vec();
    }
    streaks.sort_by_key(|streak| streak.kills(sim::streak_set()));
    streaks
}

/// Right edge: a slot for each killstreak from the bottom up, the kills
/// towards it beside it, and the key on the one ready to use.
fn streaks(paint: &mut Painter, game: &Match) {
    let Some(snapshot) = game.presented.snapshot() else {
        return;
    };
    if snapshot.meta.kind == gamemode_iw4::GameModeKind::Sandbox {
        return;
    }
    let Some(meta) = snapshot.meta.for_client(game.local.0) else {
        return;
    };
    let hardline = meta
        .loadout
        .as_ref()
        .is_some_and(|loadout| sim::class_catalog_has(loadout.perks, sim::CLASS_CATALOG_HARDLINE));
    let modifier = killstreaks::streak_modifier(hardline);
    let own = class_streaks(meta);
    let ready = meta.owned_streaks.first().copied();
    // One picked up from a care package has no slot of its own.
    let extra = ready.filter(|streak| !own.contains(streak));
    let mut before = 0;
    for (index, streak) in own.iter().copied().chain(extra).enumerate() {
        let top = 818.0 - index as f32 * 87.0;
        let rect = [1890.0, top, 81.0, 82.0];
        let owned = meta.owned_streaks.contains(&streak);
        paint.anchor(Side::End, Side::End, 1.0);
        paint.rect(rect, [0.03, 0.04, 0.05, if owned { 0.75 } else { 0.35 }]);
        paint.frame(rect, 1.5, [1.0, 1.0, 1.0, if owned { 0.45 } else { 0.12 }]);
        streak_icon(
            paint,
            [1902.0, top + 12.0, 58.0, 58.0],
            streak,
            if owned { 1.0 } else { 0.35 },
        );
        if ready == Some(streak) {
            corner_marks(paint, rect);
            let key = game
                .input
                .as_ref()
                .and_then(|input| input.action_slot_keys[3].as_deref());
            if let Some(key) = key {
                let at = [1965.0, top + 74.0];
                paint.text(HudFace::Text, 14.0, at, Align::Right, ORANGE, key);
            }
        }
        if index >= own.len() {
            continue;
        }
        let needed = (streak.kills(sim::streak_set()) + modifier).max(1);
        let steps = needed - before;
        for step in 0..steps {
            let height = 82.0 / steps as f32;
            let y = top + 82.0 - (step + 1) as f32 * height;
            let color = if meta.kill_streak > before + step {
                [0.95, 0.96, 0.97, 0.95]
            } else {
                [0.0, 0.0, 0.0, 0.45]
            };
            paint.rect([1977.0, y + 1.5, 12.0, height - 3.0], color);
        }
        before = needed;
    }
}

/// White brackets on the corners of a slot in use.
fn corner_marks(paint: &mut Painter, [x, y, w, h]: [f32; 4]) {
    const LONG: f32 = 13.0;
    const LINE: f32 = 3.0;
    for (cx, dx) in [(x - 2.0, 0.0), (x + w + 2.0, 1.0)] {
        for (cy, dy) in [(y - 2.0, 0.0), (y + h + 2.0, 1.0)] {
            paint.rect([cx - LONG * dx, cy - LINE * dy, LONG, LINE], WHITE);
            paint.rect([cx - LINE * dx, cy - LONG * dy, LINE, LONG], WHITE);
        }
    }
}

/// Upper middle: a killstreak, medal or challenge being announced.
fn splash(paint: &mut Painter, game: &Match, content: &Content) {
    let Some(slot) = game.splashes.slots.iter().find(|slot| slot.live()) else {
        return;
    };
    let Some(table) = content
        .catalog
        .as_ref()
        .and_then(|catalog| catalog.string_table(hud_iw4::SPLASH_TABLE_NAME))
    else {
        return;
    };
    let strings = content.strings.as_ref().map(|strings| &strings.0);
    let line = |column: i32| {
        let cell = table.cell(slot.row, column);
        let key = cell.strip_prefix('@').unwrap_or(cell);
        let text = strings.and_then(|strings| strings.text(key)).unwrap_or(key);
        let text = hud_iw4::replace_directive(text, |command| {
            let key = crate::splash::bind_directive_text(game.input.as_deref(), command);
            format!("^3{}^7", key.as_deref().unwrap_or("?"))
        });
        hud_iw4::splash_replace_optional(&text, slot.optional_number)
    };
    let title = line(hud_iw4::SPLASH_COL_TEXT);
    let description = line(hud_iw4::SPLASH_COL_DESCRIPTION);
    let material = table
        .cell(slot.row, hud_iw4::SPLASH_COL_MATERIAL)
        .to_owned();

    let age = sys_milliseconds() as i32 - slot.start_ms;
    let left = slot.duration_ms - age;
    let shown = (age as f32 / 160.0).clamp(0.0, 1.0);
    let alpha = shown * (left as f32 / 300.0).clamp(0.0, 1.0);
    paint.anchor(Side::Middle, Side::Start, alpha);
    // The streak of light opens from the middle.
    let reach = 105.0 * shown;
    let streak = [ORANGE[0], ORANGE[1], ORANGE[2], 0.85];
    paint.fade([1000.0 - reach, 174.0, reach, 6.0], streak, true);
    paint.fade([1000.0, 174.0, reach, 6.0], streak, false);
    let rect = [962.0, 134.0, 76.0, 76.0];
    let key = table.cell(slot.row, 0);
    let announced = |streak: &Killstreak| {
        key == streak.name() || key == streak.pickup_splash() || material == streak.icon()
    };
    match Killstreak::ALL.into_iter().find(announced) {
        Some(streak) => streak_icon(paint, rect, streak, 1.0),
        None if paint.has(HUD_CHROME_NAMESPACE, &material) => {
            paint.picture(rect, HUD_CHROME_NAMESPACE, &material, WHITE, false);
        }
        None => {}
    }
    paint.text(
        HudFace::Title,
        27.0,
        [1000.0, 288.0],
        Align::Center,
        BLUE,
        &title,
    );
    // A challenge's text can run long: it closes up rather than wrap.
    let width = paint.width(HudFace::Text, 21.0, &description);
    let cap = (21.0 * 900.0 / width.max(900.0)).max(12.0);
    paint.text(
        HudFace::Text,
        cap,
        [1000.0, 332.0],
        Align::Center,
        WHITE,
        &description,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_strip_wraps_at_north() {
        assert_eq!(heading_offset(0.0, 350.0), 10.0);
        assert_eq!(heading_offset(315.0, 0.0), -45.0);
        // The view turns freely past a full circle.
        assert_eq!(heading_offset(90.0, 90.0 - 720.0), 0.0);
    }

    #[test]
    fn clock_pads_its_seconds() {
        assert_eq!(clock_text(260), "4:20");
        assert_eq!(clock_text(9), "0:09");
    }
}

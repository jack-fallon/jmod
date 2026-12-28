//! jmod's HUD in a Zombies match: the round, the points, the perks owned and
//! what a power-up does now, in place of the team score, the kill feed and
//! the kill card. Pictures come from the map's own game; without them the
//! same is said in text.

use std::collections::HashMap;

use assets::{AssetNamespace, MenuCatalog};
use bevy::prelude::*;
use net::{LocalPresentClient, PresentedSnapshot};
use sim::zombies_map::ZombiePerk;
use sim::{ZombieHint, ZombiesPhase};

use crate::draw2d::{Draw2dCmd, Draw2dList, Draw2dOp, Draw2dProvenance, tessellate_fonts};
use crate::gpu_list::{HudTessPass, TessJob};
use crate::images::{HUD_CHROME_NAMESPACE, HudImages};
use crate::surface::Hud2dSurface;

const RED: [f32; 4] = [0.62, 0.04, 0.02, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const GOLD: [f32; 4] = [1.0, 0.85, 0.35, 1.0];
const FONT: &str = "fonts/hudbigfont";

/// Which edge a part keeps to: `apply_rect`'s numbers.
const NEAR: i32 = 1;
const MIDDLE: i32 = 2;
const FAR: i32 = 3;

struct Drawing<'a> {
    surface: &'a Hud2dSurface,
    font: &'a assets::FontDef,
    pictures: &'a mut HudImages,
    images: &'a mut Assets<Image>,
    game: AssetNamespace,
    cmds: Vec<Draw2dCmd>,
}

impl Drawing<'_> {
    fn has(&mut self, name: &str) -> bool {
        self.pictures.get(self.game, name, self.images).is_some()
    }

    fn push(
        &mut self,
        rect: [f32; 4],
        align: [i32; 2],
        color: [f32; 4],
        namespace: AssetNamespace,
        material: &str,
        op: Draw2dOp,
    ) {
        let at = self
            .surface
            .apply_rect(rect[0], rect[1], rect[2], rect[3], align[0], align[1]);
        self.cmds.push(Draw2dCmd {
            x: at.x,
            y: at.y,
            w: at.w,
            h: at.h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color,
            material: material.to_owned(),
            material_namespace: namespace,
            op,
            provenance: Draw2dProvenance::CgDraw { site: "rounds" },
            layer: 1,
        });
    }

    fn picture(&mut self, name: &str, rect: [f32; 4], align: [i32; 2], color: [f32; 4]) {
        let game = self.game;
        self.push(rect, align, color, game, name, Draw2dOp::StretchPic);
    }

    /// `at` is where the text's baseline starts, or ends when `share` is 1.
    fn text(
        &mut self,
        text: &str,
        at: [f32; 2],
        align: [i32; 2],
        size: f32,
        share: f32,
        color: [f32; 4],
    ) {
        let scale = hud_iw4::r_normalized_text_scale(self.font.pixel_height, size);
        let left = at[0] - share * crate::chrome::ui_text_width(self.font, text, size);
        let material = assets::AssetRef::bare_name(&self.font.material).to_owned();
        let op = Draw2dOp::TextRun {
            font: FONT.to_owned(),
            scale,
            text: text.to_owned(),
            loc_key: String::new(),
            style: crate::draw2d::TEXT_STYLE_HUDELEM,
            fx: None,
            glow: None,
        };
        self.push(
            [left, at[1], scale, scale],
            align,
            color,
            HUD_CHROME_NAMESPACE,
            &material,
            op,
        );
    }
}

fn perk_picture(perk: ZombiePerk) -> &'static str {
    match perk {
        ZombiePerk::Juggernog => "specialty_juggernaut_zombies",
        ZombiePerk::SpeedCola => "specialty_fastreload_zombies",
        ZombiePerk::QuickRevive => "specialty_quickrevive_zombies",
        ZombiePerk::DoubleTap => "specialty_doubletap_zombies",
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    surface: Res<Hud2dSurface>,
    catalog: Option<Res<MenuCatalog>>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    input: Res<frame::HudInputView>,
    mut pictures: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut pass: ResMut<HudTessPass>,
) {
    if crate::codol_hud::active() || !surface.is_ready() {
        return;
    }
    let Some(snapshot) = presented.snapshot() else {
        return;
    };
    let Some(view) = &snapshot.meta.zombies else {
        return;
    };
    // Teams, their objective and who killed whom say nothing here.
    pass.scorebar = TessJob::Hide;
    pass.killfeed = TessJob::Hide;
    pass.match_start = TessJob::Hide;
    pass.playercard = TessJob::Hide;
    let Some(font) = catalog
        .as_ref()
        .and_then(|c| c.font(FONT))
        .filter(|_| !input.menu_open)
    else {
        return;
    };
    let game = pictures.map_namespace();
    let mut draw = Drawing {
        surface: &surface,
        font,
        pictures: &mut pictures,
        images: &mut images,
        game,
        cmds: Vec::new(),
    };
    let now = (snapshot.tick.0 as i32).saturating_mul(50);
    let own = view.players.iter().find(|p| p.id == local.0);

    // Bottom left: the round.
    let low = [NEAR, FAR];
    if view.round > 0 {
        // It fades between red and white until the next one starts.
        let pulse = if view.phase == ZombiesPhase::Break {
            (now as f32 * 0.004).sin() * 0.5 + 0.5
        } else {
            0.0
        };
        let color: [f32; 4] = std::array::from_fn(|i| RED[i] + (WHITE[i] - RED[i]) * pulse);
        round_mark(&mut draw, view.round, color, low);
    }
    if let Some(own) = own {
        let mut x = 6.0;
        for perk in ZombiePerk::ALL
            .into_iter()
            .filter(|perk| own.perks & perk.bit() != 0)
        {
            let name = perk_picture(perk);
            if draw.has(name) {
                draw.picture(name, [x, -106.0, 24.0, 24.0], low, WHITE);
                x += 28.0;
            } else {
                draw.text(perk.title(), [x, -90.0], low, 0.3, 0.0, WHITE);
                x += 70.0;
            }
        }
    }

    // Bottom right, over the ammo: everyone's points, one's own lowest.
    let side = [FAR, FAR];
    let mut y = -78.0;
    let others = view.players.iter().filter(|p| p.id != local.0).take(3);
    for (player, mine) in own
        .into_iter()
        .map(|p| (p, true))
        .chain(others.map(|p| (p, false)))
    {
        let color = if player.down {
            RED
        } else if mine {
            GOLD
        } else {
            WHITE
        };
        let size = if mine { 0.5 } else { 0.36 };
        draw.text(
            &player.points.to_string(),
            [-14.0, y],
            side,
            size,
            1.0,
            color,
        );
        y -= if mine { 20.0 } else { 15.0 };
    }

    // Bottom middle: power-ups at work, blinking at the end.
    let running = [
        (
            "specialty_instakill_zombies",
            "INSTA-KILL",
            view.insta_kill_until_ms - now,
        ),
        (
            "specialty_2x_zombies",
            "DOUBLE POINTS",
            view.double_points_until_ms - now,
        ),
    ];
    let running: Vec<_> = running.into_iter().filter(|(.., left)| *left > 0).collect();
    let mut x = -18.0 * (running.len() as f32 - 1.0);
    for (name, title, left) in running {
        let shown = left > 10_000 || (left / if left > 5_000 { 400 } else { 150 }) % 2 == 0;
        if shown && draw.has(name) {
            draw.picture(name, [x - 16.0, -44.0, 32.0, 32.0], [MIDDLE, FAR], WHITE);
        } else if shown {
            draw.text(title, [x, -20.0], [MIDDLE, FAR], 0.3, 0.5, GOLD);
        }
        x += 36.0;
    }

    let center = [MIDDLE, MIDDLE];
    if view.phase == ZombiesPhase::Over {
        draw.text("GAME OVER", [0.0, -40.0], center, 1.0, 0.5, WHITE);
        let rounds = if view.round == 1 { "round" } else { "rounds" };
        draw.text(
            &format!("You survived {} {rounds}", view.round),
            [0.0, -10.0],
            center,
            0.5,
            0.5,
            WHITE,
        );
    } else if let Some(own) = own {
        let helping = match own.hint {
            Some(ZombieHint::Revive { player }) => view.players.iter().find(|p| p.id == player),
            _ => None,
        };
        let share = if own.down {
            own.reviving
        } else {
            helping.map_or(0, |p| p.reviving)
        };
        if own.down {
            draw.text(
                if share > 0 {
                    "Reviving"
                } else {
                    "You are down"
                },
                [0.0, 86.0],
                center,
                0.45,
                0.5,
                WHITE,
            );
        }
        if share > 0 {
            let full = 120.0;
            for (width, color) in [
                (full, [0.0, 0.0, 0.0, 0.6]),
                (full * f32::from(share) / 100.0, WHITE),
            ] {
                draw.push(
                    [-full * 0.5, 94.0, width, 6.0],
                    center,
                    color,
                    HUD_CHROME_NAMESPACE,
                    "white",
                    Draw2dOp::StretchPic,
                );
            }
        }
    }

    let cmds = draw.cmds;
    let fonts = HashMap::from([(FONT.to_owned(), font)]);
    let (quads, _) = tessellate_fonts(&Draw2dList { cmds }, &fonts);
    if !quads.is_empty() {
        pass.scorebar = TessJob::Quads(quads);
    }
}

/// Strokes up to ten, as the map's game has them, then a number.
fn round_mark(draw: &mut Drawing<'_>, round: u16, color: [f32; 4], low: [i32; 2]) {
    if round <= 10 && draw.has("chalkmarks_1") {
        let mut left = round;
        let mut x = 6.0;
        while left > 0 {
            let strokes = left.min(5);
            draw.picture(
                &format!("chalkmarks_{strokes}"),
                [x, -74.0, 64.0, 64.0],
                low,
                color,
            );
            left -= strokes;
            x += 64.0;
        }
        return;
    }
    draw.text(&round.to_string(), [10.0, -14.0], low, 1.4, 0.0, color);
}

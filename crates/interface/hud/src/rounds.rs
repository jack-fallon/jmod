//! jmod's HUD in a Zombies match: the round, the points, the perks owned and
//! what a power-up does now, in place of the team score, the kill feed and
//! the kill card. Pictures come from the map's own game; without them the
//! same is said in text.

use std::collections::HashMap;

use assets::{AssetNamespace, MenuCatalog, PreparedLocalizedStrings, PreparedWeapons};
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
const VISOR: &str = "zom_hazmatmask_001";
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

    /// All over the screen, under everything drawn after.
    fn everywhere(&mut self, name: &str) {
        let game = self.game;
        self.push([0.0; 4], [NEAR; 2], WHITE, game, name, Draw2dOp::StretchPic);
        let (w, h) = (self.surface.width(), self.surface.height());
        if let Some(cmd) = self.cmds.last_mut() {
            (cmd.x, cmd.y, cmd.w, cmd.h) = (0.0, 0.0, w, h);
        }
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
        ZombiePerk::PhdFlopper => "specialty_divetonuke_zombies",
        ZombiePerk::StaminUp => "specialty_marathon_zombies",
        ZombiePerk::Deadshot => "specialty_ads_zombies",
        ZombiePerk::MuleKick => "specialty_extraprimaryweapon_zombies",
    }
}

/// What the four write their points in, in BO1.
const SCORE_COLORS: [[f32; 4]; 4] = [
    [1.0, 1.0, 1.0, 1.0],
    [0.49, 0.81, 0.93, 1.0],
    [0.96, 0.79, 0.31, 1.0],
    [0.51, 0.93, 0.53, 1.0],
];

/// Points just earned or spent, flying off the score.
struct Flying {
    amount: i32,
    since: f32,
    to: [f32; 2],
}

#[derive(Default)]
pub(crate) struct Score {
    last: Option<i32>,
    flying: Vec<Flying>,
    turn: u32,
    weapon: u32,
    named_at: f32,
}

const FLIES_S: f32 = 0.5;

/// BO1's corner: the ammo on its splash of blood, and what is thrown.
fn ammo_corner(
    draw: &mut Drawing<'_>,
    ps: &playerstate_iw4::PlayerState,
    weapons: &PreparedWeapons,
    meta: Option<&sim::ClientSnapshotMeta>,
    name: Option<&str>,
) {
    let side = [FAR, FAR];
    draw.picture("hud_dpad_blood", [-176.0, -88.0, 176.0, 88.0], side, [0.32, 0.0, 0.0, 0.85]);
    if let Some(name) = name {
        draw.text(name, [-22.0, -62.0], side, 0.3, 1.0, WHITE);
    }
    if crate::weaponbar::ammo_hud_hidden(ps) {
        return;
    }
    // Nothing to count on a bottle.
    let held = weapons.0.script_name_of(ps.weapon);
    let mine = sim::is_mine(&held);
    if ["perk_bottle", "knuckle_crack", "gunstolen"].iter().any(|word| held.contains(word)) {
        return;
    }
    if let Some(ammo) = crate::ammo::weaponbar_ammo(ps, weapons, meta)
        && let (Some(clip), Some(stock)) = (ammo.clip, ammo.stock)
        && ammo.clip_size > 0
        // Its pictures count those left.
        && !mine
    {
        let low = clip * 4 <= ammo.clip_size;
        let clips = match ammo.clip_alt {
            Some(other) => format!("{other} | {clip}"),
            None => clip.to_string(),
        };
        draw.text(&clips, [-62.0, -26.0], side, 0.62, 1.0, if low { [0.95, 0.2, 0.12, 1.0] } else { WHITE });
        draw.text(&stock.to_string(), [-56.0, -26.0], side, 0.36, 0.0, [0.85, 0.85, 0.85, 1.0]);
    }
    // Each grenade in hand, side by side, then the claymores.
    let mut x = -34.0;
    let mines = ps.weapons.iter().find_map(|&w| {
        (w > 0 && sim::is_mine(&weapons.0.script_name_of(w as u32))).then_some(w as u32)
    });
    let thrown = [1, 2]
        .into_iter()
        .filter_map(|class| {
            let index = crate::ammo::offhand_weapon_index(ps, weapons, class)?;
            Some((index, crate::ammo::offhand_ammo(ps, weapons, class)))
        })
        .chain(mines.map(|index| {
            let key = weapons.0.facts_of(index).map_or(index as i32, |f| weapon_iw4::bg_clip_table_key(f.clip_index, index));
            (index, weapon_iw4::bg_get_clip_for_hand(&ps.ammoclip, key, 0))
        }))
        .collect::<Vec<_>>();
    for (index, count) in thrown {
        let own = weapons.0.hud_icon_image_of(index).zip(weapons.0.hud_icon_namespace_of(index));
        let claymore = (Some(index) == mines && weapons.0.script_name_of(index).starts_with("claymore")).then_some(("hud_claymore", assets::AssetNamespace::T5));
        let Some((icon, game)) = claymore.or(own) else {
            continue;
        };
        for _ in 0..count.clamp(0, 4) {
            draw.push([x, -22.0, 14.0, 14.0], side, WHITE, game, icon, Draw2dOp::StretchPic);
            x -= 11.0;
        }
        x -= 6.0;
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
    (weapons, strings, time, mut gaps, settings): (
        Option<Res<PreparedWeapons>>,
        Option<Res<PreparedLocalizedStrings>>,
        Res<Time>,
        ResMut<crate::gaps::HudPresentationGaps>,
        Res<frame::GameSettings>,
    ),
    mut score: Local<Score>,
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
    let black_ops = view.black_ops && !settings.zombies_jmod_hud && draw.has("hud_dpad_blood") && draw.has("scorebar_zom_1");
    // The space suit, bright while there is no air, and what it is doing: it
    // goes on and comes off by itself.
    let suit = own.map_or(sim::Suit::None, |p| p.suit);
    // Seen from inside its helmet.
    if suit == sim::Suit::On && draw.has(VISOR) {
        draw.everywhere(VISOR);
    }
    let (say, bright): (&str, f32) = match suit {
        sim::Suit::None => ("", 0.0),
        sim::Suit::Off => ("SUIT READY - GOES ON BY ITSELF", 0.45),
        sim::Suit::On => ("SUIT ON", 1.0),
        sim::Suit::Needed => ("NO AIR - GET A SPACE SUIT", 1.0),
    };
    let (say, bright) = match own.is_some_and(|p| p.hacker) {
        true if suit == sim::Suit::Needed => ("NO AIR - THE HACKING DEVICE IS NO SUIT", 1.0),
        true => ("HACKING DEVICE - CROUCH TO HACK DOORS AND WALL GUNS", 0.8),
        false => (say, bright),
    };
    if !say.is_empty() {
        // Above the points, whose bars Black Ops stacks higher.
        let y = -136.0 - 22.0 * (view.players.len().min(4) as f32 - 1.0);
        let lit = [1.0, 1.0, 1.0, bright];
        let color = if suit == sim::Suit::Needed && (now / 400) % 2 == 0 { RED } else { [1.0, 1.0, 1.0, bright.max(0.8)] };
        if draw.has("icon_helmet") {
            draw.picture("icon_helmet", [-32.0, y, 22.0, 22.0], side, lit);
        }
        draw.text(say, [-36.0, y + 15.0], side, 0.26, 1.0, color);
    }
    // What a quest has them carry.
    let carried = own.and_then(|p| sim::CARRIED_PICTURES.get(usize::from(p.carries).checked_sub(1)?));
    if let Some(name) = carried.filter(|name| draw.has(name)) {
        draw.picture(name, [-257.0, -32.0, 32.0, 32.0], side, WHITE);
    }
    if black_ops {
        pass.weaponbar = TessJob::Hide;
        let clock = time.elapsed_secs();
        if let Some((ps, weapons)) = presented.player(local.0).zip(weapons.as_deref()) {
            if ps.weapon != score.weapon {
                score.weapon = ps.weapon;
                score.named_at = clock;
            }
            let name = crate::weapon_name::localized_weapon_name(ps.weapon, Some(weapons), strings.as_deref(), &mut gaps)
                .filter(|_| clock - score.named_at < 3.0);
            let meta = snapshot.meta.for_client(local.0);
            ammo_corner(&mut draw, ps, weapons, meta, name.as_deref());
        }
        let points = own.map(|p| p.points);
        if let (Some(before), Some(now)) = (score.last, points)
            && before != now
        {
            score.turn = score.turn.wrapping_add(1);
            let turn = score.turn;
            score.flying.push(Flying {
                amount: now - before,
                since: clock,
                to: [-20.0 - (turn * 17 % 40) as f32, 15.0 - (turn * 11 % 30) as f32],
            });
        }
        score.last = points;
        score.flying.retain(|f| clock - f.since < FLIES_S);
        let others = view.players.iter().filter(|p| p.id != local.0).take(3);
        let mut y = -104.0;
        for (player, mine) in own.into_iter().map(|p| (p, true)).chain(others.map(|p| (p, false))) {
            let seat = view.players.iter().position(|p| p.id == player.id).unwrap_or(0) % 4;
            let (wide, tall, size) = if mine { (112.0, 28.0, 0.44) } else { (84.0, 21.0, 0.34) };
            // Black Ops 2 has one for all.
            let bar = format!("scorebar_zom_{}", seat + 1);
            let bar = if draw.has(&bar) { bar.as_str() } else { "scorebar_zom_1" };
            draw.picture(bar, [-wide, y, wide, tall], side, [0.42, 0.0, 0.0, 1.0]);
            let color = if player.down { RED } else { SCORE_COLORS[seat] };
            draw.text(&player.points.to_string(), [-16.0, y + tall * 0.5 + size * 14.0], side, size, 1.0, color);
            if mine {
                for f in &score.flying {
                    let t = (clock - f.since) / FLIES_S;
                    let fade = (2.0 - 2.0 * t).min(1.0);
                    let (text, [r, g, b]) = if f.amount > 0 {
                        (format!("+{}", f.amount), [0.9, 0.9, 0.0])
                    } else {
                        (f.amount.to_string(), [0.6, 0.0, 0.0])
                    };
                    let at = [-78.0 + f.to[0] * t, y + tall * 0.5 + 5.0 + f.to[1] * t];
                    draw.text(&text, at, side, 0.32, 1.0, [r, g, b, fade]);
                }
            }
            y -= tall + 1.0;
        }
    }
    // Clear of the compass around the d-pad, letters and all.
    let mut y = -98.0;
    let others = view.players.iter().filter(|p| p.id != local.0).take(3);
    for (player, mine) in own
        .filter(|_| !black_ops)
        .into_iter()
        .map(|p| (p, true))
        .chain(others.filter(|_| !black_ops).map(|p| (p, false)))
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
        (
            "specialty_firesale_zombies",
            "FIRE SALE",
            view.fire_sale_until_ms - now,
        ),
        (
            "zom_icon_bonfire",
            "BONFIRE SALE",
            view.bonfire_until_ms - now,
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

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
use crate::zombies_corner::{Look, corner};

const RED: [f32; 4] = [0.62, 0.04, 0.02, 1.0];
pub(crate) const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const GOLD: [f32; 4] = [1.0, 0.85, 0.35, 1.0];
const FONT: &str = "fonts/hudbigfont";

/// Which edge a part keeps to: `apply_rect`'s numbers.
const VISOR: &str = "zom_hazmatmask_001";
const NEAR: i32 = 1;
const MIDDLE: i32 = 2;
pub(crate) const FAR: i32 = 3;

pub(crate) struct Drawing<'a> {
    surface: &'a Hud2dSurface,
    font: &'a assets::FontDef,
    pictures: &'a mut HudImages,
    images: &'a mut Assets<Image>,
    /// Whose pictures `picture` draws.
    pub(crate) game: AssetNamespace,
    cmds: Vec<Draw2dCmd>,
}

impl Drawing<'_> {
    fn has(&mut self, name: &str) -> bool {
        self.has_in(self.game, name)
    }

    pub(crate) fn has_in(&mut self, game: AssetNamespace, name: &str) -> bool {
        self.pictures.get(game, name, self.images).is_some()
    }

    pub(crate) fn push(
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

    pub(crate) fn picture(&mut self, name: &str, rect: [f32; 4], align: [i32; 2], color: [f32; 4]) {
        let game = self.game;
        self.push(rect, align, color, game, name, Draw2dOp::StretchPic);
    }

    /// `at` is where the text's baseline starts, or ends when `share` is 1.
    pub(crate) fn text(
        &mut self,
        text: &str,
        at: [f32; 2],
        align: [i32; 2],
        size: f32,
        share: f32,
        color: [f32; 4],
    ) {
        let scale = hud_iw4::r_normalized_text_scale(self.font.pixel_height, size);
        let left = at[0] - share * crate::chrome::drawn_text_width(FONT, self.font, text, size);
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

    /// Written around a point of the screen.
    fn text_over(&mut self, text: &str, at: Vec2, size: f32, color: [f32; 4]) {
        self.text(text, [0.0; 2], [NEAR; 2], size, 0.0, color);
        let wide = crate::chrome::drawn_text_width(FONT, self.font, text, size) * self.surface.height() / 480.0;
        if let Some(cmd) = self.cmds.last_mut() {
            (cmd.x, cmd.y) = (at.x - wide / 2.0, at.y);
        }
    }
}

/// Which of Black Ops 2's pictures `map` has with it.
fn picture_set(map: &str) -> &'static str {
    match map {
        "zm_prison" => "hell",
        "zm_tomb" => "tomb",
        "zm_buried" => "buried",
        "zm_highrise" => "highrise",
        "zm_transit" => "transit",
        _ => "shared",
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
        ZombiePerk::Tombstone => "specialty_tombstone_zombies",
        ZombiePerk::WhosWho => "specialty_chugabud_zombies",
        ZombiePerk::ElectricCherry => "specialty_electric_cherry_zombie",
        ZombiePerk::VultureAid => "specialty_vulture_zombies",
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

/// Everyone's points on their smears of blood, one's own (the first) biggest
/// and with what was just earned flying off it.
fn points_bars(draw: &mut Drawing<'_>, score: &Score, clock: f32, top: f32, shown: &[Points]) {
    let side = [FAR, FAR];
    let mut y = top;
    for (index, points) in shown.iter().enumerate() {
        let mine = index == 0;
        let (wide, tall, size) = if mine { (112.0, 28.0, 0.44) } else { (84.0, 21.0, 0.34) };
        // Black Ops 2 has one for all.
        let bar = format!("scorebar_zom_{}", points.seat + 1);
        let bar = if draw.has(&bar) { bar.as_str() } else { "scorebar_zom_1" };
        draw.picture(bar, [-wide, y, wide, tall], side, [0.42, 0.0, 0.0, 1.0]);
        let color = if points.down { RED } else { SCORE_COLORS[points.seat] };
        draw.text(&points.amount.to_string(), [-16.0, y + tall * 0.5 + size * 14.0], side, size, 1.0, color);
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

struct Points {
    amount: i32,
    seat: usize,
    down: bool,
}

impl Score {
    /// Notes what `points` changed by.
    fn follow(&mut self, points: Option<i32>, clock: f32) {
        if let (Some(before), Some(now)) = (self.last, points)
            && before != now
        {
            self.turn = self.turn.wrapping_add(1);
            let turn = self.turn;
            self.flying.push(Flying {
                amount: now - before,
                since: clock,
                to: [-20.0 - (turn * 17 % 40) as f32, 15.0 - (turn * 11 % 30) as f32],
            });
        }
        self.last = points;
        self.flying.retain(|f| clock - f.since < FLIES_S);
    }

    /// Whether `weapon` was just taken in hand, and so is named.
    fn names(&mut self, weapon: u32, clock: f32) -> bool {
        if weapon != self.weapon {
            self.weapon = weapon;
            self.named_at = clock;
        }
        clock - self.named_at < 3.0
    }
}

/// A match of any other mode with a Zombies corner: the ammo, the killstreak
/// ready, and the player's score as points.
#[allow(clippy::too_many_arguments)]
fn elsewhere(
    draw: &mut Drawing<'_>,
    picked: u8,
    zone: &str,
    snapshot: &sim::Snapshot,
    local: sim::ClientId,
    ps: &playerstate_iw4::PlayerState,
    weapons: &PreparedWeapons,
    name: Option<&str>,
    input: &frame::HudInputView,
    clock: f32,
    score: &mut Score,
) -> bool {
    // What is every other mode's own is not asked for here.
    let look = Look::pick(if picked == 1 { 0 } else { picked }, zone, draw);
    let Some(game) = look.game() else {
        return false;
    };
    draw.game = game;
    let meta = snapshot.meta.for_client(local);
    let streak = meta.and_then(|meta| meta.owned_streaks.first()).map(|streak| {
        (streak.icon(), input.action_slot_keys[3].as_deref())
    });
    corner(draw, look, ps, weapons, meta, name, streak);
    // The Sandbox keeps no score.
    if let Some(meta) = meta.filter(|_| snapshot.meta.kind != gamemode_iw4::GameModeKind::Sandbox) {
        score.follow(Some(meta.score), clock);
        let own = Points { amount: meta.score, seat: 0, down: false };
        points_bars(draw, score, clock, look.points_at(), &[own]);
    }
    if let Some(ammo) = crate::ammo::weaponbar_ammo(ps, weapons, meta)
        && let Some(kind) = crate::weaponbar::low_ammo(ps, &ammo)
    {
        use hud_iw4::LowAmmoWarningKind as Kind;
        let (text, color) = match (kind, input.reload_key.as_deref()) {
            (Kind::Reload, Some(key)) => (format!("Press {key} to reload"), WHITE),
            (Kind::Reload, None) => ("Reload".to_owned(), WHITE),
            (Kind::LowAmmo, _) => ("Low ammo".to_owned(), GOLD),
            (Kind::NoAmmo, _) => ("No ammo".to_owned(), RED),
        };
        draw.text(&text, [0.0, 60.0], [MIDDLE, MIDDLE], 0.32, 0.5, color);
    }
    true
}

/// Mob of the Dead's emblem: how many lives are left over, and while out of
/// the body how much of its strength is.
fn afterlife_meter(draw: &mut Drawing, lives: u8, spirit: u8) {
    const EMBLEM: &str = "hud_zombie_afterlife_meter";
    const RECT: [f32; 4] = [-246.0, -122.0, 72.0, 36.0];
    let side = [FAR; 2];
    draw.game = AssetNamespace::T6;
    if !draw.has(EMBLEM) {
        return;
    }
    let left = match spirit {
        0 | sim::SPIRIT_FALLS | sim::SPIRIT_WHITE => 1.0,
        sim::SPIRIT_BLACK => 0.0,
        some => f32::from(some - 1) / 100.0,
    };
    draw.picture(EMBLEM, RECT, side, [1.0, 1.0, 1.0, 0.25]);
    draw.picture(EMBLEM, RECT, side, WHITE);
    if let Some(cmd) = draw.cmds.last_mut() {
        cmd.w *= left;
        cmd.s1 = left;
    }
    let at = [RECT[0] + RECT[2] * 0.5, RECT[1] + 25.0];
    draw.text(&lives.to_string(), at, side, 0.36, 0.5, WHITE);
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
    (weapons, strings, time, mut gaps, settings, cameras, through): (
        Option<Res<PreparedWeapons>>,
        Option<Res<PreparedLocalizedStrings>>,
        Res<Time>,
        ResMut<crate::gaps::HudPresentationGaps>,
        Res<frame::GameSettings>,
        Query<(&Camera, &GlobalTransform), With<Camera3d>>,
        Res<frame::SeenThroughWalls>,
    ),
    mut score: Local<Score>,
) {
    if crate::codol_hud::active() || !surface.is_ready() {
        return;
    }
    let Some(snapshot) = presented.snapshot() else {
        return;
    };
    pictures.recheck_missing();
    let clock = time.elapsed_secs();
    let game = pictures.map_namespace();
    let zone = pictures.map_zone().to_owned();
    let font = catalog.as_ref().and_then(|c| c.font(FONT)).filter(|_| !input.menu_open);
    let Some(view) = &snapshot.meta.zombies else {
        if settings.zombies_hud_everywhere
            && matches!(pass.weaponbar, TessJob::Quads(_))
            && let Some(font) = font
            && let Some((ps, weapons)) = presented.alive_player(local.0).zip(weapons.as_deref())
        {
            let mut draw = Drawing {
                surface: &surface,
                font,
                pictures: &mut pictures,
                images: &mut images,
                game,
                cmds: Vec::new(),
            };
            let named = score.names(ps.weapon, clock);
            let name = crate::weapon_name::localized_weapon_name(ps.weapon, Some(weapons), strings.as_deref(), &mut gaps)
                .filter(|_| named);
            if elsewhere(&mut draw, settings.zombies_hud, &zone, snapshot, local.0, ps, weapons, name.as_deref(), &input, clock, &mut score) {
                let cmds = draw.cmds;
                let fonts = HashMap::from([(FONT.to_owned(), font)]);
                pass.weaponbar = TessJob::Quads(tessellate_fonts(&Draw2dList { cmds }, &fonts).0);
            }
        }
        return;
    };
    // Teams, their objective and who killed whom say nothing here.
    pass.scorebar = TessJob::Hide;
    pass.killfeed = TessJob::Hide;
    pass.match_start = TessJob::Hide;
    pass.playercard = TessJob::Hide;
    let Some(font) = font else {
        return;
    };
    let mut draw = Drawing {
        surface: &surface,
        font,
        pictures: &mut pictures,
        images: &mut images,
        game,
        cmds: Vec::new(),
    };
    let now = (snapshot.tick.0 as i32).saturating_mul(50);
    let look = Look::pick(settings.zombies_hud, &zone, &mut draw);
    let dressed = look.game().unwrap_or(game);
    let own = view.players.iter().find(|p| p.id == local.0);

    // Over a body somebody has left and can go back to.
    const REVIVE: &str = "waypoint_revive_zm";
    let eyes = cameras.iter().find(|(camera, _)| camera.is_active);
    if let Some((camera, transform)) = eyes.filter(|_| !view.bodies.is_empty() && draw.has(REVIVE)) {
        for body in &view.bodies {
            let over = Vec3::from_array(*body) + Vec3::Z * 30.0;
            if let Some(at) = surface.world_to_hud(camera, transform, over) {
                draw.picture(REVIVE, [0.0; 4], [NEAR; 2], WHITE);
                let size = 24.0 * surface.height() / 480.0;
                if let Some(cmd) = draw.cmds.last_mut() {
                    (cmd.x, cmd.y, cmd.w, cmd.h) = (at.x - size / 2.0, at.y - size, size, size);
                }
            }
        }
    }

    // What the vulture smells out, however many walls away.
    for (at, mark) in &through.0 {
        let Some((camera, transform)) = eyes else {
            break;
        };
        let over = Vec3::from_array(*at) + Vec3::Z * 50.0;
        let away = transform.translation().distance(over);
        let Some(at) = surface.world_to_hud(camera, transform, over).filter(|_| away > 200.0) else {
            continue;
        };
        let size = (12_000.0 / away).clamp(18.0, 32.0) * surface.height() / 480.0;
        let dim = [1.0, 1.0, 1.0, (1.1 - away / 6_000.0).clamp(0.6, 0.95)];
        if draw.has(mark) {
            draw.picture(mark, [0.0; 4], [NEAR; 2], dim);
            if let Some(cmd) = draw.cmds.last_mut() {
                (cmd.x, cmd.y, cmd.w, cmd.h) = (at.x - size / 2.0, at.y - size / 2.0, size, size);
            }
        } else {
            draw.text_over(mark, at, if mark.len() == 1 { 0.7 } else { 0.25 }, [0.95, 0.8, 0.35, dim[3]]);
        }
    }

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
        draw.game = dressed;
        round_mark(&mut draw, look, view.round, color, low);
        draw.game = game;
    }
    if let Some(own) = own {
        let mut x = 6.0;
        for perk in ZombiePerk::ALL
            .into_iter()
            .filter(|perk| own.perks & perk.bit() != 0)
        {
            let name = perk_picture(perk);
            draw.game = if draw.has_in(dressed, name) { dressed } else { game };
            if draw.has(name) {
                draw.picture(name, [x, -106.0, 24.0, 24.0], low, WHITE);
                x += 28.0;
            } else {
                draw.text(perk.title(), [x, -90.0], low, 0.3, 0.0, WHITE);
                x += 70.0;
            }
        }
        draw.game = game;
    }

    // Bottom right, over the ammo: everyone's points, one's own lowest.
    let side = [FAR, FAR];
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
        let y = look.points_at() - 32.0 - 22.0 * (view.players.len().min(4) as f32 - 1.0);
        let lit = [1.0, 1.0, 1.0, bright];
        let color = if suit == sim::Suit::Needed && (now / 400) % 2 == 0 { RED } else { [1.0, 1.0, 1.0, bright.max(0.8)] };
        if draw.has("icon_helmet") {
            draw.picture("icon_helmet", [-32.0, y, 22.0, 22.0], side, lit);
        }
        draw.text(say, [-36.0, y + 15.0], side, 0.26, 1.0, color);
    }
    // What a quest has them carry.
    let carried = own.and_then(|p| sim::CARRIED_PICTURES.get(usize::from(p.carries).checked_sub(1)?));
    if let Some(name) = carried {
        // The navigation cards are the second game's.
        if !draw.has(name) {
            draw.game = assets::AssetNamespace::T6;
        }
        if draw.has(name) {
            draw.picture(name, [-257.0, -32.0, 32.0, 32.0], side, WHITE);
        } else if draw.game == assets::AssetNamespace::T6 {
            assets::want_bo2_zombies_hud(picture_set(zone.rsplit(':').next().unwrap_or(&zone)));
        }
        draw.game = game;
    }
    if look != Look::Jmod {
        pass.weaponbar = TessJob::Hide;
        draw.game = dressed;
        if let Some((ps, weapons)) = presented.player(local.0).zip(weapons.as_deref()) {
            let named = score.names(ps.weapon, clock);
            let name = crate::weapon_name::localized_weapon_name(ps.weapon, Some(weapons), strings.as_deref(), &mut gaps)
                .filter(|_| named);
            let meta = snapshot.meta.for_client(local.0);
            corner(&mut draw, look, ps, weapons, meta, name.as_deref(), None);
        }
        score.follow(own.map(|p| p.points), clock);
        let others = view.players.iter().filter(|p| p.id != local.0).take(3);
        let shown: Vec<_> = own
            .into_iter()
            .chain(others)
            .map(|p| Points {
                // A ghost has none to spend.
                amount: if p.is_ghost() { 0 } else { p.points },
                seat: view.players.iter().position(|q| q.id == p.id).unwrap_or(0) % 4,
                down: p.down,
            })
            .collect();
        points_bars(&mut draw, &score, clock, look.points_at(), &shown);
        draw.game = game;
    }
    if let Some(own) = own
        && (own.lives > 0 || own.spirit > 0)
    {
        afterlife_meter(&mut draw, own.lives, own.spirit);
        draw.game = game;
    }
    // The parts they have for the map's benches, over the d-pad.
    let parts = own.map_or(0, |p| p.parts);
    if parts != 0 {
        let map = zone.rsplit(':').next().unwrap_or(&zone);
        draw.game = assets::AssetNamespace::T6;
        let mut icons: Vec<_> = sim::part_pictures(map, parts).collect();
        let all = icons.len();
        icons.retain(|name| draw.has(name));
        if icons.len() < all {
            assets::want_bo2_zombies_hud(picture_set(map));
        }
        for (i, name) in icons.iter().enumerate() {
            // Origins has so many that they would hide the gun.
            let (size, row) = if all > 8 { (15.0, 10) } else { (24.0, 8) };
            let step = size + 2.0;
            let at = [-150.0 - step * (i % row) as f32, -150.0 - step * (i / row) as f32, size, size];
            draw.picture(name, at, side, WHITE);
        }
        draw.game = game;
    }
    // What they put down with its key, dim while it stands somewhere.
    let gear = own.map_or(0, |p| p.gear);
    if gear != 0 {
        const PICTURES: [&str; 7] = [
            "turbine_zm_icon",
            "turret_zm_icon",
            "etrap_zm_icon",
            "zom_hud_trample_steam_complete",
            "etrap_zm_icon",
            "zom_hud_icon_buildable_chop_complete",
            "zom_hud_craftable_zquad_body",
        ];
        let name = PICTURES[usize::from(gear & 15).saturating_sub(1) % PICTURES.len()];
        draw.game = assets::AssetNamespace::T6;
        if draw.has(name) {
            let color = if gear & 16 != 0 { [1.0, 1.0, 1.0, 0.35] } else { WHITE };
            draw.picture(name, [-150.0, -184.0, 30.0, 30.0], side, color);
            draw.game = game;
            if gear & 16 == 0
                && let Some(key) = input.action_slot_keys.first().and_then(|k| k.as_deref())
            {
                draw.text(&format!("[{key}]"), [-135.0, -186.0], side, 0.25, 0.5, GOLD);
            }
        } else {
            assets::want_bo2_zombies_hud(match zone.rsplit(':').next().unwrap_or(&zone) {
                "zm_buried" => "buried",
                "zm_highrise" => "highrise",
                "zm_tomb" => "tomb",
                _ => "transit",
            });
        }
        draw.game = game;
    }
    // Clear of the compass around the d-pad, letters and all.
    let mut y = -98.0;
    let others = view.players.iter().filter(|p| p.id != local.0).take(3);
    for (player, mine) in own
        .filter(|_| look == Look::Jmod)
        .into_iter()
        .map(|p| (p, true))
        .chain(others.filter(|_| look == Look::Jmod).map(|p| (p, false)))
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
        (
            "specialty_zomblood_zombies",
            "ZOMBIE BLOOD",
            own.map_or(0, |p| i32::from(p.blood) * 1_000),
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

    if let Some((i, own)) = view.generators.iter().enumerate().find(|(_, g)| g.busy) {
        let color = if own.falling { [0.9, 0.2, 0.1, 1.0] } else { [0.35, 0.75, 1.0, 1.0] };
        let what = if own.raided { "Generator under attack" } else { "Generator" };
        draw.text(&format!("{what}: {}", i + 1), [0.0, 34.0], [MIDDLE, NEAR], 0.32, 0.5, WHITE);
        for (width, color) in [(140.0, [0.0, 0.0, 0.0, 0.6]), (1.4 * f32::from(own.full), color)] {
            draw.push([-70.0, 40.0, width, 6.0], [MIDDLE, NEAR], color, HUD_CHROME_NAMESPACE, "white", Draw2dOp::StretchPic);
        }
    }
    let center = [MIDDLE, MIDDLE];
    if view.phase == ZombiesPhase::Over {
        let over = match view.ending {
            1 => "THE CYCLE IS BROKEN",
            2 => "THE CYCLE CONTINUES",
            3 => "SAMANTHA IS FREE",
            _ => "GAME OVER",
        };
        draw.text(over, [0.0, -40.0], center, 1.0, 0.5, WHITE);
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
fn round_mark(draw: &mut Drawing<'_>, look: Look, round: u16, color: [f32; 4], low: [i32; 2]) {
    if round <= 10 && draw.has(&format!("{}1", look.strokes())) {
        let mut left = round;
        let mut x = 6.0;
        while left > 0 {
            let strokes = left.min(5);
            draw.picture(
                &format!("{}{strokes}", look.strokes()),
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

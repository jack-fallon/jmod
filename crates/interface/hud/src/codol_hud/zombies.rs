//! A Zombies match's part of the HUD: the round, everyone's points, perks,
//! what a power-up does now, and going down.

use super::paint::{Align, Painter, Rgba, Side};
use super::{BLUE, CODOL, LINE, Match, PANEL, WHITE};
use assets::codol_font::HudFace;
use assets::codol_text::tr;
use sim::{ZombieHint, ZombiesPhase};

const BLOOD: Rgba = [0.70, 0.05, 0.03, 1.0];
const GOLD: Rgba = [1.0, 0.82, 0.25, 1.0];

/// In `ZombiePerk`'s bit order: its bit, picture and colour.
fn perk_look(perk: sim::zombies_map::ZombiePerk) -> (&'static str, Rgba) {
    use sim::zombies_map::ZombiePerk as P;
    match perk {
        P::Juggernog => ("specialty_juggernaut_zombies", [0.85, 0.20, 0.24, 1.0]),
        P::SpeedCola => ("specialty_fastreload_zombies", [0.42, 0.72, 0.12, 1.0]),
        P::QuickRevive => ("specialty_quickrevive_zombies", [0.13, 0.66, 0.90, 1.0]),
        P::DoubleTap => ("specialty_doubletap_zombies", [0.95, 0.70, 0.16, 1.0]),
        P::PhdFlopper => ("specialty_divetonuke_zombies", [0.55, 0.30, 0.80, 1.0]),
        P::StaminUp => ("specialty_marathon_zombies", [0.95, 0.55, 0.10, 1.0]),
        P::Deadshot => ("specialty_ads_zombies", [0.60, 0.60, 0.60, 1.0]),
        P::MuleKick => ("specialty_extraprimaryweapon_zombies", [0.20, 0.65, 0.35, 1.0]),
        P::Tombstone => ("specialty_tombstone_zombies", [0.45, 0.35, 0.25, 1.0]),
        P::WhosWho => ("specialty_chugabud_zombies", [0.25, 0.45, 0.85, 1.0]),
        P::ElectricCherry => ("specialty_electric_cherry_zombie", [0.30, 0.40, 0.95, 1.0]),
        P::VultureAid => ("specialty_vulture_zombies", [0.80, 0.25, 0.10, 1.0]),
    }
}

/// Bottom left: the round, the perks owned above it, everyone's points.
pub(super) fn block(paint: &mut Painter, game: &Match) {
    let Some(snapshot) = game.presented.snapshot() else {
        return;
    };
    let Some(view) = &snapshot.meta.zombies else {
        return;
    };
    let own = view.players.iter().find(|p| p.id == game.local.0);
    paint.anchor(Side::Start, Side::End, 1.0);
    paint.fade([8.0, 970.0, 330.0, 118.0], PANEL, false);
    paint.rect([8.0, 970.0, 9.0, 2.0], LINE);
    paint.rect([8.0, 970.0, 2.0, 9.0], LINE);
    paint.fade([8.0, 1086.0, 330.0, 2.0], LINE, false);
    if view.round > 0 {
        // Between rounds the number pulses white.
        let resting = view.phase == ZombiesPhase::Break;
        let pulse = (snapshot.tick.0 as f32 * 0.05 * 4.0).sin() * 0.5 + 0.5;
        let color = if resting {
            std::array::from_fn(|i| BLOOD[i] + (1.0 - BLOOD[i]) * pulse)
        } else {
            BLOOD
        };
        round_mark(paint, u32::from(view.round), color);
    }
    // Own points first and largest.
    let mut y = 1022.0;
    if let Some(own) = own {
        paint.text(HudFace::Digits, 34.0, [322.0, y], Align::Right, GOLD, &own.points.to_string());
        y += 28.0;
    }
    for player in view.players.iter().filter(|p| p.id != game.local.0).take(3) {
        let color = if player.down { BLOOD } else { WHITE };
        paint.text(HudFace::Digits, 16.0, [322.0, y], Align::Right, color, &player.points.to_string());
        y += 22.0;
    }
    if let Some(own) = own {
        let mut x = 14.0;
        for perk in sim::zombies_map::ZombiePerk::ALL {
            if own.perks & perk.bit() == 0 {
                continue;
            }
            let (icon, tint) = perk_look(perk);
            if paint.has(CODOL, icon) {
                paint.picture([x, 900.0, 58.0, 58.0], CODOL, icon, WHITE, false);
            } else {
                paint.diamond([x + 29.0, 929.0], 27.0, None, tint);
            }
            x += 66.0;
        }
    }
}

/// Up to five as strokes on the wall, then a number.
fn round_mark(paint: &mut Painter, round: u32, color: Rgba) {
    if round > 5 {
        paint.text(HudFace::Digits, 72.0, [24.0, 1072.0], Align::Left, color, &round.to_string());
        return;
    }
    for i in 0..round.min(4) {
        let x = 28.0 + i as f32 * 24.0;
        let lean = [3.0, -2.0, 4.0, -1.0][i as usize];
        paint.shape([[x + lean, 990.0], [x + lean + 9.0, 992.0], [x + 8.0, 1074.0], [x, 1072.0]], color);
    }
    if round == 5 {
        paint.shape([[14.0, 1062.0], [18.0, 1071.0], [124.0, 1006.0], [120.0, 997.0]], color);
    }
}

/// Middle of the screen: power-ups at work, being down, and the end.
pub(super) fn middle(paint: &mut Painter, game: &Match) {
    let Some(snapshot) = game.presented.snapshot() else {
        return;
    };
    let Some(view) = &snapshot.meta.zombies else {
        return;
    };
    let now = (snapshot.tick.0 as i32).saturating_mul(50);
    paint.anchor(Side::Middle, Side::End, 1.0);
    let running: Vec<(&str, &'static str, i32)> = [
        ("specialty_instakill_zombies", "Insta-Kill", view.insta_kill_until_ms - now),
        ("specialty_doublepoints_zombies", "Double Points", view.double_points_until_ms - now),
    ]
    .into_iter()
    .filter(|(.., left)| *left > 0)
    .collect();
    let mut x = 1000.0 - (running.len() as f32 - 1.0) * 50.0;
    for (icon, title, left) in running {
        // Blinks towards its end.
        if left > 5_000 || (left / 250) % 2 == 0 {
            if paint.has(CODOL, icon) {
                paint.picture([x - 38.0, 960.0, 76.0, 76.0], CODOL, icon, WHITE, false);
            } else {
                paint.text(HudFace::Text, 18.0, [x, 1010.0], Align::Center, GOLD, tr(title));
            }
        }
        paint.text(HudFace::Digits, 18.0, [x, 1062.0], Align::Center, WHITE, &(left / 1000 + 1).to_string());
        x += 100.0;
    }
    if view.phase == ZombiesPhase::Over {
        paint.anchor(Side::Middle, Side::Start, 1.0);
        paint.text(HudFace::Text, 54.0, [1000.0, 330.0], Align::Center, BLOOD, tr("GAME OVER"));
        let text = tr("You survived to round &&1").replace("&&1", &view.round.to_string());
        paint.text(HudFace::Text, 24.0, [1000.0, 380.0], Align::Center, WHITE, &text);
        return;
    }
    if let Some(own) = view.players.iter().find(|p| p.id == game.local.0)
        && own.down
    {
        paint.anchor(Side::Middle, Side::Middle, 1.0);
        let text = if own.reviving > 0 { tr("Being revived") } else { tr("You are down") };
        paint.text(HudFace::Text, 30.0, [1000.0, 760.0], Align::Center, BLOOD, text);
    }
    // Whoever one is reviving.
    let helping = view.players.iter().find(|p| p.id == game.local.0).and_then(|p| match p.hint {
        Some(ZombieHint::Revive { player }) => Some(player),
        _ => None,
    });
    let share = view
        .players
        .iter()
        .find(|p| Some(p.id) == helping || (p.id == game.local.0 && p.down))
        .map_or(0, |p| p.reviving);
    if share > 0 {
        paint.anchor(Side::Middle, Side::Middle, 1.0);
        paint.rect([850.0, 780.0, 300.0, 12.0], [0.0, 0.0, 0.0, 0.6]);
        paint.rect([850.0, 780.0, 3.0 * f32::from(share), 12.0], BLUE);
    }
}

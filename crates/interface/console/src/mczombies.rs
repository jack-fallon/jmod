//! Minecraft Zombies from the console: `mczombies` starts and stops the
//! rounds (`render_anim::minecraft_zombies`), buys from the Mystery Box and
//! the Pack-a-Punch with the points kills earn, and draws the round and
//! points in the corner. `mc` is Minecraft's own commands: time, summon and
//! seed.
use bevy::prelude::*;
use render_anim::minecraft_zombies::{self as mz, Request};
use ui::UiLayer;

use crate::{ConsoleCommand, ConsoleLine, ConsoleQueue, ConsoleRegistry, ConsoleSettings, ConsoleState};

pub const BOX_COST: i64 = 950;
pub const PAP_COST: i64 = 5000;

/// The Mystery Box's wonder weapons first; each roll picks from what is
/// loaded, so a missing BO1 just leaves multiplayer guns.
const BOX_WONDER: [&str; 6] = [
    "t5:ray_gun_zm",
    "t5:thundergun_zm",
    "t5:tesla_gun_zm",
    "t5:microwavegundw_zm",
    "t5:crossbow_explosive_zm",
    "t5:knife_ballistic_zm",
];

pub(crate) fn register(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("mczombies").usage(
        "mczombies [on|off|box|pap|status] — Minecraft Zombies rounds; the Mystery Box costs 950, the Pack-a-Punch 5000"
            .to_owned(),
    ));
    registry.register(crate::CommandSpec::new("mc").usage(
        "mc time <day|noon|dusk|night|midnight|ticks> | mc summon <mob> [count] | mc seed — Minecraft world commands"
            .to_owned(),
    ));
}

fn roll() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut x = nanos ^ 0x9e37_79b9_7f4a_7c15;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^ (x >> 33)
}

/// What the Mystery Box gives: a loaded wonder weapon one roll in three,
/// otherwise any loaded gun.
fn box_weapon(weapons: &assets::PreparedWeapons) -> Option<String> {
    let registry = &weapons.0;
    let wonder: Vec<&str> = BOX_WONDER
        .iter()
        .copied()
        .filter(|key| crate::weapon_dispatch::resolve_give_id(registry, key, &[]).is_ok())
        .collect();
    let r = roll();
    if !wonder.is_empty() && r % 3 == 0 {
        return Some(wonder[(r / 3) as usize % wonder.len()].to_owned());
    }
    let guns: Vec<String> = registry
        .weapon_families()
        .offered()
        .filter(|f| matches!(f.slot, assets::FamilySlot::Primary | assets::FamilySlot::Secondary))
        .map(|f| f.key.short())
        .collect();
    (!guns.is_empty()).then(|| guns[(r >> 8) as usize % guns.len()].clone())
}

/// The Pack-a-Punched version of a gun: BO1's `_upgraded_zm` (or
/// `zombie_x_upgraded`) when there is one.
fn upgraded(registry: &assets::WeaponRegistry, name: &str) -> Option<String> {
    let name = name.strip_suffix("_mp").unwrap_or(name);
    let candidates = if let Some(stem) = name.strip_suffix("_zm") {
        vec![format!("t5:{stem}_upgraded_zm")]
    } else if name.starts_with("zombie_") && !name.ends_with("_upgraded") {
        vec![format!("t5:{name}_upgraded")]
    } else {
        vec![format!("t5:{name}_upgraded_zm")]
    };
    candidates
        .into_iter()
        .find(|key| crate::weapon_dispatch::resolve_give_id(registry, key, &[]).is_ok())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn route_mczombies_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
    mut queue: ResMut<ConsoleQueue>,
    weapons: Option<Res<assets::PreparedWeapons>>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
) {
    for cmd in events.read() {
        if cmd.name != "mczombies" && cmd.name != "mc" {
            continue;
        }
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let in_world = mz::world_seed().is_some();
        let msg = match (cmd.name.as_str(), args.as_slice()) {
            (_, _) if !in_world => format!("{}: load the Minecraft world first (map minecraft:overworld)", cmd.name),
            ("mczombies", [] | ["on"]) => {
                mz::request(Request::Start);
                format!("Minecraft Zombies: on, {} points. Survive the rounds; `mczombies box` for the Mystery Box", mz::START_POINTS)
            }
            ("mczombies", ["off"]) => {
                mz::request(Request::Stop);
                "Minecraft Zombies: off".into()
            }
            ("mczombies", ["status"]) => match mz::hud() {
                Some((round, points, left)) => format!("round {round}, {points} points, {left} monsters left"),
                None => "Minecraft Zombies is off".into(),
            },
            ("mczombies", ["box"]) => match weapons.as_deref() {
                _ if mz::hud().is_none() => "the Mystery Box opens in Minecraft Zombies (`mczombies on`)".into(),
                None => "weapons are not loaded".into(),
                Some(weapons) => match box_weapon(weapons) {
                    Some(key) if mz::spend(BOX_COST) => {
                        queue.push_line(&format!("give {key}"));
                        format!("Mystery Box: {key}")
                    }
                    Some(_) => format!("the Mystery Box costs {BOX_COST} points"),
                    None => "the Mystery Box is empty".into(),
                },
            },
            ("mczombies", ["pap"]) => {
                let held = presented.alive_player(local.0).map(|ps| ps.weapon).unwrap_or(0);
                match weapons.as_deref() {
                    _ if mz::hud().is_none() => "the Pack-a-Punch works in Minecraft Zombies (`mczombies on`)".into(),
                    None => "weapons are not loaded".into(),
                    Some(_) if held == 0 => "hold a gun to Pack-a-Punch it".into(),
                    Some(weapons) => {
                        let name = weapons.0.name_of(held).to_owned();
                        match upgraded(&weapons.0, &name) {
                            Some(key) if mz::spend(PAP_COST) => {
                                queue.push_line(&format!("give {key}"));
                                format!("Pack-a-Punch: {name} → {key}")
                            }
                            Some(_) => format!("the Pack-a-Punch costs {PAP_COST} points"),
                            None => format!("{name} has no Pack-a-Punched version (BO1 zombies guns do)"),
                        }
                    }
                }
            }
            ("mc", ["time", when]) => {
                let ticks = match *when {
                    "day" | "sunrise" => Some(1000.0),
                    "noon" => Some(6000.0),
                    "dusk" | "sunset" => Some(12000.0),
                    "night" => Some(13000.0),
                    "midnight" => Some(18000.0),
                    other => other.parse::<f64>().ok(),
                };
                match ticks {
                    Some(ticks) => {
                        mz::request(Request::Time(ticks));
                        format!("time set to {ticks}")
                    }
                    None => "mc time <day|noon|dusk|night|midnight|ticks>".into(),
                }
            }
            ("mc", ["summon", kind, rest @ ..]) => {
                let kind = if kind.contains(':') { (*kind).to_owned() } else { format!("minecraft:{kind}") };
                let count = rest.first().and_then(|n| n.parse().ok()).unwrap_or(1);
                mz::request(Request::Summon { kind: kind.clone(), count });
                format!("summoning {count} {kind}")
            }
            ("mc", ["seed"]) => format!("seed: {} (start a world with JMOD_MINECRAFT_SEED=<seed>)", mz::world_seed().unwrap_or(0)),
            _ => "usage: mczombies [on|off|box|pap|status] · mc time|summon|seed".into(),
        };
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, settings.log_capacity);
    }
}

#[derive(Component)]
pub(crate) struct ZombiesHud;

pub(crate) fn spawn_zombies_hud(commands: &mut Commands, font: Handle<Font>) {
    commands.spawn((
        ZombiesHud,
        UiLayer::Overlay,
        Text::new(""),
        TextFont { font: font.into(), font_size: bevy::text::FontSize::Px(30.0), ..default() },
        TextColor(Color::srgb(0.75, 0.05, 0.03)),
        TextShadow::default(),
        Node {
            position_type: PositionType::Absolute,
            left: px(28),
            bottom: px(150),
            ..default()
        },
        GlobalZIndex(18250),
        Pickable::IGNORE,
        Visibility::Hidden,
    ));
}

pub(crate) fn update_zombies_hud(mut hud: Query<(&mut Text, &mut Visibility), With<ZombiesHud>>, mut last: Local<Option<(u32, i64, u32)>>) {
    let now = mz::hud();
    if now == *last {
        return;
    }
    *last = now;
    for (mut text, mut visibility) in &mut hud {
        match now {
            Some((round, points, left)) => {
                text.0 = if round == 0 {
                    format!("GET READY\n{points}")
                } else {
                    format!("ROUND {round}\n{points}   ·   {left} left")
                };
                *visibility = Visibility::Visible;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

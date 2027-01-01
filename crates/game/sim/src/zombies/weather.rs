//! Rain and snow over Origins: each round's end picks what falls in the next.

use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Falls {
    #[default]
    Nothing,
    Rain,
    Snow,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct WeatherHost {
    round: u16,
    falls: Falls,
    /// 1 to 4.
    hard: u8,
    last_rain: u16,
    last_snow: u16,
    first_snow: u16,
    next_ms: i32,
    flash_ms: i32,
}

fn pick(world: &mut FrameWorld, was: &WeatherHost, round: u16) -> Falls {
    let coin = world.combat_rng_mut().next_index(100);
    let either = [Falls::Nothing, Falls::Rain][coin % 2];
    match round {
        0..=2 => Falls::Nothing,
        3 | 4 if round == was.first_snow => Falls::Snow,
        3 | 4 => Falls::Nothing,
        5..=9 => either,
        10 => Falls::Snow,
        _ if coin < 40 || round - was.last_snow > 3 => Falls::Snow,
        _ if coin < 80 || round - was.last_rain > 4 => Falls::Rain,
        _ => Falls::Nothing,
    }
}

pub(super) fn snows(z: &Zombies) -> bool {
    z.host.weather.falls == Falls::Snow
}

pub(super) fn rains(z: &Zombies) -> bool {
    z.host.weather.falls == Falls::Rain
}

/// Testing: rain, then snow, then none.
pub(super) fn change(z: &mut Zombies) {
    let weather = &mut z.host.weather;
    weather.hard = 4;
    weather.falls = match weather.falls {
        Falls::Nothing => Falls::Rain,
        Falls::Rain => Falls::Snow,
        Falls::Snow => Falls::Nothing,
    };
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.generators.is_empty() {
        return;
    }
    let mut weather = z.host.weather;
    let round = z.view.round;
    if weather.first_snow == 0 {
        weather.first_snow = 3 + world.combat_rng_mut().next_index(2) as u16;
    }
    if round != weather.round {
        weather.round = round;
        weather.falls = pick(world, &weather, round);
        weather.hard = 1 + world.combat_rng_mut().next_index(4) as u8;
        match weather.falls {
            Falls::Rain => weather.last_rain = round,
            Falls::Snow => weather.last_snow = round,
            Falls::Nothing => {}
        }
        weather.flash_ms = now + 8_000;
        diag::info!(
            Sim,
            "zombies: round {round}, {:?} of {}",
            weather.falls,
            weather.hard
        );
    }
    if weather.falls != Falls::Nothing && now >= weather.next_ms {
        let hard = i32::from(weather.hard.max(1));
        let (name, gap) = match weather.falls {
            Falls::Rain => (
                "maps/zombie_tomb/fx_tomb_player_weather_rain",
                (350 / hard).max(150),
            ),
            _ => ("maps/zombie_tomb/fx_tomb_player_weather_snow", 500 / hard),
        };
        weather.next_ms = now + gap;
        let event_parm = i32::from(world.effect_name_index(name));
        for player in &z.view.players {
            let Some(origin) = world.player(player.id).map(|ps| ps.origin) else {
                continue;
            };
            // Nor in the Crazy Place, whose roof is out of sight.
            let zone = z.map.zone_at(origin).map(|zone| &z.map.zones[zone].name);
            if zone.is_some_and(|name| name.starts_with("zone_chamber")) {
                continue;
            }
            // Not under a roof.
            let (eye, up) = (origin[2] + 60.0, origin[2] + 700.0);
            let above = world.trace_world(
                [origin[0], origin[1], eye],
                [origin[0], origin[1], up],
                [0.0; 3],
                [0.0; 3],
                crate::MASK_SHOT,
            );
            if above.fraction < 1.0 {
                continue;
            }
            world.push_entity_event(
                tick,
                crate::EventAudience::Client(player.id),
                entity_iw4::EntityEventKind::PLAY_FX,
                crate::EntityEventPayload {
                    number: i32::from(trace_iw4::ENTITYNUM_WORLD),
                    event_parm,
                    origin,
                    direction: [0.0, 0.0, 1.0],
                    ..Default::default()
                },
            );
        }
    }
    if weather.falls == Falls::Rain && now >= weather.flash_ms {
        weather.flash_ms = now + 10_000 + world.combat_rng_mut().next_index(15_000) as i32;
        let angle = world.combat_rng_mut().next_index(360) as f32;
        let (sin, cos) = angle.to_radians().sin_cos();
        let at = [cos * 6_000.0, sin * 6_000.0, 2_500.0];
        effect(
            world,
            tick,
            "maps/zombie_alcatraz/fx_alcatraz_lightning_lg",
            at,
        );
        play(world, tick, "amb_thunder_clap_zm", 2046, at);
    }
    z.host.weather = weather;
}

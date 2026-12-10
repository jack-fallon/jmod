//! Optional combat feedback beyond the retail HUD: a kill sound and floating
//! damage numbers beside the crosshair.

use bevy::prelude::*;
use net::{LocalPresentClient, PendingSvcSounds};

const NUMBER_LIFE_SECS: f32 = 0.8;
const NUMBER_RISE_PX: f32 = 46.0;

/// Damage dealt by the local player this frame, filled by the hit marker.
#[derive(Resource, Default)]
pub struct DamageNumberQueue(pub Vec<i32>);

#[derive(Component)]
pub(crate) struct DamageNumberLayer;

#[derive(Component)]
pub(crate) struct DamageNumber {
    age: f32,
    drift: f32,
}

pub(crate) fn spawn_damage_numbers(root: &mut ChildSpawnerCommands) {
    root.spawn((
        DamageNumberLayer,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

pub(crate) fn kill_sound(
    obituary: On<net::EntityObituary>,
    local: Res<LocalPresentClient>,
    settings: Res<frame::GameSettings>,
    svc: Option<ResMut<PendingSvcSounds>>,
) {
    if obituary.in_killcam {
        return;
    }
    let payload = obituary.event.payload;
    let me = local.0.0 as i32;
    if payload.attacker_entity_num != me || payload.number == me {
        return;
    }
    let Some((_, Some(alias))) = frame::KILL_SOUNDS.get(usize::from(settings.kill_sound)) else {
        return;
    };
    if let Some(mut svc) = svc {
        svc.push_alias(local.0, false, *alias);
    }
}

pub(crate) fn update_damage_numbers(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<frame::GameSettings>,
    mut queue: ResMut<DamageNumberQueue>,
    layer: Query<Entity, With<DamageNumberLayer>>,
    mut numbers: Query<(Entity, &mut DamageNumber, &mut Node, &mut TextColor)>,
    mut spawned: Local<u32>,
) {
    let dt = time.delta_secs();
    for (entity, mut number, mut node, mut color) in &mut numbers {
        number.age += dt;
        if number.age >= NUMBER_LIFE_SECS {
            commands.entity(entity).despawn();
            continue;
        }
        let f = number.age / NUMBER_LIFE_SECS;
        node.top = Val::Percent(50.0);
        node.margin.top = Val::Px(-18.0 - NUMBER_RISE_PX * f);
        node.margin.left = Val::Px(22.0 + number.drift * f);
        color.0.set_alpha(1.0 - f * f);
    }
    let fresh = std::mem::take(&mut queue.0);
    if !settings.damage_numbers {
        return;
    }
    let Ok(layer) = layer.single() else {
        return;
    };
    for amount in fresh {
        *spawned = spawned.wrapping_add(1);
        let drift = [-10.0, 6.0, 14.0, -4.0][*spawned as usize % 4];
        let tint = if amount >= 100 {
            let [r, g, b] =
                crate::hud_colors::color(frame::HudColorSlot::Popups, [1.0, 0.82, 0.25]);
            Color::srgb(r, g, b)
        } else {
            Color::srgb(1.0, 1.0, 1.0)
        };
        let number = commands
            .spawn((
                DamageNumber { age: 0.0, drift },
                Text::new(amount.to_string()),
                TextFont {
                    font_size: bevy::text::FontSize::Px(20.0),
                    ..default()
                },
                TextColor(tint),
                TextShadow {
                    offset: Vec2::splat(1.5),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    margin: UiRect {
                        left: Val::Px(22.0),
                        top: Val::Px(-18.0),
                        ..default()
                    },
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .id();
        commands.entity(layer).add_child(number);
    }
}

//! What a Black Ops Zombies map shows of its own state: the rocket's signs
//! and the lander's screens on Ascension, the dials before Shangri-La's
//! Pack-a-Punch, and the lamps of the teleporter's gate on the Moon.

use std::collections::HashMap;

use bevy::prelude::*;
use render_scene::WorldScriptModelInstance;

use super::creatures::{CreatureModel, wear};

/// The dials from the top, and how long each takes to turn round.
const DIALS: [(&str, f32); 4] = [
    ("pap_spinner1", 1.7),
    ("pap_spinner2", 1.5),
    ("pap_spinner3", 1.2),
    ("pap_spinner4", 0.8),
];
const LAMPS: &str = "zapper_teleport_opening_";

pub(crate) fn map_signs(
    presented: Option<Res<net::PresentedSnapshot>>,
    assets: Option<Res<assets::MapXModelSceneCatalog>>,
    time: Res<Time>,
    mut turned: Local<HashMap<Entity, f32>>,
    mut fixtures: Query<
        (Entity, &mut WorldScriptModelInstance, &mut Transform),
        Without<CreatureModel>,
    >,
) {
    let view = presented
        .as_ref()
        .and_then(|p| p.snapshot())
        .and_then(|s| s.meta.zombies.as_ref())
        .filter(|z| z.black_ops);
    let (Some(assets), Some(view)) = (assets, view) else {
        turned.clear();
        return;
    };
    for (entity, mut fixture, mut transform) in &mut fixtures {
        let name = fixture.metadata.targetname.as_str();
        if let Some(i) = DIALS.iter().position(|d| d.0 == name) {
            // Each comes to rest facing out once its plate is seen to.
            let angle = turned
                .entry(entity)
                .or_insert_with(|| 45.0 + 90.0 * i as f32);
            if view.power {
                let on = *angle + 360.0 * time.delta_secs() / DIALS[i].1;
                let rests = view.signs & (1 << i) != 0;
                *angle = match () {
                    () if !rests => on % 360.0,
                    () if *angle == 0.0 || on >= 360.0 => 0.0,
                    () => on,
                };
            }
            transform.rotation =
                fixture.transform.rotation * Quat::from_rotation_z(angle.to_radians());
            continue;
        }
        let shows = if name == "rocket_launch_sign" {
            Some(format!("p_zom_rocket_sign_0{}", view.signs.min(3) + 1))
        } else if name == "lander_screens" {
            view.power
                .then(|| "p_zom_cosmo_lunar_control_panel_dlc_on".to_owned())
        } else {
            name.strip_prefix(LAMPS)
                .and_then(|n| n.parse::<u8>().ok())
                .map(|n| {
                    let color = if n <= view.signs { "green" } else { "red" };
                    format!("zombie_trap_switch_light_on_{color}")
                })
        };
        if let Some(model) = shows
            && fixture.current_model.0 != model
        {
            wear(&assets, &mut fixture, model);
        }
    }
}

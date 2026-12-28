//! Moon starts on Earth, at Area 51: the one map with two skies. Which sky,
//! fog and sun are up goes by where the camera is; the base is far away.

use super::{MapDirPrimaryLight, MapFrameFog};
use crate::prepare::scene::view_parms::PreparedSceneView;
use bevy::prelude::*;

const SKY: &str = "skybox_zom_moon";

/// Start, half distance, half height, base height, colour, scale, sun colour,
/// sun direction, sun angles, time, opacity.
const EARTH_FOG: [f32; 18] = [
    1662.13, 18604.1, 2618.86, -5373.56, 0.764706, 0.505882, 0.231373, 5.0, 0.8, 0.435294,
    0.101961, 0.796421, 0.425854, 0.429374, 0.0, 45.87, 0.0, 0.72,
];
const MOON_FOG: [f32; 18] = [
    2098.71, 1740.12, 1332.23, 576.887, 0.0196078, 0.0235294, 0.0352941, 4.1367, 0.247, 0.235,
    0.160, 0.796421, 0.425854, 0.429374, 0.0, 55.0, 0.0, 0.95,
];
/// Area 51's sun next to the one the map was made with, for each colour: 5 of
/// (0.924, 0.775, 0.651) against 8 of (0.655, 0.768, 0.817).
const EARTH_SUN: [f32; 3] = [0.8817, 0.6307, 0.4980];

/// Whether the Earth's sky is up.
#[derive(Resource, Default)]
pub struct EarthSky(pub bool);

pub(crate) fn choose_sky(
    scene: Option<Res<crate::prepare::scene::world::WorldScene>>,
    prepared: Res<PreparedSceneView>,
    mut earth: ResMut<EarthSky>,
    mut shown: Local<Option<bool>>,
    fog: Option<ResMut<MapFrameFog>>,
    light: Option<ResMut<MapDirPrimaryLight>>,
) {
    let Some(scene) = scene.filter(|s| s.sky_model.as_ref().is_some_and(|m| m.name == SKY)) else {
        *shown = None;
        earth.0 = false;
        return;
    };
    // A map just loaded has its own light and fog in place again.
    if fog.as_ref().is_some_and(|f| f.is_added()) || light.as_ref().is_some_and(|l| l.is_added()) {
        *shown = None;
    }
    if !prepared.ready {
        return;
    }
    let on_earth = prepared.eye.x > 7_000.0 && prepared.eye.y < -7_000.0;
    if shown.replace(on_earth) == Some(on_earth) {
        return;
    }
    earth.0 = on_earth;
    diag::info!(World, "sky: {}", if on_earth { "Earth" } else { "space" });
    if let Some(mut fog) = fog {
        *fog = MapFrameFog::new(assets::vol_fog(if on_earth { EARTH_FOG } else { MOON_FOG }));
    }
    if let (Some(mut light), Some(own)) = (light, scene.dir_primary_light) {
        *light = own;
        if on_earth {
            let tint = |c: [f32; 4]| {
                [
                    c[0] * EARTH_SUN[0],
                    c[1] * EARTH_SUN[1],
                    c[2] * EARTH_SUN[2],
                    c[3],
                ]
            };
            light.color = std::array::from_fn(|i| own.color[i] * EARTH_SUN[i]);
            light.t5_diffuse_color = own.t5_diffuse_color.map(tint);
            light.t5_specular_color = own.t5_specular_color.map(tint);
        }
    }
}

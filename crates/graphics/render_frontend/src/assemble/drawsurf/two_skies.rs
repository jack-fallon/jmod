//! The maps with two skies. Moon starts on Earth, at Area 51: which sky, fog
//! and sun are up goes by where the camera is; the base is far away.
//! Shangri-La has an eclipse while a stage of its quest is under way.

use super::{MapDirPrimaryLight, MapFrameFog};
use crate::prepare::scene::view_parms::PreparedSceneView;
use bevy::prelude::*;

const SKY: &str = "skybox_zom_moon";
const TEMPLE_SKY: &str = "skybox_zombie_temple";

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

const ECLIPSE_FOG: [f32; 18] = [
    151.622, 136.124, 392.122, -626.865, 0.168627, 0.168627, 0.168627, 4.39448, 0.376471, 0.470588,
    0.513726, -0.893398, -0.219239, 0.392141, 11.4807, 88.2474, 0.0, 0.593122,
];
/// The eclipse's sun, 11 of (0.5426, 0.6538, 0.7657), next to 13 of (0.97,
/// 0.73, 0.499).
const ECLIPSE_SUN: [f32; 3] = [0.4733, 0.7578, 1.2988];

/// Whether the other sky is up: the Earth's, or the eclipse's.
#[derive(Resource, Default)]
pub struct EarthSky(pub bool);

pub(crate) fn choose_sky(
    scene: Option<Res<crate::prepare::scene::world::WorldScene>>,
    prepared: Res<PreparedSceneView>,
    mut earth: ResMut<EarthSky>,
    mut shown: Local<Option<bool>>,
    mut own_fog: Local<Option<MapFrameFog>>,
    presented: Res<net::PresentedSnapshot>,
    fog: Option<ResMut<MapFrameFog>>,
    light: Option<ResMut<MapDirPrimaryLight>>,
) {
    let temple = scene.as_ref().and_then(|s| s.sky_model.as_ref()).is_some_and(|m| m.name == TEMPLE_SKY);
    let two = |name: &str| name == SKY || name == TEMPLE_SKY;
    let Some(scene) = scene.filter(|s| s.sky_model.as_ref().is_some_and(|m| two(&m.name))) else {
        *shown = None;
        own_fog.take();
        earth.0 = false;
        return;
    };
    // A map just loaded has its own light and fog in place again.
    if fog.as_ref().is_some_and(|f| f.is_added()) || light.as_ref().is_some_and(|l| l.is_added()) {
        *shown = None;
        own_fog.take();
    }
    if !prepared.ready {
        return;
    }
    let other = if temple {
        presented.snapshot().and_then(|s| s.meta.zombies.as_ref()).is_some_and(|z| z.eclipse)
    } else {
        prepared.eye.x > 7_000.0 && prepared.eye.y < -7_000.0
    };
    if shown.replace(other) == Some(other) {
        return;
    }
    earth.0 = other;
    diag::info!(World, "sky: {}", if other { "the other one" } else { "the map's own" });
    if let Some(mut fog) = fog {
        // The temple's own comes with the map.
        let was = own_fog.get_or_insert_with(|| fog.clone()).clone();
        *fog = match (temple, other) {
            (true, true) => MapFrameFog::new(assets::vol_fog(ECLIPSE_FOG)),
            (true, false) => was,
            (false, true) => MapFrameFog::new(assets::vol_fog(EARTH_FOG)),
            (false, false) => MapFrameFog::new(assets::vol_fog(MOON_FOG)),
        };
    }
    if let (Some(mut light), Some(own)) = (light, scene.dir_primary_light) {
        *light = own;
        if other {
            let sun = if temple { ECLIPSE_SUN } else { EARTH_SUN };
            let tint = |c: [f32; 4]| [c[0] * sun[0], c[1] * sun[1], c[2] * sun[2], c[3]];
            light.color = std::array::from_fn(|i| own.color[i] * sun[i]);
            light.t5_diffuse_color = own.t5_diffuse_color.map(tint);
            light.t5_specular_color = own.t5_specular_color.map(tint);
        }
    }
}

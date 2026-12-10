//! The map's gameplay pieces as the editor shows them: objectives (flags,
//! bomb sites, the bomb), weapon pickups and volumes, kept in one list.

use assets::sandbox::layout::{
    Effect, Light, Objective, ObjectiveKind, Pickup, SandboxMap, SoundLoop, Volume, VolumeKind, PICKUP_RESPAWN,
};
use bevy::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Marker {
    Objective(Objective),
    Pickup(Pickup),
    Volume(Volume),
    Light(Light),
    Effect(Effect),
    Sound(SoundLoop),
}

/// What the Gameplay panel places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    Objective(ObjectiveKind),
    Pickup,
    Volume(VolumeKind),
    Light,
    Effect,
    Sound,
}

/// The pickups' weapon list: MW2's guns by their script names.
pub(crate) const PICKUP_WEAPONS: &[&str] = &[
    "m4_mp", "ak47_mp", "scar_mp", "fal_mp", "acr_mp", "famas_mp", "tavor_mp", "fn2000_mp",
    "masada_mp", "m16_mp", "mp5k_mp", "ump45_mp", "p90_mp", "kriss_mp", "uzi_mp", "sa80_mp",
    "rpd_mp", "aug_mp", "mg4_mp", "m240_mp", "cheytac_mp", "barrett_mp", "wa2000_mp",
    "m21_mp", "spas12_mp", "aa12_mp", "striker_mp", "ranger_mp", "m1014_mp", "model1887_mp",
    "rpg_mp", "at4_mp", "javelin_mp", "stinger_mp", "m79_mp", "deserteagle_mp", "usp_mp",
    "beretta_mp", "coltanaconda_mp", "glock_mp", "tmp_mp", "pp2000_mp", "beretta393_mp",
    "riotshield_mp",
];

/// A jump pad's default launch: straight up, about three storeys.
pub(crate) const PUSH_UP: f32 = 900.0;
/// A new volume's size.
const VOLUME_SIZE: [f32; 3] = [128.0, 128.0, 96.0];

impl MarkerKind {
    /// By the name `editor place` takes.
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "flag" => Self::Objective(ObjectiveKind::Flag),
            "ctfallies" => Self::Objective(ObjectiveKind::CtfAllies),
            "ctfaxis" => Self::Objective(ObjectiveKind::CtfAxis),
            "hq" => Self::Objective(ObjectiveKind::HqRadio),
            "site" => Self::Objective(ObjectiveKind::BombSite),
            "bomb" => Self::Objective(ObjectiveKind::Bomb),
            "pickup" => Self::Pickup,
            "kill" => Self::Volume(VolumeKind::Kill),
            "hurt" => Self::Volume(VolumeKind::Hurt),
            "teleport" => Self::Volume(VolumeKind::Teleport),
            "pad" => Self::Volume(VolumeKind::Push),
            "trigger" => Self::Volume(VolumeKind::Trigger),
            "botlink" => Self::Volume(VolumeKind::BotLink),
            "button" => Self::Volume(VolumeKind::Button),
            "botavoid" => Self::Volume(VolumeKind::BotAvoid),
            "light" => Self::Light,
            "effect" => Self::Effect,
            "sound" => Self::Sound,
            _ => return None,
        })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Objective(kind) => kind.label(),
            Self::Pickup => "Weapon pickup",
            Self::Volume(kind) => kind.label(),
            Self::Light => "Light",
            Self::Effect => "Effect",
            Self::Sound => "Sound",
        }
    }

    /// A new marker of this kind standing at `at`.
    pub(crate) fn make(self, at: Vec3, yaw: f32, weapon: &str) -> Marker {
        let origin = at.to_array();
        match self {
            Self::Objective(kind) => Marker::Objective(Objective { kind, origin, label: String::new(), yaw, group: String::new() }),
            Self::Pickup => Marker::Pickup(Pickup {
                weapon: weapon.to_owned(),
                origin: [origin[0], origin[1], origin[2] + 8.0],
                yaw,
                respawn: PICKUP_RESPAWN,
                group: String::new(),
            }),
            Self::Volume(kind) => {
                let half = [VOLUME_SIZE[0] * 0.5, VOLUME_SIZE[1] * 0.5];
                let min = [origin[0] - half[0], origin[1] - half[1], origin[2]];
                let max = [origin[0] + half[0], origin[1] + half[1], origin[2] + VOLUME_SIZE[2]];
                let to = match kind {
                    VolumeKind::Kill | VolumeKind::Trigger | VolumeKind::BotAvoid | VolumeKind::Button | VolumeKind::Hurt => None,
                    // Somewhere to fix in the inspector: just past it.
                    VolumeKind::Teleport => Some([origin[0] + 512.0, origin[1], origin[2] + 8.0]),
                    VolumeKind::BotLink => Some([origin[0] + 256.0, origin[1], origin[2]]),
                    VolumeKind::Push => Some([0.0, 0.0, PUSH_UP]),
                };
                Marker::Volume(Volume { kind, min, max, to, yaw, ..Default::default() })
            }
            // Head height off the floor clicked.
            Self::Light => Marker::Light(Light::new([origin[0], origin[1], origin[2] + 96.0])),
            Self::Effect => Marker::Effect(Effect { fx: weapon.to_owned(), origin, angles: [-90.0, 0.0, 0.0], group: String::new() }),
            Self::Sound => Marker::Sound(SoundLoop { alias: weapon.to_owned(), origin: [origin[0], origin[1], origin[2] + 32.0], group: String::new() }),
        }
    }
}

impl Marker {
    /// Where it stands: a volume's bottom centre.
    pub(crate) fn origin(&self) -> Vec3 {
        match self {
            Self::Objective(o) => Vec3::from_array(o.origin),
            Self::Pickup(p) => Vec3::from_array(p.origin),
            Self::Volume(v) => Vec3::new((v.min[0] + v.max[0]) * 0.5, (v.min[1] + v.max[1]) * 0.5, v.min[2]),
            Self::Light(l) => Vec3::from_array(l.origin),
            Self::Effect(e) => Vec3::from_array(e.origin),
            Self::Sound(s) => Vec3::from_array(s.origin),
        }
    }

    pub(crate) fn shift(&mut self, offset: Vec3) {
        let add = |p: &mut [f32; 3]| (0..3).for_each(|a| p[a] += offset[a]);
        match self {
            Self::Objective(o) => add(&mut o.origin),
            Self::Pickup(p) => add(&mut p.origin),
            Self::Volume(v) => {
                add(&mut v.min);
                add(&mut v.max);
            }
            Self::Light(l) => add(&mut l.origin),
            Self::Effect(e) => add(&mut e.origin),
            Self::Sound(s) => add(&mut s.origin),
        }
    }

    pub(crate) fn group(&self) -> &str {
        match self {
            Self::Objective(o) => &o.group,
            Self::Pickup(p) => &p.group,
            Self::Volume(v) => &v.group,
            Self::Light(l) => &l.group,
            Self::Effect(e) => &e.group,
            Self::Sound(s) => &s.group,
        }
    }

    pub(crate) fn set_group(&mut self, name: &str) {
        let g = match self {
            Self::Objective(o) => &mut o.group,
            Self::Pickup(p) => &mut p.group,
            Self::Volume(v) => &mut v.group,
            Self::Light(l) => &mut l.group,
            Self::Effect(e) => &mut e.group,
            Self::Sound(s) => &mut s.group,
        };
        *g = name.to_owned();
    }

    pub(crate) fn yaw(&self) -> f32 {
        match self {
            Self::Objective(o) => o.yaw,
            Self::Pickup(p) => p.yaw,
            Self::Volume(v) => v.yaw,
            Self::Light(_) | Self::Sound(_) => 0.0,
            Self::Effect(e) => e.angles[1],
        }
    }

    pub(crate) fn set_yaw(&mut self, yaw: f32) {
        let yaw = yaw.rem_euclid(360.0);
        match self {
            Self::Objective(o) => o.yaw = yaw,
            Self::Pickup(p) => p.yaw = yaw,
            Self::Volume(v) => v.yaw = yaw,
            Self::Light(_) | Self::Sound(_) => {}
            Self::Effect(e) => e.angles[1] = yaw,
        }
    }

    /// Its box, for picking and outlines.
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        match self {
            Self::Volume(v) => (
                Vec3::from_array(std::array::from_fn(|a| v.min[a].min(v.max[a]))),
                Vec3::from_array(std::array::from_fn(|a| v.min[a].max(v.max[a]))),
            ),
            Self::Objective(o) => {
                let (r, h) = match o.kind {
                    ObjectiveKind::Flag => (32.0, 96.0),
                    ObjectiveKind::BombSite => (24.0, 40.0),
                    ObjectiveKind::Bomb => (12.0, 12.0),
                    ObjectiveKind::CtfAllies | ObjectiveKind::CtfAxis => (32.0, 96.0),
                    ObjectiveKind::HqRadio => (128.0, 128.0),
                };
                let p = Vec3::from_array(o.origin);
                (p - Vec3::new(r, r, 0.0), p + Vec3::new(r, r, h))
            }
            Self::Pickup(p) => {
                let p = Vec3::from_array(p.origin);
                (p - Vec3::new(20.0, 20.0, 4.0), p + Vec3::new(20.0, 20.0, 12.0))
            }
            Self::Light(l) => {
                let p = Vec3::from_array(l.origin);
                (p - Vec3::splat(10.0), p + Vec3::splat(10.0))
            }
            Self::Effect(e) => {
                let p = Vec3::from_array(e.origin);
                (p - Vec3::splat(12.0), p + Vec3::splat(12.0))
            }
            Self::Sound(s) => {
                let p = Vec3::from_array(s.origin);
                (p - Vec3::splat(10.0), p + Vec3::splat(10.0))
            }
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::Objective(o) if o.label.is_empty() => o.kind.label().to_owned(),
            Self::Objective(o) => format!("{} {}", o.kind.label(), o.label.to_ascii_uppercase()),
            Self::Pickup(p) => format!("Pickup: {}", p.weapon.trim_end_matches("_mp")),
            Self::Volume(v) => v.kind.label().to_owned(),
            Self::Light(l) => format!("Light ({:.0} units)", l.radius),
            Self::Effect(e) => format!("Effect: {}", if e.fx.is_empty() { "(none)" } else { &e.fx }),
            Self::Sound(s) => format!("Sound: {}", if s.alias.is_empty() { "(none)" } else { &s.alias }),
        }
    }

    pub(crate) fn colour(&self) -> Color {
        match self {
            Self::Objective(o) => match o.kind {
                ObjectiveKind::Flag => Color::srgb(0.3, 0.8, 1.0),
                ObjectiveKind::BombSite => Color::srgb(1.0, 0.55, 0.15),
                ObjectiveKind::Bomb => Color::srgb(1.0, 0.85, 0.2),
                ObjectiveKind::CtfAllies => Color::srgb(0.3, 0.55, 1.0),
                ObjectiveKind::CtfAxis => Color::srgb(1.0, 0.3, 0.3),
                ObjectiveKind::HqRadio => Color::srgb(0.4, 1.0, 0.5),
            },
            Self::Pickup(_) => Color::srgb(0.6, 1.0, 0.4),
            Self::Volume(v) => match v.kind {
                VolumeKind::Kill => Color::srgb(1.0, 0.2, 0.2),
                VolumeKind::Hurt => Color::srgb(1.0, 0.55, 0.15),
                VolumeKind::Teleport => Color::srgb(0.75, 0.4, 1.0),
                VolumeKind::Push => Color::srgb(0.3, 1.0, 0.8),
                VolumeKind::Trigger => Color::srgb(1.0, 0.9, 0.3),
                VolumeKind::BotLink => Color::srgb(0.4, 0.6, 1.0),
                VolumeKind::BotAvoid => Color::srgb(1.0, 0.45, 0.1),
                VolumeKind::Button => Color::srgb(0.95, 0.5, 1.0),
            },
            Self::Light(l) => Color::srgb(l.colour[0].max(0.3), l.colour[1].max(0.3), l.colour[2].max(0.3)),
            Self::Effect(_) => Color::srgb(1.0, 0.5, 0.9),
            Self::Sound(_) => Color::srgb(0.5, 0.9, 1.0),
        }
    }
}

/// The map's pieces in the editor's order: objectives, pickups, volumes.
pub(crate) fn from_map(map: &SandboxMap) -> Vec<Marker> {
    map.objectives
        .iter()
        .cloned()
        .map(Marker::Objective)
        .chain(map.pickups.iter().cloned().map(Marker::Pickup))
        .chain(map.volumes.iter().cloned().map(Marker::Volume))
        .chain(map.lights.iter().cloned().map(Marker::Light))
        .chain(map.effects.iter().cloned().map(Marker::Effect))
        .chain(map.sounds.iter().cloned().map(Marker::Sound))
        .collect()
}

/// Writes `markers` into the map's lists.
pub(crate) fn into_map(markers: &[Marker], map: &mut SandboxMap) {
    map.objectives.clear();
    map.pickups.clear();
    map.volumes.clear();
    map.lights.clear();
    map.effects.clear();
    map.sounds.clear();
    let tenth = |p: [f32; 3]| p.map(|v| (v * 10.0).round() / 10.0);
    for marker in markers {
        match marker.clone() {
            Marker::Objective(mut o) => {
                o.origin = tenth(o.origin);
                map.objectives.push(o);
            }
            Marker::Pickup(mut p) => {
                p.origin = tenth(p.origin);
                map.pickups.push(p);
            }
            Marker::Volume(mut v) => {
                v.min = tenth(v.min);
                v.max = tenth(v.max);
                v.to = v.to.map(tenth);
                map.volumes.push(v);
            }
            Marker::Light(mut l) => {
                l.origin = tenth(l.origin);
                map.lights.push(l);
            }
            Marker::Effect(mut e) => {
                e.origin = tenth(e.origin);
                map.effects.push(e);
            }
            Marker::Sound(mut snd) => {
                snd.origin = tenth(snd.origin);
                map.sounds.push(snd);
            }
        }
    }
}

/// What the map's objectives let it be played as, for the Gameplay panel.
pub(crate) fn modes_line(markers: &[Marker]) -> String {
    let count = |want: ObjectiveKind| {
        markers.iter().filter(|m| matches!(m, Marker::Objective(o) if o.kind == want)).count()
    };
    let (flags, sites, bombs) = (count(ObjectiveKind::Flag), count(ObjectiveKind::BombSite), count(ObjectiveKind::Bomb));
    let mut modes = vec!["Sandbox", "Free-for-all", "Team Deathmatch"];
    let mut missing = Vec::new();
    if flags >= 2 {
        modes.push("Domination");
    } else {
        missing.push("Domination needs 2 or more flags");
    }
    if sites == 2 {
        modes.push("Demolition");
        if bombs > 0 {
            modes.push("Search and Destroy");
        } else {
            missing.push("S&D needs a bomb");
        }
    } else {
        missing.push("Demolition and S&D need exactly 2 bomb sites");
    }
    let mut line = format!("Plays as: {}.", modes.join(", "));
    if !missing.is_empty() {
        line.push_str(&format!(" ({})", missing.join("; ")));
    }
    line
}

/// A light as the renderer draws it. (The pack's colour is red, green,
/// blue, whatever its argument's name says: a red lamp drew blue as BGR.)
pub(crate) fn light_pack(light: &Light) -> lighting_iw4::GfxLightPack {
    let colour = light.colour.map(|c| c.max(0.0) * light.intensity.max(0.0));
    lighting_iw4::r_omni_light_pack(light.origin, light.radius.max(1.0), colour)
}

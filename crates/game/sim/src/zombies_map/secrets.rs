//! What a map hides: its song, voices from radios, Der Riese's fly trap and
//! Ascension's Casimir mechanism.

use super::countdown::{self, Countdown};
use super::lighthouse::{self, Lighthouse};
use super::shrine::Volume;
use super::sundial::{self, Sundial};
use super::{Entity, Motion, Piece, at, piece, text};

/// One thing to find: pressed where it is, or shot at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Find {
    pub at: [f32; 3],
    /// Shot at rather than pressed.
    pub target: Option<Volume>,
    /// Heard once it is found.
    pub sound: String,
    pub needs_power: bool,
}

/// Plays once all its finds are; those in one spot take turns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub finds: Vec<Find>,
    pub sound: String,
    pub lasts_ms: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlyTrap {
    pub panel: Volume,
    pub floats: Vec<Piece>,
    /// Out of sight until the trap is sprung.
    pub hiding: Vec<(Piece, Volume)>,
}

/// A thing that is there only while the quest is on: where, and its yaw.
pub type Stands = ([f32; 3], f32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Casimir {
    pub machine: Stands,
    pub machine_goes: Stands,
    pub monitor: Piece,
    pub console: [f32; 3],
    pub buttons: Vec<Stands>,
    pub plate: [f32; 3],
    pub clock: Stands,
    /// A letter for every way the lander can fly, by its pads.
    pub letters: Vec<(char, Piece)>,
    pub focus: [f32; 3],
    pub lights: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Secrets {
    pub songs: Vec<Song>,
    pub trap: Option<FlyTrap>,
    pub casimir: Option<Casimir>,
    pub lighthouse: Option<Lighthouse>,
    pub sundial: Option<Sundial>,
    pub countdown: Option<Countdown>,
}

impl Secrets {
    /// Whether one of the long ones is here, that wants knives heard.
    pub fn has_quest(&self) -> bool {
        self.lighthouse.is_some() || self.sundial.is_some() || self.countdown.is_some()
    }

    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.songs
            .iter_mut()
            .flat_map(|s| s.finds.iter_mut().filter_map(|f| f.target.as_mut()))
            .chain(self.trap.iter_mut().flat_map(|t| {
                std::iter::once(&mut t.panel).chain(t.hiding.iter_mut().map(|h| &mut h.1))
            }))
            .chain(self.lighthouse.iter_mut().flat_map(|l| l.volumes_mut()))
            .chain(self.sundial.iter_mut().flat_map(|s| s.volumes_mut()))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.trap
            .iter_mut()
            .flat_map(|t| {
                t.floats
                    .iter_mut()
                    .chain(t.hiding.iter_mut().map(|h| &mut h.0))
            })
            .chain(self.casimir.iter_mut().flat_map(|c| {
                std::iter::once(&mut c.monitor).chain(c.letters.iter_mut().map(|l| &mut l.1))
            }))
            .chain(self.lighthouse.iter_mut().flat_map(|l| l.pieces_mut()))
            .chain(self.sundial.iter_mut().flat_map(|s| s.pieces_mut()))
            .chain(self.countdown.iter_mut().flat_map(|c| c.pieces_mut()))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Secrets {
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let volume = |e: &Entity<'a>| Volume {
        brush: still(e),
        bounds: None,
    };
    let press = |e: &Entity<'a>, sound: &str| Find {
        at: at(e, "origin"),
        sound: sound.to_owned(),
        ..Find::default()
    };
    let named = |names: &[&str], sound: &str| -> Vec<Find> {
        names
            .iter()
            .flat_map(|n| of(n))
            .map(|e| press(e, sound))
            .collect()
    };
    let mut out = Secrets::default();
    let mut song = |finds: Vec<Find>, sound: &str, lasts_ms: i32| {
        if !finds.is_empty() {
            out.songs.push(Song {
                finds,
                sound: sound.to_owned(),
                lasts_ms,
            });
        }
    };

    const FOUND: &str = "zmb_meteor_activate";
    song(
        named(&["meteor_egg_trigger", "mus_teddybear"], FOUND),
        "mus_egg",
        270_000,
    );
    song(named(&["mus_easteregg"], FOUND), "mus_egg", 420_000);
    song(
        named(&["secret_phone_trig"], "zmb_egg_phone_activate"),
        "mus_egg_mature",
        256_000,
    );
    song(
        named(&["meteor_one", "meteor_two", "meteor_three"], FOUND),
        "mus_factory_egg",
        240_000,
    );
    // Shot, all three.
    let barrels = of("evt_egg_killme")
        .into_iter()
        .map(|e| Find {
            target: Some(volume(e)),
            ..Find::default()
        })
        .collect();
    song(barrels, "mus_prototype_egg", 245_000);
    if let Some(e) = of("toilet").first() {
        // Verruckt's is flushed three times; Shi No Numa's telephone is
        // picked up and then dials 115.
        if of("dentist_chair").is_empty() {
            let dial = ["phone_dialtone", "dial_9", "dial_1", "dial_1", "riiing"];
            song(
                dial.iter().map(|s| press(e, s)).collect(),
                "mus_sumpf_egg",
                240_000,
            );
        } else {
            song(vec![press(e, "toilet_flush"); 3], "mus_asylum_egg", 245_000);
        }
    }
    // Voices and small tunes: one find each, heard there.
    for i in 0..8 {
        let name = format!("radio_egg_{i}");
        for e in of(&name) {
            song(vec![press(e, &format!("vox_{name}"))], "", 0);
        }
    }
    for e in of("egg_radios") {
        song(vec![press(e, text(e, "script_string"))], "", 0);
    }
    for e in of("8bitsongs") {
        let find = Find {
            needs_power: true,
            ..press(e, text(e, "script_string"))
        };
        song(vec![find], "", 0);
    }

    out.lighthouse = lighthouse::read(of);
    out.sundial = sundial::read(of);
    out.countdown = countdown::read(of);
    let first = |name: &str| of(name).first().copied();
    out.trap = first("trig_ee_flytrap").map(|panel| FlyTrap {
        panel: volume(panel),
        floats: of("ee_floaty_stuff").into_iter().map(still).collect(),
        hiding: ["ee_exp_monkey", "ee_bowie_bear", "ee_perk_bear"]
            .iter()
            .filter_map(|n| Some((still(first(n)?), volume(first(&format!("trig_{n}"))?))))
            .collect(),
    });
    let stands = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles")[1]);
    out.casimir = (|| {
        Some(Casimir {
            machine: stands(first("teleport_target_start")?),
            machine_goes: stands(first("teleport_target_end")?),
            monitor: still(first("casimir_monitor")?),
            console: at(first("casimir_monitor_struct")?, "origin"),
            buttons: of("sync_switch_start").into_iter().map(stands).collect(),
            plate: at(first("pressure_pad")?, "origin"),
            clock: stands(first("pressure_timer")?),
            letters: "aehilmnrstuy"
                .chars()
                .filter_map(|c| Some((c, still(first(&format!("letter_{c}"))?))))
                .collect(),
            focus: at(first("weapon_combo_spot")?, "origin"),
            lights: (1..=4)
                .filter_map(|i| Some(at(first(&format!("casimir_light_{i}"))?, "origin")))
                .collect(),
        })
    })();
    out
}

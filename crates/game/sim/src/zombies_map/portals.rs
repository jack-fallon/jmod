//! Origins' way to its staffs: the gramophone's four portals and the crypt
//! it opens, the spots to dig, and the plane that carries a part.

use super::{Door, Entity, Motion, Piece, at, piece, text};

/// Somewhere to stand, and which way to look.
pub type Stand = ([f32; 3], f32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portal {
    /// The way in, the gramophone's place, and where one comes out.
    pub middle: Stand,
    pub plays: Stand,
    pub there: Vec<Stand>,
    /// In the Crazy Place: where the way back is asked for, and is.
    pub asks: [f32; 3],
    pub way_back: Stand,
    pub home: Vec<Stand>,
    /// What its gem lies on.
    pub plinth: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portals {
    /// Fire, wind, lightning and ice.
    pub portals: Vec<Portal>,
    /// The gramophone's place at the crypt.
    pub crypt: Stand,
    /// What has been between places while the portal took them.
    pub between: Vec<Stand>,
    /// Shovels, by the part of the map they lie in.
    pub shovels: Vec<Vec<Stand>>,
    /// Where there is something to dig for, and whether from the start.
    pub mounds: Vec<(Stand, bool)>,
    /// Round and round over the field.
    pub flight: Vec<[f32; 3]>,
}

/// Doors nobody pays for: the crypt's, and the one that only says the Crazy
/// Place has been found.
pub const CRYPT: &str = "chamber_entrance";
pub const CRAZY: &str = "the crazy place";

const NAMES: [[&str; 3]; 4] = [
    [
        "fire_teleport_player",
        "fire_teleport_return",
        "portal_exit_fire",
    ],
    [
        "air_teleport_player",
        "air_teleport_return",
        "portal_exit_air",
    ],
    [
        "electric_teleport_player",
        "elec_teleport_return",
        "portal_exit_electric",
    ],
    [
        "water_teleport_player",
        "ice_teleport_return",
        "portal_exit_ice",
    ],
];

fn stand(e: &Entity<'_>) -> Stand {
    (at(e, "origin"), at(e, "angles")[1])
}

pub(super) fn doors<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Vec<Door> {
    let Some(stairs) = of(CRYPT).first().copied() else {
        return Vec::new();
    };
    let door = |target: &str, flag: &str, pieces| Door {
        target: target.to_owned(),
        flag: flag.to_owned(),
        triggers: Vec::new(),
        cost: 0,
        electric: false,
        local: false,
        debris: false,
        pieces,
        lasts_ms: Some(10_000),
    };
    let mut pieces = vec![piece(stairs, Motion::Slide([0.0, 0.0, -260.0]))];
    for (name, motion) in [
        ("junk_nml_chamber", Motion::Lift),
        ("junk_nml_chamber_clip", Motion::Vanish),
    ] {
        let all = of(name);
        let stands = all
            .iter()
            .filter(|e| matches!(text(e, "classname"), "script_brushmodel" | "script_model"));
        pieces.extend(stands.map(|e| piece(e, motion)));
    }
    vec![
        door(CRYPT, "activate_zone_crypt", pieces),
        door(CRAZY, "activate_zone_chamber", Vec::new()),
    ]
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Portals> {
    let stands = |name: &str| -> Vec<Stand> { of(name).iter().map(|e| stand(e)).collect() };
    let numbered = |name: &str, n: usize| {
        let all = of(name);
        let found = all.iter().find(|e| text(e, "script_int") == n.to_string());
        found.map(|e| stand(e))
    };
    let portals = NAMES.iter().enumerate().map(|(i, [there, home, back])| {
        let n = i + 1;
        Some(Portal {
            middle: numbered("trigger_teleport_pad", n)?,
            plays: numbered("stargate_gramophone_pos", n)?,
            there: stands(there),
            asks: stands(&format!("chamber_exit_trigger_{n}")).first()?.0,
            way_back: *stands(back).first()?,
            home: stands(home),
            plinth: of(&format!("crystal_plinth{n}"))
                .first()
                .map(|e| piece(e, Motion::Vanish)),
        })
    });
    let portals = portals.collect::<Option<Vec<_>>>()?;
    let mut shovels: Vec<(String, Vec<Stand>)> = Vec::new();
    for e in of("shovel_location") {
        let place = text(e, "script_noteworthy");
        match shovels.iter_mut().find(|(name, _)| name == place) {
            Some((_, all)) => all.push(stand(e)),
            None => shovels.push((place.to_owned(), vec![stand(e)])),
        }
    }
    let mut flight = Vec::new();
    let mut next = "biplane_loop".to_owned();
    while let Some(e) = of(&next).first() {
        flight.push(at(e, "origin"));
        next = text(e, "target").to_owned();
        if next == "biplane_loop" || flight.len() > 100 {
            break;
        }
    }
    Some(Portals {
        portals,
        crypt: *stands("chamber_entrance_position").first()?,
        between: (0..4)
            .flat_map(|i| stands(&format!("teleport_room_{i}")))
            .collect(),
        shovels: shovels.into_iter().map(|(_, all)| all).collect(),
        mounds: of("dig_spot")
            .iter()
            .map(|e| (stand(e), text(e, "script_noteworthy") == "initial_spot"))
            .collect(),
        flight,
    })
}

impl Portals {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.portals.iter_mut().flat_map(|p| &mut p.plinth)
    }
}

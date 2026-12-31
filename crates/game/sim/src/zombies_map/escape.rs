//! Mob of the Dead's way off the island: the warden's key and what it
//! unlocks, the parts of the plane, its flight, and the bridge it ends at.

use super::{Entity, Motion, Piece, Track, at, piece, shrine::Volume, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyDoor {
    pub origin: [f32; 3],
    pub lock: Option<Piece>,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Escape {
    /// Where the key comes down, west and east.
    pub key: Vec<[f32; 3]>,
    /// The key that hangs in the east whichever has it.
    pub decoy: Option<Piece>,
    pub doors: Vec<KeyDoor>,
    /// The gate behind the fourth door, which a ghost swaps with it.
    pub gate: Option<Piece>,
    pub dryer: [f32; 3],
    pub dryer_clip: Option<Piece>,
    /// The fence outside the warden's office, live until its generators stop.
    pub fence: Volume,
    /// Each tube's ten digits, and each clue's.
    pub tubes: Vec<Vec<Piece>>,
    pub clues: Vec<Vec<Piece>>,
    pub elevator: Option<Piece>,
    pub elevator_shut: Vec<Piece>,
    /// The plane without its parts, and with them.
    pub bare: Option<Piece>,
    pub plane: Option<Piece>,
    /// One that hangs over the bridge from the start.
    pub falling: Option<Piece>,
    pub board: [f32; 3],
    pub climb: Track,
    pub approach: Track,
    pub crash: Vec<[f32; 3]>,
    pub lands: Vec<([f32; 3], f32)>,
    pub chairs: Vec<([f32; 3], Piece)>,
}

impl Escape {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        Some(&mut self.fence).into_iter()
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let doors = self
            .doors
            .iter_mut()
            .flat_map(|d| d.lock.iter_mut().chain(&mut d.pieces));
        doors
            .chain(&mut self.decoy)
            .chain(&mut self.gate)
            .chain(&mut self.dryer_clip)
            .chain(self.tubes.iter_mut().flatten())
            .chain(self.clues.iter_mut().flatten())
            .chain(&mut self.elevator)
            .chain(&mut self.elevator_shut)
            .chain(&mut self.bare)
            .chain(&mut self.plane)
            .chain(&mut self.falling)
            .chain(self.chairs.iter_mut().map(|c| &mut c.1))
    }
}

/// How the gates by the docks slide.
const GATE: Motion = Motion::Slide([-16.0, 80.0, 0.0]);

/// What each of the key's doors moves, in the order the map counts them.
const DOORS: [&[(&str, Motion)]; 5] = [
    &[("shower_key_door", Motion::Slide([80.0, 0.0, 0.0]))],
    &[
        (
            "admin_powerhouse_puzzle_door",
            Motion::Turn([0.0, 90.0, 0.0]),
        ),
        ("admin_powerhouse_puzzle_door_clip", Motion::Vanish),
    ],
    &[
        ("nixie_door_left", Motion::Turn([0.0, -165.0, 0.0])),
        ("nixie_door_right", Motion::Turn([0.0, 165.0, 0.0])),
        ("nixie_tube_weaponclip", Motion::Vanish),
    ],
    &[("cable_puzzle_gate_01", GATE)],
    &[
        ("infirmary_case_door_left", Motion::Turn([0.0, -165.0, 0.0])),
        ("infirmary_case_door_right", Motion::Turn([0.0, 165.0, 0.0])),
        ("fake_veh_t6_dlc_zombie_part_control", Motion::Vanish),
    ],
];

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
) -> Option<Escape> {
    let spot = |name: &str| of(name).first().map(|e| at(e, "origin"));
    let moves = |name: &str, motion: Motion| {
        let found: Vec<Piece> = of(name).iter().map(|e| piece(e, motion)).collect();
        found
    };
    let one = |name: &str| moves(name, Motion::Vanish).into_iter().next();
    let digits = |key: &'static str, name: String| -> Vec<Piece> {
        let digit = |d: usize| {
            let name = format!("{name}_{d}");
            let found = all.iter().find(|e| text(e, key) == name);
            found.map(|e| piece(e, Motion::Vanish))
        };
        (0..10).filter_map(digit).collect()
    };
    let path = |start: &str| -> Track {
        let mut out = Track::new();
        let mut next = start.to_owned();
        while let Some(node) = of(&next).first().copied().filter(|_| out.len() < 32) {
            let miles: f32 = text(node, "speed").parse().unwrap_or(40.0);
            out.push((at(node, "origin"), miles * 17.6));
            next = text(node, "target").to_owned();
        }
        out
    };
    let plane = one("plane_craftable")?;
    let doors = DOORS.iter().enumerate().map(|(i, pieces)| KeyDoor {
        origin: spot(&format!("key_door_{}_trigger", i + 1)).unwrap_or_default(),
        lock: one(&format!("masterkey_lock_{}", i + 1)),
        pieces: pieces
            .iter()
            .flat_map(|(name, m)| moves(name, *m))
            .collect(),
    });
    Some(Escape {
        key: ["west", "east"]
            .iter()
            .filter_map(|side| spot(&format!("master_key_{side}_origin")))
            .collect(),
        decoy: one("master_key_attachment"),
        doors: doors.collect(),
        gate: moves("cable_puzzle_gate_02", GATE).into_iter().next(),
        dryer: spot("dryer_trigger").unwrap_or_default(),
        dryer_clip: one("dryer_playerclip"),
        fence: of("warden_fence_damage")
            .first()
            .map(|e| Volume {
                brush: piece(e, Motion::Vanish),
                bounds: None,
            })
            .unwrap_or_default(),
        tubes: (1..=3)
            .map(|i| digits("targetname", format!("nixie_tube_{i}")))
            .collect(),
        clues: (1..=3)
            .map(|i| digits("script_noteworthy", format!("nixie_clue_{i}")))
            .collect(),
        elevator: one("citadel_elevator"),
        elevator_shut: [
            ("elevator_bottom_gate_l", Motion::Turn([0.0, -90.0, 0.0])),
            ("elevator_bottom_gate_r", Motion::Turn([0.0, 90.0, 0.0])),
            ("elevator_door_playerclip", Motion::Vanish),
        ]
        .iter()
        .flat_map(|(name, motion)| moves(name, *motion))
        .collect(),
        bare: one("plane_bare"),
        plane: Some(plane),
        falling: one("plane_about_to_crash"),
        board: spot("plane_fly_trigger").unwrap_or_default(),
        climb: path("zombie_plane_flight_path"),
        approach: path("zombie_plane_bridge_approach"),
        crash: [
            "plane_about_to_crash_point_1",
            "plane_about_to_crash_point_2",
        ]
        .iter()
        .filter_map(|name| spot(name))
        .collect(),
        lands: (1..=5)
            .filter_map(|i| {
                let all = of(&format!("nml_telepoint_{i}"));
                all.first().map(|e| (at(e, "origin"), at(e, "angles")[1]))
            })
            .collect(),
        chairs: (1..=4)
            .filter_map(|i| {
                Some((
                    spot(&format!("trigger_electric_chair_{i}"))?,
                    one(&format!("electric_chair_{i}"))?,
                ))
            })
            .collect(),
    })
}

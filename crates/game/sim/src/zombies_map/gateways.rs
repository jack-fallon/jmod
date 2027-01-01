//! Five's portals, and the switches that send them to the Pack-a-Punch.

use super::{Door, Entity, Motion, Piece, Spot, at, piece, text};

/// A portal: whoever steps in comes out of another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gateway {
    /// The brush stepped into, and its corners once the collision is known.
    pub mouth: Piece,
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// Where one coming out stands.
    pub lands: Spot,
    /// The zone it is in.
    pub zone: String,
    /// It only leads to the top or the war room.
    pub short: bool,
}

/// A switch of the war room: handle and bulb.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlertSwitch {
    pub origin: [f32; 3],
    pub handle: Option<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gateways {
    pub all: Vec<Gateway>,
    pub switches: Vec<AlertSwitch>,
    /// The wall the Pack-a-Punch hides behind turns about this point.
    pub pivot: [f32; 3],
    pub wall: Vec<Piece>,
    /// The way out of its room.
    pub way_out: Option<usize>,
    pub thief: Option<ThiefWay>,
}

/// What the thief needs to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThiefWay {
    /// Where he comes in, and gets away.
    pub enters: Spot,
    /// Where he leaves those he has robbed.
    pub leaves_them: Spot,
    pub alarms: Vec<[f32; 3]>,
}

/// The zone the switches send everyone to.
pub const PACK_ZONE: &str = "conference_level2";

const SHUTTERS: [(&str, [f32; 3]); 6] = [
    ("yellow_conf_screen", [0.0, 0.0, 116.0]),
    ("power_room_screen", [0.0, 0.0, 116.0]),
    ("jfk_room_screen", [0.0, 0.0, 150.0]),
    ("war_room_screen_north", [0.0, 0.0, -122.0]),
    ("war_room_screen_south", [0.0, 0.0, -120.0]),
    ("war_room_screen_ramp", [0.0, 46.0, 0.0]),
];

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &mut Vec<Door>,
) -> Option<Gateways> {
    let mouths = of("portal_trigs");
    if mouths.is_empty() {
        return None;
    }
    let mut out = Gateways::default();
    let spot = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles")[1]);
    let robbed = mouths
        .iter()
        .flat_map(|e| of(text(e, "target")))
        .find(|s| text(s, "script_string") == "thief_player_pos");
    out.thief = of("thief_start").first().map(|e| ThiefWay {
        enters: spot(e),
        leaves_them: robbed.map_or(spot(e), |s| spot(s)),
        alarms: of("defcon_alarms")
            .iter()
            .map(|e| at(e, "origin"))
            .collect(),
    });
    for e in mouths {
        let lands = of(text(e, "target"))
            .into_iter()
            .find(|s| text(s, "script_noteworthy") == "player_pos")
            .map_or((at(e, "origin"), 0.0), |s| {
                (at(s, "origin"), at(s, "angles")[1])
            });
        out.all.push(Gateway {
            mouth: piece(e, Motion::Vanish),
            bounds: None,
            lands,
            zone: text(e, "script_noteworthy").to_owned(),
            short: text(e, "script_string") == "power_room_portal",
        });
    }
    for e in of("punch_switch") {
        let handle = of(text(e, "target"))
            .into_iter()
            .find(|p| text(p, "script_noteworthy") == "defcon_handle");
        out.switches.push(AlertSwitch {
            origin: at(e, "origin"),
            handle: handle.map(|h| piece(h, Motion::Turn([180.0, 0.0, 0.0]))),
        });
    }
    if let Some(wall) = of("pack_hideaway").first() {
        out.pivot = at(wall, "origin");
        out.wall.push(piece(wall, Motion::Vanish));
        let machine = of("zombie_vending_upgrade")
            .first()
            .map_or("", |t| text(t, "target"));
        let sign = of(machine).first().map_or("", |m| text(m, "target"));
        for name in [text(wall, "target"), machine, sign] {
            out.wall.extend(
                of(name)
                    .iter()
                    .filter(|p| {
                        matches!(text(p, "classname"), "script_model" | "script_brushmodel")
                    })
                    .map(|p| piece(p, Motion::Vanish)),
            );
        }
    }
    // The shutters before the portals, up or down once there is power.
    let shutters: Vec<Piece> = SHUTTERS
        .iter()
        .flat_map(|(name, by)| {
            of(name)
                .into_iter()
                .map(|e| piece(e, Motion::Slide(*by)))
                .collect::<Vec<_>>()
        })
        .collect();
    if !shutters.is_empty() {
        doors.push(Door {
            target: "portal_shutters".to_owned(),
            electric: true,
            local: false,
            pieces: shutters,
            ..Door::default()
        });
    }
    if let Some(e) = of("pack_room_door").first() {
        out.way_out = Some(doors.len());
        let turned = |p: &Entity<'a>| {
            let (from, to) = (at(p, "angles"), at(p, "script_angles"));
            Motion::Turn(std::array::from_fn(|i| {
                (to[i] - from[i] + 540.0).rem_euclid(360.0) - 180.0
            }))
        };
        doors.push(Door {
            target: "pack_room".to_owned(),
            flag: "war_room_entry".to_owned(),
            pieces: of(text(e, "target"))
                .iter()
                .filter(|p| p.contains_key("script_angles"))
                .map(|p| piece(p, turned(p)))
                .collect(),
            ..Door::default()
        });
    }
    Some(out)
}

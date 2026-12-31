//! What carries players about a Zombies map: lifts and a zip line.

use super::{Door, Entity, Motion, Piece, at, flat2, piece, text, vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiftKind {
    /// Closes its doors on whoever is inside.
    #[default]
    Cab,
    /// An open cage on a rope: riders hang on.
    Zip,
    /// A cable car to walk about in, one of the map's moving floors.
    Deck(u8),
}

/// A door of a lift: open while the cab stands at its end.
#[derive(Clone, Debug, PartialEq)]
pub struct LiftDoor {
    pub piece: Piece,
    /// How far it slides open.
    pub by: [f32; 3],
    /// The end it belongs to, if not both.
    pub end: Option<u8>,
    /// Goes with the cab.
    pub aboard: bool,
}

/// Something that takes players from one end of a path to the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lift {
    pub kind: LiftKind,
    pub cab: Vec<Piece>,
    pub doors: Vec<LiftDoor>,
    /// Steps of the way, from where the map has the cab.
    pub path: Vec<[f32; 3]>,
    pub takes_ms: i32,
    pub rests_ms: i32,
    pub cost: i32,
    pub call_cost: i32,
    /// Set off from here on board, while at the first end.
    pub buy: [f32; 3],
    /// Called from here to each end.
    pub calls: [Option<[f32; 3]>; 2],
    /// Thrown while it is under way, and once before it runs at all.
    pub lever: Option<Piece>,
    /// Whoever is in this brush rides: its middle and half size once the
    /// collision is known.
    pub hold: Piece,
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// Lit while it cannot be used, and while it can.
    pub lights: [Vec<Piece>; 2],
    /// The door it opens on first coming to the far end.
    pub opens: Option<usize>,
}

impl Lift {
    /// How far the cab is from where the map has it, `t` of the way along.
    pub fn along(&self, t: f32) -> [f32; 3] {
        let leg = |i: usize| -> f32 {
            (0..3)
                .map(|a| (self.path[i + 1][a] - self.path[i][a]).powi(2))
                .sum::<f32>()
                .sqrt()
        };
        let legs = self.path.len().saturating_sub(1);
        let mut left = (0..legs).map(leg).sum::<f32>() * t.clamp(0.0, 1.0);
        for i in 0..legs {
            let long = leg(i);
            if left <= long || i + 1 == legs {
                let part = (left / long.max(0.001)).min(1.0);
                return std::array::from_fn(|a| {
                    self.path[i][a] + (self.path[i + 1][a] - self.path[i][a]) * part
                });
            }
            left -= long;
        }
        [0.0; 3]
    }

    pub fn end(&self, end: u8) -> [f32; 3] {
        self.along(f32::from(end))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.cab
            .iter_mut()
            .chain(self.doors.iter_mut().map(|d| &mut d.piece))
            .chain(self.lever.iter_mut())
            .chain(self.lights.iter_mut().flatten())
    }
}

/// The lifts of a map, and the doors that open when one first arrives.
pub(super) fn read<'a>(
    all: &[Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &mut Vec<Door>,
) -> Vec<Lift> {
    let mut out = Vec::new();
    if let Some(cage) = of("zipline").first() {
        out.push(zip_line(cage, of, doors));
    }
    if let Some(car) = of("zipline_gondola").first() {
        out.push(gondola(car, of));
    }
    // Die Rise's way down: a cab that falls, and can be sent for again.
    if let (Some(cab), Some(hold)) = (
        of("elevator_bldg1a_body").first(),
        of("escape_pod_trigger").first(),
    ) {
        let [x, y, z] = at(cab, "origin");
        out.push(Lift {
            cab: vec![piece(cab, Motion::Vanish)],
            path: vec![[0.0; 3], [0.0, 0.0, 1_448.0 - z]],
            takes_ms: 3_000,
            rests_ms: 1_000,
            buy: [x, y, z + 48.0],
            calls: [
                Some([x + 130.0, y, z + 60.0]),
                of("escape_pod_key_console_trigger")
                    .first()
                    .map(|e| at(e, "origin")),
            ],
            hold: piece(hold, Motion::Vanish),
            doors: of("elevator_bldg1a_body_door_clip")
                .iter()
                .map(|e| LiftDoor {
                    piece: piece(e, Motion::Vanish),
                    by: [0.0; 3],
                    end: None,
                    aboard: true,
                })
                .collect(),
            ..Lift::default()
        });
    }
    // Five: down to the war room, and from there to the laboratories.
    for (name, drop, flag) in [
        ("elevator2", 320.0, "war_room_start"),
        ("elevator1", 201.0, "labs_enabled"),
    ] {
        let Some(cab) = of(name).first().copied() else {
            continue;
        };
        let mut lift = Lift {
            cab: vec![piece(cab, Motion::Vanish)],
            path: vec![[0.0; 3], [0.0, 0.0, -drop]],
            takes_ms: 5_000,
            rests_ms: 1_000,
            cost: 250,
            opens: Some(doors.len()),
            ..Lift::default()
        };
        doors.push(Door {
            target: format!("{name}_way"),
            flag: flag.to_owned(),
            ..Door::default()
        });
        let called = |part: &str| part.strip_prefix(name).map(str::to_owned);
        for e in all {
            let Some(part) = called(text(e, "script_noteworthy")) else {
                continue;
            };
            let end = match () {
                () if part.ends_with("_up") => Some(0),
                () if part.ends_with("_down") => Some(1),
                () => None,
            };
            match text(e, "classname") {
                "trigger_use" if part == "_buy" => lift.buy = at(e, "origin"),
                "trigger_use_touch" => {
                    if let Some(end) = end {
                        lift.calls[usize::from(end)] = Some(at(e, "origin"));
                    }
                }
                "script_brushmodel" | "script_model" if part.contains("doors") => {
                    lift.doors.push(LiftDoor {
                        piece: piece(e, Motion::Vanish),
                        by: vec3(text(e, "script_vector")).unwrap_or_default(),
                        end,
                        aboard: !part.contains("outerdoors"),
                    });
                }
                _ => {}
            }
        }
        if let Some(hold) = of(&format!("{name}_up_riders")).first() {
            lift.hold = piece(hold, Motion::Vanish);
        }
        out.push(lift);
    }
    out
}

/// Mob of the Dead's cable car between the roof and the docks. It runs once a
/// ghost has given it power.
fn gondola<'a>(car: &Entity<'a>, of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Lift {
    let start = at(car, "origin");
    let docks = of("gondola_struct_docks").first().map(|e| at(e, "origin"));
    let way = docks.map(|to| std::array::from_fn(|a| to[a] - start[a]));
    let spot = |name: &str, end: &str| {
        let all = of(name);
        let here = all.iter().find(|e| text(e, "script_string") == end);
        here.map(|e| at(e, "origin"))
    };
    let mut doors = Vec::new();
    for (name, far, aboard) in [
        ("gondola_doors", 24.0, true),
        ("gondola_gates", 46.5, true),
        ("gondola_landing_doors", 24.0, false),
        ("gondola_landing_gates", 46.5, false),
    ] {
        for e in of(name) {
            let place = text(e, "script_noteworthy");
            let roof = place.starts_with("roof");
            // Left and right as seen from outside each end.
            let left = place.ends_with("left") == roof;
            doors.push(LiftDoor {
                piece: piece(e, Motion::Vanish),
                by: [if left { far } else { -far }, 0.0, 0.0],
                end: Some(u8::from(!roof)),
                aboard,
            });
        }
    }
    Lift {
        kind: LiftKind::Deck(0),
        cab: of("zipline_gondola")
            .iter()
            .map(|e| piece(e, Motion::Vanish))
            .collect(),
        doors,
        path: vec![[0.0; 3], way.unwrap_or_default()],
        takes_ms: 10_000,
        rests_ms: 10_000,
        cost: 750,
        buy: spot("gondola_move_trigger", "roof").unwrap_or(start),
        calls: ["roof", "docks"].map(|end| spot("gondola_call_trigger", end)),
        hold: of("gondola_ride_trigger")
            .first()
            .map(|e| piece(e, Motion::Vanish))
            .unwrap_or_default(),
        lights: ["gondola_state_light", "gondola_state_green"]
            .map(|name| of(name).iter().map(|e| piece(e, Motion::Vanish)).collect()),
        ..Lift::default()
    }
}

/// Shi No Numa's zip line. Its lever brings the cage over and opens the
/// gate at the other end; from then on it can be ridden or called.
fn zip_line<'a>(
    cage: &Entity<'a>,
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &mut Vec<Door>,
) -> Lift {
    let start = at(cage, "origin");
    let mut path = Vec::new();
    let mut next = "zipline_spline".to_owned();
    while let Some(node) = of(&next).first().filter(|_| path.len() < 100) {
        let to = at(node, "origin");
        path.push(std::array::from_fn(|a| to[a] - start[a]));
        next = text(node, "target").to_owned();
    }
    let parts = ["zip_temp_clip", "zip_handle_box", "zip_handle"];
    let spots: Vec<[f32; 3]> = of("zipline_buy_trigger")
        .iter()
        .map(|e| at(e, "origin"))
        .collect();
    let near = |to: [f32; 3]| {
        spots
            .iter()
            .copied()
            .min_by(|a, b| flat2(*a, to).total_cmp(&flat2(*b, to)))
    };
    let far = near(at(of("zip_lever").first().unwrap_or(&cage), "origin"));
    doors.push(Door {
        target: "zipline_blocker".to_owned(),
        pieces: of("zipline_blocker")
            .iter()
            .map(|e| piece(e, Motion::Turn([0.0, 80.0, 0.0])))
            .collect(),
        ..Door::default()
    });
    // The volume of its riders is the one its main hook names.
    let hook = of(text(cage, "target"))
        .into_iter()
        .find(|e| text(e, "script_noteworthy") == "main_spot");
    let hold = hook.and_then(|e| of(text(e, "target")).first().copied());
    Lift {
        kind: LiftKind::Zip,
        cab: std::iter::once(piece(cage, Motion::Vanish))
            .chain(
                parts
                    .iter()
                    .flat_map(|name| of(name))
                    .map(|e| piece(e, Motion::Vanish)),
            )
            .collect(),
        takes_ms: 4_800,
        rests_ms: 40_000,
        cost: 1_500,
        call_cost: 1_500,
        buy: near(start).unwrap_or(start),
        calls: [None, far],
        lever: of("zip_lever")
            .first()
            .map(|e| piece(e, Motion::Turn([180.0, 0.0, 0.0]))),
        hold: hold.map(|e| piece(e, Motion::Vanish)).unwrap_or_default(),
        opens: Some(doors.len() - 1),
        path,
        ..Lift::default()
    }
}

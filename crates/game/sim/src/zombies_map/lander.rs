//! Ascension's lunar lander, its four pads, and the rocket it unlocks.

use super::{Door, Entity, Motion, Piece, at, piece, text, vec3};

/// Where the lander sets down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LanderPad {
    pub at: [f32; 3],
    /// High above it, and round the rocket on the way there if need be.
    pub hub: [f32; 3],
    pub via: Option<[f32; 3]>,
    /// Called to it from here.
    pub call: [f32; 3],
    /// Where those in its way are put.
    pub aside: [f32; 3],
    pub zone: String,
    /// The halves that close about the lander, and how far each opens.
    pub leaves: Vec<(Piece, [f32; 3])>,
    /// The lid that comes up once it is gone, and how far.
    pub cap: Option<(Piece, [f32; 3])>,
    /// How long the last of the way down takes.
    pub sets_down_ms: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lander {
    /// Its body and legs; the first is what is stood on.
    pub cab: Vec<Piece>,
    pub gates: Vec<Piece>,
    pub pads: Vec<LanderPad>,
    /// The pad all others lead to, where it starts.
    pub hub: usize,
    /// The button that launches the rocket, and the rocket.
    pub launch: [f32; 3],
    pub rocket: Vec<Piece>,
    pub gantry: Vec<Piece>,
    /// The way to the Pack-a-Punch, open once it is gone.
    pub blast_door: usize,
}

impl Lander {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.cab
            .iter_mut()
            .chain(self.gates.iter_mut())
            .chain(self.rocket.iter_mut())
            .chain(self.gantry.iter_mut())
            .chain(self.pads.iter_mut().flat_map(|p| {
                p.leaves
                    .iter_mut()
                    .map(|l| &mut l.0)
                    .chain(p.cap.iter_mut().map(|c| &mut c.0))
            }))
    }
}

/// Its pads, the zone each is in, and how long setting down there takes.
const PADS: [(&str, &str, i32); 4] = [
    ("lander_station5", "centrifuge_zone", 7_000),
    ("lander_station1", "base_entry_zone", 6_000),
    ("lander_station3", "north_catwalk_zone3", 5_000),
    ("lander_station4", "storage_lander_zone", 6_000),
];

pub(super) fn read<'a>(
    all: &[Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &mut Vec<Door>,
) -> Option<Lander> {
    let body = of("lander").first().copied()?;
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let drawn =
        |e: &Entity<'a>| matches!(text(e, "classname"), "script_model" | "script_brushmodel");
    let spot = |name: &str| {
        of(name)
            .into_iter()
            .find(|e| text(e, "classname") == "script_struct")
    };
    let mut out = Lander {
        cab: vec![still(body)],
        ..Lander::default()
    };
    for part in of(text(body, "target")).into_iter().filter(|e| drawn(e)) {
        if text(part, "script_noteworthy").starts_with("zipline_door") {
            out.gates.push(still(part));
            let bars = of(text(part, "target"));
            out.gates.extend(bars.into_iter().map(still));
        } else {
            out.cab.push(still(part));
        }
    }
    for (name, zone, sets_down_ms) in PADS {
        let station = spot(name)?;
        let hub = spot(text(station, "target"))?;
        let call = all.iter().find(|e| {
            text(e, "targetname") == "zip_call_box" && text(e, "script_noteworthy") == name
        })?;
        let aside = of(&format!("{name}_riders"))
            .first()
            .and_then(|e| spot(text(e, "target")))
            .map_or(at(call, "origin"), |e| at(e, "origin"));
        let mut pad = LanderPad {
            at: at(station, "origin"),
            hub: at(hub, "origin"),
            via: spot(text(hub, "target")).map(|e| at(e, "origin")),
            call: at(call, "origin"),
            aside,
            zone: zone.to_owned(),
            sets_down_ms,
            ..LanderPad::default()
        };
        for e in of(text(call, "target")) {
            let Some(apart) = spot(text(e, "target")) else {
                continue;
            };
            let (from, to) = (at(e, "origin"), at(apart, "origin"));
            let by = std::array::from_fn(|i| to[i] - from[i]);
            if text(e, "script_noteworthy") == "shaft_cap" {
                pad.cap = Some((still(e), by));
            } else {
                pad.leaves.push((still(e), by));
            }
        }
        out.pads.push(pad);
    }
    out.launch = of("trig_launch_rocket").first().map(|e| at(e, "origin"))?;
    let rocket = of("zombie_rocket");
    let stages = of("zombie_rocket_parts");
    out.rocket = rocket.into_iter().chain(stages).map(still).collect();
    for (name, by) in [("claw_arm_r", 60.0), ("claw_arm_l", -60.0)] {
        out.gantry.extend(
            of(name)
                .into_iter()
                .map(|e| piece(e, Motion::Turn([0.0, by, 0.0]))),
        );
    }
    out.blast_door = doors.len();
    let halves = ["rocket_room_top_door", "rocket_room_bottom_door"];
    doors.push(Door {
        target: "rocket_room".to_owned(),
        flag: "rocket_group".to_owned(),
        pieces: halves
            .iter()
            .flat_map(|name| of(name))
            .flat_map(|e| std::iter::once(e).chain(of(text(e, "target"))))
            .map(|e| {
                let by = vec3(text(e, "script_vector")).unwrap_or_default();
                piece(e, Motion::Slide(by))
            })
            .collect(),
        lasts_ms: Some(1_500),
        ..Door::default()
    });
    Some(out)
}

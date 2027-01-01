//! TranZit's bus: what it is made of, its way in and its round, and where
//! the dead get in.

use super::{Entity, Motion, Piece, at, piece, text};

/// What a spot of the way asks of whoever drives by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WayNode {
    pub at: [f32; 3],
    /// How far along the way it is.
    pub along: f32,
    /// Miles an hour from here on.
    pub speed: Option<f32>,
    /// Which of the five stops it is.
    pub stop: Option<u8>,
    /// It sounds as if it scrapes past something.
    pub scrapes: bool,
    /// The last of the way before a stop.
    pub arrives: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub nodes: Vec<WayNode>,
    pub long: f32,
    pub round: bool,
}

impl Way {
    /// The spot `along` the way, and the leg that is on.
    pub fn spot(&self, along: f32) -> [f32; 3] {
        let along = if self.round {
            along.rem_euclid(self.long.max(1.0))
        } else {
            along.clamp(0.0, self.long)
        };
        let next = self.nodes.partition_point(|n| n.along <= along);
        let Some(from) = next.checked_sub(1).and_then(|i| self.nodes.get(i)) else {
            return self.nodes.first().map_or([0.0; 3], |n| n.at);
        };
        let Some(to) = self.nodes.get(next) else {
            return from.at;
        };
        let t = (along - from.along) / (to.along - from.along).max(0.001);
        std::array::from_fn(|a| from.at[a] + (to.at[a] - from.at[a]) * t)
    }
}

/// A way in for the dead, as the bus is at rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    pub outside: [f32; 3],
    pub inside: [f32; 3],
    pub door: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bus {
    /// The bus first, then its shape, its driver and what hangs in it.
    pub pieces: Vec<Piece>,
    /// Shut, these keep everyone out.
    pub doors: Vec<Piece>,
    /// On its front once somebody builds it.
    pub plow: Option<Piece>,
    /// The lid of its hatch and what makes that solid, the hatch open, and
    /// the ladder at its back.
    pub hatch: Vec<Piece>,
    pub hatch_open: Option<Piece>,
    pub ladder: Option<Piece>,
    /// The hatch of the diner, and what shuts it until then.
    pub diner: Vec<Piece>,
    pub diner_shut: Option<Piece>,
    pub way_in: Way,
    pub round: Way,
    pub entries: Vec<Entry>,
    /// Doors of the depot: it waits until one is open.
    pub waits_for: Vec<usize>,
    /// Whoever is between these, from its middle, is aboard.
    pub hold: [[f32; 3]; 2],
    /// How far its axles are apart, and the hind one behind its middle.
    pub axles: [f32; 2],
    /// It is Origins' tank.
    pub tank: Option<Tank>,
}

impl Bus {
    pub fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let built = self.plow.iter_mut().chain(&mut self.ladder);
        let hatches = self.hatch.iter_mut().chain(&mut self.hatch_open);
        let diner = self.diner.iter_mut().chain(&mut self.diner_shut);
        let body = self.pieces.iter_mut().chain(&mut self.doors);
        body.chain(built).chain(hatches).chain(diner)
    }
}

/// What a bus does not have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tank {
    /// Where along its round it stops, and the box that calls it to each.
    pub stops: Vec<f32>,
    pub calls: Vec<[f32; 3]>,
    /// What it passes, and where something drops then.
    pub drops: Vec<([f32; 3], [f32; 3])>,
}

fn tank<'a>(all: &'a [Entity<'a>], of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Bus> {
    let bodies = of("tank");
    let body = bodies
        .iter()
        .find(|e| text(e, "classname") == "script_model")?;
    let rest = at(body, "origin");
    let start = of("tank_start");
    let round = way(of, text(start.first()?, "target"));
    let axles = [297.0, 145.0];
    let noted = |name: &str| -> Vec<[f32; 3]> {
        all.iter()
            .filter(|e| text(e, "script_noteworthy") == name)
            .filter(|e| text(e, "classname") == "info_vehicle_node")
            .map(|e| at(e, "origin"))
            .collect()
    };
    let halts = noted("tank_stop");
    let along: Vec<&WayNode> = round
        .nodes
        .iter()
        .filter(|n| halts.contains(&n.at))
        .collect();
    let calls = of("trig_tank_station_call");
    // The one by the church first, where it stands at the start.
    let mut stops: Vec<(f32, [f32; 3])> = along
        .iter()
        .filter_map(|n| {
            let far = |e: &&&Entity<'_>| super::flat2(at(e, "origin"), n.at);
            let call = calls.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
            let back = (n.along - axles[1]).rem_euclid(round.long.max(1.0));
            Some((back, at(call, "origin")))
        })
        .collect();
    let first = at(start.first()?, "origin");
    stops.sort_by(|a, b| super::flat2(a.1, first).total_cmp(&super::flat2(b.1, first)));
    // Up over its tracks.
    let sides = [-64.0, 26.0, 119.0].into_iter();
    let entries = sides.flat_map(|x| {
        [-1.0, 1.0].map(|side| Entry {
            outside: [rest[0] + x, rest[1] + side * 141.0, rest[2]],
            inside: [rest[0] + x, rest[1] + side * 70.0, rest[2] + 96.0],
            door: false,
        })
    });
    let drops = (1..=3).filter_map(|i| {
        let name = format!("tank_powerup_drop_{i}");
        Some((*noted(&name).first()?, at(of(&name).first()?, "origin")))
    });
    Some(Bus {
        pieces: bodies.iter().map(|e| piece(e, Motion::Vanish)).collect(),
        entries: entries.collect(),
        hold: [[-135.0, -112.0, 45.0], [262.0, 112.0, 260.0]],
        axles,
        tank: Some(Tank {
            stops: stops.iter().map(|s| s.0).collect(),
            calls: stops.iter().map(|s| s.1).collect(),
            drops: drops.collect(),
        }),
        round,
        ..Bus::default()
    })
}

pub const STOPS: [&str; 5] = ["depot", "diner", "farm", "power", "town"];
/// The speed it leaves each at.
pub const LEAVES_AT: [f32; 5] = [19.0, 18.0, 26.0, 19.0, 18.0];

fn way<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>, start: &str) -> Way {
    let mut out = Way::default();
    let mut next = Some(start.to_owned());
    while let Some(name) = next.take().filter(|name| !name.is_empty()) {
        if !out.nodes.is_empty() && name == start {
            out.round = true;
        }
        let found = of(&name);
        let Some(e) = found
            .iter()
            .find(|e| text(e, "classname").starts_with("info_vehicle_node"))
        else {
            break;
        };
        let spot = at(e, "origin");
        if let Some(last) = out.nodes.last() {
            let d: f32 = (0..3).map(|a| (spot[a] - last.at[a]).powi(2)).sum();
            out.long += d.sqrt();
        }
        let noted = text(e, "script_noteworthy");
        let float = text(e, "script_float").parse().ok();
        let slows = text(e, "script_string");
        out.nodes.push(WayNode {
            at: spot,
            along: out.long,
            speed: match noted {
                "slow_down" => Some(float.unwrap_or(10.0)),
                "resume_speed" => Some(float.unwrap_or(12.0)),
                "arriving" => Some(5.0),
                _ if slows.starts_with("arrival_slowdown") => Some(4.0),
                _ => None,
            },
            stop: STOPS
                .iter()
                .position(|stop| *stop == noted)
                .filter(|_| !out.round)
                .map(|i| i as u8),
            scrapes: noted == "bus_scrape",
            arrives: noted == "arriving",
        });
        if out.round || out.nodes.len() > 1_000 {
            break;
        }
        next = Some(text(e, "target").to_owned());
    }
    // One or two hang in the air.
    for i in 1..out.nodes.len().saturating_sub(1) {
        let level = (out.nodes[i - 1].at[2] + out.nodes[i + 1].at[2]) * 0.5;
        if out.nodes[i].at[2] - level > 30.0 {
            out.nodes[i].at[2] = level;
        }
    }
    out
}

pub(super) fn read<'a>(
    all: &'a [Entity<'a>],
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    doors: &[super::Door],
) -> Option<Bus> {
    if let Some(tank) = tank(all, of) {
        return Some(tank);
    }
    let mut bodies = of("the_bus");
    bodies.sort_by_key(|e| text(e, "classname") != "script_model");
    let rest = at(bodies.first()?, "origin");
    let mut pieces: Vec<Piece> = bodies.iter().map(|e| piece(e, Motion::Vanish)).collect();
    pieces.extend(
        of("bus_driver_head")
            .iter()
            .map(|e| piece(e, Motion::Vanish)),
    );
    pieces.extend(of("bus_step").iter().map(|e| piece(e, Motion::Vanish)));
    // The gun over the seats.
    let sold = all
        .iter()
        .find(|e| text(e, "script_noteworthy") == "bus_buyable_weapon1");
    if let Some(gun) = sold {
        let hung = of(text(gun, "target"));
        pieces.extend(
            hung.iter()
                .filter(|e| text(e, "classname") == "script_model")
                .map(|e| piece(e, Motion::Vanish)),
        );
    }
    let inside = |spot: [f32; 3]| {
        let y = (spot[1] - rest[1]).clamp(-24.0, 24.0);
        let x = (spot[0] - rest[0]).clamp(-10.0, 334.0);
        [rest[0] + x, rest[1] + y, rest[2] + 38.0]
    };
    let mut entries: Vec<Entry> = (1..=9)
        .flat_map(|n| of(&format!("tag_entry_point{n}")))
        .filter(|e| text(e, "script_noteworthy") == "zombie")
        .map(|e| {
            let outside = at(e, "origin");
            Entry {
                outside,
                inside: inside(outside),
                door: false,
            }
        })
        .collect();
    for side in of("bus_door_blocker") {
        let [x, y, z] = at(side, "origin");
        let outside = [x, y - 24.0, z - 46.0];
        entries.push(Entry {
            outside,
            inside: inside(outside),
            door: true,
        });
    }
    let one = |name: &str| of(name).first().map(|e| piece(e, Motion::Vanish));
    Some(Bus {
        pieces,
        doors: of("bus_door_blocker")
            .iter()
            .map(|e| piece(e, Motion::Vanish))
            .collect(),
        plow: one("bus_plow"),
        hatch: of("bus_hatch")
            .iter()
            .map(|e| piece(e, Motion::Vanish))
            .collect(),
        hatch_open: one("bus_hatch_open"),
        ladder: one("bus_ladder"),
        diner: ["diner_hatch", "diner_hatch_mantle"]
            .iter()
            .filter_map(|name| one(name))
            .collect(),
        diner_shut: one("diner_hatch_collision"),
        way_in: way(of, "BUS_OPENING"),
        round: way(of, "BUS_START"),
        entries,
        waits_for: doors
            .iter()
            .enumerate()
            .filter(|(_, d)| d.flag.starts_with("OnPriDoorYar"))
            .map(|(i, _)| i)
            .collect(),
        hold: [[-80.0, -62.0, 18.0], [385.0, 62.0, 260.0]],
        axles: [290.0, 0.0],
        tank: None,
    })
}

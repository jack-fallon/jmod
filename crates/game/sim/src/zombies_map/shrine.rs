//! Shangri-La's temple: the plates that raise its stairs to the
//! Pack-a-Punch, and the water that washes everyone back down.

use super::{Entity, Motion, Piece, at, piece, text, vec3};

pub type Corners = ([f32; 3], [f32; 3]);

/// A brush someone can be in; its corners once the collision is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    pub brush: Piece,
    pub bounds: Option<Corners>,
}

impl Volume {
    pub fn brush_middle(&self) -> Option<[f32; 3]> {
        self.bounds
            .map(|(lo, hi)| std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5))
    }

    pub fn holds(&self, at: [f32; 3]) -> bool {
        self.bounds.is_some_and(|(lo, hi)| {
            at[0] + 15.0 > lo[0]
                && at[0] - 15.0 < hi[0]
                && at[1] + 15.0 > lo[1]
                && at[1] - 15.0 < hi[1]
                && at[2] + 70.0 > lo[2]
                && at[2] < hi[2]
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plate {
    pub stone: Piece,
    pub over: Volume,
}

/// One flight, and how far from where the map has it it is down and up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flight {
    pub stone: Piece,
    pub down: f32,
    pub up: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shrine {
    pub plates: Vec<Plate>,
    pub flights: Vec<Flight>,
    /// What is walked on once they are up, and what is in the way until then.
    pub clip: Piece,
    pub barrier: Piece,
    /// The room at the top, and the foot of the stairs.
    pub rooms: Vec<Volume>,
    /// The way the water takes.
    pub flow: Vec<[f32; 3]>,
    pub timers: Vec<(Piece, Vec<[f32; 3]>)>,
}

impl Shrine {
    pub fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        self.plates
            .iter_mut()
            .map(|p| &mut p.over)
            .chain(self.rooms.iter_mut())
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.plates
            .iter_mut()
            .map(|p| &mut p.stone)
            .chain(self.flights.iter_mut().map(|f| &mut f.stone))
            .chain([&mut self.clip, &mut self.barrier])
            .chain(self.timers.iter_mut().map(|t| &mut t.0))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Shrine> {
    let first = |name: &str| of(name).first().copied();
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let volume = |e: &Entity<'a>| Volume {
        brush: still(e),
        bounds: None,
    };
    let path = |start: &str| {
        let mut out = Vec::new();
        let mut next = start.to_owned();
        while let Some(spot) = of(&next).first().filter(|_| out.len() < 20) {
            out.push(at(spot, "origin"));
            next = text(spot, "target").to_owned();
        }
        out
    };
    let mut out = Shrine {
        clip: still(first("pap_stairs_clip")?),
        barrier: still(first("pap_stairs_player_clip")?),
        flow: path("pap_flush_path"),
        ..Shrine::default()
    };
    for i in 1..=4 {
        let trigger = first(&format!("pap_blocker_trigger{i}"))?;
        out.plates.push(Plate {
            stone: still(of(text(trigger, "target")).first()?),
            over: volume(trigger),
        });
        let stairs = first(&format!("pap_stairs{i}"))?;
        let rise = vec3(text(stairs, "script_vector")).map_or(72.0, |v| v[2]);
        // The map has the last flight down and the others up.
        let (down, up) = if i == 4 { (0.0, rise) } else { (-rise, 0.0) };
        out.flights.push(Flight {
            stone: still(stairs),
            down,
            up,
        });
    }
    for name in ["pap_target_finder", "pap_target_finder2"] {
        out.rooms.push(volume(first(name)?));
    }
    for gear in of("pap_timer") {
        out.timers.push((still(gear), path(text(gear, "target"))));
    }
    Some(out)
}

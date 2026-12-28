//! Shangri-La's minecart: from the mine down to the waterfall.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text, vec3};

/// Points and how fast one goes by each (units a second).
pub type Track = Vec<([f32; 3], f32)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Minecart {
    pub home: ([f32; 3], f32),
    pub lever: [f32; 3],
    pub cost: i32,
    pub inside: Volume,
    /// What goes along: its floor and its front.
    pub parts: Vec<Piece>,
    /// Behind whoever gets in, and what stops them there.
    pub door: Vec<Piece>,
    /// Before the cart, and how far each half swings open.
    pub gates: Vec<(Piece, f32)>,
    pub gate_clip: Option<Piece>,
    pub down: Track,
    pub back: Track,
    /// The zones one of which must be open.
    pub needs: Vec<usize>,
}

impl Minecart {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.parts
            .iter_mut()
            .chain(&mut self.door)
            .chain(self.gates.iter_mut().map(|g| &mut g.0))
            .chain(&mut self.gate_clip)
    }
}

/// Miles an hour in units a second.
const MPH: f32 = 17.6;

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    zone: &dyn Fn(&str) -> Option<usize>,
) -> Option<Minecart> {
    let first = |name: &str| of(name).first().copied();
    let lever = first("minecart_lever_trigger")?;
    let name = text(lever, "target");
    let cart = first(name)?;
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let named = |part: &str| first(&format!("{name}_{part}")).map(still);
    let track = |start: &str| {
        let mut out = Track::new();
        let mut speed = 20.0;
        let mut next = format!("{name}_{start}");
        while let Some(node) = of(&next)
            .iter()
            .find(|e| text(e, "classname") == "info_vehicle_node")
            .filter(|_| out.len() < 40)
        {
            speed = text(node, "speed").parse().unwrap_or(speed);
            out.push((at(node, "origin"), speed * MPH));
            next = text(node, "target").to_owned();
        }
        out
    };
    let out = Minecart {
        home: (at(cart, "origin"), at(cart, "angles")[1]),
        lever: at(lever, "origin"),
        cost: text(lever, "zombie_cost").parse().unwrap_or(250),
        inside: Volume {
            brush: first(&format!("{name}_start_volume")).map(still)?,
            bounds: None,
        },
        parts: ["floor", "front"].into_iter().filter_map(named).collect(),
        door: ["door", "door_clip"]
            .into_iter()
            .filter_map(named)
            .collect(),
        gates: of(&format!("{name}_front_door"))
            .into_iter()
            .map(|e| {
                let swing = vec3(text(e, "script_angles")).map_or(90.0, |a| a[1]);
                (still(e), swing)
            })
            .collect(),
        gate_clip: named("front_door_clip"),
        down: track("start"),
        back: track("reverse_start"),
        needs: zone("waterfall_lower_zone").into_iter().collect(),
    };
    (out.down.len() > 2 && out.back.len() > 2).then_some(out)
}

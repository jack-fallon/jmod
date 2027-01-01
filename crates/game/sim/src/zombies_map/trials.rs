//! What Origins asks for before a staff can be finished: two trials for
//! each, in the Crazy Place and above ground, and the rings in the crypt.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, Stand, at, piece, text, wolves};

/// Where a corrupt wind blows, and how near to the right way it must point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Smoke {
    pub at: [f32; 3],
    pub over: Volume,
    pub within: f32,
}

/// Where the dead are given to the fire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Altar {
    pub over: Volume,
    pub fire: [f32; 3],
    pub torches: Vec<[f32; 3]>,
}

/// One of the ceiling's tiles, and the number it stands for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub piece: Piece,
    pub over: Volume,
    pub value: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trials {
    /// The rings of the wind's ceiling, the smallest first, and the quarter
    /// each belongs in.
    pub rings: Vec<(Piece, u8)>,
    pub smokes: Vec<Smoke>,
    pub smoke_to: [f32; 3],
    /// The keys of the lightning's organ, by their notes.
    pub keys: Vec<(String, [f32; 3])>,
    /// In [`RELAYS`]' order.
    pub relays: Vec<Piece>,
    pub altars: Vec<Altar>,
    /// On the church's wall: of each group one counts, and which torch it
    /// stands for.
    pub numbers: Vec<Vec<(Piece, usize)>>,
    pub torches: Vec<[f32; 3]>,
    pub tiles: Vec<Tile>,
    pub places: Vec<[f32; 3]>,
    /// The ice's number, by digit and what the digit says.
    pub digits: Vec<(Piece, usize, i8)>,
    pub ice_gem: [f32; 3],
    pub stones: Vec<Stand>,
    /// The crypt's rings from the lowest, and the lever of each.
    pub discs: Vec<(Piece, Piece)>,
    /// Where the orbs hang in the crypt, and arrive in the Crazy Place.
    pub orbs: Vec<([f32; 3], [f32; 3])>,
    /// Where each staff gathers its strength.
    pub chargers: Vec<([f32; 3], [f32; 3])>,
}

/// The boxes lightning is led through: where each sends it from which
/// quarter, and how it stands at first. It starts at the fourth, and has
/// arrived once it leaves the fifth for nowhere.
pub const RELAYS: [(&str, usize, Option<usize>, u8); 8] = [
    ("bunker", 0, None, 2),
    ("tank_platform", 0, Some(4), 1),
    ("start", 1, Some(1), 3),
    ("elec", 0, Some(6), 1),
    ("ruins", 2, None, 3),
    ("air", 2, Some(2), 0),
    ("ice", 3, Some(7), 1),
    ("village", 2, Some(5), 1),
];
pub const FIRST_RELAY: usize = 3;
pub const LAST_RELAY: usize = 4;

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    spots: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
) -> Option<Trials> {
    let one = |name: &str| of(name).first().map(|e| piece(e, Motion::Vanish));
    let origin = |name: &str| of(name).first().map(|e| at(e, "origin"));
    let number = |e: &Entity<'_>, key: &str| text(e, key).parse::<f32>().unwrap_or(0.0);
    let torches = spots("church_torch_target");
    let named = |name: &str| torches.iter().position(|e| text(e, "targetname") == name);
    let boxes = spots("puzzle_relay_switch");
    let rings = (1..=4).filter_map(|i| {
        let ring = *of(&format!("ceiling_ring_0{i}")).first()?;
        Some((
            piece(ring, Motion::Vanish),
            number(ring, "script_int") as u8,
        ))
    });
    let smokes = of("puzzle_smoke_origin").into_iter().filter_map(|e| {
        Some(Smoke {
            at: at(e, "origin"),
            over: wolves::volume(of(text(e, "target")).first()?),
            within: number(e, "script_int"),
        })
    });
    let altars = of("fire_sacrifice_volume").into_iter().filter_map(|e| {
        let fire = *of(text(e, "target")).first()?;
        Some(Altar {
            over: wolves::volume(e),
            fire: at(fire, "origin"),
            torches: of(text(fire, "target"))
                .iter()
                .map(|e| at(e, "origin"))
                .collect(),
        })
    });
    let mut discs = spots("crypt_puzzle_disc");
    discs.retain(|e| !text(e, "target").is_empty());
    discs.sort_by_key(|e| number(e, "script_int") as i32);
    Some(Trials {
        rings: rings.collect(),
        smokes: smokes.collect(),
        smoke_to: origin("puzzle_smoke_dest")?,
        keys: spots("piano_key")
            .iter()
            .map(|e| (text(e, "script_string").to_owned(), at(e, "origin")))
            .collect(),
        relays: RELAYS
            .iter()
            .filter_map(|(name, ..)| {
                let found = boxes.iter().find(|e| text(e, "script_string") == *name);
                found.map(|e| piece(e, Motion::Vanish))
            })
            .collect(),
        altars: altars.collect(),
        numbers: (1..=4)
            .map(|i| {
                of(&format!("fire_torch_ternary_group_0{i}"))
                    .iter()
                    .filter_map(|e| Some((piece(e, Motion::Vanish), named(text(e, "target"))?)))
                    .collect()
            })
            .collect(),
        torches: torches.iter().map(|e| at(e, "origin")).collect(),
        tiles: spots("ice_ceiling_tile")
            .iter()
            .map(|e| Tile {
                piece: piece(e, Motion::Vanish),
                over: wolves::volume(e),
                value: number(e, "script_string") as u8,
            })
            .collect(),
        places: of("ice_tile_original")
            .iter()
            .map(|e| at(e, "origin"))
            .collect(),
        digits: of("ice_chamber_digit")
            .iter()
            .map(|e| {
                let digit = number(e, "script_noteworthy") as usize;
                let says = number(e, "script_string") as i8;
                (piece(e, Motion::Vanish), digit, says)
            })
            .collect(),
        ice_gem: origin("ice_chamber_gem")?,
        stones: of("puzzle_stone_water")
            .iter()
            .map(|e| (at(e, "origin"), at(e, "angles")[1]))
            .collect(),
        discs: discs
            .iter()
            .filter_map(|e| Some((piece(e, Motion::Vanish), one(text(e, "target"))?)))
            .collect(),
        orbs: ["fire", "air", "elec", "ice"]
            .iter()
            .zip(["fire", "air", "lightning", "ice"])
            .map(|(gem, orb)| {
                let hangs = origin(&format!("crypt_gem_{gem}"))?;
                Some((hangs, origin(&format!("{orb}_orb_plinth_final"))?))
            })
            .collect::<Option<_>>()?,
        chargers: [
            "staff_fire_charger",
            "staff_air_charger",
            "zone_bolt_chamber",
            "staff_ice_charger",
        ]
        .iter()
        .map(|name| {
            let all = spots(name);
            let found = all
                .iter()
                .find(|e| text(e, "targetname") == "staff_charger");
            found.map(|e| (at(e, "origin"), at(e, "angles")))
        })
        .collect::<Option<_>>()?,
    })
}

impl Trials {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        let winds = self.smokes.iter_mut().map(|s| &mut s.over);
        winds
            .chain(self.altars.iter_mut().map(|a| &mut a.over))
            .chain(self.tiles.iter_mut().map(|t| &mut t.over))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let rings = self.rings.iter_mut().map(|r| &mut r.0);
        rings
            .chain(&mut self.relays)
            .chain(self.numbers.iter_mut().flatten().map(|n| &mut n.0))
            .chain(self.tiles.iter_mut().map(|t| &mut t.piece))
            .chain(self.digits.iter_mut().map(|d| &mut d.0))
            .chain(
                self.discs
                    .iter_mut()
                    .flat_map(|(disc, lever)| [disc, lever]),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_can_be_led_to_its_end() {
        let mut here = FIRST_RELAY;
        let mut been = vec![here];
        while let Some(next) = RELAYS[here].2 {
            assert!(!been.contains(&next));
            been.push(next);
            here = next;
        }
        assert_eq!(here, LAST_RELAY);
        // One box leads nowhere, whichever way it stands.
        assert_eq!(been.len(), RELAYS.len() - 1);
        for (_, leads, _, stands) in RELAYS {
            assert_ne!(leads, usize::from(stands));
        }
    }
}

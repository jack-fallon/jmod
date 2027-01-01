//! Die Rise's lifts, which go round their floors by themselves with a
//! machine in each.

use super::{Entity, Motion, Piece, at, piece, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cab {
    /// The cab, the machine in it, and their shapes.
    pub pieces: Vec<Piece>,
    /// Where the machine is while the cab is where the map has it.
    pub machine: Option<[f32; 3]>,
    pub perk: String,
    /// The floors in the order it comes by them, and the one it starts at.
    pub stops: Vec<[f32; 3]>,
    pub start: usize,
    /// After this one it goes back to where the round began.
    pub last: usize,
}

pub(super) const NAMES: [&str; 7] = ["1b", "1c", "1d", "3", "3b", "3c", "3d"];

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Vec<Cab> {
    let cab = |name: &&str| -> Option<Cab> {
        let bodies = of(&format!("elevator_bldg{name}_body"));
        let body = bodies
            .iter()
            .find(|e| text(e, "classname") == "script_model")?;
        let stands = at(body, "origin");
        // The map numbers the floors; each names the next of a chain.
        let mut floors: Vec<(u32, [f32; 3])> = Vec::new();
        let mut next = Some(text(body, "target").to_owned());
        while let Some(stop) = next.take().and_then(|t| of(&t).first().copied()) {
            let Ok(number) = text(stop, "script_location").parse() else {
                break;
            };
            if floors.iter().any(|f| f.0 == number) || floors.len() > 8 {
                break;
            }
            floors.push((number, at(stop, "origin")));
            next = Some(text(stop, "target").to_owned());
        }
        let own: u32 = text(body, "script_location").parse().ok()?;
        if !floors.iter().any(|f| f.0 == own) {
            // It has been moved to where it starts; its own floor is the gap.
            let gap = text(body, "script_origin")
                .split_whitespace()
                .filter_map(|n| n.parse::<f32>().ok())
                .collect::<Vec<_>>();
            let home = <[f32; 3]>::try_from(gap).unwrap_or(stands);
            floors.push((own, home));
        }
        floors.sort_by_key(|f| f.0);
        let mut stops: Vec<[f32; 3]> = floors.iter().map(|f| f.1).collect();
        // All but one call at the second floor on the way back, too.
        if *name != "3c" && stops.len() > 2 {
            stops.push(stops[1]);
        }
        let near = |stop: &[f32; 3]| (stop[2] - stands[2]).abs() < 4.0;
        let start = stops.iter().position(near).unwrap_or(0);
        let perk = text(body, "script_noteworthy").to_owned();
        let machine = of(&format!("made_{perk}"));
        let mut pieces: Vec<Piece> = bodies.iter().map(|e| piece(e, Motion::Vanish)).collect();
        pieces.extend(machine.iter().map(|e| piece(e, Motion::Vanish)));
        Some(Cab {
            pieces,
            machine: machine.first().map(|e| at(e, "origin")),
            perk,
            last: stops.len().saturating_sub(1),
            stops,
            start,
        })
    };
    NAMES.iter().filter_map(cab).collect()
}

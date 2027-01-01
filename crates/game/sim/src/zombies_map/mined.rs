//! Where Buried's great quest takes place: the two towers, and what each
//! side's way leads by.

use super::portals::Stand;
use super::{Entity, at, text};

/// A sign over the tunnels, and the two ways an orb takes from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sign {
    pub at: [f32; 3],
    pub yaw: f32,
    /// Which of [`SIGNS`] it is.
    pub which: usize,
    /// All of Maxis's way, and the first of Richtofen's hops.
    pub rail: Vec<[f32; 3]>,
    pub hop: usize,
}

/// A target that springs up at these seconds, and perhaps runs off there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub at: [f32; 3],
    pub yaw: f32,
    pub seconds: Vec<u8>,
    pub to: Option<[f32; 3]>,
}

/// A place to fly to, and which come after it.
pub type Hop = ([f32; 3], Vec<usize>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mined {
    /// Maxis's gallows and Richtofen's guillotine.
    pub towers: [Stand; 2],
    pub amplifiers: Vec<[f32; 3]>,
    /// Where the lantern flies; the first is where it starts.
    pub lantern: Vec<Hop>,
    pub marker: [f32; 3],
    pub codes: Vec<Stand>,
    pub signs: Vec<Sign>,
    pub hops: Vec<Hop>,
    pub board: Stand,
    /// The bells, by the number of their bulb less one.
    pub bells: Vec<[f32; 3]>,
    pub levers: Vec<Stand>,
    /// Where somebody may have died.
    pub bodies: Vec<[f32; 3]>,
    pub fountain: [f32; 3],
    pub targets: Vec<Target>,
    pub sky: [f32; 3],
}

pub const SIGNS: [&str; 5] = ["lunger", "consumption", "bone", "ground", "dry"];

fn stand(e: &Entity<'_>) -> Stand {
    (at(e, "origin"), at(e, "angles")[1])
}

/// Everything that can be come to from `first`, each after the one before.
fn hops(of: &dyn Fn(&str) -> Vec<[f32; 3]>, known: &mut Vec<Hop>, names: &[String]) {
    // What comes after each is found by its place.
    for (i, name) in names.iter().enumerate() {
        let next = of(name);
        let next = next
            .iter()
            .filter_map(|to| known.iter().position(|k| k.0 == *to))
            .collect();
        known[i].1 = next;
    }
}

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    all: &'a [Entity<'a>],
) -> Option<Mined> {
    let first = |name: &str| of(name).first().map(|e| stand(e));
    let is_struct = |e: &&&Entity<'_>| text(e, "classname") == "script_struct";
    let structs = |name: &str| -> Vec<[f32; 3]> {
        if name.is_empty() {
            return Vec::new();
        }
        let all = of(name);
        all.iter()
            .filter(is_struct)
            .map(|e| at(e, "origin"))
            .collect()
    };

    let flies = |e: &&Entity<'_>| {
        let name = text(e, "script_noteworthy");
        name == "sq_ghost_lamp_start" || name == "sq_ghost_lamp_path"
    };
    let mut lamps: Vec<&Entity<'_>> = all.iter().filter(flies).collect();
    lamps.sort_by_key(|e| text(e, "script_noteworthy") != "sq_ghost_lamp_start");
    let mut lantern: Vec<Hop> = lamps
        .iter()
        .map(|e| (at(e, "origin"), Vec::new()))
        .collect();
    for (i, lamp) in lamps.iter().enumerate() {
        let others = text(lamp, "script_string").split_whitespace();
        let names = std::iter::once(text(lamp, "target")).chain(others);
        let next: Vec<_> = names.flat_map(&structs).collect();
        lantern[i].1 = (0..lamps.len())
            .filter(|n| next.contains(&at(lamps[*n], "origin")))
            .collect();
    }

    let mut known: Vec<Hop> = Vec::new();
    let mut after: Vec<String> = Vec::new();
    let mut signs = Vec::new();
    for sign in of("sq_tunnel_sign") {
        let model = text(sign, "model");
        let which = SIGNS.iter().position(|name| model.ends_with(name))?;
        let from = of(text(sign, "target"));
        let hop = known.len();
        // The ways run together after a while.
        let mut open: Vec<&Entity<'_>> = from.iter().filter(is_struct).copied().collect();
        while let Some(e) = open.pop() {
            let here = at(e, "origin");
            if known.iter().any(|k| k.0 == here) {
                continue;
            }
            let target = text(e, "target");
            known.push((here, Vec::new()));
            after.push(target.to_owned());
            if !target.is_empty() {
                open.extend(of(target).iter().filter(is_struct).copied());
            }
        }
        let on_rail = |e: &&&Entity<'_>| text(e, "classname") == "info_vehicle_node";
        let mut rail = Vec::new();
        let mut next = from.iter().find(on_rail).copied();
        while let Some(e) = next.filter(|_| rail.len() < 400) {
            rail.push(at(e, "origin"));
            let target = text(e, "target");
            next = match target.is_empty() {
                true => None,
                false => of(target).iter().find(on_rail).copied(),
            };
        }
        let (at, yaw) = stand(sign);
        signs.push(Sign {
            at,
            yaw,
            which,
            rail,
            hop,
        });
    }
    hops(&structs, &mut known, &after);

    let mut bells = vec![[0.0; 3]; 9];
    for bell in of("sq_bp_button") {
        let number = text(bell, "script_string").trim_start_matches("light_0");
        let i = number.parse::<usize>().ok()?.checked_sub(1)?;
        *bells.get_mut(i)? = at(bell, "origin");
    }
    let targets = all
        .iter()
        .filter(|e| text(e, "script_noteworthy") == "otw_target_spot")
        .map(|e| Target {
            at: at(e, "origin"),
            yaw: at(e, "angles")[1],
            seconds: text(e, "script_string")
                .split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect(),
            to: structs(text(e, "target")).first().copied(),
        });
    let places =
        |name: &str| -> Vec<[f32; 3]> { of(name).iter().map(|e| at(e, "origin")).collect() };
    Some(Mined {
        towers: [first("sq_gallows")?, first("sq_guillotine")?],
        amplifiers: places("sq_amplifier_spot"),
        lantern,
        marker: first("generator_use_trigger")?.0,
        codes: of("sq_code_pos").iter().map(|e| stand(e)).collect(),
        signs,
        hops: known,
        board: first("zm_sq_lightboard")?,
        bells,
        levers: of("sq_maze_lever").iter().map(|e| stand(e)).collect(),
        bodies: places("sq_tpo_corpse_spawn_location"),
        fountain: first("sq_ows_fountain")?.0,
        targets: targets.collect(),
        sky: first("sq_end_smoke")?.0,
    })
}

//! Where monkeys come from: Ascension's fall out of the sky and go for the
//! perk machines, Shangri-La's one steals what zombies drop.

use super::{Entity, Spot, ZombiePerk, at, text};

/// A perk machine and the places around it to beat on it from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raid {
    pub perk: Option<ZombiePerk>,
    pub spots: Vec<Spot>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monkeys {
    /// Where the capsules come down, and the zone each belongs to.
    pub lands: Vec<([f32; 3], Option<usize>)>,
    pub raids: Vec<Raid>,
    /// How the thief gets away.
    pub exits: Vec<Spot>,
}

impl Monkeys {
    /// Whether they come in rounds of their own.
    pub fn raid(&self) -> bool {
        self.exits.is_empty()
    }
}

pub(super) fn read<'a>(
    of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>,
    zone: &dyn Fn(&str) -> Option<usize>,
) -> Option<Monkeys> {
    if of("monkey_zombie_spawner").is_empty() {
        return None;
    }
    let spot = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles")[1]);
    let mut out = Monkeys {
        exits: of("stealer_monkey_exit").into_iter().map(spot).collect(),
        ..Monkeys::default()
    };
    for e in of("monkey_land") {
        out.lands
            .push((at(e, "origin"), zone(text(e, "script_noteworthy"))));
    }
    for trigger in of("zombie_vending") {
        let spots: Vec<Spot> = of(text(trigger, "target"))
            .into_iter()
            .filter(|e| text(e, "classname") == "script_model")
            .flat_map(|machine| of(text(machine, "target")))
            .map(spot)
            .collect();
        out.raids.push(Raid {
            perk: ZombiePerk::of(text(trigger, "script_noteworthy")),
            spots,
        });
    }
    Some(out)
}

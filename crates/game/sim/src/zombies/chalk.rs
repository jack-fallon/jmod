//! Buried's chalk: drawings of guns lie about, and a wall sells whichever
//! somebody draws on it.

use super::*;

const TAKES_WITHIN: f32 = 90.0;
const PAYS: i32 = 1_000;
const PAYS_LAST: i32 = 2_000;
/// The looks of the drawings among the power-ups', in the order of `GUNS`.
const LOOKS: u8 = 54;
const GUNS: [&str; 6] = [
    "870mcs_zm",
    "an94_zm",
    "svu_zm",
    "tazer_knuckles_zm",
    "ak74u_zm",
    "pdw57_zm",
];
/// What the hints for taking them begin at, and those for drawing them.
const TAKES: u8 = 39;
const DRAWS: u8 = 45;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drawing {
    Lies([f32; 3], f32),
    Held(ClientId),
    On(usize),
}

#[derive(Clone, Debug, Default)]
pub(super) struct ChalkHost {
    /// By `GUNS`: where it is, and what shows it.
    drawings: Vec<(usize, Drawing, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChalkUse {
    Take(usize),
    Draw(usize, usize),
}

impl ChalkUse {
    pub(super) fn hint(self, z: &Zombies) -> ZombieHint {
        let (i, from) = match self {
            Self::Take(i) => (i, TAKES),
            Self::Draw(i, _) => (i, DRAWS),
        };
        let gun = z.host.chalk.drawings.get(i).map_or(0, |d| d.0);
        ZombieHint::Lift {
            cost: 0,
            what: from + gun as u8,
        }
    }
}

fn shows(world: &mut FrameWorld, gun: usize, at: [f32; 3], yaw: f32, now: i32) -> u32 {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            angles: [0.0, yaw],
            look: LOOKS + gun as u8,
            anim: CreatureAnim::Calm,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body).unwrap_or(u32::MAX)
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    z.host.chalk = ChalkHost::default();
    for (gun, at, yaw) in &map.second.chalks {
        let Some(gun) = GUNS.iter().position(|g| g == gun) else {
            continue;
        };
        let body = shows(world, gun, *at, *yaw, now);
        let drawing = (gun, Drawing::Lies(*at, *yaw), body);
        z.host.chalk.drawings.push(drawing);
    }
    if !map.second.chalks.is_empty() {
        diag::info!(
            Sim,
            "zombies: {} drawings for {} walls",
            z.host.chalk.drawings.len(),
            map.second.slates.len()
        );
    }
}

fn held(z: &Zombies, id: ClientId) -> Option<usize> {
    let mut all = z.host.chalk.drawings.iter();
    all.position(|d| d.1 == Drawing::Held(id))
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], f32, ChalkUse)> {
    let mut out = Vec::new();
    let drawings = &z.host.chalk.drawings;
    for (i, d) in drawings.iter().enumerate() {
        if let Drawing::Lies(at, _) = d.1 {
            out.push((at, TAKES_WITHIN, ChalkUse::Take(i)));
        }
    }
    if let Some(mine) = held(z, id) {
        for (wall, (at, _)) in z.map.second.slates.iter().enumerate() {
            if !drawings.iter().any(|d| d.1 == Drawing::On(wall)) {
                out.push((*at, TAKES_WITHIN, ChalkUse::Draw(mine, wall)));
            }
        }
    }
    out
}

/// The guns walls sell because of a drawing.
pub(super) fn sold(z: &Zombies) -> Vec<([f32; 3], &'static str)> {
    let on = z.host.chalk.drawings.iter().filter_map(|d| match d.1 {
        Drawing::On(wall) => Some((z.map.second.slates[wall].0, GUNS[d.0])),
        _ => None,
    });
    on.collect()
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: ChalkUse,
    now: i32,
) {
    match what {
        ChalkUse::Take(i) => {
            let Drawing::Lies(at, yaw) = z.host.chalk.drawings[i].1 else {
                return;
            };
            // What they had is here instead.
            if let Some(had) = held(z, id) {
                let body = shows(world, z.host.chalk.drawings[had].0, at, yaw, now);
                z.host.chalk.drawings[had].1 = Drawing::Lies(at, yaw);
                z.host.chalk.drawings[had].2 = body;
            }
            crate::creatures::take_away(world, z.host.chalk.drawings[i].2);
            z.host.chalk.drawings[i].1 = Drawing::Held(id);
            play(world, tick, "zmb_buildable_pickup", 2046, at);
            let gun = GUNS[z.host.chalk.drawings[i].0];
            diag::info!(Sim, "zombies: client {} takes the {gun} drawing", id.0);
        }
        ChalkUse::Draw(i, wall) => {
            let (at, yaw) = z.map.second.slates[wall];
            let gun = z.host.chalk.drawings[i].0;
            z.host.chalk.drawings[i].2 = shows(world, gun, at, yaw, now);
            z.host.chalk.drawings[i].1 = Drawing::On(wall);
            let all = z.host.chalk.drawings.iter();
            let done = all.filter(|d| matches!(d.1, Drawing::On(_))).count();
            let last = done == z.map.second.slates.len();
            effect(world, tick, "maps/zombie/fx_zmb_wall_dyn_chalk_drawing", at);
            play(world, tick, "zmb_cha_ching", 2046, at);
            if let Some(player) = z.player_mut(id) {
                player.points += if last { PAYS_LAST } else { PAYS };
            }
            diag::info!(Sim, "zombies: wall {wall} sells the {}", GUNS[gun]);
        }
    }
}

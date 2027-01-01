//! Floors that go somewhere with people walking about on them: a cable car,
//! a tank, a bus. Whoever is aboard is moved along with the floor each tick
//! and walks on it as on any other; the picture then shows them as far along
//! as it shows the floor (`net`'s runtime).

use super::*;

/// Where a floor is: its pivot, and which way it faces.
/// It may tilt forward or back, as on a hill.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DeckView {
    pub at: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

impl DeckView {
    /// Where something on it at `point` is once it is at `to`.
    pub fn carry(&self, to: &Self, point: [f32; 3]) -> [f32; 3] {
        let d: [f32; 3] = std::array::from_fn(|a| point[a] - self.at[a]);
        // Off its own tilt and turn, and onto the other's.
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let (ahead, left) = (d[0] * cos + d[1] * sin, d[1] * cos - d[0] * sin);
        let (sin, cos) = (to.pitch - self.pitch).to_radians().sin_cos();
        let (ahead, up) = (ahead * cos + d[2] * sin, d[2] * cos - ahead * sin);
        let (sin, cos) = to.yaw.to_radians().sin_cos();
        [
            to.at[0] + ahead * cos - left * sin,
            to.at[1] + ahead * sin + left * cos,
            to.at[2] + up,
        ]
    }

    /// The angles of something with `angles` of its own, on a floor that is
    /// level and faces nowhere at rest.
    pub fn turned(&self, angles: [f32; 3]) -> [f32; 3] {
        let (sin, cos) = angles[1].to_radians().sin_cos();
        [
            angles[0] + self.pitch * cos,
            angles[1] + self.yaw,
            angles[2] + self.pitch * sin,
        ]
    }

    /// `t` of the way to `to`.
    pub fn toward(&self, to: &Self, t: f32) -> Self {
        let turn = (to.yaw - self.yaw + 540.0).rem_euclid(360.0) - 180.0;
        Self {
            at: std::array::from_fn(|a| self.at[a] + (to.at[a] - self.at[a]) * t),
            yaw: self.yaw + turn * t,
            pitch: self.pitch + (to.pitch - self.pitch) * t,
        }
    }
}

impl ZombiesView {
    /// The floor `id` is on, if it is one that moves.
    pub fn deck_under(&self, id: ClientId) -> Option<(usize, DeckView)> {
        let on = self.players.iter().find(|p| p.id == id)?.deck;
        let i = usize::from(on).checked_sub(1)?;
        Some((i, *self.decks.get(i)?))
    }
}

/// Everything of the floor that was at `from` now that it is at `now`.
pub(super) fn set_solids(
    state: &mut crate::world::SimState,
    pieces: &[Piece],
    rest: DeckView,
    now: DeckView,
) {
    for cap in state.entity_collision_capabilities_mut() {
        for brush in &mut cap.linked_brushes {
            let of = |p: &&Piece| p.cmodel != 0 && p.cmodel == brush.cmodel_handle;
            if let Some(piece) = pieces.iter().find(of) {
                brush.origin = rest.carry(&now, piece.origin);
                let by = DeckView {
                    yaw: now.yaw - rest.yaw,
                    pitch: now.pitch - rest.pitch,
                    ..now
                };
                brush.angles = by.turned(piece.angles);
            }
        }
    }
}

/// Takes floor `i` to `to`, and all that `aboard` says are on it. That is
/// asked of where they are as the floor lies at rest.
pub(super) fn go(
    world: &mut FrameWorld,
    z: &mut Zombies,
    i: usize,
    rest: DeckView,
    to: DeckView,
    aboard: &dyn Fn([f32; 3]) -> bool,
) {
    let Some(from) = z.view.decks.get(i).copied() else {
        return;
    };
    let on = |at: [f32; 3]| aboard(from.carry(&rest, at));
    let turned = to.yaw - from.yaw;
    let moves = from != to;
    for (id, at) in world.players_on_foot() {
        let rides = on(at);
        if let Some(player) = z.player_mut(id) {
            if rides {
                player.deck = i as u8 + 1;
            } else if usize::from(player.deck) == i + 1 {
                player.deck = 0;
            }
        }
        if rides
            && moves
            && let Some(ps) = world.player_mut(id)
        {
            ps.origin = from.carry(&to, at);
            ps.delta_angles[1] += turned;
        }
    }
    if !moves {
        return;
    }
    for c in &mut world.creatures.list {
        if on(c.view.origin) {
            c.view.origin = from.carry(&to, c.view.origin);
            c.view.angles[1] += turned;
            // No path leads off it.
            c.stuck = c.stuck.min(20);
            c.node = None;
            if let Some(climb) = &mut c.climb {
                climb.from = from.carry(&to, climb.from);
                climb.to = from.carry(&to, climb.to);
            }
        }
    }
    afterlife::carry_bodies(world, z, &on, &|at| from.carry(&to, at));
    z.view.decks[i] = to;
}

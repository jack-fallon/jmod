//! Where everything that moves is in between two snapshots. The host steps
//! twenty times a second and a picture shows several times as many moments:
//! all of them, a floor and who stands on it alike, are drawn at the same one.

use std::collections::HashMap;
use std::sync::Arc;

use sim::Snapshot;

/// Farther than this from one snapshot to the next it was put there.
const PLACED: f32 = 256.0;

pub type Pose = ([f32; 3], [f32; 3]);

/// Two snapshots, and how far on the way between them the picture is.
#[derive(Clone, Debug, Default)]
pub struct Glide {
    pair: Option<(Arc<Snapshot>, Arc<Snapshot>)>,
    share: f32,
    movers: HashMap<u32, (Pose, Pose)>,
    creatures: HashMap<u32, (Pose, Pose)>,
}

/// `share` of the way from one to the other, turning the short way round.
pub fn between(from: Pose, to: Pose, share: f32) -> Pose {
    let d: [f32; 3] = std::array::from_fn(|i| to.0[i] - from.0[i]);
    if d.iter().map(|v| v * v).sum::<f32>() > PLACED * PLACED {
        return to;
    }
    (
        std::array::from_fn(|i| from.0[i] + d[i] * share),
        std::array::from_fn(|i| from.1[i] + math_iw4::angle_subtract(to.1[i], from.1[i]) * share),
    )
}

fn movers(snapshot: &Snapshot) -> impl Iterator<Item = (u32, Pose)> + '_ {
    let now = crate::ServerTime::from_tick(snapshot.tick).ms();
    snapshot.meta.script_movers.iter().map(move |mover| {
        let state = crate::client::centity_runtime::lerp_from_entity_state(&mover.state);
        let origin = entity_iw4::bg_evaluate_trajectory(&state.pos, now);
        let angles = entity_iw4::bg_evaluate_trajectory(&state.apos, now);
        (mover.id.to_wire(), (origin, angles))
    })
}

fn creatures(snapshot: &Snapshot) -> impl Iterator<Item = (u32, Pose)> + '_ {
    let all = snapshot.meta.creatures.iter();
    all.map(|c| (c.id, (c.origin, [c.angles[0], c.angles[1], 0.0])))
}

fn paired(
    from: impl Iterator<Item = (u32, Pose)>,
    to: impl Iterator<Item = (u32, Pose)>,
) -> HashMap<u32, (Pose, Pose)> {
    let from: HashMap<u32, Pose> = from.collect();
    to.map(|(id, pose)| (id, (from.get(&id).copied().unwrap_or(pose), pose)))
        .collect()
}

impl Glide {
    pub(crate) fn set(&mut self, pair: Option<(Arc<Snapshot>, Arc<Snapshot>, f32)>) {
        let Some((from, to, share)) = pair else {
            *self = Self::default();
            return;
        };
        self.share = share;
        let same = self
            .pair
            .as_ref()
            .is_some_and(|(a, b)| Arc::ptr_eq(a, &from) && Arc::ptr_eq(b, &to));
        if !same {
            self.movers = paired(movers(&from), movers(&to));
            self.creatures = paired(creatures(&from), creatures(&to));
            self.pair = Some((from, to));
        }
    }

    /// Where the map's piece or model `source` is.
    pub fn mover(&self, source: u32) -> Option<Pose> {
        let (from, to) = *self.movers.get(&source)?;
        Some(between(from, to, self.share))
    }

    pub fn creature(&self, id: u32) -> Option<Pose> {
        let (from, to) = *self.creatures.get(&id)?;
        Some(between(from, to, self.share))
    }
}

#[cfg(test)]
mod tests {
    use super::between;

    #[test]
    fn turns_the_short_way_and_does_not_slide_after_a_jump() {
        let from = ([0.0, 0.0, 0.0], [0.0, 350.0, 0.0]);
        let (at, angles) = between(from, ([10.0, 0.0, 0.0], [0.0, 10.0, 0.0]), 0.5);
        assert_eq!(at, [5.0, 0.0, 0.0]);
        assert!((angles[1] - 360.0).abs() < 0.01);
        let far = ([900.0, 0.0, 0.0], [0.0; 3]);
        assert_eq!(between(from, far, 0.5), far);
    }
}

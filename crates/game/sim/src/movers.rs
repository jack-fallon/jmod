//! Props that move: a door turning on its hinge, a gate sliding open, a
//! platform going up and down. Each moves between where it was placed and
//! an offset / turn from there, when a player presses use beside it, walks
//! into it, or on its own in a loop. The host runs them; the props' poses
//! (and their collision) reach everyone through the snapshot.

use crate::frame::FrameWorld;
use crate::gentity::UsePress;
use crate::{ClientId, ClientLifecycle};

/// What sets a mover going.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoverTrigger {
    /// A player presses use within reach: it goes the other way.
    #[default]
    Use,
    /// A player comes near: it opens, and goes back after its wait.
    Touch,
    /// Back and forth on its own, resting `wait` at each end.
    Loop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropMover {
    /// How far it moves from where it was placed.
    pub offset: [f32; 3],
    /// How far it turns about its up axis, degrees.
    pub turn: f32,
    /// Seconds from one end to the other.
    pub seconds: f32,
    /// Seconds it rests at the far end before coming back (0: stays until
    /// used again, for Use).
    pub wait: f32,
    pub trigger: MoverTrigger,
}

/// A use press this near the prop works it.
const USE_REACH: f32 = 128.0;
/// A player this near touches it.
const TOUCH_REACH: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MoverState {
    pub prop: u32,
    /// The prop's folder ([`crate::group_hash`]), for triggers.
    pub group: u32,
    pub home: [f32; 3],
    pub home_yaw: f32,
    pub mover: PropMover,
    /// 0 at home, 1 at the far end.
    pub t: f32,
    /// Moving out (1), back (-1), or resting (0).
    pub dir: i8,
    /// Milliseconds left resting before it turns back.
    pub rest_ms: i32,
}

/// A trigger sets a folder's moving props going: out if home, back if out.
pub(crate) fn set_going(world: &mut FrameWorld, group: u32) {
    for m in world.sandbox_movers.iter_mut().filter(|m| m.group == group) {
        m.dir = if m.t >= 0.5 { -1 } else { 1 };
    }
}

pub(crate) fn advance(world: &mut FrameWorld, msec: i32, presses: &[UsePress]) {
    if world.sandbox_movers.is_empty() || !world.publishes_snapshot() || crate::sandbox::editing() {
        return;
    }
    let players: Vec<(ClientId, [f32; 3])> = world
        .client_ids_sorted()
        .into_iter()
        .filter(|&id| world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive))
        .filter_map(|id| Some((id, world.player(id)?.origin)))
        .collect();
    // Buttons: a use press by a player standing in one.
    let pressed: Vec<u32> = world
        .map_volumes
        .iter()
        .filter_map(|v| match v.kind {
            crate::MapVolumeKind::Button { moves } if moves != 0 => Some((v, moves)),
            _ => None,
        })
        .filter(|(v, _)| {
            presses.iter().any(|press| {
                press.edge
                    && players
                        .iter()
                        .any(|(id, p)| id.0 == press.client && crate::map_pieces::touching(v.min, v.max, *p))
            })
        })
        .map(|(_, moves)| moves)
        .collect();
    for group in pressed {
        let props = world.sandbox_movers.iter().filter(|m| m.group == group).count();
        diag::info!(Sim, "map button pressed: {props} moving props of folder {group:08x} set going");
        set_going(world, group);
    }
    let mut movers = std::mem::take(&mut world.sandbox_movers);
    for m in &mut movers {
        let Some(index) = world.sandbox_props.iter().position(|p| p.id == m.prop) else { continue };
        let at = world.sandbox_props[index].origin;
        let near = |reach: f32| {
            players.iter().any(|(_, p)| {
                let d = [p[0] - at[0], p[1] - at[1], (p[2] + 36.0) - at[2]];
                d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < reach * reach
            })
        };
        let wait_ms = (m.mover.wait.max(0.0) * 1000.0) as i32;
        match m.mover.trigger {
            MoverTrigger::Use => {
                let used = presses.iter().any(|press| {
                    press.edge && players.iter().any(|(id, p)| id.0 == press.client && {
                        let d = [p[0] - at[0], p[1] - at[1], (p[2] + 36.0) - at[2]];
                        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < USE_REACH * USE_REACH
                    })
                });
                if used {
                    m.dir = if m.dir > 0 || (m.dir == 0 && m.t >= 0.5) { -1 } else { 1 };
                } else if m.dir == 0 && m.t >= 1.0 && wait_ms > 0 {
                    m.rest_ms -= msec;
                    if m.rest_ms <= 0 {
                        m.dir = -1;
                    }
                }
            }
            MoverTrigger::Touch => {
                if near(TOUCH_REACH) {
                    if m.t < 1.0 {
                        m.dir = 1;
                    }
                    m.rest_ms = wait_ms.max(500);
                } else if m.dir == 0 && m.t > 0.0 {
                    m.rest_ms -= msec;
                    if m.rest_ms <= 0 {
                        m.dir = -1;
                    }
                }
            }
            MoverTrigger::Loop => {
                if m.dir == 0 {
                    m.rest_ms -= msec;
                    if m.rest_ms <= 0 {
                        m.dir = if m.t >= 1.0 { -1 } else { 1 };
                    }
                }
            }
        }
        if m.dir == 0 {
            continue;
        }
        let step = msec as f32 / 1000.0 / m.mover.seconds.max(0.05);
        m.t = (m.t + step * f32::from(m.dir)).clamp(0.0, 1.0);
        if m.t <= 0.0 || m.t >= 1.0 {
            m.dir = 0;
            m.rest_ms = wait_ms;
        }
        // Eased at both ends.
        let s = m.t * m.t * (3.0 - 2.0 * m.t);
        let origin = std::array::from_fn(|a| m.home[a] + m.mover.offset[a] * s);
        world.sandbox_props[index].yaw = (m.home_yaw + m.mover.turn * s).rem_euclid(360.0);
        crate::sandbox::move_prop_to(world, index, origin);
    }
    world.sandbox_movers = movers;
}

//! Pieces of the map that move while it is played: doors, bridges, lifts.
//! Their surfaces belong to the world's own vertices, so moving one rewrites
//! its vertices in place.

use std::sync::Arc;

use bevy::math::{Mat3, Quat, Vec3};
use bevy::prelude::*;

use crate::WorldScene;

/// Below this a piece is out of the game and not drawn.
const GONE: f32 = -10_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    origin: Vec3,
    turn: Quat,
}

/// World vertices as they are now, for the graphics card: first vertex and
/// the bytes from there. The number changes with every change.
#[derive(Resource, Clone, Default)]
pub struct MovedBrushes {
    pub revision: u64,
    pub patches: Arc<Vec<(u32, Vec<u8>)>>,
    pub(crate) shown: Vec<u16>,
    map: Option<Arc<Vec<assets::MovingBrush>>>,
    drawn: Vec<Option<Pose>>,
    ghost: bool,
}

fn pose(origin: [f32; 3], angles: [f32; 3]) -> Pose {
    let axis = math_iw4::angles_to_axis(angles);
    let turn = Quat::from_mat3(&Mat3::from_cols(
        axis[0].into(),
        axis[1].into(),
        axis[2].into(),
    ));
    Pose {
        origin: origin.into(),
        turn: turn.normalize(),
    }
}

fn write(brush: &assets::MovingBrush, at: Pose, patches: &mut Vec<(u32, Vec<u8>)>) {
    let mut next = u32::MAX;
    for (index, bytes, local) in &brush.vertices {
        let mut bytes = *bytes;
        let to = at.origin + at.turn * Vec3::from(*local);
        for (cell, value) in bytes.chunks_exact_mut(4).zip(to.to_array()) {
            cell.copy_from_slice(&value.to_le_bytes());
        }
        match patches.last_mut().filter(|_| next == *index) {
            Some((_, run)) => run.extend_from_slice(&bytes),
            None => patches.push((*index, bytes.to_vec())),
        }
        next = index + 1;
    }
}

pub(crate) fn move_brushes(
    scene: Option<Res<WorldScene>>,
    presented: Option<Res<net::PresentedSnapshot>>,
    local: Option<Res<net::LocalPresentClient>>,
    mut moved: ResMut<MovedBrushes>,
) {
    let Some(scene) = scene else {
        return;
    };
    if moved
        .map
        .as_ref()
        .is_none_or(|map| !Arc::ptr_eq(map, &scene.moving_brushes))
    {
        moved.map = Some(Arc::clone(&scene.moving_brushes));
        moved.drawn = vec![None; scene.moving_brushes.len()];
        moved.patches = Arc::default();
        moved.shown.clear();
        moved.revision += 1;
    }
    if scene.moving_brushes.is_empty() {
        return;
    }
    let Some(snapshot) = presented.as_ref().and_then(|p| p.snapshot()) else {
        return;
    };
    let ahead = presented
        .as_ref()
        .zip(local.as_ref())
        .and_then(|(p, id)| p.carried_ahead(id.0));
    let ghost = local.as_ref().is_some_and(|id| {
        let zombies = snapshot.meta.zombies.as_ref();
        zombies.is_some_and(|z| z.players.iter().any(|p| p.id == id.0 && p.is_ghost()))
    });
    let mut changed = std::mem::replace(&mut moved.ghost, ghost) != ghost;
    let glide = presented.as_ref().map(|p| p.glide());
    for mover in &snapshot.meta.script_movers {
        let ordinal = mover.id.to_wire();
        for (brush, drawn) in scene
            .moving_brushes
            .iter()
            .zip(&mut moved.drawn)
            .filter(|(b, _)| b.ordinal == ordinal)
        {
            let (base, angles) = (mover.state.tr_base, mover.state.apos_tr_base);
            let at = match ahead.filter(|_| mover.state.tr_delta != [0.0; 3]) {
                // It carries the player: always right under them.
                Some(ahead) => pose(std::array::from_fn(|i| base[i] + ahead[i]), angles),
                None => {
                    let (origin, angles) = glide
                        .and_then(|g| g.mover(ordinal))
                        .unwrap_or((base, angles));
                    pose(origin, angles)
                }
            };
            changed |= *drawn != Some(at);
            *drawn = Some(at);
        }
    }
    if !changed {
        return;
    }
    let mut patches = Vec::new();
    let mut shown = Vec::new();
    for (brush, drawn) in scene.moving_brushes.iter().zip(&moved.drawn) {
        let here = sim::zombies_map::is_shown(brush.ordinal, ghost);
        let Some(drawn) = drawn.filter(|d| d.origin.z > GONE && here) else {
            continue;
        };
        write(brush, drawn, &mut patches);
        shown.push(brush.model);
    }
    moved.patches = Arc::new(patches);
    moved.shown = shown;
    moved.revision += 1;
}

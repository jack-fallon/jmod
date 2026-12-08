//! Player clip in Sandbox: MW2's maps put `CONTENTS_PLAYERCLIP` brushes both
//! where nothing is drawn (the walls at a map's edge, the caps over its
//! roofs) and over drawn things that have no collision of their own (ramps
//! over stairs, boxes round railings, fences, props). Sandbox lets players
//! out of the map, so each such brush is cut down to the top of what is
//! drawn inside it: over a railing it stays as tall as the railing, in the
//! open it sinks to the ground and is gone.

use std::collections::HashMap;

use asset_world::{ClipCollision, WorldDraw};
use bevy::mesh::{Indices, Mesh, VertexAttributeValues};

use crate::session_load::PreparedWorld;

const CONTENTS_PLAYERCLIP: u32 = 0x1_0000;
/// What else stops a player (solid, glass and the rest of
/// `MASK_PLAYER_SOLID` but bodies): a brush with any of these is not only
/// player clip and stays whole.
const OTHER_PLAYER_SOLID: u32 = 0x0080_0011;
/// Side of the cells brushes are binned in, in the ground plane (units).
const CELL: f32 = 256.0;
/// Clip left over drawn geometry, so a foot on a railing's top does not
/// sink into its mesh.
const MARGIN: f32 = 1.0;

/// How the player clip was cut, for the log.
#[derive(Debug, Default)]
pub struct Trimmed {
    pub brushes: usize,
    pub lowered: usize,
    pub removed: usize,
}

/// Cuts every player-clip-only brush of `clip` down to the drawn geometry
/// inside it: the world's surfaces (but its sky) and its static models.
pub fn trim(
    clip: &mut ClipCollision,
    world: &PreparedWorld,
    sky_material: &dyn Fn(usize) -> bool,
) -> Trimmed {
    let mut targets: Vec<(usize, [f32; 3], [f32; 3])> = Vec::new();
    for (index, brush) in clip.brushes.iter().enumerate() {
        if brush.contents & CONTENTS_PLAYERCLIP == 0 || brush.contents & OTHER_PLAYER_SOLID != 0 {
            continue;
        }
        let Some((min, max)) = axial_bounds(&brush.planes) else {
            continue;
        };
        targets.push((index, min, max));
    }
    let mut report = Trimmed {
        brushes: targets.len(),
        ..Trimmed::default()
    };
    if targets.is_empty() {
        return report;
    }
    let cell = |x: f32, y: f32| [(x / CELL).floor() as i32, (y / CELL).floor() as i32];
    let mut cells: HashMap<[i32; 2], Vec<u32>> = HashMap::new();
    for (slot, (_, min, max)) in targets.iter().enumerate() {
        let (lo, hi) = (cell(min[0], min[1]), cell(max[0], max[1]));
        // A brush the size of the map would land in every cell; it is a
        // boundary in any case.
        if (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) > 4096 {
            continue;
        }
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                cells.entry([x, y]).or_default().push(slot as u32);
            }
        }
    }
    // The highest drawn point inside each target, if any.
    let mut tops: Vec<Option<f32>> = vec![None; targets.len()];
    let mut visit = |tri: [[f32; 3]; 3]| {
        let lo = [0, 1].map(|a| tri[0][a].min(tri[1][a]).min(tri[2][a]));
        let hi = [0, 1].map(|a| tri[0][a].max(tri[1][a]).max(tri[2][a]));
        let (clo, chi) = (cell(lo[0], lo[1]), cell(hi[0], hi[1]));
        if (chi[0] - clo[0] + 1) * (chi[1] - clo[1] + 1) > 4096 {
            return;
        }
        let mut seen: Vec<u32> = Vec::new();
        for x in clo[0]..=chi[0] {
            for y in clo[1]..=chi[1] {
                let Some(list) = cells.get(&[x, y]) else {
                    continue;
                };
                for &slot in list {
                    if seen.contains(&slot) {
                        continue;
                    }
                    seen.push(slot);
                    let (_, min, max) = targets[slot as usize];
                    if lo[0] > max[0] || hi[0] < min[0] || lo[1] > max[1] || hi[1] < min[1] {
                        continue;
                    }
                    if let Some(z) = highest_inside(tri, min, max) {
                        let top = &mut tops[slot as usize];
                        *top = Some(top.map_or(z, |t: f32| t.max(z)));
                    }
                }
            }
        }
    };
    if let Some(draw) = world.draw.as_ref() {
        world_triangles(draw, sky_material, &mut visit);
    }
    static_model_triangles(world, &targets, &mut visit);

    for (slot, (index, min, max)) in targets.iter().enumerate() {
        let brush = &mut clip.brushes[*index];
        match tops[slot] {
            Some(top) if top + MARGIN >= max[2] => {}
            Some(top) if top + MARGIN > min[2] + MARGIN => {
                set_top(&mut brush.planes, top + MARGIN);
                report.lowered += 1;
            }
            // Nothing drawn inside, or only the ground under it.
            _ => {
                brush.contents &= !CONTENTS_PLAYERCLIP;
                report.removed += 1;
            }
        }
    }
    report
}

/// A brush's axis-aligned bounds: its first six planes are the box.
fn axial_bounds(planes: &[[f32; 4]]) -> Option<([f32; 3], [f32; 3])> {
    let box_planes = planes.get(..6)?;
    let axis = |plane: &[f32; 4], a: usize, sign: f32| {
        (0..3).all(|k| (plane[k] - if k == a { sign } else { 0.0 }).abs() < 1.0e-4)
    };
    let mut min = [f32::NAN; 3];
    let mut max = [f32::NAN; 3];
    for plane in box_planes {
        for a in 0..3 {
            if axis(plane, a, 1.0) {
                max[a] = plane[3];
            } else if axis(plane, a, -1.0) {
                min[a] = -plane[3];
            }
        }
    }
    (min.iter().chain(&max).all(|v| v.is_finite()) && (0..3).all(|a| min[a] < max[a]))
        .then_some((min, max))
}

/// Lowers a brush's top: its `+z` box plane.
fn set_top(planes: &mut [[f32; 4]], top: f32) {
    if let Some(plane) = planes
        .iter_mut()
        .take(6)
        .find(|p| p[2] > 0.9999 && p[0].abs() < 1.0e-4 && p[1].abs() < 1.0e-4)
    {
        plane[3] = plane[3].min(top);
    }
}

/// The highest point where the drawn triangle actually intersects the brush.
/// A roof directly above a movement barrier cannot justify that barrier.
fn highest_inside(tri: [[f32; 3]; 3], min: [f32; 3], max: [f32; 3]) -> Option<f32> {
    // The triangle cut to the volume: a convex polygon, whose highest
    // point is a corner since height is linear over the triangle.
    let mut poly: Vec<[f32; 3]> = tri.to_vec();
    for (axis, bound, keep_below) in [
        (0, min[0], false),
        (0, max[0], true),
        (1, min[1], false),
        (1, max[1], true),
        (2, min[2], false),
        (2, max[2], true),
    ] {
        let inside = |p: &[f32; 3]| {
            if keep_below {
                p[axis] <= bound
            } else {
                p[axis] >= bound
            }
        };
        let mut out = Vec::with_capacity(poly.len() + 2);
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if inside(&a) {
                out.push(a);
            }
            if inside(&a) != inside(&b) {
                let t = (bound - a[axis]) / (b[axis] - a[axis]);
                out.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t));
            }
        }
        poly = out;
        if poly.is_empty() {
            return None;
        }
    }
    poly.iter().map(|p| p[2]).reduce(f32::max)
}

/// Every drawn world triangle but the sky's.
fn world_triangles(
    draw: &WorldDraw,
    sky_material: &dyn Fn(usize) -> bool,
    visit: &mut dyn FnMut([[f32; 3]; 3]),
) {
    for (surface, &(start, count)) in draw.surface_index_ranges.iter().enumerate() {
        if draw
            .surface_materials
            .get(surface)
            .copied()
            .flatten()
            .is_some_and(|material| sky_material(material))
        {
            continue;
        }
        let Some(indices) = draw
            .packed_indices
            .get(start as usize..(start + count) as usize)
        else {
            continue;
        };
        for tri in indices.chunks_exact(3) {
            let corner = |i: u32| draw.positions.get(i as usize).copied();
            if let (Some(a), Some(b), Some(c)) = (corner(tri[0]), corner(tri[1]), corner(tri[2])) {
                visit([a, b, c]);
            }
        }
    }
}

/// The triangles of every static model whose bounds reach a target brush,
/// placed in the world.
fn static_model_triangles(
    world: &PreparedWorld,
    targets: &[(usize, [f32; 3], [f32; 3])],
    visit: &mut dyn FnMut([[f32; 3]; 3]),
) {
    // Each mesh's corners and triangles, once.
    let local: Vec<(Vec<[f32; 3]>, Vec<[u32; 3]>)> = world
        .static_model_meshes
        .iter()
        .map(|mesh| {
            let mut points = Vec::new();
            let mut tris = Vec::new();
            for surface in mesh.surfaces() {
                let base = points.len() as u32;
                let Some((surface_points, surface_tris)) = mesh_triangles(&surface.mesh) else {
                    continue;
                };
                points.extend(surface_points);
                tris.extend(surface_tris.into_iter().map(|t| t.map(|i| i + base)));
            }
            (points, tris)
        })
        .collect();
    let bounds: Vec<Option<([f32; 3], [f32; 3])>> = local
        .iter()
        .map(|(points, _)| {
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for p in points {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
            (!points.is_empty()).then_some((lo, hi))
        })
        .collect();
    for placement in world.static_model_instances.iter().flatten() {
        let Some((points, tris)) = local.get(placement.mesh) else {
            continue;
        };
        let Some((lo, hi)) = bounds[placement.mesh] else {
            continue;
        };
        // As the renderer places it.
        let place = |p: [f32; 3]| {
            placement
                .transform
                .transform_point(bevy::math::Vec3::from_array(p))
                .to_array()
        };
        // The placed bounds, from the local box's corners.
        let mut wlo = [f32::MAX; 3];
        let mut whi = [f32::MIN; 3];
        for corner in 0..8 {
            let p = place([0, 1, 2].map(|a| if corner >> a & 1 == 0 { lo[a] } else { hi[a] }));
            for a in 0..3 {
                wlo[a] = wlo[a].min(p[a]);
                whi[a] = whi[a].max(p[a]);
            }
        }
        let reaches = targets
            .iter()
            .any(|(_, min, max)| (0..3).all(|a| wlo[a] <= max[a] && whi[a] >= min[a]));
        if !reaches {
            continue;
        }
        let placed: Vec<[f32; 3]> = points.iter().map(|&p| place(p)).collect();
        for t in tris {
            visit(t.map(|i| placed[i as usize]));
        }
    }
}

/// A surface mesh's positions and triangles.
fn mesh_triangles(mesh: &Mesh) -> Option<(Vec<[f32; 3]>, Vec<[u32; 3]>)> {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let indices: Vec<u32> = match mesh.indices()? {
        Indices::U16(list) => list.iter().map(|&i| u32::from(i)).collect(),
        Indices::U32(list) => list.clone(),
    };
    let tris = indices
        .chunks_exact(3)
        .filter(|t| t.iter().all(|&i| (i as usize) < points.len()))
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    Some((points.clone(), tris))
}

#[cfg(test)]
mod tests {
    use super::highest_inside;

    #[test]
    fn roof_above_brush_does_not_hold_up_player_clip() {
        let min = [0.0; 3];
        let max = [10.0; 3];
        let roof = [[0.0, 0.0, 20.0], [10.0, 0.0, 20.0], [5.0, 10.0, 20.0]];
        assert_eq!(highest_inside(roof, min, max), None);
        let railing = roof.map(|[x, y, _]| [x, y, 5.0]);
        assert_eq!(highest_inside(railing, min, max), Some(5.0));
        let sloped = [railing[0], roof[1], railing[2]];
        assert_eq!(highest_inside(sloped, min, max), Some(10.0));
    }
}

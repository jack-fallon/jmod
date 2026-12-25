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
/// Width of the columns a long brush is cut into, so each part is only as
/// tall as what is drawn under it: one tall building inside a map-edge
/// brush must not hold the whole brush up over open ground.
const COLUMN: f32 = 64.0;
/// Most columns one brush is cut into; longer brushes get wider columns.
const MAX_COLUMNS: usize = 256;
/// Highest brush index the collision tables can hold.
const MAX_BRUSHES: usize = u16::MAX as usize;

/// How the player clip was cut, for the log.
#[derive(Debug, Default)]
pub struct Trimmed {
    pub brushes: usize,
    pub lowered: usize,
    pub removed: usize,
    /// Brushes cut into columns of different heights.
    pub split: usize,
    /// Brushes of moving objects, which are not part of the world.
    pub moving: usize,
}

/// Which brushes the world's own tree reaches (all, for a map with none).
/// The leaf table alone is not enough: BO2 lists its moving objects' brushes
/// in a leaf no node leads to.
fn world_brushes(clip: &ClipCollision) -> Vec<bool> {
    let whole = clip.leaves.is_empty() || clip.nodes.is_empty();
    let mut out = vec![whole; clip.brushes.len()];
    if whole {
        return out;
    }
    let everywhere = [1.0e9_f32; 3];
    for leaf in super::in_place::leaves_touching(clip, everywhere.map(|v| -v), everywhere) {
        let Some(leaf) = clip.leaves.get(leaf) else { continue };
        let first = leaf.first_brush as usize;
        let list = clip.leafbrushes.get(first..first + usize::from(leaf.num_brushes));
        for &index in list.unwrap_or_default() {
            if let Some(held) = out.get_mut(usize::from(index)) {
                *held = true;
            }
        }
    }
    out
}

/// Cuts every player-clip-only brush of `clip` down to the drawn geometry
/// inside it: the world's surfaces (but its sky) and its static models.
pub fn trim(
    clip: &mut ClipCollision,
    world: &PreparedWorld,
    sky_material: &dyn Fn(usize) -> bool,
) -> Trimmed {
    // One target per column of each player-clip-only brush; a brush's
    // columns are consecutive, listed in `columns` as (brush, first, count).
    let mut targets: Vec<(usize, [f32; 3], [f32; 3])> = Vec::new();
    let mut columns: Vec<(usize, usize, usize)> = Vec::new();
    let mut report = Trimmed::default();
    let in_world = world_brushes(clip);
    for (index, brush) in clip.brushes.iter_mut().enumerate() {
        if brush.contents & CONTENTS_PLAYERCLIP == 0 || brush.contents & OTHER_PLAYER_SOLID != 0 {
            continue;
        }
        if !in_world[index] {
            // A moving object's brush stands round the map's origin, not
            // where it is: what is drawn there says nothing about it, and
            // cut into columns it would fill the middle of the map.
            brush.contents &= !CONTENTS_PLAYERCLIP;
            report.moving += 1;
            continue;
        }
        let Some((min, max)) = axial_bounds(&brush.planes) else {
            continue;
        };
        let first = targets.len();
        // A sloped top (a ramp over stairs) stays whole: cut to what is
        // drawn, its columns would turn the ramp back into steps.
        if flat_topped(&brush.planes) {
            targets.extend(column_boxes(min, max).into_iter().map(|(lo, hi)| (index, lo, hi)));
        } else {
            targets.push((index, min, max));
        }
        columns.push((index, first, targets.len() - first));
    }
    report.brushes = columns.len();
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
    script_model_boxes(world, &mut visit);

    let mut added: Vec<asset_world::ClipBrush> = Vec::new();
    let existing = clip.brushes.len();
    for &(index, first, count) in &columns {
        let cut = |slot: usize| cut_height(tops[slot], targets[slot].1[2], targets[slot].2[2]);
        let heights: Vec<Option<f32>> = (first..first + count).map(cut).collect();
        let whole_max = targets[first..first + count].iter().map(|t| t.2[2]).fold(f32::MIN, f32::max);
        let tallest = heights.iter().flatten().copied().reduce(f32::max);
        let even = heights.iter().all(|h| *h == heights[0]);
        let brush = &mut clip.brushes[index];
        let no_room = existing + added.len() + count > MAX_BRUSHES;
        if count == 1 || even || no_room {
            // One height for the whole brush.
            match tallest {
                Some(top) if top >= whole_max => {}
                Some(top) => {
                    set_top(&mut brush.planes, top);
                    report.lowered += 1;
                }
                None => {
                    brush.contents &= !CONTENTS_PLAYERCLIP;
                    report.removed += 1;
                }
            }
            continue;
        }
        // Columns of different heights: the brush goes and each standing
        // column (runs of equal height merged) takes its place.
        let template = brush.clone();
        brush.contents &= !CONTENTS_PLAYERCLIP;
        report.split += 1;
        let mut run: Option<(usize, Option<f32>)> = None;
        let flush = |from: usize, to: usize, height: Option<f32>, added: &mut Vec<asset_world::ClipBrush>| {
            let Some(top) = height else { return };
            let lo = targets[first + from].1;
            let hi = targets[first + to].2;
            let mut part = template.clone();
            set_box(&mut part.planes, [lo[0], lo[1], lo[2]], [hi[0], hi[1], top.min(hi[2])]);
            added.push(part);
        };
        let row_of = |i: usize| targets[first + i].1[1].to_bits();
        for i in 0..count {
            match run {
                Some((start, h)) if h == heights[i] && row_of(start) == row_of(i) => {}
                Some((start, h)) => {
                    flush(start, i - 1, h, &mut added);
                    run = Some((i, heights[i]));
                }
                None => run = Some((i, heights[i])),
            }
        }
        if let Some((start, h)) = run {
            flush(start, count - 1, h, &mut added);
        }
    }
    let skipped = super::in_place::add_brushes(clip, added);
    if skipped > 0 {
        diag::warn!(World, "sandbox: player clip: {skipped} column brushes did not fit");
    }
    report
}

/// Where a column's clip ends: `None` when nothing drawn stands in it (or
/// only the ground under it), else the top of what is drawn (capped at the
/// brush's own top).
fn cut_height(top: Option<f32>, min_z: f32, max_z: f32) -> Option<f32> {
    match top {
        Some(top) if top + MARGIN >= max_z => Some(max_z),
        Some(top) if top + MARGIN > min_z + MARGIN => Some(top + MARGIN),
        _ => None,
    }
}

/// A box's columns, at most [`MAX_COLUMNS`], in rows of increasing y.
fn column_boxes(min: [f32; 3], max: [f32; 3]) -> Vec<([f32; 3], [f32; 3])> {
    let (dx, dy) = (max[0] - min[0], max[1] - min[1]);
    let mut width = COLUMN;
    let count = |w: f32| ((dx / w).ceil().max(1.0) as usize, (dy / w).ceil().max(1.0) as usize);
    while {
        let (nx, ny) = count(width);
        nx * ny > MAX_COLUMNS
    } {
        width *= 2.0;
    }
    let (nx, ny) = count(width);
    let mut out = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        let y0 = min[1] + j as f32 * width;
        let y1 = if j + 1 == ny { max[1] } else { y0 + width };
        for i in 0..nx {
            let x0 = min[0] + i as f32 * width;
            let x1 = if i + 1 == nx { max[0] } else { x0 + width };
            out.push(([x0, y0, min[2]], [x1, y1, max[2]]));
        }
    }
    out
}

/// Whether the only plane facing up is the box's own top.
fn flat_topped(planes: &[[f32; 4]]) -> bool {
    planes.iter().skip(6).all(|p| p[2] <= 0.01)
}

/// Sets a brush's six box planes to `min`..`max`.
fn set_box(planes: &mut [[f32; 4]], min: [f32; 3], max: [f32; 3]) {
    for plane in planes.iter_mut().take(6) {
        for a in 0..3 {
            let axial = (0..3).all(|k| (plane[k].abs() > 0.9999) == (k == a));
            if axial {
                plane[3] = if plane[a] > 0.0 { max[a] } else { -min[a] };
            }
        }
    }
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

/// Script models (the destructible cars and trucks, toys, crates): each
/// one's box, placed, as triangles. Their own collision is rough (bone
/// boxes), so the player clip the map puts round them must stay.
fn script_model_boxes(world: &PreparedWorld, visit: &mut dyn FnMut([[f32; 3]; 3])) {
    use asset_world::MapXModelSceneAsset as A;
    // The 12 triangles of a box, as corner numbers (bit a set: max on axis a).
    const FACES: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    for instance in &world.script_model_instances {
        let Some(asset) = world.map_xmodel_scene_assets.get(&instance.current_model) else {
            continue;
        };
        let skel = match asset {
            A::Iw4(skel) | A::Iw5(skel) | A::T5(skel) => skel,
            A::Unavailable { .. } => continue,
        };
        let Some((lo, hi)) = skel.bounds else {
            continue;
        };
        let corner = |c: usize| {
            let local = [0, 1, 2].map(|a| if c >> a & 1 == 0 { lo[a] } else { hi[a] });
            instance.transform.transform_point(bevy::math::Vec3::from_array(local)).to_array()
        };
        let corners: Vec<[f32; 3]> = (0..8).map(corner).collect();
        for [a, b, c, d] in FACES {
            visit([corners[a], corners[b], corners[c]]);
            visit([corners[a], corners[c], corners[d]]);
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
    use super::{column_boxes, cut_height, highest_inside, set_box, world_brushes, MAX_COLUMNS};

    #[test]
    fn a_moving_objects_brush_is_not_the_worlds() {
        let mut clip = asset_world::ClipCollision::default();
        clip.brushes = vec![super::super::clip::box_brush([0.0; 3], [1.0; 3], 0); 3];
        assert_eq!(world_brushes(&clip), [true; 3]);
        clip.leafbrushes = vec![2, 0, 1];
        let leaf = |first_brush| asset_world::ClipBspLeaf { first_brush, num_brushes: 1, first_coll_aabb_index: 0, coll_aabb_count: 0 };
        // Two leaves the tree reaches, and one it does not.
        clip.leaves = vec![leaf(0), leaf(1), leaf(2)];
        clip.nodes = vec![asset_world::ClipBspNode { plane: [1.0, 0.0, 0.0, 0.0], children: [-1, -2] }];
        assert_eq!(world_brushes(&clip), [true, false, true]);
    }

    #[test]
    fn long_brush_is_cut_into_columns_that_cover_it() {
        let cols = column_boxes([0.0, 0.0, 0.0], [1000.0, 32.0, 512.0]);
        assert_eq!(cols.len(), 16);
        assert_eq!(cols[0].0, [0.0, 0.0, 0.0]);
        assert_eq!(cols[15].1, [1000.0, 32.0, 512.0]);
        for w in cols.windows(2) {
            assert_eq!(w[0].1[0], w[1].0[0]);
        }
        let huge = column_boxes([0.0; 3], [100_000.0, 100_000.0, 10.0]);
        assert!(huge.len() <= MAX_COLUMNS);
    }

    #[test]
    fn column_height_follows_what_is_drawn() {
        assert_eq!(cut_height(None, 0.0, 512.0), None);
        assert_eq!(cut_height(Some(0.0), 0.0, 512.0), None);
        assert_eq!(cut_height(Some(100.0), 0.0, 512.0), Some(101.0));
        assert_eq!(cut_height(Some(600.0), 0.0, 512.0), Some(512.0));
    }

    #[test]
    fn set_box_moves_all_six_planes() {
        let mut planes = vec![
            [1.0, 0.0, 0.0, 10.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 10.0],
            [0.0, -1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 10.0],
            [0.0, 0.0, -1.0, 0.0],
        ];
        set_box(&mut planes, [2.0, 3.0, 4.0], [5.0, 6.0, 7.0]);
        assert_eq!(super::axial_bounds(&planes), Some(([2.0, 3.0, 4.0], [5.0, 6.0, 7.0])));
    }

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

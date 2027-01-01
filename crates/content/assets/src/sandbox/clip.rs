use std::sync::Arc;

use std::collections::HashMap;

use asset_world::{
    ClipBrush, ClipBspLeaf, ClipBspNode, ClipCmodel, ClipCollision, ClipMapMaterial,
};
use clipmap_iw4::{ClipAabbNode, ClipMeshTables, ClipPartition, VERTS_PER_SEGMENT};

use super::layout::Block;
use super::props::PropDef;

/// Solid world brush contents.
const CONTENTS_SOLID: u32 = 0x1;

/// Surface type props report to footsteps and impacts.
const PROP_SURFACE_FLAGS: u32 = 0x00d0_0000;

/// Collision for the blocks: one axial brush each, all in a single leaf that
/// both sides of a lone node fall into. Triangles (Skate parks) become the
/// leaf's mesh collision, `tri_flags` their surface type.
/// Brushes one leaf can hold (its brush list is 16-bit).
const LEAF_BRUSHES: usize = 65_000;

pub fn build(
    blocks: &[(Block, u32)],
    pasted: &[ClipBrush],
    pasted_tris: &[([[f32; 3]; 3], u32, u32)],
    tris: &[[[f32; 3]; 3]],
    tri_flags: u32,
    materials: Vec<ClipMapMaterial>,
) -> ClipCollision {
    // The host's terrain triangles come as thin brushes while they fit in
    // the leaf; a whole retail map has too many, so they collide as a mesh.
    let tris_as_brushes = blocks.len() + pasted.len() + pasted_tris.len() <= LEAF_BRUSHES;
    let mut mesh_tris: Vec<([[f32; 3]; 3], u32, u32)> =
        tris.iter().map(|t| (*t, CONTENTS_SOLID, tri_flags)).collect();
    let mut tri_brushes = Vec::new();
    for &(corners, contents, flags) in pasted_tris {
        if tris_as_brushes {
            tri_brushes.extend(super::piece::triangle_brush(corners, contents, flags));
        } else {
            mesh_tris.push((corners, contents, flags));
        }
    }
    if !tris_as_brushes {
        diag::info!(World, "sandbox: {} host mesh triangles collide as a mesh", pasted_tris.len());
    }
    let pasted: Vec<ClipBrush> = pasted.iter().cloned().chain(tri_brushes).collect();
    let pasted = pasted.as_slice();
    let tris: Vec<[[f32; 3]; 3]> = mesh_tris.iter().map(|t| t.0).collect();
    let tris = tris.as_slice();
    let mut brushes = Vec::with_capacity(blocks.len() + pasted.len());
    let mut mins = [f32::INFINITY; 3];
    let mut maxs = [f32::NEG_INFINITY; 3];
    for (block, surface_flags) in blocks {
        for axis in 0..3 {
            mins[axis] = mins[axis].min(block.min[axis]);
            maxs[axis] = maxs[axis].max(block.max[axis]);
        }
        let mut brush = box_brush(block.min, block.max, *surface_flags);
        if let Some(slope) = block.slope_plane() {
            brush.planes.push(slope);
            brush.plane_surface_flags.push(*surface_flags);
        }
        if block.shape == Some(super::layout::Shape::Sphere) {
            for plane in block.sphere_planes() {
                brush.planes.push(plane);
                brush.plane_surface_flags.push(*surface_flags);
            }
        }
        if block.shape == Some(super::layout::Shape::Cylinder) {
            for plane in block.cylinder_planes() {
                brush.planes.push(plane);
                brush.plane_surface_flags.push(*surface_flags);
            }
        }
        brushes.push(brush);
    }
    for brush in pasted {
        if let Some((lo, hi)) = super::piece::brush_bounds(brush) {
            for axis in 0..3 {
                mins[axis] = mins[axis].min(lo[axis]);
                maxs[axis] = maxs[axis].max(hi[axis]);
            }
        }
        brushes.push(brush.clone());
    }
    for point in tris.iter().flatten() {
        for axis in 0..3 {
            mins[axis] = mins[axis].min(point[axis]);
            maxs[axis] = maxs[axis].max(point[axis]);
        }
    }
    let mesh = mesh_tables(&mesh_tris);
    let roots = u16::from(!mesh.aabb_trees.is_empty());
    let count = brushes.len();
    ClipCollision {
        brushes,
        nodes: vec![ClipBspNode {
            plane: [0.0, 0.0, 1.0, -1.0e6],
            children: [-1, -1],
        }],
        leaves: vec![ClipBspLeaf {
            first_brush: 0,
            num_brushes: count as u16,
            first_coll_aabb_index: 0,
            coll_aabb_count: roots,
        }],
        leafbrushes: (0..count as u16).collect(),
        mesh: Arc::new(mesh),
        tri_material_index: Vec::new(),
        materials,
        cmodels: vec![ClipCmodel {
            mins,
            maxs,
            radius: radius(mins, maxs),
            first_brush: 0,
            num_brushes: count as u16,
        }],
        static_models: Vec::new(),
    }
}

/// Gives each prop with a box a brush in its own space and a cmodel of its
/// own, outside every leaf, so it only collides where a spawned prop links it:
/// one per size in [`super::props::PROP_SCALES`], in order, from `cmodel`
/// (a prop grown with the physics gun links the cmodel for its size).
pub fn append_props(clip: &mut ClipCollision, props: &mut [PropDef]) {
    'props: for prop in props.iter_mut() {
        let Some((lo, hi)) = prop.collision else {
            continue;
        };
        let first = clip.cmodels.len() as u32;
        for scale in super::props::PROP_SCALES {
            let (Ok(leaf_index), Ok(brush_index)) = (
                u32::try_from(clip.leafbrushes.len()),
                u16::try_from(clip.brushes.len()),
            ) else {
                break 'props;
            };
            let (lo, hi) = (lo.map(|v| v * scale), hi.map(|v| v * scale));
            let boxes: Vec<([f32; 3], [f32; 3])> = if prop.parts.is_empty() {
                vec![(lo, hi)]
            } else {
                prop.parts.iter().map(|(a, b)| (a.map(|v| v * scale), b.map(|v| v * scale))).collect()
            };
            if usize::from(brush_index) + boxes.len() > usize::from(u16::MAX) {
                break 'props;
            }
            clip.cmodels.push(ClipCmodel {
                mins: lo,
                maxs: hi,
                radius: radius(lo, hi),
                first_brush: leaf_index,
                num_brushes: boxes.len() as u16,
            });
            for (n, (a, b)) in boxes.into_iter().enumerate() {
                clip.leafbrushes.push(brush_index + n as u16);
                clip.brushes.push(box_brush(a, b, PROP_SURFACE_FLAGS));
            }
        }
        prop.cmodel = Some(first);
    }
}

/// Appends one box brush and a cmodel of its own, outside every leaf, so it
/// collides only where something links it. Returns the cmodel handle.
pub fn append_box(clip: &mut ClipCollision, lo: [f32; 3], hi: [f32; 3]) -> Option<u32> {
    let first = u32::try_from(clip.cmodels.len()).ok()?;
    let leaf_index = u32::try_from(clip.leafbrushes.len()).ok()?;
    let brush_index = u16::try_from(clip.brushes.len()).ok()?;
    clip.cmodels.push(ClipCmodel {
        mins: lo,
        maxs: hi,
        radius: radius(lo, hi),
        first_brush: leaf_index,
        num_brushes: 1,
    });
    clip.leafbrushes.push(brush_index);
    clip.brushes.push(box_brush(lo, hi, PROP_SURFACE_FLAGS));
    Some(first)
}

/// Gives every brush of the map's text `text` that has a model's shape
/// (`BO2_MOVING_SOLID`) a cmodel with it, outside every leaf, and
/// the text its number. Returns how many.
pub(crate) fn append_models(
    clip: &mut ClipCollision,
    text: &str,
    models: &[(String, Arc<asset_model::ModelSkel>)],
) -> (String, usize) {
    let mut parts = text.split(asset_world::BO2_MOVING_SOLID);
    let mut out = parts.next().unwrap_or("").to_owned();
    // Pieces of one model share its brushes, but move each on its own.
    let mut shapes: HashMap<&str, Option<ClipCmodel>> = HashMap::new();
    let mut count = 0;
    for part in parts {
        let (name, rest) = part.split_once('"').unwrap_or((part, ""));
        let shape = shapes.entry(name).or_insert_with(|| {
            let (name, boxed) = name.strip_prefix("box ").map_or((name, false), |name| (name, true));
            if let Some((lo, hi)) = six(name).filter(|_| boxed) {
                return shape_of(clip, sides_of(lo, hi).into_iter());
            }
            let (of, without) = name.split_once("%-").unwrap_or((name, ""));
            let (_, skel) = models.iter().find(|(known, _)| known == name || asset_model::variant_of(known) == of)?;
            if boxed { shape_of(clip, box_around(skel).into_iter()) } else { model_shape(clip, skel, without) }
        });
        match shape {
            Some(shape) => {
                out += &format!("*{}\"", clip.cmodels.len());
                clip.cmodels.push(shape.clone());
                count += 1;
            }
            None => out += "\"",
        }
        out += rest;
    }
    (out, count)
}

/// The triangles that make a model solid, as brushes in its own space, but
/// for those of the bones in `without`, or within six numbers' box there.
fn model_shape(clip: &mut ClipCollision, skel: &asset_model::ModelSkel, without: &str) -> Option<ClipCmodel> {
    let out = |bone: usize| skel.bone_names.get(bone).is_some_and(|b| without.split(',').any(|w| w == b));
    let solid = skel.coll_surfs.iter().filter(|s| s.contents & CONTENTS_SOLID != 0 && !out(s.bone as usize));
    let cuts: Vec<_> = without.split(',').filter_map(six).collect();
    let cut = |tri: &[[f32; 3]; 3]| {
        let mid: [f32; 3] = std::array::from_fn(|a| (tri[0][a] + tri[1][a] + tri[2][a]) / 3.0);
        cuts.iter().any(|(lo, hi)| (0..3).all(|a| (lo[a]..hi[a]).contains(&mid[a])))
    };
    shape_of(clip, solid.flat_map(|s| &s.tris).filter_map(corners).filter(|tri| !cut(tri)))
}

/// A box told as its lowest corner and its highest.
fn six(text: &str) -> Option<([f32; 3], [f32; 3])> {
    let sides: Vec<f32> = text.split(' ').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [a, b, c, d, e, f] = <[f32; 6]>::try_from(sides).ok()?;
    Some(([a, b, c], [d, e, f]))
}

/// The sides of the box around a model.
fn box_around(skel: &asset_model::ModelSkel) -> Vec<[[f32; 3]; 3]> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for point in &skel.positions {
        for a in 0..3 {
            lo[a] = lo[a].min(point[a]);
            hi[a] = hi[a].max(point[a]);
        }
    }
    sides_of(lo, hi)
}

fn sides_of(lo: [f32; 3], hi: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
    let corner = |n: usize| std::array::from_fn(|a| if n >> a & 1 == 0 { lo[a] } else { hi[a] });
    // Each side's four, going round it as seen from outside.
    let sides = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let halves = sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]);
    halves.map(|tri| tri.map(corner)).collect()
}

fn shape_of(clip: &mut ClipCollision, tris: impl Iterator<Item = [[f32; 3]; 3]>) -> Option<ClipCmodel> {
    let first_brush = u32::try_from(clip.leafbrushes.len()).ok()?;
    let (mut mins, mut maxs) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut num_brushes = 0u16;
    for corners in tris {
        let Some(brush) = super::piece::triangle_brush(corners, CONTENTS_SOLID, PROP_SURFACE_FLAGS) else {
            continue;
        };
        let index = u16::try_from(clip.brushes.len()).ok()?;
        for corner in corners {
            for a in 0..3 {
                mins[a] = mins[a].min(corner[a] - 2.0);
                maxs[a] = maxs[a].max(corner[a] + 2.0);
            }
        }
        clip.brushes.push(brush);
        clip.leafbrushes.push(index);
        num_brushes += 1;
    }
    (num_brushes > 0).then(|| ClipCmodel {
        mins,
        maxs,
        radius: radius(mins, maxs),
        first_brush,
        num_brushes,
    })
}

/// Where the plane of a triangle meets the ones its two sides are measured
/// from.
fn corners(tri: &xmodel_runtime::CollTri) -> Option<[[f32; 3]; 3]> {
    let cross = |a: [f32; 4], b: [f32; 4]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let (n, s, t) = (tri.plane, tri.svec, tri.tvec);
    let (st, tn, ns) = (cross(s, t), cross(t, n), cross(n, s));
    let det = (0..3).map(|a| n[a] * st[a]).sum::<f32>();
    if det.abs() < 1.0e-9 {
        return None;
    }
    let at = |u: f32, v: f32| -> [f32; 3] {
        std::array::from_fn(|a| (n[3] * st[a] + (u + s[3]) * tn[a] + (v + t[3]) * ns[a]) / det)
    };
    let [a, b, c] = [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)];
    let (ab, ac): ([f32; 3], [f32; 3]) = (
        std::array::from_fn(|i| b[i] - a[i]),
        std::array::from_fn(|i| c[i] - a[i]),
    );
    // Wound so that it faces the way its plane does.
    let faces = (ab[1] * ac[2] - ab[2] * ac[1]) * n[0]
        + (ab[2] * ac[0] - ab[0] * ac[2]) * n[1]
        + (ab[0] * ac[1] - ab[1] * ac[0]) * n[2];
    Some(if faces > 0.0 { [a, b, c] } else { [a, c, b] })
}

#[test]
fn a_model_triangle_comes_back_as_its_corners() {
    let tri = xmodel_runtime::CollTri {
        plane: [0.0, 0.0, 1.0, 8.0],
        svec: [0.1, 0.0, 0.0, 0.2],
        tvec: [0.0, 0.05, 0.0, 0.0],
    };
    let found = corners(&tri).unwrap();
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-3);
    for want in [[2.0, 0.0, 8.0], [12.0, 0.0, 8.0], [2.0, 20.0, 8.0]] {
        assert!(found.iter().any(|c| near(*c, want)), "{want:?} in {found:?}");
    }
}

pub(crate) fn box_brush(min: [f32; 3], max: [f32; 3], surface_flags: u32) -> ClipBrush {
    ClipBrush {
        planes: vec![
            [1.0, 0.0, 0.0, max[0]],
            [-1.0, 0.0, 0.0, -min[0]],
            [0.0, 1.0, 0.0, max[1]],
            [0.0, -1.0, 0.0, -min[1]],
            [0.0, 0.0, 1.0, max[2]],
            [0.0, 0.0, -1.0, -min[2]],
        ],
        contents: CONTENTS_SOLID,
        plane_surface_flags: vec![surface_flags; 6],
        glass_encoded: 0,
    }
}

fn radius(mins: [f32; 3], maxs: [f32; 3]) -> f32 {
    let half = [0, 1, 2].map(|axis| (mins[axis].abs()).max(maxs[axis].abs()));
    (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt()
}

/// Triangles per partition (IW4 allows 255; small ones cull tighter).
const PARTITION_TRIS: usize = 64;

/// IW4 mesh collision for loose triangles: partitions of nearby triangles
/// (Morton order), their corners packed in 1024-vertex segments, a 4-way
/// AABB tree over them rooted at node 0. Edges two triangles share are
/// marked walkable so feet do not catch on the seams.
fn mesh_tables(tris: &[([[f32; 3]; 3], u32, u32)]) -> ClipMeshTables {
    let mut mesh = ClipMeshTables::default();
    if tris.is_empty() {
        return mesh;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in tris.iter().flat_map(|t| t.0.iter()) {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let morton = |t: &([[f32; 3]; 3], u32, u32)| {
        let t = &t.0;
        let mut code = 0u64;
        for a in 0..3 {
            let c = (t[0][a] + t[1][a] + t[2][a]) / 3.0;
            let q = (((c - lo[a]) / (hi[a] - lo[a]).max(1.0)) * 1023.0) as u64;
            for bit in 0..10 {
                code |= ((q >> bit) & 1) << (bit * 3 + a);
            }
        }
        code
    };
    let mut order: Vec<usize> = (0..tris.len()).collect();
    order.sort_by_key(|&i| morton(&tris[i]));

    // Seams: undirected edges between welded corners, counted.
    let weld = |p: [f32; 3]| p.map(|c| (c * 8.0).round() as i32);
    let mut edges: HashMap<([i32; 3], [i32; 3]), u8> = HashMap::new();
    let edge_key = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (weld(a), weld(b));
        if a <= b { (a, b) } else { (b, a) }
    };
    for (t, _, _) in tris {
        for (a, b) in [(1, 2), (0, 2), (0, 1)] {
            *edges.entry(edge_key(t[a], t[b])).or_insert(0) += 1;
        }
    }

    let mut bounds = Vec::new();
    let mut segment_used = VERTS_PER_SEGMENT;
    let mut walkable_bits: Vec<bool> = Vec::with_capacity(tris.len() * 3);
    for chunk in order.chunks(PARTITION_TRIS) {
        let corners = chunk.len() * 3;
        if segment_used + corners > VERTS_PER_SEGMENT {
            // Next segment: pad the vertex list to its start.
            let segments = mesh.verts.len().div_ceil(VERTS_PER_SEGMENT);
            mesh.verts.resize(segments * VERTS_PER_SEGMENT, [0.0; 3]);
            segment_used = 0;
        }
        let segment = mesh.verts.len() / VERTS_PER_SEGMENT;
        let first_tri = mesh.tri_indices.len() / 3;
        let (mut plo, mut phi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for &i in chunk {
            let (t, contents, flags) = tris[i];
            for p in t {
                mesh.tri_indices.push(segment_used as u16);
                mesh.verts.push(p);
                segment_used += 1;
                for a in 0..3 {
                    plo[a] = plo[a].min(p[a]);
                    phi[a] = phi[a].max(p[a]);
                }
            }
            for (a, b) in [(1, 2), (0, 2), (0, 1)] {
                walkable_bits.push(edges.get(&edge_key(t[a], t[b])).copied().unwrap_or(0) > 1);
            }
            mesh.tri_surface_flags.push(flags);
            mesh.tri_content_flags.push(contents);
        }
        mesh.partitions.push(ClipPartition {
            tri_count: chunk.len() as u8,
            first_tri: first_tri as i32,
            first_vert_segment: segment as u16,
            border_count: 0,
            first_border: 0,
        });
        bounds.push((plo, phi));
    }
    mesh.tri_edge_is_walkable = vec![0; (walkable_bits.len().div_ceil(32)) * 4];
    for (bit, &on) in walkable_bits.iter().enumerate() {
        if on {
            mesh.tri_edge_is_walkable[bit >> 3] |= 1 << (bit & 7);
        }
    }

    mesh.aabb_trees.push(ClipAabbNode::default());
    tree_node(&mut mesh.aabb_trees, 0, 0..bounds.len(), &bounds);
    mesh.aabb_roots = vec![0];
    mesh
}

/// Fills node `at` over partitions `range` (already spatially sorted): a leaf
/// for one, else up to four children in a row.
fn tree_node(
    nodes: &mut Vec<ClipAabbNode>,
    at: usize,
    range: std::ops::Range<usize>,
    bounds: &[([f32; 3], [f32; 3])],
) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for (plo, phi) in &bounds[range.clone()] {
        for a in 0..3 {
            lo[a] = lo[a].min(plo[a]);
            hi[a] = hi[a].max(phi[a]);
        }
    }
    let origin = [0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5);
    let half_size = [0, 1, 2].map(|a| (hi[a] - lo[a]) * 0.5 + 1.0);
    if range.len() == 1 {
        nodes[at] = ClipAabbNode { origin, half_size, material_index: 0, child_count: 0, u: range.start as i32 };
        return;
    }
    let children = range.len().min(4);
    let first = nodes.len();
    nodes.resize(first + children, ClipAabbNode::default());
    nodes[at] = ClipAabbNode { origin, half_size, material_index: 0, child_count: children as u16, u: first as i32 };
    let len = range.len();
    for k in 0..children {
        let (a, b) = (range.start + k * len / children, range.start + (k + 1) * len / children);
        tree_node(nodes, first + k, a..b, bounds);
    }
}

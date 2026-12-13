//! Blocks added to an existing retail world: each
//! drawn as a model of its own in the map's material for its look, with
//! collision brushes added to the map's where it stands. The map's own world
//! is left as it is.

use std::sync::Arc;

use asset_world::ClipBrush;

use super::layout::{self, Block, Shape};
use super::{MaterialNames, PreparedMatch};

/// Script model ordinals for blocks, clear of the map's and of gameplay's.
const FIRST_ORDINAL: u32 = 64_000;
/// How big a texture repeat is on a block (units), at texture scale 1.
const TEXTURE_SPAN: f32 = 128.0;
const CONTENTS_SOLID: u32 = 1;

type Tri = ([[f32; 3]; 3], [[f32; 3]; 3]);

/// Draws `blocks` into `prepared` as models and returns their collision.
pub(super) fn add(prepared: &mut PreparedMatch, blocks: &[Block]) -> Vec<ClipBrush> {
    let names = MaterialNames::new(prepared);
    // A model can only wear a model material (`mc/…`): one of this map's
    // own models' named for the look (`concrete`, `brick`, `wood`…), else
    // the one its models wear most.
    let mut worn: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for asset in prepared.world.map_xmodel_scene_assets.assets() {
        if let crate::MapXModelSceneAsset::Iw4(skel) | crate::MapXModelSceneAsset::Iw5(skel) | crate::MapXModelSceneAsset::T5(skel) = asset {
            for local in skel.surface_materials.iter().flatten() {
                *worn.entry(local.get()).or_default() += 1;
            }
        }
    }
    let common = worn.iter().max_by_key(|(local, count)| (**count, std::cmp::Reverse(**local))).map(|(m, _)| *m);
    let material_for = |look: &str| -> Option<usize> {
        let word = look.trim_start_matches("wc/").to_ascii_lowercase();
        let words: Vec<&str> = match word.as_str() {
            "concrete" | "sidewalk" | "asphalt" => vec!["concrete", "cement", "wall"],
            "plaster" => vec!["plaster", "wall"],
            "metal" | "corrugated" => vec!["metal", "steel", "tin"],
            "dirt" | "grass" | "cliff" => vec!["dirt", "ground", "rock", "mud"],
            other => vec![other],
        };
        let mut best: Option<(usize, usize)> = None;
        for (&local, &count) in &worn {
            let Some(name) = names.names.get(local).cloned().flatten() else { continue };
            let name = name.to_ascii_lowercase();
            if words.iter().any(|w| w.len() >= 3 && name.contains(w)) && !name.contains("decal") && !name.contains("glass") {
                if best.is_none_or(|(material, uses)| (count, std::cmp::Reverse(local)) > (uses, std::cmp::Reverse(material))) {
                    best = Some((local, count));
                }
            }
        }
        best.map(|(m, _)| m)
    };
    let mut brushes = Vec::new();
    let mut drawn = 0;
    for (index, block) in blocks.iter().enumerate() {
        let material = material_for(&block.look).or(common);
        let side_materials = layout::SIDES.map(|side| block.sides.get(side)
            .and_then(|look| material_for(look)).or(material));
        let span = TEXTURE_SPAN * block.texture_scale.unwrap_or(1.0).clamp(0.05, 64.0);
        let centre: [f32; 3] = std::array::from_fn(|axis| (block.min[axis] + block.max[axis]) * 0.5);
        let [r, g, b] = block.tint.unwrap_or([1.0; 3]).map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut surfaces = std::collections::BTreeMap::new();
        for (points, normals) in block_tris(block) {
            let face = face_normal(&points);
            if layout::is_water(&block.look) && face[2] <= 0.0 {
                continue;
            }
            let axis = (0..3).max_by(|&a, &b| face[a].abs().total_cmp(&face[b].abs())).unwrap_or(2);
            let (side, u, v) = match (axis, face[axis] >= 0.0) {
                (0, true) => (1, 1, 2),
                (0, false) => (2, 1, 2),
                (1, true) => (3, 0, 2),
                (1, false) => (4, 0, 2),
                (_, true) => (0, 0, 1),
                (_, false) => (5, 0, 1),
            };
            let material = side_materials[side];
            let surface = surfaces.entry(material).or_insert_with(|| asset_world::RigidSurface {
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                indices: Vec::new(),
                packed: Vec::new(),
                material,
            });
            for (point, normal) in points.into_iter().zip(normals) {
                let uv = [point[u] / span, -point[v] / span];
                let local = sub(point, centre);
                surface.indices.push(surface.positions.len() as u32);
                surface.positions.push(local);
                surface.normals.push(normal);
                surface.uvs.push(uv);
                let mut packed = asset_model::pack_model_vertex(local, normal, uv);
                // IW4's packed vertex colour is BGRA.
                packed[16..20].copy_from_slice(&[b, g, r, 255]);
                surface.packed.push(packed);
            }
        }
        let name = format!("sandbox_block_{index}");
        let surfaces: Vec<_> = surfaces.into_values().collect();
        let Some(skel) = asset_world::rigid_skel_from_surfaces(&name, &surfaces) else { continue };
        let key = crate::MapXModelAssetKey(name.clone());
        prepared.world.map_xmodel_scene_assets.insert(key.clone(), crate::MapXModelSceneAsset::Iw4(Arc::new(skel)));
        prepared.world.script_model_instances.push(crate::ScriptModelSceneInstance {
            id: crate::ScriptModelId::from_source_ordinal(FIRST_ORDINAL + index as u32),
            dobj_state: xmodel_runtime::DObjSemanticState::bind_pose(name, 1, 1),
            current_model: key,
            transform: bevy::prelude::Transform::from_translation(bevy::prelude::Vec3::from_array(centre)),
            lighting_origin: centre,
            metadata: crate::ScriptModelMetadata::default(),
        });
        drawn += 1;
        if !block.ghost && !layout::is_water(&block.look) {
            let flags = layout::look_surface_flags(&block.look) | if block.ladder { super::SURF_LADDER } else { 0 };
            brushes.extend(block_brushes(block, flags));
        }
    }
    if drawn > 0 {
        diag::info!(World, "map edits: {drawn} blocks drawn as models, {} collision brushes", brushes.len());
    }
    brushes
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = dot(v, v).sqrt();
    if len < 1.0e-6 { [0.0, 0.0, 1.0] } else { v.map(|c| c / len) }
}

fn face_normal(p: &[[f32; 3]; 3]) -> [f32; 3] {
    normalize(cross(sub(p[1], p[0]), sub(p[2], p[0])))
}

/// A block's triangles, each turned to face out, with normals.
fn block_tris(block: &Block) -> Vec<Tri> {
    if block.shape == Some(Shape::Terrain) {
        return block.terrain_tris();
    }
    let centre: [f32; 3] = std::array::from_fn(|a| (block.min[a] + block.max[a]) * 0.5);
    let mut quads: Vec<[[f32; 3]; 4]> = Vec::new();
    match block.shape {
        Some(Shape::Sphere) => quads.extend(block.sphere_quads()),
        Some(Shape::Cylinder) => {
            let corners = block.cylinder_corners();
            let (z0, z1) = (block.min[2], block.max[2]);
            let c = [centre[0], centre[1]];
            for k in 0..corners.len() {
                let (p0, p1) = (corners[k], corners[(k + 1) % corners.len()]);
                quads.push([[p0[0], p0[1], z0], [p1[0], p1[1], z0], [p1[0], p1[1], z1], [p0[0], p0[1], z1]]);
                quads.push([[c[0], c[1], z1], [p0[0], p0[1], z1], [p1[0], p1[1], z1], [c[0], c[1], z1]]);
                quads.push([[c[0], c[1], z0], [p1[0], p1[1], z0], [p0[0], p0[1], z0], [c[0], c[1], z0]]);
            }
        }
        _ => {
            for part in block.parts() {
                quads.extend(box_quads(&part, block.rise()));
            }
        }
    }
    let mut out = Vec::new();
    for q in quads {
        for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            let area = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            if dot(area, area) < 1.0e-6 {
                continue;
            }
            let mid: [f32; 3] = std::array::from_fn(|a| (t[0][a] + t[1][a] + t[2][a]) / 3.0);
            let n = normalize(area);
            // Out from the block's middle (every shape here is convex but
            // stairs and arches, whose parts are boxes about their own).
            let t = if dot(n, sub(mid, centre)) < 0.0 && block.parts().len() <= 1 { [t[0], t[2], t[1]] } else { t };
            let n = face_normal(&t);
            out.push((t, [n; 3]));
        }
    }
    out
}

/// A box's (or ramp's) six sides as quads; a ramp's top falls to its floor
/// on its low side.
fn box_quads(b: &Block, rise: Option<layout::Rise>) -> Vec<[[f32; 3]; 4]> {
    let (lo, hi) = (b.min, b.max);
    let corner = |x: usize, y: usize, z: usize| {
        let mut p = [if x == 1 { hi[0] } else { lo[0] }, if y == 1 { hi[1] } else { lo[1] }, if z == 1 { hi[2] } else { lo[2] }];
        if z == 1
            && let Some(r) = rise
        {
            let at_high = if r.axis == 0 { x == 1 } else { y == 1 } == r.positive;
            if !at_high {
                p[2] = lo[2];
            }
        }
        p
    };
    vec![
        [corner(0, 0, 0), corner(0, 1, 0), corner(1, 1, 0), corner(1, 0, 0)],
        [corner(0, 0, 1), corner(1, 0, 1), corner(1, 1, 1), corner(0, 1, 1)],
        [corner(0, 0, 0), corner(1, 0, 0), corner(1, 0, 1), corner(0, 0, 1)],
        [corner(1, 0, 0), corner(1, 1, 0), corner(1, 1, 1), corner(1, 0, 1)],
        [corner(1, 1, 0), corner(0, 1, 0), corner(0, 1, 1), corner(1, 1, 1)],
        [corner(0, 1, 0), corner(0, 0, 0), corner(0, 0, 1), corner(0, 1, 1)],
    ]
}

/// A block's collision: its boxes (a ramp cut by its slope, a ball or
/// cylinder by its sides), or a prism under each terrain triangle.
fn block_brushes(block: &Block, flags: u32) -> Vec<ClipBrush> {
    if block.shape == Some(Shape::Terrain) {
        return block
            .terrain_tris()
            .into_iter()
            .filter(|(_, n)| n[0][2] > 0.1)
            .filter_map(|(p, _)| prism(&p, block.min[2], flags))
            .collect();
    }
    let mut out = Vec::new();
    for part in block.parts() {
        let mut brush = super::clip::box_brush(part.min, part.max, flags);
        let mut extra = Vec::new();
        if let Some(slope) = block.slope_plane() {
            extra.push(slope);
        }
        match block.shape {
            Some(Shape::Sphere) => extra.extend(block.sphere_planes()),
            Some(Shape::Cylinder) => extra.extend(block.cylinder_planes()),
            _ => {}
        }
        for plane in extra {
            brush.planes.push(plane);
            brush.plane_surface_flags.push(flags);
        }
        out.push(brush);
    }
    out
}

/// The solid under a ground triangle, down to `floor`.
fn prism(p: &[[f32; 3]; 3], floor: f32, flags: u32) -> Option<ClipBrush> {
    let mut up = face_normal(p);
    if up[2] < 0.0 {
        up = up.map(|c| -c);
    }
    if up[2] < 0.05 {
        return None;
    }
    let mut planes = vec![[up[0], up[1], up[2], dot(up, p[0])], [0.0, 0.0, -1.0, -floor]];
    for k in 0..3 {
        let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
        let mut n = normalize(cross(sub(b, a), [0.0, 0.0, 1.0]));
        if dot(n, sub(c, a)) > 0.0 {
            n = n.map(|v| -v);
        }
        planes.push([n[0], n[1], n[2], dot(n, a)]);
    }
    let count = planes.len();
    Some(ClipBrush { planes, contents: CONTENTS_SOLID, plane_surface_flags: vec![flags; count], glass_encoded: 0 })
}

use fastfile_iw4::{ClipMapGeometry, Ptr, ZonePtr};
use fastfile_nx1::{ClipMapGeometry as Nx1Geometry, Ptr as Nx1Ptr, XModelGeometry, ZoneStream};

use crate::clip_collision::{ClipWire, build_clip_collision_from_wire};
use crate::{ClipCollision, ClipCollisionError, ClipPlacedStaticModel};

type Result<T> = core::result::Result<T, ClipCollisionError>;

struct Nx1ClipWire<'s, 'a>(&'s ZoneStream<'a>);

fn ptr(p: Nx1Ptr) -> Ptr {
    Ptr {
        block: p.block,
        offset: p.offset,
    }
}

fn nx1_ptr(p: Ptr) -> Nx1Ptr {
    Nx1Ptr {
        block: p.block,
        offset: p.offset,
    }
}

impl ClipWire for Nx1ClipWire<'_, '_> {
    fn layout(&self, x86: usize, _x64: usize) -> usize {
        x86
    }
    fn u8_at(&self, p: Ptr, offset: usize) -> Result<u8> {
        self.0
            .u8_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn u16_at(&self, p: Ptr, offset: usize) -> Result<u16> {
        self.0
            .u16_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn i16_at(&self, p: Ptr, offset: usize) -> Result<i16> {
        self.0
            .i16_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn u32_at(&self, p: Ptr, offset: usize) -> Result<u32> {
        self.0
            .u32_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn i32_at(&self, p: Ptr, offset: usize) -> Result<i32> {
        self.0
            .i32_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn f32_at(&self, p: Ptr, offset: usize) -> Result<f32> {
        let value = self
            .0
            .f32_at(nx1_ptr(p), offset)
            .map_err(|_| ClipCollisionError::Truncated)?;
        if !value.is_finite() {
            return Err(ClipCollisionError::InvalidGeometry);
        }
        Ok(value)
    }
    fn ptr_at(&self, p: Ptr, offset: usize) -> Result<ZonePtr> {
        Ok(
            match self
                .0
                .ptr_at(nx1_ptr(p), offset)
                .map_err(|_| ClipCollisionError::Truncated)?
            {
                fastfile_nx1::ZonePtr::Null => ZonePtr::Null,
                fastfile_nx1::ZonePtr::Offset(p) => ZonePtr::Offset(ptr(self.0.resolve_alias(p))),
                _ => return Err(ClipCollisionError::MissingTables),
            },
        )
    }
    fn resolve_alias(&self, p: Ptr) -> Ptr {
        ptr(self.0.resolve_alias(nx1_ptr(p)))
    }
    fn cstr(&self, p: Ptr) -> Result<&str> {
        self.0
            .cstr(nx1_ptr(p))
            .map_err(|_| ClipCollisionError::Truncated)
    }
    fn cmodel_bounds(&self, p: Ptr) -> Result<([f32; 3], [f32; 3])> {
        self.bounds(p)
    }
}

impl Nx1ClipWire<'_, '_> {
    fn span(&self, p: Option<Ptr>, count: usize, stride: usize) -> Result<()> {
        if count == 0 {
            return Ok(());
        }
        let p = p.ok_or(ClipCollisionError::MissingTables)?;
        let bytes = count
            .checked_mul(stride)
            .ok_or(ClipCollisionError::OutputBudget)?;
        self.0
            .slice_at(nx1_ptr(p), 0, bytes)
            .map_err(|_| ClipCollisionError::Truncated)?;
        Ok(())
    }

    fn offset(&self, p: Ptr, offset: usize) -> Result<Ptr> {
        match self.ptr_at(p, offset)? {
            ZonePtr::Offset(p) => Ok(p),
            _ => Err(ClipCollisionError::MissingTables),
        }
    }

    fn bounds(&self, p: Ptr) -> Result<([f32; 3], [f32; 3])> {
        let mid = [self.f32_at(p, 0)?, self.f32_at(p, 4)?, self.f32_at(p, 8)?];
        let half = [
            self.f32_at(p, 12)?,
            self.f32_at(p, 16)?,
            self.f32_at(p, 20)?,
        ];
        if half.iter().any(|&v| v < 0.0) {
            return Err(ClipCollisionError::InvalidGeometry);
        }
        let mins = core::array::from_fn(|i| mid[i] - half[i]);
        let maxs = core::array::from_fn(|i| mid[i] + half[i]);
        if mins.iter().chain(maxs.iter()).any(|v| !v.is_finite()) {
            return Err(ClipCollisionError::InvalidGeometry);
        }
        Ok((mins, maxs))
    }

    fn plane(&self, p: Ptr) -> Result<()> {
        self.span(Some(p), 1, 20)?;
        let normal = [self.f32_at(p, 0)?, self.f32_at(p, 4)?, self.f32_at(p, 8)?];
        self.f32_at(p, 12)?;
        if normal == [0.0; 3] {
            return Err(ClipCollisionError::InvalidGeometry);
        }
        Ok(())
    }
}

fn geometry(g: Nx1Geometry) -> ClipMapGeometry {
    ClipMapGeometry {
        name: g.name.map(ptr),
        plane_count: g.plane_count,
        static_model_count: g.static_model_count,
        static_models: g.static_models.map(ptr),
        material_count: g.material_count,
        brush_side_count: g.brush_side_count,
        node_count: g.node_count,
        leaf_count: g.leaf_count,
        leafbrush_node_count: g.leafbrush_node_count,
        brush_count: g.brush_count,
        cmodel_count: g.cmodel_count,
        vert_count: g.vert_count,
        tri_count: g.tri_count,
        planes: g.planes.map(ptr),
        materials: g.materials.map(ptr),
        brush_sides: g.brush_sides.map(ptr),
        brushes: g.brushes.map(ptr),
        brush_bounds: g.brush_bounds.map(ptr),
        brush_contents: g.brush_contents.map(ptr),
        nodes: g.nodes.map(ptr),
        leaves: g.leaves.map(ptr),
        leafbrushes: g.leafbrushes.map(ptr),
        leafbrush_count: g.leafbrush_count,
        leafbrush_nodes: g.leafbrush_nodes.map(ptr),
        verts: g.verts.map(ptr),
        tri_indices: g.tri_indices.map(ptr),
        tri_edge_is_walkable: g.tri_edge_is_walkable.map(ptr),
        collision_partitions: g.partitions.map(ptr),
        partition_count: g.partition_count,
        collision_aabb_trees: g.aabb_trees.map(ptr),
        aabb_tree_count: g.aabb_tree_count,
        cmodels: g.cmodels.map(ptr),
        dyn_ent_count: g.dyn_ent_count,
        dyn_ent_defs: [None; 2],
    }
}

fn charge(total: &mut usize, count: usize, stride: usize, budget: usize) -> Result<()> {
    *total = total
        .checked_add(
            count
                .checked_mul(stride)
                .ok_or(ClipCollisionError::OutputBudget)?,
        )
        .ok_or(ClipCollisionError::OutputBudget)?;
    if *total > budget {
        return Err(ClipCollisionError::OutputBudget);
    }
    Ok(())
}

fn validate(s: &Nx1ClipWire<'_, '_>, g: ClipMapGeometry, budget: usize) -> Result<()> {
    let mut bytes = core::mem::size_of::<ClipCollision>();
    charge(&mut bytes, 1, 8192, budget)?;
    for (p, count, stride, output_stride) in [
        (g.planes, g.plane_count, 20, 0),
        (g.brushes, g.brush_count, 36, 512),
        (g.brush_bounds, g.brush_count, 24, 0),
        (g.brush_contents, g.brush_count, 4, 0),
        (g.brush_sides, g.brush_side_count, 8, 40),
        (g.materials, g.material_count, 12, 96),
        (g.nodes, g.node_count, 8, 256),
        (g.leaves, g.leaf_count, 40, 64),
        (g.leafbrushes, g.leafbrush_count, 2, 4),
        (g.leafbrush_nodes, g.leafbrush_node_count, 20, 32),
        (g.verts, g.vert_count, 12, 24),
        (g.tri_indices, g.tri_count, 6, 32),
        (g.collision_partitions, g.partition_count, 12, 64),
        (g.collision_aabb_trees, g.aabb_tree_count, 32, 384),
        (g.cmodels, g.cmodel_count, 68, 64),
    ] {
        charge(&mut bytes, count, output_stride, budget)?;
        s.span(p, count, stride)?;
    }
    let walk_bytes = g
        .tri_count
        .checked_mul(3)
        .ok_or(ClipCollisionError::OutputBudget)?
        .div_ceil(32)
        .checked_mul(4)
        .ok_or(ClipCollisionError::OutputBudget)?;
    charge(&mut bytes, walk_bytes, 2, budget)?;
    s.span(g.tri_edge_is_walkable, walk_bytes, 1)?;
    if g.aabb_tree_count > u16::MAX as usize + 1 {
        return Err(ClipCollisionError::InvalidGeometry);
    }
    if let Some(mats) = g.materials {
        for i in 0..g.material_count {
            let name = s.offset(mats.at(i * 12), 0)?;
            charge(&mut bytes, s.cstr(name)?.len(), 2, budget)?;
        }
    }
    if let Some(brushes) = g.brushes {
        let bounds = g.brush_bounds.ok_or(ClipCollisionError::MissingTables)?;
        for i in 0..g.brush_count {
            s.bounds(bounds.at(i * 24))?;
            let b = brushes.at(i * 36);
            for axis in 0..6 {
                if s.u16_at(b, 12 + axis * 2)? as usize >= g.material_count {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
            }
            let count = s.u16_at(b, 0)? as usize;
            charge(&mut bytes, count, 40, budget)?;
            if count > 0 {
                let base = g.brush_sides.ok_or(ClipCollisionError::MissingTables)?;
                let sides = s.offset(b, 4)?;
                let delta = sides
                    .offset
                    .checked_sub(base.offset)
                    .ok_or(ClipCollisionError::InvalidGeometry)?
                    as usize;
                if sides.block != base.block
                    || delta % 8 != 0
                    || delta / 8 + count > g.brush_side_count
                {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
            }
        }
    }
    if let Some(sides) = g.brush_sides {
        for i in 0..g.brush_side_count {
            let side = sides.at(i * 8);
            s.plane(s.offset(side, 0)?)?;
            if s.u16_at(side, 4)? as usize >= g.material_count {
                return Err(ClipCollisionError::InvalidGeometry);
            }
        }
    }
    let leaf_sizes = validate_leafbrushes(s, g)?;
    for (base, count, stride, offset) in [
        (g.leaves, g.leaf_count, 40, 36),
        (g.cmodels, g.cmodel_count, 68, 64),
    ] {
        if let Some(base) = base {
            for i in 0..count {
                let node = s.i32_at(base.at(i * stride), offset)?;
                if node >= 0 {
                    let size = *leaf_sizes
                        .get(node as usize)
                        .ok_or(ClipCollisionError::InvalidGeometry)?;
                    if size > u16::MAX as usize {
                        return Err(ClipCollisionError::LeafbrushIndexOverflow);
                    }
                    charge(&mut bytes, size, 4, budget)?;
                }
            }
        }
    }
    if let Some(cmodels) = g.cmodels {
        for i in 0..g.cmodel_count {
            let cm = cmodels.at(i * 68);
            s.bounds(cm)?;
            if s.f32_at(cm, 24)? < 0.0 {
                return Err(ClipCollisionError::InvalidGeometry);
            }
        }
    }
    validate_bsp(s, g)?;
    validate_mesh(s, g, &mut bytes, budget)?;
    Ok(())
}

fn validate_leafbrushes(s: &Nx1ClipWire<'_, '_>, g: ClipMapGeometry) -> Result<Vec<usize>> {
    let mut sizes = vec![0usize; g.leafbrush_node_count];
    let mut depths = vec![0u8; g.leafbrush_node_count];
    if let Some(base) = g.leafbrush_nodes {
        for i in (0..g.leafbrush_node_count).rev() {
            let node = base.at(i * 20);
            let count = s.i16_at(node, 2)?;
            if count > 0 {
                let brushes = s.offset(node, 8)?;
                s.span(Some(brushes), count as usize, 2)?;
                for k in 0..count as usize {
                    if s.u16_at(brushes, k * 2)? as usize >= g.brush_count {
                        return Err(ClipCollisionError::InvalidGeometry);
                    }
                }
                sizes[i] = count as usize;
            } else {
                let off0 = s.u16_at(node, 16)? as usize;
                let off1 = s.u16_at(node, 18)? as usize;
                for delta in [if count < 0 { 1 } else { 0 }, off0, off1] {
                    if delta == 0 {
                        continue;
                    }
                    let next = i + delta;
                    let n = *sizes.get(next).ok_or(ClipCollisionError::InvalidGeometry)?;
                    sizes[i] = sizes[i]
                        .checked_add(n)
                        .ok_or(ClipCollisionError::OutputBudget)?;
                    depths[i] = depths[i].max(depths[next].saturating_add(1));
                }
                if depths[i] > 64 {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
            }
        }
    }
    Ok(sizes)
}

fn validate_bsp(s: &Nx1ClipWire<'_, '_>, g: ClipMapGeometry) -> Result<()> {
    let mut edges = vec![Vec::new(); g.node_count];
    if let Some(nodes) = g.nodes {
        for i in 0..g.node_count {
            let node = nodes.at(i * 8);
            s.plane(s.offset(node, 0)?)?;
            for k in 0..2 {
                let child = s.i16_at(node, 4 + k * 2)? as i32;
                if child >= 0 {
                    if child as usize >= g.node_count {
                        return Err(ClipCollisionError::InvalidGeometry);
                    }
                    edges[i].push(child as usize);
                } else if (-1 - child) as usize >= g.leaf_count {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
            }
        }
    }
    acyclic(&edges)
}

fn acyclic(edges: &[Vec<usize>]) -> Result<()> {
    let mut state = vec![0u8; edges.len()];
    let mut parents = vec![0u8; edges.len()];
    for children in edges {
        for &child in children {
            let count = parents
                .get_mut(child)
                .ok_or(ClipCollisionError::InvalidGeometry)?;
            if *count != 0 {
                return Err(ClipCollisionError::InvalidGeometry);
            }
            *count = 1;
        }
    }
    let mut stack = Vec::new();
    for root in 0..edges.len() {
        if state[root] != 0 {
            continue;
        }
        stack.push((root, false));
        while let Some((node, leave)) = stack.pop() {
            if leave {
                state[node] = 2;
                continue;
            }
            if state[node] == 1 {
                return Err(ClipCollisionError::InvalidGeometry);
            }
            if state[node] == 2 {
                continue;
            }
            state[node] = 1;
            stack.push((node, true));
            for &child in edges[node].iter().rev() {
                stack.push((child, false));
            }
        }
    }
    Ok(())
}

fn validate_mesh(
    s: &Nx1ClipWire<'_, '_>,
    g: ClipMapGeometry,
    bytes: &mut usize,
    budget: usize,
) -> Result<()> {
    if let Some(indices) = g.tri_indices {
        for i in 0..g.tri_count * 3 {
            if s.u16_at(indices, i * 2)? as usize >= g.vert_count {
                return Err(ClipCollisionError::InvalidGeometry);
            }
        }
    }
    if let Some(parts) = g.collision_partitions {
        let indices = g.tri_indices;
        for i in 0..g.partition_count {
            let p = parts.at(i * 12);
            let first = s.i32_at(p, 4)?;
            let count = s.u8_at(p, 0)? as usize;
            if first < 0 || first as usize + count > g.tri_count {
                return Err(ClipCollisionError::InvalidGeometry);
            }
            let vert_base = s.u8_at(p, 2)? as usize * clipmap_iw4::VERTS_PER_SEGMENT;
            if let Some(indices) = indices {
                for ti in first as usize..first as usize + count {
                    for k in 0..3 {
                        if vert_base + s.u16_at(indices, ti * 6 + k * 2)? as usize >= g.vert_count {
                            return Err(ClipCollisionError::InvalidGeometry);
                        }
                    }
                }
            }
            let borders = s.u8_at(p, 1)? as usize;
            charge(bytes, borders, 56, budget)?;
            if borders != 0 {
                s.span(Some(s.offset(p, 8)?), borders, 28)?;
            }
        }
    }
    let mut edges = vec![Vec::new(); g.aabb_tree_count];
    if let Some(trees) = g.collision_aabb_trees {
        for i in 0..g.aabb_tree_count {
            let node = trees.at(i * 32);
            let children = s.u16_at(node, 14)? as usize;
            let index = s.i32_at(node, 28)?;
            if index < 0 {
                return Err(ClipCollisionError::InvalidGeometry);
            }
            if children != 0 {
                if index as usize + children > g.aabb_tree_count {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
                charge(bytes, children, core::mem::size_of::<usize>() * 2, budget)?;
                edges[i].extend(index as usize..index as usize + children);
            } else if index as usize >= g.partition_count
                || s.u16_at(node, 12)? as usize >= g.material_count
            {
                return Err(ClipCollisionError::InvalidGeometry);
            }
            for axis in 0..3 {
                s.f32_at(node, axis * 4)?;
                if s.f32_at(node, 16 + axis * 4)? < 0.0 {
                    return Err(ClipCollisionError::InvalidGeometry);
                }
            }
        }
    }
    acyclic(&edges)?;
    if let Some(leaves) = g.leaves {
        for i in 0..g.leaf_count {
            let leaf = leaves.at(i * 40);
            let first = s.u16_at(leaf, 0)? as usize;
            let count = s.u16_at(leaf, 2)? as usize;
            if first + count > g.aabb_tree_count {
                return Err(ClipCollisionError::InvalidGeometry);
            }
        }
    }
    Ok(())
}

pub fn build_nx1_clip_collision(
    s: &ZoneStream<'_>,
    g: Nx1Geometry,
    output_budget: usize,
) -> Result<ClipCollision> {
    let wire = Nx1ClipWire(s);
    let geometry = geometry(g);
    validate(&wire, geometry, output_budget)?;
    build_clip_collision_from_wire(&wire, geometry)
}

const C_STATIC_MODEL: usize = 76;
const XMODEL_COLL_SURF_SIZE: usize = 36;

/// Bullet collision for placed props. Source collision surfaces are boxes
/// without triangle lists; the trace treats an empty list as the box itself.
pub fn nx1_static_model_collision(
    s: &ZoneStream<'_>,
    g: Nx1Geometry,
    mut resolve_model: impl FnMut(Nx1Ptr) -> Option<XModelGeometry>,
) -> Vec<ClipPlacedStaticModel> {
    let Some(models) = g.static_models else {
        return Vec::new();
    };
    let vec3 = |row: Nx1Ptr, at: usize| -> Option<[f32; 3]> {
        let v = [
            s.f32_at(row, at).ok()?,
            s.f32_at(row, at + 4).ok()?,
            s.f32_at(row, at + 8).ok()?,
        ];
        v.iter().all(|x| x.is_finite()).then_some(v)
    };
    let mut out = Vec::new();
    for index in 0..g.static_model_count {
        let sm = models.at(index * C_STATIC_MODEL);
        let Some(model) = resolve_model(sm) else {
            continue;
        };
        let (Some(origin), Some(bounds_mid), Some(bounds_half)) =
            (vec3(sm, 4), vec3(sm, 52), vec3(sm, 64))
        else {
            continue;
        };
        let mut inv_scaled_axis = [[0.0; 3]; 3];
        let mut valid = true;
        for (row, axis) in inv_scaled_axis.iter_mut().enumerate() {
            match vec3(sm, 16 + row * 12) {
                Some(v) => *axis = v,
                None => valid = false,
            }
        }
        let Some(base) = model.coll_surfs.filter(|_| valid && model.coll_lod >= 0) else {
            continue;
        };
        let surfs: Vec<_> = (0..model.coll_surf_count)
            .filter_map(|i| {
                let row = base.at(i * XMODEL_COLL_SURF_SIZE);
                Some(clipmap_iw4::XModelCollSurf {
                    tris: Vec::new(),
                    midpoint: vec3(row, 0)?,
                    half_size: vec3(row, 12)?,
                    bone_idx: s.i32_at(row, 24).ok()?,
                    contents: s.u32_at(row, 28).ok()?,
                    surf_flags: s.u32_at(row, 32).ok()?,
                })
            })
            .collect();
        if surfs.is_empty() {
            continue;
        }
        let name = model
            .name
            .and_then(|p| s.cstr(p).ok())
            .unwrap_or_default()
            .to_owned();
        out.push(ClipPlacedStaticModel {
            index: index as u32,
            name,
            model: clipmap_iw4::ClipStaticModel {
                origin,
                inv_scaled_axis,
                bounds_mid,
                bounds_half,
                coll: clipmap_iw4::XModelColl {
                    coll_lod: i16::from(model.coll_lod),
                    contents: model.contents,
                    surfs,
                },
            },
        });
    }
    out
}

/// Gives NX1 prop collision boxes the triangles inside them, from the props'
/// render meshes. NX1 stores only a box per collision surface; traced as
/// solid, a box around an open scaffold or door frame stopped bullets in the
/// air. MW2's own surfaces carry the render triangles they bound, and those
/// are what a bullet hits; the box stays the broad test. Triangles outside
/// every box (surfaces the source gave no collision) stay out, and a box left
/// without triangles, or a prop without a drawn mesh, no longer collides: an
/// empty surface would be traced as its solid box. Returns the triangles
/// attached across all placements.
pub fn attach_nx1_prop_triangles(
    placed: &mut Vec<ClipPlacedStaticModel>,
    meshes: &[crate::ModelMesh],
) -> usize {
    use bevy::mesh::{Indices, Mesh, VertexAttributeValues};
    use std::collections::HashMap;
    let mut by_model: HashMap<&str, Vec<[[f32; 3]; 3]>> = HashMap::new();
    for mesh in meshes {
        let tris = by_model.entry(mesh.name.as_str()).or_default();
        for surface in mesh.surfaces() {
            let (
                Some(VertexAttributeValues::Float32x3(positions)),
                Some(VertexAttributeValues::Float32x3(normals)),
                Some(Indices::U32(indices)),
            ) = (
                surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                surface.mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
                surface.mesh.indices(),
            )
            else {
                continue;
            };
            for tri in indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| i as usize);
                let (Some(&pa), Some(&pb), Some(&pc)) =
                    (positions.get(a), positions.get(b), positions.get(c))
                else {
                    continue;
                };
                // Face the plane the way the surface's own normals face.
                let facing: [f32; 3] = std::array::from_fn(|i| {
                    [a, b, c].iter().filter_map(|&v| normals.get(v)).map(|n| n[i]).sum()
                });
                let normal = cross(sub(pb, pa), sub(pc, pa));
                tris.push(if dot(normal, facing) < 0.0 {
                    [pa, pc, pb]
                } else {
                    [pa, pb, pc]
                });
            }
        }
    }
    let mut attached = 0;
    let mut built: HashMap<String, Vec<Vec<clipmap_iw4::XModelCollTri>>> = HashMap::new();
    for placement in placed.iter_mut() {
        let surfs = &mut placement.model.coll.surfs;
        let tris = built.entry(placement.name.clone()).or_insert_with(|| {
            let Some(source) = by_model.get(placement.name.as_str()) else {
                return Vec::new();
            };
            surfs
                .iter()
                .map(|surf| {
                    source
                        .iter()
                        .filter(|tri| {
                            let centre: [f32; 3] = std::array::from_fn(|i| {
                                (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0
                            });
                            (0..3).all(|i| {
                                (centre[i] - surf.midpoint[i]).abs() <= surf.half_size[i] + 1.0
                            })
                        })
                        .filter_map(|tri| coll_tri(*tri))
                        .collect()
                })
                .collect()
        });
        if tris.len() != surfs.len() {
            surfs.clear();
            continue;
        }
        for (surf, tris) in surfs.iter_mut().zip(tris.iter()) {
            attached += tris.len();
            surf.tris = tris.clone();
        }
        surfs.retain(|surf| !surf.tris.is_empty());
    }
    placed.retain(|placement| !placement.model.coll.surfs.is_empty());
    attached
}

/// A one-sided collision triangle: its plane, and the planes that measure
/// the two barycentric coordinates.
fn coll_tri([a, b, c]: [[f32; 3]; 3]) -> Option<clipmap_iw4::XModelCollTri> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let n = cross(e1, e2);
    let length = dot(n, n).sqrt();
    if !(length > 1e-6) {
        return None;
    }
    let n = n.map(|v| v / length);
    let s_axis = cross(e2, n);
    let t_axis = cross(n, e1);
    let (s_den, t_den) = (dot(e1, s_axis), dot(e2, t_axis));
    if s_den.abs() < 1e-9 || t_den.abs() < 1e-9 {
        return None;
    }
    let s_axis = s_axis.map(|v| v / s_den);
    let t_axis = t_axis.map(|v| v / t_den);
    Some(clipmap_iw4::XModelCollTri {
        plane: [n[0], n[1], n[2], dot(n, a)],
        svec: [s_axis[0], s_axis[1], s_axis[2], dot(s_axis, a)],
        tvec: [t_axis[0], t_axis[1], t_axis[2], dot(t_axis, a)],
    })
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

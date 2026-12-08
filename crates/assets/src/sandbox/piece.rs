//! Pieces: boxes of the host map's own world pasted into a sandbox map. The
//! host's triangles inside a box keep their material and baked lightmap; its
//! brushes inside the box keep their collision. Both move by the piece's
//! offset.

use asset_iw4::size as sz;
use asset_world::{ClipBrush, ClipCollision, RetailWorldVertexPayload, WorldDraw};

use super::layout::Piece;

/// A triangle or brush whose centre is in the piece is taken if it reaches
/// no farther than this outside it: walls crossing the box's edge come along
/// whole, while terrain and long roads stay behind.
const SLACK: f32 = 256.0;

/// One vertex of a pasted surface, already moved.
#[derive(Clone, Copy, Debug)]
pub struct PastedVertex {
    pub retail: [u8; sz::GFX_WORLD_VERTEX],
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub color: [f32; 4],
    pub uv: [f32; 2],
    pub lightmap_uv: [f32; 2],
}

/// The part of one host surface inside one piece.
#[derive(Clone, Debug)]
pub struct PastedSurface {
    pub material: usize,
    pub lightmapped: bool,
    /// The host's lightmap page.
    pub lightmap_index: u8,
    pub reflection_probe: u8,
    pub primary_light: u8,
    pub casts_sun_shadow: bool,
    /// From the host's transparent range (glass): drawn after the opaque.
    pub trans: bool,
    pub vertices: Vec<PastedVertex>,
    /// Triangles, indexing `vertices`.
    pub indices: Vec<u32>,
    /// Each triangle's id among the host's drawn triangles
    /// ([`drawn_surfaces`]).
    pub host_tris: Vec<u32>,
}

/// One of the host's drawn surfaces as pieces take them: lit opaque, then
/// transparent (windows, glass), sky left out; its triangles are numbered
/// from `first_tri` on, in this order over all of them.
pub(crate) struct DrawnSurface {
    pub surface: usize,
    pub trans: bool,
    pub material: usize,
    pub first_tri: u32,
    /// Its range of `packed_indices`.
    pub indices: std::ops::Range<usize>,
}

pub(crate) fn drawn_surfaces(host: &WorldDraw) -> Vec<DrawnSurface> {
    let sky: std::collections::HashSet<u32> = host.dpvs.sky_start_surfs.iter().copied().collect();
    let trans_ranges: Vec<std::ops::Range<usize>> = host
        .dpvs
        .camera_ranges
        .iter()
        .filter(|range| range.kind == asset_world::CameraRangeKind::LitTrans)
        .map(|range| range.begin as usize..range.end as usize)
        .collect();
    let order = (host.dpvs.lit_opaque_begin as usize..host.dpvs.lit_opaque_end as usize)
        .map(|surface| (surface, false))
        .chain(trans_ranges.iter().flat_map(|range| range.clone().map(|surface| (surface, true))));
    let mut out = Vec::new();
    let mut next = 0u32;
    for (surface, trans) in order {
        if sky.contains(&(surface as u32)) {
            continue;
        }
        let Some(Some(material)) = host.surface_materials.get(surface).copied() else {
            continue;
        };
        let Some(&(start, count)) = host.surface_index_ranges.get(surface) else {
            continue;
        };
        let range = start as usize..(start + count) as usize;
        if host.packed_indices.get(range.clone()).is_none() {
            continue;
        }
        out.push(DrawnSurface { surface, trans, material, first_tri: next, indices: range });
        next += count / 3;
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Pasted {
    pub surfaces: Vec<PastedSurface>,
    pub brushes: Vec<ClipBrush>,
    /// Each pasted brush's place in the host's list.
    pub brush_host: Vec<u32>,
    /// The host's mesh collision (terrain, patches) in the pieces, moved:
    /// corners, contents and surface flags.
    pub tris: Vec<([[f32; 3]; 3], u32, u32)>,
    /// Each pasted solid brush's box, moved: shade for the blocks' lighting.
    pub solids: Vec<([f32; 3], [f32; 3])>,
}

impl Pasted {
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let points = self
            .surfaces
            .iter()
            .flat_map(|s| s.vertices.iter().map(|v| v.position))
            .chain(self.solids.iter().flat_map(|(a, b)| [*a, *b]));
        let mut any = false;
        for p in points {
            any = true;
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        any.then_some((lo, hi))
    }
}

/// Cuts every piece out of the host: its lit opaque triangles (sky left out)
/// and its brushes lying wholly inside.
pub fn cut(host: &WorldDraw, clip: Option<&ClipCollision>, pieces: &[Piece], sun: u8) -> Pasted {
    let mut out = Pasted::default();
    if pieces.is_empty() {
        return out;
    }
    let RetailWorldVertexPayload::Iw4(retail) = &host.retail_vertices else {
        diag::warn!(World, "sandbox: pieces need an IW4 host world; none pasted");
        return out;
    };
    let drawn = drawn_surfaces(host);
    for piece in pieces {
        let first_surface = out.surfaces.len();
        for d in &drawn {
            let (surface, trans, material) = (d.surface, d.trans, d.material);
            let indices = &host.packed_indices[d.indices.clone()];
            let mut pasted = PastedSurface {
                material,
                lightmapped: host
                    .surface_lightmapped
                    .get(surface)
                    .copied()
                    .unwrap_or(false),
                lightmap_index: host
                    .surface_lightmap_indices
                    .get(surface)
                    .copied()
                    .unwrap_or(0),
                reflection_probe: host
                    .surface_reflection_probes
                    .get(surface)
                    .copied()
                    .unwrap_or(0),
                // Only the host's lights up to its sun are kept.
                primary_light: host
                    .surface_primary_lights
                    .get(surface)
                    .copied()
                    .unwrap_or(sun)
                    .min(sun),
                casts_sun_shadow: host.capture.casters.get(surface) && !trans,
                trans,
                vertices: Vec::new(),
                indices: Vec::new(),
                host_tris: Vec::new(),
            };
            let mut local = std::collections::HashMap::new();
            for (k, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
                let corners = tri.map(|i| i as usize);
                let Some(points) = corners
                    .iter()
                    .map(|&i| host.positions.get(i).copied())
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                let centre = [0, 1, 2].map(|a| (points[0][a] + points[1][a] + points[2][a]) / 3.0);
                if !piece.contains(centre, 0.0) || !points.iter().all(|&p| piece.contains(p, SLACK))
                {
                    continue;
                }
                for &global in &corners {
                    let index = *local.entry(global).or_insert_with(|| {
                        let position = piece.moved(host.positions[global]);
                        let mut bytes = retail
                            .get(global)
                            .copied()
                            .unwrap_or([0; sz::GFX_WORLD_VERTEX]);
                        for (a, value) in position.iter().enumerate() {
                            bytes[a * 4..a * 4 + 4].copy_from_slice(&value.to_le_bytes());
                        }
                        pasted.vertices.push(PastedVertex {
                            retail: bytes,
                            position,
                            normal: host.normals.get(global).copied().unwrap_or([0.0, 0.0, 1.0]),
                            tangent: host
                                .tangents
                                .get(global)
                                .copied()
                                .unwrap_or([1.0, 0.0, 0.0, 1.0]),
                            color: host.colors.get(global).copied().unwrap_or([1.0; 4]),
                            uv: host.texture_uvs.get(global).copied().unwrap_or([0.0; 2]),
                            lightmap_uv: host.lightmap_uvs.get(global).copied().unwrap_or([0.0; 2]),
                        });
                        pasted.vertices.len() as u32 - 1
                    });
                    pasted.indices.push(index);
                }
                pasted.host_tris.push(d.first_tri + k as u32);
            }
            // A surface's vertices are addressed by 16-bit counts downstream.
            if !pasted.indices.is_empty() && pasted.vertices.len() <= usize::from(u16::MAX) {
                out.surfaces.push(pasted);
            }
        }
        let mut brush_n = 0usize;
        for (host_index, brush) in clip.map_or(&[][..], |clip| clip.brushes.as_slice()).iter().enumerate() {
            let Some((lo, hi)) = brush_bounds(brush) else {
                continue;
            };
            let centre = [0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5);
            if !piece.contains(centre, 0.0)
                || !piece.contains(lo, SLACK)
                || !piece.contains(hi, SLACK)
            {
                continue;
            }
            let mut moved = brush.clone();
            for plane in &mut moved.planes {
                plane[3] += plane[0] * piece.offset[0]
                    + plane[1] * piece.offset[1]
                    + plane[2] * piece.offset[2];
            }
            if brush.contents & CONTENTS_SOLID != 0 {
                out.solids.push((piece.moved(lo), piece.moved(hi)));
            }
            out.brushes.push(moved);
            out.brush_host.push(host_index as u32);
            brush_n += 1;
        }
        // Terrain and patches collide as a triangle mesh; each of its
        // triangles in the piece comes along as a thin brush under it.
        let mut mesh_n = 0usize;
        if let Some(mesh) = clip.map(|clip| clip.mesh.as_ref()) {
            for part in &mesh.partitions {
                let vert_base = part.first_vert_segment as usize * clipmap_iw4::VERTS_PER_SEGMENT;
                let first = part.first_tri.max(0) as usize;
                for ti in first..first + part.tri_count as usize {
                    let corner = |k: usize| {
                        mesh.tri_indices
                            .get(ti * 3 + k)
                            .and_then(|&i| mesh.verts.get(vert_base + usize::from(i)))
                            .copied()
                    };
                    let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else {
                        continue;
                    };
                    let centre = [0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.0);
                    if !piece.contains(centre, 0.0)
                        || ![a, b, c].iter().all(|&p| piece.contains(p, SLACK))
                    {
                        continue;
                    }
                    let contents = mesh
                        .tri_content_flags
                        .get(ti)
                        .copied()
                        .unwrap_or(CONTENTS_SOLID);
                    let flags = mesh.tri_surface_flags.get(ti).copied().unwrap_or(0);
                    // `clip::build` makes these brushes, or mesh collision
                    // when there are too many brushes for one leaf.
                    out.tris.push(([a, b, c].map(|p| piece.moved(p)), contents, flags));
                    mesh_n += 1;
                }
            }
        }
        diag::info!(
            World,
            "sandbox: piece {:?}..{:?} +{:?}: {} surfaces, {} triangles, {} brushes, {mesh_n} mesh triangles",
            piece.from,
            piece.to,
            piece.offset,
            out.surfaces.len() - first_surface,
            out.surfaces[first_surface..]
                .iter()
                .map(|s| s.indices.len() / 3)
                .sum::<usize>(),
            brush_n
        );
    }
    out
}

const CONTENTS_SOLID: u32 = 0x1;

/// A brush's box, from its axial planes.
pub fn brush_bounds(brush: &ClipBrush) -> Option<([f32; 3], [f32; 3])> {
    let mut lo = [f32::NAN; 3];
    let mut hi = [f32::NAN; 3];
    for plane in &brush.planes {
        for a in 0..3 {
            let axial = (0..3).all(|b| (plane[b].abs() > 0.999) == (a == b));
            if !axial {
                continue;
            }
            if plane[a] > 0.0 {
                hi[a] = plane[3];
            } else {
                lo[a] = -plane[3];
            }
        }
    }
    (lo.iter().chain(&hi).all(|v| v.is_finite())).then_some((lo, hi))
}

/// How thick a collision mesh triangle's brush is, under the triangle.
const MESH_THICKNESS: f32 = 8.0;

/// A collision mesh triangle as a convex brush: its box, its own plane, a
/// back plane [`MESH_THICKNESS`] behind it and one plane per edge.
pub(crate) fn triangle_brush(tri: [[f32; 3]; 3], contents: u32, flags: u32) -> Option<ClipBrush> {
    let sub = |p: [f32; 3], q: [f32; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let cross = |p: [f32; 3], q: [f32; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let unit = |v: [f32; 3]| {
        let len = dot(v, v).sqrt();
        (len > 1.0e-4).then(|| v.map(|c| c / len))
    };
    let [a, b, c] = tri;
    let normal = unit(cross(sub(b, a), sub(c, a)))?;
    let top = dot(normal, a);
    let mut planes = Vec::with_capacity(11);
    let back = tri.map(|p| [0, 1, 2].map(|i| p[i] - normal[i] * MESH_THICKNESS));
    let points = tri.iter().chain(back.iter());
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    planes.extend([
        [1.0, 0.0, 0.0, hi[0]],
        [-1.0, 0.0, 0.0, -lo[0]],
        [0.0, 1.0, 0.0, hi[1]],
        [0.0, -1.0, 0.0, -lo[1]],
        [0.0, 0.0, 1.0, hi[2]],
        [0.0, 0.0, -1.0, -lo[2]],
    ]);
    planes.push([normal[0], normal[1], normal[2], top]);
    planes.push([-normal[0], -normal[1], -normal[2], -(top - MESH_THICKNESS)]);
    for (p, q, r) in [(a, b, c), (b, c, a), (c, a, b)] {
        let mut edge = unit(cross(sub(q, p), normal))?;
        if dot(edge, sub(r, p)) > 0.0 {
            edge = edge.map(|v| -v);
        }
        planes.push([edge[0], edge[1], edge[2], dot(edge, p)]);
    }
    let count = planes.len();
    Some(ClipBrush {
        planes,
        contents: contents | CONTENTS_SOLID * u32::from(contents == 0),
        plane_surface_flags: vec![flags; count],
        glass_encoded: 0,
    })
}

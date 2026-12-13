use asset_iw4::size as sz;
use asset_world::{
    CameraRangeKind, CameraSurfRange, CameraSurfRanges, DpvsWorldData, RetailWorldVertexPayload,
    SurfaceCastsSunShadow, SurfaceDrawFields, WorldDraw, WorldLightmap, WorldMeshStats,
    WorldShadowGeometry, make_material_batches, world_capture_from_casters,
};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use dpvs_iw4::{Bounds, CPlane, SurfRange};

use super::layout::Block;
use super::piece::{Pasted, PastedSurface, PastedVertex};
use super::skatepark::ParkTri;

/// How one kind of surface is drawn: the host material and the host surface
/// fields it borrows.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceStyle {
    pub material: usize,
    pub sort_key: u8,
    pub lightmapped: bool,
    pub primary_light: u8,
    pub reflection_probe: u8,
    /// World units covered by one texture repeat.
    pub texture_span: f32,
    pub casts_sun_shadow: bool,
    /// Drawn after everything opaque, in the transparent range (water).
    pub trans: bool,
}

/// One texel of the host's baked lighting, taken from open sunlit ground.
#[derive(Clone, Copy, Debug)]
pub struct LightmapTexel {
    pub ambient: [u8; 4],
    pub directional: [u8; 4],
    pub sun_mask: u8,
}

#[derive(Clone)]
struct Face {
    corners: [[f32; 3]; 4],
    normal: [f32; 3],
    u_axis: [f32; 3],
    v_axis: [f32; 3],
    style: SurfaceStyle,
    sky: bool,
    /// The ramp this face belongs to: its corners are pulled down toward
    /// the ramp's low side.
    ramp: Option<Block>,
    /// Vertex colour: the block's tint (white for none).
    tint: [f32; 4],
}

const WHITE: [f32; 4] = [1.0; 4];

/// Largest edge of a generated surface; bigger faces are cut into tiles.
const TILE: f32 = 1024.0;
/// Spacing of the vertex grid a tile is meshed on: lighting is baked per
/// vertex, so this is the lighting's resolution.
const CELL: f32 = 128.0;

/// The lightmap is one gradient, dark at the left to the host's open-ground
/// light at the right; a vertex's lightmap `u` picks how much sky it sees.
const LIGHTMAP_WIDTH: u32 = 64;
const LIGHTMAP_HEIGHT: u32 = 4;
/// Light left where no sky is seen at all.
const MIN_LIGHT: f32 = 0.12;

/// Directions a vertex looks for sky along, cosine-weighted over its
/// hemisphere.
const RAYS: usize = 48;
/// Farther than this, a block no longer shades.
const REACH: f32 = 2048.0;
/// Light a ray blocked below the horizon still brings, bounced off the ground.
const BOUNCE: f32 = 0.4;
/// Light a ray blocked by a wall or ceiling still brings, bounced around a room.
const ROOM_BOUNCE: f32 = 0.15;

pub struct BuiltWorld {
    pub draw: WorldDraw,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

pub fn build(
    blocks: &[(Block, SurfaceStyle)],
    side_styles: &[[Option<SurfaceStyle>; 6]],
    sky: Option<(SurfaceStyle, [f32; 3], [f32; 3])>,
    lighting: LightmapTexel,
    template: &WorldDraw,
    kept_primary_lights: usize,
    front_is_positive: bool,
    pasted: &Pasted,
    park: &[(ParkTri, SurfaceStyle)],
) -> BuiltWorld {
    let solids: Vec<([f32; 3], [f32; 3])> = blocks
        .iter()
        .filter(|(b, _)| !b.ghost && !super::layout::is_water(&b.look) && b.ramp.is_none() && b.shape.is_none())
        .map(|(b, _)| (b.min, b.max))
        .collect();
    let mut faces = Vec::new();
    let mut planes = std::collections::HashMap::<_, Vec<FaceRect>>::new();
    for (index, (block, style)) in blocks.iter().enumerate() {
        let first = faces.len();
        if block.shape == Some(super::layout::Shape::Cylinder) {
            cylinder_faces(block, *style, &mut faces);
        } else if block.shape == Some(super::layout::Shape::Sphere) {
            sphere_faces(block, *style, &mut faces);
        } else {
            block_faces(
                block.min,
                block.max,
                *style,
                false,
                block.sides.contains_key("bottom"),
                &mut faces,
            );
        }
        if let Some(t) = block.tint {
            for face in &mut faces[first..] {
                face.tint = [t[0].clamp(0.0, 1.0), t[1].clamp(0.0, 1.0), t[2].clamp(0.0, 1.0), 1.0];
            }
        }
        if let Some(sides) = side_styles.get(index) {
            for face in &mut faces[first..] {
                if let Some(side) = sides[super::layout::side_index(face.normal)] {
                    face.style = side;
                }
            }
        }
        if block.ghost {
            // Paint and window overlays already stay out of the ambient bake.
            // Let the structure behind them cast the sun shadow as well.
            for face in &mut faces[first..] {
                face.style.casts_sun_shadow = false;
            }
        }
        let kept: Vec<Face> = faces
            .split_off(first)
            .into_iter()
            .filter(|face| !hidden(face, block.ghost, &solids))
            .collect();
        if block.shape.is_none() && block.ramp.is_none() && !super::layout::is_water(&block.look) {
            for face in kept {
                emit_exposed_box_face(face, block.ghost, &mut planes, &mut faces);
            }
        } else {
            faces.extend(kept);
        }
        if super::layout::is_water(&block.look) {
            // Water is its surface: no sides, no bottom.
            let top = faces.split_off(first);
            faces.extend(top.into_iter().filter(|f| f.normal == [0.0, 0.0, 1.0]));
            continue;
        }
        if let Some(slope) = block.slope_plane() {
            for face in &mut faces[first..] {
                if face.normal == [0.0, 0.0, 1.0] {
                    face.normal = [slope[0], slope[1], slope[2]];
                }
                face.ramp = Some(block.clone());
            }
        }
    }
    if let Some((style, min, max)) = sky {
        block_faces(min, max, style, true, false, &mut faces);
    }
    faces.sort_by_key(|face| {
        (
            face.style.trans,
            face.style.sort_key,
            face.style.material,
            face.sky,
            merge_cell(face),
        )
    });

    let mut retail = Vec::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut tangents = Vec::new();
    let mut colors = Vec::new();
    let mut texture_uvs = Vec::new();
    let mut lightmap_uvs = Vec::new();
    let mut packed_indices: Vec<u32> = Vec::new();
    let mut surface_index_ranges = Vec::new();
    let mut surface_draw_fields = Vec::new();
    let mut surface_materials = Vec::new();
    let mut surface_lightmapped = Vec::new();
    let mut surface_lightmap_indices = Vec::new();
    let mut surface_primary_lights = Vec::new();
    let mut surface_reflection_probes = Vec::new();
    let mut surface_bounds = Vec::new();
    let mut sky_start_surfs = Vec::new();
    let mut casters = Vec::new();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    // Pasted host surfaces keep their own baked light, on the host's pages
    // after the sandbox's gradient.
    let host_pages: Vec<u8> = {
        let mut pages: Vec<u8> = pasted
            .surfaces
            .iter()
            .filter(|s| s.lightmapped)
            .map(|s| s.lightmap_index)
            .collect();
        pages.sort_unstable();
        pages.dedup();
        pages
    };
    let page_of = |host_page: u8| {
        host_pages
            .iter()
            .position(|&p| p == host_page)
            .map_or(0, |i| (i + 1) as u8)
    };
    let mut trans_begin: Option<u32> = None;
    // One pasted surface onto the end of the surface lists.
    macro_rules! push_pasted {
        ($pasted:expr) => {{
            let pasted = $pasted;
            let page = if pasted.lightmapped {
                page_of(pasted.lightmap_index)
            } else {
                0
            };
            push_surface!(pasted, page)
        }};
    }
    // A built surface onto the end of the surface lists, on lightmap `page`.
    macro_rules! push_surface {
        ($pasted:expr, $page:expr) => {{
            let pasted = $pasted;
            let page: u8 = $page;
            if pasted.trans && trans_begin.is_none() {
                trans_begin = Some(surface_index_ranges.len() as u32);
            }
            let first_vertex = positions.len() as u32;
            let mut surf_min = [f32::INFINITY; 3];
            let mut surf_max = [f32::NEG_INFINITY; 3];
            for v in &pasted.vertices {
                for axis in 0..3 {
                    surf_min[axis] = surf_min[axis].min(v.position[axis]);
                    surf_max[axis] = surf_max[axis].max(v.position[axis]);
                    min[axis] = min[axis].min(v.position[axis]);
                    max[axis] = max[axis].max(v.position[axis]);
                }
                retail.push(v.retail);
                positions.push(v.position);
                normals.push(v.normal);
                tangents.push(v.tangent);
                colors.push(v.color);
                texture_uvs.push(v.uv);
                lightmap_uvs.push(v.lightmap_uv);
            }
            let range_start = packed_indices.len() as u32;
            packed_indices.extend(pasted.indices.iter().map(|i| first_vertex + i));
            let index_count = pasted.indices.len() as u32;
            surface_index_ranges.push((range_start, index_count));
            surface_draw_fields.push(SurfaceDrawFields {
                first_vertex,
                tri_count: (index_count / 3) as _,
                base_index: range_start,
                lightmap_index: page,
                reflection_probe_index: pasted.reflection_probe,
                primary_light_index: pasted.primary_light,
            });
            surface_materials.push(Some(pasted.material));
            surface_lightmapped.push(pasted.lightmapped);
            surface_lightmap_indices.push(page);
            surface_primary_lights.push(pasted.primary_light);
            surface_reflection_probes.push(pasted.reflection_probe);
            surface_bounds.push(Bounds::from_mins_maxs(surf_min, surf_max));
            casters.push(pasted.casts_sun_shadow);
        }};
    }
    // Opaque pieces first; their glass goes after everything opaque.
    for surface in pasted.surfaces.iter().filter(|s| !s.trans) {
        push_pasted!(surface);
    }
    let occluders: Vec<Occluder> = blocks
        .iter()
        // Painted bands and markings are too thin to shade anything.
        .filter(|(block, _)| !super::layout::is_water(&block.look) && !block.ghost)
        .map(|(block, _)| Occluder {
            min: block.min,
            max: block.max,
            slope: block.slope_plane(),
        })
        .chain(pasted.solids.iter().map(|&(min, max)| Occluder {
            min,
            max,
            slope: None,
        }))
        .collect();
    let bake_start = std::time::Instant::now();
    let mut baked_vertices = 0usize;
    // Skate parks: opaque, on the sandbox's gradient page like the blocks.
    for surface in park_surfaces(park, &occluders, front_is_positive) {
        baked_vertices += surface.vertices.len();
        push_surface!(&surface, 0);
    }
    // Tiles of one style in one cell share a surface: the renderer culls and
    // prepares per surface, so a city of small tiles costs CPU every frame.
    let mut open: Option<(SurfaceKey, usize, [f32; 3], [f32; 3])> = None;
    for face in &faces {
        let key = SurfaceKey::of(face);
        let directions = hemisphere(face.normal);
        for quad in tiles(face) {
            let (grid, cells) = mesh_grid(quad, face.sky);
            let grid: Vec<[f32; 3]> = match &face.ramp {
                Some(block) => grid.iter().map(|&p| on_ramp(block, p)).collect(),
                None => grid,
            };
            let [nu, nv] = cells;
            let corner = |i: usize, j: usize| grid[j * (nu + 1) + i];
            let warped = [corner(0, 0), corner(nu, 0), corner(nu, nv), corner(0, nv)];
            let diagonal = cross(sub(warped[2], warped[0]), sub(warped[3], warped[1]));
            if length(diagonal) < 1.0e-3 {
                continue;
            }
            let light = if face.sky {
                vec![1.0; grid.len()]
            } else {
                baked_vertices += grid.len();
                bake_tile(&grid, face.normal, &directions, &occluders)
            };
            let merge = open
                .filter(|&(open_key, open_surface, _, _)| {
                    open_key == key
                        && usize::from(surface_draw_fields[open_surface].tri_count) + nu * nv * 2 <= MERGE_TRIS
                })
                .map(|(_, open_surface, lo, hi)| (open_surface, lo, hi));
            let surface = surface_index_ranges.len();
            if merge.is_none() && face.style.trans && trans_begin.is_none() {
                trans_begin = Some(surface as u32);
            }
            let first_vertex = positions.len() as u32;
            let mut surf_min = [f32::INFINITY; 3];
            let mut surf_max = [f32::NEG_INFINITY; 3];
            let bitangent_sign = if dot(cross(face.normal, face.u_axis), face.v_axis) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            for (&corner, &seen) in grid.iter().zip(&light) {
                for axis in 0..3 {
                    surf_min[axis] = surf_min[axis].min(corner[axis]);
                    surf_max[axis] = surf_max[axis].max(corner[axis]);
                    if !face.sky {
                        min[axis] = min[axis].min(corner[axis]);
                        max[axis] = max[axis].max(corner[axis]);
                    }
                }
                let uv = [
                    dot(corner, face.u_axis) / face.style.texture_span,
                    dot(corner, face.v_axis) / face.style.texture_span,
                ];
                let lmap = lightmap_uv(seen);
                let mut packed = pack_vertex(corner, bitangent_sign, uv, lmap, face.normal, face.u_axis);
                // IW4's packed vertex colour is BGRA.
                let [r, g, b, a] = face.tint.map(|c| (c * 255.0).round() as u8);
                packed[16..20].copy_from_slice(&[b, g, r, a]);
                retail.push(packed);
                positions.push(corner);
                normals.push(face.normal);
                tangents.push([
                    face.u_axis[0],
                    face.u_axis[1],
                    face.u_axis[2],
                    bitangent_sign,
                ]);
                colors.push(face.tint);
                texture_uvs.push(uv);
                lightmap_uvs.push(lmap);
            }
            let range_start = packed_indices.len() as u32;
            let winding_matches = {
                // A ramp's side is a triangle (two corners meet), so judge the
                // turn by the diagonals rather than by the first edge.
                (dot(diagonal, face.normal) > 0.0) == front_is_positive
            };
            let row = (nu + 1) as u32;
            for j in 0..nv as u32 {
                for i in 0..nu as u32 {
                    let a = first_vertex + j * row + i;
                    let [b, c, d] = [a + 1, a + row + 1, a + row];
                    packed_indices.extend(if winding_matches {
                        [a, b, c, a, c, d]
                    } else {
                        [a, c, b, a, d, c]
                    });
                }
            }
            let index_count = packed_indices.len() as u32 - range_start;
            if let Some((merged, lo, hi)) = merge {
                // Appended right after the open surface's own indices and
                // vertices, so its ranges just grow.
                let lo = [0, 1, 2].map(|a| lo[a].min(surf_min[a]));
                let hi = [0, 1, 2].map(|a| hi[a].max(surf_max[a]));
                surface_index_ranges[merged].1 += index_count;
                surface_draw_fields[merged].tri_count += (index_count / 3) as u16;
                surface_bounds[merged] = Bounds::from_mins_maxs(lo, hi);
                open = Some((key, merged, lo, hi));
                continue;
            }
            surface_index_ranges.push((range_start, index_count));
            surface_draw_fields.push(SurfaceDrawFields {
                first_vertex,
                tri_count: (index_count / 3) as _,
                base_index: range_start,
                lightmap_index: 0,
                reflection_probe_index: face.style.reflection_probe,
                primary_light_index: face.style.primary_light,
            });
            surface_materials.push(Some(face.style.material));
            surface_lightmapped.push(face.style.lightmapped);
            surface_lightmap_indices.push(0);
            surface_primary_lights.push(face.style.primary_light);
            surface_reflection_probes.push(face.style.reflection_probe);
            surface_bounds.push(Bounds::from_mins_maxs(surf_min, surf_max));
            if face.sky {
                sky_start_surfs.push(surface as u32);
            }
            casters.push(face.style.casts_sun_shadow && !face.sky);
            open = (!face.sky && !face.style.trans).then_some((key, surface, surf_min, surf_max));
        }
    }
    let mut lightmap = vec![Some(gradient_lightmap(lighting))];
    match &template.lightmap {
        Ok(pages) => lightmap.extend(
            host_pages
                .iter()
                .map(|&p| pages.get(usize::from(p)).cloned().flatten()),
        ),
        Err(_) if !host_pages.is_empty() => {
            diag::warn!(
                World,
                "sandbox: host lightmap unavailable; pieces are unlit"
            );
        }
        Err(_) => {}
    }

    for surface in pasted.surfaces.iter().filter(|s| s.trans) {
        push_pasted!(surface);
    }
    diag::info!(
        World,
        "sandbox lighting: {baked_vertices} vertices baked against {} blocks in {:.0} ms",
        occluders.len(),
        bake_start.elapsed().as_secs_f64() * 1000.0
    );

    let surface_count = surface_index_ranges.len();
    let mut sun_casters = SurfaceCastsSunShadow::with_len(surface_count);
    for (surface, casts) in casters.iter().enumerate() {
        if *casts {
            sun_casters.set(surface);
        }
    }
    let (batches, surface_batch_ranges) = make_material_batches(
        &positions,
        &normals,
        &tangents,
        &colors,
        &texture_uvs,
        &lightmap_uvs,
        &packed_indices,
        &surface_index_ranges,
        &surface_materials,
        &surface_lightmapped,
        &surface_lightmap_indices,
        &surface_primary_lights,
        &surface_reflection_probes,
    );

    // Opaque surfaces first; water after them in the transparent range.
    let opaque_end = trans_begin.unwrap_or(surface_count as u32);
    let mut dpvs = DpvsWorldData::new(CameraSurfRanges::new(
        CameraSurfRange {
            kind: CameraRangeKind::LitOpaque,
            begin: 0,
            end: opaque_end,
        },
        trans_begin
            .map(|begin| CameraSurfRange {
                kind: CameraRangeKind::LitTrans,
                begin,
                end: surface_count as u32,
            })
            .into_iter()
            .collect(),
    ));
    dpvs.cell_count = 1;
    // One cell: node 0 is the leaf for cell 0 (a node value below
    // `cell_count + 1` is `cell + 1`).
    dpvs.nodes = vec![1];
    dpvs.planes = vec![CPlane {
        normal: [0.0, 0.0, 1.0],
        dist: 0.0,
        r#type: 2,
    }];
    let drawn = surface_count as u16;
    dpvs.cell_roots = vec![SurfRange {
        start: 0,
        count: drawn,
    }];
    dpvs.aabb_trees = vec![Vec::new()];
    dpvs.aabb_smodel_indices = vec![Vec::new()];
    dpvs.sorted_surf_index = (0..drawn).collect();
    dpvs.static_surface_count = surface_count;
    dpvs.static_surface_count_no_decal = surface_count;
    dpvs.surface_bounds = surface_bounds;
    dpvs.portals_per_cell = vec![Vec::new()];
    // Every nonzero host probe: an empty list picks probe 0, a solid red
    // fallback cube, and tints guns and props red.
    dpvs.cell_reflection_probes = vec![
        (1..template.reflection_probes.len().min(256))
            .map(|index| index as u8)
            .collect(),
    ];
    dpvs.lit_opaque_begin = 0;
    dpvs.lit_opaque_end = opaque_end;
    dpvs.sky_start_surfs = sky_start_surfs.clone();

    let triangles = packed_indices.len() / 3;
    let draw = WorldDraw {
        batches,
        sky_model: None,
        lightmap: Ok(lightmap),
        stats: WorldMeshStats {
            vertices: positions.len(),
            triangles,
            surfaces: surface_count,
            sky_surfaces: sky_start_surfs.len(),
            min,
            max,
            ..WorldMeshStats::default()
        },
        retail_vertices: RetailWorldVertexPayload::Iw4(retail),
        vertex_layer: Vec::new(),
        surface_vertex_layer: Vec::new(),
        surface_first_vertex: surface_draw_fields
            .iter()
            .map(|fields| fields.first_vertex)
            .collect(),
        surface_draw_fields,
        positions,
        normals,
        tangents,
        colors,
        texture_uvs,
        lightmap_uvs,
        packed_indices,
        surface_index_ranges,
        surface_batch_ranges,
        surface_lightmapped,
        surface_lightmap_indices,
        surface_reflection_probes,
        surface_primary_lights,
        sort_key_distortion: template.sort_key_distortion,
        capture: world_capture_from_casters(sun_casters),
        brush_models: vec![asset_world::GfxBrushModelSurfs {
            start_surf: 0,
            surface_count: 0,
            surface_count_no_decal: 0,
        }],
        brush_model_bounds: vec![asset_world::GfxBrushModelBounds {
            mid: [0.0; 3],
            half: [0.0; 3],
        }],
        surface_materials,
        primary_lights: template
            .primary_lights
            .iter()
            .take(kept_primary_lights)
            .cloned()
            .collect(),
        light_defs: template.light_defs.clone(),
        sun_primary_light_count: template.sun_primary_light_count,
        light_region_hulls: template.light_region_hulls.as_ref().map(|regions| {
            regions
                .iter()
                .take(kept_primary_lights)
                .map(|_| Vec::new())
                .collect()
        }),
        shadow_geometry: vec![WorldShadowGeometry::default(); kept_primary_lights],
        reflection_probes: template.reflection_probes.clone(),
        dpvs,
        outdoor_image_name: None,
        outdoor_image: None,
        outdoor_lookup: [0; 16],
        sun_effects: template.sun_effects,
        t5_sun_parse_exposure: None,
        t5_sky_dynamic_intensity: None,
        t6_exposure: None,
        t6_smodel_sun_visibility: Vec::new(),
        t5_sun_light: None,
        t5_tree_scatter_intensity: None,
        t5_tree_scatter_amount: None,
        t5_exposure_volume_count: 0,
    };
    BuiltWorld { draw, min, max }
}

fn block_faces(
    min: [f32; 3],
    max: [f32; 3],
    style: SurfaceStyle,
    sky: bool,
    authored_bottom: bool,
    out: &mut Vec<Face>,
) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    // Outward faces for a solid block; the sky box turns them inward.
    let mut faces = vec![
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [0.0, -1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
        ),
    ];
    // Keep the implicit ground-plane shortcut unless the map explicitly
    // gives the box an underside. Interior roofs can sit below that plane.
    if sky || authored_bottom || z0 > 0.5 {
        faces.push((
            [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        ));
    }
    for (corners, normal, u_axis, v_axis) in faces {
        let normal = if sky { neg(normal) } else { normal };
        out.push(Face {
            corners,
            normal,
            u_axis,
            v_axis,
            style,
            sky,
            ramp: None, tint: WHITE,
        });
    }
}

/// A sphere's faces, each a quad (a triangle at the poles).
fn sphere_faces(block: &Block, style: SurfaceStyle, out: &mut Vec<Face>) {
    let c = [0, 1, 2].map(|a| (block.min[a] + block.max[a]) * 0.5);
    for q in block.sphere_quads() {
        let mid = [0, 1, 2].map(|k| (q[0][k] + q[1][k] + q[2][k] + q[3][k]) * 0.25);
        let normal = normalize(sub(mid, c));
        // Along the ring, and down the meridian.
        let along = if length(sub(q[1], q[0])) > 1.0e-3 { sub(q[1], q[0]) } else { sub(q[2], q[3]) };
        let u = normalize(along);
        let v = cross(normal, u);
        out.push(Face { corners: q, normal, u_axis: u, v_axis: neg(v), style, sky: false, ramp: None, tint: WHITE });
    }
}

/// An upright cylinder's faces: its sides, and its top (and bottom, when
/// raised) as a fan of triangles from the middle.
fn cylinder_faces(block: &Block, style: SurfaceStyle, out: &mut Vec<Face>) {
    let corners = block.cylinder_corners();
    let (z0, z1) = (block.min[2], block.max[2]);
    let centre = [(block.min[0] + block.max[0]) * 0.5, (block.min[1] + block.max[1]) * 0.5];
    let n = corners.len();
    for k in 0..n {
        let (p0, p1) = (corners[k], corners[(k + 1) % n]);
        let edge = [p1[0] - p0[0], p1[1] - p0[1], 0.0];
        let u = normalize(edge);
        out.push(Face {
            corners: [[p0[0], p0[1], z0], [p1[0], p1[1], z0], [p1[0], p1[1], z1], [p0[0], p0[1], z1]],
            normal: [u[1], -u[0], 0.0],
            u_axis: u,
            v_axis: [0.0, 0.0, -1.0],
            style,
            sky: false,
            ramp: None, tint: WHITE,
        });
        let c = [centre[0], centre[1]];
        out.push(Face {
            corners: [[c[0], c[1], z1], [p0[0], p0[1], z1], [p1[0], p1[1], z1], [c[0], c[1], z1]],
            normal: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, -1.0, 0.0],
            style,
            sky: false,
            ramp: None, tint: WHITE,
        });
        if z0 > 0.5 {
            out.push(Face {
                corners: [[c[0], c[1], z0], [p1[0], p1[1], z0], [p0[0], p0[1], z0], [c[0], c[1], z0]],
                normal: [0.0, 0.0, -1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                style,
                sky: false,
                ramp: None, tint: WHITE,
            });
        }
    }
}

/// A box corner moved onto the ramp: its height above the base scales with
/// how far up the ramp it stands.
fn on_ramp(block: &Block, corner: [f32; 3]) -> [f32; 3] {
    let Some(rise) = block.rise() else {
        return corner;
    };
    let t = block.rise_fraction(rise, corner[rise.axis]);
    [
        corner[0],
        corner[1],
        block.min[2] + (corner[2] - block.min[2]) * t,
    ]
}

/// Cuts a face into quads no longer than [`TILE`] on either edge.
fn tiles(face: &Face) -> Vec<[[f32; 3]; 4]> {
    if face.sky {
        return vec![face.corners];
    }
    let [a, b, _, d] = face.corners;
    let ab = sub(b, a);
    let ad = sub(d, a);
    let nu = (length(ab) / TILE).ceil().max(1.0) as usize;
    let nv = (length(ad) / TILE).ceil().max(1.0) as usize;
    let mut out = Vec::with_capacity(nu * nv);
    let at = |i: usize, j: usize| {
        let s = i as f32 / nu as f32;
        let t = j as f32 / nv as f32;
        [
            a[0] + ab[0] * s + ad[0] * t,
            a[1] + ab[1] * s + ad[1] * t,
            a[2] + ab[2] * s + ad[2] * t,
        ]
    };
    for j in 0..nv {
        for i in 0..nu {
            out.push([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    out
}

/// A tile as a grid of points no farther than [`CELL`] apart, row by row, and
/// its cell counts along the tile's first and second edges. The sky is one
/// cell.
fn mesh_grid(quad: [[f32; 3]; 4], sky: bool) -> (Vec<[f32; 3]>, [usize; 2]) {
    let [a, b, _, d] = quad;
    let ab = sub(b, a);
    let ad = sub(d, a);
    let cells = |edge: [f32; 3]| {
        if sky {
            1
        } else {
            (length(edge) / CELL).ceil().max(1.0) as usize
        }
    };
    let (nu, nv) = (cells(ab), cells(ad));
    let mut grid = Vec::with_capacity((nu + 1) * (nv + 1));
    for j in 0..=nv {
        let t = j as f32 / nv as f32;
        for i in 0..=nu {
            let s = i as f32 / nu as f32;
            grid.push([0, 1, 2].map(|axis| a[axis] + ab[axis] * s + ad[axis] * t));
        }
    }
    (grid, [nu, nv])
}

/// A block as the lighting bake sees it: its box, cut by its slope when it
/// is a ramp.
struct Occluder {
    min: [f32; 3],
    max: [f32; 3],
    slope: Option<[f32; 4]>,
}

impl Occluder {
    fn contains(&self, p: [f32; 3]) -> bool {
        const INSET: f32 = 0.5;
        (0..3).all(|a| p[a] > self.min[a] + INSET && p[a] < self.max[a] - INSET)
            && self
                .slope
                .is_none_or(|s| dot([s[0], s[1], s[2]], p) < s[3] - INSET)
    }

    fn near(&self, lo: [f32; 3], hi: [f32; 3]) -> bool {
        (0..3).all(|a| self.min[a] <= hi[a] + REACH && self.max[a] >= lo[a] - REACH)
    }

    /// Whether the ray from `origin` along `dir` meets the block within
    /// [`REACH`]. A ray leaving a face it starts on does not.
    fn blocks(&self, origin: [f32; 3], dir: [f32; 3]) -> bool {
        let (mut near, mut far) = (0.0_f32, REACH);
        for a in 0..3 {
            if dir[a].abs() < 1.0e-6 {
                if origin[a] <= self.min[a] || origin[a] >= self.max[a] {
                    return false;
                }
                continue;
            }
            let t0 = (self.min[a] - origin[a]) / dir[a];
            let t1 = (self.max[a] - origin[a]) / dir[a];
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
            if near >= far {
                return false;
            }
        }
        if let Some(s) = self.slope {
            // Inside is n·p <= d.
            let n = [s[0], s[1], s[2]];
            let along = dot(n, dir);
            let room = s[3] - dot(n, origin);
            if along.abs() < 1.0e-6 {
                return room > 0.0;
            }
            let t = room / along;
            if along > 0.0 {
                far = far.min(t);
            } else {
                near = near.max(t);
            }
        }
        near < far
    }
}

/// Most triangles a merged surface takes (its count is a `u16`).
const MERGE_TRIS: usize = 12_000;

/// Side of the cells tiles are merged within (about 100 m).
const MERGE_CELL: f32 = 4096.0;

fn merge_cell(face: &Face) -> [i32; 3] {
    [0, 1, 2].map(|a| (face.corners.iter().map(|c| c[a]).sum::<f32>() / 4.0 / MERGE_CELL).floor() as i32)
}

/// A park's triangles as surfaces, one per style and merge cell, each corner
/// lit by the sky it sees past the blocks (the park does not shade itself).
fn park_surfaces(
    park: &[(ParkTri, SurfaceStyle)],
    occluders: &[Occluder],
    front_is_positive: bool,
) -> Vec<PastedSurface> {
    let centre = |tri: &ParkTri| [0, 1, 2].map(|a| tri.points.iter().map(|p| p[a]).sum::<f32>() / 3.0);
    let key = |(tri, style): &(ParkTri, SurfaceStyle)| {
        let c = centre(tri);
        SurfaceKey::new(style, [0, 1, 2].map(|a| (c[a] / MERGE_CELL).floor() as i32))
    };
    let mut order: Vec<usize> = (0..park.len()).collect();
    order.sort_by_key(|&i| {
        let k = key(&park[i]);
        (k.material, k.cell)
    });
    let mut out: Vec<PastedSurface> = Vec::new();
    let mut open: Option<SurfaceKey> = None;
    for i in order {
        let (tri, style) = &park[i];
        let k = key(&park[i]);
        if open != Some(k) || out.last().is_none_or(|s| s.indices.len() / 3 >= MERGE_TRIS) {
            out.push(PastedSurface {
                material: style.material,
                lightmapped: style.lightmapped,
                lightmap_index: 0,
                reflection_probe: style.reflection_probe,
                primary_light: style.primary_light,
                casts_sun_shadow: style.casts_sun_shadow,
                trans: false,
                vertices: Vec::new(),
                indices: Vec::new(),
                host_tris: Vec::new(),
            });
            open = Some(k);
        }
        let surface = out.last_mut().expect("pushed above");
        let [a, b, c] = tri.points;
        let mut geometric = cross(sub(b, a), sub(c, a));
        if length(geometric) < 1.0e-4 {
            continue;
        }
        let smooth = [0, 1, 2].map(|k| tri.normals.iter().map(|n| n[k]).sum::<f32>());
        // Corners in the order whose turn agrees with the vertex normals.
        let order = if dot(geometric, smooth) >= 0.0 { [0, 1, 2] } else { [0, 2, 1] };
        if order[1] == 2 {
            geometric = [0, 1, 2].map(|k| -geometric[k]);
        }
        let face = normalize(geometric);
        // The Skate mapping, scaled to the host texture's own size, where it
        // has one; else the texture projected along the face's main axis, as
        // on the blocks.
        let mapped = tri
            .texture_inches
            .map(|uvs| uvs.map(|uv| uv.map(|c| c / style.texture_span)))
            .and_then(|uvs| Some((uvs, uv_axes(tri.points, uvs)?)));
        let (u_axis, v_axis) = match mapped {
            Some((_, axes)) => axes,
            None if face[2].abs() >= face[0].abs().max(face[1].abs()) => {
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
            }
            None if face[0].abs() >= face[1].abs() => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            None => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        };
        let first = surface.vertices.len() as u32;
        for &corner in &order {
            let position = tri.points[corner];
            let normal = {
                let n = tri.normals[corner];
                if length(n) > 0.5 { normalize(n) } else { face }
            };
            let tangent = normalize(sub(u_axis, [0, 1, 2].map(|k| normal[k] * dot(u_axis, normal))));
            let tangent = if tangent.iter().all(|v| v.is_finite()) { tangent } else { u_axis };
            let sign = if dot(cross(normal, tangent), v_axis) >= 0.0 { 1.0 } else { -1.0 };
            let uv = match mapped {
                Some((uvs, _)) => uvs[corner],
                None => [
                    dot(position, u_axis) / style.texture_span,
                    dot(position, v_axis) / style.texture_span,
                ],
            };
            // Skate's own textures (leaves, signs) sit in crowns and on
            // walls the bake would darken; they take the open sky.
            let seen = if tri.image.is_some() {
                1.0
            } else {
                bake_tile(&[position], normal, &hemisphere(normal), occluders)[0]
            };
            let lmap = lightmap_uv(seen);
            surface.vertices.push(PastedVertex {
                retail: pack_vertex(position, sign, uv, lmap, normal, tangent),
                position,
                normal,
                tangent: [tangent[0], tangent[1], tangent[2], sign],
                color: [1.0; 4],
                uv,
                lightmap_uv: lmap,
            });
        }
        surface.indices.extend(if front_is_positive {
            [first, first + 1, first + 2]
        } else {
            [first, first + 2, first + 1]
        });
    }
    out.retain(|s| !s.indices.is_empty());
    out
}

/// The directions in which a triangle's texture `u` and `v` grow, for its
/// tangent frame; `None` when its mapping is degenerate.
fn uv_axes(points: [[f32; 3]; 3], uvs: [[f32; 2]; 3]) -> Option<([f32; 3], [f32; 3])> {
    let (e1, e2) = (sub(points[1], points[0]), sub(points[2], points[0]));
    let (d1, d2) = (
        [uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1]],
        [uvs[2][0] - uvs[0][0], uvs[2][1] - uvs[0][1]],
    );
    let det = d1[0] * d2[1] - d2[0] * d1[1];
    if det.abs() < 1.0e-8 {
        return None;
    }
    let u = [0, 1, 2].map(|k| (e1[k] * d2[1] - e2[k] * d1[1]) / det);
    let v = [0, 1, 2].map(|k| (e2[k] * d1[0] - e1[k] * d2[0]) / det);
    (length(u) > 1.0e-6 && length(v) > 1.0e-6).then(|| (normalize(u), normalize(v)))
}

/// What tiles must share to be drawn as one surface.
#[derive(Clone, Copy, PartialEq)]
struct SurfaceKey {
    material: usize,
    sort_key: u8,
    lightmapped: bool,
    reflection_probe: u8,
    primary_light: u8,
    casts_sun_shadow: bool,
    cell: [i32; 3],
}

impl SurfaceKey {
    fn of(face: &Face) -> Self {
        Self::new(&face.style, merge_cell(face))
    }

    fn new(style: &SurfaceStyle, cell: [i32; 3]) -> Self {
        Self {
            material: style.material,
            sort_key: style.sort_key,
            lightmapped: style.lightmapped,
            reflection_probe: style.reflection_probe,
            primary_light: style.primary_light,
            casts_sun_shadow: style.casts_sun_shadow,
            cell,
        }
    }
}

/// Axis-aligned area on one block face, in the two axes along the plane.
#[derive(Clone, Copy)]
struct FaceRect {
    lo: [f32; 2],
    hi: [f32; 2],
}

impl FaceRect {
    fn subtract(self, other: Self, out: &mut Vec<Self>) {
        let lo = [0, 1].map(|axis| self.lo[axis].max(other.lo[axis]));
        let hi = [0, 1].map(|axis| self.hi[axis].min(other.hi[axis]));
        if lo[0] >= hi[0] || lo[1] >= hi[1] {
            out.push(self);
            return;
        }
        for (lo, hi) in [
            (self.lo, [lo[0], self.hi[1]]),
            ([hi[0], self.lo[1]], self.hi),
            ([lo[0], self.lo[1]], [hi[0], lo[1]]),
            ([lo[0], hi[1]], [hi[0], self.hi[1]]),
        ] {
            if lo[0] < hi[0] && lo[1] < hi[1] {
                out.push(Self { lo, hi });
            }
        }
    }
}

/// A shared plane gets one surface at each point. Keep authored order and
/// cut only the overlapping rectangle, retaining the rest of each face.
fn emit_exposed_box_face(
    face: Face,
    ghost: bool,
    planes: &mut std::collections::HashMap<(usize, bool, u32, bool), Vec<FaceRect>>,
    out: &mut Vec<Face>,
) {
    let axis = face.normal.iter().position(|n| *n != 0.0).expect("axis-aligned face");
    let plane = face.corners[0][axis];
    let axes = [(axis + 1) % 3, (axis + 2) % 3];
    let rect = FaceRect {
        lo: axes.map(|a| face.corners.iter().map(|p| p[a]).fold(f32::INFINITY, f32::min)),
        hi: axes.map(|a| face.corners.iter().map(|p| p[a]).fold(f32::NEG_INFINITY, f32::max)),
    };
    // Deliberate paint and structural faces are separate layers.
    let previous = planes.entry((axis, face.normal[axis] > 0.0, (plane + 0.0).to_bits(), ghost)).or_default();
    if previous.is_empty() {
        previous.push(rect);
        out.push(face);
        return;
    }
    let mut exposed = vec![rect];
    let mut next = Vec::new();
    for &covered in previous.iter() {
        for area in exposed.drain(..) {
            area.subtract(covered, &mut next);
        }
        std::mem::swap(&mut exposed, &mut next);
        if exposed.is_empty() {
            return;
        }
    }
    previous.extend(exposed.iter().copied());
    for area in exposed {
        let mut piece = face.clone();
        for point in &mut piece.corners {
            for (i, axis) in axes.into_iter().enumerate() {
                point[axis] = if point[axis] == rect.lo[i] { area.lo[i] } else { area.hi[i] };
            }
        }
        out.push(piece);
    }
}

/// A face nobody can see: wholly inside one solid block (a tower's floor on
/// the street), or for a painted block, buried at its centre (a window
/// band's top and bottom inside its tower; only its rim would show).
fn hidden(face: &Face, ghost: bool, solids: &[([f32; 3], [f32; 3])]) -> bool {
    const NUDGE: f32 = 0.03125;
    let inside = |(min, max): &([f32; 3], [f32; 3]), p: [f32; 3]| (0..3).all(|a| p[a] > min[a] && p[a] < max[a]);
    let centre = [0, 1, 2].map(|a| face.corners.iter().map(|c| c[a]).sum::<f32>() / 4.0);
    let out = |p: [f32; 3]| [0, 1, 2].map(|a| p[a] + face.normal[a] * NUDGE);
    if ghost {
        let p = out(centre);
        return solids.iter().any(|solid| inside(solid, p));
    }
    // Each corner pulled a little toward the centre, just off the face.
    let corners = face.corners.map(|c| {
        let to = sub(centre, c);
        let step = NUDGE / length(to).max(NUDGE);
        out([0, 1, 2].map(|a| c[a] + to[a] * step))
    });
    solids.iter().any(|solid| corners.iter().all(|&p| inside(solid, p)))
}

fn tangent_frame(normal: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let helper = if normal[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let tangent = normalize(cross(helper, normal));
    (tangent, cross(normal, tangent))
}

/// Cosine-weighted directions over the hemisphere around `normal`, spread on
/// a golden-angle spiral.
fn hemisphere(normal: [f32; 3]) -> Vec<[f32; 3]> {
    let (tangent, bitangent) = tangent_frame(normal);
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    (0..RAYS)
        .map(|i| {
            let r = ((i as f32 + 0.5) / RAYS as f32).sqrt();
            let (sin, cos) = (i as f32 * golden).sin_cos();
            let (x, y, z) = (r * cos, r * sin, (1.0 - r * r).max(0.0).sqrt());
            [0, 1, 2].map(|a| tangent[a] * x + bitangent[a] * y + normal[a] * z)
        })
        .collect()
}

/// How much sky each grid point sees, 0 to 1. A point shared by two tiles
/// must bake the same value on both, including where a wall meets a floor.
fn bake_tile(
    grid: &[[f32; 3]],
    normal: [f32; 3],
    directions: &[[f32; 3]],
    occluders: &[Occluder],
) -> Vec<f32> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in grid {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    const EDGE_STEPS: [f32; 3] = [2.0, 8.0, 32.0];
    // Include the displaced ray origin in the bounds used to pick blockers.
    let margin = EDGE_STEPS[2] + 2.0;
    let lo = lo.map(|a| a - margin);
    let hi = hi.map(|a| a + margin);
    let nearby: Vec<&Occluder> = occluders
        .iter()
        .filter(|o| o.near(lo, hi))
        .collect();
    let (tangent, bitangent) = tangent_frame(normal);
    let sample = |origin| {
        if nearby.iter().any(|o| o.contains(origin)) {
            return None;
        }
        let light: f32 = directions
            .iter()
            .map(|&dir| {
                if !nearby.iter().any(|o| o.blocks(origin, dir)) {
                    1.0
                } else if dir[2] < -0.2 {
                    BOUNCE
                } else {
                    ROOM_BOUNCE
                }
            })
            .sum();
        Some(light / directions.len() as f32)
    };
    grid.iter()
        .map(|&p| {
            let origin = [0, 1, 2].map(|a| p[a] + normal[a] * 2.0);
            if let Some(light) = sample(origin) {
                return light;
            }
            // Borrow from the closest exposed points along the face, so a
            // buried corner doesn't paint a dark fringe beyond the wall.
            for step in EDGE_STEPS {
                let mut sum = 0.0;
                let mut count = 0;
                for axis in [tangent, bitangent] {
                    for offset in [-step, step] {
                        if let Some(light) = sample([0, 1, 2].map(|a| origin[a] + axis[a] * offset)) {
                            sum += light;
                            count += 1;
                        }
                    }
                }
                if count != 0 {
                    return sum / count as f32;
                }
            }
            0.0
        })
        .collect()
}

/// Where on the gradient lightmap a vertex that sees `seen` of the sky reads.
fn lightmap_uv(seen: f32) -> [f32; 2] {
    let last = (LIGHTMAP_WIDTH - 1) as f32;
    [
        (0.5 + seen.clamp(0.0, 1.0) * last) / LIGHTMAP_WIDTH as f32,
        0.5,
    ]
}

fn pack_vertex(
    position: [f32; 3],
    bitangent_sign: f32,
    uv: [f32; 2],
    lmap: [f32; 2],
    normal: [f32; 3],
    tangent: [f32; 3],
) -> [u8; sz::GFX_WORLD_VERTEX] {
    let mut out = [0u8; sz::GFX_WORLD_VERTEX];
    let mut put = |offset: usize, bytes: [u8; 4]| out[offset..offset + 4].copy_from_slice(&bytes);
    put(0, position[0].to_le_bytes());
    put(4, position[1].to_le_bytes());
    put(8, position[2].to_le_bytes());
    put(12, bitangent_sign.to_le_bytes());
    put(16, [255; 4]);
    put(20, uv[0].to_le_bytes());
    put(24, uv[1].to_le_bytes());
    put(28, lmap[0].to_le_bytes());
    put(32, lmap[1].to_le_bytes());
    put(36, pack_unit_vec(normal).to_le_bytes());
    put(40, pack_unit_vec(tangent).to_le_bytes());
    out
}

pub(crate) fn pack_unit_vec(v: [f32; 3]) -> u32 {
    let component = |value: f32| {
        (value * dpvs_iw4::SKIN_PACKED_UNIT_VEC_SCALE + dpvs_iw4::SKIN_PACKED_UNIT_VEC_BIAS)
            .clamp(0.0, 255.0) as u8
    };
    u32::from_le_bytes([
        component(v[0]),
        component(v[1]),
        component(v[2]),
        dpvs_iw4::SKIN_PACKED_UNIT_VEC_W,
    ])
}

/// The host's open-ground texel, shaded from [`MIN_LIGHT`] at the left edge
/// to full at the right.
fn gradient_lightmap(texel: LightmapTexel) -> WorldLightmap {
    let (w, h) = (LIGHTMAP_WIDTH, LIGHTMAP_HEIGHT);
    let pixels = (w * h) as usize;
    let rgba = |value: [u8; 4]| -> Vec<u8> {
        (0..h)
            .flat_map(|_| {
                (0..w).flat_map(move |x| {
                    let f = MIN_LIGHT + (1.0 - MIN_LIGHT) * x as f32 / (w - 1) as f32;
                    let shade = |c: u8| (f32::from(c) * f).round() as u8;
                    [shade(value[0]), shade(value[1]), shade(value[2]), value[3]]
                })
            })
            .collect()
    };
    let image = |width: u32, height: u32, data: Vec<u8>, format: TextureFormat| {
        let mut image = Image::new(
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            format,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::linear();
        image
    };
    let mut secondary = rgba(texel.ambient);
    secondary.extend(rgba(texel.directional));
    // The sun's own shadows darken it indoors; the mask stays open.
    let mask = vec![texel.sun_mask; pixels];
    WorldLightmap {
        primary_image: Some(image(w, h, mask.clone(), TextureFormat::R8Unorm)),
        secondary_image: Some(image(w, h * 2, secondary, TextureFormat::Rgba8Unorm)),
        secondary_b_image: None,
        ambient_image: image(w, h, rgba(texel.ambient), TextureFormat::Rgba8Unorm),
        directional_image: image(w, h, rgba(texel.directional), TextureFormat::Rgba8Unorm),
        sun_mask_image: image(w, h, mask, TextureFormat::R8Unorm),
        ambient_source_name: "sandbox_lightmap_secondary".to_owned(),
        sun_mask_source_name: "sandbox_lightmap_primary".to_owned(),
        ambient_size: UVec2::new(w, h),
        sun_mask_size: UVec2::new(w, h),
    }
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

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn neg(a: [f32; 3]) -> [f32; 3] {
    [-a[0], -a[1], -a[2]]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn normalize(a: [f32; 3]) -> [f32; 3] {
    let len = length(a).max(1.0e-6);
    a.map(|c| c / len)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: SurfaceStyle = SurfaceStyle {
        material: 0,
        sort_key: 0,
        lightmapped: true,
        primary_light: 1,
        reflection_probe: 0,
        texture_span: 128.0,
        casts_sun_shadow: true,
        trans: false,
    };

    #[test]
    fn an_authored_ceiling_has_an_underside_below_the_ground_plane() {
        let mut faces = Vec::new();
        let min = [0.0, 0.0, -128.0];
        let max = [64.0, 64.0, -112.0];

        block_faces(min, max, STYLE, false, false, &mut faces);
        assert_eq!(faces.len(), 5);

        faces.clear();
        block_faces(min, max, STYLE, false, true, &mut faces);
        let underside = faces.iter().find(|face| face.normal == [0.0, 0.0, -1.0]).unwrap();
        assert!(underside.corners.iter().all(|point| point[2] == min[2]));
    }

    #[test]
    fn coplanar_box_faces_keep_the_nonoverlapping_area() {
        let top = |min, max| {
            let mut faces = Vec::new();
            block_faces(min, max, STYLE, false, false, &mut faces);
            faces.remove(0)
        };
        let mut out = Vec::new();
        let mut planes = std::collections::HashMap::new();
        emit_exposed_box_face(top([0.0, 0.0, -20.0], [10.0, 10.0, 0.0]), false, &mut planes, &mut out);
        emit_exposed_box_face(top([5.0, 0.0, -8.0], [15.0, 10.0, 0.0]), false, &mut planes, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].corners, [[10.0, 0.0, 0.0], [15.0, 0.0, 0.0], [15.0, 10.0, 0.0], [10.0, 10.0, 0.0]]);
    }

    #[test]
    fn a_floor_vertex_under_a_wall_has_the_same_light_on_both_tiles() {
        let wall = Occluder {
            min: [-1.0, -40.0, 0.0],
            max: [8.0, 40.0, 50.0],
            slope: None,
        };
        let normal = [0.0, 0.0, 1.0];
        let shared = [0.0, 0.0, 0.0];
        let directions = hemisphere(normal);
        let left = bake_tile(&[[-3.0, 0.0, 0.0], shared], normal, &directions, std::slice::from_ref(&wall));
        let right = bake_tile(&[shared, [256.0, 0.0, 0.0]], normal, &directions, &[wall]);

        assert!(left[0] < right[1], "the wall shades the nearer tile");
        assert!(left[1] > 0.0, "the buried vertex borrows exposed light");
        assert_eq!(left[1], right[0]);
    }
}

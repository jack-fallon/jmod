//! COD4 (IW3) GfxWorld into a `WorldDraw`. The world vertex is BO1's, and
//! the cell, portal and plane tables match; surfaces, AABB tree nodes,
//! primary lights and reflection probes have COD4's own layout.

use asset_material::MaterialCatalog;
use dpvs_iw4::{AABB_NODE_STRIDE, AabbNodeView, Bounds, CPlane, SurfRange};
use fastfile_iw3::{Ptr, ZonePtr, ZoneStream};

use crate::world_draw::{
    CameraRangeKind, CameraSurfRange, CameraSurfRanges, DpvsWorldData, OwnedPortal,
    RetailWorldVertexPayload, SurfaceDrawFields, WorldDraw, WorldLightmap, WorldLightmapGap,
    WorldPrimaryLight, make_material_batches, primary_mask_payload, secondary_page_payloads,
};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::{Image, UVec2};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::world_mesh::{
    WorldMeshError, WorldMeshStats, normalize_or_up, unpack_color, unpack_unit_vec,
};
use crate::{SurfaceCastsSunShadow, world_capture_from_casters};

const GFX_WORLD_VERTEX: usize = 44;
const SURFACE_FIRST_VERTEX: usize = 4;
const SURFACE_VERTEX_COUNT: usize = 8;
const SURFACE_TRI_COUNT: usize = 10;
const SURFACE_BASE_INDEX: usize = 12;
const CPLANE: usize = 20;
const GFX_CELL: usize = 56;
const GFX_PORTAL: usize = 68;
const GFX_STATIC_MODEL_INST: usize = 28;
const MATERIAL_GAME_FLAG_SKY: u8 = 8;

/// A copy of an asset header taken as the asset loads: COD4 loads headers
/// into the temp block, which the assets after it reuse. What the header
/// points at lives in the virtual block and stays put.
#[derive(Clone, Debug, Default)]
pub struct Iw3Header(pub Vec<u8>);

impl Iw3Header {
    pub fn capture(s: &ZoneStream<'_>, header: Ptr, len: usize) -> Option<Self> {
        s.slice_at(header, 0, len).ok().map(|b| Self(b.to_vec()))
    }

    pub fn u8(&self, off: usize) -> Option<u8> {
        self.0.get(off).copied()
    }

    pub fn u16(&self, off: usize) -> Option<u16> {
        Some(u16::from_le_bytes(
            self.0.get(off..off + 2)?.try_into().ok()?,
        ))
    }

    pub fn u32(&self, off: usize) -> Option<u32> {
        Some(u32::from_le_bytes(
            self.0.get(off..off + 4)?.try_into().ok()?,
        ))
    }

    pub fn i32(&self, off: usize) -> Option<i32> {
        self.u32(off).map(|v| v as i32)
    }

    pub fn ptr(&self, s: &ZoneStream<'_>, off: usize) -> Option<Ptr> {
        match s.decode_ptr(self.u32(off)?) {
            ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
            _ => None,
        }
    }
}

/// The parts of a COD4 GfxWorld header the draw needs.
#[derive(Clone, Debug)]
pub struct Iw3GfxWorld {
    pub header: Iw3Header,
    /// Materials whose surfaces carry layer blend weights in their vertex
    /// color (WaW's blended terrain). They draw their first layer only, so
    /// the weights must not tint it.
    pub layered_materials: std::collections::HashSet<usize>,
    /// Materials no zone defines (WaW's censored flag stubs): surfaces
    /// using them are not drawn, as retail shows nothing there.
    pub hidden_materials: std::collections::HashSet<usize>,
    pub vertex_count: usize,
    pub index_count: usize,
    pub surface_count: usize,
    pub lightmap_count: usize,
    pub cell_count: usize,
    pub plane_count: usize,
    pub node_count: usize,
    pub smodel_count: usize,
    pub static_surface_count: usize,
    pub static_surface_count_no_decal: usize,
    pub sun_primary_light_index: usize,
    pub sky_surf_count: usize,
}

fn mesh_err<T>(r: fastfile_iw3::Result<T>) -> Result<T, WorldMeshError> {
    r.map_err(|_| WorldMeshError::NoGeometry)
}

fn ptr(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Result<Option<Ptr>, WorldMeshError> {
    Ok(match mesh_err(s.ptr_at(p, off))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    })
}

impl Iw3GfxWorld {
    pub fn read(header: Iw3Header) -> Result<Self, WorldMeshError> {
        let u = |off| {
            header
                .u32(off)
                .map(|v| v as usize)
                .ok_or(WorldMeshError::NoGeometry)
        };
        Ok(Self {
            vertex_count: u(48)?,
            index_count: u(16)?,
            surface_count: u(24)?,
            lightmap_count: u(264)?,
            cell_count: u(240)?,
            plane_count: u(8)?,
            node_count: u(12)?,
            smodel_count: u(580)?,
            static_surface_count: u(584)?,
            static_surface_count_no_decal: u(588)?,
            sun_primary_light_index: u(216)?,
            sky_surf_count: u(32)?,
            layered_materials: Default::default(),
            hidden_materials: Default::default(),
            header,
        })
    }

    pub fn name<'s>(&self, s: &'s ZoneStream<'_>) -> Option<&'s str> {
        self.header.ptr(s, 0).and_then(|p| s.cstr(p).ok())
    }

    fn dpvs_u32(&self, off: usize) -> Result<u32, WorldMeshError> {
        self.header.u32(580 + off).ok_or(WorldMeshError::NoGeometry)
    }
}

fn material_slot(p: Ptr) -> fastfile_iw4::Ptr {
    fastfile_iw4::Ptr {
        block: p.block,
        offset: p.offset,
    }
}

pub fn build_iw3_world_draw(
    s: &ZoneStream<'_>,
    g: &Iw3GfxWorld,
    materials: MaterialCatalog,
    com_world: Option<&Iw3Header>,
    lightmaps: &[Iw3LightmapPage],
) -> Result<(WorldDraw, MaterialCatalog), WorldMeshError> {
    let vertices = g.header.ptr(s, 52).ok_or(WorldMeshError::NoGeometry)?;
    let indices = g.header.ptr(s, 20).ok_or(WorldMeshError::NoGeometry)?;
    let surfaces = g
        .header
        .ptr(s, 580 + 80)
        .ok_or(WorldMeshError::NoGeometry)?;

    let mut retail_vertices = Vec::with_capacity(g.vertex_count);
    let mut positions = Vec::with_capacity(g.vertex_count);
    let mut normals = Vec::with_capacity(g.vertex_count);
    let mut tangents = Vec::with_capacity(g.vertex_count);
    let mut colors = Vec::with_capacity(g.vertex_count);
    let mut texture_uvs = Vec::with_capacity(g.vertex_count);
    let mut lightmap_uvs = Vec::with_capacity(g.vertex_count);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for i in 0..g.vertex_count {
        let v = vertices.at(i * GFX_WORLD_VERTEX);
        let mut retail = [0u8; GFX_WORLD_VERTEX];
        retail.copy_from_slice(mesh_err(s.slice_at(v, 0, GFX_WORLD_VERTEX))?);
        crate::model_mesh::unit_binormal_sign(&mut retail);
        retail_vertices.push(retail);
        let f = |off| mesh_err(s.f32_at(v, off));
        let xyz = [f(0)?, f(4)?, f(8)?];
        for axis in 0..3 {
            min[axis] = min[axis].min(xyz[axis]);
            max[axis] = max[axis].max(xyz[axis]);
        }
        positions.push(xyz);
        normals.push(normalize_or_up(unpack_unit_vec(mesh_err(s.u32_at(v, 36))?)));
        let tangent = normalize_or_up(unpack_unit_vec(mesh_err(s.u32_at(v, 40))?));
        tangents.push([tangent[0], tangent[1], tangent[2], f(12)?]);
        colors.push(unpack_color(mesh_err(s.u32_at(v, 16))?));
        texture_uvs.push([f(20)?, f(24)?]);
        lightmap_uvs.push([f(28)?, f(32)?]);
    }

    let mut packed_indices: Vec<u32> = Vec::new();
    let mut surface_index_ranges = Vec::with_capacity(g.surface_count);
    let mut surface_vertex_layer = Vec::with_capacity(g.surface_count);
    let mut surface_first_vertex = Vec::with_capacity(g.surface_count);
    let mut surface_materials = Vec::with_capacity(g.surface_count);
    let mut surface_primary_lights = Vec::with_capacity(g.surface_count);
    let mut surface_reflection_probes = Vec::with_capacity(g.surface_count);
    let mut surface_lightmap_indices = Vec::with_capacity(g.surface_count);
    let mut authored_lightmapped = Vec::with_capacity(g.surface_count);
    let mut surface_draw_fields = Vec::with_capacity(g.surface_count);
    let surface_casts_sun_shadow = SurfaceCastsSunShadow::with_len(g.surface_count);
    let mut skipped_surfaces = 0usize;
    let mut sky_surfaces = 0usize;
    let mut sky_material = None;
    let mut unrouted_surfaces = 0usize;
    let mut undecided_state_bits_surfaces = 0usize;

    let lay = crate::Iw3Layout::of(s);
    for i in 0..g.surface_count {
        let surface = surfaces.at(i * lay.surface);
        let first_vertex = mesh_err(s.u32_at(surface, SURFACE_FIRST_VERTEX))? as usize;
        let vertex_count = mesh_err(s.u16_at(surface, SURFACE_VERTEX_COUNT))? as usize;
        let tri_count = mesh_err(s.u16_at(surface, SURFACE_TRI_COUNT))? as usize;
        let base_index = mesh_err(s.u32_at(surface, SURFACE_BASE_INDEX))? as usize;
        let lightmap_index = mesh_err(s.u8_at(surface, lay.surface_lightmap))?;
        let probe = mesh_err(s.u8_at(surface, lay.surface_probe))?;
        let primary_light = mesh_err(s.u8_at(surface, lay.surface_primary_light))?;
        surface_vertex_layer.push(mesh_err(s.i32_at(surface, 0))?);
        surface_first_vertex.push(first_vertex as u32);

        let material = materials.material_index(material_slot(surface.at(lay.surface_material)));
        if material.is_some_and(|index| g.layered_materials.contains(&index.get())) {
            let end = (first_vertex + vertex_count).min(colors.len());
            for v in first_vertex.min(end)..end {
                colors[v] = [1.0; 4];
                retail_vertices[v][16..20].copy_from_slice(&[0xff; 4]);
            }
        }
        let authored = material.and_then(|index| materials.materials.get(index.get()));
        let pass = crate::world_draw::surface_pass(&materials, authored);
        authored_lightmapped
            .push(usize::from(lightmap_index) < g.lightmap_count && pass.takes_lightmap());
        let is_sky =
            pass.sky || authored.is_some_and(|m| m.info_game_flags & MATERIAL_GAME_FLAG_SKY != 0);
        if is_sky && sky_material.is_none() {
            sky_material = material.map(|index| index.get());
        }
        unrouted_surfaces += usize::from(pass.unrouted);
        undecided_state_bits_surfaces += usize::from(pass.state_bits_undecided);

        surface_materials.push(material.map(|index| index.get()));
        surface_primary_lights.push(primary_light);
        surface_reflection_probes.push(probe);
        surface_lightmap_indices.push(lightmap_index);
        surface_draw_fields.push(SurfaceDrawFields {
            first_vertex: first_vertex as u32,
            tri_count: tri_count as u16,
            base_index: base_index as u32,
            lightmap_index,
            reflection_probe_index: probe,
            primary_light_index: primary_light,
        });

        let range_start = packed_indices.len() as u32;
        if material.is_some_and(|index| g.hidden_materials.contains(&index.get())) {
            skipped_surfaces += 1;
            surface_index_ranges.push((range_start, 0));
            continue;
        }
        if is_sky {
            sky_surfaces += 1;
        }
        if pass.shadow_only
            || first_vertex + vertex_count > g.vertex_count
            || base_index + tri_count * 3 > g.index_count
        {
            skipped_surfaces += 1;
            surface_index_ranges.push((range_start, 0));
            continue;
        }
        let mut ok = true;
        for t in 0..tri_count * 3 {
            let local = mesh_err(s.u16_at(indices, (base_index + t) * 2))? as usize;
            let absolute = first_vertex + local;
            if absolute >= g.vertex_count {
                ok = false;
                break;
            }
            packed_indices.push(absolute as u32);
        }
        let count = if ok {
            (tri_count * 3) as u32
        } else {
            packed_indices.truncate(range_start as usize);
            skipped_surfaces += 1;
            0
        };
        surface_index_ranges.push((range_start, count));
    }

    // The map's own bounds: a map built from props has little world mesh,
    // and the camera's far plane is sized from these.
    for axis in 0..3 {
        if let (Some(lo), Some(hi)) = (
            g.header.u32(344 + axis * 4).map(f32::from_bits),
            g.header.u32(356 + axis * 4).map(f32::from_bits),
        ) && lo.is_finite()
            && hi.is_finite()
            && lo <= hi
        {
            min[axis] = min[axis].min(lo);
            max[axis] = max[axis].max(hi);
        }
    }
    let stats = WorldMeshStats {
        vertices: positions.len(),
        triangles: packed_indices.len() / 3,
        surfaces: g.surface_count,
        skipped_surfaces,
        sky_surfaces,
        sky_material,
        unrouted_surfaces,
        undecided_state_bits_surfaces,
        min,
        max,
        bounds: None,
    };

    let lightmap = decode_iw3_lightmaps(lightmaps, g.lightmap_count);
    let surface_lightmapped = if lightmap.is_ok() {
        authored_lightmapped
    } else {
        vec![false; g.surface_count]
    };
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

    let mut dpvs = extract_iw3_dpvs(s, g, surfaces)?;
    if let Some(sky) = g.header.ptr(s, 36) {
        dpvs.sky_start_surfs = (0..g.sky_surf_count)
            .map(|i| mesh_err(s.u32_at(sky, i * 4)))
            .collect::<Result<Vec<_>, _>>()?;
    }
    let mut reflection_probes = Vec::new();
    if let Some(probes) = g.header.ptr(s, 232) {
        for i in 0..g.header.u32(228).unwrap_or(0) as usize {
            let probe = probes.at(i * 16);
            let f = |off| mesh_err(s.f32_at(probe, off));
            reflection_probes.push(crate::world_draw::WorldReflectionProbe {
                t6_lighting_sh: None,
                image: materials.image_index(material_slot(probe.at(12))),
                origin: [f(0)?, f(4)?, f(8)?],
            });
        }
    }
    let primary_lights = match com_world {
        Some(world) => extract_iw3_primary_lights(s, world, g.sun_primary_light_index)?,
        None => Vec::new(),
    };

    Ok((
        WorldDraw {
            sky_model: None,
            t5_sun_light: None,
            batches,
            lightmap,
            stats,
            retail_vertices: RetailWorldVertexPayload::T5(retail_vertices),
            vertex_layer: Vec::new(),
            surface_vertex_layer,
            surface_first_vertex,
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
            sort_key_distortion: None,
            capture: world_capture_from_casters(surface_casts_sun_shadow),
            brush_models: Vec::new(),
            brush_model_bounds: Vec::new(),
            surface_materials,
            primary_lights,
            light_defs: Vec::new(),
            sun_primary_light_count: g.sun_primary_light_index as u32,
            light_region_hulls: None,
            shadow_geometry: Vec::new(),
            reflection_probes,
            dpvs,
            outdoor_image_name: None,
            outdoor_image: None,
            outdoor_lookup: [0; 16],
            sun_effects: None,
            t5_sky_dynamic_intensity: None,
            t5_sun_parse_exposure: None,
            t5_tree_scatter_intensity: None,
            t5_tree_scatter_amount: None,
            t5_exposure_volume_count: 0,
            t6_exposure: None,
            t6_smodel_sun_visibility: Vec::new(),
        },
        materials,
    ))
}

fn read_mins_maxs(s: &ZoneStream<'_>, p: Ptr) -> Result<Bounds, WorldMeshError> {
    let f = |off| mesh_err(s.f32_at(p, off));
    Ok(Bounds::from_mins_maxs(
        [f(0)?, f(4)?, f(8)?],
        [f(12)?, f(16)?, f(20)?],
    ))
}

fn extract_iw3_dpvs(
    s: &ZoneStream<'_>,
    g: &Iw3GfxWorld,
    surfaces: Ptr,
) -> Result<DpvsWorldData, WorldMeshError> {
    let lay = crate::Iw3Layout::of(s);
    let u = |off| g.dpvs_u32(off);
    let (lit_begin, lit_end) = (u(12)?, u(16)?);
    let (decal_begin, decal_end) = (u(20)?, u(24)?);
    let (emissive_begin, emissive_end) = (u(28)?, u(32)?);
    let mut out = DpvsWorldData::new(CameraSurfRanges::new(
        CameraSurfRange {
            kind: CameraRangeKind::LitOpaque,
            begin: lit_begin,
            end: lit_end,
        },
        vec![
            CameraSurfRange {
                kind: CameraRangeKind::Decal,
                begin: decal_begin,
                end: decal_end,
            },
            CameraSurfRange {
                kind: CameraRangeKind::Emissive,
                begin: emissive_begin,
                end: emissive_end,
            },
        ],
    ));
    out.cell_count = g.cell_count;
    out.lit_opaque_begin = lit_begin;
    out.lit_opaque_end = lit_end;
    out.emissive_surfs_begin = emissive_begin;
    out.emissive_surfs_end = emissive_end;
    out.static_surface_count = g.static_surface_count;
    out.static_surface_count_no_decal = g.static_surface_count_no_decal;

    if let (Some(planes), Some(nodes)) = (g.header.ptr(s, 244), g.header.ptr(s, 248)) {
        for i in 0..g.plane_count {
            let p = planes.at(i * CPLANE);
            let f = |off| mesh_err(s.f32_at(p, off));
            out.planes.push(CPlane {
                normal: [f(0)?, f(4)?, f(8)?],
                dist: f(12)?,
                r#type: mesh_err(s.u8_at(p, 16))?,
            });
        }
        for i in 0..g.node_count {
            out.nodes.push(mesh_err(s.u16_at(nodes, i * 2))?);
        }
    }
    if let Some(sorted) = g.header.ptr(s, 580 + 72) {
        for i in 0..g.static_surface_count + g.static_surface_count_no_decal {
            out.sorted_surf_index
                .push(mesh_err(s.u16_at(sorted, i * 2))?);
        }
    }
    for i in 0..g.surface_count {
        out.surface_bounds.push(read_mins_maxs(
            s,
            surfaces.at(i * lay.surface + lay.surface_bounds),
        )?);
    }
    if let Some(insts) = g.header.ptr(s, 580 + 76) {
        for i in 0..g.smodel_count {
            out.smodel_bounds
                .push(read_mins_maxs(s, insts.at(i * GFX_STATIC_MODEL_INST))?);
        }
    }

    out.cell_roots = vec![SurfRange::default(); g.cell_count];
    out.aabb_trees = vec![Vec::new(); g.cell_count];
    out.aabb_smodel_indices = vec![Vec::new(); g.cell_count];
    let Some(cells) = g.header.ptr(s, 260) else {
        return out.checked();
    };
    for i in 0..g.cell_count {
        let cell = cells.at(i * GFX_CELL);
        let aabb_count = mesh_err(s.i32_at(cell, 24))?.max(0) as usize;
        if let (true, Some(tree)) = (aabb_count > 0, ptr(s, cell, 28)?) {
            out.cell_roots[i] = SurfRange {
                start: mesh_err(s.u16_at(tree, 28))?,
                count: mesh_err(s.u16_at(tree, 26))?,
            };
            let mut nodes = Vec::with_capacity(aabb_count);
            let mut smodel_indices: Vec<u16> = Vec::new();
            for j in 0..aabb_count {
                let n = tree.at(j * lay.aabb);
                let children = mesh_err(s.i32_at(n, lay.aabb_children))?;
                let children_offset = if children > 0 {
                    ((children as usize) / lay.aabb * AABB_NODE_STRIDE) as i32
                } else {
                    children
                };
                let smodel_index_start = smodel_indices.len() as u32;
                let smodel_count = mesh_err(s.u16_at(n, lay.aabb_smodel_count))?;
                if let Some(indexes) = ptr(s, n, lay.aabb_smodel_indexes)? {
                    for k in 0..smodel_count as usize {
                        smodel_indices.push(mesh_err(s.u16_at(indexes, k * 2))?);
                    }
                }
                nodes.push(AabbNodeView {
                    bounds: read_mins_maxs(s, n)?,
                    child_count: mesh_err(s.u16_at(n, 24))?,
                    children_offset,
                    start_surf: mesh_err(s.u16_at(n, 28))?,
                    surface_count: mesh_err(s.u16_at(n, 26))?,
                    start_surf_no_decal: match lay.aabb_no_decal {
                        Some((_, start)) => mesh_err(s.u16_at(n, start))?,
                        None => mesh_err(s.u16_at(n, 28))?,
                    },
                    surface_count_no_decal: match lay.aabb_no_decal {
                        Some((count, _)) => mesh_err(s.u16_at(n, count))?,
                        None => mesh_err(s.u16_at(n, 26))?,
                    },
                    smodel_index_start,
                    smodel_index_count: smodel_indices.len() as u16 - smodel_index_start as u16,
                });
            }
            out.aabb_trees[i] = nodes;
            out.aabb_smodel_indices[i] = smodel_indices;
        }

        let portal_count = mesh_err(s.i32_at(cell, 32))?.max(0) as usize;
        let mut cell_portals = Vec::with_capacity(portal_count);
        if let (true, Some(arr)) = (portal_count > 0, ptr(s, cell, 36)?) {
            for j in 0..portal_count {
                let portal = arr.at(j * GFX_PORTAL);
                let f = |off| mesh_err(s.f32_at(portal, off));
                let plane = [f(12)?, f(16)?, f(20)?, f(24)?];
                let neighbor = match ptr(s, portal, 32)? {
                    Some(target)
                        if target.block == cells.block && target.offset >= cells.offset =>
                    {
                        let delta = (target.offset - cells.offset) as usize;
                        if delta % GFX_CELL == 0 {
                            (delta / GFX_CELL) as u16
                        } else {
                            u16::MAX
                        }
                    }
                    _ => u16::MAX,
                };
                let vert_start = out.portal_verts.len();
                if let Some(verts) = ptr(s, portal, 36)? {
                    for k in 0..mesh_err(s.u8_at(portal, 40))? as usize {
                        let v = verts.at(k * 12);
                        let fv = |off| mesh_err(s.f32_at(v, off));
                        out.portal_verts.push([fv(0)?, fv(4)?, fv(8)?]);
                    }
                }
                let hull_axis = [[f(44)?, f(48)?, f(52)?], [f(56)?, f(60)?, f(64)?]];
                cell_portals.push(OwnedPortal {
                    plane,
                    neighbor,
                    vert_start,
                    vert_count: out.portal_verts.len() - vert_start,
                    hull_axis: Some(hull_axis),
                });
            }
        }
        out.portals_per_cell.push(cell_portals);

        let mut probes = Vec::new();
        if let Some(arr) = ptr(s, cell, 52)? {
            for k in 0..mesh_err(s.u8_at(cell, 48))? as usize {
                probes.push(mesh_err(s.u8_at(arr, k))?);
            }
        }
        out.cell_reflection_probes.push(probes);
    }
    out.checked()
}

fn extract_iw3_primary_lights(
    s: &ZoneStream<'_>,
    world: &Iw3Header,
    sun_primary_light_index: usize,
) -> Result<Vec<WorldPrimaryLight>, WorldMeshError> {
    let count = world.u32(8).unwrap_or(0) as usize;
    let Some(lights) = world.ptr(s, 12) else {
        return Ok(Vec::new());
    };
    let lay = crate::Iw3Layout::of(s);
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let light = lights.at(index * lay.primary_light);
        let f = |off: usize| mesh_err(s.f32_at(light, off + lay.primary_light_shift));
        out.push(WorldPrimaryLight {
            is_sun: index != 0 && index <= sun_primary_light_index,
            light_type: mesh_err(s.u8_at(light, 0))?,
            can_cast_shadow: mesh_err(s.u8_at(light, 1))? != 0,
            exponent: mesh_err(s.u8_at(light, 2))?,
            color: [f(4)?, f(8)?, f(12)?],
            direction: [f(16)?, f(20)?, f(24)?],
            origin: [f(28)?, f(32)?, f(36)?],
            radius: f(40)?,
            cos_outer: f(44)?,
            cos_inner: f(48)?,
            cos_half_fov_expanded: f(52)?,
            def_name: ptr(s, light, 64 + lay.primary_light_shift)?
                .and_then(|p| s.cstr(p).ok())
                .map(str::to_owned),
            falloff_image_width: None,
            lmap_lookup_start: 0,
            attenuation_image: None,
            attenuation_sampler: 0,
            t5_attenuation: None,
            t5_falloff: None,
            t5_a_ab_b: None,
            t5_angle: None,
            t5_cookie0: None,
            t5_cookie1: None,
            t5_cookie2: None,
            t5_diffuse_color: None,
            t5_specular_color: None,
        });
    }
    Ok(out)
}

/// One COD4 lightmap image as it loaded: COD4 keeps lightmap pixels in the
/// zone, under `*lightmapN_primary` and `*lightmapN_secondary`.
#[derive(Clone, Debug)]
pub struct Iw3LightmapImage {
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub format: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Iw3LightmapPage {
    pub primary: Option<Iw3LightmapImage>,
    pub secondary: Option<Iw3LightmapImage>,
}

const D3DFMT_A8R8G8B8: u32 = 21;
const D3DFMT_L8: u32 = 50;

fn decode_iw3_lightmaps(
    pages: &[Iw3LightmapPage],
    count: usize,
) -> Result<Vec<Option<WorldLightmap>>, WorldLightmapGap> {
    if count == 0 {
        return Err(WorldLightmapGap::Missing);
    }
    let mut out = Vec::with_capacity(count);
    let mut last_err = None;
    for i in 0..count {
        let page = pages.get(i);
        match decode_iw3_lightmap(
            page.and_then(|p| p.primary.as_ref()),
            page.and_then(|p| p.secondary.as_ref()),
        ) {
            Ok(lightmap) => out.push(Some(lightmap)),
            Err(err) => {
                out.push(None);
                last_err = Some(err);
            }
        }
    }
    if out.iter().all(Option::is_none) {
        return Err(last_err.unwrap_or(WorldLightmapGap::Missing));
    }
    Ok(out)
}

fn rgba_image(width: u32, height: u32, pixels: Vec<u8>, format: TextureFormat) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        format,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// COD4's lightmap pair is MW2's: an A8R8G8B8 secondary holding the ambient
/// page over the directional one, and an L8 sun mask as the primary.
fn decode_iw3_lightmap(
    primary: Option<&Iw3LightmapImage>,
    secondary: Option<&Iw3LightmapImage>,
) -> Result<WorldLightmap, WorldLightmapGap> {
    let secondary = secondary.ok_or(WorldLightmapGap::MissingSecondary)?;
    let primary = primary.ok_or(WorldLightmapGap::MissingPrimary)?;
    if secondary.width == 0 || secondary.height < 2 || secondary.height % 2 != 0 {
        return Err(WorldLightmapGap::InvalidDimensions {
            width: secondary.width,
            height: secondary.height,
            depth: 1,
        });
    }
    if secondary.format != D3DFMT_A8R8G8B8 {
        return Err(WorldLightmapGap::UnsupportedSecondaryFormat(secondary.format));
    }
    if primary.format != D3DFMT_L8 {
        return Err(WorldLightmapGap::UnsupportedPrimaryFormat(primary.format));
    }
    if primary.width == 0 || primary.height == 0 {
        return Err(WorldLightmapGap::InvalidDimensions {
            width: primary.width,
            height: primary.height,
            depth: 1,
        });
    }
    let width = u32::from(secondary.width);
    let page_height = usize::from(secondary.height / 2);
    let row_bytes = usize::from(secondary.width) * 4;
    let (ambient, directional) =
        secondary_page_payloads(&secondary.pixels, row_bytes, page_height)?;
    let mut both = Vec::with_capacity(ambient.len() * 2);
    both.extend_from_slice(&ambient);
    both.extend_from_slice(&directional);
    let primary_size = UVec2::new(u32::from(primary.width), u32::from(primary.height));
    let secondary_size = UVec2::new(width, page_height as u32);
    if primary_size.x * secondary_size.y != primary_size.y * secondary_size.x {
        return Err(WorldLightmapGap::MismatchedAspectRatio {
            primary: primary_size,
            secondary: secondary_size,
        });
    }
    let mask = primary_mask_payload(&primary.pixels, primary.width, primary.height)?.to_vec();
    let primary_image = rgba_image(primary_size.x, primary_size.y, mask, TextureFormat::R8Unorm);
    Ok(WorldLightmap {
        sun_mask_image: primary_image.clone(),
        primary_image: Some(primary_image),
        secondary_image: Some(rgba_image(
            width,
            u32::from(secondary.height),
            both,
            TextureFormat::Rgba8Unorm,
        )),
        secondary_b_image: None,
        ambient_image: rgba_image(width, page_height as u32, ambient, TextureFormat::Rgba8Unorm),
        directional_image: rgba_image(
            width,
            page_height as u32,
            directional,
            TextureFormat::Rgba8Unorm,
        ),
        ambient_source_name: secondary.name.clone(),
        sun_mask_source_name: primary.name.clone(),
        ambient_size: secondary_size,
        sun_mask_size: primary_size,
    })
}

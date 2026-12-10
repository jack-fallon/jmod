use asset_material::MaterialDefinitions;
use dpvs_iw4::Bounds;
use fastfile_nx1::{GfxWorldGeometry, Ptr, StreamError, ZoneStream};

use crate::world_draw::make_material_batches;
use crate::world_mesh::{normalize_or_up, unpack_color};
use crate::{
    CameraRangeKind, CameraSurfRange, CameraSurfRanges, DpvsWorldData, GfxBrushModelBounds,
    GfxBrushModelSurfs, RetailWorldVertexPayload, SurfaceCastsSunShadow, SurfaceDrawFields,
    WorldCapture, WorldDraw, WorldLightmapGap, WorldMeshStats, surface_pass,
};

#[derive(Debug)]
pub enum Nx1WorldDrawError {
    Stream(StreamError),
    MissingTables,
    OutputBudget,
    InvalidGeometry { table: &'static str, index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nx1WorldDrawGap {
    VertexLayer,
    MaterialTechniques,
    Visibility,
    Lighting,
    SunShadow,
    StaticModels,
}

#[derive(Clone, Debug)]
pub struct Nx1WorldDrawProduct {
    pub draw: WorldDraw,
    pub gaps: Vec<Nx1WorldDrawGap>,
}

impl core::fmt::Display for Nx1WorldDrawError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Stream(error) => write!(f, "reading NX1 world: {error:?}"),
            Self::MissingTables => write!(f, "NX1 world is missing required geometry tables"),
            Self::OutputBudget => write!(f, "NX1 world conversion exceeds its output budget"),
            Self::InvalidGeometry { table, index } => {
                write!(f, "NX1 world {table} row {index} is invalid")
            }
        }
    }
}

impl std::error::Error for Nx1WorldDrawError {}

impl From<StreamError> for Nx1WorldDrawError {
    fn from(value: StreamError) -> Self {
        Self::Stream(value)
    }
}

type Result<T> = core::result::Result<T, Nx1WorldDrawError>;

fn invalid(table: &'static str, index: usize) -> Nx1WorldDrawError {
    Nx1WorldDrawError::InvalidGeometry { table, index }
}

fn charge(total: &mut usize, count: usize, stride: usize, budget: usize) -> Result<()> {
    *total = total
        .checked_add(
            count
                .checked_mul(stride)
                .ok_or(Nx1WorldDrawError::OutputBudget)?,
        )
        .filter(|&bytes| bytes <= budget)
        .ok_or(Nx1WorldDrawError::OutputBudget)?;
    Ok(())
}

fn span(s: &ZoneStream<'_>, ptr: Option<Ptr>, count: usize, stride: usize) -> Result<()> {
    if count != 0 {
        let bytes = count
            .checked_mul(stride)
            .ok_or(Nx1WorldDrawError::OutputBudget)?;
        s.slice_at(ptr.ok_or(Nx1WorldDrawError::MissingTables)?, 0, bytes)?;
    }
    Ok(())
}

fn bounds(s: &ZoneStream<'_>, p: Ptr, index: usize) -> Result<GfxBrushModelBounds> {
    let mid = [s.f32_at(p, 0)?, s.f32_at(p, 4)?, s.f32_at(p, 8)?];
    let half = [s.f32_at(p, 12)?, s.f32_at(p, 16)?, s.f32_at(p, 20)?];
    bounds_values(mid, half, index)
}

fn bounds_values(mid: [f32; 3], half: [f32; 3], index: usize) -> Result<GfxBrushModelBounds> {
    if mid.iter().chain(&half).any(|v| !v.is_finite())
        || half.iter().any(|&v| v < 0.0)
        || (0..3).any(|axis| {
            !(mid[axis] - half[axis]).is_finite() || !(mid[axis] + half[axis]).is_finite()
        })
    {
        return Err(invalid("bounds", index));
    }
    Ok(GfxBrushModelBounds { mid, half })
}

fn unit_vec(packed: u32, index: usize) -> Result<[f32; 3]> {
    let signed = [0, 10, 20].map(|shift| (((packed >> shift) & 1023) << 22) as i32 >> 22);
    if signed.contains(&-512) {
        return Err(invalid("packed direction", index));
    }
    Ok(normalize_or_up(signed.map(|v| v as f32 / 511.0)))
}

fn native_direction(direction: [f32; 3]) -> u32 {
    let [x, y, z] = direction.map(|v| (v * 127.0).round() as i16 + 127);
    u32::from_le_bytes([x as u8, y as u8, z as u8, 63])
}

pub fn build_nx1_world_draw(
    s: &ZoneStream<'_>,
    g: GfxWorldGeometry,
    materials: &MaterialDefinitions,
    mut resolve_material: impl FnMut(Ptr) -> Option<usize>,
    output_budget: usize,
) -> Result<Nx1WorldDrawProduct> {
    let mut cost = core::mem::size_of::<WorldDraw>();
    charge(&mut cost, g.vertex_count, 192, output_budget)?;
    charge(&mut cost, g.surface_count, 1024, output_budget)?;
    charge(&mut cost, g.model_count, 64, output_budget)?;
    charge(&mut cost, g.sky_count, 32, output_budget)?;
    charge(&mut cost, g.vertex_layer_bytes, 1, output_budget)?;
    if g.vertex_count == 0 || g.surface_count == 0 || g.vertex_count > u32::MAX as usize {
        return Err(Nx1WorldDrawError::MissingTables);
    }
    span(s, g.vertices, g.vertex_count, 44)?;
    span(s, g.indices, g.index_count, 2)?;
    span(s, g.surfaces, g.surface_count, 24)?;
    span(s, g.skies, g.sky_count, 16)?;
    span(s, g.models, g.model_count, 56)?;
    span(s, g.vertex_layer, g.vertex_layer_bytes, 1)?;
    let sorted_count = g.static_surface_count;
    if sorted_count > g.surface_count {
        return Err(invalid("sorted surface count", 0));
    }
    charge(&mut cost, sorted_count, 2, output_budget)?;
    let sorted = g.sorted_surfaces;
    let surface_bounds = g.surface_bounds;
    span(s, sorted, sorted_count, 2)?;
    span(s, surface_bounds, g.surface_count, 32)?;
    let mut index_count = 0usize;
    for index in 0..g.surface_count {
        let surface = g.surface(s, index)?;
        let count = surface.triangle_count * 3;
        if surface
            .first_vertex
            .checked_add(surface.vertex_count)
            .is_none_or(|end| end > g.vertex_count)
            || surface
                .first_index
                .checked_add(count)
                .is_none_or(|end| end > g.index_count)
            || (count > 0 && surface.vertex_count == 0)
        {
            return Err(invalid("surface range", index));
        }
        index_count = index_count
            .checked_add(count)
            .ok_or(Nx1WorldDrawError::OutputBudget)?;
        charge(&mut cost, count, 224, output_budget)?;
    }
    if index_count > u32::MAX as usize {
        return Err(Nx1WorldDrawError::OutputBudget);
    }
    let mut sky = vec![false; g.surface_count];
    let mut sky_indices = Vec::new();
    g.sky_surface_indices(s, |surface| {
        sky[surface] = true;
        sky_indices.push(surface as u32);
    })?;
    charge(&mut cost, sky_indices.len(), 4, output_budget)?;
    let mut positions = Vec::with_capacity(g.vertex_count);
    let mut normals = Vec::with_capacity(g.vertex_count);
    let mut tangents = Vec::with_capacity(g.vertex_count);
    let mut colors = Vec::with_capacity(g.vertex_count);
    let mut texture_uvs = Vec::with_capacity(g.vertex_count);
    let mut lightmap_uvs = Vec::with_capacity(g.vertex_count);
    let mut native_vertices = Vec::with_capacity(g.vertex_count);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for index in 0..g.vertex_count {
        let vertex = g.vertex(s, index)?;
        if vertex
            .position
            .iter()
            .chain(&vertex.texture_uv)
            .chain(&vertex.lightmap_uv)
            .chain(core::iter::once(&vertex.binormal_sign))
            .any(|v| !v.is_finite())
        {
            return Err(invalid("vertex", index));
        }
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.position[axis]);
            max[axis] = max[axis].max(vertex.position[axis]);
        }
        positions.push(vertex.position);
        let normal = unit_vec(vertex.packed_normal, index)?;
        normals.push(normal);
        let tangent = unit_vec(vertex.packed_tangent, index)?;
        tangents.push([tangent[0], tangent[1], tangent[2], vertex.binormal_sign]);
        colors.push(unpack_color(vertex.packed_color));
        texture_uvs.push(vertex.texture_uv);
        lightmap_uvs.push(vertex.lightmap_uv);
        let words = [
            vertex.position[0].to_bits(),
            vertex.position[1].to_bits(),
            vertex.position[2].to_bits(),
            vertex.binormal_sign.to_bits(),
            vertex.packed_color,
            vertex.texture_uv[0].to_bits(),
            vertex.texture_uv[1].to_bits(),
            vertex.lightmap_uv[0].to_bits(),
            vertex.lightmap_uv[1].to_bits(),
            native_direction(normal),
            native_direction(tangent),
        ];
        let mut native = [0; asset_iw4::size::GFX_WORLD_VERTEX];
        const _: () = assert!(asset_iw4::size::GFX_WORLD_VERTEX == 44);
        for (output, word) in native.chunks_exact_mut(4).zip(words) {
            output.copy_from_slice(&word.to_le_bytes());
        }
        native_vertices.push(native);
    }
    let mut packed_indices = Vec::with_capacity(index_count);
    let mut surface_index_ranges = Vec::with_capacity(g.surface_count);
    let mut surface_materials = Vec::with_capacity(g.surface_count);
    let mut surface_draw_fields = Vec::with_capacity(g.surface_count);
    let mut surface_lightmap_indices = Vec::with_capacity(g.surface_count);
    let mut surface_reflection_probes = Vec::with_capacity(g.surface_count);
    let mut surface_primary_lights = Vec::with_capacity(g.surface_count);
    let mut skipped = 0;
    let mut unrouted = 0;
    let mut undecided = 0;
    for index in 0..g.surface_count {
        let row = g.surface(s, index)?;
        let material = resolve_material(g.surfaces.unwrap().at(index * 24 + 16));
        let authored = material
            .map(|index| {
                materials
                    .materials
                    .get(index)
                    .ok_or_else(|| invalid("material index", index))
            })
            .transpose()?;
        let pass = surface_pass(materials, authored);
        sky[index] |= pass.sky;
        unrouted += usize::from(authored.is_none() || pass.unrouted);
        undecided += usize::from(authored.is_none() || pass.state_bits_undecided);
        surface_materials.push(material);
        surface_lightmap_indices.push(row.lightmap_index);
        surface_reflection_probes.push(row.reflection_probe_index);
        surface_primary_lights.push(row.primary_light_index);
        surface_draw_fields.push(SurfaceDrawFields {
            first_vertex: row.first_vertex as u32,
            tri_count: row.triangle_count as u16,
            base_index: row.first_index as u32,
            lightmap_index: row.lightmap_index,
            reflection_probe_index: row.reflection_probe_index,
            primary_light_index: row.primary_light_index,
        });
        let begin = packed_indices.len() as u32;
        for local_index in row.first_index..row.first_index + row.triangle_count * 3 {
            let local = g.index(s, local_index)?;
            if local >= row.vertex_count {
                return Err(invalid("surface local index", index));
            }
            if !pass.shadow_only {
                packed_indices.push((row.first_vertex + local) as u32);
            }
        }
        skipped += usize::from(pass.shadow_only);
        surface_index_ranges.push((begin, packed_indices.len() as u32 - begin));
    }
    let mut brush_models = Vec::with_capacity(g.model_count);
    let mut brush_model_bounds = Vec::with_capacity(g.model_count);
    for index in 0..g.model_count {
        let row = g.models.unwrap().at(index * 56);
        let surface_count = s.u16_at(row, 52)?;
        let start_surf = s.u16_at(row, 54)?;
        if surface_count != 0
            && usize::from(start_surf) + usize::from(surface_count) > g.surface_count
        {
            return Err(invalid("brush surface range", index));
        }
        brush_models.push(GfxBrushModelSurfs {
            start_surf,
            surface_count,
            surface_count_no_decal: 0,
        });
        brush_model_bounds.push(bounds(s, row.at(24), index)?);
    }
    let camera_range = |kind, [begin, end]: [u32; 2]| -> Result<CameraSurfRange> {
        if begin > end || end as usize > sorted_count {
            return Err(invalid("camera surface range", begin as usize));
        }
        Ok(CameraSurfRange { kind, begin, end })
    };
    let opaque = camera_range(CameraRangeKind::LitOpaque, g.camera_surface_ranges[0])?;
    let trans = camera_range(CameraRangeKind::LitTrans, g.camera_surface_ranges[1])?;
    let emissive = camera_range(CameraRangeKind::Emissive, g.camera_surface_ranges[2])?;
    let mut dpvs = DpvsWorldData::new(CameraSurfRanges::new(opaque, vec![trans, emissive]));
    dpvs.static_surface_count = sorted_count;
    dpvs.lit_opaque_begin = opaque.begin;
    dpvs.lit_opaque_end = opaque.end;
    dpvs.emissive_surfs_begin = emissive.begin;
    dpvs.emissive_surfs_end = emissive.end;
    dpvs.sky_start_surfs = sky_indices;
    for index in 0..sorted_count {
        let surface = s.u16_at(sorted.unwrap(), index * 2)?;
        if usize::from(surface) >= g.surface_count {
            return Err(invalid("sorted surface", index));
        }
        dpvs.sorted_surf_index.push(surface);
    }
    if let Some(table) = surface_bounds {
        for index in 0..g.surface_count {
            let value = bounds(s, table.at(index * 32), index)?;
            dpvs.surface_bounds
                .push(Bounds::from_mid_half(value.mid, value.half));
        }
    }
    let source = g.bounds.map(f32::from_bits);
    let world_bounds = bounds_values(
        [source[0], source[1], source[2]],
        [source[3], source[4], source[5]],
        0,
    )?;
    let source_bounds = core::array::from_fn(|index| {
        let axis = index % 3;
        if index < 3 {
            world_bounds.mid[axis] - world_bounds.half[axis]
        } else {
            world_bounds.mid[axis] + world_bounds.half[axis]
        }
    });
    let surface_lightmapped = vec![false; g.surface_count];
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
    let draw = WorldDraw {
        batches,
        sky_model: None,
        lightmap: Err(WorldLightmapGap::SourceLayout(
            "NX1 tiled lightmaps require conversion",
        )),
        stats: WorldMeshStats {
            vertices: g.vertex_count,
            triangles: packed_indices.len() / 3,
            surfaces: g.surface_count,
            skipped_surfaces: skipped,
            sky_surfaces: sky.iter().filter(|&&sky| sky).count(),
            sky_material: None,
            unrouted_surfaces: unrouted,
            undecided_state_bits_surfaces: undecided,
            min,
            max,
            bounds: Some(source_bounds),
        },
        retail_vertices: RetailWorldVertexPayload::Iw4(native_vertices),
        vertex_layer: Vec::new(),
        surface_vertex_layer: Vec::new(),
        surface_first_vertex: surface_draw_fields.iter().map(|s| s.first_vertex).collect(),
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
        sort_key_distortion: Some(g.sort_key_distortion),
        capture: WorldCapture {
            packed_draw_surfs: vec![dpvs_iw4::GfxDrawSurf::from_packed(0); g.surface_count],
            casters: SurfaceCastsSunShadow::with_len(g.surface_count),
            sort_trigger: None,
        },
        brush_models,
        brush_model_bounds,
        surface_materials,
        primary_lights: Vec::new(),
        light_defs: Vec::new(),
        sun_primary_light_count: 0,
        light_region_hulls: None,
        shadow_geometry: Vec::new(),
        reflection_probes: Vec::new(),
        dpvs,
        outdoor_image_name: None,
        outdoor_image: None,
        outdoor_lookup: [0; 16],
        sun_effects: None,
        t5_sun_parse_exposure: None,
        t5_sky_dynamic_intensity: None,
        t6_exposure: None,
        t6_smodel_sun_visibility: Vec::new(),
        t5_sun_light: None,
        t5_tree_scatter_intensity: None,
        t5_tree_scatter_amount: None,
        t5_exposure_volume_count: 0,
    };
    let mut gaps = vec![
        Nx1WorldDrawGap::Visibility,
        Nx1WorldDrawGap::Lighting,
        Nx1WorldDrawGap::SunShadow,
    ];
    if g.vertex_layer_bytes != 0 {
        gaps.push(Nx1WorldDrawGap::VertexLayer);
    }
    if unrouted != 0 || undecided != 0 {
        gaps.push(Nx1WorldDrawGap::MaterialTechniques);
    }
    if g.static_model_count != 0 {
        gaps.push(Nx1WorldDrawGap::StaticModels);
    }
    Ok(Nx1WorldDrawProduct { draw, gaps })
}

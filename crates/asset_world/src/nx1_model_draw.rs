use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use dpvs_iw4::Bounds;
use fastfile_nx1::{GfxWorldGeometry, Ptr, XModelGeometry, ZonePtr, ZoneStream};

use crate::{
    ModelMesh, ModelSurfaceDraw, RetailXSurfaceCollisionPayload, StaticModelDraw,
    StaticModelPlacement,
};

pub struct Nx1StaticModelProduct {
    pub draw: StaticModelDraw,
    pub bounds: Vec<Bounds>,
    pub failures: Vec<String>,
}

impl Nx1StaticModelProduct {
    pub fn append_script_models(
        &mut self,
        s: &ZoneStream<'_>,
        placements: &[crate::ScriptModelPlacement],
        mut resolve_model: impl FnMut(&str) -> Option<XModelGeometry>,
        mut hide_material: impl FnMut(Ptr) -> bool,
        mut resolve_material: impl FnMut(Ptr) -> Option<usize>,
        budget: usize,
    ) -> Result<Vec<(usize, [f32; 3])>, String> {
        let mut cost = 0;
        for mesh in &self.draw.meshes {
            charge(&mut cost, mesh.vertices, 128, budget)?;
            charge(&mut cost, mesh.triangles, 24, budget)?;
        }
        let mut decoded: HashMap<String, usize> = self
            .draw
            .meshes
            .iter()
            .enumerate()
            .map(|(i, mesh)| (mesh.name.clone(), i))
            .collect();
        let mut origins = Vec::new();
        for placement in placements {
            if placement
                .origin
                .iter()
                .chain(&placement.angles)
                .any(|v| !v.is_finite())
            {
                return Err("NX1 scripted model pose invalid".into());
            }
            let mesh_index = if let Some(&index) = decoded.get(&placement.model) {
                index
            } else {
                let Some(geometry) = resolve_model(&placement.model) else {
                    continue;
                };
                match mesh(
                    s,
                    geometry,
                    &mut hide_material,
                    &mut resolve_material,
                    &mut cost,
                    budget,
                ) {
                    Ok(mesh) => {
                        let index = self.draw.meshes.len();
                        self.draw.meshes.push(mesh);
                        decoded.insert(placement.model.clone(), index);
                        index
                    }
                    Err(error) => {
                        if self.failures.len() < 8 {
                            self.failures.push(error);
                        }
                        continue;
                    }
                }
            };
            if self.draw.placements.len() >= u16::MAX as usize {
                return Err("NX1 scripted models exceed visibility capacity".into());
            }
            charge(&mut cost, 1, 256, budget)?;
            let axis = math_iw4::angles_to_axis(placement.angles);
            let basis = Mat3::from_cols_array_2d(&axis);
            let origin = Vec3::from_array(placement.origin);
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            for surface in self.draw.meshes[mesh_index].surfaces() {
                for vertex in &surface.packed_vertices {
                    let position = Vec3::from_array(core::array::from_fn(|a| {
                        f32::from_le_bytes(vertex[a * 4..a * 4 + 4].try_into().unwrap())
                    }));
                    let position = origin + basis * position;
                    min = min.min(position);
                    max = max.max(position);
                }
            }
            if !min.is_finite() || !max.is_finite() {
                return Err("NX1 scripted model bounds invalid".into());
            }
            let index = self.draw.placements.len();
            self.bounds
                .push(Bounds::from_mins_maxs(min.to_array(), max.to_array()));
            self.draw.placements.push(Some(StaticModelPlacement {
                mesh: mesh_index,
                transform: Transform::from_translation(origin)
                    .with_rotation(Quat::from_mat3(&basis)),
                origin: placement.origin,
                axis,
                scale: 1.0,
                cull_dist: u16::MAX,
                reflection_probe_index: 0,
                primary_light_index: 0,
                flags: 0,
            }));
            origins.push((index, placement.lighting_origin.unwrap_or(placement.origin)));
        }
        Ok(origins)
    }
}

fn pointer(s: &ZoneStream<'_>, row: Ptr, offset: usize) -> Result<Ptr, String> {
    match s
        .ptr_at(row, offset)
        .map_err(|e| format!("NX1 model pointer: {e:?}"))?
    {
        ZonePtr::Offset(p) => Ok(s.resolve_alias(p)),
        _ => Err("NX1 model geometry pointer unavailable".into()),
    }
}

fn floats(s: &ZoneStream<'_>, row: Ptr, offset: usize) -> Result<[f32; 3], String> {
    let values = [0, 1, 2].map(|i| s.f32_at(row, offset + i * 4));
    let mut out = [0.0; 3];
    for (index, value) in values.into_iter().enumerate() {
        out[index] = value.map_err(|e| format!("NX1 model vector: {e:?}"))?;
    }
    if out.iter().any(|v| !v.is_finite()) {
        return Err("NX1 model vector is not finite".into());
    }
    Ok(out)
}

fn packed_direction(word: u32) -> Vec3 {
    Vec3::from_array(
        [0, 10, 20].map(|shift| ((((word >> shift) & 1023) << 22) as i32 >> 22) as f32 / 511.0),
    )
}

fn native_direction(vector: Vec3) -> [u8; 4] {
    let vector = vector.try_normalize().unwrap_or(Vec3::Z);
    let [x, y, z] = vector.to_array().map(|v| (v * 127.0).round() as i16 + 127);
    [x as u8, y as u8, z as u8, 63]
}

fn charge(cost: &mut usize, count: usize, stride: usize, budget: usize) -> Result<(), String> {
    *cost = cost
        .checked_add(
            count
                .checked_mul(stride)
                .ok_or("NX1 model budget overflow")?,
        )
        .filter(|&n| n <= budget)
        .ok_or("NX1 static model output budget exceeded")?;
    Ok(())
}

fn mesh(
    s: &ZoneStream<'_>,
    g: XModelGeometry,
    hide_material: &mut impl FnMut(Ptr) -> bool,
    resolve_material: &mut impl FnMut(Ptr) -> Option<usize>,
    cost: &mut usize,
    budget: usize,
) -> Result<ModelMesh, String> {
    let name = s
        .cstr(g.name.ok_or("NX1 model name missing")?)
        .map_err(|e| format!("NX1 model name: {e:?}"))?
        .to_owned();
    let lod = (0..4)
        .find(|&lod| g.lod_surface_counts[lod] != 0 && g.lod_surfaces[lod].is_some())
        .ok_or_else(|| format!("{name}: no resident LOD"))?;
    let surfaces = g.lod_surfaces[lod].unwrap();
    let count = usize::from(g.lod_surface_counts[lod]);
    s.slice_at(surfaces, 0, count * 132)
        .map_err(|e| format!("{name}: surface table {e:?}"))?;
    charge(cost, count, 1024, budget)?;
    let mut draws = Vec::with_capacity(count);
    let mut total_vertices = 0;
    let mut total_triangles = 0;
    let mut hidden = 0;
    for index in 0..count {
        let row = surfaces.at(index * 132);
        let handle = usize::from(g.lod_surface_indices[lod]) + index;
        let slot = g
            .material_handles
            .filter(|_| handle < g.material_handle_count)
            .map(|p| p.at(handle * 4));
        if slot.is_some_and(&mut *hide_material) {
            hidden += 1;
            continue;
        }
        // Both layouts name byte 1 XSurface.deformed. It controls the native
        // rigid/skinned emission arm, independently of unsupported SMC fields.
        let deformed = s
            .u8_at(row, 1)
            .map_err(|e| format!("{name}: deformed flag {e:?}"))?;
        if deformed > 1 {
            return Err(format!("{name}: invalid deformed flag"));
        }
        let vertex_count = s
            .u16_at(row, 2)
            .map_err(|e| format!("{name}: vertices {e:?}"))? as usize;
        let triangle_count = s
            .u16_at(row, 4)
            .map_err(|e| format!("{name}: triangles {e:?}"))? as usize;
        if vertex_count == 0 || triangle_count == 0 {
            continue;
        }
        charge(cost, vertex_count, 128, budget)?;
        charge(cost, triangle_count, 24, budget)?;
        let vertices = pointer(s, row, 32)?;
        let triangles = pointer(s, row, 8)?;
        s.slice_at(vertices, 0, vertex_count * 32)
            .map_err(|e| format!("{name}: vertex span {e:?}"))?;
        s.slice_at(triangles, 0, triangle_count * 6)
            .map_err(|e| format!("{name}: index span {e:?}"))?;
        let mut positions = Vec::with_capacity(vertex_count);
        let mut normals = Vec::with_capacity(vertex_count);
        let mut uvs = Vec::with_capacity(vertex_count);
        let mut packed = Vec::with_capacity(vertex_count);
        for v in 0..vertex_count {
            let row = vertices.at(v * 32);
            let position = floats(s, row, 0)?;
            let sign = s
                .f32_at(row, 12)
                .map_err(|e| format!("{name}: binormal sign {e:?}"))?;
            let uv = s.u32_at(row, 20).map_err(|e| format!("{name}: UV {e:?}"))?;
            let coords = asset_model::unpack_packed_tex_coords(uv);
            if !sign.is_finite() || coords.iter().any(|v| !v.is_finite()) {
                return Err(format!("{name}: nonfinite vertex attributes"));
            }
            let normal = packed_direction(
                s.u32_at(row, 24)
                    .map_err(|e| format!("{name}: normal {e:?}"))?,
            )
            .try_normalize()
            .unwrap_or(Vec3::Z);
            let tangent = packed_direction(
                s.u32_at(row, 28)
                    .map_err(|e| format!("{name}: tangent {e:?}"))?,
            );
            let mut native = [0; asset_iw4::size::GFX_PACKED_VERTEX];
            for axis in 0..3 {
                native[axis * 4..axis * 4 + 4].copy_from_slice(&position[axis].to_le_bytes());
            }
            native[12..16].copy_from_slice(&sign.to_le_bytes());
            // Source colour/binormal union is not IW4 modulation. Match the
            // colour-only map approximation and never reinterpret packed axes.
            native[16..20].fill(255);
            native[20..24].copy_from_slice(&uv.to_le_bytes());
            native[24..28].copy_from_slice(&native_direction(normal));
            native[28..32].copy_from_slice(&native_direction(tangent));
            packed.push(native);
            positions.push(position);
            normals.push(normal.to_array());
            uvs.push(coords);
        }
        let mut indices = Vec::with_capacity(triangle_count * 3);
        for i in 0..triangle_count * 3 {
            let index = s
                .u16_at(triangles, i * 2)
                .map_err(|e| format!("{name}: index {e:?}"))?;
            if usize::from(index) >= vertex_count {
                return Err(format!("{name}: index exceeds vertex table"));
            }
            indices.push(u32::from(index));
        }
        let material = slot.and_then(&mut *resolve_material);
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; vertex_count]);
        mesh.insert_indices(Indices::U32(indices));
        draws.push(ModelSurfaceDraw {
            mesh,
            material,
            packed_vertices: packed,
            xsurface_plus_1: Some(deformed),
            xsurface_base_index: 0,
            xsurface_vert_offset: 0,
            collision: RetailXSurfaceCollisionPayload::Unavailable {
                source_layout: "NX1 rigid collision tree not converted",
            },
        });
        total_vertices += vertex_count;
        total_triangles += triangle_count;
    }
    if draws.is_empty() {
        return Err(if hidden == count {
            format!("{name}: only hidden-material surfaces")
        } else {
            format!("{name}: no resident geometry")
        });
    }
    let mut lod_surfaces: [Vec<ModelSurfaceDraw>; 4] = Default::default();
    // Use one validated resident LOD until the complete source LOD/SMC policy
    // is converted; no PC cache indices are invented from Xbox fields.
    lod_surfaces[0] = draws;
    Ok(ModelMesh {
        name,
        lod_surfaces,
        vertices: total_vertices,
        triangles: total_triangles,
        lod_smc: None,
        lod: None,
    })
}

pub fn build_nx1_static_models(
    s: &ZoneStream<'_>,
    world: GfxWorldGeometry,
    mut resolve_model: impl FnMut(Ptr) -> Option<(usize, XModelGeometry)>,
    mut hide_material: impl FnMut(Ptr) -> bool,
    mut resolve_material: impl FnMut(Ptr) -> Option<usize>,
    budget: usize,
) -> Result<Nx1StaticModelProduct, String> {
    if world.static_model_count > u16::MAX as usize {
        return Err("NX1 static model count exceeds visibility capacity".into());
    }
    let mut cost = 0;
    charge(&mut cost, world.static_model_count, 256, budget)?;
    let mut draw = StaticModelDraw::unresolved(world.static_model_count);
    let mut bounds = Vec::with_capacity(world.static_model_count);
    let mut failures = Vec::new();
    if world.static_model_count == 0 {
        return Ok(Nx1StaticModelProduct {
            draw,
            bounds,
            failures,
        });
    }
    let draws = world
        .static_model_draw_instances
        .ok_or("NX1 model draw instances missing")?;
    let instances = world
        .static_model_instances
        .ok_or("NX1 model bounds missing")?;
    s.slice_at(draws, 0, world.static_model_count * 48)
        .map_err(|e| format!("NX1 model placements: {e:?}"))?;
    s.slice_at(instances, 0, world.static_model_count * 36)
        .map_err(|e| format!("NX1 model bounds: {e:?}"))?;
    // Header allocations may be reused by the stream's temporary block.
    // Identity belongs to the capture catalog, not the scratch header pointer.
    let mut decoded = HashMap::<usize, Option<usize>>::new();
    for index in 0..world.static_model_count {
        let inst = instances.at(index * 36);
        let mid = floats(s, inst, 0)?;
        let half = floats(s, inst, 12)?;
        if half.iter().any(|&v| v < 0.0)
            || (0..3).any(|i| !(mid[i] - half[i]).is_finite() || !(mid[i] + half[i]).is_finite())
        {
            return Err("NX1 model bounds invalid".into());
        }
        bounds.push(Bounds::from_mid_half(mid, half));
        let row = draws.at(index * 48);
        let Some((model_id, g)) = resolve_model(row.at(28)) else {
            if failures.len() < 8 {
                failures.push(format!("placement {index}: unresolved model"));
            }
            continue;
        };
        let mesh = *decoded.entry(model_id).or_insert_with(|| {
            match mesh(
                s,
                g,
                &mut hide_material,
                &mut resolve_material,
                &mut cost,
                budget,
            ) {
                Ok(mesh) => {
                    let index = draw.meshes.len();
                    draw.meshes.push(mesh);
                    Some(index)
                }
                Err(error) => {
                    if failures.len() < 8 {
                        failures.push(error);
                    }
                    None
                }
            }
        });
        let Some(mesh) = mesh else {
            continue;
        };
        let origin = floats(s, row, 0)?;
        let axes: Vec<_> = (0..3)
            .map(|axis| s.u32_at(row, 12 + axis * 4).map(packed_direction))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("NX1 model axis: {e:?}"))?;
        if axes.iter().any(|v| (v.length_squared() - 1.0).abs() > 0.02)
            || axes[0].dot(axes[1]).abs() > 0.02
            || axes[0].cross(axes[1]).dot(axes[2]) < 0.98
        {
            return Err(format!("NX1 placement {index}: invalid packed basis"));
        }
        let x = axes[0].normalize();
        let y = (axes[1] - x * axes[1].dot(x)).normalize();
        let z = x.cross(y);
        let basis = Mat3::from_cols(x, y, z);
        let scale = s
            .f32_at(row, 24)
            .map_err(|e| format!("NX1 model scale: {e:?}"))?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(format!("NX1 placement {index}: invalid scale"));
        }
        draw.placements[index] = Some(StaticModelPlacement {
            mesh,
            transform: Transform::from_translation(Vec3::from_array(origin))
                .with_rotation(Quat::from_mat3(&basis))
                .with_scale(Vec3::splat(scale)),
            origin,
            axis: [x.to_array(), y.to_array(), z.to_array()],
            scale,
            cull_dist: s
                .u16_at(row, 32)
                .map_err(|e| format!("NX1 cull distance: {e:?}"))?,
            // Donor lighting/probes, not source indices into unrelated tables.
            reflection_probe_index: 0,
            primary_light_index: 0,
            flags: 0,
        });
    }
    draw.gaps = world.static_model_count - draw.resolved_count();
    Ok(Nx1StaticModelProduct {
        draw,
        bounds,
        failures,
    })
}

/// One surface of a rigid model: its triangles' corners (`indices` into
/// them), packed model vertices, and a map-local material.
pub struct RigidSurface {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub packed: Vec<[u8; 32]>,
    pub material: Option<usize>,
}

/// A rigid one-bone model of `surfaces` (in its own space): a map prop made
/// at load, or a block drawn as a model.
pub fn rigid_skel_from_surfaces(name: &str, surfaces: &[RigidSurface]) -> Option<asset_model::ModelSkel> {
    let mut skel = asset_model::ModelSkel {
        mount_tag: None,
        name: name.to_owned(),
        tag_view: None,
        tag_weapon: None,
        bones: vec![asset_model::BoneBind { quat: [0.0, 0.0, 0.0, 1.0], trans: [0.0; 3] }],
        bone_names: vec!["tag_origin".to_owned()],
        bone_collision: vec![None],
        pose: Some(xmodel_runtime::ModelPoseSrc {
            name: name.to_owned(),
            num_bones: 1,
            num_root_bones: 1,
            scale: 1.0,
            no_scale_part_bits: [0; 6],
            bone_names: vec!["tag_origin".to_owned()],
            parent_list: Vec::new(),
            quats: Vec::new(),
            trans: Vec::new(),
            base_mat: vec![(Quat::IDENTITY, Vec3::ZERO)],
            root_rest: None,
            face_from_anims: false,
        }),
        positions: Vec::new(),
        normals: Vec::new(),
        colors: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        surface_materials: Vec::new(),
        surface_vertex_ranges: Vec::new(),
        surface_index_ranges: Vec::new(),
        surface_part_bits: Vec::new(),
        surface_deformed: Vec::new(),
        surface_vert_list_count: Vec::new(),
        vert_skin: Vec::new(),
        rigid_verts: 0,
        blend_verts: 0,
        packed_vertices: Vec::new(),
        radius: None,
        bounds: None,
        contents: None,
        coll_lod: -1,
        coll_surfs: Vec::new(),
        lod: None,
        lod_smc: None,
        lod_part_bits: None,
        lod_surf_span: [(0, 0); 4],
    };
    for surface in surfaces {
        let n = surface.positions.len();
        if n == 0 || surface.indices.is_empty() || surface.packed.len() != n || surface.normals.len() != n || surface.uvs.len() != n {
            continue;
        }
        let first = skel.positions.len();
        let start = skel.indices.len();
        skel.positions.extend_from_slice(&surface.positions);
        skel.normals.extend_from_slice(&surface.normals);
        skel.uvs.extend_from_slice(&surface.uvs);
        skel.colors.extend(std::iter::repeat_n([1.0; 4], n));
        skel.packed_vertices.extend_from_slice(&surface.packed);
        skel.vert_skin.extend(std::iter::repeat_n(
            asset_model::VertSkin { bones: [0; 4], weights: [1.0, 0.0, 0.0, 0.0], weight_u16: [0; 4] },
            n,
        ));
        skel.rigid_verts += n;
        skel.indices.extend(surface.indices.iter().map(|&i| first as u32 + i));
        skel.surface_vertex_ranges.push((first, n));
        skel.surface_index_ranges.push((start, surface.indices.len()));
        // Bone 0 only.
        skel.surface_part_bits.push([0x8000_0000, 0, 0, 0, 0, 0]);
        skel.surface_deformed.push(Some(false));
        skel.surface_vert_list_count.push(Some(1));
        skel.surface_materials.push(surface.material.map(asset_model::WalkLocalMaterialIndex::from_walk));
    }
    if skel.positions.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in &skel.positions {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let mid = std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5);
    let half: [f32; 3] = std::array::from_fn(|a| (hi[a] - lo[a]) * 0.5);
    skel.radius = Some((half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt());
    skel.bounds = Some((mid, half));
    skel.lod_surf_span[0] = (0, skel.surface_materials.len() as u16);
    Some(skel)
}

/// A drawn NX1 static model as a rigid one-bone model, so it can be a
/// Sandbox prop (a live, movable model): its resident LOD's surfaces with
/// their map-local materials.
pub fn rigid_skel(mesh: &ModelMesh) -> Option<asset_model::ModelSkel> {
    use bevy::mesh::VertexAttributeValues as V;
    let surfaces: Vec<RigidSurface> = mesh
        .surfaces()
        .iter()
        .filter_map(|surface| {
            let Some(V::Float32x3(positions)) = surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
            let normals = match surface.mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
                Some(V::Float32x3(n)) if n.len() == positions.len() => n.clone(),
                _ => vec![[0.0, 0.0, 1.0]; positions.len()],
            };
            let uvs = match surface.mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
                Some(V::Float32x2(uv)) if uv.len() == positions.len() => uv.clone(),
                _ => vec![[0.0; 2]; positions.len()],
            };
            let indices: Vec<u32> = match surface.mesh.indices() {
                Some(bevy::mesh::Indices::U32(i)) => i.clone(),
                Some(bevy::mesh::Indices::U16(i)) => i.iter().map(|&v| u32::from(v)).collect(),
                None => return None,
            };
            Some(RigidSurface {
                positions: positions.clone(),
                normals,
                uvs,
                indices,
                packed: surface.packed_vertices.clone(),
                material: surface.material,
            })
        })
        .collect();
    rigid_skel_from_surfaces(&mesh.name, &surfaces)
}

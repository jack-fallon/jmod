//! COD4 (IW3) skinned models as the shared `ModelSkel`: first-person
//! viewmodels and world guns for the Sandbox weapon menu. Ported from the
//! MW2 capture; COD4's skinning (rigid vert lists, 1-4 influence blend
//! buckets, bone offsets in units of 64) and packed vertices match MW2's.
//! Offsets are OpenAssetTools' IW3 `XModel` (220 bytes) and `XSurface`
//! (56 bytes). Bone collision is left out: viewmodels and world guns don't
//! take hits.

use bevy::prelude::{Quat, Vec3};
use fastfile_iw3::{Ptr, ScriptStrings, ZonePtr, ZoneStream};

use crate::model_skel::{BoneBind, ModelSkel, VertSkin};
use crate::{
    ModelKind, dobj::ModelPoseSrc, model_kind, normalize_or_up, unpack_color,
    unpack_packed_tex_coords, unpack_unit_vec,
};
use asset_material::MaterialCatalog;

const BONE_STRIDE: u16 = 64;
const DOBJ_ANIM_MAT: usize = 32;
const XMODEL_QUAT: usize = 8;
const GFX_PACKED_VERTEX: usize = 32;
const XRIGID_VERT_LIST: usize = 12;
const LOD_INFO: usize = 28;

fn deref(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Option<Ptr> {
    match s.ptr_at(p, off).ok()? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    }
}

fn iw4_ptr(p: Ptr) -> fastfile_iw4::Ptr {
    fastfile_iw4::Ptr {
        block: p.block,
        offset: p.offset,
    }
}

/// The model's name, without a stub's leading comma.
pub fn iw3_xmodel_name(s: &ZoneStream<'_>, header: Ptr) -> Option<String> {
    let name = s.cstr(deref(s, header, 0)?).ok()?;
    Some(name.trim_start_matches(',').to_owned())
}

/// A first-person viewmodel (`viewmodel_*`), or `None` for any other model.
pub fn capture_fpv_skel_iw3(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    header: Ptr,
    materials: Option<&MaterialCatalog>,
) -> Option<ModelSkel> {
    let name = iw3_xmodel_name(s, header)?;
    (model_kind(&name) == Some(ModelKind::Fpv))
        .then(|| capture_model_skel_iw3(s, strings, header, name, materials))
        .flatten()
}

/// An effect model (`fx_*`: shell casings, debris), or `None` otherwise.
pub fn capture_fx_skel_iw3(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    header: Ptr,
    materials: Option<&MaterialCatalog>,
) -> Option<ModelSkel> {
    let name = iw3_xmodel_name(s, header)?;
    name.starts_with("fx_")
        .then(|| capture_model_skel_iw3(s, strings, header, name, materials))
        .flatten()
}

/// Any map model (script models: props, destructibles), by its own name.
pub fn capture_map_skel_iw3(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    header: Ptr,
    materials: Option<&MaterialCatalog>,
) -> Option<ModelSkel> {
    let name = iw3_xmodel_name(s, header)?;
    capture_model_skel_iw3(s, strings, header, name, materials)
}

/// A third-person weapon model (`weapon_*`), or `None` for any other model.
pub fn capture_world_weapon_skel_iw3(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    header: Ptr,
    materials: Option<&MaterialCatalog>,
) -> Option<ModelSkel> {
    let name = iw3_xmodel_name(s, header)?;
    (model_kind(&name) == Some(ModelKind::WorldWeapon))
        .then(|| capture_model_skel_iw3(s, strings, header, name, materials))
        .flatten()
}

fn capture_model_skel_iw3(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    header: Ptr,
    name: String,
    materials: Option<&MaterialCatalog>,
) -> Option<ModelSkel> {
    let num_bones = usize::from(s.u8_at(header, 4).ok()?);
    let num_root_bones = usize::from(s.u8_at(header, 5).ok()?);
    let num_surfs = usize::from(s.u8_at(header, 6).ok()?);
    let bone_names = deref(s, header, 8)?;
    let base_mat = deref(s, header, 28)?;
    let surfaces = deref(s, header, 32)?;
    let material_handles = deref(s, header, 36);

    let mut bones = Vec::with_capacity(num_bones);
    let mut bone_name_strs = Vec::with_capacity(num_bones);
    let mut tag_view = None;
    let mut tag_weapon = None;
    for i in 0..num_bones {
        let id = s.u16_at(bone_names, i * 2).ok()?;
        let bone_name = strings.get(s, id).unwrap_or("").to_owned();
        if bone_name == "tag_view" && tag_view.is_none() {
            tag_view = Some(i);
        }
        if bone_name == "tag_weapon" && tag_weapon.is_none() {
            tag_weapon = Some(i);
        }
        bone_name_strs.push(bone_name);
        let m = base_mat.at(i * DOBJ_ANIM_MAT);
        let f = |off| s.f32_at(m, off).ok();
        bones.push(BoneBind {
            quat: [f(0)?, f(4)?, f(8)?, f(12)?],
            trans: [f(16)?, f(20)?, f(24)?],
        });
    }

    let num_child = num_bones.saturating_sub(num_root_bones);
    let pose = capture_pose_src_iw3(
        s,
        header,
        &name,
        num_bones,
        num_root_bones,
        &bone_name_strs,
        &bones,
        num_child,
    );

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    let mut surface_materials = Vec::with_capacity(num_surfs);
    let mut surface_vertex_ranges = Vec::with_capacity(num_surfs);
    let mut surface_index_ranges = Vec::with_capacity(num_surfs);
    let mut surface_part_bits = Vec::with_capacity(num_surfs);
    let mut surface_deformed = Vec::with_capacity(num_surfs);
    let mut surface_vert_list_count = Vec::with_capacity(num_surfs);
    let mut vert_skin = Vec::new();
    let mut rigid_verts = 0usize;
    let mut blend_verts = 0usize;
    let mut packed_vertices = Vec::new();

    for surface_index in 0..num_surfs {
        let xs = s.shape().xsurface();
        let surface = surfaces.at(surface_index * xs.stride);
        let deformed = s.u8_at(surface, 1).ok()? != 0;
        let vertex_count = usize::from(s.u16_at(surface, 2).ok()?);
        let tri_count = usize::from(s.u16_at(surface, 4).ok()?);
        let vert_list_count = s.u32_at(surface, xs.vert_list_count).ok()? as usize;
        let mut part_bits = [0u32; 6];
        for (i, word) in part_bits.iter_mut().take(4).enumerate() {
            *word = s.u32_at(surface, xs.part_bits + i * 4).ok()?;
        }
        let vertices = deref(s, surface, 28)?;
        let triangles = deref(s, surface, 12)?;
        let surface_skins =
            decode_surface_skin_iw3(s, surface, vertex_count, vert_list_count, num_bones)?;

        let base = positions.len();
        let index_start = indices.len();
        for vertex_index in 0..vertex_count {
            let vertex = vertices.at(vertex_index * GFX_PACKED_VERTEX);
            let mut packed = [0u8; GFX_PACKED_VERTEX];
            packed.copy_from_slice(s.slice_at(vertex, 0, GFX_PACKED_VERTEX).ok()?);
            // WaW writes the binormal sign as ±1.99999; MW2's shaders want ±1.
            let sign = f32::from_le_bytes([packed[12], packed[13], packed[14], packed[15]]);
            let unit: f32 = if sign < 0.0 { -1.0 } else { 1.0 };
            packed[12..16].copy_from_slice(&unit.to_le_bytes());
            packed_vertices.push(packed);
            positions.push([
                s.f32_at(vertex, 0).ok()?,
                s.f32_at(vertex, 4).ok()?,
                s.f32_at(vertex, 8).ok()?,
            ]);
            colors.push(unpack_color(s.u32_at(vertex, 16).ok()?));
            uvs.push(unpack_packed_tex_coords(s.u32_at(vertex, 20).ok()?));
            normals.push(normalize_or_up(unpack_unit_vec(s.u32_at(vertex, 24).ok()?)));
            let skin = surface_skins[vertex_index];
            if skin.weights[1] == 0.0 && skin.weights[0] == 1.0 {
                rigid_verts += 1;
            } else {
                blend_verts += 1;
            }
            vert_skin.push(skin);
        }
        for index_offset in 0..tri_count * 3 {
            let index = s.u16_at(triangles, index_offset * 2).ok()?;
            if usize::from(index) >= vertex_count {
                return None;
            }
            indices.push(base as u32 + u32::from(index));
        }
        surface_vertex_ranges.push((base, vertex_count));
        surface_index_ranges.push((index_start, indices.len() - index_start));
        surface_part_bits.push(part_bits);
        surface_deformed.push(Some(deformed));
        surface_vert_list_count.push(Some(u32::try_from(vert_list_count).unwrap_or(u32::MAX)));
        surface_materials.push(material_handles.and_then(|handles| {
            materials?.material_index(iw4_ptr(handles.at(surface_index * 4)))
        }));
    }
    if surface_vertex_ranges.is_empty() {
        return None;
    }

    // LODs index into the one surface array.
    let num_lods = s.u16_at(header, 196).ok()?;
    let mut lod_surf_span = [(0u16, 0u16); 4];
    let mut lod_dist = [0f32; 4];
    for lod in 0..4 {
        let info = header.at(40 + lod * LOD_INFO);
        lod_dist[lod] = s.f32_at(info, 0).ok()?;
        lod_surf_span[lod] = (s.u16_at(info, 6).ok()?, s.u16_at(info, 4).ok()?);
    }
    let vec3 = |off: usize| -> Option<[f32; 3]> {
        Some([
            s.f32_at(header, off).ok()?,
            s.f32_at(header, off + 4).ok()?,
            s.f32_at(header, off + 8).ok()?,
        ])
    };
    let bounds = match (vec3(172), vec3(184)) {
        (Some(min), Some(max)) if min.iter().chain(&max).all(|v| v.is_finite()) => Some((
            std::array::from_fn(|i| (min[i] + max[i]) * 0.5),
            std::array::from_fn(|i| ((max[i] - min[i]) * 0.5).max(0.0)),
        )),
        _ => None,
    };

    Some(ModelSkel {
        mount_tag: None,
        name,
        bones,
        bone_collision: vec![None; num_bones],
        bone_names: bone_name_strs,
        tag_view,
        tag_weapon,
        pose,
        positions,
        normals,
        colors,
        uvs,
        indices,
        surface_materials,
        surface_vertex_ranges,
        surface_index_ranges,
        surface_part_bits,
        surface_deformed,
        surface_vert_list_count,
        vert_skin,
        rigid_verts,
        blend_verts,
        packed_vertices,
        radius: s.f32_at(header, 168).ok(),
        bounds,
        contents: s.u32_at(header, 160).ok(),
        coll_lod: s.i16_at(header, 198).ok()?,
        coll_surfs: Vec::new(),
        lod: Some(crate::ModelLodSelector::Iw4 {
            lod_start: 0,
            num_lods: u8::try_from(num_lods).unwrap_or(4),
            lod_dist,
        }),
        lod_smc: None,
        lod_part_bits: None,
        lod_surf_span,
    })
}

#[allow(clippy::too_many_arguments)]
fn capture_pose_src_iw3(
    s: &ZoneStream<'_>,
    header: Ptr,
    name: &str,
    num_bones: usize,
    num_root_bones: usize,
    bone_names: &[String],
    bones: &[BoneBind],
    num_child: usize,
) -> Option<ModelPoseSrc> {
    let (parent_list, quats, trans) = if num_child == 0 {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        let parents = deref(s, header, 12)?;
        let quat_arr = deref(s, header, 16)?;
        let trans_arr = deref(s, header, 20)?;
        let parent_list = (0..num_child)
            .map(|i| s.u8_at(parents, i).ok())
            .collect::<Option<Vec<_>>>()?;
        let quats = (0..num_child)
            .map(|i| {
                let o = i * XMODEL_QUAT;
                Some([
                    s.i16_at(quat_arr, o).ok()?,
                    s.i16_at(quat_arr, o + 2).ok()?,
                    s.i16_at(quat_arr, o + 4).ok()?,
                    s.i16_at(quat_arr, o + 6).ok()?,
                ])
            })
            .collect::<Option<Vec<_>>>()?;
        // The zone allocates four floats per bone, but the bones are packed
        // three apart (as OpenAssetTools' COD4 exporter reads them).
        let trans = (0..num_child)
            .map(|i| {
                let o = i * 12;
                Some([
                    s.f32_at(trans_arr, o).ok()?,
                    s.f32_at(trans_arr, o + 4).ok()?,
                    s.f32_at(trans_arr, o + 8).ok()?,
                ])
            })
            .collect::<Option<Vec<_>>>()?;
        (parent_list, quats, trans)
    };
    let base_mat = bones
        .iter()
        .map(|b| {
            (
                Quat::from_xyzw(b.quat[0], b.quat[1], b.quat[2], b.quat[3]),
                Vec3::from_array(b.trans),
            )
        })
        .collect();
    Some(ModelPoseSrc {
        root_rest: None,
        face_from_anims: true,
        name: name.to_owned(),
        num_bones,
        num_root_bones,
        scale: 1.0,
        no_scale_part_bits: [0; 6],
        bone_names: bone_names.to_vec(),
        parent_list,
        quats,
        trans,
        base_mat,
    })
}

fn decode_surface_skin_iw3(
    s: &ZoneStream<'_>,
    surface: Ptr,
    vertex_count: usize,
    vert_list_count: usize,
    num_bones: usize,
) -> Option<Vec<VertSkin>> {
    let mut skins = vec![VertSkin::default(); vertex_count];
    let bone_at = |raw: u16| -> Option<u16> {
        if raw % BONE_STRIDE != 0 {
            return None;
        }
        let bone = raw / BONE_STRIDE;
        (usize::from(bone) < num_bones).then_some(bone)
    };

    if vert_list_count > 0
        && let Some(list) = deref(s, surface, s.shape().xsurface().vert_list)
    {
        let mut vertex = 0usize;
        for i in 0..vert_list_count {
            let entry = list.at(i * XRIGID_VERT_LIST);
            let bone = bone_at(s.u16_at(entry, 0).ok()?)?;
            let run = usize::from(s.u16_at(entry, 2).ok()?);
            for _ in 0..run {
                if vertex >= vertex_count {
                    break;
                }
                skins[vertex] = VertSkin {
                    bones: [bone, 0, 0, 0],
                    weights: [1.0, 0.0, 0.0, 0.0],
                    ..Default::default()
                };
                vertex += 1;
            }
        }
        if vertex == vertex_count {
            return Some(skins);
        }
    }

    let vi = surface.at(16);
    let counts = [
        s.i16_at(vi, 0).ok()?.max(0) as usize,
        s.i16_at(vi, 2).ok()?.max(0) as usize,
        s.i16_at(vi, 4).ok()?.max(0) as usize,
        s.i16_at(vi, 6).ok()?.max(0) as usize,
    ];
    let Some(blend) = deref(s, vi, 8) else {
        if counts.iter().any(|&c| c != 0) {
            return None;
        }
        for skin in &mut skins {
            *skin = VertSkin {
                bones: [0, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
                ..Default::default()
            };
        }
        return Some(skins);
    };

    let mut cursor = 0usize;
    let mut vertex = 0usize;
    for (bucket, count) in counts.iter().enumerate() {
        let influences = bucket + 1;
        for _ in 0..*count {
            let start = cursor;
            cursor = cursor.checked_add(1 + (influences - 1) * 2)?;
            let mut skin = VertSkin::default();
            skin.bones[0] = bone_at(s.u16_at(blend, start * 2).ok()?)?;
            let mut remaining = dpvs_iw4::SKIN_BLEND_WEIGHT_ONE as f32;
            for extra in 1..influences {
                let off = start + 1 + (extra - 1) * 2;
                let b = s.u16_at(blend, off * 2).ok()?;
                let raw = s.u16_at(blend, off * 2 + 2).ok()?;
                let w = dpvs_iw4::skin_blend_weight(raw);
                skin.bones[extra] = bone_at(b)?;
                skin.weights[extra] = w;
                skin.weight_u16[extra] = raw;
                remaining -= w;
            }
            skin.weights[0] = remaining;
            if vertex >= vertex_count {
                return None;
            }
            skins[vertex] = skin;
            vertex += 1;
        }
    }
    (vertex == vertex_count).then_some(skins)
}

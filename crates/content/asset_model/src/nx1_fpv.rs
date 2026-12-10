use bevy::math::{Mat3, Quat, Vec3};
use fastfile_nx1::{Ptr, ScriptStrings, StreamError, XModelGeometry, ZonePtr, ZoneStream};

use crate::{BoneBind, ModelKind, ModelSkel, VertSkin, WalkLocalMaterialIndex, model_kind};

#[derive(Debug)]
pub enum Nx1FpvError {
    Stream(StreamError),
    Invalid(&'static str),
    Budget,
    MissingMaterial,
}

impl From<StreamError> for Nx1FpvError {
    fn from(error: StreamError) -> Self {
        Self::Stream(error)
    }
}

pub struct Nx1FpvCapture {
    pub model: ModelSkel,
    pub material_names: Vec<Option<String>>,
}

impl Nx1FpvCapture {
    pub fn bind_materials(
        self,
        resolve: impl FnMut(&str) -> Option<WalkLocalMaterialIndex>,
    ) -> Result<ModelSkel, Nx1FpvError> {
        self.bind_visible_materials(resolve, None)
    }

    pub fn bind_visible_materials(
        mut self,
        mut resolve: impl FnMut(&str) -> Option<WalkLocalMaterialIndex>,
        hidden: Option<&[u32; 6]>,
    ) -> Result<ModelSkel, Nx1FpvError> {
        self.model.surface_materials = self
            .material_names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                if hidden.is_some_and(|hidden| {
                    self.model
                        .surface_part_bits
                        .get(index)
                        .is_some_and(|parts| anim_iw4::dobj_surface_hidden(parts, hidden, 0))
                }) {
                    return Ok(None);
                }
                name.as_deref()
                    .map(|name| resolve(name).ok_or(Nx1FpvError::MissingMaterial))
                    .transpose()
            })
            .collect::<Result<_, _>>()?;
        Ok(self.model)
    }
}

fn pointer(s: &ZoneStream<'_>, p: Ptr, field: usize) -> Result<Ptr, Nx1FpvError> {
    match s.ptr_at(p, field)? {
        ZonePtr::Offset(p) => Ok(s.resolve_alias(p)),
        _ => Err(Nx1FpvError::Invalid("missing model array")),
    }
}

fn vector(s: &ZoneStream<'_>, p: Ptr, field: usize) -> Result<[f32; 3], Nx1FpvError> {
    let v = [
        s.f32_at(p, field)?,
        s.f32_at(p, field + 4)?,
        s.f32_at(p, field + 8)?,
    ];
    if v.iter().any(|v| !v.is_finite()) {
        return Err(Nx1FpvError::Invalid("nonfinite vector"));
    }
    Ok(v)
}

/// Script string `id`. Index 0 is usually the empty string, but some zones
/// (Lockdown v2's) put a real name there, `tag_origin`; the length check
/// below still refuses an empty one.
fn name(s: &ZoneStream<'_>, strings: ScriptStrings, id: usize) -> Result<String, Nx1FpvError> {
    if id >= strings.count {
        return Err(Nx1FpvError::Invalid("bone name index"));
    }
    let array = strings
        .array
        .ok_or(Nx1FpvError::Invalid("script strings"))?;
    let value = s.cstr(pointer(s, array, id * 4)?)?;
    if value.is_empty() || value.len() > 256 {
        return Err(Nx1FpvError::Invalid("bone name length"));
    }
    Ok(value.to_owned())
}

fn charge(cost: &mut usize, count: usize, stride: usize, budget: usize) -> Result<(), Nx1FpvError> {
    *cost = cost
        .checked_add(count.checked_mul(stride).ok_or(Nx1FpvError::Budget)?)
        .filter(|&cost| cost <= budget)
        .ok_or(Nx1FpvError::Budget)?;
    Ok(())
}

fn source_direction(word: u32) -> Vec3 {
    Vec3::from_array(
        [0, 10, 20].map(|shift| ((((word >> shift) & 1023) << 22) as i32 >> 22) as f32 / 511.0),
    )
    .try_normalize()
    .unwrap_or(Vec3::Z)
}

fn native_direction(v: Vec3) -> [u8; 4] {
    let [x, y, z] = v.to_array().map(|v| (v * 127.0).round() as i16 + 127);
    [x as u8, y as u8, z as u8, 63]
}

fn skins(
    s: &ZoneStream<'_>,
    surface: Ptr,
    vertices: usize,
    bones: usize,
) -> Result<Vec<VertSkin>, Nx1FpvError> {
    let bone = |raw: u16| {
        if raw % 64 != 0 || usize::from(raw / 64) >= bones {
            Err(Nx1FpvError::Invalid("skin bone index"))
        } else {
            Ok(raw / 64)
        }
    };
    let mut out = Vec::with_capacity(vertices);
    match s.u8_at(surface, 1)? {
        0 => {
            let count = s.u32_at(surface, 68)? as usize;
            if count == 0 || count > vertices {
                return Err(Nx1FpvError::Invalid("rigid list count"));
            }
            let list = pointer(s, surface, 72)?;
            for i in 0..count {
                let row = list.at(i * 12);
                let index = bone(s.u16_at(row, 0)?)?;
                let count = usize::from(s.u16_at(row, 2)?);
                if count == 0 || out.len() + count > vertices {
                    return Err(Nx1FpvError::Invalid("rigid coverage"));
                }
                out.extend(std::iter::repeat_n(
                    VertSkin {
                        bones: [index, 0, 0, 0],
                        weights: [1.0, 0.0, 0.0, 0.0],
                        weight_u16: [0; 4],
                    },
                    count,
                ));
            }
        }
        1 => {
            let mut counts = [0; 4];
            for (i, n) in counts.iter_mut().enumerate() {
                *n = usize::from(s.u16_at(surface, 12 + i * 2)?);
            }
            if counts.iter().sum::<usize>() != vertices {
                return Err(Nx1FpvError::Invalid("blend coverage"));
            }
            let data = pointer(s, surface, 20)?;
            let words = counts
                .iter()
                .enumerate()
                .map(|(i, n)| n * (1 + 2 * i))
                .sum::<usize>();
            s.slice_at(data, 0, words * 2)?;
            let mut word = 0;
            for (bucket, count) in counts.into_iter().enumerate() {
                for _ in 0..count {
                    let mut skin = VertSkin::default();
                    skin.bones[0] = bone(s.u16_at(data, word * 2)?)?;
                    word += 1;
                    let mut remainder = 1.0;
                    for i in 1..=bucket {
                        skin.bones[i] = bone(s.u16_at(data, word * 2)?)?;
                        let raw = s.u16_at(data, word * 2 + 2)?;
                        skin.weight_u16[i] = raw;
                        skin.weights[i] = f32::from(raw) / 65536.0;
                        remainder -= skin.weights[i];
                        word += 2;
                    }
                    if remainder < 0.0 {
                        return Err(Nx1FpvError::Invalid("blend weight sum"));
                    }
                    skin.weights[0] = remainder;
                    out.push(skin);
                }
            }
        }
        _ => return Err(Nx1FpvError::Invalid("deformation mode")),
    }
    if out.len() != vertices {
        return Err(Nx1FpvError::Invalid("skin coverage"));
    }
    Ok(out)
}

// All arrays must be owned before the model callback returns and TEMP is reused.
pub fn capture_nx1_fpv(
    s: &ZoneStream<'_>,
    g: XModelGeometry,
    strings: ScriptStrings,
    material_name: impl FnMut(Ptr) -> Option<String>,
    budget: usize,
) -> Result<Nx1FpvCapture, Nx1FpvError> {
    let name = s.cstr(g.name.ok_or(Nx1FpvError::Invalid("model name"))?)?;
    if model_kind(name) != Some(ModelKind::Fpv) {
        return Err(Nx1FpvError::Invalid("not a viewmodel"));
    }
    capture_nx1_weapon_model(s, g, strings, material_name, budget)
}

pub fn capture_nx1_weapon_model(
    s: &ZoneStream<'_>,
    g: XModelGeometry,
    strings: ScriptStrings,
    material_name: impl FnMut(Ptr) -> Option<String>,
    budget: usize,
) -> Result<Nx1FpvCapture, Nx1FpvError> {
    let name = s.cstr(g.name.ok_or(Nx1FpvError::Invalid("model name"))?)?;
    if !matches!(
        model_kind(name),
        Some(ModelKind::Fpv | ModelKind::WorldWeapon)
    ) {
        return Err(Nx1FpvError::Invalid("not a weapon model"));
    }
    capture_nx1_skinned_model(s, g, strings, material_name, budget)
}

/// Any skinned NX1 model with its bind pose: soldier bodies and heads as well
/// as weapons.
pub fn capture_nx1_skinned_model(
    s: &ZoneStream<'_>,
    g: XModelGeometry,
    strings: ScriptStrings,
    mut material_name: impl FnMut(Ptr) -> Option<String>,
    budget: usize,
) -> Result<Nx1FpvCapture, Nx1FpvError> {
    let header = g.header.ok_or(Nx1FpvError::Invalid("model header"))?;
    let model_name = s.cstr(g.name.ok_or(Nx1FpvError::Invalid("model name"))?)?;
    if model_name.len() > 256 {
        return Err(Nx1FpvError::Invalid("model name length"));
    }
    let model_name = model_name.to_owned();
    let count = usize::from(s.u8_at(header, 4)?);
    let roots = usize::from(s.u8_at(header, 5)?);
    if count == 0 || count > 192 || roots == 0 || roots > count {
        return Err(Nx1FpvError::Invalid("bone counts"));
    }
    let mut cost = 0;
    charge(&mut cost, count, 1024, budget)?;
    let names = pointer(s, header, 36)?;
    let base = pointer(s, header, 56)?;
    let mut bones = Vec::with_capacity(count);
    let mut bone_names = Vec::with_capacity(count);
    for i in 0..count {
        bone_names.push(name(s, strings, usize::from(s.u16_at(names, i * 2)?))?);
        let row = base.at(i * 32);
        let q = [
            s.f32_at(row, 0)?,
            s.f32_at(row, 4)?,
            s.f32_at(row, 8)?,
            s.f32_at(row, 12)?,
        ];
        let k = s.f32_at(row, 28)?;
        if !k.is_finite() || q.iter().any(|v| !v.is_finite()) {
            return Err(Nx1FpvError::Invalid("bind rotation"));
        }
        let [x, y, z, w] = q;
        let axis = Mat3::from_cols(
            Vec3::new(
                1.0 - k * (y * y + z * z),
                k * (x * y + w * z),
                k * (x * z - w * y),
            ),
            Vec3::new(
                k * (x * y - w * z),
                1.0 - k * (x * x + z * z),
                k * (y * z + w * x),
            ),
            Vec3::new(
                k * (x * z + w * y),
                k * (y * z - w * x),
                1.0 - k * (x * x + y * y),
            ),
        );
        if !axis.is_finite()
            || (axis.determinant() - 1.0).abs() > 0.002
            || (axis.transpose() * axis - Mat3::IDENTITY)
                .to_cols_array()
                .iter()
                .any(|v| v.abs() > 0.002)
        {
            return Err(Nx1FpvError::Invalid("nonrigid bind rotation"));
        }
        bones.push(BoneBind {
            quat: Quat::from_mat3(&axis).normalize().to_array(),
            trans: vector(s, row, 16)?,
        });
    }
    let children = count - roots;
    let mut parents = Vec::with_capacity(children);
    let mut quats = Vec::with_capacity(children);
    let mut trans = Vec::with_capacity(children);
    if children != 0 {
        let p = pointer(s, header, 40)?;
        let q = pointer(s, header, 44)?;
        let t = pointer(s, header, 48)?;
        for i in 0..children {
            let step = s.u8_at(p, i)?;
            if step == 0 || usize::from(step) > i + roots {
                return Err(Nx1FpvError::Invalid("bone parent"));
            }
            parents.push(step);
            quats.push([
                s.i16_at(q, i * 8)?,
                s.i16_at(q, i * 8 + 2)?,
                s.i16_at(q, i * 8 + 4)?,
                s.i16_at(q, i * 8 + 6)?,
            ]);
            trans.push(vector(s, t, i * 12)?);
        }
    }
    // `XModel::radius` and `bounds` (midpoint, half size), from the NX1 MP
    // symbols. Culling links a body into the world's cells by them; without
    // them a body (or a corpse) is never drawn.
    let radius = s.f32_at(header, 0xf4)?;
    let radius = (radius.is_finite() && radius > 0.0).then_some(radius);
    let bounds_mid = vector(s, header, 0xf8).ok();
    let bounds_half = vector(s, header, 0x104)
        .ok()
        .filter(|half| half.iter().all(|v| *v >= 0.0));
    let scale = s.f32_at(header, 8)?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Nx1FpvError::Invalid("model scale"));
    }
    let mut no_scale = [0; 6];
    for (i, word) in no_scale.iter_mut().enumerate() {
        *word = s.u32_at(header, 12 + i * 4)?;
    }
    let pose = crate::dobj::ModelPoseSrc {
        name: model_name.clone(),
        num_bones: count,
        num_root_bones: roots,
        scale,
        no_scale_part_bits: no_scale,
        bone_names: bone_names.clone(),
        parent_list: parents,
        quats,
        trans,
        base_mat: bones
            .iter()
            .map(|b| (Quat::from_array(b.quat), Vec3::from_array(b.trans)))
            .collect(),
        root_rest: None,
        face_from_anims: true,
    };
    let mut model = ModelSkel {
        mount_tag: None,
        name: model_name,
        tag_view: bone_names.iter().position(|s| s == "tag_view"),
        tag_weapon: bone_names.iter().position(|s| s == "tag_weapon"),
        bones,
        bone_names,
        bone_collision: vec![None; count],
        pose: Some(pose),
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
        radius,
        bounds: bounds_mid.zip(bounds_half),
        contents: None,
        coll_lod: -1,
        coll_surfs: Vec::new(),
        lod: None,
        lod_smc: None,
        lod_part_bits: None,
        lod_surf_span: [(0, 0); 4],
    };
    let mut material_names = Vec::new();
    let surfaces = g.lod_surfaces[0].ok_or(Nx1FpvError::Invalid("resident first-person LOD"))?;
    let surface_count = usize::from(g.lod_surface_counts[0]);
    if surface_count == 0 || surface_count > 255 {
        return Err(Nx1FpvError::Invalid("surface count"));
    }
    charge(&mut cost, surface_count, 512, budget)?;
    for i in 0..surface_count {
        let row = surfaces.at(i * 132);
        let vertices = usize::from(s.u16_at(row, 2)?);
        let triangles = usize::from(s.u16_at(row, 4)?);
        if vertices == 0 || triangles == 0 {
            return Err(Nx1FpvError::Invalid("empty surface"));
        }
        charge(&mut cost, vertices, 192, budget)?;
        charge(&mut cost, triangles, 12, budget)?;
        let vertex_data = pointer(s, row, 32)?;
        let index_data = pointer(s, row, 8)?;
        let skin = skins(s, row, vertices, count)?;
        let first = model.positions.len();
        for (v, skin) in skin.into_iter().enumerate() {
            let p = vertex_data.at(v * 32);
            let xyz = vector(s, p, 0)?;
            let sign = s.f32_at(p, 12)?;
            let uv_word = s.u32_at(p, 20)?;
            let uv = crate::unpack_packed_tex_coords(uv_word);
            if !sign.is_finite() || uv.iter().any(|v| !v.is_finite()) {
                return Err(Nx1FpvError::Invalid("vertex attributes"));
            }
            let normal = source_direction(s.u32_at(p, 24)?);
            let tangent = source_direction(s.u32_at(p, 28)?);
            let mut packed = [0; asset_iw4::size::GFX_PACKED_VERTEX];
            for (a, value) in xyz.iter().enumerate() {
                packed[a * 4..a * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
            packed[12..16].copy_from_slice(&sign.to_le_bytes());
            packed[16..20].fill(255);
            packed[20..24].copy_from_slice(&uv_word.to_le_bytes());
            packed[24..28].copy_from_slice(&native_direction(normal));
            packed[28..32].copy_from_slice(&native_direction(tangent));
            model.positions.push(xyz);
            model.normals.push(normal.to_array());
            model.uvs.push(uv);
            model.colors.push([1.0; 4]);
            model.packed_vertices.push(packed);
            if skin.weights[0] == 1.0 {
                model.rigid_verts += 1;
            } else {
                model.blend_verts += 1;
            }
            model.vert_skin.push(skin);
        }
        let start = model.indices.len();
        for j in 0..triangles * 3 {
            let index = usize::from(s.u16_at(index_data, j * 2)?);
            if index >= vertices {
                return Err(Nx1FpvError::Invalid("triangle index"));
            }
            model.indices.push((first + index) as u32);
        }
        model.surface_vertex_ranges.push((first, vertices));
        model.surface_index_ranges.push((start, triangles * 3));
        let mut parts = [0; 6];
        for (i, word) in parts.iter_mut().enumerate() {
            *word = s.u32_at(row, 108 + i * 4)?;
        }
        model.surface_part_bits.push(parts);
        model.surface_deformed.push(Some(s.u8_at(row, 1)? == 1));
        model.surface_vert_list_count.push(Some(s.u32_at(row, 68)?));
        let handle = usize::from(g.lod_surface_indices[0]) + i;
        if handle >= g.material_handle_count {
            return Err(Nx1FpvError::Invalid("surface material index"));
        }
        let slot = g
            .material_handles
            .ok_or(Nx1FpvError::MissingMaterial)?
            .at(handle * 4);
        let material = match s.ptr_at(slot, 0)? {
            ZonePtr::Null => None,
            _ => {
                let name = material_name(slot).ok_or(Nx1FpvError::MissingMaterial)?;
                if name.is_empty() || name.len() > 256 {
                    return Err(Nx1FpvError::Invalid("material name length"));
                }
                Some(name)
            }
        };
        material_names.push(material);
        model.surface_materials.push(None);
    }
    model.lod_surf_span[0] = (0, surface_count as u16);
    Ok(Nx1FpvCapture {
        model,
        material_names,
    })
}

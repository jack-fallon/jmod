use crate::{Ptr, StreamResult, ZonePtr, ZoneStream};

pub const MATERIAL_SIZE: usize = 112;
pub const MATERIAL_TEXTURE_SIZE: usize = 16;
pub const MATERIAL_CONSTANT_SIZE: usize = 32;
pub const MATERIAL_STATE_BITS_SIZE: usize = 12;
pub const TECHNIQUE_SET_SIZE: usize = 220;
pub const TECHNIQUE_SLOT_COUNT: usize = 52;
pub const MATERIAL_PASS_SIZE: usize = 92;
pub const VERTEX_DECL_SIZE: usize = 72;
pub const SHADER_SIZE: usize = 16;
pub const SHADER_ARGUMENT_SIZE: usize = 8;
pub const VERTEX_VARIANT_COUNT: usize = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderStage {
    Vertex,
    Pixel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderGeometry {
    pub header: Ptr,
    pub name: Ptr,
    pub cached: Option<Ptr>,
    pub physical: Option<Ptr>,
    pub cached_bytes: u16,
    pub physical_bytes: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialPassValues {
    pub vertex_decl: ZonePtr,
    pub vertex_variants: [ZonePtr; VERTEX_VARIANT_COUNT],
    pub vertex_shader: ZonePtr,
    pub pixel_shader: ZonePtr,
    pub per_prim_count: u8,
    pub per_obj_count: u8,
    pub stable_count: u8,
    pub custom_sampler_flags: u8,
    pub precompiled_index: u8,
    pub arguments: ZonePtr,
}

impl MaterialPassValues {
    pub fn read(s: &ZoneStream<'_>, row: Ptr) -> StreamResult<Self> {
        s.slice_at(row, 0, MATERIAL_PASS_SIZE)?;
        let mut vertex_variants = [ZonePtr::Null; VERTEX_VARIANT_COUNT];
        for (index, output) in vertex_variants.iter_mut().enumerate() {
            *output = s.ptr_at(row, 4 + index * 4)?;
        }
        Ok(Self {
            vertex_decl: s.ptr_at(row, 0)?,
            vertex_variants,
            vertex_shader: s.ptr_at(row, 72)?,
            pixel_shader: s.ptr_at(row, 76)?,
            per_prim_count: s.u8_at(row, 80)?,
            per_obj_count: s.u8_at(row, 81)?,
            stable_count: s.u8_at(row, 82)?,
            custom_sampler_flags: s.u8_at(row, 83)?,
            precompiled_index: s.u8_at(row, 84)?,
            arguments: s.ptr_at(row, 88)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialValues {
    pub game_flags: u16,
    pub sort_key: u8,
    pub texture_atlas: [u8; 2],
    pub texture_atlas_frame_blend: u8,
    pub draw_surf: u64,
    pub surface_type_bits: u32,
    pub state_bits_entry: [u8; TECHNIQUE_SLOT_COUNT],
    pub texture_count: u8,
    pub constant_count: u8,
    pub state_bits_count: u8,
    pub state_flags: u8,
    pub camera_region: u8,
    pub layer_count: u8,
}

impl Default for MaterialValues {
    fn default() -> Self {
        Self {
            game_flags: 0,
            sort_key: 0,
            texture_atlas: [0; 2],
            texture_atlas_frame_blend: 0,
            draw_surf: 0,
            surface_type_bits: 0,
            state_bits_entry: [0; TECHNIQUE_SLOT_COUNT],
            texture_count: 0,
            constant_count: 0,
            state_bits_count: 0,
            state_flags: 0,
            camera_region: 0,
            layer_count: 0,
        }
    }
}

impl MaterialValues {
    pub fn read(s: &ZoneStream<'_>, header: Ptr) -> StreamResult<Self> {
        s.slice_at(header, 0, MATERIAL_SIZE)?;
        let mut state_bits_entry = [0; TECHNIQUE_SLOT_COUNT];
        state_bits_entry.copy_from_slice(s.slice_at(header, 32, TECHNIQUE_SLOT_COUNT)?);
        Ok(Self {
            game_flags: s.u16_at(header, 4)?,
            sort_key: s.u8_at(header, 6)?,
            texture_atlas: [s.u8_at(header, 7)?, s.u8_at(header, 8)?],
            texture_atlas_frame_blend: s.u8_at(header, 9)?,
            draw_surf: (u64::from(s.u32_at(header, 16)?) << 32) | u64::from(s.u32_at(header, 20)?),
            surface_type_bits: s.u32_at(header, 24)?,
            state_bits_entry,
            texture_count: s.u8_at(header, 84)?,
            constant_count: s.u8_at(header, 85)?,
            state_bits_count: s.u8_at(header, 86)?,
            state_flags: s.u8_at(header, 87)?,
            camera_region: s.u8_at(header, 88)?,
            layer_count: s.u8_at(header, 89)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialTextureValues {
    pub name_hash: u32,
    pub name_start: u8,
    pub name_end: u8,
    pub sampler_state: u8,
    pub semantic: u8,
    pub image_or_water: ZonePtr,
    pub override_word: u32,
}

impl MaterialTextureValues {
    pub fn read(s: &ZoneStream<'_>, row: Ptr) -> StreamResult<Self> {
        s.slice_at(row, 0, MATERIAL_TEXTURE_SIZE)?;
        Ok(Self {
            name_hash: s.u32_at(row, 0)?,
            name_start: s.u8_at(row, 4)?,
            name_end: s.u8_at(row, 5)?,
            sampler_state: s.u8_at(row, 6)?,
            semantic: s.u8_at(row, 7)?,
            image_or_water: s.ptr_at(row, 8)?,
            override_word: s.u32_at(row, 12)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialConstantValues {
    pub name_hash: u32,
    pub name: [u8; 12],
    pub literal: [f32; 4],
}

impl MaterialConstantValues {
    pub fn read(s: &ZoneStream<'_>, row: Ptr) -> StreamResult<Self> {
        let mut name = [0; 12];
        name.copy_from_slice(s.slice_at(row, 4, 12)?);
        Ok(Self {
            name_hash: s.u32_at(row, 0)?,
            name,
            literal: [
                s.f32_at(row, 16)?,
                s.f32_at(row, 20)?,
                s.f32_at(row, 24)?,
                s.f32_at(row, 28)?,
            ],
        })
    }
}

pub fn read_material_state_bits(s: &ZoneStream<'_>, row: Ptr) -> StreamResult<[u32; 3]> {
    Ok([s.u32_at(row, 0)?, s.u32_at(row, 4)?, s.u32_at(row, 8)?])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TechniqueSetValues {
    pub name: ZonePtr,
    pub world_vertex_format: u8,
    pub remapped: ZonePtr,
    pub techniques: [ZonePtr; TECHNIQUE_SLOT_COUNT],
}

impl TechniqueSetValues {
    pub fn read(s: &ZoneStream<'_>, header: Ptr) -> StreamResult<Self> {
        s.slice_at(header, 0, TECHNIQUE_SET_SIZE)?;
        let mut techniques = [ZonePtr::Null; TECHNIQUE_SLOT_COUNT];
        for (index, pointer) in techniques.iter_mut().enumerate() {
            *pointer = s.ptr_at(header, 12 + index * 4)?;
        }
        Ok(Self {
            name: s.ptr_at(header, 0)?,
            world_vertex_format: s.u8_at(header, 4)?,
            remapped: s.ptr_at(header, 8)?,
            techniques,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TechniqueValues {
    pub name: ZonePtr,
    pub flags: u16,
    pub pass_count: u16,
}

impl TechniqueValues {
    pub fn read(s: &ZoneStream<'_>, header: Ptr) -> StreamResult<Self> {
        Ok(Self {
            name: s.ptr_at(header, 0)?,
            flags: s.u16_at(header, 4)?,
            pass_count: s.u16_at(header, 6)?,
        })
    }
}

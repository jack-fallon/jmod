use alloc::vec::Vec;

use crate::ir::Sm3Register;

pub use d3d9_decl::{DeclType, Semantic};
pub use d3d9_state::{ALPHA_REF_SCALE, AlphaTest, CompareFunc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SamplerTextureDimension {
    D2,
    Cube,
    D3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexInput {
    pub register: Sm3Register,
    pub location: Option<u32>,
    pub decl_type: Option<DeclType>,
    pub semantic: Semantic,
}

pub fn missing_vertex_element(semantic: Semantic) -> [f32; 4] {
    match semantic.usage {
        d3d9_decl::D3DDECLUSAGE_COLOR | d3d9_decl::D3DDECLUSAGE_TEXCOORD => [0.0, 0.0, 0.0, 1.0],
        _ => [0.0, 0.0, 0.0, 0.0],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaryingLink {
    pub semantic: Semantic,
    pub vertex_register: Sm3Register,
    pub pixel_register: Option<Sm3Register>,
    pub location: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConstantSlot {
    pub register: u16,

    pub program_defined: bool,
    /// The IW4 fog row (`fogConsts`). In a vertex shader that fogs by eye
    /// distance, the lowering scales it per vertex by WaW's height-fog
    /// average when the row's `x` (1 / half-height) is positive.
    pub height_fog: bool,
}

/// A texture that holds what its program reads in other units, by the pixel
/// constant register that carries the factors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SamplerScale {
    /// The colour is multiplied by the constant's `x`.
    Colour(u16),
    /// The texture is BO2's HDR probe: light is rgb / alpha, times the
    /// constant's `y`. The programs of other games square what they read.
    HdrProbe(u16),
}

impl SamplerScale {
    pub fn register(self) -> u16 {
        match self {
            Self::Colour(register) | Self::HdrProbe(register) => register,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SamplerSlot {
    pub register: u16,
    pub dimension: SamplerTextureDimension,
    /// How the sampled colour is brought to what the program expects.
    pub scale: Option<SamplerScale>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassLoweringAbi {
    pub vertex_inputs: Vec<VertexInput>,
    pub position: VaryingLink,
    pub varyings: Vec<VaryingLink>,
    pub vertex_constants: Vec<ConstantSlot>,
    pub pixel_constants: Vec<ConstantSlot>,
    pub samplers: Vec<SamplerSlot>,

    pub alpha_tests: Vec<AlphaTest>,
}

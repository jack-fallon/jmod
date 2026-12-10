use crate::{ShaderProgram, ShaderProgramError, ShaderStageMetadata};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderDeclarations<'a> {
    Vertex {
        index_bytes: &'a [u8],
        input_bytes: &'a [u8],
        output_patch_bytes: &'a [u8],
        output_bytes: &'a [u8],
    },
    Pixel {
        input_bytes: &'a [u8],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderVertexInput {
    pub instruction: u16,
    pub usage: u8,
    pub index: u8,
    pub run: u8,
    pub use_texture_cache: bool,
}

/// One source interpolant declaration, before runtime register patching.
/// The packed semantic is intentionally opaque, not a host semantic number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInterpolator {
    pub semantic: u8,
    pub register: u8,
    pub component_mask: u8,
    pub patch_table_offset: Option<u16>,
    pub reserved_bits: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInterpolatorLink {
    pub semantic: u8,
    pub vertex_register: u8,
    pub pixel_register: u8,
    pub component_mask: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderLinkError {
    Stage,
    CustomOrder,
    DeclarationCount,
    InvalidDeclaration,
    DuplicateSemantic(u8),
    OverlappingRegister(u8),
    MissingSemantic(u8),
    MissingComponents(u8),
}

impl core::fmt::Display for ShaderLinkError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "NX1 source shader linkage refused: {self:?}")
    }
}

impl core::error::Error for ShaderLinkError {}

/// Bounded source links, not native GPU pass admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInterpolatorLinks {
    links: [ShaderInterpolatorLink; 31],
    len: usize,
}

impl ShaderInterpolatorLinks {
    pub fn as_slice(&self) -> &[ShaderInterpolatorLink] {
        &self.links[..self.len]
    }
}

impl ShaderDeclarations<'_> {
    pub fn interpolators(&self) -> impl ExactSizeIterator<Item = ShaderInterpolator> + '_ {
        let (bytes, vertex) = match self {
            Self::Vertex { output_bytes, .. } => (*output_bytes, true),
            Self::Pixel { input_bytes } => (*input_bytes, false),
        };
        bytes.chunks_exact(4).map(move |word| {
            let word = u32::from_be_bytes(word.try_into().unwrap());
            ShaderInterpolator {
                semantic: word as u8,
                register: ((word >> 8) & 15) as u8,
                component_mask: ((word >> 12) & 15) as u8,
                patch_table_offset: vertex.then_some(((word >> 16) & 4095) as u16),
                reserved_bits: word & if vertex { 0xf000_0000 } else { 0xffff_0000 },
            }
        })
    }

    pub fn vertex_inputs(&self) -> impl ExactSizeIterator<Item = ShaderVertexInput> + '_ {
        let bytes = match self {
            Self::Vertex { input_bytes, .. } => *input_bytes,
            Self::Pixel { .. } => &[],
        };
        bytes.chunks_exact(4).map(|word| {
            let word = u32::from_be_bytes(word.try_into().unwrap());
            ShaderVertexInput {
                instruction: (word & 4095) as u16,
                usage: ((word >> 12) & 15) as u8,
                index: ((word >> 16) & 15) as u8,
                run: ((word >> 20) & 3) as u8,
                use_texture_cache: word & (1 << 22) != 0,
            }
        })
    }
}

/// Match source semantics, including passes whose VS exports need renumbering.
/// No shader instructions are patched here. Consumers must preserve the mask
/// when initializing packed pixel registers; register numbers alone are not links.
pub fn link_shader_interpolators(
    vertex: &ShaderProgram<'_>,
    pixel: &ShaderProgram<'_>,
) -> Result<ShaderInterpolatorLinks, ShaderLinkError> {
    if !matches!(vertex.stage_metadata, ShaderStageMetadata::Vertex { .. })
        || !matches!(vertex.declarations, ShaderDeclarations::Vertex { .. })
        || !matches!(pixel.stage_metadata, ShaderStageMetadata::Pixel { .. })
        || !matches!(pixel.declarations, ShaderDeclarations::Pixel { .. })
    {
        return Err(ShaderLinkError::Stage);
    }
    if vertex.interpolator_header & (1 << 18) != 0 || pixel.interpolator_header & (1 << 17) != 0 {
        return Err(ShaderLinkError::CustomOrder);
    }
    for program in [vertex, pixel] {
        let bytes = match program.declarations {
            ShaderDeclarations::Vertex { output_bytes, .. } => output_bytes,
            ShaderDeclarations::Pixel { input_bytes } => input_bytes,
        };
        if bytes.len() % 4 != 0
            || bytes.len() / 4 != ((program.interpolator_header >> 5) & 31) as usize
        {
            return Err(ShaderLinkError::DeclarationCount);
        }
        for (index, declaration) in program.declarations.interpolators().enumerate() {
            if declaration.component_mask == 0 || declaration.reserved_bits != 0 {
                return Err(ShaderLinkError::InvalidDeclaration);
            }
            for previous in program.declarations.interpolators().take(index) {
                if previous.semantic == declaration.semantic {
                    return Err(ShaderLinkError::DuplicateSemantic(declaration.semantic));
                }
                if previous.register == declaration.register
                    && previous.component_mask & declaration.component_mask != 0
                {
                    return Err(ShaderLinkError::OverlappingRegister(declaration.register));
                }
            }
        }
    }
    let mut links = ShaderInterpolatorLinks {
        links: [ShaderInterpolatorLink {
            semantic: 0,
            vertex_register: 0,
            pixel_register: 0,
            component_mask: 0,
        }; 31],
        len: 0,
    };
    for input in pixel.declarations.interpolators() {
        let output = vertex
            .declarations
            .interpolators()
            .find(|output| output.semantic == input.semantic)
            .ok_or(ShaderLinkError::MissingSemantic(input.semantic))?;
        if input.component_mask & !output.component_mask != 0 {
            return Err(ShaderLinkError::MissingComponents(input.semantic));
        }
        links.links[links.len] = ShaderInterpolatorLink {
            semantic: input.semantic,
            vertex_register: output.register,
            pixel_register: input.register,
            component_mask: input.component_mask,
        };
        links.len += 1;
    }
    Ok(links)
}

pub(crate) fn read_declarations<'a>(
    header: &'a [u8],
    offset: usize,
    metadata: ShaderStageMetadata,
    interpolator_header: u32,
) -> Result<ShaderDeclarations<'a>, ShaderProgramError> {
    let mut cursor = offset
        .checked_add(match metadata {
            ShaderStageMetadata::Vertex { .. } => 36,
            ShaderStageMetadata::Pixel { .. } => 32,
        })
        .ok_or(ShaderProgramError::Span("shader declarations"))?;
    let mut take = |count: u32| {
        let size = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(4))
            .ok_or(ShaderProgramError::Span("shader declarations"))?;
        let end = cursor
            .checked_add(size)
            .ok_or(ShaderProgramError::Span("shader declarations"))?;
        let bytes = header
            .get(cursor..end)
            .ok_or(ShaderProgramError::Span("shader declarations"))?;
        cursor = end;
        Ok(bytes)
    };
    let interpolants = (interpolator_header >> 5) & 31;
    Ok(match metadata {
        ShaderStageMetadata::Vertex {
            index_declarations,
            input_declarations,
            output_patches,
        } => ShaderDeclarations::Vertex {
            index_bytes: take(index_declarations)?,
            input_bytes: take(input_declarations)?,
            output_bytes: take(interpolants)?,
            output_patch_bytes: take(output_patches)?,
        },
        ShaderStageMetadata::Pixel { .. } => ShaderDeclarations::Pixel {
            input_bytes: take(interpolants)?,
        },
    })
}

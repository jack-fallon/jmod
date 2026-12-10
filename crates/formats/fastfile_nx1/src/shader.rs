use crate::{
    ShaderDeclarations, ShaderDefinitions, ShaderStage, shader_declarations::read_declarations,
    shader_definitions::read_definitions,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderProgramError {
    Empty,
    Truncated(&'static str),
    Cookie(u32),
    Stage,
    Size(&'static str),
    Span(&'static str),
}

impl core::fmt::Display for ShaderProgramError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty => write!(f, "NX1 shader has no program parts"),
            Self::Truncated(table) => write!(f, "NX1 shader has a truncated {table}"),
            Self::Cookie(cookie) => write!(f, "NX1 shader cookie {cookie:#x} is unsupported"),
            Self::Stage => write!(f, "NX1 shader stage does not match its header"),
            Self::Size(part) => write!(f, "NX1 shader {part} size does not match its header"),
            Self::Span(table) => write!(f, "NX1 shader {table} span is invalid"),
        }
    }
}

impl core::error::Error for ShaderProgramError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderStageMetadata {
    Vertex {
        index_declarations: u32,
        input_declarations: u32,
        output_patches: u32,
    },
    Pixel {
        interpolator_control: u32,
        output_mask: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderProgram<'a> {
    pub bytes: &'a [u8],
    pub physical_offset: u32,
    pub program_control: u32,
    pub context_misc: u32,
    pub control_flow_constants_mask: u32,
    pub interpolator_header: u32,
    pub stage_metadata: ShaderStageMetadata,
    pub declarations: ShaderDeclarations<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderPrograms<'a> {
    pub cookie: u32,
    pub debugger_hint_offset: u32,
    pub constant_table_offset: u32,
    pub definitions: [Option<ShaderDefinitions<'a>>; 2],
    pub passes: [Option<ShaderProgram<'a>>; 2],
}

pub fn read_shader_programs<'a>(
    stage: ShaderStage,
    cached: &'a [u8],
    physical: &'a [u8],
) -> Result<ShaderPrograms<'a>, ShaderProgramError> {
    if cached.is_empty() && physical.is_empty() {
        return Err(ShaderProgramError::Empty);
    }
    let prefix = match stage {
        ShaderStage::Vertex => 872,
        ShaderStage::Pixel => 40,
    };
    let header = cached
        .get(prefix..)
        .ok_or(ShaderProgramError::Truncated("cached part"))?;
    let word = |offset: usize| -> Result<u32, ShaderProgramError> {
        let bytes = header
            .get(offset..offset + 4)
            .ok_or(ShaderProgramError::Truncated("header"))?;
        Ok(u32::from_be_bytes(bytes.try_into().unwrap()))
    };
    if header.len() < 36 {
        return Err(ShaderProgramError::Truncated("header"));
    }
    let cookie = word(0)?;
    if cookie >> 8 != 1_059_345 {
        return Err(ShaderProgramError::Cookie(cookie));
    }
    if (cookie & 1 != 0) != (stage == ShaderStage::Vertex) {
        return Err(ShaderProgramError::Stage);
    }
    if usize::try_from(word(4)?).ok() != Some(header.len()) {
        return Err(ShaderProgramError::Size("cached part"));
    }
    if usize::try_from(word(8)?).ok() != Some(physical.len()) {
        return Err(ShaderProgramError::Size("physical part"));
    }
    let mut passes = [None; 2];
    let mut definitions = [None; 2];
    for (index, pass) in passes.iter_mut().enumerate() {
        definitions[index] = read_definitions(header, physical, word(20 + index * 8)?)?;
        let offset = word(24 + index * 8)?;
        if offset == 0 {
            continue;
        }
        let offset =
            usize::try_from(offset).map_err(|_| ShaderProgramError::Span("pass metadata"))?;
        let size = match stage {
            ShaderStage::Vertex => 36,
            ShaderStage::Pixel => 32,
        };
        if offset < 36
            || offset & 3 != 0
            || offset
                .checked_add(size)
                .is_none_or(|end| end > header.len())
        {
            return Err(ShaderProgramError::Span("pass metadata"));
        }
        let physical_offset = word(offset)?;
        let bytes = usize::try_from(word(offset + 4)?)
            .map_err(|_| ShaderProgramError::Span("microcode"))?;
        let start =
            usize::try_from(physical_offset).map_err(|_| ShaderProgramError::Span("microcode"))?;
        let end = start
            .checked_add(bytes)
            .ok_or(ShaderProgramError::Span("microcode"))?;
        if bytes == 0 || bytes & 3 != 0 || start & 3 != 0 {
            return Err(ShaderProgramError::Span("microcode"));
        }
        let bytes = physical
            .get(start..end)
            .ok_or(ShaderProgramError::Span("microcode"))?;
        let stage_metadata = match stage {
            ShaderStage::Vertex => ShaderStageMetadata::Vertex {
                index_declarations: word(offset + 24)?,
                input_declarations: word(offset + 28)?,
                output_patches: word(offset + 32)?,
            },
            ShaderStage::Pixel => ShaderStageMetadata::Pixel {
                interpolator_control: word(offset + 24)?,
                output_mask: word(offset + 28)?,
            },
        };
        *pass = Some(ShaderProgram {
            bytes,
            physical_offset,
            program_control: word(offset + 8)?,
            context_misc: word(offset + 12)?,
            control_flow_constants_mask: word(offset + 16)?,
            interpolator_header: word(offset + 20)?,
            stage_metadata,
            declarations: read_declarations(header, offset, stage_metadata, word(offset + 20)?)?,
        });
    }
    Ok(ShaderPrograms {
        cookie,
        debugger_hint_offset: word(12)?,
        constant_table_offset: word(16)?,
        definitions,
        passes,
    })
}

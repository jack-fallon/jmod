use crate::ShaderProgramError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderDefinitions<'a> {
    pub alu_dirty_mask: u64,
    pub flow_dirty_mask: u64,
    pub simple_state_bytes: &'a [u8],
    pub masked_state_bytes: &'a [u8],
    float_records: &'a [u8],
    physical: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderConstantRange<'a> {
    pub index: u16,
    pub word_bytes: &'a [u8],
}

impl<'a> ShaderDefinitions<'a> {
    pub fn float_constants(&self) -> impl ExactSizeIterator<Item = ShaderConstantRange<'a>> + '_ {
        self.float_records.chunks_exact(8).map(|record| {
            let index = u16::from_be_bytes(record[..2].try_into().unwrap());
            let count = usize::from(u16::from_be_bytes(record[2..4].try_into().unwrap()));
            let offset = u32::from_be_bytes(record[4..8].try_into().unwrap()) as usize;
            ShaderConstantRange {
                index,
                word_bytes: &self.physical[offset..offset + count * 4],
            }
        })
    }
}

pub(crate) fn read_definitions<'a>(
    header: &'a [u8],
    physical: &'a [u8],
    offset: u32,
) -> Result<Option<ShaderDefinitions<'a>>, ShaderProgramError> {
    if offset == 0 {
        return Ok(None);
    }
    let offset =
        usize::try_from(offset).map_err(|_| ShaderProgramError::Span("definition table"))?;
    if offset < 36 || offset & 3 != 0 {
        return Err(ShaderProgramError::Span("definition table"));
    }
    let table = header
        .get(offset..)
        .filter(|table| table.len() >= 20)
        .ok_or(ShaderProgramError::Span("definition table"))?;
    let size = usize::try_from(u32::from_be_bytes(table[16..20].try_into().unwrap()))
        .map_err(|_| ShaderProgramError::Span("definition table"))?;
    if size & 3 != 0 {
        return Err(ShaderProgramError::Span("definition table"));
    }
    let body = table[20..]
        .get(..size)
        .ok_or(ShaderProgramError::Span("definition table"))?;
    let mut sections = [&[][..]; 3];
    let mut cursor = 0;
    for (section, bytes) in sections.iter_mut().enumerate() {
        let start = cursor;
        loop {
            let record = body
                .get(cursor..)
                .filter(|record| record.len() >= 4)
                .ok_or(ShaderProgramError::Truncated("definition records"))?;
            let index = u16::from_be_bytes(record[..2].try_into().unwrap());
            let count = usize::from(u16::from_be_bytes(record[2..4].try_into().unwrap()));
            cursor += 4;
            if count == 0 {
                if index != 0 {
                    return Err(ShaderProgramError::Span("definition terminator"));
                }
                *bytes = &body[start..cursor - 4];
                break;
            }
            if section == 0 {
                let word = record
                    .get(4..8)
                    .ok_or(ShaderProgramError::Truncated("constant definition"))?;
                let offset = usize::try_from(u32::from_be_bytes(word.try_into().unwrap()))
                    .map_err(|_| ShaderProgramError::Span("constant definition"))?;
                if offset & 3 != 0
                    || offset
                        .checked_add(count * 4)
                        .is_none_or(|end| end > physical.len())
                {
                    return Err(ShaderProgramError::Span("constant definition"));
                }
                cursor += 4;
            } else {
                if index & 3 != 0 || (section == 2 && count & 1 != 0) {
                    return Err(ShaderProgramError::Span("state definition"));
                }
                cursor = cursor
                    .checked_add(count * 4)
                    .filter(|&end| end <= body.len())
                    .ok_or(ShaderProgramError::Span("state definition"))?;
            }
        }
    }
    if cursor != body.len() {
        return Err(ShaderProgramError::Span("definition table tail"));
    }
    Ok(Some(ShaderDefinitions {
        alu_dirty_mask: u64::from_be_bytes(table[..8].try_into().unwrap()),
        flow_dirty_mask: u64::from_be_bytes(table[8..16].try_into().unwrap()),
        simple_state_bytes: sections[1],
        masked_state_bytes: sections[2],
        float_records: sections[0],
        physical,
    }))
}

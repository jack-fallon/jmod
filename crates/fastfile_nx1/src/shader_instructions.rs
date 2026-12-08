#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderInstructionError {
    Size,
    MissingEnd,
    ControlFlow(u8),
    InstructionSpan,
    MemoryExport,
    FetchOpcode(u8),
}

impl core::fmt::Display for ShaderInstructionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "NX1 shader instruction stream refused: {self:?}")
    }
}

impl core::error::Error for ShaderInstructionError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderInstructionKind {
    Alu,
    VertexFetch,
    TextureFetch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInstruction {
    pub address: u16,
    pub kind: ShaderInstructionKind,
    pub words: [u32; 3],
}

pub struct ShaderInstructions<'a> {
    bytes: &'a [u8],
    control_index: usize,
    control_pairs: usize,
    address: usize,
    remaining: u8,
    sequence: u16,
    end: bool,
    done: bool,
}

pub fn read_shader_instructions(
    bytes: &[u8],
) -> Result<ShaderInstructions<'_>, ShaderInstructionError> {
    if bytes.is_empty() || bytes.len() % 12 != 0 {
        return Err(ShaderInstructionError::Size);
    }
    Ok(ShaderInstructions {
        bytes,
        control_index: 0,
        control_pairs: bytes.len() / 12,
        address: 0,
        remaining: 0,
        sequence: 0,
        end: false,
        done: false,
    })
}

impl ShaderInstructions<'_> {
    fn words(&self, address: usize) -> Result<[u32; 3], ShaderInstructionError> {
        let start = address
            .checked_mul(12)
            .ok_or(ShaderInstructionError::InstructionSpan)?;
        let end = start
            .checked_add(12)
            .ok_or(ShaderInstructionError::InstructionSpan)?;
        let bytes = self
            .bytes
            .get(start..end)
            .ok_or(ShaderInstructionError::InstructionSpan)?;
        Ok(core::array::from_fn(|i| {
            u32::from_be_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        }))
    }

    fn next_instruction(&mut self) -> Result<Option<ShaderInstruction>, ShaderInstructionError> {
        loop {
            if self.remaining != 0 {
                let words = self.words(self.address)?;
                let address = u16::try_from(self.address)
                    .map_err(|_| ShaderInstructionError::InstructionSpan)?;
                self.address += 1;
                self.remaining -= 1;
                let fetch = self.sequence & 1 != 0;
                self.sequence >>= 2;
                let kind = if !fetch {
                    ShaderInstructionKind::Alu
                } else {
                    match words[0] & 31 {
                        0 => ShaderInstructionKind::VertexFetch,
                        1 => ShaderInstructionKind::TextureFetch,
                        opcode => return Err(ShaderInstructionError::FetchOpcode(opcode as u8)),
                    }
                };
                return Ok(Some(ShaderInstruction {
                    address,
                    kind,
                    words,
                }));
            }
            if self.end {
                return Ok(None);
            }
            let pair = self.control_index / 2;
            if pair >= self.control_pairs {
                return Err(ShaderInstructionError::MissingEnd);
            }
            let words = self.words(pair)?;
            let control = if self.control_index % 2 == 0 {
                u64::from(words[0]) | (u64::from(words[1] & 65535) << 32)
            } else {
                (u64::from(words[1]) >> 16) | (u64::from(words[2]) << 16)
            };
            self.control_index += 1;
            let opcode = ((control >> 44) & 15) as u8;
            match opcode {
                0 => {}
                1 | 2 => {
                    let address = (control & 4095) as usize;
                    let count = ((control >> 12) & 7) as u8;
                    if count > 6
                        || (count != 0
                            && (address <= pair
                                || address + usize::from(count) > self.bytes.len() / 12))
                    {
                        return Err(ShaderInstructionError::InstructionSpan);
                    }
                    if count != 0 {
                        self.control_pairs = self.control_pairs.min(address);
                    }
                    self.address = address;
                    self.remaining = count;
                    self.sequence = ((control >> 16) & 4095) as u16;
                    self.end = opcode == 2;
                }
                12 => {
                    if (control >> 41) & 3 == 3 {
                        return Err(ShaderInstructionError::MemoryExport);
                    }
                }
                other => return Err(ShaderInstructionError::ControlFlow(other)),
            }
        }
    }
}

impl Iterator for ShaderInstructions<'_> {
    type Item = Result<ShaderInstruction, ShaderInstructionError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.next_instruction() {
            Ok(Some(instruction)) => Some(Ok(instruction)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }
}

impl core::iter::FusedIterator for ShaderInstructions<'_> {}

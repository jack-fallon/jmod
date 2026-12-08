use crate::{
    MAX_XFILE_COUNT, PTR_SIZE, Ptr, XFILE_BLOCK_RUNTIME, XFILE_BLOCK_TEMP, XFILE_BLOCK_VIRTUAL,
    XFILE_HEADER_LEN, ZoneHeader, ZonePtr, parse_zone_header,
};

pub const BLOCK_STACK_CAP: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamError {
    ElementIndex {
        index: usize,
        count: usize,
    },
    MissingGeometry,
    InvalidPointer {
        table: &'static str,
        value: ZonePtr,
    },
    Truncated {
        at: usize,
        needed: usize,
        len: usize,
    },
    BlockOverflow {
        block: usize,
        end: usize,
        size: usize,
        request: usize,
    },
    BadBlock(usize),
    BadOffset {
        block: usize,
        offset: usize,
        size: usize,
    },
    UnknownAssetType(u32),
    StackOverflow,
    StackUnderflow,
    NoBlockPushed,
    UnterminatedString {
        block: usize,
    },
    NotUtf8,
    InsertMapTooSmall {
        needed: usize,
        got: usize,
    },
    PointerMismatch {
        expected: Ptr,
        actual: Ptr,
    },
    Stage(u32),
    MenuDepthLimit,
    MenuCount(i32),
    MenuEvent(u8),
}

pub type StreamResult<T> = core::result::Result<T, StreamError>;

fn align_up(value: usize, align: usize) -> usize {
    debug_assert!(align.is_power_of_two());
    value.saturating_add(align - 1) & !(align - 1)
}

pub struct ZoneStream<'a> {
    data: &'a [u8],
    cursor: usize,
    blocks: [&'a mut [u8]; MAX_XFILE_COUNT],
    offsets: [usize; MAX_XFILE_COUNT],
    stack: [u8; BLOCK_STACK_CAP],
    stack_depth: usize,
    temp_saved: [usize; BLOCK_STACK_CAP],
    temp_depth: usize,
    insert_map: &'a mut [u8],
    pending_insert: Option<Ptr>,
    header: ZoneHeader,
}

impl<'a> ZoneStream<'a> {
    pub fn insert_map_len(header: &ZoneHeader) -> usize {
        let slots = header.block_size[XFILE_BLOCK_VIRTUAL] as usize / PTR_SIZE;
        slots.div_ceil(8) + 1
    }

    pub fn new(
        image: &'a [u8],
        blocks: [&'a mut [u8]; MAX_XFILE_COUNT],
        insert_map: &'a mut [u8],
    ) -> StreamResult<Self> {
        let header = parse_zone_header(image).map_err(|_| StreamError::Truncated {
            at: 0,
            needed: XFILE_HEADER_LEN,
            len: image.len(),
        })?;
        for (index, block) in blocks.iter().enumerate() {
            let needed = header.block_size[index] as usize;
            if block.len() < needed {
                return Err(StreamError::BlockOverflow {
                    block: index,
                    end: needed,
                    size: block.len(),
                    request: needed,
                });
            }
        }
        let needed = Self::insert_map_len(&header);
        if insert_map.len() < needed {
            return Err(StreamError::InsertMapTooSmall {
                needed,
                got: insert_map.len(),
            });
        }
        insert_map.fill(0);
        Ok(Self {
            data: image,
            cursor: XFILE_HEADER_LEN,
            blocks,
            offsets: [0; MAX_XFILE_COUNT],
            stack: [0; BLOCK_STACK_CAP],
            stack_depth: 0,
            temp_saved: [0; BLOCK_STACK_CAP],
            temp_depth: 0,
            insert_map,
            pending_insert: None,
            header,
        })
    }

    pub fn header(&self) -> &ZoneHeader {
        &self.header
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.cursor)
    }

    pub fn finish(&self) -> StreamResult<()> {
        if self.remaining() == 0 {
            Ok(())
        } else {
            Err(StreamError::Truncated {
                at: self.cursor,
                needed: self.data.len(),
                len: self.data.len(),
            })
        }
    }

    pub fn push(&mut self, block: usize) -> StreamResult<()> {
        if block >= MAX_XFILE_COUNT {
            return Err(StreamError::BadBlock(block));
        }
        if self.stack_depth >= BLOCK_STACK_CAP {
            return Err(StreamError::StackOverflow);
        }
        if block == XFILE_BLOCK_TEMP {
            if self.temp_depth >= BLOCK_STACK_CAP {
                return Err(StreamError::StackOverflow);
            }
            self.temp_saved[self.temp_depth] = self.offsets[block];
            self.temp_depth += 1;
        }
        self.stack[self.stack_depth] = block as u8;
        self.stack_depth += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> StreamResult<()> {
        if self.stack_depth == 0 {
            return Err(StreamError::StackUnderflow);
        }
        self.stack_depth -= 1;
        let block = self.stack[self.stack_depth] as usize;
        if block == XFILE_BLOCK_TEMP {
            if self.temp_depth == 0 {
                return Err(StreamError::StackUnderflow);
            }
            self.temp_depth -= 1;
            self.offsets[block] = self.temp_saved[self.temp_depth];
        }
        Ok(())
    }

    fn top(&self) -> StreamResult<usize> {
        if self.stack_depth == 0 {
            Err(StreamError::NoBlockPushed)
        } else {
            Ok(self.stack[self.stack_depth - 1] as usize)
        }
    }

    pub fn read_raw(&mut self, size: usize) -> StreamResult<&[u8]> {
        let start = self.cursor;
        let end = start.saturating_add(size);
        if end > self.data.len() {
            return Err(StreamError::Truncated {
                at: start,
                needed: size,
                len: self.data.len(),
            });
        }
        self.cursor = end;
        Ok(&self.data[start..end])
    }

    pub fn alloc_load(&mut self, align: usize, size: usize) -> StreamResult<Ptr> {
        let block = self.top()?;
        let position = align_up(self.offsets[block], align);
        let end = position.saturating_add(size);
        if end > self.blocks[block].len() {
            return Err(StreamError::BlockOverflow {
                block,
                end,
                size: self.blocks[block].len(),
                request: size,
            });
        }
        if block == XFILE_BLOCK_RUNTIME {
            self.blocks[block][position..end].fill(0);
        } else {
            let source_end = self.cursor.saturating_add(size);
            if source_end > self.data.len() {
                return Err(StreamError::Truncated {
                    at: self.cursor,
                    needed: size,
                    len: self.data.len(),
                });
            }
            self.blocks[block][position..end].copy_from_slice(&self.data[self.cursor..source_end]);
            self.cursor = source_end;
        }
        self.offsets[block] = end;
        let body = Ptr {
            block: block as u8,
            offset: position as u32,
        };
        self.bind_pending_insert(body)?;
        Ok(body)
    }

    pub fn next_ptr(&self, align: usize) -> StreamResult<Ptr> {
        let block = self.top()?;
        Ok(Ptr {
            block: block as u8,
            offset: align_up(self.offsets[block], align) as u32,
        })
    }

    pub fn load_string(&mut self) -> StreamResult<Ptr> {
        let block = self.top()?;
        let start = self.offsets[block];
        let mut destination = start;
        loop {
            if destination >= self.blocks[block].len() {
                return Err(StreamError::BlockOverflow {
                    block,
                    end: destination,
                    size: self.blocks[block].len(),
                    request: 0,
                });
            }
            if self.cursor >= self.data.len() {
                return Err(StreamError::UnterminatedString { block });
            }
            let byte = self.data[self.cursor];
            self.cursor += 1;
            self.blocks[block][destination] = byte;
            destination += 1;
            if byte == 0 {
                break;
            }
        }
        self.offsets[block] = destination;
        let body = Ptr {
            block: block as u8,
            offset: start as u32,
        };
        self.bind_pending_insert(body)?;
        Ok(body)
    }

    pub fn insert_pointer_slot(&mut self) -> StreamResult<Ptr> {
        let block = XFILE_BLOCK_VIRTUAL;
        let position = align_up(self.offsets[block], PTR_SIZE);
        let end = position + PTR_SIZE;
        if end > self.blocks[block].len() {
            return Err(StreamError::BlockOverflow {
                block,
                end,
                size: self.blocks[block].len(),
                request: PTR_SIZE,
            });
        }
        self.offsets[block] = end;
        Ok(Ptr {
            block: block as u8,
            offset: position as u32,
        })
    }

    fn bind_pending_insert(&mut self, body: Ptr) -> StreamResult<()> {
        if let Some(slot) = self.pending_insert.take() {
            self.fixup_slot(slot, body)?;
            self.mark_insert_slot(slot);
        }
        Ok(())
    }

    fn insert_bit(slot: Ptr) -> (usize, u8) {
        let index = slot.offset as usize / PTR_SIZE;
        (index / 8, 1u8 << (index % 8))
    }

    fn mark_insert_slot(&mut self, slot: Ptr) {
        if slot.block as usize == XFILE_BLOCK_VIRTUAL {
            let (byte, bit) = Self::insert_bit(slot);
            if let Some(cell) = self.insert_map.get_mut(byte) {
                *cell |= bit;
            }
        }
    }

    fn is_insert_slot(&self, pointer: Ptr) -> bool {
        if pointer.block as usize != XFILE_BLOCK_VIRTUAL {
            return false;
        }
        let (byte, bit) = Self::insert_bit(pointer);
        self.insert_map
            .get(byte)
            .is_some_and(|cell| cell & bit != 0)
    }

    pub fn resolve_alias(&self, pointer: Ptr) -> Ptr {
        if self.is_insert_slot(pointer)
            && let Ok(ZonePtr::Offset(body)) = self.ptr_at(pointer, 0)
        {
            return body;
        }
        pointer
    }

    pub fn is_loaded_pointer(&self, pointer: Ptr) -> bool {
        self.is_zone_pointer(pointer)
            && (pointer.offset as usize) < self.offsets[pointer.block as usize]
    }

    pub fn is_zone_pointer(&self, pointer: Ptr) -> bool {
        let block = pointer.block as usize;
        block < MAX_XFILE_COUNT
            && (pointer.offset as usize) < self.header.block_size[block] as usize
    }

    pub fn verify_pointer(&self, expected: Ptr, actual: Ptr) -> StreamResult<()> {
        if expected == actual {
            Ok(())
        } else {
            Err(StreamError::PointerMismatch { expected, actual })
        }
    }

    pub fn begin_body_with_insert(&mut self, slot: Ptr) -> StreamResult<(bool, Option<Ptr>)> {
        match self.ptr_at(slot, 0)? {
            ZonePtr::Null | ZonePtr::Offset(_) => Ok((false, None)),
            ZonePtr::Following => Ok((true, None)),
            ZonePtr::Insert => {
                let reserved = self.insert_pointer_slot()?;
                self.pending_insert = Some(reserved);
                Ok((true, Some(reserved)))
            }
        }
    }

    pub fn begin_body(&mut self, slot: Ptr) -> StreamResult<bool> {
        Ok(self.begin_body_with_insert(slot)?.0)
    }

    fn bytes_at(&self, pointer: Ptr, offset: usize, len: usize) -> StreamResult<&[u8]> {
        let block = pointer.block as usize;
        if block >= MAX_XFILE_COUNT {
            return Err(StreamError::BadBlock(block));
        }
        let start = pointer.offset as usize + offset;
        let end = start.saturating_add(len);
        if end > self.blocks[block].len() {
            return Err(StreamError::BadOffset {
                block,
                offset: start,
                size: self.blocks[block].len(),
            });
        }
        Ok(&self.blocks[block][start..end])
    }

    pub fn u8_at(&self, pointer: Ptr, offset: usize) -> StreamResult<u8> {
        Ok(self.bytes_at(pointer, offset, 1)?[0])
    }

    pub fn u16_at(&self, pointer: Ptr, offset: usize) -> StreamResult<u16> {
        Ok(u16::from_be_bytes(
            self.bytes_at(pointer, offset, 2)?.try_into().unwrap(),
        ))
    }

    pub fn u32_at(&self, pointer: Ptr, offset: usize) -> StreamResult<u32> {
        Ok(u32::from_be_bytes(
            self.bytes_at(pointer, offset, 4)?.try_into().unwrap(),
        ))
    }

    pub fn i32_at(&self, pointer: Ptr, offset: usize) -> StreamResult<i32> {
        Ok(self.u32_at(pointer, offset)? as i32)
    }

    pub fn i16_at(&self, pointer: Ptr, offset: usize) -> StreamResult<i16> {
        Ok(self.u16_at(pointer, offset)? as i16)
    }

    pub fn f32_at(&self, pointer: Ptr, offset: usize) -> StreamResult<f32> {
        Ok(f32::from_bits(self.u32_at(pointer, offset)?))
    }

    pub fn ptr_at(&self, pointer: Ptr, offset: usize) -> StreamResult<ZonePtr> {
        Ok(ZonePtr::decode(self.u32_at(pointer, offset)?))
    }

    pub fn slice_at(&self, pointer: Ptr, offset: usize, len: usize) -> StreamResult<&[u8]> {
        self.bytes_at(pointer, offset, len)
    }

    pub fn write_u32_at(&mut self, pointer: Ptr, offset: usize, value: u32) -> StreamResult<()> {
        self.bytes_at(pointer, offset, 4)?;
        let start = pointer.offset as usize + offset;
        self.blocks[pointer.block as usize][start..start + 4].copy_from_slice(&value.to_be_bytes());
        Ok(())
    }

    pub fn cstr(&self, pointer: Ptr) -> StreamResult<&str> {
        core::str::from_utf8(self.cstr_bytes(pointer)?).map_err(|_| StreamError::NotUtf8)
    }

    pub fn cstr_bytes(&self, pointer: Ptr) -> StreamResult<&[u8]> {
        let block = pointer.block as usize;
        if block >= MAX_XFILE_COUNT {
            return Err(StreamError::BadBlock(block));
        }
        let start = pointer.offset as usize;
        if start >= self.blocks[block].len() {
            return Err(StreamError::BadOffset {
                block,
                offset: start,
                size: self.blocks[block].len(),
            });
        }
        let bytes = &self.blocks[block][start..];
        let len = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        Ok(&bytes[..len])
    }

    pub fn watermark(&self, block: u8) -> usize {
        self.offsets.get(block as usize).copied().unwrap_or(0)
    }

    pub fn fixup_slot(&mut self, slot: Ptr, body: Ptr) -> StreamResult<()> {
        self.write_u32_at(slot, 0, ZonePtr::encode_offset(body))
    }

    pub fn follow_array(
        &mut self,
        parent: Ptr,
        field: usize,
        align: usize,
        element_size: usize,
        count: usize,
    ) -> StreamResult<Option<Ptr>> {
        let body = match self.ptr_at(parent, field)? {
            ZonePtr::Null => return Ok(None),
            ZonePtr::Offset(pointer) => self.resolve_alias(pointer),
            ZonePtr::Following | ZonePtr::Insert => {
                self.begin_body(parent.at(field))?;
                self.alloc_load(align, element_size.saturating_mul(count))?
            }
        };
        self.fixup_slot(parent.at(field), body)?;
        Ok(Some(body))
    }

    pub fn plain_array(
        &mut self,
        parent: Ptr,
        field: usize,
        align: usize,
        element_size: usize,
        count: usize,
    ) -> StreamResult<Option<Ptr>> {
        self.follow_array(parent, field, align, element_size, count)
    }

    pub fn follow_string(&mut self, parent: Ptr, field: usize) -> StreamResult<Option<Ptr>> {
        let body = match self.ptr_at(parent, field)? {
            ZonePtr::Null => return Ok(None),
            ZonePtr::Offset(pointer) => self.resolve_alias(pointer),
            ZonePtr::Following | ZonePtr::Insert => {
                self.begin_body(parent.at(field))?;
                self.load_string()?
            }
        };
        self.fixup_slot(parent.at(field), body)?;
        Ok(Some(body))
    }
}

impl Ptr {
    pub const fn at(self, delta: usize) -> Self {
        Self {
            block: self.block,
            offset: self.offset.wrapping_add(delta as u32),
        }
    }
}

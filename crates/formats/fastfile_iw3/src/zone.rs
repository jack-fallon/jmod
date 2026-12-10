pub const MAX_XFILE_COUNT: usize = 9;

pub const XFILE_BLOCK_TEMP: usize = 0;
pub const XFILE_BLOCK_RUNTIME: usize = 1;
pub const XFILE_BLOCK_LARGE_RUNTIME: usize = 2;
pub const XFILE_BLOCK_PHYSICAL_RUNTIME: usize = 3;
pub const XFILE_BLOCK_VIRTUAL: usize = 4;
pub const XFILE_BLOCK_LARGE: usize = 5;
pub const XFILE_BLOCK_PHYSICAL: usize = 6;
pub const XFILE_BLOCK_VERTEX: usize = 7;
pub const XFILE_BLOCK_INDEX: usize = 8;

pub const PTR_SIZE: usize = 4;

/// Which game's zone this stream reads. COD4 (IW3) zones have nine blocks
/// and pointers carry the block in their top four bits; World at War (T4)
/// zones have seven and use three bits. Everything else is shared, so a
/// WaW stream is a COD4 stream whose two last blocks are empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ZoneShape {
    #[default]
    Iw3,
    T4,
}

impl ZoneShape {
    pub const fn block_count(self) -> usize {
        match self {
            Self::Iw3 => 9,
            Self::T4 => 7,
        }
    }

    const fn shift(self) -> u32 {
        match self {
            Self::Iw3 => 28,
            Self::T4 => 29,
        }
    }

    const fn mask(self) -> u32 {
        (1 << self.shift()) - 1
    }

    pub const fn header_len(self) -> usize {
        8 + 4 * self.block_count()
    }

    /// `XSurface`: WaW adds a vertex-buffer and an index-buffer handle.
    pub const fn xsurface(self) -> XSurfaceLayout {
        match self {
            Self::Iw3 => XSurfaceLayout {
                stride: 56,
                vert_list_count: 32,
                vert_list: 36,
                part_bits: 40,
            },
            Self::T4 => XSurfaceLayout {
                stride: 64,
                vert_list_count: 36,
                vert_list: 40,
                part_bits: 48,
            },
        }
    }
}

/// Where an `XSurface` keeps the fields after its vertices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XSurfaceLayout {
    pub stride: usize,
    pub vert_list_count: usize,
    pub vert_list: usize,
    pub part_bits: usize,
}

const ZONE_PTR_FOLLOWING: u32 = 0xFFFF_FFFF;
const ZONE_PTR_INSERT: u32 = 0xFFFF_FFFE;

pub const XFILE_HEADER_LEN: usize = 8 + 4 * MAX_XFILE_COUNT;

pub const BLOCK_STACK_CAP: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockType {
    Temp,
    Normal,

    Runtime,
}

const BLOCK_TYPES: [BlockType; MAX_XFILE_COUNT] = [
    BlockType::Temp,
    BlockType::Runtime,
    BlockType::Runtime,
    BlockType::Runtime,
    BlockType::Normal,
    BlockType::Normal,
    BlockType::Normal,
    BlockType::Normal,
    BlockType::Normal,
];

pub fn block_is_aliasable(block: u8) -> bool {
    matches!(BLOCK_TYPES.get(block as usize), Some(BlockType::Normal))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZoneError {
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
    NoAssetLoader(crate::asset_type::AssetType),
    UnterminatedString {
        block: usize,
    },
    NotUtf8,
    StackOverflow,
    StackUnderflow,
    LightDefTableFull,
    NoBlockPushed,
    InsertMapTooSmall {
        needed: usize,
        got: usize,
    },
}

impl core::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ZoneError::Truncated { at, needed, len } => {
                write!(
                    f,
                    "zone truncated: needed {needed} bytes at {at}, have {len}"
                )
            }
            ZoneError::BlockOverflow {
                block,
                end,
                size,
                request,
            } => {
                write!(
                    f,
                    "block {block} overflow: end {end} exceeds size {size} (request {request})"
                )
            }
            ZoneError::BadBlock(b) => write!(f, "invalid block index {b} in zone pointer"),
            ZoneError::UnknownAssetType(v) => write!(f, "unknown asset pool id {v:#x}"),
            ZoneError::NoAssetLoader(ty) => {
                write!(f, "no zone walk implemented for asset type `{}`", ty.name())
            }
            ZoneError::BadOffset {
                block,
                offset,
                size,
            } => write!(
                f,
                "offset {offset} out of bounds in block {block} (size {size})"
            ),
            ZoneError::UnterminatedString { block } => {
                write!(f, "unterminated string in block {block}")
            }
            ZoneError::NotUtf8 => write!(f, "string is not valid UTF-8"),
            ZoneError::StackOverflow => write!(f, "block stack overflow"),
            ZoneError::LightDefTableFull => write!(f, "light-def capture capacity exceeded (128)"),
            ZoneError::StackUnderflow => write!(f, "block stack underflow"),
            ZoneError::NoBlockPushed => write!(f, "no block pushed"),
            ZoneError::InsertMapTooSmall { needed, got } => {
                write!(
                    f,
                    "insert-slot map too small: needed {needed} bytes, got {got}"
                )
            }
        }
    }
}

pub type Result<T> = core::result::Result<T, ZoneError>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Ptr {
    pub block: u8,
    pub offset: u32,
}

impl Ptr {
    pub fn at(self, delta: usize) -> Ptr {
        Ptr {
            block: self.block,
            offset: self.offset.wrapping_add(delta as u32),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZonePtr {
    Null,
    Following,
    Insert,
    Offset(Ptr),
}

impl ZonePtr {
    /// A COD4 pointer; a stream decodes its own with `ZoneStream::decode_ptr`.
    pub fn decode(v: u32) -> ZonePtr {
        Self::decode_shaped(v, ZoneShape::Iw3)
    }

    pub fn decode_shaped(v: u32, shape: ZoneShape) -> ZonePtr {
        match v {
            0 => ZonePtr::Null,
            ZONE_PTR_FOLLOWING => ZonePtr::Following,
            ZONE_PTR_INSERT => ZonePtr::Insert,
            _ => {
                let e = v - 1;
                ZonePtr::Offset(Ptr {
                    block: (e >> shape.shift()) as u8,
                    offset: e & shape.mask(),
                })
            }
        }
    }

    pub fn encode_offset(p: Ptr) -> u32 {
        Self::encode_offset_shaped(p, ZoneShape::Iw3)
    }

    pub fn encode_offset_shaped(p: Ptr, shape: ZoneShape) -> u32 {
        (((p.block as u32) << shape.shift()) | (p.offset & shape.mask())).wrapping_add(1)
    }

    pub fn is_following(self) -> bool {
        matches!(self, ZonePtr::Following | ZonePtr::Insert)
    }

    pub fn is_null(self) -> bool {
        matches!(self, ZonePtr::Null)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneHeader {
    pub size: u32,
    pub external_size: u32,
    pub block_size: [u32; MAX_XFILE_COUNT],
    pub shape: ZoneShape,
}

pub fn parse_zone_header(image: &[u8]) -> Result<ZoneHeader> {
    parse_zone_header_shaped(image, ZoneShape::Iw3)
}

/// A zone header of either shape; a WaW header's missing blocks are empty.
pub fn parse_zone_header_shaped(image: &[u8], shape: ZoneShape) -> Result<ZoneHeader> {
    if image.len() < shape.header_len() {
        return Err(ZoneError::Truncated {
            at: 0,
            needed: shape.header_len(),
            len: image.len(),
        });
    }
    let rd = |o: usize| u32::from_le_bytes([image[o], image[o + 1], image[o + 2], image[o + 3]]);
    let mut block_size = [0u32; MAX_XFILE_COUNT];
    for (i, b) in block_size.iter_mut().take(shape.block_count()).enumerate() {
        *b = rd(8 + i * 4);
    }
    Ok(ZoneHeader {
        size: rd(0),
        external_size: rd(4),
        block_size,
        shape,
    })
}

fn align_up(v: usize, align: usize) -> usize {
    debug_assert!(align.is_power_of_two());
    let mask = (align as u32).wrapping_sub(1);
    (v as u32).wrapping_add(mask) as usize & !(mask as usize)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum AlignWasteSite {
    #[default]
    Unscoped = 0,
    Verts0 = 1,
    TriIndices = 2,
    CollNodes = 3,
    PhysGeoms = 4,
    BrushWrapper = 5,
    MatConstants = 6,
    OtherA16 = 7,
    BoneArrays = 8,
    VertInfo = 9,
    CollLeafs = 10,
    VertList = 11,
    XModelMisc = 12,
}

pub const ALIGN_WASTE_SITE_COUNT: usize = 13;

#[derive(Clone, Copy, Debug, Default)]
pub struct AlignWasteStats {
    pub allocs: u32,
    pub pad_bytes: u64,
    pub allocs_align_2: u32,
    pub pad_align_2: u64,
    pub allocs_align_4: u32,
    pub pad_align_4: u64,
    pub allocs_align_16: u32,
    pub pad_align_16: u64,
    pub allocs_align_other: u32,
    pub pad_align_other: u64,
    pub insert_slots: u32,
    pub insert_pad_bytes: u64,

    pub zero_size_a16_allocs: u32,
    pub zero_size_a16_pad: u64,
    pub site_allocs: [u32; ALIGN_WASTE_SITE_COUNT],
    pub site_pad: [u64; ALIGN_WASTE_SITE_COUNT],
    pub site_a16_allocs: [u32; ALIGN_WASTE_SITE_COUNT],
    pub site_a16_pad: [u64; ALIGN_WASTE_SITE_COUNT],

    pub verts0_phase: [u32; 16],

    pub xmodel_entry_phase: [u32; 16],
}

impl AlignWasteSite {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unscoped => "unscoped",
            Self::Verts0 => "verts0",
            Self::TriIndices => "triIndices",
            Self::CollNodes => "collNodes",
            Self::PhysGeoms => "physGeoms",
            Self::BrushWrapper => "brushWrapper",
            Self::MatConstants => "matConstants",
            Self::OtherA16 => "otherA16",
            Self::BoneArrays => "boneArrays",
            Self::VertInfo => "vertInfo",
            Self::CollLeafs => "collLeafs",
            Self::VertList => "vertList",
            Self::XModelMisc => "xmodelMisc",
        }
    }

    pub const fn index(self) -> usize {
        self as u8 as usize
    }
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
    unsettled_offsets: usize,
    first_unsettled: Option<(Ptr, usize, usize)>,
    align_waste: AlignWasteStats,
    align_waste_site: AlignWasteSite,

    diag_skip_coll_nodes_virtual: bool,
    header: ZoneHeader,
    shape: ZoneShape,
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
    ) -> Result<ZoneStream<'a>> {
        Self::new_shaped(image, blocks, insert_map, ZoneShape::Iw3)
    }

    pub fn new_shaped(
        image: &'a [u8],
        blocks: [&'a mut [u8]; MAX_XFILE_COUNT],
        insert_map: &'a mut [u8],
        shape: ZoneShape,
    ) -> Result<ZoneStream<'a>> {
        let header = parse_zone_header_shaped(image, shape)?;
        for (i, b) in blocks.iter().enumerate() {
            let want = header.block_size[i] as usize;
            if b.len() < want {
                return Err(ZoneError::BlockOverflow {
                    block: i,
                    end: want,
                    size: b.len(),
                    request: want,
                });
            }
        }
        let needed = Self::insert_map_len(&header);
        if insert_map.len() < needed {
            return Err(ZoneError::InsertMapTooSmall {
                needed,
                got: insert_map.len(),
            });
        }
        insert_map.fill(0);
        Ok(ZoneStream {
            data: image,
            cursor: shape.header_len(),
            blocks,
            offsets: [0; MAX_XFILE_COUNT],
            stack: [0; BLOCK_STACK_CAP],
            stack_depth: 0,
            temp_saved: [0; BLOCK_STACK_CAP],
            temp_depth: 0,
            insert_map,
            pending_insert: None,
            unsettled_offsets: 0,
            first_unsettled: None,
            align_waste: AlignWasteStats::default(),
            align_waste_site: AlignWasteSite::Unscoped,
            diag_skip_coll_nodes_virtual: false,
            header,
            shape,
        })
    }

    pub fn shape(&self) -> ZoneShape {
        self.shape
    }

    /// A raw pointer as this stream's game encodes it.
    pub fn decode_ptr(&self, raw: u32) -> ZonePtr {
        ZonePtr::decode_shaped(raw, self.shape)
    }

    pub fn encode_ptr(&self, p: Ptr) -> u32 {
        ZonePtr::encode_offset_shaped(p, self.shape)
    }

    pub fn header(&self) -> &ZoneHeader {
        &self.header
    }

    pub fn source_slice(&self, offset: usize, len: usize) -> Result<&[u8]> {
        self.data
            .get(offset..offset.saturating_add(len))
            .ok_or(ZoneError::Truncated {
                at: offset,
                needed: len,
                len: self.data.len(),
            })
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.cursor)
    }

    pub fn peek(&self, n: usize) -> &[u8] {
        let end = (self.cursor + n).min(self.data.len());
        &self.data[self.cursor..end]
    }

    pub fn diag_skip_stream(&mut self, size: usize) -> Result<()> {
        let s = self.cursor;
        if s + size > self.data.len() {
            return Err(ZoneError::Truncated {
                at: s,
                needed: size,
                len: self.data.len(),
            });
        }
        self.cursor += size;
        Ok(())
    }

    pub fn unsettled_offsets(&self) -> usize {
        self.unsettled_offsets
    }

    pub fn finish(&self) -> Result<()> {
        if self.remaining() != 0 {
            return Err(ZoneError::Truncated {
                at: self.cursor,
                needed: self.data.len(),
                len: self.data.len(),
            });
        }
        Ok(())
    }

    pub fn push(&mut self, block: usize) -> Result<()> {
        if block >= MAX_XFILE_COUNT {
            return Err(ZoneError::BadBlock(block));
        }
        if self.stack_depth >= BLOCK_STACK_CAP {
            return Err(ZoneError::StackOverflow);
        }
        if BLOCK_TYPES[block] == BlockType::Temp {
            if self.temp_depth >= BLOCK_STACK_CAP {
                return Err(ZoneError::StackOverflow);
            }
            self.temp_saved[self.temp_depth] = self.offsets[block];
            self.temp_depth += 1;
        }
        self.stack[self.stack_depth] = block as u8;
        self.stack_depth += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Result<()> {
        if self.stack_depth == 0 {
            return Err(ZoneError::StackUnderflow);
        }
        self.stack_depth -= 1;
        let b = self.stack[self.stack_depth] as usize;
        if BLOCK_TYPES[b] == BlockType::Temp {
            if self.temp_depth == 0 {
                return Err(ZoneError::StackUnderflow);
            }
            self.temp_depth -= 1;
            self.offsets[b] = self.temp_saved[self.temp_depth];
        }
        Ok(())
    }

    fn top(&self) -> Result<usize> {
        if self.stack_depth == 0 {
            return Err(ZoneError::NoBlockPushed);
        }
        Ok(self.stack[self.stack_depth - 1] as usize)
    }

    pub fn read_raw(&mut self, size: usize) -> Result<&[u8]> {
        let s = self.cursor;
        if s + size > self.data.len() {
            return Err(ZoneError::Truncated {
                at: s,
                needed: size,
                len: self.data.len(),
            });
        }
        self.cursor += size;
        Ok(&self.data[s..s + size])
    }

    pub fn align_pos(&mut self, align: usize) -> Result<()> {
        let b = self.top()?;
        let before = self.offsets[b];
        let pos = align_up(before, align);
        if pos > self.blocks[b].len() {
            return Err(ZoneError::BlockOverflow {
                block: b,
                end: pos,
                size: self.blocks[b].len(),
                request: 0,
            });
        }
        self.record_align_waste(b, align, pos - before, 0);
        self.offsets[b] = pos;
        Ok(())
    }

    pub fn alloc_load(&mut self, align: usize, size: usize) -> Result<Ptr> {
        let b = self.top()?;
        let before = self.offsets[b];
        let pos = align_up(before, align);
        let end = pos + size;
        if end > self.blocks[b].len() {
            return Err(ZoneError::BlockOverflow {
                block: b,
                end,
                size: self.blocks[b].len(),
                request: size,
            });
        }
        self.record_align_waste(b, align, pos - before, size);

        if BLOCK_TYPES[b] == BlockType::Runtime {
            self.blocks[b][pos..end].fill(0);
        } else {
            let s = self.cursor;
            if s + size > self.data.len() {
                return Err(ZoneError::Truncated {
                    at: s,
                    needed: size,
                    len: self.data.len(),
                });
            }
            self.blocks[b][pos..end].copy_from_slice(&self.data[s..s + size]);
            self.cursor += size;
        }

        self.offsets[b] = end;
        let body = Ptr {
            block: b as u8,
            offset: pos as u32,
        };
        self.bind_pending_insert(body)?;
        Ok(body)
    }

    pub fn load_string(&mut self) -> Result<Ptr> {
        let b = self.top()?;
        let start = self.offsets[b];
        let mut off = start;
        loop {
            if off >= self.blocks[b].len() {
                return Err(ZoneError::BlockOverflow {
                    block: b,
                    end: off,
                    size: self.blocks[b].len(),
                    request: 0,
                });
            }
            if self.cursor >= self.data.len() {
                return Err(ZoneError::UnterminatedString { block: b });
            }
            let byte = self.data[self.cursor];
            self.cursor += 1;
            self.blocks[b][off] = byte;
            off += 1;
            if byte == 0 {
                break;
            }
        }
        self.offsets[b] = off;
        let body = Ptr {
            block: b as u8,
            offset: start as u32,
        };
        self.bind_pending_insert(body)?;
        Ok(body)
    }

    pub fn insert_pointer_slot(&mut self) -> Result<Ptr> {
        let b = XFILE_BLOCK_VIRTUAL;
        let before = self.offsets[b];
        let pos = align_up(before, PTR_SIZE);
        let end = pos + PTR_SIZE;
        if end > self.blocks[b].len() {
            return Err(ZoneError::BlockOverflow {
                block: b,
                end,
                size: self.blocks[b].len(),
                request: PTR_SIZE,
            });
        }
        let pad = (pos - before) as u64;
        self.align_waste.insert_slots += 1;
        self.align_waste.insert_pad_bytes += pad;

        self.record_align_waste(b, PTR_SIZE, pos - before, PTR_SIZE);
        self.offsets[b] = end;
        Ok(Ptr {
            block: b as u8,
            offset: pos as u32,
        })
    }

    fn bind_pending_insert(&mut self, body: Ptr) -> Result<()> {
        let Some(slot) = self.pending_insert.take() else {
            return Ok(());
        };
        let b = slot.block as usize;
        let off = slot.offset as usize;
        if b >= MAX_XFILE_COUNT || off + PTR_SIZE > self.blocks[b].len() {
            return Err(ZoneError::BadOffset {
                block: b,
                offset: off,
                size: self.blocks.get(b).map_or(0, |x| x.len()),
            });
        }
        self.blocks[b][off..off + PTR_SIZE]
            .copy_from_slice(&ZonePtr::encode_offset_shaped(body, self.shape).to_le_bytes());
        self.mark_insert_slot(slot);
        Ok(())
    }

    fn insert_bit(slot: Ptr) -> (usize, u8) {
        let idx = slot.offset as usize / PTR_SIZE;
        (idx / 8, 1u8 << (idx % 8))
    }

    fn mark_insert_slot(&mut self, slot: Ptr) {
        if slot.block as usize != XFILE_BLOCK_VIRTUAL {
            return;
        }
        let (byte, bit) = Self::insert_bit(slot);
        if let Some(cell) = self.insert_map.get_mut(byte) {
            *cell |= bit;
        }
    }

    fn is_insert_slot(&self, p: Ptr) -> bool {
        if p.block as usize != XFILE_BLOCK_VIRTUAL {
            return false;
        }
        let (byte, bit) = Self::insert_bit(p);
        self.insert_map.get(byte).is_some_and(|c| c & bit != 0)
    }

    pub fn resolve_alias(&self, p: Ptr) -> Ptr {
        if !self.is_insert_slot(p) {
            return p;
        }
        match self.u32_at(p, 0).map(|raw| self.decode_ptr(raw)) {
            Ok(ZonePtr::Offset(body)) => body,
            _ => p,
        }
    }

    pub fn begin_body_with_insert(&mut self, slot: Ptr) -> Result<(bool, Option<Ptr>)> {
        match self.ptr_at(slot, 0)? {
            ZonePtr::Null => Ok((false, None)),
            ZonePtr::Offset(p) => {
                self.note_offset(p);
                Ok((false, None))
            }
            ZonePtr::Following => Ok((true, None)),
            ZonePtr::Insert => {
                let reserved = self.insert_pointer_slot()?;
                self.pending_insert = Some(reserved);
                Ok((true, Some(reserved)))
            }
        }
    }

    pub fn begin_body(&mut self, slot: Ptr) -> Result<bool> {
        Ok(self.begin_body_with_insert(slot)?.0)
    }

    fn bytes_at(&self, p: Ptr, off: usize, len: usize) -> Result<&[u8]> {
        let b = p.block as usize;
        if b >= MAX_XFILE_COUNT {
            return Err(ZoneError::BadBlock(b));
        }
        let s = p.offset as usize + off;
        let buf = &self.blocks[b];
        if s + len > buf.len() {
            return Err(ZoneError::BadOffset {
                block: b,
                offset: s,
                size: buf.len(),
            });
        }
        Ok(&buf[s..s + len])
    }

    pub fn u8_at(&self, p: Ptr, off: usize) -> Result<u8> {
        Ok(self.bytes_at(p, off, 1)?[0])
    }

    pub fn slice_at(&self, p: Ptr, off: usize, len: usize) -> Result<&[u8]> {
        self.bytes_at(p, off, len)
    }

    pub fn u16_at(&self, p: Ptr, off: usize) -> Result<u16> {
        let b = self.bytes_at(p, off, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16_at(&self, p: Ptr, off: usize) -> Result<i16> {
        Ok(self.u16_at(p, off)? as i16)
    }

    pub fn i32_at(&self, p: Ptr, off: usize) -> Result<i32> {
        Ok(self.u32_at(p, off)? as i32)
    }

    pub fn u32_at(&self, p: Ptr, off: usize) -> Result<u32> {
        let b = self.bytes_at(p, off, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32_at(&self, p: Ptr, off: usize) -> Result<f32> {
        Ok(f32::from_bits(self.u32_at(p, off)?))
    }

    pub fn ptr_at(&self, p: Ptr, off: usize) -> Result<ZonePtr> {
        Ok(self.decode_ptr(self.u32_at(p, off)?))
    }

    pub fn first_unsettled(&self) -> Option<(Ptr, usize, usize)> {
        self.first_unsettled
    }

    pub fn fixup_slot(&mut self, slot: Ptr, body: Ptr) -> Result<()> {
        self.write_u32_at(slot, 0, self.encode_ptr(body))
    }

    pub fn follow_array(
        &mut self,
        parent: Ptr,
        field: usize,
        align: usize,
        elem_size: usize,
        count: usize,
    ) -> Result<Option<Ptr>> {
        let body = match self.ptr_at(parent, field)? {
            ZonePtr::Null => return Ok(None),
            ZonePtr::Offset(p) => {
                self.note_offset(p);
                self.resolve_alias(p)
            }
            _ => {
                self.begin_body(parent.at(field))?;
                self.alloc_load(align, elem_size * count)?
            }
        };
        self.fixup_slot(parent.at(field), body)?;
        Ok(Some(body))
    }

    pub fn plain_array(
        &mut self,
        p: Ptr,
        field: usize,
        align: usize,
        elem: usize,
        count: usize,
    ) -> Result<Option<Ptr>> {
        if count == 0 {
            let body = match self.ptr_at(p, field)? {
                ZonePtr::Null => return Ok(None),
                ZonePtr::Offset(q) => {
                    self.note_offset(q);
                    q
                }
                _ => self.alloc_load(align, 0)?,
            };
            self.fixup_slot(p.at(field), body)?;
            return Ok(Some(body));
        }
        self.follow_array(p, field, align, elem, count)
    }

    pub fn follow_string(&mut self, parent: Ptr, field: usize) -> Result<Option<Ptr>> {
        let body = match self.ptr_at(parent, field)? {
            ZonePtr::Null => return Ok(None),
            ZonePtr::Offset(p) => {
                self.note_offset(p);
                self.resolve_alias(p)
            }
            _ => {
                self.begin_body(parent.at(field))?;
                self.load_string()?
            }
        };
        self.fixup_slot(parent.at(field), body)?;
        Ok(Some(body))
    }

    pub fn write_u32_at(&mut self, p: Ptr, off: usize, v: u32) -> Result<()> {
        let b = p.block as usize;
        if b >= MAX_XFILE_COUNT {
            return Err(ZoneError::BadBlock(b));
        }
        let s = p.offset as usize + off;
        let len = self.blocks[b].len();
        if s + 4 > len {
            return Err(ZoneError::BadOffset {
                block: b,
                offset: s,
                size: len,
            });
        }
        self.blocks[b][s..s + 4].copy_from_slice(&v.to_le_bytes());
        Ok(())
    }

    pub fn cstr_bytes(&self, p: Ptr) -> Result<&[u8]> {
        let b = p.block as usize;
        if b >= MAX_XFILE_COUNT {
            return Err(ZoneError::BadBlock(b));
        }
        let buf = &self.blocks[b];
        let s = p.offset as usize;
        if s >= buf.len() {
            return Err(ZoneError::BadOffset {
                block: b,
                offset: s,
                size: buf.len(),
            });
        }
        let end = buf[s..]
            .iter()
            .position(|&c| c == 0)
            .map_or(buf.len(), |i| s + i);
        Ok(&buf[s..end])
    }

    pub fn cstr(&self, p: Ptr) -> Result<&str> {
        let b = p.block as usize;
        if b >= MAX_XFILE_COUNT {
            return Err(ZoneError::BadBlock(b));
        }
        let buf = &self.blocks[b];
        let s = p.offset as usize;
        if s >= buf.len() {
            return Err(ZoneError::BadOffset {
                block: b,
                offset: s,
                size: buf.len(),
            });
        }
        let end = buf[s..]
            .iter()
            .position(|&c| c == 0)
            .map_or(buf.len(), |i| s + i);
        core::str::from_utf8(&buf[s..end]).map_err(|_| ZoneError::NotUtf8)
    }

    pub fn watermark(&self, block: u8) -> usize {
        self.offsets
            .get(block as usize)
            .copied()
            .unwrap_or_default()
    }

    pub fn block_overrun(&self, block: u8) -> usize {
        let index = block as usize;
        assert!(
            index < MAX_XFILE_COUNT,
            "T5 block index {block} exceeds {MAX_XFILE_COUNT} blocks"
        );
        self.offsets[index].saturating_sub(self.header.block_size[index] as usize)
    }

    pub fn align_waste(&self) -> AlignWasteStats {
        self.align_waste
    }

    pub fn set_diag_skip_coll_nodes_virtual(&mut self, skip: bool) {
        self.diag_skip_coll_nodes_virtual = skip;
    }

    pub fn diag_skip_coll_nodes_virtual(&self) -> bool {
        self.diag_skip_coll_nodes_virtual
    }

    pub fn with_align_site<R>(
        &mut self,
        site: AlignWasteSite,
        f: impl FnOnce(&mut Self) -> Result<R>,
    ) -> Result<R> {
        let prev = self.align_waste_site;
        self.align_waste_site = site;
        let out = f(self);
        self.align_waste_site = prev;
        out
    }

    fn record_align_waste(&mut self, block: usize, align: usize, pad: usize, size: usize) {
        if block != XFILE_BLOCK_VIRTUAL {
            return;
        }
        let pad = pad as u64;
        let site = self.align_waste_site.index();
        self.align_waste.allocs += 1;
        self.align_waste.pad_bytes += pad;
        self.align_waste.site_allocs[site] += 1;
        self.align_waste.site_pad[site] += pad;
        match align {
            2 => {
                self.align_waste.allocs_align_2 += 1;
                self.align_waste.pad_align_2 += pad;
            }
            4 => {
                self.align_waste.allocs_align_4 += 1;
                self.align_waste.pad_align_4 += pad;
            }
            16 => {
                self.align_waste.allocs_align_16 += 1;
                self.align_waste.pad_align_16 += pad;
                self.align_waste.site_a16_allocs[site] += 1;
                self.align_waste.site_a16_pad[site] += pad;
                if size == 0 {
                    self.align_waste.zero_size_a16_allocs += 1;
                    self.align_waste.zero_size_a16_pad += pad;
                }
            }
            _ => {
                self.align_waste.allocs_align_other += 1;
                self.align_waste.pad_align_other += pad;
            }
        }
    }

    pub fn offset_is_settled(&self, p: Ptr) -> bool {
        (p.offset as usize) < self.watermark(p.block)
    }

    pub fn note_offset(&mut self, p: Ptr) {
        if !self.offset_is_settled(p) {
            self.unsettled_offsets += 1;
            if self.first_unsettled.is_none() {
                self.first_unsettled = Some((p, self.watermark(p.block), self.cursor));
            }
        }
    }
}

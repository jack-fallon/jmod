pub const MAX_XFILE_COUNT: usize = 6;
pub const XFILE_BLOCK_TEMP: usize = 0;
pub const XFILE_BLOCK_PHYSICAL: usize = 1;
pub const XFILE_BLOCK_RUNTIME: usize = 2;
pub const XFILE_BLOCK_VIRTUAL: usize = 3;
pub const XFILE_BLOCK_LARGE: usize = 4;
pub const XFILE_BLOCK_CALLBACK: usize = 5;
pub const PTR_SIZE: usize = 4;
pub const XFILE_HEADER_LEN: usize = 8 + 4 * MAX_XFILE_COUNT;

const BLOCK_SHIFT: u32 = 28;
const OFFSET_MASK: u32 = 0x0fff_ffff;
const ZONE_PTR_FOLLOWING: u32 = 0xffff_ffff;
const ZONE_PTR_INSERT: u32 = 0xffff_fffe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneError {
    Truncated { len: usize, needed: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneHeader {
    pub size: u32,
    pub external_size: u32,
    pub block_size: [u32; MAX_XFILE_COUNT],
}

pub fn parse_zone_header(image: &[u8]) -> Result<ZoneHeader, ZoneError> {
    if image.len() < XFILE_HEADER_LEN {
        return Err(ZoneError::Truncated {
            len: image.len(),
            needed: XFILE_HEADER_LEN,
        });
    }
    let rd = |offset| u32::from_be_bytes(image[offset..offset + 4].try_into().unwrap());
    let mut block_size = [0; MAX_XFILE_COUNT];
    for (index, size) in block_size.iter_mut().enumerate() {
        *size = rd(8 + index * 4);
    }
    Ok(ZoneHeader {
        size: rd(0),
        external_size: rd(4),
        block_size,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ptr {
    pub block: u8,
    pub offset: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZonePtr {
    Null,
    Following,
    Insert,
    Offset(Ptr),
}

impl ZonePtr {
    pub const fn decode(raw: u32) -> Self {
        match raw {
            0 => Self::Null,
            ZONE_PTR_FOLLOWING => Self::Following,
            ZONE_PTR_INSERT => Self::Insert,
            _ => {
                let encoded = raw - 1;
                Self::Offset(Ptr {
                    block: (encoded >> BLOCK_SHIFT) as u8,
                    offset: encoded & OFFSET_MASK,
                })
            }
        }
    }

    pub const fn encode_offset(pointer: Ptr) -> u32 {
        (((pointer.block as u32) << BLOCK_SHIFT) | (pointer.offset & OFFSET_MASK)).wrapping_add(1)
    }

    pub const fn is_following(self) -> bool {
        matches!(self, Self::Following | Self::Insert)
    }
}

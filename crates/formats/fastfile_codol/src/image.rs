//! The decoded zone image: XFile header, script strings and the asset
//! directory.
//!
//! ```text
//! 0x00  u32 size (image length - 0x28)
//! 0x04  u32 block_size[9]
//! 0x28  XAssetList { u32 string_count, u32 strings_ptr, u32 asset_count, u32 assets_ptr }
//! 0x38  u32 string_ptr[string_count]   (-1: an inline string follows, 0: none)
//!       the inline strings, NUL-terminated
//!       asset_count × { u32 type, u32 offset (from 0x28), u32 ptr, u32 size }
//!       the asset bodies, back to back in directory order
//! ```
//!
//! The 16-byte directory entry is CoD Online's: MW2's is 8 bytes (type,
//! pointer) and its assets are found only by streaming the whole zone. Here
//! each asset body can be sliced out on its own.

use core::fmt;

use crate::AssetType;

pub const IMAGE_HEADER_LEN: usize = 0x28;
pub const BLOCK_COUNT: usize = 9;
pub const PTR_INLINE: u32 = 0xFFFF_FFFF;
/// A pointer inside an asset body naming another asset by reference.
pub const PTR_ASSET_REF: u32 = 0xFFFF_FFFE;
const DIR_ENTRY_LEN: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    TooShort { len: usize },
    SizeField { field: u32, expected: usize },
    StringPointer { index: usize, value: u32 },
    UnterminatedString { index: usize },
    Directory { index: usize },
    TrailingBytes { len: usize },
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len } => write!(f, "zone image is {len} bytes, too short"),
            Self::SizeField { field, expected } => {
                write!(f, "size field {field:#x}, image says {expected:#x}")
            }
            Self::StringPointer { index, value } => {
                write!(f, "script string {index} has pointer {value:#x}")
            }
            Self::UnterminatedString { index } => write!(f, "script string {index} has no end"),
            Self::Directory { index } => {
                write!(f, "asset {index} is outside the image or out of order")
            }
            Self::TrailingBytes { len } => write!(f, "{len} bytes after the last asset"),
        }
    }
}

impl std::error::Error for ImageError {}

/// One directory entry, with its body sliced out of the image.
#[derive(Clone, Copy, Debug)]
pub struct AssetEntry<'a> {
    /// The raw type number; [`AssetType::from_u32`] names it.
    pub type_id: u32,
    pub ptr: u32,
    /// Offset of the body in the image.
    pub offset: usize,
    pub body: &'a [u8],
}

impl AssetEntry<'_> {
    pub fn asset_type(&self) -> Option<AssetType> {
        AssetType::from_u32(self.type_id)
    }

    /// The asset's name, for the types whose header starts with an inline
    /// name pointer. `None` when the body does not start that way.
    pub fn name(&self) -> Option<&str> {
        let t = self.asset_type()?;
        let at = t.name_offset()?;
        let ptr = u32::from_le_bytes(self.body.get(at..at + 4)?.try_into().ok()?);
        if ptr != PTR_INLINE {
            return None;
        }
        let rest = self.body.get(t.header_len()?..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        core::str::from_utf8(&rest[..end]).ok()
    }
}

#[derive(Clone, Debug)]
pub struct ZoneImage<'a> {
    pub block_size: [u32; BLOCK_COUNT],
    /// `None` for a null script string slot.
    pub script_strings: Vec<Option<&'a str>>,
    pub assets: Vec<AssetEntry<'a>>,
}

pub fn parse_image(image: &[u8]) -> Result<ZoneImage<'_>, ImageError> {
    let u32_at = |o: usize| -> Option<u32> {
        image
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    if image.len() < IMAGE_HEADER_LEN + 16 {
        return Err(ImageError::TooShort { len: image.len() });
    }
    let size = u32_at(0).unwrap();
    if size as usize != image.len() - IMAGE_HEADER_LEN {
        return Err(ImageError::SizeField {
            field: size,
            expected: image.len() - IMAGE_HEADER_LEN,
        });
    }
    let mut block_size = [0u32; BLOCK_COUNT];
    for (i, b) in block_size.iter_mut().enumerate() {
        *b = u32_at(4 + 4 * i).unwrap();
    }
    let string_count = u32_at(IMAGE_HEADER_LEN).unwrap() as usize;
    let asset_count = u32_at(IMAGE_HEADER_LEN + 8).unwrap() as usize;
    let mut at = IMAGE_HEADER_LEN + 16;
    let ptrs_end = at
        .checked_add(
            string_count
                .checked_mul(4)
                .ok_or(ImageError::TooShort { len: image.len() })?,
        )
        .filter(|&e| e <= image.len())
        .ok_or(ImageError::TooShort { len: image.len() })?;
    let mut script_strings = Vec::with_capacity(string_count);
    let mut text = ptrs_end;
    for index in 0..string_count {
        match u32_at(at).unwrap() {
            PTR_INLINE => {
                let end = image[text..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(ImageError::UnterminatedString { index })?;
                // Script strings are Latin-1 in principle; non-UTF-8 ones are kept as empty.
                script_strings.push(Some(
                    core::str::from_utf8(&image[text..text + end]).unwrap_or(""),
                ));
                text += end + 1;
            }
            0 => script_strings.push(None),
            value => return Err(ImageError::StringPointer { index, value }),
        }
        at += 4;
    }
    let table = text;
    let mut next = table + DIR_ENTRY_LEN * asset_count;
    let mut assets = Vec::with_capacity(asset_count);
    for index in 0..asset_count {
        let e = table + DIR_ENTRY_LEN * index;
        let (Some(type_id), Some(offset), Some(ptr), Some(size)) =
            (u32_at(e), u32_at(e + 4), u32_at(e + 8), u32_at(e + 12))
        else {
            return Err(ImageError::Directory { index });
        };
        let offset = offset as usize + IMAGE_HEADER_LEN;
        let end = offset
            .checked_add(size as usize)
            .filter(|&end| end <= image.len());
        if offset != next || end.is_none() {
            return Err(ImageError::Directory { index });
        }
        let end = end.unwrap();
        assets.push(AssetEntry {
            type_id,
            ptr,
            offset,
            body: &image[offset..end],
        });
        next = end;
    }
    if next != image.len() {
        return Err(ImageError::TrailingBytes {
            len: image.len() - next,
        });
    }
    Ok(ZoneImage {
        block_size,
        script_strings,
        assets,
    })
}

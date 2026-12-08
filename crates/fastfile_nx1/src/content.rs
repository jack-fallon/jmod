use crate::{
    AssetType, Ptr, StreamError, StreamResult, XFILE_BLOCK_VIRTUAL, XFILE_HEADER_LEN, ZonePtr,
    ZoneStream,
};

pub const XASSET_LIST_LEN: usize = 16;
pub const XASSET_ENTRY_LEN: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootTableError {
    Truncated {
        at: usize,
        needed: usize,
        len: usize,
    },
    MissingScriptStringArray {
        count: usize,
    },
    UnsupportedScriptStringPointer(u32),
    UnterminatedScriptString {
        index: usize,
    },
    MissingAssetArray {
        count: usize,
    },
    UnsupportedAssetArrayPointer(u32),
    UnknownAssetType(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetEntry {
    pub kind: AssetType,
    pub pointer: ZonePtr,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScriptStrings {
    pub array: Option<Ptr>,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StreamAssetTable {
    pub strings: ScriptStrings,
    pub array: Option<Ptr>,
    pub count: usize,
}

impl StreamAssetTable {
    pub fn kind(&self, stream: &ZoneStream<'_>, index: usize) -> StreamResult<AssetType> {
        let array = self.array.ok_or(StreamError::NoBlockPushed)?;
        if index >= self.count {
            return Err(StreamError::BadOffset {
                block: array.block as usize,
                offset: index,
                size: self.count,
            });
        }
        let raw = stream.u32_at(array, index * XASSET_ENTRY_LEN)?;
        AssetType::from_u32(raw).ok_or(StreamError::UnknownAssetType(raw))
    }

    pub fn slot(&self, index: usize) -> Option<Ptr> {
        self.array
            .filter(|_| index < self.count)
            .map(|array| array.at(index * XASSET_ENTRY_LEN + 4))
    }
}

pub fn open_stream_asset_table(stream: &mut ZoneStream<'_>) -> StreamResult<StreamAssetTable> {
    let head = stream.read_raw(XASSET_LIST_LEN)?;
    let read = |offset| u32::from_be_bytes(head[offset..offset + 4].try_into().unwrap());
    let string_count = read(0) as usize;
    let strings_pointer = ZonePtr::decode(read(4));
    let asset_count = read(8) as usize;
    let assets_pointer = ZonePtr::decode(read(12));

    stream.push(XFILE_BLOCK_VIRTUAL)?;
    let strings = load_stream_script_strings(stream, strings_pointer, string_count)?;
    let array = match assets_pointer {
        ZonePtr::Null => None,
        ZonePtr::Offset(pointer) => Some(stream.resolve_alias(pointer)),
        ZonePtr::Following | ZonePtr::Insert => {
            Some(stream.alloc_load(4, asset_count.saturating_mul(XASSET_ENTRY_LEN))?)
        }
    };
    Ok(StreamAssetTable {
        strings,
        array,
        count: if array.is_some() { asset_count } else { 0 },
    })
}

fn load_stream_script_strings(
    stream: &mut ZoneStream<'_>,
    pointer: ZonePtr,
    count: usize,
) -> StreamResult<ScriptStrings> {
    if count == 0 || matches!(pointer, ZonePtr::Null) {
        return Ok(ScriptStrings::default());
    }
    let array = match pointer {
        ZonePtr::Offset(pointer) => stream.resolve_alias(pointer),
        ZonePtr::Following | ZonePtr::Insert => stream.alloc_load(4, count.saturating_mul(4))?,
        ZonePtr::Null => unreachable!(),
    };
    for index in 0..count {
        let slot = array.at(index * 4);
        match stream.ptr_at(slot, 0)? {
            ZonePtr::Null | ZonePtr::Offset(_) => {}
            ZonePtr::Following | ZonePtr::Insert => {
                stream.begin_body(slot)?;
                let body = stream.load_string()?;
                stream.fixup_slot(slot, body)?;
            }
        }
    }
    Ok(ScriptStrings {
        array: Some(array),
        count,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct RootAssetTable<'a> {
    pub script_string_count: usize,
    pub script_strings_pointer: ZonePtr,
    pub asset_count: usize,
    pub assets_pointer: ZonePtr,
    entries: &'a [u8],
}

impl RootAssetTable<'_> {
    pub fn entry(&self, index: usize) -> Result<Option<AssetEntry>, RootTableError> {
        if index >= self.asset_count {
            return Ok(None);
        }
        let offset = index * XASSET_ENTRY_LEN;
        let kind_raw = be32(self.entries, offset);
        let kind =
            AssetType::from_u32(kind_raw).ok_or(RootTableError::UnknownAssetType(kind_raw))?;
        Ok(Some(AssetEntry {
            kind,
            pointer: ZonePtr::decode(be32(self.entries, offset + 4)),
        }))
    }
}

fn be32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn need(bytes: &[u8], at: usize, needed: usize) -> Result<(), RootTableError> {
    if at.checked_add(needed).is_some_and(|end| end <= bytes.len()) {
        Ok(())
    } else {
        Err(RootTableError::Truncated {
            at,
            needed,
            len: bytes.len(),
        })
    }
}

/// Reads the root asset table in serialized stream order.
///
/// Retail root tables use following pointers for both arrays. Offset-based
/// roots require the full six-block stream walker and are refused here rather
/// than guessed.
pub fn parse_root_asset_table(image: &[u8]) -> Result<RootAssetTable<'_>, RootTableError> {
    need(image, XFILE_HEADER_LEN, XASSET_LIST_LEN)?;
    let head = &image[XFILE_HEADER_LEN..XFILE_HEADER_LEN + XASSET_LIST_LEN];
    let script_string_count = be32(head, 0) as usize;
    let script_strings_raw = be32(head, 4);
    let script_strings_pointer = ZonePtr::decode(script_strings_raw);
    let asset_count = be32(head, 8) as usize;
    let assets_raw = be32(head, 12);
    let assets_pointer = ZonePtr::decode(assets_raw);
    let mut cursor = XFILE_HEADER_LEN + XASSET_LIST_LEN;

    if script_string_count != 0 {
        match script_strings_pointer {
            ZonePtr::Null => {
                return Err(RootTableError::MissingScriptStringArray {
                    count: script_string_count,
                });
            }
            ZonePtr::Following | ZonePtr::Insert => {}
            ZonePtr::Offset(_) => {
                return Err(RootTableError::UnsupportedScriptStringPointer(
                    script_strings_raw,
                ));
            }
        }
        let pointer_bytes =
            script_string_count
                .checked_mul(4)
                .ok_or(RootTableError::Truncated {
                    at: cursor,
                    needed: usize::MAX,
                    len: image.len(),
                })?;
        need(image, cursor, pointer_bytes)?;
        let pointers = &image[cursor..cursor + pointer_bytes];
        cursor += pointer_bytes;
        for index in 0..script_string_count {
            if ZonePtr::decode(be32(pointers, index * 4)).is_following() {
                let relative_end = image[cursor..]
                    .iter()
                    .position(|byte| *byte == 0)
                    .ok_or(RootTableError::UnterminatedScriptString { index })?;
                cursor += relative_end + 1;
            }
        }
    }

    if asset_count != 0 {
        match assets_pointer {
            ZonePtr::Null => return Err(RootTableError::MissingAssetArray { count: asset_count }),
            ZonePtr::Following | ZonePtr::Insert => {}
            ZonePtr::Offset(_) => {
                return Err(RootTableError::UnsupportedAssetArrayPointer(assets_raw));
            }
        }
    }
    let entries_len =
        asset_count
            .checked_mul(XASSET_ENTRY_LEN)
            .ok_or(RootTableError::Truncated {
                at: cursor,
                needed: usize::MAX,
                len: image.len(),
            })?;
    need(image, cursor, entries_len)?;

    Ok(RootAssetTable {
        script_string_count,
        script_strings_pointer,
        asset_count,
        assets_pointer,
        entries: &image[cursor..cursor + entries_len],
    })
}

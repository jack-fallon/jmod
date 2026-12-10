pub const MAGIC_SIGNED: &[u8; 8] = b"NXff0100";
pub const MAGIC_UNSIGNED: &[u8; 8] = b"NXffu100";
pub const MAGIC_AUTH_HEADER: &[u8; 8] = b"NXffs100";

pub const ZONE_VERSION_XBOX: u32 = 0x165;
pub const FILE_PREAMBLE_LEN: usize = 38;
pub const STREAM_FILE_ENTRY_LEN: usize = 12;
pub const AUTH_BLOCK_LEN: usize = 0x2000;
pub const AUTH_DATA_BLOCKS_PER_MASTER: usize = 256;
const AUTH_GROUP_BLOCKS: usize = AUTH_DATA_BLOCKS_PER_MASTER + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Signed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub signing: Signing,
    pub version: u32,
    pub allow_online_update: u8,
    pub file_time_high: u32,
    pub file_time_low: u32,
    pub unknown: u32,
    pub language: u8,
    pub stream_file_count: u32,
    pub zone_start: u32,
    pub zone_end: u32,
    pub payload_offset: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamFileEntry {
    pub start: u32,
    pub end: u32,
    pub unknown: u32,
    pub next_start: u32,
}

impl StreamFileEntry {
    pub const fn compressed_len(self) -> usize {
        self.end.saturating_sub(self.start) as usize
    }

    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

pub struct StreamFileEntries<'a> {
    bytes: &'a [u8],
    count: usize,
    index: usize,
    start: u32,
}

impl Iterator for StreamFileEntries<'_> {
    type Item = StreamFileEntry;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.count {
            return None;
        }
        let offset = FILE_PREAMBLE_LEN + self.index * STREAM_FILE_ENTRY_LEN;
        let end = be32(self.bytes, offset);
        let unknown = be32(self.bytes, offset + 4);
        let next_start = be32(self.bytes, offset + 8);
        let entry = StreamFileEntry {
            start: self.start,
            end,
            unknown,
            next_start,
        };
        self.start = next_start;
        self.index += 1;
        Some(entry)
    }
}

pub fn stream_file_entries(bytes: &[u8], header: FileHeader) -> StreamFileEntries<'_> {
    StreamFileEntries {
        bytes,
        count: header.stream_file_count as usize,
        index: 0,
        start: header.zone_end,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileHeaderError {
    TooShort { len: usize, needed: usize },
    BadMagic { got: [u8; 8] },
    BadVersion { got: u32 },
    StreamTableOverflow,
    MissingAuthHeader,
}

fn be32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

pub fn parse_file_header(bytes: &[u8]) -> Result<FileHeader, FileHeaderError> {
    if bytes.len() < FILE_PREAMBLE_LEN {
        return Err(FileHeaderError::TooShort {
            len: bytes.len(),
            needed: FILE_PREAMBLE_LEN,
        });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&bytes[..8]);
    let signing = if &magic == MAGIC_SIGNED {
        Signing::Signed
    } else if &magic == MAGIC_UNSIGNED {
        Signing::Unsigned
    } else {
        return Err(FileHeaderError::BadMagic { got: magic });
    };

    let version = be32(bytes, 8);
    if version != ZONE_VERSION_XBOX {
        return Err(FileHeaderError::BadVersion { got: version });
    }
    let stream_file_count = be32(bytes, 26);
    let stream_table_len = (stream_file_count as usize)
        .checked_mul(STREAM_FILE_ENTRY_LEN)
        .ok_or(FileHeaderError::StreamTableOverflow)?;
    let payload_offset = FILE_PREAMBLE_LEN
        .checked_add(stream_table_len)
        .ok_or(FileHeaderError::StreamTableOverflow)?;
    if bytes.len() < payload_offset {
        return Err(FileHeaderError::TooShort {
            len: bytes.len(),
            needed: payload_offset,
        });
    }
    if signing == Signing::Signed
        && bytes.get(payload_offset..payload_offset + MAGIC_AUTH_HEADER.len())
            != Some(MAGIC_AUTH_HEADER)
    {
        return Err(FileHeaderError::MissingAuthHeader);
    }

    Ok(FileHeader {
        signing,
        version,
        allow_online_update: bytes[12],
        file_time_high: be32(bytes, 13),
        file_time_low: be32(bytes, 17),
        unknown: be32(bytes, 21),
        language: bytes[25],
        stream_file_count,
        zone_start: be32(bytes, 30),
        zone_end: be32(bytes, 34),
        payload_offset,
    })
}

/// Iterates the bytes presented to zlib by the retail authenticated reader.
///
/// The signed stream begins with one header block. A master hash block follows
/// it and then precedes every subsequent run of 256 data blocks. Hash and
/// signature validation is deliberately outside this iterator; it only removes
/// the framing after `parse_file_header` has established its location.
pub struct AuthenticatedDataChunks<'a> {
    bytes: &'a [u8],
    offset: usize,
    block_index: usize,
}

impl<'a> AuthenticatedDataChunks<'a> {
    pub fn new(bytes: &'a [u8], header: FileHeader) -> Self {
        Self {
            bytes,
            offset: header.payload_offset,
            block_index: 0,
        }
    }

    fn is_auth_block(index: usize) -> bool {
        index == 0 || (index >= 1 && (index - 1) % AUTH_GROUP_BLOCKS == 0)
    }
}

impl<'a> Iterator for AuthenticatedDataChunks<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let start = self.offset;
            if start >= self.bytes.len() {
                return None;
            }
            let end = start.saturating_add(AUTH_BLOCK_LEN).min(self.bytes.len());
            let index = self.block_index;
            self.offset = end;
            self.block_index += 1;
            if !Self::is_auth_block(index) {
                return Some(&self.bytes[start..end]);
            }
        }
    }
}

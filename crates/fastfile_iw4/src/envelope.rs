pub const MAGIC_SIGNED: &[u8; 8] = b"IWff0100";

pub const MAGIC_UNSIGNED: &[u8; 8] = b"IWffu100";

pub const MAGIC_AUTH_HEADER: &[u8; 8] = b"IWffs100";

/// IW4x ZoneBuilder output (usermaps): `IW4x` and a format version in place
/// of `IWffu100`, then the unsigned layout with an obfuscated stream.
pub const MAGIC_IW4X: &[u8; 4] = b"IW4x";

pub const IW4X_FORMAT_VERSION: u32 = 3;

/// Bytes IW4x writes ahead of the XFile header; drop them after decoding.
pub const IW4X_HEADER_PAD: usize = 1;

/// Undoes IW4x's byte chain over an inflated stream in place. Each byte is
/// mixed with the decoded byte before it. The result is a retail zone image
/// once the first `IW4X_HEADER_PAD` bytes are dropped.
pub fn decode_iw4x_stream(inflated: &mut [u8]) {
    let mut last = 0u8;
    for byte in inflated.iter_mut() {
        let decoded = (!(*byte ^ last).rotate_left(4)).rotate_right(6);
        *byte = decoded;
        last = decoded;
    }
}

pub const ZONE_VERSION_PC: u32 = 0x114;

pub const FILE_PREAMBLE_LEN: usize = 8 + 4 + 1 + 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Signed,
    Unsigned,
    Iw4x,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub signing: Signing,
    pub version: u32,

    pub flag: u8,

    pub stamp: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileHeaderError {
    TooShort { len: usize },
    BadMagic { got: [u8; 8] },
    BadVersion { got: u32 },
}

pub fn parse_file_header(bytes: &[u8]) -> Result<FileHeader, FileHeaderError> {
    if bytes.len() < FILE_PREAMBLE_LEN {
        return Err(FileHeaderError::TooShort { len: bytes.len() });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&bytes[0..8]);
    let signing = if &magic == MAGIC_SIGNED {
        Signing::Signed
    } else if &magic == MAGIC_UNSIGNED {
        Signing::Unsigned
    } else if &magic[0..4] == MAGIC_IW4X
        && u32::from_le_bytes(magic[4..8].try_into().unwrap()) == IW4X_FORMAT_VERSION
    {
        Signing::Iw4x
    } else {
        return Err(FileHeaderError::BadMagic { got: magic });
    };
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if version != ZONE_VERSION_PC {
        return Err(FileHeaderError::BadVersion { got: version });
    }
    Ok(FileHeader {
        signing,
        version,
        flag: bytes[12],
        stamp: [
            u32::from_le_bytes(bytes[13..17].try_into().unwrap()),
            u32::from_le_bytes(bytes[17..21].try_into().unwrap()),
        ],
    })
}

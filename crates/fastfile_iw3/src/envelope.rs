pub const MAGIC_SIGNED: &[u8; 8] = b"IWff0100";

pub const MAGIC_UNSIGNED: &[u8; 8] = b"IWffu100";

pub const ZONE_VERSION_PC: u32 = 5;

/// World at War's PC zone version; its zones share COD4's envelope.
pub const ZONE_VERSION_T4: u32 = 387;

pub const FILE_PREAMBLE_LEN: usize = 8 + 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Signed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub signing: Signing,
    pub version: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileHeaderError {
    TooShort { len: usize },
    BadMagic { got: [u8; 8] },
    BadVersion { got: u32 },
}

impl FileHeader {
    pub fn shape(&self) -> crate::ZoneShape {
        if self.version == ZONE_VERSION_T4 {
            crate::ZoneShape::T4
        } else {
            crate::ZoneShape::Iw3
        }
    }
}

/// A COD4 zone header only.
pub fn parse_file_header(bytes: &[u8]) -> Result<FileHeader, FileHeaderError> {
    parse_file_header_versions(bytes, &[ZONE_VERSION_PC])
}

/// A World at War zone header only.
pub fn parse_file_header_t4(bytes: &[u8]) -> Result<FileHeader, FileHeaderError> {
    parse_file_header_versions(bytes, &[ZONE_VERSION_T4])
}

fn parse_file_header_versions(
    bytes: &[u8],
    versions: &[u32],
) -> Result<FileHeader, FileHeaderError> {
    if bytes.len() < FILE_PREAMBLE_LEN {
        return Err(FileHeaderError::TooShort { len: bytes.len() });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&bytes[0..8]);
    let signing = if &magic == MAGIC_SIGNED {
        Signing::Signed
    } else if &magic == MAGIC_UNSIGNED {
        Signing::Unsigned
    } else {
        return Err(FileHeaderError::BadMagic { got: magic });
    };
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if !versions.contains(&version) {
        return Err(FileHeaderError::BadVersion { got: version });
    }
    Ok(FileHeader { signing, version })
}

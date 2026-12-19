//! CoD Online 1.1.1.13 fastfile envelope.
//!
//! Every CoD Online zone starts with the MW3-style 21-byte preamble (magic,
//! version `0x14E`, a flag byte and a FILETIME), then a 256-byte RSA-OAEP
//! (SHA-256) blob holding a 24-byte AES-192 key and a 16-byte IV. What follows
//! depends on the magic:
//!
//! - `IWffu100` (unsigned: the offline patch's zones and usermaps): one zlib
//!   stream. Only the bytes inside the game's first 0x40000-byte read are
//!   AES-CTR encrypted; the rest is stored as is.
//! - `IWff0100` (signed: the stock zones): 0x2000-byte blocks, each AES-CTR
//!   with its own IV. Block 0 is an `IWffs100` header with a table of
//!   per-section IV blocks; each IV block lists the IVs and SHA-256s of the
//!   next 256 data blocks. The data blocks joined are one zlib stream.
//!
//! The RSA private key is not shipped: [`ZoneKey::find_in_exe`] reads it out
//! of the player's own `codoMP_client_shipRetail.exe`.
//!
//! Layout learned from the CoD Online offline patch's zone tools
//! (nucleur16/cod-offline-1.1.1.13, `zonekit/container.py`); this is an
//! independent implementation.

#![forbid(unsafe_code)]

mod asset_type;
mod crypto;
mod image;
mod iwd;

use std::fmt;
use std::io::Read;

pub use asset_type::AssetType;
pub use crypto::ZoneKey;
pub use image::{
    AssetEntry, BLOCK_COUNT, IMAGE_HEADER_LEN, ImageError, PTR_ASSET_REF, PTR_INLINE, ZoneImage,
    parse_image,
};
pub use iwd::{Iwd, IwdDirectory, IwdEntry, IwdError, IwdKey, crc32, is_encrypted_iwd};

pub const MAGIC_UNSIGNED: &[u8; 8] = b"IWffu100";
pub const MAGIC_SIGNED: &[u8; 8] = b"IWff0100";
pub const MAGIC_INNER_HEADER: &[u8; 8] = b"IWffs100";
/// Zone version of CoD Online 1.1.1.13. Other CoD Online builds use other
/// numbers (MW2's DLC folder holds 0x13c–0x168 zones).
pub const ZONE_VERSION: u32 = 0x14E;
pub const PREAMBLE_LEN: usize = 0x15;
pub const RSA_BLOB_LEN: usize = 0x100;
pub const BODY_OFFSET: usize = PREAMBLE_LEN + RSA_BLOB_LEN;
/// The game decrypts only what lands in its first read of an unsigned zone.
pub const UNSIGNED_READ_CHUNK: usize = 0x40000;
pub const SIGNED_BLOCK_LEN: usize = 0x2000;
/// Data blocks covered by one IV-table block (0x2000 / 32-byte entries).
const BLOCKS_PER_SECTION: usize = SIGNED_BLOCK_LEN / 32;
/// Offset of the per-section IV-table entries in the inner header block.
const SECTION_TABLE: usize = 0x150;
/// The inner header hashes this range of itself into bytes 0x0C..0x2C.
const HEADER_HASHED: core::ops::Range<usize> = 0x12C..0x1FD0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Signed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub signing: Signing,
    pub version: u32,
    pub flag: u8,
    /// FILETIME as stored: high dword first.
    pub filetime: [u32; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneFileError {
    TooShort { len: usize },
    BadMagic { got: [u8; 8] },
    BadVersion { got: u32 },
    KeyUnwrap,
    NotBlockAligned { len: usize },
    BadInnerHeader,
    HeaderHash,
    BlockHash { block: usize },
    Inflate(String),
    TrailingBytes { len: usize },
}

impl fmt::Display for ZoneFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len } => write!(f, "file is {len} bytes, too short for a zone"),
            Self::BadMagic { got } => write!(f, "not a CoD Online zone (magic {got:02x?})"),
            Self::BadVersion { got } => {
                write!(
                    f,
                    "zone version {got:#x}, expected {ZONE_VERSION:#x} (1.1.1.13)"
                )
            }
            Self::KeyUnwrap => f.write_str("the zone key does not open this file"),
            Self::NotBlockAligned { len } => {
                write!(f, "signed body is {len} bytes, not 0x2000-aligned")
            }
            Self::BadInnerHeader => f.write_str("decrypted header is not IWffs100"),
            Self::HeaderHash => f.write_str("header section table hash mismatch"),
            Self::BlockHash { block } => write!(f, "block {block} hash mismatch"),
            Self::Inflate(e) => write!(f, "zlib: {e}"),
            Self::TrailingBytes { len } => write!(f, "{len} bytes after the zlib stream"),
        }
    }
}

impl std::error::Error for ZoneFileError {}

pub fn parse_header(bytes: &[u8]) -> Result<FileHeader, ZoneFileError> {
    if bytes.len() < BODY_OFFSET {
        return Err(ZoneFileError::TooShort { len: bytes.len() });
    }
    let mut magic = [0u8; 8];
    magic.copy_from_slice(&bytes[..8]);
    let signing = match &magic {
        m if m == MAGIC_SIGNED => Signing::Signed,
        m if m == MAGIC_UNSIGNED => Signing::Unsigned,
        _ => return Err(ZoneFileError::BadMagic { got: magic }),
    };
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let version = u32_at(8);
    if version != ZONE_VERSION {
        return Err(ZoneFileError::BadVersion { got: version });
    }
    Ok(FileHeader {
        signing,
        version,
        flag: bytes[12],
        filetime: [u32_at(13), u32_at(17)],
    })
}

/// True when `bytes` start like a CoD Online 1.1.1.13 zone (cheap; no key).
pub fn is_codol_zone(bytes: &[u8]) -> bool {
    parse_header(bytes).is_ok()
}

/// Options for [`decode_zone`].
#[derive(Clone, Copy, Debug)]
pub struct DecodeOptions {
    /// Check the signed zones' SHA-256 block hashes (a little slower).
    pub verify: bool,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self { verify: true }
    }
}

/// Decrypts and inflates a whole CoD Online zone file into its zone image
/// (the bytes an IW-engine zone loader streams: XFile header, then assets).
pub fn decode_zone(
    bytes: &[u8],
    key: &ZoneKey,
    options: DecodeOptions,
) -> Result<Vec<u8>, ZoneFileError> {
    let header = parse_header(bytes)?;
    let (aes_key, iv) = key.unwrap(&bytes[PREAMBLE_LEN..BODY_OFFSET])?;
    let body = &bytes[BODY_OFFSET..];
    let stream = match header.signing {
        Signing::Unsigned => {
            let mut stream = body.to_vec();
            let n = (UNSIGNED_READ_CHUNK - BODY_OFFSET).min(stream.len());
            crypto::ctr_in_place(&aes_key, iv, &mut stream[..n]);
            stream
        }
        Signing::Signed => signed_stream(body, &aes_key, iv, options.verify)?,
    };
    inflate(&stream, header.signing == Signing::Unsigned)
}

fn signed_stream(
    body: &[u8],
    key: &crypto::Aes192Key,
    iv0: [u8; 16],
    verify: bool,
) -> Result<Vec<u8>, ZoneFileError> {
    use sha2::{Digest, Sha256};
    if !body.len().is_multiple_of(SIGNED_BLOCK_LEN) || body.is_empty() {
        return Err(ZoneFileError::NotBlockAligned { len: body.len() });
    }
    let blocks: Vec<&[u8]> = body
        .as_chunks::<SIGNED_BLOCK_LEN>()
        .0
        .iter()
        .map(|b| &b[..])
        .collect();
    let decrypt = |block: &[u8], iv: &[u8]| {
        let mut out = block.to_vec();
        crypto::ctr_in_place(key, iv[..16].try_into().unwrap(), &mut out);
        out
    };
    let header = decrypt(blocks[0], &iv0);
    if &header[..8] != MAGIC_INNER_HEADER {
        return Err(ZoneFileError::BadInnerHeader);
    }
    if verify && Sha256::digest(&header[HEADER_HASHED]).as_slice() != &header[0x0C..0x2C] {
        return Err(ZoneFileError::HeaderHash);
    }
    let mut out = Vec::with_capacity(body.len());
    let mut section = 0usize;
    let mut iv_table: Vec<u8> = Vec::new();
    let mut slot = 0usize;
    for (i, block) in blocks.iter().enumerate().skip(1) {
        let entry: &[u8] = if slot == 0 {
            let at = SECTION_TABLE + 32 * section;
            header
                .get(at..at + 32)
                .ok_or(ZoneFileError::BlockHash { block: i })?
        } else {
            &iv_table[32 * (slot - 1)..32 * slot]
        };
        let plain = decrypt(block, entry);
        if verify && Sha256::digest(&plain).as_slice() != entry {
            return Err(ZoneFileError::BlockHash { block: i });
        }
        if slot == 0 {
            iv_table = plain;
            slot = 1;
        } else {
            out.extend_from_slice(&plain);
            slot += 1;
            if slot == BLOCKS_PER_SECTION + 1 {
                section += 1;
                slot = 0;
            }
        }
    }
    Ok(out)
}

fn inflate(stream: &[u8], strict_end: bool) -> Result<Vec<u8>, ZoneFileError> {
    let mut decoder = flate2::read::ZlibDecoder::new(stream);
    let mut out = Vec::with_capacity(stream.len() * 3);
    decoder
        .read_to_end(&mut out)
        .map_err(|e| ZoneFileError::Inflate(e.to_string()))?;
    let used = decoder.total_in() as usize;
    // Signed zones are padded to the block size; unsigned ones end with the stream.
    if strict_end && used != stream.len() {
        return Err(ZoneFileError::TrailingBytes {
            len: stream.len() - used,
        });
    }
    Ok(out)
}

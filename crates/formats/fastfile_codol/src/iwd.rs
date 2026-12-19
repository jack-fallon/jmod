//! CoD Online's encrypted `.iwd` packs.
//!
//! The stock packs (`iw_image*`, `iw_model*`, `iw_sound*`, `iw_config*`,
//! `iw_ui_image*`, `iw_adlc*`, and their `localized_*` copies) are ordinary
//! zips whose entry names and entry data are AES-192-CTR encrypted with one
//! IWD key. Unlike the zones, the CTR counter here is incremented as a
//! big-endian 128-bit number. With `archive` = CRC-32 of the pack's file
//! name, each counter starts as four little-endian words:
//!
//! - entry name `i` (in the local and the central header): `0x01010101, archive, i, 0x01010101`;
//! - entry data, in 0x4000-byte chunks from the data start, each chunk
//!   restarting at `file offset of the chunk, archive, 0x01010101, 0x01010101`.
//!
//! Names are NUL-padded. The IWD key itself sits in the exe as a 256-byte
//! RSA-OAEP blob that the zone key opens.
//!
//! Layout learned from the CoD Online offline patch's match server
//! (`online/assets/iwd_crypto.c`, `tests/test_iwd_crypto.py`); this is an
//! independent implementation.

use std::fmt;
use std::io::Read;

use aes::Aes192;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

use crate::ZoneKey;

const MARK: u32 = 0x0101_0101;
const DATA_CHUNK: usize = 0x4000;
/// How far from the zone key to look for the wrapped IWD key.
const IWD_KEY_SEARCH: usize = 0x10000;

/// Pack names the game treats as encrypted (substring of the file name).
const ENCRYPTED_PACKS: &[&str] = &[
    "iw_image",
    "iw_model",
    "iw_config",
    "iw_sound",
    "iw_ui_image",
    "iw_adlc",
];

pub fn is_encrypted_iwd(file_name: &str) -> bool {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    ENCRYPTED_PACKS.iter().any(|p| base.contains(p))
}

#[derive(Clone)]
pub struct IwdKey([u8; 24]);

impl fmt::Debug for IwdKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IwdKey(..)")
    }
}

impl IwdKey {
    pub const fn from_bytes(bytes: [u8; 24]) -> Self {
        Self(bytes)
    }

    /// Finds the wrapped IWD key in the exe: a 16-byte-aligned 256-byte blob
    /// near the zone key that the zone key opens to exactly 24 bytes.
    pub fn find_in_exe(exe: &[u8], zone_key: &ZoneKey) -> Option<Self> {
        let centre = zone_key.found_at & !15;
        let from = centre.saturating_sub(IWD_KEY_SEARCH);
        let to = (centre + IWD_KEY_SEARCH).min(exe.len().saturating_sub(256));
        // Nearest first: the blob is a few KB from the key in 1.1.1.13.
        let mut offsets: Vec<usize> = (from..=to).step_by(16).collect();
        offsets.sort_by_key(|&o| o.abs_diff(centre));
        offsets.into_iter().find_map(|at| {
            let message = zone_key.oaep_decrypt(&exe[at..at + 256])?;
            (message.len() == 24).then(|| Self(message.try_into().unwrap()))
        })
    }

    fn crypt(&self, counter: [u32; 4], data: &mut [u8]) {
        let cipher = Aes192::new(GenericArray::from_slice(&self.0));
        let mut block = [0u8; 16];
        for (i, word) in counter.iter().enumerate() {
            block[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
        }
        let mut n = u128::from_be_bytes(block);
        for chunk in data.chunks_mut(16) {
            let mut stream = GenericArray::from(n.to_be_bytes());
            cipher.encrypt_block(&mut stream);
            for (b, k) in chunk.iter_mut().zip(stream) {
                *b ^= k;
            }
            n = n.wrapping_add(1);
        }
    }

    pub fn crypt_name(&self, archive: u32, index: u32, data: &mut [u8]) {
        self.crypt([MARK, archive, index, MARK], data);
    }

    /// `data` starts at file offset `offset`, a chunk boundary of its entry.
    pub fn crypt_data(&self, archive: u32, offset: u32, data: &mut [u8]) {
        for (i, chunk) in data.chunks_mut(DATA_CHUNK).enumerate() {
            let at = offset.wrapping_add((i * DATA_CHUNK) as u32);
            self.crypt([at, archive, MARK, MARK], chunk);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IwdError {
    NotAZip,
    Entry { index: usize },
    Inflate { name: String },
    Crc { name: String },
}

impl fmt::Display for IwdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAZip => f.write_str("no zip end-of-directory record"),
            Self::Entry { index } => write!(f, "entry {index} is outside the file"),
            Self::Inflate { name } => write!(f, "{name}: bad deflate data"),
            Self::Crc { name } => write!(f, "{name}: CRC mismatch"),
        }
    }
}

impl std::error::Error for IwdError {}

/// One entry of a pack, before its data is read.
#[derive(Clone, Debug)]
pub struct IwdEntry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub compressed_size: u32,
    pub size: u32,
    pub local_offset: u32,
    index: u32,
}

/// An opened pack: its bytes, its entries and how to decrypt them.
pub struct Iwd<'a> {
    bytes: &'a [u8],
    archive: u32,
    key: Option<IwdKey>,
    pub entries: Vec<IwdEntry>,
}

impl<'a> Iwd<'a> {
    /// Opens `bytes`, a pack named `file_name` (the name decides whether it is
    /// encrypted and is part of its counter). `key` is needed for an
    /// encrypted pack; a plain one ignores it.
    pub fn open(bytes: &'a [u8], file_name: &str, key: Option<&IwdKey>) -> Result<Self, IwdError> {
        let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
        let key = if is_encrypted_iwd(base) {
            key.cloned()
        } else {
            None
        };
        let archive = crc32(base.as_bytes());
        let u16_at = |o: usize| {
            bytes
                .get(o..o + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let u32_at = |o: usize| {
            bytes
                .get(o..o + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        };
        let eocd = (0..bytes.len().saturating_sub(21))
            .rev()
            .take(0x10000 + 22)
            .find(|&o| bytes[o..].starts_with(b"PK\x05\x06"))
            .ok_or(IwdError::NotAZip)?;
        let count = u16_at(eocd + 10).ok_or(IwdError::NotAZip)? as usize;
        let mut at = u32_at(eocd + 16).ok_or(IwdError::NotAZip)? as usize;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let bad = || IwdError::Entry { index };
            if bytes.get(at..at + 4) != Some(b"PK\x01\x02") {
                return Err(bad());
            }
            let name_len = u16_at(at + 28).ok_or_else(bad)? as usize;
            let extra = u16_at(at + 30).ok_or_else(bad)? as usize;
            let comment = u16_at(at + 32).ok_or_else(bad)? as usize;
            let mut name = bytes
                .get(at + 46..at + 46 + name_len)
                .ok_or_else(bad)?
                .to_vec();
            if let Some(key) = &key {
                key.crypt_name(archive, index as u32, &mut name);
            }
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            entries.push(IwdEntry {
                name: String::from_utf8_lossy(&name[..end]).into_owned(),
                method: u16_at(at + 10).ok_or_else(bad)?,
                crc: u32_at(at + 16).ok_or_else(bad)?,
                compressed_size: u32_at(at + 20).ok_or_else(bad)?,
                size: u32_at(at + 24).ok_or_else(bad)?,
                local_offset: u32_at(at + 42).ok_or_else(bad)?,
                index: index as u32,
            });
            at += 46 + name_len + extra + comment;
        }
        Ok(Self {
            bytes,
            archive,
            key,
            entries,
        })
    }

    pub fn is_encrypted(&self) -> bool {
        self.key.is_some()
    }

    /// Reads, decrypts, inflates and CRC-checks one entry.
    pub fn read(&self, entry: &IwdEntry) -> Result<Vec<u8>, IwdError> {
        let bad = || IwdError::Entry {
            index: entry.index as usize,
        };
        let local = entry.local_offset as usize;
        let field = |o: usize| {
            self.bytes
                .get(local + o..local + o + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
        };
        if self.bytes.get(local..local + 4) != Some(b"PK\x03\x04") {
            return Err(bad());
        }
        let start = local + 30 + field(26).ok_or_else(bad)? + field(28).ok_or_else(bad)?;
        let mut data = self
            .bytes
            .get(start..start + entry.compressed_size as usize)
            .ok_or_else(bad)?
            .to_vec();
        if let Some(key) = &self.key {
            key.crypt_data(self.archive, start as u32, &mut data);
        }
        finish_entry(entry, data)
    }
}

/// A pack's directory, read from the file without loading the rest: for
/// packs too large to hold in memory (CoD Online's are 7 GB together).
/// Entries are then read one at a time with [`IwdDirectory::read_entry`].
#[derive(Clone, Debug)]
pub struct IwdDirectory {
    archive: u32,
    key: Option<IwdKey>,
    pub entries: Vec<IwdEntry>,
}

impl IwdDirectory {
    /// Reads the directory of the pack `file` named `file_name` (the name
    /// decides whether it is encrypted, as for [`Iwd::open`]).
    pub fn read<R: std::io::Read + std::io::Seek>(
        file: &mut R,
        file_name: &str,
        key: Option<&IwdKey>,
    ) -> std::io::Result<Self> {
        use std::io::SeekFrom;
        let len = file.seek(SeekFrom::End(0))?;
        let window = len.min(0x10000 + 22);
        let tail_start = len - window;
        file.seek(SeekFrom::Start(tail_start))?;
        let mut tail = vec![0u8; window as usize];
        file.read_exact(&mut tail)?;
        let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, IwdError::NotAZip);
        let eocd = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&o| tail[o..].starts_with(b"PK\x05\x06"))
            .ok_or_else(bad)?;
        let dir_size = u32::from_le_bytes(tail[eocd + 12..eocd + 16].try_into().unwrap()) as u64;
        let dir_at = u32::from_le_bytes(tail[eocd + 16..eocd + 20].try_into().unwrap()) as u64;
        if dir_at + dir_size > len {
            return Err(bad());
        }
        // A buffer laid out like the file from the directory on: the
        // directory, then the end record `Iwd::open` looks for.
        file.seek(SeekFrom::Start(dir_at))?;
        let mut dir = vec![0u8; (len - dir_at) as usize];
        file.read_exact(&mut dir)?;
        let mut shifted = dir.clone();
        let eocd_in_dir = (tail_start + eocd as u64 - dir_at) as usize;
        shifted[eocd_in_dir + 16..eocd_in_dir + 20].copy_from_slice(&0u32.to_le_bytes());
        let opened = Iwd::open(&shifted, file_name, key)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        Ok(Self {
            archive: opened.archive,
            key: opened.key,
            entries: opened.entries,
        })
    }

    pub fn is_encrypted(&self) -> bool {
        self.key.is_some()
    }

    /// Reads, decrypts, inflates and CRC-checks one entry of the pack this
    /// directory was read from.
    pub fn read_entry<R: std::io::Read + std::io::Seek>(
        &self,
        file: &mut R,
        entry: &IwdEntry,
    ) -> Result<Vec<u8>, IwdError> {
        use std::io::SeekFrom;
        let bad = || IwdError::Entry {
            index: entry.index as usize,
        };
        let local = u64::from(entry.local_offset);
        let mut header = [0u8; 30];
        file.seek(SeekFrom::Start(local)).map_err(|_| bad())?;
        file.read_exact(&mut header).map_err(|_| bad())?;
        if &header[..4] != b"PK\x03\x04" {
            return Err(bad());
        }
        let skip = u64::from(u16::from_le_bytes([header[26], header[27]]))
            + u64::from(u16::from_le_bytes([header[28], header[29]]));
        let start = local + 30 + skip;
        let mut data = vec![0u8; entry.compressed_size as usize];
        file.seek(SeekFrom::Start(start)).map_err(|_| bad())?;
        file.read_exact(&mut data).map_err(|_| bad())?;
        if let Some(key) = &self.key {
            key.crypt_data(self.archive, start as u32, &mut data);
        }
        finish_entry(entry, data)
    }
}

fn finish_entry(entry: &IwdEntry, data: Vec<u8>) -> Result<Vec<u8>, IwdError> {
    let data = match entry.method {
        0 => data,
        8 => {
            let mut out = Vec::with_capacity(entry.size as usize);
            flate2::read::DeflateDecoder::new(&data[..])
                .read_to_end(&mut out)
                .map_err(|_| IwdError::Inflate {
                    name: entry.name.clone(),
                })?;
            out
        }
        _ => {
            return Err(IwdError::Inflate {
                name: entry.name.clone(),
            });
        }
    };
    if crc32(&data) != entry.crc {
        return Err(IwdError::Crc {
            name: entry.name.clone(),
        });
    }
    Ok(data)
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    // Vectors from the offline patch's IWD cipher tests (key = 0..24, data = 0..64).
    #[test]
    fn name_cipher_vector() {
        let key = IwdKey(core::array::from_fn(|i| i as u8));
        let mut data: Vec<u8> = (0..64).collect();
        key.crypt_name(0x1234_5678, 7, &mut data);
        assert_eq!(
            hex(&data),
            "a2b11e001924626137064431326abe4f02dd9b1afb2cd7fcbcff0399b431c721\
             148ee8b58ee4e3d979a0351d5d0664d295750c607e5c4a42cf2e10d46ceb8cdb"
        );
    }

    #[test]
    fn data_cipher_vector() {
        let key = IwdKey(core::array::from_fn(|i| i as u8));
        let mut data: Vec<u8> = (0..64).collect();
        key.crypt_data(0x1234_5678, 0x4001, &mut data);
        assert_eq!(
            hex(&data),
            "89780b9e2710e33e2233d2da15aeda970aa79e402cc74474c1a86ae096a2c9c2\
             0bc82766e7986d3f4c1923a491f0a3f165ba39b34685d3dd215879fddbaaf093"
        );
    }

    #[test]
    fn encrypted_pack_names() {
        assert!(is_encrypted_iwd("main/iw_model_00.iwd"));
        assert!(is_encrypted_iwd("localized_chinese_iw_sound_00.iwd"));
        assert!(!is_encrypted_iwd("/iw_model_directory/custom.iwd"));
        assert!(!is_encrypted_iwd("sh1x_svr_scripts.iwd"));
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}

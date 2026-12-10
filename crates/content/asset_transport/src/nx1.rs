use std::path::Path;
use std::{io::Read, io::Seek};

use fastfile_nx1::{
    AuthenticatedDataChunks, FILE_PREAMBLE_LEN, FileHeader, RootAssetTable, RootTableError,
    STREAM_FILE_ENTRY_LEN, Signing, StreamFileEntry, XFILE_HEADER_LEN, ZoneHeader,
    parse_file_header, parse_root_asset_table, parse_zone_header, stream_file_entries,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nx1Authentication {
    Unsigned,
    SignedFramingUnverified,
}

#[derive(Debug)]
pub enum Nx1OpenError {
    Io(std::io::Error),
    Header(fastfile_nx1::FileHeaderError),
    Inflate(String),
    Truncated,
    InvalidStreamRange {
        index: usize,
        start: u32,
        end: u32,
        len: usize,
    },
    StreamIndex {
        index: usize,
        count: usize,
    },
    MissingSourcePath,
    ArenaBudget {
        required: u64,
        budget: usize,
    },
    ArenaAllocation(std::collections::TryReserveError),
    AtPath {
        path: std::path::PathBuf,
        source: Box<Nx1OpenError>,
    },
}

impl std::fmt::Display for Nx1OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "reading NX1 zone: {error}"),
            Self::Header(error) => write!(f, "bad NX1 fastfile header: {error:?}"),
            Self::Inflate(error) => write!(f, "NX1 inflate failed: {error}"),
            Self::Truncated => write!(f, "inflated NX1 zone is shorter than its XFile header"),
            Self::InvalidStreamRange {
                index,
                start,
                end,
                len,
            } => write!(
                f,
                "NX1 stream {index} range {start:#x}..{end:#x} exceeds the {len:#x}-byte file"
            ),
            Self::StreamIndex { index, count } => {
                write!(f, "NX1 stream index {index} exceeds {count} entries")
            }
            Self::MissingSourcePath => write!(f, "NX1 stream data has no source file path"),
            Self::ArenaBudget { required, budget } => write!(
                f,
                "NX1 arena needs {required} bytes, exceeding the {budget}-byte budget"
            ),
            Self::ArenaAllocation(error) => write!(f, "allocating NX1 arena: {error}"),
            Self::AtPath { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for Nx1OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::ArenaAllocation(error) => Some(error),
            Self::AtPath { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub struct Nx1ZoneImage {
    pub file_header: FileHeader,
    pub authentication: Nx1Authentication,
    pub bytes: Vec<u8>,
    pub stream_files: Vec<StreamFileEntry>,
    source_path: Option<std::path::PathBuf>,
}

/// Six-block Xbox arena. Allocation is fallible and checked against the
/// caller's per-zone budget, including the insert-slot bitmap.
pub struct Nx1ZoneMemory {
    blocks: [Vec<u8>; fastfile_nx1::MAX_XFILE_COUNT],
    insert_map: Vec<u8>,
}

impl Nx1ZoneMemory {
    pub fn for_header(header: &ZoneHeader, budget: usize) -> Result<Self, Nx1OpenError> {
        let insert_bytes = fastfile_nx1::ZoneStream::insert_map_len(header);
        let required = header
            .block_size
            .iter()
            .copied()
            .map(u64::from)
            .sum::<u64>()
            + insert_bytes as u64;
        if required > budget as u64 {
            return Err(Nx1OpenError::ArenaBudget { required, budget });
        }
        let mut blocks = std::array::from_fn(|_| Vec::new());
        for (block, &size) in blocks.iter_mut().zip(&header.block_size) {
            block
                .try_reserve_exact(size as usize)
                .map_err(Nx1OpenError::ArenaAllocation)?;
            block.resize(size as usize, 0);
        }
        let mut insert_map = Vec::new();
        insert_map
            .try_reserve_exact(insert_bytes)
            .map_err(Nx1OpenError::ArenaAllocation)?;
        insert_map.resize(insert_bytes, 0);
        Ok(Self { blocks, insert_map })
    }

    pub fn total_bytes(&self) -> usize {
        self.blocks.iter().map(Vec::len).sum::<usize>() + self.insert_map.len()
    }

    pub fn stream<'a>(
        &'a mut self,
        image: &'a [u8],
    ) -> fastfile_nx1::StreamResult<fastfile_nx1::ZoneStream<'a>> {
        fastfile_nx1::ZoneStream::new(
            image,
            self.blocks.each_mut().map(Vec::as_mut_slice),
            &mut self.insert_map,
        )
    }
}

pub trait Nx1StreamSource {
    fn stream_file(&self, index: usize) -> Option<StreamFileEntry>;
    fn inflate_stream_file(&self, index: usize) -> Result<Vec<u8>, Nx1OpenError>;
}

pub struct Nx1StreamIndex {
    stream_files: Vec<StreamFileEntry>,
    source_path: std::path::PathBuf,
}

impl Nx1StreamSource for Nx1ZoneImage {
    fn stream_file(&self, index: usize) -> Option<StreamFileEntry> {
        self.stream_files.get(index).copied()
    }
    fn inflate_stream_file(&self, index: usize) -> Result<Vec<u8>, Nx1OpenError> {
        Nx1ZoneImage::inflate_stream_file(self, index)
    }
}

impl Nx1StreamSource for Nx1StreamIndex {
    fn stream_file(&self, index: usize) -> Option<StreamFileEntry> {
        self.stream_files.get(index).copied()
    }
    fn inflate_stream_file(&self, index: usize) -> Result<Vec<u8>, Nx1OpenError> {
        let entry = self.stream_file(index).ok_or(Nx1OpenError::StreamIndex {
            index,
            count: self.stream_files.len(),
        })?;
        if entry.is_empty() {
            return Ok(Vec::new());
        }
        if entry.compressed_len() > 16 * 1024 * 1024 {
            return Err(Nx1OpenError::Truncated);
        }
        let mut file = std::fs::File::open(&self.source_path).map_err(Nx1OpenError::Io)?;
        file.seek(std::io::SeekFrom::Start(entry.start as u64))
            .map_err(Nx1OpenError::Io)?;
        let mut compressed = vec![0; entry.compressed_len()];
        file.read_exact(&mut compressed).map_err(Nx1OpenError::Io)?;
        let mut decoder = flate2::Decompress::new(true);
        let mut output = Vec::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let before = (decoder.total_in(), decoder.total_out());
            let status = decoder
                .decompress(
                    &compressed[before.0 as usize..],
                    &mut buffer,
                    flate2::FlushDecompress::None,
                )
                .map_err(|error| Nx1OpenError::Inflate(error.to_string()))?;
            let written = (decoder.total_out() - before.1) as usize;
            if output.len() + written > 16 * 1024 * 1024 {
                return Err(Nx1OpenError::Truncated);
            }
            output.extend_from_slice(&buffer[..written]);
            if status == flate2::Status::StreamEnd {
                return Ok(output);
            }
            if before == (decoder.total_in(), decoder.total_out()) {
                return Err(Nx1OpenError::Inflate("truncated zlib stream".into()));
            }
        }
    }
}

pub fn open_nx1_stream_index(path: impl AsRef<Path>) -> Result<Nx1StreamIndex, Nx1OpenError> {
    let path = path.as_ref();
    let mut file = std::fs::File::open(path).map_err(Nx1OpenError::Io)?;
    let length = file.metadata().map_err(Nx1OpenError::Io)?.len();
    let mut prefix = vec![0u8; FILE_PREAMBLE_LEN];
    file.read_exact(&mut prefix).map_err(Nx1OpenError::Io)?;
    let count = u32::from_be_bytes(prefix[26..30].try_into().unwrap()) as usize;
    if count
        .checked_mul(std::mem::size_of::<StreamFileEntry>())
        .is_none_or(|bytes| bytes > 1024 * 1024)
    {
        return Err(Nx1OpenError::Truncated);
    }
    let needed = count
        .checked_mul(STREAM_FILE_ENTRY_LEN)
        .and_then(|bytes| bytes.checked_add(FILE_PREAMBLE_LEN + 8))
        .filter(|bytes| *bytes <= 1024 * 1024 && *bytes as u64 <= length)
        .ok_or(Nx1OpenError::Truncated)?;
    prefix.resize(needed, 0);
    file.read_exact(&mut prefix[FILE_PREAMBLE_LEN..])
        .map_err(Nx1OpenError::Io)?;
    let header = parse_file_header(&prefix).map_err(Nx1OpenError::Header)?;
    let stream_files = stream_file_entries(&prefix, header).collect::<Vec<_>>();
    for (index, entry) in stream_files.iter().enumerate() {
        if entry.start > entry.end || entry.end as u64 > length {
            return Err(Nx1OpenError::InvalidStreamRange {
                index,
                start: entry.start,
                end: entry.end,
                len: usize::try_from(length).unwrap_or(usize::MAX),
            });
        }
    }
    Ok(Nx1StreamIndex {
        stream_files,
        source_path: path.to_owned(),
    })
}

impl Nx1ZoneImage {
    pub fn header(&self) -> Result<ZoneHeader, Nx1OpenError> {
        parse_zone_header(&self.bytes).map_err(|_| Nx1OpenError::Truncated)
    }

    pub fn root_table(&self) -> Result<RootAssetTable<'_>, RootTableError> {
        parse_root_asset_table(&self.bytes)
    }

    pub fn inflate_stream_file(&self, index: usize) -> Result<Vec<u8>, Nx1OpenError> {
        let entry = *self
            .stream_files
            .get(index)
            .ok_or(Nx1OpenError::StreamIndex {
                index,
                count: self.stream_files.len(),
            })?;
        if entry.is_empty() {
            return Ok(Vec::new());
        }
        let path = self
            .source_path
            .as_ref()
            .ok_or(Nx1OpenError::MissingSourcePath)?;
        let mut file = std::fs::File::open(path).map_err(Nx1OpenError::Io)?;
        file.seek(std::io::SeekFrom::Start(entry.start as u64))
            .map_err(Nx1OpenError::Io)?;
        let mut compressed = vec![0; entry.compressed_len()];
        file.read_exact(&mut compressed).map_err(Nx1OpenError::Io)?;
        inflate_chunks(std::iter::once(compressed.as_slice()))
    }
}

pub fn open_nx1_zone(path: impl AsRef<Path>) -> Result<Nx1ZoneImage, Nx1OpenError> {
    let path = path.as_ref();
    let result = std::fs::read(path)
        .map_err(Nx1OpenError::Io)
        .and_then(|bytes| parse_nx1_zone_image(&bytes))
        .map(|mut image| {
            image.source_path = Some(path.to_owned());
            image
        });
    result.map_err(|source| Nx1OpenError::AtPath {
        path: path.to_owned(),
        source: Box::new(source),
    })
}

pub fn parse_nx1_zone_image(bytes: &[u8]) -> Result<Nx1ZoneImage, Nx1OpenError> {
    let file_header = parse_file_header(bytes).map_err(Nx1OpenError::Header)?;
    let stream_files = stream_file_entries(bytes, file_header).collect::<Vec<_>>();
    for (index, entry) in stream_files.iter().enumerate() {
        if entry.start > entry.end || entry.end as usize > bytes.len() {
            return Err(Nx1OpenError::InvalidStreamRange {
                index,
                start: entry.start,
                end: entry.end,
                len: bytes.len(),
            });
        }
    }
    let (image, authentication) = match file_header.signing {
        Signing::Unsigned => (
            inflate_chunks(std::iter::once(&bytes[file_header.payload_offset..]))?,
            Nx1Authentication::Unsigned,
        ),
        Signing::Signed => (
            inflate_chunks(AuthenticatedDataChunks::new(bytes, file_header))?,
            Nx1Authentication::SignedFramingUnverified,
        ),
    };
    if image.len() < XFILE_HEADER_LEN {
        return Err(Nx1OpenError::Truncated);
    }
    parse_zone_header(&image).map_err(|_| Nx1OpenError::Truncated)?;
    Ok(Nx1ZoneImage {
        file_header,
        authentication,
        bytes: image,
        stream_files,
        source_path: None,
    })
}

fn inflate_chunks<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> Result<Vec<u8>, Nx1OpenError> {
    let mut decoder = flate2::Decompress::new(true);
    let mut out = Vec::new();
    for chunk in chunks {
        let mut consumed = 0usize;
        while consumed < chunk.len() {
            out.reserve((out.len() / 2).max(1024 * 1024));
            let before = (decoder.total_in(), decoder.total_out());
            let status = decoder
                .decompress_vec(&chunk[consumed..], &mut out, flate2::FlushDecompress::None)
                .map_err(|error| Nx1OpenError::Inflate(error.to_string()))?;
            consumed += (decoder.total_in() - before.0) as usize;
            if status == flate2::Status::StreamEnd {
                return Ok(out);
            }
            if before == (decoder.total_in(), decoder.total_out()) {
                return Err(Nx1OpenError::Inflate("truncated zlib stream".into()));
            }
        }
    }
    Err(Nx1OpenError::Inflate("truncated zlib stream".into()))
}

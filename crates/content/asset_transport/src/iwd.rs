use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

#[derive(Clone, Debug)]
pub struct IwdFile {
    archive: PathBuf,
    entry: String,
    crc32: u32,
    size: u64,
    /// A CoD Online encrypted pack: its directory and this entry's place in it.
    codol: Option<(Arc<fastfile_codol::IwdDirectory>, usize)>,
}

impl IwdFile {
    pub fn entry(&self) -> &str {
        &self.entry
    }

    pub fn crc32(&self) -> u32 {
        self.crc32
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        ENTRY_PAYLOAD_READS.fetch_add(1, Ordering::Relaxed);
        read_indexed_entry(self, None)
    }

    /// Inflate at most `limit` bytes of the entry.
    ///
    /// A header is a fixed prefix, and deflate stops where the reader stops:
    /// asking whether an image is a cubemap costs the first block of it, not
    /// the megabyte behind it.
    pub fn read_header(&self, limit: usize) -> Result<Vec<u8>, String> {
        ENTRY_HEADER_READS.fetch_add(1, Ordering::Relaxed);
        read_indexed_entry(self, Some(limit))
    }
}

#[derive(Debug, Default)]
pub struct IwdIndex {
    images: HashMap<String, Vec<IwdFile>>,
    archives: usize,
}

fn index_cache() -> &'static RwLock<HashMap<PathBuf, Arc<IwdIndex>>> {
    static CACHE: OnceLock<RwLock<HashMap<PathBuf, Arc<IwdIndex>>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

type IndexBuild = Arc<OnceLock<Result<Arc<IwdIndex>, String>>>;

fn index_builds() -> &'static Mutex<HashMap<PathBuf, IndexBuild>> {
    static BUILDS: OnceLock<Mutex<HashMap<PathBuf, IndexBuild>>> = OnceLock::new();
    BUILDS.get_or_init(|| Mutex::new(HashMap::new()))
}

impl IwdIndex {
    pub fn open(directory: &Path) -> Result<Arc<Self>, String> {
        let key = directory.to_path_buf();
        if let Some(hit) = index_cache()
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return Ok(Arc::clone(hit));
        }

        let slot = {
            let mut builds = index_builds()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(builds.entry(key.clone()).or_default())
        };

        let built = slot
            .get_or_init(|| Self::open_uncached(directory).map(Arc::new))
            .clone();
        {
            let mut builds = index_builds()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if builds
                .get(&key)
                .is_some_and(|live| Arc::ptr_eq(live, &slot))
            {
                builds.remove(&key);
            }
        }
        let built = built?;
        let mut cache = index_cache()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(Arc::clone(
            cache.entry(key).or_insert_with(|| Arc::clone(&built)),
        ))
    }

    pub fn is_cached(directory: &Path) -> bool {
        index_cache()
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(directory)
    }

    pub fn archive_count(&self) -> usize {
        self.archives
    }

    pub fn image_candidates(&self, name: &str) -> Option<&[IwdFile]> {
        self.images
            .get(&name.to_ascii_lowercase())
            .map(Vec::as_slice)
    }

    fn open_uncached(directory: &Path) -> Result<Self, String> {
        let archives = iwd_archives_in(directory).map_err(|error| {
            format!("cannot read IWD directory {}: {error}", directory.display())
        })?;

        type IndexedArchive = (usize, Result<Vec<(String, IwdFile)>, String>);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done: Mutex<Vec<IndexedArchive>> = Mutex::new(Vec::with_capacity(archives.len()));
        let lanes = archives.len().min(index_lane_width());
        std::thread::scope(|scope| {
            for _ in 0..lanes {
                scope.spawn(|| {
                    loop {
                        let slot = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = archives.get(slot) else {
                            return;
                        };
                        let indexed = index_image_entries(path);
                        done.lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .push((slot, indexed));
                    }
                });
            }
        });
        let mut done = done
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        done.sort_by_key(|(slot, _)| *slot);
        let per_archive = done
            .into_iter()
            .map(|(_, indexed)| indexed)
            .collect::<Result<Vec<_>, String>>()?;

        let mut images: HashMap<String, Vec<IwdFile>> = HashMap::new();
        for entries in per_archive {
            for (name, file) in entries {
                images.entry(name).or_default().push(file);
            }
        }
        Ok(Self {
            images,
            archives: archives.len(),
        })
    }
}

/// macOS writes an AppleDouble `._<name>` beside every file it copies onto
/// exFAT, FAT or a network share. `._iw_00.iwd` is not a zip, and one of them
/// in `main/` would fail the whole index.
fn is_iwd_archive(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("iwd"))
        && !path
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"._"))
}

/// The IWDs in `directory`, sorted. For a game's `main/` this also takes the
/// IWD each usermap ships beside its zone (`usermaps/<map>/<map>.iwd`), after
/// the game's own so retail files keep their place.
fn iwd_archives_in(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    let iwds_in = |dir: &Path| -> std::io::Result<Vec<PathBuf>> {
        let mut found = std::fs::read_dir(dir)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| is_iwd_archive(path))
            .collect::<Vec<_>>();
        found.sort();
        Ok(found)
    };
    let mut archives = iwds_in(directory)?;
    let is_main = directory
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("main"));
    if let Some(usermaps) = directory.parent().map(|game| game.join("usermaps"))
        && is_main
        && let Ok(entries) = std::fs::read_dir(&usermaps)
    {
        let mut maps = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        maps.sort();
        // Only maps jmod reads: MW2 and IW4x maps, and COD4 and WaW maps,
        // whose IWI v6 images decode too.
        let readable = |map: &Path| {
            map.file_name()
                .map(|name| map.join(name).with_extension("ff"))
                .is_some_and(|zone| {
                    matches!(
                        crate::discover::zone_game_for_path(&zone),
                        Some(crate::ZoneGame::Iw4 | crate::ZoneGame::Iw3 | crate::ZoneGame::T4)
                    )
                })
        };
        for map in maps.into_iter().filter(|map| readable(map)) {
            archives.extend(iwds_in(&map).unwrap_or_default());
        }
    }
    Ok(archives)
}

fn index_image_entries(path: &Path) -> Result<Vec<(String, IwdFile)>, String> {
    if let Some(entries) = codol_image_entries(path) {
        return entries;
    }
    let listed = match central_directory(path) {
        Some(listed) => listed,
        None => central_directory_via_zip(path)?,
    };
    let mut entries = Vec::new();
    for (exact, crc32, size) in listed {
        let normalized = exact.replace('\\', "/");
        let Some(name) = normalized
            .strip_prefix("images/")
            .and_then(|name| name.strip_suffix(".iwi"))
        else {
            continue;
        };
        if name.is_empty() || name.contains('/') {
            continue;
        }
        entries.push((
            name.to_ascii_lowercase(),
            IwdFile {
                archive: path.to_path_buf(),
                entry: exact,
                crc32,
                size,
                codol: None,
            },
        ));
    }
    Ok(entries)
}

/// Every entry's name, CRC and uncompressed size, read straight from the
/// archive's central directory in one read. Opening entries one by one seeks
/// to each local header, which on a game's archives is tens of thousands of
/// scattered reads. `None` for anything this does not parse (ZIP64, a
/// comment longer than the search window); the zip crate takes those.
fn central_directory(path: &Path) -> Option<Vec<(String, u32, u64)>> {
    use std::io::{Seek, SeekFrom};
    const EOCD: u32 = 0x0605_4b50;
    const ENTRY: u32 = 0x0201_4b50;
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.seek(SeekFrom::End(0)).ok()?;
    let window = len.min(22 + 0xFFFF);
    file.seek(SeekFrom::Start(len - window)).ok()?;
    let mut tail = vec![0u8; window as usize];
    file.read_exact(&mut tail).ok()?;
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let eocd = (0..=tail.len().checked_sub(22)?)
        .rev()
        .find(|&o| u32_at(&tail, o) == EOCD)?;
    let count = u16_at(&tail, eocd + 10) as usize;
    let size = u32_at(&tail, eocd + 12) as u64;
    let offset = u32_at(&tail, eocd + 16) as u64;
    if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF || offset + size > len {
        return None;
    }
    let mut dir = vec![0u8; size as usize];
    file.seek(SeekFrom::Start(offset)).ok()?;
    file.read_exact(&mut dir).ok()?;
    let mut entries = Vec::with_capacity(count);
    let mut at = 0usize;
    for _ in 0..count {
        if at + 46 > dir.len() || u32_at(&dir, at) != ENTRY {
            return None;
        }
        let crc = u32_at(&dir, at + 16);
        let uncompressed = u32_at(&dir, at + 24) as u64;
        let name_len = u16_at(&dir, at + 28) as usize;
        let extra_len = u16_at(&dir, at + 30) as usize;
        let comment_len = u16_at(&dir, at + 32) as usize;
        let name = dir.get(at + 46..at + 46 + name_len)?;
        entries.push((
            String::from_utf8_lossy(name).into_owned(),
            crc,
            uncompressed,
        ));
        at += 46 + name_len + extra_len + comment_len;
    }
    Some(entries)
}

fn central_directory_via_zip(path: &Path) -> Result<Vec<(String, u32, u64)>, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|error| format!("cannot index {}: {error}", path.display()))?;
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        entries.push((entry.name().to_owned(), entry.crc32(), entry.size()));
    }
    Ok(entries)
}

type OpenArchive = zip::ZipArchive<std::io::BufReader<std::fs::File>>;

static PARKED: OnceLock<Mutex<HashMap<PathBuf, Vec<OpenArchive>>>> = OnceLock::new();

const PARKED_LIMIT: usize = 256;

static PARKED_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn index_lane_width() -> usize {
    static WIDTH: OnceLock<usize> = OnceLock::new();
    *WIDTH.get_or_init(|| {
        std::env::var("JMOD_IWD_INDEX_LANES")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|lanes| *lanes > 0)
            .unwrap_or(4)
    })
}

fn parked() -> &'static Mutex<HashMap<PathBuf, Vec<OpenArchive>>> {
    PARKED.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ArchiveLease {
    path: PathBuf,
    archive: Option<OpenArchive>,
}

impl ArchiveLease {
    fn take(path: &Path) -> Result<Self, String> {
        let parked = parked()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_mut(path)
            .and_then(Vec::pop);
        if let Some(archive) = parked {
            PARKED_N.fetch_sub(1, Ordering::Relaxed);
            return Ok(Self {
                path: path.to_path_buf(),
                archive: Some(archive),
            });
        }
        let opened_at = std::time::Instant::now();
        let disk = std::fs::File::open(path)
            .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
        let archive = zip::ZipArchive::new(std::io::BufReader::new(disk))
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        IWD_DIRECTORY_NS.fetch_add(opened_at.elapsed().as_nanos() as u64, Ordering::Relaxed);
        IWD_DIRECTORY_OPENS.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            path: path.to_path_buf(),
            archive: Some(archive),
        })
    }
}

impl Drop for ArchiveLease {
    fn drop(&mut self) {
        let Some(archive) = self.archive.take() else {
            return;
        };

        if PARKED_N.fetch_add(1, Ordering::Relaxed) >= PARKED_LIMIT {
            PARKED_N.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        parked()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(self.path.clone())
            .or_default()
            .push(archive);
    }
}

static ENTRY_PAYLOAD_READS: AtomicU64 = AtomicU64::new(0);
static ENTRY_HEADER_READS: AtomicU64 = AtomicU64::new(0);

static IWD_DIRECTORY_NS: AtomicU64 = AtomicU64::new(0);
static IWD_DIRECTORY_OPENS: AtomicU64 = AtomicU64::new(0);
static IWD_INFLATE_NS: AtomicU64 = AtomicU64::new(0);

fn read_indexed_entry(file: &IwdFile, limit: Option<usize>) -> Result<Vec<u8>, String> {
    if let Some((dir, index)) = &file.codol {
        let mut disk = std::fs::File::open(&file.archive)
            .map_err(|error| format!("cannot open {}: {error}", file.archive.display()))?;
        let mut bytes = dir
            .read_entry(&mut disk, &dir.entries[*index])
            .map_err(|error| format!("{} in {}: {error}", file.entry, file.archive.display()))?;
        if let Some(limit) = limit {
            bytes.truncate(limit);
        }
        return Ok(bytes);
    }
    read_pooled_entry(&file.archive, &file.entry, limit)
}

/// The directory of a CoD Online encrypted pack, read with the keys from
/// its install's client. `None` for any other pack.
fn codol_directory(path: &Path) -> Option<Result<Arc<fastfile_codol::IwdDirectory>, String>> {
    let file_name = path.file_name()?.to_str()?;
    if !fastfile_codol::is_encrypted_iwd(file_name) {
        return None;
    }
    let root = crate::codol::install_root_for(path)?;
    Some((|| {
        let keys = crate::codol::keys_for_install(&root)?;
        let mut disk = std::fs::File::open(path)
            .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
        let dir = fastfile_codol::IwdDirectory::read(&mut disk, file_name, keys.iwd.as_ref())
            .map_err(|error| format!("cannot index {}: {error}", path.display()))?;
        Ok(Arc::new(dir))
    })())
}

/// A CoD Online encrypted pack's image entries, read with the keys from
/// its install's client. `None` for any other pack.
fn codol_image_entries(path: &Path) -> Option<Result<Vec<(String, IwdFile)>, String>> {
    let dir = codol_directory(path)?;
    Some((|| {
        let dir = dir?;
        let mut entries = Vec::new();
        for (index, entry) in dir.entries.iter().enumerate() {
            let normalized = entry.name.replace('\\', "/");
            let Some(name) = normalized
                .strip_prefix("images/")
                .and_then(|name| name.strip_suffix(".iwi"))
            else {
                continue;
            };
            if name.is_empty() || name.contains('/') {
                continue;
            }
            entries.push((
                name.to_ascii_lowercase(),
                IwdFile {
                    archive: path.to_path_buf(),
                    entry: entry.name.clone(),
                    crc32: entry.crc,
                    size: u64::from(entry.size),
                    codol: Some((Arc::clone(&dir), index)),
                },
            ));
        }
        Ok(entries)
    })())
}

fn read_pooled_entry(
    archive_path: &Path,
    entry_name: &str,
    limit: Option<usize>,
) -> Result<Vec<u8>, String> {
    let mut lease = ArchiveLease::take(archive_path)?;
    let archive = lease
        .archive
        .as_mut()
        .expect("lease holds its reader until drop");
    let inflate_at = std::time::Instant::now();
    let mut entry = archive.by_name(entry_name).map_err(|error| {
        format!("cannot open IWD entry {entry_name} in {archive_path:?}: {error}")
    })?;
    let bytes = read_entry_bytes(&mut entry, limit).map_err(|error| {
        format!("cannot read IWD entry {entry_name} in {archive_path:?}: {error}")
    })?;
    IWD_INFLATE_NS.fetch_add(inflate_at.elapsed().as_nanos() as u64, Ordering::Relaxed);
    Ok(bytes)
}

fn read_entry_bytes<R: Read>(
    entry: &mut zip::read::ZipFile<'_, R>,
    limit: Option<usize>,
) -> Result<Vec<u8>, String> {
    let size = entry.size();
    // Bound a prefix before converting the archive's u64 size to usize.
    let want = limit.map_or(size, |limit| size.min(limit as u64));
    let capacity = usize::try_from(want)
        .map_err(|_| format!("IWD entry size {want} does not fit in memory"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|error| format!("cannot allocate {want} bytes for IWD entry: {error}"))?;
    entry
        .by_ref()
        .take(want)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() != capacity {
        return Err(format!(
            "IWD entry length mismatch: expected {want} bytes, read {}",
            bytes.len()
        ));
    }
    if want == size {
        // Take stops at its limit without asking zip for EOF. Probe once to
        // validate the CRC and reject extra data without growing the buffer.
        let mut extra = [0u8; 1];
        loop {
            match entry.read(&mut extra) {
                Ok(0) => break,
                Ok(_) => {
                    return Err(format!(
                        "IWD entry length mismatch: expected {want} bytes, entry has additional data"
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
    }
    Ok(bytes)
}

pub fn cached_iwd_dirs() -> Vec<PathBuf> {
    let mut dirs = index_cache()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    dirs.sort();
    dirs
}

/// Entries inflated whole, and entries inflated only far enough to read a
/// header.
pub fn iwd_entry_reads() -> (u64, u64) {
    (
        ENTRY_PAYLOAD_READS.load(Ordering::Relaxed),
        ENTRY_HEADER_READS.load(Ordering::Relaxed),
    )
}

pub fn iwd_read_cost() -> (f64, u64, f64) {
    (
        IWD_DIRECTORY_NS.load(Ordering::Relaxed) as f64 / 1.0e6,
        IWD_DIRECTORY_OPENS.load(Ordering::Relaxed),
        IWD_INFLATE_NS.load(Ordering::Relaxed) as f64 / 1.0e6,
    )
}

pub fn game_main_for_zone(zone_ff: &Path) -> Result<PathBuf, String> {
    for ancestor in zone_ff.ancestors() {
        let main = ancestor.join("main");
        if main.is_dir() {
            return Ok(main);
        }
    }
    Err(format!(
        "no game tree with a `main/` directory above {}",
        zone_ff.display()
    ))
}

/// Every `main/` directory under the search roots, grouped by root in
/// search order (the games root first), each group sorted. A file in more
/// than one title's archives is the games root's own.
pub fn game_mains_by_root(games_root: &Path) -> Vec<Vec<PathBuf>> {
    crate::discover::search_roots(games_root)
        .into_iter()
        .map(|root| {
            let mut mains = Vec::new();
            let mut stack = vec![root];
            while let Some(dir) = stack.pop() {
                let main = dir.join("main");
                if main.is_dir() {
                    mains.push(main);
                }
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            stack.push(path);
                        }
                    }
                }
            }
            mains.sort();
            mains.dedup();
            mains
        })
        .collect()
}

pub fn game_mains_under(games_root: &Path) -> Vec<PathBuf> {
    let mut mains: Vec<PathBuf> = Vec::new();
    for main in game_mains_by_root(games_root).into_iter().flatten() {
        if !mains.contains(&main) {
            mains.push(main);
        }
    }
    mains
}

pub fn read_iwd_named(games_root: &Path, want: &str) -> Option<Vec<u8>> {
    let want = want.replace('\\', "/");
    // Popped last first: the games root is searched before the others.
    let mut stack: Vec<_> = crate::discover::search_roots(games_root)
        .into_iter()
        .rev()
        .collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths = entries
            .flatten()
            .map(|entry| entry.path())
            .collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if !is_iwd_archive(&path) {
                continue;
            }
            let Ok(file) = std::fs::File::open(&path) else {
                continue;
            };
            let Ok(mut archive) = zip::ZipArchive::new(std::io::BufReader::new(file)) else {
                continue;
            };
            // Match on the central directory's names; open only the hit.
            let hits = (0..archive.len())
                .filter(|&index| {
                    archive
                        .name_for_index(index)
                        .is_some_and(|name| name.replace('\\', "/").eq_ignore_ascii_case(&want))
                })
                .collect::<Vec<_>>();
            for index in hits {
                let Ok(mut entry) = archive.by_index(index) else {
                    continue;
                };
                if let Ok(bytes) = read_entry_bytes(&mut entry, None) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

pub fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))
}

pub fn inflate_zlib(data: &[u8]) -> Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec_zlib(data)
        .map_err(|error| format!("zlib inflate: {error:?}"))
}

#[derive(Debug, Default, Clone)]
pub struct IwdSoundIndex {
    dir: PathBuf,

    sounds: HashMap<String, (PathBuf, String)>,
    /// Sounds in CoD Online's encrypted packs: the pack's directory and the
    /// entry's index in it.
    codol_sounds: HashMap<String, (PathBuf, Arc<fastfile_codol::IwdDirectory>, usize)>,
}

fn sound_key(relative: &str) -> String {
    relative.replace('\\', "/").to_ascii_lowercase()
}

fn sound_rel_from_zip_name(name: &str) -> Option<String> {
    let lower = name.replace('\\', "/").to_ascii_lowercase();
    // BO1 keeps its spoken lines in a folder for each language.
    let rel = lower.strip_prefix("english/").unwrap_or(&lower).strip_prefix("sound/")?;
    if rel.is_empty() {
        return None;
    }
    Some(rel.to_owned())
}

impl IwdSoundIndex {
    pub fn open(directory: impl AsRef<Path>) -> Result<Self, String> {
        let directory = directory.as_ref();
        let archives = iwd_archives_in(directory)
            .map_err(|e| format!("cannot read {}: {e}", directory.display()))?;

        let mut sounds = HashMap::new();
        let mut codol_sounds = HashMap::new();
        for path in archives {
            if let Some(dir) = codol_directory(&path) {
                let dir = dir?;
                for (index, entry) in dir.entries.iter().enumerate() {
                    if let Some(rel) = sound_rel_from_zip_name(&entry.name) {
                        codol_sounds
                            .entry(rel)
                            .or_insert_with(|| (path.clone(), Arc::clone(&dir), index));
                    }
                }
                continue;
            }
            let file = std::fs::File::open(&path)
                .map_err(|e| format!("cannot open {}: {e}", path.display()))?;

            let archive = zip::ZipArchive::new(std::io::BufReader::new(file))
                .map_err(|e| format!("zip {}: {e}", path.display()))?;
            for name in archive.file_names() {
                let Some(rel) = sound_rel_from_zip_name(name) else {
                    continue;
                };
                sounds
                    .entry(rel)
                    .or_insert_with(|| (path.clone(), name.to_owned()));
            }
        }
        Ok(Self {
            dir: directory.to_path_buf(),
            sounds,
            codol_sounds,
        })
    }

    pub fn indexed_dir(&self) -> &Path {
        &self.dir
    }

    pub fn sound_count(&self) -> usize {
        self.sounds.len() + self.codol_sounds.len()
    }

    pub fn read_sound(&self, relative: &str) -> Option<Result<Vec<u8>, String>> {
        let key = sound_key(relative);
        if let Some((archive, dir, index)) = self.codol_sounds.get(&key) {
            return Some((|| {
                let mut disk = std::fs::File::open(archive)
                    .map_err(|error| format!("cannot open {}: {error}", archive.display()))?;
                dir.read_entry(&mut disk, &dir.entries[*index])
                    .map_err(|error| format!("{relative} in {}: {error}", archive.display()))
            })());
        }
        let (archive, entry) = self.sounds.get(&key)?;
        Some(read_pooled_entry(archive, entry, None))
    }
}

/// The model files in a CoD Online install's encrypted packs
/// (`models/<name>`): the surfaces its zones leave out. Read on demand.
#[derive(Debug, Default)]
pub struct CodolModelFiles {
    files: HashMap<String, (PathBuf, Arc<fastfile_codol::IwdDirectory>, usize)>,
}

impl CodolModelFiles {
    /// Indexes the packs in `<install>/main`.
    pub fn open(install: &Path) -> Result<Self, String> {
        let main = install.join(crate::codol::MAIN_DIR);
        let archives =
            iwd_archives_in(&main).map_err(|e| format!("cannot read {}: {e}", main.display()))?;
        let mut files = HashMap::new();
        for path in archives {
            let Some(dir) = codol_directory(&path) else {
                continue;
            };
            let dir = dir?;
            for (index, entry) in dir.entries.iter().enumerate() {
                let name = entry.name.replace('\\', "/").to_ascii_lowercase();
                if let Some(model) = name.strip_prefix("models/") {
                    files
                        .entry(model.to_owned())
                        .or_insert_with(|| (path.clone(), Arc::clone(&dir), index));
                }
            }
        }
        Ok(Self { files })
    }

    /// The install the zone at `zone_path` belongs to, indexed once per
    /// process.
    pub fn for_zone(zone_path: &Path) -> Option<Arc<Self>> {
        static INDEXED: std::sync::Mutex<Vec<(PathBuf, Arc<CodolModelFiles>)>> =
            std::sync::Mutex::new(Vec::new());
        let install = crate::codol::install_root_for(zone_path)?;
        let mut indexed = INDEXED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, files)) = indexed.iter().find(|(root, _)| *root == install) {
            return Some(Arc::clone(files));
        }
        let files = match Self::open(&install) {
            Ok(files) => Arc::new(files),
            Err(error) => {
                diag::warn!(World, "CoD Online model packs: {error}");
                return None;
            }
        };
        indexed.push((install, Arc::clone(&files)));
        Some(files)
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The file `models/<name>`, `None` when no pack holds it.
    pub fn read(&self, name: &str) -> Option<Result<Vec<u8>, String>> {
        let (archive, dir, index) = self.files.get(&name.to_ascii_lowercase())?;
        Some((|| {
            let mut disk = std::fs::File::open(archive)
                .map_err(|error| format!("cannot open {}: {error}", archive.display()))?;
            dir.read_entry(&mut disk, &dir.entries[*index])
                .map_err(|error| format!("models/{name} in {}: {error}", archive.display()))
        })())
    }
}

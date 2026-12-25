//! Pictures for levels whose game ships none: a still of the movie the level
//! opens with. A movie has a single key frame, so a still means decoding up to
//! it; that happens on a few background threads, once, and is then cached.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// Wide enough for a tile of the map screen.
const WIDTH: u32 = 480;
const WORKERS: usize = 3;

#[derive(Clone)]
pub enum Still {
    /// Being decoded: ask again.
    Pending,
    Missing(String),
    Ready { width: u32, height: u32, rgba: Arc<Vec<u8>> },
}

#[derive(Default)]
struct Desk {
    stills: Mutex<(HashMap<String, Still>, Vec<(PathBuf, String)>)>,
    work: Condvar,
}

static ARRIVED: AtomicBool = AtomicBool::new(false);
static DESK: OnceLock<Arc<Desk>> = OnceLock::new();

/// The still `stem` names: `movie:<game>:<file>:<permille of its length>`,
/// as [`crate::level_picture`] gives it.
pub fn level_still(games_root: &Path, stem: &str) -> Still {
    let desk = DESK.get_or_init(|| {
        let desk = Arc::new(Desk::default());
        for _ in 0..WORKERS {
            let desk = desk.clone();
            let _ = std::thread::Builder::new()
                .name("level still".into())
                .spawn(move || serve(&desk));
        }
        desk
    });
    let mut state = desk.stills.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some(still) = state.0.get(stem) {
        return still.clone();
    }
    state.0.insert(stem.to_owned(), Still::Pending);
    state.1.push((games_root.to_path_buf(), stem.to_owned()));
    desk.work.notify_one();
    Still::Pending
}

/// Whether stills came in since the last call: the menu draws again for them.
pub fn stills_arrived() -> bool {
    ARRIVED.swap(false, Ordering::Relaxed)
}

/// Whether a still somebody asked for is not ready yet.
pub fn stills_pending() -> bool {
    DESK.get().is_some_and(|desk| {
        let state = desk.stills.lock().unwrap_or_else(|poison| poison.into_inner());
        state.0.values().any(|still| matches!(still, Still::Pending))
    })
}

fn serve(desk: &Desk) {
    loop {
        let (root, stem) = {
            let mut state = desk.stills.lock().unwrap_or_else(|poison| poison.into_inner());
            loop {
                // Newest first: the page on screen, not the one left behind.
                if let Some(job) = state.1.pop() {
                    break job;
                }
                state = desk.work.wait(state).unwrap_or_else(|poison| poison.into_inner());
            }
        };
        let still = match still(&root, &stem) {
            Ok((width, height, rgba)) => Still::Ready { width, height, rgba: Arc::new(rgba) },
            Err(error) => Still::Missing(error),
        };
        desk.stills.lock().unwrap_or_else(|poison| poison.into_inner()).0.insert(stem, still);
        ARRIVED.store(true, Ordering::Relaxed);
    }
}

fn still(games_root: &Path, stem: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let mut parts = stem.strip_prefix("movie:").ok_or("not a movie")?.split(':');
    let (Some(game), Some(file), Some(at)) = (parts.next(), parts.next(), parts.next()) else {
        return Err("not a movie still".into());
    };
    let at: u64 = at.parse().map_err(|_| "bad moment")?;
    let path = movie(games_root, game, file).ok_or("no such movie")?;
    let key = format!("{game}_{file}_{at}");
    if let Some(still) = crate::cache_get("stills", &key).and_then(|bytes| unpack(&bytes)) {
        return Ok(still);
    }
    let text = |error: bink::Error| error.to_string();
    let mut movie = bink::Bink::open(&path).map_err(text)?;
    movie.mute();
    let header = *movie.header();
    let last = (u64::from(header.frames) * at / 1000).min(u64::from(header.frames) - 1);
    let mut sound = Vec::new();
    for _ in 0..=last {
        if !movie.next_frame(&mut sound).map_err(text)? {
            break;
        }
    }
    let (w, h) = (header.width as usize, header.height as usize);
    let mut full = vec![0; w * h * 4];
    movie.rgba(&mut full);
    let width = WIDTH.min(header.width);
    let height = (header.height * width / header.width).max(1);
    let rgba = shrink(&full, w, h, width as usize, height as usize);
    let mut packed = [width.to_le_bytes(), height.to_le_bytes()].concat();
    packed.extend_from_slice(&rgba);
    if let Err(error) = crate::cache_put("stills", &key, &packed) {
        diag::warn!(Ui, "level still {key}: {error}");
    }
    Ok((width, height, rgba))
}

fn unpack(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (word(0)?, word(4)?);
    let rgba = bytes.get(8..)?;
    (rgba.len() == width as usize * height as usize * 4).then(|| (width, height, rgba.to_vec()))
}

fn movie(games_root: &Path, game: &str, file: &str) -> Option<PathBuf> {
    let ns = asset_core::AssetNamespace::parse(game)?;
    let trees = asset_transport::NamespaceTrees::discover(&asset_transport::GamesRoot(
        games_root.to_path_buf(),
    ));
    let wanted = format!("{file}.bik");
    // The files' case varies (`Airlift_load.bik`).
    std::fs::read_dir(trees.main_for(ns)?.join("video"))
        .ok()?
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().eq_ignore_ascii_case(&wanted))
        .map(|entry| entry.path())
}

/// `from` averaged down to `tw`×`th`.
fn shrink(from: &[u8], w: usize, h: usize, tw: usize, th: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let rows = y * h / th..((y + 1) * h / th).max(y * h / th + 1);
        for x in 0..tw {
            let columns = x * w / tw..((x + 1) * w / tw).max(x * w / tw + 1);
            let mut sum = [0u32; 3];
            for row in rows.clone() {
                for column in columns.clone() {
                    let texel = &from[(row * w + column) * 4..][..3];
                    for (sum, &value) in sum.iter_mut().zip(texel) {
                        *sum += u32::from(value);
                    }
                }
            }
            let n = (rows.len() * columns.len()) as u32;
            out.extend(sum.map(|sum| (sum / n) as u8));
            out.push(255);
        }
    }
    out
}

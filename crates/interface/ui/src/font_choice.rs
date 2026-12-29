//! The "Font" option: swap the menu font for any TTF/OTF on the machine —
//! system fonts plus fonts shipped loose with other installed games. The
//! retail bitmap atlases are skipped while a custom font is active.
//!
//! The HUD, scoreboard and popup slots also offer the retail bitmap fonts of
//! the other Call of Duty games (`assets::game_fonts`), listed first.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use bevy::prelude::*;

use crate::GameUiFont;

static CUSTOM_FONT: AtomicBool = AtomicBool::new(false);
/// Menu Font Size, percent.
static FONT_SIZE_PERCENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);

/// How much to scale menu text drawn in a picked font.
pub(crate) fn custom_font_scale() -> f32 {
    f32::from(FONT_SIZE_PERCENT.load(Ordering::Relaxed)) / 100.0
}

/// True while the player picked a font: menus draw text with it instead of
/// the retail atlas.
pub(crate) fn custom_font_active() -> bool {
    CUSTOM_FONT.load(Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct FontEntry {
    pub name: String,
    pub path: PathBuf,
    /// Found in a game's folder rather than the system font folders.
    pub from_game: bool,
}

/// Well-known fonts shown first in the picker, matched by file name.
const FEATURED: [&str; 30] = [
    "Helvetica Neue",
    "Futura",
    "Avenir Next",
    "Impact",
    "Arial Black",
    "Menlo",
    "Courier New",
    "Georgia",
    "Gill Sans",
    "Trebuchet MS",
    "Verdana",
    "Copperplate",
    "American Typewriter",
    "Chalkboard",
    "Marker Felt",
    "Comic Sans MS",
    "Papyrus",
    "Rockwell",
    "Didot",
    "Bradley Hand",
    "Optima",
    "Palatino",
    "Baskerville",
    "Noteworthy",
    "Skia",
    "Phosphate",
    "Herculanum",
    "Luminari",
    "Chalkduster",
    "Zapfino",
];

/// Picker groups: Featured, Games, All.
pub const FONT_GROUPS: [&str; 3] = ["FEATURED", "GAMES", "ALL"];

/// Fonts found on disk. System fonts are scanned at launch; game libraries
/// (slow, and possibly on an external or NTFS volume) only the first time the
/// player steps through the Font option, so map loads never compete with it.
#[derive(Resource, Clone, Default)]
pub struct FontLibrary {
    entries: Arc<Mutex<Vec<FontEntry>>>,
    games_scan_started: Arc<AtomicBool>,
}

impl FontLibrary {
    pub fn entries(&self) -> Vec<FontEntry> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    /// Start the (slow) game-folder scan if it has not run yet.
    pub fn ensure_games_scanned(&self) {
        assets::game_fonts::ensure_game_fonts_loading();
        if !self.games_scan_started.swap(true, Ordering::Relaxed) {
            spawn_scan(Arc::clone(&self.entries), game_roots(), true);
        }
    }

    /// (label, path) choices for a picker group.
    pub fn group(&self, group: usize) -> Vec<(String, String)> {
        let entries = self.entries();
        let pick = |entry: &FontEntry| (entry.name.clone(), entry.path.display().to_string());
        match group {
            0 => FEATURED
                .iter()
                .filter_map(|want| {
                    entries
                        .iter()
                        .find(|entry| entry.name.eq_ignore_ascii_case(want))
                        .map(pick)
                })
                .collect(),
            1 => entries
                .iter()
                .filter(|entry| entry.from_game)
                .map(pick)
                .collect(),
            _ => entries.iter().map(pick).collect(),
        }
    }

    /// The font after (`step` > 0) or before `current`; "" is Retail.
    pub fn step(&self, current: &str, step: i32) -> String {
        self.ensure_games_scanned();
        let entries = self.entries();
        let mut paths: Vec<String> = vec![String::new()];
        paths.extend(entries.iter().map(|e| e.path.display().to_string()));
        let index = paths.iter().position(|p| p == current).unwrap_or(0) as i32;
        let len = paths.len() as i32;
        paths[(index + step).rem_euclid(len) as usize].clone()
    }
}

/// The other games' fonts a picker slot lists ahead of its TTF/OTF fonts,
/// as (label, key); `None` while they are still loading. The menu slot
/// (0) draws through Bevy text, which takes outlines only.
pub fn game_font_choices(slot: usize) -> Option<Vec<(String, String)>> {
    // CoD Online's are outlines, so every slot takes them.
    let online = assets::codol_font::hud_fonts()?.map(|_| {
        assets::codol_font::CHOICES
            .iter()
            .map(|(key, label)| ((*label).to_owned(), (*key).to_owned()))
    });
    if slot == 0 {
        return Some(online.into_iter().flatten().collect());
    }
    assets::game_fonts::ensure_game_fonts_loading();
    let fonts = assets::game_fonts::game_fonts()?;
    let mut choices = vec![(
        "Determined by map".to_owned(),
        assets::game_fonts::MAP_FONT_KEY.to_owned(),
    )];
    choices.extend(online.into_iter().flatten());
    choices.extend(fonts.iter().map(|font| (font.label.clone(), font.key.clone())));
    Some(choices)
}

/// Display name for a stored font path.
pub fn font_label(path: &str) -> String {
    if path.is_empty() {
        return "Retail".to_owned();
    }
    if let Some(face) = assets::codol_font::choice(path) {
        return assets::codol_font::CHOICES[face].1.to_owned();
    }
    if let Some(label) = assets::game_fonts::game_font_label(path) {
        return label;
    }
    Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn system_roots() -> Vec<(PathBuf, usize)> {
    vec![
        (PathBuf::from("/System/Library/Fonts"), 2),
        (PathBuf::from("/Library/Fonts"), 2),
        (home().join("Library/Fonts"), 2),
    ]
}

fn game_roots() -> Vec<(PathBuf, usize)> {
    vec![
        (home().join("Documents/Games"), 6),
        (
            home().join("Library/Application Support/Steam/steamapps/common"),
            6,
        ),
        (
            PathBuf::from("/Volumes/BOOTCAMP/Program Files (x86)/Steam/steamapps/common"),
            6,
        ),
    ]
}

/// Scan `roots` on a background thread and merge the finds into `entries`.
fn spawn_scan(entries: Arc<Mutex<Vec<FontEntry>>>, roots: Vec<(PathBuf, usize)>, from_game: bool) {
    std::thread::spawn(move || {
        let mut found = Vec::new();
        for (root, depth) in roots {
            scan(&root, depth, from_game, &mut found);
        }
        if let Ok(mut shared) = entries.lock() {
            shared.extend(found);
            shared.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            shared.dedup_by(|a, b| a.name == b.name);
            diag::info!(Ui, "fonts: {} available for the Font option", shared.len());
        }
    });
}

fn scan(dir: &Path, depth: usize, from_game: bool, out: &mut Vec<FontEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth > 0 {
                scan(&path, depth - 1, from_game, out);
            }
            continue;
        }
        let is_font = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["ttf", "otf", "ttc"]
                    .iter()
                    .any(|want| ext.eq_ignore_ascii_case(want))
            });
        if is_font {
            out.push(FontEntry {
                name: font_label(&path.display().to_string()),
                path,
                from_game,
            });
        }
    }
}

pub(crate) fn start_font_scan(library: Res<FontLibrary>) {
    spawn_scan(Arc::clone(&library.entries), system_roots(), false);
}

/// What [`apply_font_choice`] remembers it applied for CoD Online's
/// Chinese menus.
const CODOL_CHINESE: &str = "codol:chinese";

/// CoD Online's own font for the language button's Chinese letters, which no
/// font of the English menus has.
static CHINESE_LABEL_FONT: OnceLock<Handle<Font>> = OnceLock::new();

/// The font to draw [`assets::codol_font::CHINESE_LABEL`] with, once ready.
pub(crate) fn chinese_label_font() -> Option<&'static Handle<Font>> {
    CHINESE_LABEL_FONT.get()
}

/// Load the chosen font into `GameUiFont`, keeping the built-in fallback to
/// restore when the player goes back to Retail.
pub(crate) fn apply_font_choice(
    settings: Res<frame::GameSettings>,
    mut game_font: Option<ResMut<GameUiFont>>,
    mut fonts: ResMut<Assets<Font>>,
    mut applied: Local<Option<String>>,
    mut builtin: Local<Option<Handle<Font>>>,
    mut revision: Option<ResMut<crate::menu::ShellRevision>>,
) {
    let percent = frame::UI_FONT_SIZES
        .get(usize::from(settings.ui_font_size))
        .copied()
        .unwrap_or(100);
    FONT_SIZE_PERCENT.store(percent, Ordering::Relaxed);
    let Some(game_font) = game_font.as_deref_mut() else {
        return;
    };
    if diag::edition::is_cod_online()
        && chinese_label_font().is_none()
        && let Some([text, ..]) = assets::codol_font::hud_fonts_ready()
    {
        let _ = CHINESE_LABEL_FONT.set(fonts.add(Font::from_bytes(text.clone())));
        if let Some(revision) = revision.as_deref_mut() {
            revision.0 = revision.0.wrapping_add(1);
        }
    }
    let wanted = if diag::edition::is_cod_online() && settings.codol_chinese {
        CODOL_CHINESE
    } else {
        settings.ui_font.as_str()
    };
    if applied.as_deref() == Some(wanted) {
        return;
    }
    let fallback = builtin.get_or_insert_with(|| game_font.0.clone()).clone();
    // CoD Online in Chinese: its own Hei font, rebuilt from the install on a
    // worker; the menus keep their font until it is ready.
    if diag::edition::is_cod_online() && settings.codol_chinese {
        let Some(bytes) = assets::codol_font::chinese_menu_font_ready() else {
            return;
        };
        *applied = Some(CODOL_CHINESE.to_owned());
        game_font.0 = fonts.add(Font::from_bytes(bytes.as_ref().clone()));
        CUSTOM_FONT.store(true, Ordering::Relaxed);
        // The menu on screen was drawn while the font was being made.
        if let Some(revision) = revision.as_deref_mut() {
            revision.0 = revision.0.wrapping_add(1);
        }
        return;
    }
    let online = match assets::codol_font::choice(&settings.ui_font) {
        // The menus keep their font until CoD Online's is read.
        Some(face) => match assets::codol_font::hud_fonts() {
            None => return,
            Some(fonts) => Some(fonts.map(|fonts| fonts[face].clone())),
        },
        None => None,
    };
    *applied = Some(settings.ui_font.clone());
    if let Some(bytes) = online {
        CUSTOM_FONT.store(bytes.is_some(), Ordering::Relaxed);
        game_font.0 = bytes.map_or(fallback, |bytes| fonts.add(Font::from_bytes(bytes)));
        if let Some(revision) = revision.as_deref_mut() {
            revision.0 = revision.0.wrapping_add(1);
        }
        return;
    }
    if settings.ui_font.is_empty() || assets::game_fonts::is_game_font_key(&settings.ui_font) {
        game_font.0 = fallback;
        CUSTOM_FONT.store(false, Ordering::Relaxed);
        return;
    }
    match std::fs::read(&settings.ui_font) {
        Ok(bytes) => {
            game_font.0 = fonts.add(Font::from_bytes(bytes));
            CUSTOM_FONT.store(true, Ordering::Relaxed);
        }
        Err(error) => {
            diag::warn!(Ui, "font {}: {error}", settings.ui_font);
            game_font.0 = fallback;
            CUSTOM_FONT.store(false, Ordering::Relaxed);
        }
    }
}

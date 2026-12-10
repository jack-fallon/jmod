//! The retail bitmap fonts of every Call of Duty game the games root holds
//! (COD4, WaW, MW2, MW3, BO1, BO2 and NX1): each game's `code_post_gfx_mp`
//! is walked for its `Font` assets, and each font's glyph table is paired
//! with its material's atlas image. The font options list them ahead of the
//! TTF/OTF files, and the HUD draws them through the retail text path.
//!
//! Loading is on demand and on a thread of its own: nothing is read until
//! the font picker opens or a saved setting names one of these fonts.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use asset_game::{FontDef, ZoneUiImage};
use asset_material::{AuthoredImage, Iw3LinkKind, MaterialCatalog};
use fastfile_iw4::GlyphCapture;

use crate::GamesRoot;

/// One game's font, ready to draw: glyph metrics plus the atlas they index.
#[derive(Clone, Debug)]
pub struct GameFont {
    /// Short game label, as the picker shows it ("COD4", "BO2", ...).
    pub game: &'static str,
    /// Stored in the font settings: `cod:<game prefix>:<font name>`.
    pub key: String,
    /// Picker label, e.g. "COD4 Normal".
    pub label: String,
    pub def: FontDef,
    pub atlas: ZoneUiImage,
}

/// Prefix of a font setting that names a game font rather than a file.
pub const GAME_FONT_PREFIX: &str = "cod:";

/// Games in picker order, as (zone key prefix, label).
const GAMES: [(&str, &str); 7] = [
    ("iw3", "COD4"),
    ("t4", "WaW"),
    ("iw4", "MW2"),
    ("iw5", "MW3"),
    ("t5", "BO1"),
    ("t6", "BO2"),
    ("nx1", "NX1"),
];

/// The UI fonts offered per game, best first; a game lists those it has.
const MAIN_FONTS: [&str; 7] = [
    "hudsmallfont",
    "normalfont",
    "objectivefont",
    "boldfont",
    "bigfont",
    "hudbigfont",
    "extrabigfont",
];

/// A font's place in `MAIN_FONTS`, by the last part of its name (BO2 files
/// them as `fonts/720/normalFont`).
fn main_rank(name: &str) -> Option<usize> {
    let stem = name.rsplit('/').next().unwrap_or(name);
    MAIN_FONTS.iter().position(|want| stem.eq_ignore_ascii_case(want))
}

static FONTS: RwLock<Option<Arc<Vec<GameFont>>>> = RwLock::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The game fonts, once loaded; `None` while the walk is still running or
/// before anything asked for them.
pub fn game_fonts() -> Option<Arc<Vec<GameFont>>> {
    FONTS.read().ok()?.clone()
}

/// The loaded game font a setting names, if any.
pub fn game_font(key: &str) -> Option<GameFont> {
    game_fonts()?.iter().find(|f| f.key == key).cloned()
}

/// Font setting for "Determined by map": each retail font draws as the same
/// font of the game the current map comes from (MW2 maps keep retail).
pub const MAP_FONT_KEY: &str = "cod:map";

/// The game font that stands in for retail font `retail` on a map of game
/// `prefix` under [`MAP_FONT_KEY`]: the same-named font where the game has
/// one, else the nearest of its main fonts.
pub fn map_font_for(prefix: &str, retail: &str) -> Option<GameFont> {
    let fonts = game_fonts()?;
    let stem = |name: &str| {
        name.rsplit('/')
            .next()
            .unwrap_or(name)
            .to_ascii_lowercase()
    };
    let want = stem(retail);
    let fallbacks: &[&str] = match want.as_str() {
        "hudsmallfont" => &["hudsmallfont", "normalfont", "smallfont"],
        "hudbigfont" => &["hudbigfont", "objectivefont", "bigfont", "normalfont"],
        "objectivefont" => &["objectivefont", "hudbigfont", "bigfont", "normalfont"],
        "bigfont" => &["bigfont", "hudbigfont", "objectivefont", "normalfont"],
        "extrabigfont" => &["extrabigfont", "bigfont", "hudbigfont", "normalfont"],
        "boldfont" => &["boldfont", "normalfont"],
        "smallfont" => &["smallfont", "hudsmallfont", "normalfont"],
        _ => &["normalfont"],
    };
    let key_prefix = format!("{GAME_FONT_PREFIX}{prefix}:");
    fallbacks.iter().find_map(|name| {
        fonts
            .iter()
            .find(|f| f.key.starts_with(&key_prefix) && stem(&f.def.name) == *name)
            .or_else(|| {
                fonts.iter().find(|f| {
                    f.key.starts_with(&key_prefix)
                        && f.key.rsplit('/').next().is_some_and(|k| k.eq_ignore_ascii_case(name))
                })
            })
            .cloned()
    })
}

/// Whether a font setting names a game font.
pub fn is_game_font_key(key: &str) -> bool {
    key.starts_with(GAME_FONT_PREFIX)
}

/// Picker label for a game font key, even before the fonts load.
pub fn game_font_label(key: &str) -> Option<String> {
    if key == MAP_FONT_KEY {
        return Some("Determined by map".to_owned());
    }
    let rest = key.strip_prefix(GAME_FONT_PREFIX)?;
    let (prefix, name) = rest.split_once(':')?;
    let game = GAMES.iter().find(|(p, _)| *p == prefix)?.1;
    Some(label(game, name))
}

/// Start reading the game fonts on a background thread (once).
pub fn ensure_game_fonts_loading() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Ok(root) = asset_transport::games_root_from_env() else {
        diag::warn!(Ui, "game fonts: JMOD_GAMES is not set");
        if let Ok(mut fonts) = FONTS.write() {
            *fonts = Some(Arc::new(Vec::new()));
        }
        return;
    };
    std::thread::Builder::new()
        .name("game-fonts".into())
        .spawn(move || {
            let fonts = load_all(&root);
            if let Ok(mut shared) = FONTS.write() {
                *shared = Some(Arc::new(fonts));
            }
        })
        .ok();
}

fn label(game: &str, name: &str) -> String {
    let stem = name
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    // Named after what the real game draws with them, where that is certain:
    // the IW HUD scripts draw score pop-ups and splash titles in hudBigFont
    // and the kill feed in hudSmallFont; BO2's HUD text is its normalFont.
    let role = match (game, stem.as_str()) {
        ("MW2" | "MW3" | "NX1", "hudbigfont") => Some("Popups"),
        ("MW2" | "MW3" | "NX1", "hudsmallfont") => Some("HUD"),
        ("BO2", "normalfont") => Some("HUD"),
        ("BO1", "normalfont") => Some("Popups"),
        _ => None,
    };
    if let Some(role) = role {
        return format!("{game} {role}");
    }
    let stem = name
        .rsplit('/')
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    let stem = stem.strip_suffix("font").unwrap_or(&stem);
    let pretty = match stem {
        "hudbig" => "HUD Big".to_owned(),
        "hudsmall" => "HUD Small".to_owned(),
        "extrabig" => "Extra Big".to_owned(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        }
    };
    format!("{game} {pretty}")
}

fn load_all(root: &GamesRoot) -> Vec<GameFont> {
    let mut out = Vec::new();
    for (prefix, game) in GAMES {
        let started = std::time::Instant::now();
        let found = match prefix {
            "nx1" => crate::nx1_map::ui::load_fonts(),
            _ => load_zones(root, prefix),
        };
        match found {
            Ok(mut fonts) => {
                let all = fonts.len();
                fonts.retain(|(def, _)| main_rank(&def.name).is_some());
                fonts.sort_by_key(|(def, _)| main_rank(&def.name));
                diag::info!(
                    Ui,
                    "game fonts: {game}: {} of {all} fonts with atlases in {:.1}s ({})",
                    fonts.len(),
                    started.elapsed().as_secs_f32(),
                    fonts
                        .iter()
                        .map(|(d, a)| format!("{} {}px {}x{}", d.name, d.pixel_height, a.width, a.height))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                for (mut def, atlas) in fonts {
                    let name = def.name.to_ascii_lowercase();
                    let key = format!("{GAME_FONT_PREFIX}{prefix}:{name}");
                    // Each font draws from its own runtime material.
                    def.material = format!("iw4l_game_font/{prefix}/{name}");
                    def.glow_material = def.material.clone();
                    out.push(GameFont {
                        game,
                        key,
                        label: label(game, &name),
                        def,
                        atlas,
                    });
                }
            }
            Err(error) => diag::warn!(Ui, "game fonts: {game}: {error}"),
        }
    }
    diag::info!(Ui, "game fonts: {} loaded", out.len());
    out
}

/// Fonts ship in the localized UI zone (IW games' `localized_…`, Treyarch's
/// `en_…`), with a few in the shared one; the first zone to name a font wins.
const FONT_ZONES: [&str; 3] = [
    "localized_code_post_gfx_mp",
    "en_code_post_gfx_mp",
    "code_post_gfx_mp",
];

fn load_zones(root: &GamesRoot, prefix: &str) -> Result<Vec<(FontDef, ZoneUiImage)>, String> {
    let game = asset_transport::ZoneGame::from_prefix(prefix)
        .ok_or_else(|| format!("unknown font game {prefix}"))?;
    let mut fonts: Vec<(FontDef, ZoneUiImage)> = Vec::new();
    let mut errors = Vec::new();
    for zone in FONT_ZONES {
        // Not every game has every one of these zones.
        let found = if diag::edition::is_future_warfare() {
            asset_transport::find_installed_zone_file_version(
                root,
                zone,
                asset_transport::zone_version(game),
            )
        } else {
            asset_transport::find_zone_file(root, &format!("{prefix}:{zone}"))
        };
        let Ok(found) = found else {
            continue;
        };
        match load_game(prefix, &found.path) {
            Ok(more) => {
                for (def, atlas) in more {
                    if !fonts.iter().any(|(d, _)| d.name.eq_ignore_ascii_case(&def.name)) {
                        fonts.push((def, atlas));
                    }
                }
            }
            Err(error) => errors.push(format!("{zone}: {error}")),
        }
    }
    if fonts.is_empty() && !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(fonts)
}

fn load_game(prefix: &str, path: &Path) -> Result<Vec<(FontDef, ZoneUiImage)>, String> {
    match prefix {
        "iw4" => load_iw4(path),
        "t6" => crate::lane::t6::capture_fonts(path),
        _ => {
            let raw = walk_pc(prefix, path)?;
            let main = asset_material::game_main_for_zone(path).ok();
            // A game's fonts mostly share one atlas: decode each image once.
            let mut decoded: Vec<(String, ZoneUiImage)> = Vec::new();
            // BO1's bigFont names no material the zone resolves; when every
            // linked font shares one atlas, an unlinked one draws from it too.
            let mut shared: Option<AuthoredImage> = None;
            let mut one_atlas = true;
            for image in raw.iter().filter_map(|f| f.image.as_ref()) {
                match &shared {
                    Some(first) if first.name != image.name => one_atlas = false,
                    Some(_) => {}
                    None => shared = Some(image.clone()),
                }
            }
            let shared = shared.filter(|_| one_atlas);
            Ok(raw
                .into_iter()
                .filter_map(|font| {
                    let linked = font.image.or_else(|| {
                        main_rank(&font.def.name)?;
                        shared.clone()
                    });
                    let Some(image) = linked else {
                        diag::warn!(
                            Ui,
                            "game fonts: {prefix} {}: material {} links no atlas",
                            font.def.name,
                            font.def.material
                        );
                        return None;
                    };
                    let name = image.name.to_string();
                    if let Some((_, atlas)) = decoded.iter().find(|(n, _)| *n == name) {
                        return Some((font.def, atlas.clone()));
                    }
                    let atlas = decode_atlas(&image, main.as_deref(), prefix)
                        .map_err(|e| diag::warn!(Ui, "game fonts: {prefix} {}: {e}", font.def.name))
                        .ok()?;
                    decoded.push((name, atlas.clone()));
                    Some((font.def, atlas))
                })
                .collect())
        }
    }
}

/// MW2 reads through the menu catalog reader, which already pairs fonts with
/// their decoded atlases.
fn load_iw4(path: &Path) -> Result<Vec<(FontDef, ZoneUiImage)>, String> {
    let catalog = asset_game::load_menu_catalog(path)?;
    let main = asset_material::game_main_for_zone(path).ok();
    let mut decoded: Vec<(String, ZoneUiImage)> = Vec::new();
    Ok(catalog
        .fonts
        .values()
        .filter_map(|def| {
            let key = asset_material::AssetRef::bare_name(&def.material).to_ascii_lowercase();
            if let Some(atlas) = catalog.zone_images.get(&key) {
                return Some((def.clone(), atlas.clone()));
            }
            // The atlas is an IWD image: decode it from the game's main.
            let image = catalog
                .material_images
                .get(&key)
                .or_else(|| catalog.material_images.get(&def.material))
                .cloned()
                .unwrap_or_else(|| key.clone());
            if let Some((_, atlas)) = decoded.iter().find(|(name, _)| *name == image) {
                return Some((def.clone(), atlas.clone()));
            }
            let rgba = main
                .as_deref()
                .ok_or_else(|| "MW2 main folder unknown".to_owned())
                .and_then(|main| asset_material::decode_ui_image_from_main(main, &image));
            match rgba {
                Ok(Some((width, height, rgba))) => {
                    let atlas = ZoneUiImage {
                        material: key,
                        image: image.clone(),
                        width,
                        height,
                        rgba: Arc::new(rgba),
                        source: "MW2",
                    };
                    decoded.push((image, atlas.clone()));
                    Some((def.clone(), atlas))
                }
                Ok(None) => {
                    diag::warn!(Ui, "game fonts: MW2 {}: atlas {image} is in no IWD", def.name);
                    None
                }
                Err(error) => {
                    diag::warn!(Ui, "game fonts: MW2 {}: {error}", def.name);
                    None
                }
            }
        })
        .collect())
}

/// A font read from a PC zone, with its material's atlas image row.
struct RawFont {
    def: FontDef,
    image: Option<AuthoredImage>,
}

fn decode_atlas(
    image: &AuthoredImage,
    main: Option<&Path>,
    prefix: &str,
) -> Result<ZoneUiImage, String> {
    let name = image.name.to_string();
    let (width, height, rgba) = if image.payload.is_empty() {
        let main = main.ok_or("atlas is in an IWD and the game's main folder is unknown")?;
        asset_material::decode_ui_image_from_main(main, &name)?
            .ok_or_else(|| format!("atlas {name} is in no IWD"))?
    } else {
        asset_material::decode_zone_image_rgba(
            u32::from(image.width),
            u32::from(image.height),
            image.format,
            &image.payload,
        )?
    };
    Ok(ZoneUiImage {
        material: name.clone(),
        image: name,
        width,
        height,
        rgba: Arc::new(rgba),
        source: match prefix {
            "iw3" => "COD4",
            "t4" => "WaW",
            "iw5" => "MW3",
            _ => "BO1",
        },
    })
}

fn glyph_rows(bytes: &[u8]) -> Vec<GlyphCapture> {
    bytes
        .chunks_exact(24)
        .filter_map(|row| row.try_into().ok().map(GlyphCapture::from_row))
        .collect()
}

/// The atlas a walk-local material samples: its first texture with an image.
fn material_image(materials: &MaterialCatalog, slot: fastfile_iw4::Ptr) -> Option<AuthoredImage> {
    let index = materials.material_index(slot)?.get();
    let material = materials.materials.get(index)?;
    material
        .textures
        .iter()
        .find_map(|t| t.image)
        .and_then(|i| materials.images.get(i))
        .cloned()
}

fn walk_pc(prefix: &str, path: &Path) -> Result<Vec<RawFont>, String> {
    let image = asset_transport::open_zone(path).map_err(|e| format!("{e:?}"))?;
    match prefix {
        "iw3" | "t4" => {
            let header = image.iw3_header().map_err(|e| format!("{e:?}"))?;
            let mut memory = asset_transport::Iw3ZoneMemory::for_header(&header);
            let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
            let mut sink = Iw3Fonts::default();
            sink.materials.set_capture_ns(asset_core::AssetNamespace::Iw3);
            if let Err(e) = fastfile_iw3::load_zone(&mut stream, &mut sink) {
                diag::warn!(Ui, "game fonts: {prefix} walk stopped: {e}");
            }
            Ok(sink.fonts)
        }
        "iw5" => {
            let header = image.iw5_header().map_err(|e| format!("{e:?}"))?;
            let mut memory = asset_transport::Iw5ZoneMemory::for_header(&header);
            let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
            let mut sink = Iw5Fonts::default();
            sink.materials.set_capture_ns(asset_core::AssetNamespace::Iw5);
            if let Err(e) = fastfile_iw5::load_zone(&mut stream, &mut sink) {
                diag::warn!(Ui, "game fonts: {prefix} walk stopped: {e}");
            }
            Ok(sink.fonts)
        }
        "t5" => {
            let header = image.t5_header().map_err(|e| format!("{e:?}"))?;
            let mut memory = asset_transport::T5ZoneMemory::for_header(&header);
            let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
            let mut sink = T5Fonts::default();
            sink.materials.set_capture_ns(asset_core::AssetNamespace::T5);
            if let Err(e) = fastfile_t5::load_zone(&mut stream, &mut sink) {
                diag::warn!(Ui, "game fonts: {prefix} walk stopped: {e}");
            }
            Ok(sink.fonts)
        }
        other => Err(format!("no font reader for {other}")),
    }
}

/// Reads a font header common to the PC games: name at 0, pixel height at
/// 4, glyph count at 8, material at 12.
macro_rules! read_font {
    ($s:expr, $header:expr, $glyphs:expr, $materials:expr, $ptr:ty, $zptr:path) => {{
        let s = $s;
        let header = $header;
        let name = match s.ptr_at(header, 0) {
            Ok($zptr(p)) => s.cstr(s.resolve_alias(p)).unwrap_or("").to_owned(),
            _ => String::new(),
        };
        let pixel_height = s.i32_at(header, 4).unwrap_or(0);
        let count = s.i32_at(header, 8).unwrap_or(0).clamp(0, 8192) as usize;
        let glyphs = $glyphs
            .and_then(|g| s.slice_at(g, 0, count * 24).ok())
            .map(glyph_rows)
            .unwrap_or_default();
        // A material loaded inline binds at the field; one loaded earlier
        // is an alias the field points at (its asset slot or its header).
        let slot = header.at(12);
        let target = match s.ptr_at(header, 12) {
            Ok($zptr(q)) => Some((q, s.resolve_alias(q))),
            _ => None,
        };
        let iw4 = |p: $ptr| fastfile_iw4::Ptr {
            block: p.block,
            offset: p.offset,
        };
        let image = material_image($materials, iw4(slot))
            .or_else(|| target.and_then(|(q, _)| material_image($materials, iw4(q))))
            .or_else(|| target.and_then(|(_, r)| material_image($materials, iw4(r))));
        RawFont {
            def: FontDef {
                name,
                pixel_height,
                material: String::new(),
                glow_material: String::new(),
                glyphs,
            },
            image,
        }
    }};
}

#[derive(Default)]
struct Iw3Fonts {
    materials: MaterialCatalog,
    pending_image: Option<usize>,
    pending_material: Option<usize>,
    fonts: Vec<RawFont>,
}

impl fastfile_iw3::AssetSink for Iw3Fonts {
    fn set_script_strings(&mut self, _strings: fastfile_iw3::ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut fastfile_iw3::ZoneStream<'_>,
        _index: usize,
        ty: fastfile_iw3::AssetType,
        slot: fastfile_iw3::Ptr,
    ) -> fastfile_iw3::Result<()> {
        fastfile_iw3::load_asset_at_observed(s, ty, slot, self).map(|_| ())
    }
}

impl fastfile_iw3::AssetLinkSink for Iw3Fonts {
    fn loaded(
        &mut self,
        _s: &fastfile_iw3::ZoneStream<'_>,
        ty: fastfile_iw3::AssetType,
        slot: fastfile_iw3::Ptr,
        insert_slot: Option<fastfile_iw3::Ptr>,
    ) -> fastfile_iw3::Result<()> {
        let (kind, pending) = match ty {
            fastfile_iw3::AssetType::Image => (Iw3LinkKind::Image, self.pending_image.take()),
            fastfile_iw3::AssetType::Material => {
                (Iw3LinkKind::Material, self.pending_material.take())
            }
            _ => return Ok(()),
        };
        if let Some(index) = pending {
            self.materials.iw3_bind(kind, slot, insert_slot, index);
        }
        Ok(())
    }

    fn alias(
        &mut self,
        ty: fastfile_iw3::AssetType,
        slot: fastfile_iw3::Ptr,
        target: fastfile_iw3::Ptr,
    ) -> fastfile_iw3::Result<()> {
        match ty {
            fastfile_iw3::AssetType::Image => {
                self.materials.iw3_alias(Iw3LinkKind::Image, slot, target)
            }
            fastfile_iw3::AssetType::Material => {
                self.materials.iw3_alias(Iw3LinkKind::Material, slot, target)
            }
            _ => {}
        }
        Ok(())
    }

    fn capture_image(
        &mut self,
        s: &fastfile_iw3::ZoneStream<'_>,
        header: fastfile_iw3::Ptr,
        load_def: Option<fastfile_iw3::Ptr>,
    ) -> fastfile_iw3::Result<()> {
        self.pending_image = self.materials.iw3_image(s, header, load_def);
        Ok(())
    }

    fn capture_material(
        &mut self,
        s: &fastfile_iw3::ZoneStream<'_>,
        header: fastfile_iw3::Ptr,
    ) -> fastfile_iw3::Result<()> {
        self.pending_material = self.materials.iw3_material(s, header, "");
        Ok(())
    }

    fn capture_font(
        &mut self,
        s: &fastfile_iw3::ZoneStream<'_>,
        header: fastfile_iw3::Ptr,
        glyphs: Option<fastfile_iw3::Ptr>,
    ) -> fastfile_iw3::Result<()> {
        let font = read_font!(
            s,
            header,
            glyphs,
            &self.materials,
            fastfile_iw3::Ptr,
            fastfile_iw3::ZonePtr::Offset
        );
        self.fonts.push(font);
        Ok(())
    }
}

#[derive(Default)]
struct Iw5Fonts {
    materials: MaterialCatalog,
    fonts: Vec<RawFont>,
}

impl fastfile_iw5::AssetSink for Iw5Fonts {
    fn set_script_strings(&mut self, _strings: fastfile_iw5::ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut fastfile_iw5::ZoneStream<'_>,
        _index: usize,
        ty: fastfile_iw5::AssetType,
        slot: fastfile_iw5::Ptr,
    ) -> fastfile_iw5::Result<()> {
        fastfile_iw5::load_asset_at_observed(s, ty, slot, self).map(|_| ())
    }
}

impl fastfile_iw5::AssetLinkSink for Iw5Fonts {
    fn loaded(
        &mut self,
        s: &fastfile_iw5::ZoneStream<'_>,
        ty: fastfile_iw5::AssetType,
        slot: fastfile_iw5::Ptr,
        insert_slot: Option<fastfile_iw5::Ptr>,
    ) -> fastfile_iw5::Result<()> {
        self.materials.iw5_loaded(s, ty, slot, insert_slot);
        Ok(())
    }

    fn alias(
        &mut self,
        ty: fastfile_iw5::AssetType,
        slot: fastfile_iw5::Ptr,
        target: fastfile_iw5::Ptr,
    ) -> fastfile_iw5::Result<()> {
        self.materials.iw5_alias(ty, slot, target);
        Ok(())
    }

    fn capture_font(
        &mut self,
        s: &fastfile_iw5::ZoneStream<'_>,
        header: fastfile_iw5::Ptr,
        glyphs: Option<fastfile_iw5::Ptr>,
    ) -> fastfile_iw5::Result<()> {
        let font = read_font!(
            s,
            header,
            glyphs,
            &self.materials,
            fastfile_iw5::Ptr,
            fastfile_iw5::ZonePtr::Offset
        );
        self.fonts.push(font);
        Ok(())
    }
}

#[derive(Default)]
struct T5Fonts {
    materials: MaterialCatalog,
    fonts: Vec<RawFont>,
}

impl fastfile_t5::AssetSink for T5Fonts {
    fn set_script_strings(&mut self, _strings: fastfile_t5::ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut fastfile_t5::ZoneStream<'_>,
        _index: usize,
        ty: fastfile_t5::AssetType,
        slot: fastfile_t5::Ptr,
    ) -> fastfile_t5::Result<()> {
        fastfile_t5::load_asset_at_observed(s, ty, slot, self).map(|_| ())
    }
}

impl fastfile_t5::AssetLinkSink for T5Fonts {
    fn loaded(
        &mut self,
        s: &fastfile_t5::ZoneStream<'_>,
        ty: fastfile_t5::AssetType,
        slot: fastfile_t5::Ptr,
        insert_slot: Option<fastfile_t5::Ptr>,
    ) -> fastfile_t5::Result<()> {
        self.materials.t5_loaded(s, ty, slot, insert_slot);
        Ok(())
    }

    fn alias(
        &mut self,
        ty: fastfile_t5::AssetType,
        slot: fastfile_t5::Ptr,
        target: fastfile_t5::Ptr,
    ) -> fastfile_t5::Result<()> {
        self.materials.t5_alias(ty, slot, target);
        Ok(())
    }

    fn capture_font(
        &mut self,
        s: &fastfile_t5::ZoneStream<'_>,
        header: fastfile_t5::Ptr,
        glyphs: Option<fastfile_t5::Ptr>,
    ) -> fastfile_t5::Result<()> {
        let font = read_font!(
            s,
            header,
            glyphs,
            &self.materials,
            fastfile_t5::Ptr,
            fastfile_t5::ZonePtr::Offset
        );
        self.fonts.push(font);
        Ok(())
    }
}

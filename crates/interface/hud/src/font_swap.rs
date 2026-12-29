//! In-game font options: build MW2-style font definitions (glyph metrics plus
//! an atlas image) from any TTF/OTF/TTC, so the HUD, scoreboard and score
//! pop-ups can draw in the player's chosen font through the retail text path.
//! A font setting may instead name another Call of Duty game's retail font
//! (`assets::game_fonts`); that one draws from its own glyph table and atlas.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, RwLock};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use assets::{FontDef, GlyphCapture, MenuCatalog};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::images::HudImages;

/// Which text a swap applies to. Scoreboard and pop-ups follow the HUD font
/// unless the player picked their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontSlot {
    Hud,
    Scoreboard,
    Popups,
}

type Swaps = HashMap<(FontSlot, String), Arc<FontDef>>;

static SWAPS: RwLock<Option<Swaps>> = RwLock::new(None);
/// Game fonts at their own pixel height, for drawing: their metrics restated
/// at a retail height round each glyph's offsets on their own, which puts
/// letters of one string up to a pixel (times the HUD scale) off the line.
static DRAW_SOURCES: RwLock<Option<Swaps>> = RwLock::new(None);

/// The font to draw with for `font` in `slot` and the factor that turns the
/// retail font's text scale into this font's: a game font draws from its own
/// unrounded metrics, scaled as a whole.
pub(crate) fn swapped_for_draw(slot: FontSlot, font: &str, retail_pixel_height: i32) -> Option<(Arc<FontDef>, f32)> {
    let key = (slot, font.to_ascii_lowercase());
    if let Some(source) = DRAW_SOURCES.read().ok()?.as_ref().and_then(|m| m.get(&key).cloned())
        && source.pixel_height > 0
        && retail_pixel_height > 0
    {
        let factor = retail_pixel_height as f32 / source.pixel_height as f32;
        return Some((source, factor));
    }
    swapped(slot, font).map(|swap| (swap, 1.0))
}

/// The swapped definition for `font` in `slot`, if the player picked a font.
pub(crate) fn swapped(slot: FontSlot, font: &str) -> Option<Arc<FontDef>> {
    let swaps = SWAPS.read().ok()?;
    swaps
        .as_ref()?
        .get(&(slot, font.to_ascii_lowercase()))
        .cloned()
}

/// Chinese characters matches have drawn, by the font height they were drawn
/// at. [`sync_hud_fonts`] adds them to that height's atlas.
static WANTED: RwLock<Option<HashMap<i32, BTreeSet<char>>>> = RwLock::new(None);

/// Asks for the characters of `text` that need the Chinese font.
pub(crate) fn want(pixel_height: i32, text: &str) {
    if !assets::codol_text::chinese() || text.is_ascii() {
        return;
    }
    let wide = || text.chars().filter(|c| assets::codol_text::is_wide(*c));
    let known = WANTED.read().is_ok_and(|wanted| {
        wanted
            .as_ref()
            .and_then(|wanted| wanted.get(&pixel_height))
            .is_some_and(|known| wide().all(|c| known.contains(&c)))
    });
    if !known
        && let Ok(mut wanted) = WANTED.write()
    {
        wanted
            .get_or_insert_default()
            .entry(pixel_height)
            .or_default()
            .extend(wide());
    }
}

/// Whether `glyph` only stands in for a Chinese `letter` whose atlas is made
/// on the next frame.
pub(crate) fn is_pending(glyph: &GlyphCapture, letter: u32) -> bool {
    assets::codol_text::chinese()
        && u32::from(glyph.letter) != letter
        && char::from_u32(letter).is_some_and(assets::codol_text::is_wide)
}

fn wanted_count() -> usize {
    WANTED
        .read()
        .ok()
        .and_then(|wanted| Some(wanted.as_ref()?.values().map(BTreeSet::len).sum()))
        .unwrap_or(0)
}

fn wanted_at(pixel_height: i32) -> Vec<char> {
    WANTED
        .read()
        .ok()
        .and_then(|wanted| Some(wanted.as_ref()?.get(&pixel_height)?.iter().copied().collect()))
        .unwrap_or_default()
}

/// CoD Online's Chinese font, once its worker has rebuilt it.
pub(crate) fn chinese_font() -> Option<&'static FontVec> {
    static FONT: std::sync::OnceLock<Option<FontVec>> = std::sync::OnceLock::new();
    if let Some(font) = FONT.get() {
        return font.as_ref();
    }
    let bytes = assets::codol_font::chinese_menu_font_ready()?;
    FONT.get_or_init(|| FontVec::try_from_vec(bytes.as_ref().clone()).ok())
        .as_ref()
}

const FIRST: u32 = 0x20;
const COUNT: u32 = 0x60;
/// Atlas pixels per font pixel, for crisp glyphs when the HUD scales text up.
const OVERSAMPLE: f32 = 2.0;

/// Rasterize printable ASCII into an atlas with retail-shaped metrics, and
/// `wide`'s characters (in code order) from its font after it.
fn synthesize(
    font: &FontVec,
    wide: Option<(&FontVec, &[char])>,
    pixel_height: i32,
    material: &str,
) -> (FontDef, Image) {
    let cell = (pixel_height as f32 * OVERSAMPLE * 1.5).ceil() as u32 + 2;
    let (wide_font, wide) = wide.map_or((font, &[][..]), |(font, chars)| (font, chars));
    let count = COUNT + wide.len() as u32;
    let cols = if wide.is_empty() { 16u32 } else { 32 };
    let rows = count.div_ceil(cols);
    let (width, height) = (cols * cell, rows * cell);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel[..3].fill(255);
    }
    let mut glyphs = Vec::with_capacity(count as usize);
    for index in 0..count {
        let extra = index.checked_sub(COUNT).map(|i| wide[i as usize]);
        let font = if extra.is_some() { wide_font } else { font };
        let scaled = font.as_scaled(PxScale::from(pixel_height as f32 * OVERSAMPLE));
        let ascent = scaled.ascent();
        let letter = extra.map_or(FIRST + index, u32::from);
        let ch = char::from_u32(letter).unwrap_or(' ');
        let id = scaled.glyph_id(ch);
        let advance = scaled.h_advance(id) / OVERSAMPLE;
        let (cx, cy) = ((index % cols) * cell, (index / cols) * cell);
        let glyph = id.with_scale_and_position(scaled.scale(), ab_glyph::point(0.0, ascent));
        let mut capture = GlyphCapture {
            letter: letter as u16,
            x0: 0,
            y0: 0,
            dx: advance.round().clamp(0.0, 255.0) as u8,
            pixel_width: 0,
            pixel_height: 0,
            s0: 0.0,
            t0: 0.0,
            s1: 0.0,
            t1: 0.0,
        };
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            let (gw, gh) = (bounds.width().ceil() as u32, bounds.height().ceil() as u32);
            if gw > 0 && gh > 0 && gw < cell && gh < cell {
                outline.draw(|x, y, coverage| {
                    let (px, py) = (cx + 1 + x, cy + 1 + y);
                    if px < width && py < height {
                        let at = ((py * width + px) * 4 + 3) as usize;
                        rgba[at] = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                });
                capture.x0 = (bounds.min.x / OVERSAMPLE).round().clamp(-128.0, 127.0) as i8;
                capture.y0 = ((bounds.min.y - ascent) / OVERSAMPLE)
                    .round()
                    .clamp(-128.0, 127.0) as i8;
                capture.pixel_width = (gw as f32 / OVERSAMPLE).ceil().min(255.0) as u8;
                capture.pixel_height = (gh as f32 / OVERSAMPLE).ceil().min(255.0) as u8;
                let span_w = capture.pixel_width as f32 * OVERSAMPLE;
                let span_h = capture.pixel_height as f32 * OVERSAMPLE;
                capture.s0 = (cx + 1) as f32 / width as f32;
                capture.t0 = (cy + 1) as f32 / height as f32;
                capture.s1 = (cx as f32 + 1.0 + span_w) / width as f32;
                capture.t1 = (cy as f32 + 1.0 + span_h) / height as f32;
            }
        }
        glyphs.push(capture);
    }
    let def = FontDef {
        name: material.to_owned(),
        pixel_height,
        material: material.to_owned(),
        glow_material: material.to_owned(),
        glyphs,
    };
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    image.sampler = ImageSampler::linear();
    (def, image)
}

/// Stands in for a font path: CoD Online's own HUD face for the text that
/// keeps MW2's layout.
const CODOL_TEXT: &str = "codol:text";
const CODOL_TITLE: &str = "codol:title";

fn load(path: &str) -> Option<FontVec> {
    if let Some(face) = assets::codol_font::choice(path) {
        let bytes = assets::codol_font::hud_fonts_ready()?[face].clone();
        return FontVec::try_from_vec(bytes).ok();
    }
    let bytes = std::fs::read(path).ok()?;
    FontVec::try_from_vec_and_index(bytes, 0).ok()
}

/// Matches read in the language chosen for CoD Online: its own strings answer
/// for MW2's names in Chinese.
pub(crate) fn sync_match_language(
    settings: Res<frame::GameSettings>,
    strings: Option<ResMut<assets::PreparedLocalizedStrings>>,
    mut applied: Local<Option<bool>>,
) {
    let texts = (diag::edition::is_cod_online() && settings.codol_chinese)
        .then(assets::codol_text::chinese_strings)
        .flatten();
    assets::codol_text::set_chinese(texts.is_some());
    let Some(mut strings) = strings else {
        *applied = None;
        return;
    };
    if *applied != Some(texts.is_some()) || strings.is_changed() {
        *applied = Some(texts.is_some());
        strings.bypass_change_detection().0.set_language(texts);
    }
}

/// Rebuild the swaps when the font options or the menu catalog change.
pub(crate) fn sync_hud_fonts(
    settings: Res<frame::GameSettings>,
    catalog: Option<Res<MenuCatalog>>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut applied: Local<Option<(String, String, String, usize, usize, &'static str, usize)>>,
    mut made: Local<HashMap<(String, i32), (usize, Arc<FontDef>)>>,
) {
    let Some(catalog) = catalog else {
        return;
    };
    let hud = settings.font_hud.clone();
    let scoreboard = if settings.font_scoreboard.is_empty() {
        hud.clone()
    } else {
        settings.font_scoreboard.clone()
    };
    let popups = if settings.font_popups.is_empty() {
        hud.clone()
    } else {
        settings.font_popups.clone()
    };
    let mut fonts = [hud, scoreboard, popups];
    let wide_font = assets::codol_text::chinese().then(chinese_font).flatten();
    if (crate::codol_hud::active() || wide_font.is_some())
        && assets::codol_font::hud_fonts_ready().is_some()
    {
        for (font, own) in fonts.iter_mut().zip([CODOL_TEXT, CODOL_TEXT, CODOL_TITLE]) {
            // "The map's own font" is CoD Online's here. The other games'
            // fonts have no Chinese.
            if font.is_empty()
                || font == assets::game_fonts::MAP_FONT_KEY
                || (wide_font.is_some() && assets::game_fonts::is_game_font_key(font))
            {
                *font = own.to_owned();
            }
        }
    }
    let map_prefix = hud_images.map_namespace().as_str();
    // On CoD Online's maps "determined by map" means its own fonts too.
    if map_prefix == assets::AssetNamespace::Codol.as_str() {
        for (font, own) in fonts.iter_mut().zip([CODOL_TEXT, CODOL_TEXT, CODOL_TITLE]) {
            if font == assets::game_fonts::MAP_FONT_KEY {
                *font = own.to_owned();
            }
        }
    }
    // They are read on a worker; until then the text keeps its font.
    let online = fonts.iter().any(|font| assets::codol_font::choice(font).is_some());
    let online_read = online && assets::codol_font::hud_fonts().is_some();
    if online && !online_read {
        return;
    }
    let [hud, scoreboard, popups] = fonts;
    let wants_game_font = [&hud, &scoreboard, &popups]
        .iter()
        .any(|path| assets::game_fonts::is_game_font_key(path));
    if wants_game_font {
        assets::game_fonts::ensure_game_fonts_loading();
    }
    // Game fonts load in the background; re-sync once they arrive.
    let game_fonts_loaded = assets::game_fonts::game_fonts().map_or(0, |f| f.len() + 1);
    let key = (
        hud.clone(),
        scoreboard.clone(),
        popups.clone(),
        catalog.fonts.len(),
        if wants_game_font { game_fonts_loaded } else { 0 },
        map_prefix,
        wide_font.map_or(0, |_| wanted_count() + 1),
    );
    if applied.as_ref() == Some(&key) {
        return;
    }
    *applied = Some(key);

    let mut swaps = Swaps::new();
    let mut draw_sources = Swaps::new();
    let mut atlases: HashMap<(String, i32), Arc<FontDef>> = HashMap::new();
    for (slot, path) in [
        (FontSlot::Hud, &hud),
        (FontSlot::Scoreboard, &scoreboard),
        (FontSlot::Popups, &popups),
    ] {
        if path.is_empty() {
            continue;
        }
        if assets::game_fonts::is_game_font_key(path) {
            let by_map = path == assets::game_fonts::MAP_FONT_KEY;
            if by_map && map_prefix == "iw4" {
                // MW2 maps keep the retail fonts.
                continue;
            }
            let fixed = (!by_map).then(|| assets::game_fonts::game_font(path)).flatten();
            if !by_map && fixed.is_none() {
                if game_fonts_loaded > 0 {
                    diag::warn!(Ui, "hud font {path}: not among the loaded game fonts");
                }
                continue;
            }
            for (name, def) in &catalog.fonts {
                let game = match &fixed {
                    Some(game) => game.clone(),
                    None => match assets::game_fonts::map_font_for(map_prefix, name) {
                        Some(game) => game,
                        None => continue,
                    },
                };
                let key = game.key.clone();
                if !atlases.contains_key(&(key.clone(), 0)) {
                    hud_images
                        .insert_runtime(&game.def.material, images.add(atlas_image(&game.atlas)));
                    diag::info!(
                        Ui,
                        "hud font {}: {} glyphs, {}px, atlas {}x{} from {}",
                        game.label,
                        game.def.glyphs.len(),
                        game.def.pixel_height,
                        game.atlas.width,
                        game.atlas.height,
                        game.atlas.source
                    );
                    atlases.insert((key.clone(), 0), Arc::new(game.def.clone()));
                }
                // The draw scale assumes the retail font's pixel height, so the
                // game font's metrics are restated at that height.
                let atlas = atlases
                    .entry((key, def.pixel_height))
                    .or_insert_with(|| Arc::new(at_pixel_height(&game.def, def.pixel_height)))
                    .clone();
                swaps.insert((slot, name.to_ascii_lowercase()), atlas);
                draw_sources.insert((slot, name.to_ascii_lowercase()), Arc::new(game.def.clone()));
            }
            continue;
        }
        let Some(font) = load(path) else {
            diag::warn!(Ui, "hud font {path}: could not load");
            continue;
        };
        for (name, def) in &catalog.fonts {
            let wide = wide_font.map(|font| (font, wanted_at(def.pixel_height)));
            let count = wide.as_ref().map_or(0, |(_, chars)| chars.len());
            let key = (path.clone(), def.pixel_height);
            if let Some((made_with, atlas)) = made.get(&key)
                && *made_with == count
            {
                atlases.entry(key.clone()).or_insert_with(|| atlas.clone());
            }
            let atlas = atlases
                .entry(key.clone())
                .or_insert_with(|| {
                    let material = format!("iw4l_font/{}/{}", atlases_id(path), def.pixel_height);
                    let (swapped, image) = synthesize(
                        &font,
                        wide.as_ref().map(|(font, chars)| (*font, chars.as_slice())),
                        def.pixel_height,
                        &material,
                    );
                    hud_images.insert_runtime(&material, images.add(image));
                    Arc::new(swapped)
                })
                .clone();
            made.insert(key, (count, atlas.clone()));
            swaps.insert((slot, name.to_ascii_lowercase()), atlas);
        }
    }
    diag::info!(Ui, "hud fonts: {} swapped font entries", swaps.len());
    if let Ok(mut shared) = SWAPS.write() {
        *shared = Some(swaps);
    }
    if let Ok(mut shared) = DRAW_SOURCES.write() {
        *shared = Some(draw_sources);
    }
}

/// `font` with its glyph metrics restated for `pixel_height`; the atlas
/// coordinates are unchanged.
fn at_pixel_height(font: &FontDef, pixel_height: i32) -> FontDef {
    if font.pixel_height <= 0 || pixel_height <= 0 || font.pixel_height == pixel_height {
        return font.clone();
    }
    let ratio = pixel_height as f32 / font.pixel_height as f32;
    let signed = |v: i8| (f32::from(v) * ratio).round().clamp(-128.0, 127.0) as i8;
    let unsigned = |v: u8| (f32::from(v) * ratio).round().clamp(0.0, 255.0) as u8;
    let mut scaled = font.clone();
    scaled.pixel_height = pixel_height;
    for glyph in &mut scaled.glyphs {
        glyph.x0 = signed(glyph.x0);
        glyph.y0 = signed(glyph.y0);
        glyph.dx = unsigned(glyph.dx);
        glyph.pixel_width = unsigned(glyph.pixel_width);
        glyph.pixel_height = unsigned(glyph.pixel_height);
    }
    scaled
}

/// A game font's decoded atlas as a GPU image, sampled like the synthesized
/// atlases.
fn atlas_image(atlas: &assets::ZoneUiImage) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: atlas.width,
            height: atlas.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        atlas.rgba.as_ref().clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

fn atlases_id(path: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

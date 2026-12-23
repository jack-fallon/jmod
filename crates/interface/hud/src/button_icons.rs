//! Controller button icons in HUD text. While a controller is in hand the
//! prompts carry `frame::PROMPT_GLYPHS`; text drawing puts the chosen
//! console's icon in their place. The Xbox 360 and PS3 styles use MW2's own
//! console button art, which IW4x ships in `iw4x/iw4x_00.iwd` beside the
//! game; other styles, or those two without IW4x, load the Kenney "Input
//! Prompts" pack (CC0). Without either the Xbox and PlayStation styles draw
//! built-in icons (`button_glyphs`), and the rest spell out the console's
//! button names.
//!
//! The pack is looked up in `JMOD_PROMPTS`, `~/.config/iw4l/prompts`, and
//! `Data/prompts/kenney` above the executable or working directory.

use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;

use crate::images::HudImages;

/// Every prompt: `frame::PROMPT_GLYPHS`, then `frame::MORE_PROMPT_GLYPHS`.
const PROMPTS: usize = frame::PROMPT_GLYPHS.len() + frame::MORE_PROMPT_GLYPHS.len();
/// The first group, which every console style has icons for.
const FIRST: usize = frame::PROMPT_GLYPHS.len();

static ICONS: RwLock<[Option<String>; PROMPTS]> = RwLock::new([const { None }; PROMPTS]);
static STYLE: AtomicUsize = AtomicUsize::new(0);
/// Whether the chosen style is a PlayStation one.
static PLAYSTATION: AtomicBool = AtomicBool::new(false);

/// The PS3 HUD d-pad, drawn in place of the Xbox 360 one for PlayStation
/// styles. Also the name MW2's `dpad_hd` menu asks for.
pub(crate) const PS3_HUD_DPAD: &str = "hud_dpad_ps3";

/// IW4x's console button images for [use/reload, d-pad up, down, left,
/// right, jump], for the Xbox 360 and PS3 styles.
const XBOX_360_ART: [&str; 6] =
    ["button_x", "dpad_up", "dpad_down", "dpad_left", "dpad_right", "button_a"];
const PS3_ART: [&str; 6] = [
    "button_ps3_square",
    "dpad_ps3_up",
    "dpad_ps3_down",
    "dpad_ps3_left",
    "dpad_ps3_right",
    "button_ps3_cross",
];

/// The same for `frame::MORE_PROMPT_GLYPHS`.
const XBOX_360_MORE_ART: [&str; 8] = [
    "button_rshldr",
    "button_lshldr",
    "button_rtrig",
    "button_ltrig",
    "button_b",
    "button_y",
    "button_rstick2",
    "button_lstick2",
];
const PS3_MORE_ART: [&str; 8] = [
    "button_ps3_r1",
    "button_ps3_l1",
    "button_ps3_r2",
    "button_ps3_l2",
    "button_ps3_circle",
    "button_ps3_triangle",
    "button_ps3_r3",
    "button_ps3_l3",
];

/// Whether the HUD shows PlayStation buttons.
pub(crate) fn playstation() -> bool {
    PLAYSTATION.load(Ordering::Relaxed)
}

/// Which prompt a character stands for, if it is a prompt glyph.
pub(crate) fn prompt_index(c: char) -> Option<usize> {
    frame::PROMPT_GLYPHS
        .iter()
        .chain(&frame::MORE_PROMPT_GLYPHS)
        .position(|&glyph| glyph == c)
}

/// The chosen console's icons and names for the buttons past the first group.
fn more_prompts() -> &'static frame::MorePrompts {
    if playstation() {
        &frame::PLAYSTATION_MORE_PROMPTS
    } else {
        &frame::XBOX_MORE_PROMPTS
    }
}

/// The console's name for prompt `index`.
fn prompt_text(index: usize) -> &'static str {
    let style =
        &frame::CONTROLLER_PROMPTS[STYLE.load(Ordering::Relaxed) % frame::CONTROLLER_PROMPTS.len()];
    match index.checked_sub(FIRST) {
        None => style.text[index],
        Some(more) => more_prompts().text[more],
    }
}

/// The loaded icon material for prompt `index`.
pub(crate) fn icon_material(index: usize) -> Option<String> {
    ICONS.read().ok()?.get(index)?.clone()
}

/// Icon edge in font pixels for a font of `pixel_height`.
pub(crate) fn icon_size(pixel_height: i32) -> f32 {
    pixel_height as f32 * 1.4
}

/// Horizontal advance of an icon in font pixels.
pub(crate) fn icon_advance(pixel_height: i32) -> i32 {
    icon_size(pixel_height).round() as i32 + 1
}

/// `text` in the language matches read in, with every prompt glyph that has
/// no icon spelled out as the console's button name. Borrows when there is
/// nothing to replace.
pub(crate) fn spell_missing(text: &str) -> std::borrow::Cow<'_, str> {
    match assets::codol_text::shown(text) {
        std::borrow::Cow::Borrowed(text) => spelled(text),
        std::borrow::Cow::Owned(text) => spelled(&text).into_owned().into(),
    }
}

fn spelled(text: &str) -> std::borrow::Cow<'_, str> {
    let missing = |c: char| prompt_index(c).is_some_and(|index| icon_material(index).is_none());
    if !text.chars().any(missing) {
        return text.into();
    }
    text.chars()
        .map(|c| match prompt_index(c) {
            Some(index) if missing(c) => prompt_text(index).to_owned(),
            _ => c.to_string(),
        })
        .collect::<String>()
        .into()
}

fn pack_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(dir) = std::env::var_os("JMOD_PROMPTS") {
        roots.push(PathBuf::from(dir));
    }
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".config/iw4l/prompts"));
    }
    let starts = [std::env::current_exe().ok(), std::env::current_dir().ok()];
    for start in starts.into_iter().flatten() {
        for dir in start.ancestors() {
            roots.push(dir.join("Data/prompts/kenney"));
        }
    }
    roots
}

fn load_icon(path: &std::path::Path) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    Image::from_buffer(
        &bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .map_err(|error| diag::warn!(Ui, "button icon {}: {error}", path.display()))
    .ok()
}

/// IW4x's folder: beside the game when the games root is MW2's own folder,
/// or inside one of the game folders when the root holds several games
/// (`assets/mw2_game_files_macos/iw4x`).
fn iw4x_dir(games_root: &std::path::Path) -> Option<PathBuf> {
    let direct = games_root.join("iw4x");
    if direct.is_dir() {
        return Some(direct);
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(games_root)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join("iw4x"))
        .filter(|dir| dir.is_dir())
        .collect();
    children.sort();
    children.into_iter().next()
}

/// An image from IW4x's IWDs beside the game, if IW4x is installed.
fn iw4x_image(games_root: &std::path::Path, name: &str) -> Option<Image> {
    let dir = iw4x_dir(games_root)?;
    let (width, height, rgba) = match assets::decode_ui_image_from_main(&dir, name) {
        Ok(Some(image)) => image,
        Ok(None) => return None,
        Err(error) => {
            diag::warn!(Ui, "button icon {name} from {}: {error}", dir.display());
            return None;
        }
    };
    let mut image = Image::new(
        bevy::render::render_resource::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        rgba,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    image.sampler = ImageSampler::linear();
    Some(image)
}

fn builtin_icon(family: crate::button_glyphs::Family, index: usize) -> Image {
    let size = crate::button_glyphs::SIZE;
    let mut image = Image::new(
        bevy::render::render_resource::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        crate::button_glyphs::draw(family, index),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// Load the icons of the chosen console whenever the setting changes.
pub(crate) fn sync_button_icons(
    settings: Res<frame::GameSettings>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut applied: Local<Option<(usize, bool)>>,
) {
    let style_index = usize::from(settings.hud_prompt_style()) % frame::CONTROLLER_PROMPTS.len();
    // The games root arrives after startup; IW4x's art is found under it.
    let key = (style_index, hud_images.has_games_root());
    if *applied == Some(key) {
        return;
    }
    *applied = Some(key);
    STYLE.store(style_index, Ordering::Relaxed);
    let style = &frame::CONTROLLER_PROMPTS[style_index];
    let family = crate::button_glyphs::Family::of(style.label);
    PLAYSTATION.store(
        family == Some(crate::button_glyphs::Family::PlayStation),
        Ordering::Relaxed,
    );
    let games_root = hud_images.games_root().to_path_buf();
    if let Some(image) = iw4x_image(&games_root, PS3_HUD_DPAD) {
        hud_images.insert_runtime(PS3_HUD_DPAD, images.add(image));
    }
    let console_art = match style.label {
        "Xbox 360" => Some((XBOX_360_ART, XBOX_360_MORE_ART)),
        "PS3" => Some((PS3_ART, PS3_MORE_ART)),
        _ => None,
    };
    let mut loaded: [Option<String>; PROMPTS] = Default::default();
    if let Some((first, more)) = console_art {
        for (slot, name) in loaded.iter_mut().zip(first.into_iter().chain(more)) {
            if let Some(image) = iw4x_image(&games_root, name) {
                let material = format!("iw4l_prompt/{style_index}/{name}");
                hud_images.insert_runtime(&material, images.add(image));
                *slot = Some(material);
            }
        }
        if loaded[..FIRST].iter().all(Option::is_some) {
            diag::info!(Ui, "button prompts: {} (IW4x console art)", style.label);
            if let Ok(mut icons) = ICONS.write() {
                *icons = loaded;
            }
            return;
        }
        loaded = Default::default();
    }
    let folder = pack_roots()
        .into_iter()
        .map(|root| root.join(style.folder).join("Double"))
        .find(|dir| dir.is_dir());
    match &folder {
        Some(folder) => {
            for (slot, file) in loaded.iter_mut().zip(style.icons.into_iter().chain(more_prompts().icons)) {
                if let Some(image) = load_icon(&folder.join(file)) {
                    let material = format!("iw4l_prompt/{style_index}/{file}");
                    hud_images.insert_runtime(&material, images.add(image));
                    *slot = Some(material);
                }
            }
            let count = loaded.iter().flatten().count();
            diag::info!(Ui, "button prompts: {} ({count}/{PROMPTS} icons)", style.label);
        }
        None => match family {
            Some(family) => {
                for (index, slot) in loaded.iter_mut().enumerate().take(FIRST) {
                    let material = format!("iw4l_prompt/{style_index}/builtin{index}");
                    hud_images.insert_runtime(&material, images.add(builtin_icon(family, index)));
                    *slot = Some(material);
                }
                diag::info!(Ui, "button prompts: {} (built-in icons)", style.label);
            }
            None => diag::info!(
                Ui,
                "button prompts: {} icons not installed, using button names",
                style.label
            ),
        },
    }
    if let Ok(mut icons) = ICONS.write() {
        *icons = loaded;
    }
}

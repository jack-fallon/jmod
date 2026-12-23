//! Drawing for CoD Online's HUD: shapes, pictures and its own fonts, placed
//! on a 2000x1125 layout that keeps its distance to the screen's edges.

use std::collections::{BTreeSet, HashMap};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use assets::AssetNamespace;
use assets::codol_font::HudFace;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::draw2d::{Draw2dProvenance, Draw2dQuad};
use crate::images::{HUD_CHROME_NAMESPACE, HudImages};

pub(super) type Rgba = [f32; 4];

const LAYOUT: [f32; 2] = [2000.0, 1125.0];
/// Atlas pixels per HUD pixel: a Retina window has two.
const OVERSAMPLE: f32 = 2.0;
const ATLAS_WIDTH: u32 = 1024;
/// Text sizes kept before the oldest atlases are dropped (a window resize
/// makes a new set).
const MAX_ATLASES: usize = 40;

const FADE: &str = "codol_hud/fade";

/// The screen the layout is fitted to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Screen {
    pub w: f32,
    pub h: f32,
    /// Pixels per layout unit.
    pub unit: f32,
}

impl Screen {
    pub(super) fn new(w: f32, h: f32, scale: f32) -> Self {
        Self {
            w,
            h,
            unit: h / LAYOUT[1] * scale,
        }
    }
}

/// Which screen edge a part of the layout keeps its distance to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Side {
    Start,
    Middle,
    End,
}

impl Side {
    fn origin(self, screen: f32, layout: f32, unit: f32) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Middle => (screen - layout * unit) * 0.5,
            Self::End => screen - layout * unit,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

struct Glyph {
    /// Top left from the pen on the baseline, and size, in atlas pixels.
    rect: [f32; 4],
    uv: [f32; 4],
    advance: f32,
}

struct Atlas {
    material: String,
    glyphs: HashMap<char, Glyph>,
}

/// One size's atlases: the face's Latin characters, and the Chinese ones
/// drawn so far.
struct Glyphs<'a> {
    latin: &'a Atlas,
    wide: Option<&'a Atlas>,
}

impl Glyphs<'_> {
    /// A character's glyph and its atlas's material.
    fn get(&self, c: char) -> Option<(&Glyph, &str)> {
        [Some(self.latin), self.wide]
            .into_iter()
            .flatten()
            .find_map(|atlas| Some((atlas.glyphs.get(&c)?, atlas.material.as_str())))
    }
}

/// CoD Online's faces and their atlases, one per size in use.
#[derive(Default)]
pub(crate) struct HudFonts {
    faces: Option<[(FontVec, f32); 3]>,
    atlases: HashMap<(HudFace, u32), Atlas>,
    /// The Chinese font's, by size.
    wide: HashMap<u32, Atlas>,
    fade: bool,
}

impl HudFonts {
    /// Whether the faces are read from the install (a worker does it).
    pub(super) fn ready(&mut self) -> bool {
        if self.faces.is_none()
            && let Some(bytes) = assets::codol_font::hud_fonts_ready()
        {
            let mut faces = Vec::new();
            for bytes in bytes {
                let Ok(font) = FontVec::try_from_vec(bytes.clone()) else {
                    return false;
                };
                let cap = cap_height(&font);
                faces.push((font, cap));
            }
            self.faces = faces.try_into().ok();
        }
        self.faces.is_some()
    }

    /// The atlases for `text` whose capitals stand `cap` HUD pixels tall.
    fn atlas(
        &mut self,
        face: HudFace,
        cap: f32,
        text: &str,
        hud_images: &mut HudImages,
        images: &mut Assets<Image>,
    ) -> Option<(Glyphs<'_>, f32)> {
        let size = (cap * OVERSAMPLE).round().clamp(6.0, 200.0) as u32;
        if !self.atlases.contains_key(&(face, size)) {
            if self.atlases.len() >= MAX_ATLASES {
                self.atlases.clear();
            }
            let (font, ratio) = &self.faces.as_ref()?[face as usize];
            let material = format!("codol_hud/{face:?}/{size}");
            let (atlas, image) = rasterize(font, size as f32 / ratio, material, latin());
            hud_images.insert_runtime(&atlas.material, images.add(image));
            self.atlases.insert((face, size), atlas);
        }
        if assets::codol_text::chinese() && !text.is_ascii() {
            self.add_wide(size, text, hud_images, images);
        }
        let glyphs = Glyphs {
            latin: self.atlases.get(&(face, size))?,
            wide: self.wide.get(&size),
        };
        // Drawn at the atlas's own size, so its pixels land one to one.
        Some((glyphs, 1.0 / OVERSAMPLE))
    }

    /// Adds the Chinese characters of `text` that `size` does not have yet.
    fn add_wide(
        &mut self,
        size: u32,
        text: &str,
        hud_images: &mut HudImages,
        images: &mut Assets<Image>,
    ) {
        let Some(font) = crate::font_swap::chinese_font() else {
            return;
        };
        let had = self.wide.get(&size);
        let new: BTreeSet<char> = text
            .chars()
            .filter(|c| assets::codol_text::is_wide(*c) && font.glyph_id(*c).0 != 0)
            .filter(|c| had.is_none_or(|atlas| !atlas.glyphs.contains_key(c)))
            .collect();
        if new.is_empty() {
            return;
        }
        let all: Vec<char> = had
            .into_iter()
            .flat_map(|atlas| atlas.glyphs.keys().copied())
            .chain(new)
            .collect();
        if self.wide.len() >= MAX_ATLASES {
            self.wide.clear();
        }
        let ratio = self
            .faces
            .as_ref()
            .map_or(0.7, |faces| faces[HudFace::Text as usize].1);
        let material = format!("codol_hud/wide/{size}");
        let (atlas, image) = rasterize(font, size as f32 / ratio, material, all.into_iter());
        hud_images.insert_runtime(&atlas.material, images.add(image));
        self.wide.insert(size, atlas);
    }
}

/// A capital's height at scale 1.
fn cap_height(font: &FontVec) -> f32 {
    const PROBE: f32 = 100.0;
    let scaled = font.as_scaled(PxScale::from(PROBE));
    scaled
        .outline_glyph(scaled.scaled_glyph('H'))
        .map_or(0.7, |outline| outline.px_bounds().height() / PROBE)
        .max(0.1)
}

/// The characters every face's atlas has.
fn latin() -> impl Iterator<Item = char> {
    (0x20u32..0x250)
        .chain(0x2010..0x2045)
        .filter_map(char::from_u32)
}

fn rasterize(
    font: &FontVec,
    size: f32,
    material: String,
    chars: impl Iterator<Item = char>,
) -> (Atlas, Image) {
    let scaled = font.as_scaled(PxScale::from(size));
    let mut glyphs = HashMap::new();
    let mut placed = Vec::new();
    let (mut x, mut y, mut row) = (1u32, 1u32, 0u32);
    for ch in chars {
        let id = scaled.glyph_id(ch);
        if id.0 == 0 && ch != ' ' {
            continue;
        }
        let mut glyph = Glyph {
            rect: [0.0; 4],
            uv: [0.0; 4],
            advance: scaled.h_advance(id),
        };
        if let Some(outline) = scaled.outline_glyph(id.with_scale(scaled.scale())) {
            let bounds = outline.px_bounds();
            let (w, h) = (bounds.width().ceil() as u32, bounds.height().ceil() as u32);
            if x + w + 1 > ATLAS_WIDTH {
                (x, y, row) = (1, y + row + 1, 0);
            }
            glyph.rect = [bounds.min.x, bounds.min.y, w as f32, h as f32];
            placed.push((ch, outline, x, y));
            x += w + 1;
            row = row.max(h);
        }
        glyphs.insert(ch, glyph);
    }
    let height = y + row + 1;
    let mut rgba = [255u8, 255, 255, 0].repeat((ATLAS_WIDTH * height) as usize);
    for (ch, outline, left, top) in placed {
        outline.draw(|px, py, coverage| {
            let at = (((top + py) * ATLAS_WIDTH + left + px) * 4 + 3) as usize;
            if let Some(alpha) = rgba.get_mut(at) {
                *alpha = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
        if let Some(glyph) = glyphs.get_mut(&ch) {
            let (w, h) = (ATLAS_WIDTH as f32, height as f32);
            glyph.uv = [
                left as f32 / w,
                top as f32 / h,
                (left as f32 + glyph.rect[2]) / w,
                (top as f32 + glyph.rect[3]) / h,
            ];
        }
    }
    (Atlas { material, glyphs }, image(ATLAS_WIDTH, height, rgba))
}

fn image(width: u32, height: u32, rgba: Vec<u8>) -> Image {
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
    image
}

/// A run of text in one colour, or a controller button's icon.
#[derive(Debug, PartialEq)]
enum Piece {
    Text { text: String, key: bool },
    Icon(usize),
}

/// Splits HUD text at its colour codes and button glyphs: `^7` returns to the
/// text's own colour, any other code marks a key's name.
fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut run = String::new();
    let mut key = false;
    let mut chars = text.chars().peekable();
    let flush = |run: &mut String, key: bool, out: &mut Vec<Piece>| {
        if !run.is_empty() {
            out.push(Piece::Text {
                text: std::mem::take(run),
                key,
            });
        }
    };
    while let Some(c) = chars.next() {
        if c == '^' && chars.peek().is_some_and(char::is_ascii_digit) {
            flush(&mut run, key, &mut out);
            key = chars.next() != Some('7');
        } else if let Some(index) = crate::button_icons::prompt_index(c) {
            flush(&mut run, key, &mut out);
            out.push(Piece::Icon(index));
        } else {
            run.push(c);
        }
    }
    flush(&mut run, key, &mut out);
    out
}

pub(super) struct Painter<'a> {
    pub quads: Vec<Draw2dQuad>,
    screen: Screen,
    origin: [f32; 2],
    alpha: f32,
    fonts: &'a mut HudFonts,
    pub hud_images: &'a mut HudImages,
    images: &'a mut Assets<Image>,
}

impl<'a> Painter<'a> {
    pub(super) fn new(
        screen: Screen,
        fonts: &'a mut HudFonts,
        hud_images: &'a mut HudImages,
        images: &'a mut Assets<Image>,
    ) -> Self {
        if !fonts.fade {
            fonts.fade = true;
            let rgba = (0..64u32)
                .flat_map(|x| [255, 255, 255, (255 - x * 255 / 63) as u8])
                .collect();
            hud_images.insert_runtime(FADE, images.add(image(64, 1, rgba)));
        }
        Self {
            quads: Vec::new(),
            screen,
            origin: [0.0; 2],
            alpha: 1.0,
            fonts,
            hud_images,
            images,
        }
    }

    /// Fits what is drawn next to these screen edges, at `alpha`.
    pub(super) fn anchor(&mut self, horz: Side, vert: Side, alpha: f32) {
        let Screen { w, h, unit } = self.screen;
        self.origin = [
            horz.origin(w, LAYOUT[0], unit),
            vert.origin(h, LAYOUT[1], unit),
        ];
        self.alpha = alpha;
    }

    /// Takes the quads drawn since the last call.
    pub(super) fn take(&mut self) -> Vec<Draw2dQuad> {
        std::mem::take(&mut self.quads)
    }

    fn px(&self, p: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + p[0] * self.screen.unit,
            self.origin[1] + p[1] * self.screen.unit,
        ]
    }

    /// A layout rectangle in HUD pixels: left, top, width, height.
    pub(super) fn pixels(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [px, py] = self.px([x, y]);
        [px, py, w * self.screen.unit, h * self.screen.unit]
    }

    fn push(
        &mut self,
        xy: [[f32; 2]; 4],
        st: [[f32; 2]; 4],
        color: Rgba,
        ns: AssetNamespace,
        material: &str,
        clip: Option<[f32; 4]>,
    ) {
        let [r, g, b, a] = color;
        self.quads.push(Draw2dQuad {
            xy,
            st,
            color: [r, g, b, a * self.alpha],
            material: material.to_owned(),
            material_namespace: ns,
            provenance: Draw2dProvenance::CgDraw { site: "codol_hud" },
            layer: 1,
            clip,
        });
    }

    /// Four layout corners, clockwise from the top left.
    pub(super) fn shape(&mut self, corners: [[f32; 2]; 4], color: Rgba) {
        let xy = corners.map(|p| self.px(p));
        self.push(xy, UNIT_ST, color, HUD_CHROME_NAMESPACE, "white", None);
    }

    pub(super) fn rect(&mut self, [x, y, w, h]: [f32; 4], color: Rgba) {
        self.shape(corners(x, y, w, h), color);
    }

    /// A rectangle fading out to the right, or to the left.
    pub(super) fn fade(&mut self, [x, y, w, h]: [f32; 4], color: Rgba, to_left: bool) {
        let xy = corners(x, y, w, h).map(|p| self.px(p));
        let st = if to_left {
            [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
        } else {
            UNIT_ST
        };
        self.push(xy, st, color, HUD_CHROME_NAMESPACE, FADE, None);
    }

    /// The outline of a rectangle, inside it.
    pub(super) fn frame(&mut self, [x, y, w, h]: [f32; 4], line: f32, color: Rgba) {
        self.rect([x, y, w, line], color);
        self.rect([x, y + h - line, w, line], color);
        self.rect([x, y + line, line, h - line * 2.0], color);
        self.rect([x + w - line, y + line, line, h - line * 2.0], color);
    }

    pub(super) fn has(&mut self, ns: AssetNamespace, material: &str) -> bool {
        !material.is_empty() && self.hud_images.get(ns, material, self.images).is_some()
    }

    /// A picture's own size in pixels.
    pub(super) fn picture_size(&mut self, ns: AssetNamespace, material: &str) -> Option<[f32; 2]> {
        self.hud_images.ensure_rgba(ns, material);
        let &(w, h, _) = self.hud_images.rgba(ns, material)?;
        (w > 0 && h > 0).then_some([w as f32, h as f32])
    }

    pub(super) fn picture(
        &mut self,
        [x, y, w, h]: [f32; 4],
        ns: AssetNamespace,
        material: &str,
        color: Rgba,
        flip: bool,
    ) {
        let xy = corners(x, y, w, h).map(|p| self.px(p));
        let st = if flip {
            [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]
        } else {
            UNIT_ST
        };
        self.push(xy, st, color, ns, material, None);
    }

    /// The middle of a square picture, cut to a diamond.
    pub(super) fn diamond(
        &mut self,
        [x, y]: [f32; 2],
        half: f32,
        picture: Option<(AssetNamespace, &str)>,
        color: Rgba,
    ) {
        let xy = [[x, y - half], [x + half, y], [x, y + half], [x - half, y]].map(|p| self.px(p));
        let st = [[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]];
        let (ns, material) = picture.unwrap_or((HUD_CHROME_NAMESPACE, "white"));
        self.push(xy, st, color, ns, material, None);
    }

    /// A white copy of one frame of a picture that is a sheet of 8 across.
    pub(super) fn white_frame(
        &mut self,
        ns: AssetNamespace,
        sheet: &str,
        frame: u32,
    ) -> Option<String> {
        let name = format!("codol_hud/white/{sheet}/{frame}");
        if self.has(HUD_CHROME_NAMESPACE, &name) {
            return Some(name);
        }
        self.hud_images.ensure_rgba(ns, sheet);
        let (width, height, rgba) = self.hud_images.rgba(ns, sheet)?;
        let size = width / 8;
        let (left, top) = (frame % 8 * size, frame / 8 * size);
        if size == 0 || top + size > *height {
            return None;
        }
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for y in top..top + size {
            for x in left..left + size {
                let at = ((y * width + x) * 4) as usize;
                let pixel = rgba.get(at..at + 4)?;
                // Blue line art on nothing: its dark blue parts stay shaded.
                let light = 120 + u32::from(pixel[1]) * 135 / 255;
                out.extend([light as u8, light as u8, light as u8, pixel[3]]);
            }
        }
        let handle = self.images.add(image(size, size, out));
        self.hud_images.insert_runtime(&name, handle);
        Some(name)
    }

    /// The map's picture in this HUD's greys: its black ground is left clear
    /// for the panel behind it, buildings are light and outlines white.
    pub(super) fn map_picture(&mut self, ns: AssetNamespace, picture: &str) -> Option<String> {
        let name = format!("codol_hud/map/{picture}");
        if self.has(HUD_CHROME_NAMESPACE, &name) {
            return Some(name);
        }
        self.hud_images.ensure_rgba(ns, picture);
        let (width, height, rgba) = self.hud_images.rgba(ns, picture)?;
        let out = rgba
            .chunks_exact(4)
            .flat_map(|p| map_pixel([p[0], p[1], p[2], p[3]]))
            .collect();
        let handle = self.images.add(image(*width, *height, out));
        self.hud_images.insert_runtime(&name, handle);
        Some(name)
    }

    /// How wide `text` draws, in layout units.
    pub(super) fn width(&mut self, face: HudFace, cap: f32, text: &str) -> f32 {
        let text = &*crate::button_icons::spell_missing(text);
        let unit = self.screen.unit;
        let icon = cap * ICON_SCALE * 1.15;
        let Some((atlas, scale)) =
            self.fonts
                .atlas(face, cap * unit, text, self.hud_images, self.images)
        else {
            return 0.0;
        };
        pieces(text)
            .iter()
            .map(|piece| match piece {
                Piece::Icon(_) => icon,
                Piece::Text { text, .. } => {
                    text.chars()
                        .filter_map(|c| atlas.get(c))
                        .map(|(glyph, _)| glyph.advance)
                        .sum::<f32>()
                        * scale
                        / unit
                }
            })
            .sum()
    }

    /// Draws `text` with capitals `cap` tall standing on `y`.
    pub(super) fn text(
        &mut self,
        face: HudFace,
        cap: f32,
        [x, y]: [f32; 2],
        align: Align,
        color: Rgba,
        text: &str,
    ) {
        self.clipped_text(face, cap, [x, y], align, color, text, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn clipped_text(
        &mut self,
        face: HudFace,
        cap: f32,
        [x, y]: [f32; 2],
        align: Align,
        color: Rgba,
        text: &str,
        clip: Option<[f32; 4]>,
    ) {
        let text = &*crate::button_icons::spell_missing(text);
        let unit = self.screen.unit;
        let left = match align {
            Align::Left => x,
            Align::Center => x - self.width(face, cap, text) * 0.5,
            Align::Right => x - self.width(face, cap, text),
        };
        let clip = clip.map(|rect| {
            let [x, y, w, h] = self.pixels(rect);
            [x, y, x + w, y + h]
        });
        let snap = |v: f32| (v * OVERSAMPLE).round() / OVERSAMPLE;
        let [mut pen, base] = self.px([left, y]).map(snap);
        // Corners, atlas corners, whether it is a key's name, and the atlas.
        type Drawn = ([[f32; 2]; 4], [[f32; 2]; 4], bool, usize);
        let mut glyphs: Vec<Drawn> = Vec::new();
        let mut icons = Vec::new();
        let Some((atlas, scale)) =
            self.fonts
                .atlas(face, cap * unit, text, self.hud_images, self.images)
        else {
            return;
        };
        let materials = [
            atlas.latin.material.clone(),
            atlas
                .wide
                .map_or_else(String::new, |atlas| atlas.material.clone()),
        ];
        for piece in pieces(text) {
            match piece {
                Piece::Icon(index) => {
                    let size = cap * ICON_SCALE * unit;
                    let top = base - cap * unit * 0.5 - size * 0.5;
                    icons.push((index, corners(pen, top, size, size)));
                    pen += size * 1.15;
                }
                Piece::Text { text, key } => {
                    for (glyph, from) in text.chars().filter_map(|c| atlas.get(c)) {
                        let [gx, gy, w, h] = glyph.rect.map(|v| v * scale);
                        if w > 0.0 {
                            let [s0, t0, s1, t1] = glyph.uv;
                            glyphs.push((
                                corners(pen + gx, base + gy, w, h),
                                [[s0, t0], [s1, t0], [s1, t1], [s0, t1]],
                                key,
                                usize::from(from != materials[0]),
                            ));
                        }
                        pen += glyph.advance * scale;
                    }
                }
            }
        }
        // The shadow goes under the whole line, so it never crosses a letter.
        let shadow = (cap * unit * 0.07).max(0.75);
        if color[0] + color[1] + color[2] > 0.9 {
            for &(xy, st, _, from) in &glyphs {
                let xy = xy.map(|[x, y]| [x + shadow, y + shadow]);
                let dark = [0.0, 0.0, 0.0, color[3] * 0.65];
                self.push(xy, st, dark, HUD_CHROME_NAMESPACE, &materials[from], clip);
            }
        }
        for (xy, st, key, from) in glyphs {
            let color = if key {
                [KEY[0], KEY[1], KEY[2], color[3]]
            } else {
                color
            };
            self.push(xy, st, color, HUD_CHROME_NAMESPACE, &materials[from], clip);
        }
        for (index, xy) in icons {
            if let Some(icon) = crate::button_icons::icon_material(index) {
                self.push(
                    xy,
                    UNIT_ST,
                    [1.0, 1.0, 1.0, color[3]],
                    HUD_CHROME_NAMESPACE,
                    &icon,
                    clip,
                );
            }
        }
    }
}

fn map_pixel([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let light = u32::from(r.max(g).max(b));
    let grey = (70 + light * 185 / 200).min(255) as u8;
    let alpha = (light * 7 / 2).min(255) * u32::from(a) / 255;
    [grey, grey, grey, alpha as u8]
}

/// CoD Online's blue, for keys in prompts.
pub(super) const KEY: [f32; 3] = [0.16, 0.62, 0.93];
/// A button icon's height over the capitals'.
const ICON_SCALE: f32 = 1.6;

const UNIT_ST: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

fn corners(x: f32, y: f32, w: f32, h: f32) -> [[f32; 2]; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_its_distance_to_each_edge() {
        // An ultrawide screen: the right edge's parts stay at the right edge.
        let screen = Screen::new(2580.0, 1080.0, 1.0);
        let end = Side::End.origin(screen.w, LAYOUT[0], screen.unit);
        assert!((end + LAYOUT[0] * screen.unit - 2580.0).abs() < 0.01);
        let middle = Side::Middle.origin(screen.w, LAYOUT[0], screen.unit);
        assert!((middle + 1000.0 * screen.unit - 1290.0).abs() < 0.01);
        assert_eq!(Side::Start.origin(screen.w, LAYOUT[0], screen.unit), 0.0);
    }

    #[test]
    fn keys_and_buttons_split_out_of_text() {
        let button = frame::PROMPT_GLYPHS[0];
        let plain = |text: &str, key| Piece::Text {
            text: text.to_owned(),
            key,
        };
        assert_eq!(
            pieces("Press ^34^7 to use"),
            [
                plain("Press ", false),
                plain("4", true),
                plain(" to use", false)
            ]
        );
        assert_eq!(
            pieces(&format!("{button} Reload")),
            [Piece::Icon(0), plain(" Reload", false)]
        );
        assert_eq!(pieces("2^ up"), [plain("2^ up", false)]);
    }
}

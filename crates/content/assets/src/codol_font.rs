//! CoD Online's Chinese menu font, rebuilt as a TrueType font for jmod's
//! menus.
//!
//! CoD Online draws its menus' text with Scaleform: its fonts are vector
//! outlines in the movie `scaleform/fonts_ingame.gfx`, a raw file in its
//! `code_post_gfx_mp` zone. The movie holds FZLanTingHei (every GBK
//! character, Latin too) and FZZongYi. Here the first is read from the
//! player's own install and written out as an in-memory TrueType font:
//! Flash's outlines are quadratic curves, as TrueType's are, so each glyph
//! carries over point for point. Nothing is saved to disk.

use std::sync::{Arc, OnceLock};

/// The movie that carries CoD Online's fonts.
const FONT_MOVIE: &str = "scaleform/fonts_ingame.gfx";
/// Its zones, the patch first.
const FONT_ZONES: [&str; 2] = ["patch_code_post_gfx_mp", "code_post_gfx_mp"];
/// The menu font: the one with every character.
const MENU_FONT: &str = "FZLanTingHei";
/// The family name the rebuilt font goes by.
pub const FAMILY: &str = "CoD Online Hei";

/// Flash's font em square (1024 units of 20 twips) over TrueType's.
const TWIPS_PER_UNIT: f32 = 20.0;
const UNITS_PER_EM: u16 = 1024;

/// The rebuilt font's bytes, made once per process (about a second): `None`
/// when CoD Online is not installed or its font movie cannot be read.
pub fn chinese_menu_font() -> Option<Arc<Vec<u8>>> {
    static FONT: OnceLock<Option<Arc<Vec<u8>>>> = OnceLock::new();
    FONT.get_or_init(|| {
        let started = std::time::Instant::now();
        match build() {
            Ok(bytes) => {
                diag::info!(
                    Ui,
                    "codol font: {MENU_FONT} rebuilt ({} KiB) in {:.0} ms",
                    bytes.len() / 1024,
                    started.elapsed().as_secs_f64() * 1000.0
                );
                Some(Arc::new(bytes))
            }
            Err(error) => {
                diag::warn!(Ui, "codol font: {error}");
                None
            }
        }
    })
    .clone()
}

/// The rebuilt font if it is ready, else starts building it on a worker
/// (once) and returns `None` until it is.
pub fn chinese_menu_font_ready() -> Option<Arc<Vec<u8>>> {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static READY: OnceLock<Option<Arc<Vec<u8>>>> = OnceLock::new();
    if let Some(ready) = READY.get() {
        return ready.clone();
    }
    if !STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        std::thread::Builder::new()
            .name("codol font".into())
            .spawn(|| {
                let _ = READY.set(chinese_menu_font());
            })
            .map_err(|error| diag::warn!(Ui, "codol font: no thread — {error}"))
            .ok();
    }
    None
}

/// The faces CoD Online's HUD is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HudFace {
    /// Names and messages.
    Text,
    /// Announcements.
    Title,
    /// Scores, ammo and the clock.
    Digits,
}

impl HudFace {
    pub const ALL: [Self; 3] = [Self::Text, Self::Title, Self::Digits];

    fn font_name(self) -> &'static str {
        match self {
            Self::Text => MENU_FONT,
            Self::Title => "FZZongYi",
            Self::Digits => "Agency FB",
        }
    }
}

/// CoD Online's fonts in the font picker: the key a setting stores and what
/// the player reads, in `HudFace::ALL` order.
pub const CHOICES: [(&str, &str); 3] = [
    ("codol:text", "CoD Online - Text"),
    ("codol:title", "CoD Online - Titles"),
    ("codol:digits", "CoD Online - Numbers"),
];

/// Which of [`CHOICES`] a font setting names.
pub fn choice(key: &str) -> Option<usize> {
    CHOICES.iter().position(|(own, _)| *own == key)
}

/// "Chinese", as the English menus' language button writes it.
pub const CHINESE_LABEL: &str = "中文";

/// The HUD's fonts in `HudFace::ALL` order: Latin characters and [`CHINESE_LABEL`]'s. The first
/// call starts reading them on a worker; `None` until they are ready, or for
/// good when CoD Online's font movie cannot be read.
pub fn hud_fonts_ready() -> Option<&'static [Vec<u8>; 3]> {
    hud_fonts().flatten()
}

/// [`hud_fonts_ready`], telling "still being read" (`None`) from "not to be
/// had" (`Some(None)`).
pub fn hud_fonts() -> Option<Option<&'static [Vec<u8>; 3]>> {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static READY: OnceLock<Option<[Vec<u8>; 3]>> = OnceLock::new();
    if let Some(ready) = READY.get() {
        return Some(ready.as_ref());
    }
    if !STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        std::thread::Builder::new()
            .name("codol hud fonts".into())
            .spawn(|| {
                let fonts = build_hud_fonts()
                    .map_err(|error| diag::warn!(Ui, "codol hud fonts: {error}"))
                    .ok();
                let _ = READY.set(fonts);
            })
            .map_err(|error| diag::warn!(Ui, "codol hud fonts: no thread — {error}"))
            .ok();
    }
    None
}

fn build_hud_fonts() -> Result<[Vec<u8>; 3], String> {
    let mut fonts = movie_fonts()?;
    let mut out: [Vec<u8>; 3] = Default::default();
    for (slot, face) in out.iter_mut().zip(HudFace::ALL) {
        let name = face.font_name();
        let font = fonts
            .iter_mut()
            .find(|font| font.name.starts_with(name))
            .ok_or_else(|| format!("{name} not in {FONT_MOVIE}"))?;
        font.glyphs
            .retain(|glyph| {
                matches!(glyph.code, 0x20..0x250 | 0x2010..0x2045)
                    || CHINESE_LABEL.encode_utf16().any(|code| code == glyph.code)
            });
        *slot = write_ttf(font);
    }
    Ok(out)
}

fn build() -> Result<Vec<u8>, String> {
    let font = movie_fonts()?
        .into_iter()
        .find(|font| font.name.starts_with(MENU_FONT))
        .ok_or_else(|| format!("{MENU_FONT} not in {FONT_MOVIE}"))?;
    Ok(write_ttf(&font))
}

fn movie_fonts() -> Result<Vec<SwfFont>, String> {
    let root = crate::games_root_from_env().map_err(|error| error.to_string())?;
    let movie = FONT_ZONES
        .iter()
        .find_map(|zone| {
            let found = asset_transport::find_zone_file(&root, &format!("codol:{zone}")).ok()?;
            let bytes = std::fs::read(&found.path).ok()?;
            let image = asset_transport::codol::open_codol_zone(&found.path, &bytes).ok()?;
            raw_file(&image.bytes, FONT_MOVIE)
        })
        .ok_or_else(|| format!("{FONT_MOVIE} not found in CoD Online's zones"))?;
    read_fonts(&movie)
}

/// A raw file's contents from a zone image: its name, then its zlib stream.
/// The header before the name holds the compressed and plain lengths.
fn raw_file(zone: &[u8], name: &str) -> Option<Vec<u8>> {
    let needle: Vec<u8> = name.bytes().chain(std::iter::once(0)).collect();
    let at = zone
        .windows(needle.len())
        .position(|window| window == needle.as_slice())?;
    let header = zone.get(at.checked_sub(16)?..at)?;
    let compressed = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
    let plain = u32::from_le_bytes(header[8..12].try_into().ok()?) as usize;
    let start = at + needle.len();
    let stream = zone.get(start..start.checked_add(compressed)?)?;
    let mut out = Vec::with_capacity(plain);
    let mut decoder = flate2::read::ZlibDecoder::new(stream);
    std::io::Read::read_to_end(&mut decoder, &mut out).ok()?;
    (out.len() == plain).then_some(out)
}

/// One glyph: its character, advance and outline (contours of points in
/// font units, y up, each marked on or off the curve).
struct Glyph {
    code: u16,
    advance: i16,
    contours: Vec<Vec<(i32, i32, bool)>>,
}

struct SwfFont {
    name: String,
    ascent: i16,
    descent: i16,
    leading: i16,
    glyphs: Vec<Glyph>,
}

/// Every `DefineFont3` in an uncompressed Scaleform movie (`GFX`, or Flash's
/// `FWS`).
fn read_fonts(movie: &[u8]) -> Result<Vec<SwfFont>, String> {
    if movie.len() < 8 || !(movie.starts_with(b"GFX") || movie.starts_with(b"FWS")) {
        return Err("the font movie is not an uncompressed Scaleform movie".into());
    }
    // The frame rectangle's size, then the frame rate and count.
    let bits = usize::from(movie[8] >> 3);
    let mut at = 8 + (5 + bits * 4).div_ceil(8) + 4;
    let mut fonts = Vec::new();
    while at + 2 <= movie.len() {
        let head = u16::from_le_bytes([movie[at], movie[at + 1]]);
        at += 2;
        let (tag, mut len) = (head >> 6, usize::from(head & 63));
        if len == 63 {
            let bytes = movie.get(at..at + 4).ok_or("truncated tag")?;
            len = u32::from_le_bytes(bytes.try_into().unwrap_or_default()) as usize;
            at += 4;
        }
        let body = movie.get(at..at + len).ok_or("truncated tag")?;
        at += len;
        match tag {
            0 => break,
            75 => fonts.push(read_font3(body)?),
            _ => {}
        }
    }
    Ok(fonts)
}

/// Reads a `DefineFont3`: outlines in a 20480-unit em, y down.
fn read_font3(body: &[u8]) -> Result<SwfFont, String> {
    let short = || "DefineFont3 cut short".to_owned();
    let u16_at = |at: usize| {
        body.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or_else(short)
    };
    let u32_at = |at: usize| {
        body.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(short)
    };
    let flags = *body.get(2).ok_or_else(short)?;
    let (has_layout, wide_offsets, wide_codes) =
        (flags & 0x80 != 0, flags & 0x08 != 0, flags & 0x04 != 0);
    let name_len = usize::from(*body.get(4).ok_or_else(short)?);
    let name = String::from_utf8_lossy(body.get(5..5 + name_len).ok_or_else(short)?)
        .trim_end_matches('\0')
        .to_owned();
    let mut at = 5 + name_len;
    let count = usize::from(u16_at(at)?);
    at += 2;
    let table = at;
    let offset = |i: usize| -> Result<usize, String> {
        Ok(if wide_offsets {
            u32_at(table + i * 4)? as usize
        } else {
            usize::from(u16_at(table + i * 2)?)
        })
    };
    let code_table = table + offset(count)?;
    let mut glyphs = Vec::with_capacity(count);
    for i in 0..count {
        let start = table + offset(i)?;
        let end = if i + 1 < count {
            table + offset(i + 1)?
        } else {
            code_table
        };
        let shape = body.get(start..end).ok_or_else(short)?;
        glyphs.push(Glyph {
            code: 0,
            advance: 0,
            contours: read_glyph(shape),
        });
    }
    at = code_table;
    for glyph in &mut glyphs {
        glyph.code = if wide_codes {
            u16_at(at)?
        } else {
            u16::from(*body.get(at).ok_or_else(short)?)
        };
        at += if wide_codes { 2 } else { 1 };
    }
    let (mut ascent, mut descent, mut leading) = (0, 0, 0);
    if has_layout {
        ascent = u16_at(at)? as i16;
        descent = u16_at(at + 2)? as i16;
        leading = u16_at(at + 4)? as i16;
        at += 6;
        for glyph in &mut glyphs {
            glyph.advance = u16_at(at)? as i16;
            at += 2;
        }
    }
    let unit = |v: i16| (f32::from(v) / TWIPS_PER_UNIT).round() as i16;
    for glyph in &mut glyphs {
        glyph.advance = unit(glyph.advance);
    }
    Ok(SwfFont {
        name,
        ascent: unit(ascent),
        descent: unit(descent),
        leading: unit(leading),
        glyphs,
    })
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn unsigned(&mut self, n: usize) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..n {
            let byte = *self.bytes.get(self.at / 8)?;
            value = (value << 1) | u32::from((byte >> (7 - self.at % 8)) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn signed(&mut self, n: usize) -> Option<i32> {
        let value = self.unsigned(n)?;
        Some(if n > 0 && value & (1 << (n - 1)) != 0 {
            value as i32 - (1 << n)
        } else {
            value as i32
        })
    }
}

/// A glyph's SHAPE: style changes (pen moves) and straight and curved edges,
/// each relative to the pen. Each move starts a contour.
fn read_glyph(shape: &[u8]) -> Vec<Vec<(i32, i32, bool)>> {
    let mut bits = Bits {
        bytes: shape,
        at: 0,
    };
    let mut contours: Vec<Vec<(i32, i32, bool)>> = Vec::new();
    let Some((fill_bits, line_bits)) = bits.unsigned(4).zip(bits.unsigned(4)) else {
        return contours;
    };
    let (mut x, mut y) = (0i32, 0i32);
    let mut current: Vec<(i32, i32, bool)> = Vec::new();
    // Flash twips (y down) to font units (y up).
    let point = |x: i32, y: i32, on: bool| {
        (
            (x as f32 / TWIPS_PER_UNIT).round() as i32,
            (-y as f32 / TWIPS_PER_UNIT).round() as i32,
            on,
        )
    };
    let mut finish = |current: &mut Vec<(i32, i32, bool)>,
                      contours: &mut Vec<Vec<(i32, i32, bool)>>| {
        // Closed by returning to its start: TrueType closes it itself.
        if current.len() > 1
            && current.first().map(|p| (p.0, p.1)) == current.last().map(|p| (p.0, p.1))
        {
            current.pop();
        }
        if current.len() >= 2 {
            contours.push(std::mem::take(current));
        }
        current.clear();
    };
    loop {
        let Some(edge) = bits.unsigned(1) else { break };
        if edge == 0 {
            let Some(flags) = bits.unsigned(5) else { break };
            if flags == 0 {
                break;
            }
            // New styles never appear in a glyph.
            if flags & 0x10 != 0 {
                break;
            }
            if flags & 0x01 != 0 {
                let Some(n) = bits.unsigned(5) else { break };
                let Some((nx, ny)) = bits.signed(n as usize).zip(bits.signed(n as usize)) else {
                    break;
                };
                finish(&mut current, &mut contours);
                (x, y) = (nx, ny);
                current.push(point(x, y, true));
            }
            if flags & 0x02 != 0 && bits.unsigned(fill_bits as usize).is_none() {
                break;
            }
            if flags & 0x04 != 0 && bits.unsigned(fill_bits as usize).is_none() {
                break;
            }
            if flags & 0x08 != 0 && bits.unsigned(line_bits as usize).is_none() {
                break;
            }
            continue;
        }
        let Some(straight) = bits.unsigned(1) else {
            break;
        };
        let Some(n) = bits.unsigned(4).map(|n| n as usize + 2) else {
            break;
        };
        if current.is_empty() {
            current.push(point(x, y, true));
        }
        if straight == 1 {
            let Some(general) = bits.unsigned(1) else {
                break;
            };
            let (dx, dy) = if general == 1 {
                let Some(d) = bits.signed(n).zip(bits.signed(n)) else {
                    break;
                };
                d
            } else {
                let Some(vertical) = bits.unsigned(1) else {
                    break;
                };
                let Some(d) = bits.signed(n) else { break };
                if vertical == 1 { (0, d) } else { (d, 0) }
            };
            x += dx;
            y += dy;
            current.push(point(x, y, true));
        } else {
            let Some(((cx, cy), (ax, ay))) = bits
                .signed(n)
                .zip(bits.signed(n))
                .zip(bits.signed(n).zip(bits.signed(n)))
            else {
                break;
            };
            current.push(point(x + cx, y + cy, false));
            x += cx + ax;
            y += cy + ay;
            current.push(point(x, y, true));
        }
    }
    finish(&mut current, &mut contours);
    contours
}

/// A TrueType font of `font`'s glyphs: glyph 0 is an empty `.notdef`, then
/// the movie's glyphs in its order.
fn write_ttf(font: &SwfFont) -> Vec<u8> {
    let mut glyf = Vec::new();
    // .notdef's start and end (it is empty), then each glyph's end.
    let mut loca: Vec<u32> = vec![0, 0];
    let mut hmtx = Vec::new();
    let (mut x_min, mut y_min, mut x_max, mut y_max) = (i16::MAX, i16::MAX, i16::MIN, i16::MIN);
    let (mut max_points, mut max_contours, mut max_advance) = (0u16, 0u16, 0u16);
    // .notdef: empty, half an em wide.
    hmtx.extend_from_slice(&(UNITS_PER_EM / 2).to_be_bytes());
    hmtx.extend_from_slice(&0i16.to_be_bytes());
    for glyph in &font.glyphs {
        let advance = glyph.advance.max(0) as u16;
        max_advance = max_advance.max(advance);
        let points: Vec<&(i32, i32, bool)> = glyph.contours.iter().flatten().collect();
        let mut lsb = 0i16;
        if !points.is_empty() {
            let clamp = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            let gx_min = clamp(points.iter().map(|p| p.0).min().unwrap_or(0));
            let gy_min = clamp(points.iter().map(|p| p.1).min().unwrap_or(0));
            let gx_max = clamp(points.iter().map(|p| p.0).max().unwrap_or(0));
            let gy_max = clamp(points.iter().map(|p| p.1).max().unwrap_or(0));
            (x_min, y_min, x_max, y_max) = (
                x_min.min(gx_min),
                y_min.min(gy_min),
                x_max.max(gx_max),
                y_max.max(gy_max),
            );
            lsb = gx_min;
            max_points = max_points.max(points.len().min(usize::from(u16::MAX)) as u16);
            max_contours = max_contours.max(glyph.contours.len().min(usize::from(u16::MAX)) as u16);
            glyf.extend_from_slice(&(glyph.contours.len() as i16).to_be_bytes());
            for value in [gx_min, gy_min, gx_max, gy_max] {
                glyf.extend_from_slice(&value.to_be_bytes());
            }
            let mut end = 0u16;
            for contour in &glyph.contours {
                end += contour.len() as u16;
                glyf.extend_from_slice(&(end - 1).to_be_bytes());
            }
            glyf.extend_from_slice(&0u16.to_be_bytes());
            let (mut flags, mut xs, mut ys) = (Vec::new(), Vec::new(), Vec::new());
            let (mut px, mut py) = (0i32, 0i32);
            for &&(x, y, on) in &points {
                let mut flag = u8::from(on);
                let (dx, dy) = (x - px, y - py);
                (px, py) = (x, y);
                for (delta, short, same, out) in
                    [(dx, 0x02u8, 0x10u8, &mut xs), (dy, 0x04, 0x20, &mut ys)]
                {
                    if delta == 0 {
                        flag |= same;
                    } else if delta.abs() < 256 {
                        flag |= short;
                        if delta > 0 {
                            flag |= same;
                        }
                        out.push(delta.unsigned_abs() as u8);
                    } else {
                        let delta = delta.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
                        out.extend_from_slice(&delta.to_be_bytes());
                    }
                }
                flags.push(flag);
            }
            glyf.extend_from_slice(&flags);
            glyf.extend_from_slice(&xs);
            glyf.extend_from_slice(&ys);
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
        }
        loca.push(glyf.len() as u32);
        hmtx.extend_from_slice(&advance.to_be_bytes());
        hmtx.extend_from_slice(&lsb.to_be_bytes());
    }
    if x_min > x_max {
        (x_min, y_min, x_max, y_max) = (0, 0, 0, 0);
    }
    let glyphs = (font.glyphs.len() + 1) as u16;
    let ascent = if font.ascent > 0 { font.ascent } else { y_max };
    let descent = if font.descent > 0 {
        -font.descent
    } else {
        y_min
    };

    let mut head = Vec::new();
    for value in [0x0001_0000u32, 0x0001_0000, 0, 0x5F0F_3CF5] {
        head.extend_from_slice(&value.to_be_bytes());
    }
    head.extend_from_slice(&0x000Bu16.to_be_bytes());
    head.extend_from_slice(&UNITS_PER_EM.to_be_bytes());
    head.extend_from_slice(&[0; 16]);
    for value in [x_min, y_min, x_max, y_max] {
        head.extend_from_slice(&value.to_be_bytes());
    }
    for value in [0u16, 8, 2, 1, 0] {
        head.extend_from_slice(&value.to_be_bytes());
    }

    let mut hhea = Vec::new();
    hhea.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for value in [ascent, descent, font.leading] {
        hhea.extend_from_slice(&value.to_be_bytes());
    }
    hhea.extend_from_slice(&max_advance.to_be_bytes());
    for value in [x_min, 0, x_max, 1, 0, 0, 0, 0, 0, 0, 0] {
        hhea.extend_from_slice(&value.to_be_bytes());
    }
    hhea.extend_from_slice(&glyphs.to_be_bytes());

    let mut maxp = Vec::new();
    maxp.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for value in [
        glyphs,
        max_points,
        max_contours,
        0,
        0,
        2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        maxp.extend_from_slice(&value.to_be_bytes());
    }

    let mut loca_bytes = Vec::with_capacity(loca.len() * 4);
    for offset in &loca {
        loca_bytes.extend_from_slice(&offset.to_be_bytes());
    }

    let cmap = cmap(font);
    let name = name_table();
    let os2 = os2(font, ascent, descent, x_max);
    let mut post = Vec::new();
    post.extend_from_slice(&0x0003_0000u32.to_be_bytes());
    post.extend_from_slice(&[0; 28]);

    sfnt(&mut [
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca_bytes),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ])
}

/// A format 12 character map (Windows, full Unicode) of the glyphs' codes.
fn cmap(font: &SwfFont) -> Vec<u8> {
    let mut codes: Vec<(u32, u32)> = font
        .glyphs
        .iter()
        .enumerate()
        .map(|(index, glyph)| (u32::from(glyph.code), index as u32 + 1))
        .collect();
    codes.sort_unstable();
    codes.dedup_by_key(|(code, _)| *code);
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (code, glyph) in codes {
        match groups.last_mut() {
            Some((start, end, first)) if code == *end + 1 && glyph == *first + (code - *start) => {
                *end = code
            }
            _ => groups.push((code, code, glyph)),
        }
    }
    let mut table = Vec::new();
    for value in [0u16, 1, 3, 10] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    table.extend_from_slice(&12u32.to_be_bytes());
    table.extend_from_slice(&12u16.to_be_bytes());
    table.extend_from_slice(&0u16.to_be_bytes());
    table.extend_from_slice(&(16 + groups.len() as u32 * 12).to_be_bytes());
    table.extend_from_slice(&0u32.to_be_bytes());
    table.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (start, end, glyph) in groups {
        for value in [start, end, glyph] {
            table.extend_from_slice(&value.to_be_bytes());
        }
    }
    table
}

/// Family, style, full and PostScript names (Windows, US English).
fn name_table() -> Vec<u8> {
    let names = [
        (1u16, FAMILY.to_owned()),
        (2, "Regular".to_owned()),
        (4, FAMILY.to_owned()),
        (6, FAMILY.replace(' ', "")),
    ];
    let strings: Vec<Vec<u8>> = names
        .iter()
        .map(|(_, text)| text.encode_utf16().flat_map(u16::to_be_bytes).collect())
        .collect();
    let mut table = Vec::new();
    for value in [0u16, names.len() as u16, 6 + 12 * names.len() as u16] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    let mut offset = 0u16;
    for ((id, _), bytes) in names.iter().zip(&strings) {
        for value in [3u16, 1, 0x0409, *id, bytes.len() as u16, offset] {
            table.extend_from_slice(&value.to_be_bytes());
        }
        offset += bytes.len() as u16;
    }
    for bytes in strings {
        table.extend_from_slice(&bytes);
    }
    table
}

/// OS/2 version 4: regular weight, Chinese (simplified) code page.
fn os2(font: &SwfFont, ascent: i16, descent: i16, x_max: i16) -> Vec<u8> {
    let average = {
        let advances: Vec<i32> = font
            .glyphs
            .iter()
            .map(|g| i32::from(g.advance))
            .filter(|a| *a > 0)
            .collect();
        (advances.iter().sum::<i32>() / advances.len().max(1) as i32) as i16
    };
    let mut table = Vec::new();
    for value in [4i16, average, 400, 5, 0] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    // Sub/superscript and strikeout sizes, family class.
    for value in [650i16, 700, 0, 140, 650, 700, 0, 480, 50, 260, 0] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    table.extend_from_slice(&[0; 10]);
    // Unicode ranges: Basic Latin and the CJK ideographs.
    for value in [1u32, 1 << 27, 0, 0] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    table.extend_from_slice(b"CODO");
    let first = font.glyphs.iter().map(|g| g.code).min().unwrap_or(0x20);
    let last = font.glyphs.iter().map(|g| g.code).max().unwrap_or(0xFFFF);
    for value in [0x0040u16, first, last] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    for value in [ascent, descent, font.leading] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    table.extend_from_slice(&(ascent.max(0) as u16).to_be_bytes());
    table.extend_from_slice(&(descent.unsigned_abs()).to_be_bytes());
    // Code pages: Latin 1 and Chinese (simplified).
    for value in [1u32 | (1 << 18), 0] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    for value in [ascent / 2, ascent * 7 / 10, 0, 32, 1] {
        table.extend_from_slice(&value.to_be_bytes());
    }
    let _ = x_max;
    table
}

/// The font file: a table directory, then each table, 4-byte aligned.
fn sfnt(tables: &mut [([u8; 4], Vec<u8>)]) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len() as u16;
    let mut power = 1u16;
    let mut selector = 0u16;
    while power * 2 <= count {
        power *= 2;
        selector += 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for value in [count, power * 16, selector, count * 16 - power * 16] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in tables.iter() {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * tables.len() + body.len();
    }
    out.extend_from_slice(&body);
    out
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_square_glyph() {
        // NumFillBits 1, NumLineBits 0; move to (0,0); four straight edges
        // of 100 twips; end.
        let mut bits: Vec<bool> = Vec::new();
        let mut put = |value: i64, n: usize, bits: &mut Vec<bool>| {
            for i in (0..n).rev() {
                bits.push((value >> i) & 1 == 1);
            }
        };
        put(1, 4, &mut bits);
        put(0, 4, &mut bits);
        // Style change: move to (0, 0) with a fill style.
        put(0, 1, &mut bits);
        put(0b00101, 5, &mut bits);
        put(1, 5, &mut bits);
        put(0, 1, &mut bits);
        put(0, 1, &mut bits);
        put(1, 1, &mut bits);
        // Straight edges: horizontal +100, vertical -100, horizontal -100, vertical +100.
        for (vertical, delta) in [(0, 100), (1, -100), (0, -100), (1, 100)] {
            put(1, 1, &mut bits);
            put(1, 1, &mut bits);
            put(7, 4, &mut bits);
            put(0, 1, &mut bits);
            put(vertical, 1, &mut bits);
            put(delta & 0x1FF, 9, &mut bits);
        }
        put(0, 6, &mut bits);
        let bytes: Vec<u8> = bits
            .chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0u8, |byte, (i, bit)| byte | (u8::from(*bit) << (7 - i)))
            })
            .collect();
        let contours = read_glyph(&bytes);
        assert_eq!(
            contours,
            vec![vec![(0, 0, true), (5, 0, true), (5, 5, true), (0, 5, true)]]
        );
    }

    #[test]
    fn writes_a_font_with_its_tables() {
        let font = SwfFont {
            name: "Test".into(),
            ascent: 800,
            descent: 200,
            leading: 0,
            glyphs: vec![Glyph {
                code: 0x4E2D,
                advance: 1024,
                contours: vec![vec![(0, 0, true), (500, 0, true), (250, 600, false)]],
            }],
        };
        let ttf = write_ttf(&font);
        assert_eq!(&ttf[..4], &[0, 1, 0, 0]);
        assert_eq!(u16::from_be_bytes([ttf[4], ttf[5]]), 10);
        // `loca` holds one offset more than there are glyphs (.notdef too).
        let record = (0..10)
            .map(|i| 12 + i * 16)
            .find(|at| &ttf[*at..*at + 4] == b"loca")
            .unwrap();
        let length = u32::from_be_bytes(ttf[record + 12..record + 16].try_into().unwrap());
        assert_eq!(length, 3 * 4);
    }
}

use asset_transport::Nx1StreamSource;
use fastfile_nx1::ImageGeometry;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::materials::CapturedImage;

// World and props share a fixed aggregate budget. Prefer bounded native mips
// rather than allowing the first world textures to consume the whole budget.
const MAX_DIMENSION: usize = 256;
// Block-compressed colour maps stay compressed on the GPU, so they can keep a
// larger level for less memory than an expanded 256-pixel image.
const MAX_COMPRESSED_DIMENSION: usize = 512;

#[derive(Clone, Copy)]
enum Format {
    Bc1,
    Bc2,
    Bc3,
    Dxt3a,
    Dxt5a,
}

impl Format {
    fn block_bytes(self) -> usize {
        match self {
            Self::Bc1 | Self::Dxt3a | Self::Dxt5a => 8,
            Self::Bc2 | Self::Bc3 => 16,
        }
    }
}

pub(super) struct Pixels {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

pub(super) enum MapPixels {
    Rgba(Pixels),
    Blocks {
        width: u16,
        height: u16,
        format: TextureFormat,
        data: Vec<u8>,
    },
}

impl MapPixels {
    pub(super) fn byte_len(&self) -> usize {
        match self {
            Self::Rgba(pixels) => pixels.rgba.len(),
            Self::Blocks { data, .. } => data.len(),
        }
    }

    pub(super) fn size(&self) -> (u16, u16) {
        match self {
            Self::Rgba(pixels) => (pixels.width, pixels.height),
            Self::Blocks { width, height, .. } => (*width, *height),
        }
    }

    pub(super) fn into_image(self) -> Image {
        let usage = RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD;
        let extent = |width: u16, height: u16| Extent3d {
            width: u32::from(width),
            height: u32::from(height),
            depth_or_array_layers: 1,
        };
        match self {
            Self::Rgba(pixels) => Image::new(
                extent(pixels.width, pixels.height),
                TextureDimension::D2,
                pixels.rgba,
                TextureFormat::Rgba8Unorm,
                usage,
            ),
            Self::Blocks {
                width,
                height,
                format,
                data,
            } => {
                let mut image =
                    Image::new_uninit(extent(width, height), TextureDimension::D2, format, usage);
                image.data = Some(data);
                image
            }
        }
    }
}

/// Map surface colour: keep BC1-3 blocks when the texture's channel order is
/// the native one, otherwise expand like every other source image.
pub(super) fn decode_map(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    byte_budget: usize,
) -> Result<MapPixels, String> {
    if let Some(Ok(pixels)) = decode_compressed(source, image, byte_budget) {
        return Ok(pixels);
    }
    decode(source, image, byte_budget).map(MapPixels::Rgba)
}

fn decode_compressed(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    byte_budget: usize,
) -> Option<Result<MapPixels, String>> {
    let g = image.geometry;
    if g.map_type != 3 || g.depth > 1 {
        return None;
    }
    let (format, texture_format) = match g.format & 63 {
        18 => (Format::Bc1, TextureFormat::Bc1RgbaUnorm),
        19 => (Format::Bc2, TextureFormat::Bc2RgbaUnorm),
        20 => (Format::Bc3, TextureFormat::Bc3RgbaUnorm),
        _ => return None,
    };
    let swizzle: [u32; 4] = std::array::from_fn(|i| (g.format >> (18 + i * 3)) & 7);
    if swizzle != [0, 1, 2, 3] {
        return None;
    }
    let level = |tiled: &[u8], width: u16, height: u16| -> Result<MapPixels, String> {
        let (w, h) = (usize::from(width), usize::from(height));
        if w == 0 || h == 0 || w % 4 != 0 || h % 4 != 0 || tiled.len() > 16 * 1024 * 1024 {
            return Err("compressed level shape unsupported".into());
        }
        let needed = (w / 4) * (h / 4) * format.block_bytes();
        if needed > byte_budget {
            return Err("map colour image budget exhausted".into());
        }
        let mut data = untile(tiled, w, h, format)?;
        if data.len() < needed {
            return Err("compressed level truncated".into());
        }
        data.truncate(needed);
        Ok(MapPixels::Blocks {
            width,
            height,
            format: texture_format,
            data,
        })
    };
    if let Some(payload) = &image.embedded {
        return (usize::from(g.width.max(g.height)) <= MAX_COMPRESSED_DIMENSION)
            .then(|| level(payload, g.width, g.height));
    }
    let ordinal = image.external_ordinal?;
    let mut slots: Vec<_> = g
        .streams
        .iter()
        .enumerate()
        .filter(|(_, level)| {
            level.width > 0
                && level.height > 0
                && level.pixel_bytes > 0
                && usize::from(level.width.max(level.height)) <= MAX_COMPRESSED_DIMENSION
        })
        .collect();
    slots.sort_by_key(|(_, level)| {
        std::cmp::Reverse(u32::from(level.width) * u32::from(level.height))
    });
    for (slot, stream_level) in slots {
        let index = ordinal.checked_mul(4)?.checked_add(slot)?;
        if source
            .stream_file(index)
            .is_none_or(|entry| entry.is_empty())
        {
            continue;
        }
        let Ok(payload) = source.inflate_stream_file(index) else {
            continue;
        };
        if let Ok(pixels) = level(&payload, stream_level.width, stream_level.height) {
            return Some(Ok(pixels));
        }
    }
    None
}

pub(super) fn decode(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    byte_budget: usize,
) -> Result<Pixels, String> {
    if matches!(image.geometry.format & 63, 2 | 6 | 10) {
        if image.embedded.is_none() {
            return decode_raw_streamed(source, image, byte_budget, MAX_DIMENSION);
        }
        if usize::from(image.geometry.width.max(image.geometry.height)) <= MAX_DIMENSION {
            return decode_ui(source, image, image.fetch, byte_budget);
        }
        return Err("raw colour image exceeds dimension budget".into());
    }
    decode_with_limit(source, image, byte_budget, MAX_DIMENSION)
}

pub(super) fn decode_compass(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
) -> Result<Pixels, String> {
    decode_with_limit(source, image, 4 * 1024 * 1024, 1024)
}

pub(super) fn decode_weapon(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    budget: usize,
) -> Result<Pixels, String> {
    if matches!(image.geometry.format & 63, 2 | 6 | 10) {
        return if image.embedded.is_some() {
            decode_ui(source, image, image.fetch, budget)
        } else {
            decode_raw_streamed(source, image, budget, 1024)
        };
    }
    decode_with_limit(source, image, budget, 1024)
}

fn decode_raw_streamed(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    budget: usize,
    max_dimension: usize,
) -> Result<Pixels, String> {
    let g = image.geometry;
    if g.map_type != 3 || g.depth > 1 {
        return Err("unsupported raw colour image dimensions".into());
    }
    let kind = g.format & 63;
    let (stride, log2, endian) = match kind {
        2 => (1, 0, 0),
        10 => (2, 1, 1),
        6 => (4, 2, 2),
        _ => return Err("unsupported raw colour format".into()),
    };
    if (g.format >> 6) & 3 != endian {
        return Err("unsupported raw colour byte order".into());
    }
    let swizzle: [usize; 4] = std::array::from_fn(|i| ((g.format >> (18 + i * 3)) & 7) as usize);
    if swizzle.iter().any(|&c| c > 5) {
        return Err("reserved raw colour channel".into());
    }
    let ordinal = image
        .external_ordinal
        .ok_or("raw image stream index missing")?;
    let mut levels = g
        .streams
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.width > 0
                && l.height > 0
                && l.pixel_bytes > 0
                && usize::from(l.width.max(l.height)) <= max_dimension
        })
        .collect::<Vec<_>>();
    levels.sort_by_key(|(_, l)| std::cmp::Reverse(u32::from(l.width) * u32::from(l.height)));
    let mut failure = "no packaged raw colour image within budget".to_owned();
    for (slot, level) in levels {
        let (w, h) = (usize::from(level.width), usize::from(level.height));
        if w * h * 4 > budget {
            continue;
        }
        let index = ordinal
            .checked_mul(4)
            .and_then(|i| i.checked_add(slot))
            .ok_or("raw image stream overflow")?;
        if source
            .stream_file(index)
            .is_none_or(|entry| entry.is_empty())
        {
            continue;
        }
        let result = source
            .inflate_stream_file(index)
            .map_err(|e| e.to_string())
            .and_then(|payload| {
                let pitch = w.next_multiple_of(32);
                let storage = pitch * h.next_multiple_of(32) * stride;
                if payload.len() < storage || payload.len() > 16 * 1024 * 1024 {
                    return Err("raw colour tiled storage exceeds payload or budget".into());
                }
                let tiled = &payload[payload.len() - storage..];
                let mut rgba = vec![0; w * h * 4];
                for y in 0..h {
                    for x in 0..w {
                        let offset = tiled_offset(x, y, pitch, log2);
                        let pixel = tiled
                            .get(offset..offset + stride)
                            .ok_or("raw colour address exceeds payload")?;
                        let raw = match kind {
                            2 => [pixel[0], 0, 0, 255, 0, 255],
                            10 => [pixel[1], pixel[0], 0, 255, 0, 255],
                            _ => [pixel[3], pixel[2], pixel[1], pixel[0], 0, 255],
                        };
                        for c in 0..4 {
                            rgba[(y * w + x) * 4 + c] = raw[swizzle[c]];
                        }
                    }
                }
                Ok(Pixels {
                    width: level.width,
                    height: level.height,
                    rgba,
                })
            });
        match result {
            Ok(pixels) => return Ok(pixels),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

pub(super) fn decode_ui(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    fetch: [u32; 6],
    budget: usize,
) -> Result<Pixels, String> {
    let g = image.geometry;
    let kind = g.format & 63;
    if !matches!(kind, 2 | 6 | 10) {
        return decode_with_limit(source, image, budget, 2048);
    }
    let (w, h) = (usize::from(g.width), usize::from(g.height));
    if w == 0
        || h == 0
        || w > 2048
        || h > 2048
        || w * h * 4 > budget
        || g.map_type != 3
        || g.depth > 1
        || fetch[0] & 3 != 2
        || fetch[1] & 63 != kind
        || (fetch[2] & 8191) + 1 != u32::from(g.width)
        || ((fetch[2] >> 13) & 8191) + 1 != u32::from(g.height)
        || fetch[0] >> 31 != 1
    {
        return Err("unsupported UI texture layout or budget".into());
    }
    let stride = match kind {
        2 => 1,
        10 => 2,
        _ => 4,
    };
    let endian = (fetch[1] >> 6) & 3;
    if endian
        != match kind {
            2 => 0,
            10 => 1,
            _ => 2,
        }
    {
        return Err("unsupported UI byte order".into());
    }
    let pitch = ((fetch[0] >> 22) & 511) as usize * 32;
    if pitch < w {
        return Err("UI texture pitch below width".into());
    }
    let source = image
        .embedded
        .as_ref()
        .ok_or("UI pixels are not embedded")?;
    let channels: [usize; 4] = std::array::from_fn(|i| ((fetch[3] >> (1 + i * 3)) & 7) as usize);
    if channels.iter().any(|&c| c > 5) {
        return Err("reserved UI channel assignment".into());
    }
    let mut rgba = vec![0; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let offset = tiled_offset(
                x,
                y,
                pitch,
                match stride {
                    1 => 0,
                    2 => 1,
                    _ => 2,
                },
            );
            let pixel = source
                .get(offset..offset + stride)
                .ok_or("truncated UI texel")?;
            let raw = match kind {
                2 => [pixel[0], 0, 0, 255, 0, 255],
                10 => [pixel[1], pixel[0], 0, 255, 0, 255],
                _ => [pixel[3], pixel[2], pixel[1], pixel[0], 0, 255],
            };
            let at = (y * w + x) * 4;
            for c in 0..4 {
                rgba[at + c] = raw[channels[c]];
            }
        }
    }
    Ok(Pixels {
        width: g.width,
        height: g.height,
        rgba,
    })
}

fn decode_with_limit(
    source: &impl Nx1StreamSource,
    image: &CapturedImage,
    byte_budget: usize,
    max_dimension: usize,
) -> Result<Pixels, String> {
    let g = image.geometry;
    if g.map_type != 3 || g.depth > 1 {
        return Err("colour image is not a supported 2D layout".into());
    }
    let format = match g.format & 63 {
        18 => Format::Bc1,
        19 => Format::Bc2,
        20 => Format::Bc3,
        58 => Format::Dxt3a,
        59 => Format::Dxt5a,
        _ => return Err("colour image format is unsupported".into()),
    };
    if let Some(payload) = &image.embedded {
        return decode_level(
            payload,
            g.width,
            g.height,
            g,
            format,
            byte_budget,
            max_dimension,
        );
    }
    if g.pixels.is_some() {
        return Err("embedded image exceeds capture budget".into());
    }
    let ordinal = image
        .external_ordinal
        .ok_or("image has no streamed levels")?;
    let mut slots: Vec<_> = g
        .streams
        .iter()
        .enumerate()
        .filter(|(_, level)| {
            level.width > 0
                && level.height > 0
                && level.pixel_bytes > 0
                && usize::from(level.width.max(level.height)) <= max_dimension
        })
        .collect();
    slots.sort_by_key(|(_, level)| {
        std::cmp::Reverse(u32::from(level.width) * u32::from(level.height))
    });
    let mut failure = "no packaged colour level within dimension budget".to_owned();
    for (slot, level) in slots {
        let index = ordinal
            .checked_mul(4)
            .and_then(|n| n.checked_add(slot))
            .ok_or("image stream index overflow")?;
        if source
            .stream_file(index)
            .is_none_or(|entry| entry.is_empty())
        {
            continue;
        }
        let size = usize::from(level.width) * usize::from(level.height) * 4;
        if size > byte_budget {
            failure = "map colour image budget exhausted".into();
            continue;
        }
        let result = source
            .inflate_stream_file(index)
            .map_err(|error| error.to_string())
            .and_then(|payload| {
                decode_level(
                    &payload,
                    level.width,
                    level.height,
                    g,
                    format,
                    byte_budget,
                    max_dimension,
                )
            });
        match result {
            Ok(decoded) => return Ok(decoded),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

fn decode_level(
    tiled: &[u8],
    width: u16,
    height: u16,
    g: ImageGeometry,
    format: Format,
    budget: usize,
    max_dimension: usize,
) -> Result<Pixels, String> {
    let (w, h) = (usize::from(width), usize::from(height));
    if w == 0
        || h == 0
        || w > max_dimension
        || h > max_dimension
        || w * h * 4 > budget
        || tiled.len() > 16 * 1024 * 1024
    {
        return Err("colour texture exceeds decode budget".into());
    }
    let swizzle: [usize; 4] = std::array::from_fn(|i| ((g.format >> (18 + i * 3)) & 7) as usize);
    if swizzle.iter().any(|&channel| channel > 5) {
        return Err("reserved texture channel assignment".into());
    }
    let blocks = untile(tiled, w, h, format)?;
    let mut rgba = vec![0; w * h * 4];
    let stride = format.block_bytes();
    let mut tile = [0; 64];
    for y in 0..h.div_ceil(4) {
        for x in 0..w.div_ceil(4) {
            let offset = (y * w.div_ceil(4) + x) * stride;
            let block = &blocks[offset..offset + stride];
            match format {
                Format::Bc1 => bcdec_rs::bc1(block, &mut tile, 16),
                Format::Bc2 => bcdec_rs::bc2(block, &mut tile, 16),
                Format::Bc3 => bcdec_rs::bc3(block, &mut tile, 16),
                Format::Dxt3a => {
                    for (i, pixel) in tile.chunks_exact_mut(4).enumerate() {
                        let value = (block[i / 2] >> (i % 2 * 4)) & 15;
                        pixel.fill(value * 17);
                    }
                }
                Format::Dxt5a => {
                    let mut values = [0; 16];
                    bcdec_rs::bc4(block, &mut values, 4, false);
                    for (pixel, value) in tile.chunks_exact_mut(4).zip(values) {
                        pixel.fill(value);
                    }
                }
            }
            for dy in 0..4 {
                for dx in 0..4 {
                    if x * 4 + dx >= w || y * 4 + dy >= h {
                        continue;
                    }
                    let at = ((y * 4 + dy) * w + x * 4 + dx) * 4;
                    let src = (dy * 4 + dx) * 4;
                    let raw = [
                        tile[src],
                        tile[src + 1],
                        tile[src + 2],
                        tile[src + 3],
                        0,
                        255,
                    ];
                    for c in 0..4 {
                        rgba[at + c] = raw[swizzle[c]];
                    }
                }
            }
        }
    }
    Ok(Pixels {
        width,
        height,
        rgba,
    })
}

fn untile(tiled: &[u8], width: usize, height: usize, format: Format) -> Result<Vec<u8>, String> {
    let (bw, bh) = (width.div_ceil(4), height.div_ceil(4));
    let stride = format.block_bytes();
    let row_bytes = bh.next_multiple_of(32) * stride;
    let derived_pitch = tiled
        .len()
        .checked_div(row_bytes)
        .filter(|pitch| tiled.len() % row_bytes == 0 && *pitch >= bw && *pitch % 32 == 0);
    let pitch = derived_pitch.unwrap_or_else(|| bw.next_multiple_of(32));
    let storage = pitch
        .checked_mul(row_bytes)
        .ok_or("tiled texture size overflow")?;
    if tiled.len() < storage {
        return Err("tiled texture payload is truncated".into());
    }
    let tiled = &tiled[tiled.len() - storage..];
    let mut linear = vec![0; bw * bh * stride];
    let log2 = if stride == 8 { 3 } else { 4 };
    for y in 0..bh {
        for x in 0..bw {
            let source = tiled_offset(x, y, pitch, log2);
            let end = source
                .checked_add(stride)
                .ok_or("tiled texture offset overflow")?;
            if end > tiled.len() {
                return Err("tiled texture address exceeds payload".into());
            }
            let destination = (y * bw + x) * stride;
            for byte in 0..stride {
                linear[destination + byte] = tiled[source + (byte ^ 1)];
            }
        }
    }
    Ok(linear)
}

fn tiled_offset(x: usize, y: usize, pitch: usize, log2: usize) -> usize {
    let outer = ((y >> 5) * (pitch >> 5) + (x >> 5)) << 6;
    let inner = (((y >> 1) & 7) << 3) | (x & 7);
    let bytes = (outer | inner) << log2;
    let bank = (y >> 4) & 1;
    let pipe = ((x >> 3) & 3) ^ (((y >> 3) & 1) << 1);
    (bytes & 15)
        | ((y & 1) << 4)
        | (((bytes >> 4) & 1) << 5)
        | (pipe << 6)
        | (((bytes >> 5) & 7) << 8)
        | (bank << 11)
        | ((bytes >> 8) << 12)
}

/// A sky cubemap: its six faces follow each other in one streamed level
/// (or the embedded payload), each tiled like a 2D image. Faces come back
/// in source order, which is the +X, -X, +Y, -Y, +Z, -Z of a cube array.
pub(super) fn decode_cube(
    streams: &impl Nx1StreamSource,
    image: &CapturedImage,
) -> Result<(u16, Vec<u8>), String> {
    let g = image.geometry;
    if g.map_type != 5 {
        return Err("sky image is not a cubemap".into());
    }
    let format = match g.format & 63 {
        18 => Format::Bc1,
        19 => Format::Bc2,
        20 => Format::Bc3,
        _ => return Err("sky cubemap format unsupported".into()),
    };
    let (size, payload) = match image.embedded.as_deref() {
        Some(embedded) => (g.width, embedded.to_vec()),
        None => {
            let ordinal = image
                .external_ordinal
                .ok_or("sky cubemap payload not captured")?;
            let (slot, level) = g
                .streams
                .iter()
                .enumerate()
                .filter(|(_, l)| l.width > 0 && l.width == l.height && l.pixel_bytes > 0)
                .max_by_key(|(_, l)| l.width)
                .ok_or("sky cubemap has no streamed level")?;
            let payload = streams
                .inflate_stream_file(ordinal * 4 + slot)
                .map_err(|e| format!("sky cubemap stream: {e}"))?;
            (level.width, payload)
        }
    };
    if size == 0 || payload.len() % 6 != 0 {
        return Err("sky cubemap payload is not six faces".into());
    }
    let face_bytes = payload.len() / 6;
    let mut faces = Vec::with_capacity(usize::from(size) * usize::from(size) * 4 * 6);
    for face in payload.chunks_exact(face_bytes) {
        let pixels = decode_level(face, size, size, g, format, 64 * 1024 * 1024, 2048)?;
        faces.extend_from_slice(&pixels.rgba);
    }
    Ok((size, faces))
}

pub(super) fn decode_lightmap(
    streams: &impl Nx1StreamSource,
    image: &CapturedImage,
    budget: usize,
) -> Result<Pixels, String> {
    let g = image.geometry;
    let (w, h) = (usize::from(g.width), usize::from(g.height));
    if g.map_type != 3
        || g.depth != 1
        || w == 0
        || h == 0
        || w > 4096
        || h > 4096
        || w * h * 4 > budget
    {
        return Err("NX1 lightmap exceeds bounded 2D layout".into());
    }
    // Larger campaign pages are streamed: take the level at the image's size.
    let streamed;
    let source = match image.embedded.as_deref() {
        Some(embedded) => embedded,
        None => {
            let ordinal = image
                .external_ordinal
                .ok_or("NX1 lightmap payload not captured")?;
            let slot = g
                .streams
                .iter()
                .position(|l| usize::from(l.width) == w && usize::from(l.height) == h)
                .ok_or("NX1 lightmap has no full-size stream level")?;
            streamed = streams
                .inflate_stream_file(ordinal * 4 + slot)
                .map_err(|e| format!("NX1 lightmap stream: {e}"))?;
            &streamed
        }
    };
    let mut rgba = vec![0; w * h * 4];
    match g.format & 63 {
        6 => {
            let pitch = w.next_multiple_of(32);
            let storage = pitch * h.next_multiple_of(32) * 4;
            if source.len() < storage || (image.embedded.is_some() && source.len() != storage) {
                return Err("NX1 RGBA lightmap storage size mismatch".into());
            }
            let source = &source[source.len() - storage..];
            let swizzle: [usize; 4] =
                std::array::from_fn(|i| ((g.format >> (18 + i * 3)) & 7) as usize);
            if swizzle.iter().any(|&v| v > 5) {
                return Err("NX1 lightmap channel assignment reserved".into());
            }
            for y in 0..h {
                for x in 0..w {
                    let offset = tiled_offset(x, y, pitch, 2);
                    let texel = source
                        .get(offset..offset + 4)
                        .ok_or("NX1 lightmap address exceeds payload")?;
                    let raw = [texel[3], texel[2], texel[1], texel[0], 0, 255];
                    for c in 0..4 {
                        rgba[(y * w + x) * 4 + c] = raw[swizzle[c]];
                    }
                }
            }
        }
        58 => {
            let linear = untile(source, w, h, Format::Bc1)?;
            for y in 0..h {
                for x in 0..w {
                    let block = ((y / 4) * w.div_ceil(4) + x / 4) * 8;
                    let row = u16::from_le_bytes([
                        linear[block + y % 4 * 2],
                        linear[block + y % 4 * 2 + 1],
                    ]);
                    let value = ((row >> (x % 4 * 4)) & 15) as u8 * 17;
                    rgba[(y * w + x) * 4..][..4].copy_from_slice(&[value, value, value, 255]);
                }
            }
        }
        _ => return Err("NX1 lightmap format unsupported".into()),
    }
    Ok(Pixels {
        width: g.width,
        height: g.height,
        rgba,
    })
}

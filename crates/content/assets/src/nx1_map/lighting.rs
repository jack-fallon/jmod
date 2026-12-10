use asset_transport::Nx1StreamSource;
use asset_world::{RetailWorldVertexPayload, WorldDraw, WorldLightmap, WorldPrimaryLight};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::{Image, UVec2},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use fastfile_nx1::{SceneGeometry, ZoneStream};

use super::materials::MapCapture;

pub(super) struct SourceLighting {
    pages: Vec<Option<WorldLightmap>>,
    /// Every primary light: ambient slot 0, the suns, then the local lights.
    sun: Vec<WorldPrimaryLight>,
    sun_count: usize,
    /// One when a stand-in sun was inserted ahead of the local lights.
    local_shift: u8,
    pub report: String,
}

impl SourceLighting {
    pub(super) fn read(
        stream: &ZoneStream<'_>,
        scene: SceneGeometry,
        capture: &MapCapture,
        source: &impl Nx1StreamSource,
    ) -> Result<Self, String> {
        let g = scene.world;
        if g.lightmap_count == 0 || g.lightmap_count > 32 {
            return Err("NX1 lightmap page count outside conversion budget".into());
        }
        let table = g.lightmaps.ok_or("NX1 lightmap table missing")?;
        let mut pages = Vec::with_capacity(g.lightmap_count);
        // Campaign levels carry more pages than the 32 MiB MP maps needed.
        const BUDGET: usize = 256 * 1024 * 1024;
        let mut bytes = 0usize;
        for index in 0..g.lightmap_count {
            let primary = capture
                .image_at(table.at(index * 8))
                .ok_or("NX1 primary lightmap image missing")?;
            let secondary = capture
                .image_at(table.at(index * 8 + 4))
                .ok_or("NX1 secondary lightmap image missing")?;
            let p = super::textures::decode_lightmap(source, primary, BUDGET - bytes)?;
            bytes += p.rgba.len();
            let s = super::textures::decode_lightmap(source, secondary, BUDGET - bytes)?;
            bytes += s.rgba.len();
            if primary.geometry.format & 63 != 58
                || secondary.geometry.format & 63 != 6
                || s.height < 2
                || s.height % 2 != 0
                || u32::from(p.width) * u32::from(s.height / 2)
                    != u32::from(p.height) * u32::from(s.width)
            {
                return Err("NX1 lightmap planes have incompatible formats/aspect".into());
            }
            let plane = usize::from(s.width) * usize::from(s.height / 2) * 4;
            let size = UVec2::new(u32::from(s.width), u32::from(s.height / 2));
            let mask_size = UVec2::new(u32::from(p.width), u32::from(p.height));
            let ambient = image(size, s.rgba[..plane].to_vec(), TextureFormat::Rgba8Unorm);
            let directional = image(size, s.rgba[plane..].to_vec(), TextureFormat::Rgba8Unorm);
            let mask = image(
                mask_size,
                filtered_sun_coverage(&p.rgba, mask_size),
                TextureFormat::R8Unorm,
            );
            pages.push(Some(WorldLightmap {
                primary_image: Some(mask.clone()),
                secondary_image: Some(image(
                    UVec2::new(u32::from(s.width), u32::from(s.height)),
                    s.rgba,
                    TextureFormat::Rgba8Unorm,
                )),
                secondary_b_image: None,
                ambient_image: ambient,
                directional_image: directional,
                sun_mask_image: mask,
                ambient_source_name: format!("nx1/lightmap{index}_secondary"),
                sun_mask_source_name: format!("nx1/lightmap{index}_primary"),
                ambient_size: size,
                sun_mask_size: mask_size,
            }));
        }
        let world = scene.com_world.ok_or("NX1 ComWorld missing")?;
        let last_sun = g.sun_primary_light_count.saturating_sub(1);
        // A level without a sun (Exfil) has only the ambient slot.
        if last_sun >= world.primary_light_count || last_sun > 254 {
            return Err("NX1 sun light indices invalid".into());
        }
        let lights = world.primary_lights.ok_or("NX1 primary lights missing")?;
        if world.primary_light_count > 255 {
            return Err("NX1 primary light count exceeds the light index".into());
        }
        let mut sun = Vec::with_capacity(world.primary_light_count + 1);
        let mut locals = 0;
        for index in 0..world.primary_light_count {
            // NX1's ComPrimaryLight is IW4's with four more bytes after the
            // type/shadow/exponent header: every field sits four bytes later,
            // and the light def name is at 68. Both are 72-byte records.
            let row = lights.at(index * 72);
            let byte = |offset| {
                stream
                    .u8_at(row, offset)
                    .map_err(|e| format!("NX1 primary light {index}: {e:?}"))
            };
            let float = |offset| {
                stream
                    .f32_at(row, offset)
                    .map_err(|e| format!("NX1 primary light {index}: {e:?}"))
            };
            let rgb = [float(8)?, float(12)?, float(16)?];
            let direction = [float(20)?, float(24)?, float(28)?];
            let origin = [float(32)?, float(36)?, float(40)?];
            let light_type = byte(0)?;
            let norm = direction.iter().map(|v| v * v).sum::<f32>();
            let is_sun = index != 0 && index <= last_sun;
            let local = index > last_sun;
            if rgb
                .iter()
                .chain(&direction)
                .chain(&origin)
                .any(|v| !v.is_finite())
                || rgb.iter().any(|&v| v < 0.0)
                || (index == 0 && light_type != 0)
                || (is_sun && (light_type != 1 || (norm - 1.0).abs() > 0.01))
                || (local && !matches!(light_type, 2 | 3))
            {
                return Err(format!("NX1 primary light {index} fields invalid"));
            }
            locals += usize::from(local);
            let def_name = match stream.ptr_at(row, 68) {
                Ok(fastfile_nx1::ZonePtr::Offset(name)) => stream
                    .cstr(stream.resolve_alias(name))
                    .ok()
                    .map(str::to_owned),
                _ => None,
            };
            sun.push(WorldPrimaryLight {
                is_sun,
                light_type,
                can_cast_shadow: byte(1)? != 0,
                exponent: byte(2)?,
                color: rgb,
                direction,
                origin,
                radius: float(44)?,
                cos_outer: float(48)?,
                cos_inner: float(52)?,
                cos_half_fov_expanded: float(56)?,
                def_name,
                falloff_image_width: None,
                lmap_lookup_start: 0,
                attenuation_image: None,
                attenuation_sampler: 0,
                t5_attenuation: None,
                t5_falloff: None,
                t5_a_ab_b: None,
                t5_angle: None,
                t5_cookie0: None,
                t5_cookie1: None,
                t5_cookie2: None,
                t5_diffuse_color: None,
                t5_specular_color: None,
            });
        }
        let sun_count = if last_sun == 0 {
            // Sun-lit surfaces name light 1: a level without a sun (Exfil) gets
            // one that adds nothing there, and its local lights move up one.
            let mut dark = sun[0].clone();
            dark.is_sun = true;
            dark.light_type = 1;
            dark.can_cast_shadow = false;
            dark.color = [0.0; 3];
            dark.direction = [0.0, 0.0, -1.0];
            sun.insert(1, dark);
            1
        } else {
            last_sun
        };
        let report = format!(
            "NX1 source lighting: {} baked pages, one-texel filtered sun coverage, {} directional lights, {locals} local lights; exact sky fidelity pending",
            pages.len(),
            last_sun,
        );
        Ok(Self {
            pages,
            sun,
            sun_count,
            local_shift: u8::from(last_sun == 0),
            report,
        })
    }

    pub(super) fn apply(
        mut self,
        draw: &mut WorldDraw,
        fallback: WorldLightmap,
        requires_lightmap: &[bool],
    ) -> usize {
        let fallback_index = self.pages.len() as u8;
        let mut fallback_count = 0;
        let mut unbaked = Vec::new();
        for surface in 0..draw.surface_draw_fields.len() {
            if draw.dpvs.sky_start_surfs.contains(&(surface as u32)) {
                continue;
            }
            let page = usize::from(draw.surface_lightmap_indices[surface]);
            // As in IW4, surfaces outside the baked-page table are unbaked
            // (Pitstop also has authored page 31). Do not invent a page for
            // them or reject the map because an unlit/decal has no lightmap.
            let baked = self.pages.get(page).is_some_and(Option::is_some);
            draw.surface_lightmapped[surface] &= requires_lightmap[surface];
            if draw.surface_lightmapped[surface] && !baked {
                // A simplified borrowed lit shader still needs real native
                // sampler bindings. Its unbaked source surface gets a clearly
                // reported flat donor sample, not another source baked page.
                draw.surface_lightmap_indices[surface] = fallback_index;
                draw.surface_draw_fields[surface].lightmap_index = fallback_index;
                fallback_count += 1;
                unbaked.push(surface);
            }
        }
        if fallback_count != 0 {
            let page = neighbour_page(draw, &self.pages, &unbaked).unwrap_or(fallback);
            self.pages.push(Some(page));
        }
        draw.lightmap = Ok(self.pages);
        draw.sun_primary_light_count = self.sun_count as u32;
        draw.primary_lights = self.sun;
        // A surface's primary light is drawn live on top of its baked page:
        // the sun outdoors, a local spot or omni light indoors. Their falloff
        // images resolve by light def name after this (`resolve_primary_light_attenuation`).
        for (index, light) in draw.surface_primary_lights.iter_mut().enumerate() {
            if *light != 0 {
                *light = light.saturating_add(self.local_shift);
            }
            let baked_sun = *light == 0
                && draw.surface_lightmapped[index]
                && usize::from(draw.surface_lightmap_indices[index]) < fallback_index as usize;
            if baked_sun || usize::from(*light) >= draw.primary_lights.len() {
                *light = 1;
            }
            draw.surface_draw_fields[index].primary_light_index = *light;
        }
        draw.light_defs.clear();
        fallback_count
    }
}

/// Unbaked lit surfaces borrow the baked light of their nearest baked
/// neighbour in the same map: one texel per surface in an extra page.
fn neighbour_page(
    draw: &mut WorldDraw,
    pages: &[Option<WorldLightmap>],
    unbaked: &[usize],
) -> Option<WorldLightmap> {
    fn texel(image: &Image, uv: [f32; 2], channels: usize) -> Option<&[u8]> {
        let size = image.texture_descriptor.size;
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let x = ((uv[0].clamp(0.0, 1.0) * size.width as f32) as usize).min(size.width as usize - 1);
        let y =
            ((uv[1].clamp(0.0, 1.0) * size.height as f32) as usize).min(size.height as usize - 1);
        let offset = (y * size.width as usize + x) * channels;
        image.data.as_ref()?.get(offset..offset + channels)
    }
    let vertices = |draw: &WorldDraw, surface: usize| -> Vec<usize> {
        let (begin, count) = draw.surface_index_ranges[surface];
        let mut out: Vec<usize> = draw.packed_indices[begin as usize..(begin + count) as usize]
            .iter()
            .map(|&v| v as usize)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    };
    let centroid = |draw: &WorldDraw, verts: &[usize]| -> Option<[f32; 3]> {
        if verts.is_empty() {
            return None;
        }
        let mut sum = [0.0f32; 3];
        for &v in verts {
            for (axis, value) in draw.positions.get(v)?.iter().enumerate() {
                sum[axis] += value;
            }
        }
        Some(sum.map(|value| value / verts.len() as f32))
    };
    let unbaked_set: std::collections::HashSet<usize> = unbaked.iter().copied().collect();
    let mut samples: Vec<([f32; 3], [u8; 4], [u8; 4], u8)> = Vec::new();
    for surface in 0..draw.surface_draw_fields.len() {
        if unbaked_set.contains(&surface)
            || !draw.surface_lightmapped[surface]
            || draw.dpvs.sky_start_surfs.contains(&(surface as u32))
        {
            continue;
        }
        let Some(page) = pages
            .get(usize::from(draw.surface_lightmap_indices[surface]))
            .and_then(Option::as_ref)
        else {
            continue;
        };
        let verts = vertices(draw, surface);
        let Some(center) = centroid(draw, &verts) else {
            continue;
        };
        let (mut ambient, mut directional, mut mask, mut n) = ([0u32; 4], [0u32; 4], 0u32, 0u32);
        for &v in &verts {
            let Some(&uv) = draw.lightmap_uvs.get(v) else {
                continue;
            };
            let (Some(a), Some(d), Some(m)) = (
                texel(&page.ambient_image, uv, 4),
                texel(&page.directional_image, uv, 4),
                texel(&page.sun_mask_image, uv, 1),
            ) else {
                continue;
            };
            for channel in 0..4 {
                ambient[channel] += u32::from(a[channel]);
                directional[channel] += u32::from(d[channel]);
            }
            mask += u32::from(m[0]);
            n += 1;
        }
        if n != 0 {
            samples.push((
                center,
                ambient.map(|value| (value / n) as u8),
                directional.map(|value| (value / n) as u8),
                (mask / n) as u8,
            ));
        }
    }
    if samples.is_empty() {
        return None;
    }
    let width = 64usize;
    let height = unbaked.len().div_ceil(width).max(1);
    let mut ambient = vec![0u8; width * height * 4];
    let mut directional = vec![0u8; width * height * 4];
    let mut mask = vec![0u8; width * height];
    for (slot, &surface) in unbaked.iter().enumerate() {
        let verts = vertices(draw, surface);
        let nearest = centroid(draw, &verts).and_then(|center| {
            samples.iter().min_by(|a, b| {
                let distance = |s: &([f32; 3], [u8; 4], [u8; 4], u8)| {
                    (0..3)
                        .map(|axis| (s.0[axis] - center[axis]).powi(2))
                        .sum::<f32>()
                };
                distance(a).total_cmp(&distance(b))
            })
        });
        let Some(&(_, a, d, m)) = nearest else {
            continue;
        };
        ambient[slot * 4..slot * 4 + 4].copy_from_slice(&a);
        directional[slot * 4..slot * 4 + 4].copy_from_slice(&d);
        mask[slot] = m;
        let uv = [
            ((slot % width) as f32 + 0.5) / width as f32,
            ((slot / width) as f32 + 0.5) / height as f32,
        ];
        for &v in &verts {
            if let Some(slot_uv) = draw.lightmap_uvs.get_mut(v) {
                *slot_uv = uv;
            }
            if let RetailWorldVertexPayload::Iw4(vertices) = &mut draw.retail_vertices {
                if let Some(vertex) = vertices.get_mut(v) {
                    vertex[28..32].copy_from_slice(&uv[0].to_le_bytes());
                    vertex[32..36].copy_from_slice(&uv[1].to_le_bytes());
                }
            }
        }
    }
    let size = UVec2::new(width as u32, height as u32);
    let mut secondary = ambient.clone();
    secondary.extend_from_slice(&directional);
    let mask = image(size, mask, TextureFormat::R8Unorm);
    Some(WorldLightmap {
        primary_image: Some(mask.clone()),
        secondary_image: Some(image(
            UVec2::new(size.x, size.y * 2),
            secondary,
            TextureFormat::Rgba8Unorm,
        )),
        secondary_b_image: None,
        ambient_image: image(size, ambient, TextureFormat::Rgba8Unorm),
        directional_image: image(size, directional, TextureFormat::Rgba8Unorm),
        sun_mask_image: mask,
        ambient_source_name: "nx1/unbaked_nearest_baked_neighbour".into(),
        sun_mask_source_name: "nx1/unbaked_nearest_baked_neighbour".into(),
        ambient_size: size,
        sun_mask_size: size,
    })
}

fn filtered_sun_coverage(rgba: &[u8], size: UVec2) -> Vec<u8> {
    let width = size.x as usize;
    let height = size.y as usize;
    let mut horizontal = vec![0u16; width * height];
    for y in 0..height {
        for x in 0..width {
            let row = y * width;
            horizontal[row + x] = u16::from(rgba[(row + x.saturating_sub(1)) * 4])
                + 2 * u16::from(rgba[(row + x) * 4])
                + u16::from(rgba[(row + (x + 1).min(width - 1)) * 4]);
        }
    }
    let mut coverage = vec![0; width * height];
    for y in 0..height {
        for x in 0..width {
            let sum = horizontal[y.saturating_sub(1) * width + x]
                + 2 * horizontal[y * width + x]
                + horizontal[(y + 1).min(height - 1) * width + x];
            coverage[y * width + x] = ((sum + 8) / 16) as u8;
        }
    }
    coverage
}

pub(super) fn flat_fallback(page: &WorldLightmap, uv: [f32; 2]) -> Result<WorldLightmap, String> {
    fn pixel(image: &Image, uv: [f32; 2], channels: usize) -> Result<Vec<u8>, String> {
        let size = image.texture_descriptor.size;
        if size.width == 0 || size.height == 0 {
            return Err("donor lightmap dimensions missing".into());
        }
        let x = (uv[0].clamp(0.0, 1.0) * size.width as f32) as usize;
        let y = (uv[1].clamp(0.0, 1.0) * size.height as f32) as usize;
        let offset = (y.min(size.height as usize - 1) * size.width as usize
            + x.min(size.width as usize - 1))
            * channels;
        image
            .data
            .as_ref()
            .and_then(|bytes| bytes.get(offset..offset + channels))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| "donor lightmap sample missing".into())
    }
    let ambient = pixel(&page.ambient_image, uv, 4)?.repeat(64);
    let directional = pixel(&page.directional_image, uv, 4)?.repeat(64);
    let mask = pixel(&page.sun_mask_image, uv, 1)?.repeat(64);
    let mut secondary = ambient.clone();
    secondary.extend_from_slice(&directional);
    let mask = image(UVec2::splat(8), mask, TextureFormat::R8Unorm);
    Ok(WorldLightmap {
        primary_image: Some(mask.clone()),
        secondary_image: Some(image(
            UVec2::new(8, 16),
            secondary,
            TextureFormat::Rgba8Unorm,
        )),
        secondary_b_image: None,
        ambient_image: image(UVec2::splat(8), ambient, TextureFormat::Rgba8Unorm),
        directional_image: image(UVec2::splat(8), directional, TextureFormat::Rgba8Unorm),
        sun_mask_image: mask,
        ambient_source_name: "nx1/approximate_unbaked_donor_sample".into(),
        sun_mask_source_name: "nx1/approximate_unbaked_donor_sample".into(),
        ambient_size: UVec2::splat(8),
        sun_mask_size: UVec2::splat(8),
    })
}

fn image(size: UVec2, bytes: Vec<u8>, format: TextureFormat) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        format,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

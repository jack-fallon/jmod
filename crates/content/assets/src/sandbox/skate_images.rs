//! Skate 3's own textures for what no host material can stand for in a park
//! (foliage, fences, signs, crowds): each becomes a material cloned from a
//! lit host world material, its colour map swapped for the Skate texture
//! (with a mip chain), its normal and specular maps neutral, and, for
//! cut-outs, alpha-tested and drawn from both sides.

use std::sync::Arc;

use asset_iw4::state_bits::{
    GFXS0_ATEST_DISABLE, GFXS0_ATEST_GE_128, GFXS0_ATEST_MASK, GFXS0_CULL_MASK, GFXS0_CULL_NONE,
};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::skatepark::SkateImage;
use super::world::SurfaceStyle;
use crate::session_load::PreparedMatch;
use crate::{AssetRef, AuthoredImage};

const COLOR_MAP: u8 = 2;
const NORMAL_MAP: u8 = 5;
const SPECULAR_MAP: u8 = 8;

/// Whether a host material is alpha-tested.
pub(super) fn is_alpha_tested(prepared: &PreparedMatch, local: usize) -> bool {
    prepared
        .materials
        .map_ids
        .get(local)
        .copied()
        .flatten()
        .and_then(|row| prepared.materials.population.materials.get(row))
        .is_some_and(|material| {
            material
                .state_bits
                .iter()
                .any(|bits| bits[0] & GFXS0_ATEST_MASK != 0 && bits[0] & GFXS0_ATEST_DISABLE == 0)
        })
}

/// Installs `images` as materials of the match, styled like the host
/// surface `opaque` (its lighting, probe and sort), cut-outs like the
/// alpha-tested `cutout` when the host has one; the styles come back in
/// `images` order. `None` when a template has no colour map to swap.
pub(super) fn install(
    prepared: &mut PreparedMatch,
    opaque: SurfaceStyle,
    cutout: Option<SurfaceStyle>,
    images: &[&SkateImage],
) -> Option<Vec<SurfaceStyle>> {
    if images.is_empty() {
        return Some(Vec::new());
    }
    let row_of = |style: SurfaceStyle| {
        prepared
            .materials
            .map_ids
            .get(style.material)
            .copied()
            .flatten()
    };
    let opaque_row = row_of(opaque)?;
    let cutout_row = cutout.and_then(row_of);
    let defs = Arc::make_mut(&mut prepared.materials.population);
    // The material cloned, its colour map's sampler and an image to copy
    // the fields of, for one template.
    let template_parts = |row: usize| {
        let base = defs.materials.get(row)?.clone();
        let colour = base.textures.iter().find(|t| t.semantic == COLOR_MAP)?;
        let sampler_state = colour.sampler_state;
        let image_template = defs.images.get(colour.image?)?.clone();
        Some((base, sampler_state, image_template))
    };
    let (base, sampler_state, image_template) = template_parts(opaque_row)?;
    let cutout_parts = cutout_row.and_then(template_parts);
    let blank = |name: &str, semantic: u8, rgba: [u8; 4]| AuthoredImage {
        name: AssetRef::Real(format!("iw4l_skate_park/{name}")),
        semantic,
        width: 1,
        height: 1,
        depth: 1,
        level_count: 1,
        decoded: Some(Arc::new(Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            rgba.to_vec(),
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        ).into())),
        payload: Arc::new(Vec::new()),
        decoded_variant: None,
        decoded_by: None,
        pending_decode: None,
        common_owned: false,
        use_srgb_reads: false,
        ..image_template.clone()
    };
    // IW4's packed normal format keeps its neutral XY in alpha and green.
    defs.images
        .push(blank("normal", NORMAL_MAP, [255, 130, 255, 130]));
    let normal = defs.images.len() - 1;
    defs.images
        .push(blank("specular", SPECULAR_MAP, [0, 0, 0, 255]));
    let specular = defs.images.len() - 1;

    let mut styles = Vec::with_capacity(images.len());
    for skate in images {
        // A host cut-out material when there is one: its technique already
        // tests alpha.
        let (template, base, sampler_state, image_template, retest) = match (&cutout_parts, cutout)
        {
            (Some((base, sampler, image)), Some(style)) if skate.cutout => {
                (style, base, *sampler, image, false)
            }
            _ => (opaque, &base, sampler_state, &image_template, skate.cutout),
        };
        let rgba = if skate.cutout {
            lifted(&skate.rgba)
        } else {
            skate.rgba.clone()
        };
        let (levels, data) = mip_chain(&rgba, skate.width, skate.height);
        let mut decoded = Image::new_uninit(
            Extent3d {
                width: skate.width,
                height: skate.height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        decoded.texture_descriptor.mip_level_count = levels;
        decoded.data = Some(data);
        decoded.sampler =
            ImageSampler::Descriptor(crate::sampler_from_iw4(sampler_state, levels, false));
        defs.images.push(AuthoredImage {
            name: AssetRef::Real(skate.name.clone()),
            semantic: COLOR_MAP,
            width: skate.width.min(u32::from(u16::MAX)) as u16,
            height: skate.height.min(u32::from(u16::MAX)) as u16,
            depth: 1,
            level_count: levels as u8,
            decoded: Some(Arc::new(decoded.into())),
            payload: Arc::new(Vec::new()),
            decoded_variant: None,
            decoded_by: None,
            pending_decode: None,
            common_owned: false,
            use_srgb_reads: true,
            ..image_template.clone()
        });
        let image = defs.images.len() - 1;

        let mut material = base.clone();
        material.name = AssetRef::Real(skate.name.clone());
        // Only the swapped maps: a detail or other map would show the host's
        // own surface through the Skate texture.
        material
            .textures
            .retain(|t| matches!(t.semantic, COLOR_MAP | NORMAL_MAP | SPECULAR_MAP));
        for binding in &mut material.textures {
            binding.image = Some(match binding.semantic {
                COLOR_MAP => image,
                NORMAL_MAP => normal,
                _ => specular,
            });
        }
        // Cards and signs are single sheets, seen from both sides; cut-outs
        // drop their clear texels.
        for bits in &mut material.state_bits {
            bits[0] = (bits[0] & !GFXS0_CULL_MASK) | GFXS0_CULL_NONE;
            if retest {
                bits[0] =
                    (bits[0] & !(GFXS0_ATEST_MASK | GFXS0_ATEST_DISABLE)) | GFXS0_ATEST_GE_128;
            }
        }
        defs.materials.push(material);
        prepared
            .materials
            .map_ids
            .push(Some(defs.materials.len() - 1));
        styles.push(SurfaceStyle {
            material: prepared.materials.map_ids.len() - 1,
            // Skate's own coordinates: one repeat per texture unit.
            texture_span: 1.0,
            // The sun's shadow pass does not cut out: cards would cast
            // their whole square.
            casts_sun_shadow: template.casts_sun_shadow && !skate.cutout,
            trans: false,
            ..template
        });
    }
    let bytes: usize = images.iter().map(|i| i.rgba.len() * 4 / 3).sum();
    diag::info!(
        World,
        "sandbox: {} Skate textures installed ({:.1} MiB with mips)",
        images.len(),
        bytes as f64 / (1024.0 * 1024.0)
    );
    Some(styles)
}

/// Skate's leaves are dark where they are solid (its foliage shader
/// brightens them; the host's does not): their colour scaled up so the
/// solid texels average about [`CUTOUT_LIGHTNESS`].
fn lifted(rgba: &[u8]) -> Vec<u8> {
    let (mut sum, mut count) = (0u64, 0u64);
    for px in rgba.chunks_exact(4).filter(|px| px[3] >= 128) {
        sum += (u64::from(px[0]) * 3 + u64::from(px[1]) * 6 + u64::from(px[2])) / 10;
        count += 1;
    }
    let lightness = if count == 0 {
        0.0
    } else {
        sum as f32 / count as f32
    };
    if lightness <= 0.0 || lightness >= CUTOUT_LIGHTNESS {
        return rgba.to_vec();
    }
    let gain = (CUTOUT_LIGHTNESS / lightness).min(2.5);
    rgba.chunks_exact(4)
        .flat_map(|px| {
            let lift = |c: u8| (f32::from(c) * gain).min(255.0) as u8;
            [lift(px[0]), lift(px[1]), lift(px[2]), px[3]]
        })
        .collect()
}

/// Average lightness (sRGB, 0-255) the solid part of a cut-out is lifted to.
const CUTOUT_LIGHTNESS: f32 = 115.0;

/// The texture and its halvings down to 1x1, one after another, and how
/// many levels that is. Each level averages 2x2 texels of the one above,
/// clear texels counting only towards alpha so cut-out edges keep their
/// colour.
fn mip_chain(rgba: &[u8], width: u32, height: u32) -> (u32, Vec<u8>) {
    let mut data = rgba.to_vec();
    let mut level = rgba.to_vec();
    let (mut w, mut h) = (width.max(1) as usize, height.max(1) as usize);
    let mut levels = 1;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                let mut colour = [0u32; 3];
                let (mut alpha, mut weight, mut count) = (0u32, 0u32, 0u32);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                    let p = &level[(sy * w + sx) * 4..(sy * w + sx) * 4 + 4];
                    let a = u32::from(p[3]);
                    for c in 0..3 {
                        colour[c] += u32::from(p[c]) * a;
                    }
                    alpha += a;
                    weight += a;
                    count += 1;
                }
                let out = &mut next[(y * nw + x) * 4..(y * nw + x) * 4 + 4];
                for c in 0..3 {
                    out[c] = if weight > 0 {
                        (colour[c] / weight) as u8
                    } else {
                        0
                    };
                }
                out[3] = (alpha / count) as u8;
            }
        }
        data.extend_from_slice(&next);
        level = next;
        (w, h) = (nw, nh);
        levels += 1;
    }
    (levels, data)
}

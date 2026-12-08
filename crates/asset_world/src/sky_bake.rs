//! World at War skies are dome models drawn around the camera with a flat
//! texture (`mc_sky_noncubemap`); MW2 only draws cubemap skies. A dome bakes
//! into a cubemap here, seen from its centre, layer over layer, so the map's
//! own BSP sky (a cubemap material) can show it.

use bevy::image::Image;
use bevy::math::{Vec2, Vec3};
use bevy::render::mesh::{Indices, Mesh, VertexAttributeValues};
use bevy::render::render_resource::TextureFormat;

const RIM_SAMPLES: usize = 2048;

/// One dome layer: its mesh (dome-centred) and its colour map. Layers bake
/// in order; later ones blend over earlier ones by their alpha.
pub struct DomeLayer<'a> {
    pub mesh: &'a Mesh,
    pub image: &'a Image,
}

/// The first mip of a colour map as RGBA8, for the formats WaW skies use.
fn rgba8(image: &Image) -> Option<(usize, usize, Vec<u8>)> {
    let size = image.texture_descriptor.size;
    let (w, h) = (size.width as usize, size.height as usize);
    let data = image.data.as_ref()?;
    let (block, decode): (usize, fn(&[u8], &mut [u8], usize)) =
        match image.texture_descriptor.format {
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => {
                return (data.len() >= w * h * 4).then(|| (w, h, data[..w * h * 4].to_vec()));
            }
            TextureFormat::Bc1RgbaUnorm | TextureFormat::Bc1RgbaUnormSrgb => (8, bcdec_rs::bc1),
            TextureFormat::Bc2RgbaUnorm | TextureFormat::Bc2RgbaUnormSrgb => (16, bcdec_rs::bc2),
            TextureFormat::Bc3RgbaUnorm | TextureFormat::Bc3RgbaUnormSrgb => (16, bcdec_rs::bc3),
            _ => return None,
        };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if data.len() < bw * bh * block {
        return None;
    }
    let mut out = vec![0u8; w * h * 4];
    let mut tile = [0u8; 64];
    for by in 0..bh {
        for bx in 0..bw {
            let at = (by * bw + bx) * block;
            decode(&data[at..at + block], &mut tile, 16);
            for y in 0..4 {
                for x in 0..4 {
                    let (dx, dy) = (bx * 4 + x, by * 4 + y);
                    if dx < w && dy < h {
                        let d = (dy * w + dx) * 4;
                        let s = (y * 4 + x) * 4;
                        out[d..d + 4].copy_from_slice(&tile[s..s + 4]);
                    }
                }
            }
        }
    }
    Some((w, h, out))
}

fn sample(tex: &(usize, usize, Vec<u8>), u: f32, v: f32) -> [f32; 4] {
    let (w, h, data) = tex;
    let fx = u.rem_euclid(1.0) * *w as f32 - 0.5;
    let fy = v.rem_euclid(1.0) * *h as f32 - 0.5;
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let texel = |x: f32, y: f32| -> [f32; 4] {
        let x = (x as i64).rem_euclid(*w as i64) as usize;
        let y = (y as i64).rem_euclid(*h as i64) as usize;
        let p = (y * w + x) * 4;
        std::array::from_fn(|i| data[p + i] as f32 / 255.0)
    };
    let (a, b) = (texel(x0, y0), texel(x0 + 1.0, y0));
    let (c, d) = (texel(x0, y0 + 1.0), texel(x0 + 1.0, y0 + 1.0));
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bottom = c[i] + (d[i] - c[i]) * tx;
        top + (bottom - top) * ty
    })
}

/// D3D cubemap orientation, with the original dome's Z axis up.
fn cube_ray(face: usize, s: f32, t: f32) -> Vec3 {
    match face {
        0 => Vec3::new(1.0, -t, -s),
        1 => Vec3::new(-1.0, -t, s),
        2 => Vec3::new(s, 1.0, t),
        3 => Vec3::new(s, -1.0, -t),
        4 => Vec3::new(s, -t, 1.0),
        _ => Vec3::new(-s, -t, -1.0),
    }
}

fn face_axes(face: usize) -> [Vec3; 3] {
    let forward = cube_ray(face, 0.0, 0.0);
    [
        cube_ray(face, 1.0, 0.0) - forward,
        cube_ray(face, 0.0, 1.0) - forward,
        forward,
    ]
}

#[derive(Clone, Copy)]
struct Vertex {
    position: Vec3,
    uv: Vec2,
}

fn clip_face(triangle: [Vertex; 3]) -> Vec<Vertex> {
    let mut polygon = triangle.to_vec();
    let mut next = Vec::with_capacity(8);
    for plane in [
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::new(-1.0, 0.0, 1.0),
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::new(0.0, -1.0, 1.0),
        Vec3::Z,
    ] {
        let offset = if plane == Vec3::Z { 1e-4 } else { 0.0 };
        for i in 0..polygon.len() {
            let a = polygon[i];
            let b = polygon[(i + 1) % polygon.len()];
            let da = plane.dot(a.position) - offset;
            let db = plane.dot(b.position) - offset;
            if da >= 0.0 {
                next.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                next.push(Vertex {
                    position: a.position.lerp(b.position, t),
                    uv: a.uv.lerp(b.uv, t),
                });
            }
        }
        std::mem::swap(&mut polygon, &mut next);
        next.clear();
        if polygon.is_empty() {
            break;
        }
    }
    polygon
}

fn draw_triangle(
    triangle: [Vertex; 3],
    texture: &(usize, usize, Vec<u8>),
    size: usize,
    face: &mut [Option<[f32; 4]>],
    covered: &mut [bool],
) {
    let inv_z = triangle.map(|vertex| vertex.position.z.recip());
    let [a, b, c] = std::array::from_fn(|i| {
        (triangle[i].position.truncate() * inv_z[i] + Vec2::ONE) * (size as f32 * 0.5)
    });
    let e1 = b - a;
    let e2 = c - a;
    let area = e1.perp_dot(e2);
    if area.abs() < 1e-6 {
        return;
    }
    let min = a.min(b).min(c).floor().max(Vec2::ZERO);
    let max = a.max(b).max(c).ceil().min(Vec2::splat(size as f32));
    let uv_depth = std::array::from_fn::<_, 3, _>(|i| triangle[i].uv * inv_z[i]);
    for y in min.y as usize..max.y as usize {
        for x in min.x as usize..max.x as usize {
            let pixel = y * size + x;
            if covered[pixel] {
                continue;
            }
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
            let w1 = p.perp_dot(e2) / area;
            let w2 = e1.perp_dot(p) / area;
            let w0 = 1.0 - w1 - w2;
            if w0.min(w1).min(w2) < -1e-5 {
                continue;
            }
            let uv = (uv_depth[0] * w0 + uv_depth[1] * w1 + uv_depth[2] * w2)
                / (inv_z[0] * w0 + inv_z[1] * w1 + inv_z[2] * w2);
            let top = sample(texture, uv.x, uv.y);
            let under = face[pixel].unwrap_or(top);
            face[pixel] = Some(std::array::from_fn(|i| {
                if i == 3 {
                    1.0
                } else {
                    under[i] + (top[i] - under[i]) * top[3]
                }
            }));
            covered[pixel] = true;
        }
    }
}

fn cube_index(direction: Vec3, axes: &[[Vec3; 3]; 6], size: usize) -> usize {
    let a = direction.abs();
    let face = if a.x >= a.y && a.x >= a.z {
        usize::from(direction.x < 0.0)
    } else if a.y >= a.z {
        2 + usize::from(direction.y < 0.0)
    } else {
        4 + usize::from(direction.z < 0.0)
    };
    let [right, down, forward] = axes[face];
    let texel = |axis: Vec3| {
        (((direction.dot(axis) / direction.dot(forward) + 1.0) * 0.5 * size as f32) as usize)
            .min(size - 1)
    };
    (face * size + texel(down)) * size + texel(right)
}

/// Bakes the layers into a `size`² RGBA8 cubemap. Clip each triangle to a
/// cube face and interpolate UVs in perspective, including at the zenith.
pub fn bake_dome_cubemap(layers: &[DomeLayer<'_>], size: usize) -> Option<Vec<u8>> {
    let face_area = size.checked_mul(size)?;
    if face_area == 0 {
        return None;
    }
    let axes = std::array::from_fn(face_axes);
    let mut pixels = vec![None; 6 * face_area];
    let mut covered = vec![false; face_area];
    for layer in layers {
        let Some(texture) = rgba8(layer.image) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(pos)) =
            layer.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = layer.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            continue;
        };
        let indices: Vec<usize> = match layer.mesh.indices() {
            Some(Indices::U16(i)) => i.iter().map(|&i| i as usize).collect(),
            Some(Indices::U32(i)) => i.iter().map(|&i| i as usize).collect(),
            None => (0..pos.len()).collect(),
        };
        for (face, [right, down, forward]) in axes.into_iter().enumerate() {
            covered.fill(false);
            let target = &mut pixels[face * face_area..(face + 1) * face_area];
            for tri in indices.chunks_exact(3) {
                if tri.iter().any(|&i| i >= pos.len() || i >= uv.len()) {
                    continue;
                }
                let triangle = [tri[0], tri[1], tri[2]].map(|i| {
                    let p = Vec3::from_array(pos[i]);
                    Vertex {
                        position: Vec3::new(p.dot(right), p.dot(down), p.dot(forward)),
                        uv: Vec2::from_array(uv[i]),
                    }
                });
                let polygon = clip_face(triangle);
                for i in 1..polygon.len().saturating_sub(1) {
                    draw_triangle(
                        [polygon[0], polygon[i], polygon[i + 1]],
                        &texture,
                        size,
                        target,
                        &mut covered,
                    );
                }
            }
        }
    }
    if pixels.iter().all(Option::is_none) {
        return None;
    }
    // WaW domes can end near the horizon. Extend the rim color downward
    // at the same bearing so the cube has no untextured lower hemisphere.
    let rim: Vec<_> = (0..RIM_SAMPLES)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / RIM_SAMPLES as f32;
            let (y, x) = angle.sin_cos();
            (-32..=32)
                .find_map(|z| pixels[cube_index(Vec3::new(x, y, z as f32 / 16.0), &axes, size)])
                .unwrap_or([0.5, 0.5, 0.5, 1.0])
        })
        .collect();
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for (i, pixel) in pixels.into_iter().enumerate() {
        let color = pixel.unwrap_or_else(|| {
            let coord = |i: usize| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let ray = cube_ray(i / face_area, coord(i % size), coord(i / size % size));
            let azimuth = (ray.y.atan2(ray.x) / std::f32::consts::TAU).rem_euclid(1.0);
            rim[((azimuth * RIM_SAMPLES as f32).round() as usize) % RIM_SAMPLES]
        });
        out.extend(color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8));
    }
    Some(out)
}

/// Blends fog into a baked cubemap (RGBA8, `6 * size * size` texels, as
/// [`bake_dome_cubemap`] lays them out). `fog` maps a unit view direction
/// (Z up) to the fraction of the sky colour that survives.
pub fn fog_cubemap(pixels: &mut [u8], size: usize, color: [f32; 3], fog: impl Fn(Vec3) -> f32) {
    let face_area = size * size;
    if face_area == 0 {
        return;
    }
    let coord = |i: usize| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
    for (i, texel) in pixels.chunks_exact_mut(4).enumerate().take(6 * face_area) {
        let ray = cube_ray(i / face_area, coord(i % size), coord(i / size % size)).normalize();
        let keep = fog(ray).clamp(0.0, 1.0);
        for (channel, fog_channel) in texel.iter_mut().zip(color) {
            let sky = f32::from(*channel) / 255.0;
            let mixed = fog_channel + (sky - fog_channel) * keep;
            *channel = (mixed.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension};

    #[test]
    fn triangle_spanning_zenith_fills_center_of_up_face() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[1.0, 0.0, 1.0], [-0.5, 0.866, 1.0], [-0.5, -0.866, 1.0]],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.5, 0.5]; 3]);
        let image = Image::new(
            Extent3d::default(),
            TextureDimension::D2,
            vec![42, 80, 120, 255],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        let cube = bake_dome_cubemap(
            &[DomeLayer {
                mesh: &mesh,
                image: &image,
            }],
            5,
        )
        .unwrap();
        let center = (4 * 25 + 12) * 4;
        assert_eq!(cube[center..center + 4], [42, 80, 120, 255]);
    }
}

pub fn unpack_unit_vec(packed: u32) -> [f32; 3] {
    let bytes = packed.to_le_bytes();
    let scale = (f32::from(bytes[3]) + 192.0) / 32_385.0;
    [
        (f32::from(bytes[0]) - 127.0) * scale,
        (f32::from(bytes[1]) - 127.0) * scale,
        (f32::from(bytes[2]) - 127.0) * scale,
    ]
}

/// T6's unit vector: three 10-bit signed fields, the lowest first. Each is
/// reassembled into the mantissa of 3.0 and scaled back out.
pub fn unpack_unit_vec_t6(packed: u32) -> [f32; 3] {
    let axis = |shift: u32| {
        let bits = (packed >> shift) & 0x3FF;
        let raw = bits
            .wrapping_sub(2 * (bits & 0x200))
            .wrapping_add(0x4040_0000);
        (f32::from_bits(raw) - 3.0) * 8208.031
    };
    [axis(0), axis(10), axis(20)]
}

/// The inverse of [`unpack_unit_vec`]: the byte scale whose decode keeps the
/// direction best, as the IW tools pick it.
pub fn pack_unit_vec(v: [f32; 3]) -> u32 {
    let n = normalize_or_up(v);
    let mut out = 0u32;
    let mut best_dir = f32::MAX;
    let mut best_len = f32::MAX;
    for scale_byte in 0..=255u8 {
        let encode = 32_385.0 / (f32::from(scale_byte) + 192.0);
        let byte = |c: f32| (c * encode + 127.5) as i32 as i8 as u8;
        let bytes = [byte(n[0]), byte(n[1]), byte(n[2]), scale_byte];
        let candidate = u32::from_le_bytes(bytes);
        let decoded = unpack_unit_vec(candidate);
        let len =
            (decoded[0] * decoded[0] + decoded[1] * decoded[1] + decoded[2] * decoded[2]).sqrt();
        let len_error = (len - 1.0).abs();
        if len_error >= 0.001 {
            continue;
        }
        let d = normalize_or_up(decoded);
        let dir_error = (d[0] * n[0] + d[1] * n[1] + d[2] * n[2] - 1.0).abs();
        if best_dir > dir_error || (best_dir <= dir_error && best_len > len_error) {
            best_dir = dir_error;
            best_len = len_error;
            out = candidate;
            if len_error + dir_error == 0.0 {
                break;
            }
        }
    }
    out
}

/// A T6 `GfxPackedVertex` in the IW4/T5 packing the runtime's shaders read:
/// texture coordinates swap halves (T6 keeps u low) and the normal and
/// tangent move from T6's 10:10:10 fields to scaled bytes.
pub fn repack_vertex_t6(mut vertex: [u8; 32]) -> [u8; 32] {
    let word = |v: &[u8; 32], o: usize| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    let uv = word(&vertex, 20);
    vertex[20..24].copy_from_slice(&uv.rotate_left(16).to_le_bytes());
    for o in [24, 28] {
        let packed = pack_unit_vec(unpack_unit_vec_t6(word(&vertex, o)));
        vertex[o..o + 4].copy_from_slice(&packed.to_le_bytes());
    }
    vertex
}

pub fn normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length == 0.0 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / length, v[1] / length, v[2] / length]
    }
}

/// Baked light takes the word that held the bitangent sign. The sign stays in
/// the word's top bit, and the seven bits under it (the light's alpha) keep to
/// 1..=126 so the word still reads as an ordinary signed float.
pub fn write_t6_model_lighting(vertex: &mut [u8; 32], rgba: [u8; 4]) {
    let offset = usize::from(asset_iw4::vertex_decl::T6_MODEL_LIGHTING_OFFSET);
    let sign = vertex[offset + 3] & 0x80;
    let alpha = 1 + ((u32::from(rgba[3]) * 125 + 127) / 255) as u8;
    vertex[offset..offset + 4].copy_from_slice(&[rgba[0], rgba[1], rgba[2], sign | alpha]);
}

/// Baked vertex light and its light tile, settled against each other.
///
/// T6 divides the baked light by the ambient SH along the vertex normal and
/// multiplies the light tile back in along the pixel's, so in the game both
/// describe the light where the model stands. jmod has one SH for the whole
/// map: a rock in the shade was divided by open sky, then darkened again by
/// its own tile. Here the tile is evened out to the SH's brightness, keeping
/// which side is lit, and each vertex makes up what is left of the division.
pub struct T6BakedLight {
    sh: [[f32; 4]; 3],
    light: [[f32; 3]; 64],
}

impl T6BakedLight {
    const FLOOR: f32 = 0.1;
    /// The tile byte of light 1: tiles hold the root of the light in 32nds.
    const UNIT: f32 = 45.078_06;

    pub fn settle(sh: [[f32; 4]; 3], tile: &mut [u8; 256]) -> Self {
        let mut baked = Self { sh, light: [[0.0; 3]; 64] };
        let axes = [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ];
        for c in 0..3 {
            let level = axes.iter().map(|&n| baked.ambient(n)[c]).sum::<f32>() / 6.0;
            let texel = |i: usize| (f32::from(tile[i * 4 + c]) / Self::UNIT).powi(2) + Self::FLOOR;
            // The middle eight texels are never sampled and stay black.
            let inside = |i: usize| [i & 3, i >> 2 & 3, i >> 4].iter().all(|v| (1..3).contains(v));
            let shell = || (0..64).filter(|&i| !inside(i));
            let mean = shell().map(texel).sum::<f32>() / 56.0;
            let bytes: [u8; 64] = core::array::from_fn(|i| {
                ((texel(i) / mean * level).sqrt() * Self::UNIT).round().min(255.0) as u8
            });
            for (i, byte) in bytes.into_iter().enumerate() {
                tile[i * 4 + c] = byte;
                baked.light[i][c] = (f32::from(byte) / Self::UNIT).powi(2);
            }
        }
        baked
    }

    /// The ambient SH as the shader evaluates it.
    fn ambient(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let [colour, a, b] = self.sh;
        let s = a[3]
            + a[0] * x
            + a[1] * y
            + a[2] * z
            + colour[3] * z * z
            + b[0] * x * z
            + b[1] * y * z
            + b[2] * x * y
            + b[3] * (x * x - y * y);
        core::array::from_fn(|c| (s * colour[c]).max(Self::FLOOR))
    }

    /// The tile as the shader samples it along a normal.
    fn tile(&self, n: [f32; 3]) -> [f32; 3] {
        let longest = n[0].abs().max(n[1].abs()).max(n[2].abs()).max(1e-6);
        let at = n.map(|v| 1.5 + 1.5 * v / longest);
        let mut out = [0.0; 3];
        for corner in 0..8usize {
            let mut weight = 1.0;
            let mut index = 0;
            for axis in 0..3 {
                let low = at[axis].floor().clamp(0.0, 2.0);
                let high = corner >> axis & 1;
                let t = at[axis] - low;
                weight *= if high == 1 { t } else { 1.0 - t };
                index += (low as usize + high) << (2 * axis);
            }
            for c in 0..3 {
                out[c] += weight * self.light[index][c];
            }
        }
        out
    }

    /// Corrects one vertex's baked light; `normal` is in world space.
    pub fn apply(&self, vertex: &mut [u8; 32], normal: [f32; 3]) {
        let n = normalize_or_up(normal);
        let (ambient, tile) = (self.ambient(n), self.tile(n));
        let offset = usize::from(asset_iw4::vertex_decl::T6_MODEL_LIGHTING_OFFSET);
        for c in 0..3 {
            let byte = f32::from(vertex[offset + c]) * (ambient[c] / tile[c].max(1e-3)).sqrt();
            vertex[offset + c] = byte.round().min(255.0) as u8;
        }
    }
}

pub fn half_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = (bits >> 10) & 0x1f;
    let mantissa = u32::from(bits & 0x03ff);
    let value = match exponent {
        0 if mantissa == 0 => sign,
        0 => {
            let mut mantissa = mantissa;
            let mut exponent = -14i32;
            while mantissa & 0x0400 == 0 {
                mantissa <<= 1;
                exponent -= 1;
            }
            sign | (((exponent + 127) as u32) << 23) | ((mantissa & 0x03ff) << 13)
        }
        0x1f => sign | 0x7f80_0000 | (mantissa << 13),
        _ => sign | ((u32::from(exponent) + 112) << 23) | (mantissa << 13),
    };
    f32::from_bits(value)
}

pub fn unpack_packed_tex_coords(packed: u32) -> [f32; 2] {
    [
        half_to_f32((packed >> 16) as u16),
        half_to_f32(packed as u16),
    ]
}

pub fn unpack_color_u8(packed: u32) -> [u8; 4] {
    let [b, g, r, a] = packed.to_le_bytes();
    [r, g, b, a]
}

pub fn unpack_color(packed: u32) -> [f32; 4] {
    let [r, g, b, a] = unpack_color_u8(packed);
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        f32::from(a) / 255.0,
    ]
}

/// A model vertex (`GfxPackedVertex`) at `position`, facing `normal`, at
/// texture coordinates `uv`: white, its tangent any one across the normal.
pub fn pack_model_vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (k, value) in position.iter().enumerate() {
        out[k * 4..k * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    out[12..16].copy_from_slice(&1.0f32.to_le_bytes());
    out[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    let tex = (u32::from(half_of(uv[0])) << 16) | u32::from(half_of(uv[1]));
    out[20..24].copy_from_slice(&tex.to_le_bytes());
    let n = normalize_or_up(normal);
    // Across the normal: along x unless the normal is.
    let along = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let d = along[0] * n[0] + along[1] * n[1] + along[2] * n[2];
    let tangent = normalize_or_up([along[0] - n[0] * d, along[1] - n[1] * d, along[2] - n[2] * d]);
    out[24..28].copy_from_slice(&pack_unit_vec(n).to_le_bytes());
    out[28..32].copy_from_slice(&pack_unit_vec(tangent).to_le_bytes());
    out
}

/// f32 to IEEE half (rounding toward zero), for texture coordinates.
fn half_of(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x007f_ffff;
    if exponent <= 0 {
        sign
    } else if exponent >= 31 {
        sign | 0x7c00
    } else {
        sign | ((exponent as u16) << 10) | ((mantissa >> 13) as u16)
    }
}

#[cfg(test)]
mod t6_light_tests {
    use super::*;

    #[test]
    fn baked_light_keeps_the_bitangent_sign() {
        for (sign, alpha) in [(1.0f32, 0), (-1.0, 0), (1.0, 255), (-1.0, 255)] {
            let mut vertex = [0u8; 32];
            vertex[12..16].copy_from_slice(&sign.to_le_bytes());
            write_t6_model_lighting(&mut vertex, [255, 255, 255, 40]);
            write_t6_model_lighting(&mut vertex, [255, 255, 255, alpha]);
            let word = f32::from_le_bytes(vertex[12..16].try_into().unwrap());
            assert!(word.is_normal() && word.signum() == sign);
            assert_eq!((vertex[15] & 0x7f) - 1, if alpha == 0 { 0 } else { 125 });
        }
    }

    /// Whatever the place's own light, a vertex shows the light baked for it.
    #[test]
    fn baked_light_is_not_darkened_by_its_tile() {
        let sh = [[1.1, 1.0, 0.9, 0.2], [0.1, -0.2, 0.5, 1.2], [0.1, 0.0, -0.1, 0.05]];
        for dim in [0u8, 12, 90] {
            let mut tile = core::array::from_fn(|i| if i / 64 > 1 { dim * 2 } else { dim });
            let baked = T6BakedLight::settle(sh, &mut tile);
            for n in [[0.0, 0.0, 1.0], [0.6, -0.8, 0.0], [-0.57, 0.57, -0.57]] {
                let mut vertex = [0u8; 32];
                write_t6_model_lighting(&mut vertex, [80, 80, 80, 0]);
                baked.apply(&mut vertex, n);
                let (ambient, light) = (baked.ambient(n), baked.tile(n));
                for c in 0..3 {
                    let stored = f32::from(vertex[12 + c]) / 255.0;
                    let shown = stored * stored * 32.0 / ambient[c] * light[c];
                    let wanted = (80.0f32 / 255.0).powi(2) * 32.0;
                    assert!((shown / wanted - 1.0).abs() < 0.05, "{shown} {wanted}");
                }
            }
        }
    }
}

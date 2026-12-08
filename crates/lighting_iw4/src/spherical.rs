use crate::LIGHT_GRID_COLORS_BYTE_COUNT;

pub fn spherical_lighting_shell(
    coefficients: &[[f32; 3]; 9],
) -> [u8; LIGHT_GRID_COLORS_BYTE_COUNT] {
    let mut colors = [0; LIGHT_GRID_COLORS_BYTE_COUNT];
    let mut direction = 0;
    for z in 0..4 {
        for y in 0..4 {
            for x in 0..4 {
                if (1..3).contains(&x) && (1..3).contains(&y) && (1..3).contains(&z) {
                    continue;
                }
                let [mut x, mut y, mut z] =
                    [x, y, z].map(|v| (f64::from(v) * f64::from(2.0f32 / 3.0) - 1.0) as f32);
                let length = libm::sqrtf(x * x + y * y + z * z);
                x /= length;
                y /= length;
                z /= length;
                let basis = [
                    1.0,
                    x,
                    y,
                    z,
                    x * z,
                    y * z,
                    x * y,
                    3.0 * z * z - 1.0,
                    x * x - y * y,
                ];
                for channel in 0..3 {
                    let mut value = coefficients[0][channel];
                    for coefficient in 1..9 {
                        value += coefficients[coefficient][channel] * basis[coefficient];
                    }
                    colors[direction * 3 + channel] =
                        ((value * 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
                direction += 1;
            }
        }
    }
    colors
}

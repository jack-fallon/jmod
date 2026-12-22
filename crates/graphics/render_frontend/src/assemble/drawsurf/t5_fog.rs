use super::material_runtime::RuntimeCodeSources;
use assets::{
    CODE_T6_FOG, ExpFog, LEFTOVER_T5_CODE_BASE, T5_CODE_FOG, T5_CODE_FOG_COLOR, T5_CODE_FOG2, T5_CODE_SUN_FOG,
    T5_CODE_SUN_FOG_COLOR, T5_CODE_SUN_FOG_DIR,
};

pub(super) fn produce(sources: &mut RuntimeCodeSources, fog: &ExpFog, eye_z: f32, enabled: bool) {
    let put = |sources: &mut RuntimeCodeSources, index, row: [f32; 4]| {
        sources.set_constant_rows(LEFTOVER_T5_CODE_BASE + index, &[row.map(f32::to_bits)]);
    };
    let (height_density, base_height, color) = match fog.volumetric {
        Some(volume) => (
            if volume.halfway_height < 1.0 {
                0.0
            } else {
                1.0 / volume.halfway_height
            },
            volume.base_height,
            [
                fog.color_rgb[0],
                fog.color_rgb[1],
                fog.color_rgb[2],
                volume.color_scale,
            ],
        ),

        None => (
            0.0,
            0.0,
            super::command_context::fog_color_linear_and_gamma(fog.color_rgb, 1.0).0,
        ),
    };
    put(sources, T5_CODE_FOG_COLOR, color);
    let (sun_color, sun_dir, angles) = match fog.sun {
        Some(sun) => {
            let rgb = if fog.volumetric.is_some() {
                sun.color_rgb
            } else {
                let linear =
                    super::command_context::fog_color_linear_and_gamma(sun.color_rgb, 1.0).0;
                [linear[0], linear[1], linear[2]]
            };
            (
                [rgb[0], rgb[1], rgb[2], fog.max_opacity],
                [
                    sun.sun_dir[0],
                    sun.sun_dir[1],
                    sun.sun_dir[2],
                    sun.begin_angle_deg,
                ],
                [sun.begin_angle_deg, sun.end_angle_deg],
            )
        }
        None => ([0.0, 0.0, 0.0, fog.max_opacity], [0.0; 4], [0.0; 2]),
    };
    let start = angles[0].to_radians().cos();
    let end = angles[1].to_radians().cos();
    let slope = if start == end {
        1.0e7
    } else {
        1.0 / (start - end)
    };
    put(sources, T5_CODE_SUN_FOG_COLOR, sun_color);
    put(sources, T5_CODE_SUN_FOG_DIR, sun_dir);
    put(sources, T5_CODE_SUN_FOG, [-end * slope, slope, 0.0, 0.0]);
    let density = if fog.halfway_dist > 0.0 {
        1.0 / fog.halfway_dist
    } else {
        0.0
    };
    let (fog_row, fog2) = density_rows(
        density,
        height_density,
        base_height,
        fog.start_dist,
        eye_z,
        enabled,
    );
    put(sources, T5_CODE_FOG, fog_row);
    put(sources, T5_CODE_FOG2, fog2);
    // T6 shaders also read fog when used on maps from older titles.
    let scale = fog.volumetric.map_or(1.0, |volume| volume.color_scale);
    let hdr = |rgb: [f32; 4]| {
        [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale, fog.max_opacity]
    };
    put_t6(
        sources,
        [
            hdr(color),
            fog_row,
            fog2,
            sun_dir,
            hdr(sun_color),
            [-end * slope, slope, 0.0, 0.0],
        ],
    );
}

pub(super) fn apply_t6_volumetric_color(
    sources: &mut RuntimeCodeSources,
    fog: &ExpFog,
    atmosphere_gain: f32,
) {
    let Some(volume) = fog.volumetric else { return };
    let gain = volume.color_scale * atmosphere_gain;
    let row = |[r, g, b]: [f32; 3]| {
        [r * r * gain, g * g * gain, b * b * gain, fog.max_opacity].map(f32::to_bits)
    };
    sources.set_constant_rows(CODE_T6_FOG[0], &[row(fog.color_rgb)]);
    if let Some(sun) = fog.sun {
        sources.set_constant_rows(CODE_T6_FOG[4], &[row(sun.color_rgb)]);
    }
}

/// Fog rows for a map without fog: zero density, no sun fog. Black Ops
/// campaign levels often set theirs from a level script, and without these
/// rows every fogged Black Ops material was refused (drawn as a checker).
pub(super) fn produce_none(sources: &mut RuntimeCodeSources) {
    for (index, row) in [
        (T5_CODE_FOG, [0.0; 4]),
        (T5_CODE_FOG2, [0.0; 4]),
        (T5_CODE_FOG_COLOR, [0.0; 4]),
        (T5_CODE_SUN_FOG, [-1.0e7, 1.0e7, 0.0, 0.0]),
        (T5_CODE_SUN_FOG_COLOR, [0.0; 4]),
        (T5_CODE_SUN_FOG_DIR, [0.0; 4]),
    ] {
        sources.set_constant_rows(LEFTOVER_T5_CODE_BASE + index, &[row.map(f32::to_bits)]);
    }
    put_t6(
        sources,
        [
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
            [-1.0e7, 1.0e7, 0.0, 0.0],
        ],
    );
}

fn put_t6(sources: &mut RuntimeCodeSources, rows: [[f32; 4]; 6]) {
    for (code, row) in CODE_T6_FOG.into_iter().zip(rows) {
        sources.set_constant_rows(code, &[row.map(f32::to_bits)]);
    }
}

fn density_rows(
    density: f32,
    height: f32,
    base: f32,
    start: f32,
    eye_z: f32,
    enabled: bool,
) -> ([f32; 4], [f32; 4]) {
    if !enabled || density == 0.0 {
        return ([0.0; 4], [0.0; 4]);
    }
    let max_density = 100.0 * density;
    let log_density =
        (density / max_density).ln() - height * std::f32::consts::LN_2 * (eye_z - base);
    let integral = if log_density >= 0.0 {
        log_density + 1.0
    } else {
        log_density.exp()
    };
    let scale = if height > 0.0 {
        -max_density * std::f32::consts::LN_2
    } else {
        -max_density
    };
    (
        [
            log_density,
            scale,
            start * density,
            -height * std::f32::consts::LN_2,
        ],
        [integral, 0.0, 0.0, 0.0],
    )
}

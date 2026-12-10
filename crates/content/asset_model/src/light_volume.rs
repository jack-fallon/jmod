use fastfile_nx1::{LightGridVolume, LightGridVolumeGeometry};
use lighting_iw4::{
    LIGHT_GRID_COLORS_BYTE_COUNT, LightGridAtPointPath, MODEL_LIGHTING_TILE_BYTES,
    light_grid_compress_colors, light_grid_expand_shell_to_tile_rgba, spherical_lighting_shell,
};

use crate::model_lighting::{BlockedReason, SampledLighting};

#[derive(Clone, Debug)]
pub struct OwnedLightVolume {
    geometry: LightGridVolumeGeometry,
    roots: Vec<u8>,
    nodes: Vec<u8>,
    leaves: Vec<u8>,
    colors: Vec<[u8; LIGHT_GRID_COLORS_BYTE_COUNT]>,
}

impl OwnedLightVolume {
    pub fn from_source(source: LightGridVolume<'_>, budget: usize) -> Result<Self, String> {
        source
            .validate()
            .map_err(|e| format!("light volume: {e:?}"))?;
        let cost = source
            .geometry
            .sample_count
            .checked_mul(LIGHT_GRID_COLORS_BYTE_COUNT)
            .and_then(|v| v.checked_add(source.roots.len()))
            .and_then(|v| v.checked_add(source.nodes.len()))
            .and_then(|v| v.checked_add(source.leaves.len()))
            .ok_or("light volume size overflow")?;
        if cost > budget {
            return Err("light volume output budget exceeded".into());
        }
        let colors = (0..source.geometry.sample_count)
            .map(|index| {
                source
                    .coefficients(index as u16)
                    .map(|c| spherical_lighting_shell(&c))
                    .map_err(|e| format!("light volume colour {index}: {e:?}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            geometry: source.geometry,
            roots: source.roots.to_vec(),
            nodes: source.nodes.to_vec(),
            leaves: source.leaves.to_vec(),
            colors,
        })
    }

    pub fn sample(&self, pos: [f32; 3], sun: u32) -> Result<SampledLighting, BlockedReason> {
        if pos.iter().any(|p| !p.is_finite()) {
            return Err(BlockedReason::TruncatedZoneData);
        }
        let coordinate = [32.0, 32.0, 64.0];
        let scaled = core::array::from_fn::<_, 3, _>(|a| (pos[a] + 131072.0) / coordinate[a]);
        let cell = scaled.map(f32::floor);
        if cell.iter().any(|&v| v < 0.0 || v >= f32::from(u16::MAX)) {
            return Err(BlockedReason::NoLiveCorner);
        }
        let fraction = core::array::from_fn::<_, 3, _>(|a| scaled[a] - cell[a]);
        let base = cell.map(|v| v as u16);
        let source = LightGridVolume {
            geometry: self.geometry,
            roots: &self.roots,
            nodes: &self.nodes,
            leaves: &self.leaves,
            samples: &[],
        };
        let mut weights = [0.0; 8];
        let mut corner_primaries = [None; 8];
        let mut values = [0.0; LIGHT_GRID_COLORS_BYTE_COUNT];
        let mut live = 0;
        let mut total = 0.0;
        let mut sun_weight = 0.0;
        let mut primaries = [0.0; 256];
        for corner in 0..8 {
            let upper = [corner & 1 != 0, corner & 2 != 0, corner & 4 != 0];
            let weight = (0..3)
                .map(|a| {
                    if upper[a] {
                        fraction[a]
                    } else {
                        1.0 - fraction[a]
                    }
                })
                .product::<f32>();
            weights[corner] = weight;
            if weight <= 0.001 {
                continue;
            }
            let coords = core::array::from_fn(|a| base[a] + u16::from(upper[a]));
            let Some(sample) = source
                .sample(coords)
                .map_err(|_| BlockedReason::TruncatedZoneData)?
            else {
                continue;
            };
            let colors = self
                .colors
                .get(usize::from(sample.color))
                .ok_or(BlockedReason::TruncatedZoneData)?;
            for (value, &color) in values.iter_mut().zip(colors) {
                *value += f32::from(color) * weight;
            }
            corner_primaries[corner] = Some(sample.primary);
            primaries[usize::from(sample.primary)] += weight;
            total += weight;
            sun_weight += if sample.sun_visible { weight } else { 0.0 };
            live += 1;
        }
        if total <= 0.0 {
            return Err(BlockedReason::NoLiveCorner);
        }
        let colors = values.map(|v| (v / total).round().clamp(0.0, 255.0) as u8);
        let alpha = (sun_weight / total * 255.0).round().clamp(0.0, 255.0) as u8;
        let compressed =
            light_grid_compress_colors(&colors, alpha).ok_or(BlockedReason::TruncatedZoneData)?;
        let mut tile = [0; MODEL_LIGHTING_TILE_BYTES];
        if !light_grid_expand_shell_to_tile_rgba(&colors, alpha, &mut tile) {
            return Err(BlockedReason::TruncatedZoneData);
        }
        let picked = primaries
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or(0, |(i, _)| i as u8);
        let primary = if alpha != 0 {
            u8::try_from(sun).unwrap_or(0)
        } else {
            0
        };
        Ok(SampledLighting {
            live_corners: live,
            weights,
            path: if live == 1 {
                LightGridAtPointPath::SetFromIndex
            } else {
                LightGridAtPointPath::BlendAndSet
            },
            sample_count: live as u32,
            matching_primary: primaries[usize::from(picked)],
            traced_influence: 0.0,
            total,
            picked_primary: primary,
            picked_before_remap: picked,
            corner_primaries,
            needs_trace_flag: false,
            corners_needing_sight: 0,
            corners_sight_cleared: 0,
            corners_sight_suppressed: 0,
            colors,
            compressed: [compressed.r, compressed.g, compressed.b],
            tile,
        })
    }
}

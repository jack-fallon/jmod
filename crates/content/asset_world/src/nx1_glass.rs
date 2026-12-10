use fastfile_nx1::{FxWorldGeometry, Ptr, ZoneStream};
use fx_iw4::{
    FX_GLASS_DEF, FX_GLASS_GEOMETRY_DATA, FX_GLASS_INIT_AREA_X2, FX_GLASS_INIT_DEF_INDEX,
    FX_GLASS_INIT_FAN_DATA_COUNT, FX_GLASS_INIT_ORIGIN, FX_GLASS_INIT_PIECE_STATE,
    FX_GLASS_INIT_SUPPORT_MASK, FX_GLASS_INIT_TEXCOORD, FX_GLASS_INIT_VERT_COUNT,
};

use crate::FxGlassReset;
use crate::glass_catalog::assemble_fx_glass_reset;

const DEF_STRIDE: usize = 44;
const INIT_STRIDE: usize = 64;
const INIT_RADIUS: usize = 32;
const INIT_TEXCOORD: usize = 36;
const INIT_SUPPORT_MASK: usize = 44;
const INIT_AREA_X2: usize = 48;
const INIT_COUNTS: usize = 52;
const PLACE_RADIUS: usize = 28;
const DEF_COLOR: usize = 20;

pub const NX1_GLASS_DEF_MATERIAL: usize = 24;
pub const NX1_GLASS_DEF_MATERIAL_SHATTERED: usize = 28;

pub fn nx1_glass_def_material_slots(g: &FxWorldGeometry) -> Vec<(Ptr, Ptr)> {
    let Some(defs) = g.defs else {
        return Vec::new();
    };
    (0..g.def_count)
        .map(|i| {
            let def = defs.at(i * DEF_STRIDE);
            (
                def.at(NX1_GLASS_DEF_MATERIAL),
                def.at(NX1_GLASS_DEF_MATERIAL_SHATTERED),
            )
        })
        .collect()
}

fn put_f32(row: &mut [u8], at: usize, value: f32) {
    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// The Xbox glass tables are big-endian and laid out wider than the native
/// runtime's rows; every field is re-encoded rather than copied.
pub fn build_nx1_fx_glass_reset(s: &ZoneStream<'_>, g: &FxWorldGeometry) -> Option<FxGlassReset> {
    if g.init_piece_count == 0 {
        return None;
    }
    let defs_base = g.defs?;
    let mut defs = Vec::with_capacity(g.def_count);
    for i in 0..g.def_count {
        let src = defs_base.at(i * DEF_STRIDE);
        let mut row = [0u8; FX_GLASS_DEF];
        for word in 0..5 {
            put_f32(&mut row, word * 4, s.f32_at(src, word * 4).ok()?);
        }
        row[DEF_COLOR..DEF_COLOR + 4].copy_from_slice(s.slice_at(src, DEF_COLOR, 4).ok()?);
        defs.push(row);
    }

    let states = g.init_piece_states?;
    let mut init_piece_states = Vec::with_capacity(g.init_piece_count);
    let mut word_kinds = Vec::new();
    for i in 0..g.init_piece_count {
        let src = states.at(i * INIT_STRIDE);
        let mut row = [0u8; FX_GLASS_INIT_PIECE_STATE];
        for word in 0..4 {
            put_f32(&mut row, word * 4, s.f32_at(src, word * 4).ok()?);
        }
        for word in 0..3 {
            put_f32(
                &mut row,
                FX_GLASS_INIT_ORIGIN + word * 4,
                s.f32_at(src, FX_GLASS_INIT_ORIGIN + word * 4).ok()?,
            );
        }
        put_f32(&mut row, PLACE_RADIUS, s.f32_at(src, INIT_RADIUS).ok()?);
        put_f32(
            &mut row,
            FX_GLASS_INIT_TEXCOORD,
            s.f32_at(src, INIT_TEXCOORD).ok()?,
        );
        put_f32(
            &mut row,
            FX_GLASS_INIT_TEXCOORD + 4,
            s.f32_at(src, INIT_TEXCOORD + 4).ok()?,
        );
        row[FX_GLASS_INIT_SUPPORT_MASK..FX_GLASS_INIT_SUPPORT_MASK + 4]
            .copy_from_slice(&s.u32_at(src, INIT_SUPPORT_MASK).ok()?.to_le_bytes());
        put_f32(
            &mut row,
            FX_GLASS_INIT_AREA_X2,
            s.f32_at(src, INIT_AREA_X2).ok()?,
        );
        let counts = s.slice_at(src, INIT_COUNTS, 3).ok()?;
        row[FX_GLASS_INIT_DEF_INDEX] = counts[0];
        row[FX_GLASS_INIT_VERT_COUNT] = counts[1];
        row[FX_GLASS_INIT_FAN_DATA_COUNT] = counts[2];
        if usize::from(counts[0]) >= g.def_count {
            return None;
        }
        word_kinds.extend(std::iter::repeat_n(true, usize::from(counts[1])));
        word_kinds.extend(std::iter::repeat_n(false, usize::from(counts[2])));
        init_piece_states.push(row);
    }

    // Contour words are two signed 16-bit coordinates; fan words are byte
    // triangle indices and keep their byte order.
    let geo = g.init_geo_data?;
    if word_kinds.len() > g.init_geo_data_count {
        return None;
    }
    let mut init_geo_data = Vec::with_capacity(g.init_geo_data_count);
    for i in 0..g.init_geo_data_count {
        let raw = s
            .slice_at(geo, i * FX_GLASS_GEOMETRY_DATA, FX_GLASS_GEOMETRY_DATA)
            .ok()?;
        let word = if word_kinds.get(i).copied().unwrap_or(false) {
            [raw[1], raw[0], raw[3], raw[2]]
        } else {
            [raw[0], raw[1], raw[2], raw[3]]
        };
        init_geo_data.push(word);
    }

    let lighting_handles = match g.init_piece_indices {
        Some(base) => (0..g.init_piece_count)
            .map(|i| s.u16_at(base, i * 2).ok())
            .collect::<Option<Vec<_>>>()?,
        None => Vec::new(),
    };

    assemble_fx_glass_reset(
        init_piece_states,
        init_geo_data,
        defs,
        lighting_handles,
        g.piece_limit,
        g.geo_data_limit,
    )
}

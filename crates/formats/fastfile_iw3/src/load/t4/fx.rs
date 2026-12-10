use super::{
    AssetLinkSink, always_array, asset_header, asset_ptr_at, count_i32, count_u8, follow_name,
};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, ZoneStream};

const FX_EFFECT_DEF: usize = 36;
const FX_ELEM_DEF: usize = 256;
const FX_ELEM_VEL_STATE_SAMPLE: usize = 96;
const FX_ELEM_VIS_STATE_SAMPLE: usize = 48;
const FX_TRAIL_DEF: usize = 28;
const FX_TRAIL_VERTEX: usize = 20;

const FX_ELEM_TYPE_CLOUD: u8 = 5;
const FX_ELEM_TYPE_MODEL: u8 = 6;
const FX_ELEM_TYPE_SOUND: u8 = 9;
const FX_ELEM_TYPE_DECAL: u8 = 10;
const FX_ELEM_TYPE_RUNNER: u8 = 11;

pub(super) fn load_fx(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, FX_EFFECT_DEF)?;
    follow_name(s, p, 0)?;
    let elems = count_i32(s, p, 16)? + count_i32(s, p, 20)? + count_i32(s, p, 24)?;
    if let Some(arr) = always_array(s, p.at(32), 4, FX_ELEM_DEF * elems)? {
        for i in 0..elems {
            load_elem_def(s, links, arr.at(i * FX_ELEM_DEF))?;
        }
    }
    links.capture_fx(s, p)?;
    s.pop()
}

fn load_elem_def(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink, elem: Ptr) -> Result<()> {
    let ty = s.u8_at(elem, 180)?;
    let visuals = count_u8(s, elem, 181)?;
    let vel = count_u8(s, elem, 182)? + 1;
    always_array(s, elem.at(184), 4, FX_ELEM_VEL_STATE_SAMPLE * vel)?;
    let vis = count_u8(s, elem, 183)? + 1;
    always_array(s, elem.at(188), 4, FX_ELEM_VIS_STATE_SAMPLE * vis)?;

    if ty == FX_ELEM_TYPE_DECAL {
        if let Some(marks) = always_array(s, elem.at(192), 4, 8 * visuals)? {
            for i in 0..visuals {
                asset_ptr_at(s, links, AssetType::Material, marks.at(i * 8))?;
                asset_ptr_at(s, links, AssetType::Material, marks.at(i * 8 + 4))?;
            }
        }
    } else if visuals > 1 {
        if let Some(arr) = always_array(s, elem.at(192), 4, 4 * visuals)? {
            for i in 0..visuals {
                load_visual(s, links, ty, arr.at(i * 4))?;
            }
        }
    } else {
        load_visual(s, links, ty, elem.at(192))?;
    }

    for field in [220, 224, 228] {
        follow_name(s, elem, field)?;
    }
    if let Some(trail) = always_array(s, elem.at(248), 4, FX_TRAIL_DEF)? {
        let verts = count_i32(s, trail, 12)?;
        always_array(s, trail.at(16), 4, FX_TRAIL_VERTEX * verts)?;
        let inds = count_i32(s, trail, 20)?;
        always_array(s, trail.at(24), 2, 2 * inds)?;
    }
    Ok(())
}

fn load_visual(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
    ty: u8,
    slot: Ptr,
) -> Result<()> {
    match ty {
        0..=FX_ELEM_TYPE_CLOUD => asset_ptr_at(s, links, AssetType::Material, slot),
        FX_ELEM_TYPE_MODEL => asset_ptr_at(s, links, AssetType::XModel, slot),
        FX_ELEM_TYPE_RUNNER | FX_ELEM_TYPE_SOUND => follow_name(s, slot, 0),
        _ => Ok(()),
    }
}

const FX_IMPACT_ENTRY: usize = 140;
const FX_IMPACT_SURFACES: usize = 16;

/// Sixteen surface rows of 31 non-flesh and 4 flesh effects.
pub(super) fn load_impact_fx(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, 8)?;
    follow_name(s, p, 0)?;
    if let Some(arr) = always_array(s, p.at(4), 4, FX_IMPACT_ENTRY * FX_IMPACT_SURFACES)? {
        for i in 0..FX_IMPACT_SURFACES * FX_IMPACT_ENTRY / 4 {
            asset_ptr_at(s, links, AssetType::Fx, arr.at(4 * i))?;
        }
    }
    s.pop()
}

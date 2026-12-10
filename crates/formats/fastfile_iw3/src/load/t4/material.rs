use super::{
    AssetLinkSink, always_array, asset_header, asset_ptr_at, count_i32, count_u8, count_u16,
    follow_name, reusable,
};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, XFILE_BLOCK_TEMP, ZonePtr, ZoneStream};

pub(crate) const MATERIAL: usize = 112;
pub(crate) const MATERIAL_TECHNIQUE_SET_OFF: usize = 96;
pub(crate) const MATERIAL_TEXTURE_TABLE_OFF: usize = 100;
pub(crate) const MATERIAL_TEXTURE_DEF: usize = 16;
const MATERIAL_CONSTANT_DEF: usize = 32;
const GFX_STATE_BITS: usize = 8;
const WATER: usize = 68;
const TS_WATER_MAP: u8 = 0xB;

pub(crate) const TECHNIQUE_SET: usize = 248;
pub(crate) const TECHNIQUE_COUNT: usize = 59;
pub(crate) const TECHNIQUE_SET_TECHNIQUES_OFF: usize = 12;
pub(crate) const MATERIAL_PASS: usize = 20;
const VERTEX_DECL: usize = 104;
const SHADER: usize = 16;
const SHADER_ARGUMENT: usize = 8;
const MTL_ARG_LITERAL_VERTEX_CONST: u16 = 1;
const MTL_ARG_LITERAL_PIXEL_CONST: u16 = 7;

pub(crate) const GFX_IMAGE: usize = 36;
pub(crate) const GFX_IMAGE_LOAD_DEF_HEADER: usize = 16;

pub(super) fn load_material(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, MATERIAL)?;
    follow_name(s, p, 0)?;
    asset_ptr_at(
        s,
        links,
        AssetType::TechniqueSet,
        p.at(MATERIAL_TECHNIQUE_SET_OFF),
    )?;

    let textures = count_u8(s, p, 91)?;
    if let Some((table, true)) = reusable(
        s,
        p.at(MATERIAL_TEXTURE_TABLE_OFF),
        4,
        MATERIAL_TEXTURE_DEF * textures,
    )? {
        for i in 0..textures {
            let def = table.at(i * MATERIAL_TEXTURE_DEF);
            if s.u8_at(def, 7)? == TS_WATER_MAP {
                if let Some((water, true)) = reusable(s, def.at(12), 4, WATER)? {
                    let cells = count_i32(s, water, 12)? * count_i32(s, water, 16)?;
                    always_array(s, water.at(4), 4, 8 * cells)?;
                    always_array(s, water.at(8), 4, 4 * cells)?;
                    asset_ptr_at(s, links, AssetType::Image, water.at(64))?;
                }
            } else {
                asset_ptr_at(s, links, AssetType::Image, def.at(12))?;
            }
        }
    }

    let constants = count_u8(s, p, 92)?;
    reusable(s, p.at(104), 16, MATERIAL_CONSTANT_DEF * constants)?;
    let state_bits = count_u8(s, p, 93)?;
    reusable(s, p.at(108), 4, GFX_STATE_BITS * state_bits)?;
    links.capture_material(s, p)?;
    s.pop()
}

pub(super) fn load_technique_set(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, TECHNIQUE_SET)?;
    follow_name(s, p, 0)?;
    for i in 0..TECHNIQUE_COUNT {
        load_technique(s, p.at(TECHNIQUE_SET_TECHNIQUES_OFF + i * 4))?;
    }
    links.capture_technique_set(s, p)?;
    s.pop()
}

/// A technique ends in its pass array, sized by its own pass count.
fn load_technique(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<()> {
    let head = match s.ptr_at(slot, 0)? {
        ZonePtr::Null => return Ok(()),
        ZonePtr::Offset(target) => {
            s.note_offset(target);
            let body = s.resolve_alias(target);
            return s.fixup_slot(slot, body);
        }
        ZonePtr::Following | ZonePtr::Insert => {
            s.begin_body(slot)?;
            let peek = s.peek(8);
            let passes = if peek.len() == 8 {
                u16::from_le_bytes([peek[6], peek[7]]) as usize
            } else {
                0
            };
            let head = s.alloc_load(4, 8 + MATERIAL_PASS * passes)?;
            s.fixup_slot(slot, head)?;
            head
        }
    };
    let passes = count_u16(s, head, 6)?;
    for i in 0..passes {
        load_material_pass(s, head.at(8 + i * MATERIAL_PASS))?;
    }
    follow_name(s, head, 0)
}

fn load_material_pass(s: &mut ZoneStream<'_>, pass: Ptr) -> Result<()> {
    reusable(s, pass, 4, VERTEX_DECL)?;
    for field in [4, 8] {
        if let Some((shader, true)) = reusable(s, pass.at(field), 4, SHADER)? {
            follow_name(s, shader, 0)?;
            let words = count_u16(s, shader, 12)?;
            always_array(s, shader.at(8), 4, 4 * words)?;
        }
    }
    let args = count_u8(s, pass, 12)? + count_u8(s, pass, 13)? + count_u8(s, pass, 14)?;
    if let Some(arr) = always_array(s, pass.at(16), 4, SHADER_ARGUMENT * args)? {
        for i in 0..args {
            let arg = arr.at(i * SHADER_ARGUMENT);
            let ty = s.u16_at(arg, 0)?;
            if ty == MTL_ARG_LITERAL_VERTEX_CONST || ty == MTL_ARG_LITERAL_PIXEL_CONST {
                reusable(s, arg.at(4), 4, 16)?;
            }
        }
    }
    Ok(())
}

pub(super) fn load_image(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, GFX_IMAGE)?;
    follow_name(s, p, 32)?;
    let load_def = load_image_def(s, p.at(4))?;
    links.capture_image(s, p, load_def)?;
    s.pop()
}

/// The pixels follow the load def's header, `resourceSize` bytes of them.
fn load_image_def(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<Option<Ptr>> {
    match s.ptr_at(slot, 0)? {
        ZonePtr::Null => Ok(None),
        ZonePtr::Offset(target) => {
            s.note_offset(target);
            let body = s.resolve_alias(target);
            s.fixup_slot(slot, body)?;
            Ok(Some(body))
        }
        ZonePtr::Following | ZonePtr::Insert => {
            s.push(XFILE_BLOCK_TEMP)?;
            s.begin_body(slot)?;
            let peek = s.peek(GFX_IMAGE_LOAD_DEF_HEADER);
            let resource = if peek.len() == GFX_IMAGE_LOAD_DEF_HEADER {
                u32::from_le_bytes([peek[12], peek[13], peek[14], peek[15]]) as usize
            } else {
                0
            };
            let body = s.alloc_load(4, GFX_IMAGE_LOAD_DEF_HEADER + resource)?;
            s.fixup_slot(slot, body)?;
            s.pop()?;
            Ok(Some(body))
        }
    }
}

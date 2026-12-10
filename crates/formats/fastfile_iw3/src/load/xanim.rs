//! Animation parts (swaying trees, flags and other animated props). Only
//! walked, not captured: the layout matches BO1's, minus the capture.

use super::{AssetLinkSink, always_array, asset_header, follow_name};
use crate::zone::{Ptr, Result, ZoneError, ZonePtr, ZoneStream};

const XANIM_PARTS: usize = 88;
const XANIM_NOTIFY_INFO: usize = 8;
const XANIM_DELTA_PART: usize = 8;

pub(super) fn load_xanim_parts(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, XANIM_PARTS)?;
    let data_byte = s.u16_at(p, 4)? as usize;
    let data_short = s.u16_at(p, 6)? as usize;
    let data_int = s.u16_at(p, 8)? as usize;
    let random_byte = s.u16_at(p, 10)? as usize;
    let random_int = s.u16_at(p, 12)? as usize;
    let numframes = s.u16_at(p, 14)? as usize;
    let bones = s.u8_at(p, 18 + 9)? as usize;
    let notifies = s.u8_at(p, 28)? as usize;
    let random_short = s.u32_at(p, 32)? as usize;
    let indices = s.u32_at(p, 36)? as usize;

    follow_name(s, p, 0)?;
    always_array(s, p.at(48), 2, 2 * bones)?;
    always_array(s, p.at(80), 4, XANIM_NOTIFY_INFO * notifies)?;
    if let Some(delta) = always_array(s, p.at(84), 4, XANIM_DELTA_PART)? {
        load_part_trans(s, delta, numframes)?;
        load_delta_quat(s, delta.at(4), numframes)?;
    }
    always_array(s, p.at(52), 1, data_byte)?;
    always_array(s, p.at(56), 2, 2 * data_short)?;
    always_array(s, p.at(60), 4, 4 * data_int)?;
    always_array(s, p.at(64), 2, 2 * random_short)?;
    always_array(s, p.at(68), 1, random_byte)?;
    always_array(s, p.at(72), 4, 4 * random_int)?;
    if numframes < 0x100 {
        always_array(s, p.at(76), 1, indices)?;
    } else {
        always_array(s, p.at(76), 2, 2 * indices)?;
    }
    links.capture_xanim(s, p)?;
    s.pop()
}

fn indices_bytes(size: usize, numframes: usize) -> usize {
    let n = size + 1;
    if numframes >= 0x100 { 2 * n } else { n }
}

/// The part's own `size` field sets how long its trailing index array is,
/// so the header is peeked before it is allocated.
fn peek_size(s: &mut ZoneStream<'_>, slot: Ptr) -> Result<Option<(usize, u8)>> {
    if matches!(s.ptr_at(slot, 0)?, ZonePtr::Null) {
        return Ok(None);
    }
    s.align_pos(4)?;
    let peek = s.peek(4);
    if peek.len() < 4 {
        return Err(ZoneError::Truncated {
            at: s.cursor(),
            needed: 4,
            len: s.len(),
        });
    }
    Ok(Some((
        u16::from_le_bytes([peek[0], peek[1]]) as usize,
        peek[2],
    )))
}

fn load_part_trans(s: &mut ZoneStream<'_>, slot: Ptr, numframes: usize) -> Result<()> {
    let Some((size, small)) = peek_size(s, slot)? else {
        return Ok(());
    };
    let total = if size == 0 {
        4 + 12
    } else {
        4 + 28 + indices_bytes(size, numframes)
    };
    let body = s.alloc_load(1, total)?;
    s.fixup_slot(slot, body)?;
    if size != 0 {
        let frames = body.at(28);
        if small != 0 {
            always_array(s, frames, 1, 3 * (size + 1))?;
        } else {
            always_array(s, frames, 4, 6 * (size + 1))?;
        }
    }
    Ok(())
}

fn load_delta_quat(s: &mut ZoneStream<'_>, slot: Ptr, numframes: usize) -> Result<()> {
    let Some((size, _)) = peek_size(s, slot)? else {
        return Ok(());
    };
    let total = if size == 0 {
        4 + 4
    } else {
        4 + 4 + indices_bytes(size, numframes)
    };
    let body = s.alloc_load(1, total)?;
    s.fixup_slot(slot, body)?;
    if size != 0 {
        always_array(s, body.at(4), 4, 4 * (size + 1))?;
    }
    Ok(())
}

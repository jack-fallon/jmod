use super::{
    AssetLinkSink, always_array, asset_header, asset_ptr_at, count_i32, count_u8, count_u16,
    follow_name, reusable, reusable_in,
};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, XFILE_BLOCK_INDEX, XFILE_BLOCK_VERTEX, ZoneStream};

pub(crate) const XMODEL: usize = 220;
pub(crate) const XMODEL_NUM_COLL_SURFS_OFF: usize = 156;
pub(crate) const XSURFACE: usize = 56;
const XMODEL_COLL_SURF: usize = 44;
const XMODEL_COLL_TRI: usize = 48;
const XBONE_INFO: usize = 40;
const DOBJ_ANIM_MAT: usize = 32;
const XMODEL_QUAT: usize = 8;
pub(crate) const GFX_PACKED_VERTEX: usize = 32;
const XRIGID_VERT_LIST: usize = 12;
const XSURFACE_COLLISION_TREE: usize = 40;
const XSURFACE_COLLISION_NODE: usize = 16;
const PHYS_GEOM_LIST: usize = 44;
const PHYS_GEOM_INFO: usize = 68;
const BRUSH_WRAPPER: usize = 80;
pub(crate) const CBRUSHSIDE: usize = 12;
pub(crate) const CPLANE: usize = 20;
const XMODEL_PIECE: usize = 16;

pub(super) fn load_xmodel(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, XMODEL)?;
    let bones = count_u8(s, p, 4)?;
    let root_bones = count_u8(s, p, 5)?;
    let surfs = count_u8(s, p, 6)?;
    let child_bones = bones.saturating_sub(root_bones);

    follow_name(s, p, 0)?;
    reusable(s, p.at(8), 2, 2 * bones)?;
    reusable(s, p.at(12), 1, child_bones)?;
    reusable(s, p.at(16), 2, XMODEL_QUAT * child_bones)?;
    // Counted as a vec4 per bone though only a vec3 is read.
    reusable(s, p.at(20), 4, 4 * 4 * child_bones)?;
    reusable(s, p.at(24), 1, bones)?;
    reusable(s, p.at(28), 4, DOBJ_ANIM_MAT * bones)?;

    if let Some(arr) = always_array(s, p.at(32), 4, XSURFACE * surfs)? {
        for i in 0..surfs {
            load_xsurface(s, arr.at(i * XSURFACE))?;
        }
    }
    if let Some(arr) = always_array(s, p.at(36), 4, 4 * surfs)? {
        for i in 0..surfs {
            asset_ptr_at(s, links, AssetType::Material, arr.at(i * 4))?;
        }
    }

    let coll_surfs = count_i32(s, p, XMODEL_NUM_COLL_SURFS_OFF)?;
    if let Some(arr) = always_array(s, p.at(152), 4, XMODEL_COLL_SURF * coll_surfs)? {
        for i in 0..coll_surfs {
            let surf = arr.at(i * XMODEL_COLL_SURF);
            let tris = count_i32(s, surf, 4)?;
            always_array(s, surf, 4, XMODEL_COLL_TRI * tris)?;
        }
    }
    always_array(s, p.at(164), 4, XBONE_INFO * bones)?;

    asset_ptr_at(s, links, AssetType::PhysPreset, p.at(212))?;
    if let Some((list, true)) = reusable(s, p.at(216), 4, PHYS_GEOM_LIST)? {
        let count = s.u32_at(list, 0)? as usize;
        if let Some((geoms, true)) = reusable(s, list.at(4), 4, PHYS_GEOM_INFO * count)? {
            for i in 0..count {
                let geom = geoms.at(i * PHYS_GEOM_INFO);
                if let Some(brush) = always_array(s, geom, 4, BRUSH_WRAPPER)? {
                    load_brush_wrapper(s, brush)?;
                }
            }
        }
    }
    links.capture_xmodel(s, p)?;
    s.pop()
}

fn load_xsurface(s: &mut ZoneStream<'_>, surf: Ptr) -> Result<()> {
    let vert_count = count_u16(s, surf, 2)?;
    let tri_count = count_u16(s, surf, 4)?;

    let blend = |i: usize| -> Result<usize> { Ok(s.i16_at(surf, 16 + 2 * i)?.max(0) as usize) };
    let blend_count = blend(0)? + 3 * blend(1)? + 5 * blend(2)? + 7 * blend(3)?;
    reusable(s, surf.at(24), 2, 2 * blend_count)?;

    reusable_in(
        s,
        XFILE_BLOCK_VERTEX,
        surf.at(28),
        16,
        GFX_PACKED_VERTEX * vert_count,
    )?;

    let lists = s.u32_at(surf, 32)? as usize;
    if let Some((arr, true)) = reusable(s, surf.at(36), 4, XRIGID_VERT_LIST * lists)? {
        for i in 0..lists {
            let list = arr.at(i * XRIGID_VERT_LIST);
            if let Some((tree, true)) = reusable(s, list.at(8), 4, XSURFACE_COLLISION_TREE)? {
                let nodes = s.u32_at(tree, 24)? as usize;
                always_array(s, tree.at(28), 16, XSURFACE_COLLISION_NODE * nodes)?;
                let leafs = s.u32_at(tree, 32)? as usize;
                always_array(s, tree.at(36), 2, 2 * leafs)?;
            }
        }
    }

    reusable_in(s, XFILE_BLOCK_INDEX, surf.at(12), 16, 6 * tri_count)?;
    Ok(())
}

fn load_brush_wrapper(s: &mut ZoneStream<'_>, brush: Ptr) -> Result<()> {
    let sides = s.u32_at(brush, 28)? as usize;
    if let Some(arr) = always_array(s, brush.at(32), 4, CBRUSHSIDE * sides)? {
        for i in 0..sides {
            reusable(s, arr.at(i * CBRUSHSIDE), 4, CPLANE)?;
        }
    }
    let edges = count_i32(s, brush, 72)?;
    always_array(s, brush.at(48), 1, edges)?;
    reusable(s, brush.at(76), 4, CPLANE * sides)?;
    Ok(())
}

pub(super) fn load_xmodel_pieces(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
) -> Result<()> {
    let p = asset_header(s, 4, 12)?;
    load_xmodel_pieces_body(s, links, p)?;
    s.pop()
}

pub(super) fn load_xmodel_pieces_body(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
    p: Ptr,
) -> Result<()> {
    follow_name(s, p, 0)?;
    let count = count_i32(s, p, 4)?;
    if let Some(arr) = always_array(s, p.at(8), 4, XMODEL_PIECE * count)? {
        for i in 0..count {
            asset_ptr_at(s, links, AssetType::XModel, arr.at(i * XMODEL_PIECE))?;
        }
    }
    Ok(())
}

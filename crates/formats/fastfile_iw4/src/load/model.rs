use asset_iw4::size as sz;

use super::{AssetLinkSink, asset_ptr_at, follow_name};
use crate::{
    asset_type::AssetType,
    zone::{
        Ptr, Result, XFILE_BLOCK_INDEX, XFILE_BLOCK_VERTEX, XFILE_BLOCK_VIRTUAL, XModelGeometry,
        ZonePtr, ZoneStream,
    },
};

/// CoD Online's XModel (x86): `noScalePartBits` and each LOD's `partBits`
/// hold 8 words, not 6, and each LOD has one more pointer, so the header is
/// 360 bytes and every field after the LOD array sits 56 bytes later.
const CODOL_XMODEL: usize = 360;
const CODOL_LOD_INFO: usize = 56;
/// CoD Online's XModelSurfs: 12 more bytes of part bits (48 in all).
const CODOL_XMODEL_SURFS: usize = 48;
/// CoD Online's XSurface (84 bytes): a u16 before the vertex and triangle
/// counts, 32-bit base indices, one more pointer after `verts0` and 12 more
/// bytes of part bits, so every field from `vertCount` on moves.
const CODOL_XSURFACE: usize = 84;
const CODOL_TAIL: usize = CODOL_XMODEL - sz::XMODEL;

pub(super) fn load_xmodel(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = s.alloc_load(4, s.layout3(sz::XMODEL, 408, CODOL_XMODEL))?;

    let num_bones = s.u8_at(p, s.layout(4, 8))? as usize;
    let num_root_bones = s.u8_at(p, s.layout(5, 9))? as usize;
    let num_surfs = s.u8_at(p, s.layout(6, 10))? as usize;
    let num_coll_surfs = s.i32_at(p, s.layout3(248, 336, 248 + CODOL_TAIL))?.max(0) as usize;

    let num_child = num_bones.saturating_sub(num_root_bones);

    s.push(XFILE_BLOCK_VIRTUAL)?;
    follow_name(s, p, 0)?;

    s.plain_array(p, s.layout3(36, 40, 44), 2, 2, num_bones)?;
    s.plain_array(p, s.layout3(40, 48, 48), 1, 1, num_child)?;
    s.plain_array(p, s.layout3(44, 56, 52), 2, sz::XMODEL_QUAT, num_child)?;
    s.plain_array(p, s.layout3(48, 64, 56), 4, 4, num_child * 3)?;
    s.plain_array(p, s.layout3(52, 72, 60), 1, 1, num_bones)?;
    let part_classification = match s.ptr_at(p, s.layout3(52, 72, 60))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    s.plain_array(p, s.layout3(56, 80, 64), 4, sz::DOBJ_ANIM_MAT, num_bones)?;

    let handles = match s.ptr_at(p, s.layout3(60, 88, 68))? {
        ptr if ptr.is_following() => Some(s.alloc_load(4, s.pointer_bytes() * num_surfs)?),
        ZonePtr::Offset(arr) => {
            s.note_offset(arr);
            Some(s.resolve_alias(arr))
        }
        _ => None,
    };
    if let Some(arr) = handles {
        for i in 0..num_surfs {
            asset_ptr_at(s, links, AssetType::Material, arr.at(i * s.pointer_bytes()))?;
        }
    }

    let mut lod_xsurfaces = [None; 4];
    let mut lod_surface_names = [None; 4];
    for i in 0..4 {
        (lod_xsurfaces[i], lod_surface_names[i]) = load_lod_info(
            s,
            links,
            p.at(s.layout3(64, 96, 72) + i * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO)),
        )?;
    }
    let mut lod_numsurfs = [0u16; 4];
    let mut lod_surf_index = [0u16; 4];
    for lod in 0..4 {
        let lp =
            p.at(s.layout3(64, 96, 72) + lod * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO));
        lod_numsurfs[lod] = s.u16_at(lp, 4)?;
        lod_surf_index[lod] = s.u16_at(lp, 6)?;
    }

    let mut coll_surfs = None;
    if s.begin_body(p.at(s.layout3(244, 328, 244 + CODOL_TAIL)))? {
        let arr = s.alloc_load(4, s.layout(sz::XMODEL_COLL_SURF, 48) * num_coll_surfs)?;
        coll_surfs = Some(arr);
        for i in 0..num_coll_surfs {
            let cp = arr.at(i * s.layout(sz::XMODEL_COLL_SURF, 48));
            let tri_count = s.i32_at(cp, s.layout(4, 8))?.max(0) as usize;
            s.plain_array(cp, 0, 4, sz::XMODEL_COLL_TRI, tri_count)?;
        }
    }

    s.plain_array(
        p,
        s.layout3(256, 344, 256 + CODOL_TAIL),
        4,
        sz::XBONE_INFO,
        num_bones,
    )?;
    let bone_info = match s.ptr_at(p, s.layout3(256, 344, 256 + CODOL_TAIL))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };

    asset_ptr_at(
        s,
        links,
        AssetType::PhysPreset,
        p.at(s.layout3(296, 392, 296 + CODOL_TAIL)),
    )?;
    asset_ptr_at(
        s,
        links,
        AssetType::PhysCollmap,
        p.at(s.layout3(300, 400, 300 + CODOL_TAIL)),
    )?;

    let phys_preset = match s.ptr_at(p, s.layout3(296, 392, 296 + CODOL_TAIL))? {
        ZonePtr::Null => None,
        _ => Some(p.at(s.layout3(296, 392, 296 + CODOL_TAIL))),
    };

    let name = match s.ptr_at(p, 0)? {
        ZonePtr::Offset(name) => Some(s.resolve_alias(name)),
        _ => None,
    };
    let bone_names = match s.ptr_at(p, s.layout3(36, 40, 44))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let parent_list = match s.ptr_at(p, s.layout3(40, 48, 48))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let quats = match s.ptr_at(p, s.layout3(44, 56, 52))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let trans = match s.ptr_at(p, s.layout3(48, 64, 56))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let base_mat = match s.ptr_at(p, s.layout3(56, 80, 64))? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let mut no_scale_part_bits = [0u32; 6];
    for (i, word) in no_scale_part_bits.iter_mut().enumerate() {
        *word = s.u32_at(p, s.layout3(12, 16, 12) + i * 4)?;
    }
    s.record_xmodel(XModelGeometry {
        name,
        material_handles: handles,
        material_handle_count: num_surfs,
        surfaces: lod_xsurfaces[0],
        surface_count: lod_numsurfs[0] as usize,
        lod_xsurfaces,
        lod_surface_names,
        lod_numsurfs,
        lod_surf_index,
        num_bones,
        num_root_bones,
        scale: s.f32_at(p, s.layout(8, 12))?,
        no_scale_part_bits,
        bone_names,
        parent_list,
        quats,
        trans,
        base_mat,
        part_classification,
        bone_info,
        coll_surfs,
        num_coll_surfs: num_coll_surfs as i32,

        coll_lod: i16::from(s.u8_at(p, s.layout3(0xf2, 322, 0xf2 + CODOL_TAIL))? as i8),
        lod_dist: [
            s.f32_at(p, s.layout3(0x40, 96, 72))?,
            s.f32_at(
                p,
                s.layout3(0x40, 96, 72) + s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO),
            )?,
            s.f32_at(
                p,
                s.layout3(0x40, 96, 72) + 2 * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO),
            )?,
            s.f32_at(
                p,
                s.layout3(0x40, 96, 72) + 3 * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO),
            )?,
        ],
        lod_part_bits: {
            let mut rows = [[0u32; 6]; 4];
            for (lod, row) in rows.iter_mut().enumerate() {
                let base = s.layout3(0x40, 96, 72)
                    + lod * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO)
                    + s.layout3(0x0c, 16, 0x10);
                for (i, word) in row.iter_mut().enumerate() {
                    *word = s.u32_at(p, base + i * 4)?;
                }
            }
            rows
        },
        lod_smc: {
            let mut rows = [[0u8; 4]; 4];
            for (lod, row) in rows.iter_mut().enumerate() {
                let base = s.layout3(0x40, 96, 72)
                    + lod * s.layout3(sz::XMODEL_LOD_INFO, 56, CODOL_LOD_INFO)
                    + s.layout3(0x28, 48, 0x34);
                *row = [
                    s.u8_at(p, base)?,
                    s.u8_at(p, base + 1)?,
                    s.u8_at(p, base + 2)?,
                    s.u8_at(p, base + 3)?,
                ];
            }
            rows
        },
        num_lods: s.u8_at(p, s.layout3(0xf1, 321, 0xf1 + CODOL_TAIL))?,
        lod_start: s.u8_at(p, s.layout3(0xf0, 320, 0xf0 + CODOL_TAIL))?,
        contents: s.u32_at(p, s.layout3(0xfc, 340, 0xfc + CODOL_TAIL))?,
        radius: Some(s.f32_at(p, s.layout3(0x104, 352, 0x104 + CODOL_TAIL))?),
        bounds_mid: Some([
            s.f32_at(p, s.layout3(0x108, 356, 0x108 + CODOL_TAIL))?,
            s.f32_at(p, s.layout3(0x10c, 360, 0x10c + CODOL_TAIL))?,
            s.f32_at(p, s.layout3(0x110, 364, 0x110 + CODOL_TAIL))?,
        ]),
        bounds_half: Some([
            s.f32_at(p, s.layout3(0x114, 368, 0x114 + CODOL_TAIL))?,
            s.f32_at(p, s.layout3(0x118, 372, 0x118 + CODOL_TAIL))?,
            s.f32_at(p, s.layout3(0x11c, 376, 0x11c + CODOL_TAIL))?,
        ]),
        phys_preset,
    });

    s.pop()
}

fn load_lod_info(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
    lp: Ptr,
) -> Result<(Option<Ptr>, Option<Ptr>)> {
    let num_surfs = s.u16_at(lp, 4)? as usize;

    s.push(crate::zone::XFILE_BLOCK_TEMP)?;
    let (load, insert_slot) = s.begin_body_with_insert(lp.at(8))?;
    let mut surfaces = if load {
        let body = s.next_ptr(4)?;
        let surfaces = load_xmodel_surfs(s, num_surfs)?;
        s.fixup_slot(lp.at(8), body)?;
        if let (Some(slot), Some(array)) = (insert_slot, surfaces) {
            links.remember_xmodel_surfaces(slot, array);
        }
        let name = match s.ptr_at(body, 0)? {
            ZonePtr::Offset(name) => Some(name),
            _ => None,
        };
        if let (Some(slot), Some(name)) = (insert_slot, name) {
            links.remember_xmodel_surface_name(slot, name);
        }
        (surfaces, name)
    } else {
        match s.ptr_at(lp, 8)? {
            ZonePtr::Offset(model_surfs) => (
                links.xmodel_surfaces(model_surfs),
                links.xmodel_surface_name(model_surfs),
            ),
            _ => (None, None),
        }
    };
    s.pop()?;
    if s.is_codol() {
        // CoD Online's extra LOD field: a string (e.g. "fx10"), streamed
        // after the LOD's surfaces.
        follow_name(s, lp, 12)?;
        // A LOD with surfaces but none in the zone: CoD Online streams them
        // from its model packs, and this string names the file
        // (`models/<name>`).
        if surfaces.0.is_none()
            && num_surfs > 0
            && let ZonePtr::Offset(name) = s.ptr_at(lp, 12)?
        {
            surfaces.1 = Some(s.resolve_alias(name));
        }
    }
    Ok(surfaces)
}

fn load_xmodel_surfs(s: &mut ZoneStream<'_>, num_surfs: usize) -> Result<Option<Ptr>> {
    let p = s.alloc_load(4, s.layout3(sz::XMODEL_SURFS, 48, CODOL_XMODEL_SURFS))?;
    s.push(XFILE_BLOCK_VIRTUAL)?;
    follow_name(s, p, 0)?;

    let surfaces = if s.begin_body(p.at(s.layout(4, 8)))? {
        let arr = s.alloc_load(4, s.layout3(sz::XSURFACE, 88, CODOL_XSURFACE) * num_surfs)?;
        s.fixup_slot(p.at(s.layout(4, 8)), arr)?;
        for i in 0..num_surfs {
            load_xsurface(s, arr.at(i * s.layout3(sz::XSURFACE, 88, CODOL_XSURFACE)))?;
        }
        Some(arr)
    } else {
        None
    };

    s.pop()?;
    Ok(surfaces)
}

fn load_xsurface(s: &mut ZoneStream<'_>, p: Ptr) -> Result<()> {
    let vert_count = s.u16_at(p, s.layout3(2, 2, 4))? as usize;
    let tri_count = s.u16_at(p, s.layout3(4, 4, 6))? as usize;
    let vert_list_count = s.u32_at(p, s.layout3(32, 48, 40))? as usize;

    let vi = p.at(s.layout3(16, 24, 20));
    let blend_len = s.i16_at(vi, 0)?.max(0) as usize
        + 3 * s.i16_at(vi, 2)?.max(0) as usize
        + 5 * s.i16_at(vi, 4)?.max(0) as usize
        + 7 * s.i16_at(vi, 6)?.max(0) as usize;
    s.plain_array(vi, 8, 2, 2, blend_len)?;

    s.push(XFILE_BLOCK_VERTEX)?;
    s.plain_array(
        p,
        s.layout3(28, 40, 32),
        16,
        sz::GFX_PACKED_VERTEX,
        vert_count,
    )?;
    s.pop()?;

    if s.begin_body(p.at(s.layout3(36, 56, 44)))? {
        let arr = s.alloc_load(4, s.layout(sz::XRIGID_VERT_LIST, 16) * vert_list_count)?;
        s.fixup_slot(p.at(s.layout3(36, 56, 44)), arr)?;
        for i in 0..vert_list_count {
            let b = arr.at(i * s.layout(sz::XRIGID_VERT_LIST, 16));
            if s.begin_body(b.at(8))? {
                let tree = load_collision_tree(s)?;
                s.fixup_slot(b.at(8), tree)?;
            }
        }
    }

    s.push(XFILE_BLOCK_INDEX)?;
    s.plain_array(p, s.layout3(12, 16, 16), 16, sz::XSURFACE_TRI16, tri_count)?;
    s.pop()
}

fn load_collision_tree(s: &mut ZoneStream<'_>) -> Result<Ptr> {
    let p = s.alloc_load(4, s.layout(sz::XSURFACE_COLLISION_TREE, 56))?;
    let node_count = s.u32_at(p, 24)? as usize;
    let leaf_count = s.u32_at(p, s.layout(32, 40))? as usize;
    s.plain_array(
        p,
        s.layout(28, 32),
        16,
        sz::XSURFACE_COLLISION_NODE,
        node_count,
    )?;
    s.plain_array(
        p,
        s.layout(36, 48),
        2,
        sz::XSURFACE_COLLISION_LEAF,
        leaf_count,
    )?;
    Ok(p)
}

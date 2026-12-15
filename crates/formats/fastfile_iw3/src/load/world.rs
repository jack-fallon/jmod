use super::model::{CBRUSHSIDE, CPLANE, load_xmodel_pieces_body};
use super::{
    AssetLinkSink, always_array, always_array_in, asset_header, asset_ptr_at, count_i32, count_u8,
    count_u16, follow_name, reusable,
};
use crate::asset_type::AssetType;
use crate::zone::{Ptr, Result, XFILE_BLOCK_RUNTIME, ZoneStream};

pub(crate) const CLIP_MAP: usize = 284;
const CSTATIC_MODEL: usize = 80;
const DMATERIAL: usize = 72;
const CNODE: usize = 8;
const CLEAF: usize = 44;
const CLEAF_BRUSH_NODE: usize = 20;
const COLLISION_BORDER: usize = 28;
const COLLISION_PARTITION: usize = 12;
const COLLISION_AABB_TREE: usize = 32;
const CMODEL: usize = 72;
const CBRUSH: usize = 80;
const DYN_ENTITY_DEF: usize = 96;
const DYN_ENTITY_POSE: usize = 32;
const DYN_ENTITY_CLIENT: usize = 12;
const DYN_ENTITY_COLL: usize = 20;
const XMODEL_PIECES: usize = 12;

pub(super) fn load_clip_map(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, CLIP_MAP)?;
    follow_name(s, p, 0)?;
    let planes = count_i32(s, p, 8)?;
    reusable(s, p.at(12), 4, CPLANE * planes)?;

    let n = s.u32_at(p, 16)? as usize;
    if let Some(arr) = always_array(s, p.at(20), 4, CSTATIC_MODEL * n)? {
        for i in 0..n {
            asset_ptr_at(s, links, AssetType::XModel, arr.at(i * CSTATIC_MODEL + 4))?;
        }
    }
    let n = s.u32_at(p, 24)? as usize;
    always_array(s, p.at(28), 4, DMATERIAL * n)?;
    let n = s.u32_at(p, 32)? as usize;
    if let Some(arr) = always_array(s, p.at(36), 4, CBRUSHSIDE * n)? {
        for i in 0..n {
            reusable(s, arr.at(i * CBRUSHSIDE), 4, CPLANE)?;
        }
    }
    let n = s.u32_at(p, 40)? as usize;
    always_array(s, p.at(44), 1, n)?;
    let n = s.u32_at(p, 48)? as usize;
    if let Some(arr) = always_array(s, p.at(52), 4, CNODE * n)? {
        for i in 0..n {
            reusable(s, arr.at(i * CNODE), 4, CPLANE)?;
        }
    }
    let n = s.u32_at(p, 56)? as usize;
    always_array(s, p.at(60), 4, CLEAF * n)?;
    let n = s.u32_at(p, 72)? as usize;
    always_array(s, p.at(76), 2, 2 * n)?;
    let n = s.u32_at(p, 64)? as usize;
    if let Some(arr) = always_array(s, p.at(68), 4, CLEAF_BRUSH_NODE * n)? {
        for i in 0..n {
            let node = arr.at(i * CLEAF_BRUSH_NODE);
            let brushes = s.i16_at(node, 2)?;
            if brushes > 0 {
                reusable(s, node.at(8), 2, 2 * brushes as usize)?;
            }
        }
    }
    let n = s.u32_at(p, 80)? as usize;
    always_array(s, p.at(84), 4, 4 * n)?;
    let n = s.u32_at(p, 88)? as usize;
    always_array(s, p.at(92), 4, 12 * n)?;
    let tris = count_i32(s, p, 96)?;
    always_array(s, p.at(100), 2, 2 * 3 * tris)?;
    always_array(s, p.at(104), 1, (3 * tris).div_ceil(32) * 4)?;
    let n = count_i32(s, p, 108)?;
    always_array(s, p.at(112), 4, COLLISION_BORDER * n)?;
    let n = count_i32(s, p, 116)?;
    if let Some(arr) = always_array(s, p.at(120), 4, COLLISION_PARTITION * n)? {
        for i in 0..n {
            reusable(s, arr.at(i * COLLISION_PARTITION + 8), 4, COLLISION_BORDER)?;
        }
    }
    let n = count_i32(s, p, 124)?;
    always_array(s, p.at(128), 4, COLLISION_AABB_TREE * n)?;
    let n = s.u32_at(p, 132)? as usize;
    always_array(s, p.at(136), 4, CMODEL * n)?;
    let n = count_u16(s, p, 140)?;
    if let Some(arr) = always_array(s, p.at(144), 16, CBRUSH * n)? {
        for i in 0..n {
            load_brush(s, arr.at(i * CBRUSH))?;
        }
    }
    let vis = count_i32(s, p, 148)? * count_i32(s, p, 152)?;
    always_array(s, p.at(156), 1, vis)?;
    asset_ptr_at(s, links, AssetType::MapEnts, p.at(164))?;
    if let Some((brush, true)) = reusable(s, p.at(168), 16, CBRUSH)? {
        load_brush(s, brush)?;
    }

    let dyn_count = [count_u16(s, p, 244)?, count_u16(s, p, 246)?];
    for (i, count) in dyn_count.into_iter().enumerate() {
        if let Some(arr) = always_array(s, p.at(248 + 4 * i), 4, DYN_ENTITY_DEF * count)? {
            for j in 0..count {
                load_dyn_entity_def(s, links, arr.at(j * DYN_ENTITY_DEF))?;
            }
        }
    }
    for (base, size) in [
        (256, DYN_ENTITY_POSE),
        (264, DYN_ENTITY_CLIENT),
        (272, DYN_ENTITY_COLL),
    ] {
        for (i, count) in dyn_count.into_iter().enumerate() {
            always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(base + 4 * i), 4, size * count)?;
        }
    }
    links.capture_clip_map(s, p)?;
    s.pop()
}

fn load_brush(s: &mut ZoneStream<'_>, brush: Ptr) -> Result<()> {
    if let Some((side, true)) = reusable(s, brush.at(32), 4, CBRUSHSIDE)? {
        reusable(s, side, 4, CPLANE)?;
    }
    reusable(s, brush.at(48), 1, 1)?;
    Ok(())
}

fn load_dyn_entity_def(
    s: &mut ZoneStream<'_>,
    links: &mut dyn AssetLinkSink,
    def: Ptr,
) -> Result<()> {
    asset_ptr_at(s, links, AssetType::XModel, def.at(32))?;
    asset_ptr_at(s, links, AssetType::Fx, def.at(40))?;
    if let Some((pieces, true)) = reusable(s, def.at(44), 4, XMODEL_PIECES)? {
        load_xmodel_pieces_body(s, links, pieces)?;
    }
    asset_ptr_at(s, links, AssetType::PhysPreset, def.at(48))
}

pub(super) fn load_com_world(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, 16)?;
    follow_name(s, p, 0)?;
    let n = s.u32_at(p, 8)? as usize;
    if let Some(arr) = always_array(s, p.at(12), 4, 68 * n)? {
        for i in 0..n {
            follow_name(s, arr, i * 68 + 64)?;
        }
    }
    links.capture_com_world(s, p)?;
    s.pop()
}

pub(super) fn load_game_world(s: &mut ZoneStream<'_>) -> Result<()> {
    // GameWorldMp is only its name.
    let p = asset_header(s, 4, 4)?;
    follow_name(s, p, 0)?;
    s.pop()
}

const PATH_NODE: usize = 128;
const PATH_LINK: usize = 12;
const PATH_BASE_NODE: usize = 16;
const PATH_NODE_TREE: usize = 16;

/// COD4's campaign `GameWorldSp`: its name and the AI path data (nodes and
/// their links, base nodes, chains, visibility and the node tree), walked
/// only so the zone cursor lands on the next asset.
pub(super) fn load_game_world_sp(s: &mut ZoneStream<'_>) -> Result<()> {
    let p = asset_header(s, 4, 44)?;
    follow_name(s, p, 0)?;
    load_path_data(s, p.at(4))?;
    s.pop()
}

/// `PathData`: nodeCount, nodes, basenodes (runtime), chainNodeCount,
/// chainNodeForNode, nodeForChainNode, visBytes, pathVis, nodeTreeCount,
/// nodeTree.
fn load_path_data(s: &mut ZoneStream<'_>, d: Ptr) -> Result<()> {
    let nodes = s.u32_at(d, 0)? as usize;
    if let Some(arr) = always_array(s, d.at(4), 4, PATH_NODE * nodes)? {
        for i in 0..nodes {
            // pathnode_constant_t: totalLinkCount at 62, Links at 64.
            let node = arr.at(i * PATH_NODE);
            let links = s.u16_at(node, 62)? as usize;
            always_array(s, node.at(64), 4, PATH_LINK * links)?;
        }
    }
    // Base nodes are runtime memory: no bytes in the zone.
    always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(8), 16, PATH_BASE_NODE * nodes)?;
    always_array(s, d.at(16), 2, 2 * nodes)?;
    // OpenAssetTools counts this one by nodeCount too, not chainNodeCount.
    always_array(s, d.at(20), 2, 2 * nodes)?;
    let vis = count_i32(s, d, 24)?;
    always_array(s, d.at(28), 1, vis)?;
    let trees = count_i32(s, d, 32)?;
    if let Some(arr) = always_array(s, d.at(36), 4, PATH_NODE_TREE * trees)? {
        for i in 0..trees {
            load_path_node_tree_info(s, arr.at(i * PATH_NODE_TREE))?;
        }
    }
    Ok(())
}

/// A `pathnode_tree_t`'s union: a leaf (axis < 0) holds a node list, an
/// inner node two child trees.
fn load_path_node_tree_info(s: &mut ZoneStream<'_>, tree: Ptr) -> Result<()> {
    if s.i32_at(tree, 0)? < 0 {
        let n = count_i32(s, tree, 8)?;
        always_array(s, tree.at(12), 2, 2 * n)?;
    } else {
        for child in [8, 12] {
            if let Some((node, true)) = reusable(s, tree.at(child), 4, PATH_NODE_TREE)? {
                load_path_node_tree_info(s, node)?;
            }
        }
    }
    Ok(())
}

pub(super) fn load_map_ents(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, 12)?;
    follow_name(s, p, 0)?;
    let chars = count_i32(s, p, 8)?;
    always_array(s, p.at(4), 1, chars)?;
    links.capture_map_ents(s, p)?;
    s.pop()
}

pub(super) fn load_light_def(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, 16)?;
    follow_name(s, p, 0)?;
    asset_ptr_at(s, links, AssetType::Image, p.at(4))?;
    links.capture_light_def(s, p)?;
    s.pop()
}

pub(crate) const GFX_WORLD: usize = 732;
const GFX_LIGHT: usize = 64;
const GFX_REFLECTION_PROBE: usize = 16;
const GFX_CELL: usize = 56;
const GFX_AABB_TREE: usize = 44;
const GFX_PORTAL: usize = 68;
const GFX_LIGHT_GRID_COLORS: usize = 168;
const GFX_BRUSH_MODEL: usize = 56;
pub(crate) const GFX_WORLD_VERTEX: usize = 44;
const GFX_SHADOW_GEOMETRY: usize = 12;
const GFX_LIGHT_REGION: usize = 8;
const GFX_LIGHT_REGION_HULL: usize = 80;
const GFX_LIGHT_REGION_AXIS: usize = 20;
const GFX_STATIC_MODEL_INST: usize = 28;
pub(crate) const GFX_SURFACE: usize = 48;
const GFX_CULL_GROUP: usize = 32;
pub(crate) const GFX_STATIC_MODEL_DRAW_INST: usize = 76;

pub(super) fn load_gfx_world(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink) -> Result<()> {
    let p = asset_header(s, 4, GFX_WORLD)?;
    follow_name(s, p, 0)?;
    follow_name(s, p, 4)?;
    let n = count_i32(s, p, 16)?;
    always_array(s, p.at(20), 2, 2 * n)?;
    let n = count_i32(s, p, 32)?;
    always_array(s, p.at(36), 4, 4 * n)?;
    asset_ptr_at(s, links, AssetType::Image, p.at(40))?;
    if let Some((light, true)) = reusable(s, p.at(200), 4, GFX_LIGHT)? {
        asset_ptr_at(s, links, AssetType::LightDef, light.at(60))?;
    }

    let probes = s.u32_at(p, 228)? as usize;
    if let Some(arr) = always_array(s, p.at(232), 4, GFX_REFLECTION_PROBE * probes)? {
        for i in 0..probes {
            asset_ptr_at(
                s,
                links,
                AssetType::Image,
                arr.at(i * GFX_REFLECTION_PROBE + 12),
            )?;
        }
    }
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(236), 4, 4 * probes)?;

    let cells = count_i32(s, p, 240)?;
    let planes = count_i32(s, p, 8)?;
    reusable(s, p.at(244), 4, CPLANE * planes)?;
    let nodes = count_i32(s, p, 12)?;
    always_array(s, p.at(248), 2, 2 * nodes)?;
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(252), 4, 4 * cells * 0x100)?;

    if let Some(arr) = always_array(s, p.at(260), 4, GFX_CELL * cells)? {
        for i in 0..cells {
            load_cell(s, arr.at(i * GFX_CELL))?;
        }
    }

    let lightmaps = count_i32(s, p, 264)?;
    if let Some(arr) = always_array(s, p.at(268), 4, 8 * lightmaps)? {
        for i in 0..lightmaps {
            asset_ptr_at(s, links, AssetType::Image, arr.at(i * 8))?;
            asset_ptr_at(s, links, AssetType::Image, arr.at(i * 8 + 4))?;
        }
    }
    let grid = p.at(272);
    let row_axis = (s.u32_at(grid, 20)? as usize).min(2);
    let rows = (count_u16(s, grid, 14 + 2 * row_axis)?).saturating_sub(count_u16(
        s,
        grid,
        8 + 2 * row_axis,
    )?) + 1;
    always_array(s, grid.at(28), 2, 2 * rows)?;
    let n = s.u32_at(grid, 32)? as usize;
    always_array(s, grid.at(36), 1, n)?;
    let n = s.u32_at(grid, 40)? as usize;
    always_array(s, grid.at(44), 4, 4 * n)?;
    let n = s.u32_at(grid, 48)? as usize;
    always_array(s, grid.at(52), 4, GFX_LIGHT_GRID_COLORS * n)?;
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(328), 4, 4 * lightmaps)?;
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(332), 4, 4 * lightmaps)?;

    let n = count_i32(s, p, 336)?;
    always_array(s, p.at(340), 4, GFX_BRUSH_MODEL * n)?;
    let n = count_i32(s, p, 372)?;
    if let Some(arr) = always_array(s, p.at(376), 4, 8 * n)? {
        for i in 0..n {
            asset_ptr_at(s, links, AssetType::Material, arr.at(i * 8))?;
        }
    }
    let n = s.u32_at(p, 48)? as usize;
    always_array(s, p.at(52), 4, GFX_WORLD_VERTEX * n)?;
    let n = s.u32_at(p, 60)? as usize;
    always_array(s, p.at(64), 1, n)?;

    asset_ptr_at(s, links, AssetType::Material, p.at(384))?;
    asset_ptr_at(s, links, AssetType::Material, p.at(388))?;
    asset_ptr_at(s, links, AssetType::Image, p.at(540))?;

    always_array_in(
        s,
        XFILE_BLOCK_RUNTIME,
        p.at(544),
        4,
        4 * cells * cells.div_ceil(32),
    )?;
    let clients = [s.u32_at(p, 692)? as usize, s.u32_at(p, 696)? as usize];
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(548), 4, 6 * clients[0])?;
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(552), 4, 4 * clients[1])?;
    let lights = s.u32_at(p, 220)? as usize;
    let non_sun = lights.saturating_sub(s.u32_at(p, 216)? as usize + 1);
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(556), 4, 4 * non_sun * 0x1000)?;
    for (i, count) in clients.into_iter().enumerate() {
        always_array_in(
            s,
            XFILE_BLOCK_RUNTIME,
            p.at(560 + 4 * i),
            4,
            4 * count * non_sun,
        )?;
    }
    always_array_in(s, XFILE_BLOCK_RUNTIME, p.at(568), 1, clients[0])?;

    if let Some(arr) = always_array(s, p.at(572), 4, GFX_SHADOW_GEOMETRY * lights)? {
        for i in 0..lights {
            let geom = arr.at(i * GFX_SHADOW_GEOMETRY);
            let n = count_u16(s, geom, 0)?;
            always_array(s, geom.at(4), 2, 2 * n)?;
            let n = count_u16(s, geom, 2)?;
            always_array(s, geom.at(8), 2, 2 * n)?;
        }
    }
    if let Some(arr) = always_array(s, p.at(576), 4, GFX_LIGHT_REGION * lights)? {
        for i in 0..lights {
            let region = arr.at(i * GFX_LIGHT_REGION);
            let hulls = s.u32_at(region, 0)? as usize;
            if let Some(hull_arr) = always_array(s, region.at(4), 4, GFX_LIGHT_REGION_HULL * hulls)?
            {
                for j in 0..hulls {
                    let hull = hull_arr.at(j * GFX_LIGHT_REGION_HULL);
                    let axes = s.u32_at(hull, 72)? as usize;
                    always_array(s, hull.at(76), 4, GFX_LIGHT_REGION_AXIS * axes)?;
                }
            }
        }
    }

    load_dpvs_static(s, links, p)?;
    load_dpvs_dynamic(s, p, cells)?;
    links.capture_gfx_world(s, p)?;
    s.pop()
}

fn load_cell(s: &mut ZoneStream<'_>, cell: Ptr) -> Result<()> {
    let trees = count_i32(s, cell, 24)?;
    if let Some(arr) = always_array(s, cell.at(28), 4, GFX_AABB_TREE * trees)? {
        for i in 0..trees {
            let tree = arr.at(i * GFX_AABB_TREE);
            let n = count_u16(s, tree, 34)?;
            reusable(s, tree.at(36), 2, 2 * n)?;
        }
    }
    let portals = count_i32(s, cell, 32)?;
    if let Some(arr) = always_array(s, cell.at(36), 4, GFX_PORTAL * portals)? {
        for i in 0..portals {
            let portal = arr.at(i * GFX_PORTAL);
            if let Some((target, true)) = reusable(s, portal.at(32), 4, GFX_CELL)? {
                load_cell(s, target)?;
            }
            let verts = count_u8(s, portal, 40)?;
            always_array(s, portal.at(36), 4, 12 * verts)?;
        }
    }
    let n = count_i32(s, cell, 40)?;
    always_array(s, cell.at(44), 4, 4 * n)?;
    let n = count_u8(s, cell, 48)?;
    always_array(s, cell.at(52), 1, n)?;
    Ok(())
}

fn load_dpvs_static(s: &mut ZoneStream<'_>, links: &mut dyn AssetLinkSink, p: Ptr) -> Result<()> {
    let d = p.at(580);
    let smodels = s.u32_at(d, 0)? as usize;
    let static_surfs = s.u32_at(d, 4)? as usize;
    let static_no_decal = s.u32_at(d, 8)? as usize;
    let smodel_vis = s.u32_at(d, 36)? as usize;
    let surface_vis = s.u32_at(d, 40)? as usize;
    for i in 0..3 {
        always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(44 + 4 * i), 1, smodels)?;
    }
    for i in 0..3 {
        always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(56 + 4 * i), 1, static_surfs)?;
    }
    always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(68), 128, 4 * 2 * smodel_vis)?;
    always_array(s, d.at(72), 2, 2 * (static_surfs + static_no_decal))?;
    always_array(s, d.at(76), 4, GFX_STATIC_MODEL_INST * smodels)?;
    let surfaces = count_i32(s, p, 24)?;
    if let Some(arr) = always_array(s, d.at(80), 4, GFX_SURFACE * surfaces)? {
        for i in 0..surfaces {
            asset_ptr_at(s, links, AssetType::Material, arr.at(i * GFX_SURFACE + 16))?;
        }
    }
    let groups = count_i32(s, p, 224)?;
    always_array(s, d.at(84), 4, GFX_CULL_GROUP * groups)?;
    if let Some(arr) = always_array(s, d.at(88), 4, GFX_STATIC_MODEL_DRAW_INST * smodels)? {
        for i in 0..smodels {
            asset_ptr_at(
                s,
                links,
                AssetType::XModel,
                arr.at(i * GFX_STATIC_MODEL_DRAW_INST + 56),
            )?;
        }
    }
    always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(92), 4, 8 * static_surfs)?;
    always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(96), 128, 4 * surface_vis)?;
    Ok(())
}

fn load_dpvs_dynamic(s: &mut ZoneStream<'_>, p: Ptr, cells: usize) -> Result<()> {
    let d = p.at(684);
    let words = [s.u32_at(d, 0)? as usize, s.u32_at(d, 4)? as usize];
    for (i, w) in words.into_iter().enumerate() {
        always_array_in(s, XFILE_BLOCK_RUNTIME, d.at(16 + 4 * i), 4, 4 * w * cells)?;
    }
    for (i, w) in words.into_iter().enumerate() {
        for j in 0..3 {
            always_array_in(
                s,
                XFILE_BLOCK_RUNTIME,
                d.at(24 + 12 * i + 4 * j),
                16,
                32 * w,
            )?;
        }
    }
    Ok(())
}

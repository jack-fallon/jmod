use alloc::vec;
use alloc::vec::Vec;

use crate::chop::chop_portal;
use crate::convex_hull::PortalHullPoints;
use crate::portal::{portal_behind_any_plane, portal_behind_plane, portal_eye_dist};
use crate::portal_heap::heap_pop;
use crate::stats::WalkStats;
use crate::vis::{msb_get, msb_set, words_for_bits};
use crate::walk::{
    CellPortalGraph, Queued, WalkScratch, add_winding_to_hull, cell_is_ancestor,
    finalize_queued_hull_no_frustum, find_queued_portal, free_hull_slot, reset_hull_pool,
    try_enqueue,
};

/// Most ways into cells followed from one cell before the walk settles for
/// every cell that could be reached. A cell too many only draws casters whose
/// shadow falls out of sight; one too few would lose a shadow.
const MAX_WALK_STEPS: u32 = 20_000;

#[inline]
pub fn cell_caster_row_words(cell_count: usize) -> usize {
    words_for_bits(cell_count.max(1))
}

#[inline]
pub fn cell_caster_matrix_words(cell_count: usize) -> usize {
    cell_count.saturating_mul(cell_caster_row_words(cell_count))
}

#[inline]
fn portal_dir_faces_away(plane: [f32; 4], view_dir: [f32; 3]) -> bool {
    portal_eye_dist([plane[0], plane[1], plane[2], 0.0], view_dir) > 0.0
}

/// The cells each cell could at most lead to (itself included) through portals
/// that do not face away from `view_dir`, one [`cell_caster_row_words`] row a
/// cell, whatever a portal's opening lets through.
#[must_use]
pub fn cell_caster_reach(graph: &CellPortalGraph<'_>, view_dir: [f32; 3]) -> Vec<u32> {
    let cell_count = graph.portals.len();
    let row = cell_caster_row_words(cell_count);
    let mut reach = vec![0u32; cell_caster_matrix_words(cell_count)];
    let mut stack = Vec::new();
    for (seed, bits) in reach.chunks_exact_mut(row).enumerate() {
        msb_set(bits, seed);
        stack.push(seed);
        while let Some(cell) = stack.pop() {
            for edge in graph.portals[cell] {
                let neighbor = usize::from(edge.neighbor);
                if neighbor < cell_count
                    && !msb_get(bits, neighbor)
                    && !portal_dir_faces_away(edge.plane, view_dir)
                {
                    msb_set(bits, neighbor);
                    stack.push(neighbor);
                }
            }
        }
    }
    reach
}

/// Whether every cell `cell` could lead to is marked already.
fn adds_nothing(reach: &[u32], cell: usize, out_msb: &[u32]) -> bool {
    let start = cell * out_msb.len();
    reach
        .get(start..start + out_msb.len())
        .is_some_and(|row| row.iter().zip(out_msb).all(|(could, is)| could & !is == 0))
}

/// Marks in `out_msb` the cells seen from `seed` along `view_dir`. `reach` is
/// [`cell_caster_reach`] for the same graph and direction: a way into a cell
/// that can only lead to cells already marked is not followed. Without that
/// the walk takes every path there is through the portals, and their number
/// explodes on open maps with many cells.
pub fn visit_portals_no_frustum(
    graph: &CellPortalGraph<'_>,
    reach: &[u32],
    seed: usize,
    view_dir: [f32; 3],
    out_msb: &mut [u32],
    scratch: &mut WalkScratch,
) -> WalkStats {
    let mut stats = WalkStats::default();
    for w in out_msb.iter_mut() {
        *w = 0;
    }
    for p in scratch.path.iter_mut() {
        *p = false;
    }
    if graph.portals.is_empty() || seed >= graph.portals.len() {
        return stats;
    }
    if seed >= scratch.path.len() {
        return stats;
    }

    scratch.path[seed] = true;
    msb_set(out_msb, seed);
    stats.cells_visited = 1;
    reset_hull_pool(scratch);
    let mut seed_q = Queued {
        cell: seed as u16,
        parent_plane: [0.0; 4],
        has_parent: false,
        clip_n: 0,
        clip: [[0.0; 4]; crate::aabb::MAX_CLIP_PLANES],
        ..Queued::EMPTY
    };
    crate::walk::mark_seed_ancestor(&mut seed_q, seed);
    let view_plane = [view_dir[0], view_dir[1], view_dir[2], 0.0];
    let mut first = true;
    let mut steps = 0u32;

    loop {
        let (mut item, recycle) = if first {
            first = false;
            (seed_q, None)
        } else {
            let Some(node) = heap_pop(&mut scratch.heap, &mut scratch.heap_n) else {
                break;
            };
            steps += 1;
            if steps > MAX_WALK_STEPS {
                stats.walk_limit_hits += 1;
                let start = seed * out_msb.len();
                if let Some(row) = reach.get(start..start + out_msb.len()) {
                    for (is, could) in out_msb.iter_mut().zip(row) {
                        *is |= could;
                    }
                }
                break;
            }
            let slot = usize::from(node.slot);
            (scratch.queue[slot], Some(slot))
        };
        if recycle.is_some() {
            if item.hull_axis.is_some() && !finalize_queued_hull_no_frustum(&mut item, view_dir) {
                stats.hull_fail += 1;
                if let Some(slot) = recycle {
                    free_hull_slot(scratch, slot);
                }
                continue;
            }
            if !msb_get(out_msb, usize::from(item.cell)) {
                msb_set(out_msb, usize::from(item.cell));
                stats.cells_visited = stats.cells_visited.saturating_add(1);
            }
        }
        let cell = usize::from(item.cell);
        if recycle.is_some() && adds_nothing(reach, cell, out_msb) {
            if let Some(slot) = recycle {
                free_hull_slot(scratch, slot);
            }
            continue;
        }
        let Some(edges) = graph.portals.get(cell).copied() else {
            if let Some(slot) = recycle {
                free_hull_slot(scratch, slot);
            }
            continue;
        };
        for (edge_i, edge) in edges.iter().enumerate() {
            stats.portals_seen += 1;
            let neighbor = usize::from(edge.neighbor);
            if neighbor >= graph.portals.len() || neighbor >= scratch.path.len() {
                continue;
            }
            if cell_is_ancestor(&item, neighbor) {
                stats.skip_ancestor += 1;
                continue;
            }
            if portal_dir_faces_away(edge.plane, view_dir) {
                stats.skip_facing += 1;
                continue;
            }
            if adds_nothing(reach, neighbor, out_msb) {
                continue;
            }
            let parent_clip: &[[f32; 4]] = if item.clip_n > 0 {
                &item.clip[..usize::from(item.clip_n).min(item.clip.len())]
            } else {
                &[]
            };
            if !parent_clip.is_empty() && portal_behind_any_plane(edge.vertices, parent_clip) {
                stats.chop_empty += 1;
                continue;
            }
            let mut wind = [[0.0f32; 3]; crate::COM_CONVEX_HULL_MAX];
            let wn = if item.has_parent || !parent_clip.is_empty() {
                if item.has_parent && portal_behind_plane(item.parent_plane, edge.vertices) {
                    stats.chop_empty += 1;
                    continue;
                }
                let chopped = chop_portal(
                    edge.vertices,
                    if item.has_parent {
                        Some(item.parent_plane)
                    } else {
                        None
                    },
                    parent_clip,
                    &mut scratch.buf_a,
                    &mut scratch.buf_b,
                );
                if chopped < 3 {
                    stats.chop_empty += 1;
                    continue;
                }
                let n = chopped.min(crate::COM_CONVEX_HULL_MAX);
                wind[..n].copy_from_slice(&scratch.buf_a[..n]);
                n
            } else {
                let n = edge.vertices.len().min(crate::COM_CONVEX_HULL_MAX);
                wind[..n].copy_from_slice(&edge.vertices[..n]);
                n
            };
            if let Some(axis) = edge.hull_axis {
                let from = cell as u16;
                let eidx = edge_i as u16;
                if let Some(qi) = find_queued_portal(scratch, from, eidx) {
                    stats.hull_union += 1;
                    if !add_winding_to_hull(&mut scratch.queue[qi], &wind[..wn]) {
                        stats.hull_overflow += 1;
                    }
                    continue;
                }
                let mut q = Queued {
                    cell: edge.neighbor,
                    parent_plane: edge.plane,
                    has_parent: true,
                    clip_n: 0,
                    clip: [[0.0; 4]; crate::aabb::MAX_CLIP_PLANES],
                    hull: PortalHullPoints::EMPTY,
                    hull_axis: Some(axis),
                    from_cell: from,
                    edge: eidx,
                    parent_idx: u16::MAX,
                    ancestor_bits: crate::walk::child_ancestor_bits(&item, edge.neighbor),
                };
                if !add_winding_to_hull(&mut q, &wind[..wn]) {
                    stats.hull_overflow += 1;
                    continue;
                }
                try_enqueue(scratch, q, edge.vertices, view_plane, &mut stats);
                continue;
            }
            stats.child_planes_unported += 1;
            try_enqueue(
                scratch,
                Queued {
                    cell: edge.neighbor,
                    parent_plane: edge.plane,
                    has_parent: true,
                    clip_n: 0,
                    clip: [[0.0; 4]; crate::aabb::MAX_CLIP_PLANES],
                    parent_idx: u16::MAX,
                    ancestor_bits: crate::walk::child_ancestor_bits(&item, edge.neighbor),
                    ..Queued::EMPTY
                },
                edge.vertices,
                view_plane,
                &mut stats,
            );
        }
        if let Some(slot) = recycle {
            free_hull_slot(scratch, slot);
        }
    }
    for p in scratch.path.iter_mut() {
        *p = false;
    }
    stats
}

pub fn generate_shadow_map_caster_cells(
    graph: &CellPortalGraph<'_>,
    view_dir: [f32; 3],
    out: &mut [u32],
) {
    let cell_count = graph.portals.len();
    let row = cell_caster_row_words(cell_count);
    let need = cell_caster_matrix_words(cell_count);
    for w in out.iter_mut() {
        *w = 0;
    }
    if need == 0 || out.len() < need {
        return;
    }
    let reach = cell_caster_reach(graph, view_dir);
    let mut scratch = WalkScratch::new();
    for seed in 0..cell_count {
        let start = seed * row;
        visit_portals_no_frustum(
            graph,
            &reach,
            seed,
            view_dir,
            &mut out[start..start + row],
            &mut scratch,
        );
    }
}

pub fn or_caster_rows_for_visible(
    matrix: &[u32],
    cell_count: usize,
    visible_lsb: &[u32],
    vis_all: bool,
    out_msb: &mut [u32],
) -> u32 {
    let row = cell_caster_row_words(cell_count);
    for w in out_msb.iter_mut() {
        *w = 0;
    }
    if row == 0 || matrix.len() < cell_count * row || out_msb.len() < row {
        return 0;
    }
    for seed in 0..cell_count {
        let visible = vis_all
            || visible_lsb
                .get(seed / 32)
                .is_some_and(|w| (*w & (1u32 << (seed % 32))) != 0);
        if !visible {
            continue;
        }
        let start = seed * row;
        for (dst, src) in out_msb.iter_mut().zip(matrix[start..start + row].iter()) {
            *dst |= *src;
        }
    }
    let mut n = 0u32;
    for cell in 0..cell_count {
        if msb_get(out_msb, cell) {
            n = n.saturating_add(1);
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walk::PortalView;

    const TOWARD: [f32; 3] = [-1.0, 0.0, 0.0];

    fn square(x: f32) -> [[f32; 3]; 4] {
        [[x, 0.0, 0.0], [x, 64.0, 0.0], [x, 64.0, 64.0], [x, 0.0, 64.0]]
    }

    fn portal(neighbor: usize, x: f32, vertices: &[[f32; 3]]) -> PortalView<'_> {
        PortalView {
            plane: [1.0, 0.0, 0.0, -x],
            neighbor: neighbor as u16,
            vertices,
            hull_axis: None,
        }
    }

    /// Layers of four cells, every cell open to all four of the next layer:
    /// 4^12 ways through.
    #[test]
    fn walk_does_not_take_every_path() {
        const LAYERS: usize = 12;
        let squares: Vec<_> = (0..LAYERS).map(|l| square(l as f32 * 64.0)).collect();
        let mut cells: Vec<Vec<PortalView<'_>>> = vec![Vec::new(); 4 * (LAYERS + 1)];
        for (layer, verts) in squares.iter().enumerate() {
            for from in 0..4 {
                for to in 0..4 {
                    let x = layer as f32 * 64.0;
                    cells[layer * 4 + from].push(portal(layer * 4 + 4 + to, x, verts));
                }
            }
        }
        let slices: Vec<&[PortalView<'_>]> = cells.iter().map(Vec::as_slice).collect();
        let graph = CellPortalGraph { portals: &slices };
        let reach = cell_caster_reach(&graph, TOWARD);
        let mut out = vec![0u32; cell_caster_row_words(cells.len())];
        let mut scratch = WalkScratch::new();
        let stats =
            visit_portals_no_frustum(&graph, &reach, 0, TOWARD, &mut out, &mut scratch);
        for cell in 0..cells.len() {
            assert_eq!(msb_get(&out, cell), cell == 0 || cell >= 4, "cell {cell}");
        }
        assert!(stats.enqueued <= MAX_WALK_STEPS + 256, "{}", stats.enqueued);
    }

    /// A portal behind the one before it lets nothing through, though the
    /// cells are joined.
    #[test]
    fn cell_joined_but_out_of_sight_is_not_marked() {
        let (near, far) = (square(0.0), square(64.0));
        let cells = [
            vec![portal(1, 64.0, &far)],
            vec![portal(2, 0.0, &near)],
            vec![],
        ];
        let slices: Vec<&[PortalView<'_>]> = cells.iter().map(Vec::as_slice).collect();
        let graph = CellPortalGraph { portals: &slices };
        assert!(msb_get(&cell_caster_reach(&graph, TOWARD), 2));
        let mut out = vec![0u32; cell_caster_matrix_words(cells.len())];
        generate_shadow_map_caster_cells(&graph, TOWARD, &mut out);
        assert!(msb_get(&out, 1));
        assert!(!msb_get(&out, 2));
    }
}

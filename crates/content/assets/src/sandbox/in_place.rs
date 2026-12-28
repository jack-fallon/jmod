//! Edits to a retail map itself, for every mode: the file `edits_<zone>`
//! (a map file with only `host_edits`) changes the map's own models and
//! world geometry where they stand, keeping everything else about the map
//! (its spawns, objectives, triggers, doors, visibility and lighting).
//!
//! Drawn faces are hidden by collapsing their triangles, and moved by new
//! vertices; brushes are hidden by emptying their contents, and moved by a
//! moved copy put into the collision tree's leaves where it now stands
//! (the same for a moved model's brushes); collision mesh triangles are
//! emptied, and a moved one comes back as a thin brush.

use std::sync::Arc;

use asset_world::{ClipBrush, ClipCollision, RetailWorldVertexPayload, WorldDraw};

use super::host_models::{self, HostModel};
use super::layout::{self, Piece, SandboxMap};
use super::piece::{brush_bounds, drawn_surfaces, triangle_brush};
use super::world_objects::{self, Edits, WorldGeometry};
use super::{MaterialNames, SandboxSource};
use crate::session_load::PreparedMatch;

const CONTENTS_SOLID: u32 = 0x1;

/// The map file holding a retail map's edits.
pub fn edits_name(zone: &str) -> String {
    // An NX1 map by either spelling (`nx1:mp_nx_x` or `nx_x`) is `nx_x`.
    let zone = zone.trim().to_ascii_lowercase();
    // An NX1 campaign map (`nx1:nx_x`) is `nx1sp_x`: a file name has no
    // `:`, and `nx_x` is the multiplayer map of that name.
    let zone = match (zone.strip_prefix("nx1:mp_nx_"), zone.strip_prefix("nx1:nx_")) {
        (Some(stem), _) => format!("nx_{stem}"),
        (_, Some(stem)) => format!("nx1sp_{stem}"),
        // MW2's own maps go by their bare name; another game's map is
        // `<game>_<map>` (`t5:mp_cracked` → `t5_mp_cracked`).
        _ => match zone.split_once(':') {
            Some(("iw4", map)) => map.to_owned(),
            Some((game, map)) if OTHER_GAMES.contains(&game) => format!("{game}_{map}"),
            _ => zone.clone(),
        },
    };
    format!("edits_{zone}")
}

/// The other games whose maps can be edited in place, by their zone prefix.
pub const OTHER_GAMES: [&str; 5] = ["iw3", "t4", "t5", "iw5", "t6"];

/// The retail map an edits file is for (as a map key).
pub fn zone_of(name: &str) -> Option<String> {
    let zone = name.strip_prefix("edits_").filter(|z| !z.is_empty())?;
    if let Some(stem) = zone.strip_prefix("nx1sp_") {
        return Some(format!("nx1:nx_{stem}"));
    }
    for game in OTHER_GAMES {
        if let Some(map) = zone.strip_prefix(game).and_then(|rest| rest.strip_prefix('_')).filter(|m| m.starts_with("mp_")) {
            return Some(format!("{game}:{map}"));
        }
    }
    Some(zone.to_owned())
}

/// A fresh edits file for a map.
pub fn new_map(zone: &str) -> SandboxMap {
    SandboxMap { title: format!("Edits to {zone}"), host: zone.to_owned(), host_models: true, ..Default::default() }
}

/// The edits a retail map loads with: its edits file, or, when the editor
/// was started on it, none yet (so it can be edited).
pub fn wanted(zone: &str) -> Option<SandboxMap> {
    if super::is_sandbox_zone(zone) {
        return None;
    }
    let name = edits_name(zone);
    if std::env::var_os("JMOD_ORIGINAL_MAP").is_some() {
        return None;
    }
    if asset_transport::discover::sandbox_draft_path(&name).is_some() || layout::sandbox_map_path(&name).exists() {
        return match layout::load(&name) {
            Ok(map) => Some(map),
            Err(error) => {
                diag::warn!(World, "map edits: `{name}` unreadable ({error}); the map loads as it is");
                None
            }
        };
    }
    let editing = std::env::var("JMOD_EDITOR_ZONE").is_ok_and(|z| edits_name(&z) == edits_name(zone));
    editing.then(|| new_map(zone))
}

/// Applies a map's edits where it stands, and keeps what the editor needs.
pub fn apply(prepared: PreparedMatch, zone: &str, map: SandboxMap) -> PreparedMatch {
    let mut prepared = apply_in_place(prepared, zone, map.clone());
    if !map.blocks.is_empty() {
        let brushes = super::block_models::add(&mut prepared, &map.blocks);
        if let Some(clip) = prepared.clip.as_mut()
            && !brushes.is_empty()
        {
            apply_changes(Arc::make_mut(clip), Changes { add: brushes, ..Default::default() });
        }
    }
    add_gameplay(&mut prepared, &map);
    prepared
}

/// The edits' own spawns and objectives on top of the map's.
fn add_gameplay(prepared: &mut PreparedMatch, map: &SandboxMap) {
    super::gameplay::drop_replaced(prepared, map);
    super::gameplay::install(prepared, map);
    if !map.spawns.is_empty() {
        prepared.prepared_map.spawns.extend(super::gameplay::spawn_points(&map.spawns));
        diag::info!(World, "map edits: {} spawns added", map.spawns.len());
    }
}

fn apply_in_place(mut prepared: PreparedMatch, zone: &str, map: SandboxMap) -> PreparedMatch {
    let name = edits_name(zone);
    let whole = SandboxMap {
        pieces: vec![Piece { from: [-1.0e6; 3], to: [1.0e6; 3], offset: [0.0; 3] }],
        host_models: true,
        ..map.clone()
    };
    let Some(set) = host_models::take(&mut prepared, &whole) else {
        return prepared;
    };
    let names = MaterialNames::new(&prepared);
    let boxes = host_models::collision_boxes(&set);
    let Some(draw) = prepared.world.draw.as_mut() else {
        diag::warn!(World, "map edits: `{zone}` has no world to edit");
        prepared.world.sandbox_source =
            Some(SandboxSource { name, map, host_models: host_models::restore_in_place(&mut prepared, set, &whole), world: None });
        return prepared;
    };
    let mut geometry = WorldGeometry::build(draw, prepared.clip.as_deref(), &boxes);
    geometry.material_names = (0..names.names.len()).map(|i| names.name(i)).collect();

    let edits = Edits::new(&geometry, &map.host_edits);
    if let Some(edits) = &edits {
        edit_draw(draw, edits);
    }
    if let Some(clip) = prepared.clip.as_mut() {
        let clip = Arc::make_mut(clip);
        let mut changes = Changes::default();
        if let Some(edits) = &edits {
            world_changes(clip, edits, &mut changes);
        }
        host_models::in_place_collision(&set, &map.host_edits, clip, &mut changes.hide, &mut changes.add);
        apply_changes(clip, changes);
    }
    let list: Vec<HostModel> = host_models::restore_in_place(&mut prepared, set, &whole);
    if let Some(path) = std::env::var_os("JMOD_DUMP_MAP_LAYOUT") {
        dump_layout(std::path::Path::new(&path), &geometry, &list);
    }
    diag::info!(World, "map edits: `{name}` applied to `{zone}` ({} edits)", map.host_edits.len());
    prepared.world.sandbox_source = Some(SandboxSource {
        name,
        map,
        host_models: list,
        world: Some(world_objects::WorldRef(Arc::new(geometry))),
    });
    prepared
}

/// Drawn faces: hidden ones collapse to a point, moved ones get moved
/// copies of their corners.
fn edit_draw(draw: &mut WorldDraw, edits: &Edits<'_>) {
    let (mut hidden, mut moved) = (0usize, 0usize);
    for d in drawn_surfaces(draw) {
        let tris = (d.indices.end - d.indices.start) / 3;
        let mut grown: Option<([f32; 3], [f32; 3])> = None;
        for k in 0..tris {
            let Some(motion) = edits.face(d.first_tri + k as u32) else { continue };
            let at = d.indices.start + k * 3;
            if motion.hidden {
                let first = draw.packed_indices[at];
                draw.packed_indices[at + 1] = first;
                draw.packed_indices[at + 2] = first;
                hidden += 1;
                continue;
            }
            for c in 0..3 {
                let old = draw.packed_indices[at + c] as usize;
                let new = copy_vertex(draw, old);
                let p = motion.point(draw.positions[new]);
                set_position(draw, new, p);
                if motion.turns() {
                    turn_vertex(draw, new, |v| motion.direction(v));
                }
                draw.packed_indices[at + c] = new as u32;
                let g = grown.get_or_insert((p, p));
                for a in 0..3 {
                    g.0[a] = g.0[a].min(p[a]);
                    g.1[a] = g.1[a].max(p[a]);
                }
            }
            moved += 1;
        }
        // The surface's culling box takes in where its faces went.
        if let Some((lo, hi)) = grown
            && let Some(bounds) = draw.dpvs.surface_bounds.get_mut(d.surface)
        {
            let (mut blo, mut bhi) = (bounds.mins(), bounds.maxs());
            for a in 0..3 {
                blo[a] = blo[a].min(lo[a]);
                bhi[a] = bhi[a].max(hi[a]);
            }
            *bounds = dpvs_iw4::Bounds::from_mins_maxs(blo, bhi);
        }
    }
    diag::info!(World, "map edits: {hidden} faces hidden, {moved} moved");
}

/// Sets a brush model's own vertices down where it stands, so its surfaces
/// draw as the walls do. `ordinal` is its place in the map's entity list.
pub fn stand_brush(draw: &mut WorldDraw, model: usize, ordinal: u32, origin: [f32; 3]) -> Option<crate::MovingBrush> {
    let surfs = draw.brush_models.get(model).copied()?;
    let first = usize::from(surfs.start_surf);
    let mut vertices = std::collections::BTreeSet::new();
    for surf in first..first + usize::from(surfs.surface_count) {
        if let Some(&(start, count)) = draw.surface_index_ranges.get(surf) {
            let at = start as usize..start as usize + count as usize;
            vertices.extend(draw.packed_indices.get(at).unwrap_or_default().iter().map(|&i| i as usize));
        }
    }
    let mut rows = Vec::new();
    for i in vertices {
        if let Some(p) = draw.positions.get(i).copied() {
            set_position(draw, i, std::array::from_fn(|a| p[a] + origin[a]));
            if let RetailWorldVertexPayload::Iw4(retail)
            | RetailWorldVertexPayload::Iw5(retail)
            | RetailWorldVertexPayload::T5(retail)
            | RetailWorldVertexPayload::T6(retail) = &draw.retail_vertices
                && let Some(bytes) = retail.get(i)
            {
                rows.push((i as u32, *bytes, p));
            }
        }
    }
    Some(crate::MovingBrush { model: u16::try_from(model).ok()?, ordinal, vertices: rows })
}

/// A copy of a vertex at the end of every vertex list: its index.
fn copy_vertex(draw: &mut WorldDraw, i: usize) -> usize {
    fn dup<T: Copy + Default>(v: &mut Vec<T>, i: usize, n: usize) {
        if v.len() == n {
            let x = v.get(i).copied().unwrap_or_else(T::default);
            v.push(x);
        }
    }
    let n = draw.positions.len();
    dup(&mut draw.normals, i, n);
    dup(&mut draw.tangents, i, n);
    dup(&mut draw.colors, i, n);
    dup(&mut draw.texture_uvs, i, n);
    dup(&mut draw.lightmap_uvs, i, n);
    if let RetailWorldVertexPayload::Iw4(retail)
        | RetailWorldVertexPayload::Iw5(retail)
        | RetailWorldVertexPayload::T5(retail)
        | RetailWorldVertexPayload::T6(retail) = &mut draw.retail_vertices
        && retail.len() == n
    {
        let x = retail.get(i).copied().unwrap_or([0; asset_iw4::size::GFX_WORLD_VERTEX]);
        retail.push(x);
    }
    if !draw.vertex_layer.is_empty() && draw.vertex_layer.len().is_multiple_of(n) {
        let stride = draw.vertex_layer.len() / n;
        draw.vertex_layer.extend_from_within(i * stride..(i + 1) * stride);
    }
    let p = draw.positions.get(i).copied().unwrap_or([0.0; 3]);
    draw.positions.push(p);
    n
}

fn set_position(draw: &mut WorldDraw, i: usize, p: [f32; 3]) {
    draw.positions[i] = p;
    if let RetailWorldVertexPayload::Iw4(retail)
        | RetailWorldVertexPayload::Iw5(retail)
        | RetailWorldVertexPayload::T5(retail)
        | RetailWorldVertexPayload::T6(retail) = &mut draw.retail_vertices
        && let Some(bytes) = retail.get_mut(i)
    {
        for (a, value) in p.iter().enumerate() {
            bytes[a * 4..a * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
}

fn turn_vertex(draw: &mut WorldDraw, i: usize, turn: impl Fn([f32; 3]) -> [f32; 3]) {
    let normal = draw.normals.get(i).map(|n| turn(*n));
    let tangent = draw.tangents.get(i).map(|t| {
        let v = turn([t[0], t[1], t[2]]);
        [v[0], v[1], v[2], t[3]]
    });
    if let Some(n) = normal {
        draw.normals[i] = n;
    }
    if let Some(t) = tangent {
        draw.tangents[i] = t;
    }
    if let RetailWorldVertexPayload::Iw4(retail)
        | RetailWorldVertexPayload::Iw5(retail)
        | RetailWorldVertexPayload::T5(retail)
        | RetailWorldVertexPayload::T6(retail) = &mut draw.retail_vertices
        && let Some(bytes) = retail.get_mut(i)
    {
        if let Some(n) = normal {
            bytes[36..40].copy_from_slice(&super::world::pack_unit_vec(n).to_le_bytes());
        }
        if let Some(t) = tangent {
            bytes[40..44].copy_from_slice(&super::world::pack_unit_vec([t[0], t[1], t[2]]).to_le_bytes());
        }
    }
}

/// Collision changes: brushes made empty, mesh triangles made empty, and
/// brushes added (moved copies).
#[derive(Default)]
struct Changes {
    hide: Vec<usize>,
    hide_tris: Vec<usize>,
    add: Vec<ClipBrush>,
}

fn world_changes(clip: &ClipCollision, edits: &Edits<'_>, changes: &mut Changes) {
    for (i, brush) in clip.brushes.iter().enumerate() {
        let Some(motion) = edits.brush(i) else { continue };
        changes.hide.push(i);
        if !motion.hidden {
            let mut moved = brush.clone();
            for plane in &mut moved.planes {
                *plane = motion.plane(*plane);
            }
            changes.add.push(moved);
        }
    }
    let mesh = &clip.mesh;
    for part in &mesh.partitions {
        let vert_base = part.first_vert_segment as usize * clipmap_iw4::VERTS_PER_SEGMENT;
        let first = part.first_tri.max(0) as usize;
        for ti in first..first + part.tri_count as usize {
            let corner = |k: usize| {
                mesh.tri_indices
                    .get(ti * 3 + k)
                    .and_then(|&i| mesh.verts.get(vert_base + usize::from(i)))
                    .copied()
            };
            let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else { continue };
            let Some(motion) = edits.mesh(&[a, b, c]) else { continue };
            changes.hide_tris.push(ti);
            if !motion.hidden {
                let contents = mesh.tri_content_flags.get(ti).copied().unwrap_or(CONTENTS_SOLID);
                let flags = mesh.tri_surface_flags.get(ti).copied().unwrap_or(0);
                changes.add.extend(triangle_brush([a, b, c].map(|p| motion.point(p)), contents, flags));
            }
        }
    }
}

fn apply_changes(clip: &mut ClipCollision, changes: Changes) {
    let Changes { hide, hide_tris, add } = changes;
    for &i in &hide {
        if let Some(brush) = clip.brushes.get_mut(i) {
            brush.contents = 0;
        }
    }
    if !hide_tris.is_empty() {
        let mesh = Arc::make_mut(&mut clip.mesh);
        for &ti in &hide_tris {
            if let Some(flags) = mesh.tri_content_flags.get_mut(ti) {
                *flags = 0;
            }
        }
    }
    let added = add.len();
    let skipped = add_brushes(clip, add);
    diag::info!(
        World,
        "map edits: collision: {} brushes and {} mesh triangles emptied, {} brushes added{}",
        hide.len(),
        hide_tris.len(),
        added - skipped,
        if skipped > 0 { format!(" ({skipped} skipped)") } else { String::new() }
    );
}

/// Appends `add` to the clip and links each into the leaves its box reaches.
/// Returns how many did not fit (no bounds, or past the 16-bit brush index).
pub(crate) fn add_brushes(clip: &mut ClipCollision, add: Vec<ClipBrush>) -> usize {
    if add.is_empty() {
        return 0;
    }
    // The added brushes each leaf gets. A leaf that gets any has its list
    // copied to the end with them; the old entries stay where they are, as
    // cmodels (props, doors, submodels) point into the same table.
    let mut extra: std::collections::HashMap<usize, Vec<u16>> = std::collections::HashMap::new();
    let mut skipped = 0usize;
    for brush in add {
        let Some((lo, hi)) = brush_bounds(&brush).or_else(|| plane_bounds(&brush)) else {
            skipped += 1;
            continue;
        };
        let Ok(index) = u16::try_from(clip.brushes.len()) else {
            skipped += 1;
            continue;
        };
        clip.brushes.push(brush);
        for leaf in leaves_touching(clip, lo, hi) {
            extra.entry(leaf).or_default().push(index);
        }
    }
    let mut leaves: Vec<usize> = extra.keys().copied().collect();
    leaves.sort_unstable();
    for leaf_index in leaves {
        let Some(leaf) = clip.leaves.get_mut(leaf_index) else { continue };
        let start = leaf.first_brush as usize;
        let mut list = clip
            .leafbrushes
            .get(start..start + usize::from(leaf.num_brushes))
            .map_or_else(Vec::new, <[u16]>::to_vec);
        list.extend(&extra[&leaf_index]);
        list.truncate(usize::from(u16::MAX));
        let Ok(first) = u32::try_from(clip.leafbrushes.len()) else { break };
        leaf.first_brush = first;
        leaf.num_brushes = list.len() as u16;
        clip.leafbrushes.extend(list);
    }
    skipped
}

/// A brush with no axial planes: a box round the corners its planes make
/// (good enough to find its leaves).
fn plane_bounds(brush: &ClipBrush) -> Option<([f32; 3], [f32; 3])> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let planes = &brush.planes;
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            for k in j + 1..planes.len() {
                let Some(p) = intersect(planes[i], planes[j], planes[k]) else { continue };
                if planes.iter().all(|q| q[0] * p[0] + q[1] * p[1] + q[2] * p[2] - q[3] <= 0.1) {
                    for a in 0..3 {
                        lo[a] = lo[a].min(p[a]);
                        hi[a] = hi[a].max(p[a]);
                    }
                }
            }
        }
    }
    lo[0].is_finite().then_some((lo, hi))
}

fn intersect(a: [f32; 4], b: [f32; 4], c: [f32; 4]) -> Option<[f32; 3]> {
    use bevy::math::Vec3;
    let (na, nb, nc) = (Vec3::new(a[0], a[1], a[2]), Vec3::new(b[0], b[1], b[2]), Vec3::new(c[0], c[1], c[2]));
    let det = na.dot(nb.cross(nc));
    if det.abs() < 1e-6 {
        return None;
    }
    Some(((nb.cross(nc) * a[3] + nc.cross(na) * b[3] + na.cross(nb) * c[3]) / det).to_array())
}

/// The collision tree's leaves a box reaches.
pub(super) fn leaves_touching(clip: &ClipCollision, lo: [f32; 3], hi: [f32; 3]) -> Vec<usize> {
    let mut out = Vec::new();
    if clip.nodes.is_empty() {
        out.extend(0..clip.leaves.len());
        return out;
    }
    let mut stack = vec![0i32];
    while let Some(num) = stack.pop() {
        if num < 0 {
            out.push((!num) as usize);
            continue;
        }
        let Some(node) = clip.nodes.get(num as usize) else { continue };
        let p = node.plane;
        // The box's nearest and farthest distance from the plane.
        let (mut near, mut far) = (-p[3], -p[3]);
        for a in 0..3 {
            let (x, y) = (p[a] * lo[a], p[a] * hi[a]);
            near += x.min(y);
            far += x.max(y);
        }
        if far >= 0.0 {
            stack.push(node.children[0]);
        }
        if near < 0.0 {
            stack.push(node.children[1]);
        }
    }
    out
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn edits_names_are_file_names_and_lead_back_to_their_map() {
        assert_eq!(edits_name("mp_rust"), "edits_mp_rust");
        assert_eq!(edits_name("nx1:mp_nx_pitstop"), "edits_nx_pitstop");
        assert_eq!(edits_name("nx_pitstop"), "edits_nx_pitstop");
        assert_eq!(edits_name("nx1:nx_border"), "edits_nx1sp_border");
        assert_ne!(edits_name("nx1:nx_border"), edits_name("nx_border"));
        for zone in ["mp_rust", "nx_pitstop", "nx1:nx_border"] {
            let name = edits_name(zone);
            assert!(!name.contains(':'));
            assert_eq!(edits_name(&zone_of(&name).expect("an edits file")), name);
        }
        assert_eq!(zone_of("edits_nx1sp_hithard_b").as_deref(), Some("nx1:nx_hithard_b"));
        assert_eq!(edits_name("t5:mp_cracked"), "edits_t5_mp_cracked");
        assert_eq!(edits_name("iw4:mp_rust"), "edits_mp_rust");
        for zone in ["t5:mp_cracked", "iw3:mp_crash", "t4:mp_airfield", "iw5:mp_seatown", "t6:mp_raid"] {
            assert_eq!(zone_of(&edits_name(zone)).as_deref(), Some(zone));
        }
    }
}

/// Layout aid (`JMOD_DUMP_MAP_LAYOUT=<file>`): the world's faces and the
/// placed models as JSON, to plan a map's dressing outside the game.
fn dump_layout(path: &std::path::Path, geometry: &WorldGeometry, models: &[HostModel]) {
    let faces: Vec<_> = geometry
        .faces
        .iter()
        .zip(&geometry.material)
        .map(|(tri, material)| {
            let name = geometry.material_names.get(*material as usize).cloned().unwrap_or_default();
            serde_json::json!({ "v": tri, "m": name })
        })
        .collect();
    let models: Vec<_> = models
        .iter()
        .map(|m| {
            serde_json::json!({
                "kind": format!("{:?}", m.kind), "index": m.index, "model": m.model,
                "origin": m.origin, "angles": m.angles, "scale": m.scale, "mins": m.mins, "maxs": m.maxs,
            })
        })
        .collect();
    let text = serde_json::json!({ "faces": faces, "models": models }).to_string();
    match std::fs::write(path, text) {
        Ok(()) => diag::info!(World, "map layout written to {}", path.display()),
        Err(error) => diag::warn!(World, "map layout: {error}"),
    }
}

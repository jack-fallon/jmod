//! A retail copy's own models: the host's static models and script models
//! (vehicles and other destructibles) standing in the pieces, kept with the
//! map, and the map file's edits to them (hidden, moved, turned, sized).
//!
//! Script models are kept drawn only: their destructible and script data is
//! dropped, since it names the host's collision models, which the sandbox
//! world replaces. Collision follows an edit by a box test: the host brushes
//! wholly inside a model's box go with it (moved with it, or, for a turned
//! or sized model, replaced by one box round its new bounds).

use bevy::math::{EulerRot, Mat3, Quat, Vec3};

use asset_world::{ClipBrush, ScriptModelSceneInstance, StaticModelPlacement};

use crate::SmodelLightingSample;

use super::layout::{HostModelEdit, HostModelKind, Piece, SandboxMap};
use super::piece::{brush_bounds, Pasted};
use crate::session_load::PreparedMatch;

type Aabb = ([f32; 3], [f32; 3]);

/// One host model as the host placed it (moved with its piece).
#[derive(Clone, Debug, PartialEq)]
pub struct HostModel {
    pub kind: HostModelKind,
    /// Its place in the host's list (what an edit names).
    pub index: usize,
    pub model: String,
    pub origin: [f32; 3],
    /// IW4 angles: pitch, yaw, roll.
    pub angles: [f32; 3],
    pub scale: f32,
    /// Local bounds.
    pub mins: [f32; 3],
    pub maxs: [f32; 3],
}

impl HostModel {
    /// Its box's corners in the world, with an edit applied when given.
    pub fn corners(&self, edit: Option<&HostModelEdit>) -> [Vec3; 8] {
        let (origin, angles, scale) = pose(self, edit);
        let rotation = rotation_of(angles);
        std::array::from_fn(|i| {
            let local = Vec3::new(
                if i & 1 != 0 { self.maxs[0] } else { self.mins[0] },
                if i & 2 != 0 { self.maxs[1] } else { self.mins[1] },
                if i & 4 != 0 { self.maxs[2] } else { self.mins[2] },
            );
            Vec3::from_array(origin) + rotation * (local * scale)
        })
    }
}

/// Where a model stands with an edit applied.
pub fn pose(model: &HostModel, edit: Option<&HostModelEdit>) -> ([f32; 3], [f32; 3], f32) {
    (
        edit.and_then(|e| e.origin).unwrap_or(model.origin),
        edit.and_then(|e| e.angles).unwrap_or(model.angles),
        edit.and_then(|e| e.scale).unwrap_or(model.scale),
    )
}

/// IW4 angles as a rotation: yaw about z, then pitch about y, then roll about x.
pub fn rotation_of(angles: [f32; 3]) -> Quat {
    let [p, y, r] = angles.map(f32::to_radians);
    Quat::from_rotation_z(y) * Quat::from_rotation_y(p) * Quat::from_rotation_x(r)
}

fn angles_of(rotation: Quat) -> [f32; 3] {
    let (yaw, pitch, roll) = rotation.to_euler(EulerRot::ZYX);
    [pitch.to_degrees(), yaw.to_degrees().rem_euclid(360.0), roll.to_degrees()]
}

/// The edit for a model, when it still names that model.
pub fn edit_for<'a>(edits: &'a [HostModelEdit], model: &HostModel) -> Option<&'a HostModelEdit> {
    edits
        .iter()
        .find(|e| e.kind == model.kind && e.index == model.index && e.model == model.model)
}

/// The host's models, taken out of the match before the sandbox world
/// replaces it.
pub(crate) struct HostSet {
    meshes: Vec<crate::ModelMesh>,
    statics: Vec<Option<StaticModelPlacement>>,
    samples: Vec<SmodelLightingSample>,
    scripts: Vec<(usize, ScriptModelSceneInstance)>,
    pub list: Vec<HostModel>,
}

fn piece_of(pieces: &[Piece], p: [f32; 3]) -> Option<&Piece> {
    pieces.iter().find(|piece| piece.contains(p, 0.0))
}

fn mesh_bounds(mesh: &crate::ModelMesh) -> ([f32; 3], [f32; 3]) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for surface in &mesh.lod_surfaces[0] {
        let Some(positions) = surface
            .mesh
            .attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
        else {
            continue;
        };
        for p in positions {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    if lo[0].is_finite() { (lo, hi) } else { ([-16.0; 3], [16.0; 3]) }
}

pub(crate) fn take(prepared: &mut PreparedMatch, map: &SandboxMap) -> Option<HostSet> {
    if !map.host_models {
        return None;
    }
    let world = &mut prepared.world;
    let meshes = std::mem::take(&mut world.static_model_meshes);
    let statics = std::mem::take(&mut world.static_model_instances);
    let samples = std::mem::take(&mut world.smodel_lighting_samples);
    let scripts: Vec<(usize, ScriptModelSceneInstance)> =
        std::mem::take(&mut world.script_model_instances).into_iter().enumerate().collect();

    let bounds: Vec<([f32; 3], [f32; 3])> = meshes.iter().map(mesh_bounds).collect();
    let mut list = Vec::new();
    for (index, placement) in statics.iter().enumerate() {
        let Some(placement) = placement else { continue };
        let Some(piece) = piece_of(&map.pieces, placement.origin) else { continue };
        let basis = Mat3::from_cols(
            Vec3::from_array(placement.axis[0]),
            Vec3::from_array(placement.axis[1]),
            Vec3::from_array(placement.axis[2]),
        );
        let (mins, maxs) = bounds.get(placement.mesh).copied().unwrap_or(([-16.0; 3], [16.0; 3]));
        list.push(HostModel {
            kind: HostModelKind::Static,
            index,
            model: meshes.get(placement.mesh).map_or_else(String::new, |m| m.name.clone()),
            origin: piece.moved(placement.origin),
            angles: angles_of(Quat::from_mat3(&basis)),
            scale: placement.scale,
            mins,
            maxs,
        });
    }
    for (index, instance) in &scripts {
        let origin = instance.transform.translation.to_array();
        let Some(piece) = piece_of(&map.pieces, origin) else { continue };
        let skel = match world.map_xmodel_scene_assets.get(&instance.current_model) {
            Some(crate::MapXModelSceneAsset::Iw4(skel))
            | Some(crate::MapXModelSceneAsset::Iw5(skel))
            | Some(crate::MapXModelSceneAsset::T5(skel)) => skel.bounds,
            _ => None,
        };
        let (mins, maxs) = skel.unwrap_or(([-48.0, -48.0, 0.0], [48.0, 48.0, 64.0]));
        list.push(HostModel {
            kind: HostModelKind::Script,
            index: *index,
            model: instance.current_model.0.clone(),
            origin: piece.moved(origin),
            angles: angles_of(instance.transform.rotation),
            scale: instance.transform.scale.x,
            mins,
            maxs,
        });
    }
    Some(HostSet { meshes, statics, samples, scripts, list })
}

fn aabb(corners: &[Vec3; 8], pad: f32) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for c in corners {
        for a in 0..3 {
            lo[a] = lo[a].min(c[a] - pad);
            hi[a] = hi[a].max(c[a] + pad);
        }
    }
    (lo, hi)
}

fn inside(lo: [f32; 3], hi: [f32; 3], outer: ([f32; 3], [f32; 3])) -> bool {
    (0..3).all(|a| lo[a] >= outer.0[a] && hi[a] <= outer.1[a])
}

/// Each model's box, as the box test for its collision brushes uses it
/// (not very large models', whose boxes hold whole buildings).
pub(crate) fn collision_boxes(set: &HostSet) -> Vec<([f32; 3], [f32; 3])> {
    set.list
        .iter()
        .map(|m| aabb(&m.corners(None), 4.0))
        .filter(|(lo, hi)| (0..3).all(|a| hi[a] - lo[a] <= 3000.0))
        .collect()
}

/// The pasted brushes inside edited models follow their edits.
pub(crate) fn edit_collision(set: &HostSet, edits: &[HostModelEdit], pasted: &mut Pasted) {
    let (mut dropped, mut moved, mut boxed) = (0usize, 0usize, 0usize);
    for model in &set.list {
        let Some(edit) = edit_for(edits, model) else { continue };
        let before = aabb(&model.corners(None), 4.0);
        let mut taken: Vec<ClipBrush> = Vec::new();
        pasted.brushes.retain(|brush| {
            let within = brush_bounds(brush).is_some_and(|(lo, hi)| inside(lo, hi, before));
            if within {
                taken.push(brush.clone());
            }
            !within
        });
        if taken.is_empty() || edit.hidden {
            dropped += taken.len();
            continue;
        }
        let (origin, angles, scale) = pose(model, Some(edit));
        let turned = angles != model.angles || (scale - model.scale).abs() > 1e-4;
        if turned {
            let (lo, hi) = aabb(&model.corners(Some(edit)), 0.0);
            let flags = taken[0].plane_surface_flags.first().copied().unwrap_or(0);
            let contents = taken.iter().fold(0, |c, b| c | b.contents);
            let mut brush = super::clip::box_brush(lo, hi, flags);
            brush.contents = contents;
            pasted.brushes.push(brush);
            boxed += 1;
        } else {
            let delta = [0, 1, 2].map(|a| origin[a] - model.origin[a]);
            for mut brush in taken {
                for plane in &mut brush.planes {
                    plane[3] += plane[0] * delta[0] + plane[1] * delta[1] + plane[2] * delta[2];
                }
                pasted.brushes.push(brush);
                moved += 1;
            }
        }
    }
    if dropped + moved + boxed > 0 {
        diag::info!(
            World,
            "sandbox: host model edits: {dropped} brushes dropped, {moved} moved, {boxed} turned models boxed"
        );
    }
}

/// Puts the kept models back into the sandbox world, edited.
pub(crate) fn restore(prepared: &mut PreparedMatch, set: HostSet, map: &SandboxMap) -> Vec<HostModel> {
    let HostSet { meshes, mut statics, samples, scripts, list } = set;
    let find = |kind: HostModelKind, index: usize| list.iter().find(|m| m.kind == kind && m.index == index);
    let mut hidden = 0usize;
    for (index, slot) in statics.iter_mut().enumerate() {
        let Some(model) = find(HostModelKind::Static, index) else {
            *slot = None;
            continue;
        };
        let Some(placement) = slot.as_mut() else { continue };
        let edit = edit_for(&map.host_edits, model);
        if edit.is_some_and(|e| e.hidden) {
            *slot = None;
            hidden += 1;
            continue;
        }
        let (origin, angles, scale) = pose(model, edit);
        let rotation = rotation_of(angles);
        placement.origin = origin;
        placement.axis = [rotation * Vec3::X, rotation * Vec3::Y, rotation * Vec3::Z].map(|v| v.to_array());
        placement.scale = scale;
        placement.transform.translation = Vec3::from_array(origin);
        placement.transform.rotation = rotation;
        placement.transform.scale = Vec3::splat(scale);
    }
    let mut kept_scripts = Vec::new();
    for (index, mut instance) in scripts {
        let Some(model) = find(HostModelKind::Script, index) else { continue };
        let edit = edit_for(&map.host_edits, model);
        if edit.is_some_and(|e| e.hidden) {
            hidden += 1;
            continue;
        }
        let (origin, angles, scale) = pose(model, edit);
        let moved = Vec3::from_array(origin) - instance.transform.translation;
        instance.transform.translation = Vec3::from_array(origin);
        instance.transform.rotation = rotation_of(angles);
        instance.transform.scale = Vec3::splat(scale);
        for a in 0..3 {
            instance.lighting_origin[a] += moved[a];
        }
        // Drawn only: its destructible and script data name the host's
        // collision models, which this world replaces. Its game-mode tag,
        // name and exploder stay, so bomb sites and other mode pieces are
        // kept only in their modes (and swap to wrecked as they do there).
        let old = std::mem::take(&mut instance.metadata);
        instance.metadata.gameobject = old.gameobject;
        instance.metadata.targetname = old.targetname;
        instance.metadata.script_exploder = old.script_exploder;
        kept_scripts.push(instance);
    }
    diag::info!(
        World,
        "sandbox: kept {} host static models and {} script models ({hidden} hidden, {} edits)",
        statics.iter().flatten().count(),
        kept_scripts.len(),
        map.host_edits.len()
    );
    let world = &mut prepared.world;
    let bounds: Vec<dpvs_iw4::Bounds> = statics
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let Some(placement) = slot else {
                return dpvs_iw4::Bounds::from_mins_maxs([0.0; 3], [0.0; 3]);
            };
            let model = find(HostModelKind::Static, index);
            let (lo, hi) = match model {
                Some(model) => aabb(&model.corners(edit_for(&map.host_edits, model)), 1.0),
                None => (placement.origin.map(|v| v - 64.0), placement.origin.map(|v| v + 64.0)),
            };
            dpvs_iw4::Bounds::from_mins_maxs(lo, hi)
        })
        .collect();
    if let Some(draw) = world.draw.as_mut() {
        admit_static_models(&mut draw.dpvs, &statics, bounds);
    }
    world.static_model_meshes = meshes;
    world.static_model_instances = statics;
    world.smodel_lighting_samples = samples;
    world.script_model_instances = kept_scripts;
    list
}

/// Puts a retail map's models back where they stand, edited, keeping its
/// visibility: a moved static model's culling box follows it, its bullet
/// collision too; a hidden one goes. Script models keep their script data
/// unless edited (then drawn only, like in a copy; hidden ones shrink away,
/// so the list keeps its order).
pub(crate) fn restore_in_place(prepared: &mut PreparedMatch, set: HostSet, map: &SandboxMap) -> Vec<HostModel> {
    let HostSet { meshes, mut statics, samples, scripts, list } = set;
    let find = |kind: HostModelKind, index: usize| list.iter().find(|m| m.kind == kind && m.index == index);
    let (mut hidden, mut moved) = (0usize, 0usize);
    // Each edited static model's new box (none: hidden).
    let mut new_bounds: Vec<(usize, Option<Aabb>)> = Vec::new();
    for (index, slot) in statics.iter_mut().enumerate() {
        let Some(model) = find(HostModelKind::Static, index) else { continue };
        let Some(edit) = edit_for(&map.host_edits, model) else { continue };
        let Some(placement) = slot.as_mut() else { continue };
        if edit.hidden {
            *slot = None;
            hidden += 1;
            new_bounds.push((index, None));
            continue;
        }
        let (origin, angles, scale) = pose(model, Some(edit));
        let rotation = rotation_of(angles);
        placement.origin = origin;
        placement.axis = [rotation * Vec3::X, rotation * Vec3::Y, rotation * Vec3::Z].map(|v| v.to_array());
        placement.scale = scale;
        placement.transform.translation = Vec3::from_array(origin);
        placement.transform.rotation = rotation;
        placement.transform.scale = Vec3::splat(scale);
        new_bounds.push((index, Some(aabb(&model.corners(Some(edit)), 1.0))));
        moved += 1;
    }
    let mut kept_scripts = Vec::with_capacity(scripts.len());
    for (index, mut instance) in scripts {
        if let Some(model) = find(HostModelKind::Script, index)
            && let Some(edit) = edit_for(&map.host_edits, model)
        {
            let (origin, angles, scale) = pose(model, Some(edit));
            let shift = Vec3::from_array(origin) - instance.transform.translation;
            instance.transform.translation = Vec3::from_array(origin);
            instance.transform.rotation = rotation_of(angles);
            instance.transform.scale = Vec3::splat(if edit.hidden { 0.0 } else { scale });
            for a in 0..3 {
                instance.lighting_origin[a] += shift[a];
            }
            instance.metadata = Default::default();
            if edit.hidden {
                hidden += 1;
            } else {
                moved += 1;
            }
        }
        kept_scripts.push(instance);
    }
    let world = &mut prepared.world;
    if let Some(draw) = world.draw.as_mut() {
        for &(index, bounds) in &new_bounds {
            if let Some(slot) = draw.dpvs.smodel_bounds.get_mut(index) {
                *slot = match bounds {
                    Some((lo, hi)) => dpvs_iw4::Bounds::from_mins_maxs(lo, hi),
                    None => dpvs_iw4::Bounds::from_mins_maxs([0.0; 3], [0.0; 3]),
                };
            }
        }
    }
    // Bullet collision of the static models.
    if let Some(clip) = prepared.clip.as_mut()
        && !new_bounds.is_empty()
    {
        let clip = std::sync::Arc::make_mut(clip);
        clip.static_models.retain(|row| {
            !new_bounds.iter().any(|&(index, b)| b.is_none() && row.index as usize == index)
        });
        for row in &mut clip.static_models {
            let index = row.index as usize;
            let Some(Some(placement)) = statics.get(index) else { continue };
            if !new_bounds.iter().any(|&(i, b)| i == index && b.is_some()) {
                continue;
            }
            let Some(model) = find(HostModelKind::Static, index) else { continue };
            let (lo, hi) = aabb(&model.corners(edit_for(&map.host_edits, model)), 0.0);
            row.model.origin = placement.origin;
            let s = placement.scale.max(1e-4);
            row.model.inv_scaled_axis = placement.axis.map(|a| a.map(|v| v / s));
            row.model.bounds_mid = [0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5);
            row.model.bounds_half = [0, 1, 2].map(|a| (hi[a] - lo[a]) * 0.5);
        }
    }
    diag::info!(World, "map edits: models: {hidden} hidden, {moved} moved");
    world.static_model_meshes = meshes;
    world.static_model_instances = statics;
    world.smodel_lighting_samples = samples;
    world.script_model_instances = kept_scripts;
    list
}

/// A retail map's brushes inside edited models, changed where they stand:
/// emptied (`hide`), and for a moved model a moved copy, for a turned or
/// sized one a box round its new bounds (`add`).
pub(crate) fn in_place_collision(
    set: &HostSet,
    edits: &[HostModelEdit],
    clip: &asset_world::ClipCollision,
    hide: &mut Vec<usize>,
    add: &mut Vec<ClipBrush>,
) {
    for model in &set.list {
        let Some(edit) = edit_for(edits, model) else { continue };
        let before = aabb(&model.corners(None), 4.0);
        let taken: Vec<usize> = clip
            .brushes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.contents != 0 && brush_bounds(b).is_some_and(|(lo, hi)| inside(lo, hi, before)))
            .map(|(i, _)| i)
            .collect();
        if taken.is_empty() {
            continue;
        }
        hide.extend_from_slice(&taken);
        if edit.hidden {
            continue;
        }
        let (origin, angles, scale) = pose(model, Some(edit));
        if angles != model.angles || (scale - model.scale).abs() > 1e-4 {
            let (lo, hi) = aabb(&model.corners(Some(edit)), 0.0);
            let first = &clip.brushes[taken[0]];
            let mut brush = super::clip::box_brush(lo, hi, first.plane_surface_flags.first().copied().unwrap_or(0));
            brush.contents = taken.iter().fold(0, |c, &i| c | clip.brushes[i].contents);
            add.push(brush);
        } else {
            let delta = [0, 1, 2].map(|a| origin[a] - model.origin[a]);
            for &i in &taken {
                let mut brush = clip.brushes[i].clone();
                for plane in &mut brush.planes {
                    plane[3] += plane[0] * delta[0] + plane[1] * delta[1] + plane[2] * delta[2];
                }
                add.push(brush);
            }
        }
    }
}

/// The sandbox world is one cell drawn from its root span, which never
/// reaches static models. One leaf node over the whole cell admits the
/// surfaces and the kept static models, each culled by its own bounds.
fn admit_static_models(
    dpvs: &mut asset_world::DpvsWorldData,
    statics: &[Option<StaticModelPlacement>],
    bounds: Vec<dpvs_iw4::Bounds>,
) {
    let indexes: Vec<u16> = statics
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.is_some())
        .filter_map(|(i, _)| u16::try_from(i).ok())
        .collect();
    let Some(root) = dpvs.cell_roots.first().copied() else {
        return;
    };
    if indexes.is_empty() || dpvs.cell_count != 1 {
        return;
    }
    let world = dpvs_iw4::Bounds::from_mins_maxs([-131072.0; 3], [131072.0; 3]);
    dpvs.aabb_trees = vec![vec![dpvs_iw4::AabbNodeView {
        bounds: world,
        child_count: 0,
        children_offset: 0,
        start_surf: root.start,
        surface_count: root.count,
        start_surf_no_decal: root.start,
        surface_count_no_decal: root.count,
        smodel_index_start: 0,
        smodel_index_count: indexes.len().min(usize::from(u16::MAX)) as u16,
    }]];
    dpvs.aabb_smodel_indices = vec![indexes];
    dpvs.smodel_bounds = bounds;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> HostModel {
        HostModel {
            kind: HostModelKind::Static,
            index: 4,
            model: "car".into(),
            origin: [100.0, 0.0, 0.0],
            angles: [0.0, 90.0, 0.0],
            scale: 1.0,
            mins: [-10.0, -5.0, 0.0],
            maxs: [10.0, 5.0, 8.0],
        }
    }

    #[test]
    fn angles_round_trip_through_a_rotation() {
        let angles = [10.0, 135.0, -20.0];
        let back = angles_of(rotation_of(angles));
        for a in 0..3 {
            assert!((back[a] - angles[a]).abs() < 1e-3, "{back:?}");
        }
    }

    #[test]
    fn edits_find_their_model_by_kind_index_and_name() {
        let m = model();
        let edit = HostModelEdit {
            kind: HostModelKind::Static,
            index: 4,
            model: "car".into(),
            hidden: true,
            origin: None,
            angles: None,
            scale: None,
        };
        assert!(edit_for(std::slice::from_ref(&edit), &m).is_some());
        let renamed = HostModelEdit { model: "truck".into(), ..edit };
        assert!(edit_for(&[renamed], &m).is_none());
        // Turned 90 degrees: the 20-long side runs along y.
        let (lo, hi) = aabb(&m.corners(None), 0.0);
        assert!((hi[1] - lo[1] - 20.0).abs() < 1e-3);
    }
}

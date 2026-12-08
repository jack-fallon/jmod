//! A player body posed from outside its animation tree (a Skate mode rides
//! the soldier with another game's skeleton). The source gives joint
//! positions in body model space; each posed bone keeps the soldier's own
//! bone lengths, aims at its target child, and optionally twists so a pair
//! of its children line up with a given direction. Unlisted bones (fingers,
//! twist bones, the gun) follow their parents.

use std::sync::RwLock;

use bevy::prelude::*;

#[derive(Clone, Debug, Default)]
pub struct ExternalBodyPose {
    /// Entity number of the body to pose.
    pub entity: u32,
    /// World placement replacing the entity's origin and yaw.
    pub placement: Transform,
    /// Joint positions in body model space (x forward, y left, z up, units).
    pub joints: Vec<(&'static str, Vec3)>,
    /// (bone, child): rotate `bone` so it points at the child's target.
    pub aims: Vec<(&'static str, &'static str)>,
    /// (bone, from, to, direction): twist `bone` about its aim so the line
    /// from child `from` to child `to` runs along `direction`.
    pub sides: Vec<(&'static str, &'static str, &'static str, Vec3)>,
    /// (bone, leader a, leader b, amount): after solving, turn `bone` from
    /// its parent's rotation toward the blend of `a` and `b` by `amount`, in
    /// list order. Spreads a deep bend over helper bones (pelvis tilt, thigh
    /// twist) so skin blended between them doesn't fold or hang.
    pub follows: Vec<(&'static str, &'static str, &'static str, f32)>,
    /// Don't draw the held gun and its attachments.
    pub hide_weapon: bool,
    /// Draw this mesh in the gun's place, at this body-model-space
    /// transform (a Skate board). Implies no gun or attachments.
    pub weapon_mesh: Option<(std::sync::Arc<ExternalMesh>, Mat4)>,
    /// Left and right arm reaching over the animated pose ([`reach_arms`]).
    pub arms: [Option<ArmReach>; 2],
    /// Left and right leg the same way (hip, knee, ankle): a kick.
    pub legs: [Option<ArmReach>; 2],
    /// Left and right hand closed into a fist by this much (0..1).
    pub fists: [f32; 2],
    /// Shift the whole posed body so this bone lands here (body model
    /// space): a first-person body kept under the eye however its animation
    /// leans (Faith Runner).
    pub anchor: Option<(&'static str, Vec3)>,
    /// Degrees to turn the spine (`back_low` and all above it) back upright
    /// before anything else: MW2's runs hunch over a rifle that isn't there.
    pub straighten: f32,
}

/// One arm posed over the body's own animation (Faith Runner's unarmed
/// arms: swinging, pumping, on ledges and walls): the shoulder and elbow
/// turn so the wrist lands on its goal, the elbow bending toward `pole`;
/// everything below follows. Body model space. The goal blends from the
/// point `wrist` (0) to `offset` from the shoulder (1) by `relative`;
/// `weight` blends from the animation (0) to the goal (1).
#[derive(Clone, Copy, Debug)]
pub struct ArmReach {
    pub wrist: Vec3,
    pub offset: Vec3,
    pub relative: f32,
    pub pole: Vec3,
    pub weight: f32,
}

/// [`ArmReach`]es applied to the animated model-space bone matrices.
pub(crate) fn reach_arms(dobj: &assets::DObj, world: &mut [Mat4], pose: &ExternalBodyPose) {
    let count = dobj.bones.len().min(world.len());
    let find = |name: &str| dobj.find(name).filter(|&i| i < count);
    if pose.straighten.abs() > 0.1
        && let Some(spine) = find("back_low")
    {
        // Back about the body's left axis (model +y).
        let pivot = world[spine].w_axis.truncate();
        rotate_subtree(dobj, world, count, spine, pivot, Quat::from_rotation_y(-pose.straighten.to_radians()));
    }
    if let Some((bone, target)) = pose.anchor
        && let Some(i) = find(bone)
    {
        let shift = (target - world[i].w_axis.truncate()).extend(0.0);
        for matrix in world.iter_mut().take(count) {
            matrix.w_axis += shift;
        }
        if std::env::var_os("IW4L_FAITH_DEBUG").is_some() {
            let at = |name: &str| find(name).map(|j| world[j].w_axis.truncate().round());
            diag::info!(
                World,
                "faith body: shift {:?} target {:?} neck {:?} head {:?} spine4 {:?} root {:?} wrist_ri {:?} ankle_le {:?}",
                shift.truncate().round(),
                target.round(),
                at("j_neck"),
                at("j_head"),
                at("j_spine4"),
                at("j_mainroot"),
                at("j_wrist_ri"),
                at("j_ankle_le"),
            );
        }
    }
    for (side, reach) in ["le", "ri"].into_iter().zip(pose.arms) {
        let names = [format!("j_shoulder_{side}"), format!("j_elbow_{side}"), format!("j_wrist_{side}")];
        reach_limb(dobj, world, count, &names, reach);
    }
    for (side, reach) in ["le", "ri"].into_iter().zip(pose.legs) {
        let names = [format!("j_hip_{side}"), format!("j_knee_{side}"), format!("j_ankle_{side}")];
        reach_limb(dobj, world, count, &names, reach);
    }
    for (side, amount) in ["le", "ri"].into_iter().zip(pose.fists) {
        if amount > 0.001 {
            make_fist(dobj, world, count, side, amount.min(1.0));
        }
    }
}

/// Two-bone reach for one limb: `names` are its root, middle and end
/// joints (shoulder, elbow, wrist; or hip, knee, ankle). The root turns so
/// the middle joint lands on the circle the two lengths allow, toward the
/// pole; then the middle joint turns to put the end on the goal.
fn reach_limb(dobj: &assets::DObj, world: &mut [Mat4], count: usize, names: &[String; 3], reach: Option<ArmReach>) {
    let Some(reach) = reach.filter(|r| r.weight > 0.001) else {
        return;
    };
    let find = |name: &str| dobj.find(name).filter(|&i| i < count);
    let at = |world: &[Mat4], i: usize| world[i].w_axis.truncate();
    let (Some(s), Some(e), Some(w)) = (find(&names[0]), find(&names[1]), find(&names[2])) else {
        return;
    };
    let (sp, ep, wp) = (at(world, s), at(world, e), at(world, w));
    let (upper, lower) = ((ep - sp).length(), (wp - ep).length());
    if upper < 0.01 || lower < 0.01 {
        return;
    }
    let goal = wp.lerp(reach.wrist.lerp(sp + reach.offset, reach.relative.clamp(0.0, 1.0)), reach.weight.min(1.0));
    let to_goal = goal - sp;
    let Some(dir) = to_goal.try_normalize() else {
        return;
    };
    let reach_len = to_goal.length().clamp((upper - lower).abs() + 0.01, upper + lower - 0.01);
    let bend = (reach.pole - dir * reach.pole.dot(dir))
        .try_normalize()
        .or_else(|| ((ep - sp) - dir * (ep - sp).dot(dir)).try_normalize())
        .unwrap_or(Vec3::NEG_Z);
    let cos = ((upper * upper + reach_len * reach_len - lower * lower) / (2.0 * upper * reach_len)).clamp(-1.0, 1.0);
    let middle = sp + dir * (upper * cos) + bend * (upper * (1.0 - cos * cos).max(0.0).sqrt());
    let turn = Quat::from_rotation_arc((ep - sp).normalize(), (middle - sp).normalize());
    rotate_subtree(dobj, world, count, s, sp, turn);
    let (ep, wp) = (at(world, e), at(world, w));
    let end = sp + dir * reach_len;
    if let (Some(from), Some(to)) = ((wp - ep).try_normalize(), (end - ep).try_normalize()) {
        rotate_subtree(dobj, world, count, e, ep, Quat::from_rotation_arc(from, to));
    }
}

/// Fingers curled into a fist by `amount` (0 straight, 1 tight), whatever
/// the animation did with them (MW2's clips grip a rifle): each finger is
/// set back to its bind shape relative to the wrist, then each joint turns
/// toward the palm. The palm faces down in the bind pose.
fn make_fist(dobj: &assets::DObj, world: &mut [Mat4], count: usize, side: &str, amount: f32) {
    let find = |name: &str| dobj.find(name).filter(|&i| i < count);
    let Some(wrist) = find(&format!("j_wrist_{side}")) else {
        return;
    };
    let (_, wrist_bind_rot, wrist_bind_pos) = dobj.bones[wrist].bind_world.to_scale_rotation_translation();
    let (_, wrist_rot, wrist_pos) = world[wrist].to_scale_rotation_translation();
    let hand = wrist_rot * wrist_bind_rot.inverse();
    let palm = hand * Vec3::NEG_Z;
    // Knuckle, middle and tip joint bends, radians at a tight fist.
    let bends = [75f32.to_radians(), 95f32.to_radians(), 65f32.to_radians()];
    for finger in ["index", "mid", "ring", "pinky"] {
        let joints: Vec<usize> = (1..=3).filter_map(|k| find(&format!("j_{finger}_{side}_{k}"))).collect();
        if joints.len() < 2 {
            continue;
        }
        // Back to the bind shape, carried by the hand.
        for &j in &joints {
            let (_, bind_rot, bind_pos) = dobj.bones[j].bind_world.to_scale_rotation_translation();
            world[j] = Mat4::from_rotation_translation(hand * bind_rot, wrist_pos + hand * (bind_pos - wrist_bind_pos));
        }
        let along = (world[joints[1]].w_axis - world[joints[0]].w_axis).truncate();
        let Some(axis) = along.cross(palm).try_normalize() else {
            continue;
        };
        for (n, &j) in joints.iter().enumerate() {
            let pivot = world[j].w_axis.truncate();
            let turn = Quat::from_axis_angle(axis, bends[n.min(2)] * amount);
            rotate_subtree(dobj, world, count, j, pivot, turn);
        }
    }
}

/// Turns bone `root` and everything under it by `turn` about `pivot`.
fn rotate_subtree(dobj: &assets::DObj, world: &mut [Mat4], count: usize, root: usize, pivot: Vec3, turn: Quat) {
    let about = Mat4::from_translation(pivot) * Mat4::from_quat(turn) * Mat4::from_translation(-pivot);
    let under = |mut i: usize| loop {
        if i == root {
            return true;
        }
        match dobj.bones[i].parent {
            Some(p) if p < i => i = p,
            _ => return false,
        }
    };
    for (i, matrix) in world.iter_mut().enumerate().take(count).skip(root) {
        if under(i) {
            *matrix = about * *matrix;
        }
    }
}

/// A rigid mesh in the body's units, drawn in the held gun's slot with the
/// gun's own surface settings (so MW2 shaders accept it).
#[derive(Debug, Default)]
pub struct ExternalMesh {
    /// Identity for caching the converted model.
    pub key: u64,
    pub surfaces: Vec<ExternalSurface>,
}

#[derive(Debug, Default)]
pub struct ExternalSurface {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Triangle list, indices into this surface's vertices.
    pub indices: Vec<u32>,
    /// Which of the gun's surfaces lends its material.
    pub material_from: usize,
}

static EXTERNAL: RwLock<Option<ExternalBodyPose>> = RwLock::new(None);

/// Set (or clear) the externally posed body for the coming frames.
pub fn set_external_body_pose(pose: Option<ExternalBodyPose>) {
    if let Ok(mut slot) = EXTERNAL.write() {
        *slot = pose;
    }
}

pub(crate) fn external_body_pose(entity: u32) -> Option<ExternalBodyPose> {
    EXTERNAL
        .read()
        .ok()?
        .as_ref()
        .filter(|pose| pose.entity == entity)
        .cloned()
}

/// Replace the animated model-space bone matrices with the external pose.
pub(crate) fn apply(
    dobj: &assets::DObj,
    world: &mut [Mat4],
    pose: &ExternalBodyPose,
    gun_model: usize,
) {
    let count = dobj.bones.len().min(world.len());
    let find = |name: &str| dobj.find(name).filter(|&i| i < count);
    let mut target = vec![None; count];
    for &(name, position) in &pose.joints {
        if let Some(i) = find(name) {
            target[i] = Some(position);
        }
    }
    let mut aim = vec![None; count];
    for &(bone, child) in &pose.aims {
        if let (Some(b), Some(c)) = (find(bone), find(child)) {
            aim[b] = Some(c);
        }
    }
    let mut side = vec![None; count];
    for &(bone, from, to, direction) in &pose.sides {
        if let (Some(b), Some(f), Some(t)) = (find(bone), find(from), find(to)) {
            side[b] = Some((f, t, direction));
        }
    }
    let bind: Vec<(Quat, Vec3)> = dobj.bones[..count]
        .iter()
        .map(|bone| {
            let (_, rotation, translation) = bone.bind_world.to_scale_rotation_translation();
            (rotation, translation)
        })
        .collect();
    let mut delta = vec![Quat::IDENTITY; count];
    let mut position = vec![Vec3::ZERO; count];
    let mut anchored = vec![false; count];
    let mut duplicate_of = vec![None; count];
    for &(dest, source) in &dobj.duplicates {
        if dest < count && source < count {
            duplicate_of[dest] = Some(source);
        }
    }
    for i in 0..count {
        let bone = &dobj.bones[i];
        // Copies of body bones in attached models (the head model's spine,
        // neck and head) follow the body's: listed duplicates, and bones
        // named like one in an earlier model (their binds are in their own
        // model's space, so rebuilding them from the parent would pull their
        // skin toward that model's origin).
        let copy_of = dobj.bones[..i]
            .iter()
            .position(|b| b.name == bone.name && b.model != bone.model);
        if let Some(source) = duplicate_of[i].filter(|&s| s < i).or(copy_of) {
            delta[i] = delta[source];
            position[i] = position[source];
            anchored[i] = anchored[source];
            world[i] = world[source];
            continue;
        }
        let parent = bone.parent.filter(|&p| p < i);
        let parent_delta = parent.map_or(Quat::IDENTITY, |p| delta[p]);
        let parent_anchored = parent.is_some_and(|p| anchored[p]);
        position[i] = match (target[i], parent) {
            // The first posed bone of a chain sits on its target; the rest
            // keep the soldier's bone lengths.
            (Some(t), _) if !parent_anchored => t,
            (_, Some(p)) => position[p] + parent_delta * (bind[i].1 - bind[p].1),
            (_, None) => bind[i].1,
        };
        anchored[i] = parent_anchored || target[i].is_some();
        let mut d = parent_delta;
        if let Some(child) = aim[i]
            && let Some(goal) = target[child]
        {
            let from = (d * (bind[child].1 - bind[i].1)).normalize_or_zero();
            let to = (goal - position[i]).normalize_or_zero();
            if from != Vec3::ZERO && to != Vec3::ZERO {
                d = Quat::from_rotation_arc(from, to) * d;
            }
        }
        if let Some((from, to, direction)) = side[i] {
            let axis = aim[i]
                .map(|c| (d * (bind[c].1 - bind[i].1)).normalize_or_zero())
                .unwrap_or(Vec3::Z);
            let flat = |v: Vec3| (v - axis * v.dot(axis)).normalize_or_zero();
            let current = flat(d * (bind[to].1 - bind[from].1));
            let wanted = flat(direction);
            if current != Vec3::ZERO && wanted != Vec3::ZERO {
                let angle = current.cross(wanted).dot(axis).atan2(current.dot(wanted));
                d = Quat::from_axis_angle(axis, angle) * d;
            }
        }
        delta[i] = d;
        world[i] = Mat4::from_rotation_translation(d * bind[i].0, position[i]);
    }
    // The gun model's root carries the replacement mesh: its skin matrix
    // becomes the requested transform.
    if let Some((_, transform)) = &pose.weapon_mesh
        && let Some(slot) = dobj.models.get(gun_model)
        && slot.base < count
    {
        world[slot.base] = *transform * dobj.bones[slot.base].bind_world;
    }
    for &(bone, a, b, amount) in &pose.follows {
        if let (Some(i), Some(a), Some(b)) = (find(bone), find(a), find(b)) {
            let base = dobj.bones[i]
                .parent
                .filter(|&p| p < i)
                .map_or(Quat::IDENTITY, |p| delta[p]);
            let leader = delta[a].slerp(delta[b], 0.5);
            delta[i] = base.slerp(leader, amount);
            world[i] = Mat4::from_rotation_translation(delta[i] * bind[i].0, position[i]);
        }
    }
}

type MeshCache = std::collections::HashMap<(usize, u64), &'static assets::WorldWeaponEntry>;
static MESHES: std::sync::Mutex<Option<MeshCache>> = std::sync::Mutex::new(None);

/// The gun entry rebuilt around `mesh`: one rigid surface per mesh surface,
/// each borrowing a gun surface's material. Built once per gun and mesh.
pub(crate) fn weapon_entry_for(
    gun: &assets::WorldWeaponEntry,
    mesh: &ExternalMesh,
) -> Option<&'static assets::WorldWeaponEntry> {
    let key = (std::sync::Arc::as_ptr(&gun.skel) as usize, mesh.key);
    let mut cache = MESHES.lock().ok()?;
    let cache = cache.get_or_insert_with(Default::default);
    if let Some(entry) = cache.get(&key) {
        return Some(entry);
    }
    let source = &gun.skel;
    let gun_surfaces = source.surface_vertex_ranges.len();
    if gun_surfaces == 0 {
        return None;
    }
    let mut skel = (**source).clone();
    skel.name = format!("{}+external", source.name);
    skel.positions.clear();
    skel.normals.clear();
    skel.colors.clear();
    skel.uvs.clear();
    skel.indices.clear();
    skel.surface_materials.clear();
    skel.surface_vertex_ranges.clear();
    skel.surface_index_ranges.clear();
    skel.surface_part_bits.clear();
    skel.surface_deformed.clear();
    skel.surface_vert_list_count.clear();
    skel.vert_skin.clear();
    skel.packed_vertices.clear();
    // Borrow only gun surfaces whose material is bound (drawable).
    let bound: Vec<usize> = (0..gun_surfaces)
        .filter(|&i| {
            matches!(gun.material_edges.get(i), Some(assets::AssetEdge::Bound(_)))
                && gun.material_keys.get(i).is_some_and(Option::is_some)
        })
        .collect();
    if bound.is_empty() {
        return None;
    }
    let mut material_keys = Vec::new();
    let mut material_edges = Vec::new();
    for surface in &mesh.surfaces {
        let from = bound[surface.material_from.min(bound.len() - 1)];
        let first = skel.positions.len();
        let index_start = skel.indices.len();
        for (v, &p) in surface.positions.iter().enumerate() {
            let n = surface.normals.get(v).copied().unwrap_or([0.0, 0.0, 1.0]);
            let uv = surface.uvs.get(v).copied().unwrap_or_default();
            skel.positions.push(p);
            skel.normals.push(n);
            skel.colors.push([1.0; 4]);
            skel.uvs.push(uv);
            skel.vert_skin.push(assets::VertSkin {
                bones: [0; 4],
                weights: [1.0, 0.0, 0.0, 0.0],
                weight_u16: [0; 4],
            });
            skel.packed_vertices.push(packed_vertex(p, n, uv));
        }
        skel.indices
            .extend(surface.indices.iter().map(|&i| first as u32 + i));
        skel.surface_vertex_ranges
            .push((first, surface.positions.len()));
        skel.surface_index_ranges
            .push((index_start, surface.indices.len()));
        skel.surface_materials
            .push(source.surface_materials.get(from).copied().flatten());
        skel.surface_part_bits.push(
            source
                .surface_part_bits
                .get(from)
                .copied()
                .unwrap_or([0; 6]),
        );
        skel.surface_deformed.push(Some(false));
        skel.surface_vert_list_count.push(None);
        material_keys.push(gun.material_keys.get(from).cloned().flatten());
        material_edges.push(gun.material_edges.get(from)?.clone());
    }
    let surfaces = u16::try_from(mesh.surfaces.len()).ok()?;
    skel.lod_surf_span = [(0, surfaces); 4];
    skel.rigid_verts = skel.positions.len();
    skel.blend_verts = 0;
    let entry: &'static assets::WorldWeaponEntry = Box::leak(Box::new(assets::WorldWeaponEntry {
        namespace: gun.namespace,
        skel: std::sync::Arc::new(skel),
        material_keys,
        material_edges,
    }));
    cache.insert(key, entry);
    Some(entry)
}

fn packed_vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (k, value) in position.iter().enumerate() {
        out[k * 4..k * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    out[12..16].copy_from_slice(&1.0f32.to_le_bytes());
    out[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    let tex = (u32::from(half(uv[0])) << 16) | u32::from(half(uv[1]));
    out[20..24].copy_from_slice(&tex.to_le_bytes());
    let n = Vec3::from_array(normal).normalize_or(Vec3::Z);
    let tangent = n.any_orthonormal_vector();
    out[24..28].copy_from_slice(&unit_vec(n).to_le_bytes());
    out[28..32].copy_from_slice(&unit_vec(tangent).to_le_bytes());
    out
}

fn unit_vec(v: Vec3) -> u32 {
    let c = |x: f32| {
        (x * dpvs_iw4::SKIN_PACKED_UNIT_VEC_SCALE + dpvs_iw4::SKIN_PACKED_UNIT_VEC_BIAS)
            .clamp(0.0, 255.0) as u8
    };
    u32::from_le_bytes([c(v.x), c(v.y), c(v.z), dpvs_iw4::SKIN_PACKED_UNIT_VEC_W])
}

/// f32 to IEEE half (round toward zero; UVs only).
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x007f_ffff;
    if exponent <= 0 {
        sign
    } else if exponent >= 31 {
        sign | 0x7c00
    } else {
        sign | ((exponent as u16) << 10) | ((mantissa >> 13) as u16)
    }
}

//! First-person arms cut from a soldier's own body, for the ones their game
//! never made a pair for: the body's arms, laid along the bones of another
//! pair so that every gun's clips move them.

use bevy::prelude::{Quat, Vec3};

use crate::{BoneBind, ModelSkel, pack_unit_vec};

/// A share of a vertex below this leaves it on the body's other bones.
const HELD: f32 = 0.5;

/// One bone of the body's arms on the pair's.
struct Laid {
    /// The pair's bone the vertices follow.
    follows: u16,
    from: (Quat, Vec3),
    to: (Quat, Vec3),
    /// How much longer the pair's stretch of arm is.
    stretch: f32,
    /// The body's length of it, and how far it turns along that length.
    length: f32,
    turn: f32,
}

impl Laid {
    fn point(&self, p: Vec3) -> (Vec3, Quat) {
        let local = self.from.0.inverse() * (p - self.from.1);
        let along = if self.length > 0.0 {
            (local.x / self.length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let turn = Quat::from_rotation_x(self.turn * along);
        let laid = turn * Vec3::new(local.x * self.stretch, local.y, local.z);
        (
            self.to.0 * laid + self.to.1,
            self.to.0 * turn * self.from.0.inverse(),
        )
    }
}

fn place(bone: &BoneBind) -> (Quat, Vec3) {
    (
        Quat::from_array(bone.quat).normalize(),
        Vec3::from_array(bone.trans),
    )
}

/// The body's bone, the pair's bone it follows, the stretch's ends on the
/// body and on the pair.
fn stretches(side: &str) -> Vec<(String, String, [String; 2], [String; 2])> {
    let bone = |name: &str| format!("j_{name}_{side}");
    let mut out = Vec::new();
    for (name, follows, near, far) in [
        ("shoulder", "shoulder", "shoulder", "elbow"),
        ("shouldertwist", "shoulder", "shoulder", "elbow"),
        ("elbow_bulge", "elbow", "elbow", "wrist"),
        ("elbow", "elbow", "elbow", "wrist"),
        ("wristtwist", "wristtwist", "elbow", "wrist"),
    ] {
        let ends = [bone(near), bone(far)];
        out.push((bone(name), bone(follows), ends.clone(), ends));
    }
    let joint = |finger: &str, at: usize| format!("j_{finger}_{side}_{at}");
    out.push((
        bone("wrist"),
        bone("wrist"),
        [bone("wrist"), joint("mid", 1)],
        [bone("wrist"), joint("mid", 0)],
    ));
    for finger in ["thumb", "index", "mid", "ring", "pinky"] {
        // The pairs count a finger's joints from 0.
        for at in 1..=3 {
            let near = at.min(2);
            out.push((
                joint(finger, at),
                joint(finger, at - 1),
                [joint(finger, near), joint(finger, near + 1)],
                [joint(finger, near - 1), joint(finger, near)],
            ));
        }
    }
    out
}

/// `body`'s arms on the bones of `hands`, as `name`, and which of the body's
/// surfaces each of its own is; `None` when the two do not match.
pub fn arms_from_body(
    body: &ModelSkel,
    hands: &ModelSkel,
    name: &str,
) -> Option<(ModelSkel, Vec<usize>)> {
    let on_body = |bone: &str| body.bone_names.iter().position(|b| b == bone);
    let on_hands = |bone: &str| hands.bone_names.iter().position(|b| b == bone);
    let mut laid: Vec<Option<Laid>> = (0..body.bones.len()).map(|_| None).collect();
    for side in ["le", "ri"] {
        for (bone, follows, [near, far], [near_to, far_to]) in stretches(side) {
            let Some(index) = on_body(&bone) else {
                continue;
            };
            let follows = on_hands(&follows)?;
            let (near, far) = (
                place(body.bones.get(on_body(&near)?)?),
                place(body.bones.get(on_body(&far)?)?),
            );
            let (near_to, far_to) = (
                place(hands.bones.get(on_hands(&near_to)?)?),
                place(hands.bones.get(on_hands(&far_to)?)?),
            );
            let length = near.1.distance(far.1);
            let stretch = near_to.1.distance(far_to.1) / length.max(0.01);
            let finger = bone.ends_with(['1', '2', '3']);
            let forearm = bone.contains("elbow") || bone.contains("wristtwist");
            // The wrist is turned another way on each: the forearm takes it up
            // along its length.
            let turn = if forearm {
                let twist = (near_to.0.inverse() * far_to.0) * (near.0.inverse() * far.0).inverse();
                let twist = if twist.w < 0.0 { -twist } else { twist };
                2.0 * twist.x.atan2(twist.w)
            } else {
                0.0
            };
            // A finger's last joint has its own place, and the length of the
            // one before.
            let (from, to) = if finger {
                (place(&body.bones[index]), place(&hands.bones[follows]))
            } else {
                (near, near_to)
            };
            laid[index] = Some(Laid {
                follows: u16::try_from(follows).ok()?,
                from,
                to,
                stretch,
                length: if forearm { length } else { 0.0 },
                turn,
            });
        }
    }

    let share = |vertex: usize| -> f32 {
        let skin = &body.vert_skin[vertex];
        (0..4)
            .filter(|&i| {
                laid.get(usize::from(skin.bones[i]))
                    .is_some_and(Option::is_some)
            })
            .map(|i| skin.weights[i])
            .sum()
    };
    let mut out = hands.clone();
    out.name = name.to_owned();
    if let Some(pose) = out.pose.as_mut() {
        pose.name = name.to_owned();
    }
    for list in [&mut out.positions, &mut out.normals] {
        list.clear();
    }
    out.colors.clear();
    out.uvs.clear();
    out.indices.clear();
    out.surface_materials.clear();
    out.surface_vertex_ranges.clear();
    out.surface_index_ranges.clear();
    out.surface_part_bits.clear();
    out.surface_deformed.clear();
    out.surface_vert_list_count.clear();
    out.vert_skin.clear();
    out.packed_vertices.clear();
    (out.rigid_verts, out.blend_verts) = (0, 0);

    let mut kept = Vec::new();
    for surface in body.surfaces_for_lod(0) {
        let (index_at, index_count) = body.surface_index_ranges[surface];
        // The surface's vertices that an arm's triangle uses, in their new
        // order.
        let mut new_at = std::collections::HashMap::new();
        let base = out.positions.len();
        let start = out.indices.len();
        let mut bits = [0u32; 6];
        for triangle in body.indices[index_at..index_at + index_count].chunks_exact(3) {
            if triangle.iter().any(|&v| share(v as usize) < HELD) {
                continue;
            }
            for &vertex in triangle {
                let at = *new_at.entry(vertex).or_insert_with(|| {
                    let vertex = vertex as usize;
                    let at = out.positions.len();
                    let p = Vec3::from_array(body.positions[vertex]);
                    let mut skin = body.vert_skin[vertex];
                    let (mut point, mut normal, mut whole) = (Vec3::ZERO, Vec3::ZERO, 0.0f32);
                    let mut tangent = Vec3::ZERO;
                    let mut packed = body.packed_vertices[vertex];
                    let word =
                        |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap());
                    let tangent_was = Vec3::from_array(crate::unpack_unit_vec(word(28)));
                    let most = (0..4)
                        .filter(|&i| {
                            laid.get(usize::from(skin.bones[i]))
                                .is_some_and(Option::is_some)
                        })
                        .max_by(|a, b| skin.weights[*a].total_cmp(&skin.weights[*b]))
                        .unwrap_or(0);
                    let fallback = laid[usize::from(skin.bones[most])]
                        .as_ref()
                        .map_or(0, |l| l.follows);
                    for i in 0..4 {
                        if skin.weights[i] <= 0.0 {
                            skin.bones[i] = fallback;
                            continue;
                        }
                        let Some(Some(bone)) = laid.get(usize::from(skin.bones[i])) else {
                            // The chest's share goes where the most of it does.
                            skin.bones[i] = fallback;
                            continue;
                        };
                        let (to, turned) = bone.point(p);
                        point += to * skin.weights[i];
                        normal += turned * Vec3::from_array(body.normals[vertex]) * skin.weights[i];
                        tangent += turned * tangent_was * skin.weights[i];
                        whole += skin.weights[i];
                        skin.bones[i] = bone.follows;
                    }
                    let point = (point / whole.max(0.001)).to_array();
                    let normal = normal.normalize_or(Vec3::Z).to_array();
                    for (i, axis) in point.iter().enumerate() {
                        packed[i * 4..i * 4 + 4].copy_from_slice(&axis.to_le_bytes());
                    }
                    packed[24..28].copy_from_slice(&pack_unit_vec(normal).to_le_bytes());
                    packed[28..32].copy_from_slice(
                        &pack_unit_vec(tangent.normalize_or(Vec3::X).to_array()).to_le_bytes(),
                    );
                    for (bone, weight) in skin.bones.iter().zip(skin.weights) {
                        if weight > 0.0 {
                            bits[usize::from(bone >> 5)] |= 0x8000_0000 >> (bone & 31);
                        }
                    }
                    out.positions.push(point);
                    out.normals.push(normal);
                    out.colors.push(body.colors[vertex]);
                    out.uvs.push(body.uvs[vertex]);
                    out.packed_vertices.push(packed);
                    out.vert_skin.push(skin);
                    at as u32
                });
                out.indices.push(at);
            }
        }
        if out.indices.len() == start {
            continue;
        }
        kept.push(surface);
        out.blend_verts += out.positions.len() - base;
        out.surface_materials.push(body.surface_materials[surface]);
        out.surface_vertex_ranges
            .push((base, out.positions.len() - base));
        out.surface_index_ranges
            .push((start, out.indices.len() - start));
        out.surface_part_bits.push(bits);
        out.surface_deformed.push(Some(true));
        out.surface_vert_list_count.push(Some(0));
    }
    if kept.is_empty() {
        return None;
    }
    out.lod_surf_span = [(0, u16::try_from(kept.len()).ok()?), (0, 0), (0, 0), (0, 0)];
    out.lod_part_bits = None;
    out.lod_smc = None;
    Some((out, kept))
}

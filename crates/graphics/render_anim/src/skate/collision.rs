use bevy::prelude::*;
use std::collections::HashSet;

pub fn to_skate(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, -p.y) * 0.0254
}
pub fn from_skate(p: Vec3) -> Vec3 {
    Vec3::new(p.x, -p.z, p.y) / 0.0254
}
pub fn basis() -> Mat4 {
    Mat4::from_cols(Vec4::X, Vec4::Z, -Vec4::Y, Vec4::W)
}

pub struct World {
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// Grind rails, each a polyline of two or more points.
    pub rails: Vec<Vec<[f32; 3]>>,
}

/// Use collision, not visible triangles: invisible player clips and solid props
/// must remain solid when the local character changes movement controller.
pub fn extract(clip: &assets::ClipCollision) -> World {
    let started = std::time::Instant::now();
    let out = triangles(clip);
    let gathered = started.elapsed();
    let (found, census) = super::rails::find(&out);
    diag::info!(
        World,
        "skate rails: {} walkable edges, {} lips, {} runs, {} rails; {} tris gathered in {}ms, rails in {}ms",
        census.candidates,
        census.lips,
        census.runs,
        census.rails,
        out.len(),
        gathered.as_millis(),
        (started.elapsed() - gathered).as_millis(),
    );
    let rails = found
        .into_iter()
        .map(|rail| rail.into_iter().map(|p| to_skate(p).to_array()).collect())
        .collect();
    World {
        triangles: out
            .into_iter()
            .map(|p| p.map(|v| to_skate(v).to_array()))
            .collect(),
        rails,
    }
}

/// What stops a player: solid and player clip.
pub const PLAYER_CONTENTS: u32 = 0x10001;
/// What only vehicles run into: Cliffhanger's last jump has no other ground.
pub const VEHICLE_CLIP: u32 = 0x200;

/// The map's solid collision as counterclockwise triangles in IW4 units:
/// the clip mesh, the world brushes and the static models, once each.
pub fn triangles(clip: &assets::ClipCollision) -> Vec<[Vec3; 3]> {
    triangles_of(clip, PLAYER_CONTENTS)
}

/// [`triangles`], of everything with any of `contents`.
pub fn triangles_of(clip: &assets::ClipCollision, contents: u32) -> Vec<[Vec3; 3]> {
    let mut out = Vec::<[Vec3; 3]>::new();
    let mut push = |p: [Vec3; 3]| {
        if p.iter().all(|v| v.is_finite())
            && (p[1] - p[0]).cross(p[2] - p[0]).length_squared() > 0.001
        {
            out.push(p);
        }
    };
    let mesh = &clip.mesh;
    let mut visited = HashSet::new();
    for part in &mesh.partitions {
        for tri in
            part.first_tri.max(0) as usize..part.first_tri.max(0) as usize + part.tri_count as usize
        {
            if !visited.insert(tri)
                || mesh.tri_content_flags.get(tri).copied().unwrap_or(1) as u32 & contents == 0
            {
                continue;
            }
            let Some(indices) = mesh.tri_indices.get(tri * 3..tri * 3 + 3) else {
                continue;
            };
            let base = part.first_vert_segment as usize * 1024;
            if let (Some(a), Some(b), Some(c)) = (
                mesh.verts.get(base + indices[0] as usize),
                mesh.verts.get(base + indices[1] as usize),
                mesh.verts.get(base + indices[2] as usize),
            ) {
                // IW4 traces clockwise faces; Skate uses counterclockwise faces.
                push([
                    Vec3::from_array(*a),
                    Vec3::from_array(*c),
                    Vec3::from_array(*b),
                ]);
            }
        }
    }
    // Brush-model brushes sit in their model's space, not the world's: only
    // brushes a leaf holds are world geometry.
    let leaf_brushes: HashSet<usize> = clip
        .leaves
        .iter()
        .flat_map(|leaf| {
            let first = leaf.first_brush as usize;
            clip.leafbrushes
                .get(first..first + usize::from(leaf.num_brushes))
                .unwrap_or(&[])
        })
        .map(|&brush| usize::from(brush))
        .collect();
    for (index, brush) in clip.brushes.iter().enumerate() {
        if brush.contents as u32 & contents == 0
            || (!clip.leaves.is_empty() && !leaf_brushes.contains(&index))
        {
            continue;
        }
        for face in brush_faces(&brush.planes) {
            for i in 1..face.len() - 1 {
                push([face[0], face[i], face[i + 1]]);
            }
        }
    }
    for placed in &clip.static_models {
        let model = &placed.model;
        let inverse = Mat3::from_cols_array_2d(&model.inv_scaled_axis);
        if inverse.determinant().abs() < 1e-10 {
            continue;
        }
        let axis = inverse.inverse();
        for surf in &model.coll.surfs {
            if surf.contents as u32 & contents == 0 {
                continue;
            }
            for t in &surf.tris {
                let n = Vec3::from_slice(&t.plane[..3]);
                let m = Mat3::from_cols(
                    n,
                    Vec3::from_slice(&t.svec[..3]),
                    Vec3::from_slice(&t.tvec[..3]),
                )
                .transpose();
                if m.determinant().abs() < 1e-12 {
                    continue;
                }
                let inv = m.inverse();
                let p = |s, tv| {
                    axis * (inv * Vec3::new(t.plane[3], t.svec[3] + s, t.tvec[3] + tv))
                        + Vec3::from_array(model.origin)
                };
                let mut pts = [p(0., 0.), p(1., 0.), p(0., 1.)];
                if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(axis * n) < 0. {
                    pts.swap(1, 2);
                }
                push(pts);
            }
        }
    }
    let mut seen = HashSet::new();
    out.retain(|p| {
        let mut k = p.map(|v| v.to_array().map(|x| (x * 8.).round() as i32));
        k.sort();
        seen.insert(k)
    });
    out
}

fn brush_faces(planes: &[[f32; 4]]) -> Vec<Vec<Vec3>> {
    let mut points = Vec::<Vec3>::new();
    for a in 0..planes.len() {
        for b in a + 1..planes.len() {
            for c in b + 1..planes.len() {
                let m = Mat3::from_cols(
                    Vec3::from_slice(&planes[a][..3]),
                    Vec3::from_slice(&planes[b][..3]),
                    Vec3::from_slice(&planes[c][..3]),
                )
                .transpose();
                if m.determinant().abs() < 1e-6 {
                    continue;
                }
                let p = m.inverse() * Vec3::new(planes[a][3], planes[b][3], planes[c][3]);
                if p.is_finite()
                    && planes
                        .iter()
                        .all(|v| Vec3::from_slice(&v[..3]).dot(p) <= v[3] + 0.05)
                    && points.iter().all(|v| v.distance_squared(p) > 0.01)
                {
                    points.push(p);
                }
            }
        }
    }
    planes
        .iter()
        .filter_map(|plane| {
            let n = Vec3::from_slice(&plane[..3]);
            let mut face: Vec<_> = points
                .iter()
                .copied()
                .filter(|p| (n.dot(*p) - plane[3]).abs() < 0.1)
                .collect();
            if face.len() < 3 {
                return None;
            }
            let center = face.iter().copied().sum::<Vec3>() / face.len() as f32;
            let x = n.normalize().any_orthonormal_vector();
            let y = n.cross(x).normalize();
            face.sort_by(|a, b| {
                let a = *a - center;
                let b = *b - center;
                a.dot(y)
                    .atan2(a.dot(x))
                    .total_cmp(&b.dot(y).atan2(b.dot(x)))
            });
            Some(face)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cube_collision_has_outward_faces_and_roundtrips_units() {
        let faces = brush_faces(&[
            [1., 0., 0., 16.],
            [-1., 0., 0., 16.],
            [0., 1., 0., 16.],
            [0., -1., 0., 16.],
            [0., 0., 1., 16.],
            [0., 0., -1., 16.],
        ]);
        assert_eq!(faces.len(), 6);
        for f in faces {
            assert_eq!(f.len(), 4);
            assert!((f[1] - f[0]).cross(f[2] - f[0]).dot(f[0]) > 0.);
        }
        let p = Vec3::new(1234., -456., 72.);
        assert!(from_skate(to_skate(p)).distance(p) < 0.001);
    }
}

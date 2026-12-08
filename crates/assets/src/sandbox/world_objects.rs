//! A retail copy's world geometry as objects. The host's world is one baked
//! soup of triangles with no objects in it, so objects are found from what
//! is drawn: a click finds the face under it, and the object is the faces of
//! the same material connected to it (a pipe, a sign, the walls of a shed),
//! the solid brushes they lie on, the other faces on those brushes (trim),
//! and the collision mesh along them (pipes and other curved patches).
//! Decals and stains painted on an object come with it, and a click on one
//! takes what it is painted on. Faces of one material spreading over
//! [`GROUND_SPAN`] both ways (ground, cliffs) make no object: they still
//! hide what is behind them from a click.
//!
//! An object is named by its seed face (`geo_<face>_<faces>`), so the map
//! file keeps only that and the edit: the grouping is worked out again the
//! same way when built, and the edit hides it, or moves, turns and sizes
//! it about its centre.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bevy::math::{Quat, Vec3};

use asset_world::{ClipCollision, WorldDraw};

use super::host_models::{rotation_of, HostModel};
use super::layout::{HostModelEdit, HostModelKind};
use super::piece::{brush_bounds, drawn_surfaces, Pasted};

const CONTENTS_SOLID: u32 = 0x1;
/// Faces of one material spreading wider than this both ways across are
/// ground; nothing grows longer than [`MAX_SPAN`] or past [`MAX_FACES`].
pub const GROUND_SPAN: f32 = 2048.0;
pub const MAX_SPAN: f32 = 8192.0;
const MAX_FACES: usize = 80_000;
/// A decal lies on a face when all its corners are this close to it.
const ON_DECAL: f32 = 2.0;
/// A face lies on a brush when its centre is this close to the brush's box,
/// or all its corners are within [`NEAR_BRUSH`] of it.
const ON_BRUSH: f32 = 1.0;
/// How far a face may lie off its brush when none is closer.
const OFF_BRUSH: f32 = 12.0;
const NEAR_BRUSH: f32 = 6.0;
/// A collision mesh triangle goes with an object when its centre is this
/// close to one of the object's faces.
const ON_FACE: f32 = 8.0;
/// Corners this close are one (1/8 unit).
const WELD: f32 = 8.0;
/// A piece wider than this is cut along a grid this size: what is selected
/// is the part clicked, and G takes in the next parts.
const CHUNK: f32 = 1024.0;
/// A triangle this narrow for its length is a wire or cable: wires make
/// pieces of their own and join nothing else.
const THIN: f32 = 3.0;
const THIN_LENGTH: f32 = 48.0;
const REACH: f32 = 16384.0;

type Tri = [[f32; 3]; 3];
type Aabb = ([f32; 3], [f32; 3]);

/// One host brush, as far as objects need it.
#[derive(Clone, Debug)]
pub struct WorldBrush {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub contents: u32,
    /// Lies inside a map model's box: that model's collision, which goes
    /// with the model, not with any world object.
    pub model: bool,
}

/// One world object: its faces (drawn triangles, by id), its brushes (by
/// place in the host's list) and its box.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub faces: Vec<u32>,
    pub brushes: Vec<usize>,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// The host's drawn triangles and brushes, kept with the match for the
/// editor and used again by the build.
#[derive(Debug, Default)]
pub struct WorldGeometry {
    pub faces: Vec<Tri>,
    pub material: Vec<u32>,
    /// The materials' names, by `material`.
    pub material_names: Vec<String>,
    pub brushes: Vec<WorldBrush>,
    bvh: Bvh,
    /// (material, welded corner) and a face touching it, sorted.
    corners: Vec<((u32, [i32; 3]), u32)>,
}

/// Shared, and equal only to itself (comparing every face would be slow).
#[derive(Clone, Debug)]
pub struct WorldRef(pub Arc<WorldGeometry>);

impl PartialEq for WorldRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn weld(p: [f32; 3]) -> [i32; 3] {
    p.map(|v| (v * WELD).round() as i32)
}

fn centre(t: &Tri) -> [f32; 3] {
    [0, 1, 2].map(|a| (t[0][a] + t[1][a] + t[2][a]) / 3.0)
}

fn within(p: [f32; 3], (lo, hi): &Aabb, pad: f32) -> bool {
    (0..3).all(|a| p[a] >= lo[a] - pad && p[a] <= hi[a] + pad)
}

fn grow(b: &mut Aabb, p: [f32; 3]) {
    for a in 0..3 {
        b.0[a] = b.0[a].min(p[a]);
        b.1[a] = b.1[a].max(p[a]);
    }
}

const EMPTY: Aabb = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);

impl WorldGeometry {
    /// The host's drawn faces (as pieces paste them) and brushes; brushes
    /// inside one of `model_boxes` belong to that model.
    pub fn build(host: &WorldDraw, clip: Option<&ClipCollision>, model_boxes: &[Aabb]) -> Self {
        let mut faces = Vec::new();
        let mut material = Vec::new();
        for d in drawn_surfaces(host) {
            for tri in host.packed_indices[d.indices.clone()].as_chunks::<3>().0 {
                let corner = |i| host.positions.get(i as usize).copied().unwrap_or([0.0; 3]);
                faces.push(tri.map(corner));
                material.push(d.material as u32);
            }
        }
        let brushes = clip.map_or_else(Vec::new, |clip| {
            clip.brushes
                .iter()
                .map(|b| {
                    let (lo, hi) = brush_bounds(b).unwrap_or(([f32::NAN; 3], [f32::NAN; 3]));
                    let model = model_boxes.iter().any(|m| (0..3).all(|a| lo[a] >= m.0[a] && hi[a] <= m.1[a]));
                    WorldBrush { lo, hi, contents: b.contents, model }
                })
                .collect()
        });
        Self::from_parts(faces, material, brushes)
    }

    fn from_parts(faces: Vec<Tri>, material: Vec<u32>, brushes: Vec<WorldBrush>) -> Self {
        let mut corners: Vec<((u32, [i32; 3]), u32)> = Vec::with_capacity(faces.len() * 3);
        for (i, tri) in faces.iter().enumerate() {
            for p in tri {
                corners.push(((material[i], weld(*p)), i as u32));
            }
        }
        corners.sort_unstable();
        corners.dedup();
        let bvh = Bvh::build(&faces);
        Self { faces, material, material_names: Vec::new(), brushes, bvh, corners }
    }

    /// A face's material name.
    pub fn material_name(&self, face: u32) -> &str {
        self.material
            .get(face as usize)
            .and_then(|&m| self.material_names.get(m as usize))
            .map_or("", String::as_str)
    }

    /// The first face of a material named like `want` that makes an object.
    pub fn find(&self, want: &str, after: u32) -> Option<u32> {
        let matching: Vec<u32> = (0..self.material_names.len() as u32)
            .filter(|&m| self.material_names[m as usize].contains(want))
            .collect();
        (after..self.faces.len() as u32)
            .chain(0..after)
            .find(|&f| matching.contains(&self.material[f as usize]))
    }

    /// The nearest face the ray meets, skipping `skip`.
    pub fn ray(&self, eye: Vec3, dir: Vec3, skip: &dyn Fn(u32) -> bool) -> Option<(u32, f32)> {
        self.bvh.ray(&self.faces, eye, dir, skip)
    }

    /// The ray against some faces only.
    pub fn ray_faces(&self, faces: &[u32], eye: Vec3, dir: Vec3) -> Option<f32> {
        faces.iter().filter_map(|&f| ray_tri(&self.faces[f as usize], eye, dir)).min_by(f32::total_cmp)
    }

    /// The faces of the same material connected to `seed`, or, when they
    /// run on too far (ground, roads), `Err` with the ones seen.
    /// Whether faces are a wire (every one long and very narrow).
    pub fn is_wire(&self, faces: &[u32]) -> bool {
        !faces.is_empty() && faces.iter().all(|&f| (f as usize) < self.faces.len() && self.thin(f))
    }

    /// Whether a face is a wire's: long and very narrow.
    fn thin(&self, f: u32) -> bool {
        let t = &self.faces[f as usize];
        let (a, b, c) = (Vec3::from_array(t[0]), Vec3::from_array(t[1]), Vec3::from_array(t[2]));
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let area2 = (b - a).cross(c - a).length();
        longest > THIN_LENGTH && area2 / longest < THIN
    }

    fn connected(&self, seed: u32) -> Result<(Vec<u32>, Aabb), Vec<u32>> {
        let (faces, bounds) = self.connected_whole(seed)?;
        let span = (0..3).map(|a| bounds.1[a] - bounds.0[a]).fold(0.0f32, f32::max);
        if span <= CHUNK {
            return Ok((faces, bounds));
        }
        // A big piece: its part in the clicked face's grid cell, connected
        // within that cell.
        let cell = |f: u32| centre(&self.faces[f as usize]).map(|v| (v / CHUNK).floor() as i32);
        let home = cell(seed);
        let member: HashSet<u32> = faces.iter().copied().filter(|&f| cell(f) == home).collect();
        let material = self.material[seed as usize];
        let mut seen: HashSet<u32> = HashSet::from([seed]);
        let mut queue = VecDeque::from([seed]);
        let mut part = EMPTY;
        while let Some(f) = queue.pop_front() {
            for p in &self.faces[f as usize] {
                grow(&mut part, *p);
                let key = (material, weld(*p));
                let start = self.corners.partition_point(|(k, _)| *k < key);
                for &(k, other) in &self.corners[start..] {
                    if k != key {
                        break;
                    }
                    if member.contains(&other) && seen.insert(other) {
                        queue.push_back(other);
                    }
                }
            }
        }
        let mut faces: Vec<u32> = seen.into_iter().collect();
        faces.sort_unstable();
        Ok((faces, part))
    }

    fn connected_whole(&self, seed: u32) -> Result<(Vec<u32>, Aabb), Vec<u32>> {
        let material = self.material[seed as usize];
        let wire = self.thin(seed);
        let mut seen: HashSet<u32> = HashSet::from([seed]);
        let mut queue = VecDeque::from([seed]);
        let mut bounds = EMPTY;
        while let Some(f) = queue.pop_front() {
            for p in &self.faces[f as usize] {
                grow(&mut bounds, *p);
            }
            let span = |a: usize| bounds.1[a] - bounds.0[a];
            if (span(0) > GROUND_SPAN && span(1) > GROUND_SPAN) || (0..3).any(|a| span(a) > MAX_SPAN) || seen.len() > MAX_FACES {
                return Err(seen.into_iter().collect());
            }
            for p in &self.faces[f as usize] {
                let key = (material, weld(*p));
                let start = self.corners.partition_point(|(k, _)| *k < key);
                for &(k, other) in &self.corners[start..] {
                    if k != key {
                        break;
                    }
                    if self.thin(other) == wire && seen.insert(other) {
                        queue.push_back(other);
                    }
                }
            }
        }
        let mut faces: Vec<u32> = seen.into_iter().collect();
        faces.sort_unstable();
        if self.is_ground(&faces, &bounds) {
            return Err(faces);
        }
        Ok((faces, bounds))
    }

    /// Faces that are ground: mostly facing up, and either of a ground
    /// material (dirt, sand, rock…) or wide both ways.
    fn is_ground(&self, faces: &[u32], bounds: &Aabb) -> bool {
        let (mut up, mut all) = (0.0f32, 0.0f32);
        for &f in faces {
            let t = &self.faces[f as usize];
            let (a, b, c) = (Vec3::from_array(t[0]), Vec3::from_array(t[1]), Vec3::from_array(t[2]));
            let n = (b - a).cross(c - a);
            let area = n.length();
            all += area;
            if area > 0.0 && (n.z / area).abs() > 0.7 {
                up += area;
            }
        }
        if all <= 0.0 || up / all < 0.7 {
            return false;
        }
        let wide = |w: f32| bounds.1[0] - bounds.0[0] > w && bounds.1[1] - bounds.0[1] > w;
        let name = self.material_name(faces[0]);
        let terrain = ["dirt", "sand", "grass", "rock", "ground", "mud", "gravel", "snow", "pebble", "asphalt", "road"]
            .iter()
            .any(|k| name.contains(k));
        (terrain && wide(256.0)) || wide(1536.0)
    }

    /// Faces touching some faces (a corner within a unit of theirs), of any
    /// material: where the next pieces along start.
    pub fn touching(&self, faces: &[u32]) -> Vec<u32> {
        let own: HashSet<u32> = faces.iter().copied().collect();
        let mut out: HashSet<u32> = HashSet::new();
        for &f in faces {
            for p in &self.faces[f as usize] {
                self.near(Vec3::from_array(*p), 1.0, &mut |g| {
                    if !own.contains(&g) {
                        out.insert(g);
                    }
                });
            }
        }
        let mut out: Vec<u32> = out.into_iter().collect();
        out.sort_unstable();
        out
    }

    /// A decal or stain material, painted over other faces.
    pub fn is_decal(&self, face: u32) -> bool {
        let name = self.material_name(face);
        ["_dec", "decal", "stain", "grime", "_burn"].iter().any(|k| name.contains(k))
    }

    /// Faces near a point: each one within `r` of it.
    fn near(&self, p: Vec3, r: f32, visit: &mut dyn FnMut(u32)) {
        let b = (p.to_array().map(|v| v - r), p.to_array().map(|v| v + r));
        self.bvh.query(&b, &mut |f| {
            if tri_distance(&self.faces[f as usize], p) <= r {
                visit(f);
            }
        });
    }

    /// What a click on a face means: a decal's face stands for the face it
    /// is painted on.
    fn base_of(&self, face: u32) -> u32 {
        if !self.is_decal(face) {
            return face;
        }
        let c = Vec3::from_array(centre(&self.faces[face as usize]));
        let mut best: Option<(u32, f32)> = None;
        self.near(c, ON_DECAL * 2.0, &mut |f| {
            if !self.is_decal(f) {
                let d = tri_distance(&self.faces[f as usize], c);
                if best.is_none_or(|b| d < b.1) {
                    best = Some((f, d));
                }
            }
        });
        best.map_or(face, |b| b.0)
    }

    /// The object grown from a face, or `Err` with faces known to make no
    /// object (they run on too far).
    pub fn object(&self, seed: u32) -> Result<Object, Vec<u32>> {
        if seed as usize >= self.faces.len() {
            return Err(Vec::new());
        }
        let (mut faces, comp) = self.connected(self.base_of(seed)).map_err(|mut seen| {
            seen.push(seed);
            seen
        })?;
        let centres: Vec<[f32; 3]> = faces.iter().map(|&f| centre(&self.faces[f as usize])).collect();
        // The solid brushes these faces lie on, inside their box but for one
        // way at most (a wall under a top of another material: yes; the
        // floor under a wall, out both ways: no).
        let lying_on = |on: f32, near: f32| -> Vec<usize> {
            self.brushes
                .iter()
                .enumerate()
                .filter(|(_, b)| {
                    let out = (0..3).filter(|&a| b.lo[a] < comp.0[a] - near || b.hi[a] > comp.1[a] + near).count();
                    b.contents & CONTENTS_SOLID != 0
                        && !b.model
                        && b.lo[0].is_finite()
                        && out <= 1
                        && (0..3).all(|a| b.hi[a] - b.lo[a] <= GROUND_SPAN)
                        && centres.iter().any(|c| within(*c, &(b.lo, b.hi), on))
                })
                .map(|(i, _)| i)
                .collect()
        };
        // A face drawn a little off its collision (a facade before its
        // wall's brush, as some games build them): look a little further.
        let mut brushes = lying_on(ON_BRUSH, NEAR_BRUSH);
        if brushes.is_empty() {
            brushes = lying_on(OFF_BRUSH, OFF_BRUSH + NEAR_BRUSH);
        }
        // Other faces on those brushes (trim, other sides) come along.
        let mut bounds = comp;
        for &i in &brushes {
            grow(&mut bounds, self.brushes[i].lo);
            grow(&mut bounds, self.brushes[i].hi);
        }
        let comp = bounds;
        let mut taken: HashSet<u32> = faces.iter().copied().collect();
        for &i in &brushes {
            let b = &self.brushes[i];
            let near = (b.lo.map(|v| v - NEAR_BRUSH), b.hi.map(|v| v + NEAR_BRUSH));
            self.bvh.query(&near, &mut |f| {
                let tri = &self.faces[f as usize];
                let on = within(centre(tri), &(b.lo, b.hi), ON_BRUSH) || tri.iter().all(|p| within(*p, &(b.lo, b.hi), NEAR_BRUSH));
                if on && tri.iter().all(|p| within(*p, &comp, NEAR_BRUSH)) && taken.insert(f) {
                    faces.push(f);
                }
            });
            grow(&mut bounds, b.lo);
            grow(&mut bounds, b.hi);
        }
        // Decals painted on its faces.
        let own: HashSet<u32> = taken.clone();
        let mut decals = Vec::new();
        self.bvh.query(&(comp.0.map(|v| v - ON_DECAL), comp.1.map(|v| v + ON_DECAL)), &mut |f| {
            if taken.contains(&f) || !self.is_decal(f) {
                return;
            }
            let on = self.faces[f as usize].iter().all(|p| {
                let mut hit = false;
                self.near(Vec3::from_array(*p), ON_DECAL, &mut |g| hit |= own.contains(&g));
                hit
            });
            if on {
                decals.push(f);
            }
        });
        for f in decals {
            if taken.insert(f) {
                faces.push(f);
            }
        }
        faces.sort_unstable();
        for &f in &faces {
            for p in &self.faces[f as usize] {
                grow(&mut bounds, *p);
            }
        }
        Ok(Object { faces, brushes, lo: bounds.0, hi: bounds.1 })
    }

    /// The object as a map model the editor can select and edit.
    pub fn model(&self, seed: u32) -> Result<(HostModel, Object), Vec<u32>> {
        let object = self.object(seed)?;
        let centre = [0, 1, 2].map(|a| ((object.lo[a] + object.hi[a]) * 0.5).round());
        let model = HostModel {
            kind: HostModelKind::World,
            index: seed as usize,
            model: name(seed, object.faces.len()),
            origin: centre,
            angles: [0.0; 3],
            scale: 1.0,
            mins: [0, 1, 2].map(|a| object.lo[a] - centre[a]),
            maxs: [0, 1, 2].map(|a| object.hi[a] - centre[a]),
        };
        Ok((model, object))
    }
}

/// What an edit calls an object: its seed face and size, so an edit made
/// against another version of the map is skipped.
pub fn name(seed: u32, faces: usize) -> String {
    format!("geo_{seed}_{faces}")
}

/// The ray against a triangle, either side: how far.
fn ray_tri(t: &Tri, eye: Vec3, dir: Vec3) -> Option<f32> {
    let (a, b, c) = (Vec3::from_array(t[0]), Vec3::from_array(t[1]), Vec3::from_array(t[2]));
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = eye - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-3 && t < REACH).then_some(t)
}

/// How far a point is from a triangle.
fn tri_distance(t: &Tri, p: Vec3) -> f32 {
    let (a, b, c) = (Vec3::from_array(t[0]), Vec3::from_array(t[1]), Vec3::from_array(t[2]));
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (p - (a + ab * (d1 / (d1 - d3)))).length();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (p - (a + ac * (d2 / (d2 - d6)))).length();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return (p - (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))))).length();
    }
    let denom = 1.0 / (va + vb + vc);
    (p - (a + ab * (vb * denom) + ac * (vc * denom))).length()
}

/// A bounding volume tree over faces, for rays and box queries.
#[derive(Debug, Default)]
struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

#[derive(Debug)]
struct Node {
    bounds: Aabb,
    /// Leaf: `order[start..start + count]`; inner: children at `start` and
    /// `start + 1`, with `count` 0.
    start: u32,
    count: u32,
}

const LEAF: usize = 8;

impl Bvh {
    fn build(faces: &[Tri]) -> Self {
        let mut order: Vec<u32> = (0..faces.len() as u32).collect();
        let centres: Vec<[f32; 3]> = faces.iter().map(centre).collect();
        let mut nodes = vec![Node { bounds: EMPTY, start: 0, count: 0 }];
        // (node, range) still to split.
        let mut work = vec![(0usize, 0usize, order.len())];
        while let Some((node, start, end)) = work.pop() {
            let mut bounds = EMPTY;
            let mut spread = EMPTY;
            for &f in &order[start..end] {
                for p in &faces[f as usize] {
                    grow(&mut bounds, *p);
                }
                grow(&mut spread, centres[f as usize]);
            }
            nodes[node].bounds = bounds;
            if end - start <= LEAF {
                nodes[node].start = start as u32;
                nodes[node].count = (end - start) as u32;
                continue;
            }
            let axis = (0..3)
                .max_by(|&a, &b| (spread.1[a] - spread.0[a]).total_cmp(&(spread.1[b] - spread.0[b])))
                .unwrap_or(0);
            let mid = (start + end) / 2;
            order[start..end]
                .select_nth_unstable_by(mid - start, |&x, &y| centres[x as usize][axis].total_cmp(&centres[y as usize][axis]));
            let left = nodes.len();
            nodes.push(Node { bounds: EMPTY, start: 0, count: 0 });
            nodes.push(Node { bounds: EMPTY, start: 0, count: 0 });
            nodes[node].start = left as u32;
            nodes[node].count = 0;
            work.push((left, start, mid));
            work.push((left + 1, mid, end));
        }
        Self { nodes, order }
    }

    fn box_ray(b: &Aabb, eye: Vec3, inv: Vec3, best: f32) -> bool {
        let (mut near, mut far) = (0.0f32, best);
        for a in 0..3 {
            let (mut t0, mut t1) = ((b.0[a] - eye[a]) * inv[a], (b.1[a] - eye[a]) * inv[a]);
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            // A ray along a slab's plane gives NaN: keep it.
            if t0.is_nan() || t1.is_nan() {
                continue;
            }
            near = near.max(t0);
            far = far.min(t1);
            if near > far {
                return false;
            }
        }
        true
    }

    fn ray(&self, faces: &[Tri], eye: Vec3, dir: Vec3, skip: &dyn Fn(u32) -> bool) -> Option<(u32, f32)> {
        if faces.is_empty() {
            return None;
        }
        let inv = Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        let mut best: Option<(u32, f32)> = None;
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if !Self::box_ray(&node.bounds, eye, inv, best.map_or(REACH, |b| b.1)) {
                continue;
            }
            if node.count == 0 {
                stack.push(node.start as usize);
                stack.push(node.start as usize + 1);
                continue;
            }
            for &f in &self.order[node.start as usize..(node.start + node.count) as usize] {
                if skip(f) {
                    continue;
                }
                if let Some(t) = ray_tri(&faces[f as usize], eye, dir)
                    && best.is_none_or(|b| t < b.1)
                {
                    best = Some((f, t));
                }
            }
        }
        best
    }

    fn query(&self, b: &Aabb, visit: &mut dyn FnMut(u32)) {
        if self.order.is_empty() {
            return;
        }
        let overlaps = |n: &Aabb| (0..3).all(|a| n.0[a] <= b.1[a] && b.0[a] <= n.1[a]);
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if !overlaps(&node.bounds) {
                continue;
            }
            if node.count == 0 {
                stack.push(node.start as usize);
                stack.push(node.start as usize + 1);
            } else {
                for &f in &self.order[node.start as usize..(node.start + node.count) as usize] {
                    visit(f);
                }
            }
        }
    }
}

/// How an edited object moves: `x' = to + scale * turn * (x - from)`.
pub(crate) struct Motion {
    pub(crate) hidden: bool,
    from: Vec3,
    to: Vec3,
    turn: Quat,
    scale: f32,
}

impl Motion {
    pub(crate) fn point(&self, p: [f32; 3]) -> [f32; 3] {
        (self.to + self.turn * (Vec3::from_array(p) - self.from) * self.scale).to_array()
    }

    pub(crate) fn turns(&self) -> bool {
        self.turn.angle_between(Quat::IDENTITY) > 1e-5
    }

    pub(crate) fn direction(&self, v: [f32; 3]) -> [f32; 3] {
        (self.turn * Vec3::from_array(v)).to_array()
    }

    /// A brush plane (`n·x = d`) carried along.
    pub(crate) fn plane(&self, p: [f32; 4]) -> [f32; 4] {
        let n = Vec3::new(p[0], p[1], p[2]);
        let turned = self.turn * n;
        let d = self.scale * (p[3] - n.dot(self.from)) + turned.dot(self.to);
        [turned.x, turned.y, turned.z, d]
    }
}

/// One edited object while its edit is applied.
struct Edited {
    object: Object,
    motion: Motion,
}

/// A map file's world object edits, ready to apply: which object (and so
/// which motion) holds each face, brush and collision mesh triangle. A face
/// or brush goes with the first object holding it.
pub(crate) struct Edits<'w> {
    world: &'w WorldGeometry,
    objects: Vec<Edited>,
    face_owner: HashMap<u32, usize>,
    brush_owner: HashMap<usize, usize>,
}

impl<'w> Edits<'w> {
    pub(crate) fn new(world: &'w WorldGeometry, edits: &[HostModelEdit]) -> Option<Self> {
        let mut objects: Vec<Edited> = Vec::new();
        for edit in edits.iter().filter(|e| e.kind == HostModelKind::World) {
            let Ok((model, object)) = world.model(edit.index as u32) else { continue };
            if model.model != edit.model {
                diag::warn!(World, "map edits: world edit `{}` no longer matches the map (now `{}`); skipped", edit.model, model.model);
                continue;
            }
            let motion = Motion {
                hidden: edit.hidden,
                from: Vec3::from_array(model.origin),
                to: Vec3::from_array(edit.origin.unwrap_or(model.origin)),
                turn: rotation_of(edit.angles.unwrap_or([0.0; 3])),
                scale: edit.scale.unwrap_or(1.0),
            };
            objects.push(Edited { object, motion });
        }
        if objects.is_empty() {
            return None;
        }
        let mut face_owner: HashMap<u32, usize> = HashMap::new();
        let mut brush_owner: HashMap<usize, usize> = HashMap::new();
        for (k, o) in objects.iter().enumerate() {
            for &f in &o.object.faces {
                face_owner.entry(f).or_insert(k);
            }
            for &b in &o.object.brushes {
                brush_owner.entry(b).or_insert(k);
            }
        }
        Some(Self { world, objects, face_owner, brush_owner })
    }

    pub(crate) fn face(&self, id: u32) -> Option<&Motion> {
        self.face_owner.get(&id).map(|&k| &self.objects[k].motion)
    }

    pub(crate) fn brush(&self, host: usize) -> Option<&Motion> {
        self.brush_owner.get(&host).map(|&k| &self.objects[k].motion)
    }

    /// A collision mesh triangle (curved patches, terrain) along an
    /// object's faces.
    pub(crate) fn mesh(&self, tri: &Tri) -> Option<&Motion> {
        let c = Vec3::from_array(centre(tri));
        let mut owner: Option<usize> = None;
        self.world.near(c, ON_FACE, &mut |f| {
            if let Some(&k) = self.face_owner.get(&f) {
                let o = &self.objects[k].object;
                if owner.is_none_or(|o2| k < o2) && tri.iter().all(|p| within(*p, &(o.lo, o.hi), 2.0)) {
                    owner = Some(k);
                }
            }
        });
        owner.map(|k| &self.objects[k].motion)
    }
}

/// The map file's edits to world objects, applied to the pasted world: the
/// objects' faces, brushes and collision mesh are dropped, or moved.
pub(crate) fn apply(world: &WorldGeometry, edits: &[HostModelEdit], pasted: &mut Pasted) {
    let Some(edits) = Edits::new(world, edits) else { return };

    // Brushes.
    let (mut dropped, mut moved_brushes) = (0usize, 0usize);
    let mut brushes = Vec::with_capacity(pasted.brushes.len());
    let hosts = std::mem::take(&mut pasted.brush_host);
    let host_of = |k: usize| hosts.get(k).copied().unwrap_or(u32::MAX) as usize;
    for (k, brush) in std::mem::take(&mut pasted.brushes).into_iter().enumerate() {
        let Some(motion) = edits.brush(host_of(k)) else {
            brushes.push(brush);
            continue;
        };
        if motion.hidden {
            dropped += 1;
            continue;
        }
        let mut brush = brush;
        for plane in &mut brush.planes {
            *plane = motion.plane(*plane);
        }
        brushes.push(brush);
        moved_brushes += 1;
    }
    pasted.brushes = brushes;

    // Collision mesh.
    let (mut mesh_dropped, mut mesh_moved) = (0usize, 0usize);
    let mut tris = Vec::with_capacity(pasted.tris.len());
    for (tri, contents, flags) in std::mem::take(&mut pasted.tris) {
        match edits.mesh(&tri) {
            None => tris.push((tri, contents, flags)),
            Some(m) if m.hidden => mesh_dropped += 1,
            Some(m) => {
                tris.push((tri.map(|p| m.point(p)), contents, flags));
                mesh_moved += 1;
            }
        }
    }
    pasted.tris = tris;

    // Drawn faces.
    let (mut gone, mut moved_faces) = (0usize, 0usize);
    for surface in &mut pasted.surfaces {
        if surface.host_tris.len() * 3 != surface.indices.len() {
            continue;
        }
        let mut indices = Vec::with_capacity(surface.indices.len());
        let mut host_tris = Vec::with_capacity(surface.host_tris.len());
        let mut added: Vec<super::piece::PastedVertex> = Vec::new();
        let base = surface.vertices.len();
        for (tri, &id) in surface.indices.as_chunks::<3>().0.iter().zip(&surface.host_tris) {
            let Some(motion) = edits.face(id) else {
                indices.extend_from_slice(tri);
                host_tris.push(id);
                continue;
            };
            if motion.hidden {
                gone += 1;
                continue;
            }
            if base + added.len() + 3 > usize::from(u16::MAX) {
                // No room for the moved copy: it stays where it was.
                indices.extend_from_slice(tri);
                host_tris.push(id);
                continue;
            }
            for &i in tri {
                let mut v = surface.vertices[i as usize];
                v.position = motion.point(v.position);
                for (a, value) in v.position.iter().enumerate() {
                    v.retail[a * 4..a * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
                if motion.turns() {
                    v.normal = motion.direction(v.normal);
                    let t = motion.direction([v.tangent[0], v.tangent[1], v.tangent[2]]);
                    v.tangent = [t[0], t[1], t[2], v.tangent[3]];
                    v.retail[36..40].copy_from_slice(&super::world::pack_unit_vec(v.normal).to_le_bytes());
                    v.retail[40..44].copy_from_slice(&super::world::pack_unit_vec(t).to_le_bytes());
                }
                indices.push((base + added.len()) as u32);
                added.push(v);
            }
            host_tris.push(id);
            moved_faces += 1;
        }
        surface.vertices.extend(added);
        surface.indices = indices;
        surface.host_tris = host_tris;
    }
    pasted.surfaces.retain(|s| !s.indices.is_empty());
    diag::info!(
        World,
        "sandbox: world object edits: dropped {gone} faces, {dropped} brushes, {mesh_dropped} mesh triangles; moved {moved_faces} faces, {moved_brushes} brushes, {mesh_moved} mesh triangles"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(lo: [f32; 2], hi: [f32; 2], z: f32) -> [Tri; 2] {
        let p = |x: f32, y: f32| [x, y, z];
        [[p(lo[0], lo[1]), p(hi[0], lo[1]), p(hi[0], hi[1])], [p(lo[0], lo[1]), p(hi[0], hi[1]), p(lo[0], hi[1])]]
    }

    fn geometry(faces: Vec<(Tri, u32)>, brushes: Vec<WorldBrush>) -> WorldGeometry {
        let material: Vec<u32> = faces.iter().map(|f| f.1).collect();
        let faces: Vec<Tri> = faces.into_iter().map(|f| f.0).collect();
        WorldGeometry::from_parts(faces, material, brushes)
    }

    #[test]
    fn objects_are_connected_faces_of_one_material() {
        let mut faces = Vec::new();
        // Ground: one material spreading far both ways.
        for i in 0..12 {
            for j in 0..12 {
                let (x, y) = (i as f32 * 256.0, j as f32 * 256.0);
                for t in quad([x, y], [x + 256.0, y + 256.0], 0.0) {
                    faces.push((t, 1));
                }
            }
        }
        let ground = faces.len() as u32;
        // A sign above it, a crate top of another material, a long pipe
        // run (long one way only) and a stain painted on the sign.
        for t in quad([0.0, 0.0], [64.0, 32.0], 100.0) {
            faces.push((t, 2));
        }
        for t in quad([500.0, 0.0], [540.0, 40.0], 40.0) {
            faces.push((t, 3));
        }
        for k in 0..20 {
            let x = k as f32 * 256.0;
            for t in quad([x, 600.0], [x + 256.0, 616.0], 200.0) {
                faces.push((t, 4));
            }
        }
        let stain = faces.len() as u32;
        for t in quad([10.0, 10.0], [20.0, 20.0], 100.5) {
            faces.push((t, 5));
        }
        let mut world = geometry(faces, Vec::new());
        world.material_names = ["", "dirt", "sign", "crate", "pipe", "me_oil_dec"].map(String::from).to_vec();
        assert!(world.object(0).is_err(), "ground makes no object");
        let sign = world.object(ground).unwrap();
        assert_eq!(sign.faces, vec![ground, ground + 1, stain, stain + 1], "the stain comes with the sign");
        assert_eq!(world.object(stain).unwrap().faces, sign.faces, "a click on the stain takes the sign");
        let (model, _) = world.model(ground + 2).unwrap();
        assert_eq!(model.model, format!("geo_{}_2", ground + 2));
        assert_eq!(model.origin, [520.0, 20.0, 40.0]);
        // A long pipe is cut in grid-sized parts: the clicked one (its first
        // 1024 units, 4 quads), and the next part along touches it.
        let pipe = world.object(ground + 4).unwrap();
        assert_eq!(pipe.faces.len(), 8, "the part of a long pipe that was clicked");
        assert!(pipe.hi[0] <= 1024.0 + 1.0e-3);
        assert!(world.touching(&pipe.faces).iter().any(|&f| world.material[f as usize] == 4), "the next part touches it");

        // Looking down at the sign hits it before the ground.
        let (hit, t) = world.ray(Vec3::new(30.0, 25.0, 200.0), Vec3::NEG_Z, &|_| false).unwrap();
        assert!(hit == ground || hit == ground + 1);
        assert!((t - 100.0).abs() < 1e-3);
        let (under, _) = world.ray(Vec3::new(300.0, 10.0, 150.0), Vec3::NEG_Z, &|_| false).unwrap();
        assert!(under < ground);
    }

    #[test]
    fn a_wire_is_a_piece_of_its_own() {
        // A wall, and a wire of the same material meeting its corner.
        let mut faces: Vec<(Tri, u32)> = quad([0.0, 0.0], [64.0, 64.0], 0.0).into_iter().map(|t| (t, 1)).collect();
        let wire = faces.len() as u32;
        faces.push(([[64.0, 64.0, 0.0], [900.0, 64.0, 0.0], [900.0, 65.0, 0.0]], 1));
        let world = geometry(faces, Vec::new());
        assert_eq!(world.object(0).unwrap().faces, vec![0, 1]);
        assert_eq!(world.object(wire).unwrap().faces, vec![wire]);
    }

    #[test]
    fn brushes_under_faces_join_with_their_other_faces() {
        let wall = WorldBrush { lo: [0.0, 0.0, 0.0], hi: [8.0, 64.0, 64.0], contents: CONTENTS_SOLID, model: false };
        let mut faces = Vec::new();
        // Its top in one material, its front face in another.
        for t in quad([0.0, 0.0], [8.0, 64.0], 64.0) {
            faces.push((t, 1));
        }
        faces.push(([[0.0, 0.0, 0.0], [0.0, 64.0, 0.0], [0.0, 64.0, 64.0]], 2));
        let world = geometry(faces, vec![wall]);
        let object = world.object(0).unwrap();
        assert_eq!(object.brushes, vec![0]);
        assert_eq!(object.faces, vec![0, 1, 2]);
    }

    #[test]
    fn moved_planes_follow_the_motion() {
        let motion = Motion {
            hidden: false,
            from: Vec3::ZERO,
            to: Vec3::new(100.0, 0.0, 0.0),
            turn: rotation_of([0.0, 90.0, 0.0]),
            scale: 1.0,
        };
        let p = motion.plane([1.0, 0.0, 0.0, 8.0]);
        assert!((Vec3::new(p[0], p[1], p[2]) - Vec3::Y).length() < 1e-5);
        assert!((p[3] - 8.0).abs() < 1e-4);
        assert_eq!(motion.point([8.0, 0.0, 0.0]).map(f32::round), [100.0, 8.0, 0.0]);
        assert!((tri_distance(&[[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]], Vec3::new(2.0, 2.0, 5.0)) - 5.0).abs() < 1e-5);
    }
}

//! The viewport's geometry: projecting the world to the screen and back,
//! picking what is under the mouse, drawing outlines and boxes over the
//! scene, and the move / rotate / scale handles.

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, Pos2, Stroke};

/// Points nearer the eye than this are behind the view.
pub(crate) const NEAR: f32 = 4.0;
/// How far a pick ray reaches.
pub(crate) const REACH: f32 = 16384.0;

/// The camera as the renderer drew this frame, in window points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub eye: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub tan_h: f32,
    pub tan_v: f32,
    pub w: f32,
    pub h: f32,
}

impl View {
    pub(crate) fn new(camera: &Transform, fov_y: f32, aspect: f32, w: f32, h: f32) -> Self {
        let tan_v = (fov_y * 0.5).tan();
        let aspect = if aspect > 1e-3 { aspect } else { w / h.max(1.0) };
        Self {
            eye: camera.translation,
            fwd: *camera.forward(),
            right: *camera.right(),
            up: *camera.up(),
            tan_h: tan_v * aspect,
            tan_v,
            w,
            h,
        }
    }

    /// Depth along the view.
    pub(crate) fn depth(&self, p: Vec3) -> f32 {
        (p - self.eye).dot(self.fwd)
    }

    /// The screen point of a world point in front of the eye.
    pub(crate) fn project(&self, p: Vec3) -> Option<Pos2> {
        let d = p - self.eye;
        let z = d.dot(self.fwd);
        if z < NEAR {
            return None;
        }
        Some(self.project_at(d, z))
    }

    fn project_at(&self, d: Vec3, z: f32) -> Pos2 {
        Pos2::new(
            (d.dot(self.right) / (z * self.tan_h) + 1.0) * 0.5 * self.w,
            (1.0 - d.dot(self.up) / (z * self.tan_v)) * 0.5 * self.h,
        )
    }

    /// The world ray under a screen point.
    pub(crate) fn ray(&self, at: Pos2) -> Vec3 {
        let x = (at.x / self.w) * 2.0 - 1.0;
        let y = 1.0 - (at.y / self.h) * 2.0;
        (self.fwd + self.right * (x * self.tan_h) + self.up * (y * self.tan_v)).normalize()
    }

    /// World units per screen point at a point's depth.
    pub(crate) fn units_per_point(&self, p: Vec3) -> f32 {
        let z = self.depth(p).max(NEAR);
        2.0 * z * self.tan_v / self.h
    }

    /// A segment clipped at the near plane, in screen points.
    pub(crate) fn segment(&self, a: Vec3, b: Vec3) -> Option<(Pos2, Pos2)> {
        let (da, db) = (self.depth(a), self.depth(b));
        if da < NEAR && db < NEAR {
            return None;
        }
        let clip = |inside: Vec3, outside: Vec3, di: f32, dout: f32| {
            let t = (di - NEAR) / (di - dout);
            inside + (outside - inside) * t
        };
        let (a, b) = if da < NEAR {
            (clip(b, a, db, da), b)
        } else if db < NEAR {
            (a, clip(a, b, da, db))
        } else {
            (a, b)
        };
        Some((self.project_at(a - self.eye, self.depth(a)), self.project_at(b - self.eye, self.depth(b))))
    }
}

/// Lines and faces drawn over the scene this frame.
pub(crate) struct Canvas<'a> {
    pub view: View,
    pub painter: &'a egui::Painter,
}

impl Canvas<'_> {
    /// A label at a point in the world, when it is in front of the eye.
    pub(crate) fn text(&self, at: Vec3, text: &str, colour: Color32) {
        if let Some(p) = self.view.project(at) {
            self.painter.text(p, egui::Align2::CENTER_BOTTOM, text, egui::FontId::proportional(15.0), colour);
        }
    }

    pub(crate) fn line(&self, a: Vec3, b: Vec3, stroke: Stroke) {
        if let Some((a, b)) = self.view.segment(a, b) {
            self.painter.line_segment([a, b], stroke);
        }
    }

    /// A box's 12 edges, from its 8 corners (in [`corners`] order).
    pub(crate) fn edges(&self, c: &[Vec3; 8], stroke: Stroke) {
        for (a, b) in EDGES {
            self.line(c[a], c[b], stroke);
        }
    }

    /// A box's faces filled, when the whole face is in front of the eye.
    pub(crate) fn faces(&self, c: &[Vec3; 8], fill: Color32) {
        for face in FACES {
            let points: Option<Vec<Pos2>> = face.iter().map(|&i| self.view.project(c[i])).collect();
            if let Some(mut points) = points {
                // egui fills clockwise polygons (on screen, y down).
                let area: f32 = (0..points.len())
                    .map(|k| {
                        let (a, b) = (points[k], points[(k + 1) % points.len()]);
                        a.x * b.y - b.x * a.y
                    })
                    .sum();
                if area.abs() < 1.0 {
                    continue;
                }
                if area < 0.0 {
                    points.reverse();
                }
                self.painter.add(egui::Shape::convex_polygon(points, fill, Stroke::NONE));
            }
        }
    }
}

/// Corner `i` of a box: bit 0 is x, bit 1 is y, bit 2 is z (set = max).
pub(crate) fn box_corners(min: [f32; 3], max: [f32; 3]) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::new(
            if i & 1 != 0 { max[0] } else { min[0] },
            if i & 2 != 0 { max[1] } else { min[1] },
            if i & 4 != 0 { max[2] } else { min[2] },
        )
    })
}

/// A ramp's corners: the top face drops to the bottom on the low side.
pub(crate) fn ramp_corners(min: [f32; 3], max: [f32; 3], axis: usize, positive: bool) -> [Vec3; 8] {
    let mut c = box_corners(min, max);
    for (i, corner) in c.iter_mut().enumerate() {
        if i & 4 == 0 {
            continue;
        }
        let high_side = i & (1 << axis) != 0;
        if high_side != positive {
            corner.z = min[2];
        }
    }
    c
}

/// A turned and sized box (a prop's) as world corners.
pub(crate) fn oriented_corners(origin: Vec3, rotation: Quat, scale: f32, mins: [f32; 3], maxs: [f32; 3]) -> [Vec3; 8] {
    box_corners(mins, maxs).map(|c| origin + rotation * (c * scale))
}

const EDGES: [(usize, usize); 12] = [
    (0, 1), (2, 3), (4, 5), (6, 7),
    (0, 2), (1, 3), (4, 6), (5, 7),
    (0, 4), (1, 5), (2, 6), (3, 7),
];

const FACES: [[usize; 4]; 6] = [
    [0, 2, 3, 1], [4, 5, 7, 6],
    [0, 1, 5, 4], [2, 6, 7, 3],
    [0, 4, 6, 2], [1, 3, 7, 5],
];

/// Where along the ray it enters an axis-aligned box, and the outward axis
/// and sign of that face. `None` from inside or on a miss.
pub(crate) fn ray_box(eye: Vec3, dir: Vec3, min: [f32; 3], max: [f32; 3]) -> Option<(f32, usize, f32)> {
    let (mut near, mut far) = (0.0f32, REACH);
    let mut face = (2usize, 1.0f32);
    for axis in 0..3 {
        if dir[axis].abs() < 1e-8 {
            if eye[axis] < min[axis] || eye[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[axis];
        let (mut enter, mut leave) = ((min[axis] - eye[axis]) * inv, (max[axis] - eye[axis]) * inv);
        let mut sign = -1.0;
        if enter > leave {
            std::mem::swap(&mut enter, &mut leave);
            sign = 1.0;
        }
        if enter > near {
            near = enter;
            face = (axis, sign);
        }
        far = far.min(leave);
        if near > far {
            return None;
        }
    }
    (near > 0.0).then_some((near, face.0, face.1))
}

/// The ray against a turned box: the distance it enters.
pub(crate) fn ray_oriented(eye: Vec3, dir: Vec3, origin: Vec3, rotation: Quat, scale: f32, mins: [f32; 3], maxs: [f32; 3]) -> Option<f32> {
    let inv = rotation.inverse();
    let scale = scale.max(1e-3);
    let local_eye = inv * (eye - origin) / scale;
    let local_dir = inv * dir;
    ray_box(local_eye, local_dir, mins, maxs).map(|(t, _, _)| t * scale)
}

/// Distance from a point to a screen segment.
pub(crate) fn point_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 < 1e-6 { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
    (a + ab * t - p).length()
}

/// The parameter along an axis line (through `origin`) nearest the ray.
pub(crate) fn axis_param(origin: Vec3, axis: Vec3, eye: Vec3, dir: Vec3) -> Option<f32> {
    let w0 = origin - eye;
    let (a, b, c) = (axis.dot(axis), axis.dot(dir), dir.dot(dir));
    let (d, e) = (axis.dot(w0), dir.dot(w0));
    let denom = a * c - b * b;
    if denom.abs() < 1e-6 {
        return None;
    }
    Some((b * e - c * d) / denom)
}

/// Where the ray meets a plane.
pub(crate) fn ray_plane(eye: Vec3, dir: Vec3, point: Vec3, normal: Vec3) -> Option<Vec3> {
    let denom = dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (point - eye).dot(normal) / denom;
    (t > 0.0).then(|| eye + dir * t)
}

pub(crate) const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
pub(crate) const AXIS_COLOURS: [Color32; 3] = [
    Color32::from_rgb(235, 70, 70),
    Color32::from_rgb(110, 210, 70),
    Color32::from_rgb(70, 130, 245),
];
pub(crate) const HOVER: Color32 = Color32::from_rgb(255, 220, 60);

/// The transform tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Tool {
    Select,
    #[default]
    Move,
    Rotate,
    Scale,
}

/// One grabbable part of the handles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Handle {
    /// Along an axis.
    Axis(usize),
    /// In the plane across an axis (move only).
    Plane(usize),
    /// Turning about an axis.
    Ring(usize),
    /// A block side: axis and which end.
    Side(usize, bool),
    /// Every axis at once (scale).
    Uniform,
}

/// The handles' size in screen points.
const HANDLE_POINTS: f32 = 90.0;
const PICK_POINTS: f32 = 9.0;

pub(crate) struct Gizmo {
    pub pivot: Vec3,
    pub tool: Tool,
    /// The selection's box, for block side handles in Scale.
    pub bounds: Option<([f32; 3], [f32; 3])>,
}

impl Gizmo {
    fn length(&self, view: &View) -> f32 {
        view.units_per_point(self.pivot) * HANDLE_POINTS
    }

    fn ring_points(&self, view: &View, axis: usize) -> Vec<Vec3> {
        let r = self.length(view) * 0.85;
        let (u, v) = perpendicular(axis);
        (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                self.pivot + (u * a.cos() + v * a.sin()) * r
            })
            .collect()
    }

    fn side_points(&self) -> Vec<(Handle, Vec3)> {
        let Some((min, max)) = self.bounds else {
            return Vec::new();
        };
        let centre = Vec3::from_array(std::array::from_fn(|a| (min[a] + max[a]) * 0.5));
        let mut out = Vec::new();
        for axis in 0..3 {
            for high in [false, true] {
                let mut p = centre;
                p[axis] = if high { max[axis] } else { min[axis] };
                out.push((Handle::Side(axis, high), p));
            }
        }
        out
    }

    /// The handle under a screen point.
    pub(crate) fn hit(&self, view: &View, at: Pos2) -> Option<Handle> {
        let len = self.length(view);
        let mut best: Option<(f32, Handle)> = None;
        let mut consider = |d: f32, h: Handle| {
            if d < PICK_POINTS && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, h));
            }
        };
        match self.tool {
            Tool::Select => {}
            Tool::Move => {
                for (axis, dir) in AXES.iter().enumerate() {
                    if let Some((a, b)) = view.segment(self.pivot, self.pivot + *dir * len) {
                        consider(point_segment(at, a, b), Handle::Axis(axis));
                    }
                    let quad = self.plane_quad(view, axis);
                    if let Some(points) = quad
                        && inside_quad(at, &points)
                    {
                        consider(PICK_POINTS * 0.5, Handle::Plane(axis));
                    }
                }
            }
            Tool::Rotate => {
                for axis in 0..3 {
                    let ring = self.ring_points(view, axis);
                    for pair in ring.windows(2) {
                        if let Some((a, b)) = view.segment(pair[0], pair[1]) {
                            consider(point_segment(at, a, b), Handle::Ring(axis));
                        }
                    }
                }
            }
            Tool::Scale => {
                let sides = self.side_points();
                if sides.is_empty() {
                    for axis in 0..3 {
                        if let Some((a, b)) = view.segment(self.pivot, self.pivot + AXES[axis] * len) {
                            consider(point_segment(at, a, b), Handle::Uniform);
                        }
                    }
                } else {
                    for (handle, p) in sides {
                        if let Some(s) = view.project(p) {
                            consider((s - at).length() * 0.8, handle);
                        }
                    }
                }
            }
        }
        best.map(|(_, h)| h)
    }

    fn plane_quad(&self, view: &View, axis: usize) -> Option<[Pos2; 4]> {
        let len = self.length(view);
        let (u, v) = (AXES[(axis + 1) % 3], AXES[(axis + 2) % 3]);
        let (a, b) = (len * 0.25, len * 0.45);
        let p = |x: f32, y: f32| view.project(self.pivot + u * x + v * y);
        Some([p(a, a)?, p(b, a)?, p(b, b)?, p(a, b)?])
    }

    pub(crate) fn draw(&self, canvas: &Canvas<'_>, hover: Option<Handle>, active: Option<Handle>) {
        let view = &canvas.view;
        let len = self.length(view);
        let lit = |h: Handle, colour: Color32| {
            if active == Some(h) || (active.is_none() && hover == Some(h)) { HOVER } else { colour }
        };
        match self.tool {
            Tool::Select => {}
            Tool::Move => {
                for axis in 0..3 {
                    let colour = lit(Handle::Axis(axis), AXIS_COLOURS[axis]);
                    let tip = self.pivot + AXES[axis] * len;
                    canvas.line(self.pivot, tip, Stroke::new(3.0, colour));
                    if let (Some(base), Some(end)) = (view.project(self.pivot + AXES[axis] * len * 0.82), view.project(tip)) {
                        let dir = (end - base).normalized();
                        let side = egui::vec2(-dir.y, dir.x) * 6.0;
                        canvas.painter.add(egui::Shape::convex_polygon(
                            vec![end, base + side, base - side],
                            colour,
                            Stroke::NONE,
                        ));
                    }
                    if let Some(quad) = self.plane_quad(view, axis) {
                        let colour = lit(Handle::Plane(axis), AXIS_COLOURS[axis]);
                        canvas.painter.add(egui::Shape::convex_polygon(
                            quad.to_vec(),
                            colour.gamma_multiply(0.45),
                            Stroke::new(1.0, colour),
                        ));
                    }
                }
            }
            Tool::Rotate => {
                for axis in 0..3 {
                    let colour = lit(Handle::Ring(axis), AXIS_COLOURS[axis]);
                    let ring = self.ring_points(view, axis);
                    for pair in ring.windows(2) {
                        canvas.line(pair[0], pair[1], Stroke::new(2.5, colour));
                    }
                }
            }
            Tool::Scale => {
                let sides = self.side_points();
                if sides.is_empty() {
                    let colour = lit(Handle::Uniform, Color32::WHITE);
                    for axis in 0..3 {
                        let tip = self.pivot + AXES[axis] * len;
                        canvas.line(self.pivot, tip, Stroke::new(3.0, lit(Handle::Uniform, AXIS_COLOURS[axis])));
                        if let Some(s) = view.project(tip) {
                            canvas.painter.rect_filled(egui::Rect::from_center_size(s, egui::vec2(10.0, 10.0)), 1.0, colour);
                        }
                    }
                } else {
                    for (handle, p) in sides {
                        let Handle::Side(axis, _) = handle else { continue };
                        if let Some(s) = view.project(p) {
                            let colour = lit(handle, AXIS_COLOURS[axis]);
                            canvas.painter.rect_filled(egui::Rect::from_center_size(s, egui::vec2(11.0, 11.0)), 2.0, colour);
                            canvas.painter.rect_stroke(
                                egui::Rect::from_center_size(s, egui::vec2(11.0, 11.0)),
                                2.0,
                                Stroke::new(1.0, Color32::BLACK),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Two unit vectors across an axis.
pub(crate) fn perpendicular(axis: usize) -> (Vec3, Vec3) {
    (AXES[(axis + 1) % 3], AXES[(axis + 2) % 3])
}

fn inside_quad(p: Pos2, quad: &[Pos2; 4]) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let (a, b) = (quad[i], quad[(i + 1) % 4]);
        let cross = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// The angle (radians) of a point around an axis through the pivot.
pub(crate) fn angle_about(pivot: Vec3, axis: usize, point: Vec3) -> f32 {
    let (u, v) = perpendicular(axis);
    let d = point - pivot;
    d.dot(v).atan2(d.dot(u))
}

pub(crate) fn snap(v: f32, step: f32) -> f32 {
    if step <= 0.0 { v } else { (v / step).round() * step }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        let camera = Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::X, Vec3::Z);
        View::new(&camera, 90f32.to_radians(), 1.0, 200.0, 200.0)
    }

    #[test]
    fn projection_and_ray_agree() {
        let v = view();
        let p = Vec3::new(100.0, 20.0, -30.0);
        let s = v.project(p).expect("in front");
        let dir = v.ray(s);
        let back = dir * (p.length());
        assert!((back - p).length() < 0.5, "{back:?} vs {p:?}");
        assert!(v.project(Vec3::new(-10.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn ray_hits_the_near_face_and_turned_boxes() {
        let hit = ray_box(Vec3::ZERO, Vec3::X, [10.0, -1.0, -1.0], [20.0, 1.0, 1.0]);
        assert_eq!(hit, Some((10.0, 0, -1.0)));
        let turned = ray_oriented(
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(50.0, 0.0, 0.0),
            Quat::from_rotation_z(0.7),
            2.0,
            [-5.0; 3],
            [5.0; 3],
        );
        assert!(turned.is_some_and(|t| t > 30.0 && t < 50.0));
    }

    #[test]
    fn axis_param_finds_the_nearest_point() {
        let t = axis_param(Vec3::new(100.0, 0.0, 0.0), Vec3::Y, Vec3::ZERO, Vec3::new(1.0, 0.5, 0.0).normalize());
        assert!(t.is_some_and(|t| (t - 50.0).abs() < 0.01));
    }

    #[test]
    fn ramp_drops_the_low_side() {
        let c = ramp_corners([0.0; 3], [10.0; 3], 0, true);
        assert_eq!(c[4].z, 0.0); // x min top: low
        assert_eq!(c[5].z, 10.0); // x max top: high
    }
}

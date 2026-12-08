//! View → Collision: the map's collision brushes drawn over the scene, near
//! the camera, coloured by what they stop. Their faces are worked out from
//! the brush planes once per map, off the frame.

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, Pos2, Stroke};

use super::view::Canvas;

/// How far from the camera brushes are drawn.
const RANGE: f32 = 1400.0;
/// The most brushes drawn a frame (nearest first).
const MOST: usize = 2500;

const SOLID: u32 = 0x1;
const GLASS: u32 = 0x10;
const WATER: u32 = 0x20;
const MISSILE_CLIP: u32 = 0x80;
const CLIP_SHOT: u32 = 0x2000;
const PLAYER_CLIP: u32 = 0x10000;

pub(crate) struct Brush {
    contents: u32,
    centre: Vec3,
    radius: f32,
    faces: Vec<Vec<Vec3>>,
}

/// The faces of one map's brushes, built in the background.
#[derive(Default)]
pub(crate) struct CollisionView {
    /// Which brush set it is for (count, first plane).
    key: Option<(usize, [u32; 4])>,
    built: Arc<Mutex<Option<Vec<Brush>>>>,
}

fn key_of(brushes: &[sim::SimBrush]) -> (usize, [u32; 4]) {
    let first = brushes.first().and_then(|b| b.planes.first()).copied().unwrap_or_default();
    (brushes.len(), first.map(f32::to_bits))
}

impl CollisionView {
    /// Starts working out `brushes`' faces when they are a new set.
    pub(crate) fn refresh(&mut self, brushes: &[sim::SimBrush]) {
        let key = key_of(brushes);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.built = Arc::new(Mutex::new(None));
        let out = self.built.clone();
        let planes: Vec<(u32, Vec<[f32; 4]>)> = brushes.iter().map(|b| (b.contents, b.planes.clone())).collect();
        let _ = std::thread::Builder::new().name("editor collision view".into()).spawn(move || {
            let started = std::time::Instant::now();
            let built: Vec<Brush> = planes
                .into_iter()
                .filter_map(|(contents, planes)| {
                    let faces = brush_faces(&planes);
                    let points: Vec<Vec3> = faces.iter().flatten().copied().collect();
                    if points.is_empty() {
                        return None;
                    }
                    let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                    Some(Brush { contents, centre: (lo + hi) * 0.5, radius: (hi - lo).length() * 0.5, faces })
                })
                .collect();
            diag::info!(Console, "editor: collision view: {} brushes in {:.0}ms", built.len(), started.elapsed().as_secs_f32() * 1000.0);
            if let Ok(mut slot) = out.lock() {
                *slot = Some(built);
            }
        });
    }

    pub(crate) fn draw(&self, canvas: &Canvas, eye: Vec3) {
        let Ok(slot) = self.built.lock() else { return };
        let Some(brushes) = slot.as_ref() else {
            canvas.text(eye + canvas.view.fwd * 200.0, "Collision: working it out…", Color32::from_rgb(255, 200, 80));
            return;
        };
        let mut near: Vec<(f32, &Brush)> = brushes
            .iter()
            .filter_map(|b| {
                let d = b.centre.distance(eye) - b.radius;
                // Huge brushes (the ground, the sky box) only when close.
                (d < RANGE && b.radius < 6000.0).then_some((d, b))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MOST);
        // Far first, so near faces lie over them.
        for (_, brush) in near.iter().rev() {
            let colour = colour_of(brush.contents);
            let fill = colour.gamma_multiply(0.16);
            let edge = Stroke::new(1.0, colour.gamma_multiply(0.85));
            for face in &brush.faces {
                let points: Option<Vec<Pos2>> = face.iter().map(|&p| canvas.view.project(p)).collect();
                let Some(mut points) = points else { continue };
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
                points.push(points[0]);
                canvas.painter.add(egui::Shape::convex_polygon(points[..points.len() - 1].to_vec(), fill, Stroke::NONE));
                canvas.painter.add(egui::Shape::line(points, edge));
            }
        }
    }
}

/// Player clip magenta, shot clip orange, water blue, glass cyan, the rest
/// (solid) pale grey.
fn colour_of(contents: u32) -> Color32 {
    if contents & SOLID != 0 {
        Color32::from_rgb(210, 215, 225)
    } else if contents & PLAYER_CLIP != 0 {
        Color32::from_rgb(235, 80, 235)
    } else if contents & (CLIP_SHOT | MISSILE_CLIP) != 0 {
        Color32::from_rgb(255, 150, 50)
    } else if contents & WATER != 0 {
        Color32::from_rgb(60, 140, 255)
    } else if contents & GLASS != 0 {
        Color32::from_rgb(120, 230, 255)
    } else {
        Color32::from_rgb(170, 170, 170)
    }
}

/// A convex brush's faces from its planes (`n·p <= d` inside).
fn brush_faces(planes: &[[f32; 4]]) -> Vec<Vec<Vec3>> {
    if planes.len() > 64 {
        return Vec::new();
    }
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
                    && planes.iter().all(|v| Vec3::from_slice(&v[..3]).dot(p) <= v[3] + 0.05)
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
            let mut face: Vec<Vec3> = points.iter().copied().filter(|p| (n.dot(*p) - plane[3]).abs() < 0.1).collect();
            if face.len() < 3 {
                return None;
            }
            let centre = face.iter().copied().sum::<Vec3>() / face.len() as f32;
            let x = n.normalize().any_orthonormal_vector();
            let y = n.cross(x).normalize();
            face.sort_by(|a, b| {
                let (a, b) = (*a - centre, *b - centre);
                a.dot(y).atan2(a.dot(x)).total_cmp(&b.dot(y).atan2(b.dot(x)))
            });
            Some(face)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_brush_has_six_square_faces() {
        let planes = [
            [1.0, 0.0, 0.0, 10.0],
            [-1.0, 0.0, 0.0, 10.0],
            [0.0, 1.0, 0.0, 10.0],
            [0.0, -1.0, 0.0, 10.0],
            [0.0, 0.0, 1.0, 10.0],
            [0.0, 0.0, -1.0, 10.0],
        ];
        let faces = brush_faces(&planes);
        assert_eq!(faces.len(), 6);
        assert!(faces.iter().all(|f| f.len() == 4));
    }
}

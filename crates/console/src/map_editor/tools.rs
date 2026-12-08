//! Arranging the selection: align, distribute and mirror.

use bevy::prelude::*;

use assets::sandbox::layout::Block;
use assets::sandbox::SandboxPropCatalog;

use super::markers::Marker;
use super::{bounds_of, Editor, Sel};

/// Where along an axis pieces line up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Min,
    Middle,
    Max,
}

fn pick(lo: Vec3, hi: Vec3, axis: usize, edge: Edge) -> f32 {
    match edge {
        Edge::Min => lo[axis],
        Edge::Middle => (lo[axis] + hi[axis]) * 0.5,
        Edge::Max => hi[axis],
    }
}

/// A side name across an axis: `+x` and `-x` (or `top` and `bottom` for z).
fn flip_side(side: &str, axis: usize) -> String {
    let swap = match axis {
        0 => [("+x", "-x"), ("-x", "+x")],
        1 => [("+y", "-y"), ("-y", "+y")],
        _ => [("top", "bottom"), ("bottom", "top")],
    };
    swap.iter().find(|(from, _)| *from == side).map_or_else(|| side.to_owned(), |(_, to)| (*to).to_owned())
}

/// A block mirrored across `c` on an axis: its box, the way its ramp or
/// stairs rise, and its side looks.
pub(crate) fn mirror_block(b: &Block, axis: usize, c: f32) -> Block {
    let mut out = b.clone();
    out.min[axis] = 2.0 * c - b.max[axis];
    out.max[axis] = 2.0 * c - b.min[axis];
    if axis < 2
        && let Some(ramp) = &b.ramp
    {
        out.ramp = Some(flip_side(ramp.trim(), axis).replace("x", if axis == 0 { "x" } else { "y" }));
        // A bare "x" / "y" rises toward +.
        if ramp.trim() == ["x", "y"][axis] {
            out.ramp = Some(format!("-{}", ["x", "y"][axis]));
        }
    }
    out.sides = b.sides.iter().map(|(k, v)| (flip_side(k, axis), v.clone())).collect();
    out
}

/// A facing mirrored across an axis (degrees).
fn mirror_yaw(yaw: f32, axis: usize) -> f32 {
    match axis {
        0 => (180.0 - yaw).rem_euclid(360.0),
        1 => (-yaw).rem_euclid(360.0),
        _ => yaw,
    }
}

fn mirror_point(p: [f32; 3], axis: usize, c: f32) -> [f32; 3] {
    let mut p = p;
    p[axis] = 2.0 * c - p[axis];
    p
}

impl Editor {
    /// Moves one piece (no undo step of its own).
    fn shift_one(&mut self, sel: Sel, offset: Vec3) {
        let kept = std::mem::replace(&mut self.selection, vec![sel]);
        self.offset_selection(offset);
        self.selection = kept;
    }

    /// Lines the selected pieces up on an axis: their near sides, middles or
    /// far sides where the selection's is.
    pub(crate) fn align(&mut self, axis: usize, edge: Edge, catalog: Option<&SandboxPropCatalog>) {
        let Some((lo, hi)) = bounds_of(self, &self.selection, catalog) else { return };
        let target = pick(Vec3::from_array(lo), Vec3::from_array(hi), axis, edge);
        self.change();
        for sel in self.selection.clone() {
            let Some((a, b)) = bounds_of(self, &[sel], catalog) else { continue };
            let mut offset = Vec3::ZERO;
            offset[axis] = target - pick(Vec3::from_array(a), Vec3::from_array(b), axis, edge);
            self.shift_one(sel, offset);
        }
        self.grouping = false;
        self.status = format!("aligned on {}", ["X", "Y", "Z"][axis]);
    }

    /// Spaces the selected pieces' middles evenly between the first and the
    /// last along an axis.
    pub(crate) fn distribute(&mut self, axis: usize, catalog: Option<&SandboxPropCatalog>) {
        let mut items: Vec<(Sel, f32)> = self
            .selection
            .iter()
            .filter_map(|&sel| {
                let (a, b) = bounds_of(self, &[sel], catalog)?;
                Some((sel, (a[axis] + b[axis]) * 0.5))
            })
            .collect();
        if items.len() < 3 {
            self.status = "distribute needs 3 or more pieces".into();
            return;
        }
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (first, last) = (items[0].1, items[items.len() - 1].1);
        let step = (last - first) / (items.len() - 1) as f32;
        self.change();
        for (k, (sel, at)) in items.into_iter().enumerate() {
            let mut offset = Vec3::ZERO;
            offset[axis] = first + step * k as f32 - at;
            self.shift_one(sel, offset);
        }
        self.grouping = false;
        self.status = format!("distributed along {}", ["X", "Y", "Z"][axis]);
    }

    /// Flips the selection across its middle on an axis. Models keep their
    /// shape (they move and turn; a model can't be drawn mirrored).
    pub(crate) fn mirror(&mut self, axis: usize, catalog: Option<&SandboxPropCatalog>) {
        let Some((lo, hi)) = bounds_of(self, &self.selection, catalog) else { return };
        let c = (lo[axis] + hi[axis]) * 0.5;
        self.change();
        for sel in self.selection.clone() {
            match sel {
                Sel::Block(i) => {
                    if let Some(b) = self.blocks.get(i).cloned() {
                        self.blocks[i] = mirror_block(&b, axis, c);
                    }
                }
                Sel::Spawn(i) => {
                    if let Some(s) = self.spawns.get_mut(i) {
                        s.origin = mirror_point(s.origin, axis, c);
                        s.yaw = mirror_yaw(s.yaw, axis);
                    }
                }
                Sel::Marker(i) => {
                    if let Some(m) = self.markers.get_mut(i) {
                        match m {
                            Marker::Objective(o) => o.origin = mirror_point(o.origin, axis, c),
                            Marker::Pickup(p) => p.origin = mirror_point(p.origin, axis, c),
                            Marker::Light(l) => l.origin = mirror_point(l.origin, axis, c),
                            Marker::Effect(e) => e.origin = mirror_point(e.origin, axis, c),
                            Marker::Sound(snd) => snd.origin = mirror_point(snd.origin, axis, c),
                            Marker::Volume(v) => {
                                let (a, b) = (mirror_point(v.min, axis, c), mirror_point(v.max, axis, c));
                                v.min = std::array::from_fn(|k| a[k].min(b[k]));
                                v.max = std::array::from_fn(|k| a[k].max(b[k]));
                                if matches!(v.kind, assets::sandbox::layout::VolumeKind::Teleport | assets::sandbox::layout::VolumeKind::BotLink) {
                                    v.to = v.to.map(|t| mirror_point(t, axis, c));
                                }
                            }
                        }
                        let yaw = m.yaw();
                        m.set_yaw(mirror_yaw(yaw, axis));
                    }
                }
                Sel::Prop(id) => {
                    if let Some(mut p) = self.props.iter().find(|p| p.id == id).copied() {
                        p.origin = mirror_point(p.origin, axis, c);
                        p.angles[1] = mirror_yaw(p.angles[1], axis);
                        self.set_prop(p);
                    }
                }
                Sel::Host(i) if i < self.host.len() => {
                    let (origin, mut angles, scale) = self.host_pose(i);
                    angles[1] = mirror_yaw(angles[1], axis);
                    self.set_host_pose(i, mirror_point(origin, axis, c), angles, scale);
                }
                Sel::Host(_) => {}
            }
        }
        self.grouping = false;
        self.status = format!("mirrored across {}", ["X", "Y", "Z"][axis]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_ramp_rises_the_other_way_and_keeps_its_size() {
        let b = Block { min: [0.0, 0.0, 0.0], max: [100.0, 20.0, 10.0], ramp: Some("+x".into()), ..Default::default() };
        let m = mirror_block(&b, 0, 150.0);
        assert_eq!((m.min[0], m.max[0]), (200.0, 300.0));
        assert_eq!(m.ramp.as_deref(), Some("-x"));
        let bare = Block { ramp: Some("y".into()), ..b.clone() };
        assert_eq!(mirror_block(&bare, 1, 0.0).ramp.as_deref(), Some("-y"));
        assert_eq!(mirror_yaw(30.0, 0), 150.0);
    }
}

//! Built-in Xbox 360 and PS3 button icons, drawn from shapes, for when the
//! Kenney prompt pack is not installed: the X / square button, the d-pad
//! with one direction lit and the A / cross button, in the prompt order of
//! `frame::PROMPT_GLYPHS`.

pub(crate) const SIZE: u32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Xbox,
    PlayStation,
}

impl Family {
    /// The built-in look for a `frame::CONTROLLER_PROMPTS` style, if any.
    pub(crate) fn of(label: &str) -> Option<Self> {
        if label.starts_with("Xbox") {
            Some(Self::Xbox)
        } else if label.starts_with("PS") {
            Some(Self::PlayStation)
        } else {
            None
        }
    }
}

type Rgba = [f32; 4];

fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn circle(p: [f32; 2], c: [f32; 2], r: f32) -> f32 {
    len(p[0] - c[0], p[1] - c[1]) - r
}

/// Rounded box centred on `c` with half extents `h` and corner radius `r`.
fn rbox(p: [f32; 2], c: [f32; 2], h: [f32; 2], r: f32) -> f32 {
    let qx = (p[0] - c[0]).abs() - h[0] + r;
    let qy = (p[1] - c[1]).abs() - h[1] + r;
    len(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn capsule(p: [f32; 2], a: [f32; 2], b: [f32; 2], r: f32) -> f32 {
    let (px, py) = (p[0] - a[0], p[1] - a[1]);
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let t = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    len(px - bx * t, py - by * t) - r
}

/// Triangle pointing along `dir` from its base centre `c`.
fn arrow(p: [f32; 2], c: [f32; 2], dir: [f32; 2], size: f32) -> f32 {
    let tip = [c[0] + dir[0] * size, c[1] + dir[1] * size];
    let side = [-dir[1] * size, dir[0] * size];
    let corners = [
        tip,
        [c[0] + side[0], c[1] + side[1]],
        [c[0] - side[0], c[1] - side[1]],
    ];
    let centroid = [
        (corners[0][0] + corners[1][0] + corners[2][0]) / 3.0,
        (corners[0][1] + corners[1][1] + corners[2][1]) / 3.0,
    ];
    let mut d = f32::MIN;
    for i in 0..3 {
        let (a, b) = (corners[i], corners[(i + 1) % 3]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let n = len(ex, ey);
        let side = |q: [f32; 2]| ((q[0] - a[0]) * ey - (q[1] - a[1]) * ex) / n;
        // Each edge's distance is positive away from the centroid.
        let outward = if side(centroid) > 0.0 { -1.0 } else { 1.0 };
        d = d.max(side(p) * outward);
    }
    d
}

/// Unit direction of d-pad prompt `index` (1 up, 2 down, 3 left, 4 right).
fn direction(index: usize) -> [f32; 2] {
    match index {
        1 => [0.0, -1.0],
        2 => [0.0, 1.0],
        3 => [-1.0, 0.0],
        _ => [1.0, 0.0],
    }
}

fn layers(family: Family, index: usize, p: [f32; 2]) -> Vec<(f32, Rgba)> {
    let mut out = Vec::new();
    let backdrop = circle(p, [0.0, 0.0], 0.95);
    match (family, index) {
        (Family::Xbox, 0) => {
            out.push((backdrop, [0.08, 0.08, 0.08, 1.0]));
            let fill = circle(p, [0.0, 0.0], 0.84);
            out.push((fill, [0.16, 0.42, 0.86, 1.0]));
            let shine = circle(p, [0.0, -0.32], 0.58).max(fill);
            out.push((shine, [1.0, 1.0, 1.0, 0.18]));
            let x = capsule(p, [-0.3, -0.3], [0.3, 0.3], 0.1).min(capsule(
                p,
                [0.3, -0.3],
                [-0.3, 0.3],
                0.1,
            ));
            out.push((x, [1.0, 1.0, 1.0, 1.0]));
        }
        (Family::Xbox, 5) => {
            out.push((backdrop, [0.08, 0.08, 0.08, 1.0]));
            let fill = circle(p, [0.0, 0.0], 0.84);
            out.push((fill, [0.30, 0.66, 0.22, 1.0]));
            let shine = circle(p, [0.0, -0.32], 0.58).max(fill);
            out.push((shine, [1.0, 1.0, 1.0, 0.18]));
            let a = capsule(p, [-0.3, 0.36], [0.0, -0.36], 0.09)
                .min(capsule(p, [0.3, 0.36], [0.0, -0.36], 0.09))
                .min(capsule(p, [-0.16, 0.08], [0.16, 0.08], 0.08));
            out.push((a, [1.0, 1.0, 1.0, 1.0]));
        }
        (Family::PlayStation, 5) => {
            out.push((backdrop, [0.06, 0.06, 0.06, 1.0]));
            out.push((circle(p, [0.0, 0.0], 0.84), [0.17, 0.17, 0.18, 1.0]));
            let cross = capsule(p, [-0.32, -0.32], [0.32, 0.32], 0.08).min(capsule(
                p,
                [0.32, -0.32],
                [-0.32, 0.32],
                0.08,
            ));
            out.push((cross, [0.49, 0.65, 0.96, 1.0]));
        }
        (Family::PlayStation, 0) => {
            out.push((backdrop, [0.06, 0.06, 0.06, 1.0]));
            out.push((circle(p, [0.0, 0.0], 0.84), [0.17, 0.17, 0.18, 1.0]));
            let square = rbox(p, [0.0, 0.0], [0.36, 0.36], 0.05).abs() - 0.07;
            out.push((square, [0.93, 0.45, 0.76, 1.0]));
        }
        (Family::Xbox, _) => {
            // One connected cross, as on the 360 pad.
            let lit = direction(index);
            out.push((backdrop, [0.08, 0.08, 0.08, 0.92]));
            let cross = rbox(p, [0.0, 0.0], [0.66, 0.21], 0.07).min(rbox(
                p,
                [0.0, 0.0],
                [0.21, 0.66],
                0.07,
            ));
            out.push((cross, [0.52, 0.52, 0.54, 1.0]));
            let arm_c = [lit[0] * 0.42, lit[1] * 0.42];
            let arm_h = [
                if lit[0] != 0.0 { 0.24 } else { 0.21 },
                if lit[1] != 0.0 { 0.24 } else { 0.21 },
            ];
            out.push((rbox(p, arm_c, arm_h, 0.07), [1.0, 1.0, 1.0, 1.0]));
            let base = [lit[0] * 0.36, lit[1] * 0.36];
            out.push((arrow(p, base, lit, 0.14), [0.1, 0.1, 0.1, 1.0]));
        }
        (Family::PlayStation, _) => {
            // Four separate arrow keys, as on the PS3 pad.
            let lit = direction(index);
            out.push((backdrop, [0.06, 0.06, 0.06, 0.92]));
            for arm in 1..=4 {
                let dir = direction(arm);
                let c = [dir[0] * 0.5, dir[1] * 0.5];
                let h = [
                    if dir[0] != 0.0 { 0.26 } else { 0.17 },
                    if dir[1] != 0.0 { 0.26 } else { 0.17 },
                ];
                let colour = if dir == lit {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.42, 0.42, 0.44, 1.0]
                };
                out.push((rbox(p, c, h, 0.05), colour));
            }
            let base = [lit[0] * 0.42, lit[1] * 0.42];
            out.push((arrow(p, base, lit, 0.13), [0.1, 0.1, 0.1, 1.0]));
        }
    }
    out
}

/// RGBA pixels, `SIZE` square, of prompt `index` ([use/reload, d-pad up,
/// down, left, right, jump]).
pub(crate) fn draw(family: Family, index: usize) -> Vec<u8> {
    let half = SIZE as f32 * 0.5;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let p = [
                (x as f32 + 0.5 - half) / half,
                (y as f32 + 0.5 - half) / half,
            ];
            let mut out = [0.0f32; 4];
            for (d, colour) in layers(family, index, p) {
                // Distance in pixels gives a one-pixel antialiased edge.
                let a = (0.5 - d * half).clamp(0.0, 1.0) * colour[3];
                for c in 0..3 {
                    out[c] = colour[c] * a + out[c] * (1.0 - a);
                }
                out[3] = a + out[3] * (1.0 - a);
            }
            for c in 0..3 {
                let straight = if out[3] > 0.0 { out[c] / out[3] } else { 0.0 };
                rgba.push((straight.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            rgba.push((out[3].clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fill_their_centre_and_leave_corners_clear() {
        for family in [Family::Xbox, Family::PlayStation] {
            for index in 0..5 {
                let rgba = draw(family, index);
                let at = |x: u32, y: u32| rgba[((y * SIZE + x) * 4 + 3) as usize];
                assert_eq!(at(0, 0), 0, "{family:?} {index}");
                assert!(at(SIZE / 2, SIZE / 2) > 200, "{family:?} {index}");
            }
        }
    }
}

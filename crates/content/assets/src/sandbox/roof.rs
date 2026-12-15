//! The roof map: the loaded map's opaque world seen from straight above
//! (`render_frame::roof_map`), so ground snow settles only where the sky is
//! overhead or the spot is outdoors (porches, carports), not on floors
//! indoors.

use render_frame::roof_map::{NONE, RoofMap, SIZE};

use super::piece::drawn_surfaces;
use crate::session_load::PreparedMatch;

/// Space round the spawns the map covers, past the playable area.
const MARGIN: f32 = 2500.0;
/// Height over the highest spawn past which nothing counts.
const CEILING: f32 = 2500.0;
/// How far under a roof its floor can lie.
const STOREY: f32 = 600.0;

/// Builds the roof map of `prepared`'s world (none without spawns or a world).
pub fn build(prepared: &PreparedMatch) -> Option<RoofMap> {
    let draw = prepared.world.draw.as_ref()?;
    let spawns = &prepared.prepared_map.spawns;
    if spawns.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    // A skybox's lid not flagged as sky (mp_estate's, high over the whole
    // map) would roof every texel: nothing this far over the spawns is a roof.
    let ceiling = spawns.iter().map(|spawn| spawn.origin[2]).fold(f32::MIN, f32::max) + CEILING;
    for spawn in spawns {
        for a in 0..2 {
            lo[a] = lo[a].min(spawn.origin[a]);
            hi[a] = hi[a].max(spawn.origin[a]);
        }
    }
    let side = (hi[0] - lo[0]).max(hi[1] - lo[1]) + 2.0 * MARGIN;
    let texel = side / SIZE as f32;
    let centre = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
    let origin = [centre[0] - side * 0.5, centre[1] - side * 0.5];
    let mut top = vec![f32::MIN; SIZE * SIZE];
    let mut wall_foot = vec![f32::MAX; SIZE * SIZE];
    let mut tris = Vec::new();
    for d in drawn_surfaces(draw).into_iter().filter(|d| !d.trans) {
        for tri in draw.packed_indices[d.indices.clone()].as_chunks::<3>().0 {
            let p = tri.map(|i| draw.positions.get(i as usize).copied().unwrap_or([0.0; 3]));
            if p.iter().all(|v| v[2] > ceiling) {
                continue;
            }
            raster(&p, origin, texel, &mut top, None);
            mark_wall(&p, origin, texel, &mut wall_foot);
            tris.push(p);
        }
    }
    // The floor under each roof: the highest surface a storey or so below
    // it. A layer far under the whole map (mp_dome's) is no floor, and
    // would roof every texel.
    let mut low = vec![f32::MIN; SIZE * SIZE];
    for p in &tris {
        raster(p, origin, texel, &mut low, Some(&top));
    }
    for z in &mut low {
        if *z == f32::MIN {
            *z = f32::MAX;
        }
    }
    let top = open(&top);
    let encode = |z: f32| if z == f32::MIN { NONE } else { (z + 32768.0).ceil().clamp(1.0, 65535.0) as u16 };
    let heights = top.iter().map(|&z| encode(z)).collect();
    // A wall comes down well below the roof over it: a roof's fascia or a
    // beam overhead, steep and tall too, does not close a carport in.
    let wall: Vec<bool> = wall_foot
        .iter()
        .zip(&top)
        .map(|(&foot, &roof)| foot != f32::MAX && (roof == f32::MIN || foot < roof - 64.0))
        .collect();
    let inside = indoors(&top, &low, &wall);
    let snow = top
        .iter()
        .zip(&inside)
        .map(|(&z, &inside)| if inside { encode(z) } else { NONE })
        .collect();
    Some(RoofMap { origin, texel, heights, snow })
}

/// Over a texel, a roof 48+ above a floor (`low`, `f32::MAX` for none).
fn roofed(top: &[f32], low: &[f32], i: usize) -> bool {
    top[i] != f32::MIN && low[i] != f32::MAX && top[i] - low[i] > 48.0
}

/// Roofed texels closed in by walls: looking out along 8 directions, at most
/// one reaches open sky before a wall (through a doorway). A porch, carport or patio
/// roof is open on its sides and front, so the snow lies under it; a room,
/// a garage's back, a hall stays clear, and the edge falls at a wall or a
/// doorway rather than in texel steps across open paving.
fn indoors(top: &[f32], low: &[f32], wall: &[bool]) -> Vec<bool> {
    const REACH: i64 = 24;
    const DIRS: [(i64, i64); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
    let n = SIZE as i64;
    let mut out = vec![false; SIZE * SIZE];
    for y in 0..n {
        for x in 0..n {
            let i = (y * n + x) as usize;
            if !roofed(top, low, i) {
                continue;
            }
            let mut open = 0;
            for (dx, dy) in DIRS {
                // A ray that runs its whole reach under cover without a
                // wall is no room's (a wide canopy, a layered plain).
                let mut closed = false;
                for step in 1..=REACH {
                    let (sx, sy) = (x + dx * step, y + dy * step);
                    if !(0..n).contains(&sx) || !(0..n).contains(&sy) {
                        closed = true;
                        open += 1;
                        break;
                    }
                    let j = (sy * n + sx) as usize;
                    if wall[j] {
                        closed = true;
                        break;
                    }
                    if !roofed(top, low, j) {
                        closed = true;
                        open += 1;
                        break;
                    }
                }
                if !closed {
                    open += 1;
                }
            }
            out[i] = open <= 1;
        }
    }
    tidy(&mut out, |i| roofed(top, low, i), wall);
    out
}

/// Cleans the indoor mask: one-texel gaps inside rooms and the texels a
/// room's own walls stand in are filled (a strip of snow along a garage
/// wall), then indoor scraps under about 100 × 100 units
/// go (bare patches at the back of a carport).
fn tidy(inside: &mut [bool], roofed: impl Fn(usize) -> bool, wall: &[bool]) {
    const SMALLEST: usize = 36;
    let n = SIZE as i64;
    let neighbours = |i: usize| {
        let (x, y) = ((i % SIZE) as i64, (i / SIZE) as i64);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(move |(dx, dy)| (x + dx, y + dy))
            .filter(move |(sx, sy)| (0..n).contains(sx) && (0..n).contains(sy))
            .map(|(sx, sy)| (sy * n + sx) as usize)
    };
    let fill: Vec<usize> = (0..SIZE * SIZE)
        .filter(|&i| {
            !inside[i] && roofed(i) && neighbours(i).filter(|&j| inside[j]).count() >= if wall[i] { 1 } else { 3 }
        })
        .collect();
    for i in fill {
        inside[i] = true;
    }
    let mut seen = vec![false; SIZE * SIZE];
    for start in 0..SIZE * SIZE {
        if !inside[start] || seen[start] {
            continue;
        }
        let mut part = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < part.len() {
            for j in neighbours(part[k]) {
                if inside[j] && !seen[j] {
                    seen[j] = true;
                    part.push(j);
                }
            }
            k += 1;
        }
        if part.len() < SMALLEST {
            for i in part {
                inside[i] = false;
            }
        }
    }
}

/// Marks the texels a wall stands in, keeping its foot (lowest point): a
/// steep triangle 40+ units tall (curbs and steps are not walls), sampled
/// along its footprint.
fn mark_wall(p: &[[f32; 3]; 3], origin: [f32; 2], texel: f32, foot: &mut [f32]) {
    let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let nrm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
    if len < 1e-6 || (nrm[2] / len).abs() > 0.3 {
        return;
    }
    let (zmin, zmax) = p.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v[2]), b.max(v[2])));
    if zmax - zmin < 40.0 {
        return;
    }
    let span = [(0, 1), (1, 2), (2, 0)]
        .iter()
        .map(|&(a, b)| ((p[a][0] - p[b][0]).powi(2) + (p[a][1] - p[b][1]).powi(2)).sqrt())
        .fold(0.0f32, f32::max);
    let steps = ((span / (texel * 0.5)).ceil() as usize).clamp(1, 4096);
    for a in 0..=steps {
        for b in 0..=(steps - a) {
            let (u, v) = (a as f32 / steps as f32, b as f32 / steps as f32);
            let x = p[0][0] + u * (p[1][0] - p[0][0]) + v * (p[2][0] - p[0][0]);
            let y = p[0][1] + u * (p[1][1] - p[0][1]) + v * (p[2][1] - p[0][1]);
            let tx = ((x - origin[0]) / texel).floor();
            let ty = ((y - origin[1]) / texel).floor();
            if tx >= 0.0 && ty >= 0.0 && tx < SIZE as f32 && ty < SIZE as f32 {
                let slot = &mut foot[ty as usize * SIZE + tx as usize];
                *slot = slot.min(zmin);
            }
        }
    }
}

/// A grey opening (3×3 min, then 3×3 max): thin things overhead (wires,
/// branches, a sign) cover single texels and would keep snow off a lawn in
/// dots; a roof is many texels wide and keeps its height, edges and all.
fn open(top: &[f32]) -> Vec<f32> {
    let pass = |src: &[f32], pick: fn(f32, f32) -> f32| {
        let mut out = vec![0.0; SIZE * SIZE];
        for y in 0..SIZE {
            for x in 0..SIZE {
                let mut v = src[y * SIZE + x];
                for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if (0..SIZE as i64).contains(&nx) && (0..SIZE as i64).contains(&ny) {
                        v = pick(v, src[ny as usize * SIZE + nx as usize]);
                    }
                }
                out[y * SIZE + x] = v;
            }
        }
        out
    };
    pass(&pass(top, f32::min), f32::max)
}

/// The triangle's height at each texel centre it covers, kept where highest;
/// with `under`, only heights 48 to `STOREY` below that texel's `under`.
/// Walls (seen edge-on from above) cover no centre.
fn raster(p: &[[f32; 3]; 3], origin: [f32; 2], texel: f32, top: &mut [f32], under: Option<&[f32]>) {
    let to = |v: f32, o: f32| (v - o) / texel - 0.5;
    let xs = p.map(|v| to(v[0], origin[0]));
    let ys = p.map(|v| to(v[1], origin[1]));
    let x0 = xs.iter().copied().fold(f32::MAX, f32::min).ceil().max(0.0) as i64;
    let x1 = xs.iter().copied().fold(f32::MIN, f32::max).floor().min(SIZE as f32 - 1.0) as i64;
    let y0 = ys.iter().copied().fold(f32::MAX, f32::min).ceil().max(0.0) as i64;
    let y1 = ys.iter().copied().fold(f32::MIN, f32::max).floor().min(SIZE as f32 - 1.0) as i64;
    if x1 < x0 || y1 < y0 {
        return;
    }
    let (ax, ay) = (xs[0], ys[0]);
    let (v0x, v0y) = (xs[1] - ax, ys[1] - ay);
    let (v1x, v1y) = (xs[2] - ax, ys[2] - ay);
    let den = v0x * v1y - v1x * v0y;
    if den.abs() < 1e-6 {
        return;
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (px, py) = (x as f32 - ax, y as f32 - ay);
            let v = (px * v1y - v1x * py) / den;
            let w = (v0x * py - px * v0y) / den;
            let u = 1.0 - v - w;
            if u < -1e-4 || v < -1e-4 || w < -1e-4 {
                continue;
            }
            let z = u * p[0][2] + v * p[1][2] + w * p[2][2];
            let at = y as usize * SIZE + x as usize;
            if let Some(under) = under
                && !(under[at] - STOREY..under[at] - 48.0).contains(&z)
            {
                continue;
            }
            let slot = &mut top[at];
            if z > *slot {
                *slot = z;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_roof_covers_its_texels_and_a_wall_covers_none() {
        let mut top = vec![f32::MIN; SIZE * SIZE];
        let roof = [[0.0, 0.0, 100.0], [100.0, 0.0, 100.0], [0.0, 100.0, 100.0]];
        raster(&roof, [0.0, 0.0], 10.0, &mut top, None);
        assert_eq!(top[0], 100.0);
        assert_eq!(top[2 * SIZE + 2], 100.0);
        assert_eq!(top[9 * SIZE + 9], f32::MIN);
        let mut walls = vec![f32::MIN; SIZE * SIZE];
        let wall = [[0.0, 50.0, 0.0], [100.0, 50.0, 0.0], [0.0, 50.0, 200.0]];
        raster(&wall, [0.0, 0.0], 10.0, &mut walls, None);
        assert!(walls.iter().all(|&z| z == f32::MIN));
    }

    #[test]
    fn a_room_with_a_door_is_indoors_and_a_porch_is_not() {
        let at = |x: usize, y: usize| y * SIZE + x;
        let low = vec![-60.0; SIZE * SIZE];
        let mut top = vec![-60.0; SIZE * SIZE];
        let mut wall = vec![false; SIZE * SIZE];
        // A room: roofed 100..120 square, walled round, a 2-texel door.
        for y in 100..120 {
            for x in 100..120 {
                top[at(x, y)] = 60.0;
            }
        }
        for k in 99..121 {
            for (x, y) in [(k, 99), (k, 120), (99, k), (120, k)] {
                wall[at(x, y)] = true;
            }
        }
        wall[at(110, 120)] = false;
        wall[at(111, 120)] = false;
        // A porch: roofed 200..210 by 300..306, a wall on its back only.
        for y in 300..306 {
            for x in 200..210 {
                top[at(x, y)] = 60.0;
            }
        }
        for x in 199..211 {
            wall[at(x, 306)] = true;
        }
        let inside = indoors(&top, &low, &wall);
        assert!(inside[at(110, 110)]);
        assert!(inside[at(101, 101)]);
        assert!(!inside[at(205, 303)]);
        assert!(!inside[at(50, 50)]);
    }

    #[test]
    fn a_wire_over_a_lawn_is_no_roof_but_a_roof_keeps_its_edges() {
        let mut top = vec![-60.0; SIZE * SIZE];
        top[100 * SIZE + 100] = 80.0;
        for y in 200..210 {
            for x in 200..210 {
                top[y * SIZE + x] = 230.0;
            }
        }
        let top = open(&top);
        assert_eq!(top[100 * SIZE + 100], -60.0);
        assert_eq!(top[200 * SIZE + 200], 230.0);
        assert_eq!(top[209 * SIZE + 209], 230.0);
        assert_eq!(top[210 * SIZE + 210], -60.0);
    }
}

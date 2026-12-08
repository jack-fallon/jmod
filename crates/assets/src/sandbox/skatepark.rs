//! Skate 3 parks in a Sandbox map: a converted `.skate` map (the Skate
//! install's `maps/`, next to `IW4L_SKATE_ASSETS`) placed by the map's
//! `parks`. Its visible triangles are drawn in host materials picked by the
//! name the Skate material keeps from its retail definition
//! (`sur_Concrete_GL_ID_WallSlab_01_D`, `tex_sur_Foliage_…`), else by the
//! colour of its texture. What no host material can stand for (foliage,
//! fences, signs, crowds) is drawn in Skate's own texture ([`SkateImage`]).
//! Its collision (the retail RWCM clusters) becomes IW4 mesh collision,
//! which Skate mode reads back.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use skate_data::skate_map::SkateMap;

use super::layout::{Block, ParkPlacement};

/// One visible triangle, in IW4 units, wound so its normal faces out.
#[derive(Clone, Debug)]
pub struct ParkTri {
    pub points: [[f32; 3]; 3],
    pub normals: [[f32; 3]; 3],
    pub look: &'static str,
    /// The Skate texture coordinates in inches of texture (divide by a
    /// material's span for its repeats), when the Skate material's mapping
    /// has a usable scale; else the texture is projected along the face.
    pub texture_inches: Option<[[f32; 2]; 3]>,
    /// Drawn in this Skate texture (an index into [`ParkMesh::images`])
    /// instead of `look`, at its own coordinates (`texture_inches` holds
    /// them unscaled).
    pub image: Option<u32>,
}

/// A Skate texture the park draws itself.
#[derive(Clone, Debug)]
pub struct SkateImage {
    /// Unique among the Sandbox map's images: the park and the texture.
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Alpha-tested and seen from both sides (leaves, fences, signs).
    pub cutout: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ParkMesh {
    pub tris: Vec<ParkTri>,
    pub images: Vec<SkateImage>,
    /// Solid triangles, in IW4's order: front normal (v2 - v0) x (v1 - v0).
    pub collision: Vec<[[f32; 3]; 3]>,
    /// Ground level with the park's floor wherever nothing of the park is
    /// overhead (its own map left those parts void behind invisible walls).
    pub fill: Vec<Block>,
}

/// Industrial's tree crowns (and some far billboards) are big quads, each
/// mapped over one repeat of its texture and tilted every way, that the
/// conversion gave wall and ground materials: half such a quad larger than
/// this (m²) is a crown card. None of the parks has one.
const TREE_CARD_M2: f32 = 4.0;

/// A lone card larger than this (m²) is a leaf card: Industrial's trees
/// wear their tile's grass, stone and walls. None of the parks has one.
const LEAF_CARD_M2: f32 = 0.5;

/// A card is mapped over at least this much of its texture each way (some
/// crowns use half a texture, an atlas row).
const CARD_EXTENT: f32 = 0.4;

/// A card's centre farther than this (m) from anything solid floats: a
/// crown piece.
const FLOAT_M: f32 = 1.5;

/// A floating triangle mapping at least this much of its texture each way
/// is a crown piece.
const FLOAT_CARD_EXTENT: f32 = 0.3;

/// Solid triangles (Skate space) by 4 m cell, for distance queries.
struct SolidIndex<'a> {
    solid: &'a [[[f32; 3]; 3]],
    cells: HashMap<[i32; 3], Vec<u32>>,
}

impl<'a> SolidIndex<'a> {
    const CELL: f32 = 4.0;

    fn new(solid: &'a [[[f32; 3]; 3]]) -> Self {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, t) in solid.iter().enumerate() {
            let lo = Self::cell([0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k]) - FLOAT_M));
            let hi = Self::cell([0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k]) + FLOAT_M));
            // The catch-all floors beyond a map would fill thousands of cells.
            if (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1) > 4000 {
                continue;
            }
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        cells.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        Self { solid, cells }
    }

    fn cell(p: [f32; 3]) -> [i32; 3] {
        p.map(|c| (c / Self::CELL).floor() as i32)
    }

    /// Whether anything solid is within `distance` (at most [`FLOAT_M`]).
    fn near(&self, p: [f32; 3], distance: f32) -> bool {
        self.cells.get(&Self::cell(p)).is_some_and(|list| {
            list.iter()
                .any(|&i| point_triangle_distance(p, self.solid[i as usize]) < distance)
        })
    }
}

/// Columns (m) trees' trunks are found in; a crown card counts within one
/// column of a trunk's.
const CROWN_CELL: f32 = 4.0;

/// A sloped terrain triangle larger than this (m²) is a hillside.
const HILLSIDE_M2: f32 = 4.0;

/// Side of the ground fill's cells (about 1.6 m).
const FILL_CELL: f32 = 64.0;

/// The converted Skate maps, beside the asset root.
fn maps_dir() -> Option<PathBuf> {
    let assets = PathBuf::from(std::env::var_os("IW4L_SKATE_ASSETS")?);
    Some(assets.parent()?.join("maps"))
}

pub fn load(place: &ParkPlacement) -> Result<ParkMesh, String> {
    let dir = maps_dir().ok_or("IW4L_SKATE_ASSETS is not set (Skate 3 is not installed)")?;
    let path = dir.join(format!("{}.skate", place.skate));
    let map = SkateMap::load(&path)?;
    let (sin, cos) = place.yaw.to_radians().sin_cos();
    // Skate is Y-up metres (as Faith); IW4 is Z-up inches. Then the yaw about
    // z and the placement.
    let turn = |v: [f32; 3]| [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos, v[2]];
    let axes = |p: [f32; 3]| [p[0], -p[2], p[1]];
    let point = |p: [f32; 3]| {
        let q = turn(axes(p).map(|c| c / 0.0254));
        [0, 1, 2].map(|a| q[a] + place.origin[a])
    };
    let direction = |n: [f32; 3]| turn(axes(n));

    // Skate space (x, z) inside the crop, `margin` metres out.
    let inside = |p: [f32; 3], margin: f32| {
        place.crop.is_none_or(|[x0, z0, x1, z1]| {
            (x0 - margin..=x1 + margin).contains(&p[0])
                && (z0 - margin..=z1 + margin).contains(&p[2])
        })
    };
    let centred =
        |t: [[f32; 3]; 3]| inside([0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0), 0.0);

    let archive = map
        .extensions
        .iter()
        .find(|e| e.tag == *b"RWCM")
        .ok_or("the park has no RWCM collision")?;
    let mut collision = Vec::new();
    let mut solid = Vec::new();
    skate_data::retail_collision::visit_clusters(&archive.payload, |_, cluster| {
        for tri in cluster {
            // Past the crop's walls only by a metre.
            if !tri.points.iter().any(|&p| inside(p, 1.0)) {
                continue;
            }
            solid.push(tri.points);
            let [a, b, c] = tri.points.map(point);
            // Skate winds counterclockwise; IW4's front is the other way.
            collision.push([a, c, b]);
        }
        Ok(())
    })?;
    // A whole district's crowns float clear of anything solid; a park's
    // tents and girders do too, and stay.
    let floating = (!place.fill).then(|| SolidIndex::new(&solid));
    let mut images = Vec::new();
    let (mut tris, drawn) = visible(
        &map,
        &place.skate,
        &point,
        &direction,
        &centred,
        floating.as_ref(),
        &mut images,
    );
    let mut props = 0;
    if let Some(prop_map) = load_props(&place.skate) {
        let (prop_tris, _) = visible(
            &prop_map,
            &format!("{}/props", place.skate),
            &point,
            &direction,
            &centred,
            None,
            &mut images,
        );
        props = prop_tris.len();
        tris.extend(prop_tris);
    }

    let mut fill = if place.fill {
        ground_fill(&collision, place.origin[2])
    } else {
        // A whole district has no paving of its own: its holes are the
        // ground it only drew as tree canopy.
        for ground in uncovered_ground(&drawn, &solid) {
            let n = normalize(cross(sub(ground[1], ground[0]), sub(ground[2], ground[0])));
            let up = if n[1] < 0.0 { n.map(|c| -c) } else { n };
            tris.push(ParkTri {
                points: ground.map(point),
                normals: [direction(up); 3],
                look: if up[1] > 0.7 { "dirt" } else { "cliff" },
                texture_inches: None,
                image: None,
            });
        }
        Vec::new()
    };
    if let Some(crop) = place.crop {
        fill.extend(crop_walls(crop, &solid, &point));
    }
    diag::info!(
        World,
        "sandbox: park `{}`: {} visible triangles ({} of props, {} Skate textures), {} solid, {} ground fill blocks",
        place.skate,
        tris.len(),
        props,
        images.len(),
        collision.len(),
        fill.len()
    );
    Ok(ParkMesh {
        tris,
        images,
        collision,
        fill,
    })
}

/// The triangles of `map` worth drawing, placed by `point` and `direction`,
/// with the Skate textures they need appended to `images` (named under
/// `label`); and the same triangles in Skate space.
fn visible(
    map: &SkateMap,
    label: &str,
    point: &dyn Fn([f32; 3]) -> [f32; 3],
    direction: &dyn Fn([f32; 3]) -> [f32; 3],
    keep: &dyn Fn([[f32; 3]; 3]) -> bool,
    floating: Option<&SolidIndex>,
    images: &mut Vec<SkateImage>,
) -> (Vec<ParkTri>, Vec<[[f32; 3]; 3]>) {
    let geometry = &map.geometry;
    let textures: Vec<TextureStats> = map.textures.iter().map(TextureStats::of).collect();
    let kinds: Vec<Kind> = map
        .materials
        .iter()
        .map(|m| kind_of(&textures, m))
        .collect();
    let spans = material_spans(&map);
    // Each drawn triangle (by its first index), its look, and the Skate
    // texture it is drawn in instead.
    let mut kept: Vec<(usize, &'static str, Option<usize>)> =
        Vec::with_capacity(geometry.indices.len() / 3);
    for (first, tri) in geometry.indices.chunks_exact(3).enumerate() {
        let vertices = [0, 1, 2].map(|k| &geometry.vertices[tri[k] as usize]);
        if !keep(vertices.map(|v| v.position)) {
            continue;
        }
        let material = vertices[0].material as usize;
        let ground = matches!(
            kinds.get(material),
            Some(Kind::Terrain(_) | Kind::Look("cliff"))
        );
        // Leaves in their own (Skate) texture are wanted; the cards are
        // the ones the conversion dressed in a wall or ground.
        let own_texture = matches!(
            kinds.get(material),
            Some(Kind::Skate {
                standing: false,
                ..
            })
        );
        if !own_texture && is_tree_card(vertices, ground) {
            continue;
        }
        let mut texture = None;
        let look = match kinds.get(material) {
            None | Some(Kind::Skip) => continue,
            Some(Kind::Look(look)) => *look,
            Some(Kind::Skate {
                texture: t,
                standing,
            }) => {
                if *standing {
                    let p = vertices.map(|v| v.position);
                    let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                    let len = length(n);
                    if len <= 0.0 || (n[1] / len).abs() > 0.9 {
                        continue;
                    }
                }
                texture = Some(*t);
                "skate"
            }
            // Ground on the flat, rock on the hillsides (Skate is y-up). The
            // same textures dress kerbs and ledges, whose small sides are
            // concrete.
            Some(Kind::Terrain(ground)) => {
                let p = vertices.map(|v| v.position);
                let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                let len = length(n);
                // A wall standing square to the map is a built thing.
                let built = (n[1] / len).abs() < 0.05
                    && n[0].abs().max(n[2].abs()) / (n[0] * n[0] + n[2] * n[2]).sqrt() > 0.995;
                if len > 0.0 && (n[1] / len).abs() > 0.7 {
                    *ground
                } else if len * 0.5 > HILLSIDE_M2 && !built {
                    "cliff"
                } else {
                    "concrete"
                }
            }
        };
        kept.push((first * 3, look, texture));
    }
    let corners =
        |first: usize| [0, 1, 2].map(|k| &geometry.vertices[geometry.indices[first + k] as usize]);
    // Crown cards the conversion dressed in walls float over the trees'
    // trunks: the lowest point of tree geometry per 4 m column.
    let trees = map.materials.iter().map(|m| {
        m.retail_definition.as_deref().is_some_and(|d| {
            let (shader, name) = retail_ident(d);
            is_tree(&shader.to_ascii_lowercase(), &name.to_ascii_lowercase())
        })
    });
    let trees: Vec<bool> = trees.collect();
    let column = |p: [f32; 3]| {
        [
            (p[0] / CROWN_CELL).floor() as i32,
            (p[2] / CROWN_CELL).floor() as i32,
        ]
    };
    let mut trunks: HashMap<[i32; 2], f32> = HashMap::new();
    for tri in geometry.indices.chunks_exact(3) {
        let vertices = [0, 1, 2].map(|k| &geometry.vertices[tri[k] as usize]);
        if trees
            .get(vertices[0].material as usize)
            .copied()
            .unwrap_or(false)
        {
            for v in vertices {
                let low = trunks.entry(column(v.position)).or_insert(f32::MAX);
                *low = low.min(v.position[1]);
            }
        }
    }
    kept.retain(|&(first, _, texture)| {
        if texture.is_some() {
            return true;
        }
        let vertices = corners(first);
        let c = [0, 1, 2].map(|k| vertices.iter().map(|v| v.position[k]).sum::<f32>() / 3.0);
        // Crown pieces map a quarter of their texture or more.
        if floating.is_some_and(|solid| {
            card_coverage(vertices) >= FLOAT_CARD_EXTENT && !solid.near(c, FLOAT_M)
        }) {
            return false;
        }
        if !is_card_mapped(vertices) {
            return true;
        }
        let [x, z] = column(c);
        let over_trunk = (-1..=1).any(|dx| {
            (-1..=1).any(|dz| {
                trunks
                    .get(&[x + dx, z + dz])
                    .is_some_and(|&low| c[1] > low + 1.5)
            })
        });
        !over_trunk
    });
    // Upright crown cards stand alone: no other drawn triangle shares their
    // corners, where a wall's meet the rest of its building.
    let mut uses: HashMap<[i64; 3], u32> = HashMap::new();
    for &(first, _, _) in &kept {
        for v in corners(first) {
            *uses.entry(corner_key(v.position)).or_default() += 1;
        }
    }
    kept.retain(|&(first, look, _)| {
        let vertices = corners(first);
        // Foliage in its own texture is wanted (signs in theirs are not on
        // crown cards).
        if matches!(
            kinds.get(vertices[0].material as usize),
            Some(Kind::Skate {
                standing: false,
                ..
            })
        ) {
            return true;
        }
        // Leaf cards are smaller than crowns, and wear any texture.
        let _ = look;
        !(is_upright_card(vertices, LEAF_CARD_M2)
            && vertices
                .iter()
                .all(|v| uses.get(&corner_key(v.position)).is_some_and(|&n| n <= 2)))
    });
    let mut image_of: HashMap<usize, u32> = HashMap::new();
    let tris: Vec<ParkTri> = kept
        .iter()
        .map(|&(first, look, texture)| {
            let vertices = corners(first);
            let material = vertices[0].material as usize;
            let image = texture.map(|texture| {
                *image_of.entry(texture).or_insert_with(|| {
                    let source = &map.textures[texture];
                    images.push(SkateImage {
                        name: format!("skate/{label}/{}", source.name),
                        width: source.width,
                        height: source.height,
                        rgba: source.rgba.clone(),
                        cutout: textures[texture].clear > 0.02,
                    });
                    (images.len() - 1) as u32
                })
            });
            let texture_inches = if image.is_some() {
                Some(vertices.map(|v| v.uv))
            } else {
                spans
                    .get(material)
                    .copied()
                    .flatten()
                    .map(|metres| vertices.map(|v| v.uv.map(|c| c * metres / 0.0254)))
            };
            ParkTri {
                points: vertices.map(|v| point(v.position)),
                normals: vertices.map(|v| direction(v.normal)),
                look,
                texture_inches,
                image,
            }
        })
        .collect();
    let drawn = kept
        .iter()
        .map(|&(first, _, _)| corners(first).map(|v| v.position))
        .collect();
    (tris, drawn)
}

/// Concrete walls around a crop, just outside it, following the ground
/// along each side (16 m segments from below the lowest solid within 2 m
/// inside to a parapet's height over the highest); none where nothing solid
/// reaches the side.
fn crop_walls(
    [x0, z0, x1, z1]: [f32; 4],
    solid: &[[[f32; 3]; 3]],
    point: &dyn Fn([f32; 3]) -> [f32; 3],
) -> Vec<Block> {
    const SEGMENT: f32 = 16.0;
    const BAND: f32 = 2.0;
    const THICK: f32 = 1.0;
    let mut walls = Vec::new();
    // Each side: along x (at z) or along z (at x), and which way is out.
    let sides = [
        (false, x0, z0, z1, -1.0),
        (false, x1, z0, z1, 1.0),
        (true, z0, x0, x1, -1.0),
        (true, z1, x0, x1, 1.0),
    ];
    for (along_x, at, from, to, out) in sides {
        let mut start = from;
        while start < to {
            let end = (start + SEGMENT).min(to);
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for p in solid.iter().flatten() {
                let (across, along) = if along_x { (p[2], p[0]) } else { (p[0], p[2]) };
                let depth = (at - across) * out;
                if (0.0..=BAND).contains(&depth) && (start - 2.0..=end + 2.0).contains(&along) {
                    low = low.min(p[1]);
                    high = high.max(p[1]);
                }
            }
            if low <= high {
                let (a, b) = (at, at + THICK * out);
                let corner = |across: f32, along: f32, y: f32| {
                    if along_x {
                        point([along, y, across])
                    } else {
                        point([across, y, along])
                    }
                };
                let corners = [
                    corner(a, start, low - 2.0),
                    corner(b, end, high + 1.5),
                    corner(a, end, low - 2.0),
                    corner(b, start, high + 1.5),
                ];
                let mut min = [f32::MAX; 3];
                let mut max = [f32::MIN; 3];
                for c in corners {
                    for k in 0..3 {
                        min[k] = min[k].min(c[k]);
                        max[k] = max[k].max(c[k]);
                    }
                }
                walls.push(Block {
                    min,
                    max,
                    look: "concrete".to_owned(),
                    ramp: None,
                    ghost: false,
                    ladder: false,
                    ..Default::default()
                });
            }
            start = end;
        }
    }
    walls
}

/// The park's render-only props (bins, benches, barriers: Skate's dynamic
/// objects at their initial places), when the install has them.
fn load_props(skate: &str) -> Option<SkateMap> {
    let assets = PathBuf::from(std::env::var_os("IW4L_SKATE_ASSETS")?);
    let path = assets
        .join("private/native-props")
        .join(format!("{skate}.skate"));
    let data = std::fs::read(&path).ok()?;
    SkateMap::parse_render_only(&data)
        .map_err(|error| diag::warn!(World, "sandbox: props of `{skate}` unreadable — {error}"))
        .ok()
}

/// Paving at `floor` over the park's footprint, in the cells no ground of it
/// covers (a cell is covered when a floor-like triangle is within 1 m of
/// the floor at the cell's centre, or has a corner that low in it), as one
/// block per run of open cells along x.
fn ground_fill(collision: &[[[f32; 3]; 3]], floor: f32) -> Vec<Block> {
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in collision.iter().flatten() {
        for a in 0..2 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    if !lo[0].is_finite() {
        return Vec::new();
    }
    let size = [0, 1].map(|a| ((hi[a] - lo[a]) / FILL_CELL).ceil() as usize + 1);
    let cell_of =
        |v: f32, a: usize| (((v - lo[a]) / FILL_CELL).floor().max(0.0) as usize).min(size[a] - 1);
    let mut covered = vec![false; size[0] * size[1]];
    // Only ground near the floor covers a cell: not a stand's roof or the
    // underside of its seating overhead, and not a wall.
    let near = 40.0;
    for t in collision {
        let (u, v) = (
            [0, 1, 2].map(|a| t[1][a] - t[0][a]),
            [0, 1, 2].map(|a| t[2][a] - t[0][a]),
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len <= 0.0 || (n[2] / len).abs() < 0.3 || t.iter().all(|p| p[2] > floor + near) {
            continue;
        }
        let height =
            |x: f32, y: f32| t[0][2] - (n[0] * (x - t[0][0]) + n[1] * (y - t[0][1])) / n[2];
        for p in t.iter().filter(|p| p[2] < floor + near) {
            covered[cell_of(p[1], 1) * size[0] + cell_of(p[0], 0)] = true;
        }
        let (x0, x1) = (
            t.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min),
            t.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max),
        );
        let (y0, y1) = (
            t.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min),
            t.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max),
        );
        for cy in cell_of(y0, 1)..=cell_of(y1, 1) {
            for cx in cell_of(x0, 0)..=cell_of(x1, 0) {
                let centre = [
                    lo[0] + (cx as f32 + 0.5) * FILL_CELL,
                    lo[1] + (cy as f32 + 0.5) * FILL_CELL,
                ];
                if inside_2d(centre, t) && height(centre[0], centre[1]) < floor + near {
                    covered[cy * size[0] + cx] = true;
                }
            }
        }
    }
    let mut out = Vec::new();
    for cy in 0..size[1] {
        let mut cx = 0;
        while cx < size[0] {
            if covered[cy * size[0] + cx] {
                cx += 1;
                continue;
            }
            let start = cx;
            while cx < size[0] && !covered[cy * size[0] + cx] {
                cx += 1;
            }
            let x = |c: usize| lo[0] + c as f32 * FILL_CELL;
            let y = |c: usize| lo[1] + c as f32 * FILL_CELL;
            out.push(Block {
                min: [x(start), y(cy), floor - 16.0],
                max: [x(cx), y(cy + 1), floor - 0.5],
                look: "tile".to_owned(),
                ramp: None,
                ghost: false,
                ladder: false,
                ..Default::default()
            });
        }
    }
    out
}

fn inside_2d(p: [f32; 2], t: &[[f32; 3]; 3]) -> bool {
    let side =
        |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
}

/// Whether a triangle is half of a tree crown card ([`TREE_CARD_M2`]):
/// mapped over most of one repeat of its texture, and neither level nor
/// square to the map's axes; upright too when it wears a `ground` texture,
/// which no wall does.
fn is_tree_card(vertices: [&skate_data::skate_map::Vertex; 3], ground: bool) -> bool {
    let one_repeat = vertices
        .iter()
        .all(|v| v.uv.iter().all(|&c| (-0.02..=1.02).contains(&c)));
    let extent = [0, 1].map(|k| {
        let (lo, hi) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.uv[k]), hi.max(v.uv[k]))
        });
        hi - lo
    });
    if !one_repeat || extent[0] < CARD_EXTENT || extent[1] < CARD_EXTENT {
        return false;
    }
    let p = vertices.map(|v| v.position);
    let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    let len = length(n);
    if len * 0.5 < TREE_CARD_M2 {
        return false;
    }
    let up = (n[1] / len).abs();
    let across = (n[0] * n[0] + n[2] * n[2]).sqrt();
    let square = n[0].abs().max(n[2].abs()) / across;
    let tilted = if ground {
        up <= 0.95
    } else {
        (0.1..=0.95).contains(&up)
    };
    tilted && square < 0.995
}

/// A corner's position to the centimetre, to find the corners triangles share.
fn corner_key(p: [f32; 3]) -> [i64; 3] {
    p.map(|c| (c * 100.0).round() as i64)
}

/// A crown card standing upright: mapped over most of one repeat of its
/// texture, larger than `smallest` (m²), and not square to the map's axes
/// (which a wall of the grid-built district is).
fn is_upright_card(vertices: [&skate_data::skate_map::Vertex; 3], smallest: f32) -> bool {
    let one_repeat = vertices
        .iter()
        .all(|v| v.uv.iter().all(|&c| (-0.02..=1.02).contains(&c)));
    let extent = [0, 1].map(|k| {
        let (lo, hi) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.uv[k]), hi.max(v.uv[k]))
        });
        hi - lo
    });
    let p = vertices.map(|v| v.position);
    let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    let len = length(n);
    if !one_repeat || extent[0] < CARD_EXTENT || extent[1] < CARD_EXTENT || len * 0.5 < smallest {
        return false;
    }
    let up = (n[1] / len).abs();
    let square = n[0].abs().max(n[2].abs()) / (n[0] * n[0] + n[2] * n[2]).sqrt();
    up <= 0.95 && !(up < 0.05 && square > 0.995)
}

/// Solid ground (Skate space) with nothing drawn on it, inside the drawn
/// footprint and with no other solid below it: the ground under a
/// district's forests, which Skate drew only as canopy.
fn uncovered_ground(drawn: &[[[f32; 3]; 3]], solid: &[[[f32; 3]; 3]]) -> Vec<[[f32; 3]; 3]> {
    // Drawn triangles by 4 m cell; the footprint by 20 m column.
    const CELL: f32 = 4.0;
    const COLUMN: f32 = 20.0;
    // Bigger solids are the catch-all floor beyond the map; smaller ones
    // are trunks, poles and kerbs.
    const MAX_M2: f32 = 1500.0;
    const MIN_M2: f32 = 4.0;
    const MIN_FLAT_M2: f32 = 0.5;
    const UPRIGHT_MAX_M2: f32 = 100.0;
    // A point this close to a drawn triangle is drawn.
    const NEAR: f32 = 0.6;
    let cell = |q: [f32; 3]| q.map(|c| (c / CELL).floor() as i32);
    let column = |q: [f32; 3]| {
        [
            (q[0] / COLUMN).floor() as i32,
            (q[2] / COLUMN).floor() as i32,
        ]
    };
    let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
    let mut footprint = HashSet::new();
    for (i, &t) in drawn.iter().enumerate() {
        let (lo, hi) = (
            cell([0, 1, 2].map(|k| t[0][k].min(t[1][k]).min(t[2][k]) - NEAR)),
            cell([0, 1, 2].map(|k| t[0][k].max(t[1][k]).max(t[2][k]) + NEAR)),
        );
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    cells.entry([x, y, z]).or_default().push(i as u32);
                }
            }
        }
        sample_triangle(t, COLUMN * 0.5, |q| {
            footprint.insert(column(q));
        });
    }
    let drawn_at = |q: [f32; 3]| {
        cells.get(&cell(q)).is_some_and(|list| {
            list.iter()
                .any(|&i| point_triangle_distance(q, drawn[i as usize]) < NEAR)
        })
    };
    // The footprint grown by [`REACH`] columns, so a big hole is inside it.
    const REACH: i32 = 4;
    let inside = |q: [f32; 3]| {
        let [x, z] = column(q);
        (-REACH..=REACH).any(|dx| (-REACH..=REACH).any(|dz| footprint.contains(&[x + dx, z + dz])))
    };
    let candidate = |t: &[[f32; 3]; 3]| {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let area = length(n) * 0.5;
        // Level pieces of road can be small; steep small solids are trunks,
        // poles and kerbs.
        let smallest = if area > 0.0 && (n[1] / (area * 2.0)).abs() > 0.7 {
            MIN_FLAT_M2
        } else {
            MIN_M2
        };
        (smallest..=MAX_M2).contains(&area) && t.iter().all(|&q| inside(q))
    };
    // The lowest solid under each 2 m column: trees and roofs have tops
    // too, over the ground.
    const FLOOR: f32 = 2.0;
    let floor_cell = |q: [f32; 3]| [(q[0] / FLOOR).floor() as i32, (q[2] / FLOOR).floor() as i32];
    let mut lowest: HashMap<[i32; 2], f32> = HashMap::new();
    for t in solid.iter().filter(|t| candidate(t)) {
        sample_triangle(*t, FLOOR * 0.7, |q| {
            let low = lowest.entry(floor_cell(q)).or_insert(f32::MAX);
            *low = low.min(q[1]);
        });
    }
    solid
        .iter()
        .filter(|t| candidate(t))
        .filter_map(|&t| {
            let n = normalize(cross(sub(t[1], t[0]), sub(t[2], t[0])));
            let up = n[1].abs();
            // Near-vertical hillside is small; a big upright solid is an
            // invisible wall.
            if up < 0.1 && length(cross(sub(t[1], t[0]), sub(t[2], t[0]))) * 0.5 > UPRIGHT_MAX_M2 {
                return None;
            }
            // How far a slope this steep climbs across one floor column.
            let rise = FLOOR * ((1.0 - up * up).sqrt() / up).min(5.0);
            let (mut samples, mut drawn_hits, mut floor) = (0, 0, 0);
            sample_triangle(t, 2.0, |q| {
                samples += 1;
                drawn_hits += usize::from(drawn_at(q));
                floor += usize::from(
                    lowest
                        .get(&floor_cell(q))
                        .is_some_and(|&low| q[1] <= low + 1.0 + rise),
                );
            });
            (drawn_hits * 10 < samples * 9 && floor * 10 >= samples * 9)
                // Just under the surface, so drawn ground it overlaps wins.
                .then(|| t.map(|q| [q[0], q[1] - 0.05, q[2]]))
        })
        .collect()
}

/// Distance from `p` to triangle `t`.
fn point_triangle_distance(p: [f32; 3], t: [[f32; 3]; 3]) -> f32 {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (ab, ac, ap) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0]));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn > 0.0 {
        // Inside the triangle's prism: the distance to its plane.
        let inside = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
            .iter()
            .all(|&(a, b)| dot(cross(sub(b, a), sub(p, a)), n) >= 0.0);
        if inside {
            return dot(ap, n).abs() / nn.sqrt();
        }
    }
    [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
        .iter()
        .map(|&(a, b)| {
            let ab = sub(b, a);
            let s = (dot(sub(p, a), ab) / dot(ab, ab).max(1.0e-12)).clamp(0.0, 1.0);
            length(sub(p, [0, 1, 2].map(|k| a[k] + ab[k] * s)))
        })
        .fold(f32::MAX, f32::min)
}

/// Calls `f` on points spread over a triangle no more than `step` apart.
fn sample_triangle(t: [[f32; 3]; 3], step: f32, mut f: impl FnMut([f32; 3])) {
    let longest = length(sub(t[1], t[0]))
        .max(length(sub(t[2], t[1])))
        .max(length(sub(t[0], t[2])));
    let n = (longest / step).ceil().max(1.0) as usize;
    for i in 0..=n {
        for j in 0..=n - i {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            f([0, 1, 2].map(|k| t[0][k] + u * (t[1][k] - t[0][k]) + v * (t[2][k] - t[0][k])));
        }
    }
}

/// How a Skate material is drawn.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// Blended decals and see-through glass-like layers; left out.
    Skip,
    /// Drawn in Skate's own texture: foliage, fences, signs, crowds.
    /// `standing`: only where the surface is not level (unnamed signs,
    /// banners and crowds are never floors; some are bound to floors).
    Skate {
        texture: usize,
        standing: bool,
    },
    Look(&'static str),
    /// Ground: this look where it is flat, `cliff` on the slopes.
    Terrain(&'static str),
}

/// Average colour and the share of clear texels of one Skate texture.
struct TextureStats {
    colour: Option<[f32; 3]>,
    clear: f32,
}

impl TextureStats {
    fn of(texture: &skate_data::skate_map::Texture) -> Self {
        // 16x16 textures are placeholders.
        if texture.width <= 16 || texture.rgba.is_empty() {
            return Self {
                colour: None,
                clear: 0.0,
            };
        }
        let mut sum = [0u64; 3];
        let mut clear = 0usize;
        for px in texture.rgba.chunks_exact(4) {
            for c in 0..3 {
                sum[c] += u64::from(px[c]);
            }
            clear += usize::from(px[3] < 128);
        }
        let n = (texture.rgba.len() / 4).max(1);
        Self {
            colour: Some(sum.map(|s| (s / n as u64) as f32)),
            clear: clear as f32 / n as f32,
        }
    }

    fn is_normal_map(&self) -> bool {
        self.colour.is_some_and(|[r, g, b]| {
            b > 200.0 && (r - 128.0).abs() < 30.0 && (g - 128.0).abs() < 30.0
        })
    }
}

fn kind_of(stats: &[TextureStats], material: &skate_data::skate_map::Material) -> Kind {
    // The colour texture: the first that is not a normal map or a placeholder.
    let Some(texture) = material.textures.iter().map(|&t| t as usize).find(|&t| {
        stats
            .get(t)
            .is_some_and(|s| s.colour.is_some() && !s.is_normal_map())
    }) else {
        return if material.alpha_mode == 0 {
            Kind::Look("concrete")
        } else {
            Kind::Skip
        };
    };
    let all = stats;
    let stats = &all[texture];
    // Glass is see-through in Skate; a host window reads as one.
    if is_glass(material) {
        return Kind::Look("glass");
    }
    // Blended layers are decals over other geometry.
    if material.alpha_mode == 2 {
        return Kind::Skip;
    }
    let named = look_by_name(material);
    let see_through = stats.clear > 0.3 || (material.alpha_mode == 1 && stats.clear > 0.05);
    // What only Skate's texture can show: foliage, wires and crowds, and
    // unnamed cut-outs (signs, banners, trellises). Only where that texture
    // really is a cut-out: the conversion bound some of these materials to
    // another model's opaque texture (a canopy to a poster, leaves to a
    // building atlas).
    let cutout_named = matches!(named, Some(Named::Cutout));
    if cutout_named || (named.is_none() && (see_through || material.alpha_mode == 1)) {
        // A cut-out's alpha can sit in another slot than its colour.
        let cutout = material.textures.iter().map(|&t| t as usize).find(|&t| {
            all.get(t)
                .is_some_and(|s| s.colour.is_some() && !s.is_normal_map() && s.clear > 0.05)
        });
        return match cutout {
            // Decal layers lie on other geometry and would fight it.
            Some(_) if is_decal(material) => Kind::Skip,
            Some(texture) => Kind::Skate {
                texture,
                standing: !cutout_named,
            },
            None => Kind::Skip,
        };
    }
    // A named surface (concrete, paint, road) in a see-through texture is a
    // decal or a mis-bound texture.
    if see_through {
        return Kind::Skip;
    }
    match named {
        Some(Named::Skip) => return Kind::Skip,
        Some(Named::Look(look)) => return Kind::Look(look),
        Some(Named::Terrain(ground)) => return Kind::Terrain(ground),
        Some(Named::Cutout) | None => {}
    }
    let [r, g, b] = stats.colour.unwrap_or([128.0; 3]);
    let light = 0.3 * r + 0.59 * g + 0.11 * b;
    Kind::Look(if g > r + 12.0 && g > b + 8.0 {
        "grass"
    } else if r > g + 40.0 && r > b + 40.0 {
        "runner"
    } else if r > b + 25.0 && g > b + 8.0 {
        "wood"
    } else if light < 45.0 {
        "street"
    } else if light > 165.0 {
        "plaster"
    } else if b > r + 15.0 {
        "metal"
    } else if light < 95.0 {
        "trim"
    } else {
        "concrete"
    })
}

enum Named {
    Skip,
    /// Foliage, wires and crowds: cut-outs whatever their alpha mode says.
    Cutout,
    Look(&'static str),
    Terrain(&'static str),
}

/// The look a Skate material's retail name and shader call for.
fn look_by_name(material: &skate_data::skate_map::Material) -> Option<Named> {
    let (shader, name) = retail_ident(material.retail_definition.as_deref()?);
    let name = name.to_ascii_lowercase();
    let shader = shader.to_ascii_lowercase();
    // Wires are bound to poles and boxes too in the conversion: drawn in
    // their black texture those read as holes.
    if shader.contains("transparent") || name.contains("wiring") {
        return Some(Named::Skip);
    }
    // Trees, bushes and flowers: the conversion scatters their leaves over
    // other materials and theirs over walls and floors, so no tree survives
    // whole; all are left out. Crowds are cut-out billboards.
    if name.contains("crowd") {
        return Some(Named::Cutout);
    }
    if is_tree(&shader, &name) {
        return Some(Named::Skip);
    }
    // The surface itself, without the decal layered on it: the name up to
    // its variant number (`sur_Concrete_GL_ID_Crackground` of
    // `…_01_concstain01notile`).
    let base = name
        .as_bytes()
        .windows(3)
        .position(|w| w[0] == b'_' && w[1].is_ascii_digit() && w[2].is_ascii_digit())
        .map_or(name.as_str(), |end| &name[..end]);
    let has = |words: &[&str]| words.iter().any(|w| base.contains(w));
    let look = |look| Some(Named::Look(look));
    if has(&["grate", "grating", "mesh"]) {
        look("grating")
    } else if has(&["diamond", "tread"]) {
        look("diamondplate")
    } else if has(&["cliff", "rock", "quarryvert", "quarrycrack"]) {
        look("cliff")
    } else if has(&["grass", "lawn", "turf"]) {
        Some(Named::Terrain("grass"))
    } else if has(&["sidewalk", "pavement", "slabground", "paving"]) {
        look("sidewalk")
    } else if has(&["corrugat"]) {
        look("corrugated")
    } else if has(&["container"]) {
        look("container")
    } else if has(&["rust"]) {
        look("rust")
    } else if has(&["cinder"]) {
        look("cinderblock")
    } else if has(&["brick"]) {
        look("brick")
    } else if has(&["window", "glass"]) {
        look("glass")
    } else if has(&["wood", "plank", "deck", "plywood"]) {
        look("wood")
    } else if has(&["asphalt", "road", "street", "tarmac", "blacktop"]) {
        look("street")
    } else if has(&["hazard", "stripe"]) {
        look("hazard")
    } else if has(&["redpaint", "metalred"]) {
        look("runner")
    } else if has(&["blue"]) {
        look("painted")
    } else if has(&["green"]) {
        look("painted_green")
    } else if has(&["rollup", "shutter"]) {
        look("rollup")
    } else if has(&["concrete", "cement", "wallslab", "barrier", "cncrt"]) {
        // Before the ground words: `Concrete_…_Crackground` is concrete.
        look("concrete")
    } else if has(&[
        "dirt",
        "mud",
        "gravel",
        "sand",
        "soil",
        "quarrypath",
        "ground",
    ]) {
        Some(Named::Terrain("dirt"))
    } else if has(&["plaster", "stucco", "drywall"]) {
        look("plaster")
    } else if has(&["tile"]) {
        look("tile")
    } else if has(&["stone", "marble", "granite"]) {
        look("stone")
    } else if has(&[
        "metal", "pipe", "steel", "iron", "panel", "rail", "pole", "beam",
    ]) {
        look("metal")
    } else {
        None
    }
}

/// Whether a Skate material is a decal layer over other geometry.
fn is_decal(material: &skate_data::skate_map::Material) -> bool {
    material
        .retail_definition
        .as_deref()
        .is_some_and(|definition| retail_ident(definition).0.contains("decal"))
}

/// Whether a Skate material (its lower-case shader and name) is part of a
/// tree, bush or flower bed.
fn is_tree(shader: &str, name: &str) -> bool {
    shader.contains("tree")
        || [
            "foliage", "bark", "bush", "scrub", "leaf", "leaves", "ivy", "plant", "flower",
            "hedge",
        ]
        .iter()
        .any(|w| name.contains(w))
        // Not the `tree` in `street`.
        || name.replace("street", "").contains("tree")
}

/// How much of one repeat of its texture a triangle maps each way (the
/// lesser), 0 when it spans more than one repeat.
fn card_coverage(vertices: [&skate_data::skate_map::Vertex; 3]) -> f32 {
    let one_repeat = vertices
        .iter()
        .all(|v| v.uv.iter().all(|&c| (-0.02..=1.02).contains(&c)));
    if !one_repeat {
        return 0.0;
    }
    let extent = [0, 1].map(|k| {
        let (lo, hi) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.uv[k]), hi.max(v.uv[k]))
        });
        hi - lo
    });
    extent[0].min(extent[1])
}

/// Whether a triangle is mapped over most of one repeat of its texture, as
/// cards are.
fn is_card_mapped(vertices: [&skate_data::skate_map::Vertex; 3]) -> bool {
    let one_repeat = vertices
        .iter()
        .all(|v| v.uv.iter().all(|&c| (-0.02..=1.02).contains(&c)));
    let extent = [0, 1].map(|k| {
        let (lo, hi) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.uv[k]), hi.max(v.uv[k]))
        });
        hi - lo
    });
    one_repeat && extent[0] >= CARD_EXTENT && extent[1] >= CARD_EXTENT
}

/// Whether a Skate material is window glass (drawn see-through there).
fn is_glass(material: &skate_data::skate_map::Material) -> bool {
    material
        .retail_definition
        .as_deref()
        .is_some_and(|definition| {
            let name = retail_ident(definition).1.to_ascii_lowercase();
            name.contains("glass") || name.contains("window")
        })
}

/// The shader (the definition's first string) and the material's name (the
/// string after `Name`, without its hash suffixes) in a retail material
/// definition.
fn retail_ident(definition: &[u8]) -> (String, String) {
    let mut strings = Vec::new();
    let mut current = String::new();
    for &byte in definition.iter().chain([0u8].iter()) {
        if (32..127).contains(&byte) {
            current.push(char::from(byte));
        } else {
            if current.len() >= 4 {
                strings.push(std::mem::take(&mut current));
            }
            current.clear();
        }
    }
    let shader = strings.first().cloned().unwrap_or_default();
    let name = strings
        .iter()
        .position(|s| s == "Name")
        .and_then(|i| strings.get(i + 1))
        .map(|name| name.split("_0x").next().unwrap_or_default().to_owned())
        .unwrap_or_default();
    (shader, name)
}

/// Metres of surface per unit of texture coordinate for each material, as
/// the Skate artists mapped it (the median over its edges), when that is a
/// scale a tiled host texture can follow: atlases and stretched strips are
/// projected instead.
fn material_spans(map: &SkateMap) -> Vec<Option<f32>> {
    let geometry = &map.geometry;
    let mut samples: Vec<Vec<f32>> = vec![Vec::new(); map.materials.len()];
    for tri in geometry.indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &geometry.vertices[tri[k] as usize]);
        let Some(list) = samples.get_mut(v[0].material as usize) else {
            continue;
        };
        if list.len() >= 256 {
            continue;
        }
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let world = length(sub(v[b].position, v[a].position));
            let du = [v[b].uv[0] - v[a].uv[0], v[b].uv[1] - v[a].uv[1]];
            let uv = (du[0] * du[0] + du[1] * du[1]).sqrt();
            if world > 0.05 && uv > 1.0e-4 {
                list.push(world / uv);
            }
        }
    }
    samples
        .into_iter()
        .map(|mut list| {
            if list.len() < 3 {
                return None;
            }
            list.sort_by(f32::total_cmp);
            let median = list[list.len() / 2];
            // The middle half within a factor of 3 of each other: one scale.
            let (q1, q3) = (list[list.len() / 4], list[list.len() * 3 / 4]);
            ((0.25..=40.0).contains(&median) && q3 <= q1 * 3.0).then_some(median)
        })
        .collect()
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn normalize(a: [f32; 3]) -> [f32; 3] {
    let len = length(a).max(1.0e-12);
    a.map(|c| c / len)
}

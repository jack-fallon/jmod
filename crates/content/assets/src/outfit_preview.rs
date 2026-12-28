//! A turntable picture of an outfit for menus with no world: Create a Class →
//! Appearance. The outfit's body and head are walked from their source zone
//! (the donor walk a map load uses, without a map), their colour maps decoded,
//! and the bind-pose mesh drawn on the CPU from any angle ([`render`]).
//!
//! Loads run in the background, one thread per outfit, and stay cached; a
//! menu asks for the outfit it shows every frame ([`request`]) and keeps the
//! last picture it had while a newer one loads, so a slow load never replaces
//! a newer pick.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A colour map, its longest side at most [`MAX_TEXTURE`].
pub struct PreviewTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The body and head as one triangle list.
pub struct PreviewMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Triangles and the texture each surface samples (None: flat grey).
    pub surfaces: Vec<(Vec<[u32; 3]>, Option<usize>)>,
    pub textures: Vec<PreviewTexture>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

#[derive(Clone)]
pub enum PreviewState {
    Loading,
    Ready(Arc<PreviewMesh>),
    Failed(String),
}

const MAX_TEXTURE: u32 = 512;
/// Outfits kept loaded (a body's mesh and textures are a few MB).
const CACHE: usize = 8;

type Slot = (PreviewState, u64);
static PREVIEWS: Mutex<Option<HashMap<String, Slot>>> = Mutex::new(None);
static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The preview of the outfit `key` (`iw4:body_hero_price_gulag`), starting
/// its load the first time it is asked for.
pub fn request(key: &str) -> PreviewState {
    let now = CLOCK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut guard = PREVIEWS.lock().unwrap_or_else(|poison| poison.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some((state, used)) = map.get_mut(key) {
        *used = now;
        return state.clone();
    }
    if map.len() >= CACHE
        && let Some(oldest) = map
            .iter()
            .filter(|(_, (state, _))| !matches!(state, PreviewState::Loading))
            .min_by_key(|(_, (_, used))| *used)
            .map(|(key, _)| key.clone())
    {
        map.remove(&oldest);
    }
    map.insert(key.to_owned(), (PreviewState::Loading, now));
    drop(guard);
    let owned = key.to_owned();
    let spawned = std::thread::Builder::new()
        .name("outfit preview".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            let loaded = std::panic::catch_unwind(|| load(&owned))
                .unwrap_or_else(|_| Err("the preview load panicked".into()));
            let state = match loaded {
                Ok(mesh) => {
                    diag::info!(
                        World,
                        "outfit preview: {owned} ready ({} triangles, {} textures) in {:.0}ms",
                        mesh.surfaces.iter().map(|(tris, _)| tris.len()).sum::<usize>(),
                        mesh.textures.len(),
                        started.elapsed().as_secs_f32() * 1000.0
                    );
                    PreviewState::Ready(Arc::new(mesh))
                }
                Err(error) => {
                    diag::warn!(World, "outfit preview: {owned}: {error}");
                    PreviewState::Failed(error)
                }
            };
            let mut guard = PREVIEWS.lock().unwrap_or_else(|poison| poison.into_inner());
            if let Some((slot, _)) = guard.get_or_insert_with(HashMap::new).get_mut(&owned) {
                *slot = state;
            }
        });
    if let Err(error) = spawned {
        return PreviewState::Failed(error.to_string());
    }
    PreviewState::Loading
}

fn load(key: &str) -> Result<PreviewMesh, String> {
    if key.starts_with("codol:") {
        return load_codol_look(key);
    }
    if let Some(model) = key.strip_prefix("nx1:") {
        return load_nx1(model);
    }
    let catalog = crate::outfit_catalog::catalog();
    let outfit = catalog.by_key(key).ok_or("not an installed outfit")?;
    let root = crate::games_root_from_env().map_err(|error| error.to_string())?;
    let found = crate::find_zone_file(&root, &outfit.zone).map_err(|error| format!("{}: {error:?}", outfit.zone))?;
    let mut wanted = vec![outfit.body.clone()];
    wanted.extend(outfit.head.clone());
    let donor = crate::lane::iw4::walk_soldier_donor(&found.path, crate::MaterialCatalog::default(), &|name| {
        wanted.iter().any(|w| w == name)
    })?;
    let materials = &donor.materials;
    let mut mesh = PreviewMesh::empty();
    let mut texture_of: HashMap<usize, Option<usize>> = HashMap::new();
    let body_skel = donor
        .bodies
        .iter()
        .find(|(n, _)| *n == outfit.body)
        .map(|(_, entry)| entry.skel.clone())
        .ok_or_else(|| format!("{} not found in {}", outfit.body, outfit.zone))?;
    // The body first, then the head.
    for name in &wanted {
        let Some((_, entry)) = donor.bodies.iter().find(|(n, _)| n == name) else {
            continue;
        };
        let skel = &entry.skel;
        // A head is authored about its own origin: put it where the body
        // has the bone they share (the head's, else the neck's).
        let place = if name == &outfit.body { bevy::math::Mat4::IDENTITY } else { head_on_body(skel, &body_skel) };
        push_model(&mut mesh, &mut texture_of, skel, place, &entry.material_keys, materials);
    }
    if mesh.positions.is_empty() {
        return Err("no geometry".into());
    }
    Ok(mesh)
}

impl PreviewMesh {
    fn empty() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            surfaces: Vec::new(),
            textures: Vec::new(),
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
        }
    }
}

/// Adds `skel`'s nearest LOD, moved by `place`, to `mesh`: each surface
/// samples the colour map of its material in `keys`, found by name in
/// `materials` (decoded once per material, through `texture_of`).
fn push_model(
    mesh: &mut PreviewMesh,
    texture_of: &mut HashMap<usize, Option<usize>>,
    skel: &asset_model::ModelSkel,
    place: bevy::math::Mat4,
    keys: &[Option<crate::MaterialKey>],
    materials: &crate::MaterialCatalog,
) {
    push_surfaces(mesh, skel, place, |mesh, surface| {
        let material = keys
            .get(surface)
            .and_then(Option::as_ref)
            .and_then(|key| materials.materials.iter().position(|m| m.name.as_str() == key.name.as_str()));
        let texture = match material {
            Some(index) => *texture_of.entry(index).or_insert_with(|| {
                let material = &materials.materials[index];
                // MW3 multiplayer materials bind a thermal (`_flir`)
                // color map beside the real one.
                let colors = || {
                    material
                        .textures
                        .iter()
                        .filter(|texture| texture.semantic == crate::TS_COLOR_MAP)
                        .filter_map(|texture| materials.images.get(texture.image?))
                        .filter(|image| image.width > 0 && image.decoded.is_some())
                };
                // Black Ops II skin binds a rim mask (`_m`, `rim_mask`)
                // as a colour map ahead of its real one.
                let mask = |name: &str| name.ends_with("_flir") || name.ends_with("_m") || name.contains("mask");
                let image = colors()
                    .find(|image| !mask(image.name.as_str()))
                    .or_else(|| colors().next())
                    .and_then(|image| image.decoded.as_ref())?;
                let (width, height, mut rgba) = asset_material::decoded_image_top_level_rgba8(&image.to_image()).ok()?;
                // A solid material's alpha is no cut-out: CoD Online's
                // rolled-sleeve jacket keeps other data there.
                if material.technique_set.as_str().contains("_r0c0") {
                    rgba.chunks_exact_mut(4).for_each(|texel| texel[3] = 255);
                }
                mesh.textures.push(shrink(width, height, rgba));
                Some(mesh.textures.len() - 1)
            }),
            None => None,
        };
        texture
    });
}

/// Adds `skel`'s nearest LOD, moved by `place`, to `mesh`, each surface with
/// the texture `texture_for` finds it.
fn push_surfaces(
    mesh: &mut PreviewMesh,
    skel: &asset_model::ModelSkel,
    place: bevy::math::Mat4,
    mut texture_for: impl FnMut(&mut PreviewMesh, usize) -> Option<usize>,
) {
    let base = mesh.positions.len() as u32;
    mesh.positions.extend(skel.positions.iter().map(|p| place.transform_point3(bevy::math::Vec3::from_array(*p)).to_array()));
    mesh.normals.extend(skel.normals.iter().map(|n| place.transform_vector3(bevy::math::Vec3::from_array(*n)).to_array()));
    mesh.uvs.extend_from_slice(&skel.uvs);
    for position in &mesh.positions[base as usize..] {
        for axis in 0..3 {
            mesh.min[axis] = mesh.min[axis].min(position[axis]);
            mesh.max[axis] = mesh.max[axis].max(position[axis]);
        }
    }
    // The model holds every LOD; draw only the nearest.
    let lod0 = skel.surfaces_for_lod(0);
    for (surface, &(start, count)) in skel.surface_index_ranges.iter().enumerate() {
        if !lod0.contains(&surface) {
            continue;
        }
        let range = start.min(skel.indices.len())..(start + count).min(skel.indices.len());
        let tris: Vec<[u32; 3]> = skel.indices[range]
            .chunks_exact(3)
            .map(|tri| [base + tri[0], base + tri[1], base + tri[2]])
            .collect();
        let texture = texture_for(mesh, surface);
        mesh.surfaces.push((tris, texture));
    }
}

/// An NX1 soldier, from the zone its record names.
fn load_nx1(model: &str) -> Result<PreviewMesh, String> {
    let (models, images) = crate::nx1_map::preview_guest(model)?;
    let body = models.first().ok_or("not in its zone")?;
    let mut mesh = PreviewMesh::empty();
    let mut texture_of: HashMap<String, Option<usize>> = HashMap::new();
    for (index, capture) in models.iter().enumerate() {
        let place = if index == 0 {
            bevy::math::Mat4::IDENTITY
        } else {
            head_on_body(&capture.model, &body.model)
        };
        push_surfaces(&mut mesh, &capture.model, place, |mesh, surface| {
            let name = capture.material_names.get(surface)?.as_ref()?;
            *texture_of.entry(name.clone()).or_insert_with(|| {
                let (width, height, mut rgba) =
                    asset_material::decoded_image_top_level_rgba8(images.get(name)?).ok()?;
                rgba.chunks_exact_mut(4).for_each(|texel| texel[3] = 255);
                mesh.textures.push(shrink(width, height, rgba));
                Some(mesh.textures.len() - 1)
            })
        });
    }
    if mesh.positions.is_empty() {
        return Err("no geometry".into());
    }
    Ok(mesh)
}

/// A CoD Online look (`codol:tf:fja_ghost,...`), built from its parts as a
/// map would build it, waiting for the menu's read of the wardrobe.
fn load_codol_look(key: &str) -> Result<PreviewMesh, String> {
    let (skel, keys, all) = crate::codol_characters::look_preview_body(key)?;
    // Its colour maps are in CoD Online's image archives, decoded only for
    // what a map's looks use: decode this look's here.
    let names: std::collections::HashSet<&str> = keys.iter().flatten().map(|key| key.name.as_str()).collect();
    let mut materials = (*all).clone();
    materials.retain_materials(|material| names.contains(material.name.as_str()));
    let root = crate::games_root_from_env().map_err(|error| error.to_string())?;
    let zone = crate::find_zone_file(&root, "codol:common_gametype_mp").map_err(|error| format!("{error:?}"))?;
    let progress = crate::LoadProgress::default();
    let stage = progress.begin_scoped(crate::StageId::Images, "look preview", None);
    let wanted: Vec<crate::MaterialKey> = keys.iter().flatten().cloned().collect();
    if let Err(error) = crate::material_images::decode_color_or_2d_for_keys(
        &zone.path,
        &mut materials,
        wanted,
        &stage,
        crate::session_load::load_pool(),
    ) {
        diag::warn!(World, "outfit preview: {key}: images — {error}");
    }
    let mut mesh = PreviewMesh::empty();
    let mut texture_of = HashMap::new();
    push_model(&mut mesh, &mut texture_of, &skel, bevy::math::Mat4::IDENTITY, &keys, &materials);
    if mesh.positions.is_empty() {
        return Err("no geometry".into());
    }
    Ok(mesh)
}

/// The transform from a head's bind pose to the body's, through the first
/// bone both have of `j_head`, `j_neck`, `j_spine4`.
fn head_on_body(head: &asset_model::ModelSkel, body: &asset_model::ModelSkel) -> bevy::math::Mat4 {
    let bind = |skel: &asset_model::ModelSkel, name: &str| {
        skel.bone_names
            .iter()
            .position(|bone| bone.eq_ignore_ascii_case(name))
            .and_then(|index| skel.bones.get(index))
            .map(|bone| bone.to_mat4())
    };
    ["j_head", "j_neck", "j_spine4"]
        .iter()
        .find_map(|bone| Some(bind(body, bone)? * bind(head, bone)?.inverse()))
        .unwrap_or(bevy::math::Mat4::IDENTITY)
}

/// Halves a texture until it fits [`MAX_TEXTURE`].
fn shrink(mut width: u32, mut height: u32, mut rgba: Vec<u8>) -> PreviewTexture {
    while width.max(height) > MAX_TEXTURE && width >= 2 && height >= 2 {
        let (w, h) = (width / 2, height / 2);
        let mut out = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                for c in 0..4 {
                    let at = |dx: u32, dy: u32| rgba[(((y * 2 + dy) * width + x * 2 + dx) * 4 + c) as usize] as u32;
                    out[((y * w + x) * 4 + c) as usize] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
                }
            }
        }
        (width, height, rgba) = (w, h, out);
    }
    PreviewTexture { width, height, rgba }
}

/// The mesh seen from in front, turned `yaw` degrees about its up axis,
/// fitted into `width` × `height` RGBA (transparent background).
pub fn render(mesh: &PreviewMesh, yaw: f32, width: u32, height: u32) -> Vec<u8> {
    // Two samples a side, averaged: smooth edges.
    const SS: u32 = 2;
    let (w, h) = (width * SS, height * SS);
    let mut color = vec![[0f32; 4]; (w * h) as usize];
    let mut depth = vec![f32::MIN; (w * h) as usize];
    let (sin, cos) = yaw.to_radians().sin_cos();
    let center = [
        (mesh.min[0] + mesh.max[0]) * 0.5,
        (mesh.min[1] + mesh.max[1]) * 0.5,
        (mesh.min[2] + mesh.max[2]) * 0.5,
    ];
    // Fit the tallest extent (and the widest a turn can give) with a margin.
    let tall = (mesh.max[2] - mesh.min[2]).max(1.0);
    let wide = {
        let dx = mesh.max[0] - mesh.min[0];
        let dy = mesh.max[1] - mesh.min[1];
        (dx * dx + dy * dy).sqrt().max(1.0)
    };
    let scale = (h as f32 / tall).min(w as f32 / wide) * 0.92;
    // Model space: x forward, y left, z up. The camera stands in front
    // (+x) looking back, so the model's left (+y) is the picture's right.
    let project = |p: [f32; 3]| {
        let (x, y, z) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
        let rx = x * cos - y * sin;
        let ry = x * sin + y * cos;
        [w as f32 * 0.5 + ry * scale, h as f32 * 0.5 - z * scale, rx]
    };
    let turn = |n: [f32; 3]| [n[0] * cos - n[1] * sin, n[0] * sin + n[1] * cos, n[2]];
    let screen: Vec<[f32; 3]> = mesh.positions.iter().map(|&p| project(p)).collect();
    let normals: Vec<[f32; 3]> = mesh.normals.iter().map(|&n| turn(n)).collect();
    // A key light from the front, above and to the left; some fill.
    let light = {
        let l = [0.75f32, -0.35, 0.55];
        let len = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / len, l[1] / len, l[2] / len]
    };
    for (tris, texture) in &mesh.surfaces {
        let texture = texture.and_then(|index| mesh.textures.get(index));
        for tri in tris {
            let [a, b, c] = tri.map(|i| i as usize);
            let (Some(pa), Some(pb), Some(pc)) = (screen.get(a), screen.get(b), screen.get(c)) else {
                continue;
            };
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let min_x = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as u32;
            let max_x = pa[0].max(pb[0]).max(pc[0]).ceil().min(w as f32 - 1.0) as i64;
            let min_y = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as u32;
            let max_y = pa[1].max(pb[1]).max(pc[1]).ceil().min(h as f32 - 1.0) as i64;
            for y in min_y as i64..=max_y {
                for x in min_x as i64..=max_x {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((pb[0] - px) * (pc[1] - py) - (pb[1] - py) * (pc[0] - px)) / area;
                    let w1 = ((pc[0] - px) * (pa[1] - py) - (pc[1] - py) * (pa[0] - px)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let z = w0 * pa[2] + w1 * pb[2] + w2 * pc[2];
                    let at = (y as u32 * w + x as u32) as usize;
                    if z <= depth[at] {
                        continue;
                    }
                    let mut texel = [0.62f32, 0.62, 0.6, 1.0];
                    if let Some(texture) = texture {
                        let uv = |i: usize| mesh.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
                        let (ua, ub, uc) = (uv(a), uv(b), uv(c));
                        let u = w0 * ua[0] + w1 * ub[0] + w2 * uc[0];
                        let v = w0 * ua[1] + w1 * ub[1] + w2 * uc[1];
                        texel = sample(texture, u, v);
                        if texel[3] < 0.3 {
                            continue;
                        }
                    }
                    let n = {
                        let get = |i: usize| normals.get(i).copied().unwrap_or([1.0, 0.0, 0.0]);
                        let (na, nb, nc) = (get(a), get(b), get(c));
                        let n = [
                            w0 * na[0] + w1 * nb[0] + w2 * nc[0],
                            w0 * na[1] + w1 * nb[1] + w2 * nc[1],
                            w0 * na[2] + w1 * nb[2] + w2 * nc[2],
                        ];
                        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                        [n[0] / len, n[1] / len, n[2] / len]
                    };
                    let lambert = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
                    let shade = 0.42 + 0.78 * lambert;
                    depth[at] = z;
                    color[at] = [
                        (texel[0] * shade).min(1.0),
                        (texel[1] * shade).min(1.0),
                        (texel[2] * shade).min(1.0),
                        1.0,
                    ];
                }
            }
        }
    }
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let c = color[((y * SS + sy) * w + x * SS + sx) as usize];
                    for i in 0..3 {
                        sum[i] += c[i] * c[3];
                    }
                    sum[3] += c[3];
                }
            }
            let n = (SS * SS) as f32;
            let alpha = sum[3] / n;
            let at = ((y * width + x) * 4) as usize;
            for i in 0..3 {
                let straight = if sum[3] > 0.0 { sum[i] / sum[3] } else { 0.0 };
                out[at + i] = (straight * 255.0).round() as u8;
            }
            out[at + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// Bilinear, wrapping.
fn sample(texture: &PreviewTexture, u: f32, v: f32) -> [f32; 4] {
    let (tw, th) = (texture.width as f32, texture.height as f32);
    let x = (u.rem_euclid(1.0) * tw - 0.5).max(0.0);
    let y = (v.rem_euclid(1.0) * th - 0.5).max(0.0);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1) % texture.width, (y0 + 1) % texture.height);
    let (fx, fy) = (x.fract(), y.fract());
    let texel = |tx: u32, ty: u32| {
        let at = ((ty.min(texture.height - 1) * texture.width + tx.min(texture.width - 1)) * 4) as usize;
        let p = &texture.rgba[at..at + 4];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]
    };
    let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
    core::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fy
    })
}

/// Writes the preview at `yaw` to a PNG (`outfits preview`); blocks until
/// the outfit has loaded, at most `wait`.
pub fn write_png(key: &str, yaw: f32, path: &std::path::Path, wait: std::time::Duration) -> Result<(), String> {
    let started = std::time::Instant::now();
    let mesh = loop {
        match request(key) {
            PreviewState::Ready(mesh) => break mesh,
            PreviewState::Failed(error) => return Err(error),
            PreviewState::Loading if started.elapsed() > wait => return Err("still loading".into()),
            PreviewState::Loading => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    };
    let (width, height) = (384, 512);
    let rgba = render(&mesh, yaw, width, height);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(&rgba).map_err(|error| error.to_string())?;
    Ok(())
}

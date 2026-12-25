//! Native MW2 models for the Sandbox tools, placed in the existing tool
//! view-model pass. Optional local OBJ overrides use the same pass.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use assets::SANDBOX_TOOL_MODELS;
use bevy::prelude::*;

/// OBJ units (Source units / 39.37, as Blender exports them) to map inches.
const OBJ_TO_INCHES: f32 = 39.37;
/// The view model: where its grip sits in view space (x right, y up, z back)
/// and the vertical field of view it is drawn with.
const VIEW_GRIP: Vec3 = Vec3::new(9.5, -6.3, -25.0);
const VIEW_FOV_Y_DEG: f32 = 52.0;
const VIEW_NEAR: f32 = 1.0;
/// Glow of the gun's lights, idle and while holding a prop.
const GLOW_IDLE: f32 = 0.45;
const GLOW_HOLDING: f32 = 1.0;

/// The mesh in gun space (x forward along the barrel, y left, z up, grip at
/// the origin, inches): position, normal, uv per vertex.
pub struct PhysgunMesh {
    pub vertices: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
    pub diffuse: (u32, u32, Vec<u8>),
    pub glow: (u32, u32, Vec<u8>),
    /// Between the claws, where the beam leaves.
    pub muzzle: Vec3,
}

/// One tool's instances in this frame.
#[derive(Default)]
pub struct ToolModelView {
    pub mesh: Option<Arc<PhysgunMesh>>,
    /// Gun to world for each gun held in the world.
    pub world: Vec<Mat4>,
    /// Gun to view space for the local player's, and its projection.
    pub view_model: Option<Mat4>,
    pub view_clip: Mat4,
    pub glow: f32,
}

/// The two tools share a draw pass. The physics beam uses the P90 muzzle.
#[derive(Resource, Default)]
pub struct PhysgunModelView {
    pub tools: [ToolModelView; 2],
    /// The muzzle of each held gun: the local player's on screen
    /// (normalised device coordinates, y up), everyone else's in the world.
    pub local_muzzle_ndc: Option<Vec2>,
    pub muzzles: Vec<(sim::ClientId, Vec3)>,
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<PhysgunModelView>().add_systems(
        Update,
        place_physguns
            .after(crate::sync_camera_from_presented)
            .after(frame::PresentedPublished)
            .in_set(frame::ClientSet::Present),
    );
}

const PHYSICS: usize = 0;
const PORTAL: usize = 1;

#[derive(Default)]
struct ToolMeshes {
    catalog_id: Option<u64>,
    meshes: [Option<Arc<PhysgunMesh>>; 2],
}

impl ToolMeshes {
    fn refresh(&mut self, weapons: &assets::PreparedWorldWeapons) {
        let identity = Some(weapons.0.identity());
        if self.catalog_id == identity {
            return;
        }
        self.catalog_id = identity;
        let overrides = [
            ("JMOD_PHYSGUN_MODEL", GRAVITY_GUN),
            ("JMOD_PORTALGUN_MODEL", PORTAL_GUN),
        ];
        self.meshes = std::array::from_fn(|tool| {
            let (env, frame) = overrides[tool];
            if let Some(path) = std::env::var_os(env)
                && let Some(mesh) = loaded(SANDBOX_TOOL_MODELS[tool], &PathBuf::from(path), frame)
            {
                return Some(mesh);
            }
            let entry = weapons.0.get(assets::AssetNamespace::Iw4, SANDBOX_TOOL_MODELS[tool])?;
            let mesh = native_mesh(entry, &weapons.1[tool], tool)?;
            diag::info!(World, "sandbox tool: MW2 `{}` ({} triangles)", entry.skel.name, mesh.indices.len() / 3);
            Some(Arc::new(mesh))
        });
    }
}

/// Uses the existing decoded MW2 color maps. The tool pass needs a single
/// texture per mesh, so each LOD0 surface gets a tile in a small atlas.
fn native_mesh(
    entry: &assets::WorldWeaponEntry,
    images: &[Option<Arc<assets::Picture>>],
    tool: usize,
) -> Option<PhysgunMesh> {
    const TILE: u32 = 256;
    let skel = &entry.skel;
    let surfaces = skel.surfaces_for_lod(0);
    let width = TILE * u32::try_from(surfaces.len()).ok()?;
    if width == 0 {
        return None;
    }
    let mut atlas = image::RgbaImage::from_pixel(width, TILE, image::Rgba([87, 94, 102, 255]));
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut textured = 0;
    for (slot, surface) in surfaces.enumerate() {
        let (base, count) = skel.surface_vertex_ranges[surface];
        let (start, len) = skel.surface_index_ranges[surface];
        let offset = slot as u32 * TILE;
        if let Some(image) = images.get(surface).and_then(Option::as_deref)
            && let Ok((w, h, rgba)) = assets::decoded_image_top_level_rgba8(&image.to_image())
            && let Some(rgba) = image::RgbaImage::from_raw(w, h, rgba)
        {
            let tile = image::imageops::resize(&rgba, TILE, TILE, image::imageops::FilterType::Triangle);
            image::imageops::replace(&mut atlas, &tile, offset.into(), 0);
            textured += 1;
        }
        let first = vertices.len() as u32;
        indices.extend(skel.indices[start..start + len].iter().map(|&id| first + id - base as u32));
        for id in base..base + count {
            let [x, y, z] = skel.positions[id];
            let [nx, ny, nz] = skel.normals[id];
            let [u, v] = skel.uvs[id].map(|uv| uv.clamp(0.0, 1.0) * (TILE - 1) as f32 + 0.5);
            vertices.push([x, y, z, nx, ny, nz, (offset as f32 + u) / width as f32, v / TILE as f32]);
        }
    }
    if indices.is_empty() {
        return None;
    }
    let front = vertices.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
    let muzzle = skel.bone_names.iter().position(|n| n == "tag_flash")
        .and_then(|bone| skel.bones.get(bone))
        .map(|bind| Vec3::from_array(bind.trans))
        .filter(|muzzle| (muzzle.x - front).abs() < 8.0)
        .unwrap_or(Vec3::new(front, 0.0, 1.0));
    // The P90 gains a blue cast as the beam engages. The M79 has a warm
    // accent alongside its blue and orange portals.
    let accent = if tool == PHYSICS { [5, 24, 58, 255] } else { [29, 12, 3, 255] };
    diag::info!(World, "sandbox tool: `{}` color maps {textured}/{}", skel.name, width / TILE);
    Some(PhysgunMesh {
        vertices,
        indices,
        diffuse: (width, TILE, atlas.into_raw()),
        glow: (1, 1, accent.to_vec()),
        muzzle,
    })
}

/// How an OBJ sits: its axes as gun space (forward, left, up) and its scale
/// to inches.
#[derive(Clone, Copy)]
struct ObjFrame {
    to_gun: fn([f32; 3]) -> [f32; 3],
    scale: f32,
}

/// The gravity gun's barrel runs along OBJ +z (gun space is (z, x, y)), in
/// Source units / 39.37.
const GRAVITY_GUN: ObjFrame = ObjFrame { to_gun: |v| [v[2], v[0], v[1]], scale: OBJ_TO_INCHES };
/// The portal gun's along OBJ +x with y up (gun space (x, -z, y)), in units.
const PORTAL_GUN: ObjFrame = ObjFrame { to_gun: |v| [v[0], -v[2], v[1]], scale: 1.1 };

fn loaded(what: &str, dir: &Path, frame: ObjFrame) -> Option<Arc<PhysgunMesh>> {
    match load(dir, frame) {
        Ok(mesh) => {
            diag::info!(World, "{what} model: {} triangles", mesh.indices.len() / 3);
            Some(Arc::new(mesh))
        }
        Err(e) => {
            diag::info!(World, "{what} model: {e}");
            None
        }
    }
}

fn load(dir: &Path, frame: ObjFrame) -> Result<PhysgunMesh, String> {
    let obj = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("obj")))
        .ok_or_else(|| format!("no .obj in {}", dir.display()))?;
    let text = std::fs::read_to_string(&obj).map_err(|e| e.to_string())?;
    // OBJ is y up, z toward the viewer; `frame` turns it into gun space
    // (forward, left, up), a rotation, so winding is kept.
    let to_gun = frame.to_gun;
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    let mut vertices: Vec<[f32; 8]> = Vec::new();
    let mut indices = Vec::new();
    let mut seen = std::collections::HashMap::new();
    let (mut diffuse_name, mut glow_name) = (None, None);
    let number = |s: Option<&str>| s.and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => positions.push(to_gun([number(parts.next()), number(parts.next()), number(parts.next())]).map(|c| c * frame.scale)),
            Some("vn") => normals.push(to_gun([number(parts.next()), number(parts.next()), number(parts.next())])),
            Some("vt") => uvs.push([number(parts.next()), 1.0 - number(parts.next())]),
            Some("mtllib") => {
                if let Some(name) = parts.next()
                    && let Ok(mtl) = std::fs::read_to_string(dir.join(name))
                {
                    for line in mtl.lines() {
                        let mut words = line.split_whitespace();
                        match words.next() {
                            Some("map_Kd") => diffuse_name = diffuse_name.or(words.next().map(str::to_owned)),
                            Some("map_Ke") => glow_name = glow_name.or(words.next().map(str::to_owned)),
                            _ => {}
                        }
                    }
                }
            }
            Some("f") => {
                let corners: Vec<u32> = parts
                    .map(|corner| {
                        *seen.entry(corner.to_owned()).or_insert_with(|| {
                            let mut ids = corner.split('/').map(|i| i.parse::<usize>().ok());
                            let (p, t, n) = (ids.next().flatten(), ids.next().flatten(), ids.next().flatten());
                            let pos = p.and_then(|i| positions.get(i - 1)).copied().unwrap_or([0.0; 3]);
                            let uv = t.and_then(|i| uvs.get(i - 1)).copied().unwrap_or([0.0; 2]);
                            let normal = n.and_then(|i| normals.get(i - 1)).copied().unwrap_or([0.0, 0.0, 1.0]);
                            vertices.push([pos[0], pos[1], pos[2], normal[0], normal[1], normal[2], uv[0], uv[1]]);
                            (vertices.len() - 1) as u32
                        })
                    })
                    .collect();
                for i in 1..corners.len().saturating_sub(1) {
                    indices.extend([corners[0], corners[i], corners[i + 1]]);
                }
            }
            _ => {}
        }
    }
    if indices.is_empty() {
        return Err(format!("{} has no faces", obj.display()));
    }
    let image = |name: Option<String>, fallback: [u8; 4]| -> (u32, u32, Vec<u8>) {
        name.and_then(|n| image::open(dir.join(n)).ok())
            .map(|img| {
                let rgba = img.to_rgba8();
                (rgba.width(), rgba.height(), rgba.into_raw())
            })
            .unwrap_or((1, 1, fallback.to_vec()))
    };
    // Between the claws: the middle of everything within 1.5 inches of the
    // barrel's front.
    let front = vertices.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
    let tips: Vec<Vec3> = vertices
        .iter()
        .filter(|v| v[0] >= front - 1.5)
        .map(|v| Vec3::new(v[0], v[1], v[2]))
        .collect();
    let muzzle = tips.iter().copied().sum::<Vec3>() / tips.len().max(1) as f32;
    Ok(PhysgunMesh {
        vertices,
        indices,
        diffuse: image(diffuse_name, [160, 160, 160, 255]),
        glow: image(glow_name, [0, 0, 0, 255]),
        muzzle,
    })
}

/// Gun space (forward, left, up) to view space (x right, y up, z back), with
/// the grip at `VIEW_GRIP`, the barrel turned in a little toward the
/// crosshair, and a slow idle sway.
fn view_model_matrix(time: f32, holding: bool) -> Mat4 {
    let axes = Mat4::from_cols(Vec4::new(0.0, 0.0, -1.0, 0.0), Vec4::new(-1.0, 0.0, 0.0, 0.0), Vec4::Y, Vec4::W);
    let sway = Vec3::new((time * 1.3).sin() * 0.15, (time * 2.1).sin() * 0.12, 0.0);
    let kick = if holding { Vec3::new(0.0, 0.0, 0.6) } else { Vec3::ZERO };
    Mat4::from_translation(VIEW_GRIP + sway + kick) * Mat4::from_rotation_y(4f32.to_radians()) * axes
}

/// The portal gun in view: lower and further out than the gravity gun (it
/// is longer), barrel toward the crosshair, with the same idle sway.
fn portal_view_model_matrix(time: f32) -> Mat4 {
    let axes = Mat4::from_cols(Vec4::new(0.0, 0.0, -1.0, 0.0), Vec4::new(-1.0, 0.0, 0.0, 0.0), Vec4::Y, Vec4::W);
    let sway = Vec3::new((time * 1.3).sin() * 0.15, (time * 2.1).sin() * 0.12, 0.0);
    Mat4::from_translation(PORTAL_VIEW_GRIP + sway) * Mat4::from_rotation_y(2f32.to_radians()) * axes
}

/// Where the portal gun's origin (under its middle) sits in view space.
const PORTAL_VIEW_GRIP: Vec3 = Vec3::new(9.2, -7.1, -26.0);

/// Reverse-Z with no far plane, as the scene's.
fn view_clip(aspect: f32) -> Mat4 {
    let f = 1.0 / (VIEW_FOV_Y_DEG.to_radians() * 0.5).tan();
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, VIEW_NEAR, 0.0),
    )
}

/// A player's gun in the world: low and to the right of their eye, along
/// their aim.
fn world_matrix(ps: &playerstate_iw4::PlayerState) -> Mat4 {
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    let forward = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), -pitch.sin());
    let left = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
    let up = forward.cross(left).normalize_or(Vec3::Z);
    let grip = Vec3::from_array(ps.origin) + Vec3::Z * (ps.view_height_current - 20.0) + forward * 12.0 - left * 11.0;
    Mat4::from_cols(forward.extend(0.0), left.extend(0.0), up.extend(0.0), grip.extend(1.0))
}

#[allow(clippy::too_many_arguments)]
fn place_physguns(
    time: Res<Time>,
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    (skate, faith, portal): (Res<frame::SkateMode>, Option<Res<frame::FaithMode>>, Option<Res<frame::PortalMode>>),
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    weapons: Option<Res<assets::PreparedWorldWeapons>>,
    mut meshes: Local<ToolMeshes>,
    mut view: ResMut<PhysgunModelView>,
) {
    for tool in &mut view.tools {
        tool.world.clear();
        tool.view_model = None;
    }
    view.muzzles.clear();
    view.local_muzzle_ndc = None;
    let Some(snapshot) = presented.snapshot() else {
        return;
    };
    if snapshot.meta.kind != gamemode_iw4::GameModeKind::Sandbox {
        return;
    }
    let Some(weapons) = weapons else {
        return;
    };
    let portal_out = portal.is_some_and(|p| p.active);
    let physgun = &snapshot.meta.sandbox_physgun;
    if !portal_out && physgun.is_empty() {
        return;
    }
    meshes.refresh(&weapons);
    let local_player = presented.player(local.0).filter(|ps| ps.pm_type == 0);
    let third_person = crate::occupancy::third_person::presented_is_third_person(&presented, local.0, false);
    let aspect = windows.single().map(|w| w.width() / w.height().max(1.0)).unwrap_or(16.0 / 9.0);
    let clip = view_clip(aspect);
    let now = time.elapsed_secs();
    if portal_out
        && let Some(ps) = local_player
        && let Some(mesh) = &meshes.meshes[PORTAL]
    {
        let tool = &mut view.tools[PORTAL];
        tool.mesh = Some(mesh.clone());
        tool.glow = GLOW_IDLE;
        if third_person {
            tool.world.push(world_matrix(ps));
        } else {
            tool.view_model = Some(portal_view_model_matrix(now));
            tool.view_clip = clip;
        }
    }

    let Some(mesh) = &meshes.meshes[PHYSICS] else {
        return;
    };
    let busy = portal_out || skate.active || faith.is_some_and(|f| f.active);
    let holding = snapshot.meta.sandbox_props.iter().any(|p| p.held_by == Some(local.0));
    let gun_out = |id: sim::ClientId, ps: &playerstate_iw4::PlayerState| {
        ps.pm_type == 0 && ps.weapon == 0 && physgun.contains(&id)
    };
    for (id, ps) in &snapshot.players {
        let ps = presented.player(*id).unwrap_or(ps);
        if !gun_out(*id, ps) || (*id == local.0 && (!third_person || busy)) {
            continue;
        }
        let model = world_matrix(ps);
        view.muzzles.push((*id, model.transform_point3(mesh.muzzle)));
        view.tools[PHYSICS].world.push(model);
    }
    if !third_person && !busy && local_player.is_some_and(|ps| gun_out(local.0, ps)) {
        let model = view_model_matrix(now, holding);
        let tip = clip * model * mesh.muzzle.extend(1.0);
        if tip.w > 1e-3 {
            view.local_muzzle_ndc = Some(Vec2::new(tip.x / tip.w, tip.y / tip.w));
        }
        view.tools[PHYSICS].view_model = Some(model);
        view.tools[PHYSICS].view_clip = clip;
    }
    view.tools[PHYSICS].glow = if holding { GLOW_HOLDING } else { GLOW_IDLE };
    view.tools[PHYSICS].mesh = Some(mesh.clone());
}

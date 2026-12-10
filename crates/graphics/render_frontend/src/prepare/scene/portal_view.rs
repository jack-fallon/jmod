//! See-through portals (`portalgun`). The renderer draws one scene view a
//! frame, so while a portal is on screen frames alternate: the player's view
//! into the scene image the window shows (`quality`'s off-screen target), then
//! the view out of the other portal into a second image. That second view is
//! the player's camera carried through the portal pair (the eye ends up behind
//! the exit portal's wall), with the near plane pushed out to the exit portal
//! so the wall itself is not drawn. A full-screen quad over the scene image
//! (`portal_view.wgsl`) shows the second image wherever the player's ray
//! through a pixel meets the portal's oval. The scene updates at half rate
//! while a portal shows; with none in view, every frame is the player's.

use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    image::ImageSampler,
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureFormat},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d, Material2dPlugin},
};
use frame::{PORTAL_HALF_HEIGHT, PORTAL_HALF_WIDTH, PortalMode, PortalPlacement};
use render_scene::RZnearDvar;

use crate::prepare::scene::camera::{FlyCamera, FpvLens};

const SHADER_PATH: &str = "embedded://render_frontend/prepare/scene/portal_view.wgsl";

pub(crate) fn register(app: &mut App) {
    bevy::asset::embedded_asset!(app, "portal_view.wgsl");
    app.add_plugins(Material2dPlugin::<PortalViewMaterial>::default())
        .init_resource::<PortalView>()
        .add_systems(First, restore_player_camera)
        .add_systems(
            Update,
            aim_portal_view
                .after(render_anim::sync_camera_from_presented)
                .after(super::quality::sync_graphics_quality)
                .before(super::view_parms::stamp_prepared_scene_view),
        );
}

/// Whether the scene must render off screen for portals (so `quality` keeps
/// its scene image even at full render scale).
pub(crate) fn portals_want_offscreen(mode: &PortalMode) -> bool {
    mode.active && mode.portals.iter().any(Option::is_some)
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(crate) struct PortalViewMaterial {
    #[uniform(0)]
    params: PortalViewParams,
    #[texture(1)]
    #[sampler(2)]
    view: Option<Handle<Image>>,
}

#[derive(ShaderType, Debug, Clone, Copy, Default)]
struct PortalViewParams {
    eye: Vec4,
    forward: Vec4,
    right: Vec4,
    up: Vec4,
    lens: Vec4,
    origin: Vec4,
    p_right: Vec4,
    p_up: Vec4,
    p_normal: Vec4,
    size: Vec4,
}

impl Material2d for PortalViewMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_PATH.into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }
}

#[derive(Component)]
struct PortalViewCanvas;

/// The player's camera for a frame: where it was and how it looked.
#[derive(Clone, Copy)]
struct Pose {
    transform: Transform,
    tan: Vec2,
}

#[derive(Resource, Default)]
struct PortalView {
    image: Option<Handle<Image>>,
    size: UVec2,
    material: Option<Handle<PortalViewMaterial>>,
    frame: u64,
    /// The player's camera the scene image was last drawn with.
    main: Option<Pose>,
    /// The portal whose far side the second image holds (none yet).
    shown: Option<usize>,
    /// This frame drew the far side: the player's camera to put back.
    restore: Option<Transform>,
    /// `r_znear` as it was before a far-side frame changed it.
    znear: Option<f32>,
}

/// Puts the player's camera back first thing after a far-side frame, so
/// nothing else this frame (sound, HUD markers) sees the borrowed camera.
fn restore_player_camera(
    mut view: ResMut<PortalView>,
    mut mode: Option<ResMut<PortalMode>>,
    mut znear: ResMut<RZnearDvar>,
    mut hosts: Query<(&mut Transform, &mut GlobalTransform), (With<FlyCamera>, Without<FpvLens>)>,
    mut lenses: Query<(&Transform, &mut GlobalTransform), (With<FpvLens>, Without<FlyCamera>)>,
) {
    if let Some(mode) = mode.as_deref_mut() {
        mode.virtual_frame = false;
    }
    if let Some(value) = view.znear.take() {
        znear.value = value;
    }
    let Some(transform) = view.restore.take() else {
        return;
    };
    for (mut t, mut g) in &mut hosts {
        *t = transform;
        *g = GlobalTransform::from(transform);
    }
    // The lens rides on the camera: its world place follows now, not after
    // this frame's propagation.
    for (local, mut g) in &mut lenses {
        *g = GlobalTransform::from(transform).mul_transform(*local);
    }
}

#[allow(clippy::too_many_arguments)]
fn aim_portal_view(
    mut commands: Commands,
    mut view: ResMut<PortalView>,
    mode: Option<ResMut<PortalMode>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PortalViewMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut znear: ResMut<RZnearDvar>,
    mut hosts: Query<&mut Transform, (With<FlyCamera>, Without<PortalViewCanvas>)>,
    mut lenses: Query<(&mut RenderTarget, &Projection), With<FpvLens>>,
    mut canvases: Query<(Entity, &mut Transform, &mut Visibility), (With<PortalViewCanvas>, Without<FlyCamera>)>,
) {
    let view = &mut *view;
    view.frame += 1;
    let Some(mut mode) = mode else {
        return;
    };
    let (Ok(window), Ok(mut host), Ok((mut target, projection))) = (windows.single(), hosts.single_mut(), lenses.single_mut()) else {
        return;
    };
    // Only while `quality` draws the scene off screen (the portal gun is out).
    let Some(scene_image) = target.as_image().cloned().filter(|_| portals_want_offscreen(&mode)) else {
        for (entity, ..) in &mut canvases {
            commands.entity(entity).despawn();
        }
        view.main = None;
        view.shown = None;
        return;
    };
    let Projection::Perspective(lens) = projection else {
        return;
    };
    let tan_v = (lens.fov * 0.5).tan();
    let aspect = if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { window.width() / window.height().max(1.0) };
    let tan = Vec2::new(tan_v * aspect, tan_v);

    // The far side's image, the scene image's size.
    let size = images.get(&scene_image).map_or(UVec2::ONE, |i| i.size());
    let image = match view.image.clone() {
        Some(image) => {
            if view.size != size
                && let Some(mut canvas) = images.get_mut(&image)
            {
                canvas.resize(Extent3d { width: size.x, height: size.y, ..default() });
            }
            image
        }
        None => {
            let mut canvas = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb));
            canvas.sampler = ImageSampler::linear();
            let image = images.add(canvas);
            view.image = Some(image.clone());
            image
        }
    };
    let resized = view.size != size;
    view.size = size;

    // Which portal to see through: in view, both open, nearest the middle.
    let player = *host;
    let pick = (0..2)
        .filter(|&i| mode.visible[i] && mode.portals[i].is_some() && mode.portals[1 - i].is_some())
        .min_by(|&a, &b| {
            let off = |i: usize| {
                let to = mode.portals[i].map_or(Vec3::ZERO, |p| p.centre()) - player.translation;
                -to.normalize_or_zero().dot(*player.forward())
            };
            off(a).total_cmp(&off(b))
        });

    let far_side = pick.is_some() && view.frame % 2 == 1 && view.main.is_some();
    if let (true, Some(i), Some(main)) = (far_side, pick, view.main) {
        let (from, to) = (mode.portals[i].unwrap_or(placeholder()), mode.portals[1 - i].unwrap_or(placeholder()));
        let carried = carry_transform(&from, &to, &main.transform);
        // Near plane out to the exit portal, so its wall is not drawn.
        let forward = *carried.forward();
        let nearest = [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .iter()
            .map(|&(a, b)| {
                let q = to.centre() + to.right_vec() * (a * PORTAL_HALF_WIDTH) + to.up_vec() * (b * PORTAL_HALF_HEIGHT);
                (q - carried.translation).dot(forward)
            })
            .fold(f32::INFINITY, f32::min);
        view.znear = Some(znear.value);
        znear.value = znear.value.max(nearest - 4.0);
        view.restore = Some(player);
        *host = carried;
        *target = RenderTarget::Image(image.clone().into());
        view.shown = Some(i);
        mode.virtual_frame = true;
    } else {
        view.main = Some(Pose { transform: player, tan });
    }

    // The quad over the scene image: the far side inside the portal's oval,
    // as seen from the camera the scene image was drawn with.
    let shown = pick.filter(|&i| view.shown == Some(i));
    let mut params = PortalViewParams::default();
    if let (Some(i), Some(main)) = (shown, view.main)
        && let Some(portal) = mode.portals[i]
    {
        let t = main.transform;
        params = PortalViewParams {
            eye: t.translation.extend(1.0),
            forward: t.forward().extend(0.0),
            right: t.right().extend(0.0),
            up: t.up().extend(0.0),
            lens: Vec4::new(main.tan.x, main.tan.y, 1.0, 0.0),
            origin: (portal.centre() + portal.normal_vec() * 0.5).extend(1.0),
            p_right: portal.right_vec().extend(0.0),
            p_up: portal.up_vec().extend(0.0),
            p_normal: portal.normal_vec().extend(0.0),
            size: Vec4::new(PORTAL_HALF_WIDTH, PORTAL_HALF_HEIGHT, 0.0, 0.0),
        };
    }
    let material = match view.material.clone() {
        Some(material) => {
            if let Some(mut m) = materials.get_mut(&material) {
                m.params = params;
                if resized || m.view.as_ref() != Some(&image) {
                    m.view = Some(image.clone());
                }
            }
            material
        }
        None => {
            let material = materials.add(PortalViewMaterial { params, view: Some(image.clone()) });
            view.material = Some(material.clone());
            material
        }
    };
    let display = Vec3::new(window.width(), window.height(), 1.0);
    if canvases.is_empty() {
        commands.spawn((
            Mesh2d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial2d(material),
            Transform::from_translation(Vec3::Z).with_scale(display),
            PortalViewCanvas,
            RenderLayers::layer(super::quality::UPSCALE_LAYER),
        ));
    } else {
        for (_, mut transform, mut visibility) in &mut canvases {
            if transform.scale != display {
                transform.scale = display;
            }
            *visibility = Visibility::Inherited;
        }
    }
}

fn placeholder() -> PortalPlacement {
    PortalPlacement { origin: [0.0; 3], normal: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0] }
}

/// The player's camera carried through `from` and out of `to`.
fn carry_transform(from: &PortalPlacement, to: &PortalPlacement, t: &Transform) -> Transform {
    let basis = Mat3::from_cols(
        frame::carry_direction(from, to, Vec3::X),
        frame::carry_direction(from, to, Vec3::Y),
        frame::carry_direction(from, to, Vec3::Z),
    );
    Transform {
        translation: frame::carry_point(from, to, t.translation),
        rotation: (Quat::from_mat3(&basis) * t.rotation).normalize(),
        scale: t.scale,
    }
}

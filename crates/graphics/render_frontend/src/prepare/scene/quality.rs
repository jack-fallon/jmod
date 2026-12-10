use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat},
    window::{PrimaryWindow, WindowRef},
};

use crate::assemble::drawsurf::dof::{DofDvars, GlowDvars};
use crate::prepare::scene::camera::FpvLens;
use crate::prepare::scene::smodel_geom_cache::{LodRampDvar, LodRampSkinnedDvar};

pub(crate) const UPSCALE_LAYER: usize = 31;

#[derive(Resource, Default)]
pub(crate) struct SceneScaleTarget {
    image: Option<Handle<Image>>,
    size: UVec2,
    /// Draws the scene image onto the window, ignoring its alpha.
    material: Option<Handle<ColorMaterial>>,
}

#[derive(Component)]
pub(crate) struct SceneScaleCanvas;

#[derive(Component)]
pub(crate) struct SceneScaleCamera;

pub(crate) fn register(app: &mut App) {
    app.init_resource::<SceneScaleTarget>().add_systems(
        Update,
        sync_graphics_quality.after(super::spawn::spawn_world_finish),
    );
}

pub(crate) fn sync_graphics_quality(
    mut commands: Commands,
    settings: Res<frame::GameSettings>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut target: ResMut<SceneScaleTarget>,
    mut scene_cameras: Query<(&mut RenderTarget, &mut Projection), With<FpvLens>>,
    mut canvases: Query<(Entity, &mut Transform), With<SceneScaleCanvas>>,
    mut quad: (ResMut<Assets<Mesh>>, ResMut<Assets<ColorMaterial>>),
    scale_cameras: Query<Entity, With<SceneScaleCamera>>,
    mut sm_enable: ResMut<render_scene::SmEnableDvar>,
    mut sm_sun_enable: ResMut<render_scene::SmSunEnableDvar>,
    mut post_fx: (ResMut<DofDvars>, ResMut<GlowDvars>),
    mut lod: (ResMut<LodRampDvar>, ResMut<LodRampSkinnedDvar>),
    portals: Option<Res<frame::PortalMode>>,
) {
    // Applied on change only, so the r_dof/r_glow/r_lod debug commands keep
    // their value until the player next touches the menu option.
    if settings.is_changed() {
        post_fx.0.enable = settings.depth_of_field;
        post_fx.1.enable = settings.glow;
        let scale = settings.model_detail.lod_distance_scale();
        let bias = scale.map(|_| 0.0);
        (lod.0.scale_mid, lod.0.bias_mid, lod.0.scale_last) = (scale, bias, scale);
        (lod.1.scale_mid, lod.1.bias_mid, lod.1.scale_last) = (scale, bias, scale);
    }

    let shadows = Some(settings.shadows);
    if sm_enable.enabled != shadows {
        sm_enable.enabled = shadows;
    }
    if sm_sun_enable.enabled != shadows {
        sm_sun_enable.enabled = shadows;
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let mut scale = settings.render_scale.clamp(
        frame::GameSettings::RENDER_SCALE_MIN,
        frame::GameSettings::RENDER_SCALE_MAX,
    );
    // Fullscreen resolution and render scale both constrain the same scene
    // image. The compositor and portal view share that image.
    let rows = window.physical_height().max(1);
    if settings.fullscreen && settings.resolution.height > 0 {
        scale = scale.min(settings.resolution.height as f32 / rows as f32);
    }
    // Open portals need the scene off screen too: their far side is drawn
    // into a second image between the player's frames (`portal_view`).
    let portals = portals.as_deref().is_some_and(super::portal_view::portals_want_offscreen);
    if scale >= 0.999 && !portals {
        for (mut camera_target, mut projection) in &mut scene_cameras {
            if matches!(*camera_target, RenderTarget::Image(_)) {
                *camera_target = RenderTarget::Window(WindowRef::Primary);
                projection.set_changed();
            }
        }
        for (entity, _) in &mut canvases {
            commands.entity(entity).despawn();
        }
        for entity in &scale_cameras {
            commands.entity(entity).despawn();
        }
        return;
    }

    // Loading/menu cameras render directly to the window and may use a
    // different MSAA count. Do not install the scene upscaler until the FPV
    // camera exists, or those unrelated cameras can be forced into the
    // low-resolution colour target's attachment layout.
    if scene_cameras.is_empty() {
        for (entity, _) in &mut canvases {
            commands.entity(entity).despawn();
        }
        for entity in &scale_cameras {
            commands.entity(entity).despawn();
        }
        return;
    }

    let size = UVec2::new(
        ((window.physical_width() as f32 * scale).round() as u32).max(1),
        ((window.physical_height() as f32 * scale).round() as u32).max(1),
    );
    let image = match target.image.clone() {
        Some(image) => {
            if target.size != size
                && let Some(mut canvas) = images.get_mut(&image)
            {
                canvas.resize(Extent3d {
                    width: size.x,
                    height: size.y,
                    ..default()
                });
            }
            image
        }
        None => {
            let mut canvas = Image::new_target_texture(
                size.x,
                size.y,
                TextureFormat::Rgba8Unorm,
                Some(TextureFormat::Rgba8UnormSrgb),
            );
            canvas.sampler = ImageSampler::linear();
            let image = images.add(canvas);
            target.image = Some(image.clone());
            image
        }
    };
    // A resize makes a new GPU texture; the material must be rebuilt to draw
    // it, or the window keeps showing the old one (a frozen picture).
    let resized = target.size != size;
    target.size = size;

    let image_scale = size.y as f32 / window.height().max(1.0);
    for (mut camera_target, mut projection) in &mut scene_cameras {
        let already_targeted = matches!(
            &*camera_target,
            RenderTarget::Image(current) if current.handle == image && current.scale_factor == image_scale
        );
        if !already_targeted {
            *camera_target = RenderTarget::Image(bevy::camera::ImageRenderTarget {
                handle: image.clone(),
                scale_factor: image_scale,
            });
            projection.set_changed();
        }
    }

    // Opaque, not a sprite: a sprite blends by the image's alpha over the
    // black clear, and the scene leaves alpha 0 where the sky and some HUD
    // quads (the compass ring's backing) draw — those came out black. The
    // window shows a full-size scene the same way, alpha ignored.
    let (meshes, materials) = (&mut quad.0, &mut quad.1);
    let material = match target.material.clone() {
        Some(material) => {
            if let Some(mut m) = materials.get_mut(&material)
                && (resized || m.texture.as_ref() != Some(&image))
            {
                m.texture = Some(image.clone());
            }
            material
        }
        None => {
            let material = materials.add(ColorMaterial {
                texture: Some(image.clone()),
                alpha_mode: bevy::sprite_render::AlphaMode2d::Opaque,
                ..default()
            });
            target.material = Some(material.clone());
            material
        }
    };
    let display = Vec3::new(window.width(), window.height(), 1.0);
    if canvases.is_empty() {
        commands.spawn((
            Mesh2d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial2d(material),
            Transform::from_scale(display),
            SceneScaleCanvas,
            RenderLayers::layer(UPSCALE_LAYER),
        ));
    } else {
        for (_, mut transform) in &mut canvases {
            if transform.scale != display {
                transform.scale = display;
            }
        }
    }

    // Keep the default Msaa: Bevy caches one Camera2d depth texture per render
    // target, sized by whichever window Camera2d is prepared first, and the UI
    // overlay cameras use the default sample count. A mismatch here fails wgpu
    // validation with differing depth/colour attachment sample counts.
    if scale_cameras.is_empty() {
        commands.spawn((
            Camera2d,
            Camera {
                order: 1,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            SceneScaleCamera,
            RenderLayers::layer(UPSCALE_LAYER),
        ));
    }
}

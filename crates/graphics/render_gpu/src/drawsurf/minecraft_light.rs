//! Minecraft lighting on MW2 draws. While a Minecraft world stands in for the
//! map, every exact material pass finds the block each pixel is in, reads the
//! sky and block light there from a volume around the player, and applies
//! the world's lightmap and fog to its colour, so players, weapons and the
//! view model are lit by the day and night of the world around them.
use std::num::NonZeroU64;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{sampler, texture_3d, uniform_buffer_sized};
use bevy::render::render_resource::{
    AddressMode, BindGroup, BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer,
    BufferBinding, BufferDescriptor, BufferUsages, Extent3d, FilterMode, Origin3d, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, TexelCopyBufferLayout,
    TexelCopyTextureInfo, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat,
    TextureSampleType, TextureUsages, TextureViewDescriptor,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{Render, RenderApp, RenderSystems};

use super::exact_pipeline::ExactPipelineRegistry;
use super::minecraft_world::MinecraftWorldFrame;

pub(super) const MINECRAFT_GROUP: usize = 2;
/// Blocks on a side of the light volume, as `render_anim`'s `LIGHT_VOLUME`.
pub const MINECRAFT_LIGHT_VOLUME: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct McLight {
    world_rel_from_clip: [f32; 16],
    /// The same for view model draws, which have their own projection.
    viewmodel_rel_from_clip: [f32; 16],
    /// View origin in map units; `w` is 1 while the lighting applies.
    view_origin: [f32; 4],
    /// The block at map origin.
    block_origin: [f32; 4],
    /// The light volume's first block; `w` is its size.
    volume: [f32; 4],
    /// MinecraftOSS's environment uniform.
    environment: [[f32; 4]; 16],
    /// Studio's ground snow: `x` how much lies (0 none); `y` the overcast sky.
    snow: [f32; 4],
}

const LIGHT_SIZE: u64 = std::mem::size_of::<McLight>() as u64;

pub(super) fn layout_descriptor() -> BindGroupLayoutDescriptor {
    let both = ShaderStages::VERTEX_FRAGMENT;
    let fragment = ShaderStages::FRAGMENT;
    BindGroupLayoutDescriptor::new(
        "jmod_minecraft_light",
        &[
            uniform_buffer_sized(false, NonZeroU64::new(LIGHT_SIZE))
                .visibility(both)
                .build(0, both),
            texture_3d(TextureSampleType::Float { filterable: true })
                .visibility(fragment)
                .build(1, fragment),
            sampler(SamplerBindingType::Filtering)
                .visibility(fragment)
                .build(2, fragment),
        ],
    )
}

/// The camera passes bind `camera`; shadow passes bind `off`, which leaves
/// colour untouched.
#[derive(Resource, Default)]
pub struct MinecraftLightGpu {
    /// The neutral light is uploaded once when Minecraft is not running,
    /// not every frame.
    idle_written: bool,
    resources: Option<Resources>,
}

struct Resources {
    camera_view: Buffer,
    volume: bevy::render::render_resource::Texture,
    volume_held: Option<Arc<([i32; 3], Vec<u8>)>>,
    volume_corner: [i32; 3],
    /// The roof map the volume texture holds while Minecraft is off.
    roof_held: Option<Arc<render_frame::roof_map::RoofMap>>,
    camera: BindGroup,
    off: BindGroup,
}

impl MinecraftLightGpu {
    pub(super) fn camera(&self) -> Option<&BindGroup> {
        self.resources.as_ref().map(|r| &r.camera)
    }

    pub(super) fn off(&self) -> Option<&BindGroup> {
        self.resources.as_ref().map(|r| &r.off)
    }
}

pub(super) fn register(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<MinecraftLightGpu>()
        .add_systems(Render, prepare_light.in_set(RenderSystems::PrepareResources));
}

fn view_buffer(device: &RenderDevice, label: &'static str) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: LIGHT_SIZE,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create(device: &RenderDevice, queue: &RenderQueue, registry: &ExactPipelineRegistry) -> Resources {
    let n = MINECRAFT_LIGHT_VOLUME;
    let volume = device.create_texture(&TextureDescriptor {
        label: Some("jmod_minecraft_light_volume"),
        size: Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D3,
        format: TextureFormat::Rg8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let volume_view = volume.create_view(&TextureViewDescriptor::default());
    let sampler: Sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("jmod_minecraft_light_volume"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        address_mode_w: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    let camera_view = view_buffer(device, "jmod_minecraft_light_camera");
    let off_view = view_buffer(device, "jmod_minecraft_light_off");
    queue.write_buffer(&off_view, 0, bytemuck::bytes_of(&McLight::default()));
    queue.write_buffer(&camera_view, 0, bytemuck::bytes_of(&McLight::default()));
    let layout = registry.bind_group_layout(device, &layout_descriptor());
    let bind = |view: &Buffer| {
        device.create_bind_group(
            "jmod_minecraft_light",
            &layout,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::Buffer(BufferBinding {
                        buffer: view,
                        offset: 0,
                        size: None,
                    }),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&volume_view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        )
    };
    let camera = bind(&camera_view);
    let off = bind(&off_view);
    Resources {
        camera_view,
        volume,
        volume_held: None,
        volume_corner: [0; 3],
        roof_held: None,
        camera,
        off,
    }
}

fn prepare_light(
    world: Res<MinecraftWorldFrame>,
    frame: Option<Res<super::PublishedRenderFrame>>,
    registry: Res<ExactPipelineRegistry>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut gpu: ResMut<MinecraftLightGpu>,
) {
    let resources = gpu
        .resources
        .get_or_insert_with(|| create(&device, &queue, &registry));
    let mut light = McLight::default();
    let exec = frame.as_ref().map(|frame| &frame.exec_frame);
    if world.active
        && let Some(exec) = exec
        && let Some(clip_from_world) = exec.clip_from_world
    {
        if let Some(volume) = world.light_volume.clone()
            && resources
                .volume_held
                .as_ref()
                .is_none_or(|held| !Arc::ptr_eq(held, &volume))
        {
            let n = MINECRAFT_LIGHT_VOLUME;
            if volume.1.len() >= (n * n * n * 2) as usize {
                queue.write_texture(
                    TexelCopyTextureInfo {
                        texture: &resources.volume,
                        mip_level: 0,
                        origin: Origin3d::ZERO,
                        aspect: TextureAspect::All,
                    },
                    &volume.1,
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(n * 2),
                        rows_per_image: Some(n),
                    },
                    Extent3d {
                        width: n,
                        height: n,
                        depth_or_array_layers: n,
                    },
                );
                resources.volume_corner = volume.0;
                resources.roof_held = None;
            }
            resources.volume_held = Some(volume);
        }
        let origin = exec.view_origin;
        let clip_from_rel = clip_from_world * Mat4::from_translation(origin);
        light.world_rel_from_clip = clip_from_rel.inverse().to_cols_array();
        let viewmodel_clip_from_world = exec.viewmodel_clip_from_world.unwrap_or(clip_from_world);
        light.viewmodel_rel_from_clip = (viewmodel_clip_from_world * Mat4::from_translation(origin))
            .inverse()
            .to_cols_array();
        // Without a volume yet, the pixel light is the eye's.
        let lit = resources.volume_held.is_some();
        light.view_origin = [origin.x, origin.y, origin.z, if lit { 1.0 } else { 2.0 }];
        light.block_origin = [
            world.origin[0] as f32,
            world.origin[1] as f32,
            world.origin[2] as f32,
            0.0,
        ];
        let c = resources.volume_corner;
        light.volume = [
            c[0] as f32,
            c[1] as f32,
            c[2] as f32,
            MINECRAFT_LIGHT_VOLUME as f32,
        ];
        light.environment = world.environment;
        // The eye's light, for passes before the volume arrives.
        light.environment[3][3] = world.eye_light[0];
        light.block_origin[3] = world.eye_light[1];
    } else if !world.active {
        resources.volume_held = None;
        let snow = render_frame::ground_snow::get();
        let overcast = render_frame::overcast::get();
        if (snow > 0.0 || overcast > 0.0)
            && let Some(exec) = exec
            && let Some(clip_from_world) = exec.clip_from_world
        {
            // No Minecraft light (mode 0), but the pixel's place for the snow.
            let origin = exec.view_origin;
            light.world_rel_from_clip = (clip_from_world * Mat4::from_translation(origin))
                .inverse()
                .to_cols_array();
            let viewmodel_clip_from_world = exec.viewmodel_clip_from_world.unwrap_or(clip_from_world);
            light.viewmodel_rel_from_clip = (viewmodel_clip_from_world * Mat4::from_translation(origin))
                .inverse()
                .to_cols_array();
            light.view_origin = [origin.x, origin.y, origin.z, 0.0];
            light.snow[0] = snow;
            light.snow[1] = overcast;
            // The roof map, packed into the (idle) light volume: snow stays
            // off what is under a roof.
            let roof = render_frame::roof_map::get();
            if let Some(resources) = gpu.resources.as_mut() {
                if let Some(map) = roof.as_ref()
                    && resources.roof_held.as_ref().is_none_or(|held| !Arc::ptr_eq(held, map))
                {
                    upload_roof(&queue, &resources.volume, map);
                    resources.roof_held = Some(map.clone());
                }
                if let Some(map) = resources.roof_held.as_ref().filter(|_| roof.is_some()) {
                    light.volume = [map.origin[0], map.origin[1], map.texel, 1.0];
                }
            }
            gpu.idle_written = false;
            if let Some(resources) = gpu.resources.as_ref() {
                queue.write_buffer(&resources.camera_view, 0, bytemuck::bytes_of(&light));
            }
            return;
        }
        if gpu.idle_written {
            return;
        }
    }
    gpu.idle_written = !world.active;
    let Some(resources) = gpu.resources.as_ref() else {
        return;
    };
    queue.write_buffer(&resources.camera_view, 0, bytemuck::bytes_of(&light));
}

/// Texel (i, j) of the 512² roof map is volume texel (i % 64, j % 64,
/// i / 64 + 8 * (j / 64)); a height is two bytes, high first.
fn upload_roof(queue: &RenderQueue, volume: &bevy::render::render_resource::Texture, map: &render_frame::roof_map::RoofMap) {
    use render_frame::roof_map::SIZE;
    let n = MINECRAFT_LIGHT_VOLUME as usize;
    if map.snow.len() < SIZE * SIZE || SIZE != n * 8 {
        return;
    }
    let mut bytes = vec![0u8; n * n * n * 2];
    for j in 0..SIZE {
        for i in 0..SIZE {
            let h = map.snow[j * SIZE + i];
            let (x, y, z) = (i % n, j % n, i / n + 8 * (j / n));
            let at = ((z * n + y) * n + x) * 2;
            bytes[at] = (h >> 8) as u8;
            bytes[at + 1] = (h & 0xff) as u8;
        }
    }
    queue.write_texture(
        TexelCopyTextureInfo { texture: volume, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All },
        &bytes,
        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n as u32 * 2), rows_per_image: Some(n as u32) },
        Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: n as u32 },
    );
}

const HOOK_WGSL: &str = r#"
struct McLight {
    world_rel_from_clip: mat4x4<f32>,
    viewmodel_rel_from_clip: mat4x4<f32>,
    view_origin: vec4<f32>,
    block_origin: vec4<f32>,
    volume: vec4<f32>,
    environment: array<vec4<f32>, 16>,
    snow: vec4<f32>,
}
@group(2) @binding(0) var<uniform> mc_light: McLight;
@group(2) @binding(1) var mc_volume: texture_3d<f32>;
@group(2) @binding(2) var mc_volume_sampler: sampler;

fn mc_light_brightness(level: f32) -> f32 {
    return level / (4.0 - 3.0 * level);
}

// MinecraftOSS's port of 26.3 lightmap.fsh.
fn mc_lightmap(sky_level: f32, block_level: f32) -> vec3<f32> {
    let ambient = mc_light.environment[14];
    let sky_light = mc_light.environment[6];
    let block_tint = mc_light.environment[15];
    let sky = sky_level / 15.0;
    let block = block_level / 15.0;
    var color = ambient.rgb;
    color += sky_light.rgb * (mc_light_brightness(sky) * sky_light.w);
    let parabolic = (2.0 * block - 1.0) * (2.0 * block - 1.0);
    let block_color = mix(block_tint.rgb, vec3<f32>(1.0), 0.9 * parabolic);
    color += block_color * (mc_light_brightness(block) * block_tint.w);
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    let greatest = max(color.r, max(color.g, color.b));
    let inverted = 1.0 - greatest;
    let gamma = color * ((1.0 - inverted * inverted * inverted * inverted) / max(greatest, 0.00001));
    // Models take the Moody brightness, which leaves daylight alone and keeps
    // dark places dark; the terrain keeps the default brightness.
    return mix(color, gamma, 0.0);
}

fn mc_linear_fog(distance: f32, start: f32, end: f32) -> f32 {
    if distance <= start { return 0.0; }
    if distance >= end { return 1.0; }
    return (distance - start) / (end - start);
}

// 26.3 fog.glsl: spherical environment fog or cylindrical render fog.
fn mc_fog(pos: vec3<f32>) -> f32 {
    let distances = mc_light.environment[13];
    let spherical = length(pos);
    let cylindrical = max(length(pos.xz), abs(pos.y));
    return max(
        mc_linear_fog(spherical, distances.x, distances.y),
        mc_linear_fog(cylindrical, distances.z, distances.w),
    );
}

struct McPixel {
    p: vec3<f32>,
    n: vec3<f32>,
    view_model: f32,
    // From the eye towards the pixel, unit length; with `far` 1 the pixel is
    // at infinity (the sky, drawn on the far plane) and `p` is not to be used.
    dir: vec3<f32>,
    far: f32,
}

// View model pixels sit in the nearest band of window depth.
// False in model shaders: snow from a pixel's facet normal makes a
// soldier's curved surfaces look faceted, so models stay clear.
const MC_SNOW_ON: bool = true;

const MC_VIEWMODEL_DEPTH: f32 = 1.0 - 0.015625;

// Taken on entry, where derivatives are in uniform control flow: the pixel in
// map space and its surface normal, facing the eye. `clip` is the vertex
// clip position and `depth` the window depth, which tells view model pixels,
// projected their own way, from the rest.
fn mc_enter(clip: vec4<f32>, depth: f32) -> McPixel {
    var h = mc_light.world_rel_from_clip * clip;
    var view_model = 0.0;
    if depth > MC_VIEWMODEL_DEPTH {
        h = mc_light.viewmodel_rel_from_clip * clip;
        view_model = 1.0;
    }
    let rel = h.xyz / h.w;
    var n = cross(dpdx(rel), dpdy(rel));
    if dot(n, rel) > 0.0 {
        n = -n;
    }
    let toward = h.xyz * select(1.0, -1.0, h.w < 0.0);
    let dir = toward / max(length(toward), 1e-20);
    let far = select(0.0, 1.0, abs(h.w) <= length(h.xyz) * 1e-6 || !(length(rel) < 1e9));
    return McPixel(mc_light.view_origin.xyz + rel, n, view_model, dir, far);
}

fn mc_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn mc_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mc_hash(i), mc_hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(mc_hash(i + vec2<f32>(0.0, 1.0)), mc_hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// Something solid over this point (a roof, a ceiling, a porch): the roof map
// in the light volume while Minecraft is off (`volume.w` is 1).
fn mc_under_roof(p: vec3<f32>) -> bool {
    let map = mc_light.volume;
    if map.w < 0.5 {
        return false;
    }
    let t = (p.xy - map.xy) / map.z;
    if any(t < vec2<f32>(0.0)) || any(t >= vec2<f32>(512.0)) {
        return false;
    }
    let i = vec2<i32>(t);
    let c = vec3<i32>(i.x % 64, i.y % 64, i.x / 64 + 8 * (i.y / 64));
    let b = round(textureLoad(mc_volume, c, 0).rg * 255.0);
    let h = b.x * 256.0 + b.y;
    if h < 0.5 {
        return false;
    }
    // 48: a ceiling is 90+ over its floor, while a lawn can lie 25 under the
    // paving beside it (Nuketown's), which is no roof.
    return p.z < h - 32768.0 - 48.0;
}

// Snow on whatever faces up, thicker the flatter it is, in drifts. Its
// brightness follows the lit colour's, so shade and lightmaps still show.
fn mc_snow(px: McPixel, colour: vec4<f32>) -> vec4<f32> {
    let amount = mc_light.snow.x;
    let len = length(px.n);
    if !MC_SNOW_ON || amount <= 0.0 || px.view_model > 0.5 || len < 1e-12 {
        return colour;
    }
    let up = px.n.z / len;
    if mc_under_roof(px.p) {
        return colour;
    }
    let drift = mc_noise(px.p.xy / 96.0) * 0.6 + mc_noise(px.p.xy / 23.0) * 0.4;
    let edge = mix(0.95, 0.35, amount) + (drift - 0.5) * 0.3;
    // Steep rock gets a light frosting, so far cliffs don't read as desert.
    // Patchy (snow caught on ledges and in cracks), strongest on the gentler
    // slopes and still a dusting on near-vertical rock.
    let crack = mc_noise(px.p.xy / 11.0 + vec2<f32>(px.p.z / 17.0, 0.0));
    let frost = amount * smoothstep(-0.15, 0.45, up) * (0.35 + 0.45 * smoothstep(0.35, 0.7, crack + (drift - 0.5) * 0.4));
    let cover = max(smoothstep(edge, edge + 0.2, up) * min(amount * 1.5, 1.0), frost) * colour.a;
    if cover <= 0.0 {
        return colour;
    }
    let lum = dot(colour.rgb, vec3<f32>(0.299, 0.587, 0.114));
    // Light from the ground's lit colour, at a low gain: sun and shade still
    // part, but the texture under the snow (grass blades, paving lines)
    // barely shows through, so a lawn reads as snow and not white grass.
    // Capped under white, so the snow stays darker than the sky.
    let light = clamp(0.5 + lum * 0.7, 0.42, 0.88);
    // Shade on snow goes blue (lit by the sky, not the sun).
    let sunlit = smoothstep(0.62, 0.84, light);
    let tint = mix(vec3<f32>(0.78, 0.84, 0.97), vec3<f32>(0.93, 0.94, 0.97), sunlit);
    // The snow's own surface: soft drifts, wind ripples and a fine grain,
    // which hide what is left of the ground's pattern.
    let ripple = mc_noise(vec2<f32>(px.p.x / 40.0 + px.p.y / 90.0, px.p.y / 14.0 - px.p.x / 70.0));
    let grain = mc_noise(px.p.xy / 3.5);
    let packed = 0.88 + 0.12 * drift + (ripple - 0.5) * 0.05 + (grain - 0.5) * 0.04;
    let sparkle = step(0.985, mc_hash(floor(px.p.xy * 0.7))) * 0.12;
    let snow = tint * light * packed + vec3<f32>(sparkle * light);
    return vec4<f32>(mix(colour.rgb, snow, cover), colour.a);
}

// An overcast sky: far pixels above the horizon (the sky box, the tops of far
// hills) greyed towards cloud cover, keeping the clouds' own light and dark.
fn mc_overcast(px: McPixel, colour: vec4<f32>) -> vec4<f32> {
    let amount = mc_light.snow.y;
    if amount <= 0.0 || px.view_model > 0.5 {
        return colour;
    }
    // The sky only: the far plane, or the sky box well past the playable
    // world. Real hills keep their own colour, so the skyline reads.
    var dist = 1e9;
    if px.far < 0.5 {
        dist = length(px.p - mc_light.view_origin.xyz);
    }
    if dist < 12000.0 {
        return colour;
    }
    let elevation = px.dir.z;
    let w = smoothstep(12000.0, 20000.0, dist) * smoothstep(-0.03, 0.10, elevation) * amount;
    let lum = dot(colour.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let cloud = vec3<f32>(0.46, 0.50, 0.57) + vec3<f32>(min(lum, 0.8) * 0.32);
    // A grey-blue band at the horizon, darker than the snow below it.
    let haze = mix(vec3<f32>(0.68, 0.72, 0.78), cloud, smoothstep(0.0, 0.35, elevation));
    return vec4<f32>(mix(colour.rgb, haze, w), colour.a);
}

// Minecraft's entity lighting (entity.vsh minecraft_mix_light): ambient 0.4
// and two fixed lights of 0.6, in block axes.
fn mc_entity_shade(n_map: vec3<f32>) -> f32 {
    let len = length(n_map);
    if len < 1e-12 {
        return 1.0;
    }
    let n = vec3<f32>(n_map.x, n_map.z, -n_map.y) / len;
    let light0 = normalize(vec3<f32>(0.2, 1.0, -0.7));
    let light1 = normalize(vec3<f32>(-0.2, 1.0, 0.7));
    return min(1.0, 0.4 + 0.6 * (max(dot(n, light0), 0.0) + max(dot(n, light1), 0.0)));
}

fn mc_exit(px: McPixel, colour: vec4<f32>) -> vec4<f32> {
    let p = px.p;
    let mode = mc_light.view_origin.w;
    if mode == 0.0 {
        return mc_overcast(px, mc_snow(px, colour));
    }
    // Map units to blocks (36 a block, as `sim::voxel::BLOCK`): X east, Z up
    // to Y up, Y north to -Z.
    let block = mc_light.block_origin.xyz + vec3<f32>(p.x, p.z, -p.y) / 36.0;
    var level = vec2<f32>(mc_light.environment[3].w, mc_light.block_origin.w);
    if mode == 1.0 {
        let rel = (block - mc_light.volume.xyz) / mc_light.volume.w;
        level = textureSampleLevel(mc_volume, mc_volume_sampler, vec3<f32>(rel.x, rel.z, rel.y), 0.0).rg * 15.0;
    }
    let lit = colour.rgb * mc_lightmap(level.x, level.y) * mc_entity_shade(px.n);
    let fogged = mix(lit, mc_light.environment[5].rgb, mc_fog(block - mc_light.environment[3].xyz));
    return vec4<f32>(fogged, colour.a);
}
"#;

/// The exact pass shader with the Minecraft lighting added, or `None` when
/// its shape is not the generator's or the result does not validate.
fn inject(source: &str) -> Option<String> {
    if source.contains("struct DxVaryings {") {
        return inject_dx(source).and_then(validated);
    }
    inject_sm3(source).and_then(validated)
}

/// The SM3 generator's pass shaders (MW2's and most others').
fn inject_sm3(source: &str) -> Option<String> {
    const VARYING_LIMIT: usize = 16;
    let struct_start = source.find("struct Sm3Varyings {")?;
    let base_line = source[struct_start..].find("sm3_constant_base: u32,")? + struct_start;
    let line_start = source[..base_line].rfind('\n')? + 1;
    let location_at = source[line_start..base_line].find("@location(")? + line_start + 10;
    let location_end = source[location_at..].find(')')? + location_at;
    let base_location: usize = source[location_at..location_end].parse().ok()?;
    let world_location = base_location + 1;
    if world_location >= VARYING_LIMIT {
        return None;
    }
    let line_end = source[base_line..].find('\n')? + base_line + 1;

    let ret = source.find("    return Sm3Varyings(\n")?;
    let pos_start = ret + "    return Sm3Varyings(\n".len();
    let pos_end = source[pos_start..].find(",\n")? + pos_start;
    let position = source[pos_start..pos_end].trim();
    let vertex_close = source[pos_start..].find("        sm3_constant_base,\n    );")? + pos_start;

    let mut out = String::with_capacity(source.len() + HOOK_WGSL.len() + 1024);
    out.push_str(HOOK_WGSL);
    out.push_str(&source[..line_end]);
    out.push_str(&format!("    @location({world_location}) mc_world: vec4<f32>,\n"));
    out.push_str(&source[line_end..vertex_close]);
    out.push_str(&format!(
        "        sm3_constant_base,\n        {position},\n    );"
    ));
    let rest = &source[vertex_close + "        sm3_constant_base,\n    );".len()..];

    // Each fragment entry: find the pixel on entry, light it on the way out.
    const SIGNATURE_END: &str = ") -> @location(0) vec4<f32> {\n";
    let mut tail = String::with_capacity(rest.len() + 1024);
    let mut cursor = 0;
    while let Some(found) = rest[cursor..].find(SIGNATURE_END) {
        let open = cursor + found + SIGNATURE_END.len();
        tail.push_str(&rest[cursor..open]);
        tail.push_str("    let mc_px = mc_enter(varyings.mc_world, varyings.position.z);\n");
        let body_end = rest[open..].find("\n}\n").map(|i| open + i)?;
        let body = &rest[open..body_end];
        let ret_at = body.rfind("    return ")?;
        let value = body[ret_at + "    return ".len()..].trim_end().strip_suffix(';')?;
        tail.push_str(&body[..ret_at]);
        tail.push_str(&format!("    return mc_exit(mc_px, {value});"));
        cursor = body_end;
    }
    tail.push_str(&rest[cursor..]);
    out.push_str(&tail);
    Some(out)
}

/// The DX bytecode translator's pass shaders (Black Ops' world): one
/// `DxVaryings(...)` return per vertex entry, its first value the clip
/// position.
fn inject_dx(source: &str) -> Option<String> {
    const VARYING_LIMIT: usize = 16;
    let struct_start = source.find("struct DxVaryings {")?;
    let base_line = source[struct_start..].find("sm3_constant_base: u32,")? + struct_start;
    let line_start = source[..base_line].rfind('\n')? + 1;
    let location_at = source[line_start..base_line].find("@location(")? + line_start + 10;
    let location_end = source[location_at..].find(')')? + location_at;
    let base_location: usize = source[location_at..location_end].parse().ok()?;
    let world_location = base_location + 1;
    if world_location >= VARYING_LIMIT {
        return None;
    }
    let line_end = source[base_line..].find('\n')? + base_line + 1;

    // Global directives (`diagnostic(...)`) must stay above every
    // declaration, the hook's included.
    let mut directives_end = 0;
    while source[directives_end..].starts_with("diagnostic(") {
        directives_end += source[directives_end..].find('\n')? + 1;
    }
    let mut out = String::with_capacity(source.len() + HOOK_WGSL.len() + 1024);
    out.push_str(&source[..directives_end]);
    out.push_str(HOOK_WGSL);
    out.push_str(&source[directives_end..line_end]);
    out.push_str(&format!("    @location({world_location}) mc_world: vec4<f32>,\n"));
    let mut rest = &source[line_end..];
    const RETURN: &str = "return DxVaryings(";
    const TAIL: &str = ", sm3_constant_base);";
    let mut returns = 0;
    while let Some(found) = rest.find(RETURN) {
        let args_at = found + RETURN.len();
        let close = rest[args_at..].find(TAIL)? + args_at;
        let args = &rest[args_at..close];
        // The first value, up to its comma at depth 0.
        let mut depth = 0i32;
        let mut first_end = args.len();
        for (i, c) in args.char_indices() {
            match c {
                '(' | '<' => depth += 1,
                ')' | '>' => depth -= 1,
                ',' if depth == 0 => {
                    first_end = i;
                    break;
                }
                _ => {}
            }
        }
        let position = args[..first_end].trim();
        out.push_str(&rest[..close]);
        out.push_str(&format!(", sm3_constant_base, {position});"));
        rest = &rest[close + TAIL.len()..];
        returns += 1;
    }
    if returns == 0 {
        return None;
    }

    const SIGNATURE_END: &str = ") -> @location(0) vec4<f32> {\n";
    let mut cursor = 0;
    let mut entries = 0;
    while let Some(found) = rest[cursor..].find(SIGNATURE_END) {
        let open = cursor + found + SIGNATURE_END.len();
        out.push_str(&rest[cursor..open]);
        out.push_str("    let mc_px = mc_enter(varyings.mc_world, varyings.position.z);\n");
        let body_end = rest[open..].find("\n}\n").map(|i| open + i)?;
        let body = &rest[open..body_end];
        let ret_at = body.rfind("    return ")?;
        let value = body[ret_at + "    return ".len()..].trim_end().strip_suffix(';')?;
        out.push_str(&body[..ret_at]);
        out.push_str(&format!("    return mc_exit(mc_px, {value});"));
        cursor = body_end;
        entries += 1;
    }
    if entries == 0 {
        return None;
    }
    out.push_str(&rest[cursor..]);
    Some(out)
}

fn validated(out: String) -> Option<String> {
    match validate_cached(&out) {
        Ok(()) => {
            INJECTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(out)
        }
        Err(error) => {
            static LOGGED: std::sync::Once = std::sync::Once::new();
            LOGGED.call_once(|| {
                diag::warn!(World, "minecraft light: injected pass shader rejected: {error}");
                let _ = std::fs::create_dir_all("Data");
                let _ = std::fs::write("Data/minecraft_rejected.wgsl", &out);
            });
            None
        }
    }
}

static INJECTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static SKIPPED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// `source` with the Minecraft lighting, or unchanged when it cannot be
/// added. Model shaders (`vertex_type` packed) take no ground snow.
pub(super) fn hooked(source: &str, vertex_type: u8) -> std::borrow::Cow<'_, str> {
    use std::sync::atomic::Ordering::Relaxed;
    let model = vertex_type == asset_iw4::vertex_decl::PACKED_VERTEX_TYPE;
    match inject(source) {
        Some(out) if model => {
            std::borrow::Cow::Owned(out.replacen("const MC_SNOW_ON: bool = true;", "const MC_SNOW_ON: bool = false;", 1))
        }
        Some(out) => std::borrow::Cow::Owned(out),
        None => {
            let skipped = SKIPPED.fetch_add(1, Relaxed) + 1;
            if skipped.is_power_of_two() {
                diag::info!(
                    World,
                    "minecraft light: {skipped} pass shaders without it, {} with",
                    INJECTED.load(Relaxed)
                );
            }
            std::borrow::Cow::Borrowed(source)
        }
    }
}

/// Bump when `HOOK_WGSL` or the injection changes what a verdict means.
const HOOK_VERDICT_FORMAT: u32 = 2;

/// `validate`, remembered on disk by the hooked source's hash. Checking a
/// hook costs a full parse and validation of a ~70 KB shader, on every pass
/// shader of every map, before wgpu parses it again; the verdict only depends
/// on the text, so a launch that has seen a shader before skips it.
fn validate_cached(source: &str) -> Result<(), String> {
    let mut hash = assets::fnv1a64(&HOOK_VERDICT_FORMAT.to_le_bytes());
    hash = assets::fnv1a64_more(hash, source.as_bytes());
    let key = format!("{hash:016x}-{:x}", source.len());
    if assets::cache_get("mc_hook", &key).is_some_and(|verdict| verdict == b"ok") {
        return Ok(());
    }
    let verdict = validate(source);
    if verdict.is_ok() {
        let _ = assets::cache_put("mc_hook", &key, b"ok");
    }
    verdict
}

fn validate(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source).map_err(|e| e.emit_to_string(source))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map(|_| ())
    .map_err(|e| e.emit_to_string(source))
}

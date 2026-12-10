//! The sandbox Physics Gun's model, drawn after the exact colour passes with
//! the scene's camera and depth: one textured, simply lit mesh per player who
//! holds it, and the local player's in front of everything in the view model
//! depth band. See `render_anim::physgun_model` for the models.
use std::sync::Arc;

use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    AddressMode, BindGroup, BindGroupEntry, BindGroupLayoutDescriptor, BindingResource, Buffer,
    BufferBinding, BufferDescriptor, BufferInitDescriptor, BufferUsages, ColorTargetState,
    ColorWrites, CompareFunction, DepthStencilState, Extent3d, FilterMode, IndexFormat,
    MipmapFilterMode, MultisampleState, Origin3d, PipelineCompilationOptions,
    PipelineLayoutDescriptor, PrimitiveState, RawFragmentState, RawRenderPipelineDescriptor,
    RawVertexBufferLayout, RawVertexState, RenderPipeline, Sampler, SamplerBindingType,
    SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp,
    TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureDescriptor,
    TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView,
    TextureViewDescriptor, VertexAttribute, VertexFormat, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, Msaa, ViewTarget};
use bevy::render::{Render, RenderApp, RenderSystems};

use super::depth_range::{GFX_DEPTH_RANGE_SCENE, GFX_DEPTH_RANGE_VIEWMODEL, reverse_z_viewport_depth};
use super::exact_pipeline::ExactPipelineRegistry;
use super::scene_depth::SceneDepthTexture;

/// Bytes of one vertex: position, normal, uv.
pub const PHYSGUN_VERTEX_BYTES: u64 = 32;
/// Bytes of one instance: a model matrix (four columns).
const INSTANCE_BYTES: u64 = 64;
/// Most guns drawn in the world at once.
const MAX_WORLD: usize = 32;

/// The mesh and its two textures (RGBA8, sRGB-encoded as authored).
pub struct PhysgunMeshData {
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    pub diffuse: (u32, u32, Vec<u8>),
    pub glow: (u32, u32, Vec<u8>),
}

/// Both Sandbox tools can be visible when a remote player holds a Physics Gun.
#[derive(Resource, Default)]
pub struct PhysgunFrame {
    pub tools: [ToolFrame; 2],
}

#[derive(Default)]
pub struct ToolFrame {
    pub mesh: Option<Arc<PhysgunMeshData>>,
    /// Model to world (map units) for each gun held in the world.
    pub world: Vec<[f32; 16]>,
    /// Model to view space (x right, y up, z back) for the local player's.
    pub view_model: Option<[f32; 16]>,
    /// The view model's projection (reverse-Z, no far plane).
    pub view_clip: [f32; 16],
    /// How bright the glowing parts are (brighter while holding a prop).
    pub glow: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct PhysgunView {
    clip_from_world: [f32; 16],
    view_clip: [f32; 16],
    /// x: glow strength.
    params: [f32; 4],
}

const VIEW_SIZE: u64 = std::mem::size_of::<PhysgunView>() as u64;

#[derive(Resource, Default)]
struct PhysgunGpu {
    tools: [ToolGpu; 2],
    pipelines: bevy::platform::collections::HashMap<(TextureFormat, u32), [RenderPipeline; 2]>,
}

#[derive(Default)]
struct ToolGpu {
    mesh: Option<(Arc<PhysgunMeshData>, Buffer, Buffer, u32)>,
    textures: Option<(TextureView, TextureView)>,
    view: Option<Buffer>,
    /// World instances then, last, the view model's.
    instances: Option<Buffer>,
    world_count: u32,
    view_model: bool,
    sampler: Option<Sampler>,
    bind: Option<BindGroup>,
}

pub(super) fn register(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<PhysgunFrame>()
        .init_resource::<PhysgunGpu>()
        .add_systems(Render, prepare_physgun.in_set(RenderSystems::PrepareResources))
        .add_systems(
            Core3d,
            draw_physgun
                .in_set(Core3dSystems::MainPass)
                .after(super::draw::ExactColourDrawSet),
        );
}

fn layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "jmod_physgun",
        &[
            uniform_buffer_sized(false, std::num::NonZeroU64::new(VIEW_SIZE))
                .visibility(ShaderStages::VERTEX_FRAGMENT)
                .build(0, ShaderStages::VERTEX_FRAGMENT),
            texture_2d(TextureSampleType::Float { filterable: true })
                .visibility(ShaderStages::FRAGMENT)
                .build(1, ShaderStages::FRAGMENT),
            texture_2d(TextureSampleType::Float { filterable: true })
                .visibility(ShaderStages::FRAGMENT)
                .build(2, ShaderStages::FRAGMENT),
            sampler(SamplerBindingType::Filtering)
                .visibility(ShaderStages::FRAGMENT)
                .build(3, ShaderStages::FRAGMENT),
        ],
    )
}

fn upload_texture(device: &RenderDevice, queue: &RenderQueue, (width, height, texels): &(u32, u32, Vec<u8>)) -> TextureView {
    let size = Extent3d {
        width: (*width).max(1),
        height: (*height).max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("jmod_physgun_texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if texels.len() >= (size.width * size.height * 4) as usize {
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            texels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * 4),
                rows_per_image: Some(size.height),
            },
            size,
        );
    }
    texture.create_view(&TextureViewDescriptor::default())
}

fn prepare_physgun(
    frame: Res<PhysgunFrame>,
    published: Option<Res<super::PublishedRenderFrame>>,
    registry: Res<ExactPipelineRegistry>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut gpu: ResMut<PhysgunGpu>,
) {
    let clip_from_world = published.as_ref().and_then(|p| p.exec_frame.clip_from_world);
    for (frame, gpu) in frame.tools.iter().zip(&mut gpu.tools) {
        prepare_tool(frame, gpu, clip_from_world, &registry, &device, &queue);
    }
}

fn prepare_tool(
    frame: &ToolFrame,
    gpu: &mut ToolGpu,
    clip_from_world: Option<Mat4>,
    registry: &ExactPipelineRegistry,
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    // Nothing held this frame: no uploads either (each one is a staging
    // buffer the driver creates and frees).
    let Some(mesh) = frame.mesh.clone().filter(|_| !frame.world.is_empty() || frame.view_model.is_some()) else {
        gpu.world_count = 0;
        gpu.view_model = false;
        return;
    };
    if gpu.mesh.as_ref().is_none_or(|(held, ..)| !Arc::ptr_eq(held, &mesh)) {
        let vertices = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("jmod_physgun_vertices"),
            contents: &mesh.vertices,
            usage: BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("jmod_physgun_indices"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: BufferUsages::INDEX,
        });
        gpu.textures = Some((
            upload_texture(device, queue, &mesh.diffuse),
            upload_texture(device, queue, &mesh.glow),
        ));
        let count = mesh.indices.len() as u32;
        gpu.mesh = Some((mesh, vertices, indices, count));
        gpu.bind = None;
    }
    if gpu.view.is_none() {
        gpu.view = Some(device.create_buffer(&BufferDescriptor {
            label: Some("jmod_physgun_view"),
            size: VIEW_SIZE,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        gpu.instances = Some(device.create_buffer(&BufferDescriptor {
            label: Some("jmod_physgun_instances"),
            size: INSTANCE_BYTES * (MAX_WORLD as u64 + 1),
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        gpu.sampler = Some(device.create_sampler(&SamplerDescriptor {
            label: Some("jmod_physgun_sampler"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Nearest,
            ..default()
        }));
    }
    if gpu.bind.is_none()
        && let (Some(view), Some((diffuse, glow)), Some(sampler)) = (&gpu.view, &gpu.textures, &gpu.sampler)
    {
        let layout = registry.bind_group_layout(device, &layout());
        gpu.bind = Some(device.create_bind_group(
            Some("jmod_physgun"),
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
                    resource: BindingResource::TextureView(diffuse),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(glow),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(sampler),
                },
            ],
        ));
    }
    let mut view = PhysgunView {
        view_clip: frame.view_clip,
        params: [frame.glow, 0.0, 0.0, 0.0],
        ..default()
    };
    if let Some(clip_from_world) = clip_from_world {
        view.clip_from_world = clip_from_world.to_cols_array();
    }
    if let Some(buffer) = gpu.view.as_ref() {
        super::upload_belt::write(device, queue, buffer, 0, bytemuck::bytes_of(&view));
    }
    let mut instances: Vec<[f32; 16]> = frame.world.iter().take(MAX_WORLD).copied().collect();
    gpu.world_count = instances.len() as u32;
    gpu.view_model = frame.view_model.is_some();
    if let Some(view_model) = frame.view_model {
        instances.push(view_model);
    }
    if !instances.is_empty()
        && let Some(buffer) = gpu.instances.as_ref()
    {
        super::upload_belt::write(device, queue, buffer, 0, bytemuck::cast_slice(&instances));
    }
}

fn draw_physgun(
    view: ViewQuery<(&ViewTarget, &SceneDepthTexture, &ExtractedView, Option<&Msaa>)>,
    registry: Res<ExactPipelineRegistry>,
    device: Res<RenderDevice>,
    mut gpu: ResMut<PhysgunGpu>,
    mut context: RenderContext,
) {
    if gpu.tools.iter().all(|tool| tool.world_count == 0 && !tool.view_model) {
        return;
    }
    let (target, depth, extracted_view, msaa) = view.into_inner();
    let format = target.main_texture_format();
    let samples = msaa.map_or(1, Msaa::samples);
    let [world, view_model] = gpu
        .pipelines
        .entry((format, samples))
        .or_insert_with(|| pipelines(&device, &registry, format, samples))
        .clone();
    let attachments = [Some(target.get_color_attachment())];
    let mut pass = context.begin_tracked_render_pass(bevy::render::render_resource::RenderPassDescriptor {
        label: Some("jmod_physgun"),
        color_attachments: &attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let vp = extracted_view.viewport;
    for tool in &gpu.tools {
        if tool.world_count == 0 && !tool.view_model {
            continue;
        }
        let (Some(bind), Some((_, vertices, indices, count)), Some(instances)) =
            (&tool.bind, &tool.mesh, &tool.instances)
        else {
            continue;
        };
        pass.set_bind_group(0, bind, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
        if tool.world_count > 0 {
            let (near, far) = reverse_z_viewport_depth(GFX_DEPTH_RANGE_SCENE);
            pass.set_viewport(vp.x as f32, vp.y as f32, vp.z as f32, vp.w as f32, near, far);
            pass.set_render_pipeline(&world);
            pass.draw_indexed(0..*count, 0, 0..tool.world_count);
        }
        if tool.view_model {
            let (near, far) = reverse_z_viewport_depth(GFX_DEPTH_RANGE_VIEWMODEL);
            pass.set_viewport(vp.x as f32, vp.y as f32, vp.z as f32, vp.w as f32, near, far);
            pass.set_render_pipeline(&view_model);
            pass.draw_indexed(0..*count, 0, tool.world_count..tool.world_count + 1);
        }
    }
}

const PHYSGUN_WGSL: &str = r#"
struct PhysgunView {
    clip_from_world: mat4x4<f32>,
    view_clip: mat4x4<f32>,
    params: vec4<f32>,
};
@group(0) @binding(0) var<uniform> view: PhysgunView;
@group(0) @binding(1) var diffuse: texture_2d<f32>;
@group(0) @binding(2) var glow: texture_2d<f32>;
@group(0) @binding(3) var texture_sampler: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
};

fn model_matrix(c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32>, c3: vec4<f32>) -> mat4x4<f32> {
    return mat4x4<f32>(c0, c1, c2, c3);
}

// Held in the world: map space, lit from above.
@vertex
fn world_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) c0: vec4<f32>,
    @location(4) c1: vec4<f32>,
    @location(5) c2: vec4<f32>,
    @location(6) c3: vec4<f32>,
) -> Out {
    let model = model_matrix(c0, c1, c2, c3);
    var out: Out;
    out.clip = view.clip_from_world * model * vec4<f32>(position, 1.0);
    out.uv = uv;
    out.normal = normalize((model * vec4<f32>(normal, 0.0)).xyz);
    return out;
}

// The view model: view space (x right, y up, z back), lit as the world is
// from a light over the player's shoulder.
@vertex
fn view_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) c0: vec4<f32>,
    @location(4) c1: vec4<f32>,
    @location(5) c2: vec4<f32>,
    @location(6) c3: vec4<f32>,
) -> Out {
    let model = model_matrix(c0, c1, c2, c3);
    var out: Out;
    out.clip = view.view_clip * model * vec4<f32>(position, 1.0);
    out.uv = uv;
    // View space to "z up" so both share one light.
    let n = normalize((model * vec4<f32>(normal, 0.0)).xyz);
    out.normal = vec3<f32>(n.x, -n.z, n.y);
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let texel = textureSample(diffuse, texture_sampler, in.uv);
    let emit = textureSample(glow, texture_sampler, in.uv).rgb;
    let light_dir = normalize(vec3<f32>(0.35, 0.25, 0.9));
    let lambert = max(dot(normalize(in.normal), light_dir), 0.0);
    let lit = texel.rgb * (0.32 + 0.58 * lambert) + emit * view.params.x * 1.5;
    return vec4<f32>(lit, 1.0);
}
"#;

fn pipelines(
    device: &RenderDevice,
    registry: &ExactPipelineRegistry,
    format: TextureFormat,
    samples: u32,
) -> [RenderPipeline; 2] {
    let shader = unsafe {
        device.create_shader_module(ShaderModuleDescriptor {
            label: Some("jmod_physgun"),
            source: ShaderSource::Wgsl(PHYSGUN_WGSL.into()),
        })
    };
    let layout = registry.bind_group_layout(device, &layout());
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("jmod_physgun"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let vertex_attributes = [
        VertexAttribute {
            format: VertexFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        },
        VertexAttribute {
            format: VertexFormat::Float32x3,
            offset: 12,
            shader_location: 1,
        },
        VertexAttribute {
            format: VertexFormat::Float32x2,
            offset: 24,
            shader_location: 2,
        },
    ];
    let instance_attributes = [3u32, 4, 5, 6].map(|location| VertexAttribute {
        format: VertexFormat::Float32x4,
        offset: u64::from(location - 3) * 16,
        shader_location: location,
    });
    let buffers = [
        RawVertexBufferLayout {
            array_stride: PHYSGUN_VERTEX_BYTES,
            step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attributes,
        },
        RawVertexBufferLayout {
            array_stride: INSTANCE_BYTES,
            step_mode: VertexStepMode::Instance,
            attributes: &instance_attributes,
        },
    ];
    let options = PipelineCompilationOptions {
        constants: &[],
        zero_initialize_workgroup_memory: false,
    };
    let make = |vertex: &str| {
        device.create_render_pipeline(&RawRenderPipelineDescriptor {
            label: Some("jmod_physgun"),
            layout: Some(&pipeline_layout),
            vertex: RawVertexState {
                module: &shader,
                entry_point: Some(vertex),
                compilation_options: options.clone(),
                buffers: &buffers,
            },
            fragment: Some(RawFragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: options.clone(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: Some(DepthStencilState {
                format: super::scene_depth::SCENE_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: MultisampleState {
                count: samples,
                ..default()
            },
            multiview_mask: None,
            cache: None,
        })
    };
    [make("world_vertex"), make("view_vertex")]
}


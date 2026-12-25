use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader, tonemapping::tonemapping};
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::{sampler, texture_2d, uniform_buffer_sized},
    *,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderSystems};

use super::postfx::{ExtractedPostFx, PostFxSet};

#[derive(Resource)]
struct T6DisplayPipeline {
    display: CachedRenderPipelineId,
    bloom: [CachedRenderPipelineId; 3],
    reduce_bloom: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
    source_layout: BindGroupLayoutDescriptor,
    composite_layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    grade_buffer: Buffer,
    grade_binding: BindGroup,
}

fn prepare_pipeline(
    mut commands: Commands,
    postfx: Res<ExtractedPostFx>,
    pipeline: Option<Res<T6DisplayPipeline>>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    if !postfx.t6_display || pipeline.is_some() {
        return;
    }
    let shader = load_embedded_asset!(assets.as_ref(), "t6_postfx.wgsl");
    let sampled_texture = || texture_2d(TextureSampleType::Float { filterable: true });
    let source_layout = BindGroupLayoutDescriptor::new(
        "t6_display_source",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (sampled_texture(), sampler(SamplerBindingType::Filtering)),
        ),
    );
    let composite_layout = BindGroupLayoutDescriptor::new(
        "t6_display_composite",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                sampled_texture(),
                sampler(SamplerBindingType::Filtering),
                sampled_texture(),
                sampled_texture(),
            ),
        ),
    );
    let grade_size = std::mem::size_of::<[[f32; 4]; assets::T6_FILM_ROWS]>() as u64;
    let grade_layout = BindGroupLayoutDescriptor::new(
        "t6_film_grade",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            uniform_buffer_sized(false, BufferSize::new(grade_size)),
        ),
    );
    let grade_buffer = device.create_buffer(&BufferDescriptor {
        label: Some("t6_film_grade"),
        size: grade_size,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let grade_binding = device.create_bind_group(
        "t6_film_grade",
        &cache.get_bind_group_layout(&grade_layout),
        &BindGroupEntries::single(grade_buffer.as_entire_binding()),
    );
    let queue = |entry: &'static str, layout: &BindGroupLayoutDescriptor, display: bool| {
        let mut layouts = vec![layout.clone()];
        if display || entry == "bloom_downsample" {
            layouts.push(grade_layout.clone());
        }
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout: layouts,
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(
                    if display {
                        TextureFormat::Rgba8Unorm
                    } else {
                        TextureFormat::Rgba16Float
                    }
                    .into(),
                )],
                ..default()
            }),
            ..default()
        })
    };
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(T6DisplayPipeline {
        display: queue("display", &source_layout, true),
        bloom: ["bloom_downsample", "bloom_blur_x", "bloom_blur_y"]
            .map(|entry| queue(entry, &source_layout, false)),
        reduce_bloom: queue("bloom_reduce", &source_layout, false),
        composite: queue("display_with_bloom", &composite_layout, true),
        source_layout,
        composite_layout,
        sampler,
        grade_buffer,
        grade_binding,
    });
}

struct BloomTargets {
    size: UVec2,
    // Each scale has two textures. Downsample and Y blur reuse the first one.
    views: [[TextureView; 2]; 2],
    sources: [[BindGroup; 2]; 2],
}

impl BloomTargets {
    fn new(
        size: UVec2,
        device: &RenderDevice,
        layout: &BindGroupLayout,
        sampler: &Sampler,
    ) -> Self {
        let views = [size, (size / 4).max(UVec2::ONE)].map(|level| {
            std::array::from_fn(|_| {
                device
                    .create_texture(&TextureDescriptor {
                        label: Some("t6_bloom"),
                        size: Extent3d {
                            width: level.x,
                            height: level.y,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: TextureFormat::Rgba16Float,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&TextureViewDescriptor::default())
            })
        });
        let sources = views.each_ref().map(|level| {
            level.each_ref().map(|view| {
                device.create_bind_group(
                    "t6_bloom_source",
                    layout,
                    &BindGroupEntries::sequential((view, sampler)),
                )
            })
        });
        Self {
            size,
            views,
            sources,
        }
    }
}

fn draw_display(
    target: ViewQuery<&ViewTarget, With<Camera3d>>,
    postfx: Res<ExtractedPostFx>,
    pipeline: Option<Res<T6DisplayPipeline>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
    mut bloom_targets: Local<Option<BloomTargets>>,
    mut reported_bloom: Local<Option<(bool, bool)>>,
    mut last_grade: Local<Option<assets::T6FilmGrade>>,
) {
    if !postfx.t6_display {
        return;
    }
    let Some(pipeline) = pipeline else {
        return;
    };
    let target = target.into_inner();
    if target.main_texture_format() != TextureFormat::Rgba8Unorm {
        return;
    }
    let Some(render_pipeline) = cache.get_render_pipeline(pipeline.display) else {
        return;
    };
    if *last_grade != postfx.t6_film_grade {
        let rows = postfx.t6_film_grade.map_or([[0.0; 4]; assets::T6_FILM_ROWS], |grade| grade.0);
        queue.write_buffer(&pipeline.grade_buffer, 0, bytemuck::cast_slice(&rows));
        *last_grade = postfx.t6_film_grade;
    }
    let glow = postfx.frame.glow.r_glow;
    let source_layout = cache.get_bind_group_layout(&pipeline.source_layout);
    let size = UVec2::new(
        target.main_texture().width(),
        target.main_texture().height(),
    );
    let post = target.post_process_write();
    let source = device.create_bind_group(
        "t6_display_source",
        &source_layout,
        &BindGroupEntries::sequential((post.source, &pipeline.sampler)),
    );
    let encoder = context.command_encoder();
    let mut used_bloom = false;
    if glow
        && let [Some(downsample), Some(blur_x), Some(blur_y)] =
            pipeline.bloom.map(|id| cache.get_render_pipeline(id))
        && let Some(reduce) = cache.get_render_pipeline(pipeline.reduce_bloom)
        && let Some(composite) = cache.get_render_pipeline(pipeline.composite)
    {
        let quarter = (size / 4).max(UVec2::ONE);
        if bloom_targets
            .as_ref()
            .is_none_or(|targets| targets.size != quarter)
        {
            *bloom_targets = Some(BloomTargets::new(
                quarter,
                &device,
                &source_layout,
                &pipeline.sampler,
            ));
        }
        let targets = bloom_targets.as_ref().expect("bloom targets prepared");
        fullscreen_pass(
            encoder,
            "t6_bloom_downsample",
            downsample,
            &source,
            &targets.views[0][0],
            Some(&pipeline.grade_binding),
        );
        fullscreen_pass(
            encoder,
            "t6_bloom_reduce",
            reduce,
            &targets.sources[0][0],
            &targets.views[1][0],
            None,
        );
        for (views, sources) in targets.views.iter().zip(&targets.sources) {
            fullscreen_pass(
                encoder,
                "t6_bloom_blur_x",
                blur_x,
                &sources[0],
                &views[1],
                None,
            );
            fullscreen_pass(
                encoder,
                "t6_bloom_blur_y",
                blur_y,
                &sources[1],
                &views[0],
                None,
            );
        }
        let group = device.create_bind_group(
            "t6_display_composite",
            &cache.get_bind_group_layout(&pipeline.composite_layout),
            &BindGroupEntries::sequential((
                post.source,
                &pipeline.sampler,
                &targets.views[0][0],
                &targets.views[1][0],
            )),
        );
        fullscreen_pass(
            encoder,
            "t6_display",
            composite,
            &group,
            post.destination,
            Some(&pipeline.grade_binding),
        );
        used_bloom = true;
    } else {
        fullscreen_pass(
            encoder,
            "t6_display",
            render_pipeline,
            &source,
            post.destination,
            Some(&pipeline.grade_binding),
        );
    }
    if *reported_bloom != Some((glow, used_bloom)) {
        diag::info!(
            World,
            "T6 display pass: bloom={used_bloom} glow_enabled={glow}"
        );
        *reported_bloom = Some((glow, used_bloom));
    }
}

fn fullscreen_pass(
    encoder: &mut CommandEncoder,
    label: &str,
    pipeline: &RenderPipeline,
    bindings: &BindGroup,
    destination: &TextureView,
    grade: Option<&BindGroup>,
) {
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: destination,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(LinearRgba::BLACK.into()),
                store: StoreOp::Store,
            },
            depth_slice: None,
        })],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
    if let Some(grade) = grade {
        pass.set_bind_group(1, grade, &[]);
    }
    pass.draw(0..3, 0..1);
}

pub(super) fn register(app: &mut App) {
    embedded_asset!(app, "t6_postfx.wgsl");
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .add_systems(Render, prepare_pipeline.in_set(RenderSystems::Prepare))
            .add_systems(
                Core3d,
                draw_display
                    .in_set(PostFxSet)
                    .in_set(Core3dSystems::PostProcess)
                    .after(tonemapping),
            );
    }
}

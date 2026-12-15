use assets::AssetPlugin;
use audio::AudioPlugin;
use bevy::{
    log::LogPlugin,
    prelude::*,
    render::{
        RenderPlugin as BevyRenderPlugin,
        pipelined_rendering::PipelinedRenderingPlugin,
        settings::{RenderCreation, WgpuFeatures, WgpuSettings},
    },
};
use bots::BotsPlugin;
use console::ConsolePlugin;
use hud::HudPlugin;
use net::{NetPlugin, RuntimeRole};
use render::RenderPlugin;
use replay::ReplayPlugin;
use session::SessionPlugin;
use ui::UiPlugin;

static EXTENSIONS: std::sync::Mutex<Vec<fn(&mut App)>> = std::sync::Mutex::new(Vec::new());

/// Add plugins to every runtime app this process builds. A binary that wraps
/// jmod with extra game systems calls this before `launch`.
pub fn register_extension(extension: fn(&mut App)) {
    if let Ok(mut extensions) = EXTENSIONS.lock() {
        extensions.push(extension);
    }
}

pub fn add_runtime_plugins(app: &mut App) {
    add_runtime_plugins_with_role(app, RuntimeRole::Listen);
}

pub fn add_runtime_plugins_with_role(app: &mut App, role: RuntimeRole) {
    let net = match role {
        RuntimeRole::Listen => NetPlugin::listen(),
        RuntimeRole::Dedicated => NetPlugin::dedicated(),
        RuntimeRole::Client => NetPlugin::client(),
        RuntimeRole::Replay => NetPlugin::replay(),
    };
    if crate::bench::enabled() {
        // Unfocused benchmarks must not inherit the window runner's 60 Hz sleep.
        app.insert_resource(bevy::winit::WinitSettings::continuous());
    }
    if std::env::var("JMOD_MUTE").is_ok_and(|v| v == "1") {
        // Silent from the first frame (test windows): nothing plays before
        // the settings' volume is applied.
        app.insert_resource(bevy::audio::GlobalVolume::new(bevy::audio::Volume::SILENT));
    }
    app.add_plugins(AssetPlugin)
        .add_plugins(UiPlugin)
        .add_plugins(ConsolePlugin)
        .add_plugins(net)
        .add_plugins((BotsPlugin, HudPlugin))
        .add_plugins(AudioPlugin)
        .add_plugins(ReplayPlugin)
        .add_plugins(RenderPlugin)
        .add_plugins(SessionPlugin);
    let extensions = EXTENSIONS.lock().map(|e| e.clone()).unwrap_or_default();
    for extension in extensions {
        extension(app);
    }

    app.edit_schedule(Update, |schedule| {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    });

    app.edit_schedule(First, |schedule| {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    });
    app.edit_schedule(PreUpdate, |schedule| {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    });
    app.edit_schedule(PostUpdate, |schedule| {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    });
    app.edit_schedule(Last, |schedule| {
        schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
    });

    #[cfg(target_os = "macos")]
    app.init_resource::<crate::mac_display::DisplayState>()
        .add_systems(PreUpdate, crate::mac_display::track_display);

    if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render_app.edit_schedule(bevy::render::renderer::RenderGraph, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        render_app.edit_schedule(bevy::core_pipeline::Core3d, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        render_app.edit_schedule(bevy::core_pipeline::Core2d, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        render_app.edit_schedule(bevy::render::Render, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        render_app.edit_schedule(bevy::render::ExtractSchedule, |schedule| {
            schedule.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        // AppKit only lets the main thread create the Metal layer behind the
        // window. Extraction runs on the main thread even when rendering is
        // pipelined, so create the surface there; Bevy's own copy in `Render`
        // then finds it and only reconfigures the layer on resize, which is
        // safe from the render thread. Window extraction inserts
        // `ExtractedWindow` through commands, so they are applied first.
        #[cfg(target_os = "macos")]
        render_app.add_systems(
            bevy::render::ExtractSchedule,
            (
                bevy::ecs::schedule::ApplyDeferred,
                crate::mac_display::refresh_display_surface,
                bevy::render::view::create_surfaces
                    .run_if(bevy::render::view::need_surface_configuration),
            )
                .chain()
                .after(bevy::render::camera::extract_cameras),
        );
    }
}

pub fn assemble_listen_app() -> App {
    let mut app = App::new();
    app.add_plugins(default_plugins_with_quiet_log(WindowPlugin {
        primary_window: None,
        ..default()
    }));
    add_runtime_plugins(&mut app);
    app
}

pub fn default_plugins_with_quiet_log(mut window: WindowPlugin) -> bevy::app::PluginGroupBuilder {
    if let Some(primary) = window.primary_window.as_mut() {
        primary.desired_maximum_frame_latency = core::num::NonZeroU32::new(frame_latency());
    }
    let mut wgpu = WgpuSettings::default();
    wgpu.features |= WgpuFeatures::TEXTURE_FORMAT_16BIT_NORM
        | WgpuFeatures::TEXTURE_COMPRESSION_BC
        | WgpuFeatures::POLYGON_MODE_LINE
        | WgpuFeatures::TEXTURE_BINDING_ARRAY
        | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | WgpuFeatures::PARTIALLY_BOUND_BINDING_ARRAY;
    // Metal can lose the device when pass timing exhausts counter buffers.
    let metal = cfg!(target_vendor = "apple")
        && wgpu.backends.is_some_and(|backends| backends.contains(bevy::render::settings::Backends::METAL));
    let timing = std::env::var_os("JMOD_GPU_TIMING");
    if timing.as_deref().is_some_and(|v| v == "0") || (metal && timing.is_none()) {
        wgpu.disabled_features = Some(
            WgpuFeatures::TIMESTAMP_QUERY
                | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
                | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_PASSES
                | WgpuFeatures::PIPELINE_STATISTICS_QUERY,
        );
    }
    let plugins = DefaultPlugins
        .set(window)
        .set(TaskPoolPlugin {
            task_pool_options: task_pool_options(),
        })
        .set(LogPlugin {
            filter: "warn,iw4l=info".into(),
            level: bevy::log::Level::WARN,
            ..default()
        })
        .set(BevyRenderPlugin {
            render_creation: RenderCreation::Automatic(Box::new(wgpu)),
            ..default()
        });
    if pipelined_rendering() {
        plugins
    } else {
        plugins.disable::<PipelinedRenderingPlugin>()
    }
}

/// Bevy's default async-compute pool is a quarter of the cores, so a 4-core
/// machine gets one thread. Bevy compiles render pipelines on that pool, and so
/// do the long load jobs (audio frontend, material compile, session lifecycle),
/// so on such a machine the world-spawn GPU wait can stall behind them with
/// pipelines stuck not-ready until `wait world` times out. Four threads is what
/// an 8-core machine already gets; the compute pool keeps the two a 4-core
/// machine had before.
fn task_pool_options() -> TaskPoolOptions {
    let mut options = TaskPoolOptions::default();
    options.async_compute.min_threads = 4;
    options.compute.min_threads = 2;
    options
}

const PIPELINED_RENDERING_ENV: &str = "JMOD_PIPELINED_RENDERING";

/// Overlap rendering with the next main frame. Extraction remains the ownership
/// boundary; the bounded render channel permits one outstanding frame.
/// Set JMOD_PIPELINED_RENDERING=0 for synchronous presentation.
///
/// On macOS the surface is created during extraction, on the main thread (see
/// `add_runtime_plugins_with_role`): the single-threaded `Render` schedule would
/// otherwise create it on the render thread and panic in `raw-window-metal`.
fn pipelined_rendering() -> bool {
    match std::env::var_os(PIPELINED_RENDERING_ENV) {
        None => true,
        Some(_) => perf::switch(PIPELINED_RENDERING_ENV),
    }
}

const FRAME_LATENCY_ENV: &str = "JMOD_FRAME_LATENCY";

/// How many frames the surface is asked to let the CPU run ahead of the GPU.
///
/// wgpu calls this a hint and the backend is free to clamp it: on Vulkan it is
/// bound to the number of swapchain images, so a run that asked for two did
/// not necessarily get two, and only a measurement says which. One is the
/// default because it is what the runtime shipped, except on macOS: there a
/// latency of one leaves a single free drawable, so the render thread waits for
/// the display before every frame and pipelined rendering gains nothing. The
/// variable exists so the other arm needs no rebuild, and the manifest records
/// the number that was asked for — never the number the driver granted, which
/// this process cannot read back.
///
/// The value is a count, not a switch: anything unparseable or zero is the
/// default, and says so rather than silently picking an arm. Read once, so the
/// window and the manifest cannot disagree and the complaint is made once.
pub(crate) fn frame_latency() -> u32 {
    const DEFAULT: u32 = if cfg!(target_os = "macos") { 2 } else { 1 };
    static FRAMES: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *FRAMES.get_or_init(|| {
        let Some(asked) = std::env::var_os(FRAME_LATENCY_ENV) else {
            return DEFAULT;
        };
        match asked.to_str().map(str::trim).and_then(|v| v.parse().ok()) {
            Some(frames) if frames > 0 => frames,
            _ => {
                diag::warn!(
                    Launch,
                    "{FRAME_LATENCY_ENV}={} is not a frame count; using {DEFAULT}",
                    asked.to_string_lossy(),
                );
                DEFAULT
            }
        }
    })
}

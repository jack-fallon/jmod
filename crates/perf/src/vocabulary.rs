use std::sync::OnceLock;

use perfetto_sdk::track_event::{EventContext, TrackEventCounter, TrackEventTrack};

perfetto_sdk::track_event_categories! {
    pub(crate) mod vocabulary_te_ns {
        ("jmod.frame", "jmod frame events", ["jmod"]),
        ("jmod.fx", "jmod fx events", ["jmod"]),
        ("jmod.render", "jmod render events", ["jmod"]),
        ("jmod.sim", "jmod sim events", ["jmod"]),
    }
}

pub(crate) use vocabulary_te_ns as perfetto_te_ns;

pub(crate) fn register_categories() {
    let _ = vocabulary_te_ns::register();
}

pub use crate::vocabulary_types::Span;

const SPAN_COUNT: usize = Span::COUNT;
static SPAN_TRACKS: [OnceLock<TrackEventTrack>; SPAN_COUNT] =
    [const { OnceLock::new() }; SPAN_COUNT];

impl Span {
    fn track(self) -> &'static TrackEventTrack {
        SPAN_TRACKS[self as usize].get_or_init(|| {
            TrackEventTrack::register_named_track(
                self.track_name(),
                self as u64,
                TrackEventTrack::process_track_uuid(),
            )
            .expect("register Perfetto span track")
        })
    }

    fn track_name(self) -> &'static str {
        match self {
            Self::FixedTocAdvance => "span.Advance",
            Self::FixedTocBookkeeping => "span.Bookkeeping",
            Self::FixedTocFanout => "span.Fanout",
            Self::FixedTocGather => "span.Gather",
            Self::FixedTocIngress => "span.Ingress",
            Self::FixedTocSnapshot => "span.Snapshot",
            Self::FixedTocStep => "span.Step",
            Self::FramesDiagMs => "span.Diag",
            Self::FramesEffectsMs => "span.Effects",
            Self::FramesFixedMs => "span.FixedUpdate",
            Self::FramesPostupdateMs => "span.PostUpdate",
            Self::FramesPredictMs => "span.Predict",
            Self::FramesPresentMs => "span.Present",
            Self::FramesPreupdateMs => "span.PreUpdate",
            Self::FramesUpdateMs => "span.Update",
            Self::FramesWallFrameMs => "span.wall",
            Self::HostFxPresentCpuMs => "span.fx_present",
            Self::HostFxUpdateCpuMs => "span.fx_update",
            Self::HostPostExecuteMs => "span.post_execute",
            Self::HostPostRebuildMs => "span.post_rebuild",
            Self::HostSkinModelMs => "span.skin_model",
            Self::HostStaticSunFxMs => "span.static_sun_fx",
            Self::HostStaticSunMs => "span.static_sun",
            Self::RenderColourPrepareMs => "span.colour_prepare",
            Self::RenderColourSubmitMs => "span.colour_submit",
            Self::RenderCullCpuMs => "span.cull",
            Self::RenderPrepareCameraMs => "span.prepare_camera",
            Self::RenderPrepareShadowMs => "span.prepare_shadow",
            Self::RenderReceiveWorldMs => "span.receive_render_world",
            Self::RenderExtractBodyMs => "span.extract_body",
            Self::RenderDispatchWorldMs => "span.dispatch_render_world",
            Self::RenderRenderRenderMs => "span.render_render",
            Self::RenderRenderThreadMs => "span.render_thread",
            Self::TocInput => "span.Input",
            Self::TocLoad => "span.Load",
            Self::TocReceive => "span.Receive",
            Self::TocReconcile => "span.Reconcile",
            Self::TocSend => "span.Send",
            Self::TocUi => "span.Ui",
        }
    }

    #[inline]
    pub fn begin(self) {
        crate::stats::begin(self);
        macro_rules! begin {
            ($category:literal, $name:literal) => {
                perfetto_sdk::track_event_begin!($category, $name, |ctx: &mut EventContext| {
                    ctx.set_track(self.track());
                })
            };
        }
        match self {
            Self::FixedTocAdvance => begin!("jmod.sim", "Advance"),
            Self::FixedTocBookkeeping => begin!("jmod.sim", "Bookkeeping"),
            Self::FixedTocFanout => begin!("jmod.sim", "Fanout"),
            Self::FixedTocGather => begin!("jmod.sim", "Gather"),
            Self::FixedTocIngress => begin!("jmod.sim", "Ingress"),
            Self::FixedTocSnapshot => begin!("jmod.sim", "Snapshot"),
            Self::FixedTocStep => begin!("jmod.sim", "Step"),
            Self::FramesDiagMs => begin!("jmod.sim", "Diag"),
            Self::FramesEffectsMs => begin!("jmod.sim", "Effects"),
            Self::FramesFixedMs => begin!("jmod.sim", "FixedUpdate"),
            Self::FramesPostupdateMs => begin!("jmod.frame", "PostUpdate"),
            Self::FramesPredictMs => begin!("jmod.sim", "Predict"),
            Self::FramesPresentMs => begin!("jmod.sim", "Present"),
            Self::FramesPreupdateMs => begin!("jmod.frame", "PreUpdate"),
            Self::FramesUpdateMs => begin!("jmod.sim", "Update"),
            Self::FramesWallFrameMs => begin!("jmod.frame", "wall"),
            Self::HostFxPresentCpuMs => begin!("jmod.fx", "fx_present"),
            Self::HostFxUpdateCpuMs => begin!("jmod.fx", "fx_update"),
            Self::HostPostExecuteMs => begin!("jmod.render", "post_execute"),
            Self::HostPostRebuildMs => begin!("jmod.render", "post_rebuild"),
            Self::HostSkinModelMs => begin!("jmod.render", "skin_model"),
            Self::HostStaticSunFxMs => begin!("jmod.render", "static_sun_fx"),
            Self::HostStaticSunMs => begin!("jmod.render", "static_sun"),
            Self::RenderColourPrepareMs => begin!("jmod.render", "colour_prepare"),
            Self::RenderColourSubmitMs => begin!("jmod.render", "colour_submit"),
            Self::RenderCullCpuMs => begin!("jmod.render", "cull"),
            Self::RenderPrepareCameraMs => begin!("jmod.render", "prepare_camera"),
            Self::RenderPrepareShadowMs => begin!("jmod.render", "prepare_shadow"),
            Self::RenderReceiveWorldMs => begin!("jmod.render", "receive_render_world"),
            Self::RenderExtractBodyMs => begin!("jmod.render", "extract_body"),
            Self::RenderDispatchWorldMs => begin!("jmod.render", "dispatch_render_world"),
            Self::RenderRenderRenderMs => begin!("jmod.render", "render_render"),
            Self::RenderRenderThreadMs => begin!("jmod.render", "render_thread"),
            Self::TocInput => begin!("jmod.sim", "Input"),
            Self::TocLoad => begin!("jmod.sim", "Load"),
            Self::TocReceive => begin!("jmod.sim", "Receive"),
            Self::TocReconcile => begin!("jmod.sim", "Reconcile"),
            Self::TocSend => begin!("jmod.sim", "Send"),
            Self::TocUi => begin!("jmod.sim", "Ui"),
        }
    }
    #[inline]
    pub fn end(self) {
        crate::stats::end(self);
        macro_rules! end {
            ($category:literal) => {
                perfetto_sdk::track_event_end!($category, |ctx: &mut EventContext| {
                    ctx.set_track(self.track());
                })
            };
        }
        match self {
            Self::FixedTocAdvance
            | Self::FixedTocBookkeeping
            | Self::FixedTocFanout
            | Self::FixedTocGather
            | Self::FixedTocIngress
            | Self::FixedTocSnapshot
            | Self::FixedTocStep
            | Self::FramesDiagMs
            | Self::FramesEffectsMs
            | Self::FramesFixedMs
            | Self::FramesPredictMs
            | Self::FramesPresentMs
            | Self::FramesUpdateMs
            | Self::TocInput
            | Self::TocLoad
            | Self::TocReceive
            | Self::TocReconcile
            | Self::TocSend
            | Self::TocUi => end!("jmod.sim"),
            Self::FramesPostupdateMs | Self::FramesPreupdateMs | Self::FramesWallFrameMs => {
                end!("jmod.frame")
            }
            Self::HostFxPresentCpuMs | Self::HostFxUpdateCpuMs => end!("jmod.fx"),
            Self::HostPostExecuteMs
            | Self::HostPostRebuildMs
            | Self::HostSkinModelMs
            | Self::HostStaticSunFxMs
            | Self::HostStaticSunMs
            | Self::RenderColourPrepareMs
            | Self::RenderColourSubmitMs
            | Self::RenderCullCpuMs
            | Self::RenderPrepareCameraMs
            | Self::RenderPrepareShadowMs
            | Self::RenderReceiveWorldMs
            | Self::RenderExtractBodyMs
            | Self::RenderDispatchWorldMs
            | Self::RenderRenderRenderMs
            | Self::RenderRenderThreadMs => end!("jmod.render"),
        }
    }
    #[inline]
    pub fn enter(self) -> SpanGuard {
        self.begin();
        SpanGuard { span: self }
    }
}

#[must_use = "the span closes when this guard drops"]
pub struct SpanGuard {
    span: Span,
}

impl Drop for SpanGuard {
    #[inline]
    fn drop(&mut self) {
        self.span.end();
    }
}

pub use crate::vocabulary_types::Counter;

const COUNTER_COUNT: usize = Counter::COUNT;
static COUNTER_TRACKS: [OnceLock<TrackEventTrack>; COUNTER_COUNT] =
    [const { OnceLock::new() }; COUNTER_COUNT];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CounterCategory {
    Frame,
    Fx,
    Render,
}

impl Counter {
    fn track_name(self) -> &'static str {
        self.name()
    }

    fn category(self) -> CounterCategory {
        match self {
            Self::CounterFxElemAllocFail | Self::CounterFxElemLive => CounterCategory::Fx,
            Self::CounterProcessAllocations => CounterCategory::Frame,
            Self::HudSurfacesScheduleMs
            | Self::HudStageMaxScheduleMs
            | Self::HudStageMaxScheduleAt
            | Self::HudTessBodyMs
            | Self::HudTessJobs => CounterCategory::Frame,
            _ => CounterCategory::Render,
        }
    }

    fn track(self) -> &'static TrackEventTrack {
        COUNTER_TRACKS[self as usize].get_or_init(|| {
            TrackEventTrack::register_counter_track(
                self.track_name(),
                TrackEventTrack::process_track_uuid(),
            )
            .expect("register Perfetto counter track")
        })
    }

    #[inline]
    /// Emit a value measured inside a frame that has already closed.
    ///
    /// `frame` is [`crate::frames::open_index`] as it was when the work
    /// started. The Perfetto counter track is the same either way — it carries
    /// its own timestamp — and only the frame row moves.
    pub fn emit_at(self, value: f64, frame: u64) {
        crate::stats::count_at(self, value, frame);
        self.emit_track(value);
    }

    #[inline]
    pub fn emit(self, value: f64) {
        crate::stats::count(self, value);
        self.emit_track(value);
    }

    #[inline]
    fn emit_track(self, value: f64) {
        macro_rules! emit {
            ($category:literal) => {{
                if !perfetto_sdk::track_event_category_enabled!($category) {
                    return;
                }
                let track = self.track();
                perfetto_sdk::track_event_counter!($category, |ctx: &mut EventContext| {
                    ctx.set_track(track);
                    ctx.set_counter(TrackEventCounter::Double(value));
                })
            }};
        }
        match self.category() {
            CounterCategory::Frame => emit!("jmod.frame"),
            CounterCategory::Fx => emit!("jmod.fx"),
            CounterCategory::Render => emit!("jmod.render"),
        }
    }
}

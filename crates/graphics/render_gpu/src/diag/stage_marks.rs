//! Hitch probe (`JMOD_STAGE_MARKS=1`): times each stage of the render
//! schedule and logs the breakdown of any render frame over 25 ms, with a
//! once-a-second `render probe second N` line to place them. Off by default.
use std::time::Instant;

use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSystems as R};

const NAMES: [&str; 12] = [
    "extract_cmds", "prepare_assets", "prepare_meshes", "create_views", "specialize",
    "prepare_views", "queue", "phase_sort", "prepare", "render", "cleanup", "post_cleanup",
];

#[derive(Resource, Default)]
struct Marks([Option<Instant>; 13]);

fn mark<const N: usize>(mut marks: ResMut<Marks>) {
    marks.0[N] = Some(Instant::now());
    if N == 12 {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let start = *START.get_or_init(Instant::now);
        static LAST: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
        let secs = start.elapsed().as_secs();
        if let Ok(mut last) = LAST.lock()
            && *last != secs
        {
            *last = secs;
            diag::info!(World, "render probe second {secs}");
        }
        let t = &marks.0;
        if let (Some(a), Some(z)) = (t[0], t[12])
            && (z - a).as_secs_f32() > 0.025
        {
            let parts: Vec<String> = (0..12)
                .filter_map(|i| Some((NAMES[i], (t[i + 1]? - t[i]?).as_secs_f32() * 1000.0)))
                .filter(|(_, ms)| *ms > 0.5)
                .map(|(n, ms)| format!("{n}={ms:.1}"))
                .collect();
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let t = START.get_or_init(Instant::now).elapsed().as_secs_f32();
            diag::info!(World, "render hitch t={t:.1}s {:.1}ms: {}", (z - a).as_secs_f32() * 1000.0, parts.join(" "));
        }
        marks.0 = Default::default();
    }
}

pub(crate) fn register(app: &mut App) {
    if std::env::var_os("JMOD_STAGE_MARKS").is_none() {
        return;
    }
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app.init_resource::<Marks>().add_systems(
        Render,
        (
            mark::<0>.before(R::ExtractCommands),
            mark::<1>.after(R::ExtractCommands).before(R::PrepareAssets),
            mark::<2>.after(R::PrepareAssets).before(R::PrepareMeshes),
            mark::<3>.after(R::PrepareMeshes).before(R::CreateViews),
            mark::<4>.after(R::CreateViews).before(R::Specialize),
            mark::<5>.after(R::Specialize).before(R::PrepareViews),
            mark::<6>.after(R::PrepareViews).before(R::Queue),
            mark::<7>.after(R::Queue).before(R::PhaseSort),
            mark::<8>.after(R::PhaseSort).before(R::Prepare),
            mark::<9>.after(R::Prepare).before(R::Render),
            mark::<10>.after(R::Render).before(R::Cleanup),
            mark::<11>.after(R::Cleanup).before(R::PostCleanup),
            mark::<12>.after(R::PostCleanup),
        ),
    );
}

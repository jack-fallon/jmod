//! Hitch probe: times each stage of the render schedule and logs the
//! breakdown of any render frame over 25 ms (`render hitch`), and any main
//! thread frame over 50 ms (`main hitch`), while a match is being played —
//! loading screens and menus are slow on purpose and stay quiet. The lines
//! sit among whatever else was logged then, so a stall on a gun's first use
//! shows up next to that gun's lines. `JMOD_STAGE_MARKS=1` logs them
//! everywhere, with a once-a-second `render probe second N` line to place them.
use std::sync::atomic::{AtomicBool, Ordering};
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
            && every_screen()
        {
            *last = secs;
            diag::info!(World, "render probe second {secs}");
        }
        let t = &marks.0;
        if let (Some(a), Some(z)) = (t[0], t[12])
            && (z - a).as_secs_f32() > 0.025
            && (every_screen() || IN_PLAY.load(Ordering::Relaxed))
        {
            let parts: Vec<String> = (0..12)
                .filter_map(|i| Some((NAMES[i], (t[i + 1]? - t[i]?).as_secs_f32() * 1000.0)))
                .filter(|(_, ms)| *ms > 0.5)
                .map(|(n, ms)| format!("{n}={ms:.1}"))
                .collect();
            let t = clock();
            diag::info!(World, "render hitch t={t:.1}s {:.1}ms: {}", (z - a).as_secs_f32() * 1000.0, parts.join(" "));
        }
        marks.0 = Default::default();
    }
}

/// Set while the player is in a match (not loading, not in a menu).
static IN_PLAY: AtomicBool = AtomicBool::new(false);

/// Seconds since the first hitch line, shared so render and main lines line up.
fn clock() -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

fn every_screen() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("JMOD_STAGE_MARKS").is_some())
}

/// Logs a main-thread frame over 50 ms, timed from one frame's start to the
/// next's.
fn main_gap(mut last: Local<Option<Instant>>, screen: Option<Res<frame::AppScreen>>) {
    let now = Instant::now();
    let in_play = screen.is_some_and(|screen| *screen == frame::AppScreen::InGame);
    let was_in_play = IN_PLAY.swap(in_play, Ordering::Relaxed);
    if let Some(before) = *last {
        let ms = (now - before).as_secs_f32() * 1000.0;
        // The frame that enters play still carries the load's last work.
        if ms > 50.0 && (every_screen() || (in_play && was_in_play)) {
            let t = clock();
            diag::info!(World, "main hitch t={t:.1}s {ms:.1}ms");
        }
    }
    *last = Some(now);
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(First, main_gap);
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

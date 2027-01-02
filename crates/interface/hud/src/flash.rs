use bevy::prelude::*;
use frame::{AppScreen, LifeStarted};
use hud_iw4::{
    FLASHBANG_SHOT_FADE_MS, FLASHBANG_WHITE_FADE_MS, HOST_SHOCK_TABUN_GAS_MP,
    SCREEN_BLEND_FLASHED, cg_is_flashbanged, cg_shellshock_flash_blend, gas_haze,
};
use net::{CgFrameClock, LocalPresentClient, PresentedSnapshot};

use crate::draw2d::{Draw2dCmd, Draw2dList, Draw2dOp, Draw2dProvenance, tessellate};
use crate::gaps::{GapCause, HudGap, HudPresentationGaps};
use crate::gpu_list::PackedList;
use crate::images::HudImages;

const FLASH_WHITE_IMAGE: &str = "white";
/// Nova Gas dims the view through a sickly yellow-green instead of a flash.
const GAS_TINT: [f32; 3] = [0.45, 0.52, 0.12];
const GAS_ALPHA: f32 = 0.38;

#[derive(Resource, Default)]
pub(crate) struct FlashWhiteoutLatch {
    pub(crate) saved: PackedList,
    pub(crate) packed: PackedList,
    last_alpha: Option<(f32, f32)>,
    last_w: Option<f32>,
    last_h: Option<f32>,
    last_start: Option<i32>,
    /// On the way out of their body, or back: since when.
    passage: Option<(bool, i32)>,
    /// The last blow felt, and when.
    blow: Option<(u32, i32)>,
    pub(crate) save_sequence: u64,
}

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlashGpuJob {
    #[default]
    Idle,
    Hide,
    Write,
}

fn request_hide(job: &mut FlashGpuJob, packed_empty: bool) {
    if !packed_empty {
        *job = FlashGpuJob::Hide;
    }
}

fn skip_rewrite(latch: &FlashWhiteoutLatch, alpha: (f32, f32), win_w: f32, win_h: f32) -> bool {
    !latch.packed.is_empty()
        && latch.last_alpha == Some(alpha)
        && latch.last_w == Some(win_w)
        && latch.last_h == Some(win_h)
}

/// The electric blue between a teleporter's two ends.
const RIDE_TINT: [f32; 3] = [0.42, 0.68, 1.0];
/// How a fade takes the picture away, leaves it gone and gives it back.
const WHITE_OUT_MS: [i32; 3] = [500, 1_000, 500];
const BLACK_OUT_MS: [i32; 3] = [500, 500, 500];

fn fade(ms: i32, [comes, stays, goes]: [i32; 3]) -> f32 {
    let (ms, comes, stays, goes) = (ms as f32, comes as f32, stays as f32, goes as f32);
    (ms / comes).min((comes + stays + goes - ms) / goes).clamp(0.0, 1.0)
}
/// A zombie's blow: a red flash that is gone again at once.
const BLOW_TINT: [f32; 3] = [0.62, 0.02, 0.0];
const BLOW_ALPHA: f32 = 0.3;
const BLOW_MS: i32 = 420;
/// Zombie Blood's.
const BLOOD_TINT: [f32; 3] = [0.8, 0.16, 0.05];
const BLOOD_HAZE: f32 = 0.16;

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_flash_whiteout(
    cg_clock: Res<CgFrameClock>,
    screen: Res<AppScreen>,
    surface: Res<crate::surface::Hud2dSurface>,
    presented: Res<PresentedSnapshot>,
    local: Res<LocalPresentClient>,
    mut latch: ResMut<FlashWhiteoutLatch>,
    mut hud_images: ResMut<HudImages>,
    mut images: ResMut<Assets<Image>>,
    mut gaps: ResMut<HudPresentationGaps>,
    mut job: ResMut<FlashGpuJob>,
    mut started: MessageReader<LifeStarted>,
) {
    *job = FlashGpuJob::Idle;
    for ev in started.read() {
        if ev.client == local.0.0 {
            latch.packed = PackedList::default();
            latch.saved = PackedList::default();
            latch.last_alpha = None;
            latch.last_start = None;
        }
    }
    gaps.clear(HudGap::FlashWhiteout);
    if !matches!(*screen, AppScreen::InGame) {
        request_hide(&mut job, latch.packed.is_empty());
        return;
    }
    if !surface.is_ready() {
        request_hide(&mut job, latch.packed.is_empty());
        return;
    }
    let Some(ps) = presented.player(local.0) else {
        request_hide(&mut job, latch.packed.is_empty());
        return;
    };
    let remaining = cg_is_flashbanged(
        cg_clock.time(),
        ps.shellshock_time,
        ps.shellshock_duration,
        SCREEN_BLEND_FLASHED,
    );
    let gassed = ps.shellshock_index == HOST_SHOCK_TABUN_GAS_MP;
    // A teleporter's electric haze hides the room between its two ends.
    let riding = presented
        .snapshot()
        .and_then(|s| s.meta.zombies.as_ref())
        .is_some_and(|z| z.players.iter().any(|p| p.id == local.0 && p.riding));
    let spirit = presented
        .snapshot()
        .and_then(|s| s.meta.zombies.as_ref())
        .and_then(|z| z.players.iter().find(|p| p.id == local.0))
        .map_or(0, |p| p.spirit);
    let bloody = presented
        .snapshot()
        .and_then(|s| s.meta.zombies.as_ref())
        .is_some_and(|z| z.players.iter().any(|p| p.id == local.0 && p.blood > 0));
    let starts = match spirit {
        sim::SPIRIT_WHITE => Some(true),
        sim::SPIRIT_BLACK => Some(false),
        _ => None,
    };
    let clock = cg_clock.time();
    let span = |white: bool| if white { WHITE_OUT_MS } else { BLACK_OUT_MS };
    if let Some(white) = starts
        && latch.passage.is_none_or(|(was, _)| was != white)
    {
        latch.passage = Some((white, clock));
    }
    if starts.is_none()
        && latch.passage.is_some_and(|(white, since)| !(0..span(white).iter().sum()).contains(&(clock - since)))
    {
        latch.passage = None;
    }
    let passage = latch.passage;
    let zombies = presented.snapshot().is_some_and(|s| s.meta.zombies.is_some());
    if latch.blow.is_none_or(|(was, _)| was != ps.damage_event) {
        let felt = latch.blow.is_some() && ps.health < ps.max_health;
        latch.blow = Some((ps.damage_event, if felt { clock } else { clock - BLOW_MS }));
    }
    let blow = latch
        .blow
        .map(|(_, since)| 1.0 - (clock - since) as f32 / BLOW_MS as f32)
        .filter(|left| zombies && passage.is_none() && !riding && remaining <= 0 && (0.0..=1.0).contains(left) && *left > 0.0);
    let blend = if let Some((white, since)) = passage {
        Some((fade(clock - since, span(white)), 0.0))
    } else if let Some(left) = blow {
        Some((left * BLOW_ALPHA, 0.0))
    } else if riding {
        let t = cg_clock.time() as f32 / 1_000.0;
        let flicker = (t * 37.0).sin() * (t * 23.0).sin();
        Some((0.88 + 0.1 * flicker, 0.0))
    } else if bloody && remaining <= 0 {
        Some((BLOOD_HAZE, 0.0))
    } else if gassed {
        (remaining > 0).then(|| (gas_haze(remaining) * GAS_ALPHA, 0.0))
    } else {
        cg_shellshock_flash_blend(remaining, FLASHBANG_WHITE_FADE_MS, FLASHBANG_SHOT_FADE_MS)
    };
    let tint = match () {
        () if passage.is_some() => [f32::from(u8::from(passage.is_some_and(|p| p.0))); 3],
        () if blow.is_some() => BLOW_TINT,
        () if riding => RIDE_TINT,
        () if gassed => GAS_TINT,
        () if bloody && remaining <= 0 => BLOOD_TINT,
        () => [1.0; 3],
    };
    let Some((white, shot)) = blend else {
        latch.last_start = None;
        request_hide(&mut job, latch.packed.is_empty());
        return;
    };
    if latch.last_start != Some(ps.shellshock_time) {
        latch.last_start = Some(ps.shellshock_time);
        latch.save_sequence = latch.save_sequence.wrapping_add(1);
        latch.last_alpha = None;
    }
    let win_w = surface.width();
    let win_h = surface.height();
    let Some(color) = hud_images.get(
        crate::images::HUD_CHROME_NAMESPACE,
        FLASH_WHITE_IMAGE,
        &mut images,
    ) else {
        gaps.raise(GapCause::FlashWhiteoutImageMissing {
            name: FLASH_WHITE_IMAGE.to_owned(),
            miss: hud_images.miss_reason(),
        });
        request_hide(&mut job, latch.packed.is_empty());
        return;
    };
    if skip_rewrite(&latch, (white, shot), win_w, win_h) {
        *job = FlashGpuJob::Write;
        return;
    }
    let full_screen = |alpha: f32, site: &'static str| Draw2dList {
        cmds: vec![Draw2dCmd {
            material_namespace: crate::images::HUD_CHROME_NAMESPACE,
            x: 0.0,
            y: 0.0,
            w: win_w,
            h: win_h,
            s0: 0.0,
            t0: 0.0,
            s1: 1.0,
            t1: 1.0,
            color: [tint[0], tint[1], tint[2], alpha],
            material: FLASH_WHITE_IMAGE.into(),
            op: Draw2dOp::StretchPic,
            provenance: Draw2dProvenance::CgDraw { site },
            layer: 0,
        }],
    };
    let (Some(saved_quad), Some(white_quad)) = (
        tessellate(&full_screen(shot, "flash_saved_screen"))
            .0
            .into_iter()
            .next(),
        tessellate(&full_screen(white, "flash_whiteout"))
            .0
            .into_iter()
            .next(),
    ) else {
        request_hide(&mut job, latch.packed.is_empty());
        return;
    };
    latch.saved = crate::gpu_list::pack_saved_screen(&saved_quad, color.clone());
    latch.packed = crate::gpu_list::pack_modulate(&white_quad, color);
    latch.last_w = Some(win_w);
    latch.last_h = Some(win_h);
    latch.last_alpha = Some((white, shot));
    *job = FlashGpuJob::Write;
}

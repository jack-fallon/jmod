//! The player's HUD colours (`frame::GameSettings::hud_colors`), kept where
//! every HUD painter can read them without another system parameter.

use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;
use frame::HudColorSlot;

static CHOSEN: AtomicU32 = AtomicU32::new(0);

pub(crate) fn sync_hud_colors(settings: Res<frame::GameSettings>) {
    if settings.is_changed() {
        CHOSEN.store(u32::from_le_bytes(settings.hud_colors), Ordering::Relaxed);
    }
}

/// The colour chosen for `slot`, or `mw2` (the element's MW2 colour).
pub(crate) fn color(slot: HudColorSlot, mw2: [f32; 3]) -> [f32; 3] {
    let chosen = CHOSEN.load(Ordering::Relaxed).to_le_bytes()[slot as usize];
    frame::HUD_COLORS
        .get(usize::from(chosen))
        .and_then(|(_, rgb)| *rgb)
        .unwrap_or(mw2)
}

/// Gives MW2's yellow and gold text `slot`'s colour, keeping alpha.
pub(crate) fn recolor_yellow(color: &mut [f32; 4], slot: HudColorSlot) {
    let [r, g, b, _] = *color;
    if r > 0.85 && g > 0.6 && b < r - 0.3 {
        let rgb = self::color(slot, [r, g, b]);
        color[..3].copy_from_slice(&rgb);
    }
}

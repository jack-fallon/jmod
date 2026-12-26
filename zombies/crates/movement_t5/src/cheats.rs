//! The match host's cheats that reach into Black Ops' movement and weapon
//! rules. The host plays in the process that runs the match, so its server
//! and its own prediction read the same values. All are off unless the
//! host's console turns them on.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::tuning;

static INFINITE_AMMO: AtomicBool = AtomicBool::new(false);
static RAPID_FIRE: AtomicBool = AtomicBool::new(false);
static NO_SPREAD: AtomicBool = AtomicBool::new(false);
static NO_RECOIL: AtomicBool = AtomicBool::new(false);
/// `f32` bits.
static JUMP_HEIGHT: AtomicU32 = AtomicU32::new(tuning::JUMP_HEIGHT.to_bits());

/// How many times faster a firing weapon's time runs with rapid fire.
pub(crate) const RAPID_FIRE_RATE: i32 = 3;

pub fn set(infinite_ammo: bool, rapid_fire: bool, no_spread: bool, no_recoil: bool) {
    INFINITE_AMMO.store(infinite_ammo, Relaxed);
    RAPID_FIRE.store(rapid_fire, Relaxed);
    NO_SPREAD.store(no_spread, Relaxed);
    NO_RECOIL.store(no_recoil, Relaxed);
}

/// `None` is the game's own.
pub fn set_jump_height(height: Option<f32>) {
    JUMP_HEIGHT.store(height.unwrap_or(tuning::JUMP_HEIGHT).to_bits(), Relaxed);
}

pub(crate) fn infinite_ammo() -> bool {
    INFINITE_AMMO.load(Relaxed)
}

pub(crate) fn rapid_fire() -> bool {
    RAPID_FIRE.load(Relaxed)
}

pub fn no_spread() -> bool {
    NO_SPREAD.load(Relaxed)
}

pub fn no_recoil() -> bool {
    NO_RECOIL.load(Relaxed)
}

pub(crate) fn jump_height() -> f32 {
    f32::from_bits(JUMP_HEIGHT.load(Relaxed))
}

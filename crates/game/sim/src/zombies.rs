//! Round-based zombies.

use crate::creatures::Creature;
use crate::frame::FrameWorld;
use crate::world::{ClientId, Tick};

pub(crate) fn scaled_damage(_world: &FrameWorld, _attacker: ClientId, damage: i32, _now: i32) -> i32 {
    damage
}

pub(crate) fn on_hurt(
    _world: &mut FrameWorld,
    _tick: Tick,
    _attacker: ClientId,
    _victim: &Creature,
    _died: bool,
    _head: bool,
    _melee: bool,
) {
}

pub(crate) fn attack_sound(_world: &mut FrameWorld, _tick: Tick, _body: &Creature) {}

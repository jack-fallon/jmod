#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmmoRechargeFacts {
    pub interval_ms: i32,
    pub amount: i32,
    pub delay_ms: i32,
}

impl AmmoRechargeFacts {
    pub fn is_valid(self) -> bool {
        self.interval_ms > 0 && self.amount > 0 && self.delay_ms >= 0
    }

    fn interval(self, fast_reload: bool) -> i32 {
        if fast_reload {
            (self.interval_ms as f32 * crate::PERK_WEAP_RELOAD_MULTIPLIER_DEFAULT + 0.5) as i32
        } else {
            self.interval_ms
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AmmoRechargePhase {
    #[default]
    Idle,
    Waiting,
    Charging,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmmoRechargeState {
    pub remaining_ms: i32,
    pub phase: AmmoRechargePhase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmmoRechargeEvent {
    pub started: bool,
    pub finished: bool,
}

pub fn recharge_ammo(
    state: &mut AmmoRechargeState,
    facts: AmmoRechargeFacts,
    elapsed_ms: i32,
    firing: bool,
    fast_reload: bool,
    clip: &mut i32,
    capacity: i32,
) -> AmmoRechargeEvent {
    let mut event = AmmoRechargeEvent::default();
    state.remaining_ms = state.remaining_ms.saturating_sub(elapsed_ms.max(0)).max(0);
    let interval = facts.interval(fast_reload);
    if firing {
        state.remaining_ms = if fast_reload {
            interval
        } else {
            facts.delay_ms
        };
        state.phase = AmmoRechargePhase::Waiting;
    } else if state.remaining_ms == 0 {
        if state.phase == AmmoRechargePhase::Waiting {
            event.started = true;
            state.phase = AmmoRechargePhase::Charging;
        }
        let amount = facts.amount.min(capacity.saturating_sub(*clip).max(0));
        if amount > 0 {
            *clip += amount;
            if *clip == capacity {
                event.finished = true;
                state.phase = AmmoRechargePhase::Idle;
            }
        }
        state.remaining_ms = interval;
    }
    event
}

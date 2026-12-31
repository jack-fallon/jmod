//! Die Rise's leapers, which come in place of the hounds: out of the vents
//! and shafts, fast and on all fours. Whoever misses none of their shots in
//! such a round gets points for it, and if nobody missed there is a perk to
//! be had besides.

use super::*;

const ACCURATE: i32 = 2_000;

#[derive(Clone, Debug, Default)]
pub(super) struct LeaperHost {
    /// Trigger pulls, and those that hit, of everybody this round.
    shots: Vec<(ClientId, u32, u32)>,
    counts: bool,
}

pub(super) fn are_here(z: &Zombies) -> bool {
    z.map.rules.black_ops_2() && z.map.name == "zm_highrise"
}

pub(super) fn begins(z: &mut Zombies) {
    z.host.leapers = LeaperHost {
        shots: Vec::new(),
        counts: true,
    };
}

/// One pull of the trigger, and whether anything felt it.
pub(crate) fn fired(world: &mut FrameWorld, id: ClientId, hit: bool) {
    let Some(z) = world.zombies.as_mut().filter(|z| z.host.leapers.counts) else {
        return;
    };
    let shots = &mut z.host.leapers.shots;
    let i = shots.iter().position(|s| s.0 == id).unwrap_or_else(|| {
        shots.push((id, 0, 0));
        shots.len() - 1
    });
    shots[i].1 += 1;
    shots[i].2 += u32::from(hit);
}

/// The last of them fell at `at`.
pub(crate) fn last_fell(world: &mut FrameWorld, tick: Tick, at: [f32; 3]) {
    let Some(z) = world.zombies.as_mut().filter(|z| z.host.leapers.counts) else {
        return;
    };
    let host = std::mem::take(&mut z.host.leapers);
    let everyone: Vec<ClientId> = z.view.players.iter().map(|p| p.id).collect();
    let missed = |id: &ClientId| host.shots.iter().any(|s| s.0 == *id && s.2 < s.1);
    let good: Vec<ClientId> = everyone.iter().copied().filter(|id| !missed(id)).collect();
    for id in &good {
        award(world, *id, ACCURATE);
    }
    diag::info!(
        Sim,
        "zombies: the last leaper; {} of {} never missed",
        good.len(),
        everyone.len()
    );
    if good.len() == everyone.len() {
        let beside = [at[0] + 30.0, at[1] + 30.0, at[2]];
        drop_power_up(world, tick, PowerUp::FreePerk, beside);
    }
}

pub(super) fn arrives(world: &mut FrameWorld, tick: Tick, at: [f32; 3]) {
    play(world, tick, "zmb_vocals_leaper_spawn", 2046, at);
    effect(world, tick, "maps/zombie/fx_zmb_leaper_spawn", at);
}

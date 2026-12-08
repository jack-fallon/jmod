//! Capture the Flag and Headquarters, after MW2's `ctf.gsc` and `koth.gsc`.

use crate::frame::FrameWorld;
use crate::objectives::{alive, drop_point, other_team, sound, team_of, touching_hulls};
use crate::{ClientId, MatchPhase, Tick};
use gamemode_iw4::{Team, ctf, koth};

fn sync_scores(world: &mut FrameWorld) {
    let scores = world.team_scores();
    world.objectives.scores = [0, scores.axis, scores.allies];
}

/// `ctf.gsc`: touch the enemy flag to take it, your own dropped flag to send it
/// home, and your base with the enemy flag while yours is home to score.
pub(crate) fn advance_ctf(world: &mut FrameWorld, tick: Tick) {
    sync_scores(world);
    if world.phase() != MatchPhase::Playing || world.objectives.match_over {
        return;
    }
    let now = tick.0.saturating_mul(crate::MATCH_TICK_MS);
    let mut state = std::mem::take(&mut world.objectives);
    for flag in &mut state.portables {
        flag.view.users.clear();
        if let Some(id) = flag.carrier {
            let origin = world.player(id).map(|p| p.origin);
            match origin {
                Some(origin) if alive(world, id) => {
                    flag.view.origin = origin;
                    continue;
                }
                _ => {
                    flag.carrier = None;
                    flag.view.origin = drop_point(world, origin.unwrap_or(flag.view.origin));
                    flag.dropped_at_ms = Some(now);
                    sound(world, tick, flag.view.origin, "mp_war_objective_lost");
                }
            }
        }
        if flag
            .dropped_at_ms
            .is_some_and(|at| now.saturating_sub(at) >= ctf::RETURN_MS)
        {
            flag.return_home();
            sound(world, tick, flag.home, "mp_obj_returned");
        }
    }
    for index in 0..state.portables.len() {
        let flag = &state.portables[index];
        if flag.carrier.is_some() {
            continue;
        }
        let toucher = world.client_ids_sorted().into_iter().find(|id| {
            alive(world, *id)
                && world.player(*id).is_some_and(|p| flag.touched_by(p.origin))
                && (team_of(world, *id) != flag.view.owner || !flag.at_home())
                && !state.portables.iter().any(|f| f.carrier == Some(*id))
        });
        let Some(id) = toucher else {
            continue;
        };
        let flag = &mut state.portables[index];
        if team_of(world, id) == flag.view.owner {
            flag.return_home();
            let home = flag.home;
            world.push_hud_splash(id, "flagreturn", 0, 50);
            world.give_player_objective_score(id, 50);
            sound(world, tick, home, "mp_obj_returned");
        } else {
            flag.carrier = Some(id);
            flag.dropped_at_ms = None;
            let origin = flag.view.origin;
            crate::score::broadcast_card(world, id, "callout_flagpickup");
            world.push_hud_splash(id, "flagpickup", 0, 50);
            world.give_player_objective_score(id, 50);
            sound(world, tick, origin, "mp_obj_taken");
        }
    }
    let captures: Vec<(usize, ClientId)> = state
        .portables
        .iter()
        .enumerate()
        .filter_map(|(index, flag)| {
            let id = flag.carrier?;
            let base = state
                .portables
                .iter()
                .find(|f| f.view.owner == other_team(flag.view.owner))?;
            let at_base = world.player(id).is_some_and(|p| {
                let dz = p.origin[2] - base.home[2];
                (p.origin[0] - base.home[0]).hypot(p.origin[1] - base.home[1]) <= base.radius
                    && (-crate::bullet_collision::PLAYER_MAXS[2]..=base.height).contains(&dz)
            });
            (at_base && base.at_home()).then_some((index, id))
        })
        .collect();
    for (index, id) in captures {
        let team = team_of(world, id);
        let now_ms = crate::hudelem::hud_level_time_ms(tick);
        world.grant_team_objective_points(team, 1, now_ms);
        world.give_player_objective_score(id, 100);
        world.push_hud_splash(id, "flag_capture", 0, 100);
        crate::score::broadcast_card(world, id, "callout_flagcapture");
        let flag = &mut state.portables[index];
        flag.return_home();
        sound(world, tick, flag.home, "mp_obj_captured");
    }
    world.objectives = state;
    sync_scores(world);
}

fn pick_radio(world: &mut FrameWorld, count: usize, previous: Option<u32>) -> u32 {
    if count < 2 {
        return 0;
    }
    loop {
        let pick = world.combat_rng_mut().next_u32() % count as u32;
        if Some(pick) != previous {
            return pick;
        }
    }
}

/// `koth.gsc` with `koth_kothmode` 1: the HQ appears, is captured by standing
/// in it, scores its owners every five seconds, flips to the enemy when they
/// take it, and goes offline a minute after its first capture.
pub(crate) fn advance_hq(world: &mut FrameWorld, tick: Tick) {
    sync_scores(world);
    if world.phase() != MatchPhase::Playing
        || world.objectives.match_over
        || world.objectives.radios.is_empty()
    {
        return;
    }
    let now = tick.0.saturating_mul(crate::MATCH_TICK_MS);
    let now_ms = crate::hudelem::hud_level_time_ms(tick);
    let mut state = std::mem::take(&mut world.objectives);
    let Some(active) = state.hq_active else {
        let next = *state
            .hq_next_at_ms
            .get_or_insert(now.saturating_add(koth::FIRST_DELAY_MS));
        if now >= next {
            let pick = pick_radio(world, state.radios.len(), state.hq_previous);
            state.hq_active = Some(pick);
            state.hq_next_at_ms = None;
            let radio = &mut state.radios[pick as usize];
            radio.view.owner = Team::Free;
            radio.view.progress = 0.0;
            radio.view.capturing = Team::Free;
            let origin = radio.view.origin;
            sound(world, tick, origin, "mp_suitcase_pickup");
        }
        world.objectives = state;
        return;
    };
    let radio = &mut state.radios[active as usize];
    let touching: Vec<(ClientId, Team)> = world
        .client_ids_sorted()
        .into_iter()
        .filter(|id| {
            alive(world, *id)
                && world
                    .player(*id)
                    .is_some_and(|p| touching_hulls(p.origin, &radio.hulls))
        })
        .map(|id| (id, team_of(world, id)))
        .collect();
    radio.view.users = touching.iter().map(|(id, _)| *id).collect();
    let count = |team: Team| touching.iter().filter(|(_, t)| *t == team).count() as u32;
    let (axis, allies) = (count(Team::Axis), count(Team::Allies));
    radio.view.contested = axis > 0 && allies > 0;
    let claim = match (axis, allies) {
        (0, 0) => Team::Free,
        (_, 0) => Team::Axis,
        (0, _) => Team::Allies,
        _ => radio.view.capturing,
    };
    if claim == Team::Free || claim == radio.view.owner {
        radio.view.capturing = Team::Free;
        radio.view.progress = 0.0;
    } else {
        if radio.view.capturing != claim {
            radio.view.progress = 0.0;
        }
        radio.view.capturing = claim;
        if !radio.view.contested {
            let rate = count(claim) as f32;
            radio.view.progress += crate::MATCH_TICK_MS as f32 * rate / koth::CAPTURE_MS as f32;
        }
        if radio.view.progress >= 1.0 {
            radio.view.owner = claim;
            radio.view.progress = 0.0;
            radio.view.capturing = Team::Free;
            let capturer = touching
                .iter()
                .find(|(_, t)| *t == claim)
                .map(|(id, _)| *id);
            let origin = radio.view.origin;
            if state.hq_expire_at_ms.is_none() {
                state.hq_expire_at_ms = Some(now.saturating_add(koth::AUTO_DESTROY_MS));
            }
            state.hq_award_at_ms = Some(now);
            if let Some(id) = capturer {
                world.give_player_objective_score(id, koth::CAPTURE_PLAYER_POINTS);
                world.push_hud_splash(id, "capture", 0, koth::CAPTURE_PLAYER_POINTS);
                crate::score::broadcast_card(world, id, "callout_capturedhq");
            }
            sound(world, tick, origin, "mp_war_objective_taken");
        }
    }
    let owner = state.radios[active as usize].view.owner;
    if owner != Team::Free && state.hq_award_at_ms.is_some_and(|at| now >= at) {
        world.grant_team_objective_points(owner, koth::AWARD_POINTS, now_ms);
        state.hq_award_at_ms = Some(now.saturating_add(koth::AWARD_INTERVAL_MS));
    }
    if state.hq_expire_at_ms.is_some_and(|at| now >= at) {
        let radio = &mut state.radios[active as usize];
        radio.view.owner = Team::Free;
        radio.view.progress = 0.0;
        radio.view.capturing = Team::Free;
        radio.view.users.clear();
        state.hq_previous = Some(active);
        state.hq_active = None;
        state.hq_expire_at_ms = None;
        state.hq_award_at_ms = None;
        state.hq_next_at_ms = Some(now.saturating_add(koth::MOVE_DELAY_MS));
    }
    world.objectives = state;
    sync_scores(world);
}

use math_iw4::angle_vectors;
use sim::{ClientId, ClientLifecycle, Snapshot};

use crate::observation::{
    BotObservation, Contact, DEFAULT_OBJECTIVE_RADIUS, KnowledgeSource, ModeObjective, SelfState,
    Visibility, WeaponAction, WeaponSlot,
};
use crate::query::{QuerySubsystem, SightSample, WorldQuery};

pub const SIGHT_RANGE_IN: f32 = 5906.0;
pub const SIGHT_FOV_DEG: f32 = 90.0;
const PROBE_CHEST_Z: f32 = 48.0;
const PROBE_HEAD_Z: f32 = 64.0;
const PROBE_FEET_Z: f32 = 8.0;
/// Perception's share of the shared quota, so routing and firing keep theirs.
const SIGHT_PROBES: u32 = 6;
/// Gunfire shows on the minimap about this far out.
const HEAR_RANGE_IN: f32 = 3000.0;
/// A hit is fresh enough to turn toward for this long.
const HURT_FRESH_MS: i32 = 1500;

pub fn observe(
    snapshot: &Snapshot,
    bot: ClientId,
    world: &mut impl WorldQuery,
) -> Option<BotObservation> {
    observe_focused(snapshot, bot, world, None)
}

/// `focus` is the client the bot has already committed to. It is probed before
/// the rotation spends the same allowance on acquisition candidates, so a
/// committed target is the last thing perception gives up, not the first.
pub fn observe_focused(
    snapshot: &Snapshot,
    bot: ClientId,
    world: &mut impl WorldQuery,
    focus: Option<ClientId>,
) -> Option<BotObservation> {
    let meta = snapshot.meta.for_client(bot)?;
    let ps = snapshot
        .players
        .iter()
        .find(|(id, _)| *id == bot)
        .map(|(_, ps)| ps)?;
    let team = meta.client_state_team;
    world.enter(QuerySubsystem::Perception);
    let self_state = SelfState {
        life_sequence: meta.life_sequence,
        id: bot,
        lifecycle: meta.lifecycle,
        origin: ps.origin,
        viewangles: ps.viewangles,
        delta_angles: ps.delta_angles,
        view_height: ps.view_height_current,
        stance: crate::observation::Stance::from_view_height(ps.view_height_current),
        health: ps.health,
        weapon: ps.weapon as u16,
        weapon_class: world.weapon_class(ps.weapon as u16),
        weapon_action: WeaponAction::from_weaponstate(ps.weaponstate_primary),
        ammo_clip: meta.ammo_clip,
        ammo_stock: meta.ammo_stock,
        team,
        frags: offhand_count(ps, world, |w, id| w.weapon_lethal_grenade(id)),
        stuns: offhand_count(ps, world, |w, id| w.weapon_stun_grenade(id)),
    };
    let inventory = own_inventory(ps, meta, world);
    let mut seen = Vec::new();
    let mut unsensed = Vec::new();
    if meta.lifecycle != ClientLifecycle::Alive {
        // A bot that is not alive performs no probe, so it makes no negative
        // observation either.
        unsensed.extend(
            snapshot
                .players
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| *id != bot),
        );
    } else {
        let eye = [
            ps.origin[0],
            ps.origin[1],
            ps.origin[2]
                + if ps.view_height_current > 1.0 {
                    ps.view_height_current
                } else {
                    60.0
                },
        ];
        let (forward, _, _) = angle_vectors(ps.viewangles);
        let fov = crate::skill::difficulty()
            .skill()
            .fov_deg
            .max(SIGHT_FOV_DEG * 0.5);
        let half = (fov * 0.5).to_radians().cos();
        // Rotate probes so occluded clients at the front of the snapshot cannot
        // monopolize perception.
        let mut probes = SIGHT_PROBES;
        let count = snapshot.players.len();
        let start = (snapshot.tick.0 as usize / 2 + bot.0 as usize) % count.max(1);
        for index in probe_order(snapshot, start, count, focus) {
            let (id, other) = &snapshot.players[index];
            if *id == bot {
                continue;
            }
            let Some(other_meta) = snapshot.meta.for_client(*id) else {
                continue;
            };
            if other_meta.lifecycle != ClientLifecycle::Alive {
                continue;
            }
            if snapshot.meta.kind.is_team() && other_meta.client_state_team == team {
                continue;
            }
            // Out of range or outside the cone is a complete answer on its own;
            // only a client that needed a probe it did not get is unsensed.
            if !in_range_and_fov(ps.origin, other.origin, forward, half) {
                continue;
            }
            if probes == 0 {
                unsensed.push(*id);
                continue;
            }
            match probe_visible(world, bot, eye, other.origin, *id, &mut probes) {
                Visibility::Seen => seen.push(Contact {
                    id: *id,
                    origin: other.origin,
                    source: KnowledgeSource::CurrentlySeen,
                    seen_tick: snapshot.tick.0,
                    confidence: 1.0,
                }),
                Visibility::NotSeen => {}
                Visibility::Unknown => unsensed.push(*id),
            }
        }
    }
    let heard = if meta.lifecycle == ClientLifecycle::Alive {
        heard_contacts(snapshot, bot, team, ps.origin, &seen, world)
    } else {
        Vec::new()
    };
    let objectives = public_objectives(snapshot, bot, team);
    Some(BotObservation {
        tick: snapshot.tick.0,
        time_ms: snapshot.tick.0 as i32 * 50,
        self_state,
        inventory,
        seen,
        unsensed,
        heard,
        events: Vec::new(),
        objective: objectives
            .iter()
            .copied()
            .min_by(|a, b| dist2(ps.origin, a.origin).total_cmp(&dist2(ps.origin, b.origin))),
        objectives,
    })
}

fn in_range_and_fov(from: [f32; 3], to: [f32; 3], forward: [f32; 3], min_dot: f32) -> bool {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if len2 > SIGHT_RANGE_IN * SIGHT_RANGE_IN || len2 <= 0.0001 {
        return false;
    }
    let len = len2.sqrt();
    let dir = [d[0] / len, d[1] / len, d[2] / len];
    dir[0] * forward[0] + dir[1] * forward[1] + dir[2] * forward[2] >= min_dot
}

/// The bot's own carried weapons with the ammunition the match state holds for
/// them. Enemy inventories and positions are never read here.
/// Rounds left in the offhands `kind` picks out.
fn offhand_count<W: WorldQuery>(
    ps: &playerstate_iw4::PlayerState,
    world: &W,
    kind: impl Fn(&W, u32) -> bool,
) -> i32 {
    ps.weapons
        .iter()
        .filter(|&&id| id > 0 && kind(world, id as u32))
        .filter_map(|&id| world.weapon_ammo_keys(id as u32))
        .map(|(ammo, clip)| {
            weapon_iw4::bg_get_ammo_not_in_clip(&ps.ammo, ammo)
                + weapon_iw4::bg_get_clip_for_hand(&ps.ammoclip, clip, 0)
        })
        .sum()
}

fn own_inventory(
    ps: &playerstate_iw4::PlayerState,
    meta: &sim::ClientSnapshotMeta,
    world: &impl WorldQuery,
) -> Vec<WeaponSlot> {
    ps.weapons
        .iter()
        .copied()
        .filter(|&id| id > 0)
        .filter_map(|id| {
            let weapon = u16::try_from(id).ok()?;
            let facts = world.weapon_facts(weapon)?;
            let (clip, stock) = meta
                .ammo_by_weapon
                .iter()
                .find(|(owned, _, _)| *owned == id as u32)
                .map_or((0, 0), |(_, clip, stock)| (*clip, *stock));
            Some(WeaponSlot {
                weapon,
                class: world.weapon_class(weapon),
                facts,
                clip,
                stock,
            })
        })
        .collect()
}

/// Snapshot indices in the order perception spends its allowance: the committed
/// target first, then the tick's rotation.
fn probe_order(
    snapshot: &Snapshot,
    start: usize,
    count: usize,
    focus: Option<ClientId>,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).map(|offset| (start + offset) % count).collect();
    if let Some(focus) = focus
        && let Some(at) = order
            .iter()
            .position(|index| snapshot.players[*index].0 == focus)
    {
        let first = order.remove(at);
        order.insert(0, first);
    }
    order
}

fn probe_visible(
    world: &mut impl WorldQuery,
    bot: ClientId,
    eye: [f32; 3],
    origin: [f32; 3],
    target: ClientId,
    remaining: &mut u32,
) -> Visibility {
    let probes = [
        [origin[0], origin[1], origin[2] + PROBE_CHEST_Z],
        [origin[0], origin[1], origin[2] + PROBE_HEAD_Z],
        [origin[0], origin[1], origin[2] + PROBE_FEET_Z],
    ];
    // One positive probe settles the question; a negative one settles it only
    // when every probe actually ran and came back classified.
    let mut complete = true;
    for probe in probes {
        if *remaining == 0 {
            return Visibility::Unknown;
        }
        *remaining -= 1;
        match world.sight_ray(eye, probe, bot) {
            Ok(SightSample::Clear) => return Visibility::Seen,
            Ok(SightSample::HitPlayer { client, .. }) if client == target => {
                return Visibility::Seen;
            }
            Err(_) => {
                // The shared quota is gone; stop attributing denials to this bot.
                *remaining = 0;
                return Visibility::Unknown;
            }
            Ok(SightSample::Unknown) => complete = false,
            Ok(_) => {}
        }
    }
    if complete {
        Visibility::NotSeen
    } else {
        Visibility::Unknown
    }
}

fn public_objectives(snapshot: &Snapshot, bot: ClientId, team: i32) -> Vec<ModeObjective> {
    use crate::observation::{ObjectiveAction, TeamRole};
    use gamemode_iw4::dd;
    let state = &snapshot.meta.objectives;
    let mut result: Vec<_> = state
        .flags
        .iter()
        .filter(|f| f.owner as i32 != team)
        .map(|f| ModeObjective {
            id: f.id,
            origin: f.origin,
            touching: f.users.contains(&bot),
            progress: f.progress,
            ..ModeObjective::at(f.origin)
        })
        .collect();
    if state.round_end_at_ms.is_some() || state.match_over {
        return result;
    }
    let kind = snapshot.meta.kind;
    let team_of = |id: ClientId| snapshot.meta.for_client(id).map(|m| m.client_state_team);
    if let Some(radio) = state.hq_active.and_then(|i| state.radios.get(i as usize)) {
        result.push(ModeObjective {
            id: radio.view.id,
            origin: radio.view.origin,
            touching: radio.view.users.contains(&bot),
            progress: radio.view.progress,
            action: if radio.view.owner as i32 == team {
                ObjectiveAction::Defend
            } else {
                ObjectiveAction::Capture
            },
            ..ModeObjective::at(radio.view.origin)
        });
    }
    if kind == gamemode_iw4::GameModeKind::CaptureTheFlag {
        let home = state
            .portables
            .iter()
            .find(|f| f.view.owner as i32 == team)
            .map(|f| f.home);
        for flag in &state.portables {
            let mine = flag.view.owner as i32 == team;
            let goal = match flag.carrier {
                // Carrying their flag: run it home.
                Some(id) if id == bot => home,
                Some(id) if team_of(id) == Some(team) => None,
                Some(_) => Some(flag.view.origin),
                None if mine && flag.at_home() => None,
                None => Some(flag.view.origin),
            };
            if let Some(origin) = goal {
                result.push(ModeObjective {
                    id: flag.view.id,
                    origin,
                    touching: false,
                    ..ModeObjective::at(origin)
                });
            }
        }
        return result;
    }
    let carried_bomb = state.portables.first().filter(|b| !b.hidden);
    let bomb_carrier = carried_bomb.and_then(|b| b.carrier);
    // One player fetches a dropped bomb (two in Sabotage, where both teams
    // race for it); the rest of the team pushes up to the sites.
    let mut staging = false;
    if let Some(bomb) = carried_bomb.filter(|b| b.carrier.is_none()) {
        let may_carry =
            kind == gamemode_iw4::GameModeKind::Sabotage || state.attackers as i32 == team;
        if may_carry {
            let fetchers = if kind == gamemode_iw4::GameModeKind::Sabotage {
                2
            } else {
                1
            };
            let mut runners: Vec<(f32, ClientId)> = snapshot
                .players
                .iter()
                .filter(|(id, _)| {
                    snapshot.meta.for_client(*id).is_some_and(|m| {
                        m.lifecycle == ClientLifecycle::Alive && m.client_state_team == team
                    })
                })
                .map(|(id, ps)| (dist2(ps.origin, bomb.view.origin), *id))
                .collect();
            runners.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.0.cmp(&b.1.0)));
            if runners.iter().take(fetchers).any(|(_, id)| *id == bot) {
                result.push(ModeObjective {
                    id: bomb.view.id,
                    origin: bomb.view.origin,
                    ..ModeObjective::at(bomb.view.origin)
                });
            } else {
                staging = true;
            }
        }
    }
    let one_bomb = !state.portables.is_empty();
    let bomb_down = one_bomb && state.bombs.iter().any(|b| b.planted_at_ms.is_some());
    for b in state.bombs.iter().filter(|b| !b.destroyed) {
        // Each site is attacked by the team that does not own it.
        let attack = b.view.owner as i32 != team;
        let planted = b.planted_at_ms.is_some();
        if one_bomb && !planted {
            if bomb_down {
                continue;
            }
            let ours = bomb_carrier.is_some_and(|id| team_of(id) == Some(team));
            // Without the bomb there is nothing to plant: the team stages at
            // the sites while its runner fetches it. Sabotage defends only
            // against a carrier.
            if attack && !ours {
                if staging {
                    result.push(ModeObjective {
                        id: b.view.id,
                        round: state.round,
                        action: ObjectiveAction::Defend,
                        role: TeamRole::Cover,
                        origin: b.view.origin,
                        touching: b.view.users.contains(&bot),
                        ..ModeObjective::at(b.view.origin)
                    });
                }
                continue;
            }
            if !attack
                && kind == gamemode_iw4::GameModeKind::Sabotage
                && (ours || bomb_carrier.is_none())
            {
                continue;
            }
        }
        let action = match (attack, b.planted_at_ms.is_some()) {
            (true, false) => ObjectiveAction::Plant,
            (false, true) => ObjectiveAction::Defuse,
            _ => ObjectiveAction::Defend,
        };
        // Public teammates only; keep an active user assigned until interrupted.
        let carrier_actor = (one_bomb && attack && !planted)
            .then_some(bomb_carrier)
            .flatten();
        let actor = carrier_actor.or(b
            .user
            .filter(|id| {
                snapshot.meta.for_client(*id).is_some_and(|m| {
                    m.lifecycle == ClientLifecycle::Alive && m.client_state_team == team
                })
            })
            .or_else(|| {
                snapshot
                    .players
                    .iter()
                    .filter(|(id, _)| {
                        snapshot.meta.for_client(*id).is_some_and(|m| {
                            m.lifecycle == ClientLifecycle::Alive && m.client_state_team == team
                        })
                    })
                    .min_by(|(ia, a), (ib, c)| {
                        (!b.view.users.contains(ia))
                            .cmp(&(!b.view.users.contains(ib)))
                            .then_with(|| {
                                dist2(a.origin, b.view.origin)
                                    .total_cmp(&dist2(c.origin, b.view.origin))
                            })
                            .then_with(|| ia.0.cmp(&ib.0))
                    })
                    .map(|(id, _)| *id)
            }));
        let interaction_ms = match action {
            ObjectiveAction::Plant => dd::PLANT_MS,
            ObjectiveAction::Defuse => dd::DEFUSE_MS,
            _ => 0,
        };
        result.push(ModeObjective {
            id: b.view.id,
            round: state.round,
            action,
            active_user: b.user,
            role: if actor == Some(bot) {
                TeamRole::Actor
            } else {
                TeamRole::Cover
            },
            origin: b.view.origin,
            touching: b.view.users.contains(&bot),
            use_button: interaction_ms > 0 && actor == Some(bot),
            remaining_ms: Some(b.planted_at_ms.map_or(state.round_remaining_ms, |at| {
                dd::fuse_remaining_ms(snapshot.tick.0.saturating_mul(50).saturating_sub(at))
            })),
            interaction_ms,
            progress: if b.user == Some(bot) {
                b.view.progress
            } else {
                0.0
            },
            radius: DEFAULT_OBJECTIVE_RADIUS,
        });
    }
    result
}

/// Enemies a player would know about without seeing them: unsuppressed
/// gunfire within minimap range, and whoever hit this bot in the last moment
/// (the damage indicator points at them).
fn heard_contacts(
    snapshot: &Snapshot,
    bot: ClientId,
    team: i32,
    origin: [f32; 3],
    seen: &[Contact],
    world: &impl WorldQuery,
) -> Vec<Contact> {
    let enemy = |id: ClientId| {
        id != bot
            && !seen.iter().any(|c| c.id == id)
            && snapshot.meta.for_client(id).is_some_and(|m| {
                m.lifecycle == ClientLifecycle::Alive
                    && (!snapshot.meta.kind.is_team() || m.client_state_team != team)
            })
    };
    let position = |id: ClientId| {
        snapshot
            .players
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, ps)| ps.origin)
    };
    let mut heard: Vec<Contact> = Vec::new();
    let mut add = |id: ClientId, confidence: f32| {
        if heard.iter().any(|c| c.id == id) {
            return;
        }
        if let Some(at) = position(id) {
            heard.push(Contact {
                id,
                origin: at,
                source: KnowledgeSource::Heard,
                seen_tick: snapshot.tick.0,
                confidence,
            });
        }
    };
    let now_ms = sim::level_time_ms(snapshot.tick);
    for (attacker, at) in world.attackers_of(bot) {
        if now_ms.saturating_sub(at) <= HURT_FRESH_MS && enemy(attacker) {
            add(attacker, 0.8);
        }
    }
    for record in &snapshot.meta.entity_events {
        if record.event != entity_iw4::EntityEventKind::FIRE_WEAPON {
            continue;
        }
        let Ok(shooter) = u32::try_from(record.payload.number).map(ClientId) else {
            continue;
        };
        if !enemy(shooter) || world.weapon_silenced(record.payload.weapon) {
            continue;
        }
        if position(shooter).is_some_and(|at| dist2(at, origin) <= HEAR_RANGE_IN * HEAR_RANGE_IN) {
            add(shooter, 0.5);
        }
    }
    heard
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

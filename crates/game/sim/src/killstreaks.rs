use crate::frame::FrameWorld;
use crate::match_state::{
    CarePackage, ClientLifecycle, MortarRide, PaveLow, RavenRide, RemoteMissile, Uav,
};
use crate::world::{ClientId, Tick, inventory_add_weapon};
use gamemode_iw4::killstreaks::{self, Killstreak};

pub const fn model_source(kind: u32, id: u32) -> u32 {
    0x8000_0000 | (kind << 28) | (id & 0x0fff_ffff)
}

pub const UAV_MODEL_KIND: u32 = 1;
pub const CRATE_MODEL_KIND: u32 = 2;
pub const PAVELOW_MODEL_KIND: u32 = 3;
pub const LITTLE_BIRD_MODEL_KIND: u32 = 4;

pub(crate) fn model_id(kind: u32, id: u32) -> crate::ScriptModelId {
    crate::ScriptModelId::from_wire(model_source(kind, id))
}

pub(crate) fn remove_model(world: &mut FrameWorld, kind: u32, id: u32) {
    if let Some(number) = world.gentity_number(model_id(kind, id)) {
        world.remove_script_mover_by_number(number);
    }
}

pub(crate) fn on_death(world: &mut FrameWorld, victim: ClientId) {
    let meta = world.client_meta_mut(victim);
    meta.kill_streak = 0;
    meta.last_earned_streak = None;
}

pub(crate) fn remember_combat_weapon(world: &mut FrameWorld, id: ClientId) {
    let Some(weapon) = world.player(id).map(|ps| ps.weapon).filter(|&w| w != 0) else {
        return;
    };
    let name = world.weapon_script_name(weapon);
    if name.starts_with("killstreak_")
        || name == killstreaks::AIRDROP_MARKER_WEAPON
        || name == killstreaks::AIRDROP_MEGA_MARKER_WEAPON
    {
        return;
    }
    world.client_meta_mut(id).last_combat_weapon = weapon;
}

pub(crate) fn on_kill(world: &mut FrameWorld, victim: ClientId, attacker: ClientId) {
    if world.mode() == crate::CustomMode::GunGame {
        return;
    }
    let victim_streak = world.client_meta(victim).map_or(0, |m| m.kill_streak);
    let victim_loadout = class_streaks(world, victim);
    let victim_hardline = world.client_meta(victim).is_some_and(|m| {
        m.loadout.as_ref().is_some_and(|loadout| {
            crate::match_state::class_catalog_has(
                loadout.perks,
                crate::match_state::CLASS_CATALOG_HARDLINE,
            )
        })
    });
    if killstreaks::is_buzzkill(
        &victim_loadout,
        victim_streak,
        killstreaks::streak_modifier(victim_hardline),
        streak_set(),
    ) {
        world.push_hud_splash(attacker, "buzzkill", 0, 100);
    }
    if !world
        .client_meta(attacker)
        .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
    {
        return;
    }
    let (count, last, hardline) = {
        let meta = world.client_meta_mut(attacker);
        meta.kill_streak = meta.kill_streak.saturating_add(1);
        (
            meta.kill_streak,
            meta.last_earned_streak,
            meta.loadout.as_ref().is_some_and(|loadout| {
                crate::match_state::class_catalog_has(
                    loadout.perks,
                    crate::match_state::CLASS_CATALOG_HARDLINE,
                )
            }),
        )
    };
    let loadout = class_streaks(world, attacker);
    let awards: Vec<_> = killstreaks::earned(
        &loadout,
        count,
        last,
        killstreaks::streak_modifier(hardline),
        streak_set(),
    )
    .collect();
    let awarded = !awards.is_empty();
    for (streak, _count) in awards {
        let meta = world.client_meta_mut(attacker);
        meta.last_earned_streak = Some(streak);
        meta.owned_streaks.insert(0, streak);
        world.push_hud_splash(attacker, streak.pickup_splash(), 0, 0);
    }
    if awarded {
        sync_inventory(world, attacker);
    }
}

/// Whose killstreaks this edition runs.
#[must_use]
pub fn streak_set() -> killstreaks::StreakSet {
    match diag::edition::edition() {
        diag::edition::Edition::Jmod => killstreaks::StreakSet::Mw2,
        diag::edition::Edition::FutureWarfare => killstreaks::StreakSet::Nx1,
        diag::edition::Edition::CodOnline => killstreaks::StreakSet::CodOnline,
    }
}

/// The streaks `id`'s class runs: its picks, or the default set when it
/// picked none.
fn class_streaks(world: &FrameWorld, id: ClientId) -> Vec<Killstreak> {
    let tags = world
        .client_meta(id)
        .and_then(|m| m.loadout.as_ref())
        .map_or([killstreaks::NO_STREAK_TAG; 3], |l| l.streaks);
    let offered = Killstreak::offered(streak_set());
    let picked: Vec<_> = tags
        .into_iter()
        .filter_map(Killstreak::from_wire_tag)
        .filter(|streak| streak.ready() && offered.contains(streak))
        .collect();
    if picked.is_empty() {
        killstreaks::default_loadout(streak_set()).to_vec()
    } else {
        picked
    }
}

pub(crate) fn sync_inventory(world: &mut FrameWorld, id: ClientId) {
    let Some(owned) = world.client_meta(id).map(|m| m.owned_streaks.clone()) else {
        return;
    };
    let weapons: Vec<_> = owned
        .iter()
        .filter_map(|streak| {
            world
                .weapon_index_by_script_name(streak.weapon())
                .map(|index| {
                    let facts = world.combat_facts_for(index);
                    let (mut clip, _, mut stock) =
                        facts.map_or((0, 0, 0), |f| weapon_iw4::spawn_clip_stock(&f, 0));
                    if let Some(eq) = world
                        .equipment_facts_for(index)
                        .filter(|eq| eq.is_offhand())
                    {
                        clip = eq.spawn_clip_count();
                        stock = 0;
                    }
                    (*streak, index, facts, clip, stock)
                })
        })
        .collect();
    if let Some(ps) = world.player_mut(id) {
        for (_, weapon, facts, clip, stock) in &weapons {
            inventory_add_weapon(ps, *weapon, false);
            if let Some(facts) = facts {
                crate::step::seed_ps_ammo_tables(ps, *weapon, facts, *clip, 0, false, *stock);
            }
        }
        if let Some((_, weapon, _, _, _)) = weapons
            .first()
            .filter(|(_, weapon, _, _, _)| ps.weapons.contains(&(*weapon as i32)))
        {
            ps.action_slot_type[3] = 1;
            ps.action_slot_param[3] = *weapon as i32;
        } else {
            ps.action_slot_type[3] = 0;
            ps.action_slot_param[3] = 0;
        }
    }
    for (_, weapon, facts, clip, stock) in weapons {
        if facts.is_some() {
            world.client_meta_mut(id).set_ammo(weapon, clip, stock);
        }
    }
}

/// Which map selector a location killstreak opens.
fn location_kind(streak: Killstreak) -> u8 {
    match streak {
        Killstreak::PrecisionAirstrike => crate::match_state::LOCATION_SELECT_AIRSTRIKE,
        Killstreak::Harrier | Killstreak::MortarTeam | Killstreak::AdvancedMortarTeam => {
            crate::match_state::LOCATION_SELECT_HARRIER
        }
        Killstreak::StealthBomber => crate::match_state::LOCATION_SELECT_STEALTH_BOMBER,
        _ => crate::match_state::LOCATION_SELECT_NONE,
    }
}

pub(crate) fn use_selected(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    cmd: &playerstate_iw4::UserCmd,
) {
    // Putting the laptop away (or dying) closes the map selector; the
    // streak stays owned.
    if world.client_meta(id).is_some_and(|m| m.location_select != 0) {
        let holding = world.client_meta(id).is_some_and(|m| {
            m.lifecycle == ClientLifecycle::Alive
                && m.owned_streaks.first().is_some_and(|s| location_kind(*s) == m.location_select)
        }) && world.client_meta(id).and_then(|m| m.owned_streaks.first().copied()).and_then(|s| world.weapon_index_by_script_name(s.weapon())).is_some_and(|w| world.player(id).is_some_and(|ps| ps.weapon == w));
        if !holding {
            world.client_meta_mut(id).location_select = crate::match_state::LOCATION_SELECT_NONE;
        }
    }
    let Some(streak) = world
        .client_meta(id)
        .filter(|m| m.lifecycle == ClientLifecycle::Alive)
        .and_then(|m| m.owned_streaks.first().copied())
    else {
        return;
    };
    let Some(weapon) = world.weapon_index_by_script_name(streak.weapon()) else {
        return;
    };
    if !world.player(id).is_some_and(|ps| ps.weapon == weapon) {
        return;
    }
    // MW2: an enemy EMP knocks out killstreaks until it wears off.
    if crate::killstreaks_mw2::emp_hits(world, id, crate::level_time_ms(tick)) {
        return;
    }

    match streak {
        Killstreak::Uav => {
            let team = world.client_meta(id).map_or(0, |m| m.client_state_team);
            let team_based = world.bootstrap_ref().kind.is_team();
            let until =
                crate::level_time_ms(tick).saturating_add(killstreaks::UAV_DURATION_MS as i32);
            for recipient in world.client_ids_sorted() {
                if recipient == id
                    || (team_based
                        && world
                            .client_meta(recipient)
                            .is_some_and(|m| m.client_state_team == team))
                {
                    let meta = world.client_meta_mut(recipient);
                    meta.radar_until_ms = meta.radar_until_ms.max(until);
                }
            }
            let center = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            let id_value = tick.0.wrapping_mul(256).wrapping_add(id.0);
            let origin = [center[0] + 6_000.0, center[1], center[2] + 4_000.0];
            world.uavs.push(Uav {
                id: id_value,
                owner: id,
                team,
                center,
                origin,
                started_at_ms: crate::level_time_ms(tick),
                expires_at_ms: until,
                counter: false,
            });
            let _ = world.spawn_script_mover(model_id(UAV_MODEL_KIND, id_value), origin, [0.0; 3]);
        }
        Killstreak::Airdrop | Killstreak::EmergencyAirdrop => return,
        Killstreak::RcXd => {
            if world.publishes_snapshot() && !crate::creatures::launch_rcxd(world, tick, id) {
                return;
            }
        }
        Killstreak::HunterKiller => {
            if world.publishes_snapshot() && !crate::creatures::launch_hunter(world, tick, id) {
                return;
            }
        }
        Killstreak::AttackDogs => {
            if world.publishes_snapshot() && !crate::creatures::call_dogs(world, tick, id) {
                return;
            }
        }
        Killstreak::Juggernaut => {
            if world.publishes_snapshot() && !crate::killstreaks_codol::wear_juggernaut(world, id) {
                return;
            }
        }
        Killstreak::SamTurret => {
            if !crate::killstreaks_mw2::place_sentry(world, tick, id, killstreaks::AirSupport::SamTurret) {
                return;
            }
        }
        Killstreak::OrbitalVsat => crate::killstreaks_mw2::launch_orbital_vsat(world, tick, id),
        Killstreak::CounterUav => crate::killstreaks_mw2::launch_counter_uav(world, tick, id),
        Killstreak::Sentry => {
            if !crate::killstreaks_mw2::place_sentry(world, tick, id, killstreaks::AirSupport::Sentry) {
                return;
            }
        }
        Killstreak::AttackHelicopter => {
            if !crate::killstreaks_mw2::call_gunship(
                world,
                tick,
                id,
                killstreaks::AirSupport::AttackHelicopter,
                None,
            ) {
                return;
            }
        }
        Killstreak::PrecisionAirstrike
        | Killstreak::StealthBomber
        | Killstreak::Harrier
        | Killstreak::MortarTeam
        | Killstreak::AdvancedMortarTeam => {
            let bot = world.client_meta(id).is_some_and(|m| crate::rules::is_bot_name(&m.name));
            if bot {
                // Bots call it in where they look.
                if !crate::killstreaks_mw2::call_airstrike(world, tick, id, streak) {
                    return;
                }
            } else {
                // MW2: the laptop opens a map; the player clicks the spot
                // (and, for the bombers, the heading) and fire confirms it.
                let kind = location_kind(streak);
                if world.client_meta(id).is_some_and(|m| m.location_select != kind) {
                    world.client_meta_mut(id).location_select = kind;
                    return;
                }
                if cmd.buttons & playerstate_iw4::buttons::ATTACK == 0 {
                    return;
                }
                let Some((target, yaw)) =
                    crate::killstreaks_mw2::selected_target(world, id, cmd.selected_location)
                else {
                    return;
                };
                if !crate::killstreaks_mw2::call_airstrike_at(world, tick, id, streak, target, yaw) {
                    return;
                }
                world.client_meta_mut(id).location_select = crate::match_state::LOCATION_SELECT_NONE;
            }
        }
        Killstreak::ChopperGunner | Killstreak::Ac130 => {
            if !world.publishes_snapshot()
                || !crate::killstreaks_mw2::launch_gunner(world, tick, id, streak)
            {
                return;
            }
        }
        Killstreak::Emp => crate::killstreaks_mw2::detonate_emp(world, tick, id),
        Killstreak::Nuke => {
            if !crate::killstreaks_mw2::call_nuke(world, tick, id) {
                return;
            }
        }
        Killstreak::PredatorMissile => {
            if world.publishes_snapshot() && !launch_predator(world, tick, id) {
                return;
            }
        }
        Killstreak::RemoteMortar => {
            if world.publishes_snapshot() && !launch_remote_mortar(world, tick, id) {
                return;
            }
        }
        Killstreak::Exosuit => {
            if world.publishes_snapshot() && !wear_exosuit(world, id) {
                return;
            }
        }
        Killstreak::NightRaven => {
            if world.publishes_snapshot() && !launch_night_raven(world, tick, id) {
                return;
            }
        }
        Killstreak::HelicopterFlares => {
            // One helicopter in the air at a time (sentries and Harriers
            // do not count).
            if crate::killstreaks_mw2::helicopter_up(world) {
                return;
            }
            let now = crate::level_time_ms(tick);
            let center = world.player(id).map_or([0.0, 0.0, 850.0], |ps| {
                [
                    ps.origin[0],
                    ps.origin[1],
                    ps.origin[2] + killstreaks::FLY_HEIGHT_OVER_SITE,
                ]
            });
            let origin = [center[0] + 1_800.0, center[1], center[2]];
            let team = world.client_meta(id).map_or(0, |m| m.client_state_team);
            let burst_remaining = killstreaks::PAVELOW_BURST[0]
                + world.combat_rng_mut().next_index(
                    (killstreaks::PAVELOW_BURST[1] - killstreaks::PAVELOW_BURST[0] + 1) as usize,
                ) as u32;
            let id_value = tick.0.wrapping_mul(256).wrapping_add(id.0);
            world.pave_lows.push(PaveLow {
                id: id_value,
                owner: id,
                kind: killstreaks::AirSupport::PaveLow,
                team,
                origin,
                center,
                started_at_ms: now,
                expires_at_ms: now.saturating_add(killstreaks::PAVELOW_LOOP_MS as i32),
                health: 3_000,
                next_shot_ms: now.saturating_add(1_000),
                burst_remaining,
            });
            let _ =
                world.spawn_script_mover(model_id(PAVELOW_MODEL_KIND, id_value), origin, [0.0; 3]);
        }
    }
    consume_top(world, id, streak, weapon, false);
}

pub(crate) fn marker_fired(world: &mut FrameWorld, id: ClientId, weapon: u32) {
    let streak = match world.weapon_script_name(weapon) {
        killstreaks::AIRDROP_MARKER_WEAPON => Killstreak::Airdrop,
        killstreaks::AIRDROP_MEGA_MARKER_WEAPON => Killstreak::EmergencyAirdrop,
        _ => return,
    };
    if world.client_meta(id).and_then(|m| m.owned_streaks.first()) != Some(&streak) {
        return;
    }
    // The marker left the hand mid-throw: let the throw finish (its own end
    // state clears the offhand view and quick-raises the restored gun).
    consume_top(world, id, streak, weapon, true);
}

fn consume_top(
    world: &mut FrameWorld,
    id: ClientId,
    streak: Killstreak,
    weapon: u32,
    mid_throw: bool,
) {
    world.client_meta_mut(id).owned_streaks.remove(0);
    let still_owned = world
        .client_meta(id)
        .is_some_and(|m| m.owned_streaks.contains(&streak));
    let remembered = world.client_meta(id).map_or(0, |m| m.last_combat_weapon);
    let restore = world.player(id).map_or(0, |ps| {
        if remembered != 0 && ps.weapons.contains(&(remembered as i32)) {
            remembered
        } else {
            ps.weapons
                .iter()
                .filter_map(|&w| (w > 0).then_some(w as u32))
                .find(|&w| {
                    let name = world.weapon_script_name(w);
                    !name.starts_with("killstreak_")
                        && name != killstreaks::AIRDROP_MARKER_WEAPON
                        && name != killstreaks::AIRDROP_MEGA_MARKER_WEAPON
                })
                .unwrap_or(0)
        }
    });
    if let Some(ps) = world.player_mut(id) {
        ps.weapon = restore;
        ps.weapon_primary = restore;
        if !mid_throw {
            ps.weaponstate_primary = 0;
            ps.weapon_time = 0;
            ps.weapon_delay = 0;
        }
        if !still_owned {
            for slot in &mut ps.weapons {
                if *slot == weapon as i32 {
                    *slot = 0;
                }
            }
        }
    }
    sync_inventory(world, id);
}

pub(crate) fn marker_impact(
    world: &mut FrameWorld,
    tick: Tick,
    owner: ClientId,
    id: u32,
    origin: [f32; 3],
) {
    if !world.publishes_snapshot() || world.care_packages.iter().any(|p| p.id == id) {
        return;
    }
    // A marker that came to rest on someone (or a ledge's lip) drops the
    // crate onto the ground beneath it, not in the air where the marker is.
    let below = [origin[0], origin[1], origin[2] - 4_096.0];
    let ground = world.trace_world(origin, below, [0.0; 3], [0.0; 3], crate::CONTENTS_SOLID);
    let origin = if ground.fraction < 1.0 {
        [origin[0], origin[1], origin[2] + (below[2] - origin[2]) * ground.fraction]
    } else {
        origin
    };
    let now = crate::level_time_ms(tick);
    let ready_at_ms = now.saturating_add(killstreaks::airdrop_ready_ms());
    let team = world.client_meta(owner).map_or(0, |m| m.client_state_team);
    let contents = killstreaks::crate_contents(
        world.combat_rng_mut().next_u32(),
        streak_set(),
    );
    world.care_packages.push(CarePackage {
        id,
        owner,
        team,
        origin,
        contents,
        ready_at_ms,
        expires_at_ms: ready_at_ms.saturating_add(killstreaks::CRATE_TIMEOUT_MS as i32),
        capturer: None,
        capture_ms: 0,
    });
    diag::info!(
        Sim,
        "care package {id}: marker landed at {origin:?}; Little Bird inbound on heading {:.0}",
        killstreaks::airdrop_yaw_deg(id)
    );
    let pose = killstreaks::airdrop_pose(origin, id, 0);
    if let Some((heli, yaw)) = pose.heli {
        let _ = world.spawn_script_mover(model_id(LITTLE_BIRD_MODEL_KIND, id), heli, [0.0, yaw, 0.0]);
    }
}

/// `CarePackage::capture_ms` of a package whose crate was taken.
pub const CRATE_TAKEN: i32 = -1;

fn airdrop_elapsed(package: &CarePackage, now: i32) -> i32 {
    now - (package.ready_at_ms - killstreaks::airdrop_ready_ms())
}

/// Moves a care package's helicopter and crate along MW2's drop: the
/// Little Bird flies in, hovers, lets the crate fall and leaves.
fn fly_airdrop(world: &mut FrameWorld, tick: Tick, package: &CarePackage, now: i32) {
    let pose = killstreaks::airdrop_pose(package.origin, package.id, airdrop_elapsed(package, now));
    let heli_id = model_id(LITTLE_BIRD_MODEL_KIND, package.id);
    match pose.heli {
        Some((origin, yaw)) => match world.gentity_number(heli_id) {
            Some(number) => {
                world.set_script_mover_pose(number, origin, [0.0, yaw, 0.0]);
            }
            None => {
                let _ = world.spawn_script_mover(heli_id, origin, [0.0, yaw, 0.0]);
            }
        },
        None => remove_model(world, LITTLE_BIRD_MODEL_KIND, package.id),
    }
    if let Some(origin) = pose.crate_origin.filter(|_| package.capture_ms != CRATE_TAKEN) {
        if !pose.landed {
            crush_under_crate(world, tick, package, origin, now);
        }
        let crate_id = model_id(CRATE_MODEL_KIND, package.id);
        let yaw = killstreaks::airdrop_yaw_deg(package.id);
        match world.gentity_number(crate_id) {
            Some(number) => {
                world.set_script_mover_pose(number, origin, [0.0, yaw, 0.0]);
            }
            None => {
                let _ = world.spawn_script_mover(crate_id, origin, [0.0, yaw, 0.0]);
            }
        }
    }
}

/// Half the crate's footprint, units: MW2's `com_plasticcase` is about 64 by
/// 32; the long side is used both ways so a crate turned on its heading never
/// misses.
const CRATE_CRUSH_HALF: f32 = 32.0;
const PLAYER_CRUSH_RADIUS: f32 = 15.0;
const PLAYER_CRUSH_HEIGHT: f32 = 70.0;

/// MW2: a falling crate kills whoever it lands on, credited to the player
/// who called it in.
fn crush_under_crate(
    world: &mut FrameWorld,
    tick: Tick,
    package: &CarePackage,
    origin: [f32; 3],
    now: i32,
) {
    if !world.publishes_snapshot() {
        return;
    }
    let bottom = origin[2] - killstreaks::CRATE_REST_LIFT;
    let top = origin[2] + killstreaks::CRATE_REST_LIFT;
    let reach = CRATE_CRUSH_HALF + PLAYER_CRUSH_RADIUS;
    let victims: Vec<ClientId> = world
        .client_ids_sorted()
        .into_iter()
        .filter(|&id| {
            world.client_meta(id).is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
                && world.player(id).is_some_and(|ps| {
                    (ps.origin[0] - origin[0]).abs() <= reach
                        && (ps.origin[1] - origin[1]).abs() <= reach
                        && bottom <= ps.origin[2] + PLAYER_CRUSH_HEIGHT
                        && top >= ps.origin[2]
                })
        })
        .collect();
    if victims.is_empty() {
        return;
    }
    let weapon = world
        .weapon_index_by_script_name(killstreaks::AIRDROP_MARKER_WEAPON)
        .unwrap_or(0);
    let attacker_life = world
        .client_meta(package.owner)
        .map_or(crate::LifeSequence::default(), |m| m.life_sequence);
    for victim in victims {
        let Some(target_life) = world.client_meta(victim).map(|m| m.life_sequence) else {
            continue;
        };
        let intent = crate::damage::DamageAttempt {
            source: crate::DamageSource::Radius(model_id(CRATE_MODEL_KIND, package.id)),
            pellet: crate::PelletId(0),
            attacker: package.owner,
            attacker_life,
            target: victim,
            target_life,
            weapon,
            amount: 1_000,
            killcam_entity_start_time: now,
            inflictor_origin: Some(origin),
            hitloc: 0,
        };
        let _ = crate::damage::apply_damage_attempt(world, tick, &intent);
        diag::info!(Sim, "care package {}: crate landed on client {}", package.id, victim.0);
    }
}

pub(crate) fn advance_crates(
    world: &mut FrameWorld,
    tick: Tick,
    msec: i32,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
) {
    let now = crate::level_time_ms(tick);
    let mut packages = std::mem::take(&mut world.care_packages);
    for mut package in packages.drain(..) {
        if now >= package.expires_at_ms {
            remove_model(world, CRATE_MODEL_KIND, package.id);
            remove_model(world, LITTLE_BIRD_MODEL_KIND, package.id);
            continue;
        }
        if package.capture_ms == CRATE_TAKEN {
            // The crate is gone; the package stays until its helicopter has
            // flown off.
            if killstreaks::airdrop_pose(package.origin, package.id, airdrop_elapsed(&package, now))
                .heli
                .is_some()
            {
                fly_airdrop(world, tick, &package, now);
                world.care_packages.push(package);
            } else {
                remove_model(world, LITTLE_BIRD_MODEL_KIND, package.id);
            }
            continue;
        }
        fly_airdrop(world, tick, &package, now);
        if now < package.ready_at_ms {
            world.care_packages.push(package);
            continue;
        }
        let claimant = cmds.iter().find_map(|(id, cmd)| {
            if cmd.buttons & (playerstate_iw4::buttons::USE | playerstate_iw4::buttons::USE_RELOAD)
                == 0
            {
                return None;
            }
            let meta = world.client_meta(*id)?;
            if meta.lifecycle != ClientLifecycle::Alive {
                return None;
            }
            let ps = world.player(*id)?;
            let dist2 = ps
                .origin
                .iter()
                .zip(package.origin)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>();
            (dist2 <= killstreaks::CRATE_USE_RADIUS.powi(2)).then_some(*id)
        });
        if claimant != package.capturer {
            package.capturer = claimant;
            package.capture_ms = 0;
        }
        if let Some(id) = claimant {
            package.capture_ms = package.capture_ms.saturating_add(msec);
            let needed = if id == package.owner {
                killstreaks::CRATE_OWNER_USE_MS
            } else {
                killstreaks::CRATE_OTHER_USE_MS
            };
            if package.capture_ms >= needed {
                capture_crate(world, id, &package, now);
                remove_model(world, CRATE_MODEL_KIND, package.id);
                package.capturer = None;
                package.capture_ms = CRATE_TAKEN;
                world.care_packages.push(package);
                continue;
            }
        }
        world.care_packages.push(package);
    }
}

fn capture_crate(world: &mut FrameWorld, id: ClientId, package: &CarePackage, now: i32) {
    if world.bootstrap_ref().kind.is_team()
        && world
            .client_meta(id)
            .is_some_and(|m| m.client_state_team != package.team)
    {
        crate::score::award_splash(world, id, "hijacker", 100, now);
    }
    match package.contents {
        killstreaks::CrateContents::Ammo => {
            let weapons = world.player(id).map_or(Vec::new(), |ps| {
                ps.weapons
                    .iter()
                    .filter_map(|&w| (w > 0).then_some(w as u32))
                    .collect()
            });
            for weapon in weapons {
                let Some(facts) = world.combat_facts_for(weapon) else {
                    continue;
                };
                let stock = facts.max_ammo.max(facts.start_ammo);
                let clip = facts.clip_size.max(0);
                if let Some(ps) = world.player_mut(id) {
                    crate::step::seed_ps_ammo_tables(ps, weapon, &facts, clip, clip, false, stock);
                }
                world.client_meta_mut(id).set_ammo(weapon, clip, stock);
            }
        }
        killstreaks::CrateContents::Streak(streak) => {
            world.client_meta_mut(id).owned_streaks.insert(0, streak);
            world.push_hud_splash(id, streak.pickup_splash(), 0, 0);
            sync_inventory(world, id);
        }
    }
}

pub(crate) fn advance_pave_lows(world: &mut FrameWorld, tick: Tick) {
    if !world.publishes_snapshot() {
        return;
    }
    crate::killstreaks_mw2::advance(world, tick);
    let now = crate::level_time_ms(tick);
    let mut helis = std::mem::take(&mut world.pave_lows);
    for mut heli in helis.drain(..) {
        if now >= heli.expires_at_ms || heli.health <= 0 {
            remove_model(world, PAVELOW_MODEL_KIND, heli.id);
            continue;
        }
        // It shoots at aircraft alone (`killstreaks_codol::advance_sams`).
        if heli.kind == killstreaks::AirSupport::SamTurret {
            world.pave_lows.push(heli);
            continue;
        }
        let (radius, _) = heli.kind.orbit();
        if radius > 0.0 {
            let angle = (now - heli.started_at_ms) as f32 / 1000.0
                * killstreaks::PAVELOW_DEFAULT_MPH
                * killstreaks::MPH_TO_UNITS
                / radius.max(600.0);
            heli.origin = [
                heli.center[0] + angle.cos() * radius,
                heli.center[1] + angle.sin() * radius,
                heli.center[2],
            ];
        }
        if let Some(number) = world.gentity_number(model_id(PAVELOW_MODEL_KIND, heli.id)) {
            world.set_script_mover_origin(number, heli.origin);
        }
        if now >= heli.next_shot_ms {
            let team_based = world.bootstrap_ref().kind.is_team();
            let target = world
                .client_ids_sorted()
                .into_iter()
                .filter(|&id| id != heli.owner)
                .filter_map(|id| {
                    let meta = world.client_meta(id)?;
                    let ps = world.player(id)?;
                    if meta.lifecycle != ClientLifecycle::Alive
                        || (team_based && meta.client_state_team == heli.team)
                        || now.saturating_sub(meta.item_use_spawn_ms)
                            < killstreaks::PAVELOW_SPAWN_PROTECTION_MS
                        || ps.perks[0] & playerstate_iw4::PERK_COLDBLOODED != 0
                        || ps.perks[1] & crate::match_state::PERK1_BLINDEYE != 0
                    {
                        return None;
                    }
                    let dist2 = ps
                        .origin
                        .iter()
                        .zip(heli.origin)
                        .map(|(a, b)| (a - b) * (a - b))
                        .sum::<f32>();
                    let eye = [
                        ps.origin[0],
                        ps.origin[1],
                        ps.origin[2] + ps.view_height_current,
                    ];
                    let muzzle = [heli.origin[0], heli.origin[1], heli.origin[2] + 40.0];
                    let sight = world.trace_world(
                        muzzle,
                        eye,
                        [0.0; 3],
                        [0.0; 3],
                        gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK,
                    );
                    if sight.fraction < 1.0 || sight.startsolid != 0 {
                        return None;
                    }
                    (dist2 <= heli.kind.range().powi(2)).then_some((
                        id,
                        dist2,
                        meta.life_sequence,
                    ))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((target, _, life)) = target {
                let weapon = world
                    .weapon_index_by_script_name(heli.kind.weapon())
                    .or_else(|| world.weapon_index_by_script_name(killstreaks::PAVELOW_MINIGUN))
                    .unwrap_or(0);
                let amount = world
                    .combat_facts_for(weapon)
                    .map_or(25, |f| f.damage.max(1));
                let attacker_life = world
                    .client_meta(heli.owner)
                    .map_or_default(|m| m.life_sequence);
                for _ in 0..2 {
                    let shot = world.alloc_shot_id();
                    let _ = crate::damage::apply_damage_attempt(
                        world,
                        tick,
                        &crate::DamageAttempt {
                            source: crate::DamageSource::Shot(shot),
                            pellet: crate::PelletId(0),
                            attacker: heli.owner,
                            attacker_life,
                            target,
                            target_life: life,
                            weapon,
                            amount,
                            killcam_entity_start_time: now,
                            inflictor_origin: Some(heli.origin),
                            hitloc: 0,
                        },
                    );
                }
            }
            heli.burst_remaining = heli.burst_remaining.saturating_sub(1);
            if heli.burst_remaining == 0 {
                heli.burst_remaining = killstreaks::PAVELOW_BURST[0]
                    + world.combat_rng_mut().next_index(
                        (killstreaks::PAVELOW_BURST[1] - killstreaks::PAVELOW_BURST[0] + 1)
                            as usize,
                    ) as u32;
                heli.next_shot_ms = now.saturating_add(
                    killstreaks::PAVELOW_BURST_PAUSE_MS[0] as i32
                        + world.combat_rng_mut().next_index(
                            (killstreaks::PAVELOW_BURST_PAUSE_MS[1]
                                - killstreaks::PAVELOW_BURST_PAUSE_MS[0]
                                + 1) as usize,
                        ) as i32,
                );
            } else {
                heli.next_shot_ms = now.saturating_add(killstreaks::PAVELOW_SHOT_MS as i32);
            }
        }
        world.pave_lows.push(heli);
    }
}

pub(crate) fn advance_uavs(world: &mut FrameWorld, tick: Tick) {
    if !world.publishes_snapshot() {
        return;
    }
    let now = crate::level_time_ms(tick);
    let mut uavs = std::mem::take(&mut world.uavs);
    for mut uav in uavs.drain(..) {
        if now >= uav.expires_at_ms {
            remove_model(world, UAV_MODEL_KIND, uav.id);
            continue;
        }
        let angle = (now - uav.started_at_ms) as f32 / killstreaks::UAV_ORBIT_PERIOD_MS as f32
            * core::f32::consts::TAU;
        uav.origin = [
            uav.center[0] + angle.cos() * 6_000.0,
            uav.center[1] + angle.sin() * 6_000.0,
            uav.center[2] + 4_000.0,
        ];
        if let Some(number) = world.gentity_number(model_id(UAV_MODEL_KIND, uav.id)) {
            world.set_script_mover_origin(number, uav.origin);
        }
        world.uavs.push(uav);
    }
}

pub(crate) fn trace_pave_low_shots(world: &mut FrameWorld, shots: &[crate::combat::Emission]) {
    if world.pave_lows.is_empty() || !world.publishes_snapshot() {
        return;
    }
    for shot in shots {
        for heli in world.pave_lows.clone() {
            if world.bootstrap_ref().kind.is_team()
                && world
                    .client_meta(shot.attacker)
                    .is_some_and(|m| m.client_state_team == heli.team)
            {
                continue;
            }
            let delta = [
                heli.origin[0] - shot.origin[0],
                heli.origin[1] - shot.origin[1],
                heli.origin[2] - shot.origin[2],
            ];
            let along = delta
                .iter()
                .zip(shot.direction)
                .map(|(a, b)| a * b)
                .sum::<f32>();
            if !(0.0..=shot.max_range).contains(&along) {
                continue;
            }
            let miss2 = delta
                .iter()
                .zip(shot.direction)
                .map(|(a, b)| (a - b * along).powi(2))
                .sum::<f32>();
            if miss2 > 200.0_f32.powi(2) {
                continue;
            }
            let trace = world.sensor_trace(crate::BulletTraceQuery {
                start: shot.origin,
                end: heli.origin,
                mask: crate::MASK_BULLET_WORLD,
                ignore: Some(shot.attacker),
                ignore_hit: None,
            });
            let clear = match trace {
                crate::TraceOutcome::Miss { .. } => true,
                crate::TraceOutcome::Hit { fraction, .. } => fraction >= 0.98,
                _ => false,
            };
            if clear {
                // Stopping Power Pro (`specialty_armorpiercing`): bullets do
                // 40% more to air support (`_helicopter.gsc`).
                let armor_piercing = world
                    .client_meta(shot.attacker)
                    .and_then(|m| m.loadout.as_ref())
                    .is_some_and(|l| {
                        crate::match_state::class_catalog_has(
                            l.perks,
                            crate::match_state::CLASS_CATALOG_STOPPING_POWER,
                        )
                    });
                let damage = if armor_piercing {
                    shot.base_damage
                        + shot.base_damage * gamemode_iw4::ARMORPIERCING_DAMAGE_PERCENT / 100
                } else {
                    shot.base_damage
                };
                damage_pave_low(world, heli.id, damage);
            }
        }
    }
}

pub(crate) fn blast_pave_lows(
    world: &mut FrameWorld,
    attacker: ClientId,
    origin: [f32; 3],
    radius: f32,
    damage: i32,
) {
    if !world.publishes_snapshot() {
        return;
    }
    let team = world
        .client_meta(attacker)
        .map_or(0, |m| m.client_state_team);
    for heli in world.pave_lows.clone() {
        if world.bootstrap_ref().kind.is_team() && heli.team == team {
            continue;
        }
        let dist2 = origin
            .iter()
            .zip(heli.origin)
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f32>();
        if dist2 <= radius.powi(2) {
            damage_pave_low(world, heli.id, damage);
        }
    }
}

fn damage_pave_low(world: &mut FrameWorld, id: u32, damage: i32) {
    if let Some(heli) = world.pave_lows.iter_mut().find(|h| h.id == id) {
        heli.health = heli.health.saturating_sub(damage.max(0));
    }
}

fn launch_predator(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return false;
    };
    let Some(ps) = world.player(id).copied() else {
        return false;
    };
    let (forward, _, _) = math_iw4::angle_vectors([0.0, ps.viewangles[1], 0.0]);
    let start = [
        ps.origin[0] - forward[0] * killstreaks::PREDATOR_LAUNCH_BACK,
        ps.origin[1] - forward[1] * killstreaks::PREDATOR_LAUNCH_BACK,
        ps.origin[2] + killstreaks::PREDATOR_LAUNCH_HEIGHT,
    ];
    let target = [
        ps.origin[0] + forward[0] * killstreaks::PREDATOR_TARGET_AHEAD,
        ps.origin[1] + forward[1] * killstreaks::PREDATOR_TARGET_AHEAD,
        ps.origin[2],
    ];
    let delta = [
        target[0] - start[0],
        target[1] - start[1],
        target[2] - start[2],
    ];
    let length = math_iw4::vec3_length(delta);
    let dir = [delta[0] / length, delta[1] / length, delta[2] / length];
    let speed = world
        .missile_launch_facts(weapon)
        .map_or(killstreaks::PREDATOR_SPEED_RANGE[0], |f| {
            f.projectile_speed as f32
        });
    let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
        return false;
    };
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let now = crate::level_time_ms(tick);
    let velocity = entity_iw4::truncated_tr_delta([dir[0] * speed, dir[1] * speed, dir[2] * speed]);
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin: start,
        velocity,
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: start,
        },
        apos: entity_iw4::g_fire_missile_apos(dir),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: now.saturating_add(crate::equipment::ROCKET_CLEANUP_MS),
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.client_meta_mut(id).remote_missile = Some(RemoteMissile {
        projectile,
        entnum,
        angles: math_iw4::vect_to_angles(dir),
        ..RemoteMissile::default()
    });
    world.sky_passing.push((projectile, entnum));
    true
}

/// `_exosuit.gsc` tryWearSuit with the juggernaut suit: perks off, the
/// exosuit table's weapons in place of the class's, three-quarter speed, and
/// the Juggernaut's armor (in `damage`) and model (in the renderer).
fn wear_exosuit(world: &mut FrameWorld, id: ClientId) -> bool {
    wear_suit(world, id, killstreaks::EXOSUIT_LOADOUT, killstreaks::EXOSUIT_MOVE_SPEED_SCALE)
}

/// Armor and a loadout of its own: gun, pistol, lethal and tactical.
pub(crate) fn wear_suit(world: &mut FrameWorld, id: ClientId, loadout: [&str; 4], speed: f32) -> bool {
    let [ares, pistol, lethal, tactical] = loadout
        .map(|name| world.weapon_index_by_script_name(name).unwrap_or(0));
    let Some(ares_facts) = (ares != 0).then(|| world.combat_facts_for(ares)).flatten() else {
        return false;
    };
    let pistol_facts = world.combat_facts_for(pistol);
    let offhands = [lethal, tactical].map(|w| {
        (
            w,
            world.offhand_loadout_row(w),
            world.weapon_combat_row(w),
        )
    });
    let Some(ps) = world.player_mut(id) else {
        return false;
    };
    for slot in &mut ps.weapons {
        *slot = 0;
    }
    inventory_add_weapon(ps, ares, false);
    inventory_add_weapon(ps, pistol, false);
    let mut ammo = Vec::new();
    for (i, (weapon, eq, combat)) in offhands.into_iter().enumerate() {
        let (Some(eq), Some(combat)) = (eq, combat) else {
            continue;
        };
        inventory_add_weapon(ps, weapon, false);
        if i == 0 {
            ps.offhand_primary = eq.offhand_class;
        } else {
            ps.offhand_secondary = eq.offhand_class;
        }
        let count = eq.spawn_clip_count();
        crate::step::seed_ps_ammo_tables(ps, weapon, &combat, count, 0, false, 0);
        ammo.push((weapon, count, 0));
    }
    if let Some(facts) = pistol_facts.filter(|_| pistol != 0) {
        let (clip, _, stock) = weapon_iw4::spawn_clip_stock(&facts, 0);
        crate::step::seed_ps_ammo_tables(ps, pistol, &facts, clip, 0, false, stock);
        ammo.push((pistol, clip, stock));
    }
    ps.weapon = ares;
    let (clip, stock) = crate::step::arm_held_weapon(ps, ares, &ares_facts);
    ammo.push((ares, clip, stock));
    ps.perks = [0; 2];
    ps.perk_slots = [0; 8];
    ps.move_speed_scale_multiplier = speed;
    let meta = world.client_meta_mut(id);
    meta.clear_ammo_inventory();
    for (weapon, clip, stock) in ammo {
        meta.set_ammo(weapon, clip, stock);
    }
    meta.mirror_held_ammo(ares);
    meta.last_combat_weapon = ares;
    meta.exosuit = true;
    meta.juiced_until_ms = None;
    if let Some(loadout) = meta.loadout.as_mut() {
        loadout.perks = [0; 4];
        loadout.equipment = 0;
    }
    true
}

/// A camera parked out over the map, aimed at its middle, for the remote
/// mortar. It is a stationary projectile so the remote view can ride it.
fn launch_remote_mortar(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    if world.client_meta(id).is_some_and(|m| m.remote_missile.is_some()) {
        return false;
    }
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return false;
    };
    let center = map_center(world, id);
    let offset = killstreaks::REMOTE_MORTAR_CAMERA_OFFSET;
    let camera = [center[0] + offset[0], center[1] + offset[1], center[2] + offset[2]];
    let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
        return false;
    };
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let now = crate::level_time_ms(tick);
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let look = [center[0] - camera[0], center[1] - camera[1], center[2] - camera[2]];
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin: camera,
        velocity: [0.0; 3],
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_STATIONARY,
            tr_duration: 0,
            tr_delta: [0.0; 3],
            tr_base: camera,
        },
        apos: entity_iw4::g_fire_missile_apos(look),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: now.saturating_add(killstreaks::REMOTE_MORTAR_TIMEOUT_MS + 10_000),
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.ride_cameras.push(projectile);
    let meta = world.client_meta_mut(id);
    meta.remote_missile = Some(RemoteMissile {
        projectile,
        entnum,
        angles: math_iw4::vect_to_angles(look),
        view: crate::match_state::RIDE_VIEW_OTHER,
        ..RemoteMissile::default()
    });
    meta.remote_mortar = Some(MortarRide {
        shots: 0,
        ready_at_ms: now,
        ends_at_ms: now.saturating_add(killstreaks::REMOTE_MORTAR_TIMEOUT_MS),
        was_attacking: false,
    });
    true
}

/// The middle of the map: the mean of its authored spawns (the player's spot
/// on a map without them).
pub(crate) fn map_center(world: &FrameWorld, id: ClientId) -> [f32; 3] {
    let spawns = world.authored_spawn_origins();
    if spawns.is_empty() {
        return world.player(id).map_or([0.0; 3], |ps| ps.origin);
    }
    let n = spawns.len() as f32;
    let sum = spawns
        .iter()
        .fold([0.0f32; 3], |acc, s| [acc[0] + s[0], acc[1] + s[1], acc[2] + s[2]]);
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

/// Where the Night Raven is `elapsed_ms` into its circle, and its velocity.
fn raven_flight(center: [f32; 3], elapsed_ms: i32) -> ([f32; 3], [f32; 3]) {
    let omega = core::f32::consts::TAU / killstreaks::NIGHT_RAVEN_ORBIT_PERIOD_MS * 1000.0;
    let angle = omega * elapsed_ms as f32 * 0.001;
    let r = killstreaks::NIGHT_RAVEN_ORBIT_RADIUS;
    (
        [
            center[0] + r * angle.cos(),
            center[1] + r * angle.sin(),
            center[2] + killstreaks::NIGHT_RAVEN_ORBIT_HEIGHT,
        ],
        [-r * omega * angle.sin(), r * omega * angle.cos(), 0.0],
    )
}

fn launch_night_raven(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    let busy = world.client_ids_sorted().into_iter().any(|other| {
        world
            .client_meta(other)
            .is_some_and(|m| m.night_raven.is_some() || (other == id && m.remote_missile.is_some()))
    });
    if busy {
        return false;
    }
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return false;
    };
    let center = map_center(world, id);
    let now = crate::level_time_ms(tick);
    let (origin, velocity) = raven_flight(center, 0);
    let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
        return false;
    };
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let look = [center[0] - origin[0], center[1] - origin[1], center[2] - origin[2]];
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin,
        velocity,
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: origin,
        },
        apos: entity_iw4::g_fire_missile_apos(look),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: i32::MAX,
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.ride_cameras.push(projectile);
    diag::info!(Sim, "night raven: client {} circles {center:?}", id.0);
    let meta = world.client_meta_mut(id);
    meta.remote_missile = Some(RemoteMissile {
        projectile,
        entnum,
        angles: math_iw4::vect_to_angles(look),
        view: crate::match_state::RIDE_VIEW_OTHER,
        ..RemoteMissile::default()
    });
    meta.night_raven = Some(RavenRide {
        center,
        started_ms: now,
        ends_at_ms: now.saturating_add(killstreaks::NIGHT_RAVEN_TIMEOUT_MS),
        ..RavenRide::default()
    });
    true
}

/// One Night Raven tick: fly the circle, take locks under the aim point,
/// and loose the salvo once the trigger is pulled.
fn advance_night_raven(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    mut link: RemoteMissile,
    mut ride: RavenRide,
) {
    let now = crate::level_time_ms(tick);
    let alive_camera = world
        .projectile_by_number(link.entnum)
        .is_some_and(|p| p.id == link.projectile);
    if !alive_camera || now >= ride.ends_at_ms {
        if alive_camera {
            world.remove_projectile_by_number(link.entnum);
        }
        let meta = world.client_meta_mut(id);
        meta.night_raven = None;
        meta.remote_missile = None;
        return;
    }
    let (camera, velocity) = raven_flight(ride.center, now.saturating_sub(ride.started_ms));
    if let Some(p) = world.projectile_mut_by_number(link.entnum) {
        p.origin = camera;
        p.velocity = velocity;
        p.pos = entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: camera,
        };
    }
    let (dir, _, _) = math_iw4::angle_vectors(link.angles);
    if ride.fire_at_ms.is_none() {
        // Lock: the enemy nearest the aim point, in sight, not yet locked.
        let end = [
            camera[0] + dir[0] * 20_000.0,
            camera[1] + dir[1] * 20_000.0,
            camera[2] + dir[2] * 20_000.0,
        ];
        let hit = world.trace_world(camera, end, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
        let aim = [
            camera[0] + (end[0] - camera[0]) * hit.fraction,
            camera[1] + (end[1] - camera[1]) * hit.fraction,
            camera[2] + (end[2] - camera[2]) * hit.fraction,
        ];
        let team_based = world.bootstrap_ref().kind.is_team();
        let team = world.client_meta(id).map_or(0, |m| m.client_state_team);
        let nearest = world
            .client_ids_sorted()
            .into_iter()
            .filter(|&other| other != id && !ride.locked.contains(&other))
            .filter_map(|other| {
                let meta = world.client_meta(other)?;
                let ps = world.player(other)?;
                if meta.lifecycle != ClientLifecycle::Alive
                    || (team_based && meta.client_state_team == team)
                    || ps.perks[1] & crate::match_state::PERK1_BLINDEYE != 0
                    || now.saturating_sub(meta.item_use_spawn_ms)
                        <= killstreaks::NIGHT_RAVEN_SPAWN_GRACE_MS
                {
                    return None;
                }
                let d = math_iw4::vec3_length([
                    ps.origin[0] - aim[0],
                    ps.origin[1] - aim[1],
                    ps.origin[2] - aim[2],
                ]);
                (d < killstreaks::NIGHT_RAVEN_LOCK_RADIUS).then_some((other, d, ps.origin))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((target, _, origin)) = nearest {
            let chest = [origin[0], origin[1], origin[2] + 32.0];
            let sight = world.trace_world(camera, chest, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
            if sight.fraction >= 1.0 {
                diag::info!(Sim, "night raven: client {} locks client {}", id.0, target.0);
                ride.locked.push(target);
            }
        }
        // Locked enemies show on the rider's team's minimap (NX1 boxes them).
        for &target in &ride.locked {
            world.client_meta_mut(target).painted = Some((team, id, now.saturating_add(1_000)));
        }
        let pressed = link.attack && !ride.was_attacking;
        if pressed {
            ride.fire_at_ms = Some(now.saturating_add(killstreaks::NIGHT_RAVEN_FIRE_DELAY_MS));
        }
    } else if ride.fire_at_ms.is_some_and(|at| now >= at) {
        ride.fire_at_ms = Some(i32::MAX);
        diag::info!(Sim, "night raven: client {} fires on {} locks", id.0, ride.locked.len());
        fire_raven_salvo(world, tick, id, camera, dir, &ride.locked);
        ride.ends_at_ms = ride
            .ends_at_ms
            .min(now.saturating_add(killstreaks::NIGHT_RAVEN_LEAVE_MS));
    }
    ride.was_attacking = link.attack;
    link.attack = false;
    let meta = world.client_meta_mut(id);
    meta.night_raven = Some(ride);
    meta.remote_missile = Some(link);
}

/// The salvo: a homing missile for each lock, the rest straight down the aim.
fn fire_raven_salvo(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    from: [f32; 3],
    aim: [f32; 3],
    locked: &[ClientId],
) {
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return;
    };
    let now = crate::level_time_ms(tick);
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let (_, right, up) = math_iw4::angle_vectors(math_iw4::vect_to_angles(aim));
    for i in 0..killstreaks::NIGHT_RAVEN_MISSILES {
        // Tags 33-45 sit in two pods; fan the launch points out a little.
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let spread = (i / 2) as f32 * 24.0;
        let start = [
            from[0] + right[0] * side * (48.0 + spread) - up[0] * 32.0,
            from[1] + right[1] * side * (48.0 + spread) - up[1] * 32.0,
            from[2] + right[2] * side * (48.0 + spread) - up[2] * 32.0,
        ];
        let target = locked.get(i).copied();
        let dir = target
            .and_then(|t| world.player(t).map(|ps| ps.origin))
            .map(|o| {
                let d = [o[0] - start[0], o[1] - start[1], o[2] + 32.0 - start[2]];
                let l = math_iw4::vec3_length(d).max(1.0);
                [d[0] / l, d[1] / l, d[2] / l]
            })
            .unwrap_or_else(|| {
                let jitter = (i as f32 - 6.0) * 0.02;
                let d = [aim[0] + right[0] * jitter, aim[1] + right[1] * jitter, aim[2]];
                let l = math_iw4::vec3_length(d).max(1e-3);
                [d[0] / l, d[1] / l, d[2] / l]
            });
        let speed = killstreaks::NIGHT_RAVEN_MISSILE_SPEED;
        let velocity = entity_iw4::truncated_tr_delta([dir[0] * speed, dir[1] * speed, dir[2] * speed]);
        let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
            return;
        };
        let entnum = slot.number();
        let projectile = world.allocate_projectile_id();
        world.push_projectile(crate::equipment::ProjectileState {
            id: projectile,
            owner: id,
            owner_life,
            weapon,
            origin: start,
            velocity,
            pos: entity_iw4::Trajectory {
                tr_time: now,
                tr_type: entity_iw4::TR_LINEAR,
                tr_duration: 0,
                tr_delta: velocity,
                tr_base: start,
            },
            apos: entity_iw4::g_fire_missile_apos(dir),
            entnum,
            launch_time: now,
            spawn_time_ms: now,
            detonate_at_ms: None,
            cleanup_at_ms: now.saturating_add(crate::equipment::ROCKET_CLEANUP_MS),
            travel_distance: 0.0,
            live: true,
            stuck_pane: None,
            stuck_player: None,
        });
        world.blast_overrides.push((
            projectile,
            killstreaks::NIGHT_RAVEN_MISSILE_RADIUS,
            killstreaks::NIGHT_RAVEN_MISSILE_DAMAGE,
        ));
        world.sky_passing.push((projectile, entnum));
        if let Some(target) = target {
            world.homing_missiles.push((projectile, entnum, target));
        }
    }
}

/// Homing missiles turn toward their target each tick, at full speed.
fn steer_homing_missiles(world: &mut FrameWorld, now: i32) {
    let mut homing = std::mem::take(&mut world.homing_missiles);
    homing.retain(|&(id, entnum, target)| {
        let Some(projectile) = world.projectile_by_number(entnum).filter(|p| p.id == id && p.live) else {
            return false;
        };
        let Some(goal) = world
            .client_meta(target)
            .filter(|m| m.lifecycle == ClientLifecycle::Alive)
            .and_then(|_| world.player(target))
            .map(|ps| [ps.origin[0], ps.origin[1], ps.origin[2] + 32.0])
        else {
            return false;
        };
        let here = projectile.origin_at(now);
        let d = [goal[0] - here[0], goal[1] - here[1], goal[2] - here[2]];
        let l = math_iw4::vec3_length(d).max(1.0);
        let speed = killstreaks::NIGHT_RAVEN_MISSILE_SPEED;
        let velocity = entity_iw4::truncated_tr_delta([d[0] / l * speed, d[1] / l * speed, d[2] / l * speed]);
        if let Some(p) = world.projectile_mut_by_number(entnum) {
            p.velocity = velocity;
            p.pos = entity_iw4::Trajectory {
                tr_time: now,
                tr_type: entity_iw4::TR_LINEAR,
                tr_duration: 0,
                tr_delta: velocity,
                tr_base: here,
            };
            p.apos = entity_iw4::g_fire_missile_apos([d[0] / l, d[1] / l, d[2] / l]);
        }
        true
    });
    world.homing_missiles = homing;
}

/// One remote mortar tick: lase on a fresh attack press, then leave once the
/// rods are spent or the time is up.
fn advance_remote_mortar(
    world: &mut FrameWorld,
    tick: Tick,
    id: ClientId,
    mut link: RemoteMissile,
    mut ride: MortarRide,
) {
    let now = crate::level_time_ms(tick);
    let camera = world
        .projectile_by_number(link.entnum)
        .filter(|p| p.id == link.projectile)
        .map(|p| p.origin);
    if camera.is_none() || now >= ride.ends_at_ms {
        if camera.is_some() {
            world.remove_projectile_by_number(link.entnum);
        }
        let meta = world.client_meta_mut(id);
        meta.remote_mortar = None;
        meta.remote_missile = None;
        return;
    }
    let pressed = link.attack && !ride.was_attacking;
    ride.was_attacking = link.attack;
    if pressed && now >= ride.ready_at_ms && ride.shots < killstreaks::REMOTE_MORTAR_SHOTS {
        let start = camera.unwrap_or_default();
        let (dir, _, _) = math_iw4::angle_vectors(link.angles);
        let end = [
            start[0] + dir[0] * killstreaks::REMOTE_MORTAR_TRACE,
            start[1] + dir[1] * killstreaks::REMOTE_MORTAR_TRACE,
            start[2] + dir[2] * killstreaks::REMOTE_MORTAR_TRACE,
        ];
        let hit = world.trace_world(start, end, [0.0; 3], [0.0; 3], gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK);
        if hit.fraction < 1.0 {
            let target = [
                start[0] + (end[0] - start[0]) * hit.fraction,
                start[1] + (end[1] - start[1]) * hit.fraction,
                start[2] + (end[2] - start[2]) * hit.fraction,
            ];
            drop_mortar_rod(world, tick, id, target);
            ride.shots += 1;
            ride.ready_at_ms = now.saturating_add(killstreaks::REMOTE_MORTAR_SHOT_GAP_MS);
            if ride.shots == killstreaks::REMOTE_MORTAR_SHOTS {
                // "Rounds depleted": watch the last one land, then leave.
                ride.ends_at_ms = ride
                    .ends_at_ms
                    .min(now.saturating_add(2 * killstreaks::REMOTE_MORTAR_SHOT_GAP_MS));
            }
        }
    }
    link.attack = false;
    let meta = world.client_meta_mut(id);
    meta.remote_mortar = Some(ride);
    meta.remote_missile = Some(link);
}

/// A rod straight down onto `target`, landing a second after the laser.
fn drop_mortar_rod(world: &mut FrameWorld, tick: Tick, id: ClientId, target: [f32; 3]) {
    let Some(weapon) = world.weapon_index_by_script_name(killstreaks::PREDATOR_PROJECTILE) else {
        return;
    };
    let Ok(slot) = world.allocate_dynamic_entity(crate::gentity::EntityRunKind::Missile) else {
        return;
    };
    let entnum = slot.number();
    let projectile = world.allocate_projectile_id();
    let now = crate::level_time_ms(tick);
    let owner_life = world.client_meta(id).map_or_default(|m| m.life_sequence);
    let start = [target[0], target[1], target[2] + killstreaks::REMOTE_MORTAR_ROD_DROP];
    let speed = killstreaks::REMOTE_MORTAR_ROD_DROP * 1000.0
        / killstreaks::REMOTE_MORTAR_STRIKE_DELAY_MS as f32;
    let velocity = entity_iw4::truncated_tr_delta([0.0, 0.0, -speed]);
    world.push_projectile(crate::equipment::ProjectileState {
        id: projectile,
        owner: id,
        owner_life,
        weapon,
        origin: start,
        velocity,
        pos: entity_iw4::Trajectory {
            tr_time: now,
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: start,
        },
        apos: entity_iw4::g_fire_missile_apos([0.0, 0.0, -1.0]),
        entnum,
        launch_time: now,
        spawn_time_ms: now,
        detonate_at_ms: None,
        cleanup_at_ms: now.saturating_add(crate::equipment::ROCKET_CLEANUP_MS),
        travel_distance: 0.0,
        live: true,
        stuck_pane: None,
        stuck_player: None,
    });
    world.blast_overrides.push((
        projectile,
        killstreaks::REMOTE_MORTAR_RADIUS,
        killstreaks::REMOTE_MORTAR_DAMAGE,
    ));
    world.sky_passing.push((projectile, entnum));
}

pub(crate) fn steer_remote_missile(
    world: &mut FrameWorld,
    id: ClientId,
    cmd: &playerstate_iw4::UserCmd,
    msec: i32,
) {
    if !world.publishes_snapshot() {
        return;
    }
    let Some(mut link) = world
        .client_meta(id)
        .and_then(|m| m.remote_missile)
        .filter(|link| link.unlink_at_ms.is_none())
    else {
        return;
    };
    let _ = msec;
    if link.view == crate::match_state::RIDE_VIEW_RCXD {
        crate::creatures::steer_rcxd(world, id, cmd);
    }
    // The client sends the turn the player's own look would make (mouse at
    // their sensitivity, the stick at its turn speed), as MW2's ride cameras
    // look; the sim no longer caps it to a fixed rate.
    let delta = math_iw4::angles_to_axis([
        f32::from(cmd.remote_control[0] as i8) * crate::RIDE_LOOK_UNIT_DEG,
        f32::from(cmd.remote_control[1] as i8) * crate::RIDE_LOOK_UNIT_DEG,
        0.0,
    ]);
    let transposed = core::array::from_fn(|row| core::array::from_fn(|col| delta[col][row]));
    let mut angles = math_iw4::axis_to_angles(math_iw4::matrix_multiply(
        transposed,
        math_iw4::angles_to_axis(link.angles),
    ));
    angles[0] = (angles[0] / 360.0 - (angles[0] / 360.0 + 0.5).floor()) * 360.0;
    if link.view == crate::match_state::RIDE_VIEW_RCXD {
        // Level with the ground: no rolling as it turns.
        angles[2] = 0.0;
        angles[0] = angles[0].clamp(-10.0, 40.0);
    } else {
        angles[0] = angles[0].clamp(
            killstreaks::PREDATOR_PITCH_RANGE[0],
            killstreaks::PREDATOR_PITCH_RANGE[1],
        );
    }
    link.angles = angles;
    let held = cmd.buttons & playerstate_iw4::buttons::REMOTE_CONTROL != 0;
    link.attack = held && cmd.buttons & playerstate_iw4::buttons::ATTACK != 0;
    link.armed |= held && !link.attack;
    world.client_meta_mut(id).remote_missile = Some(link);
}

pub(crate) fn advance_remote_missiles(world: &mut FrameWorld, tick: Tick) {
    if !world.publishes_snapshot() {
        return;
    }
    let now = crate::level_time_ms(tick);
    let mut sky_passing = std::mem::take(&mut world.sky_passing);
    sky_passing.retain(|&(id, entnum)| world.projectile_by_number(entnum).is_some_and(|p| p.id == id));
    world.sky_passing = sky_passing;
    let mut cameras = std::mem::take(&mut world.ride_cameras);
    cameras.retain(|&id| {
        world.client_ids_sorted().into_iter().any(|c| {
            world
                .client_meta(c)
                .and_then(|m| m.remote_missile)
                .is_some_and(|link| link.projectile == id)
        })
    });
    world.ride_cameras = cameras;
    steer_homing_missiles(world, now);
    for id in world.client_ids_sorted() {
        let Some(mut link) = world.client_meta(id).and_then(|m| m.remote_missile) else {
            continue;
        };
        let alive = world
            .client_meta(id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        if !alive || link.unlink_at_ms.is_some_and(|at| now >= at) {
            let mortar = world.client_meta_mut(id).remote_mortar.take().is_some();
            let raven = world.client_meta_mut(id).night_raven.take().is_some();
            let gunner = world.client_meta_mut(id).gunner.take().is_some();
            let car = link.view == crate::match_state::RIDE_VIEW_RCXD;
            if (mortar || raven || gunner || car)
                && world
                    .projectile_by_number(link.entnum)
                    .is_some_and(|p| p.id == link.projectile)
            {
                world.remove_projectile_by_number(link.entnum);
            }
            world.client_meta_mut(id).remote_missile = None;
            continue;
        }
        if link.unlink_at_ms.is_some() {
            continue;
        }
        if let Some(ride) = world.client_meta(id).and_then(|m| m.remote_mortar) {
            advance_remote_mortar(world, tick, id, link, ride);
            continue;
        }
        if let Some(ride) = world.client_meta(id).and_then(|m| m.night_raven.clone()) {
            advance_night_raven(world, tick, id, link, ride);
            continue;
        }
        if let Some(ride) = world.client_meta(id).and_then(|m| m.gunner) {
            crate::killstreaks_mw2::advance_gunner(world, tick, id, link, ride);
            continue;
        }
        if link.view == crate::match_state::RIDE_VIEW_RCXD {
            // `creatures` drives the car and carries the camera.
            continue;
        }
        let Some(projectile) = world
            .projectile_mut_by_number(link.entnum)
            .filter(|p| p.id == link.projectile && p.live)
        else {
            link.unlink_at_ms = Some(now.saturating_add(killstreaks::PREDATOR_STATIC_MS));
            world.client_meta_mut(id).remote_missile = Some(link);
            continue;
        };
        let (dir, _, _) = math_iw4::angle_vectors(link.angles);
        let seconds = crate::MATCH_TICK_MS as f32 * 0.001;
        let mut speed = projectile
            .velocity
            .iter()
            .zip(dir)
            .map(|(v, d)| v * d)
            .sum::<f32>();
        if link.armed && !link.boosted && link.attack {
            speed = killstreaks::PREDATOR_SPEED_RANGE[1];
            link.boosted = true;
        } else {
            let target = killstreaks::PREDATOR_SPEED_RANGE[0];
            speed = if speed < target {
                (speed + killstreaks::PREDATOR_SPEED_UP * seconds).min(target)
            } else {
                (speed - killstreaks::PREDATOR_SPEED_DOWN * seconds).max(target)
            };
        }
        let velocity =
            entity_iw4::truncated_tr_delta([dir[0] * speed, dir[1] * speed, dir[2] * speed]);
        projectile.velocity = velocity;
        projectile.pos = entity_iw4::Trajectory {
            tr_time: now.saturating_sub(crate::MATCH_TICK_MS as i32),
            tr_type: entity_iw4::TR_LINEAR,
            tr_duration: 0,
            tr_delta: velocity,
            tr_base: projectile.origin,
        };
        projectile.apos = entity_iw4::g_fire_missile_apos(dir);
        world.client_meta_mut(id).remote_missile = Some(link);
    }
}

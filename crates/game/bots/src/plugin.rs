use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{Task, futures_lite::future};
use net::{
    AUTHORITY_MS, AuthorityClock, AuthorityWorld, ClientActionInbox, ClientCommandInbox,
    LocalPresentClient, ReliableEventHub, authority_should_tick, look_angles_from_degrees,
};
use sim::{ClassId, ClientAction, ClientLifecycle, SimWorld, Tick};

use crate::nav::{self, NAV_HULL, NAV_SCHEMA, NavGraph, RouteStats};
use crate::query::{Budgeted, QueryCounters, QuerySubsystem, TraceBudget};
use crate::roster::{
    BotAddQueue, BotClassPool, BotFireQueue, BotHold, BotRoster, BotTpQueue, BotTpTarget,
    BotTpWhere,
};
use crate::sensor;
use crate::unique_loadout::pick_class_id;
use frame::{AuthoritySet, BotNavigationReady, ClientSet, HasWorld, MatchTornDown, RuntimeRole};

const VIEW_PITCH_DOWN: f32 = 85.0;
const TRACE_QUOTA: u32 = 96;
const ASTAR_QUOTA: u32 = 2048;
/// Ten seconds of authority ticks between aggregates. Compact enough to leave
/// in a match, coarse enough not to be a per-query log in the hot path.
const METER_PERIOD_TICKS: u32 = 200;

/// The bots' walk graph as last baked, for the map editor's Bot paths view.
#[derive(Resource, Default, Clone)]
pub struct BotNavShown(pub std::sync::Arc<NavGraph>);

#[derive(Resource, Default)]
struct BotNav {
    graph: NavGraph,
    pending: Option<(u64, Task<NavGraph>, Option<assets::StageHandle>)>,
}

/// Where the shared quota went and whether pending work actually advanced.
/// Reported per window; not a per-query trace.
#[derive(Resource, Default)]
struct BotMeter {
    queries: QueryCounters,
    controller_us: u64,
    ticks: u32,
    stuck_peak: usize,
    live_peak: usize,
    max_age: u32,
    max_starved: u32,
    /// Route totals at the last report, so the line carries this window's work.
    routes_at_report: RouteStats,
}

impl BotMeter {
    fn report(&mut self, totals: RouteStats, bots: usize) {
        let was = self.routes_at_report;
        let routes = RouteStats {
            completed: totals.completed.saturating_sub(was.completed),
            terminal: totals.terminal.saturating_sub(was.terminal),
            cancelled: totals.cancelled.saturating_sub(was.cancelled),
            discarded_attachments: totals
                .discarded_attachments
                .saturating_sub(was.discarded_attachments),
            denied_slices: totals.denied_slices.saturating_sub(was.denied_slices),
            ..RouteStats::default()
        };
        self.routes_at_report = totals;
        let per = |row: &[u32; QuerySubsystem::COUNT]| {
            QuerySubsystem::ALL
                .iter()
                .map(|s| format!("{}={}", s.label(), row[s.index()]))
                .collect::<Vec<_>>()
                .join(" ")
        };
        diag::info!(
            Sim,
            "bots: window={} bots={bots} attempted[{}] denied[{}] primitives={} \
             routes done={} terminal={} cancelled={} discarded={} denied_slices={} \
             age={} starve={} live_peak={} stuck_peak={} controller_us={}",
            self.ticks,
            per(&self.queries.attempted),
            per(&self.queries.denied),
            self.queries.primitives,
            routes.completed,
            routes.terminal,
            routes.cancelled,
            routes.discarded_attachments,
            routes.denied_slices,
            self.max_age,
            self.max_starved,
            self.live_peak,
            self.stuck_peak,
            self.controller_us,
        );
        self.queries = QueryCounters::ZERO;
        self.controller_us = 0;
        self.ticks = 0;
        self.stuck_peak = 0;
        self.live_peak = 0;
        self.max_age = 0;
        self.max_starved = 0;
    }
}

pub struct BotsPlugin;

impl Plugin for BotsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BotRoster>()
            .init_resource::<BotNavShown>()
            .init_resource::<BotClassPool>()
            .init_resource::<BotAddQueue>()
            .init_resource::<BotHold>()
            .init_resource::<BotTpQueue>()
            .init_resource::<BotFireQueue>()
            .init_resource::<BotNav>()
            .init_resource::<BotNavigationReady>()
            .init_resource::<BotMeter>()
            .add_systems(
                Update,
                (
                    drain_bot_add_queue,
                    evict_bots_claiming_local_client,
                    boot_bots,
                    apply_bot_tp,
                    crate::dress::dress_bots,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (reset_roster_on_match_torn_down, prepare_navigation)
                    .chain()
                    .in_set(ClientSet::Load),
            )
            .add_systems(
                FixedUpdate,
                (evict_bots_claiming_local_client, think_bots)
                    .chain()
                    .in_set(AuthoritySet::Ingress)
                    .run_if(authority_should_tick),
            );
    }
}

fn reset_roster_on_match_torn_down(
    mut torn: MessageReader<MatchTornDown>,
    mut roster: ResMut<BotRoster>,
    mut pool: ResMut<BotClassPool>,
    mut nav: ResMut<BotNav>,
    mut ready: ResMut<BotNavigationReady>,
    mut hold: ResMut<BotHold>,
) {
    if torn.read().len() == 0 {
        return;
    }
    // `bot hold on` is a per-match debug freeze: left on, the next match's
    // bots stand still and it looks like the mode is broken.
    hold.0 = false;
    *roster = BotRoster::default();
    *pool = BotClassPool::default();
    *nav = BotNav::default();
    ready.0 = false;
}

fn drain_bot_add_queue(
    mut queue: ResMut<BotAddQueue>,
    mut roster: ResMut<BotRoster>,
    local: Res<LocalPresentClient>,
    world: Option<Res<AuthorityWorld>>,
    load: Option<Res<assets::MapLoadProcess>>,
) {
    let requests = queue.drain();
    if requests.is_empty() {
        return;
    }
    if load.is_some_and(|load| assets::minecraft_map::is_minecraft_load(&load.zone)) {
        diag::info!(Sim, "bots: player bots are disabled in Minecraft");
        return;
    }
    let mut taken = vec![local.0];
    if let Some(world) = world.as_ref() {
        taken.extend(world.0.clients_scoreboard().into_iter().map(|(id, _)| id));
    }
    for request in requests {
        let count = request.count;
        let added = roster.add_bots(count, &taken, request.dummy);
        if added.len() < count as usize {
            diag::warn!(
                Sim,
                "bots: add {count} — only {} minted, the roster is full",
                added.len()
            );
        }
        diag::info!(
            Sim,
            "bots: add {count} (dummy={}) → clients {:?}",
            request.dummy,
            added.iter().map(|id| id.0).collect::<Vec<_>>()
        );
    }
}

// The link hands the local player its real id during signon, which can land
// after a bot was already minted. A slot holding that id would make `is_bot`
// claim the player, so retire it — loudly, because by then it is a bug.
fn evict_bots_claiming_local_client(mut roster: ResMut<BotRoster>, local: Res<LocalPresentClient>) {
    if !roster.is_bot(local.0) {
        return;
    }
    roster.bots.retain(|bot| bot.id != local.0);
    diag::warn!(
        Sim,
        "bots: retired the slot on client {} — that id is the local player",
        local.0.0
    );
}

/// Rows of MW2's `mp/cardTitleTable.csv` and `mp/cardIconTable.csv`.
const MW2_CARD_TITLES: u64 = 570;
const MW2_CARD_ICONS: u64 = 297;

/// Each bot's own level, prestige, calling card and emblem: (rank row,
/// prestige, title row, icon row), from the match seed, its slot and name.
fn bot_player_card(seed: u64, client: u32, name: &str) -> (i32, i32, u32, u32) {
    let mix = |mut x: u64| {
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        x ^ (x >> 33)
    };
    let name_hash = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let base = mix(seed ^ name_hash ^ (u64::from(client) << 32));
    let rank = (mix(base ^ 1) % 70) as i32;
    // Half the bots never prestiged; the rest wear a badge from any installed
    // game's prestige set (`frame::profile::PRESTIGE_STYLES`), as a player can.
    let styles: Vec<usize> = frame::profile::PRESTIGE_STYLES
        .iter()
        .enumerate()
        .filter(|(style, entry)| {
            *style == 0
                || assets::ZoneGame::from_prefix(entry.namespace).is_some_and(assets::game_ui_installed)
        })
        .map(|(style, _)| style)
        .collect();
    // CoD Online has no prestige.
    let prestige = if mix(base ^ 2) % 2 == 0 && !diag::edition::is_cod_online() {
        let style = styles[(mix(base ^ 5) % styles.len() as u64) as usize];
        let levels = frame::profile::PRESTIGE_STYLES[style].levels as u64;
        style as i32 * 100 + 1 + (mix(base ^ 6) % levels) as i32
    } else {
        0
    };
    let title = (mix(base ^ 3) % MW2_CARD_TITLES) as u32;
    // Row 0 is the blank default emblem.
    let icon = 1 + (mix(base ^ 4) % (MW2_CARD_ICONS - 1)) as u32;
    (rank, prestige, title, icon)
}

fn boot_bots(
    mut roster: ResMut<BotRoster>,
    mut actions: ResMut<ClientActionInbox>,
    mut request_ids: ResMut<net::ActionRequestIds>,
    pool: Res<BotClassPool>,
    mut names: Local<crate::names::NameDeck>,
    load: Option<Res<assets::MapLoadProcess>>,
) {
    if !pool.ready
        || load.is_some_and(|load| assets::minecraft_map::is_minecraft_load(&load.zone))
    {
        return;
    }
    let seed = roster.seed;
    for bot in &mut roster.bots {
        if bot.joined {
            continue;
        }
        let class_id = pick_class_id(&pool.ids, seed, bot.id.0).unwrap_or(ClassId(0));
        let name = if bot.brain.is_none() { "dummy".to_owned() } else { names.deal() };
        let join_id = request_ids.allocate();
        let class_request = request_ids.allocate();
        let name_request = request_ids.allocate();
        let card = bot_player_card(seed, bot.id.0, &name);
        let card_request = request_ids.allocate();
        let queued = [
            actions.push(
                bot.id,
                ClientAction::JoinMatch {
                    request_id: join_id,
                },
            ),
            actions.push(
                bot.id,
                ClientAction::SelectClass {
                    request_id: class_request,
                    class_id,
                    revision: 1,
                },
            ),
            actions.push(
                bot.id,
                ClientAction::SetName {
                    request_id: name_request,
                    name: entity_iw4::pack_client_state_name(&name),
                },
            ),
            actions.push(
                bot.id,
                ClientAction::SetPlayerCard {
                    request_id: card_request,
                    rank: card.0,
                    prestige: card.1,
                    title: card.2,
                    icon: card.3,
                },
            ),
        ];
        if let Some(error) = queued.into_iter().find_map(Result::err) {
            diag::warn!(Sim, "bots: client {} not booted — {error}", bot.id.0);
            continue;
        }
        bot.joined = true;
        bot.class_requested = true;
        diag::info!(
            Sim,
            "bots: JoinMatch+SelectClass client={} name={name} class={} prestige={} request_id={class_request}",
            bot.id.0,
            class_id.0,
            card.1,
        );
    }
}

fn apply_bot_tp(
    mut queue: ResMut<BotTpQueue>,
    roster: Res<BotRoster>,
    mut actions: ResMut<ClientActionInbox>,
    mut request_ids: ResMut<net::ActionRequestIds>,
    world: Option<Res<AuthorityWorld>>,
    local: Res<LocalPresentClient>,
) {
    let requests = queue.drain();
    if requests.is_empty() {
        return;
    }
    let Some(world) = world else {
        return;
    };
    let snapshot = world.0.snapshot(Tick(0));
    let local_ps = snapshot
        .meta
        .for_client(local.0)
        .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
        .then(|| {
            snapshot
                .players
                .iter()
                .find(|(id, _)| *id == local.0)
                .map(|(_, ps)| ps)
        })
        .flatten();
    for request in requests {
        let ids: Vec<sim::ClientId> = match request.target {
            BotTpTarget::All => roster.bots.iter().map(|b| b.id).collect(),
            BotTpTarget::Id(id) => {
                if roster.is_bot(id) {
                    vec![id]
                } else {
                    diag::warn!(Sim, "bots: tp skipped — client {} is not a bot", id.0);
                    Vec::new()
                }
            }
        };
        for id in ids {
            let current = snapshot
                .players
                .iter()
                .find(|(c, _)| *c == id)
                .map(|(_, ps)| ps.viewangles)
                .unwrap_or([0.0, 0.0, 0.0]);
            let (origin, angles) = match request.where_ {
                BotTpWhere::Absolute { origin, yaw, pitch } => {
                    let mut angles = current;
                    if let Some(yaw) = yaw {
                        angles[1] = yaw;
                    }
                    if let Some(pitch) = pitch {
                        angles[0] = pitch;
                    }
                    (origin, angles)
                }
                BotTpWhere::Above { height } => {
                    let Some(ps) = local_ps else {
                        diag::warn!(Sim, "bots: tp above skipped — local not Alive");
                        continue;
                    };
                    let origin = [ps.origin[0], ps.origin[1], ps.origin[2] + height];
                    (origin, aim_viewangles(origin, ps.origin))
                }
            };
            let request_id = request_ids.allocate();
            if let Err(error) = actions.push(
                id,
                ClientAction::Move {
                    request_id,
                    origin,
                    angles,
                },
            ) {
                diag::warn!(Sim, "bots: tp client={} not queued — {error}", id.0);
                continue;
            }
            diag::info!(
                Sim,
                "bots: tp client={} ({:.1} {:.1} {:.1}) request_id={request_id}",
                id.0,
                origin[0],
                origin[1],
                origin[2]
            );
        }
    }
}

#[derive(SystemParam)]
struct ThinkBots<'w> {
    clock: Res<'w, AuthorityClock>,
    world: ResMut<'w, AuthorityWorld>,
    nav: Res<'w, BotNav>,
    roster: ResMut<'w, BotRoster>,
    cmds: ResMut<'w, ClientCommandInbox>,
    hold: Res<'w, BotHold>,
    fire: ResMut<'w, BotFireQueue>,
    reliable: ResMut<'w, ReliableEventHub>,
    meter: ResMut<'w, BotMeter>,
}

fn think_bots(mut p: ThinkBots) {
    // A bot has no client reading its reliable channel to ack it, so nothing
    // else ever drains it — leave this out and match broadcasts (deaths, hit
    // markers, ...) overflow the queue and the bot gets retired as if its
    // connection had died.
    for bot in &p.roster.bots {
        p.reliable.ack_all(bot.id);
    }
    if p.roster.bots.is_empty() {
        p.fire.drain();
        return;
    }

    let snapshot = p.world.0.snapshot(Tick(p.clock.tick.saturating_sub(1)));
    let fires = p.fire.drain();
    let mut budget = TraceBudget::new(TRACE_QUOTA);
    let mut astar = ASTAR_QUOTA;
    let count = p.roster.bots.len();
    let start = (p.clock.tick as usize / 2) % count.max(1);
    let mut controller_us = 0u64;
    for offset in 0..count {
        let bot = &mut p.roster.bots[(start + offset) % count];
        let Some(meta) = snapshot.meta.for_client(bot.id) else {
            continue;
        };
        if meta.lifecycle != ClientLifecycle::Alive {
            if let Some(brain) = bot.brain.as_mut() {
                brain.cancel_navigation();
            }
            continue;
        }
        let mut cmd = if p.hold.0 || bot.brain.is_none() {
            let Some((_, ps)) = snapshot.players.iter().find(|(id, _)| *id == bot.id) else {
                continue;
            };
            playerstate_iw4::UserCmd {
                server_time: p.clock.time_ms,
                angles: look_angles_from_degrees(std::array::from_fn(|axis| {
                    ps.viewangles[axis] - ps.delta_angles[axis]
                })),
                weapon: ps.weapon as u16,
                weapon_mapped: ps.weapon as u16,
                ..playerstate_iw4::UserCmd::default()
            }
        } else if let Some(brain) = bot.brain.as_mut() {
            let mut queried = Budgeted::new(&mut p.world.0, &mut budget);
            let Some(obs) =
                sensor::observe_focused(&snapshot, bot.id, &mut queried, brain.focus_target())
            else {
                continue;
            };
            let started = std::time::Instant::now();
            let mut cmd = brain.drive_nav(
                &obs,
                &mut queried,
                Some(&p.nav.graph),
                &mut astar,
                AUTHORITY_MS,
            );
            controller_us += started.elapsed().as_micros() as u64;
            cmd.server_time = p.clock.time_ms;
            cmd
        } else {
            continue;
        };
        if fires.iter().any(|target| match target {
            BotTpTarget::All => true,
            BotTpTarget::Id(id) => *id == bot.id,
        }) {
            cmd.buttons |= playerstate_iw4::buttons::ATTACK;
        }
        p.cmds.push(bot.id, None, cmd, None);
    }
    if count == 0 {
        return;
    }
    // Only a bot with a movement task that did not move counts as stuck; a
    // hold, an interaction or waiting to respawn is not a navigation failure.
    let tick = p.clock.tick;
    let mut routes = RouteStats::default();
    let mut stuck = 0;
    let mut live = 0;
    let (mut age, mut starved) = (0, 0);
    for bot in &p.roster.bots {
        let Some(brain) = bot.brain.as_ref() else {
            continue;
        };
        let stats = brain.route_stats();
        routes.completed += stats.completed;
        routes.terminal += stats.terminal;
        routes.cancelled += stats.cancelled;
        routes.discarded_attachments += stats.discarded_attachments;
        routes.denied_slices += stats.denied_slices;
        let (bot_age, bot_starved) = brain.route_age();
        if bot_age != 0 {
            live += 1;
        }
        age = age.max(bot_age);
        starved = starved.max(bot_starved);
        if brain.stuck(tick) {
            stuck += 1;
            if tick.is_multiple_of(100) {
                let intent = brain.intent();
                diag::info!(
                    Sim,
                    "bots: stuck-state id={} task={:?} mode={:?} path={:?} goal={:?} age={:?}",
                    bot.id.0,
                    brain.task().kind,
                    intent.move_mode,
                    intent.path,
                    intent
                        .move_goal
                        .map(|g| (g[0] as i32, g[1] as i32, g[2] as i32)),
                    brain.route_age()
                );
            }
        }
    }
    let meter = &mut p.meter;
    meter.queries.merge(&budget.counters);
    meter.controller_us += controller_us;
    meter.ticks += 1;
    meter.stuck_peak = meter.stuck_peak.max(stuck);
    meter.live_peak = meter.live_peak.max(live);
    meter.max_age = meter.max_age.max(age);
    meter.max_starved = meter.max_starved.max(starved);
    if meter.ticks >= METER_PERIOD_TICKS {
        meter.report(routes, count);
    }
}

fn prepare_navigation(
    mut world: Option<ResMut<AuthorityWorld>>,
    installed: Option<Res<HasWorld>>,
    role: Res<RuntimeRole>,
    mut nav: ResMut<BotNav>,
    mut ready: ResMut<BotNavigationReady>,
    load: Option<Res<assets::MapLoadProcess>>,
    mut shown: ResMut<BotNavShown>,
) {
    if !matches!(*role, RuntimeRole::Listen | RuntimeRole::Dedicated) {
        ready.0 = true;
        return;
    }
    if !installed.is_some_and(|installed| installed.0) {
        return;
    }
    let Some(world) = world.as_mut() else {
        return;
    };
    if load
        .as_ref()
        .is_some_and(|load| assets::minecraft_map::is_minecraft_load(&load.zone))
    {
        ready.0 = true;
        return;
    }
    // Zombies walk the map's own paths.
    if world.0.zombies.is_some() {
        ready.0 = true;
        return;
    }
    // Sandbox starts without bots: let the player in and keep baking behind
    // them, so a map with tens of thousands of brushes does not hold the
    // load for minutes.
    let sandbox = world.0.game_mode_kind() == gamemode_iw4::GameModeKind::Sandbox;
    ready.0 = refresh_nav(&world.0, &mut nav, load.as_deref()) || sandbox;
    if shown.0.generation != nav.graph.generation || shown.0.digest != nav.graph.digest {
        shown.0 = std::sync::Arc::new(nav.graph.clone());
    }
    // Attack Dogs and zombies find their way over the bots' map.
    let graph = &nav.graph;
    if graph.digest != 0
        && world.0.creature_nav_digest() != graph.digest
        && graph.digest == nav_digest(&world.0)
    {
        let edges = graph.adj.iter().enumerate().flat_map(|(from, links)| {
            links.iter().map(move |edge| (from as u16, edge.to, edge.cost))
        });
        let paths = sim::CreatureNav::new(graph.digest, graph.nodes.clone(), edges);
        world.0.set_creature_nav(std::sync::Arc::new(paths));
    }
}

fn refresh_nav(world: &SimWorld, nav: &mut BotNav, load: Option<&assets::MapLoadProcess>) -> bool {
    let digest = nav_digest(world);
    if nav.graph.digest == digest && nav.graph.schema == NAV_SCHEMA && nav.graph.hull == NAV_HULL {
        return true;
    }
    if let Some((pending_digest, task, stage)) = nav.pending.as_mut()
        && *pending_digest == digest
    {
        if let Some(graph) = future::block_on(future::poll_once(task)) {
            nav.graph = graph;
            // The bake is only navigation once this graph is the one the bots
            // will read, which is here and not on the worker.
            if let Some(stage) = stage.take() {
                // What the walk actually produced: the links bots route over.
                // Nodes alone say how finely the grid was sampled; edges say
                // how much of the map turned out to be connected.
                let edges: usize = nav.graph.adj.iter().map(Vec::len).sum();
                stage.set_completed(edges as u64);
                stage.done();
            }
            nav.pending = None;
            return true;
        }
        return false;
    }
    // A bake is one indivisible walk of the grid, so nothing counts up while it
    // runs; the edge count is written once, when the graph it produced is the
    // one the bots read.
    let stage = load.map(|load| load.progress.begin(assets::StageId::Navigation, None));
    let mut snapshot = world.clone();
    let generation = nav.graph.generation.wrapping_add(1);
    nav.pending = Some((
        digest,
        assets::load_pool().spawn(async move {
            let mut graph = navigation_for(&mut snapshot, digest);
            graph.generation = generation;
            graph
        }),
        stage,
    ));
    false
}

const NAV_CACHE_KIND: &str = "nav";

fn nav_digest(world: &SimWorld) -> u64 {
    let parts = world.content_components();
    let mut digest = assets::fnv1a64_more(
        assets::fnv1a64(&parts.map.to_le_bytes()),
        &parts.models.to_le_bytes(),
    );
    // The map's own bot paths are part of the graph.
    for (from, to, both) in &world.bot_links {
        for v in from.iter().chain(to) {
            digest = assets::fnv1a64_more(digest, &v.to_le_bytes());
        }
        digest = assets::fnv1a64_more(digest, &[u8::from(*both)]);
    }
    for (lo, hi) in &world.bot_avoid {
        for v in lo.iter().chain(hi) {
            digest = assets::fnv1a64_more(digest, &v.to_le_bytes());
        }
    }
    digest
}

/// The digest, schema and hull that decide in-memory reuse are the whole key,
/// so the same map read back from disk is the same graph the walk would bake.
fn nav_cache_key(digest: u64) -> String {
    format!("{digest:016x}-{NAV_SCHEMA}-{NAV_HULL:08x}")
}

/// Walking the grid costs seconds of load, and a match teardown drops the graph
/// with the roster, so the second start of a map would pay it again. Keep the
/// bake in the artifact cache under its own key and only walk on a miss.
fn navigation_for(world: &mut SimWorld, digest: u64) -> NavGraph {
    let key = nav_cache_key(digest);
    if let Some(mut graph) = assets::cache_get(NAV_CACHE_KIND, &key)
        .as_deref()
        .and_then(NavGraph::cache_decode)
        && graph.digest == digest
        && graph.schema == NAV_SCHEMA
        && graph.hull == NAV_HULL
    {
        diag::info!(
            Sim,
            "bots: navigation read from cache: {} nodes, {} drops{}",
            graph.nodes.len(),
            graph.drops,
            if graph.truncated { ", truncated" } else { "" }
        );
        graph.avoid = world.bot_avoid.clone();
        return graph;
    }
    let started = std::time::Instant::now();
    let mut graph = NavGraph::default();
    bake_navigation(world, &mut graph);
    diag::info!(
        Sim,
        "bots: navigation prepared in {:.1}ms on worker",
        started.elapsed().as_secs_f64() * 1000.0
    );
    if let Err(error) = assets::cache_put(NAV_CACHE_KIND, &key, &graph.cache_encode()) {
        diag::warn!(Sim, "bots: navigation cache store {key}: {error}");
    }
    graph
}

fn bake_navigation(world: &mut SimWorld, graph: &mut NavGraph) {
    let digest = nav_digest(world);
    if graph.digest == digest && graph.schema == NAV_SCHEMA && graph.hull == NAV_HULL {
        return;
    }
    let generation = graph.generation.wrapping_add(1);
    let mut seeds = world.authored_spawn_origins();
    seeds.extend(world.objectives.bombs.iter().map(|site| site.view.origin));
    seeds.extend(world.objectives.portables.iter().map(|p| p.home));
    seeds.extend(world.objectives.radios.iter().map(|r| r.view.origin));
    seeds.extend(
        world
            .use_objects()
            .iter()
            .map(|object| object.script_origin),
    );
    let Some(bounds) = nav::playable_bounds(world.clip_brushes(), &seeds) else {
        *graph = NavGraph {
            generation,
            digest,
            schema: NAV_SCHEMA,
            hull: NAV_HULL,
            ..NavGraph::default()
        };
        return;
    };
    // Both ends of a link stand on the grid.
    for (from, to, _) in &world.bot_links {
        seeds.push(*from);
        seeds.push(*to);
    }
    *graph = nav::bake_seeded(world, bounds, digest, &seeds);
    graph.generation = generation;
    if !world.bot_links.is_empty() || !world.bot_avoid.is_empty() {
        let (linked, removed) = nav::apply_map_paths(graph, &world.bot_links, &world.bot_avoid);
        diag::info!(
            Sim,
            "bots: map paths: {linked} of {} links joined, {removed} grid points avoided",
            world.bot_links.len()
        );
    }
}

fn aim_viewangles(from: [f32; 3], target: [f32; 3]) -> [f32; 3] {
    let dir = [
        target[0] - from[0],
        target[1] - from[1],
        target[2] - from[2],
    ];
    if dir[0] == 0.0 && dir[1] == 0.0 {
        let pitch = if dir[2] < 0.0 {
            VIEW_PITCH_DOWN
        } else {
            -VIEW_PITCH_DOWN
        };
        return [pitch, 0.0, 0.0];
    }
    let mut angles = math_iw4::vect_to_angles(dir);
    angles[0] = math_iw4::angle_normalize_360(angles[0]);
    angles[1] = math_iw4::angle_normalize_360(angles[1]);
    if angles[0] > 180.0 {
        angles[0] -= 360.0;
    }
    angles[0] = angles[0].clamp(-VIEW_PITCH_DOWN, VIEW_PITCH_DOWN);
    angles
}

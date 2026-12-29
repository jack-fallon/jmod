//! The hacking device: worn in place of the space suit, and held against
//! nearly anything on the Moon until that gives in.

use super::*;

/// What one is held against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hack {
    Digger(usize),
    Door(usize),
    Perk(ZombiePerk),
    Pack,
    Window(usize),
    /// A power-up lying there, by its number.
    PowerUp(u32),
    Respin,
    /// What a second go at the box brings.
    Sell,
    Wall(usize),
    /// Calls the box to this empty place.
    Summon(usize),
    /// The lids over the console, and a terminal that keeps them open.
    Lids,
    Panel(usize),
}

#[derive(Clone, Debug, Default)]
pub(super) struct HackerHost {
    /// Which of its places it lies in.
    place: usize,
    /// Who has it, since which round.
    pub owner: Option<(ClientId, u16)>,
    /// What is being hacked, since when.
    at: Option<(Hack, i32)>,
    hums_ms: i32,
    /// Wall guns whose ammunition is half price.
    pub cheap: Vec<usize>,
    pack_done: bool,
    respun: bool,
    /// Windows done this round, and which round that is.
    windows: (u16, i32),
    paid_round: u16,
}

pub(super) fn has(z: &Zombies, id: ClientId) -> bool {
    z.host.hacker.owner.is_some_and(|o| o.0 == id)
}

fn show(world: &mut FrameWorld, z: &Zombies) {
    let map = Arc::clone(&z.map);
    let Some(diggers) = &map.diggers else { return };
    for (i, (_, model)) in diggers.hackers.iter().enumerate() {
        if let Some(model) = model {
            let here = i == z.host.hacker.place && z.host.hacker.owner.is_none();
            place(
                world,
                model,
                if here { model.origin } else { sunk(model) },
                model.angles,
            );
        }
    }
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies) {
    let places = z.map.diggers.as_ref().map_or(0, |d| d.hackers.len());
    if places == 0 {
        return;
    }
    z.host.hacker = HackerHost {
        place: world.combat_rng_mut().next_index(places),
        ..HackerHost::default()
    };
    show(world, z);
    diag::info!(Sim, "zombies: the hacking device lies at {:?}", offer(z));
}

/// Where it lies, while nobody has it.
pub(super) fn offer(z: &Zombies) -> Option<[f32; 3]> {
    let host = &z.host.hacker;
    let diggers = z.map.diggers.as_ref()?;
    let at = diggers.hackers.get(host.place)?.0;
    host.owner.is_none().then_some(at)
}

pub(super) fn take(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId) {
    z.host.hacker.owner = Some((id, z.view.round));
    z.host.vacuum.no_suit(id);
    show(world, z);
    if let Some(at) = world.player(id).map(|ps| ps.origin) {
        play(world, tick, "evt_moon_hacker_open", 2046, at);
    }
    diag::info!(Sim, "zombies: client {} takes the hacking device", id.0);
}

/// Back to its place.
pub(super) fn drop(world: &mut FrameWorld, z: &mut Zombies) {
    z.host.hacker.owner = None;
    z.host.hacker.at = None;
    show(world, z);
}

/// Points and milliseconds; those below zero are paid out.
fn terms(z: &Zombies, hack: Hack) -> (i32, i32) {
    let done = |z: &Zombies| {
        let (round, count) = z.host.hacker.windows;
        if round == z.view.round { count } else { 0 }
    };
    match hack {
        Hack::Digger(_) | Hack::Pack => (-1_000, 5_000),
        Hack::Door(_) => (200, 32_700),
        Hack::Perk(perk) => (-perk_cost(z, perk), 5_000),
        Hack::Window(_) if done(z) < 2 => (-100, 2_000),
        // As much of it as one has.
        Hack::Window(_) => (300, 2_000),
        Hack::PowerUp(_) => (5_000, 5_000),
        Hack::Respin => (600, 1_500),
        Hack::Sell => (-950, 1_500),
        Hack::Wall(_) => (3_000, 2_000),
        Hack::Summon(_) => (1_200, 5_000),
        Hack::Lids => (500, 4_000),
        Hack::Panel(_) => (0, 5_000),
    }
}

fn name_of(hack: Hack) -> u8 {
    match hack {
        Hack::Digger(_) => 0,
        Hack::Door(_) => 1,
        Hack::Perk(_) => 2,
        Hack::Pack => 3,
        Hack::Window(_) => 4,
        Hack::PowerUp(_) => 5,
        Hack::Respin => 6,
        Hack::Sell => 7,
        Hack::Wall(_) => 8,
        Hack::Summon(_) => 9,
        Hack::Lids => 10,
        Hack::Panel(_) => 11,
    }
}

fn lasts(z: &Zombies, id: ClientId, hack: Hack) -> i32 {
    let long = terms(z, hack).1;
    if z.has(id, ZombiePerk::SpeedCola) {
        (long * 2 / 3).max(1_500)
    } else {
        long
    }
}

pub(super) fn hint(z: &Zombies, id: ClientId, hack: Hack, now: i32) -> ZombieHint {
    let mine = z.host.hacker.at.filter(|(what, _)| *what == hack);
    let share = mine.map_or(0, |(_, since)| (now - since) * 100 / lasts(z, id, hack));
    ZombieHint::Hack {
        cost: terms(z, hack).0,
        what: name_of(hack),
        done: share.clamp(0, 100) as u8,
    }
}

/// The nearest thing it works on.
pub(super) fn find(world: &FrameWorld, z: &Zombies, id: ClientId) -> Option<Hack> {
    if !has(z, id) {
        return None;
    }
    let ps = world.player(id)?;
    let mut best: Option<(f32, Hack)> = None;
    let mut offer = |at: [f32; 3], reach: f32, hack: Hack| {
        if let Some(d) = near(ps, at, reach, 72.0)
            && best.is_none_or(|(b, _)| d < b)
        {
            best = Some((d, hack));
        }
    };
    for (i, at) in diggers::panels(z) {
        offer(at, 80.0, Hack::Digger(i));
    }
    for (at, hack) in countdown::hacks(z) {
        offer(at, USE_REACH, hack);
    }
    for (i, door) in z.map.doors.iter().enumerate() {
        for at in door
            .triggers
            .iter()
            .filter(|_| !z.view.open[i] && !door.electric)
        {
            offer(*at, USE_REACH, Hack::Door(i));
        }
    }
    for (_, machine) in z
        .map
        .perks
        .iter()
        .enumerate()
        .filter(|(i, _)| outpost::perk_here(z, *i))
    {
        if z.has(id, machine.perk) {
            offer(machine.origin, USE_REACH, Hack::Perk(machine.perk));
        }
    }
    let idle = matches!(z.host.pack, PackState::Idle) && z.view.power;
    if let Some(at) = z.map.pack.filter(|_| idle && !z.host.hacker.pack_done) {
        offer(at, USE_REACH, Hack::Pack);
    }
    for (i, window) in z.map.windows.iter().enumerate() {
        let whole = ((1u16 << window.boards.len().min(8)) - 1) as u8;
        if z.view.boards[i] != whole {
            let [x, y, up] = window.inside;
            offer([x, y, up + 40.0], 90.0, Hack::Window(i));
        }
    }
    for body in &world.creatures.list {
        let real = usize::from(body.view.look) < CAPSULE && body.heads_for.is_none();
        if body.view.kind == CreatureKind::PowerUp && real && body.expires_at_ms != i32::MAX {
            offer(body.view.origin, 100.0, Hack::PowerUp(body.view.id));
        }
    }
    for (i, gun) in z.map.guns.iter().enumerate() {
        if !z.host.hacker.cheap.contains(&i) && !is_mine(&gun.weapon) {
            offer(gun.origin, USE_REACH, Hack::Wall(i));
        }
    }
    let sale = z.host.now_ms < z.view.fire_sale_until_ms;
    for (i, chest) in z.map.chests.iter().enumerate() {
        match z.host.box_state {
            BoxState::Offer { user, .. } if user == id && i == z.host.chest => {
                let hack = if z.host.hacker.respun {
                    Hack::Sell
                } else {
                    Hack::Respin
                };
                offer(chest.origin, USE_REACH, hack);
            }
            BoxState::Shut if i != z.host.chest && !sale => {
                offer(chest.origin, USE_REACH, Hack::Summon(i));
            }
            _ => {}
        }
    }
    best.map(|(_, hack)| hack)
}

/// Whether it goes before what one would do there without it: crouched, or
/// where there is nothing else to do.
pub(super) fn comes_first(world: &FrameWorld, id: ClientId) -> bool {
    world
        .player(id)
        .is_some_and(|ps| (12..60).contains(&ps.view_height_target))
}

/// Held against something for another moment.
pub(super) fn hold(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    hack: Hack,
    now: i32,
) {
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let since = match z.host.hacker.at {
        Some((what, since)) if what == hack => since,
        _ => {
            z.host.hacker.at = Some((hack, now));
            z.host.hacker.hums_ms = now;
            now
        }
    };
    if now >= z.host.hacker.hums_ms {
        z.host.hacker.hums_ms = now + 900;
        play(world, tick, "evt_moon_hacker_loop", 2046, at);
    }
    if now - since < lasts(z, id, hack) {
        return;
    }
    z.host.hacker.at = None;
    if let Some(host) = z.host_mut(id) {
        host.use_spent = true;
    }
    let mut cost = terms(z, hack).0;
    if matches!(hack, Hack::Window(_)) {
        cost = cost.min(z.player(id).map_or(0, |p| p.points));
    }
    if cost > 0 && !pay(world, tick, z, id, cost) {
        play(world, tick, "vox_mcomp_hack_fail", id.0 as i32, at);
        return;
    }
    if cost < 0
        && let Some(player) = z.player_mut(id)
    {
        player.points -= cost;
    }
    play(world, tick, "vox_mcomp_hack_success", id.0 as i32, at);
    diag::info!(Sim, "zombies: client {} hacks {hack:?}", id.0);
    done(world, tick, z, id, hack, now);
}

pub(super) fn let_go(z: &mut Zombies) {
    z.host.hacker.at = None;
}

fn done(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, hack: Hack, now: i32) {
    let map = Arc::clone(&z.map);
    match hack {
        Hack::Digger(i) => diggers::turn_away(z, i, now),
        Hack::Lids => countdown::hacked(world, tick, z, id, None, now),
        Hack::Panel(i) => countdown::hacked(world, tick, z, id, Some(i), now),
        Hack::Door(i) => open_door(world, tick, z, i, now),
        Hack::Perk(perk) => {
            if let Some(player) = z.player_mut(id) {
                player.perks &= !perk.bit();
            }
            wear_perks(world, z, id, false);
        }
        Hack::Pack => z.host.hacker.pack_done = true,
        Hack::Window(window) => {
            let (round, count) = z.host.hacker.windows;
            let before = if round == z.view.round { count } else { 0 };
            z.host.hacker.windows = (z.view.round, before + 1);
            for board in 0..map.windows[window].boards.len().min(8) {
                mend(z, window, board, now);
            }
            play(
                world,
                tick,
                "zmb_repair_boards",
                2046,
                map.windows[window].inside,
            );
        }
        Hack::PowerUp(which) => {
            let ammo = PowerUp::MaxAmmo as u8;
            if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == which) {
                let sale = PowerUp::FireSale as u8;
                body.view.look = if body.view.look == ammo { sale } else { ammo };
            }
        }
        Hack::Respin => {
            z.host.hacker.respun = true;
            z.host.box_state = BoxState::Rolling {
                user: id,
                until_ms: now + BOX_ROLL_MS,
                next_ms: now,
            };
            play(
                world,
                tick,
                "zmb_music_box",
                2046,
                map.chests[z.host.chest].origin,
            );
        }
        Hack::Sell => shut_box(world, tick, z, now),
        Hack::Wall(i) => z.host.hacker.cheap.push(i),
        Hack::Summon(i) => {
            z.host.chest = i;
            z.host.chest_uses = 0;
            z.host.moves.clear();
            show_chests(world, z);
            play(world, tick, "zmb_box_move", 2046, map.chests[i].origin);
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, z: &mut Zombies) {
    if z.map.diggers.is_none() {
        return;
    }
    if matches!(z.host.box_state, BoxState::Shut) {
        z.host.hacker.respun = false;
    }
    if let Some((id, _)) = z.host.hacker.owner {
        let alive = world
            .client_meta(id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        if !alive {
            drop(world, z);
        }
    }
    // It pays more the longer one has kept it.
    let ended = z.view.phase == ZombiesPhase::Break;
    let round = z.view.round;
    if ended && round > z.host.hacker.paid_round {
        z.host.hacker.paid_round = round;
        if let Some((id, since)) = z.host.hacker.owner {
            let kept = i32::from(round.saturating_sub(since + 1)).min(5);
            if let Some(player) = z.player_mut(id) {
                player.points += kept * 500;
            }
        }
    }
    let owner = z.host.hacker.owner.map(|o| o.0);
    for player in &mut z.view.players {
        player.hacker = owner == Some(player.id);
    }
}

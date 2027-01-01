//! What the four staffs of Origins do to the dead. Fire goes on burning,
//! wind blows them over, lightning jumps, ice holds them until they break.
//! Finished staffs gather strength while the trigger is held, and let go of
//! something that stays for a while.

use super::*;

/// The looks of what stays, from [`AIR`] on, and of the quest's lights.
pub(super) const AIR: u8 = 75;
pub(super) const BALL: u8 = 76;
pub(super) const BLIZZARD: u8 = 77;
pub(super) const POOL: u8 = 78;

const HITS: i32 = 2_050;
const HITS_BETTER: i32 = 3_300;
const CERTAIN: i32 = 1_000_000;
/// How long the trigger is held for each step up.
const CHARGES_MS: i32 = 1_000;
const REACHES: f32 = 3_000.0;
const BURNS_MS: i32 = 8_000;
const HOLDS_MS: i32 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Element {
    Fire,
    Air,
    Lightning,
    Ice,
}

impl Element {
    /// Which the staff `name` is of.
    pub(super) fn of(name: &str) -> Option<Self> {
        let rest = name.strip_prefix("staff_")?;
        [
            ("fire", Self::Fire),
            ("air", Self::Air),
            ("lightning", Self::Lightning),
            ("water", Self::Ice),
        ]
        .into_iter()
        .find(|(start, _)| rest.starts_with(start))
        .map(|(_, what)| what)
    }

    const fn sounds(self) -> &'static str {
        match self {
            Self::Fire => "firestaff",
            Self::Air => "airstaff",
            Self::Lightning => "lightningstaff",
            Self::Ice => "waterstaff",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Burning {
    id: u32,
    by: ClientId,
    harm: i32,
    next_ms: i32,
    until_ms: i32,
}

/// One held by the ice, until then.
#[derive(Clone, Copy, Debug)]
struct Frozen {
    id: u32,
    by: ClientId,
    harm: i32,
    until_ms: i32,
}

/// What a charged shot left: a whirlwind, a ball, a blizzard or a fire.
#[derive(Clone, Copy, Debug)]
struct Lasting {
    what: Element,
    by: ClientId,
    body: u32,
    at: [f32; 3],
    /// On its way, each second.
    goes: [f32; 3],
    stops_ms: i32,
    until_ms: i32,
    next_ms: i32,
    reach: f32,
    harm: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct StaffHost {
    burning: Vec<Burning>,
    frozen: Vec<Frozen>,
    lasting: Vec<Lasting>,
    /// Who holds the trigger, with what, since when, and how far along.
    charging: Vec<(ClientId, Element, i32, i32)>,
    /// What lands once the match is whole again, so that it pays.
    hits: Vec<(u32, ClientId, i32)>,
    /// Whether the fire, wind, lightning and ice staffs are finished.
    better: [bool; 4],
    /// Which stand on their plinths in the Crazy Place.
    pub(super) rests: [bool; 4],
    /// Which the quest has in its holders.
    pub(super) held: [bool; 4],
    /// Who fell to one of those, and where.
    pub(super) souls: Vec<(usize, [f32; 3])>,
    /// Rounds each had when it was last in somebody's hands.
    kept: [Option<(i32, i32)>; 4],
    shown: [Option<Shown>; 4],
}

/// Where the match shows a staff nobody has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Crypt,
    Plinth,
    Holder,
    Nowhere,
}

/// In the order the gramophone's portals have.
pub(super) const STAFFS: [&str; 4] = ["staff_fire", "staff_air", "staff_lightning", "staff_water"];

pub(super) fn place_all(z: &mut Zombies) {
    z.host.staffs = StaffHost::default();
}

/// The staff `id` has, by the beginning of its name.
pub(super) fn carried(world: &FrameWorld, id: ClientId) -> Option<&'static str> {
    let ps = world.player(id)?;
    let guns = ps.weapons.iter().filter(|w| **w > 0);
    let names = guns.map(|w| world.weapon_script_name(*w as u32));
    names
        .filter_map(|name| STAFFS.into_iter().find(|staff| name.starts_with(staff)))
        .next()
}

/// Whether somebody has the staff `name`, or a stand in the Crazy Place.
pub(super) fn is_out(world: &FrameWorld, z: &Zombies, name: &str) -> bool {
    let rests = STAFFS.iter().position(|staff| *staff == name);
    let mut all = z.view.players.iter();
    rests.is_some_and(|i| z.host.staffs.rests[i] || z.host.staffs.held[i])
        || all.any(|p| carried(world, p.id) == Some(name))
}

/// `id` puts staff `i` on its plinth.
pub(super) fn rests(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, i: usize) {
    let weapon = world.player(id).and_then(|ps| {
        let mut guns = ps.weapons.iter().filter(|w| **w > 0).map(|w| *w as u32);
        guns.find(|w| world.weapon_script_name(*w).starts_with(STAFFS[i]))
    });
    let Some(weapon) = weapon else {
        return;
    };
    crate::item::lose_weapon(world, id, weapon);
    // Nobody is left with empty hands.
    if world.player(id).is_some_and(|ps| ps.weapon == weapon)
        && let Some(pistol) = spawn_pistol(world)
    {
        hand_gun(world, tick, id, pistol, z.room(id));
    }
    z.host.staffs.rests[i] = true;
}

/// `id` puts staff `i` in the quest's holder for it.
pub(super) fn held(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, i: usize) {
    rests(world, tick, z, id, i);
    if std::mem::take(&mut z.host.staffs.rests[i]) {
        z.host.staffs.held[i] = true;
    }
}

pub(super) fn is_finished(z: &Zombies, i: usize) -> bool {
    z.host.staffs.better[i]
}

/// Staff `i` is as good as it gets, and full.
pub(super) fn finishes(z: &mut Zombies, i: usize) {
    z.host.staffs.better[i] = true;
    z.host.staffs.kept[i] = None;
}

/// Gives `id` the staff `name`, as far as it has come.
pub(super) fn hand(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    name: &'static str,
) {
    let which = STAFFS.iter().position(|staff| *staff == name);
    let better = which.is_some_and(|i| z.host.staffs.better[i]);
    let full = if better {
        format!("{name}_upgraded_zm")
    } else {
        format!("{name}_zm")
    };
    if let Some(weapon) = first_of(world, &[&full]) {
        hand_gun(world, tick, id, weapon, z.room(id));
        if let Some(kept) = which.and_then(|i| z.host.staffs.kept[i]) {
            crate::item::set_rounds(world, id, weapon, kept);
        }
    }
}

/// Souls fill a finished staff up.
fn takes_souls(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    for (i, at) in std::mem::take(&mut z.host.staffs.souls) {
        let soul = "weapon/zmb_staff/fx_zmb_staff_charge_souls";
        effect(world, tick, soul, middle(at));
        play(world, tick, "zmb_squest_charge_soul_leave", 2046, at);
        if let Some(trials) = &map.second.trials {
            let plinth = trials.chargers[i].0;
            play(world, tick, "zmb_squest_charge_soul_impact", 2046, plinth);
        }
        let name = format!("{}_upgraded_zm", STAFFS[i]);
        let facts = first_of(world, &[&name]).and_then(|w| world.combat_facts_for(w));
        if let Some((kept, facts)) = z.host.staffs.kept[i].as_mut().zip(facts) {
            let most = facts.max_ammo.max(facts.start_ammo);
            kept.1 = (kept.1 + most / 20).min(most);
        }
    }
}

/// Each stands in the crypt while nobody has it, or on its plinth.
fn stands_there(world: &mut FrameWorld, z: &mut Zombies) {
    let map = Arc::clone(&z.map);
    for id in z.view.players.iter().map(|p| p.id).collect::<Vec<_>>() {
        let Some(ps) = world.player(id) else {
            continue;
        };
        for weapon in ps.weapons.iter().filter(|w| **w > 0).map(|w| *w as u32) {
            let name = world.weapon_script_name(weapon);
            if let Some(i) = STAFFS.iter().position(|staff| name.starts_with(staff))
                && name.contains("_upgraded") == z.host.staffs.better[i]
            {
                z.host.staffs.kept[i] = Some(crate::item::rounds_of(world, ps, weapon));
            }
        }
    }
    for (i, name) in STAFFS.into_iter().enumerate() {
        let to = match z.host.staffs.rests[i] {
            _ if z.host.staffs.held[i] => Shown::Holder,
            true => Shown::Plinth,
            false if is_out(world, z, name) => Shown::Nowhere,
            false => Shown::Crypt,
        };
        let benches = &map.second.benches.benches;
        let gives = plan::Gives::Staff(name);
        let bench = benches
            .iter()
            .find(|b| plan::THINGS[b.things[0].0].gives == gives);
        let Some(shown) = bench.and_then(|b| b.things[0].1.as_ref()) else {
            continue;
        };
        // Not before it has been built.
        if !benches::stands(z, gives) || z.host.staffs.shown[i] == Some(to) {
            continue;
        }
        z.host.staffs.shown[i] = Some(to);
        let plinth = map.second.trials.as_ref().map(|t| t.chargers[i]);
        let (at, angles) = match (to, plinth) {
            (Shown::Crypt, _) => (shown.origin, shown.angles),
            (Shown::Plinth, Some(plinth)) => plinth,
            (Shown::Holder, _) => {
                map.second
                    .ascent
                    .as_ref()
                    .map_or((sunk(shown), shown.angles), |a| {
                        let ([x, y, up], yaw) = a.holders[i];
                        ([x, y, up + 10.0], [0.0, yaw, 0.0])
                    })
            }
            _ => (sunk(shown), shown.angles),
        };
        place(world, shown, at, angles);
    }
}

/// A light, or a model, that only stands there.
pub(super) fn stands(world: &mut FrameWorld, look: u8, at: [f32; 3], yaw: f32, now: i32) -> u32 {
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::PowerUp,
            owner: NO_OWNER,
            origin: at,
            angles: [0.0, yaw],
            look,
            anim: CreatureAnim::Calm,
            ..Creature::default()
        },
        health: 1,
        started_ms: now,
        expires_at_ms: i32::MAX,
        shut_in: true,
        ..CreatureBody::default()
    };
    crate::creatures::spawn(world, body).unwrap_or(u32::MAX)
}

fn is_heavy(world: &FrameWorld, id: u32) -> bool {
    let mut all = world.creatures.list.iter();
    all.any(|c| c.view.id == id && c.view.kind == CreatureKind::Panzer)
}

fn middle(at: [f32; 3]) -> [f32; 3] {
    [at[0], at[1], at[2] + 40.0]
}

/// The dead within `reach` of `at`, the nearest first.
fn around(world: &FrameWorld, at: [f32; 3], reach: f32) -> Vec<(u32, [f32; 3])> {
    let mut all = crate::creatures::standing(world);
    all.retain(|(_, o)| dist2(middle(*o), at) < reach * reach);
    all.sort_by(|a, b| dist2(middle(a.1), at).total_cmp(&dist2(middle(b.1), at)));
    all
}

/// Those in front within `reach`, no farther aside than `cos` allows.
fn ahead(
    world: &FrameWorld,
    from: [f32; 3],
    dir: [f32; 3],
    reach: f32,
    cos: f32,
) -> Vec<(u32, [f32; 3])> {
    let mut all = around(world, from, reach);
    all.retain(|(_, o)| {
        let to: [f32; 3] = std::array::from_fn(|a| middle(*o)[a] - from[a]);
        let far = math_iw4::vec3_length(to).max(1.0);
        let along: f32 = (0..3).map(|a| to[a] * dir[a]).sum();
        along / far > cos && crate::creatures::clear_line(world, from, middle(*o), 0.0)
    });
    all
}

/// Sets `id` alight.
fn burns(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut StaffHost,
    (id, by): (u32, ClientId),
    (first, each): (i32, i32),
    now: i32,
) {
    if host.burning.iter().any(|b| b.id == id) {
        return;
    }
    if let Some((at, _)) = crate::creatures::whole(world, id) {
        let hit = "weapon/zmb_staff/fx_zmb_staff_fire_ug_impact_hit";
        effect(world, tick, hit, middle(at));
    }
    host.burning.push(Burning {
        id,
        by,
        harm: each,
        next_ms: now + 1_000,
        until_ms: now + BURNS_MS,
    });
    host.hits.push((id, by, first));
}

fn freezes(
    world: &mut FrameWorld,
    tick: Tick,
    host: &mut StaffHost,
    (id, by): (u32, ClientId),
    harm: i32,
    now: i32,
) {
    if host.frozen.iter().any(|f| f.id == id) {
        return;
    }
    let Some((at, _)) = crate::creatures::whole(world, id) else {
        return;
    };
    let hit = "weapon/zmb_staff/fx_zmb_staff_ice_ug_impact_hit";
    effect(world, tick, hit, middle(at));
    play(world, tick, "wpn_waterstaff_freeze_zombie", 2046, at);
    let holds = if harm == CERTAIN { 600 } else { HOLDS_MS };
    if !is_heavy(world, id) {
        crate::creatures::busy_until(world, id, now + holds);
    }
    host.frozen.push(Frozen {
        id,
        by,
        harm,
        until_ms: now + holds,
    });
}

/// `name` goes off in `by`'s hands.
pub(super) fn fired(
    world: &mut FrameWorld,
    tick: Tick,
    (by, name): (ClientId, &str),
    from: [f32; 3],
    dir: [f32; 3],
    now: i32,
) {
    let Some(what) = Element::of(name) else {
        return;
    };
    let better = name.contains("_upgraded");
    let harm = if better { HITS_BETTER } else { HITS };
    let Some(mut z) = world.zombies.take() else {
        return;
    };
    trials::shot(&mut z.host.trials, what, from, dir);
    let mut host = std::mem::take(&mut z.host.staffs);
    match what {
        Element::Air => {
            let cos = if better { 0.5 } else { 0.707 };
            for (id, at) in ahead(world, from, dir, 400.0, cos).into_iter().take(12) {
                let gust = "weapon/zmb_staff/fx_zmb_staff_air_impact";
                effect(world, tick, gust, middle(at));
                host.hits.push((id, by, harm));
            }
        }
        Element::Ice => {
            let most = if better { 3 } else { 1 };
            let all = ahead(world, from, dir, 600.0, 0.906);
            let free = |id: &u32| !host.frozen.iter().any(|f| f.id == *id);
            let hit: Vec<u32> = all.into_iter().map(|t| t.0).filter(free).collect();
            for id in hit.into_iter().take(most) {
                freezes(world, tick, &mut host, (id, by), harm, now);
            }
        }
        Element::Fire | Element::Lightning => {}
    }
    z.host.staffs = host;
    world.zombies = Some(z);
}

/// What it threw comes down at `at`.
pub(super) fn landed(
    world: &mut FrameWorld,
    tick: Tick,
    (by, name): (ClientId, &str),
    at: [f32; 3],
    now: i32,
) {
    if name.starts_with("staff_revive") {
        revives(world, tick, by, at);
        return;
    }
    let Some(what) = Element::of(name) else {
        return;
    };
    let better = name.contains("_upgraded");
    let harm = if better { HITS_BETTER } else { HITS };
    let Some(mut z) = world.zombies.take() else {
        return;
    };
    trials::landed(&mut z.host.trials, what, at);
    if what == Element::Ice {
        boxes::doused(&mut z, at);
    }
    let mut host = std::mem::take(&mut z.host.staffs);
    match what {
        Element::Fire => {
            let each = if better { 150 } else { 75 };
            for (i, (id, o)) in around(world, at, 110.0).into_iter().enumerate() {
                // Who is hit takes it all, whoever is beside them less.
                let off = dist2(middle(o), at).sqrt() / 110.0;
                let share = if i == 0 { 1.0 } else { 1.0 - off * 0.5 };
                let first = (harm as f32 * share) as i32;
                burns(world, tick, &mut host, (id, by), (first, each), now);
            }
        }
        Element::Lightning => {
            for (id, o) in around(world, at, 80.0).into_iter().take(1) {
                let hit = "weapon/zmb_staff/fx_zmb_staff_elec_ug_impact_hit_torso";
                effect(world, tick, hit, middle(o));
                afterlife::stun(world, id, 1, now);
                host.hits.push((id, by, harm));
            }
        }
        Element::Ice => {
            for (id, _) in around(world, at, 70.0).into_iter().take(1) {
                freezes(world, tick, &mut host, (id, by), harm, now);
            }
        }
        Element::Air => {}
    }
    z.host.staffs = host;
    world.zombies = Some(z);
}

/// The other end of a finished staff helps up whoever it hits.
fn revives(world: &mut FrameWorld, tick: Tick, by: ClientId, at: [f32; 3]) {
    play(world, tick, "wpn_revivestaff_proj_impact", 2046, at);
    let Some(mut z) = world.zombies.take() else {
        return;
    };
    let all = world.players_on_foot();
    let mut near = all
        .iter()
        .filter(|(id, o)| *id != by && dist2(middle(*o), at) < 80.0 * 80.0);
    let hit = near.find(|(id, _)| z.player(*id).is_some_and(|p| p.down));
    if let Some((id, _)) = hit {
        get_up(world, tick, &mut z, *id);
    }
    world.zombies = Some(z);
}

/// The trigger: a finished staff held back gathers strength.
pub(super) fn buttons(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    cmds: &[(ClientId, playerstate_iw4::UserCmd)],
    now: i32,
) {
    for (id, cmd) in cmds {
        let down = cmd.buttons & buttons::ATTACK != 0;
        let with = world.player(*id).and_then(|ps| {
            let name = world.weapon_script_name(ps.weapon);
            Element::of(name).filter(|_| name.contains("_upgraded"))
        });
        let charging = &mut z.host.staffs.charging;
        let was = charging.iter().position(|c| c.0 == *id);
        match (was, with.filter(|_| down)) {
            (None, Some(what)) => charging.push((*id, what, now, 1)),
            (Some(i), Some(what)) if charging[i].1 == what => {
                let level = (1 + (now - charging[i].2) / CHARGES_MS).min(3);
                if level > charging[i].3 {
                    charging[i].3 = level;
                    let at = world.player(*id).map_or([0.0; 3], |ps| ps.origin);
                    let sound = format!("wpn_{}_charge_{level}", what.sounds());
                    play(world, tick, &sound, id.0 as i32, at);
                }
            }
            (Some(i), _) => {
                let (_, what, _, level) = charging.remove(i);
                if level > 1 && with == Some(what) {
                    lets_go(world, tick, z, *id, what, level, now);
                }
            }
            (None, None) => {}
        }
    }
}

/// A charged shot.
fn lets_go(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    by: ClientId,
    what: Element,
    level: i32,
    now: i32,
) {
    let Some(ps) = world.player(by).copied() else {
        return;
    };
    let eye = [
        ps.origin[0],
        ps.origin[1],
        ps.origin[2] + ps.view_height_current,
    ];
    let (pitch, yaw) = (ps.viewangles[0].to_radians(), ps.viewangles[1].to_radians());
    let dir = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ];
    let far = match what {
        Element::Lightning if level == 3 => 1_200.0,
        Element::Lightning => 800.0,
        _ => REACHES,
    };
    let to = std::array::from_fn(|a| eye[a] + dir[a] * far);
    let share = clear_share(world, eye, to);
    let end: [f32; 3] = std::array::from_fn(|a| eye[a] + dir[a] * (far * share - 20.0).max(0.0));
    let shot = format!("wpn_{}_fire_plr", what.sounds());
    play(world, tick, &shot, by.0 as i32, ps.origin);
    let better = level == 3;
    let last = |look, at: [f32; 3], lasts, reach, harm| (look, at, lasts, reach, harm);
    let (look, at, lasts, reach, harm) = match what {
        Element::Fire => last(
            POOL,
            on_ground(world, end),
            5_000,
            if better { 100.0 } else { 80.0 },
            if better { 20_000 } else { 11_500 },
        ),
        Element::Air => last(AIR, on_ground(world, end), level * 3_500, 250.0, CERTAIN),
        Element::Ice => last(
            BLIZZARD,
            on_ground(world, end),
            if better { 9_000 } else { 6_000 },
            175.0,
            CERTAIN,
        ),
        Element::Lightning => {
            let start = std::array::from_fn(|a| eye[a] + dir[a] * (far * share).min(60.0));
            let reach = if better { 250.0 } else { 150.0 };
            last(
                BALL,
                start,
                8_000,
                reach,
                if better { 3_500 } else { 2_500 },
            )
        }
    };
    let speed = if what == Element::Lightning {
        far / 8.0
    } else {
        0.0
    };
    let way = (far * share - 80.0).max(0.0);
    let body = stands(world, look, at, ps.viewangles[1], now);
    let sound = match what {
        Element::Fire => "wpn_firestaff_proj_impact_upgraded",
        Element::Air => "wpn_airstaff_tornado",
        Element::Ice => "wpn_waterstaff_storm",
        Element::Lightning => "wpn_lightningstaff_ball",
    };
    play(world, tick, sound, 2046, at);
    // There is one whirlwind and one blizzard at a time.
    let same = |l: &Lasting| l.what == what && matches!(what, Element::Air | Element::Ice);
    for lasting in z.host.staffs.lasting.iter_mut().filter(|l| same(l)) {
        lasting.until_ms = now;
    }
    z.host.staffs.lasting.push(Lasting {
        what,
        by,
        body,
        at,
        goes: dir.map(|d| d * speed),
        stops_ms: now + (way / speed.max(1.0) * 1_000.0) as i32,
        until_ms: now + lasts,
        next_ms: now + 500,
        reach,
        harm,
    });
    diag::info!(
        Sim,
        "zombies: client {} lets go of {what:?}, {level} strong, at {at:.0?}",
        by.0
    );
}

fn clear_share(world: &FrameWorld, from: [f32; 3], to: [f32; 3]) -> f32 {
    let small = [1.0; 3];
    world
        .trace_world(
            from,
            to,
            small.map(|s: f32| -s),
            small,
            crate::creatures::SOLID,
        )
        .fraction
}

fn on_ground(world: &FrameWorld, at: [f32; 3]) -> [f32; 3] {
    let down = [at[0], at[1], at[2] - 400.0];
    let share = clear_share(world, at, down);
    [at[0], at[1], at[2] - 400.0 * share]
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    if z.map.second.portals.is_some() {
        stands_there(world, z);
        takes_souls(world, tick, z);
    }
    let mut host = std::mem::take(&mut z.host.staffs);
    let mut hits = std::mem::take(&mut host.hits);
    host.burning.retain_mut(|b| {
        let Some((at, _)) = crate::creatures::whole(world, b.id) else {
            return false;
        };
        if now >= b.next_ms {
            b.next_ms += 1_000;
            let hit = "weapon/zmb_staff/fx_zmb_staff_fire_ug_impact_hit";
            effect(world, tick, hit, middle(at));
            hits.push((b.id, b.by, b.harm));
        }
        now < b.until_ms
    });
    host.frozen.retain(|f| {
        let Some((at, _)) = crate::creatures::whole(world, f.id) else {
            return false;
        };
        if now < f.until_ms {
            return true;
        }
        let harm = if is_heavy(world, f.id) {
            f.harm.min(HITS_BETTER)
        } else {
            f.harm
        };
        let mut all = world.creatures.list.iter();
        let breaks = all.any(|c| c.view.id == f.id && c.health <= harm);
        hits.push((f.id, f.by, harm));
        if breaks {
            let breaks = "weapon/zmb_staff/fx_zmb_staff_ice_exp";
            effect(world, tick, breaks, middle(at));
            play(world, tick, "wpn_waterstaff_shatter_zombie", 2046, at);
        }
        false
    });
    let mut lasting = std::mem::take(&mut host.lasting);
    lasting.retain_mut(|l| {
        if now >= l.until_ms {
            crate::creatures::take_away(world, l.body);
            return false;
        }
        works(world, tick, &mut host, l, now);
        true
    });
    host.lasting = lasting;
    hits.append(&mut host.hits);
    z.host.turned.hits.append(&mut hits);
    z.host.staffs = host;
}

fn works(world: &mut FrameWorld, tick: Tick, host: &mut StaffHost, l: &mut Lasting, now: i32) {
    let step = crate::MATCH_TICK_MS as f32 / 1_000.0;
    if now < l.stops_ms && l.what == Element::Lightning {
        l.at = std::array::from_fn(|a| l.at[a] + l.goes[a] * step);
        crate::creatures::moves_to(world, l.body, l.at);
    }
    let mid = [l.at[0], l.at[1], l.at[2] + 30.0];
    if l.what == Element::Air {
        for (id, at) in around(world, mid, l.reach) {
            if is_heavy(world, id) {
                continue;
            }
            // They are dragged in, and torn up in the middle.
            let off = flat(at, l.at);
            if off < 40.0 {
                let gust = "weapon/zmb_staff/fx_zmb_staff_air_impact";
                effect(world, tick, gust, middle(at));
                host.hits.push((id, l.by, l.harm));
                continue;
            }
            let to =
                std::array::from_fn(|a| at[a] + (l.at[a] - at[a]) * (110.0 * step / off).min(1.0));
            crate::creatures::busy_until(world, id, now + 150);
            if crate::creatures::clear_line(world, middle(at), middle(to), 0.0) {
                crate::creatures::moves_to(world, id, to);
            }
        }
        return;
    }
    if now < l.next_ms {
        return;
    }
    l.next_ms = now + 200;
    match l.what {
        Element::Fire => {
            if (l.until_ms - now) % 1_000 < 200 {
                let burns = "weapon/zmb_staff/fx_zmb_staff_fire_ug_impact_miss";
                effect(world, tick, burns, l.at);
            }
            // It flares up once more at the end.
            let reach = if l.until_ms - now < 400 {
                l.reach * 2.0
            } else {
                l.reach
            };
            for (id, _) in around(world, mid, reach) {
                burns(world, tick, host, (id, l.by), (l.harm, 450), now);
            }
        }
        Element::Ice => {
            for (id, _) in around(world, mid, l.reach) {
                freezes(world, tick, host, (id, l.by), l.harm, now);
            }
        }
        Element::Lightning => {
            l.next_ms = now + 500;
            for (id, at) in around(world, l.at, l.reach) {
                if is_heavy(world, id)
                    || !crate::creatures::clear_line(world, l.at, middle(at), 0.0)
                {
                    continue;
                }
                let arc = "weapon/zmb_staff/fx_zmb_staff_elec_ug_impact_hit_torso";
                effect(world, tick, arc, middle(at));
                play(world, tick, "wpn_lightningstaff_zmb_fx", 2046, at);
                afterlife::stun(world, id, 1, now);
                host.hits.push((id, l.by, l.harm / 2));
            }
        }
        Element::Air => {}
    }
}

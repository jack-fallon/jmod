//! Origins' tablets and what they bring: dirty ones lie in a bunker, are
//! washed in the church's basin, blessed by blows there and again on the
//! table they came from; and the G-Strike beacons, on which a giant that is
//! about lets its shells fall.

use super::plan::Boxes;
use super::*;

const MUDDY: u8 = 119;
const CLEAN: u8 = 120;
const SHELL: u8 = 121;

const BLOWS: u8 = 20;
const SHOWS_MS: i32 = 4_000;
/// From the call to the first shell, and how long each falls.
const CALL_MS: i32 = 3_500;
const FALL_MS: i32 = 3_000;
const SKY: f32 = 8_500.0;
const REACH: f32 = 200.0;
/// A beacon no giant answers.
const DUD_MS: i32 = 12_000;
/// From one call to the next that can be answered.
const AGAIN_MS: i32 = 9_000;
/// Mud lies low.
const MUD_UP: f32 = 40.0;

pub(super) const BEACON: &str = "beacon_zm";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    None,
    /// In hand and dirty, maybe not for the first time.
    Dirty,
    Washed,
    Blessed,
    Carried,
    Laid,
    Ready(i32),
    Done,
}

#[derive(Clone, Copy, Debug, Default)]
struct Bearer {
    id: ClientId,
    tablet: usize,
    step: Step,
    blows: u8,
    blessed: bool,
    body: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct Call {
    entnum: i32,
    by: ClientId,
    at: [f32; 3],
    since_ms: i32,
    /// When a giant answered.
    answered_ms: Option<i32>,
    fired: usize,
}

#[derive(Clone, Copy, Debug)]
struct Shell {
    body: u32,
    by: ClientId,
    from: [f32; 3],
    to: [f32; 3],
    since_ms: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BeaconHost {
    bearers: Vec<Bearer>,
    /// The tablets on the table, by number.
    table: Vec<(usize, u32)>,
    /// Every one thrown: where it is, and since when.
    thrown: Vec<(i32, [f32; 3], i32)>,
    calls: Vec<Call>,
    shells: Vec<Shell>,
    busy_ms: i32,
    glows_ms: i32,
    /// Somebody has had one, so that the box has them too.
    pub known: bool,
    /// Where shells came down this tick, for the quest.
    pub struck: Vec<[f32; 3]>,
    /// The quest's seal: a beacon there is answered by all three.
    pub seal: Option<[f32; 3]>,
}

fn lies(world: &mut FrameWorld, look: u8, (at, angles): plan::Lying, now: i32) -> u32 {
    let id = staffs::stands(world, look, at, angles[1], now);
    if let Some(body) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
        body.view.angles = [angles[0], angles[1]];
    }
    id
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    z.host.beacons = BeaconHost::default();
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    for (i, spot) in boxes.table.iter().enumerate() {
        let body = lies(world, MUDDY, *spot, now);
        z.host.beacons.table.push((i, body));
    }
}

fn bearer(z: &Zombies, id: ClientId) -> Bearer {
    let mut all = z.host.beacons.bearers.iter();
    all.find(|b| b.id == id).copied().unwrap_or(Bearer {
        id,
        ..Bearer::default()
    })
}

fn keeps(z: &mut Zombies, b: Bearer) {
    z.host.beacons.bearers.retain(|o| o.id != b.id);
    z.host.beacons.bearers.push(b);
}

/// What the corner shows of it, counted from 1 in `CARRIED_PICTURES`.
pub(super) fn carries(z: &Zombies, id: ClientId) -> u8 {
    match bearer(z, id).step {
        Step::Dirty => 9,
        Step::Carried => 10,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TabletUse {
    Take,
    Wash,
    Lift,
    Lay,
    Reward,
}

impl TabletUse {
    pub(super) const fn hint(self) -> ZombieHint {
        let what = match self {
            Self::Take => 74,
            Self::Wash => 75,
            Self::Lift => 76,
            Self::Lay => 77,
            Self::Reward => 78,
        };
        ZombieHint::Lift { cost: 0, what }
    }
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Option<([f32; 3], f32, TabletUse)> {
    let boxes = z.map.second.boxes.as_ref()?;
    let (table, bath) = (boxes.table.first()?.0, boxes.bath.first()?.0);
    let now = z.host.now_ms;
    Some(match bearer(z, id).step {
        Step::None if !z.host.beacons.table.is_empty() => (table, USE_REACH, TabletUse::Take),
        Step::Dirty => (bath, USE_REACH, TabletUse::Wash),
        Step::Blessed => (bath, USE_REACH, TabletUse::Lift),
        Step::Carried => (table, USE_REACH, TabletUse::Lay),
        Step::Ready(since) if now - since > SHOWS_MS => (table, USE_REACH, TabletUse::Reward),
        _ => return None,
    })
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: TabletUse,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    let mut b = bearer(z, id);
    if let Some(body) = b.body.take() {
        crate::creatures::take_away(world, body);
    }
    match what {
        TabletUse::Take => {
            let Some((tablet, body)) = z.host.beacons.table.pop() else {
                return;
            };
            crate::creatures::take_away(world, body);
            play(world, tick, "zmb_squest_oiptablet_pickup", 2046, at);
            b = Bearer {
                id,
                tablet,
                step: Step::Dirty,
                ..b
            };
        }
        TabletUse::Wash => {
            // Once blessed it only wants cleaning.
            let look = if b.blessed { CLEAN } else { MUDDY };
            b.step = if b.blessed {
                Step::Blessed
            } else {
                Step::Washed
            };
            b.body = boxes.bath.get(b.tablet).map(|s| lies(world, look, *s, now));
            play(world, tick, "zmb_squest_oiptablet_bathe", 2046, at);
            if b.blessed {
                play(world, tick, "vox_sam_generic_chastise_8", id.0 as i32, at);
            }
        }
        TabletUse::Lift => {
            b.step = Step::Carried;
            play(world, tick, "zmb_squest_oiptablet_pickup_clean", 2046, at);
        }
        TabletUse::Lay => {
            (b.step, b.blows) = (Step::Laid, 0);
            b.body = boxes
                .table
                .get(b.tablet)
                .map(|s| lies(world, CLEAN, *s, now));
            play(world, tick, "zmb_squest_oiptablet_place_table", 2046, at);
        }
        TabletUse::Reward => {
            b.step = Step::Done;
            b.body = boxes
                .table
                .get(b.tablet)
                .map(|s| lies(world, CLEAN, *s, now));
            z.host.beacons.known = true;
            play(world, tick, "zmb_squest_oiptablet_get_reward", 2046, at);
            gives(world, tick, z, id);
        }
    }
    diag::info!(Sim, "zombies: client {}'s tablet: {:?}", id.0, b.step);
    keeps(z, b);
}

fn gives(world: &mut FrameWorld, tick: Tick, z: &Zombies, id: ClientId) {
    if let Some(weapon) = first_of(world, &[BEACON]) {
        hand_gun(world, tick, id, weapon, z.room(id));
        say(world, tick, id, "get_beacon", 100);
    }
}

/// `id` beat one of the dead to death at `at`.
pub(super) fn beaten(z: &mut Zombies, id: ClientId, at: [f32; 3]) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    let mut b = bearer(z, id);
    let inside = |v: &Option<plan::BoxVolume>| v.as_ref().is_some_and(|v| v.holds(at));
    let counts = match b.step {
        Step::Washed => inside(&boxes.church),
        Step::Laid => inside(&boxes.bunker),
        _ => false,
    };
    if !counts {
        return;
    }
    b.blows += 1;
    diag::info!(Sim, "zombies: a tablet has had {} blows", b.blows);
    if b.blows >= BLOWS {
        b.blows = 0;
        b.step = match b.step {
            Step::Washed => Step::Blessed,
            _ => Step::Ready(z.host.now_ms),
        };
        b.blessed = true;
    }
    keeps(z, b);
}

fn tablets(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, boxes: &Boxes, now: i32) {
    for mut b in z.host.beacons.bearers.clone() {
        let alive = world
            .client_meta(b.id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        if !alive {
            // Lost with them, unless the work was done.
            if !matches!(b.step, Step::None | Step::Done | Step::Ready(_)) {
                if let Some(body) = b.body {
                    crate::creatures::take_away(world, body);
                }
                let spot = boxes.table[b.tablet];
                let body = lies(world, MUDDY, spot, now);
                z.host.beacons.table.push((b.tablet, body));
                z.host.beacons.bearers.retain(|o| o.id != b.id);
            }
            continue;
        }
        let (was, body) = (b.step, b.body);
        // It changes its look where it lies once it has had its blows.
        let muddy = body.is_some_and(|body| {
            let mut all = world.creatures.list.iter();
            all.any(|c| c.view.id == body && c.view.look == MUDDY)
        });
        if was == Step::Blessed && muddy {
            crate::creatures::take_away(world, body.unwrap_or(0));
            b.body = boxes
                .bath
                .get(b.tablet)
                .map(|s| lies(world, CLEAN, *s, now));
            play(
                world,
                tick,
                "zmb_squest_oiptablet_charged",
                2046,
                boxes.bath[0].0,
            );
            announce(world, tick, "mus_side_stinger_6");
        }
        if let Step::Ready(since) = was
            && now == since
        {
            announce(world, tick, "mus_side_stinger_3");
        }
        if was == Step::Carried
            && let Some(ps) = world.player(b.id)
            && ps.ground_entity_num != playerstate_iw4::ENTITYNUM_NONE
            && let Some(mud) = &boxes.mud
            && mud.holds(ps.origin)
            && ps.origin[2] < MUD_UP
            && z.player(b.id).is_some_and(|p| p.deck == 0)
        {
            let at = ps.origin;
            b.step = Step::Dirty;
            play(
                world,
                tick,
                "zmb_squest_oiptablet_dirtied",
                b.id.0 as i32,
                at,
            );
            play(world, tick, "vox_sam_generic_chastise_7", b.id.0 as i32, at);
            diag::info!(Sim, "zombies: a tablet is dirty again at {at:.0?}");
        }
        if b.step != was || b.body != body {
            keeps(z, b);
        }
    }
}

// ---------------------------------------------------------------------------
// The beacons
// ---------------------------------------------------------------------------

/// Where shell `i` of a barrage comes from and goes, seen from the beacon.
fn way(i: usize) -> ([f32; 2], [f32; 2]) {
    let side: [f32; 2] = match i {
        0 => [0.0, 0.0],
        _ => [[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]][(i - 1) % 4],
    };
    (side.map(|s| s * 6_500.0), side.map(|s| s * 72.0))
}

/// How long after the first shell `i` sets out.
fn sets_out_ms(i: usize) -> i32 {
    if i == 0 { 0 } else { 750 + 250 * i as i32 }
}

/// Whether the giants fire on the seal.
pub(super) fn is_answered(z: &Zombies) -> bool {
    let mut all = z.host.beacons.calls.iter();
    all.any(|c| c.answered_ms.is_some() && is_sealed(z, c.at)) || !z.host.beacons.shells.is_empty()
}

fn is_sealed(z: &Zombies, at: [f32; 3]) -> bool {
    z.host
        .beacons
        .seal
        .is_some_and(|s| dist2(s, at) < 160.0 * 160.0)
}

fn beacons(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let out: Vec<(i32, ClientId, [f32; 3])> = world
        .projectile_numbers()
        .into_iter()
        .filter_map(|n| world.projectile_by_number(n))
        .filter(|p| world.weapon_script_name(p.weapon).contains("beacon_zm"))
        .map(|p| (p.entnum, p.owner, p.origin_at(now)))
        .collect();
    // One lies once it has not stirred for a moment.
    let was = std::mem::take(&mut z.host.beacons.thrown);
    let since = |n: i32, at: [f32; 3]| {
        let mut same = was.iter().filter(|w| w.0 == n && dist2(w.1, at) < 1.0);
        same.next().map_or(now, |w| w.2)
    };
    z.host.beacons.thrown = out.iter().map(|o| (o.0, o.2, since(o.0, o.2))).collect();
    let lying: Vec<_> = out
        .iter()
        .copied()
        .filter(|o| now - since(o.0, o.2) >= 200)
        .collect();
    let mut calls = std::mem::take(&mut z.host.beacons.calls);
    calls.retain(|c| out.iter().any(|l| l.0 == c.entnum));
    for (entnum, by, at) in lying {
        if calls.iter().any(|c| c.entnum == entnum) {
            continue;
        }
        diag::info!(Sim, "zombies: a beacon lies at {at:.0?}");
        calls.push(Call {
            entnum,
            by,
            at,
            since_ms: now,
            answered_ms: None,
            fired: 0,
        });
        if let Some(p) = world.projectile_mut_by_number(entnum) {
            p.detonate_at_ms = Some(now + 60_000);
        }
    }
    let glows = now >= z.host.beacons.glows_ms;
    if glows {
        z.host.beacons.glows_ms = now + 1_000;
    }
    let mut over = Vec::new();
    for c in &mut calls {
        if glows {
            effect(world, tick, "maps/zombie_tomb/fx_tomb_beacon_glow", c.at);
        }
        let sealed = is_sealed(z, c.at);
        let giants = robots::walking(world, z);
        if c.answered_ms.is_none()
            && now >= z.host.beacons.busy_ms
            && !giants.is_empty()
            && z.map.zone_at([c.at[0], c.at[1], c.at[2] + 32.0]).is_some()
        {
            c.answered_ms = Some(now);
            z.host.beacons.busy_ms = now + AGAIN_MS;
            for from in giants.iter().take(if sealed { 3 } else { 1 }) {
                let high = [from[0], from[1], from[2] + 1_500.0];
                effect(world, tick, "maps/zombie_tomb/fx_tomb_beacon_launch", high);
                play(world, tick, "zmb_homingbeacon_missile_fire", 2046, high);
            }
            play(world, tick, "zmb_homingbeacon_missiile_alarm", 2046, c.at);
            say(world, tick, c.by, "use_beacon", 100);
            diag::info!(Sim, "zombies: a giant answers the beacon at {:.0?}", c.at);
        }
        let shells = if sealed { 15 } else { 5 };
        if let Some(answered) = c.answered_ms {
            while c.fired < shells && now >= answered + CALL_MS + sets_out_ms(c.fired) {
                let (from, to) = way(c.fired);
                let from = [c.at[0] + from[0], c.at[1] + from[1], c.at[2] + SKY];
                let high = [c.at[0] + to[0], c.at[1] + to[1], c.at[2] + 400.0];
                let low = [high[0], high[1], c.at[2] - 200.0];
                let hit = world.trace_static_world(high, low, [0.0; 3], [0.0; 3], 0x1);
                let down = high[2] + (low[2] - high[2]) * hit.fraction;
                let to = [high[0], high[1], down.min(c.at[2] + 72.0)];
                let body = staffs::stands(world, SHELL, from, 0.0, now);
                z.host.beacons.shells.push(Shell {
                    body,
                    by: c.by,
                    from,
                    to,
                    since_ms: now,
                });
                c.fired += 1;
            }
            if c.fired >= shells && now > answered + CALL_MS + sets_out_ms(shells) + FALL_MS {
                over.push(c.entnum);
            }
        } else if now - c.since_ms > DUD_MS {
            over.push(c.entnum);
        }
    }
    for entnum in &over {
        world.remove_projectile_by_number(*entnum);
    }
    calls.retain(|c| !over.contains(&c.entnum));
    if let Some(c) = calls.first() {
        world.creatures.lure = Some(c.at);
    }
    z.host.beacons.calls = calls;
}

fn shells(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    z.host.beacons.struck.clear();
    let mut all = std::mem::take(&mut z.host.beacons.shells);
    all.retain(|s| {
        let t = (now - s.since_ms) as f32 / FALL_MS as f32;
        if t < 1.0 {
            let at = std::array::from_fn(|i| s.from[i] + (s.to[i] - s.from[i]) * t);
            crate::creatures::moves_to(world, s.body, at);
            return true;
        }
        crate::creatures::take_away(world, s.body);
        effect(world, tick, "maps/zombie_tomb/fx_tomb_beacon_exp", s.to);
        play(world, tick, "zmb_homingbeacon_missile_impact", 2046, s.to);
        play(
            world,
            tick,
            "zmb_homingbeacon_missile_impact_debris",
            2046,
            s.to,
        );
        for (id, at) in crate::creatures::standing(world) {
            let far = dist2(at, s.to).sqrt();
            if far <= REACH {
                let harm = 7_000.0 + 1_000.0 * (1.0 - far / REACH);
                z.host.turned.hits.push((id, s.by, harm as i32));
            }
        }
        z.host.beacons.struck.push(s.to);
        false
    });
    z.host.beacons.shells = all;
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    tablets(world, tick, z, boxes, now);
    for i in 0..z.view.players.len() {
        let id = z.view.players[i].id;
        z.view.players[i].carries = carries(z, id);
    }
    beacons(world, tick, z, now);
    shells(world, tick, z, now);
}

/// Testing: the next step of a tablet.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    let b = bearer(z, id);
    if matches!(b.step, Step::Washed | Step::Laid) {
        let map = Arc::clone(&z.map);
        let inside = map.second.boxes.as_ref().and_then(|boxes| {
            let v = if b.step == Step::Washed {
                &boxes.church
            } else {
                &boxes.bunker
            };
            v.as_ref().and_then(plan::BoxVolume::brush_middle)
        });
        for _ in 0..BLOWS {
            beaten(z, id, inside.unwrap_or_default());
        }
    } else if let Some((_, _, what)) = offers(z, id) {
        use_it(world, tick, z, id, what, now);
    } else if b.step == Step::Done {
        gives(world, tick, z, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shells_fall_around_the_beacon_one_after_another() {
        assert_eq!(way(0), ([0.0; 2], [0.0; 2]));
        assert_eq!(way(1).1, [-72.0, 72.0]);
        assert_eq!(way(5).1, way(1).1);
        assert!((1..15).all(|i| sets_out_ms(i) > sets_out_ms(i - 1)));
    }
}

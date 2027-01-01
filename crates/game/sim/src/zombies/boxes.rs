//! Zombie Blood, which hides whoever drinks it; Origins' soul boxes and its
//! four challenges, with what the reward boxes pay for them; and the One Inch
//! Punch, which is the last of those.

use super::plan::Boxes;
use super::*;

const BLOOD: u8 = 112;
const SOUL_BOX: u8 = 113;
const REWARD_BOX: u8 = 114;
const SCAR: u8 = 115;
const GALIL: u8 = 116;
const BOTTLE: u8 = 117;
const FIST: u8 = 118;
/// A dug-up StG-44.
const STG: u8 = 102;

const BLOOD_MS: i32 = 30_000;
const LIES_MS: i32 = 26_500;
const SOULS: u8 = 30;
const HEADS: i32 = 115;
const ZONES: i32 = 6;
const SPENT: i32 = 30_000;
const OPENS_MS: i32 = 500;
const RISES_MS: i32 = 2_000;
const WAITS_MS: i32 = 10_000;
const UP: f32 = 50.0;
/// A box full of souls shakes, then sinks.
const GOES_MS: i32 = 2_500;
const CARTS_MS: i32 = 30_000;

const PUNCH: i32 = 2_250;
const BETTER_PUNCH: i32 = 11_275;
const PUNCH_NEAR: f32 = 64.0;
const PUNCH_FAR: f32 = 100.0;

/// The four challenges, as the reward boxes name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Dare {
    Heads,
    Zones,
    Spent,
    Boxes,
}

const DARES: [Dare; 4] = [Dare::Boxes, Dare::Heads, Dare::Zones, Dare::Spent];

/// What a better punch takes from the staff one holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fist {
    Plain,
    Better,
    Fire,
    Air,
    Lightning,
    Ice,
}

impl Fist {
    const fn hit(self) -> &'static str {
        match self {
            Self::Plain => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact",
            Self::Better => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact_ug",
            Self::Fire => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact_fire",
            Self::Air => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact_air",
            Self::Lightning => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact_elec",
            Self::Ice => "maps/zombie_tomb/fx_tomb_perk_one_inch_punch_impact_ice",
        }
    }

    const fn sound(self) -> &'static str {
        match self {
            Self::Plain | Self::Better => "wpn_one_inch_punch_npc",
            Self::Fire => "wpn_one_inch_punch_fire_npc",
            Self::Air => "wpn_one_inch_punch_air_npc",
            Self::Lightning => "wpn_one_inch_punch_lightning_npc",
            Self::Ice => "wpn_one_inch_punch_ice_npc",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Deeds {
    id: ClientId,
    heads: i32,
    zones: i32,
    spent: i32,
    /// Which of `Dare` are done and which are paid for.
    done: [bool; 4],
    paid: [bool; 4],
}

impl Deeds {
    fn owed(&self) -> Option<Dare> {
        let waits = |d: &Dare| self.done[*d as usize] && !self.paid[*d as usize];
        DARES.into_iter().find(waits)
    }
}

/// A reward on its way out of a box.
#[derive(Clone, Copy, Debug)]
struct Out {
    which: usize,
    whose: ClientId,
    what: Dare,
    weapon: u32,
    body: Option<u32>,
    since_ms: i32,
}

#[derive(Clone, Copy, Debug)]
struct Filling {
    body: u32,
    souls: u8,
    full_ms: Option<i32>,
    gone: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct BoxHost {
    blood: Vec<(ClientId, i32)>,
    /// Zombie Blood that lies about: its body, where, and until when.
    lies: Vec<(u32, [f32; 3], i32)>,
    filling: Vec<Filling>,
    rewards: Vec<u32>,
    deeds: Vec<Deeds>,
    out: Vec<Out>,
    fists: Vec<(ClientId, Fist)>,
    swings: Vec<ClientId>,
    /// Whom a punch hit this tick.
    punched: Vec<(u32, [f32; 3])>,
    /// Which carts still burn, since when they are being put out, and the
    /// round after which they burn again.
    carts: [bool; 3],
    carts_ms: Option<i32>,
    carts_rest: Option<u16>,
    glows_ms: i32,
    points: Vec<(ClientId, i32)>,
}

pub(super) fn is_hidden(z: &Zombies, id: ClientId) -> bool {
    let mut all = z.host.boxes.blood.iter();
    all.any(|b| b.0 == id && z.host.now_ms < b.1)
}

/// Somebody is hidden so.
pub(super) fn blood_is_on(z: &Zombies) -> bool {
    z.host.boxes.blood.iter().any(|b| z.host.now_ms < b.1)
}

pub(super) fn place_all(world: &mut FrameWorld, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    z.host.boxes = BoxHost::default();
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    // Each stands there as something that can open.
    for soul in &boxes.souls {
        let (at, yaw) = (soul.shown.origin, soul.shown.angles[1]);
        place(world, &soul.shown, sunk(&soul.shown), soul.shown.angles);
        let body = staffs::stands(world, SOUL_BOX, at, yaw, now);
        z.host.boxes.filling.push(Filling {
            body,
            souls: 0,
            full_ms: None,
            gone: false,
        });
    }
    for shown in &boxes.rewards {
        place(world, shown, sunk(shown), shown.angles);
        let body = staffs::stands(world, REWARD_BOX, shown.origin, shown.angles[1], now);
        z.host.boxes.rewards.push(body);
    }
    z.host.boxes.carts = [true; 3];
}

// ---------------------------------------------------------------------------
// Zombie Blood
// ---------------------------------------------------------------------------

pub(super) fn bleeds(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, at: [f32; 3], now: i32) {
    let at = [at[0], at[1], at[2] + 40.0];
    let body = staffs::stands(world, BLOOD, at, 0.0, now);
    z.host.boxes.lies.push((body, at, now + LIES_MS));
    play(world, tick, "zmb_spawn_powerup", 2046, at);
    diag::info!(Sim, "zombies: Zombie Blood lies at {at:.0?}");
}

fn drink(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    z.host.boxes.blood.retain(|b| b.0 != id);
    z.host.boxes.blood.push((id, now + BLOOD_MS));
    announce(world, tick, "vox_zmba_powerup_zombie_blood_0");
    say(world, tick, id, "powerup_zombie_blood", 100);
    let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
    play(world, tick, "zmb_zombieblood_start", id.0 as i32, at);
    diag::info!(Sim, "zombies: client {} has Zombie Blood", id.0);
}

fn blood(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let mut lies = std::mem::take(&mut z.host.boxes.lies);
    let on_foot = world.players_on_foot();
    lies.retain(|(body, at, until)| {
        let near = |o: [f32; 3]| flat(o, *at) < 48.0 && (o[2] + 40.0 - at[2]).abs() < 72.0;
        let taker = on_foot
            .iter()
            .find(|(id, o)| near(*o) && z.player(*id).is_some_and(|p| !p.down));
        if let Some((id, _)) = taker {
            play(world, tick, "zmb_powerup_grabbed", 2046, *at);
            effect(world, tick, "misc/fx_zombie_powerup_grab", *at);
            drink(world, tick, z, *id, now);
        }
        let stays = taker.is_none() && now < *until;
        if !stays {
            crate::creatures::take_away(world, *body);
        }
        stays
    });
    z.host.boxes.lies = lies;
    let mut blood = std::mem::take(&mut z.host.boxes.blood);
    blood.retain(|(id, until)| now < *until && z.player(*id).is_some_and(|p| !p.down));
    for (id, _) in &blood {
        if now % 500 < crate::MATCH_TICK_MS as i32
            && let Some(at) = world.player(*id).map(|ps| ps.origin)
        {
            let eyes = [at[0], at[1], at[2] + 62.0];
            effect(
                world,
                tick,
                "maps/zombie_tomb/fx_tomb_pwr_up_zmb_blood",
                eyes,
            );
        }
    }
    for player in &mut z.view.players {
        let left = blood.iter().find(|b| b.0 == player.id);
        player.blood = left.map_or(0, |b| ((b.1 - now + 999) / 1_000).clamp(1, 30) as u8);
    }
    z.host.boxes.blood = blood;
}

// ---------------------------------------------------------------------------
// The One Inch Punch
// ---------------------------------------------------------------------------

pub(super) fn fist_of(z: &Zombies, id: ClientId) -> Option<Fist> {
    let mut all = z.host.boxes.fists.iter();
    all.find(|f| f.0 == id).map(|f| f.1)
}

/// `id` strikes that way from now on.
pub(super) fn teaches(z: &mut Zombies, id: ClientId, fist: Fist) {
    z.host.boxes.fists.retain(|f| f.0 != id);
    z.host.boxes.fists.push((id, fist));
    diag::info!(Sim, "zombies: client {} punches: {fist:?}", id.0);
}

/// `id` has just swung.
pub(super) fn swings(z: &mut Zombies, id: ClientId) {
    if fist_of(z, id).is_some() {
        z.host.boxes.swings.push(id);
    }
}

/// Whom punches hit this tick, and where they stood.
pub(super) fn punches_of(z: &Zombies) -> Vec<(u32, [f32; 3])> {
    z.host.boxes.punched.clone()
}

pub(super) fn was_punched(z: &Zombies, body: u32) -> bool {
    z.host.boxes.punched.iter().any(|p| p.0 == body)
}

/// Everyone close by feels it, and whoever is ahead a little farther off.
fn punches(world: &mut FrameWorld, tick: Tick, z: &mut Zombies) {
    z.host.boxes.punched.clear();
    for id in std::mem::take(&mut z.host.boxes.swings) {
        let (Some(fist), Some(ps)) = (fist_of(z, id), world.player(id)) else {
            continue;
        };
        let (from, yaw) = (ps.origin, ps.viewangles[1]);
        // A better one is as the staff in hand is.
        let fist = match (fist, staffs::carried(world, id)) {
            (Fist::Better, Some("staff_fire")) => Fist::Fire,
            (Fist::Better, Some("staff_air")) => Fist::Air,
            (Fist::Better, Some("staff_lightning")) => Fist::Lightning,
            (Fist::Better, Some("staff_water")) => Fist::Ice,
            _ => fist,
        };
        let (sin, cos) = yaw.to_radians().sin_cos();
        let mid = [from[0] + cos * 50.0, from[1] + sin * 50.0, from[2] + 45.0];
        effect_facing(world, tick, fist.hit(), mid, [cos, sin, 0.0]);
        play(world, tick, fist.sound(), 2046, from);
        let damage = if fist == Fist::Plain {
            PUNCH
        } else {
            BETTER_PUNCH
        };
        let near = if fist == Fist::Air {
            PUNCH_NEAR * 1.414
        } else {
            PUNCH_NEAR
        };
        for (body, at) in crate::creatures::standing(world) {
            let d = [at[0] - from[0], at[1] - from[1]];
            let far = d[0].hypot(d[1]);
            if (at[2] - from[2]).abs() > 80.0 || far > PUNCH_FAR {
                continue;
            }
            let ahead = (d[0] * cos + d[1] * sin) / far.max(1.0) > 0.82;
            let harm = match (far <= near, ahead) {
                (true, _) => damage,
                (_, true) => damage / 2,
                _ => continue,
            };
            z.host.turned.hits.push((body, id, harm));
            z.host.boxes.punched.push((body, at));
        }
    }
}

// ---------------------------------------------------------------------------
// The challenges
// ---------------------------------------------------------------------------

fn deeds(z: &mut Zombies, id: ClientId) -> &mut Deeds {
    let all = &mut z.host.boxes.deeds;
    let i = all.iter().position(|d| d.id == id).unwrap_or_else(|| {
        all.push(Deeds {
            id,
            ..Deeds::default()
        });
        all.len() - 1
    });
    &mut all[i]
}

/// Killed by a shot to the head.
pub(super) fn headshot(z: &mut Zombies, id: ClientId) {
    if z.map.second.boxes.is_some() {
        deeds(z, id).heads += 1;
    }
}

pub(super) fn captured(z: &mut Zombies, id: ClientId) {
    if z.map.second.boxes.is_some() {
        deeds(z, id).zones += 1;
    }
}

pub(super) fn paid(z: &mut Zombies, id: ClientId, points: i32) {
    if z.map.second.boxes.is_some() {
        deeds(z, id).spent += points;
    }
}

/// Somebody fell: to a soul box, if one is near.
pub(super) fn fell(z: &mut Zombies, at: [f32; 3]) -> Option<[f32; 3]> {
    let map = Arc::clone(&z.map);
    let boxes = map.second.boxes.as_ref()?;
    let near = boxes.souls.iter().position(|s| s.over.holds(at))?;
    let filling = z.host.boxes.filling.get_mut(near)?;
    if filling.souls >= SOULS {
        return None;
    }
    filling.souls += 1;
    diag::info!(Sim, "zombies: box {near} has {} souls", filling.souls);
    Some(boxes.souls[near].shown.origin)
}

/// A giant's foot came down where `under` says.
pub(super) fn trodden(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    under: impl Fn([f32; 3]) -> bool,
    now: i32,
) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    for (filling, soul) in z.host.boxes.filling.iter_mut().zip(&boxes.souls) {
        if (1..SOULS).contains(&filling.souls) && under(soul.shown.origin) {
            filling.souls = 0;
            crate::creatures::does(world, filling.body, CreatureAnim::Drop, now);
            play(
                world,
                tick,
                "zmb_footprintbox_close",
                2046,
                soul.shown.origin,
            );
            diag::info!(Sim, "zombies: a box is trodden empty");
        }
    }
}

fn souls(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, boxes: &Boxes, now: i32) {
    let glows = now >= z.host.boxes.glows_ms;
    if glows {
        z.host.boxes.glows_ms = now + 1_000;
    }
    for (i, soul) in boxes.souls.iter().enumerate() {
        let (at, yaw) = (soul.shown.origin, soul.shown.angles[1]);
        let Some(mut f) = z.host.boxes.filling.get(i).copied().filter(|f| !f.gone) else {
            continue;
        };
        let open = world
            .creatures
            .list
            .iter()
            .any(|c| c.view.id == f.body && c.view.anim == CreatureAnim::Rise);
        if f.souls > 0 && !open && f.full_ms.is_none() {
            crate::creatures::does(world, f.body, CreatureAnim::Rise, now);
            play(world, tick, "zmb_footprintbox_open", 2046, at);
        }
        if f.souls > 0 && f.full_ms.is_none() && glows {
            let glow = "maps/zombie_tomb/fx_tomb_challenge_fire";
            effect(world, tick, glow, [at[0], at[1], at[2] + 20.0]);
        }
        if f.souls >= SOULS && f.full_ms.is_none() {
            f.full_ms = Some(now);
            crate::creatures::does(world, f.body, CreatureAnim::Drop, now);
            play(world, tick, "zmb_footprintbox_close", 2046, at);
        }
        if let Some(since) = f.full_ms {
            let t = (now - since - 1_000) as f32 / 1_000.0;
            let up = if t < 1.0 {
                t.max(0.0) * 30.0
            } else {
                30.0 - (t - 1.0) * 60.0
            };
            crate::creatures::moves_to(world, f.body, [at[0], at[1], at[2] + up]);
            let shakes = (now as f32 / 45.0).sin() * 8.0;
            let to = (yaw + if t > 0.2 { shakes } else { 0.0 }).to_radians();
            let ahead = [at[0] + to.cos() * 100.0, at[1] + to.sin() * 100.0, at[2]];
            crate::creatures::faces(world, f.body, ahead);
            if now - since > GOES_MS {
                f.gone = true;
                crate::creatures::take_away(world, f.body);
                effect(world, tick, "maps/zombie_tomb/fx_tomb_robot_dust", at);
                play(world, tick, "zmb_footprintbox_disappear", 2046, at);
                let left = z.host.boxes.filling.iter().filter(|f| !f.gone).count() - 1;
                diag::info!(Sim, "zombies: box {i} is full, {left} left");
                if left == 0 {
                    for p in 0..z.view.players.len() {
                        let id = z.view.players[p].id;
                        deeds(z, id).done[Dare::Boxes as usize] = true;
                        play(world, tick, "evt_medal_acquired", id.0 as i32, at);
                    }
                }
            }
        }
        z.host.boxes.filling[i] = f;
    }
}

// ---------------------------------------------------------------------------
// The reward boxes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BoxUse {
    /// Nothing for them yet: how they stand.
    Look,
    Open(usize),
    Grab(usize),
}

pub(super) fn offers(z: &Zombies, id: ClientId) -> Vec<([f32; 3], f32, BoxUse)> {
    let Some(boxes) = &z.map.second.boxes else {
        return Vec::new();
    };
    let host = &z.host.boxes;
    let owed = host.deeds.iter().any(|d| d.id == id && d.owed().is_some());
    let mut all = Vec::new();
    for (i, shown) in boxes.rewards.iter().enumerate() {
        let what = match host.out.iter().find(|o| o.which == i) {
            Some(o) if o.whose == id && z.host.now_ms - o.since_ms > OPENS_MS + RISES_MS => {
                BoxUse::Grab(i)
            }
            Some(_) => continue,
            None if owed => BoxUse::Open(i),
            None => BoxUse::Look,
        };
        let at = shown.origin;
        all.push(([at[0], at[1], at[2] + 20.0], USE_REACH + 10.0, what));
    }
    all
}

pub(super) fn hint(z: &Zombies, id: ClientId, what: BoxUse) -> ZombieHint {
    let (cost, what) = match what {
        BoxUse::Open(_) => (0, 67),
        BoxUse::Grab(_) => (0, 68),
        BoxUse::Look => {
            let mut all = z.host.boxes.deeds.iter();
            let mine = all.find(|d| d.id == id).copied().unwrap_or_default();
            let gone = z.host.boxes.filling.iter().filter(|f| f.gone).count() as i32;
            // One after another, those not done yet.
            let left: Vec<(i32, u8)> = [
                (mine.heads, 69, Dare::Heads),
                (mine.zones, 70, Dare::Zones),
                (mine.spent, 71, Dare::Spent),
                (gone, 72, Dare::Boxes),
            ]
            .into_iter()
            .filter(|(.., dare)| !mine.done[*dare as usize])
            .map(|(n, hint, _)| (n, hint))
            .collect();
            let turn = (z.host.now_ms / 2_500) as usize;
            left.get(turn % left.len().max(1))
                .copied()
                .unwrap_or((0, 73))
        }
    };
    ZombieHint::Lift { cost, what }
}

pub(super) fn use_it(
    world: &mut FrameWorld,
    tick: Tick,
    z: &mut Zombies,
    id: ClientId,
    what: BoxUse,
    now: i32,
) {
    match what {
        BoxUse::Look => {}
        BoxUse::Open(i) => {
            let Some(owed) = deeds(z, id).owed() else {
                return;
            };
            let guns = ["scar_upgraded_zm", "galil_upgraded_zm", "mp44_upgraded_zm"];
            let gun = world.combat_rng_mut().next_index(guns.len());
            z.host.boxes.out.push(Out {
                which: i,
                whose: id,
                what: owed,
                weapon: first_of(world, &[guns[gun]]).unwrap_or(0),
                body: None,
                since_ms: now,
            });
            let Some(body) = z.host.boxes.rewards.get(i).copied() else {
                return;
            };
            crate::creatures::does(world, body, CreatureAnim::Rise, now);
            if let Some(boxes) = &z.map.second.boxes {
                let at = boxes.rewards[i].origin;
                play(world, tick, "zmb_footprintbox_open", 2046, at);
            }
        }
        BoxUse::Grab(i) => {
            let Some(o) = z
                .host
                .boxes
                .out
                .iter()
                .position(|o| o.which == i && o.whose == id)
            else {
                return;
            };
            let out = z.host.boxes.out.remove(o);
            deeds(z, id).paid[out.what as usize] = true;
            let at = world.player(id).map_or([0.0; 3], |ps| ps.origin);
            play(world, tick, "zmb_powerup_grabbed", 2046, at);
            match out.what {
                Dare::Heads if out.weapon == 0 => {}
                Dare::Heads => {
                    hand_gun(world, tick, id, out.weapon, z.room(id));
                }
                Dare::Zones => {
                    announce(world, tick, "zmb_vox_ann_maxammo");
                    for id in world.client_ids_sorted() {
                        fill_ammo(world, id, None);
                    }
                }
                Dare::Spent => {
                    if let Some(player) = z.player_mut(id) {
                        player.perks |= ZombiePerk::DoubleTap.bit();
                    }
                }
                Dare::Boxes => {
                    teaches(z, id, Fist::Plain);
                    say(world, tick, id, "perk_one_inch", 100);
                }
            }
            diag::info!(Sim, "zombies: client {} is paid for {:?}", id.0, out.what);
            shuts(world, tick, z, out, now);
        }
    }
}

fn shuts(world: &mut FrameWorld, tick: Tick, z: &Zombies, out: Out, now: i32) {
    if let Some(body) = out.body {
        crate::creatures::take_away(world, body);
    }
    if let Some(body) = z.host.boxes.rewards.get(out.which) {
        crate::creatures::does(world, *body, CreatureAnim::Drop, now);
    }
    if let Some(boxes) = &z.map.second.boxes {
        let at = boxes.rewards[out.which].origin;
        play(world, tick, "zmb_footprintbox_close", 2046, at);
    }
}

fn pays(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, boxes: &Boxes, now: i32) {
    let mut all = std::mem::take(&mut z.host.boxes.out);
    all.retain_mut(|o| {
        let shown = &boxes.rewards[o.which];
        let (at, yaw) = (shown.origin, shown.angles[1]);
        let age = now - o.since_ms - OPENS_MS;
        if age >= 0 && o.body.is_none() {
            let name = world.weapon_script_name(o.weapon);
            let look = match o.what {
                Dare::Heads if name.starts_with("scar") => SCAR,
                Dare::Heads if name.starts_with("galil") => GALIL,
                Dare::Heads => STG,
                Dare::Zones => PowerUp::MaxAmmo as u8,
                Dare::Spent => BOTTLE,
                Dare::Boxes => FIST,
            };
            o.body = Some(staffs::stands(world, look, at, yaw + 180.0, now));
            play(world, tick, "zmb_spawn_powerup", 2046, at);
        }
        if let Some(body) = o.body {
            let up = match age {
                _ if age < RISES_MS => age as f32 / RISES_MS as f32,
                _ if age < RISES_MS * 2 => 1.0,
                _ => 1.0 - (age - RISES_MS * 2) as f32 / WAITS_MS as f32,
            };
            let up = at[2] + 10.0 + UP * up.clamp(0.0, 1.0);
            crate::creatures::moves_to(world, body, [at[0], at[1], up]);
        }
        let stays = age < RISES_MS + WAITS_MS && z.player(o.whose).is_some();
        if !stays {
            shuts(world, tick, z, *o, now);
        }
        stays
    });
    z.host.boxes.out = all;
}

/// The ice staff puts a burning cart out; all three within half a minute
/// bring Zombie Blood.
pub(super) fn doused(z: &mut Zombies, at: [f32; 3]) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    let host = &mut z.host.boxes;
    for (i, cart) in boxes.carts.iter().enumerate().take(3) {
        if host.carts[i] && host.carts_rest.is_none() && dist2(*cart, at) < 130.0 * 130.0 {
            host.carts[i] = false;
            host.carts_ms.get_or_insert(z.host.now_ms);
            diag::info!(Sim, "zombies: cart {i} is out");
        }
    }
}

fn carts(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, boxes: &Boxes, now: i32) {
    if let Some(since) = z.host.boxes.carts_ms {
        if z.host.boxes.carts == [false; 3] {
            z.host.boxes.carts_ms = None;
            z.host.boxes.carts_rest = Some(z.view.round);
            announce(world, tick, "mus_side_stinger_1");
            bleeds(world, tick, z, boxes.prize, now);
        } else if now - since > CARTS_MS {
            (z.host.boxes.carts_ms, z.host.boxes.carts) = (None, [true; 3]);
        }
    }
    let rested = z.host.boxes.carts_rest.is_some_and(|r| z.view.round > r);
    if rested && !weather::rains(z) {
        (z.host.boxes.carts_rest, z.host.boxes.carts) = (None, [true; 3]);
    }
    if now % 2_000 < crate::MATCH_TICK_MS as i32 {
        for (cart, _) in boxes.carts.iter().zip(z.host.boxes.carts).filter(|c| c.1) {
            effect(world, tick, "maps/zombie_tomb/fx_tomb_ee_fire_wagon", *cart);
        }
    }
}

pub(super) fn advance(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, now: i32) {
    let map = Arc::clone(&z.map);
    let Some(boxes) = &map.second.boxes else {
        return;
    };
    blood(world, tick, z, now);
    souls(world, tick, z, boxes, now);
    pays(world, tick, z, boxes, now);
    carts(world, tick, z, boxes, now);
    punches(world, tick, z);
    // What they have less than before they have spent.
    for i in 0..z.view.players.len() {
        let (id, points) = (z.view.players[i].id, z.view.players[i].points);
        let was = z.host.boxes.points.iter().position(|p| p.0 == id);
        match was {
            Some(w) => {
                let less = z.host.boxes.points[w].1 - points;
                z.host.boxes.points[w].1 = points;
                if less > 0 && !z.view.players[i].down {
                    paid(z, id, less);
                }
            }
            None => z.host.boxes.points.push((id, points)),
        }
        // Dying loses the punch, and it can be had again.
        let alive = world
            .client_meta(id)
            .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive);
        if !alive && fist_of(z, id).is_some() {
            z.host.boxes.fists.retain(|f| f.0 != id);
            deeds(z, id).paid[Dare::Boxes as usize] = false;
        }
        let d = deeds(z, id);
        let goals = [
            (d.heads >= HEADS, Dare::Heads),
            (d.zones >= ZONES, Dare::Zones),
            (d.spent >= SPENT, Dare::Spent),
        ];
        let mut fresh = false;
        for (_, dare) in goals.into_iter().filter(|g| g.0) {
            fresh |= !std::mem::replace(&mut d.done[dare as usize], true);
        }
        if fresh && let Some(at) = world.player(id).map(|ps| ps.origin) {
            play(world, tick, "evt_medal_acquired", id.0 as i32, at);
            diag::info!(Sim, "zombies: client {} has met a challenge", id.0);
        }
    }
}

/// Testing: blood first, then every box but a soul short, then all
/// challenges met.
pub(super) fn hurry(world: &mut FrameWorld, tick: Tick, z: &mut Zombies, id: ClientId, now: i32) {
    if !is_hidden(z, id) {
        drink(world, tick, z, id, now);
        return;
    }
    if z.host.boxes.filling.iter().any(|f| f.souls < SOULS) {
        for f in &mut z.host.boxes.filling {
            f.souls = if f.souls + 1 == SOULS {
                SOULS
            } else {
                f.souls.max(SOULS - 1)
            };
        }
        return;
    }
    let d = deeds(z, id);
    (d.heads, d.zones, d.spent) = (HEADS, ZONES, SPENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_owed_is_paid_once_and_the_boxes_first() {
        let mut d = Deeds::default();
        assert_eq!(d.owed(), None);
        d.done = [true; 4];
        assert_eq!(d.owed(), Some(Dare::Boxes));
        d.paid[Dare::Boxes as usize] = true;
        assert_eq!(d.owed(), Some(Dare::Heads));
        d.paid = [true; 4];
        assert_eq!(d.owed(), None);
    }
}

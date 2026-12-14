//! Minecraft Zombies: Call of Duty zombies rounds in the Minecraft world.
//! The night stops at midnight, each round sends a wave of monsters out of
//! the dark around the player (more, and of more kinds, each round; every
//! fifth round is spiders only), kills earn points, and the points buy from
//! the Mystery Box and the Pack-a-Punch (`mczombies box`, `mczombies pap`,
//! handled by the console). Also the `mc` commands: `mc time`, `mc summon`
//! and `mc seed`.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};

use minecraft_terrain::day_cycle::DayCycle;
use minecraft_terrain::scene::HandcraftedScene;
use minecraftoss_core::block::BlockRegistry;

/// The rounds are on.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ROUND: AtomicU32 = AtomicU32::new(0);
static POINTS: AtomicI64 = AtomicI64::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);
/// Commands for the world to run on its next frame.
static REQUESTS: Mutex<Vec<Request>> = Mutex::new(Vec::new());
/// The seed of the world now loaded.
static SEED: AtomicI64 = AtomicI64::new(0);
static WORLD: AtomicBool = AtomicBool::new(false);

/// Points: a kill, and what starts a game.
pub const KILL_POINTS: i64 = 100;
pub const START_POINTS: i64 = 500;

#[derive(Clone, Debug)]
pub enum Request {
    Start,
    Stop,
    Time(f64),
    Summon { kind: String, count: u32 },
}

pub fn request(request: Request) {
    if let Ok(mut queue) = REQUESTS.lock() {
        queue.push(request);
    }
}

/// What the HUD shows: the round, points and monsters left, while on.
pub fn hud() -> Option<(u32, i64, u32)> {
    ACTIVE.load(Ordering::Relaxed).then(|| {
        (ROUND.load(Ordering::Relaxed), POINTS.load(Ordering::Relaxed), LEFT.load(Ordering::Relaxed))
    })
}

/// The Minecraft world is loaded, and its seed.
pub fn world_seed() -> Option<i64> {
    WORLD.load(Ordering::Relaxed).then(|| SEED.load(Ordering::Relaxed))
}

/// Spends points if there are enough.
pub fn spend(cost: i64) -> bool {
    POINTS
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |p| (p >= cost).then_some(p - cost))
        .is_ok()
}

pub(crate) fn world_loaded(seed: Option<i64>) {
    WORLD.store(seed.is_some(), Ordering::Relaxed);
    SEED.store(seed.unwrap_or(0), Ordering::Relaxed);
    if seed.is_none() {
        ACTIVE.store(false, Ordering::Relaxed);
    }
}

/// Monsters in a round: 6, then three more each round, up to 60.
fn wave_size(round: u32) -> u32 {
    (3 + round * 3).min(60)
}

fn wave_kind(round: u32, n: u32, roll: u32) -> &'static str {
    if round % 5 == 0 {
        return "minecraft:spider";
    }
    match (round, roll % 10) {
        (r, 0..=1) if r >= 3 => "minecraft:skeleton",
        (r, 2) if r >= 4 => "minecraft:creeper",
        (r, 3) if r >= 6 && n % 2 == 0 => "minecraft:spider",
        (r, 4) if r >= 8 => "minecraft:witch",
        _ => "minecraft:zombie",
    }
}

#[derive(Default)]
pub(crate) struct Zombies {
    /// Monsters of this round still to come out.
    to_spawn: u32,
    /// Monsters alive near the player last frame.
    alive: u32,
    /// Kills this round, against the monsters it sends.
    round_kills: u32,
    round_size: u32,
    /// Seconds to the next spawn, and of the break between rounds.
    spawn_clock: f64,
    intermission: f64,
    rng: u32,
}

impl Zombies {
    fn roll(&mut self) -> u32 {
        let mut x = if self.rng == 0 { 0x9e37_79b9 } else { self.rng };
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// Where a monster comes out: open ground 14 to 26 blocks from the
    /// player, standing on something solid.
    fn spawn_point(&mut self, scene: &HandcraftedScene, blocks: &BlockRegistry, feet: [f64; 3]) -> Option<[f64; 3]> {
        let solid = |pos: (i32, i32, i32)| {
            scene.state_at(pos).is_some_and(|state| !blocks.collision_boxes(state).is_empty())
        };
        for _ in 0..12 {
            let angle = (self.roll() % 3600) as f64 / 3600.0 * std::f64::consts::TAU;
            let dist = 14.0 + (self.roll() % 1200) as f64 / 100.0;
            let x = (feet[0] + angle.cos() * dist).floor() as i32;
            let z = (feet[2] + angle.sin() * dist).floor() as i32;
            let top = feet[1].floor() as i32 + 12;
            for y in (top - 28..top).rev() {
                if solid((x, y, z)) && !solid((x, y + 1, z)) && !solid((x, y + 2, z)) {
                    return Some([x as f64 + 0.5, (y + 1) as f64, z as f64 + 0.5]);
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn drive(
        &mut self,
        dt: f64,
        day: &mut DayCycle,
        entities: &mut crate::minecraft_entities::Entities,
        scene: &HandcraftedScene,
        blocks: &BlockRegistry,
        feet: [f64; 3],
        alive_player: bool,
    ) {
        let requests: Vec<Request> = REQUESTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        for request in requests {
            match request {
                Request::Start => {
                    ACTIVE.store(true, Ordering::Relaxed);
                    ROUND.store(0, Ordering::Relaxed);
                    POINTS.store(START_POINTS, Ordering::Relaxed);
                    *self = Self { rng: self.rng ^ (feet[0].to_bits() as u32) | 1, intermission: 3.0, ..Self::default() };
                    day.set(18000.0);
                    day.paused = true;
                    diag::info!(World, "Minecraft Zombies: on");
                }
                Request::Stop => {
                    ACTIVE.store(false, Ordering::Relaxed);
                    day.paused = false;
                    diag::info!(World, "Minecraft Zombies: off");
                }
                Request::Time(ticks) => day.set(ticks),
                Request::Summon { kind, count } => {
                    for _ in 0..count.clamp(1, 50) {
                        if let Some(at) = self.spawn_point(scene, blocks, feet) {
                            entities.summon(&kind, at);
                        }
                    }
                }
            }
        }
        if !ACTIVE.load(Ordering::Relaxed) {
            return;
        }
        let alive = entities.hostiles_near(feet, 72.0) as u32;
        // A monster gone since last frame was killed (or wandered off).
        if alive < self.alive {
            let killed = self.alive - alive;
            POINTS.fetch_add(i64::from(killed) * KILL_POINTS, Ordering::Relaxed);
            self.round_kills += killed;
        }
        self.alive = alive;
        let left = self.round_size.saturating_sub(self.round_kills);
        LEFT.store(left, Ordering::Relaxed);
        if !alive_player {
            return;
        }
        let round = ROUND.load(Ordering::Relaxed);
        // The round is over when as many monsters died as it sent (the
        // world's own night mobs count too), or nothing is left near.
        if self.to_spawn == 0 && (left == 0 || alive == 0) {
            self.intermission -= dt;
            if self.intermission <= 0.0 {
                let next = round + 1;
                ROUND.store(next, Ordering::Relaxed);
                self.to_spawn = wave_size(next);
                self.round_size = self.to_spawn;
                self.round_kills = 0;
                self.intermission = 10.0;
                diag::info!(World, "Minecraft Zombies: round {next}, {} monsters", self.to_spawn);
            }
            return;
        }
        // Up to 24 at once, one every second or so (faster in later rounds).
        self.spawn_clock -= dt;
        if self.to_spawn > 0 && alive < 24 && self.spawn_clock <= 0.0 {
            self.spawn_clock = (1.6 - f64::from(round) * 0.08).max(0.35);
            let n = self.to_spawn;
            let roll = self.roll();
            if let Some(at) = self.spawn_point(scene, blocks, feet) {
                entities.summon(wave_kind(round, n, roll), at);
                self.to_spawn -= 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn waves_grow_and_hound_rounds_are_spiders() {
        assert_eq!(super::wave_size(1), 6);
        assert!(super::wave_size(10) > super::wave_size(5));
        assert_eq!(super::wave_size(40), 60);
        assert_eq!(super::wave_kind(5, 3, 7), "minecraft:spider");
        assert_eq!(super::wave_kind(1, 3, 0), "minecraft:zombie");
    }
}

//! Things that move and fight on their own but are not players: the Attack
//! Dogs, the RC-XD, the Hunter Killer drone and the zombies. The host runs
//! them; everyone draws them from the snapshot.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;

use gamemode_iw4::killstreaks;

use crate::damage::ExplosionBlast;
use crate::frame::FrameWorld;
use crate::killstreaks::{model_id, remove_model};
use crate::match_state::{ClientLifecycle, RemoteMissile};
use crate::world::{ClientId, Tick};
use crate::zombie_clips::Clip;
use crate::zombies_map::Hit;

pub const CREATURE_MODEL_KIND: u32 = 6;
/// `Creature::owner` of one nobody called in.
pub const NO_OWNER: ClientId = ClientId(u32::MAX);

pub(crate) const SOLID: u32 = gamemode_iw4::G_CAN_DAMAGE_CONTENTS_MASK;
const GRAVITY: f32 = 800.0;
/// How long a body lies before it is taken away.
const CORPSE_MS: i32 = 4_000;
/// How often a creature looks for the best target.
const THINK_MS: i32 = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CreatureKind {
    #[default]
    Dog,
    RcXd,
    HunterKiller,
    Zombie,
    HellHound,
    /// A Zombies power-up, floating where its zombie fell.
    PowerUp,
    /// Black Ops' Nova crawler.
    Crawler,
    /// Shangri-La's burning zombie, and the one that screams.
    Burner,
    Shrieker,
    /// Moon's astronaut.
    Astronaut,
    /// Call of the Dead's, whom shooting only angers.
    Director,
    /// A zombie the V-R11 made a man again, running for his life.
    Turned,
    /// One the Baby Maker shrank.
    Small,
    Monkey,
    /// Five's, who is after everyone's gun.
    Thief,
    /// Black Ops 2's: Mob of the Dead's warden, Die Rise's jumping jacks,
    /// TranZit's denizens and the man of lightning over it, the ghosts of
    /// Buried's mansion, Origins' machine, and Buried's giant.
    Brutus,
    Leaper,
    Screecher,
    Avogadro,
    Ghost,
    Panzer,
    Sloth,
}

impl CreatureKind {
    pub const fn wire_tag(self) -> u8 {
        match self {
            Self::Dog => 0,
            Self::RcXd => 1,
            Self::HunterKiller => 2,
            Self::Zombie => 3,
            Self::HellHound => 4,
            Self::PowerUp => 5,
            Self::Crawler => 6,
            Self::Burner => 7,
            Self::Shrieker => 8,
            Self::Astronaut => 9,
            Self::Director => 10,
            Self::Turned => 11,
            Self::Small => 12,
            Self::Monkey => 13,
            Self::Thief => 14,
            Self::Brutus => 15,
            Self::Leaper => 16,
            Self::Screecher => 17,
            Self::Avogadro => 18,
            Self::Ghost => 19,
            Self::Panzer => 20,
            Self::Sloth => 21,
        }
    }

    pub const fn from_wire_tag(tag: u8) -> Self {
        match tag {
            1 => Self::RcXd,
            2 => Self::HunterKiller,
            3 => Self::Zombie,
            4 => Self::HellHound,
            5 => Self::PowerUp,
            6 => Self::Crawler,
            7 => Self::Burner,
            8 => Self::Shrieker,
            9 => Self::Astronaut,
            10 => Self::Director,
            11 => Self::Turned,
            12 => Self::Small,
            13 => Self::Monkey,
            14 => Self::Thief,
            15 => Self::Brutus,
            16 => Self::Leaper,
            17 => Self::Screecher,
            18 => Self::Avogadro,
            19 => Self::Ghost,
            20 => Self::Panzer,
            21 => Self::Sloth,
            _ => Self::Dog,
        }
    }

    /// Half width and height of what a bullet hits.
    const fn hull(self) -> (f32, f32) {
        match self {
            Self::Dog | Self::HellHound => (20.0, 40.0),
            Self::RcXd => (14.0, 16.0),
            Self::HunterKiller => (18.0, 18.0),
            Self::Zombie | Self::Burner | Self::Shrieker | Self::Astronaut | Self::Turned | Self::Thief => (15.0, 70.0),
            Self::Director => (18.0, 76.0),
            Self::Brutus => (20.0, 84.0),
            Self::Panzer => (26.0, 104.0),
            Self::Sloth => (24.0, 92.0),
            Self::Avogadro | Self::Ghost => (15.0, 72.0),
            Self::Leaper => (18.0, 44.0),
            Self::Screecher => (12.0, 30.0),
            Self::Small => (12.0, 22.0),
            Self::Monkey => (16.0, 44.0),
            Self::Crawler => (18.0, 36.0),
            Self::PowerUp => (0.0, 0.0),
        }
    }

    /// Reach of a bite or a swing, how long after it starts it lands, and
    /// how long the whole of it takes.
    const fn attack(self) -> (f32, i32, i32) {
        match self {
            Self::Zombie | Self::Shrieker => (60.0, 550, 1_300),
            // One only ever blows up; the other holds on.
            Self::Burner | Self::Astronaut | Self::Turned | Self::Thief => (0.0, 0, 0),
            Self::Director => (90.0, 550, 1_300),
            Self::Brutus | Self::Panzer => (90.0, 400, 1_000),
            Self::Leaper => (80.0, 433, 1_167),
            Self::Avogadro | Self::Ghost => (60.0, 600, 1_333),
            // One rides on heads, the other only does as he is asked.
            Self::Screecher | Self::Sloth => (0.0, 0, 0),
            Self::Small => (40.0, 550, 1_300),
            _ => (72.0, 300, 900),
        }
    }

    pub const fn walks(self) -> bool {
        matches!(self, Self::Dog | Self::HellHound | Self::Crawler | Self::Monkey | Self::Leaper | Self::Screecher) || self.upright()
    }

    /// The zombies on two legs.
    pub const fn upright(self) -> bool {
        matches!(
            self,
            Self::Zombie
                | Self::Burner
                | Self::Shrieker
                | Self::Astronaut
                | Self::Director
                | Self::Turned
                | Self::Small
                | Self::Thief
        ) || self.boss()
    }

    /// Black Ops 2's, who each have their own way of being beaten.
    pub const fn boss(self) -> bool {
        matches!(self, Self::Brutus | Self::Avogadro | Self::Ghost | Self::Panzer | Self::Sloth)
    }

    /// Falls to what fells any zombie at once.
    pub(crate) const fn mortal(self) -> bool {
        !matches!(self, Self::Director) && !self.boss()
    }
}

/// What a creature is doing, for the client to animate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CreatureAnim {
    #[default]
    Idle,
    Walk,
    Run,
    Sprint,
    Attack,
    Death,
    /// Coming up out of the ground.
    Rise,
    /// Tearing a board off a window.
    Tear,
    /// Over a window sill.
    Climb,
    /// A swing on the run.
    RunAttack,
    /// Down from a ledge.
    Drop,
    /// An arm through the boards of a window.
    Reach,
    /// Over a window sill at a run, and at a sprint.
    Vault,
    Leap,
    /// Walking, running and sprinting where things weigh little.
    LightWalk,
    LightRun,
    LightSprint,
    /// The director: a blow to the ground, reeling, under the water, and
    /// coming to himself.
    Slam,
    Stumble,
    Sink,
    Calm,
    /// Down the ice of Call of the Dead's cave.
    Skid,
}

impl CreatureAnim {
    /// Whether it repeats until something else happens.
    pub const fn goes_on(self) -> bool {
        matches!(
            self,
            Self::Idle
                | Self::Walk
                | Self::Run
                | Self::Sprint
                | Self::LightWalk
                | Self::LightRun
                | Self::LightSprint
                | Self::Skid
        )
    }

    pub const fn wire_tag(self) -> u8 {
        self as u8
    }

    pub const fn from_wire_tag(tag: u8) -> Self {
        match tag {
            1 => Self::Walk,
            2 => Self::Run,
            3 => Self::Sprint,
            4 => Self::Attack,
            5 => Self::Death,
            6 => Self::Rise,
            7 => Self::Tear,
            8 => Self::Climb,
            9 => Self::RunAttack,
            10 => Self::Drop,
            11 => Self::Reach,
            12 => Self::Vault,
            13 => Self::Leap,
            14 => Self::LightWalk,
            15 => Self::LightRun,
            16 => Self::LightSprint,
            17 => Self::Slam,
            18 => Self::Stumble,
            19 => Self::Sink,
            20 => Self::Calm,
            21 => Self::Skid,
            _ => Self::Idle,
        }
    }
}

/// A creature as everyone sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Creature {
    pub id: u32,
    pub kind: CreatureKind,
    pub owner: ClientId,
    pub team: i32,
    pub origin: [f32; 3],
    /// Pitch and yaw.
    pub angles: [f32; 2],
    pub anim: CreatureAnim,
    /// Goes up when `anim` starts over (a second bite).
    pub anim_seq: u8,
    /// Which of the kind's bodies and clips it wears.
    pub look: u8,
    /// Current runs through it (the director's club).
    pub wired: bool,
}

/// How far apart a player and one of the dead stand when they touch.
const TOUCH: f32 = 30.0;

impl Creature {
    /// Whether players bump into it.
    pub(crate) fn solid(&self) -> bool {
        self.owner == NO_OWNER
            && self.kind.walks()
            && !matches!(self.kind, CreatureKind::Small | CreatureKind::Turned)
            && !matches!(self.anim, CreatureAnim::Rise | CreatureAnim::Drop | CreatureAnim::Death)
    }
}

/// The host's side of one.
#[derive(Clone, Debug, Default)]
pub(crate) struct CreatureBody {
    pub view: Creature,
    pub health: i32,
    pub speed: f32,
    pub damage: i32,
    pub fall_speed: f32,
    pub target: Option<ClientId>,
    pub think_at_ms: i32,
    pub node: Option<u16>,
    /// The bite or swing under way: when it lands and when it ends.
    pub strike_ms: Option<i32>,
    /// The same clip's second one.
    pub strike_again_ms: Option<i32>,
    /// How fast the swing carries it on.
    pub lunge: f32,
    /// How it gets about (Black Ops' rules).
    pub gait: CreatureAnim,
    pub busy_until_ms: i32,
    pub expires_at_ms: i32,
    /// When it is taken away, once dead.
    pub gone_at_ms: Option<i32>,
    pub velocity: [f32; 3],
    pub started_ms: i32,
    /// How often in a row it could not get anywhere.
    pub stuck: u8,
    /// Nowhere it stands leads to anyone.
    pub lost: bool,
    pub climb: Option<Climb>,
    /// On its way there and after nobody.
    pub heads_for: Option<[f32; 3]>,
    /// A power-up behind bars.
    pub shut_in: bool,
}

/// On its way over a window sill.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Climb {
    pub(crate) from: [f32; 3],
    pub(crate) to: [f32; 3],
    start_ms: i32,
    lasts_ms: i32,
    drops: bool,
}

impl Creatures {
    /// The clip of this match's game for `anim`.
    pub fn clip(&self, kind: CreatureKind, anim: CreatureAnim, look: u8, seq: u8) -> Option<&'static Clip> {
        let pick = if self.black_ops_2 { crate::zombie_clips::clip_2 } else { crate::zombie_clips::clip };
        pick(kind, anim, look, seq)
    }
}

impl Climb {
    /// Still in the window.
    pub(crate) fn under_way(&self, now: i32) -> bool {
        (now - self.start_ms) * 5 < self.lasts_ms * 3
    }
}

/// How long a climb takes.
const CLIMB_MS: i32 = 1_400;

impl CreatureBody {
    /// The clip it plays now, where the host goes by its timing.
    pub fn clip(&self, world: &FrameWorld) -> Option<&'static Clip> {
        let v = self.view;
        world.creatures.black_ops.then(|| world.creatures.clip(v.kind, v.anim, v.look, v.anim_seq))?
    }

    /// Lets itself down to `floor` from where it is.
    pub fn fall_to(&mut self, floor: [f32; 3], now: i32) {
        self.view.anim = CreatureAnim::Drop;
        self.climb = Some(Climb { from: self.view.origin, to: floor, start_ms: now, lasts_ms: 1_500, drops: true });
    }

    /// Hits and ends when `clip` does.
    pub fn swing(&mut self, clip: &Clip, now: i32) {
        self.strike_ms = Some(now + clip.hits[0]);
        self.strike_again_ms = (clip.hits[1] > 0).then_some(now + clip.hits[1]);
        self.busy_until_ms = now + clip.ms;
        self.lunge = clip.speed;
    }

    pub fn alive(&self) -> bool {
        self.gone_at_ms.is_none()
    }

    pub fn play(&mut self, anim: CreatureAnim) {
        if self.view.anim != anim {
            self.view.anim = anim;
            self.view.anim_seq = self.view.anim_seq.wrapping_add(1);
        }
    }
}

/// The bots' walkable map, for creatures to find their way over.
#[derive(Debug, Default)]
pub struct CreatureNav {
    /// Which map it is of (the bots' own key).
    digest: u64,
    pub nodes: Vec<[f32; 3]>,
    /// For each node, the nodes one can come from, and at what cost.
    incoming: Vec<Vec<(u16, f32)>>,
    /// Climbs through windows: from, to, which window.
    climbs: Vec<(u16, u16, u16)>,
    /// How many nodes each hangs together with, itself among them.
    kin: Vec<u16>,
}

/// So few nodes together are no part of the way anywhere.
const ISLAND: u16 = 6;

impl CreatureNav {
    /// `edges` yields every link: from, to, cost.
    pub fn new(digest: u64, nodes: Vec<[f32; 3]>, edges: impl Iterator<Item = (u16, u16, f32)>) -> Self {
        fn root(of: &mut [usize], mut i: usize) -> usize {
            while of[i] != i {
                of[i] = of[of[i]];
                i = of[i];
            }
            i
        }
        let mut incoming = vec![Vec::new(); nodes.len()];
        let mut of: Vec<usize> = (0..nodes.len()).collect();
        for (from, to, cost) in edges {
            if let Some(row) = incoming.get_mut(usize::from(to)) {
                row.push((from, cost));
                if usize::from(from) < nodes.len() {
                    let (a, b) = (root(&mut of, from.into()), root(&mut of, to.into()));
                    of[a] = b;
                }
            }
        }
        let roots: Vec<usize> = (0..nodes.len()).map(|i| root(&mut of, i)).collect();
        let mut sizes = vec![0u16; nodes.len()];
        for root in &roots {
            sizes[*root] = sizes[*root].saturating_add(1);
        }
        let kin = roots.iter().map(|root| sizes[*root]).collect();
        Self { digest, nodes, incoming, climbs: Vec::new(), kin }
    }

    pub(crate) fn with_climbs(mut self, climbs: Vec<(u16, u16, u16)>) -> Self {
        self.climbs = climbs;
        self
    }

    fn climb(&self, from: u16, to: u16) -> Option<u16> {
        self.climbs.iter().find(|(a, b, _)| (*a, *b) == (from, to)).map(|c| c.2)
    }

    /// Whether the way `field` leads from `node` goes through a window.
    pub(crate) fn climbs_on_way(&self, field: &[u16], node: u16) -> bool {
        let mut at = node;
        for _ in 0..field.len() {
            let next = field[usize::from(at)];
            if next == u16::MAX || next == at {
                return false;
            }
            if self.climb(at, next).is_some() {
                return true;
            }
            at = next;
        }
        false
    }

    pub fn digest(&self) -> u64 {
        self.digest
    }

    /// The node standing closest to `at`, on about the same floor.
    pub fn nearest(&self, at: [f32; 3]) -> Option<u16> {
        self.nearest_of(at, |_| true)
    }

    /// The closest to `at` that any way leads to: some stand alone, or with
    /// a few others.
    pub(crate) fn nearest_led_to(&self, at: [f32; 3]) -> Option<u16> {
        self.nearest_of(at, |i| !self.incoming[i].is_empty() && self.kin[i] >= ISLAND).or_else(|| self.nearest(at))
    }

    fn nearest_of(&self, at: [f32; 3], counts: impl Fn(usize) -> bool) -> Option<u16> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(i, _)| counts(*i))
            .map(|(i, n)| {
                let up = (n[2] - at[2]).abs();
                // A node a floor away is as good as far away.
                let up = if up > 60.0 { up * 8.0 } else { up };
                (i, dist2_xy(*n, at) + up * up)
            })
            .filter(|(_, d)| *d < 600.0 * 600.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(i, _)| u16::try_from(i).ok())
    }

    /// From every node, the next one on the shortest way to `goal`
    /// (`u16::MAX`: no way there).
    pub(crate) fn field(&self, goal: u16) -> Vec<u16> {
        self.ways(goal).0
    }

    /// How far each node's way to `goal` is, in eighths of a unit
    /// (`u32::MAX`: none).
    pub(crate) fn distances(&self, goal: u16) -> Vec<u32> {
        self.ways(goal).1
    }

    fn ways(&self, goal: u16) -> (Vec<u16>, Vec<u32>) {
        let mut next = vec![u16::MAX; self.nodes.len()];
        let mut best = vec![u32::MAX; self.nodes.len()];
        let mut open = BinaryHeap::new();
        best[usize::from(goal)] = 0;
        next[usize::from(goal)] = goal;
        open.push(Reverse((0u32, goal)));
        while let Some(Reverse((cost, node))) = open.pop() {
            if cost > best[usize::from(node)] {
                continue;
            }
            for &(from, step) in &self.incoming[usize::from(node)] {
                let total = cost.saturating_add((step.max(1.0) * 8.0) as u32);
                if total < best[usize::from(from)] {
                    best[usize::from(from)] = total;
                    next[usize::from(from)] = node;
                    open.push(Reverse((total, from)));
                }
            }
        }
        (next, best)
    }
}

/// The way to one player from everywhere, kept until they have moved on.
#[derive(Clone, Debug)]
pub(crate) struct CreatureField {
    target: ClientId,
    goal: u16,
    built_ms: i32,
    next: Arc<Vec<u16>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Creatures {
    /// Zombies move, hit and sound as in Black Ops.
    pub black_ops: bool,
    /// As in Black Ops 2, where that is otherwise.
    pub black_ops_2: bool,
    pub list: Vec<CreatureBody>,
    pub nav: Arc<CreatureNav>,
    fields: Vec<CreatureField>,
    /// Where a monkey bomb plays: every zombie near goes there.
    pub lure: Option<[f32; 3]>,
    /// The power-up that fell last: which and where.
    pub fallen: Option<(u32, [f32; 3])>,
    /// Places some have headed for (`CreatureBody::heads_for`).
    goals: Vec<[f32; 3]>,
    /// Bolts and grenades stuck in one: where on it, turned with it.
    stuck: Vec<(crate::ProjectileId, u32, [f32; 3])>,
    /// Which of the four each player is, in a match by Black Ops' rules.
    pub voices: Vec<(ClientId, u8)>,
    /// Which of them the host is.
    pub first_voice: u8,
    /// One of them is talking until then.
    pub talking_until_ms: i32,
    /// Who falls to the nuke, and when.
    pub doomed: Vec<(i32, u32)>,
    next_id: u32,
    pub packs: Vec<DogPack>,
}

/// One Attack Dogs streak: it sends dogs until its time is up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DogPack {
    owner: ClientId,
    team: i32,
    ends_at_ms: i32,
    next_ms: i32,
}

impl Creatures {
    /// Everything of the match goes; the map's paths stay.
    pub fn clear(&mut self) {
        self.list.clear();
        self.fields.clear();
        self.packs.clear();
        self.lure = None;
        self.goals.clear();
        self.stuck.clear();
        self.doomed.clear();
        self.voices.clear();
        self.talking_until_ms = 0;
    }

    /// Other paths for everyone: what was planned over the old ones goes.
    pub fn set_nav(&mut self, nav: Arc<CreatureNav>) {
        self.nav = nav;
        self.fields.clear();
        for body in &mut self.list {
            body.node = None;
        }
    }

    pub fn views(&self) -> Vec<Creature> {
        self.list.iter().map(|c| c.view).collect()
    }

    pub fn adopt(&mut self, views: &[Creature]) {
        self.list = views
            .iter()
            .map(|view| CreatureBody { view: *view, ..CreatureBody::default() })
            .collect();
    }
}

fn dist2_xy(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn along(a: [f32; 3], dir: [f32; 3], by: f32) -> [f32; 3] {
    [a[0] + dir[0] * by, a[1] + dir[1] * by, a[2] + dir[2] * by]
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(crate) fn clear_line(world: &FrameWorld, from: [f32; 3], to: [f32; 3], half: f32) -> bool {
    let hit = world.trace_world(from, to, [-half, -half, 0.0], [half, half, half * 2.0], SOLID);
    hit.fraction >= 1.0 && hit.startsolid == 0
}

/// The same with player and monster clip in the way too.
fn clear_of_clip(world: &FrameWorld, from: [f32; 3], to: [f32; 3]) -> bool {
    let hit = world.trace_world(from, to, [-6.0, -6.0, 0.0], [6.0, 6.0, 12.0], crate::zombies::WALK_SOLID);
    hit.fraction >= 1.0 && hit.startsolid == 0
}

/// Turn from `yaw` toward `want`, at most `most` degrees.
fn turn(yaw: f32, want: f32, most: f32) -> f32 {
    let mut off = (want - yaw) % 360.0;
    if off > 180.0 {
        off -= 360.0;
    } else if off < -180.0 {
        off += 360.0;
    }
    (yaw + off.clamp(-most, most)).rem_euclid(360.0)
}

/// Adds one to the world and returns its id.
pub(crate) fn spawn(world: &mut FrameWorld, mut body: CreatureBody) -> Option<u32> {
    world.creatures.next_id = (world.creatures.next_id + 1) & 0x00ff_ffff;
    let id = world.creatures.next_id;
    body.view.id = id;
    let angles = [0.0, body.view.angles[1], 0.0];
    world
        .spawn_script_mover(model_id(CREATURE_MODEL_KIND, id), body.view.origin, angles)
        .ok()?;
    world.creatures.list.push(body);
    Some(id)
}

/// Can `owner`'s side (or, for nobody's, anyone's) hurt or hunt `other`?
fn hunts(world: &FrameWorld, owner: ClientId, team: i32, other: ClientId) -> bool {
    owner == NO_OWNER || crate::killstreaks_mw2::is_enemy(world, owner, team, other)
}

fn alive(world: &FrameWorld, id: ClientId) -> bool {
    world
        .client_meta(id)
        .is_some_and(|m| m.lifecycle == ClientLifecycle::Alive)
}

fn nearest_target(world: &FrameWorld, body: &CreatureBody, now: i32) -> Option<ClientId> {
    world
        .client_ids_sorted()
        .into_iter()
        .filter(|&id| alive(world, id) && hunts(world, body.view.owner, body.view.team, id))
        .filter(|&id| body.view.owner != NO_OWNER || crate::zombies::is_prey(world, id))
        .filter(|&id| {
            body.view.owner == NO_OWNER
                || world.client_meta(id).is_some_and(|m| {
                    now.saturating_sub(m.item_use_spawn_ms) >= killstreaks::PAVELOW_SPAWN_PROTECTION_MS / 2
                })
        })
        .filter_map(|id| {
            let ps = world.player(id)?;
            let up = (ps.origin[2] - body.view.origin[2]).abs();
            Some((id, dist2_xy(ps.origin, body.view.origin) + up * up * 4.0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Stands for the monkey bomb where a player would be hunted.
const LURE: ClientId = ClientId(u32::MAX);
const LURE_REACH: f32 = 1_536.0;

/// The first of the ids that stand for a place to go; they count down.
const GOAL: u32 = u32::MAX - 1;
const GOALS: usize = 512;

fn goal(world: &mut FrameWorld, at: [f32; 3]) -> ClientId {
    if world.creatures.goals.len() >= GOALS {
        world.creatures.goals.clear();
        world.creatures.fields.clear();
    }
    let goals = &mut world.creatures.goals;
    let index = goals.iter().position(|g| *g == at).unwrap_or_else(|| {
        goals.push(at);
        goals.len() - 1
    });
    ClientId(GOAL - index as u32)
}

fn feet_of(world: &FrameWorld, target: ClientId) -> Option<[f32; 3]> {
    let goal = GOAL.checked_sub(target.0).map(|i| i as usize).filter(|i| *i < GOALS);
    match goal {
        _ if target == LURE => world.creatures.lure,
        Some(goal) => world.creatures.goals.get(goal).copied(),
        None => world.player(target).map(|ps| ps.origin),
    }
}

/// The next step for each node toward `target`, worked out again at most
/// twice a second and only once they have moved.
fn field_to(world: &mut FrameWorld, target: ClientId, now: i32) -> Option<Arc<Vec<u16>>> {
    let feet = feet_of(world, target)?;
    let held = world.creatures.fields.iter().position(|f| f.target == target);
    if let Some(at) = held {
        let field = &world.creatures.fields[at];
        if now.saturating_sub(field.built_ms) < 500 {
            return Some(Arc::clone(&field.next));
        }
    }
    let nav = Arc::clone(&world.creatures.nav);
    let goal = nav.nearest_led_to(feet)?;
    if let Some(at) = held {
        let field = &mut world.creatures.fields[at];
        field.built_ms = now;
        if field.goal == goal {
            return Some(Arc::clone(&field.next));
        }
        field.goal = goal;
        field.next = Arc::new(nav.field(goal));
        return Some(Arc::clone(&field.next));
    }
    let next = Arc::new(nav.field(goal));
    world.creatures.fields.push(CreatureField { target, goal, built_ms: now, next: Arc::clone(&next) });
    Some(next)
}

/// The nearest node with nothing shut before it.
fn nearest_open(world: &FrameWorld, nav: &CreatureNav, at: [f32; 3]) -> Option<u16> {
    let nearest = nav.nearest(at)?;
    if !crate::zombies::shut_between(world, at, nav.nodes[usize::from(nearest)]) {
        return Some(nearest);
    }
    let near = |n: &[f32; 3]| dist2_xy(*n, at) + (n[2] - at[2]).powi(2) * 4.0;
    nav.nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| near(n) < 300.0 * 300.0 && !crate::zombies::shut_between(world, at, **n))
        .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
        .map(|(i, _)| i as u16)
        .or(Some(nearest))
}

/// Moves a walker one tick toward `target`.
fn walk(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, target: ClientId, now: i32, dt: f32) {
    let Some(goal) = feet_of(world, target) else {
        return;
    };
    let at = body.view.origin;
    let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 22.0];
    let close = dist2_xy(at, goal) < 500.0 * 500.0 && (at[2] - goal[2]).abs() < 48.0;
    // Zombies do not cut through the clip in a window.
    let open = |world: &FrameWorld| {
        clear_line(world, chest(at), chest(goal), 12.0)
            && (body.view.owner != NO_OWNER || clear_of_clip(world, chest(at), chest(goal)))
    };
    let heading = if close && open(world) {
        body.node = None;
        goal
    } else {
        let Some(field) = field_to(world, target, now) else {
            return;
        };
        let nav = Arc::clone(&world.creatures.nav);
        let node = match body.node {
            Some(node) if usize::from(node) < nav.nodes.len() => node,
            _ => match nearest_open(world, &nav, at) {
                Some(node) => node,
                None => return,
            },
        };
        let mut node = node;
        // Arrived at this one: on to the next, skipping any just as near.
        for _ in 0..3 {
            let here = nav.nodes[usize::from(node)];
            let next = field[usize::from(node)];
            if dist2_xy(here, at) < 28.0 * 28.0 && next != u16::MAX && next != node {
                if let Some(window) = nav.climb(node, next) {
                    body.node = Some(node);
                    // Lined up with the window first.
                    let near = if world.creatures.black_ops { 16.0 } else { 10.0 };
                    if dist2_xy(here, at) > near * near && crate::zombies::is_open(world, window) {
                        break;
                    }
                    if crate::zombies::at_window(world, tick, body, window, now) {
                        let to = nav.nodes[usize::from(next)];
                        let drops = world.creatures.black_ops && at[2] - to[2] > 34.0;
                        let anim = match body.gait {
                            _ if drops => CreatureAnim::Drop,
                            CreatureAnim::Run => CreatureAnim::Vault,
                            CreatureAnim::Sprint => CreatureAnim::Leap,
                            _ => CreatureAnim::Climb,
                        };
                        body.play(anim);
                        let lasts_ms = body.clip(world).map_or(CLIMB_MS, |clip| clip.ms);
                        body.climb = Some(Climb { from: at, to, start_ms: now, lasts_ms, drops });
                        body.node = Some(next);
                    }
                    return;
                }
                node = next;
            } else {
                break;
            }
        }
        if field[usize::from(node)] == u16::MAX {
            // Off the paths that lead there: look for another way on.
            body.stuck = body.stuck.saturating_add(1);
            body.lost = true;
            body.node = None;
            goal
        } else {
            body.lost = false;
            body.node = Some(node);
            nav.nodes[usize::from(node)]
        }
    };
    let away = [heading[0] - at[0], heading[1] - at[1]];
    let length = (away[0] * away[0] + away[1] * away[1]).sqrt();
    if length > 1.0 {
        let step = (body.speed * dt).min(length);
        let to = [at[0] + away[0] / length * step, at[1] + away[1] / length * step, at[2]];
        let ahead = [to[0] + away[0] / length * 14.0, to[1] + away[1] / length * 14.0, to[2]];
        let free = (body.node.is_some() || clear_line(world, chest(at), chest(to), 10.0))
            && !crate::zombies::shut_between(world, at, ahead);
        if free {
            body.view.origin = to;
        } else {
            body.stuck = body.stuck.saturating_add(1);
        }
        let want = away[1].atan2(away[0]).to_degrees();
        body.view.angles[1] = turn(body.view.angles[1], want, 540.0 * dt);
    }
    settle(world, body, dt);
}

/// Puts a creature on the ground under it, or lets it fall there.
fn settle(world: &FrameWorld, body: &mut CreatureBody, dt: f32) {
    let at = body.view.origin;
    let from = [at[0], at[1], at[2] + 40.0];
    let to = [at[0], at[1], at[2] - 600.0];
    let mut hit = world.trace_world(from, to, [0.0; 3], [0.0; 3], SOLID);
    // Some gratings only hold up what walks.
    if world.creatures.black_ops {
        let grating = world.trace_world(from, to, [0.0; 3], [0.0; 3], crate::MASK_PLAYER_SOLID);
        if grating.startsolid == 0 && grating.fraction < hit.fraction {
            hit = grating;
        }
    }
    if hit.fraction >= 1.0 || hit.startsolid != 0 {
        body.fall_speed = 0.0;
        return;
    }
    let ground = from[2] + (to[2] - from[2]) * hit.fraction;
    if ground >= at[2] - 20.0 {
        body.view.origin[2] = ground;
        body.fall_speed = 0.0;
    } else {
        body.fall_speed += GRAVITY * dt;
        body.view.origin[2] = (at[2] - body.fall_speed * dt).max(ground);
    }
}

/// Creatures keep out of each other.
fn spread(list: &mut [CreatureBody]) {
    for i in 0..list.len() {
        for j in i + 1..list.len() {
            let (a, b) = (&list[i], &list[j]);
            if !a.alive() || !b.alive() || !a.view.kind.walks() || !b.view.kind.walks() {
                continue;
            }
            let (pa, pb) = (a.view.origin, b.view.origin);
            let d2 = dist2_xy(pa, pb);
            if d2 >= 30.0 * 30.0 || (pa[2] - pb[2]).abs() > 60.0 {
                continue;
            }
            let d = d2.sqrt();
            let (x, y) = if d > 0.1 {
                ((pa[0] - pb[0]) / d, (pa[1] - pb[1]) / d)
            } else {
                (1.0, 0.0)
            };
            let push = ((30.0 - d) * 0.25).min(4.0);
            list[i].view.origin[0] += x * push;
            list[i].view.origin[1] += y * push;
            list[j].view.origin[0] -= x * push;
            list[j].view.origin[1] -= y * push;
        }
    }
}

/// The dead do not walk into the living either.
fn keep_off(world: &FrameWorld, list: &mut [CreatureBody]) {
    let players = world.players_on_foot();
    for body in list.iter_mut().filter(|b| b.alive() && b.view.solid() && b.climb.is_none()) {
        for (_, feet) in &players {
            let at = body.view.origin;
            let d = dist2_xy(at, *feet).sqrt();
            if d >= TOUCH || (feet[2] - at[2]).abs() > 60.0 {
                continue;
            }
            let (x, y) = if d > 0.1 { ((at[0] - feet[0]) / d, (at[1] - feet[1]) / d) } else { (1.0, 0.0) };
            let by = (TOUCH - d).min(6.0);
            let to = [at[0] + x * by, at[1] + y * by, at[2]];
            let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 22.0];
            if clear_line(world, chest(at), chest(to), 10.0) && clear_of_clip(world, chest(at), chest(to)) {
                body.view.origin = to;
            }
        }
    }
}

/// Hurts `target` in `body`'s owner's name (its own, when nobody's).
fn hurt_player(world: &mut FrameWorld, tick: Tick, body: &CreatureBody, target: ClientId, weapon: &str) {
    if crate::zombies::shields::stops(world, tick, target, body.view.origin, body.damage) {
        return;
    }
    let Some(target_life) = world.client_meta(target).map(|m| m.life_sequence) else {
        return;
    };
    let attacker = if body.view.owner == NO_OWNER { target } else { body.view.owner };
    let attacker_life = world.client_meta(attacker).map_or_default(|m| m.life_sequence);
    let weapon = world.weapon_index_by_script_name(weapon).unwrap_or(0);
    let source = if body.view.owner == NO_OWNER {
        crate::DamageSource::Fall
    } else {
        crate::DamageSource::Shot(world.alloc_shot_id())
    };
    let amount = if body.view.kind == CreatureKind::Small { 5 } else { body.damage };
    let felt = world.player(target).map(|ps| ps.damage_event);
    let _ = crate::damage::apply_damage_attempt(
        world,
        tick,
        &crate::DamageAttempt {
            source,
            pellet: crate::PelletId(0),
            attacker,
            attacker_life,
            target,
            target_life,
            weapon,
            amount,
            killcam_entity_start_time: crate::level_time_ms(tick),
            inflictor_origin: Some(body.view.origin),
            hitloc: 0,
        },
    );
    // The view is thrown the way the blow went, and by how hard it was.
    let from = body.view.origin;
    if let Some(ps) = world.player_mut(target)
        && felt != Some(ps.damage_event)
    {
        let yaw = (ps.origin[1] - from[1]).atan2(ps.origin[0] - from[0]).to_degrees().rem_euclid(360.0);
        ps.damage_yaw = ((yaw / 360.0 * 255.0) as u32).min(254);
        ps.damage_pitch = 0;
        ps.damage_count = amount;
        if world.zombies.is_some() && world.creatures.black_ops {
            sound(world, tick, &body.view, "evt_player_swiped");
        }
    }
}

pub(crate) fn sound(world: &mut FrameWorld, tick: Tick, body: &Creature, alias: &str) {
    let alias = crate::zombies::own_sound(world, alias);
    let number = world
        .gentity_number(model_id(CREATURE_MODEL_KIND, body.id))
        .unwrap_or(-1);
    crate::equipment::push_alias(world, tick, alias, number, body.origin);
}

/// Ticks without getting anywhere before a zombie counts as kept off, and how
/// far it swings then.
const BLOCKED: u8 = 6;
const BLOCKED_REACH: f32 = 100.0;

/// A dog or a zombie's tick: hunt, bite, repeat.
fn advance_walker(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, now: i32, dt: f32) {
    if !body.view.kind.upright() && now >= body.expires_at_ms {
        kill(world, tick, body, now);
        return;
    }
    if let Some(climb) = body.climb {
        let t = ((now - climb.start_ms) as f32 / climb.lasts_ms.max(1) as f32).clamp(0.0, 1.0);
        body.view.origin = lerp(climb.from, climb.to, t);
        if climb.drops {
            // Off the ledge first, then down.
            let out = (t / 0.45).min(1.0);
            let down = ((t - 0.2) / 0.4).clamp(0.0, 1.0).powi(2);
            for i in 0..3 {
                let share = if i == 2 { down } else { out };
                body.view.origin[i] = climb.from[i] + (climb.to[i] - climb.from[i]) * share;
            }
        }
        let d = sub(climb.to, climb.from);
        body.view.angles[1] = turn(body.view.angles[1], d[1].atan2(d[0]).to_degrees(), 720.0 * dt);
        if t >= 1.0 {
            body.climb = None;
        }
        return;
    }
    if let Some(at) = body.strike_ms
        && now >= at
    {
        body.strike_ms = body.strike_again_ms.take();
        let black_ops = world.creatures.black_ops;
        let reach = match (black_ops, body.view.anim) {
            (true, CreatureAnim::Reach) => 90.0,
            (true, _) if body.stuck > BLOCKED => BLOCKED_REACH + 16.0,
            (true, _) if matches!(body.view.kind, CreatureKind::Director | CreatureKind::Brutus | CreatureKind::Panzer) => 104.0,
            (true, _) if body.view.kind != CreatureKind::HellHound => 76.0,
            _ => body.view.kind.attack().0 + 24.0,
        };
        if black_ops && body.view.kind == CreatureKind::Zombie {
            let view = body.view;
            sound(world, tick, &view, "zmb_attack_whoosh");
        }
        if let Some(target) = body.target.filter(|&t| alive(world, t))
            && let Some(ps) = world.player(target).copied()
            && dist2_xy(ps.origin, body.view.origin) < reach * reach
            && (ps.origin[2] - body.view.origin[2]).abs() < 80.0
        {
            hurt_player(world, tick, body, target, "dog_bite_mp");
        }
    }
    if now < body.busy_until_ms {
        // Keeps facing whoever it is on.
        if let Some(ps) = body.target.and_then(|t| world.player(t)).filter(|_| body.view.kind != CreatureKind::Sloth) {
            let d = sub(ps.origin, body.view.origin);
            let still = matches!(body.view.anim, CreatureAnim::Tear | CreatureAnim::Rise);
            if !still || !world.creatures.black_ops {
                body.view.angles[1] = turn(body.view.angles[1], d[1].atan2(d[0]).to_degrees(), 360.0 * dt);
            }
            let apart = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if body.lunge > 0.0 && apart > 34.0 {
                let step = (body.lunge * dt).min(apart - 34.0);
                let at = body.view.origin;
                let to = [at[0] + d[0] / apart * step, at[1] + d[1] / apart * step, at[2]];
                let chest = |p: [f32; 3]| [p[0], p[1], p[2] + 22.0];
                if clear_line(world, chest(at), chest(to), 10.0) && clear_of_clip(world, chest(at), chest(to)) {
                    body.view.origin = to;
                }
                settle(world, body, dt);
            }
        }
        return;
    }
    if now >= body.think_at_ms || !body.target.is_some_and(|t| alive(world, t)) {
        body.target = nearest_target(world, body, now);
        body.think_at_ms = now + THINK_MS;
    }
    let lured = body.view.owner == NO_OWNER
        && !body.view.kind.boss()
        && !matches!(body.view.kind, CreatureKind::Director | CreatureKind::Turned | CreatureKind::Thief)
        && world.creatures.lure.is_some_and(|at| dist2_xy(at, body.view.origin) < LURE_REACH * LURE_REACH);
    let sent = match body.heads_for {
        Some(to) if dist2_xy(to, body.view.origin) > 24.0 * 24.0 => Some(goal(world, to)),
        Some(_) => None,
        None if body.view.kind == CreatureKind::Turned => None,
        None => body.target.map(|t| if lured { LURE } else { t }),
    };
    let sent = sent.or_else(|| {
        let roams = body.view.owner == NO_OWNER && body.view.kind == CreatureKind::Zombie && body.heads_for.is_none();
        let to = crate::zombies::afterlife::wanders_to(world, body.view.id, now).filter(|_| roams)?;
        (dist2_xy(to, body.view.origin) > 40.0 * 40.0).then(|| goal(world, to))
    });
    let Some(target) = sent else {
        body.play(CreatureAnim::Idle);
        settle(world, body, dt);
        return;
    };
    let Some(feet) = feet_of(world, target) else {
        return;
    };
    // A ring around the monkey, no nearer.
    if target == LURE && dist2_xy(body.view.origin, feet) < (45.0 + (body.view.id % 4) as f32 * 14.0).powi(2) {
        body.play(CreatureAnim::Idle);
        settle(world, body, dt);
        return;
    }
    let (reach, lands, lasts) = body.view.kind.attack();
    // Kept off by a chair or a railing, it swings from there: nowhere is safe.
    let blocked = world.creatures.black_ops && body.stuck > BLOCKED && body.view.kind.attack().0 > 0.0;
    let reach = if blocked { BLOCKED_REACH } else { reach };
    let at = body.view.origin;
    let lift = |p: [f32; 3]| [p[0], p[1], p[2] + if blocked { 52.0 } else { 30.0 }];
    if target != LURE
        && body.heads_for.is_none()
        && dist2_xy(at, feet) < reach * reach
        && (feet[2] - at[2]).abs() < 72.0
        && clear_line(world, lift(at), lift(feet), 0.0)
    {
        body.play(CreatureAnim::Attack);
        body.view.anim_seq = body.view.anim_seq.wrapping_add(1);
        body.strike_ms = Some(now + lands);
        body.busy_until_ms = now + lasts;
        body.lunge = 0.0;
        if world.creatures.black_ops {
            if matches!(body.gait, CreatureAnim::Run | CreatureAnim::Sprint)
                && matches!(body.view.kind, CreatureKind::Zombie | CreatureKind::Director | CreatureKind::Panzer)
            {
                body.view.anim = CreatureAnim::RunAttack;
            }
            if let Some(clip) = body.clip(world) {
                body.swing(clip, now);
            }
        }
        let view = body.view;
        match view.kind {
            CreatureKind::Zombie => crate::zombies::attack_sound(world, tick, &view),
            CreatureKind::Crawler => sound(world, tick, &view, "zmb_vocals_quad_attack"),
            CreatureKind::Shrieker => sound(world, tick, &view, "zmb_vocals_sonic_attack"),
            CreatureKind::Director => sound(world, tick, &view, "vox_director_exert"),
            CreatureKind::Monkey => sound(world, tick, &view, "zmb_monkey_attack_whoosh"),
            CreatureKind::Small => {}
            // Their clips say what is heard.
            CreatureKind::Brutus => sound(world, tick, &view, "zmb_ai_brutus_swing"),
            CreatureKind::Panzer => sound(world, tick, &view, "zmb_ai_mechz_swing_a"),
            CreatureKind::Leaper => sound(world, tick, &view, "zmb_vocals_leaper_attack"),
            CreatureKind::Ghost => sound(world, tick, &view, "zmb_ai_ghost_attack"),
            CreatureKind::Avogadro | CreatureKind::Sloth | CreatureKind::Screecher => {}
            _ => sound(world, tick, &view, "anml_dog_attack_jump"),
        }
        return;
    }
    let gait = match body.view.kind {
        _ if world.creatures.black_ops && body.view.owner == NO_OWNER => body.gait,
        CreatureKind::Zombie if body.speed < 80.0 => CreatureAnim::Walk,
        CreatureKind::Zombie if body.speed < 160.0 => CreatureAnim::Run,
        CreatureKind::Zombie => CreatureAnim::Sprint,
        _ => CreatureAnim::Run,
    };
    body.play(gait);
    walk(world, tick, body, target, now, dt);
    let moved = dist2_xy(body.view.origin, at);
    // The slowest never come far in a tick.
    let stride = (body.speed * dt).powi(2);
    if moved < (stride * 0.25).min(1.0) {
        body.stuck = body.stuck.saturating_add(1);
    } else if moved > (stride * 0.5).min(4.0) {
        body.stuck = 0;
    }
    if body.stuck > 40 {
        // Wedged for two seconds: step onto the nearest path.
        body.stuck = 0;
        body.node = None;
        let nav = Arc::clone(&world.creatures.nav);
        if let Some(node) = nav.nearest(body.view.origin) {
            body.view.origin = nav.nodes[usize::from(node)];
        }
    }
}

/// Dies where it stands (or blows up, if it is a machine).
pub(crate) fn kill(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, now: i32) {
    if !body.alive() || !body.view.kind.mortal() {
        return;
    }
    if body.view.kind.walks() {
        body.play(CreatureAnim::Death);
        body.strike_ms = None;
        body.gone_at_ms = Some(now + CORPSE_MS);
        body.climb = None;
        body.strike_again_ms = None;
        let view = body.view;
        match view.kind {
            CreatureKind::Zombie | CreatureKind::Burner | CreatureKind::Shrieker | CreatureKind::Astronaut => {}
            CreatureKind::Director | CreatureKind::Small | CreatureKind::Thief => {}
            _ if view.kind.boss() => {}
            CreatureKind::Leaper => sound(world, tick, &view, "zmb_vocals_leaper_death"),
            CreatureKind::Screecher => sound(world, tick, &view, "zmb_vocals_screecher_death"),
            CreatureKind::Turned => sound(world, tick, &view, "vox_zmb_human_scream"),
            CreatureKind::Monkey => sound(world, tick, &view, "zmb_vocals_monkey_death"),
            CreatureKind::Crawler => sound(world, tick, &view, "zmb_vocals_quad_death"),
            _ => sound(world, tick, &view, "anml_dog_die_front"),
        }
    } else {
        body.gone_at_ms = Some(now);
        let (radius, damage) = match body.view.kind {
            CreatureKind::RcXd => (killstreaks::RCXD_RADIUS, killstreaks::RCXD_DAMAGE),
            _ => (killstreaks::HUNTER_KILLER_RADIUS, killstreaks::HUNTER_KILLER_DAMAGE),
        };
        let at = [body.view.origin[0], body.view.origin[1], body.view.origin[2] + 12.0];
        crate::killstreaks_mw2::burst(world, tick, body.view.owner, at, radius, damage);
    }
}

/// Has `id` do `anim` once, whatever it was at; how long that takes.
pub(crate) fn does(world: &mut FrameWorld, id: u32, anim: CreatureAnim, now: i32) -> i32 {
    let Some(i) = world.creatures.list.iter().position(|c| c.view.id == id && c.alive()) else {
        return 0;
    };
    let view = &mut world.creatures.list[i].view;
    view.anim = anim;
    view.anim_seq = view.anim_seq.wrapping_add(1);
    let ms = world.creatures.list[i].clip(world).map_or(0, |c| c.ms);
    let body = &mut world.creatures.list[i];
    body.busy_until_ms = now + ms;
    body.strike_ms = None;
    body.strike_again_ms = None;
    body.lunge = 0.0;
    ms
}

/// Swings at a thing that stands there, whoever it was after; how long that takes.
pub(crate) fn swipes_at(world: &mut FrameWorld, id: u32, at: [f32; 3], now: i32) -> i32 {
    faces(world, id, at);
    let ms = does(world, id, CreatureAnim::Attack, now);
    if let Some(body) = body_of(world, id) {
        // Else it would turn to them as it swings.
        body.target = None;
    }
    ms
}

fn body_of<'a>(world: &'a mut FrameWorld<'_>, id: u32) -> Option<&'a mut CreatureBody> {
    world.creatures.list.iter_mut().find(|c| c.view.id == id && c.alive())
}

/// Where `id` is and what is left of its strength, while it lives.
pub(crate) fn whole(world: &mut FrameWorld, id: u32) -> Option<([f32; 3], i32)> {
    body_of(world, id).map(|c| (c.view.origin, c.health))
}

/// Takes `by` off its strength; what is left.
pub(crate) fn wear_down(world: &mut FrameWorld, id: u32, by: i32) -> i32 {
    body_of(world, id).map_or(0, |c| {
        c.health = c.health.saturating_sub(by);
        c.health
    })
}

pub(crate) fn look(world: &mut FrameWorld, id: u32, look: u8) {
    if let Some(body) = body_of(world, id) {
        body.view.look = look;
    }
}

/// Goes there instead of after anybody, or no longer. May be said again
/// every tick, of something that moves.
pub(crate) fn head_for(world: &mut FrameWorld, id: u32, to: Option<[f32; 3]>) {
    if let Some(body) = body_of(world, id) {
        if let (Some(old), Some(to)) = (body.heads_for, to)
            && dist2_xy(old, to) < 20.0 * 20.0
            && (old[2] - to[2]).abs() < 20.0
        {
            return;
        }
        if body.heads_for.is_some() != to.is_some() {
            body.node = None;
        }
        body.heads_for = to;
    }
}

pub(crate) fn faces(world: &mut FrameWorld, id: u32, to: [f32; 3]) {
    if let Some(body) = body_of(world, id) {
        let d = sub(to, body.view.origin);
        body.view.angles[1] = d[1].atan2(d[0]).to_degrees();
    }
}

/// Gets about that way from now on.
pub(crate) fn goes_by(world: &mut FrameWorld, id: u32, gait: CreatureAnim) {
    let second = world.creatures.black_ops_2;
    if let Some(body) = body_of(world, id).filter(|c| c.gait != gait || c.speed <= 0.0) {
        body.gait = gait;
        let pick = if second { crate::zombie_clips::clip_2 } else { crate::zombie_clips::clip };
        if let Some(clip) = pick(body.view.kind, gait, body.view.look, 0) {
            body.speed = clip.speed;
        }
    }
}

pub(crate) fn is_busy(world: &mut FrameWorld, id: u32, now: i32) -> bool {
    body_of(world, id).is_some_and(|c| now < c.busy_until_ms || c.climb.is_some())
}

/// Floats from where it is to there, through whatever is between.
pub(crate) fn floats(world: &mut FrameWorld, id: u32, to: [f32; 3], now: i32) {
    if let Some(body) = body_of(world, id).filter(|c| c.climb.is_none()) {
        let from = body.view.origin;
        let far = sub(to, from).iter().map(|d| d * d).sum::<f32>().sqrt();
        body.climb = Some(Climb {
            from,
            to,
            start_ms: now,
            lasts_ms: (far / body.speed.max(60.0) * 1_000.0) as i32,
            drops: false,
        });
        body.node = None;
        body.stuck = 0;
    }
}

/// Stays at what it does until then.
pub(crate) fn busy_until(world: &mut FrameWorld, id: u32, until: i32) {
    if let Some(body) = body_of(world, id) {
        body.busy_until_ms = body.busy_until_ms.max(until);
    }
}

/// Goes over something from `from` to `to`.
pub(crate) fn climbs(world: &mut FrameWorld, id: u32, from: [f32; 3], to: [f32; 3], now: i32, lasts_ms: i32) {
    if let Some(body) = body_of(world, id) {
        body.play(CreatureAnim::Climb);
        body.node = None;
        body.climb = Some(Climb { from, to, start_ms: now, lasts_ms, drops: false });
    }
}

/// Hangs on to something that moves, facing that way, until `unhangs`.
pub(crate) fn hangs(world: &mut FrameWorld, id: u32, at: [f32; 3], yaw: f32, now: i32) {
    if let Some(body) = body_of(world, id) {
        let (sin, cos) = yaw.to_radians().sin_cos();
        body.node = None;
        body.view.origin = at;
        body.view.angles[1] = yaw;
        body.climb = Some(Climb {
            from: at,
            to: [at[0] + cos, at[1] + sin, at[2]],
            start_ms: now,
            lasts_ms: 60_000,
            drops: false,
        });
    }
}

pub(crate) fn unhangs(world: &mut FrameWorld, id: u32) {
    if let Some(body) = body_of(world, id) {
        body.climb = None;
    }
}

/// What it goes over has moved.
pub(crate) fn climb_goes(world: &mut FrameWorld, id: u32, from: [f32; 3], to: [f32; 3]) {
    if let Some(climb) = body_of(world, id).and_then(|body| body.climb.as_mut()) {
        (climb.from, climb.to) = (from, to);
    }
}

/// Leaves off whatever it was at.
pub(crate) fn leaves_off(world: &mut FrameWorld, id: u32) {
    if let Some(body) = body_of(world, id) {
        body.busy_until_ms = 0;
        body.view.anim = CreatureAnim::Idle;
    }
}

/// Something that only lies or flies there, somewhere else now.
pub(crate) fn moves_to(world: &mut FrameWorld, id: u32, to: [f32; 3]) {
    if let Some(body) = body_of(world, id) {
        body.view.origin = to;
    }
}

/// One of Black Ops 2's own has been beaten, and lies there a while.
pub(crate) fn falls(world: &mut FrameWorld, id: u32, now: i32) {
    if let Some(body) = body_of(world, id) {
        body.play(CreatureAnim::Death);
        body.strike_ms = None;
        body.strike_again_ms = None;
        body.climb = None;
        body.gone_at_ms = Some(now + CORPSE_MS);
    }
}

/// Gone, without a body.
pub(crate) fn take_away(world: &mut FrameWorld, id: u32) {
    remove_model(world, CREATURE_MODEL_KIND, id);
    world.creatures.list.retain(|c| c.view.id != id);
}

/// Whoever stands where `pick` says is gone, without a body.
pub(crate) fn take_all_where(world: &mut FrameWorld, pick: impl Fn([f32; 3]) -> bool) {
    let all: Vec<u32> = world.creatures.list.iter().filter(|c| pick(c.view.origin)).map(|c| c.view.id).collect();
    for id in all {
        take_away(world, id);
    }
}

/// Every zombie falls at once.
pub(crate) fn kill_zombies(world: &mut FrameWorld, tick: Tick, now: i32) {
    let mut list = std::mem::take(&mut world.creatures.list);
    for body in &mut list {
        if body.view.owner == NO_OWNER && body.view.kind.walks() {
            kill(world, tick, body, now);
        }
    }
    // Whatever that called into being meanwhile.
    list.append(&mut world.creatures.list);
    world.creatures.list = list;
}

/// Kills whoever of the zombies `pick` names; how many.
pub(crate) fn kill_where(world: &mut FrameWorld, tick: Tick, now: i32, pick: impl Fn(&Creature) -> bool) -> usize {
    let mut list = std::mem::take(&mut world.creatures.list);
    let mut fell = 0;
    for body in &mut list {
        let falls = body.view.kind.walks() && body.view.kind.mortal();
        if body.alive() && body.view.owner == NO_OWNER && falls && pick(&body.view) {
            kill(world, tick, body, now);
            fell += 1;
        }
    }
    list.append(&mut world.creatures.list);
    world.creatures.list = list;
    fell
}

/// `damage` from `attacker` to the creature `id`; whether that killed it.
fn hurt(world: &mut FrameWorld, tick: Tick, id: u32, attacker: ClientId, damage: i32, hit: Hit) {
    let Some(at) = world.creatures.list.iter().position(|c| c.view.id == id) else {
        return;
    };
    let mut body = world.creatures.list[at].clone();
    if !body.alive() || damage <= 0 {
        return;
    }
    if attacker != body.view.owner && !hunts(world, body.view.owner, body.view.team, attacker) {
        return;
    }
    if body.view.kind == CreatureKind::Director {
        crate::zombies::strike_director(world, tick, attacker, damage, hit);
        return;
    }
    if body.view.kind.boss() {
        crate::zombies::strike_boss(world, &body.view, attacker, damage, hit);
        return;
    }
    let now = crate::level_time_ms(tick);
    let damage = if body.view.kind.upright() || world.creatures.black_ops {
        crate::zombies::scaled_damage(world, attacker, damage, now)
    } else {
        damage
    };
    body.health = body.health.saturating_sub(damage);
    world.record_damage_feedback(attacker, attacker, gamemode_iw4::TypeHit::Standard, damage, now);
    let died = body.health <= 0;
    if died {
        kill(world, tick, &mut body, now);
    }
    let (view, kind) = (body.view, body.view.kind);
    if let Some(slot) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
        *slot = body;
    }
    if (kind.upright() || matches!(kind, CreatureKind::HellHound | CreatureKind::Crawler | CreatureKind::Monkey | CreatureKind::Leaper | CreatureKind::Screecher)) && view.owner == NO_OWNER {
        crate::zombies::on_hurt(world, tick, attacker, &view, died, hit);
    }
}

/// How far along `dir` (up to `range`) a ray meets the creature, and where.
fn ray_hit(c: &Creature, from: [f32; 3], dir: [f32; 3], range: f32) -> Option<(f32, Hit)> {
    let (half, tall) = c.kind.hull();
    // Closest approach to the upright line through it.
    let flat = dir[0] * dir[0] + dir[1] * dir[1];
    let d = sub(c.origin, from);
    let t = if flat > 1e-5 {
        ((d[0] * dir[0] + d[1] * dir[1]) / flat).max(0.0)
    } else {
        ((d[2] + tall * 0.5) / dir[2]).max(0.0)
    };
    if t > range {
        return None;
    }
    let p = along(from, dir, t);
    if dist2_xy(p, c.origin) > half * half {
        return None;
    }
    let height = p[2] - c.origin[2];
    if !(-4.0..=tall + 4.0).contains(&height) {
        return None;
    }
    let middle = dist2_xy(p, c.origin) < 9.0 * 9.0;
    let part = match height / tall {
        _ if c.kind == CreatureKind::Crawler && height / tall > 0.55 && dist2_xy(from, c.origin) > 0.0 => {
            // Its head goes in front of it.
            let yaw = c.angles[1].to_radians();
            let ahead = (p[0] - c.origin[0]) * yaw.cos() + (p[1] - c.origin[1]) * yaw.sin();
            if ahead > 6.0 { Hit::Head } else { Hit::Torso }
        }
        _ if !c.kind.upright() => Hit::Torso,
        h if h > 0.8 && middle => Hit::Head,
        h if h > 0.76 && middle => Hit::Neck,
        h if h > 0.42 && middle => Hit::Torso,
        _ => Hit::Limb,
    };
    Some((t, part))
}

/// The nearest live creature a ray from `attacker` meets before the world.
fn first_hit(
    world: &FrameWorld,
    attacker: ClientId,
    from: [f32; 3],
    dir: [f32; 3],
    range: f32,
) -> Option<(u32, f32, Hit)> {
    let (id, t, head) = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner != attacker && c.view.kind != CreatureKind::PowerUp)
        .filter(|c| hunts(world, c.view.owner, c.view.team, attacker))
        .filter_map(|c| ray_hit(&c.view, from, dir, range).map(|(t, head)| (c.view.id, t, head)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let seen = world.sensor_trace(crate::BulletTraceQuery {
        start: from,
        end: along(from, dir, t),
        mask: crate::MASK_BULLET_WORLD,
        ignore: Some(attacker),
        ignore_hit: None,
    });
    match seen {
        crate::TraceOutcome::Miss { .. } => Some((id, t, head)),
        crate::TraceOutcome::Hit { fraction, .. } if fraction >= 0.98 => Some((id, t, head)),
        _ => None,
    }
}

pub(crate) fn trace_shots(world: &mut FrameWorld, tick: Tick, shots: &[crate::combat::Emission]) {
    if world.zombies.is_some() && world.publishes_snapshot() {
        for shot in shots {
            crate::zombies::secrets::heard(world, shot.weapon, (shot.origin, Some(shot.direction)));
            crate::zombies::afterlife::fires(world, shot.attacker, shot.weapon, shot.origin, shot.direction);
        }
    }
    if world.creatures.list.is_empty() || !world.publishes_snapshot() {
        return;
    }
    // A shell's pellets count as one.
    let mut pulls: Vec<(ClientId, bool)> = Vec::new();
    for shot in shots {
        if !pulls.iter().any(|p| p.0 == shot.attacker) {
            pulls.push((shot.attacker, false));
        }
        if let Some((id, far, head)) = first_hit(world, shot.attacker, shot.origin, shot.direction, shot.max_range) {
            let facts = world.combat_facts_for(shot.weapon).filter(|_| world.creatures.black_ops);
            let damage = match facts {
                // Black Ops: by how far it flew, and by where it struck.
                Some(facts) => {
                    let place = match head {
                        Hit::Head => 2,
                        Hit::Neck => 3,
                        Hit::Torso | Hit::Knife => 4,
                        Hit::Limb => 12,
                    };
                    let scale = weapon_iw4::location_damage_scale(&facts.location_damage, place);
                    (crate::bullet::bullet_damage_at_distance(&facts, far) as f32 * scale) as i32
                }
                None if head == Hit::Head => shot.base_damage * 2,
                None => shot.base_damage,
            };
            hurt(world, tick, id, shot.attacker, damage, head);
            if let Some(pull) = pulls.iter_mut().find(|p| p.0 == shot.attacker) {
                pull.1 = true;
            }
        }
    }
    for (id, hit) in pulls {
        crate::zombies::leapers::fired(world, id, hit);
    }
}

/// The creature a rocket or a bolt flying `from`..`to` bursts on, and how much
/// of the way there it had come.
pub(crate) fn flown_into(world: &FrameWorld, attacker: ClientId, from: [f32; 3], to: [f32; 3]) -> Option<(u32, f32)> {
    if world.creatures.list.is_empty() || !world.publishes_snapshot() {
        return None;
    }
    let way = sub(to, from);
    let length = math_iw4::vec3_length(way);
    if length < 0.01 {
        return None;
    }
    let (id, far, _) = first_hit(world, attacker, from, way.map(|v| v / length), length)?;
    // Its near side.
    Some((id, (far - 12.0).max(0.0) / length))
}

/// Sticks a bolt that came down at `at` in the creature `id`.
pub(crate) fn stick(world: &mut FrameWorld, bolt: crate::ProjectileId, id: u32, at: [f32; 3]) {
    let Some(view) = world.creatures.list.iter().find(|c| c.view.id == id).map(|c| c.view) else {
        return;
    };
    let (sin, cos) = (-view.angles[1].to_radians()).sin_cos();
    let d = sub(at, view.origin);
    let on = [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos, d[2]];
    world.creatures.stuck.retain(|s| s.0 != bolt);
    world.creatures.stuck.push((bolt, id, on));
    diag::info!(Sim, "zombies: a bolt sticks in {:?} {id}", view.kind);
}

/// Where the bolt is by now, if it sticks in a creature: nowhere once that
/// has gone.
pub(crate) fn stuck_at(world: &mut FrameWorld, bolt: crate::ProjectileId) -> Option<Option<[f32; 3]>> {
    let &(_, id, on) = world.creatures.stuck.iter().find(|s| s.0 == bolt)?;
    let Some(view) = world.creatures.list.iter().find(|c| c.view.id == id).map(|c| c.view) else {
        world.creatures.stuck.retain(|s| s.0 != bolt);
        return Some(None);
    };
    let (sin, cos) = view.angles[1].to_radians().sin_cos();
    let o = view.origin;
    Some(Some([o[0] + on[0] * cos - on[1] * sin, o[1] + on[0] * sin + on[1] * cos, o[2] + on[2]]))
}

/// That bolt's own damage, apart from its blast.
pub(crate) fn struck(world: &mut FrameWorld, tick: Tick, id: u32, attacker: ClientId, damage: i32) {
    hurt(world, tick, id, attacker, damage, Hit::Limb);
}

/// Whether one of the dead stands this near `at`, no more than `high` above.
/// Every zombie on its feet, and where.
pub(crate) fn standing(world: &FrameWorld) -> Vec<(u32, [f32; 3])> {
    let list = world.creatures.list.iter();
    list.filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
        .map(|c| (c.view.id, c.view.origin))
        .collect()
}

pub(crate) fn stands_near(world: &FrameWorld, at: [f32; 3], reach: f32, high: f32) -> bool {
    world.creatures.list.iter().any(|c| {
        let o = c.view.origin;
        c.alive()
            && c.view.owner == NO_OWNER
            && c.view.kind.walks()
            && (o[0] - at[0]).hypot(o[1] - at[1]) <= reach
            && (-24.0..=high).contains(&(o[2] - at[2]))
    })
}

/// Whether a zombie stands in front of a claymore at `at`.
pub(crate) fn stands_before(world: &FrameWorld, at: [f32; 3], facing: [f32; 3]) -> bool {
    const RADIUS: f32 = 96.0;
    let eye = [at[0], at[1], at[2] + 8.0];
    world.creatures.list.iter().any(|c| {
        let d = sub(c.view.origin, at);
        let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
        c.alive()
            && c.view.owner == NO_OWNER
            && c.view.kind.walks()
            && flat < RADIUS
            && d[2].abs() < RADIUS
            && (flat < 20.0 || (d[0] * facing[0] + d[1] * facing[1]) / flat > 0.34)
            && clear_line(world, eye, [c.view.origin[0], c.view.origin[1], c.view.origin[2] + 32.0], 0.0)
    })
}

/// A knife swing; whether it struck a creature.
pub(crate) fn melee(
    world: &mut FrameWorld,
    tick: Tick,
    attacker: ClientId,
    from: [f32; 3],
    forward: [f32; 3],
    range: f32,
    damage: i32,
) -> bool {
    if !world.publishes_snapshot() {
        return false;
    }
    crate::zombies::secrets::stabbed(world, attacker, from, forward);
    if crate::zombies::screechers::fights_off(world, attacker) {
        return true;
    }
    let near = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner != attacker && c.view.kind != CreatureKind::PowerUp)
        .filter(|c| hunts(world, c.view.owner, c.view.team, attacker))
        .filter_map(|c| {
            let (_, tall) = c.view.kind.hull();
            let mid = [c.view.origin[0], c.view.origin[1], c.view.origin[2] + tall * 0.6];
            let d = sub(mid, from);
            let length = math_iw4::vec3_length(d).max(1.0);
            let facing = (d[0] * forward[0] + d[1] * forward[1] + d[2] * forward[2]) / length;
            (length < range + 20.0 && facing > 0.6 && clear_line(world, from, mid, 0.0))
                .then_some((c.view.id, length))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((id, _)) = near else {
        return false;
    };
    // One stab for a round 1 zombie, whatever gun the knife goes with.
    let damage = if crate::zombies::on(world) { damage.max(crate::zombies::knife_damage(world, attacker)) } else { damage };
    let bash = crate::zombies::shields::bashes(world, attacker);
    let damage = if bash { damage.max(crate::zombies::shields::BASH_DAMAGE) } else { damage };
    hurt(world, tick, id, attacker, damage, Hit::Knife);
    if bash {
        crate::zombies::shields::bashed(world, tick, attacker);
    }
    true
}

/// Shangri-La's spikemore: spears into every zombie in front of it.
fn spear(world: &mut FrameWorld, tick: Tick, blast: &ExplosionBlast, facing: [f32; 2]) {
    const REACH: f32 = 200.0;
    /// Seventy degrees to either side.
    const WIDE: f32 = 0.342;
    const SPEAR: i32 = 1_500;
    let struck: Vec<u32> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.owner == NO_OWNER && c.view.kind.walks())
        .filter(|c| {
            let d = sub(c.view.origin, blast.origin);
            let flat = d[0].hypot(d[1]).max(1.0);
            math_iw4::vec3_length(d) < REACH
                && (d[0] * facing[0] + d[1] * facing[1]) / flat >= WIDE
        })
        .map(|c| c.view.id)
        .collect();
    for id in &struck {
        let spears = 2 + i32::from(world.combat_rng_mut().next_index(10) == 0);
        hurt(world, tick, *id, blast.attacker, SPEAR * spears, Hit::Torso);
    }
    crate::zombies::speared(world, tick, blast.origin, blast.attacker, struck.len());
}

/// An explosion's share for the creatures around it.
pub(crate) fn blast(world: &mut FrameWorld, tick: Tick, blast: &ExplosionBlast) {
    if world.zombies.is_some() && world.publishes_snapshot() {
        crate::zombies::secrets::heard(world, blast.weapon, (blast.origin, None));
        crate::zombies::gear::blown(world, blast);
        crate::zombies::hedges::blown(world, blast);
    }
    if let Some(facing) = blast.facing
        && world.zombies.is_some()
        && world.weapon_script_name(blast.weapon).starts_with("spikemore")
    {
        spear(world, tick, blast, facing);
        return;
    }
    if world.creatures.list.is_empty() || blast.radius <= 0.0 {
        return;
    }
    let caught: Vec<_> = world
        .creatures
        .list
        .iter()
        .filter(|c| c.alive() && c.view.kind != CreatureKind::PowerUp)
        .filter_map(|c| {
            let (_, tall) = c.view.kind.hull();
            let mid = [c.view.origin[0], c.view.origin[1], c.view.origin[2] + tall * 0.5];
            let d = math_iw4::vec3_length(sub(mid, blast.origin));
            let up = [blast.origin[0], blast.origin[1], blast.origin[2] + 8.0];
            (d < blast.radius && clear_line(world, up, mid, 0.0)).then(|| {
                let share = 1.0 - d / blast.radius;
                let damage = blast.outer_damage + (blast.inner_damage - blast.outer_damage) * share;
                (c.view.id, damage as i32)
            })
        })
        .collect();
    for (id, damage) in caught {
        if !world.creatures.black_ops {
            hurt(world, tick, id, blast.attacker, damage, Hit::Torso);
            continue;
        }
        // Black Ops: later rounds take more from anything that explodes.
        let round = crate::zombies::round(world);
        let more = world.combat_rng_mut().next_index(100) as i32;
        let name = world.weapon_script_name(blast.weapon);
        let extra = if name.contains("claymore") {
            round * (100 + more)
        } else if name.contains("grenade") || name.contains("semtex") {
            round + 100 + more
        } else {
            round * more
        };
        hurt(world, tick, id, blast.attacker, damage + extra, Hit::Limb);
    }
}

pub(crate) fn advance(world: &mut FrameWorld, tick: Tick) {
    if !world.publishes_snapshot() {
        return;
    }
    let now = crate::level_time_ms(tick);
    advance_packs(world, now);
    if world.creatures.list.is_empty() {
        return;
    }
    let dt = crate::MATCH_TICK_MS as f32 * 0.001;
    let ids: Vec<u32> = world.creatures.list.iter().map(|c| c.view.id).collect();
    for id in ids {
        let Some(at) = world.creatures.list.iter().position(|c| c.view.id == id) else {
            continue;
        };
        let mut body = world.creatures.list[at].clone();
        if let Some(gone) = body.gone_at_ms {
            if now >= gone {
                take_away(world, id);
            }
            continue;
        }
        match body.view.kind {
            CreatureKind::Dog
            | CreatureKind::Zombie
            | CreatureKind::HellHound
            | CreatureKind::Crawler
            | CreatureKind::Burner
            | CreatureKind::Shrieker
            | CreatureKind::Astronaut
            | CreatureKind::Thief
            | CreatureKind::Director
            | CreatureKind::Turned
            | CreatureKind::Small
            | CreatureKind::Monkey
            | CreatureKind::Brutus
            | CreatureKind::Leaper
            | CreatureKind::Screecher
            | CreatureKind::Avogadro
            | CreatureKind::Ghost
            | CreatureKind::Panzer
            | CreatureKind::Sloth => {
                advance_walker(world, tick, &mut body, now, dt);
            }
            CreatureKind::PowerUp => {
                if crate::zombies::advance_power_up(world, tick, &body, now) {
                    take_away(world, id);
                }
                continue;
            }
            CreatureKind::RcXd => advance_rcxd(world, tick, &mut body, now, dt),
            CreatureKind::HunterKiller => advance_hunter(world, tick, &mut body, now, dt),
        }
        if let Some(slot) = world.creatures.list.iter_mut().find(|c| c.view.id == id) {
            *slot = body;
        }
    }
    let mut list = std::mem::take(&mut world.creatures.list);
    spread(&mut list);
    keep_off(world, &mut list);
    for body in &list {
        if let Some(number) = world.gentity_number(model_id(CREATURE_MODEL_KIND, body.view.id)) {
            world.set_script_mover_origin(number, body.view.origin);
        }
    }
    world.creatures.list = list;
}

// ---------------------------------------------------------------------------
// Attack Dogs
// ---------------------------------------------------------------------------

/// Whether this map has paths for dogs to run.
pub(crate) fn has_paths(world: &FrameWorld) -> bool {
    !world.creatures.nav.nodes.is_empty()
}

pub(crate) fn call_dogs(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    if !has_paths(world) || !world.creatures.packs.is_empty() {
        return false;
    }
    let now = crate::level_time_ms(tick);
    let team = world.client_meta(id).map_or(0, |m| m.client_state_team);
    world.creatures.packs.push(DogPack {
        owner: id,
        team,
        ends_at_ms: now + killstreaks::DOGS_DURATION_MS,
        next_ms: now,
    });
    diag::info!(Sim, "killstreak: client {} calls the attack dogs", id.0);
    true
}

/// Keeps each pack at strength: a dog at a time, from a spawn point no enemy
/// can see and none stands near.
fn advance_packs(world: &mut FrameWorld, now: i32) {
    let mut packs = std::mem::take(&mut world.creatures.packs);
    packs.retain(|p| now < p.ends_at_ms);
    for pack in &mut packs {
        let running = world
            .creatures
            .list
            .iter()
            .filter(|c| c.alive() && c.view.kind == CreatureKind::Dog && c.view.owner == pack.owner)
            .count();
        if now < pack.next_ms || running >= killstreaks::DOGS_AT_ONCE {
            continue;
        }
        pack.next_ms = now + killstreaks::DOGS_GAP_MS;
        let enemies: Vec<_> = world
            .client_ids_sorted()
            .into_iter()
            .filter(|&id| alive(world, id) && hunts(world, pack.owner, pack.team, id))
            .filter_map(|id| world.player(id).map(|ps| ps.origin))
            .collect();
        let spots: Vec<_> = world
            .authored_spawn_origins()
            .into_iter()
            .filter(|s| {
                enemies.iter().all(|e| {
                    let up = |p: [f32; 3]| [p[0], p[1], p[2] + 50.0];
                    dist2_xy(*s, *e) > 500.0 * 500.0 && !clear_line(world, up(*s), up(*e), 0.0)
                })
            })
            .collect();
        let spots = if spots.is_empty() { world.authored_spawn_origins() } else { spots };
        if spots.is_empty() {
            continue;
        }
        let pick = world.combat_rng_mut().next_index(spots.len());
        let at = spots[pick];
        let body = CreatureBody {
            view: Creature {
                kind: CreatureKind::Dog,
                owner: pack.owner,
                team: pack.team,
                origin: at,
                ..Creature::default()
            },
            health: killstreaks::DOG_HEALTH,
            speed: killstreaks::DOG_SPEED,
            damage: killstreaks::DOG_DAMAGE,
            expires_at_ms: pack.ends_at_ms,
            started_ms: now,
            ..CreatureBody::default()
        };
        let _ = spawn(world, body);
    }
    world.creatures.packs = packs;
}

// ---------------------------------------------------------------------------
// RC-XD
// ---------------------------------------------------------------------------

const RCXD_EYE: f32 = 40.0;
const RCXD_BACK: f32 = 100.0;

/// Sets the car down in front of the player and hands them its camera; a
/// bot's drives itself.
pub(crate) fn launch_rcxd(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    if world.client_meta(id).is_none_or(|m| m.remote_missile.is_some()) {
        return false;
    }
    let Some(ps) = world.player(id).copied() else {
        return false;
    };
    let bot = world.client_meta(id).is_some_and(|m| crate::rules::is_bot_name(&m.name));
    if bot && !has_paths(world) {
        return false;
    }
    let now = crate::level_time_ms(tick);
    let yaw = ps.viewangles[1];
    let (forward, _, _) = math_iw4::angle_vectors([0.0, yaw, 0.0]);
    let lift = [ps.origin[0], ps.origin[1], ps.origin[2] + 20.0];
    let ahead = along(lift, forward, 48.0);
    let origin = if clear_line(world, lift, ahead, 10.0) { ahead } else { lift };
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::RcXd,
            owner: id,
            team: world.client_meta(id).map_or(0, |m| m.client_state_team),
            origin,
            angles: [0.0, yaw],
            ..Creature::default()
        },
        health: killstreaks::RCXD_HEALTH,
        speed: killstreaks::RCXD_SPEED,
        expires_at_ms: now + killstreaks::RCXD_DURATION_MS,
        started_ms: now,
        ..CreatureBody::default()
    };
    if !bot {
        let camera = along([origin[0], origin[1], origin[2] + RCXD_EYE], forward, -RCXD_BACK);
        let Some((projectile, entnum)) = crate::killstreaks_mw2::ride_camera(world, tick, id, camera, forward) else {
            return false;
        };
        world.client_meta_mut(id).remote_missile = Some(RemoteMissile {
            projectile,
            entnum,
            angles: [14.0, yaw, 0.0],
            view: crate::match_state::RIDE_VIEW_RCXD,
            ..RemoteMissile::default()
        });
    }
    diag::info!(Sim, "killstreak: client {} RC-XD at {origin:?}", id.0);
    spawn(world, body).is_some()
}

/// The ride's car, driven by the stick: its owner's next move.
pub(crate) fn steer_rcxd(world: &mut FrameWorld, id: ClientId, cmd: &playerstate_iw4::UserCmd) {
    if let Some(body) = world
        .creatures
        .list
        .iter_mut()
        .find(|c| c.alive() && c.view.kind == CreatureKind::RcXd && c.view.owner == id)
    {
        // Kept in the unused third of the velocity until its tick.
        body.velocity[2] = f32::from(cmd.forwardmove) / 127.0;
    }
}

fn advance_rcxd(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, now: i32, dt: f32) {
    let owner = body.view.owner;
    let link = world
        .client_meta(owner)
        .and_then(|m| m.remote_missile)
        .filter(|link| link.view == crate::match_state::RIDE_VIEW_RCXD);
    let bot = world.client_meta(owner).is_some_and(|m| crate::rules::is_bot_name(&m.name));
    let fire = link.is_some_and(|l| l.armed && l.attack);
    if now >= body.expires_at_ms || fire || (link.is_none() && !bot) {
        kill(world, tick, body, now);
        leave_rcxd(world, owner);
        return;
    }
    if let Some(mut link) = link {
        let throttle = body.velocity[2];
        let speed = (body.velocity[0].powi(2) + body.velocity[1].powi(2)).sqrt();
        let want = body.speed * throttle.abs();
        let speed = if want > speed {
            (speed + killstreaks::RCXD_ACCEL * dt).min(want)
        } else {
            (speed - killstreaks::RCXD_ACCEL * 1.5 * dt).max(want)
        };
        if throttle.abs() > 0.1 || speed > 20.0 {
            body.view.angles[1] = turn(body.view.angles[1], link.angles[1], 260.0 * dt);
        }
        let (forward, _, _) = math_iw4::angle_vectors([0.0, body.view.angles[1], 0.0]);
        let sign = if throttle < -0.1 { -1.0 } else { 1.0 };
        body.velocity[0] = forward[0] * speed * sign;
        body.velocity[1] = forward[1] * speed * sign;
        drive(world, body, dt);
        let yaw = link.angles[1];
        let (look, _, _) = math_iw4::angle_vectors([0.0, yaw, 0.0]);
        let eye = [body.view.origin[0], body.view.origin[1], body.view.origin[2] + RCXD_EYE];
        let back = along(eye, look, -RCXD_BACK);
        let hit = world.trace_world(eye, back, [-4.0; 3], [4.0; 3], SOLID);
        let camera = lerp(eye, back, hit.fraction.clamp(0.0, 1.0));
        link.angles[0] = link.angles[0].clamp(-10.0, 40.0);
        crate::killstreaks_mw2::move_camera(world, link.entnum, camera, now, dt);
        world.client_meta_mut(owner).remote_missile = Some(link);
        return;
    }
    if now >= body.think_at_ms || !body.target.is_some_and(|t| alive(world, t)) {
        body.target = nearest_target(world, body, now);
        body.think_at_ms = now + THINK_MS;
    }
    let Some(target) = body.target else {
        return;
    };
    walk(world, tick, body, target, now, dt);
    if world
        .player(target)
        .is_some_and(|ps| dist2_xy(ps.origin, body.view.origin) < 90.0 * 90.0 && (ps.origin[2] - body.view.origin[2]).abs() < 72.0)
    {
        kill(world, tick, body, now);
    }
}

/// Moves the car along its velocity: up kerbs and steps, sliding on walls.
fn drive(world: &FrameWorld, body: &mut CreatureBody, dt: f32) {
    let at = body.view.origin;
    let step = [body.velocity[0] * dt, body.velocity[1] * dt];
    let lifted = [at[0], at[1], at[2] + 18.0];
    let mut from = lifted;
    for delta in [[step[0], step[1]], [step[0], 0.0], [0.0, step[1]]] {
        let to = [lifted[0] + delta[0], lifted[1] + delta[1], lifted[2]];
        if clear_line(world, lifted, to, 9.0) {
            from = to;
            break;
        }
    }
    if from == lifted {
        body.velocity[0] *= 0.2;
        body.velocity[1] *= 0.2;
    }
    body.view.origin = [from[0], from[1], at[2]];
    settle(world, body, dt);
}

fn leave_rcxd(world: &mut FrameWorld, owner: ClientId) {
    let now_link = world.client_meta(owner).and_then(|m| m.remote_missile);
    if let Some(link) = now_link.filter(|l| l.view == crate::match_state::RIDE_VIEW_RCXD) {
        world.remove_projectile_by_number(link.entnum);
        world.client_meta_mut(owner).remote_missile = None;
    }
}

// ---------------------------------------------------------------------------
// Hunter Killer
// ---------------------------------------------------------------------------

pub(crate) fn launch_hunter(world: &mut FrameWorld, tick: Tick, id: ClientId) -> bool {
    let Some(ps) = world.player(id).copied() else {
        return false;
    };
    let now = crate::level_time_ms(tick);
    let (forward, _, _) = math_iw4::angle_vectors([0.0, ps.viewangles[1], 0.0]);
    let eye = [ps.origin[0], ps.origin[1], ps.origin[2] + ps.view_height_current];
    let body = CreatureBody {
        view: Creature {
            kind: CreatureKind::HunterKiller,
            owner: id,
            team: world.client_meta(id).map_or(0, |m| m.client_state_team),
            origin: along(eye, forward, 24.0),
            angles: [-45.0, ps.viewangles[1]],
            ..Creature::default()
        },
        health: killstreaks::HUNTER_KILLER_HEALTH,
        speed: killstreaks::HUNTER_KILLER_SPEED,
        expires_at_ms: now + killstreaks::HUNTER_KILLER_DURATION_MS,
        started_ms: now,
        velocity: along([0.0, 0.0, 260.0], forward, 260.0),
        ..CreatureBody::default()
    };
    diag::info!(Sim, "killstreak: client {} throws a Hunter Killer", id.0);
    spawn(world, body).is_some()
}

/// Up over the thrower, round in a circle until it sees an enemy, then down
/// on them.
fn advance_hunter(world: &mut FrameWorld, tick: Tick, body: &mut CreatureBody, now: i32, dt: f32) {
    let at = body.view.origin;
    if now >= body.expires_at_ms {
        kill(world, tick, body, now);
        return;
    }
    let age = now - body.started_ms;
    if age > killstreaks::HUNTER_KILLER_CLIMB_MS && now >= body.think_at_ms {
        body.think_at_ms = now + 200;
        body.target = world
            .client_ids_sorted()
            .into_iter()
            .filter(|&id| alive(world, id) && hunts(world, body.view.owner, body.view.team, id))
            .filter_map(|id| {
                let ps = world.player(id)?;
                let chest = [ps.origin[0], ps.origin[1], ps.origin[2] + 40.0];
                let d = math_iw4::vec3_length(sub(chest, at));
                (d < killstreaks::HUNTER_KILLER_SIGHT && clear_line(world, at, chest, 0.0)).then_some((id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
            .or(body.target.filter(|&t| alive(world, t)));
    }
    let goal = body.target.and_then(|t| world.player(t)).map(|ps| [ps.origin[0], ps.origin[1], ps.origin[2] + 36.0]);
    let want = match goal {
        Some(goal) => {
            let d = sub(goal, at);
            let length = math_iw4::vec3_length(d).max(1.0);
            along([0.0; 3], d, body.speed / length)
        }
        None if age < killstreaks::HUNTER_KILLER_CLIMB_MS => {
            along(body.velocity, [0.0, 0.0, 1.0], 500.0 * dt)
        }
        None => {
            let turn = (now as f32) * 0.0012;
            [turn.cos() * 420.0, turn.sin() * 420.0, 0.0]
        }
    };
    body.velocity = lerp(body.velocity, want, (dt * 5.0).min(1.0));
    let to = along(at, body.velocity, dt);
    let hit = world.trace_world(at, to, [-3.0; 3], [3.0; 3], SOLID);
    body.view.origin = lerp(at, to, hit.fraction.clamp(0.0, 1.0));
    let flat = (body.velocity[0].powi(2) + body.velocity[1].powi(2)).sqrt();
    body.view.angles = [
        -body.velocity[2].atan2(flat).to_degrees(),
        body.velocity[1].atan2(body.velocity[0]).to_degrees(),
    ];
    let reached = goal.is_some_and(|g| math_iw4::vec3_length(sub(g, body.view.origin)) < 60.0);
    if reached || (hit.fraction < 1.0 && goal.is_some()) {
        kill(world, tick, body, now);
    } else if hit.fraction < 1.0 {
        // Under a roof: turn back the way it came.
        body.velocity = [-body.velocity[0], -body.velocity[1], -body.velocity[2].abs() * 0.3];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_leads_to_the_goal_and_respects_one_way_drops() {
        // 0 - 1 - 2, and a drop from 2 down to 3 that nobody can climb back.
        let nodes = vec![[0.0; 3], [50.0, 0.0, 0.0], [100.0, 0.0, 0.0], [150.0, 0.0, -100.0]];
        let edges = [(0, 1), (1, 0), (1, 2), (2, 1), (2, 3)];
        let nav = CreatureNav::new(1, nodes, edges.into_iter().map(|(a, b)| (a, b, 50.0)));
        assert_eq!(nav.field(3), [1, 2, 3, 3]);
        assert_eq!(nav.field(0), [0, 0, 1, u16::MAX]);
        assert_eq!(nav.nearest([98.0, 4.0, 2.0]), Some(2));
    }

    #[test]
    fn rays_meet_bodies_and_heads() {
        let zombie = Creature { kind: CreatureKind::Zombie, origin: [100.0, 0.0, 0.0], ..Creature::default() };
        let x = [1.0, 0.0, 0.0];
        assert_eq!(ray_hit(&zombie, [0.0, 0.0, 30.0], x, 500.0), Some((100.0, Hit::Torso)));
        assert_eq!(ray_hit(&zombie, [0.0, 0.0, 64.0], x, 500.0), Some((100.0, Hit::Head)));
        assert_eq!(ray_hit(&zombie, [0.0, 30.0, 30.0], x, 500.0), None);
        assert_eq!(ray_hit(&zombie, [0.0, 0.0, 30.0], [-1.0, 0.0, 0.0], 500.0), None);
        assert_eq!(ray_hit(&zombie, [0.0, 0.0, 30.0], x, 50.0), None);
    }

    #[test]
    fn turning_takes_the_short_way() {
        assert_eq!(turn(350.0, 10.0, 90.0), 10.0);
        assert_eq!(turn(10.0, 350.0, 5.0), 5.0);
    }

    #[test]
    fn tags_survive_the_wire() {
        for tag in 0..5 {
            assert_eq!(CreatureKind::from_wire_tag(tag).wire_tag(), tag);
        }
        for tag in 0..7 {
            assert_eq!(CreatureAnim::from_wire_tag(tag).wire_tag(), tag);
        }
    }
}

//! Sandbox map files: `Maps/<name>.json` (see `sandbox_maps_dir`). A map is a
//! host zone (sky, sun, materials), boxes of world geometry, props placed at
//! start, and spawns. Missing fields take their defaults, so a file can be as
//! small as `{"blocks": [...]}`.

use serde::{Deserialize, Serialize};

pub use asset_transport::{
    SANDBOX_DEFAULT_HOST, SANDBOX_DEFAULT_MAP, list_sandbox_maps, sandbox_map_name,
    sandbox_map_path, sandbox_maps_dir, sandbox_data_dir, sandbox_map_picture_path, migrate_legacy_sandbox_maps, migrate_sandbox_maps_from, sandbox_zone_for_map,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SandboxMap {
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub props: Vec<PlacedProp>,
    #[serde(default)]
    pub spawns: Vec<Spawn>,
    /// Boxes of the host map's own world pasted in: its buildings, walls and
    /// floors, drawn with their baked lighting and solid with their brushes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// Skate 3 parks placed in the map ([`super::skatepark`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parks: Vec<ParkPlacement>,
    /// Keep the host's own static models (furniture, trees, clutter) that
    /// stand inside the pieces: a copy of a retail map keeps its detail.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host_models: bool,
    /// Changes to the host's own models (hidden, moved, turned, sized).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub host_edits: Vec<HostModelEdit>,
    /// Game-mode objectives: Domination flags, bomb sites, the S&D bomb.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<Objective>,
    /// Weapons lying in the map that come back after they are taken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pickups: Vec<Pickup>,
    /// Boxes that kill or teleport a player who walks into them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<Volume>,
    /// Lamps: coloured point lights drawn over the map's own lighting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    /// Looping effects (fire, smoke, sparks) of the host's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// Looping sounds (the host's sound aliases) heard near a point.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<SoundLoop>,
    /// The map's own match rules, over each mode's defaults.
    #[serde(default, skip_serializing_if = "MapSettings::is_default")]
    pub settings: MapSettings,
}

/// A map's match rules: unset ones are the mode's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapSettings {
    /// Points to win (kills in Free-for-all; team score in team modes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_limit: Option<i32>,
    /// Minutes a match lasts (not Demolition's or S&D's rounds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit: Option<f32>,
    /// Guns everyone starts with, over their class's (script names).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<String>,
    /// The map's own Environment (weather, snow, fog, grade, time of day),
    /// as the `env` panel's `key = value` pairs. It is the map's look until a
    /// player saves their own under Settings/Environment.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub environment: std::collections::BTreeMap<String, String>,
    /// Listed with the multiplayer maps (Create Game, PLAY) as well as in
    /// Sandbox, and played there like any map in any mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiplayer: bool,
}

impl MapSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A looping effect at a point, by the effect's name (`fire/firelp_med_pm`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub fx: String,
    pub origin: [f32; 3],
    /// IW4 angles; pitch -90 points the effect straight up.
    #[serde(default)]
    pub angles: [f32; 3],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// A looping sound heard around a point, by its sound alias.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SoundLoop {
    pub alias: String,
    pub origin: [f32; 3],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// A point light at `origin` reaching `radius` units, `colour` (0 to 1 each)
/// times `intensity`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub origin: [f32; 3],
    #[serde(default = "default_light_radius")]
    pub radius: f32,
    #[serde(default = "default_light_colour")]
    pub colour: [f32; 3],
    #[serde(default = "default_light_intensity")]
    pub intensity: f32,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

pub const LIGHT_RADIUS: f32 = 384.0;
pub const LIGHT_COLOUR: [f32; 3] = [1.0, 0.85, 0.6];
pub const LIGHT_INTENSITY: f32 = 1.5;

fn default_light_radius() -> f32 {
    LIGHT_RADIUS
}

fn default_light_colour() -> [f32; 3] {
    LIGHT_COLOUR
}

fn default_light_intensity() -> f32 {
    LIGHT_INTENSITY
}

impl Light {
    pub fn new(origin: [f32; 3]) -> Self {
        Self { origin, radius: LIGHT_RADIUS, colour: LIGHT_COLOUR, intensity: LIGHT_INTENSITY, group: String::new() }
    }
}

/// What an objective is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    /// A Domination flag (A, B, C...).
    #[default]
    Flag,
    /// A Demolition / Search and Destroy bomb site (A or B).
    BombSite,
    /// Where Search and Destroy's bomb lies at the start.
    Bomb,
    /// Capture the Flag: the Allies' flag (and where they score).
    CtfAllies,
    /// Capture the Flag: the Axis' flag.
    CtfAxis,
    /// Headquarters: a place the HQ can come up.
    HqRadio,
}

impl ObjectiveKind {
    pub const ALL: [Self; 6] = [Self::Flag, Self::BombSite, Self::Bomb, Self::CtfAllies, Self::CtfAxis, Self::HqRadio];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flag => "Domination flag",
            Self::BombSite => "Bomb site",
            Self::Bomb => "S&D bomb",
            Self::CtfAllies => "CTF flag (Allies)",
            Self::CtfAxis => "CTF flag (Axis)",
            Self::HqRadio => "HQ spot",
        }
    }
}

/// A game-mode objective standing on the ground at `origin`. `label` is its
/// letter (`a`, `b`, `c`); empty takes the next free one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Objective {
    pub kind: ObjectiveKind,
    pub origin: [f32; 3],
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Facing, for a bomb site's crate.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub yaw: f32,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// A weapon lying at `origin`, back `respawn` seconds after it is taken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pickup {
    /// The weapon's script name, e.g. `ak47_mp`.
    pub weapon: String,
    pub origin: [f32; 3],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub yaw: f32,
    #[serde(default = "default_respawn", skip_serializing_if = "is_default_respawn")]
    pub respawn: f32,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

pub const PICKUP_RESPAWN: f32 = 30.0;

fn default_respawn() -> f32 {
    PICKUP_RESPAWN
}

fn is_default_respawn(value: &f32) -> bool {
    *value == PICKUP_RESPAWN
}

/// What a volume does to a player inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeKind {
    /// Kills (a pit, deep water, out of bounds).
    #[default]
    Kill,
    /// Moves the player to `to`.
    Teleport,
    /// Throws the player along `to` (a jump pad); `to` is a velocity.
    Push,
    /// Does its actions when a player walks in.
    Trigger,
    /// Bots: a way from this box to `to` the walk grid misses (a gap to
    /// jump, a ledge to climb); bots run at it and jump.
    BotLink,
    /// Bots keep out of it.
    BotAvoid,
    /// Pressing use in it sets the moving props of a folder (`moves`) going:
    /// a switch, a lever, a doorbell.
    Button,
    /// Hurts whoever stands in it, `damage` a second: lava, fire, gas.
    Hurt,
}

impl VolumeKind {
    pub const ALL: [Self; 8] = [Self::Kill, Self::Hurt, Self::Teleport, Self::Push, Self::Trigger, Self::Button, Self::BotLink, Self::BotAvoid];

    /// Only bots read it.
    pub fn for_bots(self) -> bool {
        matches!(self, Self::BotLink | Self::BotAvoid)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Kill => "Kill volume",
            Self::Teleport => "Teleporter",
            Self::Push => "Jump pad",
            Self::Trigger => "Trigger",
            Self::BotLink => "Bot link",
            Self::BotAvoid => "Bot avoid",
            Self::Button => "Button",
            Self::Hurt => "Hurt volume",
        }
    }
}

/// An invisible box (`min` to `max`) that acts on players inside it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub kind: VolumeKind,
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// A teleporter's destination, a bot link's landing, or a jump pad's
    /// launch velocity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f32; 3]>,
    /// A bot link goes back too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_ways: bool,
    /// The way a teleported player faces.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub yaw: f32,
    /// A trigger's actions: a weapon it gives,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub give: String,
    /// whether it fills the player's health,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heal: bool,
    /// and the prop folder whose moving props it sets going.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub moves: String,
    /// A hurt volume's damage a second (100 is a full life).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damage: f32,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// Which of the host's model lists a model is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostModelKind {
    /// A static model (furniture, trees, clutter).
    Static,
    /// A script model (vehicles and other destructibles), drawn only.
    Script,
    /// A group of the host's world brushes and the triangles drawn on them
    /// (walls, sheds, fences), named by its first brush.
    World,
}

/// One change to a host model, by its place in the host's list. `model`
/// names it so an edit made against another version of the map is skipped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostModelEdit {
    pub kind: HostModelKind,
    pub index: usize,
    pub model: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<[f32; 3]>,
    /// IW4 angles: pitch, yaw, roll.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angles: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
}

/// A converted Skate 3 map (`skate`, e.g. `MaloofMoneyCup`) with its origin
/// at `origin` (IW4 units) and turned `yaw` degrees about z.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkPlacement {
    pub skate: String,
    pub origin: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
    /// Pave the park's footprint at its floor where it has no ground of its
    /// own (a park on a plaza). Off for a whole district, whose own terrain
    /// is the ground: its holes (ground Skate drew only as tree canopy) are
    /// drawn from its collision instead.
    #[serde(default = "fill_ground", skip_serializing_if = "is_fill_ground")]
    pub fill: bool,
    /// Keep only `[x0, z0, x1, z1]` of the Skate map (its own metres, x and
    /// z of its Y-up axes) and wall that in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f32; 4]>,
}

fn fill_ground() -> bool {
    true
}

fn is_fill_ground(fill: &bool) -> bool {
    *fill
}

/// A box of the host's world (`from` to `to`) moved by `offset`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub offset: [f32; 3],
}

impl Piece {
    pub fn contains(&self, p: [f32; 3], slack: f32) -> bool {
        (0..3).all(|a| p[a] >= self.from[a] - slack && p[a] <= self.to[a] + slack)
    }

    pub fn moved(&self, p: [f32; 3]) -> [f32; 3] {
        [0, 1, 2].map(|a| p[a] + self.offset[a])
    }
}

fn default_host() -> String {
    SANDBOX_DEFAULT_HOST.to_owned()
}

/// An axis-aligned box of world geometry. `look` is a named look (`grass`,
/// `concrete`, `plaster`, `metal`, `brick`, `wood`, `asphalt`, `dirt`) or any
/// world material of the host, with or without its `wc/` prefix.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub look: String,
    /// A ramp instead of a box: `+x`, `-x`, `+y` or `-y` names the side its
    /// top rises to; the opposite side sits flush with `min[2]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<String>,
    /// Drawn but never collided with: painted markings, window bands.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ghost: bool,
    /// Climbable: its sides are a ladder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ladder: bool,
    /// A shape other than a box or ramp, filling the box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Looks for single sides, by `top`, `bottom`, `+x`, `-x`, `+y`, `-y`.
    /// Setting `bottom` draws a box's underside at any elevation.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub sides: std::collections::BTreeMap<String, String>,
    /// How big the texture is drawn (1 as the material has it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_scale: Option<f32>,
    /// A colour the block's look is tinted by (0 to 1 each).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<[f32; 3]>,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Terrain: heights above `min[2]` at the corners of an n × n grid over
    /// the box, row by row from `min` ((n + 1)² of them). Empty: flat at
    /// the top.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heights: Vec<f32>,
}

/// A terrain triangle: its corners and their normals.
pub type TerrainTri = ([[f32; 3]; 3], [[f32; 3]; 3]);

/// Cells a side of new terrain has.
pub const TERRAIN_CELLS: usize = 16;

/// A block's shape besides a box or ramp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Steps rising toward the side `ramp` names (`+x` when it names none).
    Stairs,
    /// An upright cylinder (an ellipse in a box that is not square).
    Cylinder,
    /// Two pillars and a rounded top over an opening through the box's
    /// short side.
    Arch,
    /// A ball (an egg in a box that is not a cube).
    Sphere,
    /// Ground shaped by a grid of heights over the box (`Block::heights`).
    Terrain,
}

impl Shape {
    pub const ALL: [Self; 5] = [Self::Stairs, Self::Cylinder, Self::Arch, Self::Sphere, Self::Terrain];

    pub fn label(self) -> &'static str {
        match self {
            Self::Stairs => "Stairs",
            Self::Cylinder => "Cylinder",
            Self::Arch => "Arch",
            Self::Sphere => "Sphere",
            Self::Terrain => "Terrain",
        }
    }
}

/// The sides a block's looks can be set for, in the order `side_index`
/// numbers them.
pub const SIDES: [&str; 6] = ["top", "+x", "-x", "+y", "-y", "bottom"];

/// Which of [`SIDES`] a face with this outward normal is.
pub fn side_index(normal: [f32; 3]) -> usize {
    let axis = (0..3).max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(2);
    match (axis, normal[axis] >= 0.0) {
        (2, true) => 0,
        (2, false) => 5,
        (0, true) => 1,
        (0, false) => 2,
        (1, true) => 3,
        _ => 4,
    }
}

/// Sides of a cylinder.
pub const CYLINDER_SIDES: usize = 16;

/// A ramp's rise: the horizontal axis (0 or 1) and whether it rises toward
/// that axis's positive side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rise {
    pub axis: usize,
    pub positive: bool,
}

impl Block {
    /// A ramp's rise. A shaped block is no ramp: its `ramp` only names a
    /// direction (the way stairs climb).
    pub fn rise(&self) -> Option<Rise> {
        if self.shape.is_some() {
            return None;
        }
        self.direction()
    }

    /// The side `ramp` names, whatever the shape.
    pub fn direction(&self) -> Option<Rise> {
        let ramp = self.ramp.as_deref()?.trim().to_ascii_lowercase();
        let (positive, axis) = match ramp.as_str() {
            "+x" | "x" => (true, 0),
            "-x" => (false, 0),
            "+y" | "y" => (true, 1),
            "-y" => (false, 1),
            _ => return None,
        };
        Some(Rise { axis, positive })
    }

    /// The boxes a block is built from: stairs and an arch are boxes of
    /// their own; anything else is itself.
    pub fn parts(&self) -> Vec<Block> {
        let plain = |min: [f32; 3], max: [f32; 3]| Block { min, max, shape: None, ramp: None, ..self.clone() };
        let (lo, hi) = (self.min, self.max);
        let height = hi[2] - lo[2];
        match self.shape {
            Some(Shape::Stairs) => {
                let rise = self.direction().unwrap_or(Rise { axis: 0, positive: true });
                let a = rise.axis;
                let steps = ((height / 16.0).round() as usize).clamp(2, 64);
                let run = (hi[a] - lo[a]) / steps as f32;
                (0..steps)
                    .map(|i| {
                        // Step `i` up from the low side.
                        let k = if rise.positive { i } else { steps - 1 - i };
                        let mut min = lo;
                        let mut max = hi;
                        min[a] = lo[a] + run * k as f32;
                        max[a] = lo[a] + run * (k + 1) as f32;
                        max[2] = lo[2] + height * (i + 1) as f32 / steps as f32;
                        plain(min, max)
                    })
                    .collect()
            }
            Some(Shape::Arch) => {
                // Spans the longer side; the opening goes through the other.
                let a = if hi[0] - lo[0] >= hi[1] - lo[1] { 0 } else { 1 };
                let width = hi[a] - lo[a];
                let pillar = (width * 0.2).max(1.0);
                let r = (width - 2.0 * pillar) * 0.5;
                let crown = (height * 0.15).max(4.0);
                let spring = (hi[2] - crown - r).max(lo[2] + height * 0.3);
                let centre = lo[a] + width * 0.5;
                let mut parts = Vec::new();
                for (from, to) in [(lo[a], lo[a] + pillar), (hi[a] - pillar, hi[a])] {
                    let (mut min, mut max) = (lo, hi);
                    min[a] = from;
                    max[a] = to;
                    parts.push(plain(min, max));
                }
                const SLICES: usize = 16;
                let step = (width - 2.0 * pillar) / SLICES as f32;
                for i in 0..SLICES {
                    let from = lo[a] + pillar + step * i as f32;
                    let mid = from + step * 0.5 - centre;
                    let curve = r * (1.0 - (mid / r.max(1.0)).powi(2)).max(0.0).sqrt();
                    let bottom = (spring + curve).min(hi[2] - 1.0);
                    let (mut min, mut max) = (lo, hi);
                    min[a] = from;
                    max[a] = from + step;
                    min[2] = bottom;
                    parts.push(plain(min, max));
                }
                parts
            }
            // Built from its triangles instead.
            Some(Shape::Terrain) => Vec::new(),
            _ => vec![self.clone()],
        }
    }

    /// Terrain's grid: cells a side and the (n + 1)² corner heights.
    pub fn terrain_grid(&self) -> (usize, Vec<f32>) {
        let side = (self.heights.len() as f32).sqrt().round() as usize;
        if side >= 2 && side * side == self.heights.len() {
            return (side - 1, self.heights.clone());
        }
        let n = TERRAIN_CELLS;
        (n, vec![(self.max[2] - self.min[2]).max(1.0); (n + 1) * (n + 1)])
    }

    /// A terrain grid corner in the world.
    pub fn terrain_point(&self, n: usize, heights: &[f32], i: usize, j: usize) -> [f32; 3] {
        let x = self.min[0] + (self.max[0] - self.min[0]) * i as f32 / n as f32;
        let y = self.min[1] + (self.max[1] - self.min[1]) * j as f32 / n as f32;
        [x, y, self.min[2] + heights[j * (n + 1) + i]]
    }

    /// Terrain's ground height at (x, y) (inside its box).
    pub fn terrain_height_at(&self, x: f32, y: f32) -> f32 {
        let (n, h) = self.terrain_grid();
        let fx = ((x - self.min[0]) / (self.max[0] - self.min[0]).max(1.0) * n as f32).clamp(0.0, n as f32);
        let fy = ((y - self.min[1]) / (self.max[1] - self.min[1]).max(1.0) * n as f32).clamp(0.0, n as f32);
        let (i, j) = ((fx as usize).min(n - 1), (fy as usize).min(n - 1));
        let (tx, ty) = (fx - i as f32, fy - j as f32);
        let at = |i: usize, j: usize| h[j * (n + 1) + i];
        let low = at(i, j) * (1.0 - tx) + at(i + 1, j) * tx;
        let high = at(i, j + 1) * (1.0 - tx) + at(i + 1, j + 1) * tx;
        self.min[2] + low * (1.0 - ty) + high * ty
    }

    /// Terrain's triangles, each anticlockwise seen from outside, with
    /// smooth normals: the ground, and walls down to `min[2]` round its
    /// edges.
    pub fn terrain_tris(&self) -> Vec<TerrainTri> {
        let (n, h) = self.terrain_grid();
        let p = |i: usize, j: usize| self.terrain_point(n, &h, i, j);
        let cell = [(self.max[0] - self.min[0]) / n as f32, (self.max[1] - self.min[1]) / n as f32];
        let normal = |i: usize, j: usize| {
            let at = |i: usize, j: usize| h[j.min(n) * (n + 1) + i.min(n)];
            let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (cell[0].max(1.0) * ((i + 1).min(n) - i.saturating_sub(1)) as f32);
            let dy = (at(i, j + 1) - at(i, j.saturating_sub(1))) / (cell[1].max(1.0) * ((j + 1).min(n) - j.saturating_sub(1)) as f32);
            let len = (dx * dx + dy * dy + 1.0).sqrt();
            [-dx / len, -dy / len, 1.0 / len]
        };
        let mut tris = Vec::with_capacity(n * n * 2 + n * 8);
        for j in 0..n {
            for i in 0..n {
                let (a, b, c, d) = ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1));
                for [x, y, z] in [[a, b, c], [a, c, d]] {
                    tris.push(([p(x.0, x.1), p(y.0, y.1), p(z.0, z.1)], [normal(x.0, x.1), normal(y.0, y.1), normal(z.0, z.1)]));
                }
            }
        }
        // Walls: each edge's top points down to the floor, facing out.
        let z0 = self.min[2];
        let mut wall = |top0: [f32; 3], top1: [f32; 3], out: [f32; 3]| {
            if top0[2] - z0 < 0.5 && top1[2] - z0 < 0.5 {
                return;
            }
            let (b0, b1) = ([top0[0], top0[1], z0], [top1[0], top1[1], z0]);
            // Where an end meets the floor its triangle has no area.
            if top1[2] - z0 >= 0.5 {
                tris.push(([b0, b1, top1], [out; 3]));
            }
            if top0[2] - z0 >= 0.5 {
                tris.push(([b0, top1, top0], [out; 3]));
            }
        };
        for k in 0..n {
            wall(p(k, 0), p(k + 1, 0), [0.0, -1.0, 0.0]);
            wall(p(n, k), p(n, k + 1), [1.0, 0.0, 0.0]);
            wall(p(k + 1, n), p(k, n), [0.0, 1.0, 0.0]);
            wall(p(0, k + 1), p(0, k), [-1.0, 0.0, 0.0]);
        }
        tris
    }

    /// A cylinder's side planes `[n, d]` (inside is `n·p <= d`), each
    /// through two of its corners.
    pub fn cylinder_planes(&self) -> Vec<[f32; 4]> {
        let corners = self.cylinder_corners();
        (0..corners.len())
            .map(|k| {
                let (p0, p1) = (corners[k], corners[(k + 1) % corners.len()]);
                let edge = [p1[0] - p0[0], p1[1] - p0[1]];
                let len = (edge[0] * edge[0] + edge[1] * edge[1]).sqrt().max(1.0e-4);
                let n = [edge[1] / len, -edge[0] / len, 0.0];
                [n[0], n[1], 0.0, n[0] * p0[0] + n[1] * p0[1]]
            })
            .collect()
    }

    /// A cylinder's corners around its middle, anticlockwise from +x (x, y).
    pub fn cylinder_corners(&self) -> Vec<[f32; 2]> {
        let c = [(self.min[0] + self.max[0]) * 0.5, (self.min[1] + self.max[1]) * 0.5];
        let r = [(self.max[0] - self.min[0]) * 0.5, (self.max[1] - self.min[1]) * 0.5];
        (0..CYLINDER_SIDES)
            .map(|k| {
                let a = k as f32 / CYLINDER_SIDES as f32 * std::f32::consts::TAU;
                [c[0] + r[0] * a.cos(), c[1] + r[1] * a.sin()]
            })
            .collect()
    }

    /// A sphere's faces: quads from bottom to top, each anticlockwise seen
    /// from outside (the ones at the poles meet in a point).
    pub fn sphere_quads(&self) -> Vec<[[f32; 3]; 4]> {
        const RINGS: usize = 8;
        let c = [0, 1, 2].map(|a| (self.min[a] + self.max[a]) * 0.5);
        let r = [0, 1, 2].map(|a| (self.max[a] - self.min[a]) * 0.5);
        let point = |ring: usize, k: usize| {
            let lat = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * ring as f32 / RINGS as f32;
            let lon = std::f32::consts::TAU * k as f32 / CYLINDER_SIDES as f32;
            [c[0] + r[0] * lat.cos() * lon.cos(), c[1] + r[1] * lat.cos() * lon.sin(), c[2] + r[2] * lat.sin()]
        };
        let mut quads = Vec::with_capacity(RINGS * CYLINDER_SIDES);
        for ring in 0..RINGS {
            for k in 0..CYLINDER_SIDES {
                let k1 = (k + 1) % CYLINDER_SIDES;
                quads.push([point(ring, k), point(ring, k1), point(ring + 1, k1), point(ring + 1, k)]);
            }
        }
        quads
    }

    /// A sphere's faces as planes `[n, d]` (inside is `n·p <= d`).
    pub fn sphere_planes(&self) -> Vec<[f32; 4]> {
        let c = [0, 1, 2].map(|a| (self.min[a] + self.max[a]) * 0.5);
        self.sphere_quads()
            .iter()
            .filter_map(|q| {
                // The two corners that differ most span the face.
                let (a, b, d) = (q[0], q[1], q[2]);
                let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let e2 = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
                let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len < 1.0e-4 {
                    // A pole face: its other two corners.
                    return None;
                }
                n = n.map(|v| v / len);
                let mid = [0, 1, 2].map(|k| (q[0][k] + q[1][k] + q[2][k] + q[3][k]) * 0.25);
                // Outward: away from the middle.
                if (0..3).map(|k| n[k] * (mid[k] - c[k])).sum::<f32>() < 0.0 {
                    n = n.map(|v| -v);
                }
                Some([n[0], n[1], n[2], (0..3).map(|k| n[k] * mid[k]).sum::<f32>().max((0..3).map(|k| n[k] * a[k]).sum::<f32>())])
            })
            .collect()
    }

    /// The look of one side ([`SIDES`] order).
    pub fn side_look(&self, side: usize) -> &str {
        SIDES.get(side).and_then(|key| self.sides.get(*key)).map_or(self.look.as_str(), String::as_str)
    }

    /// The sloped top as a plane `[n, d]` (inside is `n·p <= d`).
    pub fn slope_plane(&self) -> Option<[f32; 4]> {
        let rise = self.rise()?;
        let run = self.max[rise.axis] - self.min[rise.axis];
        let height = self.max[2] - self.min[2];
        let sign = if rise.positive { 1.0 } else { -1.0 };
        let length = (run * run + height * height).sqrt().max(1.0e-3);
        let mut normal = [0.0; 3];
        normal[rise.axis] = -sign * height / length;
        normal[2] = run / length;
        let low = if rise.positive {
            self.min[rise.axis]
        } else {
            self.max[rise.axis]
        };
        Some([
            normal[0],
            normal[1],
            normal[2],
            normal[rise.axis] * low + normal[2] * self.min[2],
        ])
    }

    /// How far up the ramp a point at `coordinate` on the rise axis is (0 at
    /// the low side, 1 at the high side).
    pub fn rise_fraction(&self, rise: Rise, coordinate: f32) -> f32 {
        let run = (self.max[rise.axis] - self.min[rise.axis]).max(1.0e-3);
        let t = (coordinate - self.min[rise.axis]) / run;
        if rise.positive { t } else { 1.0 - t }.clamp(0.0, 1.0)
    }
}

/// A model standing in the map from the start, by its xmodel name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedProp {
    pub model: String,
    pub origin: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
    /// Tilt, as IW4 angles (the physics gun's turn).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub roll: f32,
    /// Size, one of `PROP_SCALES` (1 is as made).
    #[serde(default = "unit_scale", skip_serializing_if = "is_unit_scale")]
    pub scale: f32,
    /// How it moves (a door, a gate, a lift), when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mover: Option<Mover>,
    /// Starts loose (falls, is pushed and shot about) instead of held still.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loose: bool,
    /// The outliner folder it is in (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

impl PlacedProp {
    pub fn new(model: &str, origin: [f32; 3], yaw: f32) -> Self {
        Self {
            model: model.to_owned(),
            origin,
            yaw,
            pitch: 0.0,
            roll: 0.0,
            scale: 1.0,
            group: String::new(),
            mover: None,
            loose: false,
        }
    }
}

/// A moving prop: from where it was placed, by `offset` and `turn` (degrees
/// about up) over `seconds`, set going by `trigger`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mover {
    #[serde(default)]
    pub offset: [f32; 3],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f32,
    #[serde(default = "mover_seconds")]
    pub seconds: f32,
    /// Seconds at the far end before it comes back (0: stays, for `use`).
    #[serde(default = "mover_wait")]
    pub wait: f32,
    #[serde(default)]
    pub trigger: MoverTrigger,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoverTrigger {
    /// A player presses use beside it.
    #[default]
    Use,
    /// A player comes near it.
    Touch,
    /// Back and forth on its own.
    Loop,
}

impl MoverTrigger {
    pub const ALL: [Self; 3] = [Self::Use, Self::Touch, Self::Loop];

    pub fn label(self) -> &'static str {
        match self {
            Self::Use => "Use key beside it",
            Self::Touch => "Walking up to it",
            Self::Loop => "On its own (loops)",
        }
    }
}

impl Default for Mover {
    /// A door: a quarter turn, opened with use, back after 4 seconds.
    fn default() -> Self {
        Self { offset: [0.0; 3], turn: 90.0, seconds: 1.0, wait: 4.0, trigger: MoverTrigger::Use }
    }
}

fn mover_seconds() -> f32 {
    1.0
}

fn mover_wait() -> f32 {
    3.0
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn unit_scale() -> f32 {
    1.0
}

fn is_unit_scale(value: &f32) -> bool {
    *value == 1.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    pub origin: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
    /// Whose spawn it is in team modes. Allies attack in Demolition and
    /// Search and Destroy; `any` serves both teams.
    #[serde(default, skip_serializing_if = "SpawnTeam::is_any")]
    pub team: SpawnTeam,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpawnTeam {
    #[default]
    Any,
    Allies,
    Axis,
}

impl SpawnTeam {
    pub const ALL: [Self; 3] = [Self::Any, Self::Allies, Self::Axis];

    pub fn is_any(&self) -> bool {
        *self == Self::Any
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Both teams",
            Self::Allies => "Allies (attackers)",
            Self::Axis => "Axis (defenders)",
        }
    }
}

/// Host material candidates for a look, best first. A name that is not one
/// of the named looks is taken as a host material.
pub fn look_candidates(look: &str) -> Vec<String> {
    let named: &[&str] = match look.to_ascii_lowercase().as_str() {
        "grass" => &[
            "wc/me_ground_drygrass",
            "wc/ch_grass_02",
            "wc/ch_grass_01",
            "wc/me_grass_01",
            // Highrise has no grass.
            "wc/dirt_01",
            // Quarry has neither: its dry ground.
            "wc/me_ground_sand1",
        ],
        "concrete" => &[
            "wc/ch_concretewall06",
            "wc/ch_concrete_04",
            "wc/ch_concrete_05",
            "wc/me_concrete_01",
        ],
        "plaster" => &[
            "wc/me_plaster_white",
            "wc/me_plaster_02",
            "wc/ch_wallwhitegreen01",
            // Quarry (the Industrial district's host).
            "wc/ch_plasterwall_long",
            "wc/plaster_white_spots01",
        ],
        "metal" => &[
            "wc/ch_reactor_metal_2",
            "wc/ch_corrugated_01",
            "wc/ch_tin_roof01",
            "wc/ma_brushedmetal_panel",
            "wc/me_metal_grey_02",
        ],
        "brick" => &[
            "wc/ch_brick_wall_08",
            "wc/ch_brick_wall_09",
            "wc/me_brick_wall_01",
            "wc/ct_wall_brick_big01",
            "wc/ct_wall_brick_big01_red",
            // Quarry has no brick.
            "wc/me_cinderblock_wall2",
        ],
        // Mirror's Edge's red "runner vision".
        "runner" => &[
            // Highrise has no plain red; its "_red" brick draws grey.
            "wc/office_carpet_01_red",
            "wc/ch_brick_wall_08",
            "wc/ch_brick_wall_09",
            "wc/me_brick_wall_01",
            // Quarry.
            "wc/metal_red_paint",
        ],
        "facade" => &[
            "wc/city_building_exterior02",
            "wc/concrete_vertical_panel_grey",
            "wc/me_white_wall_01",
            "wc/ch_concretewall08",
            "wc/ch_concretewall06",
        ],
        "glass" => &[
            "wc/city_window02",
            "wc/city_window03",
            "wc/me_window_01",
            "wc/ch_reactor_window",
            "wc/ch_factory_windows1",
            // Quarry.
            "wc/glass_window03",
            "wc/ch_window_white",
        ],
        "trim" => &[
            "wc/ch_trim_stainlessteel_1",
            "wc/metal_brushed_elevator_panel",
            "wc/ch_reactor_metal_2",
            "wc/ma_brushedmetal_panel",
            // Quarry.
            "wc/me_trim_metal_01",
            "wc/metal_gray_trim",
        ],
        "tile" => &[
            "wc/concrete_square_panels_tan",
            "wc/ma_diagonal_tile_floor_01",
            "wc/ch_tile_floor05",
            "wc/office_tilefloor",
            "wc/me_sidewalk_01",
            "wc/ch_concrete_05",
        ],
        "street" => &["wc/ch_asphalt01", "wc/me_asphalt_01", "wc/concrete_vertical_stained", "wc/ch_concrete_05"],
        "wood" => &[
            "wc/ch_woodwall01",
            "wc/me_woodplanks01",
            "wc/ch_wood01",
            "wc/ma_wood_tile_big",
            "wc/ap_wood_tile_big",
            // Quarry.
            "wc/ch_woodplank01",
            "wc/me_woodboard_02",
        ],
        "asphalt" => &["wc/ch_asphalt01", "wc/me_asphalt_01"],
        "dirt" => &[
            "wc/ch_ground_mud01",
            "wc/ch_ground_gravel01",
            "wc/me_dirt_01",
            // Highrise; Quarry.
            "wc/dirt_01",
            "wc/me_ground_sand1",
        ],
        // The looks below name what Skate 3's park textures show (see
        // skatepark.rs LABELS), each ending in a plainer look's materials.
        "cliff" => &[
            // Quarry's rock reads as crumpled foil at Skate's scale.
            "wc/dirt_wall_tall",
            "wc/rock_cliffwall_1",
            "wc/me_concrete_dest1",
            "wc/concrete_vertical_stained",
            "wc/ch_concretewall06",
        ],
        "sidewalk" => &[
            "wc/concrete_sidewalk_dirty",
            "wc/concrete_sidewalk_dirty2",
            "wc/me_sidewalk_01",
            "wc/concrete_square_panels_tan",
            "wc/ch_concrete_05",
            "wc/ch_concrete_04",
        ],
        "corrugated" => &[
            "wc/metal_corrugated_panel",
            "wc/ch_factory_corrugatedsiding4",
            "wc/ch_corrugated_01",
            "wc/ch_tin_roof01",
            "wc/me_metal_grey_02",
        ],
        "siding" => &[
            "wc/metal_aluminum_siding_horizontal_white",
            "wc/metal_aluminum_siding_01",
            "wc/me_cubewall",
            "wc/me_metal_grey_02",
        ],
        "rust" => &[
            "wc/me_metal_rust_02",
            "wc/ch_metal_rusty_03",
            "wc/me_metal_rust_03",
            "wc/ch_factory_rustybeam2",
            "wc/me_metal_grey_02",
        ],
        "rollup" => &[
            "wc/me_door_rollup1",
            "wc/icbm_rollupdoor",
            "wc/metal_corrugated_panel",
            "wc/ch_factory_corrugatedsiding4",
            "wc/me_metal_grey_02",
        ],
        "cinderblock" => &[
            "wc/me_cinderblock_wall2",
            "wc/me_cinderblock_wall2_clean",
            "wc/ch_concretewall06",
            "wc/ch_concrete_04",
        ],
        "hazard" => &[
            "wc/icbm_hazardstripe",
            "wc/icbm_hazardstripe2",
            "wc/ch_metal_diamondplating",
            "wc/me_metal_grey_02",
        ],
        "painted" => &[
            "wc/ship_wallmetal_painted_blu01",
            "wc/metal_aluminum_siding_verticle_blue",
            // Highrise's blue container trim reads purple under its grade.
            "wc/concrete_vertical_panel_grey",
            "wc/me_metal_grey_02",
        ],
        "painted_green" => &[
            "wc/metal_aluminum_siding_verticle_grn_2",
            "wc/metal_aluminum_siding_horizontal_grn_1",
            "wc/ch_wallwhitegreen01",
            "wc/me_metal_grey_02",
        ],
        "diamondplate" => &[
            "wc/ch_metal_diamondplating",
            "wc/ch_factory_diamondplate2",
            "wc/me_metal_grey_02",
        ],
        "grating" => &[
            "wc/me_floor_metalgratingparallel",
            "wc/ch_factory_diamondplate2",
            "wc/ch_metal_diamondplating",
            "wc/me_metal_grey_02",
        ],
        "container" => &[
            "wc/me_cargocontainer_exteriorwall",
            "wc/me_cargocontainerwhite_ext_wall",
            "wc/me_cargocontainer_usmc_roof",
            "wc/me_metal_grey_02",
        ],
        "stone" => &[
            "wc/ch_concretewall09",
            "wc/me_concrete_groovy",
            "wc/me_concrete_rough",
            "wc/ch_concretewall06",
            "wc/ch_concrete_04",
        ],
        _ => &[],
    };
    if named.is_empty() {
        let bare = look.strip_prefix("wc/").unwrap_or(look);
        vec![format!("wc/{bare}"), bare.to_owned()]
    } else {
        named.iter().map(|name| (*name).to_owned()).collect()
    }
}

/// Footstep and impact surface type when the host's clip does not name the
/// material.
pub fn look_surface_flags(look: &str) -> u32 {
    match look.to_ascii_lowercase().as_str() {
        "grass" => 0x00a0_0000,
        "metal" | "trim" => 0x00d0_0000,
        "glass" => 0x0090_0000,
        "runner" => 0x0020_0000,
        "street" => 0x0160_0000,
        "brick" => 0x0020_0000,
        "wood" => 0x0150_0000,
        "asphalt" => 0x0160_0000,
        "dirt" | "cliff" => 0x00e0_0000,
        "corrugated" | "siding" | "rust" | "rollup" | "hazard" | "painted" | "painted_green"
        | "diamondplate" | "grating" | "container" => 0x00d0_0000,
        _ => 0x0050_0000,
    }
}

/// A water look: drawn as its top surface in the host's water material, with
/// no collision (MW2 has no swimming; players wade on what is below).
pub fn is_water(look: &str) -> bool {
    look.eq_ignore_ascii_case("water")
}

/// The maps that ship in code, written to their file the first time they are
/// asked for so there is always a file to copy and edit.
pub const BUILTIN_MAPS: [&str; 8] = [
    SANDBOX_DEFAULT_MAP,
    "construct",
    MOVEMENT_CITY_MAP,
    MOVEMENT_MAP,
    FAITH_COURSE_MAP,
    SKATE_DISTRICT_MAP,
    super::ssx_course::SSX_COURSE_MAP,
    "vacant_after_hours",
];

/// Walls to run on, surf ramps and a slide hill for the movement styles
/// ([`movement`]).
pub const MOVEMENT_MAP: &str = "movement";

/// The movement course over MW2's Skidrow ([`skidrow_run`]).
pub const MOVEMENT_CITY_MAP: &str = "skidrow_run";

/// Skate 3's Industrial district as a whole map ([`industrial`]).
pub const SKATE_DISTRICT_MAP: &str = "industrial";

/// Faith Runner's Rooftops course as a Sandbox map ([`rooftops`]).
pub const FAITH_COURSE_MAP: &str = "rooftops";

pub fn builtin(name: &str) -> Option<SandboxMap> {
    match name {
        SANDBOX_DEFAULT_MAP => Some(flatgrass()),
        "construct" => Some(construct()),
        MOVEMENT_MAP => Some(movement()),
        MOVEMENT_CITY_MAP => Some(skidrow_run()),
        FAITH_COURSE_MAP => Some(rooftops()),
        SKATE_DISTRICT_MAP => Some(industrial()),
        super::ssx_course::SSX_COURSE_MAP => Some(super::ssx_course::ssx_course()),
        "vacant_after_hours" => Some(
            serde_json::from_str(include_str!("maps/vacant_after_hours.json"))
                .expect("built-in Vacant After Hours map must be valid"),
        ),
        _ => None,
    }
}

/// Maps always built from code: their file is only a copy, rewritten each
/// time they load (Faith's course and its checks, the Industrial district,
/// the SSX course).
pub fn built_from_code(name: &str) -> bool {
    name == FAITH_COURSE_MAP || name == SKATE_DISTRICT_MAP || name == super::ssx_course::SSX_COURSE_MAP
}

/// The maps whose files ask to be listed with the multiplayer maps
/// (`settings.multiplayer`). Read again at most every few seconds.
pub fn multiplayer_maps() -> Vec<String> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else { return Vec::new() };
    if let Some((at, maps)) = cache.as_ref()
        && at.elapsed() < Duration::from_secs(3)
    {
        return maps.clone();
    }
    let maps: Vec<String> = list_sandbox_maps()
        .into_iter()
        .filter(|name| {
            std::fs::read_to_string(sandbox_map_path(name))
                .ok()
                .and_then(|text| serde_json::from_str::<SandboxMap>(&text).ok())
                .is_some_and(|map| map.settings.multiplayer)
        })
        .collect();
    *cache = Some((Instant::now(), maps.clone()));
    maps
}

/// Reads a map file; a built-in map missing its file is written first
/// (Rooftops is always built from code).
pub fn load(name: &str) -> Result<SandboxMap, String> {
    load_local(name, true)
}

pub(crate) fn load_local(name: &str, materialize: bool) -> Result<SandboxMap, String> {
    if let Some(path) = asset_transport::discover::sandbox_draft_path(name) {
        let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        return serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()));
    }
    let path = sandbox_map_path(name);
    if built_from_code(name) {
        // Faith's course and its checks use the code's boxes, and the
        // district is placed by code, so the file is only a copy, rewritten
        // each time.
        let map = builtin(name).unwrap_or_else(rooftops);
        if materialize && let Err(error) = save(name, &map) {
            diag::warn!(World, "sandbox: built-in map `{name}` not written — {error}");
        }
        return Ok(map);
    }
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
        }
        Err(_) if builtin(name).is_some() => {
            let map = builtin(name).unwrap_or_else(flatgrass);
            if materialize && let Err(error) = save(name, &map) {
                diag::warn!(
                    World,
                    "sandbox: built-in map `{name}` not written — {error}"
                );
            }
            Ok(map)
        }
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

pub fn save(name: &str, map: &SandboxMap) -> Result<std::path::PathBuf, String> {
    let path = sandbox_map_path(name);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    write_atomic(&path, to_text(map).as_bytes()).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
    let mut file = std::fs::File::create_new(&temporary)?;
    let written = file.write_all(bytes);
    drop(file);
    let result = written.and_then(|_| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// JSON with one block, prop or spawn per line, so a map reads and diffs by
/// line.
pub fn to_text(map: &SandboxMap) -> String {
    fn rows<T: Serialize>(items: &[T]) -> String {
        if items.is_empty() {
            return "[]".to_owned();
        }
        let lines: Vec<String> = items
            .iter()
            .map(|item| format!("    {}", json(item)))
            .collect();
        format!("[\n{}\n  ]", lines.join(",\n"))
    }
    let pieces = if map.pieces.is_empty() {
        String::new()
    } else {
        format!(",\n  \"pieces\": {}", rows(&map.pieces))
    };
    let pieces = if map.host_models {
        format!("{pieces},\n  \"host_models\": true")
    } else {
        pieces
    };
    let pieces = if map.host_edits.is_empty() {
        pieces
    } else {
        format!("{pieces},\n  \"host_edits\": {}", rows(&map.host_edits))
    };
    let pieces = if map.parks.is_empty() {
        pieces
    } else {
        format!("{pieces},\n  \"parks\": {}", rows(&map.parks))
    };
    let mut pieces = pieces;
    if !map.objectives.is_empty() {
        pieces = format!("{pieces},\n  \"objectives\": {}", rows(&map.objectives));
    }
    if !map.pickups.is_empty() {
        pieces = format!("{pieces},\n  \"pickups\": {}", rows(&map.pickups));
    }
    if !map.volumes.is_empty() {
        pieces = format!("{pieces},\n  \"volumes\": {}", rows(&map.volumes));
    }
    if !map.lights.is_empty() {
        pieces = format!("{pieces},\n  \"lights\": {}", rows(&map.lights));
    }
    if !map.effects.is_empty() {
        pieces = format!("{pieces},\n  \"effects\": {}", rows(&map.effects));
    }
    if !map.sounds.is_empty() {
        pieces = format!("{pieces},\n  \"sounds\": {}", rows(&map.sounds));
    }
    if !map.settings.is_default() {
        pieces = format!("{pieces},\n  \"settings\": {}", json(&map.settings));
    }
    format!(
        "{{\n  \"title\": {},\n  \"host\": {},\n  \"blocks\": {},\n  \"props\": {},\n  \"spawns\": {}{pieces}\n}}\n",
        json(&map.title),
        json(&map.host),
        rows(&map.blocks),
        rows(&map.props),
        rows(&map.spawns),
    )
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

fn block(min: [f32; 3], max: [f32; 3], look: &str) -> Block {
    Block {
        min,
        max,
        look: look.to_owned(),
        ramp: None,
        ghost: false,
        ladder: false,
        ..Default::default()
    }
}

/// Movement Playground: a yard built for the movement styles (`movestyle`).
/// From the spawn pad (facing +x): a wall-run corridor ahead, single walls
/// to chain wall jumps on the right, a surf ramp behind, and a long slide
/// hill on the left; the open floor is for bhopping.
/// Skidrow Run: the whole of MW2's Skidrow (`mp_nightshift`) with a
/// movement course over the solid city blocks south-west of it, for the
/// movement styles and the grapple. The blocks stand 450 to 1500 units tall
/// on a street grid (streets at about z 192); the course joins their roofs:
/// start on the tall block at the north (two stacked boxes beside the spawn
/// to mantle up); a billboard to wall-run east
/// across to the next roof; a girder ramp south down to the block below; a
/// chimney to wall-jump up the 1488 tower; a slide bridge off it east onto a
/// roof with a surf wedge; billboards over the streets south and east to the
/// towers there; and a 2400-unit grapple tower at the crossroads in the
/// middle, the highest point to parachute from. The roofs and boxes come
/// from tracing Skidrow (`heightmap`).
pub fn skidrow_run() -> SandboxMap {
    // Roof heights of the blocks used (traced).
    const A: f32 = 1232.0; // start block, x -7616..-6848, y -5056..-3904
    // B (1152): x -6080..-5184, y -4672..-3904.
    const E: f32 = 1040.0; // x -7616..-6592, y -6464..-5312
    const F: f32 = 1488.0; // x -7616..-6720, y -7488..-6592
    const G: f32 = 1232.0; // x -6464..-5568, y -7488..-6592
    const STREET: f32 = 192.0;
    // Shop signs tile into noise on a whole billboard: plain painted
    // metal and brick, lit by the lamps beside them.
    let neon_beer = "wc/me_metal_garage_door_red";
    let sports = "wc/ship_wallmetal_painted_grey01";
    let graffiti = "wc/ct_wall_brick_old01";
    let storefront = "wc/facade_upper_brick_white_trim01";
    let mut blocks = vec![
        // A -> B: a billboard standing along the way east, over the lower
        // block between, to run along.
        block([-6848.0, -4016.0, A - 140.0], [-6080.0, -3984.0, A + 200.0], neon_beer),
        // A -> E: a girder ramp down south across the street.
        ramp([-7300.0, -5312.0, E - 16.0], [-7172.0, -5056.0, A], "grating", "+y"),
        // E -> F: a brick wall on E's south edge facing F's north face, 128
        // apart: wall-jump up between them to F's roof.
        block([-7500.0, -6464.0, E], [-7000.0, -6432.0, F + 120.0], "wc/ct_wall_brick_red01"),
        // F -> G: a slide bridge down east from F's roof onto G.
        ramp([-6720.0, -7200.0, G - 40.0], [-6464.0, -6880.0, F], "concrete", "-x"),
        // G -> K: a billboard over the street south, along it.
        block([-5632.0, -7744.0, G - 80.0], [-5600.0, -7488.0, G + 220.0], sports),
        // K -> J: a billboard over the street east, along it.
        block([-5312.0, -7832.0, G + 60.0], [-5056.0, -7800.0, F + 160.0], graffiti),
        // Two rooftop boxes north of the spawn, stacked: mantle up each.
        block([-7330.0, -4100.0, A], [-7130.0, -3940.0, A + 96.0], "metal"),
        block([-7330.0, -4020.0, A + 96.0], [-7130.0, -3940.0, A + 192.0], "metal"),
        // B -> D: a billboard down the street south of B.
        block([-5216.0, -4800.0, 700.0], [-5184.0, -4100.0, 1100.0], storefront),
    ];
    // Surf wedge on G's roof, along x.
    let (y0, y1, top) = (-7300.0, -6980.0, G + 220.0);
    let mid = (y0 + y1) * 0.5;
    blocks.push(ramp([-6380.0, y0, G], [-5660.0, mid, top], "diamondplate", "+y"));
    blocks.push(ramp([-6380.0, mid, G], [-5660.0, y1, top], "diamondplate", "-y"));
    // The grapple tower at the crossroads, from the street up, with a roof.
    let tower = [-6336.0, -5184.0];
    const TOWER_TOP: f32 = 2400.0;
    blocks.push(block(
        [tower[0] - 96.0, tower[1] - 96.0, STREET],
        [tower[0] + 96.0, tower[1] + 96.0, TOWER_TOP - 16.0],
        "wc/facade_background_building_03",
    ));
    blocks.push(block(
        [tower[0] - 208.0, tower[1] - 208.0, TOWER_TOP - 16.0],
        [tower[0] + 208.0, tower[1] + 208.0, TOWER_TOP],
        "concrete",
    ));
    let light = |origin: [f32; 3], colour: [f32; 3], group: &str| Light {
        origin,
        radius: 900.0,
        colour,
        intensity: 0.85,
        group: group.to_owned(),
    };
    let lights = vec![
        light([-7232.0, -4480.0, A + 200.0], [0.55, 0.75, 1.0], "Start"),
        light([-6464.0, -4000.0, A + 150.0], [1.0, 0.35, 0.2], "Billboard"),
        light([-7168.0, -7040.0, F + 200.0], [0.95, 0.2, 0.85], "Tower F"),
        light([-6016.0, -7140.0, G + 300.0], [0.2, 0.9, 1.0], "Surf"),
        light([tower[0], tower[1], TOWER_TOP + 160.0], [1.0, 0.55, 0.1], "Grapple tower"),
        light([-5450.0, -7816.0, F], [0.4, 1.0, 0.35], "Billboards"),
    ];
    SandboxMap {
        host_models: true,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights,
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Skidrow Run (Movement)".to_owned(),
        host: "mp_nightshift".to_owned(),
        blocks,
        props: Vec::new(),
        spawns: spawn_ring([-7232.0, -4480.0, A + 8.0], 112.0),
        // All of Skidrow, as it is.
        pieces: vec![Piece { from: [-1.0e6; 3], to: [1.0e6; 3], offset: [0.0; 3] }],
        parks: Vec::new(),
    }
}

pub fn movement() -> SandboxMap {
    const G: f32 = 4096.0;
    const T: f32 = 128.0;
    const H: f32 = 1024.0;
    let mut blocks = vec![
        block([-G, -G, -64.0], [G, G, 0.0], "concrete"),
        block([-G - T, -G - T, -64.0], [G + T, -G, H], "painted"),
        block([-G - T, G, -64.0], [G + T, G + T, H], "painted"),
        block([-G - T, -G, -64.0], [-G, G, H], "painted"),
        block([G, -G, -64.0], [G + T, G, H], "painted"),
        block([-256.0, -256.0, 0.0], [256.0, 256.0, 8.0], "metal"),
    ];
    // Wall-run corridor: two long walls 384 apart, run along either.
    for y in [192.0, -256.0] {
        blocks.push(block([768.0, y, 0.0], [3840.0, y + 64.0, 640.0], "plaster"));
    }
    // Wall-jump chain: short walls standing alternately left and right of a
    // lane running +x, each a jump from the last.
    for i in 0..7 {
        let x = 768.0 + 448.0 * i as f32;
        let y = if i % 2 == 0 { -1024.0 } else { -1600.0 };
        blocks.push(block([x, y, 0.0], [x + 384.0, y + 48.0, 768.0], "siding"));
    }
    // Surf ramp: a wedge along x, each side 60 degrees; climb the ladder
    // tower at its far end and drop onto either side.
    let (y0, y1, top) = (-2400.0, -1984.0, 360.0);
    let mid = (y0 + y1) * 0.5;
    let mut left = block([-3584.0, y0, 0.0], [-768.0, mid, top], "diamondplate");
    left.ramp = Some("+y".to_owned());
    let mut right = block([-3584.0, mid, 0.0], [-768.0, y1, top], "diamondplate");
    right.ramp = Some("-y".to_owned());
    blocks.push(left);
    blocks.push(right);
    blocks.push(block([-3968.0, mid - 192.0, 0.0], [-3648.0, mid + 192.0, 640.0], "metal"));
    let mut ladder = block([-3648.0, mid - 48.0, 0.0], [-3632.0, mid + 48.0, 640.0], "grating");
    ladder.ladder = true;
    blocks.push(ladder);
    // Slide hill: a long gentle slope down toward +x.
    let mut hill = block([-3584.0, 1024.0, 0.0], [-896.0, 1664.0, 384.0], "concrete");
    hill.ramp = Some("-x".to_owned());
    blocks.push(hill);
    blocks.push(block([-3968.0, 1024.0, 0.0], [-3584.0, 1664.0, 384.0], "concrete"));
    let mut ladder = block([-3984.0, 1296.0, 0.0], [-3968.0, 1392.0, 384.0], "grating");
    ladder.ladder = true;
    blocks.push(ladder);
    SandboxMap {
        host_models: false,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Movement Playground".to_owned(),
        host: SANDBOX_DEFAULT_HOST.to_owned(),
        blocks,
        props: Vec::new(),
        spawns: spawn_ring([0.0, 0.0, 8.0], 128.0),
        pieces: Vec::new(),
        parks: Vec::new(),
    }
}

/// gm_flatgrass with a little CoD furniture: an open field inside a concrete
/// yard, a spawn pad in the middle, and a few pieces to climb and hide behind.
pub fn flatgrass() -> SandboxMap {
    const G: f32 = 6144.0;
    const T: f32 = 128.0;
    const H: f32 = 1024.0;
    const D: f32 = 64.0;
    let mut blocks = vec![
        block([-G, -G, -D], [G, G, 0.0], "grass"),
        block([-G - T, -G - T, -D], [G + T, -G, H], "concrete"),
        block([-G - T, G, -D], [G + T, G + T, H], "concrete"),
        block([-G - T, -G, -D], [-G, G, H], "concrete"),
        block([G, -G, -D], [G + T, G, H], "concrete"),
        block([-384.0, -384.0, 0.0], [384.0, 384.0, 8.0], "concrete"),
    ];
    // A stepped tower north of the pad: 16-unit steps up to a 256-high deck.
    let deck = [-256.0, 1024.0];
    for step in 0..16 {
        let rise = 16.0 * (step + 1) as f32;
        let y0 = 640.0 + 24.0 * step as f32;
        blocks.push(block(
            [deck[0] + 64.0, y0, 0.0],
            [deck[0] + 192.0, y0 + 24.0, rise],
            "plaster",
        ));
    }
    blocks.push(block(
        [deck[0], deck[1], 0.0],
        [deck[0] + 512.0, deck[1] + 512.0, 256.0],
        "plaster",
    ));
    for (x, y) in [
        (1024.0, -256.0),
        (1280.0, 256.0),
        (1536.0, -512.0),
        (-1024.0, 256.0),
        (-1280.0, -256.0),
        (-1536.0, 512.0),
    ] {
        blocks.push(block(
            [x - 48.0, y - 96.0, 0.0],
            [x + 48.0, y + 96.0, 56.0],
            "metal",
        ));
    }
    blocks.push(block(
        [-768.0, -1280.0, 0.0],
        [768.0, -1216.0, 96.0],
        "concrete",
    ));
    SandboxMap {
        host_models: false,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Flat Grass".to_owned(),
        host: SANDBOX_DEFAULT_HOST.to_owned(),
        blocks,
        props: Vec::new(),
        spawns: spawn_ring([0.0, 0.0, 8.0], 256.0),
        pieces: Vec::new(),
        parks: Vec::new(),
    }
}

/// Metres per IW4 unit (an inch).
const METRE: f32 = 0.0254;

/// A point of Faith Runner's (metres, y up) in IW4 units (z up).
pub fn faith_point_to_iw(p: [f32; 3]) -> [f32; 3] {
    [p[0] / METRE, -p[2] / METRE, p[1] / METRE]
}

/// Faith Runner's "Rooftops" course — the vendored `faith_move` crate's own
/// greybox: six roofs 30 m above a street, run from the start to the orange
/// marker with Faith Runner on (its checkpoints catch falls). Faith's boxes
/// run toward its -z, which is IW4's +y.
pub fn rooftops() -> SandboxMap {
    use faith_move::greybox::Look;
    let level = faith_move::rooftops::rooftops();
    let convert = |(b, look): &(faith_move::world::Aabb, Look), ghost: bool| {
        let (lo, hi) = (faith_point_to_iw(b.min.to_array()), faith_point_to_iw(b.max.to_array()));
        let look = match look {
            Look::Roof => "concrete",
            Look::Wall => "plaster",
            Look::Runner => "runner",
            Look::Prop => "metal",
            Look::Finish => "wood",
            Look::Skyline | Look::Facade => "facade",
            Look::Glass => "glass",
            Look::Trim => "trim",
            Look::Street => "street",
            Look::Tile => "tile",
            Look::Grass => "grass",
        };
        Block {
            ghost,
            ..block([0, 1, 2].map(|a| lo[a].min(hi[a])), [0, 1, 2].map(|a| lo[a].max(hi[a])), look)
        }
    };
    // Faith's painted markings (runner stripes, window bands) draw without
    // collision, as in Faith's own world.
    let mut blocks: Vec<Block> = level
        .solids
        .iter()
        .map(|solid| convert(solid, false))
        .chain(level.decor.iter().map(|paint| convert(paint, true)))
        .collect();
    // What Faith's boxes cannot be: the district's ramp down from the bridge
    // (rising toward R1, which is IW4's +y) and the fountain's water.
    use faith_move::rooftops::district as d;
    let faith_box = |min: [f32; 3], max: [f32; 3]| {
        let (lo, hi) = (faith_point_to_iw(min), faith_point_to_iw(max));
        ([0, 1, 2].map(|a| lo[a].min(hi[a])), [0, 1, 2].map(|a| lo[a].max(hi[a])))
    };
    let (lo, hi) = faith_box(
        [-d::RAMP_HALF - 0.3, d::PLAZA_Y, d::RAMP_TOP_Z],
        [d::RAMP_HALF + 0.3, faith_move::rooftops::R1_Y, d::RAMP_FOOT_Z],
    );
    blocks.push(ramp(lo, hi, "concrete", "+y"));
    let ([fx, fz], r) = (d::FOUNTAIN, d::FOUNTAIN_HALF - 0.6);
    let (lo, hi) = faith_box([fx - r, d::PLAZA_Y, fz - r], [fx + r, d::PLAZA_Y + 0.5, fz + r]);
    blocks.push(block(lo, hi, "water"));
    // Street-level paving past the city's end, around the stadium, for the
    // parks out there: each park's own ground sits on it 0.2 m up, a kerb.
    let street = faith_move::rooftops::STREET_Y;
    let (lo, hi) = faith_box([-420.0, street - 1.0, 255.0], [420.0, street, 680.0]);
    blocks.push(block(lo, hi, "street"));
    // Side by side on the start roof, facing down the course.
    let start = level.checkpoints.first().map_or([0.0; 3], |c| faith_point_to_iw(c.spawn.to_array()));
    let spawns = (0..8)
        .map(|i| Spawn {
            origin: [start[0] + (i as f32 - 3.5) * 48.0, start[1], start[2] + 1.0],
            yaw: 90.0,
            team: SpawnTeam::Any,
        })
        .collect();
    SandboxMap {
        host_models: false,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights: vec![Light {
            origin: [start[0], start[1] + 160.0, start[2] + 380.0],
            radius: 780.0,
            colour: [0.94, 0.97, 1.0],
            intensity: 0.48,
            group: "Start roof".to_owned(),
        }],
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Rooftops (Faith Runner)".to_owned(),
        // Highrise lends its city sky and building, glass and street materials.
        host: "mp_highrise".to_owned(),
        blocks,
        props: Vec::new(),
        spawns,
        pieces: Vec::new(),
        // Maloof Money Cup's arena in the stadium past the district: its
        // floor (Skate y 0) on the plaza, its centre on the stadium's. The
        // rest stand around it on the paving, and BlackBox on the open street
        // east of the district (Skate x/z are Faith's, so each origin is the
        // spot its Skate origin lands on; extents in the comments).
        parks: [
            ("MaloofMoneyCup", 9.2, (d::STADIUM_Z[0] + d::STADIUM_Z[1]) / 2.0 - 3.5),
            // x -419..-88, z 270..671
            ("DownTownSkatePark", -279.0, 503.0),
            // x 100..372, z 300..451
            ("MegaPark", 93.0, 464.0),
            // x 100..231, z 470..568
            ("IndustrialSkatePark", 232.0, 527.0),
            // x 250..387, z 470..582
            ("StartPark", 383.0, 536.0),
            // x 200..286, z 120..244, on the street
            ("BlackBoxPark", 212.0, 156.0),
        ]
        .into_iter()
        .map(|(skate, x, z)| ParkPlacement {
            skate: skate.to_owned(),
            origin: faith_point_to_iw([x, d::PLAZA_Y, z]),
            yaw: 0.0,
            fill: true,
            crop: None,
        })
        .collect(),
    }
}

/// Skate 3's Industrial district, the lightest of its three (about a million
/// vertices against University's two and Downtown's two and a half): the
/// whole converted map at the origin, its own terrain the ground, drawn in
/// Quarry's materials under Quarry's daytime sky (the host,
/// `asset_transport::sandbox_host_zone`). Players start at Skate's own spawn.
/// The part of Skate's Industrial district the map keeps ([`industrial`]).
pub const INDUSTRIAL_CROP: [f32; 4] = [-830.0, -500.0, -12.0, 115.0];

/// `JMOD_SKATE_FULL_MAP=1`: Industrial keeps the whole district (the forested
/// hill and the ridge too) instead of [`INDUSTRIAL_CROP`].
pub fn skate_full_map() -> bool {
    std::env::var("JMOD_SKATE_FULL_MAP").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

pub fn industrial() -> SandboxMap {
    // Beside Skate's spawn (Y-up metres, the same axes as Faith's), a
    // little above the ground there and inside the crop, in a line up the
    // street.
    let spawn = faith_point_to_iw([-20.0, 4.5, -2.0]);
    let spawns = (0..8)
        .map(|i| Spawn {
            origin: [spawn[0], spawn[1] + (i as f32 - 3.5) * 48.0, spawn[2]],
            yaw: 90.0,
            team: SpawnTeam::Any,
        })
        .collect();
    SandboxMap {
        host_models: false,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Industrial (Skate 3)".to_owned(),
        host: "mp_quarry".to_owned(),
        blocks: Vec::new(),
        props: Vec::new(),
        spawns,
        pieces: Vec::new(),
        parks: vec![ParkPlacement {
            skate: "Industrial".to_owned(),
            origin: [0.0; 3],
            yaw: 0.0,
            fill: false,
            // The district's streets and buildings, west of the forested
            // hill (whose converted trees and terrain do not survive the
            // trip to host materials) and south of the ridge.
            // JMOD_SKATE_FULL_MAP=1 keeps the whole district, unwalled.
            crop: (!skate_full_map()).then_some(INDUSTRIAL_CROP),
        }],
    }
}

/// A ring of spawns around `centre`, facing it.
pub fn spawn_ring(centre: [f32; 3], radius: f32) -> Vec<Spawn> {
    let count = 16;
    (0..count)
        .map(|i| {
            let angle = i as f32 / count as f32 * std::f32::consts::TAU;
            let r = radius + 160.0 * (i % 2) as f32;
            Spawn {
                origin: [
                    centre[0] + r * angle.cos(),
                    centre[1] + r * angle.sin(),
                    centre[2],
                ],
                yaw: (angle.to_degrees() + 180.0).rem_euclid(360.0),
                team: SpawnTeam::Any,
            }
        })
        .collect()
}

fn ramp(min: [f32; 3], max: [f32; 3], look: &str, rise: &str) -> Block {
    Block {
        ramp: Some(rise.to_owned()),
        ..block(min, max, look)
    }
}

/// A wall along x (at `y0..y1`) from `x0` to `x1`, `height` tall, with
/// doorways `(centre, width, height)` cut out of it.
fn wall_x(
    out: &mut Vec<Block>,
    [x0, x1]: [f32; 2],
    [y0, y1]: [f32; 2],
    [z0, height]: [f32; 2],
    doors: &[(f32, f32, f32)],
    look: &str,
) {
    let mut doors = doors.to_vec();
    doors.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut x = x0;
    for &(centre, width, door_height) in &doors {
        let (left, right) = (centre - width * 0.5, centre + width * 0.5);
        out.push(block([x, y0, z0], [left, y1, z0 + height], look));
        out.push(block(
            [left, y0, z0 + door_height],
            [right, y1, z0 + height],
            look,
        ));
        x = right;
    }
    out.push(block([x, y0, z0], [x1, y1, z0 + height], look));
}

/// The same along y.
fn wall_y(
    out: &mut Vec<Block>,
    [x0, x1]: [f32; 2],
    [y0, y1]: [f32; 2],
    [z0, height]: [f32; 2],
    doors: &[(f32, f32, f32)],
    look: &str,
) {
    let mut doors = doors.to_vec();
    doors.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut y = y0;
    for &(centre, width, door_height) in &doors {
        let (low, high) = (centre - width * 0.5, centre + width * 0.5);
        out.push(block([x0, y, z0], [x1, low, z0 + height], look));
        out.push(block(
            [x0, low, z0 + door_height],
            [x1, high, z0 + height],
            look,
        ));
        y = high;
    }
    out.push(block([x0, y, z0], [x1, y1, z0 + height], look));
}

/// gm_construct in Call of Duty materials: a grass field inside tall tan
/// walls, a lake with a sand beach and a lakeside walk, a grass slope up to
/// the west wall, the brick garage with its tunnel and roof ramp, the white
/// construct building, the dark room, a mid-rise and two apartment towers.
pub fn construct() -> SandboxMap {
    // Playable area and ground.
    const X: f32 = 3584.0;
    const Y: f32 = 4096.0;
    const BED: f32 = -336.0;
    const WALL: f32 = 768.0;
    const T: f32 = 128.0;
    // gm_construct's lawn is green: Brecourt's greenest grass.
    const GRASS: &str = "ch_grass_02";
    let mut b = Vec::new();

    // The lake fills the south-west; the ground is a thick slab around it.
    let lake = ([-X, -Y], [-512.0, -1536.0]);
    b.push(block([-X, lake.1[1], BED], [X, Y, 0.0], GRASS));
    b.push(block([lake.1[0], -Y, BED], [X, lake.1[1], 0.0], GRASS));
    b.push(block(
        [lake.0[0], lake.0[1], BED - 16.0],
        [lake.1[0], lake.1[1], BED + 16.0],
        "dirt",
    ));
    b.push(block(
        [lake.0[0], lake.0[1], BED + 16.0],
        [lake.1[0], lake.1[1], -48.0],
        "water",
    ));
    // The sand beach slopes into the water on the lake's east side.
    b.push(ramp(
        [-1536.0, -3584.0, BED + 16.0],
        [lake.1[0], -1792.0, 0.0],
        "dirt",
        "+x",
    ));
    // Lakeside walk with a low wall at the water's edge.
    b.push(block(
        [-X, lake.1[1], 0.0],
        [lake.1[0], lake.1[1] + 256.0, 8.0],
        "concrete",
    ));
    b.push(block(
        [-X, lake.1[1], 8.0],
        [-1536.0, lake.1[1] + 24.0, 48.0],
        "concrete",
    ));

    // Tall tan walls with a brick base all round.
    for (min, max) in [
        ([-X - T, -Y - T], [X + T, -Y]),
        ([-X - T, Y], [X + T, Y + T]),
        ([-X - T, -Y], [-X, Y]),
        ([X, -Y], [X + T, Y]),
    ] {
        b.push(block(
            [min[0], min[1], BED],
            [max[0], max[1], 192.0],
            "brick",
        ));
        b.push(block(
            [min[0], min[1], 192.0],
            [max[0], max[1], WALL],
            "plaster",
        ));
    }

    // A long grass slope up to the top of the west wall, and the ledge there.
    b.push(ramp(
        [-X + 512.0, 256.0, 0.0],
        [-X + 1792.0, 1536.0, 448.0],
        GRASS,
        "-x",
    ));
    b.push(block([-X, 256.0, 0.0], [-X + 512.0, 1536.0, 448.0], GRASS));
    b.push(block([-X, 1536.0, 0.0], [-X + 512.0, 2560.0, 448.0], GRASS));

    // Paths: a walk from the garage to the construct building, and a cross path.
    b.push(block(
        [-160.0, -1024.0, 0.0],
        [160.0, 1024.0, 2.0],
        "concrete",
    ));
    b.push(block(
        [-2048.0, -160.0, 0.0],
        [2560.0, 160.0, 2.0],
        "concrete",
    ));

    // The construct building, north of the field.
    let (x0, x1, y0, y1) = (-768.0, 768.0, 1024.0, 2048.0);
    let (wall, height, floor2) = (16.0, 400.0, 200.0);
    b.push(block([x0, y0, 0.0], [x1, y1, 8.0], "concrete"));
    wall_x(
        &mut b,
        [x0, x1],
        [y0, y0 + wall],
        [0.0, height],
        &[
            (0.0, 192.0, 176.0),
            (-480.0, 96.0, 128.0),
            (480.0, 96.0, 128.0),
        ],
        "plaster",
    );
    wall_x(
        &mut b,
        [x0, x1],
        [y1 - wall, y1],
        [0.0, height],
        &[(0.0, 128.0, 128.0)],
        "plaster",
    );
    wall_y(
        &mut b,
        [x0, x0 + wall],
        [y0 + wall, y1 - wall],
        [0.0, height],
        &[(1536.0, 128.0, 128.0)],
        "plaster",
    );
    wall_y(
        &mut b,
        [x1 - wall, x1],
        [y0 + wall, y1 - wall],
        [0.0, height],
        &[(1536.0, 128.0, 128.0)],
        "plaster",
    );
    b.push(block(
        [x0 + wall, 1536.0, floor2],
        [x1 - wall, y1 - wall, floor2 + 16.0],
        "wood",
    ));
    b.push(ramp(
        [x0 + wall, 1136.0, 0.0],
        [x0 + wall + 128.0, 1536.0, floor2 + 16.0],
        "wood",
        "+y",
    ));
    b.push(block(
        [x0 + wall + 128.0, 1536.0, floor2 + 16.0],
        [x1 - wall, 1544.0, floor2 + 56.0],
        "metal",
    ));
    b.push(block(
        [x0 - 32.0, y0 - 32.0, height],
        [x1 + 32.0, y1 + 32.0, height + 16.0],
        "concrete",
    ));

    // The dark room, east of the building: a closed metal box with one door.
    let (dx0, dx1, dy0, dy1) = (1152.0, 1664.0, 1280.0, 1792.0);
    b.push(block([dx0, dy0, 0.0], [dx1, dy1, 8.0], "asphalt"));
    wall_x(
        &mut b,
        [dx0, dx1],
        [dy0, dy0 + wall],
        [0.0, 192.0],
        &[(dx0 + 96.0, 96.0, 128.0)],
        "metal",
    );
    wall_x(
        &mut b,
        [dx0, dx1],
        [dy1 - wall, dy1],
        [0.0, 192.0],
        &[],
        "metal",
    );
    b.push(block(
        [dx0, dy0 + wall, 0.0],
        [dx0 + wall, dy1 - wall, 192.0],
        "metal",
    ));
    b.push(block(
        [dx1 - wall, dy0 + wall, 0.0],
        [dx1, dy1 - wall, 192.0],
        "metal",
    ));
    b.push(block([dx0, dy0, 192.0], [dx1, dy1, 208.0], "metal"));

    // The brick garage south of the field: a tunnel through its north face,
    // a grass ramp onto its dark roof from the west, stairs down the east.
    let (gx0, gx1, gy0, gy1, gh) = (256.0, 1536.0, -1280.0, -512.0, 320.0);
    b.push(block([gx0, gy0, 0.0], [gx1, gy1, 8.0], "asphalt"));
    wall_x(
        &mut b,
        [gx0, gx1],
        [gy1 - 32.0, gy1],
        [0.0, gh],
        &[(896.0, 288.0, 208.0)],
        "brick",
    );
    wall_x(
        &mut b,
        [gx0, gx1],
        [gy0, gy0 + 32.0],
        [0.0, gh],
        &[(896.0, 288.0, 208.0)],
        "brick",
    );
    b.push(block(
        [gx0, gy0 + 32.0, 0.0],
        [gx0 + 32.0, gy1 - 32.0, gh],
        "brick",
    ));
    b.push(block(
        [gx1 - 32.0, gy0 + 32.0, 0.0],
        [gx1, gy1 - 32.0, gh],
        "brick",
    ));
    b.push(block(
        [gx0 - 16.0, gy0 - 16.0, gh],
        [gx1 + 16.0, gy1 + 16.0, gh + 24.0],
        "metal",
    ));
    b.push(ramp(
        [gx0 - 896.0, gy0, 0.0],
        [gx0, gy0 + 384.0, gh + 24.0],
        GRASS,
        "+x",
    ));
    for step in 0..10 {
        let top = (gh + 24.0) * (10 - step) as f32 / 10.0;
        let x = gx1 + 48.0 * step as f32;
        b.push(block(
            [x, gy0, 0.0],
            [x + 48.0, gy0 + 160.0, top],
            "concrete",
        ));
    }

    // A low black-roofed building by the lakeside walk.
    let (lx0, lx1, ly0, ly1, lh) = (-2816.0, -1792.0, -1152.0, -640.0, 224.0);
    b.push(block([lx0, ly0, 0.0], [lx1, ly1, 8.0], "concrete"));
    wall_x(
        &mut b,
        [lx0, lx1],
        [ly0, ly0 + wall],
        [0.0, lh],
        &[(-2304.0, 160.0, 144.0)],
        "plaster",
    );
    wall_x(
        &mut b,
        [lx0, lx1],
        [ly1 - wall, ly1],
        [0.0, lh],
        &[(-2560.0, 96.0, 128.0), (-2048.0, 96.0, 128.0)],
        "plaster",
    );
    b.push(block(
        [lx0, ly0 + wall, 0.0],
        [lx0 + wall, ly1 - wall, lh],
        "plaster",
    ));
    b.push(block(
        [lx1 - wall, ly0 + wall, 0.0],
        [lx1, ly1 - wall, lh],
        "plaster",
    ));
    b.push(block(
        [lx0 - 32.0, ly0 - 32.0, lh],
        [lx1 + 32.0, ly1 + 32.0, lh + 24.0],
        "metal",
    ));

    // Banded towers: floors of tan wall over dark window strips.
    let tower = |b: &mut Vec<Block>, min: [f32; 2], max: [f32; 2], floors: u32, floor: f32| {
        for level in 0..floors {
            let z = level as f32 * floor;
            b.push(block(
                [min[0], min[1], z],
                [max[0], max[1], z + floor * 0.7],
                "plaster",
            ));
            b.push(block(
                [min[0] + 8.0, min[1] + 8.0, z + floor * 0.7],
                [max[0] - 8.0, max[1] - 8.0, z + floor],
                "metal",
            ));
        }
        let top = floors as f32 * floor;
        b.push(block(
            [min[0], min[1], top],
            [max[0], max[1], top + 48.0],
            "concrete",
        ));
    };
    // The white mid-rise east of the field.
    tower(&mut b, [2304.0, 896.0], [3072.0, 1664.0], 5, 160.0);
    // Two apartment towers in the north corners.
    tower(&mut b, [2560.0, 2944.0], [3328.0, 3712.0], 14, 192.0);
    tower(&mut b, [-3328.0, 2944.0], [-2688.0, 3584.0], 11, 192.0);

    // Some cover on the field.
    for (x, y) in [
        (-1024.0, -640.0),
        (-1280.0, 384.0),
        (1280.0, 384.0),
        (2048.0, -384.0),
        (-640.0, 640.0),
    ] {
        b.push(block(
            [x - 64.0, y - 16.0, 0.0],
            [x + 64.0, y + 16.0, 64.0],
            "brick",
        ));
    }

    SandboxMap {
        host_models: false,
        host_edits: Vec::new(),
        objectives: Vec::new(),
        pickups: Vec::new(),
        volumes: Vec::new(),
        lights: Vec::new(),
        effects: Vec::new(),
        sounds: Vec::new(),
        settings: MapSettings::default(),
        title: "Construct".to_owned(),
        host: SANDBOX_DEFAULT_HOST.to_owned(),
        blocks: b,
        props: vec![
            PlacedProp::new("vehicle_hummer_destroyed", [-1200.0, 600.0, 1.0], 30.0),
            PlacedProp::new("com_barrel_green_dirt", [-600.0, 900.0, 0.0], 0.0),
        ],
        spawns: spawn_ring([0.0, -200.0, 8.0], 192.0),
        pieces: Vec::new(),
        parks: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placed_props_keep_tilt_and_size_and_old_files_still_read() {
        let old: PlacedProp =
            serde_json::from_str(r#"{"model":"crate","origin":[1,2,3],"yaw":90}"#).unwrap();
        assert_eq!(old, PlacedProp::new("crate", [1.0, 2.0, 3.0], 90.0));
        // An untilted, unsized prop writes as it always did.
        assert_eq!(json(&old), r#"{"model":"crate","origin":[1.0,2.0,3.0],"yaw":90.0}"#);
        let tilted = PlacedProp { pitch: 45.0, roll: -10.0, scale: 2.0, ..old };
        let back: PlacedProp = serde_json::from_str(&json(&tilted)).unwrap();
        assert_eq!(back, tilted);
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    fn shaped(shape: Shape, max: [f32; 3], ramp: Option<&str>) -> Block {
        Block { max, look: "wood".into(), shape: Some(shape), ramp: ramp.map(str::to_owned), ..Default::default() }
    }

    #[test]
    fn terrain_is_flat_at_its_top_until_shaped_and_reads_its_heights_back() {
        let mut block = shaped(Shape::Terrain, [256.0, 256.0, 64.0], None);
        assert!(block.parts().is_empty(), "terrain is triangles, not boxes");
        let (n, heights) = block.terrain_grid();
        assert_eq!(n, TERRAIN_CELLS);
        assert!(heights.iter().all(|&h| h == 64.0));
        // A 2 × 2 grid with one raised corner.
        block.heights = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 32.0];
        assert_eq!(block.terrain_grid().0, 2);
        assert_eq!(block.terrain_height_at(256.0, 256.0), 32.0);
        assert_eq!(block.terrain_height_at(64.0, 64.0), 0.0);
        assert_eq!(block.terrain_height_at(192.0, 192.0), 8.0);
        let tris = block.terrain_tris();
        // 8 ground triangles; walls only where an edge is above the floor.
        let ground = tris.iter().filter(|(_, n)| n[0][2] > 0.1).count();
        assert_eq!(ground, 8);
        for (p, _) in &tris {
            let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let cross = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let centre = [0, 1, 2].map(|a| (p[0][a] + p[1][a] + p[2][a]) / 3.0);
            let out = [centre[0] - 128.0, centre[1] - 128.0, 100.0];
            // Anticlockwise from outside: facing up or out of the box.
            let facing = cross[0] * out[0].signum() * (out[0].abs() > 127.0) as i32 as f32
                + cross[1] * out[1].signum() * (out[1].abs() > 127.0) as i32 as f32
                + cross[2];
            assert!(facing > 0.0, "{p:?}");
        }
    }

    #[test]
    fn stairs_climb_toward_their_side_in_16_unit_steps() {
        let parts = shaped(Shape::Stairs, [128.0, 64.0, 64.0], Some("-x")).parts();
        assert_eq!(parts.len(), 4);
        // Climbing toward -x: the tallest step is at the low x end.
        let tallest = parts.iter().max_by(|a, b| a.max[2].total_cmp(&b.max[2])).unwrap();
        assert_eq!((tallest.min[0], tallest.max[2]), (0.0, 64.0));
        assert!(parts.iter().all(|p| p.shape.is_none() && p.ramp.is_none() && p.min[2] == 0.0));
    }

    #[test]
    fn an_arch_leaves_an_opening_under_its_crown() {
        let parts = shaped(Shape::Arch, [200.0, 32.0, 200.0], None).parts();
        let middle = parts.iter().filter(|p| p.min[0] <= 100.0 && p.max[0] >= 100.0).min_by(|a, b| a.min[2].total_cmp(&b.min[2])).unwrap();
        assert!(middle.min[2] > 100.0, "the opening reaches {}", middle.min[2]);
        // The pillars stand on the ground at both ends.
        assert!(parts.iter().any(|p| p.min[0] == 0.0 && p.min[2] == 0.0));
        assert!(parts.iter().any(|p| p.max[0] == 200.0 && p.min[2] == 0.0));
    }

    #[test]
    fn a_sphere_holds_its_middle_and_not_its_box_corners() {
        let block = shaped(Shape::Sphere, [100.0, 100.0, 100.0], None);
        let planes = block.sphere_planes();
        let inside = |p: [f32; 3]| planes.iter().all(|pl| pl[0] * p[0] + pl[1] * p[1] + pl[2] * p[2] <= pl[3] + 1.0e-3);
        assert!(inside([50.0, 50.0, 50.0]));
        assert!(inside([50.0, 50.0, 95.0]));
        assert!(!inside([3.0, 3.0, 3.0]));
        assert!(!inside([50.0, 50.0, 101.0]));
    }

    #[test]
    fn a_cylinder_holds_its_middle_and_not_its_box_corners() {
        let block = shaped(Shape::Cylinder, [100.0, 100.0, 50.0], None);
        let inside = |p: [f32; 2]| block.cylinder_planes().iter().all(|pl| pl[0] * p[0] + pl[1] * p[1] <= pl[3] + 1.0e-3);
        assert!(inside([50.0, 50.0]));
        assert!(!inside([2.0, 2.0]));
        assert_eq!(side_index([0.0, 0.0, 1.0]), 0);
        assert_eq!(side_index([-0.9, 0.1, 0.0]), 2);
        assert_eq!(block.side_look(0), "wood");
    }
}

/// A saved group of pieces to place again in any map
/// (`Data/sandbox/prefabs/<name>.json`): positions are relative
/// to the bottom middle of the group.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Prefab {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<PlacedProp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawns: Vec<Spawn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<Objective>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pickups: Vec<Pickup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<Volume>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<SoundLoop>,
}

impl Prefab {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
            && self.props.is_empty()
            && self.spawns.is_empty()
            && self.objectives.is_empty()
            && self.pickups.is_empty()
            && self.volumes.is_empty()
            && self.lights.is_empty()
            && self.effects.is_empty()
            && self.sounds.is_empty()
    }

    /// Its box, from its blocks, volumes and the points of the rest.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut grow = |p: [f32; 3]| {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        };
        for b in &self.blocks {
            grow(b.min);
            grow(b.max);
        }
        for v in &self.volumes {
            grow(v.min);
            grow(v.max);
        }
        self.props.iter().for_each(|p| grow(p.origin));
        self.spawns.iter().for_each(|p| grow(p.origin));
        self.objectives.iter().for_each(|p| grow(p.origin));
        self.pickups.iter().for_each(|p| grow(p.origin));
        self.lights.iter().for_each(|p| grow(p.origin));
        self.effects.iter().for_each(|p| grow(p.origin));
        self.sounds.iter().for_each(|p| grow(p.origin));
        lo[0].is_finite().then_some((lo, hi))
    }
}

pub fn prefabs_dir() -> std::path::PathBuf {
    sandbox_maps_dir().join("Prefabs")
}

/// The saved prefabs' names, sorted: `name`, or `folder/name` for one in a
/// folder (one level).
pub fn list_prefabs() -> Vec<String> {
    ensure_starter_prefabs();
    let json_stems = |dir: &std::path::Path| -> Vec<String> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                (path.extension()? == "json").then(|| path.file_stem()?.to_str().map(str::to_owned))?
            })
            .collect()
    };
    let root = prefabs_dir();
    let mut names = json_stems(&root);
    for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(folder) = path.file_name().and_then(|f| f.to_str())
        {
            names.extend(json_stems(&path).into_iter().map(|n| format!("{folder}/{n}")));
        }
    }
    names.sort();
    names
}

/// A prefab's file (`name` may be `folder/name`).
pub fn prefab_path(name: &str) -> std::path::PathBuf {
    prefabs_dir().join(format!("{name}.json"))
}

/// A prefab's picture, when one was taken.
pub fn prefab_picture_path(name: &str) -> std::path::PathBuf {
    prefabs_dir().join(format!("{name}.png"))
}

/// A few prefabs to start from, written once into `prefabs/starter/`.
fn ensure_starter_prefabs() {
    let dir = prefabs_dir().join("starter");
    if dir.exists() {
        return;
    }
    let b = |min: [f32; 3], max: [f32; 3], look: &str| Block { min, max, look: look.to_owned(), ..Default::default() };
    let mut kits: Vec<(&str, Vec<Block>)> = Vec::new();
    // Waist-high cover: a long wall with two short returns.
    kits.push(("cover_wall", vec![
        b([-128.0, -8.0, 0.0], [128.0, 8.0, 44.0], "concrete"),
        b([-128.0, 8.0, 0.0], [-112.0, 56.0, 44.0], "concrete"),
        b([112.0, 8.0, 0.0], [128.0, 56.0, 44.0], "concrete"),
    ]));
    // A room with a doorway and a roof.
    let (w, h, t) = (192.0, 128.0, 8.0);
    kits.push(("small_room", vec![
        b([-w, -w, 0.0], [w, -w + t, h], "plaster"),
        b([-w, w - t, 0.0], [w, w, h], "plaster"),
        b([-w, -w, 0.0], [-w + t, w, h], "plaster"),
        b([w - t, -w, 0.0], [w, -32.0, h], "plaster"),
        b([w - t, 32.0, 0.0], [w, w, h], "plaster"),
        b([w - t, -32.0, 96.0], [w, 32.0, h], "plaster"),
        b([-w, -w, h], [w, w, h + t], "concrete"),
        b([-w + t, -w + t, 0.0], [w - t, w - t, 2.0], "wood"),
    ]));
    // A plank bridge with rails.
    kits.push(("bridge", vec![
        b([-256.0, -48.0, 120.0], [256.0, 48.0, 128.0], "wood"),
        b([-256.0, -48.0, 128.0], [256.0, -44.0, 168.0], "wood"),
        b([-256.0, 44.0, 128.0], [256.0, 48.0, 168.0], "wood"),
        b([-264.0, -48.0, 0.0], [-248.0, 48.0, 120.0], "concrete"),
        b([248.0, -48.0, 0.0], [264.0, 48.0, 120.0], "concrete"),
    ]));
    // A watchtower: four legs, a deck, a low wall and a ladder.
    let mut tower = vec![
        b([-64.0, -64.0, 256.0], [64.0, 64.0, 264.0], "wood"),
        b([-64.0, -64.0, 264.0], [64.0, -56.0, 304.0], "wood"),
        b([-64.0, 56.0, 264.0], [64.0, 64.0, 304.0], "wood"),
        b([56.0, -64.0, 264.0], [64.0, 64.0, 304.0], "wood"),
    ];
    for (x, y) in [(-64.0, -64.0), (56.0, -64.0), (-64.0, 56.0), (56.0, 56.0)] {
        tower.push(b([x, y, 0.0], [x + 8.0, y + 8.0, 256.0], "wood"));
    }
    tower.push(Block { ladder: true, ..b([-72.0, -16.0, 0.0], [-64.0, 16.0, 264.0], "metal") });
    kits.push(("watchtower", tower));
    // Stairs up to a landing.
    kits.push(("stairs_landing", vec![
        Block { shape: Some(Shape::Stairs), ramp: Some("+x".into()), ..b([-192.0, -48.0, 0.0], [0.0, 48.0, 128.0], "concrete") },
        b([0.0, -96.0, 0.0], [192.0, 96.0, 128.0], "concrete"),
    ]));
    // Crates to hide behind.
    kits.push(("pillars", vec![
        Block { shape: Some(Shape::Cylinder), ..b([-160.0, -24.0, 0.0], [-112.0, 24.0, 192.0], "concrete") },
        Block { shape: Some(Shape::Cylinder), ..b([-24.0, -24.0, 0.0], [24.0, 24.0, 192.0], "concrete") },
        Block { shape: Some(Shape::Cylinder), ..b([112.0, -24.0, 0.0], [160.0, 24.0, 192.0], "concrete") },
        Block { shape: Some(Shape::Arch), ..b([-192.0, -16.0, 192.0], [192.0, 16.0, 256.0], "concrete") },
    ]));
    for (name, blocks) in kits {
        let prefab = Prefab { blocks, ..Default::default() };
        if let Err(e) = save_prefab(&format!("starter/{name}"), &prefab) {
            diag::warn!(World, "sandbox: starter prefab `{name}` not written — {e}");
        }
    }
}

pub fn load_prefab(name: &str) -> Result<Prefab, String> {
    let path = prefab_path(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save_prefab(name: &str, prefab: &Prefab) -> Result<std::path::PathBuf, String> {
    let path = prefab_path(name);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(prefab).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

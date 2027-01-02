use fastfile_iw4::ZoneStream;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntermissionView {
    pub origin: [f32; 3],

    pub angles: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpawnPoint {
    pub classname: String,

    pub origin: [f32; 3],

    pub angles: [f32; 3],

    pub script_linkto: String,

    pub script_destructable_area: String,
}

impl SpawnPoint {
    pub fn is_initial(&self) -> bool {
        self.classname.ends_with("_start")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptModelId(pub(crate) u32);

impl ScriptModelId {
    pub const fn from_source_ordinal(ordinal: u32) -> Self {
        Self(ordinal)
    }

    pub const fn source_ordinal(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptBrushModelPlacement {
    pub source_ordinal: u32,

    pub cmodel_handle: u32,
    pub origin: [f32; 3],
    pub angles: [f32; 3],
    pub targetname: String,

    pub gameobject: String,

    pub script_exploder: String,

    pub script_accumulate: Option<i32>,

    pub script_threshold: Option<i32>,

    pub script_destructable_area: String,

    pub script_fxid: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptBrushModelLink {
    None,
    Linked(ScriptBrushModelPlacement),

    Ambiguous { target: String, matches: usize },
}

impl Default for ScriptBrushModelLink {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScriptModelPlacement {
    pub id: ScriptModelId,

    pub model: String,

    pub origin: [f32; 3],

    pub angles: [f32; 3],

    pub lighting_origin: Option<[f32; 3]>,

    pub gameobject: String,
    pub targetname: String,
    pub script_noteworthy: String,
    pub destructible_type: String,

    pub destructible_def: String,

    pub script_exploder: String,

    pub target: String,

    pub brush_link: ScriptBrushModelLink,

    pub script_accumulate: Option<i32>,

    pub script_threshold: Option<i32>,

    pub script_destructable_area: String,

    pub script_fxid: String,
}

pub fn exploding_prop_machine(
    targetname: &str,
    script_noteworthy: &str,
    destructible_type: &str,
) -> Option<&'static str> {
    if targetname.eq_ignore_ascii_case("explodable_barrel")
        || script_noteworthy.eq_ignore_ascii_case("explodable_barrel")
    {
        return Some("explodable_barrel");
    }
    if targetname.eq_ignore_ascii_case("flammable_crate")
        || script_noteworthy.eq_ignore_ascii_case("flammable_crate")
    {
        return Some("flammable_crate");
    }
    if has_ascii_prefix(destructible_type, "toy_propane") {
        return Some("propane");
    }
    if has_ascii_prefix(destructible_type, "toy_oxygen") {
        return Some("oxygen");
    }
    if destructible_type.eq_ignore_ascii_case("destructible_gaspump") {
        return Some("gaspump");
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapUseTrigger {
    pub hulls: Option<Vec<MapTriggerHull>>,
    pub target: String,
    pub source_ordinal: u32,
    pub classname: String,
    pub origin: [f32; 3],
    pub angles: [f32; 3],
    pub targetname: String,
    pub script_label: String,
    pub gameobject: String,
    pub radius: Option<f32>,
    pub height: Option<f32>,

    pub model: String,

    pub target_struct_angles: Option<[f32; 3]>,
}

const MAP_USE_TRIGGER_CLASSNAMES: &[&str] = &[
    "trigger_radius",
    "trigger_use_touch",
    "trigger_use",
    "trigger_multiple",
];

pub fn parse_map_use_triggers(text: &str) -> Vec<MapUseTrigger> {
    let entities: Vec<_> = parse_entities(text).collect();
    let structs: Vec<(&str, [f32; 3])> = entities
        .iter()
        .filter(|entity| entity.classname == Some("script_struct"))
        .filter_map(|entity| Some((entity.targetname?, entity.angles.unwrap_or([0.0; 3]))))
        .collect();
    entities
        .into_iter()
        .enumerate()
        .filter_map(|(ordinal, entity)| {
            let classname = entity.classname?;
            if !MAP_USE_TRIGGER_CLASSNAMES.contains(&classname) {
                return None;
            }
            let target = entity.target.unwrap_or("");
            let target_struct_angles = structs
                .iter()
                .find(|(name, _)| *name == target)
                .map(|(_, angles)| *angles);
            Some(MapUseTrigger {
                hulls: None,
                target: target.to_owned(),
                source_ordinal: u32::try_from(ordinal).ok()?,
                classname: classname.to_owned(),
                origin: entity.origin?,
                angles: entity.angles.unwrap_or([0.0; 3]),
                targetname: entity.targetname.unwrap_or("").to_owned(),
                script_label: entity.script_label.unwrap_or("").to_owned(),
                gameobject: entity.gameobject.unwrap_or("").to_owned(),
                radius: parse_finite_f32(entity.radius),
                height: parse_finite_f32(entity.height),
                model: entity.model.unwrap_or("").to_owned(),
                target_struct_angles,
            })
        })
        .collect()
}

fn parse_finite_f32(value: Option<&str>) -> Option<f32> {
    value?.trim().parse().ok().filter(|v: &f32| v.is_finite())
}

fn parse_i32(value: &str) -> Option<i32> {
    value.trim().parse().ok()
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlagDescriptor {
    pub origin: [f32; 3],
    pub script_linkname: String,
    pub script_linkto: String,
}

pub fn parse_flag_descriptors(text: &str) -> Vec<FlagDescriptor> {
    parse_entities(text)
        .filter_map(|entity| {
            if entity.targetname != Some("flag_descriptor") {
                return None;
            }
            Some(FlagDescriptor {
                origin: entity.origin?,
                script_linkname: entity.script_linkname.unwrap_or("").to_owned(),
                script_linkto: entity.script_linkto.unwrap_or("").to_owned(),
            })
        })
        .collect()
}

pub fn flag_descriptors(s: &ZoneStream<'_>) -> Vec<FlagDescriptor> {
    let Some(text) = entity_string(s) else {
        return Vec::new();
    };
    parse_flag_descriptors(text)
}

pub fn flag_descriptors_t5(s: &fastfile_t5::ZoneStream<'_>) -> Vec<FlagDescriptor> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    parse_flag_descriptors(text)
}

pub fn flag_descriptors_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Vec<FlagDescriptor> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    parse_flag_descriptors(text)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapScriptStruct {
    pub targetname: String,
    pub origin: [f32; 3],
    pub angles: [f32; 3],
    pub target: String,
    pub script_int: Option<i32>,
}

pub fn parse_map_script_structs(text: &str) -> Vec<MapScriptStruct> {
    parse_entities(text)
        .filter_map(|entity| {
            if entity.classname != Some("script_struct") {
                return None;
            }
            Some(MapScriptStruct {
                targetname: entity.targetname.unwrap_or("").to_owned(),
                origin: entity.origin?,
                angles: entity.angles.unwrap_or([0.0; 3]),
                target: entity.target.unwrap_or("").to_owned(),
                script_int: entity.script_int,
            })
        })
        .collect()
}

pub fn map_script_structs(s: &ZoneStream<'_>) -> Vec<MapScriptStruct> {
    let Some(text) = entity_string(s) else {
        return Vec::new();
    };
    parse_map_script_structs(text)
}

pub fn map_script_structs_t5(s: &fastfile_t5::ZoneStream<'_>) -> Vec<MapScriptStruct> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    parse_map_script_structs(text)
}

pub fn map_script_structs_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Vec<MapScriptStruct> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    parse_map_script_structs(text)
}

pub fn map_use_triggers(s: &ZoneStream<'_>) -> Vec<MapUseTrigger> {
    let Some(text) = entity_string(s) else {
        return Vec::new();
    };
    let mut triggers = parse_map_use_triggers(text);
    if let Some(geo) = s.map_ents() {
        for trigger in &mut triggers {
            if let Some(index) = trigger
                .model
                .strip_prefix('?')
                .and_then(|v| v.parse::<usize>().ok())
            {
                trigger.hulls = capture_trigger_hulls(s, geo, index);
            }
        }
    }
    triggers
}

pub fn map_use_triggers_t5(s: &fastfile_t5::ZoneStream<'_>) -> Vec<MapUseTrigger> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    parse_map_use_triggers(text)
}

pub fn map_use_triggers_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Vec<MapUseTrigger> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    let mut triggers = parse_map_use_triggers(text);
    if let Some(geo) = s.map_ents() {
        for trigger in &mut triggers {
            if let Some(index) = trigger.model.strip_prefix('?').and_then(|v| v.parse().ok()) {
                trigger.hulls = capture_iw5_trigger_hulls(s, geo, index);
            }
        }
    }
    triggers
}

fn has_ascii_prefix(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

impl ScriptModelPlacement {
    pub fn exploding_prop_machine(&self) -> Option<&'static str> {
        exploding_prop_machine(
            &self.targetname,
            &self.script_noteworthy,
            &self.destructible_type,
        )
    }
}

pub fn intermission_view(s: &ZoneStream<'_>) -> Option<IntermissionView> {
    let text = entity_string(s)?;
    parse_intermission_view(text)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapCorners {
    pub a: [f32; 2],
    pub b: [f32; 2],
}

const MP_SPAWN_CLASSNAMES: &[&str] = &[
    "mp_dm_spawn",
    "mp_dm_spawn_start",
    "mp_dom_spawn",
    "mp_dom_spawn_allies_start",
    "mp_dom_spawn_axis_start",
    "mp_dd_spawn_attacker",
    "mp_dd_spawn_attacker_a",
    "mp_dd_spawn_attacker_b",
    "mp_dd_spawn_attacker_start",
    "mp_dd_spawn_defender",
    "mp_dd_spawn_defender_a",
    "mp_dd_spawn_defender_b",
    "mp_dd_spawn_defender_start",
    // Team Deathmatch, Search and Destroy, Sabotage and Capture the Flag.
    // Without these a team mode has nowhere to put a player and they stay a
    // spectator who cannot move.
    "mp_tdm_spawn",
    "mp_tdm_spawn_allies_start",
    "mp_tdm_spawn_axis_start",
    "mp_sd_spawn_attacker",
    "mp_sd_spawn_defender",
    "mp_sab_spawn_allies",
    "mp_sab_spawn_allies_start",
    "mp_sab_spawn_axis",
    "mp_sab_spawn_axis_start",
    "mp_ctf_spawn_allies",
    "mp_ctf_spawn_allies_start",
    "mp_ctf_spawn_axis",
    "mp_ctf_spawn_axis_start",
];

pub fn dm_spawn_points(s: &ZoneStream<'_>, clip: Option<&crate::ClipCollision>) -> Vec<SpawnPoint> {
    entity_string(s).map_or_else(Vec::new, |text| dm_spawn_points_from_text(text, clip))
}

/// Spawn points from a map's entity text, standing in other spawns when it
/// has none of the MP ones.
pub fn dm_spawn_points_from_text(
    text: &str,
    clip: Option<&crate::ClipCollision>,
) -> Vec<SpawnPoint> {
    let spawns = parse_spawn_points(text, MP_SPAWN_CLASSNAMES);
    if !spawns.is_empty() {
        return spawns;
    }
    let custom = custom_mp_spawns(text);
    if custom.is_empty() {
        level_start_spawns(text, clip)
    } else {
        stand_in_spawns(&custom)
    }
}

/// CoD Online's spawn points. A map it made for one mode (Tunisia for Search
/// and Destroy, Quad for its challenge mode) has a lone placeholder for each
/// of the others, often outside the map: those modes get the real spawns.
pub fn dm_spawn_points_codol(
    s: &ZoneStream<'_>,
    clip: Option<&crate::ClipCollision>,
) -> Vec<SpawnPoint> {
    entity_string(s).map_or_else(Vec::new, |text| {
        let challenge = parse_spawn_points(
            text,
            &["mp_cha_spawn_allies_start", "mp_cha_spawn_axis_start"],
        );
        let spread = |first: &[SpawnPoint], second: &[SpawnPoint]| {
            let bounds = (parse_minimap_corners(text), deadly_volumes(s, text));
            spread_spawns(clip?, first, second, bounds)
        };
        fill_placeholder_spawns(dm_spawn_points_from_text(text, clip), &challenge, spread)
    })
}

/// Replaces lone placeholder spawns by the map's real ones, sides kept apart.
/// `challenge` are the spawns of a mode jmod does not have. With only the two
/// sides' to go by, the modes that spawn anywhere get spots spread over the
/// ground between them.
fn fill_placeholder_spawns(
    spawns: Vec<SpawnPoint>,
    challenge: &[SpawnPoint],
    spread: impl Fn(&[SpawnPoint], &[SpawnPoint]) -> Option<Vec<SpawnPoint>>,
) -> Vec<SpawnPoint> {
    /// A map with fewer lone classes than this just uses few spawns there.
    const PLACEHOLDER_CLASSES: usize = 5;
    const LONE: usize = 2;
    const REAL: usize = 4;
    let of = |name: &str| -> Vec<SpawnPoint> {
        let named = spawns.iter().chain(challenge).filter(|s| s.classname == name);
        named.cloned().collect()
    };
    let mut lone: Vec<String> = spawns.iter().map(|s| s.classname.clone()).collect();
    lone.sort_unstable();
    lone.dedup();
    lone.retain(|name| of(name).len() <= LONE);
    let sides = [
        ("mp_tdm_spawn_allies_start", "mp_tdm_spawn_axis_start"),
        ("mp_sd_spawn_attacker", "mp_sd_spawn_defender"),
        ("mp_cha_spawn_allies_start", "mp_cha_spawn_axis_start"),
    ]
    .map(|(first, second)| (of(first), of(second)))
    .into_iter()
    .find(|(first, second)| first.len() >= REAL && second.len() >= REAL);
    let Some((first, second)) = sides.filter(|_| lone.len() >= PLACEHOLDER_CLASSES) else {
        return spawns;
    };
    let anywhere = ["mp_dm_spawn", "mp_tdm_spawn", "mp_dom_spawn"]
        .map(of)
        .into_iter()
        .find(|real| real.len() >= REAL)
        .or_else(|| spread(&first, &second))
        .unwrap_or_else(|| first.iter().chain(&second).cloned().collect());
    let mut out = spawns;
    out.retain(|s| !lone.contains(&s.classname));
    for name in lone {
        let real = if name.contains("allies") || name.contains("attacker") {
            &first
        } else if name.contains("axis") || name.contains("defender") {
            &second
        } else {
            &anywhere
        };
        out.extend(real.iter().map(|spawn| SpawnPoint {
            classname: name.clone(),
            ..spawn.clone()
        }));
    }
    out
}

/// Where a map hurts whoever walks in: its hurt triggers and the radiation
/// around it, as (origin, volumes about it).
type DeadlyVolumes = Vec<([f32; 3], Vec<MapTriggerHull>)>;

fn deadly_volumes(s: &ZoneStream<'_>, text: &str) -> DeadlyVolumes {
    let Some(geo) = s.map_ents() else {
        return Vec::new();
    };
    parse_entities(text)
        .filter(|entity| {
            entity.classname == Some("trigger_hurt") || entity.targetname == Some("radiation")
        })
        .filter_map(|entity| {
            let index = entity.model?.strip_prefix('?')?.parse().ok()?;
            Some((entity.origin?, capture_trigger_hulls(s, geo, index)?))
        })
        .collect()
}

/// Whether a player standing at `spot` touches one of the volumes.
fn is_deadly(volumes: &DeadlyVolumes, spot: [f32; 3]) -> bool {
    volumes.iter().any(|(origin, hulls)| {
        // The middle of the player about the trigger, and half their size.
        let half = [15.0, 15.0, 35.0];
        let at: [f32; 3] =
            std::array::from_fn(|axis| spot[axis] - origin[axis] + if axis == 2 { 35.0 } else { 0.0 });
        hulls.iter().any(|hull| {
            (0..3).all(|axis| (at[axis] - hull.mid[axis]).abs() <= hull.half[axis] + half[axis])
                && hull.slabs.iter().all(|(dir, mid, reach)| {
                    let along: f32 = (0..3).map(|axis| at[axis] * dir[axis]).sum();
                    let size: f32 = (0..3).map(|axis| half[axis] * dir[axis].abs()).sum();
                    (along - mid).abs() <= reach + size
                })
        })
    })
}

/// Ground for spread spawns is tried in squares this wide, joined where a
/// player can step or hop both ways.
const SPREAD_SQUARE: f32 = 32.0;
const SPREAD_CLIMB: f32 = 36.0;
/// More squares than any of the maps has.
const SPREAD_LIMIT: usize = 60_000;
/// The most spots, the fewest worth using, and how close two may be.
const SPREAD_SPOTS: usize = 24;
const SPREAD_FEWEST: usize = 8;
const SPREAD_APART: f32 = 320.0;
/// How much longer than the straight line between the sides a way by a spot
/// may be: AWP Arena opens onto the desert around it.
const SPREAD_DETOUR: f32 = 1.4;
/// Room each spot has on every side.
const SPREAD_ROOM: f32 = 40.0;

/// Spawns spread evenly over the ground a player can walk between two sides'
/// own, each looking along its longest open view; `None` when the sides do
/// not join up.
fn spread_spawns(
    clip: &crate::ClipCollision,
    first: &[SpawnPoint],
    second: &[SpawnPoint],
    (map, deadly): (Option<MinimapCorners>, DeadlyVolumes),
) -> Option<Vec<SpawnPoint>> {
    let sweep = |from: [f32; 3], to: [f32; 3]| {
        clip.sweep_box(from, to, START_HULL.0, START_HULL.1, crate::MASK_PLAYER_SOLID)
    };
    let flat = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let start = walkable_start(clip, first.first()?)?.origin;
    let far = second.first()?.origin;
    let at = |(x, y): (i32, i32), z: f32| {
        [start[0] + x as f32 * SPREAD_SQUARE, start[1] + y as f32 * SPREAD_SQUARE, z]
    };
    let mut seen = std::collections::HashSet::from([(0i32, 0i32)]);
    let mut open = std::collections::VecDeque::from([((0i32, 0i32), start[2])]);
    let mut ground = Vec::new();
    while let Some(((x, y), z)) = open.pop_front() {
        ground.push(at((x, y), z));
        if ground.len() >= SPREAD_LIMIT {
            break;
        }
        for next in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if seen.contains(&next) {
                continue;
            }
            let raised = at(next, z + SPREAD_CLIMB);
            let across = sweep(at((x, y), z + SPREAD_CLIMB), raised);
            if across.startsolid || across.fraction < 1.0 {
                continue;
            }
            let down = sweep(raised, at(next, z - SPREAD_CLIMB));
            if down.startsolid || down.fraction >= 1.0 || down.normal[2] < 0.7 {
                continue;
            }
            seen.insert(next);
            if !is_deadly(&deadly, at(next, down.endpos[2] + 1.0)) {
                open.push_back((next, down.endpos[2] + 1.0));
            }
        }
    }
    if !ground.iter().any(|spot| flat(*spot, far) < 2.0 * SPREAD_SQUARE) {
        return None;
    }
    let turned = |spot: [f32; 3], turn: i32, turns: i32, reach: f32| {
        let (sin, cos) = (turn as f32 / turns as f32 * std::f32::consts::TAU).sin_cos();
        let from = [spot[0], spot[1], spot[2] + 18.0];
        let hit = sweep(from, [from[0] + cos * reach, from[1] + sin * reach, from[2]]);
        if hit.startsolid { 0.0 } else { hit.fraction }
    };
    let on_map = |spot: [f32; 3]| {
        map.is_none_or(|map| {
            (0..2).all(|axis| {
                let (low, high) = (map.a[axis].min(map.b[axis]), map.a[axis].max(map.b[axis]));
                (low..=high).contains(&spot[axis])
            })
        }) && flat(start, spot) + flat(spot, far) <= SPREAD_DETOUR * flat(start, far)
    };
    ground.retain(|spot| on_map(*spot));
    ground.retain(|spot| (0..8).all(|turn| turned(*spot, turn, 8, SPREAD_ROOM) >= 1.0));
    // Each next spot is the one farthest from those taken, the ends first.
    let mut gaps: Vec<f32> = ground.iter().map(|spot| flat(*spot, start)).collect();
    let mut out = Vec::new();
    while out.len() < SPREAD_SPOTS {
        let Some((index, _)) = gaps
            .iter()
            .enumerate()
            .filter(|(_, gap)| **gap >= SPREAD_APART)
            .max_by(|a, b| a.1.total_cmp(b.1))
        else {
            break;
        };
        let spot = ground[index];
        for (gap, other) in gaps.iter_mut().zip(&ground) {
            *gap = gap.min(flat(*other, spot));
        }
        let view = (0..16)
            .map(|turn| (turned(spot, turn, 16, 2000.0), turn))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(0.0, |(_, turn)| turn as f32 * 22.5);
        out.push(SpawnPoint {
            classname: String::new(),
            origin: spot,
            angles: [0.0, view, 0.0],
            script_linkto: String::new(),
            script_destructable_area: String::new(),
        });
    }
    (out.len() >= SPREAD_FEWEST).then_some(out)
}

/// A usermap built for a custom mode (Deathrun's `mp_jumper_spawn`) has
/// spawns under its own classnames: any `mp_*spawn*` it places.
fn custom_mp_spawns(text: &str) -> Vec<SpawnPoint> {
    let mut classnames: Vec<&str> = parse_entities(text)
        .filter_map(|entity| entity.classname)
        .filter(|classname| has_ascii_prefix(classname, "mp_") && classname.contains("spawn"))
        .collect();
    classnames.sort_unstable();
    classnames.dedup();
    parse_spawn_points(text, &classnames)
}

/// A single-player or Spec Ops map has no MP spawns: its player starts stand
/// in for every spawn kind a mode looks for.
pub fn player_start_spawns(text: &str) -> Vec<SpawnPoint> {
    stand_in_spawns(&parse_spawn_points(text, &["info_player_start"]))
}

/// The player hull a level start is tried with, and what stops it: what
/// stops a player in Sandbox, which cuts player clip away.
const START_HULL: ([f32; 3], [f32; 3]) = ([-15.0, -15.0, 0.0], [15.0, 15.0, 70.0]);
const START_MASK: u32 = crate::MASK_PLAYER_SOLID & !0x1_0000;
/// How far under a start its floor may be.
const START_DROP: f32 = 256.0;
/// A start with fewer open directions than this is a box, a vehicle or a wall.
const START_OPEN_DIRECTIONS: usize = 2;
const START_OPEN_DISTANCE: f32 = 96.0;
/// Ground is tried in squares this wide, up to `START_ROOMY` of them. An
/// authored start on less is a holding spot (Berlin's is a strip of its
/// distant scenery) the level's script moves the player out of.
const START_SQUARE: f32 = 64.0;
pub const START_ROOMY: usize = 400;
/// A start with none of a level's soldiers this near, when it has at least
/// `START_CAST` of them, waits out in the distant scenery for a flight or a
/// boat ride (Goalpost, Shock and Awe).
const START_REMOTE: f32 = 5000.0;
const START_CAST: usize = 20;
/// How many stand-ins to look for when no authored start can be used.
const START_STAND_INS: usize = 4;

/// Where a campaign, zombies or Spec Ops level puts its player: the zombies
/// maps' `initial_spawn_points`, then the player starts. A start can hang in
/// a vehicle, a holding box or the void until the level's script moves the
/// player, which Sandbox never runs; when `clip` shows none of them has a
/// floor with room to walk, the nearest places the level stands its own
/// people take over.
pub fn level_start_spawns(text: &str, clip: Option<&crate::ClipCollision>) -> Vec<SpawnPoint> {
    let point = |entity: &RawEntity<'_>| {
        Some(SpawnPoint {
            classname: entity.classname.unwrap_or("").to_owned(),
            origin: entity.origin?,
            angles: entity.angles.unwrap_or([0.0; 3]),
            script_linkto: String::new(),
            script_destructable_area: String::new(),
        })
    };
    let mut zombies = Vec::new();
    let mut players = Vec::new();
    let mut people = Vec::new();
    for entity in parse_entities(text) {
        let classname = entity.classname.unwrap_or("");
        let targetname = entity.targetname.unwrap_or("");
        let group = if targetname == "initial_spawn_points" {
            &mut zombies
        } else if has_ascii_prefix(classname, "info_player_start") {
            &mut players
        } else if has_ascii_prefix(classname, "actor_")
            || (has_ascii_prefix(classname, "script_")
                && (has_ascii_prefix(targetname, "start_")
                    || targetname.contains("player_respawn_point")))
        {
            &mut people
        } else {
            continue;
        };
        group.extend(point(&entity));
    }
    let Some(clip) = clip else {
        zombies.extend(players);
        return stand_in_spawns(&zombies);
    };
    // A zombies map's first room is small on purpose.
    let first_room: Vec<_> = zombies.iter().filter_map(|start| walkable_start(clip, start)).collect();
    if !first_room.is_empty() {
        return stand_in_spawns(&first_room);
    }
    zombies.extend(players);
    let starts = zombies;
    let good: Vec<_> = starts.iter().filter_map(|start| walkable_start(clip, start)).collect();
    let is_roomy = |start: &SpawnPoint| walk_area(clip, start.origin, START_ROOMY) >= START_ROOMY;
    let distance = |a: &SpawnPoint, b: &SpawnPoint| {
        (0..3).map(|axis| (a.origin[axis] - b.origin[axis]).powi(2)).sum::<f32>().sqrt()
    };
    let cast: Vec<_> = people.iter().filter(|p| has_ascii_prefix(&p.classname, "actor_")).collect();
    let is_remote = |start: &SpawnPoint| {
        cast.len() >= START_CAST && cast.iter().all(|actor| distance(actor, start) > START_REMOTE)
    };
    let roomy: Vec<_> =
        good.iter().filter(|start| !is_remote(start) && is_roomy(start)).cloned().collect();
    if !roomy.is_empty() {
        return stand_in_spawns(&roomy);
    }
    if let Some(first) = starts.first() {
        people.sort_by(|a, b| distance(a, first).total_cmp(&distance(b, first)));
    }
    let stand_ins: Vec<_> = people
        .iter()
        .filter_map(|person| walkable_start(clip, person))
        .filter(is_roomy)
        .take(START_STAND_INS)
        .collect();
    let best = [stand_ins, good, starts].into_iter().find(|spots| !spots.is_empty());
    stand_in_spawns(&best.unwrap_or_default())
}

/// The player starts of a level whose own are of no use, at a spot chosen by
/// hand; `None` when `origin` has no floor to stand on.
pub fn chosen_start(clip: &crate::ClipCollision, origin: [f32; 3], yaw: f32) -> Option<Vec<SpawnPoint>> {
    let start = SpawnPoint {
        classname: String::new(),
        origin,
        angles: [0.0, yaw, 0.0],
        script_linkto: String::new(),
        script_destructable_area: String::new(),
    };
    walkable_start(clip, &start).map(|start| stand_in_spawns(&[start]))
}

/// How many `START_SQUARE` squares a player can walk to from `origin`, up to
/// `limit`: over steps and down drops of a storey, never off an edge.
pub fn walk_area(clip: &crate::ClipCollision, origin: [f32; 3], limit: usize) -> usize {
    const STEP: f32 = 18.0;
    const DROP: f32 = 128.0;
    let sweep = |from: [f32; 3], to: [f32; 3]| {
        clip.sweep_box(from, to, START_HULL.0, START_HULL.1, START_MASK)
    };
    let mut seen = std::collections::HashSet::from([(0i32, 0i32)]);
    let mut open = std::collections::VecDeque::from([((0i32, 0i32), origin[2])]);
    let mut squares = 0;
    while let Some(((x, y), z)) = open.pop_front() {
        squares += 1;
        if squares >= limit {
            break;
        }
        let at = |(x, y): (i32, i32), z: f32| {
            [origin[0] + x as f32 * START_SQUARE, origin[1] + y as f32 * START_SQUARE, z]
        };
        for next in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            if seen.contains(&next) {
                continue;
            }
            let raised = at(next, z + STEP);
            let across = sweep(at((x, y), z + STEP), raised);
            if across.startsolid || across.fraction < 1.0 {
                continue;
            }
            let down = sweep(raised, at(next, z - DROP));
            if down.startsolid || down.fraction >= 1.0 || down.normal[2] < 0.7 {
                continue;
            }
            seen.insert(next);
            open.push_back((next, down.endpos[2] + 1.0));
        }
    }
    squares
}

/// `start` set down on its floor, when there is one and room to walk off it.
fn walkable_start(clip: &crate::ClipCollision, start: &SpawnPoint) -> Option<SpawnPoint> {
    let sweep = |from: [f32; 3], to: [f32; 3]| {
        clip.sweep_box(from, to, START_HULL.0, START_HULL.1, START_MASK)
    };
    let [x, y, z] = start.origin;
    let floor = [24.0, 4.0]
        .into_iter()
        .map(|lift| sweep([x, y, z + lift], [x, y, z - START_DROP]))
        .find(|hit| !hit.startsolid && hit.fraction < 1.0 && hit.normal[2] >= 0.7)?
        .endpos;
    let step = [floor[0], floor[1], floor[2] + 18.0];
    let open = (0..8)
        .filter(|turn| {
            let (sin, cos) = (*turn as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let to = [
                step[0] + cos * START_OPEN_DISTANCE,
                step[1] + sin * START_OPEN_DISTANCE,
                step[2],
            ];
            let hit = sweep(step, to);
            !hit.startsolid && hit.fraction >= 1.0
        })
        .count();
    (open >= START_OPEN_DIRECTIONS).then(|| SpawnPoint {
        origin: [floor[0], floor[1], floor[2] + 1.0],
        ..start.clone()
    })
}

/// A map with none of the MP spawns a mode looks for (a single-player or
/// Spec Ops map's player starts, a usermap's custom spawns): each of its
/// spawns stands in for every spawn kind.
fn stand_in_spawns(starts: &[SpawnPoint]) -> Vec<SpawnPoint> {
    let mut out = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let team_start = if i % 2 == 0 {
            "mp_tdm_spawn_allies_start"
        } else {
            "mp_tdm_spawn_axis_start"
        };
        for classname in ["mp_dm_spawn", "mp_tdm_spawn", team_start] {
            out.push(SpawnPoint {
                classname: classname.to_owned(),
                // Level: some starts look up or down into a scripted intro.
                angles: [0.0, start.angles[1], 0.0],
                ..start.clone()
            });
        }
    }
    out
}

pub fn minimap_corners(s: &ZoneStream<'_>) -> Option<MinimapCorners> {
    let text = entity_string(s)?;
    parse_minimap_corners(text)
}

pub fn worldspawn_north_yaw(s: &ZoneStream<'_>) -> Option<f32> {
    let text = entity_string(s)?;
    parse_worldspawn_north_yaw(text)
}

pub fn minimap_corners_t5(s: &fastfile_t5::ZoneStream<'_>) -> Option<MinimapCorners> {
    let text = entity_string_t5(s)?;
    parse_minimap_corners(text)
}

pub fn minimap_corners_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Option<MinimapCorners> {
    let text = entity_string_iw5(s)?;
    parse_minimap_corners(text)
}

pub fn worldspawn_north_yaw_t5(s: &fastfile_t5::ZoneStream<'_>) -> Option<f32> {
    parse_worldspawn_north_yaw(entity_string_t5(s)?)
}

pub fn worldspawn_north_yaw_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Option<f32> {
    parse_worldspawn_north_yaw(entity_string_iw5(s)?)
}

pub fn script_model_placements(s: &ZoneStream<'_>) -> Vec<ScriptModelPlacement> {
    let Some(text) = entity_string(s) else {
        return Vec::new();
    };
    script_model_placements_from_entity_text(text)
}

pub fn intermission_view_t5(s: &fastfile_t5::ZoneStream<'_>) -> Option<IntermissionView> {
    let text = entity_string_t5(s)?;
    parse_intermission_view(text)
}

pub fn dm_spawn_points_t5(
    s: &fastfile_t5::ZoneStream<'_>,
    clip: Option<&crate::ClipCollision>,
) -> Vec<SpawnPoint> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    let spawns = dm_spawn_points_treyarch(text);
    if spawns.is_empty() {
        level_start_spawns(text, clip)
    } else {
        spawns
    }
}

/// Treyarch's spawn classnames (T5 and T6 entity strings): `mp_dem_*` for
/// IW4's `mp_dd_*`.
pub fn dm_spawn_points_treyarch(text: &str) -> Vec<SpawnPoint> {
    let names: Vec<_> = MP_SPAWN_CLASSNAMES
        .iter()
        .map(|name| name.replace("mp_dd_", "mp_dem_"))
        .collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let mut spawns = parse_spawn_points(text, &names);
    for spawn in &mut spawns {
        if let Some(suffix) = spawn.classname.strip_prefix("mp_dem_") {
            spawn.classname = format!("mp_dd_{suffix}");
        }
    }
    spawns
}

pub fn script_model_placements_t5(s: &fastfile_t5::ZoneStream<'_>) -> Vec<ScriptModelPlacement> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    script_model_placements_from_entity_text(&with_made_models(text))
}

/// A map's text with what its match would only make as it goes.
fn with_made_models(text: &str) -> std::borrow::Cow<'_, str> {
    let text = with_perk_machines(text);
    let made = if text.contains("\"sq_sundial\"") {
        quest_models(&text)
    } else if text.contains("\"sq_knife_switch\"") {
        moon_models(&text)
    } else {
        return text;
    };
    (text.into_owned() + &made).into()
}

/// The things of Shangri-La's quest that its text only has spots for: each
/// as a model of its own, for the match to hide, show and move.
fn quest_models(text: &str) -> String {
    let mut out = String::new();
    let mut glyphs = 0;
    for block in text.split('}') {
        let value = |key: &str| {
            let (_, rest) = block.split_once(&format!("\"{key}\" \""))?;
            rest.split_once('"').map(|(v, _)| v)
        };
        let (Some(name), Some(origin)) = (value("targetname"), value("origin")) else {
            continue;
        };
        let own = value("model").unwrap_or_default().to_owned();
        let made: Vec<(&str, String)> = match name {
            "sq_oafc_switch" => vec![("switch", own)],
            "sq_oafc_tileset1" => vec![("tile1", own), ("blank1", "p_ztem_glyphs_00".to_owned())],
            "sq_oafc_tileset2" => vec![("tile2", own), ("blank2", "p_ztem_glyphs_00".to_owned())],
            "sq_dgcwf_sw1" => vec![("lever", own)],
            "sq_lgs_crystal" => {
                vec![("fallen", own), ("small", "fxanim_zom_ztem_crystal_small_mod".to_owned())]
            }
            "sq_bttp_glyph" => {
                glyphs += 1;
                vec![
                    ("rough", format!("p_ztem_glyphs_{glyphs:02}_unfinished")),
                    ("cut", format!("p_ztem_glyphs_{glyphs:02}_unlit")),
                ]
            }
            "sq_crystals" if own == "p_ztem_crystal_holder" => {
                vec![("holder", own), ("crystal", "p_ztem_crystal_and_holder".to_owned())]
            }
            "sq_crystals" => vec![("crystal", own)],
            "dynamite_pos" => vec![("dynamite", own)],
            "sq_wall" => vec![("broken", "p_ztem_temple_wall_broken".to_owned())],
            "sq_radios" => vec![("radio", own)],
            _ => continue,
        };
        let angles = value("angles").unwrap_or("0 0 0");
        let number = value("script_int").unwrap_or("0");
        for (what, model) in made {
            out += &format!(
                "{{\n\"classname\" \"script_model\"\n\"targetname\" \"sq_made_{what}\"\n\"model\" \"{model}\"\n\
                 \"origin\" \"{origin}\"\n\"angles\" \"{angles}\"\n\"script_int\" \"{number}\"\n}}\n"
            );
        }
    }
    out
}

/// The same for Moon's quest, and the Earth above it, which only the clients
/// of the original would put up.
fn moon_models(text: &str) -> String {
    let mut out = String::new();
    let mut make = |what: &str, model: &str, origin: &str, angles: &str| {
        out += &format!(
            "{{\n\"classname\" \"script_model\"\n\"targetname\" \"sq_made_{what}\"\n\"model\" \"{model}\"\n\
             \"origin\" \"{origin}\"\n\"angles\" \"{angles}\"\n}}\n"
        );
    };
    let mut reels = 0;
    for block in text.split('}') {
        let value = |key: &str| {
            let (_, rest) = block.split_once(&format!("\"{key}\" \""))?;
            rest.split_once('"').map(|(v, _)| v)
        };
        let (Some(model), Some(origin)) = (value("model"), value("origin")) else {
            continue;
        };
        let angles = value("angles").unwrap_or("0 0 0");
        if value("script_noteworthy") == Some("sq_ss_terminal") {
            for colour in ["red", "green", "blue", "yellow"] {
                make(colour, &format!("{model}_{colour}"), origin, angles);
            }
            continue;
        }
        if value("classname") == Some("script_struct") {
            match model {
                "p_zom_moon_button_console_lid" => make("lid", model, origin, angles),
                "p_zom_moon_py_capacitor" => make("capacitor", model, origin, angles),
                "p_zom_moon_py_collector_fill" => make("fill", model, origin, angles),
                _ => {}
            }
        }
        match value("targetname").unwrap_or_default() {
            "sq_sam" => {
                make("girl", model, origin, angles);
                const EARTH: [&str; 2] = ["-22060.8 -121800 34463.4", "18 78 22"];
                make("earth", "p_zom_moon_earth", EARTH[0], EARTH[1]);
                make("earth_gone", "p_zom_moon_earth_dest", EARTH[0], EARTH[1]);
            }
            "sq_wire_final" => make("wire", model, origin, angles),
            "sq_cassimir_plates" => make("plate", model, origin, angles),
            "sq_charge_vg_pos" => make("device", model, origin, angles),
            "sq_ctvg_terminal" => {
                make("key_red", &format!("{model}_red"), origin, angles);
                make("key_green", &format!("{model}_green"), origin, angles);
            }
            "vs_stage_1a" => make("egg", model, origin, angles),
            "struct_cover" => make("cover", model, origin, angles),
            "sq_datalog" => {
                reels += 1;
                if reels == 1 {
                    make("reel", model, origin, angles);
                }
            }
            _ => {}
        }
    }
    out
}

/// Shangri-La draws lots for which perk stands where: every machine is the
/// same in its text. Here each gets one of its own, and the match shuffles
/// them.
fn with_perk_machines(text: &str) -> std::borrow::Cow<'_, str> {
    const RANDOM: &str = "\"zombie_vending_random\"";
    if !text.contains(RANDOM) {
        return text.into();
    }
    // Two machines only ever sell one of the first two.
    let mut few = [("specialty_armorvest", "jugg"), ("specialty_fastreload", "sleight")].into_iter();
    let mut any = [
        ("specialty_longersprint", "marathon"),
        ("specialty_flakjacket", "nuke"),
        ("specialty_deadshot", "ads"),
        ("specialty_rof", "doubletap"),
    ]
    .into_iter();
    let value = |block: &str, key: &str| {
        let (_, rest) = block.split_once(&format!("\"{key}\" \""))?;
        rest.split_once('"').map(|(v, _)| v.to_owned())
    };
    let mut models = Vec::new();
    let sold: Vec<String> = text
        .split('}')
        .map(|block| {
            if !block.contains(RANDOM) {
                return block.to_owned();
            }
            let lot = if block.contains("\"script_parameters\"") { few.next() } else { any.next() };
            let (Some((perk, model)), Some(target)) = (lot, value(block, "target")) else {
                return block.to_owned();
            };
            models.push((format!("\"targetname\" \"{target}\""), format!("\"zombie_vending_{model}\"")));
            block.replace(RANDOM, &format!("\"zombie_vending\"\n\"script_noteworthy\" \"{perk}\""))
        })
        .collect();
    sold.iter()
        .map(|block| match models.iter().find(|(name, _)| block.contains(name.as_str())) {
            Some((_, model)) => block.replace("\"zombie_vending_sleight\"", model),
            None => block.clone(),
        })
        .collect::<Vec<_>>()
        .join("}")
        .into()
}

pub fn dm_spawn_points_iw5(
    s: &fastfile_iw5::ZoneStream<'_>,
    clip: Option<&crate::ClipCollision>,
) -> Vec<SpawnPoint> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    let spawns = parse_spawn_points(text, MP_SPAWN_CLASSNAMES);
    if spawns.is_empty() {
        level_start_spawns(text, clip)
    } else {
        spawns
    }
}

pub fn intermission_view_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Option<IntermissionView> {
    let text = entity_string_iw5(s)?;
    parse_intermission_view(text)
}

pub fn script_model_placements_iw5(s: &fastfile_iw5::ZoneStream<'_>) -> Vec<ScriptModelPlacement> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    script_model_placements_from_entity_text(text)
}

pub fn script_brush_model_placements(s: &ZoneStream<'_>) -> Vec<ScriptBrushModelPlacement> {
    let Some(text) = entity_string(s) else {
        return Vec::new();
    };
    parse_script_brush_model_placements(text)
}

pub fn script_brush_model_placements_t5(
    s: &fastfile_t5::ZoneStream<'_>,
) -> Vec<ScriptBrushModelPlacement> {
    let Some(text) = entity_string_t5(s) else {
        return Vec::new();
    };
    parse_script_brush_model_placements(text)
}

pub fn script_brush_model_placements_iw5(
    s: &fastfile_iw5::ZoneStream<'_>,
) -> Vec<ScriptBrushModelPlacement> {
    let Some(text) = entity_string_iw5(s) else {
        return Vec::new();
    };
    parse_script_brush_model_placements(text)
}

fn entity_string<'a>(s: &'a ZoneStream<'_>) -> Option<&'a str> {
    let map_ents = s.map_ents()?;
    let ptr = map_ents.entity_string?;
    let bytes = s.slice_at(ptr, 0, map_ents.entity_chars).ok()?;
    core::str::from_utf8(bytes).ok()
}

pub fn map_ents_entity_string<'a>(s: &'a ZoneStream<'_>) -> Option<&'a str> {
    entity_string(s)
}

pub fn map_ents_entity_string_t5<'a>(s: &'a fastfile_t5::ZoneStream<'_>) -> Option<std::borrow::Cow<'a, str>> {
    entity_string_t5(s).map(with_made_models)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapEntsKeyCensus {
    pub quoted_pairs: u32,
    pub unquoted_named: u32,
    pub iw5_numbered: u32,
}

impl MapEntsKeyCensus {
    pub fn style(self) -> &'static str {
        match (
            self.quoted_pairs > 0,
            self.unquoted_named > 0,
            self.iw5_numbered > 0,
        ) {
            (true, false, false) => "quoted",
            (false, true, false) => "unquoted",
            (false, false, true) => "iw5-numbered",
            (false, false, false) => "none",
            _ => "mixed",
        }
    }

    pub fn report_line(self) -> String {
        format!(
            "mapents keys={} quoted={} unquoted={} numbered={}",
            self.style(),
            self.quoted_pairs,
            self.unquoted_named,
            self.iw5_numbered
        )
    }
}

pub fn census_entity_string_keys(text: &str) -> MapEntsKeyCensus {
    let mut census = MapEntsKeyCensus {
        quoted_pairs: 0,
        unquoted_named: 0,
        iw5_numbered: 0,
    };
    for line in text.lines() {
        match entity_string_pair_kind(line) {
            Some("quoted") => census.quoted_pairs += 1,
            Some("unquoted") => census.unquoted_named += 1,
            Some("iw5-numbered") => census.iw5_numbered += 1,
            _ => {}
        }
    }
    census
}

fn entity_string_pair_kind(line: &str) -> Option<&'static str> {
    let line = line.trim();
    if line.is_empty() || line == "{" || line == "}" || line.starts_with("//") {
        return None;
    }
    if quoted_pair(line).is_some() {
        return Some("quoted");
    }
    let (key, rest) = line.split_once(' ')?;
    if !rest.contains('"') {
        return None;
    }
    if key.chars().all(|c| c.is_ascii_digit()) {
        Some("iw5-numbered")
    } else {
        Some("unquoted")
    }
}

fn entity_string_t5<'a>(s: &'a fastfile_t5::ZoneStream<'_>) -> Option<&'a str> {
    let map_ents = s.map_ents()?;
    let ptr = map_ents.entity_string?;
    let bytes = s.slice_at(ptr, 0, map_ents.entity_chars).ok()?;
    core::str::from_utf8(bytes).ok()
}

fn entity_string_iw5<'a>(s: &'a fastfile_iw5::ZoneStream<'_>) -> Option<&'a str> {
    let map_ents = s.map_ents()?;
    let ptr = map_ents.entity_string?;
    let bytes = s.slice_at(ptr, 0, map_ents.entity_chars).ok()?;
    core::str::from_utf8(bytes).ok()
}

pub fn parse_intermission_view(text: &str) -> Option<IntermissionView> {
    for entity in parse_entities(text) {
        if entity.classname.as_deref() == Some("mp_global_intermission") {
            return Some(IntermissionView {
                origin: entity.origin?,
                angles: entity.angles.unwrap_or([0.0, 0.0, 0.0]),
            });
        }
    }
    None
}

fn parse_spawn_points(text: &str, classnames: &[&str]) -> Vec<SpawnPoint> {
    let mut out = Vec::new();
    for entity in parse_entities(text) {
        let Some(classname) = entity.classname else {
            continue;
        };
        if !classnames.iter().any(|want| *want == classname) {
            continue;
        }
        let Some(origin) = entity.origin else {
            continue;
        };
        out.push(SpawnPoint {
            classname: classname.to_owned(),
            origin,
            angles: entity.angles.unwrap_or([0.0, 0.0, 0.0]),
            script_linkto: entity.script_linkto.unwrap_or("").to_owned(),
            script_destructable_area: entity.script_destructable_area.unwrap_or("").to_owned(),
        });
    }
    out
}

pub fn spawn_points_from_entity_text(text: &str, classnames: &[&str]) -> Vec<SpawnPoint> {
    parse_spawn_points(text, classnames)
}

pub fn parse_minimap_corners(text: &str) -> Option<MinimapCorners> {
    let mut corners: Vec<[f32; 2]> = Vec::new();
    for entity in parse_entities(text) {
        if entity.targetname.as_deref() != Some("minimap_corner") {
            continue;
        }
        let Some(origin) = entity.origin else {
            continue;
        };
        corners.push([origin[0], origin[1]]);
    }
    if corners.len() != 2 {
        return None;
    }
    Some(MinimapCorners {
        a: corners[0],
        b: corners[1],
    })
}

pub fn parse_worldspawn_north_yaw(text: &str) -> Option<f32> {
    parse_entities(text)
        .find(|e| e.classname == Some("worldspawn"))
        .and_then(|e| e.north_yaw)
}

pub fn script_model_placements_from_entity_text(text: &str) -> Vec<ScriptModelPlacement> {
    let entities = parse_entities(text).collect::<Vec<_>>();
    let mut out = Vec::new();
    for (source_ordinal, entity) in entities.iter().enumerate() {
        if entity.classname.as_deref() != Some("script_model") {
            continue;
        }
        let Some(model) = entity
            .model
            .filter(|m| !m.is_empty() && !m.starts_with('*'))
        else {
            continue;
        };
        let Some(origin) = entity.origin else {
            continue;
        };
        let Ok(source_ordinal) = u32::try_from(source_ordinal) else {
            continue;
        };
        let target = entity.target.unwrap_or("");
        let linked = entities
            .iter()
            .enumerate()
            .filter_map(|(ordinal, candidate)| {
                (candidate.classname == Some("script_brushmodel")
                    && !target.is_empty()
                    && candidate.targetname == Some(target))
                .then_some((ordinal, candidate))
            })
            .filter_map(|(ordinal, candidate)| {
                let handle = candidate.model?.strip_prefix('*')?.parse().ok()?;
                Some(ScriptBrushModelPlacement {
                    source_ordinal: u32::try_from(ordinal).ok()?,
                    cmodel_handle: handle,
                    origin: candidate.origin?,
                    angles: candidate.angles.unwrap_or([0.0; 3]),
                    targetname: target.to_owned(),
                    gameobject: candidate.gameobject.unwrap_or("").to_owned(),
                    script_exploder: effective_script_exploder(
                        candidate.script_prefab_exploder,
                        candidate.script_exploder,
                    ),
                    script_accumulate: candidate.script_accumulate,
                    script_threshold: candidate.script_threshold,
                    script_destructable_area: candidate
                        .script_destructable_area
                        .unwrap_or("")
                        .to_owned(),
                    script_fxid: candidate.script_fxid.unwrap_or("").to_owned(),
                })
            })
            .collect::<Vec<_>>();
        let brush_link = match linked.len() {
            0 => ScriptBrushModelLink::None,
            1 => ScriptBrushModelLink::Linked(linked.into_iter().next().unwrap()),
            matches => ScriptBrushModelLink::Ambiguous {
                target: target.to_owned(),
                matches,
            },
        };
        out.push(ScriptModelPlacement {
            id: ScriptModelId::from_source_ordinal(source_ordinal),
            model: model.to_owned(),
            origin,
            angles: entity.angles.unwrap_or([0.0; 3]),
            lighting_origin: entity.lt_origin,
            gameobject: entity.gameobject.unwrap_or("").to_owned(),
            targetname: entity.targetname.unwrap_or("").to_owned(),
            script_noteworthy: entity.script_noteworthy.unwrap_or("").to_owned(),
            destructible_type: entity.destructible_type.unwrap_or("").to_owned(),
            destructible_def: entity.destructible_def.unwrap_or("").to_owned(),
            script_exploder: effective_script_exploder(
                entity.script_prefab_exploder,
                entity.script_exploder,
            ),
            target: target.to_owned(),
            brush_link,
            script_accumulate: entity.script_accumulate,
            script_threshold: entity.script_threshold,
            script_destructable_area: entity.script_destructable_area.unwrap_or("").to_owned(),
            script_fxid: entity.script_fxid.unwrap_or("").to_owned(),
        });
    }
    out
}

pub fn parse_script_brush_model_placements(text: &str) -> Vec<ScriptBrushModelPlacement> {
    parse_entities(text)
        .enumerate()
        .filter_map(|(ordinal, entity)| {
            if entity.classname != Some("script_brushmodel") {
                return None;
            }
            let handle = entity.model?.strip_prefix('*')?.parse().ok()?;
            if handle == 0 {
                return None;
            }
            Some(ScriptBrushModelPlacement {
                source_ordinal: u32::try_from(ordinal).ok()?,
                cmodel_handle: handle,
                origin: entity.origin?,
                angles: entity.angles.unwrap_or([0.0; 3]),
                targetname: entity.targetname.unwrap_or("").to_owned(),
                gameobject: entity.gameobject.unwrap_or("").to_owned(),
                script_exploder: effective_script_exploder(
                    entity.script_prefab_exploder,
                    entity.script_exploder,
                ),
                script_accumulate: entity.script_accumulate,
                script_threshold: entity.script_threshold,
                script_destructable_area: entity.script_destructable_area.unwrap_or("").to_owned(),
                script_fxid: entity.script_fxid.unwrap_or("").to_owned(),
            })
        })
        .collect()
}

struct RawEntity<'a> {
    classname: Option<&'a str>,
    origin: Option<[f32; 3]>,
    angles: Option<[f32; 3]>,
    model: Option<&'a str>,
    lt_origin: Option<[f32; 3]>,
    gameobject: Option<&'a str>,
    targetname: Option<&'a str>,
    script_noteworthy: Option<&'a str>,
    destructible_type: Option<&'a str>,
    destructible_def: Option<&'a str>,
    script_exploder: Option<&'a str>,
    script_prefab_exploder: Option<&'a str>,
    target: Option<&'a str>,
    north_yaw: Option<f32>,
    radius: Option<&'a str>,
    height: Option<&'a str>,
    script_label: Option<&'a str>,
    script_linkname: Option<&'a str>,
    script_linkto: Option<&'a str>,
    script_accumulate: Option<i32>,
    script_threshold: Option<i32>,
    script_destructable_area: Option<&'a str>,
    script_fxid: Option<&'a str>,
    script_int: Option<i32>,
}

/// A multiplayer map's piece that only its co-op mission has. CoD Online plays
/// both on one map and takes these away for a match; left in, they stand
/// about as walls nobody sees.
fn mission_only(entity: &str) -> bool {
    entity.lines().filter_map(quoted_pair).any(|(key, value)| {
        (key == "script_specialops" && value.trim() == "1") || key == "script_specialopsname"
    })
}

fn parse_entities(text: &str) -> impl Iterator<Item = RawEntity<'_>> + '_ {
    let multiplayer = text.contains("\"mp_dm_spawn\"");
    let entities = text.split('}').filter(move |entity| !(multiplayer && mission_only(entity)));
    entities.filter_map(|entity| {
        let mut classname = None;
        let mut origin = None;
        let mut angles = None;
        let mut model = None;
        let mut lt_origin = None;
        let mut gameobject = None;
        let mut targetname = None;
        let mut script_noteworthy = None;
        let mut destructible_type = None;
        let mut destructible_def = None;
        let mut script_exploder = None;
        let mut script_prefab_exploder = None;
        let mut target = None;
        let mut north_yaw = None;
        let mut radius = None;
        let mut height = None;
        let mut script_label = None;
        let mut script_linkname = None;
        let mut script_linkto = None;
        let mut script_accumulate = None;
        let mut script_threshold = None;
        let mut script_destructable_area = None;
        let mut script_fxid = None;
        let mut script_int = None;
        let mut saw_key = false;
        for line in entity.lines() {
            let Some((key, value)) = entity_pair(line) else {
                continue;
            };
            saw_key = true;
            match key {
                EntityKey::Classname => classname = Some(value),
                EntityKey::Origin => origin = parse_vec3(value),
                EntityKey::Angles => angles = parse_vec3(value),
                EntityKey::Model => model = Some(value),
                EntityKey::LtOrigin => lt_origin = parse_vec3(value),
                EntityKey::Gameobject => gameobject = Some(value),
                EntityKey::Targetname => targetname = Some(value),
                EntityKey::ScriptNoteworthy => script_noteworthy = Some(value),
                EntityKey::DestructibleType => destructible_type = Some(value),
                EntityKey::DestructibleDef => destructible_def = Some(value),
                EntityKey::ScriptExploder => script_exploder = Some(value),
                EntityKey::ScriptPrefabExploder => script_prefab_exploder = Some(value),
                EntityKey::Target => target = Some(value),
                EntityKey::NorthYaw => north_yaw = value.trim().parse().ok(),
                EntityKey::Radius => radius = Some(value),
                EntityKey::Height => height = Some(value),
                EntityKey::ScriptLabel => script_label = Some(value),
                EntityKey::ScriptLinkname => script_linkname = Some(value),
                EntityKey::ScriptLinkto => script_linkto = Some(value),
                EntityKey::ScriptAccumulate => script_accumulate = parse_i32(value),
                EntityKey::ScriptThreshold => script_threshold = parse_i32(value),
                EntityKey::ScriptDestructableArea => script_destructable_area = Some(value),
                EntityKey::ScriptFxid => script_fxid = Some(value),
                EntityKey::ScriptInt => script_int = parse_i32(value),
                EntityKey::Other => {}
            }
        }
        saw_key.then_some(RawEntity {
            classname,
            origin,
            angles,
            model,
            lt_origin,
            gameobject,
            targetname,
            script_noteworthy,
            destructible_type,
            destructible_def,
            script_exploder,
            script_prefab_exploder,
            target,
            north_yaw,
            radius,
            height,
            script_label,
            script_linkname,
            script_linkto,
            script_accumulate,
            script_threshold,
            script_destructable_area,
            script_fxid,
            script_int,
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntityKey {
    Classname,
    Origin,
    Angles,
    Model,
    LtOrigin,
    Gameobject,
    Targetname,
    ScriptNoteworthy,
    DestructibleType,
    DestructibleDef,
    ScriptExploder,
    ScriptPrefabExploder,
    Target,

    NorthYaw,
    Radius,
    Height,
    ScriptLabel,
    ScriptLinkname,
    ScriptLinkto,
    ScriptAccumulate,
    ScriptThreshold,
    ScriptDestructableArea,
    ScriptFxid,
    ScriptInt,
    Other,
}

const IW5_KEY_CLASSNAME: &str = "1668";
const IW5_KEY_ORIGIN: &str = "1669";
const IW5_KEY_MODEL: &str = "1670";
const IW5_KEY_TARGET: &str = "1672";
const IW5_KEY_TARGETNAME: &str = "1673";
const IW5_KEY_ANGLES: &str = "1677";
const IW5_KEY_GAMEOBJECT: &str = "11848";
const IW5_KEY_DESTRUCTIBLE_TYPE: &str = "2369";
const IW5_KEY_LT_ORIGIN: &str = "2814";

fn entity_pair(line: &str) -> Option<(EntityKey, &str)> {
    if let Some((key, value)) = quoted_pair(line) {
        return Some((named_key(key), value));
    }
    numbered_pair(line)
}

fn named_key(key: &str) -> EntityKey {
    match key {
        "classname" => EntityKey::Classname,
        "origin" => EntityKey::Origin,
        "angles" => EntityKey::Angles,
        "model" => EntityKey::Model,
        "ltOrigin" => EntityKey::LtOrigin,
        "script_gameobjectname" => EntityKey::Gameobject,
        "targetname" => EntityKey::Targetname,
        "script_noteworthy" => EntityKey::ScriptNoteworthy,
        "destructible_type" => EntityKey::DestructibleType,
        "destructibledef" => EntityKey::DestructibleDef,
        "script_exploder" => EntityKey::ScriptExploder,
        "script_prefab_exploder" => EntityKey::ScriptPrefabExploder,
        "target" => EntityKey::Target,
        "northyaw" => EntityKey::NorthYaw,
        "radius" => EntityKey::Radius,
        "height" => EntityKey::Height,
        "script_label" => EntityKey::ScriptLabel,
        "script_linkname" => EntityKey::ScriptLinkname,
        "script_linkto" => EntityKey::ScriptLinkto,
        "script_accumulate" => EntityKey::ScriptAccumulate,
        "script_threshold" => EntityKey::ScriptThreshold,
        "script_destructable_area" => EntityKey::ScriptDestructableArea,
        "script_fxid" => EntityKey::ScriptFxid,
        "script_int" => EntityKey::ScriptInt,
        _ => EntityKey::Other,
    }
}

fn numbered_pair(line: &str) -> Option<(EntityKey, &str)> {
    let line = line.trim();
    let (key, rest) = line.split_once(' ')?;

    let key = match key {
        IW5_KEY_CLASSNAME => EntityKey::Classname,
        IW5_KEY_ORIGIN => EntityKey::Origin,
        IW5_KEY_ANGLES => EntityKey::Angles,
        IW5_KEY_MODEL => EntityKey::Model,
        IW5_KEY_TARGET => EntityKey::Target,
        IW5_KEY_TARGETNAME => EntityKey::Targetname,
        IW5_KEY_GAMEOBJECT => EntityKey::Gameobject,
        IW5_KEY_DESTRUCTIBLE_TYPE => EntityKey::DestructibleType,
        IW5_KEY_LT_ORIGIN => EntityKey::LtOrigin,
        "11996" => EntityKey::ScriptLabel,
        // worldspawn `northyaw` (mp_park's is 90: without it its minimap drew
        // a quarter turn off).
        "1780" => EntityKey::NorthYaw,
        "1782" => EntityKey::Radius,
        "1783" => EntityKey::Height,
        "2009" => EntityKey::ScriptExploder,
        "7864" => EntityKey::ScriptPrefabExploder,
        named => named_key(named),
    };
    let mut quotes = rest.match_indices('"').map(|(index, _)| index);
    let a = quotes.next()?;
    let b = quotes.next()?;
    Some((key, &rest[a + 1..b]))
}

fn quoted_pair(line: &str) -> Option<(&str, &str)> {
    let mut quotes = line.match_indices('"').map(|(index, _)| index);
    let a = quotes.next()?;
    let b = quotes.next()?;
    let c = quotes.next()?;
    let d = quotes.next()?;
    Some((&line[a + 1..b], &line[c + 1..d]))
}

fn effective_script_exploder(prefab: Option<&str>, exploder: Option<&str>) -> String {
    prefab.or(exploder).unwrap_or("").to_owned()
}

fn parse_vec3(value: &str) -> Option<[f32; 3]> {
    let mut values = value.split_whitespace().map(str::parse::<f32>);
    let result = [
        values.next()?.ok()?,
        values.next()?.ok()?,
        values.next()?.ok()?,
    ];
    (values.next().is_none() && result.iter().all(|value| value.is_finite())).then_some(result)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapTriggerHull {
    pub mid: [f32; 3],
    pub half: [f32; 3],
    pub slabs: Vec<([f32; 3], f32, f32)>,
}
fn capture_trigger_hulls(
    s: &ZoneStream<'_>,
    g: fastfile_iw4::MapEntsGeometry,
    index: usize,
) -> Option<Vec<MapTriggerHull>> {
    if index >= g.trigger_model_count {
        return None;
    }
    let model = g.trigger_models?.at(index * 8);
    let count = usize::from(s.u16_at(model, 4).ok()?);
    let first = usize::from(s.u16_at(model, 6).ok()?);
    if first.checked_add(count)? > g.trigger_hull_count || count == 0 {
        return None;
    }
    let mut out = Vec::new();
    for n in first..first + count {
        let hull = g.trigger_hulls?.at(n * 32);
        let mid = [
            s.f32_at(hull, 0).ok()?,
            s.f32_at(hull, 4).ok()?,
            s.f32_at(hull, 8).ok()?,
        ];
        let half = [
            s.f32_at(hull, 12).ok()?,
            s.f32_at(hull, 16).ok()?,
            s.f32_at(hull, 20).ok()?,
        ];
        let count = usize::from(s.u16_at(hull, 28).ok()?);
        let first = usize::from(s.u16_at(hull, 30).ok()?);
        if first.checked_add(count)? > g.trigger_slab_count {
            return None;
        }
        let mut slabs = Vec::new();
        for i in first..first + count {
            let slab = g.trigger_slabs?.at(i * 20);
            slabs.push((
                [
                    s.f32_at(slab, 0).ok()?,
                    s.f32_at(slab, 4).ok()?,
                    s.f32_at(slab, 8).ok()?,
                ],
                s.f32_at(slab, 12).ok()?,
                s.f32_at(slab, 16).ok()?,
            ));
        }
        out.push(MapTriggerHull { mid, half, slabs });
    }
    Some(out)
}

/// NX1 map triggers with their MapEnts volumes (`model "?N"`), whose
/// trigger arrays are laid out as IW4's.
pub fn nx1_map_use_triggers(
    s: &fastfile_nx1::ZoneStream<'_>,
    geometry: fastfile_nx1::ClipMapGeometry,
    text: &str,
) -> Vec<MapUseTrigger> {
    let mut triggers = parse_map_use_triggers(text);
    for trigger in &mut triggers {
        if let Some(index) = trigger.model.strip_prefix('?').and_then(|v| v.parse().ok()) {
            trigger.hulls = capture_nx1_trigger_hulls(s, geometry.triggers, index);
        }
    }
    triggers
}

fn capture_nx1_trigger_hulls(
    s: &fastfile_nx1::ZoneStream<'_>,
    g: fastfile_nx1::MapTriggerArrays,
    index: usize,
) -> Option<Vec<MapTriggerHull>> {
    if index >= g.model_count {
        return None;
    }
    let model = g.models?.at(index * 8);
    let count = usize::from(s.u16_at(model, 4).ok()?);
    let first = usize::from(s.u16_at(model, 6).ok()?);
    if first.checked_add(count)? > g.hull_count || count == 0 {
        return None;
    }
    let mut out = Vec::new();
    for n in first..first + count {
        let hull = g.hulls?.at(n * 32);
        let vec3 = |at: usize| -> Option<[f32; 3]> {
            Some([
                s.f32_at(hull, at).ok()?,
                s.f32_at(hull, at + 4).ok()?,
                s.f32_at(hull, at + 8).ok()?,
            ])
        };
        let (mid, half) = (vec3(0)?, vec3(12)?);
        let count = usize::from(s.u16_at(hull, 28).ok()?);
        let first = usize::from(s.u16_at(hull, 30).ok()?);
        if first.checked_add(count)? > g.slab_count {
            return None;
        }
        let mut slabs = Vec::new();
        for i in first..first + count {
            let slab = g.slabs?.at(i * 20);
            slabs.push((
                [
                    s.f32_at(slab, 0).ok()?,
                    s.f32_at(slab, 4).ok()?,
                    s.f32_at(slab, 8).ok()?,
                ],
                s.f32_at(slab, 12).ok()?,
                s.f32_at(slab, 16).ok()?,
            ));
        }
        out.push(MapTriggerHull { mid, half, slabs });
    }
    Some(out)
}

fn capture_iw5_trigger_hulls(
    s: &fastfile_iw5::ZoneStream<'_>,
    g: fastfile_iw5::MapEntsGeometry,
    index: usize,
) -> Option<Vec<MapTriggerHull>> {
    if index >= g.trigger_model_count {
        return None;
    }
    let model = g.trigger_models?.at(index * 8);
    let count = usize::from(s.u16_at(model, 4).ok()?);
    let first = usize::from(s.u16_at(model, 6).ok()?);
    if first.checked_add(count)? > g.trigger_hull_count || count == 0 {
        return None;
    }
    let mut out = Vec::new();
    for n in first..first + count {
        let hull = g.trigger_hulls?.at(n * 32);
        let mid = [
            s.f32_at(hull, 0).ok()?,
            s.f32_at(hull, 4).ok()?,
            s.f32_at(hull, 8).ok()?,
        ];
        let half = [
            s.f32_at(hull, 12).ok()?,
            s.f32_at(hull, 16).ok()?,
            s.f32_at(hull, 20).ok()?,
        ];
        let count = usize::from(s.u16_at(hull, 28).ok()?);
        let first = usize::from(s.u16_at(hull, 30).ok()?);
        if first.checked_add(count)? > g.trigger_slab_count {
            return None;
        }
        let mut slabs = Vec::new();
        for i in first..first + count {
            let slab = g.trigger_slabs?.at(i * 20);
            slabs.push((
                [
                    s.f32_at(slab, 0).ok()?,
                    s.f32_at(slab, 4).ok()?,
                    s.f32_at(slab, 8).ok()?,
                ],
                s.f32_at(slab, 12).ok()?,
                s.f32_at(slab, 16).ok()?,
            ));
        }
        out.push(MapTriggerHull { mid, half, slabs });
    }
    Some(out)
}

pub fn capture_brush_trigger_hulls(triggers: &mut [MapUseTrigger], clip: &crate::ClipCollision) {
    for trigger in triggers {
        trigger.hulls = (|| {
            let index: usize = trigger.model.strip_prefix('*')?.parse().ok()?;
            let model = clip.cmodels.get(index)?;
            let first = model.first_brush as usize;
            let ids = clip
                .leafbrushes
                .get(first..first.checked_add(model.num_brushes as usize)?)?;
            ids.iter()
                .map(|&id| {
                    let brush = clip.brushes.get(id as usize)?;
                    let planes = &brush.planes;
                    if planes.len() < 6 {
                        return None;
                    }
                    let mins: [f32; 3] = std::array::from_fn(|i| -planes[i * 2 + 1][3]);
                    let maxs: [f32; 3] = std::array::from_fn(|i| planes[i * 2][3]);
                    let mid = std::array::from_fn(|i| (mins[i] + maxs[i]) * 0.5);
                    let half = std::array::from_fn(|i| (maxs[i] - mins[i]) * 0.5);
                    let slabs = planes[6..]
                        .iter()
                        .map(|p| {
                            let dir = [p[0], p[1], p[2]];
                            // The opposite slab face is outside the brush's axial bounds.
                            let lower = (0..3)
                                .map(|i| dir[i] * if dir[i] >= 0.0 { mins[i] } else { maxs[i] })
                                .sum::<f32>();
                            (dir, (lower + p[3]) * 0.5, (p[3] - lower) * 0.5)
                        })
                        .collect();
                    Some(MapTriggerHull { mid, half, slabs })
                })
                .collect()
        })();
    }
}

#[cfg(test)]
mod placeholder_spawn_tests {
    use super::*;

    fn at(classname: &str, x: f32) -> SpawnPoint {
        SpawnPoint {
            classname: classname.to_owned(),
            origin: [x, 0.0, 0.0],
            angles: [0.0; 3],
            script_linkto: String::new(),
            script_destructable_area: String::new(),
        }
    }

    #[test]
    fn a_player_in_a_hurt_trigger_is_not_a_spawn() {
        let volumes = vec![(
            [100.0, 0.0, 736.0],
            vec![MapTriggerHull {
                mid: [0.0, 500.0, -700.0],
                half: [50.0, 100.0, 100.0],
                slabs: vec![([1.0, 0.0, 0.0], 0.0, 10.0)],
            }],
        )];
        assert!(is_deadly(&volumes, [100.0, 500.0, 40.0]));
        // Clear of the box, and clear of its slab.
        assert!(!is_deadly(&volumes, [100.0, 0.0, 40.0]));
        assert!(!is_deadly(&volumes, [130.0, 500.0, 40.0]));
    }

    #[test]
    fn placeholders_take_the_maps_real_spawns() {
        let mut spawns = Vec::new();
        for i in 0..6 {
            spawns.push(at("mp_sd_spawn_attacker", -100.0 - i as f32));
            spawns.push(at("mp_sd_spawn_defender", 100.0 + i as f32));
        }
        // One sparse mode is the map's own choice.
        let mut sparse = spawns.clone();
        sparse.push(at("mp_dm_spawn", 9600.0));
        assert_eq!(fill_placeholder_spawns(sparse, &[], |_, _| None).len(), 13);

        for name in [
            "mp_dm_spawn",
            "mp_tdm_spawn",
            "mp_dom_spawn",
            "mp_tdm_spawn_allies_start",
            "mp_tdm_spawn_axis_start",
        ] {
            spawns.push(at(name, 9600.0));
        }
        let filled = fill_placeholder_spawns(spawns, &[], |_, _| None);
        assert!(filled.iter().all(|s| s.origin[0] < 9000.0));
        let count = |name: &str| filled.iter().filter(|s| s.classname == name).count();
        assert_eq!((count("mp_dm_spawn"), count("mp_sd_spawn_attacker")), (12, 6));
        let mut allies = filled.iter().filter(|s| s.classname == "mp_tdm_spawn_allies_start");
        assert!(allies.all(|s| s.origin[0] < 0.0));
    }
}

#[cfg(test)]
mod mission_only_tests {
    use super::*;

    const WALLS: &str = r#"{
"classname" "script_brushmodel"
"model" "*1"
"origin" "0 0 0"
"script_specialops" "1"
}
{
"classname" "script_brushmodel"
"model" "*2"
"origin" "0 0 0"
"script_specialops" "0"
}
"#;

    #[test]
    fn a_match_has_no_walls_of_the_co_op_mission() {
        let spawn = "{\n\"classname\" \"mp_dm_spawn\"\n\"origin\" \"0 0 0\"\n}\n";
        let count = |text: &str| parse_script_brush_model_placements(text).len();
        assert_eq!(count(&format!("{spawn}{WALLS}")), 1);
        // A mission's own level keeps them.
        assert_eq!(count(WALLS), 2);
    }
}

//! MW2's two Spec Ops snowmobile races (`so_snowrace1_cliffhanger`,
//! `so_snowrace2_cliffhanger`), ridden in SSX mode. Each is only entities on
//! top of Cliffhanger: the start, the places a crashed racer is put back,
//! the flag gates (the second race) and the finish line. They are read from
//! the player's own mission zone when the map loads; none ship with jmod.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use asset_world::ScriptModelPlacement;

use crate::session_load::PreparedMatch;

/// A place the race puts a fallen racer back at, passed on the way down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checkpoint {
    pub origin: [f32; 3],
    pub yaw: f32,
}

/// One race's course.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnowRace {
    /// The start, then every checkpoint in the order they are passed.
    pub checkpoints: Vec<Checkpoint>,
    /// The middle of the finish line, on the ground.
    pub finish: Option<[f32; 3]>,
    /// Points along the racing line in riding order (the flag gates, or
    /// where the race paces its two players), ending at the finish: what the
    /// test autopilot follows.
    pub line: Vec<[f32; 3]>,
    /// The gates' flags.
    pub flags: Vec<ScriptModelPlacement>,
}

/// How far under a stretch's lower end a racer has fallen off the course.
const LOST_BELOW: f32 = 1500.0;

impl SnowRace {
    /// The point the stretch after `checkpoint` leads to.
    fn next(&self, checkpoint: usize) -> Option<[f32; 3]> {
        self.checkpoints.get(checkpoint + 1).map(|c| c.origin).or(self.finish)
    }

    /// The checkpoint a racer at `at` has reached: the one after
    /// `checkpoint` once they are nearer the stretch past it.
    pub fn advance(&self, checkpoint: usize, at: [f32; 3]) -> usize {
        let stretch = |from: usize| {
            let a = self.checkpoints.get(from)?.origin;
            let b = self.next(from)?;
            let (along, to) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
            let length = (along[0] * along[0] + along[1] * along[1]).max(1.0);
            let t = ((to[0] * along[0] + to[1] * along[1]) / length).clamp(0.0, 1.0);
            // Not passed before its start is.
            let near = [a[0] + along[0] * t, a[1] + along[1] * t, 0.0];
            Some((flat(near, at), t))
        };
        match (stretch(checkpoint), stretch(checkpoint + 1)) {
            (Some((here, _)), Some((past, t))) if t > 0.0 && past <= here => checkpoint + 1,
            _ => checkpoint,
        }
    }

    /// Fallen off the course after `checkpoint` (into Cliffhanger's canyon,
    /// or off the mountainside).
    pub fn is_lost(&self, checkpoint: usize, at: [f32; 3]) -> bool {
        let Some(from) = self.checkpoints.get(checkpoint) else { return false };
        let low = self.next(checkpoint).map_or(from.origin[2], |to| to[2].min(from.origin[2]));
        at[2] < low - LOST_BELOW
    }

    /// Over the finish line, coming from the last checkpoint.
    pub fn is_finished(&self, checkpoint: usize, at: [f32; 3]) -> bool {
        let (Some(from), Some(line)) = (self.checkpoints.last(), self.finish) else { return false };
        let way = [line[0] - from.origin[0], line[1] - from.origin[1]];
        checkpoint + 1 == self.checkpoints.len()
            && !self.is_lost(checkpoint, at)
            && way[0] * (at[0] - line[0]) + way[1] * (at[1] - line[1]) >= 0.0
    }
}

/// `points` in riding order: from `start`, always the nearest next. The
/// zones list them in none.
fn in_order<T>(start: [f32; 3], mut points: Vec<T>, origin: impl Fn(&T) -> [f32; 3]) -> Vec<T> {
    let mut at = start;
    let mut out = Vec::new();
    while !points.is_empty() {
        let nearest = (0..points.len())
            .min_by(|&a, &b| flat(origin(&points[a]), at).total_cmp(&flat(origin(&points[b]), at)))
            .expect("not empty");
        let point = points.swap_remove(nearest);
        at = origin(&point);
        out.push(point);
    }
    out
}

fn vec3(text: &str) -> Option<[f32; 3]> {
    let v: Vec<f32> = text.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    v.try_into().ok()
}

/// The entities of a map's entity text, as their key/value pairs.
fn entities(text: &str) -> Vec<HashMap<&str, &str>> {
    let mut out = Vec::new();
    let mut entity = HashMap::new();
    for line in text.lines().map(str::trim) {
        match line {
            "{" => entity = HashMap::new(),
            "}" => out.push(std::mem::take(&mut entity)),
            _ => {
                let mut parts = line.split('"');
                if let (Some(_), Some(key), Some(_), Some(value)) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                {
                    entity.insert(key, value);
                }
            }
        }
    }
    out
}

/// The race an entity text lays out; `None` when it is no race.
pub fn parse(text: &str) -> Option<SnowRace> {
    let entities = entities(text);
    let origin = |e: &HashMap<&str, &str>| e.get("origin").and_then(|v| vec3(v));
    let point = |e: &HashMap<&str, &str>| {
        Some(Checkpoint {
            origin: origin(e)?,
            yaw: e.get("angles").and_then(|v| vec3(v)).map_or(0.0, |a| a[1]),
        })
    };
    let named = |name: &'static str| {
        entities.iter().filter(move |e| e.get("targetname") == Some(&name))
    };
    let start = entities
        .iter()
        .find(|e| e.get("classname").is_some_and(|c| c.starts_with("info_player_start")))
        .and_then(point)?;
    // Where each of a kind of trigger leads.
    let targets = |name: &'static str| {
        named(name)
            .filter_map(|trigger| {
                let target = trigger.get("target")?;
                entities.iter().find(|e| e.get("targetname") == Some(target)).and_then(point)
            })
            .collect::<Vec<Checkpoint>>()
    };
    let resets = targets("player_reset_trigger");
    if resets.is_empty() {
        return None;
    }
    let mut checkpoints = vec![start];
    checkpoints.extend(in_order(start.origin, resets, |c| c.origin));
    // The finish trigger's middle is high in the air; its smoke is on the snow.
    let ground = entities
        .iter()
        .find(|e| e.get("script_noteworthy") == Some(&"finish_line_smoke"))
        .and_then(origin);
    let finish = named("finishline")
        .find_map(origin)
        .map(|[x, y, z]| [x, y, ground.map_or(z, |ground| ground[2])]);
    let mut line: Vec<[f32; 3]> = named("flag_trigger").filter_map(origin).collect();
    if line.is_empty() {
        line = targets("speed_balance_trigger").iter().map(|c| c.origin).collect();
    }
    let mut line = in_order(start.origin, line, |p| *p);
    line.extend(finish);
    let flags = asset_world::script_model_placements_from_entity_text(text)
        .into_iter()
        .filter(|placement| is_race_flag(&placement.model))
        .collect();
    Some(SnowRace { checkpoints, finish, line, flags })
}

/// The gates' flag models, which only the races' own zones have.
pub(crate) fn is_race_flag(model: &str) -> bool {
    model.starts_with("prop_flag_snowrace")
}

/// Distance on the map, height aside.
fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The race of the map loaded last, if it is one.
static CURRENT: Mutex<Option<Arc<SnowRace>>> = Mutex::new(None);

pub fn set_current(race: Option<SnowRace>) {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = race.map(Arc::new);
}

pub fn current() -> Option<Arc<SnowRace>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The race in a Spec Ops mission's zone; `None` for the other missions.
pub fn load(zone_ff: &std::path::Path) -> Option<SnowRace> {
    if !zone_ff.file_stem()?.to_str()?.to_ascii_lowercase().starts_with("so_snowrace") {
        return None;
    }
    let image = crate::zone::open_zone_shared(zone_ff)
        .map_err(|error| diag::warn!(World, "snow race {}: {error}", zone_ff.display()))
        .ok()?;
    parse(asset_transport::mission_entity_text(&image.bytes)?)
}

/// A map's collision alone, for riding it without a window (tests).
pub fn map_collision(games: &crate::GamesRoot, key: &str) -> Result<crate::ClipCollision, String> {
    let found = crate::find_zone_file(games, key)?;
    let image = crate::zone::open_zone_shared(&found.path).map_err(|e| e.to_string())?;
    let loaded = crate::lane::lane(image.game).load_world(
        &found.path,
        &image,
        &crate::progress::LoadProgress::default(),
        Default::default(),
        Default::default(),
        &mut Default::default(),
    );
    loaded.collision.ok_or_else(|| "no collision".to_owned())
}

/// The flag models a race's load borrows from its own zone, as the prop
/// library names a model of a known zone (`iw4:<zone>/<model>`).
pub(crate) fn library_wants(zone_ff: &std::path::Path, race: &SnowRace) -> Vec<String> {
    let Some(zone) = zone_ff.file_stem().and_then(|stem| stem.to_str()) else { return Vec::new() };
    let mut names: Vec<String> = race
        .flags
        .iter()
        .map(|flag| format!("iw4:{}/{}", zone.to_ascii_lowercase(), flag.model))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Stands the race's flags on the loaded level.
pub(crate) fn place_flags(prepared: &mut PreparedMatch, race: &SnowRace) {
    /// Past the level's own entities, whose places number their models.
    const FIRST_ID: u32 = 1 << 20;
    let mut missing = 0;
    for flag in &race.flags {
        missing += usize::from(prepared.world.map_xmodel_scene_assets.get_name(&flag.model).is_none());
        let mut flag = flag.clone();
        flag.id = crate::ScriptModelId::from_source_ordinal(FIRST_ID + flag.id.source_ordinal());
        crate::nx1_map::place_script_model(&mut prepared.world, flag, "race flag not in its zone");
    }
    if !race.flags.is_empty() {
        diag::info!(World, "snow race: {} gate flags, {missing} without a model", race.flags.len());
    }
}

/// Whether the player has a race's zone and the level it runs on.
pub fn installed(key: &str) -> bool {
    crate::games_root_from_env().is_ok_and(|root| asset_transport::level_and_mission(&root, key).1.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_race_is_read_in_riding_order() {
        let text = r#"{
"classname" "worldspawn"
}
{
"targetname" "player_reset_trigger"
"target" "far"
"origin" "0 0 0"
}
{
"targetname" "player_reset_trigger"
"target" "near"
"origin" "0 0 0"
}
{
"targetname" "far"
"origin" "300 0 -30"
"angles" "0 45 0"
}
{
"targetname" "near"
"origin" "100 0 -10"
"angles" "0 10 0"
}
{
"classname" "info_player_start_so"
"origin" "0 0 5"
"angles" "0 184.3 0"
}
{
"targetname" "finishline"
"origin" "500 0 -50"
}
"#;
        let race = parse(text).expect("a race");
        let yaws: Vec<f32> = race.checkpoints.iter().map(|c| c.yaw).collect();
        assert_eq!(yaws, [184.3, 10.0, 45.0]);
        assert_eq!(race.finish, Some([500.0, 0.0, -50.0]));
        // Passing checkpoints, one stretch after another, never back.
        assert_eq!(race.advance(0, [50.0, 20.0, 0.0]), 0);
        assert_eq!(race.advance(0, [120.0, 20.0, 0.0]), 1);
        assert_eq!(race.advance(1, [50.0, 0.0, 0.0]), 1);
        assert_eq!(race.advance(2, [450.0, 0.0, 0.0]), 2);
        // Off the course only well under its lower end.
        assert!(!race.is_lost(2, [450.0, 0.0, -1000.0]));
        assert!(race.is_lost(2, [450.0, 0.0, -1600.0]));
        // The finish counts once the last checkpoint is behind.
        assert!(race.is_finished(2, [510.0, 90.0, -50.0]));
        assert!(!race.is_finished(1, [510.0, 0.0, -50.0]));
        assert!(!race.is_finished(2, [490.0, 0.0, -50.0]));
        assert_eq!(parse("{\n\"classname\" \"worldspawn\"\n}\n"), None);
    }
}

//! Time of day, weather, fog and colours over a match: the `env` command and
//! the N menu's WORLD tab. jmod's Environment panel, without the parts its
//! renderer adds (snow lying on the ground, a greyed sky).
//!
//! Maps keep their baked lighting, so night is a darker, bluer grade with
//! darker fog, not a moved sun. Rain, snow and ash are world-space particles
//! drawn on the overlay, hidden under roofs by a trace up from each spot.

use std::collections::HashMap;

use bevy::prelude::*;
use render_frontend::assemble::drawsurf::dof::GlowDvars;
use render_frontend::assemble::drawsurf::film_vision_view::FilmVisionView;
use render_frontend::assemble::drawsurf::fog::MapFrameFog;
use render_frontend::assemble::drawsurf::post_chain::HostGrade;
use render_frontend::prepare::scene::world::WorldScene;
use ui::UiLayer;

use crate::{ConsoleCommand, ConsoleLine, ConsoleSettings, ConsoleState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Weather {
    #[default]
    Clear,
    Rain,
    Storm,
    Snow,
    Blizzard,
    Fog,
    Ash,
}

impl Weather {
    pub(crate) const ALL: [Weather; 7] = [
        Weather::Clear,
        Weather::Rain,
        Weather::Storm,
        Weather::Snow,
        Weather::Blizzard,
        Weather::Fog,
        Weather::Ash,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Weather::Clear => "clear",
            Weather::Rain => "rain",
            Weather::Storm => "storm",
            Weather::Snow => "snow",
            Weather::Blizzard => "blizzard",
            Weather::Fog => "fog",
            Weather::Ash => "ash",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Weather::Clear => "Clear",
            Weather::Rain => "Rain",
            Weather::Storm => "Thunderstorm",
            Weather::Snow => "Snow",
            Weather::Blizzard => "Blizzard",
            Weather::Fog => "Thick Fog",
            Weather::Ash => "Falling Ash",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|w| w.name().eq_ignore_ascii_case(text))
    }

    fn falls(self) -> Option<Fall> {
        match self {
            Weather::Rain | Weather::Storm => Some(Fall::Rain),
            Weather::Snow | Weather::Blizzard => Some(Fall::Snow),
            Weather::Ash => Some(Fall::Ash),
            Weather::Clear | Weather::Fog => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fall {
    Rain,
    Snow,
    Ash,
}

/// What `env` sets. Off parts leave the map's own look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Environment {
    pub(crate) time_on: bool,
    /// Hours, 0..24.
    pub(crate) hour: f32,
    /// The clock runs on its own: one day every `cycle_minutes`.
    pub(crate) cycle: bool,
    pub(crate) cycle_minutes: f32,
    pub(crate) weather: Weather,
    /// 0..1.
    pub(crate) intensity: f32,
    /// -1..1, a push along the view's right on what falls.
    pub(crate) wind: f32,
    pub(crate) fog_on: bool,
    /// Distance (units) at which the fog is half way.
    pub(crate) fog_distance: f32,
    pub(crate) fog_start: f32,
    pub(crate) fog_opacity: f32,
    pub(crate) fog_color: [f32; 3],
    pub(crate) grade_on: bool,
    pub(crate) brightness: f32,
    pub(crate) contrast: f32,
    pub(crate) saturation: f32,
    pub(crate) tint: [f32; 3],
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            time_on: false,
            hour: 12.0,
            cycle: false,
            cycle_minutes: 10.0,
            weather: Weather::Clear,
            intensity: 0.6,
            wind: 0.2,
            fog_on: false,
            fog_distance: 2500.0,
            fog_start: 0.0,
            fog_opacity: 0.85,
            fog_color: [0.62, 0.66, 0.72],
            grade_on: false,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            tint: [1.0, 1.0, 1.0],
        }
    }
}

impl Environment {
    /// `key=value` lines, as saved under Settings/Environment/<map>.txt.
    fn to_text(&self) -> String {
        let c = |v: [f32; 3]| format!("{} {} {}", v[0], v[1], v[2]);
        format!(
            "time_on={}\nhour={}\ncycle={}\ncycle_minutes={}\nweather={}\nintensity={}\nwind={}\nfog_on={}\nfog_distance={}\nfog_start={}\nfog_opacity={}\nfog_color={}\ngrade_on={}\nbrightness={}\ncontrast={}\nsaturation={}\ntint={}\n",
            self.time_on,
            self.hour,
            self.cycle,
            self.cycle_minutes,
            self.weather.name(),
            self.intensity,
            self.wind,
            self.fog_on,
            self.fog_distance,
            self.fog_start,
            self.fog_opacity,
            c(self.fog_color),
            self.grade_on,
            self.brightness,
            self.contrast,
            self.saturation,
            c(self.tint),
        )
    }

    fn from_text(text: &str) -> Self {
        let mut env = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let b = || value == "true";
            let f = |fallback: f32| {
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .unwrap_or(fallback)
            };
            let c = |fallback: [f32; 3]| {
                let parts: Vec<f32> = value
                    .split_whitespace()
                    .filter_map(|p| p.parse().ok())
                    .collect();
                if parts.len() == 3 {
                    [parts[0], parts[1], parts[2]]
                } else {
                    fallback
                }
            };
            match key.trim() {
                "time_on" => env.time_on = b(),
                "hour" => env.hour = f(env.hour).rem_euclid(24.0),
                "cycle" => env.cycle = b(),
                "cycle_minutes" => env.cycle_minutes = f(env.cycle_minutes).clamp(1.0, 120.0),
                "weather" => env.weather = Weather::parse(value).unwrap_or_default(),
                "intensity" => env.intensity = f(env.intensity).clamp(0.0, 1.0),
                "wind" => env.wind = f(env.wind).clamp(-1.0, 1.0),
                "fog_on" => env.fog_on = b(),
                "fog_distance" => env.fog_distance = f(env.fog_distance).clamp(50.0, 50000.0),
                "fog_start" => env.fog_start = f(env.fog_start).clamp(0.0, 20000.0),
                "fog_opacity" => env.fog_opacity = f(env.fog_opacity).clamp(0.0, 1.0),
                "fog_color" => env.fog_color = c(env.fog_color),
                "grade_on" => env.grade_on = b(),
                "brightness" => env.brightness = f(env.brightness).clamp(-0.5, 0.5),
                "contrast" => env.contrast = f(env.contrast).clamp(0.3, 2.0),
                "saturation" => env.saturation = f(env.saturation).clamp(0.0, 2.0),
                "tint" => env.tint = c(env.tint),
                _ => {}
            }
        }
        env
    }
}

/// A colour grade at one hour of the day, as multipliers and offsets over the
/// map's own vision.
#[derive(Clone, Copy, Debug)]
struct Grade {
    brightness: f32,
    contrast: f32,
    desaturation: f32,
    light: [f32; 3],
    medium: [f32; 3],
    dark: [f32; 3],
    /// What the fog colour is multiplied by.
    fog: [f32; 3],
}

const NIGHT: Grade = Grade {
    brightness: -0.11,
    contrast: 1.12,
    desaturation: 0.35,
    light: [0.55, 0.66, 1.0],
    medium: [0.42, 0.52, 0.86],
    dark: [0.3, 0.38, 0.7],
    fog: [0.08, 0.1, 0.17],
};
const DAWN: Grade = Grade {
    brightness: -0.04,
    contrast: 1.04,
    desaturation: 0.1,
    light: [1.12, 0.92, 0.88],
    medium: [0.98, 0.84, 0.86],
    dark: [0.72, 0.64, 0.86],
    fog: [0.85, 0.7, 0.72],
};
const DAY: Grade = Grade {
    brightness: 0.0,
    contrast: 1.0,
    desaturation: 0.0,
    light: [1.0, 1.0, 1.0],
    medium: [1.0, 1.0, 1.0],
    dark: [1.0, 1.0, 1.0],
    fog: [1.0, 1.0, 1.0],
};
const DUSK: Grade = Grade {
    brightness: -0.05,
    contrast: 1.06,
    desaturation: 0.05,
    light: [1.32, 0.9, 0.6],
    medium: [1.12, 0.8, 0.66],
    dark: [0.7, 0.52, 0.62],
    fog: [1.05, 0.62, 0.42],
};

/// Keyframes over the day: (hour, grade).
const DAY_KEYS: [(f32, Grade); 8] = [
    (0.0, NIGHT),
    (4.5, NIGHT),
    (6.2, DAWN),
    (8.5, DAY),
    (16.5, DAY),
    (18.6, DUSK),
    (20.4, NIGHT),
    (24.0, NIGHT),
];

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] * b[i])
}

fn grade_at(hour: f32) -> Grade {
    let hour = hour.rem_euclid(24.0);
    for pair in DAY_KEYS.windows(2) {
        let ((h0, a), (h1, b)) = (pair[0], pair[1]);
        if hour <= h1 {
            let t = ((hour - h0) / (h1 - h0).max(1e-3)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let l = |x: f32, y: f32| x + (y - x) * t;
            return Grade {
                brightness: l(a.brightness, b.brightness),
                contrast: l(a.contrast, b.contrast),
                desaturation: l(a.desaturation, b.desaturation),
                light: lerp3(a.light, b.light, t),
                medium: lerp3(a.medium, b.medium, t),
                dark: lerp3(a.dark, b.dark, t),
                fog: lerp3(a.fog, b.fog, t),
            };
        }
    }
    NIGHT
}

pub(crate) fn hour_label(hour: f32) -> String {
    let total = (hour.rem_euclid(24.0) * 60.0).round() as u32 % (24 * 60);
    let (h, m) = (total / 60, total % 60);
    let (h12, half) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    format!("{h12}:{m:02} {half}")
}

fn parse_hour(text: &str) -> Option<f32> {
    Some(match text {
        "dawn" | "sunrise" => 6.3,
        "morning" => 9.0,
        "noon" | "day" => 12.0,
        "afternoon" => 15.5,
        "dusk" | "sunset" => 18.7,
        "night" => 21.5,
        "midnight" => 0.0,
        _ => {
            let h = text.parse::<f32>().ok().filter(|h| h.is_finite())?;
            h.rem_euclid(24.0)
        }
    })
}

const WEATHER_PARTICLES: usize = 700;
const WEATHER_RADIUS: f32 = 700.0;
const COVER_CELL: f32 = 96.0;

#[derive(Clone, Copy, Debug, Default)]
struct Particle {
    pos: Vec3,
    vel: Vec3,
    phase: f32,
    live: bool,
}

#[derive(Resource)]
pub(crate) struct WorldLook {
    pub(crate) env: Environment,
    /// The film vision and fog last put over the map's (`None`: none).
    film: Option<asset_world::FilmVision>,
    fog: Option<asset_world::ExpFog>,
    /// What the map or its scripts last asked for, to go back to.
    base_film: Option<asset_world::FilmVision>,
    base_fog: Option<MapFrameFog>,
    /// The map had no fog resource; this one is ours.
    inserted_fog: bool,
    particles: Vec<Particle>,
    /// Weather cells (x, y, camera height band) under a roof.
    covered: HashMap<(i32, i32, i32), bool>,
    rng: u64,
    flash: f32,
    next_flash: f32,
    map: Option<String>,
}

impl Default for WorldLook {
    fn default() -> Self {
        Self {
            env: Environment::default(),
            film: None,
            fog: None,
            base_film: None,
            base_fog: None,
            inserted_fog: false,
            particles: vec![Particle::default(); WEATHER_PARTICLES],
            covered: HashMap::new(),
            rng: 0x9e37_79b9_7f4a_7c15,
            flash: 0.0,
            next_flash: 8.0,
            map: None,
        }
    }
}

impl WorldLook {
    fn random(&mut self) -> f32 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// The look saved for a map, beside the settings.
fn env_path(identity: &frame::LaunchIdentity, map: &str) -> Option<std::path::PathBuf> {
    let safe: String = map
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let settings = crate::user_settings::settings_path(&identity.artifacts)?;
    Some(
        settings
            .parent()?
            .join("Environment")
            .join(format!("{safe}.txt")),
    )
}

fn save(world: &WorldLook, identity: Option<&frame::LaunchIdentity>) -> String {
    let (Some(identity), Some(map)) = (identity, &world.map) else {
        return "env save: no map".into();
    };
    let Some(path) = env_path(identity, map) else {
        return "env save: no settings folder".into();
    };
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, world.env.to_text()));
    match written {
        Ok(()) => format!("environment saved for {map}: loads with the map"),
        Err(e) => format!("env save: {}: {e}", path.display()),
    }
}

fn load(world: &mut WorldLook, identity: Option<&frame::LaunchIdentity>) -> String {
    let (Some(identity), Some(map)) = (identity, world.map.clone()) else {
        return "env load: no map".into();
    };
    match env_path(identity, &map).and_then(|path| std::fs::read_to_string(path).ok()) {
        Some(text) => {
            world.env = Environment::from_text(&text);
            format!("environment loaded for {map}")
        }
        None => format!("no saved environment for {map}"),
    }
}

fn command(env: &mut Environment, args: &[&str]) -> String {
    let num = |text: &str| text.parse::<f32>().ok().filter(|v| v.is_finite());
    match args {
        ["reset"] => {
            *env = Environment::default();
            "environment: back to the map's own".into()
        }
        ["time", "off"] => {
            (env.time_on, env.cycle) = (false, false);
            "time of day: the map's own".into()
        }
        ["time", hour] => match parse_hour(hour) {
            Some(h) => {
                env.time_on = true;
                env.hour = h;
                format!("time of day {}", hour_label(h))
            }
            None => "env time <0-24 | dawn | noon | dusk | night | midnight | off>".into(),
        },
        ["cycle", "off"] => {
            env.cycle = false;
            "day cycle off".into()
        }
        ["cycle", minutes] => match num(minutes) {
            Some(m) if m > 0.0 => {
                env.time_on = true;
                env.cycle = true;
                env.cycle_minutes = m.clamp(1.0, 120.0);
                format!("day cycle: one day every {} minutes", env.cycle_minutes)
            }
            _ => "env cycle <minutes | off>".into(),
        },
        ["weather", kind, rest @ ..] => match Weather::parse(kind) {
            Some(w) => {
                env.weather = w;
                if let Some(i) = rest.first().and_then(|v| num(v)) {
                    env.intensity = i.clamp(0.0, 1.0);
                }
                format!("weather {} ({:.0}%)", w.title(), env.intensity * 100.0)
            }
            None => "env weather <clear|rain|storm|snow|blizzard|fog|ash> [0..1]".into(),
        },
        ["fog", "off"] => {
            env.fog_on = false;
            "fog: the map's own".into()
        }
        ["fog", distance] => match num(distance) {
            Some(d) if d > 0.0 => {
                env.fog_on = true;
                env.fog_distance = d.clamp(50.0, 50000.0);
                format!("fog half way at {}", env.fog_distance)
            }
            _ => "env fog <distance | off>".into(),
        },
        [what @ ("intensity" | "wind" | "brightness" | "contrast" | "saturation"), value] => {
            let (slot, min, max, grade) = match *what {
                "intensity" => (&mut env.intensity, 0.0, 1.0, false),
                "wind" => (&mut env.wind, -1.0, 1.0, false),
                "brightness" => (&mut env.brightness, -0.5, 0.5, true),
                "contrast" => (&mut env.contrast, 0.3, 2.0, true),
                _ => (&mut env.saturation, 0.0, 2.0, true),
            };
            match num(value) {
                Some(v) => {
                    *slot = v.clamp(min, max);
                    let msg = format!("{what} {slot}");
                    env.grade_on |= grade;
                    msg
                }
                None => format!("env {what} <{min}..{max}>"),
            }
        }
        _ => "usage: env [reset|save|load|time ..|cycle ..|weather ..|intensity ..|wind ..|fog ..|brightness ..|contrast ..|saturation ..]".into(),
    }
}

pub(crate) fn route(
    mut events: MessageReader<ConsoleCommand>,
    mut world: ResMut<WorldLook>,
    mut menu: ResMut<crate::mod_menu::ModMenu>,
    identity: Option<Res<frame::LaunchIdentity>>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
) {
    for cmd in events.read().filter(|cmd| cmd.name == "env") {
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let msg = match args.as_slice() {
            [] | ["open" | "toggle"] => {
                menu.open_world();
                console.open = false;
                "environment: the WORLD tab".into()
            }
            ["close"] => {
                menu.open = false;
                "environment closed".into()
            }
            ["save"] => save(&world, identity.as_deref()),
            ["load"] => load(&mut world, identity.as_deref()),
            args => command(&mut world.env, args),
        };
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, settings.log_capacity);
    }
}

/// Puts the look over the film vision and the fog. The map and its scripts
/// change both as they please: what they ask for is noted as the look to
/// build on, and ours goes back over it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    mut commands: Commands,
    mut world: ResMut<WorldLook>,
    time: Res<Time>,
    scene: Res<WorldScene>,
    view: Res<render_frontend::prepare::scene::view_parms::PreparedSceneView>,
    clock: Res<net::FrameClock>,
    glow: Res<GlowDvars>,
    mut film: ResMut<FilmVisionView>,
    fog: Option<ResMut<MapFrameFog>>,
    mut host_grade: ResMut<HostGrade>,
    identity: Option<Res<frame::LaunchIdentity>>,
) {
    if !view.ready {
        return;
    }
    if world.map.is_none() {
        let map = identity
            .as_deref()
            .map(|id| id.zone.clone())
            .filter(|map| !map.is_empty());
        if map.is_some() {
            world.map = map;
            let msg = load(&mut world, identity.as_deref());
            diag::info!(Console, "{msg}");
        }
    }
    let world = &mut *world;
    let dt = time.delta_secs();
    if world.env.time_on && world.env.cycle {
        let per_hour = 24.0 / (world.env.cycle_minutes.max(1.0) * 60.0);
        world.env.hour = (world.env.hour + dt * per_hour).rem_euclid(24.0);
    }
    // Lightning: a double flicker every few seconds in a storm.
    if world.env.weather == Weather::Storm {
        world.next_flash -= dt;
        if world.next_flash <= 0.0 {
            world.flash = 1.0;
            let r = world.random();
            world.next_flash = 5.0 + r * 12.0 / world.env.intensity.max(0.2);
        }
        let r = world.random();
        if world.flash > 0.0 && world.flash < 0.55 && r < 0.04 {
            world.flash = 0.8;
        }
    }
    world.flash = (world.flash - dt * 3.5).max(0.0);

    let env = world.env;
    let now = clock.time();
    let shown = film.preset();
    if world.film.is_none() || shown != world.film {
        world.base_film = shown;
    }
    let target = film_target(&env, world.base_film.or(scene.film_vision), world.flash);
    if target != shown && (target.is_some() || world.film.is_some()) {
        let preset = target.or(world.base_film);
        // Shown at once, and whatever the player's glow setting: the look is
        // asked for.
        let on = target.is_some();
        film.select(
            scene.film_vision,
            preset,
            now,
            0,
            glow.allowed || on,
            glow.allowed_script_forced || on,
        );
    }
    world.film = target;
    // A game with colours of its own (Black Ops) takes the same look as a
    // grade over them.
    host_grade.set_if_neq(HostGrade(view_grade(&env, world.flash)));

    let shown = fog.as_deref().copied();
    if world.fog.is_none() || shown.map(|fog| fog.fog) != world.fog {
        world.base_fog = shown.filter(|_| !world.inserted_fog);
    }
    let target = fog_target(&env, world.base_fog.map(|fog| fog.fog));
    if target != world.fog || (target.is_some() && shown.map(|fog| fog.fog) != target) {
        match (fog, target) {
            (Some(mut fog), Some(target)) => *fog = MapFrameFog::new(target),
            (Some(mut fog), None) => match world.base_fog {
                Some(base) => *fog = base,
                None => {
                    commands.remove_resource::<MapFrameFog>();
                    world.inserted_fog = false;
                }
            },
            (None, Some(target)) => {
                world.inserted_fog = true;
                commands.queue(move |ecs: &mut bevy::prelude::World| {
                    frame::scope::insert(ecs, MapFrameFog::new(target), frame::MatchScope::Live);
                });
            }
            (None, None) => {}
        }
        world.fog = target;
    }
}

fn view_grade(env: &Environment, flash: f32) -> Option<game_api::post::ViewGrade> {
    film_target(env, None, flash).map(|film| game_api::post::ViewGrade {
        brightness: film.brightness,
        contrast: film.contrast,
        saturation: if env.grade_on && env.saturation > 1.0 {
            env.saturation * (1.0 - film.desaturation)
        } else {
            1.0 - film.desaturation
        },
        light_tint: film.light_tint,
        mid_tint: film.medium_tint,
        dark_tint: film.dark_tint,
    })
}

/// A match is over: the next map has its own look, or what was saved for it.
pub(crate) fn reset(mut world: ResMut<WorldLook>, mut host_grade: ResMut<HostGrade>) {
    host_grade.0 = None;
    *world = WorldLook::default();
}

fn film_target(
    env: &Environment,
    map: Option<asset_world::FilmVision>,
    flash: f32,
) -> Option<asset_world::FilmVision> {
    let weather_grade = env.weather != Weather::Clear;
    if !env.time_on && !env.grade_on && !weather_grade && flash <= 0.0 {
        return None;
    }
    let mut v = map.filter(|v| v.enable).unwrap_or(asset_world::FilmVision {
        enable: true,
        ..Default::default()
    });
    v.enable = true;
    if env.time_on {
        let g = grade_at(env.hour);
        v.brightness += g.brightness;
        v.contrast *= g.contrast;
        v.desaturation = (v.desaturation + g.desaturation).clamp(0.0, 1.0);
        v.light_tint = mul3(v.light_tint, g.light);
        v.medium_tint = mul3(v.medium_tint, g.medium);
        v.dark_tint = mul3(v.dark_tint, g.dark);
    }
    let i = env.intensity;
    let (bright, desat, tint) = match env.weather {
        Weather::Clear => (0.0, 0.0, [1.0, 1.0, 1.0]),
        Weather::Rain => (-0.03 * i, 0.22 * i, [0.97, 0.99, 1.03]),
        Weather::Storm => (-0.07 * i, 0.32 * i, [0.92, 0.96, 1.05]),
        Weather::Snow => (0.02 * i, 0.25 * i, [0.97, 1.0, 1.05]),
        Weather::Blizzard => (0.0, 0.4 * i, [0.95, 1.0, 1.07]),
        Weather::Fog => (0.0, 0.2 * i, [1.0, 1.0, 1.0]),
        Weather::Ash => (-0.04 * i, 0.3 * i, [1.06, 0.98, 0.9]),
    };
    v.brightness += bright + flash * 0.22;
    v.desaturation = (v.desaturation + desat).clamp(0.0, 1.0);
    v.light_tint = mul3(v.light_tint, tint);
    v.medium_tint = mul3(v.medium_tint, tint);
    if env.grade_on {
        v.brightness += env.brightness;
        v.contrast *= env.contrast;
        v.desaturation = (v.desaturation + (1.0 - env.saturation)).clamp(0.0, 1.0);
        v.light_tint = mul3(v.light_tint, env.tint);
        v.medium_tint = mul3(v.medium_tint, env.tint);
        v.dark_tint = mul3(v.dark_tint, env.tint);
    }
    Some(v)
}

fn fog_target(env: &Environment, base: Option<asset_world::ExpFog>) -> Option<asset_world::ExpFog> {
    let weather_fog: Option<(f32, [f32; 3])> = {
        let i = env.intensity;
        let near = |far: f32, close: f32| far + (close - far) * i;
        match env.weather {
            Weather::Clear => None,
            Weather::Rain => Some((near(9000.0, 3000.0), [0.55, 0.58, 0.63])),
            Weather::Storm => Some((near(5000.0, 1500.0), [0.35, 0.38, 0.44])),
            Weather::Snow => Some((near(7000.0, 2200.0), [0.8, 0.83, 0.88])),
            Weather::Blizzard => Some((near(3000.0, 900.0), [0.66, 0.69, 0.74])),
            Weather::Fog => Some((near(3000.0, 300.0), [0.7, 0.72, 0.74])),
            Weather::Ash => Some((near(4000.0, 1200.0), [0.42, 0.38, 0.34])),
        }
    };
    if !env.fog_on && !env.time_on && weather_fog.is_none() {
        return None;
    }
    let mut fog = base.unwrap_or(asset_world::ExpFog {
        start_dist: 0.0,
        halfway_dist: 30000.0,
        color_rgb: [0.62, 0.66, 0.72],
        max_opacity: 0.0,
        transition_time: 0.0,
        sun: None,
        volumetric: None,
    });
    fog.transition_time = 0.0;
    if let Some((distance, color)) = weather_fog {
        let had = fog.max_opacity > 0.01;
        fog.halfway_dist = if had {
            fog.halfway_dist.min(distance)
        } else {
            distance
        };
        fog.start_dist = fog.start_dist.min(distance * 0.1);
        fog.color_rgb = if had {
            lerp3(fog.color_rgb, color, env.intensity)
        } else {
            color
        };
        fog.max_opacity = fog.max_opacity.max(0.75 + 0.2 * env.intensity);
    }
    if env.fog_on {
        fog.halfway_dist = env.fog_distance;
        fog.start_dist = env.fog_start;
        fog.max_opacity = env.fog_opacity;
        fog.color_rgb = env.fog_color;
    }
    if env.time_on {
        let g = grade_at(env.hour);
        fog.color_rgb = mul3(fog.color_rgb, g.fog).map(|c| c.clamp(0.0, 1.0));
        if let Some(sun) = fog.sun.as_mut() {
            sun.color_rgb = mul3(sun.color_rgb, g.fog).map(|c| c.clamp(0.0, 1.0));
        }
        // Night closes in a little even without weather.
        let dark = 1.0 - (g.fog[0] + g.fog[1] + g.fog[2]) / 3.0;
        if dark > 0.3 && fog.max_opacity < 0.5 {
            fog.max_opacity = 0.5 * dark;
            fog.halfway_dist = fog.halfway_dist.min(9000.0);
        }
    }
    Some(fog)
}

#[derive(Component)]
pub(crate) struct WeatherDrop(usize);

#[derive(Component)]
pub(crate) struct LightningFlash;

pub(crate) fn spawn_weather_overlay(commands: &mut Commands) {
    commands
        .spawn((
            UiLayer::Overlay,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            GlobalZIndex(18300),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                LightningFlash,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.85, 0.9, 1.0, 0.0)),
                Visibility::Hidden,
            ));
            for i in 0..WEATHER_PARTICLES {
                root.spawn((
                    WeatherDrop(i),
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                    UiTransform::IDENTITY,
                    Visibility::Hidden,
                ));
            }
        });
}

/// Rain, snow and ash around the camera, and the storm's flash.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_weather(
    mut studio: ResMut<WorldLook>,
    time: Res<Time>,
    authority: Option<Res<net::AuthorityWorld>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    screen: Option<Res<frame::AppScreen>>,
    mut drops: Query<
        (
            &WeatherDrop,
            &mut Node,
            &mut UiTransform,
            &mut BackgroundColor,
            &mut Visibility,
        ),
        Without<LightningFlash>,
    >,
    mut flash: Query<(&mut BackgroundColor, &mut Visibility), With<LightningFlash>>,
) {
    let in_game = screen
        .as_deref()
        .is_some_and(|s| matches!(s, frame::AppScreen::InGame));
    let fall = studio
        .env
        .weather
        .falls()
        .filter(|_| in_game && studio.env.intensity > 0.0);
    let flash_alpha = if in_game { studio.flash * 0.28 } else { 0.0 };
    for (mut colour, mut vis) in &mut flash {
        if flash_alpha > 0.005 {
            colour.0 = Color::srgba(0.85, 0.9, 1.0, flash_alpha);
            *vis = Visibility::Inherited;
        } else if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
    }
    let (Some(fall), Ok(window), Ok(camera), Ok(Projection::Perspective(lens))) =
        (fall, windows.single(), cameras.single(), lenses.single())
    else {
        for (_, _, _, _, mut vis) in &mut drops {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
        for p in &mut studio.particles {
            p.live = false;
        }
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let env = studio.env;
    let most = if fall == Fall::Rain {
        420.0
    } else {
        WEATHER_PARTICLES as f32
    };
    let count = (most * (0.25 + 0.75 * env.intensity)) as usize;
    let eye = camera.translation;
    let (w, h) = (window.width().max(1.0), window.height().max(1.0));
    let tan_v = (lens.fov * 0.5).tan();
    let tan_h = tan_v
        * if lens.aspect_ratio > 1e-3 {
            lens.aspect_ratio
        } else {
            w / h
        };
    let (fwd, right, up) = (*camera.forward(), *camera.right(), *camera.up());
    let flat_right = Vec3::new(right.x, right.y, 0.0).normalize_or_zero();
    let wind = flat_right
        * env.wind
        * match fall {
            Fall::Rain => 260.0,
            Fall::Snow => 140.0,
            Fall::Ash => 60.0,
        }
        * if env.weather == Weather::Blizzard {
            2.5
        } else {
            1.0
        };
    let band = (eye.z / 256.0).floor() as i32;

    // Roof lookups: a few new cells a frame, from the host's world.
    let mut traces_left = 48usize;
    let studio: &mut WorldLook = &mut studio;
    let world = authority.as_deref().map(|a| &a.0);
    let mut is_open = |studio: &mut WorldLook, p: Vec3| -> bool {
        let Some(world) = world else { return true };
        let key = (
            (p.x / COVER_CELL).floor() as i32,
            (p.y / COVER_CELL).floor() as i32,
            band,
        );
        if let Some(&covered) = studio.covered.get(&key) {
            return !covered;
        }
        if traces_left == 0 {
            return false;
        }
        traces_left -= 1;
        let cx = (key.0 as f32 + 0.5) * COVER_CELL;
        let cy = (key.1 as f32 + 0.5) * COVER_CELL;
        let from = [cx, cy, eye.z + 24.0];
        let to = [cx, cy, eye.z + 6000.0];
        let trace = world.trace_world(from, to, [0.0; 3], [0.0; 3], sim::MASK_SHOT);
        // IW4 SURF_SKY: the sky brush is open air.
        let covered =
            trace.fraction < 1.0 && trace.surface_flags & 0x4 == 0 && trace.startsolid == 0;
        studio.covered.insert(key, covered);
        !covered
    };
    if studio.covered.len() > 20_000 {
        studio.covered.clear();
    }

    for i in 0..WEATHER_PARTICLES {
        let mut p = studio.particles[i];
        if i >= count {
            p.live = false;
            studio.particles[i] = p;
            continue;
        }
        // Rain falls fast through a tall, wide cylinder; snow and ash fall
        // slowly, so they keep to a short one close to the camera where
        // the flakes are big enough to see.
        let (radius_max, above, below) = match fall {
            Fall::Rain => (WEATHER_RADIUS, 450.0, 420.0),
            Fall::Snow | Fall::Ash => (360.0, 220.0, 160.0),
        };
        let horiz = Vec2::new(p.pos.x - eye.x, p.pos.y - eye.y).length();
        if !p.live
            || p.pos.z < eye.z - below
            || horiz > radius_max * 1.25
            || p.pos.z > eye.z + above * 2.0
        {
            // A new one, somewhere above and around the camera.
            let (a, r, z, s) = (
                studio.random(),
                studio.random(),
                studio.random(),
                studio.random(),
            );
            let angle = a * std::f32::consts::TAU;
            let radius = radius_max * r.sqrt();
            let fresh = !p.live;
            p.pos = Vec3::new(
                eye.x + angle.cos() * radius,
                eye.y + angle.sin() * radius,
                if fresh {
                    eye.z - below + z * (above + below)
                } else {
                    eye.z + above + z * 60.0
                },
            );
            let blizzard = if env.weather == Weather::Blizzard {
                1.8
            } else {
                1.0
            };
            p.vel = match fall {
                Fall::Rain => Vec3::new(0.0, 0.0, -(1000.0 + 300.0 * s)),
                Fall::Snow => Vec3::new(0.0, 0.0, -(70.0 + 50.0 * s) * blizzard),
                Fall::Ash => Vec3::new(0.0, 0.0, -(35.0 + 30.0 * s)),
            };
            p.phase = s * std::f32::consts::TAU;
            p.live = true;
        }
        p.phase += dt * if fall == Fall::Rain { 0.0 } else { 1.3 };
        let wobble = if fall == Fall::Rain {
            Vec3::ZERO
        } else {
            Vec3::new(p.phase.sin(), (p.phase * 0.7).cos(), 0.0) * 22.0
        };
        p.pos += (p.vel + wind + wobble) * dt;
        studio.particles[i] = p;
    }

    let rain_colour = Color::srgba(0.72, 0.78, 0.88, 0.28 + 0.2 * env.intensity);
    let snow_colour = Color::srgba(0.97, 0.98, 1.0, 0.92);
    let ash_colour = Color::srgba(0.45, 0.42, 0.4, 0.8);
    for (WeatherDrop(i), mut node, mut transform, mut colour, mut vis) in &mut drops {
        let p = studio.particles[*i];
        let hidden = |vis: &mut Visibility| {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        };
        if !p.live {
            hidden(&mut vis);
            continue;
        }
        let d = p.pos - eye;
        let depth = d.dot(fwd);
        if depth < 12.0 || !is_open(&mut *studio, p.pos) {
            hidden(&mut vis);
            continue;
        }
        let project = |q: Vec3| {
            let d = q - eye;
            let z = d.dot(fwd).max(4.0);
            Vec2::new(
                (d.dot(right) / (z * tan_h) + 1.0) * 0.5 * w,
                (1.0 - d.dot(up) / (z * tan_v)) * 0.5 * h,
            )
        };
        let a = project(p.pos);
        if a.x < -40.0 || a.y < -40.0 || a.x > w + 40.0 || a.y > h + 40.0 {
            hidden(&mut vis);
            continue;
        }
        match fall {
            Fall::Rain => {
                let b = project(p.pos - (p.vel + wind) * 0.028);
                let width = (90.0 / depth).clamp(0.8, 2.2);
                let length = a.distance(b).max(2.0);
                let mid = (a + b) * 0.5;
                node.left = px(mid.x - length * 0.5);
                node.top = px(mid.y - width * 0.5);
                node.width = px(length);
                node.height = px(width);
                transform.rotation = Rot2::radians((b - a).y.atan2((b - a).x));
                colour.0 = rain_colour;
            }
            Fall::Snow | Fall::Ash => {
                let size = (650.0 / depth).clamp(2.0, 14.0);
                node.left = px(a.x - size * 0.5);
                node.top = px(a.y - size * 0.5);
                node.width = px(size);
                node.height = px(size);
                node.border_radius = BorderRadius::MAX;
                transform.rotation = Rot2::IDENTITY;
                colour.0 = if fall == Fall::Snow {
                    snow_colour
                } else {
                    ash_colour
                };
            }
        }
        *vis = Visibility::Inherited;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_text_reads_back_the_same() {
        let mut env = Environment::default();
        for line in [
            "time night",
            "weather snow 0.9",
            "fog 700",
            "saturation 0.4",
        ] {
            command(&mut env, &line.split(' ').collect::<Vec<_>>());
        }
        assert!(env.time_on && env.fog_on && env.grade_on);
        assert_eq!(Environment::from_text(&env.to_text()), env);
    }

    #[test]
    fn nothing_set_leaves_the_map_alone() {
        let mut env = Environment::default();
        assert_eq!(film_target(&env, None, 0.0), None);
        assert_eq!(fog_target(&env, None), None);
        command(&mut env, &["time", "night"]);
        assert!(film_target(&env, None, 0.0).is_some());
        command(&mut env, &["reset"]);
        assert_eq!(film_target(&env, None, 0.0), None);
    }
}

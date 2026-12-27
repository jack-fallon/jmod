//! The Environment panel (time of day, weather, fog, colour grade) and photo
//! mode: egui windows over the match, opened from the spawn menu's SANDBOX tab
//! or the console (`env`, `photomode`).
//!
//! Time of day and weather work through what the renderer already has: the
//! film vision (colour grade) and the map's exponential fog. Maps keep their
//! baked lighting, so night is a darker, bluer grade with darker fog, not a
//! moved sun. Rain and snow are world-space particles drawn on the overlay
//! like the web line (`web_line.rs`), hidden under roofs by a trace up from
//! each spot.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use render_frontend::assemble::drawsurf::MapFrameFog;
use render_frontend::assemble::drawsurf::dof::GlowDvars;
use render_frontend::assemble::drawsurf::film_vision_view::FilmVisionView;
use render_frontend::prepare::scene::world::WorldScene;
use render_scene::SimCamera;
use ui::UiLayer;

use crate::{ConsoleCommand, ConsoleLine, ConsoleQueue, ConsoleRegistry, ConsoleSettings, ConsoleState};

static PHOTO_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Photo mode is up: the player shows in third person and the gun is hidden.
pub(crate) fn photo_active() -> bool {
    PHOTO_ACTIVE.load(Ordering::Relaxed)
}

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
    const ALL: [Weather; 7] = [
        Weather::Clear,
        Weather::Rain,
        Weather::Storm,
        Weather::Snow,
        Weather::Blizzard,
        Weather::Fog,
        Weather::Ash,
    ];

    fn name(self) -> &'static str {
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

    fn title(self) -> &'static str {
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
        Self::ALL.into_iter().find(|w| w.name().eq_ignore_ascii_case(text))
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

/// Everything the Environment panel sets. Off parts leave the map's own look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Environment {
    pub time_on: bool,
    /// Hours, 0..24.
    pub hour: f32,
    /// The clock runs on its own: one day every `cycle_minutes`.
    pub cycle: bool,
    pub cycle_minutes: f32,
    pub weather: Weather,
    /// 0..1.
    pub intensity: f32,
    /// -1..1, a push along the view's right when it rains or snows.
    pub wind: f32,
    /// 0..1: how deep the snow settles on the ground while it snows.
    pub ground_snow: f32,
    /// 0..1: the far sky greyed to a low cloud deck.
    pub overcast: f32,
    pub fog_on: bool,
    /// Distance (units) at which the fog is half way.
    pub fog_distance: f32,
    pub fog_start: f32,
    pub fog_opacity: f32,
    pub fog_color: [f32; 3],
    pub grade_on: bool,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub tint: [f32; 3],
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
            ground_snow: 1.0,
            overcast: 0.0,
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
    fn is_default_look(&self) -> bool {
        !self.time_on && !self.fog_on && !self.grade_on && self.weather == Weather::Clear && self.overcast <= 0.0
    }

    /// `key=value` lines, as saved under Settings/Environment/<map>.txt.
    fn to_text(&self) -> String {
        let c = |v: [f32; 3]| format!("{} {} {}", v[0], v[1], v[2]);
        format!(
            "time_on={}\nhour={}\ncycle={}\ncycle_minutes={}\nweather={}\nintensity={}\nwind={}\nground_snow={}\novercast={}\nfog_on={}\nfog_distance={}\nfog_start={}\nfog_opacity={}\nfog_color={}\ngrade_on={}\nbrightness={}\ncontrast={}\nsaturation={}\ntint={}\n",
            self.time_on,
            self.hour,
            self.cycle,
            self.cycle_minutes,
            self.weather.name(),
            self.intensity,
            self.wind,
            self.ground_snow,
            self.overcast,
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
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let b = || value == "true";
            let f = |fallback: f32| value.parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(fallback);
            let c = |fallback: [f32; 3]| {
                let parts: Vec<f32> = value.split_whitespace().filter_map(|p| p.parse().ok()).collect();
                if parts.len() == 3 { [parts[0], parts[1], parts[2]] } else { fallback }
            };
            match key.trim() {
                "time_on" => env.time_on = b(),
                "hour" => env.hour = f(env.hour).rem_euclid(24.0),
                "cycle" => env.cycle = b(),
                "cycle_minutes" => env.cycle_minutes = f(env.cycle_minutes).clamp(1.0, 120.0),
                "weather" => env.weather = Weather::parse(value).unwrap_or_default(),
                "intensity" => env.intensity = f(env.intensity).clamp(0.0, 1.0),
                "wind" => env.wind = f(env.wind).clamp(-1.0, 1.0),
                "ground_snow" => env.ground_snow = f(env.ground_snow).clamp(0.0, 1.0),
                "overcast" => env.overcast = f(env.overcast).clamp(0.0, 1.0),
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

fn hour_label(hour: f32) -> String {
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

/// Photo mode's own camera and settings.
#[derive(Clone, Debug)]
pub(crate) struct Photo {
    position: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    fov: f32,
    speed: f32,
    freeze: bool,
    timescale: f32,
    show_hud: bool,
    flying: bool,
    settle: u8,
    /// Frames left before the screenshot is queued (panels are hidden first).
    shot: u8,
    taken: u32,
    /// The next picture's file name (`photomode shot <name>`).
    shot_name: Option<String>,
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
pub(crate) struct Studio {
    pub(crate) env_open: bool,
    pub(crate) env: Environment,
    pub(crate) photo: Option<Photo>,
    /// The film target last handed to `FilmVisionView` (`None`: the map's).
    applied_film: Option<Option<assets::FilmVision>>,
    applied_fog: Option<Option<assets::ExpFog>>,
    /// The map's fog before the panel touched it.
    base_fog: Option<assets::ExpFog>,
    /// The panel put a fog resource on a map that had none.
    inserted_fog: bool,
    particles: Vec<Particle>,
    /// Weather cells (x, y, camera height band) under a roof.
    covered: HashMap<(i32, i32, i32), bool>,
    rng: u64,
    flash: f32,
    next_flash: f32,
    /// The snow lying now; `None` jumps straight to the target.
    ground_now: Option<f32>,
    map_key: Option<String>,
    status: String,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            env_open: false,
            env: Environment::default(),
            photo: None,
            applied_film: None,
            applied_fog: None,
            base_fog: None,
            inserted_fog: false,
            particles: vec![Particle::default(); WEATHER_PARTICLES],
            covered: HashMap::new(),
            rng: 0x9e37_79b9_7f4a_7c15,
            flash: 0.0,
            next_flash: 8.0,
            ground_now: Some(0.0),
            map_key: None,
            status: String::new(),
        }
    }
}

impl Studio {
    /// A panel is up that needs the mouse.
    pub(crate) fn wants_pointer(&self) -> bool {
        self.env_open || self.photo.as_ref().is_some_and(|p| !p.flying)
    }

    /// The player's own keys and mouse are held back.
    pub(crate) fn blocks_input(&self) -> bool {
        self.env_open || self.photo.is_some()
    }

    /// The photo camera holds the mouse while the right button flies it.
    pub(crate) fn photo_flying(&self) -> bool {
        self.photo.as_ref().is_some_and(|p| p.flying)
    }

    pub(crate) fn wants_egui(&self) -> bool {
        self.env_open || self.photo.as_ref().is_some_and(|p| p.shot == 0)
    }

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

fn env_path(map: &str) -> std::path::PathBuf {
    let safe: String = map.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    diag::home::settings().join("Environment").join(format!("{safe}.txt"))
}

pub(crate) fn register(registry: &mut ConsoleRegistry) {
    registry.register(crate::CommandSpec::new("env").usage(
        "env [open|close|reset|save|load|time <0-24|off>|cycle <minutes|off>|weather <clear|rain|storm|snow|blizzard|fog|ash> [intensity]|wind <-1..1>|ground <0..1>|overcast <0..1>|fog <distance|off>] — the Environment panel; `env save map` writes it into a Sandbox map's file as its default".to_owned(),
    ));
    registry.register(
        crate::CommandSpec::new("photomode")
            .usage("photomode [on|off|shot [name]|at <x> <y> <z> [yaw] [pitch]|freeze <0|1>|fov <deg>|roll <deg>] — free camera for screenshots (pitch: up is positive)".to_owned()),
    );
    registry.register(crate::CommandSpec::new("fov").usage("fov <65..120> — field of view, as in Options; saved".to_owned()));
    registry.register(crate::CommandSpec::new("timescale").usage("timescale <0..4> — the host's match speed (0 freezes)".to_owned()));
}

fn current_map(identity: Option<&frame::LaunchIdentity>) -> Option<String> {
    identity.map(|id| id.zone.clone()).filter(|m| !m.is_empty())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn route_studio_commands(
    mut events: MessageReader<ConsoleCommand>,
    mut studio: ResMut<Studio>,
    mut timescale: ResMut<net::HostTimeScale>,
    identity: Option<Res<frame::LaunchIdentity>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    mut console: ResMut<ConsoleState>,
    settings: Res<ConsoleSettings>,
    mut line: ResMut<ConsoleLine>,
    authority: Option<Res<net::AuthorityWorld>>,
    mut game: ResMut<frame::GameSettings>,
) {
    for cmd in events.read() {
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let msg = match cmd.name.as_str() {
            "env" => env_command(&mut studio, &args, identity.as_deref()),
            "photomode" => {
                let fov = horizontal_fov(&windows, &lenses);
                photo_command(&mut studio, &args, cameras.single().ok(), fov, authority.as_deref().map(|a| &a.0))
            }
            "fov" => {
                let (low, high) = (frame::GameSettings::FOV_MIN, frame::GameSettings::FOV_MAX);
                match args.first().and_then(|v| v.parse::<f32>().ok()) {
                    Some(v) if v.is_finite() => {
                        game.fov = v.clamp(low, high);
                        format!("fov {}", game.fov)
                    }
                    _ => format!("fov is {} — usage: fov <{low}..{high}>", game.fov),
                }
            }
            "timescale" => match args.first().and_then(|v| v.parse::<f32>().ok()) {
                Some(v) if v.is_finite() => {
                    timescale.0 = v.clamp(0.0, 4.0);
                    format!("timescale {}", timescale.0)
                }
                _ => format!("timescale is {} — usage: timescale <0..4>", timescale.0),
            },
            _ => continue,
        };
        diag::info!(Console, "{msg}");
        line.0 = msg.clone();
        console.echo(msg, settings.log_capacity);
    }
}

fn horizontal_fov(
    windows: &Query<&Window, With<bevy::window::PrimaryWindow>>,
    lenses: &Query<&Projection, With<render_scene::FpvLens>>,
) -> f32 {
    let aspect = windows.single().map_or(16.0 / 9.0, |w| (w.width() / w.height().max(1.0)).max(0.1));
    match lenses.single() {
        Ok(Projection::Perspective(p)) => (2.0 * ((p.fov * 0.5).tan() * aspect).atan()).to_degrees(),
        _ => 80.0,
    }
}

fn env_command(studio: &mut Studio, args: &[&str], identity: Option<&frame::LaunchIdentity>) -> String {
    let env = &mut studio.env;
    match args {
        [] | ["open"] | ["toggle"] => {
            studio.env_open = if args.first() == Some(&"open") { true } else { !studio.env_open };
            format!("environment panel {}", if studio.env_open { "open" } else { "closed" })
        }
        ["close"] => {
            studio.env_open = false;
            "environment panel closed".into()
        }
        ["reset"] => {
            *env = Environment::default();
            "environment: back to the map's own".into()
        }
        ["time", "off"] => {
            env.time_on = false;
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
        ["cycle", minutes] => match minutes.parse::<f32>() {
            Ok(m) if m.is_finite() && m > 0.0 => {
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
                if let Some(i) = rest.first().and_then(|v| v.parse::<f32>().ok()) {
                    env.intensity = i.clamp(0.0, 1.0);
                }
                format!("weather {} ({:.0}%)", w.title(), env.intensity * 100.0)
            }
            None => "env weather <clear|rain|storm|snow|blizzard|fog|ash> [0..1]".into(),
        },
        ["wind", v] => match v.parse::<f32>() {
            Ok(v) if v.is_finite() => {
                env.wind = v.clamp(-1.0, 1.0);
                format!("wind {}", env.wind)
            }
            _ => "env wind <-1..1>".into(),
        },
        ["ground", v] => match v.parse::<f32>() {
            Ok(v) if v.is_finite() => {
                env.ground_snow = v.clamp(0.0, 1.0);
                // Straight away, not built up over the next seconds.
                studio.ground_now = None;
                format!("snow on the ground {:.0}%", env.ground_snow * 100.0)
            }
            _ => "env ground <0..1>".into(),
        },
        ["overcast", v] => match v.parse::<f32>() {
            Ok(v) if v.is_finite() => {
                env.overcast = v.clamp(0.0, 1.0);
                format!("overcast sky {:.0}%", env.overcast * 100.0)
            }
            _ => "env overcast <0..1>".into(),
        },
        ["fog", "off"] => {
            env.fog_on = false;
            "fog: the map's own".into()
        }
        ["fog", d] => match d.parse::<f32>() {
            Ok(d) if d.is_finite() && d > 0.0 => {
                env.fog_on = true;
                env.fog_distance = d.clamp(50.0, 50000.0);
                format!("fog half way at {}", env.fog_distance)
            }
            _ => "env fog <distance | off>".into(),
        },
        ["save"] => match current_map(identity) {
            Some(map) => save_env(studio, &map),
            None => "env save: no map".into(),
        },
        ["save", "map"] => match current_map(identity) {
            Some(map) => save_env_to_map(studio, &map),
            None => "env save map: no map".into(),
        },
        ["load"] => match current_map(identity) {
            Some(map) => load_env(studio, &map),
            None => "env load: no map".into(),
        },
        _ => "usage: env [open|close|reset|save [map]|load|time ..|cycle ..|weather ..|wind ..|ground ..|overcast ..|fog ..]".into(),
    }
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

fn save_env(studio: &mut Studio, map: &str) -> String {
    let path = env_path(map);
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, studio.env.to_text()));
    match result {
        Ok(()) => format!("environment saved for {map}: loads with the map"),
        Err(e) => format!("env save: {}: {e}", path.display()),
    }
}

/// Writes the Environment into a Sandbox map's own file
/// (`settings.environment`), so it is the map's default for everyone who
/// plays it. Drops this machine's saved override, which would hide it.
fn save_env_to_map(studio: &mut Studio, zone: &str) -> String {
    let Some(name) = assets::sandbox::layout::sandbox_map_name(zone) else {
        return "env save map: only Sandbox maps have a map file".into();
    };
    let mut file = match assets::sandbox::layout::load(&name) {
        Ok(file) => file,
        Err(e) => return format!("env save map: {e}"),
    };
    file.settings.environment = studio
        .env
        .to_text()
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    match assets::sandbox::layout::save(&name, &file) {
        Ok(path) => {
            let _ = std::fs::remove_file(env_path(zone));
            format!("environment saved into {}: the map's default", path.display())
        }
        Err(e) => format!("env save map: {e}"),
    }
}

/// A Sandbox map's own Environment (`settings.environment` in its file).
fn map_own_environment(zone: &str) -> Option<Environment> {
    let name = assets::sandbox::layout::sandbox_map_name(zone)?;
    let map = assets::sandbox::layout::load(&name).ok()?;
    let pairs = &map.settings.environment;
    if pairs.is_empty() {
        return None;
    }
    let text: String = pairs.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    Some(Environment::from_text(&text))
}

fn load_env(studio: &mut Studio, map: &str) -> String {
    match std::fs::read_to_string(env_path(map)) {
        Ok(text) => {
            studio.env = Environment::from_text(&text);
            format!("environment loaded for {map}")
        }
        Err(_) => format!("no saved environment for {map}"),
    }
}

fn photo_command(
    studio: &mut Studio,
    args: &[&str],
    camera: Option<&Transform>,
    fov: f32,
    world: Option<&sim::SimWorld>,
) -> String {
    match args {
        [] | ["toggle"] => {
            if studio.photo.is_some() {
                studio.photo = None;
                "photo mode off".into()
            } else {
                enter_photo(studio, camera, fov, world)
            }
        }
        ["on"] => enter_photo(studio, camera, fov, world),
        ["off"] => {
            studio.photo = None;
            "photo mode off".into()
        }
        ["shot", name @ ..] if name.len() <= 1 => match studio.photo.as_mut() {
            Some(p) => {
                p.shot = 12;
                p.shot_name = name.first().map(|n| (*n).to_owned());
                "photo: taking a picture".into()
            }
            None => "photo mode is off".into(),
        },
        ["at", x, y, z, rest @ ..] if rest.len() <= 2 => {
            let num = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite());
            let (Some(x), Some(y), Some(z)) = (num(x), num(y), num(z)) else {
                return "photomode at <x> <y> <z> [yaw] [pitch]".into();
            };
            match studio.photo.as_mut() {
                Some(p) => {
                    p.position = Vec3::new(x, y, z);
                    if let Some(yaw) = rest.first().and_then(|v| num(v)) {
                        p.yaw = yaw.to_radians();
                    }
                    if let Some(pitch) = rest.get(1).and_then(|v| num(v)) {
                        p.pitch = pitch.clamp(-89.0, 89.0).to_radians();
                    }
                    format!("photo: camera at {x} {y} {z}")
                }
                None => "photo mode is off".into(),
            }
        }
        ["freeze", v] => match studio.photo.as_mut() {
            Some(p) => {
                p.freeze = matches!(*v, "1" | "on" | "true");
                format!("photo: time {}", if p.freeze { "frozen" } else { "running" })
            }
            None => "photo mode is off".into(),
        },
        ["fov", v] => match (studio.photo.as_mut(), v.parse::<f32>()) {
            (Some(p), Ok(v)) if v.is_finite() => {
                p.fov = v.clamp(5.0, 130.0);
                format!("photo: fov {}", p.fov)
            }
            _ => "photomode fov <5..130> (photo mode on)".into(),
        },
        ["roll", v] => match (studio.photo.as_mut(), v.parse::<f32>()) {
            (Some(p), Ok(v)) if v.is_finite() => {
                p.roll = v.clamp(-180.0, 180.0).to_radians();
                format!("photo: roll {v}")
            }
            _ => "photomode roll <deg> (photo mode on)".into(),
        },
        _ => "usage: photomode [on|off|shot [name]|at <x> <y> <z> [yaw] [pitch]|freeze <0|1>|fov <deg>|roll <deg>]".into(),
    }
}

fn enter_photo(studio: &mut Studio, camera: Option<&Transform>, fov: f32, world: Option<&sim::SimWorld>) -> String {
    let Some(t) = camera else {
        return "photo mode: no camera yet".into();
    };
    if studio.photo.is_some() {
        return "photo mode is already on".into();
    }
    let f = *t.forward();
    // A step back, so the player is in the picture, short of any wall.
    let want = t.translation - f * 60.0 + Vec3::Z * 12.0;
    let position = match world {
        Some(world) => {
            let trace = world.trace_world(
                t.translation.to_array(),
                want.to_array(),
                [-4.0; 3],
                [4.0; 3],
                sim::MASK_SHOT,
            );
            if trace.startsolid != 0 {
                t.translation
            } else {
                t.translation.lerp(want, (trace.fraction - 0.05).max(0.0))
            }
        }
        None => want,
    };
    studio.photo = Some(Photo {
        position,
        yaw: f.y.atan2(f.x),
        pitch: f.z.clamp(-1.0, 1.0).asin(),
        roll: 0.0,
        fov: fov.clamp(20.0, 120.0),
        speed: 220.0,
        freeze: true,
        timescale: 1.0,
        show_hud: false,
        flying: false,
        settle: 0,
        shot: 0,
        taken: 0,
        shot_name: None,
    });
    "photo mode on: hold right mouse to fly, wheel zooms, Z/C roll, F12 or Enter takes a picture".into()
}

/// Photo mode's camera, view and clock, every frame it is up; and the hand
/// back when it closes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_photo_mode(
    mut studio: ResMut<Studio>,
    real: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    console: Res<ConsoleState>,
    editor: Res<crate::map_editor::Editor>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut cameras: Query<&mut Transform, With<render_scene::FlyCamera>>,
    mut lenses: Query<&mut Projection, With<render_scene::FpvLens>>,
    (mut sim_cam, mut gate, mut ui_draw, mut timescale, screen): (
        ResMut<SimCamera>,
        ResMut<net::AuthorityInputGate>,
        ResMut<frame::UiDraw>,
        ResMut<net::HostTimeScale>,
        Option<Res<frame::AppScreen>>,
    ),
    mut queue: ResMut<ConsoleQueue>,
    mut was_on: Local<bool>,
) {
    let in_game = screen.as_deref().is_some_and(|s| matches!(s, frame::AppScreen::InGame));
    if studio.photo.is_some() && (!in_game || editor.active) {
        studio.photo = None;
    }
    let Some(mut photo) = studio.photo.clone() else {
        if std::mem::take(&mut *was_on) {
            PHOTO_ACTIVE.store(false, Ordering::Relaxed);
            sim_cam.enabled = true;
            sim_cam.freeze_fly = false;
            gate.local_cmds_enabled = true;
            ui_draw.0 = true;
            timescale.0 = 1.0;
        }
        return;
    };
    *was_on = true;
    PHOTO_ACTIVE.store(true, Ordering::Relaxed);
    sim_cam.enabled = false;
    sim_cam.freeze_fly = true;
    gate.local_cmds_enabled = false;
    ui_draw.0 = photo.show_hud && photo.shot == 0;
    timescale.0 = if photo.freeze { 0.0 } else { photo.timescale };

    let window = windows.single().ok();
    let focused = window.is_some_and(|w| w.focused);
    if !console.open && focused {
        if keys.just_pressed(KeyCode::Escape) {
            studio.photo = None;
            return;
        }
        if (keys.just_pressed(KeyCode::F12) || keys.just_pressed(KeyCode::Enter)) && photo.shot == 0 {
            photo.shot = 12;
        }
        if keys.just_pressed(KeyCode::KeyF) {
            photo.freeze = !photo.freeze;
        }
        if keys.just_pressed(KeyCode::KeyH) {
            photo.show_hud = !photo.show_hud;
        }
    }
    // Right mouse held flies, unless egui has the pointer.
    if !photo.flying && buttons.just_pressed(MouseButton::Right) && focused && !console.open {
        photo.flying = true;
        photo.settle = 3;
    }
    if !buttons.pressed(MouseButton::Right) || !focused {
        photo.flying = false;
    }
    let dt = real.delta_secs().min(0.1);
    let mut delta = motion.delta;
    if photo.settle > 0 {
        photo.settle -= 1;
        delta = Vec2::ZERO;
    }
    let wheel = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let fast = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if photo.flying {
        let sensitivity = 0.0025 * (photo.fov / 80.0);
        photo.yaw -= delta.x * sensitivity;
        photo.pitch = (photo.pitch - delta.y * sensitivity).clamp(-1.55, 1.55);
        if wheel != 0.0 {
            photo.fov = (photo.fov * 0.92f32.powf(wheel)).clamp(5.0, 130.0);
        }
        let forward = Vec3::new(photo.pitch.cos() * photo.yaw.cos(), photo.pitch.cos() * photo.yaw.sin(), photo.pitch.sin());
        let right = forward.cross(Vec3::Z).normalize_or_zero();
        let mut movement = Vec3::ZERO;
        let key = |k| keys.pressed(k);
        if key(KeyCode::KeyW) { movement += forward; }
        if key(KeyCode::KeyS) { movement -= forward; }
        if key(KeyCode::KeyD) { movement += right; }
        if key(KeyCode::KeyA) { movement -= right; }
        if key(KeyCode::KeyE) || key(KeyCode::Space) { movement += Vec3::Z; }
        if key(KeyCode::KeyQ) || key(KeyCode::ControlLeft) { movement -= Vec3::Z; }
        if movement != Vec3::ZERO {
            photo.position += movement.normalize() * photo.speed * if fast { 3.0 } else { 1.0 } * dt;
        }
    }
    if !console.open && focused {
        let roll_speed = 0.9 * dt;
        if keys.pressed(KeyCode::KeyZ) {
            photo.roll -= roll_speed;
        }
        if keys.pressed(KeyCode::KeyC) {
            photo.roll += roll_speed;
        }
        if keys.just_pressed(KeyCode::KeyX) {
            photo.roll = 0.0;
        }
    }

    let forward = Vec3::new(photo.pitch.cos() * photo.yaw.cos(), photo.pitch.cos() * photo.yaw.sin(), photo.pitch.sin());
    let mut transform = Transform::from_translation(photo.position).looking_to(forward, Vec3::Z);
    transform.rotate_local_z(photo.roll);
    for mut camera in &mut cameras {
        *camera = transform;
    }
    if let Some(window) = window {
        let aspect = (window.width() / window.height().max(1.0)).max(0.1);
        let vertical = 2.0 * ((photo.fov.to_radians() * 0.5).tan() / aspect).atan();
        for mut lens in &mut lenses {
            if let Projection::Perspective(p) = &mut *lens
                && (p.fov - vertical).abs() > 1e-4
            {
                p.fov = vertical;
            }
        }
    }
    // The picture: panels and HUD are gone for a few frames, then the
    // backbuffer is captured.
    if photo.shot > 0 {
        photo.shot -= 1;
        if photo.shot == 10 {
            photo.taken += 1;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let name = photo.shot_name.take().unwrap_or_else(|| format!("photo_{stamp}_{}", photo.taken));
            queue.push_line(&format!("screenshot {name} !"));
            studio.status = "picture saved in Screenshots".into();
        }
    }
    studio.photo = Some(photo);
}

/// Time of day, weather and the panel's fog and grade, onto the film vision
/// and the map fog. Only a change is handed on, so the map's own transitions
/// keep running while nothing moves.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_environment(
    mut commands: Commands,
    mut studio: ResMut<Studio>,
    time: Res<Time>,
    scene: Option<Res<WorldScene>>,
    clock: Option<Res<net::CgFrameClock>>,
    glow: Option<Res<GlowDvars>>,
    film: Option<ResMut<FilmVisionView>>,
    fog: Option<ResMut<MapFrameFog>>,
    identity: Option<Res<frame::LaunchIdentity>>,
    screen: Option<Res<frame::AppScreen>>,
) {
    // The class menu stands over the map too: its look (and snow) shows there.
    let in_game = screen.as_deref().is_some_and(|s| matches!(s, frame::AppScreen::InGame | frame::AppScreen::ClassSelect));
    let map = current_map(identity.as_deref()).filter(|_| in_game);
    if map != studio.map_key {
        // A new map: its own look again, or what was saved for it.
        studio.map_key = map.clone();
        studio.applied_film = None;
        studio.applied_fog = None;
        studio.base_fog = None;
        studio.inserted_fog = false;
        studio.covered.clear();
        if let Some(map) = &map {
            if env_path(map).exists() {
                let msg = load_env(&mut studio, map);
                diag::info!(Console, "{msg}");
            } else if let Some(env) = map_own_environment(map) {
                diag::info!(Console, "environment from the map file for {map}");
                studio.env = env;
            } else {
                studio.env = Environment::default();
            }
        }
    }
    if map.is_none() {
        return;
    }
    let dt = time.delta_secs();
    if studio.env.time_on && studio.env.cycle {
        let per_hour = 24.0 / (studio.env.cycle_minutes.max(1.0) * 60.0);
        studio.env.hour = (studio.env.hour + dt * per_hour).rem_euclid(24.0);
    }
    // Lightning: a double flicker every few seconds in a storm.
    if studio.env.weather == Weather::Storm {
        studio.next_flash -= dt;
        if studio.next_flash <= 0.0 {
            studio.flash = 1.0;
            let r = studio.random();
            studio.next_flash = 5.0 + r * 12.0 / studio.env.intensity.max(0.2);
        }
        let r = studio.random();
        if studio.flash > 0.0 && studio.flash < 0.55 && r < 0.04 {
            studio.flash = 0.8;
        }
    }
    studio.flash = (studio.flash - dt * 3.5).max(0.0);

    let env = studio.env;
    let Some(scene) = scene else { return };
    let now = clock.as_ref().map_or(0, |c| c.time());

    // Film vision.
    let target = film_target(&env, scene.film_vision, studio.flash);
    // The match intro hands the map's own vision back when the countdown
    // ends; put the Environment's look back over it.
    let replaced = target.is_some() && film.as_deref().is_some_and(|film| film.preset() != target);
    if (studio.applied_film != Some(target) || replaced)
        && let (Some(mut film), Some(glow)) = (film, glow.as_deref())
    {
        let duration = if target.is_none() { 400 } else { 0 };
        film.select(scene.film_vision, target, now, duration, glow.allowed, glow.allowed_script_forced);
        studio.applied_film = Some(target);
    }

    // Fog.
    let fog_target = match fog.as_deref() {
        Some(map_fog) => {
            if studio.base_fog.is_none() {
                studio.base_fog = Some(map_fog.fog);
            }
            fog_target(&env, studio.base_fog)
        }
        None => fog_target(&env, None),
    };
    if studio.applied_fog != Some(fog_target) {
        match (fog, fog_target) {
            (Some(mut map_fog), Some(target)) => {
                map_fog.set(target, now);
                studio.applied_fog = Some(Some(target));
            }
            (Some(mut map_fog), None) => {
                if std::mem::take(&mut studio.inserted_fog) {
                    commands.remove_resource::<MapFrameFog>();
                } else if let Some(base) = studio.base_fog {
                    map_fog.set(base, now);
                }
                studio.applied_fog = Some(None);
            }
            (None, Some(target)) => {
                // A map with no fog of its own: give it one, faded out.
                let clear = assets::ExpFog { max_opacity: 0.0, ..target };
                commands.insert_resource(MapFrameFog::new(clear));
                studio.inserted_fog = true;
                studio.base_fog = Some(clear);
            }
            (None, None) => studio.applied_fog = Some(None),
        }
    }
}

fn film_target(env: &Environment, map: Option<assets::FilmVision>, flash: f32) -> Option<assets::FilmVision> {
    let weather_grade = env.weather != Weather::Clear;
    if !env.time_on && !env.grade_on && !weather_grade && flash <= 0.0 {
        return None;
    }
    let mut v = map.filter(|v| v.enable).unwrap_or(assets::FilmVision { enable: true, ..Default::default() });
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

fn fog_target(env: &Environment, base: Option<assets::ExpFog>) -> Option<assets::ExpFog> {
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
    let mut fog = base.unwrap_or(assets::ExpFog {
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
        fog.halfway_dist = if had { fog.halfway_dist.min(distance) } else { distance };
        fog.start_dist = fog.start_dist.min(distance * 0.1);
        fog.color_rgb = if had { lerp3(fog.color_rgb, color, env.intensity) } else { color };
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
                    Node { position_type: PositionType::Absolute, ..default() },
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
    mut studio: ResMut<Studio>,
    time: Res<Time>,
    authority: Option<Res<net::AuthorityWorld>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cameras: Query<&Transform, With<render_scene::FlyCamera>>,
    lenses: Query<&Projection, With<render_scene::FpvLens>>,
    screen: Option<Res<frame::AppScreen>>,
    mut drops: Query<
        (&WeatherDrop, &mut Node, &mut UiTransform, &mut BackgroundColor, &mut Visibility),
        Without<LightningFlash>,
    >,
    mut flash: Query<(&mut BackgroundColor, &mut Visibility), With<LightningFlash>>,
) {
    // The class menu stands over the map too: its look (and snow) shows there.
    let in_game = screen.as_deref().is_some_and(|s| matches!(s, frame::AppScreen::InGame | frame::AppScreen::ClassSelect));
    let fall = studio.env.weather.falls().filter(|_| in_game && studio.env.intensity > 0.0);
    // Snow settles while it snows (a blizzard faster) and melts after.
    let settle = if fall == Some(Fall::Snow) {
        studio.env.ground_snow * (0.6 + 0.4 * studio.env.intensity)
    } else {
        0.0
    };
    let ground = match studio.ground_now {
        _ if !in_game => 0.0,
        None => settle,
        Some(now) => {
            let dt = time.delta_secs().min(0.1);
            let rate = if settle > now {
                if studio.env.weather == Weather::Blizzard { 0.15 } else { 0.07 }
            } else {
                0.1
            };
            if settle > now { (now + rate * dt).min(settle) } else { (now - rate * dt).max(settle) }
        }
    };
    // Out of a match it starts over: a map loads with its snow already down.
    studio.ground_now = in_game.then_some(ground);
    render_frame::ground_snow::set(ground);
    render_frame::overcast::set(if in_game { studio.env.overcast } else { 0.0 });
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
    let most = if fall == Fall::Rain { 420.0 } else { WEATHER_PARTICLES as f32 };
    let count = (most * (0.25 + 0.75 * env.intensity)) as usize;
    let eye = camera.translation;
    let (w, h) = (window.width().max(1.0), window.height().max(1.0));
    let tan_v = (lens.fov * 0.5).tan();
    let tan_h = tan_v * if lens.aspect_ratio > 1e-3 { lens.aspect_ratio } else { w / h };
    let (fwd, right, up) = (*camera.forward(), *camera.right(), *camera.up());
    let flat_right = Vec3::new(right.x, right.y, 0.0).normalize_or_zero();
    let wind = flat_right * env.wind * match fall {
        Fall::Rain => 260.0,
        Fall::Snow => 140.0,
        Fall::Ash => 60.0,
    } * if env.weather == Weather::Blizzard { 2.5 } else { 1.0 };
    let band = (eye.z / 256.0).floor() as i32;

    // Roof lookups: a few new cells a frame, from the host's world.
    let mut traces_left = 48usize;
    let studio: &mut Studio = &mut studio;
    let world = authority.as_deref().map(|a| &a.0);
    let mut is_open = |studio: &mut Studio, p: Vec3| -> bool {
        let Some(world) = world else { return true };
        let key = ((p.x / COVER_CELL).floor() as i32, (p.y / COVER_CELL).floor() as i32, band);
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
        let covered = trace.fraction < 1.0 && trace.surface_flags & 0x4 == 0 && trace.startsolid == 0;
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
        if !p.live || p.pos.z < eye.z - below || horiz > radius_max * 1.25 || p.pos.z > eye.z + above * 2.0 {
            // A new one, somewhere above and around the camera.
            let (a, r, z, s) = (studio.random(), studio.random(), studio.random(), studio.random());
            let angle = a * std::f32::consts::TAU;
            let radius = radius_max * r.sqrt();
            let fresh = !p.live;
            p.pos = Vec3::new(
                eye.x + angle.cos() * radius,
                eye.y + angle.sin() * radius,
                if fresh { eye.z - below + z * (above + below) } else { eye.z + above + z * 60.0 },
            );
            let blizzard = if env.weather == Weather::Blizzard { 1.8 } else { 1.0 };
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
            Vec2::new((d.dot(right) / (z * tan_h) + 1.0) * 0.5 * w, (1.0 - d.dot(up) / (z * tan_v)) * 0.5 * h)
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
                colour.0 = if fall == Fall::Snow { snow_colour } else { ash_colour };
            }
        }
        *vis = Visibility::Inherited;
    }
}

/// The Environment and Photo Mode windows.
pub(crate) fn studio_ui(
    mut contexts: EguiContexts,
    mut studio: ResMut<Studio>,
    identity: Option<Res<frame::LaunchIdentity>>,
    scene: Option<Res<WorldScene>>,
    mut queue: ResMut<ConsoleQueue>,
) -> Result {
    if !studio.wants_egui() {
        return Ok(());
    }
    let Ok(ctx) = contexts.ctx_mut() else { return Ok(()) };
    let ctx = ctx.clone();
    let map = current_map(identity.as_deref());
    if studio.env_open {
        let mut open = true;
        egui::Window::new("Environment")
            .open(&mut open)
            .default_pos([24.0, 80.0])
            .default_width(330.0)
            .resizable(false)
            .show(&ctx, |ui| environment_panel(ui, &mut studio, map.as_deref(), scene.as_deref(), &mut queue));
        if !open {
            studio.env_open = false;
        }
    }
    if studio.photo.as_ref().is_some_and(|p| p.shot == 0) {
        let mut open = true;
        egui::Window::new("Photo Mode")
            .open(&mut open)
            .default_pos([24.0, 80.0])
            .default_width(300.0)
            .resizable(false)
            .show(&ctx, |ui| photo_panel(ui, &mut studio, &mut queue));
        if !open {
            studio.photo = None;
        }
    }
    Ok(())
}

fn environment_panel(
    ui: &mut egui::Ui,
    studio: &mut Studio,
    map: Option<&str>,
    scene: Option<&WorldScene>,
    queue: &mut ConsoleQueue,
) {
    let env = &mut studio.env;
    ui.heading("Time of day");
    ui.checkbox(&mut env.time_on, "Set the time");
    ui.add_enabled_ui(env.time_on, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut env.hour, 0.0..=23.99).show_value(false));
            ui.label(hour_label(env.hour));
        });
        ui.horizontal(|ui| {
            for (label, hour) in [("Dawn", 6.3), ("Noon", 12.0), ("Sunset", 18.7), ("Night", 21.5), ("Midnight", 0.0)] {
                if ui.small_button(label).clicked() {
                    env.hour = hour;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut env.cycle, "Day cycle");
            ui.add_enabled(env.cycle, egui::Slider::new(&mut env.cycle_minutes, 1.0..=60.0).suffix(" min/day"));
        });
    });
    ui.separator();

    ui.heading("Weather");
    egui::ComboBox::from_id_salt("env_weather")
        .selected_text(env.weather.title())
        .show_ui(ui, |ui| {
            for w in Weather::ALL {
                ui.selectable_value(&mut env.weather, w, w.title());
            }
        });
    ui.add_enabled_ui(env.weather != Weather::Clear, |ui| {
        ui.add(egui::Slider::new(&mut env.intensity, 0.0..=1.0).text("Intensity"));
        ui.add(egui::Slider::new(&mut env.wind, -1.0..=1.0).text("Wind"));
    });
    ui.add_enabled_ui(matches!(env.weather, Weather::Snow | Weather::Blizzard), |ui| {
        ui.add(egui::Slider::new(&mut env.ground_snow, 0.0..=1.0).text("Snow on the ground"));
    });
    ui.add(egui::Slider::new(&mut env.overcast, 0.0..=1.0).text("Overcast sky"));
    ui.separator();

    ui.heading("Fog");
    ui.checkbox(&mut env.fog_on, "Set the fog");
    ui.add_enabled_ui(env.fog_on, |ui| {
        ui.add(egui::Slider::new(&mut env.fog_distance, 100.0..=30000.0).logarithmic(true).text("Half way at"));
        ui.add(egui::Slider::new(&mut env.fog_start, 0.0..=5000.0).text("Starts at"));
        ui.add(egui::Slider::new(&mut env.fog_opacity, 0.0..=1.0).text("Thickness"));
        ui.horizontal(|ui| {
            ui.label("Colour");
            ui.color_edit_button_rgb(&mut env.fog_color);
        });
    });
    ui.separator();

    ui.heading("Colour");
    ui.checkbox(&mut env.grade_on, "Adjust the colour");
    ui.add_enabled_ui(env.grade_on, |ui| {
        ui.add(egui::Slider::new(&mut env.brightness, -0.4..=0.4).text("Brightness"));
        ui.add(egui::Slider::new(&mut env.contrast, 0.5..=1.8).text("Contrast"));
        ui.add(egui::Slider::new(&mut env.saturation, 0.0..=1.6).text("Saturation"));
        ui.horizontal(|ui| {
            ui.label("Tint");
            ui.color_edit_button_rgb(&mut env.tint);
        });
    });
    if let Some(scene) = scene {
        let presets: Vec<&String> = scene.film_visions.iter().filter(|(_, v)| v.is_ok()).map(|(k, _)| k).collect();
        if !presets.is_empty() {
            egui::ComboBox::from_id_salt("env_vision")
                .selected_text("Vision preset…")
                .height(320.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, "Map default").clicked() {
                        queue.push_line("visionReset 0.5");
                    }
                    for key in presets {
                        let stem = key.trim_start_matches("vision/").trim_end_matches(".vision");
                        if ui.selectable_label(false, stem).clicked() {
                            queue.push_line(&format!("visionSetNaked {stem} 0.5"));
                        }
                    }
                });
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("Reset").clicked() {
            studio.env = Environment::default();
            studio.status = "back to the map's own look".into();
        }
        if let Some(map) = map {
            if ui.button("Save for this map").on_hover_text("Loads every time this map starts, on this computer").clicked() {
                studio.status = save_env(studio, map);
            }
            if assets::sandbox::layout::sandbox_map_name(map).is_some()
                && ui
                    .button("Save as the map's default")
                    .on_hover_text("Writes it into the map's file, so everyone who plays the map gets it")
                    .clicked()
            {
                studio.status = save_env_to_map(studio, map);
            }
            if env_path(map).exists() && ui.button("Forget").clicked() {
                let _ = std::fs::remove_file(env_path(map));
                studio.status = "saved environment removed".into();
            }
        }
        if ui.button("Photo Mode").clicked() {
            queue.push_line("photomode on");
        }
    });
    if studio.env.is_default_look() {
        ui.weak("Everything is the map's own.");
    }
    if !studio.status.is_empty() {
        ui.weak(studio.status.clone());
    }
    ui.weak("Nights and sunsets grade the colour and fog; the map's baked lighting stays.");
}

fn photo_panel(ui: &mut egui::Ui, studio: &mut Studio, queue: &mut ConsoleQueue) {
    let status = studio.status.clone();
    let Some(photo) = studio.photo.as_mut() else { return };
    ui.label("Hold right mouse: look and fly (WASD, Q/E down/up, Shift faster). Wheel while flying zooms.");
    ui.add(egui::Slider::new(&mut photo.fov, 5.0..=130.0).text("Field of view"));
    let mut roll = photo.roll.to_degrees();
    if ui.add(egui::Slider::new(&mut roll, -180.0..=180.0).text("Roll (Z / C)")).changed() {
        photo.roll = roll.to_radians();
    }
    ui.add(egui::Slider::new(&mut photo.speed, 40.0..=2000.0).logarithmic(true).text("Camera speed"));
    ui.checkbox(&mut photo.freeze, "Freeze time (F)");
    ui.add_enabled(!photo.freeze, egui::Slider::new(&mut photo.timescale, 0.05..=1.0).text("Time speed"));
    ui.checkbox(&mut photo.show_hud, "Show HUD (H)");
    ui.horizontal(|ui| {
        if ui.button("Take picture (F12)").clicked() {
            photo.shot = 12;
        }
        if ui.button("Environment…").clicked() {
            queue.push_line("env open");
        }
        if ui.button("Exit (Esc)").clicked() {
            queue.push_line("photomode off");
        }
    });
    if !status.is_empty() {
        ui.weak(status);
    }
}

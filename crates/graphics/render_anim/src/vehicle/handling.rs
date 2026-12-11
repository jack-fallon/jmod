//! A car's tuning: its mass, grip, engine, brakes and suspension, read when
//! the game runs from the player's own Vice City `data/handling.cfg` (never
//! shipped with jmod). Each MW2 car is matched to a Vice City one by name;
//! anything else, or no file, gets a plain car sized from its model.
//!
//! `JMOD_HANDLING_CFG` points at another file. The file is read again each
//! time a car is entered, so an edited line is felt on the next E.

use std::path::PathBuf;

/// MW2 model names (any part) and the handling.cfg line each drives like.
const MATCHES: [(&str, &str); 8] = [
    ("police", "POLICE"),
    ("taxi", "TAXI"),
    ("london_cab", "TAXI"),
    ("bus", "BUS"),
    ("humvee", "PATRIOT"),
    ("hummer", "PATRIOT"),
    ("suburban", "LANDSTAL"),
    ("coupe", "STALLION"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Front,
    Rear,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Petrol,
    Diesel,
    Electric,
}

/// One car's tuning, in handling.cfg's own units (kg, metres, km/h, m/s²,
/// degrees, multipliers).
#[derive(Clone, Debug)]
pub struct Handling {
    /// The handling.cfg name, or `plain` for the built-in car.
    pub id: String,
    pub mass: f32,
    /// Centre of mass offset: right, forward, up (metres).
    pub centre_of_mass: [f32; 3],
    pub traction: f32,
    /// The share of grip a sliding tyre keeps.
    pub traction_loss: f32,
    /// The share of grip at the front.
    pub traction_bias: f32,
    pub gears: u8,
    pub top_speed_kmh: f32,
    pub engine_accel: f32,
    pub drive: Drive,
    pub engine: Engine,
    pub brake_decel: f32,
    /// The share of braking at the front.
    pub brake_bias: f32,
    pub abs: bool,
    pub steering_lock: f32,
    pub suspension_force: f32,
    pub suspension_damping: f32,
    /// How far a wheel rises into the body and drops below it (metres; the
    /// lower one negative).
    pub suspension_upper: f32,
    pub suspension_lower: f32,
    /// The share of spring at the front.
    pub suspension_bias: f32,
    pub anti_dive: f32,
}

impl Handling {
    /// A plain car of this size (model bounds in metres: length, width,
    /// height): its own numbers, nothing from any file.
    pub fn plain(size: [f32; 3]) -> Self {
        let volume = size[0] * size[1] * size[2];
        // A 4.5 × 1.8 × 1.5 m car weighs about 1500 kg.
        let mass = (1500.0 * volume / 12.15).clamp(700.0, 9000.0);
        let heavy = ((mass - 1500.0) / 4000.0).clamp(0.0, 1.0);
        Self {
            id: "plain".into(),
            mass,
            centre_of_mass: [0.0; 3],
            traction: 0.9,
            traction_loss: 0.8,
            traction_bias: 0.5,
            gears: 5,
            top_speed_kmh: 165.0 - 55.0 * heavy,
            engine_accel: 21.0 - 10.0 * heavy,
            drive: Drive::Rear,
            engine: if heavy > 0.3 { Engine::Diesel } else { Engine::Petrol },
            brake_decel: 7.5 - 2.5 * heavy,
            brake_bias: 0.55,
            abs: false,
            steering_lock: 33.0,
            suspension_force: 1.6,
            suspension_damping: 0.1,
            suspension_upper: 0.25,
            suspension_lower: -0.15,
            suspension_bias: 0.5,
            anti_dive: 0.0,
        }
    }

    /// A snowmobile (jmod's own numbers): light and quick off the line, a
    /// track that pushes hard but skis that slide on snow (low grip, most of
    /// it at the back), a tight steering lock and long, soft suspension for
    /// jumps.
    pub fn snowmobile() -> Self {
        Self {
            id: "snowmobile".into(),
            mass: 320.0,
            centre_of_mass: [0.0, 0.0, -0.15],
            traction: 0.62,
            traction_loss: 0.7,
            traction_bias: 0.38,
            gears: 4,
            top_speed_kmh: 125.0,
            engine_accel: 30.0,
            drive: Drive::Rear,
            engine: Engine::Petrol,
            brake_decel: 6.0,
            brake_bias: 0.4,
            abs: false,
            steering_lock: 30.0,
            suspension_force: 1.2,
            suspension_damping: 0.09,
            suspension_upper: 0.35,
            suspension_lower: -0.25,
            suspension_bias: 0.45,
            anti_dive: 0.3,
        }
    }

    /// One handling.cfg car line: name, then 32 values (Vice City's order).
    fn parse(line: &str) -> Option<Self> {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 31 {
            return None;
        }
        let f = |i: usize| fields.get(i)?.parse::<f32>().ok();
        let letter = |i: usize| fields.get(i)?.chars().next().map(|c| c.to_ascii_uppercase());
        Some(Self {
            id: fields[0].to_owned(),
            mass: f(1)?,
            centre_of_mass: [f(5)?, f(6)?, f(7)?],
            traction: f(9)?,
            traction_loss: f(10)?,
            traction_bias: f(11)?,
            gears: f(12)? as u8,
            top_speed_kmh: f(13)?,
            engine_accel: f(14)?,
            drive: match letter(15)? {
                'F' => Drive::Front,
                'R' => Drive::Rear,
                _ => Drive::All,
            },
            engine: match letter(16)? {
                'D' => Engine::Diesel,
                'E' => Engine::Electric,
                _ => Engine::Petrol,
            },
            brake_decel: f(17)?,
            brake_bias: f(18)?,
            abs: f(19)? != 0.0,
            steering_lock: f(20)?,
            suspension_force: f(21)?,
            suspension_damping: f(22)?,
            suspension_upper: f(26)?,
            suspension_lower: f(27)?,
            suspension_bias: f(28)?,
            anti_dive: f(29)?,
        })
    }

    /// Kept in the ranges the physics was tuned over, so a typo in the file
    /// cannot launch the car.
    fn sane(mut self) -> Self {
        self.mass = self.mass.clamp(200.0, 50_000.0);
        self.centre_of_mass = self.centre_of_mass.map(|v| v.clamp(-3.0, 3.0));
        self.traction = self.traction.clamp(0.3, 2.5);
        self.traction_loss = self.traction_loss.clamp(0.2, 1.0);
        self.traction_bias = self.traction_bias.clamp(0.1, 0.9);
        self.gears = self.gears.clamp(1, 6);
        self.top_speed_kmh = self.top_speed_kmh.clamp(20.0, 400.0);
        self.engine_accel = self.engine_accel.clamp(1.0, 60.0);
        self.brake_decel = self.brake_decel.clamp(0.5, 20.0);
        self.brake_bias = self.brake_bias.clamp(0.1, 0.9);
        self.steering_lock = self.steering_lock.clamp(10.0, 50.0);
        self.suspension_force = self.suspension_force.clamp(0.4, 5.0);
        self.suspension_damping = self.suspension_damping.clamp(0.02, 0.4);
        self.suspension_upper = self.suspension_upper.clamp(0.05, 0.6);
        self.suspension_lower = self.suspension_lower.clamp(-0.6, -0.03);
        self.suspension_bias = self.suspension_bias.clamp(0.2, 0.8);
        self.anti_dive = self.anti_dive.clamp(0.0, 1.0);
        self
    }
}

/// Where handling.cfg is looked for.
pub fn cfg_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("JMOD_HANDLING_CFG") {
        return Some(PathBuf::from(path));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Documents/Games/Ports/ViceCity/data/handling.cfg"))
}

/// A snowmobile model (rides open: the driver is drawn on it).
pub fn is_snowmobile(model: &str) -> bool {
    model.to_ascii_lowercase().contains("snowmobile")
}

/// The handling.cfg name an MW2 model drives like, if any.
pub fn match_for(model: &str) -> Option<&'static str> {
    let model = model.to_ascii_lowercase();
    MATCHES.iter().find(|(part, _)| model.contains(part)).map(|&(_, id)| id)
}

/// The tuning for a car: `wanted` (a handling.cfg name, or the model's
/// match) from the file, else the plain car of this size. Also says why, for
/// the log.
pub fn for_car(model: &str, wanted: Option<&str>, size: [f32; 3]) -> (Handling, String) {
    if wanted.is_none() && is_snowmobile(model) {
        return (Handling::snowmobile(), format!("{model}: snowmobile"));
    }
    let Some(id) = wanted.or_else(|| match_for(model)) else {
        return (Handling::plain(size), format!("{model}: no Vice City match, plain car"));
    };
    let Some(path) = cfg_path() else {
        return (Handling::plain(size), "no HOME for handling.cfg, plain car".into());
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            return (
                Handling::plain(size),
                format!("{} unreadable ({error}), plain car", path.display()),
            );
        }
    };
    let found = text
        .lines()
        .map(str::trim)
        .filter(|line| line.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        .filter(|line| line.split_whitespace().next().is_some_and(|name| name.eq_ignore_ascii_case(id)))
        .find_map(Handling::parse);
    match found {
        Some(handling) => {
            let note = format!("{model} drives as {} from {}", handling.id, path.display());
            (handling.sane(), note)
        }
        None => (Handling::plain(size), format!("{id} not in {}, plain car", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_car_line() {
        // Made-up numbers in handling.cfg's layout.
        let line = "TESTCAR 1500.0 2.0 4.8 1.6 0.0 0.1 -0.1 70 0.9 0.8 0.52 4 170.0 24.0 R P 7.5 \
                    0.55 1 32.0 1.6 0.1 0.25 0.5 10000 0.28 -0.16 0.5 0.1 2 0 1";
        let h = Handling::parse(line).expect("parses");
        assert_eq!(h.id, "TESTCAR");
        assert_eq!(h.gears, 4);
        assert_eq!(h.drive, Drive::Rear);
        assert!(h.abs);
        assert_eq!(h.suspension_lower, -0.16);
        assert_eq!(h.anti_dive, 0.1);
    }

    #[test]
    fn matches_mw2_cars() {
        assert_eq!(match_for("vehicle_suburban_destructible_dull"), Some("LANDSTAL"));
        assert_eq!(match_for("vehicle_policecar_lapd_destructible"), Some("POLICE"));
        assert_eq!(match_for("vehicle_humvee_camo_static"), Some("PATRIOT"));
        assert_eq!(match_for("vehicle_mack_truck_cab"), None);
        let (h, _) = for_car("vehicle_snowmobile", None, [2.8, 1.2, 1.2]);
        assert_eq!(h.id, "snowmobile");
    }
}

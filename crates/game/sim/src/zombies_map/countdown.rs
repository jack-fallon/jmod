//! What Moon's big quest stands on: the four computers and their buttons, the
//! console behind its lids, the egg's way through the base, the tubes around
//! the pyramid, the terminal in the bridge, and the rockets.
//!
//! What the match would only make later is in the map's text already, under
//! `sq_made_` names (see `asset_world::map_entities`).

use super::{Entity, Motion, Piece, at, piece, text};

/// Where something is, and how it is turned.
pub type Lies = ([f32; 3], [f32; 3]);

/// What sends the egg on from where it lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    Knife,
    Blast,
    /// A grenade and nothing else.
    Grenade,
    /// A pistol, a submachine gun or a shotgun; or a blast.
    Light,
    /// Any other gun; or a blast.
    Heavy,
    WaveGun,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stone {
    pub at: [f32; 3],
    pub push: Option<Push>,
    /// Waits here for the door before it.
    pub door: bool,
    /// Waits here for the console.
    pub console: bool,
    pub bounces: bool,
}

/// A tube that takes in the souls of the dead near it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tube {
    pub foot: [f32; 3],
    pub reach: f32,
    pub high: f32,
    pub holds: i32,
    pub body: Piece,
    pub cap: Piece,
    /// Where it stands is as high as it gets.
    pub fill: Piece,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rocket {
    pub body: Piece,
    pub raised: [f32; 3],
    /// Then along here, with a speed at each.
    pub way: Vec<([f32; 3], f32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Countdown {
    /// The four computers, dark, and each in every colour.
    pub screens: Vec<Piece>,
    pub lit: Vec<Vec<Piece>>,
    pub buttons: Vec<[f32; 3]>,
    pub lids: Vec<Piece>,
    pub console: Vec<[f32; 3]>,
    /// The lids go by how near somebody is to this.
    pub console_middle: [f32; 3],
    /// What must be hacked for them, and the lamp of each.
    pub panels: Vec<([f32; 3], [f32; 3])>,
    pub cover: Piece,
    pub egg: Piece,
    pub way: Vec<Stone>,
    /// Where the egg is flung to in the end.
    pub flung: [f32; 3],
    /// The first one stands alone at first.
    pub tubes: Vec<Tube>,
    pub switch: Piece,
    pub sparks: [f32; 3],
    /// The pyramid's sides, and how each comes to lie.
    pub walls: Vec<(Piece, [f32; 3])>,
    pub sinks_to: [f32; 3],
    pub girl: Piece,
    pub girl_up: [f32; 3],
    pub plates: Vec<Piece>,
    /// Each one's way down, with the seconds each part takes.
    pub falls: Vec<Vec<(Lies, f32)>>,
    /// Where a hole brings them, where they are a round later, and where
    /// they belong.
    pub plates_at: [Vec<Lies>; 3],
    pub wire: Piece,
    pub wires: Vec<Lies>,
    pub device: Piece,
    pub device_last: Lies,
    pub keys: [f32; 3],
    pub terminal: Piece,
    /// Red, then green.
    pub terminal_lit: Vec<Piece>,
    pub rockets: Vec<Rocket>,
    pub reel: Piece,
    pub reels: Vec<Lies>,
    pub player: [f32; 3],
    /// As it was, and after.
    pub earths: Vec<Piece>,
}

impl Countdown {
    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        [
            &mut self.cover,
            &mut self.egg,
            &mut self.switch,
            &mut self.girl,
            &mut self.wire,
            &mut self.device,
            &mut self.terminal,
            &mut self.reel,
        ]
        .into_iter()
        .chain(&mut self.screens)
        .chain(self.lit.iter_mut().flatten())
        .chain(&mut self.lids)
        .chain(
            self.tubes
                .iter_mut()
                .flat_map(|t| [&mut t.body, &mut t.cap, &mut t.fill]),
        )
        .chain(self.walls.iter_mut().map(|w| &mut w.0))
        .chain(&mut self.plates)
        .chain(&mut self.terminal_lit)
        .chain(self.rockets.iter_mut().map(|r| &mut r.body))
        .chain(&mut self.earths)
    }
}

fn push(kinds: &str) -> Option<Push> {
    Some(match kinds {
        "" => return None,
        "zap" => Push::WaveGun,
        "MOD_MELEE" => Push::Knife,
        k if k.contains("PISTOL_BULLET") => Push::Light,
        k if k.contains("RIFLE_BULLET") => Push::Heavy,
        k if k.contains("MOD_GRENADE") => Push::Grenade,
        _ => Push::Blast,
    })
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Countdown> {
    let first = |name: &str| of(name).first().copied();
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let one = |name: &str| first(name).map(still);
    let all = |name: &str| -> Vec<Piece> { of(name).into_iter().map(still).collect() };
    let named = |name: &str| first(name).filter(|_| !name.is_empty());
    let aim = |e: &Entity<'a>| named(text(e, "target"));
    let lies = |e: &Entity<'a>| (at(e, "origin"), at(e, "angles"));
    let laid = |name: &str| -> Vec<Lies> { of(name).into_iter().map(lies).collect() };
    let number = |e: &Entity<'a>, key: &str| text(e, key).parse::<f32>().unwrap_or(0.0);
    // The one made where another stands.
    let made = |name: &str, spot: [f32; 3]| {
        of(name)
            .into_iter()
            .find(|e| at(e, "origin") == spot)
            .map(still)
    };
    let along = |start: &'a Entity<'a>| -> Vec<&'a Entity<'a>> {
        let mut out = vec![start];
        while let Some(e) = aim(out[out.len() - 1]).filter(|_| out.len() < 80) {
            out.push(e);
        }
        out
    };

    let mut buttons = of("sq_ss_button");
    buttons.sort_by_key(|e| number(e, "script_int") as i32);
    let screens: Vec<Piece> = buttons.iter().filter_map(|b| aim(b)).map(still).collect();
    let lit = screens
        .iter()
        .map(|screen| {
            ["red", "green", "blue", "yellow"]
                .iter()
                .filter_map(|c| made(&format!("sq_made_{c}"), screen.origin))
                .collect()
        })
        .collect();

    // One part of the way leads into the next.
    let mut way: Vec<Stone> = Vec::new();
    let mut part = first("vs_stage_1a");
    while let Some(start) = part.filter(|_| way.len() < 200) {
        part = None;
        for e in along(start) {
            let next = named(text(e, "script_parameters"));
            if next.is_some() {
                part = next;
                break;
            }
            way.push(Stone {
                at: at(e, "origin"),
                push: push(text(e, "script_string")),
                door: text(e, "script_waittill") == "sliding_door",
                console: text(e, "script_hidden") == "flag_wait_for_osc",
                bounces: !text(e, "script_sound").is_empty(),
            });
        }
    }

    let tube = |e: &'a Entity<'a>| {
        let cap = aim(e)?;
        let body = aim(cap)?;
        let fill = aim(body)?;
        Some(Tube {
            foot: at(e, "origin"),
            reach: number(e, "radius"),
            high: number(e, "height"),
            holds: number(body, "script_int") as i32,
            body: still(body),
            cap: made("sq_made_capacitor", at(cap, "origin"))?,
            fill: made("sq_made_fill", at(fill, "origin"))?,
        })
    };
    let girl = first("sq_sam")?;
    let last = first("sq_vg_final")?;
    let consoles = of("struct_osc_button");
    let quest = Countdown {
        buttons: buttons.iter().map(|b| at(b, "origin")).collect(),
        screens,
        lit,
        lids: consoles
            .iter()
            .filter_map(|c| made("sq_made_lid", at(aim(c)?, "origin")))
            .collect(),
        console: consoles.iter().map(|c| at(c, "origin")).collect(),
        console_middle: at(first("struct_rb_dist_check")?, "origin"),
        panels: of("struct_osc_st")
            .into_iter()
            .filter_map(|e| Some((at(e, "origin"), at(aim(e)?, "origin"))))
            .collect(),
        cover: one("sq_made_cover")?,
        egg: one("sq_made_egg")?,
        way,
        flung: at(first("be2_pos")?, "origin"),
        tubes: of("sq_first_tank")
            .into_iter()
            .chain(of("sq_second_tank"))
            .filter_map(tube)
            .collect(),
        switch: one("sq_knife_switch")?,
        sparks: at(first("sq_knife_switch_fx")?, "origin"),
        walls: of("sq_pyramid_walls")
            .into_iter()
            .map(|e| (still(e), at(e, "script_angles")))
            .collect(),
        sinks_to: at(first("pyramid_walls_retract")?, "origin"),
        girl: one("sq_made_girl")?,
        girl_up: at(aim(girl)?, "origin"),
        plates: all("sq_made_plate"),
        falls: of("sq_cassimir_plates")
            .into_iter()
            .map(|e| {
                along(e)
                    .into_iter()
                    .skip(1)
                    .map(|e| (lies(e), number(e, "script_float").max(0.1)))
                    .collect()
            })
            .collect(),
        plates_at: ["sq_ctvg_tp", "sq_ctvg_tp2", "sq_cp_final"].map(laid),
        wire: one("sq_made_wire")?,
        wires: laid("sq_wire_pos"),
        device: one("sq_made_device")?,
        device_last: lies(last),
        keys: at(first("sq_charge_terminal")?, "origin"),
        terminal: one("sq_ctvg_terminal")?,
        terminal_lit: ["sq_made_key_red", "sq_made_key_green"]
            .iter()
            .filter_map(|n| one(n))
            .collect(),
        rockets: of("vista_rocket")
            .into_iter()
            .filter_map(|e| {
                let raised = aim(e)?;
                Some(Rocket {
                    body: still(e),
                    raised: at(raised, "origin"),
                    way: along(raised)
                        .into_iter()
                        .skip(1)
                        .map(|e| (at(e, "origin"), number(e, "speed")))
                        .collect(),
                })
            })
            .collect(),
        reel: one("sq_made_reel")?,
        reels: laid("sq_datalog"),
        player: at(first("sq_reel_to_reel")?, "origin"),
        earths: ["sq_made_earth", "sq_made_earth_gone"]
            .iter()
            .filter_map(|n| one(n))
            .collect(),
    };
    let whole = quest.screens.len() == 4
        && quest.lit.iter().all(|l| l.len() == 4)
        && quest.lids.len() == 4
        && quest.panels.len() >= 4
        && quest.way.len() > 2
        && quest.tubes.len() == 4
        && quest.plates.len() == 2
        && quest.falls.len() == 2
        && quest.plates_at.iter().all(|p| p.len() == 2)
        && !quest.wires.is_empty()
        && quest.terminal_lit.len() == 2
        && quest.rockets.len() == 3
        && quest.earths.len() == 2
        && !quest.reels.is_empty();
    whole.then_some(quest)
}

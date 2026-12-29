//! What Call of the Dead's side quest stands on: the door in the lighthouse,
//! its fuse box, the ship's helm, the radios, horns and dials.

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text};

/// Origin, then pitch and yaw.
pub type Lies = ([f32; 3], [f32; 2]);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dial {
    pub press: [f32; 3],
    pub knob: Piece,
    /// The dials that turn with it.
    pub with: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lighthouse {
    pub door: Volume,
    pub tube: [f32; 3],
    /// Where the fuse may lie, and where one presses for it.
    pub fuses: Vec<(Lies, [f32; 3])>,
    pub fuse_box: [f32; 3],
    pub fuse_press: [f32; 3],
    pub fix: Volume,
    /// What a grenade must go off in, and its glow.
    pub generators: Vec<(Volume, [f32; 3])>,
    pub wheel: Piece,
    /// To the left, to the right.
    pub wheel_press: [[f32; 3]; 2],
    /// Right, then left.
    pub levers: Vec<([f32; 3], Piece)>,
    pub ice: Vec<(Lies, Lies)>,
    pub radios: Vec<([f32; 3], String)>,
    pub horns: Vec<([f32; 3], u8)>,
    pub dials: Vec<Dial>,
    pub sub: Lies,
    /// The far lighthouse that signals.
    pub signal: [f32; 3],
    /// The light's foot, middle and top, and where its gift is taken.
    pub foot: [f32; 3],
    pub middle: [f32; 3],
    pub top: [f32; 3],
    pub taken: [f32; 3],
    pub reward: [f32; 3],
    /// The answers: helm and horns, the dials, the radios.
    pub course: Vec<u8>,
    pub balance: Vec<u8>,
    pub word: Vec<String>,
}

impl Lighthouse {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        [&mut self.door, &mut self.fix]
            .into_iter()
            .chain(self.generators.iter_mut().map(|g| &mut g.0))
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        std::iter::once(&mut self.wheel)
            .chain(self.levers.iter_mut().map(|l| &mut l.1))
            .chain(self.dials.iter_mut().map(|d| &mut d.knob))
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Lighthouse> {
    let first = |name: &str| of(name).first().copied();
    let answers = first("cheaters_never_prosper")?;
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let volume = |e: &Entity<'a>| Volume {
        brush: still(e),
        bounds: None,
    };
    let spot = |name: &str| first(name).map(|e| at(e, "origin"));
    let lies = |e: &Entity<'a>| {
        let angles = at(e, "angles");
        (at(e, "origin"), [angles[0], angles[1]])
    };
    let aim = |e: &Entity<'a>| first(text(e, "target"));
    let numbers = |key: &str| -> Vec<u8> {
        text(answers, key)
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    let lever = |name: &str| {
        let e = first(name)?;
        Some((at(e, "origin"), still(aim(e)?)))
    };
    let mut dials: Vec<(usize, Dial)> = of("trig_pure_harmony")
        .into_iter()
        .filter_map(|e| {
            let with = text(e, "script_vector")
                .split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect();
            let dial = Dial {
                press: at(e, "origin"),
                knob: still(aim(e)?),
                with,
            };
            Some((text(e, "script_special").parse().ok()?, dial))
        })
        .collect();
    dials.sort_by_key(|d| d.0);
    Some(Lighthouse {
        door: volume(first("e_gargoyle")?),
        tube: spot("trig_deliver")?,
        fuses: of("struct_ep")
            .into_iter()
            .filter_map(|e| Some((lies(e), at(aim(e)?, "origin"))))
            .collect(),
        fuse_box: spot("ent_fuse_box")?,
        fuse_press: spot("trig_fuse_replace")?,
        fix: volume(first("trig_fix_tv")?),
        generators: of("trig_holy_g_damage")
            .into_iter()
            .filter_map(|e| Some((volume(e), at(aim(e)?, "origin"))))
            .collect(),
        wheel: still(first("sm_ship_wheel")?),
        wheel_press: [spot("t_rotate_wheel_left")?, spot("t_rotate_wheel_right")?],
        levers: vec![
            lever("trig_eot_right_switch")?,
            lever("trig_eot_left_switch")?,
        ],
        ice: of("struct_that_thing")
            .into_iter()
            .filter_map(|e| Some((lies(e), lies(aim(e)?))))
            .collect(),
        radios: of("hello_world")
            .into_iter()
            .map(|e| (at(e, "origin"), text(e, "script_parameters").to_owned()))
            .collect(),
        horns: of("trig_use_sound_beacon")
            .into_iter()
            .filter_map(|e| Some((at(e, "origin"), text(e, "script_int").parse().ok()?)))
            .collect(),
        dials: dials.into_iter().map(|d| d.1).collect(),
        sub: lies(first("struct_thunder")?),
        signal: spot("struct_musical_chairs_lighthouse").unwrap_or_default(),
        foot: spot("struct_sacrifice_grabbed_by_light")?,
        middle: spot("struct_middle_of_light")?,
        top: spot("struct_top_of_the_house")?,
        taken: spot("trig_mine")?,
        reward: spot("consequence")?,
        course: numbers("script_parameters"),
        balance: numbers("script_noteworthy"),
        word: text(answers, "script_string")
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
    })
    .filter(|l| l.course.len() == 4 && l.balance.len() == l.dials.len())
}

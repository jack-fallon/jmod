//! What Shangri-La's side quest stands on: the sundial and its four buttons,
//! the glyphs, the crystals, the gongs and the wall at the top.
//!
//! What the match would only make later is in the map's text already, under
//! `sq_made_` names (see `asset_world::map_entities`).

use super::shrine::Volume;
use super::{Entity, Motion, Piece, at, piece, text};

/// A waterfall somebody lets come down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waterfall {
    pub press: [f32; 3],
    pub sound: [f32; 3],
    pub under: Vec<Volume>,
}

/// Where gas comes out: where a burner must blow up, and where it is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leak {
    pub foot: [f32; 3],
    pub mouth: [f32; 3],
    pub angles: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sundial {
    pub dial: Piece,
    pub buttons: Vec<Piece>,
    /// Where each stage's story is told.
    pub told: Vec<[f32; 3]>,
    /// The first stage: a button, and two rooms of twelve glyphs with the
    /// blank that covers each.
    pub switch: Piece,
    pub tiles: [Vec<Piece>; 2],
    pub blanks: [Vec<Piece>; 2],
    /// The second.
    pub plate: Volume,
    pub lever: Piece,
    /// The third: the crystal's way down, big and small, then along the
    /// slide with a speed at each point.
    pub fallen: Piece,
    pub small: Piece,
    pub falls: Vec<[f32; 3]>,
    pub rolls: Vec<([f32; 3], f32)>,
    /// How many points it rolls to before the slide.
    pub gate: usize,
    /// The fourth.
    pub valve: Piece,
    pub pull: Piece,
    pub leaks: Vec<Leak>,
    /// The fifth: where water should come out of the wall.
    pub spots: Vec<([f32; 3], f32)>,
    /// The sixth: glyphs before and after a knife.
    pub spikes: Piece,
    pub rough: Vec<Piece>,
    pub cut: Vec<Piece>,
    /// The seventh.
    pub dials: Vec<Piece>,
    /// The eighth.
    pub gongs: Vec<Piece>,
    pub meteor: Piece,
    pub dynamite: Piece,
    pub lands: [f32; 3],
    pub wall: Piece,
    pub broken: Piece,
    pub prize: Piece,
    /// In order, each with its holder; the third's holder stands empty.
    pub crystals: Vec<Piece>,
    pub holder: Piece,
    pub radios: Vec<(Piece, u8)>,
    pub waterfall: Waterfall,
    /// In the slide's way until it opens.
    pub blocker: Option<Piece>,
}

impl Sundial {
    pub(super) fn volumes_mut(&mut self) -> impl Iterator<Item = &mut Volume> {
        std::iter::once(&mut self.plate).chain(self.waterfall.under.iter_mut())
    }

    pub(super) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        let [one, two] = &mut self.tiles;
        let [three, four] = &mut self.blanks;
        [
            &mut self.dial,
            &mut self.switch,
            &mut self.lever,
            &mut self.fallen,
            &mut self.small,
            &mut self.valve,
            &mut self.pull,
            &mut self.spikes,
            &mut self.meteor,
            &mut self.dynamite,
            &mut self.wall,
            &mut self.broken,
            &mut self.prize,
            &mut self.holder,
        ]
        .into_iter()
        .chain(&mut self.buttons)
        .chain(one)
        .chain(two)
        .chain(three)
        .chain(four)
        .chain(&mut self.rough)
        .chain(&mut self.cut)
        .chain(&mut self.dials)
        .chain(&mut self.gongs)
        .chain(&mut self.crystals)
        .chain(self.radios.iter_mut().map(|r| &mut r.0))
        .chain(&mut self.blocker)
    }
}

pub(super) fn read<'a>(of: &dyn Fn(&str) -> Vec<&'a Entity<'a>>) -> Option<Sundial> {
    let first = |name: &str| of(name).first().copied();
    let still = |e: &Entity<'a>| piece(e, Motion::Vanish);
    let one = |name: &str| first(name).map(still);
    let all = |name: &str| -> Vec<Piece> { of(name).into_iter().map(still).collect() };
    let volume = |e: &Entity<'a>| Volume {
        brush: still(e),
        bounds: None,
    };
    let aim = |e: &Entity<'a>| first(text(e, "target"));
    let turned = |e: &Entity<'a>| {
        let angles = at(e, "angles");
        [angles[0], angles[1]]
    };
    let number = |e: &Entity<'a>, key: &str| text(e, key).parse::<f32>().unwrap_or(0.0);
    // Along what each aims at.
    let way = |name: &str| -> Vec<&'a Entity<'a>> {
        let mut out = Vec::new();
        let mut next = first(name);
        while let Some(e) = next.filter(|_| out.len() < 32) {
            out.push(e);
            next = aim(e);
        }
        out
    };
    let rolls = way("sq_lgs_node_start");
    let press = first("waterfall_trap")?;
    let mut crystals: Vec<&Entity<'a>> = of("sq_made_crystal");
    // The same glyph has the same number in both rooms.
    let glyphs = |name: &str| {
        let mut out = all(name);
        out.sort_by(|a, b| a.model.cmp(&b.model));
        out
    };
    crystals.sort_by_key(|e| number(e, "script_int") as i32);
    Some(Sundial {
        dial: one("sq_sundial")?,
        buttons: all("sq_sundial_button"),
        told: ["oafc", "dgcwf", "lgs", "ptt", "std", "bttp", "bttp2", "bag"]
            .iter()
            .map(|stage| {
                first(&format!("sq_location_{stage}")).map_or([0.0; 3], |e| at(e, "origin"))
            })
            .collect(),
        switch: one("sq_made_switch")?,
        tiles: [glyphs("sq_made_tile1"), glyphs("sq_made_tile2")],
        blanks: [all("sq_made_blank1"), all("sq_made_blank2")],
        plate: volume(first("sq_dgcwf_trig")?),
        lever: one("sq_made_lever")?,
        fallen: one("sq_made_fallen")?,
        small: one("sq_made_small")?,
        falls: way("sq_lgs_crystal")
            .into_iter()
            .map(|e| at(e, "origin"))
            .collect(),
        gate: rolls
            .iter()
            .position(|e| text(e, "script_noteworthy") == "pre_gate")
            .unwrap_or(0),
        rolls: rolls
            .into_iter()
            .map(|e| (at(e, "origin"), number(e, "speed")))
            .collect(),
        valve: one("sq_ptt_dial")?,
        pull: one("sq_ptt_lever")?,
        leaks: of("sq_ptt_trig")
            .into_iter()
            .filter_map(|e| {
                let mouth = aim(e)?;
                Some(Leak {
                    foot: at(e, "origin"),
                    mouth: at(mouth, "origin"),
                    angles: turned(mouth),
                })
            })
            .collect(),
        spots: of("sq_sad")
            .into_iter()
            .map(|e| (at(e, "origin"), at(e, "angles")[1]))
            .collect(),
        spikes: one("sq_spiketrap")?,
        rough: all("sq_made_rough"),
        cut: all("sq_made_cut"),
        dials: all("sq_bttp2_dial"),
        gongs: all("sq_gong"),
        meteor: one("sq_meteorite")?,
        dynamite: one("sq_made_dynamite")?,
        lands: at(first("dynamite_dest")?, "origin"),
        wall: one("sq_wall")?,
        broken: one("sq_made_broken")?,
        prize: one("sq_anti_115")?,
        crystals: crystals.into_iter().map(still).collect(),
        holder: one("sq_made_holder")?,
        radios: of("sq_made_radio")
            .into_iter()
            .map(|e| (still(e), number(e, "script_int") as u8))
            .collect(),
        blocker: one("water_slide_blocker"),
        waterfall: Waterfall {
            press: at(press, "origin"),
            sound: first("waterfall_trap_origin").map_or([0.0; 3], |e| at(e, "origin")),
            under: of(text(press, "target"))
                .into_iter()
                .filter(|e| text(e, "script_noteworthy") == "trap_damage")
                .map(volume)
                .collect(),
        },
    })
    .filter(|s| {
        s.buttons.len() == 4
            && s.crystals.len() == 6
            && s.falls.len() > 1
            && s.rolls.len() > 1
            && s.tiles.iter().chain(&s.blanks).all(|t| t.len() == 12)
            && s.rough.len() == s.cut.len()
    })
}

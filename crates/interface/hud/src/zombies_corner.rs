//! The corner of a Zombies HUD, as each game has it: World at War's strip of
//! bullets, the blood of Black Ops and Black Ops 2, and the dials of Mob of
//! the Dead, Buried and Origins. Any of them can be had in any match.

use assets::{AssetNamespace, PreparedWeapons};
use playerstate_iw4::PlayerState;

use crate::draw2d::Draw2dOp;
use crate::rounds::{Drawing, FAR, WHITE};

const LOW: [f32; 4] = [0.95, 0.2, 0.12, 1.0];
/// Black Ops 2's screen is 720 lines high, this one 480.
const LINES: f32 = 480.0 / 720.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Jmod,
    Strip,
    Blood(AssetNamespace),
    /// Which map's, by the word in its pictures' names.
    Dial(&'static str),
}

impl Look {
    /// What `frame::ZOMBIES_HUDS` calls `index`, on a map of `game`.
    fn asked(index: u8, zone: &str, game: AssetNamespace) -> Self {
        match index {
            1 => Self::Jmod,
            2 => Self::Strip,
            3 => Self::Blood(AssetNamespace::T5),
            4 => Self::Blood(AssetNamespace::T6),
            5 => Self::Dial("hell"),
            6 => Self::Dial("buried"),
            7 => Self::Dial("tomb"),
            _ => match game {
                AssetNamespace::T6 if zone.contains("prison") => Self::Dial("hell"),
                AssetNamespace::T6 if zone.contains("buried") => Self::Dial("buried"),
                AssetNamespace::T6 if zone.contains("tomb") => Self::Dial("tomb"),
                AssetNamespace::T6 => Self::Blood(AssetNamespace::T6),
                AssetNamespace::T4 => Self::Strip,
                _ => Self::Blood(AssetNamespace::T5),
            },
        }
    }

    pub(crate) fn game(self) -> Option<AssetNamespace> {
        match self {
            Self::Jmod => None,
            Self::Strip => Some(AssetNamespace::T4),
            Self::Blood(game) => Some(game),
            Self::Dial(_) => Some(AssetNamespace::T6),
        }
    }

    fn here(self, draw: &mut Drawing<'_>) -> bool {
        let name = match self {
            Self::Jmod => return true,
            Self::Strip => "ammocounterback".to_owned(),
            Self::Blood(_) => "hud_dpad_blood".to_owned(),
            Self::Dial(set) => format!("hud_zm_{set}_dpad"),
        };
        let here = self
            .game()
            .is_some_and(|game| draw.has_in(game, &name) && draw.has_in(game, "scorebar_zom_1"));
        if !here && self.game() == Some(AssetNamespace::T6) {
            assets::want_bo2_zombies_hud(match self {
                Self::Dial(set) => set,
                _ => "shared",
            });
        }
        here
    }

    /// The look asked for, the map's own while its pictures are missing, or
    /// jmod's.
    pub(crate) fn pick(index: u8, zone: &str, draw: &mut Drawing<'_>) -> Self {
        let game = draw.game;
        [
            Self::asked(index, zone, game),
            Self::asked(0, zone, game),
            Self::Jmod,
        ]
        .into_iter()
        .find(|look| look.here(draw))
        .unwrap_or(Self::Jmod)
    }

    /// Strokes for the rounds are named so.
    pub(crate) fn strokes(self) -> &'static str {
        match self {
            Self::Dial(_) => "chalkmarks_hellcatraz_",
            _ => "chalkmarks_",
        }
    }

    /// How high the points stand over the corner.
    pub(crate) fn points_at(self) -> f32 {
        match self {
            Self::Dial(_) => -136.0,
            _ => -104.0,
        }
    }
}

struct Thrown {
    icon: String,
    game: AssetNamespace,
    count: i32,
}

/// Each grenade in hand, then the mines.
fn thrown(ps: &PlayerState, weapons: &PreparedWeapons) -> Vec<Thrown> {
    let mines = ps.weapons.iter().find_map(|&w| {
        (w > 0 && sim::is_mine(&weapons.0.script_name_of(w as u32))).then_some(w as u32)
    });
    // Multiplayer's classes carry other kinds than a frag and a special.
    let mut kinds = vec![ps.offhand_primary, ps.offhand_secondary, 1, 2];
    kinds = (0..kinds.len())
        .filter(|&i| kinds[i] > 0 && !kinds[..i].contains(&kinds[i]))
        .map(|i| kinds[i])
        .collect();
    kinds
        .into_iter()
        .filter_map(|class| {
            let index = crate::ammo::offhand_weapon_index(ps, weapons, class)?;
            let count = crate::ammo::offhand_ammo(ps, weapons, class);
            (Some(index) != mines).then_some((index, count))
        })
        .chain(mines.map(|index| {
            let key = weapons.0.facts_of(index).map_or(index as i32, |f| {
                weapon_iw4::bg_clip_table_key(f.clip_index, index)
            });
            (
                index,
                weapon_iw4::bg_get_clip_for_hand(&ps.ammoclip, key, 0),
            )
        }))
        .filter_map(|(index, count)| {
            let claymore = Some(index) == mines
                && weapons.0.script_name_of(index).starts_with("claymore")
                && weapons.0.hud_icon_namespace_of(index) != Some(AssetNamespace::Iw4);
            let (icon, game) = if claymore {
                ("hud_claymore".to_owned(), AssetNamespace::T5)
            } else {
                (
                    weapons.0.hud_icon_image_of(index)?.to_owned(),
                    weapons.0.hud_icon_namespace_of(index)?,
                )
            };
            Some(Thrown { icon, game, count })
        })
        .collect()
}

/// A number in a dial's own figures, ending at `right`; its left end.
fn figures(
    draw: &mut Drawing<'_>,
    set: &str,
    text: &str,
    right: f32,
    top: f32,
    scale: f32,
    color: [f32; 4],
) -> f32 {
    let (wide, high) = (32.0 * LINES * scale, 64.0 * LINES * scale);
    let mut x = right;
    for letter in text.chars().rev() {
        let (name, step) = match letter {
            '/' => ("slash".to_owned(), 12.0),
            '|' => ("line".to_owned(), 13.0),
            digit => (digit.to_string(), 22.0),
        };
        x -= step * LINES * scale;
        let at = [x - (wide - step * LINES * scale) * 0.5, top, wide, high];
        draw.picture(&format!("hud_zm_num_{set}_{name}"), at, [FAR, FAR], color);
    }
    x
}

/// The corner: what is left to fire, and what to throw. `streak` is the
/// killstreak ready in a multiplayer match, and the key that calls it.
pub(crate) fn corner(
    draw: &mut Drawing<'_>,
    look: Look,
    ps: &PlayerState,
    weapons: &PreparedWeapons,
    meta: Option<&sim::ClientSnapshotMeta>,
    name: Option<&str>,
    streak: Option<(&str, Option<&str>)>,
) {
    let side = [FAR, FAR];
    let named_at = match look {
        Look::Dial(set) => {
            draw.picture(
                &format!("hud_zm_{set}_dpad_bar"),
                [-262.0, -58.0, 170.7, 10.7],
                side,
                WHITE,
            );
            draw.picture(
                &format!("hud_zm_{set}_dpad"),
                [-104.0, -90.0, 85.3, 85.3],
                side,
                WHITE,
            );
            -108.0
        }
        Look::Strip => {
            draw.picture(
                "ammocounterback",
                [-190.0, -44.0, 176.0, 30.0],
                side,
                [1.0, 1.0, 1.0, 0.75],
            );
            -50.0
        }
        _ => {
            draw.picture(
                "hud_dpad_blood",
                [-176.0, -88.0, 176.0, 88.0],
                side,
                [0.32, 0.0, 0.0, 0.85],
            );
            -62.0
        }
    };
    let named_right = if matches!(look, Look::Dial(_)) {
        -108.0
    } else {
        -22.0
    };
    if let Some(name) = name {
        draw.text(name, [named_right, named_at], side, 0.3, 1.0, WHITE);
    }
    if let Some((icon, key)) = streak {
        let at = match look {
            Look::Dial(_) => [-73.0, -59.0, 24.0, 24.0],
            Look::Strip => [-46.0, -82.0, 28.0, 28.0],
            _ => [-40.0, -50.0, 26.0, 26.0],
        };
        draw.push(
            at,
            side,
            WHITE,
            AssetNamespace::Iw4,
            icon,
            Draw2dOp::StretchPic,
        );
        if let Some(key) = key {
            draw.text(
                key,
                [at[0] + at[2], at[1] + at[3] + 6.0],
                side,
                0.24,
                1.0,
                WHITE,
            );
        }
    }
    if crate::weaponbar::ammo_hud_hidden(ps) {
        return;
    }
    // Nothing to count on a bottle, or in a ghost's hands.
    let held = weapons.0.script_name_of(ps.weapon);
    if [
        "perk_bottle",
        "knuckle_crack",
        "gunstolen",
        "lightning_hands",
    ]
    .iter()
    .any(|word| held.contains(word))
    {
        return;
    }
    if let Some(ammo) = crate::ammo::weaponbar_ammo(ps, weapons, meta)
        && let (Some(clip), Some(stock)) = (ammo.clip, ammo.stock)
        && ammo.clip_size > 0
        // Its pictures count those left.
        && !sim::is_mine(&held)
    {
        let low = if clip * 4 <= ammo.clip_size {
            LOW
        } else {
            WHITE
        };
        let clips = match (ammo.clip_alt, look) {
            (Some(other), Look::Dial(_)) => format!("{other}|{clip}"),
            (Some(other), _) => format!("{other} | {clip}"),
            (None, _) => clip.to_string(),
        };
        match look {
            Look::Dial(set) => {
                let stock = format!("/{stock}");
                let from = figures(draw, set, &stock, -112.0, -92.0, 0.75, WHITE);
                figures(draw, set, &clips, from - 2.0, -101.0, 1.0, low);
            }
            Look::Strip => {
                draw.text(
                    &stock.to_string(),
                    [-22.0, -21.0],
                    side,
                    0.46,
                    1.0,
                    [0.9, 0.9, 0.85, 1.0],
                );
                bullets(draw, clip, ammo.clip_size, low);
                if let Some(other) = ammo.clip_alt {
                    draw.text(&other.to_string(), [-180.0, -21.0], side, 0.36, 0.0, low);
                }
            }
            _ => {
                draw.text(&clips, [-62.0, -26.0], side, 0.62, 1.0, low);
                draw.text(
                    &stock.to_string(),
                    [-56.0, -26.0],
                    side,
                    0.36,
                    0.0,
                    [0.85, 0.85, 0.85, 1.0],
                );
            }
        }
    }
    let (mut x, y, size, step) = match look {
        Look::Dial(_) => (-128.0, -44.0, 20.0, 15.0),
        Look::Strip => (-36.0, -66.0, 18.0, 13.0),
        _ => (-34.0, -22.0, 14.0, 11.0),
    };
    for Thrown { icon, game, count } in thrown(ps, weapons) {
        for _ in 0..count.clamp(0, 4) {
            draw.push(
                [x, y, size, size],
                side,
                WHITE,
                game,
                &icon,
                Draw2dOp::StretchPic,
            );
            x -= step;
        }
        x -= 6.0;
    }
}

/// The rounds in the magazine side by side, those fired faint.
fn bullets(draw: &mut Drawing<'_>, clip: i32, size: i32, color: [f32; 4]) {
    if size > 60 {
        draw.text(
            &clip.to_string(),
            [-66.0, -21.0],
            [FAR, FAR],
            0.46,
            1.0,
            color,
        );
        return;
    }
    // Two rows from thirty on.
    let rows = if size > 30 { 2 } else { 1 };
    let across = (size + rows - 1) / rows;
    let step = (110.0 / across as f32).min(6.0);
    let high = 20.0 / rows as f32;
    for shot in 0..size {
        let (row, column) = (shot / across, shot % across);
        let at = [
            -68.0 - (column + 1) as f32 * step,
            -39.0 + row as f32 * high,
            step.max(3.0),
            high,
        ];
        let [r, g, b, _] = color;
        let seen = if shot < clip { 1.0 } else { 0.2 };
        draw.picture("ammo_counter_bullet", at, [FAR, FAR], [r, g, b, seen]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_has_its_own_hud_unless_another_is_asked_for() {
        let own = |zone, game| Look::asked(0, zone, game);
        assert_eq!(own("zm_tomb", AssetNamespace::T6), Look::Dial("tomb"));
        assert_eq!(
            own("zm_transit", AssetNamespace::T6),
            Look::Blood(AssetNamespace::T6)
        );
        assert_eq!(
            own("zombie_theater", AssetNamespace::T5),
            Look::Blood(AssetNamespace::T5)
        );
        assert_eq!(Look::asked(1, "zm_tomb", AssetNamespace::T6), Look::Jmod);
        for index in 1..frame::ZOMBIES_HUDS.len() as u8 {
            assert_ne!(
                Look::asked(index, "", AssetNamespace::T5),
                Look::asked(index - 1, "zm_transit", AssetNamespace::T6)
            );
        }
    }
}

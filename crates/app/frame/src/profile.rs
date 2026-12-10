//! The player's MW2 profile: level, prestige, calling card, emblem and clan
//! tag, set in the main menu's Player screen (`ui::player_profile`) and sent
//! to the host with every match (`sim::ClientAction::SetPlayerCard`).

use bevy::prelude::*;

/// MW2's top level (`mp/rankTable.csv` holds ranks 0..=69).
pub const PROFILE_MAX_RANK: i32 = 69;
/// MW2's top prestige (`mp/rankIconTable.csv` columns 1..=11).
pub const PROFILE_MAX_PRESTIGE: i32 = 10;
/// MW2's clan tags are up to four characters.
pub const CLAN_TAG_LEN: usize = 4;

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct PlayerProfile {
    /// Rank row, 0-based: level `rank + 1`.
    pub rank: i32,
    pub prestige: i32,
    /// Calling card: row of `mp/cardTitleTable.csv`.
    pub title: u32,
    /// Emblem: row of `mp/cardIconTable.csv`.
    pub icon: u32,
    pub clan_tag: String,
    /// Set once the saved profile has been read (or found missing).
    pub loaded: bool,
}

impl Default for PlayerProfile {
    fn default() -> Self {
        Self {
            rank: PROFILE_MAX_RANK,
            prestige: 0,
            title: 0,
            icon: 0,
            clan_tag: String::new(),
            loaded: false,
        }
    }
}

impl PlayerProfile {
    /// The name other players see: MW2 puts the clan tag in brackets before it.
    #[must_use]
    pub fn shown_name(&self, name: &str) -> String {
        let tag: String = self
            .clan_tag
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(CLAN_TAG_LEN)
            .collect();
        if tag.is_empty() {
            name.to_owned()
        } else {
            format!("[{tag}]{name}")
        }
    }
}

/// Prestige badges from each game, chosen in the Player menu. A profile's
/// `prestige` is `style * 100 + level`: style 0 is MW2's own (drawn from
/// `mp/rankIconTable.csv`), the rest read the badge image from that game's
/// own IWDs.
pub struct PrestigeStyle {
    pub game: &'static str,
    /// The game's asset namespace (`assets::AssetNamespace` text).
    pub namespace: &'static str,
    pub levels: i32,
    /// The badge image, `{}` standing for the file number.
    pub image: &'static str,
    /// The file number of each prestige level, 1 first, where the game's
    /// files are not numbered in its own order; empty when they are.
    pub files: &'static [u8],
}

/// Black Ops' badge files by prestige: its `rank_prestige_8` is the
/// 15th prestige's skull and beret, `rank_prestige_2` the 5th's claw, and so
/// on (checked against the game's own prestige list).
const BO1_FILES: [u8; 15] = [1, 3, 6, 7, 2, 14, 5, 12, 9, 11, 4, 10, 13, 15, 8];

/// World at War's 5th prestige (the winged cross) is its file 6, the 6th
/// (the eagle) its file 5.
const WAW_FILES: [u8; 10] = [1, 2, 3, 4, 6, 5, 7, 8, 9, 10];

pub const PRESTIGE_STYLES: [PrestigeStyle; 5] = [
    PrestigeStyle { game: "MW2", namespace: "iw4", levels: 10, image: "rank_prestige{}", files: &[] },
    PrestigeStyle { game: "COD4", namespace: "iw3", levels: 10, image: "rank_prestige_{}", files: &[] },
    PrestigeStyle { game: "WAW", namespace: "t4", levels: 10, image: "rank_prestige_{}", files: &WAW_FILES },
    PrestigeStyle { game: "MW3", namespace: "iw5", levels: 10, image: "iw5_prestige_{}", files: &[] },
    PrestigeStyle { game: "BO1", namespace: "t5", levels: 15, image: "rank_prestige_{}", files: &BO1_FILES },
];

/// `(style, level)` of a stored prestige, `None` when it is not one of
/// [`PRESTIGE_STYLES`]' badges.
#[must_use]
pub fn prestige_parts(prestige: i32) -> Option<(usize, i32)> {
    let style = usize::try_from(prestige / 100).ok()?;
    let level = prestige % 100;
    let entry = PRESTIGE_STYLES.get(style)?;
    (1..=entry.levels).contains(&level).then_some((style, level))
}

/// Another game's badge for a stored prestige: `(namespace, image)`. MW2's
/// own badges and no prestige give `None` (MW2's rank table draws those).
#[must_use]
pub fn foreign_prestige_badge(prestige: i32) -> Option<(&'static str, String)> {
    let (style, level) = prestige_parts(prestige)?;
    (style > 0).then(|| {
        let entry = &PRESTIGE_STYLES[style];
        let file = usize::try_from(level - 1)
            .ok()
            .and_then(|index| entry.files.get(index))
            .map_or(level, |&file| i32::from(file));
        (entry.namespace, entry.image.replace("{}", &file.to_string()))
    })
}

/// The MW2 prestige level that stands in where only MW2's badges can be
/// drawn (MW2's own killed-by and you-killed card menus).
#[must_use]
pub fn mw2_prestige(prestige: i32) -> i32 {
    prestige_parts(prestige).map_or(0, |(_, level)| level.min(PROFILE_MAX_PRESTIGE))
}

/// The highest stored prestige value `SetPlayerCard` keeps.
pub const PROFILE_MAX_STORED_PRESTIGE: i32 = 4 * 100 + 15;

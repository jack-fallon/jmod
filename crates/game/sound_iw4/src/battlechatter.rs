use alloc::{format, string::String};

pub const BATTLECHATTER_INFIX: &str = "1_";

pub const STEM_RELOAD: &str = "inform_reloading_generic";

pub const STEM_FRAG: &str = "inform_attack_grenade";

pub const STEM_FLASH: &str = "inform_attack_flashbang";

pub const STEM_SMOKE: &str = "inform_attack_smoke";

pub const STEM_STUN: &str = "inform_attack_stun";

pub const STEM_C4: &str = "inform_attack_thwc4";

pub const STEM_CLAYMORE: &str = "inform_plant_claymore";

pub const STEM_KILLFIRM: &str = "inform_killfirm_infantry";

pub const BATTLECHATTER_STEMS: &[&str] = &[
    STEM_RELOAD,
    STEM_FRAG,
    STEM_FLASH,
    STEM_SMOKE,
    STEM_STUN,
    STEM_C4,
    STEM_CLAYMORE,
    STEM_KILLFIRM,
];

/// CoD Online's two sides' voices (Task Force 141 and Shadow Company), Chinese:
/// `<side>1mc_<line>` is the announcer.
pub const fn codol_voice_prefix(axis: bool) -> &'static str {
    if axis { "ab_" } else { "uk_" }
}

/// Its fighters' own voices, two men and two women a side:
/// `<side><voice><stem>`.
pub const CODOL_MEN: [&str; 2] = ["m1_", "m2_"];
pub const CODOL_WOMEN: [&str; 2] = ["f1_", "f2_"];

/// What a CoD Online fighter's voice says when they die.
pub const CODOL_STEM_DEATH: &str = "mp_death";

/// A CoD Online man's line in the matching woman's voice; `None` for anything
/// else.
pub fn codol_woman_line(alias: &str) -> Option<String> {
    let (side, rest) = alias.split_at_checked(3)?;
    if side != codol_voice_prefix(false) && side != codol_voice_prefix(true) {
        return None;
    }
    CODOL_MEN.iter().zip(CODOL_WOMEN).find_map(|(man, woman)| {
        rest.strip_prefix(man)
            .map(|stem| format!("{side}{woman}{stem}"))
    })
}

/// CoD Online's announcer's line for MW2's: most share a name, a few go by
/// another, and `None` for what he has no recording of (the mode names among
/// them, which that game does not announce).
pub fn codol_announcer_line(line: &'static str) -> Option<&'static str> {
    Some(match line {
        "securedobj" => "objective_comp",
        "lostobj" => "objective_lost",
        "dest_sentrygun" => "sentry_destroyed",
        "attack" | "offense" => "obj_destroy",
        "defend" | "defense" => "obj_defend",
        "acheive_bomb" | "challengecomplete" | "promotion" | "hardcore" | "highspeed"
        | "tactical" | "freeforall" | "tm_death" | "domination" | "demolition"
        | "searchdestroy" | "sabotage" | "captureflag" | "headquarters" => return None,
        line => line,
    })
}

pub const DEATH_VOICE_MIN: u32 = 1;

pub const DEATH_VOICE_MAX_EXCLUSIVE: u32 = 8;

pub const fn death_voice_nationality(axis: bool) -> &'static str {
    if axis { "russian" } else { "american" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codol_mans_line_has_a_womans() {
        assert_eq!(
            codol_woman_line("ab_m2_mp_death").as_deref(),
            Some("ab_f2_mp_death")
        );
        assert_eq!(codol_woman_line("uk_1mc_draw"), None);
        assert_eq!(codol_woman_line("us_m1_mp_death"), None);
        assert_eq!(codol_woman_line("x"), None);
    }

    #[test]
    fn codol_has_no_mode_names() {
        assert_eq!(codol_announcer_line("domination"), None);
        assert_eq!(codol_announcer_line("securedobj"), Some("objective_comp"));
        assert_eq!(codol_announcer_line("halftime"), Some("halftime"));
    }
}

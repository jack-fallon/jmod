#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    Fpv,
    Soldier,

    WorldWeapon,
}

/// T5 world guns end in `_world` (`t5_weapon_ak47_world`), but some carry a
/// suffix: the G11 is `t5_weapon_g11_world_mp`, and the second gun of a
/// dual-wield pair is `t5_weapon_cz75_dw_rh_world`, `t5_weapon_asp_world_dw_rh`
/// or `t5_weapon_skorpion_dw_rh`. Moon's Wave Gun spells it `t5_weapn_`
/// (`t5_weapn_raygun_moon_combined_world`).
fn t5_weapon_rest(name: &str) -> Option<&str> {
    name.strip_prefix("t5_weapon_").or_else(|| name.strip_prefix("t5_weapn_"))
}

/// What Black Ops' zombies maps hold in the world under names of their own.
const T5_ZOMBIES_WORLD: [&str; 4] = [
    "ztem_weapon_spikemore_world",
    "t5_sickle_world",
    "p_zom_moon_hacker_box_open",
    "world_knife_bowie",
];

fn is_t5_world_weapon(name: &str) -> bool {
    let Some(rest) = t5_weapon_rest(name) else {
        return false;
    };
    rest.ends_with("_world")
        || rest.ends_with("_world_mp")
        || rest.ends_with("_dw_rh")
        || rest.ends_with("_dw_lh")
}

/// The two guns of the T5 Python's dual-wield pair are view models named
/// `t5_weapon_coltpython_rh` / `_lh`; `t5_weapon_skorpion_dw_rh` is a world
/// model.
fn is_t5_hand_viewmodel(name: &str) -> bool {
    t5_weapon_rest(name).is_some_and(|rest| {
        ((rest.ends_with("_rh") || rest.ends_with("_lh")) && !rest.contains("dw_"))
            // Moon's Wave Gun: `t5_weapn_raygun_moon_combined_vm`.
            || rest.ends_with("_vm")
    })
}

/// CoD Online builds its newer guns from parts (a `wea_` gun, then stocks,
/// grips, rails, magazines, sights...); each part's first-person model ends
/// `_vmgun` (`wea_usp_usp_blk_vmgun`, `mag_default_rpgncm_blk_vmgun`).
fn is_codol_view_part(name: &str) -> bool {
    name.ends_with("_vmgun")
}

/// The same parts as other players and dropped guns show them
/// (`mag_default_ak47ncm_blk`, `red_ak_ssncm_blk`).
fn is_codol_world_part(name: &str) -> bool {
    const PARTS: [&str; 19] = [
        "sto", "gri", "rai", "mag", "iro", "for", "muz", "bar", "sco", "the", "hbs", "bip", "eot",
        "red", "sra", "aco", "gre", "las", "sho",
    ];
    name.ends_with("_blk")
        && name
            .split_once('_')
            .is_some_and(|(head, _)| PARTS.contains(&head))
}

/// CoD Online's Zombies guns (`codo_weapon_fal_world`) and the perk bottles
/// and scoped rifle held in first person there.
fn is_codol_zombies_world(name: &str) -> bool {
    name.starts_with("codo_weapon_") && name.ends_with("_world")
}

fn is_codol_zombies_view(name: &str) -> bool {
    (name.starts_with("codo_perk_can_") && !name.ends_with("_world"))
        || (t5_weapon_rest(name).is_some() && name.ends_with("_view"))
}

pub fn model_kind(name: &str) -> Option<ModelKind> {
    if name.starts_with("viewmodel_")
        || name.starts_with("viewhands_")
        || name.contains("_viewmodel")
        || is_t5_hand_viewmodel(name)
        // What BO1 has a zombies player drink from.
        || name.starts_with("zombie_perk_bottle_")
        || is_codol_view_part(name)
        || is_codol_zombies_view(name)
    {
        Some(ModelKind::Fpv)
    } else if name.starts_with("weapon_") || name.starts_with("wea_")
        || is_t5_world_weapon(name)
        || name.starts_with("zombie_3rd_perk_bottle")
        || T5_ZOMBIES_WORLD.contains(&name)
        || is_codol_world_part(name)
        || is_codol_zombies_world(name)
    {
        Some(ModelKind::WorldWeapon)
    } else if name.starts_with("mp_body_")
        || name.starts_with("head_")
        || (name.starts_with("body_") && !name.starts_with("body_animate"))
        || name.contains("_mp_body_")
        || name.contains("_mp_head_")
        || crate::soldiers::is_t5_character(name)
        || crate::soldiers::is_t4_character(name)
    {
        Some(ModelKind::Soldier)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t5_world_gun_names() {
        for name in [
            "t5_weapon_ak47_world",
            "t5_weapon_g11_world_mp",
            "t5_weapon_cz75_dw_rh_world",
            "t5_weapon_asp_world_dw_rh",
            "t5_weapon_skorpion_dw_rh",
        ] {
            assert_eq!(model_kind(name), Some(ModelKind::WorldWeapon), "{name}");
        }
        assert_eq!(model_kind("ztem_weapon_spikemore_world"), Some(ModelKind::WorldWeapon));
        assert_eq!(model_kind("ztem_weapon_spikemore"), None);
        assert_eq!(model_kind("t5_weapon_g11_viewmodel"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("wea_usp_usp_blk_vmgun"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("mag_default_rpgncm_blk_vmgun"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("wea_usp_usp_blk"), Some(ModelKind::WorldWeapon));
        assert_eq!(model_kind("mag_default_ak47ncm_blk"), Some(ModelKind::WorldWeapon));
        assert_eq!(model_kind("fja_sweater_blk"), None);
        assert_eq!(model_kind("t5_weapon_coltpython_rh"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("t5_weapon_coltpython_lh"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("t5_weapon_law_stow"), None);
        assert_eq!(model_kind("t5_weapn_raygun_moon_combined_vm"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("t5_weapn_raygun_moon_front_vm"), Some(ModelKind::Fpv));
        assert_eq!(model_kind("t5_weapn_raygun_moon_combined_world"), Some(ModelKind::WorldWeapon));
    }
}

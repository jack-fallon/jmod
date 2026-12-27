use anim_iw4::xmodel_no_scale_bit;

use crate::weapon_catalog::WeaponRegistry;

pub fn effective_hide_tags(registry: &WeaponRegistry, weapon_id: u32) -> Vec<String> {
    let mut tags = registry
        .codol_mw2_hide_tags_of(weapon_id)
        .unwrap_or(registry.hide_tags_of(weapon_id))
        .to_vec();
    if registry.namespace_of(weapon_id) == Some(crate::AssetNamespace::Codol)
        && let Some(gun) = registry.name_of(weapon_id).trim_end_matches("_mp").strip_suffix("_zm")
    {
        tags.extend(zombies_gun_hides(gun).into_iter().map(str::to_owned));
    }
    if registry.namespace_of(weapon_id) == Some(crate::AssetNamespace::Iw5) {
        let scoped = registry
            .iw5_configuration_of(weapon_id)
            .is_some_and(|(_, selection)| selection.scope != 0);
        tags.push(
            if scoped {
                "tag_sight_on"
            } else {
                "tag_sight_off"
            }
            .to_owned(),
        );
    }
    tags
}

/// CoD Online's Zombies guns wear every attachment at once and hardly any
/// lists what it hides: only what a gun is named for stays (`scar_h_eotech`).
fn zombies_gun_hides(gun: &str) -> Vec<&'static str> {
    /// A word in the gun's name, and the parts it is there for.
    const PARTS: [(&str, &[&str]); 9] = [
        ("acog", &["tag_acog_2", "tag_aug_scope"]),
        ("eotech", &["tag_eotech"]),
        ("reflex", &["tag_red_dot", "tag_aimpoint"]),
        ("gl", &["tag_m203", "tag_gp25", "tag_grenade_launcher", "j_grenade_ammo", "j_m16m203_slide"]),
        ("mk", &["tag_shotgun", "tag_masterkey", "tag_ammo2", "tag_brass2", "tag_pump2"]),
        ("ft", &["tag_flame_unit", "tag_flamer_bracket", "tag_flamer_button", "tag_flamer_heat_guard",
            "tag_flamer_pilot_light", "tag_flamer_bottle", "tag_flamer_ring"]),
        ("silencer", &["tag_silencer", "tag_suppressor"]),
        ("grip", &["tag_foregrip", "tag_forgrip"]),
        ("upgraded", &["tag_upgraded_sights"]),
    ];
    let words: Vec<&str> = gun.split('_').collect();
    let mut hides = vec![
        "tag_thermal_scope", "tag_heartbeat", "tag_sra", "tag_laser_box", "tag_laser", "tag_bipod",
        "tag_tape", "tag_steyr_scope", "tag_scope_colt", "tag_scope_anpvs", "tag_elbit", "tag_bayonet",
        "tag_big_mag", "tag_dualmag", "tag_ext_clip",
    ];
    for (word, parts) in PARTS {
        if !words.contains(&word) {
            hides.extend(parts);
        }
    }
    let sight = ["acog", "eotech", "reflex"].iter().any(|sight| words.contains(sight));
    hides.push(if sight { "tag_sight_on" } else { "tag_sight_off" });
    if sight {
        hides.push("tag_iron_sights");
    }
    // The snipers' own scope.
    if !["cheytac", "wa2000"].contains(&words[0]) {
        hides.push("tag_scope");
    }
    if ["uzi", "glock", "glockdw"].contains(&words[0]) {
        hides.push("tag_rail");
    }
    hides
}

pub fn bone_has_hidden_ancestor(
    bone_names: &[String],
    parent_of: impl Fn(usize) -> Option<usize>,
    bone: usize,
    hidden_tags: &[String],
) -> bool {
    let mut current = Some(bone);
    while let Some(index) = current {
        if bone_names
            .get(index)
            .is_some_and(|name| hidden_tags.iter().any(|t| t.eq_ignore_ascii_case(name)))
        {
            return true;
        }
        current = parent_of(index);
    }
    false
}

pub fn surface_visible(
    part_bits: &[u32; 6],
    bone_names: &[String],
    parent_of: impl Fn(usize) -> Option<usize>,
    hidden_tags: &[String],
) -> bool {
    if hidden_tags.is_empty() {
        return true;
    }
    !(0..bone_names.len()).any(|bone| {
        xmodel_no_scale_bit(part_bits, bone)
            && bone_has_hidden_ancestor(bone_names, &parent_of, bone, hidden_tags)
    })
}

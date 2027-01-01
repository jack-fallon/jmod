//! What moves by itself on Black Ops 2's Zombies maps: signs, ropes, fans and
//! the planes overhead. The map's text names a scene for each; here is the
//! animation it plays, when it starts, and how a window's boards hang.

/// The animation a scene goes by.
fn clip(scene: &str) -> Option<&'static str> {
    Some(match scene {
        "sheriff_sign" => "fxanim_zom_buried_sign_sheriff_anim",
        "balcony_rope" => "fxanim_zom_buried_rope_balcony_anim",
        "livingstone_sign" => "fxanim_zom_buried_sign_livingstone_anim",
        "livingstone_sign_fast" => "fxanim_zom_buried_sign_livingstone_fast_anim",
        "noose_lrg" => "fxanim_zom_buried_noose_lrg_anim",
        "noose_med" => "fxanim_zom_buried_noose_med_anim",
        "noose_sml" => "fxanim_zom_buried_noose_sml_anim",
        "rope_barn" => "fxanim_zom_buried_rope_barn_anim",
        "lsat_catwalk" => "fxanim_zom_buried_catwalk_anim",
        "gunsmith_sign" => "fxanim_zom_buried_sign_gunsmith_anim",
        "corrugated_panels" => "fxanim_zom_buried_corrugated_panels_anim",
        "clock_old" => "fxanim_gp_clock_old_anim",
        "chandelier" => "fxanim_gp_chandelier_anim",
        "track_board" => "fxanim_zom_buried_track_board_anim",
        "wood_plank_hole" => "fxanim_zom_buried_wood_plank_hole_anim",
        "wood_plank_bridge" => "fxanim_zom_buried_wood_plank_bridge_anim",
        "drop_start" => "fxanim_zom_buried_board_drop_start_anim",
        "rock_crusher" => "fxanim_zom_buried_rock_crusher_anim",
        "rock_crusher_btm" => "fxanim_zom_buried_rock_crusher_btm_anim",
        "piano_old" => "fxanim_gp_piano_old_anim",
        "general_store_sign" => "fxanim_zom_buried_sign_general_store_anim",
        "tree_vines" => "fxanim_zom_buried_tree_vines_anim",
        "ice_cream_sign" => "fxanim_zom_buried_sign_ice_cream_anim",
        "bank_sign" => "fxanim_zom_buried_sign_bank_anim",
        "conveyor" => "fxanim_zom_buried_conveyor_anim",
        "conveyor_lrg" => "fxanim_zom_buried_conveyor_lrg_anim",
        "fountain_grave" => "fxanim_zom_buried_fountain_grave_anim",
        "fountain_maze" => "fxanim_zom_buried_fountain_maze_anim",
        "rocks_church" => "fxanim_zom_buried_falling_rocks_church_anim",
        "rocks_graveyard" => "fxanim_zom_buried_falling_rocks_graveyard_anim",
        "rocks_mansion" => "fxanim_zom_buried_falling_rocks_mansion_anim",
        "dogfights" => "fxanim_zom_tomb_dogfights_anim",
        "church_wires" => "fxanim_zom_tomb_church_wires_anim",
        "church_ceiling" => "fxanim_zom_tomb_church_ceiling_anim",
        "church_drain" => "fxanim_zom_tomb_church_drain_anim",
        "no_mans_wire" => "fxanim_zom_tomb_no_mans_wire_anim",
        "float_bunker" => "fxanim_zom_tomb_debris_float_bunker_anim",
        "chamber_rocks01" => "fxanim_zom_tomb_chamber_rocks01_anim",
        "chamber_rocks02" => "fxanim_zom_tomb_chamber_rocks02_anim",
        "head_fans" => "fxanim_zom_tomb_robot_head_fans_anim",
        "wires_ruins" => "fxanim_zom_tomb_wires_ruins_anim",
        "pap_ropes" => "fxanim_zom_tomb_pap_ropes_anim",
        "crane_hook" => "fxanim_zom_tomb_crane_hook_anim",
        "wirespark_med" => "fxanim_gp_wirespark_med_anim",
        "wirespark_long" => "fxanim_gp_wirespark_long_anim",
        "wirespark_med_lrg" => "fxanim_gp_wirespark_med_lrg_anim",
        "wirespark_long_lrg" => "fxanim_gp_wirespark_long_lrg_anim",
        "dryer_start" => "fxanim_zom_al_industrial_dryer_start_anim",
        "dryer_idle" => "fxanim_zom_al_industrial_dryer_idle_anim",
        "dryer_end" => "fxanim_zom_al_industrial_dryer_end_anim",
        "dryer_hide" => "fxanim_zom_al_industrial_dryer_hide_anim",
        "pulley_down" => "fxanim_zom_al_key_pulley_down_anim",
        "pulley_up" => "fxanim_zom_al_key_pulley_up_anim",
        "crane_palette" => "fxanim_zom_al_crane_palette_anim",
        "chain_hook_rotate" => "fxanim_zom_al_chain_short_hook_rotate_anim",
        "chain_hook_swing" => "fxanim_zom_al_chain_short_hook_swing_anim",
        "chain_hook_crane" => "fxanim_zom_al_chain_short_hook_crane_anim",
        "roaches" => "fxanim_gp_roaches_anim",
        "dragon_a" => "fxanim_zom_highrise_dragon_a_anim",
        "dragon_b" => "fxanim_zom_highrise_dragon_b_anim",
        "rock_slide" => "fxanim_zom_highrise_rock_slide_anim",
        "pant01_fast" => "fxanim_gp_pant01_fast_anim",
        "shirt01_fast" => "fxanim_gp_shirt01_fast_anim",
        "sheet_med" => "fxanim_gp_cloth_sheet_med_fast_anim",
        "wht_shutters" => "fxanim_zom_nuketown_shutters_anim",
        "wht_shutters02" => "fxanim_zom_nuketown_shutters02_anim",
        "win_curtains" => "fxanim_zom_curtains_anim",
        "cabinets_brwn" => "fxanim_zom_nuketown_cabinets_brwn_anim",
        "cabinets_brwn02" => "fxanim_zom_nuketown_cabinets_brwn02_anim",
        "cabinets_red" => "fxanim_zom_nuketown_cabinets_red_anim",
        "porch" => "fxanim_zom_nuketown_porch_anim",
        "roofvent" => "fxanim_gp_roofvent_small_wobble_anim",
        _ => return None,
    })
}

/// One animation of a prop: which, what starts it (nothing: the match), and
/// how long after.
#[derive(Clone, Debug, PartialEq)]
pub struct PropScene<'a> {
    pub clip: &'a str,
    pub cue: &'a str,
    pub wait: f32,
}

/// What a map's piece does by itself, as its text is made to say.
#[derive(Clone, Debug, PartialEq)]
pub enum MapProp<'a> {
    Scenes(Vec<PropScene<'a>>),
    /// Of a window, which board: how it goes up, and how it comes off.
    Board {
        window: usize,
        board: usize,
        up: &'a str,
        off: &'a str,
    },
    /// One of Mob of the Dead's dogs, counted from 0.
    Wolf(usize),
    /// Whoever that eats.
    Eaten(usize),
    /// One of Origins' generators, counted from 0.
    Generator(usize),
    /// Its Pack-a-Punch, a piece for each generator held.
    Pack,
}

pub(crate) const PACK: &str = "pack|";

/// Reads what `scenes` and `board` wrote.
pub fn map_prop(text: &str) -> Option<MapProp<'_>> {
    if let Some(which) = text.strip_prefix("wolf|") {
        return Some(MapProp::Wolf(which.parse().ok()?));
    }
    if let Some(which) = text.strip_prefix("eaten|") {
        return Some(MapProp::Eaten(which.parse().ok()?));
    }
    if let Some(which) = text.strip_prefix("generator|") {
        return Some(MapProp::Generator(which.parse().ok()?));
    }
    if text == PACK {
        return Some(MapProp::Pack);
    }
    if let Some(board) = text.strip_prefix("board|") {
        let mut parts = board.split('|');
        return Some(MapProp::Board {
            window: parts.next()?.parse().ok()?,
            board: parts.next()?.parse().ok()?,
            up: parts.next()?,
            off: parts.next()?,
        });
    }
    let scenes = text.strip_prefix("plays|")?.split(';').map(|scene| {
        let mut parts = scene.split('|');
        Some(PropScene {
            clip: parts.next()?,
            cue: parts.next()?,
            wait: parts.next()?.parse().ok()?,
        })
    });
    scenes.collect::<Option<Vec<_>>>().map(MapProp::Scenes)
}

/// In the order of `sim`'s own list.
const GENERATORS: [&str; 6] = [
    "generator_start_bunker",
    "generator_tank_trench",
    "generator_mid_trench",
    "generator_nml_right",
    "generator_nml_left",
    "generator_church",
];

/// The scenes the map's text gives a piece.
pub(crate) fn scenes(get: impl Fn(&str) -> String) -> Option<String> {
    if get("model") == "fxanim_zom_tomb_generator_pump_mod" {
        let name = get("targetname");
        let which = GENERATORS.iter().position(|g| *g == name)?;
        return Some(format!("generator|{which}"));
    }
    if get("model") == "fxanim_zom_tomb_portal_mod" {
        let side = if get("targetname") == "teleport_model" {
            "way"
        } else {
            "back"
        };
        return Some(format!(
            "plays|fxanim_zom_tomb_portal_collapse_anim||0;fxanim_zom_tomb_portal_open_anim|portal_{side}_{}|0",
            get("script_int")
        ));
    }
    for (start, tag) in [("wolfhead_", "wolf"), ("wolfrune_body_", "eaten")] {
        let name = get("targetname");
        if let Some(which) = name.strip_prefix(start) {
            return Some(format!(
                "{tag}|{}",
                which.parse::<usize>().ok()?.checked_sub(1)?
            ));
        }
    }
    let mut out = String::new();
    for i in 1..=4 {
        let Some(clip) = clip(&get(&format!("fxanim_scene_{i}"))) else {
            continue;
        };
        // Rocks come loose every so often.
        let cue = get(&format!("fxanim_waittill_{i}"));
        let wait = if i == 1 {
            get("fxanim_wait").parse().unwrap_or(0.0)
        } else {
            0.0_f32
        };
        out.push_str(if out.is_empty() { "plays|" } else { ";" });
        out.push_str(&format!("{clip}|{cue}|{wait}"));
    }
    (!out.is_empty()).then_some(out)
}

pub(crate) fn board(window: usize, board: usize, up: &str, off: &str) -> String {
    format!("board|{window}|{board}|{up}|{off}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_and_a_board_read_back() {
        let made = scenes(|key| {
            match key {
                "fxanim_scene_1" => "dogfights",
                "fxanim_wait" => "5",
                _ => "",
            }
            .to_owned()
        });
        let made = made.expect("a scene jmod knows");
        let Some(MapProp::Scenes(read)) = map_prop(&made) else {
            panic!("{made}");
        };
        assert_eq!((read.len(), read[0].cue, read[0].wait), (1, "", 5.0));
        assert_eq!(
            map_prop(&board(3, 5, "in", "out")),
            Some(MapProp::Board {
                window: 3,
                board: 5,
                up: "in",
                off: "out"
            })
        );
        assert_eq!(map_prop("misc/fire"), None);
    }
}

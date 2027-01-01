//! Draws the attack dogs, RC-XDs, Hunter Killers and zombies of the snapshot
//! as placed models, each playing the clip of what it is doing.

use bevy::prelude::*;
use render_scene::WorldScriptModelInstance;
use sim::{Creature, CreatureAnim, CreatureKind};

use super::script_model::{KILLSTREAK_TARGETNAME, scene_clip};

/// How quickly a drawn zombie turns to where its snapshot has it turned.
const TURN_SECS: f32 = 0.05;
/// How quickly an RC-XD catches up: its driver's camera would run it over.
const CAR_EASE_SECS: f32 = 0.015;
/// Farther than this from its snapshot, it is placed, not eased.
const SNAP_DISTANCE: f32 = 200.0;
/// Poses a second: enough to look smooth, and creatures in step share one.
const POSE_RATE: f32 = 120.0;

#[derive(Component)]
pub(crate) struct CreatureModel {
    source: u32,
    seq: u8,
    clip: &'static str,
    /// Seconds into the clip.
    at: f32,
    /// Where it is between the snapshots, without its clip's own travel.
    pos: Vec3,
}

struct Look {
    body: &'static str,
    head: Option<&'static str>,
    scale: f32,
}

/// The dead of each map that has its own, before those any map may have.
const ZOMBIES: &[&[Look]] = &[
    // TranZit.
    &[
        Look { body: "c_zom_zombie1_body01", head: Some("c_zom_zombie_head_a"), scale: 1.0 },
        Look { body: "c_zom_zombie2_body01", head: Some("c_zom_zombie_head_k"), scale: 1.0 },
        Look { body: "c_zom_zombie3_body01", head: Some("c_zom_zombie_head_l"), scale: 1.0 },
        Look { body: "c_zom_zombie9_body01", head: Some("c_zom_zombie_head_d"), scale: 1.0 },
        Look { body: "c_zom_zombie1_body02", head: Some("c_zom_zombie_head_n"), scale: 1.0 },
        Look { body: "c_zom_zombie2_body02", head: Some("c_zom_zombie_head_a"), scale: 1.0 },
        Look { body: "c_zom_zombie3_body02", head: Some("c_zom_zombie_head_k"), scale: 1.0 },
        Look { body: "c_zom_zombie8_body01", head: Some("c_zom_zombie_head_f"), scale: 1.0 },
        Look { body: "c_zom_zombie5_body01", head: Some("c_zom_zombie_head_l"), scale: 1.0 },
        Look { body: "c_zom_zombie3_body04", head: Some("c_zom_zombie_head_n"), scale: 1.0 },
        Look { body: "c_zom_zombie5_body02", head: Some("c_zom_zombie_head_a"), scale: 1.0 },
        Look { body: "c_zom_zombie8_body02", head: Some("c_zom_zombie_head_d2"), scale: 1.0 },
        Look { body: "c_zom_zombie2_body03", head: Some("c_zom_zombie_head_k"), scale: 1.0 },
    ],
    // Die Rise.
    &[
        Look { body: "c_zom_zombie_scientist_body", head: Some("c_zom_zombie_chinese_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_soldier_body", head: Some("c_zom_zombie_chinese_head3_helmet"), scale: 1.0 },
        Look { body: "c_zom_zombie_civ_shorts_body", head: Some("c_zom_zombie_chinese_head2"), scale: 1.0 },
        Look { body: "c_zom_zombie_civ_shorts_body2", head: Some("c_zom_zombie_chinese_head4"), scale: 1.0 },
        Look { body: "c_zom_zombie_scientist_body", head: Some("c_zom_zombie_chinese_head3"), scale: 1.0 },
        Look { body: "c_zom_zombie_soldier_body", head: Some("c_zom_zombie_chinese_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_civ_shorts_body3", head: Some("c_zom_zombie_chinese_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_civ_shorts_body4", head: Some("c_zom_zombie_chinese_head2"), scale: 1.0 },
    ],
    // Mob of the Dead.
    &[
        Look { body: "c_zom_guard_body", head: Some("c_zom_zombie_barbwire_head"), scale: 1.0 },
        Look { body: "c_zom_inmate_body1", head: Some("c_zom_zombie_hellcatraz_head"), scale: 1.0 },
        Look { body: "c_zom_inmate_body2", head: Some("c_zom_zombie_slackjaw_head"), scale: 1.0 },
        Look { body: "c_zom_guard_body", head: Some("c_zom_zombie_mask_head"), scale: 1.0 },
        Look { body: "c_zom_inmate_body1", head: Some("c_zom_zombie_barbwire_head"), scale: 1.0 },
        Look { body: "c_zom_guard_body", head: Some("c_zom_zombie_slackjaw_head"), scale: 1.0 },
        Look { body: "c_zom_inmate_body2", head: Some("c_zom_zombie_hellcatraz_head"), scale: 1.0 },
    ],
    // Buried.
    &[
        Look { body: "c_zom_zombie_buried_civilian_body1", head: Some("c_zom_zombie_buried_male_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_miner_body1", head: Some("c_zom_zombie_buried_male_head2"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_civilian_body2", head: Some("c_zom_zombie_buried_male_head3"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_sgirl_body1", head: Some("c_zom_zombie_buried_sgirl_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_civilian_body3", head: Some("c_zom_zombie_buried_male_head2"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_miner_body2", head: Some("c_zom_zombie_buried_male_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_civilian_body4", head: Some("c_zom_zombie_buried_male_head1"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_sgirl_body2", head: Some("c_zom_zombie_buried_sgirl_head2"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_civilian_body5", head: Some("c_zom_zombie_buried_male_head3"), scale: 1.0 },
        Look { body: "c_zom_zombie_buried_miner_body3", head: Some("c_zom_zombie_buried_male_head2"), scale: 1.0 },
    ],
    // Origins.
    &[
        Look { body: "c_zom_tomb_german_body_1a_nohat", head: Some("c_zom_tomb_german_head1"), scale: 1.0 },
        Look { body: "c_zom_tomb_crusader_body_1a_nohat", head: Some("c_zom_tomb_crusader_head1"), scale: 1.0 },
        Look { body: "c_zom_tomb_german_body_1b_nohat", head: Some("c_zom_tomb_german_head2"), scale: 1.0 },
        Look { body: "c_zom_tomb_crusader_body_2b_nohat", head: Some("c_zom_tomb_crusader_head2"), scale: 1.0 },
        Look { body: "c_zom_tomb_german_body_3c_nohat", head: Some("c_zom_tomb_german_head3"), scale: 1.0 },
        Look { body: "c_zom_tomb_crusader_body_1c", head: Some("c_zom_tomb_crusader_head1"), scale: 1.0 },
    ],
    // Nuketown.
    &[
        Look { body: "c_zom_dlc0_zom_haz_body1", head: Some("c_zom_dlc0_zom_head4"), scale: 1.0 },
        Look { body: "c_zom_dlc0_zom_sol_body1", head: Some("c_zom_dlc0_zom_head1"), scale: 1.0 },
        Look { body: "c_zom_dlc0_zom_solciv_body1", head: Some("c_zom_dlc0_zom_head2"), scale: 1.0 },
        Look { body: "c_zom_dlc0_zom_haz_body2", head: Some("c_zom_dlc0_zom_haz_head_mask"), scale: 1.0 },
        Look { body: "c_zom_dlc0_zom_sol_body1", head: Some("c_zom_dlc0_zom_head3"), scale: 1.0 },
        Look { body: "c_zom_dlc0_zom_solciv_body1", head: Some("c_zom_dlc0_zom_head4"), scale: 1.0 },
    ],
    // Five.
    &[
        Look { body: "c_usa_pent_zombie_militarypolice_body", head: Some("c_ger_zombie_head1"), scale: 1.0 },
        Look { body: "c_usa_pent_zombie_officeworker_body", head: Some("c_ger_zombie_head2"), scale: 1.0 },
        Look { body: "c_usa_pent_zombie_scientist_body", head: Some("c_ger_zombie_head3"), scale: 1.0 },
        Look { body: "c_usa_pent_zombie_militarypolice_body", head: Some("c_ger_zombie_head4"), scale: 1.0 },
    ],
    // Ascension.
    &[
        Look { body: "c_zom_cosmo_scientist_body", head: Some("c_zom_cosmo_scientist_head2"), scale: 1.0 },
        Look { body: "c_zom_cosmo_spetznaz_body", head: Some("c_zom_cosmo_head3_gasmask"), scale: 1.0 },
        Look { body: "c_zom_cosmo_cosmonaut_body", head: Some("c_zom_cosmo_head1"), scale: 1.0 },
        Look { body: "c_zom_cosmo_scientist_body", head: Some("c_zom_cosmo_scientist_head4"), scale: 1.0 },
        Look { body: "c_zom_cosmo_spetznaz_body", head: Some("c_zom_cosmo_head2"), scale: 1.0 },
    ],
    // Call of the Dead.
    &[
        Look { body: "c_zom_soldier_body", head: Some("c_zom_head_1"), scale: 1.0 },
        Look { body: "c_zom_barechest_body", head: Some("c_zom_head_2"), scale: 1.0 },
        Look { body: "c_zom_scuba_body", head: Some("c_zom_head_scubamask"), scale: 1.0 },
        Look { body: "c_zom_soldier_body", head: Some("c_zom_head_3"), scale: 1.0 },
        Look { body: "c_zom_barechest_body", head: Some("c_zom_head_4"), scale: 1.0 },
    ],
    // Shangri-La.
    &[
        Look { body: "c_viet_zombie_nva1_body", head: Some("c_viet_zombie_nva1_head1"), scale: 1.0 },
        Look { body: "c_viet_zombie_vc_grunt", head: Some("c_viet_zombie_vc_grunt_head"), scale: 1.0 },
        Look { body: "c_viet_zombie_female", head: Some("c_viet_zombie_female_head"), scale: 1.0 },
        Look { body: "c_viet_zombie_nva_body_alt", head: Some("c_viet_zombie_nva1_gasmask"), scale: 1.0 },
    ],
    // Moon.
    &[
        Look { body: "c_zom_moon_tech_body_shirtguts_1", head: Some("c_zom_moon_head1"), scale: 1.0 },
        Look { body: "c_zom_moon_tech_body_shirtguts_2", head: Some("c_zom_moon_head2"), scale: 1.0 },
        Look { body: "c_zom_moon_militarypolice_body_bloat", head: Some("c_zom_moon_head3"), scale: 1.0 },
        Look { body: "c_zom_moon_tech_body_shirtguts_3", head: Some("c_zom_moon_head4"), scale: 1.0 },
    ],
    // Shi No Numa.
    &[
        Look { body: "char_jap_impinf_body5z_1", head: None, scale: 1.0 },
        Look { body: "char_jap_impinf_body5z_2", head: None, scale: 1.0 },
    ],
    &[
        Look { body: "c_ger_honorguard_body1", head: Some("c_ger_zombie_head1"), scale: 1.0 },
        Look { body: "c_ger_honorguard_body2", head: Some("c_ger_zombie_head2"), scale: 1.0 },
        Look { body: "c_ger_honorguard_body2", head: Some("c_ger_zombie_head3"), scale: 1.0 },
        Look { body: "c_ger_honorguard_body2", head: Some("c_ger_zombie_head4"), scale: 1.0 },
        Look { body: "c_zom_garbageman_body", head: Some("c_zom_garbageman_head"), scale: 1.0 },
        Look { body: "c_zom_ger_body1", head: Some("c_zom_ger_head"), scale: 1.0 },
        Look { body: "c_zom_secunityguard_body", head: Some("c_zom_secunityguard_head"), scale: 1.0 },
        Look { body: "c_zom_worker_body", head: Some("c_zom_worker_head"), scale: 1.0 },
    ],
];

/// The models a kind can wear, best first.
fn looks(kind: CreatureKind) -> &'static [Look] {
    const fn plain(body: &'static str) -> Look {
        Look { body, head: None, scale: 1.0 }
    }
    const DOG: &[Look] = &[plain("german_shepherd")];
    const HOUND: &[Look] = &[plain("zombie_wolf"), plain("german_shepherd")];
    const CAR: &[Look] = &[
        plain("t5_veh_rcbomb_axis"),
        plain("t5_veh_rcbomb_allies"),
        plain("veh_t6_drone_rcxd"),
    ];
    // A Little Bird no longer than an arm stands in for BO2's drone.
    const DRONE: &[Look] = &[
        plain("veh_t6_drone_hunterkiller"),
        Look { body: "vehicle_little_bird_armed", head: None, scale: 0.12 },
    ];
    // Only its light is seen: a model none can see bears it.
    const LIGHT: Look = Look { body: "zombie_skull", head: None, scale: 0.001 };
    // In `sim::PowerUp`'s order.
    const POWER_UP: &[Look] = &[
        plain("zombie_ammocan"),
        plain("zombie_skull"),
        plain("zombie_x2_icon"),
        plain("zombie_bomb"),
        plain("zombie_carpenter"),
        plain("zombie_firesale"),
        plain("zombie_pickup_minigun"),
        plain("zombie_pickup_perk_bottle"),
        plain("zombie_pickup_bonfire"),
        plain("zombie_teddybear"),
        plain("zombie_lander_crashed"),
        plain("rv_vehicle_zombie_minecart"),
        plain("t5_bh_bomb_world"),
        plain("p_glo_electrical_transformer"),
        plain("p_rus_electric_switch_stop"),
        plain("p_rus_clock_lrg"),
        plain("p_zom_monitor_csm_screen_on"),
        plain("p_zom_monitor_csm_screen_logo"),
        plain("p_zom_fuse"),
        plain("p_zom_vril_device"),
        plain("p_zom_vodka_bottle"),
        plain("p_zom_ice_chunk_03"),
        plain("p_zom_minisub"),
        plain("weapon_usa_tesla"),
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        plain("t5_weapon_ballistic_knife_blade"),
        // What the vulture finds, and a gravestone.
        plain("p6_zm_perk_vulture_ammo"),
        plain("p6_zm_perk_vulture_points"),
        plain("ch_tombstone1"),
        LIGHT,
        plain("c_zom_mech_claw"),
        LIGHT,
        // What players build and put down.
        plain("p6_anim_zm_buildable_turbine"),
        plain("p6_anim_zm_buildable_turret"),
        plain("p6_anim_zm_buildable_etrap"),
        plain("p6_anim_zm_buildable_tramplesteam"),
        plain("t6_wpn_zmb_subwoofer"),
        plain("t6_wpn_zmb_chopper"),
        // Where a screecher dug under a green light.
        plain("p6_zm_screecher_hole"),
        // The drawings of guns on Buried.
        plain("zombie_chalk_870mcs_zm"),
        plain("zombie_chalk_an94_zm"),
        plain("zombie_chalk_svu_zm"),
        plain("zombie_chalk_tazer_knuckles_zm"),
        plain("zombie_chalk_ak74u_zm"),
        plain("zombie_chalk_pdw57_zm"),
        // Origins' giant robots, by what their soles are like.
        plain("veh_t6_dlc_zm_robot_0"),
        plain("veh_t6_dlc_zm_robot_0"),
        plain("veh_t6_dlc_zm_robot_0"),
        plain("veh_t6_dlc_zm_robot_0"),
        plain("veh_t6_dlc_zm_robot_0"),
        plain("veh_t6_dlc_zm_robot_1"),
        plain("veh_t6_dlc_zm_robot_1"),
        plain("veh_t6_dlc_zm_robot_1"),
        plain("veh_t6_dlc_zm_robot_1"),
        plain("veh_t6_dlc_zm_robot_1"),
        plain("veh_t6_dlc_zm_robot_2"),
        plain("veh_t6_dlc_zm_robot_2"),
        plain("veh_t6_dlc_zm_robot_2"),
        plain("veh_t6_dlc_zm_robot_2"),
        plain("veh_t6_dlc_zm_robot_2"),
        // What the staffs leave, and the lights of their quest.
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        plain("veh_t6_dlc_zm_biplane"),
        plain("p6_zm_tm_shovel"),
        plain("p6_zm_tm_dig_mound"),
        plain("t6_wpn_sniper_ballista_world"),
        plain("t6_wpn_zmb_mc96_world"),
        plain("t6_wpn_shotty_870mcs_world"),
        plain("t6_wpn_sniper_dsr50_world"),
        plain("t6_wpn_shotty_srm1216_world"),
        plain("t6_wpn_smg_ak74u_world"),
        plain("t6_wpn_shotty_ksg_world"),
        plain("t6_wpn_smg_mp40_world"),
        plain("t6_wpn_ar_stg44_world"),
        plain("p6_zm_tm_orb_fire"),
        plain("p6_zm_tm_orb_wind"),
        plain("p6_zm_tm_orb_lightning"),
        plain("p6_zm_tm_orb_ice"),
        plain("p6_zm_tm_note_rock_01_anim"),
        LIGHT,
        LIGHT,
        plain("veh_t6_dlc_zm_quadrotor"),
        plain("p6_zm_tm_quadrotor_stand"),
        plain("p6_zm_tm_blood_power_up"),
        plain("p6_zm_tm_soul_box"),
        plain("p6_zm_tm_challenge_box"),
        plain("t6_wpn_ar_scarh_world"),
        plain("t6_wpn_ar_galil_world"),
        plain("t6_wpn_zmb_perk_bottle_doubletap_world"),
        LIGHT,
        plain("p6_zm_tm_tablet_muddy"),
        plain("p6_zm_tm_tablet"),
        LIGHT,
        plain("p6_zm_tm_staff_holder"),
        plain("p_rus_alarm_button"),
        plain("veh_t6_dlc_zm_biplane"),
        plain("p6_zm_bu_gallows"),
        plain("p6_zm_bu_guillotine"),
        plain("p6_zm_bu_ether_amplifier"),
        plain("p6_zm_bu_ether_amplifier_dmg"),
        plain("p6_zm_bu_lantern_silver_on"),
        plain("p6_zm_bu_sign_tunnel_lunger"),
        plain("p6_zm_bu_sign_tunnel_consumption"),
        plain("p6_zm_bu_sign_tunnel_bone"),
        plain("p6_zm_bu_sign_tunnel_ground"),
        plain("p6_zm_bu_sign_tunnel_dry"),
        plain("p6_zm_bu_sign_tunnel_lunger_code"),
        plain("p6_zm_bu_sign_tunnel_consump_code"),
        plain("p6_zm_bu_sign_tunnel_bone_code"),
        plain("p6_zm_bu_sign_tunnel_ground_code"),
        plain("p6_zm_bu_sign_tunnel_dry_code"),
        plain("p6_zm_bu_bulb_puzzle_machine"),
        plain("p6_zm_bu_button"),
        plain("p6_zm_bu_maze_switch_blue"),
        plain("p6_zm_bu_maze_switch_green"),
        plain("p6_zm_bu_maze_switch_red"),
        plain("p6_zm_bu_maze_switch_yellow"),
        plain("p6_zm_bu_target"),
        LIGHT,
        LIGHT,
        LIGHT,
        plain("p6_zm_hr_lion_statue_ball"),
        plain("p6_anim_zm_buildable_tramplesteam"),
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
        LIGHT,
    ];
    const CRAWLER: &[Look] =
        &[Look { body: "c_zom_quad_body", head: Some("c_zom_quad_head"), scale: 1.0 }];
    const BURNER: &[Look] =
        &[Look { body: "c_viet_zombie_napalm", head: Some("c_viet_zombie_napalm_head"), scale: 1.0 }];
    const ASTRONAUT: &[Look] = &[Look {
        body: "c_zom_moon_pressure_suit_body_zombie",
        head: Some("c_zom_moon_pressure_suit_helm"),
        scale: 1.0,
    }];
    const SHRIEKER: &[Look] =
        &[Look { body: "c_viet_zombie_sonic_body", head: Some("c_viet_zombie_sonic_head"), scale: 1.0 }];
    // Calm, then angry.
    const DIRECTOR: &[Look] =
        &[plain("c_zom_george_romero_light_fb"), plain("c_zom_george_romero_zombiefied_fb")];
    const TURNED: &[Look] =
        &[Look { body: "c_usa_pent_ciaagent_body", head: Some("c_zom_head_human"), scale: 1.0 }];
    const THIEF: &[Look] = &[plain("c_zom_electrician_body")];
    const MONKEY: &[Look] = &[plain("c_zombie_monkey"), plain("c_zom_monkey_01"), plain("c_zom_monkey_02"), plain("c_zom_monkey_03")];
    // With his helmet, then without.
    const BRUTUS: &[Look] = &[
        Look { body: "c_zom_cellbreaker_fb", head: Some("c_zom_cellbreaker_helmet"), scale: 1.0 },
        plain("c_zom_cellbreaker_fb"),
    ];
    const SCREECHER: &[Look] = &[plain("c_zom_screecher_fb")];
    const AVOGADRO: &[Look] = &[plain("c_zom_avagadro_fb")];
    const GHOST: &[Look] = &[plain("c_zom_zombie_buried_ghost_woman_fb")];
    const SLOTH: &[Look] = &[plain("c_zom_buried_sloth_fb")];
    const LEAPER: &[Look] =
        &[Look { body: "c_zom_leaper_body", head: Some("c_zom_leaper_head"), scale: 1.0 }];
    const PANZER: &[Look] = &[
        plain("c_zom_mech_body"),
    ];
    match kind {
        CreatureKind::Brutus => BRUTUS,
        CreatureKind::Leaper => LEAPER,
        CreatureKind::Panzer => PANZER,
        CreatureKind::Screecher => SCREECHER,
        CreatureKind::Avogadro => AVOGADRO,
        CreatureKind::Ghost => GHOST,
        CreatureKind::Sloth => SLOTH,
        CreatureKind::Director => DIRECTOR,
        CreatureKind::Turned => TURNED,
        CreatureKind::Monkey => MONKEY,
        CreatureKind::Thief => THIEF,
        CreatureKind::Small => ZOMBIES[ZOMBIES.len() - 1],
        CreatureKind::Astronaut => ASTRONAUT,
        CreatureKind::Burner => BURNER,
        CreatureKind::Shrieker => SHRIEKER,
        CreatureKind::Dog => DOG,
        CreatureKind::HellHound => HOUND,
        CreatureKind::RcXd => CAR,
        CreatureKind::HunterKiller => DRONE,
        CreatureKind::Zombie => ZOMBIES[ZOMBIES.len() - 1],
        CreatureKind::PowerUp => POWER_UP,
        CreatureKind::Crawler => CRAWLER,
    }
}

fn clips(kind: CreatureKind, anim: CreatureAnim) -> &'static [&'static str] {
    match kind {
        CreatureKind::Dog | CreatureKind::HellHound => match anim {
            CreatureAnim::Attack | CreatureAnim::RunAttack => &["german_shepherd_run_attack"],
            CreatureAnim::Death => &["german_shepherd_death_front"],
            CreatureAnim::Idle | CreatureAnim::Rise => &["german_shepherd_attackidle_bark"],
            _ => &["german_shepherd_run"],
        },
        CreatureKind::Zombie => match anim {
            // The idle clips only add to another; these stand on their own.
            CreatureAnim::Idle => &["ai_zombie_taunts_4", "ai_zombie_taunts_7", "ai_zombie_taunts_9"],
            CreatureAnim::Walk | CreatureAnim::LightWalk => &[
                "ai_zombie_walk_v1",
                "ai_zombie_walk_v2",
                "ai_zombie_walk_v3",
                "ai_zombie_walk_v4",
                "ai_zombie_walk_v6",
                "ai_zombie_walk_v7",
            ],
            CreatureAnim::Run | CreatureAnim::LightRun => &["ai_zombie_run_v1", "ai_zombie_run_v2", "ai_zombie_run_v3"],
            CreatureAnim::Sprint | CreatureAnim::LightSprint | CreatureAnim::Skid => &["ai_zombie_sprint_v1", "ai_zombie_sprint_v2"],
            CreatureAnim::Attack | CreatureAnim::RunAttack | CreatureAnim::Reach => &["ai_zombie_attack_v1", "ai_zombie_attack_v2", "ai_zombie_attack_v4"],
            CreatureAnim::Death => &["ai_zombie_death_v1", "ai_zombie_death_v2"],
            CreatureAnim::Rise => &["ai_zombie_traverse_ground_v1_walk", "ai_zombie_traverse_ground_v2_walk"],
            CreatureAnim::Tear => &["ai_zombie_boardtear_m_1", "ai_zombie_boardtear_l_2", "ai_zombie_boardtear_r_3"],
            CreatureAnim::Climb | CreatureAnim::Vault | CreatureAnim::Leap | CreatureAnim::Drop => &["ai_zombie_traverse_v1", "ai_zombie_traverse_v2"],
            _ => &[],
        },
        _ => &[],
    }
}

fn loops(anim: CreatureAnim) -> bool {
    anim.goes_on()
}

/// Where the clip has the body `share` of the way through, beside where the
/// host has it: the host moves a climber evenly from end to end, and leaves
/// the dead where they fell.
fn carried(clip: &assets::dobj::AnimClip, anim: CreatureAnim, share: f32) -> Vec3 {
    let at = |t: f32| Vec3::from_array(clip.abs_delta_trans(t));
    match anim {
        CreatureAnim::Death | CreatureAnim::Stumble | CreatureAnim::Sink => at(share),
        CreatureAnim::Climb | CreatureAnim::Vault | CreatureAnim::Leap => at(share) - at(1.0) * share,
        CreatureAnim::Rise => at(share) - at(1.0),
        _ => Vec3::ZERO,
    }
}

fn loaded(assets: &assets::MapXModelSceneCatalog, name: &str) -> bool {
    matches!(
        assets.get_name(name),
        Some(
            assets::MapXModelSceneAsset::Iw4(_)
                | assets::MapXModelSceneAsset::Iw5(_)
                | assets::MapXModelSceneAsset::T5(_)
        )
    )
}

/// Has a map's own piece wear another of its models, if it is there.
pub(crate) fn wear(assets: &assets::MapXModelSceneCatalog, fixture: &mut WorldScriptModelInstance, model: String) {
    if loaded(assets, &model) {
        fixture.dobj_state = assets::dobj::DObjSemanticState::bind_pose(model.clone(), 2, 1);
        fixture.current_model = assets::MapXModelAssetKey(model);
    }
}

/// What the power changes of a Black Ops map: the machines light up and the
/// stage curtain draws back.
/// Whether a machine of Mob of the Dead is among those with power.
fn wakes(model: &str, fed: u16) -> bool {
    use sim::zombies_map::ZombiePerk as P;
    let sells = [
        ("jugg", P::Juggernog),
        ("sleight", P::SpeedCola),
        ("doubletap", P::DoubleTap),
        ("ads", P::Deadshot),
        ("cherry", P::ElectricCherry),
    ];
    sells.iter().find(|(name, _)| model.contains(name)).is_none_or(|(_, perk)| fed & perk.bit() != 0)
}

pub(crate) fn power_fixtures(
    presented: Option<Res<net::PresentedSnapshot>>,
    assets: Option<Res<assets::MapXModelSceneCatalog>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    time: Res<Time>,
    mut since: Local<Option<f32>>,
    mut fixtures: Query<&mut WorldScriptModelInstance, Without<CreatureModel>>,
) {
    const CURTAIN: &str = "o_zombie_theatre_curtain";
    let snapshot = presented.as_ref().and_then(|p| p.snapshot());
    let zombies = snapshot.and_then(|s| s.meta.zombies.as_ref());
    let alert = zombies.map_or(1, |z| z.alert);
    // Die Rise's lifts keep their doors open, but for when they want to go.
    const DOORS: &str = "v_zombie_elevator_doors_open";
    const TELLS: &str = "v_zombie_elevator_doors_jugg_trying_to_close";
    let clip = |name: &str| xanims.as_ref().and_then(|x| scene_clip(&x.0, name));
    if let (Some(zombies), Some(_)) = (zombies, clip(DOORS)) {
        for mut lift in fixtures.iter_mut().filter(|f| f.current_model.0 == "p6_anim_zm_hr_elevator_common") {
            let at = lift.transform.translation;
            let here = |deck: &sim::DeckView| (deck.at[0] - at.x).hypot(deck.at[1] - at.y) < 8.0;
            let tells = zombies.decks.iter().position(here).is_some_and(|i| zombies.leaving >> i & 1 != 0);
            let (name, share) = match clip(TELLS).filter(|_| tells) {
                Some(shut) => (TELLS, (time.elapsed_secs() / shut.duration().max(0.01)).fract()),
                None => (DOORS, 0.999),
            };
            lift.dobj_state =
                assets::dobj::DObjSemanticState::one_leaf(lift.current_model.0.clone(), name.to_owned(), 2, 1, share);
        }
    }
    let (Some(assets), true) = (assets, zombies.is_some_and(|z| z.black_ops && z.power)) else {
        *since = None;
        return;
    };
    if since.is_none() {
        let machines: Vec<_> = fixtures
            .iter()
            .map(|f| f.current_model.0.clone())
            .filter(|m| m.starts_with("zombie_vending") || m.starts_with("zombie_theater"))
            .map(|m| (loaded(&assets, &format!("{m}_on")), m))
            .collect();
        if std::env::var_os("JMOD_ZOMBIE_MODELS").is_some() {
            let bodies: Vec<_> = assets.names().filter(|n| n.starts_with("c_") || n.starts_with("char_")).collect();
            diag::info!(World, "zombies: bodies loaded: {bodies:?}");
            for name in xanims.iter().flat_map(|x| x.0.names()).filter(|n| n.contains("zombie") || n.starts_with("ch_")) {
                if let Some(clip) = xanims.as_ref().and_then(|x| scene_clip(&x.0, name)) {
                    let end = clip.abs_delta_trans(1.0);
                    let marks: Vec<_> = clip.notifies.iter().map(|n| (n.name.clone(), n.time)).collect();
                    let secs = clip.duration();
                    let pace = end[0].hypot(end[1]) / secs.max(0.01);
                    diag::info!(World, "clip {name} {secs:.2}s {pace:.1}u/s end {end:?} {marks:?}");
                }
            }
        }
        diag::info!(World, "zombies: power on; machines with a lit model: {machines:?}");
    }
    let on_for = time.elapsed_secs() - *since.get_or_insert(time.elapsed_secs());
    for mut fixture in &mut fixtures {
        let model = &fixture.current_model.0;
        if ["zombie_vending_", "p6_zm_vending_", "p6_zm_tm_vending_"].iter().any(|kind| model.starts_with(kind))
            && !model.ends_with("_on")
            && zombies.is_some_and(|z| z.wolves.is_empty() || wakes(model, z.shocked))
        {
            let lit = format!("{}_on", model.trim_end_matches("_off"));
            if loaded(&assets, &lit) {
                fixture.dobj_state = assets::dobj::DObjSemanticState::bind_pose(lit.clone(), 2, 1);
                fixture.current_model = assets::MapXModelAssetKey(lit);
            }
        } else if let Some(shown) = model.strip_prefix("p_zom_pent_defcon_sign_0") {
            let sign = format!("p_zom_pent_defcon_sign_0{}", alert.clamp(1, 5));
            if !sign.ends_with(shown) && loaded(&assets, &sign) {
                fixture.dobj_state = assets::dobj::DObjSemanticState::bind_pose(sign.clone(), 2, 1);
                fixture.current_model = assets::MapXModelAssetKey(sign);
            }
        } else if model == "zombie_zapper_cagelight" {
            let lit = "zombie_zapper_cagelight_green";
            if loaded(&assets, lit) {
                fixture.dobj_state = assets::dobj::DObjSemanticState::bind_pose(lit.to_owned(), 2, 1);
                fixture.current_model = assets::MapXModelAssetKey(lit.to_owned());
            }
        } else if model == "zombie_theater_curtain"
            && let Some(clip) = xanims.as_ref().and_then(|x| scene_clip(&x.0, CURTAIN))
        {
            let share = (on_for / clip.duration().max(0.01)).min(0.999);
            fixture.dobj_state =
                assets::dobj::DObjSemanticState::one_leaf(model.clone(), CURTAIN.to_owned(), 2, 1, share);
        }
    }
}

/// Black Ops 2's mystery box: its lid swings up for whoever pays and falls
/// shut after.
pub(crate) fn box_lids(
    presented: Option<Res<net::PresentedSnapshot>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    time: Res<Time>,
    mut swung: Local<Vec<([f32; 2], bool, f32)>>,
    mut fixtures: Query<&mut WorldScriptModelInstance, Without<CreatureModel>>,
) {
    const BOXES: [&str; 3] = ["p6_anim_zm_magic_box", "p6_anim_zm_al_magic_box", "p6_anim_zm_tm_magic_box"];
    let zombies = presented.as_ref().and_then(|p| p.snapshot()).and_then(|s| s.meta.zombies.as_ref());
    let (Some(xanims), Some(view)) = (xanims, zombies.filter(|z| z.black_ops_2)) else {
        swung.clear();
        return;
    };
    let now = time.elapsed_secs();
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 24.0;
    if let Some([x, y, _]) = view.box_open {
        match swung.iter_mut().find(|(at, ..)| near(*at, [x, y])) {
            Some(lid) if !lid.1 => (lid.1, lid.2) = (true, now),
            Some(_) => {}
            None => swung.push(([x, y], true, now)),
        }
    }
    for lid in swung.iter_mut().filter(|lid| lid.1) {
        if !view.box_open.is_some_and(|[x, y, _]| near(lid.0, [x, y])) {
            (lid.1, lid.2) = (false, now);
        }
    }
    if swung.is_empty() {
        return;
    }
    for mut fixture in &mut fixtures {
        if !BOXES.contains(&fixture.current_model.0.as_str()) {
            continue;
        }
        let here = [fixture.transform.translation.x, fixture.transform.translation.y];
        let Some((_, open, since)) = swung.iter().find(|(lid, ..)| near(*lid, here)) else {
            continue;
        };
        let name = if *open { "o_zombie_magic_box_open" } else { "o_zombie_magic_box_close" };
        if let Some(clip) = scene_clip(&xanims.0, name) {
            let share = ((now - since) / clip.duration().max(0.01)).min(0.999);
            fixture.dobj_state = assets::dobj::DObjSemanticState::one_leaf(
                fixture.current_model.0.clone(),
                name.to_owned(),
                2,
                1,
                share,
            );
        }
    }
}

/// Who comes for Origins' generators.
const CRUSADER: Look =
    Look { body: "c_zom_tomb_crusader_body_zc", head: Some("c_zom_tomb_crusader_headz"), scale: 1.0 };

/// The body for `creature` among those this match has.
fn look_of(assets: &assets::MapXModelSceneCatalog, creature: &Creature) -> Option<(&'static Look, bool)> {
    if creature.kind == CreatureKind::PowerUp {
        let look = looks(creature.kind).get(usize::from(creature.look))?;
        return loaded(assets, look.body).then_some((look, false));
    }
    let zombie = matches!(creature.kind, CreatureKind::Zombie | CreatureKind::Small);
    if zombie && creature.look == sim::CRUSADER && loaded(assets, CRUSADER.body) {
        return Some((&CRUSADER, true));
    }
    let sets = if zombie { ZOMBIES } else { &[looks(creature.kind)] };
    let have = sets
        .iter()
        .map(|set| set.iter().filter(|look| loaded(assets, look.body)).collect::<Vec<_>>())
        .find(|have| !have.is_empty())?;
    // Zombies mix; the rest take the best.
    let pick = match creature.kind {
        _ if zombie => usize::from(creature.look) % have.len().max(1),
        CreatureKind::Director | CreatureKind::Brutus => usize::from(creature.look & 1) % have.len().max(1),
        CreatureKind::Monkey => creature.id as usize % have.len().max(1),
        _ => 0,
    };
    let look = have.get(pick).copied()?;
    Some((look, look.head.is_some_and(|head| loaded(assets, head))))
}

/// The first of the giant robots' looks.
const ROBOTS: u8 = 60;

/// What Origins' machine wears, and the bit that says it is off.
const PLATES: [(u8, &str, &str); 7] = [
    (1, "c_zom_mech_faceplate", "j_helmet"),
    (2, "c_zom_mech_powersupply_cap", "tag_powersupply"),
    (4, "c_zom_mech_armor_knee_left", "j_knee_attach_le"),
    (8, "c_zom_mech_armor_knee_right", "j_knee_attach_ri"),
    (16, "c_zom_mech_armor_shoulder_left", "j_shoulderarmor_le"),
    (32, "c_zom_mech_armor_shoulder_right", "j_shoulderarmor_ri"),
    (64, "c_zom_mech_claw", "tag_claw"),
];

fn state_of(
    look: &Look,
    worn: u8,
    with_head: bool,
    clip: Option<(&'static str, f32)>,
    revision: u32,
) -> assets::dobj::DObjSemanticState {
    use assets::dobj::{DObjModelDescriptor, DObjSemanticState};
    let mut state = match clip {
        Some((clip, time)) => {
            DObjSemanticState::one_leaf(look.body.to_owned(), clip.to_owned(), revision, 1, time)
        }
        None => DObjSemanticState::bind_pose(look.body.to_owned(), revision, 1),
    };
    if let Some(head) = look.head.filter(|_| with_head) {
        state.composition.models.push(DObjModelDescriptor {
            model: head.to_owned(),
            parent_model: Some(0),
            attach_tag: Some(if head == "c_zom_cellbreaker_helmet" { "j_head" } else { "j_spine4" }.to_owned()),
            ignore_collision: true,
        });
    }
    if look.body.starts_with("veh_t6_dlc_zm_robot_") {
        let (hatch, open) = match worn.wrapping_sub(ROBOTS) % 5 {
            0 => (None, false),
            n => (Some("le").filter(|_| n % 2 == 1).or(Some("ri")), n > 2),
        };
        for side in ["le", "ri"] {
            let own = hatch == Some(side);
            let tag = format!("tag_attach_hatch_{side}");
            let mut wears = |model: &str| {
                state.composition.models.push(DObjModelDescriptor {
                    model: model.to_owned(),
                    parent_model: Some(0),
                    attach_tag: Some(tag.clone()),
                    ignore_collision: true,
                });
            };
            if !(own && open) {
                wears("veh_t6_dlc_zm_robot_foot_hatch");
            }
            if own {
                wears("veh_t6_dlc_zm_robot_foot_hatch_lights");
            }
        }
    }
    if look.body == "c_zom_mech_body" {
        let on = PLATES.iter().filter(|(bit, ..)| worn & bit == 0);
        state.composition.models.extend(on.map(|(_, model, tag)| DObjModelDescriptor {
            model: (*model).to_owned(),
            parent_model: Some(0),
            attach_tag: Some((*tag).to_owned()),
            ignore_collision: true,
        }));
    }
    if look.body.starts_with("c_zom_george_romero") {
        state.composition.models.push(DObjModelDescriptor {
            model: "t5_weapon_engineer_club".to_owned(),
            parent_model: Some(0),
            attach_tag: Some("tag_weapon_right".to_owned()),
            ignore_collision: true,
        });
    }
    state
}

#[allow(clippy::type_complexity)]
pub(crate) fn sync_creatures(
    mut commands: Commands,
    presented: Option<Res<net::PresentedSnapshot>>,
    assets: Option<Res<assets::MapXModelSceneCatalog>>,
    xanims: Option<Res<assets::PreparedXAnims>>,
    time: Res<Time>,
    mut existing: Query<(Entity, &mut CreatureModel, &mut WorldScriptModelInstance, &mut Transform)>,
) {
    let snapshot = presented.as_ref().and_then(|p| p.snapshot());
    let (Some(snapshot), Some(assets)) = (snapshot, assets) else {
        for (entity, ..) in &existing {
            commands.entity(entity).despawn();
        }
        return;
    };
    let creatures = &snapshot.meta.creatures;
    let zombies = snapshot.meta.zombies.as_ref().filter(|z| z.black_ops);
    let source_of = |c: &Creature| sim::killstreak_model_source(sim::CREATURE_MODEL_KIND, c.id);
    for (entity, model, ..) in &existing {
        if !creatures.iter().any(|c| source_of(c) == model.source) {
            commands.entity(entity).despawn();
        }
    }
    let decks = snapshot.meta.zombies.as_ref().map_or(&[][..], |z| &z.decks);
    for creature in creatures {
        let source = source_of(creature);
        // On a bus they turn with it.
        let rides = decks.iter().any(|d| {
            let off = |i: usize| d.at[i] - creature.origin[i];
            off(0).hypot(off(1)) < 450.0 && off(2).abs() < 250.0
        });
        let entnum = snapshot
            .meta
            .script_movers
            .iter()
            .find(|m| m.id.to_wire() == source)
            .and_then(|m| u16::try_from(m.state.number).ok());
        let Some(entnum) = entnum else {
            continue;
        };
        let Some((look, with_head)) = look_of(&assets, creature) else {
            static MISSING: std::sync::Once = std::sync::Once::new();
            MISSING.call_once(|| {
                diag::warn!(World, "creatures: no model loaded for {:?}; not drawn", creature.kind);
            });
            continue;
        };
        let own = zombies.and_then(|z| {
            let pick = if z.black_ops_2 { sim::zombie_clips::clip_2 } else { sim::zombie_clips::clip };
            pick(creature.kind, creature.anim, creature.look, creature.anim_seq)
        });
        let options = clips(creature.kind, creature.anim);
        let clip = own.map_or_else(
            || options.get(usize::from(creature.look) % options.len().max(1)).copied().unwrap_or(""),
            |own| own.name,
        );
        let info = (!clip.is_empty())
            .then(|| scene_clip(&xanims.as_ref()?.0, clip))
            .flatten();
        let pose = |at: f32| {
            let duration = info.as_ref()?.duration().max(0.01);
            let at = (at * POSE_RATE).round() / POSE_RATE;
            let share = at / duration;
            Some((clip, if loops(creature.anim) { share.fract() } else { share.min(0.999) }))
        };
        let travel = |at: f32| {
            let info = info.as_ref()?;
            let share = (at / info.duration().max(0.01)).min(0.999);
            // The robots' clips have their whole way in them.
            if creature.kind == CreatureKind::PowerUp && (ROBOTS..ROBOTS + 15).contains(&creature.look) {
                return Some(Vec3::from_array(info.abs_delta_trans(share)));
            }
            Some(carried(info, creature.anim, (at / info.duration().max(0.01)).min(0.999)))
        };
        let car = creature.kind == CreatureKind::RcXd;
        let glides = presented.as_ref().and_then(|p| p.glide().creature(creature.id)).filter(|_| !car);
        let (origin, angles) = glides.unwrap_or((creature.origin, [creature.angles[0], creature.angles[1], 0.0]));
        let pos = Vec3::from_array(origin);
        // A power-up turns on the spot.
        let spin = if creature.kind == CreatureKind::PowerUp && creature.look < 10 { time.elapsed_secs_wrapped() * 2.0 } else { 0.0 };
        let rotation = Quat::from_rotation_z(angles[1].to_radians() + spin)
            * Quat::from_rotation_y(angles[0].to_radians());
        let small = if creature.kind == CreatureKind::Small { 0.3 } else { 1.0 };
        let scale = Vec3::splat(look.scale * small);
        let held = existing.iter_mut().find(|(_, model, ..)| model.source == source);
        if let Some((_, mut model, mut owner, mut transform)) = held {
            if model.clip != clip || model.seq != creature.anim_seq {
                model.clip = clip;
                model.seq = creature.anim_seq;
                model.at = 0.0;
            } else {
                model.at += time.delta_secs();
            }
            owner.dobj_state = state_of(look, creature.look, with_head, pose(model.at), source);
            owner.gentity_number = Some(entnum);
            owner.lighting_origin = [creature.origin[0], creature.origin[1], creature.origin[2] + 24.0];
            if model.pos.distance(pos) < SNAP_DISTANCE {
                let k = |secs: f32| 1.0 - (-time.delta_secs() / secs).exp();
                model.pos = if car { model.pos.lerp(pos, k(CAR_EASE_SECS)) } else { pos };
                // Walkers turn on their heel; all else turns as it is turned.
                let turn = if car {
                    k(CAR_EASE_SECS)
                } else if creature.kind.walks() && !rides {
                    k(TURN_SECS)
                } else {
                    1.0
                };
                transform.rotation = transform.rotation.slerp(rotation, turn);
            } else {
                model.pos = pos;
                transform.rotation = rotation;
            }
            let carry = travel(model.at).unwrap_or_default();
            transform.translation = model.pos + transform.rotation * carry;
            // About to go: it blinks.
            let fading = creature.kind == CreatureKind::PowerUp && creature.anim == CreatureAnim::Run;
            transform.scale = if fading && time.elapsed_secs_wrapped() * 3.0 % 1.0 > 0.6 {
                Vec3::splat(0.001)
            } else {
                scale
            };
            continue;
        }
        // Everyone starts somewhere else in their walk.
        let at = if loops(creature.anim) { (creature.id % 16) as f32 * 0.11 } else { 0.0 };
        let transform = Transform::from_translation(pos).with_rotation(rotation).with_scale(scale);
        commands.spawn((
            CreatureModel { source, seq: creature.anim_seq, clip, at, pos },
            transform,
            Visibility::Inherited,
            WorldScriptModelInstance {
                id: assets::ScriptModelId::from_source_ordinal(source),
                authority_owner: None,
                current_model: assets::MapXModelAssetKey(look.body.to_owned()),
                transform,
                lighting_origin: creature.origin,
                dobj_state: state_of(look, creature.look, with_head, pose(at), source),
                metadata: assets::ScriptModelMetadata {
                    targetname: KILLSTREAK_TARGETNAME.to_owned(),
                    ..Default::default()
                },
                gentity_number: Some(entnum),
            },
        ));
    }
}

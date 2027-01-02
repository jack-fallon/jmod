//! The clips Black Ops' zombies, hounds and crawlers move by. Their bodies go
//! as far as the clip carries them, and a swing lands when the clip says so,
//! so the host and every client pick from the same lists.

use crate::creatures::{CreatureAnim, CreatureKind};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub name: &'static str,
    pub ms: i32,
    /// Units a second.
    pub speed: f32,
    /// When it hurts whoever is in reach, or takes hold of a board; 0: not.
    pub hits: [i32; 2],
}

const fn go(name: &'static str, ms: i32, speed: f32) -> Clip {
    Clip {
        name,
        ms,
        speed,
        hits: [0, 0],
    }
}

const fn act(name: &'static str, ms: i32, hits: [i32; 2]) -> Clip {
    Clip {
        name,
        ms,
        speed: 0.0,
        hits,
    }
}

const WALK: [Clip; 8] = [
    go("ai_zombie_walk_v1", 4_133, 37.6),
    go("ai_zombie_walk_v2", 3_133, 39.0),
    go("ai_zombie_walk_v3", 3_567, 37.5),
    go("ai_zombie_walk_v4", 2_867, 47.7),
    go("ai_zombie_walk_v6", 4_200, 22.9),
    go("ai_zombie_walk_v7", 3_433, 23.0),
    go("ai_zombie_walk_v8", 3_900, 27.4),
    go("ai_zombie_walk_v9", 4_400, 26.1),
];
const RUN: [Clip; 5] = [
    go("ai_zombie_walk_fast_v1", 2_733, 65.4),
    go("ai_zombie_walk_fast_v2", 2_467, 80.8),
    go("ai_zombie_walk_fast_v3", 2_267, 78.5),
    go("ai_zombie_run_v2", 2_233, 108.3),
    go("ai_zombie_run_v4", 2_467, 94.4),
];
const SPRINT: [Clip; 2] = [
    go("ai_zombie_sprint_v1", 2_133, 142.1),
    go("ai_zombie_sprint_v2", 1_967, 139.4),
];
const SKID: [Clip; 1] = [go("ai_zombie_caveslide_traverse", 2_967, 299.6)];
const ATTACK: [Clip; 7] = [
    act("ai_zombie_attack_v1", 1_800, [833, 1_300]),
    act("ai_zombie_attack_forward_v1", 2_333, [967, 1_400]),
    act("ai_zombie_attack_v6", 2_333, [100, 1_633]),
    act("ai_zombie_walk_attack_v1", 1_067, [200, 0]),
    act("ai_zombie_walk_attack_v2", 1_567, [933, 0]),
    act("ai_zombie_walk_attack_v3", 1_233, [467, 0]),
    act("ai_zombie_walk_attack_v4", 1_467, [633, 0]),
];
const RUN_ATTACK: [Clip; 3] = [
    Clip {
        name: "ai_zombie_run_attack_v1",
        ms: 700,
        speed: 104.9,
        hits: [467, 0],
    },
    Clip {
        name: "ai_zombie_run_attack_v2",
        ms: 733,
        speed: 85.9,
        hits: [167, 0],
    },
    Clip {
        name: "ai_zombie_run_attack_v3",
        ms: 933,
        speed: 92.1,
        hits: [100, 0],
    },
];
const TEAR: [Clip; 9] = [
    act("ai_zombie_boardtear_m_1", 3_133, [1_867, 0]),
    act("ai_zombie_boardtear_l_2", 2_567, [1_200, 0]),
    act("ai_zombie_boardtear_r_3", 2_500, [1_200, 0]),
    act("ai_zombie_boardtear_m_3", 2_833, [1_067, 0]),
    act("ai_zombie_boardtear_l_5", 2_633, [1_400, 0]),
    act("ai_zombie_boardtear_r_2", 2_500, [1_300, 0]),
    act("ai_zombie_boardtear_m_5", 2_833, [1_400, 0]),
    act("ai_zombie_boardtear_l_6", 2_500, [1_100, 0]),
    act("ai_zombie_boardtear_r_6", 2_667, [1_333, 0]),
];
const REACH: [Clip; 2] = [
    act("ai_zombie_window_attack_arm_l_out", 2_267, [300, 1_500]),
    act("ai_zombie_window_attack_arm_r_out", 2_833, [367, 2_233]),
];
const CLIMB: [Clip; 2] = [
    act("ai_zombie_traverse_v1", 1_933, [0, 0]),
    act("ai_zombie_traverse_v2", 1_467, [0, 0]),
];
const VAULT: [Clip; 1] = [act("ai_zombie_traverse_v5", 1_567, [0, 0])];
const LEAP: [Clip; 2] = [
    act("ai_zombie_traverse_v6", 1_133, [0, 0]),
    act("ai_zombie_traverse_v7", 1_400, [0, 0]),
];
const DROP: [Clip; 1] = [act("ai_zombie_jump_down_120", 1_300, [0, 0])];
const DEATH: [Clip; 2] = [
    act("ai_zombie_death_v1", 2_000, [0, 0]),
    act("ai_zombie_death_v2", 2_267, [0, 0]),
];
const RISE: [Clip; 1] = [act("ai_zombie_traverse_ground_v2_walk", 2_633, [0, 0])];
const TAUNT: [Clip; 3] = [
    act("ai_zombie_taunts_4", 4_300, [0, 0]),
    act("ai_zombie_taunts_7", 1_467, [0, 0]),
    act("ai_zombie_taunts_9", 1_767, [0, 0]),
];

const HOUND_RUN: [Clip; 1] = [go("zombie_dog_run", 2_000, 362.1)];
const HOUND_ATTACK: [Clip; 1] = [act("zombie_dog_run_attack", 1_500, [300, 0])];
const HOUND_DEATH: [Clip; 1] = [act("zombie_dog_death_front", 1_167, [0, 0])];
const HOUND_IDLE: [Clip; 1] = [act("zombie_dog_attackidle_bark", 1_200, [0, 0])];

const CRAWL: [Clip; 5] = [
    go("ai_zombie_quad_crawl_run", 8_033, 54.0),
    go("ai_zombie_quad_crawl_run_2", 2_700, 60.2),
    go("ai_zombie_quad_crawl_run_3", 2_367, 65.0),
    go("ai_zombie_quad_crawl_run_4", 2_333, 78.7),
    go("ai_zombie_quad_crawl_run_5", 3_133, 63.7),
];
const CRAWL_FAST: [Clip; 3] = [
    go("ai_zombie_quad_crawl_sprint", 6_367, 81.6),
    go("ai_zombie_quad_crawl_sprint_2", 2_533, 128.4),
    go("ai_zombie_quad_crawl_sprint_3", 1_533, 152.2),
];
const CRAWL_ATTACK: [Clip; 6] = [
    act("ai_zombie_quad_attack", 1_200, [500, 0]),
    act("ai_zombie_quad_attack_2", 1_267, [467, 0]),
    act("ai_zombie_quad_attack_3", 1_467, [600, 0]),
    act("ai_zombie_quad_attack_4", 867, [367, 0]),
    act("ai_zombie_quad_attack_5", 1_067, [700, 0]),
    act("ai_zombie_quad_attack_6", 1_467, [667, 0]),
];
const CRAWL_DEATH: [Clip; 3] = [
    act("ai_zombie_quad_death", 1_467, [0, 0]),
    act("ai_zombie_quad_death_2", 1_067, [0, 0]),
    act("ai_zombie_quad_death_4", 1_533, [0, 0]),
];
const CRAWL_IDLE: [Clip; 1] = [act("ai_zombie_quad_idle", 17_767, [0, 0])];
const CRAWL_CLIMB: [Clip; 1] = [act("ai_zombie_traverse_v3", 3_567, [0, 0])];
const CRAWL_DROP: [Clip; 1] = [act("ai_zombie_quad_jump_down_128", 1_500, [0, 0])];

const BURN_WALK: [Clip; 3] = [
    go("ai_zombie_napalm_run_01", 3_933, 40.2),
    go("ai_zombie_napalm_run_02", 4_000, 38.8),
    go("ai_zombie_napalm_run_03", 4_600, 36.7),
];
/// Swelling up, at twice the pace it was made in.
const BURN_SWELL: [Clip; 1] = [act("ai_zombie_napalm_attack_01", 1_000, [0, 0])];
const BURN_DEATH: [Clip; 1] = [act("ai_zombie_napalm_death_01", 533, [0, 0])];
const SHRIEK_RUN: [Clip; 3] = [
    go("ai_zombie_sonic_run_01", 1_833, 177.2),
    go("ai_zombie_sonic_run_02", 1_667, 206.3),
    go("ai_zombie_sonic_run_03", 1_800, 224.8),
];
const SHRIEK: [Clip; 3] = [
    act("ai_zombie_sonic_attack_01", 3_133, [700, 0]),
    act("ai_zombie_sonic_attack_02", 2_533, [600, 0]),
    act("ai_zombie_sonic_attack_03", 2_667, [1_000, 0]),
];
const SHRIEK_DEATH: [Clip; 2] = [
    act("ai_zombie_sonic_death_02", 467, [0, 0]),
    act("ai_zombie_sonic_death_03", 1_000, [0, 0]),
];

const LIGHT_WALK: [Clip; 4] = [
    go("ai_zombie_walk_moon_v1", 7_500, 27.3),
    go("ai_zombie_walk_moon_v2", 3_133, 39.0),
    go("ai_zombie_walk_moon_v3", 3_833, 38.2),
    go("ai_zombie_walk_moon_v4", 2_867, 47.7),
];
const LIGHT_RUN: [Clip; 4] = [
    go("ai_zombie_run_moon_v1", 2_233, 108.3),
    go("ai_zombie_run_moon_v2", 2_533, 87.7),
    go("ai_zombie_run_moon_v3", 3_467, 62.9),
    go("ai_zombie_run_moon_v4", 2_167, 103.2),
];
const LIGHT_SPRINT: [Clip; 4] = [
    go("ai_zombie_sprint_moon_v1", 2_133, 142.1),
    go("ai_zombie_sprint_moon_v2", 2_933, 75.9),
    go("ai_zombie_sprint_moon_v3", 1_900, 148.8),
    go("ai_zombie_sprint_moon_v4", 3_333, 75.4),
];
const ASTRO_WALK: [Clip; 1] = [go("ai_zombie_astro_walk_moon_v1", 8_400, 17.8)];
/// Takes hold, then butts at the second mark.
const ASTRO_GRAB: [Clip; 1] = [act("ai_zombie_astro_headbutt", 2_367, [1_567, 2_000])];

const DIRECTOR_IDLE: [Clip; 1] = [act("ai_zombie_boss_idle_a_coast", 5_833, [0, 0])];
const DIRECTOR_WALK: [Clip; 1] = [go("ai_zombie_boss_walk_slow_coast", 5_333, 30.8)];
const DIRECTOR_LEAVE: [Clip; 1] = [go("ai_zombie_boss_walk_a_coast", 2_967, 78.2)];
const DIRECTOR_SPRINT: [Clip; 1] = [go("ai_zombie_boss_sprint_a_coast", 2_633, 197.1)];
const DIRECTOR_ATTACK: [Clip; 4] = [
    act(
        "ai_zombie_boss_attack_multiswing_a_coast",
        2_833,
        [500, 1_767],
    ),
    act(
        "ai_zombie_boss_attack_multiswing_b_coast",
        2_667,
        [267, 1_733],
    ),
    act(
        "ai_zombie_boss_attack_swing_overhead_coast",
        1_333,
        [433, 0],
    ),
    act("ai_zombie_boss_attack_swing_swipe_coast", 2_000, [533, 0]),
];
const DIRECTOR_RUN_ATTACK: [Clip; 2] = [
    Clip {
        name: "ai_zombie_boss_attack_running_coast",
        ms: 2_367,
        speed: 169.9,
        hits: [1_333, 0],
    },
    Clip {
        name: "ai_zombie_boss_attack_sprinting_coast",
        ms: 2_033,
        speed: 185.5,
        hits: [1_100, 0],
    },
];
/// Shouts at the first mark, strikes the ground at the second.
const DIRECTOR_RAGE: [Clip; 2] = [
    act("ai_zombie_boss_enrage_start_coast", 4_733, [733, 3_567]),
    act("ai_zombie_boss_enrage_start_a_coast", 5_833, [233, 3_800]),
];
const DIRECTOR_RISE: [Clip; 1] = [act("ai_zombie_boss_emerge_from_water", 7_133, [0, 0])];
const DIRECTOR_SINK: [Clip; 1] = [act("ai_zombie_boss_return_to_water", 7_133, [0, 0])];
const DIRECTOR_SLAM: [Clip; 1] = [act("ai_zombie_boss_run_hitground_coast", 767, [400, 0])];
const DIRECTOR_STUMBLE: [Clip; 1] = [act("ai_zombie_boss_stumble_coast", 7_200, [0, 0])];
/// Shaken by a current.
const STUN_2: [Clip; 5] = [
    act("ai_zombie_afterlife_stun_a", 1_500, [0, 0]),
    act("ai_zombie_afterlife_stun_b", 1_500, [0, 0]),
    act("ai_zombie_afterlife_stun_c", 1_500, [0, 0]),
    act("ai_zombie_afterlife_stun_d", 1_500, [0, 0]),
    act("ai_zombie_afterlife_stun_e", 1_500, [0, 0]),
];
const DIRECTOR_CALM: [Clip; 1] = [act("ai_zombie_boss_sprint_2_walk_coast", 1_733, [0, 0])];

const MONKEY_IDLE: [Clip; 3] = [
    act("ai_zombie_monkey_taunt_01", 2_933, [0, 0]),
    act("ai_zombie_monkey_taunt_02", 1_733, [0, 0]),
    act("ai_zombie_monkey_taunt_04", 3_000, [0, 0]),
];
const MONKEY_RUN: [Clip; 2] = [
    go("ai_zombie_monkey_run_01", 1_800, 117.7),
    go("ai_zombie_monkey_run_02", 1_900, 111.9),
];
const MONKEY_SPRINT: [Clip; 4] = [
    go("ai_zombie_monkey_sprint_01", 1_067, 168.6),
    go("ai_zombie_monkey_sprint_02", 1_100, 163.8),
    go("ai_zombie_monkey_sprint_03", 2_000, 165.3),
    go("ai_zombie_monkey_sprint_04", 2_333, 141.8),
];
const MONKEY_ATTACK: [Clip; 7] = [
    act("ai_zombie_monkey_attack_01", 1_467, [467, 767]),
    act("ai_zombie_monkey_attack_02", 2_067, [333, 567]),
    act("ai_zombie_monkey_attack_03", 2_533, [667, 1_100]),
    act("ai_zombie_monkey_attack_04", 2_000, [567, 1_233]),
    act("ai_zombie_monkey_attack_05", 2_400, [567, 0]),
    act("ai_zombie_monkey_attack_06", 1_467, [600, 0]),
    act("ai_zombie_monkey_attack_07", 1_333, [533, 0]),
];
const MONKEY_POUND: [Clip; 4] = [
    act("ai_zombie_monkey_groundpound_01", 2_667, [1_267, 0]),
    act("ai_zombie_monkey_groundpound_02", 2_667, [1_033, 0]),
    act("ai_zombie_monkey_groundpound_03", 2_133, [1_033, 0]),
    act("ai_zombie_monkey_groundpound_04", 2_867, [1_133, 0]),
];
const MONKEY_BEAT: [Clip; 3] = [
    act("ai_zombie_monkey_attack_perks_front", 2_000, [0, 0]),
    act("ai_zombie_monkey_attack_perks_left", 2_000, [0, 0]),
    act("ai_zombie_monkey_attack_perks_right", 2_000, [0, 0]),
];
const MONKEY_DEATH: [Clip; 3] = [
    act("ai_zombie_monkey_death_01", 1_400, [0, 0]),
    act("ai_zombie_monkey_death_02", 1_067, [0, 0]),
    act("ai_zombie_monkey_death_03", 1_267, [0, 0]),
];

const THIEF_WALK: [Clip; 1] = [go("ai_zombie_electrician_walk", 2_300, 61.7)];
const THIEF_RUN: [Clip; 1] = [go("ai_zombie_electrician_run_v2", 2_333, 211.7)];
const THIEF_SLOWER: [Clip; 1] = [go("ai_zombie_simianaut_run_man", 1_333, 172.4)];
const THIEF_SPRINT: [Clip; 1] = [go("ai_zombie_electrician_run", 2_333, 298.0)];
const THIEF_IDLE: [Clip; 1] = [go("ai_zombie_tech_idle_base", 33, 0.0)];
const THIEF_GRAB: [Clip; 1] = [act("ai_zombie_tech_grab", 1_167, [367, 700])];
const THIEF_TAUNT: [Clip; 2] = [
    act("ai_zombie_tech_taunt_a", 1_867, [0, 0]),
    act("ai_zombie_tech_taunt_b", 2_267, [0, 0]),
];
const THIEF_DEATH: [Clip; 2] = [
    act("ai_zombie_tech_death_fallbackward", 1_500, [0, 0]),
    act("ai_zombie_tech_death_fallforward", 1_333, [0, 0]),
];

const TURNED_REACT: [Clip; 1] = [act("ai_zombie_humangun_react", 1_333, [0, 0])];
const TURNED_RUN: [Clip; 2] = [
    go("ai_zombie_humangun_run_a", 1_767, 176.4),
    go("ai_zombie_humangun_run_b", 1_700, 232.4),
];
const TURNED_DEATH: [Clip; 1] = [act("ch_dazed_a_death", 2_133, [0, 0])];

// Black Ops 2's own.
const BRUTUS_IDLE: [Clip; 1] = [act("ai_zombie_cellbreaker_idle_a", 5833, [0, 0])];
const BRUTUS_WALK: [Clip; 1] = [go("ai_zombie_cellbreaker_walk_a", 3667, 24.0)];
const BRUTUS_RUN: [Clip; 4] = [
    go("ai_zombie_cellbreaker_run_a", 2233, 155.0),
    go("ai_zombie_cellbreaker_run_b", 2233, 155.0),
    go("ai_zombie_cellbreaker_run_c", 2233, 155.0),
    go("ai_zombie_cellbreaker_run_d", 2233, 155.0),
];
const BRUTUS_SPRINT: [Clip; 2] = [
    go("ai_zombie_cellbreaker_sprint_a", 2133, 176.0),
    go("ai_zombie_cellbreaker_sprint_b", 2133, 176.0),
];
const BRUTUS_ATTACK: [Clip; 3] = [
    act("ai_zombie_cellbreaker_attack_swingleft", 1000, [400, 0]),
    act(
        "ai_zombie_cellbreaker_attack_swingright_a",
        1667,
        [267, 1100],
    ),
    act("ai_zombie_cellbreaker_attack_swingright_b", 1000, [267, 0]),
];
const BRUTUS_DEATH: [Clip; 1] = [act("ai_zombie_cellbreaker_death", 1333, [0, 0])];
const BRUTUS_RISE: [Clip; 1] = [act("ai_zombie_cellbreaker_spawn", 1000, [0, 0])];
const BRUTUS_GAS: [Clip; 1] = [act("ai_zombie_cellbreaker_gasattack", 1167, [800, 0])];
const BRUTUS_LOCK: [Clip; 1] = [act(
    "ai_zombie_cellbreaker_lock_perkmachine",
    1633,
    [633, 1400],
)];
const BRUTUS_SMASH: [Clip; 2] = [
    act("ai_zombie_cellbreaker_boardsmash_a", 1933, [667, 0]),
    act("ai_zombie_cellbreaker_boardsmash_b", 2000, [733, 0]),
];
const BRUTUS_STUMBLE: [Clip; 1] = [act("ai_zombie_cellbreaker_stumble_running", 1400, [0, 0])];
const LEAPER_RUN: [Clip; 2] = [
    go("ai_zombie_leaper_run_f", 1700, 224.0),
    go("ai_zombie_leaper_run_bounce", 833, 278.0),
];
const LEAPER_ATTACK: [Clip; 2] = [
    act("ai_zombie_leaper_attack_v1", 1167, [433, 0]),
    act("ai_zombie_leaper_attack_v2", 1233, [567, 0]),
];
const LEAPER_DEATH: [Clip; 2] = [
    act("ai_zombie_leaper_death_v1", 767, [0, 0]),
    act("ai_zombie_leaper_death_v2", 1600, [0, 0]),
];
const LEAPER_RISE: [Clip; 1] = [act("ai_zombie_leaper_elevator_from_ceiling", 1633, [0, 0])];
const SCREECHER_RUN: [Clip; 4] = [
    go("ai_zombie_screecher_run", 667, 292.0),
    go("ai_zombie_screecher_run_bounce", 667, 292.0),
    go("ai_zombie_screecher_run_hop", 667, 292.0),
    go("ai_zombie_screecher_run_zigzag", 667, 292.0),
];
const SCREECHER_PULL: [Clip; 1] = [act("ai_zombie_screecher_headpull", 3167, [833, 2333])];
const SCREECHER_FAIL: [Clip; 1] = [act("ai_zombie_screecher_headpull_fail", 1100, [0, 0])];
const SCREECHER_RISE: [Clip; 1] = [act("ai_zombie_screecher_traverse_ground_v1", 1333, [0, 0])];
const SCREECHER_SINK: [Clip; 1] = [act("ai_zombie_screecher_burrow_into_ground", 2400, [0, 0])];
const SCREECHER_COWER: [Clip; 1] = [go("ai_zombie_screecher_cower_v1", 5067, 0.0)];
const SCREECHER_DEATH: [Clip; 1] = [act("ai_zombie_screecher_death_v1", 233, [0, 0])];
const AVOGADRO_IDLE: [Clip; 1] = [go("ai_zombie_avogadro_idle_v1", 10000, 0.0)];
const AVOGADRO_WALK: [Clip; 1] = [go("ai_zombie_avogadro_walk_v1", 2500, 46.0)];
const AVOGADRO_RUN: [Clip; 1] = [go("ai_zombie_avogadro_run_v1", 2333, 71.0)];
const AVOGADRO_SPRINT: [Clip; 1] = [go("ai_zombie_avogadro_sprint_v1", 1833, 186.0)];
const AVOGADRO_ATTACK: [Clip; 1] = [act("ai_zombie_avogadro_melee_attack_v1", 1333, [600, 0])];
const AVOGADRO_BOLT: [Clip; 1] = [act("ai_zombie_avogadro_ranged_attack_v1", 667, [467, 0])];
const AVOGADRO_HOLD: [Clip; 1] = [act("ai_zombie_avogadro_ranged_attack_v1_loop", 933, [0, 0])];
const AVOGADRO_END: [Clip; 1] = [act("ai_zombie_avogadro_ranged_attack_v1_end", 1000, [0, 0])];
const AVOGADRO_PAIN: [Clip; 1] = [act("ai_zombie_avogadro_pain_med", 567, [0, 0])];
const AVOGADRO_RISE: [Clip; 1] = [act("ai_zombie_avogadro_arrival", 2833, [0, 0])];
const AVOGADRO_SINK: [Clip; 1] = [act("ai_zombie_avogadro_exit", 4167, [0, 0])];
const SLOTH_IDLE: [Clip; 1] = [go("ai_zombie_sloth_idle", 15333, 0.0)];
const SLOTH_WALK: [Clip; 1] = [go("ai_zombie_sloth_walk", 5133, 75.0)];
const SLOTH_RUN: [Clip; 1] = [go("ai_zombie_sloth_run", 2900, 222.0)];
const SLOTH_CHARGE: [Clip; 1] = [go("ai_zombie_sloth_run_berserk", 2067, 322.0)];
const SLOTH_ATTACK: [Clip; 4] = [
    act("ai_zombie_sloth_attack_v1", 767, [0, 0]),
    act("ai_zombie_sloth_attack_v2", 1000, [0, 0]),
    act("ai_zombie_sloth_attack_v3", 833, [0, 0]),
    act("ai_zombie_sloth_attack_v4", 1000, [0, 0]),
];
const SLOTH_COWER: [Clip; 1] = [act("ai_zombie_sloth_idle_cower", 8667, [0, 0])];
const SLOTH_PAIN: [Clip; 1] = [act("ai_zombie_sloth_pain", 1000, [0, 0])];
const SLOTH_DRINK: [Clip; 1] = [act("ai_zombie_sloth_drinkbooze", 3167, [0, 0])];
const SLOTH_AIM: [Clip; 1] = [act("ai_zombie_sloth_drinkbooze_aim", 1000, [0, 0])];
const SLOTH_EAT: [Clip; 1] = [act("ai_zombie_sloth_eatcandy", 1833, [0, 0])];
const SLOTH_CRASH: [Clip; 1] = [act("ai_zombie_sloth_hit_wall", 4833, [0, 0])];
const SLOTH_CYCLE: [Clip; 1] = [act("ai_zombie_sloth_cycle_powerup", 7667, [0, 0])];
const GHOST_IDLE: [Clip; 1] = [go("ai_zombie_ghost_idle", 3000, 0.0)];
const GHOST_WALK: [Clip; 1] = [go("ai_zombie_ghost_walk", 7467, 29.0)];
const GHOST_SPRINT: [Clip; 1] = [go("ai_zombie_ghost_supersprint", 1000, 153.0)];
const GHOST_ATTACK: [Clip; 1] = [act("ai_zombie_ghost_pointdrain", 4333, [1833, 0])];
const GHOST_DEATH: [Clip; 2] = [
    act("ai_zombie_ghost_float_death", 667, [0, 0]),
    act("ai_zombie_ghost_float_death_b", 667, [0, 0]),
];
const GHOST_RISE: [Clip; 1] = [act("ai_zombie_ghost_spawn", 2000, [0, 0])];
const PANZER_IDLE: [Clip; 1] = [go("ai_zombie_mech_idle", 18167, 0.0)];
const PANZER_WALK: [Clip; 1] = [go("ai_zombie_mech_walk_basic", 5167, 29.0)];
const PANZER_RUN: [Clip; 1] = [go("ai_zombie_mech_run", 2400, 163.0)];
const PANZER_SPRINT: [Clip; 1] = [go("ai_zombie_mech_sprint", 2000, 195.0)];
const PANZER_ATTACK: [Clip; 2] = [
    act("ai_zombie_mech_melee_a", 1500, [500, 0]),
    act("ai_zombie_mech_melee_b", 1000, [433, 0]),
];
const PANZER_RUN_ATTACK: [Clip; 1] = [act("ai_zombie_mech_run_melee", 800, [433, 0])];
const PANZER_RISE: [Clip; 1] = [act("ai_zombie_mech_arrive", 3333, [1300, 0])];
const PANZER_FLAME: [Clip; 1] = [act("ai_zombie_mech_ft_sweep", 3000, [167, 2833])];
const PANZER_CLAW: [Clip; 1] = [act(
    "ai_zombie_mech_grapple_intro_sprint_to_aim_5",
    667,
    [400, 0],
)];
const PANZER_PAIN: [Clip; 1] = [act("ai_zombie_mech_faceplate_pain", 1000, [0, 0])];
const PANZER_STUNNED: [Clip; 1] = [act("ai_zombie_mech_stunned", 2500, [0, 0])];
const PANZER_DEATH: [Clip; 1] = [act("ai_zombie_mech_death", 2000, [1767, 0])];
const PANZER_SINK: [Clip; 1] = [act("ai_zombie_mech_exit", 3833, [0, 0])];

// Where Black Ops 2's dead move otherwise.
const WALK_2: [Clip; 7] = [
    go("ai_zombie_walk_v1", 4_133, 37.6),
    go("ai_zombie_walk_v2", 3_133, 39.0),
    go("ai_zombie_walk_v3", 3_567, 37.5),
    go("ai_zombie_walk_v4", 2_867, 47.7),
    go("ai_zombie_walk_v6", 4_200, 22.9),
    go("ai_zombie_walk_v7", 3_433, 23.0),
    go("ai_zombie_walk_v9", 4_400, 26.1),
];
const RUN_2: [Clip; 3] = [
    go("ai_zombie_run_v2", 2_233, 108.3),
    go("ai_zombie_run_v3", 2_167, 103.2),
    go("ai_zombie_run_v4", 2_467, 94.4),
];
const TEAR_2: [Clip; 9] = [
    act("ai_zombie_boardtear_aligned_m_1_pull", 1_167, [100, 0]),
    act("ai_zombie_boardtear_aligned_l_2_pull", 1_433, [67, 0]),
    act("ai_zombie_boardtear_aligned_r_3_pull", 1_700, [100, 0]),
    act("ai_zombie_boardtear_aligned_m_3_pull", 1_700, [100, 0]),
    act("ai_zombie_boardtear_aligned_l_5_pull", 1_667, [133, 0]),
    act("ai_zombie_boardtear_aligned_r_2_pull", 1_433, [67, 0]),
    act("ai_zombie_boardtear_aligned_m_5_pull", 1_667, [133, 0]),
    act("ai_zombie_boardtear_aligned_l_6_pull", 1_467, [33, 0]),
    act("ai_zombie_boardtear_aligned_r_6_pull", 1_467, [33, 0]),
];
const DROP_2: [Clip; 1] = [act("ai_zombie_jump_down_127", 1_300, [0, 0])];
const DEATH_2: [Clip; 3] = [
    act("ch_dazed_a_death", 2_133, [0, 0]),
    act("ch_dazed_b_death", 2_667, [0, 0]),
    act("ch_dazed_d_death", 4_500, [0, 0]),
];
const RISE_2: [Clip; 2] = [
    act("ai_zombie_traverse_ground_v2_walk_alta", 3_033, [0, 0]),
    act("ai_zombie_traverse_ground_climbout_fast", 4_667, [0, 0]),
];

fn list_2(kind: CreatureKind, anim: CreatureAnim) -> &'static [Clip] {
    use CreatureAnim as A;
    if kind != CreatureKind::Zombie {
        return list(kind, anim);
    }
    match anim {
        A::Walk => &WALK_2,
        A::Run => &RUN_2,
        A::Tear => &TEAR_2,
        A::Drop => &DROP_2,
        A::Death => &DEATH_2,
        A::Rise => &RISE_2,
        A::Stumble => &STUN_2,
        _ => list(kind, anim),
    }
}

fn list(kind: CreatureKind, anim: CreatureAnim) -> &'static [Clip] {
    use CreatureAnim as A;
    match kind {
        CreatureKind::Zombie => match anim {
            A::Idle => &TAUNT,
            A::Walk => &WALK,
            A::Run => &RUN,
            A::Sprint => &SPRINT,
            A::Attack => &ATTACK,
            A::RunAttack => &RUN_ATTACK,
            A::Death => &DEATH,
            A::Rise => &RISE,
            A::Tear => &TEAR,
            A::Reach => &REACH,
            A::Climb => &CLIMB,
            A::Vault => &VAULT,
            A::Leap => &LEAP,
            A::Drop => &DROP,
            A::LightWalk => &LIGHT_WALK,
            A::LightRun => &LIGHT_RUN,
            A::LightSprint => &LIGHT_SPRINT,
            A::Skid => &SKID,
            _ => &TAUNT,
        },
        CreatureKind::Small => list(CreatureKind::Zombie, anim),
        CreatureKind::Turned => match anim {
            A::Reach | A::Idle => &TURNED_REACT,
            A::Death => &TURNED_DEATH,
            A::Run | A::Sprint | A::Walk => &TURNED_RUN,
            _ => list(CreatureKind::Zombie, anim),
        },
        CreatureKind::Director => match anim {
            A::Idle => &DIRECTOR_IDLE,
            A::Walk => &DIRECTOR_WALK,
            A::Run => &DIRECTOR_LEAVE,
            A::Sprint => &DIRECTOR_SPRINT,
            A::Attack => &DIRECTOR_ATTACK,
            A::RunAttack => &DIRECTOR_RUN_ATTACK,
            A::Reach => &DIRECTOR_RAGE,
            A::Rise => &DIRECTOR_RISE,
            A::Slam => &DIRECTOR_SLAM,
            A::Stumble => &DIRECTOR_STUMBLE,
            A::Sink => &DIRECTOR_SINK,
            A::Calm => &DIRECTOR_CALM,
            _ => list(CreatureKind::Zombie, anim),
        },
        CreatureKind::Thief => match anim {
            A::Walk => &THIEF_WALK,
            A::Run => &THIEF_RUN,
            A::LightRun => &THIEF_SLOWER,
            A::Sprint => &THIEF_SPRINT,
            A::Attack | A::RunAttack => &THIEF_GRAB,
            A::Reach => &THIEF_TAUNT,
            A::Death => &THIEF_DEATH,
            _ => &THIEF_IDLE,
        },
        CreatureKind::Monkey => match anim {
            A::Walk | A::Run => &MONKEY_RUN,
            A::Sprint => &MONKEY_SPRINT,
            A::Attack | A::RunAttack => &MONKEY_ATTACK,
            A::Slam => &MONKEY_POUND,
            A::Reach => &MONKEY_BEAT,
            A::Death => &MONKEY_DEATH,
            _ => &MONKEY_IDLE,
        },
        CreatureKind::Crawler => match anim {
            A::Idle => &CRAWL_IDLE,
            A::Sprint => &CRAWL_FAST,
            A::Attack | A::RunAttack | A::Tear | A::Reach => &CRAWL_ATTACK,
            A::Death => &CRAWL_DEATH,
            A::Climb | A::Vault | A::Leap => &CRAWL_CLIMB,
            A::Drop | A::Rise => &CRAWL_DROP,
            _ => &CRAWL,
        },
        CreatureKind::Burner => match anim {
            A::Idle | A::Walk | A::Run | A::Sprint => &BURN_WALK,
            A::Reach => &BURN_SWELL,
            A::Death => &BURN_DEATH,
            _ => list(CreatureKind::Zombie, anim),
        },
        CreatureKind::Astronaut => match anim {
            A::Reach => &ASTRO_GRAB,
            A::Death => &BURN_DEATH,
            _ => &ASTRO_WALK,
        },
        CreatureKind::Shrieker => match anim {
            A::Walk | A::Run | A::Sprint => &SHRIEK_RUN,
            A::Reach => &SHRIEK,
            A::Death => &SHRIEK_DEATH,
            _ => list(CreatureKind::Zombie, anim),
        },
        CreatureKind::Brutus => match anim {
            A::Idle => &BRUTUS_IDLE,
            A::Walk => &BRUTUS_WALK,
            A::Sprint => &BRUTUS_SPRINT,
            A::Attack | A::RunAttack => &BRUTUS_ATTACK,
            A::Death => &BRUTUS_DEATH,
            A::Rise => &BRUTUS_RISE,
            A::Reach => &BRUTUS_GAS,
            A::Slam => &BRUTUS_LOCK,
            A::Tear => &BRUTUS_SMASH,
            A::Stumble => &BRUTUS_STUMBLE,
            _ => &BRUTUS_RUN,
        },
        CreatureKind::Leaper => match anim {
            A::Attack | A::RunAttack => &LEAPER_ATTACK,
            A::Death => &LEAPER_DEATH,
            A::Rise => &LEAPER_RISE,
            _ => &LEAPER_RUN,
        },
        CreatureKind::Screecher => match anim {
            A::Reach => &SCREECHER_PULL,
            A::Stumble => &SCREECHER_FAIL,
            A::Rise => &SCREECHER_RISE,
            A::Sink => &SCREECHER_SINK,
            A::Idle => &SCREECHER_COWER,
            A::Death => &SCREECHER_DEATH,
            _ => &SCREECHER_RUN,
        },
        CreatureKind::Avogadro => match anim {
            A::Idle => &AVOGADRO_IDLE,
            A::Walk => &AVOGADRO_WALK,
            A::Sprint => &AVOGADRO_SPRINT,
            A::Attack | A::RunAttack => &AVOGADRO_ATTACK,
            A::Reach => &AVOGADRO_BOLT,
            A::Calm => &AVOGADRO_HOLD,
            A::Slam => &AVOGADRO_END,
            A::Stumble => &AVOGADRO_PAIN,
            A::Rise => &AVOGADRO_RISE,
            A::Sink | A::Death => &AVOGADRO_SINK,
            _ => &AVOGADRO_RUN,
        },
        CreatureKind::Sloth => match anim {
            A::Idle => &SLOTH_IDLE,
            A::Walk => &SLOTH_WALK,
            A::Sprint => &SLOTH_CHARGE,
            A::Attack | A::RunAttack => &SLOTH_ATTACK,
            A::Calm => &SLOTH_COWER,
            A::Stumble => &SLOTH_PAIN,
            A::Reach => &SLOTH_DRINK,
            A::Vault => &SLOTH_AIM,
            A::Tear => &SLOTH_EAT,
            A::Slam => &SLOTH_CRASH,
            A::Sink => &SLOTH_CYCLE,
            _ => &SLOTH_RUN,
        },
        CreatureKind::Ghost => match anim {
            A::Idle => &GHOST_IDLE,
            A::Sprint => &GHOST_SPRINT,
            A::Attack | A::RunAttack => &GHOST_ATTACK,
            A::Death => &GHOST_DEATH,
            A::Rise => &GHOST_RISE,
            _ => &GHOST_WALK,
        },
        CreatureKind::Panzer => match anim {
            A::Idle => &PANZER_IDLE,
            A::Walk => &PANZER_WALK,
            A::Sprint => &PANZER_SPRINT,
            A::Attack => &PANZER_ATTACK,
            A::RunAttack => &PANZER_RUN_ATTACK,
            A::Rise => &PANZER_RISE,
            A::Slam => &PANZER_FLAME,
            A::Reach => &PANZER_CLAW,
            A::Stumble => &PANZER_PAIN,
            A::Calm => &PANZER_STUNNED,
            A::Death => &PANZER_DEATH,
            A::Sink => &PANZER_SINK,
            _ => &PANZER_RUN,
        },
        CreatureKind::HellHound => match anim {
            A::Attack | A::RunAttack => &HOUND_ATTACK,
            A::Death => &HOUND_DEATH,
            A::Idle => &HOUND_IDLE,
            _ => &HOUND_RUN,
        },
        _ => &[],
    }
}

/// The clip a creature looking like `look` plays for `anim` the `seq`th time.
/// Its way of walking stays its own; what it does once varies.
pub fn clip(kind: CreatureKind, anim: CreatureAnim, look: u8, seq: u8) -> Option<&'static Clip> {
    pick(list(kind, anim), anim, look, seq)
}

/// The same of Black Ops 2's.
pub fn clip_2(kind: CreatureKind, anim: CreatureAnim, look: u8, seq: u8) -> Option<&'static Clip> {
    if kind == CreatureKind::PowerUp {
        return gear(look, anim);
    }
    pick(list_2(kind, anim), anim, look, seq)
}

/// What players put down: the turbine, the steam trample and the chopper move.
fn gear(look: u8, anim: CreatureAnim) -> Option<&'static Clip> {
    use CreatureAnim as A;
    const TURBINE: [Clip; 3] = [
        go("o_zombie_buildable_turbine_fullpower", 5167, 0.0),
        go("o_zombie_buildable_turbine_halfpower", 8833, 0.0),
        go("o_zombie_buildable_turbine_neardeath", 16667, 0.0),
    ];
    const TRAMPLE: [Clip; 3] = [
        act("o_zombie_buildable_tramplesteam_reset", 7967, [0, 0]),
        go("o_zombie_buildable_tramplesteam_compressed_idle", 1967, 0.0),
        act("o_zombie_buildable_tramplesteam_launch", 467, [0, 0]),
    ];
    // Each robot's own way: over the hills, across, and off.
    const ROBOTS: [[Clip; 3]; 3] = [
        [
            act("ai_zombie_giant_robot_walk_nml_intro", 18_333, [0, 0]),
            act("ai_zombie_giant_robot_walk_nml", 67_167, [0, 0]),
            act("ai_zombie_giant_robot_walk_nml_outtro", 21_100, [0, 0]),
        ],
        [
            act("ai_zombie_giant_robot_walk_trenches_intro", 18_333, [0, 0]),
            act("ai_zombie_giant_robot_walk_trenches", 67_167, [0, 0]),
            act("ai_zombie_giant_robot_walk_trenches_outtro", 21_100, [0, 0]),
        ],
        [
            act("ai_zombie_giant_robot_walk_village_intro", 18_333, [0, 0]),
            act("ai_zombie_giant_robot_walk_village", 67_167, [0, 0]),
            act("ai_zombie_giant_robot_walk_village_outtro", 21_100, [0, 0]),
        ],
    ];
    const LIDS: [Clip; 2] = [
        act("o_zombie_dlc4_challenge_box_open", 1967, [0, 0]),
        act("o_zombie_dlc4_challenge_box_close", 1333, [0, 0]),
    ];
    const CHOPPER: Clip = act("o_zmb_chopper_slice_slow", 6567, [0, 0]);
    match (look, anim) {
        (47, A::Idle) => Some(&TURBINE[0]),
        (47, A::Walk) => Some(&TURBINE[1]),
        (47, A::Run) => Some(&TURBINE[2]),
        (50, A::Rise) => Some(&TRAMPLE[0]),
        (50, A::Idle) => Some(&TRAMPLE[1]),
        (50, A::Attack) => Some(&TRAMPLE[2]),
        (52, A::Attack) => Some(&CHOPPER),
        (113 | 114, A::Rise) => Some(&LIDS[0]),
        (113 | 114, A::Drop) => Some(&LIDS[1]),
        (60..=74, A::Rise) => Some(&ROBOTS[usize::from(look - 60) / 5][0]),
        (60..=74, A::Climb) => Some(&ROBOTS[usize::from(look - 60) / 5][1]),
        (60..=74, A::Leap) => Some(&ROBOTS[usize::from(look - 60) / 5][2]),
        _ => None,
    }
}

fn pick(clips: &'static [Clip], anim: CreatureAnim, look: u8, seq: u8) -> Option<&'static Clip> {
    let turn = if anim.goes_on() { 0 } else { usize::from(seq) };
    clips.get((usize::from(look) / 4 + turn) % clips.len().max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkers_keep_their_walk_and_vary_their_swings() {
        let of = |anim, seq| clip(CreatureKind::Zombie, anim, 40, seq).unwrap().name;
        assert_eq!(of(CreatureAnim::Walk, 1), of(CreatureAnim::Walk, 9));
        assert_ne!(of(CreatureAnim::Attack, 1), of(CreatureAnim::Attack, 2));
        assert_eq!(
            clip_2(CreatureKind::Zombie, CreatureAnim::Sprint, 0, 0),
            clip(CreatureKind::Zombie, CreatureAnim::Sprint, 0, 0)
        );
        assert_ne!(
            clip_2(CreatureKind::Zombie, CreatureAnim::Death, 0, 0),
            clip(CreatureKind::Zombie, CreatureAnim::Death, 0, 0)
        );
        assert!(clip(CreatureKind::PowerUp, CreatureAnim::Idle, 0, 0).is_none());
    }
}

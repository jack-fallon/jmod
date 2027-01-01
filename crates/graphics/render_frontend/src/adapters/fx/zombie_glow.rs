//! The effects that stay on something in a Black Ops Zombies match: the
//! zombies' and hounds' burning eyes, the hounds' fire, the crawlers' gas,
//! the glow of a power-up and the light of a machine with the power on.

use std::collections::HashMap;

use assets::dobj::{dobj_bone_orientation, pose_dobj};
use assets::{DObj, FxName, MapXModelSceneCatalog, PreparedXAnims};
use bevy::prelude::*;
use fx::{FxBoltOrientation, FxBoltTarget, FxResolvedBoltPose, PlayResult};
use render_fx::{HostFxSystem, PreparedFxCatalog, PreparedFxElemInfos};
use sim::zombies_map::ZombiePerk;
use sim::{CreatureAnim, CreatureKind};

use super::present::FxScene;
use super::system::FxSceneAccess;
use crate::prepare::scene::{camera::FlyCamera, world::WorldScriptModelInstance};

/// Farther than this nobody sees an eye.
const NEAR: f32 = 2_000.0;

type Key = (u32, u16, &'static str);

/// Where each glow is this frame.
#[derive(Resource, Default)]
pub(crate) struct ZombieGlows {
    pins: HashMap<(u32, u16), FxBoltOrientation>,
    playing: Vec<Key>,
    /// When the ones that burst again and again last did.
    puffed: f32,
    /// How far the mark on the lander's screens has come.
    crossed: f32,
}

impl ZombieGlows {
    pub(crate) fn resolve(&self, dobj: u32, bone: u16) -> Option<FxResolvedBoltPose> {
        let pose = self.pins.get(&(dobj, bone))?;
        Some(FxResolvedBoltPose {
            centity_teleport: false,
            orientation: Some(*pose),
        })
    }
}

/// These last a moment; a flame is one of them after another.
const PUFFS: [&str; 2] = [
    "maps/zombie_tomb/fx_tomb_mech_wpn_flamethrower",
    "maps/zombie_tomb/fx_tomb_mech_jump_booster",
];
const PUFF_SECS: f32 = 0.25;

type Worn = &'static [(&'static str, Option<&'static str>)];

/// The effects a creature or fixture wears, and on which bone; none is its
/// origin.
fn worn(kind: CreatureKind, anim: CreatureAnim, look: u8) -> Worn {
    const EYE: &str = "misc/fx_zombie_eye_single";
    match kind {
        _ if anim == CreatureAnim::Death => &[],
        // One effect lights both eyes.
        CreatureKind::Zombie => &[(EYE, Some("j_eyeball_le"))],
        // Swelling up it burns brighter.
        CreatureKind::Burner if anim == CreatureAnim::Reach => &[
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_torso_end",
                Some("j_spinelower"),
            ),
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_forearm_end",
                Some("j_elbow_le"),
            ),
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_forearm_end",
                Some("j_elbow_ri"),
            ),
        ],
        CreatureKind::Burner => &[
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_torso",
                Some("j_spinelower"),
            ),
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_forearm",
                Some("j_elbow_le"),
            ),
            (
                "maps/zombie_temple/fx_ztem_napalm_zombie_forearm",
                Some("j_elbow_ri"),
            ),
            ("maps/zombie_temple/fx_ztem_napalm_zombie_heat", None),
        ],
        CreatureKind::Shrieker => &[(EYE, Some("j_eyeball_le"))],
        CreatureKind::HellHound => &[
            ("maps/zombie/fx_zombie_dog_eyes", Some("j_eyeball_le")),
            ("maps/zombie/fx_zombie_dog_fire_trail", None),
        ],
        CreatureKind::Crawler => &[("maps/zombie/fx_zombie_quad_trail", None)],
        CreatureKind::Panzer if anim == CreatureAnim::Slam => &[
            (
                "maps/zombie_tomb/fx_tomb_mech_wpn_flamethrower",
                Some("tag_flamethrower_fx"),
            ),
            (
                "maps/zombie_tomb/fx_tomb_mech_head_light",
                Some("tag_headlamp_fx"),
            ),
        ],
        CreatureKind::Panzer if matches!(anim, CreatureAnim::Rise | CreatureAnim::Sink) => &[
            (
                "maps/zombie_tomb/fx_tomb_mech_jump_booster",
                Some("tag_booster_le_fx"),
            ),
            (
                "maps/zombie_tomb/fx_tomb_mech_jump_booster",
                Some("tag_booster_ri_fx"),
            ),
        ],
        CreatureKind::Panzer => &[
            (
                "maps/zombie_tomb/fx_tomb_mech_head_light",
                Some("tag_headlamp_fx"),
            ),
            (
                "maps/zombie_tomb/fx_tomb_mech_exhaust_smoke",
                Some("tag_back_exhaust_fx"),
            ),
        ],
        CreatureKind::Ghost if matches!(anim, CreatureAnim::Attack | CreatureAnim::RunAttack) => {
            &[("maps/zombie_buried/fx_buried_ghost_drain", Some("j_spine4"))]
        }
        CreatureKind::Ghost => &[("maps/zombie_buried/fx_buried_ghost_trail", Some("j_spine4"))],
        CreatureKind::Avogadro if look == 0 => {
            &[("maps/zombie/fx_zmb_avog_health_full", Some("j_spineupper"))]
        }
        CreatureKind::Avogadro if look == 1 => {
            &[("maps/zombie/fx_zmb_avog_health_half", Some("j_spineupper"))]
        }
        CreatureKind::Avogadro => &[("maps/zombie/fx_zmb_avog_health_low", Some("j_spineupper"))],
        CreatureKind::PowerUp if look == 46 => {
            &[("maps/zombie/fx_zombie_tesla_bolt_secondary", None)]
        }
        CreatureKind::Leaper => &[("maps/zombie/fx_zmb_leaper_trail", Some("j_spine4"))],
        // What only lies there like one: a hole in the air, and things that
        // do not glow.
        CreatureKind::PowerUp if look == 12 => &[("maps/zombie/fx_zmb_blackhole_looping", None)],
        CreatureKind::PowerUp if look == 23 => &[("misc/fx_zombie_powerup_on", None)],
        CreatureKind::PowerUp if look == 24 => &[("maps/zombie/fx_zmb_coast_rtg_gen_glow", None)],
        CreatureKind::PowerUp if look == 25 => {
            &[("maps/zombie/fx_zmb_coast_vault_door_glow", None)]
        }
        CreatureKind::PowerUp if look == 26 => {
            &[("maps/zombie/fx_zmb_coast_beam_vert_shaft", None)]
        }
        CreatureKind::PowerUp if look == 27 => &[("maps/zombie/fx_zmb_coast_beam_submarine", None)],
        CreatureKind::PowerUp if look == 28 => &[("maps/zombie/fx_zmb_coast_morse_code", None)],
        CreatureKind::PowerUp if look == 29 => &[("maps/zombie_temple/fx_ztem_leak_gas_jet", None)],
        CreatureKind::PowerUp if look == 30 => {
            &[("maps/zombie_temple/fx_ztem_leak_flame_jet_runner", None)]
        }
        CreatureKind::PowerUp if look == 31 => {
            &[("maps/zombie_temple/fx_ztem_leak_water_jet_runner", None)]
        }
        CreatureKind::PowerUp if look == 32 => {
            &[("maps/zombie_temple/fx_ztem_weak_sauce_trail", None)]
        }
        CreatureKind::PowerUp if look == 33 => {
            &[("maps/zombie_temple/fx_ztem_hot_sauce_trail", None)]
        }
        CreatureKind::PowerUp if look == 34 => {
            &[("maps/zombie_temple/fx_ztem_meteorite_small_shimmer", None)]
        }
        CreatureKind::PowerUp if look == 35 => {
            &[("maps/zombie_moon/fx_moon_trap_switch_light_on_green", None)]
        }
        CreatureKind::PowerUp if look == 36 => {
            &[("maps/zombie_moon/fx_moon_button_console_glow", None)]
        }
        CreatureKind::PowerUp if look == 37 => &[("maps/zombie_moon/fx_moon_vril_glow", None)],
        CreatureKind::PowerUp if look == 38 => &[("maps/zombie_moon/fx_moon_soul_swap", None)],
        CreatureKind::PowerUp if look == 39 => {
            &[("maps/zombie_moon/fx_earth_destroy_rocket", None)]
        }
        CreatureKind::PowerUp if look == 41 || look == 42 => {
            &[("misc/fx_zombie_powerup_vulture", None)]
        }
        CreatureKind::PowerUp if look == 43 => &[("misc/fx_zombie_powerup_on", None)],
        CreatureKind::PowerUp if look == 44 => &[("maps/zombie/fx_zm_vulture_perk_stink", None)],
        CreatureKind::PowerUp if look == 47 => match anim {
            CreatureAnim::Run => &[("maps/zombie/fx_zmb_tranzit_wind_turbine_low", None)],
            CreatureAnim::Walk => &[("maps/zombie/fx_zmb_tranzit_wind_turbine_med", None)],
            _ => &[("maps/zombie/fx_zmb_tranzit_wind_turbine_on", None)],
        },
        CreatureKind::PowerUp if look == 49 && anim == CreatureAnim::Slam => {
            &[("maps/zombie/fx_zmb_tranzit_electric_trap_on", None)]
        }
        CreatureKind::PowerUp if look == 53 => &[("maps/zombie/fx_zmb_screecher_vortex", None)],
        CreatureKind::PowerUp if look == 54 => &[("maps/zombie/fx_zmb_wall_buy_870mcs", None)],
        CreatureKind::PowerUp if look == 55 => &[("maps/zombie/fx_zmb_wall_buy_an94", None)],
        CreatureKind::PowerUp if look == 56 => &[("maps/zombie/fx_zmb_wall_buy_svuas", None)],
        CreatureKind::PowerUp if look == 57 => &[("maps/zombie/fx_zmb_wall_buy_taseknuck", None)],
        CreatureKind::PowerUp if look == 58 => &[("maps/zombie/fx_zmb_wall_buy_ak74u", None)],
        CreatureKind::PowerUp if look == 59 => &[("maps/zombie/fx_zmb_wall_buy_pdw57", None)],
        CreatureKind::PowerUp if look == 75 => {
            &[("weapon/zmb_staff/fx_zmb_staff_air_ug_impact_miss", None)]
        }
        CreatureKind::PowerUp if look == 76 => {
            &[("weapon/zmb_staff/fx_zmb_staff_elec_ug_impact_miss", None)]
        }
        CreatureKind::PowerUp if look == 77 => {
            &[("weapon/zmb_staff/fx_zmb_staff_ice_ug_impact_miss", None)]
        }
        CreatureKind::PowerUp if look == 78 => {
            &[("weapon/zmb_staff/fx_zmb_staff_fire_ug_impact_miss", None)]
        }
        CreatureKind::PowerUp if look == 79 => &[("maps/zombie_tomb/fx_tomb_portal_fire", None)],
        CreatureKind::PowerUp if look == 80 => &[("maps/zombie_tomb/fx_tomb_portal_air", None)],
        CreatureKind::PowerUp if look == 81 => &[("maps/zombie_tomb/fx_tomb_portal_elec", None)],
        CreatureKind::PowerUp if look == 82 => &[("maps/zombie_tomb/fx_tomb_portal_ice", None)],
        CreatureKind::PowerUp if look == 83 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_fire_glow", None)]
        }
        CreatureKind::PowerUp if look == 84 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_air_glow", None)]
        }
        CreatureKind::PowerUp if look == 85 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_elec_glow", None)]
        }
        CreatureKind::PowerUp if look == 86 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_ice_glow", None)]
        }
        CreatureKind::PowerUp if look == 87 => {
            &[("maps/zombie_tomb/fx_tomb_puzzle_air_smoke", None)]
        }
        CreatureKind::PowerUp if look == 88 => {
            &[("maps/zombie_tomb/fx_tomb_puzzle_fire_torch", None)]
        }
        CreatureKind::PowerUp if look == 89 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_glow", None)]
        }
        CreatureKind::PowerUp if look == 90 => &[("weapon/zmb_staff/fx_zmb_staff_charge", None)],
        CreatureKind::PowerUp if look == 91 => {
            &[("maps/zombie_tomb/fx_tomb_elem_reveal_fire_glow", None)]
        }
        CreatureKind::PowerUp if matches!(look, 94..=102 | 112 | 115..=117) => {
            &[("misc/fx_zombie_powerup_on", None)]
        }
        CreatureKind::PowerUp if look == 152 => &[(
            "maps/zombie_highrise/fx_highrise_dragon_tower_glow_ric",
            None,
        )],
        CreatureKind::PowerUp if look == 153 => &[(
            "maps/zombie_highrise/fx_highrise_dragon_tower_glow_max",
            None,
        )],
        CreatureKind::PowerUp if look == 154 => &[(
            "maps/zombie_highrise/fx_highrise_sidequest_complete_ric",
            None,
        )],
        CreatureKind::PowerUp if look == 155 => {
            &[("maps/zombie_highrise/fx_highrise_sidequest_complete", None)]
        }
        CreatureKind::PowerUp if look == 156 => {
            &[("maps/zombie/fx_zmb_tranzit_sq_lightning_orb", None)]
        }
        CreatureKind::PowerUp if look == 157 => &[("maps/zombie/fx_zmb_race_trail_neutral", None)],
        CreatureKind::PowerUp if look == 158 => &[("maps/zombie/fx_zmb_race_trail_grief", None)],
        CreatureKind::PowerUp if look == 159 => {
            &[("maps/zombie/fx_zmb_tranzit_light_safety_ric", None)]
        }
        CreatureKind::PowerUp if look == 160 => {
            &[("maps/zombie/fx_zmb_tranzit_light_safety_max", None)]
        }
        CreatureKind::PowerUp if look == 161 => &[("maps/zombie_buried/fx_buried_eg_blu", None)],
        CreatureKind::PowerUp if look == 162 => &[("maps/zombie_buried/fx_buried_eg_orng", None)],
        CreatureKind::PowerUp if look == 163 => {
            &[("maps/zombie_buried/fx_buried_sq_bulb_yellow", None)]
        }
        CreatureKind::PowerUp if look == 147 => &[("maps/zombie_tomb/fx_tomb_ee_vortex", None)],
        CreatureKind::PowerUp if look == 148 => &[("maps/zombie_tomb/fx_tomb_ee_beam", None)],
        CreatureKind::PowerUp if look == 149 => {
            &[("maps/zombie_tomb/fx_tomb_challenge_fire", None)]
        }
        CreatureKind::PowerUp if look == 124 => {
            &[("maps/zombie_tomb/fx_tomb_pwr_up_zmb_blood_trail", None)]
        }
        CreatureKind::PowerUp if look == 121 => &[("maps/zombie_tomb/fx_tomb_beacon_trail", None)],
        CreatureKind::PowerUp if look == 118 => &[
            ("maps/zombie_tomb/fx_tomb_ee_fists", None),
            ("misc/fx_zombie_powerup_on", None),
        ],
        CreatureKind::PowerUp if look == 108 => {
            &[("maps/zombie_tomb/fx_tomb_puzzle_elec_sparks", None)]
        }
        CreatureKind::PowerUp if look == 110 => {
            &[("maps/zombie_tomb/fx_tomb_veh_quadrotor_exhaust", None)]
        }
        CreatureKind::PowerUp if look == 109 => &[("maps/zombie_tomb/fx_tomb_sparks", None)],
        CreatureKind::PowerUp if look > 8 => &[],
        CreatureKind::PowerUp => &[("misc/fx_zombie_powerup_on", None)],
        _ => &[],
    }
}

const GREEN_PANEL: &str = "maps/zombie/fx_zmb_csm_lander_panel_green";
/// Where a lander's screen marks each pad.
const MARKS: [&str; 4] = [
    "tag_home",
    "tag_location_3",
    "tag_location_2",
    "tag_location_1",
];
/// How long the mark takes from one to the next.
const CROSSES_SECS: f32 = 10.0;

/// The flames under what flies on Ascension.
fn flames(model: &str, flies: bool, risen: bool) -> Worn {
    const LEG: &str = "maps/zombie/fx_zombie_lunar_lander_thruster_leg";
    match model {
        "p_zom_cosmo_lunar_lander_base_dlc" if flies => &[
            (LEG, Some("tag_engine01")),
            (LEG, Some("tag_engine02")),
            (LEG, Some("tag_engine03")),
            (LEG, Some("tag_engine04")),
            (
                "maps/zombie/fx_zombie_lunar_lander_thruster_bellow",
                Some("tag_bellow"),
            ),
        ],
        "anim_zom_cosmo_rocket_bottom" if risen => &[(
            "maps/zombie/fx_russian_rocket_exhaust_zmb",
            Some("tag_engine"),
        )],
        _ => &[],
    }
}

fn machine_light(model: &str) -> Option<&'static str> {
    Some(match model {
        "zombie_vending_jugg_on" | "p6_zm_al_vending_jugg_on" => "misc/fx_zombie_cola_jugg_on",
        "zombie_vending_revive_on" | "p6_zm_tm_vending_revive_on" => {
            "misc/fx_zombie_cola_revive_on"
        }
        "zombie_vending_sleight_on" | "p6_zm_al_vending_sleight_on" => "misc/fx_zombie_cola_on",
        "zombie_vending_doubletap_on"
        | "zombie_vending_doubletap2_on"
        | "p6_zm_al_vending_doubletap2_on" => "misc/fx_zombie_cola_dtap_on",
        "zombie_trap_switch_light_on_green" => "misc/fx_zombie_zapper_light_green",
        "zombie_trap_switch_light_on_red" => "misc/fx_zombie_zapper_light_red",
        _ => return None,
    })
}

/// The picture that marks a machine or a box, through any wall, for who
/// drinks Vulture Aid.
fn vulture_mark(model: &str) -> Option<&'static str> {
    if model == "p6_anim_zm_magic_box" {
        return Some("?");
    }
    if !model.contains("_vending_") && !model.starts_with("p6_anim_zm_buildable_pap") {
        return None;
    }
    const MARKS: [(&str, &str); 11] = [
        ("jugg", "specialty_juggernaut_zombies"),
        ("sleight", "specialty_fastreload_zombies"),
        ("doubletap", "specialty_doubletap_zombies"),
        ("revive", "specialty_quickrevive_zombies"),
        ("marathon", "specialty_marathon_zombies"),
        ("three_gun", "specialty_extraprimaryweapon_zombies"),
        ("vulture", "specialty_vulture_zombies"),
        ("cherry", "specialty_electric_cherry_zombie"),
        ("tombstone", "specialty_tombstone_zombies"),
        ("chugabud", "specialty_chugabud_zombies"),
        ("pap", "PACK-A-PUNCH"),
    ];
    let mark = MARKS.iter().find(|(word, _)| model.contains(word))?;
    Some(mark.1)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pin_zombie_glows(
    presented: Res<net::PresentedSnapshot>,
    local: Res<net::LocalPresentClient>,
    mut through: ResMut<frame::SeenThroughWalls>,
    models: Option<Res<MapXModelSceneCatalog>>,
    xanims: Option<Res<PreparedXAnims>>,
    owners: Query<(&WorldScriptModelInstance, &Transform, &Visibility)>,
    camera: Query<&Transform, With<FlyCamera>>,
    catalog: Option<Res<PreparedFxCatalog>>,
    mut elem_infos: ResMut<PreparedFxElemInfos>,
    mut host: ResMut<HostFxSystem>,
    fx_world: FxSceneAccess,
    mut glows: ResMut<ZombieGlows>,
    time: Res<Time>,
) {
    let glows = &mut *glows;
    glows.pins.clear();
    if !through.0.is_empty() {
        through.0.clear();
    }
    let mut wanted: Vec<Key> = Vec::new();
    let snapshot = presented.snapshot().filter(|s| match &s.meta.zombies {
        Some(z) => z.black_ops,
        // In multiplayer only a special bomb leaves one of these.
        None => s
            .meta
            .creatures
            .iter()
            .any(|c| c.kind == CreatureKind::PowerUp),
    });
    if let (Some(snapshot), Some(models)) = (snapshot, models.as_deref()) {
        let eye = camera.iter().next().map_or(Vec3::ZERO, |t| t.translation);
        let blue = snapshot.meta.zombies.as_ref().is_some_and(|z| z.blue_eyes);
        let view = snapshot.meta.zombies.as_ref();
        let lander = view.and_then(|z| z.lander);
        let flies = lander.is_some_and(|l| l.moving);
        glows.crossed = if flies {
            (glows.crossed + time.delta_secs() / CROSSES_SECS).min(1.0)
        } else {
            0.0
        };
        let crossed = glows.crossed;
        let sees = view.is_some_and(|z| {
            let vulture = ZombiePerk::VultureAid.bit();
            z.players
                .iter()
                .any(|p| p.id == local.0 && p.perks & vulture != 0)
        });
        for (owner, transform, visibility) in &owners {
            let Some(entnum) = owner.gentity_number.map(u32::from) else {
                continue;
            };
            let far = transform.translation.distance(eye) > NEAR;
            if *visibility == Visibility::Hidden {
                continue;
            }
            // What only bears a light is as good as no size at all.
            let world = transform
                .with_scale(transform.scale.max(Vec3::ONE))
                .to_matrix();
            let mut pin = |effect: &'static str, bone: u16, matrix: Mat4| {
                if let Ok(at) = dobj_bone_orientation(&[matrix], 0) {
                    glows.pins.insert(
                        (entnum, bone),
                        FxBoltOrientation {
                            origin: at.origin,
                            axis: at.axis,
                        },
                    );
                    wanted.push((entnum, bone, effect));
                }
            };
            if let Some(mark) = vulture_mark(&owner.current_model.0).filter(|_| sees) {
                through.0.push((transform.translation.to_array(), mark));
            }
            if let Some(light) = machine_light(&owner.current_model.0).filter(|_| !far) {
                pin(light, 0, world);
                continue;
            }
            let source = owner.id.source_ordinal();
            let model = owner.current_model.0.as_str();
            let marks = lander.filter(|_| model == "p_zom_cosmo_lunar_control_panel_dlc_on");
            let risen = transform.translation.z > owner.transform.translation.z + 1.0;
            let burns = flames(model, flies, risen);
            let creature =
                snapshot.meta.creatures.iter().find(|c| {
                    sim::killstreak_model_source(sim::CREATURE_MODEL_KIND, c.id) == source
                });
            if creature.is_none() && burns.is_empty() && (marks.is_none() || far) {
                continue;
            }
            // The great lights are seen across the map.
            if let Some(creature) = creature
                && far
                && !(creature.kind == CreatureKind::PowerUp
                    && ((24..29).contains(&creature.look) || creature.look == 39))
            {
                continue;
            }
            let mut effects = creature
                .map_or(burns, |c| worn(c.kind, c.anim, c.look))
                .to_vec();
            // On the Moon they come to burn blue.
            let his = creature.is_some_and(|c| view.is_some_and(|z| z.possessed == c.id));
            if (blue || his) && creature.is_some_and(|c| c.kind == CreatureKind::Zombie) {
                for (effect, _) in &mut effects {
                    *effect = if snapshot
                        .meta
                        .zombies
                        .as_ref()
                        .is_some_and(|z| z.black_ops_2)
                    {
                        "maps/zombie/fx_zombie_eye_single_blue"
                    } else {
                        "misc/fx_zombie_eye_single_blue"
                    };
                }
            }
            // And on Alcatraz red.
            const RED: &str = "maps/zombie_alcatraz/fx_zombie_eye_single_red";
            if creature.is_some_and(|c| c.kind == CreatureKind::Zombie)
                && catalog
                    .as_ref()
                    .is_some_and(|c| c.0.index_in(assets::AssetNamespace::T6, RED).is_some())
            {
                for (effect, _) in effects
                    .iter_mut()
                    .filter(|(effect, _)| effect.contains("eye_single"))
                {
                    *effect = RED;
                }
            }
            if creature.is_some_and(|c| {
                c.wired
                    && c.anim != CreatureAnim::Death
                    && (sees || !view.is_some_and(|z| z.black_ops_2))
            }) {
                // In the second game it is stench they trail.
                let second = view.is_some_and(|z| z.black_ops_2);
                effects.push((
                    if second {
                        "maps/zombie/fx_zm_vulture_perk_stink_trail"
                    } else {
                        "maps/zombie/fx_zmb_coast_electrified_torso"
                    },
                    Some("j_spinelower"),
                ));
            }
            for (i, (effect, _)) in effects
                .iter()
                .enumerate()
                .filter(|(_, (_, bone))| bone.is_none())
            {
                pin(effect, 0x7f0 + i as u16, world);
            }
            if marks.is_none() && !effects.iter().any(|(_, bone)| bone.is_some()) {
                continue;
            }
            let Some((specs, skels)) =
                crate::adapters::anim::script_model::collect_presented_models(
                    models,
                    &owner.dobj_state,
                )
            else {
                continue;
            };
            let Ok(dobj) = DObj::build(&specs) else {
                continue;
            };
            let clip = |name: &str| {
                render_anim::occupancy::script_model::scene_clip(&xanims.as_ref()?.0, name)
            };
            let Ok(request) = owner.dobj_state.resolve_request(clip) else {
                continue;
            };
            let Ok(pose) = pose_dobj(&dobj, &request, world) else {
                continue;
            };
            let bone_at = |bone: &str| {
                skels.iter().zip(&dobj.models).find_map(|(skel, slot)| {
                    let at = skel
                        .bone_names
                        .iter()
                        .position(|name| name.eq_ignore_ascii_case(bone))?;
                    Some(slot.base + at)
                })
            };
            for (effect, bone) in effects
                .iter()
                .filter_map(|(effect, bone)| Some((*effect, (*bone)?)))
            {
                let found = bone_at(bone);
                if let Some(matrix) = found.and_then(|at| pose.get(at)) {
                    pin(effect, found.unwrap_or(0) as u16, *matrix);
                }
            }
            if let Some(lander) = marks {
                let mark = |pad: u8| pose.get(bone_at(MARKS[usize::from(pad & 3)])?).copied();
                if let (Some(from), Some(to)) = (mark(lander.pad), mark(lander.to)) {
                    let mut at = from;
                    at.w_axis = from.w_axis.lerp(to.w_axis, crossed);
                    pin(GREEN_PANEL, 0x7e0, at);
                }
            }
        }
    }
    let Some(catalog) = catalog else {
        glows.playing.clear();
        return;
    };
    glows.playing.retain(|key| {
        let stays = wanted.contains(key);
        if !stays {
            host.0.stop_bolted(key.2, key.0, key.1);
        }
        stays
    });
    if time.elapsed_secs() - glows.puffed >= PUFF_SECS {
        glows.puffed = time.elapsed_secs();
        glows.playing.retain(|key| !PUFFS.contains(&key.2));
    }
    wanted.retain(|key| !glows.playing.contains(key));
    if wanted.is_empty() {
        return;
    }
    elem_infos.0.sync(&catalog.0);
    let second = presented
        .snapshot()
        .and_then(|s| s.meta.zombies.as_ref())
        .is_some_and(|z| z.black_ops_2);
    let game = if second {
        assets::AssetNamespace::T6
    } else {
        assets::AssetNamespace::T5
    };
    for (dobj, bone, effect) in wanted {
        let Some(orientation) = glows.pins.get(&(dobj, bone)).copied() else {
            continue;
        };
        let _ = render_fx::present::play_named_bolted_in_world(
            &mut host.0,
            &catalog.0,
            &elem_infos.0,
            FxName::new(game, effect),
            FxBoltTarget {
                dobj,
                bone,
                centity_teleport: false,
                orientation,
            },
            fx_world.view().as_ref().map(|scene| scene as &dyn FxScene),
        )
        .and_then(PlayResult::handle);
        glows.playing.push((dobj, bone, effect));
    }
}

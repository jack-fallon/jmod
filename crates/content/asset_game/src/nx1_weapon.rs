use crate::{WeaponBodyFacts, WeaponKickFacts, WeaponSwayFacts};
use fastfile_nx1::{WeaponCompleteValues, WeaponDefValues};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nx1WeaponConversionError {
    UnsupportedWeaponType(i32),
    UnsupportedWeaponClass(i32),
    UnsupportedInventoryType(i32),
    UnsupportedFireType(i32),
    UnsupportedImpactType(i32),
    UnsupportedOffhandClass(i32),
    UnsupportedProjectileMotion,
    UnsupportedLockRequirement,
    InvalidTiming,
    InvalidClip,
    InvalidFloat,
}

pub fn nx1_weapon_body_facts(
    complete: &WeaponCompleteValues,
    definition: &WeaponDefValues,
) -> Result<WeaponBodyFacts, Nx1WeaponConversionError> {
    if !matches!(
        definition.weap_type,
        weapon_iw4::WEAPTYPE_BULLET | weapon_iw4::WEAPTYPE_PROJECTILE
    ) {
        return Err(Nx1WeaponConversionError::UnsupportedWeaponType(
            definition.weap_type,
        ));
    }
    // The G3's underbarrel launcher (`gl_g3_abg_mp`) is authored as a
    // rocket-class alternate mode with a grenade explosion. Its guidance (4)
    // only acts on a programmed burst distance; unprogrammed it flies free,
    // and that free flight is all that is admitted here.
    let alternate_launcher = definition.weap_type == weapon_iw4::WEAPTYPE_PROJECTILE
        && definition.weap_class == 8
        && definition.inventory_type == 3
        && definition.projectile_explosion_type == 0
        && definition.missile_guidance == 4;
    let weap_class = match (definition.weap_type, definition.weap_class) {
        (weapon_iw4::WEAPTYPE_BULLET, class @ 0..=5) => class,
        (weapon_iw4::WEAPTYPE_PROJECTILE, 7)
            if definition.stickiness == 0 && definition.projectile_explosion_type == 0 =>
        {
            weapon_iw4::WEAPCLASS_GRENADE
        }
        (weapon_iw4::WEAPTYPE_PROJECTILE, 8)
            if definition.stickiness == 0
                && (definition.projectile_explosion_type == 1 || alternate_launcher) =>
        {
            if definition.require_lockon_to_fire {
                return Err(Nx1WeaponConversionError::UnsupportedLockRequirement);
            }
            if (!matches!(definition.missile_guidance, 0 | 1) && !alternate_launcher)
                || definition.projectile_accel_time != 0.0
                || definition.projectile_curvature != 0.0
            {
                return Err(Nx1WeaponConversionError::UnsupportedProjectileMotion);
            }
            7
        }
        (weapon_iw4::WEAPTYPE_PROJECTILE, 7)
            if definition.stickiness == 1
                && definition.projectile_explosion_type == 4
                && definition.stick_to_players
                && definition.fuse_time_ms > 0 =>
        {
            weapon_iw4::WEAPCLASS_GRENADE
        }
        _ => -1,
    };
    if weap_class < 0 {
        return Err(Nx1WeaponConversionError::UnsupportedWeaponClass(
            definition.weap_class,
        ));
    }
    // 3 is an underbarrel's alternate mode (`altMode`), entered from its gun.
    if !matches!(definition.inventory_type, 0 | 3) {
        return Err(Nx1WeaponConversionError::UnsupportedInventoryType(
            definition.inventory_type,
        ));
    }
    if definition.offhand_class != 0 {
        return Err(Nx1WeaponConversionError::UnsupportedOffhandClass(
            definition.offhand_class,
        ));
    }
    let impact_type = match complete.impact_type {
        0..=2 => complete.impact_type,
        4..=11 => complete.impact_type - 1,
        12 if definition.weap_type == weapon_iw4::WEAPTYPE_BULLET && definition.fire_type == 1 => {
            11
        }
        other => return Err(Nx1WeaponConversionError::UnsupportedImpactType(other)),
    };
    let fire_type = match definition.fire_type {
        0 => weapon_iw4::FireType::FullAuto,
        1 if definition.weap_type == weapon_iw4::WEAPTYPE_BULLET => weapon_iw4::FireType::FullAuto,
        2 => weapon_iw4::FireType::SingleShot,
        3 => weapon_iw4::FireType::BurstFire2,
        4 => weapon_iw4::FireType::BurstFire3,
        5 => weapon_iw4::FireType::BurstFire4,
        other => return Err(Nx1WeaponConversionError::UnsupportedFireType(other)),
    };
    if complete.fire_time_ms <= 0 || definition.raise_time_ms <= 0 || definition.reload_time_ms < 0
    {
        return Err(Nx1WeaponConversionError::InvalidTiming);
    }
    if complete.clip_size <= 0 || definition.start_ammo < 0 || definition.max_ammo < 0 {
        return Err(Nx1WeaponConversionError::InvalidClip);
    }
    if [
        complete.ads_zoom_fov,
        complete.penetrate_multiplier,
        complete.ads_view_kick_center_speed,
        complete.hip_view_kick_center_speed,
        complete.ads_dof_start,
        complete.ads_dof_end,
        definition.ads_in_rate,
        definition.ads_out_rate,
        definition.gun_max_pitch,
        definition.gun_max_yaw,
        definition.ads_gun_kick_reduced_kick_percent,
        definition.ads_gun_kick_pitch_min,
        definition.ads_gun_kick_pitch_max,
        definition.ads_gun_kick_yaw_min,
        definition.ads_gun_kick_yaw_max,
        definition.ads_gun_kick_accel,
        definition.ads_gun_kick_speed_max,
        definition.ads_gun_kick_speed_decay,
        definition.ads_gun_kick_static_decay,
        definition.ads_view_kick_pitch_min,
        definition.ads_view_kick_pitch_max,
        definition.ads_view_kick_yaw_min,
        definition.ads_view_kick_yaw_max,
        definition.hip_gun_kick_reduced_kick_percent,
        definition.hip_gun_kick_pitch_min,
        definition.hip_gun_kick_pitch_max,
        definition.hip_gun_kick_yaw_min,
        definition.hip_gun_kick_yaw_max,
        definition.hip_gun_kick_accel,
        definition.hip_gun_kick_speed_max,
        definition.hip_gun_kick_speed_decay,
        definition.hip_gun_kick_static_decay,
        definition.hip_view_kick_pitch_min,
        definition.hip_view_kick_pitch_max,
        definition.hip_view_kick_yaw_min,
        definition.hip_view_kick_yaw_max,
        definition.dual_wield_view_model_offset,
        definition.move_speed_scale,
        definition.ads_move_speed_scale,
        definition.sprint_duration_scale,
        definition.ads_zoom_in_frac,
        definition.ads_zoom_out_frac,
        definition.ads_overlay_width,
        definition.ads_overlay_height,
        definition.hip_spread_stand_min,
        definition.hip_spread_ducked_min,
        definition.hip_spread_prone_min,
        definition.hip_spread_stand_max,
        definition.hip_spread_ducked_max,
        definition.hip_spread_prone_max,
        definition.hip_spread_decay_rate,
        definition.hip_spread_fire_add,
        definition.hip_spread_turn_add,
        definition.hip_spread_move_add,
        definition.hip_spread_ducked_decay,
        definition.hip_spread_prone_decay,
        definition.low_ammo_warning_threshold,
        definition.ads_aim_pitch,
        definition.ads_crosshair_in_frac,
        definition.ads_crosshair_out_frac,
        definition.ads_spread,
        definition.hip_reticle_side_position,
        definition.max_damage_range,
        definition.min_damage_range,
        definition.sway_max_angle,
        definition.sway_lerp_speed,
        definition.sway_pitch_scale,
        definition.sway_yaw_scale,
        definition.sway_horiz_scale,
        definition.sway_vert_scale,
        definition.sway_shell_shock_scale,
        definition.ads_sway_max_angle,
        definition.ads_sway_lerp_speed,
        definition.ads_sway_pitch_scale,
        definition.ads_sway_yaw_scale,
        definition.ads_sway_horiz_scale,
        definition.ads_sway_vert_scale,
    ]
    .into_iter()
    .any(|value| !value.is_finite())
    {
        return Err(Nx1WeaponConversionError::InvalidFloat);
    }
    if definition
        .location_damage_mult
        .is_some_and(|values| !weapon_iw4::location_damage_is_valid(&values))
    {
        return Err(Nx1WeaponConversionError::InvalidFloat);
    }
    if definition.aim_down_sight
        && (definition.ads_in_rate <= 0.0 || definition.ads_out_rate <= 0.0)
    {
        return Err(Nx1WeaponConversionError::InvalidTiming);
    }
    if definition
        .parallel_bounce
        .iter()
        .chain(&definition.perpendicular_bounce)
        .flatten()
        .any(|v| !v.is_finite())
        || (definition.weap_type == weapon_iw4::WEAPTYPE_PROJECTILE
            && (definition.projectile_speed <= 0
                || definition.projectile_activate_dist < 0
                || definition.explosion_radius < 0
                || definition.explosion_radius_min < 0))
    {
        return Err(Nx1WeaponConversionError::InvalidFloat);
    }
    let ammo_recharge = definition
        .ammo_recharge
        .then_some(weapon_iw4::AmmoRechargeFacts {
            interval_ms: definition.ammo_recharge_interval_ms,
            amount: definition.ammo_recharge_amount,
            delay_ms: definition.ammo_recharge_delay_ms,
        });
    if ammo_recharge.is_some_and(|facts| !facts.is_valid()) {
        return Err(Nx1WeaponConversionError::InvalidTiming);
    }
    Ok(WeaponBodyFacts {
        body_resolved: true,
        fire_type: fire_type as i32,
        ads_zoom_fov: complete.ads_zoom_fov,
        clip_size: complete.clip_size,
        impact_type,
        fire_time_ms: complete.fire_time_ms,
        penetrate_multiplier: complete.penetrate_multiplier,
        alternate_raise_time_ms: complete.alternate_raise_time_ms,
        motion_tracker: complete.motion_tracker,
        player_anim_type: definition.player_anim_type,
        weap_type: definition.weap_type,
        weap_class,
        missile_guidance: definition.missile_guidance,
        fuse_time_ms: if definition.proj_impact_explode {
            0
        } else {
            definition.fuse_time_ms
        },
        proj_impact_explode: definition.proj_impact_explode,
        stickiness: definition.stickiness,
        stick_to_players: definition.stick_to_players,
        explosion_radius: definition.explosion_radius,
        explosion_radius_min: definition.explosion_radius_min,
        explosion_inner_damage: definition.explosion_inner_damage,
        explosion_outer_damage: definition.explosion_outer_damage,
        projectile_speed: definition.projectile_speed,
        projectile_speed_up: definition.projectile_speed_up,
        projectile_speed_forward: definition.projectile_speed_forward,
        projectile_activate_dist: definition.projectile_activate_dist,
        projectile_explosion_type: definition.projectile_explosion_type,
        parallel_bounce: definition.parallel_bounce,
        perpendicular_bounce: definition.perpendicular_bounce,
        penetrate_type: definition.penetrate_type,
        inventory_type: definition.inventory_type,
        offhand_class: definition.offhand_class,
        i_reticle_side_size: definition.reticle_side_size,
        i_reticle_min_ofs: definition.reticle_min_offset,
        hip_reticle_side_pos: definition.hip_reticle_side_position,
        ammo_counter_clip: definition.ammo_counter_clip,
        start_ammo: definition.start_ammo,
        ammo_index: definition.ammo_index,
        clip_index: definition.clip_index,
        max_ammo: definition.max_ammo,
        ammo_recharge,
        shots_per_fire: definition.shots_per_fire,
        damage: definition.damage,
        melee_damage: definition.melee_damage,
        fire_delay_ms: definition.fire_delay_ms,
        melee_delay_ms: definition.melee_delay_ms,
        melee_charge_delay_ms: definition.melee_charge_delay_ms,
        rechamber_time_ms: definition.rechamber_time_ms,
        rechamber_bolt_time_ms: definition.rechamber_bolt_time_ms,
        hold_fire_time_ms: definition.hold_fire_time_ms,
        melee_time_ms: definition.melee_time_ms,
        melee_charge_time_ms: definition.melee_charge_time_ms,
        reload_time_ms: definition.reload_time_ms,
        reload_show_rocket_time_ms: definition.reload_show_rocket_time_ms,
        reload_empty_time_ms: definition.reload_empty_time_ms,
        reload_add_time_ms: definition.reload_add_time_ms,
        reload_start_time_ms: definition.reload_start_time_ms,
        reload_start_add_time_ms: definition.reload_start_add_time_ms,
        reload_end_time_ms: definition.reload_end_time_ms,
        raise_time_ms: definition.raise_time_ms,
        drop_time_ms: definition.drop_time_ms,
        alternate_drop_time_ms: definition.alternate_drop_time_ms,
        quick_raise_time_ms: definition.quick_raise_time_ms,
        quick_drop_time_ms: definition.quick_drop_time_ms,
        sprint_raise_time_ms: definition.sprint_raise_time_ms,
        sprint_loop_time_ms: definition.sprint_loop_time_ms,
        sprint_drop_time_ms: definition.sprint_drop_time_ms,
        move_speed_scale: definition.move_speed_scale,
        ads_move_speed_scale: definition.ads_move_speed_scale,
        sprint_duration_scale: definition.sprint_duration_scale,
        ads_zoom_in_frac: definition.ads_zoom_in_frac,
        ads_zoom_out_frac: definition.ads_zoom_out_frac,
        overlay_reticle: definition.overlay_reticle,
        overlay_interface: definition.overlay_interface,
        ads_overlay_width: definition.ads_overlay_width,
        ads_overlay_height: definition.ads_overlay_height,
        hip_spread_stand_min: definition.hip_spread_stand_min,
        hip_spread_ducked_min: definition.hip_spread_ducked_min,
        hip_spread_prone_min: definition.hip_spread_prone_min,
        hip_spread_stand_max: definition.hip_spread_stand_max,
        hip_spread_ducked_max: definition.hip_spread_ducked_max,
        hip_spread_prone_max: definition.hip_spread_prone_max,
        hip_spread_decay_rate: definition.hip_spread_decay_rate,
        hip_spread_fire_add: definition.hip_spread_fire_add,
        hip_spread_turn_add: definition.hip_spread_turn_add,
        hip_spread_move_add: definition.hip_spread_move_add,
        hip_spread_ducked_decay: definition.hip_spread_ducked_decay,
        hip_spread_prone_decay: definition.hip_spread_prone_decay,
        reload_ammo_add: definition.reload_ammo_add,
        reload_start_add: definition.reload_start_add,
        low_ammo_warning_threshold: definition.low_ammo_warning_threshold,
        ads_aim_pitch: definition.ads_aim_pitch,
        ads_crosshair_in_frac: definition.ads_crosshair_in_frac,
        ads_crosshair_out_frac: definition.ads_crosshair_out_frac,
        ads_spread: definition.ads_spread,
        min_damage: definition.min_damage,
        max_damage_range: definition.max_damage_range,
        min_damage_range: definition.min_damage_range,
        location_damage_mult: definition.location_damage_mult,
        no_ads_when_mag_empty: definition.no_ads_when_mag_empty,
        inherits_perks: definition.inherits_perks,
        rifle_bullet: definition.rifle_bullet,
        bolt_action: definition.bolt_action,
        aim_down_sight: definition.aim_down_sight,
        rechamber_while_ads: definition.rechamber_while_ads,
        clip_only: definition.clip_only,
        ads_fire_only: definition.ads_fire_only,
        select_requires_ammo_at_0x667: Some(definition.disable_switch_to_when_empty),
        no_partial_reload: definition.no_partial_reload,
        segmented_reload: definition.segmented_reload,
        no_dual_wield: definition.no_dual_wield,
        dual_wield_view_model_offset: definition.dual_wield_view_model_offset,
        ads_in_rate: definition.ads_in_rate,
        ads_out_rate: definition.ads_out_rate,
        ads_dof: Some([complete.ads_dof_start, complete.ads_dof_end]),
        offhand_hold_is_cancelable_at_0x681: Some(definition.offhand_hold_is_cancelable),
        kick: WeaponKickFacts {
            f_ads_view_kick_center_speed: complete.ads_view_kick_center_speed,
            f_hip_view_kick_center_speed: complete.hip_view_kick_center_speed,
            gun_max_pitch: definition.gun_max_pitch,
            gun_max_yaw: definition.gun_max_yaw,
            ads_gun_kick_reduced_kick_bullets: definition.ads_gun_kick_reduced_kick_bullets,
            ads_gun_kick_reduced_kick_percent: definition.ads_gun_kick_reduced_kick_percent,
            ads_gun_kick_pitch_min: definition.ads_gun_kick_pitch_min,
            ads_gun_kick_pitch_max: definition.ads_gun_kick_pitch_max,
            ads_gun_kick_yaw_min: definition.ads_gun_kick_yaw_min,
            ads_gun_kick_yaw_max: definition.ads_gun_kick_yaw_max,
            ads_gun_kick_accel: definition.ads_gun_kick_accel,
            ads_gun_kick_speed_max: definition.ads_gun_kick_speed_max,
            ads_gun_kick_speed_decay: definition.ads_gun_kick_speed_decay,
            ads_gun_kick_static_decay: definition.ads_gun_kick_static_decay,
            ads_view_kick_pitch_min: definition.ads_view_kick_pitch_min,
            ads_view_kick_pitch_max: definition.ads_view_kick_pitch_max,
            ads_view_kick_yaw_min: definition.ads_view_kick_yaw_min,
            ads_view_kick_yaw_max: definition.ads_view_kick_yaw_max,
            hip_gun_kick_reduced_kick_bullets: definition.hip_gun_kick_reduced_kick_bullets,
            hip_gun_kick_reduced_kick_percent: definition.hip_gun_kick_reduced_kick_percent,
            hip_gun_kick_pitch_min: definition.hip_gun_kick_pitch_min,
            hip_gun_kick_pitch_max: definition.hip_gun_kick_pitch_max,
            hip_gun_kick_yaw_min: definition.hip_gun_kick_yaw_min,
            hip_gun_kick_yaw_max: definition.hip_gun_kick_yaw_max,
            hip_gun_kick_accel: definition.hip_gun_kick_accel,
            hip_gun_kick_speed_max: definition.hip_gun_kick_speed_max,
            hip_gun_kick_speed_decay: definition.hip_gun_kick_speed_decay,
            hip_gun_kick_static_decay: definition.hip_gun_kick_static_decay,
            hip_view_kick_pitch_min: definition.hip_view_kick_pitch_min,
            hip_view_kick_pitch_max: definition.hip_view_kick_pitch_max,
            hip_view_kick_yaw_min: definition.hip_view_kick_yaw_min,
            hip_view_kick_yaw_max: definition.hip_view_kick_yaw_max,
        },
        sway: WeaponSwayFacts {
            sway_max_angle: definition.sway_max_angle,
            sway_lerp_speed: definition.sway_lerp_speed,
            sway_pitch_scale: definition.sway_pitch_scale,
            sway_yaw_scale: definition.sway_yaw_scale,
            sway_horiz_scale: definition.sway_horiz_scale,
            sway_vert_scale: definition.sway_vert_scale,
            sway_shell_shock_scale: definition.sway_shell_shock_scale,
            ads_sway_max_angle: definition.ads_sway_max_angle,
            ads_sway_lerp_speed: definition.ads_sway_lerp_speed,
            ads_sway_pitch_scale: definition.ads_sway_pitch_scale,
            ads_sway_yaw_scale: definition.ads_sway_yaw_scale,
            ads_sway_horiz_scale: definition.ads_sway_horiz_scale,
            ads_sway_vert_scale: definition.ads_sway_vert_scale,
        },
        ..WeaponBodyFacts::default()
    })
}

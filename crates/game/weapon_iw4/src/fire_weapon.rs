pub const WEAPTYPE_BULLET: i32 = 0;
pub const WEAPTYPE_GRENADE: i32 = 1;
pub const WEAPTYPE_PROJECTILE: i32 = 2;
pub const WEAPTYPE_SHIELD: i32 = 3;

pub const WEAPCLASS_GRENADE: i32 = 6;
pub const WEAPCLASS_SPREAD: i32 = 4;
pub const WEAPCLASS_TURRET: i32 = 8;
pub const BULLET_MAX_RANGE: f32 = 8192.0;
pub const ROCKET_SPREAD_PLANE: f32 = 16.0;
pub const HITLOC_COUNT: usize = 20;
pub const LOCATION_DAMAGE_IDENTITY: [f32; HITLOC_COUNT] = [1.0; HITLOC_COUNT];

pub fn bake_location_damage(
    weap_type: i32,
    weap_class: i32,
    global: [f32; HITLOC_COUNT],
    weapon: Option<[f32; HITLOC_COUNT]>,
) -> [f32; HITLOC_COUNT] {
    if weap_type == WEAPTYPE_BULLET && weap_class != WEAPCLASS_TURRET {
        let weapon = weapon.unwrap_or(LOCATION_DAMAGE_IDENTITY);
        let mut out = LOCATION_DAMAGE_IDENTITY;
        for i in 0..HITLOC_COUNT {
            out[i] = global[i] * weapon[i];
        }
        out
    } else {
        global
    }
}

/// T6's damage falloff: up to six `(damage, range)` points joined by
/// straight lines (a step is two points one unit apart). A point with no
/// range is unused.
pub const DAMAGE_CURVE_POINTS: usize = 6;
pub type DamageCurve = [(i32, f32); DAMAGE_CURVE_POINTS];

/// A curve worth keeping: at least two used points, ranges never falling.
pub fn damage_curve_is_usable(curve: &DamageCurve) -> bool {
    let mut used = curve.iter().filter(|(_, range)| *range > 0.0);
    let Some(mut last) = used.next() else {
        return false;
    };
    let mut count = 1;
    for point in used {
        if !point.1.is_finite() || point.1 < last.1 || point.0 < 0 {
            return false;
        }
        last = point;
        count += 1;
    }
    count >= 2 && curve[0].0 >= 0
}

/// The damage at `dist` along a usable curve.
pub fn damage_curve_at(curve: &DamageCurve, dist: f32) -> i32 {
    let mut prev: Option<(i32, f32)> = None;
    for &(damage, range) in curve.iter().filter(|(_, range)| *range > 0.0) {
        if dist <= range {
            return match prev {
                Some((d0, r0)) if range > r0 => {
                    let t = ((dist - r0) / (range - r0)).clamp(0.0, 1.0);
                    ((d0 as f32) * (1.0 - t) + (damage as f32) * t) as i32
                }
                _ => damage,
            };
        }
        prev = Some((damage, range));
    }
    prev.map_or(0, |(damage, _)| damage)
}

pub fn location_damage_scale(table: &[f32; HITLOC_COUNT], hitloc: u8) -> f32 {
    let slot = if (hitloc as usize) < HITLOC_COUNT {
        hitloc as usize
    } else {
        0
    };
    table[slot]
}

pub fn location_damage_is_valid(table: &[f32; HITLOC_COUNT]) -> bool {
    table.iter().all(|value| value.is_finite() && *value >= 0.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FireWeaponKind {
    Bullet,
    ThrownGrenade,
    GrenadeLauncher,
    Missile,
}

pub const fn fire_weapon_kind(weap_type: i32, weap_class: i32) -> Option<FireWeaponKind> {
    match weap_type {
        WEAPTYPE_BULLET => Some(FireWeaponKind::Bullet),
        WEAPTYPE_GRENADE => Some(FireWeaponKind::ThrownGrenade),
        WEAPTYPE_PROJECTILE => {
            if weap_class == WEAPCLASS_GRENADE {
                Some(FireWeaponKind::GrenadeLauncher)
            } else {
                Some(FireWeaponKind::Missile)
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod damage_curve_tests {
    use super::*;

    // As read from BO2 common_mp.ff.
    const MP7: DamageCurve = [
        (33, 800.0),
        (22, 801.0),
        (22, 1100.0),
        (0, 0.0),
        (0, 0.0),
        (18, 1100.0),
    ];
    const KSG: DamageCurve = [
        (200, 550.0),
        (75, 551.0),
        (75, 1250.0),
        (0, 0.0),
        (0, 0.0),
        (45, 1251.0),
    ];
    const R870: DamageCurve = [
        (50, 300.0),
        (0, 0.0),
        (0, 0.0),
        (10, 500.0),
        (10, 501.0),
        (10, 650.0),
    ];

    #[test]
    fn bo2_steps_hold_between_points() {
        assert_eq!(damage_curve_at(&MP7, 0.0), 33);
        assert_eq!(damage_curve_at(&MP7, 800.0), 33);
        assert_eq!(damage_curve_at(&MP7, 900.0), 22);
        assert_eq!(damage_curve_at(&MP7, 5000.0), 18);
        assert_eq!(damage_curve_at(&KSG, 500.0), 200);
        assert_eq!(damage_curve_at(&KSG, 900.0), 75);
        assert_eq!(damage_curve_at(&KSG, 2000.0), 45);
    }

    #[test]
    fn unused_points_are_skipped_and_lines_are_linear() {
        assert_eq!(damage_curve_at(&R870, 400.0), 30);
        assert_eq!(damage_curve_at(&R870, 700.0), 10);
        assert!(damage_curve_is_usable(&R870));
    }

    #[test]
    fn flat_or_broken_curves_are_not_usable() {
        assert!(!damage_curve_is_usable(&[
            (95, 3000.0),
            (0, 0.0),
            (0, 0.0),
            (0, 0.0),
            (0, 0.0),
            (0, 0.0)
        ]));
        assert!(!damage_curve_is_usable(&[
            (40, 900.0),
            (30, 500.0),
            (0, 0.0),
            (0, 0.0),
            (0, 0.0),
            (0, 0.0)
        ]));
        assert!(!damage_curve_is_usable(&[(0, 0.0); DAMAGE_CURVE_POINTS]));
    }
}

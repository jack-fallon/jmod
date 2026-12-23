//! COD4 (IW3) weapons for the Sandbox catalog. COD4's `WeaponDef` is one
//! 2168-byte struct (no MW2-style complete/variant split); offsets are
//! OpenAssetTools' IW3 header. Animation slots and weapon classes are
//! remapped onto MW2's numbering, which the runtime reads.

use fastfile_iw3::{Ptr, ScriptStrings, ZonePtr, ZoneStream};

use super::{
    CatalogWeapon, WeaponBodyFacts, WeaponCatalog, WeaponCombatFx, WeaponKickFacts,
    WeaponSoundAliases, WeaponSwayFacts,
};
use weapon_iw4::{WEAPON_ANIM_SLOTS, WeaponIdleInputs, WeaponMovementOfsInputs};

/// COD4 animation slot -> MW2 slot. MW2 inserted BREACH_RAISE after
/// FIRST_RAISE and three STUNNED slots after SPRINT_OUT.
fn mw2_anim_slot(iw3: usize) -> usize {
    match iw3 {
        0..=14 => iw3,
        15..=24 => iw3 + 1,
        _ => iw3 + 4,
    }
}

/// COD4 weapon class -> MW2 (MW2 inserted SNIPER and THROWINGKNIFE).
fn mw2_weap_class(iw3: i32) -> i32 {
    match iw3 {
        0 => 0,
        1..=7 => iw3 + 1,
        8 | 9 => iw3 + 2,
        other => other,
    }
}

/// COD4 `WeaponDef` field offset -> the same field in WaW's (generated
/// from OpenAssetTools' IW3 and T4 headers; fields WaW dropped are absent).
const IW3_TO_T4_WEAPON_FIELDS: &[(u16, u16)] = &[
    (0, 0), // szInternalName
    (4, 4), // szDisplayName
    (8, 8), // szOverlayName
    (12, 12), // gunXModel
    (76, 76), // handXModel
    (80, 80), // szXAnims
    (212, 220), // szModeName
    (216, 224), // hideTags
    (232, 240), // notetrackSoundMapKeys
    (264, 280), // notetrackSoundMapValues
    (296, 320), // playerAnimType
    (300, 324), // weapType
    (304, 328), // weapClass
    (308, 332), // penetrateType
    (312, 336), // impactType
    (316, 340), // inventoryType
    (320, 344), // fireType
    (324, 372), // offhandClass
    (328, 376), // stance
    (332, 380), // viewFlashEffect
    (336, 384), // worldFlashEffect
    (340, 388), // pickupSound
    (344, 392), // pickupSoundPlayer
    (348, 396), // ammoPickupSound
    (352, 400), // ammoPickupSoundPlayer
    (356, 404), // projectileSound
    (360, 408), // pullbackSound
    (364, 412), // pullbackSoundPlayer
    (368, 416), // fireSound
    (372, 420), // fireSoundPlayer
    (376, 424), // fireLoopSound
    (380, 428), // fireLoopSoundPlayer
    (384, 432), // fireStopSound
    (388, 436), // fireStopSoundPlayer
    (392, 440), // fireLastSound
    (396, 444), // fireLastSoundPlayer
    (400, 448), // emptyFireSound
    (404, 452), // emptyFireSoundPlayer
    (408, 464), // meleeSwipeSound
    (412, 468), // meleeSwipeSoundPlayer
    (416, 472), // meleeHitSound
    (420, 476), // meleeMissSound
    (424, 480), // rechamberSound
    (428, 484), // rechamberSoundPlayer
    (432, 488), // reloadSound
    (436, 492), // reloadSoundPlayer
    (440, 496), // reloadEmptySound
    (444, 500), // reloadEmptySoundPlayer
    (448, 504), // reloadStartSound
    (452, 508), // reloadStartSoundPlayer
    (456, 512), // reloadEndSound
    (460, 516), // reloadEndSoundPlayer
    (464, 560), // detonateSound
    (468, 564), // detonateSoundPlayer
    (472, 568), // nightVisionWearSound
    (476, 572), // nightVisionWearSoundPlayer
    (480, 576), // nightVisionRemoveSound
    (484, 580), // nightVisionRemoveSoundPlayer
    (488, 584), // altSwitchSound
    (492, 588), // altSwitchSoundPlayer
    (496, 592), // raiseSound
    (500, 596), // raiseSoundPlayer
    (504, 600), // firstRaiseSound
    (508, 604), // firstRaiseSoundPlayer
    (512, 608), // putawaySound
    (516, 612), // putawaySoundPlayer
    (520, 624), // bounceSound
    (524, 652), // viewShellEjectEffect
    (528, 656), // worldShellEjectEffect
    (532, 660), // viewLastShotEjectEffect
    (536, 664), // worldLastShotEjectEffect
    (540, 668), // reticleCenter
    (544, 672), // reticleSide
    (548, 676), // iReticleCenterSize
    (552, 680), // iReticleSideSize
    (556, 684), // iReticleMinOfs
    (560, 688), // activeReticleType
    (564, 692), // vStandMove
    (576, 704), // vStandRot
    (588, 716), // vDuckedOfs
    (600, 728), // vDuckedMove
    (612, 812), // vDuckedRot
    (624, 824), // vProneOfs
    (636, 836), // vProneMove
    (648, 848), // vProneRot
    (660, 860), // fPosMoveRate
    (664, 864), // fPosProneMoveRate
    (668, 868), // fStandMoveMinSpeed
    (672, 872), // fDuckedMoveMinSpeed
    (676, 876), // fProneMoveMinSpeed
    (680, 880), // fPosRotRate
    (684, 884), // fPosProneRotRate
    (688, 888), // fStandRotMinSpeed
    (692, 892), // fDuckedRotMinSpeed
    (696, 896), // fProneRotMinSpeed
    (700, 900), // worldModel
    (764, 964), // worldClipModel
    (768, 968), // rocketModel
    (772, 972), // knifeModel
    (776, 976), // worldKnifeModel
    (780, 984), // hudIcon
    (784, 988), // hudIconRatio
    (788, 992), // ammoCounterIcon
    (792, 996), // ammoCounterIconRatio
    (796, 1000), // ammoCounterClip
    (800, 1004), // iStartAmmo
    (804, 1008), // szAmmoName
    (808, 1012), // iAmmoIndex
    (812, 1016), // szClipName
    (816, 1020), // iClipIndex
    (820, 1028), // iMaxAmmo
    (824, 1032), // iClipSize
    (828, 1036), // shotCount
    (832, 1040), // szSharedAmmoCapName
    (836, 1044), // iSharedAmmoCapIndex
    (840, 1048), // iSharedAmmoCap
    (844, 1056), // damage
    (848, 1068), // playerDamage
    (852, 1072), // iMeleeDamage
    (856, 1076), // iDamageType
    (860, 1080), // iFireDelay
    (864, 1084), // iMeleeDelay
    (868, 1088), // meleeChargeDelay
    (872, 1092), // iDetonateDelay
    (876, 1096), // iFireTime
    (880, 1100), // iRechamberTime
    (884, 1104), // iRechamberBoltTime
    (888, 1108), // iHoldFireTime
    (892, 1112), // iDetonateTime
    (896, 1116), // iMeleeTime
    (900, 1120), // meleeChargeTime
    (904, 1124), // iReloadTime
    (908, 1128), // reloadShowRocketTime
    (912, 1132), // iReloadEmptyTime
    (916, 1136), // iReloadAddTime
    (920, 1144), // iReloadStartTime
    (924, 1148), // iReloadStartAddTime
    (928, 1152), // iReloadEndTime
    (932, 1156), // iDropTime
    (936, 1160), // iRaiseTime
    (940, 1164), // iAltDropTime
    (944, 1168), // iAltRaiseTime
    (948, 1172), // quickDropTime
    (952, 1176), // quickRaiseTime
    (956, 1180), // iFirstRaiseTime
    (960, 1184), // iEmptyRaiseTime
    (964, 1188), // iEmptyDropTime
    (968, 1192), // sprintInTime
    (972, 1196), // sprintLoopTime
    (976, 1200), // sprintOutTime
    (980, 1212), // nightVisionWearTime
    (984, 1216), // nightVisionWearTimeFadeOutEnd
    (988, 1220), // nightVisionWearTimePowerUp
    (992, 1224), // nightVisionRemoveTime
    (996, 1228), // nightVisionRemoveTimePowerDown
    (1000, 1232), // nightVisionRemoveTimeFadeInStart
    (1004, 1236), // fuseTime
    (1008, 1240), // aiFuseTime
    (1012, 1244), // requireLockonToFire
    (1016, 1248), // noAdsWhenMagEmpty
    (1020, 1252), // avoidDropCleanup
    (1024, 1256), // autoAimRange
    (1028, 1260), // aimAssistRange
    (1032, 1264), // aimAssistRangeAds
    (1036, 1272), // aimPadding
    (1040, 1276), // enemyCrosshairRange
    (1044, 1280), // crosshairColorChange
    (1048, 1284), // moveSpeedScale
    (1052, 1288), // adsMoveSpeedScale
    (1056, 1292), // sprintDurationScale
    (1060, 1296), // fAdsZoomFov
    (1064, 1300), // fAdsZoomInFrac
    (1068, 1304), // fAdsZoomOutFrac
    (1072, 1308), // overlayMaterial
    (1076, 1312), // overlayMaterialLowRes
    (1080, 1316), // overlayReticle
    (1084, 1320), // overlayInterface
    (1088, 1324), // overlayWidth
    (1092, 1328), // overlayHeight
    (1096, 1332), // fAdsBobFactor
    (1100, 1336), // fAdsViewBobMult
    (1104, 1340), // fHipSpreadStandMin
    (1108, 1344), // fHipSpreadDuckedMin
    (1112, 1348), // fHipSpreadProneMin
    (1116, 1352), // hipSpreadStandMax
    (1120, 1356), // hipSpreadDuckedMax
    (1124, 1360), // hipSpreadProneMax
    (1128, 1364), // fHipSpreadDecayRate
    (1132, 1368), // fHipSpreadFireAdd
    (1136, 1372), // fHipSpreadTurnAdd
    (1140, 1376), // fHipSpreadMoveAdd
    (1144, 1380), // fHipSpreadDuckedDecay
    (1148, 1384), // fHipSpreadProneDecay
    (1152, 1388), // fHipReticleSidePos
    (1156, 1392), // iAdsTransInTime
    (1160, 1396), // iAdsTransOutTime
    (1164, 1400), // fAdsIdleAmount
    (1168, 1404), // fHipIdleAmount
    (1172, 1408), // adsIdleSpeed
    (1176, 1412), // hipIdleSpeed
    (1180, 1416), // fIdleCrouchFactor
    (1184, 1420), // fIdleProneFactor
    (1188, 1424), // fGunMaxPitch
    (1192, 1428), // fGunMaxYaw
    (1196, 1432), // swayMaxAngle
    (1200, 1436), // swayLerpSpeed
    (1204, 1440), // swayPitchScale
    (1208, 1444), // swayYawScale
    (1212, 1448), // swayHorizScale
    (1216, 1452), // swayVertScale
    (1220, 1456), // swayShellShockScale
    (1224, 1460), // adsSwayMaxAngle
    (1228, 1464), // adsSwayLerpSpeed
    (1232, 1468), // adsSwayPitchScale
    (1236, 1472), // adsSwayYawScale
    (1240, 1476), // adsSwayHorizScale
    (1244, 1480), // adsSwayVertScale
    (1248, 1484), // bRifleBullet
    (1252, 1488), // armorPiercing
    (1256, 1492), // bBoltAction
    (1260, 1496), // aimDownSight
    (1264, 1500), // bRechamberWhileAds
    (1268, 1504), // adsViewErrorMin
    (1272, 1508), // adsViewErrorMax
    (1276, 1512), // bCookOffHold
    (1280, 1516), // bClipOnly
    (1284, 1528), // adsFireOnly
    (1288, 1532), // cancelAutoHolsterWhenEmpty
    (1292, 1536), // suppressAmmoReserveDisplay
    (1296, 1540), // enhanced
    (1300, 1544), // laserSightDuringNightvision
    (1304, 1552), // killIcon
    (1308, 1556), // killIconRatio
    (1312, 1560), // flipKillIcon
    (1316, 1564), // dpadIcon
    (1320, 1568), // dpadIconRatio
    (1324, 1572), // bNoPartialReload
    (1328, 1576), // bSegmentedReload
    (1332, 1584), // iReloadAmmoAdd
    (1336, 1588), // iReloadStartAdd
    (1340, 1592), // szAltWeaponName
    (1344, 1596), // altWeaponIndex
    (1348, 1600), // iDropAmmoMin
    (1352, 1604), // iDropAmmoMax
    (1356, 1608), // blocksProne
    (1360, 1612), // silenced
    (1364, 1616), // iExplosionRadius
    (1368, 1620), // iExplosionRadiusMin
    (1372, 1624), // iExplosionInnerDamage
    (1376, 1628), // iExplosionOuterDamage
    (1380, 1632), // damageConeAngle
    (1384, 1636), // iProjectileSpeed
    (1388, 1640), // iProjectileSpeedUp
    (1392, 1644), // iProjectileSpeedForward
    (1396, 1648), // iProjectileActivateDist
    (1400, 1652), // projLifetime
    (1404, 1656), // timeToAccelerate
    (1408, 1660), // projectileCurvature
    (1412, 1664), // projectileModel
    (1416, 1668), // projExplosion
    (1420, 1672), // projExplosionEffect
    (1424, 1676), // projExplosionEffectForceNormalUp
    (1428, 1680), // projDudEffect
    (1432, 1684), // projExplosionSound
    (1436, 1688), // projDudSound
    (1440, 1700), // bProjImpactExplode
    (1444, 1704), // stickiness
    (1448, 1708), // hasDetonator
    (1452, 1712), // timedDetonation
    (1456, 1716), // rotate
    (1460, 1720), // holdButtonToThrow
    (1464, 1724), // freezeMovementWhenFiring
    (1468, 1728), // lowAmmoWarningThreshold
    (1472, 1732), // parallelBounce
    (1588, 1856), // perpendicularBounce
    (1704, 1980), // projTrailEffect
    (1708, 1984), // vProjectileColor
    (1720, 1996), // guidedMissileType
    (1724, 2000), // maxSteeringAccel
    (1728, 2004), // projIgnitionDelay
    (1732, 2008), // projIgnitionEffect
    (1736, 2012), // projIgnitionSound
    (1740, 2016), // fAdsAimPitch
    (1744, 2020), // fAdsCrosshairInFrac
    (1748, 2024), // fAdsCrosshairOutFrac
    (1752, 2028), // adsGunKickReducedKickBullets
    (1756, 2032), // adsGunKickReducedKickPercent
    (1760, 2036), // fAdsGunKickPitchMin
    (1764, 2040), // fAdsGunKickPitchMax
    (1768, 2044), // fAdsGunKickYawMin
    (1772, 2048), // fAdsGunKickYawMax
    (1776, 2052), // fAdsGunKickAccel
    (1780, 2056), // fAdsGunKickSpeedMax
    (1784, 2060), // fAdsGunKickSpeedDecay
    (1788, 2064), // fAdsGunKickStaticDecay
    (1792, 2068), // fAdsViewKickPitchMin
    (1796, 2072), // fAdsViewKickPitchMax
    (1800, 2076), // fAdsViewKickYawMin
    (1804, 2080), // fAdsViewKickYawMax
    (1808, 2084), // fAdsViewKickCenterSpeed
    (1812, 2088), // fAdsViewScatterMin
    (1816, 2092), // fAdsViewScatterMax
    (1820, 2096), // fAdsSpread
    (1824, 2100), // hipGunKickReducedKickBullets
    (1828, 2104), // hipGunKickReducedKickPercent
    (1832, 2108), // fHipGunKickPitchMin
    (1836, 2112), // fHipGunKickPitchMax
    (1840, 2116), // fHipGunKickYawMin
    (1844, 2120), // fHipGunKickYawMax
    (1848, 2124), // fHipGunKickAccel
    (1852, 2128), // fHipGunKickSpeedMax
    (1856, 2132), // fHipGunKickSpeedDecay
    (1860, 2136), // fHipGunKickStaticDecay
    (1864, 2140), // fHipViewKickPitchMin
    (1868, 2144), // fHipViewKickPitchMax
    (1872, 2148), // fHipViewKickYawMin
    (1876, 2152), // fHipViewKickYawMax
    (1880, 2156), // fHipViewKickCenterSpeed
    (1884, 2160), // fHipViewScatterMin
    (1888, 2164), // fHipViewScatterMax
    (1892, 2168), // fightDist
    (1896, 2172), // maxDist
    (1900, 2176), // aiVsAiAccuracyGraphName
    (1904, 2180), // aiVsPlayerAccuracyGraphName
    (1908, 2184), // aiVsAiAccuracyGraphKnots
    (1912, 2188), // aiVsPlayerAccuracyGraphKnots
    (1916, 2192), // originalAiVsAiAccuracyGraphKnots
    (1920, 2196), // originalAiVsPlayerAccuracyGraphKnots
    (1924, 2200), // aiVsAiAccuracyGraphKnotCount
    (1928, 2204), // aiVsPlayerAccuracyGraphKnotCount
    (1932, 2208), // originalAiVsAiAccuracyGraphKnotCount
    (1936, 2212), // originalAiVsPlayerAccuracyGraphKnotCount
    (1940, 2216), // iPositionReloadTransTime
    (1944, 2220), // leftArc
    (1948, 2224), // rightArc
    (1952, 2228), // topArc
    (1956, 2232), // bottomArc
    (1960, 2236), // accuracy
    (1964, 2240), // aiSpread
    (1968, 2244), // playerSpread
    (1972, 2248), // minTurnSpeed
    (1980, 2256), // maxTurnSpeed
    (1988, 2264), // pitchConvergenceTime
    (1992, 2268), // yawConvergenceTime
    (1996, 2272), // suppressTime
    (2000, 2276), // maxRange
    (2004, 2280), // fAnimHorRotateInc
    (2008, 2284), // fPlayerPositionDist
    (2012, 2288), // szUseHintString
    (2016, 2292), // dropHintString
    (2020, 2296), // iUseHintStringIndex
    (2024, 2300), // dropHintStringIndex
    (2028, 2304), // horizViewJitter
    (2032, 2308), // vertViewJitter
    (2036, 2312), // szScript
    (2040, 2316), // fOOPosAnimLength
    (2048, 2324), // minDamage
    (2052, 2328), // minPlayerDamage
    (2056, 2332), // fMaxDamageRange
    (2060, 2336), // fMinDamageRange
    (2064, 2340), // destabilizationRateTime
    (2068, 2344), // destabilizationCurvatureMax
    (2072, 2348), // destabilizeDistance
    (2076, 2352), // locationDamageMultipliers
    (2152, 2428), // fireRumble
    (2156, 2432), // meleeImpactRumble
    (2160, 2436), // adsDofStart
    (2164, 2440), // adsDofEnd
];

/// The sprint pose's pivot (forward, left, up) and sideways sign;
/// `JMOD_SPRINT_PIVOT=x,y,z` and `JMOD_SPRINT_SIDE=-1` override them.
fn sprint_tuning() -> ([f32; 3], f32) {
    let pivot = std::env::var("JMOD_SPRINT_PIVOT")
        .ok()
        .and_then(|v| {
            let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (p.len() == 3).then(|| [p[0], p[1], p[2]])
        })
        .unwrap_or([0.0; 3]);
    // WaW's sprint offsets run sideways the other way from the viewmodel
    // offset axes here; its rotation is about the eye, as MW2's is.
    let side = std::env::var("JMOD_SPRINT_SIDE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(-1.0);
    (pivot, side)
}

/// WaW's sprint pose fields (`sprintOfs`, `sprintRot` and the ducked ones).
const T4_SPRINT_OFS: usize = 776;
const T4_SPRINT_ROT: usize = 788;
const T4_DUCKED_SPRINT_OFS: usize = 740;
const T4_DUCKED_SPRINT_ROT: usize = 752;

/// `parallelBounce` / `perpendicularBounce`: (COD4 offset, WaW offset).
/// WaW's arrays are two entries longer, so they are read at their own.
const PARALLEL_BOUNCE: (usize, usize) = (1472, 1732);
const PERPENDICULAR_BOUNCE: (usize, usize) = (1588, 1856);

/// A COD4 field offset in this zone's `WeaponDef`: itself for COD4, the same
/// field's offset for WaW (fields are found by their start; vector members
/// keep their offset within the field).
fn field(s: &ZoneStream<'_>, iw3: usize) -> usize {
    if s.shape() != fastfile_iw3::ZoneShape::T4 {
        return iw3;
    }
    let at = IW3_TO_T4_WEAPON_FIELDS.partition_point(|&(o, _)| usize::from(o) <= iw3);
    let (o, t) = IW3_TO_T4_WEAPON_FIELDS[at.saturating_sub(1)];
    usize::from(t) + (iw3 - usize::from(o))
}

/// WaW anim slot -> COD4's (WaW added bipod DEPLOY and BREAKDOWN at 25-26).
fn iw3_anim_slot_from_t4(t4: usize) -> Option<usize> {
    match t4 {
        0..=24 => Some(t4),
        25 | 26 => None,
        _ => Some(t4 - 2),
    }
}

/// WaW weapon class -> COD4's (WaW added GAS before ITEM).
fn iw3_weap_class_from_t4(t4: i32) -> i32 {
    match t4 {
        9 => 5,
        10 => 9,
        other => other,
    }
}

/// WaW weapon type -> COD4's (gas, bomb and mine throw like grenades).
fn iw3_weap_type_from_t4(t4: i32) -> i32 {
    if t4 >= 4 { 1 } else { t4 }
}

/// WaW impact type -> COD4's (rifle grenades explode as grenades; mortar
/// and tank shells as rockets).
fn iw3_impact_type_from_t4(t4: i32) -> i32 {
    match t4 {
        7 => 6,
        8 => 7,
        9 => 8,
        10 | 11 => 7,
        other => other,
    }
}

/// COD4 and WaW balanced their bolt-action snipers around Stopping Power:
/// without it the M40A3 needs a head or neck shot, the R700 and Kar98k a
/// shot above the belt. jmod makes a scoped bolt-action kill anywhere on
/// the torso without the perk, by giving the torso the head's multiplier
/// wherever the torso's own would leave the target alive.
fn scoped_bolt_action_kills_to_the_torso(mut facts: WeaponBodyFacts) -> WeaponBodyFacts {
    const HEAD: usize = 2;
    const TORSO: [usize; 2] = [4, 5];
    if !facts.bolt_action
        || facts.overlay_reticle == 0
        || facts.weap_type != weapon_iw4::WEAPTYPE_BULLET
    {
        return facts;
    }
    let damage = facts.damage.min(facts.min_damage.max(1)) as f32;
    let Some(table) = facts.location_damage_mult.as_mut() else {
        return facts;
    };
    if damage <= 0.0 || table[HEAD] * damage < 100.0 {
        return facts;
    }
    for slot in TORSO {
        if table[slot] * damage < 100.0 {
            table[slot] = table[HEAD];
        }
    }
    facts
}

fn deref(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Option<Ptr> {
    match s.ptr_at(p, off).ok()? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    }
}

fn string_at(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Option<String> {
    let text = s.cstr(deref(s, p, off)?).ok()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// A `SndAliasCustom`: a pointer to a one-string alias name.
fn sound_at(s: &ZoneStream<'_>, p: Ptr, off: usize) -> Option<String> {
    string_at(s, deref(s, p, off)?, 0)
}

impl WeaponCatalog {
    /// One loaded COD4 `WeaponDef`. `model_name` names a model by the slot
    /// the weapon points at (models load inline, so the slot is not an
    /// offset the stream can follow).
    pub fn capture_iw3(
        &mut self,
        s: &ZoneStream<'_>,
        strings: &ScriptStrings,
        p: Ptr,
        model_name: &dyn Fn(Ptr) -> Option<String>,
        material: &dyn Fn(Ptr) -> Option<(String, Option<String>)>,
        fx_name: &dyn Fn(Ptr) -> Option<String>,
    ) {
        let Some(name) = string_at(s, p, 0) else {
            return;
        };
        let t4 = s.shape() == fastfile_iw3::ZoneShape::T4;
        let o = |off: usize| field(s, off);
        let ns = if t4 {
            crate::AssetNamespace::T4
        } else {
            crate::AssetNamespace::Iw3
        };
        let i32_at = |off| s.i32_at(p, o(off)).unwrap_or(0);
        let f32_at = |off| s.f32_at(p, o(off)).unwrap_or(0.0);
        let vec3_at = |off: usize| [f32_at(off), f32_at(off + 4), f32_at(off + 8)];
        let model = |off: usize| {
            let off = o(off);
            match s.ptr_at(p, off).ok() {
                Some(ZonePtr::Offset(q)) => {
                    model_name(s.resolve_alias(q)).or_else(|| model_name(p.at(off)))
                }
                Some(ZonePtr::Null) | None => None,
                Some(_) => model_name(p.at(off)),
            }
        };

        // Materials bind by the weapon field they load at; read them now,
        // before the next weapon reuses this TEMP header.
        let material_at = |off: usize| match s.ptr_at(p, o(off)).ok()? {
            ZonePtr::Offset(q) => material(q)
                .or_else(|| material(s.resolve_alias(q)))
                .or_else(|| material(p.at(o(off)))),
            ZonePtr::Following | ZonePtr::Insert => material(p.at(o(off))),
            ZonePtr::Null => None,
        };
        let center = material_at(540);
        let side = material_at(544);
        let overlay = material_at(1072);
        // The class menu's picture and the killfeed's icon.
        // COD4's HUD materials bind their images only after this read: the
        // lane resolves them once its images are in and drops the rest
        // (`drop_unimaged_icons`).
        let hud_icon = material_at(780);
        let kill_icon = material_at(1304);
        let fx_at = |off: usize| match s.ptr_at(p, o(off)).ok()? {
            ZonePtr::Offset(q) => fx_name(q)
                .or_else(|| fx_name(s.resolve_alias(q)))
                .or_else(|| fx_name(p.at(o(off)))),
            ZonePtr::Following | ZonePtr::Insert => fx_name(p.at(o(off))),
            ZonePtr::Null => None,
        };
        let combat_fx = WeaponCombatFx {
            view_flash_hint: fx_at(332),
            world_flash_hint: fx_at(336),
            view_shell_eject_hint: fx_at(524),
            world_shell_eject_hint: fx_at(528),
            view_last_shot_eject_hint: fx_at(532),
            world_last_shot_eject_hint: fx_at(536),
            explosion_hint: fx_at(1420),
            namespace: ns,
            ..WeaponCombatFx::default()
        };

        let mut sz_xanims = [const { None }; WEAPON_ANIM_SLOTS];
        for i in 1..if t4 { 35 } else { 33 } {
            let Some(iw3_slot) = (if t4 { iw3_anim_slot_from_t4(i) } else { Some(i) }) else {
                continue;
            };
            let slot = mw2_anim_slot(iw3_slot);
            if slot < WEAPON_ANIM_SLOTS {
                sz_xanims[slot] = string_at(s, p, 80 + 4 * i);
            }
        }
        // WaW guns (and some COD4 ones) ship no sprint anims; WaW poses the
        // viewmodel procedurally instead (see `procedural_sprint`). Empty
        // sprint slots play the idle anim under that pose rather than
        // leaving the viewmodel unposed.
        for iw3_slot in 22..=24 {
            let slot = mw2_anim_slot(iw3_slot);
            if slot < WEAPON_ANIM_SLOTS && sz_xanims[slot].is_none() {
                sz_xanims[slot] = sz_xanims[1].clone();
            }
        }
        let hide_tags = (0..8)
            .filter_map(|i| {
                let id = s.u16_at(p, o(216) + i * 2).ok()?;
                (id != 0)
                    .then(|| strings.get(s, id).map(str::to_owned))
                    .flatten()
            })
            .collect();

        let sounds = WeaponSoundAliases {
            pickup: sound_at(s, p, o(340)),
            pickup_player: sound_at(s, p, o(344)),
            ammo_pickup: sound_at(s, p, o(348)),
            ammo_pickup_player: sound_at(s, p, o(352)),
            pullback: sound_at(s, p, o(360)),
            pullback_player: sound_at(s, p, o(364)),
            fire: sound_at(s, p, o(368)),
            fire_player: sound_at(s, p, o(372)),
            fire_loop: sound_at(s, p, o(376)),
            fire_loop_player: sound_at(s, p, o(380)),
            fire_stop: sound_at(s, p, o(384)),
            fire_stop_player: sound_at(s, p, o(388)),
            fire_last: sound_at(s, p, o(392)),
            fire_last_player: sound_at(s, p, o(396)),
            empty_fire: sound_at(s, p, o(400)),
            empty_fire_player: sound_at(s, p, o(404)),
            melee_swipe: sound_at(s, p, o(408)),
            melee_swipe_player: sound_at(s, p, o(412)),
            melee_hit: sound_at(s, p, o(416)),
            melee_miss: sound_at(s, p, o(420)),
            rechamber: sound_at(s, p, o(424)),
            rechamber_player: sound_at(s, p, o(428)),
            reload: sound_at(s, p, o(432)),
            reload_player: sound_at(s, p, o(436)),
            reload_empty: sound_at(s, p, o(440)),
            reload_empty_player: sound_at(s, p, o(444)),
            reload_start: sound_at(s, p, o(448)),
            reload_start_player: sound_at(s, p, o(452)),
            reload_end: sound_at(s, p, o(456)),
            reload_end_player: sound_at(s, p, o(460)),
            alt_switch: sound_at(s, p, o(488)),
            alt_switch_player: sound_at(s, p, o(492)),
            raise: sound_at(s, p, o(496)),
            raise_player: sound_at(s, p, o(500)),
            first_raise: sound_at(s, p, o(504)),
            first_raise_player: sound_at(s, p, o(508)),
            putaway: sound_at(s, p, o(512)),
            putaway_player: sound_at(s, p, o(516)),
            ..WeaponSoundAliases::default()
        };

        let kick = WeaponKickFacts {
            ads_gun_kick_reduced_kick_bullets: i32_at(1752),
            ads_gun_kick_reduced_kick_percent: f32_at(1756),
            ads_gun_kick_pitch_min: f32_at(1760),
            ads_gun_kick_pitch_max: f32_at(1764),
            ads_gun_kick_yaw_min: f32_at(1768),
            ads_gun_kick_yaw_max: f32_at(1772),
            ads_gun_kick_accel: f32_at(1776),
            ads_gun_kick_speed_max: f32_at(1780),
            ads_gun_kick_speed_decay: f32_at(1784),
            ads_gun_kick_static_decay: f32_at(1788),
            ads_view_kick_pitch_min: f32_at(1792),
            ads_view_kick_pitch_max: f32_at(1796),
            ads_view_kick_yaw_min: f32_at(1800),
            ads_view_kick_yaw_max: f32_at(1804),
            f_ads_view_kick_center_speed: f32_at(1808),
            hip_gun_kick_reduced_kick_bullets: i32_at(1824),
            hip_gun_kick_reduced_kick_percent: f32_at(1828),
            hip_gun_kick_pitch_min: f32_at(1832),
            hip_gun_kick_pitch_max: f32_at(1836),
            hip_gun_kick_yaw_min: f32_at(1840),
            hip_gun_kick_yaw_max: f32_at(1844),
            hip_gun_kick_accel: f32_at(1848),
            hip_gun_kick_speed_max: f32_at(1852),
            hip_gun_kick_speed_decay: f32_at(1856),
            hip_gun_kick_static_decay: f32_at(1860),
            hip_view_kick_pitch_min: f32_at(1864),
            hip_view_kick_pitch_max: f32_at(1868),
            hip_view_kick_yaw_min: f32_at(1872),
            hip_view_kick_yaw_max: f32_at(1876),
            f_hip_view_kick_center_speed: f32_at(1880),
            ..WeaponKickFacts::default()
        };
        let sway = WeaponSwayFacts {
            sway_max_angle: f32_at(1196),
            sway_lerp_speed: f32_at(1200),
            sway_pitch_scale: f32_at(1204),
            sway_yaw_scale: f32_at(1208),
            sway_horiz_scale: f32_at(1212),
            sway_vert_scale: f32_at(1216),
            sway_shell_shock_scale: f32_at(1220),
            ads_sway_max_angle: f32_at(1224),
            ads_sway_lerp_speed: f32_at(1228),
            ads_sway_pitch_scale: f32_at(1232),
            ads_sway_yaw_scale: f32_at(1236),
            ads_sway_horiz_scale: f32_at(1240),
            ads_sway_vert_scale: f32_at(1244),
        };
        let surf_types = if t4 { 31 } else { 29 };
        let bounce_table = |(iw3_off, t4_off): (usize, usize)| {
            let base = if t4 { t4_off } else { iw3_off };
            let mut table = [0.0f32; 31];
            for (i, v) in table.iter_mut().enumerate() {
                *v = s.f32_at(p, base + 4 * i.min(surf_types - 1)).unwrap_or(0.0);
            }
            table
        };
        let iw3_class = if t4 { iw3_weap_class_from_t4(i32_at(304)) } else { i32_at(304) };
        // Per-millisecond, as MW2's loader stores 1 / adsTransTime.
        let ads_rate = |ms: i32| if ms > 0 { 1.0 / ms as f32 } else { 0.0 };
        let facts = WeaponBodyFacts {
            body_resolved: true,
            fire_time_ms: i32_at(876),
            fire_delay_ms: i32_at(860),
            hold_fire_time_ms: i32_at(888),
            raise_time_ms: i32_at(936),
            drop_time_ms: i32_at(932),
            alternate_raise_time_ms: i32_at(944),
            alternate_drop_time_ms: i32_at(940),
            quick_raise_time_ms: i32_at(952),
            quick_drop_time_ms: i32_at(948),
            reload_show_rocket_time_ms: i32_at(908),
            reload_ammo_add: i32_at(1332),
            weap_type: if t4 { iw3_weap_type_from_t4(i32_at(300)) } else { i32_at(300) },
            player_anim_type: i32_at(296),
            weap_class: mw2_weap_class(iw3_class),
            penetrate_type: i32_at(308),
            impact_type: if t4 { iw3_impact_type_from_t4(i32_at(312)) } else { i32_at(312) },
            inventory_type: i32_at(316),
            fire_type: i32_at(320),
            offhand_class: i32_at(324),
            ammo_counter_clip: i32_at(796),
            start_ammo: i32_at(800),
            ammo_index: i32_at(808),
            clip_index: i32_at(816),
            max_ammo: i32_at(820),
            clip_size: i32_at(824),
            shots_per_fire: i32_at(828).max(1),
            damage: i32_at(844),
            min_damage: i32_at(2048),
            min_player_damage: i32_at(2052),
            melee_damage: i32_at(852),
            melee_time_ms: i32_at(896),
            melee_delay_ms: i32_at(864),
            melee_charge_time_ms: i32_at(900),
            melee_charge_delay_ms: i32_at(868),
            rechamber_time_ms: i32_at(880),
            reload_time_ms: i32_at(904),
            reload_add_time_ms: i32_at(916),
            reload_empty_time_ms: i32_at(912),
            // COD4 has no iReloadEmptyAddTime.
            reload_empty_add_time_ms: 0,
            penetrate_multiplier: 1.0,
            reload_start_time_ms: i32_at(920),
            reload_start_add_time_ms: i32_at(924),
            reload_end_time_ms: i32_at(928),
            sprint_raise_time_ms: i32_at(968),
            sprint_loop_time_ms: i32_at(972),
            sprint_drop_time_ms: i32_at(976),
            night_vision_wear_time: i32_at(980),
            fuse_time_ms: i32_at(1004),
            auto_aim_range: f32_at(1024),
            aim_assist_range: f32_at(1028),
            aim_assist_range_ads: f32_at(1032),
            move_speed_scale: f32_at(1048),
            ads_move_speed_scale: f32_at(1052),
            sprint_duration_scale: f32_at(1056),
            ads_zoom_fov: f32_at(1060),
            ads_zoom_in_frac: f32_at(1064),
            ads_zoom_out_frac: f32_at(1068),
            overlay_reticle: i32_at(1080),
            overlay_interface: i32_at(1084),
            ads_overlay_width: f32_at(1088),
            ads_overlay_height: f32_at(1092),
            ads_bob_factor_at_0x330: f32_at(1096),
            ads_view_bob_mult_at_0x334: f32_at(1100),
            hip_spread_stand_min: f32_at(1104),
            hip_spread_ducked_min: f32_at(1108),
            hip_spread_prone_min: f32_at(1112),
            hip_spread_stand_max: f32_at(1116),
            hip_spread_ducked_max: f32_at(1120),
            hip_spread_prone_max: f32_at(1124),
            hip_spread_decay_rate: f32_at(1128),
            hip_spread_fire_add: f32_at(1132),
            hip_spread_turn_add: f32_at(1136),
            hip_spread_move_add: f32_at(1140),
            hip_spread_ducked_decay: f32_at(1144),
            hip_spread_prone_decay: f32_at(1148),
            hip_reticle_side_pos: f32_at(1152),
            ads_in_rate: ads_rate(i32_at(1156)),
            ads_out_rate: ads_rate(i32_at(1160)),
            i_reticle_side_size: i32_at(552),
            i_reticle_min_ofs: i32_at(556),
            idle: WeaponIdleInputs {
                ads_idle_amount_at_0x36c: f32_at(1164),
                hip_idle_amount_at_0x370: f32_at(1168),
                ads_idle_speed_at_0x374: f32_at(1172),
                hip_idle_speed_at_0x378: f32_at(1176),
                idle_crouch_factor_at_0x37c: f32_at(1180),
                idle_prone_factor_at_0x380: f32_at(1184),
            },
            movement: WeaponMovementOfsInputs {
                stand_move_at_0x138: vec3_at(564),
                stand_rot_at_0x144: vec3_at(576),
                ducked_move_at_0x174: vec3_at(600),
                ducked_rot_at_0x180: vec3_at(612),
                prone_move_at_0x198: vec3_at(636),
                prone_rot_at_0x1a4: vec3_at(648),
                pos_move_rate_at_0x1b0: f32_at(660),
                pos_prone_move_rate_at_0x1b4: f32_at(664),
                stand_move_min_speed_at_0x1b8: f32_at(668),
                ducked_move_min_speed_at_0x1bc: f32_at(672),
                prone_move_min_speed_at_0x1c0: f32_at(676),
                pos_rot_rate_at_0x1c4: f32_at(680),
                pos_prone_rot_rate_at_0x1c8: f32_at(684),
                // WaW's sprint pose (no COD4 counterpart; read at WaW's own
                // offsets).
                procedural_sprint: t4
                    .then(|| {
                        let raw = |o: usize| s.f32_at(p, o).unwrap_or(0.0);
                        let v3 = |o: usize| [raw(o), raw(o + 4), raw(o + 8)];
                        weapon_iw4::ProceduralSprintPose {
                            ofs: v3(T4_SPRINT_OFS),
                            rot: v3(T4_SPRINT_ROT),
                            ducked_ofs: v3(T4_DUCKED_SPRINT_OFS),
                            ducked_rot: v3(T4_DUCKED_SPRINT_ROT),
                            pivot: sprint_tuning().0,
                            side_sign: sprint_tuning().1,
                        }
                    })
                    .filter(|pose| pose.ofs != [0.0; 3] || pose.rot != [0.0; 3]),
                ..WeaponMovementOfsInputs::default()
            },
            aim_down_sight: i32_at(1260) != 0,
            no_ads_when_mag_empty: i32_at(1016) != 0,
            ads_fire_only: i32_at(1284) != 0,
            rifle_bullet: i32_at(1248) != 0,
            bolt_action: i32_at(1256) != 0,
            rechamber_while_ads: i32_at(1264) != 0,
            cook_off_hold: i32_at(1276) != 0,
            clip_only: i32_at(1280) != 0,
            no_partial_reload: i32_at(1324) != 0,
            segmented_reload: i32_at(1328) != 0,
            reload_start_add: i32_at(1336),
            explosion_radius: i32_at(1364),
            explosion_radius_min: i32_at(1368),
            explosion_inner_damage: i32_at(1372),
            explosion_outer_damage: i32_at(1376),
            projectile_speed: i32_at(1384),
            low_ammo_warning_threshold: f32_at(1468),
            ads_aim_pitch: f32_at(1740),
            ads_crosshair_in_frac: f32_at(1744),
            ads_crosshair_out_frac: f32_at(1748),
            ads_spread: f32_at(1820),
            max_damage_range: f32_at(2056),
            min_damage_range: f32_at(2060),
            // locationDamageMultipliers sit inline (19 entries, IW4's order).
            location_damage_mult: crate::weapon_location_damage(
                crate::WeaponLocationLayout::NoShield,
                &(0..weapon_iw4::HITLOC_COUNT - 1)
                    .map(|i| f32_at(2076 + 4 * i))
                    .collect::<Vec<_>>(),
            ),
            kill_icon_ratio: i32_at(1308),
            // Projectile bounce per surface type (COD4 has 29, WaW 31; the
            // rest repeat COD4's last).
            parallel_bounce: Some(bounce_table(PARALLEL_BOUNCE)),
            perpendicular_bounce: Some(bounce_table(PERPENDICULAR_BOUNCE)),
            kick,
            sway,
            // Not read from COD4/WaW defs: their guns switch to an empty
            // weapon, and no offhand hold cancels. Weapon switching asks for
            // both, and panicked on a COD4/WaW gun without them.
            select_requires_ammo_at_0x667: Some(false),
            offhand_hold_is_cancelable_at_0x681: Some(false),
            ..WeaponBodyFacts::default()
        };
        let facts = scoped_bolt_action_kills_to_the_torso(facts);

        // A scope's overlay material is shared (WaW's `scope_overlay_mp`); a
        // gun loaded after the first one names it through an alias the
        // slot lookup can miss. A scoped gun without one borrows the
        // overlay its game's other scoped guns resolved.
        let wants_overlay = facts.overlay_reticle != 0;
        let overlay = overlay.or_else(|| {
            wants_overlay
                .then(|| {
                    self.entries
                        .iter()
                        .filter(|w| w.namespace == ns)
                        .find_map(|w| {
                            w.overlay_material
                                .clone()
                                .map(|m| (m, w.overlay_image.clone()))
                        })
                })
                .flatten()
        });
        if let Some((material, image)) = &overlay {
            for w in self.entries.iter_mut().filter(|w| {
                w.namespace == ns && w.overlay_material.is_none() && w.facts.overlay_reticle != 0
            }) {
                w.overlay_material = Some(material.clone());
                w.overlay_image = image.clone();
            }
        }
        self.entries.push(CatalogWeapon {
            camo_models: Vec::new(),
            attached_models: Default::default(),
            t6_clip_models: Default::default(),
            t6_attachments: Vec::new(),
            t6_attachment_stats: Vec::new(),
            namespace: ns,
            alternate_weapon: string_at(s, p, o(1340)),
            reticle_center_slot: None,
            reticle_side_slot: None,
            name,
            // COD4 headers live in the reused TEMP block, so their address is
            // no identity, and COD4 variants never share a def anyway.
            weap_def: None,
            display_name_key: string_at(s, p, o(4)),
            reticle: crate::WeaponReticleAssets {
                center_material: center.as_ref().map(|(name, _)| name.clone()),
                side_material: side.as_ref().map(|(name, _)| name.clone()),
                center_image: center.as_ref().and_then(|(_, image)| image.clone()),
                side_image: side.as_ref().and_then(|(_, image)| image.clone()),
                center_size: i32_at(548),
                side_size: i32_at(552),
                center_authored: center.is_some(),
                side_authored: side.is_some(),
                ..Default::default()
            },
            hud_material_edges: Default::default(),
            overlay_material: overlay.as_ref().map(|(name, _)| name.clone()),
            overlay_image: overlay.and_then(|(_, image)| image),
            overlay_material_slot: None,
            scope_name: None,
            scope_rows: Default::default(),
            iw5_attachment_slots: std::array::from_fn(|_| None),
            iw5_reload_overrides: Vec::new(),
            iw5_anim_overrides: Vec::new(),
            iw5_fx_overrides: Vec::new(),
            iw5_notetrack_overrides: Vec::new(),
            hud_icon: hud_icon.as_ref().map(|(name, _)| name.clone()),
            hud_icon_slot: None,
            pickup_icon: None,
            pickup_icon_slot: None,
            pickup_icon_image: None,
            pickup_icon_ratio: 0,
            hud_icon_ratio: i32_at(784),
            hud_icon_image: hud_icon.and_then(|(_, image)| image),
            dpad_icon: None,
            dpad_icon_image: None,
            dpad_icon_atlas: None,
            dpad_icon_ratio: 0,
            kill_icon: kill_icon.as_ref().map(|(name, _)| name.clone()),
            kill_icon_slot: None,
            kill_icon_image: kill_icon.and_then(|(_, image)| image),
            proj_trail: None,
            proj_trail_slot: None,
            proj_beacon: None,
            proj_beacon_slot: None,
            proj_ignition: None,
            proj_ignition_slot: None,
            projectile_fx: Default::default(),
            gun_xmodel: model(12),
            hand_xmodel: model(76),
            world_model: model(700),
            projectile_model: model(1412),
            // COD4's weapon defaults leave the RPG rocket on guns that never
            // fire one; only rocket launchers (class 6) mount it.
            rocket_model: (iw3_class == 6).then(|| model(768)).flatten(),
            sz_xanims,
            sz_xanims_right: [const { None }; WEAPON_ANIM_SLOTS],
            sz_xanims_left: [const { None }; WEAPON_ANIM_SLOTS],
            dual_wield_partner: None,
            secondary_gun_xmodel: None,
            // WaW's melee clips are knife-only (`viewmodel_knife_slash`):
            // without the knife the gun just drops out of view. COD4's
            // swing the gun's own viewmodel and need nothing here.
            knife_xmodel: t4.then(|| model(772)).flatten(),
            hide_tags,
            sounds,
            combat_fx,
            combat_slots: Default::default(),
            facts,
        });
    }
}

#[cfg(test)]
mod scoped_bolt_action_tests {
    use super::*;

    fn m40a3() -> WeaponBodyFacts {
        // COD4 m40a3_mp as read from common_mp.ff.
        let mut table = [1.0; weapon_iw4::HITLOC_COUNT];
        table[1..6].copy_from_slice(&[1.5, 1.5, 1.5, 1.1, 1.1]);
        WeaponBodyFacts {
            damage: 70,
            min_damage: 70,
            bolt_action: true,
            overlay_reticle: 1,
            weap_type: weapon_iw4::WEAPTYPE_BULLET,
            location_damage_mult: Some(table),
            ..WeaponBodyFacts::default()
        }
    }

    #[test]
    fn m40a3_kills_to_the_torso_and_limbs_stay() {
        let t = scoped_bolt_action_kills_to_the_torso(m40a3()).location_damage_mult.unwrap();
        assert_eq!(&t[2..6], &[1.5, 1.5, 1.5, 1.5]);
        assert_eq!(t[6], 1.0);
        assert_eq!(t[12], 1.0);
    }

    #[test]
    fn semi_auto_and_iron_sights_are_left_alone() {
        let mut semi = m40a3();
        semi.bolt_action = false;
        assert_eq!(scoped_bolt_action_kills_to_the_torso(semi), semi);
        let mut iron = m40a3();
        iron.overlay_reticle = 0;
        assert_eq!(scoped_bolt_action_kills_to_the_torso(iron), iron);
    }
}

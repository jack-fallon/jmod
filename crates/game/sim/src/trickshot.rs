//! Trickshot-lobby assists, each a per-player cheat (so host-only, like the
//! rest): explosive bullets (EB) kill enemies near where a shot lands, the
//! aimbot kills the enemy nearest the crosshair on every shot, and one-shot
//! snipers turn any sniper hit into a kill (no hitmarkers on a trickshot).

use crate::combat::Emission;
use crate::frame::FrameWorld;
use crate::identities::DamageSource;
use crate::match_state::ClientLifecycle;
use crate::world::{ClientId, Tick};

/// How far from a shot's impact EB reaches, in units, for strengths 1-4;
/// strength 5 picks like the aimbot.
pub const EB_RADII: [f32; 4] = [64.0, 128.0, 256.0, 512.0];

/// Damage that kills through any armour or perk.
const LETHAL: i32 = 100_000;

/// IW4's `WEAPCLASS_SNIPER`.
const WEAPCLASS_SNIPER: i32 = 1;

/// The middle of a standing player, from their origin.
const BODY_HEIGHT: f32 = 40.0;

/// Upper torso, so a headshots-only mode does not count it as a headshot.
const HITLOC_TORSO_UPPER: u8 = 4;

/// Sniper rifles of the games that file them as rifles (COD4, WaW, BO1,
/// BO2), by the weapon's base name.
const RIFLE_CLASS_SNIPERS: [&str; 15] = [
    // COD4
    "m40a3", "m21", "dragunov", "remington700", "barrett",
    // WaW
    "ptrs41",
    // BO1
    "l96a1", "wa2000", "psg1", "mosin_scope",
    // BO2
    "dsr50", "ballista", "as50", "svu", "xpr50",
];

/// Whether `weapon` is a sniper rifle, whichever game it came from.
pub(crate) fn is_sniper(world: &FrameWorld, weapon: u32) -> bool {
    let Some(facts) = world.combat_facts_for(weapon) else {
        return false;
    };
    if facts.weap_class == WEAPCLASS_SNIPER {
        return true;
    }
    if facts.weap_class != 0 {
        return false;
    }
    let name = world.weapon_script_name(weapon).to_ascii_lowercase();
    let base = name.rsplit(['/', ':']).next().unwrap_or(&name);
    let base = base.strip_suffix("_mp").unwrap_or(base);
    // WaW's scoped bolt-actions (`springfield_scoped`, `mosinrifle_scoped`).
    if base.contains("_scoped") {
        return true;
    }
    RIFLE_CLASS_SNIPERS
        .iter()
        .any(|sniper| base == *sniper || base.starts_with(&format!("{sniper}_")))
}

/// Whether this attacker's bullet hits on the target land as one-shot kills.
pub(crate) fn one_shot_sniper(world: &FrameWorld, attacker: ClientId, weapon: u32) -> bool {
    world
        .client_meta(attacker)
        .is_some_and(|meta| meta.cheats.one_shot_snipers)
        && is_sniper(world, weapon)
}

/// A sniper round to the head, neck or torso kills, as the snipers do in
/// their own games (head, neck, torso, upper arms); forearms, hands and legs
/// take the weapon's own damage.
pub(crate) fn sniper_body_shot_kills(world: &FrameWorld, weapon: u32, hitloc: u8) -> bool {
    // 0: a body box with no hit location (some bodies leave the pelvis
    // unclassified); 1..=5 head to stomach; 6, 7: upper arms.
    (0..=7).contains(&hitloc) && is_sniper(world, weapon)
}

/// After a bullet's trace: EB around `impact`, and the aimbot's pick.
pub(crate) fn after_shot(world: &mut FrameWorld, tick: Tick, em: &Emission, impact: [f32; 3]) {
    // Once per trigger pull, not once per shotgun pellet.
    if em.pellet.0 != 0 {
        return;
    }
    let Some(cheats) = world.client_meta(em.attacker).map(|meta| meta.cheats) else {
        return;
    };
    if !cheats.explosive_bullets && !cheats.aimbot {
        return;
    }
    let enemies = enemies_of(world, em.attacker);
    let mut victims = Vec::new();
    let eb_level = cheats.eb_level();
    let eb_as_aimbot = cheats.explosive_bullets && usize::from(eb_level) > EB_RADII.len();
    if cheats.aimbot || eb_as_aimbot {
        let pick = enemies
            .iter()
            .map(|(id, centre)| {
                let to: [f32; 3] = std::array::from_fn(|k| centre[k] - em.origin[k]);
                let len = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt().max(1e-3);
                let cos = (to[0] * em.direction[0] + to[1] * em.direction[1] + to[2] * em.direction[2])
                    / len;
                (*id, cos)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = pick {
            victims.push(id);
        }
    }
    if cheats.explosive_bullets && !eb_as_aimbot {
        let radius = EB_RADII[usize::from(eb_level.max(1)) - 1];
        for (id, centre) in &enemies {
            let d: [f32; 3] = std::array::from_fn(|k| centre[k] - impact[k]);
            if (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= radius && !victims.contains(id) {
                victims.push(*id);
            }
        }
    }
    for victim in victims {
        let Some(target_life) = world.client_meta(victim).map(|meta| meta.life_sequence) else {
            continue;
        };
        let attempt = crate::DamageAttempt {
            source: DamageSource::Shot(em.shot_id),
            pellet: em.pellet,
            attacker: em.attacker,
            attacker_life: em.attacker_life,
            target: victim,
            target_life,
            weapon: em.weapon,
            amount: LETHAL,
            killcam_entity_start_time: 0,
            inflictor_origin: None,
            hitloc: HITLOC_TORSO_UPPER,
        };
        let _ = crate::damage::apply_damage_attempt(world, tick, &attempt);
    }
}

/// Living players `attacker` may hurt, with the middle of each body.
fn enemies_of(world: &FrameWorld, attacker: ClientId) -> Vec<(ClientId, [f32; 3])> {
    let team_game = world.bootstrap_ref().kind.is_team();
    let own_team = world.client_meta(attacker).map(|meta| meta.client_state_team);
    world
        .client_ids_sorted()
        .into_iter()
        .filter(|id| *id != attacker)
        .filter_map(|id| {
            let meta = world.client_meta(id)?;
            if meta.lifecycle != ClientLifecycle::Alive || meta.cheats.god {
                return None;
            }
            if team_game
                && own_team.is_some_and(|team| {
                    team != entity_iw4::TEAM_FREE && team == meta.client_state_team
                })
            {
                return None;
            }
            let origin = world.player(id)?.origin;
            Some((id, [origin[0], origin[1], origin[2] + BODY_HEIGHT]))
        })
        .collect()
}

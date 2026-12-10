//! A sandbox map's game-mode pieces as the entities the modes read: its
//! Domination flags, bomb sites and S&D bomb become the triggers, flag
//! descriptors and site models a retail map authors, and its spawns take the
//! team modes' spawn classes. With them a sandbox map plays as Domination,
//! Demolition or Search and Destroy as well as Sandbox.

use asset_world::{FlagDescriptor, MapTriggerHull, MapUseTrigger, SpawnPoint};

use super::layout::{Objective, ObjectiveKind, SandboxMap, Spawn, SpawnTeam};
use crate::session_load::PreparedMatch;

/// Ordinals past any the host's entity list uses, so the objectives' script
/// models never share an id with a host model.
const FIRST_ORDINAL: u32 = 60_000;
/// A Domination flag's capture radius and height (MW2's own flags).
pub const FLAG_RADIUS: f32 = 160.0;
pub const FLAG_HEIGHT: f32 = 128.0;
/// A bomb site's use box, half sizes around the crate.
pub const SITE_HALF: [f32; 3] = [48.0, 48.0, 40.0];
/// The crate a bomb site shows.
pub const SITE_MODEL: &str = "com_bomb_objective";
/// The S&D bomb's pickup radius.
const BOMB_RADIUS: f32 = 48.0;

/// The objective letters in order, each kind counted on its own.
pub fn labels(objectives: &[Objective]) -> Vec<String> {
    let mut used: Vec<(ObjectiveKind, String)> = objectives
        .iter()
        .filter(|o| !o.label.trim().is_empty())
        .map(|o| (o.kind, o.label.trim().to_ascii_lowercase()))
        .collect();
    objectives
        .iter()
        .map(|o| {
            let own = o.label.trim().to_ascii_lowercase();
            if !own.is_empty() {
                return own;
            }
            let next = (b'a'..=b'z')
                .map(|c| (c as char).to_string())
                .find(|l| !used.iter().any(|(k, u)| *k == o.kind && u == l))
                .unwrap_or_else(|| "z".into());
            used.push((o.kind, next.clone()));
            next
        })
        .collect()
}

/// The triggers and flag descriptors for `map`'s objectives.
pub fn triggers(map: &SandboxMap) -> (Vec<MapUseTrigger>, Vec<FlagDescriptor>) {
    let labels = labels(&map.objectives);
    let mut triggers = Vec::new();
    let flags: Vec<usize> = (0..map.objectives.len())
        .filter(|&i| map.objectives[i].kind == ObjectiveKind::Flag)
        .collect();
    for (i, (objective, label)) in map.objectives.iter().zip(&labels).enumerate() {
        let ordinal = FIRST_ORDINAL + i as u32;
        let base = MapUseTrigger {
            hulls: None,
            target: String::new(),
            source_ordinal: ordinal,
            classname: "trigger_radius".into(),
            origin: objective.origin,
            angles: [0.0; 3],
            targetname: String::new(),
            script_label: format!("_{label}"),
            gameobject: String::new(),
            radius: None,
            height: None,
            model: String::new(),
            target_struct_angles: None,
        };
        triggers.push(match objective.kind {
            ObjectiveKind::Flag => MapUseTrigger {
                targetname: "flag_primary".into(),
                gameobject: "dom".into(),
                radius: Some(FLAG_RADIUS),
                height: Some(FLAG_HEIGHT),
                ..base
            },
            ObjectiveKind::BombSite => MapUseTrigger {
                classname: "trigger_use_touch".into(),
                targetname: "bombzone".into(),
                gameobject: "dd sd bombzone".into(),
                target: site_visual(label),
                hulls: Some(vec![MapTriggerHull {
                    mid: [0.0, 0.0, SITE_HALF[2]],
                    half: SITE_HALF,
                    slabs: Vec::new(),
                }]),
                ..base
            },
            ObjectiveKind::Bomb => MapUseTrigger {
                targetname: gamemode_names::SD_BOMB_PICKUP.into(),
                gameobject: "sd".into(),
                radius: Some(BOMB_RADIUS),
                height: Some(72.0),
                script_label: String::new(),
                ..base
            },
            ObjectiveKind::CtfAllies | ObjectiveKind::CtfAxis => MapUseTrigger {
                targetname: if objective.kind == ObjectiveKind::CtfAxis {
                    gamemode_names::CTF_TRIGGER_AXIS
                } else {
                    gamemode_names::CTF_TRIGGER_ALLIES
                }
                .into(),
                gameobject: "ctf".into(),
                radius: Some(64.0),
                height: Some(128.0),
                script_label: String::new(),
                ..base
            },
            ObjectiveKind::HqRadio => MapUseTrigger {
                classname: "trigger_multiple".into(),
                targetname: gamemode_names::HQ_TRIGGER.into(),
                gameobject: "hq".into(),
                hulls: Some(vec![MapTriggerHull { mid: [0.0, 0.0, HQ_HALF[2]], half: HQ_HALF, slabs: Vec::new() }]),
                script_label: String::new(),
                ..base
            },
        });
    }
    // Every flag neighbours every other: Domination spawns near the flags a
    // team holds.
    let name = |i: usize| format!("flag{}", i + 1);
    let descriptors = flags
        .iter()
        .map(|&i| FlagDescriptor {
            origin: map.objectives[i].origin,
            script_linkname: name(i),
            script_linkto: flags
                .iter()
                .filter(|&&j| j != i)
                .map(|&j| name(j))
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect();
    (triggers, descriptors)
}

/// The names the modes look for, kept here so `assets` need not depend on
/// the game-mode crate.
mod gamemode_names {
    pub const SD_BOMB_PICKUP: &str = "sd_bomb_pickup_trig";
    pub const CTF_TRIGGER_ALLIES: &str = "ctf_trig_allies";
    pub const CTF_TRIGGER_AXIS: &str = "ctf_trig_axis";
    pub const CTF_VISUAL_ALLIES: &str = "ctf_flag_allies";
    pub const CTF_VISUAL_AXIS: &str = "ctf_flag_axis";
    pub const HQ_TRIGGER: &str = "radiotrigger";
    pub const HQ_RADIO: &str = "hq_hardpoint";
}

/// An HQ spot's capture box (half size), standing on its origin.
const HQ_HALF: [f32; 3] = [128.0, 128.0, 64.0];

fn site_visual(label: &str) -> String {
    format!("sandbox_bombsite_{label}")
}

/// Puts `map`'s objectives in the match: triggers, flag descriptors and the
/// bomb sites' crates.
pub fn install(prepared: &mut PreparedMatch, map: &SandboxMap) {
    if map.objectives.is_empty() {
        return;
    }
    let (triggers, descriptors) = triggers(map);
    let labels = labels(&map.objectives);
    let world = &mut prepared.world;
    for (i, objective) in map.objectives.iter().enumerate() {
        if objective.kind != ObjectiveKind::HqRadio {
            continue;
        }
        // The HQ's mark: the bomb site crate, as the radio.
        world.script_model_instances.push(crate::ScriptModelSceneInstance {
            id: crate::ScriptModelId::from_source_ordinal(FIRST_ORDINAL + 2000 + i as u32),
            dobj_state: xmodel_runtime::DObjSemanticState::bind_pose(SITE_MODEL.to_owned(), 1, 1),
            current_model: crate::MapXModelAssetKey(SITE_MODEL.to_owned()),
            transform: bevy::prelude::Transform {
                translation: bevy::prelude::Vec3::from_array(objective.origin),
                rotation: bevy::prelude::Quat::from_rotation_z(objective.yaw.to_radians()),
                scale: bevy::prelude::Vec3::ONE,
            },
            lighting_origin: objective.origin,
            metadata: crate::ScriptModelMetadata {
                gameobject: "hq".into(),
                targetname: gamemode_names::HQ_RADIO.into(),
                ..Default::default()
            },
        });
    }
    for (i, (objective, label)) in map.objectives.iter().zip(&labels).enumerate() {
        if objective.kind != ObjectiveKind::BombSite {
            continue;
        }
        let key = crate::MapXModelAssetKey(SITE_MODEL.to_owned());
        if world.map_xmodel_scene_assets.get(&key).is_none() {
            diag::warn!(World, "sandbox: bomb site crate `{SITE_MODEL}` is not a model of the host; the site is unmarked");
        }
        world.script_model_instances.push(crate::ScriptModelSceneInstance {
            // Past the triggers' own ordinals.
            id: crate::ScriptModelId::from_source_ordinal(FIRST_ORDINAL + 1000 + i as u32),
            dobj_state: xmodel_runtime::DObjSemanticState::bind_pose(SITE_MODEL.to_owned(), 1, 1),
            current_model: key,
            transform: bevy::prelude::Transform {
                translation: bevy::prelude::Vec3::from_array(objective.origin),
                rotation: bevy::prelude::Quat::from_rotation_z(objective.yaw.to_radians()),
                scale: bevy::prelude::Vec3::ONE,
            },
            lighting_origin: objective.origin,
            metadata: crate::ScriptModelMetadata {
                gameobject: "bombzone".into(),
                targetname: site_visual(label),
                ..Default::default()
            },
        });
    }
    diag::info!(
        World,
        "sandbox: objectives {} ({} flags, {} bomb sites, {} bombs)",
        map.objectives.len(),
        descriptors.len(),
        map.objectives.iter().filter(|o| o.kind == ObjectiveKind::BombSite).count(),
        map.objectives.iter().filter(|o| o.kind == ObjectiveKind::Bomb).count(),
    );
    world.map_use_triggers.extend(triggers);
    world.flag_descriptors.extend(descriptors);
}

/// A retail map's own objectives the edits replace: its flags when the
/// edits place flags, its bomb sites (and their crates) when they place
/// sites, its bomb when they place one.
pub fn drop_replaced(prepared: &mut PreparedMatch, map: &SandboxMap) {
    let count = |kind| map.objectives.iter().filter(|o| o.kind == kind).count();
    // Domination needs 2 flags and the bomb modes 2 sites: fewer join the
    // map's own instead of replacing them.
    let (flags, sites, bomb) =
        (count(ObjectiveKind::Flag) >= 2, count(ObjectiveKind::BombSite) == 2, count(ObjectiveKind::Bomb) >= 1);
    let ctf = count(ObjectiveKind::CtfAllies) >= 1 && count(ObjectiveKind::CtfAxis) >= 1;
    let hq = count(ObjectiveKind::HqRadio) >= 2;
    if !(flags || sites || bomb || ctf || hq) {
        return;
    }
    let world = &mut prepared.world;
    let mut visuals = Vec::new();
    world.map_use_triggers.retain(|t| {
        let name = t.targetname.as_str();
        let drop = (flags && matches!(name, "flag_primary" | "flag_secondary"))
            || (sites && matches!(name, "bombzone" | "sd_bombzone" | "dd_bombzone" | "dd_overtime_bombzone"))
            || (bomb && name == gamemode_names::SD_BOMB_PICKUP)
            || (ctf && matches!(name, gamemode_names::CTF_TRIGGER_ALLIES | gamemode_names::CTF_TRIGGER_AXIS))
            || (hq && name == gamemode_names::HQ_TRIGGER);
        if drop && !t.target.is_empty() && t.source_ordinal < FIRST_ORDINAL {
            visuals.push(t.target.clone());
        }
        !drop || t.source_ordinal >= FIRST_ORDINAL
    });
    if flags {
        world.flag_descriptors.clear();
    }
    // The dropped sites' crates (and their wrecked copies, by exploder).
    let exploders: Vec<String> = world
        .script_model_instances
        .iter()
        .filter(|m| visuals.contains(&m.metadata.targetname) && !m.metadata.script_exploder.is_empty())
        .map(|m| m.metadata.script_exploder.clone())
        .collect();
    let before = world.script_model_instances.len();
    world.script_model_instances.retain(|m| {
        !(visuals.contains(&m.metadata.targetname)
            || (!m.metadata.script_exploder.is_empty() && exploders.contains(&m.metadata.script_exploder))
            || (bomb && m.metadata.targetname == "sd_bomb")
            || (ctf && matches!(m.metadata.targetname.as_str(), gamemode_names::CTF_VISUAL_ALLIES | gamemode_names::CTF_VISUAL_AXIS))
            // The map's own HQ radios (ours have their own ordinals).
            || (hq && m.metadata.targetname == gamemode_names::HQ_RADIO && m.id.source_ordinal() < FIRST_ORDINAL))
    });
    diag::info!(
        World,
        "map edits: the map's own {} replaced ({} site models removed)",
        [(flags, "flags"), (sites, "bomb sites"), (bomb, "bomb"), (ctf, "CTF flags"), (hq, "HQ spots")]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, what)| *what)
            .collect::<Vec<_>>()
            .join(", "),
        before - world.script_model_instances.len()
    );
}

/// The modes `map` can be played in besides Sandbox, by gametype token.
pub fn modes(map: &SandboxMap) -> Vec<&'static str> {
    let count = |kind| map.objectives.iter().filter(|o| o.kind == kind).count();
    let mut modes = vec!["dm", "war"];
    if count(ObjectiveKind::Flag) >= 2 {
        modes.push("dom");
    }
    if count(ObjectiveKind::BombSite) == 2 {
        modes.push("dd");
        if count(ObjectiveKind::Bomb) >= 1 {
            modes.push("sd");
        }
    }
    if count(ObjectiveKind::CtfAllies) >= 1 && count(ObjectiveKind::CtfAxis) >= 1 {
        modes.push("ctf");
    }
    if count(ObjectiveKind::HqRadio) >= 2 {
        modes.push("koth");
    }
    modes
}

/// Each spawn under every mode's classes: deathmatch, team deathmatch,
/// Domination, Demolition and Search and Destroy. A team's spawns start that
/// team; spawns for both teams alternate between them at the start.
pub fn spawn_points(spawns: &[Spawn]) -> Vec<SpawnPoint> {
    let mut out = Vec::new();
    for (i, spawn) in spawns.iter().enumerate() {
        let allies = match spawn.team {
            SpawnTeam::Allies => Some(true),
            SpawnTeam::Axis => Some(false),
            SpawnTeam::Any => None,
        };
        let starts_allies = allies.unwrap_or(i % 2 == 0);
        let mut classes = vec![
            "mp_dm_spawn",
            "mp_tdm_spawn",
            "mp_dom_spawn",
            if starts_allies { "mp_tdm_spawn_allies_start" } else { "mp_tdm_spawn_axis_start" },
            if starts_allies { "mp_dom_spawn_allies_start" } else { "mp_dom_spawn_axis_start" },
            if starts_allies { "mp_dd_spawn_attacker_start" } else { "mp_dd_spawn_defender_start" },
            if starts_allies { "mp_sd_spawn_attacker" } else { "mp_sd_spawn_defender" },
            if starts_allies { "mp_ctf_spawn_allies_start" } else { "mp_ctf_spawn_axis_start" },
        ];
        match allies {
            Some(true) => classes.extend(["mp_dd_spawn_attacker", "mp_ctf_spawn_allies"]),
            Some(false) => classes.extend(["mp_dd_spawn_defender", "mp_ctf_spawn_axis"]),
            None => classes.extend(["mp_dd_spawn_attacker", "mp_dd_spawn_defender", "mp_ctf_spawn_allies", "mp_ctf_spawn_axis"]),
        }
        for classname in classes {
            out.push(SpawnPoint {
                classname: classname.to_owned(),
                origin: spawn.origin,
                angles: [0.0, spawn.yaw, 0.0],
                script_linkto: String::new(),
                script_destructable_area: String::new(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn objective(kind: ObjectiveKind, x: f32, label: &str) -> Objective {
        Objective { kind, origin: [x, 0.0, 0.0], label: label.into(), yaw: 0.0, group: String::new() }
    }

    #[test]
    fn unlabelled_objectives_take_the_next_free_letter_of_their_kind() {
        let objectives = vec![
            objective(ObjectiveKind::Flag, 0.0, "b"),
            objective(ObjectiveKind::Flag, 1.0, ""),
            objective(ObjectiveKind::BombSite, 2.0, ""),
            objective(ObjectiveKind::Flag, 3.0, ""),
        ];
        assert_eq!(labels(&objectives), ["b", "a", "a", "c"]);
    }

    #[test]
    fn flags_and_sites_become_the_triggers_the_modes_read() {
        let map = SandboxMap {
            objectives: vec![
                objective(ObjectiveKind::Flag, 0.0, ""),
                objective(ObjectiveKind::Flag, 500.0, ""),
                objective(ObjectiveKind::BombSite, 1000.0, ""),
                objective(ObjectiveKind::BombSite, 2000.0, ""),
                objective(ObjectiveKind::Bomb, 3000.0, ""),
            ],
            ..Default::default()
        };
        let (triggers, descriptors) = triggers(&map);
        assert_eq!(triggers[0].targetname, "flag_primary");
        assert_eq!(triggers[1].script_label, "_b");
        assert_eq!(triggers[2].targetname, "bombzone");
        assert_eq!(triggers[3].target, "sandbox_bombsite_b");
        assert!(triggers[2].hulls.as_ref().is_some_and(|h| h.len() == 1));
        assert_eq!(triggers[4].targetname, "sd_bomb_pickup_trig");
        assert_eq!(descriptors.len(), 2);
        assert_eq!(descriptors[0].script_linkto, "flag2");
        assert_eq!(modes(&map), ["dm", "war", "dom", "dd", "sd"]);
    }

    #[test]
    fn team_spawns_start_their_team() {
        let spawns = [
            Spawn { team: SpawnTeam::Axis, ..Default::default() },
            Spawn { team: SpawnTeam::Allies, ..Default::default() },
        ];
        let points = spawn_points(&spawns);
        let classes = |i: usize| -> Vec<&str> {
            points.iter().filter(|p| p.origin == spawns[i].origin).map(|p| p.classname.as_str()).collect()
        };
        // Both stand at the origin; count per class instead.
        let all = classes(0);
        assert_eq!(all.iter().filter(|c| **c == "mp_dom_spawn_axis_start").count(), 1);
        assert_eq!(all.iter().filter(|c| **c == "mp_dom_spawn_allies_start").count(), 1);
        assert_eq!(all.iter().filter(|c| **c == "mp_dd_spawn_defender").count(), 1);
        assert_eq!(all.iter().filter(|c| **c == "mp_dd_spawn_attacker").count(), 1);
    }
}

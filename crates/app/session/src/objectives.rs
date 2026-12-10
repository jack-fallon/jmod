use assets::{MapUseTrigger, PreparedWorld};
use bevy::prelude::*;
use gamemode_iw4::{GameModeKind, Team};

/// What `prepare` finds for the sim: bomb-site visuals, carried objects and
/// HQ radios, applied once the sim is installed.
#[derive(Default)]
pub(crate) struct ObjectivePrep {
    pub sites: Vec<(u32, Vec<u32>, Vec<u32>)>,
    pub portables: Vec<sim::Portable>,
    pub radios: Vec<sim::Radio>,
}

fn is_site_trigger(kind: GameModeKind, trigger: &MapUseTrigger) -> bool {
    let named = match kind {
        GameModeKind::Demolition | GameModeKind::SearchAndDestroy => {
            trigger.targetname == "bombzone"
        }
        GameModeKind::Sabotage => {
            trigger.targetname == gamemode_iw4::sab::SITE_ALLIES
                || trigger.targetname == gamemode_iw4::sab::SITE_AXIS
        }
        _ => false,
    };
    named && gamemode_iw4::gameobject_survives(&trigger.gameobject, kind)
}

/// A trigger's hulls in world space; radius triggers become one box.
fn world_hulls(trigger: &MapUseTrigger) -> Option<Vec<sim::ObjectiveHull>> {
    if let Some(hulls) = trigger.hulls.as_ref().filter(|h| !h.is_empty()) {
        return Some(
            hulls
                .iter()
                .map(|h| sim::ObjectiveHull {
                    mid: std::array::from_fn(|i| h.mid[i] + trigger.origin[i]),
                    half: h.half,
                    slabs: h
                        .slabs
                        .iter()
                        .map(|(dir, mid, half)| {
                            (
                                *dir,
                                mid + (0..3).map(|i| dir[i] * trigger.origin[i]).sum::<f32>(),
                                *half,
                            )
                        })
                        .collect(),
                })
                .collect(),
        );
    }
    let (radius, height) = (trigger.radius?, trigger.height.unwrap_or(128.0));
    let mut mid = trigger.origin;
    mid[2] += height * 0.5;
    Some(vec![sim::ObjectiveHull {
        mid,
        half: [radius, radius, height * 0.5],
        slabs: Vec::new(),
    }])
}

fn captured(world: &PreparedWorld, model: &str) -> bool {
    matches!(
        world.map_xmodel_scene_assets.get_name(model),
        Some(
            assets::MapXModelSceneAsset::Iw4(_)
                | assets::MapXModelSceneAsset::Iw5(_)
                | assets::MapXModelSceneAsset::T5(_)
        )
    )
}

/// The authored model named `targetname`, shown as `model`, or a new one at
/// the trigger when the map has none. Returns its source and placement.
fn carried_visual(
    world: &mut PreparedWorld,
    targetname: &str,
    model: &str,
    trigger: &MapUseTrigger,
    kind: GameModeKind,
) -> (u32, [f32; 3]) {
    if let Some(instance) = world
        .script_model_instances
        .iter_mut()
        .find(|m| m.metadata.targetname == targetname)
    {
        if instance.current_model.0 != model {
            instance.current_model = assets::MapXModelAssetKey(model.to_owned());
            instance.dobj_state =
                assets::dobj::DObjSemanticState::bind_pose(model.to_owned(), 1, 1);
        }
        return (
            instance.id.source_ordinal(),
            instance.transform.translation.to_array(),
        );
    }
    world
        .script_model_instances
        .push(assets::ScriptModelSceneInstance {
            id: assets::ScriptModelId::from_source_ordinal(trigger.source_ordinal),
            current_model: assets::MapXModelAssetKey(model.to_owned()),
            transform: Transform::from_translation(Vec3::from_array(trigger.origin)),
            lighting_origin: trigger.origin,
            dobj_state: assets::dobj::DObjSemanticState::bind_pose(model.to_owned(), 1, 1),
            metadata: assets::ScriptModelMetadata {
                gameobject: kind.token().to_owned(),
                targetname: targetname.to_owned(),
                ..Default::default()
            },
        });
    (trigger.source_ordinal, trigger.origin)
}

fn portable(
    source: u32,
    origin: [f32; 3],
    label: &str,
    owner: Team,
    radius: f32,
    height: f32,
) -> sim::Portable {
    sim::Portable {
        view: sim::ObjectiveView {
            id: source,
            model_source: source,
            label: label.to_owned(),
            origin,
            owner,
            ..Default::default()
        },
        home: origin,
        radius,
        height,
        ..Default::default()
    }
}

pub(crate) fn prepare(
    world: &mut PreparedWorld,
    triggers: &[MapUseTrigger],
    kind: GameModeKind,
) -> Result<ObjectivePrep, String> {
    let mut prep = ObjectivePrep::default();
    for trigger in triggers {
        let model = match kind {
            GameModeKind::Domination
                if matches!(
                    trigger.targetname.as_str(),
                    "flag_primary" | "flag_secondary"
                ) && gamemode_iw4::gameobject_survives(&trigger.gameobject, kind) =>
            {
                gamemode_iw4::dom::FLAG_MODEL_NEUTRAL
            }
            _ if is_site_trigger(kind, trigger) => gamemode_iw4::dd::PLANTED_MODEL,
            _ => continue,
        };
        if !captured(world, model) {
            return Err(format!("objective model {model} not captured"));
        }
        if kind.is_bomb_mode() {
            if trigger.angles != [0.0; 3] || trigger.hulls.as_ref().is_none_or(Vec::is_empty) {
                return Err(format!(
                    "bomb site {} requires unrotated authored trigger hulls",
                    trigger.targetname
                ));
            }
            let visuals: Vec<_> = world
                .script_model_instances
                .iter()
                .filter(|m| !trigger.target.is_empty() && m.metadata.targetname == trigger.target)
                .collect();
            if visuals.is_empty() {
                return Err(format!(
                    "bomb site {} has no target visuals {}",
                    trigger.targetname, trigger.target
                ));
            }
            let mut intact: Vec<u32> = visuals.iter().map(|m| m.id.source_ordinal()).collect();
            for visual in &visuals {
                if let assets::ScriptBrushModelLink::Linked(brush) = &visual.metadata.brush_link {
                    intact.push(brush.source_ordinal);
                }
            }
            let groups: Vec<&str> = visuals
                .iter()
                .map(|m| m.metadata.script_exploder.as_str())
                .filter(|g| !g.is_empty())
                .collect();
            let destroyed: Vec<u32> = world
                .script_model_instances
                .iter()
                .filter(|m| {
                    groups.contains(&m.metadata.script_exploder.as_str())
                        && gamemode_iw4::setup_exploders_hides(
                            &m.current_model.0,
                            &m.metadata.targetname,
                            &m.metadata.script_exploder,
                        )
                })
                .map(|m| m.id.source_ordinal())
                .collect();
            prep.sites.push((trigger.source_ordinal, intact, destroyed));
        }
        let [pitch, yaw, roll] = trigger.angles.map(f32::to_radians);
        world
            .script_model_instances
            .push(assets::ScriptModelSceneInstance {
                id: assets::ScriptModelId::from_source_ordinal(trigger.source_ordinal),
                current_model: assets::MapXModelAssetKey(model.to_owned()),
                transform: Transform {
                    translation: Vec3::from_array(trigger.origin),
                    rotation: Quat::from_euler(EulerRot::ZYX, yaw, pitch, roll),
                    scale: Vec3::ONE,
                },
                lighting_origin: trigger.origin,
                dobj_state: assets::dobj::DObjSemanticState::bind_pose(model.to_owned(), 1, 1),
                metadata: assets::ScriptModelMetadata {
                    gameobject: kind.token().to_owned(),
                    ..Default::default()
                },
            });
    }
    if kind.is_bomb_mode() && prep.sites.len() != 2 {
        return Err(format!(
            "{} requires exactly two authored sites",
            kind.display_name()
        ));
    }
    let named = |name: &str| triggers.iter().find(|t| t.targetname == name);
    match kind {
        GameModeKind::SearchAndDestroy | GameModeKind::Sabotage => {
            let (pickup, visual) = if kind == GameModeKind::Sabotage {
                (
                    gamemode_iw4::sab::BOMB_PICKUP_TRIGGER,
                    gamemode_iw4::sab::BOMB_VISUAL,
                )
            } else {
                (
                    gamemode_iw4::sd::BOMB_PICKUP_TRIGGER,
                    gamemode_iw4::sd::BOMB_VISUAL,
                )
            };
            let trigger = named(pickup).ok_or(format!("no {pickup} trigger"))?;
            let (source, origin) =
                carried_visual(world, visual, gamemode_iw4::sd::BOMB_MODEL, trigger, kind);
            prep.portables
                .push(portable(source, origin, "BOMB", Team::Free, 48.0, 72.0));
        }
        GameModeKind::CaptureTheFlag => {
            if !captured(world, gamemode_iw4::dom::FLAG_MODEL_NEUTRAL) {
                return Err("CTF flag model not captured".into());
            }
            for axis in [false, true] {
                let name = gamemode_iw4::ctf::flag_trigger(axis);
                let trigger = named(name).ok_or(format!("no {name} trigger"))?;
                let (source, origin) = carried_visual(
                    world,
                    gamemode_iw4::ctf::flag_visual(axis),
                    gamemode_iw4::dom::FLAG_MODEL_NEUTRAL,
                    trigger,
                    kind,
                );
                let team = if axis { Team::Axis } else { Team::Allies };
                prep.portables.push(portable(
                    source,
                    origin,
                    "FLAG",
                    team,
                    trigger.radius.unwrap_or(64.0),
                    trigger.height.unwrap_or(128.0),
                ));
            }
        }
        GameModeKind::Headquarters => {
            let radio_triggers: Vec<_> = triggers
                .iter()
                .filter(|t| t.targetname == gamemode_iw4::koth::RADIO_TRIGGER)
                .filter_map(|t| Some((t, world_hulls(t)?)))
                .collect();
            for radio in world
                .script_model_instances
                .iter()
                .filter(|m| m.metadata.targetname == gamemode_iw4::koth::RADIO_TARGETNAME)
            {
                let origin = radio.transform.translation.to_array();
                let inside = |hulls: &[sim::ObjectiveHull]| {
                    hulls
                        .iter()
                        .any(|h| (0..3).all(|i| (origin[i] - h.mid[i]).abs() <= h.half[i] + 32.0))
                };
                let distance = |t: &MapUseTrigger| {
                    (0..3)
                        .map(|i| (t.origin[i] - origin[i]).powi(2))
                        .sum::<f32>()
                        .sqrt()
                };
                let Some((_, hulls)) = radio_triggers
                    .iter()
                    .find(|(_, hulls)| inside(hulls))
                    .or_else(|| {
                        radio_triggers
                            .iter()
                            .filter(|(t, _)| distance(t) < 256.0)
                            .min_by(|(a, _), (b, _)| distance(a).total_cmp(&distance(b)))
                    })
                else {
                    continue;
                };
                let mut sources = vec![radio.id.source_ordinal()];
                if !radio.metadata.target.is_empty() {
                    sources.extend(
                        world
                            .script_model_instances
                            .iter()
                            .filter(|m| m.metadata.targetname == radio.metadata.target)
                            .map(|m| m.id.source_ordinal()),
                    );
                }
                prep.radios.push(sim::Radio {
                    view: sim::ObjectiveView {
                        id: radio.id.source_ordinal(),
                        model_source: radio.id.source_ordinal(),
                        label: "HQ".to_owned(),
                        origin,
                        ..Default::default()
                    },
                    hulls: hulls.clone(),
                    sources,
                });
            }
            if prep.radios.len() < 2 {
                return Err(format!(
                    "Headquarters needs at least two radios in triggers; found {}",
                    prep.radios.len()
                ));
            }
        }
        _ => {}
    }
    Ok(prep)
}

pub(crate) fn install(
    world: &mut sim::SimWorld,
    weapons: &assets::WeaponRegistry,
    triggers: &[MapUseTrigger],
    kind: GameModeKind,
) -> Result<(), String> {
    world.objectives = sim::ObjectiveMatch {
        round_remaining_ms: sim::round_time_limit_ms(kind),
        ..Default::default()
    };
    if kind == GameModeKind::Domination {
        world.objectives.flags = world
            .use_objects()
            .iter()
            .filter(|o| o.callback_kind == gamemode_iw4::UseCallbackKind::DomFlag)
            .map(|o| {
                let trigger = triggers
                    .iter()
                    .find(|t| {
                        t.origin == o.script_origin
                            && t.script_label.trim_start_matches('_').eq_ignore_ascii_case(
                                o.script_label.as_str().trim_start_matches('_'),
                            )
                    })
                    .ok_or("DOM flag model has no authored trigger")?;
                Ok(sim::ObjectiveView {
                    id: o.id,
                    model_source: trigger.source_ordinal,
                    label: trigger.script_label.trim_start_matches('_').to_uppercase(),
                    origin: o.script_origin,
                    ..Default::default()
                })
            })
            .collect::<Result<_, String>>()?;
    }
    if kind.is_bomb_mode() {
        for (slot, name) in [
            gamemode_iw4::dd::BRIEFCASE_PLANT,
            gamemode_iw4::dd::BRIEFCASE_DEFUSE,
        ]
        .into_iter()
        .enumerate()
        {
            let id = weapons
                .resolve_index(&format!("iw4:weapon/{name}"))
                .map_err(|_| format!("DD weapon missing: {name}"))?
                .ok_or("empty DD weapon")?;
            diag::info!(
                Sim,
                "DD use weapon: {name} id={id} gun={:?} idle={:?}",
                weapons.gun_xmodel_of(id),
                weapons.idle_anim_of(id)
            );
            world.objectives.use_weapons[slot] = id;
        }
        for trigger in triggers.iter().filter(|t| is_site_trigger(kind, t)) {
            if trigger.angles != [0.0; 3] {
                return Err("rotated DD trigger requires transformed hulls".to_owned());
            }
            let hulls: Vec<sim::ObjectiveHull> = if let Some(hulls) = &trigger.hulls {
                hulls
                    .iter()
                    .map(|h| sim::ObjectiveHull {
                        mid: std::array::from_fn(|i| h.mid[i] + trigger.origin[i]),
                        half: h.half,
                        slabs: h
                            .slabs
                            .iter()
                            .map(|(dir, mid, half)| {
                                (
                                    *dir,
                                    mid + (0..3).map(|i| dir[i] * trigger.origin[i]).sum::<f32>(),
                                    *half,
                                )
                            })
                            .collect(),
                    })
                    .collect()
            } else {
                return Err(format!(
                    "DD site {} missing authored trigger hulls ({})",
                    trigger.script_label, trigger.model
                ));
            };
            if hulls.is_empty() {
                return Err("DD trigger has no hulls".to_owned());
            }
            let mins = std::array::from_fn(|i| {
                hulls
                    .iter()
                    .map(|h| h.mid[i] - h.half[i])
                    .fold(f32::INFINITY, f32::min)
            });
            let maxs = std::array::from_fn(|i| {
                hulls
                    .iter()
                    .map(|h| h.mid[i] + h.half[i])
                    .fold(f32::NEG_INFINITY, f32::max)
            });
            // Sabotage's sites belong to fixed teams; the others are the
            // defenders', set once the attackers are known.
            let owner = if trigger.targetname == gamemode_iw4::sab::SITE_ALLIES {
                Team::Allies
            } else {
                Team::Axis
            };
            world.objectives.bombs.push(sim::BombSite {
                view: sim::ObjectiveView {
                    id: trigger.source_ordinal,
                    model_source: trigger.source_ordinal,
                    label: trigger.script_label.trim_start_matches('_').to_uppercase(),
                    origin: trigger.origin,
                    owner,
                    ..Default::default()
                },
                intact_sources: Vec::new(),
                destroyed_sources: Vec::new(),
                hulls,
                mins,
                maxs,
                planted_at_ms: None,
                planter: None,
                bomb_origin: trigger.origin,
                bomb_angles: [0.0; 3],
                destroyed: false,
                user: None,
                return_weapon: None,
                hold: gamemode_iw4::UseHoldLoopState::begin(),
            });
        }
        let bombs = &mut world.objectives.bombs;
        if kind == GameModeKind::Sabotage {
            bombs.sort_by_key(|b| b.view.owner as u8);
            if bombs.len() != 2 || bombs[0].view.owner == bombs[1].view.owner {
                return Err("Sabotage requires one site per team".to_owned());
            }
        } else {
            bombs.sort_by(|a, b| a.view.label.cmp(&b.view.label));
            if bombs.len() != 2 || bombs[0].view.label != "A" || bombs[1].view.label != "B" {
                return Err(format!(
                    "{} requires authored bomb sites A and B",
                    kind.display_name()
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn flag_models(
    catalog: &assets::MenuCatalog,
    arena: Option<&str>,
    zone: &str,
) -> Result<[String; 3], String> {
    let row = arena.and_then(|text| assets::arena_charsets(text, zone));
    let table = catalog
        .string_table(gamemode_iw4::FACTION_TABLE)
        .ok_or("DOM faction table missing")?;
    let axis = row
        .as_ref()
        .and_then(|row| row.axischar.as_deref())
        .unwrap_or(gamemode_iw4::DEFAULT_AXIS_CHARSET);
    let allies = row
        .as_ref()
        .and_then(|row| row.allieschar.as_deref())
        .unwrap_or(gamemode_iw4::DEFAULT_ALLIES_CHARSET);
    let models = [
        gamemode_iw4::dom::FLAG_MODEL_NEUTRAL.to_owned(),
        table.lookup_col(axis, 10).to_owned(),
        table.lookup_col(allies, 10).to_owned(),
    ];
    if models.iter().any(String::is_empty) {
        return Err("DOM faction flag model missing".to_owned());
    }
    Ok(models)
}

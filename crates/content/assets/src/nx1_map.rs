mod characters;
mod guests;
pub(crate) use guests::{dress as dress_guests, preview as preview_guest};
mod coverage;
mod effects;
mod facts;
mod hud;
mod lighting;
mod materials;
mod textures;
pub mod ui;
mod weapon_audio;
pub(crate) mod weapons;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use asset_world::{
    CameraRangeKind, CameraSurfRange, CameraSurfRanges, DpvsWorldData, RetailWorldVertexPayload,
    WorldDraw, make_material_batches,
};
use dpvs_iw4::{AabbNodeView, Bounds, CPlane, SurfRange};
use fastfile_nx1::{Ptr, ZoneStream};

use crate::session_load::PreparedMatch;

const MIN_FFA_SPAWNS: usize = 8;

/// The spawn classes NX1 MP maps author for the modes the match can run:
/// deathmatch, team deathmatch and the objective modes.
const NX1_SPAWN_CLASSNAMES: &[&str] = &[
    "mp_tdm_spawn",
    "mp_tdm_spawn_allies_start",
    "mp_tdm_spawn_axis_start",
    "mp_dm_spawn",
    "mp_dm_spawn_start",
    "mp_dom_spawn",
    "mp_dom_spawn_allies_start",
    "mp_dom_spawn_axis_start",
    "mp_dd_spawn_attacker",
    "mp_dd_spawn_attacker_a",
    "mp_dd_spawn_attacker_b",
    "mp_dd_spawn_attacker_start",
    "mp_dd_spawn_defender",
    "mp_dd_spawn_defender_a",
    "mp_dd_spawn_defender_b",
    "mp_dd_spawn_defender_start",
    "mp_sd_spawn_attacker",
    "mp_sd_spawn_defender",
    "mp_sab_spawn_allies",
    "mp_sab_spawn_allies_start",
    "mp_sab_spawn_axis",
    "mp_sab_spawn_axis_start",
    "mp_ctf_spawn_allies",
    "mp_ctf_spawn_allies_start",
    "mp_ctf_spawn_axis",
    "mp_ctf_spawn_axis_start",
];

/// The script models the objective modes own (bomb sites and their
/// destroyed exploders), as match entities: Demolition finds a site's
/// visuals through its trigger's target. They draw with the donor's model of
/// the same name when it has one.
fn install_objective_models(prepared: &mut PreparedMatch, text: &str) -> usize {
    let world = &mut prepared.world;
    let mut installed = 0;
    for placement in asset_world::script_model_placements_from_entity_text(text) {
        if !placement
            .gameobject
            .split_ascii_whitespace()
            .any(|object| matches!(object, "bombzone" | "dd" | "sd" | "sab" | "ctf" | "hq"))
        {
            continue;
        }
        place_script_model(world, placement, "NX1 objective model not in the donor");
        installed += 1;
    }
    installed
}

/// Adds a script model where `placement` puts it, drawn with the loaded
/// model of that name; one that is not loaded is `missing`.
pub(crate) fn place_script_model(
    world: &mut crate::session_load::PreparedWorld,
    placement: asset_world::ScriptModelPlacement,
    missing: &'static str,
) {
    let current_model = crate::MapXModelAssetKey(placement.model.clone());
    if world.map_xmodel_scene_assets.get(&current_model).is_none() {
        world.map_xmodel_scene_assets.insert(
            current_model.clone(),
            crate::MapXModelSceneAsset::Unavailable {
                reason: missing,
            },
        );
    }
    let [pitch, yaw, roll] = placement.angles.map(f32::to_radians);
    world.script_model_instances.push(crate::ScriptModelSceneInstance {
        id: placement.id,
        dobj_state: xmodel_runtime::DObjSemanticState::bind_pose(placement.model.clone(), 1, 1),
        current_model,
        transform: bevy::prelude::Transform {
            translation: bevy::prelude::Vec3::from_array(placement.origin),
            rotation: bevy::prelude::Quat::from_euler(
                bevy::math::EulerRot::ZYX,
                yaw,
                pitch,
                roll,
            ),
            scale: bevy::prelude::Vec3::ONE,
        },
        lighting_origin: placement.lighting_origin.unwrap_or(placement.origin),
        metadata: crate::ScriptModelMetadata {
            gameobject: placement.gameobject,
            targetname: placement.targetname,
            script_noteworthy: placement.script_noteworthy,
            destructible_type: placement.destructible_type,
            destructible_def: placement.destructible_def,
            t5_destructible: None,
            target: placement.target,
            script_exploder: placement.script_exploder,
            brush_link: placement.brush_link,
            script_accumulate: placement.script_accumulate,
            script_threshold: placement.script_threshold,
            script_destructable_area: placement.script_destructable_area,
            script_fxid: placement.script_fxid,
        },
    });
}

/// Objective modes each NX1 map lays out for real. Every map carries every
/// mode's entities, but most keep untouched template sites a few hundred
/// units apart; these spread their objectives across the map (measured from
/// the MapEnts, 2026-10-25). Non-NX1 maps return `None`.
pub fn objective_modes(key: &str) -> Option<&'static [&'static str]> {
    let stem = asset_transport::nx1_maps::map_stem(key)?;
    Some(match stem.strip_prefix("mp_nx_").unwrap_or(stem) {
        "deadzone" => &["dom", "dd", "sd"],
        "fallout" | "leg_crash" | "leg_over" | "leg_term" | "sandstorm" | "seaport" | "stasis" => {
            &["dom", "dd", "sd", "sab", "ctf", "koth"]
        }
        "lockdown_v2" | "meteor" => &["dom", "dd", "sd", "ctf"],
        "monorail" => &["dom", "dd", "sd", "sab", "ctf"],
        "lockdown" => &["dom", "ctf", "koth"],
        "border" => &["dom", "koth"],
        "bom" | "galleria" | "pitstop" | "skylab" => &["dom"],
        "ugvsand" => &["koth"],
        _ => &[],
    })
}

pub fn gameplay_zone(key: &str) -> Option<String> {
    asset_transport::nx1_maps::map_stem(key).map(|_| asset_transport::nx1_maps::host_zone())
}

/// Path nodes nearest each player start stand in for the spawns: a campaign
/// level may start the player in water or a vehicle, with no ground under
/// them, and its few starts stand on top of each other, so bots fill them all.
const PATH_NODES_PER_START: usize = 16;
/// A start with fewer path nodes than this within `HOLDING_RADIUS` is a
/// holding spot the level script moves the player out of (Lava and Skyscraper
/// share one at (-53120, -16496, -4071)); the densest node cluster replaces it.
const HOLDING_NODES: usize = 8;
const HOLDING_RADIUS: f32 = 1500.0;

fn nearest_path_node_spawns(
    stream: &ZoneStream<'_>,
    nodes: Option<fastfile_nx1::PathNodes>,
    starts: &[asset_world::SpawnPoint],
) -> Vec<asset_world::SpawnPoint> {
    let Some(fastfile_nx1::PathNodes {
        nodes: Some(base),
        count,
    }) = nodes
    else {
        return Vec::new();
    };
    let origins: Vec<[f32; 3]> = (0..count)
        .filter_map(|index| {
            let node = base.at(index * fastfile_nx1::PathNodes::STRIDE);
            // NODE_PATHNODE and the cover / concealment kinds stand on ground.
            let kind = stream.u32_at(node, 0).ok()?;
            if !(kind == 1 || (3..=13).contains(&kind)) {
                return None;
            }
            let origin = [20, 24, 28].map(|at| stream.f32_at(node, at).unwrap_or(f32::NAN));
            origin.iter().all(|v| v.is_finite()).then_some(origin)
        })
        .collect();
    let squared =
        |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum::<f32>();
    let near = |origin: &[f32; 3]| {
        origins
            .iter()
            .filter(|node| squared(node, origin) < HOLDING_RADIUS * HOLDING_RADIUS)
            .count()
    };
    let densest = origins.iter().max_by_key(|node| near(node)).copied();
    let mut taken = HashSet::new();
    let mut spawns = Vec::new();
    for start in starts {
        let anchor = match densest {
            Some(densest) if near(&start.origin) < HOLDING_NODES => densest,
            _ => start.origin,
        };
        let distance = |o: &[f32; 3]| squared(o, &anchor);
        let mut nearest: Vec<usize> = (0..origins.len()).collect();
        nearest.sort_by(|&a, &b| distance(&origins[a]).total_cmp(&distance(&origins[b])));
        for index in nearest.into_iter().take(PATH_NODES_PER_START) {
            if taken.insert(index) {
                spawns.push(asset_world::SpawnPoint {
                    origin: origins[index],
                    ..start.clone()
                });
            }
        }
    }
    spawns
}

pub fn build(mut prepared: PreparedMatch, key: &str) -> Result<PreparedMatch, String> {
    let stem = asset_transport::nx1_maps::map_stem(key).ok_or("invalid NX1 map key")?;
    let path = asset_transport::nx1_maps::map_path(key)?;
    let host = prepared
        .world
        .draw
        .as_ref()
        .ok_or("NX1 map donor has no drawable world")?;
    let local = crate::sandbox::largest_flat_material(host)
        .ok_or("NX1 map donor has no supported floor material")?;
    let global = prepared
        .materials
        .map_ids
        .get(local)
        .copied()
        .flatten()
        .ok_or("NX1 donor floor material is not linked")?;
    let mut model_weights = HashMap::<usize, usize>::new();
    for mesh in &prepared.world.static_model_meshes {
        for surface in mesh.surfaces() {
            if let Some(global) = surface
                .material
                .and_then(|local| prepared.materials.map_ids.get(local).copied().flatten())
            {
                let material = &prepared.materials.population.materials[global];
                if prepared.materials.population.takes_model_lighting(material) == Some(true)
                    && material
                        .textures
                        .iter()
                        .any(|b| b.semantic == crate::TS_COLOR_MAP && b.image.is_some())
                {
                    *model_weights.entry(global).or_default() += surface.packed_vertices.len();
                }
            }
        }
    }
    let model_global = model_weights
        .into_iter()
        .max_by_key(|&(index, count)| (count, std::cmp::Reverse(index)))
        .map(|(index, _)| index)
        .ok_or("NX1 donor has no supported lit static-model material")?;
    let sample = host
        .surface_materials
        .iter()
        .enumerate()
        .find_map(|(surface, material)| {
            (*material == Some(local) && host.surface_lightmapped[surface]).then_some(surface)
        })
        .ok_or("NX1 donor floor has no baked-light sample")?;
    let vertex = host.surface_draw_fields[sample].first_vertex as usize;
    let uv = *host
        .lightmap_uvs
        .get(vertex)
        .ok_or("NX1 donor light UV missing")?;
    let mut sky_local = host
        .surface_materials
        .iter()
        .copied()
        .flatten()
        .find(|&local| {
            prepared
                .materials
                .map_ids
                .get(local)
                .copied()
                .flatten()
                .and_then(|global| prepared.materials.population.materials.get(global))
                .is_some_and(|material| prepared.materials.population.is_sky(material))
        });
    let mut sky_global =
        sky_local.and_then(|local| prepared.materials.map_ids.get(local).copied().flatten());
    let image = asset_transport::open_nx1_zone(&path).map_err(|e| e.to_string())?;
    let header = image.header().map_err(|e| e.to_string())?;
    let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 384 * 1024 * 1024)
        .map_err(|e| e.to_string())?;
    let mut stream = memory
        .stream(&image.bytes)
        .map_err(|e| format!("NX1 stream: {e:?}"))?;
    let mut capture = materials::MapCapture::default();
    capture.capture_effects = true;
    let mut facts = facts::MapFacts::new(stem);
    let scene = fastfile_nx1::load_scene_with_raw_files(&mut stream, &mut capture, &mut facts)
        .map_err(|e| format!("NX1 map walk: {e:?}"))?;
    let source_volume =
        fastfile_nx1::LightGridVolume::from_stream(&stream, scene.world.light_volume)
            .map_err(|e| format!("NX1 light volume stream: {e:?}"))
            .and_then(|source| {
                asset_model::OwnedLightVolume::from_source(source, 16 * 1024 * 1024)
            });
    let texture_source =
        asset_transport::open_nx1_stream_index(&path).map_err(|error| error.to_string())?;
    let (source_lighting, lighting_report) =
        match lighting::SourceLighting::read(&stream, scene, &capture, &texture_source) {
            Ok(lighting) => {
                let report = lighting.report.clone();
                (Some(lighting), report)
            }
            Err(error) => (
                None,
                format!("NX1 source lighting unavailable, donor fallback: {error}"),
            ),
        };
    let geometry = scene.collision.ok_or("NX1 map has no collision")?;
    let text = geometry.entity_text.ok_or("NX1 map has no entity text")?;
    let text = stream
        .cstr(text)
        .map_err(|e| format!("NX1 entity text: {e:?}"))?;
    let minimap_corners = asset_world::parse_minimap_corners(text);
    let north_yaw = asset_world::parse_worldspawn_north_yaw(text);
    let mut script_models = asset_world::script_model_placements_from_entity_text(text);
    let script_model_count = script_models.len();
    script_models.retain(|placement| placement.gameobject.is_empty());
    prepared.report.push(format!(
        "NX1 mode-owned scripted objects omitted from fixed props: {}",
        script_model_count - script_models.len()
    ));
    let mut spawns = asset_world::spawn_points_from_entity_text(text, NX1_SPAWN_CLASSNAMES);
    if spawns.is_empty() && asset_transport::nx1_maps::is_campaign_stem(stem) {
        let starts = asset_world::player_start_spawns(text);
        let grounded = nearest_path_node_spawns(&stream, scene.path_nodes, &starts);
        prepared.report.push(format!(
            "NX1 campaign spawns: {} path nodes near {} player starts",
            grounded.len(),
            starts.len()
        ));
        // The starts themselves can hang over the void (Lava) or in water
        // (Harbor); they remain only for a level without path nodes.
        spawns = if grounded.is_empty() { starts } else { grounded };
    }
    if spawns.is_empty()
        || spawns
            .iter()
            .any(|s| s.origin.iter().chain(&s.angles).any(|v| !v.is_finite()))
    {
        return Err("NX1 map has no valid multiplayer spawns".into());
    }
    let ffa_spawns = spawns
        .iter()
        .filter(|s| s.classname == "mp_dm_spawn")
        .count();
    if ffa_spawns < MIN_FFA_SPAWNS {
        let team_spawns: Vec<_> = spawns
            .iter()
            .filter(|s| s.classname.starts_with("mp_tdm_spawn"))
            .map(|s| asset_world::SpawnPoint {
                classname: "mp_dm_spawn".to_owned(),
                ..s.clone()
            })
            .collect();
        prepared.report.push(format!(
            "NX1 FFA spawns: {ffa_spawns} authored, {} added from team spawns",
            team_spawns.len()
        ));
        spawns.extend(team_spawns);
    }
    let mut clip = asset_world::build_nx1_clip_collision(&stream, geometry, 128 * 1024 * 1024)
        .map_err(|e| format!("NX1 collision: {e}"))?;
    clip.static_models = asset_world::nx1_static_model_collision(&stream, geometry, |slot| {
        capture.model(slot).map(|(_, model)| model)
    });
    prepared.report.push(format!(
        "NX1 prop bullet collision: {} placements",
        clip.static_models.len()
    ));
    let sky_slots = sky_material_slots(&stream, scene.world)?;
    let own_sky =
        capture.install_own_sky(&mut prepared.materials, &sky_slots, &texture_source, stem);
    prepared.report.push(match &own_sky {
        Ok(_) => "NX1 sky: source cubemap on the donor sky shader".to_owned(),
        Err(error) => format!("NX1 sky: donor sky kept ({error})"),
    });
    if let Some(global) = own_sky
        .ok()
        .or_else(|| capture.matching_sky(&stream, &prepared.materials, &sky_slots))
    {
        let local = prepared
            .materials
            .map_ids
            .iter()
            .position(|&id| id == Some(global))
            .unwrap_or_else(|| {
                let local = prepared.materials.map_ids.len();
                prepared.materials.map_ids.push(Some(global));
                local
            });
        sky_global = Some(global);
        sky_local = Some(local);
    }
    let surface_slots: HashSet<_> = (0..scene.world.surface_count)
        .map(|surface| {
            scene
                .world
                .surfaces
                .ok_or("NX1 surfaces missing")
                .map(|base| base.at(surface * 24 + 16))
        })
        .collect::<Result<_, _>>()?;
    if let Some(name) = facts.compass.material.as_deref() {
        match capture.compass_image(name) {
            Some(image) => match textures::decode_compass(&texture_source, image) {
                Ok(pixels) => {
                    facts.compass.image = image
                        .geometry
                        .name
                        .map(|name| stream.cstr(name).map(str::to_owned))
                        .transpose()
                        .map_err(|e| format!("NX1 compass name: {e:?}"))?;
                    facts.compass.decoded = Some(asset_world::MapCompassImage {
                        width: u32::from(pixels.width),
                        height: u32::from(pixels.height),
                        rgba: Arc::new(pixels.rgba),
                    });
                }
                Err(error) => facts.gaps.push(format!("compass image: {error}")),
            },
            None => facts
                .gaps
                .push(format!("compass colour binding missing: {name}")),
        }
    }
    let mut model_slots = capture.static_material_slots(&stream, scene.world)?;
    model_slots.extend(capture.script_material_slots(&stream, &script_models));
    let glass_slots = scene
        .fx_world
        .as_ref()
        .map(asset_world::nx1_glass_def_material_slots)
        .unwrap_or_default();
    model_slots.extend(
        glass_slots
            .iter()
            .flat_map(|&(intact, shattered)| [intact, shattered]),
    );
    let shared_path = path
        .parent()
        .ok_or("NX1 map directory unavailable")?
        .join("common_mp.ffm");
    let shared = materials::SharedZone::open(&shared_path);
    if let Err(e) = &shared {
        prepared
            .report
            .push(format!("NX1 shared zone unavailable: {e}"));
    }
    let imported = materials::install(
        &mut prepared.materials,
        &capture,
        &surface_slots,
        &sky_slots,
        &model_slots,
        &texture_source,
        shared.as_ref().ok(),
        stem,
        global,
        model_global,
    );
    let shared_particles = shared
        .as_ref()
        .map(|shared| materials::shared_particle_materials(shared, &capture, &[]))
        .unwrap_or_default();
    let shared_characters = shared
        .as_ref()
        .map(|shared| materials::shared_character_images(shared, &capture))
        .unwrap_or_default();
    let first_effect_material = prepared.materials.population.materials.len();
    let (effect_materials, particle_report) = materials::install_effect_materials(
        Arc::make_mut(&mut prepared.materials.population),
        &capture,
        &prepared.fx,
        &texture_source,
        stem,
        &shared_particles,
        false,
        &[],
    );
    prepared
        .materials
        .map_ids
        .extend((first_effect_material..prepared.materials.population.materials.len()).map(Some));
    let effects_report = std::mem::take(&mut capture.effects).install(
        &mut prepared.fx,
        &prepared.materials.population,
        &effect_materials,
        stem,
        crate::AssetNamespace::Iw4,
    );
    if let Some(Ok(sound)) = prepared.sound.as_mut() {
        for (name, text) in &facts.effect_scripts {
            let text = if !name.starts_with("maps/createfx/") {
                let mut aliases = crate::parse_createfx_effect_aliases(text)
                    .into_iter()
                    .collect::<Vec<_>>();
                aliases.sort();
                aliases
                    .into_iter()
                    .map(|(alias, path)| {
                        format!("level._effect[\"{alias}\"] = loadfx(\"nx1/{path}\");\n")
                    })
                    .collect::<String>()
            } else {
                text.clone()
            };
            sound.rawfiles.insert(
                (asset_core::AssetNamespace::Iw4, name.clone()),
                text.into_bytes(),
            );
        }
    }
    diag::info!(World, "{particle_report}");
    diag::info!(World, "{effects_report}");
    prepared.report.extend([particle_report, effects_report]);
    let product = asset_world::build_nx1_world_draw(
        &stream,
        scene.world,
        &prepared.materials.population,
        |slot| {
            if sky_slots.contains(&slot) {
                sky_global.or(Some(global))
            } else {
                imported.slots.get(&slot).copied().or(Some(global))
            }
        },
        // Campaign levels outgrow 256 MiB; Harbor charges about 530 MiB.
        1024 * 1024 * 1024,
    )
    .map_err(|e| e.to_string())?;
    let mut draw = product.draw;
    let exposure_surfaces = capture.exposure_surfaces(scene.world);
    let surface_table = scene.world.surfaces.ok_or("NX1 surfaces missing")?;
    let mut hidden_surfaces = 0;
    let indices = std::mem::take(&mut draw.packed_indices);
    for (index, range) in draw.surface_index_ranges.iter_mut().enumerate() {
        let begin = draw.packed_indices.len() as u32;
        let hidden = imported
            .hidden_slots
            .contains(&surface_table.at(index * 24 + 16));
        hidden_surfaces += usize::from(hidden);
        if hidden || exposure_surfaces.contains(&index) {
            draw.surface_draw_fields[index].tri_count = 0;
            draw.stats.skipped_surfaces += 1;
        } else {
            draw.packed_indices
                .extend_from_slice(&indices[range.0 as usize..(range.0 + range.1) as usize]);
        }
        *range = (begin, draw.packed_indices.len() as u32 - begin);
    }
    draw.stats.triangles = draw.packed_indices.len() / 3;
    prepared.report.push(format!(
        "NX1 exposure overlays omitted: {}; hidden-material world surfaces omitted: {hidden_surfaces}",
        exposure_surfaces.len()
    ));
    let global_to_local = prepared
        .materials
        .map_ids
        .iter()
        .enumerate()
        .filter_map(|(local, global)| global.map(|global| (global, local)))
        .collect();
    let unbaked_fallbacks = apply_donor_materials(
        &mut draw,
        host,
        sample,
        local,
        sky_local,
        uv,
        &global_to_local,
        source_lighting,
        &prepared.materials,
    )?;
    crate::resolve_primary_light_attenuation(
        &mut draw,
        &prepared.materials.population,
        &prepared.common_light_defs,
    );
    // NX1-only defs (`light_point_linear_nocenter`) are not in MW2's common
    // zones; the shader cannot place a light without a falloff image, so they
    // take MW2's linear falloff.
    if let Some(linear) = crate::resolve_named_light_def(
        "light_point_linear",
        &[],
        &prepared.common_light_defs,
        &prepared.materials.population,
    ) {
        for light in &mut draw.primary_lights {
            if matches!(light.light_type, 2 | 3) && light.attenuation_image.is_none() {
                light.attenuation_image = linear.attenuation_image;
                light.attenuation_sampler = linear.attenuation_sampler;
                light.falloff_image_width = linear.falloff_image_width;
                light.lmap_lookup_start = linear.lmap_lookup_start;
            }
        }
    }
    let local_lights = draw
        .primary_lights
        .iter()
        .filter(|l| matches!(l.light_type, 2 | 3));
    let (local_count, falloff_count) = local_lights.fold((0, 0), |(n, f), light| {
        (n + 1, f + usize::from(light.attenuation_image.is_some()))
    });
    let sun_count = draw.sun_primary_light_count as usize;
    let locally_lit = draw
        .surface_primary_lights
        .iter()
        .filter(|&&light| usize::from(light) > sun_count)
        .count();
    prepared.report.push(format!(
        "NX1 local lights: {local_count}, {falloff_count} with a falloff image; {locally_lit} world surfaces lit by one"
    ));
    let coverage_report = coverage::apply(&mut prepared.materials, &draw);
    prepared.report.push(coverage_report);
    let sun = draw
        .primary_lights
        .iter()
        .position(|light| light.is_sun)
        .unwrap_or(1);
    let mut models = asset_world::build_nx1_static_models(
        &stream,
        scene.world,
        |slot| capture.model(slot),
        |slot| imported.hidden_model_slots.contains(&slot),
        |slot| {
            imported
                .model_slots
                .get(&slot)
                .copied()
                .or(Some(model_global))
                .and_then(|global| global_to_local.get(&global).copied())
        },
        // Hit Hard's props outgrow 64 MiB.
        256 * 1024 * 1024,
    )?;
    let script_origins = models.append_script_models(
        &stream,
        &script_models,
        |name| capture.model_named(&stream, name),
        |slot| imported.hidden_model_slots.contains(&slot),
        |slot| {
            imported
                .model_slots
                .get(&slot)
                .copied()
                .or(Some(model_global))
                .and_then(|global| global_to_local.get(&global).copied())
        },
        // Hit Hard's props outgrow 64 MiB.
        256 * 1024 * 1024,
    )?;
    prepared.report.push(format!(
        "NX1 fixed scripted objects: {}/{}",
        script_origins.len(),
        script_models.len()
    ));
    let boxed = clip.static_models.len();
    let prop_tris =
        asset_world::attach_nx1_prop_triangles(&mut clip.static_models, &models.draw.meshes);
    prepared.report.push(format!(
        "NX1 prop bullet collision: {prop_tris} mesh triangles on {}/{boxed} placements",
        clip.static_models.len()
    ));
    install_model_visibility(&mut draw, &models.bounds)?;
    let model_report = format!(
        "NX1 static props: {}/{} placements, {} meshes, {} vertices, {} triangles; first resident LOD; collision pending; gaps: {}",
        models.draw.resolved_count(),
        models.draw.placements.len(),
        models.draw.meshes.len(),
        models.draw.meshes.iter().map(|m| m.vertices).sum::<usize>(),
        models
            .draw
            .meshes
            .iter()
            .map(|m| m.triangles)
            .sum::<usize>(),
        models.failures.join("; ")
    );
    let line = format!(
        "NX1 map `{key}`: {} vertices, {} triangles, {} surfaces, {} brushes, {} spawns; {}; simplified donor shaders; {lighting_report}; {unbaked_fallbacks} unbaked surfaces lit from their nearest baked neighbour; {model_report}",
        draw.positions.len(),
        draw.packed_indices.len() / 3,
        draw.surface_index_ranges.len(),
        clip.brushes.len(),
        spawns.len(),
        imported.report,
    );
    let factions = characters::install(
        &mut prepared,
        &mut capture,
        &texture_source,
        shared_characters,
        shared.as_ref().ok(),
        stem,
        path.parent().ok_or("NX1 map directory unavailable")?,
    );
    drop(shared);
    diag::info!(World, "{factions}");
    prepared.report.push(factions);
    // The match walk chose first-person hands before these kits existed.
    let kits = prepared.bodies.kits();
    if [false, true]
        .into_iter()
        .any(|axis| kits.kit(axis).is_some_and(|kit| kit.nx1_arms.is_some()))
    {
        let census = Arc::make_mut(&mut prepared.weapons).reresolve_fpv_hands_worn(
            &prepared.fpv_meshes,
            &prepared.bodies,
            &prepared.xanims,
            &crate::sandbox::skins::loaded_sleeves(&prepared.fpv_meshes),
        );
        let sleeves: Vec<String> = [false, true]
            .into_iter()
            .filter_map(|axis| prepared.bodies.kits().kit(axis)?.nx1_arms.clone())
            .map(|name| {
                let loaded = prepared
                    .fpv_meshes
                    .index_by_name(crate::AssetNamespace::Nx1, &name)
                    .is_some();
                format!("{name}{}", if loaded { "" } else { " (not captured)" })
            })
            .collect();
        let line = format!(
            "NX1 faction sleeves [{}]: FPV assemblies built={} linked={} refused={}",
            sleeves.join(", "),
            census.built,
            census.linked,
            census.refused
        );
        diag::info!(World, "{line}");
        prepared.report.push(line);
    }
    let glass = scene.fx_world.as_ref().and_then(|world| {
        let mut glass = asset_world::build_nx1_fx_glass_reset(&stream, world)?;
        let population = &prepared.materials.population;
        let name = |slot| {
            imported
                .model_slots
                .get(&slot)
                .map(|&global: &usize| population.materials[global].name.as_str().to_owned())
                .unwrap_or_default()
        };
        glass.namespace = population.materials[model_global].namespace;
        glass.def_materials = glass_slots
            .iter()
            .map(|&(intact, shattered)| (name(intact), name(shattered)))
            .collect();
        glass.resolve_material_edges(population);
        Some(glass)
    });
    prepared.report.push(match &glass {
        Some(glass) => {
            let edges = glass.material_edge_census();
            format!(
                "NX1 breakable glass: {}; material edges {}/{} bound",
                glass.report_line(),
                edges.bound,
                edges.n
            )
        }
        None => "NX1 breakable glass: none".into(),
    });
    crate::sandbox::replace_imported_world(&mut prepared, draw, sun, spawns, false);
    // The objective modes read the map's own triggers (Domination flags,
    // bomb sites) and flag descriptors; the donor's were cleared above.
    prepared.world.map_use_triggers = asset_world::nx1_map_use_triggers(&stream, geometry, text);
    prepared.world.flag_descriptors = asset_world::parse_flag_descriptors(text);
    let objective_models = install_objective_models(&mut prepared, text);
    prepared.report.push(format!(
        "NX1 objective script models: {objective_models} (bomb sites, bombs, flags, HQ radios)"
    ));
    prepared.world.fx_glass = glass;
    let mut origins = models
        .draw
        .placements
        .iter()
        .take(scene.world.static_model_count)
        .enumerate()
        .filter_map(|(index, placement)| {
            placement.as_ref()?;
            let p = scene.world.static_model_instances?.at(index * 36);
            let origin = [24, 28, 32].map(|o| stream.f32_at(p, o));
            match origin {
                [Ok(x), Ok(y), Ok(z)] if [x, y, z].iter().all(|v| v.is_finite()) => {
                    Some((index, [x, y, z]))
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    origins.extend(script_origins);
    let grid = prepared
        .world
        .light_grid
        .as_mut()
        .ok_or("NX1 donor model grid missing")?;
    match source_volume {
        Ok(volume) => {
            let source_count = origins
                .iter()
                .filter(|(_, p)| volume.sample(*p, sun as u32).is_ok())
                .count();
            diag::info!(
                World,
                "NX1 model lighting: source volume installed, {}/{} authored prop origins; uncovered points use donor fallback; local-light shading pending",
                source_count,
                origins.len()
            );
            grid.volume = Some(volume);
        }
        Err(error) => diag::warn!(
            World,
            "NX1 model lighting unavailable; donor fallback: {error}"
        ),
    }
    let view = grid.view();
    for &(index, origin) in &origins {
        if let (Some(placement), Ok(sample)) = (
            &mut models.draw.placements[index],
            asset_model::sample_light_grid(&view, origin),
        ) {
            placement.primary_light_index = sample.picked_primary;
        }
    }
    let (samples, census) = asset_model::build_smodel_lighting_samples(&view, &origins);
    diag::info!(
        World,
        "NX1 model lighting tiles: {} of {} prop samples",
        census.lit,
        census.candidates
    );
    prepared.world.smodel_lighting_samples = samples;
    // The map's own models as live props too (the editor's asset browser
    // places, copies and moves them); objective models the donor lacked
    // draw with the map's own.
    let mut props = 0;
    for mesh in &models.draw.meshes {
        let key = crate::MapXModelAssetKey(mesh.name.clone());
        let have = matches!(
            prepared.world.map_xmodel_scene_assets.get(&key),
            Some(crate::MapXModelSceneAsset::Iw4(_))
        );
        if have {
            continue;
        }
        if let Some(skel) = asset_world::nx1_rigid_skel(mesh) {
            prepared.world.map_xmodel_scene_assets.insert(key, crate::MapXModelSceneAsset::Iw4(Arc::new(skel)));
            props += 1;
        }
    }
    diag::info!(World, "NX1 map models as props: {props}");
    prepared.world.static_model_meshes = models.draw.meshes;
    prepared.world.static_model_instances = models.draw.placements;
    prepared.clip = Some(Arc::new(clip));
    prepared.prepared_map.zone = stem.to_owned();
    prepared.prepared_map.facts.minimap_corners = minimap_corners;
    prepared.prepared_map.facts.north_yaw = north_yaw;
    // The Sandbox menu's Moon Gravity value.
    prepared.prepared_map.facts.gravity = (stem == "nx_lunar").then_some(200);
    let compass_size = facts
        .compass
        .decoded
        .as_ref()
        .map(|image| (image.width, image.height));
    prepared.prepared_map.facts.compass = facts.compass;
    prepared.prepared_map.facts.script_sound = Default::default();
    // Demolition's sides; MW2's _globallogic defaults them to allies/axis.
    let script_sound = &mut prepared.prepared_map.facts.script_sound;
    script_sound.attackers = Some(facts.attackers.clone().unwrap_or_else(|| "allies".into()));
    script_sound.defenders = Some(facts.defenders.clone().unwrap_or_else(|| "axis".into()));
    let teams = &mut prepared.prepared_map.facts.team_settings;
    let team_report = match characters::team_settings(
        stem,
        path.parent().ok_or("NX1 map directory unavailable")?,
        teams,
    ) {
        Ok(()) => format!(
            "NX1 teams: allies {:?} {:?}, axis {:?} {:?}",
            teams.allies_name.as_ref().map(|k| &k.name),
            teams.allies.as_ref().map(|k| &k.name),
            teams.axis_name.as_ref().map(|k| &k.name),
            teams.axis.as_ref().map(|k| &k.name),
        ),
        Err(error) => format!("NX1 team names and icons: {error}"),
    };
    diag::info!(World, "{team_report}");
    prepared.report.push(team_report);
    prepared.world.exp_fog = facts.fog;
    prepared.world.film_vision = facts.film;
    prepared.world.film_visions.clear();
    if let Some(film) = facts.film {
        prepared
            .world
            .film_visions
            .insert(format!("vision/{stem}.vision"), Ok(film));
    }
    prepared.world.createart_name = facts.fog.map(|_| facts.createart);
    prepared.world.sandbox_source = None;
    prepared.world.intermission_view =
        prepared
            .prepared_map
            .spawns
            .first()
            .map(|spawn| asset_world::IntermissionView {
                origin: [spawn.origin[0], spawn.origin[1], spawn.origin[2] + 60.0],
                angles: spawn.angles,
            });
    diag::info!(World, "{line}");
    prepared.report.push(line);
    let facts_report = format!(
        "NX1 map facts: compass {compass_size:?}, corners {minimap_corners:?}, north {north_yaw:?}, film {}, fog {}; gaps: {}",
        facts.film.is_some(),
        facts.fog.is_some(),
        facts.gaps.join("; ")
    );
    diag::info!(World, "{facts_report}");
    prepared.report.push(facts_report);
    Ok(prepared)
}

fn install_model_visibility(draw: &mut WorldDraw, bounds: &[Bounds]) -> Result<(), String> {
    let model_count =
        u16::try_from(bounds.len()).map_err(|_| "NX1 models exceed visibility capacity")?;
    let surface_count = u16::try_from(draw.surface_index_ranges.len())
        .map_err(|_| "NX1 surfaces exceed visibility capacity")?;
    let mut min = draw.stats.min;
    let mut max = draw.stats.max;
    for bound in bounds {
        let a = bound.mins();
        let b = bound.maxs();
        for axis in 0..3 {
            min[axis] = min[axis].min(a[axis]);
            max[axis] = max[axis].max(b[axis]);
        }
    }
    draw.dpvs.smodel_bounds = bounds.to_vec();
    draw.dpvs.aabb_smodel_indices = vec![(0..model_count).collect()];
    draw.dpvs.aabb_trees = vec![vec![AabbNodeView {
        bounds: Bounds::from_mins_maxs(min, max),
        child_count: 0,
        children_offset: 0,
        start_surf: 0,
        surface_count,
        start_surf_no_decal: 0,
        surface_count_no_decal: surface_count,
        smodel_index_start: 0,
        smodel_index_count: model_count,
    }]];
    Ok(())
}

fn sky_material_slots(
    stream: &ZoneStream<'_>,
    g: fastfile_nx1::GfxWorldGeometry,
) -> Result<HashSet<Ptr>, String> {
    let mut slots = HashSet::new();
    let surfaces = g.surfaces.ok_or("NX1 surfaces missing")?;
    g.sky_surface_indices(stream, |surface| {
        slots.insert(surfaces.at(surface * 24 + 16));
    })
    .map_err(|e| format!("NX1 sky: {e:?}"))?;
    Ok(slots)
}

fn apply_donor_materials(
    draw: &mut WorldDraw,
    host: &WorldDraw,
    sample: usize,
    local: usize,
    sky_local: Option<usize>,
    uv: [f32; 2],
    global_to_local: &HashMap<usize, usize>,
    source_lighting: Option<lighting::SourceLighting>,
    materials: &crate::MatchMaterials,
) -> Result<usize, String> {
    let count = draw.surface_index_ranges.len();
    let drawn =
        u16::try_from(count).map_err(|_| "NX1 map exceeds temporary single-cell capacity")?;
    let sky = draw.dpvs.sky_start_surfs.clone();
    let page = host.surface_lightmap_indices[sample];
    let light = host.surface_primary_lights[sample];
    let probe = host.surface_reflection_probes[sample];
    draw.lightmap = host.lightmap.clone();
    draw.primary_lights = host.primary_lights.clone();
    draw.light_defs = host.light_defs.clone();
    draw.sun_primary_light_count = host.sun_primary_light_count;
    draw.reflection_probes = host.reflection_probes.clone();
    draw.outdoor_image_name = host.outdoor_image_name.clone();
    draw.outdoor_image = host.outdoor_image;
    draw.outdoor_lookup = host.outdoor_lookup;
    draw.sort_key_distortion = host.sort_key_distortion;
    draw.capture.sort_trigger = Some(asset_world::MaterialSortTrigger::IW4);
    if source_lighting.is_none() {
        draw.lightmap_uvs.fill(uv);
    }
    draw.colors.fill([1.0; 4]);
    if let RetailWorldVertexPayload::Iw4(vertices) = &mut draw.retail_vertices {
        for vertex in vertices {
            vertex[16..20].fill(255);
            if source_lighting.is_none() {
                vertex[28..32].copy_from_slice(&uv[0].to_le_bytes());
                vertex[32..36].copy_from_slice(&uv[1].to_le_bytes());
            }
        }
    }
    for surface in 0..count {
        let is_sky = sky.contains(&(surface as u32)) && sky_local.is_some();
        draw.surface_materials[surface] = Some(if is_sky {
            sky_local.unwrap()
        } else {
            draw.surface_materials[surface]
                .and_then(|global| global_to_local.get(&global).copied())
                .unwrap_or(local)
        });
        draw.surface_lightmapped[surface] = !is_sky;
        if source_lighting.is_none() {
            draw.surface_lightmap_indices[surface] = page;
            draw.surface_primary_lights[surface] = light;
        }
        draw.surface_reflection_probes[surface] = probe;
        let fields = &mut draw.surface_draw_fields[surface];
        if source_lighting.is_none() {
            fields.lightmap_index = page;
            fields.primary_light_index = light;
        }
        fields.reflection_probe_index = probe;
    }
    let mut dpvs = DpvsWorldData::new(CameraSurfRanges::new(
        CameraSurfRange {
            kind: CameraRangeKind::LitOpaque,
            begin: 0,
            end: count as u32,
        },
        Vec::new(),
    ));
    dpvs.cell_count = 1;
    dpvs.nodes = vec![1];
    dpvs.planes = vec![CPlane {
        normal: [0.0, 0.0, 1.0],
        dist: 0.0,
        r#type: 2,
    }];
    dpvs.cell_roots = vec![SurfRange {
        start: 0,
        count: drawn,
    }];
    dpvs.aabb_trees = vec![Vec::new()];
    dpvs.aabb_smodel_indices = vec![Vec::new()];
    dpvs.portals_per_cell = vec![Vec::new()];
    // Every nonzero host probe: an empty list picks probe 0, a solid red
    // fallback cube, and tints guns and props red.
    dpvs.cell_reflection_probes = vec![
        (1..draw.reflection_probes.len().min(256))
            .map(|index| index as u8)
            .collect(),
    ];
    dpvs.sorted_surf_index = (0..drawn).collect();
    dpvs.static_surface_count = count;
    dpvs.static_surface_count_no_decal = count;
    dpvs.lit_opaque_end = count as u32;
    dpvs.surface_bounds = std::mem::take(&mut draw.dpvs.surface_bounds);
    dpvs.sky_start_surfs = sky;
    draw.dpvs = dpvs;
    let fallback_count = if let Some(lighting) = source_lighting {
        let requires: Vec<_> = draw
            .surface_materials
            .iter()
            .map(|local| {
                let authored = local
                    .and_then(|local| materials.map_ids.get(local).copied().flatten())
                    .and_then(|global| materials.population.materials.get(global));
                asset_world::surface_pass(&materials.population, authored).takes_lightmap()
            })
            .collect();
        let fallback = host
            .lightmap
            .as_ref()
            .ok()
            .and_then(|pages| pages.get(usize::from(page)))
            .and_then(Option::as_ref)
            .ok_or("NX1 unbaked fallback page missing")?;
        lighting.apply(draw, lighting::flat_fallback(fallback, uv)?, &requires)
    } else {
        0
    };
    let (batches, ranges) = make_material_batches(
        &draw.positions,
        &draw.normals,
        &draw.tangents,
        &draw.colors,
        &draw.texture_uvs,
        &draw.lightmap_uvs,
        &draw.packed_indices,
        &draw.surface_index_ranges,
        &draw.surface_materials,
        &draw.surface_lightmapped,
        &draw.surface_lightmap_indices,
        &draw.surface_primary_lights,
        &draw.surface_reflection_probes,
    );
    draw.batches = batches;
    draw.surface_batch_ranges = ranges;
    Ok(fallback_count)
}

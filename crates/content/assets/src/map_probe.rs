//! Walks installed map zones through their lanes, without a window:
//! `JMOD_PROBE_MAPS=t5:cuba,iw3:bog_a cargo test --profile play -p assets --lib
//! map_probe -- --ignored --nocapture`. One line a map; `JMOD_PROBE_REPORT=1`
//! prints the whole walk report.

#[test]
#[ignore]
fn map_probe() {
    let games = crate::games_root_from_env().expect("JMOD_GAMES");
    let maps = std::env::var("JMOD_PROBE_MAPS").expect("JMOD_PROBE_MAPS");
    let full = std::env::var_os("JMOD_PROBE_REPORT").is_some();
    for map in maps.split(',').filter(|m| !m.is_empty()) {
        let started = std::time::Instant::now();
        let run = std::panic::catch_unwind(|| -> Result<crate::lane::LoadedWorld, String> {
            let (level, mission) = crate::level_and_mission(&games, map);
            let found = crate::find_zone_file(&games, &level)?;
            let image = crate::zone::open_zone_shared(&found.path).map_err(|e| e.to_string())?;
            let mut loaded = crate::lane::lane(image.game).load_world(
                &found.path,
                &image,
                &crate::progress::LoadProgress::default(),
                Default::default(),
                Default::default(),
                &mut Default::default(),
            );
            if let Some(mission) = &mission {
                let starts =
                    crate::match_load::mission_starts(mission, loaded.collision.as_ref());
                println!("  mission on {level}: {} starts of its own", starts.len());
                if !starts.is_empty() {
                    loaded.spawns = starts;
                }
            }
            Ok(loaded)
        });
        let secs = started.elapsed().as_secs_f32();
        let loaded = match run {
            Ok(Ok(loaded)) => loaded,
            Ok(Err(error)) => {
                println!("PROBE {map} FAIL open: {error}");
                continue;
            }
            Err(_) => {
                println!("PROBE {map} FAIL panic");
                continue;
            }
        };
        let draw = loaded.world.draw.as_ref();
        let clip = loaded.collision.as_ref();
        let ok = draw.is_some() && clip.is_some() && !loaded.spawns.is_empty();
        println!(
            "PROBE {map} {} surfaces={} unrouted={} statics={}/{} scripts={} brushes={} tris={} spawns={} mats={} {secs:.1}s",
            if ok { "ok" } else { "FAIL" },
            draw.map_or(0, |d| d.stats.surfaces),
            draw.map_or(0, |d| d.stats.unrouted_surfaces),
            loaded.world.static_model_instances.iter().flatten().count(),
            loaded.world.static_model_instances.len(),
            loaded.world.script_model_instances.len(),
            clip.map_or(0, |c| c.brushes.len()),
            clip.map_or(0, |c| c.mesh.tri_indices.len() / 3),
            loaded.spawns.len(),
            loaded.materials.materials.len(),
        );
        for spawn in loaded.spawns.iter().step_by(3).take(4) {
            let area = clip.map_or(0, |clip| asset_world::walk_area(clip, spawn.origin, 4000));
            println!("  start: {:?} yaw {:.0} area={area}", spawn.origin, spawn.angles[1]);
        }
        // JMOD_PROBE_SPAWNS=<folder>: a file per map with its spawn points,
        // which Team Deathmatch spots see each other (at eye height), and
        // where its props and surfaces stand, to compare two games' versions.
        if let (Some(clip), Ok(folder)) = (clip, std::env::var("JMOD_PROBE_SPAWNS")) {
            use std::fmt::Write;
            let mut out = String::new();
            for s in &loaded.spawns {
                let [x, y, z] = s.origin;
                let _ = writeln!(out, "spawn {} {x} {y} {z} {}", s.classname, s.angles[1]);
            }
            let spots: Vec<[f32; 3]> = loaded
                .spawns
                .iter()
                .filter(|s| s.classname == "mp_tdm_spawn")
                .map(|s| [s.origin[0], s.origin[1], s.origin[2] + 58.0])
                .collect();
            for (i, a) in spots.iter().enumerate() {
                let seen: Vec<String> = (0..spots.len())
                    .filter(|&j| j != i)
                    .filter(|&j| clip.sweep_box(*a, spots[j], [0.0; 3], [0.0; 3], 0x1).fraction >= 1.0)
                    .map(|j| j.to_string())
                    .collect();
                let _ = writeln!(out, "sees {i} {}", seen.join(" "));
            }
            for at in loaded.world.static_model_instances.iter().flatten() {
                let _ = writeln!(out, "prop {:.0} {:.0} {:.0}", at.origin[0], at.origin[1], at.origin[2]);
            }
            for p in draw.iter().flat_map(|d| d.positions.iter()) {
                let _ = writeln!(out, "vert {:.0} {:.0} {:.0}", p[0], p[1], p[2]);
            }
            let _ = std::fs::write(std::path::Path::new(&folder).join(map.replace(':', "_")), out);
        }
        // JMOD_PROBE_MATERIALS=<substring>: the materials whose technique
        // set or name holds it, with their constants.
        if let Ok(wanted) = std::env::var("JMOD_PROBE_MATERIALS") {
            for m in &loaded.materials.materials {
                if m.name.as_str().contains(&wanted) || m.technique_set.as_str().contains(&wanted) {
                    let constants: Vec<_> = m
                        .constants
                        .iter()
                        .map(|c| (String::from_utf8_lossy(&c.name).into_owned(), c.name_hash, c.literal))
                        .collect();
                    let maps: Vec<_> = m.textures.iter().map(|t| (t.semantic, t.name_hash)).collect();
                    println!("  material: {} {} {constants:x?} maps={maps:x?}", m.name.as_str(), m.technique_set.as_str());
                }
            }
        }
        // JMOD_PROBE_UNROUTED=1: the materials left without shaders, with why
        // and how many world surfaces and triangles each covers.
        if std::env::var_os("JMOD_PROBE_UNROUTED").is_some() {
            let mut used = std::collections::BTreeMap::<usize, (usize, usize)>::new();
            for (i, material) in draw.iter().flat_map(|d| d.surface_materials.iter().enumerate()) {
                if let Some(material) = material {
                    let entry = used.entry(*material).or_default();
                    entry.0 += 1;
                    entry.1 += draw.map_or(0, |d| d.surface_draw_fields[i].tri_count as usize);
                }
            }
            for (i, m) in loaded.materials.materials.iter().enumerate().filter(|(_, m)| m.route.is_none()) {
                let (surfaces, tris) = used.get(&i).copied().unwrap_or_default();
                let facts: Vec<_> = loaded
                    .materials
                    .technique_set_facts()
                    .into_iter()
                    .filter(|f| f.name.as_str() == m.technique_set.as_str())
                    .map(|f| f.table.is_some())
                    .collect();
                println!("  unrouted: {surfaces} {tris} {} [{}] sets={facts:?}", m.name.as_str(), m.technique_set.as_str());
            }
        }
        // JMOD_PROBE_AT=<file of "x y z" lines>: how much floor each has.
        if let (Some(clip), Ok(path)) = (clip, std::env::var("JMOD_PROBE_AT")) {
            for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
                let at: Vec<f32> = line.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if let [x, y, z] = at[..] {
                    for z in [z, z + 40.0, z + 200.0] {
                        if let Some(start) = asset_world::chosen_start(clip, [x, y, z], 0.0) {
                            let at = start[0].origin;
                            println!("  floor: {at:?} area={}", asset_world::walk_area(clip, at, 4000));
                        }
                    }
                }
            }
        }
        // JMOD_PROBE_SHADERS=<substring>: the passes of the technique sets whose
        // name holds it, each with its shaders' names and sizes.
        if let Ok(wanted) = std::env::var("JMOD_PROBE_SHADERS") {
            println!("  inputs never fed: {:?}", loaded.materials.leftover_t5_arg_hits);
            let shader = |index: Option<usize>| match index.and_then(|i| loaded.materials.shaders.get(i)) {
                Some(shader) => format!("{}({})", shader.name.as_str(), shader.program.len()),
                None => "none".to_owned(),
            };
            for facts in loaded.materials.technique_set_facts() {
                if !facts.name.as_str().contains(&wanted) {
                    continue;
                }
                let slots = facts.table.as_ref().and_then(|table| table.graph.as_ref());
                for (slot, technique) in slots.into_iter().flat_map(|graph| graph.slots.iter().enumerate()) {
                    for pass in technique.iter().flat_map(|technique| &technique.passes) {
                        // JMOD_PROBE_DUMP=<folder>: the pixel shaders' bytecode.
                        if let (Ok(folder), Some(ps)) = (
                            std::env::var("JMOD_PROBE_DUMP"),
                            pass.pixel_shader.shader.and_then(|i| loaded.materials.shaders.get(i)),
                        ) {
                            let file = format!("{}.{slot}.pso", facts.name.as_str());
                            let _ = std::fs::write(std::path::Path::new(&folder).join(&file), &ps.program);
                            if let Some(vs) = pass.vertex_shader.shader.and_then(|i| loaded.materials.shaders.get(i)) {
                                let _ = std::fs::write(std::path::Path::new(&folder).join(file.replace(".pso", ".vso")), &vs.program);
                            }
                            println!("  arguments: {} [{slot}] {:?}", facts.name.as_str(), pass.arguments);
                        }
                        println!(
                            "  pass: {} [{slot}] vs={} ps={}",
                            facts.name.as_str(),
                            shader(pass.vertex_shader.shader),
                            shader(pass.pixel_shader.shader)
                        );
                    }
                }
            }
        }
        if !loaded.materials.leftover_t5_arg_hits.is_empty() {
            println!("  shader values with no source: {:?}", loaded.materials.leftover_t5_arg_hits);
        }
        for gap in &loaded.gaps {
            println!("  gap: {}", gap.reason);
        }
        for line in &loaded.report {
            if full || line.contains("stopped after") || line.contains("failed —") {
                println!("  {}", line.chars().take(600).collect::<String>());
            }
        }
    }
}

/// The whole load a match does, for NX1 maps, which are built over an MW2
/// donor. Every game's guns load too: past the test memory limit unless
/// `JMOD_SKIP_GAMES` leaves only MW2.
#[test]
#[ignore]
fn match_probe() {
    let games = crate::games_root_from_env().expect("JMOD_GAMES");
    let maps = std::env::var("JMOD_PROBE_MAPS").expect("JMOD_PROBE_MAPS");
    for map in maps.split(',').filter(|m| !m.is_empty()) {
        let started = std::time::Instant::now();
        let run = std::panic::catch_unwind(|| -> Result<_, String> {
            let path = crate::find_zone_file(&games, map)?.path;
            let common = crate::find_runtime_common_mp(&games, &path)?.path;
            let load = crate::session_load::load_prepared_match(
                Ok(path),
                Ok(common),
                crate::progress::LoadProgress::default(),
            );
            let crate::session_load::MatchLoadOutcome::Ready(mut prepared) =
                bevy::tasks::block_on(load)
            else {
                return Err("canceled".to_owned());
            };
            if asset_transport::nx1_maps::map_stem(map).is_some() {
                prepared = crate::nx1_map::build(prepared, map)?;
            }
            Ok(prepared)
        });
        let secs = started.elapsed().as_secs_f32();
        let prepared = match run {
            Ok(Ok(loaded)) => loaded,
            Ok(Err(error)) => {
                println!("PROBE {map} FAIL open: {error}");
                continue;
            }
            Err(_) => {
                println!("PROBE {map} FAIL panic");
                continue;
            }
        };
        let draw = prepared.world.draw.as_ref();
        let clip = prepared.clip.as_ref();
        let spawns = &prepared.prepared_map.spawns;
        println!(
            "PROBE {map} {} surfaces={} brushes={} tris={} spawns={} {secs:.1}s",
            if draw.is_some() && clip.is_some() && !spawns.is_empty() { "ok" } else { "FAIL" },
            draw.map_or(0, |d| d.stats.surfaces),
            clip.map_or(0, |c| c.brushes.len()),
            clip.map_or(0, |c| c.mesh.tri_indices.len() / 3),
            spawns.len(),
        );
        for spawn in spawns.iter().take(3) {
            println!("  start: {:?} yaw {:.0}", spawn.origin, spawn.angles[1]);
        }
    }
}

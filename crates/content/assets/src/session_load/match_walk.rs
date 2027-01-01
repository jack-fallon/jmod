use super::*;

static NEXT_PRODUCTS_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(super) async fn walk_prepared_match(
    zone_ff: Result<PathBuf, String>,
    common_mp: Result<PathBuf, String>,
    progress: LoadProgress,
) -> (MatchLoadOutcome, Option<Arc<CommonSet>>) {
    let zone_name = zone_ff
        .as_ref()
        .ok()
        .and_then(|path| path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    let pool = load_pool();
    let map_open = {
        let zone_ff = zone_ff.clone();
        let progress = progress.clone();
        pool.spawn(async move {
            let path = match zone_ff {
                Ok(path) => path,
                Err(error) => {
                    progress.record_skipped_scoped(StageId::MapAssets, "open");
                    return Err(format!("zone not found: {error}"));
                }
            };
            let stage = progress.begin_scoped(StageId::MapAssets, "open", None);
            progress.begin_zone_open();
            let opened = open_zone_shared(&path);
            finish_zone_open(stage, &opened);
            let image = opened.map_err(|error| format!("open zone: {error}"))?;
            progress.record_zone_image_bytes(image.bytes.len());
            Ok::<_, String>((path, image))
        })
    };

    let mut donor_report = Vec::new();
    let key = CommonKey::for_match(
        zone_ff.as_ref().ok().map(PathBuf::as_path),
        common_mp.as_ref().ok().map(PathBuf::as_path),
        &mut donor_report,
    );
    let waiting = progress.begin_scoped(StageId::CommonAssets, "shared common", None);
    let (common, reach) = ensure_common(key).await;
    waiting.done();
    if progress.is_canceled() {
        diag::info!(
            World,
            "match walk: canceled while the common set was prepared — load retargeted"
        );
        return (MatchLoadOutcome::Canceled, None);
    }

    let cloning = std::time::Instant::now();
    let CommonProducts {
        material_seed,
        shared_surfaces,
        scene_models: common_scene_models,
        light_defs: common_light_defs,
        pen_table: common_pen_table,
        pen_table_loaded: common_pen_loaded,
        lochit_table: common_lochit_table,
        tracers: mut common_tracers,
        xmodel_walk,
        s1_common_bytes,
        teamsets,
        film_visions: mut common_film_visions,
        mut weapons,
        mut fpv_meshes,
        mut world_weapons,
        mut projectile_meshes,
        mut xanims,
        mut player_anim_sources,
        fx: common_fx,
        fx_models: common_fx_models,
        impact_fx: common_impact,
        t5_xanims,
        t5_fx,
        iw5_materials,
        iw3_materials,
        sp_extra_materials,
        strings,
        nx1_sound,
        nx1_hud,
        counts:
            CommonCounts {
                startup_count,
                t5_mat_count,
                t5_reuse_mat,
                t5_xanim_n,
                foreign_count,
                seed_mat,
                seed_img,
                common_reuse_mat,
                common_reuse_img,
            },
        report: mut common_report,
        localize_report,
    } = common.products.clone();
    let clone_ms = cloning.elapsed().as_secs_f32() * 1000.0;
    let iw5_mat_n = iw5_materials.materials.len();
    common_report.append(&mut donor_report);
    common_report.push(format!(
        "common set: {reach} for {} (prepared in {:.0}ms, {:.1}s ago); match copy {clone_ms:.0}ms; {} donor image batches and {} kept payloads ({:.1}MiB) shared, not decoded again",
        common.key,
        common.prepared_ms,
        common.ready_at.elapsed().as_secs_f32(),
        common.donor_batches(),
        common.retained_payloads(),
        common.retained_bytes() as f64 / (1024.0 * 1024.0),
    ));
    let common_images = hold_image_plan(
        "common_mp FPV",
        common.fpv_plan.clone(),
        load_jobs::open(JobKind::ImageDecode).namespace("iw4"),
    );

    let opened_map = map_open.await;
    if progress.is_canceled() {
        drop(opened_map);
        diag::info!(
            World,
            "match walk: canceled before the map walk — load retargeted"
        );
        return (MatchLoadOutcome::Canceled, None);
    }
    let source_game = opened_map.as_ref().ok().map(|(_, image)| image.game);
    let (loaded, map_namespace, donors) = match opened_map {
        Ok((path, image)) => {
            let game = image.game;
            // Sandbox skins from other maps walk beside this one, and a
            // COD4 or WaW map, which has no soldiers of its own, borrows
            // MW2's in every mode.
            let no_soldiers = matches!(game, crate::ZoneGame::Iw3 | crate::ZoneGame::T4);
            let donors = crate::sandbox::skins::start_donors(
                &path,
                no_soldiers,
                matches!(
                    game,
                    crate::ZoneGame::T5 | crate::ZoneGame::Iw5 | crate::ZoneGame::T6
                ),
                &material_seed,
                &mut common_report,
            );
            (
                lane(game).load_world(
                    &path,
                    &image,
                    &progress,
                    shared_surfaces,
                    material_seed,
                    &mut common_film_visions,
                ),
                // COD4 and WaW maps play on MW2's shared content (its
                // weapons, hands, lights and effects), so they take MW2's
                // namespace.
                Some(match game {
                    crate::ZoneGame::Iw3 | crate::ZoneGame::T4 => crate::AssetNamespace::Iw4,
                    game => crate::AssetNamespace::from_zone_game(game),
                }),
                donors,
            )
        }
        Err(gap) => {
            drop(material_seed);
            (
                LoadedWorld::with_gap(
                    WorldDrawPolicy::default(),
                    PreparedCapability::PreparedWorld,
                    gap,
                    Some("assets::session_load::load_prepared_match/zone_open"),
                ),
                None,
                None,
            )
        }
    };

    let LoadedWorld {
        mut world,
        mut materials,
        collision: clip,
        spawns: dm_spawns,
        mut bodies,
        fpv_meshes: map_fpv,
        xanims: map_xanims,
        mut facts,
        arena_bytes: s1_map_bytes,
        mut sound,
        bo2_effects,
        mut report,
        gaps,
    } = loaded;
    if let Some(nx1_sound) = nx1_sound {
        match &mut sound {
            Some(Ok(sound)) => sound.absorb(nx1_sound),
            None => sound = Some(Ok(nx1_sound)),
            Some(Err(_)) => {
                report.push("NX1 audio not installed because the host sound bank failed".into())
            }
        }
    }
    let donor_materials = match donors {
        Some(donors) => donors.join(&mut bodies, &mut fpv_meshes, &mut report),
        None => Vec::new(),
    };
    world
        .map_xmodel_scene_assets
        .absorb_captured(common_scene_models);
    report.append(&mut common_report);

    if facts.team_settings.allies.is_none() && facts.team_settings.axis.is_none() {
        if let Some(name) = facts.t5_teamset.as_ref() {
            if let Some(icons) = teamsets.get(name) {
                facts.team_settings = icons.clone();
            }
        }
    }
    if facts.t5_teamset.is_some() {
        facts.script_sound.attackers = facts
            .script_sound
            .attackers
            .or_else(|| facts.team_settings.attackers.clone());
        facts.script_sound.defenders = facts
            .script_sound
            .defenders
            .or_else(|| facts.team_settings.defenders.clone());
    }
    match (
        facts.t5_teamset.as_deref(),
        facts.team_settings.allies.as_ref(),
        facts.team_settings.axis.as_ref(),
    ) {
        (Some(ts), Some(a), Some(x)) => {
            report.push(format!("team icons: teamset={ts} allies={a} axis={x}"));
        }
        (Some(ts), ..) => {
            report.push(format!(
                "team icons gap: teamset={ts} but common_mp had no matching _teamset_*.gsc icons"
            ));
        }
        _ => {}
    }

    report.push(format!(
        "map teams: allies={:?} axis={:?} attackers={:?} defenders={:?}",
        facts.team_settings.allies_name,
        facts.team_settings.axis_name,
        facts.script_sound.attackers,
        facts.script_sound.defenders,
    ));

    report.push(format!(
        "s1 pool walked: common={s1_common_bytes} map={s1_map_bytes} total={} rss={}",
        s1_common_bytes.saturating_add(s1_map_bytes),
        crate::process_resident_bytes().unwrap_or(0),
    ));

    let common_xanim_count = xanims.len();
    let map_xanim_count = map_xanims.len();
    let t5_xanim_added = xanims.absorb(t5_xanims);
    xanims.absorb_local(map_xanims);
    weapons.resolve_sz_xanim_edges(&xanims);
    let weapon_clip_indices = weapons.bound_weapon_xanim_indices();
    let clip_prewarm_started = std::time::Instant::now();
    let failed_weapon_clips: Vec<_> = weapon_clip_indices
        .iter()
        .copied()
        .filter(|&index| xanims.clip_at(index).is_none())
        .collect();
    report.push(format!(
        "weapon XAnim CPU prewarm: linked={} decoded={} failed={} elapsed_ms={:.1}",
        weapon_clip_indices.len(),
        weapon_clip_indices.len() - failed_weapon_clips.len(),
        failed_weapon_clips.len(),
        clip_prewarm_started.elapsed().as_secs_f64() * 1000.0,
    ));
    for index in failed_weapon_clips.iter().take(16) {
        report.push(format!(
            "weapon XAnim decode gap: index={index} name={}",
            xanims.name_at(*index).unwrap_or("<unknown>")
        ));
    }
    let t6_alt_raises = weapons.time_t6_alternate_raises(&xanims);
    report.push(format!("T6 alternate raises timed by their clips: {t6_alt_raises}"));
    let (note_actions, inline_note_actions) = weapons.resolve_notetrack_actions(&xanims);
    report.push(format!(
        "weapon notetrack actions linked: {note_actions} ({inline_note_actions} T5 inline)"
    ));
    let sz_xanims = weapons.sz_xanim_edge_census();
    report.push(format!(
        "XAnim generation: common={common_xanim_count} t5={t5_xanim_n} t5_keys={t5_xanim_added} collide={} map={map_xanim_count} merged={}",
        xanims.collide_name_count(),
        xanims.len()
    ));
    report.push(format!(
        "weapon szXAnims after absorb: bound={} unresolved={} absent={}",
        sz_xanims.bound, sz_xanims.unresolved, sz_xanims.absent,
    ));
    player_anim_sources.bind_leaves(&xanims);
    report.push(player_anim_sources.bind_report_line());
    let gap_lines: Vec<String> = gaps
        .iter()
        .map(|gap| match gap.addr {
            Some(addr) => format!("lane gap [{addr}]: {}", gap.reason),
            None => format!("lane gap: {}", gap.reason),
        })
        .collect();
    report.extend(gap_lines.iter().cloned());
    report.extend(bodies.report_lines());
    let map_fpv_n = map_fpv.len();
    let map_fpv_added = fpv_meshes.absorb(map_fpv);
    fpv_meshes.set_map_namespace(map_namespace);
    weapons.resolve_fpv_mesh_edges(&fpv_meshes);
    let worn = crate::sandbox::skins::worn();
    // A look picked for Zombies brings its own arms.
    let character = worn[0]
        .is_none()
        .then(|| crate::sandbox::skins::zombies_arms(&zone_name, &fpv_meshes))
        .flatten();
    let mut sleeves = match &character {
        Some(arms) => [Some(arms.clone()), Some(arms.clone())],
        None => crate::sandbox::skins::loaded_sleeves(&fpv_meshes),
    };
    if character.is_none() {
        for (body, arms) in worn.iter().zip(&mut sleeves) {
            if let (Some((_, body)), Some(arms)) = (body, arms)
                && let Some(own) = own_arms(body, arms, &bodies, &mut fpv_meshes, &materials)
            {
                arms.1 = own;
            }
        }
    }
    let two_gun_hands: Vec<_> = weapons
        .t6_two_gun_hands()
        .map(|name| (crate::AssetNamespace::T6.content(), name))
        .into_iter()
        .collect();
    for (game, name) in sleeves.iter().flatten() {
        fpv_meshes.give_left_gun_tag(*game, name, &two_gun_hands);
    }
    weapons.resolve_fpv_hands_worn(&fpv_meshes, &bodies, &sleeves);
    {
        let arms: Vec<String> = fpv_meshes
            .names_in(map_namespace.unwrap_or(crate::AssetNamespace::Iw4))
            .filter(|name| asset_model::is_arms_model(name))
            .map(str::to_owned)
            .collect();
        let names: Vec<&str> = arms.iter().map(String::as_str).collect();
        for (side, (body, arms)) in ["allies", "axis"].iter().zip(worn.iter().zip(&sleeves)) {
            if let Some((game, body)) = body {
                let shown = arms.as_ref().map_or("(team's)", |(_, name)| name.as_str());
                report.push(format!("skin {side} {}:{body}: sleeves {shown}", game.as_str()));
            }
        }
        // A character's arms say nothing about the outfit's.
        if character.is_none() {
            crate::sandbox::skins::set_loaded_sleeves(&worn, &sleeves);
        }
        let side = |axis: bool| {
            (1..weapons.len() as u32)
                .find_map(|id| weapons.fpv_hands_of(id, axis))
                .and_then(|(hands, _)| hands.key().map(|(_, name)| name.to_owned()))
                .unwrap_or_else(|| "(none)".into())
        };
        report.push(format!("FPV hands: allies={} axis={} (sleeves here: {})", side(false), side(true), names.join(" ")));
    }
    let assembly_started = std::time::Instant::now();
    weapons.set_sells_sickle(["zombie_cosmodrome", "zombie_coast"].iter().any(|map| zone_name.contains(map)));
    let assemblies = weapons.resolve_fpv_assemblies(&fpv_meshes, &xanims);
    report.push(format!(
        "FPV assemblies: built={} kit sides linked={} refused={} clip track tables={} elapsed_ms={:.1}",
        assemblies.built,
        assemblies.linked,
        assemblies.refused,
        assemblies.clip_tables,
        assembly_started.elapsed().as_secs_f64() * 1000.0,
    ));

    world_weapons.seal_identity();
    weapons.resolve_world_model_edges(&world_weapons);
    let world_model_edges = weapons.world_model_edge_census();
    report.push(format!(
        "world gun generation: catalog={}; worldModel edges bound={} unresolved={} absent={}",
        world_weapons.len(),
        world_model_edges.bound,
        world_model_edges.unresolved,
        world_model_edges.absent,
    ));
    let dependency_gaps = weapons.dependency_gaps();
    let selectable_gap_ids: std::collections::BTreeSet<_> = dependency_gaps
        .iter()
        .map(|gap| gap.id)
        .filter(|&id| weapons.describe_configuration(id).is_some())
        .collect();
    report.push(format!(
        "weapon dependency audit: {} gaps in {} definitions; selectable={}",
        dependency_gaps.len(),
        dependency_gaps
            .iter()
            .map(|gap| gap.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        selectable_gap_ids.len(),
    ));
    for gap in &dependency_gaps {
        report.push(format!(
            "weapon dependency gap: {} {} `{}`",
            weapons.name_of(gap.id),
            gap.kind,
            gap.name
        ));
    }
    report.push(format!(
        "FPV map fanout: map={map_fpv_n} added={map_fpv_added} merged={} map_ns={map_namespace:?}",
        fpv_meshes.len()
    ));

    let before_unrouted = materials.unrouted_material_count();
    let promoted = materials.promote_iw5_fallback_tables();
    let t5_alias_map = materials.absorb_t5_feature_token_donors();
    let stub_routed = materials.reroute_stub_materials();
    let after_unrouted = materials.unrouted_material_count();
    // JMOD_UNROUTED_DUMP=<substring>: the materials still without a route
    // after every fallback, whose technique set contains <substring>.
    if let Ok(filter) = std::env::var("JMOD_UNROUTED_DUMP") {
        for facts in materials.technique_set_facts() {
            if facts.name.as_str().contains(filter.as_str()) {
                diag::info!(
                    World,
                    "techset facts: {} ns={:?} table={} iw5_fb={} t5_fb={} zone={:?}",
                    facts.name.as_str(),
                    facts.namespace,
                    facts.table.is_some(),
                    facts.iw5_fallback_table.is_some(),
                    facts.t5_fallback_table.is_some(),
                    facts.zone
                );
            }
        }
        for material in materials.materials.iter().filter(|m| m.route.is_none()) {
            let techset = material.technique_set.as_str();
            if techset.contains(filter.as_str()) {
                diag::info!(
                    World,
                    "unrouted material: {} ns={:?} techset={techset} sort={}",
                    material.name.as_str(),
                    material.namespace,
                    material.sort_key
                );
            }
        }
    }
    let takes_ml = materials
        .materials
        .iter()
        .filter(|m| materials.takes_model_lighting(m) == Some(true))
        .count();
    let t5_fb = materials
        .technique_set_facts()
        .iter()
        .filter(|facts| facts.t5_fallback_table.is_some())
        .count();
    report.push(format!(
        "material route: iw5_promoted={promoted} \
             t5_tech_alias={t5_alias_map} t5_fallback={t5_fb} stub_routed={stub_routed} \
             unrouted {before_unrouted}→{after_unrouted}; takes_model_lighting={takes_ml}"
    ));

    let map_reuse_mat = materials.link_reused_materials;
    let map_reuse_img = materials.link_reused_images;
    let pool_mat = materials.materials.len();
    let pool_img = materials.images.len();
    report.push(format!(
            "s2 pool: seed_mat={seed_mat} seed_img={seed_img} common_reuse_mat={common_reuse_mat} common_reuse_img={common_reuse_img} map_reuse_mat={map_reuse_mat} map_reuse_img={map_reuse_img} pool_mat={pool_mat} pool_img={pool_img}"
        ));
    let map_new = pool_mat.saturating_sub(seed_mat);

    let mut global = materials;
    let mut provisional_map_ids: Vec<usize> = (0..global.materials.len()).collect();

    let iw5_linked = global.absorb_asset_population_host_materials_win(iw5_materials);
    let iw3_linked = global.absorb_asset_population_host_materials_win(iw3_materials);
    let _sp_extra_linked = global.absorb_asset_population_host_materials_win(sp_extra_materials);
    report.push(format!("cod4 weapon materials: linked={}", iw3_linked.len()));
    report.push(format!(
        "iw5 leftover materials: donor={iw5_mat_n} linked={} pool={}",
        iw5_linked.len(),
        global.materials.len(),
    ));
    for (donor, models) in donor_materials {
        let linked = global.absorb_asset_population_host_materials_win(donor);
        report.push(format!("skin donor materials: linked={} pool={}", linked.len(), global.materials.len()));
        // Borrowed vehicles: their surfaces index the donor's catalog, whose
        // materials now sit after the map's in the local ids.
        let base = provisional_map_ids.len();
        provisional_map_ids.extend(linked);
        for (name, asset) in models {
            let rebase = |skel: &std::sync::Arc<asset_model::ModelSkel>| {
                let mut skel = (**skel).clone();
                for slot in skel.surface_materials.iter_mut().flatten() {
                    *slot = asset_model::WalkLocalMaterialIndex::from_walk(slot.get() + base);
                }
                std::sync::Arc::new(skel)
            };
            let asset = match &asset {
                crate::MapXModelSceneAsset::Iw4(skel) => crate::MapXModelSceneAsset::Iw4(rebase(skel)),
                crate::MapXModelSceneAsset::Iw5(skel) => crate::MapXModelSceneAsset::Iw5(rebase(skel)),
                crate::MapXModelSceneAsset::T5(skel) => crate::MapXModelSceneAsset::T5(rebase(skel)),
                crate::MapXModelSceneAsset::Unavailable { .. } => continue,
            };
            report.push(format!("garage: borrowed vehicle {name}"));
            world
                .map_xmodel_scene_assets
                .insert(crate::MapXModelAssetKey(name), asset);
        }
    }
    let promoted = global.promote_iw5_fallback_tables();
    let t5_alias = global.absorb_t5_feature_token_donors();
    global.reroute_stub_materials();
    let mat_refs = global.material_ref_census();
    let img_refs = global.image_ref_census();
    let shader_refs = global.shader_ref_census();
    let decl_refs = global.vertex_decl_ref_census();
    report.push(format!(
            "asset_ref before finalize: materials n={} real={} reference={}; images n={} real={} reference={}; shaders n={} real={} reference={}; decls n={} real={} reference={}",
            mat_refs.n, mat_refs.real, mat_refs.reference,
            img_refs.n, img_refs.real, img_refs.reference,
            shader_refs.n, shader_refs.real, shader_refs.reference,
            decl_refs.n, decl_refs.real, decl_refs.reference,
        ));
    crate::bot_model::install_local_bot_materials(&mut global);
    let (mut global, finalized_ids) = global.publish();
    let map_ids = provisional_map_ids
        .into_iter()
        .map(|id| finalized_ids.get(id).copied().flatten())
        .collect::<Vec<_>>();
    let t5_fb = global
        .technique_set_facts()
        .iter()
        .filter(|facts| facts.t5_fallback_table.is_some())
        .count();
    report.push(format!(
            "material generation: startup={startup_count} t5={t5_mat_count} t5_reuse={t5_reuse_mat} foreign={foreign_count} common_pool={seed_mat} map_new={map_new} pooled={pool_mat} global={} common_reuse={common_reuse_mat} map_reuse={map_reuse_mat} unresolved_aliases={} iw5_promoted={promoted} t5_tech_alias={t5_alias} t5_fallback={t5_fb}",
            global.materials.len(),
            finalized_ids.iter().filter(|id| id.is_none()).count(),
        ));
    let mat_refs = global.material_ref_census();
    let img_refs = global.image_ref_census();
    let shader_refs = global.shader_ref_census();
    let decl_refs = global.vertex_decl_ref_census();
    report.push(format!(
            "asset_ref after finalize: materials n={} real={} reference={}; images n={} real={} reference={}; shaders n={} real={} reference={}; decls n={} real={} reference={}",
            mat_refs.n, mat_refs.real, mat_refs.reference,
            img_refs.n, img_refs.real, img_refs.reference,
            shader_refs.n, shader_refs.real, shader_refs.reference,
            decl_refs.n, decl_refs.real, decl_refs.reference,
        ));

    let global_memory = global.image_memory();
    report.push(global_memory.report_row("image memory global generation"));
    report.push(format!(
        "canonical materials after absorb: n={} images={} decoded={}",
        global.materials.len(),
        global_memory.images,
        global_memory.decoded_images,
    ));
    let shader_census = global.shader_source_census();
    report.push(format!(
        "shader source corpus: programs={} unresolved_aliases={} byteless={}",
        shader_census.programs, shader_census.unresolved_aliases, shader_census.byteless,
    ));
    let decl_streams = global.vertex_decl_stream_census();
    report.push(format!(
        "vertex decls: n={} stream0={} ppcc0t0t0nn n={} streams={}",
        decl_streams.n,
        decl_streams.stream0,
        decl_streams.ppcc_n,
        decl_streams
            .ppcc_stream_count
            .map(|n| n.to_string())
            .unwrap_or_else(|| "missing".into()),
    ));

    // The donors first, and only then the plan that claims the same names
    // they do. Its claims are resolved against the catalog they leave behind
    // rather than against the one it was built from, which is why it waited.
    for kept in common.donor_images().await {
        let job = load_jobs::open(JobKind::ImageDecode)
            .namespace(kept.namespace)
            .canonical(kept.label)
            .depends_on(kept.job)
            .plan_ready()
            .enqueued()
            .started()
            .finished()
            .joined();
        merge_image_batch(
            &mut global,
            kept.label,
            kept.batch.share(),
            job,
            &mut report,
        );
    }
    if let Some(held) = common_images
        && let Some(pending) = held.prune_then_enqueue(&mut global, &progress, &mut report)
    {
        let job = pending.job;
        let (label, batch) = pending.join().await;
        let kept = common.retain(&batch);
        report.push(format!(
            "{label} payloads kept for the next map: +{:.1}MiB (common set holds {} payloads, {:.1}MiB)",
            kept as f64 / (1024.0 * 1024.0),
            common.retained_payloads(),
            common.retained_bytes() as f64 / (1024.0 * 1024.0),
        ));
        merge_image_batch(&mut global, label, batch, job, &mut report);
    }
    if let Ok(path) = &zone_ff {
        let stage = progress.begin_scoped(StageId::Images, "merged", None);
        let decoded = crate::decode_material_color_maps(path, &mut global, &stage, load_pool());
        stage.finish_from(&decoded);
        match decoded {
            Ok(stats) => report.push(format!(
                "merged material images: {}/{} decoded, {} missing, {} unsupported",
                stats.decoded, stats.requested, stats.missing, stats.unsupported
            )),
            Err(error) => report.push(format!("merged material images gap: {error}")),
        }
    }
    if let Some(draw) = world.draw.as_mut() {
        let attenuation_namespace = match source_game {
            Some(crate::ZoneGame::Iw5) => Some(crate::AssetNamespace::Iw5),
            Some(crate::ZoneGame::T4) => Some(crate::AssetNamespace::Iw3),
            _ => None,
        };
        if let Ok(path) = &zone_ff
            && let Some(namespace) = attenuation_namespace
        {
            register_light_def_images(path, &mut global, &mut draw.light_defs, namespace);
        }
        crate::resolve_primary_light_attenuation(draw, &global, &common_light_defs);
        let dynamic_light_name =
            (map_namespace == Some(crate::AssetNamespace::Iw4)).then_some("light_dynamic");
        let dynamic_light = dynamic_light_name.and_then(|name| {
            crate::resolve_named_light_def(name, &draw.light_defs, &common_light_defs, &global)
        });
        let (ordinal, source) = crate::resolve_outdoor_image(
            draw.outdoor_image_name.as_deref(),
            map_namespace.unwrap_or(crate::AssetNamespace::Iw4),
            &global,
        );
        draw.outdoor_image = ordinal;
        if source == "$outdoor" && draw.outdoor_image_name.is_none() {
            draw.outdoor_image_name = Some("$outdoor".into());
        }
        report.push(format!(
            "outdoorImage: source={source} name={} global_ordinal={} lookup_m00={:.6e} lookup_m30={:.4}",
            draw.outdoor_image_name.as_deref().unwrap_or("-"),
            draw.outdoor_image
                .map(|i| i.to_string())
                .unwrap_or_else(|| "NONE".into()),
            f32::from_bits(draw.outdoor_lookup[0]),
            f32::from_bits(draw.outdoor_lookup[12]),
        ));
        let named = draw
            .primary_lights
            .iter()
            .filter(|light| light.def_name.as_ref().is_some_and(|name| !name.is_empty()))
            .count();
        let atten = draw
            .primary_lights
            .iter()
            .filter(|light| light.attenuation_image.is_some())
            .count();
        report.push(format!(
            "GfxLightDef resolve: common_defs={} map_defs={} named_lights={named} atten_image={atten} (light-def name → global catalog; missing stays None)",
            common_light_defs.len(),
            draw.light_defs.len(),
        ));
        report.push(format!(
            "GfxLightDef names: common={:?} map={:?} lights={:?} images_common={:?} images_map={:?}",
            common_light_defs
                .iter()
                .map(|def| def.name.as_str())
                .collect::<Vec<_>>(),
            draw.light_defs
                .iter()
                .map(|def| def.name.as_str())
                .collect::<Vec<_>>(),
            draw.primary_lights
                .iter()
                .filter_map(|light| light.def_name.as_deref())
                .collect::<Vec<_>>(),
            common_light_defs
                .iter()
                .map(|def| def.attenuation_image_name.as_deref())
                .collect::<Vec<_>>(),
            draw.light_defs
                .iter()
                .map(|def| def.attenuation_image_name.as_deref())
                .collect::<Vec<_>>(),
        ));
        if let Ok(path) = &zone_ff {
            let mut requested: Vec<(usize, u8)> = draw
                .primary_lights
                .iter()
                .filter_map(|light| Some((light.attenuation_image?, light.attenuation_sampler)))
                .collect();
            if let Some(dynamic) = dynamic_light
                && let Some(image) = dynamic.attenuation_image
            {
                requested.push((image, dynamic.attenuation_sampler));
            }
            let want: std::collections::BTreeSet<usize> =
                requested.iter().map(|(index, _)| *index).collect();
            let want = want.len();
            let stage = progress.begin_scoped(StageId::Images, "attenuation", None);
            let decoded = crate::decode_catalog_images_from_iwd(
                path,
                &mut global,
                requested,
                &stage,
                load_pool(),
            );
            stage.finish_from(&decoded);
            match decoded {
                Ok(n) => report.push(format!(
                    "IWD light attenuation: decoded {n} of {want} GfxLightDef images (Image_LoadFromIwi; empty payload is not a host ramp)"
                )),
                Err(error) => report.push(format!("IWD light attenuation: {error}")),
            }
        }

        crate::resolve_primary_light_attenuation(draw, &global, &common_light_defs);
        // A spot or omni primary light needs its falloff ramp's width: the
        // lit shaders read it (LIGHT_FALLOFF_PLACEMENT), and without it
        // every surface the light owns is refused (drawn as a checker).
        let no_falloff: Vec<String> = draw
            .primary_lights
            .iter()
            .enumerate()
            .filter(|(i, light)| {
                *i != 0
                    && light.light_type != lighting_iw4::GFX_LIGHT_TYPE_DIR
                    && light.falloff_image_width.is_none()
            })
            .map(|(i, light)| format!("{i}:{}", light.def_name.as_deref().unwrap_or("-")))
            .collect();
        report.push(format!(
            "primary lights without a falloff width: {} {no_falloff:?}",
            no_falloff.len()
        ));
        let resolved_dynamic = dynamic_light_name.and_then(|name| {
            crate::resolve_named_light_def(name, &draw.light_defs, &common_light_defs, &global)
        });
        let dynamic_decoded = resolved_dynamic
            .and_then(|light| light.attenuation_image)
            .is_some_and(|index| {
                global
                    .images
                    .get(index)
                    .is_some_and(|image| image.decoded.is_some())
            });
        report.push(format!(
            "FX light_dynamic: image={:?} decoded={} width={:?} sampler={}",
            resolved_dynamic.and_then(|light| light.attenuation_image),
            dynamic_decoded,
            resolved_dynamic.and_then(|light| light.falloff_image_width),
            resolved_dynamic.map_or(0, |light| light.attenuation_sampler),
        ));
        world.dynamic_light =
            resolved_dynamic.filter(|light| dynamic_decoded && light.falloff_image_width.is_some());
        if dynamic_light_name.is_some() && world.dynamic_light.is_none() {
            report.push(
                "FX light_dynamic GAP: light definition or decoded attenuation image missing; additional FX lights unavailable"
                    .into(),
            );
        }
    }
    let builtins = crate::decode_in_zone_builtin_images(&mut global);
    if builtins != 0 {
        report.push(format!(
            "in-zone builtin images: decoded {builtins} leftover $ 2D loadDefs after absorb"
        ));
    }
    if let Ok(path) = &zone_ff {
        let stage = progress.begin_scoped(StageId::Images, "tracers", None);
        let decoded = crate::material_images::decode_color_or_2d_for_keys(
            path,
            &mut global,
            common_tracers.material_keys(),
            &stage,
            load_pool(),
        );
        stage.finish_from(&decoded);
        match decoded {
            Ok(n) => report.push(format!(
                "tracer beam images after absorb: {n} TS_COLOR_MAP/TS_2D decoded"
            )),
            Err(error) => report.push(format!("tracer beam images after absorb: {error}")),
        }
    }
    let unique: std::collections::BTreeSet<String> = common_tracers
        .named_materials()
        .map(str::to_owned)
        .collect();
    for name in &unique {
        let bind = crate::fx_material_bind_name(name);
        let twins: Vec<&str> = global
            .materials
            .iter()
            .filter(|m| m.name.as_str() == bind)
            .map(|m| m.name.as_str())
            .collect();
        report.push(format!("tracer material `{name}` global twins={twins:?}"));
    }
    report.push(format!(
        "tracer color maps after absorb: Bound into global ({} unique names; no clone sidecar)",
        unique.len()
    ));

    world.fx.absorb(common_fx);
    let common_fx_model_n = common_fx_models.len();
    let map_fx_model_n = world.fx_models.len();
    let common_fx_model_added = world.fx_models.absorb(common_fx_models);
    let leftover_t5_fx_n = t5_fx.len();
    let leftover_t5_fx_gaps = t5_fx.capture_gaps;
    world.fx.absorb_missing(t5_fx);
    report.push(format!(
        "leftover t5 fx absorb_missing: donor={leftover_t5_fx_n} gaps={leftover_t5_fx_gaps} host now {}",
        world.fx.len()
    ));
    let fx_model_walked_n = world.fx_models.len();
    world.fx_models.keep_referenced(&world.fx.model_hints());
    world.fx.resolve_model_edges(&world.fx_models);
    let fx_model_edges = world.fx.model_edge_census();
    report.push(format!(
        "FX model generation: map={map_fx_model_n} common={common_fx_model_n} added={common_fx_model_added} walked={fx_model_walked_n} retained={} edges bound={} unresolved={} absent={}",
        world.fx_models.len(),
        fx_model_edges.bound,
        fx_model_edges.unresolved,
        fx_model_edges.absent,
    ));
    weapons.resolve_combat_fx(&world.fx, &common_tracers);
    weapons.resolve_projectile_fx_edges(&world.fx);
    let projectile_fx = weapons.projectile_fx_edge_census();
    report.push(format!(
        "weapon projectile FX after absorb: bound={} unresolved={} absent={}",
        projectile_fx.bound, projectile_fx.unresolved, projectile_fx.absent,
    ));
    {
        let materials = &global;
        let fx_model_materials = world.fx_models.resolve_materials(materials);
        report.push(format!(
            "FX model materialHandles after absorb: bound={} unresolved={} absent={}",
            fx_model_materials.bound, fx_model_materials.unresolved, fx_model_materials.absent,
        ));
        weapons.resolve_hud_material_edges(materials);
        if let Some(glass) = world.fx_glass.as_mut() {
            glass.resolve_material_edges(materials);
            let census = glass.material_edge_census();
            report.push(format!(
                "glass Material* after absorb: bound={} unresolved={} absent={}",
                census.bound, census.unresolved, census.absent
            ));
        }
        let hud_materials = weapons.hud_material_edge_census();
        let technique_sets = materials.technique_set_edge_census();
        report.push(format!(
            "material pointer graph after finalize: weapon_hud bound={} unresolved={} absent={}; technique_set bound={} unresolved={} absent={}",
            hud_materials.bound,
            hud_materials.unresolved,
            hud_materials.absent,
            technique_sets.bound,
            technique_sets.unresolved,
            technique_sets.absent,
        ));
        let graph = crate::resolve_after_absorb(
            materials,
            &mut common_tracers,
            &mut world.fx,
            None,
            Some(&mut bodies),
            Some(&mut world_weapons),
            None,
            Some(&mut fpv_meshes),
            Some(&mut projectile_meshes),
        );
        let mut streak_models = Vec::new();
        for (name, entry) in projectile_meshes.streak_models() {
            let row = entry.material_row();
            streak_models.push(format!(
                "{name}({} surfaces, {} bound)",
                row.len(),
                row.iter().flatten().count()
            ));
            world
                .map_xmodel_scene_assets
                .insert_bound(name, entry.skel.clone(), row);
            // The Juggernaut is worn, in the Exosuit's place.
            let axis = match name {
                "mp_fullbody_ally_juggernaut" => false,
                "mp_fullbody_opforce_juggernaut" => true,
                _ => continue,
            };
            bodies.insert_bound(crate::BodyMeshEntry {
                skel: (*entry.skel).clone(),
                material_keys: entry.material_keys.clone(),
                material_edges: entry.material_edges.clone(),
            });
            bodies.set_class_kit(
                axis,
                crate::KitClass::Exosuit,
                crate::SoldierKit { body: name.to_owned(), head: None, arms: None, nx1_arms: None },
            );
        }
        report.push(format!("killstreak models: {}", streak_models.join(", ")));
        report.push(format!(
            "asset graph after absorb: tracer_mat bound={} unresolved={} absent={}; fx_elem bound={} unresolved={} absent={}; fx_child bound={} unresolved={} absent={}; fx_runner bound={} unresolved={} absent={}; body materialHandles bound={} unresolved={} absent={}; world-gun materialHandles bound={} unresolved={} absent={}; FPV materialHandles bound={} unresolved={} absent={} (WeaponDef.tracerType stamped at common_mp walk)",
            graph.tracer_materials.bound,
            graph.tracer_materials.unresolved,
            graph.tracer_materials.absent,
            graph.fx_elem_materials.bound,
            graph.fx_elem_materials.unresolved,
            graph.fx_elem_materials.absent,
            graph.fx_nested_children.bound,
            graph.fx_nested_children.unresolved,
            graph.fx_nested_children.absent,
            graph.fx_runner_children.bound,
            graph.fx_runner_children.unresolved,
            graph.fx_runner_children.absent,
            graph.xmodel_body_materials.bound,
            graph.xmodel_body_materials.unresolved,
            graph.xmodel_body_materials.absent,
            graph.xmodel_gun_materials.bound,
            graph.xmodel_gun_materials.unresolved,
            graph.xmodel_gun_materials.absent,
            graph.xmodel_fpv_materials.bound,
            graph.xmodel_fpv_materials.unresolved,
            graph.xmodel_fpv_materials.absent,
        ));
        report.push(format!(
            "Material stamp: iw4={} t5={} iw5={} (name-link identity; colliding T5 names are the later-zone row)",
            materials.namespace_count(crate::AssetNamespace::Iw4),
            materials.namespace_count(crate::AssetNamespace::T5),
            materials.namespace_count(crate::AssetNamespace::Iw5),
        ));
        report.push(format!(
            "fx elem material edges after absorb: {} bound ({} unique), {} unresolved (temp={}, catalog_miss={}), {} absent of {} Material* visuals (FxElemDef+0xbc); {} decal mark arms ({} Bound slots, {} unresolved, {} temp, {} array-unpatched)",
            world.fx.material_visual_bound_count(),
            world.fx.material_visual_unique_bound_count(),
            world.fx.material_visual_unresolved_count(),
            world.fx.material_visual_unresolved_temp_count(),
            world.fx.material_visual_unresolved_miss_count(),
            world.fx.material_visual_absent_count(),
            world.fx.material_visual_count(),
            world.fx.material_visual_decal_count(),
            world.fx.decal_mark_bound_slot_count(),
            world.fx.decal_mark_unresolved_slot_count(),
            world.fx.decal_mark_temp_slot_count(),
            world.fx.material_visual_decal_unpatched_count()
        ));
        report.push(format!(
            "fx elem decal unique Bound after absorb: {} (mc={}, wc={}); decoded color/2D in catalog {} of {} (not sprite Plan)",
            world.fx.unique_decal_mark_count(),
            world.fx.unique_decal_mark_mc_count(),
            world.fx.unique_decal_mark_wc_count(),
            world.fx.unique_decal_mark_decoded_color_count(materials),
            world.fx.unique_decal_mark_count()
        ));
        let miss = world
            .fx
            .unique_decal_mark_decoded_miss_samples(materials, 8);
        if !miss.is_empty() {
            report.push(format!(
                "fx elem decal catalog nocolor sample: {}",
                miss.join("; ")
            ));
        }
        let samples = world.fx.unresolved_material_samples(8);
        if !samples.is_empty() {
            report.push(format!(
                "fx elem unresolved Material* sample: {}",
                samples.join("; ")
            ));
        }
        let mark_samples = world.fx.decal_mark_samples(8);
        if !mark_samples.is_empty() {
            report.push(format!(
                "fx elem decal mark sample: {}",
                mark_samples.join("; ")
            ));
        }
    }

    report.push(
        "fx color maps handoff: n=0 bytes=0 (Bound GPU bind at spawn; no CPU clone sidecar; stub_aliases=0)"
            .into(),
    );
    {
        let missing: Vec<crate::MaterialKey> = world
            .fx
            .unique_bound_hints()
            .into_iter()
            .chain(world.fx.unique_decal_mark_hints())
            .filter(|(index, _)| !crate::fx_color_decoded_in_catalog(&global, *index))
            .filter_map(|(index, _)| {
                let material = global.materials.get(index)?;
                Some(crate::MaterialKey {
                    namespace: material.namespace,
                    name: material.name.as_str().to_owned(),
                })
            })
            .collect();
        if !missing.is_empty() {
            if let Ok(path) = &zone_ff {
                let stage = progress.begin_scoped(StageId::Images, "fx_elem", None);
                let decoded = crate::material_images::decode_color_or_2d_for_keys(
                    path,
                    &mut global,
                    missing,
                    &stage,
                    load_pool(),
                );
                stage.finish_from(&decoded);
                match decoded {
                    Ok(n) => report.push(format!(
                        "fx elem 2d images after absorb: {n} TS_COLOR_MAP/TS_2D decoded"
                    )),
                    Err(error) => report.push(format!("fx elem 2d images after absorb: {error}")),
                }
            }
        }
        let nocolor: Vec<(usize, String)> = world
            .fx
            .unique_bound_hints()
            .into_iter()
            .filter(|(index, _)| !crate::fx_color_decoded_in_catalog(&global, *index))
            .map(|(index, hint)| (index, hint.to_owned()))
            .collect();
        if !nocolor.is_empty() {
            let (distortion, other): (Vec<_>, Vec<_>) = nocolor
                .into_iter()
                .partition(|(_, hint)| hint.contains("distortion"));
            report.push(format!(
                "fx elem Bound without decoded color: {} of {} unique (distortion={}, other={}) other_sample: {}",
                distortion.len() + other.len(),
                world.fx.material_visual_unique_bound_count(),
                distortion.len(),
                other.len(),
                if other.is_empty() {
                    "-".to_string()
                } else {
                    other
                        .iter()
                        .map(|(index, hint)| format!("{index}:{hint}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                }
            ));
            for (index, hint) in &other {
                let Some(mat) = global.materials.get(*index) else {
                    report.push(format!(
                        "fx elem Bound `{index}:{hint}` has no global material row"
                    ));
                    continue;
                };
                let sem: Vec<u8> = mat.textures.iter().map(|t| t.semantic).collect();
                let decoded = mat.textures.iter().any(|t| {
                    t.image
                        .and_then(|i| global.images.get(i))
                        .is_some_and(|img| img.decoded.is_some())
                });
                report.push(format!(
                    "fx elem Bound `{index}:{}` techset={} camera_region={} tex={} sem={sem:?} decoded={decoded}",
                    mat.name,
                    mat.technique_set,
                    mat.camera_region,
                    mat.textures.len(),
                ));
            }
        }
    }
    if world.impact_fx.is_none() {
        world.impact_fx = common_impact;
    } else if let Some(common_table) = common_impact {
        report.push(format!(
            "impactfx: map table kept; common_mp table `{}` discarded",
            common_table.name
        ));
    }
    if let Some(ref table) = world.impact_fx {
        report.push(format!(
            "impactfx handoff: `{}` rows={} (fx catalog now {} defs)",
            table.name,
            table.row_count(),
            world.fx.len()
        ));
    } else {
        report.push("impactfx handoff: missing — combat play_oriented will miss cells".into());
    }
    report.push(format!(
        "tracer catalog handoff: {} named ({} bound, {} unresolved) (CG_SpawnTracer)",
        common_tracers.len(),
        common_tracers.bound_count(),
        common_tracers.unresolved_count()
    ));

    let prepared_map = PreparedMap {
        zone: zone_name,
        namespace: map_namespace,
        spawns: dm_spawns,
        facts,
        gaps: PreparedGaps { lines: gap_lines },
    };
    if let Some(corners) = &prepared_map.facts.minimap_corners {
        report.push(format!(
            "compass: minimap_corner pair from MapEnts {:?} {:?}",
            corners.a, corners.b
        ));
    } else {
        report.push("compass gap: minimap_corner missing — no world-to-map frame".into());
    }
    match prepared_map.facts.north_yaw {
        Some(yaw) => report.push(format!("compass: worldspawn northyaw {yaw}")),
        None => {
            report.push("compass gap: worldspawn has no northyaw — map is drawn north-up".into())
        }
    }

    report.extend(localize_report);
    let (directory_ms, opens, inflate_ms) = crate::iwd_read_cost();
    report.push(format!(
        "IWD read cost: central_dir={directory_ms:.0}ms over {opens} opens, inflate={inflate_ms:.0}ms (summed over worker threads, not wall)"
    ));
    let (mip_hit, mip_miss, mip_io_ms) = crate::mip_cache_cost();
    report.push(format!(
        "mip cache: hit={mip_hit} miss={mip_miss} io={mip_io_ms:.0}ms"
    ));
    let (payload_reads, header_reads) = crate::iwd_entry_reads();
    report.push(format!(
        "IWD entry reads: payload={payload_reads} header-only={header_reads} (a header answers whether an image is a cubemap; a payload read is the whole entry inflated)"
    ));
    if let Some(draw) = world.draw.as_ref() {
        let world_mats = draw.batches.iter().filter_map(|batch| {
            let local = batch.material?;
            map_ids.get(local).copied().flatten().or(Some(local))
        });

        let smodel_mats = world.static_model_meshes.iter().flat_map(|mesh| {
            mesh.lod_surfaces.iter().flatten().filter_map(|surface| {
                let local = surface.material?;
                map_ids.get(local).copied().flatten()
            })
        });
        let fpv_mats = fpv_meshes.bound_material_indices();
        let fx_mats = world
            .fx
            .unique_bound_hints()
            .into_iter()
            .map(|(index, _)| index)
            .chain(
                world
                    .fx
                    .unique_decal_mark_hints()
                    .into_iter()
                    .map(|(index, _)| index),
            )
            .chain(
                common_tracers
                    .defs()
                    .filter_map(|def| def.material.bound_index()),
            );
        let mut set = crate::material_images::census_image_working_set(
            &global,
            world_mats,
            smodel_mats,
            fpv_mats,
            fx_mats,
        );
        let (probe_n, probe_bytes) = crate::material_images::cpu_image_census(
            world.reflection_probe_images.iter().flatten(),
        );
        let (lightmap_n, lightmap_bytes) = match &draw.lightmap {
            Ok(pages) => {
                crate::material_images::cpu_image_census(pages.iter().flatten().flat_map(|page| {
                    [
                        page.primary_image.as_ref(),
                        page.secondary_image.as_ref(),
                        Some(&page.ambient_image),
                        Some(&page.directional_image),
                        Some(&page.sun_mask_image),
                    ]
                    .into_iter()
                    .flatten()
                }))
            }
            Err(_) => (0, 0),
        };
        set.probe_n = probe_n;
        set.probe_bytes = probe_bytes;
        set.lightmap_n = lightmap_n;
        set.lightmap_bytes = lightmap_bytes;
        crate::material_images::store_image_working_set(set);
        report.push(format!(
            "image working set: decoded={} ({:.1}MiB) world-batch={} ({:.1}MiB) smodel={} ({:.1}MiB) fpv={} ({:.1}MiB) probe={} ({:.1}MiB) lightmap={} ({:.1}MiB) fx={} ({:.1}MiB); subsets, not a skipped load",
            set.decoded_n,
            set.decoded_bytes as f64 / (1024.0 * 1024.0),
            set.world_n,
            set.world_bytes as f64 / (1024.0 * 1024.0),
            set.smodel_n,
            set.smodel_bytes as f64 / (1024.0 * 1024.0),
            set.fpv_n,
            set.fpv_bytes as f64 / (1024.0 * 1024.0),
            set.probe_n,
            set.probe_bytes as f64 / (1024.0 * 1024.0),
            set.lightmap_n,
            set.lightmap_bytes as f64 / (1024.0 * 1024.0),
            set.fx_n,
            set.fx_bytes as f64 / (1024.0 * 1024.0),
        ));
    }
    let mut fx = std::mem::take(&mut world.fx).publish();
    fx.set_map_namespace(map_namespace.unwrap_or(crate::AssetNamespace::Iw4));
    let xanims = xanims.publish();
    let destructible_death =
        crate::stamp_match_destructible_death(&xanims, &world.map_xmodel_scene_assets);
    for row in &destructible_death {
        report.push(format!(
            "destructible death {}: clip={} husk={}",
            row.kind,
            row.clip.edge_kind(),
            row.husk.edge_kind()
        ));
    }
    let mut prepared = PreparedMatch {
        fx,
        world,
        materials: crate::MatchMaterials {
            population: Arc::new(global),
            map_ids,
            common_profile_id: common.id,
            products_id: NEXT_PRODUCTS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        },
        clip: clip.map(Arc::new),
        weapons: Arc::new(weapons.publish()),
        fpv_meshes: fpv_meshes.publish(),
        bodies: Arc::new(bodies.publish()),
        world_weapons: world_weapons.publish(),
        projectile_meshes: projectile_meshes.publish(),
        xanims,
        destructible_death,
        player_anim_sources,
        tracers: common_tracers.publish(),
        strings,
        weapon_hud: nx1_hud,
        report,
        prepared_map,
        pen_table: common_pen_table,
        pen_table_loaded: common_pen_loaded,
        lochit_table: common_lochit_table,
        xmodel_walk,
        sound,
        common_light_defs,
    };
    bo2_effects.install(&mut prepared);
    (MatchLoadOutcome::Ready(prepared), Some(common))
}

// MW3 and WaW light defs can reference an IWD image without supplying a
// real GfxImage body in the fastfile. Keep those named textures in the
// catalog so the same attenuation decode and binding path can use them.
fn register_light_def_images(
    path: &Path,
    catalog: &mut crate::MaterialDefinitions,
    light_defs: &mut [asset_world::CapturedLightDef],
    namespace: crate::AssetNamespace,
) {
    let missing = light_defs
        .iter_mut()
        .filter_map(|def| {
            let name = crate::AssetRef::bare_name(def.attenuation_image_name.as_deref()?);
            catalog
                .image_index_by_key(def.namespace, name)
                .is_none()
                .then_some(def)
        })
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    let Ok(index) = asset_transport::game_main_for_zone(path)
        .and_then(|main| asset_transport::IwdIndex::open(&main))
    else {
        return;
    };
    for def in missing {
        let Some(name) = def
            .attenuation_image_name
            .as_deref()
            .map(crate::AssetRef::bare_name)
        else {
            continue;
        };
        if catalog.image_index_by_key(namespace, name).is_none() {
            if index.image_candidates(name).is_none() {
                continue;
            }
            catalog.images.push(crate::AuthoredImage {
                namespace,
                name: crate::AssetRef::decode(name),
                map_type: 3,
                semantic: 0,
                category: 0,
                use_srgb_reads: false,
                width: 0,
                height: 0,
                depth: 1,
                level_count: 0,
                format: 0,
                payload: Default::default(),
                decoded: None,
                common_owned: false,
                decoded_variant: None,
                decoded_by: None,
                pending_decode: None,
            });
        }
        def.namespace = namespace;
    }
}

/// Cuts the arms of `body` itself on the bones of `arms`, where no pair of its
/// game suits it; their name.
fn own_arms(
    body: &str,
    arms: &(crate::AssetNamespace, String),
    bodies: &asset_model::BodyMeshCatalog,
    fpv: &mut asset_model::FpvMeshBuild,
    materials: &crate::MaterialCatalog,
) -> Option<String> {
    let name = asset_model::own_arms_name(body)?;
    if fpv.contains(arms.0, &name) {
        return Some(name);
    }
    let entry = bodies.get(body)?;
    let hands = std::sync::Arc::clone(&fpv.get(arms.0, &arms.1)?.skel);
    let (skel, surfaces) = asset_model::arms_from_body(&entry.skel, &hands, &name)?;
    let keys = surfaces.iter().map(|&surface| entry.material_keys.get(surface).cloned().flatten()).collect();
    fpv.insert_keyed(arms.0, skel, keys, materials);
    Some(name)
}

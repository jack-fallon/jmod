use super::*;

static NEXT_COMMON_PROFILE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonKey {
    pub(super) runtime: Option<PathBuf>,
    pub(super) foreign: Option<PathBuf>,
    /// With CoD Online's Zombies content (its guns, animations, sounds).
    pub(super) zombies: bool,
    /// With all of Black Ops 2's Zombies guns.
    pub(super) bo2_zombies: bool,
}

impl CommonKey {
    pub(super) fn for_match(
        zone_ff: Option<&Path>,
        runtime: Option<&Path>,
        report: &mut Vec<String>,
    ) -> Self {
        Self {
            runtime: runtime.map(Path::to_path_buf),
            foreign: resolve_foreign_material_donor(zone_ff, runtime, report)
                .or_else(|| games_root_from_env().ok().and_then(|games| mw3_common(&games, runtime))),
            zombies: zone_ff.is_some_and(asset_transport::codol::is_zombies_map),
            bo2_zombies: zone_ff.is_some_and(crate::sandbox::skins::is_bo2_zombies),
        }
    }

    fn shell(games: &crate::GamesRoot, report: &mut Vec<String>) -> Self {
        let runtime = match find_common_mp_for_envelope(games, fastfile_iw4::ZONE_VERSION_PC) {
            Ok(found) => Some(found.path),
            Err(error) => {
                report.push(format!("CAC iw4: {error}"));
                None
            }
        };
        let foreign = mw3_common(games, runtime.as_deref());
        Self {
            runtime,
            foreign,
            zombies: false,
            bo2_zombies: false,
        }
    }
}

/// MW3's common zone, when it is installed. Every map's set carries it, not
/// only an MW3 map's: a set with and one without could not serve each other's
/// maps, so going between them built everything again.
fn mw3_common(games: &crate::GamesRoot, runtime: Option<&Path>) -> Option<PathBuf> {
    find_common_mp_for_envelope(games, fastfile_iw5::ZONE_VERSION_PC)
        .ok()
        .map(|found| found.path)
        .filter(|path| runtime != Some(path.as_path()))
}

impl std::fmt::Display for CommonKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.runtime {
            Some(path) => write!(f, "{}", path.display())?,
            None => f.write_str("<no runtime common_mp>")?,
        }
        if let Some(foreign) = &self.foreign {
            write!(f, " + {}", foreign.display())?;
        }
        if self.zombies {
            f.write_str(" + zombies")?;
        }
        if self.bo2_zombies {
            f.write_str(" + BO2 zombies")?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct CommonCounts {
    pub(super) startup_count: usize,
    pub(super) t5_mat_count: usize,
    pub(super) t5_reuse_mat: usize,
    pub(super) t5_xanim_n: usize,
    pub(super) foreign_count: usize,
    pub(super) seed_mat: usize,
    pub(super) seed_img: usize,
    pub(super) common_reuse_mat: usize,
    pub(super) common_reuse_img: usize,
}

#[derive(Clone)]
pub(super) struct CommonProducts {
    pub(super) material_seed: MaterialCatalog,
    pub(super) shared_surfaces: asset_model::SharedXModelSurfaces,
    pub(super) scene_models: crate::MapXModelSceneCatalog,
    pub(super) light_defs: Vec<crate::CapturedLightDef>,
    pub(super) pen_table: weapon_iw4::PenetrationDepthTable,
    pub(super) pen_table_loaded: bool,
    pub(super) lochit_table: Option<[f32; weapon_iw4::HITLOC_COUNT]>,
    pub(super) tracers: crate::TracerCatalog,
    pub(super) xmodel_walk: crate::PreparedXModelWalkCensus,
    pub(super) s1_common_bytes: usize,
    pub(super) teamsets: std::collections::HashMap<String, crate::MapTeamSettings>,
    pub(super) film_visions:
        std::collections::BTreeMap<String, Result<crate::FilmVision, crate::FilmVisionParseError>>,
    pub(super) weapons: WeaponBuild,
    pub(super) fpv_meshes: FpvMeshBuild,
    pub(super) world_weapons: WorldWeaponBuild,
    pub(super) projectile_meshes: ProjectileMeshBuild,
    pub(super) xanims: XAnimBuild,
    pub(super) player_anim_sources: crate::PlayerAnimSources,
    pub(super) fx: FxCatalog,
    pub(super) fx_models: crate::FxModelCatalog,
    pub(super) impact_fx: Option<crate::OwnedFxImpactTable>,
    pub(super) t5_xanims: XAnimBuild,
    pub(super) t5_fx: FxCatalog,
    pub(super) iw5_materials: MaterialCatalog,
    /// COD4's weapon-bundle materials, absorbed per match like MW3's.
    pub(super) iw3_materials: MaterialCatalog,
    /// COD4, WaW, MW2 and MW3 campaign weapons' materials, absorbed after
    /// every other catalog so multiplayer's same-named materials win.
    pub(super) sp_extra_materials: MaterialCatalog,
    pub(super) strings: LocalizeCatalog,
    pub(super) nx1_sound: Option<asset_audio::SoundCatalog>,
    pub(super) nx1_hud: crate::MenuCatalog,
    pub(super) counts: CommonCounts,
    pub(super) report: Vec<String>,
    pub(super) localize_report: Vec<String>,
}

pub(super) struct KeptImages {
    pub(super) label: &'static str,
    pub(super) namespace: &'static str,
    pub(super) batch: crate::material_images::DecodedImageBatch,
    pub(super) job: load_jobs::Job,
}

pub struct CommonSet {
    pub(super) id: u64,
    pub(super) key: CommonKey,
    pub(super) products: CommonProducts,
    donor_images: async_lock::OnceCell<Vec<KeptImages>>,
    pub(super) fpv_plan: Option<ImageDemandPlan>,
    pub(super) retained: std::sync::Mutex<crate::material_images::PayloadRetention>,
    pub(super) cac_tables: Vec<(crate::AssetNamespace, crate::CapturedStringTable)>,
    pub(super) prepared_ms: f32,
    pub(super) ready_at: std::time::Instant,
}

impl CommonSet {
    pub(super) async fn donor_images(&self) -> &[KeptImages] {
        self.donor_images.wait().await
    }

    pub(super) fn donor_batches(&self) -> usize {
        self.donor_images.get().map_or(0, Vec::len)
    }

    pub(super) fn retain(&self, batch: &crate::material_images::DecodedImageBatch) -> u64 {
        self.retained
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .keep(batch)
    }

    pub(super) fn retained_bytes(&self) -> u64 {
        self.retained
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .bytes()
    }

    pub(super) fn retained_payloads(&self) -> usize {
        self.retained
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .payloads()
    }
}

struct CommonFlight {
    pub(super) key: CommonKey,
    set: async_lock::OnceCell<Option<Arc<CommonSet>>>,
}

static COMMON: std::sync::Mutex<Option<Arc<CommonFlight>>> = std::sync::Mutex::new(None);

struct FlightGuard(Option<Arc<CommonFlight>>);

impl Drop for FlightGuard {
    fn drop(&mut self) {
        let Some(flight) = self.0.take() else {
            return;
        };
        let mut slot = COMMON.lock().unwrap_or_else(|poison| poison.into_inner());
        if slot
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &flight))
        {
            *slot = None;
        }
        drop(slot);
        let _ = flight.set.set_blocking(None);
    }
}

pub(super) fn landed_common(key: &CommonKey) -> Option<Arc<CommonSet>> {
    let slot = COMMON.lock().unwrap_or_else(|poison| poison.into_inner());
    let flight = slot.as_ref().filter(|flight| flight.key == *key)?;
    flight.set.get().cloned().flatten()
}

pub(super) async fn ensure_common(key: CommonKey) -> (Arc<CommonSet>, &'static str) {
    let (flight, reach) = {
        let mut slot = COMMON.lock().unwrap_or_else(|poison| poison.into_inner());
        match slot.as_ref() {
            Some(flight) if flight.key == key => {
                let reach = if flight.set.get().is_some() {
                    "reused"
                } else {
                    "joined in flight"
                };
                (Arc::clone(flight), reach)
            }
            _ => {
                let flight = Arc::new(CommonFlight {
                    key: key.clone(),
                    set: async_lock::OnceCell::new(),
                });
                if let Some(previous) = slot.replace(Arc::clone(&flight)) {
                    diag::info!(World, "common set: {} replaced by {key}", previous.key);
                }
                let running = Arc::clone(&flight);
                load_pool()
                    .spawn(async move {
                        let mut guard = FlightGuard(Some(running));
                        let set = prepare_common(key).await;
                        if let Some(flight) = guard.0.take() {
                            let _ = flight.set.set(Some(set)).await;
                        }
                    })
                    .detach();
                (flight, "prepared")
            }
        }
    };
    diag::info!(World, "common set: {reach} for {}", flight.key);
    match flight.set.wait().await {
        Some(set) => (Arc::clone(set), reach),
        None => panic!("common set for {} was not prepared", flight.key),
    }
}

pub struct ShellCommon {
    pub weapons: WeaponRegistry,
    pub tables: Vec<(crate::AssetNamespace, crate::CapturedStringTable)>,
    pub strings: LocalizeCatalog,
    pub hud: crate::MenuCatalog,
    pub report: Vec<String>,
}

pub async fn load_shell_common(games: crate::GamesRoot) -> ShellCommon {
    let mut report = Vec::new();
    let key = CommonKey::shell(&games, &mut report);
    let (common, reach) = ensure_common(key).await;
    let weapons = common.products.weapons.clone().publish();
    report.push(format!(
        "CAC: {reach} common set {}; weapons={} (iw4={} iw5={} t5={} t6={}) tables={}",
        common.key,
        weapons.len(),
        weapons.namespace_count(asset_core::AssetNamespace::Iw4),
        weapons.namespace_count(asset_core::AssetNamespace::Iw5),
        weapons.namespace_count(asset_core::AssetNamespace::T5),
        weapons.namespace_count(asset_core::AssetNamespace::T6),
        common.cac_tables.len(),
    ));
    {
        let families = weapons.weapon_families();
        let t6 = |family: &&asset_game::WeaponFamily| {
            family.key.namespace == asset_core::AssetNamespace::T6
        };
        let offered: Vec<_> = families.offered().filter(t6).collect();
        let excluded: Vec<_> = families
            .excluded()
            .iter()
            .filter(|(key, _)| key.starts_with("t6:"))
            .collect();
        report.push(format!(
            "CAC t6 families: {} offered ({} primary, {} secondary, {} lethal, {} tactical); {} excluded: {:?}",
            offered.len(),
            offered.iter().filter(|f| f.slot == asset_game::FamilySlot::Primary).count(),
            offered.iter().filter(|f| f.slot == asset_game::FamilySlot::Secondary).count(),
            offered.iter().filter(|f| f.slot == asset_game::FamilySlot::Lethal).count(),
            offered.iter().filter(|f| f.slot == asset_game::FamilySlot::Tactical).count(),
            excluded.len(),
            excluded,
        ));
    }
    for (namespace, table) in &common.cac_tables {
        report.push(format!(
            "CAC {}: {} rows={}",
            namespace.as_str(),
            table.name,
            table.rows
        ));
    }
    // Attachments the NX1 class menu would grey out, with the reason.
    let mut refused = Vec::new();
    for family in weapons.weapon_families().offered() {
        if family.key.namespace != crate::AssetNamespace::Nx1 {
            continue;
        }
        let bare = crate::WeaponSelection::bare(family.key.clone());
        let Ok(options) = weapons.list_attachment_choices(&bare, crate::LoadoutRules::default())
        else {
            continue;
        };
        for option in options {
            if let Err(refusal) = option.toggle {
                refused.push(format!("{} {}: {refusal}", family.key.base, option.choice.name));
            }
        }
    }
    report.push(format!("CAC nx1 refused attachments: [{}]", refused.join("; ")));
    ShellCommon {
        weapons,
        tables: common.cac_tables.clone(),
        strings: common.products.strings.clone(),
        hud: common.products.nx1_hud.clone(),
        report,
    }
}

async fn prepare_common(key: CommonKey) -> Arc<CommonSet> {
    let started = std::time::Instant::now();
    let progress = LoadProgress::default();
    let pool = load_pool();
    let anchor = key.runtime.clone();

    let startup_walk = {
        let anchor = anchor.clone();
        let progress = progress.clone();
        pool.spawn(async move { walk_startup_material_zones(anchor.as_ref(), &progress).await })
    };

    let mut donor_report = Vec::new();
    let material_donor = key.foreign.clone();
    let weapon_donor = resolve_iw5_weapon_donor(anchor.as_deref(), &mut donor_report);
    let iw5_stats_walk = weapon_donor.clone().map(|donor| {
        let progress = progress.clone();
        pool.spawn(async move { walk_iw5_stats_tables(&donor, &progress) })
    });
    let shared_donor = match (&material_donor, &weapon_donor) {
        (Some(material), Some(weapons)) if material == weapons => Some(material.clone()),
        _ => None,
    };
    let (data_common_walk, mut iw5_weapon_walk) = match shared_donor {
        Some(donor) => {
            let progress = progress.clone();
            let job = load_jobs::open(JobKind::ImageDecode).namespace("iw5");
            (
                ForeignCommonWork::Shared(
                    pool.spawn(async move { walk_shared_iw5_common(&donor, &progress, job) }),
                ),
                None,
            )
        }
        None => {
            let material = material_donor.map(|donor| {
                let progress = progress.clone();
                let job = load_jobs::open(JobKind::ImageDecode).namespace("iw5");
                pool.spawn(async move { walk_foreign_material_common(&donor, &progress, job) })
            });
            let weapons = weapon_donor.map(|donor| {
                let progress = progress.clone();
                let job = load_jobs::open(JobKind::ImageDecode).namespace("iw5");
                pool.spawn(async move { walk_iw5_weapon_bundle(&donor, &progress, job) })
            });
            (ForeignCommonWork::Split(material), weapons)
        }
    };

    let cod4_weapon_walk = {
        let progress = progress.clone();
        pool.spawn(async move { walk_cod4_weapon_bundle(&progress) })
    };
    let waw_weapon_walk = {
        let progress = progress.clone();
        pool.spawn(async move { walk_waw_weapon_bundle(&progress) })
    };
    let codol_weapon_walk = {
        let progress = progress.clone();
        let zombies = key.zombies;
        pool.spawn(async move { walk_codol_weapon_bundle(&progress, zombies) })
    };
    // COD4's campaign guns, WaW's zombies guns and MW3's campaign AK-74u.
    let sp_extra_walks: Vec<_> = [
        crate::AssetNamespace::Iw3,
        crate::AssetNamespace::T4,
        crate::AssetNamespace::Iw5,
    ]
    .into_iter()
    .map(|namespace| {
        let progress = progress.clone();
        pool.spawn(async move { (namespace, walk_sp_extra_weapons(namespace, &progress)) })
    })
    .collect();

    let common_open = {
        let anchor = anchor.clone();
        let progress = progress.clone();
        pool.spawn(async move {
            let Some(path) = anchor else {
                progress.record_skipped_scoped(StageId::CommonAssets, "common_mp");
                return None;
            };
            let stage = progress.begin_scoped(StageId::CommonAssets, "common_mp", None);
            let opened = open_zone_shared(&path);
            finish_zone_open(stage, &opened);
            Some((path, opened))
        })
    };

    let t5_common_prep = {
        let anchor = anchor.clone();
        let progress = progress.clone();
        pool.spawn(async move { t5_weapon_common_prep(anchor.as_deref(), &progress) })
    };
    let t6_weapon_walk = {
        let progress = progress.clone();
        let zombies = key.bo2_zombies;
        pool.spawn(async move { walk_t6_weapon_bundle(zombies, &progress) })
    };
    let localize_walk = {
        let anchor = anchor.clone();
        let progress = progress.clone();
        pool.spawn(async move {
            let mut report = Vec::new();
            let strings = match &anchor {
                Some(path) => {
                    let stage = progress.begin(StageId::Localization, None);
                    let catalog = load_localized_strings_beside(path, &mut report, &stage);
                    stage.done();
                    catalog
                }
                None => {
                    progress.record_skipped(StageId::Localization);
                    report.push(
                        "localize: no runtime common_mp — every on-screen string is a gap".into(),
                    );
                    LocalizeCatalog::default()
                }
            };
            (strings, report)
        })
    };

    let (material_seed, mut common_report, iw4_stats, startup_light_defs) = startup_walk.await;
    let startup_count = material_seed.materials.len();

    let t5_weapon_walk = {
        let progress = progress.clone();
        let job = load_jobs::open(JobKind::ImageDecode).namespace("t5");
        pool.spawn(async move {
            walk_t5_weapon_common(t5_common_prep.await, &progress, material_seed, job)
        })
    };

    let T5WeaponCommon {
        weapons: t5_weapons,
        fpv: t5_fpv,
        world_guns: t5_world_guns,
        mut material_seed,
        xanims: t5_xanims,
        fx: t5_fx,
        projectiles: t5_projectiles,
        teamsets: t5_teamsets,
        images: t5_images,
        stats_tables: t5_stats,
        report: t5_report,
    } = t5_weapon_walk.await;
    // BO1's zombies and campaign guns join BO1's multiplayer ones.
    let (mut t5_weapons, mut t5_fpv, mut t5_world_guns, mut t5_xanims, mut t5_fx, mut t5_projectiles) =
        (t5_weapons, t5_fpv, t5_world_guns, t5_xanims, t5_fx, t5_projectiles);
    let extra = {
        let progress = progress.clone();
        pool.spawn(async move {
            walk_t5_extra_weapon_zones(&progress, material_seed, || {
                load_jobs::open(JobKind::ImageDecode).namespace("t5")
            })
        })
        .await
    };
    let T5ExtraWeapons {
        weapons: extra_weapons,
        fpv: extra_fpv,
        world_guns: extra_world,
        material_seed: extra_seed,
        xanims: extra_xanims,
        fx: extra_fx,
        projectiles: extra_projectiles,
        images: t5_extra_images,
        report: extra_report,
    } = extra;
    let mut material_seed = extra_seed;
    t5_weapons.absorb_new(extra_weapons);
    t5_fpv.absorb(extra_fpv);
    t5_world_guns.absorb(extra_world);
    t5_xanims.absorb(extra_xanims);
    t5_fx.absorb_missing(extra_fx);
    t5_projectiles.absorb(extra_projectiles);
    common_report.extend(extra_report);
    let t5_ids = t5_weapons.len();
    let t5_fpv_n = t5_fpv.len();
    let t5_xanim_n = t5_xanims.len();
    let t5_reuse_mat = material_seed.link_reused_materials;
    let t5_mat_count = material_seed
        .materials
        .len()
        .saturating_sub(startup_count)
        .saturating_add(t5_reuse_mat);
    common_report.extend(t5_report);
    let (foreign_materials, mut foreign_report, shared_bundle, foreign_images) =
        match data_common_walk {
            ForeignCommonWork::Shared(task) => {
                let (materials, bundle, images, report) = task.await;
                (materials, report, Some(bundle), images)
            }
            ForeignCommonWork::Split(Some(task)) => {
                let (materials, images, report) = task.await;
                (materials, report, None, images)
            }
            ForeignCommonWork::Split(None) => (MaterialCatalog::default(), Vec::new(), None, None),
        };

    common_report.append(&mut donor_report);
    common_report.append(&mut foreign_report);

    let foreign_count = foreign_materials.materials.len();
    material_seed.absorb_asset_population(foreign_materials);

    let mut shared_surfaces = asset_model::SharedXModelSurfaces::default();
    let mut common_scene_models = crate::MapXModelSceneCatalog::default();
    let mut common_light_defs = startup_light_defs;
    let mut common_pen_table = weapon_iw4::PenetrationDepthTable::empty();
    let mut common_pen_loaded = false;
    let mut common_lochit_table = None;

    let mut common_tracers = crate::TracerCatalog::default();
    let mut xmodel_walk = crate::PreparedXModelWalkCensus::default();
    let mut s1_common_bytes = 0;
    let mut teamsets = t5_teamsets;
    let mut common_film_visions = std::collections::BTreeMap::new();
    let mut fpv_plan = None;
    let mut iw4_census_stats = Vec::new();

    let common_opened = common_open.await;

    let (
        mut weapons,
        mut fpv_meshes,
        mut world_weapons,
        mut projectile_meshes,
        mut xanims,
        mut player_anim_sources,
        mut common_fx,
        mut common_fx_models,
        common_impact,
        mut material_seed,
        mut common_walk_report,
    ) = match common_opened {
        Some((path, Ok(image))) => {
            let mut census =
                lane(image.game).load_common_mp(&path, &image, &progress, true, material_seed);
            fpv_plan = census.pending_images.take().filter(|plan| !plan.is_empty());
            shared_surfaces = census.shared_surfaces;
            common_scene_models = census.scene_models;
            common_light_defs.extend(census.light_defs);
            common_pen_table = census.pen_table;
            common_pen_loaded = census.pen_table_loaded;
            common_lochit_table = census.lochit_table;
            common_tracers = census.tracers;
            xmodel_walk = census.xmodel_walk;
            s1_common_bytes = census.s1_common_bytes;
            teamsets.extend(census.teamsets);
            common_film_visions = census.film_visions;
            iw4_census_stats = census.cac_tables;
            (
                census.weapons,
                census.fpv,
                census.world_weapons,
                census.projectile_meshes,
                census.xanims,
                census.player_anim_sources,
                census.fx,
                census.fx_models,
                census.impact_fx,
                census.material_population,
                census.report,
            )
        }
        Some((_, Err(error))) => (
            crate::WeaponBuild::default(),
            FpvMeshBuild::default(),
            WorldWeaponBuild::default(),
            ProjectileMeshBuild::default(),
            XAnimBuild::default(),
            crate::PlayerAnimSources::default(),
            crate::FxCatalog::default(),
            crate::FxModelCatalog::default(),
            None,
            material_seed,
            vec![format!("common_mp models: open zone: {error}")],
        ),
        None => (
            crate::WeaponBuild::default(),
            FpvMeshBuild::default(),
            WorldWeaponBuild::default(),
            ProjectileMeshBuild::default(),
            XAnimBuild::default(),
            crate::PlayerAnimSources::default(),
            crate::FxCatalog::default(),
            crate::FxModelCatalog::default(),
            None,
            material_seed,
            Vec::new(),
        ),
    };
    common_report.append(&mut common_walk_report);
    weapons.apply_stats_tables(&iw4_stats);

    let common_reuse_mat = material_seed.link_reused_materials;
    let common_reuse_img = material_seed.link_reused_images;
    let seed_mat = material_seed.materials.len();
    let seed_img = material_seed.images.len();

    player_anim_sources.compile();
    common_report.push(player_anim_sources.compile_report_line());
    common_report.push(player_anim_sources.parse_report_line());

    let (bundle, bundle_images, mut iw5_report) = match (iw5_weapon_walk.take(), shared_bundle) {
        (Some(task), _) => task.await,
        (None, Some(bundle)) => (bundle, None, Vec::new()),
        (None, None) => (Iw5WeaponBundle::default(), None, Vec::new()),
    };
    let Iw5WeaponBundle {
        projectiles: iw5_projectiles,
        weapons: mut iw5_weapons,
        fpv: iw5_fpv,
        world_guns: iw5_world_guns,
        xanims: iw5_xanims,
        materials: mut iw5_materials,
        stats_tables: iw5_census_stats,
    } = bundle;
    let iw5_stats = match iw5_stats_walk {
        Some(task) => {
            let (tables, report) = task.await;
            common_report.extend(report);
            tables
        }
        None => Vec::new(),
    };
    iw5_weapons.apply_stats_tables(&iw5_stats);
    let iw4_weapon_n = weapons.len();
    let fpv_common_n = fpv_meshes.len();
    let absorbed = iw5_weapons.len();
    weapons.absorb(iw5_weapons);
    let iw5_fpv_added = fpv_meshes.absorb(iw5_fpv);
    let world_gun_common_n = world_weapons.len();
    let iw5_world_added = world_weapons.absorb(iw5_world_guns);
    let xanim_before_iw5 = xanims.len();
    let iw5_xanim_added = xanims.absorb(iw5_xanims);
    projectile_meshes.absorb(iw5_projectiles);
    let iw5_mat_n = iw5_materials.materials.len();
    common_report.append(&mut iw5_report);
    common_report.push(format!(
        "iw5 weapon bundle: donor={} absorbed={absorbed} catalog {iw4_weapon_n}→{} fpv {fpv_common_n}→{} (+{iw5_fpv_added} iw5 keys) world guns {world_gun_common_n}→{} (+{iw5_world_added} iw5 keys) xanims {xanim_before_iw5}→{} (+{iw5_xanim_added} iw5 keys) materials={iw5_mat_n} (absorbed after IW4 pool)",
        absorbed,
        weapons.len(),
        fpv_meshes.len(),
        world_weapons.len(),
        xanims.len(),
    ));
    match weapons.resolve_index("iw5_msr") {
        Ok(Some(id)) => {
            let facts = weapons.facts_of(id);
            common_report.push(format!(
                "iw5_msr: id={id} gun={} world={} fire={:?} clip={:?} class={:?} type={:?} ftype={:?} bolt={:?} raise={:?} start={:?} dmg={:?} overlay={:?} overlay_img={:?} ov_w={:?} ov_h={:?}",
                weapons.gun_xmodel_of(id).unwrap_or("<none>"),
                weapons.world_model_of(id).unwrap_or("<none>"),
                facts.map(|f| f.fire_time_ms),
                facts.map(|f| f.clip_size),
                facts.map(|f| f.weap_class),
                facts.map(|f| f.weap_type),
                facts.map(|f| f.fire_type),
                facts.map(|f| f.bolt_action),
                facts.map(|f| f.raise_time_ms),
                facts.map(|f| f.start_ammo),
                facts.map(|f| f.damage),
                weapons.overlay_material_of(id),
                weapons.overlay_image_of(id),
                facts.map(|f| f.ads_overlay_width),
                facts.map(|f| f.ads_overlay_height),
            ));
        }
        Ok(None) | Err(_) => common_report.push("iw5_msr: not in merged catalog".into()),
    }

    let mut t5_weapons = t5_weapons;
    let (t5_code_stats, t5_census_stats) = t5_stats;
    t5_weapons.apply_stats_tables(&t5_code_stats);
    let t5_absorbed = t5_weapons.len();
    weapons.absorb(t5_weapons);
    projectile_meshes.absorb(t5_projectiles);
    let t5_fpv_added = fpv_meshes.absorb(t5_fpv);
    let t5_world_added = world_weapons.absorb(t5_world_guns);
    let cod4 = cod4_weapon_walk.await;
    common_report.extend(cod4.report);
    let cod4_weapon_n = cod4.weapons.len();
    weapons.absorb(cod4.weapons);
    let cod4_fpv_added = fpv_meshes.absorb(cod4.fpv);
    let cod4_world_added = world_weapons.absorb(cod4.world_weapons);
    let cod4_xanim_added = xanims.absorb(cod4.xanims);
    let mut iw3_materials = cod4.material_population;
    let cod4_fx_n = cod4.fx.len();
    common_fx.absorb_missing(cod4.fx);
    let cod4_fx_models = common_fx_models.absorb(cod4.fx_models);
    common_report.push(format!(
        "cod4 fx absorb: {cod4_fx_n} effects, {cod4_fx_models} models"
    ));
    common_report.push(format!(
        "cod4 weapon absorb: weapons={cod4_weapon_n} fpv=+{cod4_fpv_added} world_guns=+{cod4_world_added} xanims=+{cod4_xanim_added} materials={}; registry now {} (iw3={})",
        iw3_materials.materials.len(),
        weapons.len(),
        weapons.namespace_count(crate::AssetNamespace::Iw3)
    ));
    let waw = waw_weapon_walk.await;
    common_report.extend(waw.report);
    let waw_weapon_n = waw.weapons.len();
    weapons.absorb(waw.weapons);
    let waw_fpv_added = fpv_meshes.absorb(waw.fpv);
    let waw_world_added = world_weapons.absorb(waw.world_weapons);
    let waw_xanim_added = xanims.absorb(waw.xanims);
    common_fx.absorb_missing(waw.fx);
    common_fx_models.absorb(waw.fx_models);
    let waw_material_n = waw.material_population.materials.len();
    iw3_materials.absorb_asset_population(waw.material_population);
    common_report.push(format!(
        "waw weapon absorb: weapons={waw_weapon_n} fpv=+{waw_fpv_added} world_guns=+{waw_world_added} xanims=+{waw_xanim_added} materials={waw_material_n}; registry now {} (t4={})",
        weapons.len(),
        weapons.namespace_count(crate::AssetNamespace::T4)
    ));
    common_report.push(format!(
        "t5 weapon absorb: donor={t5_ids} unique={t5_absorbed} fpv=+{t5_fpv_added}/{t5_fpv_n} world_guns=+{t5_world_added}; registry now {} (t5={})",
        weapons.len(),
        weapons.namespace_count(crate::AssetNamespace::T5)
    ));
    let mut sp_extra_materials = MaterialCatalog::default();
    let mut sp_extra_images = Vec::new();
    let mut codol_tables = Vec::new();
    for (codol, codol_images) in codol_weapon_walk.await {
        common_report.extend(codol.report);
        let codol_weapon_n = codol.weapons.len();
        // The Zombies zone brings copies of some multiplayer weapons.
        weapons.absorb_new(codol.weapons);
        // CoD Online's gun part tables, for its guns' parts and attachments.
        codol_tables.extend(codol.cac_tables);
        let codol_fpv_added = fpv_meshes.absorb(codol.fpv);
        let codol_world_added = world_weapons.absorb(codol.world_weapons);
        projectile_meshes.absorb(codol.projectile_meshes);
        let codol_xanim_added = xanims.absorb(codol.xanims);
        common_fx.absorb_missing(codol.fx);
        common_fx_models.absorb(codol.fx_models);
        let codol_material_n = codol.material_population.materials.len();
        sp_extra_materials.absorb_asset_population(codol.material_population);
        common_report.push(format!(
            "codol weapon absorb: weapons={codol_weapon_n} fpv=+{codol_fpv_added} world_guns=+{codol_world_added} xanims=+{codol_xanim_added} materials={codol_material_n}; registry now {} (codol={})",
            weapons.len(),
            weapons.namespace_count(crate::AssetNamespace::Codol)
        ));
        sp_extra_images.extend(codol_images.map(|pending| ("codol", pending)));
    }
    for task in sp_extra_walks {
        let (namespace, extra) = task.await;
        let T5ExtraWeapons {
            weapons: extra_weapons,
            fpv: extra_fpv,
            world_guns: extra_world,
            material_seed: extra_materials,
            xanims: extra_xanims,
            fx: extra_fx,
            projectiles: extra_projectiles,
            images,
            report,
        } = extra;
        common_report.extend(report);
        let n = extra_weapons.len();
        weapons.absorb(extra_weapons);
        let fpv = fpv_meshes.absorb(extra_fpv);
        let world = world_weapons.absorb(extra_world);
        let anims = xanims.absorb(extra_xanims);
        common_fx.absorb_missing(extra_fx);
        projectile_meshes.absorb(extra_projectiles);
        sp_extra_materials.absorb_asset_population(extra_materials);
        sp_extra_images.extend(images.into_iter().map(|pending| (namespace.as_str(), pending)));
        common_report.push(format!(
            "{} sp extra absorb: weapons={n} fpv=+{fpv} world_guns=+{world} xanims=+{anims}",
            namespace.as_str()
        ));
    }
    let (t6_weapons, mut t6_content, t6_tables, t6_report) = t6_weapon_walk.await;
    common_report.extend(t6_report);
    let t6_captured = t6_weapons.len();
    weapons.absorb(t6_weapons);
    let flashes = weapons.match_flashbangs_to_mw2();
    common_report.push(format!("flashbangs matched to MW2's: {flashes}"));
    let (balanced, pap_matched) = weapons.balance_t5_extras();
    common_report.push(format!("BO1 campaign/zombies guns balanced: {balanced}, Pack-a-Punch matched to base: {pap_matched}"));
    let (balanced, pap_matched) = weapons.balance_sp_extras();
    common_report.push(format!("COD4/WaW/MW2/MW3 campaign/zombies guns balanced: {balanced}, WaW Pack-a-Punch matched to base: {pap_matched}"));
    let filled = weapons.fill_missing_reticles();
    common_report.push(format!("guns given MW2's crosshair for want of their own: {filled}"));
    let rays = weapons.match_ray_guns_to_waw();
    common_report.push(format!("Ray Guns matched to WaW's: {rays}"));
    let widened = weapons.widen_tight_sp_spread();
    common_report.push(format!("campaign/zombies guns given a multiplayer hip cone: {widened}"));
    let t6_sound_names = t6_content
        .as_ref()
        .map_or_else(std::collections::BTreeSet::new, |content| {
            content.sound_names.clone()
        });
    let t6_hands = t6_content
        .as_ref()
        .and_then(|content| content.hands.clone());
    let t6_melee = t6_content.as_ref().and_then(|content| content.melee.clone());
    // T6 clips carry a prefix IW4 names do not; one that still meets a taken
    // name is left out, and its slot stays empty rather than play IW4's.
    let mut t6_anim_names = std::collections::BTreeSet::new();
    if let Some(content) = &mut t6_content {
        let (added, kept) = xanims.absorb_vacant(std::mem::take(&mut content.xanims));
        common_report.push(format!(
            "t6 xanims absorbed: +{}, {kept} names already taken",
            added.len()
        ));
        t6_anim_names.extend(added);
    }
    if let Some(content) = t6_content {
        common_report.push(bind_t6_content(
            content,
            &weapons,
            &mut material_seed,
            &mut fpv_meshes,
            &mut world_weapons,
        ));
    }
    let t5_knife = weapons.borrow_t5_knife_melee();
    common_report.push(format!(
        "t5 knife melee: {} rows hit as hard as knife_mp, {} borrow its knife and swings",
        t5_knife.harder, t5_knife.borrowed
    ));
    let t6_dressed = weapons.dress_t6_stand_ins(
        |name| {
            fpv_meshes
                .get(asset_core::AssetNamespace::Iw4, name)
                .is_some()
        },
        |name| {
            world_weapons
                .get(asset_core::AssetNamespace::Iw4, name)
                .is_some()
        },
        |name| t6_sound_names.contains(name),
        |name| t6_anim_names.contains(name),
        t6_hands
            .as_deref()
            .filter(|name| fpv_meshes.get(asset_core::AssetNamespace::Iw4, name).is_some()),
        t6_melee.as_ref(),
    );
    // Thrown and planted T6 models were bound as world guns; the missile
    // renderer looks them up among the projectile meshes.
    let mut t6_projectiles = 0usize;
    for id in 1..weapons.len() as u32 {
        if weapons.identity_namespace_of(id) != Some(asset_core::AssetNamespace::T6) {
            continue;
        }
        let Some(name) = weapons.projectile_model_of(id) else {
            continue;
        };
        if !projectile_meshes.contains(asset_core::AssetNamespace::Iw4, name)
            && let Some(gun) = world_weapons.get(asset_core::AssetNamespace::Iw4, name)
        {
            projectile_meshes.absorb_world_weapon(gun);
            t6_projectiles += 1;
        }
    }
    for &name in crate::STREAK_MODELS {
        if let Some(model) = world_weapons.get(asset_core::AssetNamespace::Iw4, name) {
            projectile_meshes.absorb_world_weapon(model);
        }
    }
    common_report.push(format!(
        "t6 weapon absorb: captured={t6_captured} dressed={} own_view={} own_anims={} (hands {t6_hands:?}) dual_wield={} borrowed_melee={} own_world={} own_projectile={} (+{t6_projectiles} projectile meshes) own_sounds={} missing_stand_ins={:?}; registry now {} (t6={})",
        t6_dressed.dressed,
        t6_dressed.own_view,
        t6_dressed.own_anims,
        t6_dressed.dual_wield,
        t6_dressed.borrowed_melee,
        t6_dressed.own_world,
        t6_dressed.own_projectile,
        t6_dressed.own_sounds,
        t6_dressed.missing,
        weapons.len(),
        weapons.namespace_count(asset_core::AssetNamespace::T6)
    ));
    common_report.push(format!(
        "FPV generation: common={fpv_common_n} iw5_keys={iw5_fpv_added} t5={t5_fpv_n} t5_keys={t5_fpv_added} collide={} merged={}",
        fpv_meshes.collide_name_count(),
        fpv_meshes.len()
    ));

    let mut nx1_sound = None;
    let mut nx1_strings = None;
    let mut nx1_hud = crate::MenuCatalog::default();
    let nx1_weapons = if diag::edition::loads_nx1_guns() {
        crate::nx1_map::weapons::load(&material_seed, &common_fx)
    } else {
        Ok(None)
    };
    let nx1_table = match nx1_weapons {
        Ok(Some(bundle)) => {
            material_seed = bundle.materials;
            weapons.absorb(bundle.weapons);
            fpv_meshes.absorb(bundle.fpv);
            world_weapons.absorb(bundle.world);
            projectile_meshes.absorb(bundle.projectiles);
            weapons.stamp_projectile_model_edges_in(
                &projectile_meshes,
                asset_core::ZoneOwner::intern("nx1_weapon"),
                crate::AssetNamespace::Nx1,
            );
            xanims.absorb(bundle.xanims);
            nx1_sound = Some(bundle.sound);
            nx1_strings = Some(bundle.strings);
            nx1_hud = bundle.hud;
            common_fx.absorb(bundle.fx);
            common_tracers.set_capture_zone(asset_core::ZoneOwner::intern("nx1_weapon"));
            for tracer in bundle.tracers {
                common_tracers.insert_owned(tracer);
            }
            common_report.push(bundle.report);
            Some(bundle.table)
        }
        Ok(None) => None,
        Err(error) => {
            diag::warn!(World, "NX1 weapon load refused: {error}");
            common_report.push(format!("NX1 weapon load refused: {error}"));
            None
        }
    };
    let cac_tables: Vec<(crate::AssetNamespace, crate::CapturedStringTable)> = [
        (crate::AssetNamespace::Iw4, iw4_stats, iw4_census_stats),
        (crate::AssetNamespace::Iw5, iw5_stats, iw5_census_stats),
        (crate::AssetNamespace::T5, t5_code_stats, t5_census_stats),
        (crate::AssetNamespace::T6, t6_tables, Vec::new()),
    ]
    .into_iter()
    .flat_map(|(namespace, code, common)| {
        code.into_iter()
            .chain(common)
            .map(move |table| (namespace, table))
    })
    .chain(
        nx1_table
            .into_iter()
            .flatten()
            .map(|table| (crate::AssetNamespace::Nx1, table)),
    )
    .chain(
        codol_tables
            .into_iter()
            .map(|table| (crate::AssetNamespace::Codol, table)),
    )
    .collect();

    weapons.set_family_tables(cac_tables.clone());
    let iw5_prepared = weapons.prepare_iw5_configurations();
    let t6_prepared = weapons.prepare_t6_configurations();
    let codol_prepared = weapons.prepare_codol_configurations(
        |name| fpv_meshes.contains(crate::AssetNamespace::Codol, name),
        |name| world_weapons.contains(crate::AssetNamespace::Codol, name),
    );
    if codol_prepared.dressed + codol_prepared.prepared > 0 {
        common_report.push(format!(
            "CoD Online parts: {} part-built guns dressed ({} moved off one-piece models), {} configurations, {} parts without a model; attachment records: {} changes applied, {} left out; {} under-barrel weapons ({} not loaded)",
            codol_prepared.dressed,
            codol_prepared.rebuilt,
            codol_prepared.prepared,
            codol_prepared.missing,
            codol_prepared.effects_applied,
            codol_prepared.effects_skipped,
            codol_prepared.alternates,
            codol_prepared.alternates_missing
        ));
        common_report.push(format!(
            "CoD Online parts without a world model: {}: {}; record changes left out: {}",
            codol_prepared.world_missing.len(),
            codol_prepared
                .world_missing
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            codol_prepared
                .skipped_fields
                .iter()
                .map(|((field, value), n)| format!("{field:#x} {value} x{n}"))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    common_report.push(format!(
        "T6 configurations: prepared={} refused={}",
        t6_prepared.prepared, t6_prepared.refused
    ));
    let pap = apply_pap_camo(&mut weapons, &mut fpv_meshes, &mut world_weapons, &mut material_seed);
    common_report.push(format!("pack-a-punch camo: {pap}"));
    if diag::edition::loads_codol_guns() {
        let codol = crate::AssetNamespace::Codol;
        // A gold gun's colour map is near black: all its gold is in the
        // specular map, which shows too faintly on its own, so that map
        // doubles as the colour.
        for material in &mut sp_extra_materials.materials {
            if material.namespace != codol || !material.name.as_str().ends_with("_gld") {
                continue;
            }
            let shine = material
                .textures
                .iter()
                .find(|t| t.semantic == asset_material::TS_SPECULAR_MAP)
                .and_then(|t| t.image);
            if shine.is_some() {
                for texture in &mut material.textures {
                    if texture.semantic == asset_material::TS_COLOR_MAP {
                        texture.image = shine;
                    }
                }
            }
        }
        common_report.push(crate::gun_camos::name_camos(codol, &mut weapons, &fpv_meshes, &sp_extra_materials));
    }
    if !diag::edition::is_cod_online() && !diag::edition::is_future_warfare() {
        use crate::AssetNamespace as N;
        common_report.push(crate::gun_camos::copy_bo1_camos(&mut material_seed));
        for (namespace, catalog) in [
            (N::Iw3, &iw3_materials),
            (N::Iw5, &iw5_materials),
            (N::T5, &material_seed),
            (N::T6, &material_seed),
        ] {
            common_report.push(crate::gun_camos::name_camos(namespace, &mut weapons, &fpv_meshes, catalog));
        }
    }
    weapons.resolve_fpv_mesh_edges(&fpv_meshes);
    weapons.resolve_fpv_hands(&fpv_meshes, &crate::BodyMeshCatalog::default());
    weapons.resolve_world_model_edges(&world_weapons);
    common_report.push(crate::cross_camos::share_camos(
        &mut weapons,
        &fpv_meshes,
        &world_weapons,
        crate::cross_camos::Catalogs {
            shared: &mut material_seed,
            iw3: &mut iw3_materials,
            iw5: &mut iw5_materials,
            codol: &mut sp_extra_materials,
        },
    ));

    common_report.push(format!(
        "IW5 configurations: prepared={} refused={} {:?}",
        iw5_prepared.prepared,
        iw5_prepared.refused.len(),
        iw5_prepared
            .refused
            .iter()
            .map(|selection| format!(
                "{} [{}]",
                selection
                    .family
                    .as_ref()
                    .map(|key| key.to_string())
                    .unwrap_or_default(),
                selection.attachments.join(" ")
            ))
            .collect::<Vec<_>>()
    ));
    let (mut strings, localize_report) = localize_walk.await;
    if let Some(nx1_strings) = nx1_strings {
        strings.absorb_in_namespace(crate::AssetNamespace::Nx1, nx1_strings);
    }
    common_report.extend(progress.timing_report());
    let prepared_ms = started.elapsed().as_secs_f32() * 1000.0;
    diag::info!(
        World,
        "common set: {key} prepared in {prepared_ms:.0}ms; donor images still decoding"
    );

    // The common walk captures a skeleton for every XModel it meets (over 750,
    // about 1 GB); effects draw only the ones an FX names. The cached set
    // keeps just those; each match still prunes again to its own effects.
    {
        let mut hints = common_fx.model_hints();
        hints.extend(t5_fx.model_hints());
        let walked = common_fx_models.len();
        common_fx_models.keep_referenced(&hints);
        common_report.push(format!(
            "common fx models: kept {} of {walked} (named by an effect)",
            common_fx_models.len()
        ));
    }
    let mut material_seed = material_seed;
    material_seed.mark_images_common_owned();
    let mut iw5_materials = iw5_materials;
    iw5_materials.mark_images_common_owned();
    let mut iw3_materials = iw3_materials;
    iw3_materials.mark_images_common_owned();
    sp_extra_materials.mark_images_common_owned();
    let set = Arc::new(CommonSet {
        id: NEXT_COMMON_PROFILE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        key,
        products: CommonProducts {
            material_seed,
            shared_surfaces,
            scene_models: common_scene_models,
            light_defs: common_light_defs,
            pen_table: common_pen_table,
            pen_table_loaded: common_pen_loaded,
            lochit_table: common_lochit_table,
            tracers: common_tracers,
            xmodel_walk,
            s1_common_bytes,
            teamsets,
            film_visions: common_film_visions,
            weapons,
            fpv_meshes,
            world_weapons,
            projectile_meshes,
            xanims,
            player_anim_sources,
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
            counts: CommonCounts {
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
            report: common_report,
            localize_report,
        },
        donor_images: async_lock::OnceCell::new(),
        fpv_plan,
        retained: std::sync::Mutex::new(Default::default()),
        cac_tables,
        prepared_ms,
        ready_at: std::time::Instant::now(),
    });

    let keeping = Arc::clone(&set);
    load_pool()
        .spawn(async move {
            let mut kept = Vec::new();
            let mut batches = vec![
                ("t5", t5_images),
                ("iw5", foreign_images),
                ("iw5", bundle_images),
            ];
            batches.extend(t5_extra_images.into_iter().map(|pending| ("t5", Some(pending))));
            batches.extend(sp_extra_images.into_iter().map(|(namespace, pending)| (namespace, Some(pending))));
            for (namespace, pending) in batches {
                let Some(pending) = pending else {
                    continue;
                };
                let job = pending.job;
                let (label, batch) = pending.join().await;
                let batch = batch.into_kept();
                keeping.retain(&batch);
                kept.push(KeptImages {
                    label,
                    namespace,
                    batch,
                    job,
                });
            }
            diag::info!(
                World,
                "common set: {} donor image batches kept, {} payloads ({:.1}MiB)",
                kept.len(),
                keeping.retained_payloads(),
                keeping.retained_bytes() as f64 / (1024.0 * 1024.0),
            );
            let _ = keeping.donor_images.set(kept).await;
        })
        .detach();
    set
}

fn walk_iw5_stats_tables(
    donor: &Path,
    progress: &LoadProgress,
) -> (Vec<crate::CapturedStringTable>, Vec<String>) {
    let found = match find_zone_for_tree(donor, "code_post_gfx_mp") {
        Ok(found) => found,
        Err(error) => {
            return (
                Vec::new(),
                vec![format!("CAC iw5 code_post_gfx_mp: {error}")],
            );
        }
    };
    let population = walk_population_file(&found.path, progress, MaterialCatalog::default());
    let line = format!(
        "CAC iw5: {} tables={}",
        found.path.display(),
        population.cac_tables.len()
    );
    (population.cac_tables, vec![line])
}

/// BO1 paints Pack-a-Punched guns with its camo through each gun material's
/// camo slot, which the MW2 techniques BO1 materials draw with never read.
/// Each upgraded gun gets copies of its view and world models whose camo-able
/// materials (those with the slot) take the PaP colour and specular maps.
fn apply_pap_camo(
    weapons: &mut crate::WeaponBuild,
    fpv: &mut asset_model::FpvMeshBuild,
    world: &mut asset_model::WorldWeaponBuild,
    materials: &mut asset_material::MaterialCatalog,
) -> String {
    use asset_core::{AssetNamespace, AssetRef, MaterialKey};
    const COLOR_MAP: u32 = 0xa0ab_1041;
    const SPECULAR_MAP: u32 = 0x34ec_ccb3;
    const CAMO_MAP: u32 = 0xbdba_9390;
    let t5 = AssetNamespace::T5;
    let (Some(colour), spec) = (
        materials.image_index_by_key(t5, "camo_packapunch_c"),
        materials.image_index_by_key(t5, "camo_packapunch_spec"),
    ) else {
        return "no camo_packapunch_c loaded".into();
    };
    let mut models: Vec<(Option<String>, Option<String>)> = Vec::new();
    weapons.retarget_t5_upgraded_models(&mut |view, world| {
        models.push((view.map(str::to_owned), world.map(str::to_owned)));
        (None, None)
    });
    // Every material key the upgraded guns' models use.
    let mut keys: Vec<MaterialKey> = Vec::new();
    for (view, world_model) in &models {
        if let Some(entry) = view.as_deref().and_then(|v| fpv.get(t5, v)) {
            keys.extend(entry.material_keys.iter().flatten().cloned());
        }
        if let Some(entry) = world_model.as_deref().and_then(|w| world.get(t5, w)) {
            keys.extend(entry.material_keys.iter().flatten().cloned());
        }
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    keys.dedup();
    let mut camo: std::collections::HashMap<String, MaterialKey> = std::collections::HashMap::new();
    for key in keys {
        let Some(index) = materials.material_index_by_key(&key) else { continue };
        let source = &materials.materials[index.order()];
        if !source.textures.iter().any(|t| t.name_hash == CAMO_MAP) {
            continue;
        }
        let mut copy = source.clone();
        let name = format!("{}_pap", source.name.as_str());
        copy.name = AssetRef::Real(name.clone());
        for texture in &mut copy.textures {
            // BO1's PaP colour map is near black: its look is all in the
            // glossy pattern of the specular map, which MW2's techniques
            // show too faintly; the pattern doubles as the colour.
            if texture.name_hash == COLOR_MAP {
                texture.image = Some(spec.unwrap_or(colour));
            } else if texture.name_hash == SPECULAR_MAP && spec.is_some() {
                texture.image = spec;
            }
        }
        materials.materials.push(copy);
        camo.insert(key.name.clone(), MaterialKey { namespace: t5, name });
    }
    let mut remap = |key: &MaterialKey| (key.namespace == t5).then(|| camo.get(&key.name).cloned()).flatten();
    let mut guns = 0;
    let mut iter = models.into_iter();
    weapons.retarget_t5_upgraded_models(&mut |_, _| {
        let Some((view, world_model)) = iter.next() else { return (None, None) };
        let view = view.and_then(|v| {
            let name = format!("{v}_pap");
            fpv.insert_variant(t5, &v, &name, &mut remap, materials).then_some(name)
        });
        let world_model = world_model.and_then(|w| {
            let name = format!("{w}_pap");
            world.insert_variant(t5, &w, &name, &mut remap, materials).then_some(name)
        });
        guns += usize::from(view.is_some() || world_model.is_some());
        (view, world_model)
    });
    format!("{} camo materials, {guns} guns", camo.len())
}

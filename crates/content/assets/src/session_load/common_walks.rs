use super::*;

#[derive(Clone, Debug, Default)]
pub struct MatchMaterialSeed {
    pub catalog: MaterialCatalog,
}

pub fn load_match_material_seed(
    progress: &LoadProgress,
) -> Result<(MatchMaterialSeed, Vec<String>), String> {
    let root = games_root_from_env()?;
    let runtime = find_zone_file_version(&root, "common_mp", fastfile_iw4::ZONE_VERSION_PC)?;

    let (catalog, mut report, _, _) = bevy::tasks::futures_lite::future::block_on(
        walk_startup_material_zones(Some(&runtime.path), progress),
    );
    let catalog =
        walk_t5_leftover_materials(Some(runtime.path.as_path()), progress, catalog, &mut report);
    let (catalog, common_report) = walk_material_file(&runtime.path, progress, catalog);
    report.extend(common_report);
    report.push(format!(
        "match material seed: materials={} techsets={} shaders={} decls={} decoded={}",
        catalog.materials.len(),
        catalog.technique_set_facts().len(),
        catalog.shaders.len(),
        catalog.vertex_decls.len(),
        catalog.image_memory().decoded_images,
    ));
    Ok((MatchMaterialSeed { catalog }, report))
}

pub fn apply_match_material_map(
    seed: &MatchMaterialSeed,
    zone_ff: &Path,
    progress: &LoadProgress,
) -> (MaterialCatalog, Vec<String>) {
    let mut report = Vec::new();
    let runtime = games_root_from_env()
        .ok()
        .and_then(|root| find_runtime_common_mp(&root, zone_ff).ok());
    let (foreign, foreign_report) = walk_foreign_material_population(
        Some(zone_ff),
        runtime.as_ref().map(|found| found.path.as_path()),
        progress,
    );
    report.extend(foreign_report);
    let mut catalog = seed.catalog.clone();
    catalog.absorb_asset_population(foreign);

    let common_techsets = catalog.technique_set_facts().to_vec();
    let (mut catalog, map_report) = walk_material_file(zone_ff, progress, catalog);
    report.extend(map_report);
    let absorbed = catalog.absorb_technique_set_tables(&common_techsets);
    let promoted = catalog.promote_iw5_fallback_tables();
    let t5_alias = catalog.absorb_t5_feature_token_donors();
    let stub_routed = catalog.reroute_stub_materials();
    report.push(format!(
        "material route (census): absorbed_techsets={absorbed} t5_tech_alias={t5_alias} iw5_promoted={promoted} stub_routed={stub_routed} unrouted={}",
        catalog.unrouted_material_count()
    ));
    (catalog, report)
}

pub fn load_match_material_catalog(
    zone_ff: &Path,
    progress: &LoadProgress,
) -> Result<(MaterialCatalog, Vec<String>), String> {
    let (seed, mut report) = load_match_material_seed(progress)?;
    let (catalog, map_report) = apply_match_material_map(&seed, zone_ff, progress);
    report.extend(map_report);
    Ok((catalog, report))
}

fn walk_material_file(
    path: &Path,
    progress: &LoadProgress,
    seed: MaterialCatalog,
) -> (MaterialCatalog, Vec<String>) {
    let population = walk_population_file(path, progress, seed);
    (population.materials, population.report)
}

pub(super) fn walk_population_file(
    path: &Path,
    progress: &LoadProgress,
    seed: MaterialCatalog,
) -> crate::lane::MaterialPopulation {
    let zone_name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "zone".into());
    let stage = progress.begin_scoped(StageId::CommonAssets, zone_name.clone(), None);
    let opened = open_zone_shared(path);
    finish_zone_open(stage, &opened);
    match opened {
        Ok(image) => lane(image.game).load_material_population(path, &image, progress, seed),
        Err(error) => crate::lane::MaterialPopulation {
            materials: seed,
            report: vec![format!("match materials: open {}: {error}", path.display())],
            ..Default::default()
        },
    }
}

fn walk_t5_leftover_materials(
    runtime_common: Option<&Path>,
    progress: &LoadProgress,
    seed: MaterialCatalog,
    report: &mut Vec<String>,
) -> MaterialCatalog {
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            report.push(format!("t5 leftover common: {error}"));
            return seed;
        }
    };
    let donor = match find_common_mp_for_envelope(&root, fastfile_t5::ZONE_VERSION_PC) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!("t5 leftover common: {error}"));
            return seed;
        }
    };
    if runtime_common.is_some_and(|path| path == donor.path.as_path()) {
        report.push(format!(
            "t5 leftover common: runtime path is already {} — skip",
            donor.path.display()
        ));
        return seed;
    }
    let (leftover_startup, _, leftover_startup_report) =
        leftover_walk_t5_startup_materials(progress);
    report.extend(leftover_startup_report);
    let leftover_startup_n = leftover_startup.materials.len();
    let mut seed = seed;
    seed.absorb_missing_reals(leftover_startup);
    report.push(format!(
        "t5 leftover startup gfx absorb_missing_reals: donor={leftover_startup_n} host now {}",
        seed.materials.len()
    ));
    let (catalog, walked) = walk_material_file(&donor.path, progress, seed);
    report.extend(walked);
    report.push(format!(
        "t5 leftover common: path={} materials={}",
        donor.path.display(),
        catalog.materials.len(),
    ));
    catalog
}

fn leftover_walk_t5_startup_materials(
    progress: &LoadProgress,
) -> (
    MaterialCatalog,
    Vec<crate::CapturedStringTable>,
    Vec<String>,
) {
    let mut report = Vec::new();
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            report.push(format!("t5 leftover startup gfx: {error}"));
            return (MaterialCatalog::default(), Vec::new(), report);
        }
    };
    const ZONES: [&str; 2] = ["code_post_gfx_mp", "localized_code_post_gfx_mp"];
    let mut seed = MaterialCatalog::default();
    let mut stats = Vec::new();
    for zone in ZONES {
        let found = match find_zone_file_version(&root, zone, fastfile_t5::ZONE_VERSION_PC) {
            Ok(found) => found,
            Err(error) => {
                report.push(format!("t5 leftover startup gfx gap: {zone}: {error}"));
                continue;
            }
        };
        let population = walk_population_file(&found.path, progress, seed);
        report.extend(population.report);
        if zone == "code_post_gfx_mp" {
            stats = population.cac_tables;
        }
        seed = population.materials;
    }
    report.push(format!(
        "t5 leftover startup gfx: materials={}",
        seed.materials.len()
    ));
    (seed, stats, report)
}

fn walk_foreign_material_population(
    zone_ff: Option<&Path>,
    runtime_common: Option<&Path>,
    progress: &LoadProgress,
) -> (MaterialCatalog, Vec<String>) {
    let mut report = Vec::new();
    let Some(zone_ff) = zone_ff else {
        return (MaterialCatalog::default(), report);
    };
    let donor = match find_common_mp_for_zone(zone_ff) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!(
                "foreign data common: no same-tree common_mp ({error})"
            ));
            return (MaterialCatalog::default(), report);
        }
    };
    if runtime_common.is_some_and(|path| path == donor.path.as_path()) {
        return (MaterialCatalog::default(), report);
    }
    match peek_zone_version(&donor.path) {
        Some(fastfile_iw5::ZONE_VERSION_PC) => {}
        Some(version) => {
            report.push(format!(
                "foreign data common: skip envelope {version:#x} at {} (IW5 material data only)",
                donor.path.display()
            ));
            return (MaterialCatalog::default(), report);
        }
        None => {
            report.push(format!(
                "foreign data common: unreadable envelope at {}",
                donor.path.display()
            ));
            return (MaterialCatalog::default(), report);
        }
    }
    let (materials, walked) = walk_material_file(&donor.path, progress, MaterialCatalog::default());
    report.extend(walked);
    report.push(format!(
        "foreign data common: path={} materials={} techsets={} (weapons discarded)",
        donor.path.display(),
        materials.materials.len(),
        materials.technique_set_facts().len(),
    ));
    (materials, report)
}

pub(super) fn resolve_foreign_material_donor(
    zone_ff: Option<&Path>,
    runtime_common: Option<&Path>,
    report: &mut Vec<String>,
) -> Option<PathBuf> {
    let zone_ff = zone_ff?;
    let donor = match find_common_mp_for_zone(zone_ff) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!(
                "foreign data common: no same-tree common_mp ({error})"
            ));
            return None;
        }
    };
    if runtime_common.is_some_and(|path| path == donor.path.as_path()) {
        return None;
    }
    match peek_zone_version(&donor.path) {
        Some(fastfile_iw5::ZONE_VERSION_PC) => Some(donor.path),
        Some(version) => {
            report.push(format!(
                "foreign data common: skip envelope {version:#x} at {} (IW5 material data only)",
                donor.path.display()
            ));
            None
        }
        None => {
            report.push(format!(
                "foreign data common: unreadable envelope at {}",
                donor.path.display()
            ));
            None
        }
    }
}

pub(super) fn walk_foreign_material_common(
    donor: &Path,
    progress: &LoadProgress,
    job: load_jobs::Job,
) -> (MaterialCatalog, Option<PendingImages>, Vec<String>) {
    let mut report = Vec::new();
    let Some(mut census) = capture_common_zone(
        donor,
        "walking same-tree common_mp as material data",
        "foreign data common",
        progress,
        &mut report,
    ) else {
        return (MaterialCatalog::default(), None, report);
    };
    let pending_images = hold_image_plan("IW5 common_mp", census.pending_images.take(), job)
        .map(|held| held.enqueue(progress));
    let materials = census.material_population;
    report.extend(census.report);
    report.push(format!(
        "foreign data common: path={} materials={} techsets={} (weapons discarded)",
        donor.display(),
        materials.materials.len(),
        materials.technique_set_facts().len(),
    ));
    (materials, pending_images, report)
}

fn capture_common_zone(
    donor: &Path,
    stage_label: &str,
    report_label: &str,
    progress: &LoadProgress,
    report: &mut Vec<String>,
) -> Option<crate::lane::CommonCensus> {
    if progress.is_canceled() {
        report.push(format!("{report_label}: canceled before the walk started"));
        return None;
    }
    let stage = progress.begin_scoped(StageId::CommonAssets, stage_label, None);
    let opened = open_zone_shared(donor);
    finish_zone_open(stage, &opened);
    match opened {
        Ok(image) => Some(lane(image.game).load_common_mp(
            donor,
            &image,
            progress,
            true,
            MaterialCatalog::default(),
        )),
        Err(error) => {
            report.push(format!("{report_label}: open {}: {error}", donor.display()));
            None
        }
    }
}

pub(super) fn merge_image_batch(
    global: &mut crate::MaterialDefinitions,
    label: &str,
    batch: crate::material_images::DecodedImageBatch,
    job: load_jobs::Job,
    report: &mut Vec<String>,
) {
    let requested = batch.stats.requested;
    let missing = batch.stats.missing;
    let unsupported = batch.stats.unsupported;
    let first_gap = batch.stats.first_gap.clone();
    let census = batch.apply(global);
    job.bytes(None, Some(census.final_cpu_bytes))
        // What the plan prepared and what it served out of another plan's work,
        // kept apart: only the first is work this plan did.
        .prepared(census.newly_prepared_bytes, census.reused_bytes)
        .merged(
            census.final_cpu_bytes,
            census.discarded_decoded_bytes,
            census.discard_line(),
        );
    report.push(format!(
            "{label} claimed images: {}/{requested} into the merged pool ({} already decoded by an earlier source, {missing} missing, {unsupported} unsupported, {} claimed rows dropped by the merge)",
            census.filled_rows, census.already_decoded, census.discarded_variants,
        ));
    report.push(format!(
        "{label} image demand: claimed_rows={} canonical_variants={} prepared_variants={} duplicate_claims={} pruned_variants={} pruned_rows={} final_cpu_bytes={} newly_prepared_bytes={} reused_variants={} reused_bytes={} discarded_decoded_bytes={} discarded_same_payload={}",
        census.claimed_rows,
        census.canonical_variants,
        census.prepared_variants,
        census.duplicate_claims,
        census.pruned_variants,
        census.pruned_rows,
        census.final_cpu_bytes,
        census.newly_prepared_bytes,
        census.reused_variants,
        census.reused_bytes,
        census.discarded_decoded_bytes,
        census.discarded_same_payload,
    ));
    if let Some(line) = census.discard_line() {
        report.push(format!("{label} image discard: {line}"));
    }
    // Who answered for the claims this plan prepared and the merge threw away,
    // which is what says whether a claim could have been resolved earlier.
    if !census.disputed_winners.is_empty() {
        report.push(format!(
            "{label} image dispute: {}",
            census
                .disputed_winners
                .iter()
                .map(|winner| format!(
                    "{}={} won_by={} first={}",
                    winner.kind,
                    winner.claims,
                    winner
                        .plan
                        .map_or_else(|| "none".to_owned(), |plan| format!("plan{plan}")),
                    winner.first,
                ))
                .collect::<Vec<_>>()
                .join("; "),
        ));
    }
    if let Some(gap) = first_gap {
        report.push(format!("{label} claimed image gap: {gap}"));
    }
}

/// An image plan already on the pool, and the job row that records when it got
/// there. The walk that discovers the demand hands both over itself.
pub(super) struct PendingImages {
    pub(super) job: load_jobs::Job,
    pub(super) task: bevy::tasks::Task<(&'static str, crate::material_images::DecodedImageBatch)>,
}

impl PendingImages {
    pub(super) async fn join(self) -> (&'static str, crate::material_images::DecodedImageBatch) {
        let done = self.task.await;
        self.job.joined();
        done
    }
}

/// A plan whose walk has finished, holding the job row that records when it did.
///
/// `job` is opened by the producer when it starts looking, so the row carries
/// discovered → ready → enqueued → started → finished → joined. A plan waiting
/// for the catalog spends that wait in `ready → enqueued`, not in a decode
/// timer.
pub(super) struct HeldImagePlan {
    pub(super) label: &'static str,
    pub(super) plan: ImageDemandPlan,
    pub(super) job: load_jobs::Job,
}

/// Take a finished walk's plan, if it wants anything at all.
pub(super) fn hold_image_plan(
    label: &'static str,
    plan: Option<ImageDemandPlan>,
    job: load_jobs::Job,
) -> Option<HeldImagePlan> {
    let plan = plan.filter(|plan| !plan.is_empty())?;
    // The census names the winner of a disputed claim by plan id, so the id
    // and the label are printed together once, here, where both are known.
    diag::info!(
        Zone,
        "image plan: plan{} is {label} ({} canonical variants, {} claimed rows)",
        plan.id(),
        plan.canonical_variants(),
        plan.claimed_rows(),
    );
    let job = job
        .canonical(label)
        .items(plan.canonical_variants() as u64)
        .plan_ready();
    Some(HeldImagePlan { label, plan, job })
}

impl HeldImagePlan {
    /// Put the plan on the load pool now, with every claim it made.
    fn enqueue(self, progress: &LoadProgress) -> PendingImages {
        let Self { label, plan, job } = self;
        let job = job.enqueued();
        let progress = progress.clone();
        let task = load_pool().spawn(async move {
            job.started();
            let stage = progress.begin_scoped(StageId::Images, label, None);
            // The plan splits itself across this same pool. The worker this
            // task is on joins that scope rather than blocking on it, so a
            // plan does not cost a load worker to supervise it.
            let batch = plan.run(&stage, job, load_pool());
            stage.done();
            job.finished();
            (label, batch)
        });
        PendingImages { job, task }
    }

    /// Resolve the plan's claims against the merged catalog, then decode what
    /// is left of it.
    ///
    /// The catalog has to be one every rival plan has already applied into: a
    /// row still carrying this plan's id with nothing decoded in it is a row
    /// this plan will fill, and a name with no such row left is a decode whose
    /// result the merge would count and throw away. Asked earlier, the same
    /// question cuts names a plan still in flight is about to release.
    ///
    /// Returns `None` when nothing survives, which is a plan that never runs
    /// rather than an empty one that does.
    pub(super) fn prune_then_enqueue(
        mut self,
        catalog: &mut crate::MaterialDefinitions,
        progress: &LoadProgress,
        report: &mut Vec<String>,
    ) -> Option<PendingImages> {
        let resolving = std::time::Instant::now();
        self.plan.prune_to(catalog);
        let resolved_ms = resolving.elapsed().as_secs_f32() * 1000.0;
        let (variants, rows) = self.plan.pruned();
        // The cost of asking is on the line beside what it saved: this runs
        // on the consumer, between the last donor's apply and the decode, so
        // it is serial time the walk pays whatever the decode then skips.
        report.push(format!(
            "{} image claims resolved before decode: {} of {} variants cut ({rows} claimed rows), {} left to decode, {resolved_ms:.1}ms to resolve",
            self.label,
            variants,
            self.plan.canonical_variants(),
            self.plan.len(),
        ));
        if self.plan.is_empty() {
            // Nothing left to decode means nothing will ever call `apply`, and
            // `apply` is what hands the claimed rows back. Do it here instead,
            // or the rows keep a mark saying a decode is owed on them and the
            // stages after this one skip every name the plan had claimed.
            let released = self.plan.release_claims(catalog);
            report.push(format!(
                "{} image plan dropped before decode: every claim was answered elsewhere, {released} claimed rows handed back",
                self.label,
            ));
            self.job.items(0).enqueued().started().finished().joined();
            return None;
        }
        Some(self.enqueue(progress))
    }
}

pub(super) enum ForeignCommonWork {
    Shared(
        bevy::tasks::Task<(
            MaterialCatalog,
            Iw5WeaponBundle,
            Option<PendingImages>,
            Vec<String>,
        )>,
    ),
    Split(Option<bevy::tasks::Task<(MaterialCatalog, Option<PendingImages>, Vec<String>)>>),
}

#[derive(Default)]
pub(super) struct Iw5WeaponBundle {
    pub(super) projectiles: crate::ProjectileMeshBuild,
    pub(super) weapons: WeaponBuild,
    pub(super) fpv: FpvMeshBuild,
    pub(super) world_guns: WorldWeaponBuild,
    pub(super) xanims: XAnimBuild,

    pub(super) materials: MaterialCatalog,
    pub(super) stats_tables: Vec<crate::CapturedStringTable>,
}

pub(super) fn resolve_iw5_weapon_donor(
    runtime_common: Option<&Path>,
    report: &mut Vec<String>,
) -> Option<PathBuf> {
    let Ok(root) = games_root_from_env() else {
        report.push("iw5 weapons: JMOD_GAMES unset".into());
        return None;
    };
    // The bundle roughly doubles an MW2 map's load (images, pipelines);
    // `JMOD_IW5_WEAPONS=0` leaves MW3's guns out.
    if std::env::var("JMOD_IW5_WEAPONS").is_ok_and(|v| v == "0") {
        report.push("iw5 weapons: off (JMOD_IW5_WEAPONS=0)".into());
        return None;
    }
    let donor = match find_zone_file_version(&root, "common_mp", fastfile_iw5::ZONE_VERSION_PC) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!("iw5 weapons: {error}"));
            return None;
        }
    };
    if runtime_common.is_some_and(|path| path == donor.path.as_path()) {
        report.push(format!(
            "iw5 weapons: skip, runtime common is already IW5 ({})",
            donor.path.display()
        ));
        return None;
    }
    Some(donor.path)
}

pub(super) fn walk_iw5_weapon_bundle(
    donor: &Path,
    progress: &LoadProgress,
    job: load_jobs::Job,
) -> (Iw5WeaponBundle, Option<PendingImages>, Vec<String>) {
    let mut report = Vec::new();
    let Some(mut census) = capture_common_zone(
        donor,
        "walking IW5 common_mp as weapon bundle",
        "iw5 weapons",
        progress,
        &mut report,
    ) else {
        return (Iw5WeaponBundle::default(), None, report);
    };
    // The producer enqueues the bundle's images itself. Left for the consumer,
    // they wait out the synchronous `common_mp` walk and the unpacking of this
    // tuple: seconds of ready decode work with nobody holding it.
    let pending_images = hold_image_plan("IW5 weapon bundle", census.pending_images.take(), job)
        .map(|held| held.enqueue(progress));
    report.extend(census.report);
    report.push(format!(
        "iw5 weapons: path={} ids={} gun_named={} fpv={} world_guns={} xanims={} materials={}",
        donor.display(),
        census.weapons.len(),
        census.weapons.gun_xmodel_count(),
        census.fpv.len(),
        census.world_weapons.len(),
        census.xanims.len(),
        census.material_population.materials.len(),
    ));
    (
        Iw5WeaponBundle {
            projectiles: census.projectile_meshes,
            weapons: census.weapons,
            fpv: census.fpv,
            world_guns: census.world_weapons,
            xanims: census.xanims,
            materials: census.material_population,
            stats_tables: census.cac_tables,
        },
        pending_images,
        report,
    )
}

pub(super) fn walk_shared_iw5_common(
    donor: &Path,
    progress: &LoadProgress,
    job: load_jobs::Job,
) -> (
    MaterialCatalog,
    Iw5WeaponBundle,
    Option<PendingImages>,
    Vec<String>,
) {
    let mut report = Vec::new();
    let Some(mut census) = capture_common_zone(
        donor,
        "walking IW5 common_mp as material data + weapon bundle",
        "iw5 common",
        progress,
        &mut report,
    ) else {
        return (
            MaterialCatalog::default(),
            Iw5WeaponBundle::default(),
            None,
            report,
        );
    };
    // One capture serves the material seed and the weapon bundle, so there is
    // one plan here, not two: the donor is walked once and its images are
    // claimed once.
    let pending_images = hold_image_plan("IW5 common_mp", census.pending_images.take(), job)
        .map(|held| held.enqueue(progress));
    report.extend(census.report);
    let materials = census.material_population;
    report.push(format!(
        "iw5 common (shared capture): path={} materials={} techsets={} ids={} gun_named={} fpv={} world_guns={} xanims={} — one read/inflate/walk serves both the material seed and the weapon bundle; leftover materials are the seeded rows, not a second donor",
        donor.display(),
        materials.materials.len(),
        materials.technique_set_facts().len(),
        census.weapons.len(),
        census.weapons.gun_xmodel_count(),
        census.fpv.len(),
        census.world_weapons.len(),
        census.xanims.len(),
    ));
    (
        materials,
        Iw5WeaponBundle {
            projectiles: census.projectile_meshes,
            weapons: census.weapons,
            fpv: census.fpv,
            world_guns: census.world_weapons,
            xanims: census.xanims,
            materials: MaterialCatalog::default(),
            stats_tables: census.cac_tables,
        },
        pending_images,
        report,
    )
}

pub(super) enum T5CommonPrep {
    Skip(Vec<String>),
    Ready {
        donor: PathBuf,
        opened: Result<std::sync::Arc<crate::ZoneImage>, String>,
        leftover_startup: MaterialCatalog,
        leftover_stats: Vec<crate::CapturedStringTable>,
        report: Vec<String>,
    },
}

pub(super) fn t5_weapon_common_prep(
    runtime_common: Option<&Path>,
    progress: &LoadProgress,
) -> T5CommonPrep {
    let mut report = Vec::new();
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            report.push(format!("t5 weapon common: {error}"));
            return T5CommonPrep::Skip(report);
        }
    };
    let donor = match find_common_mp_for_envelope(&root, fastfile_t5::ZONE_VERSION_PC) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!("t5 weapon common: {error}"));
            return T5CommonPrep::Skip(report);
        }
    };
    if runtime_common.is_some_and(|path| path == donor.path.as_path()) {
        report.push(format!(
            "t5 weapon common: runtime path is already {} — skip absorb",
            donor.path.display()
        ));
        return T5CommonPrep::Skip(report);
    }
    let (leftover_startup, leftover_stats, leftover_startup_report) =
        leftover_walk_t5_startup_materials(progress);
    report.extend(leftover_startup_report);
    let stage = progress.begin_scoped(StageId::CommonAssets, "t5_weapons", None);
    let opened = open_zone_shared(&donor.path).map_err(|error| error.to_string());
    stage.finish_from(&opened);
    T5CommonPrep::Ready {
        donor: donor.path,
        opened,
        leftover_startup,
        leftover_stats,
        report,
    }
}

pub(super) struct T5WeaponCommon {
    pub(super) weapons: WeaponBuild,
    pub(super) fpv: FpvMeshBuild,
    pub(super) world_guns: WorldWeaponBuild,
    pub(super) material_seed: MaterialCatalog,
    pub(super) xanims: XAnimBuild,
    pub(super) fx: FxCatalog,
    pub(super) projectiles: crate::ProjectileMeshBuild,
    pub(super) teamsets: std::collections::HashMap<String, crate::MapTeamSettings>,
    pub(super) images: Option<PendingImages>,
    pub(super) stats_tables: (
        Vec<crate::CapturedStringTable>,
        Vec<crate::CapturedStringTable>,
    ),
    pub(super) report: Vec<String>,
}

impl T5WeaponCommon {
    pub(super) fn empty(material_seed: MaterialCatalog, report: Vec<String>) -> Self {
        Self {
            weapons: crate::WeaponBuild::default(),
            fpv: FpvMeshBuild::default(),
            world_guns: WorldWeaponBuild::default(),
            material_seed,
            xanims: XAnimBuild::default(),
            fx: FxCatalog::default(),
            projectiles: crate::ProjectileMeshBuild::default(),
            teamsets: Default::default(),
            images: None,
            stats_tables: (Vec::new(), Vec::new()),
            report,
        }
    }
}

pub(super) fn walk_t5_weapon_common(
    prep: T5CommonPrep,
    progress: &LoadProgress,
    material_seed: MaterialCatalog,
    job: load_jobs::Job,
) -> T5WeaponCommon {
    let (donor, opened, leftover_startup, leftover_stats, mut report) = match prep {
        T5CommonPrep::Skip(report) => return T5WeaponCommon::empty(material_seed, report),
        T5CommonPrep::Ready {
            donor,
            opened,
            leftover_startup,
            leftover_stats,
            report,
        } => (donor, opened, leftover_startup, leftover_stats, report),
    };
    let leftover_startup_n = leftover_startup.materials.len();
    let mut material_seed = material_seed;
    material_seed.absorb_missing_reals(leftover_startup);
    report.push(format!(
        "t5 leftover startup gfx absorb_missing_reals: donor={leftover_startup_n} host now {}",
        material_seed.materials.len()
    ));
    let image = match opened {
        Ok(image) => image,
        Err(error) => {
            report.push(format!(
                "t5 weapon common: open {}: {error}",
                donor.display()
            ));
            let mut empty = T5WeaponCommon::empty(material_seed, report);
            empty.stats_tables.0 = leftover_stats;
            return empty;
        }
    };
    let mut census = lane(image.game).load_common_mp(&donor, &image, progress, true, material_seed);
    let images = hold_image_plan("T5 common_mp", census.pending_images.take(), job)
        .map(|held| held.enqueue(progress));
    report.extend(census.report);
    report.push(format!(
        "t5 weapon common: path={} weapons={} fpv={} world_guns={} materials={} xanims={} fx={}",
        donor.display(),
        census.weapons.len(),
        census.fpv.len(),
        census.world_weapons.len(),
        census.material_population.materials.len(),
        census.xanims.len(),
        census.fx.len(),
    ));
    T5WeaponCommon {
        weapons: census.weapons,
        fpv: census.fpv,
        world_guns: census.world_weapons,
        material_seed: census.material_population,
        xanims: census.xanims,
        fx: census.fx,
        projectiles: census.projectile_meshes,
        teamsets: census.teamsets,
        images,
        stats_tables: (leftover_stats, census.cac_tables),
        report,
    }
}

/// The T6 `common_mp` under the games root, walked for its weapons only.
/// They carry no models or sounds of their own; the registry dresses them
/// in IW4 stand-ins once they are absorbed.
/// The class tables of a T6 install: `mp/statstable.csv` ships in
/// `patch_mp`, not `common_mp`.
fn t6_class_tables(
    root: &asset_transport::GamesRoot,
    report: &mut Vec<String>,
) -> Vec<asset_game::CapturedStringTable> {
    let zone = match find_zone_file_version(root, "patch_mp", fastfile_t6::ZONE_VERSION_PC) {
        Ok(zone) => zone,
        Err(error) => {
            report.push(format!("t6 class tables: {error}"));
            return Vec::new();
        }
    };
    let image = match asset_transport::open_t6_zone(&zone.path) {
        Ok(image) => image,
        Err(error) => {
            report.push(format!("t6 class tables: {error}"));
            return Vec::new();
        }
    };
    let schema = match fastfile_t6::schema::parse() {
        Ok(schema) => schema,
        Err(error) => {
            report.push(format!("t6 class tables: load plan {error:?}"));
            return Vec::new();
        }
    };
    let (load, walked) = fastfile_t6::load_zone(&schema, &image.bytes, |_, _| true);
    if let Err(error) = walked {
        report.push(format!("t6 class tables: patch_mp walk stopped: {error:?}"));
    }
    let tables: Vec<_> = load
        .assets
        .iter()
        .filter_map(|asset| asset_game::capture_t6_string_table(&load, asset))
        .filter_map(|table| {
            if asset_game::is_stats_table_name(&table.name) {
                Some(table)
            } else if table.name.eq_ignore_ascii_case("mp/attachmentTable.csv") {
                Some(table)
            } else {
                None
            }
        })
        .collect();
    report.push(format!(
        "t6 class tables: {} from {}",
        tables.len(),
        zone.path.display()
    ));
    tables
}

pub(super) fn walk_t6_weapon_bundle(
    zombies: bool,
    progress: &LoadProgress,
) -> (
    WeaponBuild,
    Option<crate::lane::t6::T6Content>,
    Vec<asset_game::CapturedStringTable>,
    Vec<String>,
) {
    let mut report = Vec::new();
    // `JMOD_T6_WEAPONS=0` leaves BO2's guns out (the map editor does).
    if std::env::var("JMOD_T6_WEAPONS").is_ok_and(|v| v == "0") {
        report.push("t6 weapons: off (JMOD_T6_WEAPONS=0)".into());
        return (WeaponBuild::default(), None, Vec::new(), report);
    }
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            report.push(format!("t6 weapons: {error}"));
            return (WeaponBuild::default(), None, Vec::new(), report);
        }
    };
    let donor = match find_common_mp_for_envelope(&root, fastfile_t6::ZONE_VERSION_PC) {
        Ok(donor) => donor,
        Err(error) => {
            report.push(format!("t6 weapons: {error}"));
            return (WeaponBuild::default(), None, Vec::new(), report);
        }
    };
    let stage = progress.begin_scoped(StageId::CommonAssets, "t6_weapons", None);
    let opened = open_zone_shared(&donor.path).map_err(|error| error.to_string());
    stage.finish_from(&opened);
    let image = match opened {
        Ok(image) => image,
        Err(error) => {
            report.push(format!(
                "t6 weapons: open {}: {error}",
                donor.path.display()
            ));
            return (WeaponBuild::default(), None, Vec::new(), report);
        }
    };
    let tables = t6_class_tables(&root, &mut report);
    // BO2 zombies' own guns (Ray Gun Mark II, Blundergat, the Origins
    // staffs): only the ones with a zombies stand-in are captured.
    let zones: Vec<&str> = if asset_audio::sp_extra_weapons_enabled() {
        // A ghost's hands are in Mob of the Dead's mode, not its map.
        let modes = ["so_zclassic_zm_prison"];
        asset_audio::T6_EXTRA_ZONES.into_iter().chain(modes).collect()
    } else {
        Vec::new()
    };
    // Each zone is on its own, so they are read at once, and put together in
    // their order.
    let walk_zone = |zone: &str| -> Result<crate::lane::CommonCensus, String> {
        let found = find_zone_file_version(&root, zone, fastfile_t6::ZONE_VERSION_PC)
            .map_err(|_| format!("t6 zm weapons: {zone} not installed"))?;
        let stage = progress.begin_scoped(StageId::CommonAssets, "t6_zm_weapons", None);
        let opened = open_zone_shared(&found.path).map_err(|error| error.to_string());
        stage.finish_from(&opened);
        let image = opened.map_err(|error| format!("t6 zm weapons: open {zone}: {error}"))?;
        Ok(asset_game::taking_all_t6_zombies(zombies, || {
            lane(image.game).load_common_mp(
                &found.path,
                &image,
                progress,
                false,
                MaterialCatalog::default(),
            )
        }))
    };
    let (census, more) = std::thread::scope(|scope| {
        let walks: Vec<_> = zones
            .iter()
            .map(|&zone| scope.spawn(move || walk_zone(zone)))
            .collect();
        let census = lane(image.game).load_common_mp(
            &donor.path,
            &image,
            progress,
            false,
            MaterialCatalog::default(),
        );
        let more: Vec<_> = walks
            .into_iter()
            .map(|walk| walk.join().unwrap_or_else(|_| Err("t6 zm weapons: a walk stopped".into())))
            .collect();
        (census, more)
    });
    report.extend(census.report);
    let mut weapons = census.weapons;
    weapons.apply_stats_tables(&tables);
    let mut content = census.t6_content;
    for (zone, census) in zones.iter().zip(more) {
        let census = match census {
            Ok(census) => census,
            Err(error) => {
                report.push(error);
                continue;
            }
        };
        let before = weapons.len();
        weapons.absorb_new(census.weapons);
        report.push(format!("t6 zm weapons: {zone} +{}", weapons.len() - before));
        match (&mut content, census.t6_content) {
            (Some(content), Some(more)) => content.absorb(more),
            (slot @ None, more) => *slot = more,
            _ => {}
        }
    }
    (weapons, content, tables, report)
}



const T6_RUNTIME_DECALS: [&str; 2] = ["mc/mtl_clan_tag", "mc/mtl_player_icon"];

/// Surfaces a T6 model carries that the game shows only with an attachment
/// it does not have here: BO2's zombies M14 keeps BO1's scope rail, whose
/// alpha-tested texture has no technique set of its own and so draws as an
/// opaque black slab across the iron sight.
const T6_HIDDEN_SURFACES: [&str; 1] = ["mc/mtl_weapon_m14_scope_rail"];

/// Binds a T6 walk's models to the IW4 pool: each T6 material becomes a
/// stand-in material over the first material of its weapon's IW4 model, with
/// the T6 colour, normal and specular maps (flat or neutral texels where it
/// has none); each model then joins the first-person or world catalog in the
/// IW4 namespace, where T6 weapons resolve their content.
pub(super) fn bind_t6_content(
    content: crate::lane::t6::T6Content,
    weapons: &WeaponBuild,
    materials: &mut MaterialCatalog,
    fpv: &mut FpvMeshBuild,
    world: &mut WorldWeaponBuild,
) -> String {
    use asset_core::AssetNamespace::Iw4;
    let flat_normal: std::sync::Arc<crate::Picture> =
        std::sync::Arc::new(asset_material::solid_texture([128, 128, 255, 128], false).into());
    let neutral_specular: std::sync::Arc<crate::Picture> =
        std::sync::Arc::new(asset_material::solid_texture([48, 48, 48, 160], true).into());
    let mut bound: std::collections::HashMap<(String, bool), usize> = Default::default();
    let (mut views, mut worlds, mut no_donor) = (0usize, 0usize, 0usize);
    let mut donors_seen = std::collections::HashSet::new();
    let mut linked_techsets = std::collections::BTreeSet::new();
    let mut native_report = Vec::new();
    let mut native_n = 0usize;
    let mut donor_lines = Vec::new();
    for mut model in content.models {
        let donor = weapons
            .resolve_index(model.stand_in)
            .ok()
            .flatten()
            .and_then(|id| {
                let keys = if model.hands {
                    &fpv.get(Iw4, weapons.hand_xmodel_of(id)?)?.material_keys
                } else if model.view {
                    &fpv.get(Iw4, weapons.gun_xmodel_of(id)?)?.material_keys
                } else {
                    &world.get(Iw4, weapons.world_model_of(id)?)?.material_keys
                };
                // The gun's (or arms') lit body: the material binding both a
                // colour and a normal map, not a sight, glow or decal. The
                // T6 material keeps the donor's draw states, so an opaque
                // body is preferred over glass or a lens.
                let lit_bodies: Vec<usize> = keys
                    .iter()
                    .flatten()
                    .filter_map(|key| {
                        materials.materials.iter().position(|m| {
                            m.namespace == key.namespace
                                && m.name.as_str() == asset_core::AssetRef::bare_name(&key.name)
                        })
                    })
                    .filter(|&index| {
                        let textures = &materials.materials[index].textures;
                        let has = |semantic| {
                            textures
                                .iter()
                                .any(|t| t.semantic == semantic && t.image.is_some())
                        };
                        has(asset_material::TS_COLOR_MAP) && has(asset_material::TS_NORMAL_MAP)
                    })
                    .collect();
                // Glass and lenses sort after the opaque surfaces (and draw
                // without depth writes); a body's lit techniques may still
                // include additive light passes, so its sort tells it apart.
                lit_bodies
                    .into_iter()
                    .min_by_key(|&index| materials.materials[index].sort_key)
            });
        if let Some(donor) = donor
            && donors_seen.insert(donor)
            && donors_seen.len() <= 4
        {
            let m = &materials.materials[donor];
            donor_lines.push(format!(
                "{}→{} textures={:?}",
                model.stand_in,
                m.name.as_str(),
                m.textures.iter().map(|t| t.semantic).collect::<Vec<_>>()
            ));
        }
        let Some(donor) = donor else {
            no_donor += 1;
            continue;
        };
        model.skel.surface_materials = model
            .surface_materials
            .iter()
            .map(|name| {
                let name = name.as_ref()?;
                // The emblem and clan-tag decals take texels the game draws per
                // player at runtime; there is nothing to show on them here.
                if T6_RUNTIME_DECALS.contains(&name.as_str()) || T6_HIDDEN_SURFACES.contains(&name.as_str()) {
                    return None;
                }
                let key = (name.clone(), model.view);
                if let Some(&index) = bound.get(&key) {
                    return Some(asset_core::WalkLocalMaterialIndex::from_walk(index));
                }
                let captured = content.materials.get(name)?;
                // A model draws with its own T6 technique set, the world
                // model sharing the first-person model's material.
                if let Some(&index) = bound.get(&(name.clone(), true))
                    && captured.native.is_some()
                {
                    bound.insert(key, index);
                    return Some(asset_core::WalkLocalMaterialIndex::from_walk(index));
                }
                if let Some(native) = &captured.native
                    && let Some(set) = content.techsets.get(&native.technique_set)
                {
                    // A material drawn only emissive (an optic's reticle)
                    // takes the emissive state's blend.
                    let (draw, state) = match (native.lit_state, native.emissive_state) {
                        (None, Some(emissive)) => {
                            (asset_material::t6_techset::T6Draw::Emissive, Some(emissive))
                        }
                        (lit, _) => (asset_material::t6_techset::T6Draw::Lit, lit),
                    };
                    let linked = draw.technique_set_name(&native.technique_set);
                    if !linked_techsets.contains(&linked) {
                        materials.link_t6_technique_set(set, draw, &mut native_report);
                        linked_techsets.insert(linked);
                    }
                    if let Some(index) = materials.t6_material(
                        donor,
                        name,
                        set,
                        &native.textures,
                        native.constants.clone(),
                        state,
                        draw,
                    ) {
                        native_n += 1;
                        bound.insert((name.clone(), true), index);
                        bound.insert(key, index);
                        return Some(asset_core::WalkLocalMaterialIndex::from_walk(index));
                    }
                }
                let textures = asset_material::StandInTextures {
                    color: captured
                        .color
                        .clone()
                        .map(|(image, texture)| (image, texture, true)),
                    normal: Some(captured.normal.clone().map_or_else(
                        || ("$t6_flat_normal".to_owned(), flat_normal.clone(), false),
                        |(image, texture)| (image, texture, false),
                    )),
                    specular: Some(captured.specular.clone().map_or_else(
                        || {
                            (
                                "$t6_neutral_specular".to_owned(),
                                neutral_specular.clone(),
                                true,
                            )
                        },
                        |(image, texture)| (image, texture, true),
                    )),
                };
                // The world model's stand-in is a material of its own: the
                // same name would replace the first-person model's.
                let stand_in_name = if model.view {
                    name.clone()
                } else {
                    format!("{name}#world")
                };
                let index = materials.stand_in_material(donor, &stand_in_name, textures)?;
                bound.insert(key, index);
                Some(asset_core::WalkLocalMaterialIndex::from_walk(index))
            })
            .collect();
        if model.view {
            fpv.insert_in(Iw4, model.skel, Some(materials));
            views += 1;
        } else {
            world.insert_in(Iw4, model.skel, Some(materials));
            worlds += 1;
        }
    }
    let camos = crate::gun_camos::copy_bo2_camos(
        materials,
        &content.camos,
        &content.techsets,
        &bound,
        &mut native_report,
    );
    materials.resolve_technique_set_edges();
    format!(
        "{camos}; t6 content bound: {views} first-person and {worlds} world models, {} materials ({native_n} with their own technique sets: {linked_techsets:?}); {no_donor} models without an IW4 donor material; donors e.g. {donor_lines:?}; {native_report:?}",
        bound.len()
    )
}

pub(super) async fn walk_startup_material_zones(
    map_path: Option<&PathBuf>,
    progress: &LoadProgress,
) -> (
    MaterialCatalog,
    Vec<String>,
    Vec<crate::CapturedStringTable>,
    Vec<crate::CapturedLightDef>,
) {
    const STARTUP_ZONES: [&str; 3] = ["code_post_gfx_mp", "localized_code_post_gfx_mp", "patch_mp"];
    let Some(map_path) = map_path else {
        return (
            MaterialCatalog::default(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
    };
    let games = games_root_from_env().ok();

    let opened = STARTUP_ZONES
        .map(|zone| {
            let games = games.clone();
            let map_path = map_path.clone();
            let progress = progress.clone();
            load_pool().spawn(async move {
                let found = match &games {
                    Some(root) => find_runtime_zone(root, &map_path, zone),
                    None => find_zone_for_tree(&map_path, zone),
                };
                found.and_then(|found| {
                    let stage = progress.begin_scoped(StageId::CommonAssets, zone, None);
                    let image = open_zone_shared(&found.path)
                        .map(|image| (found.path, image))
                        .map_err(|error| error.to_string());
                    if let Ok((_, image)) = &image {
                        stage.set_bytes(image.bytes.len() as u64);
                    }
                    stage.finish_from(&image);
                    image
                })
            })
        })
        .into_iter();
    let mut seed = MaterialCatalog::default();
    let mut report = Vec::new();
    let mut reuse_mat = 0usize;
    let mut reuse_img = 0usize;
    let mut zones_ok = 0usize;
    let mut stats = Vec::new();
    let mut light_defs = Vec::new();
    for (zone, task) in STARTUP_ZONES.into_iter().zip(opened) {
        match task.await {
            Ok((path, image)) => {
                let envelope = peek_zone_version(&path)
                    .map(|v| format!("{v:#x}"))
                    .unwrap_or_else(|| "unreadable".into());
                let pop = lane(image.game).load_material_population(&path, &image, progress, seed);
                report.extend(pop.report);
                reuse_mat = reuse_mat.saturating_add(pop.materials.link_reused_materials);
                reuse_img = reuse_img.saturating_add(pop.materials.link_reused_images);
                report.push(format!(
                    "material generation startup: {zone} {} materials images={} decoded={} envelope={envelope} path={}",
                    pop.materials.materials.len(),
                    pop.materials.images.len(),
                    pop.materials.image_memory().decoded_images,
                    path.display()
                ));
                seed = pop.materials;
                light_defs.extend(pop.light_defs);
                if zone == "code_post_gfx_mp" {
                    stats = pop.cac_tables;
                }
                zones_ok += 1;
            }
            Err(gap) => report.push(format!("material generation startup gap: {zone}: {gap}")),
        }
    }
    let startup_decoded = seed.image_memory().decoded_images;
    report.push(format!(
        "startup material decode: zones={zones_ok} decoded_images={startup_decoded} (0 is IWD deferred to absorb merge; not three parallel common_mp FPV decodes)",
    ));
    report.push(format!(
        "startup material walk: zones={zones_ok} fpv=0 weapons=0 (materials-only sink; not load_common_mp)",
    ));
    report.push(format!(
        "s2 startup walk: reuse_mat={reuse_mat} reuse_img={reuse_img} pool_mat={} pool_img={}",
        seed.materials.len(),
        seed.images.len(),
    ));
    (seed, report, stats, light_defs)
}

pub(super) fn load_localized_strings_beside(
    zone_ff: &std::path::Path,
    report: &mut Vec<String>,
    stage: &crate::progress::StageHandle,
) -> LocalizeCatalog {
    let mut catalog = LocalizeCatalog::default();
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            report.push(format!("localize gap: JMOD_GAMES unset ({error})"));
            return catalog;
        }
    };
    let lanes: [(asset_core::AssetNamespace, u32, &[&str]); 6] = [
        (
            crate::AssetNamespace::Iw4,
            fastfile_iw4::ZONE_VERSION_PC,
            MP_LOCALIZED_ZONES,
        ),
        (
            crate::AssetNamespace::T5,
            fastfile_t5::ZONE_VERSION_PC,
            &["code_post_gfx_mp", "common_mp", "ui_mp"],
        ),
        (
            crate::AssetNamespace::Iw5,
            fastfile_iw5::ZONE_VERSION_PC,
            MP_LOCALIZED_ZONES,
        ),
        (
            asset_core::AssetNamespace::T6,
            fastfile_t6::ZONE_VERSION_PC,
            &[],
        ),
        // COD4 and WaW: weapon names for the class menu and killfeed.
        (
            asset_core::AssetNamespace::Iw3,
            fastfile_iw3::ZONE_VERSION_PC,
            &["localized_common_mp"],
        ),
        (
            asset_core::AssetNamespace::T4,
            fastfile_iw3::ZONE_VERSION_T4,
            &["localized_common_mp"],
        ),
    ];
    let runtime_language = find_runtime_common_mp(&root, zone_ff)
        .ok()
        .and_then(|zone| zone.path.parent()?.file_name()?.to_str().map(str::to_owned));
    let mut plan = Vec::new();
    for (namespace, version, names) in lanes {
        // Treyarch keeps its strings in per-language zones (`english/en_*`).
        let found: Vec<_> = if matches!(
            namespace,
            asset_core::AssetNamespace::T5 | asset_core::AssetNamespace::T6
        ) {
            match find_zone_file_version(&root, "common_mp", version).and_then(|zone| {
                let language = runtime_language.as_deref();
                if namespace == asset_core::AssetNamespace::T6 {
                    asset_transport::discover::find_t6_localized_zones(&zone.path, language)
                } else {
                    asset_transport::discover::find_t5_localized_zones(&zone.path, language)
                }
            }) {
                Ok(zones) => zones,
                Err(error) => {
                    report.push(format!("localize gap: {error}"));
                    Vec::new()
                }
            }
        } else {
            names
                .iter()
                .filter_map(|name| {
                    if namespace == crate::AssetNamespace::Iw4 {
                        find_runtime_zone(&root, zone_ff, name)
                    } else {
                        find_zone_file_version(&root, name, version)
                    }
                    .ok()
                })
                .collect()
        };
        plan.extend(found.into_iter().map(|found| (namespace, found)));
    }
    // The plan only closes once every lane has been searched: a zone that is
    // not there is not part of the volume, and counting it would report work
    // nobody is going to do.
    stage.set_total(plan.len() as u64);
    for (namespace, found) in plan {
        let name = &found.zone_name;
        match load_localize_catalog_in_lane(&found.path) {
            Ok(part) if part.is_empty() => {}
            Ok(part) => {
                report.push(format!(
                    "localize: {} {name} {} strings",
                    namespace.as_str(),
                    part.len()
                ));
                catalog.absorb_in_namespace(namespace, part);
            }
            Err(error) => report.push(format!(
                "localize gap: {} {name} failed: {error}",
                namespace.as_str()
            )),
        }
        // A zone that failed to open is still a unit this pass has handled.
        stage.advance(1);
    }
    report.push(format!(
        "localize: {} strings for on-screen text",
        catalog.len()
    ));
    catalog
}

/// Close a zone-open stage with the weight of what it read.
///
/// A zone open has no units to count — it is one read — but it does have a
/// size, and that size is what the rest of the load is built out of. Recording
/// it here means every opener says it the same way.
pub(super) fn finish_zone_open<E>(
    stage: StageHandle,
    opened: &Result<std::sync::Arc<asset_transport::zone::ZoneImage>, E>,
) {
    if let Ok(image) = opened {
        stage.set_bytes(image.bytes.len() as u64);
    }
    stage.finish_from(opened);
}

/// World at War's common_mp as a weapon bundle, when WaW is installed: its
/// weapons, viewmodels, world guns, animations and materials, under the
/// `t4` namespace.
pub(super) fn walk_waw_weapon_bundle(progress: &LoadProgress) -> crate::lane::CommonCensus {
    let Some(path) = games_root_from_env().ok().and_then(|root| {
        asset_transport::NamespaceTrees::discover(&root)
            .get(crate::AssetNamespace::T4)
            .map(|tree| tree.anchor.clone())
    }) else {
        return crate::lane::CommonCensus {
            report: vec!["waw weapons: WaW not installed".into()],
            ..Default::default()
        };
    };
    match open_zone_shared(&path) {
        Ok(image) => lane(image.game).load_common_mp(
            &path,
            &image,
            progress,
            true,
            MaterialCatalog::default(),
        ),
        Err(error) => crate::lane::CommonCensus {
            report: vec![format!("waw weapons: open {}: {error}", path.display())],
            ..Default::default()
        },
    }
}

/// COD4's common_mp as a weapon bundle, when COD4 is installed: its
/// weapons, viewmodels, world guns, animations and materials, under the
/// `iw3` namespace.
pub(super) fn walk_cod4_weapon_bundle(progress: &LoadProgress) -> crate::lane::CommonCensus {
    let Some(path) = games_root_from_env().ok().and_then(|root| {
        asset_transport::NamespaceTrees::discover(&root)
            .get(crate::AssetNamespace::Iw3)
            .map(|tree| tree.anchor.clone())
    }) else {
        return crate::lane::CommonCensus {
            report: vec!["cod4 weapons: COD4 not installed".into()],
            ..Default::default()
        };
    };
    match open_zone_shared(&path) {
        Ok(image) => lane(image.game).load_common_mp(
            &path,
            &image,
            progress,
            true,
            MaterialCatalog::default(),
        ),
        Err(error) => crate::lane::CommonCensus {
            report: vec![format!("cod4 weapons: open {}: {error}", path.display())],
            ..Default::default()
        },
    }
}

/// CoD Online's guns, when it is installed (not in Future Warfare): its
/// `common_gametype_mp` read as a weapon bundle under the `codol` namespace,
/// with its images queued for decoding.
///
/// `zombies` adds `common_gametype_zm`: the Zombies guns, animations and
/// power-ups.
pub(super) fn walk_codol_weapon_bundle(
    progress: &LoadProgress,
    zombies: bool,
) -> Vec<(crate::lane::CommonCensus, Option<PendingImages>)> {
    if !diag::edition::loads_codol_guns() {
        return Vec::new();
    }
    let find = |zone: &str| {
        games_root_from_env().ok().and_then(|root| {
            asset_transport::find_zone_file_version(
                &root,
                zone,
                asset_transport::zone_version(crate::ZoneGame::Codol),
            )
            .ok()
            .map(|zone| zone.path)
        })
    };
    let Some(path) = find("common_gametype_mp") else {
        let census = crate::lane::CommonCensus {
            report: vec!["codol weapons: CoD Online not installed".into()],
            ..Default::default()
        };
        return vec![(census, None)];
    };
    // Many of the weapon zone's shaders are references whose bodies live in
    // CoD Online's `code_post_gfx_mp` and `common_mp`; walking their
    // materials first lets those references link to real programs (without
    // them the guns draw nothing).
    let mut seed = MaterialCatalog::default();
    let mut seed_report = Vec::new();
    for zone in ["code_post_gfx_mp", "common_mp"] {
        let Some(donor) = find(zone) else {
            seed_report.push(format!("codol weapons: no {zone} for shaders"));
            continue;
        };
        match open_zone_shared(&donor) {
            Ok(image) => {
                let started = std::time::Instant::now();
                let census = lane(image.game).load_common_mp(&donor, &image, progress, false, seed);
                seed = census.material_population;
                seed_report.push(format!(
                    "codol weapons: shader seed {zone} ({} shaders so far, {:.0}ms)",
                    seed.shaders.len(),
                    started.elapsed().as_secs_f64() * 1000.0
                ));
            }
            Err(error) => {
                seed_report.push(format!("codol weapons: open {}: {error}", donor.display()));
            }
        }
    }
    let zombies_seed = zombies.then(|| seed.clone());
    let mut out = vec![match open_zone_shared(&path) {
        Ok(image) => {
            let mut census =
                lane(image.game).load_common_mp(&path, &image, progress, true, seed);
            census.report.extend(seed_report);
            // Which attachment record each gun part applies lives in
            // CoD Online's `mp_weapons` patch zone, with newer copies of
            // some part tables, which replace the older ones.
            match find("mp_weapons").map(|zone| crate::lane::sink::zone_cac_tables(&zone)) {
                Some(Ok(tables)) => {
                    for table in tables {
                        census
                            .cac_tables
                            .retain(|old| !old.name.eq_ignore_ascii_case(&table.name));
                        census.cac_tables.push(table);
                    }
                }
                Some(Err(error)) => {
                    census.report.push(format!("codol weapons: mp_weapons tables: {error}"));
                }
                None => census.report.push("codol weapons: no mp_weapons zone".into()),
            }
            let job = load_jobs::open(JobKind::ImageDecode).namespace("codol");
            let images = hold_image_plan("CoD Online weapons", census.pending_images.take(), job)
                .map(|held| held.enqueue(progress));
            (census, images)
        }
        Err(error) => {
            let census = crate::lane::CommonCensus {
                report: vec![format!("codol weapons: open {}: {error}", path.display())],
                ..Default::default()
            };
            (census, None)
        }
    }];
    if let Some(seed) = zombies_seed
        && let Some(path) = find("common_gametype_zm")
    {
        match open_zone_shared(&path) {
            Ok(image) => {
                let mut census = lane(image.game).load_common_mp(&path, &image, progress, true, seed);
                let job = load_jobs::open(JobKind::ImageDecode).namespace("codol");
                let images = hold_image_plan("CoD Online Zombies", census.pending_images.take(), job)
                    .map(|held| held.enqueue(progress));
                out.push((census, images));
            }
            Err(error) => diag::warn!(World, "zombies: open {}: {error}", path.display()),
        }
    }
    out
}

/// BO1 zones walked for their weapons on top of `common_mp`: the zombies
/// guns (Ray Gun, Thunder Gun, Wunderwaffe, Winter's Howl, Wave Gun and the
/// Pack-a-Punched versions) and a campaign zone with the WWII guns (PPSh,
/// STG-44, MP40, Mosin). `JMOD_T5_EXTRA_WEAPONS=0` leaves them out; a zone
/// that is not installed is skipped.
pub(super) const T5_EXTRA_WEAPON_ZONES: [&str; 12] = [
    "common_zombie",
    "zombie_theater",
    "zombie_cod5_factory",
    "zombie_pentagon",
    "zombie_moon",
    "zombie_cod5_sumpf",
    "zombie_cod5_asylum",
    "zombie_cod5_prototype",
    "zombie_cosmodrome",
    "zombie_coast",
    "zombie_temple",
    "fullahead",
];

pub(super) struct T5ExtraWeapons {
    pub(super) weapons: WeaponBuild,
    pub(super) fpv: FpvMeshBuild,
    pub(super) world_guns: WorldWeaponBuild,
    pub(super) material_seed: MaterialCatalog,
    pub(super) xanims: XAnimBuild,
    pub(super) fx: FxCatalog,
    pub(super) projectiles: crate::ProjectileMeshBuild,
    pub(super) images: Vec<PendingImages>,
    pub(super) report: Vec<String>,
}

pub(super) fn t5_extra_weapons_enabled() -> bool {
    !std::env::var("JMOD_T5_EXTRA_WEAPONS").is_ok_and(|v| v == "0")
}

/// Walks each extra BO1 zone in turn, the material catalog passed along so a
/// zone's materials join the ones before it.
pub(super) fn walk_t5_extra_weapon_zones(
    progress: &LoadProgress,
    material_seed: MaterialCatalog,
    job: impl Fn() -> load_jobs::Job,
) -> T5ExtraWeapons {
    if !t5_extra_weapons_enabled() {
        let mut out = T5ExtraWeapons::empty(material_seed);
        out.report.push("t5 extra weapons: off (JMOD_T5_EXTRA_WEAPONS=0)".into());
        return out;
    }
    #[cfg(test)]
    let probe_zones: Vec<String> = std::env::var("JMOD_PROBE_ZONES")
        .map(|z| z.split(',').map(str::to_owned).collect())
        .unwrap_or_else(|_| T5_EXTRA_WEAPON_ZONES.map(str::to_owned).to_vec());
    #[cfg(test)]
    let zones: Vec<&str> = probe_zones.iter().map(String::as_str).collect();
    #[cfg(not(test))]
    let zones = T5_EXTRA_WEAPON_ZONES.to_vec();
    walk_extra_weapon_zones(
        "t5 extra weapons",
        fastfile_t5::ZONE_VERSION_PC,
        &zones,
        progress,
        material_seed,
        job,
    )
}

impl T5ExtraWeapons {
    pub(super) fn empty(material_seed: MaterialCatalog) -> Self {
        T5ExtraWeapons {
            weapons: WeaponBuild::default(),
            fpv: FpvMeshBuild::default(),
            world_guns: WorldWeaponBuild::default(),
            material_seed,
            xanims: XAnimBuild::default(),
            fx: FxCatalog::default(),
            projectiles: crate::ProjectileMeshBuild::default(),
            images: Vec::new(),
            report: Vec::new(),
        }
    }
}

/// Walks campaign, zombies or Special Ops zones of one game (by zone
/// version) for their weapons, in order: a later zone only adds weapons the
/// earlier ones did not have. A zone that is not installed is skipped.
pub(super) fn walk_extra_weapon_zones(
    tag: &str,
    version: u32,
    zones: &[&str],
    progress: &LoadProgress,
    material_seed: MaterialCatalog,
    job: impl Fn() -> load_jobs::Job,
) -> T5ExtraWeapons {
    let mut out = T5ExtraWeapons::empty(material_seed);
    let root = match games_root_from_env() {
        Ok(root) => root,
        Err(error) => {
            out.report.push(format!("{tag}: {error}"));
            return out;
        }
    };
    for &zone in zones {
        let found = match find_zone_file_version(&root, zone, version) {
            Ok(found) => found,
            Err(_) => {
                out.report.push(format!("{tag}: {zone} not installed"));
                continue;
            }
        };
        let stage = progress.begin_scoped(StageId::CommonAssets, "extra_weapons", None);
        let opened = open_zone_shared(&found.path);
        stage.finish_from(&opened);
        let image = match opened {
            Ok(image) => image,
            Err(error) => {
                out.report.push(format!("{tag}: open {zone}: {error}"));
                continue;
            }
        };
        let seed = std::mem::take(&mut out.material_seed);
        let mut census = lane(image.game).load_common_mp(&found.path, &image, progress, true, seed);
        if let Some(held) = hold_image_plan("extra weapons", census.pending_images.take(), job()) {
            out.images.push(held.enqueue(progress));
        }
        let weapons_n = census.weapons.len();
        let before = out.weapons.len();
        out.weapons.absorb_new(census.weapons);
        let fpv = out.fpv.absorb(census.fpv);
        let world = out.world_guns.absorb(census.world_weapons);
        let xanims = out.xanims.absorb(census.xanims);
        out.fx.absorb_missing(census.fx);
        out.projectiles.absorb(census.projectile_meshes);
        out.material_seed = census.material_population;
        let all = std::env::var_os("JMOD_PROBE_REPORT").is_some();
        out.report.extend(census.report.into_iter().filter(|line| all || line.contains("stopped") || line.contains("drift")));
        out.report.push(format!(
            "{tag}: {zone} weapons={weapons_n} new={} fpv=+{fpv} world=+{world} xanims=+{xanims}",
            out.weapons.len() - before
        ));
    }
    out
}

/// Which campaign, zombies or Special Ops guns jmod borrows from a game's
/// SP zones, and the suffix each takes (`javelin` → `javelin_sp`): only
/// guns its multiplayer lacks. Their zones are listed with the sound
/// sources (`asset_audio::IW3_EXTRA_ZONES` and the rest).
fn sp_extra_keep(namespace: crate::AssetNamespace, name: &str) -> Option<&'static str> {
    use crate::AssetNamespace as N;
    let sp: &[&str] = match namespace {
        // AT4, Javelin, Stinger, M21 SD, M4 M203 silenced (+ red dot).
        N::Iw3 => &["at4", "javelin", "stinger", "m14_scoped_silencer", "m4m203_silencer", "m4m203_silencer_reflex"],
        // MW3's campaign AK-74u (multiplayer has none); it joins the MW3 tab.
        N::Iw5 => &["ak74u"],
        _ => &[],
    };
    if sp.contains(&name) {
        return Some("_sp");
    }
    // World at War zombies: the Ray Gun, the Wunderwaffe DG-2 and Der Riese's
    // Pack-a-Punched guns (the plain zombies guns are multiplayer's again).
    if namespace == N::T4
        && (name.starts_with("ray_gun") || name.starts_with("tesla_gun") || name.ends_with("_upgraded"))
        && name != "kar98k_scoped_zombie"
    {
        return Some("_zm");
    }
    None
}

/// COD4, WaW, MW2 or MW3's borrowed campaign, zombies and Special Ops
/// guns, walked from the zones in `asset_audio::*_EXTRA_ZONES`, kept and
/// renamed by `sp_extra_keep`. Their materials start from an empty
/// catalog: the match absorbs them after multiplayer's, whose same-named
/// materials win.
pub(super) fn walk_sp_extra_weapons(
    namespace: crate::AssetNamespace,
    progress: &LoadProgress,
) -> T5ExtraWeapons {
    use crate::AssetNamespace as N;
    let (tag, version, zones): (&str, u32, &[&str]) = match namespace {
        N::Iw3 => ("cod4 sp weapons", fastfile_iw3::ZONE_VERSION_PC, &asset_audio::IW3_EXTRA_ZONES),
        N::T4 => ("waw sp/zm weapons", fastfile_iw3::ZONE_VERSION_T4, &asset_audio::T4_EXTRA_ZONES),
        N::Iw5 => ("mw3 sp weapons", fastfile_iw5::ZONE_VERSION_PC, &asset_audio::IW5_EXTRA_ZONES),
        _ => return T5ExtraWeapons::empty(MaterialCatalog::default()),
    };
    if !asset_audio::sp_extra_weapons_enabled() {
        let mut out = T5ExtraWeapons::empty(MaterialCatalog::default());
        out.report.push(format!("{tag}: off (JMOD_SP_WEAPONS=0)"));
        return out;
    }
    let mut out = walk_extra_weapon_zones(tag, version, zones, progress, MaterialCatalog::default(), || {
        load_jobs::open(load_jobs::JobKind::ImageDecode).namespace(namespace.as_str())
    });
    let walked = out.weapons.len();
    let kept = out.weapons.keep_renamed(&|name| sp_extra_keep(namespace, name));
    let names: Vec<&str> = (1..=kept as u32).map(|id| out.weapons.name_of(id)).collect();
    let line = format!("{tag}: kept {kept} of {walked}: {}", names.join(" "));
    out.report.push(line);
    out
}

#[cfg(test)]
mod t5_extra_probe {
    /// `cargo test -p assets --lib t5_extra_weapon_probe -- --ignored --nocapture`
    /// with JMOD_GAMES set: what the extra BO1 zones give.
    #[test]
    #[ignore]
    fn t5_extra_weapon_probe() {
        let progress = super::LoadProgress::default();
        let walked = super::walk_t5_extra_weapon_zones(&progress, super::MaterialCatalog::default(), || {
            super::load_jobs::open(super::load_jobs::JobKind::ImageDecode).namespace("t5")
        });
        print_probe(&walked);
    }

    /// `JMOD_PROBE_VERSION=5 JMOD_PROBE_ZONES=killhouse,... cargo test -p assets --lib
    /// extra_weapon_probe -- --ignored --nocapture`: what any game's zones give.
    #[test]
    #[ignore]
    fn extra_weapon_probe() {
        let progress = super::LoadProgress::default();
        let version: u32 = std::env::var("JMOD_PROBE_VERSION").unwrap().parse().unwrap();
        let zones = std::env::var("JMOD_PROBE_ZONES").unwrap();
        let zones: Vec<&str> = zones.split(',').collect();
        let walked = super::walk_extra_weapon_zones("probe", version, &zones, &progress, super::MaterialCatalog::default(), || {
            super::load_jobs::open(super::load_jobs::JobKind::ImageDecode).namespace("probe")
        });
        print_probe(&walked);
    }

    fn print_probe(walked: &super::T5ExtraWeapons) {
        for line in &walked.report {
            eprintln!("{line}");
        }
        let names: Vec<&str> = (0..walked.weapons.len() as u32).map(|i| walked.weapons.name_of(i)).collect();
        eprintln!("{} weapons: {}", names.len(), names.join(" "));
        if std::env::var_os("JMOD_PROBE_ROWS").is_some() {
            for id in 0..walked.weapons.len() as u32 {
                let facts = walked.weapons.facts_of(id);
                eprintln!(
                    "row|{}|{}|{}|{}|{}|{}",
                    walked.weapons.name_of(id),
                    walked.weapons.gun_xmodel_of(id).unwrap_or("-"),
                    facts.map_or(-1, |f| f.weap_class),
                    facts.map_or(-1, |f| f.inventory_type),
                    facts.map_or(-1, |f| f.damage),
                    walked.weapons.display_name_key_of(id).unwrap_or("-"),
                );
            }
        }
        let show = std::env::var("JMOD_PROBE_WEAPONS").unwrap_or_default();
        for want in show.split(',').filter(|w| !w.is_empty()) {
            for id in 0..walked.weapons.len() as u32 {
                if walked.weapons.name_of(id) == want {
                    eprintln!("== {want}\n{:#?}\n{:#?}", walked.weapons.facts_of(id), walked.weapons.sounds_of(id));
                }
            }
        }
    }
}

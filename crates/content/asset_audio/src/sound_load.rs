use std::path::Path;
use std::sync::Arc;

use fastfile_iw4::{
    AssetLinkSink, AssetSink, AssetType, Ptr, ScriptStrings, ZoneStream, load_asset_at_observed,
    load_zone,
};

use crate::discover::{GamesRoot, find_runtime_zone, find_zone_file, find_zone_file_version};
use crate::sound_catalog::SoundCatalog;
use crate::zone::{ZoneMemory, open_zone_shared};
use crate::zone_sound::{ZoneSoundOrigin, ensure_zone_sound};
use crate::{AssetNamespace, ZoneGame};

pub fn namespace_for_zone(games: &GamesRoot, zone: &str) -> AssetNamespace {
    find_zone_file(games, zone)
        .ok()
        .and_then(|found| crate::zone_game_for_path(&found.path))
        .map(AssetNamespace::from_zone_game)
        .unwrap_or(AssetNamespace::Iw4)
}

struct SoundSink {
    catalog: SoundCatalog,
    walked: usize,
    stopped_at: Option<(usize, &'static str)>,
}

impl AssetSink for SoundSink {
    fn set_script_strings(&mut self, _strings: ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut ZoneStream<'_>,
        index: usize,
        ty: AssetType,
        slot: Ptr,
    ) -> fastfile_iw4::Result<()> {
        self.stopped_at = Some((index, ty.name()));
        load_asset_at_observed(s, ty, slot, self)?;
        self.walked += 1;
        self.stopped_at = None;
        Ok(())
    }
}

impl AssetLinkSink for SoundSink {
    fn loaded(
        &mut self,
        s: &ZoneStream<'_>,
        ty: AssetType,
        slot: Ptr,
        insert_slot: Option<Ptr>,
    ) -> fastfile_iw4::Result<()> {
        self.catalog.loaded(s, ty, slot, insert_slot)
    }

    fn alias(&mut self, ty: AssetType, slot: Ptr, target: Ptr) -> fastfile_iw4::Result<()> {
        self.catalog.alias(ty, slot, target)
    }

    fn capture_loaded_sound(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        pcm: Ptr,
        data_len: usize,
    ) -> fastfile_iw4::Result<()> {
        self.catalog.capture_loaded_sound(s, header, pcm, data_len)
    }

    fn bind_last_loaded_to_sound_file(&mut self, file: Ptr) -> fastfile_iw4::Result<()> {
        self.catalog.bind_last_loaded_to_sound_file(file)
    }

    fn bind_streamed_sound_file(
        &mut self,
        file: Ptr,
        dir: &str,
        name: &str,
    ) -> fastfile_iw4::Result<()> {
        self.catalog.bind_streamed_sound_file(file, dir, name)
    }

    fn capture_raw_file(
        &mut self,
        name: &str,
        data: &[u8],
        zlib_compressed: bool,
    ) -> fastfile_iw4::Result<()> {
        self.catalog.ingest_rawfile(name, data, zlib_compressed);
        Ok(())
    }

    fn capture_sound(
        &mut self,
        s: &ZoneStream<'_>,
        list: Ptr,
        count: usize,
        head: Option<Ptr>,
    ) -> fastfile_iw4::Result<()> {
        self.catalog.capture_sound(s, list, count, head)
    }

    fn capture_snd_curve(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw4::Result<()> {
        self.catalog.capture_snd_curve(s, header)
    }
}

pub fn load_sound_catalog(path: &Path) -> Result<SoundCatalog, String> {
    let image = open_zone_shared(path).map_err(|e| e.to_string())?;
    let header = image.header().map_err(|e| e.to_string())?;
    let mut memory = ZoneMemory::for_header(&header);
    let mut stream = memory.stream(&image.bytes).map_err(|e| e.to_string())?;
    let mut sink = SoundSink {
        catalog: SoundCatalog::default(),
        walked: 0,
        stopped_at: None,
    };
    sink.catalog
        .set_capture_zone(crate::ZoneOwner::from_zone_path(path));
    sink.catalog.set_capture_game(image.game);
    load_zone(&mut stream, &mut sink).map_err(|e| {
        format!(
            "sound catalog failed after {} assets at {:?}: {e}",
            sink.walked, sink.stopped_at
        )
    })?;
    sink.catalog.resolve_curve_knots();
    sink.catalog.resolve_ent_channels();
    sink.catalog.publish();
    Ok(sink.catalog)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundZoneGap {
    pub namespace: AssetNamespace,

    pub zone: String,
    pub reason: String,
}

#[derive(Default)]
pub struct LoadedSoundBank {
    pub catalog: SoundCatalog,
    pub gaps: Vec<SoundZoneGap>,
}

fn namespace_of_game(game: ZoneGame) -> AssetNamespace {
    AssetNamespace::from_zone_game(game)
}

pub(crate) fn walk_zone_sound(path: &Path) -> Result<SoundCatalog, String> {
    let game = crate::zone_game_for_path(path)
        .ok_or_else(|| format!("{} is not a readable IWff envelope", path.display()))?;
    match game {
        ZoneGame::Iw4 => load_sound_catalog(path),
        ZoneGame::Iw5 => crate::sound_load_iw5::load_sound_catalog_iw5(path),
        ZoneGame::T5 => crate::sound_load_t5::load_sound_catalog_t5(path),
        ZoneGame::T6 => Err(format!("{}: T6 sound banks are not read", path.display())),
        ZoneGame::Iw3 | ZoneGame::T4 => crate::sound_load_iw3::load_sound_catalog_iw3(path),
        ZoneGame::Nx1 => Err("NX1 sound requires the source audio adapter".into()),
        ZoneGame::Codol => load_sound_catalog(path),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Merge {
    Override,
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Absent {
    Skip,
    Gap,
}

struct SoundSource {
    namespace: AssetNamespace,
    name: &'static str,
    found: Result<std::path::PathBuf, String>,
    merge: Merge,
    absent: Absent,
}

/// BO1 zones whose weapons jmod borrows, read for those weapons' sounds.
pub const T5_EXTRA_SOUND_ZONES: [&str; 12] = [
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

/// COD4, WaW, MW2 and MW3 campaign, zombies and Special Ops zones whose
/// weapons jmod borrows (the Javelin, the Ray Gun, MW2's Dragunov): the
/// weapon walk reads them, and so does the sound bank, for those weapons'
/// sounds. `JMOD_SP_WEAPONS=0` leaves them out.
pub const IW3_EXTRA_ZONES: [&str; 3] = ["launchfacility_a", "scoutsniper", "airlift"];
pub const T4_EXTRA_ZONES: [&str; 2] = ["nazi_zombie_factory", "nazi_zombie_prototype"];
/// MW3: only the campaign AK-74u is borrowed (its smallest zone).
pub const IW5_EXTRA_ZONES: [&str; 1] = ["so_deltacamp"];
/// BO2 zombies zones whose own guns jmod borrows: Origins, Mob of the Dead,
/// TranZit, Buried and Die Rise.
pub const T6_EXTRA_ZONES: [&str; 5] = [
    "zm_tomb",
    "zm_prison",
    "zm_transit",
    "zm_buried",
    "zm_highrise",
];

pub fn sp_extra_weapons_enabled() -> bool {
    !std::env::var("JMOD_SP_WEAPONS").is_ok_and(|v| v == "0")
}

/// What CoD Online's Zombies maps sound like, on top of its other zones.
const CODOL_ZOMBIES_SOUND_ZONES: [&str; 2] = ["common_gametype_zm", "localized_common_gametype_zm"];
/// CoD Online's zones that hold its guns' sounds, its Chinese announcers and
/// its fighters' voices.
const CODOL_SOUND_ZONES: [&str; 4] = [
    "common_mp",
    "common_gametype_mp",
    "localized_common_mp",
    "localized_common_gametype_mp",
];

/// MW2's announcers and its fighters' lines, all in English: CoD Online has
/// its own, so a line it lacks stays silent there.
fn is_mw2_voice(alias: &str) -> bool {
    let rest = ["us_", "uk_", "ns_", "ru_", "pg_", "ab_"]
        .iter()
        .find_map(|faction| alias.strip_prefix(faction));
    rest.is_some_and(|rest| rest.starts_with("1mc_") || rest.starts_with("1_"))
        || alias.starts_with("generic_death_")
}

fn sound_sources(games: &GamesRoot, map: &Path) -> (Vec<SoundSource>, Vec<SoundSource>) {
    let runtime = |name: &'static str, merge, absent| SoundSource {
        namespace: AssetNamespace::Iw4,
        name,
        found: find_runtime_zone(games, map, name).map(|zone| zone.path),
        merge,
        absent,
    };
    let donor = |namespace, name: &'static str, version| SoundSource {
        namespace,
        name,
        found: find_zone_file_version(games, name, version).map(|zone| zone.path),
        merge: Merge::Missing,
        absent: Absent::Skip,
    };
    let before_map = vec![
        runtime("code_post_gfx_mp", Merge::Override, Absent::Skip),
        runtime("localized_code_post_gfx_mp", Merge::Override, Absent::Skip),
        runtime("patch_mp", Merge::Override, Absent::Skip),
        runtime("common_mp", Merge::Override, Absent::Gap),
        runtime("localized_common_mp", Merge::Override, Absent::Gap),
    ];
    let after_map = vec![
        // COD4 keeps its weapon and player sounds in localized_common_mp.
        donor(
            AssetNamespace::Iw3,
            "localized_common_mp",
            fastfile_iw3::ZONE_VERSION_PC,
        ),
        // WaW keeps its weapon sounds in common_mp.
        donor(
            AssetNamespace::T4,
            "common_mp",
            fastfile_iw3::ZONE_VERSION_T4,
        ),
        donor(
            AssetNamespace::Iw5,
            "common_mp",
            fastfile_iw5::ZONE_VERSION_PC,
        ),
        donor(
            AssetNamespace::Iw5,
            "localized_common_mp",
            fastfile_iw5::ZONE_VERSION_PC,
        ),
        donor(
            AssetNamespace::T5,
            "code_post_gfx_mp",
            fastfile_t5::ZONE_VERSION_PC,
        ),
        donor(
            AssetNamespace::T5,
            "common_mp",
            fastfile_t5::ZONE_VERSION_PC,
        ),
        donor(
            AssetNamespace::T5,
            "localized_common_mp",
            fastfile_t5::ZONE_VERSION_PC,
        ),
        donor(
            AssetNamespace::T6,
            "common_mp",
            fastfile_t6::ZONE_VERSION_PC,
        ),
    ];
    let mut after_map = after_map;
    // What a BO1 Zombies map says: its announcer and the four.
    if crate::zone_game_for_path(map) == Some(ZoneGame::T5)
        && let Some(stem) = map.file_stem().and_then(|s| s.to_str())
        && stem.starts_with("zombie_")
    {
        // One short name a map, kept for the run.
        let name: &'static str = Box::leak(format!("en_{stem}").into_boxed_str());
        after_map.push(donor(AssetNamespace::T5, name, fastfile_t5::ZONE_VERSION_PC));
    }
    // BO1's zombies and campaign guns' sounds, from the zones their weapons
    // come from (unless `JMOD_T5_EXTRA_WEAPONS=0` leaves those guns out).
    if !std::env::var("JMOD_T5_EXTRA_WEAPONS").is_ok_and(|v| v == "0") {
        for zone in T5_EXTRA_SOUND_ZONES {
            after_map.push(donor(
                AssetNamespace::T5,
                zone,
                fastfile_t5::ZONE_VERSION_PC,
            ));
        }
    }
    if sp_extra_weapons_enabled() {
        for zone in IW3_EXTRA_ZONES {
            after_map.push(donor(
                AssetNamespace::Iw3,
                zone,
                fastfile_iw3::ZONE_VERSION_PC,
            ));
        }
        for zone in T4_EXTRA_ZONES {
            after_map.push(donor(
                AssetNamespace::T4,
                zone,
                fastfile_iw3::ZONE_VERSION_T4,
            ));
        }
        for zone in IW5_EXTRA_ZONES {
            after_map.push(donor(
                AssetNamespace::Iw5,
                zone,
                fastfile_iw5::ZONE_VERSION_PC,
            ));
        }
        for zone in T6_EXTRA_ZONES {
            after_map.push(donor(
                AssetNamespace::T6,
                zone,
                fastfile_t6::ZONE_VERSION_PC,
            ));
        }
    }
    // CoD Online's guns keep their own namespace, and their sounds are
    // in CoD Online's common zones (MW2's same-named ones are the fallback).
    if crate::zone_game_for_path(map) == Some(ZoneGame::Codol) || diag::edition::loads_codol_guns() {
        // The Zombies maps' own common zones first.
        let zombies: &[&str] = if asset_transport::codol::is_zombies_map(map) { &CODOL_ZOMBIES_SOUND_ZONES } else { &[] };
        for zone in zombies.iter().copied().chain(CODOL_SOUND_ZONES) {
            after_map.push(donor(
                AssetNamespace::Codol,
                zone,
                crate::zone_version(ZoneGame::Codol),
            ));
        }
    }
    (before_map, after_map)
}

pub struct SoundSources {
    before_map: SoundCatalog,
    after_map: Vec<(SoundSource, Arc<SoundCatalog>)>,
    gaps: Vec<SoundZoneGap>,
}

fn origin_label(origin: ZoneSoundOrigin) -> String {
    match origin {
        ZoneSoundOrigin::Shared(walk) => format!("{walk} walk"),
        ZoneSoundOrigin::AudioOnly => "audio-only walk".to_owned(),
    }
}

pub fn gather_sound_sources(games: &GamesRoot, map: &Path) -> SoundSources {
    let (before, after) = sound_sources(games, map);
    let mut sources = SoundSources {
        before_map: SoundCatalog::default(),
        after_map: Vec::new(),
        gaps: Vec::new(),
    };
    for source in before {
        if let Some(catalog) = sources.take(&source) {
            sources.before_map.absorb_unresolved((*catalog).clone());
        }
    }
    for source in after {
        if let Some(catalog) = sources.take(&source) {
            sources.after_map.push((source, catalog));
        }
    }
    sources
}

impl SoundSources {
    fn take(&mut self, source: &SoundSource) -> Option<Arc<SoundCatalog>> {
        let path = match &source.found {
            Ok(path) => path,
            Err(error) => {
                match source.absent {
                    Absent::Skip => diag::info!(
                        Zone,
                        "sound bank: {} {} missing ({error})",
                        source.namespace.as_str(),
                        source.name
                    ),
                    Absent::Gap => self.gap(source.namespace, source.name, error.clone()),
                }
                return None;
            }
        };
        let (catalog, origin) = ensure_zone_sound(path);
        match catalog {
            Ok(catalog) => {
                diag::info!(
                    Zone,
                    "sound bank: {} {} from the {} — {} aliases {} loaded",
                    source.namespace.as_str(),
                    source.name,
                    origin_label(origin),
                    catalog.sounds.len(),
                    catalog.loaded.len()
                );
                Some(catalog)
            }
            Err(error) => {
                self.gap(source.namespace, source.name, error);
                None
            }
        }
    }

    fn gap(&mut self, namespace: AssetNamespace, zone: &str, reason: String) {
        self.gaps.push(SoundZoneGap {
            namespace,
            zone: zone.to_owned(),
            reason,
        });
    }
}

pub fn compose_sound_bank(
    sources: SoundSources,
    zone: &str,
    namespace: AssetNamespace,
    map: Result<SoundCatalog, String>,
) -> LoadedSoundBank {
    let SoundSources {
        before_map,
        after_map,
        gaps,
    } = sources;
    let mut bank = LoadedSoundBank {
        catalog: before_map,
        gaps,
    };
    let has_codol = after_map
        .iter()
        .any(|(source, _)| source.namespace == AssetNamespace::Codol);
    let map_names = match &map {
        Ok(map) if has_codol => map
            .sounds
            .iter()
            .map(|sound| sound.name.to_ascii_lowercase())
            .collect(),
        _ => std::collections::HashSet::new(),
    };
    match map {
        Ok(map) => {
            diag::info!(
                Zone,
                "sound bank: map zone {zone} ({}) — {} rawfiles, {} aliases",
                namespace.as_str(),
                map.rawfiles.len(),
                map.sounds.len()
            );
            match namespace {
                AssetNamespace::Iw4 => bank.catalog.absorb_unresolved(map),
                _ => bank.catalog.absorb_missing_aliases_unresolved(map),
            }
        }
        Err(error) => bank.gap(namespace, zone, error),
    }
    for (source, catalog) in after_map {
        let catalog = (*catalog).clone();
        match source.merge {
            Merge::Override => bank.catalog.absorb_unresolved(catalog),
            Merge::Missing => bank.catalog.absorb_missing_aliases_unresolved(catalog),
        }
    }
    bank.catalog.finalize();
    if has_codol && diag::edition::is_cod_online() {
        let count = bank.catalog.stand_in(
            AssetNamespace::Codol,
            AssetNamespace::Iw4,
            &map_names,
            is_mw2_voice,
        );
        diag::info!(Zone, "sound bank: {count} of CoD Online's own sounds stand in for MW2's");
    }
    for gap in &bank.gaps {
        diag::warn!(
            Zone,
            "sound bank gap: {} `{}` — {}",
            gap.namespace.as_str(),
            gap.zone,
            gap.reason
        );
    }
    bank
}

pub fn load_mp_sound_bank(games: &GamesRoot, zone: &str) -> Result<LoadedSoundBank, String> {
    let zone_ff = find_zone_file(games, zone)?;
    let sources = gather_sound_sources(games, &zone_ff.path);
    let namespace =
        crate::zone_game_for_path(&zone_ff.path).map_or(AssetNamespace::Iw4, namespace_of_game);
    let (map, _) = ensure_zone_sound(&zone_ff.path);
    let map = map.map(|catalog| (*catalog).clone());
    Ok(compose_sound_bank(sources, zone, namespace, map))
}

impl LoadedSoundBank {
    fn gap(&mut self, namespace: AssetNamespace, zone: &str, reason: String) {
        self.gaps.push(SoundZoneGap {
            namespace,
            zone: zone.to_owned(),
            reason,
        });
    }

    pub fn gap_lines(&self) -> Vec<String> {
        self.gaps
            .iter()
            .map(|g| {
                format!(
                    "sound bank gap: {} `{}` — {}",
                    g.namespace.as_str(),
                    g.zone,
                    g.reason
                )
            })
            .collect()
    }
}

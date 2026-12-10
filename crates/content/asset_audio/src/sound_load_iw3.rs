//! COD4 (IW3) sound capture: `snd_alias_list_t` rows (92 bytes, OpenAssetTools'
//! IW3 header) and `LoadedSound`s, whose MSS header is MW2's. Streamed rows
//! name a file in the COD4 IWDs.

use std::collections::HashMap;
use std::path::Path;

use crate::sound_catalog::{
    CapturedAlias, CapturedSndCurve, CapturedSound, LoadedSoundPcm, SoundCatalog,
};
use crate::{ZoneGame, ZoneOwner};
use fastfile_iw3::{
    AssetLinkSink, AssetSink, AssetType, Ptr, Result, ScriptStrings, ZonePtr, ZoneStream,
    load_asset_at_observed, load_zone,
};

const SND_ALIAS: usize = 92;
/// WaW's `snd_alias_t`.
const SND_ALIAS_T4: usize = 184;
const SAT_LOADED: u8 = 1;
const SAT_STREAMED: u8 = 2;

#[derive(Default)]
struct Iw3SoundCapture {
    catalog: SoundCatalog,
    last_loaded_name: Option<String>,
    last_curve_name: Option<String>,
    /// Asset-pointer slots (and insert slots) -> the loaded sound they name.
    loaded_by_slot: HashMap<(u8, u32), String>,
    curve_by_slot: HashMap<(u8, u32), String>,
    walked: usize,
}

fn key(p: Ptr) -> (u8, u32) {
    (p.block, p.offset)
}

fn name_at(s: &ZoneStream<'_>, parent: Ptr, field: usize) -> Option<String> {
    match s.ptr_at(parent, field).ok()? {
        ZonePtr::Offset(q) => s
            .cstr(s.resolve_alias(q))
            .ok()
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

impl AssetSink for Iw3SoundCapture {
    fn set_script_strings(&mut self, _strings: ScriptStrings) {}

    fn load_asset(
        &mut self,
        s: &mut ZoneStream<'_>,
        _index: usize,
        ty: AssetType,
        slot: Ptr,
    ) -> Result<()> {
        load_asset_at_observed(s, ty, slot, self)?;
        self.walked += 1;
        Ok(())
    }
}

impl AssetLinkSink for Iw3SoundCapture {
    fn loaded(
        &mut self,
        _s: &ZoneStream<'_>,
        ty: AssetType,
        slot: Ptr,
        insert_slot: Option<Ptr>,
    ) -> Result<()> {
        let (map, name) = match ty {
            AssetType::LoadedSound => (&mut self.loaded_by_slot, self.last_loaded_name.clone()),
            AssetType::SoundCurve => (&mut self.curve_by_slot, self.last_curve_name.clone()),
            _ => return Ok(()),
        };
        if let Some(name) = name {
            map.insert(key(slot), name.clone());
            if let Some(insert) = insert_slot {
                map.insert(key(insert), name);
            }
        }
        Ok(())
    }

    fn alias(&mut self, ty: AssetType, slot: Ptr, target: Ptr) -> Result<()> {
        let map = match ty {
            AssetType::LoadedSound => &mut self.loaded_by_slot,
            AssetType::SoundCurve => &mut self.curve_by_slot,
            _ => return Ok(()),
        };
        if let Some(name) = map.get(&key(target)).cloned() {
            map.insert(key(slot), name);
        }
        Ok(())
    }

    fn capture_raw_file(&mut self, name: &str, data: &[u8]) -> Result<()> {
        self.catalog.ingest_rawfile(name, data, false);
        Ok(())
    }

    fn capture_loaded_sound(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        data: Ptr,
        len: usize,
    ) -> Result<()> {
        let name = name_at(s, header, 0).unwrap_or_default();
        self.last_loaded_name = (!name.is_empty()).then(|| name.clone());
        if name.is_empty() {
            self.catalog.capture_gaps += 1;
            return Ok(());
        }
        let Ok(pcm) = s.slice_at(data, 0, len) else {
            return Ok(());
        };
        // WaW keeps each loaded sound as its whole .wav file.
        if s.shape() == fastfile_iw3::ZoneShape::T4 {
            self.catalog.ingest_loaded(LoadedSoundPcm {
                name,
                game: ZoneGame::T4,
                format: crate::sound_catalog::LOADED_RIFF_FILE,
                pcm: pcm.to_vec().into(),
                zone: self.catalog.capture_zone_for_ingest(),
                ..Default::default()
            });
            return Ok(());
        }
        self.catalog.ingest_loaded(LoadedSoundPcm {
            name,
            game: ZoneGame::Iw3,
            format: s.i32_at(header, 4).unwrap_or(0),
            rate: s.u32_at(header, 16).unwrap_or(0),
            bits: s.i32_at(header, 20).unwrap_or(0),
            channels: s.i32_at(header, 24).unwrap_or(0),
            samples: s.u32_at(header, 28).unwrap_or(0),
            block_size: s.u32_at(header, 32).unwrap_or(0),
            pcm: pcm.to_vec().into(),
            zone: self.catalog.capture_zone_for_ingest(),
            ..Default::default()
        });
        Ok(())
    }

    fn capture_snd_curve(&mut self, s: &ZoneStream<'_>, header: Ptr) -> Result<()> {
        let name = name_at(s, header, 0).unwrap_or_default();
        let count = (s.i32_at(header, 4).unwrap_or(0).max(0) as usize).min(8);
        let knots = (0..count)
            .map(|i| {
                let off = 8 + i * 8;
                (
                    s.f32_at(header, off).unwrap_or(0.0),
                    s.f32_at(header, off + 4).unwrap_or(0.0),
                )
            })
            .collect();
        self.last_curve_name = (!name.is_empty()).then(|| name.clone());
        if !name.is_empty() {
            self.catalog.ingest_curve(CapturedSndCurve { name, knots });
        }
        Ok(())
    }

    fn capture_sound(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        head: Option<Ptr>,
        count: usize,
    ) -> Result<()> {
        let Some(name) = name_at(s, header, 0) else {
            self.catalog.capture_gaps += 1;
            return Ok(());
        };
        let Some(head) = head else {
            return Ok(());
        };
        let t4 = s.shape() == fastfile_iw3::ZoneShape::T4;
        let aliases = (0..count)
            .map(|i| {
                if t4 {
                    self.capture_alias_row_t4(s, head.at(i * SND_ALIAS_T4))
                } else {
                    self.capture_alias_row(s, head.at(i * SND_ALIAS))
                }
            })
            .collect();
        self.catalog.ingest_sound(CapturedSound {
            name,
            aliases,
            game: if t4 { ZoneGame::T4 } else { ZoneGame::Iw3 },
            zone: self.catalog.capture_zone_for_ingest(),
        });
        Ok(())
    }
}

impl Iw3SoundCapture {
    /// One WaW `snd_alias_t` (184 bytes, OpenAssetTools' T4 header). Its
    /// falloff curves and speaker map are indices, not pointers; they are
    /// left to the defaults.
    fn capture_alias_row_t4(&self, s: &ZoneStream<'_>, row: Ptr) -> CapturedAlias {
        use crate::asset_graph::{AssetEdge, AssetEdgeReason};
        let f32_at = |off| s.f32_at(row, off).unwrap_or(0.0);
        let file = match s.ptr_at(row, 20).ok() {
            Some(ZonePtr::Offset(p)) => Some(s.resolve_alias(p)),
            _ => None,
        };
        let file_type = file.and_then(|file| s.u8_at(file, 0).ok());
        let file_exists = file.and_then(|file| s.u8_at(file, 1).ok());
        let mut loaded_name = None;
        let mut streamed = None;
        match (file, file_type) {
            (Some(file), Some(SAT_LOADED)) => {
                let slot = file.at(4);
                loaded_name = self.loaded_by_slot.get(&key(slot)).cloned().or_else(|| {
                    match s.ptr_at(slot, 0).ok() {
                        Some(ZonePtr::Offset(q)) => self
                            .loaded_by_slot
                            .get(&key(q))
                            .or_else(|| self.loaded_by_slot.get(&key(s.resolve_alias(q))))
                            .cloned(),
                        _ => None,
                    }
                });
            }
            (Some(file), Some(SAT_STREAMED)) => {
                // StreamFileName { hash, dir, name } after the type bytes.
                let dir = name_at(s, file, 8).unwrap_or_default();
                if let Some(name) = name_at(s, file, 12) {
                    streamed = Some((dir, name));
                }
            }
            _ => {}
        }
        let loaded = match (&loaded_name, file_type) {
            (Some(_), _) => AssetEdge::Unresolved(AssetEdgeReason::CatalogMiss),
            (None, Some(SAT_LOADED)) => {
                AssetEdge::Unresolved(AssetEdgeReason::TempFieldNotAliasable)
            }
            _ => AssetEdge::Absent,
        };
        let file_name = loaded_name.clone().or_else(|| {
            streamed.as_ref().map(|(dir, name)| {
                if dir.is_empty() {
                    name.clone()
                } else {
                    format!("{dir}/{name}")
                }
            })
        });
        CapturedAlias {
            alias_name: name_at(s, row, 0).unwrap_or_default(),
            subtitle: name_at(s, row, 8),
            secondary: name_at(s, row, 12),
            chain: name_at(s, row, 16),
            mixer_group: None,
            loaded_name,
            loaded,
            streamed,
            file_type,
            file_exists,
            file_name,
            file_u: None,
            file_u_ptr: None,
            file_u_deref: None,
            sequence: s.i32_at(row, 24).unwrap_or(0),
            vol_min: f32_at(28),
            vol_max: f32_at(32),
            pitch_min: f32_at(36),
            pitch_max: f32_at(40),
            dist_min: f32_at(44),
            dist_max: f32_at(48),
            velocity_min: 0.0,
            flags: s.u32_at(row, 132).ok(),
            slave_percentage: f32_at(56),
            probability: s.f32_at(row, 60).unwrap_or(1.0),
            lfe_percentage: f32_at(64),
            center_percentage: f32_at(68),
            start_delay: s.i32_at(row, 124).unwrap_or(0),
            volume_falloff: None,
            t5_distance_curves: None,
            envelop_min: f32_at(72),
            envelop_max: f32_at(76),
            envelop_percentage: f32_at(80),
            speaker_map: None,
            limit_count: None,
            entity_limit_count: s.u32_at(row, 160).ok().map(|n| n.min(255) as u8),
        }
    }

    fn capture_alias_row(&self, s: &ZoneStream<'_>, row: Ptr) -> CapturedAlias {
        use crate::asset_graph::{AssetEdge, AssetEdgeReason};
        let f32_at = |off| s.f32_at(row, off).unwrap_or(0.0);
        let file = match s.ptr_at(row, 16).ok() {
            Some(ZonePtr::Offset(p)) => Some(s.resolve_alias(p)),
            _ => None,
        };
        let file_type = file.and_then(|file| s.u8_at(file, 0).ok());
        let file_exists = file.and_then(|file| s.u8_at(file, 1).ok());
        let mut loaded_name = None;
        let mut streamed = None;
        match (file, file_type) {
            (Some(file), Some(SAT_LOADED)) => {
                let slot = file.at(4);
                loaded_name = self.loaded_by_slot.get(&key(slot)).cloned().or_else(|| {
                    match s.ptr_at(slot, 0).ok() {
                        Some(ZonePtr::Offset(q)) => self
                            .loaded_by_slot
                            .get(&key(q))
                            .or_else(|| self.loaded_by_slot.get(&key(s.resolve_alias(q))))
                            .cloned(),
                        _ => None,
                    }
                });
            }
            (Some(file), Some(SAT_STREAMED)) => {
                let dir = name_at(s, file, 4).unwrap_or_default();
                if let Some(name) = name_at(s, file, 8) {
                    streamed = Some((dir, name));
                }
            }
            _ => {}
        }
        let null_wav = loaded_name.as_deref().is_some_and(|n| {
            n.rsplit(['/', '\\'])
                .next()
                .unwrap_or(n)
                .eq_ignore_ascii_case("null.wav")
        });
        let loaded = match (&loaded_name, file_type) {
            (Some(_), _) if null_wav => AssetEdge::Absent,
            (Some(_), _) => AssetEdge::Unresolved(AssetEdgeReason::CatalogMiss),
            (None, Some(SAT_LOADED)) => {
                AssetEdge::Unresolved(AssetEdgeReason::TempFieldNotAliasable)
            }
            _ => AssetEdge::Absent,
        };
        let file_name = loaded_name.clone().or_else(|| {
            streamed.as_ref().map(|(dir, name)| {
                if dir.is_empty() {
                    name.clone()
                } else {
                    format!("{dir}/{name}")
                }
            })
        });
        let volume_falloff = self
            .curve_by_slot
            .get(&key(row.at(72)))
            .cloned()
            .or_else(|| match s.ptr_at(row, 72).ok() {
                Some(ZonePtr::Offset(q)) => self
                    .curve_by_slot
                    .get(&key(q))
                    .or_else(|| self.curve_by_slot.get(&key(s.resolve_alias(q))))
                    .cloned(),
                _ => None,
            })
            .and_then(|name| self.catalog.curves.get(&name).cloned());
        let speaker_map = match s.ptr_at(row, 88).ok() {
            Some(ZonePtr::Offset(p)) => name_at(s, s.resolve_alias(p), 4),
            _ => None,
        };
        CapturedAlias {
            alias_name: name_at(s, row, 0).unwrap_or_default(),
            subtitle: name_at(s, row, 4),
            secondary: name_at(s, row, 8),
            chain: name_at(s, row, 12),
            mixer_group: None,
            loaded_name,
            loaded,
            streamed,
            file_type,
            file_exists,
            file_name,
            file_u: None,
            file_u_ptr: None,
            file_u_deref: None,
            sequence: s.i32_at(row, 20).unwrap_or(0),
            vol_min: f32_at(24),
            vol_max: f32_at(28),
            pitch_min: f32_at(32),
            pitch_max: f32_at(36),
            dist_min: f32_at(40),
            dist_max: f32_at(44),
            velocity_min: 0.0,
            flags: s.u32_at(row, 48).ok(),
            slave_percentage: f32_at(52),
            probability: s.f32_at(row, 56).unwrap_or(1.0),
            lfe_percentage: f32_at(60),
            center_percentage: f32_at(64),
            start_delay: s.i32_at(row, 68).unwrap_or(0),
            volume_falloff,
            t5_distance_curves: None,
            envelop_min: f32_at(76),
            envelop_max: f32_at(80),
            envelop_percentage: f32_at(84),
            speaker_map,
            limit_count: None,
            entity_limit_count: None,
        }
    }
}

/// Every sound alias and loaded sound in a COD4 zone.
pub fn load_sound_catalog_iw3(path: &Path) -> std::result::Result<SoundCatalog, String> {
    let image = crate::zone::open_zone_shared(path).map_err(|e| e.to_string())?;
    let header = image.iw3_header().map_err(|e| e.to_string())?;
    let mut memory = crate::zone::Iw3ZoneMemory::for_header(&header);
    let mut stream = memory.stream(&image.bytes).map_err(|e| e.to_string())?;
    let mut capture = Iw3SoundCapture::default();
    capture
        .catalog
        .set_capture_zone(ZoneOwner::from_zone_path(path));
    // WaW zones share this walk; their sounds belong to WaW's namespace.
    capture.catalog.set_capture_game(if header.shape == fastfile_iw3::ZoneShape::T4 {
        ZoneGame::T4
    } else {
        ZoneGame::Iw3
    });
    if let Err(error) = load_zone(&mut stream, &mut capture) {
        diag::info!(
            Zone,
            "iw3 sound catalog: {} stopped after {} assets: {error}",
            path.display(),
            capture.walked
        );
    }
    let mut catalog = capture.catalog;
    catalog.resolve_loaded_edges();
    catalog.resolve_curve_knots();
    catalog.publish();
    Ok(catalog)
}


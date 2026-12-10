use std::collections::{HashMap, HashSet};
use std::path::Path;

use asset_audio::{CapturedAlias, CapturedSndCurve, CapturedSound, LoadedSoundPcm, SoundCatalog};
use asset_core::{ZoneGame, ZoneOwner};
use fastfile_nx1::{MaterialSink, Ptr, StreamResult, ZonePtr, ZoneStream};

pub(super) fn load(root: &Path, wanted: HashSet<String>) -> Result<(SoundCatalog, String), String> {
    let mut captures = HashMap::new();
    let mut curve_definitions = HashMap::new();
    for stem in [
        "code_post_gfx_mp",
        "common_sound_nx1_mp",
        "common_sound_nx1_lunar_mp",
        "common_sound_nx1",
        "common_sound_iw4_mp",
    ] {
        let path = root.join(format!("{stem}.ffm"));
        if !path.is_file() {
            continue;
        }
        let image = asset_transport::open_nx1_zone(&path).map_err(|e| e.to_string())?;
        let header = image.header().map_err(|e| e.to_string())?;
        let needed = {
            let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 256 * 1024 * 1024)
                .map_err(|e| e.to_string())?;
            let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
            let mut aliases = AliasDependencies::default();
            fastfile_nx1::load_shared_prefix(&mut stream, &mut aliases)
                .map_err(|e| format!("NX1 sound references {stem}: {e:?}"))?;
            let mut needed = wanted.clone();
            let mut pending: Vec<_> = wanted.iter().cloned().collect();
            while let Some(name) = pending.pop() {
                if let Some(parent) = aliases.parents.get(&name) {
                    if needed.insert(parent.clone()) {
                        pending.push(parent.clone());
                    }
                }
            }
            needed
        };
        let mut memory = asset_transport::Nx1ZoneMemory::for_header(&header, 256 * 1024 * 1024)
            .map_err(|e| e.to_string())?;
        let mut stream = memory.stream(&image.bytes).map_err(|e| format!("{e:?}"))?;
        let mut capture = Capture {
            wanted: &needed,
            items: HashMap::new(),
            files: HashMap::new(),
            curves: HashMap::new(),
            curve_definitions: std::mem::take(&mut curve_definitions),
            bytes: 0,
            error: None,
        };
        fastfile_nx1::load_shared_prefix(&mut stream, &mut capture)
            .map_err(|e| format!("NX1 sound {stem}: {e:?}"))?;
        if let Some(error) = capture.error {
            return Err(error);
        }
        curve_definitions = capture.curve_definitions;
        captures.extend(
            capture
                .items
                .into_iter()
                .filter(|(name, _)| wanted.contains(name)),
        );
    }
    let owner = ZoneOwner::intern("nx1_weapon");
    let mut catalog = SoundCatalog::default();
    catalog.set_capture_game(ZoneGame::Nx1);
    catalog.set_capture_zone(owner);
    let mut bytes = 0;
    for (name, item) in captures {
        let pcm = asset_audio::decode_xma_wave(&item.wave, item.channels, item.rate)
            .map_err(|e| format!("NX1 sound {name}: {e}"))?;
        bytes += pcm.len();
        if bytes > 48 * 1024 * 1024 {
            return Err("NX1 weapon PCM budget exceeded".into());
        }
        let samples = pcm.len() / (2 * item.channels as usize);
        let mut loaded = LoadedSoundPcm::captured(
            name.clone(),
            asset_audio::MSS_PCM,
            item.rate,
            item.channels as i32,
            pcm,
            Vec::new(),
        );
        loaded.game = ZoneGame::Nx1;
        loaded.zone = owner;
        loaded.samples = samples as u32;
        catalog.ingest_loaded(loaded);
        catalog.ingest_sound(CapturedSound {
            name,
            aliases: vec![item.alias],
            game: ZoneGame::Nx1,
            zone: owner,
        });
    }
    catalog.resolve_loaded_edges();
    catalog.publish();
    let mut missing = wanted
        .into_iter()
        .filter(|name| {
            catalog
                .index_in(asset_core::AssetNamespace::Nx1, name)
                .is_none()
        })
        .collect::<Vec<_>>();
    missing.sort();
    let report = format!(
        "NX1 weapon audio: {} source aliases, {bytes} decoded bytes; unavailable aliases: {}",
        catalog.sounds.len(),
        missing.join(", ")
    );
    Ok((catalog, report))
}

#[derive(Default)]
struct AliasDependencies {
    slots: HashMap<Ptr, String>,
    parents: HashMap<String, String>,
}

impl MaterialSink for AliasDependencies {
    fn sound_alias(&mut self, s: &ZoneStream<'_>, alias: Ptr) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(alias, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?.to_owned();
        let slot = alias.at(20);
        if let ZonePtr::Offset(target) = s.ptr_at(slot, 0)? {
            if let Some(parent) = self.slots.get(&target) {
                self.parents.insert(name.clone(), parent.clone());
            }
        }
        self.slots.insert(slot, name);
        Ok(())
    }
}

#[derive(Clone)]
struct Encoded {
    wave: Vec<u8>,
    channels: u32,
    rate: u32,
    alias: CapturedAlias,
}

struct Capture<'a> {
    wanted: &'a HashSet<String>,
    items: HashMap<String, Encoded>,
    files: HashMap<Ptr, String>,
    curves: HashMap<Ptr, CapturedSndCurve>,
    curve_definitions: HashMap<String, CapturedSndCurve>,
    bytes: usize,
    error: Option<String>,
}

impl MaterialSink for Capture<'_> {
    fn sound_curve_asset(
        &mut self,
        s: &ZoneStream<'_>,
        slot: Ptr,
        insert: Option<Ptr>,
        body: Ptr,
    ) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(body, 0)? else {
            return Ok(());
        };
        let name = s
            .cstr(s.resolve_alias(name))?
            .trim_start_matches(',')
            .to_owned();
        let count = usize::from(s.u16_at(body, 4)?);
        if count > 16 {
            return Err(fastfile_nx1::StreamError::MissingGeometry);
        }
        let mut knots = Vec::with_capacity(count);
        for index in 0..count {
            let x = s.f32_at(body, 8 + index * 8)?;
            let y = s.f32_at(body, 12 + index * 8)?;
            if !x.is_finite()
                || !y.is_finite()
                || knots.last().is_some_and(|&(previous, _)| x < previous)
            {
                return Err(fastfile_nx1::StreamError::MissingGeometry);
            }
            knots.push((x, y));
        }
        let curve = if knots.is_empty() {
            let Some(curve) = self.curve_definitions.get(&name).cloned() else {
                self.curves.remove(&slot);
                self.curves.remove(&body);
                if let Some(insert) = insert {
                    self.curves.remove(&insert);
                }
                return Ok(());
            };
            curve
        } else {
            let curve = CapturedSndCurve { name, knots };
            self.curve_definitions
                .insert(curve.name.clone(), curve.clone());
            curve
        };
        self.curves.insert(body, curve.clone());
        self.curves.insert(slot, curve.clone());
        if let Some(insert) = insert {
            self.curves.insert(insert, curve);
        }
        Ok(())
    }
    fn sound_curve_alias(&mut self, slot: Ptr, target: Ptr) -> StreamResult<()> {
        if let Some(curve) = self.curves.get(&target).cloned() {
            self.curves.insert(slot, curve);
        }
        Ok(())
    }

    fn sound_alias(&mut self, s: &ZoneStream<'_>, alias: Ptr) -> StreamResult<()> {
        let ZonePtr::Offset(p) = s.ptr_at(alias, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(p))?;
        if !self.wanted.contains(name) {
            return Ok(());
        }
        let curve = self.curves.get(&alias.at(80)).cloned();
        if let Some(item) = self.items.get_mut(name) {
            item.alias = read_alias(s, alias, name, curve.clone())?;
        }
        let slot = alias.at(20);
        match s.ptr_at(slot, 0)? {
            ZonePtr::Following | ZonePtr::Insert => {
                if self.items.contains_key(name) {
                    self.files.insert(slot, name.to_owned());
                }
            }
            ZonePtr::Offset(target) => {
                if let Some(mut item) = self
                    .files
                    .get(&target)
                    .and_then(|name| self.items.get(name))
                    .cloned()
                {
                    item.alias = read_alias(s, alias, name, curve)?;
                    self.items.insert(name.to_owned(), item);
                    self.files.insert(slot, name.to_owned());
                }
            }
            ZonePtr::Null => {}
        }
        Ok(())
    }
    fn loaded_sound(
        &mut self,
        s: &ZoneStream<'_>,
        alias: Ptr,
        _: Ptr,
        loaded: Ptr,
    ) -> StreamResult<()> {
        let ZonePtr::Offset(name) = s.ptr_at(alias, 0)? else {
            return Ok(());
        };
        let name = s.cstr(s.resolve_alias(name))?;
        if !self.wanted.contains(name) || self.items.contains_key(name) {
            return Ok(());
        }
        let size = s.u32_at(loaded, 8)? as usize;
        let channels = u32::from(s.u16_at(loaded, 14)?);
        let rate = s.u32_at(loaded, 16)?;
        if size == 0 {
            return Ok(());
        }
        if s.u16_at(loaded, 12)? != 0x166
            || !(1..=2).contains(&channels)
            || !(8_000..=96_000).contains(&rate)
            || size > 8 * 1024 * 1024
            || self.bytes + size > 16 * 1024 * 1024
        {
            self.error = Some(format!(
                "NX1 sound {name}: unsupported format or encoded budget"
            ));
            return Ok(());
        }
        let ZonePtr::Offset(data) = s.ptr_at(loaded, 4)? else {
            return Ok(());
        };
        let mut format = s.slice_at(loaded, 12, 52)?.to_vec();
        for (offset, count) in [
            (0, 2),
            (2, 2),
            (4, 4),
            (8, 4),
            (12, 2),
            (14, 2),
            (16, 2),
            (18, 2),
            (20, 4),
            (24, 4),
            (28, 4),
            (32, 4),
            (36, 4),
            (40, 4),
            (44, 4),
            (50, 2),
        ] {
            format[offset..offset + count].reverse();
        }
        let mut wave = Vec::with_capacity(size + 80);
        wave.extend_from_slice(b"RIFF");
        wave.extend_from_slice(&(size as u32 + 72).to_le_bytes());
        wave.extend_from_slice(b"WAVEfmt ");
        wave.extend_from_slice(&52u32.to_le_bytes());
        wave.extend(format);
        wave.extend_from_slice(b"data");
        wave.extend_from_slice(&(size as u32).to_le_bytes());
        wave.extend_from_slice(s.slice_at(s.resolve_alias(data), 0, size)?);
        let alias = read_alias(s, alias, name, None)?;
        self.bytes += size;
        self.items.insert(
            name.to_owned(),
            Encoded {
                wave,
                channels,
                rate,
                alias,
            },
        );
        Ok(())
    }
}

fn read_alias(
    s: &ZoneStream<'_>,
    alias: Ptr,
    name: &str,
    volume_falloff: Option<CapturedSndCurve>,
) -> StreamResult<CapturedAlias> {
    let floats = [28, 32, 36, 40, 44, 48, 64].map(|offset| s.f32_at(alias, offset));
    let [v0, v1, p0, p1, d0, d1, probability] = floats;
    let values = [v0?, v1?, p0?, p1?, d0?, d1?, probability?];
    if values.iter().any(|v| !v.is_finite()) || values[2] <= 0.0 || values[3] <= 0.0 {
        return Err(fastfile_nx1::StreamError::MissingGeometry);
    }
    Ok(CapturedAlias {
        alias_name: name.to_owned(),
        loaded_name: Some(name.to_owned()),
        file_type: Some(1),
        file_exists: Some(1),
        file_name: Some(name.to_owned()),
        flags: Some(0x80 | (s.u32_at(alias, 56)? & 1)),
        vol_min: values[0],
        vol_max: values[1],
        pitch_min: values[2],
        pitch_max: values[3],
        dist_min: values[4],
        dist_max: values[5],
        probability: values[6],
        start_delay: s.i32_at(alias, 76)?,
        volume_falloff,
        ..Default::default()
    })
}

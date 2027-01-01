use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::sound_catalog::{CapturedAlias, CapturedSound, LoadedSoundPcm, MSS_PCM, SoundCatalog};
use crate::{ZoneGame, ZoneOwner};
use asset_transport::{SAB_FORMAT_FLAC, SAB_FORMAT_PCMS16, SoundAssetBank, snd_hash_name};
use fastfile_t6::{AssetType, Ptr, ZoneLoad};

const SND_BANK_ALIAS_COUNT: usize = 4;
const SND_BANK_ALIAS: usize = 8;
const SND_ALIAS_LIST: u32 = 20;
const SND_ALIAS_LIST_ID: usize = 4;
const SND_ALIAS_LIST_HEAD: usize = 8;
const SND_ALIAS_LIST_COUNT: usize = 12;
const SND_ALIAS: u32 = 96;
const SND_ALIAS_SECONDARY: usize = 12;
const SND_ALIAS_FLAGS0: usize = 24;

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn decode_ptr(raw: u32) -> Option<Ptr> {
    if raw == 0 || raw >= 0xFFFF_FFFE {
        return None;
    }
    let e = raw - 1;
    Some(Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    })
}

pub fn t6_sound_banks(zone: &Path) -> (Vec<SoundAssetBank>, Vec<String>) {
    match zone.parent().and_then(Path::parent).and_then(Path::parent) {
        Some(root) => asset_transport::open_sound_asset_banks(&root.join("sound")),
        None => (
            Vec::new(),
            vec![format!("{}: no install root", zone.display())],
        ),
    }
}

pub fn capture_t6_sounds<'n>(
    zone: &Path,
    loads: &[&ZoneLoad],
    banks: &[SoundAssetBank],
    names: impl IntoIterator<Item = &'n str>,
) -> (SoundCatalog, Vec<String>, Vec<String>) {
    capture_t6_sounds_in_game(zone, loads, banks, names, ZoneGame::Iw4)
}

pub fn capture_t6_sounds_in_game<'n>(
    zone: &Path,
    loads: &[&ZoneLoad],
    banks: &[SoundAssetBank],
    names: impl IntoIterator<Item = &'n str>,
    game: ZoneGame,
) -> (SoundCatalog, Vec<String>, Vec<String>) {
    capture_t6_sounds_with_takes(zone, loads, banks, names, &[], game)
}

/// `takes`: a name of ours, and the aliases that each are one take of it.
pub fn capture_t6_sounds_with_takes<'n>(
    zone: &Path,
    loads: &[&ZoneLoad],
    banks: &[SoundAssetBank],
    names: impl IntoIterator<Item = &'n str>,
    takes: &[(String, Vec<String>)],
    game: ZoneGame,
) -> (SoundCatalog, Vec<String>, Vec<String>) {
    let mut kept: HashMap<&str, Vec<CapturedAlias>> = takes
        .iter()
        .flat_map(|(_, all)| all.iter().map(|name| (name.as_str(), Vec::new())))
        .collect();
    let mut report = Vec::new();
    let mut lists: HashMap<u32, (&ZoneLoad, Ptr, u32)> = HashMap::new();
    for &load in loads {
        for bank in load.assets.iter().filter(|a| a.ty == AssetType::SoundBank) {
            let (Some(count), Some(array)) = (
                bank.header
                    .get(SND_BANK_ALIAS_COUNT..SND_BANK_ALIAS_COUNT + 4),
                bank.header
                    .get(SND_BANK_ALIAS..SND_BANK_ALIAS + 4)
                    .and_then(|b| decode_ptr(le32(b, 0))),
            ) else {
                continue;
            };
            for i in 0..le32(count, 0) {
                let Ok(list) = load.blocks.bytes(array.at(i * SND_ALIAS_LIST), 20) else {
                    continue;
                };
                if let Some(head) = decode_ptr(le32(list, SND_ALIAS_LIST_HEAD)) {
                    lists.entry(le32(list, SND_ALIAS_LIST_ID)).or_insert((
                        load,
                        head,
                        le32(list, SND_ALIAS_LIST_COUNT),
                    ));
                }
            }
        }
    }

    let mut catalog = SoundCatalog::default();
    catalog.set_capture_zone(ZoneOwner::from_zone_path(zone));
    catalog.set_capture_game(game);
    let mut loaded: BTreeMap<u32, Option<String>> = BTreeMap::new();
    let mut filled = Vec::new();
    let mut queue: Vec<String> = names.into_iter().map(str::to_owned).collect();
    queue.reverse();
    let mut seen: HashSet<String> = queue.iter().cloned().collect();
    while let Some(name) = queue.pop() {
        let name = name.as_str();
        let Some(&(load, head, count)) = lists.get(&snd_hash_name(name)) else {
            report.push(format!("t6 sound {name}: no alias"));
            continue;
        };
        let mut aliases = Vec::with_capacity(count as usize);
        for k in 0..count {
            let Ok(row) = load
                .blocks
                .bytes(head.at(k * SND_ALIAS), SND_ALIAS as usize)
            else {
                continue;
            };
            let asset = le32(row, 16);
            let loaded_name = loaded
                .entry(asset)
                .or_insert_with(|| load_asset(&mut catalog, banks, asset, name, game, &mut report))
                .clone();
            let Some(loaded_name) = loaded_name else {
                continue;
            };
            let secondary = decode_ptr(le32(row, SND_ALIAS_SECONDARY))
                .and_then(|p| load.blocks.cstr(p).ok())
                .and_then(|b| std::str::from_utf8(b).ok())
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            if let Some(secondary) = &secondary
                && seen.insert(secondary.clone())
            {
                queue.push(secondary.clone());
            }
            aliases.push(CapturedAlias {
                alias_name: name.to_owned(),
                secondary,
                loaded_name: Some(loaded_name.clone()),
                file_type: Some(1),
                file_name: Some(loaded_name),
                vol_min: f32::from(le16(row, 60)) / 65535.0,
                vol_max: f32::from(le16(row, 62)) / 65535.0,
                pitch_min: f32::from(le16(row, 64)) / 32767.0,
                pitch_max: f32::from(le16(row, 66)) / 32767.0,
                dist_min: f32::from(le16(row, 68)),
                dist_max: f32::from(le16(row, 70)),
                start_delay: i32::from(le16(row, 54)),
                probability: f32::from(row[88]) / 255.0,
                ..Default::default()
            });
        }
        if aliases.is_empty() {
            continue;
        }
        if let Some(kept) = kept.get_mut(name) {
            kept.clone_from(&aliases);
        }
        catalog.ingest_sound(CapturedSound {
            name: name.to_owned(),
            aliases,
            ..Default::default()
        });
        filled.push(name.to_owned());
    }
    for (name, all) in takes {
        let aliases: Vec<CapturedAlias> = all
            .iter()
            .filter_map(|take| kept.get(take.as_str()))
            .flatten()
            .map(|take| CapturedAlias { alias_name: name.clone(), ..take.clone() })
            .collect();
        if aliases.is_empty() {
            continue;
        }
        catalog.ingest_sound(CapturedSound {
            name: name.clone(),
            aliases,
            ..Default::default()
        });
        filled.push(name.clone());
    }
    catalog.resolve_loaded_edges();
    catalog.publish();
    (catalog, filled, report)
}

fn load_asset(
    catalog: &mut SoundCatalog,
    banks: &[SoundAssetBank],
    id: u32,
    alias: &str,
    game: ZoneGame,
    report: &mut Vec<String>,
) -> Option<String> {
    let (entry, bytes) = match banks.iter().find_map(|bank| bank.read(id)) {
        Some(Ok(read)) => read,
        Some(Err(error)) => {
            report.push(format!("t6 sound {alias}: asset {id:08x}: {error}"));
            return None;
        }
        None => {
            report.push(format!("t6 sound {alias}: asset {id:08x} in no bank"));
            return None;
        }
    };
    let (pcm, samples) = match entry.format {
        SAB_FORMAT_PCMS16 => (bytes, entry.frame_count),
        SAB_FORMAT_FLAC => match decode_flac(bytes, entry.channels) {
            Ok(decoded) => decoded,
            Err(error) => {
                report.push(format!("t6 sound {alias}: asset {id:08x} flac: {error}"));
                return None;
            }
        },
        format => {
            report.push(format!(
                "t6 sound {alias}: asset {id:08x} format {format} is not read"
            ));
            return None;
        }
    };
    let mut rate = entry.frame_rate()?;
    let (mut pcm, mut samples) = (pcm, samples);
    // There are hours of talk; half the rate still holds all of a voice.
    if SPOKEN.iter().any(|start| alias.starts_with(start)) && entry.channels == 1 && rate >= 44_100 {
        pcm = halved(&pcm);
        samples = (pcm.len() / 2) as u32;
        rate /= 2;
    }
    let name = format!("t6/{id:08x}");
    catalog.ingest_loaded(LoadedSoundPcm {
        name: name.clone(),
        game,
        format: MSS_PCM,
        rate,
        bits: 16,
        channels: i32::from(entry.channels),
        samples,
        pcm: pcm.into(),
        zone: catalog.capture_zone_for_ingest(),
        ..Default::default()
    });
    Some(name)
}

const SPOKEN: [&str; 6] = ["vox_plr_", "vox_bus_", "vox_maxi_", "vox_sam_", "vox_brutus_", "vox_guar_"];

/// Every two samples of one 16-bit channel made one.
fn halved(pcm: &[u8]) -> Vec<u8> {
    let sample = |b: &[u8]| i32::from(i16::from_le_bytes([b[0], b[1]]));
    pcm.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|two| (((sample(&two[..2]) + sample(&two[2..])) / 2) as i16).to_le_bytes())
        .collect()
}

fn decode_flac(bytes: Vec<u8>, channels: u8) -> Result<(Vec<u8>, u32), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(
            Hint::new().with_extension("flac"),
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?
        .format;
    let track = format.default_track().ok_or("no track")?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let mut pcm = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet).map_err(|e| e.to_string())?;
        if decoded.spec().channels.count() != usize::from(channels) {
            return Err(format!(
                "{} channels, bank says {channels}",
                decoded.spec().channels.count()
            ));
        }
        let mut samples = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        samples.copy_interleaved_ref(decoded);
        pcm.extend(samples.samples().iter().flat_map(|s| s.to_le_bytes()));
    }
    let frames = pcm.len() / 2 / usize::from(channels.max(1));
    Ok((pcm, frames as u32))
}

pub fn t6_sound_names(loads: &[&ZoneLoad]) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for load in loads {
        for bank in load.assets.iter().filter(|a| a.ty == AssetType::SoundBank) {
            let Some(count) = bank.header.get(4..8).map(|b| le32(b, 0)) else {
                continue;
            };
            let Some(array) = bank.header.get(8..12).and_then(|b| decode_ptr(le32(b, 0))) else {
                continue;
            };
            for i in 0..count {
                let Ok(list) = load.blocks.bytes(array.at(i * SND_ALIAS_LIST), 20) else {
                    continue;
                };
                let Some(name) = decode_ptr(le32(list, 0))
                    .and_then(|p| load.blocks.cstr(p).ok())
                    .and_then(|b| std::str::from_utf8(b).ok())
                else {
                    continue;
                };
                if snd_hash_name(name) == le32(list, 4) {
                    names.insert(name.to_owned());
                }
            }
        }
    }
    names.into_iter().collect()
}

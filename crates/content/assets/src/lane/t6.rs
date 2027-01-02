use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use bevy::prelude::Image;

use super::{CommonCensus, LoadedWorld, MaterialPopulation, ZoneLane};
use crate::lane_capability::{LaneStatus, PreparedCapability};
use asset_core::ZoneGame;
use asset_transport::ZoneImage;
use asset_transport::progress::{LoadProgress, StageId};
use asset_world::WorldDrawPolicy;

pub struct T6ModelCapture {
    pub skel: asset_model::ModelSkel,
    pub surface_materials: Vec<Option<String>>,
    pub view: bool,
    pub hands: bool,
    pub stand_in: &'static str,
}

pub struct T6MaterialCapture {
    pub color: Option<(String, Arc<crate::Picture>)>,
    pub normal: Option<(String, Arc<crate::Picture>)>,
    pub specular: Option<(String, Arc<crate::Picture>)>,
    pub native: Option<T6NativeMaterial>,
}

pub struct T6NativeMaterial {
    pub technique_set: String,
    pub textures: Vec<asset_material::t6_techset::T6Texture>,
    pub constants: Vec<asset_material::MaterialConstant>,
    pub lit_state: Option<u32>,
    pub emissive_state: Option<u32>,
    pub unlit_state: Option<u32>,
}

/// How a native material draws: emissive when its technique set has no lit
/// technique (sky, glows, screens), lit otherwise, with that draw's state.
fn native_draw(
    native: &T6NativeMaterial,
    set: &asset_material::t6_techset::T6TechniqueSet,
) -> (asset_material::t6_techset::T6Draw, Option<u32>) {
    use asset_material::t6_techset::{T6_TECHNIQUE_TYPE_NAMES, T6Draw};
    let has_lit = set.techniques.iter().enumerate().any(|(index, technique)| {
        technique.is_some()
            && T6_TECHNIQUE_TYPE_NAMES
                .get(index)
                .is_some_and(|name| name.starts_with("lit"))
    });
    // A set with lit techniques draws lit even when the material carries
    // no lit state bits: its unlit technique (vertcolorsimple) multiplies
    // by vertex colours that hold canopy wind data, not lighting.
    match native.emissive_state.or(native.unlit_state) {
        Some(emissive) if !has_lit => (T6Draw::Emissive, Some(emissive)),
        _ => (T6Draw::Lit, native.lit_state),
    }
}

#[derive(Default)]
pub struct T6Content {
    pub models: Vec<T6ModelCapture>,
    pub materials: BTreeMap<String, T6MaterialCapture>,
    pub sound_names: std::collections::BTreeSet<String>,
    pub xanims: asset_anim::XAnimBuild,
    pub note_sounds: std::collections::BTreeSet<String>,
    pub hands: Option<String>,
    pub techsets: BTreeMap<String, asset_material::t6_techset::T6TechniqueSet>,
    pub melee: Option<asset_game::T6Melee>,
    pub camos: T6Camos,
    pub report: Vec<String>,
}

/// How the captured guns and attachments wear their camos.
#[derive(Default)]
pub struct T6Camos {
    /// The camo asset each gun material follows.
    pub asset_of: BTreeMap<String, String>,
    pub assets: BTreeMap<String, T6GunCamos>,
    pub images: BTreeMap<String, Arc<crate::Picture>>,
    /// The materials gold, diamond and their like put on a gun.
    pub materials: BTreeMap<String, T6NativeMaterial>,
}

#[derive(Default)]
pub struct T6GunCamos {
    pub patterns: Vec<Option<T6CamoPattern>>,
    /// For each such camo, what each of the gun's materials becomes.
    pub swaps: Vec<BTreeMap<String, T6CamoSwap>>,
}

pub struct T6CamoPattern {
    pub solid: String,
    pub pattern: String,
    pub offset: [f32; 2],
    pub scale: f32,
}

pub struct T6CamoSwap {
    pub worn: String,
    pub replace: u16,
    pub constants: [f32; 8],
}

impl T6Content {
    /// Another zone's capture joined to this one: its models, and what this
    /// one does not have of its materials, techniques, clips and sounds.
    pub fn absorb(&mut self, other: T6Content) {
        let have: std::collections::HashSet<String> =
            self.models.iter().map(|model| model.skel.name.clone()).collect();
        self.models
            .extend(other.models.into_iter().filter(|model| !have.contains(&model.skel.name)));
        for (name, material) in other.materials {
            // Mob of the Dead's glowing copies draw by techniques not read here.
            if self.materials.get(&name).is_none_or(|kept| kept.native.is_none() && material.native.is_some()) {
                self.materials.insert(name, material);
            }
        }
        for (name, techset) in other.techsets {
            self.techsets.entry(name).or_insert(techset);
        }
        for (name, camo) in other.camos.asset_of {
            self.camos.asset_of.entry(name).or_insert(camo);
        }
        for (name, camos) in other.camos.assets {
            self.camos.assets.entry(name).or_insert(camos);
        }
        for (name, image) in other.camos.images {
            self.camos.images.entry(name).or_insert(image);
        }
        for (name, material) in other.camos.materials {
            self.camos.materials.entry(name).or_insert(material);
        }
        self.sound_names.extend(other.sound_names);
        self.note_sounds.extend(other.note_sounds);
        self.xanims.absorb(other.xanims);
        self.report.extend(other.report);
    }
}

fn melee_weapon(load: &fastfile_t6::ZoneLoad) -> Option<asset_game::T6Melee> {
    use fastfile_t6::weapon::{WeaponView, def, weap_anim};
    let weapon = load
        .assets
        .iter()
        .filter_map(|asset| WeaponView::new(load, asset))
        .find(|weapon| weapon.name() == Some(asset_game::T6_MELEE_WEAPON))?;
    let clip = |slot: usize| {
        weapon
            .xanim(slot as u32)
            .filter(|name| !name.is_empty())
            .map(|name| {
                format!(
                    "{}{}",
                    asset_game::T6_XANIM_PREFIX,
                    name.to_ascii_lowercase()
                )
            })
    };
    Some(asset_game::T6Melee {
        knife: asset_game::t6_model_name(weapon.def_asset_array_name(def::GUN_XMODEL, 0)?),
        melee: clip(weap_anim::MELEE)?,
        charge: clip(weap_anim::MELEE_CHARGE),
        damage: weapon.def_i32(def::MELEE_DAMAGE),
    })
}

const COLOR_MAP_SAMPLER_HASH: u32 = 0xa0ab_1041;
const HANDS_ZONE: &str = "faction_seals_mp.ff";
const HANDS_MODEL: &str = "c_usa_mp_seal6_longsleeve_viewhands";

fn hands_zone(common: &Path, report: &mut Vec<String>) -> Option<fastfile_t6::ZoneLoad> {
    let path = common.with_file_name(HANDS_ZONE);
    let image = match asset_transport::open_t6_zone(&path) {
        Ok(image) => image,
        Err(error) => {
            report.push(format!("t6 hands: {}: {error:?}", path.display()));
            return None;
        }
    };
    let (load, walked) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, _| true);
    if let Err(error) = walked {
        report.push(format!("t6 hands: {} walk: {error:?}", path.display()));
    }
    Some(load)
}

fn xanim_notes<'z>(load: &'z fastfile_t6::ZoneLoad, header: &[u8]) -> Vec<&'z str> {
    let count = u32::from(header.get(34).copied().unwrap_or(0));
    let Some(raw) = header_u32(header, 96).filter(|&raw| raw != 0 && raw < 0xFFFF_FFFE) else {
        return Vec::new();
    };
    let e = raw - 1;
    let notify = fastfile_t6::Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    };
    (0..count)
        .filter_map(|i| {
            let id = load.blocks.bytes(notify.at(8 * i), 2).ok()?;
            load.script_string(u16::from_le_bytes([id[0], id[1]]))
        })
        .collect()
}

fn capture_xanims(
    load: &fastfile_t6::ZoneLoad,
    others: &[fastfile_t6::ZoneLoad],
    content: &mut T6Content,
) {
    use fastfile_t6::weapon::WeaponView;
    let mut wanted = std::collections::BTreeSet::new();
    for asset in &load.assets {
        let Some(weapon) = WeaponView::new(load, asset) else {
            continue;
        };
        if weapon.name().is_some_and(|name| {
            asset_game::t6_is_taken(name) || name == asset_game::T6_MELEE_WEAPON
        }) {
            wanted.extend(asset_game::t6_weapon_xanim_names(weapon));
            wanted.extend(asset_game::t6_attachment_xanim_names(weapon));
        }
    }
    // A ghost's hands are a weapon of Mob of the Dead's mode, and move by
    // clips of its map.
    wanted.extend(load.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::XAnimParts).filter_map(|a| {
        let name = header_str(load, &a.header, 0)?;
        name.starts_with("viewmodel_afterlife_").then(|| name.to_ascii_lowercase())
    }));
    let (total, mut captured) = (wanted.len(), 0usize);
    let assets = std::iter::once(load)
        .chain(others)
        .flat_map(|load| load.assets.iter().map(move |asset| (load, asset)));
    for (load, asset) in assets {
        if asset.ty != fastfile_t6::AssetType::XAnimParts
            || !header_str(load, &asset.header, 0)
                .is_some_and(|name| wanted.remove(&name.to_ascii_lowercase()))
        {
            continue;
        }
        if content.xanims.capture_xanim_t6(
            asset_core::AssetNamespace::Iw4,
            asset_game::T6_XANIM_PREFIX,
            load,
            asset,
        ) {
            captured += 1;
            content.note_sounds.extend(
                xanim_notes(load, &asset.header)
                    .into_iter()
                    .filter_map(|note| {
                        asset_game::t5_inline_note_alias(note, asset_game::T5_NOTE_SOUND_PREFIX)
                    })
                    .map(str::to_owned),
            );
        }
    }
    content.report.push(format!(
        "t6 xanims: {captured} of {total} weapon animations captured; {} notetrack sounds",
        content.note_sounds.len()
    ));
}

fn capture_sounds(
    path: &Path,
    load: &fastfile_t6::ZoneLoad,
    claim: Option<asset_audio::ZoneSoundCapture>,
    content: &mut T6Content,
) {
    let mut names = std::collections::BTreeSet::new();
    for asset in &load.assets {
        let Some(weapon) = fastfile_t6::weapon::WeaponView::new(load, asset) else {
            continue;
        };
        if weapon
            .name()
            .is_some_and(asset_game::t6_is_taken)
        {
            names.extend(asset_game::t6_weapon_sound_names(weapon));
            names.extend(asset_game::t6_attachment_sound_names(weapon));
        }
    }
    names.extend(content.note_sounds.iter().cloned());
    let (banks, mut report) = asset_audio::t6_sound_banks(path);
    let foley = foley_zone(path, &mut report);
    let loads: Vec<&fastfile_t6::ZoneLoad> = std::iter::once(load).chain(&foley).collect();
    let (catalog, filled, gaps) =
        asset_audio::capture_t6_sounds(path, &loads, &banks, names.iter().map(String::as_str));
    report.push(format!(
        "t6 sounds: {} of {} weapon aliases read (+{} secondary layers, {} audio assets) from {} sound banks; {} gaps",
        filled.iter().filter(|name| names.contains(*name)).count(),
        names.len(),
        filled.iter().filter(|name| !names.contains(*name)).count(),
        catalog.loaded.len(),
        banks.len(),
        gaps.len()
    ));
    report.extend(gaps.into_iter().take(32));
    if let Some(mut capture) = claim {
        capture.set_t6(catalog);
        capture.deposit(Ok(()));
    } else {
        report.push("t6 sounds: common_mp sound source already claimed".to_owned());
    }
    content.sound_names = filled.into_iter().collect();
    content.report.extend(report);
}

/// The zone with the later camo packs in it. BO2 loads it over its patch.
const CAMO_PACK_ZONE: &str = "common_patch_mp.ff";

fn patch_zone(
    common: &Path,
    name: &str,
    report: &mut Vec<String>,
) -> Option<fastfile_t6::ZoneLoad> {
    let path = common.with_file_name(name);
    let image = match asset_transport::open_t6_zone(&path) {
        Ok(image) => image,
        Err(error) => {
            report.push(format!("t6 content: {}: {error:?}", path.display()));
            return None;
        }
    };
    let (load, walked) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, _| true);
    if let Err(error) = walked {
        report.push(format!("t6 content: {} walk: {error:?}", path.display()));
    }
    Some(load)
}

fn foley_zone(common: &Path, report: &mut Vec<String>) -> Option<fastfile_t6::ZoneLoad> {
    let dir = common.parent()?;
    let smallest = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("mp_") && name.ends_with(".ff")
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.len(), entry.path())))
        .min()
        .map(|(_, path)| path);
    let Some(path) = smallest else {
        report.push(format!(
            "t6 sounds: no map zone in {} for weapon foley",
            dir.display()
        ));
        return None;
    };
    let image = match asset_transport::open_t6_zone(&path) {
        Ok(image) => image,
        Err(error) => {
            report.push(format!("t6 sounds: {}: {error:?}", path.display()));
            return None;
        }
    };
    let (load, walked) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, ty| {
        ty != fastfile_t6::AssetType::SoundBank
    });
    if let Err(error) = walked {
        report.push(format!("t6 sounds: {} walk: {error:?}", path.display()));
    }
    report.push(format!("t6 sounds: weapon foley from {}", path.display()));
    Some(load)
}

pub struct T6Lane;

impl T6Lane {
    pub const GAME: ZoneGame = ZoneGame::T6;
    pub const CAPABILITIES: &'static [(PreparedCapability, LaneStatus)] = &[
        (PreparedCapability::Envelope, LaneStatus::SupportedPopulated),
        (
            PreparedCapability::PreparedWorld,
            LaneStatus::MissingDecoder,
        ),
        (
            PreparedCapability::CollisionSpawns,
            LaneStatus::MissingDecoder,
        ),
        (
            PreparedCapability::WeaponCatalog,
            LaneStatus::SupportedPopulated,
        ),
        (
            PreparedCapability::BodySkeleton,
            LaneStatus::SupportedPopulated,
        ),
        (
            PreparedCapability::PlayableFfa,
            LaneStatus::UnsupportedByRuntimeProfile,
        ),
    ];
}

fn schema() -> Result<&'static fastfile_t6::schema::Schema, String> {
    static SCHEMA: OnceLock<Result<fastfile_t6::schema::Schema, String>> = OnceLock::new();
    SCHEMA
        .get_or_init(|| fastfile_t6::schema::parse().map_err(|e| format!("T6 load plan: {e:?}")))
        .as_ref()
        .map_err(Clone::clone)
}

const COLOR_MAP_HASH: u32 = 0xa0ab_1041;
const NORMAL_MAP_HASH: u32 = 0x59d3_0d0f;
const COLOR_SAMPLERS: [u32; 2] = [COLOR_MAP_HASH, 0xf039_ec2d];
const NORMAL_SAMPLERS: [u32; 2] = [NORMAL_MAP_HASH, 0x942c_bff0];
const SPECULAR_SAMPLERS: [u32; 2] = [0x34ec_ccb3, 0x8c29_7e80];
const MATERIAL_TEXTURE_COUNT: usize = 84;
const MATERIAL_TEXTURE_TABLE: usize = 96;
const MATERIAL_TEXTURE_DEF: u32 = 16;
const IMAGE_STREAMED_PART_HASH: usize = 40;
const IMAGE_STREAMED_PART_COUNT: usize = 60;
const IMAGE_NAME: usize = 72;
const IMAGE_HASH: usize = 76;

fn header_u32(header: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?))
}

fn header_str<'z>(load: &'z fastfile_t6::ZoneLoad, header: &[u8], at: usize) -> Option<&'z str> {
    let raw = header_u32(header, at)?;
    if raw == 0 || raw >= 0xFFFF_FFFE {
        return None;
    }
    let e = raw - 1;
    let p = fastfile_t6::Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    };
    core::str::from_utf8(load.blocks.cstr(p).ok()?).ok()
}

fn open_ipaks(zone: &Path, report: &mut Vec<String>) -> Vec<asset_transport::IPak> {
    let Some(dir) = zone.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        report.push(format!("t6 content: cannot read {}", dir.display()));
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ipak"))
        })
        .collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|path| match asset_transport::IPak::open(path) {
            Ok(ipak) => Some(ipak),
            Err(error) => {
                report.push(format!("t6 content: {error}"));
                None
            }
        })
        .collect()
}

fn t6_sampler_state(state: u8) -> u8 {
    const FILTER_LINEAR: u8 = 2;
    let filter = state & 0b111;
    (state & !0b111) | filter.min(FILTER_LINEAR)
}

struct T6Texels {
    name: String,
    iwi: Vec<u8>,
    sampler_state: u8,
}

fn read_texture(
    load: &fastfile_t6::ZoneLoad,
    material: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
    samplers: &[u32],
) -> Result<Option<T6Texels>, String> {
    read_texture_among(load, &[], material, ipaks, samplers)
}

/// The same for a zone that may only name a picture, which one of `others`
/// then has.
fn read_texture_among(
    load: &fastfile_t6::ZoneLoad,
    others: &[&fastfile_t6::ZoneLoad],
    material: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
    samplers: &[u32],
) -> Result<Option<T6Texels>, String> {
    let header = &material.header;
    let count = u32::from(*header.get(MATERIAL_TEXTURE_COUNT).ok_or("short material")?);
    let raw = header_u32(header, MATERIAL_TEXTURE_TABLE).ok_or("short material")?;
    if raw == 0 || count == 0 {
        return Ok(None);
    }
    let e = raw - 1;
    let table = fastfile_t6::Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    };
    for index in 0..count {
        let def = table.at(index * MATERIAL_TEXTURE_DEF);
        let bytes = load
            .blocks
            .bytes(def, MATERIAL_TEXTURE_DEF as usize)
            .map_err(|e| format!("{e:?}"))?;
        if !header_u32(bytes, 0).is_some_and(|hash| samplers.contains(&hash)) {
            continue;
        }
        let sampler_state = bytes[6];
        let Some(image) = load.asset_in(material, def.at(12)) else {
            return Ok(None);
        };
        let elsewhere = header_str(load, &image.header, IMAGE_NAME)
            .and_then(|name| name.strip_prefix(','))
            .and_then(|name| {
                others.iter().find_map(|zone| {
                    let has = |a: &&fastfile_t6::LoadedAsset| {
                        a.ty == fastfile_t6::AssetType::Image
                            && header_str(zone, &a.header, IMAGE_NAME) == Some(name)
                    };
                    Some((*zone, zone.assets.iter().find(has)?))
                })
            });
        let (load, image) = elsewhere.unwrap_or((load, image));
        let (name, iwi) = read_streamed_image(load, image, ipaks)?;
        return Ok(Some(T6Texels {
            name,
            iwi,
            sampler_state: t6_sampler_state(sampler_state),
        }));
    }
    Ok(None)
}

type DecodedTextures = BTreeMap<String, Arc<crate::Picture>>;

fn capture_material(
    load: &fastfile_t6::ZoneLoad,
    material: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
    decoded: &mut DecodedTextures,
    report: &mut Vec<String>,
) -> T6MaterialCapture {
    let mut read = |samplers: &[u32]| {
        read_texture(load, material, ipaks, samplers).unwrap_or_else(|error| {
            report.push(format!("t6 content: {error}"));
            None
        })
    };
    let (color, normal, specular) = (
        read(&COLOR_SAMPLERS),
        read(&NORMAL_SAMPLERS),
        read(&SPECULAR_SAMPLERS),
    );
    let mut decode =
        |texels: &T6Texels, key: String, decode: &dyn Fn() -> Result<Image, String>| {
            if let Some(image) = decoded.get(&key) {
                return Some((texels.name.clone(), image.clone()));
            }
            match decode() {
                Ok(image) => {
                    let image: Arc<crate::Picture> = Arc::new(image.into());
                    decoded.insert(key, image.clone());
                    Some((texels.name.clone(), image))
                }
                Err(error) => {
                    report.push(format!("t6 content: {}: {error}", texels.name));
                    None
                }
            }
        };
    let plain = |t: &T6Texels, is_normal: bool| {
        asset_material::decode_iwi_texture(&t.iwi, t.sampler_state, is_normal, !is_normal)
    };
    T6MaterialCapture {
        native: None,
        color: color.as_ref().and_then(|c| match &specular {
            Some(s) => decode(c, format!("{}+{}", c.name, s.name), &|| {
                asset_material::decode_iwi_texture_t6_folded(&c.iwi, &s.iwi, c.sampler_state)
            }),
            None => decode(c, c.name.clone(), &|| plain(c, false)),
        }),
        normal: normal
            .as_ref()
            .and_then(|n| decode(n, n.name.clone(), &|| plain(n, true))),
        specular: specular
            .as_ref()
            .and_then(|s| decode(s, s.name.clone(), &|| plain(s, false))),
    }
}

fn decode_ptr(raw: u32) -> Option<fastfile_t6::Ptr> {
    (raw != 0 && raw < 0xFFFF_FFFE).then(|| fastfile_t6::Ptr {
        block: ((raw - 1) >> 29) as u8,
        offset: (raw - 1) & 0x1FFF_FFFF,
    })
}

const MATERIAL_CONSTANT_COUNT: usize = 85;
const MATERIAL_TECHNIQUE_SET: u32 = 92;
const MATERIAL_CONSTANT_TABLE: usize = 100;
const MATERIAL_STATE_BITS_ENTRY: usize = 48;
const MATERIAL_STATE_BITS_TABLE: usize = 104;
const MATERIAL_STATE_BITS: u32 = 20;
const MATERIAL_CONSTANT_DEF: u32 = 32;
const TECHNIQUE_SET_WORLD_VERT_FORMAT: usize = 4;
const TECHNIQUE_SET_TECHNIQUES: usize = 8;
const TECHNIQUE_HEADER: u32 = 8;
const MATERIAL_PASS: u32 = 24;
const VERTEX_DECL_HEADER: usize = 36;
const SHADER_ARGUMENT: u32 = 12;

fn read_technique_set(
    load: &fastfile_t6::ZoneLoad,
    header: &[u8],
) -> Option<asset_material::t6_techset::T6TechniqueSet> {
    use asset_material::t6_techset::{
        T6Argument, T6Pass, T6Technique, T6TechniqueSet, argument_type,
    };
    let blocks = &load.blocks;
    let u16_le = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let shader = |pointer: Option<fastfile_t6::Ptr>| -> Option<(String, Vec<u8>)> {
        let header = blocks.bytes(pointer?, 16).ok()?;
        let program = decode_ptr(header_u32(header, 8)?)?;
        let size = header_u32(header, 12)? as usize;
        Some((
            header_str(load, header, 0).unwrap_or("").to_owned(),
            blocks.bytes(program, size).ok()?.to_vec(),
        ))
    };
    let techniques = (0..T6_TECHNIQUE_COUNT)
        .map(|index| {
            let technique = decode_ptr(header_u32(header, TECHNIQUE_SET_TECHNIQUES + 4 * index)?)?;
            let head = blocks.bytes(technique, TECHNIQUE_HEADER as usize).ok()?;
            let (flags, pass_count) = (u16_le(head, 4), u16_le(head, 6));
            let passes = (0..u32::from(pass_count))
                .map(|p| {
                    let pass = blocks
                        .bytes(
                            technique.at(TECHNIQUE_HEADER + MATERIAL_PASS * p),
                            MATERIAL_PASS as usize,
                        )
                        .ok()?;
                    let (vertex_name, vertex) = shader(decode_ptr(header_u32(pass, 4)?))?;
                    let (pixel_name, pixel) = shader(decode_ptr(header_u32(pass, 8)?))?;
                    let count = u32::from(pass[12]) + u32::from(pass[13]) + u32::from(pass[14]);
                    let table = decode_ptr(header_u32(pass, 20)?);
                    let arguments = (0..count)
                        .filter_map(|a| {
                            let raw = blocks.bytes(table?.at(SHADER_ARGUMENT * a), 12).ok()?;
                            let kind = u16_le(raw, 0);
                            let def = header_u32(raw, 8)?;
                            let literal = matches!(
                                kind,
                                argument_type::LITERAL_VERTEX_CONST
                                    | argument_type::LITERAL_PIXEL_CONST
                            )
                            .then(|| {
                                let words = blocks.bytes(decode_ptr(def)?, 16).ok()?;
                                Some(core::array::from_fn(|i| {
                                    header_u32(words, 4 * i).unwrap_or(0)
                                }))
                            })
                            .flatten();
                            Some(T6Argument {
                                kind,
                                offset: u16_le(raw, 2),
                                size: raw[4],
                                buffer: u16_le(raw, 6),
                                def,
                                literal,
                            })
                        })
                        .collect();
                    let layer_routing = match decode_ptr(header_u32(pass, 0)?) {
                        Some(decl) => {
                            let decl = blocks.bytes(decl, VERTEX_DECL_HEADER).ok()?;
                            decl[4..]
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .take(usize::from(decl[0]))
                                .copied()
                                .filter(|[source, _]| (6..=9).contains(source))
                                .collect()
                        }
                        None => Vec::new(),
                    };
                    Some(T6Pass {
                        vertex_name,
                        vertex,
                        pixel_name,
                        pixel,
                        custom_sampler_flags: pass[15],
                        arguments,
                        layer_routing,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(T6Technique { flags, passes })
        })
        .collect();
    Some(T6TechniqueSet {
        name: header_str(load, header, 0)?
            .trim_start_matches(',')
            .to_owned(),
        world_vert_format: header[TECHNIQUE_SET_WORLD_VERT_FORMAT],
        techniques,
    })
}

const T6_TECHNIQUE_COUNT: usize = 36;

#[allow(clippy::too_many_arguments)]
/// What a native material's colour-map alpha holds: a cut-out mask, or
/// (T6 lit surfaces) gloss, which the shader reads and must keep.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ColourMapAlpha {
    Mask,
    Gloss,
}

#[allow(clippy::too_many_arguments)]
fn capture_native(
    load: &fastfile_t6::ZoneLoad,
    zones: &[&fastfile_t6::ZoneLoad],
    address: fastfile_t6::Ptr,
    material: &fastfile_t6::LoadedAsset,
    colour_alpha: ColourMapAlpha,
    ipaks: &[asset_transport::IPak],
    decoded: &mut DecodedTextures,
    techsets: &mut BTreeMap<String, asset_material::t6_techset::T6TechniqueSet>,
    report: &mut Vec<String>,
) -> Option<T6NativeMaterial> {
    let techset = material
        .field(MATERIAL_TECHNIQUE_SET)
        .map(|index| &load.assets[index])
        .or_else(|| load.asset_at(address.at(MATERIAL_TECHNIQUE_SET)))?;
    let technique_set = header_str(load, &techset.header, 0)?
        .trim_start_matches(',')
        .to_owned();
    if !techsets.contains_key(&technique_set) {
        let defined = |set: &asset_material::t6_techset::T6TechniqueSet| {
            set.techniques.iter().any(Option::is_some)
        };
        let read = read_technique_set(load, &techset.header)
            .filter(|set| defined(set))
            .or_else(|| {
                zones.iter().find_map(|zone| {
                    zone.assets
                        .iter()
                        .filter(|asset| asset.ty == fastfile_t6::AssetType::TechniqueSet)
                        .filter(|asset| {
                            header_str(zone, &asset.header, 0)
                                .is_some_and(|name| name.trim_start_matches(',') == technique_set)
                        })
                        .filter_map(|asset| read_technique_set(zone, &asset.header))
                        .find(|set| defined(set))
                })
            });
        match read {
            Some(set) => {
                techsets.insert(technique_set.clone(), set);
            }
            None => {
                report.push(format!(
                    "t6 native: {technique_set}: technique set unreadable"
                ));
                return None;
            }
        }
    }
    let header = &material.header;
    let state = |technique: usize| {
        header
            .get(MATERIAL_STATE_BITS_ENTRY + technique)
            .filter(|&&entry| entry != 0xff)
            .and_then(|&entry| {
                let table = decode_ptr(header_u32(header, MATERIAL_STATE_BITS_TABLE)?)?;
                let bytes = load
                    .blocks
                    .bytes(table.at(u32::from(entry) * MATERIAL_STATE_BITS), 4)
                    .ok()?;
                header_u32(bytes, 0)
            })
    };
    let lit_state = state(asset_material::t6_techset::T6_TECHNIQUE_LIT);
    let emissive_state = state(asset_material::t6_techset::T6_TECHNIQUE_EMISSIVE);
    let unlit_state = state(asset_material::t6_techset::T6_TECHNIQUE_UNLIT);
    let opaque = colour_alpha == ColourMapAlpha::Mask
        && lit_state.is_some_and(|bits| {
            asset_material::MaterialDrawMode::from_state_bits([bits, 0])
                == asset_material::MaterialDrawMode::Opaque
        });
    let count = u32::from(*header.get(MATERIAL_TEXTURE_COUNT)?);
    let table = decode_ptr(header_u32(header, MATERIAL_TEXTURE_TABLE)?);
    let mut textures = Vec::new();
    for index in 0..count {
        let def = table?.at(index * MATERIAL_TEXTURE_DEF);
        let Ok(bytes) = load.blocks.bytes(def, MATERIAL_TEXTURE_DEF as usize) else {
            continue;
        };
        let (name_hash, sampler_state, semantic) = (header_u32(bytes, 0)?, bytes[6], bytes[7]);
        let Some(image) = load.asset_in(material, def.at(12)) else {
            continue;
        };
        let wanted = header_str(load, &image.header, IMAGE_NAME)
            .unwrap_or("")
            .trim_start_matches(',');
        let (image_load, image) = if image.header[4] != 0 {
            (load, image)
        } else {
            zones
                .iter()
                .find_map(|zone| {
                    zone.assets
                        .iter()
                        .find(|candidate| {
                            candidate.ty == fastfile_t6::AssetType::Image
                                && candidate.header[4] != 0
                                && header_str(zone, &candidate.header, IMAGE_NAME)
                                    .is_some_and(|name| name.trim_start_matches(',') == wanted)
                        })
                        .map(|image| (*zone, image))
                })
                .unwrap_or((load, image))
        };
        let image_name = header_str(image_load, &image.header, IMAGE_NAME)
            .unwrap_or("")
            .to_owned();
        let texels = match decoded.get(&image_name) {
            Some(texels) => texels.clone(),
            None => {
                let texels = decode_map_image(image_load, image, ipaks);
                match texels {
                    Ok(texels) => {
                        let texels: Arc<crate::Picture> = Arc::new(texels.into());
                        decoded.insert(image_name.clone(), texels.clone());
                        texels
                    }
                    Err(error) => {
                        report.push(format!("T6 material image {image_name}: {error}"));
                        continue;
                    }
                }
            }
        };
        let (image_name, texels) = if opaque && name_hash == COLOR_MAP_SAMPLER_HASH {
            let name = format!("{image_name}$opaque");
            let texels = decoded
                .entry(name.clone())
                .or_insert_with(|| Arc::new(asset_material::with_opaque_alpha(texels.to_image()).into()))
                .clone();
            (name, texels)
        } else {
            (image_name, texels)
        };
        textures.push(asset_material::t6_techset::T6Texture {
            name_hash,
            sampler_state: t6_sampler_state(sampler_state),
            semantic,
            image: image_name,
            texels,
        });
    }
    let constant_count = u32::from(*header.get(MATERIAL_CONSTANT_COUNT)?);
    let constant_table = decode_ptr(header_u32(header, MATERIAL_CONSTANT_TABLE)?);
    let constants = (0..constant_count)
        .filter_map(|index| {
            let bytes = load
                .blocks
                .bytes(
                    constant_table?.at(index * MATERIAL_CONSTANT_DEF),
                    MATERIAL_CONSTANT_DEF as usize,
                )
                .ok()?;
            Some(asset_material::MaterialConstant {
                name_hash: header_u32(bytes, 0)?,
                name: bytes[4..16].try_into().ok()?,
                literal: core::array::from_fn(|i| {
                    f32::from_bits(header_u32(bytes, 16 + 4 * i).unwrap_or(0))
                }),
            })
        })
        .collect();
    let constants: Vec<asset_material::MaterialConstant> = constants;
    Some(T6NativeMaterial {
        technique_set,
        textures,
        constants,
        lit_state,
        emissive_state,
        unlit_state,
    })
}

fn read_streamed_image(
    load: &fastfile_t6::ZoneLoad,
    image: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
) -> Result<(String, Vec<u8>), String> {
    let name = header_str(load, &image.header, IMAGE_NAME)
        .ok_or("image without a name")?
        .to_owned();
    if image
        .header
        .get(IMAGE_STREAMED_PART_COUNT)
        .copied()
        .unwrap_or(0)
        == 0
    {
        return Err(format!("{name}: not streamed"));
    }
    let hash = header_u32(&image.header, IMAGE_HASH).ok_or("short image")?;
    let part = header_u32(&image.header, IMAGE_STREAMED_PART_HASH).ok_or("short image")?;
    let bytes = ipaks
        .iter()
        .find_map(|ipak| ipak.read(hash, part))
        .ok_or_else(|| format!("{name}: in no image package"))??;
    Ok((name, bytes))
}

fn decode_map_image(
    load: &fastfile_t6::ZoneLoad,
    asset: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
) -> Result<Image, String> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    if asset.header[IMAGE_STREAMED_PART_COUNT] != 0 {
        let (_, bytes) = read_streamed_image(load, asset, ipaks)?;
        if asset.header[4] == 5 {
            return asset_material::decode_iwi_cubemap_native(&bytes, false);
        }
        return asset_material::decode_iwi_texture_native(&bytes, 2, false);
    }
    let source = asset
        .image_data
        .as_ref()
        .ok_or_else(|| {
            let name = header_str(load, &asset.header, IMAGE_NAME).unwrap_or("?");
            format!("T6 image {name} has no pixel definition")
        })?;
    let half = |at| u16::from_le_bytes(asset.header[at..at + 2].try_into().unwrap());
    let (width, height, depth) = (half(20), half(22), half(24));
    let name = header_str(load, &asset.header, IMAGE_NAME).unwrap_or("");
    if asset.header[4] == 5 {
        let format = match source.format {
            71 => u32::from_le_bytes(*b"DXT1"),
            77 => u32::from_le_bytes(*b"DXT5"),
            other => return Err(format!("T6 cubemap {name}: unsupported format {other}")),
        };
        return asset_material::decode_reflection_probe_cubemap(&asset_material::AuthoredImage {
            namespace: asset_core::AssetNamespace::T6,
            name: asset_core::AssetRef::Real(name.to_owned()),
            map_type: 5,
            semantic: asset.header[5],
            category: asset.header[6],
            use_srgb_reads: false,
            width,
            height,
            depth,
            level_count: source.level_count,
            format,
            payload: Arc::new(source.payload.clone()),
            decoded: None,
            common_owned: false,
            decoded_variant: None,
            decoded_by: None,
            pending_decode: None,
        });
    }
    if source.level_count != 1 || depth != 1 || width == 0 || height == 0 {
        return Err(format!("T6 image {name}: unsupported dimensions/mips"));
    }
    let (data, stride) = match source.format {
        28 => (source.payload.clone(), 4),
        65 => (
            source
                .payload
                .iter()
                .flat_map(|&alpha| [0, 0, 0, alpha])
                .collect(),
            4,
        ),
        other => return Err(format!("T6 image {name}: unsupported format {other}")),
    };
    if data.len() != usize::from(width) * usize::from(height) * stride {
        return Err(format!("T6 image {name}: pixel count mismatch"));
    }
    let mut image = Image::new(
        Extent3d {
            width: u32::from(width),
            height: u32::from(height),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    Ok(image)
}

const ICON_ZONES: [&str; 3] = ["code_post_gfx_mp.ff", "patch_ui_mp.ff", "ui_mp.ff"];

/// The zones with the pictures of the campaign levels and zombies maps.
const LEVEL_PICTURE_ZONES: [&str; 7] = [
    "frontend.ff",
    "code_post_gfx_zm.ff",
    "dlczm0_load_zm.ff",
    "dlc1_load_zm.ff",
    "dlc2_load_zm.ff",
    "dlc3_load_zm.ff",
    "dlc4_load_zm.ff",
];

fn capture_weapon_icons(
    common: &Path,
    loads: &[&fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    report: &mut Vec<String>,
) -> Vec<(String, asset_material::ZoneUiRgba)> {
    let mut wanted = std::collections::BTreeSet::new();
    for load in loads {
        for asset in &load.assets {
            if let Some(weapon) = fastfile_t6::weapon::WeaponView::new(load, asset) {
                let overlays = weapon
                    .attachment_uniques()
                    .filter_map(|unique| {
                        unique.asset_field_name(fastfile_t6::weapon::unique::OVERLAY_MATERIAL)
                    })
                    .chain(
                        weapon.variant_asset_name(fastfile_t6::weapon::variant::OVERLAY_MATERIAL),
                    );
                wanted.extend(overlays.map(str::to_ascii_lowercase));
                wanted.extend(
                    asset_game::t6_reticle_names(weapon).map(|name| name.to_ascii_lowercase()),
                );
                if let Some(icon) = weapon.def_loaded_asset_name(fastfile_t6::weapon::def::HUD_ICON)
                {
                    wanted.insert(asset_game::t6_model_name(icon).to_ascii_lowercase());
                }
            }
            let Some(table) = asset_game::capture_t6_string_table(load, asset) else {
                continue;
            };
            let attachments = table.name.eq_ignore_ascii_case("mp/attachmentTable.csv");
            if !attachments && !asset_game::is_stats_table_name(&table.name) {
                continue;
            }
            for row in 0..table.rows {
                let cell = |column: usize| {
                    table
                        .cells
                        .get(row * table.columns + column)
                        .map_or("", String::as_str)
                };
                if (attachments || cell(2).starts_with("weapon_")) && !cell(6).is_empty() {
                    wanted.insert(cell(6).to_ascii_lowercase());
                }
            }
        }
    }
    // Once, with the multiplayer zone.
    let levels = common.file_name().is_some_and(|name| name == "common_mp.ff");
    if levels {
        wanted.extend(asset_transport::mission_pictures());
    }
    let extra: Vec<_> = ICON_ZONES
        .iter()
        .chain(LEVEL_PICTURE_ZONES.iter().filter(|_| levels))
        .filter_map(|name| {
            let path = common.with_file_name(name);
            let image = match asset_transport::open_t6_zone(&path) {
                Ok(image) => image,
                Err(error) => {
                    report.push(format!("t6 icons: {}: {error:?}", path.display()));
                    return None;
                }
            };
            let (load, walked) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, _| true);
            if let Err(error) = walked {
                report.push(format!("t6 icons: {} walk: {error:?}", path.display()));
            }
            Some(load)
        })
        .collect();
    let mut icons = Vec::new();
    let mut failed = Vec::new();
    let all: Vec<&fastfile_t6::ZoneLoad> = loads.iter().copied().chain(&extra).collect();
    for load in loads.iter().copied().chain(&extra) {
        for asset in &load.assets {
            if asset.ty != fastfile_t6::AssetType::Material {
                continue;
            }
            let Some(name) = header_str(load, &asset.header, 0).map(str::to_ascii_lowercase) else {
                continue;
            };
            let presentation = name.starts_with("loadscreen_mp_")
                || (levels && asset_transport::is_zombies_picture(&name))
                || name.starts_with("faction_")
                || (name.starts_with("menu_mp_") && name.ends_with("_map_select_final"));
            if !wanted.remove(&name) && !presentation {
                continue;
            }
            match capture_icon(load, asset, &all, ipaks) {
                Ok((width, height, rgba)) => icons.push((name, (width, height, Arc::new(rgba)))),
                Err(error) => failed.push(format!("{name}: {error}")),
            }
        }
    }
    for load in &all {
        for asset in &load.assets {
            if asset.ty != fastfile_t6::AssetType::Image {
                continue;
            }
            let Some(name) = header_str(load, &asset.header, IMAGE_NAME)
                .map(str::to_ascii_lowercase)
                .filter(|name| wanted.contains(name))
            else {
                continue;
            };
            let decoded = read_streamed_image(load, asset, ipaks)
                .and_then(|(_, bytes)| asset_material::decode_iwi_rgba(&bytes));
            match decoded {
                Ok((width, height, rgba)) => {
                    wanted.remove(&name);
                    icons.push((name, (width, height, Arc::new(rgba))));
                }
                Err(error) => failed.push(format!("{name}: {error}")),
            }
        }
    }
    report.push(format!(
        "t6 icons: {} UI images decoded; {} failed {failed:?}; {} in no zone read {wanted:?}",
        icons.len(),
        failed.len(),
        wanted.len()
    ));
    icons
}

/// The map's own minimap picture, `compass_map_<map>` in its zone.
fn map_compass(
    path: &Path,
    load: &fastfile_t6::ZoneLoad,
    ipaks: &[asset_transport::IPak],
) -> crate::MapCompassDeclaration {
    let mut compass = crate::MapCompassDeclaration::default();
    let Some(zone) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return compass;
    };
    let name = format!("compass_map_{}", zone.to_ascii_lowercase());
    let material = load.assets.iter().find(|asset| {
        asset.ty == fastfile_t6::AssetType::Material
            && header_str(load, &asset.header, 0) == Some(name.as_str())
    });
    let Some(material) = material else {
        return compass;
    };
    match capture_icon(load, material, &[load], ipaks) {
        Ok((width, height, rgba)) => {
            compass.decoded = Some(asset_world::MapCompassImage { width, height, rgba: Arc::new(rgba) });
        }
        Err(error) => diag::warn!(World, "T6 minimap {name}: {error}"),
    }
    compass.material = Some(name.clone());
    compass.image = Some(name);
    compass
}

/// What Black Ops 2 calls a picture of the Zombies HUD that Black Ops has
/// under another name.
const HUD_NAMES: [(&str, &str); 7] = [
    ("specialty_doublepoints_zombies", "specialty_2x_zombies"),
    ("specialty_additionalprimaryweapon_zombies", "specialty_extraprimaryweapon_zombies"),
    ("hud_chalk_1", "chalkmarks_1"),
    ("hud_chalk_2", "chalkmarks_2"),
    ("hud_chalk_3", "chalkmarks_3"),
    ("hud_chalk_4", "chalkmarks_4"),
    ("hud_chalk_5", "chalkmarks_5"),
];

/// The pictures the HUD of a Zombies match draws.
fn capture_zombies_hud(zones: &[&fastfile_t6::ZoneLoad], ipaks: &[asset_transport::IPak], report: &mut Vec<String>) {
    let icons = zombies_hud_pictures(zones, ipaks, report);
    report.push(format!("BO2 zombies HUD: {} pictures", icons.len()));
    asset_material::store_zone_ui_images(asset_core::AssetNamespace::T6, icons);
}

fn zombies_hud_pictures(
    zones: &[&fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    report: &mut Vec<String>,
) -> Vec<(String, asset_material::ZoneUiRgba)> {
    let mut icons: Vec<(String, asset_material::ZoneUiRgba)> = Vec::new();
    for zone in zones {
        for asset in zone.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::Material) {
            let Some(name) = header_str(zone, &asset.header, 0) else {
                continue;
            };
            let shown = bo2_hud::wanted(name);
            let name = HUD_NAMES.iter().find(|(own, _)| *own == name).map_or(name, |(_, known)| known);
            if !shown || icons.iter().any(|(had, _)| had == name) {
                continue;
            }
            match capture_icon(zone, asset, zones, ipaks) {
                Ok((width, height, rgba)) => icons.push((name.to_owned(), (width, height, Arc::new(rgba)))),
                Err(error) => report.push(format!("BO2 zombies HUD: {name}: {error}")),
            }
        }
    }
    icons
}

/// The full picture of a meter's material.
const FULL_MAP_HASH: u32 = 0xfb8b_2927;

fn capture_icon(
    load: &fastfile_t6::ZoneLoad,
    material: &fastfile_t6::LoadedAsset,
    zones: &[&fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
) -> Result<(u32, u32, Vec<u8>), String> {
    let header = &material.header;
    let count = u32::from(*header.get(MATERIAL_TEXTURE_COUNT).ok_or("short material")?);
    let raw = header_u32(header, MATERIAL_TEXTURE_TABLE).ok_or("short material")?;
    if raw == 0 {
        return Err("no textures".to_owned());
    }
    let e = raw - 1;
    let table = fastfile_t6::Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    };
    let defs = (0..count).map(|index| table.at(index * MATERIAL_TEXTURE_DEF));
    let hash = |def: &fastfile_t6::Ptr| load.blocks.u32_at(*def).ok();
    // A picture that fills up has its full self beside an empty one.
    let own = defs.clone().find(|def| hash(def) == Some(COLOR_MAP_HASH));
    let own = own.or_else(|| defs.clone().find(|def| hash(def) == Some(FULL_MAP_HASH)));
    if let Some(def) = own {
        let image = load
            .asset_in(material, def.at(12))
            .ok_or("colour map without an image")?;
        let (name, bytes) = match read_streamed_image(load, image, ipaks) {
            Ok(read) => read,
            Err(error) => header_str(load, &image.header, IMAGE_NAME)
                .and_then(|name| name.strip_prefix(','))
                .and_then(|name| {
                    zones.iter().find_map(|zone| {
                        zone.assets
                            .iter()
                            .filter(|asset| asset.ty == fastfile_t6::AssetType::Image)
                            .filter(|asset| {
                                header_str(zone, &asset.header, IMAGE_NAME) == Some(name)
                            })
                            .find_map(|asset| read_streamed_image(zone, asset, ipaks).ok())
                    })
                })
                .ok_or(error)?,
        };
        return asset_material::decode_iwi_rgba(&bytes).map_err(|e| format!("{name}: {e}"));
    }
    Err("no colour map".to_owned())
}

fn attachment_rest(offset: [f32; 3], angles: [f32; 3]) -> (bevy::math::Quat, bevy::math::Vec3) {
    let [pitch, yaw, roll] = angles.map(f32::to_radians);
    (
        bevy::math::Quat::from_euler(bevy::math::EulerRot::ZYX, yaw, pitch, roll),
        bevy::math::Vec3::from_array(offset),
    )
}

fn capture_content(
    load: &fastfile_t6::ZoneLoad,
    others: &[fastfile_t6::ZoneLoad],
    camo_packs: Option<&fastfile_t6::ZoneLoad>,
    ipaks: &[asset_transport::IPak],
) -> T6Content {
    use fastfile_t6::weapon::{WeaponView, def};
    let mut content = T6Content::default();
    let zones: Vec<&fastfile_t6::ZoneLoad> = std::iter::once(load).chain(others).collect();
    let mut models: BTreeMap<&str, (&fastfile_t6::ZoneLoad, &fastfile_t6::LoadedAsset)> =
        BTreeMap::new();
    for load in std::iter::once(load).chain(others) {
        for asset in &load.assets {
            if let Some(name) = asset_model::T6Model::new(load, asset).and_then(|m| m.name())
                && !name.starts_with(',')
            {
                models.entry(name).or_insert((load, asset));
            }
        }
    }
    let mut wanted: BTreeMap<String, (bool, bool, &'static str)> = BTreeMap::new();
    let mut placements: BTreeMap<String, ([f32; 3], [f32; 3])> = BTreeMap::new();
    let mut copies: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    let mut camo_of: BTreeMap<String, String> = BTreeMap::new();
    for asset in &load.assets {
        let Some(weapon) = WeaponView::new(load, asset) else {
            continue;
        };
        let Some(stand_in) = weapon.name().filter(|name| asset_game::t6_is_taken(name)).and_then(asset_game::t6_stand_in_for) else {
            continue;
        };

        let camo = weapon.def_loaded_asset_name(def::CAMO).map(asset_game::t6_model_name);
        for name in [
            weapon.def_asset_array_name(def::GUN_XMODEL, 0),
            weapon.def_asset_array_name(def::WORLD_MODEL, 0),
        ] {
            if let Some((name, camo)) = name.zip(camo.as_ref()) {
                camo_of.entry(asset_game::t6_model_name(name)).or_insert(camo.clone());
            }
        }
        for (name, view) in [
            (weapon.def_asset_array_name(def::GUN_XMODEL, 0), true),
            (weapon.def_asset_array_name(def::WORLD_MODEL, 0), false),
            (weapon.def_asset_name(def::PROJECTILE_MODEL), false),
        ] {
            if let Some(name) = name {
                wanted
                    .entry(asset_game::t6_model_name(name))
                    .or_insert((view, false, stand_in));
            }
        }
        for unique in weapon.attachment_uniques() {
            let placed = [true, false]
                .into_iter()
                .flat_map(|view| {
                    asset_game::t6_attachment_models(unique, view)
                        .into_iter()
                        .map(move |placed| (placed, view))
                })
                .chain(asset_game::t6_attachment_ads_model(unique).map(|placed| (placed, true)));
            let camo = unique
                .asset_field_name(fastfile_t6::weapon::unique::CAMO)
                .map(asset_game::t6_model_name);
            for (placed, view) in placed {
                if let Some(camo) = &camo {
                    camo_of.entry(placed.copy.clone()).or_insert(camo.clone());
                }
                placements.insert(placed.copy.clone(), (placed.offset, placed.angles));
                wanted
                    .entry(placed.copy.clone())
                    .or_insert((view, false, stand_in));
                copies.insert(placed.copy, (placed.model, placed.tag));
            }
        }
        for view in [true, false] {
            for slot in 0..fastfile_t6::weapon::variant::ATTACH_MODEL_COUNT {
                if let Some((name, offset, angles)) = weapon.attached_model(slot, view) {
                    let name = asset_game::t6_model_name(name);
                    placements.entry(name.clone()).or_insert((offset, angles));
                    wanted.entry(name).or_insert((view, false, stand_in));
                }
            }
        }
    }
    if let Some(&(_, _, stand_in)) = wanted.values().next() {
        wanted.insert(HANDS_MODEL.to_owned(), (true, true, stand_in));
        if let Some(knife) = melee_weapon(load).map(|melee| melee.knife) {
            wanted.entry(knife).or_insert((true, false, stand_in));
        }
    }
    // The killstreaks' own models, dressed like any gun's world model.
    if let Some(&(_, _, stand_in)) = wanted.values().next() {
        for &name in crate::STREAK_MODELS {
            if models.contains_key(name) {
                wanted.entry(name.to_owned()).or_insert((false, false, stand_in));
            }
        }
    }
    content.melee = melee_weapon(load);
    let (mut failed, mut decoded, mut missing) = (0usize, 0usize, 0usize);
    let mut textures = DecodedTextures::new();
    let mut native_textures = DecodedTextures::new();
    for (name, (view, hands, stand_in)) in wanted {
        let copy = copies.get(&name);
        let source = copy.map_or(name.as_str(), |(model, _)| model.as_str());
        let Some(&(load, asset)) = models.get(source) else {
            content
                .report
                .push(format!("t6 content: {name}: in no zone read"));
            continue;
        };
        let Some(model) = asset_model::T6Model::new(load, asset) else {
            continue;
        };
        let Some(mut skel) = asset_model::capture_model_skel_t6(model, |_| None) else {
            failed += 1;
            content
                .report
                .push(format!("t6 content: {name}: model capture failed"));
            continue;
        };
        if let Some(&(offset, angles)) = placements.get(&name)
            && let Some(pose) = skel.pose.as_mut()
        {
            pose.root_rest = Some(attachment_rest(offset, angles));
        }
        if let Some((_, tag)) = copy {
            skel.name = name.clone();
            skel.mount_tag = tag.clone();
        }
        let mut surface_materials = Vec::with_capacity(model.surface_count());
        for surface in 0..model.surface_count() {
            let material = model
                .material_slot(surface)
                .and_then(|slot| load.asset_in(asset, slot));
            let material_name = material
                .and_then(|m| header_str(load, &m.header, 0))
                .map(str::to_owned);
            if let (Some(material), Some(material_name)) = (material, &material_name)
                && !content.materials.contains_key(material_name)
            {
                let reported = content.report.len();
                let mut capture =
                    capture_material(load, material, ipaks, &mut textures, &mut content.report);
                capture.native = model
                    .material_slot(surface)
                    .and_then(|slot| load.blocks.ptr_at(slot).ok().flatten())
                    .and_then(|address| {
                        capture_native(
                            load,
                            &zones,
                            address,
                            material,
                            if hands {
                                ColourMapAlpha::Mask
                            } else {
                                ColourMapAlpha::Gloss
                            },
                            ipaks,
                            &mut native_textures,
                            &mut content.techsets,
                            &mut content.report,
                        )
                    });
                missing += content.report.len() - reported;
                decoded += [&capture.color, &capture.normal, &capture.specular]
                    .iter()
                    .filter(|texture| texture.is_some())
                    .count();
                content.materials.insert(material_name.clone(), capture);
            }
            if let Some((material_name, camo)) = material_name.as_ref().zip(camo_of.get(&name)) {
                content
                    .camos
                    .asset_of
                    .entry(material_name.clone())
                    .or_insert(camo.clone());
            }
            surface_materials.push(material_name);
        }
        if hands {
            content.hands = Some(name.clone());
        }
        content.models.push(T6ModelCapture {
            skel,
            surface_materials,
            view,
            hands,
            stand_in,
        });
    }
    if wears_camos() {
        let zones: Vec<_> = zones.iter().copied().chain(camo_packs).collect();
        capture_camos(&zones, ipaks, &mut native_textures, &mut content);
    }
    content.report.push(format!(
        "t6 content: {} models ({failed} failed), {} materials, {decoded} colour, normal and specular maps decoded, {missing} missing; {} image packages",
        content.models.len(),
        content.materials.len(),
        ipaks.len()
    ));
    content
}

/// Only jmod's own edition offers BO2's camos.
fn wears_camos() -> bool {
    !diag::edition::is_cod_online() && !diag::edition::is_future_warfare()
}

/// Reads the camo assets the captured materials follow, and the images and
/// materials of the camos jmod offers.
fn capture_camos(
    zones: &[&fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    decoded: &mut DecodedTextures,
    content: &mut T6Content,
) {
    use asset_game::Bo2Camo;
    use fastfile_t6::weapon_camo::WeaponCamoView;
    let bare = |name: &str| name.trim_start_matches(',').to_owned();
    let wanted: std::collections::BTreeSet<String> =
        content.camos.asset_of.values().cloned().collect();
    // A patch zone has the same asset with more camos in it.
    let mut found: BTreeMap<String, (&fastfile_t6::ZoneLoad, WeaponCamoView)> = BTreeMap::new();
    let size = |view: &WeaponCamoView| view.sets().len() + view.materials().len();
    for zone in zones {
        for asset in &zone.assets {
            let Some(view) = WeaponCamoView::new(zone, asset) else {
                continue;
            };
            let Some(name) = view.name().filter(|name| wanted.contains(*name)) else {
                continue;
            };
            if found.get(name).is_none_or(|(_, had)| size(had) < size(&view)) {
                found.insert(name.to_owned(), (zone, view));
            }
        }
    }
    let offered = asset_game::camos_of(asset_core::AssetNamespace::T6)
        .iter()
        .filter_map(|camo| asset_game::bo2_camo(camo.number));
    let (mut patterns, mut swaps) = (Vec::new(), Vec::new());
    for camo in offered {
        match camo {
            Bo2Camo::Pattern(index) => patterns.push(index),
            Bo2Camo::Material(index) => swaps.push(index),
        }
    }
    let mut images = std::collections::BTreeSet::new();
    let mut materials = std::collections::BTreeSet::new();
    for (name, (zone, view)) in found {
        let image_name = |image: Option<&fastfile_t6::LoadedAsset>| {
            header_str(zone, &image?.header, IMAGE_NAME).map(bare)
        };
        let material_name = |slot| {
            header_str(zone, &view.material_at(slot)?.header, 0).map(bare)
        };
        let mut gun = T6GunCamos::default();
        for (index, set) in view.sets().into_iter().enumerate() {
            let pattern = patterns.contains(&index).then(|| {
                Some(T6CamoPattern {
                    solid: image_name(set.solid)?,
                    pattern: image_name(set.pattern)?,
                    offset: set.offset,
                    scale: set.scale,
                })
            });
            let pattern = pattern.flatten();
            if let Some(pattern) = &pattern {
                images.extend([pattern.solid.clone(), pattern.pattern.clone()]);
            }
            gun.patterns.push(pattern);
        }
        for (index, groups) in view.materials().into_iter().enumerate() {
            let mut swap = BTreeMap::new();
            for group in groups.iter().filter(|_| swaps.contains(&index)) {
                for &(base, worn) in &group.pairs {
                    let Some((base, worn)) = material_name(base).zip(material_name(worn)) else {
                        continue;
                    };
                    materials.insert(worn.clone());
                    swap.insert(
                        base,
                        T6CamoSwap {
                            worn,
                            replace: group.replace,
                            constants: group.constants,
                        },
                    );
                }
            }
            gun.swaps.push(swap);
        }
        content.camos.assets.insert(name, gun);
    }
    for zone in zones {
        for asset in &zone.assets {
            match asset.ty {
                fastfile_t6::AssetType::Image if asset.header[4] != 0 => {
                    let Some(name) = header_str(zone, &asset.header, IMAGE_NAME).map(bare) else {
                        continue;
                    };
                    if images.remove(&name) {
                        match decode_map_image(zone, asset, ipaks) {
                            Ok(image) => {
                                content.camos.images.insert(name, Arc::new(image.into()));
                            }
                            Err(error) => {
                                content.report.push(format!("t6 camo image {name}: {error}"));
                            }
                        }
                    }
                }
                fastfile_t6::AssetType::Material => {
                    let Some(name) = header_str(zone, &asset.header, 0)
                        .filter(|name| !name.starts_with(',') && materials.remove(*name))
                    else {
                        continue;
                    };
                    let nowhere = fastfile_t6::Ptr { block: 0, offset: 0 };
                    if let Some(native) = capture_native(
                        zone,
                        zones,
                        nowhere,
                        asset,
                        ColourMapAlpha::Gloss,
                        ipaks,
                        decoded,
                        &mut content.techsets,
                        &mut content.report,
                    ) {
                        content.camos.materials.insert(name.to_owned(), native);
                    }
                }
                _ => {}
            }
        }
    }
    content.report.push(format!(
        "t6 camos: {} guns and attachments, {} pattern images ({} in no zone read), {} materials ({} in no zone read)",
        content.camos.assets.len(),
        content.camos.images.len(),
        images.len(),
        content.camos.materials.len(),
        materials.len()
    ));
}

/// Machines and boxes as walls: the maps' scripts bring those along.
fn zombies_solids(text: &str, models: &[(String, Arc<asset_model::ModelSkel>)]) -> Vec<asset_world::ClipBrush> {
    asset_world::bo2_zombies_fixtures(text)
        .into_iter()
        .filter_map(|(model, at, yaw)| {
            let skel = &models.iter().find(|(name, _)| *name == model)?.1;
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for point in &skel.positions {
                for axis in 0..3 {
                    lo[axis] = lo[axis].min(point[axis]);
                    hi[axis] = hi[axis].max(point[axis]);
                }
            }
            let (sin, cos) = yaw.to_radians().sin_cos();
            let mut planes = vec![[0.0, 0.0, 1.0, at[2] + hi[2]], [0.0, 0.0, -1.0, -(at[2] + lo[2])]];
            for (n, reach) in [([cos, sin], [lo[0], hi[0]]), ([-sin, cos], [lo[1], hi[1]])] {
                let d = n[0] * at[0] + n[1] * at[1];
                planes.push([n[0], n[1], 0.0, d + reach[1]]);
                planes.push([-n[0], -n[1], 0.0, -(d + reach[0])]);
            }
            Some(asset_world::ClipBrush {
                contents: 1,
                plane_surface_flags: vec![0; planes.len()],
                planes,
                glass_encoded: 0,
            })
        })
        .collect()
}

#[path = "bo2_fences.rs"]
mod bo2_fences;

#[path = "bo2_effects.rs"]
mod bo2_effects;
pub use bo2_effects::Bo2Effects;

#[path = "bo2_hud.rs"]
mod bo2_hud;
pub use bo2_hud::want_bo2_zombies_hud;
#[path = "bo2_chalk.rs"]
mod bo2_chalk;

#[path = "bo2_voices.rs"]
mod bo2_voices;

const FX_ELEM_DEF: u32 = 292;
const FX_ELEM_TYPE: usize = 184;
const FX_ELEM_VEL_SAMPLES: usize = 188;
const FX_ELEM_VIS_SAMPLES: usize = 192;
const FX_ELEM_VISUALS: u32 = 196;
const FX_ELEM_CHILDREN: [usize; 3] = [224, 228, 232];
const FX_ELEM_VEL_SAMPLE: usize = 96;
const FX_ELEM_VIS_SAMPLE: usize = 48;
const FX_EFFECT_DEF_ELEMS: usize = 28;
const FX_ELEM_LAST_SPRITE: u8 = 6;
const FX_ELEM_MODEL: u8 = 7;
const FX_ELEM_SOUND: u8 = 10;
const FX_ELEM_RUNNER: u8 = 12;



/// T6's camera region in IW4 terms (from upstream): T6 adds lit
/// quasi-opaque (2) and light-map opaque (6), splits emissive three ways
/// and numbers "none" (shadow-only, as tree gobo cards) 10.
fn camera_region(t6: u8) -> u8 {
    match t6 {
        0 | 2 | 6 => asset_iw4::CAMERA_REGION_LIT_OPAQUE,
        1 => asset_iw4::CAMERA_REGION_LIT_TRANS,
        3..=5 => asset_iw4::CAMERA_REGION_EMISSIVE,
        7 => asset_iw4::CAMERA_REGION_DEPTH_HACK,
        _ => asset_iw4::CAMERA_REGION_NONE,
    }
}

fn native_material_seed(
    path: &Path,
    name: &str,
    material: &fastfile_t6::LoadedAsset,
    technique_set: &str,
    is_sky: bool,
    draw: asset_material::t6_techset::T6Draw,
    materials: &mut asset_material::MaterialCatalog,
    load: &fastfile_t6::ZoneLoad,
) -> Result<usize, String> {
    use asset_world::world_t6::Reader;
    let h = &material.header;
    let mut states = Vec::new();
    if h[86] > 0 {
        let table = Reader::ptr(h, 104)?;
        for i in 0..h[86] {
            let b = load
                .blocks
                .bytes(table.at(u32::from(i) * 20), 8)
                .map_err(|e| format!("T6 material states: {e:?}"))?;
            states.push([Reader::word(b, 0)?, Reader::word(b, 4)?]);
        }
    }
    let state_bits_entry = asset_material::t6_techset::remap_t6_state_bits_entry(
        h[48..84].try_into().unwrap(),
        &mut states,
        draw,
    );
    let seed = materials.link_material(asset_material::AuthoredMaterial {
        stencil_ref_mask: None,
        name: asset_core::AssetRef::Real(name.to_owned()),
        namespace: asset_core::AssetNamespace::T6,
        technique_set: asset_core::AssetRef::Real(
            asset_material::t6_techset::T6Draw::Lit.technique_set_name(technique_set),
        ),
        technique_set_edge: Default::default(),
        draw_surf: u64::from_le_bytes(h[16..24].try_into().unwrap()),
        sort_key: if is_sky {
            asset_iw4::SORT_KEY_SKYBOX
        } else {
            h[9]
        },
        info_game_flags: h[4],
        texture_atlas: Some([h[10], h[11]]),
        surface_type_bits: Some(Reader::word(h, 24)?),
        state_flags: h[87],
        camera_region: if is_sky {
            asset_iw4::CAMERA_REGION_LIT_OPAQUE
        } else {
            camera_region(h[88])
        },
        state_bits: states,
        state_bits_entry: Some(state_bits_entry),
        t5_state_bits_entry: None,
        iw5_state_bits_entry: None,
        technique_table: None,
        route: None,
        textures: Vec::new(),
        constants: Vec::new(),
        zone: asset_core::ZoneOwner::from_zone_path(path),
        deferred: false,
    });
    Ok(seed)
}

fn capture_bodies(
    path: &Path,
    factions: &[fastfile_t6::ZoneLoad],
    shared: &[fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    kits: asset_model::SoldierKits,
    materials: &mut asset_material::MaterialCatalog,
    report: &mut Vec<String>,
) -> Result<asset_model::BodyMeshBuild, String> {
    let names: Vec<String> = [kits.allies.as_ref(), kits.axis.as_ref()]
        .into_iter()
        .flatten()
        .map(|kit| kit.body.clone())
        .collect();
    let mut bodies = capture_named_bodies(
        path,
        factions,
        shared,
        ipaks,
        &names,
        &[],
        true,
        materials,
        report,
    )?
    .0;
    bodies.set_kits(kits);
    materials.resolve_technique_set_edges();
    Ok(bodies)
}

/// The named soldier models (bodies and heads) of `factions`, each with its
/// materials linked into `materials` and their images decoded. `strict`
/// fails on the first model that cannot be captured; otherwise it is left
/// out and reported.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn capture_named_bodies(
    path: &Path,
    factions: &[fastfile_t6::ZoneLoad],
    shared: &[fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    names: &[String],
    arm_names: &[String],
    strict: bool,
    materials: &mut asset_material::MaterialCatalog,
    report: &mut Vec<String>,
) -> Result<(asset_model::BodyMeshBuild, asset_model::FpvMeshBuild), String> {
    let mut bodies = asset_model::BodyMeshBuild::default();
    let mut arms = asset_model::FpvMeshBuild::default();
    let zones: Vec<_> = factions.iter().chain(shared).collect();
    let mut decoded = DecodedTextures::new();
    let mut techsets = BTreeMap::new();
    let mut bound = BTreeMap::new();
    for name in names {
        if bodies.get(name).is_some() {
            continue;
        }
        let captured = capture_one_body(
            path,
            factions,
            &zones,
            ipaks,
            name,
            strict,
            &mut decoded,
            &mut techsets,
            &mut bound,
            materials,
            report,
        );
        match captured {
            Ok(skel) => bodies.insert_captured(skel, Some(materials)),
            Err(error) if strict => return Err(error),
            Err(error) => report.push(error),
        }
    }
    // First-person sleeves, captured as a body is (they skin the same way).
    for name in arm_names {
        let captured = capture_one_body(
            path,
            factions,
            &zones,
            ipaks,
            name,
            false,
            &mut decoded,
            &mut techsets,
            &mut bound,
            materials,
            report,
        );
        match captured {
            Ok(skel) => arms.insert_in(asset_core::AssetNamespace::T6, skel, Some(materials)),
            Err(error) => report.push(error),
        }
    }
    Ok((bodies, arms))
}

#[allow(clippy::too_many_arguments)]
fn capture_one_body(
    path: &Path,
    factions: &[fastfile_t6::ZoneLoad],
    zones: &[&fastfile_t6::ZoneLoad],
    ipaks: &[asset_transport::IPak],
    name: &String,
    strict: bool,
    decoded: &mut DecodedTextures,
    techsets: &mut BTreeMap<String, asset_material::t6_techset::T6TechniqueSet>,
    bound: &mut BTreeMap<String, asset_core::WalkLocalMaterialIndex>,
    materials: &mut asset_material::MaterialCatalog,
    report: &mut Vec<String>,
) -> Result<asset_model::ModelSkel, String> {
    use asset_core::WalkLocalMaterialIndex;
    {
        let (load, asset, model) = factions
            .iter()
            .find_map(|load| {
                load.assets.iter().find_map(|asset| {
                    let model = asset_model::T6Model::new(load, asset)?;
                    (model.name() == Some(name.as_str())).then_some((load, asset, model))
                })
            })
            .ok_or_else(|| format!("T6 body {name}: model missing"))?;
        let mut rows = Vec::with_capacity(model.surface_count());
        for surface in 0..model.surface_count() {
            let row = (|| -> Result<WalkLocalMaterialIndex, String> {
                let slot = model
                    .material_slot(surface)
                    .ok_or("T6 body material slot missing")?;
                let material = load
                    .asset_in(asset, slot)
                    .ok_or("T6 body material missing")?;
                let raw_name =
                    header_str(load, &material.header, 0).ok_or("T6 body material name missing")?;
                let material_name = asset_core::AssetRef::bare_name(raw_name);
                if let Some(&row) = bound.get(material_name) {
                    return Ok(row);
                }
                let address = load
                    .blocks
                    .ptr_at(slot)
                    .map_err(|e| format!("T6 body material pointer: {e:?}"))?
                    .ok_or("T6 body material null")?;
                let (material_load, material) = if raw_name.starts_with(',') {
                    zones
                        .iter()
                        .find_map(|zone| {
                            zone.assets
                                .iter()
                                .find(|asset| {
                                    asset.ty == fastfile_t6::AssetType::Material
                                        && header_str(zone, &asset.header, 0) == Some(material_name)
                                })
                                .map(|asset| (*zone, asset))
                        })
                        .ok_or_else(|| {
                            format!("T6 body material {material_name}: definition missing")
                        })?
                } else {
                    (load, material)
                };
                let native = capture_native(
                    material_load,
                    zones,
                    address,
                    material,
                    ColourMapAlpha::Mask,
                    ipaks,
                    decoded,
                    techsets,
                    report,
                )
                .ok_or_else(|| format!("T6 body material {material_name}: native capture failed"))?;
                let set = &techsets[&native.technique_set];
                let (draw, state) = native_draw(&native, set);
                materials.link_t6_technique_set(set, draw, report);
                let seed = native_material_seed(
                    path,
                    material_name,
                    material,
                    &set.name,
                    false,
                    draw,
                    materials,
                    material_load,
                )?;
                let row = materials
                    .t6_material(
                        seed,
                        material_name,
                        set,
                        &native.textures,
                        native.constants,
                        state,
                        draw,
                    )
                    .ok_or("T6 body material link failed")?;
                let row = WalkLocalMaterialIndex::from_walk(row);
                bound.insert(material_name.to_owned(), row);
                Ok(row)
            })();
            match row {
                Ok(row) => rows.push(Some(row)),
                // A donor body keeps its other surfaces (a missing eye
                // material leaves the eye undrawn).
                Err(error) if !strict => {
                    report.push(format!("T6 body {name}: {error}; surface left undrawn"));
                    rows.push(None);
                }
                Err(error) => return Err(error),
            }
        }
        let skel = asset_model::capture_model_skel_t6(model, |surface| rows[surface])
            .ok_or_else(|| format!("T6 body {name}: skeleton capture failed"))?;
        report.push(format!(
            "T6 body {name}: {} bones, {} vertices, {} surfaces",
            skel.bones.len(),
            skel.positions.len(),
            skel.surface_materials.len()
        ));
        Ok(skel)
    }
}

/// Walks a Black Ops II zone (a faction zone or a Zombies map) for its
/// soldiers alone, for the Sandbox skin index and donors: every wearable
/// body and head's name, and the ones `keep` wants with their materials
/// linked and images decoded.
pub(crate) fn walk_soldier_donor_t6(
    path: &Path,
    seed: asset_material::MaterialCatalog,
    keep: &dyn Fn(&str) -> bool,
    wanted_arms: &[String],
) -> Result<super::iw4::SoldierDonor, String> {
    let started = std::time::Instant::now();
    let image = asset_transport::open_t6_zone(path).map_err(|error| format!("open: {error:?}"))?;
    // A faction or Zombies zone has its cast before its sounds, where the
    // walk may stop; a campaign level goes on with more of it after them.
    let whole = part_of(path) == Part::Campaign;
    let (load, walked) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, ty| {
        whole || ty != fastfile_t6::AssetType::SoundBank
    });
    drop(image);
    let mut report = vec![match &walked {
        Ok(_) => format!("walked {} assets", load.assets.len()),
        Err(error) => format!("walk stopped after {} assets — {error:?}", load.assets.len()),
    }];
    // Every soldier model, without materials: enough to tell which can be worn.
    let mut found = asset_model::BodyMeshBuild::default();
    let mut zone_arms: Vec<String> = Vec::new();
    for asset in &load.assets {
        let Some(model) = asset_model::T6Model::new(&load, asset) else {
            continue;
        };
        let Some(name) = model.name() else {
            continue;
        };
        if !name.starts_with(',')
            && asset_model::is_arms_model(name)
            && !zone_arms.iter().any(|n| n == name)
        {
            zone_arms.push(name.to_owned());
        }
        if name.starts_with(',')
            || asset_model::model_kind(name) != Some(asset_model::ModelKind::Soldier)
        {
            continue;
        }
        if let Some(skel) = asset_model::capture_model_skel_t6(model, |_| None) {
            found.insert(skel);
        }
    }
    let names: Vec<String> = found
        .wearable_bodies()
        .into_iter()
        .chain(found.wearable_heads())
        .map(str::to_owned)
        .collect();
    drop(found);
    let wanted: Vec<String> = names.iter().filter(|name| keep(name)).cloned().collect();
    let mut materials = seed;
    let mut bodies = Vec::new();
    let mut arms = asset_model::FpvMeshBuild::default();
    // A zone may lend sleeves alone (for a body from another level).
    if !wanted.is_empty() || !wanted_arms.is_empty() {
        // Materials a zone names by stub are defined in the shared zones.
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let shared_names = shared_zone_names(path);
        // A Zombies mode zone (`so_zclassic_zm_prison`) names its map's
        // materials too, and a part of a campaign level (`angola_2_gump_river`)
        // its level's.
        let map_zone = stem
            .strip_prefix("so_")
            .and_then(|rest| rest.split_once("_zm_"))
            .map(|(_, map)| format!("zm_{map}.ff"))
            .into_iter()
            .chain(stem.split_once("_gump_").into_iter().flat_map(|(level, _)| {
                // Afghanistan keeps its cast's in its `so_cmp_` zone.
                [format!("{level}.ff"), format!("so_cmp_{level}.ff")]
            }));
        let shared: Vec<fastfile_t6::ZoneLoad> = shared_names
            .into_iter()
            .map(str::to_owned)
            .chain(map_zone)
            .filter_map(|name| {
                let image = asset_transport::open_t6_zone(path.with_file_name(&name)).ok()?;
                let (load, result) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, ty| {
                    whole || ty != fastfile_t6::AssetType::SoundBank
                });
                if let Err(error) = result {
                    report.push(format!("shared zone {name}: {error:?}"));
                }
                Some(load)
            })
            .collect();
        let ipaks = open_ipaks(path, &mut report);
        let factions = vec![load];
        let (mut build, captured_arms) = capture_named_bodies(
            path,
            &factions,
            &shared,
            &ipaks,
            &wanted,
            wanted_arms,
            false,
            &mut materials,
            &mut report,
        )?;
        arms = captured_arms;
        materials.resolve_technique_set_edges();
        bodies = build.take_where(|_| true);
        let mut keep_materials: std::collections::HashSet<String> = bodies
            .iter()
            .flat_map(|(_, entry)| entry.material_keys.iter().flatten())
            .map(|key| key.name.as_str().to_owned())
            .collect();
        for index in 0..arms.len() {
            if let Some(entry) = arms.get_at(index) {
                keep_materials.extend(
                    entry
                        .material_keys
                        .iter()
                        .flatten()
                        .map(|key| key.name.as_str().to_owned()),
                );
            }
        }
        materials.retain_materials(|material| keep_materials.contains(material.name.as_str()));
        report.push(format!(
            "{} bodies, {} sleeves, {} materials; total {:.0}ms",
            bodies.len(),
            arms.len(),
            materials.materials.len(),
            started.elapsed().as_secs_f32() * 1000.0
        ));
    }
    Ok(super::iw4::SoldierDonor {
        bodies,
        materials,
        names,
        vehicles: Vec::new(),
        props: Vec::new(),
        models: Vec::new(),
        arms,
        arm_names: zone_arms,
        outfit_kits: Vec::new(),
        report,
    })
}

/// Which part of BO2 a zone belongs to: each has shared zones of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Multiplayer,
    Zombies,
    Campaign,
}

fn part_of(path: &Path) -> Part {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if stem.starts_with("zm_") || stem.contains("_zm") {
        Part::Zombies
    } else if stem.starts_with("mp_") || stem.contains("_mp") {
        Part::Multiplayer
    } else {
        Part::Campaign
    }
}

/// The zones that define what a map or faction zone only names.
fn shared_zone_names(path: &Path) -> [&'static str; 2] {
    match part_of(path) {
        Part::Multiplayer => ["code_post_gfx_mp.ff", "common_mp.ff"],
        Part::Zombies => ["code_post_gfx_zm.ff", "common_zm.ff"],
        Part::Campaign => ["code_post_gfx.ff", "common.ff"],
    }
}

fn model_named<'a>(
    zone: &'a fastfile_t6::ZoneLoad,
    name: &str,
) -> Option<asset_model::T6Model<'a>> {
    let asset = zone.assets.iter().find(|asset| {
        asset.ty == fastfile_t6::AssetType::XModel
            && header_str(zone, &asset.header, 0) == Some(name)
    })?;
    asset_model::T6Model::new(zone, asset)
}

/// TranZit keeps the props of each area in a zone of its own
/// (`zm_transit_gump_diner`), which the game swaps in as the bus gets there.
/// Sandbox has them all.
/// A match of Zombies has its cast in one more, `mode`.
fn area_zones(path: &Path, mode: Option<&str>, report: &mut Vec<String>) -> Vec<fastfile_t6::ZoneLoad> {
    let (Some(stem), Some(dir)) = (path.file_stem().and_then(|s| s.to_str()), path.parent()) else {
        return Vec::new();
    };
    let prefix = format!("{stem}_gump_");
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(&prefix) && name.ends_with(".ff"))
        .collect();
    names.sort();
    names.extend(mode.map(|mode| format!("{mode}.ff")));
    let mut loads = Vec::new();
    for name in names {
        let Ok(image) = asset_transport::open_t6_zone(dir.join(&name)) else {
            continue;
        };
        let Ok(schema) = schema() else { break };
        let (load, walked) = fastfile_t6::load_zone(schema, &image.bytes, |_, _| true);
        report.push(format!("T6 area zone {name}: {} assets, {walked:?}", load.assets.len()));
        loads.push(load);
    }
    loads
}

fn map_teams(
    path: &Path,
    report: &mut Vec<String>,
) -> Result<
    (
        asset_game::MapTeamSettings,
        Vec<fastfile_t6::ZoneLoad>,
        asset_model::SoldierKits,
    ),
    String,
> {
    use asset_core::{AssetKey, AssetKind, AssetNamespace};
    let patch = patch_zone(path, "patch_mp.ff", report).ok_or("T6 map table zone missing")?;
    let table = patch
        .assets
        .iter()
        .filter_map(|a| asset_game::capture_t6_string_table(&patch, a))
        .find(|t| t.name == "mp/mapstable.csv");
    let table = table.ok_or("T6 map faction table missing")?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("T6 map name missing")?;
    let row = (0..table.rows)
        .find(|&r| table.cell(r as i32, 0) == stem)
        .ok_or("T6 map absent from faction table")?;
    let mut settings = asset_game::MapTeamSettings::default();
    let mut kits = asset_model::SoldierKits::default();
    let mut loads = Vec::new();
    for (index, column) in [1, 2].into_iter().enumerate() {
        let faction = table.cell(row as i32, column);
        let faction_path = path.with_file_name(format!("faction_{faction}_mp.ff"));
        let image = asset_transport::open_t6_zone(&faction_path)
            .map_err(|e| format!("T6 faction {faction}: {e:?}"))?;
        let (load, walk) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
        walk.map_err(|e| format!("T6 faction {faction}: {e:?}"))?;
        let script_name = format!("maps/mp/teams/_teamset_{faction}.gsc");
        let script = load
            .assets
            .iter()
            .find(|a| {
                a.ty == fastfile_t6::AssetType::Script
                    && header_str(&load, &a.header, 0) == Some(script_name.as_str())
            })
            .ok_or("T6 faction script missing")?;
        let data = load
            .blocks
            .bytes(
                decode_ptr(header_u32(&script.header, 8).ok_or("T6 faction script pointer")?)
                    .ok_or("T6 faction script null")?,
                header_u32(&script.header, 4).ok_or("T6 faction script length")? as usize,
            )
            .map_err(|e| format!("T6 faction script: {e:?}"))?;
        let properties =
            asset_game::t6_team_properties(data).ok_or("T6 faction properties unreadable")?;
        let value = |key: &str| properties.get(key).cloned();
        let key = |name, kind| {
            value(name).and_then(|name| AssetKey::new(AssetNamespace::T6, kind, name).ok())
        };
        let color = value("g_TeamColor_").and_then(|s| {
            let values: Vec<f32> = s
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            values.try_into().ok()
        });
        let icon = key("icons", AssetKind::Material);
        let name = key("g_TeamName_", AssetKind::Localize);
        if index == 0 {
            settings.allies = icon;
            settings.allies_name = name;
            settings.allies_color = color;
        } else {
            settings.axis = icon;
            settings.axis_name = name;
            settings.axis_color = color;
        }
        let team = if index == 0 { "allies" } else { "axis" };
        if properties.contains_key("attackers") {
            settings.attackers = Some(team.into());
        }
        if properties.contains_key("defenders") {
            settings.defenders = Some(team.into());
        }
        report.push(format!(
            "T6 faction {team}: {faction}, voice={:?}, icon={:?}",
            value("voice"),
            value("icons")
        ));
        let names: Vec<String> = load
            .assets
            .iter()
            .filter_map(|asset| {
                asset_model::T6Model::new(&load, asset)?
                    .name()
                    .map(str::to_owned)
            })
            .collect();
        let mut faction_kits = asset_model::soldier_kits(&names);
        // jmod's kit naming may not read the faction's soldier; its team then
        // wears the MW2 kit and the map still loads.
        match faction_kits.allies.take().or(faction_kits.axis.take()) {
            Some(kit) if index == 0 => kits.allies = Some(kit),
            Some(kit) => kits.axis = Some(kit),
            None => report.push(format!("T6 faction {faction}: soldier model missing")),
        }
        loads.push(load);
        if let Some(zone) = path.parent().and_then(Path::parent) {
            let localized = zone
                .join("english")
                .join(format!("en_faction_{faction}_mp.ff"));
            if localized.exists() {
                let image = asset_transport::open_t6_zone(&localized)
                    .map_err(|e| format!("T6 localized faction: {e:?}"))?;
                let (load, walk) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
                walk.map_err(|e| format!("T6 localized faction: {e:?}"))?;
                loads.push(load);
            }
        }
    }
    Ok((settings, loads, kits))
}

impl ZoneLane for T6Lane {
    fn game(&self) -> ZoneGame {
        Self::GAME
    }

    fn capabilities(&self) -> &'static [(PreparedCapability, LaneStatus)] {
        Self::CAPABILITIES
    }

    fn load_world(
        &self,
        path: &Path,
        image: &ZoneImage,
        progress: &LoadProgress,
        _shared_surfaces: asset_model::SharedXModelSurfaces,
        material_seed: asset_material::MaterialCatalog,
        _common_film_visions: &mut BTreeMap<
            String,
            Result<asset_world::FilmVision, asset_world::FilmVisionParseError>,
        >,
    ) -> LoadedWorld {
        let stage = progress.begin_scoped(StageId::MapAssets, "t6_world", None);
        let result = (|| -> Result<LoadedWorld, String> {
            use asset_core::AssetNamespace;
            use asset_world::world_t6::{
                Reader, build_clip_collision, build_world_draw, entity_string,
            };
            let (load, walked) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
            walked.map_err(|e| format!("T6 map walk: {e:?}"))?;
            let mut report = vec![format!("T6 map: {} assets", load.assets.len())];
            let world_asset = load
                .assets
                .iter()
                .find(|a| a.ty == fastfile_t6::AssetType::GfxWorld)
                .ok_or("T6 GfxWorld missing")?;
            let view = fastfile_t6::world::WorldView::new(&load, world_asset)
                .map_err(|e| format!("T6 GfxWorld: {e:?}"))?;
            let ipaks = open_ipaks(path, &mut report);
            let shared_loads = shared_zone_names(path)
                .into_iter()
                .map(|name| {
                    let image = asset_transport::open_t6_zone(path.with_file_name(name))
                        .map_err(|error| format!("T6 shared image zone {name}: {error:?}"))?;
                    let (load, result) =
                        fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
                    result.map_err(|error| format!("T6 shared image zone {name}: {error:?}"))?;
                    Ok(load)
                })
                .collect::<Result<Vec<_>, String>>()?;
            let place = path
                .file_stem()
                .and_then(|stem| asset_world::bo2_zombies_place(&crate::match_load::bo2_level(stem.to_str()?)));
            let gump_loads = area_zones(path, place.and_then(|place| place.zone), &mut report);
            let image_loads: Vec<_> =
                std::iter::once(&load).chain(&shared_loads).chain(&gump_loads).collect();
            // A model the map only names (`,ap_table01`) is defined in the zone
            // of the area it stands in.
            let define = |asset| -> Option<(&fastfile_t6::ZoneLoad, asset_model::T6Model)> {
                let model = asset_model::T6Model::new(&load, asset)?;
                let Some(wanted) = model.name().and_then(|name| name.strip_prefix(',')) else {
                    return Some((&load, model));
                };
                image_loads[1..]
                    .iter()
                    .find_map(|zone| Some((*zone, model_named(zone, wanted)?)))
                    .or(Some((&load, model)))
            };
            let mut materials = material_seed;
            let mut decoded = DecodedTextures::new();
            let mut techsets = BTreeMap::new();
            let mut material_rows = BTreeMap::new();
            let mut layer_formats = BTreeMap::new();
            let sky_name = header_str(&load, &world_asset.header, 36);
            let sky_model = sky_name
                .and_then(|name| {
                    load.assets.iter().find(|asset| {
                        asset.ty == fastfile_t6::AssetType::XModel
                            && header_str(&load, &asset.header, 0) == Some(name)
                    })
                })
                .and_then(|asset| asset_model::T6Model::new(&load, asset));
            let world_materials = view
                .surfaces()
                .map(|surface| surface.material().ok_or("T6 surface material missing"))
                .collect::<Result<Vec<_>, _>>()?;
            let mut sky_materials = Vec::new();
            if let Some(model) = sky_model {
                for surface in 0..model.surface_count() {
                    let material = model
                        .material_slot(surface)
                        .and_then(|slot| load.asset_at(slot))
                        .ok_or("T6 sky material missing")?;
                    sky_materials.push(material);
                }
            }
            let smodel_slots = match Reader::word(&world_asset.header, 784)? {
                0 => Vec::new(),
                count => {
                    let rows = Reader::ptr(&world_asset.header, 876)?;
                    (0..count).map(|i| rows.at(i * 152 + 56)).collect()
                }
            };
            let mut smodels: Vec<(
                &fastfile_t6::LoadedAsset,
                &fastfile_t6::ZoneLoad,
                asset_model::T6Model,
            )> = Vec::new();
            for &slot in &smodel_slots {
                let Some(asset) = load.asset_in(world_asset, slot) else {
                    continue;
                };
                if smodels.iter().any(|(seen, ..)| std::ptr::eq(*seen, asset)) {
                    continue;
                }
                if let Some((zone, model)) = define(asset) {
                    smodels.push((asset, zone, model));
                }
            }
            let entities = entity_string(&load)?;
            let zombies_text = place.map(|place| asset_world::bo2_zombies_text(entities, place));
            let entities = zombies_text.as_deref().unwrap_or(entities);
            let xmodel_named = |name: &str| {
                let name = asset_model::variant_of(name);
                load.assets.iter().find(|asset| {
                    asset.ty == fastfile_t6::AssetType::XModel
                        && header_str(&load, &asset.header, 0) == Some(name)
                })
            };
            let script_models = asset_world::script_model_placements_from_entity_text(entities);
            let mut script_missing = std::collections::BTreeSet::new();
            for placement in &script_models {
                let Some(asset) = xmodel_named(&placement.model) else {
                    script_missing.insert(placement.model.clone());
                    continue;
                };
                if smodels.iter().any(|(seen, ..)| std::ptr::eq(*seen, asset)) {
                    continue;
                }
                if let Some((zone, model)) = define(asset) {
                    smodels.push((asset, zone, model));
                }
            }
            // What a match of Zombies puts there itself.
            let zombies_model = |name: &str| {
                zombies_text.is_some()
                    && ["c_zom", "zombie_", "p6_anim_zm_", "p6_zm_screecher_hole", "t6_wpn_", "p6_zm_vending", "p6_zm_tm_vending", "p6_zm_perk_vulture", "ch_tombstone1", "veh_t6_dlc_zm_robot_", "veh_t6_dlc_zm_biplane", "veh_t6_dlc_zm_quadrotor", "p6_zm_tm_quadrotor_stand", "p6_zm_tm_shovel", "p6_zm_tm_dig_mound", "p6_zm_tm_orb_", "p6_zm_tm_note_rock_01_anim", "p6_zm_tm_blood_power_up", "p6_zm_tm_soul_box", "p6_zm_tm_challenge_box", "p6_zm_tm_tablet", "p6_zm_tm_staff_holder", "p_rus_alarm_button", "p6_zm_bu_gallows", "p6_zm_bu_guillotine", "p6_zm_bu_ether_amplifier", "p6_zm_bu_lantern_silver_on", "p6_zm_bu_sign_tunnel_", "p6_zm_bu_bulb_puzzle_machine", "p6_zm_bu_button", "p6_zm_bu_maze_switch_", "p6_zm_bu_target", "p6_zm_hr_lion_statue_ball"]
                        .iter()
                        .any(|kind| name.starts_with(kind))
                    && !name.ends_with("_view")
            };
            for asset in load.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::XModel) {
                if header_str(&load, &asset.header, 0).is_some_and(zombies_model)
                    && !smodels.iter().any(|(seen, ..)| std::ptr::eq(*seen, asset))
                    && let Some((zone, model)) = define(asset)
                {
                    smodels.push((asset, zone, model));
                }
            }
            // The cast may be in the mode's own zone.
            for zone in gump_loads.iter().filter(|_| place.is_some_and(|place| place.zone.is_some())) {
                for asset in zone.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::XModel) {
                    let Some(name) = header_str(zone, &asset.header, 0) else {
                        continue;
                    };
                    let placed = script_missing.contains(name);
                    if !(placed || zombies_model(name)) || smodels.iter().any(|(.., model)| model.name() == Some(name)) {
                        continue;
                    }
                    smodels.extend(asset_model::T6Model::new(zone, asset).map(|model| (asset, zone, model)));
                }
            }
            if zombies_text.is_some() {
                // Power-ups lie in the zone every map shares.
                for name in ["zombie_ammocan", "zombie_skull", "zombie_x2_icon", "zombie_bomb", "zombie_carpenter", "zombie_firesale", "zombie_pickup_minigun", "zombie_pickup_perk_bottle", "zombie_teddybear"] {
                    if smodels.iter().any(|(.., model)| model.name() == Some(name)) {
                        continue;
                    }
                    let found = shared_loads.iter().find_map(|zone| {
                        let asset = zone.assets.iter().find(|a| {
                            a.ty == fastfile_t6::AssetType::XModel && header_str(zone, &a.header, 0) == Some(name)
                        })?;
                        Some((asset, zone, asset_model::T6Model::new(zone, asset)?))
                    });
                    smodels.extend(found);
                }
            }
            let painted = world_materials.iter().any(|m| header_str(&load, &m.header, 0).is_some_and(bo2_chalk::is_painted));
            let map_has_drawings = zombies_text.as_deref().is_some_and(|text| text.contains(asset_world::BO2_DRAWING));
            let chalks: Vec<_> = zombies_text
                .as_deref()
                .map(asset_world::bo2_wall_guns)
                .unwrap_or_default()
                .into_iter()
                .filter(|_| !painted)
                .filter_map(|(gun, origin, angles)| Some((bo2_chalk::find(&image_loads, &gun)?, Some((origin, angles)), gun)))
                // Buried's drawings lie about, for the players to put up.
                .chain(asset_world::BO2_DRAWN_GUNS.iter().filter(|_| map_has_drawings).filter_map(|gun| {
                    Some((bo2_chalk::find(&image_loads, gun)?, None, (*gun).to_owned()))
                }))
                .collect();
            let smodel_materials: Vec<_> = smodels
                .iter()
                .flat_map(|(_, zone, model)| {
                    (0..model.surface_count()).filter_map(|surface| {
                        Some((*zone, zone.asset_at(model.material_slot(surface)?)?))
                    })
                })
                .chain(chalks.iter().map(|(chalk, ..)| (chalk.zone, chalk.material)))
                .collect();
            let mut surface_materials = Vec::with_capacity(world_materials.len());
            let mut surface_layer_formats = Vec::with_capacity(world_materials.len());
            for (zone, material) in world_materials
                .iter()
                .chain(&sky_materials)
                .map(|material| (&load, *material))
                .chain(smodel_materials)
            {
                let name = header_str(zone, &material.header, 0)
                    .ok_or("T6 material name missing")?
                    .to_owned();
                let row = if let Some(row) = material_rows.get(&name) {
                    *row
                } else {
                    // A stub (`,mc/lambert1`) is defined in a shared zone.
                    let (from, material) = name
                        .strip_prefix(',')
                        .and_then(|wanted| {
                            image_loads.iter().find_map(|zone| {
                                let found = zone.assets.iter().find(|asset| {
                                    asset.ty == fastfile_t6::AssetType::Material
                                        && header_str(zone, &asset.header, 0) == Some(wanted)
                                })?;
                                Some((*zone, found))
                            })
                        })
                        .unwrap_or((zone, material));
                    let native = capture_native(
                        from,
                        &image_loads,
                        fastfile_t6::Ptr {
                            block: 0,
                            offset: 0,
                        },
                        material,
                        ColourMapAlpha::Gloss,
                        &ipaks,
                        &mut decoded,
                        &mut techsets,
                        &mut report,
                    );
                    // One the game itself has no picture for is left undrawn.
                    let Some(native) = native else {
                        report.push(format!("T6 material {name}: native capture failed, not drawn"));
                        surface_materials.push(None);
                        surface_layer_formats.push(0);
                        continue;
                    };
                    let set = &techsets[&native.technique_set];
                    let (draw, state) = native_draw(&native, set);
                    materials.link_t6_technique_set(set, draw, &mut report);
                    let is_sky = sky_materials.iter().any(|sky| std::ptr::eq(*sky, material));
                    if is_sky {
                        report.push(format!(
                            "T6 sky material {name}: {draw:?} lit_state={:?} emissive_state={:?} unlit_state={:?}",
                            native.lit_state, native.emissive_state, native.unlit_state
                        ));
                    }
                    let seed = native_material_seed(
                        path,
                        &name,
                        material,
                        &set.name,
                        is_sky,
                        draw,
                        &mut materials,
                        from,
                    )?;
                    let row = materials
                        .t6_material(
                            seed,
                            &name,
                            set,
                            &native.textures,
                            native.constants,
                            state,
                            draw,
                        )
                        .ok_or("T6 material link failed")?;
                    layer_formats.insert(row, set.world_vert_format);
                    material_rows.insert(name, row);
                    row
                };
                surface_materials.push(Some(row));
                surface_layer_formats.push(layer_formats.get(&row).copied().unwrap_or(0));
            }
            surface_materials.truncate(world_materials.len());
            surface_layer_formats.truncate(world_materials.len());
            let mut draw = build_world_draw(
                &load,
                world_asset,
                &materials,
                surface_materials,
                &surface_layer_formats,
            )?;
            if let Some(model) = sky_model {
                let skel = asset_model::capture_model_skel_t6(model, |surface| {
                    let material = load.asset_at(model.material_slot(surface)?)?;
                    let name = header_str(&load, &material.header, 0)?;
                    material_rows
                        .get(name)
                        .copied()
                        .map(asset_core::WalkLocalMaterialIndex::from_walk)
                })
                .ok_or("T6 sky model geometry missing")?;
                draw.sky_model = Some(asset_world::world_t6::model_mesh(skel)?);
            }
            report.push(format!(
                "T6 skybox: name={sky_name:?} captured={}",
                draw.sky_model.is_some()
            ));
            let model_material = |zone: &fastfile_t6::ZoneLoad, model: asset_model::T6Model, surface| {
                let material = zone.asset_at(model.material_slot(surface)?)?;
                let name = header_str(zone, &material.header, 0)?;
                material_rows
                    .get(name)
                    .copied()
                    .map(asset_core::WalkLocalMaterialIndex::from_walk)
            };
            let mut static_model_meshes = Vec::new();
            let mut smodel_mesh = Vec::with_capacity(smodels.len());
            let mut scene_models = Vec::new();
            for (asset, zone, model) in &smodels {
                let skel = asset_model::capture_model_skel_t6(*model, |surface| {
                    model_material(zone, *model, surface)
                });
                if zombies_text.is_some()
                    && let Some(skel) = &skel
                    && (zombies_model(&skel.name)
                        || script_models.iter().any(|m| asset_model::variant_of(&m.model) == skel.name))
                {
                    let mut made: Vec<&str> = Vec::new();
                    for want in script_models.iter().map(|m| m.model.as_str()) {
                        if want != skel.name && asset_model::variant_of(want) == skel.name && !made.contains(&want) {
                            made.push(want);
                            scene_models.push((want.to_owned(), Arc::new(asset_model::variant(skel, want))));
                        }
                    }
                    scene_models.push((skel.name.clone(), Arc::new(skel.clone())));
                }
                let mesh = skel.map(asset_world::world_t6::model_mesh);
                match mesh {
                    Some(Ok(mesh)) => {
                        smodel_mesh.push((*asset, static_model_meshes.len()));
                        static_model_meshes.push(mesh);
                    }
                    Some(Err(error)) => {
                        report.push(format!("T6 static model {:?}: {error}", model.name()))
                    }
                    None => report.push(format!(
                        "T6 static model {:?}: geometry missing",
                        model.name()
                    )),
                }
            }
            let mut static_model_instances =
                asset_world::world_t6::static_model_placements(&load, world_asset, |slot| {
                    let asset = load.asset_in(world_asset, slot)?;
                    smodel_mesh
                        .iter()
                        .find(|(seen, _)| std::ptr::eq(*seen, asset))
                        .map(|&(_, mesh)| mesh)
                })?;
            let (vertex_lit, vertex_lit_lods, invalid_vertex_lit_lods) =
                asset_world::world_t6::apply_static_model_vertex_lighting(
                    &load,
                    world_asset,
                    &mut static_model_instances,
                    &mut static_model_meshes,
                )?;
            report.push(format!(
                "T6 static model vertex lighting: placements={} lods={vertex_lit_lods} invalid_lods={invalid_vertex_lit_lods}",
                vertex_lit.len()
            ));
            let script_model_count = script_models.len();
            let dedicated_demolition = script_models.iter().any(|model| {
                model.gameobject.split_ascii_whitespace().any(|tag| tag == "bombzone_dem")
            });
            let mut static_script_models = Vec::new();
            let mut script_lighting = Vec::new();
            let mut script_slots = Vec::new();
            // In Zombies they move, so they stand as things of their own.
            let moving_models =
                if zombies_text.is_some() { script_models.clone() } else { Vec::new() };
            for mut metadata in script_models.into_iter().filter(|_| zombies_text.is_none()) {
                let Some(mesh) = xmodel_named(&metadata.model).and_then(|asset| {
                    smodel_mesh
                        .iter()
                        .find(|(seen, _)| std::ptr::eq(*seen, asset))
                        .map(|&(_, mesh)| mesh)
                }) else {
                    continue;
                };
                let (placement, lighting_origin) =
                    asset_world::world_t6::script_model_placement(&metadata, mesh);
                metadata.gameobject = metadata.gameobject.split_ascii_whitespace()
                    .map(|tag| match tag {
                        "tdm" => "war",
                        "bombzone_dem" => "dd",
                        "bombzone" if dedicated_demolition => "sd",
                        tag => tag,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let slot = static_model_instances.len();
                script_lighting.push((slot, lighting_origin));
                if let Ok(slot) = u16::try_from(slot) {
                    script_slots.push(slot);
                }
                static_model_instances.push(Some(placement));
                static_script_models.push((slot, metadata));
            }
            asset_world::world_t6::add_root_smodels(&mut draw.dpvs, &script_slots);
            report.push(format!(
                "T6 script models: {} entities, {} placed, models not in the map zone: {:?}",
                script_model_count,
                script_slots.len(),
                script_missing
            ));
            report.push(format!(
                "T6 static models: slots={} meshes={} placed={}",
                static_model_instances.len(),
                static_model_meshes.len(),
                static_model_instances.iter().flatten().count()
            ));
            for zone in shared_loads.iter().chain(std::iter::once(&load)) {
                for def in zone
                    .assets
                    .iter()
                    .filter(|asset| asset.ty == fastfile_t6::AssetType::LightDef)
                {
                    let Some(name) = header_str(zone, &def.header, 0) else {
                        continue;
                    };
                    let Some(image) = def.field(4).and_then(|index| zone.assets.get(index)) else {
                        continue;
                    };
                    let image_name = header_str(zone, &image.header, IMAGE_NAME)
                        .ok_or("T6 attenuation image name missing")?;
                    // A light in TranZit names a picture (`mrt`) the
                    // game makes while it runs.
                    let decoded: Arc<crate::Picture> = match decode_map_image(zone, image, &ipaks) {
                        Ok(decoded) => Arc::new(decoded.into()),
                        Err(error) => {
                            report.push(format!("T6 light {name}: {error}, left out"));
                            continue;
                        }
                    };
                    let width = decoded.width() as u16;
                    materials.link_image(asset_material::AuthoredImage {
                        namespace: AssetNamespace::T6,
                        name: asset_core::AssetRef::Real(image_name.to_owned()),
                        map_type: image.header[4],
                        semantic: image.header[5],
                        category: image.header[6],
                        use_srgb_reads: false,
                        width,
                        height: decoded.height() as u16,
                        depth: 1,
                        level_count: decoded.descriptor().mip_level_count as u8,
                        format: 0,
                        payload: Arc::new(Vec::new()),
                        decoded: Some(decoded),
                        common_owned: false,
                        decoded_variant: None,
                        decoded_by: None,
                        pending_decode: None,
                    });
                    draw.light_defs
                        .push(asset_world::world_draw::CapturedLightDef {
                            namespace: AssetNamespace::T6,
                            name: asset_core::AssetRef::decode(name),
                            attenuation_image_name: Some(image_name.to_owned()),
                            attenuation_width: Some(width),
                            attenuation_sampler: t6_sampler_state(def.header[8]),
                            lmap_lookup_start: Reader::word(&def.header, 12)? as i32,
                        });
                }
            }
            report.push(format!("T6 light definitions: {}", draw.light_defs.len()));
            let reader = Reader(&load);
            let probe_count = Reader::word(&world_asset.header, 396)?;
            if probe_count != 0 {
                let probes = Reader::ptr(&world_asset.header, 400)?;
                for i in 0..probe_count {
                    let row = probes.at(i * 76);
                    let image = load
                        .asset_in(world_asset, row.at(60))
                        .ok_or("T6 reflection image missing")?;
                    let decoded: Arc<crate::Picture> = Arc::new((decode_map_image(&load, image, &ipaks)?).into());
                    let name = header_str(&load, &image.header, IMAGE_NAME)
                        .ok_or("T6 probe name missing")?;
                    let index = materials.link_image(asset_material::AuthoredImage {
                        namespace: AssetNamespace::T6,
                        name: asset_core::AssetRef::Real(name.to_owned()),
                        map_type: 5,
                        semantic: image.header[5],
                        category: image.header[6],
                        use_srgb_reads: false,
                        width: decoded.width() as u16,
                        height: decoded.height() as u16,
                        depth: 1,
                        level_count: decoded.descriptor().mip_level_count as u8,
                        format: u32::from_le_bytes(*b"DXT5"),
                        payload: Arc::new(Vec::new()),
                        decoded: Some(decoded),
                        common_owned: false,
                        decoded_variant: None,
                        decoded_by: None,
                        pending_decode: None,
                    });
                    let mut lighting_sh = [[0.0; 4]; 3];
                    for (i, values) in lighting_sh.iter_mut().flatten().enumerate() {
                        *values = reader.f32(row.at(12 + i as u32 * 4))?;
                    }
                    draw.reflection_probes
                        .push(asset_world::WorldReflectionProbe {
                            image: Some(index),
                            origin: reader.xyz(row)?,
                            t6_lighting_sh: (lighting_sh.iter().flatten().all(|x| x.is_finite())
                                && lighting_sh.iter().flatten().any(|&x| x != 0.0))
                            .then_some(lighting_sh),
                        });
                }
            }
            let page_count = Reader::word(&world_asset.header, 408)?;
            if page_count != 0 {
                let pages = Reader::ptr(&world_asset.header, 412)?;
                let mut decoded_pages = Vec::new();
                for i in 0..page_count {
                    let row = pages.at(i * 8);
                    let primary = load.asset_in(world_asset, row);
                    let secondary = load
                        .asset_in(world_asset, row.at(4))
                        .ok_or("T6 secondary lightmap missing")?;
                    let primary_image = primary
                        .map(|asset| decode_map_image(&load, asset, &ipaks))
                        .transpose()?;
                    let secondary_image = decode_map_image(&load, secondary, &ipaks)?;
                    let secondary_size =
                        bevy::math::UVec2::new(secondary_image.width(), secondary_image.height());
                    let primary_size = primary_image
                        .as_ref()
                        .map(|image| bevy::math::UVec2::new(image.width(), image.height()))
                        .unwrap_or(secondary_size);
                    decoded_pages.push(Some(asset_world::WorldLightmap {
                        ambient_image: secondary_image.clone(),
                        directional_image: secondary_image.clone(),
                        sun_mask_image: primary_image.as_ref().unwrap_or(&secondary_image).clone(),
                        primary_image,
                        secondary_image: Some(secondary_image),
                        secondary_b_image: None,
                        ambient_source_name: header_str(&load, &secondary.header, IMAGE_NAME)
                            .unwrap_or("")
                            .to_owned(),
                        sun_mask_source_name: primary
                            .and_then(|asset| header_str(&load, &asset.header, IMAGE_NAME))
                            .unwrap_or("")
                            .to_owned(),
                        ambient_size: secondary_size,
                        sun_mask_size: primary_size,
                    }));
                }
                draw.lightmap = Ok(decoded_pages);
            }
            report.push(format!(
                "T6 lighting images: {probe_count} reflection probes, {page_count} lightmap pages"
            ));
            report.push(format!(
                "T6 world: {} vertices, {} triangles, {} surfaces, {} materials",
                draw.stats.vertices,
                draw.stats.triangles,
                draw.stats.surfaces,
                material_rows.len()
            ));
            // Only multiplayer has factions: elsewhere the teams wear MW2's.
            let (team_settings, faction_loads, kits) = match part_of(path) {
                Part::Multiplayer => map_teams(path, &mut report)?,
                Part::Zombies | Part::Campaign => Default::default(),
            };
            let bodies = capture_bodies(
                path,
                &faction_loads,
                &shared_loads,
                &ipaks,
                kits,
                &mut materials,
                &mut report,
            )
            // Without the factions' own soldiers the map's players wear the
            // MW2 ones; the map itself still loads.
            .unwrap_or_else(|error| {
                report.push(format!("T6 faction bodies: {error}; MW2 soldiers stand in"));
                asset_model::BodyMeshBuild::default()
            });
            let mut sound_loads: Vec<_> = std::iter::once(&load).chain(&faction_loads).chain(&gump_loads).collect();
            let mut sound_names = asset_audio::t6_sound_names(&sound_loads);
            let voices = match part_of(path) {
                Part::Zombies => bo2_voices::zones(path, place.and_then(|place| place.zone), &mut report),
                Part::Multiplayer | Part::Campaign => Vec::new(),
            };
            let (spoken, takes) = bo2_voices::lines(&asset_audio::t6_sound_names(&voices.iter().collect::<Vec<_>>()));
            sound_names.extend(spoken);
            sound_names.sort();
            sound_names.dedup();
            sound_loads.extend(&voices);
            sound_loads.extend(&shared_loads);
            let (banks, bank_report) = asset_audio::t6_sound_banks(path);
            report.extend(bank_report);
            let (sound_catalog, filled, sound_gaps) = asset_audio::capture_t6_sounds_with_takes(
                path,
                &sound_loads,
                &banks,
                sound_names.iter().map(String::as_str),
                &takes,
                asset_audio::ZoneGame::T6,
            );
            report.push(format!(
                "T6 map/faction sounds: {} names, {} captured, {} gaps",
                sound_names.len(),
                filled.len(),
                sound_gaps.len()
            ));
            report.extend(sound_gaps);
            let mut sound_capture = asset_audio::ZoneSoundCapture::for_map(
                path,
                asset_audio::ZoneGame::T6,
                "T6 map/factions",
            );
            sound_capture.set_t6(sound_catalog);
            let sound = Some(sound_capture.finish(Ok(())));
            let mut collision = build_clip_collision(&load)?;
            let mut linked_text = None;
            if let Some(text) = &zombies_text {
                let solid = zombies_solids(text, &scene_models);
                report.push(format!("T6 zombies: {} machines and boxes stand solid", solid.len()));
                crate::sandbox::in_place::add_brushes(&mut collision, solid);
                let (text, moving) = crate::sandbox::clip::append_models(&mut collision, text, &scene_models);
                report.push(format!("T6 zombies: {moving} solid pieces move"));
                linked_text = Some(text);
                for (model, at, yaw) in place.map(asset_world::bo2_zombies_walls).unwrap_or_default() {
                    let walls = bo2_fences::brushes(&image_loads, model, at, yaw);
                    report.push(format!("T6 zombies: {} brushes of {model} stand at {at:?}", walls.len()));
                    crate::sandbox::in_place::add_brushes(&mut collision, walls);
                }
            }
            report.push(format!(
                "T6 collision: {} brushes, {} BSP leaves, {} triangles",
                collision.brushes.len(),
                collision.leaves.len(),
                collision.mesh.tri_indices.len() / 3
            ));
            let mut spawns = asset_world::dm_spawn_points_treyarch(entities);
            if spawns.is_empty() {
                spawns = asset_world::level_start_spawns(entities, Some(&collision));
            }
            let compass = map_compass(path, &load, &ipaks);
            report.push(format!(
                "compass: {:?}, {}",
                compass.material,
                if compass.decoded.is_some() { "decoded" } else { "no picture" }
            ));
            let light_grid = asset_world::world_t6::light_grid(&load, world_asset)
                .map_err(|e| report.push(format!("T6 light grid: {e}")))
                .ok();
            let mut smodel_lighting_samples = match &light_grid {
                Some(grid) => super::helpers::smodel_lighting_samples(
                    &mut report,
                    grid,
                    asset_world::world_t6::static_model_lighting_origins(&load, world_asset)?
                        .into_iter()
                        .chain(script_lighting)
                        .collect(),
                    &static_model_instances,
                    Some(&collision),
                ),
                None => Vec::new(),
            };
            if let Some(grid) = &light_grid {
                let own = asset_world::world_t6::apply_static_model_light(
                    &load,
                    world_asset,
                    grid,
                    &mut smodel_lighting_samples,
                )?;
                report.push(format!(
                    "T6 static model light: {own} of {} models use their own",
                    smodel_lighting_samples.len()
                ));
                asset_world::world_t6::settle_static_model_vertex_lighting(
                    grid,
                    &vertex_lit,
                    &static_model_instances,
                    &mut static_model_meshes,
                    &mut smodel_lighting_samples,
                );
            }
            let reflection_probe_images =
                super::helpers::decode_reflection_probes(&mut report, &draw, &materials);
            // The map's own fog; its art script mostly repeats a template's.
            let exp_fog = asset_world::world_t6::world_fog(&world_asset.header).or_else(|| load
                .assets
                .iter()
                .filter(|a| a.ty == fastfile_t6::AssetType::Script)
                .filter(|a| {
                    header_str(&load, &a.header, 0).is_some_and(|n| {
                        n.starts_with("maps/mp/createart/") && n.ends_with("_art.gsc")
                    })
                })
                .find_map(|a| {
                    let data = load
                        .blocks
                        .bytes(
                            decode_ptr(header_u32(&a.header, 8)?)?,
                            header_u32(&a.header, 4)? as usize,
                        )
                        .ok()?;
                    asset_world::t6_createart_fog(data)
                }));
            report.push(format!(
                "T6 createart fog: {}",
                if exp_fog.is_some() { "ready" } else { "none" }
            ));
            let t6_film_grade = path.file_stem().and_then(|stem| {
                let name = format!("vision/{}.vision", stem.to_str()?);
                let asset = load.assets.iter().find(|asset| {
                    asset.ty == fastfile_t6::AssetType::RawFile
                        && header_str(&load, &asset.header, 0) == Some(name.as_str())
                })?;
                let data = load.blocks.bytes(
                    Reader::ptr(&asset.header, 8).ok()?,
                    Reader::word(&asset.header, 4).ok()? as usize,
                ).ok()?;
                asset_world::parse_t6_film_grade(std::str::from_utf8(data).ok()?)
            });
            let t6_ghost_grade = path
                .file_stem()
                .filter(|stem| *stem == "zm_prison")
                .and_then(|_| ghost_grade(path));
            report.push(format!("T6 film grade: {}", if t6_film_grade.is_some() { "ready" } else { "none" }));
            if t6_ghost_grade.is_some() {
                report.push("T6 ghost grade: ready".to_owned());
            }
            let mut world = crate::session_load::PreparedWorld {
                min: draw.stats.min,
                max: draw.stats.max,
                world_bounds: draw.stats.bounds,
                draw: Some(draw),
                light_grid,
                reflection_probe_images,
                static_model_meshes,
                static_model_instances,
                static_script_models,
                zombies_text: linked_text.as_deref().map(Arc::from),
                script_brush_models: linked_text
                    .as_deref()
                    .map(asset_world::parse_script_brush_model_placements)
                    .unwrap_or_default(),
                moving_brushes: Default::default(),
                smodel_lighting_samples,
                policy: WorldDrawPolicy::iw4(),
                intermission_view: {
                    let view = asset_world::parse_intermission_view(entities);
                    report.push(format!("T6 intermission camera: {view:?}"));
                    view
                },
                exp_fog,
                t6_film_grade,
                t6_ghost_grade,
                map_use_triggers: {
                    let flags = super::iw3::dom_flag_triggers(entities);
                    report.push(format!("dom flag triggers: {}", flags.len()));
                    flags
                },
                flag_descriptors: crate::parse_flag_descriptors(entities),
                ..Default::default()
            };
            for (name, skel) in scene_models {
                world
                    .map_xmodel_scene_assets
                    .insert(crate::MapXModelAssetKey(name), crate::MapXModelSceneAsset::T5(skel));
            }
            for mut placement in moving_models {
                // Lit at the middle of the thing, not at its foot, which may
                // stand in lava.
                if placement.lighting_origin.is_none()
                    && let Some(crate::MapXModelSceneAsset::T5(skel)) =
                        world.map_xmodel_scene_assets.get(&crate::MapXModelAssetKey(placement.model.clone()))
                {
                    let top = skel.positions.iter().map(|p| p[2]).fold(0.0_f32, f32::max);
                    let [x, y, z] = placement.origin;
                    placement.lighting_origin = Some([x, y, z + top * 0.5]);
                }
                crate::nx1_map::place_script_model(&mut world, placement, "not in the map's zone");
            }
            for (i, (chalk, hangs, gun)) in chalks.iter().enumerate() {
                let row = header_str(chalk.zone, &chalk.material.header, 0).and_then(|name| material_rows.get(name));
                bo2_chalk::draw(&mut world, i, gun, chalk, row.copied(), *hangs);
            }
            let mut xanims = asset_anim::XAnimBuild::default();
            if zombies_text.is_some() {
                for zone in std::iter::once(&load).chain(&gump_loads) {
                    for asset in &zone.assets {
                        if header_str(zone, &asset.header, 0).is_some_and(|name| {
                            ["ai_zombie_", "zombie_dog_", "o_zombie_", "o_zmb_chopper", "ch_dazed", "v_zombie_elevator_doors", "v_zombie_bus", "fxanim_"].iter().any(|kind| name.starts_with(kind))
                        }) {
                            xanims.capture_xanim_t6(AssetNamespace::T6, "", zone, asset);
                        }
                    }
                }
                report.push(format!("T6 zombies: {} animations", xanims.len()));
            }
            let bo2_effects = if zombies_text.is_some() {
                capture_zombies_hud(&image_loads, &ipaks, &mut report);
                Bo2Effects::capture(&image_loads, &ipaks)
            } else {
                Bo2Effects::default()
            };
            Ok(LoadedWorld {
                world,
                xanims,
                bo2_effects,
                materials,
                sound,
                collision: Some(collision),
                bodies,
                spawns,
                facts: crate::MapFacts {
                    script_sound: asset_audio::MapScriptSoundFacts {
                        attackers: team_settings.attackers.clone(),
                        defenders: team_settings.defenders.clone(),
                        ..Default::default()
                    },
                    team_settings,
                    compass,
                    minimap_corners: asset_world::parse_minimap_corners(entities),
                    north_yaw: asset_world::parse_worldspawn_north_yaw(entities),
                    ..Default::default()
                },
                report,
                ..Default::default()
            })
        })();
        match result {
            Ok(loaded) => {
                stage.done();
                loaded
            }
            Err(error) => {
                stage.fail();
                diag::warn!(World, "T6 map {}: {error}", path.display());
                LoadedWorld::with_gap(
                    WorldDrawPolicy::iw4(),
                    PreparedCapability::PreparedWorld,
                    error,
                    None,
                )
            }
        }
    }

    fn load_common_mp(
        &self,
        path: &Path,
        image: &ZoneImage,
        progress: &LoadProgress,
        _decode_color_maps: bool,
        material_seed: asset_material::MaterialCatalog,
    ) -> CommonCensus {
        let mut report = vec![format!("common_mp (T6): {}", path.display())];
        // Claimed before the walk: the sound bank may ask for this zone while
        // the content is still decoding, and must wait for these aliases
        // rather than read the zone itself.
        let sound_claim = asset_audio::ZoneSoundCapture::claim_common(
            path,
            asset_audio::ZoneGame::T6,
            "t6 common",
        );
        let schema = match schema() {
            Ok(schema) => schema,
            Err(error) => {
                report.push(error);
                return CommonCensus {
                    material_population: material_seed,
                    report,
                    ..Default::default()
                };
            }
        };
        let stage = progress.begin_scoped(StageId::CommonAssets, "t6_walk", None);
        let (load, walked) = fastfile_t6::load_zone(schema, &image.bytes, |_, _| true);
        stage.done();
        if let Err(error) = walked {
            report.push(format!(
                "common_mp T6 walk: stopped after {} assets — {error:?}",
                load.assets.len()
            ));
        }
        let mut catalog = asset_game::WeaponCatalog::default();
        catalog.set_capture_ns(asset_core::AssetNamespace::T6);
        let mut seen = 0;
        for asset in &load.assets {
            if asset.ty != fastfile_t6::AssetType::Weapon {
                continue;
            }
            seen += 1;
            if let Some(view) = fastfile_t6::weapon::WeaponView::new(&load, asset) {
                catalog.capture_t6(view);
            }
        }
        let captured = catalog.len();
        let content_stage = progress.begin_scoped(StageId::CommonAssets, "t6_content", None);
        let patch = patch_zone(path, "patch_mp.ff", &mut report);
        let ipaks = open_ipaks(path, &mut report);
        let others: Vec<_> = patch
            .into_iter()
            .chain(hands_zone(path, &mut report))
            .collect();
        let camo_packs = wears_camos()
            .then(|| patch_zone(path, CAMO_PACK_ZONE, &mut report))
            .flatten();
        let mut content = capture_content(&load, &others, camo_packs.as_ref(), &ipaks);
        capture_xanims(&load, &others, &mut content);
        let icon_loads: Vec<_> = others.iter().chain(std::iter::once(&load)).collect();
        let icons = capture_weapon_icons(path, &icon_loads, &ipaks, &mut report);
        asset_material::store_zone_ui_images(asset_core::AssetNamespace::T6, icons);
        capture_sounds(path, &load, sound_claim, &mut content);
        content_stage.done();
        report.extend(content.report.iter().cloned());
        let mut weapons = catalog.into_build();
        weapons.stamp_namespace(asset_core::AssetNamespace::T6);
        report.push(format!(
            "common_mp T6: walked {} assets; weapons {seen} seen, {captured} with an IW4 stand-in",
            load.assets.len()
        ));
        CommonCensus {
            weapons,
            material_population: material_seed,
            report,
            t6_content: Some(content),
            ..Default::default()
        }
    }

    fn load_material_population(
        &self,
        path: &Path,
        _image: &ZoneImage,
        _progress: &LoadProgress,
        material_seed: asset_material::MaterialCatalog,
    ) -> MaterialPopulation {
        MaterialPopulation {
            materials: material_seed,
            report: vec![format!(
                "startup materials: T6 materials are not read ({})",
                path.display()
            )],
            ..Default::default()
        }
    }
}

/// BO2's fonts from `zone` (its `code_post_gfx_mp`), each with its atlas:
/// `Font_s` is 36 bytes here (name, pixel height, scaling flag, glyph count,
/// kerning count, material, glow material, glyphs, kerning), and its glyph
/// rows keep MW2's 24-byte layout.
pub(crate) fn capture_fonts(
    zone: &Path,
) -> Result<Vec<(asset_game::FontDef, asset_game::ZoneUiImage)>, String> {
    const FONT_PIXEL_HEIGHT: usize = 4;
    const FONT_GLYPH_COUNT: usize = 12;
    const FONT_MATERIAL: u32 = 20;
    const FONT_GLYPHS: usize = 28;
    let image = asset_transport::open_t6_zone(zone).map_err(|e| format!("{e:?}"))?;
    let (load, walked) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
    if let Err(error) = walked {
        diag::warn!(Ui, "game fonts: BO2 walk stopped: {error:?}");
    }
    let mut report = Vec::new();
    let ipaks = open_ipaks(zone, &mut report);
    let mut fonts = Vec::new();
    for asset in &load.assets {
        if asset.ty != fastfile_t6::AssetType::Font {
            continue;
        }
        let header = &asset.header;
        let Some(name) = header_str(&load, header, 0) else {
            continue;
        };
        let count = header_u32(header, FONT_GLYPH_COUNT).unwrap_or(0).min(8192) as usize;
        let glyphs = header_u32(header, FONT_GLYPHS)
            .filter(|raw| *raw != 0 && *raw < 0xFFFF_FFFE)
            .and_then(|raw| {
                let e = raw - 1;
                load.blocks
                    .bytes(
                        fastfile_t6::Ptr {
                            block: (e >> 29) as u8,
                            offset: e & 0x1FFF_FFFF,
                        },
                        count * 24,
                    )
                    .ok()
            })
            .map(|bytes| {
                bytes
                    .chunks_exact(24)
                    .filter_map(|row| row.try_into().ok().map(fastfile_iw4::GlyphCapture::from_row))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let Some(material) = asset.field(FONT_MATERIAL).map(|i| &load.assets[i]) else {
            diag::warn!(Ui, "game fonts: BO2 {name}: no material");
            continue;
        };
        let material_name = header_str(&load, &material.header, 0).unwrap_or("").to_owned();
        match font_atlas(&load, material, &ipaks) {
            Ok((width, height, rgba)) => fonts.push((
                asset_game::FontDef {
                    name: name.to_owned(),
                    pixel_height: header_u32(header, FONT_PIXEL_HEIGHT).unwrap_or(0) as i32,
                    material: material_name.clone(),
                    glow_material: material_name.clone(),
                    glyphs,
                },
                asset_game::ZoneUiImage {
                    material: material_name.clone(),
                    image: material_name,
                    width,
                    height,
                    rgba: Arc::new(rgba),
                    source: "BO2",
                },
            )),
            Err(error) => diag::warn!(Ui, "game fonts: BO2 {name}: {error}"),
        }
    }
    Ok(fonts)
}

/// A font material's atlas: its first texture's image, streamed from an
/// image package or loaded in the zone.
fn font_atlas(
    load: &fastfile_t6::ZoneLoad,
    material: &fastfile_t6::LoadedAsset,
    ipaks: &[asset_transport::IPak],
) -> Result<(u32, u32, Vec<u8>), String> {
    let header = &material.header;
    let count = u32::from(*header.get(MATERIAL_TEXTURE_COUNT).ok_or("short material")?);
    let raw = header_u32(header, MATERIAL_TEXTURE_TABLE).ok_or("short material")?;
    if raw == 0 || count == 0 {
        return Err("no textures".to_owned());
    }
    let e = raw - 1;
    let table = fastfile_t6::Ptr {
        block: (e >> 29) as u8,
        offset: e & 0x1FFF_FFFF,
    };
    let image = (0..count)
        .find_map(|index| load.asset_in(material, table.at(index * MATERIAL_TEXTURE_DEF).at(12)))
        .ok_or("no texture image")?;
    if image.header.get(IMAGE_STREAMED_PART_COUNT).copied().unwrap_or(0) != 0 {
        let (_, bytes) = read_streamed_image(load, image, ipaks)?;
        return asset_material::decode_iwi_rgba(&bytes);
    }
    let source = image.image_data.as_ref().ok_or("atlas has no pixels")?;
    let half = |at: usize| u16::from_le_bytes([image.header[at], image.header[at + 1]]);
    let (width, height) = (u32::from(half(20)), u32::from(half(22)));
    let rgba: Vec<u8> = match source.format {
        28 => source.payload.clone(),
        65 => source.payload.iter().flat_map(|&a| [255, 255, 255, a]).collect(),
        other => {
            let format = match other {
                71 => u32::from_le_bytes(*b"DXT1"),
                74 => u32::from_le_bytes(*b"DXT3"),
                77 => u32::from_le_bytes(*b"DXT5"),
                _ => return Err(format!("unsupported atlas format {other}")),
            };
            return asset_material::decode_zone_image_rgba(width, height, format, &source.payload);
        }
    };
    if rgba.len() < (width * height * 4) as usize {
        return Err(format!("atlas {width}x{height}: short pixels"));
    }
    Ok((width, height, rgba))
}

/// BO2 UI images for the menu themes: every image asset `zone` holds, by
/// name, and those `wanted` names decoded to RGBA (streamed ones read from
/// the image packages next to the zone, loaded ones from the zone itself).
pub(crate) fn capture_ui_images(
    zone: &Path,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(Vec<String>, Vec<(String, u32, u32, Vec<u8>)>, Vec<String>), String> {
    let image = asset_transport::open_t6_zone(zone).map_err(|e| format!("{e:?}"))?;
    let (load, walked) = fastfile_t6::load_zone(schema()?, &image.bytes, |_, _| true);
    let mut report = Vec::new();
    if let Err(error) = walked {
        report.push(format!("walk stopped: {error:?}"));
    }
    let ipaks = open_ipaks(zone, &mut report);
    let mut names = Vec::new();
    let mut decoded = Vec::new();
    for asset in load.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::Image) {
        let Some(name) = header_str(&load, &asset.header, IMAGE_NAME) else {
            continue;
        };
        let name = name.to_owned();
        if wanted(&name) {
            let result = if asset.header.get(IMAGE_STREAMED_PART_COUNT).copied().unwrap_or(0) != 0 {
                read_streamed_image(&load, asset, &ipaks)
                    .and_then(|(_, bytes)| asset_material::decode_iwi_rgba(&bytes))
            } else {
                loaded_ui_image(asset)
            };
            match result {
                Ok((width, height, rgba)) => decoded.push((name.clone(), width, height, rgba)),
                Err(error) => report.push(format!("{name}: {error}")),
            }
        }
        names.push(name);
    }
    Ok((names, decoded, report))
}

/// An image whose pixels are in the zone, as RGBA.
fn loaded_ui_image(image: &fastfile_t6::LoadedAsset) -> Result<(u32, u32, Vec<u8>), String> {
    let source = image.image_data.as_ref().ok_or("no pixels")?;
    let half = |at: usize| u16::from_le_bytes([image.header[at], image.header[at + 1]]);
    let (width, height) = (u32::from(half(20)), u32::from(half(22)));
    let format = match source.format {
        28 => return Ok((width, height, source.payload.clone())),
        65 => return Ok((width, height, source.payload.iter().flat_map(|&a| [255, 255, 255, a]).collect())),
        71 => u32::from_le_bytes(*b"DXT1"),
        74 => u32::from_le_bytes(*b"DXT3"),
        77 => u32::from_le_bytes(*b"DXT5"),
        other => return Err(format!("unsupported format {other}")),
    };
    asset_material::decode_zone_image_rgba(width, height, format, &source.payload)
}

#[cfg(test)]
mod shader_dump {
    use super::*;

    /// `JMOD_T6_SHADERS=<folder> JMOD_T6_ZONES=<a.ff,b.ff>`: every pass of the
    /// zones' technique sets as WGSL, with the names its registers have.
    /// `JMOD_T6_SETS=<a,b>` keeps the sets whose name holds one of these.
    #[test]
    #[ignore = "reads the BO2 zones"]
    fn t6_shader_dump() {
        let out = std::path::PathBuf::from(std::env::var("JMOD_T6_SHADERS").unwrap());
        let wanted = std::env::var("JMOD_T6_SETS").unwrap_or_default();
        std::fs::create_dir_all(&out).unwrap();
        for zone in std::env::var("JMOD_T6_ZONES").unwrap().split(',') {
            let image = asset_transport::open_t6_zone(zone).unwrap();
            let (load, walked) =
                fastfile_t6::load_zone(schema().unwrap(), &image.bytes, |_, _| true);
            println!("{zone}: {} assets, {walked:?}", load.assets.len());
            for asset in &load.assets {
                if asset.ty != fastfile_t6::AssetType::TechniqueSet {
                    continue;
                }
                let Some(set) = read_technique_set(&load, &asset.header) else { continue };
                if !wanted.split(',').any(|part| set.name.contains(part)) {
                    continue;
                }
                println!("set {}", set.name);
                for pass in set.techniques.iter().flatten().flat_map(|t| &t.passes) {
                    let path = out.join(format!("{}.wgsl", pass.pixel_name.replace('/', "_")));
                    let (Ok(vertex), Ok(pixel)) = (
                        dxbc_sm5::wgsl::Shader::parse(&pass.vertex),
                        dxbc_sm5::wgsl::Shader::parse(&pass.pixel),
                    ) else {
                        println!("  {}: does not parse", pass.pixel_name);
                        continue;
                    };
                    let rows = |shader: &dxbc_sm5::wgsl::Shader| {
                        shader.constant_rows().unwrap().into_iter().collect::<Vec<_>>()
                    };
                    let abi = dxbc_sm5::wgsl::PassAbi {
                        vertex_inputs: vertex
                            .input
                            .elements
                            .iter()
                            .enumerate()
                            .map(|(i, e)| dxbc_sm5::wgsl::VertexInput {
                                register: e.register,
                                location: i as u32,
                                attribute_type: "vec4<f32>".into(),
                                expression: format!("attribute_{i}"),
                            })
                            .collect(),
                        vertex_constants: rows(&vertex),
                        pixel_constants: rows(&pixel),
                        textures: pixel.texture_slots().unwrap().into_iter().collect(),
                        sample_adapters: Vec::new(),
                        alpha_tests: Vec::new(),
                    };
                    let mut text = format!(
                        "// set {} pixel {} vertex {}\n",
                        set.name, pass.pixel_name, pass.vertex_name
                    );
                    for (i, row) in abi.pixel_constants.iter().enumerate() {
                        // Bindings name their buffer; its place in the list is
                        // not its slot.
                        let slot = pixel.reflection.bindings.iter().find(|b| {
                            format!("{:?}", b.kind) == "ConstantBuffer" && b.bind_point == row.buffer
                        });
                        let name = slot
                            .and_then(|b| pixel.reflection.constant_buffers.iter().find(|c| c.name == b.name))
                            .and_then(|b| {
                                b.variables.iter().find(|v| {
                                    (v.start_offset..v.start_offset + v.size.max(1))
                                        .contains(&(row.row * 16))
                                })
                            })
                            .map_or("?", |v| v.name.as_str());
                        text += &format!("// ps row {i}: cb{}[{}] {name}\n", row.buffer, row.row);
                    }
                    for (i, row) in abi.vertex_constants.iter().enumerate() {
                        let name = vertex
                            .reflection
                            .bindings
                            .iter()
                            .find(|b| {
                                format!("{:?}", b.kind) == "ConstantBuffer"
                                    && b.bind_point == row.buffer
                            })
                            .and_then(|b| {
                                vertex.reflection.constant_buffers.iter().find(|c| c.name == b.name)
                            })
                            .and_then(|b| {
                                b.variables.iter().find(|v| {
                                    (v.start_offset..v.start_offset + v.size.max(1))
                                        .contains(&(row.row * 16))
                                })
                            })
                            .map_or("?", |v| v.name.as_str());
                        text += &format!("// vs row {i}: cb{}[{}] {name}\n", row.buffer, row.row);
                    }
                    for b in &pixel.reflection.bindings {
                        text += &format!("// {:?} {} = {}\n", b.kind, b.bind_point, b.name);
                    }
                    for a in &pass.arguments {
                        text += &format!(
                            "// arg kind {} at {} size {} buffer {} def {:#x} {:?}\n",
                            a.kind, a.offset, a.size, a.buffer, a.def,
                            a.literal.map(|l| l.map(f32::from_bits))
                        );
                    }
                    text += &match dxbc_sm5::wgsl::lower_pass(&abi, &vertex, &pixel) {
                        Ok(source) => source,
                        Err(error) => format!("// not lowered: {error}\n"),
                    };
                    std::fs::write(path, text).unwrap();
                }
            }
        }
    }
}

#[cfg(test)]
mod raw_dump {
    use super::*;

    /// `JMOD_T6_ZONES=<a.ff,b.ff> JMOD_T6_RAW=<text>`: the raw files whose name
    /// holds the text, printed, and each map's exposure, fog and lights.
    /// `JMOD_T6_AT="x,y x,y"` lists the world surfaces above and below a point.
    /// `JMOD_T6_SURFACES=<part>` says where the surfaces of such materials are.
    #[test]
    #[ignore = "reads the BO2 zones"]
    fn t6_raw_dump() {
        let wanted = std::env::var("JMOD_T6_RAW").unwrap();
        for zone in std::env::var("JMOD_T6_ZONES").unwrap().split(',') {
            let image = asset_transport::open_t6_zone(zone).unwrap();
            let (load, _) = fastfile_t6::load_zone(schema().unwrap(), &image.bytes, |_, _| true);
            // Part of a material's name: its technique set, constants and textures.
            if let Ok(part) = std::env::var("JMOD_T6_MATERIAL") {
                for m in load.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::Material) {
                    let name = header_str(&load, &m.header, 0).unwrap_or("?");
                    if !name.contains(&part) { continue; }
                    let Some(set) = m.field(MATERIAL_TECHNIQUE_SET).map(|i| &load.assets[i]) else {
                        println!("  MATERIAL {name}: no set of its own");
                        continue;
                    };
                    println!("  MATERIAL {name} set {:?} states {:?}", header_str(&load, &set.header, 0), &m.header[MATERIAL_STATE_BITS_ENTRY..MATERIAL_STATE_BITS_ENTRY + 36]);
                    let rows = |count: usize, table: usize, size: u32| {
                        let table = decode_ptr(header_u32(&m.header, table).unwrap());
                        (0..u32::from(m.header[count])).filter_map(|i| load.blocks.bytes(table?.at(i * size), size as usize).ok()).map(<[u8]>::to_vec).collect::<Vec<_>>()
                    };
                    for c in rows(MATERIAL_CONSTANT_COUNT, MATERIAL_CONSTANT_TABLE, MATERIAL_CONSTANT_DEF) {
                        println!("    const {} {:?}", String::from_utf8_lossy(&c[4..16]), c[16..].as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect::<Vec<_>>());
                    }
                    for t in rows(MATERIAL_TEXTURE_COUNT, MATERIAL_TEXTURE_TABLE, MATERIAL_TEXTURE_DEF) {
                        println!("    tex {:#x} {}..{} semantic {}", u32::from_le_bytes(t[..4].try_into().unwrap()), t[4] as char, t[5] as char, t[7]);
                    }
                }
            }
            if std::env::var_os("JMOD_T6_NAMES").is_some() {
                for asset in &load.assets {
                    let at = if asset.ty == fastfile_t6::AssetType::Image { IMAGE_NAME } else { 0 };
                    println!("  {:?} {}", asset.ty, header_str(&load, &asset.header, at).unwrap_or("?"));
                }
            }
            for asset in &load.assets {
                if asset.ty == fastfile_t6::AssetType::GfxWorld {
                    println!("{zone}");
                    println!("  {:?}", asset_world::world_t6::exposure(&load, &asset.header));
                    println!("  {:?}", asset_world::world_t6::world_fog(&asset.header));
                    if let Ok(out) = std::env::var("JMOD_T6_PROBES") {
                        let ipaks = open_ipaks(std::path::Path::new(zone), &mut Vec::new());
                        for image in load.assets.iter().filter(|a| a.ty == fastfile_t6::AssetType::Image && a.header[4] == 5) {
                            let name = header_str(&load, &image.header, IMAGE_NAME).unwrap_or("?");
                            println!("  CUBE {name} {}x{} {:?} streamed {}", u16::from_le_bytes([image.header[20], image.header[21]]), u16::from_le_bytes([image.header[22], image.header[23]]), image.image_data.as_ref().map(|d| (d.format, d.level_count, d.flags, d.payload.len())), image.header[IMAGE_STREAMED_PART_COUNT]);
                            if let Ok(i) = decode_map_image(&load, image, &ipaks) {
                                std::fs::write(format!("{out}/{}_{}.rgba", name.replace(['*', '/'], ""), i.width()), i.data.as_ref().unwrap()).unwrap();
                            }
                        }
                    }
                    // "x,y,z,r": the models placed within r of a point.
                    if let Ok(near) = std::env::var("JMOD_T6_MODELS") {
                        let near: Vec<f32> = near.split(',').map(|x| x.parse().unwrap()).collect();
                        let mut names = Vec::new();
                        let placed = asset_world::world_t6::static_model_placements(&load, asset, |slot| {
                            names.push(load.asset_in(asset, slot).and_then(|m| header_str(&load, &m.header, 0)).unwrap_or("?"));
                            Some(0)
                        }).unwrap();
                        let origins = asset_world::world_t6::static_model_lighting_origins(&load, asset).unwrap();
                        for (slot, at) in origins {
                            let Some(p) = &placed[slot] else { continue };
                            if (0..3).all(|a| (p.origin[a] - near[a]).abs() < near[3]) {
                                println!("  MODEL {} at {:?} lit from {at:?} light {} probe {}", names[slot], p.origin, p.primary_light_index, p.reflection_probe_index);
                            }
                        }
                    }
                    if let Ok(points) = std::env::var("JMOD_T6_SOLID") {
                        let clip = asset_world::world_t6::build_clip_collision(&load).unwrap();
                        println!("  SOLID cmodels {} first {:?}", clip.cmodels.len(), clip.cmodels.get(1));
                        for at in points.split_whitespace() {
                            let at: Vec<f32> = at.split(',').map(|x| x.parse().unwrap()).collect();
                            let map = clipmap_iw4::ClipMapRef { nodes: &clip.nodes, leaves: &clip.leaves, leafbrushes: &clip.leafbrushes, brushes: &clip.brushes };
                            let m = &clip.mesh;
                            let mesh = clipmap_iw4::ClipMeshRef {
                                verts: &m.verts, tri_indices: &m.tri_indices, tri_edge_is_walkable: &m.tri_edge_is_walkable,
                                tri_surface_flags: &m.tri_surface_flags, tri_content_flags: &m.tri_content_flags,
                                aabb_trees: &m.aabb_trees, partitions: &m.partitions, borders: &m.borders, aabb_roots: &m.aabb_roots,
                            };
                            let at = [at[0], at[1], at[2]];
                            let end = [at[0], at[1], at[2] - 2000.0];
                            let ext = clipmap_iw4::TraceExtents::new(at, end, [-15.0, -15.0, 0.0], [15.0, 15.0, 70.0], 0x0281_0011);
                            let (hit, by) = clipmap_iw4::trace_brush_and_mesh_with_winner(&map, &mesh, &ext, &|_| true);
                            println!("  SOLID {at:?} {by:?} fraction {} start {} contents {:#x} normal {:?} lands {}", hit.fraction, hit.startsolid, hit.contents, hit.normal, at[2] - 2000.0 * hit.fraction);
                            for &i in clip.leafbrushes.iter().collect::<std::collections::BTreeSet<_>>() {
                                let brush = &clip.brushes[usize::from(i)];
                                let inside = brush.planes.iter().all(|p| {
                                    let reach = 15.0 * (p[0].abs() + p[1].abs()) + if p[2] < 0.0 { 70.0 * -p[2] } else { 0.0 };
                                    p[0] * at[0] + p[1] * at[1] + p[2] * at[2] < p[3] + reach
                                });
                                if inside && brush.contents & 0x0281_0011 != 0 {
                                    let bounds: Vec<f32> = brush.planes[..6].iter().map(|p| p[3]).collect();
                                    let leaves = clip.leaves.iter().filter(|l| clip.leafbrushes[l.first_brush as usize..][..usize::from(l.num_brushes)].contains(&i)).count();
                                    println!("      brush {i} contents {:#x} -mins/maxs {bounds:?} in {leaves} leaves", brush.contents);
                                }
                            }
                        }
                    }
                    if std::env::var_os("JMOD_T6_ENTITIES").is_some() {
                        println!("{}", asset_world::world_t6::entity_string(&load).unwrap());
                    }
                    if std::env::var_os("JMOD_T6_SPAWNS").is_some() {
                        for spawn in asset_world::dm_spawn_points_treyarch(asset_world::world_t6::entity_string(&load).unwrap()) {
                            println!("  SPAWN {} {:?}", spawn.classname, spawn.origin);
                        }
                    }
                    for light in asset_world::world_t6::probe_lights(&load, &asset.header) {
                        println!("  light sun={} type={} color={:?} dir={:?}", light.is_sun, light.light_type, light.color, light.direction);
                    }
                    for at in std::env::var("JMOD_T6_AT").unwrap_or_default().split_whitespace() {
                        let at: Vec<f32> = at.split(',').map(|x| x.parse().unwrap()).collect();
                        surfaces_at(&load, asset, [at[0], at[1]]);
                    }
                    if let Ok(part) = std::env::var("JMOD_T6_SURFACES") {
                        surfaces_of(&load, asset, &part);
                    }
                }
                if asset.ty != fastfile_t6::AssetType::RawFile
                    && asset.ty != fastfile_t6::AssetType::Script
                {
                    continue;
                }
                let Some(name) = header_str(&load, &asset.header, 0) else { continue };
                if !name.contains(&wanted) {
                    continue;
                }
                let bytes = decode_ptr(header_u32(&asset.header, 8).unwrap()).and_then(|at| {
                    load.blocks.bytes(at, header_u32(&asset.header, 4)? as usize).ok()
                });
                println!("== {name}\n{}", String::from_utf8_lossy(bytes.unwrap_or_default()));
            }
        }
    }

    fn surfaces_of(load: &fastfile_t6::ZoneLoad, world: &fastfile_t6::LoadedAsset, part: &str) {
        let view = fastfile_t6::world::WorldView::new(load, world).unwrap();
        for surface in view.surfaces() {
            let Some(name) = surface.material().and_then(|m| header_str(load, &m.header, 0)) else {
                continue;
            };
            if !name.contains(part) {
                continue;
            }
            let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
            for index in surface.local_indices().unwrap().as_chunks::<2>().0 {
                let p = surface.vertex(u16::from_le_bytes(*index)).unwrap().position();
                for i in 0..3 {
                    low[i] = low[i].min(p[i]);
                    high[i] = high[i].max(p[i]);
                }
            }
            println!("  surface #{} {name} {low:.0?} to {high:.0?}", surface.ordinal());
        }
    }

    fn surfaces_at(load: &fastfile_t6::ZoneLoad, world: &fastfile_t6::LoadedAsset, at: [f32; 2]) {
        let view = fastfile_t6::world::WorldView::new(load, world).unwrap();
        for surface in view.surfaces() {
            for tri in surface.local_indices().unwrap().as_chunks::<6>().0 {
                let v = [0, 2, 4].map(|i| surface.vertex(u16::from_le_bytes([tri[i], tri[i + 1]])).unwrap());
                let p = v.map(|v| v.position());
                let side = |a: [f32; 3], b: [f32; 3]| {
                    (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
                };
                let s = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
                if s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0) {
                    println!(
                        "  at {at:?} z {:.0} #{} light {} flags {:#x} normal {:02x?} {:?}",
                        p[0][2], surface.ordinal(), surface.primary_light_index(), surface.flags(),
                        &v[0].bytes[24..28],
                        surface.material().and_then(|m| header_str(load, &m.header, 0))
                    );
                    break;
                }
            }
        }
    }
}

/// How the dead see Mob of the Dead, from the zone of its full game.
fn ghost_grade(map: &Path) -> Option<asset_world::T6FilmGrade> {
    let image = asset_transport::open_t6_zone(map.with_file_name("so_zclassic_zm_prison.ff")).ok()?;
    let (load, _) = fastfile_t6::load_zone(schema().ok()?, &image.bytes, |_, ty| {
        ty != fastfile_t6::AssetType::SoundBank
    });
    let asset = load.assets.iter().find(|asset| {
        asset.ty == fastfile_t6::AssetType::RawFile
            && header_str(&load, &asset.header, 0) == Some("vision/zm_afterlife.vision")
    })?;
    let data = load
        .blocks
        .bytes(
            decode_ptr(header_u32(&asset.header, 8)?)?,
            header_u32(&asset.header, 4)? as usize,
        )
        .ok()?;
    asset_world::parse_t6_film_grade(std::str::from_utf8(data).ok()?)
}

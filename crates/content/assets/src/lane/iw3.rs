//! COD4 (IW3) maps. The world, its collision and its spawns come from the
//! map zone; shared content comes from the game tree the map sits in.

use std::collections::HashMap;
use std::path::Path;

use asset_material::Iw3LinkKind;
use asset_world::Iw3Header;
use fastfile_iw3::{AssetLinkSink, AssetSink, AssetType, Ptr, ScriptStrings, ZonePtr, ZoneStream};

use super::{CommonCensus, LoadedWorld, MaterialPopulation, ZoneLane};
use crate::lane_capability::{LaneStatus, PreparedCapability};
use crate::progress::{LoadProgress, StageId};
use crate::session_load::{PreparedWorld, WorldDrawPolicy};
use crate::{MASK_PLAYER_SOLID, ZoneGame, ZoneImage};

pub struct Iw3Lane;

impl Iw3Lane {
    pub const GAME: ZoneGame = ZoneGame::Iw3;
    pub const CAPABILITIES: &'static [(PreparedCapability, LaneStatus)] = &[
        (PreparedCapability::Envelope, LaneStatus::SupportedPopulated),
        (
            PreparedCapability::PreparedWorld,
            LaneStatus::SupportedPopulated,
        ),
        (
            PreparedCapability::CollisionSpawns,
            LaneStatus::SupportedPopulated,
        ),
        (
            PreparedCapability::WeaponCatalog,
            LaneStatus::MissingEvidence,
        ),
        (
            PreparedCapability::BodySkeleton,
            LaneStatus::MissingEvidence,
        ),
        (
            PreparedCapability::PlayableFfa,
            LaneStatus::UnsupportedByRuntimeProfile,
        ),
    ];
}

/// What the walk keeps: copies of the world assets' headers, taken as each
/// loads, before later assets reuse the temp block they sit in; and the
/// map's images, materials and model meshes, bound to the slots they load at.
#[derive(Default)]
struct Iw3Walk {
    walked: usize,
    /// The namespace weapon content is captured under: `t4` for WaW's
    /// common_mp, `iw3` otherwise.
    t4_content: bool,
    gfx_world: Option<Iw3Header>,
    clip_map: Option<Iw3Header>,
    com_world: Option<Iw3Header>,
    map_ents: Option<Iw3Header>,
    materials: crate::MaterialCatalog,
    map_xmodels: super::MapXModelCatalog,
    techset_names: HashMap<Ptr, String>,
    last_techset: Option<String>,
    pending_image: Option<usize>,
    pending_material: Option<usize>,
    pending_mesh: Option<asset_world::ModelMesh>,
    /// The scene skeleton of the map model just walked, for script models.
    pending_skel: Option<asset_model::ModelSkel>,
    collision: HashMap<Ptr, std::sync::Arc<clipmap_iw4::XModelColl>>,
    pending_collision: Option<std::sync::Arc<clipmap_iw4::XModelColl>>,
    captured_materials: Vec<(
        usize,
        [u8; asset_material::iw3_tech_map::IW3_TECHNIQUE_TYPE_COUNT],
    )>,
    lightmap_images: HashMap<String, asset_world::Iw3LightmapImage>,
    named_meshes: HashMap<String, asset_world::ModelMesh>,
    named_collision: HashMap<String, std::sync::Arc<clipmap_iw4::XModelColl>>,
    meshes: usize,
    mesh_errors: usize,
    first_mesh_error: Option<String>,
    /// While walking a shared zone for stub models: the only names to build.
    mesh_filter: Option<std::collections::HashSet<String>>,
    /// Light definitions from every zone walked (the map's and common_mp's):
    /// primary lights name them, and their attenuation image sets the falloff.
    light_defs: Vec<asset_world::CapturedLightDef>,
    /// The image the walk finished loading last: a light def's image loads
    /// in place just before the def is captured.
    last_image: Option<usize>,
    /// The minimap material the map script sets up (`setupMiniMap`).
    compass: crate::MapCompassSource,
    /// The map's createart script: its fog, and the vision it sets.
    exp_fog: Option<crate::ExpFog>,
    createart_name: Option<String>,
    vision_set_naked: Option<String>,
    /// Every vision file walked (COD4's common_mp carries them all).
    film_visions:
        std::collections::BTreeMap<String, Result<crate::FilmVision, crate::FilmVisionParseError>>,
    /// The zone's script strings (bone, tag and notetrack names).
    strings: ScriptStrings,
    /// Set while walking COD4's common_mp for its weapon content.
    xanims: Option<crate::XAnimBuild>,
    common: Option<Iw3CommonCapture>,
    /// Set by a soldier donor walk: the soldier models (bodies, heads)
    /// captured, every other model skipped.
    soldiers: Option<Vec<asset_model::ModelSkel>>,
    /// A soldier donor walk's first-person sleeves (`viewhands_*`,
    /// `viewmodel_*_arms`), for the worn body's guns.
    soldier_arms: Vec<asset_model::ModelSkel>,
}

/// What a walk of COD4's common_mp keeps for the Sandbox weapon menu.
#[derive(Default)]
struct Iw3CommonCapture {
    weapons: crate::WeaponCatalog,
    fpv: crate::FpvMeshBuild,
    world_weapons: crate::WorldWeaponBuild,
    /// Model names by the slot they loaded at or were aliased from: weapons
    /// point at their models by slot.
    model_names: HashMap<Ptr, String>,
    pending_model: Option<String>,
    /// COD4 effects (muzzle flashes, shell ejects, explosions) and their
    /// names by the slot they loaded at or were aliased from.
    fx: crate::FxCatalog,
    fx_names: HashMap<Ptr, String>,
    pending_fx: Option<String>,
    fx_models: crate::FxModelCatalog,
}

/// A COD4 `XAnimParts` as the shared clip decoder reads it. COD4's part
/// types and track encoding match MW2's and BO1's; only the header layout
/// differs (88 bytes, OpenAssetTools IW3).
fn iw3_raw_xanim(
    s: &ZoneStream<'_>,
    strings: &ScriptStrings,
    p: Ptr,
) -> Option<crate::RawXAnimParts> {
    let name = name_at(s, p)?.to_owned();
    if name.is_empty() {
        return None;
    }
    let u16_at = |off| s.u16_at(p, off).ok().map(usize::from);
    let array = |off| match s.ptr_at(p, off).ok()? {
        ZonePtr::Offset(q) => Some(s.resolve_alias(q)),
        _ => None,
    };
    let bytes = |off, n: usize| -> Vec<u8> {
        array(off)
            .and_then(|q| s.slice_at(q, 0, n).ok())
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    };
    let shorts = |off, n: usize| -> Vec<u16> {
        array(off).map_or_else(Vec::new, |q| {
            (0..n).map(|i| s.u16_at(q, 2 * i).unwrap_or(0)).collect()
        })
    };
    let ints = |off, n: usize| -> Vec<u32> {
        array(off).map_or_else(Vec::new, |q| {
            (0..n).map(|i| s.u32_at(q, 4 * i).unwrap_or(0)).collect()
        })
    };
    let numframes = s.u16_at(p, 14).ok()?;
    let mut bone_count = [0u8; 10];
    for (i, count) in bone_count.iter_mut().enumerate() {
        *count = s.u8_at(p, 18 + i).ok()?;
    }
    let tracks = usize::from(bone_count[9]);
    let names = shorts(48, tracks)
        .into_iter()
        .map(|id| strings.get(s, id).unwrap_or("").to_owned())
        .collect();
    let notify_count = usize::from(s.u8_at(p, 28).ok()?);
    let notifies = array(80).map_or_else(Vec::new, |q| {
        (0..notify_count)
            .map(|i| crate::ClipNotify {
                name: strings
                    .get(s, s.u16_at(q, 8 * i).unwrap_or(0))
                    .unwrap_or("")
                    .to_owned(),
                time: s.f32_at(q, 8 * i + 4).unwrap_or(0.0),
            })
            .collect()
    });
    let index_count = s.u32_at(p, 36).ok()? as usize;
    let indices = if numframes < 0x100 {
        bytes(76, index_count).into_iter().map(u16::from).collect()
    } else {
        shorts(76, index_count)
    };
    Some(crate::RawXAnimParts {
        name,
        data_byte: bytes(52, u16_at(4)?),
        data_short: shorts(56, u16_at(6)?),
        data_int: ints(60, u16_at(8)?),
        random_data_byte: bytes(68, u16_at(10)?),
        random_data_short: shorts(64, s.u32_at(p, 32).ok()? as usize),
        random_data_int: ints(72, u16_at(12)?),
        numframes,
        flags: u8::from(s.u8_at(p, 16).ok()? != 0),
        bone_count,
        framerate: s.f32_at(p, 40).ok()?,
        names,
        notifies,
        indices,
        delta_trans: None,
    })
}

/// The vision a createart script applies: `VisionSetNaked( "name", time )`.
fn vision_set_naked(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let at = lower.find("visionsetnaked")?;
    let rest = &text[at..];
    let open = rest.find('"')? + 1;
    let close = rest[open..].find('"')? + open;
    let name = rest[open..close].trim();
    (!name.is_empty()).then(|| name.to_ascii_lowercase())
}

/// MW2 maps whose world technique sets cover what COD4 world materials name
/// (`wc_l_sm_r0c0n0s0` and friends): MW2 keeps those in each map's zone, not
/// in common_mp, so a COD4 map has none of its own to route its walls to.
const MW2_WORLD_TECHSET_DONORS: [&str; 6] =
    ["mp_favela", "mp_checkpoint", "mp_terminal", "mp_rust", "mp_highrise", "mp_underpass"];

/// Walk one MW2 map into a catalog of its own and adopt the world
/// technique sets (with their shaders) that the COD4 catalog lacks. The
/// donor's materials and images stay behind, so nothing of the map's is
/// overwritten and nothing more is decoded.
fn borrow_mw2_world_techsets(
    materials: &mut crate::MaterialCatalog,
    progress: &LoadProgress,
    report: &mut Vec<String>,
) {
    let Some(anchor_dir) = asset_transport::games_root_from_env().ok().and_then(|root| {
        asset_transport::NamespaceTrees::discover(&root)
            .get(crate::AssetNamespace::Iw4)
            .and_then(|tree| tree.anchor.parent().map(Path::to_path_buf))
    }) else {
        report.push("MW2 world techsets: no MW2 install".to_owned());
        return;
    };
    let donors: Vec<_> = MW2_WORLD_TECHSET_DONORS
        .iter()
        .map(|name| anchor_dir.join(format!("{name}.ff")))
        .filter(|path| path.is_file())
        .collect();
    if donors.is_empty() {
        report.push("MW2 world techsets: no donor map installed".to_owned());
        return;
    }
    // Each donor only adds what the catalog still lacks, so the first covers
    // the lit walls and the others fill in the rarer sets (favela has no
    // additive unlit world set, `wc_unlit_add_lin`, which COD4's container
    // text decals use: unrouted, they drew as solid green strips).
    for donor in donors {
        let image = match asset_transport::open_zone(&donor) {
            Ok(image) => image,
            Err(error) => {
                report.push(format!("MW2 world techsets: {}: {error:?}", donor.display()));
                continue;
            }
        };
        let started = std::time::Instant::now();
        let population = super::lane(asset_transport::ZoneGame::Iw4).load_material_population(
            &donor,
            &image,
            progress,
            crate::MaterialCatalog::default(),
        );
        let adopted = materials.absorb_missing_technique_sets(population.materials);
        report.push(format!(
            "MW2 world techsets: adopted {adopted} from {} in {:.0}ms",
            donor.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default(),
            started.elapsed().as_secs_f64() * 1000.0
        ));
    }
}

/// COD4 world technique sets that MW2 ships under another name. The lit
/// sets keep their names; the unlit ones gained a colour-space suffix.
fn mw2_techset_name(cod4: &str) -> &str {
    match cod4 {
        "wc_unlit_multiply" => "wc_unlit_multiply_lin",
        "wc_unlit_add" => "wc_unlit_add_lin",
        "wc_unlit_blend" => "wc_unlit_blend_lin",
        "wc_unlit_replace" | "wc_unlit" => "wc_unlit_replace_lin",
        "wc_unlit_screen" => "wc_unlit_screen_lin",
        "wc_unlit_falloff_add" => "wc_unlit_falloff_add_lin_ua",
        "wc_unlit_falloff_screen" => "wc_unlit_falloff_screen_lin",
        "wc_unlit_distfalloff" => "wc_unlit_distfalloff_replace",
        // Model sets (scope reticles, sight glass, lit bulbs) the same way.
        // The material's own state bits keep its blend, so a COD4 unlit or
        // effect set takes MW2's of the same shading: COD4's ACOG reticle
        // (`mc_effect`) and reflex lens (`mc_unlit`) went unrouted and
        // never drew.
        "mc_unlit_multiply" => "mc_unlit_multiply_lin",
        "mc_unlit_add" => "mc_unlit_add_lin",
        "mc_unlit_blend" => "mc_unlit_blend_lin",
        "mc_unlit_replace" | "mc_unlit" | "mc_unlit_alphatest" => "mc_unlit_replace_lin",
        "mc_effect" => "mc_effect_blend",
        _ => cod4,
    }
}

/// Simpler MW2 technique sets a World at War one can fall back to, best
/// first: WaW-only features dropped (`_sco` scrolling, charring, foliage
/// sway), a layered blend reduced to its first layer, then detail,
/// specular and normal components dropped one by one.
fn waw_techset_fallbacks(name: &str) -> Vec<String> {
    let mut base = name.to_owned();
    for feature in ["_sco", "_clothcharr", "_dfoliage"] {
        base = base.replace(feature, "");
    }
    // `l_sm_<layer0>_<layer1>...`: world blends of up to three layers.
    if let Some(rest) = base.strip_prefix("l_sm_") {
        let first = rest.split('_').next().unwrap_or(rest);
        base = format!("wc_l_sm_{first}");
    }
    // Tree canopies have no MW2 counterpart; they draw as ambient foliage.
    // MW2 has one ambient-only model shader; WaW's variants (`mc_ambient_r0c0`
    // under its foliage-sway suffixes, the grass's near LOD) draw with it.
    if base.starts_with("mc_ambient_") && base != "mc_ambient_t0c0" {
        return vec![base, "mc_ambient_t0c0".into()];
    }
    if base == "mc_treecanopy" {
        return vec!["mc_ambient_t0c0".into(), "mc_l_sm_r0c0".into()];
    }
    let mut out = vec![base.clone()];
    let mut push = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    if let Some((head, layer)) = base.rsplit_once("_sm_") {
        // r/b/t mark how the color map is used; MW2's world shaders are r.
        let layers = [
            layer.to_owned(),
            layer.replacen('t', "r", 1).replacen('b', "r", 1),
        ];
        for layer in layers {
            let mut l = layer.clone();
            push(format!("{head}_sm_{l}"));
            for drop in ["d0", "s0", "n0"] {
                l = l.replace(drop, "");
                push(format!("{head}_sm_{l}"));
            }
        }
    }
    match base.as_str() {

        "mc_sky_noncubemap" => push("wc_sky".into()),
        // WaW's scrolling-normal water (mp_makin_day's lagoon) is MW2's
        // world water shader; unrouted it drew as flat blue.
        "wc_water_dynamic" => push("wc_water".into()),
        // Unlit world strips with see-through texels (Christmas Crash's
        // light strings): MW2's unlit world shader that blends by alpha.
        "wc_unlit_nofog" | "wc_unlit_alphatest" | "wc_unlit" => {
            push("wc_unlit_blend_lin".into())
        }
        // Lit additive layers (`a`: COD4's embedded-light glows and lit
        // signs) have no MW2 world set; drawn as MW2's additive unlit world
        // shader they keep their glow instead of going unrouted.
        name if name.starts_with("wc_l_sm_a") => push("wc_unlit_add_lin".into()),
        _ => {}
    }
    if let Some(rest) = base.strip_prefix("mc_l_sm_flag_") {
        push(format!("mc_l_sm_{rest}"));
    }
    out
}

/// COD4 and WaW bake reflection probes as colour scaled to full range with
/// the brightness in alpha (BGRA8). MW2's shaders read a probe's colour
/// as is, so multiply the brightness back in here; read raw, the dark,
/// noisy corners of a probe turn into rainbow speckle on cars and glass.
fn expand_scaled_probe(mut image: bevy::prelude::Image, format: u32) -> bevy::prelude::Image {
    /// The brightness alpha spans (alpha 255 is twice the colour).
    const RANGE: f32 = 2.0;
    if format != 21 {
        return image;
    }
    if let Some(data) = image.data.as_mut() {
        for pixel in data.chunks_exact_mut(4) {
            let scale = f32::from(pixel[3]) / 255.0 * RANGE;
            for channel in &mut pixel[..3] {
                *channel = (f32::from(*channel) * scale).round().min(255.0) as u8;
            }
            pixel[3] = 255;
        }
    }
    image
}

/// Prepare the distance fog color and keep the authored height profile for
/// the renderer to sample at the camera. WaW's old fog syntax has no sun fog.
fn prepare_waw_fog(mut fog: crate::ExpFog) -> crate::ExpFog {
    if let Some(vol) = &mut fog.volumetric {
        fog.color_rgb = fog.color_rgb.map(|c| c * vol.color_scale);
        vol.color_scale = 1.0;
        vol.distance_fog = true;
        fog.sun = None;
    }
    fog
}

/// Names a zone references as comma stubs (`,name`): assets that live in
/// another zone. Stock COD4 maps point at `common_mp.ff` this way.
fn comma_stub_names(bytes: &[u8]) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    let mut i = 1;
    while i + 1 < bytes.len() {
        if bytes[i] == b',' && bytes[i - 1] == 0 {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && end - start < 128
                && matches!(bytes[end], b'a'..=b'z' | b'0'..=b'9' | b'_' | b'@' | b'/' | b'.')
            {
                end += 1;
            }
            if end > start + 2 && bytes.get(end) == Some(&0) {
                if let Ok(name) = std::str::from_utf8(&bytes[start..end]) {
                    names.insert(name.to_owned());
                }
            }
            i = end;
        }
        i += 1;
    }
    names
}


fn iw4_ptr(p: Ptr) -> fastfile_iw4::Ptr {
    fastfile_iw4::Ptr {
        block: p.block,
        offset: p.offset,
    }
}

fn image_name<'s>(s: &'s ZoneStream<'_>, header: Ptr) -> Option<&'s str> {
    match s.ptr_at(header, 32).ok()? {
        ZonePtr::Offset(p) => s.cstr(s.resolve_alias(p)).ok(),
        _ => None,
    }
}

fn name_at<'s>(s: &'s ZoneStream<'_>, header: Ptr) -> Option<&'s str> {
    match s.ptr_at(header, 0).ok()? {
        ZonePtr::Offset(p) => s.cstr(s.resolve_alias(p)).ok(),
        _ => None,
    }
}

impl AssetLinkSink for Iw3Walk {
    fn loaded(
        &mut self,
        _s: &ZoneStream<'_>,
        ty: AssetType,
        slot: Ptr,
        insert_slot: Option<Ptr>,
    ) -> fastfile_iw3::Result<()> {
        match ty {
            AssetType::Image => {
                self.last_image = self.pending_image;
                if let Some(index) = self.pending_image.take() {
                    self.materials
                        .iw3_bind(Iw3LinkKind::Image, slot, insert_slot, index);
                }
            }
            AssetType::Material => {
                if let Some(index) = self.pending_material.take() {
                    self.materials
                        .iw3_bind(Iw3LinkKind::Material, slot, insert_slot, index);
                }
            }
            AssetType::TechniqueSet => {
                if let Some(name) = self.last_techset.clone() {
                    self.techset_names.insert(slot, name.clone());
                    if let Some(insert_slot) = insert_slot {
                        self.techset_names.insert(insert_slot, name);
                    }
                }
            }
            AssetType::Fx if self.common.is_some() => {
                if let Some(common) = self.common.as_mut()
                    && let Some(name) = common.pending_fx.take()
                {
                    common.fx_names.insert(slot, name.clone());
                    if let Some(insert_slot) = insert_slot {
                        common.fx_names.insert(insert_slot, name);
                    }
                }
            }
            AssetType::XModel if self.common.is_some() => {
                if let Some(common) = self.common.as_mut()
                    && let Some(name) = common.pending_model.take()
                {
                    common.model_names.insert(slot, name.clone());
                    if let Some(insert_slot) = insert_slot {
                        common.model_names.insert(insert_slot, name);
                    }
                }
            }
            AssetType::XModel => {
                if let Some(coll) = self.pending_collision.take() {
                    self.collision.insert(slot, std::sync::Arc::clone(&coll));
                    if let Some(insert_slot) = insert_slot {
                        self.collision.insert(insert_slot, coll);
                    }
                }
                self.loaded_mesh(slot, insert_slot);
            }
            _ => {}
        }
        Ok(())
    }

    fn alias(&mut self, ty: AssetType, slot: Ptr, target: Ptr) -> fastfile_iw3::Result<()> {
        match ty {
            AssetType::Image => self.materials.iw3_alias(Iw3LinkKind::Image, slot, target),
            AssetType::Material => self
                .materials
                .iw3_alias(Iw3LinkKind::Material, slot, target),
            AssetType::TechniqueSet => {
                if let Some(name) = self.techset_names.get(&target).cloned() {
                    self.techset_names.insert(slot, name);
                }
            }
            AssetType::Fx if self.common.is_some() => {
                if let Some(common) = self.common.as_mut()
                    && let Some(name) = common.fx_names.get(&target).cloned()
                {
                    common.fx_names.insert(slot, name);
                }
            }
            AssetType::XModel if self.common.is_some() => {
                if let Some(common) = self.common.as_mut()
                    && let Some(name) = common.model_names.get(&target).cloned()
                {
                    common.model_names.insert(slot, name);
                }
            }
            AssetType::XModel => {
                self.map_xmodels.alias(iw4_ptr(slot), iw4_ptr(target));
                if let Some(coll) = self.collision.get(&target).cloned() {
                    self.collision.insert(slot, coll);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn capture_image(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
        load_def: Option<Ptr>,
    ) -> fastfile_iw3::Result<()> {
        self.pending_image = self.materials.iw3_image(s, header, load_def);
        // Lightmaps load their pixels in the zone; keep them for the world.
        if let (Some(def), Some(name)) = (load_def, image_name(s, header))
            && name.starts_with("*lightmap")
        {
            let size = s.u32_at(def, 12)? as usize;
            self.lightmap_images.insert(
                name.to_owned(),
                asset_world::Iw3LightmapImage {
                    name: name.to_owned(),
                    width: s.u16_at(header, 24)?,
                    height: s.u16_at(header, 26)?,
                    format: s.u32_at(def, 8)?,
                    pixels: s.slice_at(def, 16, size)?.to_vec(),
                },
            );
        }
        Ok(())
    }

    fn capture_fx(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        if let Some(common) = self.common.as_mut() {
            let names = &common.model_names;
            common
                .fx
                .capture_iw3(s, header, &self.materials, &|slot| names.get(&slot).cloned());
            common.pending_fx = name_at(s, header).map(str::to_owned);
        }
        Ok(())
    }

    fn capture_weapon(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        if let Some(common) = self.common.as_mut() {
            let names = &common.model_names;
            let fx_names = &common.fx_names;
            let materials = &self.materials;
            let material = |slot: Ptr| {
                let index = materials.material_index(fastfile_iw4::Ptr {
                    block: slot.block,
                    offset: slot.offset,
                })?;
                let authored = materials.materials.get(index.get())?;
                let name = authored.name.to_string();
                (!name.is_empty()).then(|| {
                    (name, materials.hud_image_name(authored).map(str::to_owned))
                })
            };
            common.weapons.capture_iw3(
                s,
                &self.strings,
                header,
                &|slot| names.get(&slot).cloned(),
                &material,
                &|slot| fx_names.get(&slot).cloned(),
            );
        }
        Ok(())
    }

    fn capture_xanim(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        let ns = self.content_ns();
        if let Some(xanims) = self.xanims.as_mut()
            && let Some(parts) = iw3_raw_xanim(s, &self.strings, header)
        {
            xanims.insert_in(
                ns,
                crate::CapturedXAnim {
                    namespace: ns,
                    parts: std::sync::Arc::new(parts),
                },
            );
        }
        Ok(())
    }

    fn capture_raw_file(&mut self, name: &str, data: &[u8]) -> fastfile_iw3::Result<()> {
        self.compass.capture(name, data, false);
        if crate::is_createart_source(name) {
            if let Some(fog) = crate::parse_createart_rawfile(name, data, false) {
                self.exp_fog = Some(fog);
                self.createart_name = Some(name.to_owned());
            }
            if let Some(text) = asset_world::decode_rawfile_text(data, false)
                && let Some(vision) = vision_set_naked(&text)
            {
                self.vision_set_naked = Some(vision);
            }
        }
        match crate::parse_film_vision_rawfile(name, data, false) {
            Ok(Some(vision)) => {
                self.film_visions
                    .insert(name.replace('\\', "/").to_ascii_lowercase(), Ok(vision));
            }
            Ok(None) => {}
            Err(error) => {
                self.film_visions
                    .insert(name.replace('\\', "/").to_ascii_lowercase(), Err(error));
            }
        }
        Ok(())
    }

    fn capture_light_def(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        let Some(name) = name_at(s, header) else {
            return Ok(());
        };
        let real = |name: &str| name.strip_prefix(',').unwrap_or(name).to_owned();
        // An image loaded in place leaves the slot marked "follows"; it is
        // the image this walk captured last. An alias points at its header.
        let (image_name_found, width) = match s.ptr_at(header, 4)? {
            ZonePtr::Offset(p) => {
                let i = s.resolve_alias(p);
                (image_name(s, i).map(real), s.u16_at(i, 24).ok())
            }
            ZonePtr::Null => (None, None),
            _ => self
                .last_image
                .and_then(|index| self.materials.images.get(index))
                .map_or((None, None), |image| {
                    (Some(real(image.name.as_str())), Some(image.width))
                }),
        };
        self.light_defs.push(asset_world::CapturedLightDef {
            namespace: crate::AssetNamespace::Iw4,
            name: crate::AssetRef::decode(&real(name)),
            attenuation_image_name: image_name_found,
            attenuation_width: width,
            attenuation_sampler: s.u8_at(header, 8)?,
            lmap_lookup_start: s.i32_at(header, 12)?,
        });
        Ok(())
    }

    fn capture_technique_set(
        &mut self,
        s: &ZoneStream<'_>,
        header: Ptr,
    ) -> fastfile_iw3::Result<()> {
        self.last_techset = name_at(s, header).map(str::to_owned);
        Ok(())
    }

    fn capture_material(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        // A technique set loaded inside this material was the last one
        // loaded; one loaded earlier is named by the slot it loaded at.
        let layout = asset_material::iw3_tech_map::Iw3MaterialLayout::of(s.shape());
        let techset = match s.ptr_at(header, layout.technique_set)? {
            ZonePtr::Offset(target) => self.techset_names.get(&target).cloned(),
            ZonePtr::Null => None,
            _ => self.last_techset.clone(),
        };
        let techset = techset.map(|name| mw2_techset_name(&name).to_owned());
        self.pending_material =
            self.materials
                .iw3_material(s, header, techset.as_deref().unwrap_or(""));
        if let (Some(index), Some(entry)) = (self.pending_material, layout.read_entry(s, header)) {
            self.captured_materials.push((index, entry));
        }
        Ok(())
    }

    fn capture_xmodel(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        let ns = self.content_ns();
        if let Some(common) = self.common.as_mut() {
            // Weapon content only: skinned skeletons for viewmodels and
            // world guns, no static meshes.
            let name = asset_model::iw3_xmodel_name(s, header);
            if let Some(skel) =
                asset_model::capture_fpv_skel_iw3(s, &self.strings, header, Some(&self.materials))
            {
                common
                    .fpv
                    .insert_in(ns, skel, Some(&self.materials));
            }
            if let Some(skel) = asset_model::capture_world_weapon_skel_iw3(
                s,
                &self.strings,
                header,
                Some(&self.materials),
            ) {
                common
                    .world_weapons
                    .insert_in(ns, skel, Some(&self.materials));
            }
            if let Some(skel) =
                asset_model::capture_fx_skel_iw3(s, &self.strings, header, Some(&self.materials))
            {
                common.fx_models.insert_skel(skel, &self.materials);
            }
            common.pending_model = name;
            return Ok(());
        }
        self.pending_skel = None;
        if let Some(found) = self.soldiers.as_mut() {
            self.pending_mesh = None;
            self.pending_collision = None;
            let name = name_at(s, header).unwrap_or("");
            if asset_model::is_arms_model(name)
                && let Some(skel) = asset_model::capture_fpv_skel_iw3(
                    s,
                    &self.strings,
                    header,
                    Some(&self.materials),
                )
            {
                self.soldier_arms.push(skel);
                return Ok(());
            }
            if !name.starts_with(',')
                && asset_model::model_kind(name) == Some(asset_model::ModelKind::Soldier)
                && let Some(mut skel) =
                    asset_model::capture_map_skel_iw3(s, &self.strings, header, Some(&self.materials))
            {
                // World at War's faces are not on MW2's rig, whose keys the
                // player animations carry.
                if s.shape() == fastfile_iw3::ZoneShape::T4
                    && let Some(pose) = skel.pose.as_mut()
                {
                    pose.face_from_anims = false;
                }
                found.push(skel);
            }
            return Ok(());
        }
        let name = name_at(s, header).unwrap_or("").to_owned();
        // A name starting with a comma is a stub: the model itself is in
        // another zone (the map's _load zone), walked first.
        if let Some(real) = name.strip_prefix(',') {
            self.pending_collision = self.named_collision.get(real).cloned();
            self.pending_mesh = self.named_meshes.get(real).cloned();
            match self.pending_mesh {
                Some(_) => self.meshes += 1,
                None => {
                    self.mesh_errors += 1;
                    self.first_mesh_error
                        .get_or_insert_with(|| format!("{name}: not in a zone walked before"));
                }
            }
            return Ok(());
        }
        if let Some(filter) = &self.mesh_filter {
            if !filter.contains(&name) {
                self.pending_collision = None;
                self.pending_mesh = None;
                return Ok(());
            }
        }
        self.pending_collision = read_model_collision(s, header).map(std::sync::Arc::new);
        if let Some(coll) = &self.pending_collision {
            self.named_collision
                .insert(name.clone(), std::sync::Arc::clone(coll));
        }
        self.pending_skel =
            asset_model::capture_map_skel_iw3(s, &self.strings, header, Some(&self.materials));
        match asset_world::build_iw3_xmodel_mesh(s, header, Some(&self.materials)) {
            Ok(mut mesh) => {
                if s.shape() == fastfile_iw3::ZoneShape::T4 {
                    whiten_wind_weighted_surfaces(&mut mesh, &self.materials);
                }
                self.meshes += 1;
                self.named_meshes.insert(name, mesh.clone());
                self.pending_mesh = Some(mesh);
            }
            Err(error) => {
                self.mesh_errors += 1;
                self.first_mesh_error
                    .get_or_insert_with(|| format!("{name}: {error}"));
            }
        }
        Ok(())
    }

    fn capture_gfx_world(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        self.gfx_world = Iw3Header::capture_kind(s, header, asset_world::Iw3HeaderKind::GfxWorld);
        Ok(())
    }

    fn capture_clip_map(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        self.clip_map = Iw3Header::capture_kind(s, header, asset_world::Iw3HeaderKind::ClipMap);
        Ok(())
    }

    fn capture_com_world(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        self.com_world = Iw3Header::capture_kind(s, header, asset_world::Iw3HeaderKind::ComWorld);
        Ok(())
    }

    fn capture_map_ents(&mut self, s: &ZoneStream<'_>, header: Ptr) -> fastfile_iw3::Result<()> {
        self.map_ents = Iw3Header::capture_kind(s, header, asset_world::Iw3HeaderKind::MapEnts);
        Ok(())
    }
}

impl Iw3Walk {
    fn content_ns(&self) -> crate::AssetNamespace {
        if self.t4_content {
            crate::AssetNamespace::T4
        } else {
            crate::AssetNamespace::Iw3
        }
    }

    /// Walks another zone of the same map (its `_load` zone) for the models
    /// the map zone names by stub. Only the captured meshes, collision and
    /// materials carry over; slot tables belong to that zone.
    fn walk_companion(&mut self, path: &Path, report: &mut Vec<String>) {
        if !path.is_file() {
            return;
        }
        let image = match asset_transport::open_zone(path) {
            Ok(image) => image,
            Err(e) => {
                report.push(format!("{}: {e:?}", path.display()));
                return;
            }
        };
        let Ok(header) = image.iw3_header() else {
            return;
        };
        let mut memory = asset_transport::Iw3ZoneMemory::for_header(&header);
        let Ok(mut stream) = memory.stream(&image.bytes) else {
            return;
        };
        let before = self.walked;
        let walked = fastfile_iw3::load_zone(&mut stream, self);
        report.push(format!(
            "{}: {} assets{}, {} model meshes named",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
            self.walked - before,
            walked
                .err()
                .map(|e| format!(" (stopped: {e})"))
                .unwrap_or_default(),
            self.named_meshes.len()
        ));
        self.techset_names.clear();
        self.collision.clear();
        self.last_techset = None;
        self.pending_image = None;
        self.pending_material = None;
        self.pending_mesh = None;
        self.pending_collision = None;
        self.map_xmodels = super::MapXModelCatalog::default();
    }

    fn loaded_mesh(&mut self, slot: Ptr, insert_slot: Option<Ptr>) {
        match self.pending_mesh.take() {
            Some(mesh) => {
                if let Some(skel) = self.pending_skel.take() {
                    self.map_xmodels.insert_scene_skel(mesh.name.clone(), skel);
                }
                self.map_xmodels
                    .capture_iw3(mesh, iw4_ptr(slot), insert_slot.map(iw4_ptr));
            }
            None => self.map_xmodels.note_failed(),
        }
    }

    /// The clip map's static models, each with the collision its model
    /// carried: COD4 maps built from props stand on these.
    fn place_clip_models(&self, s: &ZoneStream<'_>, clip: &mut crate::ClipCollision) -> usize {
        let Some(header) = &self.clip_map else {
            return 0;
        };
        let (Some(count), Some(rows)) = (header.u32(16), header.ptr(s, 20)) else {
            return 0;
        };
        let mut placed = 0;
        for index in 0..count as usize {
            let row = rows.at(index * 80);
            let model = match s.ptr_at(row, 4) {
                Ok(ZonePtr::Offset(target)) => self.collision.get(&target),
                _ => self.collision.get(&row.at(4)),
            };
            let Some(coll) = model else {
                continue;
            };
            let read = |off| s.f32_at(row, off).unwrap_or(0.0);
            let mut inv_scaled_axis = [[0.0; 3]; 3];
            let mut bounds_mid = [0.0; 3];
            let mut bounds_half = [0.0; 3];
            for axis in 0..3 {
                for (column, value) in inv_scaled_axis[axis].iter_mut().enumerate() {
                    *value = read(20 + (axis * 3 + column) * 4);
                }
                let (min, max) = (read(56 + axis * 4), read(68 + axis * 4));
                bounds_mid[axis] = (min + max) * 0.5;
                bounds_half[axis] = ((max - min) * 0.5).max(0.0);
            }
            clip.static_models.push(crate::ClipPlacedStaticModel {
                index: index as u32,
                name: String::new(),
                model: clipmap_iw4::ClipStaticModel {
                    origin: [read(8), read(12), read(16)],
                    inv_scaled_axis,
                    bounds_mid,
                    bounds_half,
                    coll: (**coll).clone(),
                },
            });
            placed += 1;
        }
        placed
    }
}

/// A COD4 model's collision surfaces. Bounds are mins/maxs in COD4 and a
/// midpoint and half size here.
fn read_model_collision(s: &ZoneStream<'_>, header: Ptr) -> Option<clipmap_iw4::XModelColl> {
    let count = s.i32_at(header, 156).ok()?.max(0) as usize;
    let mut surfs = Vec::with_capacity(count);
    if let ZonePtr::Offset(arr) = s.ptr_at(header, 152).ok()? {
        let arr = s.resolve_alias(arr);
        for i in 0..count {
            let row = arr.at(i * 44);
            let f = |off| s.f32_at(row, off).ok();
            let mins = [f(8)?, f(12)?, f(16)?];
            let maxs = [f(20)?, f(24)?, f(28)?];
            let tri_count = s.i32_at(row, 4).ok()?.max(0) as usize;
            let mut tris = Vec::with_capacity(tri_count);
            if let ZonePtr::Offset(tri_arr) = s.ptr_at(row, 0).ok()? {
                let tri_arr = s.resolve_alias(tri_arr);
                for t in 0..tri_count {
                    let tri = tri_arr.at(t * 48);
                    let v = |off: usize| -> Option<[f32; 4]> {
                        let g = |o| s.f32_at(tri, off + o).ok();
                        Some([g(0)?, g(4)?, g(8)?, g(12)?])
                    };
                    tris.push(clipmap_iw4::XModelCollTri {
                        plane: v(0)?,
                        svec: v(16)?,
                        tvec: v(32)?,
                    });
                }
            }
            surfs.push(clipmap_iw4::XModelCollSurf {
                tris,
                midpoint: [0, 1, 2].map(|a| (mins[a] + maxs[a]) * 0.5),
                half_size: [0, 1, 2].map(|a| (maxs[a] - mins[a]) * 0.5),
                bone_idx: s.i32_at(row, 32).ok()?,
                contents: s.u32_at(row, 36).ok()?,
                surf_flags: s.u32_at(row, 40).ok()?,
            });
        }
    }
    Some(clipmap_iw4::XModelColl {
        coll_lod: s.i16_at(header, 198).ok()?,
        contents: s.u32_at(header, 160).ok()?,
        surfs,
    })
}

/// Walks a COD4 or World at War zone for its soldiers alone (the Sandbox
/// skin index and donors, as `lane::iw4::walk_soldier_donor` does MW2's):
/// keeps the bodies and heads `keep` wants, prunes the zone's materials to
/// theirs and decodes those images from the game's IWDs.
pub(crate) fn walk_soldier_donor_iw3(
    path: &Path,
    seed: crate::MaterialCatalog,
    keep: &dyn Fn(&str) -> bool,
    wanted_arms: &[String],
) -> Result<super::iw4::SoldierDonor, String> {
    let started = std::time::Instant::now();
    let image = asset_transport::open_zone(path).map_err(|error| format!("open: {error:?}"))?;
    let header = image.iw3_header().map_err(|error| format!("header: {error}"))?;
    let mut memory = asset_transport::Iw3ZoneMemory::for_header(&header);
    let mut stream = memory
        .stream(&image.bytes)
        .map_err(|error| format!("arenas: {error}"))?;
    let mut walk = Iw3Walk {
        materials: seed,
        soldiers: Some(Vec::new()),
        ..Default::default()
    };
    walk.materials
        .set_capture_zone(crate::ZoneOwner::from_zone_path(path));
    let walked = fastfile_iw3::load_zone(&mut stream, &mut walk);
    let mut report = vec![match &walked {
        Ok(_) => format!("walked {} assets", walk.walked),
        Err(error) => format!("walk stopped after {} assets — {error}", walk.walked),
    }];
    let walk_ms = started.elapsed().as_secs_f32() * 1000.0;
    let skels = walk.soldiers.take().unwrap_or_default();
    let arm_skels = std::mem::take(&mut walk.soldier_arms);
    // The donor walk reads WaW zones without the weapon bundle's WaW flag;
    // the sleeves still belong to WaW.
    let arms_ns = if crate::zone_game_for_path(path) == Some(ZoneGame::T4) {
        crate::AssetNamespace::T4
    } else {
        walk.content_ns()
    };
    let captured = std::mem::take(&mut walk.captured_materials);
    let mut materials = std::mem::take(&mut walk.materials);
    drop(walk);
    drop(stream);
    drop(memory);
    drop(image);
    materials.iw3_settle_namespaces(&captured);
    materials.retarget_unrouted_techsets(waw_techset_fallbacks);
    if crate::zone_game_for_path(path) == Some(ZoneGame::T4) {
        waw_plain_wind_shaders(&mut materials);
    }
    materials.reroute_stub_materials();
    let mut build = crate::BodyMeshBuild::default();
    for skel in skels {
        build.insert_captured(skel, Some(&materials));
    }
    let mut zone_arms = crate::FpvMeshBuild::default();
    for skel in arm_skels {
        zone_arms.insert_in(arms_ns, skel, Some(&materials));
    }
    let names: Vec<String> = build
        .wearable_bodies()
        .into_iter()
        .chain(build.wearable_heads())
        .map(str::to_owned)
        .collect();
    let bodies = build.take_where(keep);
    // World at War's sleeves hold MW2's guns, as do COD4's multiplayer ones
    // (`viewhands_sas_woodland`); its campaign's (`viewhands_player_*`)
    // come apart under MW2's animations, so they are left out.
    let arm_names: Vec<String> = zone_arms
        .names_in(arms_ns)
        .filter(|name| arms_ns == crate::AssetNamespace::T4 || !asset_model::cod4_sleeves_break(name))
        .filter(|name| super::iw4::sleeves_have_textures(&zone_arms, arms_ns, name, &materials))
        .map(str::to_owned)
        .collect();
    let arms = zone_arms.take_where(&|name| wanted_arms.iter().any(|arm| arm == name));
    let mut wanted: std::collections::HashSet<String> = bodies
        .iter()
        .flat_map(|(_, entry)| entry.material_keys.iter().flatten())
        .map(|key| key.name.as_str().to_owned())
        .collect();
    for index in 0..arms.len() {
        if let Some(entry) = arms.get_at(index) {
            wanted.extend(
                entry
                    .material_keys
                    .iter()
                    .flatten()
                    .map(|key| key.name.as_str().to_owned()),
            );
        }
    }
    materials.retain_materials(|material| wanted.contains(material.name.as_str()));
    // A zone may lend sleeves alone (for a body from another level).
    if !bodies.is_empty() || arms.len() > 0 {
        let progress = LoadProgress::default();
        let stage = progress.begin_scoped(StageId::Images, "skin donor", None);
        match crate::decode_material_color_maps(
            path,
            &mut materials,
            &stage,
            crate::session_load::load_pool(),
        ) {
            Ok(stats) => report.push(format!(
                "{} bodies, {} sleeves, {} materials, images {}/{} decoded ({} missing); walk {walk_ms:.0}ms, total {:.0}ms",
                bodies.len(),
                arms.len(),
                materials.materials.len(),
                stats.decoded,
                stats.requested,
                stats.missing,
                started.elapsed().as_secs_f32() * 1000.0
            )),
            Err(error) => report.push(format!("images: {error}")),
        }
        stage.done();
    }
    Ok(super::iw4::SoldierDonor {
        bodies,
        materials,
        names,
        vehicles: Vec::new(),
        props: Vec::new(),
        models: Vec::new(),
        arms,
        arm_names,
        outfit_kits: Vec::new(),
        report,
    })
}

impl AssetSink for Iw3Walk {
    fn set_script_strings(&mut self, strings: ScriptStrings) {
        self.strings = strings;
    }

    fn load_asset(
        &mut self,
        s: &mut ZoneStream<'_>,
        _index: usize,
        ty: AssetType,
        slot: Ptr,
    ) -> fastfile_iw3::Result<()> {
        fastfile_iw3::load_asset_at_observed(s, ty, slot, self)?;
        self.walked += 1;
        Ok(())
    }
}

/// WaW's "t" model shaders (`mc_l_sm_t0c0...`: waving flags, cloth) and
/// its tree canopies keep
/// wind weights in the vertex colour, not a tint; MW2's shaders multiply
/// vertex colour in, which painted flags green and yellow. Those surfaces
/// get white vertex colour.
/// COD4 icon images whose name differs from their material's
/// (`hud_icon_ak74u` draws `hud_akd74u`).
fn iw3_icon_image_stem(stem: &str) -> Option<&'static str> {
    Some(match stem {
        "ak74u" => "akd74u",
        "m4" | "m4a1" => "m4carbine",
        "m16" => "m16a4",
        "dragunov" => "dragunovsvd",
        "beretta" | "m9" => "m9beretta",
        "usp" => "usp_45",
        "deserteagle" | "desert_eagle_gold" | "deserteaglegold" => "desert_eagle",
        "saw" | "m249" => "m249saw",
        "m1014" | "benelli" => "benelli_m4",
        "remington700" | "r700" => "remington_700",
        "barrett" => "barrett50cal",
        "uzi" => "mini_uzi",
        "skorpion" => "skorpian",
        "m21" => "m14_scoped",
        "winchester" => "winchester1200",
        "colt_45" => "colt45",
        "winchester_1200" => "winchester1200",
        "m16a4_grenade" => "m16a4_m203",
        "40mm_grenade" => "40mmgrenade",
        "pistol" => "colt45",
        _ => return None,
    })
}

fn whiten_wind_weighted_surfaces(mesh: &mut asset_world::ModelMesh, materials: &crate::MaterialCatalog) {
    use bevy::render::mesh::{Mesh, VertexAttributeValues};
    for lod in &mut mesh.lod_surfaces {
        for surf in lod.iter_mut() {
            let Some(material) = surf.material.and_then(|m| materials.materials.get(m)) else {
                continue;
            };
            let techset = material.technique_set.as_str();
            let techset = techset.strip_prefix(',').unwrap_or(techset);
            if !(techset.contains("_sm_t")
                || techset.contains("_hsm_t")
                || techset.contains("_sm_flag_")
                || techset.starts_with("mc_treecanopy")
                || techset.contains("_dfoliage"))
            {
                continue;
            }
            for vertex in &mut surf.packed_vertices {
                vertex[16..20].copy_from_slice(&[0xff; 4]);
            }
            if let Some(VertexAttributeValues::Float32x4(colors)) =
                surf.mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            {
                for c in colors.iter_mut() {
                    *c = [1.0; 4];
                }
            }
        }
    }
}

/// WaW model shaders MW2 cannot draw, renamed to plain MW2 ones: the
/// wind/cloth shaders (`mc_l_sm_t0c0...`, `mc_l_sm_flag_t0...`) read a
/// vertex input MW2's model vertices lack, so they drew as the refusal
/// checker (no sway now); Cook-Torrance metal has no MW2 twin at all.
fn waw_plain_wind_shaders(materials: &mut crate::MaterialCatalog) -> usize {
    let mut moved = 0;
    for m in &mut materials.materials {
        if m.name.as_str() == "mc/mtl_static_peleliu_barbedwire" {
            // The opaque MW2 fallback writes a constant alpha. Preserve
            // color-map alpha for WaW's authored cutout test.
            m.technique_set = asset_material::AssetRef::decode("mc_l_sm_b0c0");
            m.route = None;
            m.technique_table = None;
            moved += 1;
            continue;
        }
        let name = m.technique_set.as_str();
        let bare = name.strip_prefix(',').unwrap_or(name);
        let bare = bare.replacen("_sm_flag_", "_sm_", 1);
        // WaW's Cook-Torrance metal shader (Tokarev, DP-28, MG42, M1919)
        // has no MW2 counterpart; the standard lit model shader stands in.
        if bare == "mc_cooktorrance_sm" {
            m.technique_set = asset_material::AssetRef::decode("mc_l_sm_r0c0n0s0");
            m.route = None;
            m.technique_table = None;
            moved += 1;
            continue;
        }
        if bare.starts_with("mc_") && (bare.contains("_sm_t") || bare.contains("_hsm_t")) {
            let plain = bare.replacen("_sm_t", "_sm_r", 1).replacen("_hsm_t", "_hsm_r", 1);
            m.technique_set = asset_material::AssetRef::decode(&plain);
            m.route = None;
            m.technique_table = None;
            moved += 1;
        }
    }
    moved
}

/// MW2's world water shader (`wc_water`) samples a wave map, `waterMap`,
/// which COD4's water carries and WaW's (`wc_water_dynamic`: mp_makin_day's
/// lagoon) does not: it has a scrolling normal map instead. The catalog's
/// still ripple stands in, as it does for every water map.
fn give_waw_water_a_wave_map(materials: &mut crate::MaterialCatalog) {
    const WATER_MAP_HASH: u32 = 0xd617_0bc9;
    let needs: Vec<usize> = materials
        .materials
        .iter()
        .enumerate()
        .filter(|(_, m)| m.technique_set.as_str() == "wc_water")
        .filter(|(_, m)| !m.textures.iter().any(|t| t.semantic == crate::TS_WATER_MAP))
        .map(|(i, _)| i)
        .collect();
    if needs.is_empty() {
        return;
    }
    let image = materials.water_image();
    for i in needs {
        let material = &mut materials.materials[i];
        // Dynamic (ocean) water keeps masks for its own shader in `waterColor`
        // and `waterGroundColor` (reds and greens); its surface colour is
        // `waterSkyColor`. MW2's shader reads the first two as colours, so
        // Makin's and the Black Cats' sea drew red.
        const OCEAN_BUMP_HASH: u32 = 0x2d1a_2bf4;
        const WATER_COLOR_HASH: u32 = 0xb82a_51e8;
        const WATER_GROUND_COLOR_HASH: u32 = 0x9f73_4e4d;
        const WATER_SKY_COLOR_HASH: u32 = 0x7a6e_eae9;
        let constant = |hash| material.constants.iter().find(|c| c.name_hash == hash).map(|c| c.literal);
        if let (Some(_), Some(sky)) = (constant(OCEAN_BUMP_HASH), constant(WATER_SKY_COLOR_HASH)) {
            for c in &mut material.constants {
                if matches!(c.name_hash, WATER_COLOR_HASH | WATER_GROUND_COLOR_HASH) {
                    c.literal = [sky[0], sky[1], sky[2], c.literal[3]];
                }
            }
        }
        let sampler_state = material.textures.first().map_or(0, |t| t.sampler_state);
        material.textures.push(asset_material::MaterialTextureBinding {
            name_hash: WATER_MAP_HASH,
            name_start: b'w',
            name_end: b'p',
            sampler_state,
            semantic: crate::TS_WATER_MAP,
            image: Some(image),
        });
    }
}

/// Bakes a WaW sky dome into the map's BSP sky cubemap(s): MW2 draws only
/// cubemap skies, and the dome's flat texture has no MW2 shader.
fn bake_waw_sky(
    dome: &asset_world::ModelMesh,
    materials: &mut crate::MaterialCatalog,
    fog: Option<&crate::ExpFog>,
) -> String {
    const COLOR_MAP: u8 = 2;
    let color_image = |materials: &crate::MaterialCatalog, m: usize| {
        materials.materials.get(m)?.textures.iter().find(|t| t.semantic == COLOR_MAP)?.image
    };
    let mut layers: Vec<(u64, &bevy::render::mesh::Mesh, bevy::prelude::Image)> =
        Vec::new();
    for surf in dome.surfaces() {
        let Some(m) = surf.material else { continue };
        let Some(image) = color_image(materials, m)
            .and_then(|i| materials.images.get(i))
            .and_then(|img| Some(img.decoded.as_ref()?.to_image()))
        else {
            continue;
        };
        let sort = materials.materials[m].sort_key as u64;
        layers.push((sort, &surf.mesh, image));
    }
    layers.sort_by_key(|l| l.0);
    let dome_layers: Vec<_> = layers
        .iter()
        .map(|(_, mesh, image)| asset_world::sky_bake::DomeLayer { mesh, image })
        .collect();
    const SIZE: usize = 512;
    let Some(mut pixels) = asset_world::sky_bake::bake_dome_cubemap(&dome_layers, SIZE) else {
        return format!("no readable layer ({} surfaces)", dome.surfaces().len());
    };
    if let Some(fog) = fog.filter(|_| std::env::var_os("JMOD_WAW_FLAT_FOG").is_none()) {
        asset_world::sky_bake::fog_cubemap(&mut pixels, SIZE, fog.color_rgb, |ray| {
            waw_sky_fog(fog, ray.z)
        });
    }
    // The BSP sky: wc_sky materials whose colour map is a cubemap.
    let targets: Vec<usize> = materials
        .materials
        .iter()
        .enumerate()
        .filter(|(_, m)| m.technique_set.as_str() == "wc_sky")
        .filter_map(|(i, _)| color_image(materials, i))
        .filter(|&img| {
            materials.images.get(img).and_then(|i| i.decoded.as_ref()).is_some_and(|d| {
                d.descriptor().size.depth_or_array_layers == 6
            })
        })
        .collect();
    // The bake goes into a row of its own, named after the cube it replaces,
    // and the sky materials point at it. Writing into the cube's own row is
    // lost when that row belongs to a common zone: mp_makin_day's `makin1_ft`
    // is WaW common_mp's night placeholder, and the common row comes back
    // over the bake, so the map drew a night sky with no clouds.
    let mut baked_rows: Vec<(usize, usize)> = Vec::new();
    for &target in &targets {
        let mut row = materials.images[target].clone();
        let Some(old) = row.decoded.as_ref() else { continue };
        let mut baked = old.to_image();
        baked.texture_descriptor.size = bevy::render::render_resource::Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 6,
        };
        baked.texture_descriptor.mip_level_count = 1;
        baked.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8Unorm;
        baked.data = Some(pixels.clone());
        row.name = asset_material::AssetRef::decode(&format!("{}_jmod_sky", row.name.as_str()));
        row.width = SIZE as u16;
        row.height = SIZE as u16;
        row.level_count = 1;
        row.payload = std::sync::Arc::new(Vec::new());
        row.decoded = Some(std::sync::Arc::new(baked.into()));
        row.common_owned = false;
        row.decoded_variant = None;
        row.decoded_by = None;
        row.pending_decode = None;
        baked_rows.push((target, materials.images.len()));
        materials.images.push(row);
    }
    for material in materials.materials.iter_mut().filter(|m| m.technique_set.as_str() == "wc_sky") {
        for texture in material.textures.iter_mut().filter(|t| t.semantic == COLOR_MAP) {
            if let Some((_, baked)) = baked_rows.iter().find(|(target, _)| texture.image == Some(*target)) {
                texture.image = Some(*baked);
            }
        }
    }
    format!("baked {} layers into {} sky cubemap(s)", layers.len(), targets.len())
}

/// The fraction of WaW's sky that survives its fog, for a view ray with
/// vertical component `up`. WaW's sky shader (`sky_noncubemap`) fogs the
/// dome as if it stood 7700 units away, with the same height fog as the
/// world: the density halves every half-height above the eye, so the
/// horizon fades into the fog colour and the zenith stays clear. The bake
/// takes the eye at the base height, where the density is as authored.
fn waw_sky_fog(fog: &crate::ExpFog, up: f32) -> f32 {
    const SKY_DISTANCE: f32 = 7700.0;
    let density = fog.density();
    if density <= 0.0 {
        return 1.0;
    }
    let mean = match fog.volumetric {
        Some(volume) if volume.halfway_height > 0.0 => {
            let k = (SKY_DISTANCE * up / volume.halfway_height).clamp(-64.0, 64.0);
            if k.abs() > 1.0e-4 {
                (1.0 - (-k).exp2()) / (k * std::f32::consts::LN_2)
            } else {
                1.0
            }
        }
        _ => 1.0,
    };
    let keep = (-density * (mean * SKY_DISTANCE - fog.start_dist)).exp().min(1.0);
    keep.max(1.0 - fog.max_opacity)
}

/// The worldspawn's `skyboxmodel` (WaW), from the first entity block.
fn worldspawn_skybox_model(text: &str) -> Option<&str> {
    let block = &text[..text.find('}').unwrap_or(text.len())];
    let rest = &block[block.find("\"skyboxmodel\"")? + "\"skyboxmodel\"".len()..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    Some(&rest[start..end]).filter(|name| !name.is_empty())
}

fn entity_text<'s>(s: &'s ZoneStream<'_>, map_ents: &Iw3Header) -> Option<&'s str> {
    let len = map_ents.i32(8)?.max(0) as usize;
    let bytes = s.slice_at(map_ents.ptr(s, 4)?, 0, len).ok()?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).ok()
}

impl ZoneLane for Iw3Lane {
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
        material_seed: crate::MaterialCatalog,
        _common_film_visions: &mut std::collections::BTreeMap<
            String,
            Result<crate::FilmVision, crate::FilmVisionParseError>,
        >,
    ) -> LoadedWorld {
        let policy = WorldDrawPolicy::iw4();
        let mut report = vec![format!("game: IW3 ({})", path.display())];
        let header = match image.iw3_header() {
            Ok(h) => h,
            Err(e) => {
                return LoadedWorld::with_gap(
                    policy,
                    PreparedCapability::PreparedWorld,
                    format!("IW3 zone header: {e}"),
                    Some("assets::lane::iw3::load_world/zone_header"),
                );
            }
        };
        let mut memory = asset_transport::Iw3ZoneMemory::for_header(&header);
        let mut stream = match memory.stream(&image.bytes) {
            Ok(s) => s,
            Err(e) => {
                return LoadedWorld::with_gap(
                    policy,
                    PreparedCapability::PreparedWorld,
                    format!("IW3 zone arenas: {e}"),
                    Some("assets::lane::iw3::load_world/zone_arenas"),
                );
            }
        };

        let stage = progress.begin_scoped(StageId::MapAssets, "walk", None);
        let mut walk = Iw3Walk {
            materials: material_seed,
            ..Default::default()
        };
        walk.materials
            .set_capture_zone(crate::ZoneOwner::from_zone_path(path));
        // Stock maps keep shared props (breakables, barrels) in the game's
        // common_mp; only the models this map names as stubs are built.
        let common = path.with_file_name("common_mp.ff");
        if common.is_file() && common != path {
            let wanted = comma_stub_names(&image.bytes);
            if !wanted.is_empty() {
                walk.mesh_filter = Some(wanted);
                walk.walk_companion(&common, &mut report);
                walk.mesh_filter = None;
            }
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            walk.walk_companion(&path.with_file_name(format!("{stem}_load.ff")), &mut report);
        }
        walk.map_xmodels
            .set_capture_zone(crate::ZoneOwner::from_zone_path(path));
        let walked = fastfile_iw3::load_zone(&mut stream, &mut walk);
        match &walked {
            Ok(_) => report.push(format!("zone walk: complete, {} assets", walk.walked)),
            Err(e) => report.push(format!(
                "zone walk: stopped after {} assets — {e}",
                walk.walked
            )),
        }
        stage.set_completed(walk.walked as u64);
        stage.finish_from(&walked);

        report.push(format!(
            "model meshes: {} captured, {} failed{}",
            walk.meshes,
            walk.mesh_errors,
            walk.first_mesh_error
                .as_deref()
                .map(|e| format!(" (first: {e})"))
                .unwrap_or_default()
        ));
        borrow_mw2_world_techsets(&mut walk.materials, progress, &mut report);
        let moved = walk
            .materials
            .iw3_settle_namespaces(&std::mem::take(&mut walk.captured_materials));
        report.push(format!(
            "material namespaces: {moved} COD4 materials take MW3 technique sets"
        ));
        // WaW blended terrain (`l_sm_<layer>_<layer>...`) keeps layer
        // weights in its vertex color; note it before the names change.
        let layered_materials: std::collections::HashSet<usize> = walk
            .materials
            .materials
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                let name = m.technique_set.as_str();
                // `t` layers (`wc_l_sm_t0c0...`) blend by vertex color too.
                name.starts_with("l_sm_") || name.starts_with("wc_l_sm_t")
            })
            .map(|(i, _)| i)
            .collect();
        report.push(format!("layered materials: {}", layered_materials.len()));
        // A WaW map can name materials no zone defines: the multiplayer
        // build censored them (Nazi flags). Nothing draws there in retail.
        let hidden_materials: std::collections::HashSet<usize> = if image.game
            == asset_core::ZoneGame::T4
        {
            walk.materials
                .materials
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    let name = m.name.as_str();
                    (name.starts_with("mc/") || name.starts_with("wc/"))
                        && m.technique_set.as_str().is_empty()
                        && m.textures.is_empty()
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            Default::default()
        };
        if !hidden_materials.is_empty() {
            let mut names: Vec<_> = hidden_materials
                .iter()
                .map(|&i| walk.materials.materials[i].name.as_str().to_owned())
                .collect();
            names.sort();
            report.push(format!("undefined materials hidden: {names:?}"));
        }
        let retargeted = walk.materials.retarget_unrouted_techsets(waw_techset_fallbacks);
        report.push(format!(
            "material route: {retargeted} take a simpler MW2 technique set"
        ));
        if image.game == asset_core::ZoneGame::T4 {
            let moved = waw_plain_wind_shaders(&mut walk.materials);
            report.push(format!("material route: {moved} WaW wind model shaders drawn plain"));
        }
        let routed = walk.materials.reroute_stub_materials();
        report.push(format!(
            "material route: {routed} by MW2 technique-set name, {} unrouted",
            walk.materials.unrouted_material_count()
        ));
        let stage = progress.begin_scoped(StageId::Images, "map", None);
        match crate::decode_material_color_maps(
            path,
            &mut walk.materials,
            &stage,
            crate::session_load::load_pool(),
        ) {
            Ok(stats) => {
                report.push(format!(
                    "IWD color/normal maps: {}/{} decoded, {} missing, {} unsupported from {} archives",
                    stats.decoded, stats.requested, stats.missing, stats.unsupported, stats.archives
                ));
                if let Some(gap) = stats.first_gap {
                    report.push(format!("IWD material-map gap: {gap}"));
                }
                if let Some(gap) = stats.first_unsupported {
                    report.push(format!("IWD material-map unsupported: {gap}"));
                }
            }
            Err(error) => report.push(format!("IWD material-map gap: {error}")),
        }
        stage.done();

        let collision = walk.clip_map.as_ref().and_then(|clip| {
            match asset_world::build_iw3_clip_collision(&stream, clip) {
                Ok(mut clip) => {
                    let placed = walk.place_clip_models(&stream, &mut clip);
                    report.push(format!("static model collision: {placed} placed"));
                    let solid = clip
                        .brushes
                        .iter()
                        .filter(|b| b.contents & MASK_PLAYER_SOLID != 0)
                        .count();
                    report.push(format!(
                        "clip brushes extracted: {} ({solid} player-solid); mesh verts={} tris={}",
                        clip.brushes.len(),
                        clip.mesh.verts.len(),
                        clip.mesh.tri_indices.len() / 3
                    ));
                    Some(clip)
                }
                Err(e) => {
                    report.push(format!("clip brushes: extract failed — {e}"));
                    None
                }
            }
        });

        let text = walk
            .map_ents
            .as_ref()
            .and_then(|ents| entity_text(&stream, ents));
        let spawns = text
            .map(|text| asset_world::dm_spawn_points_from_text(text, collision.as_ref()))
            .unwrap_or_default();
        let intermission_view = text.and_then(asset_world::parse_intermission_view);
        report.push(format!("ffa spawns: {}", spawns.len()));
        // COD4 and WaW map scripts are plain text: `setupMiniMap` names the
        // compass material, and the two `minimap_corner` ents frame it.
        let facts = crate::MapFacts {
            minimap_corners: text.and_then(asset_world::parse_minimap_corners),
            north_yaw: text.and_then(asset_world::parse_worldspawn_north_yaw),
            compass: std::mem::take(&mut walk.compass).resolve(&walk.materials),
            // COD4 and WaW map scripts aren't read for their sides, and
            // Demolition isn't native here: `_globallogic`'s default,
            // allies attacking, as NX1 maps do.
            script_sound: crate::MapScriptSoundFacts {
                attackers: Some("allies".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        report.push(format!(
            "compass: {:?} -> {:?}",
            facts.compass.material, facts.compass.image
        ));

        let stage = progress.begin_scoped(StageId::MapAssets, "geometry", None);
        let Some(gfx) = walk.gfx_world else {
            stage.fail();
            let mut loaded = LoadedWorld {
                world: PreparedWorld {
                    policy,
                    intermission_view,
                    ..Default::default()
                },
                collision,
                spawns,
                report,
                ..Default::default()
            };
            loaded.push_gap(
                PreparedCapability::PreparedWorld,
                "no GfxWorld retained — nothing to draw",
                Some("assets::lane::iw3::load_world/no_gfx_world"),
            );
            return loaded;
        };
        let world = asset_world::Iw3GfxWorld::read(gfx).map(|mut g| {
            g.layered_materials = layered_materials;
            g.hidden_materials = hidden_materials.clone();
            g
        });
        let lightmaps: Vec<asset_world::Iw3LightmapPage> =
            (0..world.as_ref().map_or(0, |g| g.lightmap_count))
                .map(|i| asset_world::Iw3LightmapPage {
                    primary: walk
                        .lightmap_images
                        .remove(&format!("*lightmap{i}_primary")),
                    secondary: walk
                        .lightmap_images
                        .remove(&format!("*lightmap{i}_secondary")),
                })
                .collect();
        let built = match &world {
            Ok(g) => asset_world::build_iw3_world_draw(
                &stream,
                g,
                std::mem::take(&mut walk.materials),
                walk.com_world.as_ref(),
                &lightmaps,
            ),
            Err(_) => Err(asset_world::WorldMeshError::NoGeometry),
        };
        stage.finish_from(&built);
        match built {
            Ok((mut draw, mut materials)) => {
                draw.light_defs = std::mem::take(&mut walk.light_defs);
                if let Ok(pages) = &draw.lightmap
                    && let Some(first) = pages.iter().flatten().next()
                {
                    report.push(format!(
                        "lightmap page means: {}",
                        asset_world::lightmap_page_means(first)
                    ));
                }
                if let Ok(g) = world.as_ref() {
                    let f = |off: usize| g.header.u32(off).map_or(f32::NAN, f32::from_bits);
                    let sun = 72;
                    report.push(format!(
                        "sun: ambientScale={:.3} ambientColor=[{:.3},{:.3},{:.3}] diffuseFraction={:.3} sunLight={:.3} sunColor=[{:.3},{:.3},{:.3}] sunColorFromBsp=[{:.3},{:.3},{:.3}] primary={:?}",
                        f(sun + 64), f(sun + 68), f(sun + 72), f(sun + 76), f(sun + 80), f(sun + 84),
                        f(sun + 88), f(sun + 92), f(sun + 96), f(204), f(208), f(212),
                        draw.primary_lights.iter().take(3).map(|l| (l.light_type, l.color)).collect::<Vec<_>>()
                    ));
                }
                // COD4 maps pick their vision in the createart script
                // (VisionSetNaked); a vision named after the map is the fallback.
                let stem = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let vision_key = walk
                    .vision_set_naked
                    .as_ref()
                    .map(|name| format!("vision/{name}.vision"))
                    .filter(|key| walk.film_visions.contains_key(key))
                    .unwrap_or_else(|| format!("vision/{stem}.vision"));
                let film_vision = match walk.film_visions.get(&vision_key) {
                    // JMOD_NO_FILM_VISION: the map without its grading (diagnostics).
                    _ if std::env::var_os("JMOD_NO_FILM_VISION").is_some() => None,
                    Some(Ok(vision)) => Some(vision.clone()),
                    _ => None,
                };
                report.push(format!(
                    "film vision: {} ({vision_key}); createart fog: {}",
                    if film_vision.is_some() { "READY" } else { "missing" },
                    walk.exp_fog.as_ref().map_or_else(
                        || "missing".to_owned(),
                        |fog| format!(
                            "start={:.0} half={:.0} rgb={:?}",
                            fog.start_dist, fog.halfway_dist, fog.color_rgb
                        )
                    )
                ));
                report.push(format!(
                    "light defs: {} ({})",
                    draw.light_defs.len(),
                    draw.light_defs
                        .iter()
                        .map(|def| def.name.as_str().to_owned())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                report.push(format!(
                    "world mesh: {} vertices, {} triangles, {} surfaces ({} skipped, {} with no MW2 technique set)",
                    draw.stats.vertices,
                    draw.stats.triangles,
                    draw.stats.surfaces,
                    draw.stats.skipped_surfaces,
                    draw.stats.unrouted_surfaces
                ));
                if draw.stats.unrouted_surfaces != 0 {
                    let mut unrouted: Vec<String> = draw
                        .surface_materials
                        .iter()
                        .flatten()
                        .filter_map(|&index| materials.materials.get(index))
                        .filter(|m| m.route.is_none())
                        .map(|m| format!("{} ({})", m.name.as_str(), m.technique_set.as_str()))
                        .collect();
                    unrouted.sort();
                    unrouted.dedup();
                    report.push(format!("world materials with no MW2 technique set: {unrouted:?}"));
                }
                report.push(match &draw.lightmap {
                    Ok(pages) => format!(
                        "lightmaps: {}/{} pages decoded, {} lightmapped surfaces",
                        pages.iter().flatten().count(),
                        pages.len(),
                        draw.surface_lightmapped.iter().filter(|&&lit| lit).count()
                    ),
                    Err(gap) => format!("lightmaps: none ({gap})"),
                });
                report.push(format!(
                    "dpvs: cells={} planes={} nodes={} portals={}",
                    draw.dpvs.cell_count,
                    draw.dpvs.planes.len(),
                    draw.dpvs.nodes.len(),
                    draw.dpvs
                        .portals_per_cell
                        .iter()
                        .map(Vec::len)
                        .sum::<usize>()
                ));
                give_waw_water_a_wave_map(&mut materials);
                // WaW's sky is a dome model around the camera, named by the
                // worldspawn; its BSP sky is a placeholder cubemap. The dome
                // bakes into that cubemap.
                if let Some(name) = text.and_then(worldspawn_skybox_model) {
                    let line = match walk.map_xmodels.take_named_mesh(name) {
                        Some(dome) => bake_waw_sky(
                            &dome,
                            &mut materials,
                            walk.exp_fog.map(prepare_waw_fog).as_ref(),
                        ),
                        None => "dome model not in the zone".into(),
                    };
                    report.push(format!("skybox model: {name}: {line}"));
                }
                walk.map_xmodels.drop_surfaces(|m| hidden_materials.contains(&m));
                let mut models = place_static_models(
                    &stream,
                    world.as_ref().ok(),
                    std::mem::take(&mut walk.map_xmodels),
                    text,
                );
                if let Some(clip) = collision.as_ref() {
                    asset_world::capture_brush_trigger_hulls(&mut models.map_use_triggers, clip);
                }
                report.push(format!(
                    "script models: {} placed",
                    models.script_instances.len()
                ));
                if let Some(error) = &models.static_error {
                    report.push(format!("static models: {error}"));
                }
                report.push(format!(
                    "static models: {}/{} placed, {} unique meshes ({} unresolved)",
                    models.static_draw.resolved_count(),
                    world.as_ref().map_or(0, |g| g.smodel_count),
                    models.static_draw.meshes.len(),
                    models.static_draw.gaps
                ));
                let (smodel_lighting_samples, light_grid) = match world.as_ref().ok() {
                    Some(g) => light_static_models(
                        &stream,
                        g,
                        draw.primary_lights
                            .iter()
                            .find(|light| light.is_sun)
                            .map(|light| light.color),
                        &models.static_draw.placements,
                        collision.as_ref(),
                        &mut report,
                    ),
                    None => (Vec::new(), None),
                };
                let crate::PreparedMapModels {
                    static_draw:
                        crate::StaticModelDraw {
                            meshes: static_model_meshes,
                            placements: static_model_instances,
                            ..
                        },
                    scene_assets: map_xmodel_scene_assets,
                    script_instances: script_model_instances,
                    map_use_triggers,
                    flag_descriptors,
                    ..
                } = models;
                report.push(format!(
                    "objective triggers: {} ({} with brush hulls)",
                    map_use_triggers.len(),
                    map_use_triggers.iter().filter(|t| t.hulls.is_some()).count()
                ));
                let reflection_probe_images: Vec<_> = draw
                    .reflection_probes
                    .iter()
                    .map(|probe| {
                        let source = materials.images.get(probe.image?)?;
                        match crate::decode_reflection_probe_cubemap(source) {
                            Ok(image) => Some(expand_scaled_probe(image, source.format)),
                            Err(error) => {
                                report.push(format!("reflection probe gap: {error}"));
                                None
                            }
                        }
                    })
                    .collect();
                report.push(format!(
                    "reflection probes: {}/{} cubemaps decoded",
                    reflection_probe_images.iter().flatten().count(),
                    reflection_probe_images.len()
                ));
                let (min, max, world_bounds) = (draw.stats.min, draw.stats.max, draw.stats.bounds);
                LoadedWorld {
                    world: PreparedWorld {
                        policy,
                        min,
                        max,
                        world_bounds,
                        reflection_probe_images,
                        exp_fog: walk.exp_fog.take().map(prepare_waw_fog),
                        film_vision,
                        film_visions: std::mem::take(&mut walk.film_visions),
                        createart_name: walk.createart_name.take(),
                        draw: Some(draw),
                        intermission_view,
                        static_model_meshes,
                        static_model_instances,
                        map_xmodel_scene_assets,
                        script_model_instances,
                        map_use_triggers,
                        flag_descriptors,
                        smodel_lighting_samples,
                        light_grid,
                        ..Default::default()
                    },
                    materials,
                    collision,
                    spawns,
                    facts,
                    report,
                    ..Default::default()
                }
            }
            Err(e) => {
                let mut loaded = LoadedWorld {
                    world: PreparedWorld {
                        policy,
                        intermission_view,
                        ..Default::default()
                    },
                    collision,
                    spawns,
                    report,
                    ..Default::default()
                };
                loaded.push_gap(
                    PreparedCapability::PreparedWorld,
                    format!("IW3 world mesh: {e}"),
                    Some("assets::lane::iw3::load_world/world_mesh"),
                );
                loaded
            }
        }
    }

    /// COD4's common_mp as a weapon bundle for the Sandbox menu: weapon
    /// definitions, viewmodels, world guns, their animations and materials.
    fn load_common_mp(
        &self,
        path: &Path,
        image: &ZoneImage,
        progress: &LoadProgress,
        _decode_color_maps: bool,
        material_seed: crate::MaterialCatalog,
    ) -> CommonCensus {
        let mut report = Vec::new();
        let waw = image.game == ZoneGame::T4;
        let ns = if waw {
            crate::AssetNamespace::T4
        } else {
            crate::AssetNamespace::Iw3
        };
        let label = if waw { "waw weapons" } else { "cod4 weapons" };
        let header = match image.iw3_header() {
            Ok(header) => header,
            Err(error) => {
                report.push(format!("{label}: zone header: {error}"));
                return CommonCensus {
                    report,
                    ..Default::default()
                };
            }
        };
        let mut memory = asset_transport::Iw3ZoneMemory::for_header(&header);
        let mut stream = match memory.stream(&image.bytes) {
            Ok(stream) => stream,
            Err(error) => {
                report.push(format!("{label}: zone arenas: {error}"));
                return CommonCensus {
                    report,
                    ..Default::default()
                };
            }
        };
        let stage = progress.begin_scoped(
            StageId::CommonAssets,
            if waw { "WaW weapon bundle" } else { "COD4 weapon bundle" },
            None,
        );
        let mut walk = Iw3Walk {
            t4_content: waw,
            materials: material_seed,
            xanims: Some(crate::XAnimBuild::default()),
            common: Some(Iw3CommonCapture {
                fx: {
                    let mut fx = crate::FxCatalog::default();
                    fx.set_capture_ns(ns);
                    fx.set_capture_zone(crate::ZoneOwner::from_zone_path(path));
                    fx
                },
                fx_models: {
                    let mut models = crate::FxModelCatalog::default();
                    models.set_capture_ns(ns);
                    models.set_capture_zone(crate::ZoneOwner::from_zone_path(path));
                    models
                },
                ..Default::default()
            }),
            ..Default::default()
        };
        walk.materials
            .set_capture_zone(crate::ZoneOwner::from_zone_path(path));
        let walked = fastfile_iw3::load_zone(&mut stream, &mut walk);
        stage.finish_from(&walked);
        if let Err(error) = &walked {
            report.push(format!(
                "{label}: walk stopped after {} assets — {error}",
                walk.walked
            ));
        }
        walk.materials
            .iw3_settle_namespaces(&std::mem::take(&mut walk.captured_materials));
        // WaW-only shader variants route as the map's materials do.
        if waw {
            let retargeted = walk.materials.retarget_unrouted_techsets(waw_techset_fallbacks);
            let plain = waw_plain_wind_shaders(&mut walk.materials);
            report.push(format!(
                "{label}: {retargeted} materials take a simpler MW2 technique set, {plain} wind shaders drawn plain"
            ));
        }
        walk.materials.reroute_stub_materials();
        let images = progress.begin_scoped(
            StageId::Images,
            if waw { "WaW weapons" } else { "COD4 weapons" },
            None,
        );
        match crate::decode_material_color_maps(
            path,
            &mut walk.materials,
            &images,
            crate::session_load::load_pool(),
        ) {
            Ok(stats) => report.push(format!(
                "{label}: images {}/{} decoded, {} missing",
                stats.decoded, stats.requested, stats.missing
            )),
            Err(error) => report.push(format!("{label}: images: {error}")),
        }
        images.done();

        let mut common = walk.common.take().unwrap_or_default();
        let xanims = walk.xanims.take().unwrap_or_default();
        // HUD and kill icons name their images only once the walk has
        // loaded every image.
        common.weapons.resolve_reticle_images(&walk.materials);
        // COD4's icon materials are empty: their images are the IWDs'
        // `hud_*` files, named after the material or, for a few, otherwise.
        if !waw
            && let Ok(main) = asset_transport::game_main_for_zone(path)
            && let Ok(index) = asset_transport::IwdIndex::open(&main)
        {
            let left = common.weapons.fill_icon_images(|material| {
                let stem = material.strip_prefix("hud_icon_");
                // A few icon materials are named as their image already
                // (`hud_us_grenade`).
                std::iter::once(material.to_owned())
                    .chain(
                        [stem, stem.and_then(iw3_icon_image_stem)]
                            .into_iter()
                            .flatten()
                            .map(|stem| format!("hud_{stem}")),
                    )
                    .find(|image| index.image_candidates(image).is_some())
            });
            if !left.is_empty() {
                diag::info!(World, "{label}: icon materials without an IWD image: {left:?}");
            }
        }
        let unimaged = common.weapons.drop_unimaged_icons();
        report.push(format!("{label}: {unimaged} HUD/kill icons without an image"));
        let captured = common.weapons.len();
        let mut weapons = common.weapons.into_build();
        weapons.stamp_namespace(ns);
        weapons.resolve_sz_xanim_edges(&xanims);
        weapons.resolve_fpv_mesh_edges(&common.fpv);
        weapons.resolve_world_model_edges(&common.world_weapons);
        report.push(format!(
            "{label}: {captured} weapons ({} with a viewmodel), {} viewmodels, {} world guns, {} anims, {} materials",
            weapons.gun_xmodel_count(),
            common.fpv.len(),
            common.world_weapons.len(),
            xanims.len(),
            walk.materials.materials.len(),
        ));
        CommonCensus {
            weapons,
            fpv: common.fpv,
            world_weapons: common.world_weapons,
            xanims,
            material_population: walk.materials,
            fx: common.fx,
            fx_models: common.fx_models,
            report,
            ..Default::default()
        }
    }

    fn load_material_population(
        &self,
        path: &Path,
        _image: &ZoneImage,
        _progress: &LoadProgress,
        _material_seed: crate::MaterialCatalog,
    ) -> MaterialPopulation {
        MaterialPopulation {
            report: vec![format!(
                "{}: COD4 materials are not read yet",
                path.display()
            )],
            ..Default::default()
        }
    }
}

/// Static models stand where the GfxWorld's draw instances put them, each
/// drawing the mesh captured when its model loaded.
fn place_static_models(
    stream: &ZoneStream<'_>,
    world: Option<&asset_world::Iw3GfxWorld>,
    catalog: super::MapXModelCatalog,
    entity_text: Option<&str>,
) -> crate::PreparedMapModels {
    // Map script models (WaW's destructible trucks, barrels, radios) draw
    // in their pristine model; their clip is in the BSP already. WaW's
    // DestructibleDef isn't modelled, so the placement keeps its model.
    let scripts: Vec<_> = entity_text
        .map(asset_world::script_model_placements_from_entity_text)
        .unwrap_or_default()
        .into_iter()
        .map(|mut placement| {
            placement.destructible_def.clear();
            placement
        })
        .collect();
    let smodel_count = world.map_or(0, |g| g.smodel_count);
    let placements = world
        .and_then(|g| g.header.ptr(stream, 580 + 88))
        .map(|insts| asset_world::build_iw3_static_model_instances(stream, insts, smodel_count));
    let (placements, error) = match placements {
        Some(Ok(placements)) => (placements, None),
        _ => (
            Vec::new(),
            Some(crate::StaticModelDrawError::InstancesUnavailable { smodel_count }),
        ),
    };
    let objective_triggers = entity_text.map(objective_triggers).unwrap_or_default();
    let descriptors = entity_text
        .map(crate::parse_flag_descriptors)
        .unwrap_or_default();
    super::link_model_placements(
        placements,
        error,
        &scripts,
        Vec::new(),
        objective_triggers,
        descriptors,
        Vec::new(),
        catalog,
        smodel_count,
    )
}

/// Domination's flags are `flag_primary` radius triggers in COD4, WaW
/// and BO2 as in MW2. Only those are passed on: other triggers in these
/// lanes are brushes whose hulls aren't captured.
pub(super) fn dom_flag_triggers(entity_text: &str) -> Vec<crate::MapUseTrigger> {
    crate::parse_map_use_triggers(entity_text)
        .into_iter()
        .filter(|t| {
            t.classname == "trigger_radius"
                && matches!(t.targetname.as_str(), "flag_primary" | "flag_secondary")
        })
        .collect()
}

/// Objective triggers for COD4 and WaW maps: the Domination flags, plus
/// the two Search & Destroy `bombzone` brushes, which Demolition reuses as
/// MW2 does. Their hulls come from the clip map's brush models.
fn objective_triggers(entity_text: &str) -> Vec<crate::MapUseTrigger> {
    let mut triggers = dom_flag_triggers(entity_text);
    triggers.extend(
        crate::parse_map_use_triggers(entity_text)
            .into_iter()
            .filter(|t| t.targetname == "bombzone" && t.model.starts_with('*')),
    );
    triggers
}

/// COD4's light grid is MW2's: the props are lit from it, each from the
/// middle of its bounds (COD4 keeps no separate lighting origin).
fn light_static_models(
    stream: &ZoneStream<'_>,
    g: &asset_world::Iw3GfxWorld,
    sun_color: Option<[f32; 3]>,
    placements: &[Option<crate::StaticModelPlacement>],
    clip: Option<&crate::ClipCollision>,
    report: &mut Vec<String>,
) -> (
    Vec<crate::SmodelLightingSample>,
    Option<crate::model_lighting::OwnedLightGrid>,
) {
    use crate::model_lighting::{
        LightGridColorEncoding, OwnedLightGrid, build_smodel_lighting_samples_with_sight,
    };
    let h = &g.header;
    let grid = |off: usize| h.u32(272 + off).unwrap_or(0) as usize;
    let half = |off: usize| h.u16(272 + off).unwrap_or(0);
    let mins = [half(8), half(10), half(12)];
    let maxs = [half(14), half(16), half(18)];
    let (row_axis, col_axis) = (grid(20), grid(24));
    let table = |off: usize, len: usize| -> Option<Vec<u8>> {
        Some(
            stream
                .slice_at(h.ptr(stream, 272 + off)?, 0, len)
                .ok()?
                .to_vec(),
        )
    };
    let owned = (row_axis <= 2 && col_axis <= 2)
        .then(|| {
            let rows = usize::from(maxs[row_axis].saturating_sub(mins[row_axis])) + 1;
            let color_count = grid(48);
            Some(OwnedLightGrid {
                volume: None,
                mins,
                maxs,
                row_axis,
                col_axis,
                color_count: color_count as u32,
                has_light_regions: h.u8(272).unwrap_or(0) != 0,
                sun_primary_light_index: grid(4) as u32,
                row_data_start: table(28, rows * 2)?,
                raw_row_data: table(36, grid(32))?,
                entries: table(44, grid(40) * 4)?,
                colors: table(52, color_count * 168)?,
                color_encoding: LightGridColorEncoding::Rgb8,
            })
        })
        .flatten();
    // JMOD_SKIP_SMODEL_LIGHT: leave the props unlit (diagnostics).
    let owned = owned.filter(|_| std::env::var_os("JMOD_SKIP_SMODEL_LIGHT").is_none());
    let Some(owned) = owned else {
        report.push("smodel lighting: none (no light grid tables)".into());
        return (Vec::new(), None);
    };
    let mut origins = Vec::new();
    if let Some(insts) = h.ptr(stream, 580 + 76) {
        for (i, placed) in placements.iter().enumerate().take(g.smodel_count) {
            if placed.is_none() {
                continue;
            }
            let inst = insts.at(i * 28);
            let f = |off| stream.f32_at(inst, off).unwrap_or(0.0);
            origins.push((
                i,
                [
                    (f(0) + f(12)) * 0.5,
                    (f(4) + f(16)) * 0.5,
                    (f(8) + f(20)) * 0.5,
                ],
            ));
        }
    }
    let clear = |start: [f32; 3], end: [f32; 3]| {
        clip.is_none_or(|clip| {
            clip.box_sight_clear(start, end, lighting_iw4::LIGHT_GRID_SIGHT_CONTENT_MASK)
        })
    };
    let (mut tiles, census) =
        build_smodel_lighting_samples_with_sight(&owned.view(), &origins, Some(&clear));
    // MW2's ambient-only model shader (foliage, bushes) lights a prop from
    // one ambient color, which MW2 bakes per prop with the sun in it. COD4
    // and WaW bake none, and the light grid holds only indirect light, so
    // foliage drew black. Add the sun as the lit shaders would: visibility
    // (the tile's alpha) times half the sun (the mean N.L of leaves facing
    // every way), then re-encode as the packed ambient.
    if let Some(sun) = sun_color {
        for tile in &mut tiles {
            let ambient = lighting_iw4::light_probe_ambient_from_packed(tile.packed_lighting);
            let visible = f32::from(tile.tile_rgba[3]) / 255.0;
            for c in 0..3 {
                let linear = ambient[c] + visible * 0.5 * sun[c];
                tile.packed_lighting[c] = (linear.max(0.0).sqrt() * 127.5).round().min(255.0) as u8;
            }
        }
    }
    report.push(format!(
        "smodel lighting: lit={} / candidates={}",
        census.lit, census.candidates
    ));
    (tiles, Some(owned))
}

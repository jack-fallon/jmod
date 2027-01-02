//! What burns, glows and splashes in Black Ops 2's Zombies. Its effects are
//! laid out as Black Ops' are; the pictures go on MW2's own particle
//! materials, matched by how they blend.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use asset_core::{AssetEdge, AssetNamespace, AssetRef, ZoneOwner};
use asset_game::{AuthoredRef, OwnedFxElemDef, OwnedFxVisual};
use asset_material::TS_COLOR_MAP;
use fastfile_t6::{AssetType, LoadedAsset, Ptr, ZoneLoad};

use super::{
    COLOR_SAMPLERS, FX_EFFECT_DEF_ELEMS, FX_ELEM_CHILDREN, FX_ELEM_DEF, FX_ELEM_LAST_SPRITE,
    FX_ELEM_RUNNER, FX_ELEM_TYPE, FX_ELEM_VEL_SAMPLE, FX_ELEM_VEL_SAMPLES, FX_ELEM_VIS_SAMPLE,
    FX_ELEM_VIS_SAMPLES, FX_ELEM_VISUALS, decode_ptr, header_str, header_u32, read_texture_among,
};

/// The effects a match of Zombies plays, by how their names begin.
const WANTED: [&str; 7] = [
    "misc/fx_zombie",
    "maps/zombie",
    "weapon/zmb_staff",
    "weapon/jet_gun/",
    "weapon/lightning_hands/",
    "weapon/emp/fx_emp_explosion",
    "weapon/quantum_bomb/fx_player_position",
];
const FX_LOOPING_LIFE: usize = 20;
pub(super) const FX_COUNTS: usize = 8;
/// A trail's points, which nothing here draws.
const TRAIL: u8 = 5;
/// A tail; those of an eye would hang behind the head.
const TAIL: u8 = 4;
const LIGHTS: [u8; 2] = [8, 9];
const PLAIN: [&str; 7] = [
    "effect_add_nofog",
    "effect_blend",
    "effect_replace_lin",
    "effect_screen",
    "effect_zfeather_add_nofog",
    "effect_zfeather_blend",
    "effect_zfeather_screen",
];
/// The bits of a draw state that say how it blends.
const BLEND: u32 = 0x0fff;
const WRITES_COLOUR: u32 = 0x0800_0000;

enum Shown {
    Material(String),
    Runner(String),
    Light,
}

struct Look {
    image: String,
    picture: Arc<crate::Picture>,
    blend: u32,
}

#[derive(Default)]
pub struct Bo2Effects {
    effects: Vec<(String, i32, Vec<(usize, OwnedFxElemDef, Vec<Shown>)>)>,
    looks: BTreeMap<String, Look>,
    guns: Vec<asset_game::T6GunEffects>,
}

fn blend_of(zone: &ZoneLoad, material: &LoadedAsset) -> Option<u32> {
    let count = u32::from(*material.header.get(86)?);
    let table = decode_ptr(header_u32(&material.header, 104)?)?;
    (0..count)
        .filter_map(|i| header_u32(zone.blocks.bytes(table.at(i * 20), 4).ok()?, 0))
        .find(|word| word & WRITES_COLOUR != 0)
        .map(|word| word & BLEND)
}

/// A cloud of rain or snow as single drops: this many at a time, near by.
fn scatter(raw: &mut [u8], drop: &Drops) {
    raw[FX_ELEM_TYPE] = drop.kind;
    let mut put = |at: usize, word: [u8; 4]| raw[at..at + 4].copy_from_slice(&word);
    let (count, life) = (drop.count, drop.life_ms);
    for (at, value) in [
        (4, count),
        (8, count / 2),
        (0x28, 0),
        (0x2c, 120),
        (0x30, life),
        (0x34, life / 3),
    ] {
        put(at, i32::to_le_bytes(value));
    }
    let [low, high] = drop.above;
    let spread = [
        drop.upwind - AROUND,
        AROUND * 2.0,
        -AROUND,
        AROUND * 2.0,
        low,
        high - low,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    for (i, value) in spread.into_iter().enumerate() {
        put(0x38 + i * 4, f32::to_le_bytes(value));
    }
}

struct Drops {
    kind: u8,
    count: i32,
    life_ms: i32,
    above: [f32; 2],
    /// How far the wind takes them, half way down.
    upwind: f32,
    /// How wide and long, of what the cloud's are.
    size: [f32; 2],
}

const AROUND: f32 = 650.0;
const RAIN: Drops = Drops {
    kind: TAIL,
    count: 26,
    life_ms: 700,
    above: [200.0, 700.0],
    upwind: 200.0,
    size: [0.3, 0.8],
};
const SNOW: Drops = Drops {
    kind: 0,
    count: 60,
    life_ms: 2_400,
    above: [-20.0, 340.0],
    upwind: 40.0,
    size: [0.3; 2],
};
const CLOUD: u8 = 6;

fn elem(
    zone: &ZoneLoad,
    fx: &LoadedAsset,
    name: &str,
    at: Ptr,
) -> Option<(OwnedFxElemDef, Vec<Shown>)> {
    let mut raw = zone.blocks.bytes(at, FX_ELEM_DEF as usize).ok()?.to_vec();
    let drops = (raw[FX_ELEM_TYPE] == CLOUD && name.contains("_weather_"))
        .then_some(if name.ends_with("snow") { &SNOW } else { &RAIN });
    if let Some(drops) = drops {
        scatter(&mut raw, drops);
    }
    let raw = raw.as_slice();
    let kind = raw[FX_ELEM_TYPE];
    let light = LIGHTS.contains(&kind);
    if kind == TRAIL || kind > FX_ELEM_LAST_SPRITE && kind != FX_ELEM_RUNNER && !light {
        return None;
    }
    let table = |field: usize, stride: usize, count: u8| {
        decode_ptr(header_u32(raw, field)?)
            .and_then(|p| zone.blocks.bytes(p, stride * (usize::from(count) + 1)).ok())
            .map(<[u8]>::to_vec)
    };
    let text = |slot: Ptr| {
        let name = zone.blocks.ptr_at(slot).ok().flatten()?;
        let name = std::str::from_utf8(zone.blocks.cstr(name).ok()?).ok()?;
        Some(name.trim_start_matches(',').to_owned()).filter(|name| !name.is_empty())
    };
    let mut velocity = table(
        FX_ELEM_VEL_SAMPLES,
        FX_ELEM_VEL_SAMPLE,
        raw[FX_ELEM_TYPE + 2],
    )
    .unwrap_or_default();
    // One that hardly moves is a jet, and reaches ahead of where it is.
    let barely = |v: &[u8]| f32::from_le_bytes([v[0], v[1], v[2], v[3]]).abs() < 0.002;
    if kind == TAIL && velocity.chunks_exact(4).all(barely) {
        for v in velocity.chunks_exact_mut(4) {
            v[3] ^= 0x80;
        }
    }
    let mut looks = table(
        FX_ELEM_VIS_SAMPLES,
        FX_ELEM_VIS_SAMPLE,
        raw[FX_ELEM_TYPE + 3],
    )
    .unwrap_or_default();
    if let Some(drops) = drops {
        // Half a sample is its colours and turning, then how wide and long.
        for sample in looks.chunks_exact_mut(FX_ELEM_VIS_SAMPLE / 2) {
            for (size, share) in sample[12..20].chunks_exact_mut(4).zip(drops.size) {
                let was = f32::from_le_bytes([size[0], size[1], size[2], size[3]]);
                size.copy_from_slice(&(was * share).to_le_bytes());
            }
        }
    }
    // Red comes first here, blue in the others' files.
    for colour in looks.chunks_exact_mut(FX_ELEM_VIS_SAMPLE / 2) {
        colour.swap(0, 2);
    }
    let children = FX_ELEM_CHILDREN.map(|field| text(at.at(field as u32)));
    if light {
        return Some((
            asset_game::t6_fx_elem(raw, velocity, looks, children)?,
            vec![Shown::Light],
        ));
    }
    let many = u32::from(raw[FX_ELEM_TYPE + 1]);
    let first = at.at(FX_ELEM_VISUALS);
    let first = if many > 1 {
        zone.blocks.ptr_at(first).ok().flatten()?
    } else {
        first
    };
    let shown = (0..many)
        .map(|i| {
            let slot = first.at(i * 4);
            if kind == FX_ELEM_RUNNER {
                return text(slot).map(Shown::Runner);
            }
            let material = zone
                .asset_in(fx, slot)
                .filter(|m| m.ty == AssetType::Material)?;
            Some(Shown::Material(
                header_str(zone, &material.header, 0)?
                    .trim_start_matches(',')
                    .to_owned(),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    // Puffs of smoke that add up would end as a white wall. By eye.
    let adds =
        |s: &Shown| matches!(s, Shown::Material(m) if m.contains("_smk_") && m.ends_with("_add"));
    if !shown.is_empty() && shown.iter().all(adds) {
        for colour in looks.chunks_exact_mut(FX_ELEM_VIS_SAMPLE / 2) {
            colour[3] = (u16::from(colour[3]) * 2 / 5) as u8;
        }
    }
    Some((
        asset_game::t6_fx_elem(raw, velocity, looks, children)?,
        shown,
    ))
}

impl Bo2Effects {
    pub(super) fn capture(zones: &[&ZoneLoad], ipaks: &[asset_transport::IPak]) -> Self {
        let mut out = Self::default();
        let mut pictures: HashMap<String, Arc<crate::Picture>> = HashMap::new();
        for &zone in zones {
            let guns = zone.assets.iter().filter(|a| a.ty == AssetType::Weapon);
            let guns = guns.filter_map(|a| fastfile_t6::weapon::WeaponView::new(zone, a));
            out.guns
                .extend(guns.filter_map(asset_game::T6GunEffects::of));
        }
        for &zone in zones {
            for fx in zone.assets.iter().filter(|a| a.ty == AssetType::Fx) {
                let Some(name) = header_str(zone, &fx.header, 0) else {
                    continue;
                };
                if !(WANTED.iter().any(|start| name.starts_with(start))
                    || out.guns.iter().any(|gun| gun.names(name)))
                    || out.effects.iter().any(|(n, ..)| n == name)
                {
                    continue;
                }
                let Some(first) = header_u32(&fx.header, FX_EFFECT_DEF_ELEMS).and_then(decode_ptr)
                else {
                    continue;
                };
                let mut elems = Vec::new();
                let mut index = 0;
                for group in 0..3 {
                    let at = FX_COUNTS + group * 2;
                    for _ in 0..u16::from_le_bytes([fx.header[at], fx.header[at + 1]]) {
                        let at = first.at(index * FX_ELEM_DEF);
                        let streak = name.contains("zombie_eye")
                            && zone
                                .blocks
                                .bytes(at, FX_ELEM_DEF as usize)
                                .is_ok_and(|raw| raw[FX_ELEM_TYPE] == TAIL);
                        if let Some((elem, shown)) = elem(zone, fx, name, at).filter(|_| !streak) {
                            elems.push((group, elem, shown));
                        }
                        index += 1;
                    }
                }
                let lasts = header_u32(&fx.header, FX_LOOPING_LIFE).unwrap_or(0) as i32;
                out.effects.push((name.to_owned(), lasts, elems));
            }
        }
        let wanted: std::collections::BTreeSet<&str> = out
            .effects
            .iter()
            .flat_map(|(.., elems)| elems)
            .flat_map(|(.., shown)| shown)
            .filter_map(|shown| match shown {
                Shown::Material(name) => Some(name.as_str()),
                Shown::Runner(_) | Shown::Light => None,
            })
            .collect();
        for &zone in zones {
            for material in zone.assets.iter().filter(|a| a.ty == AssetType::Material) {
                let Some(name) = header_str(zone, &material.header, 0) else {
                    continue;
                };
                if !wanted.contains(name) || out.looks.contains_key(name) {
                    continue;
                }
                let (Some(blend), Ok(Some(texels))) = (
                    blend_of(zone, material),
                    read_texture_among(zone, zones, material, ipaks, &COLOR_SAMPLERS),
                ) else {
                    continue;
                };
                // Says how far to bend what is behind it, not what to show.
                if texels.name.contains("distortion") {
                    continue;
                }
                let picture = match pictures.get(&texels.name) {
                    Some(picture) => picture.clone(),
                    None => {
                        let Ok(picture) =
                            asset_material::decode_iwi_texture_native(&texels.iwi, 0, false)
                        else {
                            continue;
                        };
                        let picture: Arc<crate::Picture> = Arc::new(picture.into());
                        pictures.insert(texels.name.clone(), picture.clone());
                        picture
                    }
                };
                out.looks.insert(
                    name.to_owned(),
                    Look {
                        image: texels.name,
                        picture,
                        blend,
                    },
                );
            }
        }
        out
    }

    /// Puts them among the match's effects.
    pub(crate) fn install(self, match_: &mut crate::PreparedMatch) {
        if self.effects.is_empty() {
            return;
        }
        let zone = ZoneOwner::intern("bo2_effects");
        let materials = Arc::make_mut(&mut match_.materials.population);
        let first = materials.materials.len();
        let templates: std::collections::BTreeSet<usize> = match_
            .fx
            .effects()
            .flat_map(|effect| &effect.elems)
            .filter(|elem| elem.view.elem_type <= 1)
            .flat_map(|elem| &elem.visuals)
            .filter_map(OwnedFxVisual::bound_index)
            .collect();
        let templates: Vec<(usize, u32)> = templates
            .into_iter()
            .filter_map(|i| {
                let material = materials.materials.get(i)?;
                let pictures = material
                    .textures
                    .iter()
                    .filter(|t| t.semantic == TS_COLOR_MAP && t.image.is_some());
                let entries = material.state_bits_entry.as_ref()?;
                let state = [9, 5, 4]
                    .into_iter()
                    .filter_map(|slot| material.state_bits.get(usize::from(entries[slot])))
                    .find(|words| words[0] & WRITES_COLOUR != 0)?;
                // The plainest there are: not a cloud's, nor what fades by angle.
                let plain = PLAIN.contains(&material.technique_set.as_str());
                (plain
                    && material.namespace == AssetNamespace::Iw4
                    && material.camera_region == asset_iw4::CAMERA_REGION_EMISSIVE
                    && pictures.count() == 1)
                    .then_some((i, state[0] & BLEND))
            })
            .collect();
        let mut images: HashMap<String, usize> = HashMap::new();
        let mut made: HashMap<&str, usize> = HashMap::new();
        let mut unmatched = Vec::new();
        for (name, look) in &self.looks {
            let simplest = |i: usize| {
                (
                    materials.materials[i].textures.len(),
                    materials.materials[i].constants.len(),
                    i,
                )
            };
            let Some(template) = templates
                .iter()
                .filter(|(_, blend)| *blend == look.blend)
                .map(|(i, _)| *i)
                .min_by_key(|i| simplest(*i))
            else {
                unmatched.push(format!("{name} ({:#x})", look.blend));
                continue;
            };
            let image = match images.get(&look.image) {
                Some(image) => *image,
                None => {
                    let image = materials.images.len();
                    materials.images.push(asset_material::AuthoredImage {
                        namespace: AssetNamespace::T6,
                        name: AssetRef::Real(format!("bo2_effects/{}", look.image)),
                        map_type: 3,
                        semantic: TS_COLOR_MAP,
                        category: 0,
                        use_srgb_reads: false,
                        width: look.picture.width() as u16,
                        height: look.picture.height() as u16,
                        depth: 1,
                        level_count: look.picture.descriptor().mip_level_count as u8,
                        format: 0,
                        payload: Arc::new(Vec::new()),
                        decoded: Some(look.picture.clone()),
                        common_owned: false,
                        decoded_variant: None,
                        decoded_by: None,
                        pending_decode: None,
                    });
                    images.insert(look.image.clone(), image);
                    image
                }
            };
            let mut material = materials.materials[template].clone();
            material.name = AssetRef::Real(format!("bo2_effects/{name}"));
            material.zone = zone;
            for texture in &mut material.textures {
                if texture.semantic == TS_COLOR_MAP {
                    texture.image = Some(image);
                }
            }
            made.insert(name, materials.materials.len());
            materials.materials.push(material);
        }
        match_
            .materials
            .map_ids
            .extend((first..materials.materials.len()).map(Some));
        match_.fx.set_capture_zone(zone);
        let effects = self.effects.len();
        for (name, lasts, parts) in self.effects {
            let mut counts = [0; 3];
            let mut elems = Vec::new();
            for (group, mut elem, shown) in parts {
                let visuals = shown
                    .into_iter()
                    .map(|shown| {
                        Some(match shown {
                            Shown::Material(name) => {
                                let index = *made.get(name.as_str())?;
                                let material = &materials.materials[index];
                                OwnedFxVisual::Material {
                                    material: AssetEdge::bind_order(index, zone),
                                    hint: Some(material.name.as_str().to_owned()),
                                    material_namespace: material.namespace,
                                    authored: AuthoredRef {
                                        slot: true,
                                        alias: false,
                                    },
                                }
                            }
                            Shown::Light => OwnedFxVisual::None,
                            Shown::Runner(name) => OwnedFxVisual::Runner {
                                edge: AssetEdge::unresolved_presence(true, false),
                                hint: Some(name),
                            },
                        })
                    })
                    .collect::<Option<Vec<_>>>();
                if let Some(visuals) = visuals.filter(|v| !v.is_empty()) {
                    elem.visuals = visuals;
                    elems.push(elem);
                    counts[group] += 1;
                }
            }
            if !elems.is_empty() {
                match_
                    .fx
                    .insert_owned(asset_game::t6_fx_effect(name, lasts, counts, elems));
            }
        }
        match_.fx.resolve_nested_edges();
        let own = Arc::make_mut(&mut match_.weapons).wear_t6_effects(&match_.fx, &self.guns);
        match_.report.push(format!(
            "BO2 zombies effects: {effects} read, {} of {} pictures' materials made; {own} guns with their own; no match for {unmatched:?}",
            made.len(),
            self.looks.len()
        ));
    }
}

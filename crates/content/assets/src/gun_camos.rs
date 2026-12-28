//! The camo versions of other games' gun materials.

/// Pairs a game's gun materials with their camo versions in `materials`.
pub(crate) fn name_camos(
    namespace: crate::AssetNamespace,
    weapons: &mut crate::WeaponBuild,
    fpv: &asset_model::FpvMeshBuild,
    materials: &crate::MaterialCatalog,
) -> String {
    let names: std::collections::HashSet<&str> = materials
        .materials
        .iter()
        .filter(|material| material.namespace == crate::camo_material_namespace(namespace))
        .map(|material| material.name.as_str())
        .collect();
    let (pairs, guns) = weapons.add_named_camos(namespace, &names, |model| {
        // BO2's models are kept with MW2's.
        fpv.get(namespace, model)
            .or_else(|| fpv.get(namespace.content(), model))
            .into_iter()
            .flat_map(|entry| entry.material_keys.iter().flatten())
            .map(|key| key.name.clone())
            .collect()
    });
    format!(
        "{} camos: {pairs} materials, {guns} guns and configurations",
        namespace.as_str()
    )
}

/// BO1's patterns are images no material names, so a load leaves them out.
/// Called before BO1's images are listed: one more material that names them.
pub(crate) fn want_bo1_camo_images(materials: &mut crate::MaterialCatalog) {
    use asset_core::{AssetNamespace, AssetRef};
    const COLOR_MAP: u32 = 0xa0ab_1041;
    const CAMO_MAP: u32 = 0xbdba_9390;
    let t5 = AssetNamespace::T5;
    let gun = materials.materials.iter().find(|material| {
        material.namespace == t5 && material.textures.iter().any(|t| t.name_hash == CAMO_MAP)
    });
    let Some(mut list) = gun.cloned() else {
        return;
    };
    let Some(slot) = list
        .textures
        .iter()
        .find(|t| t.name_hash == COLOR_MAP)
        .cloned()
    else {
        return;
    };
    let mut images: Vec<usize> = crate::camos_of(t5)
        .iter()
        .filter_map(|camo| crate::bo1_camo_images(camo.key))
        .flat_map(|(pattern, solid)| [pattern, solid])
        .filter_map(|name| materials.image_index_by_key(t5, name))
        .collect();
    images.sort_unstable();
    images.dedup();
    list.name = AssetRef::Real("jmod_bo1_camo_patterns".to_owned());
    list.textures = images
        .into_iter()
        .map(|image| {
            let mut texture = slot.clone();
            texture.image = Some(image);
            texture
        })
        .collect();
    materials.materials.push(list);
}

/// BO1 lays a camo over a gun through the camo slot of the gun's material:
/// the pattern goes where the colour map's alpha says. Each gun material gets
/// one copy per camo with that camo's image in the slot.
pub(crate) fn copy_bo1_camos(materials: &mut crate::MaterialCatalog) -> String {
    use asset_core::{AssetNamespace, AssetRef};
    const COLOR_MAP: u32 = 0xa0ab_1041;
    const SPECULAR_MAP: u32 = 0x34ec_ccb3;
    const CAMO_MAP: u32 = 0xbdba_9390;
    let t5 = AssetNamespace::T5;
    let image = |name: &str| materials.image_index_by_key(t5, name);
    let looks: Vec<(&crate::Camo, usize, usize)> = crate::camos_of(t5)
        .iter()
        .filter_map(|camo| {
            let (pattern, solid) = crate::bo1_camo_images(camo.key)?;
            let pattern = image(pattern)?;
            Some((camo, pattern, image(solid).unwrap_or(pattern)))
        })
        .collect();
    let gold = crate::camo_by_key(t5, "gold")
        // Its colour map is near black: the gold is in its shine map.
        .zip(image("camo_gold_spec"))
        .zip(image("camo_gold_spec"));
    let mut copies = Vec::new();
    let mut guns = 0;
    for source in &materials.materials {
        let name = source.name.as_str();
        if source.namespace != t5 || name.contains("_pap") {
            continue;
        }
        let Some(slot) = source.textures.iter().find(|t| t.name_hash == CAMO_MAP) else {
            continue;
        };
        guns += 1;
        // Parts whose own slot is switched off take the plain colour.
        let plain_part = slot
            .image
            .is_some_and(|image| materials.images[image].name.as_str().contains("camo_off"));
        let mut copy = |camo: &crate::Camo, changes: &[(u32, usize)]| {
            let Some(name) = crate::camo_material(t5, name, camo) else {
                return;
            };
            let mut worn = source.clone();
            worn.name = AssetRef::Real(name);
            for texture in &mut worn.textures {
                if let Some((_, image)) =
                    changes.iter().find(|(hash, _)| *hash == texture.name_hash)
                {
                    texture.image = Some(*image);
                }
            }
            copies.push(worn);
        };
        for (camo, pattern, solid) in &looks {
            copy(
                camo,
                &[(CAMO_MAP, if plain_part { *solid } else { *pattern })],
            );
        }
        if let Some(((camo, colour), shine)) = gold {
            copy(camo, &[(COLOR_MAP, colour), (SPECULAR_MAP, shine)]);
        }
    }
    let made = copies.len();
    materials.materials.extend(copies);
    format!(
        "BO1 camos: {} of {} loaded, {made} copies of {guns} gun materials",
        looks.len() + usize::from(gold.is_some()),
        crate::camos_of(t5).len()
    )
}

/// BO2's guns wear a pattern through the same slot, at a scale of their own,
/// or give way to whole materials (gold, diamond) that take the gun's bump
/// and shine maps. `bound` holds each captured material's row, by its name
/// and whether a first-person model wears it.
pub(crate) fn copy_bo2_camos(
    materials: &mut crate::MaterialCatalog,
    camos: &crate::lane::t6::T6Camos,
    techsets: &std::collections::BTreeMap<String, asset_material::t6_techset::T6TechniqueSet>,
    bound: &std::collections::HashMap<(String, bool), usize>,
    report: &mut Vec<String>,
) -> String {
    use asset_core::{AssetNamespace, AssetRef};
    use asset_material::t6_techset::{
        T6_CAMO_MATERIAL_HASHES, T6_CAMO_PATTERN_HASH, T6Draw, T6Texture,
    };
    use std::collections::HashMap;
    const NORMAL_MAP: u32 = 0x59d3_0d0f;
    const SPECULAR_MAP: u32 = 0x34ec_ccb3;
    const CAMO_MAP: u32 = 0xbdba_9390;
    // The slots of a whole material that the gun's own maps go into, and
    // the flags that ask for them.
    const GUN_NORMAL_SLOT: u32 = 0x3bc8_50ed;
    const GUN_SPECULAR_SLOT: u32 = 0x0bdd_f991;
    const TAKES_NORMAL: u16 = 2;
    const TAKES_SPECULAR: u16 = 4;
    // jmod reads every game's reflection maps as plain colour, without the
    // brightness BO2 packs beside it. Gold is nearly all reflection and came
    // out almost black.
    const REFLECTION_GAIN: f32 = 2.0;
    // Diamond mirrors sharply, and burnt out at more.
    const SPARKLE_GAIN: f32 = 1.2;
    let t6 = AssetNamespace::T6;
    let mut guns: Vec<(&String, &String, usize)> = camos
        .asset_of
        .iter()
        .filter_map(|(material, camo)| {
            let row = [true, false]
                .iter()
                .find_map(|view| bound.get(&(material.clone(), *view)))?;
            (materials.materials[*row].namespace == t6).then_some((material, camo, *row))
        })
        .collect();
    guns.sort_unstable();
    // A see-through part does not write depth, and a camo made from one showed
    // the hands through the gun.
    let solid = |row: usize| {
        materials.materials[row]
            .state_bits
            .first()
            .is_some_and(|bits| bits[1] & crate::GFXS1_DEPTHWRITE != 0)
    };
    let Some(&(_, _, donor)) = guns.iter().find(|gun| solid(gun.2)).or(guns.first()) else {
        return "BO2 camos: no guns".into();
    };
    // One material that names every pattern links their images.
    let patterns: Vec<T6Texture> = camos
        .images
        .iter()
        .zip(1..)
        .map(|((image, texels), name_hash)| T6Texture {
            name_hash,
            sampler_state: 0x12,
            semantic: asset_material::TS_2D,
            image: image.clone(),
            texels: texels.clone(),
        })
        .collect();
    let any_set = techsets.values().next();
    let images: HashMap<&str, usize> = any_set
        .and_then(|set| {
            let name = "jmod_bo2_camo_patterns";
            materials.t6_material(donor, name, set, &patterns, Vec::new(), None, T6Draw::Lit)
        })
        .map(|row| {
            let textures = &materials.materials[row].textures;
            let at = |hash: u32| textures.iter().find(|t| t.name_hash == hash)?.image;
            patterns
                .iter()
                .filter_map(|texture| {
                    let (name, _) = camos.images.get_key_value(&texture.image)?;
                    Some((name.as_str(), at(texture.name_hash)?))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut whole: HashMap<&str, asset_material::AuthoredMaterial> = HashMap::new();
    for (name, native) in &camos.materials {
        let Some(set) = techsets.get(&native.technique_set) else {
            continue;
        };
        materials.link_t6_technique_set(set, T6Draw::Lit, report);
        let gain = if native.technique_set.contains("sparkles") {
            SPARKLE_GAIN
        } else {
            REFLECTION_GAIN
        };
        let mut constants = native.constants.clone();
        for constant in &mut constants {
            if constant.name.starts_with(b"ReflectionAm") {
                constant.literal[0] *= gain;
            }
        }
        if let Some(row) = materials.t6_material(
            donor,
            name,
            set,
            &native.textures,
            constants,
            native.lit_state,
            T6Draw::Lit,
        ) {
            whole.insert(name, materials.materials[row].clone());
        }
    }
    let mut copies = Vec::new();
    for (name, camo_asset, row) in &guns {
        let Some(gun) = camos.assets.get(*camo_asset) else {
            continue;
        };
        let source = &materials.materials[*row];
        let map = |hash: u32| source.textures.iter().find(|t| t.name_hash == hash)?.image;
        let solid_part =
            map(CAMO_MAP).map(|slot| materials.images[slot].name.as_str().contains("solid"));
        for camo in crate::camos_of(t6) {
            let worn = match crate::bo2_camo(camo.number) {
                Some(crate::Bo2Camo::Pattern(index)) => (|| {
                    let pattern = gun.patterns.get(index)?.as_ref()?;
                    let image = if solid_part? {
                        &pattern.solid
                    } else {
                        &pattern.pattern
                    };
                    let image = *images.get(image.as_str())?;
                    let mut worn = source.clone();
                    for texture in &mut worn.textures {
                        if texture.name_hash == CAMO_MAP {
                            texture.image = Some(image);
                        }
                    }
                    let [x, y] = pattern.offset;
                    for constant in &mut worn.constants {
                        if constant.name_hash == T6_CAMO_PATTERN_HASH {
                            constant.literal = [x, y, pattern.scale, 1.0];
                        }
                    }
                    Some(worn)
                })(),
                Some(crate::Bo2Camo::Material(index)) => (|| {
                    let swap = gun.swaps.get(index)?.get(*name)?;
                    let mut worn = whole.get(swap.worn.as_str())?.clone();
                    for texture in &mut worn.textures {
                        let own = match texture.name_hash {
                            GUN_NORMAL_SLOT if swap.replace & TAKES_NORMAL != 0 => map(NORMAL_MAP),
                            GUN_SPECULAR_SLOT if swap.replace & TAKES_SPECULAR != 0 => {
                                map(SPECULAR_MAP)
                            }
                            _ => None,
                        };
                        texture.image = own.or(texture.image);
                    }
                    for (hash, values) in T6_CAMO_MATERIAL_HASHES
                        .iter()
                        .zip(swap.constants.chunks_exact(4))
                    {
                        for constant in &mut worn.constants {
                            if constant.name_hash == *hash {
                                constant.literal.copy_from_slice(values);
                            }
                        }
                    }
                    Some(worn)
                })(),
                None => None,
            };
            if let Some(mut worn) = worn
                && let Some(name) = crate::camo_material(t6, name, camo)
            {
                worn.name = AssetRef::Real(name);
                copies.push(worn);
            }
        }
    }
    let made = copies.len();
    materials.materials.extend(copies);
    format!(
        "BO2 camos: {} patterns, {} whole materials, {made} copies of {} gun materials",
        images.len(),
        whole.len(),
        guns.len()
    )
}

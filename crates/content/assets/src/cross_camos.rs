//! Any game's camo on any game's gun.
//!
//! Every game lays a camo over a gun the same way: a small tiled picture goes
//! into a texture slot of the gun's material, and the alpha of the gun's own
//! colour map says how strongly it shows. So another game's picture works in
//! the same slot. A gun that has no such slot (WaW's, MW2's pistols) gets the
//! technique set of one that has.
//!
//! There are too many guns and camos for a material of each pair. Instead
//! each gun material gets [`CAMO_SLOTS`](crate::CAMO_SLOTS) spare copies, and
//! slot `n`'s copies all show one shared picture. The renderer changes that
//! picture to the camo someone wears (`camo_slots.rs`). Camos that are more
//! than a picture (gold, diamond) are few, and get their copies here.

use crate::{AssetNamespace, AssetRef, AuthoredImage, AuthoredMaterial, MaterialCatalog};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Names every camo's picture: the renderer looks here for what a slot shows.
/// Its textures' name hashes are camo numbers.
pub const PICTURES: &str = "jmod_camo_pictures";
/// Names each slot's picture (hash `2n`) and its flat colour (`2n + 1`).
pub const SLOTS: &str = "jmod_camo_slots";
/// Starts the name of a list of grey undercoats: the gun colour map at hash
/// `2n`, and at `2n + 1` where the renderer puts its grey copy
/// ([`grey_undercoat`](crate::grey_undercoat)).
///
/// A gun not painted for camos, and every CoD4 gun, takes a pattern at full
/// strength, where the shader turns dark patterns bright over dark metal.
pub const UNDERCOATS: &str = "jmod_camo_undercoats";

const COLOR_MAP: u32 = 0xa0ab_1041;
const SPECULAR_MAP: u32 = 0x34ec_ccb3;
const NORMAL_MAP: u32 = 0x59d3_0d0f;
/// Where MW2, CoD4, MW3 and CoD Online put a camo.
const DETAIL_MAP: u32 = 0xeb52_9b4d;
/// Where BO1 and BO2 do.
const CAMO_MAP: u32 = 0xbdba_9390;
/// A whole BO2 material's slots for the gun's own bumps and shine.
const GUN_NORMAL: u32 = 0x3bc8_50ed;
const GUN_SPECULAR: u32 = 0x0bdd_f991;
/// How often a picture repeats over a gun that never had a camo.
const DEFAULT_TILES: [f32; 4] = [3.0, 3.0, 0.0, 0.0];

/// The material lists of the games, as a load keeps them.
pub(crate) struct Catalogs<'a> {
    pub shared: &'a mut MaterialCatalog,
    pub iw3: &'a mut MaterialCatalog,
    pub iw5: &'a mut MaterialCatalog,
    pub codol: &'a mut MaterialCatalog,
}

impl Catalogs<'_> {
    fn of(&mut self, game: AssetNamespace) -> &mut MaterialCatalog {
        match game {
            AssetNamespace::Iw3 | AssetNamespace::T4 => self.iw3,
            AssetNamespace::Iw5 => self.iw5,
            AssetNamespace::Codol => self.codol,
            _ => self.shared,
        }
    }
}

/// What a camo is made of, away from the gun it was read from.
enum Look {
    Picture(AuthoredImage),
    /// Colour and shine maps that take the place of the gun's.
    Skin {
        colour: AuthoredImage,
        shine: Option<AuthoredImage>,
    },
    /// A material that takes the place of the gun's.
    Whole {
        material: AuthoredMaterial,
        images: Vec<Option<AuthoredImage>>,
    },
}

type Rows = HashMap<String, usize>;

/// The technique sets there are shaders for. CoD4 and WaW use MW2's.
type TechniqueSets = HashSet<(AssetNamespace, String)>;

fn technique_sets(catalog: &MaterialCatalog) -> impl Iterator<Item = (AssetNamespace, String)> {
    catalog
        .technique_set_facts()
        .iter()
        .filter(|facts| facts.table.is_some() || facts.iw5_fallback_table.is_some())
        .map(|facts| (facts.namespace, facts.name.as_str().to_owned()))
}

/// The materials of one game's guns in `catalog`, by name.
fn rows_of(catalog: &MaterialCatalog, game: AssetNamespace) -> Rows {
    let namespace = crate::camo_material_namespace(game);
    let mut rows = Rows::new();
    for (row, material) in catalog.materials.iter().enumerate() {
        if material.namespace == namespace && material.name.is_real() {
            rows.entry(material.name.as_str().to_owned()).or_insert(row);
        }
    }
    rows
}

fn map(material: &AuthoredMaterial, hash: u32) -> Option<usize> {
    material
        .textures
        .iter()
        .find(|texture| texture.name_hash == hash)?
        .image
}

/// The slot `worn` shows a picture in that `plain` does not, if that is all
/// it changes.
fn picture_slot(plain: &AuthoredMaterial, worn: &AuthoredMaterial) -> Option<u32> {
    if map(plain, COLOR_MAP) != map(worn, COLOR_MAP) {
        return None;
    }
    [CAMO_MAP, DETAIL_MAP]
        .into_iter()
        .find(|hash| map(worn, *hash).is_some() && map(worn, *hash) != map(plain, *hash))
}

/// What `camo` of `game` looks like, read from the guns that wear it.
fn look(catalog: &MaterialCatalog, rows: &Rows, swap: &crate::CamoSwap) -> Option<Look> {
    let mut pictures: BTreeMap<usize, usize> = BTreeMap::new();
    let mut skins: BTreeMap<(usize, Option<usize>), BTreeSet<usize>> = BTreeMap::new();
    let mut pairs: Vec<(&String, &String)> = swap.iter().collect();
    pairs.sort_unstable();
    let mut whole = None;
    for (plain, worn) in pairs {
        let (Some(plain), Some(worn)) = (rows.get(plain), rows.get(worn)) else {
            // A BO2 whole material is its own game's; its gun may be too.
            continue;
        };
        let (plain, worn) = (&catalog.materials[*plain], &catalog.materials[*worn]);
        if let Some(slot) = picture_slot(plain, worn) {
            *pictures.entry(map(worn, slot)?).or_default() += 1;
        } else if worn.namespace == AssetNamespace::T6
            && worn.technique_set.as_str() != plain.technique_set.as_str()
        {
            whole.get_or_insert(worn);
        } else if let (Some(colour), Some(own)) = (map(worn, COLOR_MAP), map(plain, COLOR_MAP))
            && colour != own
        {
            skins
                .entry((colour, map(worn, SPECULAR_MAP)))
                .or_default()
                .insert(own);
        }
    }
    let flat = |image: usize| catalog.images[image].name.as_str().contains("solid");
    if let Some((image, _)) = pictures
        .into_iter()
        .max_by_key(|(image, count)| (!flat(*image), *count))
    {
        return Some(Look::Picture(catalog.images[image].clone()));
    }
    if let Some(material) = whole {
        return Some(Look::Whole {
            images: material
                .textures
                .iter()
                .map(|texture| Some(catalog.images[texture.image?].clone()))
                .collect(),
            material: material.clone(),
        });
    }
    // CoD4's gold guns are each painted for their own shape; only a skin
    // that several guns share fits another.
    let ((colour, shine), guns) = skins.into_iter().max_by_key(|(_, guns)| guns.len())?;
    (guns.len() > 1).then(|| Look::Skin {
        colour: catalog.images[colour].clone(),
        shine: shine.map(|shine| catalog.images[shine].clone()),
    })
}

/// A gun material that never had a camo, with a slot for one.
fn with_slot(
    catalog: &MaterialCatalog,
    sets: &TechniqueSets,
    plain: &AuthoredMaterial,
) -> Option<AuthoredMaterial> {
    let set = plain.technique_set.as_str();
    let (rest, tail) = set.strip_prefix("mc_l_sm_r0c0").map(|rest| {
        rest.strip_suffix("_sat")
            .map_or((rest, ""), |rest| (rest, "_sat"))
    })?;
    let mut worn = plain.clone();
    let color = plain
        .textures
        .iter()
        .find(|t| t.name_hash == COLOR_MAP)?
        .clone();
    if rest.starts_with("d0") {
        let detail = worn.textures.iter().find(|t| t.name_hash == DETAIL_MAP)?;
        // BO1's and WaW's here are bumps, not colour.
        if !matches!(
            detail.semantic,
            asset_material::TS_COLOR_MAP | asset_material::TS_DETAIL_MAP
        ) {
            return None;
        }
        // Its tiles are for fine grain, too small for a pattern.
        for tiles in worn
            .constants
            .iter_mut()
            .filter(|c| c.name.starts_with(b"detailScale"))
        {
            tiles.literal = DEFAULT_TILES;
        }
        return Some(worn);
    }
    if !matches!(rest, "s0" | "n0s0" | "s0p0" | "n0s0p0") {
        return None;
    }
    // Every one of these binds a normal map, if only a flat one.
    let bumped = rest.trim_start_matches("n0");
    let set = [
        format!("mc_l_sm_r0c0d0{rest}{tail}"),
        format!("mc_l_sm_r0c0d0n0{bumped}{tail}"),
        format!("mc_l_sm_r0c0d0n0s0{tail}"),
    ]
    .into_iter()
    .find(|set| sets.contains(&(plain.namespace, set.clone())))?;
    worn.technique_set = AssetRef::Real(set);
    worn.technique_set_edge = Default::default();
    worn.technique_table = None;
    let mut slot = color;
    slot.name_hash = DETAIL_MAP;
    slot.semantic = asset_material::TS_DETAIL_MAP;
    worn.textures.push(slot);
    worn.textures.sort_by_key(|texture| texture.name_hash);
    let mut tiles = catalog
        .materials
        .iter()
        .flat_map(|material| &material.constants)
        .find(|constant| constant.name.starts_with(b"detailScale"))?
        .clone();
    tiles.literal = DEFAULT_TILES;
    worn.constants
        .retain(|constant| constant.name_hash != tiles.name_hash);
    worn.constants.push(tiles);
    worn.constants.sort_by_key(|constant| constant.name_hash);
    Some(worn)
}

/// Whether a material is the gun itself, not glass, a sight or a round.
fn is_body(name: &str) -> bool {
    const NOT: [&str; 14] = [
        "scope", "lens", "sight", "reticle", "bullet", "shell", "glass", "strap", "cloth", "rope",
        "decal", "nocamo", "round", "ammo",
    ];
    name.contains("mtl_") && !NOT.iter().any(|word| name.contains(word))
}

fn picture_of(
    image: AuthoredImage,
    hash: u32,
    like: &asset_material::MaterialTextureBinding,
    catalog: &mut MaterialCatalog,
) -> asset_material::MaterialTextureBinding {
    let mut texture = like.clone();
    texture.name_hash = hash;
    texture.image = Some(catalog.link_image(image));
    texture
}

/// CoD Online's camos for the other games' guns, straight from its image
/// packs, for when its own guns are not loaded. Its gold is left out,
/// as each gun there has a gold skin of its own.
fn codol_looks() -> Vec<(u8, (AssetNamespace, Look))> {
    let game = AssetNamespace::Codol;
    let main = asset_transport::games_root_from_env()
        .ok()
        .and_then(|root| {
            let zone = asset_transport::find_zone_file(&root, "codol:common_mp").ok()?;
            asset_material::game_main_for_zone(&zone.path).ok()
        });
    let Some(main) = main else {
        return Vec::new();
    };
    /// Tiles both ways and filters, as every camo picture's binding does.
    const TILED: u8 = 0;
    crate::camos_of(game)
        .iter()
        .filter(|camo| camo.key != "gold")
        .filter_map(|camo| {
            let name = format!("weapon_detail_{:02}", camo.number);
            let picture = match asset_material::decode_texture_from_main(&main, &name, TILED) {
                Ok(picture) => picture?,
                Err(error) => {
                    diag::warn!(World, "shared camos: codol {name}: {error}");
                    return None;
                }
            };
            let size = picture.texture_descriptor.size;
            let image = AuthoredImage {
                namespace: game,
                name: AssetRef::Real(name),
                map_type: 3,
                semantic: asset_material::TS_2D,
                category: 0,
                use_srgb_reads: false,
                width: size.width as _,
                height: size.height as _,
                depth: 1,
                level_count: 1,
                format: 0,
                payload: Default::default(),
                decoded: Some(std::sync::Arc::new(picture.into())),
                common_owned: false,
                decoded_variant: None,
                decoded_by: None,
                pending_decode: None,
            };
            let number = crate::camo_wire(game, camo.number);
            Some((number, (game, Look::Picture(image))))
        })
        .collect()
}

/// Gives every gun every camo. Call once the guns' own camos are named.
pub(crate) fn share_camos(
    weapons: &mut crate::WeaponBuild,
    fpv: &asset_model::FpvMeshBuild,
    world: &asset_model::WorldWeaponCatalog,
    mut catalogs: Catalogs<'_>,
) -> String {
    use AssetNamespace as N;
    // CoD Online's edition keeps to its own camos, and Future Warfare has none.
    let games: Vec<N> = if diag::edition::is_future_warfare() {
        return "shared camos: none in this edition".into();
    } else if diag::edition::is_cod_online() {
        vec![N::Codol]
    } else {
        crate::camo_games().collect()
    };
    let started = std::time::Instant::now();

    let mut looks: BTreeMap<u8, (N, Look)> = BTreeMap::new();
    for &game in &games {
        let catalog = &*catalogs.of(game);
        let rows = rows_of(catalog, game);
        for camo in crate::camos_of(game) {
            let number = crate::camo_wire(game, camo.number);
            if let Some(look) = weapons
                .camo_table()
                .swap(game, number)
                .and_then(|swap| look(catalog, &rows, swap))
            {
                looks.insert(number, (game, look));
            }
        }
    }
    if !diag::edition::is_cod_online() {
        for (number, look) in codol_looks() {
            looks.entry(number).or_insert(look);
        }
    }
    if looks.is_empty() {
        return "shared camos: none loaded".into();
    }
    // A gold with no skin to share borrows another game's.
    let gold =
        |game: N| crate::camo_by_key(game, "gold").map(|camo| crate::camo_wire(game, camo.number));
    let mut borrowed = None;
    if let (Some(wanted), Some(Look::Skin { colour, shine })) = (
        gold(N::Iw3).filter(|number| {
            !looks.contains_key(number) && weapons.camo_table().swap(N::Iw3, *number).is_some()
        }),
        [N::Iw5, N::T5]
            .into_iter()
            .filter_map(gold)
            .find_map(|number| looks.get(&number))
            .map(|(_, look)| look),
    ) {
        borrowed = Some((
            wanted,
            Look::Skin {
                colour: colour.clone(),
                shine: shine.clone(),
            },
        ));
    }
    if let Some((number, look)) = borrowed {
        looks.insert(number, (N::Iw3, look));
    }

    // The two lists the renderer fills slots from.
    let grey: std::sync::Arc<crate::Picture> = std::sync::Arc::new(asset_material::solid_texture([128, 128, 128, 255], false).into());
    let slot_image = |slot: usize, flat: bool| AuthoredImage {
        namespace: N::Iw4,
        name: AssetRef::Real(format!("{SLOTS}_{slot}{}", if flat { "_flat" } else { "" })),
        map_type: 3,
        semantic: asset_material::TS_2D,
        category: 0,
        use_srgb_reads: false,
        width: 1,
        height: 1,
        depth: 1,
        level_count: 1,
        format: 0,
        payload: Default::default(),
        decoded: Some(grey.clone()),
        common_owned: false,
        decoded_variant: None,
        decoded_by: None,
        pending_decode: None,
    };
    let shared = &mut *catalogs.shared;
    let Some((list, like)) = shared.materials.iter().find_map(|material| {
        let color = material
            .textures
            .iter()
            .find(|t| t.name_hash == COLOR_MAP)?;
        (material.namespace == N::Iw4 && color.image.is_some())
            .then(|| (material.clone(), color.clone()))
    }) else {
        return "shared camos: no material to list them with".into();
    };
    let mut pictures = list.clone();
    pictures.name = AssetRef::Real(PICTURES.into());
    pictures.textures = looks
        .iter()
        .filter_map(|(number, (_, look))| match look {
            Look::Picture(image) => {
                Some(picture_of(image.clone(), u32::from(*number), &like, shared))
            }
            _ => None,
        })
        .collect();
    let mut slots = list;
    slots.name = AssetRef::Real(SLOTS.into());
    slots.textures = (0..crate::CAMO_SLOTS)
        .flat_map(|slot| [false, true].map(|flat| (slot, flat)))
        .map(|(slot, flat)| {
            let hash = slot as u32 * 2 + u32::from(flat);
            picture_of(slot_image(slot, flat), hash, &like, shared)
        })
        .collect();
    let blank_list = AuthoredMaterial {
        textures: Vec::new(),
        ..slots.clone()
    };
    shared.materials.extend([pictures, slots]);

    let mut sets: TechniqueSets = technique_sets(shared).collect();
    for game in [N::Iw5, N::Codol] {
        sets.extend(technique_sets(catalogs.of(game)));
    }
    let guns = weapons.class_guns();
    let dressed: Vec<N> = if diag::edition::is_cod_online() {
        vec![N::Codol]
    } else {
        // WaW has guns but no camos.
        crate::camo_games()
            .filter(|game| *game != N::Codol || diag::edition::loads_codol_guns())
            .chain([N::T4])
            .collect()
    };
    let mut report = Vec::new();
    for game in dressed {
        let materials_of = |gun: &asset_game::ClassGun| -> Vec<String> {
            let view = gun.view.as_deref().and_then(|name| {
                fpv.get(game, name)
                    .or_else(|| fpv.get(game.content(), name))
                    .map(|entry| &entry.material_keys)
            });
            let world = gun.world.as_deref().and_then(|name| {
                world
                    .get(game, name)
                    .or_else(|| world.get(game.content(), name))
                    .map(|entry| &entry.material_keys)
            });
            [view, world]
                .into_iter()
                .flatten()
                .flat_map(|keys| keys.iter().flatten())
                .map(|key| key.name.clone())
                .collect()
        };
        let guns: Vec<(&asset_game::ClassGun, Vec<String>)> = guns
            .iter()
            .filter(|gun| gun.namespace == game)
            .map(|gun| (gun, materials_of(gun)))
            .collect();
        let catalog = catalogs.of(game);
        let rows = rows_of(catalog, game);
        // Each gun material with a camo of its own shows how it wears one.
        let mut hosts: BTreeMap<String, AuthoredMaterial> = BTreeMap::new();
        let mut own: HashSet<(u8, String)> = HashSet::new();
        for camo in crate::camos_of(game) {
            let number = crate::camo_wire(game, camo.number);
            for (plain, worn) in weapons
                .camo_table()
                .swap(game, number)
                .into_iter()
                .flatten()
            {
                own.insert((number, plain.clone()));
                if hosts.contains_key(plain) {
                    continue;
                }
                let (Some(from), Some(to)) = (rows.get(plain), rows.get(worn)) else {
                    continue;
                };
                let worn = &catalog.materials[*to];
                if picture_slot(&catalog.materials[*from], worn).is_some() {
                    hosts.insert(plain.clone(), worn.clone());
                }
            }
        }
        let own_hosts = hosts.len();
        // The rest of the guns a class can carry. Guns share parts, so one of
        // these may already have some of its materials here.
        let made_for: HashSet<String> = hosts.keys().cloned().collect();
        for (gun, materials) in &guns {
            if !gun.carried || materials.iter().any(|name| made_for.contains(name)) {
                continue;
            }
            let mut found = Vec::new();
            for name in materials
                .iter()
                .filter(|name| is_body(name) && !hosts.contains_key(*name))
            {
                if let Some(plain) = rows.get(name).map(|row| &catalog.materials[*row])
                    && let Some(worn) = with_slot(catalog, &sets, plain)
                {
                    found.push((name.clone(), worn));
                }
            }
            hosts.extend(found);
        }

        let mut links: HashMap<(u8, usize), usize> = HashMap::new();
        let slot_images: Vec<[usize; 2]> = (0..crate::CAMO_SLOTS)
            .map(|slot| [false, true].map(|flat| catalog.link_image(slot_image(slot, flat))))
            .collect();
        let mut undercoats: BTreeMap<usize, usize> = BTreeMap::new();
        let mut made = Vec::new();
        let mut table = Vec::new();
        for (plain_name, template) in &hosts {
            let plain = catalog.materials[rows[plain_name]].clone();
            let slot_hash = if map(template, CAMO_MAP).is_some() {
                CAMO_MAP
            } else {
                DETAIL_MAP
            };
            // Parts whose own slot is for a flat colour keep to one.
            let flat = map(&plain, slot_hash).is_some_and(|image| {
                let name = catalog.images[image].name.as_str();
                slot_hash == CAMO_MAP
                    && (name.contains("solid") || (game == N::T5 && name.contains("camo_off")))
            });
            let bare = !made_for.contains(plain_name);
            let undercoat = map(template, COLOR_MAP)
                .filter(|_| slot_hash == DETAIL_MAP && (bare || game == N::Iw3))
                .map(|colour| {
                    *undercoats.entry(colour).or_insert_with(|| {
                        let mut image = slot_image(0, false);
                        image.name =
                            AssetRef::Real(format!("{UNDERCOATS}_{}_{colour}", game.as_str()));
                        catalog.link_image(image)
                    })
                });
            let paint = |worn: &mut AuthoredMaterial, picture: usize, coat: Option<usize>| {
                for texture in &mut worn.textures {
                    if texture.name_hash == slot_hash {
                        texture.image = Some(picture);
                    } else if texture.name_hash == COLOR_MAP {
                        texture.image = coat.or(texture.image);
                    }
                }
            };
            let mut give = |place: u8, mut worn: AuthoredMaterial, label: String| {
                let name = format!("{plain_name}@{label}");
                worn.name = AssetRef::Real(name.clone());
                made.push(worn);
                table.push((place, plain_name.clone(), name));
            };
            for (slot, images) in slot_images.iter().enumerate() {
                let mut worn = template.clone();
                paint(&mut worn, images[usize::from(flat)], undercoat);
                give(crate::camo_slot_place(slot), worn, format!("slot{slot}"));
            }
            for (number, (_, look)) in &looks {
                if own.contains(&(*number, plain_name.clone())) {
                    continue;
                }
                let mut link = |part: usize, image: &AuthoredImage| {
                    *links
                        .entry((*number, part))
                        .or_insert_with(|| catalog.link_image(image.clone()))
                };
                match look {
                    // Only a game's own guns: the rest use the slots.
                    Look::Picture(image) => {
                        if looks[number].0 != game {
                            continue;
                        }
                        let image = link(0, image);
                        let mut worn = template.clone();
                        paint(&mut worn, image, undercoat.filter(|_| bare));
                        give(*number, worn, format!("camo{number}"));
                    }
                    Look::Skin { colour, shine } => {
                        let colour = link(0, colour);
                        let shine = shine.as_ref().map(|shine| link(1, shine));
                        let mut worn = plain.clone();
                        for texture in &mut worn.textures {
                            match texture.name_hash {
                                COLOR_MAP => texture.image = Some(colour),
                                SPECULAR_MAP => texture.image = shine.or(texture.image),
                                _ => {}
                            }
                        }
                        give(*number, worn, format!("camo{number}"));
                    }
                    Look::Whole { material, images } => {
                        let mut worn = material.clone();
                        for (part, (texture, image)) in
                            worn.textures.iter_mut().zip(images).enumerate()
                        {
                            let gun = match texture.name_hash {
                                GUN_NORMAL => map(&plain, NORMAL_MAP),
                                GUN_SPECULAR => map(&plain, SPECULAR_MAP),
                                _ => None,
                            };
                            texture.image =
                                gun.or_else(|| image.as_ref().map(|image| link(part, image)));
                        }
                        worn.technique_set_edge = Default::default();
                        give(*number, worn, format!("camo{number}"));
                    }
                }
            }
        }
        let count = made.len();
        if !undercoats.is_empty() {
            let mut list = blank_list.clone();
            list.name = AssetRef::Real(format!("{UNDERCOATS}_{}", game.as_str()));
            list.namespace = crate::camo_material_namespace(game);
            for (pair, (colour, grey)) in undercoats.into_iter().enumerate() {
                for (hash, image) in [(pair * 2, colour), (pair * 2 + 1, grey)] {
                    let mut texture = like.clone();
                    texture.name_hash = hash as u32;
                    texture.image = Some(image);
                    list.textures.push(texture);
                }
            }
            catalog.materials.push(list);
        }
        // CoD4 and WaW share a list, and can share a material.
        for worn in made {
            if !rows.contains_key(worn.name.as_str())
                && !(game == N::T4
                    && catalog
                        .materials
                        .iter()
                        .rev()
                        .take(20_000)
                        .any(|m| m.name.same_name(&worn.name)))
            {
                catalog.materials.push(worn);
            }
        }
        catalog.resolve_technique_set_edges();
        let numbers: Vec<u8> = looks.keys().copied().collect();
        let camos = weapons.camo_table_mut();
        for (place, plain, worn) in table {
            camos.add(game, place, &plain, &worn);
        }
        let mut offered = 0;
        for (gun, materials) in &guns {
            if materials.iter().any(|name| hosts.contains_key(name)) {
                offered += 1;
                for number in &numbers {
                    camos.offer(game, &gun.name, *number);
                }
            }
        }
        report.push(format!(
            "{}: {own_hosts}+{} materials, {count} copies, {offered} guns",
            game.as_str(),
            hosts.len() - own_hosts
        ));
    }
    let camos = weapons.camo_table_mut();
    for (number, (_, look)) in &looks {
        if matches!(look, Look::Picture(_)) {
            camos.allow_in_slots(*number);
        }
    }
    let line = format!(
        "shared camos: {} looks in {:.0}ms; {}",
        looks.len(),
        started.elapsed().as_secs_f32() * 1000.0,
        report.join("; ")
    );
    diag::info!(World, "{line}");
    line
}

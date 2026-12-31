//! The sandbox map: a flat world built in code. A real MW2 map (the host)
//! is walked as usual for its sky, sun, materials, characters and sounds;
//! its geometry, collision, entities and spawns are then replaced.

mod block_models;
pub(crate) mod clip;
pub mod host_models;
pub mod gameplay;
pub mod in_place;
pub mod layout;
pub mod share;
mod piece;
pub mod roof;
pub mod player_clip;
pub(crate) mod props;
mod skate_images;
pub mod skatepark;
pub mod skins;
pub mod ssx_course;
mod ssx_dressing;
mod world;
pub mod world_objects;

pub use props::PropDef;

/// Collision for spawnable props on any map a Sandbox match runs on: the
/// map's clip with one box brush and cmodel per prop appended, and the props
/// offered, indexed as `sim::SandboxProp::def`.
pub fn attach_props(
    clip: &asset_world::ClipCollision,
    models: &asset_world::MapXModelSceneCatalog,
) -> (asset_world::ClipCollision, Vec<PropDef>) {
    let mut props = props::catalog(models);
    let mut clip = clip.clone();
    clip::append_props(&mut clip, &mut props);
    diag::info!(World, "sandbox: {} props offered", props.len());
    // Layout aid, like `JMOD_SANDBOX_LIST_MATERIALS`: every prop with its size.
    if std::env::var_os("JMOD_SANDBOX_LIST_PROPS").is_some() {
        let all: Vec<String> = props
            .iter()
            .map(|p| {
                let size = format!("{} {:.0}x{:.0}x{:.0}", p.name, p.maxs[0] - p.mins[0], p.maxs[1] - p.mins[1], p.maxs[2] - p.mins[2]);
                if p.parts.is_empty() { size } else { format!("{size} ({} fitted boxes)", p.parts.len()) }
            })
            .collect();
        diag::info!(World, "sandbox: props: {}", all.join(", "));
    }
    (clip, props)
}

/// The care package crate's collision (MW2 links the `airdrop_crate` brush
/// model to every crate): one box cmodel appended to the clip, sized from the
/// crate model when this match loaded it. Returns the cmodel handle.
pub fn attach_care_package_box(
    clip: &mut asset_world::ClipCollision,
    models: &asset_world::MapXModelSceneCatalog,
) -> Option<u32> {
    // MW2's crate: about 60 x 32 x 30 units, standing on its origin.
    const FALLBACK: ([f32; 3], [f32; 3]) = ([-30.0, -16.0, 0.0], [30.0, 16.0, 30.0]);
    let measured = ["com_plasticcase_friendly", "com_plasticcase_enemy"]
        .iter()
        .find_map(|name| match models.get_name(name)? {
            asset_world::MapXModelSceneAsset::Iw4(skel)
            | asset_world::MapXModelSceneAsset::Iw5(skel)
            | asset_world::MapXModelSceneAsset::T5(skel) => skel.bounds,
            asset_world::MapXModelSceneAsset::Unavailable { .. } => None,
        })
        .filter(|(mid, half)| mid.iter().chain(half).all(|v| v.is_finite()) && half.iter().all(|h| h.abs() > 4.0))
        .map(|(mid, half)| {
            (
                [0, 1, 2].map(|a| mid[a] - half[a].abs()),
                [0, 1, 2].map(|a| mid[a] + half[a].abs()),
            )
        });
    let (lo, hi) = measured.unwrap_or(FALLBACK);
    let handle = clip::append_box(clip, lo, hi);
    diag::info!(World, "care package crate box {lo:?}..{hi:?} cmodel {handle:?}");
    handle
}

/// The props this match offers, indexed as `sim::SandboxProp::def`.
#[derive(bevy::prelude::Resource, Clone, Debug, Default)]
pub struct SandboxPropCatalog(pub Vec<PropDef>);

use std::collections::HashMap;

use asset_world::{ClipMapMaterial, IntermissionView, SpawnPoint, WorldDraw};

/// A brush side players climb (IW4's `SURF_LADDER`).
const SURF_LADDER: u32 = 0x8;

use crate::session_load::PreparedMatch;
use layout::Block;
use world::{LightmapTexel, SurfaceStyle};

pub use asset_transport::{SANDBOX_ZONE, is_sandbox_zone, sandbox_host_zone};
pub use layout::{PlacedProp, SandboxMap};
pub use props::PROP_SCALES;

/// Whether a prop is a whole, intact vehicle that can be driven. MW2 ships
/// cars' doors, glass, mirrors and wheels as models of their own, and most
/// maps' cars as wrecks (`_destroyed`, `…tandest`, `_dsty`); a
/// `destructible` car is intact until shot.
pub fn drivable_vehicle(name: &str) -> bool {
    const PARTS: [&str; 31] = [
        "door", "mirror", "hood", "glass", "wheel", "tire", "bumper", "trunk", "light", "hubcap",
        "panel", "seat", "antenna", "piece", "spoiler", "rooftop", "skirt", "hula", "bed_", "plow",
        "_ad_", "cover_under", "viewmodel", "missiles", "launcher", "_base", "bag_", "shell",
        "crash", "tankcrush", "blood",
    ];
    const WRECK: [&str; 12] = [
        "dest", "dstr", "dsty", "dsr", "_dst", "dmg", "_dam", "damage", "burn", "wreck", "husk",
        "_d_",
    ];
    // Aircraft, boats under water and gunships: not cars.
    const AIR: [&str; 22] = [
        "blackhawk", "f15", "mi24", "mi-24", "mi28", "mi-28", "mi17", "hind", "mig", "little_bird",
        "littlebird", "harrier", "pavelow", "c130", "ch46", "cobra", "apache", "antonov", "ucav",
        "viper", "submarine", "_ride",
    ];
    let name = name.to_ascii_lowercase();
    let plain = name.replace("destructible", "");
    name.starts_with("vehicle_")
        && ![PARTS.as_slice(), AIR.as_slice()].concat().iter().any(|part| name.contains(part))
        && !name.contains("_fly")
        && !name.ends_with("_d")
        && !WRECK.iter().any(|word| plain.contains(word))
}

/// Replaces the host's world with the sandbox map `zone` names. A host
/// without a drawable world is handed back untouched and fails the install
/// as it would anyway.
pub fn build(prepared: PreparedMatch, zone: &str) -> PreparedMatch {
    let name =
        layout::sandbox_map_name(zone).unwrap_or_else(|| layout::SANDBOX_DEFAULT_MAP.to_owned());
    let map = match layout::load(&name) {
        Ok(map) => map,
        Err(error) => {
            diag::warn!(
                World,
                "sandbox: map `{name}` unreadable ({error}); building Flat Grass"
            );
            layout::flatgrass()
        }
    };
    build_map(prepared, name, map)
}

/// Replaces the host's world with `map` (named `name` for the editor).
pub(crate) fn build_map(mut prepared: PreparedMatch, name: String, map: layout::SandboxMap) -> PreparedMatch {
    // A whole-world copy of another game's map (BO1's Nuketown): its world
    // can't be cut into pieces, so it loads as it is and the map's edits,
    // props and look go on top, as a retail map's own edits would.
    if map.host_models
        && map.pieces.len() == 1
        && map.pieces[0].from.iter().all(|v| *v <= -60000.0)
        && map.pieces[0].to.iter().all(|v| *v >= 60000.0)
        && map.pieces[0].offset == [0.0; 3]
        && prepared.world.draw.as_ref().is_some_and(|draw| {
            !matches!(draw.retail_vertices, asset_world::RetailWorldVertexPayload::Iw4(_))
        })
    {
        let host = map.host.clone();
        diag::info!(World, "sandbox: `{name}` is a whole copy of `{host}`; loading it in place");
        let mut prepared = in_place::apply(prepared, &host, map);
        if let Some(source) = prepared.world.sandbox_source.as_mut() {
            source.name = name;
        }
        return prepared;
    }
    // A whole copy of the host where it stood (Xmas Rust) still fits the
    // host's minimap; moved or cut pieces don't, and lose it.
    let whole = map.pieces.len() == 1
        && map.pieces[0].from.iter().all(|v| *v <= -60000.0)
        && map.pieces[0].to.iter().all(|v| *v >= 60000.0)
        && map.pieces[0].offset == [0.0; 3];
    let host_facts = whole.then(|| {
        let facts = &prepared.prepared_map.facts;
        (facts.minimap_corners.clone(), facts.north_yaw, facts.compass.clone())
    });
    let Some(host) = prepared.world.draw.take() else {
        diag::warn!(
            World,
            "sandbox: host world has no draw; nothing to build on"
        );
        return prepared;
    };
    let host_clip = prepared.clip.take();
    // A retail copy keeps the host's models and spawns in its pieces.
    let host_set = host_models::take(&mut prepared, &map);
    let host_spawns = prepared.prepared_map.spawns.clone();
    let names = MaterialNames::new(&prepared);
    if std::env::var_os("JMOD_SANDBOX_MATERIALS").is_some() {
        // The names a map's `look` can use on this host.
        let all: Vec<&str> = names.names.iter().flatten().map(String::as_str).collect();
        diag::info!(World, "sandbox: host materials: {}", all.join(" "));
    }
    let sun = host
        .primary_lights
        .iter()
        .position(|light| light.is_sun)
        .unwrap_or(1);
    let front_is_positive = front_winding(&host);

    let parks: Vec<skatepark::ParkMesh> = map
        .parks
        .iter()
        .filter_map(|place| {
            skatepark::load(place)
                .map_err(|error| diag::warn!(World, "sandbox: park `{}` left out — {error}", place.skate))
                .ok()
        })
        .collect();

    let fallback = largest_flat_material(&host);
    // Layout aid: every world material of the host, to pick looks from.
    if std::env::var_os("JMOD_SANDBOX_LIST_MATERIALS").is_some() {
        let all: Vec<&str> = names.names.iter().filter_map(|n| n.as_deref()).filter(|n| n.starts_with("wc/")).collect();
        diag::info!(World, "sandbox: host materials ({}): {}", all.len(), all.join(" "));
    }
    let mut styles: HashMap<String, SurfaceStyle> = HashMap::new();
    let looks = map
        .blocks
        .iter()
        .map(|block| block.look.as_str())
        .chain(parks.iter().flat_map(|park| {
            park.tris
                .iter()
                .filter(|tri| tri.image.is_none())
                .map(|tri| tri.look)
        }))
        .chain(parks.iter().flat_map(|park| park.fill.iter().map(|block| block.look.as_str())))
        .chain(map.blocks.iter().flat_map(|block| block.sides.values().map(String::as_str)));
    for look in looks {
        if styles.contains_key(look) {
            continue;
        }
        let material = if layout::is_water(look) {
            water_material(&host, &names)
        } else {
            layout::look_candidates(look)
                .iter()
                .find_map(|candidate| names.local(candidate))
        }
        .or_else(|| {
            diag::warn!(
                World,
                "sandbox: look `{look}` is not a material of the host; using its largest floor"
            );
            fallback
        });
        let Some(material) = material else {
            continue;
        };
        let mut style = style_for(&host, &names, material, sun as u8);
        if layout::is_water(look) {
            style.casts_sun_shadow = false;
            // Water reads as broad swells, not as a tiled floor.
            style.texture_span = 2048.0;
        }
        diag::info!(
            World,
            "sandbox: {} -> `{}` (span {:.0}, probe {}, lit {})",
            look,
            names.name(material),
            style.texture_span,
            style.reflection_probe,
            style.lightmapped
        );
        styles.insert(look.to_owned(), style);
    }
    // Skate's own textures, lit like the host's open ground.
    let skate_styles: Vec<Vec<SurfaceStyle>> = {
        let images: Vec<&skatepark::SkateImage> =
            parks.iter().flat_map(|park| park.images.iter()).collect();
        let template = fallback.map(|material| style_for(&host, &names, material, sun as u8));
        // An alpha-tested world material of the host (a fence, foliage) to
        // clone for cut-outs: one its world draws lit, plain chain-link or
        // plant-like first (a painted fence tints what it draws).
        let cutout = (0..names.names.len())
            .filter(|&local| {
                names.names[local]
                    .as_deref()
                    // Not decals, nor wires (their own shading turns a
                    // texture blue).
                    .is_some_and(|name| {
                        name.starts_with("wc/") && !name.contains("_dec") && !name.contains("wire")
                    })
                    && skate_images::is_alpha_tested(&prepared, local)
            })
            .map(|local| (local, style_for(&host, &names, local, sun as u8)))
            .filter(|(_, style)| style.lightmapped && !style.trans)
            .max_by_key(|(local, _)| {
                let name = names.name(*local);
                ["chainlink", "foliage", "leaf", "tree", "bush", "grass", "plant", "fence"]
                    .iter()
                    .position(|word| name.contains(word))
                    .map_or(0, |rank| 10 - rank)
            });
        if let Some((local, _)) = cutout {
            diag::info!(World, "sandbox: Skate cut-outs cloned from `{}`", names.name(local));
        }
        let styles = template
            .and_then(|template| {
                skate_images::install(
                    &mut prepared,
                    template,
                    cutout.map(|(_, style)| style),
                    &images,
                )
            })
            .unwrap_or_else(|| {
                if !images.is_empty() {
                    diag::warn!(World, "sandbox: no host material to draw Skate textures with");
                }
                Vec::new()
            });
        let mut styles = styles.into_iter();
        parks
            .iter()
            .map(|park| styles.by_ref().take(park.images.len()).collect())
            .collect()
    };
    let park_tris: Vec<(skatepark::ParkTri, SurfaceStyle)> = parks
        .iter()
        .zip(&skate_styles)
        .flat_map(|(park, skate)| park.tris.iter().map(move |tri| (tri, skate)))
        .filter_map(|(tri, skate)| {
            let style = match tri.image {
                Some(image) => skate.get(image as usize),
                None => styles.get(tri.look),
            };
            style.map(|style| (tri.clone(), *style))
        })
        .collect();
    let mut park_collision: Vec<[[f32; 3]; 3]> =
        parks.iter().flat_map(|park| park.collision.iter().copied()).collect();

    // A block's texture drawn bigger or smaller.
    let scaled = |style: &SurfaceStyle, block: &Block| {
        let mut style = *style;
        if let Some(scale) = block.texture_scale {
            style.texture_span *= scale.clamp(0.05, 64.0);
        }
        style
    };
    // Stairs and arches are built from boxes of their own.
    let blocks: Vec<(Block, SurfaceStyle)> = map
        .blocks
        .iter()
        .flat_map(Block::parts)
        .chain(parks.iter().flat_map(|park| park.fill.iter().cloned()))
        .filter_map(|block| styles.get(&block.look).map(|style| (block.clone(), scaled(style, &block))))
        .collect();
    let side_styles: Vec<[Option<SurfaceStyle>; 6]> = blocks
        .iter()
        .map(|(block, _)| {
            std::array::from_fn(|side| {
                layout::SIDES
                    .get(side)
                    .and_then(|key| block.sides.get(*key))
                    .and_then(|look| styles.get(look))
                    .map(|style| scaled(style, block))
            })
        })
        .collect();
    // Terrain: drawn and solid as triangles, like a park's.
    let mut park_tris = park_tris;
    let terrain: Vec<&Block> = map.blocks.iter().filter(|b| b.shape == Some(layout::Shape::Terrain)).collect();
    for block in &terrain {
        let Some(style) = styles.get(&block.look).map(|style| scaled(style, block)) else { continue };
        for (points, normals) in block.terrain_tris() {
            park_tris.push((skatepark::ParkTri { points, normals, look: "", texture_inches: None, image: None }, style));
            if !block.ghost {
                // IW4's front is the other turn.
                park_collision.push([points[0], points[2], points[1]]);
            }
        }
    }
    let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for block in &terrain {
        let top = block.min[2] + block.terrain_grid().1.iter().copied().fold(0.0, f32::max);
        for axis in 0..3 {
            min[axis] = min[axis].min(block.min[axis]);
            max[axis] = max[axis].max(if axis == 2 { top } else { block.max[axis] });
        }
    }
    for (block, _) in &blocks {
        for axis in 0..3 {
            min[axis] = min[axis].min(block.min[axis]);
            max[axis] = max[axis].max(block.max[axis]);
        }
    }
    let mut pasted = piece::cut(&host, host_clip.as_deref(), &map.pieces, sun as u8);
    // A retail copy's world geometry can be picked apart by its brushes.
    let world_brushes = host_set.as_ref().map(|set| {
        let boxes = host_models::collision_boxes(set);
        let mut geometry = world_objects::WorldGeometry::build(&host, host_clip.as_deref(), &boxes);
        geometry.material_names = (0..names.names.len()).map(|i| names.name(i)).collect();
        world_objects::WorldRef(std::sync::Arc::new(geometry))
    });
    if let Some(world) = &world_brushes {
        world_objects::apply(&world.0, &map.host_edits, &mut pasted);
    }
    if let Some(set) = &host_set {
        host_models::edit_collision(set, &map.host_edits, &mut pasted);
    }
    if let Some((lo, hi)) = pasted.bounds() {
        for axis in 0..3 {
            min[axis] = min[axis].min(lo[axis]);
            max[axis] = max[axis].max(hi[axis]);
        }
    }
    for point in park_collision.iter().flatten() {
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    if !min[0].is_finite() {
        (min, max) = ([-1024.0; 3], [1024.0; 3]);
    }
    // A zone can hold several skies (Cliffhanger: sky_day, sky_mak1,
    // sky_night, sky_sp_cliffhanger); the one named for the host is its own.
    let skies = names.locals_with_prefix("wc/sky");
    let stem = map.host.rsplit(':').next().unwrap_or(&map.host).to_ascii_lowercase();
    let sky = skies
        .iter()
        .copied()
        .find(|&material| names.name(material).to_ascii_lowercase().contains(&stem))
        .or_else(|| skies.first().copied())
        .map(|material| {
            let mut style = style_for(&host, &names, material, sun as u8);
            style.casts_sun_shadow = false;
            diag::info!(World, "sandbox: sky -> `{}`", names.name(material));
            // Far enough out that its faces never clip a player looking over
            // the map's edges.
            (
                style,
                [min[0] - 4096.0, min[1] - 4096.0, min[2] - 2048.0],
                [
                    max[0] + 4096.0,
                    max[1] + 4096.0,
                    (max[2] + 7168.0).max(8192.0),
                ],
            )
        });
    if sky.is_none() {
        diag::warn!(
            World,
            "sandbox: host has no sky material; the sky is left open"
        );
    }

    let ground = styles
        .get("grass")
        .or_else(|| blocks.first().map(|(_, style)| style))
        .map(|style| style.material)
        .or(fallback);
    // The ground's own material first, else any of the host's open ground
    // (Highrise lays its roof concrete only on walls).
    let mut lighting = sample_open_ground(&host, ground, sun as u8)
        .or_else(|| sample_open_ground(&host, None, sun as u8))
        .unwrap_or_else(|| {
            diag::warn!(World, "sandbox: no open sunlit ground in the host lightmap");
            LightmapTexel {
                ambient: [96, 96, 96, 128],
                directional: [128, 128, 255, 128],
                sun_mask: 255,
            }
        });
    let rooftops = name == layout::FAITH_COURSE_MAP;
    if rooftops {
        // The course is open to the sky. Give shadowed concrete some of
        // that sky bounce while keeping the host's directional light intact.
        for channel in &mut lighting.ambient[..3] {
            *channel = fill_dark_channel(*channel, 160, 0.30);
        }
    }
    diag::info!(World, "sandbox: lightmap texel {lighting:?}");

    let built = world::build(
        &blocks,
        &side_styles,
        sky,
        lighting,
        &host,
        sun + 1,
        front_is_positive,
        &pasted,
        &park_tris,
    );

    let clip_materials = host_clip
        .as_deref()
        .map_or_else(Vec::new, |clip| clip.materials.clone());
    let clip_blocks: Vec<(Block, u32)> = blocks
        .iter()
        .filter(|(block, _)| !layout::is_water(&block.look) && !block.ghost)
        .map(|(block, style)| {
            (
                block.clone(),
                surface_flags(&block.look, style, &clip_materials, &names)
                    | if block.ladder { SURF_LADDER } else { 0 },
            )
        })
        .collect();
    // Parks are mostly concrete underfoot.
    let park_flags = layout::look_surface_flags("concrete");
    prepared.clip = Some(std::sync::Arc::new(clip::build(
        &clip_blocks,
        &pasted.brushes,
        &pasted.tris,
        &park_collision,
        park_flags,
        clip_materials,
    )));

    let spawns = if map.spawns.is_empty() && !map.pieces.is_empty() && !host_spawns.is_empty() {
        pieces_spawns(&host_spawns, &map.pieces)
    } else if map.spawns.is_empty() {
        let centre = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            max[2].min(0.0) + 8.0,
        ];
        layout::spawn_ring(centre, 256.0)
    } else {
        map.spawns.clone()
    };
    replace_world_contents(&mut prepared, built, sun, &spawns, rooftops);
    if let Some((corners, north_yaw, compass)) = host_facts {
        let facts = &mut prepared.prepared_map.facts;
        facts.minimap_corners = corners;
        facts.north_yaw = north_yaw;
        facts.compass = compass;
    }
    let host_list = host_set.map_or_else(Vec::new, |set| host_models::restore(&mut prepared, set, &map));
    gameplay::install(&mut prepared, &map);
    diag::info!(
        World,
        "sandbox: built `{name}` ({} blocks, {} placed props) over `{}`; {} surfaces, {} spawns",
        blocks.len(),
        map.props.len(),
        map.host,
        prepared
            .world
            .draw
            .as_ref()
            .map_or(0, |draw| draw.surface_index_ranges.len()),
        prepared.prepared_map.spawns.len()
    );
    prepared.world.sandbox_source = Some(SandboxSource { name, map, host_models: host_list, world: world_brushes });
    prepared
}

/// The map file a load of `zone` reads: its sandbox map, or a retail map's
/// edits.
pub fn shared_map_name(zone: &str) -> Option<String> {
    if is_sandbox_zone(zone) {
        layout::sandbox_map_name(zone)
    } else if zone.starts_with("mp_")
        || zone.split_once(':').is_some_and(|(game, map)| (game == "iw4" || in_place::OTHER_GAMES.contains(&game)) && map.starts_with("mp_"))
        || asset_transport::nx1_maps::map_stem(zone).is_some()
    {
        Some(in_place::edits_name(zone))
    } else {
        None
    }
}

/// The prop models a load of `zone` places (its sandbox map's, or the edits
/// of a retail map): the ones the host lacks are borrowed from other maps.
pub(crate) fn library_wants(map: Option<&layout::SandboxMap>) -> Vec<String> {
    let mut names: Vec<String> = map.into_iter().flat_map(|map| map.props.iter().map(|prop| prop.model.clone())).collect();
    names.sort();
    names.dedup();
    names
}

/// The map file a sandbox match was built from, kept so the match can be
/// saved back to it.
#[derive(bevy::prelude::Resource, Clone, Debug, PartialEq)]
pub struct SandboxSource {
    pub name: String,
    pub map: layout::SandboxMap,
    /// A retail copy's own models as the host placed them (before edits).
    pub host_models: Vec<host_models::HostModel>,
    /// A retail copy's world brushes, for picking world objects.
    pub world: Option<world_objects::WorldRef>,
}

fn replace_world_contents(
    prepared: &mut PreparedMatch,
    built: world::BuiltWorld,
    sun: usize,
    spawns: &[layout::Spawn],
    outdoor_model_lighting: bool,
) {
    let mut draw = built.draw;
    draw.stats.min = built.min;
    draw.stats.max = built.max;
    replace_imported_world(prepared, draw, sun, gameplay::spawn_points(spawns), outdoor_model_lighting);
}

pub(crate) fn replace_imported_world(
    prepared: &mut PreparedMatch,
    draw: WorldDraw,
    sun: usize,
    spawns: Vec<SpawnPoint>,
    outdoor_model_lighting: bool,
) {
    let min = draw.stats.min;
    let max = draw.stats.max;
    let world = &mut prepared.world;
    let light_colors = world
        .light_grid
        .as_ref()
        .and_then(|grid| host_grid_colors(grid, &prepared.prepared_map.spawns, outdoor_model_lighting));
    world.light_grid = light_colors.map(|colors| uniform_light_grid(colors, sun as u32));
    world.static_model_meshes.clear();
    world.static_model_instances.clear();
    world.script_model_instances.clear();
    world.script_brush_models.clear();
    world.map_use_triggers.clear();
    world.flag_descriptors.clear();
    world.script_structs.clear();
    world.dyn_ents = Default::default();
    world.smodel_lighting_samples.clear();
    world.fx_glass = None;
    world.intermission_view = Some(IntermissionView {
        origin: [-1400.0, -1400.0, 520.0],
        angles: [18.0, 45.0, 0.0],
    });
    world.min = min;
    world.max = max;
    let mid = [0, 1, 2].map(|axis| (min[axis] + max[axis]) * 0.5);
    let half = [0, 1, 2].map(|axis| (max[axis] - min[axis]) * 0.5);
    world.world_bounds = Some([mid[0], mid[1], mid[2], half[0], half[1], half[2]]);
    world.draw = Some(draw);

    let map = &mut prepared.prepared_map;
    map.facts.minimap_corners = None;
    map.facts.north_yaw = None;
    map.facts.compass = Default::default();
    map.spawns = spawns;
}

/// The host's own spawn points inside the pieces (deathmatch ones, else any),
/// moved with them.
fn pieces_spawns(host: &[SpawnPoint], pieces: &[layout::Piece]) -> Vec<layout::Spawn> {
    let pick = |class: &str| -> Vec<layout::Spawn> {
        host.iter()
            .filter(|s| s.classname.starts_with(class))
            .filter_map(|s| {
                let piece = pieces.iter().find(|p| p.contains(s.origin, 0.0))?;
                Some(layout::Spawn { origin: piece.moved(s.origin), yaw: s.angles[1], ..Default::default() })
            })
            .collect()
    };
    let dm = pick("mp_dm_spawn");
    if dm.is_empty() { pick("mp_") } else { dm }
}


/// Sample the host's light grid at chest height. Outdoor layouts use a
/// brighter representative row because the first host spawn can be indoors.
fn host_grid_colors(
    grid: &crate::model_lighting::OwnedLightGrid,
    spawns: &[SpawnPoint],
    outdoor: bool,
) -> Option<Vec<u8>> {
    let view = grid.view();
    let mut samples = spawns.iter().filter_map(|spawn| {
        let pos = [spawn.origin[0], spawn.origin[1], spawn.origin[2] + 48.0];
        asset_model::sample_light_grid(&view, pos)
            .ok()
            .filter(|sample| sample.sample_count > 0)
            .map(|sample| sample.colors)
    });
    let first = samples.next()?;
    if !outdoor {
        return Some(first.to_vec());
    }
    let brightness = |colors: &[u8]| colors.iter().map(|&c| u32::from(c)).sum::<u32>() / colors.len() as u32;
    let mut rows: Vec<_> = std::iter::once(first).chain(samples)
        .map(|colors| (brightness(&colors), colors))
        .collect();
    rows.sort_unstable_by_key(|(level, _)| *level);
    let (level, colors) = rows[rows.len() * 3 / 4];
    let first_level = brightness(&first);
    let (level, colors) = if level < first_level { (first_level, first) } else { (level, colors) };
    let filled: Vec<_> = colors.iter().map(|&channel| fill_dark_channel(channel, 176, 0.65)).collect();
    diag::info!(World, "sandbox: outdoor model lighting, host first={} selected={level} filled={}",
        first_level, brightness(&filled));
    Some(filled)
}

fn fill_dark_channel(channel: u8, target: u8, strength: f32) -> u8 {
    channel + (f32::from(target.saturating_sub(channel)) * strength).round() as u8
}

/// A grid with no rows: every lookup falls outside it and takes the default
/// entry, lit by the sun. Both colour rows are the same so either default
/// index reads the host's open-air colours.
fn uniform_light_grid(colors: Vec<u8>, sun: u32) -> crate::model_lighting::OwnedLightGrid {
    let mut rows = colors.clone();
    rows.extend_from_slice(&colors);
    crate::model_lighting::OwnedLightGrid {
        volume: None,
        mins: [0; 3],
        maxs: [0; 3],
        row_axis: 0,
        col_axis: 1,
        color_count: 2,
        has_light_regions: false,
        sun_primary_light_index: sun,
        row_data_start: lighting_iw4::LIGHT_GRID_ROW_ABSENT.to_le_bytes().to_vec(),
        raw_row_data: Vec::new(),
        entries: vec![0, 0, sun as u8, 0],
        colors: rows,
        color_encoding: crate::model_lighting::LightGridColorEncoding::Rgb8,
    }
}

fn surface_flags(
    look: &str,
    style: &SurfaceStyle,
    clip_materials: &[ClipMapMaterial],
    names: &MaterialNames,
) -> u32 {
    let name = names.name(style.material);
    let bare = name.strip_prefix("wc/").unwrap_or(&name);
    clip_materials
        .iter()
        .find(|material| material.name == bare)
        .map_or_else(
            || layout::look_surface_flags(look),
            |material| material.surface_flags,
        )
}

struct MaterialNames {
    names: Vec<Option<String>>,
    sort_keys: Vec<u8>,
}

impl MaterialNames {
    fn new(prepared: &PreparedMatch) -> Self {
        let population = &prepared.materials.population;
        let rows: Vec<_> = prepared
            .materials
            .map_ids
            .iter()
            .map(|row| row.and_then(|row| population.materials.get(row)))
            .collect();
        Self {
            names: rows
                .iter()
                .map(|m| m.map(|m| m.name.as_str().to_owned()))
                .collect(),
            sort_keys: rows.iter().map(|m| m.map_or(0, |m| m.sort_key)).collect(),
        }
    }

    fn local(&self, name: &str) -> Option<usize> {
        self.names
            .iter()
            .position(|candidate| candidate.as_deref() == Some(name))
    }

    fn locals_with_prefix(&self, prefix: &str) -> Vec<usize> {
        self.names
            .iter()
            .enumerate()
            .filter(|(_, name)| name.as_deref().is_some_and(|n| n.starts_with(prefix)))
            .map(|(local, _)| local)
            .collect()
    }

    fn name(&self, local: usize) -> String {
        self.names
            .get(local)
            .cloned()
            .flatten()
            .unwrap_or_else(|| format!("#{local}"))
    }
}

fn style_for(host: &WorldDraw, names: &MaterialNames, material: usize, sun: u8) -> SurfaceStyle {
    let surfaces: Vec<usize> = (0..host.surface_materials.len())
        .filter(|&s| host.surface_materials[s] == Some(material))
        .collect();
    let lightmapped = surfaces
        .iter()
        .any(|&s| host.surface_lightmapped.get(s).copied().unwrap_or(false));
    let reflection_probe = most_common(
        surfaces
            .iter()
            .filter_map(|&s| host.surface_reflection_probes.get(s).copied()),
    )
    .unwrap_or(0);
    let host_primary = most_common(
        surfaces
            .iter()
            .filter_map(|&s| host.surface_primary_lights.get(s).copied()),
    )
    .unwrap_or(0);
    SurfaceStyle {
        material,
        sort_key: names.sort_keys.get(material).copied().unwrap_or(0),
        lightmapped,
        primary_light: if lightmapped {
            sun
        } else {
            host_primary.min(sun)
        },
        reflection_probe,
        // A host surface stretched along a strip (a road, a trim) reads as a
        // huge span; keep it to what reads as the material on a block.
        texture_span: texture_span(host, &surfaces)
            .unwrap_or(256.0)
            .clamp(32.0, 512.0),
        casts_sun_shadow: true,
        // Drawn by the host in its transparent range: glass, water.
        trans: surfaces.iter().any(|&s| {
            host.dpvs.camera_ranges.iter().any(|range| {
                range.kind == asset_world::CameraRangeKind::LitTrans
                    && (range.begin..range.end).contains(&(s as u32))
            })
        }),
    }
}

/// The host's water: the world material named for water that its own world
/// draws most, else any material named for water.
fn water_material(host: &WorldDraw, names: &MaterialNames) -> Option<usize> {
    let candidates: Vec<usize> = (0..names.names.len())
        .filter(|&local| {
            names.names[local].as_deref().is_some_and(|name| {
                let name = name.to_ascii_lowercase();
                name.contains("water")
                    && ![
                        "splash", "drip", "fx", "decal", "bottle", "jug", "tower", "heater",
                    ]
                    .iter()
                    .any(|not| name.contains(not))
            })
        })
        .collect();
    let used = |local: usize| {
        host.surface_materials
            .iter()
            .filter(|m| **m == Some(local))
            .count()
    };
    let best = candidates.iter().copied().max_by_key(|&local| used(local));
    diag::info!(
        World,
        "sandbox: water candidates {:?} -> {:?}",
        candidates
            .iter()
            .map(|&local| (names.name(local), used(local)))
            .collect::<Vec<_>>(),
        best.map(|local| names.name(local))
    );
    best
}

fn most_common(values: impl Iterator<Item = u8>) -> Option<u8> {
    let mut counts = [0usize; 256];
    for value in values {
        counts[usize::from(value)] += 1;
    }
    counts
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .max_by_key(|(_, n)| **n)
        .map(|(value, _)| value as u8)
}

/// World units per texture repeat, as the host lays this material out.
fn texture_span(host: &WorldDraw, surfaces: &[usize]) -> Option<f32> {
    let mut spans = Vec::new();
    for &surface in surfaces.iter().take(64) {
        let (start, count) = host.surface_index_ranges[surface];
        let Some(indices) = host
            .packed_indices
            .get(start as usize..(start + count) as usize)
        else {
            continue;
        };
        for tri in indices.as_chunks::<3>().0.iter().take(16) {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2])] {
                let (pa, pb) = (host.positions[a as usize], host.positions[b as usize]);
                let (ua, ub) = (host.texture_uvs[a as usize], host.texture_uvs[b as usize]);
                let world =
                    ((pb[0] - pa[0]).powi(2) + (pb[1] - pa[1]).powi(2) + (pb[2] - pa[2]).powi(2))
                        .sqrt();
                let uv = ((ub[0] - ua[0]).powi(2) + (ub[1] - ua[1]).powi(2)).sqrt();
                if world > 8.0 && uv > 1.0e-3 {
                    spans.push(world / uv);
                }
            }
        }
    }
    spans.sort_by(f32::total_cmp);
    spans.get(spans.len() / 2).copied()
}

pub(crate) fn largest_flat_material(host: &WorldDraw) -> Option<usize> {
    let mut area: HashMap<usize, f32> = HashMap::new();
    for (surface, &(start, count)) in host.surface_index_ranges.iter().enumerate() {
        if !host
            .surface_lightmapped
            .get(surface)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        let Some(material) = host.surface_materials.get(surface).copied().flatten() else {
            continue;
        };
        let Some(indices) = host
            .packed_indices
            .get(start as usize..(start + count) as usize)
        else {
            continue;
        };
        for tri in indices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| host.positions[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 0.0 && n[2].abs() / len > 0.9 {
                *area.entry(material).or_default() += len * 0.5;
            }
        }
    }
    area.into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(material, _)| material)
}

/// Whether the host's front faces wind counter-clockwise around their normal.
fn front_winding(host: &WorldDraw) -> bool {
    let mut votes = 0i64;
    for tri in host.packed_indices.as_chunks::<3>().0.iter().take(20_000) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| i as usize);
        let n = cross(
            sub(host.positions[b], host.positions[a]),
            sub(host.positions[c], host.positions[a]),
        );
        let normal = host.normals[a];
        let d = n[0] * normal[0] + n[1] * normal[1] + n[2] * normal[2];
        votes += if d > 0.0 { 1 } else { -1 };
    }
    diag::info!(World, "sandbox: host winding votes {votes}");
    votes >= 0
}

/// The host's baked light on open, sunlit ground of `material`: the median
/// texel under its vertices where the sun mask is nearly full (any material
/// when `None`).
fn sample_open_ground(host: &WorldDraw, material: Option<usize>, sun: u8) -> Option<LightmapTexel> {
    let pages = host.lightmap.as_ref().ok()?;
    let mut ambient: [Vec<u8>; 4] = Default::default();
    let mut directional: [Vec<u8>; 4] = Default::default();
    let mut masks = Vec::new();
    for (surface, &(start, count)) in host.surface_index_ranges.iter().enumerate() {
        if material.is_some() && host.surface_materials.get(surface).copied().flatten() != material
        {
            continue;
        }
        if !host
            .surface_lightmapped
            .get(surface)
            .copied()
            .unwrap_or(false)
            || host.surface_primary_lights.get(surface).copied() != Some(sun)
        {
            continue;
        }
        let page = host
            .surface_lightmap_indices
            .get(surface)
            .and_then(|&index| pages.get(usize::from(index)))
            .and_then(Option::as_ref);
        let Some(page) = page else {
            continue;
        };
        let Some(indices) = host
            .packed_indices
            .get(start as usize..(start + count) as usize)
        else {
            continue;
        };
        for &vertex in indices.iter().step_by(3) {
            let vertex = vertex as usize;
            if host.normals[vertex][2] < 0.9 {
                continue;
            }
            let uv = host.lightmap_uvs[vertex];
            let Some(mask) = texel(&page.sun_mask_image, page.sun_mask_size, uv, 1) else {
                continue;
            };
            if mask[0] < 230 {
                continue;
            }
            let (Some(a), Some(d)) = (
                texel(&page.ambient_image, page.ambient_size, uv, 4),
                texel(&page.directional_image, page.ambient_size, uv, 4),
            ) else {
                continue;
            };
            for c in 0..4 {
                ambient[c].push(a[c]);
                directional[c].push(d[c]);
            }
            masks.push(mask[0]);
        }
    }
    if masks.is_empty() {
        return None;
    }
    let median = |values: &mut Vec<u8>| {
        values.sort_unstable();
        values[values.len() / 2]
    };
    Some(LightmapTexel {
        ambient: [0, 1, 2, 3].map(|c| median(&mut ambient[c])),
        directional: [0, 1, 2, 3].map(|c| median(&mut directional[c])),
        sun_mask: median(&mut masks),
    })
}

fn texel(
    image: &bevy::prelude::Image,
    size: bevy::prelude::UVec2,
    uv: [f32; 2],
    stride: usize,
) -> Option<Vec<u8>> {
    let data = image.data.as_ref()?;
    if size.x == 0 || size.y == 0 || !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let x = ((uv[0].rem_euclid(1.0) * size.x as f32) as u32).min(size.x - 1);
    let y = ((uv[1].rem_euclid(1.0) * size.y as f32) as u32).min(size.y - 1);
    let at = (y as usize * size.x as usize + x as usize) * stride;
    data.get(at..at + stride).map(<[u8]>::to_vec)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

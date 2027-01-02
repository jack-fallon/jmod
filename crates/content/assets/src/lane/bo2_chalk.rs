//! The chalk outlines of what Black Ops 2's Zombies walls sell. The game draws
//! each as an effect: a flat picture cut from a sheet, standing on the wall.

use std::sync::Arc;

use fastfile_t6::{AssetType, LoadedAsset, ZoneLoad};

use super::bo2_effects::FX_COUNTS;
use super::{
    FX_EFFECT_DEF_ELEMS, FX_ELEM_DEF, FX_ELEM_TYPE, FX_ELEM_VIS_SAMPLES, FX_ELEM_VISUALS,
    decode_ptr, header_str, header_u32,
};

/// An oriented sprite, the kind an outline is.
const FLAT: u8 = 2;
/// Where a sprite's own numbers lie.
const ELEM_AT: [usize; 3] = [56, 64, 72];
const ELEM_CELL: usize = 173;
const ELEM_COLUMNS: usize = 176;
const ELEM_ROWS: usize = 177;
/// More elements than any of these effects has.
const MOST: u32 = 12;
const SAMPLE_SIZE: usize = 12;
/// Script models of these begin here, clear of the map's own.
const FIRST_ORDINAL: u32 = 62_000;

pub(super) struct Chalk<'z> {
    pub zone: &'z ZoneLoad,
    pub material: &'z LoadedAsset,
    /// The picture's middle: along the wall, off it, up.
    at: [f32; 3],
    /// From the middle to its edges.
    half: [f32; 2],
    /// Its corners on the sheet.
    sheet: [[f32; 2]; 2],
}

/// The effect a gun's outline goes by.
fn effect(gun: &str) -> &str {
    match gun.trim_end_matches("_zm") {
        "beretta93r" => "berreta93r",
        "bowie_knife" => "bowie",
        "rottweil72" => "olympia",
        "sticky_grenade" => "semtex",
        "svu" => "svuas",
        "tazer_knuckles" => "taseknuck",
        "ballista" | "mp44" | "c96" => "rifle",
        plain => plain,
    }
}

pub(super) fn find<'z>(zones: &[&'z ZoneLoad], gun: &str) -> Option<Chalk<'z>> {
    let wanted = format!("maps/zombie/fx_zmb_wall_buy_{}", effect(gun));
    zones.iter().find_map(|&zone| {
        let fx = zone.assets.iter().find(|a| {
            a.ty == AssetType::Fx && header_str(zone, &a.header, 0) == Some(wanted.as_str())
        })?;
        // The picture, not the glow some have before it.
        let first = decode_ptr(header_u32(&fx.header, FX_EFFECT_DEF_ELEMS)?)?;
        let many: u32 = (0..3)
            .map(|group| FX_COUNTS + group * 2)
            .map(|at| u32::from(fx.header[at]))
            .sum();
        let drawn = |elem| {
            let bytes = zone.blocks.bytes(elem, FX_ELEM_DEF as usize).ok()?;
            let material = zone.asset_in(fx, elem.at(FX_ELEM_VISUALS));
            let material = material.filter(|m| m.ty == AssetType::Material)?;
            let name = header_str(zone, &material.header, 0)?;
            (bytes[FX_ELEM_TYPE] == FLAT && name.contains("_wallbuy_")).then_some((elem, bytes))
        };
        let (elem, bytes) = (0..many.min(MOST)).find_map(|i| drawn(first.at(i * FX_ELEM_DEF)))?;
        let float = |b: &[u8], at: usize| Some(f32::from_bits(header_u32(b, at)?));
        let sample = decode_ptr(header_u32(bytes, FX_ELEM_VIS_SAMPLES)?)?;
        let sample = zone.blocks.bytes(sample, 48).ok()?;
        let (columns, rows) = (
            1u8 << (bytes[ELEM_COLUMNS] & 7),
            1u8 << (bytes[ELEM_ROWS] & 7),
        );
        let cell = bytes[ELEM_CELL];
        let (column, row) = (f32::from(cell % columns), f32::from(cell / columns % rows));
        let (columns, rows) = (f32::from(columns), f32::from(rows));
        Some(Chalk {
            zone,
            material: zone
                .asset_in(fx, elem.at(FX_ELEM_VISUALS))
                .filter(|m| m.ty == AssetType::Material)?,
            at: [
                float(bytes, ELEM_AT[0])?,
                float(bytes, ELEM_AT[1])?,
                float(bytes, ELEM_AT[2])?,
            ],
            half: [float(sample, SAMPLE_SIZE)?, float(sample, SAMPLE_SIZE + 4)?],
            sheet: [
                [column / columns, row / rows],
                [(column + 1.0) / columns, (row + 1.0) / rows],
            ],
        })
    })
}

/// What a map's walls are painted with where it has the outlines of its own,
/// as Origins does.
pub(super) fn is_painted(material: &str) -> bool {
    material.contains("_wallbuy_") && material.starts_with("wpc/")
}

/// Makes a model of `chalk`, and has it where `hangs` says, to be seen from
/// before the wall.
pub(super) fn draw(
    world: &mut crate::session_load::PreparedWorld,
    index: usize,
    gun: &str,
    chalk: &Chalk<'_>,
    material: Option<usize>,
    hangs: Option<([f32; 3], [f32; 3])>,
) {
    let Some(material) = material else {
        return;
    };
    let mut surface = asset_world::RigidSurface {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        packed: Vec::new(),
        material: Some(material),
    };
    let ([along, off, up], [wide, high]) = (chalk.at, chalk.half);
    let [[left, top], [right, bottom]] = chalk.sheet;
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let point = [along + x * wide, off + 0.5, up + z * high];
        let uv = [
            // Who looks at the wall has its left at their right hand.
            if x > 0.0 { left } else { right },
            if z > 0.0 { top } else { bottom },
        ];
        // Out of the wall.
        let normal = [0.0, 1.0, 0.0];
        surface.positions.push(point);
        surface.normals.push(normal);
        surface.uvs.push(uv);
        let mut packed = asset_model::pack_model_vertex(point, normal, uv);
        packed[16..20].copy_from_slice(&[255, 255, 255, 161]);
        surface.packed.push(packed);
    }
    // Wound as the models are: seen from before the wall, clockwise.
    surface.indices.extend([0, 1, 2, 0, 2, 3]);
    let name = match hangs {
        Some(_) => format!("zombie_chalk_{index}"),
        None => format!("zombie_chalk_{gun}"),
    };
    let Some(skel) = asset_world::rigid_skel_from_surfaces(&name, &[surface]) else {
        return;
    };
    let key = crate::MapXModelAssetKey(name.clone());
    world
        .map_xmodel_scene_assets
        .insert(key.clone(), crate::MapXModelSceneAsset::T5(Arc::new(skel)));
    let Some((origin, angles)) = hangs else {
        return;
    };
    let [pitch, yaw, roll] = angles.map(f32::to_radians);
    world
        .script_model_instances
        .push(crate::ScriptModelSceneInstance {
            id: crate::ScriptModelId::from_source_ordinal(FIRST_ORDINAL + index as u32),
            dobj_state: xmodel_runtime::DObjSemanticState::bind_pose(name, 1, 1),
            current_model: key,
            transform: bevy::prelude::Transform {
                translation: bevy::prelude::Vec3::from_array(origin),
                rotation: bevy::prelude::Quat::from_euler(
                    bevy::math::EulerRot::ZYX,
                    yaw,
                    pitch,
                    roll,
                ),
                scale: bevy::prelude::Vec3::ONE,
            },
            lighting_origin: origin,
            metadata: crate::ScriptModelMetadata::default(),
        });
}

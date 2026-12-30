//! The walls nobody sees that keep a Zombies match in its part of a Black
//! Ops 2 map, and those of a lift's cab: brushes that come with a model.

use fastfile_t6::{AssetType, Ptr, ZoneLoad};

use super::{decode_ptr, header_str, header_u32};

const PIECES: usize = 224;
const PIECE: u32 = 68;
const BRUSH: usize = 96;
/// Player and monster clip.
const STOPS: u32 = 0x0003_0000;

/// The brushes of the model `name`, stood at `at` and turned by `yaw`.
pub(super) fn brushes(
    zones: &[&ZoneLoad],
    name: &str,
    at: [f32; 3],
    yaw: f32,
) -> Vec<asset_world::ClipBrush> {
    zones
        .iter()
        .find_map(|zone| {
            let model = zone.assets.iter().find(|a| {
                a.ty == AssetType::XModel && header_str(zone, &a.header, 0) == Some(name)
            })?;
            read(zone, header_u32(&model.header, PIECES)?, at, yaw)
        })
        .unwrap_or_default()
}

fn read(
    zone: &ZoneLoad,
    pieces: u32,
    at: [f32; 3],
    yaw: f32,
) -> Option<Vec<asset_world::ClipBrush>> {
    let word = |p: Ptr| zone.blocks.u32_at(p).ok();
    let list = decode_ptr(word(decode_ptr(pieces)?)?)?;
    let first = decode_ptr(word(list.at(4))?)?;
    let mut out = Vec::new();
    for i in 0..word(list)? {
        let Some(brush) = decode_ptr(word(first.at(i * PIECE))?) else {
            continue;
        };
        let bytes = zone.blocks.bytes(brush, BRUSH).ok()?;
        let float = |bytes: &[u8], at: usize| header_u32(bytes, at).map(f32::from_bits);
        // A cab's fourth wall is its door, and that stands open.
        if yaw != 0.0 && float(bytes, 16)? <= -80.0 {
            continue;
        }
        let mut planes: Vec<[f32; 4]> = Vec::new();
        for axis in 0..3 {
            let mut normal = [0.0; 3];
            normal[axis] = 1.0;
            let [x, y, z] = normal;
            planes.push([x, y, z, float(bytes, 16 + axis * 4)?]);
            planes.push([-x, -y, -z, -float(bytes, axis * 4)?]);
        }
        for side in 0..header_u32(bytes, 28)? {
            let plane = decode_ptr(word(decode_ptr(header_u32(bytes, 32)?)?.at(side * 12))?)?;
            let plane = zone.blocks.bytes(plane, 16).ok()?;
            planes.push([
                float(plane, 0)?,
                float(plane, 4)?,
                float(plane, 8)?,
                float(plane, 12)?,
            ]);
        }
        let (sin, cos) = yaw.to_radians().sin_cos();
        for plane in &mut planes {
            let [x, y, z, d] = *plane;
            let (x, y) = (x * cos - y * sin, x * sin + y * cos);
            *plane = [x, y, z, d + x * at[0] + y * at[1] + z * at[2]];
        }
        out.push(asset_world::ClipBrush {
            contents: header_u32(bytes, 12)? & STOPS,
            plane_surface_flags: vec![0; planes.len()],
            planes,
            glass_encoded: 0,
        });
    }
    Some(out)
}

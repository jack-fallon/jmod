//! `BONE_DUMP=<text>`: an XModel's skeleton (names, parents, local
//! rotations and offsets, bind poses) or an XAnim's bone names, for every
//! asset whose name contains the text. Shared by `codol_iw4_probe` and
//! `iw4_zone_check` so CoD Online and MW2 models print alike.

use fastfile_iw4::{Ptr, ScriptStrings, XAnimPartsGeometry, ZoneStream};

pub fn wanted(name: &str) -> bool {
    std::env::var("BONE_DUMP").is_ok_and(|want| name.contains(&want))
}

fn bone_name(s: &ZoneStream<'_>, strings: &ScriptStrings, names: Option<Ptr>, i: usize) -> String {
    let id = names
        .and_then(|p| s.u16_at(p, i * 2).ok())
        .unwrap_or(u16::MAX);
    strings.get(s, id).unwrap_or("?").to_owned()
}

pub fn xanim(s: &ZoneStream<'_>, strings: &ScriptStrings, g: &XAnimPartsGeometry) {
    let Some(name) = g.name.and_then(|n| s.cstr(n).ok()) else {
        return;
    };
    if !wanted(name) {
        return;
    }
    let count = usize::from(g.bone_count[9]);
    let bones: Vec<String> = (0..count)
        .map(|i| bone_name(s, strings, g.names, i))
        .collect();
    // A checksum of each data array, to compare one clip across games.
    let sum = |p: Option<Ptr>, len: usize| -> u32 {
        let Some(p) = p else { return 0 };
        (0..len).fold(0u32, |h, i| {
            h.wrapping_mul(31)
                .wrapping_add(u32::from(s.u8_at(p, i).unwrap_or(0)))
        })
    };
    println!(
        "BONES xanim {name} frames={} flags={:#x} rate={} counts={:?} data byte={}#{:08x} short={}#{:08x} int={}#{:08x} rshort={}#{:08x} rbyte={}#{:08x} rint={}#{:08x} idx={}#{:08x} notify={} delta={:?}: {}",
        g.numframes,
        g.flags,
        g.framerate,
        g.bone_count,
        g.data_byte_count,
        sum(g.data_byte, g.data_byte_count),
        g.data_short_count,
        sum(g.data_short, g.data_short_count * 2),
        g.data_int_count,
        sum(g.data_int, g.data_int_count * 4),
        g.random_data_short_count,
        sum(g.random_data_short, g.random_data_short_count * 2),
        g.random_data_byte_count,
        sum(g.random_data_byte, g.random_data_byte_count),
        g.random_data_int_count,
        sum(g.random_data_int, g.random_data_int_count * 4),
        g.index_count,
        sum(
            g.indices,
            g.index_count * if g.indices_are_bytes { 1 } else { 2 }
        ),
        g.notify_count,
        g.delta_trans,
        bones.len()
    );
    println!("  bones {}", bones.join(" "));
    if std::env::var_os("BONE_DATA").is_some() {
        let shorts: Vec<i16> = (0..g.data_short_count)
            .map(|i| {
                g.data_short
                    .and_then(|p| s.i16_at(p, i * 2).ok())
                    .unwrap_or(0)
            })
            .collect();
        println!("  short {shorts:?}");
        let random: Vec<i16> = (0..g.random_data_short_count)
            .map(|i| g.random_data_short.and_then(|p| s.i16_at(p, i * 2).ok()).unwrap_or(0))
            .collect();
        println!("  rshort {random:?}");
        let ints: Vec<String> = (0..g.data_int_count)
            .map(|i| {
                let v = g
                    .data_int
                    .and_then(|p| s.u32_at(p, i * 4).ok())
                    .unwrap_or(0);
                format!("{v:08x}/{}", f32::from_bits(v))
            })
            .collect();
        println!("  int {}", ints.join(" "));
    }
}

pub fn xmodel(s: &ZoneStream<'_>, strings: &ScriptStrings) {
    let Some(g) = s.xmodel() else {
        return;
    };
    let Some(name) = g.name.and_then(|n| s.cstr(n).ok()) else {
        return;
    };
    if !wanted(name) {
        return;
    }
    println!(
        "BONES xmodel {name}: bones={} roots={} scale={}",
        g.num_bones, g.num_root_bones, g.scale
    );
    for i in 0..g.num_bones {
        let bone = bone_name(s, strings, g.bone_names, i);
        let child = i.checked_sub(g.num_root_bones);
        let parent = child
            .and_then(|c| g.parent_list.and_then(|p| s.u8_at(p, c).ok()))
            .map_or("-".to_owned(), |d| format!("-{d}"));
        let quat = child.and_then(|c| {
            let p = g.quats?;
            Some([0, 2, 4, 6].map(|o| s.i16_at(p, c * 8 + o).unwrap_or(0)))
        });
        let trans = child.and_then(|c| {
            let p = g.trans?;
            Some([0, 4, 8].map(|o| s.f32_at(p, c * 12 + o).unwrap_or(f32::NAN)))
        });
        let base = g.base_mat.map(|p| {
            [0, 4, 8, 12, 16, 20, 24, 28].map(|o| s.f32_at(p, i * 32 + o).unwrap_or(f32::NAN))
        });
        let part = g
            .part_classification
            .and_then(|p| s.u8_at(p, i).ok())
            .unwrap_or(0);
        println!(
            "  {i:3} {bone:28} parent{parent:4} class={part:3} quat={quat:?} trans={trans:?} base={base:?}"
        );
    }
    let Some(surfaces) = g.lod_xsurfaces[0] else {
        let file = g.lod_surface_names[0].and_then(|p| s.cstr(p).ok());
        println!("  lod0 surfaces not in the zone (file {file:?})");
        return;
    };
    let layout = s.xsurface_layout();
    for k in 0..usize::from(g.lod_numsurfs[0]).min(4) {
        let surf = surfaces.at(k * layout.stride);
        let verts = s.u16_at(surf, layout.vert_count).unwrap_or(0);
        let tris = s.u16_at(surf, layout.tri_count).unwrap_or(0);
        let lists = s.u32_at(surf, layout.vert_list_count).unwrap_or(0);
        let words: Vec<String> = (0..layout.stride / 4)
            .map(|w| format!("{:x}", s.u32_at(surf, w * 4).unwrap_or(0)))
            .collect();
        let first = match s.ptr_at(surf, layout.verts) {
            Ok(fastfile_iw4::ZonePtr::Offset(p)) => {
                let p = s.resolve_alias(p);
                (0..8)
                    .map(|w| format!("{:x}", s.u32_at(p, w * 4).unwrap_or(0)))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
            _ => "-".into(),
        };
        println!(
            "  surf {k}: verts={verts} tris={tris} lists={lists} words=[{}] v0=[{first}]",
            words.join(" ")
        );
    }
}

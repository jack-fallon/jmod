//! Streams a decoded CoD Online zone image (`.zone` from `codol_zone --out`)
//! through jmod's MW2 (IW4) loader, one asset at a time, and checks against
//! CoD Online's asset directory that each asset ends exactly where the next
//! one starts. Stops at the first asset whose MW2 layout does not fit.
//!
//! `cargo run -p fastfile_codol --example codol_iw4_probe -- [--game <dir>] <x.zone | x.ff>`
//!
//! With `--game` (the install, for its key) a `.ff` is decoded first.
//!
//! The stream runs in its CoD Online mode (`ZoneStream::set_codol`).

use std::sync::Mutex;

use fastfile_codol::{AssetType as CodolType, parse_image};

/// The last allocations, printed when an asset fails.
static TRACE: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());

fn trace(block: usize, cursor: usize, size: usize) {
    let mut t = TRACE.lock().unwrap();
    if t.len() >= 24 {
        t.remove(0);
    }
    t.push((block, cursor, size));
}

fn print_trace(start: usize) {
    for (block, cursor, size) in TRACE.lock().unwrap().iter() {
        println!(
            "    alloc block {block} at body+{:#x} size {size:#x}",
            cursor.wrapping_sub(start)
        );
    }
}
use fastfile_iw4::{
    AssetType, Iw4WireFormat, MAX_XFILE_COUNT, ZoneError, ZoneStream, load_asset_at,
    open_asset_table, parse_zone_header,
};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let game = args.iter().position(|a| a == "--game").map(|i| {
        let dir = args.remove(i + 1);
        args.remove(i);
        dir
    });
    let path = args
        .first()
        .expect("usage: codol_iw4_probe [--game <dir>] <x.zone | x.ff>");
    let mut codol = std::fs::read(path).unwrap();
    if let Some(game) = &game {
        let exe =
            std::fs::read(std::path::Path::new(game).join("codoMP_client_shipRetail.exe")).unwrap();
        let key = fastfile_codol::ZoneKey::find_in_exe(&exe).expect("zone key");
        codol = fastfile_codol::decode_zone(&codol, &key, Default::default()).unwrap();
    }
    let parsed = parse_image(&codol).unwrap();
    let count = parsed.assets.len();

    let image = codol.clone();
    let shift = 0usize;
    let header = parse_zone_header(&image).unwrap();
    let mut blocks: [Vec<u8>; MAX_XFILE_COUNT] =
        std::array::from_fn(|i| vec![0u8; header.block_size[i] as usize]);
    let mut insert_map = vec![0u8; ZoneStream::insert_map_len(&header)];
    let [b0, b1, b2, b3, b4, b5, b6, b7] = &mut blocks;
    let mut s = ZoneStream::new_with_format(
        &image,
        [b0, b1, b2, b3, b4, b5, b6, b7].map(|b| b.as_mut_slice()),
        &mut insert_map,
        Iw4WireFormat::X86,
    )
    .unwrap_or_else(|e| panic!("stream: {e:?}"));
    s.set_codol(true);
    s.set_alloc_trace(Some(trace));
    let table = open_asset_table(&mut s).unwrap_or_else(|e| panic!("asset table: {e:?}"));
    println!(
        "{path}: {count} assets, {} script strings",
        table.strings.count()
    );
    let mut done = 0usize;
    for (i, a) in parsed.assets.iter().enumerate() {
        let start = a.offset - shift;
        let end = start + a.body.len();
        let codol_name = CodolType::from_u32(a.type_id).map_or("?", CodolType::name);
        let label = format!(
            "#{i} {codol_name} ({} bytes{})",
            a.body.len(),
            match a.name() {
                Some(n) => format!(", {n}"),
                None => String::new(),
            }
        );
        if s.cursor() != start {
            println!(
                "{label}: stream at {:#x}, body starts {start:#x}",
                s.cursor()
            );
            break;
        }
        let result: Result<(), ZoneError> = match AssetType::from_u32(a.type_id) {
            Some(ty) => load_asset_at(&mut s, ty, table.slot(i).unwrap()),
            None => {
                match fastfile_iw4::load_codol_asset_at(&mut s, a.type_id, table.slot(i).unwrap()) {
                    Ok(true) => Ok(()),
                    Ok(false) => {
                        println!("{label}: no loader for CoD Online asset type {}", a.type_id);
                        break;
                    }
                    Err(e) => Err(e),
                }
            }
        };
        match result {
            Ok(()) if s.cursor() == end => done += 1,
            Ok(()) => {
                println!(
                    "{label}: MW2 layout read {} bytes of {} ({:+})",
                    s.cursor() - start,
                    a.body.len(),
                    s.cursor() as i64 - end as i64
                );
                print_trace(start);
                break;
            }
            Err(e) => {
                println!("{label}: error after {} bytes: {e:?}", s.cursor() - start);
                print_trace(start);
                break;
            }
        }
    }
    println!("{done} of {count} assets loaded with MW2 layouts");
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for a in &parsed.assets[..done] {
        let n = CodolType::from_u32(a.type_id).map_or("?", CodolType::name);
        match kinds.iter_mut().find(|k| k.0 == n) {
            Some(k) => k.1 += 1,
            None => kinds.push((n, 1)),
        }
    }
    println!("  ok: {kinds:?}");
}

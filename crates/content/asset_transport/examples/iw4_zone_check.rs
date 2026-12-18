//! Streams MW2 (IW4) zones through `fastfile_iw4`'s loader, every asset in
//! order, and reports how many load. A regression check for loader changes.
//!
//! `cargo run --release -p asset_transport --example iw4_zone_check -- <zone.ff>...`

use asset_transport::zone::{ZoneMemory, parse_zone_image};
use fastfile_iw4::{load_asset_at, open_asset_table, parse_zone_header};

fn main() {
    let mut failed = 0;
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let image = match parse_zone_image(&bytes) {
            Ok(image) => image,
            Err(e) => {
                println!("{path}: not an IW4 zone image: {e:?}");
                failed += 1;
                continue;
            }
        };
        let header = parse_zone_header(&image.bytes).unwrap();
        let mut memory = ZoneMemory::for_header(&header);
        let mut s = memory.stream(&image.bytes).unwrap();
        let table = open_asset_table(&mut s).unwrap();
        let mut loaded = 0;
        let mut error = None;
        for i in 0..table.count() {
            let ty = match table.kind(&s, i) {
                Ok(ty) => ty,
                Err(e) => {
                    error = Some(format!("#{i}: {e:?}"));
                    break;
                }
            };
            if let Err(e) = load_asset_at(&mut s, ty, table.slot(i).unwrap()) {
                error = Some(format!("#{i} {ty:?}: {e:?}"));
                break;
            }
            loaded += 1;
        }
        let end = if s.cursor() == image.bytes.len() {
            "stream fully read"
        } else {
            "stream NOT at end"
        };
        println!(
            "{path}: {loaded} of {} assets, {end}{}",
            table.count(),
            error.map(|e| format!(", {e}")).unwrap_or_default()
        );
        if loaded != table.count() || s.cursor() != image.bytes.len() {
            failed += 1;
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}

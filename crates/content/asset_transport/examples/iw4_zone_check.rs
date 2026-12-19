//! Streams MW2 (IW4) zones through `fastfile_iw4`'s loader, every asset in
//! order, and reports how many load. A regression check for loader changes.
//!
//! `cargo run --release -p asset_transport --example iw4_zone_check -- <zone.ff>... [--dump <dir>]`

use asset_transport::zone::{ZoneMemory, parse_zone_image};
use fastfile_iw4::{load_asset_at, open_asset_table, parse_zone_header};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--dump <dir>` also writes each decoded zone image there, for inspection.
    let dump = args.iter().position(|a| a == "--dump").map(|i| {
        let dir = args.remove(i + 1);
        args.remove(i);
        std::path::PathBuf::from(dir)
    });
    let mut failed = 0;
    for path in args {
        let bytes = std::fs::read(&path).unwrap();
        let image = match parse_zone_image(&bytes) {
            Ok(image) => image,
            Err(e) => {
                println!("{path}: not an IW4 zone image: {e:?}");
                failed += 1;
                continue;
            }
        };
        if let Some(dir) = &dump {
            let name = std::path::Path::new(&path)
                .file_stem()
                .unwrap()
                .to_string_lossy();
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.mw2zone")), &image.bytes).unwrap();
        }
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
            if ty == fastfile_iw4::AssetType::TechniqueSet
                && std::env::var_os("TECH_DUMP").is_some()
            {
                dump_techset(&s);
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
            match error {
                Some(e) => format!(", {e}"),
                None => String::new(),
            }
        );
        if loaded != table.count() || s.cursor() != image.bytes.len() {
            failed += 1;
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}

/// `TECH_DUMP=1`: one line per technique argument of the set just loaded:
/// set, technique slot, pass, type, destination register, code constant.
fn dump_techset(s: &fastfile_iw4::ZoneStream<'_>) {
    let (Some(set), Some(graph)) = (s.latest_technique_set(), s.latest_technique_graph()) else {
        return;
    };
    let Some(name) = set.name.and_then(|p| s.cstr(p).ok()) else {
        return;
    };
    for row in &graph.rows[..graph.row_count as usize] {
        let start = row.argument_start as usize;
        for arg in graph
            .arguments
            .iter()
            .skip(start)
            .take(row.argument_count as usize)
        {
            let r = arg.raw;
            let ty = u16::from_le_bytes([r[0], r[1]]);
            let dest = u16::from_le_bytes([r[2], r[3]]);
            let code = u16::from_le_bytes([r[4], r[5]]);
            println!(
                "TECH {name} {} {} {ty} {dest} {code} {} {}",
                row.tech_slot, row.pass_index, r[6], r[7]
            );
        }
    }
}

//! Lists the asset directory of decoded CoD Online zone images (`.zone`
//! files written by the `codol_zone` example).
//!
//! `cargo run -p fastfile_codol --example codol_assets -- <x.zone>... [--peek <type name>]`

use std::collections::BTreeMap;

use fastfile_codol::{AssetType, parse_image};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let peek = args.iter().position(|a| a == "--peek").map(|i| {
        let t = args.remove(i + 1);
        args.remove(i);
        t
    });
    for path in &args {
        let bytes = std::fs::read(path).unwrap();
        let image = match parse_image(&bytes) {
            Ok(image) => image,
            Err(e) => {
                println!("{path}: FAILED {e}");
                continue;
            }
        };
        println!(
            "{path}: blocks {:x?}, {} script strings, {} assets",
            image.block_size,
            image.script_strings.len(),
            image.assets.len()
        );
        let mut counts: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for a in &image.assets {
            let c = counts.entry(a.type_id).or_default();
            c.0 += 1;
            c.1 += a.body.len();
        }
        for (t, (n, bytes)) in counts {
            let name = AssetType::from_u32(t).map_or("?", AssetType::name);
            println!("  {t:>3} {name:<18} {n:>6} assets {:>10} bytes", bytes);
        }
        if let Some(peek) = &peek {
            for a in image
                .assets
                .iter()
                .filter(|a| a.asset_type().is_some_and(|t| t.name() == peek))
                .take(6)
            {
                let head = &a.body[..a.body.len().min(96)];
                let text: String = head
                    .iter()
                    .map(|&b| if b.is_ascii_graphic() { b as char } else { '.' })
                    .collect();
                println!(
                    "  {} bytes: {:02x?}\n    {text}",
                    a.body.len(),
                    &head[..head.len().min(48)]
                );
            }
        }
    }
}

//! Decodes CoD Online zones for inspection.
//!
//! `cargo run -p fastfile_codol --example codol_zone -- <game folder> <zone.ff>... [--out <dir>]`
//!
//! Prints each zone's header, encoded and decoded sizes and the first bytes of
//! its zone image; with `--out`, writes `<name>.zone` there. With
//! `--entities <dir>`, writes only a map's entity text, as `<name>.ents`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use fastfile_codol::{DecodeOptions, ZoneKey, decode_zone, parse_header, parse_image};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.iter().position(|a| a == "--out").map(|i| {
        let dir = PathBuf::from(args.remove(i + 1));
        args.remove(i);
        dir
    });
    let entities = args.iter().position(|a| a == "--entities").map(|i| {
        let dir = PathBuf::from(args.remove(i + 1));
        args.remove(i);
        dir
    });
    let [game, zones @ ..] = args.as_slice() else {
        eprintln!("usage: codol_zone <game folder> <zone.ff>... [--out <dir>]");
        std::process::exit(2);
    };
    let exe = Path::new(game).join("codoMP_client_shipRetail.exe");
    let exe = std::fs::read(&exe).unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
    let key = ZoneKey::find_in_exe(&exe).expect("no zone key in the exe");
    let mut failed = 0;
    for zone in zones {
        let bytes = std::fs::read(zone).unwrap_or_else(|e| panic!("{zone}: {e}"));
        let started = Instant::now();
        match parse_header(&bytes)
            .and_then(|h| decode_zone(&bytes, &key, DecodeOptions::default()).map(|z| (h, z)))
        {
            Ok((header, image)) => {
                let directory = match parse_image(&image) {
                    Ok(parsed) => format!("{} assets", parsed.assets.len()),
                    Err(e) => {
                        failed += 1;
                        format!("DIRECTORY FAILED {e}")
                    }
                };
                println!("{zone}: {directory}");
                println!(
                    "{zone}: {:?} flag {} -> {} bytes ({} ms); head {:02x?}",
                    header.signing,
                    header.flag,
                    image.len(),
                    started.elapsed().as_millis(),
                    &image[..image.len().min(48)]
                );
                if let Some(dir) = &entities
                    && let Some(text) = entity_text(&image)
                {
                    let name = Path::new(zone).file_stem().unwrap().to_string_lossy();
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(dir.join(format!("{name}.ents")), text).unwrap();
                }
                if let Some(dir) = &out {
                    let name = Path::new(zone).file_stem().unwrap().to_string_lossy();
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(dir.join(format!("{name}.zone")), &image).unwrap();
                }
            }
            Err(e) => {
                failed += 1;
                println!("{zone}: FAILED {e}");
            }
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}

/// The string holding a map's entities: the one around its `worldspawn`.
fn entity_text(image: &[u8]) -> Option<&[u8]> {
    let mark = b"\"worldspawn\"";
    let at = image.windows(mark.len()).position(|w| w == mark)?;
    let start = image[..at].iter().rposition(|b| *b == 0).map_or(0, |i| i + 1);
    let end = image[at..].iter().position(|b| *b == 0)? + at;
    Some(&image[start..end])
}

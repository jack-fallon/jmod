//! Lists (and optionally extracts) CoD Online `.iwd` packs.
//!
//! `cargo run -p fastfile_codol --example codol_iwd -- <game folder> <pack.iwd>... [--out <dir>] [--check]`
//!
//! `--check` reads every entry (decrypt, inflate, CRC); `--out` also writes them.

use std::path::{Path, PathBuf};
use std::time::Instant;

use fastfile_codol::{Iwd, IwdKey, ZoneKey};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let check = args
        .iter()
        .position(|a| a == "--check")
        .map(|i| args.remove(i))
        .is_some();
    let out = args.iter().position(|a| a == "--out").map(|i| {
        let dir = PathBuf::from(args.remove(i + 1));
        args.remove(i);
        dir
    });
    let [game, packs @ ..] = args.as_slice() else {
        eprintln!("usage: codol_iwd <game folder> <pack.iwd>... [--out <dir>] [--check] (IWD_LIST=1 lists every entry)");
        std::process::exit(2);
    };
    let exe = std::fs::read(Path::new(game).join("codoMP_client_shipRetail.exe")).expect("exe");
    let started = Instant::now();
    let zone_key = ZoneKey::find_in_exe(&exe).expect("no zone key in the exe");
    let key = IwdKey::find_in_exe(&exe, &zone_key).expect("no IWD key in the exe");
    println!("keys found in {} ms", started.elapsed().as_millis());
    let mut failed = 0;
    for pack in packs {
        let bytes = std::fs::read(pack).unwrap();
        let iwd = match Iwd::open(&bytes, pack, Some(&key)) {
            Ok(iwd) => iwd,
            Err(e) => {
                println!("{pack}: FAILED {e}");
                failed += 1;
                continue;
            }
        };
        println!(
            "{pack}: {} entries, encrypted {}",
            iwd.entries.len(),
            iwd.is_encrypted()
        );
        let shown = if std::env::var_os("IWD_LIST").is_some() { usize::MAX } else { 5 };
        for e in iwd.entries.iter().take(shown) {
            println!("  {} ({} -> {} bytes)", e.name, e.compressed_size, e.size);
        }
        if check || out.is_some() {
            let (mut ok, mut bad) = (0, 0);
            for e in &iwd.entries {
                match iwd.read(e) {
                    Ok(data) => {
                        ok += 1;
                        if let Some(dir) = &out {
                            let path = dir.join(&e.name);
                            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                            std::fs::write(path, data).unwrap();
                        }
                    }
                    Err(err) => {
                        bad += 1;
                        if bad <= 3 {
                            println!("  FAILED {err}");
                        }
                    }
                }
            }
            println!("  read {ok} ok, {bad} failed");
            failed += bad;
        }
    }
    std::process::exit(if failed > 0 { 1 } else { 0 });
}

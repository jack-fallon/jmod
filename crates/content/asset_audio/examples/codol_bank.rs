//! Composes a sound bank over a CoD Online map zone (MW2's and the other
//! games' common sounds, then the map's) and reports whether the map's
//! aliases bind to a loaded or streamed sound. The zone is read on its own
//! here, so its sounds are tagged `codol` (a match walk keeps them under
//! `iw4`). `codol_bank <games root> <map zone.ff> [alias...]`.

use asset_audio::{AssetNamespace, GamesRoot};

fn main() {
    let mut args = std::env::args().skip(1);
    let games = GamesRoot(args.next().expect("games root").into());
    let zone: std::path::PathBuf = args.next().expect("map zone").into();
    let aliases: Vec<String> = args.collect();
    let map = asset_audio::load_sound_catalog(&zone);
    let map_names: Vec<String> = map
        .as_ref()
        .map(|c| c.sounds.iter().map(|s| s.name.clone()).collect())
        .unwrap_or_else(|_| Vec::new());
    let sources = asset_audio::gather_sound_sources(&games, &zone);
    let stem = zone
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let bank = asset_audio::compose_sound_bank(sources, &stem, AssetNamespace::Codol, map);
    let wanted = if aliases.is_empty() {
        map_names
    } else {
        aliases
    };
    let mut bound = 0;
    for alias in &wanted {
        let Some(sound) = bank.catalog.sound_in(AssetNamespace::Codol, alias) else {
            println!("{alias}: not in the bank under codol");
            continue;
        };
        let rows = sound.aliases.len();
        let loaded = sound
            .aliases
            .iter()
            .filter(|a| a.loaded.bound_index().is_some())
            .count();
        let streamed = sound
            .aliases
            .iter()
            .filter(|a| a.streamed.is_some())
            .count();
        if loaded + streamed > 0 {
            bound += 1;
        }
        println!("{alias}: {rows} rows, {loaded} bound loaded, {streamed} streamed");
    }
    println!("{bound} of {} aliases have a clip", wanted.len());
}

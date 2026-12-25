use std::path::PathBuf;

use assets::{ensure_artifacts_dir, games_root_from_env};

#[global_allocator]
static PROCESS_ALLOCATOR: diag::ProcessCountingAllocator = diag::ProcessCountingAllocator;

fn main() {
    #[cfg(feature = "heap_profile")]
    diag::heap_profile::start();
    diag::adopt_legacy_env();
    // `jmod-game --migrate-home <old iw4l-artifacts>`: the Mac launcher moves an
    // old install's files into the jmod folder (the working folder) and quits.
    let mut argv = std::env::args().skip(1);
    if argv.next().as_deref() == Some("--migrate-home") {
        let legacy = argv.next().map_or_else(|| PathBuf::from(diag::home::LEGACY_DATA), PathBuf::from);
        migrate_home(&legacy);
        return;
    }
    editor_launch();
    bootstrap::bench::arm();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(zone) = std::env::var_os("JMOD_EDITOR_ZONE").and_then(|z| z.into_string().ok())
        && args.first().map(String::as_str) == Some("editor")
    {
        let rest: Vec<String> = args.iter().skip(1).skip_while(|a| !a.starts_with('-')).cloned().collect();
        args = ["map".to_owned(), zone].into_iter().chain(rest).collect();
    }
    {
        // Derive the skateboard and rig when the Skate 3 data is configured
        // in `.env`.
        assets::load_dotenv();
        if let Some(skate) = std::env::var_os("JMOD_SKATE_ASSETS")
            && let Err(e) = assets::skate_board::ensure(std::path::Path::new(&skate))
        {
            eprintln!("Could not prepare the skateboard: {e}");
        }
    }
    let moved = migrate_home(std::path::Path::new(diag::home::LEGACY_DATA));
    let artifacts = ensure_artifacts_dir().unwrap_or_else(|e| diag::exit_launch_error(&e));
    announce_log(diag::init_log(&artifacts));
    if moved > 0 {
        diag::info!(World, "jmod folder: moved {moved} old files and folders into place");
    }
    let (mode, acceptance) =
        bootstrap::parse_cli(args.into_iter()).unwrap_or_else(|e| diag::exit_launch_error(&e));
    let games = games_root_from_env().unwrap_or_else(|e| diag::exit_launch_error(&e));
    bootstrap::launch(games, artifacts, mode, acceptance);
}

/// `jmod-game editor [map]`: a Sandbox match on that map (Flat Grass by default)
/// with the map editor open. Rewritten to `map <zone>` before anything else
/// runs, so the rest of the launch is the usual one.
fn editor_launch() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("editor") {
        return;
    }
    let map = args.next().filter(|m| !m.starts_with('-')).unwrap_or_else(|| "flatgrass".into());
    let map = map.strip_prefix("sandbox_").unwrap_or(&map).to_owned();
    // A retail map with no sandbox map of that name: edit the map itself.
    let sandbox = assets::sandbox::layout::builtin(&map).is_some() || assets::sandbox::layout::sandbox_map_path(&map).exists();
    let other_game = map
        .split_once(':')
        .is_some_and(|(game, m)| (game == "iw4" || assets::sandbox::in_place::OTHER_GAMES.contains(&game)) && m.starts_with("mp_"));
    let zone = if !sandbox && (map.starts_with("mp_") || map.starts_with("nx_") || map.starts_with("nx1:") || other_game) {
        map.clone()
    } else {
        assets::sandbox::layout::sandbox_zone_for_map(&map)
    };
    // Set while the process is still one thread.
    unsafe {
        std::env::set_var("JMOD_GAMETYPE", "sandbox");
        std::env::set_var("JMOD_EDITOR", "1");
        std::env::set_var("JMOD_EDITOR_ZONE", zone);
        // Editing needs no other games' guns: MW3's and BO2's weapon
        // bundles are most of a map's load with every game on. Test and Play
        // windows get them back (`JMOD_EDITOR_GUNS_OFF`).
        for key in ["JMOD_IW5_WEAPONS", "JMOD_T6_WEAPONS"] {
            if std::env::var_os("JMOD_MASTER_HOST_NAME").is_none() && std::env::var_os(key).is_none() {
                std::env::set_var(key, "0");
                std::env::set_var("JMOD_EDITOR_GUNS_OFF", "1");
            }
        }
    }
}

/// Public Alpha 1 kept everything in one `iw4l-artifacts` folder and the
/// settings in `~/.config/iw4l`. Moves the folder into the jmod folder's
/// layout (`diag::home`) and copies the settings file over once.
fn migrate_home(legacy: &std::path::Path) -> usize {
    let mut moved = 0;
    if legacy.is_dir() {
        moved += assets::sandbox::layout::migrate_sandbox_maps_from(&legacy.join("sandbox").join("maps"));
        moved += diag::home::migrate_legacy(legacy, std::path::Path::new(""));
    }
    let settings = diag::home::settings().join("settings.cfg");
    if std::env::var_os("JMOD_SETTINGS_PATH").is_none() && !settings.exists()
        && let Some(home) = std::env::var_os("HOME")
    {
        let name = if diag::edition::is_future_warfare() { "future-warfare-settings.cfg" } else { "settings.cfg" };
        let old = PathBuf::from(home).join(".config/iw4l").join(name);
        if old.is_file() {
            let _ = std::fs::create_dir_all(diag::home::settings());
            moved += usize::from(std::fs::copy(&old, &settings).is_ok());
        }
    }
    moved
}

fn announce_log(path: PathBuf) {
    diag::announce_log_stdout(&path, diag::latest_log_path().as_deref());
    diag::info!(Launch, "log: {}", path.display());
}

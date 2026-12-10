use std::path::PathBuf;

use assets::{ensure_artifacts_dir, games_root_from_env};

#[cfg(windows)]
mod first_run;

#[global_allocator]
static PROCESS_ALLOCATOR: diag::ProcessCountingAllocator = diag::ProcessCountingAllocator;

fn main() {
    editor_launch();
    bootstrap::bench::arm();
    prepare_process_root().unwrap_or_else(|e| {
        diag::exit_launch_error(&e);
    });
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(zone) = std::env::var_os("IW4L_EDITOR_ZONE").and_then(|z| z.into_string().ok())
        && args.first().map(String::as_str) == Some("editor")
    {
        let rest: Vec<String> = args.iter().skip(1).skip_while(|a| !a.starts_with('-')).cloned().collect();
        args = ["map".to_owned(), zone].into_iter().chain(rest).collect();
    }
    #[cfg(windows)]
    {
        // Also for a shortcut that names a map, so it works on first launch.
        first_run::prepare().unwrap_or_else(|e| first_run::fail(&e));
        if args.is_empty() {
            args.push("menu".into());
        }
    }
    #[cfg(not(windows))]
    {
        // The Windows first-run flow derives the board and rig; do the same
        // here when the Skate 3 data is configured in `.env`.
        assets::load_dotenv();
        if let Some(skate) = std::env::var_os("IW4L_SKATE_ASSETS")
            && let Err(e) = assets::skate_board::ensure(std::path::Path::new(&skate))
        {
            eprintln!("Could not prepare the skateboard: {e}");
        }
    }
    let artifacts = ensure_artifacts_dir().unwrap_or_else(|e| diag::exit_launch_error(&e));
    announce_log(diag::init_log(&artifacts));
    // Map packs handed to the launcher (or dropped in the packs folder).
    let (imported, failed) = assets::sandbox::pack::import_new();
    for name in imported {
        diag::info!(World, "map pack: imported `{name}`");
    }
    for line in failed {
        diag::warn!(World, "map pack: {line}");
    }
    let (mode, acceptance) =
        bootstrap::parse_cli(args.into_iter()).unwrap_or_else(|e| diag::exit_launch_error(&e));
    let games = games_root_from_env().unwrap_or_else(|e| diag::exit_launch_error(&e));
    bootstrap::launch(games, artifacts, mode, acceptance);
}

/// `iw4l editor [map]`: a Sandbox match on that map (Flat Grass by default)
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
        std::env::set_var("IW4L_GAMETYPE", "sandbox");
        std::env::set_var("IW4L_EDITOR", "1");
        std::env::set_var("IW4L_EDITOR_ZONE", zone);
        // Editing needs no other games' guns: MW3's and BO2's weapon
        // bundles are most of a map's load with every game on. Test and Play
        // windows get them back (`IW4L_EDITOR_GUNS_OFF`).
        for key in ["IW4L_IW5_WEAPONS", "IW4L_T6_WEAPONS"] {
            if std::env::var_os("IW4L_MASTER_HOST_NAME").is_none() && std::env::var_os(key).is_none() {
                std::env::set_var(key, "0");
                std::env::set_var("IW4L_EDITOR_GUNS_OFF", "1");
            }
        }
    }
}

fn prepare_process_root() -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe =
            std::env::current_exe().map_err(|error| format!("cannot locate iw4l.exe: {error}"))?;
        let root = exe
            .parent()
            .ok_or_else(|| format!("iw4l.exe has no parent directory: {}", exe.display()))?;
        std::env::set_current_dir(root).map_err(|error| {
            format!(
                "cannot enter launcher directory {}: {error}",
                root.display()
            )
        })?;
    }
    Ok(())
}

fn announce_log(path: PathBuf) {
    diag::announce_log_stdout(&path, diag::latest_log_path().as_deref());
    diag::info!(Launch, "log: {}", path.display());
}

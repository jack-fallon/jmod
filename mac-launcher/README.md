# Mac launcher (jmod.app and Future Warfare.app)

`launcher.m` is a single, small AppKit program with no Python. `build.sh` builds it once per app, as a universal arm64 + x86_64 binary:

- `build/jmod.app`
- `build/Future Warfare.app`
- `build/CoD Online.app`
- `build/Call of Duty Zombies.app` (dev builds only; no dialog, runs `zombies/target/play/jmod-zombies`, see `docs/dev/ZOMBIES.md`)

Each app shows a native Mac dialog with its icon and name, then **Play** / **Quit**. Play saves your choices and then *becomes* the game (`execve`), so the game runs under the app's one Dock icon.

- **jmod's dialog:**
  - Start in: Main menu, Sandbox, Multiplayer map, Map editor or Minecraft.
    Map editor runs `jmod-game editor <map>`: a Sandbox map, or one of MW2's maps
    edited in place (saved to `edits_<map>.json`, applied in every mode).
  - Map (grouped by game), game mode and bots.
  - **Games**: on/off switches with sizes on disk. MW2 is always on; this sets `JMOD_SKIP_GAMES`.
  - LAN: off, host or join.
  - Display mode, window size, VSync and player name. **Monitor** appears when macOS has more than one active display.
  - Game Folders…, Logs… and Show LAN Key….
- **Future Warfare's dialog:** the same, but with NX1 maps and modes and HUD style, and without the Games switches. It loads MW2 and NX1 only.
- **First run** (or **Game Folders…**):
  - Choose one folder that holds all the games, or select each game's own folder; a Steam install can stay where it is.
  - Games are identified by the version in their zone files, not by folder names.
  - Steam libraries, including CrossOver bottles, are offered when found.
  - If every game is in one folder, that folder is passed as `JMOD_GAMES`. Otherwise `Data/games/` in the jmod folder gets a link to each game.
- **The jmod folder** (beside the apps; a dev build: the checkout) is the game's working folder: Maps, Screenshots, Logs, Settings, Data (`crates/app/diag/src/home.rs`). Future Warfare uses `Future Warfare/` inside it and shares Maps. An old install's `~/Library/Application Support/<app>` and `~/.config/iw4l` move in on first start (`jmod-game --migrate-home`).
- **Choices** are saved in `Settings/launcher.plist`. On a first run they are seeded from the other edition's choices, the checkout's `.env`, and the old Python launcher's last picks.
- **Display settings** are written into `Settings/settings.cfg`. Only the keys shown in the dialog are changed.
- **LAN hosting:**
  - Runs `jmod-master` from beside the game.
  - Certificates are made once with macOS's `/usr/bin/openssl`.
  - A small helper stops the master when the game quits.
  - Joiners are asked once for the host's `ca.pem` (the host's Show LAN Key… reveals it).
- **Output:** the game's stdout and stderr go to `Logs/game-stdout.log`.

## Building

```bash
./build.sh            # dev: runs this checkout's target/play/jmod-game, cwd = the checkout
./build.sh --release  # (into build/release/) runs Contents/MacOS/jmod-game (+ jmod-master), cwd = the jmod folder (beside the apps)
```

For a release, `package.sh` copies `jmod-game` and `jmod-master` into `Contents/MacOS/`. It also:
- puts the starter Sandbox maps in `Contents/Resources/Maps` (copied into the jmod folder's Maps when missing);
- add an arm64 `ffmpeg` as `Contents/Resources/ffmpeg` for Future Warfare;
- sign the bundle.

Icons are in `icons/` (`.icns` for the bundle, `.png` for Finder).

## Flags

- `--no-launcher`: start straight away with the saved choices.
- `--preview=out.png` / `--setup-preview=out.png`: draw the dialog or the first-run panel into a PNG and quit. Nothing is shown and nothing is started.
- `JMOD_SUPPORT_DIR=<dir>`: use this folder in place of Application Support (where an old install is moved from), for tests.


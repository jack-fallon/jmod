# Mac launcher (jmod.app and Future Warfare.app)

`launcher.m` is a single, small AppKit program with no Python. `build.sh` builds it twice, as a universal arm64 + x86_64 binary:

- `build/jmod.app`
- `build/Future Warfare.app`

Each app shows a native Mac dialog with its icon and name, then **Play** / **Quit**. Play saves your choices and then *becomes* the game (`execve`), so the game runs under the app's one Dock icon.

- **jmod's dialog:**
  - Start in: Main menu, Sandbox, Multiplayer map, Map editor or Minecraft.
    Map editor runs `iw4l editor <map>`: a Sandbox map, or one of MW2's maps
    edited in place (saved to `edits_<map>.json`, applied in every mode).
  - Map (grouped by game), game mode and bots.
  - **Games**: on/off switches with sizes on disk. MW2 is always on; this sets `IW4L_SKIP_GAMES`.
  - LAN: off, host or join.
  - Display mode, window size, VSync and player name. **Monitor** appears when macOS has more than one active display.
  - Game Folders…, Logs… and Show LAN Key….
- **Future Warfare's dialog:** the same, but with NX1 maps and modes and HUD style, and without the Games switches. It loads MW2 and NX1 only.
- **First run** (or **Game Folders…**):
  - Choose one folder that holds all the games, or select each game's own folder; a Steam install can stay where it is.
  - Games are identified by the version in their zone files, not by folder names.
  - Steam libraries, including CrossOver bottles, are offered when found.
  - If every game is in one folder, that folder is passed as `IW4L_GAMES`. Otherwise `~/Library/Application Support/<app>/games/` gets a link to each game.
- **Choices** are saved in `~/Library/Application Support/<app>/launcher.plist`. On a first run they are seeded from the other edition's choices, the checkout's `.env`, and the old Python launcher's last picks.
- **Display settings** are written into the game's `settings.cfg` (Future Warfare uses `future-warfare-settings.cfg`). Only the keys shown in the dialog are changed.
- **LAN hosting:**
  - Runs `iw4l-master` from beside the game.
  - Certificates are made once with macOS's `/usr/bin/openssl`.
  - A small helper stops the master when the game quits.
  - Joiners are asked once for the host's `ca.pem` (the host's Show LAN Key… reveals it).
- **Output:** the game's stdout and stderr go to `iw4l-artifacts/logs/game-stdout.log`.

## Building

```bash
./build.sh            # dev: runs this checkout's target/play/iw4l, cwd = the checkout
./build.sh --release  # (into build/release/) runs Contents/MacOS/iw4l (+ iw4l-master), cwd = ~/Library/Application Support/<app>
```

For a release, the packaging step copies `iw4l` and `iw4l-master` into `Contents/MacOS/`. It also needs to:
- put the default sandbox maps where `<cwd>/iw4l-artifacts/sandbox/maps` can find them;
- add an arm64 `ffmpeg` as `Contents/Resources/ffmpeg` for Future Warfare;
- sign the bundle.

For now the jmod icon is the existing `jmod-launcher/AppIcon.icns`; packaging decides the final one.

## Flags

- `--no-launcher`: start straight away with the saved choices.
- `--preview=out.png` / `--setup-preview=out.png`: draw the dialog or the first-run panel into a PNG and quit. Nothing is shown and nothing is started.
- `JMOD_SUPPORT_DIR=<dir>`: use this folder in place of Application Support, for tests.

The Tk launcher in `jmod-launcher/` stays as the developer tool (rebuild, console commands, sandbox sky).

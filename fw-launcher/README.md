# Future Warfare launcher (macOS)

`Future Warfare.app` opens a small window to pick how the game starts (main
menu, or an NX1 map with a game mode and bots), change the common settings in
`~/.config/iw4l/settings.cfg` (including the HUD style: Auto, PC, Xbox 360 or
PS3), optionally rebuild, then PLAY. It runs `target/play/iw4l` from this
project the way `play.sh` does: the `.env` paths, Fifo presentation, the
bundled ffmpeg for NX1's Xbox sound, and the iMac memory guard.

Drag `Future Warfare.app` to the Dock. The first launch asks for access to the
Documents folder. It shares the settings file with jmod but keeps its own
choices in `~/.config/iw4l/fw-launcher.json`.

- `fw_launcher.py`: the window (Python 3.10+ with Tk 8.6; `launch.sh` finds one).
  LAN play reuses `../jmod-launcher/lan.py`.
- `Future Warfare.app`: its executable (`fw_app.c`) runs `launch.sh` next to the
  app in the same process, so the window shares the app's one Dock icon.
  Rebuild it after editing `fw_app.c`:
  `clang -O2 -o "Future Warfare.app/Contents/MacOS/FutureWarfare" fw_app.c && codesign -s - --force "Future Warfare.app"`
- `icon.svg` is the app icon: the NLEA emblem from NX1's lunar screens, redrawn
  as vector art. `make_icon.sh` renders it into `icon.png` and the app's
  `AppIcon.icns` and re-signs the app. `icon-options/` (not committed) holds the
  other designs that were considered.

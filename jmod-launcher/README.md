# jmod launcher (macOS)

`jmod.app` opens a small window to pick how the game starts (main menu, a
sandbox map, an MP map with a game mode, the map editor, or Minecraft), change the common
settings in `~/.config/iw4l/settings.cfg`, optionally rebuild, then PLAY. It
runs `target/play/iw4l` from the `iw4L` folder, like `make menu` / `make map`.

**Map editor** runs `iw4l editor <map>`. Its list has the Sandbox maps, then
MW2's maps: picking one of those edits the map itself, saved to
`edits_<map>.json` in the sandbox maps folder and applied in every mode (see
`docs/SANDBOX.md`).

With `IW4L_NX1_ASSETS` configured, `nx_pitstop` is listed for Multiplayer and
Sandbox starts, and in-game under NX1 MAPS. NX1 maps support local matches only.

- `jmod_launcher.py`: the window (Python 3 + Tk 8.6; `launch.sh` finds one).
- `jmod.app`: its executable (`jmod_app.c`) runs `launch.sh` next to the app,
  which execs Python's GUI binary in the same process, so the window shares
  jmod's one Dock icon. Drag it to the Dock. The first launch asks for access
  to the Documents folder. (A script as the app's executable gets denied
  without a prompt, and the old AppleScript app showed a second Dock icon.)
- Rebuild the executable after editing `jmod_app.c`:
  `clang -O2 -o jmod.app/Contents/MacOS/jmod jmod_app.c && codesign -s - --force jmod.app`
- **LAN play** on the Play tab: *Host a LAN game* starts `target/play/iw4l-master` on this
  Mac (port 4433, certificates made once under `iw4l-artifacts/lan/ca` by `lan.py`) and
  points the game at it; *Join a LAN game* points the game at the host's address and starts
  in the main menu (FIND LOBBIES). The master stops when the game closes.
- `make_icons.py` draws the icon options into `icon-options/`; `icon.png` /
  `AppIcon.icns` are the chosen one (2, desert stencil).

On a Mac with multiple displays, use **Play → Display** to choose where the game opens.

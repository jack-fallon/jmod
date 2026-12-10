# Install and play

Get the macOS ZIP from [JMOD Releases](https://github.com/jack-fallon/jmod/releases). Windows and Linux are build-from-source and unverified for this alpha.

## Game files

- **JMOD:** The PC (Windows) version of **Call of Duty: Modern Warfare 2 (2009)**, including multiplayer. The folder should contain a multiplayer fastfile such as `zone/english/common_mp.ff`. See [Getting MW2's files on a Mac](#getting-mw2s-files-on-a-mac).
- **Future Warfare:** Bring the same MW2 files and your own NX1 folder containing the map fastfiles. The macOS launcher asks for both.
- **Optional:** JMOD can pick up additional Call of Duty game folders. The skateboard requires the extracted Xbox 360 version of Skate 3 and a controller. The first Minecraft session downloads the files it needs.

## Getting MW2's files on a Mac

There is no Mac version of MW2, so jmod reads the Windows files. Any of these works:

- **SteamCMD** (free, no Windows needed). Install it with [Homebrew](https://brew.sh) (`brew install --cask steamcmd`), then download the Windows depot of your Steam copy:

  ```bash
  steamcmd +@sSteamCmdForcePlatformType windows +force_install_dir ~/Games/MW2 +login <your Steam username> +app_update 10190 validate +quit
  ```

  SteamCMD asks for your password and Steam Guard code itself. Then choose `~/Games/MW2` in the launcher.
- **CrossOver:** install Windows Steam in a bottle and install MW2 there. The launcher finds CrossOver Steam libraries on its own.
- **A Windows PC:** copy the whole `Call of Duty Modern Warfare 2` folder from `steamapps/common` onto the Mac.

Other supported games work the same way: use their Windows files.

## macOS

1. Extract the ZIP built for your Mac. Choose **Apple Silicon** for an M-series Mac or **Intel** for an Intel Mac.
2. Move **jmod.app**, **Future Warfare.app**, or both to **Applications**.
3. Open the app and select the folder containing your installed games, or select the individual game folders. Use **Game Folders…** to change these later.
4. Select **Main Menu** and click **Play**. In JMOD, choose **Sandbox** or **Create Game**. In Future Warfare, choose **Multiplayer → Create Local Lobby**.

If macOS blocks the app on first open, see the [macOS player instructions](../mac-launcher/README-PLAYERS.md#install). Those instructions also cover settings, saves, and [LAN play in JMOD](../mac-launcher/README-PLAYERS.md#lan-play).

## Windows

Follow the [Windows build instructions](BUILD.md) and the [portable launcher instructions](WINDOWS.md) to build and extract a Windows ZIP. Create a Windows shortcut in the extracted folder pointing to your MW2 installation folder or executable, then open `iw4launcher.exe`. Optional games can be added the same way.

## Linux or a source build

1. Install the dependencies for your operating system from the [build guide](BUILD.md).
2. Copy `.env.example` to `.env` in the checkout and set `IW4L_GAMES` to the directory containing your games.
3. Run `make menu` from the checkout.

For a Future Warfare source build, set `IW4L_NX1_ASSETS` to the NX1 folder and run `IW4L_EDITION=fw make menu`. See [Future Warfare development](FUTURE-WARFARE.md) for supported maps and modes.

## Custom maps (usermaps)

Put each map's folder (`<map>/<map>.ff`, with its `.iwd` if it has one) in a `usermaps` folder inside a game folder, such as `Call of Duty Modern Warfare 2/usermaps/mp_mymap/`. MW2 (IW4x) and Call of Duty 4 usermaps load; they show in the map list under that game. A map needs a spawn point; textures from a game you don't have are drawn as a checkerboard.

## Minecraft

In JMOD, choose **Minecraft** from the main menu or run `map minecraft:overworld` in the console. The first session needs an internet connection to retrieve the world files from Mojang. Afterward it can run offline.

| Input | Action |
| --- | --- |
| Mouse and WASD | Look and move |
| 1–9 or mouse wheel | Select a hotbar slot |
| E | Open or close inventory |
| Q | Drop the selected item |
| Left click with a block or empty hand | Mine or punch |
| Right click while holding a block | Place the block |
| J | Toggle Skate 3 mode if available |

## Settings and screenshots

## Troubleshooting

- **Logs:** click **Logs…** in the launcher, or open `~/Library/Application Support/jmod/iw4l-artifacts/logs/` (Future Warfare: `Future Warfare/` instead of `jmod/`). `game-stdout.log` is the one to attach to a [bug report](https://github.com/jack-fallon/jmod/issues/new?template=bug_report.yml).
- **The first map load is slow:** shaders compile on the first launch after installing or updating. Later loads are faster. Turning off games you don't need under **Games** in the launcher also shortens loads.
- **A game isn't found:** use **Game Folders…** and choose the game's own folder, the one containing `zone/`.

The game writes settings, logs, screenshots, and Sandbox maps to its own profile and artifacts folders. Press **F12** for a PNG screenshot. On macOS, **Fn + F12** can send the function key if F12 is set to control volume.

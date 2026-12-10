# jmod and Future Warfare for macOS

Two apps, one engine:

- **jmod**: a sandbox and multiplayer engine that plays the maps, guns and modes of the
  Call of Duty games you already own. It needs Modern Warfare 2 (2009). Modern Warfare 3,
  Call of Duty 4, World at War, Black Ops, Black Ops II and Skate 3 are optional.
- **Future Warfare**: the same engine running NX1's maps and weapons. It needs Modern
  Warfare 2 and your own NX1 files.

**No game files come with either app.** Both read the copies you own and installed.
This is a fan project. It is not affiliated with, endorsed by, or supported by
Activision, Infinity Ward, Treyarch, or any other rights holder.

## Requirements

- macOS 12 or later. Apple Silicon or Intel (check what this download is built for).
- The PC (Windows) version of Modern Warfare 2's game files. There is no Mac version;
  [Getting MW2's files on a Mac](https://github.com/jack-fallon/jmod/blob/main/docs/SETUP.md#getting-mw2s-files-on-a-mac)
  shows how to download them with SteamCMD or CrossOver.
- **Memory:** loading a map peaks at around 14–16 GB, so 16 GB of RAM is the minimum and
  24 GB or more is recommended.

## Install

1. Unzip and drag **jmod.app** (and **Future Warfare.app**, if you want it) into
   **Applications**.
2. These builds are not signed with an Apple Developer ID yet, so macOS stops them the
   first time:
   - **macOS 15 (Sequoia) and later:** open the app; it is blocked. Then go to
     **System Settings → Privacy & Security**, scroll to *"jmod" was blocked…*, click
     **Open Anyway**, and confirm with your password.
   - **macOS 12 to 14:** Control-click the app in Finder, choose **Open**, then **Open**
     again.
   - **Terminal alternative** (any version): remove the download quarantine flag:

     ```bash
     xattr -dr com.apple.quarantine /Applications/jmod.app
     ```

   You only need to do this once per app.

## First launch

The app asks where your games are:

- choose **one folder that holds them all**, or
- choose **each game's own folder**. A Steam install can stay where it is.

Games are recognised from their files, not their folder names. To change this later,
use **Game Folders…** in the app's window.

Then pick a start (Main menu, Sandbox, a multiplayer map, the map editor or Minecraft), and press
**Play**.

The first launch after installing or updating is slow while shaders compile. It can take
a few minutes on older Intel Macs. Later launches are faster.

## Where things are kept

| What | Where |
|---|---|
| Launcher choices, logs, sandbox maps, classes, LAN keys | `~/Library/Application Support/jmod/` (or `Future Warfare/`) |
| Game settings | `~/.config/iw4l/settings.cfg` (Future Warfare: `future-warfare-settings.cfg`) |
| Minecraft's files (downloaded from Mojang on first use) | `~/Library/Application Support/jmod/iw4l-artifacts/minecraft-26.3` |

Nothing is written inside the app, so you can replace it with a newer version without
losing anything. The apps never update themselves; when a newer release is out, the app's
window says so and **Release Page** opens it.

## Sharing maps

In the map editor, **File → Export map pack** saves the map and its picture as one
`.jmodmap` file. To play someone else's, double-click their `.jmodmap` or use
**Import Map…** in the app's window; it appears in the Sandbox map list.

## Reporting a bug

Click **Logs…** in the app's window and attach `game-stdout.log` to a
[bug report](https://github.com/jack-fallon/jmod/issues/new?template=bug_report.yml).

## LAN play

Everyone must be on the same network. On Wi-Fi, client isolation (sometimes called
AP or guest isolation) must be off, or players can't see each other.

**Host:** in the game, choose **CREATE GAME → GAME SETUP → HOST ON LAN**, then start the
match. (Or set **LAN play** to **Host a game** in the launcher, press **Play**, and use
**MAKE PUBLIC** in GAME SETUP instead.) The lobby shows a **LAN CODE** at the bottom right.

**Join:** leave **LAN play** on **Off**, press **Play**, and choose **FIND LOBBIES**. The
host's game shows up with its code. Check that it matches the host's **LAN CODE**, then
choose **TRUST AND JOIN**. You can join a match that has already started. You don't
need to type an address or copy a key, and each player keeps their own classes.

**If the host doesn't show up:** set **LAN play** to **Join a game** and type the host's
address. The first time, the app asks for the host's `ca.pem`. The host finds it with
**Show LAN Key…** and sends it to you.

## Licences

jmod is built on [IW4L](https://github.com/vladtrc/iw4L) by vladtrc, under the Apache
License 2.0. See `Licenses/LICENSE` and `Licenses/NOTICE` (also inside each app under
`Contents/Resources/Licenses`), including the font licences.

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
  [Getting MW2's files on a Mac](https://github.com/jack-fallon/jmod/blob/main/docs/players/SETUP.md#getting-mw2s-files-on-a-mac)
  shows how to download them with SteamCMD or CrossOver.
- **Memory:** loading a map peaks at around 14–16 GB, so 16 GB of RAM is the minimum and
  24 GB or more is recommended.

## Install

1. Unzip and drag the **jmod** folder into **Applications** (or anywhere you like). Keep
   the apps in that folder: your maps go in its **Maps** folder, beside them.
2. These builds are not signed with an Apple Developer ID yet, so macOS stops them the
   first time:
   - **macOS 15 (Sequoia) and later:** open the app; it is blocked. Then go to
     **System Settings → Privacy & Security**, scroll to *"jmod" was blocked…*, click
     **Open Anyway**, and confirm with your password.
   - **macOS 12 to 14:** Control-click the app in Finder, choose **Open**, then **Open**
     again.
   - **Terminal alternative** (any version): remove the download quarantine flag:

     ```bash
     xattr -dr com.apple.quarantine /Applications/jmod
     ```

   You only need to do this once per app.

## First launch

A welcome window shows where your jmod folder is and what goes in it (**Show in Finder**
opens it). It appears once, and once more after updating.

Then the app asks where your games are:

- choose **one folder that holds them all**, or
- choose **each game's own folder**. A Steam install can stay where it is.

Games are recognised from their files, not their folder names. To change this later,
use **Game Folders…** in the app's window.

Then pick a start (Main menu, Sandbox, a multiplayer map, the map editor or Minecraft), and press
**Play**.

The first launch after installing or updating is slow while shaders compile. It can take
a few minutes on older Intel Macs. Later launches are faster.

## The jmod folder

Everything jmod keeps is in the jmod folder, beside the apps:

```text
jmod/
  jmod.app
  Future Warfare.app
  Maps/                 Sandbox maps (see below)
  Screenshots/          F12 in game
  Logs/                 latest.log, game-stdout.log (attach to a bug report)
  Settings/             settings.cfg, the launcher's choices
    Profile/            classes, player card, looks
    LAN/                this Mac's LAN key and the ones you trust
    Sandbox/            skin, wardrobe, map editor settings
  Data/                 what the game makes or downloads for itself (caches, Minecraft)
  Future Warfare/       the same folders for Future Warfare (it shares Maps)
```

To update, replace **jmod.app** and **Future Warfare.app** with the new ones. Don't replace
the whole folder, or everything above goes with it. Updating from Public Alpha 1 moves your
files here from `~/Library/Application Support/jmod` and `~/.config/iw4l` the first time the
new app opens.

The apps never update themselves; when a newer release is out, the app's window says so and
**Release Page** opens it.

## Maps

Sandbox maps are `.json` files in **Maps** (**Maps Folder…** in the app's window opens it):

```text
Maps/
  rooftops.json          a Sandbox map
  Thumbnails/
    rooftops.png         its picture in the map list (optional, same name)
  Edits/
    mp_rust.json         your changes to a game's own map
  Prefabs/               pieces saved in the map editor
```

To share a map, send its `.json` (and its picture, if it has one). To add someone else's,
put it in **Maps** (and the picture in **Maps/Thumbnails**). It shows up in the Sandbox
map list the next time the app opens.

A map made from a game's props needs that game installed to play it.

## Movement styles and the grapple

In Sandbox, the spawn menu's **SANDBOX** tab (or the N menu) switches everyone's movement and
turns on the other games' modes:

- **Titanfall Pilot**: faster, higher jumps, a double jump, wall running (jump at a wall from
  the side while holding forward), sliding (crouch while running), and mantling (jump at a ledge
  while holding forward to pull yourself up onto it).
- **Counter-Strike (KZ)**: Counter-Strike-like running, air strafing and jumps (press jump each
  time), Counter-Strike's crosshair and accuracy (stand still to shoot best), no aiming down
  sights except sniper scopes. Hold sprint to walk (slower and silent).
- **Counter-Strike (Auto-Bhop / Surf)**: the same, but hold jump to keep hopping. Steep ramps surf.
- **MW2**: back to normal.

**Just Cause (Grapple + Parachute)** gives everyone a grappling hook: press **Q** (or mouse 4)
to fire it where you aim, and again to let go. Jump while falling to open a parachute; crouch to
drop it. The camera goes third person while you use them.

**Snowmobile** (SANDBOX tab) spawns one on a map that has them, such as Cliffhanger (also on the
tab): press **E** beside it to ride. It slides and leans into turns, and you sit on it.

Try them on **Skidrow Run**, a course over Skidrow's rooftops, or **Movement Playground** for
plain test walls.

**Menu Font Size** (Options > HUD > Fonts) makes the menu text smaller or bigger when you pick
your own menu font.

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

## SSX snowboarding

Pick **SSX** on the main menu: Cliffhanger loads and you start at the top of
a run on a snowboard, with SSX (2012)'s own riding physics. W tuck, S brake,
A/D carve (spin and flip in the air), hold and let go of Space to jump,
Shift boost (tricks fill the meter) or tweak a grab, arrows grab, Q signature.
Tricks are called out as you do them and score when you land clean.
It needs your own SSX (2012) Xbox 360 files: set `JMOD_SSX_DISC` to the
folder with `cache0.big`. SANDBOX > SSX Snowboarding turns it on or off on
any map.

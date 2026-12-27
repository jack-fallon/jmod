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

## Hold breath

Scoped in, hold **Shift** (keyboard) or **L3** (controller), the Sprint key, to steady the scope
for about 4.5 seconds; hold too long and you gasp, and the sway comes back stronger until you let
go.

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

## More killstreaks

Create-a-Class offers MW2's killstreaks and CoD Online's: **RC-XD** (drive with the move keys, steer
by looking, fire to blow it up), **Hunter Killer Drone**, **SAM Turret**, **Mortar Team**, **Advanced
Mortar Team**, **Orbital VSAT**, **Attack Dogs** and **Juggernaut**. The dogs and the car need CoD
Online or Black Ops 1 installed (Black Ops 2 has a car too). In Sandbox, the spawn menu's
**Entities** tab hands any of them over, as does `sandbox streak <name>`.

## Environment, photo mode and Gun Game

The spawn menu's **SANDBOX** tab has these at the top. They also work in any match you host.

- **Environment** (`env`): time of day (dawn, noon, dusk, night, or a day cycle of a few
  minutes), weather (rain, storm with lightning, snow, blizzard, fog, ash), fog distance and
  colour, brightness, contrast, saturation and tint, and an **Overcast sky** slider
  (`env overcast <0..1>`) that greys the sky to low cloud. Rain and snow stop under roofs.
  **Save for this map** keeps the settings, which load each time you play that map on this
  computer. On a Sandbox map, **Save as the map's default** (`env save map`) writes them into the
  map's own file instead, so everyone who plays it gets them. Maps keep
  their own lighting, so night is a colour grade plus fog, not a new sky.
- **Photo Mode** (`photomode`): the game slows to a stop. Hold the right mouse button to fly
  (WASD, Q/E down and up, Shift faster), scroll to zoom, Z/C to roll, F to freeze or resume,
  H to hide the HUD, and F12 or Enter to take a picture. Esc leaves. `timescale <0..4>` sets
  the match speed. From the console, `photomode at <x> <y> <z> [yaw] [pitch]` puts the camera
  at a point and `photomode shot <name>` saves `Screenshots/<name>.png`.
- **Gun Game: Edit Gun Order** (`gungame open`): pick the guns of the Gun Game ladder, in your
  own order, from every loaded game, or start from a preset (classic, random, one game,
  pistols, snipers). The order is saved and used by every Gun Game you host (`map <map> gun`).

## Weapon camos

In Create a Class, each gun has **Edit Camo** beside it. Pick a game, then one of its camos: MW2's
eight, CoD4's six, MW3's thirteen, BO1's fourteen and BO2's forty-five (with gold, diamond and the
packs that were sold separately). With CoD Online installed, its twenty-two are there too, and so are its
guns, its grenades (Bouncing Betty, Nova Gas, EMP Grenade, Scrambler) and its gold on those guns.
Untick **CoD Online** or **Future Warfare** in the launcher's Games list to load faster without their maps and guns. Any gun wears any of them, World at War's and pistols included,
and everything is unlocked. Others see your camo, and it stays on a gun you drop. Everyone in a
match needs the same jmod version.

## Button prompts

Options has the HUD style. The console changes it at once: `ps3`, `x360`, `pchud`, or `autohud` to
follow what you are using.

## BO1 zombies and campaign guns

With Black Ops 1 installed, the Ray Gun, Thunder Gun, Wunderwaffe DG-2, Winter's Howl, Wave Gun
and the other zombies guns (with their Pack-a-Punched versions), plus campaign guns such as the
PPSh, STG-44, MP40 and Mosin, load with the other weapons. In the spawn menu's WEAPONS tab they
are under **BO1 Zombies** and **BO1 Campaign**, and Create a Class offers them with BO1's guns.
Bots don't pick them. `JMOD_T5_EXTRA_WEAPONS=0` leaves them out.

A zombies gun that is just another loaded gun again (the zombies AK-74u, STG-44 or MP40) is
left out; its Pack-a-Punched version stays. The Wunderwaffe's bolt arcs from the player it hits
to up to four more nearby, the Thunder Gun blows away everyone in a short cone in front of you,
and two Winter's Howl blasts freeze a player. Guns with no sprint animation of their own lower to the side when
you sprint. BO1's flash grenade blinds as far and as long as MW2's. Pack-a-Punched guns wear
BO1's Pack-a-Punch camo.

BO1 made its campaign and zombies guns to fight AI and zombies, so they hit far harder than
multiplayer guns (a Sten bullet did 100). Here each one hits like its BO1 multiplayer namesake
(the zombies Galil like the multiplayer Galil), and the WWII guns BO1 multiplayer lacks get
multiplayer-scale damage: the Sten, MP40, Thompson and Type 100 take four or more body shots,
the PPSh five or more, the STG-44 and FG42 hit like assault rifles, and the Kar98k and Mosin
need two body shots unless scoped. A Pack-a-Punched gun hits, fires and holds exactly what its
plain version does; only its camo and sound differ.

## CoD Online and Future Warfare content in jmod

With their files installed, jmod lists CoD Online's and NX1's maps under the **CODOL** and **NX1** tabs, and
their guns in Create a Class, Sandbox and Gun Game like any other game's.

`fov <65-120>` in the console sets the field of view; `fov` alone shows it. The pause menu stops the match when
you play alone or with bots.

## Zombies in CoD Online

In CoD Online, pick **Zombies** and one of its six maps. It is the classic game: start with a pistol and
500 points, hold the windows, buy guns off the wall or from the mystery box, open doors, turn on the power,
drink perks and Pack-a-Punch your gun. Hell hounds come every fifth round. Quick Revive picks you up alone.
Some maps have no wall guns, perk machines or Pack-a-Punch: that is how CoD Online made them. To only walk
around one, choose **Explore in Sandbox**.

## Minecraft Zombies

In the Minecraft world (`map minecraft:overworld`), `mczombies on` (or the SANDBOX tab's tile)
turns it to midnight and starts zombies rounds: each round sends more monsters out of the dark
around you, skeletons and creepers join in later rounds, and every fifth round is all spiders.
Kills earn 100 points.

| Command | |
| --- | --- |
| `mczombies box` | Mystery Box, 950 points: a random gun, sometimes a wonder weapon |
| `mczombies pap` | Pack-a-Punch the BO1 zombies gun you hold, 5000 points |
| `mczombies status` / `off` | round and points / stop |
| `mc time <day/noon/dusk/night/midnight/ticks>` | set the time |
| `mc summon <mob> [count]` | summon mobs near you (`mc summon zombie 5`) |
| `mc seed` | this world's seed (`JMOD_MINECRAFT_SEED` starts a world from one) |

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

### Snow on the ground

While it snows (Environment panel, or `env weather snow`), snow settles on everything that faces up
and melts away when it stops. The "Snow on the ground" slider (`env ground <0..1>`) sets how deep
it gets; `env ground` sets it straight away instead of building up.

### Xmas Nuketown

Black Ops' Nuketown dressed for Christmas: strings of lights and icicles along every roof edge,
wreaths in the front windows, lights on the hedges and along the fences, the town tree at
the end of the street, candy canes in the front planters, by the mailboxes and at the town sign,
presents on the porches and under a tree in each house, porch lights on, decorated yard pines,
snowmen and lit pines past the backyard fences, and a snowy pine wood all round. Snow covers
everything outdoors, porches and carports too, but not floors indoors. Some decorations come from
MW3 and Black Ops maps; without those games they are left out. In **Create Game → Choose
Map → SANDBOX**, for any mode. Needs Black Ops 1. To move decorations yourself, open it in the
map editor: load the map and press F6 (or start with `jmod-game editor xmas_nuketown`), drag them
and save (Ctrl+S).

### Xmas Shipment

Call of Duty 4's Shipment as a snowed-in Christmas shipping depot: strings of lights and icicles
along the container roofs, strings across the lanes between the middle containers, wreaths on
the container doors, presents, snowmen and two lit trees up on the container roofs, lights along
the arena wall, the depot's big tree outside the north fence and a snowy pine wood all round.
Everything inside the arena hangs on the containers or sits on their roofs, so the lanes, cover
and sightlines are the original map's. In **Create Game → Choose Map → SANDBOX**, for any mode.
Needs Call of Duty 4. Some decorations come from MW2, MW3 and Black Ops maps; without those games
they are left out. Move them yourself in the map editor (F6, or `jmod-game editor xmas_shipment`).

### Xmas Rust

**Sandbox → Xmas Rust** is Rust in winter: snow falling and lying, an overcast sky, a
decorated tree with presents in the south-west square, candy canes, snowmen, light-strung trees
and pines where the palms were. Its decorations come from Winter Crash, so they need MW2's DLC
maps; without them they show as missing models and the map still plays. It is also in **Create Game → Choose Map → SANDBOX**, for any mode.
A Sandbox map file with `"settings": {"multiplayer": true}` is listed there the same way.

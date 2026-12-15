# JMOD

JMOD is a Sandbox and multiplayer project built on [IW4L](https://github.com/vladtrc/iw4L). Build and explore familiar Call of Duty maps, mix content from different games in a match, or play NX1 maps in the separate Future Warfare edition.

**Public Alpha 2 · `v0.2.0-alpha.2`**

[Get started](docs/players/SETUP.md) · [Supported games](#supported-games) · [Releases](https://github.com/jack-fallon/jmod/releases) · [Known issues](#known-issues)

## Sandbox

Build on existing maps or make your own in the map editor. Place props, move and resize them with the Physics Gun, or connect surfaces with the Portal Gun. **Rooftops** is built for traversal and sandbox purposes. **Vacant After Hours** takes a familiar map into a Backrooms-style office labyrinth.

**Xmas Rust**, **Xmas Nuketown** and **Xmas Shipment** are snowed-in Christmas versions of three classic maps, with lights, presents and trees, made with jmod's map tools. Each needs the game its map comes from (MW2, Black Ops, Call of Duty 4).

![Xmas Nuketown: the town tree, candy canes and presents in the snow](docs/screenshots/xmas-nuketown.jpg)

*Xmas Nuketown. This map requires Black Ops files.*

![Map editor showing Pitstop with a motel sign selected](docs/screenshots/map-editor.jpg)

*Editing Pitstop in the map editor. This map requires NX1 files.*

![A player hanging from a web between buildings on Rooftops](docs/screenshots/web-swinging.jpg)

*Web swinging between the buildings on Rooftops.*

![Driving along an elevated road in Sandbox](docs/screenshots/driving.jpg)

*Driving in Sandbox.*

![A player skateboarding through the Skate 3 Industrial district](docs/screenshots/skateboarding.jpg)

*Skateboarding in Industrial requires the Xbox 360 Skate 3 files.*

Sandbox also includes Mirror’s Edge–style parkour through **Faith Runner** and a [Minecraft map](docs/players/SETUP.md#minecraft) that generates terrain and mobs.

## Multiplayer and customization

Build a class with weapons from your installed games, play against bots, or host a LAN match. Pick a player model, customize your crosshair, and change HUD fonts, colors, and controller styles. Weapon inspect, free-look, and viewmodel positioning give you more control over how a shot looks.

![Inspecting a Black Ops II weapon on an MW3 map with a World at War HUD font](docs/screenshots/cross-game-loadout.jpg)

*An MW3 map, a Black Ops II weapon, and a World at War HUD font in the same match.*

![JMOD map picker with the MW3 menu theme](docs/screenshots/map-picker.jpg)

*Browse maps from your installed games and customize the menus separately from the HUD.*

## Future Warfare

Future Warfare is a separate edition for local matches on NX1 maps. It uses NX1 maps, weapons, and HUD artwork from your own game files. New profiles start with five editable loadouts based on NX1’s original multiplayer class table.

![Future Warfare gameplay on Sandstorm](docs/screenshots/future-warfare-sandstorm.jpg)

![Future Warfare gameplay on Stasis](docs/screenshots/future-warfare-stasis.jpg)

*Sandstorm and Stasis in the native Future Warfare build.*

## Supported games

Bring your own game files. The download contains the runtime and built-in Sandbox content.

| Game | Files | What they add |
| --- | --- | --- |
| Modern Warfare 2 (2009) | Required for both editions, including the PC multiplayer files | Base maps, weapons, and HUD. JMOD also uses these files for Sandbox and its tool models. |
| Call of Duty 4: Modern Warfare | Optional for JMOD | Imported maps, weapons, and fonts. |
| Call of Duty: World at War | Optional for JMOD | Imported maps, weapons, and fonts. |
| Call of Duty: Black Ops | Optional for JMOD | Imported maps, weapons, and fonts. |
| Call of Duty: Modern Warfare 3 | Optional for JMOD | Imported maps, weapons, and fonts. Some Steam x64 game files are unsupported. |
| Call of Duty: Black Ops II | Optional for JMOD | Imported weapons and fonts, plus experimental maps. |
| Future Warfare (NX1) | Required for the Future Warfare edition, alongside MW2 | NX1 maps, weapons, HUD, fonts, and starter classes for local play. |

Map, mode, and attachment coverage varies by game. See [NX1 map support](docs/dev/NX1-MAPS.md).

## Features and requirements

| Feature | What you need |
| --- | --- |
| Sandbox maps, map editor, prop spawning, driving, Faith Runner parkour, and web swinging | The base game files. Maps from other games also need those games’ files. |
| Portal Gun and Physics Gun | The base game files. The default models are read from MW2. The tools can still be used if a model is missing. |
| Skateboarding and the Industrial district | Extracted Xbox 360 Skate 3 files and a controller. |
| Minecraft world | Internet access and `curl` on first launch to fetch world data and assets from Mojang. Later sessions can run offline. |
| Create-a-Class, player models, and third-person preview in JMOD | The base game files. Imported weapons and outfits depend on the source game files. |
| Crosshairs, HUD colors, PC/Xbox 360/PS3 HUD styles, and menu themes | The base game files. Theme artwork from another game depends on that game’s files. |
| Menu, HUD, scoreboard, and popup fonts | The built-in choices are available with the base game. Custom system fonts and fonts from supported game installations are optional. |
| Weapon inspect, free-look, viewmodel positioning, and PNG screenshots | The base game files. Press **F12** to capture a screenshot. |
| Local bots and LAN matches in JMOD | Local bots run on the host. LAN players need the same network and the content required by the match. |

## Install and play

JMOD requires the PC game files from **Modern Warfare 2 (2009)**. Future Warfare also needs your own **NX1** files. Game files are supplied separately.

- **macOS:** Unzip the Apple Silicon or Intel build for your Mac, open the app, and choose your game folders.
- **Linux:** may build from source ([build guide](docs/dev/BUILD.md)); untested. There is no Windows version.

[Setup by platform](docs/players/SETUP.md) · [LAN setup for JMOD](docs/players/GUIDE.md#lan-play) · [Sandbox controls](docs/dev/SANDBOX.md) · [Future Warfare setup](docs/dev/FUTURE-WARFARE.md)

Press **F12** to save a screenshot to the jmod folder's **Screenshots**.

## Known issues

- The skateboard is invisible on some maps. Faith Runner doesn't step up kerbs or stairs.
- Hands can be wrong with some games' weapons. BO2 weapons have some gloss issues.
- Skate 3 Industrial: the quarry textures are wrong.
- Future Warfare: the HUD shows no ammo count in the G3's launcher mode.
- JMOD can leave the player stuck after dying in Free-for-All on Nuked (`mp_nuked`). Demolition bots may stand still after switching matches.
- In JMOD, **Change Class Now** and **Next Life** can apply at the wrong time. WaW headshot killfeed behavior and original WaW Create-a-Class artwork are still being checked.
- Chopper Gunner sounds are incomplete.
- BO2 maps are experimental. Player Card, prestige, and controller options changes are still being playtested.

Found something else? [Report a bug](https://github.com/jack-fallon/jmod/issues/new?template=bug_report.yml) with your log attached.

## Credits

- [IW4L](https://github.com/vladtrc/iw4L) by vladtrc and contributors: the MW2 rewrite everything runs on (Apache-2.0, see [NOTICE](NOTICE)).
- [MinecraftOSS](third_party/minecraftoss/README.md): the Rust Minecraft engine behind the world, mobs and items.
- [faith-runner](https://github.com/tnrjns/faith-runner) by tnrjns: the Mirror's Edge movement, vendored in [faith/](faith/README.md).
- [Portal64: Still Alive](https://github.com/mwpenny/portal64-still-alive) (MIT): how portals are placed and how going through them works.
- openusm: its reconstruction of Ultimate Spider-Man's web swinging, used for the swing's behaviour and numbers (no code).
- Minecraft is a trademark of Mojang Studios, and its files are downloaded from Mojang, not redistributed here. Modern Warfare 2, Modern Warfare 3, Skate 3, Mirror's Edge, Portal, Garry's Mod and Spider-Man belong to their owners. You need your own copies of the games. This project isn't affiliated with any of them.

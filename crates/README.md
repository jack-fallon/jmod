# crates

jmod's Rust code, one folder per job. Each crate's `Cargo.toml` says what it
does in one line.

| Folder | What is in it |
|---|---|
| `app/` | The game program (`launcher` builds `jmod-game`), start-up (`bootstrap`), diagnostics and the jmod folder layout (`diag`), performance tracing, end-to-end tests |
| `formats/` | Reading each game's files: fastfile containers for COD4, MW2, MW3, BO1, BO2 and NX1, and D3D shader and state formats |
| `content/` | Turning game assets into jmod's: weapons, models, materials, worlds, sound, outfits, Sandbox maps |
| `game/` | The simulation: movement, weapons, bots, game modes, collision, replays, sound, Minecraft |
| `graphics/` | Rendering and effects |
| `interface/` | Menus, HUD and the console (with the map editor) |
| `network/` | Multiplayer: the wire protocol, LAN, and `jmod-master` |

Crates ending in `_iw4` hold facts about the MW2 engine (IW4) itself, kept
free of jmod's own systems.

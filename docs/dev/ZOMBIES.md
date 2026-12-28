# Call of Duty Zombies

`Call of Duty Zombies.app` plays Black Ops' zombies maps with the game's own
scripts, rules and movement. It is an app of its own, beside jmod, CoD Online
and Future Warfare, but unlike those two it is not an edition of jmod's
engine: it runs the `zombies/` workspace (`jmod-zombies`), which comes from
[seba2390/iw4L](https://github.com/seba2390/iw4L) (commit e48acfb,
Apache-2.0), a fork of the same IW4L jmod started from.

That engine's match code is about four times the size of jmod's, built around
running Black Ops' scripts, on a newer Bevy. So jmod's guns, camos, outfits
and Sandbox tools are not in Zombies, and a fix in one engine does not reach
the other. It is played alone, offline.

## Build and run

```sh
(cd zombies && cargo build --profile play -p launcher)
mac-launcher/build.sh
open "mac-launcher/build/Call of Duty Zombies.app"
```

You need Black Ops 1 with its zombies maps; Modern Warfare 2 is not needed.

The app's icon is `mac-launcher/icons/zombies.png`.
`mac-launcher/zombies-icon.sh picture.png` uses another one on this Mac only
(kept in the ignored `mac-launcher/build/`); without a picture it goes back.

## How it runs

- `mac-launcher/launcher.m` (`launchZombies`) finds Black Ops as the other
  apps do and shows the same launcher: main menu or a map, display, monitor,
  name, folders and logs. `JMOD_ZOMBIES_MAP` carries the chosen map.
- Settings are its own, in `Settings/Zombies/`. The first start takes over
  jmod's display, sound, mouse, controller, name and key binds
  (`zombies/crates/launcher/src/jmod_settings.rs`). Delete
  `Settings/Zombies/settings.cfg` to take them over again.
- `--play` presses Play at once and `--no-launcher` skips the launcher (tests).
- Data is in `Data/zombies/`, the log is `Logs/zombies.log`.
- For tests: `JMOD_MUTE=1`, and `JMOD_ZOMBIES_CMDS` for a console script.

## Mod menu and console

`N` (or F1, F2; LT + D-pad up on a controller) opens the mod menu
(`console/src/mod_menu.rs`): MAIN, ROUND, PERKS, DROPS, GUNS, PHYSICS, WORLD.
Every row runs a console command, so each can be bound to a key:

- `noclip`/`ufo`, `god`, `infammo`, `rapidfire`, `nospread`, `norecoil`,
  `oneshot`, `notarget`, `thirdperson`, `savepos`/`loadpos [1-5]`
- `points`, `power`, `opendoors`, `round <n | +n>`, `killzombies`, `perk`,
  `powerup`, `gun`, `pap`, `maxammo`, `reviveme`
- `g_gravity`, `g_speed`, `jump_height`, `physics_reset`, `timescale`
- `env`: time of day, weather, fog and colours, as in jmod. `env save` keeps
  a look for the map in `Settings/Zombies/Environment/`.

`modmenu …` drives the menu and `tapkey …` presses its keys, for tests.
`wait` in a console script counts game time, so `timescale` changes it.

The zombies commands call `assets/src/zombies_menu.gsc.txt`, compiled with the
map's own scripts. Treyarch's developer signals (`kill_round`) are compiled
out of the shipped scripts: a round is ended with `end_round_wait`. Black Ops
takes its colours from its own vision, so `env` grades that
(`game_t5/src/vision.rs::grade`), not the shared film setting.

Not here: photo mode, aimbot, explosive bullets, drop/inspect weapon, the
fly-speed, render-scale and snow-on-the-ground settings of jmod.

## Changed from the original

- No updater, community servers or master server, and no Black Ops 3 code.
  `crates/community` stands in for what the menus still ask for.
- The menu visibility flags apply in zombies as well as multiplayer: the
  spectator text no longer shows over a living player.
- Its own main menu (`zombies/crates/ui/src/launcher.rs`): the maps, options
  and key binds. The pictures are read from the player's own Black Ops files.
  One set of key binds serves the menu and the matches.
- A map starts without a lobby.
- The mouse is read straight from the device (`mac_mouse.rs`, as in jmod) and
  a frame's time is taken when the frame starts: even turning.
- HUD text breaks lines (`draw2d.rs`): the wall guns' second price.
- For the last six maps: script functions (`t5_zombie_maps.rs`), vehicles that
  run on the map's paths (`t5_zombie_vehicles.rs`), damage triggers made by a
  script, and a script form the compiler refused. Accepted but not drawn or
  simulated: water on the visor, corpses' gravity on Moon, the shrink ray's
  size change.
- A load finishes while the window is hidden or covered (it used to wait for
  a drawn frame, which macOS doesn't give: `UNSEEN_WAIT`).
- jmod's FPS counter; the program's name.
- The points stand in the middle of their blood splat (`t5_hud.rs`).

## Maps

Tried in December 2026.

| map | result |
|---|---|
| Kino der Toten, Five, Nacht der Untoten, Der Riese | load and play |
| Verrückt, Shi No Numa | load and play; Verrückt is very dark until the power is on |
| Ascension | loads and plays, with the lander ride at the start |
| Call of the Dead | loads and plays; ziplines carry the player |
| Shangri-La | loads and plays; the minecart runs. The resting monkeys' idle pose is not offset (`setanimtime` on a model) |
| Moon | loads and plays; its low gravity is written but not tried on foot |

"Plays" means: a round started and zombies came, on the first round, alone.

**World at War.** The engine can't read World at War's files. Its four maps
are Nacht, Verrückt, Shi No Numa and Der Riese, all of which Black Ops has as
remakes; the originals would need a World at War reader and script support.

**Black Ops II.** Not offered. The engine has its scripts and movement, but
TranZit, Nuketown, Die Rise, Mob of the Dead and Buried need a script file
(`_globallogic`) that the game only downloads into memory while it runs
online, under Valve Anti-Cheat; getting it means reading that memory, which
could risk the Steam account. Without it they are refused
(`t6.scripts.ffotd`). Origins uses rules written for this engine instead: it
loads with MW2's files present, but no zombies came in 25 s.

## Open

- Never checked in play: sound, later rounds, dogs, the perk machines, the
  box, the Pack-a-Punch machine, the
  bosses and side quests (George Romero, the Space Monkeys, the astronaut).
- `mac-launcher/package.sh` doesn't build or ship `jmod-zombies` yet.

## Black Ops' Zombies inside jmod

jmod opens all ten of these maps itself, as the `zombies` mode, with its own movement, settings and window
(`asset_transport::levels::plays_zombies`). It does not run Black Ops' scripts: `sim/zombies.rs` holds the
rules under `Rules::BlackOps`, with numbers read from the game's files. The rest of the mode is described in
`CODOL.md`, "Zombies".

- Which rooms zombies come from: `LINKS` in `sim/zombies_map.rs`, one table for all maps, found by zone name.
- BO1's corner, scores and flying points: `hud/src/rounds.rs`. Sounds and voices: `BO1_ZOMBIES_SOUNDS`.
- Each map's zombies: `ZOMBIES` in `render_anim/src/occupancy/creatures.rs`; the first set with a loaded body wins.
- Kino: teleporter, traps, dogs, crawlers, monkey bombs, claymores, Bowie knife, each character's arms.
- Der Riese: three teleporters linked to the mainframe open the Pack-a-Punch; the drawbridge falls with the power.
- Verrückt: electric barriers. Nacht: the sniper cabinet. Shi No Numa: zip line and flogger, perks shuffled.
- Lifts and the zip line: `zombies/lifts.rs`. Five's portals and DEFCON switches: `zombies/gateways.rs`.
- Moon: `zombies/outpost.rs` has the Area 51 fight, the teleporters and gates, low gravity;
  `drawsurf/two_skies.rs` picks sky, fog and sun by where the camera is. Airlocks stay open once bought.
- To test: `JMOD_GAMETYPE=zombies` with `t5:zombie_theater`, and `sandbox zombies …`
  (`points n | round n | open | drop 0-5 | perks | gun n | status`).

### Open

Seen and wrong:
- Call of the Dead: some zombies stand with their backs to the player (`status` prints which way each faces).
- Five: the portals work but do not glow.
- Moon's jump height (`MOON_JUMP`) is a guess. Area 51's sky is nearly white near the horizon.

Written, never tried in a match:
- Five: the lift to the labs, ordinary portals, packing a gun.
- The four later perks (PhD Flopper, Stamin-Up, Deadshot, Mule Kick): effect, bottle, icon and sound names are guesses.
- Shi No Numa: two of the four hut traps, the perk shuffle. Der Riese: the traps at the two bridge buildings.
- Nacht's cabinet doors swinging, a betty under a zombie, co-op on any map.

Missing:
- Five: the thief, bonfire sale. Der Riese: rooms past the drawbridge are not linked by the power.
- Ascension: landers, the Pack-a-Punch they open, monkey rounds, sickle, Gersch device, dolls.
- Call of the Dead: George Romero, zip lines, slides, launcher, its wonder weapons.
- Shangri-La: random perk places, its power, spikemores, monkeys, napalm and shrieker zombies, minecart, slide, geysers.
- Moon: Area 51's dogs, oxygen and the P.E.S. suit, astronaut, hacker, excavators, jump pads, zombies' own low
  gravity walk, quantum bomb and wave gun not checked.
- Side quests on every map.

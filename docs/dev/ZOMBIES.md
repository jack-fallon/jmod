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
- Lifts and the zip line: `zombies/lifts.rs`. Five's portals (glow: `render_anim`'s `zombie_glow.rs`), the
  shutters the power lifts, and the DEFCON switches: `zombies/gateways.rs`.
- Ascension, `zombies/lander.rs`: call the lander from any pad, ride for 250, all three pads flown from, then the
  rocket's panel, then the blast door to the Pack-a-Punch. The match opens with the ride in on it
  (`ComesIn`), and round 1 waits for it to land; nobody spawns while it is up. The
  sickle stands in for the Bowie knife there and on Call of the Dead.
- Shangri-La, `zombies/shrine.rs`: perks dealt out anew each match, two water switches for the power, the raised
  pressure plate (one per player) that lifts the stairs for 60 s, the water that washes you out.
  `zombies/special.rs`: the burning zombie (from round 5) and the shrieker (from round 4).
- Moon, `zombies/outpost.rs`: Area 51's fight and dogs, the teleporters and gates, low gravity, the bay's hatch.
  `zombies/vacuum.rs`: 15 s without air (17 with Juggernog), the P.E.S. suit (worn by itself where it is needed;
  Black Ops has you put it on), jump pads, the dead walking light. `zombies/astronaut.rs`.
  `drawsurf/two_skies.rs` picks sky, fog and sun by where the camera is. Airlocks stay open once bought.
- Call of the Dead, `zombies/{coast,director,turned}.rs`: Romero, zip lines, flinger, V-R11. Monkeys on Ascension
  and Shangri-La: `monkeys.rs`; the minecart: `minecart.rs`; Moon's excavators and hacker: `diggers.rs`, `hacker.rs`.
- Shangri-La's spears, geysers and maze: `zombies/hazards.rs`. The big quests: Call of the Dead `lighthouse.rs`,
  Shangri-La `sundial.rs`, Moon `countdown.rs`; run through with `special 6`, not played by hand.
- Five's thief, and the Bonfire Sale for killing him before he gets away with a gun: `thief.rs`.
- What the maps' own signs and lamps show (rocket signs, lander screens, Shangri-La's dials, Moon's gate lamps):
  `render_anim`'s `occupancy/map_signs.rs`, from `ZombiesView.signs`.
- Co-op: whoever is down wears the revive badge (`hud/src/overhead_names.rs`), can be picked up for 45 s, then
  watches a teammate until the next round. The match ends when nobody stands.
- What the wonder guns do to zombies: `wonders.rs`; Gersh device, dolls, QED: `bombs.rs`.
- `zombies/secrets.rs`: every map's hidden song, radios, Der Riese's fly trap, and Ascension's whole quest. Fewer
  than four players get longer for the buttons; one alone has the whole monkey round, spells LUNA by calling the
  lander, and frees Gersh with the upgraded Thunder Gun only. `sandbox zombies special 6` does the next step.
- Anything that bursts on impact bursts on creatures (`creatures::flown_into`), in every mode.
- The menu's Zombies tab opens a lobby (`ui/src/screens/modes.rs`): the ten maps, first round, starting points,
  HUD style, public or LAN. Sandbox opens the same maps with nobody in them, to walk around.
- "Zombies HUD" (lobby and Options): Black Ops' own, or jmod's.
- Appearance has a ZOMBIES tab; its default is one of the map's own four.
- To test: `JMOD_GAMETYPE=zombies` with `t5:zombie_theater`, and `sandbox zombies …`
  (`points n | round n | open | drop 0-8 | perks | gun n | special 0-7 | status`; special: burning zombie,
  shrieker, astronaut, Romero, monkeys next, excavator, secret's next step, thief next round; drop 8 is the Bonfire Sale). `JMOD_MENU_START_ZOMBIES=<round step>,<points step>` sets the lobby up.

### Black Ops 2's maps

Nuketown, TranZit, Town, Farm, Bus Depot, Die Rise, Mob of the Dead, Buried and Origins play by `rules.black_ops_2()`: rounds,
doors, windows, wall guns, boxes, all twelve perks and Pack-a-Punch. Beyond that:
- TranZit: the bus (`bus.rs`) with its plow, ladder, hatch and roof, the Avogadro (`avogadro.rs`), screechers and their lights (`screechers.rs`), the Jet Gun
  (`jet.rs`), a power switch that turns off again. Quest: `spire.rs`.
- Die Rise: moving lifts (`cabs.rs`), leaper rounds (`leapers.rs`). Quest: `heights.rs`.
- Mob of the Dead: dogs, afterlife, gondola, traps, benches, the plane to the bridge, Brutus (`brutus.rs`).
  Quest and bridge fight: `reckoning.rs`.
- Origins: generators, weather, the tank, the robots, the staffs and their trials, portals, digging, the Maxis Drone,
  the Panzersoldat (`panzer.rs`; `special 1` lands him in front of you). Quest: `ascent.rs`.
- Buried: the mansion's ghosts (`haunt.rs`) and the giant (`giant.rs`): key, booze, candy, and the barricades he breaks.
  Quest: `mined.rs`. The maze that grows another way, and its fountain, which carries you to town once both are broken: `hedges.rs`.
- What is built from parts: `benches.rs`, `gear.rs` (the dead break what stands in their way), `shields.rs`. Drawn wall guns: `chalk.rs`.
- `sandbox zombies special 10` does the next step of a map's great quest, to look at a later one.
  On Buried `special 6` puts you where the step goes on (the orb, the next bell, a target), looking at it.

- These maps leave machines, boxes, wall guns and boards to scripts. `asset_world/src/bo2_zombies.rs` turns the spots in
  a map's text into the things themselves, worded as BO1's maps word them. `bo2_zombies_place` says which mode and part
  of a zone a level key plays (Town, Farm and Depot are all `zm_transit`); `arrange` holds what a map's script moves.
- Unseen walls that are models (the edge of Town, Die Rise's lifts): `lane/bo2_fences.rs`. Chalk: `bo2_chalk.rs`.
  Effects such as eyes: `bo2_effects.rs`.
- Fog: a BO2 world has boxes with a fog of their own (`T6FogVolume`, `world_t6.rs`), eased between in
  `drawsurf/fog.rs`. This goes for every BO2 map, multiplayer too. Only the first of the four fog sets is used.
- Eyes: blue on Die Rise and Buried, red on Mob, yellow elsewhere (`zombie_glow.rs`).
- `zombies/strays.rs`: whoever falls out of a map is put back where they last stood; Black Ops 2 kills them.

Different from Black Ops 2 on purpose, until the real thing is built:
- Tombstone's machine does nothing for a lone player, as in the real game.
- The great quests can be done alone. What needs several players at once asks for as many as there are: a turbine,
  trample or light that one player has left behind counts on, and bells, targets and levers are fewer or wait longer.
  `heights.rs`, `mined.rs`, `ascent.rs` and `spire.rs` each say what they ease.
- Buried has no Time Bomb: Richtofen's minute in the dark starts at the guillotine.
- An EMP grenade stuns the dead, sends the Avogadro off and puts out TranZit's lights. It does not stop perk machines.
- A Jet Gun that has flown apart is taken from its bench again, not put together from parts.
- What goes from map to map (`cards.rs`): each of TranZit, Die Rise and Buried has a navigation card for another's table, and remembers
  which side its quest was last done for. With all three for one side and all three cards used, the machine in Buried's courthouse
  turns round; its button plays that side's ending. Kept by the host in `Settings/Profile/navcards.txt` (beside the settings file when
  `JMOD_SETTINGS_PATH` is set). Black Ops 2 wants four players who have each done it; here everybody in the match shares the host's record.
- Mule Kick: a third gun joins the two (`GIVE_ANOTHER`), and is lost with the perk.
- The bus's ladder and hatch, and the diner's hatch, are climbed with the use key; Black Ops 2 has one mantle up.
- Mule Kick on Origins stands in the closed crypt.

### Guns from other games

Game Setup's PISTOL and MYSTERY BOX rows open one window (`console/src/zombies_guns.rs`) with every installed game's guns. The picks
are `ui::ZombiesGuns`, kept in `Settings/zombies_guns.txt` (`JMOD_ZOMBIES_GUNS=<file>` for a test run), and reach the match as
`sim::ZombiesPicks`. The box holds the map's own, those and the picks, or only the picks. A gun made for multiplayer hits three
times as hard here and carries eight clips (`GUEST_DAMAGE`, `guest_stock`). `JMOD_MENU_SHOT_TOUR=zguns` photographs the window.

### Special bombs in multiplayer

`sim/src/strange_bombs.rs`: Monkey Bombs, Gersh Device, Matryoshka Dolls and QED as lethal grenades in any match. Bots
do not run to a Monkey Bomb.

### Open

Written, never tried in a match:
- Co-op between two computers. Two copies on one Mac, over a relay on that Mac, play a whole Kino match: public
  lobby, Find Lobbies, down, revive, watching, next round, Game Over, the host quitting. Only Kino was tried.
- Watching a teammate shows their gun in your own arms: only the local player's arms are loaded for each gun.
- Moon's gate lamps turning green (seen red only).
- The four later perks (PhD Flopper, Stamin-Up, Deadshot, Mule Kick): effect, bottle and sound names are guesses.
- Shi No Numa: two of the four hut traps. Der Riese: the traps at the two bridge buildings.
- Nacht's cabinet doors swinging, a betty under a zombie. The sickle on Call of the Dead.
- Moon's jump height (`MOON_JUMP`) is a guess; the wave gun is unchecked.

- Called for in a script but not tried: Call of the Dead's second rope and Baby Maker, the minecart's way back,
  the hacker on doors, perks, box, windows and power-ups, monkeys and buttons with more than one player.

Missing:
- Five: the plate on the lift's button; nothing in the map's files says what it does.

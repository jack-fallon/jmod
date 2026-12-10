# Skate 3 in MW2

Skate 3 skating inside [IW4L](https://github.com/vladtrc/iw4L), the from-scratch
Rust Modern Warfare 2 runtime. Walk around any MW2 map as a soldier, pick
**Skateboard** from the mod menu (N) or the Sandbox spawn menu (Tab), and drop onto a board driven by Skate 3's own physics, tricks and grinds.

No game files ship with this repository or its releases. You bring your own
MW2 and Skate 3.

## What you need

- **Call of Duty: Modern Warfare 2** (2009, PC) with its multiplayer files. The
  Steam version works.
- **Skate 3 for Xbox 360, extracted**: its `default.xex` with the game's
  `data` folder beside it.
- An **Xbox / XInput controller** to skate.

### Where does `default.xex` come from?

`default.xex` is the game's executable in the root of the Skate 3 disc, next
to `data`. It never comes on its own. You get it by extracting your own copy:

- **ISO of your disc**: run
  [extract-xiso](https://github.com/XboxDev/extract-xiso)
  (`extract-xiso -x "Skate 3.iso"`) and use the folder it creates.
- **Games on Demand / Marketplace copy** from a 360 hard drive: open the
  container with a tool such as Velocity and extract it.

Either way you end up with a folder like this. Select its `default.xex`:

```text
Skate 3/
├── default.xex
├── data/
└── ...
```

**ISO files themselves do not work.** Only the extracted `default.xex`.

## Install and play (Windows)

1. Download `IW4L-Skate-windows-x64.zip` from
   [Releases](../../../releases/latest). Extract it into its own folder,
   somewhere you can write to (not Program Files).
2. Double-click `iw4l.exe`.
3. It looks for MW2 in your Steam libraries and asks you to confirm. If it
   can't find it, or you say no, select the MW2 folder yourself (the one
   with `iw4mp.exe` and `zone`).
4. Select your Skate 3 `default.xex`. In a few seconds it copies out only what
   skating needs into `skate-data/`: the skater model, animation banks, state
   graphs, input and physics settings. Your game folders are never modified.
5. The menu opens. Every later double-click goes straight to the menu.

Both folders are saved in `.env` next to `iw4l.exe`. Delete `.env` (and
`skate-data/`) to run the setup again.

## Controls

| | |
|---|---|
| mod menu (N) → Skateboard, or Sandbox spawn menu (Tab) → Weapons → Skateboard | get on / off the board |
| J (Minecraft world only, `console/src/plugin.rs`) | get on / off the board |
| controller | skate (Skate 3 flick-it controls) |
| keyboard (no controller) | W push, S brake, A/D steer, arrows = right stick (Down then Up: ollie), Q/E grab |
| `~` | console: `skate on`, `skate off`, `skate status`; `skate_pad <hex> [lx ly rx ry] \| off` holds a pad state for scripts |

While skating, a bar at the top lists the controls and a panel above the ammo
counter shows both sticks, the flick stick with a fading trail.

## Known issues

- Bodies from dying while skating used to pile up where you kept dying; MW2 keeps up to eight
  corpses. In Sandbox they now go after 15 s (`sim/src/corpse.rs` `SANDBOX_CORPSE_MS`).
- The skate simulation still sometimes produces NaN state (seen right after landings). It is
  repaired before each solve (`physics/solve.rs` `repair_non_finite`, logged `SKATE_REPAIRED`);
  a step that still fails respawns the skater at the last good spot (`SKATE_RECOVERED`), then
  rebuilds the session from the cached map collision (`SKATE_REBUILT`). More than 5 failures
  in 3 s stops Skate until the next map. `SKATE_NAN_PROBE=1` logs the first stage that went
  non-finite (`SKATE_NAN_FIRST`). Motion-graph producers not ported yet (e.g. AirDismounting)
  are skipped and logged once (`SKATE_PRODUCER_UNPORTED`).

## How it works

| piece | where | what |
|---|---|---|
| skate simulation | [`skate/crates`](../skate/crates) | Skate 3 physics, animation graph and grind code from [SK8-ENGINE/skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) at `cb79689`, run as a worker the soldier hands control to |
| skate mode | [`crates/graphics/render_anim/src/skate.rs`](../crates/graphics/render_anim/src/skate.rs) | toggling, feeding MW2 map collision to the skate world, posing the soldier from the skater. One session loads at launch (~25 s, in the menus); each map only swaps in its collision and rails (`Job::Map`, a few seconds) |
| grind rails | [`crates/graphics/render_anim/src/skate/rails.rs`](../crates/graphics/render_anim/src/skate/rails.rs) | finds grindable lips in any map's collision: walkable edges where the ground drops away and nothing rises, merged and chained into rails. The probes run on every core (Terminal: 31 s → 3.4 s) |
| HUD | [`crates/interface/console/src/debug_move.rs`](../crates/interface/console/src/debug_move.rs) | the controls bar and the stick display (`update_skate_sticks`) |
| retarget | [`crates/graphics/render_anim/src/skate/rig.rs`](../crates/graphics/render_anim/src/skate/rig.rs) | maps Skate 3 bones onto the MW2 soldier skeleton |
| board | [`crates/content/assets/src/skate_board.rs`](../crates/content/assets/src/skate_board.rs) | derives `board.json` and `rig.json` from the converted skater model on first run |
| setup | [`crates/app/launcher/src/first_run.rs`](../crates/app/launcher/src/first_run.rs) | the double-click flow: find MW2, pick `default.xex`, run the converter, write `.env` |
| converter | [`skate/converter`](../skate/converter) | `iw4l-skate-convert.exe`: runs only the skate engine's core and skater exports on the player's own `default.xex` |

## Building

Build IW4L as usual ([`BUILD.md`](BUILD.md)). The
skate crates are plain path dependencies.

A release folder is:

```text
IW4L-Skate/
├── iw4l.exe                     cargo build --release -p launcher
├── skate/iw4l-skate-convert.exe skate/converter/build.ps1
├── skate/licenses/              Python, NumPy, Pillow, UTT, Custom Engine Layer
└── LICENSE NOTICE OFL-Oxanium.txt COPYING-FreeFont.txt
```

`skate/converter/build.ps1 -SkateEngine <checkout> -Out <folder>` packages the
converter from a skate-3-rust-engine checkout at `cb79689`. It needs Python
3.13 with `pyinstaller`, `numpy` and `Pillow`, plus `rustc`.

Unofficial fan project, not affiliated with Activision, Infinity Ward or EA.

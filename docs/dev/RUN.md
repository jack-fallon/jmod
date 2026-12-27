# Run and poke the live game

How to touch the live process. Observation is [`TRACING.md`](TRACING.md).

```bash
set -a; . ./.env; set +a          # JMOD_GAMES; DISPLAY=:0 if the session has none
make map mp_boneyard CMDS='spawn assault; wait 2s; quit'
cargo run --profile play -p launcher -- map iw5:mp_overwatch --cmds '…'
```

`make` passes no foreign flags through: in the `Makefile` it is `CMDS`, on the
binary `--cmds`. The colon is a GNU make pattern, so `make map iw5:…` fails —
write `make map ZONE=iw5:mp_overwatch` or use `cargo run`. Recipes: `make
scenario`, `chaos`, `bench` ([`BENCH.md`](BENCH.md)), `bench-live`, `lifecycle-*`
(`*_CMDS` in the `Makefile`). Live recipes use `[profile.play]`; LTO is `PROFILE=release`.

**Controls are frozen until the match starts.** `sim::step` allows movement only
in `MatchPhase::Playing`; `hold +attack`, `+forward` and `move` do nothing before
then. You wait out `PLAYER_WAIT_MS` 15 s + `MATCH_START_MS` 5 s
(`crates/game/gamemode_iw4/src/prematch.rs`) — bots (≥ 2 live players) cut the first
timer short, a single-player script waits the full 20 s. The verb is shorter:
`wait world; spawn assault; force_match_start; wait 1s; …`, and a script
involving firing, hits or decals **lies with a zero without it**.

**Sync by default.** Ritual `wait`s are unnecessary: a command holds the FIFO
until its own fact — `map`/`demo`/`play` until the swap plus GPU-ready
`WorldScene::spawned`, `spawn` until `AppScreen::InGame`, `move`/`look`/`tp`
until a matching presented pose, `force_match_start` until `Playing`,
`disconnect` until the hold is torn down. `wait Ns` remains, for pacing and
observation windows. The `&` suffix is a loud refusal to wait (`map mp_rust &`),
`!` jumps the queue (in bash write `disconnect !`, or history expansion bites).
The 120 s gate timeout aborts the rest with an echo; parsing is
`crates/interface/console/src/`. Hand-typed `dump`/`clip`/`screenshot` pass through any
wait while preserving the queue, which inside `--cmds` takes an explicit `!`.
A hand-typed `quit`/`exit`/`disconnect` goes further: it jumps **every** hold,
`wait 60s` included, and releases it. A `quit` written into `--cmds` does not —
it is part of the script and waits its turn.

## Verbs and traps

Press **F12** for a PNG screenshot, or rebind **Take Screenshot** in
**Options → Keyboard → Actions**. The console command is `screenshot [name]`.
Unnamed captures get unique filenames in `Screenshots`.

`map spawn class give attach name kill damage move tp look nudge press hold
release bind bot wait mark record stoprecord clip demo dump screenshot ui disconnect quit
finish_run`
plus the debug `force_match_start` / `showpos`, and `ps3` / `x360` / `pchud` /
`autohud` for the HUD's button prompts. `quit` leaves now and abandons
whatever screenshot was queued or half-written; `finish_run` is the scripted
ending that waits for those files first. `disconnect` leaves the session, not
just the world — it also leaves the room, or closes it when hosting, and works
with no map installed. `bot` is
`add | dummy | hold | tp | give | fire`; `dump [name]` writes the current snapshot into
`dumps/`. `clip` writes the last available 45 s into `clips/<ULID>/` (demo + dump)
on host and clients — the host records authority, a client the snapshots it
received plus its own presented state; `demo LATEST` plays it back.

* ADS is `hold +speed_throw`, not `+speed`;
* bolt action (`fire_type=1`): `hold +attack` is **one** shot, and a full
  magazine will not reload itself (`press +attack` ×N, then `press +reload`);
* `look` without `LookState` only writes `ps.viewangles` — no aiming;
* `give` takes a namespace: `give t5:weapon/psg1_acog`, `give iw5:weapon/msr`.
* custom classes live in `Settings/Profile/classes.txt` (one tab-separated
  row per class); delete it to get the presets back.

* `JMOD_GAMETYPE=sandbox` starts `map <name>` in that mode (Free-for-All without
  it); the `sandbox` verbs do nothing in any other mode;
* `JMOD_CLASSES_PATH=<file>` reads classes from another file (a missing one gives
  the presets), for runs with `JMOD_SKIP_GAMES` where the saved class's gun is gone;
* `JMOD_CODOL_GUNS=0` leaves CoD Online's guns out of jmod, `JMOD_NX1_GUNS=0` NX1's.

## Pictures without a visible window

`JMOD_OFFSCREEN=1` draws the game into a texture of its own, so `screenshot` works with the screen
locked or the window covered. Nothing shows in the window. Frame rates read there are not the
player's.

## What is using the memory

A full install (every game) holds about 17 GB on Rust. Keep these that way:
textures and shader text stay in the cache's files, mapped; only the map's own
textures go to the GPU whole, the rest by their small mips until first drawn
(`scene/tail_images.rs`; `JMOD_WHOLE_TEXTURES=1` turns that off, to compare
pictures); materials and third-person skeletons are made when first shown. To see what holds the rest, by call stack:

```bash
cargo build --profile perf -p launcher --features heap_profile --target-dir target/heap
dsymutil target/heap/perf/jmod-game -o /tmp/jmod.dSYM
JMOD_HEAP_PROFILE=/tmp/jmod.prof target/heap/perf/jmod-game map mp_rust
python3 scripts/heap-profile.py /tmp/jmod.prof /tmp/jmod.dSYM/Contents/Resources/DWARF/jmod-game 4 40
```

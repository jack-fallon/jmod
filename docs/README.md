# jmod docs

## For players

- [Player guide](players/GUIDE.md): installing, first start, the jmod folder, maps, LAN play, troubleshooting. It ships in the release zip as `README.md`.
- [Setup by platform](players/SETUP.md): getting the games' files and pointing jmod at them.

## For developers

Short files on what lives where and how to poke the live game. Keep them short: nobody opens a long file twice. The code itself is laid out in [`crates/README.md`](../crates/README.md).

### Start here

| file | about | when to read |
|---|---|---|
| [`BUILD.md`](dev/BUILD.md) | system packages per distro (Fedora / Debian / Arch), macOS | before your first build |
| [`RUN.md`](dev/RUN.md) | running (`make map`, `--cmds`), controls frozen until `Playing`, `force_match_start`, sync-by-default, the verb list and the traps | before your first live run |

### How the engine works

| file | about | when to read |
|---|---|---|
| [`MAP-LOAD.md`](dev/MAP-LOAD.md) | map load: the `session` → `assets` → install transaction, the `load_prepared_match` walk, the lane by `ZoneGame`, the artifact cache | a zone won't load, an asset went missing, "why didn't the match come up" |
| [`ENTITIES.md`](dev/ENTITIES.md) | the `TickInput → sim::step → Snapshot` funnel, the `entity_iw4` taxonomy (`EntityState` / `Centity` / `ET_*` / trajectories), what sits where in `sim` | gameplay, networking, replay |
| [`SIM-STEP.md`](dev/SIM-STEP.md) | `sim::step`: one `TickInput` → `Snapshot` funnel for authority, prediction and replay; `StepReason`; what makes a step deterministic | touching the step, prediction or replay |
| [`RENDER.md`](dev/RENDER.md) | the nine crates of the island, the frame path `IR → cull → one drawsurf list → tess → material → SM3 → wgpu`, GPU-side ownership, the `d3d9_*` border | touching the picture, techsets, lighting |
| [`CAMOS.md`](dev/CAMOS.md) | weapon camos: each game's table, where a worn material comes from, how BO1 and BO2 draw theirs | adding a camo or a game, a gun wearing the wrong thing |
| [`ANIM.md`](dev/ANIM.md) | three floors: `anim_iw4` (facts and curves), `xmodel_runtime` (tree and pose), who picks the clip (`sim` / `render_frontend/adapters/anim/`) | viewmodel, skeleton, bone hits |
| [`BOTS.md`](dev/BOTS.md) | host AI: the per-tick pipeline, what a probe that never ran may not claim, the shared query budget, resumable routes, fighting from a position | bot decisions, bot movement, "why is it standing there" |
| [`FFI.md`](dev/FFI.md) | native data ownership, lifetimes, nullability and Perfetto adapters | changing a native boundary or diagnosing trace failures |

### Modes

| file | about | when to read |
|---|---|---|
| [`SANDBOX.md`](dev/SANDBOX.md) | Sandbox mode: the flat map built over a host zone, the Sandbox game mode, props and the Tab spawn menu | changing the sandbox map, props or the spawn menu |
| [`SKATE.md`](dev/SKATE.md) | Skate 3 mode: what you need, where `default.xex` comes from, setup, controls, how it works, building a release | playing or changing the skate mode |
| [`ZOMBIES.md`](dev/ZOMBIES.md) | Call of Duty Zombies: Black Ops' zombies maps in an app and engine of their own (`zombies/`), which maps work, World at War and Black Ops II | playing or changing Zombies |

### Future Warfare (NX1)

| file | about | when to read |
|---|---|---|
| [`FUTURE-WARFARE.md`](dev/FUTURE-WARFARE.md) | Separate Future Warfare development, shared foundation and JMOD export boundary | NX1 project direction and launching this fork |
| [`NX1-MAPS.md`](dev/NX1-MAPS.md) | Experimental NX1 map import with JMOD gameplay and simplified source-textured materials | testing or changing the NX1 map adapter |
| [`NX1-WEAPONS.md`](dev/NX1-WEAPONS.md) | Native NX1 weapon imports, source assets and limitations | selecting or extending NX1 weapons |
| [`NX1-WEAPON-ROSTER.md`](dev/NX1-WEAPON-ROSTER.md) | Imported native NX1 gun keys and magazines | choosing a source weapon |

### Performance

| file | about | when to read |
|---|---|---|
| [`TRACING.md`](dev/TRACING.md) | native `.pftrace` — the only runtime truth; picking a UUID, the manifest, `JMOD_PERF`, SQL | traces, scenario SQL, why a frame took 80 ms |
| [`BENCH.md`](dev/BENCH.md) | `make bench`: the map-load waterfall and stage `exclusive` time, frame time as a span tree, the render/GPU/work counters, and the run package (`manifest.json`, `summary.json`); in-process, no trace needed | "where did this run spend its time" |
| [`PERFORMANCE-HISTORY.md`](dev/PERFORMANCE-HISTORY.md) | the frame-time work in this fork: before/after numbers and every change | "why is it faster", profiling |

### Online

| file | about | when to read |
|---|---|---|
| [`MASTER.md`](dev/MASTER.md) | your own master over ssh from the machine with the clone: `cargo xtask master install`, a self-signed certificate with no domain, what to hand players | standing up a relay for yourself or your friends |
| [`MASTER_CONTROL_AUDIT.md`](dev/MASTER_CONTROL_AUDIT.md) | an audit of the master server's control paths | changing the master

### Background

| file | about | when to read |
|---|---|---|
| [`UPSTREAM-IW4L.md`](dev/UPSTREAM-IW4L.md) | upstream IW4L's own README, which jmod is built on | what IW4L is

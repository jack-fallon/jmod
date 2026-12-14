# IW4L

<p align="center">
  <img src="../screenshots/bomb-plant.jpg" width="49%">
  <img src="../screenshots/tanker-explosion.jpg" width="49%">
</p>

IW4L is a Call of Duty runtime written from scratch in Rust, on
[bevy](https://bevyengine.org/) and [wgpu](https://wgpu.rs/). Point it at a copy
of MW2 you already own and it loads that install's data into its own engine.

The on-disk layouts came out of reverse engineering the original binaries and
reading public technical references.

This whole project is written by an LLM.

## Status

No releases yet: you build it from this tree. Nothing here is stable either —
the API, the config format, caches and the wire protocol all change between
commits, so everyone in a session needs to be on the same one. Expect bugs and
desyncs.

The network side is for arranged playtests among people who already agreed to
play; it has never been vetted for lobbies full of strangers. IW4L sends nothing
home, and diagnostic files sit on your disk until you attach them to a report.

## Architecture

| | |
|---|---|
| assets | MW2 zones read natively; MW3 and Black Ops land in the same `asset_iw4` IR. |
| shaders | Retail D3D9 SM3 tokens translated to WGSL, so no DirectX at runtime. |
| rendering | One sorted drawsurf list; only the tess emitters fork per surface type. |
| physics | Fixed 17 ms step on its own accumulator. Framerate changes nothing about how a body falls. |
| simulation | One `TickInput → sim::step → Snapshot` funnel for server, prediction and replay. |
| network | Custom p2p wire over UDP: deltas, reliability, reconciliation. A QUIC master only introduces peers. |
| platforms | Linux, macOS (Metal) and a portable Windows build. |

Retail protocols, the original ABI and patched executables are out of scope.
IW4L clients talk to IW4L clients.

<p align="center">
  <img src="../screenshots/terminal-sniper.jpg" width="49%">
  <img src="../screenshots/jungle-crossbow.jpg" width="49%">
</p>

## Game data

`JMOD_GAMES` points at the folder holding your game trees. No assets ship in
this repository or in any release, and IW4L is unaffiliated with the rights
holders of the original games.

Those trees are read only. IW4L never patches them, swaps files in them or
writes anything back; caches, settings, demos and logs land in
`Data/` next to the IW4L binary.

## Build and run

System packages first: [`docs/dev/BUILD.md`](BUILD.md) (Fedora / Debian /
Arch — compiler, ALSA, udev, X11/Wayland headers; macOS — Xcode command line
tools).

```bash
cp .env.example .env          # JMOD_GAMES — folder containing the game trees
make map mp_boneyard          # run a map
make map mp_boneyard CMDS='spawn assault; wait 2s; quit'
make help                     # every recipe
```

Live runs use `[profile.play]`, a development build with optimizations turned
on. `PROFILE=release` builds the real release binary.

## Documentation

Implementation notes live under `docs/`, one short file per area. Start at
[`docs/README.md`](../README.md).

| file | about |
| ---- | ----- |
| [`docs/dev/BUILD.md`](BUILD.md)         | system packages per distro, macOS, Windows cross prerequisites |
| [`docs/dev/RUN.md`](RUN.md)           | running the game, console scripts, commands and traps |
| [`docs/dev/TRACING.md`](TRACING.md)         | Perfetto tracing and performance analysis             |
| [`docs/dev/RENDER.md`](RENDER.md)     | rendering pipeline                                    |
| [`docs/dev/MAP-LOAD.md`](MAP-LOAD.md) | map loading and asset installation                    |
| [`docs/dev/ENTITIES.md`](ENTITIES.md) | simulation data flow and entity taxonomy              |
| [`docs/dev/SIM-STEP.md`](SIM-STEP.md) | simulation step architecture                          |
| [`docs/dev/ANIM.md`](ANIM.md)         | animation system                                      |
| [`docs/dev/MASTER.md`](MASTER.md)     | running your own master server                        |

## Contributing and support

A personal, experimental project. Bug reports are welcome and get no promised
fix date. [`CONTRIBUTING.md`](../../CONTRIBUTING.md) says what a useful report
contains and how changes get reviewed; security reports go to
[`SECURITY.md`](../../SECURITY.md).

## Acknowledgements

IW4L ships none of the code below. It was read against all of it.

* [OpenAssetTools](https://github.com/Laupetin/OpenAssetTools) and its
  [iw4x-x64 fork](https://github.com/iw4x-x64/oat) — modding tools whose
  asset-structure headers document the on-disk layouts IW4L reads.
* [IW4x](https://github.com/iw4x/iw4x-client) — a custom client for MW2 (2009),
  a cross-reference for asset and protocol behaviour.
* [KisakCOD](https://github.com/SwagSoftware/KisakCOD) — an open-source CoD4
  reimplementation, a cross-reference for engine structure one generation over
  in the same family.
* [Ghidra](https://github.com/NationalSecurityAgency/ghidra) — the framework the
  original binaries were read with.

<p align="center">
  <img src="../screenshots/industrial-daylight.jpg" width="49%">
  <img src="../screenshots/domination-capture.jpg" width="49%">
</p>

## License

IW4L is licensed under the [Apache License 2.0](../../LICENSE), and
[`NOTICE`](../../NOTICE) holds the copyright notices, the licences of the projects
above and the bundled fonts. That licence covers IW4L's own source code. Call
of Duty, Modern Warfare, Black Ops and the related assets, trademarks and
intellectual property belong to their respective owners.

## Ported 2026-12-13

- Stair smoothing (#122): `StepView` in `render_anim/src/occupancy/view_kick.rs` eases the
  eye over steps up to 18 units (not while mantling or on ladders).
- Offhand pickups (#122): `sim/src/item.rs::grab_number` puts claymores, grenades and other
  offhand items in the offhand slots instead of swapping them for the gun in hand. jmod's
  planted-throwable retrieval stays in `retrieve.rs`.
- Bink 1 decoder (#118): `crates/formats/bink`, copied as-is and not yet used by the game.
  `cargo test -p bink -- --ignored` decodes the retail videos named by `JMOD_BINK`. See
  `docs/dev/CAMPAIGN.md`.
- Not ported: the Bevy removal, Theater→Blender export (#121), campaign scripts (#117/#119).

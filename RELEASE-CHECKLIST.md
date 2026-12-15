# Release checklist (jmod + Future Warfare, macOS)

Started 2026-11-18 on branch `release-packaging`. The plan: move to the Mac Studio (M5
Max) ([../TRANSFER.md](../TRANSFER.md)), test and optimise there, then release. Sorted by
priority:

- **P0 Needed:** nothing is published until every item is done.
- **P1 Should:** expected in a first public release; ship without one only knowingly.
- **P2 Nice to have:** improves the release but doesn't hold it.
- **P3 Later:** after the first release.

## Done in the first pass

- [x] `mac-launcher/package.sh` makes `dist/jmod-<date>-macos-<arch>/` containing `jmod.app`, `Future Warfare.app`, `Licenses/`, `README.md` (from `docs/players/GUIDE.md`) and a zip.
- [x] The game (`jmod-game`, `jmod-master`) sits inside `Contents/MacOS`. The working folder is the jmod folder beside the apps (Maps, Screenshots, Logs, Settings, Data).
- [x] On first run, the launcher asks for the game folders (`launcher.m`). It seeds the starter sandbox maps from `Contents/Resources/Data` without overwriting anything.
- [x] Starter maps follow your edits: `package.sh` first runs `mac-launcher/sync-starter-maps.sh`, which copies each starter map (and its thumbnail) from your `Maps/` folder into `mac-launcher/defaults/sandbox/maps` when yours differs, and lists what it changed. Commit those files with the release. `sync-starter-maps.sh --check` only lists them. A new map ships once you copy it into `defaults/sandbox/maps` yourself; maps rebuilt from code (rooftops, industrial, ssx) are skipped.
- [x] No game files: `package.sh` fails if any `.ff/.iwd/.xpak/.iwi/.sabs/.sabl/.pak/.xex` file ends up in the output.
- [x] No updater: only `-p launcher -p jmod-master` are built, and `package.sh` fails if anything named `*updater*` ends up in the output.
- [x] LICENSE, NOTICE and the two font licences that NOTICE requires are inside each app and beside the apps.
- [x] Branding: the official Call of Duty logo is hidden on jmod's title screen (`screens/jmod.rs`). jmod's window title is now "jmod", not "iw4l". jmod's icon is its own. Future Warfare keeps its logos.

## P0 Needed

Legal and licences:
- [x] **Faith Runner:** upstream added an MIT license. Include its copyright and license in source and release bundles.
- [x] **MinecraftOSS:** record the matching public source, upstream Apache 2.0 license, and attribution.
- [ ] **ffmpeg licence:** an LGPL build (no `--enable-gpl`), with its licence text in `Licenses/`.
- [x] **Disclaimer:** "not affiliated with…", in the player README (done) and on the GitHub release page.

Apple Silicon (the first things to do on the Mac Studio):
- [ ] Native arm64 build. It has cross-built on the iMac but has never run.
- [ ] Main menu, then Sandbox mp_rust: rendering (Metal), keyboard and mouse, controller (gilrs), sound (CoreAudio).
- [ ] One map from each loader: MW2 (iw4), MW3 (iw5), COD4 (iw3), WaW (t4), BO1 (t5), BO2 (t6, DXBC/SM5 shaders), Minecraft.
- [ ] **arm64 ffmpeg for Future Warfare's XMA audio.** The only ffmpeg here is the Intel one in `context/externals/ffmpeg-intel`. Build a static arm64 (or universal) ffmpeg with only what XMA decoding needs, then run `package.sh --ffmpeg <path>`. For development, Homebrew's `/opt/homebrew/bin/ffmpeg` is picked up.
- [ ] Future Warfare on an NX1 map, with sound.

The release bundle:
- [ ] `./mac-launcher/package.sh` on the Mac Studio. Then, in a fresh user account: the first-run picker with **only MW2** installed, Play into a map, quit, relaunch, then Game Folders….
- [ ] Gatekeeper: download the zip through a browser (so macOS quarantines it) and follow the player guide's (docs/players/GUIDE.md) steps on the macOS version the Mac Studio ships with.
- [ ] Without the portal gun and gravity gun models (`Data/models`, Valve's, never shipped), the Sandbox tools must not crash or show broken models.
- [ ] **Launcher, games that weren't picked:** when every picked game sits in one parent folder, the launcher passes that parent as `JMOD_GAMES`, so any other game folder in it loads too, with no Games switch. Skip those folders through `JMOD_SKIP_GAMES`, or use the links folder.
- [x] **How a Mac player gets MW2's files:** the player README says "the PC version". Spell it out: Steam's Windows depot through steamcmd, or a CrossOver/Whisky Steam install. The launcher already finds CrossOver Steam libraries.

- [ ] **Build paths in the binary:** package with `mac-launcher/package.sh`, which remaps local build paths and scans both apps for embedded home paths before creating the ZIP. Review Git author and committer metadata separately.

Release decisions:
- [x] Version scheme. `build.sh` stamps the date (`2026.11.18`); the git tags are upstream's `v0.1.0-demo.N`.
- [x] Where it is published: GitHub Releases on jack-fallon/jmod, with the zip, release notes and known issues.
- [x] Repo `README.md`, "How to play": it still points Mac players at the Tk `jmod-launcher`. Point it at the release apps, and keep the build-from-source steps for developers.

## P1 Should

- [ ] **Load time.** mp_rust took 134 s to spawn on the iMac: about 84 s of GPU warm-up (8,349 images plus pipelines), 0.3 s for the map, and the rest preparing every installed game's guns. Measure on the M5 Max first. Then try a pipeline cache on disk, lazy image upload, and preparing each game's guns only when needed.
- [ ] **Graphics on Apple Silicon:** pipelined rendering is off there (`bootstrap/src/plugins.rs`), so recheck that on the M5. Add launcher window sizes for 5K/6K displays and frame limits above 120 Hz.
- [ ] **Universal build** (`package.sh --arch universal`) so one download runs on Intel and Apple Silicon. Or ship two zips.
- [ ] **LAN:** host on the Mac Studio and join from the iMac, and the reverse, with the release bundles. This includes the ca.pem picker for joiners, which has never been tested.
- [ ] **Player README:** a troubleshooting section (logs are at `jmod/Logs/game-stdout.log`), controller support, screenshots.
- [x] **Release notes with known issues** (list below).
- [ ] **Test Future Warfare by hand:** a full match, bots, Sabotage by eye.
- [x] **Crash reporting:** "Logs…" in the launcher opens the folder. Add a line on how to send a log with a bug report.

## P2 Nice to have

- [ ] **Developer ID signing and notarization** ($99 a year). With it, players skip the Gatekeeper steps. Sign `jmod-game`, `jmod-master` and `ffmpeg` one by one with `--options runtime --timestamp`, then sign the bundle (no `--deep`), then `notarytool submit` and `stapler staple`.
- [ ] **Skate 3 in the release apps.** Release mode has no `.env`, so skating is off. It needs a picker for the extracted `default.xex` plus the converter; or keep it a developer-only feature.
- [x] **Remove `crates/updater` from the workspace.** Deleted, with the Windows release pipeline.
- [ ] **NEON/portable SIMD** for `render_anim/src/anim/xmodel_pose.rs`, which has SSE for x86_64 only (arm64 uses the scalar path). Only worth doing if it shows up in profiles.
- [ ] **Graphics presets** tuned for the M5 Max.
- [x] **A "new version available" link** in the launcher. It only opens the release page and never downloads (no auto-updates).
- [ ] **A DMG** with an Applications shortcut, in place of the zip.

## P3 Later

- [ ] Windows build: `crates/app/launcher/src/first_run.rs` still has upstream's dialog title "2010 Rust Rewrite Mashup" and only looks for MW2.
- [ ] Linux build.
- [ ] An in-game front end (Games on and off, LAN browser) replacing parts of the launcher dialog.
- [ ] LinkedIn posts and the demo video. A separate chat handles these: the Mac-ports post first, the jmod post at release.

## Branding audit (jmod only; Future Warfare keeps its logos)

| Found | Where | Proposal |
|---|---|---|
| Call of Duty logo (`logo_cod2`) on the title screen | `crates/interface/ui/src/screens/jmod.rs` | Already removed in jmod |
| Window title "iw4l" | `crates/app/diag/src/edition.rs` | Done: now "jmod" |
| MW2 main menu background and cloud overlay | `screens/jmod.rs`, read from the player's MW2 files | Keep: no logo in it and not shipped. Could be replaced with jmod's own art later (P2) |
| Game names as labels ("MW2 MAPS", "BLACK OPS MAPS", Create-a-Class game headers, the launcher's game list) | `ui/src/screens.rs`, `class_setup.rs`, `launcher.m` | Keep: they only say which game content comes from |
| "Call of Duty …" folder names used to find Steam installs | `asset_transport/src/discover.rs`, `first_run.rs` | Keep: these are only used to find folders |
| App icon | `mac-launcher/icons/jmod.icns` (a "J") | Keep: it is jmod's own |
| Windows first-run title "2010 Rust Rewrite Mashup" | `crates/app/launcher/src/first_run.rs` (Windows only) | Rename for the Windows release (P3) |

## Known issues for the release notes

- The skateboard is invisible on some maps, and Faith Runner does not step up kerbs or stairs.
- BO2: some gloss issues. Hands are wrong in some games.
- Skate 3 industrial: the quarry textures are wrong (deferred).
- Future Warfare: the HUD shows no ammo count in the G3's launcher mode.

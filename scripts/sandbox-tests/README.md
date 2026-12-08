# Sandbox test scripts

Scripted play tests used while building Sandbox features (Claude sessions,
2026-10). Build first: `cargo build --profile play -p launcher`.

- `run.sh <log> <map> "<cmds>"` — one scripted run with `test-settings.cfg`
  (a test profile with render_scale 1.00:
  in-game `screenshot` is black below 1.0, and when the game window is not
  frontmost — the shot scripts keep it in front).
- `crawlshots.sh <prefix>` — Spider-Man wall crawl on the Rooftops tower
  (`swing; look 150 -45; zip` holding forward), 8 screenshots and a sheet.
- `swingshots.sh <prefix>` — three web swings, releases and a landing.
- `usb-backup.sh <mounted backup folder>` — rsync backup of JMOD and the NX1
  port (skips build output and caches).

Screenshot sheets need Pillow: `iw4l-artifacts/skate-venv/bin/python`.
Logs and sheets go to `$IW4L_TEST_DIR` (default `~/.cache/iw4l-tests`).
Traps: `thirdperson` toggles (check `third_person=` in the settings first);
commands a menu click or `sandbox skin` queues (e.g. a reload) run only
after the --cmds script ends.

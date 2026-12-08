#!/bin/zsh
# usage: run.sh <log name> <map> "<console script>"
# Launches the play build with the test settings (render_scale 1.0, so in-game
# `screenshot` works; third_person=true) in a Sandbox match and runs the
# --cmds script. Logs go to $IW4L_TEST_DIR (default ~/.cache/iw4l-tests).
HERE=${0:A:h}
SP=${IW4L_TEST_DIR:-$HOME/.cache/iw4l-tests}; mkdir -p $SP
cd $HERE/../..
set -a; source .env; set +a
IW4L_IW5_WEAPONS=${IW4L_IW5_WEAPONS:-0} IW4L_SETTINGS_PATH=$HERE/test-settings.cfg IW4L_GAMETYPE=sandbox ./target/play/iw4l --cmds "$3" map $2 > $SP/$1 2>&1

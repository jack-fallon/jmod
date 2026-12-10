#!/bin/zsh
# usage: run.sh <log name> <map> "<console script>"
# Launches the play build with the test settings (render_scale 1.0, so in-game
# `screenshot` works; third_person=true) in a Sandbox match and runs the
# --cmds script. Logs go to $JMOD_TEST_DIR (default ~/.cache/jmod-tests).
HERE=${0:A:h}
SP=${JMOD_TEST_DIR:-$HOME/.cache/jmod-tests}; mkdir -p $SP
cd $HERE/../..
set -a; source .env; set +a
JMOD_IW5_WEAPONS=${JMOD_IW5_WEAPONS:-0} JMOD_SETTINGS_PATH=$HERE/test-settings.cfg JMOD_GAMETYPE=sandbox ./target/play/jmod-game --cmds "$3" map $2 > $SP/$1 2>&1

#!/bin/zsh
# usage: swingshots.sh <prefix> — three web swings from the Rooftops start
# (hold web, release, fall), then the landing; contact sheet at $SP/<prefix>.png.
HERE=${0:A:h}
SP=${IW4L_TEST_DIR:-$HOME/.cache/iw4l-tests}; mkdir -p $SP
A=$HERE/../../iw4l-artifacts
P=$1
caffeinate -u -t 300 &
( for i in $(seq 1 50); do sleep 2; PID=$(pgrep -n iw4l); [ -n "$PID" ] && osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $PID) to true" >/dev/null 2>&1; done ) &
LOOP=$!
CY='faith_key web 1; wait 0.9s; screenshot PFX_a; wait 0.4s; faith_key web 0; wait 0.12s; screenshot PFX_b; wait 0.25s; screenshot PFX_c; wait 0.5s; screenshot PFX_d;'
C1=${CY//PFX/${P}_1}; C2=${CY//PFX/${P}_2}; C3=${CY//PFX/${P}_3}
$HERE/run.sh $P.log sandbox_rooftops "wait world; wait 2s; swing; wait 1s; faith third 0; look 0 -15; wait 0.3s; faith_key forward 1; $C1 $C2 $C3 faith_key forward 0; wait 2.5s; screenshot ${P}_4_a; wait 0.3s; screenshot ${P}_4_b; faith status; wait 1s; quit"
kill $LOOP 2>/dev/null
$A/skate-venv/bin/python -I - "$A/screenshots" "$SP/$P.png" "$P" <<'PY'
import sys, os
from PIL import Image, ImageDraw
d,out,p=sys.argv[1:4]
names=[f"{p}_{c}_{k}" for c in "123" for k in "abcd"]+[f"{p}_4_a",f"{p}_4_b"]
ims=[(n,Image.open(f"{d}/{n}.png").convert("RGB")) for n in names if os.path.exists(f"{d}/{n}.png")]
W,H=ims[0][1].size; w=W*2//5; h=H*2//5
s=Image.new("RGB",(w*4,h*4))
for k,(n,im) in enumerate(ims):
    t=im.resize((w,h)); ImageDraw.Draw(t).text((8,8),n,fill="yellow"); s.paste(t,((k%4)*w,(k//4)*h))
s.save(out)
PY
grep "console  info  faith\|Spider:" $A/logs/latest.log | tail -6 | cut -c1-150

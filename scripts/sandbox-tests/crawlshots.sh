#!/bin/zsh
# usage: crawlshots.sh <prefix> — Spider-Man wall crawl on a Rooftops tower:
# 8 screenshots (idle behind/side, up behind/side/other side, left, down,
# front) and a contact sheet at $SP/<prefix>.png.
HERE=${0:A:h}
SP=${IW4L_TEST_DIR:-$HOME/.cache/iw4l-tests}; mkdir -p $SP
A=$HERE/../../iw4l-artifacts
P=$1
caffeinate -u -t 300 &
# In-game screenshots come out black unless the game window is frontmost.
( for i in $(seq 1 50); do sleep 2; PID=$(pgrep -n iw4l); [ -n "$PID" ] && osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $PID) to true" >/dev/null 2>&1; done ) &
LOOP=$!
$HERE/run.sh $P.log sandbox_rooftops "wait world; wait 2s; swing; wait 1s; faith third 0; look 150 -45; wait 0.3s; faith_key zip 1; wait 0.1s; faith_key zip 0; faith_key forward 1; wait 3.2s; faith_key forward 0; look 180 10; wait 0.8s; faith status; screenshot ${P}_1; freelook 70 5; wait 0.5s; screenshot ${P}_2; freelook; faith_key forward 1; wait 0.5s; screenshot ${P}_3; freelook 70 5; wait 0.35s; screenshot ${P}_4; freelook -70 5; wait 0.35s; screenshot ${P}_5; freelook; faith_key forward 0; faith_key left 1; wait 0.6s; screenshot ${P}_6; faith_key left 0; faith_key back 1; wait 0.6s; screenshot ${P}_7; faith_key back 0; freelook 170 0; wait 0.6s; screenshot ${P}_8; faith status; wait 1s; quit"
kill $LOOP 2>/dev/null
$A/skate-venv/bin/python -I - "$A/screenshots" "$SP/$P.png" "$P" <<'PY'
import sys
from PIL import Image, ImageDraw
d,out,p=sys.argv[1:4]
labels=["idle behind","idle side","up behind","up side","up other side","left","down","front"]
ims=[Image.open(f"{d}/{p}_{i}.png").convert("RGB") for i in range(1,9)]
W,H=ims[0].size; w=W//2; h=H//2
s=Image.new("RGB",(w*4,h*2))
for k,(im,l) in enumerate(zip(ims,labels)):
    t=im.resize((w,h)); ImageDraw.Draw(t).text((8,8),l,fill="yellow"); s.paste(t,((k%4)*w,(k//4)*h))
s.save(out)
PY
grep "console  info  faith" $A/logs/latest.log | cut -c30-140

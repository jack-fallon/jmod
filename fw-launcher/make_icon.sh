#!/bin/bash
# Builds icon.png and the app's AppIcon.icns from icon.svg: the NLEA emblem
# from NX1's lunar screens, redrawn as vector art. Quick Look renders the SVG
# (with the system's Futura) and the project's bundled ffmpeg rounds the tile.
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(cd .. && pwd)"
FF="$ROOT/context/externals/ffmpeg-intel/ffmpeg-macos-x86_64-v7.1"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
qlmanage -t -s 856 -o "$TMP" icon.svg >/dev/null 2>&1
# A rounded tile inside the 1024 canvas, as macOS app icons are drawn.
"$FF" -v error -y -i "$TMP/icon.svg.png" -vf "scale=856:856,format=rgba,\
pad=1024:1024:84:84:color=black@0,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':\
a='if(lte(hypot(max(max(264-X,X-760),0),max(max(264-Y,Y-760),0)),180),255,0)'" "$TMP/icon1024.png"
sips -z 256 256 "$TMP/icon1024.png" --out icon.png >/dev/null
SET="$TMP/AppIcon.iconset"
mkdir "$SET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$TMP/icon1024.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$TMP/icon1024.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "Future Warfare.app/Contents/Resources/AppIcon.icns"
codesign -s - --force "Future Warfare.app"
echo "icon.png and AppIcon.icns written"

#!/bin/bash
# Gives Call of Duty Zombies.app another icon and rebuilds the apps.
#
#   ./zombies-icon.sh picture.png   a square PNG, 1024 wide, rounded already
#   ./zombies-icon.sh               back to the drawn one in icons/
#
# The picture is kept in build/, which is not committed: icons made from a
# game's own art stay on this Mac.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
KEPT="$HERE/build/zombies-icon"
mkdir -p "$HERE/build"
if [ $# -eq 0 ]; then
  rm -f "$KEPT.png" "$KEPT.icns"
else
  set_dir="$(mktemp -d)/zombies.iconset"
  mkdir "$set_dir"
  for size in 16 32 128 256 512; do
    sips -z $size $size "$1" --out "$set_dir/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) "$1" --out "$set_dir/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$set_dir" -o "$KEPT.icns"
  [ "$1" -ef "$KEPT.png" ] || cp "$1" "$KEPT.png"
  rm -r "$(dirname "$set_dir")"
fi
bash "$HERE/build.sh"

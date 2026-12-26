#!/bin/bash
# Builds jmod.app, Future Warfare.app, CoD Online.app and Call of Duty Zombies.app from launcher.m into build/.
#
#   ./build.sh            dev apps: they run this checkout's target/play/jmod-game
#                         with the checkout as the game's working folder
#   ./build.sh --release  apps that run Contents/MacOS/jmod-game (and jmod-master
#                         beside it) with the jmod folder (beside the apps)
#                         as the working folder; the packaging step copies the
#                         game in and signs the bundle
#
# One universal (arm64 + x86_64) executable, no Python.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
OUT="$HERE/build"
# Release apps go in build/release/ so the dev apps (which the Dock and
# /Applications/Games aliases open) are never replaced by a release build.
[ "${1:-dev}" = "--release" ] && OUT="$HERE/build/release"
MODE="${1:-dev}"
VERSION="$(date +%Y.%m.%d)"

mkdir -p "$OUT"
clang -fobjc-arc -O2 -Wall -Wno-deprecated-declarations \
  -arch arm64 -arch x86_64 -mmacosx-version-min=12.0 \
  -framework Cocoa -o "$OUT/launcher" "$HERE/launcher.m"

make_app() {
  local name="$1" exe="$2" id="$3" edition="$4" icon="$5" icon_png="$6"
  local app="$OUT/$name.app"
  rm -rf "$app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$OUT/launcher" "$app/Contents/MacOS/$exe"
  cp "$icon" "$app/Contents/Resources/AppIcon.icns"
  local dev=""
  if [ "$MODE" != "--release" ]; then
    dev="  <key>JmodRoot</key><string>$ROOT</string>
  <key>JmodGame</key><string>$ROOT/target/play/jmod-game</string>"
    [ "$edition" = zombies ] && dev="${dev/target\/play\/jmod-game/zombies/target/play/jmod-zombies}"
  fi
  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleExecutable</key><string>$exe</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>JmodEdition</key><string>$edition</string>
$dev
</dict>
</plist>
PLIST
  codesign -s - --force "$app" >/dev/null 2>&1
  # macOS 26+ shrinks a plain .icns onto a grey tile at small sizes (Finder
  # lists, sidebar). A Finder custom icon is drawn as-is, so set the
  # pre-rounded PNG as one. Done after signing; the signature stays valid.
  osascript -l JavaScript -e 'function run(a) { ObjC.import("AppKit");
    $.NSWorkspace.sharedWorkspace.setIconForFileOptions(
      $.NSImage.alloc.initWithContentsOfFile(a[0]), a[1], 0) }' \
    "$icon_png" "$app" >/dev/null
  echo "built $app"
}

make_app "jmod" "jmod" "local.jmod.game" "jmod" "$HERE/icons/jmod.icns" \
  "$HERE/icons/jmod.png"
make_app "Future Warfare" "FutureWarfare" "local.jmod.futurewarfare" "fw" \
  "$HERE/icons/future-warfare.icns" \
  "$HERE/icons/future-warfare.png"
make_app "CoD Online" "CoDOnline" "local.jmod.codonline" "codol" \
  "$HERE/icons/cod-online.icns" \
  "$HERE/icons/cod-online.png"
# Its engine is not in a release yet (package.sh builds jmod-game alone).
# zombies-icon.sh may have put another icon in build/.
ZOMBIES="$HERE/icons/zombies"
[ -f "$HERE/build/zombies-icon.icns" ] && ZOMBIES="$HERE/build/zombies-icon"
[ "$MODE" = "--release" ] || make_app "Call of Duty Zombies" "CoDZombies" "local.jmod.zombies" "zombies" \
  "$ZOMBIES.icns" "$ZOMBIES.png"
rm -f "$OUT/launcher"

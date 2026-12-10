#!/bin/bash
# Builds jmod.app and Future Warfare.app from launcher.m into build/.
#
#   ./build.sh            dev apps: they run this checkout's target/play/iw4l
#                         with the checkout as the game's working folder
#   ./build.sh --release  apps that run Contents/MacOS/iw4l (and iw4l-master
#                         beside it) with ~/Library/Application Support/<app>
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
  local doc=""
  if [ "$edition" != "fw" ]; then
    # Opens map packs (the map editor's export) from Finder: .jmod, and Public Alpha 1's .jmodmap.
    doc="  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>jmod map pack</string>
    <key>CFBundleTypeRole</key><string>Viewer</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>com.jmod.mappack</string></array>
  </dict></array>
  <key>UTExportedTypeDeclarations</key><array><dict>
    <key>UTTypeIdentifier</key><string>com.jmod.mappack</string>
    <key>UTTypeDescription</key><string>jmod map pack</string>
    <key>UTTypeConformsTo</key><array><string>public.json</string></array>
    <key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>jmod</string><string>jmodmap</string></array></dict>
  </dict></array>"
  fi
  local dev=""
  if [ "$MODE" != "--release" ]; then
    dev="  <key>JmodRoot</key><string>$ROOT</string>
  <key>JmodGame</key><string>$ROOT/target/play/iw4l</string>"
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
$doc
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
    "$HERE/icons/$icon_png" "$app" >/dev/null
  echo "built $app"
}

make_app "jmod" "jmod" "local.jmod.game" "jmod" "$ROOT/jmod-launcher/AppIcon.icns" \
  jmod.png
make_app "Future Warfare" "FutureWarfare" "local.jmod.futurewarfare" "fw" \
  "$ROOT/fw-launcher/Future Warfare.app/Contents/Resources/AppIcon.icns" \
  future-warfare.png
rm -f "$OUT/launcher"

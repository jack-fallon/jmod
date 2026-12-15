#!/bin/bash
# Makes release copies of jmod.app and Future Warfare.app in dist/, each
# holding the game itself, so they run without this checkout.
#
#   ./package.sh                     native arch (build if needed)
#   ./package.sh --arch universal    arm64 + x86_64 in one binary (needs both builds)
#   ./package.sh --arch arm64        Apple Silicon only (cross-builds on an Intel Mac)
#   ./package.sh --no-build          use existing binaries from target/macos-package/
#   ./package.sh --ffmpeg <path>     ffmpeg for Future Warfare's XMA audio
#   ./package.sh --tag v0.2.0-alpha.2  the GitHub release tag: names the zip and
#                                    lets the launcher tell a newer release apart
#                                    (must cover the chosen arch)
#
# What goes in, and what never does:
#   Contents/MacOS/   the launcher, jmod-game, jmod-master
#   Contents/Resources/Maps/   jmod's starter Sandbox maps (and Thumbnails/),
#                     copied into the jmod folder's Maps when missing
#   Contents/Resources/Licenses/   LICENSE, NOTICE and bundled dependency licences
#   Contents/Resources/ffmpeg      Future Warfare only, and only with --ffmpeg
#   No game files (MW2, NX1 or any other), no updater, no checkout paths.
#   Signed ad hoc only (no Developer ID, no notarization yet).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
DIST="$ROOT/dist"
ARCH="native"; BUILD=1; FFMPEG=""; TAG=""
PACKAGE_TARGET="$ROOT/target/macos-package"
while [ $# -gt 0 ]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --ffmpeg) FFMPEG="$2"; shift 2 ;;
    --tag) TAG="$2"; shift 2 ;;
    *) sed -n 2,20p "$0"; exit 1 ;;
  esac
done
HOST="$(uname -m)"; [ "$HOST" = arm64 ] || HOST=x86_64
case "$ARCH" in
  native) ARCHES=("$HOST"); ARCH="$HOST" ;;
  arm64|x86_64) ARCHES=("$ARCH") ;;
  universal) ARCHES=(arm64 x86_64) ;;
  *) echo "unknown --arch $ARCH" >&2; exit 1 ;;
esac
triple() { [ "$1" = arm64 ] && echo aarch64-apple-darwin || echo x86_64-apple-darwin; }
bin_dir() { if [ "$1" = "$HOST" ]; then echo "$PACKAGE_TARGET/play"; else echo "$PACKAGE_TARGET/$(triple "$1")/play"; fi; }
target_flag() { [ "$1" = "$HOST" ] || echo "--target $(triple "$1")"; }

cd "$ROOT"
# Ship your latest edits of the starter maps (Maps/ -> defaults/sandbox/maps).
"$HERE/sync-starter-maps.sh"
if [ "$BUILD" = 1 ]; then
  # Encoded flags preserve paths containing spaces.
  sep=$'\x1f'
  home_build_path="$(cd "$HOME" && pwd -P)"
  encoded_flags="${CARGO_ENCODED_RUSTFLAGS:-}"
  if [ -z "$encoded_flags" ] && [ -n "${RUSTFLAGS:-}" ]; then
    read -r -a rust_flags <<< "$RUSTFLAGS"
    printf -v encoded_flags '%s\x1f' "${rust_flags[@]}"
    encoded_flags="${encoded_flags%$sep}"
  fi
  if [ -n "$encoded_flags" ]; then encoded_flags+="$sep"; fi
  encoded_flags+="--remap-path-prefix=$HOME=/build/dependencies"
  if [ "$HOME" != "$home_build_path" ]; then
    encoded_flags+="${sep}--remap-path-prefix=$home_build_path=/build/dependencies"
  fi
  encoded_flags+="${sep}--remap-path-prefix=$ROOT=/build/jmod"
  for a in "${ARCHES[@]}"; do
    # -p names only the two game binaries.
    # shellcheck disable=SC2046
    CARGO_ENCODED_RUSTFLAGS="$encoded_flags" cargo build --locked --target-dir "$PACKAGE_TARGET" --profile play $(target_flag "$a") -p launcher -p jmod-master
  done
fi
for a in "${ARCHES[@]}"; do
  for b in jmod-game jmod-master; do
    [ -x "$(bin_dir "$a")/$b" ] || { echo "missing $(bin_dir "$a")/$b (build it, or drop --no-build)" >&2; exit 1; }
  done
done

bash "$HERE/build.sh" --release
VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$HERE/build/release/jmod.app/Contents/Info.plist")"
# The zip is named for the version; inside it is one folder, jmod, that
# players keep whole (the apps find their Maps folder beside them).
BASE="jmod-${TAG:-$VERSION}-macos-$ARCH"
STAGE="$DIST/$BASE"
OUT="$STAGE/jmod"
rm -rf "$STAGE"; mkdir -p "$OUT"

put_binary() {  # name dest
  local inputs=() a
  for a in "${ARCHES[@]}"; do inputs+=("$(bin_dir "$a")/$1"); done
  if [ "${#inputs[@]}" = 1 ]; then cp "${inputs[0]}" "$2"; else lipo -create "${inputs[@]}" -output "$2"; fi
  strip -x "$2" 2>/dev/null || true
}

licenses() {  # dest dir
  mkdir -p "$1"
  cp LICENSE NOTICE "$1/"
  cp crates/interface/ui/assets/OFL-Oxanium.txt crates/interface/console/assets/COPYING-FreeFont.txt "$1/"
  cp faith/LICENSE "$1/Faith-Runner-MIT.txt"
}

for app in "jmod" "Future Warfare"; do
  src="$HERE/build/release/$app.app"; dst="$OUT/$app.app"
  ditto "$src" "$dst"
  [ -n "${TAG:-}" ] && /usr/libexec/PlistBuddy -c "Add :JmodReleaseTag string $TAG" "$dst/Contents/Info.plist"
  put_binary jmod-game "$dst/Contents/MacOS/jmod-game"
  put_binary jmod-master "$dst/Contents/MacOS/jmod-master"
  maps="$dst/Contents/Resources/Maps"
  mkdir -p "$maps"
  cp "$HERE/defaults/sandbox/maps/"*.json "$maps/"
  # Their pictures, seeded into Maps/Thumbnails like the maps.
  if [ -d "$HERE/defaults/sandbox/maps/Thumbnails" ]; then
    mkdir -p "$maps/Thumbnails"
    cp "$HERE/defaults/sandbox/maps/Thumbnails/"*.png "$maps/Thumbnails/"
  fi
  licenses "$dst/Contents/Resources/Licenses"
  if [ "$app" = "Future Warfare" ] && [ -n "$FFMPEG" ]; then
    cp "$FFMPEG" "$dst/Contents/Resources/ffmpeg"; chmod +x "$dst/Contents/Resources/ffmpeg"
    for a in "${ARCHES[@]}"; do
      lipo -archs "$dst/Contents/Resources/ffmpeg" | grep -qw "$a" \
        || echo "WARNING: $FFMPEG has no $a code; Future Warfare's XMA audio needs Rosetta there" >&2
    done
  fi
  # The bundle's AppIcon.icns supplies its icon. Drop Finder's custom icon
  # resource fork and extended attributes before signing.
  rm -f "$dst/Icon"$'\r'
  xattr -cr "$dst"
  # Ad hoc signature over the whole bundle (arm64 code must be signed to run at all).
  codesign -s - --force --deep "$dst"
done
licenses "$OUT/Licenses"
cp "$HERE/../docs/players/GUIDE.md" "$OUT/README.md"

# Nothing from a game may be in here.
if find "$OUT" -type f \( -iname '*.ff' -o -iname '*.iwd' -o -iname '*.xpak' -o -iname '*.iwi' \
     -o -iname '*.sabs' -o -iname '*.sabl' -o -iname '*.pak' -o -iname '*.xex' \) | grep -q .; then
  echo "ERROR: game files found in $OUT" >&2; exit 1
fi
if find "$OUT" -iname '*updater*' | grep -q .; then echo "ERROR: updater in $OUT" >&2; exit 1; fi
while IFS= read -r -d '' file; do
  if LC_ALL=C strings -a "$file" | LC_ALL=C grep -E '(/Users|/home)/[[:alnum:]_.-]+/' >/dev/null; then
    echo "ERROR: embedded home path in ${file#"$OUT"/}" >&2
    exit 1
  fi
done < <(find "$OUT" -type f -print0)

(cd "$STAGE" && rm -f "$DIST/$BASE.zip" && ditto -c -k --norsrc --noextattr --noqtn --keepParent jmod "$DIST/$BASE.zip")
echo
for app in "jmod" "Future Warfare"; do
  printf '%-16s %s  [%s]\n' "$app.app" "$(du -sh "$OUT/$app.app" | cut -f1)" "$(lipo -archs "$OUT/$app.app/Contents/MacOS/jmod-game")"
done
echo "zip: $DIST/$BASE.zip ($(du -h "$DIST/$BASE.zip" | cut -f1))"

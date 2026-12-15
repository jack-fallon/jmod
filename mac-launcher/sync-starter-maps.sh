#!/bin/bash
# Brings the release's starter Sandbox maps up to date with your own copies.
#
#   mac-launcher/sync-starter-maps.sh           copy newer edits in, list what changed
#   mac-launcher/sync-starter-maps.sh --check   only list what differs (exit 1 if any)
#
# The maps players get are mac-launcher/defaults/sandbox/maps/*.json (and
# Thumbnails/*.png), committed to git. The ones you edit in the game are in
# your jmod folder's Maps/ (git-ignored; JMOD_MAPS_DIR if set). Each map
# already in the release is refreshed from Maps/ when yours differs. New
# maps are not added: copy one into defaults/sandbox/maps once to ship it.
#
# Maps the game rebuilds from code every load (rooftops, industrial, ssx;
# layout::built_from_code) are skipped: their file in Maps/ is only a copy.
# package.sh runs this before it packages; commit what it changes.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
SHIPPED="$HERE/defaults/sandbox/maps"
MINE="${JMOD_MAPS_DIR:-$ROOT/Maps}"
CHECK=0
[ "${1:-}" = "--check" ] && CHECK=1

BUILT_FROM_CODE=" rooftops industrial ssx "

if [ ! -d "$MINE" ]; then
  echo "starter maps: no Maps folder at $MINE; nothing to sync"
  exit 0
fi

changed=()
for shipped in "$SHIPPED"/*.json "$SHIPPED"/Thumbnails/*.png; do
  [ -e "$shipped" ] || continue
  rel="${shipped#"$SHIPPED"/}"
  stem="$(basename "$rel")"; stem="${stem%.*}"
  case "$BUILT_FROM_CODE" in *" $stem "*) continue ;; esac
  mine="$MINE/$rel"
  [ -f "$mine" ] || continue
  cmp -s "$mine" "$shipped" && continue
  if [ "$rel" = "${rel%.json}" ]; then :; else
    # Only a file the game can read is shipped.
    python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$mine" 2>/dev/null || {
      echo "starter maps: $rel in Maps/ is not valid JSON; left as it was" >&2
      continue
    }
  fi
  changed+=("$rel")
  [ "$CHECK" = 1 ] || cp "$mine" "$shipped"
done

if [ "${#changed[@]}" = 0 ]; then
  echo "starter maps: up to date with $MINE"
  exit 0
fi
if [ "$CHECK" = 1 ]; then
  echo "starter maps: these differ from your Maps/ copies (run without --check to take yours):"
  printf '  %s\n' "${changed[@]}"
  exit 1
fi
echo "starter maps: updated from your Maps/ copies (commit these with the release):"
printf '  %s\n' "${changed[@]}"

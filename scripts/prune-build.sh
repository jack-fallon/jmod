#!/bin/bash
# Removes build pieces nothing uses any more. Cargo keeps every one it ever
# made, so target/ grew by some 25 GB a day of work. For each of jmod's own
# crates the newest few stay, and anything from the last hours; what goes is
# at worst built again. The recipes in the Makefile run this before a build.
#
#   scripts/prune-build.sh            HOURS=12 KEEP=3 by default
#   HOURS=0 scripts/prune-build.sh    only the newest of everything
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
HOURS="${HOURS:-12}"
KEEP="${KEEP:-3}"

# A build in progress may be reading any of it.
pgrep -x cargo >/dev/null 2>&1 && exit 0
pgrep -x rustc >/dev/null 2>&1 && exit 0

# Paths on stdin, newest first: print those past the first $KEEP that are old.
stale() {
  tail -n +"$((KEEP + 1))" | while IFS= read -r dir; do
    find "$dir" -maxdepth 0 -mmin +"$((HOURS * 60))"
  done
}

own="$(find crates faith skate ssx -name Cargo.toml -not -path '*/target/*' -exec sed -nE 's/^name *= *"([^"]+)".*/\1/p' {} + | sort -u)"
{
  for profile in target/*/; do
    [ -d "$profile/incremental" ] && ls "$profile/incremental" | sed 's/-[^-]*$//' | sort -u | while IFS= read -r crate; do
      ls -td "$profile/incremental/$crate"-* | stale
    done
    [ -d "$profile/build" ] && for crate in $own; do
      [ -d "$profile/build/$crate" ] || continue
      ls -td "$profile/build/$crate"/*/out 2>/dev/null | stale | sed 's|/out$||'
    done
  done
} | while IFS= read -r dir; do
  case "$dir" in target/*) rm -rf "$dir" ;; esac
done
exit 0

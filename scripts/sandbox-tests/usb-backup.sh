#!/bin/zsh
# Back up JMOD and the NX1 port to a mounted backup volume.
set -u
if [ "$#" -ne 1 ] || [ ! -d "$1" ]; then
  echo "Usage: $0 <mounted backup folder>" >&2
  exit 1
fi
U="$1"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROJECT="$(dirname "$ROOT")"
EX=(--exclude '._*' --exclude '.DS_Store')
step() { echo "== $(date +%H:%M:%S) $1"; }
step "jmod iw4L"
mkdir -p "$U/jmod-backup/assets" "$U/nx1-backup"
rsync -rt --modify-window=2 "${EX[@]}" --exclude '/target/' --exclude '/iw4l-artifacts/cache/' "$ROOT/" "$U/jmod-backup/iw4L/" ; echo "exit $?"
step "MW2 files"
rsync -rt --modify-window=2 "${EX[@]}" "$PROJECT/assets/mw2_game_files_macos/" "$U/jmod-backup/assets/mw2_game_files_macos/" ; echo "exit $?"
step "MW3 files"
rsync -rt --modify-window=2 "${EX[@]}" "$PROJECT/assets/mw3_game_files/" "$U/jmod-backup/assets/mw3_game_files/" ; echo "exit $?"
step "Future Warfare (NX1 port)"
rsync -rt --modify-window=2 "${EX[@]}" --exclude '/target/' --exclude '/iw4l-artifacts/cache/' "$PROJECT/future-warfare/" "$U/nx1-backup/future-warfare/" ; echo "exit $?"
step "NX1 game files"
rsync -rt --modify-window=2 "${EX[@]}" "$PROJECT/nx1_game_files/" "$U/nx1-backup/nx1_game_files/" ; echo "exit $?"
step "done"

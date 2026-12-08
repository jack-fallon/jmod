#!/bin/bash
# Pick a Python whose Tk actually renders on modern macOS (needs 8.6+).
# Apple's system python3 ships Tk 8.5, which paints a blank window.
PY=""
for CAND in /usr/local/bin/python3.11 /usr/local/bin/python3.13 \
            /usr/local/bin/python3.12 /opt/homebrew/bin/python3.11 \
            /opt/homebrew/bin/python3 /usr/local/bin/python3 \
            /Library/Frameworks/Python.framework/Versions/Current/bin/python3 \
            "$HOME/.local/bin/python3.12" "$HOME/.local/bin/python3.13" \
            /usr/bin/python3; do
  [ -x "$CAND" ] || continue
  if "$CAND" -c 'import sys,tkinter; sys.exit(0 if tkinter.TkVersion>=8.6 else 1)' >/dev/null 2>&1; then
    PY="$CAND"; break
  fi
done
if [ -z "$PY" ]; then
  osascript -e 'display alert "No suitable Python found" message "Needs a Python with Tk 8.6+. Install with:  uv python install 3.12" as critical'
  exit 1
fi
DIR="${FW_LAUNCHER_DIR:-$(cd "$(dirname "$0")" && pwd)}"
# A framework Python's bin/python re-launches itself as Python.app, which gets
# its own Dock icon. Run the Python.app binary directly instead, so the window
# lives in this process: started from Future Warfare.app it shares its one Dock icon.
GUI="$("$PY" -c 'import os,sys; print(os.path.join(sys.base_prefix,"Resources/Python.app/Contents/MacOS/Python"))' 2>/dev/null)"
[ -x "$GUI" ] || GUI="$PY"
exec "$GUI" "$DIR/fw_launcher.py" "$@"

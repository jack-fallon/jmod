"""jmod launcher: pick how the game starts, change settings, then press PLAY.

Lives in iw4L/jmod-launcher. Runs the already-built game (iw4L/target/play/iw4l) from the iw4L folder, the
same way `make menu` / `make map <zone>` do, optionally rebuilding it first.
Settings are the game's own ~/.config/iw4l/settings.cfg; only the lines shown
here are changed, everything else (binds, fonts, crosshair) is kept as is.
"""

import json
import os
import queue
import shutil
import signal
import subprocess
import sys
import threading
import tkinter as tk
from pathlib import Path
from tkinter import messagebox, ttk

import lan

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("JMOD_ROOT", HERE.parent))
PROJECT = ROOT.parent
BINARY = ROOT / "target" / "play" / "iw4l"
MASTER_BINARY = ROOT / "target" / "play" / "iw4l-master"
SANDBOX_MAPS = ROOT / "iw4l-artifacts" / "sandbox" / "maps"
LOGS = ROOT / "iw4l-artifacts" / "logs"
SETTINGS = Path(os.environ.get("IW4L_SETTINGS_PATH", Path.home() / ".config/iw4l/settings.cfg"))
PREFS = Path.home() / ".config/iw4l/launcher.json"
CARGO = Path.home() / ".cargo/bin/cargo"

# Future Warfare (the NX1 game) is this same build run as its other edition
# (IW4L_EDITION=fw). It is offered when NX1's files are set up in .env.
FW_APP = HERE.parent / "fw-launcher" / "Future Warfare.app"
FW_START = "Future Warfare"

EDITOR_START = "Map editor"
START_CHOICES = ["Main menu", "Sandbox map", "Multiplayer map", EDITOR_START, "Minecraft"]
# Folder-name keyword -> the game's name, in the order the Games tab lists them.
GAME_LABELS = [("mw2", "Modern Warfare 2"), ("cod4", "Call of Duty 4"), ("waw", "World at War"),
               ("bo1", "Black Ops"), ("mw3", "Modern Warfare 3"), ("bo2", "Black Ops II")]
LAN_CHOICES = ["Off", "Host a LAN game", "Join a LAN game"]
MODES = {"Free-for-all": "dm", "Domination": "dom", "Demolition": "dd", "Sandbox": "sandbox"}
RESOLUTIONS = ["1280x720", "1440x900", "1600x900", "1680x1050", "1920x1080",
               "1920x1200", "2560x1440", "2560x1600", "2880x1800"]
DETAIL = ["low", "medium", "high"]

FONT = ("Helvetica", 13)
MONO = ("Menlo", 11)


def available_displays():
    """CoreGraphics IDs used by the game's macOS window runner."""
    if sys.platform != "darwin":
        return {}
    import ctypes as c

    cg = c.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    cg.CGGetActiveDisplayList.argtypes = [c.c_uint32, c.POINTER(c.c_uint32), c.POINTER(c.c_uint32)]
    cg.CGDisplayPixelsWide.argtypes = cg.CGDisplayPixelsHigh.argtypes = [c.c_uint32]
    cg.CGDisplayPixelsWide.restype = cg.CGDisplayPixelsHigh.restype = c.c_size_t
    cg.CGDisplayCopyDisplayMode.argtypes = [c.c_uint32]
    cg.CGDisplayCopyDisplayMode.restype = c.c_void_p
    cg.CGDisplayModeGetRefreshRate.argtypes = [c.c_void_p]
    cg.CGDisplayModeGetRefreshRate.restype = c.c_double
    cg.CGDisplayModeRelease.argtypes = [c.c_void_p]
    cg.CGDisplayModeRelease.restype = None
    displays = (c.c_uint32 * 32)()
    count = c.c_uint32()
    if cg.CGGetActiveDisplayList(len(displays), displays, c.byref(count)):
        return {}
    result = {}
    for index, display in enumerate(displays[:count.value], 1):
        width, height = cg.CGDisplayPixelsWide(display), cg.CGDisplayPixelsHigh(display)
        mode = cg.CGDisplayCopyDisplayMode(display)
        hz = cg.CGDisplayModeGetRefreshRate(mode) if mode else 0
        if mode:
            cg.CGDisplayModeRelease(mode)
        label = f"Display {index} · {width}×{height}"
        if hz:
            label += f" · {hz:g} Hz"
        result[label] = display
    return result


def read_dotenv(root=ROOT):
    env = {}
    try:
        for line in (root / ".env").read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                k, v = line.split("=", 1)
                env[k.strip().removeprefix("export ").strip()] = v.strip().strip('"')
    except OSError:
        pass
    return env


def fw_installed():
    assets = read_dotenv().get("IW4L_NX1_ASSETS")
    return bool(assets) and Path(assets).is_dir()


def installed_games():
    """[(folder name, game name, required)] for each game in the games folder.

    A game is a folder with a `zone` folder inside. MW2 is required: the rest
    of the game is built on its files. An older setup points IW4L_GAMES
    straight at MW2, which leaves nothing to switch.
    """
    games = read_dotenv().get("IW4L_GAMES")
    root = Path(games) if games else None
    if not root or not root.is_dir() or (root / "zone").is_dir():
        return []
    found = []
    for folder in root.iterdir():
        if folder.is_dir() and (folder / "zone").is_dir():
            low = folder.name.lower()
            rank, label = next(((i, name) for i, (key, name) in enumerate(GAME_LABELS) if key in low),
                               (len(GAME_LABELS), folder.name))
            found.append((rank, folder.name, label, "mw2" in low))
    return [(name, label, required) for _, name, label, required in sorted(found)]


def nx1_maps():
    assets = os.environ.get("IW4L_NX1_ASSETS") or read_dotenv().get("IW4L_NX1_ASSETS")
    return ["nx_pitstop"] if assets and (Path(assets) / "mp_nx_pitstop.ffm").is_file() else []


def fw_settings_path():
    """Future Warfare keeps its own settings file, apart from jmod's."""
    path = read_dotenv().get("IW4L_FW_SETTINGS_PATH")
    path = Path(path) if path else Path.home() / ".config/iw4l/future-warfare-settings.cfg"
    old = PROJECT / "future-warfare" / "iw4l-artifacts" / "future-warfare-settings.cfg"
    if not path.exists() and old.is_file():
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(old.read_text())
        except OSError:
            pass
    return path


def fw_ffmpeg():
    """An FFmpeg for NX1's XMA audio: the bundled one, else one on PATH."""
    for root in (ROOT, PROJECT / "future-warfare"):
        bundled = root / "context/externals/ffmpeg-intel/ffmpeg-macos-x86_64-v7.1"
        if bundled.exists():
            return str(bundled)
    return shutil.which("ffmpeg", path="/usr/local/bin:/opt/homebrew/bin:/usr/bin")


def fw_edition_env(env):
    """Turns a game environment into Future Warfare's: this same build run
    as its Future Warfare edition, on MW2's and NX1's files only."""
    env["IW4L_EDITION"] = "fw"
    env.setdefault("IW4L_NX1_HOST", "iw4:mp_rust")
    env["IW4L_SETTINGS_PATH"] = str(fw_settings_path())
    env.setdefault("IW4L_PRESENT_MODE", "Fifo")
    ffmpeg = fw_ffmpeg()
    if ffmpeg:
        env.setdefault("IW4L_FFMPEG", ffmpeg)
    others = [folder for folder, _, required in installed_games() if not required]
    if others:
        env["IW4L_SKIP_GAMES"] = ",".join(others)
    return env


def mp_maps(off=()):
    # IW4L_GAMES holds the game trees (MW2, MW3...); an older setup points
    # straight at the MW2 tree, so look in both places. `off` are the game
    # folders switched off in the Games tab.
    games = read_dotenv().get("IW4L_GAMES")
    found = set()
    if games:
        root = Path(games)
        trees = [root, *(p for p in root.iterdir() if p.is_dir() and p.name not in off)] if root.is_dir() else []
        for tree in trees:
            for sub in ("english", "dlc"):
                d = tree / "zone" / sub
                if d.is_dir():
                    for f in d.glob("mp_*.ff"):
                        name = f.stem
                        if not name.endswith(("_load", "_shaders")):
                            found.add(name)
    return sorted(found | set(nx1_maps())) or ["mp_rust"]


def own_sandbox_maps():
    # edits_<zone>.json holds the editor's changes to a retail map, not a map.
    names = sorted(p.stem for p in SANDBOX_MAPS.glob("*.json")
                   if not p.stem.startswith("edits_")) if SANDBOX_MAPS.is_dir() else []
    return names or ["flatgrass"]


def sandbox_maps():
    return own_sandbox_maps() + nx1_maps()


def editor_maps():
    """Sandbox maps, then the MW2 maps the editor changes in place (the
    in-place edits are only tested on MW2's own maps)."""
    own = own_sandbox_maps()
    others = [folder for folder, _, required in installed_games() if not required]
    return own + [m for m in mp_maps(others) if not m.startswith("nx_") and m not in own]


def edited_maps():
    if not SANDBOX_MAPS.is_dir():
        return set()
    return {p.stem[len("edits_"):] for p in SANDBOX_MAPS.glob("edits_*.json")}


def load_prefs():
    try:
        return json.loads(PREFS.read_text())
    except (OSError, ValueError):
        return {}


def save_prefs(prefs):
    try:
        PREFS.parent.mkdir(parents=True, exist_ok=True)
        PREFS.write_text(json.dumps(prefs, indent=2))
    except OSError:
        pass



def detached_stderr():
    """Where a game started without the launcher window keeps its errors
    (a crash's panic message), as the log file does not get them."""
    path = ROOT / "iw4l-artifacts" / "logs" / "game-stderr.log"
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        return open(path, "w")
    except OSError:
        return subprocess.DEVNULL

class Settings:
    """settings.cfg as ordered lines; `key=value` lines are editable in place."""

    def __init__(self, path):
        self.path = path
        self.lines = []
        self.reload()

    def reload(self):
        try:
            self.lines = self.path.read_text().splitlines()
        except OSError:
            self.lines = ["// IW4L user settings v4"]

    def get(self, key, default=""):
        for line in self.lines:
            if line.startswith(key + "="):
                return line.split("=", 1)[1]
        return default

    def set(self, key, value):
        for i, line in enumerate(self.lines):
            if line.startswith(key + "="):
                self.lines[i] = f"{key}={value}"
                return
        # New keys go before the binds so the file keeps its shape.
        at = next((i for i, l in enumerate(self.lines) if l.startswith(("unbindall", "bind "))), len(self.lines))
        self.lines.insert(at, f"{key}={value}")

    def save(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        backup = self.path.with_suffix(".cfg.launcher-backup")
        if self.path.exists() and not backup.exists():
            backup.write_text(self.path.read_text())
        tmp = self.path.with_suffix(".cfg.tmp")
        tmp.write_text("\n".join(self.lines) + "\n")
        tmp.replace(self.path)


class Launcher(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("jmod")
        self.geometry("760x720")
        self.minsize(640, 560)
        try:
            self._icon = tk.PhotoImage(file=str(HERE / "icon.png"))
            self.iconphoto(True, self._icon)
        except tk.TclError:
            pass
        style = ttk.Style(self)
        try:
            style.theme_use("aqua")
        except tk.TclError:
            pass
        style.configure(".", font=FONT)
        style.configure("Play.TButton", font=("Helvetica", 16, "bold"), padding=(24, 8))
        style.configure("Head.TLabel", font=("Helvetica", 22, "bold"))
        style.configure("Dim.TLabel", foreground="#777")

        self.prefs = load_prefs()
        self.settings = Settings(SETTINGS)
        self.proc = None
        self.out = queue.Queue()

        head = ttk.Frame(self, padding=(16, 12, 16, 0))
        head.pack(fill="x")
        ttk.Label(head, text="jmod", style="Head.TLabel").pack(side="left")
        self.status = ttk.Label(head, text="", style="Dim.TLabel")
        self.status.pack(side="left", padx=12)
        self.stop_btn = ttk.Button(head, text="Stop game", command=self.stop, state="disabled")
        self.stop_btn.pack(side="right")
        self.play_btn = ttk.Button(head, text="PLAY", style="Play.TButton", command=self.play)
        self.play_btn.pack(side="right", padx=8)

        tabs = ttk.Notebook(self, padding=(12, 8, 12, 0))
        tabs.pack(fill="x")
        games_tab = self.build_games(tabs)
        tabs.add(self.build_play(tabs), text="Play")
        tabs.add(games_tab, text="Games")
        tabs.add(self.build_settings(tabs), text="Settings")
        tabs.add(self.build_tools(tabs), text="Tools")

        logf = ttk.Frame(self, padding=(12, 8, 12, 12))
        logf.pack(fill="both", expand=True)
        self.log = tk.Text(logf, height=10, font=MONO, wrap="none", state="disabled",
                           background="#1e1e1e", foreground="#d4d4d4", insertbackground="#d4d4d4")
        sb = ttk.Scrollbar(logf, command=self.log.yview)
        self.log.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.log.pack(fill="both", expand=True)

        self.on_start_change()
        self.refresh_status()
        self.protocol("WM_DELETE_WINDOW", self.on_close)
        self.after(100, self.pump)

    # ---------- Play tab ----------
    def build_play(self, parent):
        f = ttk.Frame(parent, padding=14)
        f.columnconfigure(1, weight=1)
        p = self.prefs

        ttk.Label(f, text="Start in").grid(row=0, column=0, sticky="w", pady=4)
        self.start = tk.StringVar(value=p.get("start", "Main menu"))
        choices = START_CHOICES + ([FW_START] if fw_installed() else [])
        if self.start.get() not in choices:
            self.start.set("Main menu")
        cb = ttk.Combobox(f, textvariable=self.start, values=choices, state="readonly", width=24)
        cb.grid(row=0, column=1, sticky="w")
        cb.bind("<<ComboboxSelected>>", lambda e: self.on_start_change())

        ttk.Label(f, text="Map").grid(row=1, column=0, sticky="w", pady=4)
        self.map = tk.StringVar(value=p.get("map", ""))
        self.map_cb = ttk.Combobox(f, textvariable=self.map, width=24)
        self.map_cb.grid(row=1, column=1, sticky="w")

        ttk.Label(f, text="Game mode").grid(row=2, column=0, sticky="w", pady=4)
        self.mode = tk.StringVar(value=p.get("mode", "Free-for-all"))
        self.mode_cb = ttk.Combobox(f, textvariable=self.mode, values=list(MODES), state="readonly", width=24)
        self.mode_cb.grid(row=2, column=1, sticky="w")

        ttk.Label(f, text="Sandbox sky from").grid(row=3, column=0, sticky="w", pady=4)
        self.host = tk.StringVar(value=p.get("host", "(map's own)"))
        self.host_cb = ttk.Combobox(f, textvariable=self.host, values=["(map's own)"] +
                                   [m for m in mp_maps() if not m.startswith("nx_")], width=24)
        self.host_cb.grid(row=3, column=1, sticky="w")

        ttk.Label(f, text="Console commands").grid(row=4, column=0, sticky="w", pady=4)
        self.cmds = tk.StringVar(value=p.get("cmds", ""))
        ttk.Entry(f, textvariable=self.cmds).grid(row=4, column=1, sticky="ew")
        ttk.Label(f, text="Run after loading, separated by ;   e.g.  give rpg; bot add 3",
                  style="Dim.TLabel").grid(row=5, column=1, sticky="w")

        self.rebuild = tk.BooleanVar(value=p.get("rebuild", False))
        ttk.Checkbutton(f, text="Rebuild the game before playing (needed after code changes)",
                        variable=self.rebuild).grid(row=6, column=0, columnspan=2, sticky="w", pady=(10, 2))
        self.close_after = tk.BooleanVar(value=p.get("close_after", False))
        ttk.Checkbutton(f, text="Close this launcher once the game starts",
                        variable=self.close_after).grid(row=7, column=0, columnspan=2, sticky="w")
        self.start_hint = ttk.Label(f, text="", style="Dim.TLabel")
        self.start_hint.grid(row=8, column=0, columnspan=2, sticky="w")

        ttk.Label(f, text="LAN play").grid(row=9, column=0, sticky="w", pady=(10, 4))
        lanrow = ttk.Frame(f)
        lanrow.grid(row=9, column=1, sticky="w", pady=(10, 4))
        self.lan = tk.StringVar(value=p.get("lan", "Off"))
        lan_cb = ttk.Combobox(lanrow, textvariable=self.lan, values=LAN_CHOICES, state="readonly", width=16)
        lan_cb.pack(side="left")
        lan_cb.bind("<<ComboboxSelected>>", lambda e: self.on_lan_change())
        ttk.Label(lanrow, text="  host address").pack(side="left")
        self.lan_addr = tk.StringVar(value=p.get("lan_addr", ""))
        self.lan_addr_entry = ttk.Entry(lanrow, textvariable=self.lan_addr, width=16)
        self.lan_addr_entry.pack(side="left", padx=4)
        self.lan_hint = ttk.Label(f, text="", style="Dim.TLabel")
        self.lan_hint.grid(row=10, column=1, sticky="w")
        self.displays = available_displays()
        selected = next((name for name, ident in self.displays.items() if ident == p.get("display")), "System default")
        self.display = tk.StringVar(value=selected)
        if len(self.displays) > 1:
            ttk.Label(f, text="Display").grid(row=11, column=0, sticky="w", pady=4)
            ttk.Combobox(f, textvariable=self.display, values=["System default", *self.displays],
                         state="readonly", width=27).grid(row=11, column=1, sticky="w")
        self.on_lan_change()
        return f

    def on_lan_change(self):
        choice = self.lan.get()
        self.lan_addr_entry.configure(state="normal" if choice == "Join a LAN game" else "disabled")
        if choice == "Host a LAN game":
            self.lan_hint.configure(
                text=f"Friends join with address {lan.lan_address()}. Main menu: CREATE GAME, then "
                     "GAME SETUP > MAKE PUBLIC. A map start hosts it right away.")
        elif choice == "Join a LAN game":
            self.lan_hint.configure(text="Starts in the main menu: FIND LOBBIES, then JOIN. "
                                         "The Games tab must match the host's.")
        else:
            self.lan_hint.configure(text="")

    def on_start_change(self):
        start = self.start.get()
        if start == "Sandbox map":
            maps = sandbox_maps()
        elif start == "Multiplayer map":
            maps = mp_maps(self.games_off())
        elif start == EDITOR_START:
            maps = editor_maps()
        else:
            maps = []
        self.map_cb.configure(values=maps, state="normal" if maps else "disabled")
        if maps and self.map.get() not in maps:
            self.map.set("flatgrass" if "flatgrass" in maps else ("mp_rust" if "mp_rust" in maps else maps[0]))
        self.mode_cb.configure(state="readonly" if start == "Multiplayer map" else "disabled")
        self.host_cb.configure(state="normal" if start == "Sandbox map" else "disabled")
        self.map_cb.bind("<<ComboboxSelected>>", lambda e: self.on_map_change())
        self.on_map_change()

    def on_map_change(self):
        start, m = self.start.get(), self.map.get().strip()
        if start == FW_START:
            text = ("Opens Future Warfare's main menu. It keeps its own settings and loads MW2 and NX1 "
                    "only; the options on this page, LAN play and the Settings tab are jmod's.")
        elif start == EDITOR_START and m.startswith("mp_") and m not in own_sandbox_maps():
            text = (f"Edits {m} itself. Changes save to edits_{m}.json in the sandbox maps folder and "
                    "apply in every mode" + (" (this map has edits already)." if m in edited_maps() else "."))
        elif start == EDITOR_START:
            text = "Opens the map editor on this Sandbox map. File > New starts another map."
        elif start == "Multiplayer map" and m in edited_maps():
            text = f"{m} has map editor changes; they load with it. Delete edits_{m}.json to undo them."
        else:
            text = ""
        self.start_hint.configure(text=text)

    # ---------- Games tab ----------
    def build_games(self, parent):
        f = ttk.Frame(parent, padding=14)
        self.game_vars = {}
        games = installed_games()
        off = set(self.prefs.get("games_off", []))
        ttk.Label(f, text="Games to load. A game that is off has no maps or guns in jmod, "
                          "and loading is shorter without it.").grid(row=0, column=0, columnspan=2, sticky="w")
        if not games:
            ttk.Label(f, text="No separate game folders found: IW4L_GAMES in .env points at one game.",
                      style="Dim.TLabel").grid(row=1, column=0, sticky="w", pady=(8, 0))
            return f
        for i, (folder, label, required) in enumerate(games):
            v = tk.BooleanVar(value=required or folder not in off)
            self.game_vars[folder] = (v, required)
            ttk.Checkbutton(f, text=label + ("  (always on)" if required else ""), variable=v,
                            state="disabled" if required else "normal",
                            command=self.on_start_change).grid(row=1 + i, column=0, sticky="w", pady=1)
            ttk.Label(f, text=folder, style="Dim.TLabel").grid(row=1 + i, column=1, sticky="w", padx=16)
        ttk.Label(f, text="Black Ops II adds the most loading time; Modern Warfare 3 adds very little.\n"
                          "For LAN play, every player needs the same games switched on.\n"
                          "NX1 maps, Skate 3 and Minecraft are not affected by these switches.",
                  style="Dim.TLabel", justify="left").grid(row=2 + len(games), column=0, columnspan=2,
                                                           sticky="w", pady=(10, 0))
        return f

    def games_off(self):
        return [folder for folder, (v, required) in getattr(self, "game_vars", {}).items()
                if not required and not v.get()]

    # ---------- Settings tab ----------
    def build_settings(self, parent):
        f = ttk.Frame(parent, padding=14)
        s = self.settings
        self.sv = {}

        def row(r, c, label, widget):
            ttk.Label(f, text=label).grid(row=r, column=c, sticky="w", pady=3, padx=(0, 8))
            widget.grid(row=r, column=c + 1, sticky="w", padx=(0, 24))

        def var(key, kind, default):
            raw = s.get(key, default)
            if kind is bool:
                v = tk.BooleanVar(value=raw == "true")
            elif kind is float:
                v = tk.DoubleVar(value=float(raw or default))
            else:
                v = tk.StringVar(value=raw)
            self.sv[key] = (v, kind)
            return v

        def slider(key, lo, hi, default, fmt):
            v = var(key, float, default)
            box = ttk.Frame(f)
            lab = ttk.Label(box, width=5)
            def show(*_):
                lab.configure(text=fmt.format(v.get()))
            ttk.Scale(box, from_=lo, to=hi, variable=v, length=150, command=show).pack(side="left")
            lab.pack(side="left", padx=6)
            show()
            return box

        row(0, 0, "Player name", ttk.Entry(f, textvariable=var("player_name", str, "Player"), width=18))
        row(1, 0, "Resolution", ttk.Combobox(f, textvariable=var("resolution", str, "1280x720"),
                                             values=RESOLUTIONS, width=16))
        row(2, 0, "Render scale", slider("render_scale", 0.4, 1.0, "1.0", "{:.2f}"))
        row(3, 0, "Field of view", slider("fov", 65, 120, "65", "{:.0f}"))
        row(4, 0, "Sensitivity", slider("sensitivity", 0.5, 20, "5", "{:.1f}"))
        row(5, 0, "Volume", slider("master_volume", 0, 1, "1", "{:.2f}"))
        row(6, 0, "HUD size", slider("hud_scale", 0.4, 1.5, "1", "{:.2f}"))
        row(7, 0, "Model detail", ttk.Combobox(f, textvariable=var("model_detail", str, "high"),
                                               values=DETAIL, state="readonly", width=10))

        checks = [("fullscreen", "Fullscreen"), ("vsync", "V-Sync"), ("shadows", "Shadows"),
                  ("depth_of_field", "Depth of field"), ("glow", "Glow"),
                  ("dynamic_lights", "Dynamic lights"), ("third_person", "Third person"),
                  ("show_minimap", "Minimap"), ("hit_markers", "Hit markers"),
                  ("damage_numbers", "Damage numbers"), ("invert_mouse", "Invert mouse"),
                  ("raw_mouse", "Raw mouse")]
        # Two columns of check boxes to the right of the sliders.
        for i, (key, label) in enumerate(checks):
            ttk.Checkbutton(f, text=label, variable=var(key, bool, "false")).grid(
                row=i % 6, column=2 + i // 6, sticky="w", padx=(0, 16))

        btns = ttk.Frame(f)
        btns.grid(row=8, column=0, columnspan=4, sticky="w", pady=(12, 0))
        ttk.Button(btns, text="Save settings", command=self.save_settings).pack(side="left")
        ttk.Button(btns, text="Reload from file", command=self.reload_settings).pack(side="left", padx=8)
        ttk.Label(btns, text="Saved automatically when you press PLAY. Keys, fonts and crosshair are untouched.",
                  style="Dim.TLabel").pack(side="left", padx=8)
        return f

    def save_settings(self, quiet=False):
        if self.running():
            if not quiet:
                messagebox.showinfo("jmod", "Close the game first: it keeps its own copy of the settings while running.")
            return False
        self.settings.reload()
        for key, (v, kind) in self.sv.items():
            if kind is bool:
                self.settings.set(key, "true" if v.get() else "false")
            elif kind is float:
                val = v.get()
                self.settings.set(key, f"{val:.0f}" if key == "fov" else f"{val:.3f}" if key in
                                  ("master_volume", "sensitivity") else f"{val:.2f}")
            else:
                self.settings.set(key, v.get().strip())
        try:
            self.settings.save()
        except OSError as e:
            messagebox.showerror("jmod", f"Could not save settings:\n{e}")
            return False
        if not quiet:
            self.write("Settings saved.\n")
        return True

    def reload_settings(self):
        self.settings.reload()
        for key, (v, kind) in self.sv.items():
            raw = self.settings.get(key, "")
            if not raw:
                continue
            if kind is bool:
                v.set(raw == "true")
            elif kind is float:
                try:
                    v.set(float(raw))
                except ValueError:
                    pass
            else:
                v.set(raw)

    # ---------- Tools tab ----------
    def build_tools(self, parent):
        f = ttk.Frame(parent, padding=14)
        items = [
            ("Open project folder", lambda: self.reveal(PROJECT)),
            ("Open sandbox maps", lambda: self.reveal(SANDBOX_MAPS)),
            ("Open game logs", lambda: self.reveal(LOGS)),
            ("Open settings file", lambda: subprocess.run(["open", "-t", str(SETTINGS)])),
            ("Rebuild now", lambda: self.run_build(then=None)),
        ]
        if FW_APP.is_dir():
            items.append(("Open Future Warfare launcher", lambda: subprocess.run(["open", str(FW_APP)])))
        for i, (label, cmd) in enumerate(items):
            ttk.Button(f, text=label, command=cmd).grid(row=i // 3, column=i % 3, sticky="ew", padx=4, pady=4)
        ttk.Label(f, text=f"Game: {BINARY}", style="Dim.TLabel").grid(row=2, column=0, columnspan=3, sticky="w", pady=(10, 0))
        return f

    def reveal(self, path):
        path.mkdir(parents=True, exist_ok=True)
        subprocess.run(["open", str(path)])

    # ---------- running ----------
    def running(self):
        return self.proc is not None and self.proc.poll() is None

    def remember(self):
        self.prefs.update(start=self.start.get(), map=self.map.get(), mode=self.mode.get(),
                          host=self.host.get(), cmds=self.cmds.get(),
                          display=self.displays.get(self.display.get()),
                          rebuild=self.rebuild.get(), close_after=self.close_after.get(),
                          games_off=self.games_off(), lan=self.lan.get(), lan_addr=self.lan_addr.get())
        save_prefs(self.prefs)

    def game_args(self):
        start, m = self.start.get(), self.map.get().strip()
        env = {}
        if self.display.get() in self.displays:
            env["IW4L_MONITOR_ID"] = str(self.displays[self.display.get()])
        if self.lan.get() == "Join a LAN game":
            start = "Main menu"  # joining is FIND LOBBIES in the menu
        if start == "Main menu":
            args = ["menu"]
        elif start == "Minecraft":
            args = ["map", "minecraft:overworld"]
        elif start == EDITOR_START:
            # `iw4l editor <map>` picks sandbox or in-place itself; its
            # options must come after the map.
            args = ["editor", m or "flatgrass"]
        elif start == "Sandbox map":
            zone = "nx1:mp_nx_pitstop" if m == "nx_pitstop" else (
                "sandbox" if m in ("", "flatgrass") else f"sandbox_{m}")
            args = ["map", zone]
            env["IW4L_GAMETYPE"] = "sandbox"
            if self.host.get() and not self.host.get().startswith("("):
                env["IW4L_SANDBOX_HOST"] = self.host.get().strip()
        else:
            args = ["map", m or "mp_rust"]
            env["IW4L_GAMETYPE"] = MODES.get(self.mode.get(), "dm")
        off = self.games_off()
        if off:
            env["IW4L_SKIP_GAMES"] = ",".join(off)
        lan_mode = self.lan.get()
        if lan_mode == "Host a LAN game":
            name = self.settings.get("player_name", "jmod") or "jmod"
            env.update(lan.game_env(ROOT, f"127.0.0.1:{lan.PORT}", f"{name}'s game"))
        elif lan_mode == "Join a LAN game":
            env.update(lan.game_env(ROOT, self.lan_addr.get(), None))
        cmds = self.cmds.get().strip()
        if cmds:
            args = args + ["--cmds", cmds] if args[0] == "editor" else ["--cmds", cmds] + args
        return args, env

    def play(self):
        if self.running():
            messagebox.showinfo("jmod", "The game is already running.")
            return
        self.remember()
        if self.start.get() == FW_START:
            self.launch_future_warfare()
            return
        if not self.save_settings(quiet=True):
            return
        if self.lan.get() == "Join a LAN game" and not self.lan_addr.get().strip():
            messagebox.showinfo("jmod", "Type the host's address (shown in their launcher) to join.")
            return
        if self.lan.get() == "Join a LAN game" and not (lan.ca_dir(ROOT) / "ca.pem").is_file():
            messagebox.showinfo("jmod", f"LAN play needs {lan.ca_dir(ROOT) / 'ca.pem'} from the host's copy.")
            return
        needs_master = self.lan.get() == "Host a LAN game" and not MASTER_BINARY.exists()
        if self.rebuild.get() or not BINARY.exists() or needs_master:
            self.run_build(then=self.launch)
        else:
            self.launch()

    def base_env(self):
        env = dict(os.environ)
        env["PATH"] = f"{CARGO.parent}:/usr/local/bin:/opt/homebrew/bin:" + env.get("PATH", "/usr/bin:/bin")
        return env

    def run_build(self, then):
        if self.running():
            messagebox.showinfo("jmod", "Close the game before rebuilding.")
            return
        self.write("\n== Building (this can take a few minutes after big changes) ==\n")
        self.set_busy("Building…")
        cmd = [str(CARGO), "build", "--profile", "play", "-p", "launcher", "-p", "iw4l-master"]
        self.spawn(cmd, self.base_env(), on_exit=lambda code: self.after_build(code, then))

    def after_build(self, code, then):
        if code != 0:
            self.write(f"\n== Build failed (exit {code}). The game was not started. ==\n")
            self.set_idle()
            return
        self.write("== Build finished ==\n")
        if then:
            then()
        else:
            self.set_idle()

    def launch(self):
        args, extra = self.game_args()
        env = self.base_env()
        env.update(extra)
        for k in ("IW4L_GAMETYPE", "IW4L_SANDBOX_HOST", "IW4L_IW5_WEAPONS", "IW4L_SKIP_GAMES",
                  "IW4L_MASTER_HOST_NAME", "IW4L_EDITOR", "IW4L_EDITOR_ZONE", "IW4L_MONITOR_ID"):
            if k not in extra:
                env.pop(k, None)
        if self.lan.get() == "Host a LAN game" and not self.start_lan_master():
            self.set_idle()
            return
        shown = " ".join(f"{k}={v}" for k, v in extra.items() if not k.startswith("IW4L_MASTER_"))
        self.write(f"\n== Starting: {shown} iw4l {' '.join(args)} ==\n")
        if self.close_after.get():
            subprocess.Popen([str(BINARY)] + args, cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=detached_stderr(), start_new_session=True)
            self.after(800, self.destroy)
            return
        self.set_busy("Game running")
        self.spawn([str(BINARY)] + args, env, on_exit=self.after_game)

    def launch_future_warfare(self):
        """Start Future Warfare's own build in its main menu, as its launcher does."""
        if not BINARY.exists():
            self.run_build(then=self.launch_future_warfare)
            return
        env = self.base_env()
        # jmod's own choices (mode, games, LAN) stay out of it.
        for k in [k for k in env if k.startswith("IW4L_")]:
            env.pop(k)
        fw_edition_env(env)
        self.write("\n== Starting Future Warfare: IW4L_EDITION=fw iw4l menu ==\n")
        if self.close_after.get():
            subprocess.Popen([str(BINARY), "menu"], cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=detached_stderr(), start_new_session=True)
            self.after(800, self.destroy)
            return
        self.set_busy("Future Warfare running")
        self.spawn([str(BINARY), "menu"], env, on_exit=self.after_game)

    def start_lan_master(self):
        """Run the LAN master on this Mac unless one is already up."""
        if lan.master_running():
            self.write(f"== LAN: master already running; friends join {lan.lan_address()} ==\n")
        else:
            try:
                self.master = lan.start_master(MASTER_BINARY, ROOT, LOGS / "lan-master.log",
                                               detached=self.close_after.get())
            except (OSError, RuntimeError, subprocess.CalledProcessError) as e:
                self.write(f"== LAN: could not start the master: {e} ==\n")
                return False
            self.write(f"== LAN: hosting. Friends type {lan.lan_address()} in their launcher, "
                       f"then FIND LOBBIES > JOIN ==\n")
        on = [label for folder, label, _ in installed_games() if folder not in self.games_off()]
        if on:
            self.write(f"== LAN: friends need the same games switched on: {', '.join(on)} "
                       "(a copy with MW3 guns off matches Modern Warfare 3 switched off here) ==\n")
        return True

    def stop_lan_master(self):
        master = getattr(self, "master", None)
        if master is not None and master.poll() is None:
            master.terminate()
        self.master = None

    def after_game(self, code):
        self.write(f"== Game closed (exit {code}) ==\n")
        self.stop_lan_master()
        self.set_idle()
        self.reload_settings()

    def spawn(self, cmd, env, on_exit, cwd=ROOT):
        try:
            self.proc = subprocess.Popen(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                         text=True, errors="replace", bufsize=1, start_new_session=True)
        except OSError as e:
            self.write(f"Could not start {cmd[0]}: {e}\n")
            self.set_idle()
            return
        proc = self.proc

        def reader():
            for line in proc.stdout:
                self.out.put(line)
            code = proc.wait()
            self.out.put((on_exit, code))

        threading.Thread(target=reader, daemon=True).start()

    def stop(self):
        if self.running():
            try:
                os.killpg(self.proc.pid, signal.SIGTERM)
            except OSError:
                self.proc.terminate()

    def pump(self):
        lines = []
        try:
            while True:
                item = self.out.get_nowait()
                if isinstance(item, tuple):
                    if lines:
                        self.write("".join(lines))
                        lines = []
                    item[0](item[1])
                else:
                    lines.append(item)
                    if len(lines) > 400:
                        break
        except queue.Empty:
            pass
        if lines:
            self.write("".join(lines))
        self.after(100, self.pump)

    def write(self, text):
        self.log.configure(state="normal")
        self.log.insert("end", text)
        extra = int(self.log.index("end-1c").split(".")[0]) - 3000
        if extra > 0:
            self.log.delete("1.0", f"{extra}.0")
        self.log.see("end")
        self.log.configure(state="disabled")

    def set_busy(self, text):
        self.play_btn.configure(state="disabled")
        self.stop_btn.configure(state="normal")
        self.status.configure(text=text)

    def set_idle(self):
        self.proc = None
        self.play_btn.configure(state="normal")
        self.stop_btn.configure(state="disabled")
        self.refresh_status()

    def refresh_status(self):
        if not BINARY.exists():
            self.status.configure(text="Not built yet: PLAY will build it first")
        else:
            import time
            built = time.localtime(BINARY.stat().st_mtime)
            when = time.strftime("%a %d %b %Y, %H:%M", built)
            self.status.configure(text=f"Game built {when}")

    def on_close(self):
        self.remember()
        if self.running() and not messagebox.askyesno("jmod", "The game (or a build) is still running. Stop it and quit?"):
            return
        self.stop()
        self.stop_lan_master()
        self.destroy()


if __name__ == "__main__":
    if not ROOT.is_dir():
        messagebox.showerror("jmod", f"Could not find the game folder:\n{ROOT}")
        sys.exit(1)
    Launcher().mainloop()

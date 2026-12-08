"""Future Warfare launcher: pick a map and mode, change settings, then PLAY.

Lives in future-warfare-maps/fw-launcher. Runs the already-built game
(target/play/iw4l) from the project folder the way `play.sh` does: the .env
paths, Fifo presentation, the bundled ffmpeg for NX1's Xbox sound, and the
iMac memory guard. Settings are the game's own ~/.config/iw4l/settings.cfg;
only the lines shown here are changed. LAN play reuses jmod-launcher/lan.py.
"""

import json
import os
import queue
import signal
import subprocess
import sys
import threading
import time
import tkinter as tk
from pathlib import Path
from tkinter import messagebox, ttk

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("FW_ROOT", HERE.parent))
sys.path.insert(0, str(ROOT / "jmod-launcher"))
import lan  # noqa: E402

BINARY = ROOT / "target" / "play" / "iw4l"
MASTER_BINARY = ROOT / "target" / "play" / "iw4l-master"
GUARD = ROOT / "context" / "tools" / "guard_imac.py"
FFMPEG = ROOT / "context" / "externals" / "ffmpeg-intel" / "ffmpeg-macos-x86_64-v7.1"
LOGS = ROOT / "iw4l-artifacts" / "logs"
PROJECT = ROOT.parent
# Future Warfare is this build's other edition and keeps its own settings
# file, apart from jmod's (seeded once from the old separate checkout's).
SETTINGS = Path(os.environ.get("IW4L_SETTINGS_PATH",
                               Path.home() / ".config/iw4l/future-warfare-settings.cfg"))
_OLD_SETTINGS = PROJECT / "future-warfare" / "iw4l-artifacts" / "future-warfare-settings.cfg"
if not SETTINGS.exists() and _OLD_SETTINGS.is_file():
    try:
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        SETTINGS.write_text(_OLD_SETTINGS.read_text())
    except OSError:
        pass
PREFS = Path.home() / ".config/iw4l/fw-launcher.json"
CARGO = Path.home() / ".cargo/bin/cargo"

APP = "Future Warfare"
START_CHOICES = ["Main menu", "Map"]
LAN_CHOICES = ["Off", "Host a LAN game", "Join a LAN game"]
MODES = {"Free-for-all": "dm", "Team Deathmatch": "war", "Domination": "dom",
         "Demolition": "dd"}
HUD_STYLES = ["Auto", "PC", "Xbox 360", "PS3"]
RESOLUTIONS = ["1280x720", "1440x900", "1600x900", "1680x1050", "1920x1080",
               "1920x1200", "2560x1440", "2560x1600", "2880x1800"]
DETAIL = ["low", "medium", "high"]
# Map names the zone stem does not spell well.
MAP_NAMES = {"asylum_2": "Asylum", "bom": "BOM", "deadzone": "DeadZone",
             "leg_crash": "Legacy Crash", "leg_over": "Legacy Overgrown",
             "leg_term": "Legacy Terminal", "lockdown_v2": "Lockdown v2",
             "ugvcontact": "UGV Contact", "ugvhh": "UGV Hithard", "ugvsand": "UGV Sandstorm"}

FONT = ("Helvetica", 13)
MONO = ("Menlo", 11)


def read_dotenv():
    env = {}
    try:
        for line in (ROOT / ".env").read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                k, v = line.split("=", 1)
                env[k.strip().removeprefix("export ").strip()] = v.strip().strip('"')
    except OSError:
        pass
    return env


def other_games(games):
    """Game folders beside MW2's in the games folder (each has a `zone`)."""
    root = Path(games) if games else None
    if not root or not root.is_dir() or (root / "zone").is_dir():
        return []
    return sorted(p.name for p in root.iterdir()
                  if p.is_dir() and (p / "zone").is_dir() and "mw2" not in p.name.lower())


def nx1_maps():
    """{shown name: map argument} for the NX1 maps in IW4L_NX1_ASSETS."""
    assets = os.environ.get("IW4L_NX1_ASSETS") or read_dotenv().get("IW4L_NX1_ASSETS")
    if not assets or not Path(assets).is_dir():
        return {}
    maps = {}
    for f in sorted(Path(assets).glob("mp_nx_*.ff*")):
        stem = f.name.split(".")[0].removeprefix("mp_nx_")
        if stem.endswith("_load"):
            continue
        name = MAP_NAMES.get(stem, stem.replace("_", " ").title())
        maps[name] = f"nx_{stem}"
    return dict(sorted(maps.items()))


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
        self.title(APP)
        self.geometry("780x720")
        self.minsize(660, 560)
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
        self.maps = nx1_maps()
        self.proc = None
        self.master = None
        self.out = queue.Queue()

        head = ttk.Frame(self, padding=(16, 12, 16, 0))
        head.pack(fill="x")
        ttk.Label(head, text=APP, style="Head.TLabel").pack(side="left")
        self.status = ttk.Label(head, text="", style="Dim.TLabel")
        self.status.pack(side="left", padx=12)
        self.stop_btn = ttk.Button(head, text="Stop game", command=self.stop, state="disabled")
        self.stop_btn.pack(side="right")
        self.play_btn = ttk.Button(head, text="PLAY", style="Play.TButton", command=self.play)
        self.play_btn.pack(side="right", padx=8)

        tabs = ttk.Notebook(self, padding=(12, 8, 12, 0))
        tabs.pack(fill="x")
        tabs.add(self.build_play(tabs), text="Play")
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
        if not self.maps:
            self.write("No NX1 maps found: set IW4L_NX1_ASSETS in the project's .env.\n")
        self.protocol("WM_DELETE_WINDOW", self.on_close)
        self.after(100, self.pump)

    # ---------- Play tab ----------
    def build_play(self, parent):
        f = ttk.Frame(parent, padding=14)
        f.columnconfigure(1, weight=1)
        p = self.prefs

        ttk.Label(f, text="Start in").grid(row=0, column=0, sticky="w", pady=4)
        self.start = tk.StringVar(value=p.get("start", "Main menu"))
        cb = ttk.Combobox(f, textvariable=self.start, values=START_CHOICES, state="readonly", width=24)
        cb.grid(row=0, column=1, sticky="w")
        cb.bind("<<ComboboxSelected>>", lambda e: self.on_start_change())

        ttk.Label(f, text="Map").grid(row=1, column=0, sticky="w", pady=4)
        self.map = tk.StringVar(value=p.get("map", "Sandstorm"))
        self.map_cb = ttk.Combobox(f, textvariable=self.map, values=list(self.maps),
                                   state="readonly", width=24)
        self.map_cb.grid(row=1, column=1, sticky="w")

        ttk.Label(f, text="Game mode").grid(row=2, column=0, sticky="w", pady=4)
        self.mode = tk.StringVar(value=p.get("mode", "Free-for-all"))
        self.mode_cb = ttk.Combobox(f, textvariable=self.mode, values=list(MODES), state="readonly", width=24)
        self.mode_cb.grid(row=2, column=1, sticky="w")

        ttk.Label(f, text="Bots").grid(row=3, column=0, sticky="w", pady=4)
        self.bots = tk.IntVar(value=p.get("bots", 2))
        self.bots_sb = ttk.Spinbox(f, from_=0, to=17, textvariable=self.bots, width=5)
        self.bots_sb.grid(row=3, column=1, sticky="w")

        ttk.Label(f, text="Console commands").grid(row=4, column=0, sticky="w", pady=4)
        self.cmds = tk.StringVar(value=p.get("cmds", ""))
        ttk.Entry(f, textvariable=self.cmds).grid(row=4, column=1, sticky="ew")
        ttk.Label(f, text="Run after loading, separated by ;   e.g.  give nx1:weapon/ecr_mp",
                  style="Dim.TLabel").grid(row=5, column=1, sticky="w")

        self.rebuild = tk.BooleanVar(value=p.get("rebuild", False))
        ttk.Checkbutton(f, text="Rebuild the game before playing (needed after code changes)",
                        variable=self.rebuild).grid(row=6, column=0, columnspan=2, sticky="w", pady=(10, 2))
        self.close_after = tk.BooleanVar(value=p.get("close_after", False))
        ttk.Checkbutton(f, text="Close this launcher once the game starts",
                        variable=self.close_after).grid(row=7, column=0, columnspan=2, sticky="w")
        self.guard = tk.BooleanVar(value=p.get("guard", True))
        ttk.Checkbutton(f, text="Memory guard: stop the game before the Mac runs out of memory",
                        variable=self.guard).grid(row=8, column=0, columnspan=2, sticky="w")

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
            self.lan_hint.configure(text="Starts in the main menu: FIND LOBBIES, then JOIN.")
        else:
            self.lan_hint.configure(text="")

    def on_start_change(self):
        on_map = self.start.get() == "Map"
        self.map_cb.configure(state="readonly" if on_map and self.maps else "disabled")
        if self.maps and self.map.get() not in self.maps:
            self.map.set("Sandstorm" if "Sandstorm" in self.maps else next(iter(self.maps)))
        self.mode_cb.configure(state="readonly" if on_map else "disabled")
        self.bots_sb.configure(state="normal" if on_map else "disabled")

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
        # HUD style is stored as its index in HUD_STYLES.
        try:
            style_index = int(s.get("hud_style", "0"))
        except ValueError:
            style_index = 0
        self.hud_style = tk.StringVar(value=HUD_STYLES[style_index % len(HUD_STYLES)])
        row(7, 0, "HUD style", ttk.Combobox(f, textvariable=self.hud_style, values=HUD_STYLES,
                                            state="readonly", width=10))
        row(8, 0, "Model detail", ttk.Combobox(f, textvariable=var("model_detail", str, "high"),
                                               values=DETAIL, state="readonly", width=10))

        checks = [("fullscreen", "Fullscreen"), ("vsync", "V-Sync"), ("shadows", "Shadows"),
                  ("depth_of_field", "Depth of field"), ("glow", "Glow"),
                  ("dynamic_lights", "Dynamic lights"), ("show_minimap", "Minimap"),
                  ("hit_markers", "Hit markers"), ("damage_numbers", "Damage numbers"),
                  ("invert_mouse", "Invert mouse"), ("raw_mouse", "Raw mouse"),
                  ("pad_vibration", "Controller vibration")]
        # Two columns of check boxes to the right of the sliders.
        for i, (key, label) in enumerate(checks):
            ttk.Checkbutton(f, text=label, variable=var(key, bool, "false")).grid(
                row=i % 6, column=2 + i // 6, sticky="w", padx=(0, 16))

        ttk.Label(f, text="HUD style: Auto shows controller buttons while a controller is in hand; "
                          "Xbox 360 and PS3 use that console's buttons and layout.",
                  style="Dim.TLabel", wraplength=700).grid(row=9, column=0, columnspan=4, sticky="w", pady=(8, 0))
        btns = ttk.Frame(f)
        btns.grid(row=10, column=0, columnspan=4, sticky="w", pady=(10, 0))
        ttk.Button(btns, text="Save settings", command=self.save_settings).pack(side="left")
        ttk.Button(btns, text="Reload from file", command=self.reload_settings).pack(side="left", padx=8)
        ttk.Label(btns, text="Saved automatically when you press PLAY. Shared with jmod.",
                  style="Dim.TLabel").pack(side="left", padx=8)
        return f

    def save_settings(self, quiet=False):
        if self.running():
            if not quiet:
                messagebox.showinfo(APP, "Close the game first: it keeps its own copy of the settings while running.")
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
        self.settings.set("hud_style", str(HUD_STYLES.index(self.hud_style.get())))
        try:
            self.settings.save()
        except OSError as e:
            messagebox.showerror(APP, f"Could not save settings:\n{e}")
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
        try:
            self.hud_style.set(HUD_STYLES[int(self.settings.get("hud_style", "0")) % len(HUD_STYLES)])
        except ValueError:
            pass

    # ---------- Tools tab ----------
    def build_tools(self, parent):
        f = ttk.Frame(parent, padding=14)
        items = [
            ("Open project folder", lambda: self.reveal(ROOT)),
            ("Open game logs", lambda: self.reveal(LOGS)),
            ("Open settings file", lambda: subprocess.run(["open", "-t", str(SETTINGS)])),
            ("Rebuild now", lambda: self.run_build(then=None)),
        ]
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
                          bots=self.safe_bots(), cmds=self.cmds.get(), rebuild=self.rebuild.get(),
                          close_after=self.close_after.get(), guard=self.guard.get(),
                          lan=self.lan.get(), lan_addr=self.lan_addr.get())
        save_prefs(self.prefs)

    def safe_bots(self):
        try:
            return max(0, min(17, int(self.bots.get())))
        except (tk.TclError, ValueError):
            return 0

    def game_args(self):
        start = self.start.get()
        env = {}
        if self.lan.get() == "Join a LAN game":
            start = "Main menu"  # joining is FIND LOBBIES in the menu
        cmds = []
        if start == "Main menu" or not self.maps:
            args = ["menu"]
        else:
            args = ["map", self.maps.get(self.map.get(), "nx_sandstorm")]
            env["IW4L_GAMETYPE"] = MODES.get(self.mode.get(), "dm")
            bots = self.safe_bots()
            if bots:
                cmds += ["wait world", f"bot add {bots}"]
        lan_mode = self.lan.get()
        if lan_mode == "Host a LAN game":
            name = self.settings.get("player_name", APP) or APP
            env.update(lan.game_env(ROOT, f"127.0.0.1:{lan.PORT}", f"{name}'s game"))
        elif lan_mode == "Join a LAN game":
            env.update(lan.game_env(ROOT, self.lan_addr.get(), None))
        extra = self.cmds.get().strip()
        if extra:
            cmds += ([] if cmds or args == ["menu"] else ["wait world"]) + [extra]
        if cmds:
            args = ["--cmds", ";".join(cmds)] + args
        return args, env

    def play(self):
        if self.running():
            messagebox.showinfo(APP, "The game is already running.")
            return
        self.remember()
        if not self.save_settings(quiet=True):
            return
        if self.lan.get() == "Join a LAN game" and not self.lan_addr.get().strip():
            messagebox.showinfo(APP, "Type the host's address (shown in their launcher) to join.")
            return
        if self.lan.get() == "Join a LAN game" and not (lan.ca_dir(ROOT) / "ca.pem").is_file():
            messagebox.showinfo(APP, f"LAN play needs {lan.ca_dir(ROOT) / 'ca.pem'} from the host's copy.")
            return
        needs_master = self.lan.get() == "Host a LAN game" and not MASTER_BINARY.exists()
        if self.rebuild.get() or not BINARY.exists() or needs_master:
            self.run_build(then=self.launch)
        else:
            self.launch()

    def base_env(self):
        env = dict(os.environ)
        # The same environment play.sh gives the game.
        for k, v in read_dotenv().items():
            env.setdefault(k, v)
        env.setdefault("IW4L_PRESENT_MODE", "Fifo")
        # This build's Future Warfare edition, on MW2's and NX1's files only:
        # the other games in the games folder stay unloaded.
        env["IW4L_EDITION"] = "fw"
        env.setdefault("IW4L_NX1_HOST", "iw4:mp_rust")
        env["IW4L_SETTINGS_PATH"] = str(SETTINGS)
        others = other_games(env.get("IW4L_GAMES"))
        if others:
            env["IW4L_SKIP_GAMES"] = ",".join(others)
        for ffmpeg in (FFMPEG, PROJECT / "future-warfare" / FFMPEG.relative_to(ROOT)):
            if ffmpeg.exists():
                env.setdefault("IW4L_FFMPEG", str(ffmpeg))
                break
        env.setdefault("GUARD_RSS_GIB", "10")
        env["PATH"] = f"{CARGO.parent}:/usr/local/bin:/opt/homebrew/bin:" + env.get("PATH", "/usr/bin:/bin")
        return env

    def run_build(self, then):
        if self.running():
            messagebox.showinfo(APP, "Close the game before rebuilding.")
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

    def game_command(self, args):
        if self.guard.get() and GUARD.exists():
            return ["/usr/bin/python3", str(GUARD), "240m", str(BINARY)] + args
        return [str(BINARY)] + args

    def launch(self):
        args, extra = self.game_args()
        env = self.base_env()
        env.update(extra)
        for k in ("IW4L_GAMETYPE", "IW4L_MASTER_HOST_NAME"):
            if k not in extra:
                env.pop(k, None)
        if self.lan.get() == "Host a LAN game" and not self.start_lan_master():
            self.set_idle()
            return
        shown = " ".join(f"{k}={v}" for k, v in extra.items() if not k.startswith("IW4L_MASTER_"))
        self.write(f"\n== Starting: {shown} iw4l {' '.join(args)} ==\n")
        cmd = self.game_command(args)
        if self.close_after.get():
            subprocess.Popen(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            self.after(800, self.destroy)
            return
        self.set_busy("Game running")
        self.spawn(cmd, env, on_exit=self.after_game)

    def start_lan_master(self):
        """Run the LAN master on this Mac unless one is already up."""
        if lan.master_running():
            self.write(f"== LAN: master already running; friends join {lan.lan_address()} ==\n")
            return True
        try:
            self.master = lan.start_master(MASTER_BINARY, ROOT, LOGS / "lan-master.log",
                                           detached=self.close_after.get())
        except (OSError, RuntimeError, subprocess.CalledProcessError) as e:
            self.write(f"== LAN: could not start the master: {e} ==\n")
            return False
        self.write(f"== LAN: hosting. Friends type {lan.lan_address()} in their launcher, "
                   f"then FIND LOBBIES > JOIN ==\n")
        return True

    def stop_lan_master(self):
        if self.master is not None and self.master.poll() is None:
            self.master.terminate()
        self.master = None

    def after_game(self, code):
        self.write(f"== Game closed (exit {code}) ==\n")
        self.stop_lan_master()
        self.set_idle()
        self.reload_settings()

    def spawn(self, cmd, env, on_exit):
        try:
            self.proc = subprocess.Popen(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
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
            age = time.time() - BINARY.stat().st_mtime
            when = "today" if age < 86400 else f"{int(age // 86400)} days ago"
            self.status.configure(text=f"Game built {when}")

    def on_close(self):
        self.remember()
        if self.running() and not messagebox.askyesno(APP, "The game (or a build) is still running. Stop it and quit?"):
            return
        self.stop()
        self.stop_lan_master()
        self.destroy()


if __name__ == "__main__":
    if not ROOT.is_dir():
        messagebox.showerror(APP, f"Could not find the game folder:\n{ROOT}")
        sys.exit(1)
    Launcher().mainloop()

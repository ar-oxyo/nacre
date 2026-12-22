#!/usr/bin/env python3
"""Essaie Nacre dans un GNOME Shell sans écran, isolé de la session en cours.

Bus D-Bus, réglages, données et dossier d'exécution sont temporaires : rien n'est lu ni écrit
dans la session réelle. Usage : scripts/essai.py [dossier des captures]
"""
import json
import os
import pathlib
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timedelta

REPO = pathlib.Path(__file__).resolve().parent.parent
UUID = "nacre@ar-oxyo.github.io"
WIDTH, HEIGHT, SCALE = 1920, 1080, 1.25
LOGICAL = int(WIDTH / SCALE)


def outer(out):
    tmp = pathlib.Path(tempfile.mkdtemp(prefix="nacre-essai-"))
    for d in ("run", "config/nacre", "config/glib-2.0/settings", "data/gnome-shell/extensions", "cache"):
        (tmp / d).mkdir(parents=True)
    (tmp / "run").chmod(0o700)
    (tmp / "data/gnome-shell/extensions" / UUID).symlink_to(REPO / "extension")
    # Ouvre `Eval` et les captures au banc d'essai, dans ce Shell-là seulement.
    helper = tmp / "data/gnome-shell/extensions/essai@nacre"
    helper.mkdir()
    (helper / "metadata.json").write_text(json.dumps({"uuid": "essai@nacre", "name": "Essai", "description": "Banc de Nacre", "shell-version": ["50"]}))
    (helper / "extension.js").write_text("export default class { enable() { global.context.unsafe_mode = true; } disable() {} }\n")
    (tmp / "config/glib-2.0/settings/keyfile").write_text(
        f"[org/gnome/shell]\nenabled-extensions=['essai@nacre', '{UUID}']\nwelcome-dialog-last-shown-version='99'\n"
        "favorite-apps=['org.gnome.Nautilus.desktop', 'firefox_firefox.desktop', 'org.gnome.Settings.desktop', "
        "'org.gnome.Calculator.desktop', 'org.gnome.TextEditor.desktop']\n"
        "[org/gnome/desktop/interface]\ncolor-scheme='prefer-dark'\nicon-theme='Papirus-Dark'\n"
        "[org/gnome/desktop/background]\npicture-uri-dark=''\nprimary-color='#5b6673'\n"
    )
    env = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY", "GNOME_SHELL_SESSION_MODE", "GNOME_KEYRING_CONTROL", "SSH_AUTH_SOCK")}
    env.update(
        XDG_RUNTIME_DIR=str(tmp / "run"), XDG_CONFIG_HOME=str(tmp / "config"), XDG_DATA_HOME=str(tmp / "data"),
        XDG_CACHE_HOME=str(tmp / "cache"), GSETTINGS_BACKEND="keyfile", NACRE_BIN=os.path.abspath(os.environ.get("NACRE_BIN", REPO / "target/release/nacre")),
        NACRE_STATS="1", NO_AT_BRIDGE="1", GIO_USE_VFS="local",
    )
    try:
        return subprocess.run(["dbus-run-session", "--", sys.executable, __file__, "--inside", str(tmp), str(out)], env=env, timeout=150).returncode
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def tekboard_db(path):
    """Base TekBoard fabriquée : aucune donnée réelle dans les captures."""
    now = datetime.now().astimezone()
    at = lambda **k: (now + timedelta(**k)).isoformat()
    c = sqlite3.connect(path)
    c.executescript(
        "PRAGMA journal_mode=WAL; PRAGMA user_version=26;"
        "CREATE TABLE my_cache (route TEXT PRIMARY KEY, fetched_at INTEGER, status INTEGER, body TEXT);"
        "CREATE TABLE repo_meta (path TEXT, deadline TEXT, deadline_at TEXT, my_project_id INTEGER, status TEXT, archived INTEGER DEFAULT 0, visibility TEXT);"
    )
    put = lambda route, body: c.execute("INSERT INTO my_cache VALUES (?,0,200,?)", (route, json.dumps(body)))
    put("/events?startDate={from}&endDate={to}&registered=me", [{"title": "Atelier mémoire", "startDate": at(hours=2), "endDate": at(hours=4), "rooms": [{"name": "Salle 2"}]}])
    put("/units/instances/projects?page=1&limit=50&registeredOnly=true", {"data": [{"id": 1, "name": "minishell", "startDate": at(days=-9), "endDate": at(days=3)}]})
    put("/students/logtime", [{"date": now.strftime("%Y-%m-%d"), "log_time": "PT18H30M"}])
    c.commit()
    c.close()


class Essai:
    def __init__(self, tmp, out):
        from gi.repository import Gio, GLib

        self.Gio, self.GLib, self.tmp, self.out = Gio, GLib, tmp, out
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        self.failures = 0
        self.children = []

    def spawn(self, *args, **kw):
        p = subprocess.Popen(args, **kw)
        self.children.append(p)
        return p

    def call(self, name, path, iface, method, args=None):
        return self.bus.call_sync(name, path, iface, method, args, None, 0, 8000, None).unpack()

    def eval(self, js):
        ok, value = self.call("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "Eval", self.GLib.Variant("(s)", (js,)))
        if not ok:
            raise RuntimeError(f"{js[:80]} : {value}")
        return json.loads(value) if value else None

    def wait(self, what, test, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            try:
                if test():
                    return True
            except Exception:
                pass
            time.sleep(0.1)
        raise RuntimeError(f"attente dépassée : {what}")

    def check(self, what, ok):
        self.failures += not ok
        print(("  ok    " if ok else "  ÉCHEC ") + what, flush=True)

    def shot(self, name, x=None, y=0, w=520, h=440):
        x = (LOGICAL - w) // 2 if x is None else x
        self.call("org.gnome.Shell", "/org/gnome/Shell/Screenshot", "org.gnome.Shell.Screenshot", "ScreenshotArea",
                  self.GLib.Variant("(iiiibs)", (x, y, w, h, False, str(self.out / f"{name}.png"))))

    # Souris virtuelle du Shell de test.
    def pointer(self, js):
        self.eval("(() => { const C = imports.gi.Clutter; global._p ??= C.get_default_backend().get_default_seat()"
                  f".create_virtual_device(C.InputDeviceType.POINTER_DEVICE); const t = 0; {js} }})()")

    def move(self, x, y):
        self.pointer(f"global._p.notify_absolute_motion(t, {x}, {y});")

    def click(self, x, y, button=1):
        self.move(x, y)
        time.sleep(0.15)
        self.pointer(f"global._p.notify_button(t, {button}, C.ButtonState.PRESSED);")
        time.sleep(0.05)
        self.pointer(f"global._p.notify_button(t, {button}, C.ButtonState.RELEASED);")

    def window(self):
        """Cadre et état de la fenêtre de Nacre, vus par le Shell."""
        return self.eval(
            "(() => { const a = [...global.window_group.get_children(), ...global.top_window_group.get_children()]"
            ".find(a => a.meta_window?.get_title() === 'Nacre'); if (!a) return null; const r = a.meta_window.get_frame_rect();"
            "return {x: r.x, y: r.y, w: r.width, h: r.height, type: a.meta_window.window_type, top: a.get_parent() === global.top_window_group,"
            "visible: a.visible, focus: a.meta_window.has_focus()}; })()")

    def pid(self):
        r = subprocess.run(["pgrep", "-f", f"^{os.environ['NACRE_BIN']}$"], capture_output=True, text=True).stdout.split()
        return int(r[0]) if r else None

    def nacre(self, method, sig, *args):
        return self.call("io.github.ar_oxyo.Nacre", "/io/github/ar_oxyo/Nacre1", "io.github.ar_oxyo.Nacre1", method, self.GLib.Variant(sig, args) if sig else None)

    def player(self, name):
        return self.call("org.mpris.MediaPlayer2.factice", "/org/mpris/MediaPlayer2", "org.freedesktop.DBus.Properties", "Get",
                         self.GLib.Variant("(ss)", ("org.mpris.MediaPlayer2.Player", name)))[0]

    def run(self):
        db = self.tmp / "tekboard.db"
        tekboard_db(db)
        config = self.tmp / "config/nacre/config.toml"
        config.write_text(f'[modules.tekboard]\ndatabase = "{db}"\n[modules.external.demo]\nenabled = true\nnotify = true\n')
        log = open(self.out / "shell.log", "w")
        self.spawn("gnome-shell", "--headless", "--no-x11", f"--virtual-monitor={WIDTH}x{HEIGHT}", stdout=log, stderr=log)
        self.wait("GNOME Shell", lambda: self.eval("Main.layoutManager._startingUp") is False, 20)
        self.eval("Main.overview.hide()")
        state = self.call("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig", "GetCurrentState")
        (connector, *_), modes, _ = state[1][0]
        scale = min(modes[0][5], key=lambda s: abs(s - SCALE))
        self.call("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig", "ApplyMonitorsConfig",
                  self.GLib.Variant("(uua(iiduba(ssa{sv}))a{sv})", (state[0], 1, [(0, 0, scale, 0, True, [(connector, modes[0][0], {})])], {})))
        self.wait("la fenêtre", lambda: self.window() and self.pid())
        time.sleep(1.5)
        self.move(200, 600)

        print("Placement")
        w = self.window()
        self.check(f"centré, collé en haut ({w})", w["y"] == 0 and abs(w["x"] * 2 + w["w"] - LOGICAL) <= 2)
        self.check("type DOCK, au-dessus de la barre, sans le clavier", w["type"] == 2 and w["top"] and not w["focus"])
        self.check("horloge GNOME masquée", self.eval("Main.panel.statusArea.dateMenu.container.visible") is False)
        self.shot("1-repos", h=80)

        print("Musique")
        self.spawn(sys.executable, str(REPO / "examples/lecteur-factice.py"), str(self.out / "pochette.png"))
        time.sleep(1.2)
        self.shot("2-musique", h=80)
        self.call("org.mpris.MediaPlayer2.factice", "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "Next")
        time.sleep(0.8)
        self.shot("3-morceau", h=80)
        time.sleep(2.6)

        print("Informations ponctuelles")
        self.eval("Main.osdWindowManager.showAll(imports.gi.Gio.Icon.new_for_string('audio-volume-high-symbolic'), null, 0.64, 1)")
        time.sleep(0.6)
        self.shot("4-volume", h=80)
        self.check("l'OSD de GNOME s'efface", self.eval("Main.osdWindowManager._osdWindows[0].visible") is False)
        time.sleep(1.5)
        subprocess.run(["notify-send", "-a", "Messages", "Camille", "On se retrouve à 18 h devant la gare ?"], check=False)
        time.sleep(0.7)
        self.shot("5-notification", h=120)
        self.check("la bannière GNOME s'efface", not self.eval("Main.messageTray._banner !== null"))
        time.sleep(5.2)

        print("Déploiement")
        self.nacre("Publish", "(ss)", "demo", json.dumps({"rows": [{"title": "Compilation", "detail": "72 %", "icon": "code", "progress": 0.72}]}))
        self.move(LOGICAL // 2, 12)
        time.sleep(0.9)
        self.shot("6-ouvert")
        self.move(LOGICAL // 2 + 154, 64)
        time.sleep(0.3)
        self.shot("7-survol")
        title = self.player("Metadata")["xesam:title"]
        self.click(LOGICAL // 2 + 154, 64)
        time.sleep(0.5)
        self.check("« suivant » change de morceau", self.player("Metadata")["xesam:title"] != title)
        self.shot("8-police-de-secours")
        self.click(LOGICAL // 2 + 120, 64)
        time.sleep(0.4)
        self.check("« pause » met en pause", self.player("PlaybackStatus") == "Paused")
        self.click(LOGICAL // 2, 108)
        time.sleep(0.4)
        self.check("un clic sur la progression déplace la lecture", 120e6 < self.player("Position") < 180e6)
        self.check("le clavier reste où il était", not self.window()["focus"])
        self.eval("Main.osdWindowManager.showAll(imports.gi.Gio.Icon.new_for_string('display-brightness-symbolic'), null, 0.4, 1)")
        subprocess.run(["notify-send", "-a", "Messages", "Pendant l'ouverture"], check=False)
        time.sleep(0.4)
        self.shot("8b-niveau-ouvert")
        self.move(200, 600)
        time.sleep(0.9)
        self.shot("9-notification-differee", h=80)
        time.sleep(5.2)
        self.move(LOGICAL // 2, 12)
        time.sleep(0.7)
        self.click(LOGICAL // 2 - 120, 18)
        time.sleep(0.6)
        self.check("un clic sur la date ouvre le calendrier", self.eval("Main.panel.statusArea.dateMenu.menu.isOpen") is True)
        self.shot("9b-calendrier", w=900, h=560)
        self.eval("Main.panel.statusArea.dateMenu.menu.close()")
        self.move(200, 600)
        time.sleep(0.6)

        print("Module tiers")
        for name, args in (("module inconnu refusé", ("autre", '{"rows":[{"title":"x"}]}')), ("contenu invalide refusé", ("demo", '{"rows":[]}'))):
            try:
                self.nacre("Publish", "(ss)", *args)
                self.check(name, False)
            except self.GLib.Error:
                self.check(name, True)
        try:
            self.call("io.github.ar_oxyo.Nacre", "/io/github/ar_oxyo/Nacre1/Shell", "io.github.ar_oxyo.Nacre1.Shell", "SetVisible", self.GLib.Variant("(b)", (False,)))
            self.check("pont réservé au Shell", False)
        except self.GLib.Error as e:
            self.check("pont réservé au Shell", "AccessDenied" in str(e))

        print("Configuration à chaud")
        good = config.read_text()
        config.write_text("[notch]\nwidth = \n")
        time.sleep(0.4)
        self.check("un fichier invalide ne casse rien", self.pid() is not None and self.window()["w"] == w["w"])
        config.write_text(good + '\n[notch]\nposition = "left"\nwidth = 420\n[theme]\nname = "craie"\n')
        time.sleep(1.0)
        n = self.window()
        self.check(f"position et largeur appliquées ({n['x']}, {n['w']})", n["x"] == 0 and n["w"] == w["w"] + 48)
        self.nacre("Toggle", None)
        time.sleep(0.8)
        self.shot("10-craie", x=0)
        self.nacre("Toggle", None)
        config.write_text(good)
        time.sleep(0.8)

        print("Plein écran")
        win = self.spawn(sys.executable, "-c", "import gi; gi.require_version('Gtk','4.0'); from gi.repository import Gtk\n"
                         "a=Gtk.Application(application_id='test.Plein')\n"
                         "def go(a):\n w=Gtk.ApplicationWindow(application=a); w.fullscreen(); w.present()\na.connect('activate',go); a.run()")
        try:
            self.wait("plein écran", lambda: self.eval("global.display.get_monitor_in_fullscreen(0)"), 10)
            time.sleep(0.3)
            self.check("caché en plein écran", self.window()["visible"] is False)
            win.terminate()
            win.wait()
            time.sleep(0.8)
            self.check("revenu ensuite", self.window()["visible"] is True)
        except RuntimeError as e:
            self.check(f"plein écran ({e})", False)

        print("Robustesse")
        first = self.pid()
        os.kill(first, signal.SIGKILL)
        time.sleep(3)
        self.check("relancé après un plantage", self.pid() not in (None, first) and self.window() is not None)
        self.eval(f"Main.extensionManager.disableExtension('{UUID}')")
        time.sleep(1)
        self.check("extension désactivée : binaire arrêté", self.pid() is None)
        self.check("extension désactivée : horloge revenue", self.eval("Main.panel.statusArea.dateMenu.container.visible") is True)
        self.eval("Main.osdWindowManager.showAll(imports.gi.Gio.Icon.new_for_string('audio-volume-high-symbolic'), null, 0.64, 1)")
        time.sleep(0.3)
        self.check("extension désactivée : OSD de GNOME revenu", self.eval("Main.osdWindowManager._osdWindows[0].visible") is True)
        return self.failures

    def stop(self):
        for p in reversed(self.children):
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(5)
                except subprocess.TimeoutExpired:
                    p.kill()


def cover(path):
    """Pochette inventée : deux aplats et un cercle."""
    import cairo

    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, 300, 300)
    c = cairo.Context(s)
    for color, shape in (((0.16, 0.24, 0.33), lambda: c.rectangle(0, 0, 300, 300)), ((0.86, 0.80, 0.68), lambda: c.arc(190, 120, 62, 0, 7)), ((0.29, 0.43, 0.49), lambda: c.rectangle(0, 205, 300, 95))):
        c.set_source_rgb(*color)
        shape()
        c.fill()
    s.write_to_png(str(path))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--inside"]:
        essai = Essai(pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3]))
        try:
            code = essai.run()
        finally:
            essai.stop()
        print(f"{code} échec(s)")
        sys.exit(1 if code else 0)
    target = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "target/captures").resolve()
    target.mkdir(parents=True, exist_ok=True)
    cover(target / "pochette.png")
    sys.exit(outer(target))

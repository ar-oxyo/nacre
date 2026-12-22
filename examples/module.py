#!/usr/bin/env python3
"""Module d'exemple : l'espace disque, publié quand il change.

À autoriser dans ~/.config/nacre/config.toml :

    [modules.external.disque]
    enabled = true
"""
import json
import shutil

from gi.repository import Gio, GLib

NAME, PATH, IFACE = "io.github.ar_oxyo.Nacre", "/io/github/ar_oxyo/Nacre1", "io.github.ar_oxyo.Nacre1"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
last = None


def publish():
    global last
    usage = shutil.disk_usage("/")
    percent = round(100 * usage.used / usage.total)
    if percent != last:
        row = {"title": "Disque", "detail": f"{usage.free // 10**9} Go libres", "progress": percent / 100, "action": "ouvrir"}
        try:
            bus.call_sync(NAME, PATH, IFACE, "Publish", GLib.Variant("(ss)", ("disque", json.dumps({"rows": [row], "ttl": 7200}))), None, 0, 2000, None)
            last = percent
        except GLib.Error as e:
            print(e.message)
    return GLib.SOURCE_CONTINUE


def clicked(_bus, _sender, _path, _iface, _signal, params):
    module, action = params.unpack()
    if module == "disque":
        print("clic :", action)


bus.signal_subscribe(NAME, IFACE, "ActionInvoked", PATH, None, 0, clicked)
publish()
GLib.timeout_add_seconds(1800, publish)
GLib.MainLoop().run()

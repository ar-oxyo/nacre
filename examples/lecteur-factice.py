#!/usr/bin/env python3
"""Faux lecteur MPRIS, pour essayer Nacre sans musique. Usage : lecteur-factice.py [pochette.png]"""
import sys
import time

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT, PLAYER = "org.mpris.MediaPlayer2", "org.mpris.MediaPlayer2.Player"
SONGS = [("Clair de lune", "Claude Debussy", 305), ("Gymnopédie n° 1", "Erik Satie", 187), ("月の光", "ドビュッシー", 298)]


class Player(dbus.service.Object):
    def __init__(self, bus, art):
        self.art, self.index, self.playing, self.position, self.since = art, 0, True, 74.0, time.monotonic()
        super().__init__(dbus.service.BusName(f"{ROOT}.factice", bus), "/org/mpris/MediaPlayer2")

    def now(self):
        return self.position + (time.monotonic() - self.since if self.playing else 0)

    def props(self):
        title, artist, length = SONGS[self.index]
        meta = {
            "mpris:trackid": dbus.ObjectPath(f"/factice/{self.index}"),
            "mpris:length": dbus.Int64(length * 1_000_000),
            "xesam:title": title,
            "xesam:artist": dbus.Array([artist], signature="s"),
        }
        if self.art:
            meta["mpris:artUrl"] = f"file://{self.art}"
        return {
            "PlaybackStatus": "Playing" if self.playing else "Paused",
            "Metadata": dbus.Dictionary(meta, signature="sv"),
            "Position": dbus.Int64(int(self.now() * 1_000_000)),
            "Rate": 1.0,
            **{k: True for k in ("CanControl", "CanGoNext", "CanGoPrevious", "CanSeek", "CanPlay", "CanPause")},
        }

    def changed(self):
        p = self.props()
        self.PropertiesChanged(PLAYER, {k: p[k] for k in ("PlaybackStatus", "Metadata")}, [])

    def jump(self, step):
        self.index, self.position, self.since = (self.index + step) % len(SONGS), 0.0, time.monotonic()
        self.changed()

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return self.props() if interface == PLAYER else {"Identity": "Factice"}

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return self.GetAll(interface)[name]

    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    @dbus.service.signal(PLAYER, signature="x")
    def Seeked(self, position):
        pass

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        self.position, self.since, self.playing = self.now(), time.monotonic(), not self.playing
        self.changed()

    @dbus.service.method(PLAYER)
    def Next(self):
        self.jump(1)

    @dbus.service.method(PLAYER)
    def Previous(self):
        self.jump(-1)

    @dbus.service.method(PLAYER, in_signature="x")
    def Seek(self, offset):
        self.position, self.since = max(0.0, self.now() + offset / 1e6), time.monotonic()
        self.Seeked(dbus.Int64(int(self.position * 1e6)))


if __name__ == "__main__":
    DBusGMainLoop(set_as_default=True)
    player = Player(dbus.SessionBus(), sys.argv[1] if len(sys.argv) > 1 else "")
    GLib.MainLoop().run()

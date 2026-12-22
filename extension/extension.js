// Nacre, côté GNOME Shell.
//
// Un client Wayland ne peut ni se placer ni passer au-dessus de la barre sous GNOME : cette
// extension lance le binaire, pose sa fenêtre, et lui transmet ce que seul le Shell sait.
// Tout le rendu et toute la logique sont dans le binaire. `disable()` remet tout en place.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as AppFavorites from 'resource:///org/gnome/shell/ui/appFavorites.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Urgency} from 'resource:///org/gnome/shell/ui/messageTray.js';
import * as Volume from 'resource:///org/gnome/shell/ui/status/volume.js';
import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';

const NAME = 'io.github.ar_oxyo.Nacre';
const PATH = '/io/github/ar_oxyo/Nacre1/Shell';
const IFACE = 'io.github.ar_oxyo.Nacre1.Shell';

const MAX_RESTARTS = 3;
const RESTART_WINDOW_US = 60 * GLib.USEC_PER_SEC;
const TRANSIENT_MS = 6000;
const AGENDA_DAYS = 7;

export default class NacreExtension extends Extension {
    enable() {
        this._settings = null; // rendus par Hello ; null = le binaire ne répond pas encore
        this._window = null;
        this._restarts = [];
        this._timeouts = new Set();
        this._notifications = new Map();
        this._nextId = 0;
        this._injections = new InjectionManager();
        this._iconTheme = new St.IconTheme();

        global.display.connectObject(
            'window-created', (_d, w) => this._adopt(w),
            'in-fullscreen-changed', () => this._syncVisible(), this);
        Main.layoutManager.connectObject('monitors-changed', () => {
            this._place();
            this._syncVisible();
            // Mutter replace lui-même les fenêtres juste après un changement d'écran.
            this._after(300, () => this._place());
        }, this);
        St.Settings.get().connectObject('notify::enable-animations', () => this._hello(), this);
        AppFavorites.getAppFavorites().connectObject('changed', () => this._sendApps(), this);
        Shell.AppSystem.get_default().connectObject('installed-changed', () => this._sendApps(), this);

        this._eventSource = Main.panel.statusArea.dateMenu?._eventSource ?? null;
        this._eventSource?.connectObject('changed', () => this._queueAgenda(), this);

        this._hookOsd();
        this._hookBanners();

        const bus = Gio.DBus.session;
        this._signalId = bus.signal_subscribe(NAME, IFACE, null, PATH, null, Gio.DBusSignalFlags.NONE,
            (_c, _s, _p, _i, signal, params) => this._onSignal(signal, params.deepUnpack()));
        this._watchId = bus.watch_name(NAME, Gio.BusNameWatcherFlags.NONE,
            () => this._hello(), () => (this._settings = null));

        this._launch();
    }

    disable() {
        const bus = Gio.DBus.session;
        bus.unwatch_name(this._watchId);
        bus.signal_unsubscribe(this._signalId);
        this._injections.clear();
        for (const id of this._timeouts)
            GLib.source_remove(id);
        this._agendaId = 0;

        this._eventSource?.disconnectObject(this);
        Shell.AppSystem.get_default().disconnectObject(this);
        AppFavorites.getAppFavorites().disconnectObject(this);
        St.Settings.get().disconnectObject(this);
        Main.layoutManager.disconnectObject(this);
        global.display.disconnectObject(this);
        for (const n of this._notifications.values())
            n.disconnectObject(this);

        this._showClock();
        this._window?.disconnectObject(this);
        this._window = null;

        const process = this._client?.get_subprocess();
        this._client = null; // avant l'arrêt : une fin voulue n'est pas relancée
        process?.send_signal(15);

        this._settings = null;
        this._eventSource = null;
        this._notifications = null;
        this._timeouts = null;
        this._injections = null;
        this._iconTheme = null;
    }

    // ───────────────────────────── processus ─────────────────────────────

    _binary() {
        const local = GLib.build_filenamev([GLib.get_home_dir(), '.local', 'bin', 'nacre']);
        return GLib.getenv('NACRE_BIN') ??
            (GLib.file_test(local, GLib.FileTest.IS_EXECUTABLE) ? local : GLib.find_program_in_path('nacre'));
    }

    _launch() {
        const binary = this._binary();
        if (!binary) {
            console.error('Nacre : binaire introuvable (~/.local/bin/nacre)');
            return;
        }
        let client;
        try {
            const launcher = new Gio.SubprocessLauncher({flags: Gio.SubprocessFlags.NONE});
            client = Meta.WaylandClient.new_subprocess(global.context, launcher, [binary]);
        } catch (e) {
            console.error(`Nacre : lancement impossible : ${e.message}`);
            return;
        }
        this._client = client;
        client.get_subprocess().wait_async(null, (process, result) => {
            try {
                process.wait_finish(result);
            } catch {
                // rien à récupérer
            }
            if (this._client === client)
                this._onExit();
        });
    }

    // Relance après un plantage, sans boucler si le binaire ne tient pas.
    _onExit() {
        this._client = null;
        this._settings = null;
        this._showClock();
        const now = GLib.get_monotonic_time();
        this._restarts = this._restarts.filter(t => now - t < RESTART_WINDOW_US);
        if (this._restarts.length >= MAX_RESTARTS) {
            console.error('Nacre : arrêts répétés, abandon jusqu’à la prochaine activation');
            return;
        }
        this._restarts.push(now);
        this._after(1000, () => this._launch());
    }

    _after(ms, callback) {
        const id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._timeouts.delete(id);
            callback();
            return GLib.SOURCE_REMOVE;
        });
        this._timeouts.add(id);
        return id;
    }

    // ───────────────────────────── fenêtre ─────────────────────────────

    _adopt(window) {
        if (!this._client?.owns_window(window))
            return;
        this._window = window;
        // DOCK : ne prend jamais le clavier, absent d'Alt+Tab et de la vue d'ensemble.
        window.set_type(Meta.WindowType.DOCK);
        window.hide_from_window_list();
        window.stick();
        window.connectObject(
            'unmanaged', () => {
                if (this._window === window)
                    this._window = null;
            },
            'shown', () => this._place(),
            'size-changed', () => this._place(), this);
        const lift = () => {
            const actor = window.get_compositor_private();
            if (this._window !== window || !actor)
                return false;
            // Au-dessus de la barre, comme les menus.
            const parent = actor.get_parent();
            if (parent !== global.top_window_group) {
                parent?.remove_child(actor);
                global.top_window_group.add_child(actor);
            }
            actor.connectObject('show', () => this._syncVisible(), this);
            this._place();
            this._syncVisible();
            return true;
        };
        if (!lift())
            this._after(0, lift);
    }

    _place() {
        const monitor = Main.layoutManager.primaryMonitor;
        if (!this._window || !monitor)
            return;
        const {position = 'center', offset = 0} = this._settings ?? {};
        const {width} = this._window.get_frame_rect();
        const free = monitor.width - width;
        const base = {left: 0, center: Math.floor(free / 2), right: free}[position];
        const x = monitor.x + Math.max(0, Math.min(free, base + offset));
        this._window.move_frame(true, x, monitor.y);
    }

    _covered() {
        const index = Main.layoutManager.primaryIndex;
        return index >= 0 && global.display.get_monitor_in_fullscreen(index);
    }

    _syncVisible() {
        const actor = this._window?.get_compositor_private();
        const covered = this._covered();
        if (actor && actor.visible === covered)
            actor.visible = !covered;
        if (covered !== this._wasCovered) {
            this._wasCovered = covered;
            this._call('SetVisible', '(b)', [!covered]);
        }
    }

    _hideClock() {
        const clock = Main.panel.statusArea.dateMenu?.container;
        if (!clock || this._clock)
            return;
        this._clock = clock;
        clock.hide();
        // La barre ré-affiche ses indicateurs quand la session change de mode.
        clock.connectObject('show', () => clock.hide(), this);
    }

    _showClock() {
        this._clock?.disconnectObject(this);
        this._clock?.show();
        this._clock = null;
    }

    // ───────────────────────────── liaison ─────────────────────────────

    _call(method, signature, args, onReply = null) {
        Gio.DBus.session.call(NAME, PATH, IFACE, method, new GLib.Variant(signature, args), null,
            Gio.DBusCallFlags.NO_AUTO_START, 3000, null, (bus, result) => {
                try {
                    const reply = bus.call_finish(result);
                    if (this._timeouts)
                        onReply?.(reply.deepUnpack());
                } catch (e) {
                    if (this._settings)
                        console.warn(`Nacre : ${method} : ${e.message}`);
                }
            });
    }

    _hello() {
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        const height = Math.round(Main.panel.height / scale) || 32;
        this._call('Hello', '(ub)', [height, St.Settings.get().enable_animations], ([json]) => {
            this._apply(json);
            this._wasCovered = undefined;
            this._syncVisible();
        });
    }

    _apply(json) {
        this._settings = JSON.parse(json);
        if (this._settings.hideClock)
            this._hideClock();
        else
            this._showClock();
        this._place();
        this._sendApps();
        this._sendAgenda();
    }

    _onSignal(signal, args) {
        switch (signal) {
        case 'LaunchApp':
            Shell.AppSystem.get_default().lookup_app(args[0])?.activate();
            break;
        case 'FocusApp': {
            const app = Shell.AppSystem.get_default().lookup_app(args[0]);
            if (app?.get_windows().length)
                app.activate();
            break;
        }
        case 'AdjustVolume':
            this._adjustVolume(args[0]);
            break;
        case 'ActivateNotification':
            this._notifications.get(args[0])?.activate();
            break;
        case 'OpenCalendar':
            this._openCalendar();
            break;
        case 'SettingsChanged':
            this._apply(args[0]);
            break;
        }
    }

    _openCalendar() {
        const menu = Main.panel.statusArea.dateMenu?.menu;
        if (!menu || menu.isOpen)
            return;
        // Un bouton masqué n'a pas de position : le menu s'ancre sur la barre le temps d'être ouvert.
        if (this._clock) {
            const anchor = menu.sourceActor;
            menu.sourceActor = Main.panel;
            const id = menu.connect('open-state-changed', (_m, open) => {
                if (open)
                    return;
                menu.disconnect(id);
                menu.sourceActor = anchor;
            });
        }
        menu.open();
    }

    _adjustVolume(delta) {
        const mixer = Volume.getMixerControl();
        const sink = mixer.get_default_sink();
        if (!sink || !Number.isFinite(delta))
            return;
        const max = mixer.get_vol_max_norm();
        const volume = Math.max(0, Math.min(max, sink.volume + delta * max));
        if (sink.is_muted && delta > 0)
            sink.change_is_muted(false);
        sink.volume = volume;
        sink.push_volume();
        this._call('Osd', '(sd)', [volume === 0 ? 'muted' : 'volume', volume / max]);
    }

    // ───────────────────────────── ce que le Shell sait ─────────────────────────────

    _sendApps() {
        if (!this._settings)
            return;
        const {apps, favorites, maxApps} = this._settings;
        const system = Shell.AppSystem.get_default();
        const list = favorites
            ? AppFavorites.getAppFavorites().getFavorites()
            : apps.map(id => system.lookup_app(id)).filter(a => a);
        this._call('SetApps', '(a(sss))',
            [list.slice(0, maxApps).map(a => [a.get_id(), a.get_name(), this._iconFile(a.get_icon())])]);
    }

    _iconFile(icon) {
        if (icon instanceof Gio.FileIcon)
            return icon.get_file().get_path() ?? '';
        return (icon && this._iconTheme.lookup_by_gicon(icon, 64, 0)?.get_filename()) ?? '';
    }

    // L'agenda arrive par salves : un seul envoi par salve.
    _queueAgenda() {
        if (!this._agendaId) {
            this._agendaId = this._after(500, () => {
                this._agendaId = 0;
                this._sendAgenda();
            });
        }
    }

    _sendAgenda() {
        if (!this._settings)
            return;
        let events = [];
        if (this._settings.agenda && this._eventSource) {
            const now = new Date();
            const until = new Date(now.getTime() + AGENDA_DAYS * 86400000);
            events = this._eventSource.getEvents(now, until)
                // Une journée entière n'est pas un rendez-vous.
                .filter(e => e.end - e.date < 86400000)
                .slice(0, 50)
                .map(e => [e.summary ?? '', Math.floor(e.date / 1000), Math.floor(e.end / 1000)]);
        }
        this._call('SetAgenda', '(a(sxx))', [events]);
    }

    _hookOsd() {
        const extension = this;
        const proto = Object.getPrototypeOf(Main.osdWindowManager);
        this._injections.overrideMethod(proto, '_showOsdWindow', original => function (index, icon, label, level, maxLevel) {
            const kind = extension._osdKind(icon);
            const take = kind && level >= 0 && extension._settings &&
                index === Main.layoutManager.primaryIndex && !extension._covered();
            if (!take) {
                original.call(this, index, icon, label, level, maxLevel);
                return;
            }
            this._osdWindows[index].cancel();
            extension._call('Osd', '(sd)', [kind, level]);
        });
    }

    _osdKind(icon) {
        const name = icon?.get_names?.()[0] ?? '';
        if (name.startsWith('audio-volume-muted'))
            return 'muted';
        if (name.startsWith('audio-volume'))
            return 'volume';
        if (name.startsWith('display-brightness'))
            return 'brightness';
        if (name.startsWith('keyboard-brightness'))
            return 'keyboard';
        if (name.startsWith('microphone-sensitivity'))
            return 'microphone';
        return null;
    }

    _hookBanners() {
        const extension = this;
        const proto = Object.getPrototypeOf(Main.messageTray);
        this._injections.overrideMethod(proto, '_onNotificationRequestBanner', original => function (source, notification) {
            // Les sources déjà ouvertes gardent cette fonction après `disable()` : elle s'efface alors.
            if (!extension._takesNotification(source, notification) || !extension._forward(source, notification))
                original.call(this, source, notification);
        });
    }

    _takesNotification(source, notification) {
        const s = this._settings;
        return s?.notifications && !notification.acknowledged &&
            notification.urgency !== Urgency.LOW && notification.urgency !== Urgency.CRITICAL &&
            source.policy.showBanners && !s.ignore.includes(source.title) && !this._covered();
    }

    // Vrai si la bannière GNOME doit s'effacer.
    _forward(source, notification) {
        const id = `n${++this._nextId}`;
        this._notifications.set(id, notification);
        notification.connectObject('destroy', () => {
            this._notifications.delete(id);
            this._call('NotificationClosed', '(s)', [id]);
        }, this);
        this._call('Notification', '(ssss)',
            [id, source.title ?? '', notification.title ?? '', this._plain(notification)]);
        if (!this._settings.replaceBanners)
            return false;
        notification.playSound();
        if (notification.isTransient)
            this._after(TRANSIENT_MS, () => this._notifications.get(id)?.destroy());
        return true;
    }

    _plain(notification) {
        const body = notification.body ?? '';
        if (!notification.useBodyMarkup)
            return body;
        const entities = {amp: '&', lt: '<', gt: '>', quot: '"', apos: "'"};
        return body.replace(/<[^>]*>/g, '').replace(/&(amp|lt|gt|quot|apos);/g, (_m, e) => entities[e]);
    }
}

//! Le cœur : reçoit des événements, met l'état à jour, et ne redessine que si l'affichage change.

use crate::config::{Click, Config, Hover, Scroll};
use crate::modules::{syncline, tekboard};
use crate::services::{Job, Shared, art, mpris, shell_bridge};
use crate::state::{Action, App as Launcher, Battery, Card, Event as Appointment, Face, Image, Peek, State, Track};
use crate::ui::paint::Assets;
use crate::wayland::Surface;
use crate::{api, watch};
use calloop::channel::Sender;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{LoopHandle, RegistrationToken};
use chrono::Local;
use futures_channel::mpsc::UnboundedSender;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zbus::Connection;

pub enum Event {
    Bus(UnboundedSender<Job>),
    Fatal(String),
    Hello {
        bar: u32,
        animations: bool,
    },
    Track(Option<Track>),
    Art {
        url: String,
        image: Option<Image>,
    },
    Battery(Option<Battery>),
    Agenda(Vec<Appointment>),
    Apps(Vec<Launcher>),
    Peek(Peek),
    NotificationClosed(String),
    Card {
        module: String,
        card: Option<Card>,
    },
    Visible(bool),
    Toggle,
    /// La minute a changé, ou l'horloge a été réglée.
    Minute,
    ConfigFile,
    TekboardFile,
}

/// Contenu d'un message D-Bus, envoyable à un autre fil.
trait Body: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync + 'static {}
impl<T: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync + 'static> Body for T {}

/// Échéances en attente. Une seule minuterie sert la plus proche.
#[derive(Default)]
struct Due {
    open: Option<Instant>,
    close: Option<Instant>,
    /// Progression du morceau, notch déployé seulement.
    tick: Option<Instant>,
    tekboard: Option<Instant>,
}

pub struct App {
    pub cfg: Config,
    pub state: State,
    pub assets: Assets,
    pub surface: Surface,
    pub exit: Option<Result<(), String>>,
    /// Hauteur de la barre annoncée par l'extension.
    pub bar: f32,
    pub system_animations: bool,
    pub visible: bool,
    /// Prochain changement sans transition : ouvert au clavier, le notch doit être déjà là.
    pub instant: bool,
    /// Le calque doit être repeint.
    pub dirty: bool,
    /// Position du pointeur dans la surface, s'il est sur le notch.
    pub pointer: Option<(f64, f64)>,
    pub pressed: Option<usize>,
    /// Cible survolée dans le calque affiché.
    pub hover: Option<usize>,
    /// Une action vient de fermer le notch : le survol ne le rouvre pas avant une sortie.
    hover_blocked: bool,
    scroll: f64,
    due: Due,
    timer: Option<(RegistrationToken, Instant)>,
    handle: LoopHandle<'static, App>,
    tx: Sender<Event>,
    shared: Shared,
    bus: Option<UnboundedSender<Job>>,
    config_path: PathBuf,
    tekboard: tekboard::Snapshot,
    pub watcher: watch::Watcher,
}

const TEKBOARD_SETTLE: Duration = Duration::from_millis(1500);

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(cfg: Config, config_path: PathBuf, surface: Surface, handle: LoopHandle<'static, App>, tx: Sender<Event>, shared: Shared, watcher: watch::Watcher) -> Self {
        let bar = if cfg.notch.height == 0 { 32.0 } else { cfg.notch.height as f32 };
        Self {
            assets: Assets::new(&cfg.theme.font),
            state: State::default(),
            surface,
            exit: None,
            bar,
            system_animations: true,
            visible: true,
            instant: false,
            dirty: true,
            pointer: None,
            pressed: None,
            hover: None,
            hover_blocked: false,
            scroll: 0.0,
            // Lue juste après la première image.
            due: Due { tekboard: Some(Instant::now() + Duration::from_millis(300)), ..Due::default() },
            timer: None,
            handle,
            tx,
            shared,
            bus: None,
            config_path,
            tekboard: Default::default(),
            watcher,
            cfg,
        }
    }

    pub fn handle(&mut self, event: Event) {
        let now = Instant::now();
        match event {
            Event::Bus(jobs) => self.bus = Some(jobs),
            Event::Fatal(e) => self.exit = Some(Err(e)),
            Event::Hello { bar, animations } => {
                if self.cfg.notch.height == 0 {
                    self.bar = bar as f32;
                }
                self.system_animations = animations;
                self.dirty = true;
            }
            Event::Track(track) => {
                let announce = self.state.set_track(track);
                self.fetch_art();
                if announce && self.cfg.media.enabled && self.cfg.media.announce {
                    self.peek(Peek::Track, now);
                }
                self.refresh_cards();
                self.dirty = true;
            }
            Event::Art { url, image } => {
                if self.state.track.as_ref().is_some_and(|t| t.art_url == url) {
                    self.state.art = image.map(Arc::new);
                    self.dirty = true;
                }
                release_memory();
            }
            Event::Battery(b) => {
                let speak = self.state.set_battery(b, self.cfg.battery.low);
                if speak && self.cfg.battery.enabled {
                    self.peek(Peek::Power, now);
                }
                self.dirty |= speak || self.state.battery_matters(&self.cfg);
            }
            Event::Agenda(events) => {
                self.dirty |= self.state.agenda != events;
                self.state.agenda = events;
            }
            Event::Apps(apps) => {
                if self.state.apps != apps {
                    self.assets.forget_icons();
                    self.state.apps = apps;
                    self.dirty = true;
                }
            }
            Event::Peek(p) => {
                if !matches!(p, Peek::Notification { .. }) || self.cfg.notifications.enabled {
                    self.peek(p, now);
                }
            }
            Event::NotificationClosed(id) => {
                self.dirty |= self.state.forget_notification(&id);
            }
            Event::Card { module, card } => {
                // Préfixe : un module tiers ne peut pas prendre la place d'un module intégré.
                let key = format!("ext:{module}");
                match card {
                    Some(c) => self.state.cards.insert(key, c),
                    None => self.state.cards.remove(&key),
                };
                self.dirty |= self.state.open;
            }
            Event::Visible(v) => {
                self.visible = v;
                if !v {
                    self.state.peek = None;
                    self.set_open(false);
                }
                self.dirty = true;
            }
            Event::Toggle => {
                let open = !self.state.open;
                self.instant = true;
                self.set_open(open);
            }
            Event::Minute => {
                self.refresh_cards();
                self.assets.text.trim();
                self.dirty = true;
            }
            Event::ConfigFile => self.reload_config(),
            Event::TekboardFile => {
                // TekBoard écrit par rafales : une seule lecture, une fois le calme revenu.
                self.due.tekboard = Some(now + TEKBOARD_SETTLE);
            }
        }
    }

    fn peek(&mut self, peek: Peek, now: Instant) {
        let base = Duration::from_millis(self.cfg.behavior.peek_ms);
        let duration = match peek {
            Peek::Level { .. } => base / 2,
            Peek::Notification { .. } => base * 2,
            _ => base,
        };
        if self.visible {
            self.dirty |= self.state.show(peek, now, duration);
        }
    }

    fn set_open(&mut self, open: bool) {
        if self.state.open == open {
            return;
        }
        self.state.open = open;
        self.due.open = None;
        self.due.close = None;
        self.pressed = None;
        if open {
            self.state.peek = None;
            self.refresh_cards();
        }
        self.dirty = true;
    }

    fn fetch_art(&mut self) {
        let Some(track) = &self.state.track else { return };
        if self.state.art.is_some() || track.art_url.is_empty() || !self.cfg.media.enabled {
            return;
        }
        let (url, tx, remote) = (track.art_url.clone(), self.tx.clone(), self.cfg.media.remote_art);
        let _ = std::thread::Builder::new().name("nacre-art".into()).spawn(move || {
            let image = art::load(&url, remote);
            let _ = tx.send(Event::Art { url, image });
        });
    }

    /// Recalcule ce qui dépend de l'heure ou de l'ouverture. Ne lit pas de fichier, sauf
    /// `/proc` pour Syncline, et seulement déployé.
    fn refresh_cards(&mut self) {
        let now = Local::now();
        self.state.course = self.tekboard.course(now).cloned();
        self.state.cards.insert("tekboard".into(), self.tekboard.card(now));
        let card = if self.cfg.modules.syncline.enabled && self.state.open {
            let playing = self.state.track.is_some();
            syncline::card(playing && syncline::running(), playing)
        } else {
            Card { rows: Vec::new(), expires: None }
        };
        self.state.cards.insert("syncline".into(), card);
    }

    fn read_tekboard(&mut self) {
        let settings = &self.cfg.modules.tekboard;
        self.tekboard = Default::default();
        if settings.enabled {
            let path = tekboard::database(settings);
            if path.exists() {
                // Avant la lecture : une écriture simultanée sera signalée.
                self.watcher.tekboard(&path);
                match tekboard::read(settings, Local::now()) {
                    Ok(s) => self.tekboard = s,
                    Err(e) => eprintln!("nacre : TekBoard ignoré : {e}"),
                }
            }
        }
        self.refresh_cards();
        self.dirty = true;
        release_memory();
    }

    fn reload_config(&mut self) {
        let new = match Config::load(&self.config_path) {
            Ok(c) if c == self.cfg => return,
            Ok(c) => c,
            Err(e) => {
                eprintln!("nacre : configuration inchangée : {e:#}");
                return;
            }
        };
        if new.theme.font != self.cfg.theme.font {
            self.assets = Assets::new(&new.theme.font);
        }
        if new.notch.height != 0 {
            self.bar = new.notch.height as f32;
        }
        self.surface.resize(new.notch.width);
        *self.shared.config.lock().unwrap_or_else(|e| e.into_inner()) = new.clone();
        // Un module retiré de la configuration disparaît tout de suite.
        self.state.cards.retain(|k, _| k.strip_prefix("ext:").is_none_or(|m| new.modules.external.get(m).is_some_and(|m| m.enabled)));
        self.cfg = new;
        self.due.tekboard = Some(Instant::now());
        self.emit("SettingsChanged", (shell_bridge::settings(&self.cfg),));
        self.dirty = true;
    }

    // ───────────────────────────── pointeur ─────────────────────────────

    pub fn pointer_moved(&mut self, at: Option<(f64, f64)>) {
        let now = Instant::now();
        let entered = self.pointer.is_none() && at.is_some();
        self.pointer = at;
        if at.is_none() {
            self.hover_blocked = false;
            self.pressed = None;
            self.due.open = None;
            if self.state.open {
                self.due.close = Some(now + Duration::from_millis(self.cfg.behavior.close_delay_ms));
            }
        } else if entered {
            self.due.close = None;
            // Une notification se lit et se clique : elle ne se déploie pas sous le pointeur.
            let reading = matches!(self.state.peek, Some((Peek::Notification { .. }, _)));
            if !self.state.open && self.cfg.behavior.hover == Hover::Open && !self.hover_blocked && !reading {
                self.due.open = Some(now + Duration::from_millis(self.cfg.behavior.hover_delay_ms));
            }
        }
    }

    pub fn pressed(&mut self) {
        self.pressed = self.surface.hit(self.pointer);
        self.dirty |= self.pressed.is_some();
    }

    pub fn released(&mut self) {
        let hit = self.surface.hit(self.pointer);
        self.dirty |= self.pressed.is_some();
        if hit.is_some() && hit == self.pressed.take() {
            let hit = self.surface.layer().and_then(|l| hit.and_then(|i| l.hits.get(i))).cloned();
            if let (Some(hit), Some((x, _))) = (hit, self.surface.to_layer(self.pointer)) {
                self.act(hit.action, (x - hit.x) / hit.w);
            }
        } else if self.state.face() != Face::Open {
            self.click(self.cfg.behavior.click);
        }
    }

    pub fn click(&mut self, click: Click) {
        match click {
            Click::Open => self.set_open(true),
            Click::PlayPause => self.act(Action::PlayPause, 0.0),
            Click::None => {}
        }
    }

    /// `amount` en crans de molette, positif vers le bas.
    pub fn scrolled(&mut self, amount: f64) {
        if self.cfg.behavior.scroll == Scroll::None {
            return;
        }
        self.scroll += amount;
        let steps = self.scroll.trunc();
        if steps != 0.0 {
            self.scroll -= steps;
            self.emit("AdjustVolume", (-steps.clamp(-5.0, 5.0) * 0.04,));
        }
    }

    // ───────────────────────────── actions ─────────────────────────────

    fn act(&mut self, action: Action, fraction: f32) {
        // Ce qui ouvre autre chose referme le notch ; le reste le laisse en place.
        let mut leave = true;
        match action {
            Action::PlayPause | Action::Next | Action::Previous => {
                leave = false;
                let method = match action {
                    Action::Next => "Next",
                    Action::Previous => "Previous",
                    _ => "PlayPause",
                };
                if let Some(t) = &self.state.track {
                    self.player(t.player.clone(), method, ());
                }
            }
            Action::Seek(_) => {
                leave = false;
                if let Some(t) = self.state.track.as_mut().filter(|t| t.length > 0) {
                    let target = (t.length as f64 * f64::from(fraction.clamp(0.0, 1.0))) as i64;
                    let offset = target - t.position_at(Instant::now());
                    // Affiché tout de suite ; le lecteur confirmera par `Seeked`.
                    t.position = target;
                    t.read_at = Instant::now();
                    let player = t.player.clone();
                    self.player(player, "Seek", (offset,));
                    self.dirty = true;
                }
            }
            Action::Calendar => self.emit("OpenCalendar", ()),
            Action::Launch(id) => self.emit("LaunchApp", (id,)),
            Action::Notification(id) => self.emit("ActivateNotification", (id,)),
            Action::TekBoard(page) => {
                // L'instance unique de TekBoard reçoit la page ; le Shell la met au premier plan.
                crate::spawn_detached("tekboard", &["--page", page]);
                self.emit("FocusApp", (tekboard::DESKTOP_ID,));
            }
            Action::Module { module, action } => {
                let app = self.cfg.modules.external.get(&module).map(|m| m.app.clone()).unwrap_or_default();
                if !app.is_empty() {
                    self.emit("LaunchApp", (app,));
                }
                self.emit_on(api::PATH, api::INTERFACE, "ActionInvoked", (module, action));
            }
        }
        if leave {
            self.state.peek = None;
            self.set_open(false);
            self.hover_blocked = true;
            self.dirty = true;
        }
    }

    fn player<B: Body>(&self, player: String, method: &'static str, body: B) {
        self.background(move |bus: Connection| async move {
            if let Err(e) = bus.call_method(Some(player.as_str()), mpris::PATH, Some(mpris::PLAYER), method, &body).await {
                eprintln!("nacre : {method} refusé par {player} : {e}");
            }
        });
    }

    fn emit<B: Body>(&self, signal: &'static str, body: B) {
        self.emit_on(shell_bridge::PATH, shell_bridge::INTERFACE, signal, body);
    }

    fn emit_on<B: Body>(&self, path: &'static str, interface: &'static str, signal: &'static str, body: B) {
        self.background(move |bus: Connection| async move {
            if let Err(e) = bus.emit_signal(None::<&str>, path, interface, signal, &body).await {
                eprintln!("nacre : signal {signal} perdu : {e}");
            }
        });
    }

    fn background<F, Fut>(&self, job: F)
    where
        F: FnOnce(Connection) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        if let Some(bus) = &self.bus {
            let _ = bus.unbounded_send(Box::new(move |c| Box::pin(job(c))));
        }
    }

    // ───────────────────────────── échéances et dessin ─────────────────────────────

    /// Appelé après chaque réveil : échéances, dessin si besoin, puis prochaine minuterie.
    pub fn settle(&mut self) {
        let now = Instant::now();
        let past = |d: &mut Option<Instant>| d.is_some_and(|t| t <= now) && d.take().is_some();
        if past(&mut self.due.open) {
            self.set_open(true);
        }
        if past(&mut self.due.close) {
            self.set_open(false);
        }
        if past(&mut self.due.tekboard) {
            self.read_tekboard();
        }
        self.dirty |= past(&mut self.due.tick);
        // Une notification survolée reste le temps d'être lue.
        let reading = self.pointer.is_some() && matches!(self.state.peek, Some((Peek::Notification { .. }, _)));
        if reading
            && let Some((_, until)) = &mut self.state.peek
            && *until <= now
        {
            *until = now + Duration::from_millis(600);
        }
        self.dirty |= self.state.expire(now);
        if let Some(p) = self.state.take_waiting() {
            self.peek(p, now);
        }

        self.draw();

        let ticking = self.visible && self.state.open && self.cfg.media.enabled && self.state.track.as_ref().is_some_and(|t| t.playing && t.length > 0);
        if !ticking {
            self.due.tick = None;
        } else if self.due.tick.is_none()
            && let Some(t) = &self.state.track
        {
            // Au changement de seconde affichée, pas à intervalle arbitraire.
            let left = 1_000_000 - t.position_at(now) % 1_000_000;
            self.due.tick = Some(now + Duration::from_micros(left as u64 + 5_000));
        }
        self.schedule();
    }

    fn schedule(&mut self) {
        let peek = self.state.peek.as_ref().map(|(_, until)| *until);
        let cards = self.state.cards.values().filter_map(|c| c.expires).min();
        let next = [self.due.open, self.due.close, self.due.tick, self.due.tekboard, peek, cards].into_iter().flatten().min();
        if next == self.timer.as_ref().map(|(_, at)| *at) {
            return;
        }
        if let Some((token, _)) = self.timer.take() {
            self.handle.remove(token);
        }
        if let Some(at) = next {
            let timer = Timer::from_deadline(at);
            // Le réveil suffit : `settle` fait le travail.
            if let Ok(token) = self.handle.insert_source(timer, |_, _, app: &mut App| {
                app.timer = None;
                TimeoutAction::Drop
            }) {
                self.timer = Some((token, at));
            }
        }
    }
}

/// Rend au système les gros tampons temporaires (image ou JSON décodés).
fn release_memory() {
    // SAFETY : `malloc_trim` n'a pas de précondition et peut être appelée de tout fil.
    unsafe {
        libc::malloc_trim(0);
    }
}

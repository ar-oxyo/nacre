//! État affiché, sans rien savoir de Wayland ni de D-Bus. Tout ce qui décide de ce que le
//! notch montre est ici, et se teste sans écran.

use crate::config::Config;
use crate::ui::icons::Icon;
use chrono::{DateTime, Local};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Nom D-Bus du lecteur.
    pub player: String,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub art_url: String,
    pub length: i64,
    pub position: i64,
    /// Instant où `position` a été lue.
    pub read_at: Instant,
    pub rate: f64,
    pub playing: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
}

impl Track {
    /// Position courante, en microsecondes, déduite sans réinterroger le lecteur.
    pub fn position_at(&self, now: Instant) -> i64 {
        let moved = if self.playing { (now.saturating_duration_since(self.read_at).as_micros() as f64 * self.rate) as i64 } else { 0 };
        let p = (self.position + moved).max(0);
        if self.length > 0 { p.min(self.length) } else { p }
    }

    fn same_song(&self, other: &Track) -> bool {
        self.player == other.player && self.title == other.title && self.artist == other.artist
    }
}

/// Image RGBA prémultipliée.
#[derive(Debug)]
pub struct Image {
    pub size: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub title: String,
    pub start: DateTime<Local>,
    pub end: Option<DateTime<Local>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub icon: Icon,
    pub title: String,
    pub detail: String,
    pub progress: Option<f32>,
    pub action: Option<Action>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    PlayPause,
    Next,
    Previous,
    /// Fraction du morceau.
    Seek(f32),
    Calendar,
    Launch(String),
    /// Page de TekBoard (`tekboard --page …`).
    TekBoard(&'static str),
    Notification(String),
    Module {
        module: String,
        action: String,
    },
}

/// Bloc publié par un module.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub rows: Vec<Row>,
    pub expires: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Volume,
    Muted,
    Brightness,
    Keyboard,
    Microphone,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Peek {
    Track,
    Level { kind: Level, value: f32 },
    Power,
    Notification { id: String, app: String, title: String, body: String, action: Action },
}

impl Peek {
    fn rank(&self) -> u8 {
        match self {
            Peek::Track => 0,
            Peek::Power => 1,
            Peek::Notification { .. } => 2,
            Peek::Level { .. } => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Rest,
    Peek,
    Open,
}

#[derive(Default)]
pub struct State {
    pub track: Option<Track>,
    pub art: Option<Arc<Image>>,
    pub battery: Option<Battery>,
    pub agenda: Vec<Event>,
    pub course: Option<Event>,
    pub apps: Vec<App>,
    pub cards: BTreeMap<String, Card>,
    pub peek: Option<(Peek, Instant)>,
    waiting: Option<Peek>,
    pub open: bool,
}

impl State {
    pub fn face(&self) -> Face {
        if self.open {
            Face::Open
        } else if self.peek.is_some() {
            Face::Peek
        } else {
            Face::Rest
        }
    }

    /// Affiche une information ponctuelle. Une information moins importante n'en chasse pas
    /// une autre, et le notch déployé ne montre que les niveaux. Une notification écartée
    /// attend son tour : la bannière de GNOME s'est déjà effacée pour elle.
    pub fn show(&mut self, peek: Peek, now: Instant, duration: Duration) -> bool {
        let busy = self.peek.as_ref().is_some_and(|(current, until)| *until > now && current.rank() > peek.rank());
        if busy || (self.open && !matches!(peek, Peek::Level { .. })) {
            if matches!(peek, Peek::Notification { .. }) {
                self.waiting = Some(peek);
            }
            return false;
        }
        if let Some((cut @ Peek::Notification { .. }, _)) = self.peek.take()
            && matches!(peek, Peek::Level { .. })
        {
            self.waiting = Some(cut);
        }
        self.peek = Some((peek, now + duration));
        true
    }

    /// Notification en attente, dès que la place est libre.
    pub fn take_waiting(&mut self) -> Option<Peek> {
        if self.open || self.peek.is_some() { None } else { self.waiting.take() }
    }

    /// La notification a disparu côté GNOME. Vrai si elle était affichée.
    pub fn forget_notification(&mut self, closed: &str) -> bool {
        let is = |p: &Peek| matches!(p, Peek::Notification { id, .. } if id == closed);
        if self.waiting.as_ref().is_some_and(is) {
            self.waiting = None;
        }
        let shown = self.peek.as_ref().is_some_and(|(p, _)| is(p));
        if shown {
            self.peek = None;
        }
        shown
    }

    /// Retire ce qui a expiré. Rend vrai si l'affichage change.
    pub fn expire(&mut self, now: Instant) -> bool {
        let before = (self.peek.is_some(), self.cards.len());
        if self.peek.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.peek = None;
        }
        self.cards.retain(|_, c| c.expires.is_none_or(|e| e > now));
        before != (self.peek.is_some(), self.cards.len())
    }

    /// Nouveau morceau : vrai s'il mérite une annonce (lecture en cours, titre différent).
    pub fn set_track(&mut self, track: Option<Track>) -> bool {
        let announce = match (&self.track, &track) {
            (Some(old), Some(new)) => new.playing && !new.title.is_empty() && !old.same_song(new),
            _ => false,
        };
        let art_changed = self.track.as_ref().map(|t| &t.art_url) != track.as_ref().map(|t| &t.art_url);
        if art_changed {
            self.art = None;
        }
        self.track = track;
        announce
    }

    /// Changement de batterie : vrai s'il mérite d'être dit (branchement, seuil franchi).
    pub fn set_battery(&mut self, new: Option<Battery>, low: u8) -> bool {
        let old = std::mem::replace(&mut self.battery, new);
        let (Some(old), Some(new)) = (old, new) else { return false };
        let crossed = [low, 10, 5].iter().any(|t| *t <= low && old.percent > *t && new.percent <= *t);
        old.plugged != new.plugged || (!new.plugged && crossed)
    }

    /// La batterie ne se montre que si elle a quelque chose à dire.
    pub fn battery_matters(&self, cfg: &Config) -> bool {
        cfg.battery.enabled && self.battery.is_some_and(|b| b.charging || (!b.plugged && b.percent <= cfg.battery.low))
    }

    /// Prochain événement de l'agenda : celui en cours s'il vient de commencer, sinon le suivant.
    pub fn next_event(&self, now: DateTime<Local>) -> Option<&Event> {
        next_of(&self.agenda, now)
    }

    /// Événement assez proche pour être rappelé dans le notch rétracté.
    pub fn reminder(&self, cfg: &Config, now: DateTime<Local>) -> Option<&Event> {
        if cfg.agenda.remind_min == 0 {
            return None;
        }
        let agenda = cfg.agenda.enabled.then_some(self.agenda.iter()).into_iter().flatten();
        agenda.chain(self.course.iter()).filter(|e| e.start > now && crate::when::minutes_until(now, e.start) <= i64::from(cfg.agenda.remind_min)).min_by_key(|e| e.start)
    }
}

/// Un événement commencé depuis moins de 15 minutes compte encore comme « prochain ».
pub fn next_of(events: &[Event], now: DateTime<Local>) -> Option<&Event> {
    events.iter().filter(|e| e.start + chrono::Duration::minutes(15) > now && e.end.is_none_or(|end| end > now)).min_by_key(|e| e.start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn track(title: &str, playing: bool) -> Track {
        Track {
            player: "org.mpris.MediaPlayer2.x".into(),
            id: "/1".into(),
            title: title.into(),
            artist: "A".into(),
            art_url: title.into(),
            length: 200_000_000,
            position: 10_000_000,
            read_at: Instant::now(),
            rate: 1.0,
            playing,
            can_next: true,
            can_previous: true,
            can_seek: true,
        }
    }

    #[test]
    fn position_moves_only_while_playing_and_stops_at_the_end() {
        let t = track("a", true);
        assert_eq!(t.position_at(t.read_at + Duration::from_secs(5)), 15_000_000);
        assert_eq!(t.position_at(t.read_at + Duration::from_secs(5000)), 200_000_000);
        let p = track("a", false);
        assert_eq!(p.position_at(p.read_at + Duration::from_secs(5)), 10_000_000);
    }

    #[test]
    fn a_song_is_announced_once_and_not_at_startup() {
        let mut s = State::default();
        assert!(!s.set_track(Some(track("a", true))));
        assert!(!s.set_track(Some(track("a", false))));
        assert!(s.set_track(Some(track("b", true))));
        assert!(!s.set_track(Some(track("b", true))));
        assert!(!s.set_track(Some(track("c", false))));
    }

    #[test]
    fn a_song_does_not_hide_a_notification_but_volume_does() {
        let mut s = State::default();
        let now = Instant::now();
        let n = Peek::Notification { id: "1".into(), app: "a".into(), title: "t".into(), body: String::new(), action: Action::Calendar };
        assert!(s.show(n, now, Duration::from_secs(3)));
        assert!(!s.show(Peek::Track, now, Duration::from_secs(3)));
        assert!(s.show(Peek::Level { kind: Level::Volume, value: 0.5 }, now, Duration::from_secs(1)));
        assert!(s.expire(now + Duration::from_secs(2)));
        assert_eq!(s.face(), Face::Rest);
        // Coupée par le volume, la notification revient.
        assert!(matches!(s.take_waiting(), Some(Peek::Notification { .. })));
        assert!(s.take_waiting().is_none());
    }

    #[test]
    fn a_notification_received_while_open_waits_for_the_notch_to_close() {
        let mut s = State { open: true, ..Default::default() };
        let now = Instant::now();
        let n = |id: &str| Peek::Notification { id: id.into(), app: "a".into(), title: "t".into(), body: String::new(), action: Action::Calendar };
        assert!(!s.show(n("1"), now, Duration::from_secs(3)));
        assert!(s.take_waiting().is_none());
        assert!(s.show(Peek::Level { kind: Level::Volume, value: 0.5 }, now, Duration::from_secs(1)));
        s.expire(now + Duration::from_secs(1));
        s.open = false;
        assert_eq!(s.take_waiting(), Some(n("1")));
        // Lue ailleurs entre-temps : elle ne revient pas.
        s.open = true;
        s.show(n("2"), now, Duration::from_secs(3));
        s.forget_notification("2");
        s.open = false;
        assert!(s.take_waiting().is_none());
    }

    #[test]
    fn battery_speaks_only_when_it_matters() {
        let b = |percent, plugged| Some(Battery { percent, charging: plugged, plugged });
        let mut s = State::default();
        assert!(!s.set_battery(b(50, false), 20));
        assert!(!s.set_battery(b(49, false), 20));
        assert!(s.set_battery(b(20, false), 20));
        assert!(!s.set_battery(b(19, false), 20));
        assert!(s.set_battery(b(10, false), 20));
        assert!(s.set_battery(b(10, true), 20));
        assert!(!s.set_battery(b(11, true), 20));
        assert!(s.battery_matters(&Config::default()));
    }

    #[test]
    fn the_reminder_follows_the_configured_delay() {
        let at = |h, m| Local.with_ymd_and_hms(2026, 12, 22, h, m, 0).unwrap();
        let e = |h, m| Event { title: format!("{h}"), start: at(h, m), end: Some(at(h + 1, m)) };
        let s = State { agenda: vec![e(9, 0), e(14, 0), e(16, 0)], course: Some(e(15, 0)), ..Default::default() };
        let cfg = Config::default();
        assert!(s.reminder(&cfg, at(13, 30)).is_none());
        assert_eq!(s.reminder(&cfg, at(13, 50)).unwrap().title, "14");
        assert_eq!(s.reminder(&cfg, at(14, 50)).unwrap().title, "15");
        assert_eq!(s.next_event(at(14, 5)).unwrap().title, "14");
        assert_eq!(s.next_event(at(14, 30)).unwrap().title, "16");
    }
}

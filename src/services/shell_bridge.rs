//! Pont avec l'extension GNOME : ce que seul le Shell sait (volume, luminosité, agenda,
//! notifications, applications). Réservé au processus qui possède `org.gnome.Shell`.

use super::Shared;
use crate::app::Event;
use crate::modules::external::clean;
use crate::state::{Action, App, Event as Appointment, Level, Peek};
use calloop::channel::Sender;
use chrono::{DateTime, Local};
use zbus::{Connection, fdo, interface, message::Header, object_server::SignalEmitter};

pub const PATH: &str = "/io/github/ar_oxyo/Nacre1/Shell";
pub const INTERFACE: &str = "io.github.ar_oxyo.Nacre1.Shell";

pub struct Bridge {
    pub tx: Sender<Event>,
    pub shared: Shared,
}

async fn from_shell(conn: &Connection, header: &Header<'_>) -> fdo::Result<()> {
    let owner = fdo::DBusProxy::new(conn).await?.get_name_owner("org.gnome.Shell".try_into().map_err(zbus::Error::from)?).await?;
    if header.sender().is_some_and(|s| s.as_str() == owner.as_str()) {
        Ok(())
    } else {
        Err(fdo::Error::AccessDenied("réservé à GNOME Shell".into()))
    }
}

fn local(seconds: i64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp(seconds, 0).map(|d| d.with_timezone(&Local))
}

#[interface(name = "io.github.ar_oxyo.Nacre1.Shell")]
impl Bridge {
    /// Premier contact. Rend les réglages que l'extension applique elle-même (JSON).
    async fn hello(&self, bar_height: u32, animations: bool, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<String> {
        from_shell(c, &h).await?;
        let _ = self.tx.send(Event::Hello { bar: bar_height.clamp(24, 48), animations });
        Ok(settings(&self.shared.config()))
    }

    async fn osd(&self, kind: &str, value: f64, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let kind = match kind {
            "volume" => Level::Volume,
            "muted" => Level::Muted,
            "brightness" => Level::Brightness,
            "keyboard" => Level::Keyboard,
            "microphone" => Level::Microphone,
            _ => return Err(fdo::Error::InvalidArgs("type inconnu".into())),
        };
        let value = if value.is_finite() { value.clamp(0.0, 1.5) as f32 } else { 0.0 };
        let _ = self.tx.send(Event::Peek(Peek::Level { kind, value }));
        Ok(())
    }

    async fn notification(&self, id: &str, app: &str, title: &str, body: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let _ = self.tx.send(Event::Peek(Peek::Notification {
            id: id.into(),
            app: clean(app, 40),
            title: clean(title, 120),
            body: clean(body, 200),
            action: Action::Notification(id.into()),
        }));
        Ok(())
    }

    async fn notification_closed(&self, id: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let _ = self.tx.send(Event::NotificationClosed(id.into()));
        Ok(())
    }

    /// (identifiant `.desktop`, nom, fichier d'icône)
    async fn set_apps(&self, apps: Vec<(String, String, String)>, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let apps = apps.into_iter().take(9).map(|(id, name, icon)| App { id, name, icon }).collect();
        let _ = self.tx.send(Event::Apps(apps));
        Ok(())
    }

    /// (titre, début, fin) en secondes Unix.
    async fn set_agenda(&self, events: Vec<(String, i64, i64)>, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let events = events
            .into_iter()
            .take(50)
            .filter_map(|(title, start, end)| Some(Appointment { title: clean(&title, 120), start: local(start)?, end: local(end).filter(|_| end > start) }))
            .collect();
        let _ = self.tx.send(Event::Agenda(events));
        Ok(())
    }

    /// Faux quand une fenêtre plein écran couvre le notch : plus rien n'est dessiné.
    async fn set_visible(&self, visible: bool, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &Connection) -> fdo::Result<()> {
        from_shell(c, &h).await?;
        let _ = self.tx.send(Event::Visible(visible));
        Ok(())
    }

    #[zbus(signal)]
    pub async fn launch_app(e: &SignalEmitter<'_>, id: &str) -> zbus::Result<()>;
    /// Met au premier plan une application déjà ouverte, sans jamais la lancer.
    #[zbus(signal)]
    pub async fn focus_app(e: &SignalEmitter<'_>, id: &str) -> zbus::Result<()>;
    #[zbus(signal)]
    pub async fn adjust_volume(e: &SignalEmitter<'_>, delta: f64) -> zbus::Result<()>;
    #[zbus(signal)]
    pub async fn activate_notification(e: &SignalEmitter<'_>, id: &str) -> zbus::Result<()>;
    #[zbus(signal)]
    pub async fn open_calendar(e: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal)]
    pub async fn settings_changed(e: &SignalEmitter<'_>, settings: &str) -> zbus::Result<()>;
}

/// La part de la configuration qui concerne l'extension.
pub fn settings(c: &crate::config::Config) -> String {
    serde_json::json!({
        "position": c.notch.position.as_str(),
        "offset": c.notch.offset,
        "hideClock": c.notch.hide_clock,
        "notifications": c.notifications.enabled,
        "replaceBanners": c.notifications.replace_banners,
        "ignore": c.notifications.ignore,
        "agenda": c.agenda.enabled,
        "apps": if c.apps.enabled { c.apps.list.clone() } else { Vec::new() },
        "favorites": c.apps.enabled && c.apps.list.is_empty(),
        "maxApps": c.apps.max,
    })
    .to_string()
}

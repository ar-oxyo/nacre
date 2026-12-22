//! API publique D-Bus, décrite dans `docs/MODULES.md`.

use crate::app::Event;
use crate::modules::external::{self, Refusal};
use crate::services::{Shared, shell_bridge};
use crate::state::{Action, Peek};
use calloop::channel::Sender;
use std::time::Instant;
use zbus::{Connection, connection, fdo, interface, object_server::SignalEmitter};

pub const NAME: &str = "io.github.ar_oxyo.Nacre";
pub const PATH: &str = "/io/github/ar_oxyo/Nacre1";
pub const INTERFACE: &str = "io.github.ar_oxyo.Nacre1";

struct Api {
    tx: Sender<Event>,
    shared: Shared,
}

impl From<Refusal> for fdo::Error {
    fn from(r: Refusal) -> Self {
        match r {
            Refusal::Denied(m) => fdo::Error::AccessDenied(m),
            Refusal::Invalid(m) => fdo::Error::InvalidArgs(m),
            Refusal::TooFast => fdo::Error::LimitsExceeded("trop de publications".into()),
        }
    }
}

#[interface(name = "io.github.ar_oxyo.Nacre1")]
impl Api {
    /// Remplace les lignes du module.
    fn publish(&self, module: &str, json: &str) -> fdo::Result<()> {
        let cfg = self.shared.config();
        let mut limiter = self.shared.limiter.lock().unwrap_or_else(|e| e.into_inner());
        let card = external::publish(&cfg, &mut limiter, module, json, Instant::now())?;
        let _ = self.tx.send(Event::Card { module: module.into(), card: Some(card) });
        Ok(())
    }

    fn withdraw(&self, module: &str) -> fdo::Result<()> {
        external::allowed(&self.shared.config(), module)?;
        let _ = self.tx.send(Event::Card { module: module.into(), card: None });
        Ok(())
    }

    /// Information ponctuelle.
    fn notify(&self, module: &str, title: &str, body: &str) -> fdo::Result<()> {
        let cfg = self.shared.config();
        let mut limiter = self.shared.limiter.lock().unwrap_or_else(|e| e.into_inner());
        let (title, body) = external::notify(&cfg, &mut limiter, module, title, body, Instant::now())?;
        let _ = self.tx.send(Event::Peek(Peek::Notification {
            id: String::new(),
            app: external::clean(module, 40),
            title,
            body,
            action: Action::Module { module: module.into(), action: "notification".into() },
        }));
        Ok(())
    }

    /// Ouvre ou ferme le notch (raccourci clavier : `nacre toggle`).
    fn toggle(&self) {
        let _ = self.tx.send(Event::Toggle);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }

    /// Une ligne du module a été cliquée.
    #[zbus(signal)]
    async fn action_invoked(e: &SignalEmitter<'_>, module: &str, action: &str) -> zbus::Result<()>;
}

pub async fn serve(tx: Sender<Event>, shared: Shared) -> Result<Connection, String> {
    let build = async {
        connection::Builder::session()
            .serve_at(PATH, Api { tx: tx.clone(), shared: shared.clone() })
            .serve_at(shell_bridge::PATH, shell_bridge::Bridge { tx, shared })
            .name(NAME)
            .build()
            .await
    };
    build.await.map_err(|e| match e {
        zbus::Error::NameTaken => "Nacre tourne déjà".into(),
        e => format!("D-Bus : {e}"),
    })
}

/// `nacre toggle`
pub fn toggle() -> zbus::Result<()> {
    zbus::block_on(async {
        let conn = Connection::session().await?;
        conn.call_method(Some(NAME), PATH, Some(INTERFACE), "Toggle", &()).await?;
        Ok(())
    })
}

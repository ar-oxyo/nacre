//! Sources système. Chacune attend des signaux D-Bus et n'envoie que des [`Event`].

pub mod art;
pub mod mpris;
pub mod power;
pub mod shell_bridge;

use crate::api;
use crate::app::Event;
use crate::config::Config;
use crate::modules::external::Limiter;
use calloop::channel::Sender;
use futures_util::StreamExt;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Demande de la boucle d'affichage, exécutée dans le fil D-Bus.
pub type Job = Box<dyn FnOnce(zbus::Connection) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// Partagé entre la boucle d'affichage et D-Bus.
#[derive(Clone)]
pub struct Shared {
    pub config: Arc<Mutex<Config>>,
    pub limiter: Arc<Mutex<Limiter>>,
}

impl Shared {
    pub fn new(config: Config) -> Self {
        Self { config: Arc::new(Mutex::new(config)), limiter: Arc::default() }
    }

    pub fn config(&self) -> Config {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Lance les services dans leur fil. L'affichage n'attend pas D-Bus pour sa première image.
pub fn start(tx: Sender<Event>, shared: Shared) {
    // La pile n'est réservée que virtuellement : seules les pages touchées comptent.
    let spawned = std::thread::Builder::new().name("nacre-dbus".into()).spawn(move || zbus::block_on(run(tx, shared)));
    if let Err(e) = spawned {
        eprintln!("nacre : services non démarrés : {e}");
    }
}

async fn run(tx: Sender<Event>, shared: Shared) {
    let session = match api::serve(tx.clone(), shared.clone()).await {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(Event::Fatal(e));
            return;
        }
    };
    let (jobs, queue) = futures_channel::mpsc::unbounded::<Job>();
    let _ = tx.send(Event::Bus(jobs));
    // En parallèle : un lecteur qui ne répond pas ne bloque pas les autres demandes.
    let work = queue.for_each_concurrent(8, |job| job(session.clone()));
    let media = async {
        if let Err(e) = mpris::run(&session, &tx, &shared).await {
            eprintln!("nacre : lecteur multimédia indisponible : {e}");
        }
    };
    let power = async {
        if let Err(e) = power::run(&tx).await {
            eprintln!("nacre : batterie indisponible : {e}");
        }
    };
    futures_util::future::join3(media, power, work).await;
}

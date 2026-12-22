//! Nacre : un notch natif pour GNOME/Wayland.

mod api;
mod app;
mod config;
mod modules;
mod services;
mod state;
mod ui;
mod watch;
mod wayland;
mod when;

use anyhow::{Context, Result};
use app::{App, Event};
use calloop::generic::Generic;
use calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction, channel};
use calloop_wayland_source::WaylandSource;
use config::Config;
use rustix::time::{Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create, timerfd_settime};
use smithay_client_toolkit::reexports::client::{Connection, globals::registry_queue_init};
use std::os::fd::AsFd;
use std::process::{Command, ExitCode, Stdio};

const HELP: &str = "\
nacre            lance le notch (l'extension GNOME s'en charge)
nacre toggle     ouvre ou ferme le notch, à associer à un raccourci clavier
nacre check      vérifie la configuration
nacre --version";

fn main() -> ExitCode {
    let arg = std::env::args().nth(1);
    let result = match arg.as_deref() {
        None => run(),
        Some("toggle") => api::toggle().context("Nacre ne répond pas"),
        Some("check") => check(),
        Some("--version" | "-V") => {
            println!("nacre {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some(other) => Err(anyhow::anyhow!("commande inconnue : {other}\n{HELP}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nacre : {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Result<()> {
    let path = Config::path();
    if path.exists() {
        Config::load(&path)?;
        println!("{} est valide", path.display());
    } else {
        println!("{} n'existe pas : valeurs par défaut", path.display());
    }
    Ok(())
}

fn run() -> Result<()> {
    let path = Config::path();
    let cfg = Config::load(&path).unwrap_or_else(|e| {
        eprintln!("nacre : valeurs par défaut utilisées : {e:#}");
        Config::default()
    });

    let conn = Connection::connect_to_env().context("connexion à Wayland")?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();
    let mut events: EventLoop<'static, App> = EventLoop::try_new()?;
    let handle = events.handle();

    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let watcher = watch::Watcher::new(&path).context("surveillance de la configuration")?;
    let surface = wayland::Surface::new(&globals, qh, cfg.notch.width)?;
    let (tx, rx) = channel::channel();
    let shared = services::Shared::new(cfg.clone());

    WaylandSource::new(conn, queue).insert(handle.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
    handle
        .insert_source(rx, |e, _, app| {
            if let channel::Event::Msg(e) = e {
                app.handle(e);
            }
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    handle
        .insert_source(Generic::new(watcher.fd(), Interest::READ, Mode::Level), |_, _, app: &mut App| {
            let changed = app.watcher.read();
            if changed.config {
                app.handle(Event::ConfigFile);
            }
            if changed.tekboard {
                app.handle(Event::TekboardFile);
            }
            Ok(PostAction::Continue)
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    minute_clock(&handle)?;
    services::start(tx.clone(), shared.clone());

    let mut app = App::new(cfg, path, surface, handle, tx, shared, watcher);
    while app.exit.is_none() {
        events.dispatch(None, &mut app)?;
        app.settle();
    }
    app.exit.unwrap_or(Ok(())).map_err(|e| anyhow::anyhow!(e))
}

/// Un réveil par minute, à la seconde zéro. Sur l'horloge réelle : la sortie de veille et
/// un changement d'heure sont vus aussitôt, sans jamais sonder.
fn minute_clock(handle: &LoopHandle<'static, App>) -> Result<()> {
    let fd = timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::CLOEXEC | TimerfdFlags::NONBLOCK)?;
    arm(&fd)?;
    handle
        .insert_source(Generic::new(fd, Interest::READ, Mode::Level), |_, fd, app: &mut App| {
            // ECANCELED : l'horloge a été réglée. Dans tous les cas, on réarme.
            let mut buf = [0u8; 8];
            let _ = rustix::io::read(fd.as_fd(), &mut buf);
            arm(fd.as_fd())?;
            app.handle(Event::Minute);
            Ok(PostAction::Continue)
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

fn arm(fd: impl AsFd) -> rustix::io::Result<()> {
    let next = (chrono::Utc::now().timestamp() / 60 + 1) * 60;
    let zero = Timespec { tv_sec: 0, tv_nsec: 0 };
    let at = Itimerspec { it_interval: zero, it_value: Timespec { tv_sec: next, tv_nsec: 0 } };
    timerfd_settime(fd, TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET, &at).map(|_| ())
}

/// Lance un programme qui survit à Nacre, sans laisser de processus zombie.
pub fn spawn_detached(program: &str, args: &[&str]) {
    match Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || child.wait());
        }
        Err(e) => eprintln!("nacre : {program} introuvable : {e}"),
    }
}

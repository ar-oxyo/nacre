//! Surveillance de deux fichiers par inotify : la configuration et la base de TekBoard.

use rustix::fs::inotify;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct Fd(Arc<OwnedFd>);

impl AsFd for Fd {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

pub struct Watcher {
    fd: Fd,
    config: (i32, String),
    tekboard: Option<(i32, PathBuf)>,
}

#[derive(Default)]
pub struct Changed {
    pub config: bool,
    pub tekboard: bool,
}

impl Watcher {
    pub fn new(config: &Path) -> rustix::io::Result<Self> {
        let fd = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
        // Le dossier, pas le fichier : les éditeurs le remplacent au lieu de l'écrire.
        let dir = config.parent().unwrap_or(Path::new("/"));
        let wd = inotify::add_watch(&fd, dir, inotify::WatchFlags::CLOSE_WRITE | inotify::WatchFlags::MOVED_TO)?;
        let name = config.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Self { fd: Fd(Arc::new(fd)), config: (wd, name), tekboard: None })
    }

    pub fn fd(&self) -> Fd {
        self.fd.clone()
    }

    /// Suit la base et son journal WAL, où arrivent les écritures.
    pub fn tekboard(&mut self, db: &Path) {
        let Some(dir) = db.parent() else { return };
        if self.tekboard.as_ref().is_some_and(|(_, d)| d == dir) {
            return;
        }
        if let Some((wd, _)) = self.tekboard.take() {
            let _ = inotify::remove_watch(&*self.fd.0, wd);
        }
        if let Ok(wd) = inotify::add_watch(&*self.fd.0, dir, inotify::WatchFlags::MODIFY | inotify::WatchFlags::MOVED_TO) {
            self.tekboard = Some((wd, dir.to_path_buf()));
        }
    }

    /// Après un changement, la base n'est plus suivie jusqu'au prochain appel à `tekboard` :
    /// une synchronisation qui écrit cent pages ne réveille Nacre qu'une fois.
    pub fn read(&mut self) -> Changed {
        let mut changed = Changed::default();
        let mut buf = [MaybeUninit::uninit(); 4096];
        let mut reader = inotify::Reader::new(&*self.fd.0, &mut buf);
        while let Ok(e) = reader.next() {
            let name = e.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            if e.wd() == self.config.0 && name == self.config.1 {
                changed.config = true;
            }
            // `-shm` bouge à chaque lecture, la nôtre comprise.
            if self.tekboard.as_ref().is_some_and(|(wd, _)| *wd == e.wd()) && (name.ends_with(".db") || name.ends_with(".db-wal")) {
                changed.tekboard = true;
            }
        }
        if changed.tekboard
            && let Some((wd, _)) = self.tekboard.take()
        {
            let _ = inotify::remove_watch(&*self.fd.0, wd);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_the_config_and_the_wal_but_not_shm() {
        let dir = tempfile::tempdir().unwrap();
        let (conf, data) = (dir.path().join("c"), dir.path().join("d"));
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let mut w = Watcher::new(&conf.join("config.toml")).unwrap();
        w.tekboard(&data.join("tekboard.db"));

        std::fs::write(conf.join("autre"), "x").unwrap();
        std::fs::write(data.join("tekboard.db-shm"), "x").unwrap();
        let c = w.read();
        assert!(!c.config && !c.tekboard);

        std::fs::write(conf.join("config.toml"), "x").unwrap();
        std::fs::write(data.join("tekboard.db-wal"), "x").unwrap();
        let c = w.read();
        assert!(c.config && c.tekboard);

        // Une seule alerte, jusqu'à la relecture.
        std::fs::write(data.join("tekboard.db-wal"), "y").unwrap();
        assert!(!w.read().tekboard);
        w.tekboard(&data.join("tekboard.db"));
        std::fs::write(data.join("tekboard.db-wal"), "z").unwrap();
        assert!(w.read().tekboard);
    }
}

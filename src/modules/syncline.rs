//! Syncline n'expose ni D-Bus ni socket. Ce qui existe vraiment : une instance unique (la
//! relancer ouvre son hub) et le fait qu'elle suive le lecteur par MPRIS, comme Nacre. Les
//! contrôles de lecture agissent donc sur elle sans intermédiaire.

use crate::state::{Action, Card, Row};
use crate::ui::icons::Icon;

pub const DESKTOP_ID: &str = "syncline.desktop";

/// Syncline tourne-t-elle ? Lu dans `/proc` à l'ouverture du notch seulement.
pub fn running() -> bool {
    let Ok(dir) = std::fs::read_dir("/proc") else { return false };
    dir.flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
        .any(|e| std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim().eq_ignore_ascii_case("syncline")))
}

/// Une ligne, seulement quand une musique est là : sans elle, Syncline n'a rien à montrer.
pub fn card(running: bool, has_track: bool) -> Card {
    let rows = if has_track {
        vec![Row {
            icon: Icon::Lyrics,
            title: "Paroles".into(),
            detail: if running { "Syncline".into() } else { "Ouvrir Syncline".into() },
            progress: None,
            action: Some(Action::Launch(DESKTOP_ID.into())),
        }]
    } else {
        Vec::new()
    };
    Card { rows, expires: None }
}

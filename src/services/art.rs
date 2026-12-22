//! Pochettes : fichier local, ou `https` si la configuration l'autorise. Le téléchargement
//! passe par `curl`, lancé au besoin : une pile TLS résidente coûterait plusieurs Mo pour
//! une image toutes les trois minutes.

use crate::config::xdg;
use crate::state::Image;
use crate::ui::paint::decode;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Assez pour 48 points à 200 %.
const SIZE: u32 = 96;
const MAX_BYTES: u64 = 8 << 20;
const KEEP: usize = 40;

pub fn load(url: &str, remote: bool) -> Option<Image> {
    let file = if let Some(path) = url.strip_prefix("file://") {
        PathBuf::from(percent_decode(path)?)
    } else if remote && url.starts_with("https://") {
        download(url)?
    } else {
        return None;
    };
    let meta = std::fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    decode(&std::fs::read(&file).ok()?, SIZE)
}

fn download(url: &str) -> Option<PathBuf> {
    let dir = xdg("XDG_CACHE_HOME", ".cache").join("nacre/art");
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let file = dir.join(format!("{:016x}", h.finish()));
    if file.exists() {
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let part = file.with_extension("part");
    // Redirections limitées à https ; l'adresse suit `--url`, jamais lue comme une option.
    let ok = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "3", "--max-time", "10"])
        .args(["--max-filesize", &MAX_BYTES.to_string(), "-o"])
        .arg(&part)
        .args(["--url", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        let _ = std::fs::remove_file(&part);
        return None;
    }
    std::fs::rename(&part, &file).ok()?;
    prune(&dir);
    Some(file)
}

/// Garde les pochettes les plus récentes.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort();
    for (_, old) in files.iter().take(files.len().saturating_sub(KEEP)) {
        let _ = std::fs::remove_file(old);
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_decoded() {
        assert_eq!(percent_decode("/a%20b/%C3%A9.png").as_deref(), Some("/a b/é.png"));
        assert_eq!(percent_decode("/a%2"), None);
    }

    #[test]
    fn only_local_files_and_allowed_https_are_read() {
        assert!(load("http://example.invalid/a.png", true).is_none());
        assert!(load("https://example.invalid/a.png", false).is_none());
        assert!(load("file:///dev/zero", true).is_none());
    }
}

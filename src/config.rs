//! Configuration TOML. Tout a une valeur par défaut ; un fichier invalide est signalé et
//! l'ancienne configuration reste en place.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Écrit au premier lancement : le même texte que la documentation.
pub const DEFAULT_TOML: &str = include_str!("../examples/config.toml");

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub notch: Notch,
    pub theme: Theme,
    pub animation: Animation,
    pub behavior: Behavior,
    pub notifications: Notifications,
    pub media: Media,
    pub agenda: Agenda,
    pub battery: Battery,
    pub apps: Apps,
    pub modules: Modules,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notch {
    /// Hauteur au repos ; 0 = celle de la barre GNOME.
    pub height: u32,
    /// Largeur déployée.
    pub width: u32,
    pub position: Position,
    /// Décalage horizontal, en pixels logiques.
    pub offset: i32,
    /// Masque l'horloge de GNOME, dont Nacre prend la place.
    pub hide_clock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Left,
    Center,
    Right,
}

impl Position {
    pub fn as_str(self) -> &'static str {
        match self {
            Position::Left => "left",
            Position::Center => "center",
            Position::Right => "right",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub name: ThemeName,
    /// Police ; vide = Ubuntu Sans, sinon ce que fontconfig propose.
    pub font: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeName {
    /// Noir profond, ivoire, accent perle.
    Nacre,
    /// Noir et gris neutres.
    Encre,
    /// Clair.
    Craie,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Animation {
    pub enabled: bool,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Behavior {
    pub hover: Hover,
    pub hover_delay_ms: u64,
    pub close_delay_ms: u64,
    pub click: Click,
    pub middle_click: Click,
    pub scroll: Scroll,
    /// Durée d'une information ponctuelle.
    pub peek_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hover {
    Open,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Click {
    Open,
    PlayPause,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scroll {
    Volume,
    None,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notifications {
    pub enabled: bool,
    /// Remplace la bannière GNOME. Les notifications critiques restent à GNOME.
    pub replace_banners: bool,
    /// Applications ignorées par Nacre (nom affiché), laissées à GNOME.
    pub ignore: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Media {
    pub enabled: bool,
    /// Annonce le nouveau morceau.
    pub announce: bool,
    /// Télécharge les pochettes `https` données par le lecteur.
    pub remote_art: bool,
    /// Lecteurs ignorés (fin du nom MPRIS, `firefox` par exemple).
    pub ignore: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Agenda {
    pub enabled: bool,
    /// Rappel dans le notch rétracté, en minutes avant le début ; 0 = jamais.
    pub remind_min: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Battery {
    pub enabled: bool,
    /// Seuil sous lequel la batterie s'affiche.
    pub low: u8,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Apps {
    pub enabled: bool,
    /// Identifiants `.desktop` ; vide = favoris du dock GNOME.
    pub list: Vec<String>,
    pub max: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Modules {
    pub tekboard: Tekboard,
    pub syncline: Syncline,
    pub external: BTreeMap<String, External>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tekboard {
    pub enabled: bool,
    /// Base de TekBoard ; vide = emplacement standard. Toujours en lecture seule.
    pub database: String,
    pub course: bool,
    pub deadline: bool,
    pub logtime: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Syncline {
    pub enabled: bool,
}

/// Module tiers : rien n'est accepté d'un module absent d'ici.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct External {
    pub enabled: bool,
    /// Peut afficher une information ponctuelle.
    pub notify: bool,
    /// Application ouverte au clic (`.desktop`). Choisie ici, jamais par le module.
    pub app: String,
}

impl Default for Notch {
    fn default() -> Self {
        Self { height: 0, width: 372, position: Position::Center, offset: 0, hide_clock: true }
    }
}
impl Default for Theme {
    fn default() -> Self {
        Self { name: ThemeName::Nacre, font: String::new() }
    }
}
impl Default for Animation {
    fn default() -> Self {
        Self { enabled: true, duration_ms: 240 }
    }
}
impl Default for Behavior {
    fn default() -> Self {
        Self {
            hover: Hover::Open,
            hover_delay_ms: 160,
            close_delay_ms: 280,
            click: Click::Open,
            middle_click: Click::PlayPause,
            scroll: Scroll::Volume,
            peek_ms: 2600,
        }
    }
}
impl Default for Notifications {
    fn default() -> Self {
        Self { enabled: true, replace_banners: true, ignore: Vec::new() }
    }
}
impl Default for Media {
    fn default() -> Self {
        Self { enabled: true, announce: true, remote_art: true, ignore: Vec::new() }
    }
}
impl Default for Agenda {
    fn default() -> Self {
        Self { enabled: true, remind_min: 15 }
    }
}
impl Default for Battery {
    fn default() -> Self {
        Self { enabled: true, low: 20 }
    }
}
impl Default for Apps {
    fn default() -> Self {
        Self { enabled: true, list: Vec::new(), max: 7 }
    }
}
impl Default for Tekboard {
    fn default() -> Self {
        Self { enabled: true, database: String::new(), course: true, deadline: true, logtime: true }
    }
}
impl Default for Syncline {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut c: Config = toml::from_str(text)?;
        c.clamp();
        Ok(c)
    }

    /// Ramène les valeurs extrêmes dans des bornes où l'interface reste utilisable.
    fn clamp(&mut self) {
        if self.notch.height != 0 {
            self.notch.height = self.notch.height.clamp(24, 48);
        }
        self.notch.width = self.notch.width.clamp(320, 560);
        self.notch.offset = self.notch.offset.clamp(-4000, 4000);
        self.animation.duration_ms = self.animation.duration_ms.clamp(80, 800);
        self.behavior.hover_delay_ms = self.behavior.hover_delay_ms.min(2000);
        self.behavior.close_delay_ms = self.behavior.close_delay_ms.min(5000);
        self.behavior.peek_ms = self.behavior.peek_ms.clamp(800, 15000);
        self.battery.low = self.battery.low.min(50);
        self.agenda.remind_min = self.agenda.remind_min.min(120);
        self.apps.max = self.apps.max.min(9);
        self.apps.list.truncate(9);
    }

    pub fn path() -> PathBuf {
        xdg("XDG_CONFIG_HOME", ".config").join("nacre/config.toml")
    }

    /// Lit la configuration, en écrivant le fichier commenté s'il n'existe pas.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).with_context(|| format!("{} est invalide", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(path, DEFAULT_TOML)?;
                Ok(Self::default())
            }
            Err(e) => Err(e).with_context(|| format!("lecture de {}", path.display())),
        }
    }
}

/// Dossier XDG, avec son repli sous `$HOME`.
pub fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_the_defaults() {
        assert_eq!(Config::parse(DEFAULT_TOML).unwrap(), Config::default());
    }

    #[test]
    fn an_empty_file_is_valid() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn typos_and_bad_values_are_refused() {
        assert!(Config::parse("[notch]\nwidht = 300").is_err());
        assert!(Config::parse("[notch]\nposition = \"middle\"").is_err());
        assert!(Config::parse("[behavior]\nhover = 3").is_err());
    }

    #[test]
    fn extremes_are_clamped() {
        let c = Config::parse("[notch]\nwidth = 9000\nheight = 2\n[animation]\nduration_ms = 0").unwrap();
        assert_eq!((c.notch.width, c.notch.height, c.animation.duration_ms), (560, 24, 80));
    }

    #[test]
    fn external_modules_are_off_unless_said_otherwise() {
        let c = Config::parse("[modules.external.meteo]\nnotify = true").unwrap();
        assert!(!c.modules.external["meteo"].enabled);
    }
}

//! Ce que montre chaque visage du notch. Une vue est peinte une fois dans son calque ;
//! l'animation ne fait ensuite que déplacer la coque et fondre les calques.

use super::icons::Icon;
use super::paint::{Assets, MEDIUM, Painter, REGULAR, SEMIBOLD};
use super::theme::Theme;
use crate::config::Config;
use crate::state::{Action, Battery, Event, Face, Level, Peek, Row, State};
use crate::when;
use chrono::{DateTime, Local};
use std::time::Instant;
use tiny_skia::Pixmap;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: Action,
}

impl Hit {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

pub struct Layer {
    pub pixmap: Pixmap,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub hits: Vec<Hit>,
    /// Deux calques de même clé se remplacent sans fondu (le volume qui monte, l'heure qui change).
    pub key: u8,
}

impl Layer {
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.hits.iter().position(|h| h.contains(x, y))
    }
}

pub struct Scene<'a> {
    pub state: &'a State,
    pub cfg: &'a Config,
    pub theme: Theme,
    pub scale: f32,
    /// Hauteur au repos.
    pub bar: f32,
    pub hover: Option<usize>,
    /// Cible enfoncée : elle rétrécit un peu sous le doigt.
    pub pressed: Option<usize>,
    pub now: DateTime<Local>,
    pub instant: Instant,
}

/// Hauteur maximale déployée : fixe la taille de la surface.
pub const MAX_HEIGHT: f32 = 420.0;
pub const EAR: f32 = 7.0;
const PAD: f32 = 16.0;
const REST_RADIUS: f32 = 12.0;
const OPEN_RADIUS: f32 = 22.0;

pub fn build(assets: &mut Assets, s: &Scene) -> Layer {
    match (s.state.face(), &s.state.peek) {
        (Face::Open, _) => open(assets, s),
        (Face::Peek, Some((peek, _))) => peek_view(assets, s, peek),
        _ => rest(assets, s),
    }
}

/// Peint `f` deux fois : la première mesure, la seconde dessine à la bonne largeur.
fn fitted(assets: &mut Assets, s: &Scene, key: u8, min: f32, max: f32, f: impl Fn(&mut Painter, f32) -> f32) -> Layer {
    let w = {
        let mut p = Painter::new(assets, 1.0, 1.0, s.scale);
        f(&mut p, max).clamp(min, max).ceil()
    };
    let mut p = Painter::new(assets, w, s.bar, s.scale);
    f(&mut p, w);
    Layer { pixmap: p.pixmap, w, h: s.bar, radius: REST_RADIUS.min(s.bar / 2.0), hits: Vec::new(), key }
}

fn rest(assets: &mut Assets, s: &Scene) -> Layer {
    let t = s.theme;
    let cy = s.bar / 2.0;
    let playing = s.cfg.media.enabled && s.state.track.as_ref().is_some_and(|t| t.playing);
    let reminder: Option<&Event> = s.state.reminder(s.cfg, s.now);
    let low = s.state.battery.filter(|b| s.cfg.battery.enabled && !b.plugged && b.percent <= s.cfg.battery.low);
    fitted(assets, s, 0, 76.0, 300.0, |p, w| {
        if !playing && reminder.is_none() && low.is_none() {
            // L'heure seule est plus étroite que le minimum : centrée, et non calée à gauche.
            let time = p.line(&s.now.format("%H:%M").to_string(), 13.0, SEMIBOLD, 80.0);
            let wide = p.width(&time);
            p.put(&time, (w - wide) / 2.0, cy, t.text);
            return wide + 2.0 * PAD;
        }
        let mut x = PAD;
        if playing {
            x = 8.0;
            match &s.state.art {
                Some(art) => p.image(art, x, cy - 9.0, 18.0, 5.0),
                None => p.icon(Icon::Note, x + 2.0, cy, 14.0, t.muted),
            }
            x += 18.0 + 9.0;
        }
        x += p.text(&s.now.format("%H:%M").to_string(), x, cy, 13.0, SEMIBOLD, 80.0, t.text);
        if let Some(e) = reminder {
            x += 10.0;
            x += p.text(&e.title, x, cy, 12.5, REGULAR, 130.0, t.muted) + 6.0;
            x += p.text(&when::start(s.now, e.start, e.end), x, cy, 12.5, MEDIUM, 80.0, t.text);
        }
        if let Some(b) = low {
            x += 10.0;
            x += p.text(&format!("{} %", b.percent), x, cy, 12.5, MEDIUM, 60.0, t.warn);
        }
        x + if playing { 13.0 } else { PAD }
    })
}

fn peek_view(assets: &mut Assets, s: &Scene, peek: &Peek) -> Layer {
    let t = s.theme;
    let cy = s.bar / 2.0;
    match peek {
        Peek::Track => {
            let (title, artist) = s.state.track.as_ref().map(|t| (t.title.as_str(), t.artist.as_str())).unwrap_or_default();
            fitted(assets, s, 1, 120.0, 340.0, |p, _| {
                match &s.state.art {
                    Some(art) => p.image(art, 8.0, cy - 10.0, 20.0, 5.0),
                    None => p.icon(Icon::Note, 11.0, cy, 14.0, t.muted),
                }
                let mut x = 38.0;
                x += p.text(title, x, cy, 13.0, SEMIBOLD, 180.0, t.text);
                if !artist.is_empty() {
                    x += 8.0;
                    x += p.text(artist, x, cy, 12.5, REGULAR, 340.0 - PAD - x, t.muted);
                }
                x + PAD
            })
        }
        Peek::Level { kind, value } => {
            // Largeur fixe : la jauge ne doit pas bouger pendant qu'on règle.
            let w = 232.0;
            let mut p = Painter::new(assets, w, s.bar, s.scale);
            let muted = *kind == Level::Muted;
            p.icon(level_icon(*kind), 14.0, cy, 16.0, if muted { t.muted } else { t.text });
            p.gauge(42.0, cy, 136.0, 4.0, if muted { 0.0 } else { *value }, t.faint, t.pearl);
            let label = if muted { "Muet".into() } else { format!("{}", (value * 100.0).round()) };
            p.text_right(&label, w - PAD, cy, 12.5, MEDIUM, 40.0, if muted { t.muted } else { t.text });
            Layer { pixmap: p.pixmap, w, h: s.bar, radius: REST_RADIUS.min(cy), hits: Vec::new(), key: 2 }
        }
        Peek::Power => {
            let b = s.state.battery.unwrap_or(Battery { percent: 0, charging: false, plugged: false });
            let (icon, label, color) = match b {
                Battery { charging: true, .. } => (Icon::Bolt, "En charge", t.text),
                Battery { plugged: true, .. } => (Icon::Bolt, "Sur secteur", t.text),
                Battery { percent, .. } if percent <= s.cfg.battery.low => (Icon::Battery, "Batterie faible", t.warn),
                _ => (Icon::Battery, "Sur batterie", t.text),
            };
            fitted(assets, s, 3, 120.0, 300.0, |p, _| {
                p.icon(icon, 13.0, cy, 16.0, color);
                let mut x = 37.0;
                x += p.text(label, x, cy, 13.0, MEDIUM, 160.0, t.text) + 14.0;
                x += p.text(&format!("{} %", b.percent), x, cy, 12.5, MEDIUM, 60.0, if color == t.warn { t.warn } else { t.muted });
                x + PAD
            })
        }
        Peek::Notification { app, title, body, action, .. } => {
            let w = 348.0;
            let h = if body.is_empty() { 44.0 } else { 60.0 };
            let mut p = Painter::new(assets, w, h, s.scale);
            let first = if body.is_empty() { h / 2.0 } else { 21.0 };
            p.icon(Icon::Bell, PAD, first, 15.0, t.muted);
            let right = p.text_right(app, w - PAD, first, 11.5, REGULAR, 90.0, t.muted);
            p.text(title, 42.0, first, 13.0, SEMIBOLD, w - PAD - right - 12.0 - 42.0, t.text);
            if !body.is_empty() {
                p.text(body, 42.0, 41.0, 12.5, REGULAR, w - PAD - 42.0, t.muted);
            }
            let hits = vec![Hit { x: 0.0, y: 0.0, w, h, action: action.clone() }];
            Layer { pixmap: p.pixmap, w, h, radius: 18.0, hits, key: 4 }
        }
    }
}

fn level_icon(kind: Level) -> Icon {
    match kind {
        Level::Volume => Icon::Volume,
        Level::Muted => Icon::Muted,
        Level::Brightness => Icon::Sun,
        Level::Keyboard => Icon::Keyboard,
        Level::Microphone => Icon::Microphone,
    }
}

const ROW: f32 = 32.0;
const MEDIA: f32 = 92.0;
const APPS: f32 = 48.0;

fn open(assets: &mut Assets, s: &Scene) -> Layer {
    let t = s.theme;
    let w = s.cfg.notch.width as f32;
    let track = s.state.track.as_ref().filter(|_| s.cfg.media.enabled);
    let apps: &[_] = if s.cfg.apps.enabled { &s.state.apps } else { &[] };
    let rows = rows(s);
    let header = s.bar.max(36.0) + 4.0;
    let foot = if apps.is_empty() { 10.0 } else { 6.0 };
    let base = header + if track.is_some() { MEDIA } else { 0.0 } + if apps.is_empty() { 0.0 } else { APPS };
    // Jamais plus haut que la surface : les dernières lignes cèdent la place.
    let room = ((MAX_HEIGHT - 8.0 - base - foot) / ROW).max(0.0) as usize;
    let rows = &rows[..rows.len().min(room)];
    let h = base + rows.len() as f32 * ROW + foot;

    let mut p = Painter::new(assets, w, h, s.scale);
    let mut hits: Vec<Hit> = Vec::new();
    let hovered = |hits: &Vec<Hit>| s.hover == Some(hits.len());
    let shrink = |hits: &Vec<Hit>| if hovered(hits) && s.pressed == s.hover { 0.9 } else { 1.0 };

    // En-tête : l'heure reste, la date la complète.
    let cy = header / 2.0;
    let hot = hovered(&hits);
    let time = p.text(&s.now.format("%H:%M").to_string(), PAD, cy, 13.0, SEMIBOLD, 80.0, t.text);
    let date = p.text(&when::long_day(s.now), PAD + time + 8.0, cy, 12.5, REGULAR, 200.0, if hot { t.text } else { t.muted });
    hits.push(Hit { x: 0.0, y: 0.0, w: PAD + time + date + 16.0, h: header, action: Action::Calendar });
    if let Some((Peek::Level { kind, value }, _)) = &s.state.peek {
        let muted = *kind == Level::Muted;
        p.gauge(w - PAD - 84.0, cy, 84.0, 4.0, if muted { 0.0 } else { *value }, t.faint, t.pearl);
        p.icon(level_icon(*kind), w - PAD - 84.0 - 24.0, cy, 15.0, t.text);
    } else if s.state.battery_matters(s.cfg)
        && let Some(b) = s.state.battery
    {
        let color = if b.plugged { t.muted } else { t.warn };
        let tw = p.text_right(&format!("{} %", b.percent), w - PAD, cy, 12.5, MEDIUM, 60.0, color);
        p.icon(if b.charging { Icon::Bolt } else { Icon::Battery }, w - PAD - tw - 19.0, cy, 14.0, color);
    }

    let mut y = header;
    if let Some(track) = track {
        let art = 48.0;
        match &s.state.art {
            Some(img) => p.image(img, PAD, y, art, 10.0),
            None => {
                p.rect(PAD, y, art, art, 10.0, t.faint);
                p.icon(Icon::Note, PAD + 15.0, y + art / 2.0, 18.0, t.muted);
            }
        }
        let controls = 3.0 * 34.0;
        let left = PAD + art + 12.0;
        let max = w - PAD - controls - 6.0 - left;
        if track.artist.is_empty() {
            p.text(&track.title, left, y + art / 2.0, 14.0, SEMIBOLD, max, t.text);
        } else {
            p.text(&track.title, left, y + 15.0, 14.0, SEMIBOLD, max, t.text);
            p.text(&track.artist, left, y + 34.0, 12.5, REGULAR, max, t.muted);
        }
        let buttons =
            [(Icon::Previous, Action::Previous, track.can_previous), (if track.playing { Icon::Pause } else { Icon::Play }, Action::PlayPause, true), (Icon::Next, Action::Next, track.can_next)];
        for (i, (icon, action, enabled)) in buttons.into_iter().enumerate() {
            let bx = w - PAD + 6.0 - controls + i as f32 * 34.0;
            let size = if enabled { 16.0 * shrink(&hits) } else { 16.0 };
            if enabled {
                if hovered(&hits) {
                    let d = 34.0 * shrink(&hits);
                    p.rect(bx + 17.0 - d / 2.0, y + 24.0 - d / 2.0, d, d, d / 2.0, t.faint);
                }
                hits.push(Hit { x: bx, y: y + 7.0, w: 34.0, h: 34.0, action });
            }
            p.icon(icon, bx + 17.0 - size / 2.0, y + art / 2.0, size, if enabled { t.text } else { t.faint });
        }
        if track.length > 0 {
            let position = track.position_at(s.instant);
            let line = y + art + 20.0;
            let wide = 40.0;
            p.text(&when::clock(position), PAD, line, 11.0, REGULAR, wide, t.muted);
            p.text_right(&when::clock(track.length), w - PAD, line, 11.0, REGULAR, wide, t.muted);
            let (gx, gw) = (PAD + wide, w - 2.0 * (PAD + wide));
            let thick = if track.can_seek && hovered(&hits) { 5.0 } else { 3.0 };
            p.gauge(gx, line, gw, thick, position as f32 / track.length as f32, t.faint, t.pearl);
            if track.can_seek {
                // Zone plus haute que le trait : 3 pixels ne se visent pas.
                hits.push(Hit { x: gx, y: line - 9.0, w: gw, h: 18.0, action: Action::Seek(0.0) });
            }
        }
        y += MEDIA;
    }

    for row in rows {
        let cy = y + ROW / 2.0;
        if let Some(action) = &row.action {
            if hovered(&hits) {
                p.rect(8.0, y + 1.0, w - 16.0, ROW - 2.0, 9.0, t.faint);
            }
            hits.push(Hit { x: 8.0, y, w: w - 16.0, h: ROW, action: action.clone() });
        }
        p.icon(row.icon, PAD, cy, 15.0, t.muted);
        let mut right = w - PAD;
        right -= p.text_right(&row.detail, right, cy, 12.5, REGULAR, 130.0, t.muted) + 12.0;
        let left = PAD + 26.0;
        let title = p.text(&row.title, left, cy, 13.0, MEDIUM, right - left, t.text);
        if let Some(v) = row.progress {
            let gx = left + title + 14.0;
            if right - gx > 24.0 {
                p.gauge(gx, cy, right - gx, 3.0, v, t.faint, t.pearl);
            }
        }
        y += ROW;
    }

    if !apps.is_empty() {
        let step = 42.0;
        let count = apps.len().min(s.cfg.apps.max).min(((w - 2.0 * PAD) / step) as usize);
        let mut x = (w - count as f32 * step) / 2.0;
        for app in &apps[..count] {
            let hot = hovered(&hits);
            let size = 26.0 * shrink(&hits);
            if !p.app_icon(&app.icon, x + (step - size) / 2.0, y + (APPS - size) / 2.0, size, hot) {
                let initial: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect();
                p.text(&initial, x + step / 2.0 - 5.0, y + APPS / 2.0, 15.0, SEMIBOLD, step, if hot { t.text } else { t.muted });
            }
            hits.push(Hit { x, y, w: step, h: APPS, action: Action::Launch(app.id.clone()) });
            x += step;
        }
    }
    Layer { pixmap: p.pixmap, w, h, radius: OPEN_RADIUS, hits, key: 5 }
}

/// Agenda d'abord, puis les modules : ceux de l'utilisateur avant ceux des tiers.
fn rows(s: &Scene) -> Vec<Row> {
    let mut out = Vec::new();
    if s.cfg.agenda.enabled
        && let Some(e) = s.state.next_event(s.now)
    {
        out.push(Row { icon: Icon::Calendar, title: e.title.clone(), detail: when::start(s.now, e.start, e.end), progress: None, action: Some(Action::Calendar) });
    }
    for id in ["tekboard", "syncline"] {
        out.extend(s.state.cards.get(id).into_iter().flat_map(|c| c.rows.clone()));
    }
    for card in s.state.cards.iter().filter(|(id, _)| !matches!(id.as_str(), "tekboard" | "syncline")).map(|(_, c)| c) {
        out.extend(card.rows.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ThemeName;
    use chrono::TimeZone;

    #[test]
    fn a_lone_clock_is_centred() {
        let (state, cfg) = (State::default(), Config::default());
        let mut assets = Assets::new("sans");
        for scale in [1.0, 1.25, 2.0] {
            let now = Local.with_ymd_and_hms(2026, 1, 5, 20, 8, 0).unwrap();
            let scene = Scene { state: &state, cfg: &cfg, theme: Theme::get(ThemeName::Nacre), scale, bar: 32.0, hover: None, pressed: None, now, instant: Instant::now() };
            let layer = build(&mut assets, &scene);
            let w = layer.pixmap.width() as usize;
            let inked: Vec<usize> = layer.pixmap.pixels().iter().enumerate().filter(|(_, p)| p.alpha() > 0).map(|(i, _)| i % w).collect();
            // Sans aucune police installée, rien n'est peint : rien à vérifier.
            let (Some(left), Some(right)) = (inked.iter().min(), inked.iter().max()) else { return };
            assert!(left.abs_diff(w - 1 - right) <= 2, "échelle {scale} : {left} à gauche, {} à droite", w - 1 - right);
        }
    }
}

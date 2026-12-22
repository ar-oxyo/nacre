//! Validation de ce que publient les modules tiers. Rien n'est affiché avant d'être passé ici.

use crate::config::{Config, External};
use crate::state::{Action, Card, Row};
use crate::ui::icons::Icon;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const MAX_BYTES: usize = 8 * 1024;
const MAX_ROWS: usize = 3;
const MAX_TITLE: usize = 80;
const MAX_DETAIL: usize = 32;
const DEFAULT_TTL: u64 = 3600;
const MAX_TTL: u64 = 24 * 3600;
/// Rafale permise, puis une publication toutes les 250 ms.
const BURST: f32 = 5.0;
const PER_SECOND: f32 = 4.0;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    rows: Vec<PayloadRow>,
    ttl: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PayloadRow {
    title: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    icon: String,
    progress: Option<f32>,
    action: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Denied(String),
    Invalid(String),
    TooFast,
}

#[derive(Default)]
pub struct Limiter(HashMap<String, (f32, Instant)>);

impl Limiter {
    /// Seau à jetons. N'est appelé que pour un module déclaré : la table reste bornée.
    fn allow(&mut self, module: &str, now: Instant) -> bool {
        let (tokens, last) = self.0.entry(module.to_string()).or_insert((BURST, now));
        *tokens = (*tokens + now.saturating_duration_since(*last).as_secs_f32() * PER_SECOND).min(BURST);
        *last = now;
        if *tokens < 1.0 {
            return false;
        }
        *tokens -= 1.0;
        true
    }
}

/// Le module est-il déclaré et actif ?
pub fn allowed<'a>(cfg: &'a Config, module: &str) -> Result<&'a External, Refusal> {
    match cfg.modules.external.get(module) {
        Some(m) if m.enabled => Ok(m),
        Some(_) => Err(Refusal::Denied("module désactivé dans config.toml".into())),
        None => Err(Refusal::Denied("module absent de config.toml".into())),
    }
}

pub fn publish(cfg: &Config, limiter: &mut Limiter, module: &str, json: &str, now: Instant) -> Result<Card, Refusal> {
    allowed(cfg, module)?;
    if !limiter.allow(module, now) {
        return Err(Refusal::TooFast);
    }
    let invalid = |m: String| Refusal::Invalid(m);
    if json.len() > MAX_BYTES {
        return Err(invalid(format!("plus de {MAX_BYTES} octets")));
    }
    let p: Payload = serde_json::from_str(json).map_err(|e| invalid(e.to_string()))?;
    if p.rows.is_empty() || p.rows.len() > MAX_ROWS {
        return Err(invalid(format!("1 à {MAX_ROWS} lignes attendues")));
    }
    let ttl = p.ttl.unwrap_or(DEFAULT_TTL);
    if !(1..=MAX_TTL).contains(&ttl) {
        return Err(invalid(format!("ttl entre 1 et {MAX_TTL} secondes")));
    }
    let mut rows = Vec::new();
    for r in p.rows {
        let title = clean(&r.title, MAX_TITLE);
        if title.is_empty() {
            return Err(invalid("titre vide".into()));
        }
        let icon = if r.icon.is_empty() {
            Icon::Dot
        } else {
            Icon::by_name(&r.icon).ok_or_else(|| invalid(format!("icône inconnue : {}", clean(&r.icon, 20))))?
        };
        if r.progress.is_some_and(|p| !(0.0..=1.0).contains(&p)) {
            return Err(invalid("progress entre 0 et 1".into()));
        }
        if r.action.as_ref().is_some_and(|a| a.is_empty() || a.len() > 40 || !a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) {
            return Err(invalid("action : 1 à 40 caractères parmi a-z, 0-9, - et _".into()));
        }
        rows.push(Row {
            icon,
            title,
            detail: clean(&r.detail, MAX_DETAIL),
            progress: r.progress,
            action: r.action.map(|action| Action::Module { module: module.into(), action }),
        });
    }
    Ok(Card { rows, expires: Some(now + Duration::from_secs(ttl)) })
}

/// Information ponctuelle : il faut en plus l'autorisation `notify`.
pub fn notify(cfg: &Config, limiter: &mut Limiter, module: &str, title: &str, body: &str, now: Instant) -> Result<(String, String), Refusal> {
    if !allowed(cfg, module)?.notify {
        return Err(Refusal::Denied("notify n'est pas autorisé pour ce module".into()));
    }
    if !limiter.allow(module, now) {
        return Err(Refusal::TooFast);
    }
    let title = clean(title, MAX_TITLE);
    if title.is_empty() {
        return Err(Refusal::Invalid("titre vide".into()));
    }
    Ok((title, clean(body, 160)))
}

/// Une seule ligne, sans caractère de contrôle ni inversion de sens d'écriture, coupée proprement.
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    // Borné avant tout : le texte peut venir de n'importe où et être énorme.
    for c in s.chars().take(max * 8) {
        let c = if c.is_whitespace() { ' ' } else { c };
        let bidi = matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
        if c.is_control() || bidi || (c == ' ' && (out.is_empty() || out.ends_with(' '))) {
            continue;
        }
        out.push(c);
    }
    let out = out.trim_end();
    if out.chars().count() <= max {
        return out.to_string();
    }
    let cut: String = out.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config::parse("[modules.external.ok]\nenabled = true\n[modules.external.off]\nenabled = false").unwrap()
    }

    fn try_publish(module: &str, json: &str) -> Result<Card, Refusal> {
        publish(&cfg(), &mut Limiter::default(), module, json, Instant::now())
    }

    #[test]
    fn only_declared_and_enabled_modules_get_in() {
        let json = r#"{"rows":[{"title":"Salut"}]}"#;
        assert!(try_publish("ok", json).is_ok());
        assert!(matches!(try_publish("off", json), Err(Refusal::Denied(_))));
        assert!(matches!(try_publish("inconnu", json), Err(Refusal::Denied(_))));
    }

    #[test]
    fn malformed_payloads_are_refused() {
        for json in [
            "",
            "{}",
            r#"{"rows":[]}"#,
            r#"{"rows":[{"title":" "}]}"#,
            r#"{"rows":[{"title":"a","html":"<b>"}]}"#,
            r#"{"rows":[{"title":"a","progress":2}]}"#,
            r#"{"rows":[{"title":"a","icon":"../../etc"}]}"#,
            r#"{"rows":[{"title":"a","action":"rm -rf"}]}"#,
            r#"{"rows":[{"title":"a"}],"ttl":0}"#,
            r#"{"rows":[{"title":"a"},{"title":"a"},{"title":"a"},{"title":"a"}]}"#,
        ] {
            assert!(matches!(try_publish("ok", json), Err(Refusal::Invalid(_))), "{json}");
        }
        let big = format!(r#"{{"rows":[{{"title":"{}"}}]}}"#, "a".repeat(MAX_BYTES));
        assert!(matches!(try_publish("ok", &big), Err(Refusal::Invalid(_))));
    }

    #[test]
    fn a_flood_is_stopped_then_forgiven() {
        let (cfg, mut l, now) = (cfg(), Limiter::default(), Instant::now());
        let json = r#"{"rows":[{"title":"a"}]}"#;
        let ok = (0..50).filter(|_| publish(&cfg, &mut l, "ok", json, now).is_ok()).count();
        assert_eq!(ok, 5);
        assert!(publish(&cfg, &mut l, "ok", json, now + Duration::from_secs(1)).is_ok());
    }

    #[test]
    fn notify_needs_its_own_permission() {
        let r = notify(&cfg(), &mut Limiter::default(), "ok", "t", "", Instant::now());
        assert!(matches!(r, Err(Refusal::Denied(_))));
    }

    #[test]
    fn text_is_flattened_and_cut() {
        assert_eq!(clean("  a\n\tb\u{202e}\u{7} ", 10), "a b");
        assert_eq!(clean("abcdefghij", 5), "abcd…");
        assert_eq!(clean("éèàùç", 5), "éèàùç");
    }
}

//! TekBoard, lu dans sa propre base, en lecture seule.
//!
//! TekBoard n'a pas d'API pour les autres applications : sa base SQLite est la seule source.
//! Rien n'est écrit, rien n'est estimé, et une donnée absente ne s'affiche pas. Les règles
//! suivent celles de TekBoard (`deadlines.rs`, `mydata.rs`, `logtime.rs`).

use crate::config::{Tekboard as Settings, xdg};
use crate::state::{Action, Card, Event, Row, next_of};
use crate::ui::icons::Icon;
use crate::when;
use anyhow::{Result, bail};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;

/// Première version du schéma où toutes les colonnes lues existent.
const MIN_SCHEMA: i64 = 26;
pub const DESKTOP_ID: &str = "TekBoard.desktop";
const MY_EVENTS: &str = "/events?startDate={from}&endDate={to}&registered=me";
const MY_PROJECTS: &str = "/units/instances/projects?page=1&limit=50&registeredOnly=true";
const LOGTIME: &str = "/students/logtime";
/// Objectif hebdomadaire de TekBoard (`logtime::GOAL_HOURS`).
const GOAL_HOURS: f64 = 30.0;

pub fn database(settings: &Settings) -> PathBuf {
    if settings.database.is_empty() {
        xdg("XDG_DATA_HOME", ".local/share").join("dev.tekboard.app/tekboard.db")
    } else {
        PathBuf::from(&settings.database)
    }
}

#[derive(Debug, Default)]
pub struct Snapshot {
    pub courses: Vec<Event>,
    pub deadlines: Vec<(String, DateTime<Local>)>,
    pub logtime: Option<f64>,
}

pub fn read(settings: &Settings, now: DateTime<Local>) -> Result<Snapshot> {
    let conn = Connection::open_with_flags(database(settings), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_millis(200))?;
    snapshot(&conn, settings, now)
}

fn snapshot(conn: &Connection, settings: &Settings, now: DateTime<Local>) -> Result<Snapshot> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < MIN_SCHEMA {
        bail!("schéma TekBoard {version} trop ancien (minimum {MIN_SCHEMA})");
    }
    Ok(Snapshot {
        courses: if settings.course { courses(conn, now) } else { Vec::new() },
        deadlines: if settings.deadline { deadlines(conn, now)? } else { Vec::new() },
        logtime: if settings.logtime { logtime(conn, now.date_naive()) } else { None },
    })
}

impl Snapshot {
    pub fn course(&self, now: DateTime<Local>) -> Option<&Event> {
        next_of(&self.courses, now)
    }

    pub fn card(&self, now: DateTime<Local>) -> Card {
        let mut rows = Vec::new();
        if let Some(e) = self.course(now) {
            rows.push(Row {
                icon: Icon::Course,
                title: e.title.clone(),
                detail: when::start(now, e.start, e.end),
                progress: None,
                action: Some(Action::TekBoard("agenda")),
            });
        }
        if let Some((title, at)) = self.deadlines.iter().filter(|(_, at)| *at > now).min_by_key(|(_, at)| *at) {
            rows.push(Row {
                icon: Icon::Deadline,
                title: title.clone(),
                detail: when::deadline(now, *at),
                progress: None,
                action: Some(Action::TekBoard("projects")),
            });
        }
        if let Some(seconds) = self.logtime {
            rows.push(Row {
                icon: Icon::Logtime,
                title: "Logtime".into(),
                detail: format!("{} / {GOAL_HOURS} h", when::hours(seconds)),
                progress: Some((seconds / (GOAL_HOURS * 3600.0)).clamp(0.0, 1.0) as f32),
                action: Some(Action::TekBoard("logtime")),
            });
        }
        Card { rows, expires: None }
    }
}

/// Réponse de MY Epitech gardée par TekBoard ; rien si elle manque ou si le site a refusé.
fn cached(conn: &Connection, route: &str) -> Option<Value> {
    let body: String = conn
        .query_row("SELECT body FROM my_cache WHERE route = ?1 AND status BETWEEN 200 AND 299", [route], |r| r.get(0))
        .ok()?;
    serde_json::from_str(&body).ok()
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn instant(v: &Value) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(v.as_str()?.trim()).ok().map(|d| d.with_timezone(&Local))
}

/// Séances où l'utilisateur est inscrit, aux heures de son créneau quand il en a un.
fn courses(conn: &Connection, now: DateTime<Local>) -> Vec<Event> {
    let Some(v) = cached(conn, MY_EVENTS) else { return Vec::new() };
    let mut out: Vec<Event> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let slot = instant(&e["mySlotStartDate"]);
            let start = slot.or_else(|| instant(&e["startDate"]))?;
            let end = slot.and_then(|s| instant(&e["mySlotEndDate"]).filter(|x| *x != s)).or_else(|| instant(&e["endDate"]));
            let title = text(&e["fullTitle"]).or_else(|| text(&e["title"])).or_else(|| text(&e["activityName"]))?;
            let room = e["rooms"].as_array().and_then(|r| r.first()).and_then(|r| text(&r["name"]));
            let title = match room {
                Some(room) => format!("{title} · {room}"),
                None => title,
            };
            Some(Event { title, start, end })
        })
        .filter(|e| e.end.unwrap_or(e.start) > now && e.start < now + Duration::days(7))
        .collect();
    out.sort_by_key(|e| e.start);
    out
}

/// Rendus à venir : dépôts suivis par TekBoard, puis projets MY en cours sans dépôt associé.
fn deadlines(conn: &Connection, now: DateTime<Local>) -> Result<Vec<(String, DateTime<Local>)>> {
    let projects = cached(conn, MY_PROJECTS);
    let projects: Vec<&Value> = projects.as_ref().and_then(|v| v["data"].as_array().or_else(|| v.as_array())).into_iter().flatten().collect();
    let name_of = |id: i64| projects.iter().find(|p| p["id"].as_i64() == Some(id)).and_then(|p| text(&p["name"]));

    let mut out = Vec::new();
    let mut linked = HashSet::new();
    let mut st = conn.prepare("SELECT path, deadline, deadline_at, my_project_id, COALESCE(status, ''), archived, visibility FROM repo_meta")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let path: String = r.get(0)?;
        let (day, at): (Option<String>, Option<String>) = (r.get(1)?, r.get(2)?);
        let id: Option<i64> = r.get(3)?;
        linked.extend(id);
        let hidden: Option<String> = r.get(6)?;
        if r.get::<_, String>(4)? == "done" || r.get::<_, i64>(5)? != 0 || hidden.is_some() {
            continue;
        }
        let Some(at) = closes(day.as_deref(), at.as_deref()) else { continue };
        let title = id.and_then(name_of).unwrap_or_else(|| path.rsplit('/').next().unwrap_or(&path).to_string());
        out.push((title, at));
    }
    for p in &projects {
        let started = instant(&p["startDate"]).is_none_or(|s| s <= now);
        if !started || p["id"].as_i64().is_some_and(|id| linked.contains(&id)) {
            continue;
        }
        if let (Some(title), Some(at)) = (text(&p["name"]), instant(&p["endDate"])) {
            out.push((title, at));
        }
    }
    out.retain(|(_, at)| *at > now);
    out.sort_by_key(|(_, at)| *at);
    Ok(out)
}

/// Fermeture d'un rendu : l'instant exact, sinon la fin de la journée.
fn closes(day: Option<&str>, at: Option<&str>) -> Option<DateTime<Local>> {
    if let Some(at) = at.and_then(|a| DateTime::parse_from_rfc3339(a).ok()) {
        return Some(at.with_timezone(&Local));
    }
    let day = NaiveDate::parse_from_str(day?, "%Y-%m-%d").ok()?;
    Local.from_local_datetime(&day.and_hms_opt(23, 59, 59)?).earliest()
}

/// Secondes loguées cette semaine. Rien si MY n'a pas encore donné un seul jour de la
/// semaine : zéro serait une affirmation.
fn logtime(conn: &Connection, today: NaiveDate) -> Option<f64> {
    let v = cached(conn, LOGTIME)?;
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let mut total = None;
    for d in v.as_array()? {
        let day = d["date"].as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
        if day.is_some_and(|x| x >= monday && x <= today)
            && let Some(s) = d["log_time"].as_str().and_then(duration_secs)
        {
            *total.get_or_insert(0.0) += s;
        }
    }
    total
}

/// Secondes d'une durée ISO 8601 (`PT5365S`, `PT1H30M`).
fn duration_secs(iso: &str) -> Option<f64> {
    let rest = iso.trim().strip_prefix("PT").filter(|r| !r.is_empty())?;
    let (mut total, mut num) = (0.0, String::new());
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' | '.' => {
                num.push(c);
                continue;
            }
            'H' => 3600.0,
            'M' => 60.0,
            'S' => 1.0,
            _ => return None,
        };
        total += num.parse::<f64>().ok()? * unit;
        num.clear();
    }
    num.is_empty().then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db(version: i64) -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(&format!(
            "PRAGMA user_version = {version};
             CREATE TABLE my_cache (route TEXT PRIMARY KEY, fetched_at INTEGER, status INTEGER, body TEXT);
             CREATE TABLE repo_meta (path TEXT, deadline TEXT, deadline_at TEXT, my_project_id INTEGER, status TEXT, archived INTEGER DEFAULT 0, visibility TEXT);"
        ))
        .unwrap();
        c
    }

    fn put(c: &Connection, route: &str, status: i64, body: Value) {
        c.execute("INSERT INTO my_cache VALUES (?1, 0, ?2, ?3)", (route, status, body.to_string())).unwrap();
    }

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 22, 13, 0, 0).unwrap()
    }

    fn iso(d: u32, h: u32) -> String {
        Local.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap().to_rfc3339()
    }

    #[test]
    fn nothing_synced_shows_nothing() {
        let s = snapshot(&db(26), &Settings::default(), now()).unwrap();
        assert!(s.card(now()).rows.is_empty());
    }

    #[test]
    fn an_unknown_old_schema_is_refused() {
        assert!(snapshot(&db(25), &Settings::default(), now()).is_err());
    }

    #[test]
    fn a_refused_answer_is_not_data() {
        let c = db(26);
        put(&c, LOGTIME, 403, json!([{"date": "2026-12-21", "log_time": "PT3600S"}]));
        assert_eq!(snapshot(&c, &Settings::default(), now()).unwrap().logtime, None);
    }

    #[test]
    fn courses_use_the_users_own_slot() {
        let c = db(26);
        put(
            &c,
            MY_EVENTS,
            200,
            json!([
                {"title": "Passé", "startDate": iso(22, 8), "endDate": iso(22, 9)},
                {"title": "Soutenance", "startDate": iso(22, 9), "endDate": iso(22, 18), "mySlotStartDate": iso(22, 15), "mySlotEndDate": iso(22, 16), "rooms": [{"name": "Lab"}]},
            ]),
        );
        let s = snapshot(&c, &Settings::default(), now()).unwrap();
        let next = s.course(now()).unwrap();
        assert_eq!((next.title.as_str(), next.start.to_rfc3339()), ("Soutenance · Lab", iso(22, 15)));
    }

    #[test]
    fn deadlines_skip_finished_work_and_do_not_repeat_linked_projects() {
        let c = db(26);
        c.execute_batch(
            "INSERT INTO repo_meta VALUES ('/x/fini', '2026-12-23', NULL, NULL, 'done', 0, NULL);
             INSERT INTO repo_meta VALUES ('/x/perso', '2026-12-24', NULL, NULL, NULL, 0, NULL);
             INSERT INTO repo_meta VALUES ('/x/clone', '2026-12-26', NULL, 7, NULL, 0, NULL);",
        )
        .unwrap();
        put(
            &c,
            MY_PROJECTS,
            200,
            json!({"data": [
                {"id": 7, "name": "my_sokoban", "startDate": iso(1, 9), "endDate": iso(23, 20)},
                {"id": 8, "name": "Antman", "startDate": iso(1, 9), "endDate": iso(25, 20)},
                {"id": 9, "name": "Pas ouvert", "startDate": iso(24, 9), "endDate": iso(24, 10)},
            ]}),
        );
        let s = snapshot(&c, &Settings::default(), now()).unwrap();
        let names: Vec<&str> = s.deadlines.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(names, ["perso", "Antman", "my_sokoban"]);
    }

    #[test]
    fn logtime_counts_this_week_only() {
        let c = db(26);
        put(
            &c,
            LOGTIME,
            200,
            json!([
                {"date": "2026-12-20", "log_time": "PT9H"},
                {"date": "2026-12-21", "log_time": "PT7H30M"},
                {"date": "2026-12-22", "log_time": "PT1800S"},
            ]),
        );
        let s = snapshot(&c, &Settings::default(), now()).unwrap();
        assert_eq!(s.logtime, Some(8.0 * 3600.0));
        assert_eq!(s.card(now()).rows[0].detail, "8 h / 30 h");
    }
}

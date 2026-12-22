//! Dates relatives, courtes et en français.

use chrono::{DateTime, Datelike, Duration, Local};

const DAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

type T = DateTime<Local>;

/// `Mardi 22 décembre`
pub fn long_day(now: T) -> String {
    let day = DAYS[now.weekday().num_days_from_monday() as usize];
    let number = if now.day() == 1 { "1er".to_string() } else { now.day().to_string() };
    let mut chars = day.chars();
    let head = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{head}{} {number} {}", chars.as_str(), MONTHS[now.month0() as usize])
}

/// Minutes restantes, arrondies au-dessus : 12 min 10 s se lit « 13 min ».
pub fn minutes_until(now: T, at: T) -> i64 {
    (at - now).num_seconds().div_euclid(60) + i64::from((at - now).num_seconds().rem_euclid(60) > 0)
}

/// Début d'un événement : `en cours`, `dans 12 min`, `14:00`, `demain 09:00`, `lun. 09:00`, `12 janv.`
pub fn start(now: T, at: T, end: Option<T>) -> String {
    if at <= now && end.is_none_or(|e| e > now) {
        return "en cours".into();
    }
    let min = minutes_until(now, at);
    if (0..60).contains(&min) {
        return format!("dans {min} min");
    }
    day_and_time(now, at)
}

/// Échéance : `dans 3 h`, `demain 23:42`, `dim. 23:42`, `12 janv.`
pub fn deadline(now: T, at: T) -> String {
    let min = minutes_until(now, at);
    match min {
        ..=59 => format!("dans {} min", min.max(0)),
        60..=719 => format!("dans {} h", min / 60),
        _ => day_and_time(now, at),
    }
}

fn day_and_time(now: T, at: T) -> String {
    let time = at.format("%H:%M");
    let days = (at.date_naive() - now.date_naive()).num_days();
    match days {
        0 => time.to_string(),
        1 => format!("demain {time}"),
        2..=6 => format!("{}. {time}", &DAYS[at.weekday().num_days_from_monday() as usize][..3]),
        _ => format!("{} {}", at.day(), short_month(at.month0() as usize)),
    }
}

fn short_month(m: usize) -> &'static str {
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."][m]
}

/// `12 h 30`
pub fn hours(seconds: f64) -> String {
    let min = (seconds / 60.0).round() as i64;
    if min % 60 == 0 { format!("{} h", min / 60) } else { format!("{} h {:02}", min / 60, min % 60) }
}

/// `3:07`, `1:02:45`
pub fn clock(us: i64) -> String {
    let s = Duration::microseconds(us.max(0)).num_seconds();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(d: u32, h: u32, m: u32) -> T {
        Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap()
    }

    #[test]
    fn starts_read_naturally() {
        let now = t(22, 13, 48);
        assert_eq!(start(now, t(22, 14, 0), None), "dans 12 min");
        assert_eq!(start(now, t(22, 17, 0), None), "17:00");
        assert_eq!(start(now, t(23, 9, 0), None), "demain 09:00");
        assert_eq!(start(now, t(27, 9, 0), None), "dim. 09:00");
        assert_eq!(start(now, t(31, 9, 0), None), "31 déc.");
        assert_eq!(start(now, t(22, 13, 0), Some(t(22, 15, 0))), "en cours");
    }

    #[test]
    fn deadlines_and_durations() {
        let now = t(22, 13, 48);
        assert_eq!(deadline(now, t(22, 18, 42)), "dans 4 h");
        assert_eq!(deadline(now, t(23, 23, 42)), "demain 23:42");
        assert_eq!(hours(45000.0), "12 h 30");
        assert_eq!(hours(108000.0), "30 h");
        assert_eq!(clock(187_000_000), "3:07");
        assert_eq!(long_day(t(1, 8, 0)), "Mardi 1er décembre");
    }
}

//! Lecteurs MPRIS. Une seule écoute pour tous ; la position est lue sur événement puis
//! extrapolée, jamais interrogée en boucle.

use super::Shared;
use crate::app::Event;
use crate::modules::external::clean;
use crate::state::Track;
use calloop::channel::Sender;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::time::Instant;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant, fdo, message::Type};

pub const PATH: &str = "/org/mpris/MediaPlayer2";
pub const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PREFIX: &str = "org.mpris.MediaPlayer2.";
/// Simple relais des autres lecteurs : le suivre les compterait deux fois.
const PROXY: &str = "org.mpris.MediaPlayer2.playerctld";

struct Player {
    name: String,
    track: Option<Track>,
    changed: Instant,
}

pub async fn run(conn: &Connection, tx: &Sender<Event>, shared: &Shared) -> zbus::Result<()> {
    let dbus = fdo::DBusProxy::new(conn).await?;
    let signals = MatchRule::builder().msg_type(Type::Signal).path(PATH).build()?;
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg0ns("org.mpris.MediaPlayer2")
        .build()?;
    let signals = MessageStream::for_match_rule(signals, conn, None).await?;
    let owners = MessageStream::for_match_rule(owners, conn, None).await?;
    let mut stream = futures_util::stream::select(signals, owners);

    let mut players: HashMap<String, Player> = HashMap::new();
    for name in dbus.list_names().await? {
        if name.starts_with(PREFIX)
            && name.as_str() != PROXY
            && let Ok(owner) = dbus.get_name_owner(name.as_ref()).await
        {
            players.insert(owner.to_string(), Player { track: read(conn, name.as_str()).await, name: name.to_string(), changed: Instant::now() });
        }
    }
    let mut shown: Option<Track> = None;
    publish(&players, shared, tx, &mut shown);

    while let Some(msg) = stream.next().await {
        let Ok(msg) = msg else { continue };
        let header = msg.header();
        if header.member().is_some_and(|m| m == "NameOwnerChanged") {
            let Ok((name, old, new)) = msg.body().deserialize::<(String, String, String)>() else { continue };
            if name == PROXY || !name.starts_with(PREFIX) {
                continue;
            }
            players.remove(&old);
            if !new.is_empty() {
                players.insert(new, Player { track: read(conn, &name).await, name, changed: Instant::now() });
            }
        } else {
            let Some(player) = header.sender().and_then(|s| players.get_mut(s.as_str())) else { continue };
            let track = read(conn, &player.name).await;
            if track.as_ref().map(|t| (t.playing, &t.title)) != player.track.as_ref().map(|t| (t.playing, &t.title)) {
                player.changed = Instant::now();
            }
            player.track = track;
        }
        publish(&players, shared, tx, &mut shown);
    }
    Ok(())
}

/// Le lecteur montré : celui qui joue, sinon le dernier qui a bougé.
fn publish(players: &HashMap<String, Player>, shared: &Shared, tx: &Sender<Event>, shown: &mut Option<Track>) {
    let cfg = shared.config();
    let track = players
        .values()
        .filter(|p| {
            let short = p.name.trim_start_matches(PREFIX);
            !cfg.media.ignore.iter().any(|i| short.split('.').next() == Some(i.as_str()))
        })
        .filter_map(|p| p.track.as_ref().map(|t| (t.playing, p.changed, t)))
        .max_by_key(|(playing, changed, _)| (*playing, *changed))
        .map(|(_, _, t)| t.clone());
    if *shown != track {
        shown.clone_from(&track);
        let _ = tx.send(Event::Track(track));
    }
}

async fn read(conn: &Connection, name: &str) -> Option<Track> {
    let reply = conn.call_method(Some(name), PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(PLAYER,)).await.ok()?;
    let props: HashMap<String, OwnedVariant> = reply.body().deserialize().ok()?;
    parse(name, &props, Instant::now())
}

fn parse(name: &str, props: &HashMap<String, OwnedVariant>, now: Instant) -> Option<Track> {
    let status = props.get("PlaybackStatus").and_then(|v| string(v))?;
    let meta: HashMap<String, OwnedVariant> = props.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).unwrap_or_default();
    let text = |key: &str| meta.get(key).and_then(|v| string(v)).unwrap_or_default();
    let title = clean(&text("xesam:title"), 200);
    if status == "Stopped" || title.is_empty() {
        return None;
    }
    let flag = |key: &str| props.get(key).is_some_and(|v| matches!(**v, Variant::Bool(true)));
    let control = flag("CanControl");
    Some(Track {
        player: name.into(),
        id: text("mpris:trackid"),
        title,
        artist: clean(&text("xesam:artist"), 200),
        art_url: text("mpris:artUrl"),
        length: meta.get("mpris:length").and_then(|v| int(v)).unwrap_or(0).max(0),
        position: props.get("Position").and_then(|v| int(v)).unwrap_or(0).max(0),
        read_at: now,
        rate: match props.get("Rate").map(|v| &**v) {
            Some(Variant::F64(r)) if r.is_finite() && *r > 0.0 => *r,
            _ => 1.0,
        },
        playing: status == "Playing",
        can_next: control && flag("CanGoNext"),
        can_previous: control && flag("CanGoPrevious"),
        can_seek: control && flag("CanSeek"),
    })
}

/// Les lecteurs ne respectent pas tous les types du standard : on accepte ce qui se lit.
fn string(v: &Variant) -> Option<String> {
    match v {
        Variant::Str(s) => Some(s.to_string()),
        Variant::ObjectPath(p) => Some(p.to_string()),
        Variant::Array(a) => Some(a.iter().filter_map(string).collect::<Vec<_>>().join(", ")),
        Variant::Variant(v) => string(v),
        _ => None,
    }
}

fn int(v: &Variant) -> Option<i64> {
    match v {
        Variant::I64(n) => Some(*n),
        Variant::U64(n) => i64::try_from(*n).ok(),
        Variant::I32(n) => Some(i64::from(*n)),
        Variant::U32(n) => Some(i64::from(*n)),
        Variant::F64(n) => Some(*n as i64),
        Variant::Variant(v) => int(v),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned<'a>(v: impl Into<Variant<'a>>) -> OwnedVariant {
        v.into().try_to_owned().unwrap()
    }

    fn props(status: &str, meta: HashMap<&str, Variant>) -> HashMap<String, OwnedVariant> {
        HashMap::from([
            ("PlaybackStatus".to_string(), owned(status)),
            ("Metadata".to_string(), owned(meta)),
            ("Position".to_string(), owned(5_000_000i64)),
            ("CanControl".to_string(), owned(true)),
            ("CanGoNext".to_string(), owned(true)),
        ])
    }

    #[test]
    fn spotify_like_metadata_is_read() {
        let meta = HashMap::from([
            ("xesam:title", Variant::from("Titre\n")),
            ("xesam:artist", Variant::from(vec!["A", "B"])),
            ("mpris:length", Variant::from(200_000_000u64)),
            ("mpris:trackid", Variant::from("/com/spotify/track/1")),
        ]);
        let t = parse("x", &props("Playing", meta), Instant::now()).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.length, t.position), ("Titre", "A, B", 200_000_000, 5_000_000));
        assert!(t.playing && t.can_next && !t.can_previous && !t.can_seek);
    }

    #[test]
    fn a_stopped_or_untitled_player_is_not_shown() {
        let meta = || HashMap::from([("xesam:title", Variant::from("T"))]);
        assert!(parse("x", &props("Stopped", meta()), Instant::now()).is_none());
        assert!(parse("x", &props("Playing", HashMap::new()), Instant::now()).is_none());
    }
}

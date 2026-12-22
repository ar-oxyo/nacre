//! Batterie, par UPower. Aucune lecture périodique : UPower prévient.

use crate::app::Event;
use crate::state::Battery;
use calloop::channel::Sender;
use futures_util::StreamExt;
use zbus::{Connection, MatchRule, MessageStream, fdo::PropertiesProxy, message::Type, OwnedVariant};

const NAME: &str = "org.freedesktop.UPower";
const ROOT: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

pub async fn run(tx: &Sender<Event>) -> zbus::Result<()> {
    let conn = Connection::system().await?;
    let rule = |path: &'static str| -> zbus::Result<MatchRule<'static>> { MatchRule::builder().msg_type(Type::Signal).sender(NAME).path(path).member("PropertiesChanged").build() };
    let device = MessageStream::for_match_rule(rule(DEVICE)?, &conn, None).await?;
    let root = MessageStream::for_match_rule(rule(ROOT)?, &conn, None).await?;
    let mut changes = futures_util::stream::select(device, root);
    let mut last = None;
    loop {
        let now = read(&conn).await?;
        if last != Some(now) {
            last = Some(now);
            let _ = tx.send(Event::Battery(now));
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

async fn read(conn: &Connection) -> zbus::Result<Option<Battery>> {
    let get = async |path: &'static str, interface: &'static str, property: &'static str| -> zbus::Result<OwnedVariant> {
        let p = PropertiesProxy::builder(conn).destination(NAME).path(path).build().await?;
        Ok(p.get(interface.try_into()?, property).await?)
    };
    let present: bool = get(DEVICE, "org.freedesktop.UPower.Device", "IsPresent").await?.try_into()?;
    if !present {
        return Ok(None);
    }
    let percent: f64 = get(DEVICE, "org.freedesktop.UPower.Device", "Percentage").await?.try_into()?;
    let state: u32 = get(DEVICE, "org.freedesktop.UPower.Device", "State").await?.try_into()?;
    let on_battery: bool = get(ROOT, "org.freedesktop.UPower", "OnBattery").await?.try_into()?;
    Ok(Some(Battery { percent: percent.round().clamp(0.0, 100.0) as u8, charging: state == 1, plugged: !on_battery }))
}

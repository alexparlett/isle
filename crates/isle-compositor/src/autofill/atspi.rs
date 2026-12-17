//! The focused accessible's extents, from AT-SPI's focus events: where a field is in its
//! window, for the icon and the list (`p20c-passwords.md` choice 9a).

use std::{collections::HashMap, time::Instant};

use futures_util::StreamExt;
use zbus::{
    Connection, MatchRule, MessageStream,
    zvariant::Structure,
};

use crate::worker::ToLoop;

/// A field that took focus, in its surface's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focused {
    pub pid: u32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub at: Instant,
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

async fn a11y_bus() -> Result<Connection, BoxError> {
    let session = Connection::session().await?;
    let reply = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .await?;
    let address: String = reply.body().deserialize()?;
    Ok(zbus::connection::Builder::address(address.as_str())?
        .build()
        .await?)
}

async fn register(bus: &Connection, event: &str) -> Result<(), BoxError> {
    const REGISTRY: (&str, &str, &str) = (
        "org.a11y.atspi.Registry",
        "/org/a11y/atspi/registry",
        "org.a11y.atspi.Registry",
    );
    // AT-SPI 2.50 takes the properties wanted and a bus name; older registries the event alone.
    let with_properties = bus
        .call_method(
            Some(REGISTRY.0),
            REGISTRY.1,
            Some(REGISTRY.2),
            "RegisterEvent",
            &(event, Vec::<&str>::new(), ""),
        )
        .await;
    if with_properties.is_err() {
        bus.call_method(Some(REGISTRY.0), REGISTRY.1, Some(REGISTRY.2), "RegisterEvent", &(event,))
            .await?;
    }
    Ok(())
}

/// Watches focus on the accessibility bus and posts each focused object's extents.
pub async fn watch(to_loop: ToLoop) -> Result<(), BoxError> {
    let bus = a11y_bus().await?;
    register(&bus, "object:state-changed:focused").await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.a11y.atspi.Event.Object")?
        .member("StateChanged")?
        .build();
    let mut stream = MessageStream::for_match_rule(rule, &bus, Some(64)).await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    let mut pids: HashMap<String, u32> = HashMap::new();
    while let Some(msg) = stream.next().await {
        let Ok(msg) = msg else { continue };
        let body = msg.body();
        let Ok(body) = body.deserialize::<Structure>() else {
            continue;
        };
        let fields = body.fields();
        let kind = fields.first().and_then(|v| <&str>::try_from(v).ok());
        let gained = fields.get(1).and_then(|v| i32::try_from(v).ok()) == Some(1);
        if kind != Some("focused") || !gained {
            continue;
        }
        let header = msg.header();
        let (Some(sender), Some(path)) = (header.sender(), header.path()) else {
            continue;
        };
        let at = Instant::now();
        let extents = bus
            .call_method(
                Some(sender.clone()),
                path,
                Some("org.a11y.atspi.Component"),
                "GetExtents",
                // ATSPI_COORD_TYPE_WINDOW
                &(1u32,),
            )
            .await;
        let Ok(extents) = extents else { continue };
        let Ok((x, y, w, h)) = extents.body().deserialize::<(i32, i32, i32, i32)>() else {
            continue;
        };
        let pid = match pids.get(sender.as_str()) {
            Some(pid) => *pid,
            None => {
                let Ok(pid) = dbus
                    .get_connection_unix_process_id(sender.clone().into())
                    .await
                else {
                    continue;
                };
                pids.insert(sender.to_string(), pid);
                pid
            }
        };
        let focused = Focused { pid, x, y, w, h, at };
        to_loop.post(move |state| state.autofill_focused(focused));
    }
    Ok(())
}


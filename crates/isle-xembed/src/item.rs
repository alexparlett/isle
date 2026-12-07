//! One docked icon as a StatusNotifierItem, on a session-bus connection of its own so the
//! watcher drops it when the connection closes.

use tokio::sync::mpsc::UnboundedSender;
use zbus::{Connection, object_server::SignalEmitter};

use crate::{Msg, pixels::Pixmap};

pub const PATH: &str = "/StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

pub struct Item {
    pub icon: u32,
    pub id: String,
    pub title: String,
    pub shown: bool,
    pub pixmap: Option<Pixmap>,
    pub to_main: UnboundedSender<Msg>,
}

impl Item {
    fn press(&self, button: u8, x: i32, y: i32) {
        let _ = self.to_main.send(Msg::Press {
            icon: self.icon,
            button,
            times: 1,
            x,
            y,
        });
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        &self.id
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        &self.title
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        if self.shown { "Active" } else { "Passive" }
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        self.pixmap.iter().cloned().collect()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (String::new(), Vec::new(), self.title.clone(), String::new())
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    fn activate(&self, x: i32, y: i32) {
        self.press(1, x, y);
    }

    fn secondary_activate(&self, x: i32, y: i32) {
        self.press(2, x, y);
    }

    fn context_menu(&self, x: i32, y: i32) {
        self.press(3, x, y);
    }

    /// Wheel steps as buttons 4 to 7, down and right positive.
    fn scroll(&self, delta: i32, orientation: &str) {
        let horizontal = orientation.eq_ignore_ascii_case("horizontal");
        let button = match (horizontal, delta > 0) {
            (false, false) => 4,
            (false, true) => 5,
            (true, false) => 6,
            (true, true) => 7,
        };
        let _ = self.to_main.send(Msg::Press {
            icon: self.icon,
            button,
            times: delta.unsigned_abs().min(10) as u8,
            x: -1,
            y: -1,
        });
    }

    #[zbus(signal)]
    pub async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_status(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

/// Serves `item` on a new session-bus connection and registers it with the watcher.
pub async fn publish(item: Item) -> zbus::Result<Connection> {
    let conn = zbus::connection::Builder::session()?
        .serve_at(PATH, item)?
        .build()
        .await?;
    if let Err(err) = register(&conn).await {
        tracing::info!("no watcher yet: {err}");
    }
    Ok(conn)
}

pub async fn register(conn: &Connection) -> zbus::Result<()> {
    conn.call_method(
        Some(WATCHER),
        "/StatusNotifierWatcher",
        Some(WATCHER),
        "RegisterStatusNotifierItem",
        &(PATH,),
    )
    .await
    .map(|_| ())
}

/// Changes the item served on `conn` and sends the signals its watcher reads.
pub async fn update(conn: &Connection, change: impl FnOnce(&mut Item) -> Changed) {
    let Ok(iface) = conn.object_server().interface::<_, Item>(PATH).await else {
        return;
    };
    let (changed, status) = {
        let mut item = iface.get_mut().await;
        let changed = change(&mut item);
        (changed, item.status().to_owned())
    };
    let emitter = iface.signal_emitter();
    if changed.icon {
        let _ = Item::new_icon(emitter).await;
    }
    if changed.title {
        let _ = Item::new_title(emitter).await;
        let _ = Item::new_tool_tip(emitter).await;
    }
    if changed.status {
        let _ = Item::new_status(emitter, &status).await;
    }
}

#[derive(Default)]
pub struct Changed {
    pub icon: bool,
    pub title: bool,
    pub status: bool,
}

/// Follows the watcher's name, so every item registers again when a new watcher owns it.
pub async fn follow_watcher(to_main: UnboundedSender<Msg>) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let conn = Connection::session().await?;
    let dbus = zbus::fdo::DBusProxy::new(&conn).await?;
    let mut changes = dbus
        .receive_name_owner_changed_with_args(&[(0, WATCHER)])
        .await?;
    while let Some(change) = changes.next().await {
        if let Ok(args) = change.args()
            && args.new_owner().is_some()
            && to_main.send(Msg::Watcher).is_err()
        {
            break;
        }
    }
    Ok(())
}

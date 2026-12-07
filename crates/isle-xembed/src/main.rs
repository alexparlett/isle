//! Isle's XEmbed tray: owns the system tray selection on its X display and publishes each
//! docked icon as a StatusNotifierItem. The compositor starts it and never draws its windows.

mod item;
mod pixels;

use std::{collections::HashMap, sync::Arc, time::Duration};

use tokio::sync::mpsc::{self, UnboundedSender};
use tracing::{debug, info, warn};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        damage::{self, ConnectionExt as _},
        xfixes::ConnectionExt as _,
        xproto::{
            AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ButtonPressEvent,
            ClientMessageEvent, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _,
            CreateWindowAux, EventMask, ImageFormat, KeyButMask, PropMode, SetMode, StackMode,
            VisualClass, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
use zbus::Connection as Bus;

use crate::item::{Changed, Item};

/// An icon's side in X pixels, as its container gives it.
const SIZE: u16 = 32;
/// How long damage gathers before the icon is read again.
const SETTLE: Duration = Duration::from_millis(16);

const REQUEST_DOCK: u32 = 0;
const XEMBED_EMBEDDED_NOTIFY: u32 = 0;
const XEMBED_MAPPED: u32 = 1;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_SYSTEM_TRAY_OPCODE,
        _NET_SYSTEM_TRAY_ORIENTATION,
        _NET_SYSTEM_TRAY_VISUAL,
        MANAGER,
        _XEMBED,
        _XEMBED_INFO,
        _NET_WM_NAME,
        UTF8_STRING,
    }
}

pub enum Msg {
    X(Event),
    Gone(String),
    Grab(Window),
    Watcher,
    /// A press outside `window` at (x, y) on the root, which closes a menu.
    Dismiss {
        window: Window,
        x: i32,
        y: i32,
    },
    /// A press at (x, y) on the root, or where the icon was last pressed when negative.
    Press {
        icon: Window,
        button: u8,
        times: u8,
        x: i32,
        y: i32,
    },
}

struct Icon {
    container: Window,
    damage: damage::Damage,
    bus: Option<Bus>,
    grab_due: bool,
    at: (i32, i32),
}

struct Tray {
    x: Arc<RustConnection>,
    atoms: Atoms,
    root: Window,
    root_visual: u32,
    argb: Option<(u32, u32)>,
    manager: Window,
    selection: u32,
    icons: HashMap<Window, Icon>,
    to_main: UnboundedSender<Msg>,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .init();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    if let Err(why) = runtime.block_on(run()) {
        warn!("{why}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let (x, screen) = x11rb::connect(None).map_err(|e| format!("no X display: {e}"))?;
    let x = Arc::new(x);
    let (to_main, mut from_x) = mpsc::unbounded_channel();
    let mut tray = Tray::start(x.clone(), screen, to_main.clone()).map_err(|e| e.to_string())?;
    info!(
        selection = format!("_NET_SYSTEM_TRAY_S{screen}"),
        argb = tray.argb.is_some(),
        "the tray is Isle's"
    );

    let events = to_main.clone();
    std::thread::Builder::new()
        .name("x-events".into())
        .spawn(move || {
            loop {
                match x.wait_for_event() {
                    Ok(event) => {
                        if events.send(Msg::X(event)).is_err() {
                            break;
                        }
                    }
                    Err(err) => {
                        let _ = events.send(Msg::Gone(err.to_string()));
                        break;
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let commands = to_main.clone();
    std::thread::Builder::new()
        .name("commands".into())
        .spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                match command(&line) {
                    Some(msg) => {
                        if commands.send(msg).is_err() {
                            break;
                        }
                    }
                    None => warn!(line, "not a command"),
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let watcher = to_main.clone();
    tokio::spawn(async move {
        if let Err(err) = item::follow_watcher(watcher).await {
            warn!("the watcher's name is not followed: {err}");
        }
    });

    while let Some(msg) = from_x.recv().await {
        match msg {
            Msg::X(event) => tray.event(event).await?,
            Msg::Gone(why) => return Err(format!("the X display went: {why}")),
            Msg::Grab(icon) => tray.grab(icon).await,
            Msg::Watcher => tray.register_all().await,
            Msg::Dismiss { window, x, y } => tray.dismiss(window, x, y),
            Msg::Press {
                icon,
                button,
                times,
                x,
                y,
            } => tray.press(icon, button, times, x, y),
        }
    }
    Ok(())
}

/// A line from the compositor: `dismiss <window> <x> <y>`.
fn command(line: &str) -> Option<Msg> {
    let mut words = line.split_whitespace();
    if words.next()? != "dismiss" {
        return None;
    }
    let window = words.next()?.parse().ok()?;
    let x = words.next()?.parse().ok()?;
    let y = words.next()?.parse().ok()?;
    words
        .next()
        .is_none()
        .then_some(Msg::Dismiss { window, x, y })
}

type XResult<T> = Result<T, Box<dyn std::error::Error>>;

impl Tray {
    fn start(
        x: Arc<RustConnection>,
        screen: usize,
        to_main: UnboundedSender<Msg>,
    ) -> XResult<Self> {
        let atoms = Atoms::new(&*x)?.reply()?;
        let setup = x.setup();
        let s = &setup.roots[screen];
        let (root, root_visual) = (s.root, s.root_visual);
        let argb = s
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.class == VisualClass::TRUE_COLOR)
            .map(|v| v.visual_id);
        let argb = match argb {
            Some(visual) => {
                let colormap = x.generate_id()?;
                x.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;
                Some((visual, colormap))
            }
            None => None,
        };
        x.damage_query_version(1, 1)?.reply()?;
        x.xfixes_query_version(5, 0)?.reply()?;

        let manager = x.generate_id()?;
        x.create_window(
            0,
            manager,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
        )?;
        x.change_property32(
            PropMode::REPLACE,
            manager,
            atoms._NET_SYSTEM_TRAY_ORIENTATION,
            AtomEnum::CARDINAL,
            &[0],
        )?;
        if let Some((visual, _)) = argb {
            x.change_property32(
                PropMode::REPLACE,
                manager,
                atoms._NET_SYSTEM_TRAY_VISUAL,
                AtomEnum::VISUALID,
                &[visual],
            )?;
        }
        // The selection is taken at a server time, which a property change on our own
        // window reports.
        x.flush()?;
        let time = loop {
            if let Event::PropertyNotify(e) = x.wait_for_event()?
                && e.window == manager
            {
                break e.time;
            }
        };
        let selection = x
            .intern_atom(false, format!("_NET_SYSTEM_TRAY_S{screen}").as_bytes())?
            .reply()?
            .atom;
        let owner = x.get_selection_owner(selection)?.reply()?.owner;
        if owner != NONE {
            return Err(format!("the tray selection is held by window {owner:#x}").into());
        }
        x.set_selection_owner(manager, selection, time)?;
        if x.get_selection_owner(selection)?.reply()?.owner != manager {
            return Err("the tray selection was not given".into());
        }
        let announce =
            ClientMessageEvent::new(32, root, atoms.MANAGER, [time, selection, manager, 0, 0]);
        x.send_event(false, root, EventMask::STRUCTURE_NOTIFY, announce)?;
        x.flush()?;
        Ok(Self {
            x,
            atoms,
            root,
            root_visual,
            argb,
            manager,
            selection,
            icons: HashMap::new(),
            to_main,
        })
    }

    async fn event(&mut self, event: Event) -> Result<(), String> {
        match event {
            Event::ClientMessage(e)
                if e.window == self.manager && e.type_ == self.atoms._NET_SYSTEM_TRAY_OPCODE =>
            {
                let data = e.data.as_data32();
                if data[1] == REQUEST_DOCK {
                    let icon = data[2];
                    if let Err(err) = self.dock(icon).await {
                        warn!(icon = format!("{icon:#x}"), "an icon did not dock: {err}");
                        self.forget(icon).await;
                    }
                }
            }
            Event::SelectionClear(e) if e.selection == self.selection => {
                return Err("another tray took the selection".into());
            }
            Event::DestroyNotify(e) => self.forget(e.window).await,
            Event::ReparentNotify(e) => {
                if let Some(icon) = self.icons.get(&e.window)
                    && e.parent != icon.container
                {
                    self.forget(e.window).await;
                }
            }
            Event::PropertyNotify(e) if self.icons.contains_key(&e.window) => {
                if e.atom == self.atoms._XEMBED_INFO {
                    self.follow_mapped(e.window).await;
                } else if e.atom == self.atoms._NET_WM_NAME
                    || e.atom == u32::from(AtomEnum::WM_NAME)
                {
                    let title = self.title(e.window);
                    if let Some(bus) = self.bus(e.window) {
                        item::update(&bus, |item| Changed {
                            title: std::mem::replace(&mut item.title, title.clone()) != title,
                            ..Changed::default()
                        })
                        .await;
                    }
                }
            }
            Event::DamageNotify(e) => {
                let _ = self.x.damage_subtract(e.damage, NONE, NONE);
                let _ = self.x.flush();
                if let Some(icon) = self.icons.get_mut(&e.drawable)
                    && !icon.grab_due
                {
                    icon.grab_due = true;
                    let to_main = self.to_main.clone();
                    let window = e.drawable;
                    tokio::spawn(async move {
                        tokio::time::sleep(SETTLE).await;
                        let _ = to_main.send(Msg::Grab(window));
                    });
                }
            }
            Event::Error(e) => debug!("an X error: {e:?}"),
            _ => {}
        }
        Ok(())
    }

    async fn dock(&mut self, icon: Window) -> XResult<()> {
        if self.icons.contains_key(&icon) {
            return Ok(());
        }
        let x = &self.x;
        let depth = x.get_geometry(icon)?.reply()?.depth;
        let mapped = self.xembed_info(icon);
        let class = x
            .get_property(false, icon, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)?
            .reply()
            .ok()
            .and_then(|r| {
                let mut parts = r.value.split(|b| *b == 0);
                let _instance = parts.next();
                parts
                    .next()
                    .map(|c| String::from_utf8_lossy(c).into_owned())
            })
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| "xembed".into());
        let title = self.title(icon);

        // The container takes the icon's depth: an icon whose background is its parent's
        // cannot be put in a parent of another depth.
        let container = x.generate_id()?;
        let mut aux = CreateWindowAux::new()
            .override_redirect(1)
            .background_pixel(0)
            .border_pixel(0)
            .event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        let (container_depth, visual) = match (depth, self.argb) {
            (32, Some((visual, colormap))) => {
                aux = aux.colormap(colormap);
                (32, visual)
            }
            _ => (0, self.root_visual),
        };
        x.create_window(
            container_depth,
            container,
            self.root,
            0,
            0,
            SIZE,
            SIZE,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )?;
        x.change_save_set(SetMode::INSERT, icon)?;
        x.change_window_attributes(
            icon,
            &x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE),
        )?;
        x.reparent_window(icon, container, 0, 0)?;
        x.configure_window(
            icon,
            &ConfigureWindowAux::new()
                .x(0)
                .y(0)
                .width(u32::from(SIZE))
                .height(u32::from(SIZE)),
        )?;
        x.map_window(container)?;
        if mapped {
            x.map_window(icon)?;
        }
        let notify = ClientMessageEvent::new(
            32,
            icon,
            self.atoms._XEMBED,
            [CURRENT_TIME, XEMBED_EMBEDDED_NOTIFY, 0, container, 0],
        );
        x.send_event(false, icon, EventMask::NO_EVENT, notify)?;
        let damage = x.generate_id()?;
        x.damage_create(damage, icon, damage::ReportLevel::NON_EMPTY)?;
        // A failed request above comes back here rather than as an event.
        x.get_input_focus()?.reply()?;
        x.get_window_attributes(icon)?.reply()?;
        info!(
            icon = format!("{icon:#x}"),
            class, title, depth, mapped, "an icon docked"
        );

        self.icons.insert(
            icon,
            Icon {
                container,
                damage,
                bus: None,
                grab_due: true,
                at: (0, 0),
            },
        );
        let bus = item::publish(Item {
            icon,
            id: class,
            title,
            shown: mapped,
            pixmap: None,
            to_main: self.to_main.clone(),
        })
        .await;
        match bus {
            Ok(bus) => {
                if let Some(entry) = self.icons.get_mut(&icon) {
                    entry.bus = Some(bus);
                }
            }
            Err(err) => warn!("an icon's item was not published: {err}"),
        }
        self.grab(icon).await;
        Ok(())
    }

    /// Whether `_XEMBED_INFO` asks for the icon to be mapped; an icon without it is.
    fn xembed_info(&self, icon: Window) -> bool {
        let info = self
            .x
            .get_property(
                false,
                icon,
                self.atoms._XEMBED_INFO,
                self.atoms._XEMBED_INFO,
                0,
                2,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>()))
            .filter(|v| v.len() == 2);
        info.is_none_or(|v| v[1] & XEMBED_MAPPED != 0)
    }

    fn title(&self, icon: Window) -> String {
        let read = |atom: u32, kind: u32| {
            self.x
                .get_property(false, icon, atom, kind, 0, 1024)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.value).into_owned())
                .filter(|s| !s.is_empty())
        };
        read(self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING)
            .or_else(|| read(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))
            .unwrap_or_default()
    }

    fn bus(&self, icon: Window) -> Option<Bus> {
        self.icons.get(&icon).and_then(|i| i.bus.clone())
    }

    async fn follow_mapped(&mut self, icon: Window) {
        let mapped = self.xembed_info(icon);
        let _ = if mapped {
            self.x.map_window(icon)
        } else {
            self.x.unmap_window(icon)
        };
        let _ = self.x.flush();
        if let Some(bus) = self.bus(icon) {
            item::update(&bus, |item| Changed {
                status: std::mem::replace(&mut item.shown, mapped) != mapped,
                ..Changed::default()
            })
            .await;
        }
    }

    /// Reads the icon's pixels and sends them on if they changed.
    async fn grab(&mut self, window: Window) {
        let Some(icon) = self.icons.get_mut(&window) else {
            return;
        };
        icon.grab_due = false;
        let Some(bus) = icon.bus.clone() else {
            return;
        };
        let x = &self.x;
        let Some(geometry) = x.get_geometry(window).ok().and_then(|c| c.reply().ok()) else {
            return;
        };
        let image = x
            .get_image(
                ImageFormat::Z_PIXMAP,
                window,
                0,
                0,
                geometry.width,
                geometry.height,
                !0,
            )
            .ok()
            .and_then(|c| c.reply().ok());
        let Some(image) = image else {
            debug!(icon = format!("{window:#x}"), "an icon could not be read");
            return;
        };
        let pixmap = pixels::to_pixmap(
            &image.data,
            usize::from(geometry.width),
            usize::from(geometry.height),
            image.depth,
        );
        if pixmap.is_none() {
            return;
        }
        item::update(&bus, |item| {
            let icon = item.pixmap != pixmap;
            item.pixmap = pixmap;
            Changed {
                icon,
                ..Changed::default()
            }
        })
        .await;
    }

    async fn register_all(&self) {
        for icon in self.icons.values() {
            if let Some(bus) = &icon.bus
                && let Err(err) = item::register(bus).await
            {
                warn!("an icon did not register again: {err}");
            }
        }
    }

    /// Presses `button` on the icon at (x, y) on the root. The container is put under that
    /// point and the press is sent to the icon as an event: rootless Xwayland gives XTest's
    /// pointer only to the window under the Wayland pointer, which the icon never is.
    fn press(&mut self, window: Window, button: u8, times: u8, x: i32, y: i32) {
        let Some(icon) = self.icons.get_mut(&window) else {
            return;
        };
        if x >= 0 && y >= 0 {
            icon.at = (x, y);
        }
        let (x, y) = icon.at;
        let half = i32::from(SIZE / 2);
        let conn = &self.x;
        let pressed = (|| -> XResult<()> {
            conn.configure_window(
                icon.container,
                &ConfigureWindowAux::new()
                    .x(x - half)
                    .y(y - half)
                    .stack_mode(StackMode::ABOVE),
            )?;
            for _ in 0..times.max(1) {
                click(conn, self.root, window, button, (x, y), (half, half))?;
            }
            conn.get_input_focus()?.reply()?;
            Ok(())
        })();
        match pressed {
            Ok(()) => debug!(icon = format!("{window:#x}"), button, x, y, "pressed"),
            Err(err) => warn!("a press did not reach the icon: {err}"),
        }
    }

    /// Closes a program's menu with a left click at (x, y) on the root, outside it, sent
    /// to the menu: the program never sees presses on the compositor's own surfaces.
    fn dismiss(&mut self, window: Window, x: i32, y: i32) {
        let conn = &self.x;
        let sent = (|| -> XResult<()> {
            let at = conn
                .translate_coordinates(self.root, window, x as i16, y as i16)?
                .reply()?;
            let inside = (i32::from(at.dst_x), i32::from(at.dst_y));
            click(conn, self.root, window, 1, (x, y), inside)?;
            conn.get_input_focus()?.reply()?;
            Ok(())
        })();
        match sent {
            Ok(()) => debug!(menu = format!("{window:#x}"), x, y, "dismissed"),
            Err(err) => warn!("a menu was not dismissed: {err}"),
        }
    }

    async fn forget(&mut self, window: Window) {
        let Some(icon) = self.icons.remove(&window) else {
            return;
        };
        let _ = self.x.damage_destroy(icon.damage);
        // An icon still inside goes back to the root, unmapped, rather than with its container.
        let _ = self.x.unmap_window(window);
        let _ = self.x.reparent_window(window, self.root, 0, 0);
        let _ = self.x.change_save_set(SetMode::DELETE, window);
        let _ = self.x.destroy_window(icon.container);
        let _ = self.x.flush();
        if let Some(bus) = icon.bus {
            let _ = bus.close().await;
        }
        info!(icon = format!("{window:#x}"), "an icon left");
    }
}

/// A press and release of `button` sent to `window`, at `root` on the root and `inside` the
/// window.
fn click(
    conn: &RustConnection,
    root_window: Window,
    window: Window,
    button: u8,
    root: (i32, i32),
    inside: (i32, i32),
) -> XResult<()> {
    let held = KeyButMask::from(0x80u16 << button);
    for (kind, state) in [
        (BUTTON_PRESS_EVENT, KeyButMask::default()),
        (BUTTON_RELEASE_EVENT, held),
    ] {
        let event = ButtonPressEvent {
            response_type: kind,
            detail: button,
            sequence: 0,
            time: CURRENT_TIME,
            root: root_window,
            event: window,
            child: NONE,
            root_x: root.0 as i16,
            root_y: root.1 as i16,
            event_x: inside.0 as i16,
            event_y: inside.1 as i16,
            state,
            same_screen: true,
        };
        conn.send_event(false, window, EventMask::NO_EVENT, event)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Msg, command};

    #[test]
    fn a_dismiss_line_names_a_window_and_a_point() {
        assert!(matches!(
            command("dismiss 4194305 -1 120"),
            Some(Msg::Dismiss {
                window: 4194305,
                x: -1,
                y: 120
            })
        ));
        assert!(command("dismiss 1 2").is_none());
        assert!(command("dismiss 1 2 3 4").is_none());
        assert!(command("press 1 2 3").is_none());
    }
}

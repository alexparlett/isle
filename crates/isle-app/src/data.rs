//! The app's `wl_data_device`, on a thread and queue of its own beside winit's: the selection
//! in any type an app offers (files as `text/uri-list` and `x-special/gnome-copied-files`,
//! text as `text/plain`), and drags out of and onto the app's windows (`p15-files.md`
//! choice 5). winit reports neither; smithay-clipboard carried text alone. Its thread also
//! hears whether each window is shown (`isle_visibility_v1`), which winit drops.

use std::{
    io::{Read, Write},
    os::fd::OwnedFd,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use freya::{
    clipboard::ClipboardFuture,
    prelude::{DataFormat, DataValue, TransferData},
};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use smithay_client_toolkit::{
    data_device_manager::{
        DataDeviceManagerState, WritePipe,
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::{CopyPasteSource, DataSourceHandler, DragSource},
    },
    delegate_data_device, delegate_pointer, delegate_registry, delegate_seat,
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
};
use wayland_backend::client::Backend;

use crate::wayland::isle_titlebar::{
    isle_drag_v1::{self, IsleDragV1},
    isle_titlebar_manager_v1::IsleTitlebarManagerV1,
    isle_visibility_v1::{self, IsleVisibilityV1},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::registry_queue_init,
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_data_device::WlDataDevice,
        wl_data_device_manager::DndAction,
        wl_data_source::WlDataSource,
        wl_keyboard::{self, WlKeyboard},
        wl_pointer::WlPointer,
        wl_seat::WlSeat,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};

/// What one item of the selection or a drag holds, in each type it is offered as.
pub type Contents = Vec<(String, Vec<u8>)>;

/// What a drag carries under the pointer: premultiplied ARGB8888 pixels (B, G, R, A in
/// memory), `scale` buffer pixels to a logical one, and the logical point the pointer holds.
#[derive(Clone, Debug, PartialEq)]
pub struct DragImage {
    pub width: u32,
    pub height: u32,
    pub scale: i32,
    pub hold: (i32, i32),
    pub pixels: Vec<u8>,
}

/// A drag over one of the app's windows, by its surface's protocol id.
#[derive(Clone, Debug, PartialEq)]
pub enum DragEvent {
    Enter { surface: u32, x: f64, y: f64, types: Vec<String> },
    Motion { surface: u32, x: f64, y: f64 },
    /// The wheel turned during the drag: in wheel steps when `steps`, else in points;
    /// positive is down and right.
    Axis { surface: u32, x: f64, y: f64, dx: f64, dy: f64, steps: bool },
    Leave { surface: u32 },
    /// Dropped: what it carried in the type asked for, and whether it was this app's own.
    Drop { surface: u32, x: f64, y: f64, data: Vec<u8>, own: bool, action: Action },
    /// A drag from this app ended, dropped or not.
    Ended { dropped: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Copy,
    Move,
}

/// How a secret selection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretEnd {
    /// Another copy, this app's or another's, took the selection.
    Replaced,
    /// The app withdrew it.
    Withdrawn,
}

/// What the selection offers: contents at hand, or being made, empty when that failed.
enum Offered {
    Now(Contents),
    Later(Arc<OnceLock<Contents>>),
}

impl Offered {
    /// The bytes of the first of `types` it has; waits for contents still being made.
    fn find(&self, types: &[String]) -> impl FnOnce() -> Option<(String, Vec<u8>)> + Send + 'static {
        let pick = {
            let types = types.to_vec();
            move |contents: &Contents| types.iter().find_map(|t| contents.iter().find(|(c, _)| c == t).cloned())
        };
        let (now, later) = match self {
            Offered::Now(contents) => (pick(contents), None),
            Offered::Later(making) => (None, Some(making.clone())),
        };
        move || later.map_or(now, |making| pick(making.wait()))
    }
}

enum Ask {
    SetSelection(Contents),
    /// A selection of these types whose contents are still being made.
    SetLater(Vec<String>, Arc<OnceLock<Contents>>),
    /// Answers once the selection has been read by another client, or there is none to read.
    Settle(mpsc::Sender<()>),
    /// A selection whose contents are zeroed when it ends, and which says how it ended.
    SetSecret(Contents, futures_channel::oneshot::Sender<SecretEnd>),
    /// Ends the secret selection, if it is still the selection.
    WithdrawSecret,
    ReadSelection(Vec<String>, mpsc::Sender<Option<(String, Vec<u8>)>>),
    StartDrag { surface: u32, contents: Contents, image: Option<DragImage> },
    /// The drop target's type of choice for drags onto the app.
    Accept(Vec<String>),
    /// What a drop where the pointer is now would do, as the app sees it.
    Prefer(Action),
    /// Tells the app whether the window of this surface is shown.
    WatchShown(WlSurface),
}

/// A window's surface by its protocol id, and whether it is shown.
pub type ShownEvent = (u32, bool);

struct Inner {
    asks: mpsc::Sender<Ask>,
    wake: OwnedFd,
}

/// The app's data device; one per app.
#[derive(Clone)]
pub struct Data(Arc<Inner>);

impl Data {
    /// Starts the thread on winit's display; `None` off Wayland or without a data device.
    ///
    /// # Safety
    /// `display` is a live `wl_display` that outlives the app.
    pub unsafe fn start(
        display: *mut std::ffi::c_void,
    ) -> Option<(Data, UnboundedReceiver<DragEvent>, UnboundedReceiver<ShownEvent>)> {
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let conn = Connection::from_backend(backend);
        let (globals, queue): (_, EventQueue<State>) = registry_queue_init(&conn).ok()?;
        let qh = queue.handle();
        let manager = DataDeviceManagerState::bind(&globals, &qh).ok()?;
        let (events, rx) = unbounded();
        let (shown, shown_rx) = unbounded();
        let titlebars = globals.bind::<IsleTitlebarManagerV1, _, _>(&qh, 4..=5, ()).ok();
        let compositor = globals.bind::<WlCompositor, _, _>(&qh, 1..=6, ()).ok();
        let shm = globals.bind::<WlShm, _, _>(&qh, 1..=1, ()).ok();
        let state = State {
            titlebars,
            compositor,
            shm,
            icon: None,
            shown,
            registry: RegistryState::new(&globals),
            seats: SeatState::new(&globals, &qh),
            manager,
            device: None,
            pointer: None,
            keyboard: None,
            serial: 0,
            press: None,
            selection: None,
            read: false,
            writing: Arc::default(),
            settling: Vec::new(),
            secret: None,
            drag: None,
            accepts: Vec::new(),
            prefer: DndAction::Copy,
            events,
            dragging_own: false,
        };
        let (asks, asked) = mpsc::channel();
        let wake = rustix::event::eventfd(0, rustix::event::EventfdFlags::CLOEXEC | rustix::event::EventfdFlags::NONBLOCK).ok()?;
        let wake_read = wake.try_clone().ok()?;
        std::thread::Builder::new()
            .name("isle-app-data".into())
            .spawn(move || run(conn, queue, state, asked, wake_read))
            .ok()?;
        Some((Data(Arc::new(Inner { asks, wake })), rx, shown_rx))
    }

    /// Reports whether `surface`'s window is shown, on the receiver `start` gave.
    pub fn watch_shown(&self, surface: WlSurface) {
        self.ask(Ask::WatchShown(surface));
    }

    fn ask(&self, ask: Ask) {
        let _ = self.0.asks.send(ask);
        let _ = rustix::io::write(&self.0.wake, &1u64.to_ne_bytes());
    }

    /// Makes `contents` the selection, as the last key or click allows.
    pub fn set_selection(&self, contents: Contents) {
        self.ask(Ask::SetSelection(contents));
    }

    /// Makes the selection now, as the last key or click allows, with contents of `types` that
    /// `make` returns from a thread of its own.
    pub fn set_selection_later(&self, types: Vec<String>, make: impl FnOnce() -> Option<Contents> + Send + 'static) {
        let making = Arc::new(OnceLock::new());
        self.ask(Ask::SetLater(types, making.clone()));
        std::thread::spawn(move || {
            // A panic in `make` must not leave a reader waiting.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make));
            let _ = making.set(made.ok().flatten().unwrap_or_default());
        });
    }

    /// Waits until the compositor has read a selection just made, which goes with the app
    /// otherwise: at most `ASKED` for it to ask and `SETTLE` in all.
    pub fn settle(&self) {
        let (tx, rx) = mpsc::channel();
        self.ask(Ask::Settle(tx));
        let _ = rx.recv_timeout(SETTLE);
    }

    /// Makes `contents` the selection as a secret: zeroed when it ends, and the receiver
    /// says whether it was replaced or withdrawn.
    pub fn set_secret_selection(&self, contents: Contents) -> futures_channel::oneshot::Receiver<SecretEnd> {
        let (tx, rx) = futures_channel::oneshot::channel();
        self.ask(Ask::SetSecret(contents, tx));
        rx
    }

    /// Withdraws the secret selection; the compositor then clears the selection.
    pub fn withdraw_secret(&self) {
        self.ask(Ask::WithdrawSecret);
    }

    /// The selection in the first of `types` it is offered as; waits at most a second.
    pub fn read_selection(&self, types: &[&str]) -> Option<(String, Vec<u8>)> {
        let (tx, rx) = mpsc::channel();
        self.ask(Ask::ReadSelection(types.iter().map(|t| t.to_string()).collect(), tx));
        rx.recv_timeout(Duration::from_secs(1)).ok().flatten()
    }

    /// Starts a drag of `contents` from the surface the button was pressed in, with `image`
    /// under the pointer.
    pub fn start_drag(&self, surface: u32, contents: Contents, image: Option<DragImage>) {
        self.ask(Ask::StartDrag { surface, contents, image });
    }

    /// The types the app takes in a drop, in order of preference; none until it says.
    pub fn accept(&self, types: Vec<String>) {
        self.ask(Ask::Accept(types));
    }

    /// Whether a drop where the pointer is now would copy or move; the compositor has the
    /// last word, with ⌥ and ⌘.
    pub fn prefer(&self, action: Action) {
        self.ask(Ask::Prefer(action));
    }
}

/// How long an app that quits waits for its copy to be asked for, and to be read.
const ASKED: Duration = Duration::from_millis(250);
const SETTLE: Duration = Duration::from_secs(3);

struct State {
    /// The compositor's manager, at the version with visibility; none on another compositor.
    titlebars: Option<IsleTitlebarManagerV1>,
    /// For a drag's image.
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    /// The drag's image while it is dragged.
    icon: Option<(WlSurface, WlBuffer)>,
    shown: UnboundedSender<ShownEvent>,
    registry: RegistryState,
    seats: SeatState,
    manager: DataDeviceManagerState,
    device: Option<DataDevice>,
    pointer: Option<WlPointer>,
    keyboard: Option<WlKeyboard>,
    /// The latest input serial, for setting the selection.
    serial: u32,
    /// The last button press: its serial and surface, for starting a drag.
    press: Option<(u32, WlSurface)>,
    selection: Option<(CopyPasteSource, Offered)>,
    /// The selection was asked for by another client.
    read: bool,
    /// Writes of it still going.
    writing: Arc<AtomicUsize>,
    settling: Vec<(Instant, mpsc::Sender<()>)>,
    /// Set while the selection is a secret.
    secret: Option<futures_channel::oneshot::Sender<SecretEnd>>,
    drag: Option<(DragSource, Contents)>,
    accepts: Vec<String>,
    /// The action a drop on the app would take now.
    prefer: DndAction,
    events: UnboundedSender<DragEvent>,
    /// The drag over the app is its own.
    dragging_own: bool,
}

fn run(conn: Connection, mut queue: EventQueue<State>, mut state: State, asked: mpsc::Receiver<Ask>, wake: OwnedFd) {
    let qh = queue.handle();
    serve(&conn, &mut queue, &qh, &mut state, &asked, &wake);
    // The connection failed because winit has closed the display it borrows; destroying the
    // proxies now would write through the freed `wl_display`.
    std::mem::forget((state, qh, queue, conn));
}

fn serve(conn: &Connection, queue: &mut EventQueue<State>, qh: &QueueHandle<State>, state: &mut State, asked: &mpsc::Receiver<Ask>, wake: &OwnedFd) {
    loop {
        if queue.dispatch_pending(state).is_err() {
            return;
        }
        let _ = conn.flush();
        state.settle();
        let Some(guard) = queue.prepare_read() else { continue };
        let fd = guard.connection_fd();
        let mut fds = [
            rustix::event::PollFd::new(&fd, rustix::event::PollFlags::IN),
            rustix::event::PollFd::new(wake, rustix::event::PollFlags::IN),
        ];
        // A write's end wakes nothing, so it is looked for while someone waits on it.
        let look = rustix::event::Timespec { tv_sec: 0, tv_nsec: 5_000_000 };
        if rustix::event::poll(&mut fds, (!state.settling.is_empty()).then_some(&look)).is_err() {
            continue;
        }
        let (wayland, woken) = (!fds[0].revents().is_empty(), !fds[1].revents().is_empty());
        drop(fds);
        if wayland {
            if guard.read().is_err() {
                return;
            }
        } else {
            drop(guard);
        }
        if woken {
            let mut buf = [0u8; 8];
            let _ = rustix::io::read(wake, &mut buf);
            while let Ok(ask) = asked.try_recv() {
                state.handle(conn, qh, ask);
            }
        }
    }
}

/// Reads a pipe to its end on a thread of its own, giving up after a second.
fn read_pipe(mut pipe: impl Read + Send + 'static) -> Option<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = tx.send(pipe.read_to_end(&mut data).ok().map(|_| data));
    });
    rx.recv_timeout(Duration::from_secs(1)).ok().flatten()
}

impl State {
    fn handle(&mut self, conn: &Connection, qh: &QueueHandle<Self>, ask: Ask) {
        if let Ask::WatchShown(surface) = ask {
            if let Some(manager) = &self.titlebars {
                manager.get_visibility(&surface, qh, surface.id().protocol_id());
                if manager.version() >= 5 {
                    manager.get_drag(&surface, qh, surface.id().protocol_id());
                }
            }
            return;
        }
        // Kept whether or not the device is there yet: it comes with the seat.
        match ask {
            Ask::Accept(types) => {
                self.accepts = types;
                return;
            }
            Ask::Prefer(action) => {
                self.prefer = if action == Action::Move { DndAction::Move } else { DndAction::Copy };
                self.offer_actions();
                return;
            }
            _ => {}
        }
        if let Ask::WithdrawSecret = ask {
            self.end_secret(SecretEnd::Withdrawn);
            let _ = conn.flush();
            return;
        }
        if let Ask::Settle(done) = ask {
            self.settling.push((Instant::now(), done));
            return;
        }
        if matches!(ask, Ask::SetSelection(_) | Ask::SetLater(..) | Ask::SetSecret(..)) {
            self.end_secret(SecretEnd::Replaced);
        }
        let Some(device) = &self.device else { return };
        match ask {
            Ask::SetSelection(contents) => {
                let source = self.manager.create_copy_paste_source(qh, contents.iter().map(|(t, _)| t.clone()));
                source.set_selection(device, self.serial);
                self.selection = Some((source, Offered::Now(contents)));
                self.read = false;
            }
            Ask::SetLater(types, making) => {
                let source = self.manager.create_copy_paste_source(qh, types);
                source.set_selection(device, self.serial);
                self.selection = Some((source, Offered::Later(making)));
                self.read = false;
            }
            Ask::SetSecret(contents, ended) => {
                let source = self.manager.create_copy_paste_source(qh, contents.iter().map(|(t, _)| t.clone()));
                source.set_selection(device, self.serial);
                self.selection = Some((source, Offered::Now(contents)));
                self.secret = Some(ended);
            }
            Ask::WithdrawSecret | Ask::Settle(_) => {}
            Ask::ReadSelection(types, reply) => {
                if let Some((_, offered)) = &self.selection {
                    let find = offered.find(&types);
                    std::thread::spawn(move || {
                        let _ = reply.send(find());
                    });
                    return;
                }
                let Some(offer) = device.data().selection_offer() else {
                    let _ = reply.send(None);
                    return;
                };
                let offered = offer.with_mime_types(|m| m.to_vec());
                let Some(kind) = types.iter().find(|t| offered.contains(t)).cloned() else {
                    let _ = reply.send(None);
                    return;
                };
                match offer.receive(kind.clone()) {
                    Ok(pipe) => {
                        let _ = conn.flush();
                        std::thread::spawn(move || {
                            let _ = reply.send(read_pipe(pipe).map(|d| (kind, d)));
                        });
                    }
                    Err(_) => {
                        let _ = reply.send(None);
                    }
                }
            }
            Ask::StartDrag { surface, contents, image } => {
                // A drag starts from the surface its button went down in.
                let Some((serial, origin)) = self.press.clone().filter(|(_, s)| s.id().protocol_id() == surface) else {
                    return;
                };
                let source = self.manager.create_drag_and_drop_source(qh, contents.iter().map(|(t, _)| t.clone()), DndAction::Copy | DndAction::Move);
                if let Some((surface, buffer)) = self.icon.take() {
                    surface.destroy();
                    buffer.destroy();
                }
                let icon = image.and_then(|image| self.icon_surface(qh, image));
                source.start_drag(device, &origin, icon.as_ref().map(|(s, _)| s), serial);
                self.icon = icon;
                self.dragging_own = true;
                self.drag = Some((source, contents));
            }
            Ask::Accept(_) | Ask::Prefer(_) => {}
            Ask::WatchShown(_) => {}
        }
    }

    /// Answers whoever waits for the selection to be read, once it is; a secret is not kept
    /// past its app.
    fn settle(&mut self) {
        let unread = self.selection.is_some() && self.secret.is_none() && !self.read;
        let writing = self.writing.load(Ordering::Acquire) > 0;
        self.settling.retain(|(since, done)| {
            let wait = writing || (unread && since.elapsed() < ASKED);
            if !wait {
                let _ = done.send(());
            }
            wait
        });
    }

    /// Zeroes and drops a secret selection, which destroys its source, and says how it ended.
    fn end_secret(&mut self, end: SecretEnd) {
        let Some(ended) = self.secret.take() else { return };
        if let Some((_, Offered::Now(mut contents))) = self.selection.take() {
            for (_, data) in &mut contents {
                zeroize::Zeroize::zeroize(data);
            }
        }
        let _ = ended.send(end);
    }

    /// A surface showing `image`, offset so the pointer holds it at `image.hold`.
    fn icon_surface(&self, qh: &QueueHandle<Self>, image: DragImage) -> Option<(WlSurface, WlBuffer)> {
        let (compositor, shm) = (self.compositor.as_ref()?, self.shm.as_ref()?);
        let (width, height) = (i32::try_from(image.width).ok()?, i32::try_from(image.height).ok()?);
        let stride = width.checked_mul(4)?;
        let len = stride.checked_mul(height)?;
        if width == 0 || height == 0 || image.pixels.len() != len as usize {
            return None;
        }
        let fd = rustix::fs::memfd_create("isle-drag-image", rustix::fs::MemfdFlags::CLOEXEC).ok()?;
        let mut file = std::fs::File::from(fd);
        file.write_all(&image.pixels).ok()?;
        let pool = shm.create_pool(std::os::fd::AsFd::as_fd(&file), len, qh, ());
        let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
        pool.destroy();
        let surface = compositor.create_surface(qh, ());
        surface.set_buffer_scale(image.scale.max(1));
        let (x, y) = (-image.hold.0, -image.hold.1);
        // From version 5 an offset is its own request; before it, attach carries it.
        if surface.version() >= 5 {
            surface.attach(Some(&buffer), 0, 0);
            surface.offset(x, y);
        } else {
            surface.attach(Some(&buffer), x, y);
        }
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        Some((surface, buffer))
    }

    fn end_icon(&mut self) {
        if let Some((surface, buffer)) = self.icon.take() {
            surface.destroy();
            buffer.destroy();
        }
    }

    fn send(&self, event: DragEvent) {
        let _ = self.events.unbounded_send(event);
    }

    /// The current drag's actions, when the app takes what it carries.
    fn offer_actions(&self) {
        if let Some(offer) = self.device.as_ref().and_then(|d| d.data().drag_offer())
            && self.offer_type(&offer).is_some()
        {
            offer.set_actions(DndAction::Copy | DndAction::Move, self.prefer);
        }
    }

    fn offer_type(&self, offer: &DragOffer) -> Option<String> {
        let offered = offer.with_mime_types(|m| m.to_vec());
        self.accepts.iter().find(|t| offered.contains(t)).cloned()
    }
}

impl DataDeviceHandler for State {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice, x: f64, y: f64, surface: &WlSurface) {
        let Some(offer) = self.device.as_ref().filter(|d| d.inner() == device).and_then(|d| d.data().drag_offer()) else {
            return;
        };
        let kind = self.offer_type(&offer);
        offer.accept_mime_type(offer.serial, kind.clone());
        if kind.is_some() {
            offer.set_actions(DndAction::Copy | DndAction::Move, self.prefer);
        }
        self.send(DragEvent::Enter {
            surface: surface.id().protocol_id(),
            x,
            y,
            types: offer.with_mime_types(|m| m.to_vec()),
        });
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        let surface = self
            .device
            .as_ref()
            .filter(|d| d.inner() == device)
            .and_then(|d| d.data().drag_offer())
            .map(|o| o.surface.id().protocol_id())
            .unwrap_or(0);
        self.prefer = DndAction::Copy;
        self.send(DragEvent::Leave { surface });
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice, x: f64, y: f64) {
        // Offered again on each move, so ⌥ or ⌘ pressed during the drag counts.
        self.offer_actions();
        if let Some(offer) = self.device.as_ref().filter(|d| d.inner() == device).and_then(|d| d.data().drag_offer()) {
            self.send(DragEvent::Motion { surface: offer.surface.id().protocol_id(), x, y });
        }
    }

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, conn: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        let Some(offer) = self.device.as_ref().filter(|d| d.inner() == device).and_then(|d| d.data().drag_offer()) else {
            return;
        };
        let surface = offer.surface.id().protocol_id();
        let (x, y) = (offer.x, offer.y);
        let action = if offer.selected_action == DndAction::Move { Action::Move } else { Action::Copy };
        let own = self.dragging_own;
        // A drop of the app's own drag is read from what it offered; reading the pipe here
        // would wait on this thread's own answer.
        if own && let Some((_, contents)) = &self.drag {
            let data = self
                .accepts
                .iter()
                .find_map(|t| contents.iter().find(|(c, _)| c == t).map(|(_, d)| d.clone()))
                .unwrap_or_default();
            offer.finish();
            offer.destroy();
            self.send(DragEvent::Drop { surface, x, y, data, own, action });
            return;
        }
        let Some(kind) = self.offer_type(&offer) else {
            offer.destroy();
            return;
        };
        let Ok(pipe) = offer.receive(kind) else { return };
        let _ = conn.flush();
        let events = self.events.clone();
        let data = read_pipe(pipe).unwrap_or_default();
        offer.finish();
        offer.destroy();
        let _ = events.unbounded_send(DragEvent::Drop { surface, x, y, data, own, action });
    }
}

impl DataOfferHandler for State {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}

impl DataSourceHandler for State {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}

    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource, mime: String, mut pipe: WritePipe) {
        if let Some((_, offered)) = self.selection.as_ref().filter(|(s, _)| s.inner() == source) {
            let find = offered.find(&[mime]);
            let writing = self.writing.clone();
            writing.fetch_add(1, Ordering::AcqRel);
            self.read = true;
            std::thread::spawn(move || {
                if let Some((_, mut data)) = find() {
                    let _ = pipe.write_all(&data);
                    zeroize::Zeroize::zeroize(&mut data);
                }
                drop(pipe);
                writing.fetch_sub(1, Ordering::AcqRel);
            });
            return;
        }
        let dragged = self
            .drag
            .as_ref()
            .filter(|(s, _)| s.inner() == source)
            .and_then(|(_, c)| c.iter().find(|(t, _)| *t == mime).map(|(_, d)| d.clone()));
        if let Some(mut data) = dragged {
            std::thread::spawn(move || {
                let _ = pipe.write_all(&data);
                zeroize::Zeroize::zeroize(&mut data);
            });
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if self.selection.as_ref().is_some_and(|(s, _)| s.inner() == source) {
            if self.secret.is_some() {
                self.end_secret(SecretEnd::Replaced);
            }
            self.selection = None;
        }
        if self.drag.as_ref().is_some_and(|(s, _)| s.inner() == source) {
            self.drag = None;
            self.dragging_own = false;
            self.end_icon();
            self.send(DragEvent::Ended { dropped: false });
        }
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        if self.drag.as_ref().is_some_and(|(s, _)| s.inner() == source) {
            self.drag = None;
            self.dragging_own = false;
            self.end_icon();
            self.send(DragEvent::Ended { dropped: true });
        }
    }

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat) {
        if self.device.is_none() {
            self.device = Some(self.manager.get_data_device(qh, &seat));
        }
    }

    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat, capability: Capability) {
        if self.device.is_none() {
            self.device = Some(self.manager.get_data_device(qh, &seat));
        }
        match capability {
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self.seats.get_pointer(qh, &seat).ok();
            }
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            _ => {}
        }
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl PointerHandler for State {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for event in events {
            match event.kind {
                PointerEventKind::Press { serial, .. } => {
                    self.serial = serial;
                    self.press = Some((serial, event.surface.clone()));
                }
                PointerEventKind::Enter { serial } | PointerEventKind::Release { serial, .. } => self.serial = serial,
                _ => {}
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(state: &mut Self, _: &WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Enter { serial, .. } | wl_keyboard::Event::Key { serial, .. } => state.serial = serial,
            _ => {}
        }
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![SeatState];
}

impl Dispatch<IsleVisibilityV1, u32> for State {
    fn event(state: &mut Self, _: &IsleVisibilityV1, event: isle_visibility_v1::Event, surface: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let isle_visibility_v1::Event::Shown { shown } = event;
        let _ = state.shown.unbounded_send((*surface, shown != 0));
    }
}

impl Dispatch<IsleDragV1, u32> for State {
    fn event(state: &mut Self, _: &IsleDragV1, event: isle_drag_v1::Event, surface: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let isle_drag_v1::Event::Axis { x, y, horizontal, vertical, steps } = event;
        state.send(DragEvent::Axis { surface: *surface, x, y, dx: horizontal, dy: vertical, steps: steps != 0 });
    }
}

wayland_client::delegate_noop!(State: ignore IsleTitlebarManagerV1);
wayland_client::delegate_noop!(State: WlCompositor);
wayland_client::delegate_noop!(State: ignore WlShm);
wayland_client::delegate_noop!(State: WlShmPool);
wayland_client::delegate_noop!(State: ignore WlBuffer);
wayland_client::delegate_noop!(State: ignore WlSurface);

delegate_registry!(State);
delegate_seat!(State);
delegate_pointer!(State);
delegate_data_device!(State);

/// The selection through the data device for Freya's fields: text, and other formats as bytes.
pub struct Clipboard(pub Data);

const TEXT_TYPES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

impl freya::clipboard::ClipboardProvider for Clipboard {
    fn get(&self, format: DataFormat) -> ClipboardFuture<DataValue> {
        use freya::clipboard::ClipboardError;
        let value = match format {
            DataFormat::Text => self
                .0
                .read_selection(&TEXT_TYPES)
                .and_then(|(_, data)| String::from_utf8(data).ok())
                .map(DataValue::Text)
                .ok_or(ClipboardError::FailedToRead),
            DataFormat::Files => Err(ClipboardError::UnsupportedFormat),
            other => self
                .0
                .read_selection(&[other.mime_type()])
                .map(|(_, data)| DataValue::Bytes(data))
                .ok_or(ClipboardError::FailedToRead),
        };
        Box::pin(std::future::ready(value))
    }

    fn set(&self, data: TransferData) -> ClipboardFuture<()> {
        let mut contents = Vec::new();
        for (format, value) in data.formats {
            match (format, value) {
                (DataFormat::Text, DataValue::Text(text)) => {
                    let bytes = text.into_bytes();
                    contents.extend(TEXT_TYPES.iter().map(|t| (t.to_string(), bytes.clone())));
                }
                (format, DataValue::Bytes(bytes)) if format != DataFormat::Files => {
                    contents.push((format.mime_type().to_owned(), bytes));
                }
                _ => {}
            }
        }
        let result = if contents.is_empty() {
            Err(freya::clipboard::ClipboardError::UnsupportedFormat)
        } else {
            self.0.set_selection(contents);
            Ok(())
        };
        Box::pin(std::future::ready(result))
    }
}

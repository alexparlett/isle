//! One of an app's windows: its configuration, the contexts its tree reads, its own menu bar
//! and Wayland extras, and its commands.

use std::{cell::RefCell, rc::Rc};

use freya::prelude::*;
use isle_ui::GlassShapes;
use tracing::warn;

use crate::{
    Blurs, Chrome, SessionBus, Table, commands,
    hub::{AppHandle, Inbound, WindowKey},
    wayland::Extras,
};

/// A window an app opens.
#[derive(Clone, Debug)]
pub struct WindowSpec {
    pub title: String,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
    /// The largest it grows to; a filled or tiled window takes this, centred.
    pub max_size: Option<(f64, f64)>,
    /// The lights' group from the window's top leading corner, in points, drawn by the
    /// compositor over the app's own toolbar; `None` keeps the compositor's title bar.
    pub lights: Option<(f64, f64)>,
    /// The window's box the compositor blurs behind, from its top leading corner, in points.
    pub backdrop: Option<(f64, f64, f64, f64)>,
    /// The activation token the launch that asked for it carried.
    pub token: Option<String>,
    /// Another app's window, by its xdg-foreign handle, this one is a modal child of.
    pub parent: Option<String>,
    /// The caller it floats over without taking the keyboard, as Quick Look does.
    pub float: Option<Float>,
    /// It opens full screen.
    pub full_screen: bool,
}

/// What a window floats over (`isle_float_v1`).
#[derive(Clone, Debug, PartialEq)]
pub struct Float {
    /// An xdg-foreign handle, or `isle:` and a shell surface's name.
    pub over: String,
    /// It takes the keyboard when it activates itself.
    pub on_request: bool,
    /// It takes the keyboard as an ordinary window: as it maps and on any click into it.
    pub normal: bool,
    /// The rectangle in the caller it opens from.
    pub from: Option<(i32, i32, i32, i32)>,
}

impl WindowSpec {
    pub fn new(title: impl Into<String>, size: (f64, f64), min_size: (f64, f64)) -> Self {
        Self {
            title: title.into(),
            size,
            min_size,
            max_size: None,
            lights: None,
            backdrop: None,
            token: None,
            parent: None,
            float: None,
            full_screen: false,
        }
    }

    pub fn full_screen(mut self, on: bool) -> Self {
        self.full_screen = on;
        self
    }

    pub fn float(mut self, float: Option<Float>) -> Self {
        self.float = float;
        self
    }

    pub fn parent(mut self, handle: Option<String>) -> Self {
        self.parent = handle;
        self
    }

    pub fn lights(mut self, inset: (f64, f64)) -> Self {
        self.lights = Some(inset);
        self
    }

    pub fn max_size(mut self, size: (f64, f64)) -> Self {
        self.max_size = Some(size);
        self
    }

    pub fn backdrop(mut self, rect: (f64, f64, f64, f64)) -> Self {
        self.backdrop = Some(rect);
        self
    }

    pub fn token(mut self, token: Option<String>) -> Self {
        self.token = token;
        self
    }
}

/// A drag over the window: where it is and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct DragOver {
    pub x: f64,
    pub y: f64,
    pub types: Vec<String>,
}

/// A drop on the window, for the app to take.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub x: f64,
    pub y: f64,
    pub data: Vec<u8>,
    /// The app's own drag.
    pub own: bool,
    pub action: crate::data::Action,
}

/// Drags over the window and what was dropped on it.
#[derive(Clone, Copy)]
pub struct Drag {
    pub over: State<Option<DragOver>>,
    pub dropped: State<Vec<Dropped>>,
    /// Counts the ends of the app's own drags.
    pub ended: State<u64>,
}

#[derive(Clone, Copy)]
pub(crate) struct Shown(pub State<bool>);

/// Whether the window can be seen: false while it is minimised, hidden, on a desktop not
/// shown, wholly covered or under the lock. True where the compositor does not say.
pub fn use_shown() -> State<bool> {
    use_consume::<Shown>().0
}

/// The window's drags.
pub fn use_drag() -> Drag {
    use_consume::<Drag>()
}

#[derive(Clone, Copy)]
struct ThisSurface(Option<u32>);

/// The window's surface, for starting a drag from it.
pub fn this_surface() -> Option<u32> {
    use_try_consume::<ThisSurface>().and_then(|s| s.0)
}

/// Moves Freya's pointer during a drag, which reaches the window as the data device's
/// motion rather than as pointer events, so its hover follows the drag.
fn pointer(window: freya::winit::window::WindowId, x: f64, y: f64, name: freya_core::integration::MouseEventName) {
    use freya_core::integration::PlatformEvent;
    send(window, PlatformEvent::Mouse {
        name,
        cursor: (x, y).into(),
        button: None,
        modifiers: Modifiers::empty(),
    });
}

/// Scrolls Freya under a drag, which hears the wheel through `isle_drag_v1` rather than its
/// pointer; the amounts as winit makes them from `wl_pointer.axis`.
fn wheel(window: freya::winit::window::WindowId, x: f64, y: f64, dx: f64, dy: f64, steps: bool) {
    use freya_core::integration::{PlatformEvent, TouchPhase, WheelEventName, WheelSource};
    let (scale, source) = if steps { (WheelSource::LINE_SIZE, WheelSource::Line) } else { (2.0, WheelSource::Pixel) };
    send(window, PlatformEvent::Wheel {
        name: WheelEventName::Wheel,
        scroll: (-dx * scale, -dy * scale).into(),
        cursor: (x, y).into(),
        source,
        timestamp: std::time::Instant::now(),
        phase: TouchPhase::Moved,
    });
}

/// Hands `event` to `window` as if it came from the platform.
fn send(window: freya::winit::window::WindowId, event: freya_core::integration::PlatformEvent) {
    use freya_winit::renderer::{RendererMessage, RendererMessageExt, RendererWindowMessage, RendererWindowPayload};
    let _ = Platform::get().post_callback(move |ctx: &mut RendererContext| {
        ctx.send_renderer_message(RendererMessage::Window(RendererWindowMessage {
            window_id: window,
            payload: RendererWindowPayload::PlatformEvent(event),
        }));
    });
}

/// The window an element is in, as its app knows it.
pub fn this_window() -> WindowKey {
    use_consume::<WindowKey>()
}

pub(crate) struct Frame<A> {
    app: AppHandle,
    key: WindowKey,
    spec: WindowSpec,
    extras: Rc<RefCell<Option<Extras>>>,
    inner: A,
}

impl<A: App + 'static> Frame<A> {
    pub fn config(
        app: AppHandle,
        key: WindowKey,
        spec: WindowSpec,
        extras: Rc<RefCell<Option<Extras>>>,
        inner: A,
    ) -> WindowConfig {
        let id = app.spec().id;
        let gpu = cfg!(feature = "gpu") && std::env::var_os("FREYA_RENDERER").is_some();
        let renderer = if gpu { RendererPreference::Auto } else { RendererPreference::Software };
        let (lights, backdrop, token, parent) = (spec.lights, spec.backdrop, spec.token.clone(), spec.parent.clone());
        let (float, full_screen) = (spec.float.clone(), spec.full_screen);
        let (size, min_size, max_size) = (spec.size, spec.min_size, spec.max_size);
        // winit takes a static title; a window's title is set once and lives as long.
        let title: &'static str = Box::leak(spec.title.clone().into_boxed_str());
        let guarded = app.clone();
        let frame = Frame {
            app,
            key,
            spec,
            extras: extras.clone(),
            inner,
        };
        let mut window = WindowConfig::new_app(frame);
        if let Some((w, h)) = max_size {
            window = window.with_max_size(w, h);
        }
        if backdrop.is_some() {
            window = window.with_background(Color::TRANSPARENT);
        }
        window
            .with_app_id(id)
            .with_title(title)
            .with_size(size.0, size.1)
            .with_min_size(min_size.0, min_size.1)
            .with_renderer(renderer)
            .with_transparency(backdrop.is_some())
            .with_on_close(move |_, _| match guarded.may_close(key) {
                true => CloseDecision::Close,
                false => CloseDecision::KeepOpen,
            })
            .with_window_attributes(move |attributes, _| {
                let attributes = attributes.with_fullscreen(
                    full_screen.then_some(freya::winit::monitor::Fullscreen::Borderless(None)),
                );
                match token {
                    // Replaces Freya's Wayland attributes, so the app id goes in again.
                    Some(token) => {
                        use freya::winit::{platform::wayland::WindowAttributesWayland, window::ActivationToken};
                        attributes.with_platform_attributes(Box::new(
                            WindowAttributesWayland::default()
                                .with_name(id, id)
                                .with_activation_token(ActivationToken::from_raw(token)),
                        ))
                    }
                    None => attributes,
                }
            })
            .with_window_handle(move |window| {
                *extras.borrow_mut() = Extras::connect(window, lights, backdrop, parent.as_deref(), float.as_ref());
                // winit took the first configure's size before the parent was known.
                if parent.is_some() || float.is_some() {
                    let _ = window.request_surface_size(freya::winit::dpi::LogicalSize::new(size.0, size.1).into());
                }
            })
    }
}

/// The path a window's menu bar is served at.
fn menu_path(key: WindowKey) -> String {
    format!("/MenuBar/{}", key.0)
}

impl<A: App + 'static> App for Frame<A> {
    fn render(&self) -> impl IntoElement {
        let app = self.app.clone();
        let key = self.key;
        isle_ui::use_mac_editing();
        use_provide_context(|| app.clone());
        use_provide_context(|| key);
        use_provide_context(|| app.worker());
        use_provide_context(|| SessionBus(app.bus()));
        use_provide_context(|| Chrome(self.extras.clone()));
        use_provide_context(|| {
            let asked = self.spec.backdrop.is_some();
            Blurs(asked && self.extras.borrow().as_ref().is_some_and(|e| e.blurs()))
        });
        use_provide_context(|| GlassShapes {
            draw_tint: true,
            ..Default::default()
        });
        use_provide_context(|| app.0.theme);
        // Freya's tooltip takes Isle's colours, dark or light as the desktop is.
        let isle = app.0.theme;
        let mut freya_theme = use_provide_theme(|| freya_theme_of(&isle.0.peek()));
        use_side_effect(move || freya_theme.set(freya_theme_of(&isle.0.read())));
        // A window's commands are its own; the rest of the desktop's state is the app's.
        let desktop = use_provide_context(|| crate::Desktop {
            commands: State::create(Vec::new()),
            ..app.desktop()
        });
        let table = use_provide_context(|| Table {
            app: State::create(Vec::new()),
        });
        let all = use_memo({
            let spec = app.spec().clone();
            move || {
                // An app's command of a standard one's id takes its place: Files' Undo names the
                // job it undoes.
                let app = table.app.read();
                let mut all: Vec<_> = commands::standard(spec.title, spec.preferences)
                    .into_iter()
                    .map(|c| app.iter().find(|a| a.id == c.id).cloned().unwrap_or(c))
                    .collect();
                all.extend(app.iter().filter(|a| !all.iter().any(|c| c.id == a.id)).cloned().collect::<Vec<_>>());
                all
            }
        });
        let menubar = use_hook(|| {
            let bus = app.bus()?;
            let inbox = app.0.inbox.clone();
            let menubar = isle_menus::export::MenuBar::new(
                Vec::new(),
                std::sync::Arc::new(move |id| {
                    let _ = inbox.unbounded_send(Inbound::Menu(key.0, id));
                }),
            );
            let served = app.worker().spawn({
                let (bus, menubar, path) = (bus.clone(), menubar.clone(), menu_path(key));
                async move { bus.object_server().at(path.as_str(), menubar).await }
            });
            let (extras, path) = (self.extras.clone(), menu_path(key));
            let name = bus.unique_name().map(|n| n.to_string());
            spawn(async move {
                match served.await {
                    Ok(Ok(_)) => {
                        if let (Some(extras), Some(name)) = (extras.borrow().as_ref(), name) {
                            extras.set_menu(&name, &path);
                        }
                    }
                    Ok(Err(err)) => warn!("the menus could not be served: {err}"),
                    Err(err) => warn!("the menus could not be served: {err}"),
                }
            });
            Some((bus, menubar))
        });
        use_side_effect({
            let menubar = menubar.clone();
            let worker = app.worker();
            let title = app.spec().title;
            move || {
                let menus = commands::menus(title, &all.read());
                if let Some((bus, menubar)) = menubar.clone() {
                    worker.spawn(async move {
                        if let Err(err) = menubar.update(&bus, &menu_path(key), menus).await {
                            warn!("the menus could not be updated: {err}");
                        }
                    });
                }
            }
        });
        use_side_effect({
            let inbox = app.0.inbox.clone();
            move || {
                if desktop.writes.read().is_empty() {
                    return;
                }
                let mut queue = desktop.writes;
                for write in std::mem::take(&mut *queue.write()) {
                    let _ = inbox.unbounded_send(Inbound::Write(write));
                }
            }
        });
        let run = Run {
            app: app.clone(),
            key,
            platform: Platform::get(),
            window: Platform::window_id(),
            desktop,
        };
        let drag = use_provide_context(|| Drag {
            over: State::create(None),
            dropped: State::create(Vec::new()),
            ended: State::create(0),
        });
        use_provide_context(|| ThisSurface(self.extras.borrow().as_ref().map(|e| e.surface_id())));
        let menus = use_hook(|| {
            crate::menus::Host::start(self.extras.clone(), app.bus(), app.worker(), format!("/Menus/{}", key.0))
        });
        if let Some(menus) = menus {
            use_provide_context(|| menus.menu_host());
        }
        let shown = use_provide_context(|| Shown(State::create(true))).0;
        use_hook(|| {
            let window = run.window;
            let run = run.clone();
            let (drags, mut incoming) = futures_channel::mpsc::unbounded();
            app.opened(
                key,
                window,
                Rc::new(move |id| {
                    let command = usize::try_from(id - 1)
                        .ok()
                        .and_then(|i| all.peek().get(i).cloned());
                    if let Some(command) = command.filter(|c| c.enabled) {
                        run.chosen(&command);
                    }
                }),
                drags,
                shown,
            );
            // A panel opened on a window that has gone has no one to answer: it closes.
            if self.extras.borrow().as_ref().is_some_and(|e| e.parent_gone()) {
                app.close(key);
            }
            if let Some(extras) = self.extras.borrow().as_ref() {
                app.start_data(extras.display);
                if let Some(data) = app.data() {
                    data.watch_shown(extras.surface());
                }
            }
            spawn(async move {
                use futures_util::StreamExt;
                let (mut over, mut dropped, mut ended) = (drag.over, drag.dropped, drag.ended);
                while let Some(event) = incoming.next().await {
                    use crate::data::DragEvent as E;
                    match event {
                        E::Enter { x, y, types, .. } => {
                            over.set(Some(DragOver { x, y, types }));
                            pointer(window, x, y, freya_core::integration::MouseEventName::MouseMove);
                        }
                        E::Motion { x, y, .. } => {
                            if let Some(o) = over.write().as_mut() {
                                (o.x, o.y) = (x, y);
                            }
                            pointer(window, x, y, freya_core::integration::MouseEventName::MouseMove);
                        }
                        E::Axis { x, y, dx, dy, steps, .. } => wheel(window, x, y, dx, dy, steps),
                        E::Leave { .. } => over.set(None),
                        E::Drop { x, y, data, own, action, .. } => {
                            over.set(None);
                            dropped.write().push(Dropped { x, y, data, own, action });
                        }
                        E::Ended { .. } => *ended.write() += 1,
                    }
                }
            });
        });
        use_drop({
            let app = app.clone();
            move || app.closed(key)
        });
        rect()
            .expanded()
            .on_global_key_down(move |e: Event<KeyboardEventData>| {
                let command = all
                    .peek()
                    .iter()
                    .find(|c| {
                        c.enabled
                            && !c.for_field
                            && c.matches(&e.key, e.code, e.modifiers)
                    })
                    .cloned();
                if let Some(command) = command {
                    run.run(&command.id);
                }
            })
            .child(self.inner.render())
    }
}

/// Carries out commands, from a menu or a key.
#[derive(Clone)]
pub(crate) struct Run {
    app: AppHandle,
    key: WindowKey,
    platform: Platform,
    window: freya::winit::window::WindowId,
    desktop: crate::Desktop,
}

impl Run {
    /// A menu item: one with a chord arrives as its key press, as the key itself would.
    fn chosen(&self, command: &commands::Command) {
        match command.chord {
            Some(chord) => {
                let key = chord.key.key();
                let modifiers = chord.modifiers();
                let window = self.window;
                let _ = self.platform.post_callback(move |ctx: &mut RendererContext| {
                    use freya_winit::renderer::RendererMessageExt;
                    ctx.send_key_press(Some(window), key, Code::Unidentified, modifiers);
                });
            }
            None => self.run(&command.id),
        }
    }

    fn run(&self, id: &str) {
        tracing::info!(id, "command");
        let window = self.window;
        match id {
            "quit" => self.app.quit(),
            "close" => self.app.request_close(self.key),
            "minimise" => self.platform.with_window(window, |w| w.set_minimized(true)),
            "zoom" => self.platform.with_window(window, |w| w.set_maximized(!w.is_maximized())),
            "hide" | "hide-others" | "show-all" => {
                let Some(bus) = self.app.bus() else { return };
                let (me, id) = (self.app.spec().id, id.to_owned());
                self.app.worker().spawn(async move {
                    let Ok(windows) = isle_ipc::windows::WindowsProxy::new(&bus).await else {
                        return;
                    };
                    let apps = windows.apps().await.unwrap_or_default();
                    for app in apps {
                        let mine = app.app == me;
                        let hide = match id.as_str() {
                            "hide" => mine.then_some(true),
                            "hide-others" => (!mine).then_some(true),
                            _ => Some(false),
                        };
                        if let Some(hide) = hide {
                            let _ = windows.set_app_hidden(&app.app, hide).await;
                        }
                    }
                });
            }
            other => {
                let mut commands = self.desktop.commands;
                commands.write().push(other.to_owned());
            }
        }
    }
}

/// Freya's default component theme with the tooltip as `surfaces/conventions.md` draws it.
pub(crate) fn freya_theme_of(theme: &isle_tokens::Theme) -> freya::prelude::Theme {
    use freya::prelude::{Preference, TooltipThemePreference};
    let t = &theme.tokens;
    let mut out = freya::prelude::Theme::default();
    out.set(
        "tooltip",
        TooltipThemePreference {
            background: Preference::Specific(isle_ui::colour(t.colour_window_raised)),
            color: Preference::Specific(isle_ui::colour(t.colour_text)),
            border_fill: Preference::Specific(isle_ui::colour(t.colour_hairline)),
            font_family: Preference::Specific(String::new()),
            font_size: Preference::Specific(t.type_style_callout_size),
            font_weight: Preference::Specific(t.type_style_callout_weight as i32),
        },
    );
    out
}

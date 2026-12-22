//! The shell surface host: Freya trees drawn on the compositor's GL context (B7).

mod a11y;
pub mod banners;
pub mod boundary;
mod blur;
mod element;
mod gl;
mod images;
mod keys;
#[cfg(feature = "probe")]
pub mod gallery;
#[cfg(feature = "probe")]
pub mod probe;
mod surface;
mod warm;
pub mod transition;
pub mod preview;

use std::{
    borrow::Cow,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::Waker,
};

use freya::prelude::{PreferredTheme, State, WritableUtils};
pub use freya_embed;
use freya::prelude::{MouseButton, TouchPhase, WheelSource};
use freya_embed::{
    AppComponent, EmbedConfig, Embedded, Fonts, Gpu, KeyboardEventName, MouseEventName,
    PlatformEvent, WheelEventName,
};
use smithay::{
    backend::renderer::{
        element::{RenderElement, utils::RescaleRenderElement},
        gles::GlesRenderer,
    },
    input::keyboard::{ModifiersState, xkb::Keysym},
    output::Output,
    reexports::calloop::ping::Ping,
    utils::{Logical, Point, Rectangle, Size},
};
pub use surface::{Action, Actions, Here, Layer, Scope, SurfaceDef, WindowAction};
pub mod alert;
pub mod autofill;
pub mod capture;
pub mod chrome;
pub mod dashboard;
pub mod force_quit;
pub mod identify;
pub mod island;
pub mod lock;
pub mod menubar;
pub mod mission;
pub mod osk;
pub mod stage;
pub mod placed_menu;
pub mod prompts;
pub mod spotlight;
pub mod switcher;
pub mod zones;
use surface::{Instance, Root, Shown, Wakeup};
use tracing::{debug, warn};

smithay::backend::renderer::element::render_elements! {
    /// A shell surface as the compositor draws it: its texture, or the glass behind it.
    pub ShellElement<=GlesRenderer>;
    Surface = RescaleRenderElement<element::SurfaceElement>,
    Glass = RescaleRenderElement<blur::GlassElement>,
}

/// A piece of a surface drawn on its own: its rectangle in points from the surface's origin,
/// whether it scales about its centre as the surface opens and closes, and how far from its
/// place it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub rect: Rectangle<f64, Logical>,
    pub scales: bool,
    pub offset: (f64, f64),
}

/// A glass shape of a visible surface, for the compositor to gather what lies behind it.
#[derive(Clone, Debug)]
pub struct GlassRegion {
    instance: u64,
    shape: u64,
    pub layer: Layer,
    /// The surface's name.
    pub surface: &'static str,
    /// Relative to the output.
    rect: Rectangle<f64, Logical>,
}

/// What the compositor tells the shell about one output.
#[derive(Clone)]
pub struct OutputPlace {
    pub output: Output,
    /// The output's box in the global space.
    pub geometry: Rectangle<i32, Logical>,
    pub scale: f64,
}

/// An open placed surface as the capture pick lifts it, relative to its output: the box
/// of what it draws and that box's corner radius, and the box grown by its shadow's room.
#[derive(Clone, Debug)]
pub struct Panel {
    pub name: &'static str,
    pub rect: Rectangle<i32, Logical>,
    pub radius: f32,
    pub shadowed: Rectangle<i32, Logical>,
}

/// A surface as `Shell1` lists it.
#[derive(Clone, Debug)]
pub struct SurfaceInfo {
    pub name: String,
    pub output: String,
    pub open: bool,
    /// Relative to the output, logical.
    pub geometry: Rectangle<i32, Logical>,
    pub panics: u32,
    pub disabled: bool,
    /// Updates run because the surface's waker fired.
    pub wakes: u64,
    /// Times its tree was drawn into its texture.
    pub draws: u64,
    /// Times its glass was blurred, over all its shapes.
    pub glass_runs: u64,
    /// The furthest its glass tint has moved toward tinted to hold the floor, 0 to 1.
    pub glass_floor: f64,
    /// Draw times, CPU and GPU together, in microseconds: p50, p95 and the longest, over the
    /// draws since measuring was turned on.
    pub draw_times: (u64, u64, u64),
    /// The same for the glass passes that blurred.
    pub glass_times: (u64, u64, u64),
}

/// A shell surface as the seat's pointer or keyboard focus.
#[derive(Clone, Debug)]
pub struct ShellFocus {
    pub id: u64,
    alive: Arc<AtomicBool>,
}

impl PartialEq for ShellFocus {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl ShellFocus {
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }
}

/// What one [`Shell::dispatch`] found.
#[derive(Default)]
pub struct Dispatched {
    pub redraw: Vec<Output>,
    /// Each with the name of the surface that asked and its focus.
    pub actions: Vec<(String, ShellFocus, Action)>,
    /// Surfaces whose pointer icon changed.
    pub cursors: Vec<(ShellFocus, freya::prelude::CursorIcon)>,
    /// Surfaces turned off after panicking too often; the compositor closes them.
    pub disabled: Vec<String>,
    /// Surfaces that panicked and were rebuilt or turned off, once for each panic.
    pub panicked: Vec<String>,
}

/// Every shell surface, and what they share: fonts and one Skia context.
pub struct Shell {
    fonts: Fonts,
    gpu: Option<Gpu>,
    defs: Vec<Rc<dyn SurfaceDef>>,
    instances: Vec<Instance>,
    outputs: Vec<OutputPlace>,
    ping: Ping,
    /// GL objects of released targets, freed at the next draw with the context current.
    released: Vec<gl::GlSurface>,
    next_id: u64,
    modifiers: freya::prelude::Modifiers,
    a11y: a11y::Requests,
    theme: Rc<isle_tokens::Theme>,
    /// Off: surfaces open and close without transitions (Game Mode, P12).
    animated: bool,
    clip: Option<smithay::backend::renderer::gles::GlesTexProgram>,
    glass_programs: Option<blur::Programs>,
    /// The blur behind each client window that asks for one, by the window's id, with the
    /// output it was drawn for.
    backdrops: std::collections::HashMap<u64, (Output, blur::Blur)>,
    /// Waits for the GPU after each draw and times it; for measuring, never in use.
    measure: bool,
    /// Glass and backdrop updates that blurred, and those that found nothing changed behind
    /// them, since the start.
    glass_counts: (u64, u64),
    /// Surfaces rebuilt or turned off since the last dispatch, once for each panic.
    panicked: Vec<String>,
}

impl Shell {
    /// `ping` wakes the compositor's loop, which then calls [`Shell::dispatch`].
    pub fn new(ping: Ping, theme: Rc<isle_tokens::Theme>) -> Self {
        // The tokens' families, then fallbacks for emoji and CJK the design leaves to the system.
        let mut families: Vec<Cow<'static, str>> = theme
            .tokens
            .type_family
            .split(',')
            .map(|f| Cow::<str>::Owned(f.trim().to_string()))
            .filter(|f| !f.is_empty())
            .collect();
        families.extend(["Noto Sans", "Noto Color Emoji", "Noto Sans CJK JP"].map(Cow::Borrowed));
        Self {
            theme,
            animated: true,
            clip: None,
            glass_programs: None,
            backdrops: std::collections::HashMap::new(),
            glass_counts: (0, 0),
            measure: false,
            panicked: Vec::new(),
            a11y: a11y::Requests::new(ping.clone()),
            fonts: Fonts::new(families),
            gpu: None,
            defs: Vec::new(),
            instances: Vec::new(),
            outputs: Vec::new(),
            ping,
            released: Vec::new(),
            next_id: 1,
            modifiers: freya::prelude::Modifiers::empty(),
        }
    }

    pub fn register(&mut self, def: Rc<dyn SurfaceDef>) {
        self.defs.push(def);
        self.reconcile();
    }

    /// The outputs as they now are; the first is the main one.
    pub fn set_outputs(&mut self, outputs: Vec<OutputPlace>) {
        self.outputs = outputs;
        self.reconcile();
    }

    /// Opens every instance of `name`; false if no surface has that name.
    pub fn open(&mut self, name: &str) -> bool {
        self.set_open(name, true)
    }

    pub fn close(&mut self, name: &str) -> bool {
        self.set_open(name, false)
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.instances
            .iter()
            .any(|i| i.def.name() == name && i.open)
    }

    /// Puts `theme` in force in every tree.
    pub fn set_theme(&mut self, theme: Rc<isle_tokens::Theme>) {
        if *theme == *self.theme {
            return;
        }
        self.theme = theme;
        for instance in &mut self.instances {
            let (Some(embedded), Some(state)) = (instance.embedded.as_mut(), instance.theme) else {
                continue;
            };
            let theme = self.theme.clone();
            let ran = boundary::guard(instance.def.name(), || {
                embedded.with_root(|| {
                    let mut state = state;
                    state.set(theme);
                })
            });
            if let Err(message) = ran {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
    }

    pub fn theme(&self) -> &Rc<isle_tokens::Theme> {
        &self.theme
    }

    /// The counts inside `name`'s first tree: Freya's scopes, tasks and nodes, its text cache.
    pub fn debug(&mut self, name: &str) -> Option<String> {
        let instance = self.instances.iter_mut().find(|i| i.def.name() == name)?;
        let embedded = instance.embedded.as_mut()?;
        let tree = format!("{:?}", embedded.tree());
        let runner = format!("{:?}", embedded.runner());
        Some(format!("{runner} {tree}").split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// The accessibility tree of `name`'s first instance, as JSON.
    pub fn tree(&mut self, name: &str) -> Option<String> {
        let instance = self.instances.iter_mut().find(|i| i.def.name() == name)?;
        let embedded = instance.embedded.as_mut()?;
        let adapter = &mut instance.adapter;
        let snapshot = match boundary::guard(instance.def.name(), || {
            let snapshot = embedded.accessibility_snapshot();
            // Taking a snapshot restarts the tree's diff, so an active adapter takes it whole too.
            send_tree(adapter, Some(snapshot.clone()));
            snapshot
        }) {
            Ok(snapshot) => snapshot,
            Err(message) => {
                instance.crash(&message);
                self.recover();
                return None;
            }
        };
        Some(a11y::to_json(&snapshot))
    }

    pub fn surfaces(&self) -> Vec<SurfaceInfo> {
        self.instances
            .iter()
            .map(|i| SurfaceInfo {
                name: i.def.name().to_string(),
                output: i.output.name(),
                open: i.open,
                geometry: i.geometry,
                panics: i.panics.len() as u32,
                disabled: i.disabled,
                wakes: i.wakes,
                draws: i.draws,
                glass_runs: i.blurs.values().map(|b| b.runs).sum(),
                glass_floor: i
                    .blurs
                    .values()
                    .map(|b| b.floor as f64)
                    .fold(0.0, f64::max),
                draw_times: percentiles(&i.draw_times),
                glass_times: percentiles(&i.glass_times),
            })
            .collect()
    }

    /// Runs the work of every surface whose waker fired.
    pub fn dispatch(&mut self) -> Dispatched {
        let mut out = Dispatched::default();
        for (id, request) in self.a11y.take() {
            let Some(instance) = self.instances.iter_mut().find(|i| i.id == id) else {
                continue;
            };
            let (Some(embedded), Some(adapter)) =
                (instance.embedded.as_mut(), instance.adapter.as_mut())
            else {
                continue;
            };
            let ran = boundary::guard(instance.def.name(), || match request {
                a11y::Request::Activate => {
                    if let Some(tree) = embedded.set_screen_reader(true) {
                        adapter.update_if_active(|| tree);
                    }
                }
                a11y::Request::Deactivate => {
                    embedded.set_screen_reader(false);
                }
                a11y::Request::Action(request) => embedded.accessibility_action(request),
            });
            match ran {
                Ok(()) => std::task::Wake::wake_by_ref(&instance.wakeup),
                Err(message) => instance.crash(&message),
            }
        }
        for instance in &mut self.instances {
            if !instance.wakeup.pending.swap(false, Ordering::AcqRel) {
                continue;
            }
            let Some(embedded) = instance.embedded.as_mut() else {
                continue;
            };
            instance.wakes += 1;
            let fonts = &mut self.fonts;
            let opening = std::mem::take(&mut instance.opening);
            let held = std::mem::take(&mut instance.held_keys);
            let glass_before = instance.glass.shapes.borrow().clone();
            let adapter = &mut instance.adapter;
            let ran = boundary::guard(instance.def.name(), || {
                let mut update = embedded.update(fonts);
                send_tree(adapter, update.accessibility.take());
                if opening {
                    // The content is mounted now; the keys typed while it opened reach it in
                    // order.
                    for event in held {
                        embedded.event(event);
                    }
                    let more = embedded.update(fonts);
                    update.redraw |= more.redraw;
                    update.cursor = more.cursor.or(update.cursor);
                    send_tree(adapter, more.accessibility);
                }
                update
            });
            let update = match ran {
                Ok(update) => update,
                Err(message) => {
                    instance.crash(&message);
                    continue;
                }
            };
            // A shape measured after the last frame's glass pass needs a frame to be blurred.
            let glass_moved = *instance.glass.shapes.borrow() != glass_before;
            if (update.redraw || glass_moved)
                && instance.open
                && !out.redraw.contains(&instance.output)
            {
                out.redraw.push(instance.output.clone());
            }
            let focus = ShellFocus {
                id: instance.id,
                alive: instance.alive.clone(),
            };
            if let Some(cursor) = update.cursor {
                instance.cursor = cursor;
                out.cursors.push((focus.clone(), cursor));
            }
            for action in instance.actions.borrow_mut().drain(..) {
                out.actions
                    .push((instance.def.name().to_string(), focus.clone(), action));
            }
        }
        out.disabled = self.recover();
        out.panicked = std::mem::take(&mut self.panicked);
        out
    }

    /// Rebuilds every instance that panicked from its definition, or turns it off after its
    /// sixth panic in a minute. Returns the names turned off; those that panicked wait for
    /// the next dispatch.
    fn recover(&mut self) -> Vec<String> {
        let mut disabled = Vec::new();
        // A rebuild can panic too; each pass counts one more panic, so this ends.
        while let Some(index) = self.instances.iter().position(|i| i.crashed && !i.disabled) {
            let mut instance = self.instances.remove(index);
            instance.crashed = false;
            self.panicked.push(instance.def.name().to_string());
            let now = std::time::Instant::now();
            instance.panics.push_back(now);
            while instance
                .panics
                .front()
                .is_some_and(|t| now.duration_since(*t) > PANIC_WINDOW)
            {
                instance.panics.pop_front();
            }
            if let Some(target) = instance.gl.take() {
                self.released.push(target);
            }
            if instance.panics.len() > PANIC_LIMIT {
                warn!(
                    surface = instance.def.name(),
                    "panicked {} times in a minute; off until restarted",
                    instance.panics.len()
                );
                instance.disabled = true;
                disabled.push(instance.def.name().to_string());
            } else {
                self.build(&mut instance);
                std::task::Wake::wake_by_ref(&instance.wakeup);
            }
            self.instances.insert(index, instance);
        }
        disabled
    }

    /// Turns a surface turned off by its panics back on, closed, with its count cleared.
    pub fn restart(&mut self, name: &str) -> bool {
        let mut found = false;
        for index in 0..self.instances.len() {
            if self.instances[index].def.name() != name {
                continue;
            }
            found = true;
            let mut instance = self.instances.remove(index);
            instance.disabled = false;
            instance.panics.clear();
            instance.open = false;
            if let Some(target) = instance.gl.take() {
                self.released.push(target);
            }
            self.build(&mut instance);
            self.instances.insert(index, instance);
        }
        self.recover();
        found
    }

    /// Runs `f` in the root scope of `name`'s first instance, behind its boundary.
    pub fn with_root(&mut self, name: &str, f: impl FnOnce()) -> bool {
        let Some(instance) = self.instances.iter_mut().find(|i| i.def.name() == name) else {
            return false;
        };
        let Some(embedded) = instance.embedded.as_mut() else {
            return false;
        };
        if let Err(message) = boundary::guard(instance.def.name(), || embedded.with_root(f)) {
            instance.crash(&message);
        }
        std::task::Wake::wake_by_ref(&instance.wakeup);
        self.recover();
        true
    }

    /// Runs `f` in the root scope of each of `name`'s instances, with its output.
    pub fn with_roots(&mut self, name: &str, mut f: impl FnMut(&Output)) -> bool {
        let mut found = false;
        for instance in self.instances.iter_mut().filter(|i| i.def.name() == name) {
            let Some(embedded) = instance.embedded.as_mut() else {
                continue;
            };
            found = true;
            let output = instance.output.clone();
            if let Err(message) = boundary::guard(instance.def.name(), || embedded.with_root(|| f(&output))) {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
        found
    }

    /// Opens or closes `name`'s instance on `output` alone.
    pub fn set_open_on(&mut self, name: &str, output: &Output, open: bool) -> bool {
        self.set_open_where(name, Some(output), open)
    }

    /// The focus of `name`'s instance on `output`, to give it the keyboard.
    pub fn instance_focus(&self, name: &str, output: &Output) -> Option<ShellFocus> {
        self.instances
            .iter()
            .find(|i| i.def.name() == name && &i.output == output)
            .map(Self::focus_of)
    }

    /// The output an instance is on.
    pub fn output_of(&self, focus: &ShellFocus) -> Option<Output> {
        self.instance(focus).map(|i| i.output.clone())
    }

    /// Whether `name`'s instance on `output` is open.
    pub fn is_open_on(&self, name: &str, output: &Output) -> bool {
        self.instances
            .iter()
            .any(|i| i.def.name() == name && &i.output == output && i.open)
    }

    /// The open surface of `layer` under `at` on `output`, and its origin; both relative to the
    /// output.
    pub fn focus_at(
        &self,
        output: &Output,
        layer: Layer,
        at: Point<f64, Logical>,
    ) -> Option<(ShellFocus, Point<f64, Logical>)> {
        self.instances
            .iter()
            .rev()
            .filter(|i| i.open && i.attached.is_none() && &i.output == output && i.def.layer() == layer)
            .find(|i| {
                i.geometry.to_f64().contains(at)
                    && (!i.def.hit_shapes() || {
                        let local = at - i.geometry.loc.to_f64();
                        i.hits.contains(local.x as f32, local.y as f32)
                    })
            })
            .map(|i| (Self::focus_of(i), i.geometry.loc.to_f64()))
    }

    /// The open placed surfaces on `output` front to back, but those named in `leave`.
    pub fn panels(&self, output: &Output, leave: &[&str]) -> Vec<Panel> {
        self.instances
            .iter()
            .rev()
            .filter(|i| {
                i.open
                    && i.attached.is_none()
                    && &i.output == output
                    && i.def.scope() == Scope::Placed
                    && !leave.contains(&i.def.name())
            })
            .map(|i| {
                let shapes = i.hits.shapes.borrow();
                let drawn = shapes.values().fold(None, |acc: Option<(f32, f32, f32, f32, f32)>, s| {
                    Some(match acc {
                        None => (s.x, s.y, s.x + s.width, s.y + s.height, s.radius),
                        Some((l, t, r, b, radius)) => (
                            l.min(s.x),
                            t.min(s.y),
                            r.max(s.x + s.width),
                            b.max(s.y + s.height),
                            radius,
                        ),
                    })
                });
                // Glass knows its corners; a hit shape may not.
                let glass_radius = i
                    .glass
                    .shapes
                    .borrow()
                    .values()
                    .map(|g| g.radius)
                    .fold(0.0, f32::max);
                let (rect, radius) = match drawn.filter(|_| i.def.hit_shapes()) {
                    Some((l, t, r, b, radius)) => (
                        Rectangle::new(
                            (i.geometry.loc.x + l.round() as i32, i.geometry.loc.y + t.round() as i32).into(),
                            ((r - l).round() as i32, (b - t).round() as i32).into(),
                        ),
                        radius,
                    ),
                    None => (i.geometry, 0.0),
                };
                // The shadow's room is the margin round the drawn box, the least side's: one
                // side may hold room for more, as Spotlight's foot holds its results.
                let g = i.geometry;
                let room = (rect.loc.x - g.loc.x)
                    .min(rect.loc.y - g.loc.y)
                    .min(g.loc.x + g.size.w - rect.loc.x - rect.size.w)
                    .min(g.loc.y + g.size.h - rect.loc.y - rect.size.h)
                    .max(0);
                let shadowed = Rectangle::new(
                    (rect.loc.x - room, rect.loc.y - room).into(),
                    (rect.size.w + 2 * room, rect.size.h + 2 * room).into(),
                );
                Panel {
                    name: i.def.name(),
                    rect,
                    radius: if radius > 0.0 { radius } else { glass_radius },
                    shadowed,
                }
            })
            .filter(|p| !p.rect.is_empty())
            .collect()
    }

    /// The focus of `name`'s open instance that takes the keyboard.
    pub fn keyboard_taker(&self, name: &str) -> Option<ShellFocus> {
        self.instances
            .iter()
            .find(|i| i.def.name() == name && i.open && i.def.takes_keyboard())
            .map(Self::focus_of)
    }

    pub fn name_of(&self, focus: &ShellFocus) -> Option<&'static str> {
        self.instances
            .iter()
            .find(|i| i.id == focus.id)
            .map(|i| i.def.name())
    }

    pub fn cursor(&self, focus: &ShellFocus) -> freya::prelude::CursorIcon {
        self.instance(focus)
            .map(|i| i.cursor)
            .unwrap_or_default()
    }

    /// The pointer moved to `at`, relative to the surface.
    pub fn pointer_motion(&mut self, focus: &ShellFocus, at: Point<f64, Logical>) {
        let modifiers = self.modifiers;
        self.feed(focus, |instance| {
            let at = at.to_physical(instance.scale);
            instance.pointer = (at.x, at.y);
            vec![PlatformEvent::Mouse {
                name: MouseEventName::MouseMove,
                cursor: instance.pointer.into(),
                button: None,
                modifiers,
            }]
        });
    }

    /// A button by its evdev code.
    pub fn pointer_button(&mut self, focus: &ShellFocus, button: u32, pressed: bool) {
        let button = match button {
            0x110 => MouseButton::Left,
            0x111 => MouseButton::Right,
            0x112 => MouseButton::Middle,
            0x113 => MouseButton::Back,
            0x114 => MouseButton::Forward,
            other => MouseButton::Other(other as u16),
        };
        let modifiers = self.modifiers;
        self.feed(focus, |instance| {
            vec![PlatformEvent::Mouse {
                name: if pressed {
                    MouseEventName::MouseDown
                } else {
                    MouseEventName::MouseUp
                },
                cursor: instance.pointer.into(),
                button: Some(button),
                modifiers,
            }]
        });
    }

    /// Scrolling as Wayland measures it: positive is down and right. `discrete` is whether it
    /// came in wheel steps, each `v120` of 120.
    pub fn pointer_axis(&mut self, focus: &ShellFocus, x: f64, y: f64, discrete: Option<(f64, f64)>) {
        let (scroll, source) = match discrete {
            Some((sx, sy)) => (
                (-sx / 120.0 * WheelSource::LINE_SIZE, -sy / 120.0 * WheelSource::LINE_SIZE),
                WheelSource::Line,
            ),
            None => ((-x * 2.0, -y * 2.0), WheelSource::Pixel),
        };
        self.feed(focus, |instance| {
            vec![PlatformEvent::Wheel {
                name: WheelEventName::Wheel,
                scroll: scroll.into(),
                cursor: instance.pointer.into(),
                source,
                timestamp: std::time::Instant::now(),
                phase: TouchPhase::Moved,
            }]
        });
    }

    pub fn pointer_leave(&mut self, focus: &ShellFocus) {
        self.feed(focus, |instance| {
            vec![PlatformEvent::PointerExit {
                cursor: instance.pointer.into(),
            }]
        });
    }

    pub fn keyboard_focus(&mut self, focus: &ShellFocus, focused: bool) {
        if let Some(instance) = self.instances.iter_mut().find(|i| i.id == focus.id)
            && let Some(embedded) = instance.embedded.as_mut()
        {
            let adapter = &mut instance.adapter;
            if let Err(message) = boundary::guard(instance.def.name(), || {
                embedded.set_focused(focused);
                if let Some(adapter) = adapter.as_mut() {
                    adapter.update_window_focus_state(focused);
                }
            }) {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
    }

    pub fn set_modifiers(&mut self, state: &ModifiersState) {
        self.modifiers = keys::modifiers(state);
    }

    /// A key, with the text it types and its evdev code.
    pub fn key(
        &mut self,
        focus: &ShellFocus,
        keysym: Keysym,
        text: Option<String>,
        evdev: u32,
        pressed: bool,
    ) {
        let event = PlatformEvent::Keyboard {
            name: if pressed {
                KeyboardEventName::KeyDown
            } else {
                KeyboardEventName::KeyUp
            },
            key: keys::key(keysym, text),
            code: keys::code(evdev),
            modifiers: self.modifiers,
        };
        let Some(instance) = self.instances.iter_mut().find(|i| i.id == focus.id) else {
            return;
        };
        if instance.opening {
            instance.held_keys.push(event);
            return;
        }
        if let Some(embedded) = instance.embedded.as_mut() {
            if let Err(message) = boundary::guard(instance.def.name(), || embedded.event(event)) {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
    }

    fn feed(&mut self, focus: &ShellFocus, events: impl FnOnce(&mut Instance) -> Vec<PlatformEvent>) {
        let Some(instance) = self.instances.iter_mut().find(|i| i.id == focus.id) else {
            return;
        };
        let events = events(instance);
        if let Some(embedded) = instance.embedded.as_mut() {
            let ran = boundary::guard(instance.def.name(), || {
                for event in events {
                    embedded.event(event);
                }
            });
            if let Err(message) = ran {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
    }

    fn instance(&self, focus: &ShellFocus) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == focus.id)
    }

    fn focus_of(instance: &Instance) -> ShellFocus {
        ShellFocus {
            id: instance.id,
            alive: instance.alive.clone(),
        }
    }

    /// Draws every open surface on `output` whose tree changed, before the output's frame.
    /// Draws the surfaces on `output` whose trees changed; true when any did.
    pub fn draw(&mut self, renderer: &mut GlesRenderer, output: &Output) -> bool {
        for released in self.released.drain(..) {
            released.release(renderer);
        }
        self.step(output);
        if !self
            .instances
            .iter()
            .any(|i| i.visible() && &i.output == output)
        {
            return false;
        }
        if self.clip.is_none() {
            match element::compile_clip(renderer) {
                Ok(program) => self.clip = Some(program),
                Err(err) => warn!("no corner clip for shell surfaces: {err}"),
            }
        }
        let Some(gpu) = Self::gpu(&mut self.gpu, renderer) else {
            return false;
        };
        let mut drew = false;
        for instance in &mut self.instances {
            // A closing surface keeps the last frame it drew until its exit ends.
            if !instance.open || &instance.output != output {
                continue;
            }
            let Some(embedded) = instance.embedded.as_mut() else {
                continue;
            };
            let size = instance
                .geometry
                .size
                .to_f64()
                .to_physical(instance.scale)
                .to_i32_round();
            if instance.gl.as_ref().is_some_and(|gl| gl.size != size) {
                self.released.push(instance.gl.take().unwrap());
            }
            let fresh = instance.gl.is_none();
            if fresh {
                debug!(surface = instance.def.name(), ?size, scale = instance.scale, "new target");
                match gl::GlSurface::new(renderer, gpu, size) {
                    Ok(target) => instance.gl = Some(target),
                    Err(err) => {
                        warn!(surface = instance.def.name(), "no drawing target: {err}");
                        continue;
                    }
                }
                embedded.resize((size.w as f32, size.h as f32).into(), instance.scale);
                embedded.update(&mut self.fonts);
            }
            if !embedded.needs_render() && !fresh {
                continue;
            }
            let target = instance.gl.as_mut().unwrap();
            let fonts = &mut self.fonts;
            let name = instance.def.name();
            let measure = self.measure;
            let started = std::time::Instant::now();
            let drawn = renderer.with_context(|gl| {
                // Smithay has moved GL state since Skia last drew.
                gpu.context().reset(None);
                let ran = boundary::guard(name, || {
                    embedded.render(fonts, target.target.surface().canvas());
                });
                // Whatever was recorded before a panic still reaches the target it was for.
                if let Err(error) = gpu.context().flush_and_submit() {
                    tracing::warn!(surface = name, ?error, "the GPU flush failed");
                }
                if measure {
                    unsafe { gl.Finish() };
                }
                unsafe { gl::restore(gl) };
                ran
            });
            if measure {
                instance.draw_times.push(started.elapsed().as_micros() as u64);
            }
            match drawn {
                Err(err) => {
                    warn!(surface = name, "drawing failed: {err}");
                    continue;
                }
                Ok(Err(message)) => {
                    instance.crash(&message);
                    continue;
                }
                Ok(Ok(())) => {}
            }
            let full = smithay::utils::Rectangle::from_size((size.w, size.h).into());
            let _ = target
                .buffer
                .render()
                .draw(|_| Ok::<_, std::convert::Infallible>(vec![full]));
            instance.drew = true;
            instance.draws += 1;
            drew = true;
        }
        self.recover();
        drew
    }

    /// Draws a surface holding one of each thing the shell draws, offscreen at `scale`, and
    /// blurs its glass, so their programs are compiled before any surface opens. Returns the
    /// time it took.
    pub fn warm_up(&mut self, renderer: &mut GlesRenderer, scale: f64) -> std::time::Duration {
        let started = std::time::Instant::now();
        if self.glass_programs.is_none()
            && let Ok(programs) = blur::Programs::compile(renderer)
        {
            self.glass_programs = Some(programs);
        }
        let output = Output::new(
            "warm-up".into(),
            smithay::output::PhysicalProperties {
                size: (0, 0).into(),
                subpixel: smithay::output::Subpixel::Unknown,
                make: "Isle".into(),
                model: "warm-up".into(),
                serial_number: String::new(),
            },
        );
        let place = OutputPlace {
            output: output.clone(),
            geometry: Rectangle::from_size((1200, 700).into()),
            scale,
        };
        let mut instance = self.instantiate(Rc::new(warm::WarmUp), &place);
        instance.open = true;
        self.build(&mut instance);
        self.instances.push(instance);
        self.draw(renderer, &output);
        let size = Rectangle::<i32, Logical>::from_size((1200, 700).into())
            .size
            .to_f64()
            .to_physical(scale)
            .to_i32_round();
        for region in self.glass_regions(&output) {
            let below: Vec<smithay::backend::renderer::element::solid::SolidColorRenderElement> = Vec::new();
            self.prepare_glass(renderer, &region, size, below);
        }
        if let Some(index) = self.instances.iter().position(|i| i.output == output) {
            let mut instance = self.instances.remove(index);
            Self::unmount(&mut instance);
            if let Some(target) = instance.gl.take() {
                target.release(renderer);
            }
        }
        if let Some(gpu) = self.gpu.as_mut() {
            purge_scratch(gpu);
        }
        started.elapsed()
    }

    /// Moves every transition on `output` on to now, and finishes the closes that ended.
    fn step(&mut self, output: &Output) {
        let now = std::time::Instant::now();
        let mut purge = false;
        for instance in &mut self.instances {
            if &instance.output != output || !instance.transition.moving() {
                continue;
            }
            instance.transition.step(now);
            if !instance.open && instance.transition.phase == transition::Phase::Closed {
                Self::unmount(instance);
                if let Some(target) = instance.gl.take() {
                    self.released.push(target);
                }
                purge = true;
            }
        }
        if purge && let Some(gpu) = self.gpu.as_mut() {
            purge_scratch(gpu);
        }
    }

    /// Whether a surface on `output` is still moving, so the output needs another frame.
    pub fn animating(&self, output: &Output) -> bool {
        self.instances
            .iter()
            .any(|i| &i.output == output && i.transition.moving())
    }

    /// A copy of `texture`, which the compositor drew, as an image a tree can draw: copied on
    /// the GPU into a texture Skia owns, so it outlives the compositor's.
    pub fn image_of(
        &mut self,
        renderer: &mut GlesRenderer,
        texture: &smithay::backend::renderer::gles::GlesTexture,
    ) -> Option<freya::elements::image::ImageHandle> {
        use freya::engine::prelude::{AlphaType, ColorType, ImageInfo, gpu};
        use smithay::backend::renderer::{Texture, gles::ffi};
        let gpu_slot = Self::gpu(&mut self.gpu, renderer)?;
        let size = texture.size();
        let (w, h) = (size.w.max(1), size.h.max(1));
        let id = texture.tex_id();
        let image = renderer
            .with_context(|gl| {
                gpu_slot.context().reset(None);
                let info = gpu::gl::TextureInfo {
                    target: ffi::TEXTURE_2D,
                    id,
                    format: ffi::RGBA8,
                    protected: gpu::Protected::No,
                };
                // Safety: `id` names a live RGBA8 texture of this size on the current context.
                let backend =
                    unsafe { gpu::backend_textures::make_gl((w, h), gpu::Mipmapped::No, info, "") };
                let image = (|| {
                    let borrowed = gpu::images::borrow_texture_from(
                        gpu_slot.context(),
                        &backend,
                        gpu::SurfaceOrigin::TopLeft,
                        ColorType::RGBA8888,
                        AlphaType::Premul,
                        None,
                    )?;
                    let mut surface = gpu::surfaces::render_target(
                        gpu_slot.context(),
                        gpu::Budgeted::Yes,
                        &ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Premul, None),
                        None,
                        gpu::SurfaceOrigin::TopLeft,
                        None,
                        false,
                        None,
                    )?;
                    surface.canvas().draw_image(&borrowed, (0, 0), None);
                    Some(surface.image_snapshot())
                })();
                if let Err(error) = gpu_slot.context().flush_and_submit() {
                    tracing::warn!(?error, "the GPU flush failed");
                }
                unsafe { gl::restore(gl) };
                image
            })
            .ok()??;
        Some(freya::elements::image::ImageHandle::new(image, bytes::Bytes::new()))
    }

    /// Whether draws are being timed.
    pub fn measuring(&self) -> bool {
        self.measure
    }

    /// Times every draw, waiting for the GPU after each; for benches.
    pub fn set_measure(&mut self, on: bool) {
        self.measure = on;
        for instance in &mut self.instances {
            instance.draw_times.clear();
            instance.glass_times.clear();
        }
    }

    /// Whether surfaces and windows move; off, they open, close and move at once.
    pub fn animated(&self) -> bool {
        self.animated
    }

    /// Turns transitions off or on; off, surfaces open and close at once.
    pub fn set_animated(&mut self, animated: bool) {
        self.animated = animated;
    }

    /// Bytes in Skia's resource cache and its limit, once Skia has started.
    pub fn cache_usage(&self) -> Option<(usize, usize)> {
        self.gpu.as_ref().map(Gpu::cache_usage)
    }

    /// Unmounts a closed surface's content, which stops its timers (shell.md rule 7).
    fn unmount(instance: &mut Instance) {
        if let (Some(embedded), Some(shown)) = (instance.embedded.as_mut(), instance.shown) {
            let ran = boundary::guard(instance.def.name(), || {
                embedded.with_root(|| {
                    let mut state = shown.0;
                    state.set(false);
                })
            });
            if let Err(message) = ran {
                instance.crash(&message);
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
    }

    /// The surfaces of `layer` on `output`, front to back, positioned relative to the output.
    pub fn elements(&self, output: &Output, layer: Layer, push: &mut dyn FnMut(ShellElement)) {
        self.elements_where(output, &|def| def.layer() == layer, push);
    }

    /// The surfaces of `layer` on `output` but those named in `leave`.
    pub fn elements_without(
        &self,
        output: &Output,
        layer: Layer,
        leave: &[&str],
        push: &mut dyn FnMut(ShellElement),
    ) {
        self.elements_where(
            output,
            &|def| def.layer() == layer && !leave.contains(&def.name()),
            push,
        );
    }

    /// The surface `name` on `output`, as [`Shell::elements`] gives it.
    pub fn elements_of(&self, output: &Output, name: &str, push: &mut dyn FnMut(ShellElement)) {
        self.elements_where(output, &|def| def.name() == name, push);
    }

    /// The surface `name` on `output` in `pieces`, each moved by its offset and, while the
    /// surface opens or closes, scaled about its own centre if it scales; whole and unscaled
    /// with no pieces. What lies outside every piece is not drawn. Its glass is not drawn.
    pub fn pieces_of(&self, output: &Output, name: &str, pieces: &[Piece], push: &mut dyn FnMut(ShellElement)) {
        let Some(instance) = self
            .instances
            .iter()
            .find(|i| i.visible() && i.attached.is_none() && &i.output == output && i.def.name() == name)
        else {
            return;
        };
        let Some(target) = &instance.gl else {
            return;
        };
        let alpha = instance.transition.opacity();
        let location = instance.geometry.loc.to_f64().to_physical(instance.scale);
        if pieces.is_empty() {
            let element = element::SurfaceElement::new(
                location,
                &target.buffer,
                target.texture.clone(),
                instance.geometry.size,
                alpha,
                None,
            );
            push(ShellElement::Surface(RescaleRenderElement::from_element(
                element,
                location.to_i32_round(),
                1.0,
            )));
            return;
        }
        let mut ids = instance.piece_ids.borrow_mut();
        while ids.len() < pieces.len() {
            ids.push(smithay::backend::renderer::element::Id::new());
        }
        let moving = if instance.transition.moving() { instance.transition.scale() } else { 1.0 };
        let bounds = Rectangle::<f64, Logical>::from_size(instance.geometry.size.to_f64());
        for (piece, id) in pieces.iter().zip(ids.iter()) {
            let location = location + Point::<f64, Logical>::from(piece.offset).to_physical(instance.scale);
            let scale = if piece.scales { moving } else { 1.0 };
            let centre = piece.rect.loc + piece.rect.size.downscale(2.0).to_point();
            // Shrinking, a piece takes in more of the texture round it, so its edges stay
            // where they were and no seam opens between neighbours.
            let rect = if scale < 1.0 {
                let grow = piece.rect.size.to_point().downscale(2.0).upscale((1.0 - scale) / scale);
                Rectangle::new(piece.rect.loc - grow, piece.rect.size + grow.upscale(2.0).to_size())
                    .intersection(bounds)
                    .unwrap_or(piece.rect)
            } else {
                piece.rect
            };
            let element = element::SurfaceElement::piece(
                location + rect.loc.to_physical(instance.scale),
                &target.buffer,
                target.texture.clone(),
                rect,
                alpha,
                id.clone(),
            );
            let origin = (location + centre.to_physical(instance.scale)).to_i32_round();
            push(ShellElement::Surface(RescaleRenderElement::from_element(element, origin, scale)));
        }
    }

    /// The surface `name` is opening or closing somewhere.
    pub fn is_moving(&self, name: &str) -> bool {
        self.instances.iter().any(|i| i.def.name() == name && i.transition.moving())
    }

    /// How far the surface `name` is open, 0 to 1, while it is shown anywhere.
    pub fn progress_of(&self, name: &str) -> Option<f64> {
        self.instances
            .iter()
            .find(|i| i.visible() && i.def.name() == name)
            .map(|i| i.transition.progress())
    }

    fn elements_where(
        &self,
        output: &Output,
        wanted: &dyn Fn(&dyn SurfaceDef) -> bool,
        push: &mut dyn FnMut(ShellElement),
    ) {
        for instance in self.instances.iter().rev() {
            if !instance.visible()
                || instance.attached.is_some()
                || &instance.output != output
                || !wanted(&*instance.def)
            {
                continue;
            }
            let Some(target) = &instance.gl else {
                continue;
            };
            let location = instance.geometry.loc.to_f64().to_physical(instance.scale);
            let radii = instance
                .def
                .corners(&self.theme)
                .map(|r| (r as f64 * instance.scale) as f32);
            let element = element::SurfaceElement::new(
                location,
                &target.buffer,
                target.texture.clone(),
                instance.geometry.size,
                instance.transition.opacity(),
                self.clip.clone().map(|p| (p, radii)),
            );
            let (ax, ay) = instance.def.anchor();
            let size = instance.geometry.size.to_f64().to_physical(instance.scale);
            let origin = Point::<f64, smithay::utils::Physical>::from((
                location.x + size.w * ax,
                location.y + size.h * ay,
            ))
            .to_i32_round();
            let scale = instance.transition.scale();
            push(ShellElement::Surface(RescaleRenderElement::from_element(
                element, origin, scale,
            )));
            let Some(program) = self.glass_programs.as_ref().map(|p| p.glass_program()) else {
                continue;
            };
            let shapes = instance.glass.shapes.borrow();
            // Front to back: the shapes drawn over the others first.
            let ordered = shapes
                .iter()
                .filter(|(_, s)| s.front)
                .chain(shapes.iter().filter(|(_, s)| !s.front));
            for (id, shape) in ordered {
                let Some(blur) = instance.blurs.get(id) else {
                    continue;
                };
                let rect = Rectangle::<f64, Logical>::new(
                    (
                        instance.geometry.loc.x as f64 + shape.x as f64,
                        instance.geometry.loc.y as f64 + shape.y as f64,
                    )
                        .into(),
                    (shape.width as f64, shape.height as f64).into(),
                );
                let glass = blur::GlassElement::new(
                    blur,
                    blur::physical(rect, instance.scale),
                    program.clone(),
                    shape.radius * instance.scale as f32,
                    &self.theme,
                    instance.transition.opacity(),
                    shape.clear,
                    shape.faded,
                );
                push(ShellElement::Glass(RescaleRenderElement::from_element(
                    glass, origin, scale,
                )));
            }
        }
    }

    /// The glass shapes of the visible surfaces on `output`.
    pub fn glass_regions(&self, output: &Output) -> Vec<GlassRegion> {
        let mut regions = Vec::new();
        for instance in &self.instances {
            if !instance.visible() || &instance.output != output || instance.gl.is_none() {
                continue;
            }
            // A shape measured while its surface was still unsized has no area.
            for (id, shape) in instance
                .glass
                .shapes
                .borrow()
                .iter()
                .filter(|(_, s)| s.width > 0.0 && s.height > 0.0)
            {
                regions.push(GlassRegion {
                    instance: instance.id,
                    shape: *id,
                    layer: instance.def.layer(),
                    surface: instance.def.name(),
                    rect: Rectangle::new(
                        (
                            instance.geometry.loc.x as f64 + shape.x as f64,
                            instance.geometry.loc.y as f64 + shape.y as f64,
                        )
                            .into(),
                        (shape.width as f64, shape.height as f64).into(),
                    ),
                });
            }
        }
        regions
    }

    /// Draws what lies behind `region`, `below` relative to the output, into its blur, and blurs
    /// it again if that changed. `output_size` is the output's in physical pixels.
    pub fn prepare_glass<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        region: &GlassRegion,
        output_size: Size<i32, smithay::utils::Physical>,
        below: Vec<E>,
    ) {
        if self.glass_programs.is_none() {
            match blur::Programs::compile(renderer) {
                Ok(programs) => self.glass_programs = Some(programs),
                Err(err) => {
                    warn!("no glass shaders: {err}");
                    return;
                }
            }
        }
        let programs = self.glass_programs.as_ref().unwrap();
        let theme = self.theme.clone();
        let Some(instance) = self.instances.iter_mut().find(|i| i.id == region.instance) else {
            return;
        };
        // Twice the blur's reach, so the shape's edge samples what is really beside it.
        let margin = theme.tokens.material_blur as f64 * 2.0;
        // Not cut to the output: a shape sliding in keeps its size, and so its blur.
        let wanted = blur::physical(
            Rectangle::new(
                (region.rect.loc.x - margin, region.rect.loc.y - margin).into(),
                (region.rect.size.w + 2.0 * margin, region.rect.size.h + 2.0 * margin).into(),
            ),
            instance.scale,
        );
        if !wanted.overlaps(Rectangle::from_size(output_size)) {
            return;
        }
        // A shape that moved keeps its blur; one that is new takes a blur of its size left
        // unused this pass, as a menu remounted for the next title does.
        if !instance.blurs.contains_key(&region.shape)
            && let Some(free) = instance
                .blurs
                .iter()
                .find(|(_, b)| !b.used && b.region.size == wanted.size)
                .map(|(id, _)| *id)
        {
            let blur = instance.blurs.remove(&free).unwrap();
            instance.blurs.insert(region.shape, blur);
        }
        match instance.blurs.get_mut(&region.shape) {
            Some(b) if b.region.size != wanted.size => {
                instance.blurs.remove(&region.shape);
            }
            Some(b) if b.region.loc != wanted.loc => b.relocate(wanted.loc),
            _ => {}
        }
        if !instance.blurs.contains_key(&region.shape) {
            let sigma = theme.tokens.material_blur as f64 * instance.scale;
            match blur::Blur::new(renderer, wanted, instance.scale, sigma) {
                Ok(blur) => {
                    instance.blurs.insert(region.shape, blur);
                }
                Err(err) => {
                    warn!(surface = instance.def.name(), "no glass target: {err}");
                    return;
                }
            }
        }
        let blur = instance.blurs.get_mut(&region.shape).unwrap();
        let finish = |renderer: &mut GlesRenderer| {
            let _ = renderer.with_context(|gl| unsafe { gl.Finish() });
        };
        if self.measure {
            finish(renderer);
        }
        let (runs, started) = (blur.runs, std::time::Instant::now());
        if let Err(err) = blur.update(renderer, programs, below, &theme) {
            warn!(surface = instance.def.name(), "glass failed: {err}");
        }
        if blur.runs > runs {
            self.glass_counts.0 += 1;
        } else {
            self.glass_counts.1 += 1;
        }
        if self.measure && blur.runs > runs {
            finish(renderer);
            instance
                .glass_times
                .push(started.elapsed().as_micros() as u64);
        }
    }

    /// Starts a glass pass: blurs not prepared again before [`Shell::end_glass`] are dropped.
    pub fn begin_glass(&mut self, output: &Output) {
        for instance in &mut self.instances {
            if &instance.output == output {
                for blur in instance.blurs.values_mut() {
                    blur.used = false;
                }
            }
        }
        for (on, blur) in self.backdrops.values_mut() {
            if on == output {
                blur.used = false;
            }
        }
    }

    pub fn end_glass(&mut self, output: &Output) {
        for instance in &mut self.instances {
            if &instance.output == output {
                instance.blurs.retain(|_, blur| blur.used);
            }
        }
        self.backdrops.retain(|_, (on, blur)| on != output || blur.used);
    }

    /// Draws `below` into the blur behind window `key`'s `rect`, logical and relative to the
    /// output, and blurs it again if that changed.
    pub fn prepare_backdrop<E: RenderElement<GlesRenderer>>(
        &mut self,
        renderer: &mut GlesRenderer,
        key: u64,
        output: &Output,
        rect: Rectangle<f64, Logical>,
        scale: f64,
        below: Vec<E>,
    ) {
        if self.glass_programs.is_none() {
            match blur::Programs::compile(renderer) {
                Ok(programs) => self.glass_programs = Some(programs),
                Err(err) => {
                    warn!("no glass shaders: {err}");
                    return;
                }
            }
        }
        let margin = self.theme.tokens.material_blur as f64 * 2.0;
        let wanted = blur::physical(
            Rectangle::new(
                (rect.loc.x - margin, rect.loc.y - margin).into(),
                (rect.size.w + 2.0 * margin, rect.size.h + 2.0 * margin).into(),
            ),
            scale,
        );
        match self.backdrops.get_mut(&key) {
            Some((on, b)) if on != output || b.region.size != wanted.size => {
                self.backdrops.remove(&key);
            }
            Some((_, b)) if b.region.loc != wanted.loc => b.relocate(wanted.loc),
            _ => {}
        }
        if !self.backdrops.contains_key(&key) {
            let sigma = self.theme.tokens.material_blur as f64 * scale;
            match blur::Blur::new(renderer, wanted, scale, sigma) {
                Ok(blur) => {
                    self.backdrops.insert(key, (output.clone(), blur));
                }
                Err(err) => {
                    warn!(window = key, "no backdrop target: {err}");
                    return;
                }
            }
        }
        let programs = self.glass_programs.as_ref().unwrap();
        let (_, blur) = self.backdrops.get_mut(&key).unwrap();
        let runs = blur.runs;
        if let Err(err) = blur.update(renderer, programs, below, &self.theme) {
            warn!(window = key, "backdrop failed: {err}");
        }
        if blur.runs > runs {
            self.glass_counts.0 += 1;
        } else {
            self.glass_counts.1 += 1;
        }
    }

    /// Glass updates that blurred, and those that skipped, since the start.
    pub fn glass_counts(&self) -> (u64, u64) {
        self.glass_counts
    }

    /// The blur behind window `key`, untinted: the client draws its own material over it.
    pub fn backdrop_element(
        &self,
        key: u64,
        rect: Rectangle<f64, Logical>,
        scale: f64,
        radius: f32,
    ) -> Option<ShellElement> {
        let (_, blur) = self.backdrops.get(&key)?;
        let program = self.glass_programs.as_ref()?.glass_program().clone();
        let glass = blur::GlassElement::new(
            blur,
            blur::physical(rect, scale),
            program,
            radius * scale as f32,
            &self.theme,
            1.0,
            true,
            1.0,
        );
        Some(ShellElement::Glass(RescaleRenderElement::from_element(
            glass,
            (0, 0).into(),
            1.0,
        )))
    }

    /// The output presented a frame: the surfaces drawn into it advance their animations.
    pub fn presented(&mut self, output: &Output) {
        for instance in &mut self.instances {
            if instance.drew && &instance.output == output {
                instance.drew = false;
                if let Some(embedded) = instance.embedded.as_mut() {
                    embedded.presented();
                }
            }
        }
    }

    fn gpu<'a>(slot: &'a mut Option<Gpu>, renderer: &mut GlesRenderer) -> Option<&'a mut Gpu> {
        if slot.is_none() {
            let made = renderer.with_context(|gl| {
                // Safety: the compositor's context is current; the shell abandons the Skia
                // context when it is dropped, which is after the renderer.
                let gpu = unsafe {
                    Gpu::new(|name| smithay::backend::egl::get_proc_address(name) as *const _)
                };
                unsafe { gl::restore(gl) };
                gpu
            });
            match made {
                Ok(Some(mut gpu)) => {
                    gpu.set_cache_limit(CACHE_LIMIT);
                    *slot = Some(gpu);
                }
                Ok(None) => warn!("Skia could not use the compositor's GL context"),
                Err(err) => warn!("no GL context for Skia: {err}"),
            }
        }
        slot.as_mut()
    }

    fn set_open(&mut self, name: &str, open: bool) -> bool {
        self.set_open_where(name, None, open)
    }

    fn set_open_where(&mut self, name: &str, on: Option<&Output>, open: bool) -> bool {
        let mut found = false;
        for instance in &mut self.instances {
            if instance.def.name() != name
                || instance.attached.is_some()
                || (open && instance.disabled)
                || on.is_some_and(|o| o != &instance.output)
            {
                continue;
            }
            found = true;
            if instance.open == open {
                continue;
            }
            instance.open = open;
            instance.opening = open;
            instance.held_keys.clear();
            let animated = self.animated && instance.def.transitions();
            let style = instance.def.style(&self.theme, animated);
            if open {
                instance.transition.open(&style);
            } else {
                instance.transition.close(&style);
            }
            if let (Some(embedded), Some(shown)) = (instance.embedded.as_mut(), instance.shown) {
                let takes_keyboard = instance.def.takes_keyboard();
                let ran = boundary::guard(instance.def.name(), || {
                    // Content mounts as it opens; on close it stays until the exit ends.
                    if open {
                        embedded.with_root(|| {
                            let mut state = shown.0;
                            state.set(true);
                        });
                    }
                    embedded.set_focused(open && takes_keyboard);
                });
                if let Err(message) = ran {
                    instance.crash(&message);
                }
            }
            if !open && instance.transition.phase == transition::Phase::Closed {
                Self::unmount(instance);
                if let Some(target) = instance.gl.take() {
                    self.released.push(target);
                }
                if let Some(gpu) = self.gpu.as_mut() {
                    purge_scratch(gpu);
                }
            }
            std::task::Wake::wake_by_ref(&instance.wakeup);
        }
        self.recover();
        found
    }

    /// Makes an attached instance of `def` for the compositor's `key`, at `geometry` on the
    /// output of `place`, relative to it. It is open from the start, with no transition of
    /// its own: it moves with what it is attached to.
    pub fn attach(
        &mut self,
        def: Rc<dyn SurfaceDef>,
        key: u64,
        place: &OutputPlace,
        geometry: Rectangle<i32, Logical>,
    ) {
        if self.instances.iter().any(|i| i.attached == Some(key) && i.def.name() == def.name()) {
            return;
        }
        let mut instance = self.instantiate(def, place);
        instance.attached = Some(key);
        instance.geometry = geometry;
        instance.open = true;
        instance.transition.open(&transition::Style::new(&self.theme, false));
        if let (Some(embedded), Some(shown)) = (instance.embedded.as_mut(), instance.shown) {
            let ran = boundary::guard(instance.def.name(), || {
                embedded.with_root(|| {
                    let mut state = shown.0;
                    state.set(true);
                })
            });
            if let Err(message) = ran {
                instance.crash(&message);
            }
        }
        Self::set_bounds(&mut instance);
        std::task::Wake::wake_by_ref(&instance.wakeup);
        self.instances.push(instance);
        self.recover();
    }

    /// Opens the placed surface `name` on the output of `place` at `geometry`, relative to it;
    /// false if no surface has that name.
    pub fn open_placed(&mut self, name: &str, place: &OutputPlace, geometry: Rectangle<i32, Logical>) -> bool {
        let Some(def) = self.defs.iter().find(|d| d.name() == name).cloned() else {
            return false;
        };
        match self.instances.iter_mut().find(|i| i.def.name() == name) {
            Some(instance) => {
                let resized = instance.output != place.output
                    || instance.scale != place.scale
                    || instance.geometry.size != geometry.size;
                instance.output = place.output.clone();
                instance.scale = place.scale;
                instance.origin = place.geometry.loc;
                instance.geometry = geometry;
                Self::set_bounds(instance);
                if resized && let Some(target) = instance.gl.take() {
                    self.released.push(target);
                }
            }
            None => {
                let mut instance = self.instantiate(def, place);
                instance.geometry = geometry;
                Self::set_bounds(&mut instance);
                self.instances.push(instance);
            }
        }
        self.set_open(name, true)
    }

    /// Removes the attached instances of `key`.
    pub fn detach(&mut self, key: u64) {
        let mut purge = false;
        self.instances.retain_mut(|instance| {
            if instance.attached != Some(key) {
                return true;
            }
            instance.alive.store(false, Ordering::Release);
            if let Some(target) = instance.gl.take() {
                self.released.push(target);
                purge = true;
            }
            false
        });
        if purge && let Some(gpu) = self.gpu.as_mut() {
            purge_scratch(gpu);
        }
    }

    /// Moves `key`'s attached instance to `geometry` on the output of `place`.
    pub fn place_attached(&mut self, key: u64, place: &OutputPlace, geometry: Rectangle<i32, Logical>) {
        for instance in &mut self.instances {
            if instance.attached != Some(key) {
                continue;
            }
            let resized = instance.geometry.size != geometry.size
                || instance.scale != place.scale
                || instance.output != place.output;
            instance.output = place.output.clone();
            instance.scale = place.scale;
            instance.origin = place.geometry.loc;
            instance.geometry = geometry;
            Self::set_bounds(instance);
            if resized {
                std::task::Wake::wake_by_ref(&instance.wakeup);
            }
        }
    }

    pub fn attached_focus(&self, key: u64) -> Option<ShellFocus> {
        self.instances
            .iter()
            .find(|i| i.attached == Some(key) && i.embedded.is_some())
            .map(Self::focus_of)
    }

    pub fn attached_key(&self, focus: &ShellFocus) -> Option<u64> {
        self.instance(focus).and_then(|i| i.attached)
    }

    /// Runs `f` in the root scope of `key`'s attached instance, behind its boundary.
    pub fn with_attached(&mut self, key: u64, f: impl FnOnce()) -> bool {
        let Some(instance) = self.instances.iter_mut().find(|i| i.attached == Some(key)) else {
            return false;
        };
        let Some(embedded) = instance.embedded.as_mut() else {
            return false;
        };
        if let Err(message) = boundary::guard(instance.def.name(), || embedded.with_root(f)) {
            instance.crash(&message);
        }
        std::task::Wake::wake_by_ref(&instance.wakeup);
        self.recover();
        true
    }

    /// `key`'s attached instance as drawn last, with its origin at `location`, physical on
    /// the output being drawn.
    pub fn attached_element(
        &self,
        key: u64,
        location: Point<f64, smithay::utils::Physical>,
        alpha: f32,
    ) -> Option<ShellElement> {
        let instance = self.instances.iter().find(|i| i.attached == Some(key))?;
        let target = instance.gl.as_ref()?;
        // The clip works in the texture's pixels, drawn at the instance's own scale.
        let radii = instance
            .def
            .corners(&self.theme)
            .map(|r| (r as f64 * instance.scale) as f32);
        let element = element::SurfaceElement::new(
            location,
            &target.buffer,
            target.texture.clone(),
            instance.geometry.size,
            alpha,
            self.clip.clone().map(|p| (p, radii)),
        );
        Some(ShellElement::Surface(RescaleRenderElement::from_element(
            element,
            location.to_i32_round(),
            1.0,
        )))
    }

    /// Makes the set of instances match the definitions and outputs.
    fn reconcile(&mut self) {
        let main = self.outputs.first().cloned();
        let mut wanted: Vec<(Rc<dyn SurfaceDef>, OutputPlace)> = Vec::new();
        for def in &self.defs {
            match def.scope() {
                Scope::Attached | Scope::Placed => {}
                Scope::EveryOutput => {
                    for place in &self.outputs {
                        wanted.push((def.clone(), place.clone()));
                    }
                }
                Scope::MainOutput => {
                    if let Some(place) = &main {
                        wanted.push((def.clone(), place.clone()));
                    }
                }
            }
        }

        let mut kept = Vec::new();
        for mut instance in std::mem::take(&mut self.instances) {
            if instance.attached.is_some() || instance.def.scope() == Scope::Placed {
                kept.push(instance);
                continue;
            }
            let index = wanted.iter().position(|(def, place)| {
                Rc::ptr_eq(def, &instance.def)
                    && (def.scope() == Scope::MainOutput || place.output == instance.output)
            });
            match index {
                Some(index) => {
                    let (_, place) = wanted.remove(index);
                    instance.output = place.output.clone();
                    instance.geometry = instance.def.geometry(place.geometry.size);
                    instance.scale = place.scale;
                    instance.origin = place.geometry.loc;
                    Self::set_bounds(&mut instance);
                    std::task::Wake::wake_by_ref(&instance.wakeup);
                    kept.push(instance);
                }
                None => {
                    debug!(surface = instance.def.name(), "instance removed");
                    instance.alive.store(false, Ordering::Release);
                    if let Some(target) = instance.gl.take() {
                        self.released.push(target);
                    }
                }
            }
        }
        for (def, place) in wanted {
            kept.push(self.instantiate(def, &place));
        }
        self.instances = kept;
    }

    fn instantiate(&mut self, def: Rc<dyn SurfaceDef>, place: &OutputPlace) -> Instance {
        let wakeup = Arc::new(Wakeup {
            pending: AtomicBool::new(false),
            ping: self.ping.clone(),
        });
        let geometry = def.geometry(place.geometry.size);
        let id = self.next_id;
        self.next_id += 1;
        let mut instance = Instance {
            id,
            alive: Arc::new(AtomicBool::new(true)),
            actions: Default::default(),
            def,
            output: place.output.clone(),
            embedded: None,
            shown: None,
            open: false,
            wakeup,
            geometry,
            scale: place.scale,
            gl: None,
            drew: false,
            panics: Default::default(),
            crashed: false,
            wakes: 0,
            draws: 0,
            draw_times: Vec::new(),
            glass_times: Vec::new(),
            transition: Default::default(),
            pointer: (0.0, 0.0),
            cursor: Default::default(),
            opening: false,
            held_keys: Vec::new(),
            adapter: None,
            theme: None,
            glass: Default::default(),
            hits: Default::default(),
            blurs: Default::default(),
            origin: place.geometry.loc,
            disabled: false,
            attached: None,
            piece_ids: Default::default(),
        };
        self.build(&mut instance);
        instance
    }

    /// Builds the instance's tree from its definition.
    fn build(&mut self, instance: &mut Instance) {
        let size = instance
            .geometry
            .size
            .to_f64()
            .to_physical(instance.scale)
            .to_i32_round::<i32>();
        let def = instance.def.clone();
        let open = instance.open;
        let mut shown = None;
        let actions = Actions(instance.actions.clone());
        let theme = self.theme.clone();
        let mut theme_state = None;
        let glass = isle_ui::GlassShapes::default();
        instance.glass = glass.clone();
        let hits = isle_ui::HitShapes::default();
        instance.hits = hits.clone();
        let here = surface::Here(instance.output.name());
        instance.blurs.clear();
        let fonts = &mut self.fonts;
        let built = boundary::guard(def.name(), || Embedded::new(
            EmbedConfig {
                app: AppComponent::new(Root(def.app())),
                size: (size.w as f32, size.h as f32).into(),
                scale_factor: instance.scale,
                name: def.name().to_string(),
                waker: Waker::from(instance.wakeup.clone()),
                preferred_theme: PreferredTheme::Dark,
                clipboard: None,
            },
            fonts,
            |runner| {
                shown = Some(runner.provide_root_context(|| Shown(State::create(open))));
                runner.provide_root_context(|| actions);
                runner.provide_root_context(|| glass);
                runner.provide_root_context(|| hits);
                runner.provide_root_context(|| here);
                theme_state = Some(
                    runner
                        .provide_root_context(|| isle_ui::ThemeContext(State::create(theme)))
                        .0,
                );
            },
        ));
        let mut embedded = match built {
            Ok(embedded) => embedded,
            Err(message) => {
                instance.crash(&message);
                return;
            }
        };
        if open
            && let Err(message) = boundary::guard(def.name(), || {
                embedded.set_focused(def.takes_keyboard());
            })
        {
            instance.crash(&message);
            return;
        }
        instance.embedded = Some(embedded);
        instance.shown = shown;
        instance.theme = theme_state;
        instance.adapter = Some(self.a11y.adapter(instance.id));
        Self::set_bounds(instance);
    }

    fn set_bounds(instance: &mut Instance) {
        let Some(adapter) = instance.adapter.as_mut() else {
            return;
        };
        let at = instance.geometry.loc + instance.origin;
        let rect = accesskit::Rect {
            x0: at.x as f64,
            y0: at.y as f64,
            x1: (at.x + instance.geometry.size.w) as f64,
            y1: (at.y + instance.geometry.size.h) as f64,
        };
        adapter.set_root_window_bounds(rect, rect);
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // The renderer and its context may already be gone; Skia must not touch them.
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.abandon();
        }
    }
}

/// Hands a tree change to the surface's adapter. Each change is a diff on the last, so none may
/// be skipped. Runs inside the surface's boundary: AccessKit panics on a tree it cannot apply.
fn send_tree(adapter: &mut Option<accesskit_unix::Adapter>, tree: Option<accesskit::TreeUpdate>) {
    if let (Some(adapter), Some(tree)) = (adapter.as_mut(), tree) {
        adapter.update_if_active(|| tree);
    }
}

/// The 50th and 95th percentiles and the largest of `times`.
/// Frees the layers a closed surface drew with, keeping what any surface reuses: glyph
/// atlases, shadow masks and compiled programs.
fn purge_scratch(gpu: &mut Gpu) {
    use freya::engine::prelude::gpu::PurgeResourceOptions;
    gpu.context()
        .purge_unlocked_resources(PurgeResourceOptions::ScratchResourcesOnly);
}

fn percentiles(times: &[u64]) -> (u64, u64, u64) {
    if times.is_empty() {
        return (0, 0, 0);
    }
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.95), *sorted.last().unwrap())
}

/// More panics than this within [`PANIC_WINDOW`] turn a surface off.
const PANIC_LIMIT: usize = 5;
const PANIC_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);

impl Instance {
    /// Drawn: open, or closing with its last frame.
    fn visible(&self) -> bool {
        self.open || self.transition.moving()
    }

    /// Drops a tree that panicked; [`Shell::recover`] rebuilds it.
    fn crash(&mut self, message: &str) {
        warn!(surface = self.def.name(), "panicked: {message}");
        self.crashed = true;
        self.shown = None;
        self.adapter = None;
        self.opening = false;
        self.held_keys.clear();
        if let Some(embedded) = self.embedded.take() {
            // A tree that panicked can panic again as it is dropped; whatever is left leaks.
            let _ = boundary::guard(self.def.name(), move || drop(embedded));
        }
    }
}

/// Skia's resource cache budget for every surface together, until 3.6 measures it.
const CACHE_LIMIT: usize = 64 * 1024 * 1024;


//! Every toplevel the compositor manages, from its creation to its destruction. Smithay's
//! `Space` holds only the ones shown now; the rest keep their record here.

mod apps;
mod bars;
pub mod desktops;
pub mod layout;
pub mod stage;
pub mod show_desktop;
pub mod split;
pub mod draw;
pub mod motion;
pub mod geometry;
pub mod pip;
pub mod direction;
mod places;
mod tiling;
mod zoom;

pub use apps::watch as watch_apps;
pub use tiling::ZonePreview;
pub use zoom::ZoomState;

use isle_ipc::WindowInfo;
use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{Resource, protocol::wl_surface::WlSurface},
    },
    utils::{IsAlive, Logical, Point, Rectangle},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};

use crate::{
    state::{Isle, State},
    worker::Event,
};

/// What a window does with its box. A tile and a fill keep the frame they came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Floating,
    Tiled {
        zone: geometry::Zone,
        restore: Rectangle<i32, Logical>,
    },
    /// Maximised: the work area. Filled from a tile, it goes back to `tile`.
    Filled {
        restore: Rectangle<i32, Logical>,
        tile: Option<geometry::Zone>,
    },
    /// On a desktop of its own; it returns to `origin` with `previous` and `restore`.
    FullScreen {
        origin: u64,
        restore: Rectangle<i32, Logical>,
        previous: Box<Mode>,
        /// It covers its output by itself and was never told it is full screen.
        borderless: bool,
    },
}

impl Mode {
    pub fn name(&self) -> String {
        match self {
            Mode::Floating => "floating".into(),
            Mode::Tiled { zone, .. } => format!("tiled:{}", zone.name()),
            Mode::Filled { .. } => "filled".into(),
            Mode::FullScreen { .. } => "fullscreen".into(),
        }
    }
}

pub struct Record {
    pub id: u64,
    pub window: Window,
    pub app: String,
    pub pid: Option<i32>,
    pub parent: Option<u64>,
    /// A modal dialog of its parent (xdg-dialog), which keeps the parent from taking focus.
    pub modal: bool,
    /// The remembered box it was asked to open at, applied at map.
    pub planned: Option<Rectangle<i32, Logical>>,
    /// Its place is recorded once it commits at this size.
    pub record_at_size: Option<smithay::utils::Size<i32, Logical>>,
    pub mode: Mode,
    pub minimised: bool,
    /// Its app is hidden.
    pub hidden: bool,
    /// The desktop it is on; 0 until it maps.
    pub desktop: u64,
    /// It asked to be full screen before it mapped.
    pub wants_full_screen: bool,
    /// The output identity and desktop it left when its output went.
    pub home: Option<(String, u64, Point<i32, Logical>)>,
    /// Placed after its first buffer; until then it is not shown.
    pub mapped: bool,
    /// It asked for focus without a fresh activation token.
    pub attention: bool,
    /// Its attention is urgent: the X11 urgency hint.
    pub urgent: bool,
    /// Stacks above the windows that are not, from the Window menu.
    pub keep_on_top: bool,
    /// A player's picture-in-picture window, and where it sits.
    pub pip: Option<pip::Spot>,
    /// The size it last committed, which a dialog sizing itself anew is told from.
    pub committed: smithay::utils::Size<i32, Logical>,
    /// Its client missed a ping and has not answered since.
    pub not_responding: bool,
    /// Drawn away from its box while it opens, comes back or slides in.
    pub motion: Option<motion::WindowMotion>,
    /// Its frame moving to a new box.
    pub morph: Option<motion::Morph>,
    /// It asked the compositor to draw its decorations.
    pub server_side: bool,
    /// How it negotiates decorations, for when title bars are turned on or off.
    pub decoration: Option<Decoration>,
    /// Isle's bar over it.
    pub bar: Option<bars::Bar>,
    /// Its box in the global space: where it is while shown, where it returns to while not.
    pub rect: Rectangle<i32, Logical>,
    suspended: bool,
    /// The registry shows it; `update_shown` decides whether it can be seen.
    in_space: bool,
    /// It is a game: translation, the swap and all but the escape set are off over it.
    pub game: bool,
    /// Its process carries Steam's game label.
    pub steam: bool,
    /// Its process's ancestors, nearest first, once read.
    pub ancestors: Vec<i32>,
    /// A launcher started its process.
    pub launched: bool,
    /// Its surface says it shows a game (wp-content-type).
    pub content_game: bool,
    /// Steam's Big Picture.
    pub big_picture: bool,
    /// Minimised by its app in place of closing, so listed nowhere (Big Picture).
    pub parked: bool,
    /// Parked by its desktop's arrangement: a Stage Manager set not on the stage.
    pub staged_out: bool,
}

impl Record {
    /// In the kept layer: kept on top and on every desktop, not on a Space of its own.
    pub fn kept(&self) -> bool {
        self.keep_on_top && self.desktop == 0
    }

    pub fn shown(&self) -> bool {
        self.mapped && !self.minimised && !self.hidden && !self.staged_out
    }

    /// Its Wayland surface; an X11 window has one once Xwayland has associated it.
    pub fn surface(&self) -> Option<WlSurface> {
        use smithay::wayland::seat::WaylandFocus;
        self.window.wl_surface().map(|s| s.into_owned())
    }

    pub fn x11(&self) -> Option<&smithay::xwayland::X11Surface> {
        self.window.x11_surface()
    }

    /// The toplevel's app id and title; an X11 window's class and title.
    pub fn names(&self) -> (String, String) {
        if let Some(x11) = self.x11() {
            return (x11.class(), x11.title());
        }
        let Some(surface) = self.surface() else {
            return Default::default();
        };
        with_states(&surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .map(|d| {
                    (
                        d.app_id.clone().unwrap_or_default(),
                        d.title.clone().unwrap_or_default(),
                    )
                })
                .unwrap_or_default()
        })
    }

    pub fn send_close(&self) {
        if let Some(toplevel) = self.window.toplevel() {
            toplevel.send_close();
        }
        if let Some(x11) = self.x11() {
            let _ = x11.close();
        }
    }

    /// Asks the client to draw at `size`. An X11 window is told its place too, from its
    /// record, which the move that follows corrects.
    pub fn configure_size(&self, size: smithay::utils::Size<i32, Logical>) {
        if let Some(x11) = self.x11() {
            let _ = x11.configure(Rectangle::new(self.rect.loc, size));
        }
        if let Some(toplevel) = self.window.toplevel() {
            toplevel.with_pending_state(|state| state.size = Some(size));
            if toplevel.is_initial_configure_sent() {
                toplevel.send_pending_configure();
            }
        }
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Whether it changed.
    fn set_suspended(&mut self, suspended: bool) -> bool {
        if self.suspended == suspended {
            return false;
        }
        self.suspended = suspended;
        if let Some(toplevel) = self.window.toplevel() {
            toplevel.with_pending_state(|state| {
                if suspended {
                    state.states.set(xdg_toplevel::State::Suspended);
                } else {
                    state.states.unset(xdg_toplevel::State::Suspended);
                }
            });
            if toplevel.is_initial_configure_sent() {
                toplevel.send_pending_configure();
            }
        }
        true
    }
}

/// A Wayland window's decoration protocol and what the client asked for.
#[derive(Clone, Debug)]
pub enum Decoration {
    Xdg(Option<smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode>),
    Kde {
        object: smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::OrgKdeKwinServerDecoration,
        requested: smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::Mode,
    },
}

/// A window's id, stable for its life and never reused.
struct WindowId(u64);

#[derive(Default)]
pub struct Wm {
    /// Bottom to top, windows not shown among them, so each comes back at its place in the
    /// stack.
    pub records: Vec<Record>,
    /// Ids, most recently focused first.
    pub recent: Vec<u64>,
    next_id: u64,
    /// The desktops shown now, one per output.
    pub current: std::collections::HashSet<u64>,
    /// Kept and picture-in-picture windows on a screen whose full-screen game is in view,
    /// not shown (B30).
    pub under_game: std::collections::HashSet<u64>,
}

impl Wm {
    pub fn get(&self, id: u64) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Record> {
        self.records.iter_mut().find(|r| r.id == id)
    }

    pub fn of(&self, window: &Window) -> Option<&Record> {
        self.get(window_id(window))
    }

    pub fn for_surface(&self, surface: &WlSurface) -> Option<&Record> {
        self.records.iter().find(|r| r.surface().as_ref() == Some(surface))
    }

    /// Moves `id` and the windows it is the parent of to the top of the stack.
    pub fn raise(&mut self, id: u64) {
        let mut moved = Vec::new();
        let mut take = vec![id];
        while let Some(next) = take.pop() {
            if let Some(index) = self.records.iter().position(|r| r.id == next) {
                let record = self.records.remove(index);
                take.extend(
                    self.records
                        .iter()
                        .filter(|r| r.parent == Some(next))
                        .map(|r| r.id),
                );
                moved.push(record);
            }
        }
        self.records.extend(moved);
    }

    pub fn touch(&mut self, id: u64) {
        self.recent.retain(|r| *r != id);
        self.recent.insert(0, id);
    }

    /// The shown modal dialog of `id` that takes its focus, deepest first.
    pub fn modal_of(&self, id: u64) -> Option<u64> {
        let child = self
            .records
            .iter()
            .rev()
            .find(|r| r.parent == Some(id) && r.modal && self.is_shown(r.id))?;
        Some(self.modal_of(child.id).unwrap_or(child.id))
    }

    /// On screen: mapped, neither minimised nor hidden, on a desktop shown now, and its
    /// parent too, since a dialog goes with its parent.
    pub fn is_shown(&self, id: u64) -> bool {
        let Some(record) = self.get(id) else {
            return false;
        };
        record.shown()
            && !self.under_game.contains(&id)
            && (record.desktop == 0 || self.current.contains(&record.desktop))
            && record.parent.is_none_or(|p| self.is_shown(p))
    }

    /// Its layer, a dialog's its parent's: 0 for windows, 1 for those kept on top, 2 for
    /// picture-in-picture, 3 for a window over its caller gone full screen.
    pub fn layer(&self, id: u64) -> u8 {
        self.get(id).map_or(0, |r| match r.parent {
            Some(_) if matches!(r.mode, Mode::FullScreen { .. }) => 3,
            Some(parent) => self.layer(parent),
            None if r.pip.is_some() => 2,
            None => u8::from(r.kept()),
        })
    }

    /// The most recently focused window still shown.
    pub fn most_recent_shown(&self) -> Option<&Record> {
        self.recent
            .iter()
            .filter_map(|id| self.get(*id))
            .find(|r| self.is_shown(r.id))
            .or_else(|| self.records.iter().rev().find(|r| self.is_shown(r.id)))
    }
}

pub fn window_id(window: &Window) -> u64 {
    window.user_data().get::<WindowId>().map_or(0, |id| id.0)
}

impl Isle {
    pub fn notify(&self, event: Event) {
        if matches!(event, Event::WindowsChanged) && self.switcher.is_some() {
            self.switcher_dirty.set(true);
        }
        if matches!(event, Event::WindowsChanged | Event::DesktopsChanged)
            && self.mission.as_ref().is_some_and(|m| m.open())
        {
            self.mission_dirty.set(true);
        }
        if matches!(event, Event::WindowsChanged | Event::DesktopsChanged) {
            self.restore.dirty.set(true);
        }
        if matches!(event, Event::WindowsChanged) {
            self.idle.windows_changed.set(true);
            self.image_copy.dirty.set(true);
        }
        let _ = self.events.send(event);
    }

    /// Takes a new toplevel into the registry; it is shown once it has a buffer and a place.
    pub fn add_window(&mut self, window: Window) -> u64 {
        self.wm.next_id += 1;
        let id = self.wm.next_id;
        window.user_data().insert_if_missing(|| WindowId(id));
        let pid = window
            .toplevel()
            .and_then(|t| self.display_handle.get_client(t.wl_surface().id()).ok())
            .and_then(|c| c.get_credentials(&self.display_handle).ok())
            .map(|c| c.pid);
        self.wm.records.push(Record {
            id,
            window,
            app: String::new(),
            pid,
            parent: None,
            modal: false,
            planned: None,
            record_at_size: None,
            mode: Mode::Floating,
            minimised: false,
            hidden: false,
            desktop: 0,
            wants_full_screen: false,
            home: None,
            mapped: false,
            attention: false,
            urgent: false,
            keep_on_top: false,
            pip: None,
            committed: Default::default(),
            not_responding: false,
            motion: None,
            morph: None,
            server_side: false,
            decoration: None,
            bar: None,
            rect: Rectangle::default(),
            suspended: false,
            in_space: false,
            game: false,
            steam: false,
            ancestors: Vec::new(),
            launched: false,
            content_game: false,
            big_picture: false,
            parked: false,
            staged_out: false,
        });
        id
    }

    pub fn window_by_id(&self, id: u64) -> Option<Window> {
        self.wm.get(id).map(|r| r.window.clone())
    }

    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<Window> {
        self.wm.for_surface(surface).map(|r| r.window.clone())
    }

    /// Makes the `Space` show what the registry says is shown, in its stacking order.
    pub fn sync_space(&mut self) {
        self.stage_release();
        let present: Vec<String> = self.space.outputs().map(Self::output_identity).collect();
        self.wm.current = self
            .desktops
            .rows
            .iter()
            .filter(|(identity, _)| present.contains(identity))
            .filter_map(|(_, row)| row.desktops.get(row.current).map(|d| d.id))
            .collect();
        self.keep_kept_on_every_desktop();
        let games: Vec<smithay::output::Output> = self
            .space
            .outputs()
            .filter(|o| self.full_screen_shown(o).and_then(|id| self.wm.get(id)).is_some_and(|r| r.game))
            .cloned()
            .collect();
        self.wm.under_game = self
            .wm
            .records
            .iter()
            .filter(|r| self.wm.layer(r.id) > 0 && self.output_of(r.id).is_some_and(|o| games.contains(&o)))
            .map(|r| r.id)
            .collect();
        for record in &mut self.wm.records {
            if let Some(loc) = self.space.element_location(&record.window) {
                record.rect = Rectangle::new(loc, record.window.geometry().size);
            }
        }
        let mut changed = false;
        let parked: Vec<u64> = self
            .wm
            .records
            .iter()
            .filter(|r| !self.wm.is_shown(r.id))
            .map(|r| r.id)
            .collect();
        for record in &mut self.wm.records {
            let shown = !parked.contains(&record.id) && record.window.alive();
            let mapped = self.space.element_location(&record.window).is_some();
            if shown && !mapped {
                self.space
                    .map_element(record.window.clone(), record.rect.loc, false);
                changed = true;
            } else if !shown && mapped {
                self.space.unmap_elem(&record.window);
                changed = true;
            }
            record.in_space = shown;
        }
        let in_space: Vec<Window> = self.space.elements().cloned().collect();
        // Records run back to front; windows kept on top go after the rest.
        let mut records: Vec<&Record> = self
            .wm
            .records
            .iter()
            .filter(|r| in_space.contains(&r.window))
            .collect();
        records.sort_by_key(|r| self.wm.layer(r.id));
        let order: Vec<Window> = records.into_iter().map(|r| r.window.clone()).collect();
        if order != in_space {
            for window in &order {
                self.space.raise_element(window, false);
            }
            changed = true;
        }
        self.restack_x11();
        self.sync_bars();
        self.update_shown();
        if changed {
            self.queue_redraw_all();
            self.notify(Event::WindowsChanged);
        }
    }

    /// Suspends each window that cannot be seen: not in the space, wholly behind the opaque
    /// regions of windows above it on every output, or under the lock. While Mission Control
    /// shows every window, none counts as covered.
    pub fn update_shown(&mut self) {
        self.shown_dirty = false;
        let locked = self.lock.locked;
        let spread = self.mission.is_some();
        let outputs: Vec<Rectangle<i32, Logical>> = self
            .space
            .outputs()
            .filter_map(|o| self.space.output_geometry(o))
            .collect();
        let mut opaque: Vec<Rectangle<i32, Logical>> = Vec::new();
        let mut covered: Vec<Window> = Vec::new();
        let front_first: Vec<Window> = self.space.elements().rev().cloned().collect();
        for window in front_first {
            let Some(geometry) = self.space.element_geometry(&window) else {
                continue;
            };
            let on_screen: Vec<_> = outputs.iter().filter_map(|o| o.intersection(geometry)).collect();
            if !spread && Rectangle::subtract_rects_many(on_screen, opaque.iter().copied()).is_empty() {
                covered.push(window.clone());
            }
            if let (Some(surface), Some(loc)) = (
                smithay::wayland::seat::WaylandFocus::wl_surface(&window),
                self.space.element_location(&window),
            ) {
                let origin = loc - window.geometry().loc;
                let regions = smithay::backend::renderer::utils::with_renderer_surface_state(&surface, |s| {
                    s.opaque_regions().map(|r| r.to_vec()).unwrap_or_default()
                })
                .unwrap_or_default();
                opaque.extend(regions.into_iter().map(|r| Rectangle::new(r.loc + origin, r.size)));
            }
        }
        let mut changed = Vec::new();
        for record in &mut self.wm.records {
            let hidden = !record.in_space || locked || covered.contains(&record.window);
            if record.set_suspended(record.mapped && hidden)
                && let Some(surface) = record.surface()
            {
                changed.push((surface, !record.suspended));
            }
        }
        for (surface, shown) in changed {
            self.send_shown(&surface, shown);
        }
    }

    /// Front first.
    pub fn window_infos(&self) -> Vec<WindowInfo> {
        let focus = self.seat.get_keyboard().and_then(|k| k.current_focus());
        let focused = focus.as_ref().and_then(|f| f.surface());
        let mut records: Vec<&Record> = self.wm.records.iter().filter(|r| r.mapped).collect();
        // As drawn: the kept layer over the rest, picture-in-picture over both.
        records.sort_by_key(|r| self.wm.layer(r.id));
        records
            .into_iter()
            .rev()
            .map(|record| {
                let (app_id, title) = record.names();
                let rect = self
                    .space
                    .element_geometry(&record.window)
                    .unwrap_or(record.rect);
                let output = self
                    .space
                    .outputs()
                    .find(|o| {
                        self.space
                            .output_geometry(o)
                            .is_some_and(|g| g.overlaps(rect))
                    })
                    .map(|o| o.name())
                    .unwrap_or_default();
                WindowInfo {
                    id: record.id,
                    app_id,
                    app: record.app.clone(),
                    title,
                    output,
                    focused: focused.is_some() && focused == record.surface().as_ref(),
                    x: rect.loc.x,
                    y: rect.loc.y,
                    width: rect.size.w,
                    height: rect.size.h,
                    mode: record.mode.name(),
                    minimised: record.minimised,
                    hidden: record.hidden,
                    parent: record.parent.unwrap_or(0),
                    attention: record.attention,
                    urgent: record.urgent,
                    not_responding: record.not_responding,
                    desktop: self.desktop_index(record.id),
                    game: record.game,
                    pid: record.pid.unwrap_or(0),
                }
            })
            .collect()
    }

    pub fn plane_trace(&self, output: &str, since: u64) -> Option<isle_ipc::PlaneTrace> {
        let output = self.space.outputs().find(|o| o.name() == output)?;
        let state = crate::redraw::OutputState::of(output).borrow();
        Some(state.trace.report(&output.name(), since))
    }

    pub fn reset_plane_trace(&self, output: &str) -> Option<()> {
        let output = self.space.outputs().find(|o| o.name() == output)?;
        crate::redraw::OutputState::of(output).borrow_mut().trace.reset();
        Some(())
    }
}

impl State {
    /// Shows `id`, un-minimising it, showing its app and moving its output's view to its
    /// desktop, then focuses it.
    pub fn activate(&mut self, id: u64) -> bool {
        let Some((app, desktop)) = self.isle.wm.get(id).map(|r| (r.app.clone(), r.desktop)) else {
            return false;
        };
        self.desktop_touched(id);
        // Its desktop comes into view, sliding as a switch does.
        let mut slide = None;
        if let Some((identity, index)) = self.isle.desktops.locate(desktop)
            && self.isle.desktops.rows[identity].current != index
        {
            let identity = identity.to_owned();
            let current = self.isle.desktops.rows[&identity].current;
            let step = if index > current { 1 } else { -1 };
            let output = self
                .isle
                .space
                .outputs()
                .find(|o| Isle::output_identity(o) == identity)
                .cloned();
            if let Some(output) = &output {
                self.slide_out(output, step, None);
            }
            let row = self.isle.desktops.rows.get_mut(&identity).unwrap();
            row.current = index;
            // Automatic rearranging: the desktop left goes to just after the one shown, when
            // both are plain desktops.
            if self.isle.settings.mission_control.rearrange_desktops
                && row.desktops[current].kind == desktops::Kind::Normal
                && row.desktops[index].kind == desktops::Kind::Normal
            {
                let left = row.desktops.remove(current);
                let shown = row.desktops.iter().position(|d| d.id == desktop).unwrap_or(0);
                row.desktops.insert(shown + 1, left);
                row.current = shown;
            }
            self.isle.notify(Event::DesktopsChanged);
            slide = output.map(|o| (o, step));
        }
        if self.isle.wm.get(id).is_some_and(|r| r.hidden) {
            self.set_app_hidden(&app, false);
        }
        if let Some(record) = self.isle.wm.get_mut(id) {
            record.minimised = false;
        }
        self.isle.sync_space();
        if let Some((output, step)) = slide {
            self.apply_stage(&output);
            self.slide_in(&output, step, None);
        }
        self.stage_activated(id);
        let window = self.isle.window_by_id(id);
        self.set_focus(window.as_ref());
        true
    }

    pub fn minimise(&mut self, id: u64) -> bool {
        let Some(record) = self.isle.wm.get(id) else {
            return false;
        };
        if matches!(record.mode, Mode::FullScreen { .. }) {
            return false;
        }
        let target = self.isle.minimise_target(id);
        self.animate_leaving(id, target);
        let record = self.isle.wm.get_mut(id).unwrap();
        record.minimised = true;
        self.after_parking(id);
        true
    }

    pub fn unminimise(&mut self, id: u64) -> bool {
        if !self.isle.wm.get(id).is_some_and(|r| r.minimised) {
            return self.isle.wm.get(id).is_some();
        }
        let target = self.isle.minimise_target(id);
        let done = self.activate(id);
        self.animate_arriving(id, target);
        done
    }

    /// Hides or shows every window of `app`; false when it has none.
    pub fn set_app_hidden(&mut self, app: &str, hidden: bool) -> bool {
        let ids: Vec<u64> = self
            .isle
            .wm
            .records
            .iter()
            // Picture-in-picture plays on while its app is hidden.
            .filter(|r| r.app == app && r.pip.is_none())
            .map(|r| r.id)
            .collect();
        if hidden {
            for id in &ids {
                self.animate_leaving(*id, None);
            }
        }
        let was_shown: Vec<u64> = ids
            .iter()
            .copied()
            .filter(|id| self.isle.wm.is_shown(*id))
            .collect();
        for id in &ids {
            self.isle.wm.get_mut(*id).unwrap().hidden = hidden;
        }
        if !hidden {
            self.isle.sync_space();
            let appearing: Vec<u64> = ids
                .iter()
                .copied()
                .filter(|id| !was_shown.contains(id) && self.isle.wm.is_shown(*id))
                .collect();
            for id in appearing {
                self.animate_showing(id);
            }
        }
        match (hidden, ids.first()) {
            (_, None) => return false,
            (true, Some(id)) => self.after_parking(*id),
            (false, Some(_)) => self.isle.sync_space(),
        }
        true
    }

    /// Moves and sizes `id` to `rect` in the global space.
    pub fn set_box(&mut self, id: u64, rect: Rectangle<i32, Logical>) -> bool {
        let Some(record) = self.isle.wm.get_mut(id) else {
            return false;
        };
        record.configure_size(rect.size);
        record.record_at_size = Some(rect.size);
        self.move_window(id, rect.loc);
        true
    }

    /// After `id` left the screen: the `Space` follows, and focus moves on if it was there.
    fn after_parking(&mut self, id: u64) {
        let had_focus = self.focused_window() == Some(id)
            || self
                .focused_window()
                .and_then(|f| self.isle.wm.get(f))
                .is_some_and(|r| !self.isle.wm.is_shown(r.id));
        self.isle.sync_space();
        if had_focus {
            self.focus_next();
        }
    }

    /// The window that has the keyboard, by id.
    pub fn focused_window(&self) -> Option<u64> {
        let focus = self.isle.seat.get_keyboard()?.current_focus()?;
        self.isle.wm.for_surface(focus.surface()?).map(|r| r.id)
    }

    /// A toplevel went: it leaves the registry, and focus moves on if it had it.
    pub fn remove_window(&mut self, surface: &WlSurface) {
        let Some(id) = self.isle.wm.for_surface(surface).map(|r| r.id) else {
            return;
        };
        self.isle.menus.forget(id);
        // The bar speaks for the window it was revealed over; with that gone, it goes.
        if self.isle.bar.window == Some(id) && self.isle.bar.output.is_some() {
            self.hide_bar();
            self.isle.bar.window = None;
        }
        self.isle
            .menus
            .addresses
            .remove(&smithay::reexports::wayland_server::Resource::id(surface));
        if self.isle.wm.get(id).is_some_and(|r| r.mapped) {
            self.animate_leaving(id, None);
        }
        self.isle.shadow_cache.borrow_mut().retain(|(w, _), _| *w != id);
        self.close_alert(id);
        self.isle.shell.detach(id);
        self.isle.scrims.borrow_mut().remove(&id);
        let record = self.isle.wm.get(id).unwrap();
        let id = record.id;
        let window = record.window.clone();
        let full_screen = match &record.mode {
            Mode::FullScreen { origin, .. } => Some((record.desktop, *origin)),
            _ => None,
        };
        let app = record.app.clone();
        self.isle.queue_redraw_for_window(&window);
        self.isle.space.unmap_elem(&window);
        self.cast_window_closed(id);
        self.isle.wm.records.retain(|r| r.id != id);
        self.restore_window_gone(id);
        if !self.isle.wm.records.iter().any(|r| r.app == app && r.mapped) {
            self.app_windowless(&app);
        }
        self.isle.wm.recent.retain(|r| *r != id);
        self.stage_window_gone(id);
        // A window's sheets and dialogs go with it, another app's file panel included.
        for record in &mut self.isle.wm.records {
            if record.parent == Some(id) {
                record.parent = None;
                record.send_close();
            }
        }
        self.isle.notify(Event::WindowsChanged);
        self.isle.pings.retain(|(_, i)| *i != id);
        self.finish_quits();
        if let Some((desktop, origin)) = full_screen
            && !self.split_lost(desktop, id)
        {
            self.full_screen_window_gone(desktop, origin);
        }
        let keyboard = self.isle.seat.get_keyboard().unwrap();
        if keyboard
            .current_focus()
            .is_none_or(|f| f.surface() == Some(surface) || !f.alive())
        {
            self.focus_next();
        }
    }

    /// A window whose client attached a null buffer: it leaves the screen and waits to be
    /// configured again, keeping its record.
    pub fn unmap_window(&mut self, id: u64) {
        let Some(record) = self.isle.wm.get_mut(id) else {
            return;
        };
        let full_screen = match &record.mode {
            Mode::FullScreen { origin, .. } => Some((record.desktop, *origin)),
            _ => None,
        };
        record.mapped = false;
        record.mode = Mode::Floating;
        record.bar = None;
        record.motion = None;
        record.morph = None;
        let window = record.window.clone();
        self.isle.shell.detach(id);
        self.close_alert(id);
        self.isle.queue_redraw_for_window(&window);
        self.isle.space.unmap_elem(&window);
        if let Some((desktop, origin)) = full_screen
            && !self.split_lost(desktop, id)
        {
            self.full_screen_window_gone(desktop, origin);
        }
        self.isle.notify(Event::WindowsChanged);
        if self.focused_window().is_none_or(|f| f == id) {
            self.focus_next();
        }
    }

    /// Focuses the most recently focused window still shown, after the focused one went.
    pub fn focus_next(&mut self) {
        let next = self.isle.wm.most_recent_shown().map(|r| r.window.clone());
        self.set_focus(next.as_ref());
    }
}

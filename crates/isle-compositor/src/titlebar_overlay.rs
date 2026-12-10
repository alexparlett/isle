//! `isle_titlebar_v1`: a window that takes server-side decorations asks for its bar to be
//! transparent, as on macOS, and Isle draws only the traffic lights over the window's own
//! toolbar at the inset it names (`p13-settings.md` choice 14); and a window floats over its
//! caller without its keyboard, as Quick Look does (`p15-files.md` choice 27); and a window
//! is told whether it is shown, which winit drops from xdg-shell (`p19a-monitor.md` choice 14);
//! menus by a window are `menus/surface.rs`'s.

use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::wl_surface::WlSurface,
};

use crate::state::{Isle, State};

#[allow(
    missing_docs,
    clippy::all,
    non_upper_case_globals,
    non_camel_case_types,
    unused_imports
)]
pub mod protocol {
    use smithay::reexports::wayland_server;
    use smithay::reexports::wayland_server::protocol::*;

    pub mod __interfaces {
        use smithay::reexports::wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../data/protocols/isle-titlebar-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_server_code!("../../data/protocols/isle-titlebar-v1.xml");
}

use protocol::{
    isle_drag_v1::{self, IsleDragV1},
    isle_float_v1::{self, IsleFloatV1},
    isle_menu_v1::IsleMenuV1,
    isle_titlebar_manager_v1::{self, IsleTitlebarManagerV1},
    isle_titlebar_v1::{self, IsleTitlebarV1},
    isle_visibility_v1::{self, IsleVisibilityV1},
};

pub fn create_global(dh: &DisplayHandle) {
    dh.create_global::<State, IsleTitlebarManagerV1, ()>(6, ());
}

/// A window floating over its caller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Float {
    /// An xdg-foreign handle, or `isle:` and a shell surface's name.
    pub over: String,
    /// It takes the keyboard when it activates itself, not only on a click into its top band.
    pub on_request: bool,
    /// It takes the keyboard as an ordinary window does: as it maps and on any click into it.
    pub normal: bool,
    /// Where in the caller it opens from.
    pub from: Option<(i32, i32, i32, i32)>,
}

impl Float {
    /// The shell surface it floats over, when its caller is one of Isle's own.
    pub fn over_shell(&self) -> Option<&str> {
        self.over.strip_prefix("isle:")
    }

    /// The X11 window it floats over, by the portal's `x11:` handle (P20a choice 21).
    pub fn over_x11(&self) -> Option<u32> {
        u32::from_str_radix(self.over.strip_prefix("x11:")?.trim_start_matches("0x"), 16).ok()
    }
}

impl Isle {
    /// The float `id` is, when it is one.
    pub fn float_of(&self, id: u64) -> Option<&Float> {
        let surface = self.wm.get(id)?.surface()?;
        self.floats.get(&surface.id())
    }

    /// The window a float hangs from: its caller's, through the handle it exported.
    pub fn float_parent(&self, surface: &WlSurface) -> Option<u64> {
        let float = self.floats.get(&surface.id())?;
        if float.over_shell().is_some() {
            return None;
        }
        if let Some(xid) = float.over_x11() {
            return self.wm.records.iter().find(|r| r.x11().is_some_and(|x| x.window_id() == xid)).map(|r| r.id);
        }
        let caller = self.xdg_foreign_state.exported_surface(&float.over)?;
        self.wm.for_surface(&caller).map(|r| r.id)
    }

    /// The window a click on `window` at `at` focuses: a float takes the keyboard only from a
    /// click into its top band, unless it asked for the normal keyboard, and otherwise leaves it
    /// with its caller, raised with it.
    pub fn click_focus(
        &mut self,
        window: Option<smithay::desktop::Window>,
        at: smithay::utils::Point<f64, smithay::utils::Logical>,
    ) -> Option<smithay::desktop::Window> {
        let id = crate::wm::window_id(window.as_ref()?);
        if self.float_of(id).is_none_or(|f| f.normal) {
            return window;
        }
        let frame = self.frame(id)?;
        let band = self.shell.theme().tokens.size_toolbar as f64;
        if at.y - (frame.loc.y as f64) < band {
            return window;
        }
        self.wm.raise(id);
        let caller = self.wm.get(id)?.parent?;
        self.window_by_id(caller)
    }

    /// Whether `id` floats over its caller and goes full screen in place, as Quick Look; a
    /// panel over an X11 window is a dialog in all else.
    pub fn full_screen_in_place(&self, id: u64) -> bool {
        self.float_of(id).is_some_and(|f| f.over_x11().is_none())
    }

    /// Whether `id` can be minimised: not a dialog, which goes with its parent, nor a float.
    pub fn can_minimise(&self, id: u64) -> bool {
        self.wm.get(id).is_some_and(|r| r.parent.is_none()) && self.float_of(id).is_none()
    }

    /// The windows floating over a shell surface, drawn above the shell's overlays.
    pub fn floats_over_shell(&self) -> Vec<u64> {
        self.wm
            .records
            .iter()
            .filter(|r| r.mapped && r.surface().and_then(|s| self.floats.get(&s.id())).is_some_and(|f| f.over_shell().is_some()))
            .map(|r| r.id)
            .collect()
    }

    /// The window under `pos` as drawn: a float over a shell surface, then the stack.
    pub fn window_under(&self, pos: smithay::utils::Point<f64, smithay::utils::Logical>) -> Option<smithay::desktop::Window> {
        use smithay::desktop::space::SpaceElement;
        self.floats_over_shell()
            .iter()
            .rev()
            .filter_map(|&id| self.window_by_id(id))
            .find(|w| {
                self.space
                    .element_location(w)
                    .is_some_and(|loc| w.is_in_input_region(&(pos - (loc - w.geometry().loc).to_f64())))
            })
            .or_else(|| self.space.element_under(pos).map(|(w, _)| w.clone()))
    }

    /// The lights' inset over `id`, when it asked for a transparent bar.
    pub fn titlebar_overlay(&self, id: u64) -> Option<(i32, i32)> {
        let surface = self.wm.get(id)?.surface()?;
        self.titlebar_overlays.get(&surface.id()).copied()
    }
}

impl State {
    fn set_titlebar_overlay(&mut self, surface: &WlSurface, inset: Option<(i32, i32)>) {
        match inset {
            Some(inset) => self.isle.titlebar_overlays.insert(surface.id(), inset),
            None => self.isle.titlebar_overlays.remove(&surface.id()),
        };
        if let Some(id) = self.isle.wm.for_surface(surface).map(|r| r.id) {
            self.isle.sync_bars();
            self.isle.place_bar(id);
            self.isle.queue_redraw_all();
        }
    }
}

impl GlobalDispatch<IsleTitlebarManagerV1, ()> for State {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<IsleTitlebarManagerV1>,
        _data: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl Dispatch<IsleTitlebarManagerV1, ()> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &IsleTitlebarManagerV1,
        request: isle_titlebar_manager_v1::Request,
        _data: &(),
        _dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            isle_titlebar_manager_v1::Request::GetTitlebar { id, surface } => {
                init.init(id, surface);
            }
            isle_titlebar_manager_v1::Request::GetFloat { id, surface } => {
                state.isle.floats.insert(surface.id(), Float::default());
                init.init(id, surface);
            }
            isle_titlebar_manager_v1::Request::GetVisibility { id, surface } => {
                let visibility = init.init(id, surface.clone());
                let suspended = state.isle.wm.for_surface(&surface).is_some_and(|r| r.suspended());
                visibility.shown(u32::from(!suspended));
                state.isle.visibility.entry(surface.id()).or_default().push(visibility);
            }
            isle_titlebar_manager_v1::Request::GetDrag { id, surface } => {
                let drag = init.init(id, surface);
                state.isle.drag_objects.push(drag);
            }
            isle_titlebar_manager_v1::Request::GetMenu { id, surface } => {
                init.init::<IsleMenuV1, _>(id, surface);
            }
            isle_titlebar_manager_v1::Request::Destroy => {}
        }
    }
}

impl Dispatch<IsleTitlebarV1, WlSurface> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &IsleTitlebarV1,
        request: isle_titlebar_v1::Request,
        surface: &WlSurface,
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        match request {
            isle_titlebar_v1::Request::SetOverlay { x, y } => {
                state.set_titlebar_overlay(surface, Some((x, y)));
                let height = state.isle.shell.theme().tokens.size_titlebar.round() as u32;
                resource.controls(isle_shell::chrome::LIGHTS_END as u32, height);
            }
            isle_titlebar_v1::Request::UnsetOverlay | isle_titlebar_v1::Request::Destroy => {
                state.set_titlebar_overlay(surface, None);
            }
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        _resource: &IsleTitlebarV1,
        surface: &WlSurface,
    ) {
        state.isle.titlebar_overlays.remove(&surface.id());
    }
}

impl Dispatch<IsleFloatV1, WlSurface> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &IsleFloatV1,
        request: isle_float_v1::Request,
        surface: &WlSurface,
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        let Some(float) = state.isle.floats.get_mut(&surface.id()) else {
            return;
        };
        match request {
            isle_float_v1::Request::SetFloatOver { handle } => {
                float.over = handle;
                if let Some(id) = state.isle.wm.for_surface(surface).map(|r| r.id) {
                    state.unplan_child(id);
                }
            }
            isle_float_v1::Request::SetKeyboard { keyboard } => {
                let keyboard = keyboard.into_result();
                float.on_request = matches!(keyboard, Ok(isle_float_v1::Keyboard::OnRequest | isle_float_v1::Keyboard::Normal));
                float.normal = matches!(keyboard, Ok(isle_float_v1::Keyboard::Normal));
            }
            isle_float_v1::Request::OpenFrom { x, y, width, height } => float.from = Some((x, y, width, height)),
            isle_float_v1::Request::Destroy => {
                state.isle.floats.remove(&surface.id());
            }
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        _resource: &IsleFloatV1,
        surface: &WlSurface,
    ) {
        state.isle.floats.remove(&surface.id());
    }
}

impl Dispatch<IsleVisibilityV1, WlSurface> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &IsleVisibilityV1,
        request: isle_visibility_v1::Request,
        surface: &WlSurface,
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        match request {
            isle_visibility_v1::Request::Destroy => state.isle.forget_visibility(surface, resource),
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &IsleVisibilityV1,
        surface: &WlSurface,
    ) {
        state.isle.forget_visibility(surface, resource);
    }
}

impl Dispatch<IsleDragV1, WlSurface> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &IsleDragV1,
        request: isle_drag_v1::Request,
        _surface: &WlSurface,
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        match request {
            isle_drag_v1::Request::Destroy => state.isle.drag_objects.retain(|r| r != resource),
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &IsleDragV1,
        _surface: &WlSurface,
    ) {
        state.isle.drag_objects.retain(|r| r != resource);
    }
}

impl Isle {
    /// Sends the wheel to the drag objects of the toplevel holding `surface`, at `at` in
    /// that surface's points.
    pub fn send_drag_axis(&self, surface: &WlSurface, at: (f64, f64), frame: &smithay::input::pointer::AxisFrame) {
        let mut root = surface.clone();
        while let Some(parent) = smithay::wayland::compositor::get_parent(&root) {
            root = parent;
        }
        let (amount, steps) = match frame.v120 {
            Some((x, y)) => ((f64::from(x) / 120.0, f64::from(y) / 120.0), 1),
            None => (frame.axis, 0),
        };
        for drag in self.drag_objects.iter().filter(|d| d.data() == Some(&root)) {
            drag.axis(at.0, at.1, amount.0, amount.1, steps);
        }
    }

    fn forget_visibility(&mut self, surface: &WlSurface, resource: &IsleVisibilityV1) {
        if let Some(list) = self.visibility.get_mut(&surface.id()) {
            list.retain(|r| r != resource);
            if list.is_empty() {
                self.visibility.remove(&surface.id());
            }
        }
    }

    /// Tells `surface`'s visibility objects whether it is shown.
    pub fn send_shown(&self, surface: &WlSurface, shown: bool) {
        for resource in self.visibility.get(&surface.id()).into_iter().flatten() {
            resource.shown(u32::from(shown));
        }
    }
}

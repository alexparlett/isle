use smithay::{
    backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state},
    reexports::wayland_server::{
        Client,
        protocol::{wl_buffer, wl_surface::WlSurface},
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            CompositorClientState, CompositorHandler, CompositorState, get_parent,
            is_sync_subsurface,
        },
        shm::{ShmHandler, ShmState},
    },
};


use crate::state::{ClientState, State};

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.isle.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        if let Some(xwayland) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &xwayland.compositor_state;
        }
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        crate::sync::hold_unready_buffers(surface);
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if crate::colour_management::changed_at_commit(surface) {
            self.isle.colour_epoch.set(self.isle.colour_epoch.get() + 1);
            self.isle.queue_redraw_all();
        }

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            match self.isle.wm.for_surface(&root).map(|r| (r.id, r.mapped)) {
                Some((id, false)) => self.commit_unmapped(id, &root),
                Some((id, true))
                    if self.isle.wm.get(id).is_some_and(|r| r.window.toplevel().is_some())
                        && !with_renderer_surface_state(&root, |s| s.buffer().is_some())
                            .unwrap_or(false) =>
                {
                    self.unmap_window(id);
                }
                Some((id, true)) => {
                    *self.isle.perf.commits.entry(id).or_default() += 1;
                    let window = self.isle.window_by_id(id).unwrap();
                    window.on_commit();
                    self.isle.queue_redraw_for_window(&window);
                    self.isle.place_bar(id);
                    if let Some(switcher) = self.isle.switcher.as_mut() {
                        switcher.stale.insert(id);
                    }
                    if let Some(mission) = self.isle.mission.as_mut() {
                        mission.stale.insert(id);
                    }
                    let record = self.isle.wm.get_mut(id).unwrap();
                    if record.record_at_size == Some(window.geometry().size) {
                        record.record_at_size = None;
                        self.isle.record_place(id);
                    }
                    self.check_borderless(id);
                    self.check_content_type(id, &root);
                }
                None => {
                    self.isle.perf.other_commits += 1;
                    if self.isle.unmanaged.iter().any(|w| {
                        use smithay::wayland::seat::WaylandFocus;
                        w.wl_surface().is_some_and(|s| *s == root)
                    }) {
                        self.isle.queue_redraw_all();
                    }
                }
            }
        }

        if self.isle.dnd_icon.as_ref() == Some(surface) {
            self.isle.dnd_icon_offset += crate::dnd::take_offset(surface);
            self.isle.queue_redraw_all();
        }
        if self.commit_layer(surface) {
            return;
        }
        self.commit_popup(surface);
        self.handle_resize_commit(surface);
        self.pip_committed(surface);
        if let Some(id) = self.isle.wm.for_surface(surface).map(|r| r.id) {
            self.dialog_resized(id);
        }
        if let smithay::input::pointer::CursorImageStatus::Surface(cursor) =
            &self.isle.cursor_status
            && cursor == surface
        {
            self.isle.queue_redraw_all();
        }
    }
}

impl State {
    /// A toplevel's first commit gets its initial configure; its first buffer maps it,
    /// centred on the active output and focused.
    fn commit_unmapped(&mut self, id: u64, surface: &WlSurface) {
        let window = self.isle.window_by_id(id).unwrap();
        // An X11 window maps by its window manager's request, not by a commit.
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        if !toplevel.is_initial_configure_sent() {
            self.plan_window(id);
            toplevel.send_configure();
            return;
        }
        window.on_commit();
        let has_buffer =
            with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false);
        if !has_buffer {
            return;
        }
        self.map_window(id);
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.isle.shm_state
    }
}

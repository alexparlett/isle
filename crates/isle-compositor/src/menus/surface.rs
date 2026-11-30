//! Menus by a window (`isle_menu_v1`): the app's DBusMenu tree read and drawn by the shell in
//! the window menu's surface, placed by the window, and the choice sent back
//! (`p20a-windows.md` choices 14 and 15).

use std::{collections::HashMap, rc::Rc};

use futures_util::StreamExt;

use isle_keys::chord::Chord;
use isle_menus::{Activation, Node, Toggle};
use isle_ui::{MenuEntry, MenuEvent, MenuItem, menu::Mark};
use smithay::{
    reexports::wayland_server::{
        Client, DataInit, Dispatch, DisplayHandle, Resource, protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size},
};
use tracing::{debug, warn};

use crate::{
    menubar::{Command, Labels, Roles},
    state::State,
    titlebar_overlay::protocol::isle_menu_v1::{self, IsleMenuV1, OpenedBy, Side},
};

type Rect = Rectangle<i32, Logical>;

/// The menu a window asked for, from the request until it closes.
pub struct AppMenu {
    resource: IsleMenuV1,
    window: u64,
    service: String,
    path: String,
    /// The rectangle it opens by, in the global space.
    anchor: Rect,
    below: bool,
    /// Opened from the keyboard: its first item selected.
    by_key: bool,
    /// Which show this is, so a tree read for an earlier one is dropped.
    generation: u64,
    /// The tree once read; the surface is open from then on.
    nodes: Option<Vec<Node>>,
    /// Each drawn item's DBusMenu id, by the id the drawn menu gives it.
    ids: HashMap<u64, i32>,
    /// Submenus the app fills only on asking, by the drawn id.
    fills: HashMap<u64, i32>,
    /// Standard items Isle runs itself, by the drawn id.
    commands: HashMap<u64, Command>,
    /// Reads the tree again whenever the app says it changed, while the menu is open.
    watch: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for AppMenu {
    fn drop(&mut self) {
        if let Some(watch) = self.watch.take() {
            watch.abort();
        }
    }
}

/// Where a menu opens by `anchor` on `screen`: the surface's rectangle (the root menu and
/// room for one submenu beside it) and whether it is drawn against its trailing edge.
/// `root` is the root menu's size; `extent` the surface's.
pub fn place(anchor: Rect, below: bool, root: Size<i32, Logical>, extent: Size<i32, Logical>, screen: Rect, margin: i32) -> (Rect, bool) {
    let (left, top) = (screen.loc.x + margin, screen.loc.y + margin);
    let (right, bottom) = (
        screen.loc.x + screen.size.w - margin,
        screen.loc.y + screen.size.h - margin,
    );
    let (x, flip_x, y, flip_y) = if below {
        let x = anchor.loc.x;
        let y = anchor.loc.y + anchor.size.h;
        (x, anchor.loc.x + anchor.size.w, y, anchor.loc.y - root.h)
    } else {
        let x = anchor.loc.x + anchor.size.w;
        (x, anchor.loc.x, anchor.loc.y, anchor.loc.y + anchor.size.h - root.h)
    };
    let y = if y + root.h <= bottom { y } else { flip_y };
    let y = y.min(bottom - extent.h).max(top);
    let (x, leading) = if x + extent.w <= right {
        (x, false)
    } else if flip_x - root.w >= left {
        (flip_x - extent.w, true)
    } else {
        (right - extent.w, false)
    };
    let x = x.max(left).min(right - extent.w).max(left);
    (Rectangle::new((x, y).into(), extent), leading)
}

impl State {
    fn show_app_menu(&mut self, resource: &IsleMenuV1, surface: &WlSurface, service: String, path: String, rect: Rect, side: Side, by_key: bool) {
        self.end_app_menu();
        self.app_menu_chose(None);
        let Some(id) = self.isle.wm.for_surface(surface).map(|r| r.id) else {
            resource.closed();
            return;
        };
        let pointer = self.isle.seat.get_pointer().map(|p| p.current_location());
        let under = pointer
            .and_then(|at| self.isle.window_under(at))
            .and_then(|w| self.isle.wm.records.iter().find(|r| r.window == w).map(|r| r.id));
        let origin = self
            .isle
            .wm
            .get(id)
            .and_then(|r| self.isle.space.element_geometry(&r.window))
            .map(|g| g.loc);
        let (Some(origin), true) = (origin, self.focused_window() == Some(id) || under == Some(id)) else {
            debug!(id, "a menu asked for by a window without focus");
            resource.closed();
            return;
        };
        let (Some(conn), Some(runtime), Some(to_loop)) = (
            self.isle.menus.conn.clone(),
            self.isle.worker.clone(),
            self.isle.to_loop.clone(),
        ) else {
            resource.closed();
            return;
        };
        let generation = self.isle.bar.next_generation();
        self.isle.menus.by_window = Some(AppMenu {
            resource: resource.clone(),
            window: id,
            service: service.clone(),
            path: path.clone(),
            anchor: Rectangle::new(origin + rect.loc, rect.size),
            below: side == Side::Below,
            by_key,
            generation,
            nodes: None,
            ids: HashMap::new(),
            fills: HashMap::new(),
            commands: HashMap::new(),
            watch: None,
        });
        runtime.spawn(async move {
            let nodes = isle_menus::dbusmenu::fetch_submenu(&conn, &service, &path, 0).await;
            to_loop.post(move |state| state.app_menu_read(generation, nodes));
        });
    }

    fn app_menu_read(&mut self, generation: u64, nodes: zbus::Result<Vec<Node>>) {
        let Some(menu) = self.isle.menus.by_window.as_mut().filter(|m| m.generation == generation) else {
            return;
        };
        match nodes {
            Ok(nodes) if !nodes.is_empty() => menu.nodes = Some(nodes),
            Ok(_) => {
                self.end_app_menu();
                return;
            }
            Err(err) => {
                warn!("the menu could not be read: {err}");
                self.end_app_menu();
                return;
            }
        }
        if !self.draw_app_menu(true) {
            self.end_app_menu();
            return;
        }
        self.watch_app_menu();
    }

    /// Redraws the open menu whenever the app says its tree changed, a burst at a time.
    fn watch_app_menu(&mut self) {
        let (Some(conn), Some(runtime), Some(to_loop)) = (
            self.isle.menus.conn.clone(),
            self.isle.worker.clone(),
            self.isle.to_loop.clone(),
        ) else {
            return;
        };
        let Some(menu) = self.isle.menus.by_window.as_mut() else {
            return;
        };
        let (service, path, generation) = (menu.service.clone(), menu.path.clone(), menu.generation);
        menu.watch = Some(runtime.spawn(async move {
            let Ok(changes) = isle_menus::dbusmenu::changes(&conn, &service, &path).await else {
                return;
            };
            let mut changes = Box::pin(changes);
            while changes.next().await.is_some() {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                while futures_util::FutureExt::now_or_never(changes.next()).flatten().is_some() {}
                let Ok(nodes) = isle_menus::dbusmenu::fetch_submenu(&conn, &service, &path, 0).await else {
                    continue;
                };
                to_loop.post(move |state| state.app_menu_changed(generation, nodes));
            }
        }));
    }

    fn app_menu_changed(&mut self, generation: u64, nodes: Vec<Node>) {
        let Some(menu) = self.isle.menus.by_window.as_mut().filter(|m| m.generation == generation) else {
            return;
        };
        if nodes.is_empty() {
            self.end_app_menu();
            return;
        }
        menu.nodes = Some(nodes);
        self.draw_app_menu(false);
    }

    /// Puts the menu's entries in the window menu's surface, opening it by the window when
    /// `open`; false when there is nowhere to put it.
    fn draw_app_menu(&mut self, open: bool) -> bool {
        let labels = self.labels();
        let Some(window) = self.isle.menus.by_window.as_ref().map(|m| m.window) else {
            return false;
        };
        let roles = self.menu_roles(&self.isle.bar_app().1, Some(window));
        let Some(menu) = self.isle.menus.by_window.as_mut() else {
            return false;
        };
        let Some(nodes) = &menu.nodes else {
            return false;
        };
        let mut built = Built {
            labels,
            roles,
            ids: HashMap::new(),
            fills: HashMap::new(),
            commands: HashMap::new(),
            next: 1,
        };
        let entries = built.entries(nodes);
        menu.ids = built.ids;
        menu.fills = built.fills;
        menu.commands = built.commands;
        let (window, anchor, below, by_key, generation) = (menu.window, menu.anchor, menu.below, menu.by_key, menu.generation);
        let theme = self.isle.shell.theme().clone();
        let root_w = isle_ui::menu::width(&theme, &entries).ceil() as i32;
        let root_h = isle_ui::menu::height(&theme, &entries).ceil() as i32;
        let (extent_w, _) = isle_ui::menu::extent(&theme, &entries);
        let sub_h = entries
            .iter()
            .filter_map(MenuEntry::item)
            .filter_map(|i| i.submenu.as_ref())
            .map(|sub| isle_ui::menu::height(&theme, sub).ceil() as i32)
            .max()
            .unwrap_or(0);
        let Some(output) = self
            .isle
            .space
            .outputs()
            .find(|o| self.isle.space.output_geometry(o).is_some_and(|g| g.contains(anchor.loc)))
            .cloned()
            .or_else(|| self.isle.output_of(window))
        else {
            return false;
        };
        let Some(screen) = self.isle.space.output_geometry(&output) else {
            return false;
        };
        let space = theme.tokens.space_s.round() as i32;
        let (rect, leading) = place(
            anchor,
            below,
            (root_w, root_h).into(),
            (extent_w.ceil() as i32, root_h.max(sub_h)).into(),
            screen,
            space,
        );
        let model = isle_shell::placed_menu::MenuModel {
            entries: Rc::new(entries),
            by_key,
            generation,
            leading,
        };
        let surface = self.isle.bar.window_menu.clone();
        surface.set_model(model.clone());
        self.isle.shell.with_root("window-menu", || surface.set(model));
        if open {
            let place = isle_shell::OutputPlace {
                output: output.clone(),
                geometry: screen,
                scale: output.current_scale().fractional_scale(),
            };
            let m = isle_shell::placed_menu::menu_margin(&theme);
            self.isle.shell.open_placed(
                "window-menu",
                &place,
                Rectangle::new(
                    rect.loc - screen.loc - Point::<i32, Logical>::from((m, m)),
                    rect.size + Size::<i32, Logical>::from((2 * m, 2 * m)),
                ),
            );
            self.open_surface("window-menu");
        }
        true
    }

    /// The window menu's surface chose for a window's menu; false when the menu is not one.
    pub fn app_menu_event(&mut self, event: &MenuEvent) -> bool {
        let Some(menu) = self.isle.menus.by_window.as_ref().filter(|m| m.nodes.is_some()) else {
            return false;
        };
        match event {
            MenuEvent::Chosen(drawn) => {
                if let Some(command) = menu.commands.get(drawn).cloned() {
                    self.close_surface("window-menu");
                    self.run_command(command);
                    return true;
                }
                if let (Some(&id), Some(conn), Some(runtime), Some(to_loop)) = (
                    menu.ids.get(drawn),
                    self.isle.menus.conn.clone(),
                    self.isle.worker.clone(),
                    self.isle.to_loop.clone(),
                ) {
                    // The app hears the choice before `closed`, so it never takes the close for
                    // a dismissal.
                    let (service, path, generation) = (menu.service.clone(), menu.path.clone(), menu.generation);
                    let resource = menu.resource.clone();
                    self.app_menu_chose(None);
                    self.isle.menus.chosen = Some((resource, generation));
                    runtime.spawn(async move {
                        if let Err(err) = isle_menus::dbusmenu::activate(&conn, &service, &path, id).await {
                            warn!("the app did not take the item: {err}");
                        }
                        to_loop.post(move |state| state.app_menu_chose(Some(generation)));
                    });
                    self.forget_app_menu();
                    return true;
                }
                self.close_surface("window-menu");
            }
            MenuEvent::Back => {
                self.close_surface("window-menu");
            }
            MenuEvent::Opening(drawn) => {
                let Some(&id) = menu.fills.get(drawn) else {
                    return true;
                };
                let (Some(conn), Some(runtime), Some(to_loop)) = (
                    self.isle.menus.conn.clone(),
                    self.isle.worker.clone(),
                    self.isle.to_loop.clone(),
                ) else {
                    return true;
                };
                let (service, path, generation) = (menu.service.clone(), menu.path.clone(), menu.generation);
                runtime.spawn(async move {
                    let Ok(children) = isle_menus::dbusmenu::fetch_submenu(&conn, &service, &path, id).await else {
                        return;
                    };
                    to_loop.post(move |state| state.app_submenu_filled(generation, id, children));
                });
            }
            MenuEvent::Forward => {}
        }
        true
    }

    fn app_submenu_filled(&mut self, generation: u64, id: i32, children: Vec<Node>) {
        let Some(nodes) = self
            .isle
            .menus
            .by_window
            .as_mut()
            .filter(|m| m.generation == generation)
            .and_then(|m| m.nodes.as_mut())
        else {
            return;
        };
        if let Some(item) = find_mut(nodes, id) {
            item.children = Some(children);
            item.fill = None;
            self.draw_app_menu(false);
        }
    }

    /// Closes a window's menu, open or still being read, and tells the window.
    pub fn end_app_menu(&mut self) {
        let open = self.isle.menus.by_window.as_ref().is_some_and(|m| m.nodes.is_some());
        if open && self.isle.shell.is_open("window-menu") {
            self.close_surface("window-menu");
        }
        self.app_menu_gone();
    }

    /// Closes a window's menu without telling it: its object is going.
    fn forget_app_menu(&mut self) {
        let open = self.isle.menus.by_window.take().is_some_and(|m| m.nodes.is_some());
        if open && self.isle.shell.is_open("window-menu") {
            self.close_surface("window-menu");
        }
    }

    /// Tells the window whose choice was sent, the one of `generation` or any, that its menu
    /// closed.
    fn app_menu_chose(&mut self, generation: Option<u64>) {
        if self.isle.menus.chosen.as_ref().is_some_and(|(_, g)| generation.is_none_or(|want| want == *g))
            && let Some((resource, _)) = self.isle.menus.chosen.take()
            && resource.is_alive()
        {
            resource.closed();
        }
    }

    /// The window menu's surface closed: a window's menu shown in it is told.
    pub fn app_menu_gone(&mut self) {
        if let Some(menu) = self.isle.menus.by_window.take()
            && menu.resource.is_alive()
        {
            menu.resource.closed();
        }
    }
}

/// The drawn menu's entries, numbered as they are built.
struct Built {
    labels: Labels,
    roles: Roles,
    ids: HashMap<u64, i32>,
    fills: HashMap<u64, i32>,
    commands: HashMap<u64, Command>,
    next: u64,
}

impl Built {
    fn entries(&mut self, nodes: &[Node]) -> Vec<MenuEntry> {
        nodes
            .iter()
            .map(|node| match node {
                Node::Separator => MenuEntry::Separator,
                Node::Section(label) => MenuEntry::Section(label.clone()),
                Node::Item(item) => {
                    let drawn = self.next;
                    self.next += 1;
                    let role = item.role.as_deref().and_then(|r| self.roles.get(r)).cloned();
                    let mut enabled = item.enabled;
                    match &role {
                        Some((true, command, _, _)) => match command.clone().filter(|_| item.enabled) {
                            Some(command) => {
                                self.commands.insert(drawn, command);
                            }
                            None => enabled = false,
                        },
                        _ => {
                            if let Activation::DBusMenu { id } = item.activation {
                                self.ids.insert(drawn, id);
                            }
                        }
                    }
                    if let Some(Activation::DBusMenu { id }) = item.fill {
                        self.fills.insert(drawn, id);
                    }
                    let mark = match item.toggle {
                        _ if item.diamond => Mark::Diamond,
                        Toggle::Check(Some(true)) | Toggle::Radio(true) => Mark::Check,
                        Toggle::Check(None) => Mark::Mixed,
                        _ => Mark::None,
                    };
                    let hint = item
                        .shortcut
                        .as_ref()
                        .and_then(crate::menus::stroke_words)
                        .and_then(|words| Chord::parse(&words))
                        .or(role.as_ref().and_then(|(_, _, _, chord)| *chord))
                        .map(|chord| crate::menubar::hint(&chord, self.labels));
                    let label = match &role {
                        Some((_, _, label, _)) if item.label.is_empty() => label.clone(),
                        _ => item.label.clone(),
                    };
                    let drawn_item = MenuItem::new(drawn, label)
                        .enabled(enabled)
                        .mark(mark)
                        .hint(hint)
                        .badge(item.badge.clone());
                    MenuEntry::Item(match &item.children {
                        Some(children) => {
                            let kids = self.entries(children);
                            drawn_item.submenu(kids)
                        }
                        None => drawn_item,
                    })
                }
            })
            .collect()
    }
}

fn find_mut(nodes: &mut [Node], id: i32) -> Option<&mut isle_menus::Item> {
    for node in nodes {
        if let Node::Item(item) = node {
            if matches!(item.activation, Activation::DBusMenu { id: own } if own == id) {
                return Some(item);
            }
            if let Some(found) = item.children.as_mut().and_then(|kids| find_mut(kids, id)) {
                return Some(found);
            }
        }
    }
    None
}

impl Dispatch<IsleMenuV1, WlSurface> for State {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &IsleMenuV1,
        request: isle_menu_v1::Request,
        surface: &WlSurface,
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        let ours = |state: &Self| state.isle.menus.by_window.as_ref().is_some_and(|m| m.resource == *resource);
        match request {
            isle_menu_v1::Request::Show { service, path, x, y, width, height, side, by } => {
                let side = side.into_result().unwrap_or(Side::Trailing);
                let by_key = matches!(by.into_result(), Ok(OpenedBy::Keyboard));
                let rect = Rectangle::new((x, y).into(), (width.max(0), height.max(0)).into());
                state.show_app_menu(resource, surface, service, path, rect, side, by_key);
            }
            isle_menu_v1::Request::Dismiss => {
                if ours(state) {
                    state.end_app_menu();
                }
            }
            isle_menu_v1::Request::Destroy => {
                if ours(state) {
                    state.forget_app_menu();
                }
            }
        }
    }

    fn destroyed(state: &mut Self, _client: smithay::reexports::wayland_server::backend::ClientId, resource: &IsleMenuV1, _surface: &WlSurface) {
        if state.isle.menus.by_window.as_ref().is_some_and(|m| m.resource == *resource) {
            state.forget_app_menu();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rectangle::new((x, y).into(), (w, h).into())
    }


    #[test]
    fn a_menu_opens_at_the_press_and_flips_to_the_side_that_fits() {
        let root = (220, 300).into();
        let extent = (440, 300).into();
        assert_eq!(place(rect(100, 100, 0, 0), false, root, extent, rect(0, 0, 1920, 1080), 8), (rect(100, 100, 440, 300), false));
        let (at, leading) = place(rect(1800, 100, 0, 0), false, root, extent, rect(0, 0, 1920, 1080), 8);
        assert!(leading, "flipped at the trailing edge");
        assert_eq!(at.loc.x + at.size.w, 1800, "its trailing edge on the press");
        let (at, _) = place(rect(100, 1000, 0, 0), false, root, extent, rect(0, 0, 1920, 1080), 8);
        assert_eq!(at.loc.y, 700, "flipped up: its bottom on the press");
    }

    #[test]
    fn a_pop_up_button_s_menu_opens_below_it_or_above_where_it_does_not_fit() {
        let root = (200, 240).into();
        let button = rect(500, 400, 120, 24);
        assert_eq!(place(button, true, root, root, rect(0, 0, 1920, 1080), 8).0.loc, (500, 424).into());
        let low = rect(500, 900, 120, 24);
        assert_eq!(place(low, true, root, root, rect(0, 0, 1920, 1080), 8).0.loc, (500, 660).into(), "above it");
    }

    #[test]
    fn a_menu_taller_than_the_room_left_slides_inside_the_screen() {
        let root = (200, 1000).into();
        let (at, _) = place(rect(100, 500, 0, 0), false, root, root, rect(0, 0, 1920, 1080), 8);
        assert_eq!(at.loc.y, 8, "kept a margin from the top");
    }
}
